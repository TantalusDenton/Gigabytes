use anyhow::Result;
use lru::LruCache;
use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{debug, info};

use crate::config::Config;

const DEFAULT_CACHE_SIZE: usize = 1000; // Number of cached blocks
const BLOCK_SIZE: usize = 1024 * 1024; // 1MB blocks

#[derive(Clone, Hash, Eq, PartialEq)]
struct CacheKey {
    path: String,
    block: u64,
}

struct CacheEntry {
    data: Vec<u8>,
    dirty: bool,
}

pub struct FileCache {
    cache: Arc<RwLock<LruCache<CacheKey, CacheEntry>>>,
    cache_dir: PathBuf,
    max_size: u64,
}

impl FileCache {
    pub fn new() -> Result<Self> {
        let config = Config::load()?;
        let cache_dir = PathBuf::from(&config.cache_path);

        // Create cache directory if it doesn't exist
        if !cache_dir.exists() {
            std::fs::create_dir_all(&cache_dir)?;
        }

        let cache_size = NonZeroUsize::new(DEFAULT_CACHE_SIZE).unwrap();

        info!("Initialized file cache at {:?}", cache_dir);

        Ok(FileCache {
            cache: Arc::new(RwLock::new(LruCache::new(cache_size))),
            cache_dir,
            max_size: config.max_cache_size,
        })
    }

    pub async fn read(&self, path: &str, offset: u64, size: usize) -> Option<Vec<u8>> {
        let start_block = offset / BLOCK_SIZE as u64;
        let end_block = (offset + size as u64 - 1) / BLOCK_SIZE as u64;

        let mut result = Vec::with_capacity(size);
        let cache = self.cache.read().await;

        // Check if all required blocks are cached
        for block in start_block..=end_block {
            let key = CacheKey {
                path: path.to_string(),
                block,
            };

            if !cache.contains(&key) {
                return None; // Cache miss
            }
        }

        drop(cache);

        // Read from cache
        let mut cache = self.cache.write().await;

        for block in start_block..=end_block {
            let key = CacheKey {
                path: path.to_string(),
                block,
            };

            if let Some(entry) = cache.get(&key) {
                let block_start = block * BLOCK_SIZE as u64;
                let block_end = block_start + entry.data.len() as u64;

                let read_start = if block == start_block {
                    (offset - block_start) as usize
                } else {
                    0
                };

                let read_end = if block == end_block {
                    let end_offset = offset + size as u64;
                    if end_offset > block_end {
                        entry.data.len()
                    } else {
                        (end_offset - block_start) as usize
                    }
                } else {
                    entry.data.len()
                };

                if read_start < entry.data.len() {
                    result.extend_from_slice(&entry.data[read_start..read_end.min(entry.data.len())]);
                }
            }
        }

        debug!(
            "Cache hit: {} offset={} size={} (returned {})",
            path,
            offset,
            size,
            result.len()
        );

        Some(result)
    }

    pub async fn write(&self, path: &str, offset: u64, data: &[u8]) {
        let start_block = offset / BLOCK_SIZE as u64;
        let mut remaining = data;
        let mut current_offset = offset;

        let mut cache = self.cache.write().await;

        while !remaining.is_empty() {
            let block = current_offset / BLOCK_SIZE as u64;
            let block_offset = (current_offset % BLOCK_SIZE as u64) as usize;
            let write_size = (BLOCK_SIZE - block_offset).min(remaining.len());

            let key = CacheKey {
                path: path.to_string(),
                block,
            };

            let entry = cache.get_or_insert_mut(key.clone(), || CacheEntry {
                data: vec![0; BLOCK_SIZE],
                dirty: false,
            });

            // Ensure the buffer is large enough
            if entry.data.len() < block_offset + write_size {
                entry.data.resize(block_offset + write_size, 0);
            }

            entry.data[block_offset..block_offset + write_size]
                .copy_from_slice(&remaining[..write_size]);
            entry.dirty = true;

            remaining = &remaining[write_size..];
            current_offset += write_size as u64;
        }

        debug!("Cache write: {} offset={} size={}", path, offset, data.len());
    }

