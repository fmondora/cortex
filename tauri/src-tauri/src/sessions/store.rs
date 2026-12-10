//! Sessions per project (port of `SessionStore.swift`): `sessions.json` (version 2), agents in the
//! worktrees with logs to file and to the Channel, diff, Approve (merge `--no-ff`) and Discard. A
//! working agent holds the worktree's write lock (`sessione <id>`). No polling.

use super::agent_process::{self, AgentProcess, Outcome};
use super::diff::{self, SessionDiff};
use super::git::Git;
use super::model::*;
use super::worktree::{self, ServiceError};
use crate::agents::{AgentKind, AgentStore};
use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use crate::hub::Hub;
use crate::json_io;
use crate::lock::{EditLock, LockGuard, LockOwner};
use crate::running::{RunningItem, RunningKind, Starter, Workdir};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const FAILURE_LINES: usize = 12;
/// Log returned to whoever attaches (tail).
pub const LIVE_LIMIT: usize = 256 * 1024;

/// Event of a Session's log on the Channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum SessionLogEvent {
    /// Log text (Cortex's lines included), whole UTF-8.
    Log { text: String },
    /// The agent exited: the updated Session.
    Finished { session: Box<SessionView> },
}

pub type LogSink = Arc<dyn Fn(SessionLogEvent) + Send + Sync>;
pub type OnChanged = Arc<dyn Fn(&str) + Send + Sync>;

/// A Session for IPC: the Swift record plus the in-memory state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    pub session: WorktreeSession,
    pub agent_running: bool,
    /// Git operation in progress (merge, discard): the buttons are disabled.
    pub busy: bool,
    /// The worktree is gone.
    pub missing_worktree: bool,
    /// Last lines of the log if the agent is in error.
    pub failure_lines: Vec<String>,
    /// «3 files · +12 −4» (last computed diff), `null` if not computed yet.
    pub diff_text: Option<String>,
}

/// Outcome of «Approve».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApproveResult {
    pub session: SessionView,
    pub merge_commit: String,
    /// Merge succeeded but cleanup incomplete.
    pub warning: Option<String>,
}

#[derive(Clone)]
pub struct SessionsConfig {
    pub git: Git,
    pub kill_timeout: Duration,
    pub drain: Duration,
}

impl Default for SessionsConfig {
    fn default() -> Self {
        SessionsConfig {
            git: Git::default(),
            kill_timeout: Duration::from_secs(5),
            drain: Duration::from_secs(2),
        }
    }
}

struct Running {
    process: AgentProcess,
    _lock: Option<LockGuard>,
}

#[derive(Default)]
struct Inner {
    sessions: Vec<WorktreeSession>,
    running: HashMap<String, Running>,
    busy: HashSet<String>,
    diffs: HashMap<String, String>,
    failure: HashMap<String, Vec<String>>,
    /// Who listens to a Session's log (only one: the last pane that attached).
    sinks: HashMap<String, LogSink>,
    /// Log of the current turn already delivered (and the file's length before the turn): whoever
    /// attaches later receives this plus what follows, with no gaps or duplicates.
    live: HashMap<String, (u64, String)>,
    /// Agents just exited: the diff is being recomputed.
    exiting: HashSet<String>,
    /// Repositories with a merge or a discard in progress (one at a time per repository).
    repo_busy: HashSet<String>,
    /// `sessions.json` of a newer version: never overwritten.
    newer_file: bool,
    /// T12: who started the Session (in memory: `sessions.json` keeps Swift's format).
    origin: HashMap<String, Starter>,
    /// T12: Sessions whose first agent turn has not started yet (it carries `origin`; follow-ups
    /// and retries are yours).
    first_launch: HashSet<String>,
    /// T14 (R-5): the worktree lock of each pipeline run in progress (released when the run ends).
    pipeline_locks: HashMap<String, LockGuard>,
}

pub struct SessionStore {
    data_dir: PathBuf,
    gate: Arc<WriteGate>,
    agents: Arc<AgentStore>,
    lock: Arc<EditLock>,
    config: SessionsConfig,
    inner: Mutex<Inner>,
    exited: std::sync::Condvar,
    pub warning: Mutex<Option<String>>,
    on_changed: Mutex<Option<OnChanged>>,
    /// Attentions and «Running» (T3).
    hub: Mutex<Option<Arc<Hub>>>,
    /// T18b: the granted MCP servers of a Session's agent.
    mcp: Mutex<Option<Arc<dyn SessionMcpHook>>>,
}

/// T18b: what a Session's agent gets from the MCP registry.
pub trait SessionMcpHook: Send + Sync {
    /// Can choices be recorded now (checked before the worktree is created)?
    fn writable(&self) -> CortexResult<()> {
        Ok(())
    }
    /// The choices made at start (recorded before the first turn).
    fn record(
        &self,
        session_id: &str,
        choices: &[crate::mcp_registry::scope::McpChoice],
    ) -> CortexResult<()>;
    /// The servers of a turn (empty = the agent starts as before T18b).
    fn turn(&self, session_id: &str, project_id: &str) -> crate::mcp_registry::scope::TurnMcp;
}

