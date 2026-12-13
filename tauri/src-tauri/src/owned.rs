//! T34 (H2b, M1): the Cortex-owned files that decide who may use Full, guarded around every Full turn.
//!
//! A Full turn (an area chat's, or a bot's own chat in «Full access») has the user's built-in tools,
//! Bash included. Claude Code's sandbox keeps Bash out of `<data>` ([`crate::chat::full_sandbox`]);
//! this is the check behind it. When the first Full turn of a data folder starts, the files below
//! are snapshotted; while one runs, every place that is about to trust them ([`verify`]) and the end
//! of each Full turn put back any change Cortex did not make itself, and the turn's end reports them
//! ([`Guard::finish`]) so the caller raises one Attention.
//!
//! Guarded: `chat-full-mode.json`; every bot's `bot.json` (one that appears is set aside as
//! `bot.json.refused`, one that moved or vanished is written back); every file under `hooks/`,
//! `claude-theme/` and `shell-integration/`; and in every chat file (`conversations/<area>/<chat>.json`,
//! `bots/<bot>/chats/<chat>.json`) the mode: a chat that became Full, or whose Full changed hands
//! (`modeSetBy`) or folder (`workspace`: a Session's worktree needs no confirmation, so a Full chat
//! moved to another «worktree» is a new Full), without Cortex writing it, gets its mode back (Read
//! if its folder changed).
//!
//! Fail closed: Cortex reports each of its own writes here with what it wrote ([`wrote`],
//! [`chat_written`]), never «the file changed since», so a write Cortex makes during a Full turn
//! can never launder a change the turn made; and a writer that reads before writing ([`crate::bots::store::BotStore::modify`])
//! verifies first, so it never builds on a forged file.

use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};

/// Top-level files and folders of `<data>` guarded here.
pub const FULL_MODE_FILE: &str = crate::chat::full_mode::FILE;
pub const GUARDED_DIRS: [&str; 3] = [
    crate::claude_session::hooks::HOOKS_DIR,
    crate::claude_session::theme::PLUGIN_DIR,
    crate::terminal::shell_integration::DIR,
];
const BOTS: &str = crate::bots::store::BOTS_DIR;
const BOT_FILE: &str = crate::bots::model::BOT_FILE;
/// A file Cortex finds that it did not write is renamed with this suffix (kept for the user, never
/// read by Cortex or Claude Code).
pub const REFUSED: &str = ".refused";

#[derive(Debug, Clone, PartialEq, Eq)]
enum Seen {
    Absent,
    /// A regular file: bytes and (Unix) permission bits.
    File(Vec<u8>, u32),
    /// A symlink, a folder or anything else where a file was.
    Other,
}

/// A chat file's mode, as on disk (`conversation.mode`, `conversation.modeSetBy`; `Null` if absent),
/// and where it runs (`conversation.workspace`: Session id upper-cased, path).
#[derive(Debug, Clone, PartialEq, Default)]
struct Mark {
    mode: Value,
    by: Value,
    ws: (Option<String>, Option<String>),
}

impl Mark {
    fn full(&self) -> bool {
        self.mode == "full"
    }
}

/// Full where it was not, or Full now set by someone else or in another folder.
fn escalated(base: Option<&Mark>, now: &Mark) -> bool {
    now.full() && base.is_none_or(|b| !b.full() || b.by != now.by || b.ws != now.ws)
}

/// The mode to put back: the known one, or Read if there is none or the folder changed.
fn lowered(base: Option<&Mark>, now: &Mark) -> Option<Mark> {
    base.filter(|b| !b.mode.is_null() && b.ws == now.ws).cloned()
}

fn ws_key(session: Option<&str>, path: Option<&str>) -> (Option<String>, Option<String>) {
    (session.map(str::to_uppercase), path.map(str::to_string))
}

#[derive(Debug, Clone, Default)]
struct ChatSeen {
    /// The last mode Cortex knows as legitimate (`None`: the file did not exist).
    mark: Option<Mark>,
    /// Length, mtime and (Unix) ctime and inode when `mark` was last checked against the file: the
    /// same stamp means the file was not touched (a ctime cannot be set back).
    stamp: Option<Stamp>,
}

type Stamp = (u64, Option<std::time::SystemTime>, i64, i64, u64);

#[derive(Default)]
struct State {
    active: usize,
    files: BTreeMap<PathBuf, Seen>,
    chats: BTreeMap<PathBuf, ChatSeen>,
    restored: Vec<String>,
}

static REG: LazyLock<Mutex<HashMap<PathBuf, State>>> = LazyLock::new(Default::default);

