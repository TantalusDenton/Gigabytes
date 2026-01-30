use anyhow::{Context, Result};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::SystemTime;
use tokio::sync::RwLock;
use tracing::{debug, info, warn};

use crate::fs::{DirEntry, FileAttr, FileKind};

/// NFS client for connecting to AWS EFS
///
/// In production, this would use the nfs4 crate or similar to connect
/// to EFS over NFS v4.1. For this implementation, we provide a mock
/// that stores files locally for testing purposes.
pub struct NfsClient {
    mount_dns: String,
    access_point_id: String,
    region: String,
    // In-memory storage for testing (replace with actual NFS in production)
    files: Arc<RwLock<HashMap<String, FileData>>>,
    directories: Arc<RwLock<HashMap<String, Vec<String>>>>,
}

struct FileData {
    content: Vec<u8>,
    attr: FileAttr,
}

impl NfsClient {
    pub async fn new(
        mount_dns: &str,
        access_point_id: &str,
        region: &str,
        _access_key_id: &str,
        _secret_access_key: &str,
        _session_token: &str,
    ) -> Result<Self> {
        info!(
            "Connecting to EFS: {} (access point: {})",
            mount_dns, access_point_id
        );

        // In production, establish NFS connection here
        // For now, create in-memory storage for testing

        let mut directories = HashMap::new();
        directories.insert("/".to_string(), Vec::new());

        let mut files = HashMap::new();
        files.insert(
            "/".to_string(),
            FileData {
                content: Vec::new(),
                attr: FileAttr {
                    size: 0,
                    blocks: 0,
                    atime: SystemTime::now(),
                    mtime: SystemTime::now(),
                    ctime: SystemTime::now(),
                    kind: FileKind::Directory,
                    perm: 0o755,
                    nlink: 2,
                    uid: 1000,
                    gid: 1000,
                },
            },
        );

        Ok(NfsClient {
            mount_dns: mount_dns.to_string(),
            access_point_id: access_point_id.to_string(),
            region: region.to_string(),
            files: Arc::new(RwLock::new(files)),
            directories: Arc::new(RwLock::new(directories)),
        })
    }

    pub async fn getattr(&self, path: &str) -> Result<FileAttr> {
        debug!("NFS getattr: {}", path);

        let files = self.files.read().await;
        let file = files.get(path).context("File not found")?;
        Ok(file.attr.clone())
    }

    pub async fn readdir(&self, path: &str) -> Result<Vec<DirEntry>> {
        debug!("NFS readdir: {}", path);

        let directories = self.directories.read().await;
        let files = self.files.read().await;

        let entries = directories.get(path).context("Directory not found")?;

        let mut result = vec![
            DirEntry {
                name: ".".to_string(),
                kind: FileKind::Directory,
                ino: 1,
            },
            DirEntry {
                name: "..".to_string(),
                kind: FileKind::Directory,
                ino: 1,
            },
        ];

        for name in entries {
            let entry_path = if path == "/" {
                format!("/{}", name)
            } else {
                format!("{}/{}", path, name)
            };

            if let Some(file) = files.get(&entry_path) {
                result.push(DirEntry {
                    name: name.clone(),
                    kind: file.attr.kind,
                    ino: 0, // Will be assigned by filesystem
                });
            }
        }

        Ok(result)
    }

    pub async fn read(&self, path: &str, offset: u64, size: usize) -> Result<Vec<u8>> {
        debug!("NFS read: {} offset={} size={}", path, offset, size);

        let files = self.files.read().await;
        let file = files.get(path).context("File not found")?;

        let start = offset as usize;
        let end = (start + size).min(file.content.len());

        if start >= file.content.len() {
            return Ok(Vec::new());
        }

        Ok(file.content[start..end].to_vec())
    }

    pub async fn write(&self, path: &str, offset: u64, data: &[u8]) -> Result<usize> {
        debug!("NFS write: {} offset={} size={}", path, offset, data.len());

        let mut files = self.files.write().await;
        let file = files.get_mut(path).context("File not found")?;

        let start = offset as usize;
        let end = start + data.len();

        // Extend file if necessary
        if end > file.content.len() {
            file.content.resize(end, 0);
        }

        file.content[start..end].copy_from_slice(data);
        file.attr.size = file.content.len() as u64;
        file.attr.mtime = SystemTime::now();

        Ok(data.len())
    }

    pub async fn create(&self, path: &str, mode: u16) -> Result<FileAttr> {
        debug!("NFS create: {} mode={:o}", path, mode);

        let mut files = self.files.write().await;
        let mut directories = self.directories.write().await;

        if files.contains_key(path) {
            anyhow::bail!("File already exists");
        }

        let attr = FileAttr {
            size: 0,
            blocks: 0,
            atime: SystemTime::now(),
            mtime: SystemTime::now(),
            ctime: SystemTime::now(),
            kind: FileKind::File,
            perm: mode,
            nlink: 1,
            uid: 1000,
            gid: 1000,
        };

        files.insert(
            path.to_string(),
            FileData {
                content: Vec::new(),
                attr: attr.clone(),
            },
        );

        // Add to parent directory
        let parent = get_parent_path(path);
        if let Some(entries) = directories.get_mut(&parent) {
            let name = get_file_name(path);
            if !entries.contains(&name) {
                entries.push(name);
            }
        }

        Ok(attr)
    }