/// T18b: Claude Code's extra arguments for a Session turn's granted servers (inline `--mcp-config`,
/// no `--strict-mcp-config`: the servers Claude Code already loads stay); values only in the
/// environment.
pub fn apply_session_mcp(
    cmd: &mut crate::agents::store::AgentCommand,
    t: &crate::mcp_registry::scope::TurnMcp,
) {
    if t.is_empty() {
        return;
    }
    cmd.arguments.push("--mcp-config".into());
    cmd.arguments.push(t.config_text());
    if !t.allowed.is_empty() {
        cmd.arguments.push("--allowedTools".into());
        cmd.arguments.push(t.allowed.join(" "));
    }
    if !t.disallowed.is_empty() {
        cmd.arguments.push("--disallowedTools".into());
        cmd.arguments.push(t.disallowed.join(" "));
    }
    for (k, v) in t.env() {
        cmd.environment.insert(k.clone(), v.clone());
    }
}

/// Bytes `[from, to)` of the log as text (start aligned to the next character).
fn read_range(path: &str, from: u64, to: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else {
        return String::new();
    };
    if to <= from || f.seek(SeekFrom::Start(from)).is_err() {
        return String::new();
    }
    let mut buf = vec![0u8; (to - from) as usize];
    let n = f.read(&mut buf).unwrap_or(0);
    buf.truncate(n);
    let skip = if from > 0 {
        buf.iter()
            .take(4)
            .take_while(|b| (**b & 0xC0) == 0x80)
            .count()
    } else {
        0
    };
    String::from_utf8_lossy(&buf[skip..]).into_owned()
}

fn svc(e: ServiceError) -> CortexError {
    match e {
        ServiceError::Git(m) => CortexError::Io(m),
        other => CortexError::Conflict(other.to_string()),
    }
}

/// Title from the prompt: first line, at most 60 characters.
pub fn title_from_prompt(prompt: &str) -> String {
    let line = prompt
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let mut t: String = line.chars().take(60).collect();
    if line.chars().count() > 60 {
        t = t.trim_end().to_string() + "…";
    }
    t
}

impl SessionStore {
    pub fn new(
        gate: Arc<WriteGate>,
        agents: Arc<AgentStore>,
        lock: Arc<EditLock>,
        config: SessionsConfig,
    ) -> Arc<Self> {
        let store = SessionStore {
            data_dir: gate.path(),
            gate,
            agents,
            lock,
            config,
            inner: Mutex::new(Inner::default()),
            exited: std::sync::Condvar::new(),
            warning: Mutex::new(None),
            on_changed: Mutex::new(None),
            hub: Mutex::new(None),
            mcp: Mutex::new(None),
        };
        store.load();
        Arc::new(store)
    }