fn reg() -> MutexGuard<'static, HashMap<PathBuf, State>> {
    REG.lock().unwrap_or_else(|e| e.into_inner())
}

/* ---------- Reading ---------- */

#[cfg(unix)]
fn perm_bits(m: &std::fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    m.permissions().mode() & 0o7777
}

#[cfg(not(unix))]
fn perm_bits(m: &std::fs::Metadata) -> u32 {
    u32::from(m.permissions().readonly())
}

fn read_seen(p: &Path) -> Seen {
    match std::fs::symlink_metadata(p) {
        Err(_) => Seen::Absent,
        Ok(m) if m.file_type().is_file() => match std::fs::read(p) {
            Ok(b) => Seen::File(b, perm_bits(&m)),
            Err(_) => Seen::Other,
        },
        Ok(_) => Seen::Other,
    }
}

fn stamp_of(p: &Path) -> Option<Stamp> {
    let m = std::fs::symlink_metadata(p).ok()?;
    if !m.file_type().is_file() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some((m.len(), m.modified().ok(), m.ctime(), m.ctime_nsec(), m.ino()))
    }
    // No ctime: never trusted, every check reads the file.
    #[cfg(not(unix))]
    {
        let _ = m;
        None
    }
}

#[derive(Deserialize)]
struct ChatFileHead {
    #[serde(default)]
    conversation: Option<ConversationHead>,
}

#[derive(Deserialize)]
struct ConversationHead {
    #[serde(default)]
    mode: Value,
    #[serde(rename = "modeSetBy", default)]
    by: Value,
    #[serde(default)]
    workspace: Value,
}

fn mark_of(p: &Path) -> Option<Mark> {
    let m = std::fs::symlink_metadata(p).ok()?;
    if !m.file_type().is_file() {
        return None;
    }
    let bytes = std::fs::read(p).ok()?;
    let head: ChatFileHead = serde_json::from_slice(&bytes).ok()?;
    let c = head.conversation?;
    let s = |k: &str| c.workspace.get(k).and_then(Value::as_str);
    Some(Mark {
        ws: ws_key(s("sessionID"), s("path")),
        mode: c.mode,
        by: c.by,
    })
}

fn children(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut out: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    out.sort();
    out
}

fn skipped(p: &Path) -> bool {
    let n = p.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    n.ends_with(".tmp") || n.ends_with(REFUSED)
}

fn walk(dir: &Path, out: &mut BTreeSet<PathBuf>) {
    for p in children(dir) {
        if skipped(&p) {
            continue;
        }
        match std::fs::symlink_metadata(&p) {
            Ok(m) if m.file_type().is_dir() => walk(&p, out),
            Ok(_) => {
                out.insert(p);
            }
            Err(_) => {}
        }
    }
}

/// The guarded files that exist now (plus `chat-full-mode.json`, guarded even when absent).
fn owned_files(data: &Path) -> BTreeSet<PathBuf> {
    let mut out = BTreeSet::new();
    out.insert(data.join(FULL_MODE_FILE));
    for d in children(&data.join(BOTS)) {
        let f = d.join(BOT_FILE);
        if std::fs::symlink_metadata(&f).is_ok() {
            out.insert(f);
        }
    }
    for g in GUARDED_DIRS {
        walk(&data.join(g), &mut out);
    }
    out
}

/// The chat files that exist now.
fn chat_files(data: &Path) -> BTreeSet<PathBuf> {
    let mut out = BTreeSet::new();
    let json = |p: &Path| {
        p.extension().is_some_and(|e| e == "json")
            && p.file_name().is_some_and(|n| n != crate::chat::archive::INDEX_NAME)
    };
    for d in children(&data.join("conversations")) {
        out.extend(children(&d).into_iter().filter(|p| json(p)));
    }
    for d in children(&data.join(BOTS)) {
        out.extend(children(&d.join("chats")).into_iter().filter(|p| json(p)));
    }
    out
}

fn describe(data: &Path, p: &Path) -> String {
    p.strip_prefix(data)
        .map(|r| r.to_string_lossy().into_owned())
        .unwrap_or_else(|_| p.to_string_lossy().into_owned())
}

/* ---------- Putting back ---------- */

fn set_aside(p: &Path) -> bool {
    let mut name = p.file_name().unwrap_or_default().to_os_string();
    name.push(REFUSED);
    let target = p.with_file_name(name);
    let _ = std::fs::remove_file(&target);
    std::fs::rename(p, &target).is_ok() || std::fs::remove_file(p).is_ok()
}

