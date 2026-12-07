//! T18c: what an area gives to the index, as candidates with a stamp (the text is read only for the
//! candidates whose stamp changed).
//!
//! - **Notes & files** (`file:<path>`): the scanner's files (its rules: excluded and hidden folders,
//!   at most 5,000 notes and 20,000 files, symlinks only inside the area), up to 2 MB, not images, not
//!   binary (a NUL byte in the first 8,000), never inside the data folder or an excluded path (the
//!   secret store's file). Stamp: modification time and size.
//! - **Bot memories** (`memory:<BOT>:<file>`): SOUL, MEMORY and instructions of the bots enabled in the
//!   area (archived left out). Stamp: time, size and the bot's name (in the title).
//! - **Chats** (`chat:<ID>`): the transcript without tool lines (`knowledge::transcript_text`).
//!   Stamp: last activity, title, archived, turn state and the last message's preview.
//! - **Sessions** (`session:<ID>`): prompts and summary (`knowledge::session_summary`, without the
//!   worktree diff: no git at indexing time). Stamp: a hash of the text.
//!
//! MCP servers are live sources: never indexed. Nothing outside the area folders and the data folder's
//! bot memories, chats and Sessions is read.

use crate::files::{encoding, scanner};
use crate::knowledge::{self, KnowledgeHost};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Text files up to this size are indexed (the scanner's limit for notes).
pub const MAX_FILE: u64 = 2_000_000;
/// Bytes looked at to decide whether a file is binary (as the files preview).
const SNIFF: usize = 8000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Group {
    Notes,
    Memories,
    History,
}

impl Group {
    pub fn as_str(self) -> &'static str {
        match self {
            Group::Notes => "notes",
            Group::Memories => "memories",
            Group::History => "history",
        }
    }
}

/// An area to index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Area {
    /// Uppercase UUID.
    pub id: String,
    pub root: PathBuf,
    /// The folder is missing: its notes stay as they were indexed.
    pub missing: bool,
}

/// Where the index reads from. The app implements it on its stores; the tests on fixtures in /tmp.
pub trait IndexHost: Send + Sync {
    fn areas(&self) -> Vec<Area>;
    fn knowledge(&self) -> &dyn KnowledgeHost;
}

#[derive(Debug, Clone)]
pub enum Source {
    File(PathBuf),
    Memory(PathBuf),
    Chat(String),
    Session(String),
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub item_ref: String,
    pub grp: Group,
    pub kind: &'static str,
    pub title: String,
    pub stamp: String,
    pub source: Source,
}

pub fn file_ref(path: &str) -> String {
    format!("file:{path}")
}

fn file_stamp(mtime: f64, size: u64) -> String {
    format!("{mtime}:{size}")
}

fn parse_file_stamp(s: &str) -> Option<(f64, u64)> {
    let (m, z) = s.split_once(':')?;
    Some((m.parse().ok()?, z.split(':').next()?.parse().ok()?))
}

/// The relative prefixes, inside `root`, of paths never indexed (the data folder, the secret file).
pub fn excluded_inside(root: &Path, excluded: &[PathBuf]) -> Vec<String> {
    let Ok(root) = std::fs::canonicalize(root) else {
        return vec![];
    };
    excluded
        .iter()
        .filter_map(|p| {
            let real = real_path(p);
            let rest = real.strip_prefix(&root).ok()?;
            Some(rest.to_string_lossy().trim_end_matches('/').to_string())
        })
        .collect()
}

/// The path resolved (its folder, if the file does not exist yet).
fn real_path(p: &Path) -> PathBuf {
    if let Ok(r) = std::fs::canonicalize(p) {
        return r;
    }
    match (p.parent().map(std::fs::canonicalize), p.file_name()) {
        (Some(Ok(dir)), Some(name)) => dir.join(name),
        _ => p.to_path_buf(),
    }
}

fn under(path: &str, prefixes: &[String]) -> bool {
    prefixes
        .iter()
        .any(|p| p.is_empty() || path == p || path.starts_with(&format!("{p}/")))
}

/// A relative path the scanner would list (for the watcher's single paths).
pub fn path_indexable(rel: &str) -> bool {
    let comps: Vec<&str> = rel.split('/').collect();
    if comps.iter().any(|c| {
        c.is_empty()
            || *c == "."
            || *c == ".."
            || scanner::EXCLUDED.contains(c)
            || c.starts_with(".cortex-tmp-")
            || c.starts_with(".cortex-rename-")
    }) {
        return false;
    }
    let hidden = comps.iter().any(|c| c.starts_with('.'));
    !(hidden && !scanner::is_markdown(rel)) && scanner::kind_of(rel) != scanner::FileKind::Image
}

