//! Terminali dei progetti (porta di `TerminalStore.swift`): record per progetto in
//! `terminals/<projectID>.json`, processi vivi, attività, lock di scrittura. Dopo il riavvio
//! dell'app un terminale compare «terminato» e si riapre con un nuovo processo (Claude con
//! `--resume` se la sessione è stata usata). La scomparsa della vista non termina mai il processo.

use super::activity::{Effects, Event, Phase, TerminalActivity};
use super::command::{self, BuildInput, ClaudeRenderer};
use super::model::*;
use super::shell_integration;
use crate::agents::AgentStore;
use crate::chat::model::{iso_secs, ChatWorkspace};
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

/// Byte verso la vista del terminale (il `Channel` dell'apertura).
pub type Sink = Arc<dyn Fn(Vec<u8>) + Send + Sync>;
/// `terminal-activity { id, kind }` (kind: `bell`, `silence8s`, `exited`).
pub type OnActivity = Arc<dyn Fn(&str, &str) + Send + Sync>;
/// `terminals-changed { projectId }`.
pub type OnChanged = Arc<dyn Fn(&str) + Send + Sync>;
/// T10a: un terminale agente è andato in pausa (`agent-paused`).
pub type OnPaused = Arc<dyn Fn(&PausedNotice) + Send + Sync>;

/// T10a: l'avviso breve di una pausa («Messo in pausa «Claude Code 2» (fermo da 14 min) · Riapri»).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PausedNotice {
    pub terminal_id: String,
    pub project_id: String,
    pub title: String,
    pub reason: StopReason,
    /// Da quanti minuti era fermo.
    pub idle_minutes: u64,
}

impl PausedNotice {
    pub fn text(&self) -> String {
        format!(
            "Messo in pausa «{}» (fermo da {} min) · Riapri",
            self.title, self.idle_minutes
        )
    }
}

/// T10a: ciò che la chat aggiunge alla vita di un terminale Claude (vedi `chat_terminal.rs`).
/// Le chiamate arrivano fuori dai lock dello store.
pub trait TerminalLifecycle: Send + Sync {
    /// Argomenti in più per Claude (modalità, modello) di un terminale legato a una chat.
    fn claude_args(&self, record: &TerminalRecord) -> Vec<String>;
    /// Il processo è partito.
    fn started(&self, record: &TerminalRecord);
    /// Il processo è uscito (il proprietario della sessione e il lock sono già liberi).
    fn exited(&self, record: &TerminalRecord, reason: StopReason);
    /// Prima riga inviata a Claude in questo terminale (`claude_session_used` da falso a vero).
    fn first_submit(&self, record: &TerminalRecord);
}

/// T10a: come aprire un terminale (il predefinito è quello di T2).
#[derive(Debug, Clone, Default)]
pub struct OpenSpec {
    pub title: Option<String>,
    pub chat_id: Option<String>,
    /// Claude: l'id della sessione (altrimenti uno nuovo, minuscolo).
    pub claude_session_id: Option<String>,
    pub claude_session_used: bool,
    /// T12: who opens it (a bot, a chat continuing here) and its name; `None` = you.
    pub started_by: Option<(Starter, Option<String>)>,
}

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
    /// T10a: esiti del passo zero (hook con `--settings`).
    pub compat: Compat,
    /// T10a: quanto vale un «minuto» delle impostazioni della pausa (i test usano 1 s).
    pub idle_minute: Duration,
    /// T10a: per il tetto, «in silenzio» vuol dire senza output da almeno tanto (60 s).
    pub limit_quiet: Duration,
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
    /// T10a: la sessione di Claude è di questo processo (rilasciata all'uscita).
    owner: Option<OwnerGuard>,
    started_at: SystemTime,
    last_output: SystemTime,
    last_input: SystemTime,
    /// T10a: perché lo si sta chiudendo (pausa, tu); assente = esce da solo.
    stop_request: Option<StopReason>,
    /// T10a: il file dei turni degli hook (Claude con `--settings`) e la sessione.
    turns: Option<PathBuf>,
    session_id: Option<String>,
    /// Lo stato ricavato dagli hook (riletto solo se il file cresce).
    hook_state: HookState,
    /// Da quanti «minuti» era fermo quando lo si è messo in pausa (per l'avviso).
    paused_minutes: u64,
}

