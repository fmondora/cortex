//! T18a: the Knowledge section's read-only sources, per place (an area, or a bot's own folder).
//!
//! - **Bot memories**: `SOUL.md`, `MEMORY.md` and `istruzioni/*.md` of the bots enabled in the area
//!   (archived bots left out), or of the bot itself in its own place.
//! - **Session & chat history**: the area's chats (archived included) and Sessions.
//!
//! Notes & files come from the files service (`files/`), MCP servers from the agentic map
//! (`agentic/scan.rs`): both are listed by the frontend with their own commands.
//!
//! Every item has a stable reference (`ref`), used to open it in a tab and, later (T18d), by
//! `cortex_read`: `memory:<BOT-ID>:SOUL.md`, `memory:<BOT-ID>:istruzioni/<name>.md`, `chat:<CHAT-ID>`,
//! `session:<SESSION-ID>`. A reference outside the place is refused as not found.
//!
//! This module only reads: there is no write path for these items (memories are edited in the bot's
//! own pages and proposals, chats and Sessions in their panes). It never goes through `WriteGate`.

use crate::bots::model::{BotConfig, MEMORY_FILE, SOUL_FILE};
use crate::chat::model::{iso_secs, ChatSummary, Conversation, Role};
use crate::error::{CortexError, CortexResult};
use crate::sessions::diff::SessionDiff;
use crate::sessions::model::SessionStatus;
use crate::sessions::store::SessionView;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};

/// The folder of a bot's instruction files (name kept on disk).
pub const INSTRUCTIONS_DIR: &str = "istruzioni";
/// Text past this size is cut (same bound as the files preview).
pub const MAX_TEXT: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ItemKind {
    Memory,
    Chat,
    Session,
}

/// A row of a source group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeEntry {
    #[serde(rename = "ref")]
    pub item_ref: String,
    pub kind: ItemKind,
    pub title: String,
    /// A short second line: the file name, «Archived», a Session's status.
    pub detail: String,
    /// ISO 8601 (chats: last activity; Sessions: creation; memories: file modification).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}

/// The memories of one bot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotMemories {
    pub bot_id: String,
    pub bot_name: String,
    pub items: Vec<KnowledgeEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeSources {
    pub place_id: String,
    pub memories: Vec<BotMemories>,
    /// Chats and Sessions, newest first.
    pub history: Vec<KnowledgeEntry>,
}

/// Where the read-only view links to: the live chat, the Session, or the bot's page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeLink {
    /// `chat`, `session` or `bot`.
    pub kind: String,
    pub id: String,
}

/// An item opened in a tab: Markdown text, always read-only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeDoc {
    #[serde(rename = "ref")]
    pub item_ref: String,
    pub kind: ItemKind,
    pub title: String,
    pub text: String,
    /// Always true: the type says so to the UI and to the later `cortex_read`.
    pub read_only: bool,
    /// The text was cut at [`MAX_TEXT`].
    pub truncated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<KnowledgeLink>,
}

/// What the sources are read from. The app implements it on its stores ([`AppKnowledge`]); the tests
/// with fixtures in /tmp.
pub trait KnowledgeHost {
    /// All bots with their folders (archived included).
    fn bots(&self) -> Vec<(PathBuf, BotConfig)>;
    /// The area's chats, archived included.
    fn chats(&self, project_id: &str) -> Vec<ChatSummary>;
    /// A chat of the area as it is, without writing anything.
    fn chat(&self, project_id: &str, chat_id: &str) -> CortexResult<Conversation>;
    /// The area's Sessions.
    fn sessions(&self, project_id: &str) -> Vec<SessionView>;
    /// The Session's changes, if they can be read (git, read-only).
    fn session_diff(&self, session_id: &str) -> Option<SessionDiff>;
}

/* ---------- Places ---------- */

enum Place {
    Project(String),
    Bot(String),
}

fn place_of(place_id: &str) -> Place {
    match crate::bots::place_bot_id(place_id) {
        Some(bot) => Place::Bot(bot),
        None => Place::Project(place_id.to_uppercase()),
    }
}

/// The bots whose memories belong to the place.
fn bots_in(host: &dyn KnowledgeHost, place: &Place) -> Vec<(PathBuf, BotConfig)> {
    host.bots()
        .into_iter()
        .filter(|(_, c)| match place {
            Place::Project(p) => !c.archived && c.is_enabled_on(p),
            Place::Bot(b) => c.id.eq_ignore_ascii_case(b),
        })
        .collect()
}

