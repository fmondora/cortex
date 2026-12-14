//! T22f (I22): files attached to an area or bot chat message.
//!
//! - **Copied, never moved**: the source is opened read-only after a `symlink_metadata` check (a
//!   symlink, a folder or an unreadable file is refused) and streamed into a temporary file in the
//!   chat's attachments folder, then renamed (atomic). The source is never written, renamed or removed.
//! - Where: an area chat → `<data>/attachments/<chatId>/`; a bot chat → `<data>/bots/<slug>/attachments/<chatId>/`
//!   (inside the bot's working folder, so its `Read` reaches them).
//! - Names sanitised (path separators, control characters and leading dots removed, ≤ 120 bytes),
//!   collisions suffixed `name 2.ext`; ≤ 20 MB per file, ≤ 10 files per message.
//! - The message keeps the user's text unchanged plus `attachments` (optional key, Swift ignores it);
//!   the prompt's «Attached files» block is rebuilt from it at send time ([`prompt`]).

use crate::error::{CortexError, CortexResult};
use crate::platform::fs_safety::FileId;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The folder name, under the data folder (area chats) or a bot's folder (bot chats).
pub const DIR: &str = "attachments";
/// At most this many bytes per file (20 MB).
pub const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
/// At most this many files per message.
pub const MAX_FILES: usize = 10;
/// A stored name's maximum length, in bytes (UTF-8).
pub const MAX_NAME_BYTES: usize = 120;
/// The first line of the block appended to the prompt (fixed form, `tauri/README.md`).
pub const BLOCK_HEADER: &str = "Attached files (read them with the Read tool):";
/// T32a: the same block's first line for another engine than Claude Code (its file tool has another
/// name: Qwen Code `read_file`).
pub const BLOCK_HEADER_OTHER: &str = "Attached files (read them with your file tool):";

/// T32a: why attachments are off in a chat whose engine's file read the probe did not verify.
pub const NO_FILE_READ: &str = "This engine has no verified file read.";

/// T31a/T32a: an engine whose turns read attached files: the probe verified its file read
/// (`capability(p).file_read`, `tauri/engines-probe.json`). Claude Code and Qwen Code today.
pub fn engine_reads_files(p: crate::bots::model::Provider) -> bool {
    crate::bots::model::capability(p).file_read == crate::bots::model::Cap::Yes
}

/// One attached file as the chat file stores it. `path` is relative to the data folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub mime: String,
}

/// A source that could not be attached, with the reason in English.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Refused {
    pub name: String,
    pub reason: String,
}

/// What `attach_files` did: the copies made and the sources refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AttachOutcome {
    pub added: Vec<Attachment>,
    pub refused: Vec<Refused>,
}

/// Put before an instruction file's name (`CLAUDE.md` → `attached-CLAUDE.md`).
pub const INSTRUCTION_PREFIX: &str = "attached-";

/// A stored file name from a user's one: separators, control characters and leading dots removed,
/// cut at [`MAX_NAME_BYTES`] keeping the extension; empty → `attachment`; an instruction file's name
/// (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `QWEN.md`…, any case) prefixed with `attached-`.
pub fn sanitize(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && *c != '/' && *c != '\\' && *c != ':')
        .collect();
    let cleaned = cleaned
        .trim_start_matches(|c: char| c == '.' || c.is_whitespace())
        .trim_end()
        .to_string();
    let cleaned = if cleaned.is_empty() {
        "attachment".to_string()
    } else {
        cleaned
    };
    // Review L4: an attachment never carries a name the engines load as instructions.
    let cleaned = if crate::cortex_agent::is_agent_instruction_file(&cleaned) {
        format!("{INSTRUCTION_PREFIX}{cleaned}")
    } else {
        cleaned
    };
    cut(&cleaned, MAX_NAME_BYTES)
}

