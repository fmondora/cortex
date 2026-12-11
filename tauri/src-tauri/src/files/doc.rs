//! Reading and writing a project's files (port of `NoteFileService.swift` and of the on-disk part of
//! `NoteDocument.swift`).
//!
//! - Reading with encoding, BOM and line endings recognized; SHA-256 hash of the bytes (a `touch` is
//!   not an edit: the content counts, not the date).
//! - Atomic write (temporary file + `rename`) in the original encoding (UTF-8 if the text does not fit
//!   in it), with a conflict check: if the file on disk is no longer the one that was read it is not
//!   written; if it vanished it is not resurrected. If the same text is already on disk nothing is
//!   written.
//! - A symlink to a project note is written on its target (the link stays).
//! - New notes with a unique name, never overwriting; rename keeping the extension, even for a case
//!   change only on APFS.

use super::encoding::{self, Encoding, Newline};
use super::scanner;
use crate::error::{CortexError, CortexResult};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Component, Path, PathBuf};

/// Above this size a file does not open in the WebView: «too large» preview.
pub const TEXT_LIMIT: u64 = 10 * 1024 * 1024;
/// Bytes looked at to decide whether a file is binary.
const SNIFF: usize = 8000;

pub fn hash(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// Device + inode: survives renames and moves, changes with an atomic save.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileIdentity {
    pub device: u64,
    pub inode: u64,
}