    pub async fn mkdir(&self, path: &str, mode: u16) -> Result<FileAttr> {
        debug!("NFS mkdir: {} mode={:o}", path, mode);

        let mut files = self.files.write().await;
        let mut directories = self.directories.write().await;

        if files.contains_key(path) {
            anyhow::bail!("Directory already exists");
        }

        let attr = FileAttr {
            size: 0,
            blocks: 0,
            atime: SystemTime::now(),
            mtime: SystemTime::now(),
            ctime: SystemTime::now(),
            kind: FileKind::Directory,
            perm: mode,
            nlink: 2,
            uid: 1000,
            gid: 1000,
        };

        files.insert(
            path.to_string(),
            FileData {
                content: Vec::new(),
                attr: attr.clone(),
            },
        );

        directories.insert(path.to_string(), Vec::new());

        // Add to parent directory
        let parent = get_parent_path(path);
        if let Some(entries) = directories.get_mut(&parent) {
            let name = get_file_name(path);
            if !entries.contains(&name) {
                entries.push(name);
            }
        }

        Ok(attr)
    }

    pub async fn unlink(&self, path: &str) -> Result<()> {
        debug!("NFS unlink: {}", path);

        let mut files = self.files.write().await;
        let mut directories = self.directories.write().await;

        files.remove(path).context("File not found")?;

        // Remove from parent directory
        let parent = get_parent_path(path);
        if let Some(entries) = directories.get_mut(&parent) {
            let name = get_file_name(path);
            entries.retain(|n| n != &name);
        }

        Ok(())
    }

    pub async fn rmdir(&self, path: &str) -> Result<()> {
        debug!("NFS rmdir: {}", path);

        let mut files = self.files.write().await;
        let mut directories = self.directories.write().await;

        // Check if directory is empty
        if let Some(entries) = directories.get(path) {
            if !entries.is_empty() {
                anyhow::bail!("Directory not empty");
            }
        }

        files.remove(path).context("Directory not found")?;
        directories.remove(path);

        // Remove from parent directory
        let parent = get_parent_path(path);
        if let Some(entries) = directories.get_mut(&parent) {
            let name = get_file_name(path);
            entries.retain(|n| n != &name);
        }

        Ok(())
    }

    pub async fn rename(&self, old_path: &str, new_path: &str) -> Result<()> {
        debug!("NFS rename: {} -> {}", old_path, new_path);

        let mut files = self.files.write().await;
        let mut directories = self.directories.write().await;

        let file = files.remove(old_path).context("File not found")?;
        files.insert(new_path.to_string(), file);

        // Update directory entries
        let old_parent = get_parent_path(old_path);
        let new_parent = get_parent_path(new_path);
        let old_name = get_file_name(old_path);
        let new_name = get_file_name(new_path);

        if let Some(entries) = directories.get_mut(&old_parent) {
            entries.retain(|n| n != &old_name);
        }

        if let Some(entries) = directories.get_mut(&new_parent) {
            if !entries.contains(&new_name) {
                entries.push(new_name);
            }
        }

        // If it's a directory, update its entry too
        if let Some(dir_entries) = directories.remove(old_path) {
            directories.insert(new_path.to_string(), dir_entries);
        }

        Ok(())
    }

    pub async fn truncate(&self, path: &str, size: u64) -> Result<()> {
        debug!("NFS truncate: {} size={}", path, size);

        let mut files = self.files.write().await;
        let file = files.get_mut(path).context("File not found")?;

        file.content.resize(size as usize, 0);
        file.attr.size = size;
        file.attr.mtime = SystemTime::now();

        Ok(())
    }

    pub async fn setattr(&self, path: &str, attr: FileAttr) -> Result<FileAttr> {
        debug!("NFS setattr: {}", path);

        let mut files = self.files.write().await;
        let file = files.get_mut(path).context("File not found")?;

        file.attr = attr;
        file.attr.mtime = SystemTime::now();

        Ok(file.attr.clone())
    }
}

fn get_parent_path(path: &str) -> String {
    if path == "/" {
        return "/".to_string();
    }

    let parts: Vec<&str> = path.rsplitn(2, '/').collect();
    if parts.len() == 2 {
        if parts[1].is_empty() {
            "/".to_string()
        } else {
            parts[1].to_string()
        }
    } else {
        "/".to_string()
    }
}

fn get_file_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_create_and_read() {
        let client = NfsClient::new("test", "ap-test", "us-east-1", "", "", "")
            .await
            .unwrap();

        client.create("/test.txt", 0o644).await.unwrap();
        client.write("/test.txt", 0, b"Hello, World!").await.unwrap();

        let data = client.read("/test.txt", 0, 100).await.unwrap();
        assert_eq!(data, b"Hello, World!");
    }

    #[tokio::test]
    async fn test_mkdir_and_readdir() {
        let client = NfsClient::new("test", "ap-test", "us-east-1", "", "", "")
            .await
            .unwrap();

        client.mkdir("/docs", 0o755).await.unwrap();
        client.create("/docs/file1.txt", 0o644).await.unwrap();

        let entries = client.readdir("/docs").await.unwrap();
        assert!(entries.iter().any(|e| e.name == "file1.txt"));
    }
}
