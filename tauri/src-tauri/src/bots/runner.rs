//! Bot runs (bot spec §6.1, §7, §8; T5 «Rust»).
//!
//! **A turn** = a non-interactive process of the platform (T22a: through its engine adapter,
//! `engine.rs`; a platform runs only once its capabilities are verified), with working folder `bots/<slug>/`, SOUL +
//! MEMORY + instructions + state summary in the system prompt, `--mcp-config` with the turn's own
//! `cortex_*` server (`--strict-mcp-config`: no other server), tools `Read Glob Grep` (read-only, the
//! enabled projects' folders with `--add-dir`), no `Bash`, `Edit`, `Write`.
//!
//! **Before starting** (automatic runs: schedules, tasks, «Run now»): bot neither paused nor archived,
//! daily budget, at most one turn per bot and, for each enabled project, no more than the project's
//! «concurrent bots». Otherwise the run is **queued** (FIFO; a schedule is queued only once) and starts
//! when a slot frees up. Chats with the bot have no budget (you ask for them), but a bot already at
//! work answers «it is working».
//!
//! Every run writes `registro/<date>-<runId>.md`; a failure becomes an Attention.

use super::engine::{self, BoxedParser, Engine, TurnInput};
pub use super::engine::{BOT_DISALLOWED, BOT_TOOLS};
use super::mcp::{self, BotHost, McpServer, TurnServer};
use super::model::{capability, BotConfig, PermissionMode, MEMORY_FILE, SOUL_FILE};
use super::schedule::local_day;
use super::store::BotStore;
use super::watchdog::{self, ChatWatchdog, Watchdog};
use crate::attentions::{Attention, AttentionKind, AttentionSource, SourceType};
use crate::chat::runner::{self as chat_runner, ProcControl, RunMsg};
use crate::chat::store::{PlanGuard, TurnPlan, TurnPlanRequest, TurnPlanner};
use crate::chat::stream::{self, StreamEvent};
use crate::error::{CortexError, CortexResult};
use crate::hub::Hub;
use crate::mcp_registry::log::{self as mcp_log, CallTracker, SeenCall};
use crate::mcp_registry::scope::TurnMcp;
use crate::running::{RunningKind, Starter};
use crate::tasks::{PartyKind, Task, TaskStatus, TaskStore};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

pub type Clock = Arc<dyn Fn() -> DateTime<Utc> + Send + Sync>;
pub type OnChanged = Arc<dyn Fn() + Send + Sync>;
/// T7: a run finished (`Some`) or will never start (`None`: removed from the queue, start failed).
pub type OnRunEnd = Arc<dyn Fn(&RunRequest, Option<&TurnOutcome>) + Send + Sync>;
/// T20b: a task closed (done, failed or cancelled), whoever sent it.
pub type OnTaskClosed = Arc<dyn Fn(&Task) + Send + Sync>;

/// Maximum text of MEMORY.md and of the instructions in the prompt (beyond it, truncated in the prompt, never in the file).
const PROMPT_FILE_LIMIT: usize = 48 * 1024;
/// T34 (M2): the top-level entries of `<data>` Cortex writes, denied to a bot's Full turn even before
/// they exist (those that exist are denied too, whatever their name).
pub const CORTEX_DATA_ENTRIES: [&str; 28] = [
    "chat-full-mode.json",
    "projects.json",
    "tauri-settings.json",
    "tauri-areas.json",
    "tauri-state.json",
    "agents.json",
    "attentions.json",
    "sessions.json",
    "chat-permissions.json",
    "mcp-registry.json",
    "terminal-settings.json",
    "triage-state.json",
    "conversations",
    "hooks",
    "terminal-turns",
    "claude-theme",
    "shell-integration",
    ".run",
    "attachments",
    "cortex",
    "tasks",
    "pipelines",
    "engines",
    "terminals",
    "Themes",
    "logs",
    "mcp-log.jsonl",
    ".instance.lock",
];

/// T33b: what a bot's own chat turn in Full is told (it replaces the read-only rule above for this
/// chat only).
pub const FULL_CHAT_NOTE: &str = "\n\n# This chat is in Full\n\nYou set this chat to Full (“Full access”): in this chat you have the same built-in tools as a terminal claude (Bash, Edit, Write, web), and the user's Claude Code settings decide which run without asking (a refused tool is refused, never asked: this turn is headless). You may write in your working folder, never in your own bot.json, SOUL.md, MEMORY.md, instructions, log, chats or .claude/ (Cortex keeps them). The enabled areas' folders stay read-only: to edit an area start a Session. Your MCP servers are only `cortex` and the granted ones. Still: no sudo, no push, no secrets.";

#[derive(Clone)]
pub struct RunnerConfig {
    /// `None` = `CORTEX_CLAUDE_BIN`, then `claude` in the login shell PATH.
    pub claude_bin: Option<PathBuf>,
    pub env: Vec<(String, String)>,
    pub kill_timeout: Duration,
    /// The MCP relay executable (`--cortex-mcp`): the app itself.
    pub relay: Option<PathBuf>,
    pub clock: Clock,
    /// An automatic run that does not end within this is stopped.
    pub turn_timeout: Duration,
    /// Tests and the debug engine smokes only (fake CLIs): run a platform's adapter even when the
    /// capability table does not let its turns run yet. Always `false` in the app.
    pub unverified_engines: bool,
    /// T31b: the watchdog's monotonic clock (tests move it by hand).
    pub mono: watchdog::MonoClock,
    /// T31b: how often a silent turn looks at that clock (real time).
    pub watchdog_poll: Duration,
}

impl Default for RunnerConfig {
    fn default() -> Self {
        RunnerConfig {
            claude_bin: None,
            env: vec![],
            kill_timeout: Duration::from_millis(1_500),
            relay: std::env::current_exe().ok(),
            clock: Arc::new(Utc::now),
            turn_timeout: Duration::from_secs(30 * 60),
            unverified_engines: false,
            mono: watchdog::system_clock(),
            watchdog_poll: watchdog::DEFAULT_POLL,
        }
    }
}

/// Why a run starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Trigger {
    Chat {
        chat_id: String,
    },
    Schedule {
        schedule_id: String,
    },
    Task {
        task_id: String,
    },
    TaskResult {
        task_id: String,
    },
    Manual,
    /// T7: a pipeline step carried out by this bot.
    Pipeline {
        run_id: String,
        node_id: String,
    },
}

impl Trigger {
    fn key(&self) -> String {
        match self {
            Trigger::Chat { chat_id } => format!("chat:{chat_id}"),
            Trigger::Schedule { schedule_id } => format!("orario:{schedule_id}"),
            Trigger::Task { task_id } => format!("compito:{task_id}"),
            Trigger::TaskResult { task_id } => format!("esito:{task_id}"),
            Trigger::Manual => "manuale".into(),
            Trigger::Pipeline { run_id, node_id } => format!("pipeline:{run_id}:{node_id}"),
        }
    }

