//! Sessioni per progetto (porta di `SessionStore.swift`): `sessions.json` (versione 2), agenti
//! nei worktree con log su file e su Channel, diff, Approva (merge `--no-ff`) e Scarta. Un agente al
//! lavoro tiene il lock di scrittura del worktree (`sessione <id>`). Nessun polling.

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
/// Log restituito a chi si collega (coda).
pub const LIVE_LIMIT: usize = 256 * 1024;

/// Evento del log di una Sessione sul Channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum SessionLogEvent {
    /// Testo del log (righe di Cortex comprese), UTF-8 integro.
    Log { text: String },
    /// L'agente è uscito: la Sessione aggiornata.
    Finished { session: Box<SessionView> },
}

pub type LogSink = Arc<dyn Fn(SessionLogEvent) + Send + Sync>;
pub type OnChanged = Arc<dyn Fn(&str) + Send + Sync>;

/// Una Sessione per l'IPC: il record Swift più lo stato in memoria.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    pub session: WorktreeSession,
    pub agent_running: bool,
    /// Operazione git in corso (merge, scarto): i pulsanti si disattivano.
    pub busy: bool,
    /// Il worktree non c'è più.
    pub missing_worktree: bool,
    /// Ultime righe del log se l'agente è in errore.
    pub failure_lines: Vec<String>,
    /// «3 file · +12 −4» (ultimo diff calcolato), `null` se non ancora calcolato.
    pub diff_text: Option<String>,
}

/// Esito di «Approva».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApproveResult {
    pub session: SessionView,
    pub merge_commit: String,
    /// Merge riuscito ma pulizia incompleta.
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
    /// Chi ascolta il log di una Sessione (uno solo: l'ultimo riquadro che si è collegato).
    sinks: HashMap<String, LogSink>,
    /// Log del turno in corso già consegnato (e la lunghezza del file prima del turno): chi si
    /// collega dopo riceve questo più il seguito, senza buchi né doppioni.
    live: HashMap<String, (u64, String)>,
    /// Agenti appena usciti: il diff si sta ricalcolando.
    exiting: HashSet<String>,
    /// Repository con un merge o uno scarto in corso (uno alla volta per repository).
    repo_busy: HashSet<String>,
    /// `sessions.json` di una versione più recente: mai sovrascritto.
    newer_file: bool,
    /// T12: who started the Session (in memory: `sessions.json` keeps Swift's format).
    origin: HashMap<String, Starter>,
    /// T12: Sessions whose first agent turn has not started yet (it carries `origin`; follow-ups
    /// and retries are yours).
    first_launch: HashSet<String>,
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
    /// Attenzioni e «In esecuzione» (T3).
    hub: Mutex<Option<Arc<Hub>>>,
}

/// Byte `[from, to)` del log come testo (inizio allineato al carattere successivo).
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

