//! The projects' terminals (port of `TerminalStore.swift`): records per project in
//! `terminals/<projectID>.json`, live processes, activity, write locks. After the app restarts a
//! terminal shows up «terminated» and reopens with a new process (Claude with `--resume` if the
//! session was used). The view going away never terminates the process.

use super::activity::{Effects, Event, Phase, TerminalActivity};
use super::brains::{self, Profile};
use super::command::{self, BuildInput, ClaudeRenderer};
use super::model::*;
use super::shell_integration;
use crate::agents::AgentStore;
use crate::chat::model::{iso_secs, ChatMode, ChatWorkspace};
use crate::chat::store::ProjectRef;
use crate::claude_session::hooks::{self, HookKind};
use crate::claude_session::theme::{self as claude_theme, TerminalAppearance};
use crate::claude_session::{compat::Compat, OwnerGuard, OwnerRegistry, SessionOwner};
use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use crate::hub::Hub;
use crate::json_io;
use crate::lock::{EditLock, LockGuard, LockOwner};
use crate::pty::{PtyEvent, PtyOptions, PtyProcess};
use crate::running::{RunningItem, RunningKind, Starter, Workdir};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// Review fix (S2, T24 round 2 M4): the tool flags of a Claude terminal in `mode`, taken from the chat's
/// own (`chat::runner::tool_arguments`, in-folder rules): `--disallowedTools` always, `--tools` in Read
/// only, never `--allowedTools`.
pub fn terminal_tool_arguments(
    mode: ChatMode,
    perms: &crate::chat::permissions::ChatPermissions,
    known_mcp: &[String],
) -> Vec<String> {
    // T33: a Full chat's terminal is a plain terminal `claude`: no tool flags.
    if mode == ChatMode::Full {
        return vec![];
    }
    let chat = crate::chat::runner::tool_arguments(mode, perms, known_mcp, true);
    let value = |flag: &str| {
        chat.iter()
            .position(|a| a == flag)
            .and_then(|i| chat.get(i + 1).cloned())
    };
    let mut out = vec![];
    if mode == ChatMode::ReadOnly {
        if let Some(t) = value("--tools") {
            out.extend(["--tools".to_string(), t]);
        }
    }
    if let Some(d) = value("--disallowedTools").filter(|d| !d.is_empty()) {
        out.extend(["--disallowedTools".to_string(), d]);
    }
    out
}

/// T36: a terminal bound to a chat keeps Claude Code and the chat's mode (its own menu changes it).
pub const BOUND_SWITCH: &str =
    "This terminal continues a chat: it stays Claude Code in the chat's mode (change the mode in its menu).";
/// T36: the line of a chat's terminal switched to another brain, a user profile or a model.
pub const LEFT_CHAT: &str =
    "This terminal left its chat: the chat keeps its conversation, the terminal starts its own.";
/// T36: the same text as `chat_terminal::MAIN_FOLDER_WRITE` (the UI matches it).
pub const MAIN_FOLDER_WRITE_CONFIRM: &str = "Writing in the main area folder needs a confirmation.";

/// T36: the two fields [`TerminalStore::workspace_starts_in_main`] reads.
struct TerminalRecordRef<'a> {
    project_id: &'a str,
    workspace: &'a ChatWorkspace,
}

/// T36: the record's mode, user profile and model from a user's choice. A Claude user profile is Full-class (no
/// forced mode); the other brains keep no mode. Edit's main-folder confirmation is the tab's (T24a S1).
pub fn apply_choice(r: &mut TerminalRecord, profile: &Profile, model: Option<&str>, confirmed: bool) {
    let claude = r.program == TerminalProgram::Claude;
    r.permission_mode = match profile {
        Profile::Mode(m) if claude => Some(*m),
        Profile::User(_) if claude => Some(ChatMode::Full),
        _ => None,
    };
    r.set_user_profile(match profile {
        Profile::User(n) => Some(n.as_str()),
        _ => None,
    });
    r.set_model(model);
    r.main_folder_write_confirmed = claude && *profile == Profile::Mode(ChatMode::Edit) && confirmed;
}

/// Bytes to the terminal's view (the `Channel` of the opening).
pub type Sink = Arc<dyn Fn(Vec<u8>) + Send + Sync>;
/// `terminal-activity { id, kind }` (kind: `bell`, `silence8s`, `exited`).
pub type OnActivity = Arc<dyn Fn(&str, &str) + Send + Sync>;
/// `terminals-changed { projectId }`.
pub type OnChanged = Arc<dyn Fn(&str) + Send + Sync>;
/// T10a: an agent terminal was paused (`agent-paused`).
pub type OnPaused = Arc<dyn Fn(&PausedNotice) + Send + Sync>;

/// T10a: the short notice of a pause («Paused “Claude Code 2” (idle for 14 min) · Reopen»).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PausedNotice {
    pub terminal_id: String,
    pub project_id: String,
    pub title: String,
    pub reason: StopReason,
    /// For how many minutes it had been idle.
    pub idle_minutes: u64,
}

impl PausedNotice {
    pub fn text(&self) -> String {
        format!(
            "Paused “{}” (idle for {} min) · Reopen",
            self.title, self.idle_minutes
        )
    }
}

/// T10a: what the chat adds to the life of a Claude terminal (see `chat_terminal.rs`).
/// The calls arrive outside the store's locks.
pub trait TerminalLifecycle: Send + Sync {
    /// Extra arguments for Claude (the model) of a terminal linked to a chat.
    fn claude_args(&self, record: &TerminalRecord) -> Vec<String>;
    /// T24a: the mode of the chat bound to the terminal (`None`: no chat, or not readable), and
    /// whether that mode already passed the chat's main-folder rule (review fix S1: the chat is in
    /// the main folder and its workspace is not lost).
    fn chat_mode(&self, record: &TerminalRecord) -> Option<(ChatMode, bool)>;
    /// T29b (T24 round 2, M4): the bound chat's extra permissions and known MCP servers, so the
    /// terminal gets the chat's own tool rules (`None`: no chat, or not readable).
    fn chat_tools(
        &self,
        _record: &TerminalRecord,
        _directory: &str,
    ) -> Option<(crate::chat::permissions::ChatPermissions, Vec<String>)> {
        None
    }
    /// The process started.
    fn started(&self, record: &TerminalRecord);
    /// The process exited (the session owner and the lock are already free). `session_ids` (T29a):
    /// every Claude session the process had, in order (empty without hooks).
    fn exited(&self, record: &TerminalRecord, reason: StopReason, session_ids: &[String]);
    /// T29a: the record's Claude session moved (`/clear`, `/resume` with content, or the resume
    /// fallback): a bound chat follows it.
    fn session_followed(&self, record: &TerminalRecord);
    /// First line sent to Claude in this terminal (`claude_session_used` from false to true).
    fn first_submit(&self, record: &TerminalRecord);
}

/// T10a: how to open a terminal (the default is T2's).
#[derive(Debug, Clone, Default)]
pub struct OpenSpec {
    pub title: Option<String>,
    pub chat_id: Option<String>,
    /// Claude: the session's id (otherwise a new one, lower-case).
    pub claude_session_id: Option<String>,
    pub claude_session_used: bool,
    /// T12: who opens it (a bot, a chat continuing here) and its name; `None` = you.
    pub started_by: Option<(Starter, Option<String>)>,
    /// T36: the profile and model the user picked (`None`: no choice, the T24a default: Settings › Chat's
    /// mode for Claude Code, never Full; this is what bots get).
    pub choice: Option<(Profile, Option<String>)>,
    /// T36: the main-folder warning of that profile was confirmed (Edit: on this tab).
    pub main_folder_confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum TerminalStatus {
    /// Since the app restarted: no process («Reopen»).
    NotStarted,
    Running,
    Waiting,
    Exited {
        code: Option<i32>,
    },
    Failed {
        message: String,
    },
}

impl TerminalStatus {
    pub fn label(&self) -> String {
        match self {
            TerminalStatus::NotStarted => "ended".into(),
            TerminalStatus::Running => "running".into(),
            TerminalStatus::Waiting => "waiting for you".into(),
            TerminalStatus::Exited { code: Some(c) } => format!("ended (code {c})"),
            TerminalStatus::Exited { code: None } => "ended (signal)".into(),
            TerminalStatus::Failed { .. } => "not started".into(),
        }
    }

    pub fn is_live(&self) -> bool {
        matches!(self, TerminalStatus::Running | TerminalStatus::Waiting)
    }
}

/// A terminal for IPC: the record (Swift keys) plus the process state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalInfo {
    pub terminal: TerminalRecord,
    pub status: TerminalStatus,
    pub label: String,
    pub working_path: String,
}

#[derive(Clone)]
pub struct TerminalConfig {
    /// Base environment (`None` = the process's).
    pub base_env: Option<BTreeMap<String, String>>,
    /// Interval between SIGHUP, SIGTERM and SIGKILL.
    pub termination_interval: Duration,
    pub pty: PtyOptions,
    pub app_version: String,
    /// Wait after the two Ctrl+C to Claude before the signals (bot spec §12.3).
    pub claude_grace: Duration,
    /// T10a: step-zero outcomes (hooks with `--settings`).
    pub compat: Compat,
    /// T10a: how long a «minute» of the pause settings is (the tests use 1 s).
    pub idle_minute: Duration,
    /// T10a: for the cap, «silent» means without output for at least this long (60 s).
    pub limit_quiet: Duration,
    /// T29a: how soon a `--resume` must fail to count as «failed at start» (5 s; the tests shorten it).
    pub resume_failure_window: Duration,
}

