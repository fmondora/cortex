//! Lock di istanza `<data>/.instance.lock`: `{ "app": "tauri", "pid": 123, "startedAt": "…" }`.
//!
//! Si crea solo se la cartella è scrivibile. Un'istanza Tauri tiene anche un `flock` esclusivo sul
//! file per tutta la vita del processo: è il kernel a dire se è viva, quindi niente corse fra due avvii
//! simultanei e niente falsi positivi se il pid di un'istanza morta viene riusato. Per un lock scritto
//! da chi non usa `flock` (l'app Swift, quando lo scriverà) conta il pid: vivo → sola lettura, morto →
//! si sostituisce. Si rimuove all'uscita, solo se è ancora nostro.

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
    /// Un'altra istanza viva tiene il lock.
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
    /// Il file aperto con il `flock`: chiuderlo rilascia il lock.
    file: Option<fs::File>,
}

pub fn lock_path(dir: &Path) -> PathBuf {
    dir.join(LOCK_FILE)
}

pub fn read_lock(dir: &Path) -> Option<LockInfo> {
    let bytes = fs::read(lock_path(dir)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// `flock(LOCK_EX | LOCK_NB)`: vero se l'abbiamo preso.
fn try_flock(file: &fs::File) -> bool {
    // SAFETY: fd valido per la durata della chiamata.
    unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 }
}

/// Il file aperto è ancora quello che sta al percorso? (Un'altra istanza può averlo rimosso nel frattempo.)
fn same_file(file: &fs::File, path: &Path) -> bool {
    match (file.metadata(), fs::metadata(path)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

fn io_err(e: std::io::Error) -> AcquireError {
    AcquireError::Io(CortexError::io("lock di istanza", &e))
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
                // Un'istanza Tauri viva lo tiene.
                let (app, pid) = read_lock(dir)
                    .map(|l| (l.app, l.pid))
                    .unwrap_or_else(|| ("tauri".into(), 0));
                return Err(AcquireError::Held { app, pid });
            }
            if !same_file(&file, &path) {
                // Il file bloccato è stato rimosso intanto: si riprova sul nuovo.
                continue;
            }
            // Un lock senza flock: di un'istanza Tauri morta (si sostituisce anche se il pid è stato
            // riusato) o di chi non usa flock, per cui conta il pid.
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
            "lock di istanza conteso, riprova".into(),
        )))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Rimuove il file (ancora sotto flock), solo se contiene il nostro pid, poi rilascia. Idempotente.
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
            fs::remove_file(&self.path).map_err(|e| CortexError::io("rimozione del lock", &e))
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