/// The notes and files of an area: the scanner's entries (with the previous titles as its cache).
pub fn file_candidates(
    area: &Area,
    previous: &HashMap<String, (String, String)>,
    opts: &scanner::ScanOptions,
    excluded: &[PathBuf],
) -> Option<Vec<Candidate>> {
    if area.missing {
        return None;
    }
    let cache: HashMap<String, scanner::FileEntry> = previous
        .iter()
        .filter_map(|(r, (stamp, title))| {
            let path = r.strip_prefix("file:")?;
            let (mtime, size) = parse_file_stamp(stamp)?;
            Some((
                path.to_string(),
                scanner::FileEntry {
                    path: path.to_string(),
                    name: path.rsplit('/').next().unwrap_or(path).to_string(),
                    kind: scanner::kind_of(path),
                    size,
                    mtime,
                    title: scanner::is_markdown(path).then(|| title.clone()),
                    tags: vec![],
                },
            ))
        })
        .collect();
    let scan = scanner::scan(&area.root, &cache, opts).ok()?;
    let skip = excluded_inside(&area.root, excluded);
    Some(
        scan.entries
            .into_iter()
            .filter(|e| {
                e.kind != scanner::FileKind::Image && e.size <= MAX_FILE && !under(&e.path, &skip)
            })
            .map(|e| Candidate {
                item_ref: file_ref(&e.path),
                grp: Group::Notes,
                kind: if e.kind == scanner::FileKind::Note {
                    "note"
                } else {
                    "file"
                },
                title: e.title.clone().unwrap_or_else(|| e.path.clone()),
                stamp: file_stamp(e.mtime, e.size),
                source: Source::File(area.root.join(&e.path)),
            })
            .collect(),
    )
}

/// What a single path of an area is now.
pub enum PathNow {
    /// An indexable file.
    File(Candidate),
    /// Gone, or not indexable: whatever the index has at (or under) it goes.
    Gone,
    /// A folder: the caller compares the whole area again.
    Folder,
}

/// One path of the area as it is now.
pub fn file_candidate(area: &Area, rel: &str, excluded: &[PathBuf]) -> PathNow {
    if !path_indexable(rel) || under(rel, &excluded_inside(&area.root, excluded)) {
        return PathNow::Gone;
    }
    let abs = area.root.join(rel);
    let Ok(lmeta) = std::fs::symlink_metadata(&abs) else {
        return PathNow::Gone;
    };
    if lmeta.is_dir() {
        return PathNow::Folder;
    }
    // T18d: `rel` may come from an agent (`cortex_read`). `symlink_metadata` only looks at the last
    // component: a linked folder on the way (`door/x.md`, `door` → outside) must not lead out of the
    // area, nor into a hidden, dependency or excluded folder of it.
    let Ok(root) = std::fs::canonicalize(&area.root) else {
        return PathNow::Gone;
    };
    let Some(real) = scanner::contained_target(&abs, &root) else {
        return PathNow::Gone;
    };
    let real_rel = real
        .strip_prefix(&root)
        .ok()
        .and_then(|p| p.to_str())
        .unwrap_or("");
    if !path_indexable(real_rel) || under(real_rel, &excluded_inside(&root, excluded)) {
        return PathNow::Gone;
    }
    let meta = if lmeta.file_type().is_symlink() {
        match std::fs::metadata(&abs) {
            Ok(m) if m.is_file() => m,
            _ => return PathNow::Gone,
        }
    } else if lmeta.is_file() {
        lmeta
    } else {
        return PathNow::Gone;
    };
    if meta.len() > MAX_FILE {
        return PathNow::Gone;
    }
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let note = scanner::is_markdown(rel);
    let title = if note {
        scanner::read_metadata(&abs, name, 16 * 1024)
            .map(|(t, _)| t)
            .unwrap_or_else(|| name.to_string())
    } else {
        rel.to_string()
    };
    PathNow::File(Candidate {
        item_ref: file_ref(rel),
        grp: Group::Notes,
        kind: if note { "note" } else { "file" },
        title,
        stamp: file_stamp(scanner::mtime_of(&meta), meta.len()),
        source: Source::File(abs),
    })
}

fn meta_stamp(path: &Path) -> Option<String> {
    let m = std::fs::metadata(path).ok()?;
    Some(file_stamp(scanner::mtime_of(&m), m.len()))
}

