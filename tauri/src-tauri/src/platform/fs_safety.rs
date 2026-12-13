//! Filesystem safety (I28, T27a–T27c): no-follow open, file identity, private folders and files,
//! executable flag, links.
//!
//! macOS: `O_NOFOLLOW`, identity = device + inode, `0700`/`0600` modes, the executable bit.
//! Windows (T27c): `FILE_FLAG_OPEN_REPARSE_POINT` and **any** reparse point refused (symbolic links
//! and junctions alike); identity = volume serial number + file index (`GetFileInformationByHandle`);
//! private = a protected DACL with one ACE granting the current user full control (files get it at
//! creation, folders when made private); no executable bit (hook scripts name their interpreter).
//! Compiled, not run.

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
    id_from_meta, id_of_file, is_executable, is_link, is_private, make_executable,
    make_private_dir, make_private_file, open_no_follow, open_private, script_interpreter,
};

/// Is the opened file the one whose identity was taken (`id_from_meta`) when its path was checked?
pub fn is_checked_file(opened: &File, opened_meta: &Metadata, checked: FileId) -> bool {
    id_of_file(opened, opened_meta).is_ok_and(|id| id == checked)
}

/// Is the opened file (`opened`, its metadata `opened_meta`) the one at `path` now (its metadata
/// `checked`, taken with or without following a link)? On Windows the identity of `path` is read
/// at this call: to compare with an earlier check use [`is_checked_file`].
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

/// T34's guard of Cortex's own files (`owned.rs`; moved here by T32a, unchanged): the permission bits a
/// file is put back with. Unix: `mode & 0o7777`; elsewhere: the read-only flag.
#[cfg(unix)]
pub fn perm_bits(m: &Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    m.permissions().mode() & 0o7777
}

#[cfg(not(unix))]
pub fn perm_bits(m: &Metadata) -> u32 {
    u32::from(m.permissions().readonly())
}

/// Puts back the bits [`perm_bits`] read (errors ignored). Elsewhere than Unix: nothing.
#[cfg(unix)]
pub fn set_perm_bits(p: &Path, bits: u32) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(bits));
}

#[cfg(not(unix))]
pub fn set_perm_bits(_p: &Path, _bits: u32) {}

/// A file's change stamp beyond its size and time: `(ctime, ctime_nsec, inode)`. `None` without a
/// ctime (elsewhere than Unix): never trusted, every check reads the file.
#[cfg(unix)]
pub fn change_stamp(m: &Metadata) -> Option<(i64, i64, u64)> {
    use std::os::unix::fs::MetadataExt;
    Some((m.ctime(), m.ctime_nsec(), m.ino()))
}

#[cfg(not(unix))]
pub fn change_stamp(_m: &Metadata) -> Option<(i64, i64, u64)> {
    None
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

    /// A symbolic link at `path` (not followed).
    pub fn is_link(path: &Path) -> bool {
        std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
    }

    /// The program that runs a shell script Cortex writes (`None`: the script runs by itself).
    pub fn script_interpreter() -> Option<&'static str> {
        None
    }

    /// Some executable bit is set (`mode & 0o111`), from metadata already read.
    pub fn is_executable(meta: &Metadata, _path: &Path) -> bool {
        meta.permissions().mode() & 0o111 != 0
    }
}

