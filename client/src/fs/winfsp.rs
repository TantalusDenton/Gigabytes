#![cfg(target_os = "windows")]

use anyhow::Result;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::sync::Arc;
use tokio::runtime::Handle;
use tokio::sync::RwLock;
use tracing::{debug, error, info};
use winfsp::filesystem::{
    DirBuffer, DirInfo, FileContext, FileInfo, FileSystem, FileSystemContext, OpenFileInfo,
    VolumeInfo,
};
use winfsp::host::FileSystemHost;
use winfsp::util::WideString;

use super::{FileAttr, FileKind, DirEntry, TOTAL_STORAGE_BYTES, BLOCK_SIZE};
use crate::cache::FileCache;
use crate::nfs::NfsClient;

const ALLOCATION_UNIT: u64 = 4096;

struct GigabytesContext {
    path: String,
    is_directory: bool,
}

struct GigabytesFs {
    nfs: Arc<NfsClient>,
    cache: Arc<FileCache>,
    runtime: Handle,
}

impl GigabytesFs {
    fn new(nfs: NfsClient, cache: FileCache, runtime: Handle) -> Self {
        GigabytesFs {
            nfs: Arc::new(nfs),
            cache: Arc::new(cache),
            runtime,
        }
    }

    fn convert_path(path: &OsStr) -> String {
        let path = path.to_string_lossy();
        // Convert Windows path separators to Unix
        let path = path.replace('\\', "/");
        if path.is_empty() || path == "/" {
            "/".to_string()
        } else {
            path
        }
    }

    fn convert_attr(&self, attr: &FileAttr) -> FileInfo {
        let mut info = FileInfo::default();

        info.file_attributes = if attr.kind == FileKind::Directory {
            windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY.0
        } else {
            windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL.0
        };

        info.file_size = attr.size;
        info.allocation_size = ((attr.size + ALLOCATION_UNIT - 1) / ALLOCATION_UNIT) * ALLOCATION_UNIT;

        // Convert times
        info.creation_time = system_time_to_filetime(attr.ctime);
        info.last_access_time = system_time_to_filetime(attr.atime);
        info.last_write_time = system_time_to_filetime(attr.mtime);
        info.change_time = system_time_to_filetime(attr.mtime);

        info
    }
}

fn system_time_to_filetime(time: std::time::SystemTime) -> u64 {
    // FILETIME is 100-nanosecond intervals since January 1, 1601
    // SystemTime is seconds since January 1, 1970
    const EPOCH_DIFFERENCE: u64 = 116444736000000000; // 100-ns intervals between 1601 and 1970

    match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(duration) => {
            let nanos = duration.as_nanos() as u64;
            let intervals = nanos / 100;
            EPOCH_DIFFERENCE + intervals
        }
        Err(_) => EPOCH_DIFFERENCE,
    }
}

impl FileSystem for GigabytesFs {
    type FileContext = GigabytesContext;

    fn get_volume_info(&self) -> Result<VolumeInfo, winfsp::error::Error> {
        let mut info = VolumeInfo::default();
        info.total_size = TOTAL_STORAGE_BYTES;
        info.free_size = TOTAL_STORAGE_BYTES / 2; // Report 50% free for now
        info.set_volume_label("Gigabytes");
        Ok(info)
    }

    fn get_security_by_name(
        &self,
        file_name: &OsStr,
        _security_descriptor: Option<&mut [u8]>,
        _resolve_reparse_points: bool,
    ) -> Result<(u32, u64), winfsp::error::Error> {
        let path = Self::convert_path(file_name);
        debug!("get_security_by_name: {}", path);

        let nfs = self.nfs.clone();
        let result = self.runtime.block_on(async { nfs.getattr(&path).await });

        match result {
            Ok(attr) => {
                let info = self.convert_attr(&attr);
                Ok((info.file_attributes, 0))
            }
            Err(_) => Err(winfsp::error::Error::FileNotFound),
        }
    }

    fn open(
        &self,
        file_name: &OsStr,
        _create_options: u32,
        _granted_access: u32,
        file_info: &mut OpenFileInfo,
    ) -> Result<Self::FileContext, winfsp::error::Error> {
        let path = Self::convert_path(file_name);
        debug!("open: {}", path);

        let nfs = self.nfs.clone();
        let result = self.runtime.block_on(async { nfs.getattr(&path).await });

        match result {
            Ok(attr) => {
                let info = self.convert_attr(&attr);
                file_info.set_file_info(info);

                Ok(GigabytesContext {
                    path,
                    is_directory: attr.kind == FileKind::Directory,
                })
            }
            Err(_) => Err(winfsp::error::Error::FileNotFound),
        }
    }