/// `name` in at most `max` bytes, on a character boundary, keeping a short extension.
fn cut(name: &str, max: usize) -> String {
    if name.len() <= max {
        return name.to_string();
    }
    let (stem, ext) = split_ext(name);
    let ext = if ext.len() + 1 < max / 2 { ext } else { "" };
    let room = max - if ext.is_empty() { 0 } else { ext.len() + 1 };
    let mut out = String::new();
    for c in stem.chars() {
        if out.len() + c.len_utf8() > room {
            break;
        }
        out.push(c);
    }
    let out = out.trim_end().to_string();
    let out = if out.is_empty() {
        "attachment".into()
    } else {
        out
    };
    if ext.is_empty() {
        out
    } else {
        format!("{out}.{ext}")
    }
}

/// `("report", "pdf")` for `report.pdf`; a leading-dot-only name has no extension.
fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => (&name[..i], &name[i + 1..]),
        _ => (name, ""),
    }
}

/// A free name in `dir`: `name`, else `name 2.ext`, `name 3.ext`… (each still ≤ 120 bytes).
pub fn unique_name(dir: &Path, name: &str) -> String {
    if std::fs::symlink_metadata(dir.join(name)).is_err() {
        return name.to_string();
    }
    let (stem, ext) = split_ext(name);
    let mut n = 1u32;
    loop {
        n += 1;
        let suffix = if ext.is_empty() {
            format!(" {n}")
        } else {
            format!(" {n}.{ext}")
        };
        let mut s = String::new();
        for c in stem.chars() {
            if s.len() + c.len_utf8() + suffix.len() > MAX_NAME_BYTES {
                break;
            }
            s.push(c);
        }
        let candidate = format!("{}{suffix}", s.trim_end());
        if std::fs::symlink_metadata(dir.join(&candidate)).is_err() {
            return candidate;
        }
    }
}

/// `path` itself is a symbolic link (not followed; on Windows any reparse point, junctions
/// included). Missing or unreadable: `false`.
pub fn is_symlink(path: &Path) -> bool {
    crate::platform::fs_safety::is_link(path)
}

/// The MIME type from the extension (a small table; unknown → `application/octet-stream`).
pub fn mime_of(name: &str) -> &'static str {
    let (_, ext) = split_ext(name);
    match ext.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "tif" | "tiff" => "image/tiff",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "md" | "markdown" => "text/markdown",
        "txt" | "log" => "text/plain",
        "csv" => "text/csv",
        "tsv" => "text/tab-separated-values",
        "json" => "application/json",
        "xml" => "application/xml",
        "html" | "htm" => "text/html",
        "yaml" | "yml" => "application/yaml",
        "zip" => "application/zip",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}

/// «12 KB» below 1 MB (at least 1 KB, rounded up), «1.4 MB» from there.
pub fn size_label(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    if bytes < MB {
        format!("{} KB", bytes.div_ceil(1024).max(1))
    } else {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    }
}

/// The prompt sent for a message: the user's text, a blank line, then the block with each file's
/// absolute path, MIME type and size. Without attachments: the text unchanged.
pub fn prompt(text: &str, attachments: &[Attachment], data_dir: &Path) -> String {
    prompt_with(BLOCK_HEADER, text, attachments, data_dir)
}

/// T32a: [`prompt`] with the block's first line of the chat's engine ([`BLOCK_HEADER`] for Claude
/// Code, [`BLOCK_HEADER_OTHER`] for the others); the lines below it are the same.
pub fn prompt_with(
    header: &str,
    text: &str,
    attachments: &[Attachment],
    data_dir: &Path,
) -> String {
    if attachments.is_empty() {
        return text.to_string();
    }
    let mut block = String::from(header);
    for a in attachments {
        block.push_str(&format!(
            "\n- {} ({}, {})",
            data_dir.join(&a.path).display(),
            a.mime,
            size_label(a.size)
        ));
    }
    if text.trim().is_empty() {
        block
    } else {
        format!("{text}\n\n{block}")
    }
}