/// Titolo dal prompt: prima riga, al massimo 60 caratteri.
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
        };
        store.load();
        Arc::new(store)
    }

    pub fn set_on_changed(&self, f: OnChanged) {
        *self.on_changed.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    pub fn set_hub(&self, hub: Arc<Hub>) {
        *self.hub.lock().unwrap_or_else(|e| e.into_inner()) = Some(hub);
    }

    fn hub(&self) -> Option<Arc<Hub>> {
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

    /// Carica `sessions.json`. Chi risultava in corso con un agente è stato interrotto (gli agenti
    /// non sopravvivono all'uscita). Più recente → non caricato né sovrascritto; illeggibile →
    /// messo da parte (solo se scrivibile).
    pub fn load(&self) {
        let path = self.file();
        let Ok(bytes) = std::fs::read(&path) else {
            return;
        };
        let version = serde_json::from_slice::<serde_json::Value>(&bytes)
            .ok()
            .and_then(|v| v.get("version").and_then(|v| v.as_i64()));
        if version.is_some_and(|v| v > super::SESSIONS_VERSION) {
            self.set_warning("sessions.json è di una versione più recente di Cortex: le sessioni non sono state caricate e il file non verrà toccato.".into());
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
                        "sessions.json non era leggibile ed è stato rinominato in {}.",
                        backup.file_name().unwrap_or_default().to_string_lossy()
                    ));
                } else {
                    self.set_warning("sessions.json non è leggibile.".into());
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
                "sessions.json è di una versione più recente di Cortex: le Sessioni sono in sola lettura.".into(),
            ));
        }
        std::fs::create_dir_all(&self.data_dir)
            .map_err(|e| CortexError::io("cartella dati", &e))?;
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
            .ok_or_else(|| CortexError::NotFound("Sessione non trovata.".into()))
    }

    /// Le Sessioni del progetto, dalla più recente.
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

    /* ---------- Avvio ---------- */

    /// Crea branch e worktree e lancia subito l'agente nel worktree. L'agente deve essere
    /// disponibile (e il prompt non vuoto), altrimenti non si crea nulla.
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
        self.gate.check()?;
        if self.inner().newer_file {
            return Err(CortexError::ReadOnly(
                "sessions.json è di una versione più recente di Cortex: niente Sessioni nuove."
                    .into(),
            ));
        }
        if prompt.trim().is_empty() {
            return Err(CortexError::Conflict(
                "Scrivi il prompt del task per l'agente.".into(),
            ));
        }
        self.agents.ensure_detected();
        // Verifica prima di creare il worktree (il percorso vero arriva dopo).
        self.agents
            .command(agent, prompt, root, false)
            .map_err(|m| CortexError::Conflict(format!("L'agente non è partito: {m}")))?;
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
        self.launch_agent(&id);
        self.changed(&project_id.to_uppercase());
        self.view(&id)
    }

    /// T7: branch e worktree per un giro di pipeline che modifica file, **senza** agente (i passi
    /// li lancia la pipeline). La Sessione resta `running` finché il giro non finisce
    /// ([`SessionStore::pipeline_ended`]); poi si rivede, si approva o si scarta come le altre.
    pub fn create_for_pipeline(
        &self,
        project_id: &str,
        project_name: &str,
        root: &str,
        title: &str,
    ) -> CortexResult<WorktreeSession> {
        self.gate.check()?;
        if self.inner().newer_file {
            return Err(CortexError::ReadOnly(
                "sessions.json è di una versione più recente di Cortex: niente Sessioni nuove."
                    .into(),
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

    /// T10a: una Sessione «vuota» da usare come cartella di lavoro (chat o terminale): worktree
    /// `cortex/<slug>` dal branch corrente, senza agente, con gli stessi controlli di
    /// `create_session`. Approva e Scarta funzionano come per le altre.
    pub fn create_workspace_session(
        &self,
        project_id: &str,
        project_name: &str,
        root: &str,
        title: &str,
    ) -> CortexResult<SessionView> {
        let mut session = self.create_for_pipeline(project_id, project_name, root, title)?;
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

    /// T10a: file con modifiche non committate nella cartella (`None` se non è un repository).
    pub fn dirty_files(&self, root: &str) -> Option<usize> {
        let repo = worktree::repository_root(&self.config.git, Path::new(root))?;
        worktree::dirty_count(&self.config.git, &repo).ok()
    }

    /// T7: il giro della pipeline è finito: `ok` → «ti aspetta» (diff, Approva, Scarta), altrimenti
    /// «interrotta» (si può comunque rivedere o scartare).
    pub fn pipeline_ended(&self, id: &str, ok: bool) {
        let (pid, title) = {
            let mut inner = self.inner();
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

    /// Consegna un evento del log. Il testo entra nel log «vivo» sotto lo stesso lock in cui si legge
    /// chi ascolta: `attach_log` vede ogni blocco o nella coda restituita o sul Channel, mai in
    /// entrambi né in nessuno dei due.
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

    /// Lancia l'ultimo turno dell'agente nel worktree.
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
        let result = self
            .agents
            .command(
                run.provider,
                &turn.prompt,
                &session.worktree_path,
                turn.is_follow_up,
            )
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
            });
        let status = match result {
            Ok(process) => {
                let guard = self
                    .lock
                    .acquire(
                        &session.worktree_path,
                        LockOwner::session(id, &session.title),
                    )
                    .ok();
                let mut inner = self.inner();
                if let Some(s) = inner.sessions.iter_mut().find(|s| s.id == id) {
                    s.status = SessionStatus::Running;
                    s.agent = Some(run.clone());
                }
                inner.running.insert(
                    id.into(),
                    Running {
                        process,
                        _lock: guard,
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
        // Registrato e salvato: ora l'uscita può arrivare.
        if let Some(r) = self.inner().running.get(id) {
            r.process.release();
        }
    }

    fn agent_did_exit(self: &Arc<Self>, id: &str, o: Outcome) {
        let (session, project) = {
            let mut inner = self.inner();
            inner.running.remove(id); // rilascia il lock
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
                // Unita mentre l'agente usciva: resta così.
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

    /// Attende che l'agente esca e che il diff sia ricalcolato (subito se non gira).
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

    /// Riquadro (ri)aperto: la coda del log finora e, se l'agente lavora, il seguito su `sink`, che
    /// prende il posto dell'ascoltatore precedente. Esatto: nessun blocco perso o ripetuto.
    pub fn attach_log(&self, id: &str, sink: Option<LogSink>) -> CortexResult<String> {
        let s = self
            .session(id)
            .ok_or_else(|| CortexError::NotFound("Sessione non trovata.".into()))?;
        let Some(log_path) = s.agent.as_ref().map(|a| a.log_path.clone()) else {
            return Ok(String::new());
        };
        let mut inner = self.inner();
        if let Some((start, live)) = inner.live.get(id).cloned() {
            // Turni precedenti dal file (fino all'inizio di questo), poi il turno in corso dalla memoria.
            let before = read_range(&log_path, start.saturating_sub(LIVE_LIMIT as u64), start);
            if let Some(sink) = sink {
                inner.sinks.insert(id.into(), sink);
            }
            return Ok(before + &live);
        }
        drop(inner);
        Ok(agent_process::tail(&log_path, LIVE_LIMIT as u64).unwrap_or_default())
    }

    /// «Ferma»: SIGTERM al gruppo, SIGKILL dopo il timeout. Lo stato diventa «interrotta».
    pub fn stop_agent(&self, id: &str) {
        if let Some(r) = self.inner().running.get(id) {
            r.process.stop();
        }
    }

    /// All'uscita dall'app: ferma tutti gli agenti e aspetta al massimo `limit`.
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
        // Chi non ha ceduto a SIGTERM entro il limite: SIGKILL subito (l'app sta per uscire).
        for r in inner.running.values() {
            r.process.kill_now();
        }
    }

    /* ---------- Diff, Approva, Scarta ---------- */

    pub fn diff(&self, id: &str) -> CortexResult<SessionDiff> {
        let s = self
            .session(id)
            .ok_or_else(|| CortexError::NotFound("Sessione non trovata.".into()))?;
        if s.status == SessionStatus::Completed {
            return Ok(SessionDiff::new(vec![]));
        }
        let d = diff::session_diff(&self.config.git, &s).map_err(CortexError::Io)?;
        self.inner().diffs.insert(id.into(), d.text.clone());
        Ok(d)
    }

    fn begin_busy(&self, id: &str) -> CortexResult<WorktreeSession> {
        let mut inner = self.inner();
        let s = inner
            .sessions
            .iter()
            .find(|s| s.id == id)
            .cloned()
            .ok_or_else(|| CortexError::NotFound("Sessione non trovata.".into()))?;
        if inner.busy.contains(id) {
            return Err(CortexError::Conflict("Operazione git in corso.".into()));
        }
        if inner.running.contains_key(id) {
            return Err(CortexError::Conflict(
                "L'agente sta lavorando: aspetta che finisca o fermalo.".into(),
            ));
        }
        if inner.repo_busy.contains(&s.repository_path) {
            return Err(CortexError::Conflict(
                "Un'altra operazione git è in corso in questo repository: riprova tra poco.".into(),
            ));
        }
        inner.busy.insert(id.into());
        inner.repo_busy.insert(s.repository_path.clone());
        Ok(s)
    }

    fn end_busy(&self, s: &WorktreeSession) {
        let mut inner = self.inner();
        inner.busy.remove(&s.id);
        inner.repo_busy.remove(&s.repository_path);
    }

    /// «Approva» (dopo la conferma): merge `--no-ff`. In caso di errore non cambia nulla.
    pub fn approve(&self, id: &str) -> CortexResult<ApproveResult> {
        self.gate.check()?;
        let s = self.begin_busy(id)?;
        if s.status == SessionStatus::Completed {
            self.end_busy(&s);
            return Err(CortexError::Conflict(
                "La sessione è già unita nel branch base.".into(),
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

    /// «Scarta» (dopo la conferma): rimuove worktree e branch, e la Sessione dall'elenco.
    pub fn discard(&self, id: &str) -> CortexResult<()> {
        self.gate.check()?;
        let s = self.begin_busy(id)?;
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
        if let Some(a) = &s.agent {
            let _ = std::fs::remove_file(&a.log_path);
        }
        let _ = self.persist();
        if let Some(hub) = self.hub() {
            hub.session_closed(id);
        }
        self.changed(&s.project_id);
        Ok(())
    }

    /// Il progetto è un repository git?
    pub fn is_repository(&self, root: &str) -> bool {
        worktree::repository_root(&self.config.git, Path::new(root)).is_some()
    }
}
