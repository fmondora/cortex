//! T33: the areas whose main folder may host Full chats (`<data>/chat-full-mode.json`). One explicit
//! confirmation per area, remembered until revoked. Tauri-only file (Swift has no Full mode).
//!
//! `{ "version": 1, "areas": { "<AREA-UUID>": "<ISO 8601 date>" } }`. Read at every check (small, and
//! always current after a revoke or a restart). Unreadable or newer → no area confirmed (safe): the
//! user is asked again, and a newer file is never overwritten.

use super::model::is_uuid;
use crate::error::{CortexError, CortexResult};
use crate::json_io;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const FILE: &str = "chat-full-mode.json";
pub const VERSION: i64 = 1;

#[derive(Debug, Default, Serialize, Deserialize)]
struct Stored {
    version: i64,
    #[serde(default)]
    areas: BTreeMap<String, String>,
}

pub fn path(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE)
}

/// `Ok(None)`: newer or unreadable (never overwritten).
fn load(data_dir: &Path) -> Option<Stored> {
    match std::fs::read(path(data_dir)) {
        Err(_) => Some(Stored {
            version: VERSION,
            areas: BTreeMap::new(),
        }),
        Ok(bytes) => serde_json::from_slice::<Stored>(&bytes)
            .ok()
            .filter(|s| s.version <= VERSION),
    }
}

/// The area's main folder may host Full chats.
pub fn confirmed(data_dir: &Path, area_id: &str) -> bool {
    load(data_dir).is_some_and(|s| s.areas.contains_key(&area_id.to_uppercase()))
}

fn save(data_dir: &Path, s: &Stored) -> CortexResult<()> {
    let bytes = json_io::to_swift_json_unescaped(s)?;
    json_io::write_atomic(&path(data_dir), &bytes)?;
    // T34 (H2b): Cortex's own write, the reference while a Full turn runs.
    crate::owned::wrote(data_dir, &path(data_dir), Some(&bytes));
    Ok(())
}

fn unreadable() -> CortexError {
    CortexError::ReadOnly(format!(
        "{FILE} is from a newer version of Cortex or not readable: it is not overwritten."
    ))
}

/// Records the user's confirmation for the area (idempotent).
pub fn confirm(data_dir: &Path, area_id: &str) -> CortexResult<()> {
    if !is_uuid(area_id) {
        return Err(CortexError::InvalidData("Invalid area id.".into()));
    }
    let mut s = load(data_dir).ok_or_else(unreadable)?;
    let key = area_id.to_uppercase();
    if s.areas.contains_key(&key) {
        return Ok(());
    }
    s.version = VERSION;
    s.areas.insert(
        key,
        chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
    );
    save(data_dir, &s)
}

/// Forgets the area's confirmation: the next Full on its main folder asks again.
pub fn revoke(data_dir: &Path, area_id: &str) -> CortexResult<()> {
    let mut s = load(data_dir).ok_or_else(unreadable)?;
    if s.areas.remove(&area_id.to_uppercase()).is_none() {
        return Ok(());
    }
    save(data_dir, &s)
}