    fn close(&self, _context: Self::FileContext) {
        // Nothing to do
    }

    fn read(
        &self,
        context: &Self::FileContext,
        buffer: &mut [u8],
        offset: u64,
    ) -> Result<u32, winfsp::error::Error> {
        debug!("read: {} offset={} len={}", context.path, offset, buffer.len());

        let cache = self.cache.clone();
        let nfs = self.nfs.clone();
        let path = context.path.clone();

        let result = self.runtime.block_on(async {
            // Check cache first
            if let Some(data) = cache.read(&path, offset, buffer.len()).await {
                return Ok(data);
            }

            // Read from NFS
            let data = nfs.read(&path, offset, buffer.len()).await?;

            // Cache the data
            cache.write(&path, offset, &data).await;

            Ok::<Vec<u8>, anyhow::Error>(data)
        });

        match result {
            Ok(data) => {
                let len = data.len().min(buffer.len());
                buffer[..len].copy_from_slice(&data[..len]);
                Ok(len as u32)
            }
            Err(_) => Err(winfsp::error::Error::IoError),
        }
    }

    fn write(
        &self,
        context: &Self::FileContext,
        buffer: &[u8],
        offset: u64,
        _write_to_end_of_file: bool,
        _constrained_io: bool,
        file_info: &mut FileInfo,
    ) -> Result<u32, winfsp::error::Error> {
        debug!("write: {} offset={} len={}", context.path, offset, buffer.len());

        let nfs = self.nfs.clone();
        let cache = self.cache.clone();
        let path = context.path.clone();
        let data = buffer.to_vec();

        let result = self.runtime.block_on(async {
            let written = nfs.write(&path, offset, &data).await?;
            cache.write(&path, offset, &data).await;

            // Get updated file info
            let attr = nfs.getattr(&path).await?;
            Ok::<(usize, FileAttr), anyhow::Error>((written, attr))
        });

        match result {
            Ok((written, attr)) => {
                *file_info = self.convert_attr(&attr);
                Ok(written as u32)
            }
            Err(_) => Err(winfsp::error::Error::IoError),
        }
    }

    fn get_file_info(
        &self,
        context: &Self::FileContext,
    ) -> Result<FileInfo, winfsp::error::Error> {
        debug!("get_file_info: {}", context.path);

        let nfs = self.nfs.clone();
        let path = context.path.clone();

        let result = self.runtime.block_on(async { nfs.getattr(&path).await });

        match result {
            Ok(attr) => Ok(self.convert_attr(&attr)),
            Err(_) => Err(winfsp::error::Error::FileNotFound),
        }
    }

    fn read_directory(
        &self,
        context: &Self::FileContext,
        _pattern: Option<&OsStr>,
        marker: Option<&OsStr>,
        buffer: &mut DirBuffer,
    ) -> Result<(), winfsp::error::Error> {
        debug!("read_directory: {}", context.path);

        let nfs = self.nfs.clone();
        let path = context.path.clone();

        let result = self.runtime.block_on(async { nfs.readdir(&path).await });

        match result {
            Ok(entries) => {
                let marker = marker.map(|m| m.to_string_lossy().to_string());
                let mut past_marker = marker.is_none();

                // Add . and .. entries
                if past_marker || marker.as_deref() == Some(".") {
                    let dot_info = DirInfo {
                        file_name: OsString::from("."),
                        file_info: FileInfo {
                            file_attributes: windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY.0,
                            ..Default::default()
                        },
                    };
                    buffer.add(&dot_info);
                    past_marker = true;
                }

                if past_marker || marker.as_deref() == Some("..") {
                    let dotdot_info = DirInfo {
                        file_name: OsString::from(".."),
                        file_info: FileInfo {
                            file_attributes: windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY.0,
                            ..Default::default()
                        },
                    };
                    buffer.add(&dotdot_info);
                    past_marker = true;
                }

                for entry in entries {
                    if !past_marker {
                        if Some(&entry.name) == marker.as_ref() {
                            past_marker = true;
                        }
                        continue;
                    }

                    let file_attributes = if entry.kind == FileKind::Directory {
                        windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY.0
                    } else {
                        windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL.0
                    };

                    let info = DirInfo {
                        file_name: OsString::from(&entry.name),
                        file_info: FileInfo {
                            file_attributes,
                            ..Default::default()
                        },
                    };

                    if !buffer.add(&info) {
                        break;
                    }
                }

                Ok(())
            }
            Err(_) => Err(winfsp::error::Error::IoError),
        }
    }

