//! Paths (I28, T27a–T27d): the account's home, the real data folder, writability, the trash, the
//! single-instance lock.
//!
//! macOS: `getpwuid_r`, `$HOME/Library/Application Support/Cortex` (shared with the Swift app),
//! `access(W_OK)`, `$HOME/.Trash`, `flock`.
//! Windows (T27d): home from `USERPROFILE` (account: the Profile known folder), data folder
//! `%APPDATA%\Cortex` (not shared with any other app), writability by a probe file, the Recycle Bin
//! (`SHFileOperationW` with `FOF_ALLOWUNDO`), `LockFileEx` on the lock file. Compiled, not run.

use std::path::Path;

pub use imp::{
    account_home, can_write, is_scratch, real_data_dir, recycle, trash_dir, try_lock_exclusive,
    HOME_ENV_KEY, RECYCLE_BIN, SHARED_WITH_SWIFT_APP, TEMP_ENV_KEY,
};

/// Is this trash the system's Recycle Bin (items go there with [`recycle`], not by a move)?
pub fn is_recycle_bin(trash: &Path) -> bool {
    RECYCLE_BIN.is_some_and(|r| trash == Path::new(r))
}

#[cfg(unix)]
mod imp {
    use std::fs::File;
    use std::path::{Path, PathBuf};

    /// The variable with the user's home (the tests redirect it).
    pub const HOME_ENV_KEY: &str = "HOME";
    /// The variable with the temporary folder.
    pub const TEMP_ENV_KEY: &str = "TMPDIR";
    /// The real data folder is the Swift app's too: protected, never created by this app.
    pub const SHARED_WITH_SWIFT_APP: bool = true;
    /// The Trash is a folder (`$HOME/.Trash`): items are moved into it.
    pub const RECYCLE_BIN: Option<&str> = None;

    /// Nothing more than `/tmp` (the callers test it): a test's folder on macOS is under `/tmp`.
    pub fn is_scratch(_path: &Path) -> bool {
        false
    }

    /// Not used here: the Trash is a folder.
    pub fn recycle(_path: &Path) -> std::io::Result<()> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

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
    use std::ffi::c_void;
    use std::fs::File;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::os::windows::io::AsRawHandle;
    use std::path::{Path, PathBuf};
    use windows_sys::core::GUID;
    use windows_sys::Win32::Storage::FileSystem::{
        GetDriveTypeW, GetVolumePathNameW, LockFileEx, LOCKFILE_EXCLUSIVE_LOCK,
        LOCKFILE_FAIL_IMMEDIATELY,
    };
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::System::IO::OVERLAPPED;
    use windows_sys::Win32::UI::Shell::{
        FOLDERID_Profile, FOLDERID_RoamingAppData, SHFileOperationW, SHGetKnownFolderPath,
        FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_SILENT, FOF_WANTNUKEWARNING, FO_DELETE,
        KF_FLAG_DEFAULT, SHFILEOPSTRUCTW,
    };

    pub const HOME_ENV_KEY: &str = "USERPROFILE";
    pub const TEMP_ENV_KEY: &str = "TEMP";
    /// No Swift app on Windows: the real folder is this app's alone (created, written).
    pub const SHARED_WITH_SWIFT_APP: bool = false;
    /// The shell's name of the Recycle Bin: the trash path that means «recycle, do not move».
    pub const RECYCLE_BIN: Option<&str> = Some("shell:RecycleBinFolder");

