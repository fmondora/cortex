//! Terminali dei progetti (porta di `TerminalStore.swift`): record per progetto in
//! `terminals/<projectID>.json`, processi vivi, attività, lock di scrittura. Dopo il riavvio
//! dell'app un terminale compare «terminato» e si riapre con un nuovo processo (Claude con
//! `--resume` se la sessione è stata usata). La scomparsa della vista non termina mai il processo.

use super::activity::{Effects, Event, Phase, TerminalActivity};
use super::command::{self, BuildInput, ClaudeRenderer};
use super::model::*;
use crate::agents::AgentStore;
use crate::chat::model::{iso_secs, ChatWorkspace};
use crate::chat::store::ProjectRef;
use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use crate::hub::Hub;
use crate::json_io;
use crate::lock::{EditLock, LockGuard, LockOwner};
use crate::pty::{PtyEvent, PtyOptions, PtyProcess};
use crate::running::{RunningKind, Starter};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Byte verso la vista del terminale (il `Channel` dell'apertura).
pub type Sink = Arc<dyn Fn(Vec<u8>) + Send + Sync>;
/// `terminal-activity { id, kind }` (kind: `bell`, `silence8s`, `exited`).
pub type OnActivity = Arc<dyn Fn(&str, &str) + Send + Sync>;
/// `terminals-changed { projectId }`.
pub type OnChanged = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum TerminalStatus {
    /// Dal riavvio dell'app: nessun processo («Riapri»).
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
            TerminalStatus::NotStarted => "terminato".into(),
            TerminalStatus::Running => "in esecuzione".into(),
            TerminalStatus::Waiting => "in attesa di te".into(),
            TerminalStatus::Exited { code: Some(c) } => format!("terminato (codice {c})"),
            TerminalStatus::Exited { code: None } => "terminato (segnale)".into(),
            TerminalStatus::Failed { .. } => "non avviato".into(),
        }
    }

    pub fn is_live(&self) -> bool {
        matches!(self, TerminalStatus::Running | TerminalStatus::Waiting)
    }
}

/// Un terminale per l'IPC: il record (chiavi Swift) più lo stato del processo.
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
    /// Ambiente di base (`None` = quello del processo).
    pub base_env: Option<BTreeMap<String, String>>,
    /// Intervallo fra SIGHUP, SIGTERM e SIGKILL.
    pub termination_interval: Duration,
    pub pty: PtyOptions,
    pub app_version: String,
    /// Attesa dopo i due Ctrl+C a Claude prima dei segnali (spec bot §12.3).
    pub claude_grace: Duration,
}

impl Default for TerminalConfig {
    fn default() -> Self {
        TerminalConfig {
            base_env: None,
            termination_interval: Duration::from_secs(2),
            pty: PtyOptions::default(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            claude_grace: Duration::from_secs(2),
        }
    }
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
}

#[derive(Default)]
struct Inner {
    records: HashMap<String, Vec<TerminalRecord>>,
    runtimes: HashMap<String, Runtime>,
    warnings: HashMap<String, String>,
    closing: std::collections::HashSet<String>,
    pending_notices: HashMap<String, Vec<String>>,
    /// Avvii in corso: un secondo avvio dello stesso terminale è rifiutato.
    starting: std::collections::HashSet<String>,
    generation: u64,
}

/// Toglie il terminale dagli avvii in corso all'uscita da `start`, in ogni caso.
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
    /// Attenzioni e «In esecuzione» (T3); senza, i terminali vanno lo stesso.
    hub: Mutex<Option<Arc<Hub>>>,
}

pub fn conflict_message(owner: &LockOwner) -> String {
    match owner.kind.as_str() {
        "chat" => format!(
            "Un'altra chat sta scrivendo in questa cartella («{}»): avviare comunque?",
            owner.title
        ),
        "sessione" => format!(
            "La sessione «{}» ha un agente al lavoro in questa cartella: avviare comunque?",
            owner.title
        ),
        _ => format!(
            "Il terminale «{}» ha un agente al lavoro in questa cartella: avviare comunque?",
            owner.title
        ),
    }
}

