//! Where the data lives and whether it can be written.
//!
//! Path: `CORTEX_DATA_DIR` (with `~` expanded, normalized) or `$HOME/Library/Application Support/Cortex`,
//! read from `$HOME` so the tests can redirect it. The real folder is protected: without
//! `CORTEX_DATA_DIR` it opens read-only, unless `CORTEX_WRITE_REAL_DATA=1` or the handover marker
//! (T8, `passaggio.rs`, after a verified backup), and never anyway if the Swift app is open or another
//! instance holds the lock.

use crate::instance::{AcquireError, InstanceLock};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

pub const ENV_DATA_DIR: &str = "CORTEX_DATA_DIR";
pub const ENV_WRITE_REAL: &str = "CORTEX_WRITE_REAL_DATA";

/// The environment variables that matter, read once (the tests build them by hand).
#[derive(Debug, Clone, Default)]
pub struct EnvSnapshot {
    pub home: Option<PathBuf>,
    pub data_dir: Option<String>,
    pub write_real: bool,
    /// Current folder, for relative paths in `CORTEX_DATA_DIR`.
    pub cwd: Option<PathBuf>,
    /// The user's home according to the system (not `$HOME`): its real folder is protected too.
    pub account_home: Option<PathBuf>,
}

impl EnvSnapshot {
    pub fn from_process() -> Self {
        EnvSnapshot {
            home: std::env::var_os("HOME")
                .filter(|h| !h.is_empty())
                .map(PathBuf::from),
            data_dir: std::env::var(ENV_DATA_DIR).ok(),
            write_real: std::env::var(ENV_WRITE_REAL).is_ok_and(|v| v.trim() == "1"),
            cwd: std::env::current_dir().ok(),
            account_home: account_home(),
        }
    }
}

/// The user's home from `getpwuid_r`, independent of `$HOME`.
fn account_home() -> Option<PathBuf> {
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

/// Why the folder is read-only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ReadonlyReason {
    /// Real folder without `CORTEX_WRITE_REAL_DATA=1`.
    RealDataProtected,
    /// Another instance (Tauri or Swift) holds `.instance.lock` and is alive.
    OtherInstance { app: String, pid: u32 },
    /// The Swift app is open on the real folder.
    SwiftAppRunning,
    /// The folder cannot be created or written.
    NotWritable,
}

