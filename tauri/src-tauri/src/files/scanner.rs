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
    /// T21b: a walk stops after this many files seen (a guard for huge folders: the notes cap is
    /// counted before the entries cap, so the walk no longer stops at the 20,000th file).
    pub max_visited: usize,
}

impl Default for ScanOptions {
    fn default() -> Self {
        ScanOptions {
            max_notes: 5_000,
            max_entries: 20_000,
            max_note_size: 2_000_000,
            metadata_read_limit: 16 * 1024,
            max_visited: 300_000,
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

pub fn file_stem(name: &str) -> &str {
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

/// Is any component of the relative path hidden (starts with a dot)?
pub fn is_hidden_path(rel: &str) -> bool {
    rel.split('/').any(|c| c.starts_with('.'))
}

/// The metadata the scanner lists a file by, or `None` if it does not list it: a regular file, or a
/// link to a file inside `containment` (a link named as a note must point to a note).
pub fn listed_metadata(
    path: &Path,
    name: &str,
    symlink: bool,
    containment: &Path,
) -> Option<std::fs::Metadata> {
    if symlink {
        let target = contained_target(path, containment)?;
        if is_markdown(name)
            && !target
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(is_markdown)
        {
            return None;
        }
        return std::fs::metadata(&target).ok().filter(|m| m.is_file());
    }
    std::fs::symlink_metadata(path).ok().filter(|m| m.is_file())
}

/// A listed file as an entry: a note's title and tags come from `previous` when its date and size are
/// the same, otherwise from its first bytes (notes up to `max_note_size`; the file name otherwise).
pub fn entry_of(
    path: &Path,
    rel: &str,
    name: &str,
    meta: &std::fs::Metadata,
    previous: Option<&FileEntry>,
    opts: &ScanOptions,
) -> FileEntry {
    let size = meta.len();
    let mtime = mtime_of(meta);
    let mut fe = FileEntry {
        path: rel.to_string(),
        name: name.to_string(),
        kind: kind_of(name),
        size,
        mtime,
        title: None,
        tags: vec![],
    };
    if fe.kind == FileKind::Note {
        if size <= opts.max_note_size {
            match previous {
                Some(p) if p.mtime == mtime && p.size == size && p.title.is_some() => {
                    fe.title = p.title.clone();
                    fe.tags = p.tags.clone();
                }
                _ => {
                    if let Some((t, tags)) = read_metadata(path, name, opts.metadata_read_limit) {
                        fe.title = Some(t);
                        fe.tags = tags;
                    }
                }
            }
        }
        if fe.title.is_none() {
            fe.title = Some(file_stem(name).to_string());
        }
    }
    fe
}

/// - `previous`: metadata of the previous scan (by path): files with the same date and size are not
///   reread.
pub fn scan(
    root: &Path,
    previous: &HashMap<String, FileEntry>,
    opts: &ScanOptions,
) -> CortexResult<ScanResult> {
    scan_from(root, "", previous, opts)
}

/// A file seen by the walk, before it is looked at.
struct Seen {
    rel: String,
    abs: PathBuf,
    name: String,
    symlink: bool,
}

/// T21b: the walk of `root` from the folder `start` (`""`: the whole area; a folder for the watcher's
/// folder events), with the scanner's rules. The caps are independent: the notes are listed first (up
/// to `max_notes`, in path order), then the other files fill what is left of `max_entries` (in path
/// order), so code files never cut notes.
pub fn scan_from(
    root: &Path,
    start: &str,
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
    let mut notes: Vec<Seen> = vec![];
    let mut others: Vec<Seen> = vec![];
    let first = if start.is_empty() {
        root.to_path_buf()
    } else {
        root.join(start)
    };
    // (absolute folder, relative path, inside a hidden folder)
    let mut stack: Vec<(PathBuf, String, bool)> =
        vec![(first, start.to_string(), is_hidden_path(start))];
    let mut visited = 0usize;
    'walk: while let Some((dir, rel, hidden)) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.filter_map(Result::ok) {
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
            if (child_hidden && !note) || !(ft.is_file() || ft.is_symlink()) {
                continue;
            }
            visited += 1;
            if visited > opts.max_visited {
                out.truncated = true;
                break 'walk;
            }
            let seen = Seen {
                rel: child_rel,
                abs: entry.path(),
                name,
                symlink: ft.is_symlink(),
            };
            if note {
                notes.push(seen);
            } else {
                others.push(seen);
            }
        }
    }
    notes.sort_by(|a, b| a.rel.cmp(&b.rel));
    others.sort_by(|a, b| a.rel.cmp(&b.rel));
    for s in notes {
        let Some(meta) = listed_metadata(&s.abs, &s.name, s.symlink, &containment) else {
            continue;
        };
        if out.entries.len() >= opts.max_notes {
            out.notes_truncated = true;
            break;
        }
        out.entries.push(entry_of(
            &s.abs,
            &s.rel,
            &s.name,
            &meta,
            previous.get(&s.rel),
            opts,
        ));
    }
    let room = opts.max_entries.saturating_sub(out.entries.len());
    let mut listed = 0usize;
    for s in others {
        let Some(meta) = listed_metadata(&s.abs, &s.name, s.symlink, &containment) else {
            continue;
        };
        if listed >= room {
            out.truncated = true;
            break;
        }
        listed += 1;
        out.entries
            .push(entry_of(&s.abs, &s.rel, &s.name, &meta, None, opts));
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