/// `true` if `rel` is a plain relative path (no `..`, no root, no empty part). T32b (L4): checked on
/// the `/` segments too, as `components()` drops an inner `.` and an empty segment (`a/./b`, `a//b`).
fn plain_relative(rel: &str) -> bool {
    !rel.is_empty()
        && !rel.contains('\0')
        && rel
            .split('/')
            .all(|s| !s.is_empty() && s != "." && s != "..")
        && Path::new(rel)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

/// The absolute file of a stored attachment path, checked: relative to the data folder, inside an
/// `attachments/` folder (`attachments/<chat>/<name>` or `bots/<slug>/attachments/<chat>/<name>`),
/// not a symlink, and still inside the data folder once resolved.
pub fn resolve(data_dir: &Path, rel: &str) -> CortexResult<PathBuf> {
    resolve_meta(data_dir, rel).map(|(p, _, _)| p)
}

/// `true` if no folder from `data_dir` (excluded: the data folder itself may be a link, as `/tmp`)
/// down to `dir` (included) is a symbolic link, and each one exists as a folder. Also the check of
/// `area-icons/` and `<data>/cortex/` (review L2).
pub fn real_folders(data_dir: &Path, dir: &Path) -> bool {
    let Ok(rest) = dir.strip_prefix(data_dir) else {
        return false;
    };
    let mut at = data_dir.to_path_buf();
    for c in rest.components() {
        let Component::Normal(part) = c else {
            return false;
        };
        at.push(part);
        match std::fs::symlink_metadata(&at) {
            Ok(m) if m.file_type().is_dir() => {}
            _ => return false,
        }
    }
    true
}

/// The path, its metadata and its identity, both taken when it is checked.
fn resolve_meta(data_dir: &Path, rel: &str) -> CortexResult<(PathBuf, std::fs::Metadata, FileId)> {
    let bad = || CortexError::InvalidData("Not an attachment of a chat.".into());
    if !plain_relative(rel) {
        return Err(bad());
    }
    let parts: Vec<&str> = rel.split('/').collect();
    let shape_ok = matches!(parts.as_slice(), [DIR, _, _] | ["bots", _, DIR, _, _]);
    if !shape_ok {
        return Err(bad());
    }
    let path = data_dir.join(rel);
    let meta = std::fs::symlink_metadata(&path)
        .map_err(|_| CortexError::NotFound("File no longer available.".into()))?;
    let id = crate::platform::fs_safety::id_from_meta(&meta, &path, false)
        .map_err(|_| CortexError::NotFound("File no longer available.".into()))?;
    if !meta.file_type().is_file() {
        return Err(bad());
    }
    // No link on the way either (a bot could plant `attachments` → elsewhere in its folder).
    if !path.parent().is_some_and(|d| real_folders(data_dir, d)) {
        return Err(bad());
    }
    let root = std::fs::canonicalize(data_dir).map_err(|e| CortexError::io("data folder", &e))?;
    let real = std::fs::canonicalize(&path).map_err(|e| CortexError::io("attachment", &e))?;
    if !real.starts_with(&root) {
        return Err(bad());
    }
    Ok((path, meta, id))
}

/// Opens a checked file without following a link, and only if it is still the file checked.
fn open_checked(path: &Path, checked: FileId) -> CortexResult<std::fs::File> {
    use crate::platform::fs_safety;
    let f = fs_safety::open_no_follow(std::fs::OpenOptions::new().read(true), path)
        .map_err(|e| CortexError::io("attachment", &e))?;
    let opened = f
        .metadata()
        .map_err(|e| CortexError::io("attachment", &e))?;
    if !fs_safety::is_checked_file(&f, &opened, checked) || !opened.is_file() {
        return Err(CortexError::InvalidData(
            "Not an attachment of a chat.".into(),
        ));
    }
    Ok(f)
}

/// The bytes of a stored attachment (thumbnails, the read-only viewer), at most [`MAX_FILE_BYTES`].
pub fn read(data_dir: &Path, rel: &str) -> CortexResult<Vec<u8>> {
    let (path, _, id) = resolve_meta(data_dir, rel)?;
    let f = open_checked(&path, id)?;
    let mut out = vec![];
    f.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut out)
        .map_err(|e| CortexError::io("attachment", &e))?;
    if out.len() as u64 > MAX_FILE_BYTES {
        return Err(CortexError::InvalidData(
            "The attachment is larger than 20 MB.".into(),
        ));
    }
    Ok(out)
}