/* ---------- Listing ---------- */

fn mtime_iso(path: &Path) -> Option<String> {
    let t = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(iso_secs::format(&chrono::DateTime::<chrono::Utc>::from(t)))
}

/// A plain file (not a link) inside the bot folder.
fn plain_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file())
}

/// An instruction file name: one component, `.md`, not hidden.
fn instruction_name_ok(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.contains(['/', '\\', '\0', ':'])
        && name.to_lowercase().ends_with(".md")
}

/// The memory files of a bot folder, relative (`SOUL.md`, `MEMORY.md`, `istruzioni/<name>.md`).
pub fn memory_files(dir: &Path) -> Vec<String> {
    let mut out = vec![];
    for f in [SOUL_FILE, MEMORY_FILE] {
        if plain_file(&dir.join(f)) {
            out.push(f.to_string());
        }
    }
    let mut extra: Vec<String> = std::fs::read_dir(dir.join(INSTRUCTIONS_DIR))
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.file_name().to_str().map(str::to_string))
                .filter(|n| {
                    instruction_name_ok(n) && plain_file(&dir.join(INSTRUCTIONS_DIR).join(n))
                })
                .collect()
        })
        .unwrap_or_default();
    extra.sort_by_key(|n| n.to_lowercase());
    out.extend(extra.into_iter().map(|n| format!("{INSTRUCTIONS_DIR}/{n}")));
    out
}

pub fn memory_title(file: &str) -> String {
    match file.strip_prefix(&format!("{INSTRUCTIONS_DIR}/")) {
        Some(n) => format!("Instructions · {}", n.trim_end_matches(".md")),
        None => file.to_string(),
    }
}

pub fn memory_ref(bot_id: &str, file: &str) -> String {
    format!("memory:{}:{file}", bot_id.to_uppercase())
}

fn session_label(s: SessionStatus) -> &'static str {
    s.label()
}

/// The read-only sources of a place.
pub fn sources(host: &dyn KnowledgeHost, place_id: &str) -> KnowledgeSources {
    let place = place_of(place_id);
    let memories = bots_in(host, &place)
        .into_iter()
        .map(|(dir, c)| BotMemories {
            items: memory_files(&dir)
                .into_iter()
                .map(|f| KnowledgeEntry {
                    item_ref: memory_ref(&c.id, &f),
                    kind: ItemKind::Memory,
                    title: memory_title(&f),
                    detail: c.name.clone(),
                    date: mtime_iso(&dir.join(&f)),
                })
                .collect(),
            bot_id: c.id.to_uppercase(),
            bot_name: c.name,
        })
        .collect();
    let mut history = vec![];
    if let Place::Project(pid) = &place {
        for c in host.chats(pid) {
            history.push((
                c.updated_at,
                KnowledgeEntry {
                    item_ref: format!("chat:{}", c.id.to_uppercase()),
                    kind: ItemKind::Chat,
                    title: c.title.clone(),
                    detail: if c.archived {
                        "Chat · archived"
                    } else {
                        "Chat"
                    }
                    .into(),
                    date: Some(iso_secs::format(&c.updated_at)),
                },
            ));
        }
        for v in host.sessions(pid) {
            let s = &v.session;
            history.push((
                s.created_at,
                KnowledgeEntry {
                    item_ref: format!("session:{}", s.id.to_uppercase()),
                    kind: ItemKind::Session,
                    title: s.title.clone(),
                    detail: format!("Session · {}", session_label(s.status)),
                    date: Some(iso_secs::format(&s.created_at)),
                },
            ));
        }
    }
    history.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.item_ref.cmp(&b.1.item_ref)));
    KnowledgeSources {
        place_id: match &place {
            Place::Project(p) => p.clone(),
            Place::Bot(b) => crate::bots::place_id(b),
        },
        memories,
        history: history.into_iter().map(|(_, e)| e).collect(),
    }
}

/* ---------- Reading one item ---------- */

fn out_of_scope() -> CortexError {
    CortexError::NotFound("This item is not part of this place’s knowledge.".into())
}

fn bad_ref() -> CortexError {
    CortexError::InvalidData("Invalid knowledge reference.".into())
}

/// At most [`MAX_TEXT`] bytes, cut on a character boundary.
fn capped(mut s: String) -> (String, bool) {
    if s.len() <= MAX_TEXT {
        return (s, false);
    }
    let mut at = MAX_TEXT;
    while !s.is_char_boundary(at) {
        at -= 1;
    }
    s.truncate(at);
    (s, true)
}

