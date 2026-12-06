//! Il passaggio ai dati veri (T8): il marcatore `<dati>/tauri-scrittura.json` e l'interruttore
//! «Scrivi sui dati reali» di Impostazioni › Dati.
//!
//! La cartella reale resta in sola lettura finché `scripts/passaggio-dati.sh --esegui --abilita` non
//! ha fatto un backup completo e verificato e scritto il marcatore:
//!
//! ```json
//! { "backup" : "/…/Cortex-20261206-101500", "enabled" : true, "enabledAt" : "2026-12-06T10:15:00Z",
//!   "verifiedFiles" : 42, "version" : 1 }
//! ```
//!
//! Il marcatore vale solo se la versione è 1, `enabled` è vero e il backup esiste ancora come
//! cartella fuori dalla cartella dati. Anche allora valgono le regole di sempre: mai con l'app Swift
//! aperta (ricontrollata prima di ogni scrittura) né con un'altra istanza viva. Dall'app
//! l'interruttore **si spegne soltanto** (riscrive il marcatore con `enabled: false` e torna subito in
//! sola lettura); si accende solo dallo script, che rifà il backup ogni volta. Sulle cartelle isolate
//! (`CORTEX_DATA_DIR`) il marcatore non conta: si scrive sempre.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MARKER_FILE: &str = "tauri-scrittura.json";
pub const MARKER_VERSION: i64 = 1;
/// Il comando da dare a Francesco (relativo alla cartella `tauri/` del repo).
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

/// Come è stata accesa la scrittura sulla cartella reale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WriteSource {
    /// `CORTEX_WRITE_REAL_DATA=1` (solo per questa sessione).
    Env,
    /// Il marcatore del passaggio.
    Passaggio,
}

/// Lo stato dell'interruttore, per Impostazioni › Dati.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RealDataStatus {
    pub isolated: bool,
    /// Chi ha acceso la scrittura all'avvio (`None` = spenta). Resta anche se poi la cartella è
    /// passata in sola lettura (l'app Swift si è aperta): lo dice `DataDirInfo`.
    pub source: Option<WriteSource>,
    pub marker: Option<WriteMarker>,
    /// Il backup indicato dal marcatore c'è ancora.
    pub backup_exists: bool,
    pub enable_command: String,
}

pub fn marker_path(dir: &Path) -> PathBuf {
    dir.join(MARKER_FILE)
}

/// Il marcatore, se c'è ed è leggibile. Solo lettura.
pub fn read_marker(dir: &Path) -> Option<WriteMarker> {
    let bytes = std::fs::read(marker_path(dir)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Il backup del marcatore esiste, è una cartella ed è fuori dalla cartella dati.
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

/// Vero se il marcatore accende la scrittura sulla cartella reale `dir`.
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

/// Il comando «Spegni la scrittura» di Impostazioni › Dati, senza il lock di istanza (lo rilascia
/// il chiamante). Si spegne solo la scrittura accesa dal marcatore; se è già spenta restituisce lo
/// stato; in sola lettura per un altro motivo (app Swift aperta) non scrive nemmeno il marcatore.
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

/// Riscrive il marcatore con `enabled: false` (lo script lo riaccende con un backup nuovo). Il
/// chiamante ha già controllato il cancello delle scritture.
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
