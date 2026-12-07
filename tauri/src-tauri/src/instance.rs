//! Instance lock `<data>/.instance.lock`: `{ "app": "tauri", "pid": 123, "startedAt": "…" }`.
//!
//! Created only if the folder is writable. A Tauri instance also holds an exclusive `flock` on the file
//! for the whole life of the process: the kernel says whether it is alive, so no races between two
//! simultaneous launches and no false positives if a dead instance's pid is reused. For a lock written
//! by someone not using `flock` (the Swift app, when it writes one) the pid counts: alive → read-only,
//! dead → replaced. Removed on exit, only if it is still ours.

use crate::data_dir::ProcessProbe;
use crate::error::{CortexError, CortexResult};
use crate::json_io;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Seek, SeekFrom, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

pub const LOCK_FILE: &str = ".instance.lock";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockInfo {
    pub app: String,
    pub pid: u32,
    pub started_at: String,
}

#[derive(Debug)]
pub enum AcquireError {
    /// Another live instance holds the lock.
    Held {
        app: String,
        pid: u32,
    },
    Io(CortexError),
}

#[derive(Debug)]
pub struct InstanceLock {
    path: PathBuf,
    pid: u32,
    /// The file opened with the `flock`: closing it releases the lock.
    file: Option<fs::File>,
}

pub fn lock_path(dir: &Path) -> PathBuf {
    dir.join(LOCK_FILE)
}

pub fn read_lock(dir: &Path) -> Option<LockInfo> {
    let bytes = fs::read(lock_path(dir)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// `flock(LOCK_EX | LOCK_NB)`: true if we took it.
fn try_flock(file: &fs::File) -> bool {
    // SAFETY: fd valid for the duration of the call.
    unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 }
}

/// Is the open file still the one at the path? (Another instance may have removed it meanwhile.)
fn same_file(file: &fs::File, path: &Path) -> bool {
    match (file.metadata(), fs::metadata(path)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

fn io_err(e: std::io::Error) -> AcquireError {
    AcquireError::Io(CortexError::io("instance lock", &e))
}

impl InstanceLock {
    pub fn acquire(dir: &Path, probe: &dyn ProcessProbe) -> Result<Self, AcquireError> {
        let path = lock_path(dir);
        let own = probe.own_pid();
        let info = LockInfo {
            app: "tauri".into(),
            pid: own,
            started_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        };
        let bytes = json_io::to_swift_json(&info).map_err(AcquireError::Io)?;

        for _ in 0..5 {
            let mut file = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&path)
                .map_err(io_err)?;
            if !try_flock(&file) {
                // A live Tauri instance holds it.
                let (app, pid) = read_lock(dir)
                    .map(|l| (l.app, l.pid))
                    .unwrap_or_else(|| ("tauri".into(), 0));
                return Err(AcquireError::Held { app, pid });
            }
            if !same_file(&file, &path) {
                // The locked file was removed meanwhile: retry on the new one.
                continue;
            }
            // A lock without flock: from a dead Tauri instance (replaced even if the pid was reused) or
            // from someone not using flock, for whom the pid counts.
            if let Some(existing) = read_lock(dir) {
                if existing.app != "tauri" && existing.pid != own && probe.pid_alive(existing.pid) {
                    return Err(AcquireError::Held {
                        app: existing.app,
                        pid: existing.pid,
                    });
                }
            }
            file.set_len(0).map_err(io_err)?;
            file.seek(SeekFrom::Start(0)).map_err(io_err)?;
            file.write_all(&bytes).map_err(io_err)?;
            file.sync_all().map_err(io_err)?;
            return Ok(InstanceLock {
                path,
                pid: own,
                file: Some(file),
            });
        }
        Err(AcquireError::Io(CortexError::Io(
            "instance lock contended, try again".into(),
        )))
    }

    /// Would [`InstanceLock::acquire`] succeed now? Without side effects (T20a `--dry-run`): an
    /// existing lock file is opened for reading and writing like `acquire` does, but never created nor
    /// written; the `flock` is tried and released at once.
    pub fn probe(dir: &Path, probe: &dyn ProcessProbe) -> Result<(), AcquireError> {
        let path = lock_path(dir);
        let file = match fs::OpenOptions::new().read(true).write(true).open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(io_err(e)),
        };
        if !try_flock(&file) {
            let (app, pid) = read_lock(dir)
                .map(|l| (l.app, l.pid))
                .unwrap_or_else(|| ("tauri".into(), 0));
            return Err(AcquireError::Held { app, pid });
        }
        drop(file);
        match read_lock(dir) {
            Some(existing)
                if existing.app != "tauri"
                    && existing.pid != probe.own_pid()
                    && probe.pid_alive(existing.pid) =>
            {
                Err(AcquireError::Held {
                    app: existing.app,
                    pid: existing.pid,
                })
            }
            _ => Ok(()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Removes the file (still under flock), only if it contains our pid, then releases. Idempotent.
    pub fn release(&mut self) -> CortexResult<()> {
        let Some(file) = self.file.take() else {
            return Ok(());
        };
        let ours = same_file(&file, &self.path)
            && fs::read(&self.path)
                .ok()
                .and_then(|b| serde_json::from_slice::<LockInfo>(&b).ok())
                .is_some_and(|l| l.pid == self.pid);
        let res = if ours {
            fs::remove_file(&self.path).map_err(|e| CortexError::io("removing the lock", &e))
        } else {
            Ok(())
        };
        drop(file);
        res
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        let _ = self.release();
    }
}