    fn known_folder(id: &GUID) -> Option<PathBuf> {
        // SAFETY: the shell allocates the string; copied, then freed with CoTaskMemFree.
        unsafe {
            let mut p: *mut u16 = std::ptr::null_mut();
            let hr = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT as u32, std::ptr::null_mut(), &mut p);
            if hr < 0 || p.is_null() {
                if !p.is_null() {
                    CoTaskMemFree(p as *const c_void);
                }
                return None;
            }
            let n = (0..).take_while(|&i| *p.add(i) != 0).count();
            let out = std::ffi::OsString::from_wide(std::slice::from_raw_parts(p, n));
            CoTaskMemFree(p as *const c_void);
            Some(PathBuf::from(out)).filter(|p| p.is_absolute())
        }
    }

    /// The account's profile folder (the Profile known folder), independent of `USERPROFILE`.
    pub fn account_home() -> Option<PathBuf> {
        known_folder(&FOLDERID_Profile).or_else(|| {
            std::env::var_os(HOME_ENV_KEY)
                .filter(|h| !h.is_empty())
                .map(PathBuf::from)
        })
    }

    /// `%APPDATA%\Cortex` for the account's home (the RoamingAppData known folder, which follows
    /// folder redirection); `<home>\AppData\Roaming\Cortex` for any other home (a test's).
    pub fn real_data_dir(home: &Path) -> PathBuf {
        let roaming = (account_home().as_deref() == Some(home))
            .then(|| known_folder(&FOLDERID_RoamingAppData))
            .flatten()
            .unwrap_or_else(|| home.join("AppData").join("Roaming"));
        roaming.join("Cortex")
    }

    /// No `access(W_OK)` (ACLs decide): a probe file is created and removed at once.
    pub fn can_write(dir: &Path) -> bool {
        let probe = dir.join(format!(
            ".cortex-write-probe-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
        {
            Ok(f) => {
                drop(f);
                let _ = std::fs::remove_file(&probe);
                true
            }
            Err(_) => false,
        }
    }

    /// Review fix (T27 S7): under the account's temporary folder (`%TEMP%`, where the tests put their
    /// data folders), compared without case, with no `..`. A debug run there never uses the system's
    /// secret store, as `/tmp` on macOS.
    pub fn is_scratch(path: &Path) -> bool {
        if path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return false;
        }
        let temp = std::env::temp_dir();
        let mut roots = vec![temp.clone()];
        if let Ok(c) = std::fs::canonicalize(&temp) {
            roots.push(c);
        }
        let low = |p: &Path| p.to_string_lossy().to_lowercase().replace('/', "\\");
        let target = low(path);
        roots.iter().any(|r| {
            let root = low(r);
            let root = root.trim_end_matches('\\');
            !root.is_empty()
                && target.len() > root.len() + 1
                && target.starts_with(root)
                && target[root.len()..].starts_with('\\')
        })
    }

    /// `GetDriveTypeW` value of a fixed (local) drive.
    const DRIVE_FIXED: u32 = 3;

    /// Review fix (T27 N6): a volume with no Recycle Bin (network share, removable drive) is refused
    /// before the shell could offer to delete the item for good.
    fn on_fixed_drive(path: &Path) -> bool {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut root = vec![0u16; 1024];
        // SAFETY: NUL-terminated input, an output buffer whose length is passed.
        unsafe {
            if GetVolumePathNameW(wide.as_ptr(), root.as_mut_ptr(), root.len() as u32) == 0 {
                return false;
            }
            GetDriveTypeW(root.as_ptr()) == DRIVE_FIXED
        }
    }

    /// The Recycle Bin (see [`RECYCLE_BIN`]); `home` is not needed.
    pub fn trash_dir(_home: &Path) -> PathBuf {
        PathBuf::from(RECYCLE_BIN.unwrap_or_default())
    }

    /// Sends a file or folder to the Recycle Bin (`FO_DELETE` + `FOF_ALLOWUNDO`): never deleted
    /// silently. Only on a fixed drive (an error otherwise). Residual: an item the Recycle Bin of a
    /// fixed drive cannot take (larger than its quota, or the Bin turned off) still makes Windows ask
    /// «delete permanently?» (`FOF_WANTNUKEWARNING`, a dialog with no owner window); without that flag
    /// it would be deleted with no question (README «Windows»).
    pub fn recycle(path: &Path) -> std::io::Result<()> {
        let path = std::path::absolute(path)?;
        if !on_fixed_drive(&path) {
            return Err(std::io::Error::other(
                "this drive has no Recycle Bin (network or removable): nothing was deleted",
            ));
        }
        // Double NUL-terminated list of one path.
        let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
        let mut op = SHFILEOPSTRUCTW {
            hwnd: std::ptr::null_mut(),
            wFunc: FO_DELETE,
            pFrom: from.as_ptr(),
            pTo: std::ptr::null(),
            fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_WANTNUKEWARNING) as u16,
            fAnyOperationsAborted: 0,
            hNameMappings: std::ptr::null_mut(),
            lpszProgressTitle: std::ptr::null(),
        };
        // SAFETY: a valid struct whose strings live for the call.
        let rc = unsafe { SHFileOperationW(&mut op) };
        if rc != 0 {
            return Err(std::io::Error::other(format!(
                "the Recycle Bin refused it (code {rc})"
            )));
        }
        if op.fAnyOperationsAborted != 0 {
            return Err(std::io::Error::other(
                "moving to the Recycle Bin was cancelled",
            ));
        }
        Ok(())
    }

    /// `LockFileEx(EXCLUSIVE | FAIL_IMMEDIATELY)` on one byte far past the end of the file: the
    /// lock says who is alive (Windows releases it when the process ends), and the file's content
    /// (who holds it) stays readable by the others. Chosen over a named mutex because the lock file
    /// already exists, is scoped to the data folder and carries the holder's pid.
    pub fn try_lock_exclusive(file: &File) -> bool {
        // SAFETY: a valid handle and a zeroed OVERLAPPED with the offset set.
        unsafe {
            let mut ov: OVERLAPPED = std::mem::zeroed();
            ov.Anonymous.Anonymous.Offset = 0;
            ov.Anonymous.Anonymous.OffsetHigh = 0x7FFF_FFFF;
            LockFileEx(
                file.as_raw_handle(),
                LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
                0,
                1,
                0,
                &mut ov,
            ) != 0
        }
    }
}

