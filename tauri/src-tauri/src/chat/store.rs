//! Project chats in memory and their turns (port of `ConversationStore`/`ChatTranscript`).
//!
//! - The list reads only the index; the history is loaded when the chat opens or a turn needs it.
//! - Every change goes through `mutate`: it is applied in memory under a short mutex, then (outside the
//!   mutex) written. A chat's writes are ordered by version: an older copy never overwrites a newer
//!   one, even with several threads. No lock held during I/O.
//! - One turn per chat; different chats run in parallel, each with its process, its thread and its
//!   `Channel`. The turn's thread has **a single timer** (`recv_timeout`) re-armed at every line:
//!   the deferred save's due time (partial text at most every 2 s) and the inactivity timeout
//!   («stuck?», it kills nothing).
//! - The write lock is a guard owned by the turn's thread: it is released however the turn ends (end,
//!   Stop, crash, SIGKILL, panic).

use super::archive::{corrupt_warning, newer_warning, Archive, LoadFailure};
use super::attachments::{self, AttachOutcome, Attachment, Refused};
use super::full_mode;
use super::full_sandbox;
use super::model::*;
use super::permissions::{self, ChatPermissions, PermissionDefaults, Suggestion};
use super::runner::{self, ProcControl, RunMsg, Running};
use super::stream::{self, RunEnd, StreamEvent, StreamLine};
use super::summary;
use crate::attentions::{Attention, AttentionKind, AttentionSource, SourceType};
use crate::bots::model::Provider;
use crate::claude_session::{OwnerGuard, OwnerRegistry, SessionOwner};
use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use crate::hub::Hub;
use crate::lock::{self, EditLock, LockGuard, LockOwner};
use crate::running::{RunningItem, RunningKind, Starter, Workdir};
use crate::sessions;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/* ---------- Configurazione ed eventi ---------- */

#[derive(Debug, Clone)]
pub struct ChatConfig {
    /// `None` = `CORTEX_CLAUDE_BIN`, then `claude` in the login shell PATH.
    pub claude_bin: Option<PathBuf>,
    /// Extra variables for the process (the tests pass `FAKE_CLAUDE_*` here).
    pub env: Vec<(String, String)>,
    pub inactivity: Duration,
    pub kill_timeout: Duration,
    pub save_interval: Duration,
    /// After the process exits, how long to still wait for the pipe to close (grandchildren).
    pub drain: Duration,
    pub model: Option<String>,
}

impl Default for ChatConfig {
    fn default() -> Self {
        ChatConfig {
            claude_bin: None,
            env: vec![],
            inactivity: Duration::from_secs(120),
            kill_timeout: Duration::from_millis(1_500),
            save_interval: Duration::from_secs(2),
            drain: Duration::from_millis(400),
            model: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TurnStatus {
    Complete,
    Stopped,
    Failed,
    Interrupted,
}

/// A turn's events on the `Channel`, in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ChatEvent {
    TurnStarted {
        turn_id: String,
        chat_id: String,
        read_only_because_locked: bool,
        lock_owner: Option<LockOwner>,
        user_message_id: Option<String>,
    },
    /// `replace`: the complete block replaces the text received (or arrives without deltas).
    TextDelta {
        message_id: String,
        text: String,
        replace: bool,
    },
    ToolStarted {
        message_id: String,
        tool: Tool,
    },
    ToolFinished {
        message_id: String,
        tool: Tool,
        status: MessageStatus,
    },
    PermissionDenied {
        message_id: String,
        notice: PermissionNotice,
    },
    Stalled {
        seconds: u64,
    },
    Failed {
        message_id: String,
        failure: Failure,
    },
    Finished {
        status: TurnStatus,
    },
}

pub type EventSink = Arc<dyn Fn(ChatEvent) + Send + Sync>;

/* ---------- T5: turns prepared from outside (bot chats) ---------- */

/// What the planner needs to prepare a bot chat's turn.
#[derive(Debug, Clone)]
pub struct TurnPlanRequest {
    pub chat_id: String,
    /// The chat's entity (for bots: the bot's id).
    pub owner_id: String,
    pub message: String,
    pub session_id: String,
    pub resume: bool,
    pub directory: String,
    /// T23b: the chat's mode (a Cortex turn creates a note directly only from an Edit chat).
    pub mode: ChatMode,
    /// T23b: the chat is a bot's.
    pub bot_chat: bool,
    /// T32a: an area chat's attachments folders (absolute, resolved), for an agent other than Claude
    /// Code to reach them (Qwen Code: `--include-directories`). Empty everywhere else.
    pub attach_dirs: Vec<String>,
}

/// T23b: a turn answered by Cortex instead of the chat's agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CortexKind {
    /// `@cortex` in an area or bot chat: a new Claude session each time; the chat agent's session,
    /// folder and diagnostics are never touched.
    OneShot,
    /// The Cortex chat: one continuing conversation (its session resumes).
    Continuing,
}

/// Resources kept alive for the whole turn (released with `Drop`).
pub type PlanGuard = Box<dyn std::any::Any + Send>;

/// T34 (H2): an area chat's Full turn: its `--settings` file and the guard of Cortex's own files.
/// At the end of the turn the file is removed and whatever the turn changed in Cortex's files is
/// put back and named in one Attention.
struct AreaFullGuard {
    owned: Option<crate::owned::Guard>,
    settings: PathBuf,
    hub: Option<Arc<Hub>>,
    project_id: String,
    chat_id: String,
    title: String,
}

impl Drop for AreaFullGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.settings);
        let restored = self.owned.take().map(|g| g.finish()).unwrap_or_default();
        if let (false, Some(hub)) = (restored.is_empty(), &self.hub) {
            hub.attentions.raise(
                Attention::new(
                    AttentionKind::Info,
                    AttentionSource::new(SourceType::Chat, &format!("{}:owned", self.chat_id)),
                    &format!("A Full turn changed Cortex's own files (“{}”)", self.title),
                    &crate::owned::report(&restored),
                )
                .project(&self.project_id),
            );
        }
    }
}

/// The prepared turn: arguments, extra variables, executable (if different) and the guard.
pub struct TurnPlan {
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub guard: PlanGuard,
    /// T18b: the turn's granted MCP servers (for the call log).
    pub mcp_targets: Vec<crate::mcp_registry::scope::McpTarget>,
    /// T22a: the engine's output parser (`None`: Claude's stream-json).
    pub parser: Option<crate::bots::engine::BoxedParser>,
    /// T31b: a bot chat's watchdog (`None`: off, and every other planner).
    pub watchdog: Option<crate::bots::watchdog::ChatWatchdog>,
}

/// T22a: a bot chat's executable when its platform is not Claude Code (`None`: Claude, resolved as
/// before; `Some(Err(message))`: not found).
pub type BinResolver = Arc<dyn Fn(&str) -> Option<Result<PathBuf, String>> + Send + Sync>;

/// T22f: whether a bot's chat turns can read files (`Read`): only Claude Code bots.
pub type FileReader = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// `Err(problems)`: the turn does not start and the chat says so.
pub type TurnPlanner = Arc<dyn Fn(&TurnPlanRequest) -> Result<TurnPlan, Vec<String>> + Send + Sync>;
pub type ChangeSink = Arc<dyn Fn(&str) + Send + Sync>;
/// T33b: may the bot `bot id` hold a chat in Full (`Some(area)`: an area chat; `None`: its own
/// chat)? `Err`: the reason, in words. Without it no bot-set Full holds.
pub type BotFullCheck = Arc<dyn Fn(&str, Option<&str>) -> Result<(), String> + Send + Sync>;

/// T33b: what a bot's request for Full did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BotFullOutcome {
    /// The chat went Full (`from`: its mode before), with its line.
    Set { from: ChatMode },
    /// It was already Full: nothing changed.
    Already,
    /// The area's main folder has no Full confirmation from the user: the chat keeps its mode and
    /// shows one line; the text is the reason for the bot.
    NeedsConfirmation(String),
}

/// T18b: the MCP tool calls of a chat turn, for the call log (`owner_id`: the area, or the bot of a
/// bot chat).
#[derive(Debug, Clone)]
pub struct McpTurnCalls {
    pub bot_mode: bool,
    pub owner_id: String,
    pub chat_id: String,
    pub targets: Vec<crate::mcp_registry::scope::McpTarget>,
    pub calls: Vec<crate::mcp_registry::log::SeenCall>,
}

pub type McpCallSink = Arc<dyn Fn(McpTurnCalls) + Send + Sync>;