/// The relative path of a file in `dir` (both under `data_dir`).
fn relative(data_dir: &Path, path: &Path) -> CortexResult<String> {
    path.strip_prefix(data_dir)
        .map(|p| p.to_string_lossy().into_owned())
        .map_err(|_| {
            CortexError::InvalidData("The attachments folder is outside the data folder.".into())
        })
}

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Streams `src` into `dir/<free name>` through a temporary file and a rename. At most
/// [`MAX_FILE_BYTES`]: a larger stream is refused and the temporary file removed.
fn store(
    data_dir: &Path,
    dir: &Path,
    name: &str,
    mut src: impl Read,
) -> CortexResult<(PathBuf, u64)> {
    std::fs::create_dir_all(dir).map_err(|e| CortexError::io("attachments folder", &e))?;
    // Real folders inside the data folder: never written through a link planted on the way.
    let inside = match (std::fs::canonicalize(data_dir), std::fs::canonicalize(dir)) {
        (Ok(root), Ok(real)) => real.starts_with(root),
        _ => false,
    };
    if !inside || !real_folders(data_dir, dir) {
        return Err(CortexError::InvalidData(
            "The attachments folder is not a plain folder of the data folder.".into(),
        ));
    }
    let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".attachment.tmp-{}-{n}", std::process::id()));
    let result = (|| -> std::io::Result<u64> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        let copied = std::io::copy(&mut (&mut src).take(MAX_FILE_BYTES + 1), &mut f)?;
        f.flush()?;
        f.sync_all()?;
        Ok(copied)
    })();
    let copied = match result {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(CortexError::io("copying the attachment failed", &e));
        }
    };
    if copied > MAX_FILE_BYTES {
        let _ = std::fs::remove_file(&tmp);
        return Err(CortexError::InvalidData(too_large()));
    }
    // The final name is taken exclusively (a hard link fails if the name exists): two attaches at
    // once never overwrite each other's copy.
    for _ in 0..1000 {
        let target = dir.join(unique_name(dir, name));
        // Never outside the chat's folder, whatever the name became.
        if target.parent() != Some(dir) {
            break;
        }
        match std::fs::hard_link(&tmp, &target) {
            Ok(()) => {
                let _ = std::fs::remove_file(&tmp);
                return Ok((target, copied));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(CortexError::io("copying the attachment failed", &e));
            }
        }
    }
    let _ = std::fs::remove_file(&tmp);
    Err(CortexError::InvalidData("Not a valid file name.".into()))
}

fn too_large() -> String {
    "Larger than 20 MB: attach a smaller file.".into()
}

/// Copies one source file into `dir` (a chat's attachments folder under `data_dir`). The source is
/// only read: a symlink, a folder, an unreadable or a too large file is refused with a reason.
pub fn copy_in(data_dir: &Path, dir: &Path, source: &Path) -> CortexResult<Attachment> {
    let meta = std::fs::symlink_metadata(source)
        .map_err(|_| CortexError::NotFound("The file does not exist or cannot be read.".into()))?;
    // Its identity now, with the check (on Windows a later lookup could see a swapped file).
    let checked = crate::platform::fs_safety::id_from_meta(&meta, source, false)
        .map_err(|_| CortexError::NotFound("The file does not exist or cannot be read.".into()))?;
    let ft = meta.file_type();
    if ft.is_symlink() {
        return Err(CortexError::InvalidData(
            "A symbolic link: attach the file it points to instead.".into(),
        ));
    }
    if ft.is_dir() {
        return Err(CortexError::InvalidData(
            "A folder: attach the files inside it instead.".into(),
        ));
    }
    if !ft.is_file() {
        return Err(CortexError::InvalidData("Not a regular file.".into()));
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(CortexError::InvalidData(too_large()));
    }
    let f = std::fs::File::open(source)
        .map_err(|_| CortexError::InvalidData("The file cannot be read.".into()))?;
    // The file opened is the one checked (no link swapped in between).
    {
        let opened = f
            .metadata()
            .map_err(|_| CortexError::InvalidData("The file cannot be read.".into()))?;
        if !crate::platform::fs_safety::is_checked_file(&f, &opened, checked) || !opened.is_file() {
            return Err(CortexError::InvalidData(
                "The file changed while it was being attached.".into(),
            ));
        }
    }
    let name = sanitize(
        &source
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
    );
    let (target, size) = store(data_dir, dir, &name, f)?;
    attachment_of(data_dir, &target, size)
}

