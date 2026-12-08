//! T21a: the notes' titles and tags per area, kept on disk between launches (`<data>/scan-cache.json`)
//! so that a cold launch reads only the notes whose date or size changed. A new file, Tauri only,
//! rebuildable: it is never the truth (the scanner reuses an entry only when the note's mtime and size
//! are the same, see `scanner::scan`), an area whose folder moved is ignored, and an unreadable or
//! newer-version file is simply not used (it is rewritten at the next scan). Compact JSON: it is a
//! cache, not a document. Written only when the gate allows writes.

use super::scanner::{FileEntry, FileKind};
use crate::error::CortexResult;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

pub const SCAN_CACHE_FILE: &str = "scan-cache.json";
const VERSION: u32 = 1;

/// One note as cached: what the scanner compares (size, mtime) and what it would read (title, tags).
/// `mtime_bits`: the scanner's `f64` mtime as its bits (JSON floats do not come back bit-exact, and
/// the scanner compares them for equality).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedNote {
    pub path: String,
    pub size: u64,
    pub mtime_bits: u64,
    pub title: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AreaCache {
    /// The area's folder when it was scanned: another folder, another cache.
    pub root: String,
    pub notes: Vec<CachedNote>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ScanCacheFile {
    pub version: u32,
    #[serde(default)]
    pub areas: BTreeMap<String, AreaCache>,
}

pub fn path_in(data_dir: &Path) -> PathBuf {
    data_dir.join(SCAN_CACHE_FILE)
}

/// The file, or an empty cache (missing, unreadable, another version).
pub fn load(data_dir: &Path) -> ScanCacheFile {
    let Ok(bytes) = std::fs::read(path_in(data_dir)) else {
        return ScanCacheFile::default();
    };
    match serde_json::from_slice::<ScanCacheFile>(&bytes) {
        Ok(f) if f.version == VERSION => f,
        _ => ScanCacheFile::default(),
    }
}

pub fn save(data_dir: &Path, file: &ScanCacheFile) -> CortexResult<()> {
    let mut f = file.clone();
    f.version = VERSION;
    let bytes = serde_json::to_vec(&f).map_err(|e| {
        crate::error::CortexError::InvalidData(format!("serialization failed: {e}"))
    })?;
    crate::json_io::write_atomic(&path_in(data_dir), &bytes)
}

fn file_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

impl AreaCache {
    /// The notes of a scan (those with a title: the ones read or reused).
    pub fn from_entries(root: &Path, entries: &[FileEntry]) -> Self {
        AreaCache {
            root: root.to_string_lossy().into_owned(),
            notes: entries
                .iter()
                .filter(|e| e.kind == FileKind::Note)
                .filter_map(|e| {
                    e.title.as_ref().map(|t| CachedNote {
                        path: e.path.clone(),
                        size: e.size,
                        mtime_bits: e.mtime.to_bits(),
                        title: t.clone(),
                        tags: e.tags.clone(),
                    })
                })
                .collect(),
        }
    }

    /// As the scanner's `previous` map (only for the same folder).
    pub fn to_previous(&self, root: &Path) -> HashMap<String, FileEntry> {
        if Path::new(&self.root) != root {
            return HashMap::new();
        }
        self.notes
            .iter()
            .map(|n| {
                (
                    n.path.clone(),
                    FileEntry {
                        path: n.path.clone(),
                        name: file_name(&n.path),
                        kind: FileKind::Note,
                        size: n.size,
                        mtime: f64::from_bits(n.mtime_bits),
                        title: Some(n.title.clone()),
                        tags: n.tags.clone(),
                    },
                )
            })
            .collect()
    }
}