/// Ciò che dicono gli hook di questo processo: l'ultimo evento e i permessi chiesti.
#[derive(Default, Clone)]
struct HookState {
    len: u64,
    last: Option<(HookKind, SystemTime)>,
    permissions: usize,
    permissions_seen: usize,
    /// T10b: quanti `UserPromptSubmit` si sono già annunciati alla vista.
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
    /// Avvii in corso: un secondo avvio dello stesso terminale è rifiutato.
    starting: std::collections::HashSet<String>,
    /// T12: who opened it, for its first start only (a later «Reopen» is yours).
    starters: HashMap<String, (Starter, Option<String>)>,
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
    /// T10a: i proprietari delle sessioni di Claude (condiviso con le chat).
    owners: Mutex<Option<Arc<OwnerRegistry>>>,
    /// T10a: la chat accanto ai terminali Claude.
    lifecycle: Mutex<Option<Arc<dyn TerminalLifecycle>>>,
    on_paused: Mutex<Option<OnPaused>>,
    /// T10a: sveglia del timer unico delle pause.
    idle_tx: Mutex<Option<Sender<()>>>,
    /// T10b: la variante effettiva di Cortex (dal frontend), per il tema di Claude.
    appearance: Mutex<TerminalAppearance>,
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
            owners: Mutex::new(None),
            lifecycle: Mutex::new(None),
            on_paused: Mutex::new(None),
            idle_tx: Mutex::new(None),
            appearance: Mutex::new(TerminalAppearance::default()),
        })
    }

    /// T10b: la variante effettiva di Cortex (e accento e sfondo del terminale). Vale per i
    /// terminali Claude avviati da qui in poi: quelli vivi tengono il tema fino a Riapri.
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

    /// Come `open`, con titolo, chat legata e sessione di Claude scelti da chi chiama (T10a).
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
            TerminalRecord {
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
            }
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
            // Non partito: niente record orfani.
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
        // T10a: il tetto ai terminali agente vivi (prima di prendere qualunque cosa).
        if record.program.is_agent() {
            self.make_room(id)?;
        }
        // T10a: la sessione di Claude ha un solo proprietario vivo (chat o terminale).
        let claude_sid = (record.program == TerminalProgram::Claude)
            .then(|| record.claude_session_id.clone())
            .flatten();
        let mut owner = None;
        if let (Some(sid), Some(reg)) = (&claude_sid, self.owners()) {
            match reg.claim(
                sid,
                SessionOwner::terminal(id, &record.title, record.chat_id.as_deref()),
            ) {
                Ok(g) => owner = Some(g),
                Err(o) => {
                    return Err(CortexError::SessionBusy(format!(
                        "La sessione di Claude è già aperta in {}.",
                        o.description()
                    )))
                }
            }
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
        // T10a: hook di Claude con `--settings` e argomenti della chat legata. T10b: nello stesso
        // file il tema di Claude (`light-ansi` / `dark-ansi`) secondo la variante di Cortex.
        let mut claude_extra = Vec::new();
        let mut turns = None;
        if record.program == TerminalProgram::Claude {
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
            if !what.is_empty() {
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
                    Err(e) => eprintln!("cortex: file --settings del terminale non scritto: {e}"),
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
        // T10b: segni OSC 133 nella Shell (mai negli agenti), senza toccare i file dell'utente.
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
        // Il runtime si registra prima dello spawn: un programma che esce subito trova già il suo
        // stato (e il lock) e la sua uscita non si perde.
        {
            let mut rt = Runtime::new(RunState::Running, record.program, path.clone(), generation);
            rt.lock = guard;
            rt.sink = Some(sink);
            rt.owner = owner;
            rt.turns = turns;
            rt.session_id = claude_sid.clone();
            self.inner().runtimes.insert(id.into(), rt);
        }
        match PtyProcess::spawn(&cmd, cols, rows, opts, on_event) {
            Ok(p) => {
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
                    // Chiuso mentre partiva: il processo non resta senza padrone.
                    let interval = self.config.termination_interval;
                    std::thread::spawn(move || {
                        p.terminate(&[libc::SIGHUP, libc::SIGTERM, libc::SIGKILL], interval)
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

    /// Eventi del PTY di un processo (generazione) di questo terminale.
    fn pty_event(&self, id: &str, generation: u64, e: PtyEvent, sink: &Sink) {
        match e {
            PtyEvent::Data(bytes) => {
                let current = match self.inner().runtimes.get_mut(id) {
                    Some(rt) if rt.generation == generation => {
                        rt.last_output = SystemTime::now();
                        true
                    }
                    _ => false,
                };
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
                self.check_hooks(id);
            }
            PtyEvent::Exited { code, .. } => {
                let (closing, project, reason, paused_minutes, program) = {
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
                    rt.owner = None; // e la sessione di Claude (T10a)
                    rt.process = None;
                    rt.sink = None;
                    let reason = rt.stop_request.take().unwrap_or(StopReason::Exited);
                    let paused_minutes = rt.paused_minutes;
                    let program = rt.program;
                    let project = inner
                        .records
                        .iter()
                        .find(|(_, l)| l.iter().any(|r| r.id == id))
                        .map(|(p, _)| p.clone());
                    let closing = inner.closing.remove(id) || project.is_none();
                    (closing, project, reason, paused_minutes, program)
                };
                let message = match (reason, code) {
                    (StopReason::Idle, _) => "In pausa: fermo da troppo tempo · Riapri".to_string(),
                    (StopReason::Limit, _) => "In pausa: troppi agenti aperti · Riapri".to_string(),
                    (_, Some(c)) => format!("Processo terminato (codice {c})"),
                    (_, None) => "Processo terminato (segnale)".into(),
                };
                sink(notice_bytes(&message));
                let record = self.record(id);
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
                        // T11: «riavvio» anche per le shell (erano vive alla chiusura di Cortex).
                        r.stop_reason =
                            (program.is_agent() || reason == StopReason::Restart).then_some(reason);
                    });
                }
                if program == TerminalProgram::Claude {
                    if let (Some(l), Some(r)) = (self.lifecycle(), &record) {
                        l.exited(r, reason);
                    }
                }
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
        self.request_stop(id, StopReason::User, 0);
    }

    /// Segna perché lo si chiude e lo chiude con garbo (Claude: due Ctrl+C, poi i segnali).
    /// Falso se non c'era niente di vivo o se un'altra chiusura era già in corso.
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

    /// «Torna alla chat»: chiusura gentile, poi aspetta l'uscita (proprietario e lock liberi).
    pub fn stop_and_wait(&self, id: &str) -> bool {
        let process = self.process(id);
        self.request_stop(id, StopReason::User, 0);
        let limit = self.config.termination_interval * 3 + self.config.claude_grace;
        let ok = match process {
            Some(p) => p.wait_exit(limit + Duration::from_secs(3)),
            None => true,
        };
        // L'uscita si consegna dopo l'ultimo byte: aspetta che sia stata gestita.
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline && self.is_running(id) {
            std::thread::sleep(Duration::from_millis(10));
        }
        ok && !self.is_running(id)
    }

    /// T10a: prepara un terminale Claude fermo a riprendere la sessione della chat.
    pub fn relink(&self, id: &str, chat_id: &str, session_id: &str, used: bool) {
        if let Some(p) = self.mutate(id, |r| {
            r.chat_id = Some(chat_id.to_uppercase());
            r.claude_session_id = Some(session_id.to_lowercase());
            r.claude_session_used = used;
        }) {
            let _ = self.save(&p);
            self.changed(&p);
        }
    }

    /// T10a: il terminale da zero è diventato una chat.
    pub fn link_chat(&self, id: &str, chat_id: &str) {
        if let Some(p) = self.mutate(id, |r| r.chat_id = Some(chat_id.to_uppercase())) {
            let _ = self.save(&p);
            self.changed(&p);
        }
    }

    /// T10a: tutti i terminali noti (per trovare quello legato a una chat).
    pub fn records(&self, project_id: &str) -> Vec<TerminalRecord> {
        self.ensure_loaded(project_id);
        self.inner()
            .records
            .get(&project_id.to_uppercase())
            .cloned()
            .unwrap_or_default()
    }

    /* ---------- T10a: tetto e pausa per inattività ---------- */

    /// Terminali agente vivi (esclusi quelli già in chiusura).
    pub fn live_agents(&self) -> usize {
        self.inner()
            .runtimes
            .values()
            .filter(|r| r.live_agent() && r.stop_request.is_none())
            .count()
    }

    /// Prima di avviare l'agente `id`: se il tetto è pieno mette in pausa il più fermo fra quelli
    /// in silenzio da almeno `limit_quiet` e non visibili; se lavorano tutti, `agentLimit`.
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
                    "Ci sono già {} agenti vivi su {max}, e lavorano tutti: {}. Ferma uno di loro, poi riprova.",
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

    /// Claude sta lavorando secondo gli hook (`UserPromptSubmit` senza `Stop` dopo).
    fn working(rt: &Runtime) -> bool {
        matches!(rt.hook_state.last, Some((HookKind::UserPromptSubmit, _)))
    }

    /// Rilegge il file dei turni se è cresciuto: ultimo evento e richieste di permesso.
    /// Una richiesta nuova diventa un'Attenzione.
    fn check_hooks(&self, id: &str) {
        let (path, sid, len) = {
            let inner = self.inner();
            let Some(rt) = inner.runtimes.get(id) else {
                return;
            };
            match (&rt.turns, &rt.session_id) {
                (Some(p), Some(s)) if matches!(rt.state, RunState::Running) => {
                    (p.clone(), s.clone(), rt.hook_state.len)
                }
                _ => return,
            }
        };
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if size == len {
            return;
        }
        let events = hooks::read_events(&path);
        let mine: Vec<&hooks::HookEvent> = hooks::of_session(&events, &sid).collect();
        let last = mine.last().map(|e| {
            let at = e.at.map(SystemTime::from).unwrap_or_else(SystemTime::now);
            (e.kind, at)
        });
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
                Some(rt) if prompts > rt.hook_state.prompts_seen => {
                    rt.hook_state.prompts_seen = prompts;
                    true
                }
                _ => false,
            }
        };
        if submitted {
            // T10b: per il ripiego dei segni sui messaggi tuoi (righe «❯ » nella vista).
            self.activity(id, "promptSubmitted");
        }
        let raise = {
            let mut inner = self.inner();
            let Some(rt) = inner.runtimes.get_mut(id) else {
                return;
            };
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

    /// Sveglia il timer delle pause (nuovo agente, impostazioni, fuoco); lo avvia se serve.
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

    /// Un giro del timer: mette in pausa chi aspetta te da N «minuti» e dice quando ripassare.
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
            // «mai»: si guardano solo i permessi degli hook.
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
                    // Lavora: non va mai in pausa, nemmeno se tace.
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
                .ok_or_else(|| {
                    CortexError::NotAvailable("Il terminale non è in esecuzione.".into())
                })?;
            (rt.process.clone(), rt.program, rt.generation)
        };
        if let Some(rt) = self.inner().runtimes.get_mut(id) {
            rt.last_input = SystemTime::now();
        }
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
                if let Some(rt) = inner.runtimes.get_mut(id) {
                    rt.stop_request.get_or_insert(StopReason::User);
                }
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
            self.request_stop(id, StopReason::User, 0);
            let limit = self.config.termination_interval * 2 + self.config.claude_grace;
            self.wait_exit(id, limit + Duration::from_secs(3));
        }
        self.start(project, id, cols, rows, force, sink)?;
        self.info(project, id)
    }

    /* ---------- T11: ripresa ---------- */

    /// Prima di chiudere l'app: i terminali vivi diventano «in pausa · riavvio» (`stopReason:
    /// "restart"`, scritto subito sul disco, prima dei segnali) e la loro uscita lo conferma.
    /// Restituisce `(progetto, terminale)` dei vivi, dal più recente.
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

    /// I terminali fermi «in pausa · riavvio» di un progetto (per tenerli nella lista dei vivi
    /// finché nessuno li riapre).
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

    /// «Riapri i terminali che erano vivi»: fra `candidates` (la lista `liveTerminals` del
    /// progetto), quelli ancora fermi, dal più recente; gli agenti fino al tetto di T10a contando
    /// quelli già vivi, le shell sempre. Non avvia niente: lo fa la vista, con la sua griglia.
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
