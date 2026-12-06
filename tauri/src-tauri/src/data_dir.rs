//! Dove stanno i dati e se si possono scrivere.
//!
//! Percorso: `CORTEX_DATA_DIR` (con `~` espanso, normalizzato) oppure
//! `$HOME/Library/Application Support/Cortex`, letto da `$HOME` così i test possono reindirizzarlo.
//! La cartella reale è protetta: senza `CORTEX_DATA_DIR` si apre in sola lettura, salvo
//! `CORTEX_WRITE_REAL_DATA=1` o il marcatore del passaggio (T8, `passaggio.rs`, dopo un backup
//! verificato), e comunque mai se l'app Swift è aperta o un'altra istanza tiene il lock.

use crate::instance::{AcquireError, InstanceLock};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

pub const ENV_DATA_DIR: &str = "CORTEX_DATA_DIR";
pub const ENV_WRITE_REAL: &str = "CORTEX_WRITE_REAL_DATA";

/// Le variabili d'ambiente che contano, lette una volta (i test le costruiscono a mano).
#[derive(Debug, Clone, Default)]
pub struct EnvSnapshot {
    pub home: Option<PathBuf>,
    pub data_dir: Option<String>,
    pub write_real: bool,
    /// Cartella corrente, per i percorsi relativi in `CORTEX_DATA_DIR`.
    pub cwd: Option<PathBuf>,
    /// La home dell'utente secondo il sistema (non `$HOME`): anche la sua cartella reale è protetta.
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

/// La home dell'utente da `getpwuid_r`, indipendente da `$HOME`.
fn account_home() -> Option<PathBuf> {
    use std::ffi::CStr;
    use std::os::unix::ffi::OsStrExt;
    let mut buf = vec![0 as libc::c_char; 4096];
    // SAFETY: passwd è inizializzata da getpwuid_r; buf vive fino alla copia del percorso.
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

/// Perché la cartella è in sola lettura.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ReadonlyReason {
    /// Cartella reale senza `CORTEX_WRITE_REAL_DATA=1`.
    RealDataProtected,
    /// Un'altra istanza (Tauri o Swift) tiene `.instance.lock` ed è viva.
    OtherInstance { app: String, pid: u32 },
    /// L'app Swift è aperta sulla cartella reale.
    SwiftAppRunning,
    /// Non si riesce a creare o scrivere nella cartella.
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

/// Cosa si osserva dei processi. Mai segnali: solo lettura.
pub trait ProcessProbe {
    /// L'app Swift (`…/Cortex.app/Contents/MacOS/Cortex`) è in esecuzione?
    fn swift_app_running(&self) -> bool;
    /// Il processo esiste? (`kill(pid, 0)`, che non invia alcun segnale.)
    fn pid_alive(&self, pid: u32) -> bool;
    fn own_pid(&self) -> u32;
}

/// La sonda vera: `ps` per l'app Swift, `kill(pid, 0)` per i pid.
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
            // Se non si riesce a guardare, si sceglie la prudenza: come se fosse aperta.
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

/// `kill(pid, 0)`: 0 o `EPERM` = vivo, `ESRCH` = morto. Nessun segnale viene inviato.
pub fn pid_alive(pid: u32) -> bool {
    if pid == 0 || pid > i32::MAX as u32 {
        return false;
    }
    // SAFETY: kill con segnale 0 controlla solo l'esistenza del processo.
    let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
    rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// Cerca nell'output di `ps -axo pid=,comm=` l'eseguibile dell'app Swift.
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

/// Espande `~` e normalizza il percorso senza toccare il disco (come `standardizedFileURL`).
/// `None` se serve `$HOME` per espandere `~` e non c'è.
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

/// La cartella reale sotto una home.
pub fn real_dir(home: &Path) -> PathBuf {
    home.join("Library/Application Support/Cortex")
}

/// Il percorso risolto sul disco anche se non esiste ancora: si canonicalizza l'antenato più vicino
/// che esiste (symlink compresi) e si riattacca il resto.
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

/// Vero se `path` è la cartella reale di una delle home, o sta dentro di essa (anche via symlink).
pub fn is_within_real(path: &Path, homes: &[&Path]) -> bool {
    let target = canonical_lenient(path);
    homes.iter().any(|h| {
        let real = real_dir(h);
        path.starts_with(&real) || target.starts_with(canonical_lenient(&real))
    })
}

/// T11: la cartella sta sotto `/tmp`, `/private/tmp` o `$TMPDIR`: progetti, chat e stato si
/// perdono al riavvio del Mac. Si guarda il percorso com'è e risolto (symlink compresi).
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

/// Il percorso e se è isolato. `None` se non si sa dove sia (niente `$HOME` per la reale o per `~`).
/// Una `CORTEX_DATA_DIR` che punta alla cartella reale (o dentro) **non** è isolata.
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

/// Chi accende la scrittura sulla cartella reale: `CORTEX_WRITE_REAL_DATA=1` o il marcatore del
/// passaggio (T8, `passaggio.rs`). Sulla cartella isolata nessuno (si scrive sempre).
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

/// Apre la cartella dati: decide se è scrivibile e, se sì, prende il lock di istanza.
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
        // La cartella reale non si crea: se manca, la crea l'app Swift.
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
