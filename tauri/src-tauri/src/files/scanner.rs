//! Scan of a project folder (port of `KnowledgeScanner.swift`, widened to all files: the Files tab
//! shows code and images too). Runs off the UI thread.
//!
//! Rules like Swift: `.git`, `node_modules`, `.obsidian` folders skipped at any depth (plus the heavy
//! build ones, see [`EXCLUDED`]); at most 5,000 notes; metadata (title and tags) is read from the first
//! 16 KB and only for notes up to 2 MB; a file with the same date and size as in the previous scan is
//! not reread. Hidden folders are not tree folders, but the notes they contain are (e.g.
//! `.claude/agents/x.md`); hidden files that are not notes are not (`.env`, `.DS_Store`). Symlinks to
//! files count only if they point inside the project (a cloned folder must not make arbitrary files
//! readable); folder links are not followed (cycles).

use super::{encoding, parser};
use crate::error::{CortexError, CortexResult};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Folders skipped at any depth: Swift's plus the build outputs, which may contain hundreds of
/// thousands of files.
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

/// A tree file. `title` and `tags` only for the notes that were read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub path: String,
    pub name: String,
    pub kind: FileKind,
    pub size: u64,
    /// Seconds since the Unix epoch (fractions included).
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
    /// In path order.
    pub entries: Vec<FileEntry>,
    /// Tree folders (relative paths, without the root), empty ones too.
    pub folders: BTreeSet<String>,
    /// More than `max_entries` files: the others are not shown.
    pub truncated: bool,
    /// More than `max_notes` notes: the others are not shown.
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

/// Title and tags from the file's first bytes.
pub fn read_metadata(path: &Path, name: &str, limit: usize) -> Option<(String, Vec<String>)> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    let mut buf = Vec::with_capacity(limit.min(64 * 1024));
    file.take(limit as u64).read_to_end(&mut buf).ok()?;
    let head = encoding::decode_prefix(&buf, limit);
    Some((parser::title(&head, file_stem(name)), parser::tags(&head)))
}

/// Does the link point to a file inside `containment`? Returns the resolved target.
pub fn contained_target(link: &Path, containment: &Path) -> Option<PathBuf> {
    let target = std::fs::canonicalize(link).ok()?;
    target.starts_with(containment).then_some(target)
}

/// - `previous`: metadata of the previous scan (by path): files with the same date and size are not
///   reread.
pub fn scan(
    root: &Path,
    previous: &HashMap<String, FileEntry>,
    opts: &ScanOptions,
) -> CortexResult<ScanResult> {
    if !root.is_dir() {
        return Err(CortexError::NotFound(format!(
            "The folder {} does not exist.",
            root.display()
        )));
    }
    let containment = std::fs::canonicalize(root)
        .map_err(|e| CortexError::io(&format!("Cannot read {}", root.display()), &e))?;
    let mut out = ScanResult::default();
    let mut notes = 0usize;
    // (absolute folder, relative path, inside a hidden folder)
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
                // A link to a note counts only if its target is a note too.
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

/// The path exists with exactly this case (APFS usually does not tell case apart: after
/// «Idee.md» → «idee.md» the old name answers too).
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