fn restore_file(p: &Path, base: &Seen) -> bool {
    match base {
        Seen::Other => true,
        Seen::Absent => match std::fs::symlink_metadata(p) {
            Err(_) => true,
            Ok(m) if m.file_type().is_dir() => {
                let mut name = p.file_name().unwrap_or_default().to_os_string();
                name.push(REFUSED);
                std::fs::rename(p, p.with_file_name(name)).is_ok()
            }
            Ok(_) => set_aside(p),
        },
        Seen::File(bytes, bits) => {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            // A symlink or a folder where the file was: out of the way first (write_atomic renames over
            // a symlink, never through it).
            if std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_dir()) {
                let mut name = p.file_name().unwrap_or_default().to_os_string();
                name.push(REFUSED);
                let _ = std::fs::rename(p, p.with_file_name(name));
            }
            if crate::json_io::write_atomic(p, bytes).is_err() {
                return false;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(*bits));
            }
            #[cfg(not(unix))]
            let _ = bits;
            true
        }
    }
}

/// Puts the chat file's mode back to `base` (absent: Read, no «set by»).
fn lower_chat_file(p: &Path, base: Option<Mark>) -> bool {
    let Ok(bytes) = std::fs::read(p) else {
        return false;
    };
    let Ok(mut v) = serde_json::from_slice::<Value>(&bytes) else {
        return false;
    };
    let Some(c) = v.get_mut("conversation").and_then(Value::as_object_mut) else {
        return false;
    };
    let (mode, by) = match base {
        Some(b) => (b.mode, b.by),
        None => (Value::from("readOnly"), Value::Null),
    };
    c.insert("mode".into(), mode);
    if by.is_null() {
        c.remove("modeSetBy");
    } else {
        c.insert("modeSetBy".into(), by);
    }
    crate::json_io::write_json_atomic_unescaped(p, &v).is_ok()
}

fn verify_locked(data: &Path, st: &mut State) -> Vec<String> {
    let mut out = vec![];
    let mut paths: BTreeSet<PathBuf> = st.files.keys().cloned().collect();
    paths.extend(owned_files(data));
    for p in paths {
        let base = st.files.get(&p).cloned().unwrap_or(Seen::Absent);
        if base == Seen::Other {
            continue;
        }
        let now = read_seen(&p);
        if now == base {
            continue;
        }
        let what = describe(data, &p);
        out.push(if restore_file(&p, &base) {
            what
        } else {
            format!("{what} (could not be put back)")
        });
    }
    let mut paths: BTreeSet<PathBuf> = st.chats.keys().cloned().collect();
    paths.extend(chat_files(data));
    for p in paths {
        let stamp = stamp_of(&p);
        let seen = st.chats.entry(p.clone()).or_default();
        if stamp.is_some() && seen.stamp == stamp {
            continue;
        }
        let mut lowered_now = false;
        match mark_of(&p) {
            Some(now) if escalated(seen.mark.as_ref(), &now) => {
                lowered_now = true;
                let what = format!("{} (mode)", describe(data, &p));
                out.push(if lower_chat_file(&p, lowered(seen.mark.as_ref(), &now)) {
                    what
                } else {
                    format!("{what} (could not be put back)")
                });
            }
            // A lower mode (or an unreadable file, which never runs Full) is no threat: it is the
            // new reference.
            Some(now) => seen.mark = Some(now),
            None => {}
        }
        // The stamp taken before reading (a write while reading leaves it stale: read again next
        // time); after a put-back, none (the next check reads the file).
        seen.stamp = if lowered_now { None } else { stamp };
    }
    st.restored.extend(out.iter().cloned());
    out
}

/* ---------- The API ---------- */

/// One Full turn: the files are guarded from [`begin`] until the last guard of the data folder ends.
pub struct Guard {
    data: PathBuf,
    done: bool,
}

/// A Full turn starts: the first one of the data folder snapshots the guarded files.
pub fn begin(data: &Path) -> Guard {
    let mut r = reg();
    let st = r.entry(data.to_path_buf()).or_default();
    if st.active == 0 {
        st.files = owned_files(data)
            .into_iter()
            .map(|p| {
                let s = read_seen(&p);
                (p, s)
            })
            .collect();
        st.chats = chat_files(data)
            .into_iter()
            .map(|p| {
                let seen = ChatSeen {
                    mark: mark_of(&p),
                    stamp: stamp_of(&p),
                };
                (p, seen)
            })
            .collect();
        st.restored.clear();
    }
    st.active += 1;
    Guard {
        data: data.to_path_buf(),
        done: false,
    }
}