impl FileIdentity {
    pub fn of(path: &Path) -> Option<FileIdentity> {
        let m = std::fs::metadata(path).ok()?;
        let id = crate::platform::fs_safety::id_from_meta(&m, path, true).ok()?;
        Some(FileIdentity {
            device: id.dev,
            inode: id.ino,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ContentKind {
    Text,
    Binary,
    TooLarge,
}

/// An open file. `text` only for `kind == text`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContent {
    pub path: String,
    pub kind: ContentKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub encoding: Encoding,
    pub newline: Newline,
    pub bom: bool,
    pub size: u64,
    pub mtime: f64,
    pub hash: String,
    /// A note (`.md`): editable. Other files are read-only in v1.
    pub note: bool,
}

/// How to write the text back: what `read` reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TextFormat {
    pub encoding: Encoding,
    pub bom: bool,
    pub newline: Newline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WriteStatus {
    /// Written.
    Saved,
    /// This text was already on disk: no write (modification date unchanged).
    Unchanged,
    /// The file changed on disk since the last read: nothing was written.
    Conflict,
    /// The file is gone: nothing was written (it is recreated only on request).
    Missing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteOutcome {
    pub status: WriteStatus,
    /// Hash of what is on disk now (`None` if missing).
    pub hash: Option<String>,
    pub mtime: f64,
    /// Encoding really used (UTF-8 if the text did not fit in the original).
    pub encoding: Encoding,
    pub bom: bool,
}

fn invalid_path() -> CortexError {
    CortexError::InvalidData("Invalid path.".into())
}

/// Clean relative path: no absolute paths, `..`, `.`, empty components or null characters.
pub fn clean_relative(rel: &str) -> CortexResult<&str> {
    let rel = rel.trim_matches('/');
    if rel.is_empty() || rel.contains('\0') {
        return Err(invalid_path());
    }
    if rel
        .split('/')
        .any(|c| c.is_empty() || c == "." || c == "..")
    {
        return Err(invalid_path());
    }
    if Path::new(rel)
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(invalid_path());
    }
    Ok(rel)
}

/// The file (or folder) `rel` inside `root`, without leaving the project: the folder containing it,
/// resolved, must be inside the resolved root.
pub fn resolve(root: &Path, rel: &str) -> CortexResult<PathBuf> {
    let rel = clean_relative(rel)?;
    let root_real = std::fs::canonicalize(root).map_err(|_| {
        CortexError::NotFound(format!("The folder {} does not exist.", root.display()))
    })?;
    let path = root.join(rel);
    let parent = path.parent().ok_or_else(invalid_path)?;
    let parent_real = std::fs::canonicalize(parent).map_err(|_| {
        CortexError::NotFound(format!(
            "“{}” no longer exists on disk.",
            parent.file_name().unwrap_or_default().to_string_lossy()
        ))
    })?;
    if !parent_real.starts_with(&root_real) {
        return Err(invalid_path());
    }
    Ok(path)
}

/// The real file to read and write: for a symlink its target, but only if it is a note inside the
/// project; a link leading outside is not opened.
pub fn real_target(root: &Path, path: &Path) -> CortexResult<PathBuf> {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return Ok(path.to_path_buf());
    };
    if !meta.file_type().is_symlink() {
        return Ok(path.to_path_buf());
    }
    let root_real = std::fs::canonicalize(root).map_err(|_| invalid_path())?;
    let target = scanner::contained_target(path, &root_real).ok_or_else(|| {
        CortexError::InvalidData("The link leads outside the area: it does not open.".into())
    })?;
    let name = |p: &Path| {
        p.file_name()
            .and_then(|n| n.to_str())
            .map(scanner::is_markdown)
    };
    if name(path) == Some(true) && name(&target) != Some(true) {
        return Err(CortexError::InvalidData(
            "The link does not lead to a note: it does not open.".into(),
        ));
    }
    Ok(target)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn not_found(path: &Path) -> CortexError {
    CortexError::NotFound(format!("“{}” no longer exists on disk.", file_name(path)))
}

/// Reads `rel`: content, format, hash and identity (to follow it if it gets renamed).
pub fn read(root: &Path, rel: &str) -> CortexResult<(FileContent, Option<FileIdentity>)> {
    let path = resolve(root, rel)?;
    let target = real_target(root, &path)?;
    let meta = std::fs::metadata(&target).map_err(|_| not_found(&path))?;
    if !meta.is_file() {
        return Err(CortexError::InvalidData(format!(
            "“{}” is not a file.",
            file_name(&path)
        )));
    }
    let name = file_name(&path);
    let note = scanner::is_markdown(&name);
    let identity = FileIdentity::of(&target);
    let base = |kind, text, enc, nl, bom, hash: String| FileContent {
        path: clean_relative(rel).unwrap_or(rel).to_string(),
        kind,
        text,
        encoding: enc,
        newline: nl,
        bom,
        size: meta.len(),
        mtime: scanner::mtime_of(&meta),
        hash,
        note,
    };
    if meta.len() > TEXT_LIMIT {
        return Ok((
            base(
                ContentKind::TooLarge,
                None,
                Encoding::Utf8,
                Newline::Lf,
                false,
                String::new(),
            ),
            identity,
        ));
    }
    let bytes = std::fs::read(&target).map_err(|e| CortexError::io("Reading failed", &e))?;
    let digest = hash(&bytes);
    let binary = scanner::kind_of(&name) == scanner::FileKind::Image
        || bytes[..bytes.len().min(SNIFF)].contains(&0);
    if binary {
        return Ok((
            base(
                ContentKind::Binary,
                None,
                Encoding::Utf8,
                Newline::Lf,
                false,
                digest,
            ),
            identity,
        ));
    }
    let (text, enc, bom) = encoding::decode(&bytes);
    let nl = encoding::detect_newline(&text);
    Ok((
        base(ContentKind::Text, Some(text), enc, nl, bom, digest),
        identity,
    ))
}

/// The file's hash now (`None` if missing or unreadable).
pub fn disk_hash(root: &Path, rel: &str) -> CortexResult<Option<String>> {
    let path = resolve(root, rel)?;
    let target = real_target(root, &path)?;
    Ok(std::fs::read(target).ok().map(|b| hash(&b)))
}

/// Creates (if missing) the folders of `dir`, one at a time, without ever leaving the project (a symlink
/// to an outside folder is refused).
pub fn ensure_dir(root: &Path, dir: &str) -> CortexResult<PathBuf> {
    let dir = clean_relative(dir)?;
    let root_real = std::fs::canonicalize(root).map_err(|_| {
        CortexError::NotFound(format!("The folder {} does not exist.", root.display()))
    })?;
    let mut cur = root.to_path_buf();
    for comp in dir.split('/') {
        cur.push(comp);
        if std::fs::symlink_metadata(&cur).is_err() {
            std::fs::create_dir(&cur).map_err(|e| CortexError::io("Folder not created", &e))?;
        }
        let real = std::fs::canonicalize(&cur).map_err(|_| invalid_path())?;
        if !real.starts_with(&root_real) || !real.is_dir() {
            return Err(invalid_path());
        }
    }
    Ok(cur)
}

/// Atomic write: temporary file in the same folder, the original's permissions, `rename`.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".cortex-tmp-{}", uuid::Uuid::new_v4().simple()));
    let res = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        if let Ok(m) = std::fs::metadata(path) {
            let _ = std::fs::set_permissions(&tmp, m.permissions());
        }
        std::fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// Writes `text` (with `\n`) to `rel`.
///
/// - `expected`: hash of the last read or write. Different file → `Conflict`, vanished → `Missing`,
///   without writing. `None` = write anyway (the user's choice: «Keep my version», «Recreate the
///   file»; the folder is recreated if missing).
/// - If the same text is already on disk (line endings aside) it writes nothing: opening, saving or
///   closing an unmodified note never touches the file.
/// - T19b: otherwise only the edited lines change; the others keep their bytes and their endings
///   (`encoding::restore_newlines`), BOM and encoding as read.
pub fn write(
    root: &Path,
    rel: &str,
    text: &str,
    expected: Option<&str>,
    format: TextFormat,
) -> CortexResult<WriteOutcome> {
    if expected.is_none() {
        // «Recreate the file»: the folder too, if it was deleted (but inside the project).
        if let Some((dir, _)) = clean_relative(rel)?.rsplit_once('/') {
            ensure_dir(root, dir)?;
        }
    }
    let path = resolve(root, rel)?;
    let target = real_target(root, &path)?;
    let current = std::fs::read(&target).ok();
    let outcome = |status, bytes: Option<&[u8]>, enc, bom| WriteOutcome {
        status,
        hash: bytes.map(hash),
        mtime: std::fs::metadata(&target)
            .map(|m| scanner::mtime_of(&m))
            .unwrap_or(0.0),
        encoding: enc,
        bom,
    };
    if let Some(expected) = expected {
        match &current {
            None if target.exists() => {
                return Err(CortexError::Io(format!(
                    "“{}” cannot be read (permissions?).",
                    file_name(&path)
                )))
            }
            None => {
                return Ok(outcome(
                    WriteStatus::Missing,
                    None,
                    format.encoding,
                    format.bom,
                ))
            }
            Some(cur) if hash(cur) != expected => {
                return Ok(outcome(
                    WriteStatus::Conflict,
                    Some(cur),
                    format.encoding,
                    format.bom,
                ))
            }
            Some(_) => {}
        }
    }
    let mut on_disk = None;
    if let Some(cur) = &current {
        let (disk_text, enc, bom) = encoding::decode(cur);
        if encoding::normalize_newlines(&disk_text) == encoding::normalize_newlines(text) {
            return Ok(outcome(WriteStatus::Unchanged, Some(cur), enc, bom));
        }
        on_disk = Some(disk_text);
    }
    // T19b: the lines that did not change keep their bytes (endings included), only the edited ones
    // are new; without a file on disk (recreate) the text takes the recorded style.
    let with_newlines = match &on_disk {
        Some(disk) => encoding::restore_newlines(disk, text, format.newline),
        None => encoding::apply_newline(text, format.newline),
    };
    let (bytes, enc, bom) = encoding::encode(&with_newlines, format.encoding, format.bom);
    write_atomic(&target, &bytes).map_err(|e| CortexError::io("Saving failed", &e))?;
    Ok(outcome(WriteStatus::Saved, Some(&bytes), enc, bom))
}

/* ---------- Names ---------- */

pub const UNTITLED: &str = "Untitled";

/// File name from a title: no separators, no leading dot, at most 120 characters.
pub fn file_stem_from_title(title: &str) -> String {
    let mut stem: String = title
        .replace(['/', ':'], "-")
        .split(['\n', '\r'])
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string();
    while stem.starts_with('.') {
        stem.remove(0);
    }
    let stem = stem.trim().to_string();
    if stem.chars().count() > 120 {
        stem.chars()
            .take(120)
            .collect::<String>()
            .trim()
            .to_string()
    } else {
        stem
    }
}

/// «note.md» → «note»: whoever renames may type the extension too.
pub fn removing_markdown_extension(name: &str) -> String {
    let t = name.trim();
    if scanner::is_markdown(t) {
        t.rsplit_once('.')
            .map(|(s, _)| s.to_string())
            .unwrap_or_default()
    } else {
        t.to_string()
    }
}

fn candidate(dir: &Path, stem: &str, ext: &str, i: usize) -> PathBuf {
    let name = if i == 1 {
        stem.to_string()
    } else {
        format!("{stem} {i}")
    };
    if ext.is_empty() {
        dir.join(name)
    } else {
        dir.join(format!("{name}.{ext}"))
    }
}

/// First free name: «Name.md», then «Name 2.md»…
pub fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut i = 1;
    while std::fs::symlink_metadata(candidate(dir, stem, ext, i)).is_ok() {
        i += 1;
    }
    candidate(dir, stem, ext, i)
}

/// New UTF-8 note in `dir` (relative, `""` = the root) with `body`. Never overwrites: unique name and
/// exclusive creation. Returns the relative path.
pub fn create_note(root: &Path, dir: &str, title: &str, body: &str) -> CortexResult<String> {
    let stem = match file_stem_from_title(title) {
        s if s.is_empty() => UNTITLED.to_string(),
        s => s,
    };
    let dir_path = if dir.trim_matches('/').is_empty() {
        if !root.is_dir() {
            return Err(CortexError::NotFound(format!(
                "The folder {} does not exist.",
                root.display()
            )));
        }
        root.to_path_buf()
    } else {
        ensure_dir(root, dir)?
    };
    for _ in 0..1000 {
        let path = unique_path(&dir_path, &stem, "md");
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                f.write_all(body.as_bytes())
                    .map_err(|e| CortexError::io("Note not written", &e))?;
                let name = file_name(&path);
                let d = dir.trim_matches('/');
                return Ok(if d.is_empty() {
                    name
                } else {
                    format!("{d}/{name}")
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(CortexError::io("Note not created", &e)),
        }
    }
    Err(CortexError::Io("No free name for the note.".into()))
}

/// Renames a file or folder staying in the same folder; a file keeps its extension. Case-only change:
/// goes through a temporary name (APFS). Returns the new relative path.
pub fn rename(root: &Path, rel: &str, new_name: &str) -> CortexResult<String> {
    let rel = clean_relative(rel)?;
    let path = resolve(root, rel)?;
    let meta = std::fs::symlink_metadata(&path).map_err(|_| not_found(&path))?;
    let is_dir = meta.is_dir();
    let stem = file_stem_from_title(&if is_dir {
        new_name.trim().to_string()
    } else {
        removing_markdown_extension(new_name)
    });
    if stem.is_empty() {
        return Err(CortexError::InvalidData("The name is not valid.".into()));
    }
    let old_name = file_name(&path);
    let new_file = if is_dir {
        stem
    } else {
        let ext = scanner::extension(&old_name);
        if ext.is_empty() {
            stem
        } else {
            format!("{stem}.{ext}")
        }
    };
    let parent = path.parent().ok_or_else(invalid_path)?;
    let dest = parent.join(&new_file);
    let new_rel = match rel.rsplit_once('/') {
        Some((d, _)) => format!("{d}/{new_file}"),
        None => new_file.clone(),
    };
    if new_file == old_name {
        return Ok(new_rel);
    }
    if new_file.to_lowercase() == old_name.to_lowercase() {
        // On a case-sensitive volume `dest` may be another file: never replace it.
        use crate::platform::fs_safety::id_from_meta;
        if let Ok(d) = std::fs::symlink_metadata(&dest) {
            // Same file only when both identities are known and equal: an identity that cannot be
            // read (Windows reopens the path) refuses (review fix T27 S6).
            match (
                id_from_meta(&d, &dest, false),
                id_from_meta(&meta, &path, false),
            ) {
                (Ok(a), Ok(b)) if a == b => {}
                _ => {
                    return Err(CortexError::InvalidData(format!(
                        "An item called “{new_file}” already exists."
                    )))
                }
            }
        }
        let tmp = parent.join(format!(".cortex-rename-{}", uuid::Uuid::new_v4().simple()));
        std::fs::rename(&path, &tmp).map_err(|e| CortexError::io("Rename failed", &e))?;
        if let Err(e) = std::fs::rename(&tmp, &dest) {
            // The previous name goes back in place: no hidden file with the temporary name.
            let _ = std::fs::rename(&tmp, &path);
            return Err(CortexError::io("Rename failed", &e));
        }
        return Ok(new_rel);
    }
    if std::fs::symlink_metadata(&dest).is_ok() {
        return Err(CortexError::InvalidData(format!(
            "An item called “{new_file}” already exists."
        )));
    }
    std::fs::rename(&path, &dest).map_err(|e| CortexError::io("Rename failed", &e))?;
    Ok(new_rel)
}

/* ---------- Where an open note went (pure decision) ---------- */

#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub path: String,
    /// `None` if the candidate does not exist (or not with this case).
    pub identity: Option<FileIdentity>,
    /// Computed only if needed (content fallback).
    pub hash: Option<String>,
    /// Arrived with a rename in this same group of events.
    pub renamed_in_batch: bool,
}

/// Port of `NoteRelocation.newLocation`. If the path still exists there is no move (a file recreated
/// at the same path is an atomic save). Then: same inode; otherwise same content, only among the files
/// renamed in the same group and only if the candidate is unique.
pub fn new_location(
    recorded: Option<FileIdentity>,
    fingerprint: Option<&str>,
    exists_at_path: bool,
    renamed_at_path: bool,
    candidates: &[Candidate],
) -> Option<String> {
    if exists_at_path {
        return None;
    }
    if let Some(rec) = recorded {
        if let Some(c) = candidates.iter().find(|c| c.identity == Some(rec)) {
            return Some(c.path.clone());
        }
    }
    let fp = fingerprint?;
    if !renamed_at_path {
        return None;
    }
    let matches: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| c.renamed_in_batch && c.identity.is_some() && c.hash.as_deref() == Some(fp))
        .collect();
    (matches.len() == 1).then(|| matches[0].path.clone())
}
