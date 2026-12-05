//! Scansione della cartella di un progetto (porta di `KnowledgeScanner.swift`, allargata a tutti i
//! file: la scheda File mostra anche codice e immagini). Gira fuori dal thread della UI.
//!
//! Regole come Swift: cartelle `.git`, `node_modules`, `.obsidian` saltate a ogni profondità (più
//! quelle pesanti dei build, vedi [`EXCLUDED`]); al massimo 5.000 note; i metadati (titolo e tag)
//! si leggono dai primi 16 KB e solo per le note fino a 2 MB; un file con stessa data e dimensione
//! della scansione precedente non si rilegge. Le cartelle nascoste non sono cartelle dell'albero, ma
//! le note che contengono sì (es. `.claude/agents/x.md`); i file nascosti che non sono note no
//! (`.env`, `.DS_Store`). I link simbolici a file valgono solo se puntano dentro il progetto (una
//! cartella clonata non deve far leggere file arbitrari); le cartelle link non si seguono (cicli).

use super::{encoding, parser};
use crate::error::{CortexError, CortexResult};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Cartelle saltate a qualunque profondità: quelle di Swift più le uscite dei build, che possono
/// contenere centinaia di migliaia di file.
pub const EXCLUDED: &[&str] = &[
    ".git",
    "node_modules",
    ".obsidian",
    "target",
    ".build",
    "DerivedData",
    ".venv",
    "__pycache__",
    ".next",
    "Pods",
    ".gradle",
];

pub const MARKDOWN: &[&str] = &["md", "markdown"];
const IMAGES: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "ico", "tif", "tiff", "heic", "avif",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FileKind {
    Note,
    Image,
    File,
}

pub fn extension(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => ext.to_lowercase(),
        _ => String::new(),
    }
}

pub fn is_markdown(name: &str) -> bool {
    MARKDOWN.contains(&extension(name).as_str())
}

pub fn kind_of(name: &str) -> FileKind {
    let ext = extension(name);
    if MARKDOWN.contains(&ext.as_str()) {
        FileKind::Note
    } else if IMAGES.contains(&ext.as_str()) {
        FileKind::Image
    } else {
        FileKind::File
    }
}

/// Un file dell'albero. `title` e `tags` solo per le note lette.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub path: String,
    pub name: String,
    pub kind: FileKind,
    pub size: u64,
    /// Secondi dall'epoca Unix (frazioni comprese).
    pub mtime: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ScanOptions {
    pub max_notes: usize,
    pub max_entries: usize,
    pub max_note_size: u64,
    pub metadata_read_limit: usize,
}