/// Saves pasted bytes (a screenshot) as `name` (sanitised) in `dir`.
pub fn save_bytes(
    data_dir: &Path,
    dir: &Path,
    name: &str,
    bytes: &[u8],
) -> CortexResult<Attachment> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(CortexError::InvalidData(too_large()));
    }
    let (target, size) = store(data_dir, dir, &sanitize(name), bytes)?;
    attachment_of(data_dir, &target, size)
}

fn attachment_of(data_dir: &Path, target: &Path, size: u64) -> CortexResult<Attachment> {
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(Attachment {
        mime: mime_of(&name).into(),
        path: relative(data_dir, target)?,
        name,
        size,
    })
}

/// The name a pasted image is saved under: `pasted-<yyyyMMdd-HHmmss>.<ext>` (local time), the
/// extension from the image's bytes (PNG, JPEG, GIF, WebP, TIFF, HEIC; anything else `.png`), so the
/// name, the MIME type and the bytes agree.
pub fn pasted_name(now: chrono::DateTime<chrono::Local>, bytes: &[u8]) -> String {
    let ext = if bytes.starts_with(b"\xFF\xD8\xFF") {
        "jpg"
    } else if bytes.starts_with(b"GIF8") {
        "gif"
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "webp"
    } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        "tiff"
    } else if bytes.len() >= 12
        && &bytes[4..8] == b"ftyp"
        && matches!(&bytes[8..12], b"heic" | b"heix" | b"mif1")
    {
        "heic"
    } else {
        "png"
    };
    format!("pasted-{}.{ext}", now.format("%Y%m%d-%H%M%S"))
}

/// The attachments chosen for a message, checked again at send time: each one inside `dir` (the
/// chat's folder), a regular file, ≤ 20 MB; at most [`MAX_FILES`]; duplicates dropped.
pub fn for_message(data_dir: &Path, dir: &Path, rels: &[String]) -> CortexResult<Vec<Attachment>> {
    let mut out: Vec<Attachment> = vec![];
    for rel in rels {
        if out.iter().any(|a| &a.path == rel) {
            continue;
        }
        let (path, meta, _) = resolve_meta(data_dir, rel)?;
        if path.parent() != Some(dir) {
            return Err(CortexError::InvalidData(
                "That attachment belongs to another chat.".into(),
            ));
        }
        let size = meta.len();
        if size > MAX_FILE_BYTES {
            return Err(CortexError::InvalidData(too_large()));
        }
        out.push(attachment_of(data_dir, &path, size)?);
    }
    if out.len() > MAX_FILES {
        return Err(CortexError::InvalidData(too_many()));
    }
    Ok(out)
}

pub fn too_many() -> String {
    format!("At most {MAX_FILES} files in a message.")
}

/// The folders the messages' attachments live in (absolute and resolved, as Claude Code matches its
/// permission rules on the real path; existing real folders under `data_dir/attachments/`), each
/// once, in order: an area chat's turn reaches them with `--add-dir`. Only `attachments/<chat id>/…`.
pub fn area_dirs(data_dir: &Path, all: &[&Attachment]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for a in all {
        let parts: Vec<&str> = a.path.split('/').collect();
        if let [DIR, chat, _] = parts.as_slice() {
            // T32b (L4): the chat's segment is a chat id, never `.` or empty (the whole folder).
            if !plain_relative(&a.path) || !crate::chat::model::is_uuid(chat) {
                continue;
            }
            let d = data_dir.join(DIR).join(chat);
            if !real_folders(data_dir, &d) {
                continue;
            }
            let Ok(real) = std::fs::canonicalize(&d) else {
                continue;
            };
            let s = real.to_string_lossy().into_owned();
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    out
}