impl Default for TerminalConfig {
    fn default() -> Self {
        TerminalConfig {
            base_env: None,
            termination_interval: Duration::from_secs(2),
            pty: PtyOptions::default(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            claude_grace: Duration::from_secs(2),
            compat: Compat::default(),
            idle_minute: Duration::from_secs(60),
            limit_quiet: Duration::from_secs(60),
            resume_failure_window: RESUME_FAILURE_WINDOW,
        }
    }
}

/// T29a: a `--resume` that exits with an error within this long «failed at start» (spec §0.2).
pub const RESUME_FAILURE_WINDOW: Duration = Duration::from_secs(5);

/// T29b (H1, M1): what Claude prints when the conversation to resume has no transcript. Only that
/// failure falls back; any other early exit keeps the plain «Process ended (code N)».
pub const RESUME_MISSING_TEXT: &str = "no conversation found";

/// T29b: how much of a resuming launch's first output is kept to look for [`RESUME_MISSING_TEXT`].
const START_OUTPUT_MAX: usize = 16 * 1024;

/// T29b: the output says the conversation was not found (escape sequences removed, any case).
pub fn says_conversation_missing(output: &[u8]) -> bool {
    let mut plain = Vec::with_capacity(output.len());
    let mut i = 0;
    while i < output.len() {
        match output[i] {
            0x1b => {
                // CSI `ESC [ … final`, OSC `ESC ] … BEL|ESC \`, or a two-byte escape.
                i += 1;
                match output.get(i) {
                    Some(b'[') => {
                        i += 1;
                        while i < output.len() && !(0x40..=0x7e).contains(&output[i]) {
                            i += 1;
                        }
                    }
                    Some(b']') => {
                        while i < output.len() && output[i] != 0x07 && output[i] != 0x1b {
                            i += 1;
                        }
                        if output.get(i) == Some(&0x1b) {
                            i += 1;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            b'\r' | b'\n' | b'\t' => {
                plain.push(b' ');
                i += 1;
            }
            b => {
                plain.push(b.to_ascii_lowercase());
                i += 1;
            }
        }
    }
    let plain = String::from_utf8_lossy(&plain);
    plain
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .contains(RESUME_MISSING_TEXT)
}

/// T29a: the resume fallback of a Claude launch.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Fallback {
    /// This launch resumes `latest`; if it fails at start, once more with `previous`.
    Try { latest: String, previous: String },
    /// This launch is the retry: if it fails at start too, the record goes back to `latest` and
    /// `history`, and the tab says why.
    Retry {
        latest: String,
        history: Vec<String>,
    },
}

/// T29b (M2): a pending retry of the resume fallback.
#[derive(Debug, Clone)]
struct Retrying {
    token: u64,
    latest: String,
    history: Vec<String>,
}

/// T29a: what is needed to start the same terminal again (the fallback's retry).
#[derive(Debug, Clone)]
struct Relaunch {
    project: ProjectRef,
    cols: u16,
    rows: u16,
    force: bool,
}

enum RunState {
    Running,
    Exited(Option<i32>),
    Failed(String),
}

struct Runtime {
    state: RunState,
    program: TerminalProgram,
    working_path: String,
    process: Option<Arc<PtyProcess>>,
    lock: Option<LockGuard>,
    activity: TerminalActivity,
    sink: Option<Sink>,
    generation: u64,
    /// T10a: the Claude session belongs to this process (released on exit).
    owner: Option<OwnerGuard>,
    started_at: SystemTime,
    last_output: SystemTime,
    last_input: SystemTime,
    /// T10a: why it is being closed (pause, you); absent = it exits on its own.
    stop_request: Option<StopReason>,
    /// T10a: the hooks' turns file (Claude with `--settings`) and the session.
    turns: Option<PathBuf>,
    /// The live Claude session (T29a: it follows `/clear` and `/resume`).
    session_id: Option<String>,
    /// T29a: the session the process was launched with, and whether it already had content (it was
    /// resumed). The hooks' trail starts from here.
    launch_session: Option<(String, bool)>,
    /// T29a: every session the process had so far, in order.
    session_ids: Vec<String>,
    /// T29a: the resume fallback of this launch, and how to start again.
    fallback: Option<Fallback>,
    relaunch: Option<Relaunch>,
    /// T29b (H1): the first output of a launch with a fallback, to tell «No conversation found» from
    /// any other early failure.
    start_output: Vec<u8>,
    /// T29b (H1): this launch is the fallback's retry and the bound chat has not followed it yet: it
    /// does once the retry is proven alive (its first hook line) or at its exit.
    chat_follow_pending: bool,
    /// The state derived from the hooks (re-read only if the file grows).
    hook_state: HookState,
    /// For how many «minutes» it had been idle when it was paused (for the notice).
    paused_minutes: u64,
}

/// What this process's hooks say: the last event and the permissions asked.
#[derive(Default, Clone)]
struct HookState {
    len: u64,
    last: Option<(HookKind, SystemTime)>,
    permissions: usize,
    permissions_seen: usize,
    /// T10b: how many `UserPromptSubmit` have already been announced to the view.
    prompts_seen: usize,
}

impl Runtime {
    fn new(
        state: RunState,
        program: TerminalProgram,
        working_path: String,
        generation: u64,
    ) -> Self {
        let now = SystemTime::now();
        Runtime {
            state,
            program,
            working_path,
            process: None,
            lock: None,
            activity: TerminalActivity::default(),
            sink: None,
            generation,
            owner: None,
            started_at: now,
            last_output: now,
            last_input: now,
            stop_request: None,
            turns: None,
            session_id: None,
            launch_session: None,
            session_ids: vec![],
            fallback: None,
            relaunch: None,
            start_output: vec![],
            chat_follow_pending: false,
            hook_state: HookState::default(),
            paused_minutes: 0,
        }
    }

    fn live_agent(&self) -> bool {
        matches!(self.state, RunState::Running) && self.program.is_agent()
    }
}

#[derive(Default)]
struct Inner {
    records: HashMap<String, Vec<TerminalRecord>>,
    runtimes: HashMap<String, Runtime>,
    warnings: HashMap<String, String>,
    closing: std::collections::HashSet<String>,
    pending_notices: HashMap<String, Vec<String>>,
    /// Starts in progress: a second start of the same terminal is refused.
    starting: std::collections::HashSet<String>,
    /// T12: who opened it, for its first start only (a later «Reopen» is yours).
    starters: HashMap<String, (Starter, Option<String>)>,
    /// T29a: the next start of this terminal is the resume fallback's retry (the latest id that
    /// failed and the history before the retry). T29b (M2): kept until the retry's start reaches the
    /// spawn, and only the start carrying its token takes it; a start of yours cancels it.
    retrying: HashMap<String, Retrying>,
    generation: u64,
}

/// Removes the terminal from the starts in progress when leaving `start`, in any case.
struct Starting<'a>(&'a TerminalStore, String);

impl Drop for Starting<'_> {
    fn drop(&mut self) {
        self.0.inner().starting.remove(&self.1);
    }
}

pub struct TerminalStore {
    data_dir: PathBuf,
    gate: Arc<WriteGate>,
    agents: Arc<AgentStore>,
    lock: Arc<EditLock>,
    config: TerminalConfig,
    inner: Mutex<Inner>,
    settings: Mutex<TerminalSettings>,
    claude_renderer: Mutex<ClaudeRenderer>,
    on_activity: Mutex<Option<OnActivity>>,
    on_changed: Mutex<Option<OnChanged>>,
    /// Attentions and «Running» (T3); without them, terminals work anyway.
    hub: Mutex<Option<Arc<Hub>>>,
    /// T10a: the owners of the Claude sessions (shared with the chats).
    owners: Mutex<Option<Arc<OwnerRegistry>>>,
    /// T10a: the chat next to the Claude terminals.
    lifecycle: Mutex<Option<Arc<dyn TerminalLifecycle>>>,
    on_paused: Mutex<Option<OnPaused>>,
    /// T10a: wake-up of the single pause timer.
    idle_tx: Mutex<Option<Sender<()>>>,
    /// T10b: Cortex's effective variant (from the frontend), for Claude's theme.
    appearance: Mutex<TerminalAppearance>,
}

pub fn conflict_message(owner: &LockOwner) -> String {
    match owner.kind.as_str() {
        "chat" => format!(
            "Another chat is writing in this folder (“{}”): start anyway?",
            owner.title
        ),
        "sessione" => format!(
            "The session “{}” has an agent at work in this folder: start anyway?",
            owner.title
        ),
        _ => format!(
            "The terminal “{}” has an agent at work in this folder: start anyway?",
            owner.title
        ),
    }
}

pub fn close_confirmation(running: bool) -> Option<&'static str> {
    running.then_some("The program is still running: close it?")
}

fn notice_bytes(text: &str) -> Vec<u8> {
    format!("\r\n\x1b[2m{text}\x1b[0m\r\n").into_bytes()
}

impl TerminalStore {
    pub fn new(
        gate: Arc<WriteGate>,
        agents: Arc<AgentStore>,
        lock: Arc<EditLock>,
        config: TerminalConfig,
    ) -> Arc<Self> {
        let data_dir = gate.path();
        let settings = std::fs::read(data_dir.join(TERMINAL_SETTINGS_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice::<TerminalSettings>(&b).ok())
            .unwrap_or_default();
        Arc::new(TerminalStore {
            data_dir,
            gate,
            agents,
            lock,
            config,
            inner: Mutex::new(Inner::default()),
            settings: Mutex::new(settings),
            claude_renderer: Mutex::new(ClaudeRenderer::Auto),
            on_activity: Mutex::new(None),
            on_changed: Mutex::new(None),
            hub: Mutex::new(None),
            owners: Mutex::new(None),
            lifecycle: Mutex::new(None),
            on_paused: Mutex::new(None),
            idle_tx: Mutex::new(None),
            appearance: Mutex::new(TerminalAppearance::default()),
        })
    }

    /// T10b: Cortex's effective variant (and the terminal's accent and background). Holds for the
    /// Claude terminals started from now on: the live ones keep their theme until Reopen.
    pub fn set_appearance(&self, a: TerminalAppearance) {
        *self.appearance.lock().unwrap_or_else(|e| e.into_inner()) = a;
    }

    pub fn appearance(&self) -> TerminalAppearance {
        self.appearance
            .lock()
            .map(|a| a.clone())
            .unwrap_or_default()
    }

    pub fn set_owners(&self, owners: Arc<OwnerRegistry>) {
        *self.owners.lock().unwrap_or_else(|e| e.into_inner()) = Some(owners);
    }

    fn owners(&self) -> Option<Arc<OwnerRegistry>> {
        self.owners.lock().ok().and_then(|g| g.clone())
    }

    pub fn set_lifecycle(&self, l: Arc<dyn TerminalLifecycle>) {
        *self.lifecycle.lock().unwrap_or_else(|e| e.into_inner()) = Some(l);
    }

    fn lifecycle(&self) -> Option<Arc<dyn TerminalLifecycle>> {
        self.lifecycle.lock().ok().and_then(|g| g.clone())
    }

    pub fn set_on_paused(&self, f: OnPaused) {
        *self.on_paused.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn config(&self) -> &TerminalConfig {
        &self.config
    }

    pub fn set_hub(&self, hub: Arc<Hub>) {
        *self.hub.lock().unwrap_or_else(|e| e.into_inner()) = Some(hub);
    }

    fn hub(&self) -> Option<Arc<Hub>> {
        self.hub.lock().ok().and_then(|g| g.clone())
    }

    pub fn set_on_activity(&self, f: OnActivity) {
        *self.on_activity.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    pub fn set_on_changed(&self, f: OnChanged) {
        *self.on_changed.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    pub fn set_claude_renderer(&self, r: ClaudeRenderer) {
        *self
            .claude_renderer
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = r;
    }

    fn activity(&self, id: &str, kind: &str) {
        let f = self.on_activity.lock().ok().and_then(|g| g.clone());
        if let Some(f) = f {
            f(id, kind);
        }
    }

    fn changed(&self, project_id: &str) {
        let f = self.on_changed.lock().ok().and_then(|g| g.clone());
        if let Some(f) = f {
            f(project_id);
        }
    }

    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn file_path(&self, project_id: &str) -> PathBuf {
        self.data_dir
            .join(TERMINALS_DIR)
            .join(format!("{}.json", project_id.to_uppercase()))
    }

    /* ---------- Persistenza ---------- */

    fn load_file(&self, project_id: &str) -> (Vec<TerminalRecord>, Option<String>) {
        let path = self.file_path(project_id);
        let Ok(bytes) = std::fs::read(&path) else {
            return (vec![], None);
        };
        let stamp = chrono::Utc::now().timestamp();
        let writable = self.gate.check().is_ok();
        let set_aside = |suffix: String, message: &dyn Fn(&str) -> String| -> String {
            if !writable {
                return message("");
            }
            let backup = path.with_file_name(format!("{}.{suffix}.bak", project_id.to_uppercase()));
            let _ = std::fs::rename(&path, &backup);
            message(&backup.file_name().unwrap_or_default().to_string_lossy())
        };
        let version = serde_json::from_slice::<serde_json::Value>(&bytes)
            .ok()
            .and_then(|v| v.get("version").and_then(|v| v.as_i64()));
        if let Some(v) = version.filter(|v| *v > TERMINALS_VERSION) {
            let w = set_aside(format!("v{v}-{stamp}"), &|b| {
                if b.is_empty() {
                    "The terminals were written by a newer version of Cortex: the file was left as it is.".into()
                } else {
                    format!("The terminals were written by a newer version of Cortex: the file was set aside in {b}.")
                }
            });
            return (vec![], Some(w));
        }
        match serde_json::from_slice::<TerminalsFile>(&bytes) {
            Ok(f) => (f.terminals, None),
            Err(_) => {
                let w = set_aside(format!("corrotto-{stamp}"), &|b| {
                    if b.is_empty() {
                        "The terminals file was not readable: left as it is.".into()
                    } else {
                        format!("The terminals file was not readable and was renamed to {b}.")
                    }
                });
                (vec![], Some(w))
            }
        }
    }

    /// Loads the project's terminals (once).
    pub fn ensure_loaded(&self, project_id: &str) {
        let pid = project_id.to_uppercase();
        if self.inner().records.contains_key(&pid) {
            return;
        }
        let (list, warning) = self.load_file(&pid);
        let mut inner = self.inner();
        inner.records.entry(pid.clone()).or_insert(list);
        if let Some(w) = warning {
            inner.warnings.insert(pid, w);
        }
    }

    pub fn warning(&self, project_id: &str) -> Option<String> {
        self.inner()
            .warnings
            .get(&project_id.to_uppercase())
            .cloned()
    }

    /// The file as Swift writes it: sorted by (createdAt, id), `.withoutEscapingSlashes`.
    pub fn stored_file(&self, project_id: &str) -> TerminalsFile {
        let pid = project_id.to_uppercase();
        let mut list = self.inner().records.get(&pid).cloned().unwrap_or_default();
        list.sort_by(|a, b| {
            (iso_secs::format(&a.created_at), &a.id).cmp(&(iso_secs::format(&b.created_at), &b.id))
        });
        TerminalsFile {
            version: TERMINALS_VERSION,
            project_id: pid,
            terminals: list,
        }
    }

    pub fn save(&self, project_id: &str) -> CortexResult<()> {
        self.gate.check()?;
        let file = self.stored_file(project_id);
        let path = self.file_path(project_id);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| CortexError::io("terminals folder", &e))?;
        }
        json_io::write_json_atomic_unescaped(&path, &file)
    }

    fn mutate(&self, id: &str, f: impl FnOnce(&mut TerminalRecord)) -> Option<String> {
        let pid = {
            let mut inner = self.inner();
            let mut found = None;
            for (pid, list) in inner.records.iter_mut() {
                if let Some(r) = list.iter_mut().find(|r| r.id == id) {
                    f(r);
                    found = Some(pid.clone());
                    break;
                }
            }
            found
        }?;
        let _ = self.save(&pid);
        Some(pid)
    }

    /* ---------- Settings ---------- */

    pub fn settings(&self) -> TerminalSettings {
        self.settings.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn update_settings(&self, new: TerminalSettings) -> CortexResult<TerminalSettings> {
        let n = new.normalized();
        self.gate.check()?;
        json_io::write_json_atomic_unescaped(&self.data_dir.join(TERMINAL_SETTINGS_FILE), &n)?;
        *self.settings.lock().unwrap_or_else(|e| e.into_inner()) = n.clone();
        Ok(n)
    }

    /* ---------- Query ---------- */

    pub fn record(&self, id: &str) -> Option<TerminalRecord> {
        let inner = self.inner();
        inner
            .records
            .values()
            .flat_map(|l| l.iter())
            .find(|r| r.id == id)
            .cloned()
    }

    fn status_in(inner: &Inner, id: &str) -> TerminalStatus {
        match inner.runtimes.get(id) {
            None => TerminalStatus::NotStarted,
            Some(rt) => match &rt.state {
                RunState::Running if rt.activity.phase == Phase::Waiting => TerminalStatus::Waiting,
                RunState::Running => TerminalStatus::Running,
                RunState::Exited(c) => TerminalStatus::Exited { code: *c },
                RunState::Failed(m) => TerminalStatus::Failed { message: m.clone() },
            },
        }
    }

    pub fn status(&self, id: &str) -> TerminalStatus {
        Self::status_in(&self.inner(), id)
    }

    pub fn is_running(&self, id: &str) -> bool {
        self.status(id).is_live()
    }

    fn workspace_path(ws: &ChatWorkspace, root: &str) -> String {
        match (&ws.path, ws.is_main()) {
            (Some(p), false) => p.clone(),
            _ => root.to_string(),
        }
    }

    /// The project's terminals, most recent first.
    pub fn list(&self, project: &ProjectRef) -> Vec<TerminalInfo> {
        self.ensure_loaded(&project.id);
        let inner = self.inner();
        let mut list = inner
            .records
            .get(&project.id.to_uppercase())
            .cloned()
            .unwrap_or_default();
        list.sort_by(|a, b| (b.created_at, &b.id).cmp(&(a.created_at, &a.id)));
        list.into_iter()
            .map(|r| {
                let status = Self::status_in(&inner, &r.id);
                let working_path = match inner.runtimes.get(&r.id) {
                    Some(rt) if matches!(rt.state, RunState::Running) => rt.working_path.clone(),
                    _ => Self::workspace_path(&r.workspace, &project.root_path),
                };
                TerminalInfo {
                    label: status.label(),
                    status,
                    working_path,
                    terminal: r,
                }
            })
            .collect()
    }

    pub fn info(&self, project: &ProjectRef, id: &str) -> CortexResult<TerminalInfo> {
        self.list(project)
            .into_iter()
            .find(|t| t.terminal.id == id)
            .ok_or_else(|| CortexError::NotFound("Terminal not found.".into()))
    }

    /// Terminals with a live process.
    pub fn live_count(&self) -> usize {
        let inner = self.inner();
        inner
            .runtimes
            .values()
            .filter(|r| matches!(r.state, RunState::Running))
            .count()
    }

    /* ---------- Creation and start ---------- */

    /// New terminal, started at once in the `cols`×`rows` grid (the view's real one).
    /// An agent in a space already being written asks for confirmation first (`force` = confirmed):
    /// without confirmation nothing is created.
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        self: &Arc<Self>,
        project: &ProjectRef,
        program: TerminalProgram,
        workspace: ChatWorkspace,
        cols: u16,
        rows: u16,
        force: bool,
        sink: Sink,
    ) -> CortexResult<TerminalInfo> {
        self.open_spec(
            project,
            program,
            workspace,
            cols,
            rows,
            force,
            sink,
            OpenSpec::default(),
        )
    }

    /// Like `open`, with title, linked chat and Claude session chosen by the caller (T10a).
    #[allow(clippy::too_many_arguments)]
    pub fn open_spec(
        self: &Arc<Self>,
        project: &ProjectRef,
        program: TerminalProgram,
        workspace: ChatWorkspace,
        cols: u16,
        rows: u16,
        force: bool,
        sink: Sink,
        spec: OpenSpec,
    ) -> CortexResult<TerminalInfo> {
        self.gate.check()?;
        self.ensure_loaded(&project.id);
        // T14 (R-2): the path comes from the Session, never from the caller. A Session that is gone
        // keeps only its id and title: at the start the terminal goes back to the main folder and
        // says so (`validate_workspace`).
        let workspace = crate::sessions::resolve_workspace(&self.data_dir, &project.id, &workspace)
            .unwrap_or_else(|_| ChatWorkspace {
                session_id: workspace.session_id.clone(),
                path: None,
                title: workspace.title.clone(),
            });
        let path = Self::workspace_path(&workspace, &project.root_path);
        if program.is_agent() && !force {
            if let Some(owner) = self.lock.holder(&path) {
                return Err(CortexError::Conflict(conflict_message(&owner)));
            }
        }
        let record = {
            let inner = self.inner();
            let existing = inner
                .records
                .get(&project.id.to_uppercase())
                .cloned()
                .unwrap_or_default();
            let now = crate::chat::model::now();
            let now = iso_secs::parse(&iso_secs::format(&now)).unwrap_or(now);
            let claude = program == TerminalProgram::Claude;
            let record = TerminalRecord {
                id: crate::chat::model::new_id(),
                project_id: project.id.to_uppercase(),
                title: spec
                    .title
                    .clone()
                    .unwrap_or_else(|| TerminalRecord::default_title(program, &existing)),
                program,
                workspace,
                claude_session_id: claude.then(|| {
                    spec.claude_session_id
                        .clone()
                        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string().to_lowercase())
                }),
                claude_session_used: claude && spec.claude_session_used,
                chat_id: spec.chat_id.clone(),
                stop_reason: None,
                created_at: now,
                last_activity: now,
                permission_mode: None,
                main_folder_write_confirmed: false,
                extra: Default::default(),
            };
            let mut record = record;
            if let Some((profile, model)) = &spec.choice {
                apply_choice(&mut record, profile, model.as_deref(), spec.main_folder_confirmed);
            }
            record
        };
        {
            let mut inner = self.inner();
            inner
                .records
                .entry(project.id.to_uppercase())
                .or_default()
                .push(record.clone());
            if let Some(by) = spec.started_by.clone() {
                inner.starters.insert(record.id.clone(), by);
            }
        }
        self.save(&project.id)?;
        self.changed(&project.id);
        if let Err(e) = self.start(project, &record.id, cols, rows, true, sink) {
            // Not started: no orphan records.
            {
                let mut inner = self.inner();
                inner.runtimes.remove(&record.id);
                inner.pending_notices.remove(&record.id);
                inner.starters.remove(&record.id);
                if let Some(l) = inner.records.get_mut(&project.id.to_uppercase()) {
                    l.retain(|r| r.id != record.id);
                }
            }
            let _ = self.save(&project.id);
            self.changed(&project.id);
            return Err(e);
        }
        self.info(project, &record.id)
    }

    /// Worktree gone (Session discarded, merged, folder deleted): back to the main folder with a
    /// notice in the terminal.
    fn validate_workspace(&self, id: &str) {
        let Some(record) = self.record(id) else {
            return;
        };
        let Some(sid) = record.workspace.session_id.clone() else {
            return;
        };
        // A missing sessions.json = no Sessions: the worktree is not trusted (T14, R-2).
        let ok = match crate::sessions::load_for_check(&self.data_dir) {
            Some(sessions) => {
                let s = sessions.iter().find(|s| s.id.eq_ignore_ascii_case(&sid));
                let path = s
                    .map(|s| s.worktree_path.clone())
                    .or_else(|| record.workspace.path.clone())
                    .unwrap_or_default();
                // T14 (R-2): a record whose path or project does not match its Session (edited
                // file, bug) starts in the Session's worktree, never in the path it claims.
                if let Some(s) = s.filter(|s| {
                    s.project_id.eq_ignore_ascii_case(&record.project_id)
                        && record.workspace.path.as_deref() != Some(s.worktree_path.as_str())
                }) {
                    let fixed = ChatWorkspace {
                        session_id: Some(s.id.clone()),
                        path: Some(s.worktree_path.clone()),
                        title: Some(s.title.clone()),
                    };
                    self.mutate(id, |r| r.workspace = fixed.clone());
                }
                s.is_some_and(|s| {
                    s.status != "completed" && s.project_id.eq_ignore_ascii_case(&record.project_id)
                }) && Path::new(&path).is_dir()
            }
            // sessions.json missing or unreadable: only whether the folder still exists is checked.
            None => record
                .workspace
                .path
                .as_deref()
                .is_some_and(|p| Path::new(p).is_dir()),
        };
        if ok {
            return;
        }
        self.mutate(id, |r| r.workspace = ChatWorkspace::default());
        let title = record.workspace.title.unwrap_or_else(|| "session".into());
        self.inner()
            .pending_notices
            .entry(id.into())
            .or_default()
            .push(format!(
            "The worktree “{title}” no longer exists: the terminal restarts in the main folder."
        ));
    }

    /// Review fix (T24a S1): whether the terminal starts in the area's main folder: it is there, or
    /// its worktree is gone (then `validate_workspace` sends it back there). Same test as
    /// `validate_workspace`, without its side effects.
    pub fn starts_in_main_folder(&self, record: &TerminalRecord) -> bool {
        self.workspace_starts_in_main(&record.project_id, &record.workspace)
    }

    /// T36: [`Self::starts_in_main_folder`] for a workspace not yet in a record.
    pub fn workspace_starts_in_main(&self, project_id: &str, workspace: &ChatWorkspace) -> bool {
        let record = TerminalRecordRef {
            project_id,
            workspace,
        };
        let Some(sid) = &record.workspace.session_id else {
            return true;
        };
        let ok = match crate::sessions::load_for_check(&self.data_dir) {
            Some(sessions) => sessions
                .iter()
                .find(|s| s.id.eq_ignore_ascii_case(sid))
                .is_some_and(|s| {
                    s.status != "completed"
                        && s.project_id.eq_ignore_ascii_case(&record.project_id)
                        && Path::new(&s.worktree_path).is_dir()
                }),
            None => record
                .workspace
                .path
                .as_deref()
                .is_some_and(|p| Path::new(p).is_dir()),
        };
        !ok
    }

    fn base_env(&self) -> BTreeMap<String, String> {
        self.config
            .base_env
            .clone()
            .unwrap_or_else(|| std::env::vars().collect())
    }

    fn fail(&self, id: &str, program: TerminalProgram, path: &str, message: String) -> CortexError {
        let mut inner = self.inner();
        inner.starters.remove(id);
        inner.generation += 1;
        let generation = inner.generation;
        inner.runtimes.insert(
            id.into(),
            Runtime::new(
                RunState::Failed(message.clone()),
                program,
                path.into(),
                generation,
            ),
        );
        CortexError::NotAvailable(message)
    }

    /// Starts the terminal's (stopped) process in its workspace.
    pub fn start(
        self: &Arc<Self>,
        project: &ProjectRef,
        id: &str,
        cols: u16,
        rows: u16,
        force: bool,
        sink: Sink,
    ) -> CortexResult<()> {
        self.start_with(project, id, cols, rows, force, sink, None)
    }

    /// `start`; `retry` (T29b, M2) is the token of the resume fallback's retry: only that start takes
    /// the pending retry, and only once it reaches the spawn. Any other start that gets this far
    /// cancels it (yours wins).
    #[allow(clippy::too_many_arguments)]
    fn start_with(
        self: &Arc<Self>,
        project: &ProjectRef,
        id: &str,
        cols: u16,
        rows: u16,
        force: bool,
        sink: Sink,
        retry: Option<u64>,
    ) -> CortexResult<()> {
        // T29a: whether this start is the resume fallback's retry.
        let retrying = match retry {
            Some(token) => match self.inner().retrying.get(id) {
                Some(r) if r.token == token => Some(r.clone()),
                _ => {
                    return Err(CortexError::NotAvailable(
                        "The resume fallback was cancelled.".into(),
                    ))
                }
            },
            None => None,
        };
        if self.record(id).is_none() {
            return Err(CortexError::NotFound("Terminal not found.".into()));
        }
        {
            let mut inner = self.inner();
            if Self::status_in(&inner, id).is_live() || !inner.starting.insert(id.into()) {
                return Err(CortexError::NotAvailable(
                    "The terminal is already running.".into(),
                ));
            }
            if retry.is_none() {
                // Your start: a pending retry is dropped (the record already names its id).
                inner.retrying.remove(id);
            }
        }
        let _starting = Starting(self, id.into());
        self.validate_workspace(id);
        // T29b (L3): the hooks of a stretch whose exit was never handled (Cortex quit or crashed)
        // are followed once before their file is removed.
        self.follow_leftover_hooks(id);
        let record = self
            .record(id)
            .ok_or_else(|| CortexError::NotFound("Terminal not found.".into()))?;
        let path = Self::workspace_path(&record.workspace, &project.root_path);
        if !Path::new(&path).is_dir() {
            return Err(self.fail(
                id,
                record.program,
                &path,
                format!("The working folder does not exist: {path}"),
            ));
        }
        // T10a: the cap on live agent terminals (before taking anything).
        if record.program.is_agent() {
            self.make_room(id)?;
        }
        // T10a: the Claude session has a single live owner (chat or terminal).
        let claude_sid = (record.program == TerminalProgram::Claude)
            .then(|| record.claude_session_id.clone())
            .flatten();
        // T29a: `--resume <latest>` that fails at start is retried once with the previous id.
        let fallback = match (retrying, record.claude_launch()) {
            _ if record.program != TerminalProgram::Claude => None,
            (Some(r), _) => Some(Fallback::Retry {
                latest: r.latest,
                history: r.history,
            }),
            (None, ClaudeLaunch::Resume(latest)) => record
                .claude_session_history()
                .into_iter()
                .find(|p| !p.eq_ignore_ascii_case(&latest))
                .map(|previous| Fallback::Try { latest, previous }),
            _ => None,
        };
        let mut owner = None;
        if let (Some(sid), Some(reg)) = (&claude_sid, self.owners()) {
            match reg.claim(
                sid,
                SessionOwner::terminal(id, &record.title, record.chat_id.as_deref()),
            ) {
                Ok(g) => owner = Some(g),
                Err(o) => {
                    return Err(CortexError::SessionBusy(format!(
                        "The Claude session is already open in {}.",
                        o.description()
                    )))
                }
            }
        }
        // Lock: an agent takes the folder; busy → confirmation (with `force` it starts anyway).
        let mut guard = None;
        if record.program.is_agent() {
            match self
                .lock
                .acquire(&path, LockOwner::terminal(id, &record.title))
            {
                Ok(g) => guard = Some(g),
                Err(owner) if !force => {
                    return Err(CortexError::Conflict(conflict_message(&owner)))
                }
                Err(_) => {}
            }
        }
        let base = self.base_env();
        let settings = self.settings();
        let shell = command::shell_path(&settings.shell_path, &base);
        let (mut provider, mut exe, mut search_path) = (None, None, None);
        if let Some(kind) = record.program.agent_kind() {
            self.agents.ensure_detected();
            match self.agents.terminal_executable(kind) {
                Ok((p, e, s)) => {
                    provider = Some(p);
                    exe = Some(e);
                    search_path = Some(s);
                }
                Err(m) => return Err(self.fail(id, record.program, &path, m)),
            }
        }
        // T10a: Claude hooks with `--settings` and the linked chat's arguments. T10b: in the same
        // file Claude's theme (`light-ansi` / `dark-ansi`) according to Cortex's variant.
        let mut claude_extra = Vec::new();
        let mut turns = None;
        // T36: a Claude user profile is its settings file, passed alone; a missing one starts in Read.
        let mut user_settings: Option<PathBuf> = None;
        let mut record = record;
        if record.program == TerminalProgram::Claude && record.chat_id.is_none() {
            if let Some(name) = record.user_profile() {
                let file = brains::claude_config_dir(&base)
                    .and_then(|d| brains::claude_profile_file(&d, &name));
                if file.is_none() {
                    self.push_notice(
                        id,
                        format!("Profile “{name}” not found: Claude Code starts in Read."),
                    );
                    if let Some(p) = self.mutate(id, |r| {
                        r.set_user_profile(None);
                        r.permission_mode = Some(ChatMode::ReadOnly);
                    }) {
                        self.changed(&p);
                    }
                    record = self.record(id).unwrap_or(record);
                }
                user_settings = file;
            }
        }
        if record.program == TerminalProgram::Claude {
            // T24a: exactly one explicit `--permission-mode`, right after the session flag, so
            // Claude never falls back to the user's own default (which may be `auto`). T36: except Full
            // (the user's own settings decide, as in Terminal.app; I25 for Full only).
            let mode = self.claude_mode(&record);
            if record.permission_mode == Some(ChatMode::Full)
                && mode != ChatMode::Full
                && record.chat_id.is_none()
            {
                self.push_notice(
                    id,
                    format!(
                        "Mode Full → {}: {}.",
                        mode.short_label(),
                        crate::chat::store::DOWNGRADE_FULL_AREA
                    ),
                );
                user_settings = None;
            }
            // Review fix (T36 H1): the user's file goes only with Full (a revoke or a mode change drops it).
            if mode != ChatMode::Full {
                user_settings = None;
            }
            if record.permission_mode != Some(mode) || (mode != ChatMode::Full && record.user_profile().is_some()) {
                if let Some(p) = self.mutate(id, |r| {
                    r.permission_mode = Some(mode);
                    if mode != ChatMode::Full {
                        r.set_user_profile(None);
                    }
                }) {
                    self.changed(&p);
                }
            }
            // T33: Full (a bound Full chat only) forces no mode: the user's settings decide, as
            // in a terminal `claude` (an explicit per-chat choice, I25).
            if let Some(pm) = mode.permission_mode() {
                claude_extra.push("--permission-mode".to_string());
                claude_extra.push(pm.to_string());
            }
            // Review fix (S2, round 2 M4): the tab's mode carries the chat's own rules for that mode,
            // from the same source (`chat::runner::tool_arguments`, with the bound chat's permissions
            // and MCP servers): its deny list in every mode (Read and Plan: no writing tool and no
            // Bash unless the chat grants it; Edit: never on the folder's `.git`), and in Read its
            // tool set too (Read, Glob, Grep: the chat's Read). Nothing is pre-approved
            // (`--allowedTools`): in a terminal Claude asks (T10a). Plan and Edit keep Claude's own
            // tool set, which the TUI needs (plan approval, to-dos).
            let (perms, known) = match (&record.chat_id, self.lifecycle()) {
                (Some(_), Some(l)) => l.chat_tools(&record, &path).unwrap_or_default(),
                _ => Default::default(),
            };
            claude_extra.extend(terminal_tool_arguments(mode, &perms, &known));
            let theme = claude_theme::for_terminal(
                &self.data_dir,
                settings.claude_theme_colors,
                &self.config.compat,
                &self.appearance(),
            );
            let what = hooks::ClaudeSettings {
                hooks: claude_sid.is_some() && self.config.compat.hooks,
                theme: theme.as_ref().map(|t| t.theme.clone()),
            };
            if let Some(file) = &user_settings {
                // T36: exactly the user's file (one `--settings`): Cortex's hooks and theme file stay out.
                claude_extra.push("--settings".to_string());
                claude_extra.push(file.to_string_lossy().into_owned());
                self.push_notice(
                    id,
                    format!(
                        "Profile “{}”: Claude Code uses your settings file; Cortex's session tracking and theme are off in this terminal.",
                        record.user_profile().unwrap_or_default()
                    ),
                );
            } else if !what.is_empty() {
                let t = hooks::turns_path(&self.data_dir, id);
                if what.hooks {
                    let _ = std::fs::remove_file(&t);
                }
                match hooks::write_claude_settings(&self.data_dir, id, &what) {
                    Ok(file) => {
                        claude_extra.push("--settings".to_string());
                        claude_extra.push(file.to_string_lossy().into_owned());
                        if what.hooks {
                            turns = Some(t);
                        }
                    }
                    Err(e) => eprintln!("cortex: terminal --settings file not written: {e}"),
                }
            }
            if let Some(t) = theme {
                claude_extra.extend(t.extra_args);
            }
        }
        if record.program == TerminalProgram::Claude && record.chat_id.is_some() {
            if let Some(l) = self.lifecycle() {
                claude_extra.extend(l.claude_args(&record));
            }
        }
        // T36: the model picked for a plain terminal (a chat's terminal takes the chat's).
        if record.program == TerminalProgram::Claude && record.chat_id.is_none() {
            if let Some(m) = record.model() {
                claude_extra.extend(["--model".to_string(), m]);
            }
        }
        // T36: a Codex profile from `config.toml`, by name; a missing one starts with Codex's defaults.
        if record.program == TerminalProgram::Codex {
            if let Some(name) = record.user_profile() {
                let known = brains::codex_home(&base)
                    .map(|h| brains::codex_profiles(&h))
                    .unwrap_or_default();
                if known.contains(&name) {
                    claude_extra.extend(["--profile".to_string(), name]);
                } else {
                    self.push_notice(
                        id,
                        format!("Codex profile “{name}” is not in config.toml: Codex starts with its defaults."),
                    );
                    if let Some(p) = self.mutate(id, |r| r.set_user_profile(None)) {
                        self.changed(&p);
                    }
                }
            }
        }
        let locale = command::system_default_locale(&base);
        let renderer = *self
            .claude_renderer
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let cmd = command::build(BuildInput {
            program: record.program,
            working_directory: &path,
            shell: &shell,
            provider: provider.as_ref(),
            executable_path: exe.as_deref(),
            search_path: search_path.as_deref(),
            claude: record.claude_launch(),
            claude_extra,
            claude_renderer: renderer,
            base_environment: &base,
            default_locale: &locale,
            app_version: &self.config.app_version,
        })
        .map_err(|e| self.fail(id, record.program, &path, e.to_string()))?;
        let mut cmd = cmd;
        // T10b: OSC 133 marks in the Shell (never in agents), without touching the user's files.
        if record.program == TerminalProgram::Shell && settings.shell_marks {
            shell_integration::apply(&mut cmd, &self.data_dir);
        }

        let notices = self.inner().pending_notices.remove(id).unwrap_or_default();
        for n in notices {
            sink(notice_bytes(&n));
        }
        let generation = {
            let mut inner = self.inner();
            inner.generation += 1;
            inner.generation
        };
        let weak = Arc::downgrade(self);
        let tid = id.to_string();
        let data_sink = Arc::clone(&sink);
        let on_event: crate::pty::OnEvent = Arc::new(move |e| {
            let Some(store) = weak.upgrade() else {
                return;
            };
            store.pty_event(&tid, generation, e, &data_sink);
        });
        let mut opts = self.config.pty;
        if !record.program.is_agent() {
            opts.silence = None;
        }
        // The runtime registers before the spawn: a program that exits at once already finds its
        // state (and the lock) and its exit is not lost.
        {
            let mut rt = Runtime::new(RunState::Running, record.program, path.clone(), generation);
            rt.lock = guard;
            rt.sink = Some(sink);
            rt.owner = owner;
            rt.turns = turns;
            rt.session_id = claude_sid.clone();
            rt.launch_session = claude_sid.clone().map(|s| (s, record.claude_session_used));
            rt.session_ids = claude_sid.iter().cloned().collect();
            rt.relaunch = fallback.is_some().then(|| Relaunch {
                project: project.clone(),
                cols,
                rows,
                force,
            });
            rt.chat_follow_pending = matches!(fallback, Some(Fallback::Retry { .. }));
            rt.fallback = fallback;
            self.inner().runtimes.insert(id.into(), rt);
        }
        match PtyProcess::spawn(&cmd, cols, rows, opts, on_event) {
            Ok(p) => {
                if let Some(token) = retry {
                    // T29b (M2): the retry reached the spawn; its fallback is in the runtime now.
                    let mut inner = self.inner();
                    if inner.retrying.get(id).is_some_and(|r| r.token == token) {
                        inner.retrying.remove(id);
                    }
                }
                let p = Arc::new(p);
                // T12: who opened it counts for this first start only (shells included).
                let starter = self.inner().starters.remove(id);
                let orphan = {
                    let mut inner = self.inner();
                    let gone = !inner.records.values().any(|l| l.iter().any(|r| r.id == id));
                    let closing = inner.closing.contains(id);
                    match inner.runtimes.get_mut(id) {
                        Some(rt) if rt.generation == generation => {
                            if matches!(rt.state, RunState::Running) {
                                rt.process = Some(Arc::clone(&p));
                            }
                            gone || closing
                        }
                        _ => true,
                    }
                };
                if orphan {
                    // Closed while starting: the process is not left without an owner.
                    let interval = self.config.termination_interval;
                    std::thread::spawn(move || {
                        p.terminate(
                            &[
                                crate::platform::process::SIGHUP,
                                crate::platform::process::SIGTERM,
                                crate::platform::process::SIGKILL,
                            ],
                            interval,
                        )
                    });
                } else if record.program.is_agent() {
                    let (by, name) = starter.unwrap_or((Starter::User, None));
                    if let Some(hub) = self.hub() {
                        let weak = Arc::downgrade(self);
                        let tid = id.to_string();
                        let workdir = match record.workspace.session_id {
                            Some(_) => Workdir::of_workspace(&record.workspace, &path),
                            None => Workdir::project(&path),
                        };
                        hub.start_item(
                            RunningItem::new(
                                RunningKind::Terminal,
                                id,
                                Some(&project.id),
                                &running_title(record.program.label(), &record.title),
                                by,
                            )
                            .with_name(name)
                            .with_workdir(Some(workdir)),
                            Arc::new(move || {
                                if let Some(s) = weak.upgrade() {
                                    s.interrupt(&tid);
                                }
                            }),
                        );
                    }
                }
            }
            Err(m) => return Err(self.fail(id, record.program, &path, m)),
        }
        self.mutate(id, |r| {
            r.last_activity = now_secs();
            r.stop_reason = None;
        });
        if record.program.is_agent() {
            self.wake_idle();
        }
        if record.program == TerminalProgram::Claude {
            if let (Some(l), Some(r)) = (self.lifecycle(), self.record(id)) {
                l.started(&r);
            }
        }
        Ok(())
    }

    /// PTY events of a process (generation) of this terminal.
    fn pty_event(self: &Arc<Self>, id: &str, generation: u64, e: PtyEvent, sink: &Sink) {
        match e {
            PtyEvent::Data(bytes) => {
                let current = match self.inner().runtimes.get_mut(id) {
                    Some(rt) if rt.generation == generation => {
                        rt.last_output = SystemTime::now();
                        if rt.fallback.is_some() && rt.start_output.len() < START_OUTPUT_MAX {
                            let room = START_OUTPUT_MAX - rt.start_output.len();
                            rt.start_output
                                .extend_from_slice(&bytes[..bytes.len().min(room)]);
                        }
                        true
                    }
                    _ => false,
                };
                if !current {
                    return; // an earlier process (or already replaced)
                }
                self.handle_activity(id, generation, Event::Output);
                sink(bytes);
            }
            PtyEvent::Bell => {
                if self
                    .handle_activity(id, generation, Event::Bell)
                    .raise_attention
                {
                    self.raise_attention(id, true);
                    self.activity(id, "bell");
                }
            }
            PtyEvent::Silence => {
                if self
                    .handle_activity(id, generation, Event::SilenceElapsed)
                    .raise_attention
                {
                    self.raise_attention(id, false);
                    self.activity(id, "silence8s");
                }
                self.check_hooks(id);
            }
            PtyEvent::Exited { code, .. } => {
                let (closing, project, reason, paused_minutes, program, fallback, early, follow) = {
                    let mut inner = self.inner();
                    let Some(rt) = inner.runtimes.get_mut(id) else {
                        return;
                    };
                    if rt.generation != generation {
                        return;
                    }
                    if let (Some(r), Some((cols, rows))) = (
                        rt.relaunch.as_mut(),
                        rt.process.as_ref().and_then(|p| p.size()),
                    ) {
                        (r.cols, r.rows) = (cols, rows);
                    }
                    rt.state = RunState::Exited(code);
                    rt.activity
                        .handle(Event::Exited, rt.program.is_agent(), false);
                    rt.lock = None; // releases the write lock
                    rt.owner = None; // and the Claude session (T10a)
                    rt.process = None;
                    rt.sink = None;
                    let reason = rt.stop_request.take().unwrap_or(StopReason::Exited);
                    let paused_minutes = rt.paused_minutes;
                    let program = rt.program;
                    // T29a: «failed at start»: it exited by itself, with an error, at once. T29b:
                    // narrowed below (no `SessionStart` in this launch's turns file and, for the
                    // first try, «No conversation found» in its output).
                    let early = reason == StopReason::Exited
                        && code.is_some_and(|c| c != 0)
                        && rt.started_at.elapsed().unwrap_or_default()
                            < self.config.resume_failure_window;
                    let early =
                        early.then(|| (rt.turns.clone(), std::mem::take(&mut rt.start_output)));
                    let fallback = rt.fallback.take();
                    let relaunch = rt.relaunch.take();
                    let follow = std::mem::take(&mut rt.chat_follow_pending);
                    let project = inner
                        .records
                        .iter()
                        .find(|(_, l)| l.iter().any(|r| r.id == id))
                        .map(|(p, _)| p.clone());
                    let closing = inner.closing.remove(id) || project.is_none();
                    let fallback = fallback.zip(relaunch).filter(|_| !closing);
                    (
                        closing,
                        project,
                        reason,
                        paused_minutes,
                        program,
                        fallback,
                        early,
                        follow,
                    )
                };
                let fallback = fallback.filter(|(f, _)| match &early {
                    Some((turns, output)) => {
                        let started = turns.as_ref().is_some_and(|p| {
                            hooks::read_events(p)
                                .iter()
                                .any(|e| e.kind == HookKind::SessionStart)
                        });
                        !started
                            && match f {
                                Fallback::Try { .. } => says_conversation_missing(output),
                                // The retry failing at start for any reason: back to the latest.
                                Fallback::Retry { .. } => true,
                            }
                    }
                    None => false,
                });
                let message = match (reason, code) {
                    (StopReason::Idle, _) => "Paused: idle for too long · Reopen".to_string(),
                    (StopReason::Limit, _) => "Paused: too many agents open · Reopen".to_string(),
                    (_, Some(c)) => format!("Process ended (code {c})"),
                    (_, None) => "Process ended (signal)".into(),
                };
                sink(notice_bytes(&message));
                // T29a: once more before the turns file is removed (the hooks of the last moments).
                let session_ids = self.follow_hooks_on_exit(id, generation);
                let record = self.record(id);
                // T29b (H1): a retry that did not fail at start is proven: the bound chat follows it
                // now if no hook line did it before.
                if follow && fallback.is_none() && !closing {
                    if let (Some(l), Some(r)) = (self.lifecycle(), &record) {
                        l.session_followed(r);
                    }
                }
                if let Some(hub) = self.hub() {
                    match (&record, reason.is_pause() && !closing) {
                        (Some(r), true) => hub.terminal_paused(&r.project_id, id, &r.title),
                        _ => hub.terminal_resumed(id),
                    }
                    hub.ended(RunningKind::Terminal, id);
                }
                if closing {
                    self.finalize_close(id);
                } else {
                    self.mutate(id, |r| {
                        r.last_activity = now_secs();
                        // T11: «restart» for shells too (they were live when Cortex closed).
                        r.stop_reason =
                            (program.is_agent() || reason == StopReason::Restart).then_some(reason);
                    });
                }
                if program == TerminalProgram::Claude {
                    if let (Some(l), Some(r)) = (self.lifecycle(), &record) {
                        l.exited(r, reason, &session_ids);
                    }
                }
                let retry =
                    fallback.and_then(|(f, relaunch)| self.resume_fallback(id, f, relaunch, sink));
                if reason.is_pause() && !closing {
                    let cb = self.on_paused.lock().ok().and_then(|g| g.clone());
                    if let (Some(cb), Some(r)) = (cb, &record) {
                        cb(&PausedNotice {
                            terminal_id: id.into(),
                            project_id: r.project_id.clone(),
                            title: r.title.clone(),
                            reason,
                            idle_minutes: paused_minutes,
                        });
                    }
                }
                self.activity(id, "exited");
                if let Some(p) = project {
                    self.changed(&p);
                }
                if let Some((r, token)) = retry {
                    let store = Arc::clone(self);
                    let tid = id.to_string();
                    let sink = Arc::clone(sink);
                    std::thread::spawn(move || {
                        // The launch that failed may exit before its own `start` has returned:
                        // wait for it (bounded), or this start would be refused as «running».
                        let deadline = std::time::Instant::now() + Duration::from_secs(5);
                        while store.inner().starting.contains(&tid)
                            && std::time::Instant::now() < deadline
                        {
                            std::thread::sleep(Duration::from_millis(10));
                        }
                        let started = store.start_with(
                            &r.project,
                            &tid,
                            r.cols,
                            r.rows,
                            r.force,
                            Arc::clone(&sink),
                            Some(token),
                        );
                        if let Err(e) = started {
                            eprintln!(
                                "cortex: terminal {tid}: the resume fallback did not start: {e}"
                            );
                            // T29b (M2): unless a start of yours took over, the record goes back to
                            // the latest conversation and the tab says why.
                            let mine = {
                                let mut inner = store.inner();
                                match inner.retrying.get(&tid) {
                                    Some(p) if p.token == token => inner.retrying.remove(&tid),
                                    _ => None,
                                }
                            };
                            if let Some(p) = mine {
                                store.resume_failed(&tid, p.latest, p.history, &sink);
                            }
                        }
                    });
                }
            }
        }
    }

    /// T29a, spec §0.2: the launch resuming the latest conversation failed at start. `Try`: the record
    /// moves to the previous id and the caller starts it again (returned, with the retry's token).
    /// `Retry` failed too: the record goes back to the latest id and its history, and the tab says
    /// why; nothing restarts.
    ///
    /// T29b (H1): on `Try` the latest id stays first in the history (`[latest] + (history −
    /// previous)`, at most five), so a later Reopen can still reach it; the bound chat does not move
    /// here, only once the retry is proven alive.
    fn resume_fallback(
        &self,
        id: &str,
        f: Fallback,
        relaunch: Relaunch,
        sink: &Sink,
    ) -> Option<(Relaunch, u64)> {
        match f {
            Fallback::Try { latest, previous } => {
                let history: Vec<String> = self.record(id)?.claude_session_history();
                let latest = latest.to_lowercase();
                let mut rest: Vec<String> = vec![latest.clone()];
                rest.extend(
                    history
                        .iter()
                        .filter(|h| {
                            !h.eq_ignore_ascii_case(&previous) && !h.eq_ignore_ascii_case(&latest)
                        })
                        .cloned(),
                );
                self.mutate(id, |r| {
                    r.claude_session_id = Some(previous.to_lowercase());
                    r.set_claude_session_history(rest);
                });
                let token = {
                    let mut inner = self.inner();
                    inner.generation += 1;
                    let token = inner.generation;
                    inner.retrying.insert(
                        id.into(),
                        Retrying {
                            token,
                            latest: latest.clone(),
                            history,
                        },
                    );
                    token
                };
                eprintln!(
                    "cortex: terminal {id}: --resume {latest} failed at start, resuming {previous}"
                );
                sink(notice_bytes(
                    "Could not resume the latest conversation: resuming the previous one.",
                ));
                if let Some(p) = self.record(id).map(|r| r.project_id) {
                    self.changed(&p);
                }
                Some((relaunch, token))
            }
            Fallback::Retry { latest, history } => {
                self.resume_failed(id, latest, history, sink);
                None
            }
        }
    }

    /// T29a: neither the latest conversation nor the previous one could be resumed (the retry failed
    /// at start, or, T29b M2, could not even start): the record goes back to the latest id and its
    /// history, and the tab says why.
    fn resume_failed(&self, id: &str, latest: String, history: Vec<String>, sink: &Sink) {
        self.mutate(id, |r| {
            r.claude_session_id = Some(latest.clone());
            r.set_claude_session_history(history);
            r.stop_reason = Some(StopReason::ResumeFailed);
        });
        eprintln!("cortex: terminal {id}: neither the latest conversation ({latest}) nor the previous one could be resumed");
        sink(notice_bytes(
            "Could not resume the latest conversation, nor the previous one · Reopen to try again",
        ));
        if let Some(p) = self.record(id).map(|r| r.project_id) {
            self.changed(&p);
        }
    }

    /// Applies an event to the activity. What is on screen is said by the UI (`set_focus`): a
    /// terminal you are looking at does not create Attentions. Resolved ones are resolved here.
    fn handle_activity(&self, id: &str, generation: u64, event: Event) -> Effects {
        let hub = self.hub();
        let focused = hub.as_ref().is_some_and(|h| h.terminal_focused(id));
        let fx = {
            let mut inner = self.inner();
            let Some(rt) = inner.runtimes.get_mut(id) else {
                return Effects::default();
            };
            if rt.generation != generation || !matches!(rt.state, RunState::Running) {
                return Effects::default();
            }
            rt.activity.handle(event, rt.program.is_agent(), focused)
        };
        if fx.resolve_attention {
            if let Some(h) = &hub {
                h.terminal_resumed(id);
            }
        }
        fx
    }

    /// «… is waiting for you»: one Attention per terminal (deduplication is in the list).
    fn raise_attention(&self, id: &str, bell: bool) {
        let (Some(hub), Some(r)) = (self.hub(), self.record(id)) else {
            return;
        };
        hub.terminal_waiting(&r.project_id, id, &r.title, r.program.label(), bell);
    }

    /// The terminal is on screen, with the window in front: like coming back to look at it in Swift.
    pub fn shown(&self, id: &str) {
        let generation = self.inner().runtimes.get(id).map(|r| r.generation);
        match generation {
            Some(g) => {
                self.handle_activity(id, g, Event::Shown);
            }
            None => {
                if let Some(h) = self.hub() {
                    h.terminal_resumed(id);
                }
            }
        }
    }

    /// «Stop» from «Running»: terminates the process, the terminal stays (it can be reopened).
    pub fn interrupt(&self, id: &str) {
        self.request_stop(id, StopReason::User, 0);
    }

    /// Marks why it is being closed and closes it gracefully (Claude: two Ctrl+C, then the signals).
    /// False if nothing was live or another close was already in progress.
    fn request_stop(&self, id: &str, reason: StopReason, minutes: u64) -> bool {
        {
            let mut inner = self.inner();
            let Some(rt) = inner.runtimes.get_mut(id) else {
                return false;
            };
            if !matches!(rt.state, RunState::Running) || rt.process.is_none() {
                return false;
            }
            if rt.stop_request.is_some() && reason.is_pause() {
                return false;
            }
            rt.stop_request = Some(reason);
            rt.paused_minutes = minutes;
        }
        self.terminate(id);
        true
    }

    /// «Back to chat»: gentle close, then waits for the exit (owner and lock free).
    pub fn stop_and_wait(&self, id: &str) -> bool {
        let process = self.process(id);
        self.request_stop(id, StopReason::User, 0);
        let limit = self.config.termination_interval * 3 + self.config.claude_grace;
        let ok = match process {
            Some(p) => p.wait_exit(limit + Duration::from_secs(3)),
            None => true,
        };
        // The exit is delivered after the last byte: wait until it has been handled.
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline && self.is_running(id) {
            std::thread::sleep(Duration::from_millis(10));
        }
        ok && !self.is_running(id)
    }

    /// T10a: prepares a stopped Claude terminal to resume the chat's session. T29b (M5): when the id
    /// changes, the replaced one goes first in the history (if it was used), as when the terminal
    /// follows a session, so the resume fallback never skips it.
    pub fn relink(&self, id: &str, chat_id: &str, session_id: &str, used: bool) {
        if let Some(p) = self.mutate(id, |r| {
            r.chat_id = Some(chat_id.to_uppercase());
            if r.claude_session_id.is_some() {
                let keep_old = r.claude_session_used;
                r.follow_session_keeping(session_id, keep_old);
            }
            r.claude_session_id = Some(session_id.trim().to_lowercase());
            r.claude_session_used = used;
        }) {
            let _ = self.save(&p);
            self.changed(&p);
        }
    }

    /// T36: a stopped terminal leaves its chat (the header's switch to another brain or a user profile). The chat
    /// keeps its conversation; a Claude terminal gets a new one, so the two never share a session.
    pub fn unlink_chat(&self, id: &str) {
        if let Some(p) = self.mutate(id, |r| {
            r.chat_id = None;
            if r.claude_session_id.is_some() {
                r.claude_session_id = Some(uuid::Uuid::new_v4().to_string().to_lowercase());
                r.claude_session_used = false;
            }
        }) {
            let _ = self.save(&p);
            self.changed(&p);
        }
    }

    /// T10a: the terminal started from scratch has become a chat.
    pub fn link_chat(&self, id: &str, chat_id: &str) {
        if let Some(p) = self.mutate(id, |r| r.chat_id = Some(chat_id.to_uppercase())) {
            let _ = self.save(&p);
            self.changed(&p);
        }
    }

    /// T24a: Settings › Chat's default mode (`agents.json` `chat.defaultMode`); missing or unreadable
    /// → Read. No default can yield `auto` or `bypassPermissions`: `ChatMode` has neither.
    pub fn default_claude_mode(&self) -> ChatMode {
        crate::app_settings::chat_prefs_from(&self.agents.chat_settings()).0
    }

    /// T24a: the mode a Claude terminal starts in: the bound chat's (the source of truth), then the
    /// terminal's own, then Settings › Chat's default.
    ///
    /// Review fix (S1), the chat's rule: a writing mode in the main folder (or a lost worktree) needs
    /// a confirmation. A bound chat in the main folder already passed it (`ChatStore::set_mode`); a
    /// chat's worktree Edit, the terminal's own mode or the Settings default without a confirmation on
    /// this tab start as Read when the terminal starts in the main folder.
    pub fn claude_mode(&self, record: &TerminalRecord) -> ChatMode {
        let chat = match (&record.chat_id, self.lifecycle()) {
            (Some(_), Some(l)) => l.chat_mode(record),
            _ => None,
        };
        let (mode, confirmed) = match chat {
            // T33: a Full chat's confirmation is the area's (`main_ok`), never the tab's.
            Some((ChatMode::Full, main_ok)) => (ChatMode::Full, main_ok),
            Some((m, main_ok)) => (m, main_ok || record.main_folder_write_confirmed),
            None => (
                record
                    .permission_mode
                    .unwrap_or_else(|| self.default_claude_mode()),
                record.main_folder_write_confirmed,
            ),
        };
        // T36 (supersedes T33's «Full only through a bound chat»): a plain terminal's Full (the user's choice,
        // the default of a terminal the user opens, or a user profile) needs the area's confirmation in the main
        // folder, the one chats use; without it the terminal starts in Read.
        if mode == ChatMode::Full && chat.is_none() {
            // Review fix (T36 M1): a record bound to a chat that no longer opens is not a plain terminal: its
            // Full was the chat's (perhaps a bot's), so it starts in Read.
            if record.chat_id.is_some() {
                return ChatMode::ReadOnly;
            }
            let ok = !self.starts_in_main_folder(record)
                || crate::chat::full_mode::confirmed(&self.data_dir, &record.project_id);
            return if ok { ChatMode::Full } else { ChatMode::ReadOnly };
        }
        if mode.writes() && !confirmed && self.starts_in_main_folder(record) {
            return ChatMode::ReadOnly;
        }
        mode
    }

    /// T24a: the mode of a Claude terminal's next start (the caller restarts it). Review fix (S1):
    /// `main_folder_write_confirmed` is the tab's confirmation, kept only with a writing mode.
    pub fn set_permission_mode(
        &self,
        id: &str,
        mode: ChatMode,
        main_folder_write_confirmed: bool,
    ) -> CortexResult<()> {
        self.gate.check()?;
        let record = self
            .record(id)
            .ok_or_else(|| CortexError::NotFound("Terminal not found.".into()))?;
        if record.program != TerminalProgram::Claude {
            return Err(CortexError::NotAvailable(
                "Only a Claude Code terminal has a permission mode.".into(),
            ));
        }
        if let Some(p) = self.mutate(id, |r| {
            r.permission_mode = Some(mode);
            r.main_folder_write_confirmed = mode.writes() && main_folder_write_confirmed;
            // T36: a built-in mode replaces a user profile.
            r.set_user_profile(None);
        }) {
            self.changed(&p);
        }
        Ok(())
    }

    /// T36: the brains of the picker, with their state, profiles and models, and the area's default. Detection
    /// is what has run so far (`None` before: counted as ready); the user profiles come from this store's
    /// environment (the tests give a fixture HOME).
    pub fn brains(&self, project_id: &str) -> brains::TerminalBrains {
        let env = self.base_env();
        let list = brains::brains(&env, &brains::bundled_probe(), |p| {
            p.agent_kind().and_then(|k| {
                self.agents.detection(k).map(|d| {
                    matches!(d, crate::agents::detect::Detection::Available { .. })
                })
            })
        });
        brains::TerminalBrains {
            brains: list,
            area_default: brains::area_default(&self.data_dir, project_id),
        }
    }

    /// T36: one line printed in the terminal at its next start.
    pub(crate) fn push_notice(&self, id: &str, text: String) {
        self.inner()
            .pending_notices
            .entry(id.into())
            .or_default()
            .push(text);
    }

    /// T36: the main-folder rules of a user's choice. Full-class (Full or a Claude user profile) needs the area's
    /// confirmation once (`chat-full-mode.json`, as chats: `confirm` records it); Edit needs the tab's.
    pub(crate) fn check_choice(
        &self,
        project_id: &str,
        main: bool,
        program: TerminalProgram,
        profile: &Profile,
        confirm: bool,
    ) -> CortexResult<()> {
        if program != TerminalProgram::Claude || !main {
            return Ok(());
        }
        match profile {
            Profile::Mode(ChatMode::Full) | Profile::User(_) => {
                if !crate::chat::full_mode::confirmed(&self.data_dir, project_id) {
                    if !confirm {
                        return Err(CortexError::Conflict(
                            crate::chat::store::FULL_MAIN_FOLDER_CONFIRM.into(),
                        ));
                    }
                    crate::chat::full_mode::confirm(&self.data_dir, project_id)?;
                }
            }
            Profile::Mode(ChatMode::Edit) if !confirm => {
                return Err(CortexError::Conflict(MAIN_FOLDER_WRITE_CONFIRM.into()))
            }
            _ => {}
        }
        Ok(())
    }

    /// T36: «+ New terminal» and the empty state: the user's brain, profile and model (`None`: the area's
    /// remembered one for that brain, else the brain's default: Full for Claude Code). The area remembers it.
    #[allow(clippy::too_many_arguments)]
    pub fn open_user(
        self: &Arc<Self>,
        project: &ProjectRef,
        program: TerminalProgram,
        workspace: ChatWorkspace,
        profile: Option<&str>,
        model: Option<&str>,
        confirm: bool,
        cols: u16,
        rows: u16,
        force: bool,
        sink: Sink,
    ) -> CortexResult<TerminalInfo> {
        self.gate.check()?;
        let (profile, model) =
            brains::resolve_choice(&self.data_dir, &project.id, program, profile, model)?;
        let ws = crate::sessions::resolve_workspace(&self.data_dir, &project.id, &workspace)
            .unwrap_or_else(|_| workspace.clone());
        let main = self.workspace_starts_in_main(&project.id, &ws);
        self.check_choice(&project.id, main, program, &profile, confirm)?;
        let remembered = brains::AreaDefault {
            program,
            profile: Some(profile.id()),
            model: model.clone(),
        };
        let info = self.open_spec(
            project,
            program,
            workspace,
            cols,
            rows,
            force,
            sink,
            OpenSpec {
                choice: Some((profile, model)),
                main_folder_confirmed: confirm,
                ..OpenSpec::default()
            },
        )?;
        if let Err(e) = brains::remember(&self.data_dir, &project.id, &remembered) {
            eprintln!("cortex: {} not written: {e}", brains::DEFAULTS_FILE);
        }
        Ok(info)
    }

    /// T36: the header's switch of a plain terminal (not bound to a chat): another brain, profile or model.
    /// The terminal restarts in the same tab with one line: Claude Code to Claude Code resumes (`--resume`),
    /// any other switch starts a new conversation. The area remembers the choice.
    #[allow(clippy::too_many_arguments)]
    pub fn switch(
        self: &Arc<Self>,
        project: &ProjectRef,
        id: &str,
        program: TerminalProgram,
        profile: Option<&str>,
        model: Option<&str>,
        confirm: bool,
        cols: u16,
        rows: u16,
        sink: Sink,
    ) -> CortexResult<TerminalInfo> {
        self.gate.check()?;
        let record = self
            .record(id)
            .filter(|r| r.project_id.eq_ignore_ascii_case(&project.id))
            .ok_or_else(|| CortexError::NotFound("Terminal not found.".into()))?;
        if record.chat_id.is_some() {
            return Err(CortexError::NotAvailable(BOUND_SWITCH.into()));
        }
        let (profile, model) =
            brains::resolve_choice(&self.data_dir, &project.id, program, profile, model)?;
        self.check_choice(
            &project.id,
            self.starts_in_main_folder(&record),
            program,
            &profile,
            confirm,
        )?;
        // The old process goes first, so its exit is handled with the record it ran.
        if self.is_running(id) {
            self.request_stop(id, StopReason::User, 0);
            let limit = self.config.termination_interval * 2 + self.config.claude_grace;
            self.wait_exit(id, limit + Duration::from_secs(3));
        }
        let old = record.program;
        let existing = self.records(&project.id);
        let p = self.mutate(id, |r| {
            if r.program != program {
                let default_old = r.title == old.label()
                    || r.title.starts_with(&format!("{} ", old.label()));
                r.program = program;
                if default_old {
                    let others: Vec<TerminalRecord> =
                        existing.iter().filter(|x| x.id != r.id).cloned().collect();
                    r.title = TerminalRecord::default_title(program, &others);
                }
                if program == TerminalProgram::Claude && r.claude_session_id.is_none() {
                    r.claude_session_id = Some(uuid::Uuid::new_v4().to_string().to_lowercase());
                    r.claude_session_used = false;
                }
            }
            apply_choice(r, &profile, model.as_deref(), confirm);
        });
        if let Some(p) = &p {
            let _ = self.save(p);
            self.changed(p);
        }
        let updated = self
            .record(id)
            .ok_or_else(|| CortexError::NotFound("Terminal not found.".into()))?;
        let what = brains::profiles(program, &self.base_env())
            .into_iter()
            .find(|x| x.id == profile.id())
            .map(|x| x.label)
            .unwrap_or_else(|| profile.id());
        let model_part = model.as_deref().map(|m| format!(" · {m}")).unwrap_or_default();
        let resumes = program == TerminalProgram::Claude
            && matches!(updated.claude_launch(), super::model::ClaudeLaunch::Resume(_));
        let tail = if resumes {
            "the conversation resumes"
        } else {
            "a new conversation"
        };
        self.push_notice(
            id,
            format!("Switched to {} · {what}{model_part}: {tail}.", program.label()),
        );
        let info = self.reopen(project, id, cols, rows, false, sink)?;
        let remembered = brains::AreaDefault {
            program,
            profile: Some(profile.id()),
            model,
        };
        if let Err(e) = brains::remember(&self.data_dir, &project.id, &remembered) {
            eprintln!("cortex: {} not written: {e}", brains::DEFAULTS_FILE);
        }
        Ok(info)
    }

    /// T10a: all the known terminals (to find the one linked to a chat).
    pub fn records(&self, project_id: &str) -> Vec<TerminalRecord> {
        self.ensure_loaded(project_id);
        self.inner()
            .records
            .get(&project_id.to_uppercase())
            .cloned()
            .unwrap_or_default()
    }

    /* ---------- T10a: cap and pause for inactivity ---------- */

    /// Live agent terminals (excluding those already closing).
    pub fn live_agents(&self) -> usize {
        self.inner()
            .runtimes
            .values()
            .filter(|r| r.live_agent() && r.stop_request.is_none())
            .count()
    }

    /// Before starting agent `id`: if the cap is full, pauses the idlest among those silent for at
    /// least `limit_quiet` and not visible; if they are all working, `agentLimit`.
    fn make_room(&self, id: &str) -> CortexResult<()> {
        let max = self.settings().max_live_agents.max(1) as usize;
        let focused = self.hub().and_then(|h| h.focus().terminal_id);
        let now = SystemTime::now();
        let (live, victim) = {
            let inner = self.inner();
            let live: Vec<(String, SystemTime)> = inner
                .runtimes
                .iter()
                .filter(|(tid, r)| tid.as_str() != id && r.live_agent() && r.stop_request.is_none())
                .map(|(tid, r)| (tid.clone(), r.last_output.max(r.last_input)))
                .collect();
            if live.len() < max {
                return Ok(());
            }
            let victim = inner
                .runtimes
                .iter()
                .filter(|(tid, r)| {
                    tid.as_str() != id
                        && r.live_agent()
                        && r.stop_request.is_none()
                        && focused.as_deref() != Some(tid.as_str())
                        && now
                            .duration_since(r.last_output)
                            .is_ok_and(|d| d >= self.config.limit_quiet)
                        && !Self::working(r)
                })
                .min_by_key(|(_, r)| r.last_output.max(r.last_input))
                .map(|(tid, r)| (tid.clone(), r.last_output.max(r.last_input)));
            (live, victim)
        };
        match victim {
            Some((tid, since)) => {
                let minutes = self.minutes_since(since);
                self.request_stop(&tid, StopReason::Limit, minutes);
                Ok(())
            }
            None => {
                let names: Vec<String> = live
                    .iter()
                    .filter_map(|(tid, _)| self.record(tid).map(|r| format!("«{}»", r.title)))
                    .collect();
                Err(CortexError::AgentLimit(format!(
                    "There are already {} live agents out of {max}, and all are working: {}. Stop one of them, then try again.",
                    live.len(),
                    names.join(", ")
                )))
            }
        }
    }

    fn minutes_since(&self, since: SystemTime) -> u64 {
        let unit = self.config.idle_minute.as_millis().max(1);
        let elapsed = SystemTime::now()
            .duration_since(since)
            .unwrap_or_default()
            .as_millis();
        (elapsed / unit) as u64
    }

    /// Claude is working according to the hooks (`UserPromptSubmit` without a `Stop` after it).
    fn working(rt: &Runtime) -> bool {
        matches!(rt.hook_state.last, Some((HookKind::UserPromptSubmit, _)))
    }

    /// Re-reads the turns file if it grew: last event and permission requests.
    /// A new request becomes an Attention. T29a: Claude's live session is followed first.
    /// T29b (L2): everything is tied to the generation read here; a newer process on the same
    /// turns file (the fallback's retry) is never touched by this check.
    fn check_hooks(&self, id: &str) {
        // T29b (M4): a live session whose claim was skipped is claimed as soon as it is free.
        self.reclaim(id);
        let (path, launch, len, generation) = {
            let inner = self.inner();
            let Some(rt) = inner.runtimes.get(id) else {
                return;
            };
            match (&rt.turns, &rt.launch_session) {
                (Some(p), Some(l)) if matches!(rt.state, RunState::Running) => {
                    (p.clone(), l.clone(), rt.hook_state.len, rt.generation)
                }
                _ => return,
            }
        };
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if size == len {
            return;
        }
        let events = hooks::read_events(&path);
        let Some(trail) = self.follow_session(id, generation, &events, &launch) else {
            return;
        };
        let mine: Vec<&hooks::HookEvent> = hooks::of_sessions(&events, &trail.ids).collect();
        // `SessionStart` only names the session: the pause logic looks at the others, as before.
        let last = Self::last_for_pause(&mine);
        let permissions = mine
            .iter()
            .filter(|e| e.kind == HookKind::PermissionPrompt)
            .count();
        let prompts = mine
            .iter()
            .filter(|e| e.kind == HookKind::UserPromptSubmit)
            .count();
        let submitted = {
            let mut inner = self.inner();
            match inner.runtimes.get_mut(id) {
                Some(rt) if rt.generation == generation && prompts > rt.hook_state.prompts_seen => {
                    rt.hook_state.prompts_seen = prompts;
                    true
                }
                _ => false,
            }
        };
        if submitted {
            // T10b: for the fallback of the marks on your messages (lines «❯ » in the view).
            self.activity(id, "promptSubmitted");
        }
        let raise = {
            let mut inner = self.inner();
            let Some(rt) = inner.runtimes.get_mut(id) else {
                return;
            };
            if rt.generation != generation {
                return;
            }
            rt.hook_state.len = size;
            rt.hook_state.last = last;
            rt.hook_state.permissions = permissions;
            let raise = permissions > rt.hook_state.permissions_seen;
            rt.hook_state.permissions_seen = permissions;
            raise
        };
        if raise {
            if let (Some(hub), Some(r)) = (self.hub(), self.record(id)) {
                if !hub.terminal_focused(id) {
                    hub.terminal_permission(&r.project_id, id, &r.title);
                }
                self.activity(id, "permission");
            }
        }
    }

    /// The event the pause logic looks at: the last one that is not a `SessionStart` (which only
    /// names the session; T29a «pause logic unchanged»).
    fn last_for_pause(events: &[&hooks::HookEvent]) -> Option<(HookKind, SystemTime)> {
        events
            .iter()
            .rev()
            .find(|e| e.kind != HookKind::SessionStart)
            .map(|e| {
                let at = e.at.map(SystemTime::from).unwrap_or_else(SystemTime::now);
                (e.kind, at)
            })
    }

    /// T29b (M4): a running Claude terminal without its session's claim (it was skipped, spec §0.4,
    /// because someone else had it) takes it once it is free. Never two owners.
    fn reclaim(&self, id: &str) {
        let (sid, generation) = {
            let inner = self.inner();
            let Some(rt) = inner.runtimes.get(id) else {
                return;
            };
            match (&rt.session_id, &rt.turns) {
                (Some(s), Some(_))
                    if rt.owner.is_none()
                        && rt.process.is_some()
                        && matches!(rt.state, RunState::Running) =>
                {
                    (s.clone(), rt.generation)
                }
                _ => return,
            }
        };
        let (Some(reg), Some(r)) = (self.owners(), self.record(id)) else {
            return;
        };
        if reg.owner(&sid).is_some() {
            return;
        }
        if let Ok(g) = reg.claim(
            &sid,
            SessionOwner::terminal(id, &r.title, r.chat_id.as_deref()),
        ) {
            self.keep_claim(id, generation, &sid, g);
        }
    }

    /// A claim taken outside the store's lock is kept only if the process is still the same, still
    /// running, still in that session and without a claim; otherwise it is dropped (released).
    fn keep_claim(&self, id: &str, generation: u64, sid: &str, g: OwnerGuard) {
        let stale = {
            let mut inner = self.inner();
            match inner.runtimes.get_mut(id) {
                Some(rt)
                    if rt.generation == generation
                        && matches!(rt.state, RunState::Running)
                        && rt.owner.is_none()
                        && rt
                            .session_id
                            .as_deref()
                            .is_some_and(|s| s.eq_ignore_ascii_case(sid)) =>
                {
                    rt.owner = Some(g);
                    None
                }
                _ => Some(g),
            }
        };
        drop(stale);
    }

    /// T29a: follows Claude's live session through this process's hooks. The runtime's id (and the
    /// owner claim) moves at once; the record's resume target only when the new conversation has
    /// content (spec §0.1), saved at once with the old id in the history (T29b L1: only if it had
    /// content); a bound chat follows it. A new id already owned by another chat or terminal is
    /// followed anyway: the claim is skipped and logged (spec §0.4).
    ///
    /// T29b (L2): `None`, and nothing touched, when `generation` is no longer the terminal's process.
    fn follow_session(
        &self,
        id: &str,
        generation: u64,
        events: &[hooks::HookEvent],
        launch: &(String, bool),
    ) -> Option<hooks::SessionTrail> {
        let trail = hooks::session_trail(events, &launch.0, launch.1);
        let (claim, old_owner, chat_follow) = {
            let mut inner = self.inner();
            let rt = inner.runtimes.get_mut(id)?;
            if rt.generation != generation {
                return None;
            }
            rt.session_ids = trail.ids.clone();
            let moved = rt
                .session_id
                .as_deref()
                .is_none_or(|s| !s.eq_ignore_ascii_case(&trail.live));
            if moved {
                rt.session_id = Some(trail.live.clone());
            }
            let claim = moved && matches!(rt.state, RunState::Running);
            // T29b (H1): the fallback's retry fired `SessionStart` or had content, so it is alive:
            // the chat follows.
            let chat_follow = rt.chat_follow_pending
                && events
                    .iter()
                    .any(|e| e.kind == HookKind::SessionStart || e.is_content());
            if chat_follow {
                rt.chat_follow_pending = false;
            }
            (
                claim,
                if claim { rt.owner.take() } else { None },
                chat_follow,
            )
        };
        // The process left that session: it is free again (outside the store's lock).
        drop(old_owner);
        if claim {
            if let (Some(reg), Some(r)) = (self.owners(), self.record(id)) {
                match reg.claim(
                    &trail.live,
                    SessionOwner::terminal(id, &r.title, r.chat_id.as_deref()),
                ) {
                    Ok(g) => self.keep_claim(id, generation, &trail.live, g),
                    Err(o) => eprintln!(
                        "cortex: terminal {id} follows the Claude session {}, already open in {}: not claimed",
                        trail.live,
                        o.description()
                    ),
                }
            }
        }
        let current = |s: &Self| {
            s.inner()
                .runtimes
                .get(id)
                .is_some_and(|rt| rt.generation == generation)
        };
        let target_moved = self.record(id).is_some_and(|r| {
            r.claude_session_id
                .as_deref()
                .is_some_and(|c| !c.eq_ignore_ascii_case(&trail.target))
        });
        let mut followed = false;
        if target_moved && current(self) {
            if let Some(p) = self.mutate(id, |r| {
                let keep_old = r
                    .claude_session_id
                    .as_deref()
                    .is_none_or(|c| trail.has_content(c) || !trail.knows(c));
                followed = r.follow_session_keeping(&trail.target, keep_old);
            }) {
                self.changed(&p);
            }
        }
        if followed || chat_follow {
            if let (Some(l), Some(r)) = (self.lifecycle(), self.record(id)) {
                l.session_followed(&r);
            }
        }
        Some(trail)
    }

    /// T29a: the last follow, when the process has exited (before its turns file is removed).
    /// Returns every session the process had (empty without hooks).
    fn follow_hooks_on_exit(&self, id: &str, generation: u64) -> Vec<String> {
        let (path, launch) = {
            let inner = self.inner();
            let Some(rt) = inner.runtimes.get(id) else {
                return vec![];
            };
            match (&rt.turns, &rt.launch_session) {
                (Some(p), Some(l)) if rt.generation == generation => (p.clone(), l.clone()),
                _ => return rt.session_ids.clone(),
            }
        };
        let events = hooks::read_events(&path);
        self.follow_session(id, generation, &events, &launch)
            .map(|t| t.ids)
            .unwrap_or_default()
    }

    /// T29b (L3): a turns file left by a stretch whose exit was never handled (Cortex quit or crashed
    /// within the last poll) is followed once, from the record's id, before the next start removes
    /// it. A normal exit already removed it (or followed it).
    fn follow_leftover_hooks(&self, id: &str) {
        let Some(record) = self.record(id) else {
            return;
        };
        let Some(sid) = record
            .claude_session_id
            .clone()
            .filter(|_| record.program == TerminalProgram::Claude && self.config.compat.hooks)
        else {
            return;
        };
        let events = hooks::read_events(&hooks::turns_path(&self.data_dir, id));
        if events.is_empty() {
            return;
        }
        let trail = hooks::session_trail(&events, &sid, record.claude_session_used);
        if trail.target.eq_ignore_ascii_case(&sid) {
            return;
        }
        let mut followed = false;
        if let Some(p) = self.mutate(id, |r| {
            let keep_old = trail.has_content(&sid);
            followed = r.follow_session_keeping(&trail.target, keep_old);
        }) {
            self.changed(&p);
        }
        if followed {
            eprintln!(
                "cortex: terminal {id}: the hooks left by its last stretch moved it to {}",
                trail.target
            );
            if let (Some(l), Some(r)) = (self.lifecycle(), self.record(id)) {
                l.session_followed(&r);
            }
        }
    }

    /// Wakes the pause timer (new agent, settings, focus); starts it if needed.
    pub fn wake_idle(self: &Arc<Self>) {
        let mut tx = self.idle_tx.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = tx.as_ref() {
            if t.send(()).is_ok() {
                return;
            }
        }
        let (sender, receiver) = std::sync::mpsc::channel::<()>();
        *tx = Some(sender);
        let weak = Arc::downgrade(self);
        std::thread::Builder::new()
            .name("cortex-idle".into())
            .spawn(move || loop {
                let wait = match weak.upgrade() {
                    Some(store) => store.idle_tick(),
                    None => return,
                };
                match receiver.recv_timeout(wait) {
                    Ok(()) | Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            })
            .ok();
    }

    /// A timer round: pauses whoever has been waiting for you for N «minutes» and says when to come back.
    fn idle_tick(&self) -> Duration {
        const IDLE_LONG: Duration = Duration::from_secs(3600);
        let ids: Vec<String> = {
            let inner = self.inner();
            inner
                .runtimes
                .iter()
                .filter(|(_, r)| r.live_agent() && r.stop_request.is_none())
                .map(|(id, _)| id.clone())
                .collect()
        };
        let mut next = IDLE_LONG;
        let poll =
            (self.config.idle_minute / 2).clamp(Duration::from_millis(100), Duration::from_secs(2));
        for id in &ids {
            self.check_hooks(id);
        }
        let minutes = self.settings().agent_idle_minutes;
        if minutes == 0 {
            // «never»: only the hooks' permissions are looked at.
            return if ids.is_empty() { IDLE_LONG } else { poll };
        }
        let limit = self.config.idle_minute * minutes;
        let focused = self.hub().and_then(|h| h.focus().terminal_id);
        let now = SystemTime::now();
        for id in ids {
            let since = {
                let inner = self.inner();
                let Some(rt) = inner.runtimes.get(&id) else {
                    continue;
                };
                if rt.turns.is_some() {
                    next = next.min(poll);
                }
                match rt.hook_state.last {
                    // Working: it never pauses, even if silent.
                    Some((HookKind::UserPromptSubmit, _)) => None,
                    Some((_, at)) => Some(at.max(rt.last_input)),
                    None => Some(rt.started_at.max(rt.last_output).max(rt.last_input)),
                }
            };
            let Some(since) = since else {
                next = next.min(poll);
                continue;
            };
            if focused.as_deref() == Some(id.as_str()) {
                next = next.min(limit.max(poll));
                continue;
            }
            let elapsed = now.duration_since(since).unwrap_or_default();
            if elapsed >= limit {
                self.request_stop(&id, StopReason::Idle, self.minutes_since(since));
            } else {
                next = next.min(limit - elapsed + Duration::from_millis(20));
            }
        }
        next
    }

    /* ---------- Input, griglia ---------- */

    pub fn write(&self, id: &str, data: &[u8]) -> CortexResult<()> {
        let (process, program, generation) = {
            let inner = self.inner();
            let rt = inner
                .runtimes
                .get(id)
                .filter(|r| matches!(r.state, RunState::Running))
                .ok_or_else(|| CortexError::NotAvailable("The terminal is not running.".into()))?;
            (rt.process.clone(), rt.program, rt.generation)
        };
        if let Some(rt) = self.inner().runtimes.get_mut(id) {
            rt.last_input = SystemTime::now();
        }
        if let Some(p) = process {
            p.write(data);
        }
        self.handle_activity(id, generation, Event::UserInput);
        // Claude: from the first send the session exists, «Reopen» resumes it with --resume.
        // ⇧Enter (ESC CR) is a newline in the prompt: not a send.
        let submit = data
            .iter()
            .enumerate()
            .any(|(i, b)| *b == b'\r' && (i == 0 || data[i - 1] != 0x1b));
        if program == TerminalProgram::Claude && submit {
            let used = self.record(id).map(|r| r.claude_session_used);
            if used == Some(false) {
                self.mutate(id, |r| {
                    r.claude_session_used = r.claude_session_id.is_some();
                    r.last_activity = now_secs();
                });
                if let (Some(l), Some(r)) = (self.lifecycle(), self.record(id)) {
                    if r.claude_session_used {
                        l.first_submit(&r);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) -> CortexResult<()> {
        let process = self
            .inner()
            .runtimes
            .get(id)
            .and_then(|r| r.process.clone());
        match process {
            Some(p) => p.resize(cols, rows).map_err(CortexError::Io),
            None => Ok(()),
        }
    }

    pub fn process(&self, id: &str) -> Option<Arc<PtyProcess>> {
        self.inner()
            .runtimes
            .get(id)
            .and_then(|r| r.process.clone())
    }

    /* ---------- Chiusura, riavvio ---------- */

    /// Terminates the live process: for Claude first two Ctrl+C and a wait (bot spec §12.3), then
    /// SIGHUP, SIGTERM and SIGKILL at intervals.
    fn terminate(&self, id: &str) {
        let (process, program) = {
            let inner = self.inner();
            match inner.runtimes.get(id) {
                Some(rt) => (rt.process.clone(), rt.program),
                None => (None, TerminalProgram::Shell),
            }
        };
        let Some(p) = process else {
            return;
        };
        let interval = self.config.termination_interval;
        let grace = self.config.claude_grace;
        std::thread::spawn(move || {
            if program == TerminalProgram::Claude && !grace.is_zero() {
                p.write(b"\x03");
                std::thread::sleep(Duration::from_millis(100));
                p.write(b"\x03");
                if p.wait_exit(grace) {
                    return;
                }
            }
            p.terminate(
                &[
                    crate::platform::process::SIGHUP,
                    crate::platform::process::SIGTERM,
                    crate::platform::process::SIGKILL,
                ],
                interval,
            );
        });
    }

    /// Closes the terminal (after the UI's confirmation if the process is live): the record
    /// disappears when the process exits.
    pub fn close(&self, id: &str) -> CortexResult<()> {
        if self.record(id).is_none() {
            return Err(CortexError::NotFound("Terminal not found.".into()));
        }
        // State and `closing` under the same lock as the exit: either the exit sees it, or it already exited.
        let running = {
            let mut inner = self.inner();
            let live = inner
                .runtimes
                .get(id)
                .is_some_and(|r| matches!(r.state, RunState::Running));
            if live {
                inner.closing.insert(id.into());
                if let Some(rt) = inner.runtimes.get_mut(id) {
                    rt.stop_request.get_or_insert(StopReason::User);
                }
            }
            live
        };
        if running {
            self.terminate(id);
        } else {
            // Even if starting: without a record, the newborn process is terminated.
            self.finalize_close(id);
        }
        Ok(())
    }

    fn finalize_close(&self, id: &str) {
        let project = {
            let mut inner = self.inner();
            inner.closing.remove(id);
            inner.pending_notices.remove(id);
            inner.runtimes.remove(id);
            let pid = inner
                .records
                .iter()
                .find(|(_, l)| l.iter().any(|r| r.id == id))
                .map(|(p, _)| p.clone());
            if let Some(p) = &pid {
                if let Some(l) = inner.records.get_mut(p) {
                    l.retain(|r| r.id != id);
                }
            }
            pid
        };
        if let Some(h) = self.hub() {
            h.terminal_resumed(id);
            h.ended(RunningKind::Terminal, id);
        }
        if let Some(p) = project {
            let _ = self.save(&p);
            self.changed(&p);
        }
    }

    /// Waits for the process to exit (at once if not running).
    pub fn wait_exit(&self, id: &str, timeout: Duration) -> bool {
        match self.process(id) {
            Some(p) => p.wait_exit(timeout),
            None => true,
        }
    }

    /// «Reopen»: terminates the live process, waits, then starts a new one (Claude resumes).
    pub fn reopen(
        self: &Arc<Self>,
        project: &ProjectRef,
        id: &str,
        cols: u16,
        rows: u16,
        force: bool,
        sink: Sink,
    ) -> CortexResult<TerminalInfo> {
        self.gate.check()?;
        if self.is_running(id) {
            self.request_stop(id, StopReason::User, 0);
            let limit = self.config.termination_interval * 2 + self.config.claude_grace;
            self.wait_exit(id, limit + Duration::from_secs(3));
        }
        self.start(project, id, cols, rows, force, sink)?;
        self.info(project, id)
    }

    /* ---------- T11: resume ---------- */

    /// Before closing the app: the live terminals become «paused · restart» (`stopReason:
    /// "restart"`, written to disk at once, before the signals) and their exit confirms it.
    /// Returns `(project, terminal)` of the live ones, most recent first.
    pub fn mark_restart_all(&self) -> Vec<(String, String)> {
        let live: Vec<(String, String, crate::chat::model::Date)> = {
            let mut inner = self.inner();
            let ids: Vec<String> = inner
                .runtimes
                .iter()
                .filter(|(id, r)| {
                    matches!(r.state, RunState::Running)
                        && r.process.is_some()
                        && !inner.closing.contains(id.as_str())
                })
                .map(|(id, _)| id.clone())
                .collect();
            for id in &ids {
                if let Some(rt) = inner.runtimes.get_mut(id) {
                    rt.stop_request = Some(StopReason::Restart);
                }
            }
            let mut out = vec![];
            for (pid, list) in inner.records.iter_mut() {
                for r in list.iter_mut().filter(|r| ids.contains(&r.id)) {
                    r.stop_reason = Some(StopReason::Restart);
                    out.push((pid.clone(), r.id.clone(), r.last_activity));
                }
            }
            out
        };
        let mut projects: Vec<&String> = live.iter().map(|(p, _, _)| p).collect();
        projects.sort();
        projects.dedup();
        for p in projects {
            let _ = self.save(p);
        }
        let mut live = live;
        live.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
        live.into_iter().map(|(p, id, _)| (p, id)).collect()
    }

    /// A project's stopped «paused · restart» terminals (to keep them in the live list until
    /// someone reopens them).
    pub fn restart_pending(&self, project_id: &str) -> Vec<String> {
        self.ensure_loaded(project_id);
        let inner = self.inner();
        inner
            .records
            .get(&project_id.to_uppercase())
            .map(|l| {
                l.iter()
                    .filter(|r| {
                        r.stop_reason == Some(StopReason::Restart)
                            && !Self::status_in(&inner, &r.id).is_live()
                    })
                    .map(|r| r.id.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// «Reopen the terminals that were live»: among `candidates` (the project's `liveTerminals`
    /// list), those still stopped, most recent first; agents up to T10a's cap counting those already
    /// live, shells always. Starts nothing: the view does, with its grid.
    pub fn live_resume_plan(&self, project_id: &str, candidates: &[String]) -> Vec<String> {
        self.ensure_loaded(project_id);
        let max = self.settings().max_live_agents.max(1) as usize;
        let mut room = max.saturating_sub(self.live_agents());
        let mut list: Vec<TerminalRecord> = {
            let inner = self.inner();
            inner
                .records
                .get(&project_id.to_uppercase())
                .map(|l| {
                    l.iter()
                        .filter(|r| {
                            candidates.iter().any(|c| c.eq_ignore_ascii_case(&r.id))
                                && !Self::status_in(&inner, &r.id).is_live()
                                && !inner.starting.contains(&r.id)
                        })
                        .cloned()
                        .collect()
                })
                .unwrap_or_default()
        };
        list.sort_by(|a, b| {
            b.last_activity
                .cmp(&a.last_activity)
                .then_with(|| a.id.cmp(&b.id))
        });
        let mut out = vec![];
        for r in list {
            if r.program.is_agent() {
                if room == 0 {
                    continue;
                }
                room -= 1;
            }
            out.push(r.id);
        }
        out
    }

    /// On app exit: closes all the processes and waits at most `limit`.
    pub fn terminate_all(&self, limit: Duration) {
        let live: Vec<(String, Arc<PtyProcess>)> = {
            let inner = self.inner();
            inner
                .runtimes
                .iter()
                .filter_map(|(id, r)| r.process.clone().map(|p| (id.clone(), p)))
                .collect()
        };
        for (id, _) in &live {
            self.terminate(id);
        }
        let deadline = std::time::Instant::now() + limit;
        for (_, p) in live {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if !p.wait_exit(left) {
                p.kill_now(); // expired: no orphan processes after the app exits
            }
        }
    }
}

fn now_secs() -> crate::chat::model::Date {
    let n = crate::chat::model::now();
    iso_secs::parse(&iso_secs::format(&n)).unwrap_or(n)
}

/// T12: the title in «Running»: the terminal title, then the program only when it says more
/// («Claude Code», not «Claude Code · Claude Code»; «T10 review · Claude Code»).
pub fn running_title(program: &str, title: &str) -> String {
    let t = title.trim();
    if t.is_empty() || t.eq_ignore_ascii_case(program) {
        program.to_string()
    } else if t.to_lowercase().starts_with(&program.to_lowercase()) {
        // Default titles like «Claude Code 2» already name the program.
        t.to_string()
    } else {
        format!("{t} · {program}")
    }
}
