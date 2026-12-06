//! I giri dei bot (spec bot §6.1, §7, §8; T5 «Rust»).
//!
//! **Un turno** = un processo non interattivo della piattaforma (oggi solo Claude Code: le altre
//! si scelgono ma non girano finché il loro adattatore non è verificato), con cartella di lavoro
//! `bots/<slug>/`, SOUL + MEMORY + istruzioni + riassunto dello stato nel prompt di sistema,
//! `--mcp-config` con il server `cortex_*` del solo turno (`--strict-mcp-config`: nessun altro
//! server), strumenti `Read Glob Grep` (sola lettura, cartelle dei progetti abilitati con
//! `--add-dir`), nessun `Bash`, `Edit`, `Write`.
//!
//! **Prima di partire** (giri automatici: orari, compiti, «Esegui ora»): bot non in pausa né
//! archiviato, budget giornaliero, al massimo un turno per bot e, per ogni progetto abilitato,
//! non oltre i «bot contemporanei» del progetto. Altrimenti il giro va **in coda** (FIFO; un orario
//! si accoda una volta sola) e parte quando si libera un posto. Le chat col bot non hanno budget
//! (le chiedi tu), ma un bot già al lavoro risponde «sta lavorando».
//!
//! Ogni giro scrive `registro/<data>-<runId>.md`; un fallimento diventa un'Attenzione.

use super::mcp::{self, BotHost, McpServer, TurnServer};
use super::model::{capability, BotConfig, PermissionMode, MEMORY_FILE, SOUL_FILE};
use super::schedule::local_day;
use super::store::BotStore;
use crate::chat::runner::{self as chat_runner, ProcControl, RunMsg};
use crate::chat::store::{PlanGuard, TurnPlan, TurnPlanRequest, TurnPlanner};
use crate::chat::stream::{self, StreamEvent};
use crate::error::{CortexError, CortexResult};
use crate::hub::Hub;
use crate::running::{RunningKind, Starter};
use crate::tasks::{PartyKind, Task, TaskStatus, TaskStore};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

pub type Clock = Arc<dyn Fn() -> DateTime<Utc> + Send + Sync>;
pub type OnChanged = Arc<dyn Fn() + Send + Sync>;
/// T7: un giro è finito (`Some`) o non partirà più (`None`: tolto dalla coda, avvio fallito).
pub type OnRunEnd = Arc<dyn Fn(&RunRequest, Option<&TurnOutcome>) + Send + Sync>;

/// Strumenti di Claude per il turno del bot: sola lettura più i `cortex_*`.
pub const BOT_TOOLS: [&str; 3] = ["Read", "Glob", "Grep"];
pub const BOT_DISALLOWED: [&str; 7] = [
    "Bash",
    "Edit",
    "Write",
    "MultiEdit",
    "NotebookEdit",
    "WebFetch",
    "WebSearch",
];
/// Testo massimo di MEMORY.md e delle istruzioni nel prompt (oltre si tronca nel prompt, mai nel file).
const PROMPT_FILE_LIMIT: usize = 48 * 1024;

#[derive(Clone)]
pub struct RunnerConfig {
    /// `None` = `CORTEX_CLAUDE_BIN`, poi `claude` nel PATH della shell di login.
    pub claude_bin: Option<PathBuf>,
    pub env: Vec<(String, String)>,
    pub kill_timeout: Duration,
    /// L'eseguibile del relay MCP (`--cortex-mcp`): l'app stessa.
    pub relay: Option<PathBuf>,
    pub clock: Clock,
    /// Un giro automatico che non finisce entro tanto viene fermato.
    pub turn_timeout: Duration,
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
        }
    }
}

/// Perché parte un giro.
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
    /// T7: un passo di una pipeline eseguito da questo bot.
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
            Trigger::Schedule { .. } => "giro pianificato",
            Trigger::Task { .. } => "compito ricevuto",
            Trigger::TaskResult { .. } => "esito di un compito",
            Trigger::Manual => "giro a mano",
            Trigger::Pipeline { .. } => "passo di una pipeline",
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
    /// Già in coda (un orario si accoda una volta sola).
    AlreadyQueued,
}

