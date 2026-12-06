//! The handover to the real data (T8): the `<data>/tauri-scrittura.json` marker and the «Write to real
//! data» switch in Settings › Data.
//!
//! The real folder stays read-only until `scripts/passaggio-dati.sh --esegui --abilita` has made a
//! complete, verified backup and written the marker:
//!
//! ```json
//! { "backup" : "/…/Cortex-20261206-101500", "enabled" : true, "enabledAt" : "2026-12-06T10:15:00Z",
//!   "verifiedFiles" : 42, "version" : 1 }
//! ```
//!
//! The marker counts only if the version is 1, `enabled` is true and the backup still exists as a
//! folder outside the data folder. Even then the usual rules hold: never with the Swift app open
//! (checked again before every write) nor with another live instance. From the app the switch **can
//! only be turned off** (it rewrites the marker with `enabled: false` and goes back to read-only at
//! once); it turns on only from the script, which redoes the backup every time. On isolated folders
//! (`CORTEX_DATA_DIR`) the marker does not count: they are always written.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MARKER_FILE: &str = "tauri-scrittura.json";
pub const MARKER_VERSION: i64 = 1;
/// The command to give Francesco (relative to the repo's `tauri/` folder).
pub const ENABLE_COMMAND: &str = "scripts/passaggio-dati.sh --esegui --abilita";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteMarker {
    pub version: i64,
    pub enabled: bool,
    pub enabled_at: String,
    pub backup: String,
    pub verified_files: u64,
}

/// How writing to the real folder was turned on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WriteSource {
    /// `CORTEX_WRITE_REAL_DATA=1` (only for this session).
    Env,
    /// The handover marker.
    Passaggio,
}

/// The state of the switch, for Settings › Data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RealDataStatus {
    pub isolated: bool,
    /// Who turned writing on at startup (`None` = off). It stays even if the folder later became
    /// read-only (the Swift app opened): `DataDirInfo` says so.
    pub source: Option<WriteSource>,
    pub marker: Option<WriteMarker>,
    /// The backup named by the marker is still there.
    pub backup_exists: bool,
    pub enable_command: String,
}

pub fn marker_path(dir: &Path) -> PathBuf {
    dir.join(MARKER_FILE)
}

/// The marker, if present and readable. Read-only.
pub fn read_marker(dir: &Path) -> Option<WriteMarker> {
    let bytes = std::fs::read(marker_path(dir)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// The marker's backup exists, is a folder and is outside the data folder.
pub fn backup_ok(dir: &Path, m: &WriteMarker) -> bool {
    let b = Path::new(&m.backup);
    if !b.is_absolute() || !b.is_dir() {
        return false;
    }
    let inside = |x: &Path, y: &Path| x.starts_with(y);
    let (bc, dc) = (
        b.canonicalize().unwrap_or_else(|_| b.to_path_buf()),
        dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf()),
    );
    !inside(b, dir) && !inside(&bc, &dc)
}

/// True if the marker turns on writing to the real folder `dir`.
pub fn marker_allows(dir: &Path) -> bool {
    read_marker(dir).is_some_and(|m| m.version == MARKER_VERSION && m.enabled && backup_ok(dir, &m))
}

pub fn status(dir: &Path, isolated: bool, source: Option<WriteSource>) -> RealDataStatus {
    let marker = if isolated { None } else { read_marker(dir) };
    RealDataStatus {
        isolated,
        source,
        backup_exists: marker.as_ref().is_some_and(|m| backup_ok(dir, m)),
        marker,
        enable_command: ENABLE_COMMAND.into(),
    }
}

/// The «Turn off writing» command of Settings › Data, without the instance lock (the caller releases
/// it). It turns off only writing turned on by the marker; if already off it returns the state; when
/// read-only for another reason (Swift app open) it does not write the marker either.
pub fn disable_writing(
    gate: &crate::gate::WriteGate,
    source: Option<WriteSource>,
) -> crate::error::CortexResult<RealDataStatus> {
    use crate::error::CortexError;
    let info = gate.info();
    if info.isolated {
        return Err(CortexError::NotAvailable(
            "The folder is isolated (CORTEX_DATA_DIR): writing is always on here, the switch applies only to the real data.".into(),
        ));
    }
    match source {
        Some(WriteSource::Passaggio) => {}
        Some(WriteSource::Env) => {
            return Err(CortexError::NotAvailable(
                "Writing is on because of CORTEX_WRITE_REAL_DATA=1: reopen the app without the variable to turn it off.".into(),
            ))
        }
        None => {
            return Err(CortexError::NotAvailable(
                "Writing to the real data is already off.".into(),
            ))
        }
    }
    if !info.writable && read_marker(&info.path).is_some_and(|m| !m.enabled) {
        return Ok(status(&info.path, false, source));
    }
    gate.check()?;
    disable_marker(&info.path)?;
    gate.set_readonly(crate::data_dir::ReadonlyReason::RealDataProtected);
    Ok(status(&info.path, false, source))
}

/// Rewrites the marker with `enabled: false` (the script turns it back on with a new backup). The
/// caller has already checked the write gate.
pub fn disable_marker(dir: &Path) -> crate::error::CortexResult<WriteMarker> {
    let mut m = read_marker(dir).ok_or_else(|| {
        crate::error::CortexError::NotAvailable(
            "No switch-over recorded: writing to the real data is not turned on by the marker."
                .into(),
        )
    })?;
    m.enabled = false;
    crate::json_io::write_json_atomic_unescaped(&marker_path(dir), &m)?;
    Ok(m)
}
