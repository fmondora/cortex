//! Paths (I28, T27a): the account's home, the real data folder, writability, the trash, the
//! single-instance lock.
//!
//! macOS: `getpwuid_r`, `$HOME/Library/Application Support/Cortex` (shared with the Swift app),
//! `access(W_OK)`, `$HOME/.Trash`, `flock`.
//! Windows (T27a): compiles; not supported yet.

pub use imp::{account_home, can_write, real_data_dir, trash_dir, try_lock_exclusive};

#[cfg(unix)]
mod imp {
    use std::fs::File;
    use std::path::{Path, PathBuf};

    /// The user's home from `getpwuid_r`, independent of `$HOME`.
    pub fn account_home() -> Option<PathBuf> {
        use std::ffi::CStr;
        use std::os::unix::ffi::OsStrExt;
        let mut buf = vec![0 as libc::c_char; 4096];
        // SAFETY: passwd is initialized by getpwuid_r; buf lives until the path is copied.
        unsafe {
            let mut pwd: libc::passwd = std::mem::zeroed();
            let mut result: *mut libc::passwd = std::ptr::null_mut();
            let rc = libc::getpwuid_r(
                libc::getuid(),
                &mut pwd,
                buf.as_mut_ptr(),
                buf.len(),
                &mut result,
            );
            if rc != 0 || result.is_null() || pwd.pw_dir.is_null() {
                return None;
            }
            let dir = CStr::from_ptr(pwd.pw_dir);
            Some(PathBuf::from(std::ffi::OsStr::from_bytes(dir.to_bytes())))
        }
    }

    /// The real data folder under a home (the Swift app's).
    pub fn real_data_dir(home: &Path) -> PathBuf {
        home.join("Library/Application Support/Cortex")
    }

    /// `access(W_OK)`: may this process create files in the folder? Writes nothing.
    pub fn can_write(dir: &Path) -> bool {
        use std::os::unix::ffi::OsStrExt;
        let Ok(c) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else {
            return false;
        };
        // SAFETY: a valid NUL-terminated path for the duration of the call.
        unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
    }

    /// The Trash under a home (`$HOME/.Trash`).
    pub fn trash_dir(home: &Path) -> PathBuf {
        home.join(".Trash")
    }

    /// `flock(LOCK_EX | LOCK_NB)`: true if we took it. Released when the file is closed.
    pub fn try_lock_exclusive(file: &File) -> bool {
        use std::os::unix::io::AsRawFd;
        // SAFETY: fd valid for the duration of the call.
        unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 }
    }
}

#[cfg(windows)]
mod imp {
    use std::fs::File;
    use std::path::{Path, PathBuf};

    pub fn account_home() -> Option<PathBuf> {
        None
    }

    pub fn real_data_dir(home: &Path) -> PathBuf {
        home.join("AppData").join("Roaming").join("Cortex")
    }

    pub fn can_write(_dir: &Path) -> bool {
        false
    }

    pub fn trash_dir(home: &Path) -> PathBuf {
        home.join(".Trash")
    }

    pub fn try_lock_exclusive(_file: &File) -> bool {
        false
    }
}