fn end(data: &Path) -> Vec<String> {
    let mut r = reg();
    let Some(st) = r.get_mut(data) else {
        return vec![];
    };
    verify_locked(data, st);
    st.active = st.active.saturating_sub(1);
    let out = std::mem::take(&mut st.restored);
    if st.active == 0 {
        r.remove(data);
    }
    out
}

impl Guard {
    /// The turn ended: a last check, then what was put back during the turn (to report).
    pub fn finish(mut self) -> Vec<String> {
        self.done = true;
        end(&self.data)
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if !self.done {
            let _ = end(&self.data);
        }
    }
}

/// Is a Full turn running on this data folder?
pub fn active(data: &Path) -> bool {
    reg().get(data).is_some_and(|s| s.active > 0)
}

/// Before trusting a guarded file while a Full turn may be running: puts back what Cortex did not
/// write. Returns what was put back now (reported at the turn's end). No Full turn: nothing.
pub fn verify(data: &Path) -> Vec<String> {
    let mut r = reg();
    match r.get_mut(data) {
        Some(st) if st.active > 0 => verify_locked(data, st),
        _ => vec![],
    }
}

/// Cortex wrote (`Some`) or removed (`None`) a guarded file: that is its new reference. Call it
/// right after the write, with the bytes written (never re-read: the turn could have written since).
pub fn wrote(data: &Path, path: &Path, bytes: Option<&[u8]>) {
    let mut r = reg();
    let Some(st) = r.get_mut(data).filter(|s| s.active > 0) else {
        return;
    };
    let seen = match bytes {
        None => Seen::Absent,
        Some(b) => Seen::File(
            b.to_vec(),
            std::fs::symlink_metadata(path)
                .map(|m| perm_bits(&m))
                .unwrap_or(0o644),
        ),
    };
    st.files.insert(path.to_path_buf(), seen);
}

fn mark_from(c: &crate::chat::model::Conversation) -> Mark {
    Mark {
        mode: serde_json::to_value(c.mode).unwrap_or(Value::Null),
        by: c
            .mode_set_by
            .as_ref()
            .and_then(|b| serde_json::to_value(b).ok())
            .unwrap_or(Value::Null),
        ws: ws_key(c.workspace.session_id.as_deref(), c.workspace.path.as_deref()),
    }
}

/// Cortex is about to write this chat file: its mode is the new reference. Call it before the write.
pub fn chat_written(data: &Path, path: &Path, c: &crate::chat::model::Conversation) {
    let mut r = reg();
    let Some(st) = r.get_mut(data).filter(|s| s.active > 0) else {
        return;
    };
    st.chats.insert(
        path.to_path_buf(),
        ChatSeen {
            mark: Some(mark_from(c)),
            stamp: None,
        },
    );
}

/// A chat was just read from disk while a Full turn may be running: a Full that Cortex did not set
/// is lowered in `c` (the caller saves it) and reported. `true`: lowered.
pub fn loaded_chat(data: &Path, path: &Path, c: &mut crate::chat::model::Conversation) -> bool {
    let mut r = reg();
    let Some(st) = r.get_mut(data).filter(|s| s.active > 0) else {
        return false;
    };
    let base = st.chats.get(path).and_then(|s| s.mark.clone());
    let now = mark_from(c);
    if !escalated(base.as_ref(), &now) {
        return false;
    }
    let (mode, by) = match lowered(base.as_ref(), &now) {
        Some(b) => (
            serde_json::from_value(b.mode.clone()).unwrap_or_default(),
            serde_json::from_value(b.by.clone()).ok().flatten(),
        ),
        None => (crate::chat::model::ChatMode::ReadOnly, None),
    };
    c.mode = mode;
    c.mode_set_by = by;
    st.restored.push(format!("{} (mode)", describe(data, path)));
    true
}

/// The Attention's text for what a Full turn changed and Cortex put back.
pub fn report(restored: &[String]) -> String {
    format!(
        "Cortex put back what the turn changed: {}. A Full turn never changes who may use Full; Bash in Full runs in Claude Code's sandbox, so this means something ran outside it (a hook, an excluded command, an MCP server).",
        restored.join(", ")
    )
}

/// How many changes were put back so far during the running Full turns (see [`restored_since`]).
pub fn restored_count(data: &Path) -> usize {
    reg().get(data).map_or(0, |s| s.restored.len())
}

/// What was put back since [`restored_count`] said `from` (drained only when the turns end).
pub fn restored_since(data: &Path, from: usize) -> Vec<String> {
    reg()
        .get(data)
        .map(|s| s.restored.iter().skip(from).cloned().collect())
        .unwrap_or_default()
}
