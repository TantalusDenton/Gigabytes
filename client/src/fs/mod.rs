#[cfg(target_os = "linux")]
pub mod fuse;
#[cfg(target_os = "windows")]
pub mod winfsp;

use anyhow::Result;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tracing::{info, warn};

use crate::api::ApiClient;
use crate::cache::FileCache;
use crate::nfs::NfsClient;

static MOUNTED: AtomicBool = AtomicBool::new(false);

pub async fn mount(mount_path: &str) -> Result<()> {
    if MOUNTED.load(Ordering::SeqCst) {
        warn!("Already mounted");
        return Ok(());
    }

    info!("Mounting Gigabytes drive at {}", mount_path);

    // Get storage credentials from API
    let api_client = ApiClient::new()?;
    let credentials = api_client.get_storage_credentials().await?;

    info!(
        "Got credentials for EFS mount: {}",
        credentials.mount_target_dns
    );

    // Create NFS client
    let nfs_client = NfsClient::new(
        &credentials.mount_target_dns,
        &credentials.access_point_id,
        &credentials.region,
        &credentials.credentials.access_key_id,
        &credentials.credentials.secret_access_key,
        &credentials.credentials.session_token,
    )
    .await?;

    // Create file cache
    let cache = FileCache::new()?;

    // Mount filesystem based on platform
    #[cfg(target_os = "linux")]
    {
        fuse::mount(mount_path, nfs_client, cache).await?;
    }

    #[cfg(target_os = "windows")]
    {
        winfsp::mount(mount_path, nfs_client, cache).await?;
    }

    MOUNTED.store(true, Ordering::SeqCst);
    info!("Mounted successfully at {}", mount_path);

    Ok(())
}

pub async fn unmount() -> Result<()> {
    if !MOUNTED.load(Ordering::SeqCst) {
        warn!("Not mounted");
        return Ok(());
    }

    info!("Unmounting Gigabytes drive");

    #[cfg(target_os = "linux")]
    {
        fuse::unmount().await?;
    }

    #[cfg(target_os = "windows")]
    {
        winfsp::unmount().await?;
    }

    MOUNTED.store(false, Ordering::SeqCst);
    info!("Unmounted successfully");

    Ok(())
}

pub fn is_mounted() -> bool {
    MOUNTED.load(Ordering::SeqCst)
}

// Common file attributes
#[derive(Debug, Clone)]
pub struct FileAttr {
    pub size: u64,
    pub blocks: u64,
    pub atime: std::time::SystemTime,
    pub mtime: std::time::SystemTime,
    pub ctime: std::time::SystemTime,
    pub kind: FileKind,
    pub perm: u16,
    pub nlink: u32,
    pub uid: u32,
    pub gid: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FileKind {
    File,
    Directory,
    Symlink,
}

impl Default for FileAttr {
    fn default() -> Self {
        FileAttr {
            size: 0,
            blocks: 0,
            atime: std::time::SystemTime::UNIX_EPOCH,
            mtime: std::time::SystemTime::UNIX_EPOCH,
            ctime: std::time::SystemTime::UNIX_EPOCH,
            kind: FileKind::File,
            perm: 0o644,
            nlink: 1,
            uid: 1000,
            gid: 1000,
        }
    }
}

// Directory entry
#[derive(Debug, Clone)]
pub struct DirEntry {
    pub name: String,
    pub kind: FileKind,
    pub ino: u64,
}

// 10TB total storage
pub const TOTAL_STORAGE_BYTES: u64 = 10 * 1024 * 1024 * 1024 * 1024;
pub const BLOCK_SIZE: u64 = 4096;