    fn label(&self) -> &'static str {
        match self {
            Trigger::Chat { .. } => "chat",
            Trigger::Schedule { .. } => "scheduled run",
            Trigger::Task { .. } => "task received",
            Trigger::TaskResult { .. } => "task result",
            Trigger::Manual => "manual run",
            Trigger::Pipeline { .. } => "pipeline step",
        }
    }

    fn starter(&self, bot_id: &str, tasks: &TaskStore) -> Starter {
        match self {
            Trigger::Schedule { .. } => Starter::Schedule,
            Trigger::Task { task_id } => match tasks.get(task_id).ok().and_then(|t| t.from.id) {
                Some(from) => Starter::Bot { id: from },
                None => Starter::User,
            },
            Trigger::TaskResult { .. } => Starter::Bot { id: bot_id.into() },
            Trigger::Pipeline { run_id, .. } => Starter::Pipeline { id: run_id.clone() },
            // A message in the bot chat and «Run now» are yours.
            Trigger::Chat { .. } | Trigger::Manual => Starter::User,
        }
    }

    /// What the starter knows of itself (T12): the schedule time, the pipeline node.
    fn starter_detail(&self, bot: &BotConfig) -> (Option<String>, Option<String>) {
        match self {
            Trigger::Schedule { schedule_id } => (
                bot.triggers
                    .schedules
                    .iter()
                    .find(|s| &s.id == schedule_id)
                    .map(|s| crate::running::schedule_name(&s.cron)),
                None,
            ),
            Trigger::Pipeline { node_id, .. } => (None, Some(node_id.clone())),
            _ => (None, None),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunRequest {
    pub bot_id: String,
    pub trigger: Trigger,
    pub prompt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RequestOutcome {
    Started {
        run_id: String,
    },
    Queued {
        position: usize,
    },
    /// Already queued (a schedule is queued only once).
    AlreadyQueued,
}

/// A project's «Concurrent bots: N of M · queued: K».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectQueue {
    pub running: usize,
    pub max: u32,
    pub queued: usize,
}

struct Active {
    run_id: String,
    projects: Vec<String>,
    control: Option<Arc<ProcControl>>,
    /// «Stop» arrived while the process was still starting: it stops as soon as it is there.
    stop_requested: bool,
}

#[derive(Default)]
struct Inner {
    /// Background runs (schedule, task, outcome, «Run now»): one per bot.
    active: HashMap<String, Active>,
    /// Chat turns, by chat id: one per chat. A chat turn never waits for the bot's background run
    /// and never holds it up (I25): the bot stays usable in chat while it works.
    chats: HashMap<String, ChatActive>,
    queue: VecDeque<RunRequest>,
}

/// A chat turn of a bot (I25: apart from the background slot).
struct ChatActive {
    bot_id: String,
    run_id: String,
}

pub struct BotRunner {
    store: Arc<BotStore>,
    tasks: Arc<TaskStore>,
    hub: Arc<Hub>,
    host: Mutex<Option<Arc<dyn BotHost>>>,
    cfg: RunnerConfig,
    inner: Mutex<Inner>,
    on_changed: Mutex<Option<OnChanged>>,
    data_dir: PathBuf,
    me: Mutex<Weak<BotRunner>>,
    on_run_end: Mutex<Option<OnRunEnd>>,
    on_task_closed: Mutex<Option<OnTaskClosed>>,
    /// T31b: Settings › Bots «No output limit» (minutes; 0 = off).
    no_output_default: AtomicU32,
}

fn up(s: &str) -> String {
    s.to_uppercase()
}

impl BotRunner {
    pub fn new(
        store: Arc<BotStore>,
        tasks: Arc<TaskStore>,
        hub: Arc<Hub>,
        cfg: RunnerConfig,
    ) -> Arc<Self> {
        let data_dir = store.gate().path();
        let r = Arc::new(BotRunner {
            store,
            tasks,
            hub,
            host: Mutex::new(None),
            cfg,
            inner: Mutex::new(Inner::default()),
            on_changed: Mutex::new(None),
            data_dir,
            me: Mutex::new(Weak::new()),
            on_run_end: Mutex::new(None),
            on_task_closed: Mutex::new(None),
            no_output_default: AtomicU32::new(watchdog::DEFAULT_NO_OUTPUT_MINUTES),
        });
        *r.me.lock().unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(&r);
        r
    }

    /// T31b: the global «No output limit» (Settings › Bots), in minutes; 0 = off.
    pub fn set_no_output_default(&self, minutes: u32) {
        self.no_output_default.store(
            minutes.min(watchdog::MAX_NO_OUTPUT_MINUTES),
            Ordering::SeqCst,
        );
    }

    /// T31b: the watchdog of a turn of `bot` (`None`: off), counting the server's calls in flight.
    fn watchdog(&self, bot: &BotConfig, server: &TurnServer) -> Option<Watchdog> {
        let default = self.no_output_default.load(Ordering::SeqCst);
        watchdog::minutes_for(bot.no_output_minutes, default).map(|m| {
            Watchdog::new(
                m,
                Arc::clone(&self.cfg.mono),
                Arc::clone(&server.in_flight),
                self.cfg.watchdog_poll,
            )
        })
    }

    pub fn set_host(&self, host: Arc<dyn BotHost>) {
        *self.host.lock().unwrap_or_else(|e| e.into_inner()) = Some(host);
    }

    pub fn set_on_changed(&self, f: OnChanged) {
        *self.on_changed.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    /// T20b: called for every closed task (the «To triage» items listen).
    pub fn set_on_task_closed(&self, f: OnTaskClosed) {
        *self
            .on_task_closed
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    pub fn set_on_run_end(&self, f: OnRunEnd) {
        *self.on_run_end.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    fn run_ended(&self, req: &RunRequest, out: Option<&TurnOutcome>) {
        let f = self.on_run_end.lock().ok().and_then(|g| g.clone());
        if let Some(f) = f {
            f(req, out);
        }
    }

    fn changed(&self) {
        let f = self.on_changed.lock().ok().and_then(|g| g.clone());
        if let Some(f) = f {
            f();
        }
    }

    fn host(&self) -> CortexResult<Arc<dyn BotHost>> {
        self.host
            .lock()
            .ok()
            .and_then(|h| h.clone())
            .ok_or_else(|| CortexError::NotAvailable("The bots are not ready.".into()))
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn now(&self) -> DateTime<Utc> {
        (self.cfg.clock)()
    }

    pub fn store(&self) -> &Arc<BotStore> {
        &self.store
    }

    /* ---------- State for the UI ---------- */

    /// Working: a background run or a turn in one of its chats.
    pub fn is_active(&self, bot_id: &str) -> bool {
        let inner = self.inner();
        let id = up(bot_id);
        inner.active.contains_key(&id) || inner.chats.values().any(|c| c.bot_id == id)
    }

    /// The chats the bot is answering in right now (I25: several at once, beside a background run).
    pub fn active_chats(&self, bot_id: &str) -> Vec<String> {
        let id = up(bot_id);
        let mut chats: Vec<String> = self
            .inner()
            .chats
            .iter()
            .filter(|(_, c)| c.bot_id == id)
            .map(|(chat, _)| chat.clone())
            .collect();
        chats.sort();
        chats
    }

    pub fn is_queued(&self, bot_id: &str) -> bool {
        self.inner()
            .queue
            .iter()
            .any(|r| r.bot_id.eq_ignore_ascii_case(bot_id))
    }

    pub fn queue(&self) -> Vec<RunRequest> {
        self.inner().queue.iter().cloned().collect()
    }

    pub fn project_queue(&self, project_id: &str) -> ProjectQueue {
        let pid = up(project_id);
        let inner = self.inner();
        let running = inner
            .active
            .values()
            .filter(|a| a.projects.contains(&pid))
            .count();
        let bots: HashMap<String, BotConfig> = self
            .store
            .list()
            .into_iter()
            .map(|(_, c)| (up(&c.id), c))
            .collect();
        let queued = inner
            .queue
            .iter()
            .filter(|r| {
                bots.get(&up(&r.bot_id))
                    .is_some_and(|b| b.is_enabled_on(&pid))
            })
            .count();
        ProjectQueue {
            running,
            max: self.store.max_concurrent(&pid),
            queued,
        }
    }

    /* ---------- Richieste ---------- */

    /// An automatic run (schedule, task, outcome, by hand). Chats go through the planner.
    pub fn request(&self, req: RunRequest) -> CortexResult<RequestOutcome> {
        // T34 (H2b): a running Full turn cannot have changed this bot's settings.
        crate::owned::verify(&self.data_dir);
        let bot = self.store.get(&req.bot_id)?;
        if bot.archived {
            return Err(CortexError::Conflict(format!(
                "“{}” is archived.",
                bot.name
            )));
        }
        if bot.paused {
            return Err(CortexError::Conflict(format!("“{}” is paused.", bot.name)));
        }
        if self.globally_paused(&req) {
            return Err(CortexError::Conflict(
                "“Pause bots” is on: only runs asked by hand start.".into(),
            ));
        }
        let cap = capability(bot.agent.provider);
        if !self.runs(bot.agent.provider) {
            let why = cap
                .note
                .clone()
                .unwrap_or_else(|| "platform still to verify".into());
            self.hub.bot_failed(
                &bot.id,
                req.trigger.label(),
                &format!("{why} The run did not start."),
            );
            return Err(CortexError::NotAvailable(why));
        }
        // Daily budget of automatic runs (chats do not count).
        let day = local_day(self.now());
        let used = self
            .store
            .state(&bot.id)
            .runs
            .get(&day)
            .copied()
            .unwrap_or(0);
        let queued_same: u32 = self
            .inner()
            .queue
            .iter()
            .filter(|r| r.bot_id.eq_ignore_ascii_case(&bot.id))
            .count() as u32;
        if used + queued_same >= bot.daily_budget.runs {
            let msg = format!(
                "Daily budget used up ({} runs): the {} did not start. It starts again tomorrow, or raise the budget in the bot's settings.",
                bot.daily_budget.runs,
                req.trigger.label()
            );
            self.hub.bot_failed(&bot.id, "daily budget", &msg);
            return Err(CortexError::Conflict(msg));
        }
        let key = req.trigger.key();
        {
            let inner = self.inner();
            if inner
                .queue
                .iter()
                .any(|r| r.bot_id.eq_ignore_ascii_case(&req.bot_id) && r.trigger.key() == key)
            {
                return Ok(RequestOutcome::AlreadyQueued);
            }
        }
        if let Some(run_id) = self.try_start(&req, &bot)? {
            return Ok(RequestOutcome::Started { run_id });
        }
        let position = {
            let mut inner = self.inner();
            inner.queue.push_back(RunRequest {
                bot_id: up(&req.bot_id),
                ..req
            });
            inner.queue.len()
        };
        self.changed();
        Ok(RequestOutcome::Queued { position })
    }

    /// Can it start? One turn per bot; for each enabled project, free slots.
    fn slots_free(inner: &Inner, store: &BotStore, bot: &BotConfig) -> bool {
        if inner.active.contains_key(&up(&bot.id)) {
            return false;
        }
        bot.enabled_projects.iter().all(|p| {
            let pid = up(p);
            let running = inner
                .active
                .values()
                .filter(|a| a.projects.contains(&pid))
                .count();
            (running as u32) < store.max_concurrent(&pid)
        })
    }

    /// Starts at once if there is room (and takes the slot), otherwise `None`.
    fn try_start(&self, req: &RunRequest, bot: &BotConfig) -> CortexResult<Option<String>> {
        let run_id = crate::chat::model::new_id();
        {
            let mut inner = self.inner();
            if !Self::slots_free(&inner, &self.store, bot) {
                return Ok(None);
            }
            inner.active.insert(
                up(&bot.id),
                Active {
                    run_id: run_id.clone(),
                    projects: bot.enabled_projects.iter().map(|p| up(p)).collect(),
                    control: None,
                    stop_requested: false,
                },
            );
        }
        if let Err(e) = self.launch(req, bot, &run_id) {
            self.finish_active(&bot.id, &run_id);
            self.hub
                .bot_failed(&bot.id, req.trigger.label(), e.message());
            self.close_task(req, e.message());
            self.run_ended(req, None);
            return Err(e);
        }
        self.changed();
        Ok(Some(run_id))
    }

    /// The end of a chat turn: frees only that chat (the bot's background slot is not its own).
    fn finish_chat(&self, chat_id: &str, run_id: &str) {
        {
            let mut inner = self.inner();
            if inner
                .chats
                .get(&up(chat_id))
                .is_some_and(|c| c.run_id == run_id)
            {
                inner.chats.remove(&up(chat_id));
            }
        }
        self.changed();
    }

    fn finish_active(&self, bot_id: &str, run_id: &str) {
        {
            let mut inner = self.inner();
            if inner
                .active
                .get(&up(bot_id))
                .is_some_and(|a| a.run_id == run_id)
            {
                inner.active.remove(&up(bot_id));
            }
        }
        self.hub.ended(RunningKind::Bot, &up(bot_id));
        self.changed();
        self.pump();
    }

    /// Starts the queued runs that have room, in order of arrival.
    pub fn pump(&self) {
        crate::owned::verify(&self.data_dir);
        loop {
            let next = {
                let inner = self.inner();
                inner.queue.iter().enumerate().find_map(|(i, r)| {
                    let bot = self.store.get(&r.bot_id).ok()?;
                    Self::slots_free(&inner, &self.store, &bot).then_some((i, bot))
                })
            };
            let Some((i, bot)) = next else { return };
            let req = {
                let mut inner = self.inner();
                match inner.queue.remove(i) {
                    Some(r) => r,
                    None => return,
                }
            };
            if bot.paused || bot.archived || self.globally_paused(&req) {
                self.close_task(&req, &format!("“{}” is paused or archived.", bot.name));
                continue;
            }
            if !self.task_still_open(&req) {
                continue;
            }
            let _ = self.try_start(&req, &bot);
        }
    }

    /// Global «Pause bots»: stops schedules, tasks and outcomes; «Run now» stays.
    fn globally_paused(&self, req: &RunRequest) -> bool {
        !matches!(req.trigger, Trigger::Manual) && self.store.global().paused
    }

    /// Stops a bot's run (or removes its runs from the queue).
    pub fn stop(&self, bot_id: &str) {
        let (control, dropped) = {
            let mut inner = self.inner();
            let (dropped, kept): (Vec<RunRequest>, Vec<RunRequest>) = inner
                .queue
                .drain(..)
                .partition(|r| r.bot_id.eq_ignore_ascii_case(bot_id));
            inner.queue = kept.into();
            let control = match inner.active.get_mut(&up(bot_id)) {
                Some(a) => {
                    if a.control.is_none() {
                        a.stop_requested = true;
                    }
                    a.control.clone()
                }
                None => None,
            };
            (control, dropped)
        };
        for r in &dropped {
            self.close_task(
                r,
                "Run removed from the queue (bot stopped, paused or archived).",
            );
            self.run_ended(r, None);
        }
        if let Some(c) = control {
            c.stop();
        }
        self.changed();
    }

    /// A run for a task that will not start: the task closes and the sender knows.
    fn close_task(&self, req: &RunRequest, reason: &str) {
        let Trigger::Task { task_id } = &req.trigger else {
            return;
        };
        let Ok(t) = self.tasks.get(task_id) else {
            return;
        };
        let to = match t.status {
            TaskStatus::Queued => TaskStatus::Cancelled,
            TaskStatus::Running | TaskStatus::WaitingUser => TaskStatus::Failed,
            _ => return,
        };
        if t.status == TaskStatus::WaitingUser {
            let _ = self.tasks.transition(task_id, TaskStatus::Running, None);
        }
        if let Ok(t) = self.tasks.transition(task_id, to, Some(reason.to_string())) {
            self.notify_sender(&t);
        }
    }

    /// A run queued for a task already closed (e.g. with `cortex_task_reply` in another turn) does not
    /// start: no budget wasted.
    fn task_still_open(&self, req: &RunRequest) -> bool {
        match &req.trigger {
            Trigger::Task { task_id } => self
                .tasks
                .get(task_id)
                .is_ok_and(|t| t.status == TaskStatus::Queued),
            _ => true,
        }
    }

    /// When the app exits.
    pub fn stop_all(&self, limit: Duration) {
        let controls: Vec<Arc<ProcControl>> = {
            let mut inner = self.inner();
            inner.queue.clear();
            inner
                .active
                .values()
                .filter_map(|a| a.control.clone())
                .collect()
        };
        for c in &controls {
            c.stop();
        }
        let deadline = std::time::Instant::now() + limit;
        while controls.iter().any(|c| !c.has_exited()) && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /* ---------- The turn ---------- */

    fn relay(&self) -> CortexResult<PathBuf> {
        self.cfg.relay.clone().ok_or_else(|| {
            CortexError::NotAvailable("Cortex executable not found: no cortex_* server.".into())
        })
    }

    /// T18b: the bot's granted MCP servers for this turn (none without a host or a grant).
    fn turn_mcp(&self, bot: &BotConfig) -> TurnMcp {
        self.host().map(|h| h.turn_mcp(bot)).unwrap_or_default()
    }

    /// The turn's `cortex_*` server (and, T18b, the granted servers in its configuration).
    fn turn_server(
        &self,
        bot: &BotConfig,
        run_id: &str,
        task: Option<String>,
        chain_parent: Option<String>,
        chat_id: Option<String>,
        extra: &TurnMcp,
    ) -> CortexResult<TurnServer> {
        let server = Arc::new(McpServer {
            bot_id: up(&bot.id),
            run_id: run_id.into(),
            current_task: task,
            chain_parent,
            chat_id,
            store: Arc::clone(&self.store),
            tasks: Arc::clone(&self.tasks),
            hub: Arc::clone(&self.hub),
            host: self.host()?,
            planned: Some(bot.clone()),
        });
        TurnServer::start_with(
            &mcp::run_dir(&self.data_dir),
            &self.relay()?,
            server,
            &extra.servers_json(),
        )
    }

    /// The system prompt: SOUL, MEMORY, instructions, Cortex state, rules.
    pub fn system_prompt(&self, bot: &BotConfig, dir: &Path) -> String {
        let read = |p: PathBuf| std::fs::read_to_string(p).unwrap_or_default();
        let clip = |s: String| -> String {
            if s.len() > PROMPT_FILE_LIMIT {
                let mut end = PROMPT_FILE_LIMIT;
                while !s.is_char_boundary(end) {
                    end -= 1;
                }
                format!(
                    "{}\n[… truncated in the prompt: the file is longer]",
                    &s[..end]
                )
            } else {
                s
            }
        };
        let soul = read(dir.join(SOUL_FILE));
        let memory = clip(read(dir.join(MEMORY_FILE)));
        let mut instructions = String::new();
        if let Ok(it) = std::fs::read_dir(dir.join("istruzioni")) {
            let mut files: Vec<PathBuf> = it
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension().is_some_and(|x| x == "md")
                        && p.file_name().is_some_and(|n| n != "README.md")
                })
                .collect();
            files.sort();
            for f in files {
                instructions.push_str(&format!(
                    "\n## {}\n\n{}\n",
                    f.file_name().unwrap_or_default().to_string_lossy(),
                    read(f.clone())
                ));
            }
        }
        let instructions = clip(instructions);
        format!(
            "You are “{name}”, a Cortex bot. That is your name{language}.\n\
             You work with the folder `{dir}` as your working folder. You can read the files of the enabled areas (Read, Glob, Grep) but not write them: to act you use only the `cortex_*` tools, which Cortex checks (area enabled? mode?). To edit files you start a Session (worktree), never the main folder. No sudo, no push, no secrets.\n\
             Permission mode: {mode}.{mode_help}\n\
             To remember something use `cortex_remember`; to hand a task to another bot `cortex_handoff`; to close a task you received `cortex_task_reply`.\n\
             To write docs or code you start a Session (`cortex_start_session`) whose agent writes in the worktree, then propose the merge (`cortex_merge_session`): no tool writes to the main folder.\n\
             To run the build or the tests use `cortex_run_check` with the name of a check the area's repo declares in `.cortex/checks.json` (never a command), preferably in a Session's worktree; it returns the steps, their exit codes and the test counts.{triage}\n\
             To find what your enabled areas know (notes and files, bot memories, chats, Sessions) use `cortex_search`, then `cortex_read` to read an item; cite what you used with the `cite` reference they return.\n\n\
             # SOUL.md\n\n{soul}\n\n# MEMORY.md\n\n{memory}\n{instr}\n# Cortex state (now)\n\n{state}",
            name = bot.name,
            language = match bot.reply_language.as_deref().and_then(super::model::reply_language_name) {
                Some(l) => format!(".\nReply in {l}"),
                None => "; answer in the language the user writes in".into(),
            },
            dir = dir.display(),
            triage = if bot.triage_input {
                "\nTasks titled “To triage: …” come from notes tagged #triage in your enabled areas: read the note, act within your mode, then close the task with `cortex_task_reply` (Cortex marks the note handled; never edit the note)."
            } else {
                ""
            },
            mode = bot.permission_mode.label(),
            mode_help = match bot.permission_mode {
                PermissionMode::Ask => " You do not start anything by yourself: you propose (`cortex_propose`) and wait for the yes.",
                PermissionMode::AcceptEdits => " You start chats, terminals and Sessions by yourself in the enabled areas; file edits only in a Session's worktree; merging waits for the user.",
                PermissionMode::ApproveForMe => " Like “Accept edits”, and you can merge the Sessions you started.",
                PermissionMode::FullAccess => " You start things by yourself and can merge Sessions; also in the main folder.",
            },
            soul = soul.trim_end(),
            memory = memory.trim_end(),
            instr = if instructions.is_empty() { String::new() } else { format!("\n# Instructions\n{instructions}") },
            state = self.state_summary(bot),
        )
    }

    /// The state summary: projects (all, with the enabled ones), open tasks, recently decided
    /// proposals.
    pub fn state_summary(&self, bot: &BotConfig) -> String {
        let mut out = String::new();
        if let Ok(host) = self.host() {
            out.push_str("Areas:\n");
            let projects = host.projects();
            if projects.is_empty() {
                out.push_str("- none\n");
            }
            for p in projects {
                let enabled = bot.is_enabled_on(&p.id);
                let status = host.project_status(&p.id).ok();
                let n = |k: &str| {
                    status
                        .as_ref()
                        .and_then(|s| s.get(k))
                        .and_then(|v| v.as_array())
                        .map(|a| a.len())
                        .unwrap_or(0)
                };
                out.push_str(&format!(
                    "- {} (id {}) · {}{} · {} chats, {} terminals, {} Sessions\n",
                    p.name,
                    p.id,
                    if enabled {
                        "enabled"
                    } else {
                        "not enabled (state read-only)"
                    },
                    if p.missing { " · missing folder" } else { "" },
                    n("chats"),
                    n("terminals"),
                    n("sessions"),
                ));
            }
        }
        let open: Vec<Task> = self
            .tasks
            .received(&bot.id)
            .into_iter()
            .filter(|t| t.status.is_open())
            .collect();
        if !open.is_empty() {
            out.push_str("\nOpen tasks for you:\n");
            for t in open.iter().take(10) {
                out.push_str(&format!(
                    "- {} (id {}): {}\n",
                    t.title,
                    t.id,
                    t.body.lines().next().unwrap_or("")
                ));
            }
        }
        if let Some(dir) = self.store.dir_of(&bot.id) {
            let decided: Vec<_> = mcp::proposals(&dir)
                .items
                .into_iter()
                .rev()
                .filter(|p| p.status != mcp::ProposalStatus::Pending)
                .take(5)
                .collect();
            if !decided.is_empty() {
                out.push_str("\nYour recently decided proposals:\n");
                for p in decided {
                    out.push_str(&format!(
                        "- {} → {:?}{}\n",
                        p.action,
                        p.status,
                        p.outcome.map(|o| format!(" ({o})")).unwrap_or_default()
                    ));
                }
            }
        }
        out
    }

    /// Claude Code arguments for a bot turn (no granted MCP servers).
    pub fn arguments(
        &self,
        bot: &BotConfig,
        dir: &Path,
        prompt: &str,
        mcp_config: &Path,
        session: Option<(&str, bool)>,
    ) -> Vec<String> {
        self.arguments_with(bot, dir, prompt, mcp_config, session, &TurnMcp::default())
    }

    /// Claude Code arguments for a bot turn. T18b: `extra` (the granted MCP servers, already in the
    /// `--mcp-config` file) adds their tools to `--allowedTools` (whole server, or only the read-only
    /// tools) and the others of a read-only grant to `--disallowedTools`. With `extra` empty the
    /// arguments are exactly the pre-T18b ones. T22a: built by the Claude adapter
    /// ([`engine::claude_arguments`]), byte for byte as before.
    pub fn arguments_with(
        &self,
        bot: &BotConfig,
        dir: &Path,
        prompt: &str,
        mcp_config: &Path,
        session: Option<(&str, bool)>,
        extra: &TurnMcp,
    ) -> Vec<String> {
        let system = self.full_system_prompt(bot, dir, extra, true);
        let add_dirs = self.add_dirs(bot);
        engine::claude_arguments(&TurnInput {
            bot_id: &bot.id,
            prompt,
            system: &system,
            state: "",
            add_dirs: &add_dirs,
            model: bot.agent.model.as_deref(),
            session,
            mcp_config: Some(mcp_config),
            extra,
            cwd: dir,
            area_chat: false,
        })
    }

    /// T33b: the arguments of the bot's own chat turn in Full ([`engine::claude_full_arguments`]):
    /// the system prompt says so, the working folder and the enabled areas' folders stay as they are.
    #[allow(clippy::too_many_arguments)]
    pub fn full_arguments(
        &self,
        bot: &BotConfig,
        dir: &Path,
        prompt: &str,
        mcp_config: &Path,
        session: Option<(&str, bool)>,
        extra: &TurnMcp,
        settings: &Path,
    ) -> Vec<String> {
        let mut system = self.full_system_prompt(bot, dir, extra, true);
        system.push_str(FULL_CHAT_NOTE);
        let add_dirs = self.add_dirs(bot);
        engine::claude_full_arguments(
            &TurnInput {
                bot_id: &bot.id,
                prompt,
                system: &system,
                state: "",
                add_dirs: &add_dirs,
                model: bot.agent.model.as_deref(),
                session,
                mcp_config: Some(mcp_config),
                extra,
                cwd: dir,
                area_chat: false,
            },
            settings,
        )
    }

    /// The system prompt plus, when the engine attaches them, the granted servers' section.
    fn full_system_prompt(
        &self,
        bot: &BotConfig,
        dir: &Path,
        extra: &TurnMcp,
        grants: bool,
    ) -> String {
        let mut system = self.system_prompt(bot, dir);
        if grants && !extra.is_empty() {
            system.push_str(&format!(
                "\n\n# MCP servers granted to you\n\nBesides `cortex_*` you can use these MCP servers (calls are logged; read-only ones allow only their read-only tools):\n{}\n",
                extra.prompt_lines().join("\n")
            ));
        }
        system
    }

    /// T33b: Cortex's own data a bot's own Full turn may never Edit/Write: the data folder's top-level
    /// files (`projects.json`, `chat-full-mode.json`, …), the area chats, the turn sockets and every
    /// other bot's folder.
    /// T34 (M2): all of `<data>` but the bot's own folder: every top-level entry (those there now and
    /// the ones Cortex creates later) and every entry of the bots' root but its own.
    pub fn cortex_paths(&self, bot: &BotConfig) -> Vec<String> {
        let data = self.data_dir.to_string_lossy();
        let data = data.trim_end_matches('/');
        let root = self.store.root.to_string_lossy();
        let root = root.trim_end_matches('/');
        let bots = self
            .store
            .root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut out = vec![
            format!("{data}/*.json"),
            // A bot folder written by hand would be listed as a bot: no `bot.json` or `SOUL.md`
            // anywhere under the bots' root.
            format!("{root}/*/bot.json"),
            format!("{root}/*/SOUL.md"),
        ];
        let names = |dir: &Path| -> std::collections::BTreeSet<String> {
            std::fs::read_dir(dir)
                .map(|rd| {
                    rd.flatten()
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut top = names(&self.data_dir);
        top.extend(CORTEX_DATA_ENTRIES.iter().map(|s| s.to_string()));
        for n in top.into_iter().filter(|n| *n != bots) {
            out.push(format!("{data}/{n}"));
            out.push(format!("{data}/{n}/**"));
        }
        let own = self.store.dir_of(&bot.id);
        for n in names(&self.store.root) {
            let p = self.store.root.join(&n);
            if own.as_deref() == Some(p.as_path()) {
                continue;
            }
            out.push(format!("{root}/{n}"));
            out.push(format!("{root}/{n}/**"));
        }
        out.extend(crate::chat::full_sandbox::run_dir_paths(&self.data_dir));
        out
    }

    /// T34 (M2): every area's folder, enabled for the bot or not (the sandbox and Edit/Write keep
    /// them read-only in a Full turn).
    fn all_area_dirs(&self) -> Vec<String> {
        self.host()
            .map(|h| h.projects().into_iter().map(|p| p.root_path).collect())
            .unwrap_or_default()
    }

    /// The enabled areas' folders that exist (Claude: `--add-dir`).
    fn add_dirs(&self, bot: &BotConfig) -> Vec<String> {
        let mut out = vec![];
        if let Ok(host) = self.host() {
            for p in host.projects() {
                if bot.is_enabled_on(&p.id) && !p.missing {
                    out.push(p.root_path);
                }
            }
        }
        out
    }

    /// The platform's turns run: the capability table says so (or, in tests and the debug engine
    /// smokes, `unverified_engines` and the platform has an adapter).
    pub fn runs(&self, p: super::model::Provider) -> bool {
        capability(p).runs || (self.cfg.unverified_engines && engine::adapter(p).is_some())
    }

    fn engine_of(&self, p: super::model::Provider) -> Option<&'static dyn Engine> {
        if self.cfg.unverified_engines {
            engine::adapter(p)
        } else {
            engine::engine_for(p)
        }
    }

    /// T22a: the platform's adapter (only a platform whose turns run has one).
    fn engine(&self, bot: &BotConfig) -> CortexResult<&'static dyn Engine> {
        self.engine_of(bot.agent.provider).ok_or_else(|| {
            CortexError::NotAvailable(
                capability(bot.agent.provider)
                    .note
                    .unwrap_or_else(|| "Platform still to verify.".into()),
            )
        })
    }

    /// T22a: what the engine does not attach (granted servers on an engine without them) is left
    /// out, and the log says so.
    fn engine_mcp(&self, bot: &BotConfig, eng: &dyn Engine) -> TurnMcp {
        let extra = self.turn_mcp(bot);
        if eng.grants() || extra.targets.is_empty() {
            return extra;
        }
        TurnMcp::left_out(
            extra
                .targets
                .iter()
                .map(|t| {
                    format!(
                        "{} ({} bots get only the cortex_* tools for now)",
                        t.server,
                        bot.agent.provider.label()
                    )
                })
                .chain(extra.problems.iter().cloned())
                .collect(),
        )
    }

    /// T22a: argv, environment and output parser of a turn on the bot's platform.
    #[allow(clippy::too_many_arguments)]
    fn prepare_turn(
        &self,
        eng: &dyn Engine,
        bot: &BotConfig,
        dir: &Path,
        prompt: &str,
        mcp_config: &Path,
        session: Option<(&str, bool)>,
        extra: &TurnMcp,
    ) -> CortexResult<engine::Prepared> {
        if eng.provider() == super::model::Provider::Claude {
            return Ok(engine::Prepared {
                args: self.arguments_with(bot, dir, prompt, mcp_config, session, extra),
                env: vec![],
            });
        }
        let system = self.full_system_prompt(bot, dir, extra, eng.grants());
        let state = self.state_summary(bot);
        let add_dirs = self.add_dirs(bot);
        eng.prepare(
            &TurnInput {
                bot_id: &bot.id,
                prompt,
                system: &system,
                state: &state,
                add_dirs: &add_dirs,
                model: bot.agent.model.as_deref(),
                session,
                mcp_config: Some(mcp_config),
                extra,
                cwd: dir,
                area_chat: false,
            },
            &self.data_dir,
        )
    }

    fn bin(&self, eng: &dyn Engine) -> CortexResult<PathBuf> {
        if eng.provider() == super::model::Provider::Claude {
            return chat_runner::resolve_claude(self.cfg.claude_bin.as_deref())
                .map_err(CortexError::NotAvailable);
        }
        eng.resolve_bin(&self.cfg.env)
            .map_err(CortexError::NotAvailable)
    }

    /// T22a: the executable of a bot chat's turn when it is not Claude Code (`None`: Claude, as
    /// the chat store resolves it; `Some(Err)`: the full message).
    /// T22f: a bot whose chat turns read files with a file-read tool. T31a: the engines whose file
    /// read the probe verified (`fileRead`), Claude Code and, since T31a, Qwen Code.
    pub fn reads_files(&self, bot_id: &str) -> bool {
        self.store
            .get(bot_id)
            .is_ok_and(|b| crate::chat::attachments::engine_reads_files(b.agent.provider))
    }

    pub fn chat_bin(&self, bot_id: &str) -> Option<Result<PathBuf, String>> {
        let bot = self.store.get(bot_id).ok()?;
        if bot.agent.provider == super::model::Provider::Claude {
            return None;
        }
        let eng = self.engine_of(bot.agent.provider)?;
        Some(eng.resolve_bin(&self.cfg.env))
    }

    /// An automatic run: process, reading, log, tasks.
    fn launch(&self, req: &RunRequest, bot: &BotConfig, run_id: &str) -> CortexResult<()> {
        let dir = self.store.dir(&bot.id)?;
        let task_id = match &req.trigger {
            Trigger::Task { task_id } => Some(task_id.clone()),
            _ => None,
        };
        let chain = match &req.trigger {
            Trigger::Task { task_id } | Trigger::TaskResult { task_id } => Some(task_id.clone()),
            _ => None,
        };
        let eng = self.engine(bot)?;
        let extra = self.engine_mcp(bot, eng);
        let server = self.turn_server(bot, run_id, task_id.clone(), chain, None, &extra)?;
        let engine::Prepared {
            args,
            env: engine_env,
        } = self.prepare_turn(eng, bot, &dir, &req.prompt, &server.config, None, &extra)?;
        let bin = self.bin(eng)?;
        // The granted servers' values (secrets included) only in the process's environment.
        let mut env = self.cfg.env.clone();
        env.extend(extra.env().iter().cloned());
        env.extend(engine_env);
        // I36: the PATH the executable needs (a Node script: its `node`), before the turn starts.
        crate::agents::launch::apply(
            crate::agents::launch::kind_of(eng.provider()),
            &bin,
            &mut env,
        )
        .map_err(CortexError::NotAvailable)?;
        let parser = eng.parser();
        let label = eng.provider().label();
        let running = chat_runner::spawn(
            &bin,
            &args,
            &dir.to_string_lossy(),
            &env,
            self.cfg.kill_timeout,
        )
        .map_err(|e| CortexError::NotAvailable(format!("{label} failed to start: {e}")))?;
        // Running only once the process started: if the start fails the task closes (try_start).
        if let Some(t) = &task_id {
            let _ = self.tasks.transition(t, TaskStatus::Running, None);
        }
        let stop_now = {
            let mut inner = self.inner();
            match inner.active.get_mut(&up(&bot.id)) {
                Some(a) => {
                    a.control = Some(Arc::clone(&running.control));
                    a.stop_requested
                }
                None => false,
            }
        };
        if stop_now {
            running.control.stop();
        }
        let control = Arc::clone(&running.control);
        let weak = self.me.lock().map(|w| w.clone()).unwrap_or_default();
        let (name, step) = req.trigger.starter_detail(bot);
        self.hub.bot_started(
            &up(&bot.id),
            &format!("{} · {}", bot.name, req.trigger.label()),
            req.trigger.starter(&bot.id, &self.tasks),
            name,
            step,
            Arc::new(move || control.stop()),
        );
        // Counts in the budget as soon as it starts.
        let day = local_day(self.now());
        let started = self.now();
        let _ = self.store.update_state(&bot.id, |s| {
            *s.runs.entry(day.clone()).or_default() += 1;
            s.last_run_at = Some(super::store::secs_now());
        });
        let (bot, req, run_id) = (bot.clone(), req.clone(), run_id.to_string());
        let timeout = self.cfg.turn_timeout;
        let dog = self.watchdog(&bot, &server);
        std::thread::Builder::new()
            .name(format!("bot-{}", bot.id))
            .spawn(move || {
                let outcome = read_turn_watched(running, timeout, parser, dog);
                let calls = server.calls.lock().map(|c| c.clone()).unwrap_or_default();
                drop(server);
                if let Some(me) = weak.upgrade() {
                    me.log_mcp_calls(&bot, &outcome.mcp_calls, &extra);
                    me.after_run(&bot, &req, &run_id, started, outcome, calls, &extra);
                }
            })
            .map_err(|e| CortexError::io("bot thread", &e))?;
        Ok(())
    }

    /// T18b: the turn's MCP calls to the call log (never arguments or results).
    fn log_mcp_calls(&self, bot: &BotConfig, seen: &[SeenCall], extra: &TurnMcp) {
        if seen.is_empty() {
            return;
        }
        let calls = mcp_log::attribute(seen, "bot", &bot.id, None, &extra.targets);
        if let Ok(h) = self.host() {
            h.mcp_calls(&calls);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn after_run(
        &self,
        bot: &BotConfig,
        req: &RunRequest,
        run_id: &str,
        started: DateTime<Utc>,
        out: TurnOutcome,
        calls: Vec<String>,
        extra: &TurnMcp,
    ) {
        let ended = self.now();
        let ok = out.ok();
        let text = format!(
            "# {name} · {label}\n\n- Run: `{run_id}`\n- Start: {start}\n- End: {end}\n- Outcome: {outcome}\n- `cortex_*` tools: {calls}{mcp}\n\n## Request\n\n{prompt}\n\n## Answer\n\n{answer}\n{errors}",
            name = bot.name,
            label = req.trigger.label(),
            start = started.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S"),
            end = ended.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S"),
            outcome = out.describe(),
            calls = if calls.is_empty() { "none".into() } else { calls.join(", ") },
            mcp = mcp_summary(extra),
            prompt = req.prompt.trim(),
            answer = if out.text.trim().is_empty() { "*(no text)*".to_string() } else { out.text.trim().to_string() },
            errors = if out.errors.is_empty() { String::new() } else { format!("\n## Errors\n\n```\n{}\n```\n", out.errors.join("\n")) },
        );
        let _ = self
            .store
            .write_log(&bot.id, run_id, &local_day(started), &text);
        if let Some(minutes) = out.no_output {
            // T31b: stopped by the watchdog: one Attention naming engine and bot, not a failure.
            self.hub
                .bot_no_output(&up(&bot.id), &bot.name, bot.agent.provider.label(), minutes);
        } else if !ok {
            let reason = out
                .errors
                .first()
                .cloned()
                .unwrap_or_else(|| out.describe());
            self.hub.bot_failed(&bot.id, req.trigger.label(), &reason);
        } else {
            self.hub.attentions.resolve_source(
                crate::attentions::SourceType::Bot,
                &format!("{}:giro", up(&bot.id)),
            );
        }
        // Tasks: the recipient closes (if it did not with cortex_task_reply), the sender knows.
        if let Trigger::Task { task_id } = &req.trigger {
            if let Ok(t) = self.tasks.get(task_id) {
                if t.status == TaskStatus::Running {
                    let closed = if ok {
                        self.tasks.transition(
                            task_id,
                            TaskStatus::Done,
                            Some(out.text.trim().to_string()),
                        )
                    } else {
                        self.tasks
                            .transition(task_id, TaskStatus::Failed, Some(out.describe()))
                    };
                    if let Ok(t) = closed {
                        self.notify_sender(&t);
                    }
                }
            }
        }
        self.run_ended(req, Some(&out));
        self.finish_active(&bot.id, run_id);
    }

    /// T20b: the recipient closed the task with `cortex_task_reply`: the hook (a triage item becomes
    /// handled), then the sender knows. Only a reply counts: a turn that just ends does not.
    pub fn task_replied(&self, t: &Task) {
        let closed = self.on_task_closed.lock().ok().and_then(|g| g.clone());
        if let Some(f) = closed {
            f(t);
        }
        self.notify_sender(t);
    }

    /// The task is finished: a turn of the sender with the outcome (if it is a bot).
    pub fn notify_sender(&self, t: &Task) {
        if t.from.kind != PartyKind::Bot {
            return;
        }
        let Some(from) = t.from.id.clone() else {
            return;
        };
        let to_name =
            t.to.id
                .as_deref()
                .and_then(|id| self.store.get(id).ok())
                .map(|b| b.name)
                .unwrap_or_default();
        let prompt = format!(
            "The task “{}” (id {}) you had handed to “{}” is finished: {:?}.\n\nOutcome:\n{}",
            t.title,
            t.id,
            to_name,
            t.status,
            t.result.clone().unwrap_or_default()
        );
        let _ = self.request(RunRequest {
            bot_id: from,
            trigger: Trigger::TaskResult {
                task_id: t.id.clone(),
            },
            prompt,
        });
    }

    /// A new task: a turn of the recipient.
    pub fn task_created(&self, t: &Task) {
        let Some(to) = t.to.id.clone() else { return };
        let from = match t.from.kind {
            PartyKind::User => "from the user".to_string(),
            PartyKind::Bot => t
                .from
                .id
                .as_deref()
                .and_then(|id| self.store.get(id).ok())
                .map(|b| format!("from “{}”", b.name))
                .unwrap_or_default(),
        };
        let prompt = format!(
            "You received a task {from}: “{}” (id {}).\n\n{}\n\nWhen you are done close it with `cortex_task_reply`.",
            t.title, t.id, t.body
        );
        let req = RunRequest {
            bot_id: to,
            trigger: Trigger::Task {
                task_id: t.id.clone(),
            },
            prompt,
        };
        if let Err(e) = self.request(req.clone()) {
            self.close_task(&req, e.message());
        }
    }

    /* ---------- Chat col bot ---------- */

    /// The planner of bot chats (for `ChatStore::new_for_bots`): prepares the turn and holds the bot's
    /// slot until the end.
    pub fn chat_planner(self: &Arc<Self>) -> TurnPlanner {
        let weak = Arc::downgrade(self);
        Arc::new(
            move |req: &TurnPlanRequest| -> Result<TurnPlan, Vec<String>> {
                let Some(me) = weak.upgrade() else {
                    return Err(vec!["The bots are not ready.".into()]);
                };
                me.plan_chat(req).map_err(|e| vec![e.message().to_string()])
            },
        )
    }

    fn plan_chat(&self, req: &TurnPlanRequest) -> CortexResult<TurnPlan> {
        // T34 (H2b): the bot's settings as Cortex wrote them, even while another Full turn runs.
        crate::owned::verify(&self.data_dir);
        let bot = self.store.get(&req.owner_id)?;
        if bot.archived {
            return Err(CortexError::Conflict(format!(
                "“{}” is archived: restore it to write to it.",
                bot.name
            )));
        }
        if !bot.triggers.chat {
            return Err(CortexError::Conflict(format!(
                "“{}” does not answer in chat (the “chat” trigger is off in its settings).",
                bot.name
            )));
        }
        let cap = capability(bot.agent.provider);
        if !self.runs(bot.agent.provider) {
            return Err(CortexError::NotAvailable(
                cap.note
                    .unwrap_or_else(|| "Platform still to verify.".into()),
            ));
        }
        let run_id = crate::chat::model::new_id();
        {
            // I25: one turn per chat; the bot's background run and its other chats do not count.
            let mut inner = self.inner();
            if inner.chats.contains_key(&up(&req.chat_id)) {
                return Err(CortexError::Conflict(format!(
                    "“{}” is still answering in this chat: try again when it has finished.",
                    bot.name
                )));
            }
            inner.chats.insert(
                up(&req.chat_id),
                ChatActive {
                    bot_id: up(&bot.id),
                    run_id: run_id.clone(),
                },
            );
        }
        let made = (|| {
            let eng = self.engine(&bot)?;
            let dir = self.store.dir(&bot.id)?;
            let extra = self.engine_mcp(&bot, eng);
            let mut server =
                self.turn_server(&bot, &run_id, None, None, Some(up(&req.chat_id)), &extra)?;
            // T33b: the bot's own chat in Full (set by the bot, rechecked by the chat store before
            // the turn; checked again here): the T33 argv, the bot's own MCP servers kept.
            let full = req.mode == crate::chat::model::ChatMode::Full
                && mcp::full_by_bot(&bot, None).is_ok();
            let engine::Prepared { args, env } = if full {
                // T34 (H2a, M2): the sandbox keeps Bash out of every area (enabled or not), Cortex's
                // data and the bot's control files; Edit and Write are denied the same paths.
                let areas = self.all_area_dirs();
                let cortex = self.cortex_paths(&bot);
                let (allow, deny) = engine::claude_full_rules(&extra, &dir, &areas, &cortex);
                let settings = server.write_full_settings(
                    &allow,
                    &deny,
                    &engine::claude_full_paths(&dir, &areas, &cortex),
                )?;
                engine::Prepared {
                    args: self.full_arguments(
                        &bot,
                        &dir,
                        &req.message,
                        &server.config,
                        Some((&req.session_id, req.resume)),
                        &extra,
                        &settings,
                    ),
                    env: vec![],
                }
            } else {
                self.prepare_turn(
                    eng,
                    &bot,
                    &dir,
                    &req.message,
                    &server.config,
                    Some((&req.session_id, req.resume)),
                    &extra,
                )?
            };
            Ok::<_, CortexError>((server, args, env, extra, eng.parser(), full))
        })();
        let (server, args, engine_env, extra, parser, full) = match made {
            Ok(x) => x,
            Err(e) => {
                self.finish_chat(&req.chat_id, &run_id);
                return Err(e);
            }
        };
        self.changed();
        let _ = self
            .store
            .update_state(&bot.id, |s| s.last_run_at = Some(super::store::secs_now()));
        // T31b: the bot's own chat has the watchdog too (its Attention names the bot and engine).
        let hub = Arc::clone(&self.hub);
        let (who, name, engine) = (
            up(&bot.id),
            bot.name.clone(),
            bot.agent.provider.label().to_string(),
        );
        let watchdog = self.watchdog(&bot, &server).map(|dog| ChatWatchdog {
            dog,
            fired: Arc::new(move |m| hub.bot_no_output(&who, &name, &engine, m)),
        });
        let guard: PlanGuard = Box::new(ChatTurnGuard {
            runner: self.me.lock().map(|w| w.clone()).unwrap_or_default(),
            bot_id: up(&bot.id),
            bot_name: bot.name.clone(),
            run_id,
            chat_id: req.chat_id.clone(),
            prompt: req.message.clone(),
            started: self.now(),
            server: Some(server),
            mcp: mcp_summary(&extra),
            // T33b, T34 (H2b): a Full turn must not change the bot's own `bot.json` (its limits), nor
            // any Cortex-owned file that decides who may use Full.
            owned: full.then(|| crate::owned::begin(&self.data_dir)),
        });
        let mut env = extra.env().to_vec();
        env.extend(engine_env);
        Ok(TurnPlan {
            args,
            env,
            guard,
            mcp_targets: extra.targets.clone(),
            parser: (bot.agent.provider != super::model::Provider::Claude).then_some(parser),
            watchdog,
        })
    }
}

/// Holds the bot's slot and the `cortex_*` server for a chat turn; at the end of the turn writes the
/// log and frees the slot.
struct ChatTurnGuard {
    runner: Weak<BotRunner>,
    bot_id: String,
    bot_name: String,
    run_id: String,
    chat_id: String,
    prompt: String,
    started: DateTime<Utc>,
    server: Option<TurnServer>,
    /// T18b: the granted MCP servers line of the log.
    mcp: String,
    /// T33b, T34 (H2b): the guard of Cortex's own files during a Full turn (put back at the end).
    owned: Option<crate::owned::Guard>,
}

impl Drop for ChatTurnGuard {
    fn drop(&mut self) {
        let calls = self
            .server
            .as_ref()
            .and_then(|s| s.calls.lock().ok().map(|c| c.clone()))
            .unwrap_or_default();
        self.server.take();
        let Some(r) = self.runner.upgrade() else {
            return;
        };
        let restored = self.owned.take().map(|g| g.finish()).unwrap_or_default();
        if !restored.is_empty() {
            r.hub.attentions.raise(
                Attention::new(
                    AttentionKind::Info,
                    AttentionSource::new(SourceType::Bot, &format!("{}:config", self.run_id)),
                    &format!(
                        "“{}” changed Cortex's own files in a Full chat",
                        self.bot_name
                    ),
                    &crate::owned::report(&restored),
                )
                .bot(&self.bot_id),
            );
        }
        let text = format!(
            "# {} · chat\n\n- Run: `{}`\n- Chat: `chats/{}.json`\n- Start: {}\n- `cortex_*` tools: {}{}{}\n\n## Message\n\n{}\n\nThe answer is in the chat.\n",
            self.bot_name,
            self.run_id,
            self.chat_id,
            self.started.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S"),
            if calls.is_empty() { "none".into() } else { calls.join(", ") },
            self.mcp,
            if restored.is_empty() {
                String::new()
            } else {
                format!(
                    "\n- Cortex's own files changed during this Full turn, put back: {}.",
                    restored.join(", ")
                )
            },
            self.prompt.trim()
        );
        let _ = r
            .store
            .write_log(&self.bot_id, &self.run_id, &local_day(self.started), &text);
        let (chat, id) = (self.chat_id.clone(), self.run_id.clone());
        r.finish_chat(&chat, &id);
    }
}

/* ---------- Reading the automatic turn ---------- */

/// T18b: the log line of the granted MCP servers (names only, never values); empty without any.
fn mcp_summary(extra: &TurnMcp) -> String {
    let mut out = String::new();
    if !extra.targets.is_empty() {
        let names: Vec<String> = extra
            .targets
            .iter()
            .map(|t| {
                format!(
                    "{}{}",
                    t.server,
                    if t.read_only { " (read-only)" } else { "" }
                )
            })
            .collect();
        out.push_str(&format!("\n- MCP servers: {}", names.join(", ")));
    }
    for p in &extra.problems {
        out.push_str(&format!("\n- MCP server left out: {p}"));
    }
    out
}

#[derive(Debug, Default)]
pub struct TurnOutcome {
    pub text: String,
    pub errors: Vec<String>,
    pub exit_code: Option<i32>,
    pub signal: Option<i32>,
    pub is_error: bool,
    pub timed_out: bool,
    pub stopped: bool,
    /// T31b: stopped by the watchdog after that many minutes with no activity.
    pub no_output: Option<u32>,
    /// T18b: the MCP tool calls seen in the stream.
    pub mcp_calls: Vec<SeenCall>,
}

impl TurnOutcome {
    pub fn ok(&self) -> bool {
        !self.is_error && !self.timed_out && !self.stopped && self.exit_code == Some(0)
    }

    pub fn describe(&self) -> String {
        if self.timed_out {
            "stopped: too long".into()
        } else if let Some(m) = self.no_output {
            format!("stopped: no output for {m} min")
        } else if self.stopped {
            "stopped".into()
        } else if self.ok() {
            "completed".into()
        } else if let Some(c) = self.exit_code {
            format!("error (exit {c})")
        } else if let Some(s) = self.signal {
            format!("terminated by signal {s}")
        } else {
            "error".into()
        }
    }
}

pub fn read_turn(running: chat_runner::Running, timeout: Duration) -> TurnOutcome {
    read_turn_with(running, timeout, Box::new(engine::ClaudeLines))
}

/// T22a: an automatic turn read with the engine's parser.
pub fn read_turn_with(
    running: chat_runner::Running,
    timeout: Duration,
    parser: BoxedParser,
) -> TurnOutcome {
    read_turn_watched(running, timeout, parser, None)
}

/// T31b: the same, with the bot watchdog (`None`: off): no activity for its minutes → `stop()`,
/// `no_output` set.
pub fn read_turn_watched(
    running: chat_runner::Running,
    timeout: Duration,
    mut parser: BoxedParser,
    mut dog: Option<Watchdog>,
) -> TurnOutcome {
    let mut out = TurnOutcome::default();
    let mut streamed = String::new();
    let mut final_text: Option<String> = None;
    let deadline = std::time::Instant::now() + timeout;
    let mut eof = false;
    let mut exited = false;
    let mut plain: Vec<String> = vec![];
    let mut tracker = CallTracker::default();
    while !(eof && exited) {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        let stopping = out.timed_out || out.no_output.is_some();
        if left.is_zero() && !stopping {
            out.timed_out = true;
            running.control.stop();
        }
        if !stopping && !exited {
            if let Some(d) = dog.as_mut() {
                if d.expired() {
                    out.no_output = Some(d.minutes());
                    running.control.stop();
                }
            }
        }
        let stopping = out.timed_out || out.no_output.is_some();
        let wait = match (&dog, stopping) {
            (_, true) => Duration::from_secs(5),
            (Some(d), false) => left.min(d.poll),
            (None, false) => left,
        };
        let msg = running.rx.recv_timeout(wait);
        if let (Ok(RunMsg::Line(_)), Some(d)) = (&msg, dog.as_mut()) {
            d.activity();
        }
        match msg {
            Ok(RunMsg::Line(l)) => match parser.classify(&l) {
                stream::StreamLine::Events(events) => {
                    for e in events {
                        tracker.observe(&e);
                        match e {
                            StreamEvent::TextDelta(t) => streamed.push_str(&t),
                            StreamEvent::AssistantText(t) => final_text = Some(t),
                            StreamEvent::Result(r) => {
                                out.is_error |= r.is_error;
                                out.errors.extend(r.errors);
                                if let Some(t) = r.text {
                                    final_text = Some(t);
                                }
                            }
                            StreamEvent::ApiError { text, .. } => out.errors.push(text),
                            _ => {}
                        }
                    }
                }
                stream::StreamLine::Plain => plain.push(l),
                _ => {}
            },
            Ok(RunMsg::Eof) => eof = true,
            Ok(RunMsg::Exited { code, signal }) => {
                exited = true;
                out.exit_code = code;
                out.signal = signal;
            }
            Ok(RunMsg::ContinueWaiting) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if stopping {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    out.stopped = running.control.stopped_killed().0 && !out.timed_out;
    if let Some(m) = out.no_output {
        out.errors
            .push(format!("No output for {m} min: the turn was stopped."));
    }
    out.mcp_calls = tracker.finish();
    out.text = final_text.unwrap_or(streamed);
    if !out.ok() {
        out.errors.extend(plain.into_iter().rev().take(5).rev());
    }
    out
}