/// «Bot contemporanei: N di M · in coda: K» di un progetto.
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
    /// «Ferma» arrivato mentre il processo partiva ancora: si ferma appena c'è.
    stop_requested: bool,
    /// Turno di chat: la chat (la ferma il `ChatStore` dei bot).
    chat_id: Option<String>,
}

#[derive(Default)]
struct Inner {
    active: HashMap<String, Active>,
    queue: VecDeque<RunRequest>,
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
        });
        *r.me.lock().unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(&r);
        r
    }

    pub fn set_host(&self, host: Arc<dyn BotHost>) {
        *self.host.lock().unwrap_or_else(|e| e.into_inner()) = Some(host);
    }

    pub fn set_on_changed(&self, f: OnChanged) {
        *self.on_changed.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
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
            .ok_or_else(|| CortexError::NotAvailable("I bot non sono pronti.".into()))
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

    /* ---------- Stato per la UI ---------- */

    pub fn is_active(&self, bot_id: &str) -> bool {
        self.inner().active.contains_key(&up(bot_id))
    }

    /// La chat in cui il bot sta rispondendo, se è un turno di chat.
    pub fn active_chat(&self, bot_id: &str) -> Option<String> {
        self.inner()
            .active
            .get(&up(bot_id))
            .and_then(|a| a.chat_id.clone())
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

    /// Un giro automatico (orario, compito, esito, a mano). Le chat passano dal planner.
    pub fn request(&self, req: RunRequest) -> CortexResult<RequestOutcome> {
        let bot = self.store.get(&req.bot_id)?;
        if bot.archived {
            return Err(CortexError::Conflict(format!(
                "«{}» è archiviato.",
                bot.name
            )));
        }
        if bot.paused {
            return Err(CortexError::Conflict(format!("«{}» è in pausa.", bot.name)));
        }
        if self.globally_paused(&req) {
            return Err(CortexError::Conflict(
                "«Pausa bot» è accesa: partono solo i giri chiesti a mano.".into(),
            ));
        }
        let cap = capability(bot.agent.provider);
        if !cap.runs {
            let why = cap
                .note
                .clone()
                .unwrap_or_else(|| "piattaforma da verificare".into());
            self.hub.bot_failed(
                &bot.id,
                req.trigger.label(),
                &format!("{why} Il giro non è partito."),
            );
            return Err(CortexError::NotAvailable(why));
        }
        // Budget giornaliero dei giri automatici (le chat non contano).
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
                "Budget giornaliero esaurito ({} giri): il {} non è partito. Riparte domani, o alza il budget nelle impostazioni del bot.",
                bot.daily_budget.runs,
                req.trigger.label()
            );
            self.hub.bot_failed(&bot.id, "budget giornaliero", &msg);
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

    /// Si può partire? Un turno per bot; per ogni progetto abilitato, posti liberi.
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

    /// Parte subito se c'è posto (e prende il posto), altrimenti `None`.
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
                    chat_id: None,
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

    /// Fa partire i giri in coda che hanno posto, nell'ordine d'arrivo.
    pub fn pump(&self) {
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
                self.close_task(&req, &format!("«{}» è in pausa o archiviato.", bot.name));
                continue;
            }
            if !self.task_still_open(&req) {
                continue;
            }
            let _ = self.try_start(&req, &bot);
        }
    }

    /// «Pausa bot» globale: ferma orari, compiti ed esiti; «Esegui ora» resta.
    fn globally_paused(&self, req: &RunRequest) -> bool {
        !matches!(req.trigger, Trigger::Manual) && self.store.global().paused
    }

    /// Ferma il giro di un bot (o toglie i suoi dalla coda).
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
                "Giro tolto dalla coda (bot fermato, in pausa o archiviato).",
            );
            self.run_ended(r, None);
        }
        if let Some(c) = control {
            c.stop();
        }
        self.changed();
    }

    /// Un giro per un compito che non partirà: il compito si chiude e il mittente lo sa.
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

    /// Un giro accodato per un compito già chiuso (es. con `cortex_task_reply` in un altro turno)
    /// non parte: niente budget sprecato.
    fn task_still_open(&self, req: &RunRequest) -> bool {
        match &req.trigger {
            Trigger::Task { task_id } => self
                .tasks
                .get(task_id)
                .is_ok_and(|t| t.status == TaskStatus::Queued),
            _ => true,
        }
    }

    /// All'uscita dell'app.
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

    /* ---------- Il turno ---------- */

    fn relay(&self) -> CortexResult<PathBuf> {
        self.cfg.relay.clone().ok_or_else(|| {
            CortexError::NotAvailable(
                "Eseguibile di Cortex non trovato: niente server cortex_*.".into(),
            )
        })
    }

    /// Server `cortex_*` del turno.
    fn turn_server(
        &self,
        bot: &BotConfig,
        run_id: &str,
        task: Option<String>,
        chain_parent: Option<String>,
    ) -> CortexResult<TurnServer> {
        let server = Arc::new(McpServer {
            bot_id: up(&bot.id),
            run_id: run_id.into(),
            current_task: task,
            chain_parent,
            store: Arc::clone(&self.store),
            tasks: Arc::clone(&self.tasks),
            hub: Arc::clone(&self.hub),
            host: self.host()?,
        });
        TurnServer::start(&mcp::run_dir(&self.data_dir), &self.relay()?, server)
    }

    /// Il prompt di sistema: SOUL, MEMORY, istruzioni, stato di Cortex, regole.
    pub fn system_prompt(&self, bot: &BotConfig, dir: &Path) -> String {
        let read = |p: PathBuf| std::fs::read_to_string(p).unwrap_or_default();
        let clip = |s: String| -> String {
            if s.len() > PROMPT_FILE_LIMIT {
                let mut end = PROMPT_FILE_LIMIT;
                while !s.is_char_boundary(end) {
                    end -= 1;
                }
                format!(
                    "{}\n[… troncato nel prompt: il file è più lungo]",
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
            "Sei «{name}», un bot di Cortex. Ti chiami così e parli in italiano.\n\
             Lavori con la cartella `{dir}` come cartella di lavoro. Puoi leggere i file dei progetti abilitati (Read, Glob, Grep) ma non scriverli: per agire usi solo gli strumenti `cortex_*`, che Cortex controlla (progetto abilitato? modalità?). Per modificare file lanci una Sessione (worktree), mai la cartella principale. Niente sudo, niente push, niente segreti.\n\
             Modalità di permesso: {mode}.{mode_help}\n\
             Per ricordare qualcosa usa `cortex_remember`; per passare un compito a un altro bot `cortex_handoff`; per chiudere un compito ricevuto `cortex_task_reply`.\n\n\
             # SOUL.md\n\n{soul}\n\n# MEMORY.md\n\n{memory}\n{instr}\n# Stato di Cortex (adesso)\n\n{state}",
            name = bot.name,
            dir = dir.display(),
            mode = bot.permission_mode.label(),
            mode_help = match bot.permission_mode {
                PermissionMode::Ask => " Non lanci niente da solo: proponi (`cortex_propose`) e aspetti il sì.",
                PermissionMode::AcceptEdits => " Lanci da solo chat, terminali e Sessioni nei progetti abilitati; le modifiche ai file solo nel worktree di una Sessione; l'unione aspetta l'utente.",
                PermissionMode::ApproveForMe => " Come «Accetta modifiche», e puoi unire le Sessioni che hai lanciato tu.",
                PermissionMode::FullAccess => " Lanci da solo e puoi unire le Sessioni; anche nella cartella principale.",
            },
            soul = soul.trim_end(),
            memory = memory.trim_end(),
            instr = if instructions.is_empty() { String::new() } else { format!("\n# Istruzioni\n{instructions}") },
            state = self.state_summary(bot),
        )
    }

    /// Il riassunto dello stato: progetti (tutti, con quelli abilitati), compiti aperti, proposte
    /// decise di recente.
    pub fn state_summary(&self, bot: &BotConfig) -> String {
        let mut out = String::new();
        if let Ok(host) = self.host() {
            out.push_str("Progetti:\n");
            let projects = host.projects();
            if projects.is_empty() {
                out.push_str("- nessuno\n");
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
                    "- {} (id {}) · {}{} · {} chat, {} terminali, {} Sessioni\n",
                    p.name,
                    p.id,
                    if enabled {
                        "abilitato"
                    } else {
                        "non abilitato (solo lettura dello stato)"
                    },
                    if p.missing {
                        " · cartella mancante"
                    } else {
                        ""
                    },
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
            out.push_str("\nCompiti aperti per te:\n");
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
                out.push_str("\nLe tue proposte decise di recente:\n");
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

    /// Argomenti di Claude Code per un turno del bot.
    pub fn arguments(
        &self,
        bot: &BotConfig,
        dir: &Path,
        prompt: &str,
        mcp_config: &Path,
        session: Option<(&str, bool)>,
    ) -> Vec<String> {
        let mut args: Vec<String> = vec![
            "-p".into(),
            chat_runner::safe_prompt(prompt),
            "--output-format".into(),
            "stream-json".into(),
            "--verbose".into(),
            "--include-partial-messages".into(),
        ];
        if let Some((sid, resume)) = session {
            args.push(if resume { "--resume" } else { "--session-id" }.into());
            args.push(sid.into());
        }
        args.extend([
            "--append-system-prompt".into(),
            self.system_prompt(bot, dir),
            "--permission-mode".into(),
            "default".into(),
            "--setting-sources".into(),
            chat_runner::USER_SETTING_SOURCES.into(),
            "--mcp-config".into(),
            mcp_config.to_string_lossy().into_owned(),
            "--strict-mcp-config".into(),
            "--tools".into(),
            BOT_TOOLS.join(","),
            "--allowedTools".into(),
            format!("{} mcp__{}", BOT_TOOLS.join(" "), mcp::SERVER_NAME),
            "--disallowedTools".into(),
            BOT_DISALLOWED.join(" "),
        ]);
        if let Ok(host) = self.host() {
            for p in host.projects() {
                if bot.is_enabled_on(&p.id) && !p.missing {
                    args.push("--add-dir".into());
                    args.push(p.root_path);
                }
            }
        }
        if let Some(m) = bot
            .agent
            .model
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
        {
            args.push("--model".into());
            args.push(m.into());
        }
        args
    }

    fn bin(&self) -> CortexResult<PathBuf> {
        chat_runner::resolve_claude(self.cfg.claude_bin.as_deref())
            .map_err(|s| CortexError::NotAvailable(format!("Claude Code non trovato: {s}.")))
    }

    /// Un giro automatico: processo, lettura, registro, compiti.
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
        let server = self.turn_server(bot, run_id, task_id.clone(), chain)?;
        let args = self.arguments(bot, &dir, &req.prompt, &server.config, None);
        let bin = self.bin()?;
        let running = chat_runner::spawn(
            &bin,
            &args,
            &dir.to_string_lossy(),
            &self.cfg.env,
            self.cfg.kill_timeout,
        )
        .map_err(|e| {
            CortexError::NotAvailable(format!("Avvio di Claude Code non riuscito: {e}"))
        })?;
        // In corso solo a processo partito: se l'avvio fallisce il compito si chiude (try_start).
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
        // Conta nel budget appena parte.
        let day = local_day(self.now());
        let started = self.now();
        let _ = self.store.update_state(&bot.id, |s| {
            *s.runs.entry(day.clone()).or_default() += 1;
            s.last_run_at = Some(super::store::secs_now());
        });
        let (bot, req, run_id) = (bot.clone(), req.clone(), run_id.to_string());
        let timeout = self.cfg.turn_timeout;
        std::thread::Builder::new()
            .name(format!("bot-{}", bot.id))
            .spawn(move || {
                let outcome = read_turn(running, timeout);
                let calls = server.calls.lock().map(|c| c.clone()).unwrap_or_default();
                drop(server);
                if let Some(me) = weak.upgrade() {
                    me.after_run(&bot, &req, &run_id, started, outcome, calls);
                }
            })
            .map_err(|e| CortexError::io("thread del bot", &e))?;
        Ok(())
    }

    fn after_run(
        &self,
        bot: &BotConfig,
        req: &RunRequest,
        run_id: &str,
        started: DateTime<Utc>,
        out: TurnOutcome,
        calls: Vec<String>,
    ) {
        let ended = self.now();
        let ok = out.ok();
        let text = format!(
            "# {name} · {label}\n\n- Giro: `{run_id}`\n- Inizio: {start}\n- Fine: {end}\n- Esito: {esito}\n- Strumenti `cortex_*`: {calls}\n\n## Richiesta\n\n{prompt}\n\n## Risposta\n\n{answer}\n{errors}",
            name = bot.name,
            label = req.trigger.label(),
            start = started.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S"),
            end = ended.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S"),
            esito = out.describe(),
            calls = if calls.is_empty() { "nessuno".into() } else { calls.join(", ") },
            prompt = req.prompt.trim(),
            answer = if out.text.trim().is_empty() { "*(nessun testo)*".to_string() } else { out.text.trim().to_string() },
            errors = if out.errors.is_empty() { String::new() } else { format!("\n## Errori\n\n```\n{}\n```\n", out.errors.join("\n")) },
        );
        let _ = self
            .store
            .write_log(&bot.id, run_id, &local_day(started), &text);
        if !ok {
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
        // Compiti: il destinatario chiude (se non l'ha fatto con cortex_task_reply), il mittente sa.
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

    /// Il compito è finito: un turno del mittente con l'esito (se è un bot).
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
            "Il compito «{}» (id {}) che avevi passato a «{}» è finito: {:?}.\n\nEsito:\n{}",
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

    /// Un compito nuovo: un turno del destinatario.
    pub fn task_created(&self, t: &Task) {
        let Some(to) = t.to.id.clone() else { return };
        let from = match t.from.kind {
            PartyKind::User => "da te".to_string(),
            PartyKind::Bot => t
                .from
                .id
                .as_deref()
                .and_then(|id| self.store.get(id).ok())
                .map(|b| format!("da «{}»", b.name))
                .unwrap_or_default(),
        };
        let prompt = format!(
            "Hai ricevuto un compito {from}: «{}» (id {}).\n\n{}\n\nQuando hai finito chiudilo con `cortex_task_reply`.",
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

    /// Il planner delle chat dei bot (per `ChatStore::new_for_bots`): prepara il turno e tiene il
    /// posto del bot fino alla fine.
    pub fn chat_planner(self: &Arc<Self>) -> TurnPlanner {
        let weak = Arc::downgrade(self);
        Arc::new(
            move |req: &TurnPlanRequest| -> Result<TurnPlan, Vec<String>> {
                let Some(me) = weak.upgrade() else {
                    return Err(vec!["I bot non sono pronti.".into()]);
                };
                me.plan_chat(req).map_err(|e| vec![e.message().to_string()])
            },
        )
    }

    fn plan_chat(&self, req: &TurnPlanRequest) -> CortexResult<TurnPlan> {
        let bot = self.store.get(&req.owner_id)?;
        if bot.archived {
            return Err(CortexError::Conflict(format!(
                "«{}» è archiviato: ripristinalo per scrivergli.",
                bot.name
            )));
        }
        if !bot.triggers.chat {
            return Err(CortexError::Conflict(format!(
                "«{}» non risponde in chat (trigger «chat» spento nelle impostazioni).",
                bot.name
            )));
        }
        let cap = capability(bot.agent.provider);
        if !cap.runs {
            return Err(CortexError::NotAvailable(
                cap.note
                    .unwrap_or_else(|| "Piattaforma da verificare.".into()),
            ));
        }
        let run_id = crate::chat::model::new_id();
        {
            let mut inner = self.inner();
            if inner.active.contains_key(&up(&bot.id)) {
                return Err(CortexError::Conflict(format!(
                    "«{}» sta già lavorando: riprova quando ha finito.",
                    bot.name
                )));
            }
            inner.active.insert(
                up(&bot.id),
                Active {
                    run_id: run_id.clone(),
                    projects: vec![],
                    control: None,
                    stop_requested: false,
                    chat_id: Some(req.chat_id.clone()),
                },
            );
        }
        let made = (|| {
            let dir = self.store.dir(&bot.id)?;
            let server = self.turn_server(&bot, &run_id, None, None)?;
            let args = self.arguments(
                &bot,
                &dir,
                &req.message,
                &server.config,
                Some((&req.session_id, req.resume)),
            );
            Ok::<_, CortexError>((server, args))
        })();
        let (server, args) = match made {
            Ok(x) => x,
            Err(e) => {
                self.finish_active(&bot.id, &run_id);
                return Err(e);
            }
        };
        self.changed();
        let _ = self
            .store
            .update_state(&bot.id, |s| s.last_run_at = Some(super::store::secs_now()));
        let guard: PlanGuard = Box::new(ChatTurnGuard {
            runner: self.me.lock().map(|w| w.clone()).unwrap_or_default(),
            bot_id: up(&bot.id),
            bot_name: bot.name.clone(),
            run_id,
            chat_id: req.chat_id.clone(),
            prompt: req.message.clone(),
            started: self.now(),
            server: Some(server),
        });
        Ok(TurnPlan {
            args,
            env: vec![],
            guard,
        })
    }
}

/// Tiene il posto del bot e il server `cortex_*` per un turno di chat; a fine turno scrive il
/// registro e libera il posto.
struct ChatTurnGuard {
    runner: Weak<BotRunner>,
    bot_id: String,
    bot_name: String,
    run_id: String,
    chat_id: String,
    prompt: String,
    started: DateTime<Utc>,
    server: Option<TurnServer>,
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
        let text = format!(
            "# {} · chat\n\n- Giro: `{}`\n- Chat: `chats/{}.json`\n- Inizio: {}\n- Strumenti `cortex_*`: {}\n\n## Messaggio\n\n{}\n\nLa risposta è nella chat.\n",
            self.bot_name,
            self.run_id,
            self.chat_id,
            self.started.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S"),
            if calls.is_empty() { "nessuno".into() } else { calls.join(", ") },
            self.prompt.trim()
        );
        let _ = r
            .store
            .write_log(&self.bot_id, &self.run_id, &local_day(self.started), &text);
        let (b, id) = (self.bot_id.clone(), self.run_id.clone());
        r.finish_active(&b, &id);
    }
}

/* ---------- Lettura del turno automatico ---------- */

#[derive(Debug, Default)]
pub struct TurnOutcome {
    pub text: String,
    pub errors: Vec<String>,
    pub exit_code: Option<i32>,
    pub signal: Option<i32>,
    pub is_error: bool,
    pub timed_out: bool,
    pub stopped: bool,
}

impl TurnOutcome {
    pub fn ok(&self) -> bool {
        !self.is_error && !self.timed_out && !self.stopped && self.exit_code == Some(0)
    }

    pub fn describe(&self) -> String {
        if self.timed_out {
            "fermato: troppo lungo".into()
        } else if self.stopped {
            "fermato".into()
        } else if self.ok() {
            "completato".into()
        } else if let Some(c) = self.exit_code {
            format!("errore (uscita {c})")
        } else if let Some(s) = self.signal {
            format!("terminato dal segnale {s}")
        } else {
            "errore".into()
        }
    }
}

pub fn read_turn(running: chat_runner::Running, timeout: Duration) -> TurnOutcome {
    let mut out = TurnOutcome::default();
    let mut streamed = String::new();
    let mut final_text: Option<String> = None;
    let deadline = std::time::Instant::now() + timeout;
    let mut eof = false;
    let mut exited = false;
    let mut plain: Vec<String> = vec![];
    while !(eof && exited) {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() && !out.timed_out {
            out.timed_out = true;
            running.control.stop();
        }
        match running.rx.recv_timeout(if out.timed_out {
            Duration::from_secs(5)
        } else {
            left
        }) {
            Ok(RunMsg::Line(l)) => match stream::classify(&l) {
                stream::StreamLine::Events(events) => {
                    for e in events {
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
                if out.timed_out {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    out.stopped = running.control.stopped_killed().0 && !out.timed_out;
    out.text = final_text.unwrap_or(streamed);
    if !out.ok() {
        out.errors.extend(plain.into_iter().rev().take(5).rev());
    }
    out
}
