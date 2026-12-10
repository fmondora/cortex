//! Filesystem safety (I28, T27a): no-follow open, file identity, private folders and files,
//! executable flag.
//!
//! macOS: `O_NOFOLLOW`, identity = device + inode, `0700`/`0600` modes, the executable bit.
//! Windows (T27a): compiles; every operation answers «not supported yet on Windows».

use std::fs::{File, Metadata};
use std::path::Path;

/// The identity of a file: survives renames and moves, changes with an atomic save.
/// macOS: device + inode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileId {
    pub dev: u64,
    pub ino: u64,
}

/// How a private file (`0600`) is opened: write-only, created if missing.
#[derive(Debug, Clone, Copy, Default)]
pub struct PrivateOpen {
    /// Append (`O_APPEND`) instead of plain writes.
    pub append: bool,
    /// Truncate an existing file.
    pub truncate: bool,
    /// Fail if the file exists (`O_EXCL`).
    pub create_new: bool,
    /// Refuse a symbolic link at the path (`O_NOFOLLOW`).
    pub no_follow: bool,
}

pub use imp::{
    id_from_meta, id_of_file, is_executable, is_private, make_executable, make_private_dir,
    make_private_file, open_no_follow, open_private,
};

/// Is the opened file (`opened`, its metadata `opened_meta`) the one checked at `path` (its metadata
/// `checked`, taken with or without following a link)?
pub fn same_file(
    opened: &File,
    opened_meta: &Metadata,
    path: &Path,
    checked: &Metadata,
    follow: bool,
) -> bool {
    match (
        id_of_file(opened, opened_meta),
        id_from_meta(checked, path, follow),
    ) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

#[cfg(unix)]
mod imp {
    use super::{FileId, PrivateOpen};
    use std::fs::{File, Metadata, OpenOptions};
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
    use std::path::Path;

    /// The identity from metadata already read (`path` and `follow` say how; no syscall on macOS).
    pub fn id_from_meta(meta: &Metadata, _path: &Path, _follow: bool) -> std::io::Result<FileId> {
        Ok(FileId {
            dev: meta.dev(),
            ino: meta.ino(),
        })
    }

    /// The identity of an open file from its metadata (no syscall on macOS).
    pub fn id_of_file(_file: &File, meta: &Metadata) -> std::io::Result<FileId> {
        Ok(FileId {
            dev: meta.dev(),
            ino: meta.ino(),
        })
    }

    /// Opens with `opts` without following a symbolic link at the last component (`O_NOFOLLOW`).
    pub fn open_no_follow(opts: &mut OpenOptions, path: &Path) -> std::io::Result<File> {
        opts.custom_flags(libc::O_NOFOLLOW).open(path)
    }

    /// Opens a private file (`0600` when created), write-only.
    pub fn open_private(path: &Path, how: PrivateOpen) -> std::io::Result<File> {
        let mut o = OpenOptions::new();
        if how.append {
            o.append(true);
        } else {
            o.write(true);
        }
        if how.create_new {
            o.create_new(true);
        } else {
            o.create(true);
        }
        if how.truncate {
            o.truncate(true);
        }
        o.mode(0o600);
        if how.no_follow {
            o.custom_flags(libc::O_NOFOLLOW);
        }
        o.open(path)
    }

    /// A folder only the user can open (`0700`).
    pub fn make_private_dir(path: &Path) -> std::io::Result<()> {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
    }

    /// A file only the user can read and write (`0600`).
    pub fn make_private_file(path: &Path) -> std::io::Result<()> {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
    }

    /// Nobody but the owner has any access (`mode & 0o077 == 0`), from metadata already read.
    pub fn is_private(meta: &Metadata, _path: &Path) -> bool {
        meta.permissions().mode() & 0o077 == 0
    }

    /// A script the hooks run directly (`0755`).
    pub fn make_executable(path: &Path) -> std::io::Result<()> {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
    }

    /// Some executable bit is set (`mode & 0o111`), from metadata already read.
    pub fn is_executable(meta: &Metadata, _path: &Path) -> bool {
        meta.permissions().mode() & 0o111 != 0
    }
}

#[cfg(windows)]
mod imp {
    use super::{FileId, PrivateOpen};
    use crate::platform::PlatformError;
    use std::fs::{File, Metadata, OpenOptions};
    use std::path::Path;

    pub fn id_from_meta(_meta: &Metadata, _path: &Path, _follow: bool) -> std::io::Result<FileId> {
        Err(PlatformError::NotSupported.into())
    }

    pub fn id_of_file(_file: &File, _meta: &Metadata) -> std::io::Result<FileId> {
        Err(PlatformError::NotSupported.into())
    }

    pub fn open_no_follow(_opts: &mut OpenOptions, _path: &Path) -> std::io::Result<File> {
        Err(PlatformError::NotSupported.into())
    }

    pub fn open_private(_path: &Path, _how: PrivateOpen) -> std::io::Result<File> {
        Err(PlatformError::NotSupported.into())
    }

    pub fn make_private_dir(_path: &Path) -> std::io::Result<()> {
        Err(PlatformError::NotSupported.into())
    }

    pub fn make_private_file(_path: &Path) -> std::io::Result<()> {
        Err(PlatformError::NotSupported.into())
    }

    pub fn is_private(_meta: &Metadata, _path: &Path) -> bool {
        false
    }

    pub fn make_executable(_path: &Path) -> std::io::Result<()> {
        Err(PlatformError::NotSupported.into())
    }

    /// No executable bit: a file Windows runs by its extension (`PATHEXT`).
    pub fn is_executable(_meta: &Metadata, path: &Path) -> bool {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            return false;
        };
        let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        exts.split(';')
            .filter_map(|e| e.strip_prefix('.'))
            .any(|e| e.eq_ignore_ascii_case(ext))
    }
}