/// Windows (T27d, CI only): data folder, single-instance lock, Recycle Bin.
#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "cortex-t27d-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_data_folder_is_under_roaming_app_data() {
        let fake = Path::new(r"C:\fake-home");
        assert_eq!(
            real_data_dir(fake),
            PathBuf::from(r"C:\fake-home\AppData\Roaming\Cortex")
        );
        let home = account_home().expect("a profile folder");
        let real = real_data_dir(&home);
        assert!(real.ends_with("Cortex"));
        let appdata = PathBuf::from(std::env::var_os("APPDATA").expect("APPDATA"));
        assert_eq!(real, appdata.join("Cortex"));
        let d = scratch("write");
        assert!(can_write(&d));
        assert_eq!(
            std::fs::read_dir(&d).unwrap().count(),
            0,
            "the probe is removed"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn one_holder_of_the_instance_lock_and_its_content_stays_readable() {
        let d = scratch("lock");
        let path = d.join(".instance.lock");
        std::fs::write(&path, br#"{"app":"tauri","pid":1}"#).unwrap();
        let open = || {
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&path)
                .unwrap()
        };
        let a = open();
        assert!(try_lock_exclusive(&a));
        let b = open();
        assert!(!try_lock_exclusive(&b), "a second holder");
        assert!(std::fs::read_to_string(&path).unwrap().contains("tauri"));
        drop(a);
        assert!(try_lock_exclusive(&b), "released when the holder closes");
        drop(b);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_folder_goes_to_the_recycle_bin() {
        let d = scratch("recycle");
        let bot = d.join("bot");
        std::fs::create_dir_all(bot.join("sub")).unwrap();
        std::fs::write(bot.join("sub").join("f.txt"), "x").unwrap();
        assert!(is_recycle_bin(&trash_dir(Path::new(r"C:\any"))));
        assert!(!is_recycle_bin(&d));
        recycle(&bot).unwrap();
        assert!(!bot.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_temporary_folder_is_scratch() {
        let d = scratch("secrets");
        assert!(is_scratch(&d));
        let upper = PathBuf::from(d.to_string_lossy().to_uppercase());
        assert!(is_scratch(&upper));
        assert!(!is_scratch(&d.join("..").join("..").join("x")));
        assert!(!is_scratch(&std::env::temp_dir()));
        assert!(!is_scratch(Path::new(
            r"C:\Users\someone\AppData\Roaming\Cortex"
        )));
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// Unit tests: the folder their temporary dirs go in. `/tmp` on Unix (short paths, as the smokes use);
/// Windows has none (T27d), so the system's temporary folder there.
#[cfg(test)]
pub(crate) fn test_tmp() -> std::path::PathBuf {
    #[cfg(windows)]
    return std::env::temp_dir();
    #[cfg(not(windows))]
    return std::path::PathBuf::from("/tmp");
}
