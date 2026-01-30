#![cfg(target_os = "linux")]

use anyhow::Result;
use fuser::{
    FileAttr as FuserFileAttr, FileType, Filesystem, MountOption, ReplyAttr, ReplyData,
    ReplyDirectory, ReplyEntry, ReplyOpen, ReplyStatfs, ReplyWrite, Request, TimeOrNow,
};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::runtime::Handle;
use tokio::sync::RwLock;
use tracing::{debug, error, info};

use super::{FileAttr, FileKind, DirEntry, TOTAL_STORAGE_BYTES, BLOCK_SIZE};
use crate::cache::FileCache;
use crate::nfs::NfsClient;

const TTL: Duration = Duration::from_secs(1);
const ROOT_INO: u64 = 1;

struct GigabytesFs {
    nfs: Arc<NfsClient>,
    cache: Arc<FileCache>,
    runtime: Handle,
    inodes: Arc<RwLock<HashMap<u64, String>>>,  // inode -> path
    paths: Arc<RwLock<HashMap<String, u64>>>,   // path -> inode
    next_inode: Arc<RwLock<u64>>,
}

impl GigabytesFs {
    fn new(nfs: NfsClient, cache: FileCache, runtime: Handle) -> Self {
        let mut inodes = HashMap::new();
        let mut paths = HashMap::new();

        // Root directory
        inodes.insert(ROOT_INO, "/".to_string());
        paths.insert("/".to_string(), ROOT_INO);

        GigabytesFs {
            nfs: Arc::new(nfs),
            cache: Arc::new(cache),
            runtime,
            inodes: Arc::new(RwLock::new(inodes)),
            paths: Arc::new(RwLock::new(paths)),
            next_inode: Arc::new(RwLock::new(2)),
        }
    }

    fn get_or_create_inode(&self, path: &str) -> u64 {
        self.runtime.block_on(async {
            let paths = self.paths.read().await;
            if let Some(&ino) = paths.get(path) {
                return ino;
            }
            drop(paths);

            let mut next = self.next_inode.write().await;
            let ino = *next;
            *next += 1;
            drop(next);

            let mut inodes = self.inodes.write().await;
            let mut paths = self.paths.write().await;
            inodes.insert(ino, path.to_string());
            paths.insert(path.to_string(), ino);

            ino
        })
    }

    fn get_path(&self, ino: u64) -> Option<String> {
        self.runtime.block_on(async {
            let inodes = self.inodes.read().await;
            inodes.get(&ino).cloned()
        })
    }

    fn convert_attr(&self, attr: &FileAttr, ino: u64) -> FuserFileAttr {
        let kind = match attr.kind {
            FileKind::File => FileType::RegularFile,
            FileKind::Directory => FileType::Directory,
            FileKind::Symlink => FileType::Symlink,
        };

        FuserFileAttr {
            ino,
            size: attr.size,
            blocks: attr.blocks,
            atime: attr.atime,
            mtime: attr.mtime,
            ctime: attr.ctime,
            crtime: attr.ctime,
            kind,
            perm: attr.perm,
            nlink: attr.nlink,
            uid: attr.uid,
            gid: attr.gid,
            rdev: 0,
            blksize: BLOCK_SIZE as u32,
            flags: 0,
        }
    }
}

impl Filesystem for GigabytesFs {
    fn lookup(&mut self, _req: &Request, parent: u64, name: &OsStr, reply: ReplyEntry) {
        let name = name.to_string_lossy();
        debug!("lookup: parent={}, name={}", parent, name);

        let parent_path = match self.get_path(parent) {
            Some(p) => p,
            None => {
                reply.error(libc::ENOENT);
                return;
            }
        };

        let path = if parent_path == "/" {
            format!("/{}", name)
        } else {
            format!("{}/{}", parent_path, name)
        };

        let nfs = self.nfs.clone();
        let result = self.runtime.block_on(async {
            nfs.getattr(&path).await
        });

        match result {
            Ok(attr) => {
                let ino = self.get_or_create_inode(&path);
                let fuser_attr = self.convert_attr(&attr, ino);
                reply.entry(&TTL, &fuser_attr, 0);
            }
            Err(_) => {
                reply.error(libc::ENOENT);
            }
        }
    }

    fn getattr(&mut self, _req: &Request, ino: u64, reply: ReplyAttr) {
        debug!("getattr: ino={}", ino);

        let path = match self.get_path(ino) {
            Some(p) => p,
            None => {
                reply.error(libc::ENOENT);
                return;
            }
        };

        let nfs = self.nfs.clone();
        let result = self.runtime.block_on(async {
            nfs.getattr(&path).await
        });

        match result {
            Ok(attr) => {
                let fuser_attr = self.convert_attr(&attr, ino);
                reply.attr(&TTL, &fuser_attr);
            }
            Err(_) => {
                reply.error(libc::ENOENT);
            }
        }
    }