fn read_capped(path: &Path) -> CortexResult<(String, bool)> {
    if !plain_file(path) {
        return Err(out_of_scope());
    }
    let f = std::fs::File::open(path).map_err(|e| CortexError::io("memory file", &e))?;
    let mut bytes = vec![];
    f.take(MAX_TEXT as u64 + 4)
        .read_to_end(&mut bytes)
        .map_err(|e| CortexError::io("memory file", &e))?;
    Ok(capped(String::from_utf8_lossy(&bytes).into_owned()))
}

fn read_memory(
    host: &dyn KnowledgeHost,
    place: &Place,
    rest: &str,
    full: &str,
) -> CortexResult<KnowledgeDoc> {
    let (bot_id, file) = rest.split_once(':').ok_or_else(bad_ref)?;
    let allowed = file == SOUL_FILE
        || file == MEMORY_FILE
        || file
            .strip_prefix(&format!("{INSTRUCTIONS_DIR}/"))
            .is_some_and(instruction_name_ok);
    if !allowed {
        return Err(out_of_scope());
    }
    let (dir, bot) = bots_in(host, place)
        .into_iter()
        .find(|(_, c)| c.id.eq_ignore_ascii_case(bot_id))
        .ok_or_else(out_of_scope)?;
    let (text, truncated) = read_capped(&dir.join(file))?;
    Ok(KnowledgeDoc {
        item_ref: full.to_string(),
        kind: ItemKind::Memory,
        title: format!("{} · {}", memory_title(file), bot.name),
        text,
        read_only: true,
        truncated,
        link: Some(KnowledgeLink {
            kind: "bot".into(),
            id: bot.id.to_uppercase(),
        }),
    })
}

fn role_label(r: Role) -> &'static str {
    match r {
        Role::User => "You",
        Role::Assistant => "Claude",
        Role::System => "System",
        Role::Tool => "Tool",
    }
}

/// The chat as a transcript: user and assistant text; tools as one line (no payloads).
pub fn transcript(c: &Conversation) -> String {
    transcript_with(c, true)
}

/// T18c: the transcript the search index keeps: the same lines as [`transcript`] (so a line number
/// means the same in both), with the tool and system lines left blank: only user and assistant text.
pub fn transcript_text(c: &Conversation) -> String {
    transcript_with(c, false)
}

fn transcript_with(c: &Conversation, all: bool) -> String {
    let mut out = String::new();
    let mut push = |line: String, keep: bool| {
        if keep {
            out.push_str(&line);
        } else {
            out.push_str(&"\n".repeat(line.matches('\n').count()));
        }
    };
    for m in &c.messages {
        let when = iso_secs::format(&m.date);
        if let Some(t) = &m.tool {
            push(format!("*{} · {}*\n\n", t.name, t.summary.trim()), all);
            continue;
        }
        let text = m.text.trim();
        if text.is_empty() {
            continue;
        }
        match m.role {
            Role::System => push(format!("*{}: {text}*\n\n", role_label(m.role)), all),
            r => push(
                format!("**{}** · {when}\n\n{text}\n\n", role_label(r)),
                true,
            ),
        }
    }
    if out.is_empty() && all {
        out.push_str("*No messages yet.*\n");
    }
    out
}

fn read_chat(
    host: &dyn KnowledgeHost,
    place: &Place,
    id: &str,
    full: &str,
) -> CortexResult<KnowledgeDoc> {
    let Place::Project(pid) = place else {
        return Err(out_of_scope());
    };
    if !crate::chat::model::is_uuid(id) {
        return Err(bad_ref());
    }
    let c = host.chat(pid, id).map_err(|_| out_of_scope())?;
    if !c.project_id.eq_ignore_ascii_case(pid) {
        return Err(out_of_scope());
    }
    let (text, truncated) = capped(transcript(&c));
    Ok(KnowledgeDoc {
        item_ref: full.to_string(),
        kind: ItemKind::Chat,
        title: c.title.clone(),
        text,
        read_only: true,
        truncated,
        link: Some(KnowledgeLink {
            kind: "chat".into(),
            id: c.id.to_uppercase(),
        }),
    })
}