    fn create(
        &self,
        file_name: &OsStr,
        create_options: u32,
        _granted_access: u32,
        file_attributes: u32,
        _security_descriptor: Option<&[u8]>,
        _allocation_size: u64,
        file_info: &mut OpenFileInfo,
    ) -> Result<Self::FileContext, winfsp::error::Error> {
        let path = Self::convert_path(file_name);
        debug!("create: {} attributes={:x}", path, file_attributes);

        let is_directory =
            (create_options & windows::Win32::Storage::FileSystem::FILE_DIRECTORY_FILE.0) != 0;

        let nfs = self.nfs.clone();
        let result = self.runtime.block_on(async {
            if is_directory {
                nfs.mkdir(&path, 0o755).await
            } else {
                nfs.create(&path, 0o644).await
            }
        });

        match result {
            Ok(attr) => {
                let info = self.convert_attr(&attr);
                file_info.set_file_info(info);

                Ok(GigabytesContext {
                    path,
                    is_directory,
                })
            }
            Err(_) => Err(winfsp::error::Error::IoError),
        }
    }

    fn cleanup(
        &self,
        context: &mut Self::FileContext,
        _file_name: Option<&OsStr>,
        flags: u32,
    ) {
        debug!("cleanup: {} flags={:x}", context.path, flags);

        // Check if file should be deleted
        const FspCleanupDelete: u32 = 0x01;
        if (flags & FspCleanupDelete) != 0 {
            let nfs = self.nfs.clone();
            let cache = self.cache.clone();
            let path = context.path.clone();
            let is_directory = context.is_directory;

            let _ = self.runtime.block_on(async {
                if is_directory {
                    nfs.rmdir(&path).await
                } else {
                    nfs.unlink(&path).await?;
                    cache.invalidate(&path).await;
                    Ok(())
                }
            });
        }
    }

    fn set_file_size(
        &self,
        context: &Self::FileContext,
        new_size: u64,
        _set_allocation_size: bool,
        file_info: &mut FileInfo,
    ) -> Result<(), winfsp::error::Error> {
        debug!("set_file_size: {} size={}", context.path, new_size);

        let nfs = self.nfs.clone();
        let path = context.path.clone();

        let result = self.runtime.block_on(async {
            nfs.truncate(&path, new_size).await?;
            nfs.getattr(&path).await
        });

        match result {
            Ok(attr) => {
                *file_info = self.convert_attr(&attr);
                Ok(())
            }
            Err(_) => Err(winfsp::error::Error::IoError),
        }
    }

    fn rename(
        &self,
        _context: &Self::FileContext,
        file_name: &OsStr,
        new_file_name: &OsStr,
        _replace_if_exists: bool,
    ) -> Result<(), winfsp::error::Error> {
        let old_path = Self::convert_path(file_name);
        let new_path = Self::convert_path(new_file_name);
        debug!("rename: {} -> {}", old_path, new_path);

        let nfs = self.nfs.clone();
        let cache = self.cache.clone();

        let result = self.runtime.block_on(async {
            nfs.rename(&old_path, &new_path).await?;
            cache.invalidate(&old_path).await;
            Ok::<(), anyhow::Error>(())
        });

        match result {
            Ok(()) => Ok(()),
            Err(_) => Err(winfsp::error::Error::IoError),
        }
    }
}

static FS_HOST: std::sync::OnceLock<std::sync::Mutex<Option<FileSystemHost>>> =
    std::sync::OnceLock::new();

pub async fn mount(mount_path: &str, nfs: NfsClient, cache: FileCache) -> Result<()> {
    info!("Starting WinFSP mount at {}", mount_path);

    let runtime = Handle::current();
    let fs = GigabytesFs::new(nfs, cache, runtime);

    let mut host = FileSystemHost::new(fs)?;

    // Configure volume
    host.set_volume_prefix(format!("\\gigabytes\\{}", mount_path));
    host.set_file_system_name("Gigabytes");

    // Set mount point (drive letter)
    host.set_mount_point(mount_path);

    // Start the filesystem
    host.start()?;

    let lock = FS_HOST.get_or_init(|| std::sync::Mutex::new(None));
    *lock.lock().unwrap() = Some(host);

    Ok(())
}

pub async fn unmount() -> Result<()> {
    let lock = FS_HOST.get_or_init(|| std::sync::Mutex::new(None));
    let host = lock.lock().unwrap().take();

    if let Some(mut host) = host {
        host.stop();
    }

    Ok(())
}