    pub fn set_on_changed(&self, f: OnChanged) {
        *self.on_changed.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    pub fn set_mcp_hook(&self, hook: Arc<dyn SessionMcpHook>) {
        *self.mcp.lock().unwrap_or_else(|e| e.into_inner()) = Some(hook);
    }

    fn mcp_hook(&self) -> Option<Arc<dyn SessionMcpHook>> {
        self.mcp.lock().ok().and_then(|g| g.clone())
    }

    pub fn set_hub(&self, hub: Arc<Hub>) {
        *self.hub.lock().unwrap_or_else(|e| e.into_inner()) = Some(hub);
    }

    pub(crate) fn hub(&self) -> Option<Arc<Hub>> {
        self.hub.lock().ok().and_then(|g| g.clone())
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

    pub fn file(&self) -> PathBuf {
        self.data_dir.join(super::SESSIONS_FILE)
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    fn set_warning(&self, w: String) {
        *self.warning.lock().unwrap_or_else(|e| e.into_inner()) = Some(w);
    }

    /// Loads `sessions.json`. Whatever was in progress with an agent was interrupted (agents do not
    /// survive the exit). Newer → neither loaded nor overwritten; unreadable → set aside (only if
    /// writable).
    pub fn load(&self) {
        let path = self.file();
        let Ok(bytes) = std::fs::read(&path) else {
            return;
        };
        let version = serde_json::from_slice::<serde_json::Value>(&bytes)
            .ok()
            .and_then(|v| v.get("version").and_then(|v| v.as_i64()));
        if version.is_some_and(|v| v > super::SESSIONS_VERSION) {
            self.set_warning("sessions.json is from a newer version of Cortex: the sessions were not loaded and the file will not be touched.".into());
            let mut inner = self.inner();
            inner.sessions.clear();
            inner.newer_file = true;
            return;
        }
        match serde_json::from_slice::<SessionsFile>(&bytes) {
            Ok(f) => {
                let mut changed = f.version < super::SESSIONS_VERSION;
                let mut list = f.sessions;
                for s in list.iter_mut() {
                    if s.status == SessionStatus::Running && s.agent.is_some() {
                        s.status = SessionStatus::Interrupted;
                        changed = true;
                    }
                }
                self.inner().sessions = list;
                if changed {
                    let _ = self.persist();
                }
            }
            Err(_) => {
                if self.gate.check().is_ok() {
                    let stamp = chrono::Utc::now().timestamp();
                    let backup = path.with_file_name(format!("sessions.corrupt-{stamp}.json"));
                    let _ = std::fs::rename(&path, &backup);
                    self.set_warning(format!(
                        "sessions.json was not readable and was renamed to {}.",
                        backup.file_name().unwrap_or_default().to_string_lossy()
                    ));
                } else {
                    self.set_warning("sessions.json is not readable.".into());
                }
            }
        }
    }

    pub fn stored_file(&self) -> SessionsFile {
        SessionsFile {
            version: super::SESSIONS_VERSION,
            sessions: self.inner().sessions.clone(),
        }
    }

    /// Come Swift: `.prettyPrinted` + `.sortedKeys` (le barre scritte `\/`).
    fn persist(&self) -> CortexResult<()> {
        self.gate.check()?;
        if self.inner().newer_file {
            return Err(CortexError::ReadOnly(
                "sessions.json is from a newer version of Cortex: Sessions are read-only.".into(),
            ));
        }
        std::fs::create_dir_all(&self.data_dir).map_err(|e| CortexError::io("data folder", &e))?;
        json_io::write_json_atomic(&self.file(), &self.stored_file())
    }

    /* ---------- Query ---------- */

    pub fn session(&self, id: &str) -> Option<WorktreeSession> {
        self.inner().sessions.iter().find(|s| s.id == id).cloned()
    }

    fn view_in(inner: &Inner, s: &WorktreeSession) -> SessionView {
        SessionView {
            agent_running: inner.running.contains_key(&s.id),
            busy: inner.busy.contains(&s.id),
            missing_worktree: s.status != SessionStatus::Completed
                && !Path::new(&s.worktree_path).is_dir(),
            failure_lines: inner.failure.get(&s.id).cloned().unwrap_or_default(),
            diff_text: inner.diffs.get(&s.id).cloned(),
            session: s.clone(),
        }
    }

    pub fn view(&self, id: &str) -> CortexResult<SessionView> {
        let inner = self.inner();
        inner
            .sessions
            .iter()
            .find(|s| s.id == id)
            .map(|s| Self::view_in(&inner, s))
            .ok_or_else(|| CortexError::NotFound("Session not found.".into()))
    }

    /// The project's Sessions, most recent first.
    pub fn list(&self, project_id: &str) -> Vec<SessionView> {
        let pid = project_id.to_uppercase();
        let inner = self.inner();
        let mut list: Vec<SessionView> = inner
            .sessions
            .iter()
            .filter(|s| s.project_id == pid)
            .map(|s| Self::view_in(&inner, s))
            .collect();
        list.sort_by_key(|a| std::cmp::Reverse(a.session.created_at));
        list
    }

    /// T12: who started the Session in this app run (`None` = unknown: before a restart).
    pub fn origin(&self, id: &str) -> Option<Starter> {
        self.inner().origin.get(id).cloned()
    }

    pub fn is_agent_running(&self, id: &str) -> bool {
        self.inner().running.contains_key(id)
    }

    /// T20b: a repo-declared check is about to run in the Session's worktree. Like an agent (T14
    /// R-4/R-5), it holds the worktree's lock for its whole run: refused while the agent works, a git
    /// operation or a pipeline run is in progress, or a chat or terminal holds the folder; meanwhile
    /// no agent starts there and Approve/Discard wait. Returns the worktree and the guard, plus the
    /// agents' `PATH` for the check's process.
    pub fn hold_for_check(
        &self,
        id: &str,
        run_id: &str,
        check: &str,
    ) -> CortexResult<(String, LockGuard, Option<String>)> {
        let s = {
            let inner = self.inner();
            let s = inner
                .sessions
                .iter()
                .find(|s| s.id.eq_ignore_ascii_case(id))
                .cloned()
                .ok_or_else(|| CortexError::NotFound("Session not found.".into()))?;
            if inner.running.contains_key(&s.id) {
                return Err(CortexError::Conflict(
                    "The Session's agent is working in the worktree: run the check when it has finished."
                        .into(),
                ));
            }
            if inner.busy.contains(&s.id) {
                return Err(CortexError::Conflict("A git operation is running.".into()));
            }
            if inner.pipeline_locks.contains_key(&s.id) {
                return Err(CortexError::Conflict(
                    "A pipeline run is working in this worktree.".into(),
                ));
            }
            s
        };
        if s.status == SessionStatus::Completed {
            return Err(CortexError::Conflict(format!(
                "The Session “{}” was merged: its worktree is gone.",
                s.title
            )));
        }
        if !Path::new(&s.worktree_path).is_dir() {
            return Err(CortexError::NotFound(format!(
                "The worktree of the Session “{}” no longer exists.",
                s.title
            )));
        }
        let guard = self
            .lock
            .acquire(&s.worktree_path, LockOwner::check(run_id, check))
            .map_err(|owner| {
                CortexError::Conflict(format!(
                    "The worktree is in use by {}: the check did not run.",
                    owner.description()
                ))
            })?;
        Ok((s.worktree_path, guard, self.agents.search_path()))
    }

    /// T20b: the agents' `PATH`, for a check run in the area folder.
    pub fn agents_path(&self) -> Option<String> {
        self.agents.search_path()
    }

    /* ---------- Avvio ---------- */

    /// Creates branch and worktree and launches the agent in the worktree at once. The agent must be
    /// available (and the prompt not empty), otherwise nothing is created.
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        self: &Arc<Self>,
        project_id: &str,
        project_name: &str,
        root: &str,
        title: Option<&str>,
        prompt: &str,
        agent: AgentKind,
        sink: Option<LogSink>,
    ) -> CortexResult<SessionView> {
        self.start_by(
            project_id,
            project_name,
            root,
            title,
            prompt,
            agent,
            sink,
            Starter::User,
        )
    }

    /// T12: like `start`, with who started it (a bot through `cortex_start_session`).
    #[allow(clippy::too_many_arguments)]
    pub fn start_by(
        self: &Arc<Self>,
        project_id: &str,
        project_name: &str,
        root: &str,
        title: Option<&str>,
        prompt: &str,
        agent: AgentKind,
        sink: Option<LogSink>,
        by: Starter,
    ) -> CortexResult<SessionView> {
        self.start_with(
            project_id,
            project_name,
            root,
            title,
            prompt,
            agent,
            sink,
            by,
            None,
        )
    }

    /// T18b: like `start_by`, with the MCP servers chosen at start (`None` = none: a bot-started
    /// Session gets no registry server).
    #[allow(clippy::too_many_arguments)]
    pub fn start_with(
        self: &Arc<Self>,
        project_id: &str,
        project_name: &str,
        root: &str,
        title: Option<&str>,
        prompt: &str,
        agent: AgentKind,
        sink: Option<LogSink>,
        by: Starter,
        mcp: Option<Vec<crate::mcp_registry::scope::McpChoice>>,
    ) -> CortexResult<SessionView> {
        self.gate.check()?;
        if self.inner().newer_file {
            return Err(CortexError::ReadOnly(
                "sessions.json is from a newer version of Cortex: no new Sessions.".into(),
            ));
        }
        if prompt.trim().is_empty() {
            return Err(CortexError::Conflict(
                "Write the task prompt for the agent.".into(),
            ));
        }
        // MCP choices that cannot be recorded (registry from a newer Cortex, read-only): say so now,
        // not a Session that silently starts without them.
        if let (Some(choices), Some(h)) = (mcp.as_deref(), self.mcp_hook()) {
            if !choices.is_empty() {
                h.writable()?;
            }
        }
        self.agents.ensure_detected();
        // Check before creating the worktree (the real path comes later).
        self.agents
            .command(agent, prompt, root, false)
            .map_err(|m| CortexError::Conflict(format!("The agent did not start: {m}")))?;
        let title = title
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(String::from)
            .unwrap_or_else(|| title_from_prompt(prompt));
        let taken: HashSet<String> = self
            .inner()
            .sessions
            .iter()
            .map(|s| s.slug.clone())
            .collect();
        let mut session = worktree::create_session(
            &self.config.git,
            &title,
            project_id,
            project_name,
            Path::new(root),
            |c| taken.contains(c),
        )
        .map_err(svc)?;
        let log = self.logs_dir().join(format!("{}.log", session.id));
        session.agent = Some(AgentRun::new(
            agent,
            &self.agents.provider(agent).name,
            prompt,
            &log.to_string_lossy(),
        ));
        let id = session.id.clone();
        {
            let mut inner = self.inner();
            inner.sessions.push(session);
            inner
                .diffs
                .insert(id.clone(), SessionDiff::new(vec![]).text);
            if let Some(s) = sink {
                inner.sinks.insert(id.clone(), s);
            }
            inner.origin.insert(id.clone(), by);
            inner.first_launch.insert(id.clone());
        }
        self.persist()?;
        if let (Some(choices), Some(h)) = (mcp.as_deref(), self.mcp_hook()) {
            if let Err(e) = h.record(&id, choices) {
                eprintln!("Session {id}: MCP choices not recorded: {}", e.message());
            }
        }
        self.launch_agent(&id);
        self.changed(&project_id.to_uppercase());
        self.view(&id)
    }

    /// T7: branch and worktree for a pipeline run that edits files, **without** an agent (the
    /// pipeline launches the steps). The Session stays `running` until the run ends
    /// ([`SessionStore::pipeline_ended`]); then it is reviewed, approved or discarded like the others.
    pub fn create_for_pipeline(
        &self,
        project_id: &str,
        project_name: &str,
        root: &str,
        title: &str,
    ) -> CortexResult<WorktreeSession> {
        let session = self.create_worktree(project_id, project_name, root, title)?;
        // T14 (R-5): the run holds the worktree's lock until it ends: no chat, terminal or agent
        // writes there between its steps, and Approve/Discard wait for it.
        if let Ok(guard) = self.lock.acquire(
            &session.worktree_path,
            LockOwner::session(&session.id, &session.title),
        ) {
            self.inner()
                .pipeline_locks
                .insert(session.id.clone(), guard);
        }
        Ok(session)
    }

    /// Branch and worktree without an agent (status `running`), saved.
    fn create_worktree(
        &self,
        project_id: &str,
        project_name: &str,
        root: &str,
        title: &str,
    ) -> CortexResult<WorktreeSession> {
        self.gate.check()?;
        if self.inner().newer_file {
            return Err(CortexError::ReadOnly(
                "sessions.json is from a newer version of Cortex: no new Sessions.".into(),
            ));
        }
        let taken: HashSet<String> = self
            .inner()
            .sessions
            .iter()
            .map(|s| s.slug.clone())
            .collect();
        let session = worktree::create_session(
            &self.config.git,
            title,
            project_id,
            project_name,
            Path::new(root),
            |c| taken.contains(c),
        )
        .map_err(svc)?;
        {
            let mut inner = self.inner();
            inner.sessions.push(session.clone());
            inner
                .diffs
                .insert(session.id.clone(), SessionDiff::new(vec![]).text);
        }
        self.persist()?;
        self.changed(&project_id.to_uppercase());
        Ok(session)
    }

    /// T10a: an «empty» Session to use as a working folder (chat or terminal): worktree
    /// `cortex/<slug>` from the current branch, without an agent, with the same checks as
    /// `create_session`. Approve and Discard work as for the others.
    pub fn create_workspace_session(
        &self,
        project_id: &str,
        project_name: &str,
        root: &str,
        title: &str,
    ) -> CortexResult<SessionView> {
        let mut session = self.create_worktree(project_id, project_name, root, title)?;
        {
            let mut inner = self.inner();
            if let Some(s) = inner.sessions.iter_mut().find(|s| s.id == session.id) {
                s.status = SessionStatus::Waiting;
                session = s.clone();
            }
        }
        self.persist()?;
        self.changed(&session.project_id);
        self.view(&session.id)
    }

    /// T10a: files with uncommitted changes in the folder (`None` if it is not a repository).
    pub fn dirty_files(&self, root: &str) -> Option<usize> {
        let repo = worktree::repository_root(&self.config.git, Path::new(root))?;
        worktree::dirty_count(&self.config.git, &repo).ok()
    }

    /// T7: the pipeline run is over: `ok` → «waiting for you» (diff, Approve, Discard), otherwise
    /// «interrupted» (it can still be reviewed or discarded).
    pub fn pipeline_ended(&self, id: &str, ok: bool) {
        let (pid, title) = {
            let mut inner = self.inner();
            inner.pipeline_locks.remove(id);
            let Some(s) = inner.sessions.iter_mut().find(|s| s.id == id) else {
                return;
            };
            if s.status != SessionStatus::Running || s.agent.is_some() {
                return;
            }
            s.status = if ok {
                SessionStatus::Waiting
            } else {
                SessionStatus::Interrupted
            };
            (s.project_id.clone(), s.title.clone())
        };
        let _ = self.persist();
        if ok {
            if let Some(hub) = self.hub() {
                hub.session_ready(&pid, id, &title, "");
            }
        }
        self.changed(&pid);
    }

    /// Delivers a log event. The text enters the «live» log under the same lock under which the
    /// listener is read: `attach_log` sees every block either in the returned tail or on the
    /// Channel, never in both nor in neither.
    fn emit(&self, id: &str, e: SessionLogEvent) {
        let sink = {
            let mut inner = self.inner();
            if let (SessionLogEvent::Log { text }, Some((_, live))) = (&e, inner.live.get_mut(id)) {
                live.push_str(text);
                if live.len() > LIVE_LIMIT {
                    let mut cut = live.len() - LIVE_LIMIT;
                    while !live.is_char_boundary(cut) {
                        cut += 1;
                    }
                    live.drain(..cut);
                }
            }
            inner.sinks.get(id).cloned()
        };
        if let Some(s) = sink {
            s(e);
        }
    }

    /// Launches the agent's last turn in the worktree.
    fn launch_agent(self: &Arc<Self>, id: &str) {
        let Some(session) = self.session(id) else {
            return;
        };
        let Some(mut run) = session.agent.clone() else {
            return;
        };
        if self.is_agent_running(id) {
            return;
        }
        // T12: the first turn carries who started the Session; follow-ups and retries are yours.
        let by = {
            let mut inner = self.inner();
            match inner.first_launch.remove(id) {
                true => inner.origin.get(id).cloned().unwrap_or(Starter::User),
                false => Starter::User,
            }
        };
        {
            let t = run.last_turn_mut();
            t.started_at = Some(whole_seconds_now());
            t.ended_at = None;
            t.exit_code = None;
            t.signal = None;
        }
        {
            let start = std::fs::metadata(&run.log_path)
                .map(|m| m.len())
                .unwrap_or(0);
            let mut inner = self.inner();
            inner.failure.remove(id);
            inner.live.insert(id.into(), (start, String::new()));
        }
        let turn = run.last_turn().clone();
        // T14 (R-5): the agent writes in the worktree only with its lock; if a chat, a terminal or a
        // pipeline holds it, the agent does not start.
        let lock = self
            .lock
            .acquire(
                &session.worktree_path,
                LockOwner::session(id, &session.title),
            )
            .map_err(|owner| {
                format!(
                    "The worktree is in use by {}: the agent did not start. Try again when it is free.",
                    owner.description()
                )
            });
        let result = lock.and_then(|guard| {
            self.agents
                .command(
                    run.provider,
                    &turn.prompt,
                    &session.worktree_path,
                    turn.is_follow_up,
                )
                .map(|mut cmd| {
                    // T18b: Claude Code gets the Session's granted servers; other agents keep their
                    // own configuration.
                    if run.provider == AgentKind::Claude {
                        if let Some(h) = self.mcp_hook() {
                            let t = h.turn(id, &session.project_id);
                            for p in &t.problems {
                                eprintln!("Session {id}: MCP server left out: {p}");
                            }
                            apply_session_mcp(&mut cmd, &t);
                        }
                    }
                    cmd
                })
                .and_then(|cmd| {
                    let weak_out = Arc::downgrade(self);
                    let weak_exit = Arc::downgrade(self);
                    let sid = id.to_string();
                    let sid2 = id.to_string();
                    AgentProcess::start(
                        &cmd,
                        &run.log_path,
                        self.config.kill_timeout,
                        self.config.drain,
                        Arc::new(move |text| {
                            if let Some(s) = weak_out.upgrade() {
                                s.emit(&sid, SessionLogEvent::Log { text: text.into() });
                            }
                        }),
                        Box::new(move |o| {
                            if let Some(s) = weak_exit.upgrade() {
                                s.agent_did_exit(&sid2, o);
                            }
                        }),
                    )
                })
                .map(|process| (process, guard))
        });
        let status = match result {
            Ok((process, guard)) => {
                let mut inner = self.inner();
                if let Some(s) = inner.sessions.iter_mut().find(|s| s.id == id) {
                    s.status = SessionStatus::Running;
                    s.agent = Some(run.clone());
                }
                inner.running.insert(
                    id.into(),
                    Running {
                        process,
                        _lock: Some(guard),
                    },
                );
                drop(inner);
                if let Some(hub) = self.hub() {
                    hub.session_closed(id);
                    let weak = Arc::downgrade(self);
                    let sid = id.to_string();
                    hub.start_item(
                        RunningItem::new(
                            RunningKind::Session,
                            id,
                            Some(&session.project_id),
                            &format!("{} · {}", session.title, run.provider_name),
                            by,
                        )
                        .with_workdir(Some(Workdir::session(
                            &session.worktree_path,
                            &session.slug,
                        ))),
                        Arc::new(move || {
                            if let Some(s) = weak.upgrade() {
                                s.stop_agent(&sid);
                            }
                        }),
                    );
                }
                SessionStatus::Running
            }
            Err(m) => {
                let mut inner = self.inner();
                inner.failure.insert(id.into(), vec![m]);
                inner.live.remove(id);
                SessionStatus::Failed
            }
        };
        if status == SessionStatus::Failed {
            let mut inner = self.inner();
            if let Some(s) = inner.sessions.iter_mut().find(|s| s.id == id) {
                s.status = status;
                s.agent = Some(run);
            }
        }
        let _ = self.persist();
        // Registered and saved: now the exit may arrive.
        if let Some(r) = self.inner().running.get(id) {
            r.process.release();
        }
    }

    fn agent_did_exit(self: &Arc<Self>, id: &str, o: Outcome) {
        let (session, project) = {
            let mut inner = self.inner();
            inner.running.remove(id); // releases the lock
            inner.exiting.insert(id.into());
            let Some(s) = inner.sessions.iter_mut().find(|s| s.id == id) else {
                inner.exiting.remove(id);
                drop(inner);
                self.exited.notify_all();
                return;
            };
            if let Some(a) = s.agent.as_mut() {
                let t = a.last_turn_mut();
                t.exit_code = o.exit_code;
                t.signal = o.signal;
                t.ended_at = Some(whole_seconds_now());
            }
            let failed = !o.stopped && o.exit_code != Some(0);
            if s.status == SessionStatus::Completed {
                // Merged while the agent was exiting: stays like that.
            } else if o.stopped {
                s.status = SessionStatus::Interrupted;
            } else if o.exit_code == Some(0) {
                s.status = SessionStatus::Waiting;
            } else {
                s.status = SessionStatus::Failed;
            }
            let s = s.clone();
            if failed {
                let lines = s
                    .agent
                    .as_ref()
                    .and_then(|a| agent_process::tail(&a.log_path, 64 * 1024))
                    .map(|t| agent_process::last_output_lines(&t, FAILURE_LINES))
                    .unwrap_or_default();
                inner.failure.insert(id.into(), lines);
            }
            let p = s.project_id.clone();
            (s, p)
        };
        let _ = self.persist();
        if let Ok(d) = diff::session_diff(&self.config.git, &session) {
            self.inner().diffs.insert(id.into(), d.text);
        }
        if let Some(hub) = self.hub() {
            hub.ended(RunningKind::Session, id);
            let reason = self
                .inner()
                .failure
                .get(id)
                .and_then(|l| l.iter().rev().find(|x| !x.trim().is_empty()).cloned())
                .unwrap_or_default();
            match session.status {
                SessionStatus::Waiting => {
                    let diff = self.inner().diffs.get(id).cloned().unwrap_or_default();
                    hub.session_ready(&session.project_id, id, &session.title, &diff);
                }
                SessionStatus::Failed => {
                    hub.session_failed(&session.project_id, id, &session.title, &reason)
                }
                _ => {}
            }
        }
        self.inner().exiting.remove(id);
        self.exited.notify_all();
        if let Ok(v) = self.view(id) {
            self.emit(
                id,
                SessionLogEvent::Finished {
                    session: Box::new(v),
                },
            );
        }
        {
            let mut inner = self.inner();
            inner.sinks.remove(id);
            inner.live.remove(id);
        }
        self.changed(&project);
    }

    /// Waits for the agent to exit and the diff to be recomputed (at once if not running).
    pub fn wait_for_agent(&self, id: &str, timeout: Duration) -> bool {
        let inner = self.inner();
        let (g, _) = self
            .exited
            .wait_timeout_while(inner, timeout, |i| {
                i.running.contains_key(id) || i.exiting.contains(id)
            })
            .unwrap_or_else(|e| e.into_inner());
        !g.running.contains_key(id) && !g.exiting.contains(id)
    }

    /// Pane (re)opened: the log's tail so far and, if the agent is working, what follows on `sink`,
    /// which replaces the previous listener. Exact: no block lost or repeated.
    pub fn attach_log(&self, id: &str, sink: Option<LogSink>) -> CortexResult<String> {
        let s = self
            .session(id)
            .ok_or_else(|| CortexError::NotFound("Session not found.".into()))?;
        let Some(log_path) = s.agent.as_ref().map(|a| a.log_path.clone()) else {
            return Ok(String::new());
        };
        let mut inner = self.inner();
        if let Some((start, live)) = inner.live.get(id).cloned() {
            // Previous turns from the file (up to this one's start), then the current turn from memory.
            let before = read_range(&log_path, start.saturating_sub(LIVE_LIMIT as u64), start);
            if let Some(sink) = sink {
                inner.sinks.insert(id.into(), sink);
            }
            return Ok(before + &live);
        }
        drop(inner);
        Ok(agent_process::tail(&log_path, LIVE_LIMIT as u64).unwrap_or_default())
    }

    /// «Stop»: SIGTERM to the group, SIGKILL after the timeout. The state becomes «interrupted».
    pub fn stop_agent(&self, id: &str) {
        if let Some(r) = self.inner().running.get(id) {
            r.process.stop();
        }
    }

    /// On app exit: stops all the agents and waits at most `limit`.
    pub fn stop_all(&self, limit: Duration) {
        let ids: Vec<String> = self.inner().running.keys().cloned().collect();
        for id in &ids {
            self.stop_agent(id);
        }
        let inner = self.inner();
        let (inner, _) = self
            .exited
            .wait_timeout_while(inner, limit, |i| !i.running.is_empty())
            .unwrap_or_else(|e| e.into_inner());
        // Whoever did not yield to SIGTERM within the limit: SIGKILL at once (the app is about to exit).
        for r in inner.running.values() {
            r.process.kill_now();
        }
    }

    /* ---------- Diff, Approva, Scarta ---------- */

    pub fn diff(&self, id: &str) -> CortexResult<SessionDiff> {
        let s = self
            .session(id)
            .ok_or_else(|| CortexError::NotFound("Session not found.".into()))?;
        if s.status == SessionStatus::Completed {
            return Ok(SessionDiff::new(vec![]));
        }
        let d = diff::session_diff(&self.config.git, &s).map_err(CortexError::Io)?;
        self.inner().diffs.insert(id.into(), d.text.clone());
        Ok(d)
    }

    /// T14 (R-4): a merge or a discard holds the worktree's lock for its whole duration, and is
    /// refused while a chat, a terminal agent or a pipeline run holds it.
    fn begin_busy(&self, id: &str) -> CortexResult<(WorktreeSession, Option<LockGuard>)> {
        let mut inner = self.inner();
        let s = inner
            .sessions
            .iter()
            .find(|s| s.id == id)
            .cloned()
            .ok_or_else(|| CortexError::NotFound("Session not found.".into()))?;
        if inner.busy.contains(id) {
            return Err(CortexError::Conflict("A git operation is running.".into()));
        }
        if inner.running.contains_key(id) {
            return Err(CortexError::Conflict(
                "The agent is working: wait for it to finish or stop it.".into(),
            ));
        }
        if inner.pipeline_locks.contains_key(id) {
            return Err(CortexError::Conflict(
                "The pipeline run is working in this worktree: wait for it to finish or stop it."
                    .into(),
            ));
        }
        if inner.repo_busy.contains(&s.repository_path) {
            return Err(CortexError::Conflict(
                "Another git operation is running in this repository: try again shortly.".into(),
            ));
        }
        // A merged Session has no worktree to protect.
        let guard = if s.status == SessionStatus::Completed {
            None
        } else {
            match self
                .lock
                .acquire(&s.worktree_path, LockOwner::session(id, &s.title))
            {
                Ok(g) => Some(g),
                Err(owner) => {
                    return Err(CortexError::Conflict(format!(
                        "The worktree is in use by {}: close it (or wait for it to finish), then try again.",
                        owner.description()
                    )))
                }
            }
        };
        inner.busy.insert(id.into());
        inner.repo_busy.insert(s.repository_path.clone());
        Ok((s, guard))
    }

    fn end_busy(&self, s: &WorktreeSession) {
        let mut inner = self.inner();
        inner.busy.remove(&s.id);
        inner.repo_busy.remove(&s.repository_path);
    }

    /// «Approve» (after confirmation): merge `--no-ff`. On error nothing changes.
    pub fn approve(&self, id: &str) -> CortexResult<ApproveResult> {
        self.gate.check()?;
        let (s, _guard) = self.begin_busy(id)?;
        if s.status == SessionStatus::Completed {
            self.end_busy(&s);
            return Err(CortexError::Conflict(
                "The session is already merged into the base branch.".into(),
            ));
        }
        let r = worktree::merge(&self.config.git, &s);
        let (commit, warning) = match r {
            Ok(v) => v,
            Err(e) => {
                self.end_busy(&s);
                return Err(svc(e));
            }
        };
        self.end_busy(&s);
        {
            let mut inner = self.inner();
            if let Some(x) = inner.sessions.iter_mut().find(|x| x.id == id) {
                x.status = SessionStatus::Completed;
                x.completed_at = Some(whole_seconds_now());
                x.merge_commit = Some(commit.clone());
            }
            inner.diffs.remove(id);
        }
        let _ = self.persist();
        if let Some(hub) = self.hub() {
            hub.session_closed(id);
        }
        self.changed(&s.project_id);
        Ok(ApproveResult {
            session: self.view(id)?,
            merge_commit: commit,
            warning,
        })
    }

    /// «Discard» (after confirmation): removes worktree and branch, and the Session from the list.
    pub fn discard(&self, id: &str) -> CortexResult<()> {
        self.gate.check()?;
        let (s, guard) = self.begin_busy(id)?;
        if let Err(e) = worktree::discard(&self.config.git, &s) {
            self.end_busy(&s);
            return Err(svc(e));
        }
        self.end_busy(&s);
        {
            let mut inner = self.inner();
            inner.sessions.retain(|x| x.id != id);
            inner.diffs.remove(id);
            inner.failure.remove(id);
        }
        drop(guard);
        // T14 (R-8): only a log inside `logs/` (an edited sessions.json cannot delete other files).
        if let Some(a) = &s.agent {
            if let (Ok(log), Ok(logs)) = (
                Path::new(&a.log_path).canonicalize(),
                self.logs_dir().canonicalize(),
            ) {
                if log.starts_with(&logs) {
                    let _ = std::fs::remove_file(&log);
                }
            }
        }
        let _ = self.persist();
        if let Some(hub) = self.hub() {
            hub.session_closed(id);
        }
        self.changed(&s.project_id);
        Ok(())
    }

    /// Is the project a git repository?
    pub fn is_repository(&self, root: &str) -> bool {
        worktree::repository_root(&self.config.git, Path::new(root)).is_some()
    }
}
