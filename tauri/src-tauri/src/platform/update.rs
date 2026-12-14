//! T35 (docs/impl/T35-updates-in-about.md §1.5): what the update path needs from the system.
//!
//! - [`strip_quarantine`]: after `tauri-plugin-updater` swapped the bundle, `com.apple.quarantine` is removed from
//!   every file and folder of the installed app. Verified in the plugin (2.14.1): it unpacks the `.tar.gz` with the
//!   `tar` crate, which does not restore extended attributes by default, the release tars with
//!   `COPYFILE_DISABLE=1`, and Cortex is neither sandboxed nor `LSFileQuarantineEnabled`, so nothing should carry
//!   the attribute. This is the belt and braces for an ad-hoc build: a quarantined ad-hoc app would be stopped by
//!   Gatekeeper at relaunch. Windows: nothing to do.
//! - [`translocated`]: macOS runs an app that was never moved out of a quarantined download from a random
//!   read-only path (App Translocation); the updater cannot replace it there.
//! - [`replaceable`]: whether the user can replace the installed bundle without an administrator. When not,
//!   the plugin asks for one through `run_on_main_thread`. T35c (review L6): that call does run from the main
//!   thread (synchronously, or `EventLoopClosed` once the loop is gone), so it would not hang; such a Cortex
//!   gets no Download because the password prompt would appear unannounced during a quit or before the window.
//!   Write access only: an ACL deny, `uchg` or App Management are not seen here.

use std::path::Path;

/// Removes `com.apple.quarantine` from `bundle` and everything under it (symlinks themselves, never their
/// targets). Returns how many items had it. A missing attribute is not an error.
pub fn strip_quarantine(bundle: &Path) -> std::io::Result<usize> {
    imp::strip_quarantine(bundle)
}

/// Whether the running app is translocated (macOS), from its executable's path.
pub fn translocated(exe: &Path) -> bool {
    imp::translocated(exe)
}

/// Whether `bundle` and the folder holding it are writable by this user (macOS); always `true` elsewhere
/// (Windows: the per-user NSIS install).
pub fn replaceable(bundle: &Path) -> bool {
    imp::replaceable(bundle)
}