    fn readdir(
        &mut self,
        _req: &Request,
        ino: u64,
        _fh: u64,
        offset: i64,
        mut reply: ReplyDirectory,
    ) {
        debug!("readdir: ino={}, offset={}", ino, offset);

        let path = match self.get_path(ino) {
            Some(p) => p,
            None => {
                reply.error(libc::ENOENT);
                return;
            }
        };

        let nfs = self.nfs.clone();
        let result = self.runtime.block_on(async {
            nfs.readdir(&path).await
        });

        match result {
            Ok(entries) => {
                let mut full = false;
                for (i, entry) in entries.iter().enumerate().skip(offset as usize) {
                    let entry_path = if path == "/" {
                        format!("/{}", entry.name)
                    } else {
                        format!("{}/{}", path, entry.name)
                    };
                    let entry_ino = self.get_or_create_inode(&entry_path);

                    let file_type = match entry.kind {
                        FileKind::File => FileType::RegularFile,
                        FileKind::Directory => FileType::Directory,
                        FileKind::Symlink => FileType::Symlink,
                    };

                    if reply.add(entry_ino, (i + 1) as i64, file_type, &entry.name) {
                        full = true;
                        break;
                    }
                }
                reply.ok();
            }
            Err(_) => {
                reply.error(libc::EIO);
            }
        }
    }

    fn read(
        &mut self,
        _req: &Request,
        ino: u64,
        _fh: u64,
        offset: i64,
        size: u32,
        _flags: i32,
        _lock_owner: Option<u64>,
        reply: ReplyData,
    ) {
        debug!("read: ino={}, offset={}, size={}", ino, offset, size);

        let path = match self.get_path(ino) {
            Some(p) => p,
            None => {
                reply.error(libc::ENOENT);
                return;
            }
        };

        // Try cache first
        let cache = self.cache.clone();
        let nfs = self.nfs.clone();

        let result = self.runtime.block_on(async {
            // Check cache
            if let Some(data) = cache.read(&path, offset as u64, size as usize).await {
                return Ok(data);
            }

            // Read from NFS
            let data = nfs.read(&path, offset as u64, size as usize).await?;

            // Cache the data
            cache.write(&path, offset as u64, &data).await;

            Ok::<Vec<u8>, anyhow::Error>(data)
        });

        match result {
            Ok(data) => {
                reply.data(&data);
            }
            Err(_) => {
                reply.error(libc::EIO);
            }
        }
    }

    fn write(
        &mut self,
        _req: &Request,
        ino: u64,
        _fh: u64,
        offset: i64,
        data: &[u8],
        _write_flags: u32,
        _flags: i32,
        _lock_owner: Option<u64>,
        reply: ReplyWrite,
    ) {
        debug!("write: ino={}, offset={}, size={}", ino, offset, data.len());

        let path = match self.get_path(ino) {
            Some(p) => p,
            None => {
                reply.error(libc::ENOENT);
                return;
            }
        };

        let nfs = self.nfs.clone();
        let cache = self.cache.clone();
        let data = data.to_vec();

        let result = self.runtime.block_on(async {
            // Write to NFS
            let written = nfs.write(&path, offset as u64, &data).await?;

            // Update cache
            cache.write(&path, offset as u64, &data).await;

            Ok::<usize, anyhow::Error>(written)
        });

        match result {
            Ok(written) => {
                reply.written(written as u32);
            }
            Err(_) => {
                reply.error(libc::EIO);
            }
        }
    }

    fn create(
        &mut self,
        _req: &Request,
        parent: u64,
        name: &OsStr,
        mode: u32,
        _umask: u32,
        _flags: i32,
        reply: ReplyEntry,
    ) {
        let name = name.to_string_lossy();
        debug!("create: parent={}, name={}, mode={:o}", parent, name, mode);

        let parent_path = match self.get_path(parent) {
            Some(p) => p,
            None => {
                reply.error(libc::ENOENT);
                return;
            }
        };

        let path = if parent_path == "/" {
            format!("/{}", name)
        } else {
            format!("{}/{}", parent_path, name)
        };

        let nfs = self.nfs.clone();
        let result = self.runtime.block_on(async {
            nfs.create(&path, mode as u16).await
        });

        match result {
            Ok(attr) => {
                let ino = self.get_or_create_inode(&path);
                let fuser_attr = self.convert_attr(&attr, ino);
                reply.entry(&TTL, &fuser_attr, 0);
            }
            Err(_) => {
                reply.error(libc::EIO);
            }
        }
    }

    fn mkdir(
        &mut self,
        _req: &Request,
        parent: u64,
        name: &OsStr,
        mode: u32,
        _umask: u32,
        reply: ReplyEntry,
    ) {
        let name = name.to_string_lossy();
        debug!("mkdir: parent={}, name={}, mode={:o}", parent, name, mode);

        let parent_path = match self.get_path(parent) {
            Some(p) => p,
            None => {
                reply.error(libc::ENOENT);
                return;
            }
        };

        let path = if parent_path == "/" {
            format!("/{}", name)
        } else {
            format!("{}/{}", parent_path, name)
        };

        let nfs = self.nfs.clone();
        let result = self.runtime.block_on(async {
            nfs.mkdir(&path, mode as u16).await
        });

        match result {
            Ok(attr) => {
                let ino = self.get_or_create_inode(&path);
                let fuser_attr = self.convert_attr(&attr, ino);
                reply.entry(&TTL, &fuser_attr, 0);
            }
            Err(_) => {
                reply.error(libc::EIO);
            }
        }
    }