impl ReadonlyReason {
    pub fn kind(&self) -> &'static str {
        match self {
            ReadonlyReason::RealDataProtected => "realDataProtected",
            ReadonlyReason::OtherInstance { .. } => "otherInstance",
            ReadonlyReason::SwiftAppRunning => "swiftAppRunning",
            ReadonlyReason::NotWritable => "notWritable",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataDirInfo {
    pub path: PathBuf,
    pub isolated: bool,
    pub writable: bool,
    pub readonly_reason: Option<ReadonlyReason>,
}

/// What is observed about processes. Never signals: read-only.
pub trait ProcessProbe {
    /// Is the Swift app (`…/Cortex.app/Contents/MacOS/Cortex`) running?
    fn swift_app_running(&self) -> bool;
    /// Does the process exist? (`kill(pid, 0)`, which sends no signal.)
    fn pid_alive(&self, pid: u32) -> bool;
    fn own_pid(&self) -> u32;
}

/// The real probe: `ps` for the Swift app, `kill(pid, 0)` for pids.
pub struct SystemProbe;

impl ProcessProbe for SystemProbe {
    fn swift_app_running(&self) -> bool {
        match std::process::Command::new("/bin/ps")
            .args(["-axo", "pid=,comm="])
            .output()
        {
            Ok(out) if out.status.success() => {
                swift_app_in_ps_output(&String::from_utf8_lossy(&out.stdout))
            }
            // If it cannot look, choose caution: as if it were open.
            _ => true,
        }
    }

    fn pid_alive(&self, pid: u32) -> bool {
        pid_alive(pid)
    }

    fn own_pid(&self) -> u32 {
        std::process::id()
    }
}

/// `kill(pid, 0)`: 0 or `EPERM` = alive, `ESRCH` = dead. No signal is sent.
pub fn pid_alive(pid: u32) -> bool {
    if pid == 0 || pid > i32::MAX as u32 {
        return false;
    }
    // SAFETY: kill with signal 0 only checks that the process exists.
    let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
    rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// Looks for the Swift app's executable in the output of `ps -axo pid=,comm=`.
pub fn swift_app_in_ps_output(output: &str) -> bool {
    output.lines().any(|line| {
        let line = line.trim();
        let comm = line
            .split_once(char::is_whitespace)
            .map(|(_, c)| c.trim())
            .unwrap_or(line);
        comm.ends_with("Cortex.app/Contents/MacOS/Cortex")
    })
}

/// Expands `~` and normalizes the path without touching the disk (like `standardizedFileURL`).
/// `None` if `$HOME` is needed to expand `~` and is not there.
pub fn expand_and_normalize(raw: &str, home: Option<&Path>, cwd: Option<&Path>) -> Option<PathBuf> {
    let raw = raw.trim();
    let expanded: PathBuf = if raw == "~" {
        home?.to_path_buf()
    } else if let Some(rest) = raw.strip_prefix("~/") {
        home?.join(rest)
    } else {
        PathBuf::from(raw)
    };
    let absolute = if expanded.is_absolute() {
        expanded
    } else {
        cwd?.join(&expanded)
    };
    let mut out = PathBuf::new();
    for comp in absolute.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    Some(out)
}

/// The real folder under a home.
pub fn real_dir(home: &Path) -> PathBuf {
    home.join("Library/Application Support/Cortex")
}

/// The path resolved on disk even if it does not exist yet: the nearest existing ancestor is
/// canonicalized (symlinks included) and the rest is reattached.
fn canonical_lenient(path: &Path) -> PathBuf {
    let mut existing = path.to_path_buf();
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if let Ok(c) = existing.canonicalize() {
            return rest.iter().rev().fold(c, |acc, r| acc.join(r));
        }
        match (
            existing.file_name().map(|n| n.to_os_string()),
            existing.parent(),
        ) {
            (Some(name), Some(parent)) => {
                rest.push(name);
                existing = parent.to_path_buf();
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// True if `path` is the real folder of one of the homes, or is inside it (also through a symlink).
pub fn is_within_real(path: &Path, homes: &[&Path]) -> bool {
    let target = canonical_lenient(path);
    homes.iter().any(|h| {
        let real = real_dir(h);
        path.starts_with(&real) || target.starts_with(canonical_lenient(&real))
    })
}

/// T11: the folder is under `/tmp`, `/private/tmp` or `$TMPDIR`: projects, chats and state are lost when
/// the Mac restarts. The path is checked as it is and resolved (symlinks included).
pub fn is_temporary(path: &Path, tmpdir: Option<&Path>) -> bool {
    if !path.is_absolute() {
        return false;
    }
    let mut roots: Vec<PathBuf> = vec!["/tmp".into(), "/private/tmp".into()];
    if let Some(t) = tmpdir.filter(|t| t.is_absolute() && t.components().count() > 1) {
        roots.push(t.to_path_buf());
        roots.push(canonical_lenient(t));
    }
    let resolved = canonical_lenient(path);
    roots
        .iter()
        .any(|r| path.starts_with(r) || resolved.starts_with(r))
}

/// The path and whether it is isolated. `None` if it is unknown where it is (no `$HOME` for the real
/// one or for `~`). A `CORTEX_DATA_DIR` pointing to the real folder (or inside it) is **not** isolated.
pub fn resolve_path(env: &EnvSnapshot) -> Option<(PathBuf, bool)> {
    if let Some(raw) = env.data_dir.as_deref().filter(|r| !r.trim().is_empty()) {
        let p = expand_and_normalize(raw, env.home.as_deref(), env.cwd.as_deref())?;
        let homes: Vec<&Path> = [env.home.as_deref(), env.account_home.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        let isolated = !is_within_real(&p, &homes);
        return Some((p, isolated));
    }
    let home = env.home.as_ref()?;
    Some((real_dir(home), false))
}

/// Who turns on writing to the real folder: `CORTEX_WRITE_REAL_DATA=1` or the handover marker (T8,
/// `passaggio.rs`). On the isolated folder nobody does (it is always written).
pub fn write_source(
    env: &EnvSnapshot,
    path: &Path,
    isolated: bool,
) -> Option<crate::passaggio::WriteSource> {
    use crate::passaggio::{marker_allows, WriteSource};
    if isolated {
        None
    } else if env.write_real {
        Some(WriteSource::Env)
    } else if marker_allows(path) {
        Some(WriteSource::Passaggio)
    } else {
        None
    }
}

/// What [`open`] would decide, without side effects (T20a `--dry-run`): no folder is created, no
/// lock is taken or written. An isolated folder that does not exist yet counts as writable (`open`
/// would create it).
pub fn check(env: &EnvSnapshot, probe: &dyn ProcessProbe) -> DataDirInfo {
    let Some((path, isolated)) = resolve_path(env) else {
        return DataDirInfo {
            path: PathBuf::new(),
            isolated: false,
            writable: false,
            readonly_reason: Some(ReadonlyReason::NotWritable),
        };
    };
    let info = |reason: Option<ReadonlyReason>| DataDirInfo {
        path: path.clone(),
        isolated,
        writable: reason.is_none(),
        readonly_reason: reason,
    };
    if isolated {
        // `open` creates it: the nearest existing ancestor must be a writable folder.
        let mut existing = path.as_path();
        while !existing.exists() {
            match existing.parent() {
                Some(p) => existing = p,
                None => return info(Some(ReadonlyReason::NotWritable)),
            }
        }
        if !existing.is_dir() || !can_write(existing) {
            return info(Some(ReadonlyReason::NotWritable));
        }
    } else {
        if write_source(env, &path, isolated).is_none() {
            return info(Some(ReadonlyReason::RealDataProtected));
        }
        if probe.swift_app_running() {
            return info(Some(ReadonlyReason::SwiftAppRunning));
        }
        if !path.is_dir() || !can_write(&path) {
            return info(Some(ReadonlyReason::NotWritable));
        }
    }
    if !path.is_dir() {
        return info(None);
    }
    match InstanceLock::probe(&path, probe) {
        Ok(()) => info(None),
        Err(AcquireError::Held { app, pid }) => {
            info(Some(ReadonlyReason::OtherInstance { app, pid }))
        }
        Err(AcquireError::Io(_)) => info(Some(ReadonlyReason::NotWritable)),
    }
}

/// `access(W_OK)`: may this process create files in the folder? Writes nothing.
fn can_write(dir: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: a valid NUL-terminated path for the duration of the call.
    unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
}

/// Opens the data folder: decides whether it is writable and, if so, takes the instance lock.
pub fn open(env: &EnvSnapshot, probe: &dyn ProcessProbe) -> (DataDirInfo, Option<InstanceLock>) {
    let Some((path, isolated)) = resolve_path(env) else {
        let info = DataDirInfo {
            path: PathBuf::new(),
            isolated: false,
            writable: false,
            readonly_reason: Some(ReadonlyReason::NotWritable),
        };
        return (info, None);
    };
    let readonly = |reason| {
        (
            DataDirInfo {
                path: path.clone(),
                isolated,
                writable: false,
                readonly_reason: Some(reason),
            },
            None,
        )
    };

    if isolated {
        if std::fs::create_dir_all(&path).is_err() {
            return readonly(ReadonlyReason::NotWritable);
        }
    } else {
        if write_source(env, &path, isolated).is_none() {
            return readonly(ReadonlyReason::RealDataProtected);
        }
        if probe.swift_app_running() {
            return readonly(ReadonlyReason::SwiftAppRunning);
        }
        // The real folder is not created: if it is missing, the Swift app creates it.
        if !path.is_dir() {
            return readonly(ReadonlyReason::NotWritable);
        }
    }

    match InstanceLock::acquire(&path, probe) {
        Ok(lock) => (
            DataDirInfo {
                path: path.clone(),
                isolated,
                writable: true,
                readonly_reason: None,
            },
            Some(lock),
        ),
        Err(AcquireError::Held { app, pid }) => {
            readonly(ReadonlyReason::OtherInstance { app, pid })
        }
        Err(AcquireError::Io(_)) => readonly(ReadonlyReason::NotWritable),
    }
}