impl Default for ScanOptions {
    fn default() -> Self {
        ScanOptions {
            max_notes: 5_000,
            max_entries: 20_000,
            max_note_size: 2_000_000,
            metadata_read_limit: 16 * 1024,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ScanResult {
    /// In ordine di percorso.
    pub entries: Vec<FileEntry>,
    /// Cartelle dell'albero (percorsi relativi, senza la root), anche vuote.
    pub folders: BTreeSet<String>,
    /// Più di `max_entries` file: gli altri non si vedono.
    pub truncated: bool,
    /// Più di `max_notes` note: le altre non si vedono.
    pub notes_truncated: bool,
}

pub fn mtime_of(meta: &std::fs::Metadata) -> f64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn file_stem(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    }
}

/// Titolo e tag dai primi byte del file.
pub fn read_metadata(path: &Path, name: &str, limit: usize) -> Option<(String, Vec<String>)> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    let mut buf = Vec::with_capacity(limit.min(64 * 1024));
    file.take(limit as u64).read_to_end(&mut buf).ok()?;
    let head = encoding::decode_prefix(&buf, limit);
    Some((parser::title(&head, file_stem(name)), parser::tags(&head)))
}

/// Il link punta a un file dentro `containment`? Restituisce la destinazione risolta.
pub fn contained_target(link: &Path, containment: &Path) -> Option<PathBuf> {
    let target = std::fs::canonicalize(link).ok()?;
    target.starts_with(containment).then_some(target)
}

/// - `previous`: metadati della scansione precedente (per percorso): i file con stessa data e
///   dimensione non si rileggono.
pub fn scan(
    root: &Path,
    previous: &HashMap<String, FileEntry>,
    opts: &ScanOptions,
) -> CortexResult<ScanResult> {
    if !root.is_dir() {
        return Err(CortexError::NotFound(format!(
            "La cartella {} non esiste.",
            root.display()
        )));
    }
    let containment = std::fs::canonicalize(root)
        .map_err(|e| CortexError::io(&format!("Impossibile leggere {}", root.display()), &e))?;
    let mut out = ScanResult::default();
    let mut notes = 0usize;
    // (cartella assoluta, percorso relativo, dentro una cartella nascosta)
    let mut stack: Vec<(PathBuf, String, bool)> = vec![(root.to_path_buf(), String::new(), false)];
    'walk: while let Some((dir, rel, hidden)) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut children: Vec<_> = read.filter_map(Result::ok).collect();
        children.sort_by_key(|e| e.file_name());
        for entry in children {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            let child_rel = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            let child_hidden = hidden || name.starts_with('.');
            if ft.is_dir() {
                if EXCLUDED.contains(&name.as_str()) {
                    continue;
                }
                if !child_hidden {
                    out.folders.insert(child_rel.clone());
                }
                stack.push((entry.path(), child_rel, child_hidden));
                continue;
            }
            let note = is_markdown(&name);
            if child_hidden && !note {
                continue;
            }
            let path = entry.path();
            let meta = if ft.is_symlink() {
                let Some(target) = contained_target(&path, &containment) else {
                    continue;
                };
                // Un link a una nota vale solo se la destinazione è anch'essa una nota.
                if note
                    && !target
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(is_markdown)
                {
                    continue;
                }
                match std::fs::metadata(&target) {
                    Ok(m) if m.is_file() => m,
                    _ => continue,
                }
            } else if ft.is_file() {
                match entry.metadata() {
                    Ok(m) => m,
                    Err(_) => continue,
                }
            } else {
                continue;
            };
            if out.entries.len() >= opts.max_entries {
                out.truncated = true;
                break 'walk;
            }
            if note && notes >= opts.max_notes {
                out.notes_truncated = true;
                continue;
            }
            let size = meta.len();
            let mtime = mtime_of(&meta);
            let mut fe = FileEntry {
                path: child_rel.clone(),
                name: name.clone(),
                kind: kind_of(&name),
                size,
                mtime,
                title: None,
                tags: vec![],
            };
            if note {
                notes += 1;
                if size <= opts.max_note_size {
                    match previous.get(&child_rel) {
                        Some(p) if p.mtime == mtime && p.size == size && p.title.is_some() => {
                            fe.title = p.title.clone();
                            fe.tags = p.tags.clone();
                        }
                        _ => {
                            if let Some((t, tags)) =
                                read_metadata(&path, &name, opts.metadata_read_limit)
                            {
                                fe.title = Some(t);
                                fe.tags = tags;
                            }
                        }
                    }
                }
                if fe.title.is_none() {
                    fe.title = Some(file_stem(&name).to_string());
                }
            }
            out.entries.push(fe);
        }
    }
    out.entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

/// Il percorso esiste con queste esatte maiuscole (APFS di solito non le distingue: dopo
/// «Idee.md» → «idee.md» anche il vecchio nome risponde).
pub fn exists_with_exact_case(root: &Path, rel: &str) -> bool {
    let mut dir = root.to_path_buf();
    for comp in rel.split('/') {
        let Ok(read) = std::fs::read_dir(&dir) else {
            return false;
        };
        let found = read
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_str() == Some(comp));
        if !found {
            return false;
        }
        dir.push(comp);
    }
    true
}