    fn unlink(&mut self, _req: &Request, parent: u64, name: &OsStr, reply: fuser::ReplyEmpty) {
        let name = name.to_string_lossy();
        debug!("unlink: parent={}, name={}", parent, name);

        let parent_path = match self.get_path(parent) {
            Some(p) => p,
            None => {
                reply.error(libc::ENOENT);
                return;
            }
        };

        let path = if parent_path == "/" {
            format!("/{}", name)
        } else {
            format!("{}/{}", parent_path, name)
        };

        let nfs = self.nfs.clone();
        let cache = self.cache.clone();

        let result = self.runtime.block_on(async {
            nfs.unlink(&path).await?;
            cache.invalidate(&path).await;
            Ok::<(), anyhow::Error>(())
        });

        match result {
            Ok(()) => {
                reply.ok();
            }
            Err(_) => {
                reply.error(libc::EIO);
            }
        }
    }

    fn rmdir(&mut self, _req: &Request, parent: u64, name: &OsStr, reply: fuser::ReplyEmpty) {
        let name = name.to_string_lossy();
        debug!("rmdir: parent={}, name={}", parent, name);

        let parent_path = match self.get_path(parent) {
            Some(p) => p,
            None => {
                reply.error(libc::ENOENT);
                return;
            }
        };

        let path = if parent_path == "/" {
            format!("/{}", name)
        } else {
            format!("{}/{}", parent_path, name)
        };

        let nfs = self.nfs.clone();
        let result = self.runtime.block_on(async {
            nfs.rmdir(&path).await
        });

        match result {
            Ok(()) => {
                reply.ok();
            }
            Err(_) => {
                reply.error(libc::EIO);
            }
        }
    }

    fn rename(
        &mut self,
        _req: &Request,
        parent: u64,
        name: &OsStr,
        newparent: u64,
        newname: &OsStr,
        _flags: u32,
        reply: fuser::ReplyEmpty,
    ) {
        let name = name.to_string_lossy();
        let newname = newname.to_string_lossy();
        debug!("rename: from={}/{}, to={}/{}", parent, name, newparent, newname);

        let parent_path = match self.get_path(parent) {
            Some(p) => p,
            None => {
                reply.error(libc::ENOENT);
                return;
            }
        };

        let newparent_path = match self.get_path(newparent) {
            Some(p) => p,
            None => {
                reply.error(libc::ENOENT);
                return;
            }
        };

        let old_path = if parent_path == "/" {
            format!("/{}", name)
        } else {
            format!("{}/{}", parent_path, name)
        };

        let new_path = if newparent_path == "/" {
            format!("/{}", newname)
        } else {
            format!("{}/{}", newparent_path, newname)
        };

        let nfs = self.nfs.clone();
        let cache = self.cache.clone();

        let result = self.runtime.block_on(async {
            nfs.rename(&old_path, &new_path).await?;
            cache.invalidate(&old_path).await;
            Ok::<(), anyhow::Error>(())
        });

        match result {
            Ok(()) => {
                reply.ok();
            }
            Err(_) => {
                reply.error(libc::EIO);
            }
        }
    }

    fn statfs(&mut self, _req: &Request, _ino: u64, reply: ReplyStatfs) {
        debug!("statfs");

        // Report 10TB filesystem
        let blocks = TOTAL_STORAGE_BYTES / BLOCK_SIZE;
        let bfree = blocks / 2; // Report 50% free for now

        reply.statfs(
            blocks,
            bfree,
            bfree,
            0,
            0,
            BLOCK_SIZE as u32,
            255,
            0,
        );
    }
}

static MOUNT_SESSION: std::sync::OnceLock<std::sync::Mutex<Option<fuser::BackgroundSession>>> =
    std::sync::OnceLock::new();

pub async fn mount(mount_path: &str, nfs: NfsClient, cache: FileCache) -> Result<()> {
    let path = Path::new(mount_path);

    // Create mount point if it doesn't exist
    if !path.exists() {
        std::fs::create_dir_all(path)?;
    }

    let options = vec![
        MountOption::RW,
        MountOption::FSName("gigabytes".to_string()),
        MountOption::AutoUnmount,
        MountOption::AllowOther,
    ];

    let runtime = Handle::current();
    let fs = GigabytesFs::new(nfs, cache, runtime);

    info!("Starting FUSE mount at {}", mount_path);

    let session = fuser::spawn_mount2(fs, path, &options)?;

    let lock = MOUNT_SESSION.get_or_init(|| std::sync::Mutex::new(None));
    *lock.lock().unwrap() = Some(session);

    Ok(())
}

pub async fn unmount() -> Result<()> {
    let lock = MOUNT_SESSION.get_or_init(|| std::sync::Mutex::new(None));
    let session = lock.lock().unwrap().take();

    if let Some(session) = session {
        session.join();
    }

    Ok(())
}