#[cfg(windows)]
mod imp {
    use super::{FileId, PrivateOpen};
    use std::ffi::c_void;
    use std::fs::{File, Metadata, OpenOptions};
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use std::path::Path;
    use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        GetNamedSecurityInfoW, SetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::{
        AclSizeInformation, EqualSid, GetAce, GetAclInformation, GetSecurityDescriptorControl,
        GetSecurityDescriptorDacl, GetTokenInformation, TokenUser, ACCESS_ALLOWED_ACE, ACE_HEADER,
        ACL, ACL_SIZE_INFORMATION, DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
        PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, SE_DACL_PROTECTED, TOKEN_QUERY, TOKEN_USER,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, CREATE_ALWAYS,
        CREATE_NEW, FILE_APPEND_DATA, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_GENERIC_WRITE, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
        FILE_SHARE_WRITE, FILE_WRITE_DATA, OPEN_ALWAYS,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn reparse_refused() -> std::io::Error {
        std::io::Error::other("a symbolic link or junction (reparse point) is not followed")
    }

    fn info(h: HANDLE) -> std::io::Result<BY_HANDLE_FILE_INFORMATION> {
        // SAFETY: a valid handle and a correctly sized output struct.
        unsafe {
            let mut i: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
            if GetFileInformationByHandle(h, &mut i) == 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(i)
        }
    }

    fn id_of(i: &BY_HANDLE_FILE_INFORMATION) -> FileId {
        FileId {
            dev: i.dwVolumeSerialNumber as u64,
            ino: ((i.nFileIndexHigh as u64) << 32) | i.nFileIndexLow as u64,
        }
    }

    /// Volume serial number + file index of the file at `path` (a link itself when `follow` is
    /// false), read through a handle opened only to query attributes. Unlike macOS (where the
    /// identity is in `meta`) this looks the path up again, so callers that check a path and open
    /// it later take the identity **when they check** (`chat::attachments`); and the file found
    /// must still be the one `meta` describes (link or not, folder or not, same creation time),
    /// or the answer is an error.
    pub fn id_from_meta(meta: &Metadata, path: &Path, follow: bool) -> std::io::Result<FileId> {
        let mut flags = FILE_FLAG_BACKUP_SEMANTICS;
        if !follow {
            flags |= FILE_FLAG_OPEN_REPARSE_POINT;
        }
        let f = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(flags)
            .open(path)?;
        let i = info(f.as_raw_handle() as HANDLE)?;
        let kind = FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY;
        let created = ((i.ftCreationTime.dwHighDateTime as u64) << 32)
            | i.ftCreationTime.dwLowDateTime as u64;
        if i.dwFileAttributes & kind != meta.file_attributes() & kind
            || created != meta.creation_time()
        {
            return Err(std::io::Error::other(
                "the file changed after it was checked",
            ));
        }
        Ok(id_of(&i))
    }

    pub fn id_of_file(file: &File, _meta: &Metadata) -> std::io::Result<FileId> {
        Ok(id_of(&info(file.as_raw_handle() as HANDLE)?))
    }

    /// Opens the reparse point itself (`FILE_FLAG_OPEN_REPARSE_POINT`), then refuses it if it is one.
    pub fn open_no_follow(opts: &mut OpenOptions, path: &Path) -> std::io::Result<File> {
        let f = opts
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)?;
        if info(f.as_raw_handle() as HANDLE)?.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(reparse_refused());
        }
        Ok(f)
    }

    /// A symbolic link, a junction or any other reparse point at `path`.
    pub fn is_link(path: &Path) -> bool {
        std::fs::symlink_metadata(path)
            .is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
    }

    /// Hook scripts run through `sh` (Git for Windows, which Claude Code uses for its hooks).
    pub fn script_interpreter() -> Option<&'static str> {
        Some("sh")
    }

    /* ---------- The current user's private DACL ---------- */

    /// The current user's SID as a string (`S-1-5-21-…`).
    fn user_sid_string() -> std::io::Result<String> {
        // SAFETY: token queried into a buffer of the size it asks for; handles and strings freed.
        unsafe {
            let mut tok: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok) == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let mut len = 0u32;
            GetTokenInformation(tok, TokenUser, std::ptr::null_mut(), 0, &mut len);
            let mut buf = vec![0u64; (len as usize).div_ceil(8)];
            let ok = GetTokenInformation(
                tok,
                TokenUser,
                buf.as_mut_ptr() as *mut c_void,
                len,
                &mut len,
            );
            CloseHandle(tok);
            if ok == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let user = &*(buf.as_ptr() as *const TOKEN_USER);
            let mut s: *mut u16 = std::ptr::null_mut();
            if ConvertSidToStringSidW(user.User.Sid, &mut s) == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let n = (0..).take_while(|&i| *s.add(i) != 0).count();
            let out = String::from_utf16_lossy(std::slice::from_raw_parts(s, n));
            LocalFree(s as *mut c_void);
            Ok(out)
        }
    }

    /// A self-relative security descriptor: protected DACL, one ACE, current user, full control.
    struct PrivateSd(PSECURITY_DESCRIPTOR);

    impl PrivateSd {
        fn new(folder: bool) -> std::io::Result<PrivateSd> {
            let sid = user_sid_string()?;
            // P = protected (no inheritance from the parent); OICI = folders pass it to what they hold.
            let inherit = if folder { "OICI" } else { "" };
            let sddl: Vec<u16> = format!("D:P(A;{inherit};FA;;;{sid})")
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            // SAFETY: a NUL-terminated SDDL string; the descriptor is freed in Drop.
            let ok = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    sddl.as_ptr(),
                    SDDL_REVISION_1,
                    &mut sd,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(PrivateSd(sd))
        }

        fn dacl(&self) -> std::io::Result<*mut ACL> {
            let (mut present, mut defaulted) = (0, 0);
            let mut acl: *mut ACL = std::ptr::null_mut();
            // SAFETY: a valid descriptor; the ACL points inside it.
            if unsafe { GetSecurityDescriptorDacl(self.0, &mut present, &mut acl, &mut defaulted) }
                == 0
                || acl.is_null()
            {
                return Err(std::io::Error::last_os_error());
            }
            Ok(acl)
        }
    }

    impl Drop for PrivateSd {
        fn drop(&mut self) {
            // SAFETY: allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW.
            unsafe { LocalFree(self.0) };
        }
    }

    fn set_private(path: &Path, folder: bool) -> std::io::Result<()> {
        let sd = PrivateSd::new(folder)?;
        let acl = sd.dacl()?;
        let w = wide(path);
        // SAFETY: a NUL-terminated path and an ACL that lives in `sd` for the call.
        let rc = unsafe {
            SetNamedSecurityInfoW(
                w.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                acl,
                std::ptr::null(),
            )
        };
        if rc != 0 {
            return Err(std::io::Error::from_raw_os_error(rc as i32));
        }
        Ok(())
    }

    /// Opens a private file: created with the private DACL already in place (no window where the
    /// default ACL applies). An existing file keeps its ACL, as an existing file keeps its mode.
    pub fn open_private(path: &Path, how: PrivateOpen) -> std::io::Result<File> {
        let sd = PrivateSd::new(false)?;
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: 0,
        };
        let access = if how.append {
            (FILE_GENERIC_WRITE & !FILE_WRITE_DATA) | FILE_APPEND_DATA
        } else {
            FILE_GENERIC_WRITE
        };
        let disposition = if how.create_new {
            CREATE_NEW
        } else if how.truncate {
            CREATE_ALWAYS
        } else {
            OPEN_ALWAYS
        };
        let mut flags = FILE_ATTRIBUTE_NORMAL;
        if how.no_follow {
            flags |= FILE_FLAG_OPEN_REPARSE_POINT;
        }
        let w = wide(path);
        // SAFETY: a NUL-terminated path, security attributes that live for the call.
        let h = unsafe {
            CreateFileW(
                w.as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                &sa,
                disposition,
                flags,
                std::ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: a handle we own from now on.
        let f = unsafe { File::from_raw_handle(h) };
        if how.no_follow
            && info(f.as_raw_handle() as HANDLE)?.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT
                != 0
        {
            return Err(reparse_refused());
        }
        Ok(f)
    }

    /// The folder's DACL replaced with the private one (protected, one ACE, inherited by what it
    /// holds). Created before (`create_dir_all`), as on macOS before `chmod`.
    pub fn make_private_dir(path: &Path) -> std::io::Result<()> {
        set_private(path, true)
    }

    pub fn make_private_file(path: &Path) -> std::io::Result<()> {
        set_private(path, false)
    }

    /// The allowed ACEs of `path`'s DACL: (count, all for the current user), and whether the DACL
    /// is protected. `None` if it cannot be read or there is no DACL (everyone has access).
    pub(crate) fn dacl_summary(path: &Path) -> Option<(u32, bool, bool)> {
        let user = PrivateSd::new(false).ok()?;
        // The user's SID, from the one-ACE descriptor built above.
        let user_acl = user.dacl().ok()?;
        let w = wide(path);
        // SAFETY: GetNamedSecurityInfoW allocates the descriptor (freed below); ACEs are read
        // inside the ACL it points to; the user ACE's SID lives in `user`.
        unsafe {
            let mut acl: *mut ACL = std::ptr::null_mut();
            let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            let rc = GetNamedSecurityInfoW(
                w.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut acl,
                std::ptr::null_mut(),
                &mut sd,
            );
            if rc != 0 {
                return None;
            }
            let result = (|| {
                if acl.is_null() {
                    return None;
                }
                let mut user_ace: *mut c_void = std::ptr::null_mut();
                if GetAce(user_acl, 0, &mut user_ace) == 0 {
                    return None;
                }
                let user_sid = &(*(user_ace as *const ACCESS_ALLOWED_ACE)).SidStart as *const u32
                    as *mut c_void;
                let mut size: ACL_SIZE_INFORMATION = std::mem::zeroed();
                if GetAclInformation(
                    acl,
                    &mut size as *mut _ as *mut c_void,
                    std::mem::size_of::<ACL_SIZE_INFORMATION>() as u32,
                    AclSizeInformation,
                ) == 0
                {
                    return None;
                }
                let mut allowed = 0u32;
                let mut all_user = true;
                for i in 0..size.AceCount {
                    let mut ace: *mut c_void = std::ptr::null_mut();
                    if GetAce(acl, i, &mut ace) == 0 {
                        return None;
                    }
                    let header = &*(ace as *const ACE_HEADER);
                    if header.AceType == ACCESS_ALLOWED_ACE_TYPE {
                        allowed += 1;
                        let ace_sid = &(*(ace as *const ACCESS_ALLOWED_ACE)).SidStart as *const u32
                            as *mut c_void;
                        if EqualSid(ace_sid, user_sid) == 0 {
                            all_user = false;
                        }
                    } else {
                        // Any other ACE kind (deny, audit, object ACEs) is not «only the user».
                        all_user = false;
                    }
                }
                let (mut control, mut rev) = (0u16, 0u32);
                GetSecurityDescriptorControl(sd, &mut control, &mut rev);
                Some((allowed, all_user, control & SE_DACL_PROTECTED != 0))
            })();
            LocalFree(sd);
            result
        }
    }

    /// Only the current user has access: a protected DACL whose allowed ACEs are all the user's.
    pub fn is_private(_meta: &Metadata, path: &Path) -> bool {
        matches!(dacl_summary(path), Some((n, true, true)) if n >= 1)
    }

    /// No executable bit on Windows: scripts run through their interpreter.
    pub fn make_executable(_path: &Path) -> std::io::Result<()> {
        Ok(())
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

/// Windows (T27c, CI only): reparse points refused, identity across hard links, private DACL.
#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use std::fs::OpenOptions;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "cortex-t27c-{name}-{}-{}",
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
    fn a_junction_is_refused() {
        let d = scratch("junction");
        let target = d.join("target");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("f.txt"), "x").unwrap();
        let link = d.join("link");
        let ok = std::process::Command::new("cmd")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "mklink /J failed");
        assert!(is_link(&link));
        assert!(!is_link(&target));
        assert!(open_no_follow(OpenOptions::new().read(true), &link).is_err());
        assert!(open_no_follow(OpenOptions::new().read(true), &target).is_ok());
        let meta = std::fs::symlink_metadata(&link).unwrap();
        let target_meta = std::fs::metadata(&target).unwrap();
        assert_ne!(
            id_from_meta(&meta, &link, false).unwrap(),
            id_from_meta(&target_meta, &target, true).unwrap()
        );
        // The junction's metadata does not describe its target: no identity for it.
        assert!(id_from_meta(&meta, &target, true).is_err());
        std::fs::remove_dir(&link).unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Creating a symbolic link needs a privilege (or Developer Mode): without it the case is
    /// reported as untested, not passed silently; in CI (`CI` set, the runner is an administrator) it
    /// fails (review fix T27 N9).
    #[test]
    fn a_symbolic_link_is_refused() {
        let d = scratch("symlink");
        let target = d.join("target.txt");
        std::fs::write(&target, "x").unwrap();
        let link = d.join("link.txt");
        if let Err(e) = std::os::windows::fs::symlink_file(&target, &link) {
            let _ = std::fs::remove_dir_all(&d);
            assert!(
                std::env::var_os("CI").is_none(),
                "no symbolic link could be created in CI: {e}"
            );
            eprintln!("UNTESTED: no privilege to create a symbolic link ({e})");
            let _ = std::fs::remove_dir_all(&d);
            return;
        }
        assert!(is_link(&link));
        assert!(open_no_follow(OpenOptions::new().read(true), &link).is_err());
        assert!(open_private(
            &link,
            PrivateOpen {
                append: true,
                truncate: false,
                create_new: false,
                no_follow: true
            }
        )
        .is_err());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "x");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn two_paths_to_one_file_have_one_identity() {
        let d = scratch("identity");
        let a = d.join("a.txt");
        let b = d.join("b.txt");
        let c = d.join("c.txt");
        std::fs::write(&a, "x").unwrap();
        std::fs::write(&c, "x").unwrap();
        std::fs::hard_link(&a, &b).unwrap();
        let ma = std::fs::metadata(&a).unwrap();
        let mb = std::fs::metadata(&b).unwrap();
        let ia = id_from_meta(&ma, &a, true).unwrap();
        assert_eq!(ia, id_from_meta(&mb, &b, true).unwrap());
        let mc = std::fs::metadata(&c).unwrap();
        let ic = id_from_meta(&mc, &c, true).unwrap();
        assert_ne!(ia, ic);
        let f = std::fs::File::open(&b).unwrap();
        assert_eq!(id_of_file(&f, &mb).unwrap(), ia);
        assert!(same_file(&f, &mb, &a, &ma, true));
        assert!(is_checked_file(&f, &mb, ia));
        drop(f);
        // Checked, then swapped before the open: the opened file is not the one checked.
        std::fs::remove_file(&b).unwrap();
        std::fs::rename(&c, &b).unwrap();
        let f = std::fs::File::open(&b).unwrap();
        let mf = f.metadata().unwrap();
        assert!(!is_checked_file(&f, &mf, ia));
        assert!(is_checked_file(&f, &mf, ic));
        drop(f);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_private_folder_has_one_ace_for_the_current_user() {
        let d = scratch("private");
        let dir = d.join("p");
        std::fs::create_dir(&dir).unwrap();
        let meta = std::fs::metadata(&dir).unwrap();
        assert!(!is_private(&meta, &dir));
        make_private_dir(&dir).unwrap();
        assert_eq!(imp::dacl_summary(&dir), Some((1, true, true)));
        assert!(is_private(&meta, &dir));
        let file = dir.join("f.json");
        let f = open_private(
            &file,
            PrivateOpen {
                append: false,
                truncate: false,
                create_new: true,
                no_follow: true,
            },
        )
        .unwrap();
        drop(f);
        assert_eq!(imp::dacl_summary(&file), Some((1, true, true)));
        let loose = d.join("loose.txt");
        std::fs::write(&loose, "x").unwrap();
        make_private_file(&loose).unwrap();
        assert_eq!(imp::dacl_summary(&loose), Some((1, true, true)));
        let _ = std::fs::remove_dir_all(&d);
    }
}