pub fn close_confirmation(running: bool) -> Option<&'static str> {
    running.then_some("Il programma è ancora in esecuzione: chiuderlo?")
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
        })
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
                    "I terminali sono stati scritti da una versione più recente di Cortex: il file è stato lasciato com'è.".into()
                } else {
                    format!("I terminali sono stati scritti da una versione più recente di Cortex: il file è stato messo da parte in {b}.")
                }
            });
            return (vec![], Some(w));
        }
        match serde_json::from_slice::<TerminalsFile>(&bytes) {
            Ok(f) => (f.terminals, None),
            Err(_) => {
                let w = set_aside(format!("corrotto-{stamp}"), &|b| {
                    if b.is_empty() {
                        "Il file dei terminali non era leggibile: lasciato com'è.".into()
                    } else {
                        format!(
                            "Il file dei terminali non era leggibile ed è stato rinominato in {b}."
                        )
                    }
                });
                (vec![], Some(w))
            }
        }
    }

    /// Carica i terminali del progetto (una volta).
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

    /// Il file come lo scrive Swift: ordinati per (createdAt, id), `.withoutEscapingSlashes`.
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
            std::fs::create_dir_all(dir).map_err(|e| CortexError::io("cartella terminals", &e))?;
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

    /* ---------- Impostazioni ---------- */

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

    /// I terminali del progetto, dal più recente.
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
            .ok_or_else(|| CortexError::NotFound("Terminale non trovato.".into()))
    }

    /// Terminali con un processo vivo.
    pub fn live_count(&self) -> usize {
        let inner = self.inner();
        inner
            .runtimes
            .values()
            .filter(|r| matches!(r.state, RunState::Running))
            .count()
    }

    /* ---------- Creazione e avvio ---------- */

    /// Nuovo terminale, avviato subito nella griglia `cols`×`rows` (quella vera della vista).
    /// Un agente in uno spazio già in scrittura chiede prima conferma (`force` = confermato):
    /// senza conferma non si crea nulla.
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
        self.gate.check()?;
        self.ensure_loaded(&project.id);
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
            TerminalRecord {
                id: crate::chat::model::new_id(),
                project_id: project.id.to_uppercase(),
                title: TerminalRecord::default_title(program, &existing),
                program,
                workspace,
                claude_session_id: (program == TerminalProgram::Claude)
                    .then(|| uuid::Uuid::new_v4().to_string().to_lowercase()),
                claude_session_used: false,
                created_at: now,
                last_activity: now,
            }
        };
        self.inner()
            .records
            .entry(project.id.to_uppercase())
            .or_default()
            .push(record.clone());
        self.save(&project.id)?;
        self.changed(&project.id);
        if let Err(e) = self.start(project, &record.id, cols, rows, true, sink) {
            // Non partito: niente record orfani.
            {
                let mut inner = self.inner();
                inner.runtimes.remove(&record.id);
                inner.pending_notices.remove(&record.id);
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

    /// Worktree sparito (Sessione scartata, unita, cartella cancellata): si torna alla cartella
    /// principale con un avviso nel terminale.
    fn validate_workspace(&self, id: &str) {
        let Some(record) = self.record(id) else {
            return;
        };
        let Some(sid) = record.workspace.session_id.clone() else {
            return;
        };
        let ok = match crate::sessions::load(&self.data_dir) {
            Some(sessions) => {
                let s = sessions.iter().find(|s| s.id == sid);
                let path = s
                    .map(|s| s.worktree_path.clone())
                    .or_else(|| record.workspace.path.clone())
                    .unwrap_or_default();
                s.is_some_and(|s| s.status != "completed") && Path::new(&path).is_dir()
            }
            // sessions.json assente o illeggibile: si guarda solo se la cartella c'è ancora.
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
        let title = record.workspace.title.unwrap_or_else(|| "sessione".into());
        self.inner()
            .pending_notices
            .entry(id.into())
            .or_default()
            .push(format!(
            "Il worktree «{title}» non esiste più: il terminale riparte nella cartella principale."
        ));
    }

    fn base_env(&self) -> BTreeMap<String, String> {
        self.config
            .base_env
            .clone()
            .unwrap_or_else(|| std::env::vars().collect())
    }

    fn fail(&self, id: &str, program: TerminalProgram, path: &str, message: String) -> CortexError {
        let mut inner = self.inner();
        inner.generation += 1;
        let generation = inner.generation;
        inner.runtimes.insert(
            id.into(),
            Runtime {
                state: RunState::Failed(message.clone()),
                program,
                working_path: path.into(),
                process: None,
                lock: None,
                activity: TerminalActivity::default(),
                sink: None,
                generation,
            },
        );
        CortexError::NotAvailable(message)
    }

    /// Avvia il processo del terminale (fermo) nel suo spazio di lavoro.
    pub fn start(
        self: &Arc<Self>,
        project: &ProjectRef,
        id: &str,
        cols: u16,
        rows: u16,
        force: bool,
        sink: Sink,
    ) -> CortexResult<()> {
        if self.record(id).is_none() {
            return Err(CortexError::NotFound("Terminale non trovato.".into()));
        }
        {
            let mut inner = self.inner();
            if Self::status_in(&inner, id).is_live() || !inner.starting.insert(id.into()) {
                return Err(CortexError::NotAvailable(
                    "Il terminale è già in esecuzione.".into(),
                ));
            }
        }
        let _starting = Starting(self, id.into());
        self.validate_workspace(id);
        let record = self
            .record(id)
            .ok_or_else(|| CortexError::NotFound("Terminale non trovato.".into()))?;
        let path = Self::workspace_path(&record.workspace, &project.root_path);
        if !Path::new(&path).is_dir() {
            return Err(self.fail(
                id,
                record.program,
                &path,
                format!("La cartella di lavoro non esiste: {path}"),
            ));
        }
        // Lock: un agente prende la cartella; occupata → conferma (con `force` parte comunque).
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
            claude_renderer: renderer,
            base_environment: &base,
            default_locale: &locale,
            app_version: &self.config.app_version,
        })
        .map_err(|e| self.fail(id, record.program, &path, e.to_string()))?;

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
        // Il runtime si registra prima dello spawn: un programma che esce subito trova già il suo
        // stato (e il lock) e la sua uscita non si perde.
        self.inner().runtimes.insert(
            id.into(),
            Runtime {
                state: RunState::Running,
                program: record.program,
                working_path: path.clone(),
                process: None,
                lock: guard,
                activity: TerminalActivity::default(),
                sink: Some(sink),
                generation,
            },
        );
        match PtyProcess::spawn(&cmd, cols, rows, opts, on_event) {
            Ok(p) => {
                let p = Arc::new(p);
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
                    // Chiuso mentre partiva: il processo non resta senza padrone.
                    let interval = self.config.termination_interval;
                    std::thread::spawn(move || {
                        p.terminate(&[libc::SIGHUP, libc::SIGTERM, libc::SIGKILL], interval)
                    });
                } else if record.program.is_agent() {
                    if let Some(hub) = self.hub() {
                        let weak = Arc::downgrade(self);
                        let tid = id.to_string();
                        hub.started(
                            RunningKind::Terminal,
                            id,
                            Some(&project.id),
                            &format!("{} · {}", record.program.label(), record.title),
                            Starter::User,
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
        self.mutate(id, |r| r.last_activity = now_secs());
        Ok(())
    }

    /// Eventi del PTY di un processo (generazione) di questo terminale.
    fn pty_event(&self, id: &str, generation: u64, e: PtyEvent, sink: &Sink) {
        match e {
            PtyEvent::Data(bytes) => {
                let current = self
                    .inner()
                    .runtimes
                    .get(id)
                    .is_some_and(|rt| rt.generation == generation);
                if !current {
                    return; // un processo precedente (o già sostituito)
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
            }
            PtyEvent::Exited { code, .. } => {
                let (closing, project) = {
                    let mut inner = self.inner();
                    let Some(rt) = inner.runtimes.get_mut(id) else {
                        return;
                    };
                    if rt.generation != generation {
                        return;
                    }
                    rt.state = RunState::Exited(code);
                    rt.activity
                        .handle(Event::Exited, rt.program.is_agent(), false);
                    rt.lock = None; // rilascia il lock di scrittura
                    rt.process = None;
                    rt.sink = None;
                    let project = inner
                        .records
                        .iter()
                        .find(|(_, l)| l.iter().any(|r| r.id == id))
                        .map(|(p, _)| p.clone());
                    let closing = inner.closing.remove(id) || project.is_none();
                    (closing, project)
                };
                let message = match code {
                    Some(c) => format!("Processo terminato (codice {c})"),
                    None => "Processo terminato (segnale)".into(),
                };
                sink(notice_bytes(&message));
                if let Some(hub) = self.hub() {
                    hub.terminal_resumed(id);
                    hub.ended(RunningKind::Terminal, id);
                }
                if closing {
                    self.finalize_close(id);
                } else {
                    self.mutate(id, |r| r.last_activity = now_secs());
                }
                self.activity(id, "exited");
                if let Some(p) = project {
                    self.changed(&p);
                }
            }
        }
    }

    /// Applica un evento all'attività. Che cosa sia a schermo lo dice la UI (`set_focus`): un
    /// terminale che guardi non crea Attenzioni. Le risolte si risolvono qui.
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

    /// «… ti aspetta»: un'Attenzione per terminale (la deduplica è nell'elenco).
    fn raise_attention(&self, id: &str, bell: bool) {
        let (Some(hub), Some(r)) = (self.hub(), self.record(id)) else {
            return;
        };
        hub.terminal_waiting(&r.project_id, id, &r.title, r.program.label(), bell);
    }

    /// Il terminale è a schermo, con la finestra in primo piano: come tornare a guardarlo in Swift.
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

    /// «Ferma» da «In esecuzione»: termina il processo, il terminale resta (si può riaprire).
    pub fn interrupt(&self, id: &str) {
        self.terminate(id);
    }

    /* ---------- Input, griglia ---------- */

    pub fn write(&self, id: &str, data: &[u8]) -> CortexResult<()> {
        let (process, program, generation) = {
            let inner = self.inner();
            let rt = inner
                .runtimes
                .get(id)
                .filter(|r| matches!(r.state, RunState::Running))
                .ok_or_else(|| {
                    CortexError::NotAvailable("Il terminale non è in esecuzione.".into())
                })?;
            (rt.process.clone(), rt.program, rt.generation)
        };
        if let Some(p) = process {
            p.write(data);
        }
        self.handle_activity(id, generation, Event::UserInput);
        // Claude: dal primo invio la sessione esiste, «Riapri» la riprende con --resume.
        // ⇧Invio (ESC CR) va a capo nel prompt: non è un invio.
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

    /// Termina il processo vivo: per Claude prima due Ctrl+C e un'attesa (spec bot §12.3), poi
    /// SIGHUP, SIGTERM e SIGKILL a intervalli.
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
            p.terminate(&[libc::SIGHUP, libc::SIGTERM, libc::SIGKILL], interval);
        });
    }

    /// Chiude il terminale (dopo la conferma della UI se il processo è vivo): il record sparisce
    /// all'uscita del processo.
    pub fn close(&self, id: &str) -> CortexResult<()> {
        if self.record(id).is_none() {
            return Err(CortexError::NotFound("Terminale non trovato.".into()));
        }
        // Stato e `closing` sotto lo stesso lock dell'uscita: o la vede l'uscita, o è già uscito.
        let running = {
            let mut inner = self.inner();
            let live = inner
                .runtimes
                .get(id)
                .is_some_and(|r| matches!(r.state, RunState::Running));
            if live {
                inner.closing.insert(id.into());
            }
            live
        };
        if running {
            self.terminate(id);
        } else {
            // Anche se sta partendo: senza record, il processo appena nato viene terminato.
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

    /// Aspetta che il processo esca (subito se non gira).
    pub fn wait_exit(&self, id: &str, timeout: Duration) -> bool {
        match self.process(id) {
            Some(p) => p.wait_exit(timeout),
            None => true,
        }
    }

    /// «Riapri»: termina il processo vivo, aspetta, poi ne avvia uno nuovo (Claude riprende).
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
            self.terminate(id);
            let limit = self.config.termination_interval * 2 + self.config.claude_grace;
            self.wait_exit(id, limit + Duration::from_secs(3));
        }
        self.start(project, id, cols, rows, force, sink)?;
        self.info(project, id)
    }

    /// All'uscita dall'app: chiude tutti i processi e aspetta al massimo `limit`.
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
                p.kill_now(); // scaduto: niente processi orfani dopo l'uscita dall'app
            }
        }
    }
}

fn now_secs() -> crate::chat::model::Date {
    let n = crate::chat::model::now();
    iso_secs::parse(&iso_secs::format(&n)).unwrap_or(n)
}