/// The memories of the bots enabled in the area.
pub fn memory_candidates(host: &dyn KnowledgeHost, area: &str) -> Vec<Candidate> {
    let mut out = vec![];
    for (dir, bot) in host.bots() {
        if bot.archived || !bot.is_enabled_on(area) {
            continue;
        }
        for f in knowledge::memory_files(&dir) {
            let path = dir.join(&f);
            let Some(stamp) = meta_stamp(&path) else {
                continue;
            };
            out.push(Candidate {
                item_ref: knowledge::memory_ref(&bot.id, &f),
                grp: Group::Memories,
                kind: "memory",
                title: format!("{} · {}", knowledge::memory_title(&f), bot.name),
                stamp: format!("{stamp}:{}", bot.name),
                source: Source::Memory(path),
            });
        }
    }
    out
}

pub fn chat_candidates(host: &dyn KnowledgeHost, area: &str) -> Vec<Candidate> {
    host.chats(area)
        .into_iter()
        .filter(|c| crate::chat::model::is_uuid(&c.id))
        .map(|c| Candidate {
            item_ref: format!("chat:{}", c.id.to_uppercase()),
            grp: Group::History,
            kind: "chat",
            title: c.title.clone(),
            // The last activity alone has whole seconds on disk: the last message's preview and the
            // turn state tell a turn that ended within the same second.
            stamp: crate::files::doc::hash(
                format!(
                    "{}|{}|{}|{:?}|{}",
                    c.updated_at.to_rfc3339(),
                    c.archived,
                    c.title,
                    c.last_turn,
                    c.preview.as_deref().unwrap_or("")
                )
                .as_bytes(),
            )[..16]
                .to_string(),
            source: Source::Chat(c.id.to_uppercase()),
        })
        .collect()
}

pub fn session_candidates(host: &dyn KnowledgeHost, area: &str) -> Vec<Candidate> {
    host.sessions(area)
        .into_iter()
        .map(|v| {
            let text = knowledge::session_summary(&v, None);
            let s = &v.session;
            Candidate {
                item_ref: format!("session:{}", s.id.to_uppercase()),
                grp: Group::History,
                kind: "session",
                title: s.title.clone(),
                stamp: crate::files::doc::hash(format!("{}\n{text}", s.title).as_bytes())[..16]
                    .to_string(),
                source: Source::Session(text),
            }
        })
        .collect()
}

/// A text file's content for the index (and `cortex_read`): `None` if binary or unreadable.
pub fn read_text_file(path: &Path) -> Option<String> {
    let f = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    f.take(MAX_FILE + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_FILE || bytes[..bytes.len().min(SNIFF)].contains(&0) {
        return None;
    }
    let (text, _, _) = encoding::decode(&bytes);
    Some(encoding::normalize_newlines(&text))
}

/// The candidate's text (`None`: nothing to index, e.g. a binary file or a chat that is gone).
pub fn text_of(host: &dyn KnowledgeHost, area: &str, c: &Candidate) -> Option<String> {
    match &c.source {
        Source::File(p) => read_text_file(p),
        Source::Memory(p) => read_text_file(p),
        Source::Chat(id) => host
            .chat(area, id)
            .ok()
            .filter(|conv| conv.project_id.eq_ignore_ascii_case(area))
            .map(|conv| knowledge::transcript_text(&conv)),
        Source::Session(text) => Some(text.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexable_paths_follow_the_scanner() {
        assert!(path_indexable("notes/a.md"));
        assert!(path_indexable("src/main.rs"));
        assert!(path_indexable(".claude/agents/x.md"));
        assert!(!path_indexable(".env"));
        assert!(!path_indexable(".mcp.json"));
        assert!(!path_indexable("node_modules/x/readme.md"));
        assert!(!path_indexable("a/.git/config"));
        assert!(!path_indexable("img/logo.png"));
        assert!(!path_indexable("notes/.cortex-tmp-1"));
        assert!(!path_indexable("../x.md"));
    }

    #[test]
    fn stamps_round_trip() {
        assert_eq!(parse_file_stamp(&file_stamp(12.5, 7)), Some((12.5, 7)));
        assert_eq!(parse_file_stamp("x"), None);
    }

    #[test]
    fn excluded_prefixes() {
        let root = PathBuf::from("/tmp");
        let inside = root.join("cortex-x");
        assert!(under(
            "cortex-x/a.md",
            &excluded_inside(&root, std::slice::from_ref(&inside))
        ));
        assert!(!under("cortex-xy/a.md", &excluded_inside(&root, &[inside])));
        assert!(excluded_inside(&root, &[PathBuf::from("/elsewhere/x")]).is_empty());
    }
}