/// The installed app bundle the updater replaces (macOS: the `.app` around the executable); `None`
/// elsewhere, or for a bare executable (`cargo run`, the smokes).
pub fn installed_bundle(exe: &Path) -> Option<std::path::PathBuf> {
    imp::installed_bundle(exe)
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    const QUARANTINE: &[u8] = b"com.apple.quarantine\0";

    fn remove(path: &Path) -> std::io::Result<bool> {
        let p = CString::new(path.as_os_str().as_bytes())?;
        // SAFETY: both pointers are NUL-terminated strings that outlive the call.
        let r = unsafe {
            libc::removexattr(
                p.as_ptr(),
                QUARANTINE.as_ptr().cast(),
                libc::XATTR_NOFOLLOW,
            )
        };
        if r == 0 {
            return Ok(true);
        }
        let e = std::io::Error::last_os_error();
        if e.raw_os_error() == Some(libc::ENOATTR) {
            Ok(false)
        } else {
            Err(e)
        }
    }

    pub fn strip_quarantine(bundle: &Path) -> std::io::Result<usize> {
        let mut n = usize::from(remove(bundle)?);
        if std::fs::symlink_metadata(bundle)?.is_dir() {
            for entry in std::fs::read_dir(bundle)? {
                n += strip_quarantine(&entry?.path())?;
            }
        }
        Ok(n)
    }

    pub fn translocated(exe: &Path) -> bool {
        exe.to_string_lossy().contains("/AppTranslocation/")
    }

    pub fn replaceable(bundle: &Path) -> bool {
        let writable = |p: &Path| {
            CString::new(p.as_os_str().as_bytes())
                // SAFETY: a NUL-terminated string that outlives the call.
                .is_ok_and(|c| unsafe { libc::access(c.as_ptr(), libc::W_OK) } == 0)
        };
        writable(bundle) && bundle.parent().is_some_and(writable)
    }

    pub fn installed_bundle(exe: &Path) -> Option<std::path::PathBuf> {
        // <bundle>.app/Contents/MacOS/<executable>
        let macos = exe.parent()?;
        let contents = macos.parent()?;
        let bundle = contents.parent()?;
        (macos.file_name()? == "MacOS"
            && contents.file_name()? == "Contents"
            && bundle.extension()? == "app")
            .then(|| bundle.to_path_buf())
    }

    #[cfg(test)]
    pub fn set_quarantine(path: &Path) -> std::io::Result<()> {
        let p = CString::new(path.as_os_str().as_bytes())?;
        let value = b"0081;00000000;Safari;";
        // SAFETY: valid NUL-terminated strings and a buffer of the given length, all outliving the call.
        let r = unsafe {
            libc::setxattr(
                p.as_ptr(),
                QUARANTINE.as_ptr().cast(),
                value.as_ptr().cast(),
                value.len(),
                0,
                libc::XATTR_NOFOLLOW,
            )
        };
        if r == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }

    #[cfg(test)]
    pub fn has_quarantine(path: &Path) -> bool {
        let p = CString::new(path.as_os_str().as_bytes()).unwrap();
        // SAFETY: a size query (null buffer, length 0) on valid NUL-terminated strings.
        let r = unsafe {
            libc::getxattr(
                p.as_ptr(),
                QUARANTINE.as_ptr().cast(),
                std::ptr::null_mut(),
                0,
                0,
                libc::XATTR_NOFOLLOW,
            )
        };
        r >= 0
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use std::path::Path;

    pub fn strip_quarantine(_bundle: &Path) -> std::io::Result<usize> {
        Ok(0)
    }

    pub fn translocated(_exe: &Path) -> bool {
        false
    }

    pub fn installed_bundle(_exe: &Path) -> Option<std::path::PathBuf> {
        None
    }

    pub fn replaceable(_bundle: &Path) -> bool {
        true
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    /// A fake bundle in /tmp with the attribute on the folder, a nested file and a symlink: all of it goes,
    /// the symlink's target (outside the bundle) keeps its own.
    #[test]
    fn quarantine_is_removed_from_the_whole_bundle_and_not_through_symlinks() {
        let dir = tempfile::Builder::new()
            .prefix("cortex-t35-quarantine")
            .tempdir_in(crate::platform::paths::test_tmp())
            .unwrap();
        let app = dir.path().join("Cortex Tauri.app");
        let macos = app.join("Contents/MacOS");
        std::fs::create_dir_all(&macos).unwrap();
        let bin = macos.join("cortex-tauri");
        std::fs::write(&bin, b"bin").unwrap();
        let outside = dir.path().join("outside.txt");
        std::fs::write(&outside, b"x").unwrap();
        let link = app.join("Contents/link");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        for p in [&app, &bin, &outside] {
            imp::set_quarantine(p).unwrap();
        }
        imp::set_quarantine(&link).unwrap();
        assert!(imp::has_quarantine(&bin));
        assert_eq!(strip_quarantine(&app).unwrap(), 3);
        for p in [&app, &app.join("Contents"), &macos, &bin, &link] {
            assert!(!imp::has_quarantine(p), "{}", p.display());
        }
        assert!(
            imp::has_quarantine(&outside),
            "a symlink's target is not touched"
        );
        // Again: nothing left, not an error.
        assert_eq!(strip_quarantine(&app).unwrap(), 0);
    }

    #[test]
    fn a_translocated_app_is_recognised() {
        assert!(translocated(Path::new(
            "/private/var/folders/x/y/T/AppTranslocation/0A1B/d/Cortex Tauri.app/Contents/MacOS/cortex-tauri"
        )));
        assert!(!translocated(Path::new(
            "/Applications/Cortex Tauri.app/Contents/MacOS/cortex-tauri"
        )));
        assert_eq!(
            installed_bundle(Path::new("/Applications/Cortex Tauri.app/Contents/MacOS/cortex-tauri")),
            Some("/Applications/Cortex Tauri.app".into())
        );
        assert_eq!(installed_bundle(Path::new("/x/target/debug/cortex-tauri")), None);
    }

    #[test]
    fn a_bundle_in_a_folder_the_user_cannot_write_is_not_replaceable() {
        let dir = tempfile::Builder::new()
            .prefix("cortex-t35-replaceable")
            .tempdir_in(crate::platform::paths::test_tmp())
            .unwrap();
        let app = dir.path().join("Cortex Tauri.app");
        std::fs::create_dir_all(&app).unwrap();
        assert!(replaceable(&app));
        // /System is never writable by a user: a bundle there needs an administrator.
        assert!(!replaceable(Path::new("/System/Applications/Calculator.app")));
    }

    /// What About says for each (`updates::blocked_reason`).
    #[test]
    fn translocated_or_unreplaceable_apps_get_no_download() {
        use crate::updates::{blocked_reason, NOT_REPLACEABLE, TRANSLOCATED};
        let translocated =
            "/private/var/folders/x/T/AppTranslocation/ABC/d/Cortex Tauri.app/Contents/MacOS/cortex-tauri";
        assert_eq!(blocked_reason(Path::new(translocated)).as_deref(), Some(TRANSLOCATED));
        let system = "/System/Applications/Calculator.app/Contents/MacOS/Calculator";
        assert_eq!(blocked_reason(Path::new(system)).as_deref(), Some(NOT_REPLACEABLE));
    }
}