/// A command's project: id and folder (read from `projects.json`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRef {
    pub id: String,
    pub root_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatIndex {
    pub chats: Vec<ChatSummary>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CreateChatOpts {
    #[serde(default)]
    pub mode: Option<ChatMode>,
    #[serde(default)]
    pub workspace: Option<ChatWorkspace>,
    /// T18d: `ask` creates a Knowledge › Ask chat (read-only, main folder, no extra permissions).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<ChatKind>,
    /// T31c: the chat's agent (`claude`, `codex`, `qwen`, `grok`); absent = Claude Code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

/// What a denial box allows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PermissionGrant {
    Rule { rule: String },
    ProjectServers,
    EditMode,
}

/// The two fixed grant labels are stored in `PermissionNotice.added` (chat files shared with Swift):
/// they stay Italian on disk and are rendered in English by `grant_display` and in the UI.
pub const GRANT_PROJECT_SERVERS: &str = "Server MCP del progetto";
pub const GRANT_EDIT_MODE: &str = "Modifica";

/// English rendering of a stored grant label (rules are shown as they are).
pub fn grant_display(item: &str) -> &str {
    match item {
        GRANT_PROJECT_SERVERS => "Area MCP servers",
        GRANT_EDIT_MODE => "Edit",
        other => other,
    }
}

impl PermissionGrant {
    pub fn label(&self) -> String {
        match self {
            PermissionGrant::Rule { rule } => rule.clone(),
            PermissionGrant::ProjectServers => GRANT_PROJECT_SERVERS.into(),
            PermissionGrant::EditMode => GRANT_EDIT_MODE.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GrantScope {
    Chat,
    Project,
}

/// A denial is covered by what a box has already added.
pub fn is_granted(d: &ChatPermissionDenial, added: &[String]) -> bool {
    added.iter().any(|item| {
        if item == GRANT_PROJECT_SERVERS {
            return d.kind == DenialKind::Unavailable && d.tool_name.starts_with("mcp__");
        }
        if item == GRANT_EDIT_MODE {
            return d.is_file_edit();
        }
        if permissions::is_bash(item) {
            return d.tool_name == "Bash" && permissions::bash_rule_covers(item, &d.detail);
        }
        if permissions::is_mcp(item) {
            return permissions::mcp_rule_covers(item, &d.tool_name);
        }
        false
    })
}

/* ---------- Trascrizione (puro) ---------- */

fn tool_index(id: &str, messages: &[Message]) -> Option<usize> {
    messages
        .iter()
        .rposition(|m| m.tool.as_ref().is_some_and(|t| t.id == id))
}

fn complete_streaming_text(messages: &mut [Message]) {
    if let Some(last) = messages.last_mut() {
        if last.role == Role::Assistant && last.status == MessageStatus::Streaming {
            last.status = MessageStatus::Complete;
        }
    }
}

fn mark_denied(id: &str, kind: DenialKind, messages: &mut [Message]) -> Option<usize> {
    let i = tool_index(id, messages)?;
    let tool = messages[i].tool.as_mut()?;
    if tool.denial == Some(DenialKind::Unavailable) && kind == DenialKind::Denied {
        return None;
    }
    tool.denial = Some(kind);
    tool.is_error = Some(true);
    messages[i].status = MessageStatus::Error;
    Some(i)
}

fn tool_finished(m: &Message) -> Option<ChatEvent> {
    Some(ChatEvent::ToolFinished {
        message_id: m.id.clone(),
        tool: m.tool.clone()?,
        status: m.status,
    })
}

/// T23b: the messages a one-shot Cortex turn added (those not in `before`) are Cortex's.
pub fn mark_cortex(messages: &mut [Message], before: &HashSet<String>) {
    for m in messages.iter_mut().rev() {
        if before.contains(&m.id) {
            break;
        }
        if m.via.is_none() {
            m.via = Some(crate::cortex_agent::VIA.into());
        }
    }
}

/// Applies an event at the end of the history; returns the events to send to the UI.
pub fn apply_event(e: &StreamEvent, messages: &mut Vec<Message>) -> Vec<ChatEvent> {
    let streaming_assistant = |ms: &Vec<Message>| {
        ms.last()
            .is_some_and(|m| m.role == Role::Assistant && m.status == MessageStatus::Streaming)
    };
    match e {
        StreamEvent::TextDelta(t) => {
            if streaming_assistant(messages) {
                let last = messages.last_mut().expect("ultimo messaggio");
                last.text.push_str(t);
            } else {
                messages.push(Message::new(
                    Role::Assistant,
                    t.clone(),
                    MessageStatus::Streaming,
                ));
            }
            let last = messages.last().expect("ultimo messaggio");
            vec![ChatEvent::TextDelta {
                message_id: last.id.clone(),
                text: t.clone(),
                replace: false,
            }]
        }
        StreamEvent::AssistantText(t) => {
            if streaming_assistant(messages) {
                let last = messages.last_mut().expect("ultimo messaggio");
                let differs = last.text != *t;
                last.text = t.clone();
                last.status = MessageStatus::Complete;
                if differs {
                    return vec![ChatEvent::TextDelta {
                        message_id: last.id.clone(),
                        text: t.clone(),
                        replace: true,
                    }];
                }
                vec![]
            } else if !t.is_empty() {
                let m = Message::new(Role::Assistant, t.clone(), MessageStatus::Complete);
                let id = m.id.clone();
                messages.push(m);
                vec![ChatEvent::TextDelta {
                    message_id: id,
                    text: t.clone(),
                    replace: true,
                }]
            } else {
                vec![]
            }
        }
        StreamEvent::ToolStarted { id, name } => {
            complete_streaming_text(messages);
            if tool_index(id, messages).is_some() {
                return vec![];
            }
            let mut m = Message::new(Role::Tool, "", MessageStatus::Streaming);
            m.tool = Some(Tool {
                id: id.clone(),
                name: name.clone(),
                summary: String::new(),
                is_error: None,
                result_preview: None,
                denial: None,
            });
            let ev = ChatEvent::ToolStarted {
                message_id: m.id.clone(),
                tool: m.tool.clone().expect("strumento"),
            };
            messages.push(m);
            vec![ev]
        }
        StreamEvent::ToolInput { id, name, summary } => {
            complete_streaming_text(messages);
            let i = match tool_index(id, messages) {
                Some(i) => {
                    if let Some(t) = messages[i].tool.as_mut() {
                        t.name = name.clone();
                        t.summary = summary.clone();
                    }
                    i
                }
                None => {
                    let mut m = Message::new(Role::Tool, "", MessageStatus::Streaming);
                    m.tool = Some(Tool {
                        id: id.clone(),
                        name: name.clone(),
                        summary: summary.clone(),
                        is_error: None,
                        result_preview: None,
                        denial: None,
                    });
                    messages.push(m);
                    messages.len() - 1
                }
            };
            let m = &messages[i];
            vec![ChatEvent::ToolStarted {
                message_id: m.id.clone(),
                tool: m.tool.clone().expect("strumento"),
            }]
        }
        StreamEvent::ToolResult {
            id,
            is_error,
            preview,
        } => {
            let Some(i) = tool_index(id, messages) else {
                return vec![];
            };
            if let Some(t) = messages[i].tool.as_mut() {
                t.is_error = Some(*is_error);
                t.result_preview = Some(preview.clone());
            }
            messages[i].status = if *is_error {
                MessageStatus::Error
            } else {
                MessageStatus::Complete
            };
            tool_finished(&messages[i]).into_iter().collect()
        }
        StreamEvent::ToolDenied { id } => mark_denied(id, DenialKind::Denied, messages)
            .and_then(|i| tool_finished(&messages[i]))
            .into_iter()
            .collect(),
        StreamEvent::ToolUnavailable { id, .. } => {
            mark_denied(id, DenialKind::Unavailable, messages)
                .and_then(|i| tool_finished(&messages[i]))
                .into_iter()
                .collect()
        }
        StreamEvent::PermissionDenials(ds) => {
            let marked: Vec<usize> = ds
                .iter()
                .filter(|d| !d.tool_use_id.is_empty())
                .filter_map(|d| mark_denied(&d.tool_use_id, d.kind, messages))
                .collect();
            marked
                .into_iter()
                .filter_map(|i| tool_finished(&messages[i]))
                .collect()
        }
        _ => vec![],
    }
}

/// At the end of the turn: what was in progress becomes complete (or interrupted; a tool without a
/// result is never «complete»).
pub fn finish_turn(messages: &mut [Message], interrupted: bool) {
    for m in messages.iter_mut() {
        if m.status == MessageStatus::Streaming {
            m.status = if interrupted || m.role == Role::Tool {
                MessageStatus::Interrupted
            } else {
                MessageStatus::Complete
            };
        }
    }
}

/// The turn's denials: those of the `result` plus the new nonexistent tools, once each.
pub fn turn_denials(
    result: &[ChatPermissionDenial],
    new_messages: &[&Message],
) -> Vec<ChatPermissionDenial> {
    let mut out = vec![];
    let mut seen = HashSet::new();
    for d in result {
        if seen.insert(d.id()) {
            out.push(d.clone());
        }
    }
    for m in new_messages {
        if let Some(t) = &m.tool {
            if t.denial == Some(DenialKind::Unavailable) && seen.insert(t.id.clone()) {
                out.push(ChatPermissionDenial {
                    tool_name: t.name.clone(),
                    tool_use_id: t.id.clone(),
                    detail: t.name.clone(),
                    kind: DenialKind::Unavailable,
                });
            }
        }
    }
    out
}

pub fn copy_title(title: &str) -> String {
    // `(copia)`: copies made before T13a.
    if title.ends_with("(copy)") || title.ends_with("(copia)") {
        title.into()
    } else {
        format!("{title} (copy)")
    }
}

pub fn workspace_description(ws: &ChatWorkspace) -> String {
    if ws.is_main() {
        return "the main area folder".into();
    }
    let path = ws
        .path
        .as_deref()
        .map(stream::abbreviated)
        .unwrap_or_default();
    format!(
        "worktree “{}” ({path})",
        ws.title.as_deref().unwrap_or("session")
    )
}

/* ---------- Store ---------- */

struct TurnShared {
    turn_id: String,
    control: Mutex<Option<Arc<ProcControl>>>,
    tx: Mutex<Option<Sender<RunMsg>>>,
    stop_requested: AtomicBool,
    interruption: Mutex<Option<String>>,
}

#[derive(Default)]
struct Inner {
    summaries: HashMap<String, Vec<ChatSummary>>,
    written_index: HashMap<String, Vec<ChatSummary>>,
    loaded: HashMap<String, Conversation>,
    versions: HashMap<String, u64>,
    turns: HashMap<String, Arc<TurnShared>>,
    warnings: HashMap<String, Vec<String>>,
    defaults: Option<PermissionDefaults>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Save {
    Now,
    None,
}

pub struct ChatStore {
    archive: Archive,
    data_dir: PathBuf,
    gate: Arc<WriteGate>,
    pub lock: Arc<EditLock>,
    cfg: ChatConfig,
    inner: Mutex<Inner>,
    on_chats_changed: Mutex<Option<ChangeSink>>,
    chat_writers: Mutex<HashMap<String, Arc<Mutex<u64>>>>,
    index_writers: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    /// T21d: the shown title of older Ask chats still titled `DEFAULT_TITLE` (by chat id, with
    /// the `updatedAt` it was read at), so their files are read once, never rewritten.
    ask_titles: Mutex<HashMap<String, (Date, String)>>,
    /// Attention and «Running» (T3); without them, the chat works anyway.
    hub: Mutex<Option<Arc<Hub>>>,
    /// Settings › Chat (T3): mode of new chats and inactivity warning.
    prefs: Mutex<ChatPrefs>,
    /// T5: bot chats. The planner prepares the turn (SOUL, MEMORY, `cortex_*` server) and «Running»
    /// and Attention talk about the bot, not a project.
    planner: Mutex<Option<TurnPlanner>>,
    bot_mode: bool,
    /// T33b: whether a bot may hold Full (its permission mode, its areas), checked before each turn.
    bot_full: Mutex<Option<BotFullCheck>>,
    /// T10a: the owners of Claude sessions (shared with the terminals).
    owners: Mutex<Option<Arc<OwnerRegistry>>>,
    /// T10a: chat (upper-case id) → live terminal holding it. In memory only.
    live_terminals: Mutex<HashMap<String, String>>,
    /// T18b: where the turns' MCP calls go (the call log).
    mcp_sink: Mutex<Option<McpCallSink>>,
    /// T22a: the executable of bot chats on another platform.
    bin_resolver: Mutex<Option<BinResolver>>,
    /// T31c: area chats on another agent than Claude Code (without it they cannot be created).
    area_agents: Mutex<Option<Arc<dyn super::area_agents::AreaAgents>>>,
    /// T22f: which bots' chats take attachments (without it: the bots resolved as Claude Code).
    file_reader: Mutex<Option<FileReader>>,
    /// T18d: prepares the turns of Ask chats (only `cortex_search` / `cortex_read`). Without it an
    /// Ask chat does not start.
    ask_planner: Mutex<Option<TurnPlanner>>,
    /// T23b: prepares Cortex's turns (`@cortex` and the Cortex chat). Without it `@cortex` is plain
    /// text for the chat's agent.
    cortex_planner: Mutex<Option<TurnPlanner>>,
    /// T23b: this store holds the Cortex chat: every message goes to Cortex.
    cortex_home: bool,
}

/// The chat settings that change it live (Swift's, in `agents.json`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChatPrefs {
    /// `None` = Read-only.
    pub default_mode: Option<ChatMode>,
    /// `None` = the one in `ChatConfig` (120 s).
    pub inactivity: Option<Duration>,
}

/// T18d: an Ask chat's tools and folder are fixed.
fn ask_fixed() -> CortexError {
    CortexError::Conflict(
        "An Ask chat only searches and reads the area's knowledge: its mode, folder and permissions do not change.".into(),
    )
}

/// T33: the one line a chat shows when Cortex lowers its mode (never silently).
pub fn downgrade_line(from: ChatMode, to: ChatMode, reason: &str) -> String {
    format!(
        "Mode {} → {}: {reason}.",
        from.short_label(),
        to.short_label()
    )
}

/// T33: the reasons of [`downgrade_line`].
pub const DOWNGRADE_MAIN_FOLDER: &str =
    "writing in the main area folder needs a confirmation (the mode menu below asks for it)";
pub const DOWNGRADE_FULL_AREA: &str =
    "Full in the main area folder needs the area's confirmation, which is missing or was revoked";
pub const DOWNGRADE_FOLDER_CHANGE: &str = "writing does not carry over to another folder";
pub const DOWNGRADE_NOT_HERE: &str = "only an area chat can be Full, and only by the user's choice";
/// T33: `set_mode(Full)` on the main folder without the area's confirmation (the UI asks on it).
pub const FULL_MAIN_FOLDER_CONFIRM: &str =
    "Full in the main area folder needs a confirmation, once for this area.";

fn not_found(what: &str) -> CortexError {
    CortexError::NotFound(format!("{what} not found."))
}

/// An entity's key (upper-case UUID).
fn up(s: &str) -> String {
    s.to_uppercase()
}

impl ChatStore {
    pub fn new(gate: Arc<WriteGate>, lock: Arc<EditLock>, cfg: ChatConfig) -> Arc<Self> {
        let archive = Archive::new(&gate.path());
        Self::build(gate, lock, cfg, archive, false, false)
    }

    /// T23b: the Cortex chat (`<data>/cortex/chats/`, decided by the archive): every turn is Cortex's.
    pub fn new_for_cortex(
        gate: Arc<WriteGate>,
        lock: Arc<EditLock>,
        cfg: ChatConfig,
        archive: Archive,
    ) -> Arc<Self> {
        Self::build(gate, lock, cfg, archive, false, true)
    }

    /// Bot chats (T5): same format, `bots/<slug>/chats` folders decided by the archive.
    pub fn new_for_bots(
        gate: Arc<WriteGate>,
        lock: Arc<EditLock>,
        cfg: ChatConfig,
        archive: Archive,
    ) -> Arc<Self> {
        Self::build(gate, lock, cfg, archive, true, false)
    }

    /// T18b: the MCP calls of every finished turn go to `sink`.
    pub fn set_mcp_sink(&self, sink: McpCallSink) {
        *self.mcp_sink.lock().unwrap_or_else(|e| e.into_inner()) = Some(sink);
    }

    /// T22a: the executable of a bot chat's turn on a platform other than Claude Code.
    /// T31c: the engines of area chats on another agent.
    pub fn set_area_agents(&self, a: Arc<dyn super::area_agents::AreaAgents>) {
        *self.area_agents.lock().unwrap_or_else(|e| e.into_inner()) = Some(a);
    }

    fn area_agents(&self) -> Option<Arc<dyn super::area_agents::AreaAgents>> {
        self.area_agents.lock().ok().and_then(|g| g.clone())
    }

    /// T31c: the agent a new chat asks for: `None` = Claude Code; `Err` = it cannot be created.
    fn agent_for_new(&self, wanted: Option<&str>, ask: bool) -> CortexResult<Option<Provider>> {
        let Some(id) = wanted else {
            return Ok(None);
        };
        let p = super::area_agents::parse_agent(id).ok_or_else(|| {
            CortexError::InvalidData(format!("“{id}” is not an agent Cortex knows."))
        })?;
        if p == Provider::Claude {
            return Ok(None);
        }
        if self.bot_mode || self.cortex_home || ask {
            return Err(CortexError::InvalidData(
                "Only an area chat can have another agent.".into(),
            ));
        }
        let agents = self.area_agents().ok_or_else(|| {
            CortexError::NotAvailable(format!("{}: not available in this window.", p.label()))
        })?;
        agents.usable(p).map_err(CortexError::NotAvailable)?;
        Ok(Some(p))
    }

    pub fn set_bin_resolver(&self, r: BinResolver) {
        *self.bin_resolver.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
    }

    /// T22f: which bots' chats take attachments.
    pub fn set_file_reader(&self, r: FileReader) {
        *self.file_reader.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
    }

    /// T33b: the check of a bot-set Full.
    pub fn set_bot_full_check(&self, check: BotFullCheck) {
        *self.bot_full.lock().unwrap_or_else(|e| e.into_inner()) = Some(check);
    }

    /// T33b: may this bot hold Full here? No check installed: no.
    fn bot_full_ok(&self, bot_id: &str, area: Option<&str>) -> Result<(), String> {
        match self.bot_full.lock().ok().and_then(|g| g.clone()) {
            Some(check) => check(bot_id, area),
            None => Err("bots cannot use Full in this window".into()),
        }
    }

    pub fn set_planner(&self, planner: TurnPlanner) {
        *self.planner.lock().unwrap_or_else(|e| e.into_inner()) = Some(planner);
    }

    /// T18d: the planner of Ask chats.
    pub fn set_ask_planner(&self, planner: TurnPlanner) {
        *self.ask_planner.lock().unwrap_or_else(|e| e.into_inner()) = Some(planner);
    }

    /// T23b: the planner of Cortex's turns.
    pub fn set_cortex_planner(&self, planner: TurnPlanner) {
        *self
            .cortex_planner
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(planner);
    }

    /// T23b: who answers `text` in chat `c`: Cortex (and how), or the chat's agent (`None`). Ask
    /// chats never route.
    fn cortex_kind(&self, c: &Conversation, text: &str) -> Option<CortexKind> {
        if self.cortex_home {
            return Some(CortexKind::Continuing);
        }
        let planned = self
            .cortex_planner
            .lock()
            .map(|g| g.is_some())
            .unwrap_or(false);
        (planned && !c.is_ask() && crate::cortex_agent::is_cortex_message(text))
            .then_some(CortexKind::OneShot)
    }

    fn build(
        gate: Arc<WriteGate>,
        lock: Arc<EditLock>,
        cfg: ChatConfig,
        archive: Archive,
        bot_mode: bool,
        cortex_home: bool,
    ) -> Arc<Self> {
        let data_dir = gate.path();
        Arc::new(ChatStore {
            archive,
            data_dir,
            gate,
            lock,
            cfg,
            inner: Mutex::new(Inner::default()),
            on_chats_changed: Mutex::new(None),
            chat_writers: Mutex::new(HashMap::new()),
            index_writers: Mutex::new(HashMap::new()),
            ask_titles: Mutex::new(HashMap::new()),
            hub: Mutex::new(None),
            prefs: Mutex::new(ChatPrefs::default()),
            planner: Mutex::new(None),
            bot_full: Mutex::new(None),
            mcp_sink: Mutex::new(None),
            bin_resolver: Mutex::new(None),
            area_agents: Mutex::new(None),
            file_reader: Mutex::new(None),
            ask_planner: Mutex::new(None),
            cortex_planner: Mutex::new(None),
            cortex_home,
            bot_mode,
            owners: Mutex::new(None),
            live_terminals: Mutex::new(HashMap::new()),
        })
    }

    pub fn set_owners(&self, owners: Arc<OwnerRegistry>) {
        *self.owners.lock().unwrap_or_else(|e| e.into_inner()) = Some(owners);
    }

    fn owners(&self) -> Option<Arc<OwnerRegistry>> {
        self.owners.lock().ok().and_then(|g| g.clone())
    }

    /// T10a: the live terminal holding the chat, if any.
    pub fn live_terminal(&self, chat_id: &str) -> Option<String> {
        self.live_terminals
            .lock()
            .ok()
            .and_then(|m| m.get(&up(chat_id)).cloned())
    }

    /// T10a: the chat is (or no longer is) open in a terminal.
    pub fn set_live_terminal(&self, chat_id: &str, terminal_id: Option<&str>) {
        let cid = up(chat_id);
        {
            let mut m = self
                .live_terminals
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            match terminal_id {
                Some(t) => {
                    m.insert(cid.clone(), t.to_string());
                }
                None => {
                    m.remove(&cid);
                }
            }
        }
        let pid = self.inner().loaded.get(&cid).map(|c| c.project_id.clone());
        if let Some(p) = pid {
            self.notify_chats(&p);
        }
    }

    fn decorate(&self, pid: &str, mut s: ChatSummary) -> ChatSummary {
        s.live_terminal_id = self.live_terminal(&s.id);
        if s.kind == Some(ChatKind::Ask) && s.title == DEFAULT_TITLE {
            if let Some(t) = self.ask_title(pid, &s) {
                s.title = t;
            }
        }
        s
    }

    /// T21d (I15 B4): an Ask chat made before its title came from the question (still the
    /// default title on disk) is shown with the title of its first question, as chats are titled.
    /// Only the copy that leaves Rust changes: the files are never rewritten.
    fn ask_title(&self, pid: &str, s: &ChatSummary) -> Option<String> {
        if let Some((at, t)) = self.ask_titles.lock().ok()?.get(&s.id) {
            if *at == s.updated_at {
                return Some(t.clone());
            }
        }
        let first = |c: &Conversation| {
            c.messages
                .iter()
                .find(|m| m.role == Role::User && !m.text.trim().is_empty())
                .map(|m| Conversation::title_from(&m.text))
        };
        let loaded = self.inner().loaded.get(&s.id).map(first);
        let title = match loaded {
            Some(t) => t?,
            None => first(&self.archive.load_chat(pid, &s.id, false).ok()?)?,
        };
        if let Ok(mut m) = self.ask_titles.lock() {
            m.insert(s.id.clone(), (s.updated_at, title.clone()));
        }
        Some(title)
    }

    /// T10a: refuses if the chat's session is held by a live terminal (`sessionBusy`).
    pub fn check_session_free(&self, chat_id: &str) -> CortexResult<()> {
        let cid = up(chat_id);
        let sid = self
            .inner()
            .loaded
            .get(&cid)
            .and_then(|c| c.claude_session_id.clone());
        let owner = sid
            .and_then(|s| self.owners().and_then(|r| r.owner(&s)))
            .filter(|o| o.kind == "terminal");
        if let Some(o) = owner {
            return Err(CortexError::SessionBusy(format!(
                "This chat is open in {}: go back to the chat to write here.",
                o.description()
            )));
        }
        if self.live_terminal(&cid).is_some() {
            return Err(CortexError::SessionBusy(
                "This chat is open in the terminal: go back to the chat to write here.".into(),
            ));
        }
        Ok(())
    }

    /// T10a: the id of the chat's Claude session, assigned now (under the lock) if missing, and whether
    /// the session has already started. Chat and terminal thus use the same id.
    pub fn ensure_session_id(&self, chat_id: &str) -> CortexResult<(String, bool)> {
        let cid = up(chat_id);
        let (sid, started, assigned) = {
            let mut inner = self.inner();
            let c = inner
                .loaded
                .get_mut(&cid)
                .ok_or_else(|| not_found("Chat"))?;
            match c.claude_session_id.clone() {
                Some(s) => (s, c.session_started, false),
                None => {
                    let s = uuid::Uuid::new_v4().to_string().to_lowercase();
                    c.claude_session_id = Some(s.clone());
                    (s, c.session_started, true)
                }
            }
        };
        if assigned {
            self.mutate(&cid, Save::Now, |_| {})?;
        }
        Ok((sid, started))
    }

    /// T10a: opens a stretch in the terminal (closes those left open).
    pub fn open_span(&self, chat_id: &str, terminal_id: &str) -> CortexResult<()> {
        let cid = up(chat_id);
        let tid = terminal_id.to_uppercase();
        self.mutate(&cid, Save::Now, |c| {
            let at = now();
            for s in c.terminal_spans.iter_mut() {
                if s.ended_at.is_none() {
                    s.ended_at = Some(at);
                }
            }
            c.terminal_spans.push(TerminalSpan {
                terminal_id: tid,
                started_at: at,
                ended_at: None,
            });
            c.touch();
        })?;
        let pid = self.inner().loaded.get(&cid).map(|c| c.project_id.clone());
        if let Some(p) = pid {
            self.notify_chats(&p);
        }
        Ok(())
    }

    /// T10a: closes the terminal stretch and adds the turns captured by the hooks (`via: "terminal"`).
    /// `used` = at least one line was sent in the terminal.
    pub fn close_span(
        &self,
        project_id: &str,
        chat_id: &str,
        terminal_id: &str,
        turns: Vec<Message>,
        used: bool,
    ) -> CortexResult<()> {
        let cid = up(chat_id);
        self.open_loaded(project_id, &cid)?;
        let tid = terminal_id.to_uppercase();
        self.mutate(&cid, Save::Now, |c| {
            let at = now();
            for s in c.terminal_spans.iter_mut() {
                if s.ended_at.is_none() && s.terminal_id.eq_ignore_ascii_case(&tid) {
                    s.ended_at = Some(at);
                }
            }
            let any = !turns.is_empty();
            c.messages.extend(turns);
            if used || any {
                c.session_started = true;
                c.resume_summary_pending = false;
            }
            c.touch();
        })?;
        self.notify_chats(&up(project_id));
        Ok(())
    }

    /// T29a: the chat's terminal moved to another Claude conversation (`/clear`, `/resume`, the resume
    /// fallback): the chat takes its id, already started, so the next turn and the next «Continue in
    /// terminal» resume the latest conversation.
    pub fn follow_session(
        &self,
        project_id: &str,
        chat_id: &str,
        session_id: &str,
    ) -> CortexResult<()> {
        let cid = up(chat_id);
        self.open_loaded(project_id, &cid)?;
        let sid = session_id.trim().to_lowercase();
        let same = self.inner().loaded.get(&cid).is_some_and(|c| {
            c.session_started
                && c.claude_session_id
                    .as_deref()
                    .is_some_and(|s| s.eq_ignore_ascii_case(&sid))
        });
        if same {
            return Ok(());
        }
        // T29b (M4): never onto a conversation another chat owns (a running turn, a terminal of
        // another chat) or holds (its own id): two chats would share one transcript.
        let owner = self.owners().and_then(|r| r.owner(&sid)).filter(|o| {
            !o.chat_id
                .as_deref()
                .is_some_and(|c| c.eq_ignore_ascii_case(&cid))
        });
        if let Some(o) = owner {
            return Err(CortexError::SessionBusy(format!(
                "The Claude session {sid} is already open in {}: the chat keeps its own.",
                o.description()
            )));
        }
        if let Some(other) = self.chat_holding(project_id, &sid, &cid) {
            return Err(CortexError::SessionBusy(format!(
                "The Claude session {sid} belongs to the chat {other}: the chat keeps its own."
            )));
        }
        self.mutate(&cid, Save::Now, |c| {
            c.claude_session_id = Some(sid);
            c.session_started = true;
        })?;
        self.notify_chats(&up(project_id));
        Ok(())
    }

    /// T29b (M4): another chat of the project whose Claude session is this one (its id). Chats in
    /// memory first, then the others read from disk (read-only, not kept).
    fn chat_holding(&self, project_id: &str, session_id: &str, except: &str) -> Option<String> {
        let pid = up(project_id);
        self.ensure_loaded(&pid);
        let (ids, loaded): (Vec<String>, Option<String>) = {
            let inner = self.inner();
            let loaded = inner
                .loaded
                .values()
                .find(|c| {
                    c.project_id == pid
                        && !c.id.eq_ignore_ascii_case(except)
                        && c.claude_session_id
                            .as_deref()
                            .is_some_and(|s| s.eq_ignore_ascii_case(session_id))
                })
                .map(|c| c.id.clone());
            let ids = inner
                .summaries
                .get(&pid)
                .map(|l| {
                    l.iter()
                        .filter(|s| {
                            !s.id.eq_ignore_ascii_case(except) && !inner.loaded.contains_key(&s.id)
                        })
                        .map(|s| s.id.clone())
                        .collect()
                })
                .unwrap_or_default();
            (ids, loaded)
        };
        if loaded.is_some() {
            return loaded;
        }
        ids.into_iter().find(|id| {
            self.archive.load_chat(&pid, id, false).is_ok_and(|c| {
                c.claude_session_id
                    .as_deref()
                    .is_some_and(|s| s.eq_ignore_ascii_case(session_id))
            })
        })
    }

    /// T10a: the chat born from a Claude terminal opened from scratch (same session id, already
    /// started, the terminal's title).
    pub fn create_linked(
        &self,
        project_id: &str,
        title: &str,
        workspace: ChatWorkspace,
        claude_session_id: &str,
    ) -> CortexResult<ChatSummary> {
        self.create_linked_in_mode(project_id, title, workspace, claude_session_id, None, false, false)
    }

    /// T24a: like `create_linked`, with the mode the terminal's Claude was started in (`Some`): the
    /// chat takes it, so chat and process never disagree. `None`: the default chat mode.
    /// Review fix (S1): a writing mode in the main folder is kept only when the terminal's tab
    /// recorded the main-folder confirmation (`main_folder_write_confirmed`); otherwise Read, as for
    /// every chat (the terminal itself never starts unconfirmed Edit there either).
    pub fn create_linked_in_mode(
        &self,
        project_id: &str,
        title: &str,
        workspace: ChatWorkspace,
        claude_session_id: &str,
        started_in: Option<ChatMode>,
        main_folder_write_confirmed: bool,
        full_chosen: bool,
    ) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        let pid = up(project_id);
        self.ensure_loaded(&pid);
        let workspace = sessions::resolve_workspace(&self.data_dir, &pid, &workspace)
            .map_err(CortexError::Conflict)?;
        let confirmed = started_in.is_some() && main_folder_write_confirmed;
        let wanted = started_in.unwrap_or_else(|| self.prefs().default_mode.unwrap_or_default());
        let mut mode = wanted;
        // T33: Full is chosen in an open chat's menu, never carried in from a terminal record. T36: except a
        // terminal the user opened in Full (`full_chosen`), where the same rule holds: the area's confirmation
        // in the main folder, never for bots.
        let mut reason = None;
        let full_holds = full_chosen
            && !self.bot_mode
            && (!workspace.is_main() || full_mode::confirmed(&self.data_dir, &pid));
        if mode == ChatMode::Full {
            if !full_holds {
                mode = ChatMode::ReadOnly;
                reason = Some(DOWNGRADE_NOT_HERE);
            }
        } else if mode.writes() && workspace.is_main() && !confirmed {
            mode = ChatMode::ReadOnly;
            reason = Some(DOWNGRADE_MAIN_FOLDER);
        }
        let mut c = Conversation::new(&pid, mode, workspace, self.project_defaults(&pid));
        if let Some(r) = reason {
            c.messages
                .push(Message::system(downgrade_line(wanted, mode, r)));
        }
        c.title = title.trim().to_string();
        if c.title.is_empty() {
            c.title = DEFAULT_TITLE.into();
        }
        c.claude_session_id = Some(claude_session_id.to_lowercase());
        c.session_started = true;
        let id = c.id.clone();
        {
            let mut inner = self.inner();
            inner.loaded.insert(id.clone(), c);
            *inner.versions.entry(id.clone()).or_default() += 1;
            Self::update_summary_locked(&mut inner, &id);
        }
        self.save_now(&id)?;
        self.summary_or_err(&id)
    }

    /// T10a: «Use a new Session» for a chat (busy folder). Not started: it just changes folder.
    /// Started: with `resume_across` (step zero, point 4) it moves to the Session and resumes;
    /// otherwise a new chat is born in the Session with «Restart with a summary» and the old one stays
    /// as it was. Returns the chat to use.
    pub fn move_to_session(
        &self,
        project_id: &str,
        chat_id: &str,
        workspace: ChatWorkspace,
        resume_across: bool,
    ) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        let src = self.open(project_id, chat_id)?;
        let cid = up(chat_id);
        let workspace = sessions::resolve_workspace(&self.data_dir, &src.project_id, &workspace)
            .map_err(CortexError::Conflict)?;
        self.check_session_free(&cid)?;
        if self.is_active(&cid) {
            return Err(CortexError::Conflict(
                "A turn is running: wait for it to finish or Stop it.".into(),
            ));
        }
        let place = workspace_description(&workspace);
        if !src.session_started || resume_across {
            let started = src.session_started;
            self.mutate(&cid, Save::Now, |c| {
                c.workspace = workspace.clone();
                c.workspace_lost = false;
                let tail = if started {
                    " The same Claude session continues."
                } else {
                    ""
                };
                c.messages
                    .push(Message::system(format!("Workspace: {place}.{tail}")));
                c.touch();
            })?;
            return self.summary_or_err(&cid);
        }
        let mut copy = Conversation::new(
            &src.project_id,
            src.mode,
            workspace.clone(),
            src.permissions.clone(),
        );
        copy.title = src.title.clone();
        copy.messages = src
            .messages
            .iter()
            .filter(|m| m.permission_notice.is_none())
            .map(|m| {
                let mut n = m.clone();
                n.id = new_id();
                if n.status == MessageStatus::Streaming {
                    n.status = MessageStatus::Interrupted;
                }
                n
            })
            .collect();
        copy.known_mcp_servers = src.known_mcp_servers.clone();
        // T33b: a bot-set Full stays the bot's in the copy (rechecked at its turns).
        copy.mode_set_by = src.mode_set_by.clone();
        copy.resume_summary_pending = true;
        copy.messages.push(Message::system(format!(
            "Moved to {place} with a summary: Claude starts a new session in that folder. The previous chat stays as it was."
        )));
        let id = copy.id.clone();
        {
            let mut inner = self.inner();
            inner.loaded.insert(id.clone(), copy);
            *inner.versions.entry(id.clone()).or_default() += 1;
            Self::update_summary_locked(&mut inner, &id);
        }
        self.save_now(&id)?;
        self.summary_or_err(&id)
    }

    pub fn set_hub(&self, hub: Arc<Hub>) {
        *self.hub.lock().unwrap_or_else(|e| e.into_inner()) = Some(hub);
    }

    fn hub(&self) -> Option<Arc<Hub>> {
        self.hub.lock().ok().and_then(|g| g.clone())
    }

    pub fn set_prefs(&self, prefs: ChatPrefs) {
        *self.prefs.lock().unwrap_or_else(|e| e.into_inner()) = prefs;
    }

    pub fn prefs(&self) -> ChatPrefs {
        *self.prefs.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The time without events after which a turn shows «stuck?».
    pub fn inactivity(&self) -> Duration {
        self.prefs().inactivity.unwrap_or(self.cfg.inactivity)
    }

    /// A turn's sink, observed: «Running» from start to end, Attention for errors and denials of a
    /// chat you are not looking at, resolved when the chat starts again.
    fn observed(
        self: &Arc<Self>,
        pid: &str,
        cid: &str,
        title: &str,
        by: Starter,
        workdir: Workdir,
        sink: EventSink,
    ) -> EventSink {
        let Some(hub) = self.hub() else {
            return sink;
        };
        let weak = Arc::downgrade(self);
        let (pid, cid, title) = (pid.to_string(), cid.to_string(), title.to_string());
        if self.bot_mode {
            return Arc::new(move |e: ChatEvent| {
                match &e {
                    ChatEvent::TurnStarted { .. } => {
                        let (w, c) = (weak.clone(), cid.clone());
                        // You wrote to the bot in its chat. I25: its own entry, by chat, never the
                        // bot's `bot:<id>` one: a background run of the bot stays listed (and stoppable)
                        // while the chat answers, and the chat's end does not take it away.
                        let mut item = RunningItem::new(
                            RunningKind::ChatTurn,
                            &cid,
                            None,
                            &format!("Chat «{title}»"),
                            Starter::User,
                        );
                        item.bot_id = Some(pid.clone());
                        hub.start_item(
                            item,
                            Arc::new(move || {
                                if let Some(s) = w.upgrade() {
                                    s.stop(&c);
                                }
                            }),
                        );
                    }
                    ChatEvent::Failed { failure, .. } => {
                        let reason = failure
                            .lines
                            .iter()
                            .find(|l| !l.trim().is_empty())
                            .cloned()
                            .unwrap_or_else(|| "The turn did not succeed.".into());
                        if !hub.chat_focused(&cid) {
                            hub.bot_failed(&pid, &format!("la chat «{title}»"), &reason);
                        }
                    }
                    ChatEvent::Finished { .. } => hub.ended(RunningKind::ChatTurn, &cid),
                    _ => {}
                }
                sink(e)
            });
        }
        Arc::new(move |e: ChatEvent| {
            match &e {
                ChatEvent::TurnStarted { .. } => {
                    hub.chat_resumed(&cid);
                    let (w, c) = (weak.clone(), cid.clone());
                    hub.start_item(
                        RunningItem::new(
                            RunningKind::ChatTurn,
                            &cid,
                            Some(&pid),
                            &title,
                            by.clone(),
                        )
                        .with_workdir(Some(workdir.clone())),
                        Arc::new(move || {
                            if let Some(s) = w.upgrade() {
                                s.stop(&c);
                            }
                        }),
                    );
                }
                ChatEvent::Failed { failure, .. } => {
                    let reason = failure
                        .lines
                        .iter()
                        .find(|l| !l.trim().is_empty())
                        .cloned()
                        .unwrap_or_else(|| "The turn did not succeed.".into());
                    hub.chat_failed(&pid, &cid, &title, &reason);
                }
                ChatEvent::PermissionDenied { notice, .. } => {
                    let what = notice
                        .denials
                        .iter()
                        .map(|d| {
                            if d.detail.is_empty() {
                                d.tool_name.clone()
                            } else {
                                format!("{} ({})", d.tool_name, d.detail)
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    hub.chat_denied(&pid, &cid, &title, &what);
                }
                ChatEvent::Finished { .. } => hub.ended(RunningKind::ChatTurn, &cid),
                _ => {}
            }
            sink(e)
        })
    }

    pub fn set_on_chats_changed(&self, f: ChangeSink) {
        if let Ok(mut g) = self.on_chats_changed.lock() {
            *g = Some(f);
        }
    }

    fn notify_chats(&self, project_id: &str) {
        let f = self.on_chats_changed.lock().ok().and_then(|g| g.clone());
        if let Some(f) = f {
            f(project_id);
        }
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn archive(&self) -> &Archive {
        &self.archive
    }

    pub fn config(&self) -> &ChatConfig {
        &self.cfg
    }

    fn writable_now(&self) -> bool {
        self.gate.check().is_ok()
    }

    fn add_warning(inner: &mut Inner, project_id: &str, w: String) {
        let list = inner.warnings.entry(project_id.into()).or_default();
        if !list.contains(&w) {
            list.push(w);
        }
    }

    /* ----- Persistenza ----- */

    /// Opens the project (once): migration, index (rebuilt if needed).
    fn ensure_loaded(&self, project_id: &str) {
        if self.inner().summaries.contains_key(project_id) {
            return;
        }
        let writable = self.writable_now();
        let mut warnings = vec![];
        if let Some(m) = self.archive.migrate_if_needed(project_id, writable) {
            warnings.extend(m.warning);
        }
        let idx = self.archive.load_index(project_id, writable);
        warnings.extend(idx.warnings);
        let mut inner = self.inner();
        if inner.summaries.contains_key(project_id) {
            return;
        }
        let list: Vec<ChatSummary> = idx
            .chats
            .iter()
            .cloned()
            .map(|mut s| {
                if s.last_turn == ChatTurnState::Running && !inner.turns.contains_key(&s.id) {
                    s.last_turn = ChatTurnState::Interrupted;
                }
                s
            })
            .collect();
        inner.summaries.insert(project_id.into(), list);
        inner.written_index.insert(project_id.into(), idx.chats);
        for w in warnings {
            Self::add_warning(&mut inner, project_id, w);
        }
    }

    fn update_summary_locked(inner: &mut Inner, chat_id: &str) {
        let Some(c) = inner.loaded.get(chat_id) else {
            return;
        };
        let mut s = c.summary();
        if inner.turns.contains_key(chat_id) {
            s.last_turn = ChatTurnState::Running;
        }
        let pid = c.project_id.clone();
        let list = inner.summaries.entry(pid).or_default();
        match list.iter_mut().find(|x| x.id == s.id) {
            Some(x) => *x = s,
            None => list.push(s),
        }
    }

    /// Writes the chat if this copy is newer than the last one written.
    fn write_chat(&self, c: &Conversation, version: u64) -> CortexResult<()> {
        let w = {
            let mut ws = self.chat_writers.lock().unwrap_or_else(|e| e.into_inner());
            Arc::clone(ws.entry(c.id.clone()).or_default())
        };
        let mut written = w.lock().unwrap_or_else(|e| e.into_inner());
        if *written >= version {
            return Ok(());
        }
        self.gate.check()?;
        // T34 (H2b): the mode Cortex writes is the reference while a Full turn runs.
        crate::owned::chat_written(
            &self.data_dir,
            &self.archive.chat_path(&c.project_id, &c.id),
            c,
        );
        self.archive.write_chat(c)?;
        *written = version;
        Ok(())
    }

    fn write_index_if_changed(&self, project_id: &str) -> CortexResult<()> {
        let w = {
            let mut ws = self.index_writers.lock().unwrap_or_else(|e| e.into_inner());
            Arc::clone(ws.entry(project_id.into()).or_default())
        };
        let _g = w.lock().unwrap_or_else(|e| e.into_inner());
        let current = {
            let inner = self.inner();
            let current = inner.summaries.get(project_id).cloned().unwrap_or_default();
            if inner.written_index.get(project_id) == Some(&current) {
                return Ok(());
            }
            current
        };
        self.gate.check()?;
        self.archive.write_index(project_id, &current)?;
        self.inner()
            .written_index
            .insert(project_id.into(), current);
        Ok(())
    }

    /// Writes at once the chat's latest in-memory version (and the index if it changes).
    fn save_now(&self, chat_id: &str) -> CortexResult<()> {
        let snap = {
            let inner = self.inner();
            inner
                .loaded
                .get(chat_id)
                .map(|c| (c.clone(), inner.versions.get(chat_id).copied().unwrap_or(0)))
        };
        let Some((c, v)) = snap else {
            return Ok(());
        };
        let r = self.write_chat(&c, v);
        let r2 = self.write_index_if_changed(&c.project_id);
        r.and(r2)
    }

    /// Edits in place, then the in-memory index and (with `Save::Now`) the write outside the mutex.
    fn mutate<R>(
        &self,
        chat_id: &str,
        save: Save,
        f: impl FnOnce(&mut Conversation) -> R,
    ) -> CortexResult<R> {
        let r = {
            let mut inner = self.inner();
            let c = inner
                .loaded
                .get_mut(chat_id)
                .ok_or_else(|| not_found("Chat"))?;
            let r = f(c);
            // T33b: «set by» belongs to a Full set by a bot: any other mode clears it.
            if c.mode != ChatMode::Full {
                c.mode_set_by = None;
            }
            *inner.versions.entry(chat_id.into()).or_default() += 1;
            Self::update_summary_locked(&mut inner, chat_id);
            r
        };
        if save == Save::Now {
            self.save_now(chat_id)?;
        }
        Ok(r)
    }

    /// Loads the chat's history (from disk if needed). An unreadable file leaves the index with a
    /// warning; the other chats are not affected.
    /// Opens the chat and rechecks its worktree (merged or discarded → warning, sending blocked).
    pub fn open(&self, project_id: &str, chat_id: &str) -> CortexResult<Conversation> {
        let c = self.open_loaded(project_id, chat_id)?;
        if c.workspace.session_id.is_none() || c.workspace_lost {
            return Ok(c);
        }
        self.refresh_workspace_state(&c.id);
        Ok(self.inner().loaded.get(&c.id).cloned().unwrap_or(c))
    }

    fn open_loaded(&self, project_id: &str, chat_id: &str) -> CortexResult<Conversation> {
        let (pid, cid) = (up(project_id), up(chat_id));
        self.ensure_loaded(&pid);
        let indexed = {
            let inner = self.inner();
            if let Some(c) = inner.loaded.get(&cid) {
                if c.project_id != pid {
                    return Err(not_found("Chat"));
                }
                return Ok(c.clone());
            }
            inner
                .summaries
                .get(&pid)
                .and_then(|l| l.iter().find(|s| s.id == cid).cloned())
        };
        let Some(indexed) = indexed else {
            return Err(not_found("Chat"));
        };
        let writable = self.writable_now();
        match self.archive.load_chat(&pid, &cid, writable) {
            Ok(mut c) => {
                // The index keeps dates to the millisecond, the file to the second: same activity.
                if indexed.updated_at.timestamp() == c.updated().timestamp() {
                    c.updated_at = Some(indexed.updated_at);
                }
                // T34 (H2b): a Full that a running Full turn wrote into the file is not loaded.
                let mut changed = crate::owned::loaded_chat(
                    &self.data_dir,
                    &self.archive.chat_path(&pid, &cid),
                    &mut c,
                );
                let active = self.inner().turns.contains_key(&cid);
                if !active
                    && (c.turn_active
                        || c.messages
                            .iter()
                            .any(|m| m.status == MessageStatus::Streaming))
                {
                    finish_turn(&mut c.messages, true);
                    if c.turn_active {
                        c.messages.push(Message::new(
                            Role::System,
                            "Turn interrupted: Cortex closed while Claude was answering. The text received so far was saved.",
                            MessageStatus::Interrupted,
                        ));
                        if let Some(run) = c.last_run.as_mut() {
                            if run.ended_at.is_none() {
                                run.ended_at = Some(now());
                            }
                        }
                        c.turn_active = false;
                    }
                    changed = true;
                }
                {
                    let mut inner = self.inner();
                    inner.loaded.insert(cid.clone(), c);
                    *inner.versions.entry(cid.clone()).or_default() += 1;
                    Self::update_summary_locked(&mut inner, &cid);
                }
                if changed {
                    let _ = self.save_now(&cid);
                } else if writable {
                    // The file just read is the written version.
                    let v = self.inner().versions.get(&cid).copied().unwrap_or(0);
                    let w = {
                        let mut ws = self.chat_writers.lock().unwrap_or_else(|e| e.into_inner());
                        Arc::clone(ws.entry(cid.clone()).or_default())
                    };
                    let mut g = w.lock().unwrap_or_else(|e| e.into_inner());
                    *g = (*g).max(v);
                }
                self.refresh_workspace_state(&cid);
                self.inner()
                    .loaded
                    .get(&cid)
                    .cloned()
                    .ok_or_else(|| not_found("Chat"))
            }
            Err(f) => {
                let w = match f {
                    LoadFailure::Corrupt(b) => corrupt_warning(b.as_deref()),
                    LoadFailure::Newer { backup, .. } => newer_warning(backup.as_deref()),
                    LoadFailure::Missing => {
                        "A chat no longer had its file: it was removed from the list.".into()
                    }
                };
                {
                    let mut inner = self.inner();
                    Self::add_warning(&mut inner, &pid, w.clone());
                    if let Some(l) = inner.summaries.get_mut(&pid) {
                        l.retain(|s| s.id != cid);
                    }
                }
                let _ = self.write_index_if_changed(&pid);
                Err(CortexError::NotFound(w))
            }
        }
    }

    /* ----- Reading ----- */

    /// The project's chats (archived included), newest first, and the warnings.
    pub fn list(&self, project_id: &str) -> ChatIndex {
        let pid = up(project_id);
        self.ensure_loaded(&pid);
        let inner = self.inner();
        let mut chats = inner.summaries.get(&pid).cloned().unwrap_or_default();
        chats.sort_by(|a, b| (b.updated_at, &b.id).cmp(&(a.updated_at, &a.id)));
        let warnings = inner.warnings.get(&pid).cloned().unwrap_or_default();
        drop(inner);
        ChatIndex {
            chats: chats.into_iter().map(|s| self.decorate(&pid, s)).collect(),
            warnings,
        }
    }

    pub fn summary(&self, chat_id: &str) -> Option<ChatSummary> {
        let cid = up(chat_id);
        let s = self.inner().summaries.iter().find_map(|(pid, l)| {
            l.iter()
                .find(|s| s.id == cid)
                .map(|s| (pid.clone(), s.clone()))
        });
        s.map(|(pid, s)| self.decorate(&pid, s))
    }

    /// T18a: a chat as it is, for the read-only Knowledge view: the copy in memory if it is loaded,
    /// otherwise its file read as it is (nothing fixed, nothing written, not kept in memory).
    pub fn read_only(&self, project_id: &str, chat_id: &str) -> CortexResult<Conversation> {
        let (pid, cid) = (up(project_id), up(chat_id));
        self.ensure_loaded(&pid);
        {
            let inner = self.inner();
            if let Some(c) = inner.loaded.get(&cid) {
                return if c.project_id == pid {
                    Ok(c.clone())
                } else {
                    Err(not_found("Chat"))
                };
            }
            let listed = inner
                .summaries
                .get(&pid)
                .is_some_and(|l| l.iter().any(|s| s.id == cid));
            if !listed {
                return Err(not_found("Chat"));
            }
        }
        self.archive
            .load_chat(&pid, &cid, false)
            .map_err(|_| not_found("Chat"))
    }

    fn summary_or_err(&self, chat_id: &str) -> CortexResult<ChatSummary> {
        self.summary(chat_id).ok_or_else(|| not_found("Chat"))
    }

    pub fn is_active(&self, chat_id: &str) -> bool {
        self.inner().turns.contains_key(&up(chat_id))
    }

    pub fn active_count(&self) -> usize {
        self.inner().turns.len()
    }

    pub fn working_path(c: &Conversation, project: &ProjectRef) -> String {
        match (&c.workspace.session_id, &c.workspace.path) {
            (Some(_), Some(p)) => p.clone(),
            _ => project.root_path.clone(),
        }
    }

    fn defaults(&self) -> PermissionDefaults {
        let mut inner = self.inner();
        if inner.defaults.is_none() {
            drop(inner);
            let d = PermissionDefaults::load(&self.data_dir, self.writable_now());
            inner = self.inner();
            if inner.defaults.is_none() {
                inner.defaults = Some(d);
            }
        }
        inner.defaults.clone().unwrap_or_default()
    }

    pub fn project_defaults(&self, project_id: &str) -> ChatPermissions {
        self.defaults().get(project_id)
    }

    fn known_mcp_servers(&self, c: &Conversation, directory: &str) -> Vec<String> {
        let mut servers = c.known_mcp_servers.clone();
        {
            let inner = self.inner();
            for other in inner.summaries.get(&c.project_id).into_iter().flatten() {
                if other.id == c.id {
                    continue;
                }
                match inner.loaded.get(&other.id) {
                    Some(l) => servers.extend(l.known_mcp_servers.iter().cloned()),
                    None => servers.extend(other.known_mcp_servers.iter().cloned()),
                }
            }
        }
        if c.permissions.project_servers {
            servers.extend(permissions::project_mcp_servers(directory));
        }
        let mut seen = HashSet::new();
        servers.retain(|s| seen.insert(s.clone()));
        servers
    }

    /// T33: the area's main folder may host Full chats (the user confirmed it once).
    pub fn full_mode_confirmed(&self, project_id: &str) -> bool {
        full_mode::confirmed(&self.data_dir, project_id)
    }

    /// T33: forgets the area's Full confirmation (area sidebar): the next Full on its main folder
    /// asks again, and every Full chat there turns Read now (a running turn is stopped), with its
    /// line, so the chat, its next turn and its terminal agree. Returns the chats lowered (their live
    /// terminals are stopped by `ChatTerminals::revoke_full_mode`).
    pub fn revoke_full_mode(&self, project_id: &str) -> CortexResult<Vec<String>> {
        self.gate.check()?;
        full_mode::revoke(&self.data_dir, project_id)?;
        let pid = up(project_id);
        let full: Vec<String> = self
            .list(&pid)
            .chats
            .into_iter()
            .filter(|s| s.mode == ChatMode::Full)
            .map(|s| s.id)
            .collect();
        let mut lowered = vec![];
        for id in full {
            let Ok(c) = self.open(&pid, &id) else {
                continue;
            };
            if c.mode != ChatMode::Full || !(c.workspace.is_main() || c.workspace_lost) {
                continue;
            }
            let cid = up(&id);
            self.stop(&cid);
            let line = downgrade_line(ChatMode::Full, ChatMode::ReadOnly, DOWNGRADE_FULL_AREA);
            self.mutate(&cid, Save::Now, |c| {
                c.mode = ChatMode::ReadOnly;
                c.messages.push(Message::system(line));
                c.touch();
            })?;
            lowered.push(cid);
        }
        Ok(lowered)
    }

    /// T33b: a Full set by a bot still holds (the bot is still in «Full access», the area still
    /// enabled for it). `true` for a chat whose Full is the user's, or that is not Full.
    pub fn bot_full_holds(&self, c: &Conversation) -> bool {
        match (&c.mode, &c.mode_set_by) {
            (ChatMode::Full, Some(b)) => {
                let area = (!self.bot_mode).then_some(c.project_id.as_str());
                self.bot_full_ok(&b.bot_id, area).is_ok()
            }
            _ => true,
        }
    }

    /// T33: whether a chat in the main folder (or a lost worktree) passed the main-folder rule for
    /// its mode: Full needs the area's confirmation, the others were confirmed by `set_mode`.
    pub fn main_folder_mode_confirmed(&self, c: &Conversation) -> bool {
        c.mode != ChatMode::Full || full_mode::confirmed(&self.data_dir, &c.project_id)
    }

    /// T29b (T24 round 2, M4): a chat's extra permissions and known MCP servers, for a Claude terminal
    /// bound to it (the same rule source as its own turns). `None`: not readable.
    pub fn terminal_tools(
        &self,
        project_id: &str,
        chat_id: &str,
        directory: &str,
    ) -> Option<(ChatPermissions, Vec<String>)> {
        let c = self.open(project_id, chat_id).ok()?;
        if c.is_ask() {
            return Some((ChatPermissions::default(), vec![]));
        }
        let known = self.known_mcp_servers(&c, directory);
        Some((c.permissions.clone(), known))
    }

    /// Proposals for the denials of a box.
    pub fn notice_suggestions(
        &self,
        project: &ProjectRef,
        chat_id: &str,
        message_id: &str,
    ) -> CortexResult<Vec<Suggestion>> {
        let c = self.open(&project.id, chat_id)?;
        let notice = c
            .messages
            .iter()
            .find(|m| m.id == up(message_id))
            .and_then(|m| m.permission_notice.clone())
            .ok_or_else(|| not_found("Notice"))?;
        let dir = Self::working_path(&c, project);
        let known = self.known_mcp_servers(&c, &dir);
        let declared = permissions::project_mcp_servers(&dir);
        let plugins = permissions::project_enables_plugins(&dir);
        Ok(notice
            .denials
            .iter()
            .map(|d| permissions::suggestion(d, &c.permissions, c.mode, &known, &declared, plugins))
            .collect())
    }

    /* ----- Modifiche ----- */

    pub fn create(&self, project: &ProjectRef, opts: CreateChatOpts) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        let pid = up(&project.id);
        self.ensure_loaded(&pid);
        let workspace =
            sessions::resolve_workspace(&self.data_dir, &pid, &opts.workspace.unwrap_or_default())
                .map_err(CortexError::Conflict)?;
        // T33: a chat is never born Full (not even by the UI): Full is picked in its mode menu.
        if opts.mode == Some(ChatMode::Full) {
            return Err(CortexError::InvalidData(
                "A new chat never starts in Full: choose Full in the chat's mode menu.".into(),
            ));
        }
        let wanted = opts
            .mode
            .unwrap_or_else(|| self.prefs().default_mode.unwrap_or_default());
        let mut mode = wanted;
        if mode.writes() && workspace.is_main() {
            mode = ChatMode::ReadOnly;
        }
        let ask = opts.kind == Some(ChatKind::Ask);
        // T31c: another agent reads only (Edit is Claude Code only): the chat is born Read.
        let agent = self.agent_for_new(opts.agent.as_deref(), ask)?;
        if agent.is_some() {
            mode = ChatMode::ReadOnly;
        }
        if ask && (self.bot_mode || !workspace.is_main()) {
            return Err(CortexError::InvalidData(
                "An Ask chat belongs to an area's main folder.".into(),
            ));
        }
        // T18d: an Ask chat reads only through `cortex_search` / `cortex_read`: no mode, no extras.
        let c = if ask {
            let mut c = Conversation::new(
                &pid,
                ChatMode::ReadOnly,
                workspace,
                ChatPermissions::default(),
            );
            c.kind = Some(ChatKind::Ask);
            c
        } else {
            let mut c = Conversation::new(&pid, mode, workspace, self.project_defaults(&pid));
            if let Some(p) = agent {
                c.agent = Some(super::area_agents::agent_id(p).into());
                c.permissions = ChatPermissions::default();
            }
            // T33: no silent fallback (area chats; bot chats have no mode menu).
            if mode != wanted && !self.bot_mode && !self.cortex_home && agent.is_none() {
                c.messages.push(Message::system(downgrade_line(
                    wanted,
                    mode,
                    DOWNGRADE_MAIN_FOLDER,
                )));
            }
            c
        };
        let id = c.id.clone();
        {
            let mut inner = self.inner();
            inner.loaded.insert(id.clone(), c);
            *inner.versions.entry(id.clone()).or_default() += 1;
            Self::update_summary_locked(&mut inner, &id);
        }
        self.save_now(&id)?;
        self.summary_or_err(&id)
    }

    pub fn rename(
        &self,
        project_id: &str,
        chat_id: &str,
        title: &str,
    ) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        let t = title.trim().to_string();
        if t.is_empty() {
            return Err(CortexError::InvalidData(
                "The title cannot be empty.".into(),
            ));
        }
        self.open(project_id, chat_id)?;
        self.mutate(&up(chat_id), Save::Now, |c| c.title = t)?;
        self.summary_or_err(chat_id)
    }

    /// Stops the turn (even before the process starts) with a reason.
    fn interrupt_turn(&self, chat_id: &str, reason: Option<String>) {
        let shared = self.inner().turns.get(chat_id).cloned();
        let Some(s) = shared else {
            return;
        };
        if let Some(r) = reason {
            let mut g = s.interruption.lock().unwrap_or_else(|e| e.into_inner());
            if g.is_none() {
                *g = Some(r);
            }
        }
        Self::stop_shared(&s);
    }

    fn stop_shared(s: &TurnShared) {
        s.stop_requested.store(true, Ordering::SeqCst);
        let control = s.control.lock().ok().and_then(|g| g.clone());
        if let Some(c) = control {
            c.stop();
        }
    }

    pub fn archive_chat(&self, project_id: &str, chat_id: &str) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        self.open(project_id, chat_id)?;
        let cid = up(chat_id);
        self.interrupt_turn(
            &cid,
            Some("Turn interrupted: the chat was archived.".into()),
        );
        self.mutate(&cid, Save::Now, |c| c.archived = true)?;
        self.summary_or_err(&cid)
    }

    pub fn unarchive_chat(&self, project_id: &str, chat_id: &str) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        self.open(project_id, chat_id)?;
        let cid = up(chat_id);
        self.mutate(&cid, Save::Now, |c| {
            c.archived = false;
            c.touch();
        })?;
        self.summary_or_err(&cid)
    }

    /// «Duplicate»: same visible history (without permission boxes), same workspace, mode and
    /// permissions, new Claude session; the first turn prepends the summary.
    pub fn duplicate(&self, project_id: &str, chat_id: &str) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        let src = self.open(project_id, chat_id)?;
        let mut copy = Self::copy_of(&src);
        copy.messages.push(Message::system(format!(
            "Duplicated from “{}”. At the first message Claude starts a new session and receives a summary of the latest exchanges.",
            src.title
        )));
        self.insert_new(copy)
    }

    /// T31c: «Continue with another agent»: a new chat on `agent` with the same visible history; its
    /// first turn gets the summary of the latest exchanges (the `restart_with_summary` path). The chat
    /// it comes from keeps its agent (no switch mid-chat).
    pub fn continue_with_agent(
        &self,
        project: &ProjectRef,
        chat_id: &str,
        agent: &str,
    ) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        let src = self.open(&project.id, chat_id)?;
        if src.is_ask() {
            return Err(ask_fixed());
        }
        let p = self.agent_for_new(Some(agent), false)?;
        let mut copy = Self::copy_of(&src);
        copy.agent = p.map(|p| super::area_agents::agent_id(p).to_string());
        if p.is_some() || src.agent.is_some() {
            // Another agent reads only; back on Claude Code from one, Read as a new chat starts.
            copy.mode = ChatMode::ReadOnly;
            copy.permissions = ChatPermissions::default();
            copy.mode_set_by = None;
        }
        let who = p.unwrap_or(Provider::Claude).label();
        copy.messages.push(Message::system(format!(
            "Continued from “{}” with {who}. At the first message it starts a new session and receives a summary of the latest exchanges.",
            src.title
        )));
        self.insert_new(copy)
    }

    /// A new chat with `src`'s visible history (without permission boxes), workspace, mode and
    /// permissions; its first turn prepends the summary.
    fn copy_of(src: &Conversation) -> Conversation {
        let mut copy = Conversation::new(
            &src.project_id,
            src.mode,
            src.workspace.clone(),
            src.permissions.clone(),
        );
        copy.title = copy_title(&src.title);
        copy.messages = src
            .messages
            .iter()
            .filter(|m| m.permission_notice.is_none())
            .map(|m| {
                let mut n = m.clone();
                n.id = new_id();
                if n.status == MessageStatus::Streaming {
                    n.status = MessageStatus::Interrupted;
                }
                n
            })
            .collect();
        copy.known_mcp_servers = src.known_mcp_servers.clone();
        copy.workspace_lost = src.workspace_lost;
        copy.kind = src.kind;
        // T33b: a bot-set Full stays the bot's in the copy (rechecked at its turns).
        copy.mode_set_by = src.mode_set_by.clone();
        copy.resume_summary_pending = true;
        copy.agent = src.agent.clone();
        copy
    }

    fn insert_new(&self, copy: Conversation) -> CortexResult<ChatSummary> {
        let id = copy.id.clone();
        {
            let mut inner = self.inner();
            inner.loaded.insert(id.clone(), copy);
            *inner.versions.entry(id.clone()).or_default() += 1;
            Self::update_summary_locked(&mut inner, &id);
        }
        self.save_now(&id)?;
        self.summary_or_err(&id)
    }

    /// Changes mode. Writing to the main folder requires explicit confirmation.
    pub fn set_mode(
        &self,
        project_id: &str,
        chat_id: &str,
        mode: ChatMode,
        confirm_main_folder_write: bool,
    ) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        // T34 (H2b): a Full turn running now cannot have confirmed this area for the user.
        crate::owned::verify(&self.data_dir);
        let c = self.open(project_id, chat_id)?;
        let cid = up(chat_id);
        if c.mode == mode {
            // T33b: the user picking the Full a bot set makes it the user's own.
            if c.mode_set_by.is_some() {
                self.mutate(&cid, Save::Now, |c| c.mode_set_by = None)?;
            }
            return self.summary_or_err(&cid);
        }
        if c.is_ask() {
            return Err(ask_fixed());
        }
        // T31c: a chat on another agent reads only.
        if c.agent.is_some() && mode != ChatMode::ReadOnly {
            return Err(CortexError::Conflict(
                super::area_agents::EDIT_CLAUDE_ONLY.into(),
            ));
        }
        let main = c.workspace.is_main() || c.workspace_lost;
        // T33: Full only in an area chat, only from the user's mode menu; on the main folder one
        // confirmation per area, remembered (`full_mode`) until revoked.
        if mode == ChatMode::Full {
            if self.bot_mode || self.cortex_home {
                return Err(CortexError::NotAvailable(
                    "Full is only for area chats: a bot chat or the Cortex chat is never Full."
                        .into(),
                ));
            }
            if main && !full_mode::confirmed(&self.data_dir, &c.project_id) {
                if !confirm_main_folder_write {
                    return Err(CortexError::Conflict(FULL_MAIN_FOLDER_CONFIRM.into()));
                }
                full_mode::confirm(&self.data_dir, &c.project_id)?;
            }
        } else if mode.writes() && main && !confirm_main_folder_write {
            // A lost (or forged) worktree is not a worktree: same confirmation as the main folder.
            return Err(CortexError::Conflict(
                "Writing in the main area folder needs a confirmation.".into(),
            ));
        }
        self.stop(&cid);
        // T33b: the user's own choice: no longer «set by» a bot.
        self.mutate(&cid, Save::Now, |c| {
            c.mode = mode;
            c.mode_set_by = None;
        })?;
        self.summary_or_err(&cid)
    }

    /// T33b: a bot in «Full access» sets Full (only through `cortex_set_chat_full`, after the
    /// server's checks; [`BotFullCheck`] is asked again here). On an area chat (this store holds
    /// areas): never an Ask chat, never the Cortex chat; on the main folder only if the user already
    /// confirmed the area (a bot never gives that confirmation): otherwise the chat keeps its mode
    /// and shows one line. On a bot's own chat (this store holds bots): only the chat's own bot.
    /// A running turn is not stopped: the next turn runs in Full. Every change writes one line.
    pub fn set_full_by_bot(
        &self,
        project_id: &str,
        chat_id: &str,
        bot_id: &str,
        bot_name: &str,
    ) -> CortexResult<BotFullOutcome> {
        self.gate.check()?;
        if self.cortex_home {
            return Err(CortexError::NotAvailable(
                "The Cortex chat is never Full.".into(),
            ));
        }
        // T34 (H2b): the bot's mode and the area's confirmation as Cortex wrote them.
        crate::owned::verify(&self.data_dir);
        let c = self.open(project_id, chat_id)?;
        let cid = up(chat_id);
        if c.is_ask() {
            return Err(CortexError::NotAvailable(
                "An Ask chat keeps its fixed tools: it is never Full.".into(),
            ));
        }
        let area = if self.bot_mode {
            if !c.project_id.eq_ignore_ascii_case(bot_id) {
                return Err(CortexError::NotAvailable(
                    "A bot sets Full only on its own chats, not on another bot's.".into(),
                ));
            }
            None
        } else {
            Some(c.project_id.as_str())
        };
        self.bot_full_ok(bot_id, area)
            .map_err(|why| CortexError::NotAvailable(format!("Refused: {why}.")))?;
        let set_by = ModeSetBy {
            bot_id: up(bot_id),
            name: bot_name.to_string(),
        };
        // Already Full by the user's choice or by this bot: nothing changes.
        if c.mode == ChatMode::Full
            && (c.mode_set_by.is_none() || c.mode_set_by.as_ref() == Some(&set_by))
        {
            return Ok(BotFullOutcome::Already);
        }
        if !self.bot_mode
            && (c.workspace.is_main() || c.workspace_lost)
            && !full_mode::confirmed(&self.data_dir, &c.project_id)
        {
            let reason = format!(
                "“{bot_name}” asked for Full: the main area folder needs your confirmation first (Full in the mode menu, once for this area); the chat stays in {}.",
                c.mode.short_label()
            );
            // One line, not one per retry.
            let repeated = c
                .messages
                .iter()
                .rev()
                .find(|m| m.role == Role::System)
                .is_some_and(|m| m.text == reason);
            if !repeated {
                self.mutate(&cid, Save::Now, |c| {
                    c.messages.push(Message::system(reason.clone()));
                    c.touch();
                })?;
            }
            return Ok(BotFullOutcome::NeedsConfirmation(reason));
        }
        let from = c.mode;
        let line = if from == ChatMode::Full {
            format!("Mode Full: now set by “{bot_name}” (Full access).")
        } else {
            format!(
                "Mode {} → Full: set by “{bot_name}” (Full access).",
                from.short_label()
            )
        };
        // The checks above read a snapshot: apply only if the chat did not change meanwhile (the
        // user's mode choice, a Revoke, a folder change win).
        let (ws, lost, prev_by) = (c.workspace.clone(), c.workspace_lost, c.mode_set_by.clone());
        let applied = self.mutate(&cid, Save::Now, |c| {
            if c.mode != from
                || c.workspace != ws
                || c.workspace_lost != lost
                || c.mode_set_by != prev_by
            {
                return false;
            }
            c.mode = ChatMode::Full;
            c.mode_set_by = Some(set_by);
            c.messages.push(Message::system(line));
            c.touch();
            true
        })?;
        if !applied {
            return Err(CortexError::Conflict(
                "The chat changed meanwhile: Full was not set. Read its state and try again."
                    .into(),
            ));
        }
        Ok(BotFullOutcome::Set { from })
    }

    /// Changes workspace (only on the user's request): the Claude session continues, writing does not
    /// carry over from one workspace to the other (read-only, Bash off).
    pub fn set_workspace(
        &self,
        project_id: &str,
        chat_id: &str,
        workspace: ChatWorkspace,
    ) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        let c = self.open(project_id, chat_id)?;
        let cid = up(chat_id);
        // T14 (R-2): the path comes from the Session, never from the caller.
        let workspace = sessions::resolve_workspace(&self.data_dir, &c.project_id, &workspace)
            .map_err(CortexError::Conflict)?;
        if c.is_ask() && c.workspace != workspace {
            return Err(ask_fixed());
        }
        if c.workspace == workspace && !c.workspace_lost {
            return self.summary_or_err(&cid);
        }
        self.stop(&cid);
        self.mutate(&cid, Save::Now, |c| {
            c.workspace = workspace.clone();
            c.workspace_lost = false;
            let before = c.mode;
            if c.mode.writes() {
                c.mode = ChatMode::ReadOnly;
                // T33: the downgrade has its own line.
                c.messages.push(Message::system(downgrade_line(
                    before,
                    c.mode,
                    DOWNGRADE_FOLDER_CHANGE,
                )));
            }
            let bash = if c.permissions.writes() {
                " Bash was turned off (the rules stay)."
            } else {
                ""
            };
            c.permissions.bash = permissions::BashAccess::Off;
            let ro = if workspace.is_main() {
                " read-only"
            } else {
                ""
            };
            c.messages.push(Message::system(format!(
                "Workspace: {}{ro}. The same Claude session continues.{bash}",
                workspace_description(&workspace)
            )));
            c.touch();
        })?;
        self.summary_or_err(&cid)
    }

    /// If the worktree is gone the chat says so (once) and blocks sending. It does not change folder by
    /// itself.
    pub fn refresh_workspace_state(&self, chat_id: &str) {
        let (ws, project_id) = {
            let inner = self.inner();
            match inner.loaded.get(chat_id) {
                Some(c) if !c.workspace_lost => (c.workspace.clone(), c.project_id.clone()),
                _ => return,
            }
        };
        let Some(issue) = sessions::workspace_issue(&self.data_dir, &project_id, &ws) else {
            return;
        };
        self.interrupt_turn(chat_id, Some(format!("Turn interrupted: {issue}")));
        let _ = self.mutate(chat_id, Save::Now, |c| {
            c.workspace_lost = true;
            c.messages.push(Message::new(
                Role::System,
                format!("{issue} Sending is blocked: switch to the main folder (read-only) or pick another worktree."),
                MessageStatus::Interrupted,
            ));
        });
    }

    /// Rechecks the workspace of all open chats (e.g. `sessions.json` changed).
    pub fn refresh_all_workspaces(&self) -> Vec<String> {
        let ids: Vec<(String, String)> = self
            .inner()
            .loaded
            .values()
            .map(|c| (c.id.clone(), c.project_id.clone()))
            .collect();
        let mut changed = vec![];
        for (cid, pid) in ids {
            let before = self.inner().loaded.get(&cid).map(|c| c.workspace_lost);
            self.refresh_workspace_state(&cid);
            let after = self.inner().loaded.get(&cid).map(|c| c.workspace_lost);
            if before != after && !changed.contains(&pid) {
                changed.push(pid);
            }
        }
        changed
    }

    /// «Not now»: the box stays in the history, closed.
    pub fn dismiss_notice(
        &self,
        project_id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> CortexResult<()> {
        self.gate.check()?;
        self.open(project_id, chat_id)?;
        let mid = up(message_id);
        self.mutate(&up(chat_id), Save::Now, |c| {
            if let Some(m) = c.messages.iter_mut().find(|m| m.id == mid) {
                if let Some(n) = m.permission_notice.as_mut() {
                    n.state = NoticeState::Dismissed;
                }
            }
        })
    }

    /* ----- Turns ----- */

    /// Sends a message: adds it (at once on disk) and launches the turn.
    pub fn send(
        self: &Arc<Self>,
        project: &ProjectRef,
        chat_id: &str,
        text: &str,
        sink: EventSink,
    ) -> CortexResult<String> {
        self.send_by(project, chat_id, text, sink, Starter::User)
    }

    /// T22f: like `send`, with files already copied into the chat's attachments folder (paths
    /// relative to the data folder, as `attach_files` / `attach_bytes` returned them).
    pub fn send_with_attachments(
        self: &Arc<Self>,
        project: &ProjectRef,
        chat_id: &str,
        text: &str,
        attached: &[String],
        sink: EventSink,
    ) -> CortexResult<String> {
        self.send_full(project, chat_id, text, attached, sink, Starter::User)
    }

    /// T12: like `send`, with who started the turn (a bot through `cortex_send_to_chat`).
    pub fn send_by(
        self: &Arc<Self>,
        project: &ProjectRef,
        chat_id: &str,
        text: &str,
        sink: EventSink,
        by: Starter,
    ) -> CortexResult<String> {
        self.send_full(project, chat_id, text, &[], sink, by)
    }

    fn send_full(
        self: &Arc<Self>,
        project: &ProjectRef,
        chat_id: &str,
        text: &str,
        attached: &[String],
        sink: EventSink,
        by: Starter,
    ) -> CortexResult<String> {
        self.gate.check()?;
        let trimmed = text.trim();
        if trimmed.is_empty() && attached.is_empty() {
            return Err(CortexError::InvalidData("Write a message.".into()));
        }
        let cid = up(chat_id);
        let conv = self.open(&project.id, &cid)?;
        let files: Vec<Attachment> = if attached.is_empty() {
            vec![]
        } else {
            let dir = self.attachments_target(project, &conv)?;
            attachments::for_message(&self.data_dir, &dir, attached)?
        };
        // T23b: only the user talks to Cortex with `@cortex` (a bot's `cortex_send_to_chat` does not).
        let cortex = match by {
            Starter::User => self.cortex_kind(&conv, trimmed),
            _ if self.cortex_home => Some(CortexKind::Continuing),
            _ => None,
        };
        self.check_session_free(&cid)?;
        if self.is_active(&cid) {
            return Err(CortexError::Conflict(
                "Claude is already answering in this chat.".into(),
            ));
        }
        self.refresh_workspace_state(&cid);
        // T23b: Cortex works in its own folder, so a lost worktree does not stop it.
        if cortex.is_none()
            && self
                .inner()
                .loaded
                .get(&cid)
                .is_some_and(|c| c.workspace_lost)
        {
            return Err(CortexError::Conflict("This chat's worktree no longer exists: switch to the main folder or pick another worktree.".into()));
        }
        let one_shot = cortex == Some(CortexKind::OneShot);
        if one_shot && !files.is_empty() {
            return Err(CortexError::InvalidData(
                "Attachments go to the chat's agent, not to Cortex: remove “@cortex” or the attachments.".into(),
            ));
        }
        let user_id = self.mutate(&cid, Save::Now, |c| {
            if !one_shot
                && !c.messages.iter().any(|m| m.role == Role::User)
                && c.title == DEFAULT_TITLE
            {
                c.title = match (trimmed.is_empty(), files.first()) {
                    (true, Some(a)) => Conversation::title_from(&a.name),
                    _ => Conversation::title_from(trimmed),
                };
            }
            let mut m = Message::new(Role::User, trimmed, MessageStatus::Complete);
            if one_shot {
                m.via = Some(crate::cortex_agent::VIA.into());
            }
            if !files.is_empty() {
                m.attachments = Some(files.clone());
            }
            let id = m.id.clone();
            c.messages.push(m);
            c.touch();
            id
        })?;
        let header = self.block_header(project, &conv);
        self.launch_with(
            project,
            &cid,
            attachments::prompt_with(header, trimmed, &files, &self.data_dir),
            Some(user_id),
            sink,
            by,
            cortex,
        )
    }

    /* ----- T22f: attachments ----- */

    /// A message's prompt: its text plus the «Attached files» block rebuilt from its attachments
    /// (`header`: the chat engine's first line, [`Self::block_header`]). Only the attachments still
    /// valid (an edited chat file cannot point the turn elsewhere).
    fn prompt_of(data_dir: &std::path::Path, header: &str, m: &Message) -> String {
        let valid: Vec<Attachment> = m
            .attachments
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .filter(|a| attachments::resolve(data_dir, &a.path).is_ok())
            .cloned()
            .collect();
        attachments::prompt_with(header, &m.text, &valid, data_dir)
    }

    /// T32a: the first line of a chat's «Attached files» block: Claude Code's (T22f, unchanged) for
    /// a Claude chat, the generic one for a chat answered by another engine (an area chat's `agent`,
    /// a bot whose turns start another CLI).
    fn block_header(&self, project: &ProjectRef, c: &Conversation) -> &'static str {
        let other = if self.bot_mode {
            self.bin_resolver
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .and_then(|r| r(&up(&project.id)))
                .is_some()
        } else {
            c.agent
                .as_deref()
                .and_then(super::area_agents::parse_agent)
                .is_some_and(|p| p != Provider::Claude)
        };
        if other {
            attachments::BLOCK_HEADER_OTHER
        } else {
            attachments::BLOCK_HEADER
        }
    }

    /// The chat's attachments folder, if this chat's turns can read files: an area chat →
    /// `<data>/attachments/<chatId>/`, a bot chat → `<bot folder>/attachments/<chatId>/`. Refused in
    /// Ask chats (no `Read`), in the Cortex chat, and (T32a) in a bot or area chat whose engine has no
    /// verified file read (`capability(p).file_read`, [`attachments::engine_reads_files`]), with the
    /// reason.
    fn attachments_target(&self, project: &ProjectRef, c: &Conversation) -> CortexResult<PathBuf> {
        if self.cortex_home {
            return Err(CortexError::NotAvailable(
                "The Cortex chat does not take attachments.".into(),
            ));
        }
        if c.is_ask() {
            return Err(CortexError::NotAvailable(
                "Ask reads only the area's knowledge.".into(),
            ));
        }
        if self.bot_mode {
            let bot = up(&project.id);
            let reads = match self.file_reader.lock().ok().and_then(|g| g.clone()) {
                Some(f) => f(&bot),
                None => self
                    .bin_resolver
                    .lock()
                    .ok()
                    .and_then(|g| g.clone())
                    .and_then(|r| r(&bot))
                    .is_none(),
            };
            if !reads {
                return Err(CortexError::NotAvailable(attachments::NO_FILE_READ.into()));
            }
        } else if let Some(a) = c.agent.as_deref() {
            // T32a: an area chat on another agent (T31c); an agent this Cortex does not know reads
            // nothing.
            let reads =
                super::area_agents::parse_agent(a).is_some_and(attachments::engine_reads_files);
            if !reads {
                return Err(CortexError::NotAvailable(attachments::NO_FILE_READ.into()));
            }
        }
        Ok(self.attachments_dir(project, c))
    }

    /// The chat's attachments folder, without the checks (a chip can always be discarded).
    fn attachments_dir(&self, project: &ProjectRef, c: &Conversation) -> PathBuf {
        let cid = up(&c.id);
        if self.bot_mode {
            PathBuf::from(&project.root_path)
                .join(attachments::DIR)
                .join(cid)
        } else {
            self.data_dir.join(attachments::DIR).join(cid)
        }
    }

    /// Copies files (never moves them) into the chat's attachments folder. Each source is checked on
    /// its own: what cannot be attached is listed with its reason, the others are copied.
    pub fn attach_files(
        &self,
        project: &ProjectRef,
        chat_id: &str,
        paths: &[String],
    ) -> CortexResult<AttachOutcome> {
        self.gate.check()?;
        let cid = up(chat_id);
        let conv = self.open(&project.id, &cid)?;
        let dir = self.attachments_target(project, &conv)?;
        Ok(self.copy_sources(&dir, paths, attachments::MAX_FILES))
    }

    /// T32a: ⌘V in a chat. Rust reads the files on `pasteboard` itself (`public.file-url` items:
    /// `file:` URLs only, decoded, absolute; never a path from the page) and copies them with the
    /// same code as a drop. `pending`: the chips already waiting for Send in this chat; past
    /// [`attachments::MAX_FILES`] with them, the rest is refused by name. Both lists empty: the
    /// pasteboard has no file URL item (the page then takes the image bytes, as before). The
    /// pasteboard is read only once the chat may take attachments.
    ///
    /// T32b: a file URL item that cannot be read, resolved or parsed is refused by name
    /// ([`super::pasteboard::GONE`]), never dropped (so a Finder copy never falls back to its icon
    /// image); `names` are the file names the paste event showed, and a file not named there is
    /// refused ([`super::pasteboard::NOT_IN_PASTE`]): a pasteboard changed after the event adds
    /// nothing. Every file URL item refused by the system: [`super::pasteboard::NOT_ALLOWED`].
    pub fn paste_files(
        &self,
        project: &ProjectRef,
        chat_id: &str,
        pasteboard: &dyn super::pasteboard::Pasteboard,
        names: &[String],
        pending: usize,
    ) -> CortexResult<AttachOutcome> {
        use super::pasteboard::{pasted, Pasted, GONE, NOT_ALLOWED, NOT_IN_PASTE};
        self.gate.check()?;
        let cid = up(chat_id);
        let conv = self.open(&project.id, &cid)?;
        let dir = self.attachments_target(project, &conv)?;
        let read = pasteboard.read()?;
        if read.denied && !read.items.is_empty() && read.items.iter().all(Option::is_none) {
            return Err(CortexError::NotAvailable(NOT_ALLOWED.into()));
        }
        let shown: std::collections::HashSet<&str> = names.iter().map(String::as_str).collect();
        let mut refused: Vec<Refused> = vec![];
        let mut paths: Vec<String> = vec![];
        for item in pasted(&read.items) {
            match item {
                Pasted::Gone(name) => refused.push(Refused {
                    name,
                    reason: GONE.into(),
                }),
                Pasted::Path(p) => {
                    let name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if shown.contains(name.as_str()) {
                        paths.push(p.to_string_lossy().into_owned());
                    } else {
                        refused.push(Refused {
                            name: if name.is_empty() {
                                p.to_string_lossy().into_owned()
                            } else {
                                name
                            },
                            reason: NOT_IN_PASTE.into(),
                        });
                    }
                }
            }
        }
        let mut out =
            self.copy_sources(&dir, &paths, attachments::MAX_FILES.saturating_sub(pending));
        refused.append(&mut out.refused);
        out.refused = refused;
        Ok(out)
    }

    /// The copy of drop, 📎 and paste: each source checked on its own, at most `room` copied, the
    /// rest refused by name. T32b: the same file reached twice (another spelling of its path, a link
    /// in a parent folder, a file reference and a path URL) is copied once (its identity).
    fn copy_sources(&self, dir: &std::path::Path, paths: &[String], room: usize) -> AttachOutcome {
        let mut out = AttachOutcome::default();
        let mut seen: std::collections::HashSet<crate::platform::fs_safety::FileId> =
            std::collections::HashSet::new();
        for p in paths {
            let source = std::path::Path::new(p);
            let name = source
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.clone());
            if !source.is_absolute() {
                out.refused.push(Refused {
                    name,
                    reason: "Not an absolute path.".into(),
                });
                continue;
            }
            let id = std::fs::symlink_metadata(source)
                .and_then(|m| crate::platform::fs_safety::id_from_meta(&m, source, false));
            if let Ok(id) = id {
                if !seen.insert(id) {
                    continue;
                }
            }
            if out.added.len() >= room {
                out.refused.push(Refused {
                    name,
                    reason: attachments::too_many(),
                });
                continue;
            }
            match attachments::copy_in(&self.data_dir, dir, source) {
                Ok(a) => out.added.push(a),
                Err(e) => out.refused.push(Refused {
                    name,
                    reason: e.message().to_string(),
                }),
            }
        }
        out
    }

    /// Saves pasted bytes (a screenshot) into the chat's attachments folder.
    pub fn attach_bytes(
        &self,
        project: &ProjectRef,
        chat_id: &str,
        name: &str,
        bytes: &[u8],
    ) -> CortexResult<Attachment> {
        self.gate.check()?;
        let cid = up(chat_id);
        let conv = self.open(&project.id, &cid)?;
        let dir = self.attachments_target(project, &conv)?;
        attachments::save_bytes(&self.data_dir, &dir, name, bytes)
    }

    /// A chip removed before Send: its copy goes, unless a message already carries it (sent
    /// attachments stay with their chat).
    pub fn discard_attachment(
        &self,
        project: &ProjectRef,
        chat_id: &str,
        rel: &str,
    ) -> CortexResult<()> {
        self.gate.check()?;
        let cid = up(chat_id);
        let conv = self.open(&project.id, &cid)?;
        let dir = self.attachments_dir(project, &conv);
        let sent = conv
            .messages
            .iter()
            .filter_map(|m| m.attachments.as_ref())
            .flatten()
            .any(|a| a.path == rel);
        if sent {
            return Ok(());
        }
        let path = attachments::resolve(&self.data_dir, rel)?;
        if path.parent() != Some(dir.as_path()) {
            return Err(CortexError::InvalidData(
                "That attachment belongs to another chat.".into(),
            ));
        }
        std::fs::remove_file(&path).map_err(|e| CortexError::io("attachment", &e))
    }

    /// «Retry»: relaunches the user's last message without duplicating it (the error goes away).
    pub fn retry(
        self: &Arc<Self>,
        project: &ProjectRef,
        chat_id: &str,
        sink: EventSink,
    ) -> CortexResult<String> {
        self.gate.check()?;
        let cid = up(chat_id);
        let c = self.open(&project.id, &cid)?;
        self.check_session_free(&cid)?;
        if self.is_active(&cid) {
            return Err(CortexError::Conflict(
                "Claude is already answering in this chat.".into(),
            ));
        }
        let last = c
            .last_user_message()
            .ok_or_else(|| CortexError::InvalidData("No message to send again.".into()))?;
        let prompt = last.text.clone();
        let full_prompt = Self::prompt_of(&self.data_dir, self.block_header(project, &c), last);
        // T23b: a retry goes to Cortex only if the message did (marked when the user sent it), never
        // by reading the text again: a bot's «@cortex …» stays the agent's.
        let to_cortex = last.via.as_deref() == Some(crate::cortex_agent::VIA);
        let cortex = match self.cortex_kind(&c, &prompt) {
            Some(CortexKind::OneShot) if !to_cortex => None,
            k => k,
        };
        // An `@cortex` message never goes to the chat's agent: without Cortex it is not sent at all.
        if to_cortex && cortex != Some(CortexKind::OneShot) {
            return Err(CortexError::Conflict(
                "That message was for Cortex, which is not available in this chat now.".into(),
            ));
        }
        self.mutate(&cid, Save::Now, |c| {
            while c.messages.last().is_some_and(|m| m.failure.is_some()) {
                c.messages.pop();
            }
        })?;
        self.refresh_workspace_state(&cid);
        self.launch_with(
            project,
            &cid,
            full_prompt,
            None,
            sink,
            Starter::User,
            cortex,
        )
    }

    /// «Restart with a summary»: new Claude session and, before the last message, the local summary of
    /// the previous exchanges.
    pub fn restart_with_summary(
        self: &Arc<Self>,
        project: &ProjectRef,
        chat_id: &str,
        sink: EventSink,
    ) -> CortexResult<Option<String>> {
        self.gate.check()?;
        let cid = up(chat_id);
        self.open(&project.id, &cid)?;
        self.check_session_free(&cid)?;
        if self.is_active(&cid) {
            return Err(CortexError::Conflict(
                "Claude is already answering in this chat.".into(),
            ));
        }
        let data_dir = self.data_dir.clone();
        let header = self
            .open(&project.id, &cid)
            .map(|c| self.block_header(project, &c))
            .unwrap_or(attachments::BLOCK_HEADER);
        let prompt = self.mutate(&cid, Save::Now, |c| {
            while c.messages.last().is_some_and(|m| m.failure.is_some()) {
                c.messages.pop();
            }
            c.claude_session_id = None;
            c.session_started = false;
            c.last_turn_directory = None;
            c.resume_summary_pending = true;
            c.messages.push(Message::system(
                "New Claude session with a summary of the latest exchanges (built by Cortex, without a model).",
            ));
            c.last_agent_message().map(|m| Self::prompt_of(&data_dir, header, m))
        })?;
        match prompt {
            Some(p) => self
                .launch(project, &cid, p, None, sink, Starter::User)
                .map(Some),
            None => Ok(None),
        }
    }

    /// «Allow»: adds to the chat (and with `Project` to the project's defaults, which apply to new
    /// chats) and, if the box is the last one and every denial is covered, relaunches the last message
    /// (`--resume`, same session id).
    #[allow(clippy::too_many_arguments)]
    pub fn allow_denied(
        self: &Arc<Self>,
        project: &ProjectRef,
        chat_id: &str,
        notice_id: &str,
        grant: PermissionGrant,
        scope: GrantScope,
        confirm_main_folder_write: bool,
        sink: EventSink,
    ) -> CortexResult<Option<String>> {
        self.gate.check()?;
        let cid = up(chat_id);
        let mid = up(notice_id);
        let c = self.open(&project.id, &cid)?;
        if c.is_ask() {
            return Err(ask_fixed());
        }
        self.check_session_free(&cid)?;
        // T33: in Full the chat's own rules are not passed (the user's settings decide).
        if c.mode == ChatMode::Full {
            return Err(CortexError::Conflict(permissions::FULL_DENIAL.into()));
        }
        // Like `set_mode` (and like the Swift UI's confirmation): Edit on the main folder only with an
        // explicit confirmation.
        if grant == PermissionGrant::EditMode
            && (c.workspace.is_main() || c.workspace_lost)
            && !confirm_main_folder_write
        {
            return Err(CortexError::Conflict(
                "Switching to Edit on the main area folder needs a confirmation.".into(),
            ));
        }
        let mut perms = c.permissions.clone();
        let mut rules = vec![];
        match &grant {
            PermissionGrant::Rule { rule } => {
                let rule = rule.trim().to_string();
                if let Some(i) = permissions::issue(&rule) {
                    return Err(CortexError::InvalidData(format!("{rule}: {i}")));
                }
                perms = perms.adding(&rule);
                rules.push(rule);
            }
            PermissionGrant::ProjectServers => perms.project_servers = true,
            PermissionGrant::EditMode => {}
        }
        let issues = perms.issues();
        if !issues.is_empty() {
            return Err(CortexError::InvalidData(issues.join(" ")));
        }
        self.stop(&cid);
        let label = grant.label();
        let data_dir = self.data_dir.clone();
        let header = self.block_header(project, &c);
        let resend = self.mutate(&cid, Save::Now, |c| {
            c.permissions = perms.clone();
            if grant == PermissionGrant::EditMode {
                c.mode = ChatMode::Edit;
            }
            let idx = c.messages.iter().position(|m| m.id == mid);
            if let Some(i) = idx {
                if let Some(n) = c.messages[i].permission_notice.as_mut() {
                    n.state = NoticeState::Allowed;
                    if !n.added.contains(&label) {
                        n.added.push(label.clone());
                    }
                }
            }
            c.touch();
            // An `@cortex` exchange after the box is not the agent's: it does not make the box stale,
            // and it is never the message sent again.
            let latest = idx.is_some_and(|i| {
                !c.messages[i + 1..].iter().any(|m| {
                    m.role == Role::User && m.via.as_deref() != Some(crate::cortex_agent::VIA)
                })
            });
            let covered = idx
                .and_then(|i| c.messages[i].permission_notice.as_ref())
                .is_some_and(|n| n.denials.iter().all(|d| is_granted(d, &n.added)));
            let prompt = c
                .last_agent_message()
                .map(|m| Self::prompt_of(&data_dir, header, m));
            if latest && covered {
                if let Some(p) = prompt {
                    let added = idx
                        .and_then(|i| c.messages[i].permission_notice.as_mut())
                        .map(|n| {
                            n.state = NoticeState::Resent;
                            n.added.iter().map(|a| grant_display(a)).collect::<Vec<_>>().join(", ")
                        })
                        .unwrap_or_default();
                    c.messages.push(Message::system(format!(
                        "Permission added: {added}. Sending the last message again."
                    )));
                    return Some(format!("[Cortex note: permissions added in this chat: {added}. Try the request again.]\n\n{p}"));
                }
            }
            None
        })?;
        if scope == GrantScope::Project {
            let saved = {
                let mut d = self.defaults();
                let changed = d.add(
                    &project.id,
                    &rules,
                    grant == PermissionGrant::ProjectServers,
                );
                self.inner().defaults = Some(d.clone());
                changed.then_some(d)
            };
            if let Some(d) = saved {
                self.gate.check()?;
                d.save(&self.data_dir)?;
            }
        }
        match resend {
            Some(prompt) if !self.is_active(&cid) => self
                .launch(project, &cid, prompt, None, sink, Starter::User)
                .map(Some),
            _ => Ok(None),
        }
    }

    /// «Stop»: SIGTERM to the group, SIGKILL after the timeout; the text received stays.
    pub fn stop(&self, chat_id: &str) {
        let s = self.inner().turns.get(&up(chat_id)).cloned();
        if let Some(s) = s {
            Self::stop_shared(&s);
        }
    }

    /// «Wait»: removes «stuck?» and re-arms the timer.
    pub fn continue_waiting(&self, chat_id: &str) {
        let s = self.inner().turns.get(&up(chat_id)).cloned();
        if let Some(s) = s {
            if let Some(tx) = s.tx.lock().ok().and_then(|g| g.clone()) {
                let _ = tx.send(RunMsg::ContinueWaiting);
            }
        }
    }

    /// Pid of the running turn's process (diagnostics and tests).
    pub fn turn_pid(&self, chat_id: &str) -> Option<i32> {
        let s = self.inner().turns.get(&up(chat_id)).cloned()?;
        let c = s.control.lock().ok()?.clone()?;
        Some(c.pid())
    }

    pub fn lock_status(&self, path: &str) -> Option<LockOwner> {
        self.lock.holder(path)
    }

    /// Failure before the process starts: error message, events, turn closed.
    #[allow(clippy::too_many_arguments)]
    fn fail_before_start(
        &self,
        cid: &str,
        pid: &str,
        lines: Vec<String>,
        kind: FailureKind,
        hint: Option<String>,
        sink: &EventSink,
        via: Option<&str>,
    ) {
        self.inner().turns.remove(cid);
        let failure = Failure { lines, hint, kind };
        let mut m = Message::new(Role::System, failure.lines.join("\n"), MessageStatus::Error);
        m.failure = Some(failure.clone());
        m.via = via.map(String::from);
        let mid = m.id.clone();
        let _ = self.mutate(cid, Save::Now, |c| {
            c.messages.push(m);
            c.touch();
        });
        sink(ChatEvent::Failed {
            message_id: mid,
            failure,
        });
        sink(ChatEvent::Finished {
            status: TurnStatus::Failed,
        });
        self.notify_chats(pid);
    }

    fn launch(
        self: &Arc<Self>,
        project: &ProjectRef,
        cid: &str,
        prompt: String,
        user_message_id: Option<String>,
        sink: EventSink,
        by: Starter,
    ) -> CortexResult<String> {
        self.launch_with(project, cid, prompt, user_message_id, sink, by, None)
    }

    /// `cortex`: the turn is Cortex's (T23b): its folder `<data>/cortex/`, only the `cortex` server,
    /// and for `OneShot` a new session that never becomes the chat's.
    #[allow(clippy::too_many_arguments)]
    fn launch_with(
        self: &Arc<Self>,
        project: &ProjectRef,
        cid: &str,
        prompt: String,
        user_message_id: Option<String>,
        sink: EventSink,
        by: Starter,
        cortex: Option<CortexKind>,
    ) -> CortexResult<String> {
        let cortex = cortex.or(self.cortex_home.then_some(CortexKind::Continuing));
        let one_shot = cortex == Some(CortexKind::OneShot);
        let via = one_shot.then_some(crate::cortex_agent::VIA);
        let pid = up(&project.id);
        let turn_id = new_id();
        // T34 (H2b): while a Full turn runs, what decides Full (the area's confirmation, the bots'
        // modes, the chats' modes) is checked before this turn reads it.
        crate::owned::verify(&self.data_dir);
        let shared = Arc::new(TurnShared {
            turn_id: turn_id.clone(),
            control: Mutex::new(None),
            tx: Mutex::new(None),
            stop_requested: AtomicBool::new(false),
            interruption: Mutex::new(None),
        });
        let current = {
            let mut inner = self.inner();
            if inner.turns.contains_key(cid) {
                return Err(CortexError::Conflict(
                    "Claude is already answering in this chat.".into(),
                ));
            }
            let c = inner.loaded.get_mut(cid).ok_or_else(|| not_found("Chat"))?;
            // T10a: the id is fixed here, under the lock, so a terminal uses the same one.
            if c.claude_session_id.is_none() && !one_shot {
                c.claude_session_id = Some(uuid::Uuid::new_v4().to_string().to_lowercase());
            }
            let c = c.clone();
            inner.turns.insert(cid.into(), Arc::clone(&shared));
            Self::update_summary_locked(&mut inner, cid);
            c
        };
        self.notify_chats(&pid);
        // T23b: Cortex's turns run in `<data>/cortex/` (created `0700`).
        let cortex_dir = cortex.map(|_| {
            crate::cortex_agent::ensure_home(&self.data_dir)
                .map(|d| d.to_string_lossy().into_owned())
        });
        let directory = match &cortex_dir {
            Some(Ok(d)) => d.clone(),
            _ => Self::working_path(&current, project),
        };
        let workdir = match &current.workspace.session_id {
            Some(_) if cortex.is_none() => {
                Workdir::of_workspace(&current.workspace, &project.root_path)
            }
            _ => Workdir::project(&directory),
        };
        let sink = self.observed(&pid, cid, &current.title, by, workdir, sink);
        let started = |ro: bool, owner: Option<LockOwner>| ChatEvent::TurnStarted {
            turn_id: turn_id.clone(),
            chat_id: cid.into(),
            read_only_because_locked: ro,
            lock_owner: owner,
            user_message_id: user_message_id.clone(),
        };

        if let Some(Err(e)) = &cortex_dir {
            sink(started(false, None));
            self.fail_before_start(
                cid,
                &pid,
                vec![e.message().to_string()],
                FailureKind::Launch,
                None,
                &sink,
                via,
            );
            return Ok(turn_id);
        }
        // T10a: a single live owner per session (a terminal may have taken it just now). A one-shot
        // Cortex turn does not use the chat's session.
        let mut owner: Option<OwnerGuard> = None;
        if let (Some(sid), Some(reg), false) = (&current.claude_session_id, self.owners(), one_shot)
        {
            match reg.claim(sid, SessionOwner::chat(cid, &current.title)) {
                Ok(g) => owner = Some(g),
                Err(o) => {
                    sink(started(false, None));
                    self.fail_before_start(
                        cid,
                        &pid,
                        vec![format!(
                            "The Claude session is already open in {}.",
                            o.description()
                        )],
                        FailureKind::SessionInUse,
                        Some("Go back to the chat from the terminal, then “Retry”.".into()),
                        &sink,
                        via,
                    );
                    return Ok(turn_id);
                }
            }
        }
        if current.workspace_lost && cortex.is_none() {
            sink(started(false, None));
            let issue = sessions::workspace_issue(&self.data_dir, &pid, &current.workspace)
                .unwrap_or_else(|| "This chat's worktree no longer exists.".into());
            self.fail_before_start(
                cid,
                &pid,
                vec![issue],
                FailureKind::WorkspaceMissing,
                Some(stream::HINT_WORKSPACE_MISSING.into()),
                &sink,
                via,
            );
            return Ok(turn_id);
        }
        if !lock::is_dir(&directory) {
            sink(started(false, None));
            self.fail_before_start(
                cid,
                &pid,
                vec![format!("The working folder does not exist: {directory}")],
                FailureKind::WorkspaceMissing,
                Some(stream::HINT_WORKSPACE_MISSING.into()),
                &sink,
                via,
            );
            return Ok(turn_id);
        }
        // T31c: an area chat on another agent (never Ask nor Cortex's turns, which are Claude's).
        let area_agent: Option<Result<Provider, String>> =
            match (cortex, current.is_ask(), self.bot_mode, &current.agent) {
                (None, false, false, Some(a)) => Some(
                    super::area_agents::parse_agent(a)
                        .filter(|p| *p != Provider::Claude)
                        .ok_or_else(|| {
                            format!("This chat's agent (“{a}”) is not one this Cortex knows.")
                        }),
                ),
                _ => None,
            };
        let area_agent = match area_agent {
            Some(Err(line)) => {
                sink(started(false, None));
                self.fail_before_start(
                    cid,
                    &pid,
                    vec![line],
                    FailureKind::Launch,
                    None,
                    &sink,
                    via,
                );
                return Ok(turn_id);
            }
            Some(Ok(p)) => Some(p),
            None => None,
        };
        // T22a: a bot on another platform (never Ask nor Cortex's turns, which are Claude's).
        let other_engine = match (cortex, current.is_ask(), area_agent) {
            (_, _, Some(p)) => Some(match self.area_agents() {
                Some(a) => a.bin(p),
                None => Err(format!("{}: not available in this window.", p.label())),
            }),
            (None, false, None) => self
                .bin_resolver
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .and_then(|r| r(&pid)),
            _ => None,
        };
        let engine_bin = match other_engine {
            Some(Ok(b)) => Some(b),
            Some(Err(line)) => {
                sink(started(false, None));
                self.fail_before_start(
                    cid,
                    &pid,
                    vec![line],
                    FailureKind::Launch,
                    None,
                    &sink,
                    via,
                );
                return Ok(turn_id);
            }
            None => None,
        };
        let other = engine_bin.is_some();
        let bin = match engine_bin
            .map(Ok)
            .unwrap_or_else(|| runner::resolve_claude(self.cfg.claude_bin.as_deref()))
        {
            Ok(b) => b,
            Err(searched) => {
                sink(started(false, None));
                self.fail_before_start(
                    cid,
                    &pid,
                    vec![searched],
                    FailureKind::ClaudeNotFound,
                    Some(stream::HINT_CLAUDE_NOT_FOUND.into()),
                    &sink,
                    via,
                );
                return Ok(turn_id);
            }
        };

        // T33: Full only where the user chose it and it still holds (an area chat; on the main folder
        // the area's confirmation): otherwise the chat goes Read, with its line.
        let mut chat_mode = current.mode;
        if chat_mode == ChatMode::Full && cortex.is_none() && !current.is_ask() {
            // T33b: a Full set by a bot holds only while that bot may hold it (its mode is still
            // «Full access», the area still enabled for it, the bot chat its own).
            let by_bot = current.mode_set_by.as_ref().map(|b| {
                let area = (!self.bot_mode).then_some(pid.as_str());
                let own = !self.bot_mode || b.bot_id.eq_ignore_ascii_case(&pid);
                match own.then(|| self.bot_full_ok(&b.bot_id, area)) {
                    Some(Ok(())) => None,
                    Some(Err(why)) => Some(format!("set by “{}”, but {why}", b.name)),
                    None => Some(DOWNGRADE_NOT_HERE.to_string()),
                }
            });
            let reason = if self.cortex_home || (self.bot_mode && by_bot.is_none()) {
                Some(DOWNGRADE_NOT_HERE.to_string())
            } else if let Some(Some(why)) = by_bot {
                Some(why)
            } else if !self.bot_mode
                && (current.workspace.is_main() || current.workspace_lost)
                && !full_mode::confirmed(&self.data_dir, &pid)
            {
                Some(DOWNGRADE_FULL_AREA.to_string())
            } else {
                None
            };
            if let Some(r) = reason {
                chat_mode = ChatMode::ReadOnly;
                let line = downgrade_line(ChatMode::Full, chat_mode, &r);
                let _ = self.mutate(cid, Save::Now, |c| {
                    c.mode = ChatMode::ReadOnly;
                    c.messages.push(Message::system(line));
                });
            }
        }
        // Writing (Edit, Full or Bash): only with the lock; busy → this turn read-only.
        let mut mode = chat_mode;
        let mut perms = current.permissions.clone();
        if current.is_ask() || cortex.is_some() || area_agent.is_some() {
            // T18d: never writes, never needs the folder's lock (T23b: nor does Cortex; T31c: nor
            // does another agent, which reads only).
            mode = ChatMode::ReadOnly;
            perms = ChatPermissions::default();
        }
        let mut guard: Option<LockGuard> = None;
        let mut lock_holder: Option<String> = None;
        let mut locked_by: Option<LockOwner> = None;
        if mode.writes() || perms.writes() {
            match self
                .lock
                .acquire(&directory, LockOwner::chat(cid, &current.title))
            {
                Ok(g) => {
                    guard = Some(g);
                    lock_holder = Some("this chat".into());
                }
                Err(owner) => {
                    let without_bash = if perms.writes() { ", without Bash" } else { "" };
                    if mode.writes() {
                        mode = ChatMode::ReadOnly;
                    }
                    perms.bash = permissions::BashAccess::Off;
                    lock_holder = Some(owner.description());
                    let text = format!("Writing in this folder is taken {}: this turn starts read-only{without_bash}. When it frees up, the next turn writes again by itself.", owner.by_description());
                    let _ =
                        self.mutate(cid, Save::None, |c| c.messages.push(Message::system(text)));
                    locked_by = Some(owner);
                }
            }
        }
        sink(started(locked_by.is_some(), locked_by.clone()));

        let with_summary =
            current.resume_summary_pending && !current.session_started && cortex.is_none();
        let session_id = match one_shot {
            true => uuid::Uuid::new_v4().to_string().to_lowercase(),
            false => current
                .claude_session_id
                .clone()
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string().to_lowercase()),
        };
        let resume = current.session_started && !one_shot;
        let mut message = prompt;
        if with_summary {
            // T23b: the chat agent never sees the exchanges with Cortex.
            let agent_messages: Vec<Message> = current
                .messages
                .iter()
                .filter(|m| m.via.as_deref() != Some(crate::cortex_agent::VIA))
                .cloned()
                .collect();
            let last_user = agent_messages
                .iter()
                .rposition(|m| m.role == Role::User)
                .unwrap_or(agent_messages.len());
            message = summary::prompt_after(&message, &agent_messages[..last_user]);
            let silent = summary::spans_without_text(&current.terminal_spans, &current.messages);
            if silent > 0 {
                message = format!("{}\n\n{message}", summary::spans_note(silent));
            }
        }
        if resume && cortex.is_none() {
            if let Some(prev) = &current.last_turn_directory {
                if lock::key(prev) != lock::key(&directory) {
                    message = format!("[Cortex note: the working folder is now {directory}. Work here.]\n\n{message}");
                }
            }
        }
        let planner = if cortex.is_some() {
            match self.cortex_planner.lock().ok().and_then(|g| g.clone()) {
                Some(p) => Some(p),
                None => {
                    drop(guard);
                    self.fail_before_start(
                        cid,
                        &pid,
                        vec!["Cortex is not available in this window.".into()],
                        FailureKind::Launch,
                        None,
                        &sink,
                        via,
                    );
                    return Ok(turn_id);
                }
            }
        } else if let Some(p) = area_agent {
            match self.area_agents() {
                Some(a) => Some(Arc::new(move |r: &TurnPlanRequest| a.plan(p, r)) as TurnPlanner),
                None => {
                    drop(guard);
                    self.fail_before_start(
                        cid,
                        &pid,
                        vec![format!("{}: not available in this window.", p.label())],
                        FailureKind::Launch,
                        None,
                        &sink,
                        via,
                    );
                    return Ok(turn_id);
                }
            }
        } else if current.is_ask() {
            match self.ask_planner.lock().ok().and_then(|g| g.clone()) {
                Some(p) => Some(p),
                None => {
                    drop(guard);
                    self.fail_before_start(
                        cid,
                        &pid,
                        vec!["Ask is not available in this window.".into()],
                        FailureKind::Launch,
                        None,
                        &sink,
                        via,
                    );
                    return Ok(turn_id);
                }
            }
        } else {
            self.planner.lock().ok().and_then(|g| g.clone())
        };
        let mut env = self.cfg.env.clone();
        let mut plan_guard: Option<PlanGuard> = None;
        let mut mcp_targets = vec![];
        let mut parser: Option<crate::bots::engine::BoxedParser> = None;
        let mut watchdog: Option<crate::bots::watchdog::ChatWatchdog> = None;
        // T22f: an area chat with attachments reaches their folders (Claude Code: `--add-dir`; T32a:
        // another agent through its own flag, from the plan request).
        let attach_dirs = if self.bot_mode || cortex.is_some() || current.is_ask() {
            vec![]
        } else {
            let all: Vec<&Attachment> = current
                .messages
                .iter()
                .filter_map(|m| m.attachments.as_ref())
                .flatten()
                .collect();
            attachments::area_dirs(&self.data_dir, &all)
        };
        let planned = match planner {
            Some(plan) => plan(&TurnPlanRequest {
                chat_id: cid.into(),
                owner_id: pid.clone(),
                message: message.clone(),
                session_id: session_id.clone(),
                resume,
                directory: directory.clone(),
                // T23b: a Cortex turn writes a note directly only from an Edit chat whose folder
                // nobody else holds (else it asks, like a Read chat).
                mode: match (cortex, chat_mode) {
                    (Some(_), ChatMode::Edit) if self.lock.holder(&project.root_path).is_some() => {
                        ChatMode::ReadOnly
                    }
                    // T33b: a bot chat's turn gets its effective mode (Full only if it holds and
                    // the folder's lock was free).
                    (None, _) if self.bot_mode => mode,
                    (_, m) => m,
                },
                bot_chat: self.bot_mode,
                attach_dirs: attach_dirs.clone(),
            })
            .map(|p| {
                env.extend(p.env);
                plan_guard = Some(p.guard);
                mcp_targets = p.mcp_targets;
                parser = p.parser;
                watchdog = p.watchdog;
                p.args
            }),
            None => {
                let known = self.known_mcp_servers(&current, &directory);
                runner::arguments_with_attachments(
                    &message,
                    &session_id,
                    resume,
                    mode,
                    &perms,
                    &known,
                    self.cfg.model.as_deref(),
                    current.workspace.session_id.is_some(),
                    &attach_dirs,
                )
                // T33: an area chat's agent always knows its mode (bot, Ask and Cortex turns
                // come from a planner, with their own system prompt).
                .map(|a| {
                    if self.bot_mode {
                        a
                    } else {
                        runner::with_mode_line(a, runner::mode_line(mode, &perms))
                    }
                })
                // T34 (H2): an area chat's Full turn runs with the Bash sandbox, Cortex's data out of
                // its writes, and Cortex's own files guarded until it ends.
                .and_then(|mut a| {
                    if self.bot_mode || mode != ChatMode::Full {
                        return Ok(a);
                    }
                    let settings = full_sandbox::write_turn_file(
                        &self.data_dir,
                        &full_sandbox::area_settings(&self.data_dir, &directory),
                    )
                    .map_err(|e| vec![e.message().to_string()])?;
                    a.extend(["--settings".into(), settings.to_string_lossy().into_owned()]);
                    plan_guard = Some(Box::new(AreaFullGuard {
                        owned: Some(crate::owned::begin(&self.data_dir)),
                        settings,
                        hub: self.hub(),
                        project_id: pid.clone(),
                        chat_id: cid.to_string(),
                        title: current.title.clone(),
                    }));
                    Ok(a)
                })
            }
        };
        let args = match planned {
            Ok(a) => a,
            Err(issues) => {
                drop(guard);
                self.fail_before_start(cid, &pid, issues, FailureKind::Launch, None, &sink, via);
                return Ok(turn_id);
            }
        };
        // I36: the PATH the executable needs (a Node script: its `node`), the same for every agent.
        let launch_kind = match (area_agent, other) {
            (Some(p), _) => crate::agents::launch::kind_of(p),
            (None, true) => crate::agents::launch::kind_of_bin(&bin),
            (None, false) => crate::agents::AgentKind::Claude,
        };
        if let Err(line) = crate::agents::launch::apply(launch_kind, &bin, &mut env) {
            drop(guard);
            self.fail_before_start(cid, &pid, vec![line], FailureKind::Launch, None, &sink, via);
            return Ok(turn_id);
        }
        let running = match runner::spawn(&bin, &args, &directory, &env, self.cfg.kill_timeout) {
            Ok(r) => r,
            Err(e) if other => {
                drop(guard);
                let who = if area_agent.is_some() {
                    "The chat's agent"
                } else {
                    "The bot's engine"
                };
                let line = format!("{who} failed to start: {}: {e}", bin.display());
                self.fail_before_start(
                    cid,
                    &pid,
                    vec![line],
                    FailureKind::Launch,
                    None,
                    &sink,
                    via,
                );
                return Ok(turn_id);
            }
            Err(e) => {
                drop(guard);
                let (kind, hint, line) = if e.kind() == std::io::ErrorKind::NotFound {
                    (
                        FailureKind::ClaudeNotFound,
                        Some(stream::HINT_CLAUDE_NOT_FOUND.to_string()),
                        format!("Claude Code not found: {}", bin.display()),
                    )
                } else {
                    (
                        FailureKind::Launch,
                        Some(
                            "Check that the Claude Code path is executable, then “Retry”."
                                .to_string(),
                        ),
                        format!("Claude Code failed to start: {e}"),
                    )
                };
                self.fail_before_start(cid, &pid, vec![line], kind, hint, &sink, via);
                return Ok(turn_id);
            }
        };
        if let Ok(mut g) = shared.control.lock() {
            *g = Some(Arc::clone(&running.control));
        }
        if let Ok(mut g) = shared.tx.lock() {
            *g = Some(running.tx.clone());
        }
        if shared.stop_requested.load(Ordering::SeqCst) {
            running.control.stop();
        }
        let previous: HashSet<String> = current.messages.iter().map(|m| m.id.clone()).collect();
        let redacted = summary::redacted_arguments(&args);
        let _ = self.mutate(cid, Save::Now, |c| {
            c.turn_active = true;
            c.touch();
            if one_shot {
                // T23b: the chat agent's session and diagnostics stay as they were.
                return;
            }
            c.claude_session_id = Some(session_id.clone());
            c.last_run = Some(ChatRunDiagnostics {
                arguments: redacted,
                working_directory: directory.clone(),
                started_at: now(),
                ended_at: None,
                exit_code: None,
                signal: None,
                stopped: false,
                killed: false,
                stderr_tail: vec![],
                lock_holder,
                unrecognized_lines: 0,
            });
            c.touch();
        });
        let me = Arc::clone(self);
        let ctx = TurnCtx {
            chat_id: cid.into(),
            project_id: pid,
            directory,
            previous,
            shared,
            _plan_guard: plan_guard,
            owner,
            mcp_targets,
            cortex,
            parser,
            watchdog,
            agent: area_agent.map(|p| super::area_agents::agent_id(p).to_string()),
        };
        std::thread::Builder::new()
            .name(format!("turno-{cid}"))
            .spawn(move || me.run_turn(ctx, running, guard, sink))
            .map_err(|e| CortexError::io("turn thread not started", &e))?;
        Ok(turn_id)
    }

    fn run_turn(
        self: Arc<Self>,
        mut ctx: TurnCtx,
        running: Running,
        guard: Option<LockGuard>,
        sink: EventSink,
    ) {
        let cid = ctx.chat_id.clone();
        let inactivity = self.inactivity();
        let mut end = RunEnd::default();
        let mut last_activity = Instant::now();
        let mut stalled = false;
        let mut dirty = false;
        let mut last_save = Instant::now();
        let mut exited: Option<(Option<i32>, Option<i32>)> = None;
        let mut eof = false;
        let mut drain_deadline: Option<Instant> = None;
        let far = Duration::from_secs(3600);
        loop {
            if eof && exited.is_some() {
                break;
            }
            let now_i = Instant::now();
            if drain_deadline.is_some_and(|d| now_i >= d) {
                break;
            }
            let mut timeout = far;
            if !stalled {
                timeout =
                    timeout.min((last_activity + inactivity).saturating_duration_since(now_i));
            }
            if dirty {
                timeout = timeout
                    .min((last_save + self.cfg.save_interval).saturating_duration_since(now_i));
            }
            if let Some(d) = drain_deadline {
                timeout = timeout.min(d.saturating_duration_since(now_i));
            }
            if let Some(w) = &ctx.watchdog {
                timeout = timeout.min(w.dog.poll);
            }
            match running.rx.recv_timeout(timeout) {
                Ok(RunMsg::Line(l)) => {
                    if let Some(w) = ctx.watchdog.as_mut() {
                        w.dog.activity();
                    }
                    last_activity = Instant::now();
                    stalled = false;
                    let one_shot = ctx.cortex == Some(CortexKind::OneShot);
                    if self.handle_line(
                        &cid,
                        &l,
                        &mut end,
                        &sink,
                        one_shot.then_some(&ctx.previous),
                        ctx.parser.as_mut(),
                    ) {
                        dirty = true;
                    }
                }
                Ok(RunMsg::Eof) => eof = true,
                Ok(RunMsg::Exited { code, signal }) => {
                    exited = Some((code, signal));
                    if !eof {
                        drain_deadline = Some(Instant::now() + self.cfg.drain);
                    }
                }
                Ok(RunMsg::ContinueWaiting) => {
                    last_activity = Instant::now();
                    stalled = false;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            let now_i = Instant::now();
            if dirty && now_i.duration_since(last_save) >= self.cfg.save_interval {
                let _ = self.save_now(&cid);
                dirty = false;
                last_save = now_i;
            }
            // T31b: a bot chat's turn silent past its limit is stopped, once, with its Attention.
            if exited.is_none() && ctx.watchdog.as_mut().is_some_and(|w| w.dog.expired()) {
                if let Some(w) = ctx.watchdog.take() {
                    let minutes = w.dog.minutes();
                    let _ = self.mutate(&cid, Save::Now, |c| {
                        c.messages.push(Message::system(format!(
                            "No output for {minutes} min: Cortex stopped the turn."
                        )))
                    });
                    running.control.stop();
                    (w.fired)(minutes);
                }
            }
            if !stalled && exited.is_none() && now_i.duration_since(last_activity) >= inactivity {
                stalled = true;
                sink(ChatEvent::Stalled {
                    seconds: inactivity.as_secs(),
                });
            }
        }
        // The process may not have exited yet (pipe closed but process alive): wait.
        if exited.is_none() {
            while let Ok(msg) = running.rx.recv() {
                if let RunMsg::Exited { code, signal } = msg {
                    exited = Some((code, signal));
                    break;
                }
            }
        }
        let (code, signal) = exited.unwrap_or((None, None));
        let (stopped, killed) = running.control.stopped_killed();
        end.process = stream::ProcessOutcome {
            exit_code: code,
            signal,
            stopped,
            killed,
        };
        // Release the lock and the session: whatever the process outcome.
        drop(guard);
        drop(ctx.owner.take());
        if let Ok(mut g) = ctx.shared.tx.lock() {
            *g = None;
        }
        if !end.mcp.is_empty() {
            let calls = std::mem::take(&mut end.mcp).finish();
            let sink = self.mcp_sink.lock().ok().and_then(|g| g.clone());
            if let Some(s) = sink {
                s(McpTurnCalls {
                    bot_mode: self.bot_mode,
                    owner_id: ctx.project_id.clone(),
                    chat_id: ctx.chat_id.clone(),
                    targets: ctx.mcp_targets.clone(),
                    calls,
                });
            }
        }
        // T31c: who answered (history and search show it).
        if let Some(agent) = ctx.agent.clone() {
            let before = ctx.previous.clone();
            let _ = self.mutate(&ctx.chat_id, Save::None, |c| {
                for m in c.messages.iter_mut() {
                    if m.role == Role::Assistant && !before.contains(&m.id) {
                        m.agent = Some(agent.clone());
                    }
                }
            });
        }
        self.finish(&mut ctx, end, &sink);
    }

    /// One line: `true` if the chat changed (deferred save). `one_shot`: a one-shot Cortex turn (the
    /// messages it adds are marked `via: "cortex"`, the chat's session is not touched), with the
    /// messages there were before it.
    fn handle_line(
        &self,
        cid: &str,
        line: &str,
        end: &mut RunEnd,
        sink: &EventSink,
        one_shot: Option<&HashSet<String>>,
        parser: Option<&mut crate::bots::engine::BoxedParser>,
    ) -> bool {
        let classified = match parser {
            Some(p) => p.classify(line),
            None => stream::classify(line),
        };
        match classified {
            StreamLine::Events(events) => {
                end.saw_events = true;
                let mut changed = false;
                for e in events {
                    end.mcp.observe(&e);
                    match &e {
                        StreamEvent::Result(r) => end.result = Some(r.clone()),
                        StreamEvent::RateLimited(r) => end.rate_limit = Some(r.clone()),
                        StreamEvent::ApiError { code, .. } => end.api_error = Some(code.clone()),
                        _ => {}
                    }
                    let out = self.mutate(cid, Save::None, |c| match &e {
                        StreamEvent::SessionStarted { .. }
                        | StreamEvent::Result(_)
                        | StreamEvent::McpServers(_)
                            if one_shot.is_some() =>
                        {
                            vec![]
                        }
                        StreamEvent::ApiError { .. } | StreamEvent::RateLimited(_)
                            if one_shot.is_some() =>
                        {
                            vec![]
                        }
                        other if one_shot.is_some() => {
                            let evs = apply_event(other, &mut c.messages);
                            if let Some(before) = one_shot {
                                mark_cortex(&mut c.messages, before);
                            }
                            evs
                        }
                        StreamEvent::SessionStarted { id, model } => {
                            c.claude_session_id = Some(id.clone());
                            c.session_started = true;
                            c.resume_summary_pending = false;
                            if let Some(m) = model {
                                c.model = Some(m.clone());
                            }
                            vec![]
                        }
                        StreamEvent::Result(r) => {
                            if let (Some(sid), false) = (&r.session_id, r.is_error) {
                                c.claude_session_id = Some(sid.clone());
                            }
                            vec![]
                        }
                        StreamEvent::McpServers(servers) => {
                            for s in servers {
                                if !c.known_mcp_servers.contains(s) {
                                    c.known_mcp_servers.push(s.clone());
                                }
                            }
                            vec![]
                        }
                        StreamEvent::ApiError { .. } | StreamEvent::RateLimited(_) => vec![],
                        other => apply_event(other, &mut c.messages),
                    });
                    if let Ok(evs) = out {
                        changed = true;
                        for ev in evs {
                            sink(ev);
                        }
                    }
                }
                changed
            }
            StreamLine::Ignored | StreamLine::Empty => false,
            StreamLine::Malformed | StreamLine::Unknown => {
                end.unrecognized += 1;
                false
            }
            StreamLine::Plain => {
                end.plain_lines.push(line.to_string());
                if end.plain_lines.len() > stream::FAILURE_LINE_COUNT {
                    end.plain_lines.remove(0);
                }
                end.stderr_tail.push(line.to_string());
                if end.stderr_tail.len() > stream::STDERR_LINE_COUNT {
                    end.stderr_tail.remove(0);
                }
                false
            }
        }
    }

    fn finish(&self, ctx: &mut TurnCtx, end: RunEnd, sink: &EventSink) {
        let cid = ctx.chat_id.as_str();
        {
            let mut inner = self.inner();
            if inner
                .turns
                .get(cid)
                .is_some_and(|s| s.turn_id == ctx.shared.turn_id)
            {
                inner.turns.remove(cid);
            }
        }
        let dir_gone = !lock::is_dir(&ctx.directory);
        let interruption = ctx.shared.interruption.lock().ok().and_then(|g| g.clone());
        let failure = end.failure();
        let outcome = self.mutate(cid, Save::Now, |c| {
            let interrupted =
                end.process.stopped || failure.is_some() || interruption.is_some() || dir_gone;
            finish_turn(&mut c.messages, interrupted);
            let mut notice: Option<(String, PermissionNotice)> = None;
            let mut failed: Option<(String, Failure)> = None;
            let status;
            // Before the outcome: the error stays the last message, with its actions.
            if end.unrecognized >= stream::UNRECOGNIZED_WARNING_THRESHOLD {
                c.messages.push(Message::system(format!(
                    "Claude Code wrote {} malformed or unknown JSON lines: they were skipped.",
                    end.unrecognized
                )));
            }
            if let Some(reason) = &interruption {
                c.messages.push(Message::new(
                    Role::System,
                    reason.clone(),
                    MessageStatus::Interrupted,
                ));
                status = TurnStatus::Interrupted;
            } else if end.process.stopped {
                c.messages.push(Message::new(
                    Role::System,
                    "Interrupted.",
                    MessageStatus::Interrupted,
                ));
                status = TurnStatus::Stopped;
            } else if dir_gone {
                let mut lines = vec![format!(
                    "The working folder no longer exists: {}",
                    ctx.directory
                )];
                if let Some(f) = &failure {
                    lines.extend(f.lines.iter().take(stream::FAILURE_LINE_COUNT - 1).cloned());
                }
                let f = Failure {
                    lines,
                    hint: Some(stream::HINT_WORKSPACE_MISSING.into()),
                    kind: FailureKind::WorkspaceMissing,
                };
                let mut m = Message::new(Role::System, f.lines.join("\n"), MessageStatus::Error);
                m.failure = Some(f.clone());
                failed = Some((m.id.clone(), f));
                c.messages.push(m);
                status = TurnStatus::Failed;
            } else if let Some(f) = &failure {
                let mut m = Message::new(Role::System, f.lines.join("\n"), MessageStatus::Error);
                m.failure = Some(f.clone());
                failed = Some((m.id.clone(), f.clone()));
                c.messages.push(m);
                status = TurnStatus::Failed;
            } else {
                let new_messages: Vec<&Message> = c
                    .messages
                    .iter()
                    .filter(|m| !ctx.previous.contains(&m.id))
                    .collect();
                let result_denials = end
                    .result
                    .as_ref()
                    .map(|r| r.denials.clone())
                    .unwrap_or_default();
                let denials = turn_denials(&result_denials, &new_messages);
                if !denials.is_empty() {
                    let names = denials
                        .iter()
                        .map(|d| d.title())
                        .collect::<Vec<_>>()
                        .join(", ");
                    let n = PermissionNotice {
                        denials,
                        state: NoticeState::Pending,
                        added: vec![],
                    };
                    let mut m = Message::system(format!(
                        "Permissions denied: Claude could not use {names}."
                    ));
                    m.permission_notice = Some(n.clone());
                    notice = Some((m.id.clone(), n));
                    c.messages.push(m);
                }
                status = TurnStatus::Complete;
            }
            if ctx.cortex == Some(CortexKind::OneShot) {
                // T23b: the chat agent's folder, session and diagnostics stay as they were.
                mark_cortex(&mut c.messages, &ctx.previous);
                c.turn_active = false;
                c.touch();
                return (notice, failed, status);
            }
            c.last_turn_directory = Some(ctx.directory.clone());
            if failure.as_ref().is_some_and(|f| {
                f.lines
                    .iter()
                    .any(|l| l.to_lowercase().contains("already in use"))
            }) {
                c.session_started = true;
            }
            c.turn_active = false;
            if let Some(run) = c.last_run.as_mut() {
                run.ended_at = Some(now());
                run.exit_code = end.process.exit_code;
                run.signal = end.process.signal;
                run.stopped = end.process.stopped;
                run.killed = end.process.killed;
                run.stderr_tail = end
                    .stderr_tail
                    .iter()
                    .map(|l| summary::redacted_text(l))
                    .collect();
                run.unrecognized_lines = end.unrecognized;
            }
            c.touch();
            (notice, failed, status)
        });
        // If the write failed (read-only) the memory is updated anyway.
        let (notice, failed, status) = outcome.unwrap_or_else(|_| {
            let status = if end.process.stopped {
                TurnStatus::Stopped
            } else if failure.is_some() {
                TurnStatus::Failed
            } else {
                TurnStatus::Complete
            };
            (None, None, status)
        });
        // The chat's last write is done: the planner releases what it held (the bot's slot, its log)
        // before `Finished`, so the next message does not find it busy.
        drop(ctx._plan_guard.take());
        if dir_gone {
            self.refresh_workspace_state(cid);
        }
        if let Some((message_id, notice)) = notice {
            sink(ChatEvent::PermissionDenied { message_id, notice });
        }
        if let Some((message_id, failure)) = failed {
            sink(ChatEvent::Failed {
                message_id,
                failure,
            });
        }
        sink(ChatEvent::Finished { status });
        self.notify_chats(&ctx.project_id);
    }

    /// When the app exits: stops all turns and waits (at most `limit`) for them to finish.
    pub fn stop_all(&self, limit: Duration) {
        let all: Vec<Arc<TurnShared>> = self.inner().turns.values().cloned().collect();
        for s in &all {
            Self::stop_shared(s);
        }
        let deadline = Instant::now() + limit;
        while self.active_count() > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

struct TurnCtx {
    chat_id: String,
    project_id: String,
    directory: String,
    previous: HashSet<String>,
    shared: Arc<TurnShared>,
    /// What the planner keeps alive for the turn (the bots' MCP server, the queue slot): released when
    /// the turn ends, after the chat's last write.
    _plan_guard: Option<PlanGuard>,
    /// T10a: the Claude session belongs to this turn until the process exits.
    owner: Option<OwnerGuard>,
    /// T18b: the planner's granted MCP servers (bot chats).
    mcp_targets: Vec<crate::mcp_registry::scope::McpTarget>,
    /// T23b: the turn is Cortex's.
    cortex: Option<CortexKind>,
    /// T22a: the engine's output parser (`None`: Claude's stream-json).
    parser: Option<crate::bots::engine::BoxedParser>,
    /// T31b: a bot chat's watchdog.
    watchdog: Option<crate::bots::watchdog::ChatWatchdog>,
    /// T31c: the agent answering (not Claude Code): its answers are marked with it.
    agent: Option<String>,
}