/// A Session as a summary: status, agent, branch, changes, prompts.
pub fn session_summary(v: &SessionView, diff: Option<&SessionDiff>) -> String {
    let s = &v.session;
    let mut out = format!("**Status:** {}\n\n", s.status.label());
    if let Some(a) = &s.agent {
        out.push_str(&format!("**Agent:** {}\n\n", a.provider_name));
    }
    out.push_str(&format!(
        "**Branch:** `{}` from `{}`\n\n**Created:** {}\n\n",
        s.branch,
        s.base_branch,
        iso_secs::format(&s.created_at)
    ));
    if let Some(d) = s.completed_at {
        out.push_str(&format!("**Completed:** {}\n\n", iso_secs::format(&d)));
    }
    if let Some(m) = &s.merge_commit {
        out.push_str(&format!("**Merge commit:** `{m}`\n\n"));
    }
    match (diff, &v.diff_text) {
        (Some(d), _) => {
            out.push_str(&format!("**Changes:** {}\n\n", d.text));
            for f in &d.files {
                let stat = match (f.added, f.removed) {
                    (Some(a), Some(r)) => format!("+{a} −{r}"),
                    _ => "binary".into(),
                };
                out.push_str(&format!("- `{}` {stat}\n", f.path));
            }
            if !d.files.is_empty() {
                out.push('\n');
            }
        }
        (None, Some(t)) => out.push_str(&format!("**Changes:** {t}\n\n")),
        (None, None) => {}
    }
    if let Some(a) = &s.agent {
        for (i, t) in a.turns.iter().enumerate() {
            let head = if i == 0 {
                "Prompt".to_string()
            } else {
                format!("Follow-up {i}")
            };
            out.push_str(&format!("## {head}\n\n{}\n\n", t.prompt.trim()));
        }
    }
    out
}

fn read_session(
    host: &dyn KnowledgeHost,
    place: &Place,
    id: &str,
    full: &str,
) -> CortexResult<KnowledgeDoc> {
    let Place::Project(pid) = place else {
        return Err(out_of_scope());
    };
    let v = host
        .sessions(pid)
        .into_iter()
        .find(|v| v.session.id.eq_ignore_ascii_case(id))
        .ok_or_else(out_of_scope)?;
    // Merged Sessions have no worktree; a missing one has nothing to read.
    let diff = (v.session.status != SessionStatus::Completed && !v.missing_worktree)
        .then(|| host.session_diff(&v.session.id))
        .flatten();
    let (text, truncated) = capped(session_summary(&v, diff.as_ref()));
    Ok(KnowledgeDoc {
        item_ref: full.to_string(),
        kind: ItemKind::Session,
        title: v.session.title.clone(),
        text,
        read_only: true,
        truncated,
        link: Some(KnowledgeLink {
            kind: "session".into(),
            id: v.session.id.to_uppercase(),
        }),
    })
}

/// One item of the place, read-only.
pub fn read(
    host: &dyn KnowledgeHost,
    place_id: &str,
    item_ref: &str,
) -> CortexResult<KnowledgeDoc> {
    if item_ref.len() > 1024 || item_ref.contains('\0') {
        return Err(bad_ref());
    }
    let place = place_of(place_id);
    let (kind, rest) = item_ref.split_once(':').ok_or_else(bad_ref)?;
    match kind {
        "memory" => read_memory(host, &place, rest, item_ref),
        "chat" => read_chat(host, &place, rest, item_ref),
        "session" => read_session(host, &place, rest, item_ref),
        _ => Err(bad_ref()),
    }
}

/* ---------- The app's host ---------- */

/// The real stores.
pub struct AppKnowledge {
    pub bots: std::sync::Arc<crate::bots::store::BotStore>,
    pub chats: std::sync::Arc<crate::chat::store::ChatStore>,
    pub sessions: std::sync::Arc<crate::sessions::store::SessionStore>,
}

impl KnowledgeHost for AppKnowledge {
    fn bots(&self) -> Vec<(PathBuf, BotConfig)> {
        self.bots
            .list()
            .into_iter()
            .map(|(slug, c)| (self.bots.root.join(slug), c))
            .collect()
    }
    fn chats(&self, project_id: &str) -> Vec<ChatSummary> {
        self.chats.list(project_id).chats
    }
    fn chat(&self, project_id: &str, chat_id: &str) -> CortexResult<Conversation> {
        self.chats.read_only(project_id, chat_id)
    }
    fn sessions(&self, project_id: &str) -> Vec<SessionView> {
        self.sessions.list(project_id)
    }
    fn session_diff(&self, session_id: &str) -> Option<SessionDiff> {
        self.sessions.diff(session_id).ok()
    }
}