    pub async fn invalidate(&self, path: &str) {
        let mut cache = self.cache.write().await;

        // Remove all blocks for this path
        // LruCache doesn't support retain, so we need to collect keys first
        let keys_to_remove: Vec<_> = cache
            .iter()
            .filter(|(k, _)| k.path == path)
            .map(|(k, _)| k.clone())
            .collect();

        for key in keys_to_remove {
            cache.pop(&key);
        }

        debug!("Cache invalidated: {}", path);
    }

    pub async fn flush(&self, path: &str) -> Result<Vec<(u64, Vec<u8>)>> {
        let mut cache = self.cache.write().await;
        let mut dirty_blocks = Vec::new();

        // Collect dirty blocks
        for (key, entry) in cache.iter_mut() {
            if key.path == path && entry.dirty {
                dirty_blocks.push((key.block * BLOCK_SIZE as u64, entry.data.clone()));
                entry.dirty = false;
            }
        }

        debug!(
            "Cache flush: {} ({} dirty blocks)",
            path,
            dirty_blocks.len()
        );

        Ok(dirty_blocks)
    }

    pub async fn flush_all(&self) -> Result<HashMap<String, Vec<(u64, Vec<u8>)>>> {
        let mut cache = self.cache.write().await;
        let mut dirty_files: HashMap<String, Vec<(u64, Vec<u8>)>> = HashMap::new();

        for (key, entry) in cache.iter_mut() {
            if entry.dirty {
                dirty_files
                    .entry(key.path.clone())
                    .or_default()
                    .push((key.block * BLOCK_SIZE as u64, entry.data.clone()));
                entry.dirty = false;
            }
        }

        debug!("Cache flush all: {} files", dirty_files.len());

        Ok(dirty_files)
    }

    pub async fn clear(&self) {
        let mut cache = self.cache.write().await;
        cache.clear();
        info!("Cache cleared");
    }

    pub async fn stats(&self) -> CacheStats {
        let cache = self.cache.read().await;

        let mut total_size = 0;
        let mut dirty_count = 0;

        for (_, entry) in cache.iter() {
            total_size += entry.data.len();
            if entry.dirty {
                dirty_count += 1;
            }
        }

        CacheStats {
            entries: cache.len(),
            total_size,
            dirty_entries: dirty_count,
            max_size: self.max_size,
        }
    }
}

pub struct CacheStats {
    pub entries: usize,
    pub total_size: usize,
    pub dirty_entries: usize,
    pub max_size: u64,
}

impl std::fmt::Display for CacheStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Cache: {} entries, {:.2} MB used, {} dirty, {:.2} GB max",
            self.entries,
            self.total_size as f64 / (1024.0 * 1024.0),
            self.dirty_entries,
            self.max_size as f64 / (1024.0 * 1024.0 * 1024.0)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_cache_read_write() {
        let cache = FileCache::new().unwrap();

        // Write some data
        cache.write("/test.txt", 0, b"Hello, World!").await;

        // Read it back
        let data = cache.read("/test.txt", 0, 13).await;
        assert_eq!(data, Some(b"Hello, World!".to_vec()));
    }

    #[tokio::test]
    async fn test_cache_partial_read() {
        let cache = FileCache::new().unwrap();

        cache.write("/test.txt", 0, b"Hello, World!").await;

        let data = cache.read("/test.txt", 7, 5).await;
        assert_eq!(data, Some(b"World".to_vec()));
    }

    #[tokio::test]
    async fn test_cache_invalidate() {
        let cache = FileCache::new().unwrap();

        cache.write("/test.txt", 0, b"Hello").await;
        cache.invalidate("/test.txt").await;

        let data = cache.read("/test.txt", 0, 5).await;
        assert_eq!(data, None);
    }
}
