//! Il motore dei giri (spec T7, `pipeline/run.rs`). Un giro è guidato dagli eventi, senza polling:
//!
//! - un **passo** parte quando tutti quelli che gli consegnano sono fatti (un cancello `ON` conta
//!   come fatto finché aspetta) e nessuna domanda aperta di `questions.md` lo blocca; consegne
//!   parallele = passi in parallelo, ognuno sul suo thread (turno di agente o di bot via
//!   [`Executor`], col CLI finto nei test);
//! - un cancello **HITL** aspetta te: Attenzione `pipelineGate` (Approva / Respingi / Apri);
//! - **HOTL** aspetta fino al timeout, poi passa se nessuno è intervenuto (orologio iniettabile:
//!   nei test è finto e si chiama [`Engine::tick`]; nell'app un solo timer dorme fino alla
//!   prossima scadenza);
//! - **COMMAND** esegue il comando nella cartella di lavoro del giro e passa se esce 0;
//! - una **sfida** A → B: A riceve l'uscita di B; le righe «SFIDA:» della sua risposta vanno nel
//!   registro e B rifà il passo una volta con la sfida (chi parte dopo riceve la correzione);
//! - ogni fatto va nel registro del notaio (catena SHA-256) e in `run.json`.
//!
//! Un no a un cancello, un passo fallito, il budget esaurito: il giro finisce `failed` e quello che
//! girava si ferma. Al riavvio dell'app un giro rimasto `running` diventa `interrupted`.

use super::model::{self, Access, Actor, Control, EdgeKind, GateSchema, Node, Pipeline, Question};
use super::notary::{self, Draft, NotaryCheck, NotaryEntry, NotaryKind, NotaryWriter, Verdict};
use crate::attentions::{Attention, AttentionAction, AttentionKind, AttentionSource, SourceType};
use crate::chat::model::iso_ms;
use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use crate::hub::Hub;
use crate::json_io;
use crate::running::{RunningItem, RunningKind, Starter, Workdir};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::Duration;

pub const RUN_FILE: &str = "run.json";
pub const RUNS_DIR: &str = "runs";
pub const HANDOFFS_DIR: &str = "consegne";
const RUN_VERSION: i64 = 1;
/// Testo di una consegna nel prompt di chi la riceve (oltre si tronca nel prompt, mai nel file).
const HANDOFF_LIMIT: usize = 32 * 1024;
const SPEC_LIMIT: usize = 48 * 1024;
/// Il timer non dorme mai più di tanto (risveglio dal sonno del Mac, orologio cambiato).
const TIMER_MAX_SLEEP: Duration = Duration::from_secs(15 * 60);

pub type Clock = Arc<dyn Fn() -> DateTime<Utc> + Send + Sync>;

/* ---------- Tipi su disco e in IPC ---------- */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RunStatus {
    Running,
    Done,
    Failed,
    Stopped,
    /// L'app si è chiusa mentre girava.
    Interrupted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NodeState {
    #[default]
    Pending,
    Running,
    /// Un cancello aspetta una decisione (HITL, HOTL).
    Gate,
    /// Pronto, ma una domanda di questions.md lo ferma.
    Blocked,
    Done,
    /// Cancello respinto (da te o dal comando).
    Rejected,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeRun {
    pub state: NodeState,
    /// Chi lo esegue o decide: `agente X`, `bot <id>`, `comando`, `tu`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// HOTL: quando passa da solo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline: Option<String>,
    /// Turni fatti (più di uno = corretto dopo una sfida).
    #[serde(default)]
    pub attempts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunRecord {
    pub version: i64,
    pub id: String,
    pub pipeline_id: String,
    pub pipeline_name: String,
    pub project_id: String,
    pub status: RunStatus,
    pub started_by: Starter,
    pub started_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<String>,
    /// Dove girano passi e comandi: la cartella del progetto o il worktree del giro.
    pub workdir: String,
    /// La Sessione (T2) del worktree, se il giro ne ha uno: si approva o si scarta da lì.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    pub nodes: BTreeMap<String, NodeRun>,
    pub turns_used: u32,
    pub max_turns: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Un giro per la UI: il record, il registro del notaio, la verifica, «dove siamo».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunView {
    pub record: RunRecord,
    pub notary: Vec<NotaryEntry>,
    pub check: NotaryCheck,
    pub where_now: String,
    /// Gira in questa istanza dell'app (si può decidere, fermare).
    pub live: bool,
}

/* ---------- Esecutore ---------- */

/// Per fermare un turno o un comando: chi lo esegue registra come fermarlo.
#[derive(Default)]
pub struct StopToken {
    stopped: AtomicBool,
    hooks: Mutex<Vec<Box<dyn Fn() + Send>>>,
}

impl StopToken {
    pub fn new() -> Arc<Self> {
        Arc::new(StopToken::default())
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    /// Registra come fermare; se è già fermato, lo chiama subito.
    pub fn on_stop(&self, f: Box<dyn Fn() + Send>) {
        let mut hooks = self.hooks.lock().unwrap_or_else(|e| e.into_inner());
        if self.is_stopped() {
            drop(hooks);
            f();
            return;
        }
        hooks.push(f);
    }

    pub fn stop(&self) {
        let hooks = {
            let mut h = self.hooks.lock().unwrap_or_else(|e| e.into_inner());
            if self.stopped.swap(true, Ordering::SeqCst) {
                return;
            }
            std::mem::take(&mut *h)
        };
        for f in hooks {
            f();
        }
    }
}

/// Un turno di agente (o di bot) per un passo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnJob {
    pub project_id: String,
    pub pipeline_id: String,
    pub run_id: String,
    pub node_id: String,
    pub cwd: PathBuf,
    pub prompt: String,
    /// La definizione dell'agente (corpo del suo `.md`) e le regole del passo.
    pub system: String,
    pub access: Access,
    pub model: Option<String>,
    /// Passo di un bot: il giro passa dal `BotRunner` (T5) con i permessi del bot.
    pub bot_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TurnResult {
    pub ok: bool,
    pub text: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommandResult {
    pub code: Option<i32>,
    pub output: String,
    pub timed_out: bool,
    pub stopped: bool,
}

pub trait Executor: Send + Sync {
    /// Un turno, bloccante (gira su un thread suo). Deve tornare anche se fermato.
    fn turn(&self, job: &TurnJob, stop: &Arc<StopToken>) -> TurnResult;
    /// Un comando di un cancello COMMAND, bloccante, nel suo gruppo di processi.
    fn command(
        &self,
        command: &str,
        cwd: &Path,
        timeout: Duration,
        stop: &Arc<StopToken>,
    ) -> CommandResult;
}

/// Ciò che il motore chiede all'app: il worktree di un giro che modifica file (una Sessione di
/// T2), la sua chiusura, le definizioni degli agenti e i bot che esistono.
pub trait RunHost: Send + Sync {
    /// `(cartella, id della Sessione)`.
    fn open_worktree(
        &self,
        project_id: &str,
        root: &Path,
        title: &str,
    ) -> CortexResult<(PathBuf, String)>;
    /// Il giro è finito: `ok` = pronto da rivedere (Approva/Scarta nella Sessione).
    fn close_worktree(&self, session_id: &str, ok: bool);
    /// I bot che un passo può usare in questo progetto: abilitati qui e non archiviati.
    fn bot_ids(&self, project_id: &str) -> Option<Vec<String>>;
}

/// La definizione di un agente della cartella: corpo del `.md` (senza frontmatter) e modello.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AgentDefinition {
    pub path: String,
    pub body: String,
    pub model: Option<String>,
}

/// Gli agenti che un passo può far partire: quelli del repo **e** quelli dei plugin abilitati con i
/// file su questo Mac (nel repo o nella cache dei plugin di Claude Code, `plugins_dir`). A parità di
/// nome vince il primo della mappa (il repo prima dei plugin).
pub fn agent_definitions(
    root: &Path,
    plugins_dir: Option<&Path>,
) -> HashMap<String, AgentDefinition> {
    use crate::agentic::{confined::Places, scan, Location};
    let mut out = HashMap::new();
    let opts = scan::ScanOptions {
        plugins_dir: plugins_dir.map(Path::to_path_buf),
        ..Default::default()
    };
    let Ok(c) = Places::open(root, plugins_dir) else {
        return out;
    };
    let map = scan::scan_with(&c, "", &opts);
    for a in map.agents.iter().filter(|a| a.location == Location::Local) {
        let Some(text) = c.read_text(&a.path, crate::agentic::detail::MAX_AGENT_FILE) else {
            continue;
        };
        let (_, body) = crate::agentic::frontmatter::parse(&text);
        out.entry(a.name.clone()).or_insert(AgentDefinition {
            path: a.path.clone(),
            body: body.trim().to_string(),
            model: a.model.clone(),
        });
    }
    out
}

/* ---------- Il motore ---------- */

#[derive(Clone)]
pub struct EngineConfig {
    pub clock: Clock,
    /// Il timer di HOTL e del budget di tempo (nei test spento: si chiama `tick`).
    pub timer: bool,
    /// Dove tenere le ancore del notaio (fuori dal repo, nei dati dell'app). `None` = niente ancore.
    pub anchors: Option<PathBuf>,
    /// La cache dei plugin di Claude Code da cui prendere gli agenti dei plugin installati (T9).
    /// `None` = solo il repo (default, e sempre nei test che non la preparano in `/tmp`).
    pub plugins_dir: Option<PathBuf>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        EngineConfig {
            clock: Arc::new(Utc::now),
            timer: true,
            anchors: None,
            plugins_dir: None,
        }
    }
}

/// Chi ascolta un giro (il `Channel` di `start_run`).
pub type Sink = Arc<dyn Fn(&RunView) + Send + Sync>;
/// Un giro è cambiato: `(projectId, pipelineId, runId)` (evento `pipelines-changed`).
pub type OnChanged = Arc<dyn Fn(&str, &str, &str) + Send + Sync>;

struct Live {
    pipeline: Pipeline,
    pdir: PathBuf,
    rdir: PathBuf,
    record: RunRecord,
    notary: NotaryWriter,
    stops: HashMap<String, Arc<StopToken>>,
    /// Ultima uscita di ogni passo (la consegna).
    outputs: HashMap<String, String>,
    /// Sfide già usate per una correzione (una per coppia).
    challenged: HashSet<(String, String)>,
    /// Passo da rifare con questa sfida.
    corrections: HashMap<String, String>,
    /// Cancelli COMMAND dopo passi `edit` che hai approvato: il comando può partire.
    cleared: HashSet<String>,
    /// Passi `edit` finiti in questo giro: un sì a un COMMAND vale per i file che hai visto.
    edits_done: u64,
    /// Per ogni COMMAND in attesa, `edits_done` quando ha chiesto il tuo sì.
    gate_edits: HashMap<String, u64>,
    /// Il file `.git` del worktree com'era all'avvio: un passo che scrive non deve toccarlo (porterebbe
    /// i comandi git di Cortex su un gitdir scelto da lui, con la sua config).
    git_marker: Option<Vec<u8>>,
    agents: HashMap<String, AgentDefinition>,
    sink: Option<Sink>,
    last_where: String,
}

pub struct Engine {
    gate: Arc<WriteGate>,
    hub: Arc<Hub>,
    exec: Arc<dyn Executor>,
    host: Mutex<Option<Arc<dyn RunHost>>>,
    cfg: EngineConfig,
    runs: Mutex<HashMap<String, Arc<Mutex<Live>>>>,
    on_changed: Mutex<Option<OnChanged>>,
    me: Mutex<Weak<Engine>>,
    wake: (Mutex<bool>, Condvar),
    shutdown: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn valid_run_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub fn pipeline_dir(root: &Path, id: &str) -> PathBuf {
    root.join(model::PIPELINES_DIR).join(id)
}

/// Un link simbolico lungo la strada della pipeline (cartelle, `runs/`, i file che Cortex legge e
/// scrive): un repo clonato può contenerne uno che porta fuori, e Cortex ci scriverebbe i giri o
/// manderebbe all'agente un file di fuori. Non si segue.
fn link_in(root: &Path, id: &str) -> Option<PathBuf> {
    let pdir = pipeline_dir(root, id);
    let mut cur = root.to_path_buf();
    let mut check = vec![];
    for c in Path::new(model::PIPELINES_DIR).join(id).components() {
        cur.push(c);
        check.push(cur.clone());
    }
    check.push(pdir.join(RUNS_DIR));
    for f in [
        model::PIPELINE_FILE,
        model::SPEC_FILE,
        model::QUESTIONS_FILE,
    ] {
        check.push(pdir.join(f));
    }
    check
        .into_iter()
        .find(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink()))
}

/// La cartella della pipeline, se nessun pezzo della strada è un link.
pub fn checked_pipeline_dir(root: &Path, id: &str) -> CortexResult<PathBuf> {
    if !model::valid_pipeline_id(id) {
        return Err(CortexError::NotFound("Pipeline non trovata.".into()));
    }
    if let Some(p) = link_in(root, id) {
        let shown = p.strip_prefix(root).unwrap_or(&p).display().to_string();
        return Err(CortexError::Conflict(format!(
            "{shown} è un link simbolico: per sicurezza Cortex non lo segue (potrebbe portare fuori dal progetto)."
        )));
    }
    Ok(pipeline_dir(root, id))
}

/// Le domande di una pipeline (file assente = nessuna).
pub fn read_questions(pdir: &Path) -> Vec<Question> {
    std::fs::read_to_string(pdir.join(model::QUESTIONS_FILE))
        .map(|t| model::parse_questions(&t).questions)
        .unwrap_or_default()
}

fn cap(s: &str, limit: usize) -> String {
    if s.len() <= limit {
        return s.to_string();
    }
    let mut cut = limit;
    while !s.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}\n…(tagliato)", &s[..cut])
}

fn short(s: &str, n: usize) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= n {
        one
    } else {
        format!("{}…", one.chars().take(n).collect::<String>())
    }
}

/// Le righe «SFIDA: …» di una risposta.
pub fn challenges_in(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let t = l.trim().trim_start_matches(['-', '*', ' ']);
            let up = t.get(..6)?.to_uppercase();
            (up == "SFIDA:").then(|| t[6..].trim().to_string())
        })
        .filter(|s| !s.is_empty())
        .collect()
}

/// «Dove siamo, adesso»: chi è in corso, chi aspetta chi, chi è bloccato.
pub fn where_now(p: &Pipeline, r: &RunRecord) -> String {
    let st = |id: &str| r.nodes.get(id).map(|n| n.state).unwrap_or_default();
    let mut parts = vec![];
    let running: Vec<String> = p
        .nodes
        .iter()
        .filter(|n| st(n.id()) == NodeState::Running)
        .map(|n| n.name())
        .collect();
    if !running.is_empty() {
        parts.push(format!("{} in corso", running.join(", ")));
    }
    for n in p.nodes.iter().filter(|n| st(n.id()) == NodeState::Gate) {
        if let Node::Gate { schema, .. } = n {
            parts.push(match schema {
                GateSchema::Hotl => format!("«{}» aspetta te (passa da solo)", n.name()),
                _ => format!("«{}» aspetta te", n.name()),
            });
        }
    }
    for n in p.nodes.iter().filter(|n| st(n.id()) == NodeState::Blocked) {
        let why = r
            .nodes
            .get(n.id())
            .and_then(|x| x.note.clone())
            .unwrap_or_default();
        parts.push(format!("{} bloccato ({why})", n.name()));
    }
    match r.status {
        RunStatus::Running if parts.is_empty() => "Il giro va avanti.".into(),
        RunStatus::Running => parts.join(" · "),
        RunStatus::Done => "Fatto: tutti i passi sono chiusi.".into(),
        RunStatus::Failed => format!(
            "Giro fermo: {}",
            r.note.clone().unwrap_or_else(|| "non riuscito".into())
        ),
        RunStatus::Stopped => "Giro fermato.".into(),
        RunStatus::Interrupted => "Giro interrotto: l'app si è chiusa mentre girava.".into(),
    }
}

impl Engine {
    /// La cache dei plugin di Claude Code che il motore legge (vedi [`EngineConfig::plugins_dir`]).
    pub fn plugins_dir(&self) -> Option<&Path> {
        self.cfg.plugins_dir.as_deref()
    }

    pub fn new(
        gate: Arc<WriteGate>,
        hub: Arc<Hub>,
        exec: Arc<dyn Executor>,
        cfg: EngineConfig,
    ) -> Arc<Self> {
        let e = Arc::new(Engine {
            gate,
            hub,
            exec,
            host: Mutex::new(None),
            cfg,
            runs: Mutex::new(HashMap::new()),
            on_changed: Mutex::new(None),
            me: Mutex::new(Weak::new()),
            wake: (Mutex::new(false), Condvar::new()),
            shutdown: AtomicBool::new(false),
        });
        *lock(&e.me) = Arc::downgrade(&e);
        if e.cfg.timer {
            let weak = Arc::downgrade(&e);
            let _ = std::thread::Builder::new()
                .name("pipeline-timer".into())
                .spawn(move || timer_loop(weak));
        }
        e
    }

    pub fn set_host(&self, host: Arc<dyn RunHost>) {
        *lock(&self.host) = Some(host);
    }

    pub fn set_on_changed(&self, f: OnChanged) {
        *lock(&self.on_changed) = Some(f);
    }

    fn now(&self) -> DateTime<Utc> {
        (self.cfg.clock)()
    }

    fn stamp(&self) -> String {
        iso_ms::format(&self.now())
    }

    fn me(&self) -> Weak<Engine> {
        lock(&self.me).clone()
    }

    fn poke_timer(&self) {
        let (m, cv) = &self.wake;
        *lock(m) = true;
        cv.notify_all();
    }

    pub fn shutdown(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.poke_timer();
    }

    /// Il giro vivo (in questa istanza), se c'è.
    fn live(&self, run_id: &str) -> Option<Arc<Mutex<Live>>> {
        lock(&self.runs).get(run_id).cloned()
    }

    /// T12: who a pipeline run is, for «Running»: «Release», or «Release, step 3» for a node.
    pub fn starter_name(&self, run_id: &str, node: Option<&str>) -> Option<String> {
        let live = self.live(run_id)?;
        let l = lock(&live);
        let name = l.pipeline.name.clone();
        Some(
            match node.and_then(|n| l.pipeline.nodes.iter().position(|x| x.id() == n)) {
                Some(i) => format!("{name}, step {}", i + 1),
                None => name,
            },
        )
    }

    pub fn is_live(&self, run_id: &str) -> bool {
        self.live(run_id).is_some()
    }

    /// I giri vivi di una pipeline di un progetto.
    pub fn live_runs(&self, project_id: &str, pipeline_id: &str) -> Vec<String> {
        // Prima si copiano i giri, poi si guardano: mai il lock dell'elenco insieme a quello di un
        // giro in quest'ordine (`changed` li prende al contrario).
        let runs: Vec<(String, Arc<Mutex<Live>>)> = lock(&self.runs)
            .iter()
            .map(|(id, l)| (id.clone(), Arc::clone(l)))
            .collect();
        runs.into_iter()
            .filter(|(_, l)| {
                let l = lock(l);
                l.record.project_id.eq_ignore_ascii_case(project_id)
                    && l.record.pipeline_id == pipeline_id
                    && l.record.status == RunStatus::Running
            })
            .map(|(id, _)| id)
            .collect()
    }

    pub fn view(&self, run_id: &str) -> Option<RunView> {
        let live = self.live(run_id)?;
        let l = lock(&live);
        Some(self.view_of(&l))
    }

    fn view_of(&self, l: &Live) -> RunView {
        RunView {
            record: l.record.clone(),
            notary: l.notary.entries.clone(),
            check: self.anchored(
                &l.record.id,
                notary::verify(l.notary.path()),
                &notary::read(l.notary.path()),
            ),
            where_now: where_now(&l.pipeline, &l.record),
            live: true,
        }
    }

    /* ---------- Avvio ---------- */

    /// Avvia un giro. La pipeline deve essere valida; un giro alla volta per pipeline.
    pub fn start(
        &self,
        project_id: &str,
        root: &Path,
        pipeline_id: &str,
        by: Starter,
        sink: Option<Sink>,
    ) -> CortexResult<RunView> {
        self.start_checked(project_id, root, pipeline_id, by, sink, None)
    }

    /// Come `start`, ma solo se `pipeline.json` è ancora quello che l'utente ha visto e confermato
    /// (`expected_hash`): se è cambiato nel frattempo (comandi compresi), niente giro.
    pub fn start_checked(
        &self,
        project_id: &str,
        root: &Path,
        pipeline_id: &str,
        by: Starter,
        sink: Option<Sink>,
        expected_hash: Option<&str>,
    ) -> CortexResult<RunView> {
        self.gate.check()?;
        let pdir = checked_pipeline_dir(root, pipeline_id)?;
        let (p, hash) = super::load_file_hashed(&pdir)?;
        if expected_hash.is_some_and(|h| h != hash) {
            return Err(CortexError::Conflict(
                "pipeline.json è cambiato dopo che l'hai aperto: rileggi la pipeline prima di avviarla.".into(),
            ));
        }
        let agents = agent_definitions(root, self.cfg.plugins_dir.as_deref());
        let host = lock(&self.host).clone();
        let known = model::Known {
            agents: Some(agents.keys().cloned().collect()),
            bots: host.as_ref().and_then(|h| h.bot_ids(project_id)),
        };
        let mut issues = model::validate(&p, &known);
        issues.extend(model::validate_questions(&p, &read_questions(&pdir)));
        if !issues.is_empty() {
            return Err(CortexError::Conflict(format!(
                "La pipeline non è valida: {}",
                issues
                    .iter()
                    .map(|i| i.message.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            )));
        }
        if !self.live_runs(project_id, pipeline_id).is_empty() {
            return Err(CortexError::Conflict(
                "C'è già un giro in corso di questa pipeline: aspettalo o fermalo.".into(),
            ));
        }
        let (workdir, session_id) = if p.needs_worktree() {
            let host = host.ok_or_else(|| {
                CortexError::NotAvailable("Worktree non disponibili in questa prova.".into())
            })?;
            let (dir, sid) =
                host.open_worktree(project_id, root, &format!("Pipeline {}", p.name))?;
            // Un link del repo che porta fuori sarebbe una porta per Edit/Write (anche verso il gitdir).
            if let Some(why) = links_out_of(&dir) {
                host.close_worktree(&sid, false);
                return Err(CortexError::Conflict(why));
            }
            (dir, Some(sid))
        } else {
            (root.to_path_buf(), None)
        };
        let marker = git_marker(&workdir, session_id.is_some());
        let now = self.now();
        let run_id = format!(
            "{}-{:04x}",
            now.with_timezone(&chrono::Local).format("%Y%m%d-%H%M%S"),
            rand_u16()
        );
        let rdir = pdir.join(RUNS_DIR).join(&run_id);
        std::fs::create_dir_all(rdir.join(HANDOFFS_DIR))
            .map_err(|e| CortexError::io("cartella del giro", &e))?;
        let nodes = p
            .nodes
            .iter()
            .map(|n| (n.id().to_string(), NodeRun::default()))
            .collect();
        let record = RunRecord {
            version: RUN_VERSION,
            id: run_id.clone(),
            pipeline_id: p.id.clone(),
            pipeline_name: p.name.clone(),
            project_id: project_id.to_uppercase(),
            status: RunStatus::Running,
            started_by: by.clone(),
            started_at: iso_ms::format(&now),
            ended_at: None,
            workdir: workdir.to_string_lossy().into_owned(),
            session_id,
            nodes,
            turns_used: 0,
            max_turns: p.max_steps(),
            note: None,
        };
        let mut live = Live {
            notary: NotaryWriter::new(rdir.join(notary::NOTARY_FILE)),
            pdir,
            rdir,
            record,
            stops: HashMap::new(),
            outputs: HashMap::new(),
            challenged: HashSet::new(),
            corrections: HashMap::new(),
            cleared: HashSet::new(),
            edits_done: 0,
            gate_edits: HashMap::new(),
            git_marker: marker,
            agents,
            sink,
            last_where: String::new(),
            pipeline: p,
        };
        let count =
            |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        let text = format!(
            "Giro avviato da {} · {}, {}, {} · lavora in {}",
            starter_text(&by),
            count(live.pipeline.steps(), "passo", "passi"),
            count(live.pipeline.gates(), "cancello", "cancelli"),
            count(live.pipeline.challenges(), "sfida", "sfide"),
            live.record.workdir
        );
        self.note(
            &mut live,
            Draft::new(NotaryKind::Giro, text).by(&starter_text(&by)),
        );
        let arc = Arc::new(Mutex::new(live));
        lock(&self.runs).insert(run_id.clone(), Arc::clone(&arc));
        {
            let l = lock(&arc);
            self.register_running(&l);
        }
        {
            let mut l = lock(&arc);
            self.advance(&arc, &mut l);
            self.changed(&mut l);
        }
        self.poke_timer();
        let view = self.view_of(&lock(&arc));
        Ok(view)
    }

    fn register_running(&self, l: &Live) {
        let weak = self.me();
        let id = l.record.id.clone();
        let mut item = RunningItem::new(
            RunningKind::Pipeline,
            &l.record.id,
            Some(&l.record.project_id),
            &running_title(l),
            l.record.started_by.clone(),
        )
        .with_workdir(Some(match l.record.session_id {
            Some(_) => {
                let slug = Path::new(&l.record.workdir)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Workdir::session(&l.record.workdir, &slug)
            }
            None => Workdir::project(&l.record.workdir),
        }));
        if let Some(d) = iso_ms::parse(&l.record.started_at) {
            item.started_at = d;
        }
        self.hub.running.start(
            item,
            Arc::new(move || {
                if let Some(e) = weak.upgrade() {
                    let _ = e.stop(&id);
                }
            }),
        );
    }

    /* ---------- Avanzamento ---------- */

    fn note(&self, l: &mut Live, d: Draft) {
        let at = self.stamp();
        if let Ok(e) = l.notary.append(d, at) {
            if let Some(path) = self.anchor_path(&l.record.id) {
                let a = notary::Anchor {
                    seq: e.seq,
                    hash: e.hash,
                };
                if let Ok(bytes) = serde_json::to_vec(&a) {
                    let _ = path.parent().map(std::fs::create_dir_all);
                    let _ = json_io::write_atomic(&path, &bytes);
                }
            }
        }
    }

    fn anchor_path(&self, run_id: &str) -> Option<PathBuf> {
        let dir = self.cfg.anchors.as_ref()?;
        valid_run_id(run_id).then(|| dir.join(format!("{run_id}.json")))
    }

    /// L'esito della catena confrontato con l'ancora del giro (se le ancore sono accese).
    pub fn anchored(
        &self,
        run_id: &str,
        check: NotaryCheck,
        entries: &[NotaryEntry],
    ) -> NotaryCheck {
        let Some(path) = self.anchor_path(run_id) else {
            return check;
        };
        let anchor = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<notary::Anchor>(&b).ok());
        notary::with_anchor(check, entries, anchor.as_ref())
    }

    fn set(&self, l: &mut Live, id: &str, f: impl FnOnce(&mut NodeRun)) {
        if let Some(n) = l.record.nodes.get_mut(id) {
            f(n);
        }
    }

    fn state(l: &Live, id: &str) -> NodeState {
        l.record.nodes.get(id).map(|n| n.state).unwrap_or_default()
    }

    /// Un predecessore lascia partire chi viene dopo: fatto, o cancello `ON` che aspetta.
    fn satisfied(l: &Live, id: &str) -> bool {
        match Self::state(l, id) {
            NodeState::Done => true,
            NodeState::Gate | NodeState::Running => matches!(
                l.pipeline.node(id),
                Some(Node::Gate {
                    control: Control::On,
                    ..
                })
            ),
            _ => false,
        }
    }

    /// Un passo a monte (lungo i passaggi) sta rifacendo il lavoro dopo una sfida: chi viene dopo
    /// aspetta la correzione, anche se il suo predecessore diretto ha già consegnato.
    fn upstream_correcting(l: &Live, id: &str) -> bool {
        if l.corrections.is_empty() {
            return false;
        }
        let mut seen: HashSet<&str> = HashSet::new();
        let mut todo: Vec<&str> = l.pipeline.preds(id);
        while let Some(p) = todo.pop() {
            if !seen.insert(p) {
                continue;
            }
            if l.corrections.contains_key(p) {
                return true;
            }
            todo.extend(l.pipeline.preds(p));
        }
        false
    }

    /// Fa partire tutto ciò che può partire, poi guarda se il giro è finito.
    fn advance(&self, arc: &Arc<Mutex<Live>>, l: &mut Live) {
        if l.record.status != RunStatus::Running {
            return;
        }
        let questions = read_questions(&l.pdir);
        loop {
            let mut started = false;
            for id in model::order(&l.pipeline) {
                if l.record.status != RunStatus::Running {
                    return;
                }
                let st = Self::state(l, &id);
                if st != NodeState::Pending && st != NodeState::Blocked {
                    continue;
                }
                let preds_ok = l.pipeline.preds(&id).iter().all(|p| Self::satisfied(l, p))
                    && !Self::upstream_correcting(l, &id);
                if !preds_ok {
                    if st == NodeState::Blocked {
                        self.set(l, &id, |n| {
                            n.state = NodeState::Pending;
                            n.note = None;
                        });
                    }
                    continue;
                }
                if let Some(q) = questions.iter().find(|q| q.blocks == id && q.open()) {
                    let why = format!("aspetta la risposta a {} di questions.md", q.id);
                    self.set(l, &id, |n| {
                        n.state = NodeState::Blocked;
                        n.note = Some(why);
                    });
                    continue;
                }
                // Un comando approvato gira sui file che hai visto: nessun passo che scrive parte
                // nello stesso worktree finché non ha finito (si riprova quando il comando chiude).
                let command_running = l.pipeline.nodes.iter().any(|n| {
                    matches!(
                        n,
                        Node::Gate {
                            schema: GateSchema::Command,
                            ..
                        }
                    ) && Self::state(l, n.id()) == NodeState::Running
                });
                let writes = l.pipeline.node(&id).is_some_and(Node::may_write);
                if command_running && writes {
                    continue;
                }
                self.start_node(arc, l, &id);
                started = true;
            }
            if !started {
                break;
            }
        }
        let all_done = l.record.nodes.values().all(|n| n.state == NodeState::Done);
        if all_done {
            self.finish(l, RunStatus::Done, None);
            return;
        }
        // Niente in corso: il giro aspetta qualcuno. «Dove siamo» nel registro, una volta.
        let busy = l
            .record
            .nodes
            .values()
            .any(|n| n.state == NodeState::Running);
        if !busy {
            let w = where_now(&l.pipeline, &l.record);
            if w != l.last_where {
                l.last_where = w.clone();
                self.note(
                    l,
                    Draft::new(NotaryKind::Dove, format!("Dove siamo: {w}")).by("Cortex"),
                );
            }
        }
    }

    fn start_node(&self, arc: &Arc<Mutex<Live>>, l: &mut Live, id: &str) {
        let Some(node) = l.pipeline.node(id).cloned() else {
            return;
        };
        let at = self.stamp();
        match node {
            Node::Step { actor, access, .. } => {
                if l.record.turns_used >= l.record.max_turns {
                    let why = format!(
                        "budget esaurito: {} turni di agente su {}",
                        l.record.turns_used, l.record.max_turns
                    );
                    self.fail(l, &why);
                    return;
                }
                l.record.turns_used += 1;
                let executor = actor.label();
                self.set(l, id, |n| {
                    n.state = NodeState::Running;
                    n.executor = Some(executor);
                    n.started_at = Some(at);
                    n.ended_at = None;
                    n.note = None;
                    n.attempts += 1;
                });
                let job = self.job_for(l, id, &actor, access);
                let stop = StopToken::new();
                l.stops.insert(id.to_string(), Arc::clone(&stop));
                let (exec, weak, arc2, nid) = (
                    Arc::clone(&self.exec),
                    self.me(),
                    Arc::clone(arc),
                    id.to_string(),
                );
                let _ = std::thread::Builder::new()
                    .name(format!("pipeline-{id}"))
                    .spawn(move || {
                        let r = exec.turn(&job, &stop);
                        if let Some(e) = weak.upgrade() {
                            e.step_done(&arc2, &nid, r);
                        }
                    });
            }
            Node::Gate {
                schema,
                command,
                timeout,
                rule,
                ..
            } => match schema {
                GateSchema::Hitl | GateSchema::Hotl => {
                    let deadline = (schema == GateSchema::Hotl).then(|| {
                        let secs = timeout
                            .unwrap_or(model::DEFAULT_HOTL_SECS)
                            .min(model::MAX_GATE_TIMEOUT_SECS);
                        self.now() + chrono::Duration::seconds(secs as i64)
                    });
                    self.set(l, id, |n| {
                        n.state = NodeState::Gate;
                        n.executor = Some("tu".into());
                        n.started_at = Some(at);
                        n.deadline = deadline.map(|d| iso_ms::format(&d));
                    });
                    let name = node_name(l, id);
                    let text = match deadline {
                        Some(d) => format!(
                            "«{name}» (HOTL) aspetta te: passa da solo alle {} se nessuno interviene.",
                            d.with_timezone(&chrono::Local).format("%H:%M")
                        ),
                        None => format!("«{name}» (HITL) aspetta te: senza il tuo sì non si passa."),
                    };
                    self.note(
                        l,
                        Draft::new(NotaryKind::Cancello, text)
                            .node(id)
                            .outcome("in attesa")
                            .by("Cortex"),
                    );
                    let mut detail = if rule.trim().is_empty() {
                        format!(
                            "Cancello {} della pipeline «{}».",
                            schema.as_str(),
                            l.pipeline.name
                        )
                    } else {
                        rule.clone()
                    };
                    if let Some(d) = deadline {
                        detail.push_str(&format!(
                            " Se non intervieni passa da solo alle {}.",
                            d.with_timezone(&chrono::Local).format("%H:%M")
                        ));
                    }
                    self.hub.attentions.raise(
                        Attention::new(
                            AttentionKind::PipelineGate,
                            AttentionSource::new(
                                SourceType::Pipeline,
                                &gate_source(&l.record.id, id),
                            ),
                            &format!("«{}» aspetta te: {name}", l.pipeline.name),
                            &detail,
                        )
                        .project(&l.record.project_id)
                        .urgent(schema == GateSchema::Hitl)
                        .actions(&[
                            AttentionAction::Approve,
                            AttentionAction::Reject,
                            AttentionAction::Open,
                        ]),
                    );
                    self.register_running(l);
                    self.poke_timer();
                }
                GateSchema::Command if l.pipeline.may_write() && !l.cleared.contains(id) => {
                    // Un agente con Edit/Write (su qualunque ramo: il worktree è uno) può aver cambiato
                    // i file, anche lo script: il comando non parte senza il tuo sì, dopo il diff.
                    let cmd = command.unwrap_or_default();
                    let edits = l.edits_done;
                    l.gate_edits.insert(id.to_string(), edits);
                    self.set(l, id, |n| {
                        n.state = NodeState::Gate;
                        n.executor = Some("tu".into());
                        n.started_at = Some(at);
                        n.note = Some(format!("prima di eseguire «{cmd}» serve il tuo sì"));
                    });
                    let name = node_name(l, id);
                    self.note(
                        l,
                        Draft::new(
                            NotaryKind::Cancello,
                            format!("«{name}» (COMMAND) aspetta te: «{cmd}» girerebbe su file che agenti o bot possono aver cambiato."),
                        )
                        .node(id)
                        .outcome("in attesa")
                        .by("Cortex"),
                    );
                    self.hub.attentions.raise(
                        Attention::new(
                            AttentionKind::PipelineGate,
                            AttentionSource::new(
                                SourceType::Pipeline,
                                &gate_source(&l.record.id, id),
                            ),
                            &format!("«{}» aspetta te: {name}", l.pipeline.name),
                            &if l.pipeline.needs_worktree() {
                                format!("Sta per eseguire «{cmd}» nella cartella di lavoro, dove agenti o bot possono aver cambiato file. Guarda il diff della Sessione prima di approvare.")
                            } else {
                                format!("Sta per eseguire «{cmd}» nel progetto, dopo passi affidati a bot che possono aver cambiato file. Guarda lo stato del repo prima di approvare.")
                            },
                        )
                        .project(&l.record.project_id)
                        .urgent(true)
                        .actions(&[
                            AttentionAction::Approve,
                            AttentionAction::Reject,
                            AttentionAction::Open,
                        ]),
                    );
                    self.register_running(l);
                }
                GateSchema::Command => {
                    let cmd = command.unwrap_or_default();
                    self.set(l, id, |n| {
                        n.state = NodeState::Running;
                        n.executor = Some("comando".into());
                        n.started_at = Some(at);
                        n.note = Some(format!("$ {cmd}"));
                    });
                    let stop = StopToken::new();
                    l.stops.insert(id.to_string(), Arc::clone(&stop));
                    let cwd = PathBuf::from(&l.record.workdir);
                    let limit = Duration::from_secs(
                        timeout
                            .unwrap_or(model::DEFAULT_COMMAND_SECS)
                            .min(model::MAX_GATE_TIMEOUT_SECS),
                    );
                    let (exec, weak, arc2, nid) = (
                        Arc::clone(&self.exec),
                        self.me(),
                        Arc::clone(arc),
                        id.to_string(),
                    );
                    let _ = std::thread::Builder::new()
                        .name(format!("pipeline-cmd-{id}"))
                        .spawn(move || {
                            let r = exec.command(&cmd, &cwd, limit, &stop);
                            if let Some(e) = weak.upgrade() {
                                e.command_done(&arc2, &nid, &cmd, r);
                            }
                        });
                }
            },
        }
    }

    /// Il prompt di un passo: chi è, cosa riceve, cosa sfida, spec e risposte.
    fn job_for(&self, l: &Live, id: &str, actor: &Actor, access: Access) -> TurnJob {
        let p = &l.pipeline;
        let Some(Node::Step { role, checks, .. }) = p.node(id) else {
            unreachable!("job_for su un cancello")
        };
        let mut prompt = format!(
            "Pipeline «{}» · giro {}\nPasso: {id}\nRuolo: {}\n",
            p.name,
            l.record.id,
            if role.trim().is_empty() {
                "(non dichiarato)"
            } else {
                role
            }
        );
        if !p.goal.trim().is_empty() {
            prompt.push_str(&format!("Obiettivo della pipeline: {}\n", p.goal.trim()));
        }
        for c in checks {
            prompt.push_str(&format!(
                "Controllo {}: {}\n",
                match c.kind {
                    Control::In => "IN (prima di cominciare)",
                    Control::On => "ON (sulla tua uscita)",
                },
                c.label
            ));
        }
        let spec = std::fs::read_to_string(l.pdir.join(model::SPEC_FILE)).unwrap_or_default();
        prompt.push_str("\n## Specifica viva (spec.md)\n\n");
        prompt.push_str(if spec.trim().is_empty() {
            "(nessuna)"
        } else {
            spec.trim()
        });
        prompt.push('\n');
        let qs: Vec<Question> = read_questions(&l.pdir)
            .into_iter()
            .filter(|q| !q.open())
            .collect();
        if !qs.is_empty() {
            prompt.push_str("\n## Decisioni di questions.md\n\n");
            for q in qs {
                prompt.push_str(&format!(
                    "- {} {} → {}\n",
                    q.id,
                    q.text,
                    q.answer.unwrap_or_default()
                ));
            }
        }
        let preds = p.preds(id);
        prompt.push_str("\n## Consegne ricevute\n");
        if preds.is_empty() {
            prompt.push_str("\nNessuna: parti da qui.\n");
        }
        for pr in preds {
            let text = handoff_of(l, pr);
            prompt.push_str(&format!(
                "\n### da {pr} ({})\n\n{}\n",
                node_name(l, pr),
                cap(text.trim(), HANDOFF_LIMIT)
            ));
        }
        let targets: Vec<&str> = p
            .edges
            .iter()
            .filter(|e| e.kind == EdgeKind::Challenge && e.from == id)
            .map(|e| e.to.as_str())
            .filter(|t| l.outputs.contains_key(*t))
            .collect();
        if !targets.is_empty() {
            prompt.push_str("\n## Da sfidare\n\nMetti in discussione il lavoro qui sotto. Per ogni problema scrivi una riga che comincia con «SFIDA:»; se non ne trovi, non scriverne.\n");
            for t in targets {
                let label = p
                    .edges
                    .iter()
                    .find(|e| e.kind == EdgeKind::Challenge && e.from == id && e.to == t)
                    .and_then(|e| e.label.clone())
                    .unwrap_or_default();
                prompt.push_str(&format!(
                    "\n### {t} ({}){}\n\n{}\n",
                    node_name(l, t),
                    if label.is_empty() {
                        String::new()
                    } else {
                        format!(" · {label}")
                    },
                    cap(
                        l.outputs.get(t).map(|s| s.trim()).unwrap_or(""),
                        HANDOFF_LIMIT
                    )
                ));
            }
        }
        if let Some(c) = l.corrections.get(id) {
            prompt.push_str(&format!(
                "\n## Correzione richiesta\n\nIl tuo lavoro è stato sfidato:\n\n{c}\n\nRivedi la tua consegna tenendone conto.\n"
            ));
        }
        prompt.push_str(
            "\nRispondi con la tua consegna per chi viene dopo: concreta, in italiano.\n",
        );

        let (agent_id, sub) = match actor {
            Actor::Agent { agent_id } => (Some(agent_id.as_str()), None),
            Actor::Sub { agent_id, name } => (Some(agent_id.as_str()), Some(name.as_str())),
            Actor::Bot { .. } => (None, None),
        };
        let def = agent_id.and_then(|a| l.agents.get(a));
        let mut system = String::new();
        if let Some(d) = def {
            system.push_str(&format!(
                "Sei l'agente «{}» ({}).",
                agent_id.unwrap_or(""),
                d.path
            ));
            if let Some(s) = sub {
                system.push_str(&format!(" In questo passo fai il sotto-agente «{s}»."));
            }
            system.push_str("\n\n");
            system.push_str(&cap(&d.body, SPEC_LIMIT));
            system.push_str("\n\n");
        }
        system.push_str(&format!(
            "Lavori in un passo della pipeline «{}» di Cortex: cooperazione fra agenti, non una CI. {}",
            p.name,
            match access {
                Access::Read => "In questo passo leggi e basta: non modificare file.",
                Access::Edit => "In questo passo puoi modificare i file della cartella di lavoro (un worktree git): niente comandi di shell.",
            }
        ));
        TurnJob {
            project_id: l.record.project_id.clone(),
            pipeline_id: p.id.clone(),
            run_id: l.record.id.clone(),
            node_id: id.to_string(),
            cwd: PathBuf::from(&l.record.workdir),
            prompt,
            system,
            access,
            model: def.and_then(|d| d.model.clone()),
            bot_id: match actor {
                Actor::Bot { bot_id } => Some(bot_id.clone()),
                _ => None,
            },
        }
    }

    fn step_done(&self, arc: &Arc<Mutex<Live>>, id: &str, r: TurnResult) {
        let mut l = lock(arc);
        l.stops.remove(id);
        // `.git` del worktree si controlla sempre, anche se il giro è già fermo o fallito.
        let tampered = restore_git_marker(&l);
        if l.record.status != RunStatus::Running || Self::state(&l, id) != NodeState::Running {
            return;
        }
        if l.pipeline.node(id).is_some_and(Node::may_write) {
            l.edits_done += 1;
        }
        let r = match tampered {
            Some(why) => TurnResult {
                ok: false,
                text: r.text,
                error: Some(why),
            },
            None => r,
        };
        let at = self.stamp();
        let by = l
            .pipeline
            .node(id)
            .map(|n| match n {
                Node::Step { actor, .. } => actor.label(),
                _ => String::new(),
            })
            .unwrap_or_default();
        if !r.ok {
            let why = r
                .error
                .clone()
                .unwrap_or_else(|| "turno non riuscito".into());
            self.set(&mut l, id, |n| {
                n.state = NodeState::Failed;
                n.ended_at = Some(at);
                n.note = Some(why.clone());
            });
            let name = node_name(&l, id);
            self.note(
                &mut l,
                Draft::new(NotaryKind::Passo, format!("{name} non è riuscito: {why}"))
                    .node(id)
                    .outcome("fallito")
                    .by(&by),
            );
            let msg = format!("il passo «{}» non è riuscito", node_name(&l, id));
            self.fail(&mut l, &msg);
            self.changed(&mut l);
            return;
        }
        let corrected = l.corrections.remove(id).is_some();
        let file = l.rdir.join(HANDOFFS_DIR).join(format!("{id}.md"));
        let _ = json_io::write_atomic(&file, r.text.as_bytes());
        l.outputs.insert(id.to_string(), r.text.clone());
        self.set(&mut l, id, |n| {
            n.state = NodeState::Done;
            n.ended_at = Some(at);
            n.note = Some(short(&r.text, 140));
        });
        let name = node_name(&l, id);
        self.note(
            &mut l,
            Draft::new(
                NotaryKind::Passo,
                format!(
                    "{name} {}: {}",
                    if corrected {
                        "corregge dopo la sfida e consegna"
                    } else {
                        "consegna"
                    },
                    short(&r.text, 240)
                ),
            )
            .node(id)
            .outcome(if corrected { "corretto" } else { "fatto" })
            .by(&by),
        );
        // Le sfide di questo passo verso passi già fatti.
        let targets: Vec<String> = l
            .pipeline
            .edges
            .iter()
            .filter(|e| e.kind == EdgeKind::Challenge && e.from == id)
            .map(|e| e.to.clone())
            .collect();
        for t in targets {
            if Self::state(&l, &t) != NodeState::Done {
                continue;
            }
            let lines = challenges_in(&r.text);
            let tname = node_name(&l, &t);
            if lines.is_empty() {
                self.note(
                    &mut l,
                    Draft::new(
                        NotaryKind::Sfida,
                        format!("{name} non ha obiezioni su {tname}."),
                    )
                    .node(id)
                    .outcome("nessuna obiezione")
                    .verdict(Verdict::Accettata)
                    .by(&by),
                );
                continue;
            }
            let joined = lines.join(" · ");
            let first = l.challenged.insert((id.to_string(), t.clone()));
            self.note(
                &mut l,
                Draft::new(
                    NotaryKind::Sfida,
                    format!(
                        "{name} sfida {tname}: {joined}{}",
                        if first {
                            ". Si corregge."
                        } else {
                            ". Già corretto una volta: resta agli atti."
                        }
                    ),
                )
                .node(id)
                .outcome("sfida")
                .by(&by),
            );
            if first {
                l.corrections.insert(t.clone(), lines.join("\n"));
                self.set(&mut l, &t, |n| {
                    n.state = NodeState::Pending;
                    n.note = Some(format!("sfidato da {name}: si corregge"));
                });
            }
        }
        self.advance(arc, &mut l);
        self.changed(&mut l);
    }

    fn command_done(&self, arc: &Arc<Mutex<Live>>, id: &str, cmd: &str, r: CommandResult) {
        let mut l = lock(arc);
        l.stops.remove(id);
        let log = l.rdir.join(format!("{id}.log"));
        let _ = json_io::write_atomic(&log, r.output.as_bytes());
        if l.record.status != RunStatus::Running || Self::state(&l, id) != NodeState::Running {
            return;
        }
        let at = self.stamp();
        let name = node_name(&l, id);
        let tail = r
            .output
            .lines()
            .rev()
            .find(|x| !x.trim().is_empty())
            .map(|x| short(x, 160))
            .unwrap_or_default();
        if r.code == Some(0) {
            self.set(&mut l, id, |n| {
                n.state = NodeState::Done;
                n.ended_at = Some(at);
                n.note = Some(format!("$ {cmd} → esce 0"));
            });
            self.note(
                &mut l,
                Draft::new(
                    NotaryKind::Cancello,
                    format!("«{name}»: $ {cmd} esce 0, passa."),
                )
                .node(id)
                .outcome("esce 0")
                .verdict(Verdict::Accettata)
                .by("comando"),
            );
            self.advance(arc, &mut l);
        } else {
            let how = if r.timed_out {
                "fermato: troppo lungo".to_string()
            } else if r.stopped {
                "fermato".to_string()
            } else {
                match r.code {
                    Some(c) => format!("esce {c}"),
                    None => "terminato da un segnale".into(),
                }
            };
            self.set(&mut l, id, |n| {
                n.state = NodeState::Rejected;
                n.ended_at = Some(at);
                n.note = Some(format!(
                    "$ {cmd} → {how}{}",
                    if tail.is_empty() {
                        String::new()
                    } else {
                        format!(": {tail}")
                    }
                ));
            });
            self.note(
                &mut l,
                Draft::new(
                    NotaryKind::Cancello,
                    format!(
                        "«{name}»: $ {cmd} {how}{}. Respinto.",
                        if tail.is_empty() {
                            String::new()
                        } else {
                            format!(" ({tail})")
                        }
                    ),
                )
                .node(id)
                .outcome(&how)
                .verdict(Verdict::Respinta)
                .by("comando"),
            );
            let msg = format!("il cancello «{name}» ha respinto il giro ({how})");
            self.fail(&mut l, &msg);
        }
        self.changed(&mut l);
    }

    /* ---------- Decisioni, domande, tempo ---------- */

    /// Approva o respingi un cancello HITL/HOTL che aspetta.
    pub fn decide(
        &self,
        run_id: &str,
        gate_id: &str,
        approve: bool,
        note: Option<&str>,
    ) -> CortexResult<RunView> {
        self.gate.check()?;
        let arc = self
            .live(run_id)
            .ok_or_else(|| CortexError::NotFound("Il giro non è più in corso.".into()))?;
        let mut l = lock(&arc);
        if l.record.status != RunStatus::Running {
            return Err(CortexError::Conflict("Il giro non è più in corso.".into()));
        }
        let is_command = matches!(
            l.pipeline.node(gate_id),
            Some(Node::Gate {
                schema: GateSchema::Command,
                ..
            })
        );
        let is_gate = is_command || matches!(l.pipeline.node(gate_id), Some(Node::Gate { .. }));
        if !is_gate || Self::state(&l, gate_id) != NodeState::Gate {
            return Err(CortexError::Conflict(
                "Questo cancello non aspetta una decisione.".into(),
            ));
        }
        let at = self.stamp();
        let name = node_name(&l, gate_id);
        let note = note
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(String::from);
        let extra = note.as_ref().map(|n| format!(": {n}")).unwrap_or_default();
        if approve && is_command {
            // Il sì vale per i file di adesso: con un passo che scrive ancora al lavoro, si aspetta
            // (e l'Attenzione resta aperta).
            let writing: Vec<String> = l
                .pipeline
                .nodes
                .iter()
                .filter(|n| n.may_write() && Self::state(&l, n.id()) == NodeState::Running)
                .map(|n| node_name(&l, n.id()))
                .collect();
            if !writing.is_empty() {
                return Err(CortexError::Conflict(format!(
                    "{} sta ancora modificando file: approva il comando quando ha finito.",
                    writing.join(", ")
                )));
            }
            // Un passo che scrive ha finito dopo la richiesta: i file non sono più quelli che hai
            // visto. Il sì non vale; il prossimo vale per i file di adesso.
            let edits = l.edits_done;
            if l.gate_edits.get(gate_id).copied() != Some(edits) {
                l.gate_edits.insert(gate_id.to_string(), edits);
                self.note(
                    &mut l,
                    Draft::new(
                        NotaryKind::Cancello,
                        format!("«{name}»: sì non usato, i file sono cambiati dopo la richiesta."),
                    )
                    .node(gate_id)
                    .outcome("da riguardare")
                    .by("Cortex"),
                );
                return Err(CortexError::Conflict(
                    "Un passo che scrive ha cambiato file dopo la richiesta: riguarda il diff e approva di nuovo.".into(),
                ));
            }
        }
        self.hub
            .attentions
            .resolve_source(SourceType::Pipeline, &gate_source(run_id, gate_id));
        if approve && is_command {
            // Il sì fa partire il comando; l'esito lo decide comunque il comando.
            l.cleared.insert(gate_id.to_string());
            self.note(
                &mut l,
                Draft::new(
                    NotaryKind::Cancello,
                    format!("«{name}»: comando approvato da te{extra}, parte."),
                )
                .node(gate_id)
                .outcome("comando approvato")
                .verdict(Verdict::Accettata)
                .by("tu"),
            );
            self.start_node(&arc, &mut l, gate_id);
            self.register_running(&l);
        } else if approve {
            self.set(&mut l, gate_id, |n| {
                n.state = NodeState::Done;
                n.ended_at = Some(at);
                n.deadline = None;
                n.note = Some(format!("approvato da te{extra}"));
            });
            self.note(
                &mut l,
                Draft::new(
                    NotaryKind::Cancello,
                    format!("«{name}»: approvato da te{extra}."),
                )
                .node(gate_id)
                .outcome("approvato")
                .verdict(Verdict::Accettata)
                .by("tu"),
            );
            self.register_running(&l);
            self.advance(&arc, &mut l);
        } else {
            self.set(&mut l, gate_id, |n| {
                n.state = NodeState::Rejected;
                n.ended_at = Some(at);
                n.deadline = None;
                n.note = Some(format!("respinto da te{extra}"));
            });
            self.note(
                &mut l,
                Draft::new(
                    NotaryKind::Cancello,
                    format!("«{name}»: respinto da te{extra}."),
                )
                .node(gate_id)
                .outcome("respinto")
                .verdict(Verdict::Respinta)
                .by("tu"),
            );
            let msg = format!("respinto al cancello «{name}»");
            self.fail(&mut l, &msg);
        }
        self.changed(&mut l);
        Ok(self.view_of(&l))
    }

    /// Una domanda ha avuto risposta (o il default): i giri vivi lo registrano e ripartono.
    pub fn question_answered(&self, project_id: &str, pipeline_id: &str, q: &Question) {
        for id in self.live_runs(project_id, pipeline_id) {
            let Some(arc) = self.live(&id) else { continue };
            let mut l = lock(&arc);
            if l.record.status != RunStatus::Running {
                continue;
            }
            let how = if q.kept_default() {
                format!("tenuto il default «{}»", q.default)
            } else {
                format!("risposta «{}»", q.answer.clone().unwrap_or_default())
            };
            self.note(
                &mut l,
                Draft::new(NotaryKind::Domanda, format!("{} {}: {how}.", q.id, q.text))
                    .node(&q.blocks)
                    .outcome(if q.kept_default() {
                        "default"
                    } else {
                        "risposta"
                    })
                    .verdict(Verdict::Accettata)
                    .by("tu"),
            );
            self.advance(&arc, &mut l);
            self.changed(&mut l);
        }
    }

    /// Scadenze: HOTL che passano, budget di tempo. Restituisce la prossima scadenza.
    pub fn tick(&self) -> Option<DateTime<Utc>> {
        let now = self.now();
        let runs: Vec<Arc<Mutex<Live>>> = lock(&self.runs).values().cloned().collect();
        let mut next: Option<DateTime<Utc>> = None;
        let mut sooner = |d: DateTime<Utc>| {
            next = Some(next.map_or(d, |n: DateTime<Utc>| n.min(d)));
        };
        for arc in runs {
            let mut l = lock(&arc);
            if l.record.status != RunStatus::Running {
                continue;
            }
            let mut changed = false;
            if let Some(start) = iso_ms::parse(&l.record.started_at) {
                let limit = start + chrono::Duration::minutes(l.pipeline.max_minutes() as i64);
                if now >= limit {
                    let msg = format!(
                        "budget di tempo esaurito ({} minuti)",
                        l.pipeline.max_minutes()
                    );
                    self.fail(&mut l, &msg);
                    self.changed(&mut l);
                    continue;
                }
                sooner(limit);
            }
            let due: Vec<(String, DateTime<Utc>)> = l
                .record
                .nodes
                .iter()
                .filter(|(_, n)| n.state == NodeState::Gate)
                .filter_map(|(id, n)| Some((id.clone(), iso_ms::parse(n.deadline.as_deref()?)?)))
                .collect();
            for (id, d) in due {
                if now < d {
                    sooner(d);
                    continue;
                }
                let at = self.stamp();
                let name = node_name(&l, &id);
                self.hub
                    .attentions
                    .resolve_source(SourceType::Pipeline, &gate_source(&l.record.id, &id));
                self.set(&mut l, &id, |n| {
                    n.state = NodeState::Done;
                    n.ended_at = Some(at);
                    n.deadline = None;
                    n.note = Some("passato al timeout: nessuno è intervenuto".into());
                });
                self.note(
                    &mut l,
                    Draft::new(
                        NotaryKind::Cancello,
                        format!("«{name}» (HOTL): nessuno è intervenuto, passa al timeout."),
                    )
                    .node(&id)
                    .outcome("passato al timeout")
                    .verdict(Verdict::Accettata)
                    .by("tempo"),
                );
                changed = true;
            }
            if changed {
                self.register_running(&l);
                self.advance(&arc, &mut l);
                self.changed(&mut l);
            }
        }
        next
    }

    /* ---------- Fine ---------- */

    /// «Ferma»: tutto ciò che gira si ferma, il giro è `stopped`.
    pub fn stop(&self, run_id: &str) -> CortexResult<RunView> {
        let arc = self
            .live(run_id)
            .ok_or_else(|| CortexError::NotFound("Il giro non è più in corso.".into()))?;
        let mut l = lock(&arc);
        if l.record.status == RunStatus::Running {
            self.end(&mut l, RunStatus::Stopped, Some("fermato da te".into()));
            self.changed(&mut l);
        }
        Ok(self.view_of(&l))
    }

    /// All'uscita dell'app: i giri si fermano e restano `interrupted`.
    pub fn stop_all(&self) {
        let runs: Vec<Arc<Mutex<Live>>> = lock(&self.runs).values().cloned().collect();
        for arc in runs {
            let mut l = lock(&arc);
            if l.record.status == RunStatus::Running {
                self.end(
                    &mut l,
                    RunStatus::Interrupted,
                    Some("l'app si è chiusa".into()),
                );
                self.changed(&mut l);
            }
        }
        self.shutdown();
    }

    fn fail(&self, l: &mut Live, why: &str) {
        self.end(l, RunStatus::Failed, Some(why.to_string()));
    }

    fn finish(&self, l: &mut Live, status: RunStatus, note: Option<String>) {
        self.end(l, status, note);
    }

    fn end(&self, l: &mut Live, status: RunStatus, note: Option<String>) {
        if l.record.status != RunStatus::Running {
            return;
        }
        l.record.status = status;
        l.record.note = note.clone();
        l.record.ended_at = Some(self.stamp());
        for (_, s) in l.stops.drain() {
            s.stop();
        }
        let ids: Vec<String> = l.record.nodes.keys().cloned().collect();
        for id in ids {
            let st = Self::state(l, &id);
            if st == NodeState::Gate {
                self.hub
                    .attentions
                    .resolve_source(SourceType::Pipeline, &gate_source(&l.record.id, &id));
            }
            if matches!(
                st,
                NodeState::Running | NodeState::Gate | NodeState::Blocked
            ) {
                self.set(l, &id, |n| {
                    n.state = NodeState::Pending;
                    n.deadline = None;
                    n.note = Some("il giro si è fermato qui".into());
                });
            }
        }
        let text = match status {
            RunStatus::Done => "Giro finito: tutti i passi sono chiusi.".to_string(),
            RunStatus::Stopped => "Giro fermato da te.".into(),
            RunStatus::Interrupted => "Giro interrotto: l'app si è chiusa.".into(),
            _ => format!("Giro fallito: {}.", note.unwrap_or_default()),
        };
        let outcome = match status {
            RunStatus::Done => "finito",
            RunStatus::Stopped => "fermato",
            RunStatus::Interrupted => "interrotto",
            _ => "fallito",
        };
        self.note(
            l,
            Draft::new(NotaryKind::Giro, text)
                .outcome(outcome)
                .by("Cortex"),
        );
        // Prima di passare il worktree alla Sessione (diff, Approva), `.git` dev'essere quello di Cortex.
        let tampered = restore_git_marker(l).is_some();
        if tampered {
            self.note(
                l,
                Draft::new(
                    NotaryKind::Giro,
                    ".git della cartella di lavoro era cambiato: rimesso com'era.",
                )
                .outcome(".git rimesso")
                .by("Cortex"),
            );
        }
        if let (Some(sid), Some(host)) = (l.record.session_id.clone(), lock(&self.host).clone()) {
            host.close_worktree(&sid, status == RunStatus::Done && !tampered);
        }
        self.hub.ended(RunningKind::Pipeline, &l.record.id);
    }

    /// Salva `run.json`, avvisa chi ascolta; un giro finito lascia la lista dei vivi.
    fn changed(&self, l: &mut Live) {
        let _ = self.save(l);
        if l.record.status == RunStatus::Running {
            self.register_running(l);
        }
        let view = self.view_of(l);
        if let Some(s) = &l.sink {
            s(&view);
        }
        if l.record.status != RunStatus::Running {
            lock(&self.runs).remove(&l.record.id);
        }
        let f = lock(&self.on_changed).clone();
        if let Some(f) = f {
            f(&l.record.project_id, &l.record.pipeline_id, &l.record.id);
        }
    }

    fn save(&self, l: &Live) -> CortexResult<()> {
        self.gate.check()?;
        json_io::write_json_atomic_unescaped(&l.rdir.join(RUN_FILE), &l.record)
    }
}

/// Il file `.git` di un worktree (un file normale, non un link né una cartella).
fn git_marker(workdir: &Path, worktree: bool) -> Option<Vec<u8>> {
    if !worktree {
        return None;
    }
    let path = workdir.join(".git");
    let meta = std::fs::symlink_metadata(&path).ok()?;
    meta.file_type()
        .is_file()
        .then(|| std::fs::read(&path).ok())
        .flatten()
}

/// Le voci `.git` (maiuscole o minuscole) dentro il worktree, a parte quella della radice. Non segue
/// i link. `Err` se la cartella è troppo grande per controllarla tutta: si tratta come manomessa.
fn stray_git(root: &Path) -> Result<Vec<PathBuf>, ()> {
    let mut found = vec![];
    let mut stack = vec![root.to_path_buf()];
    let mut seen = 0usize;
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            seen += 1;
            if seen > STRAY_SCAN_LIMIT {
                return Err(());
            }
            let path = entry.path();
            let is_git = entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(".git");
            if is_git && dir == root {
                continue;
            }
            if is_git {
                found.push(path);
            } else if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                stack.push(path);
            }
        }
    }
    Ok(found)
}

/// Il primo link simbolico del worktree che porta fuori (o che non si risolve), se c'è.
fn links_out_of(root: &Path) -> Option<String> {
    let Ok(base) = root.canonicalize() else {
        return Some("Cartella di lavoro illeggibile.".into());
    };
    let mut stack = vec![root.to_path_buf()];
    let mut seen = 0usize;
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            seen += 1;
            if seen > STRAY_SCAN_LIMIT {
                return Some(format!(
                    "Il repo ha più di {STRAY_SCAN_LIMIT} voci: Cortex non può controllare i link, niente passi che scrivono."
                ));
            }
            let path = entry.path();
            let Ok(t) = entry.file_type() else { continue };
            if t.is_symlink() {
                let inside = path
                    .canonicalize()
                    .map(|p| p.starts_with(&base))
                    .unwrap_or(false);
                if !inside {
                    return Some(format!(
                        "Nel repo c'è un link che porta fuori ({}): un passo che scrive ci passerebbe attraverso. Niente giro.",
                        path.strip_prefix(root).unwrap_or(&path).display()
                    ));
                }
            } else if t.is_dir() && entry.file_name() != ".git" {
                stack.push(path);
            }
        }
    }
    None
}

/// Voci oltre le quali il controllo di `.git` si arrende (e il passo fallisce).
const STRAY_SCAN_LIMIT: usize = 500_000;

fn remove_entry(path: &Path) {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_dir() => {
            let _ = std::fs::remove_dir_all(path);
        }
        Ok(_) => {
            let _ = std::fs::remove_file(path);
        }
        Err(_) => {}
    }
}

/// Se un passo ha toccato `.git` del worktree (o ne ha creato un altro più giù), rimette com'era e
/// dice perché il passo fallisce.
fn restore_git_marker(l: &Live) -> Option<String> {
    let want = l.git_marker.as_ref()?;
    let root = Path::new(&l.record.workdir);
    // Prima la radice, che non dipende dalla scansione.
    let path = root.join(".git");
    let same = std::fs::symlink_metadata(&path)
        .map(|m| m.file_type().is_file())
        .unwrap_or(false)
        && std::fs::read(&path).ok().as_ref() == Some(want);
    if !same {
        remove_entry(&path);
        let _ = std::fs::write(&path, want);
    }
    let stray = match stray_git(root) {
        Ok(s) => s,
        Err(()) => {
            return Some(format!(
                "La cartella di lavoro ha più di {STRAY_SCAN_LIMIT} voci: Cortex non può controllare .git, giro fermato."
            ))
        }
    };
    for p in &stray {
        remove_entry(p);
    }
    if !same {
        return Some(
            "Il passo ha cambiato .git della cartella di lavoro: rimesso com'era, giro fermato."
                .into(),
        );
    }
    (!stray.is_empty()).then(|| {
        format!(
            "Il passo ha creato un repo git dentro la cartella di lavoro ({}): tolto, giro fermato.",
            stray
                .iter()
                .map(|p| p.strip_prefix(root).unwrap_or(p).display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })
}

fn gate_source(run_id: &str, gate_id: &str) -> String {
    format!("{run_id}:{gate_id}")
}

/// `(runId, gateId)` da una sorgente di Attenzione.
pub fn parse_gate_source(s: &str) -> Option<(String, String)> {
    let (r, g) = s.split_once(':')?;
    (valid_run_id(r) && model::valid_node_id(g)).then(|| (r.to_string(), g.to_string()))
}

fn node_name(l: &Live, id: &str) -> String {
    l.pipeline
        .node(id)
        .map(|n| n.name())
        .unwrap_or_else(|| id.to_string())
}

fn handoff_of(l: &Live, id: &str) -> String {
    if let Some(t) = l.outputs.get(id) {
        return t.clone();
    }
    match l.pipeline.node(id) {
        Some(Node::Gate { .. }) => {
            // Un cancello passa avanti ciò che ha ricevuto, più la decisione.
            let mut s = String::new();
            for p in l.pipeline.preds(id) {
                s.push_str(&handoff_of(l, p));
                s.push('\n');
            }
            let note = l
                .record
                .nodes
                .get(id)
                .and_then(|n| n.note.clone())
                .unwrap_or_default();
            s.push_str(&format!("\n(Cancello «{}»: {note})", node_name(l, id)));
            s
        }
        _ => String::new(),
    }
}

fn running_title(l: &Live) -> String {
    let waiting: Vec<String> = l
        .pipeline
        .nodes
        .iter()
        .filter(|n| Engine::state(l, n.id()) == NodeState::Gate)
        .map(|n| n.name())
        .collect();
    if waiting.is_empty() {
        format!("Pipeline «{}»", l.pipeline.name)
    } else {
        format!(
            "Pipeline «{}» · aspetta te: {}",
            l.pipeline.name,
            waiting.join(", ")
        )
    }
}

fn starter_text(by: &Starter) -> String {
    match by {
        Starter::User => "te".into(),
        other => other.label(),
    }
}

fn rand_u16() -> u16 {
    let b = uuid::Uuid::new_v4();
    let bytes = b.as_bytes();
    u16::from_be_bytes([bytes[0], bytes[1]])
}

fn timer_loop(weak: Weak<Engine>) {
    loop {
        let Some(e) = weak.upgrade() else { return };
        if e.shutdown.load(Ordering::SeqCst) {
            return;
        }
        let next = e.tick();
        let now = e.now();
        let sleep = next
            .map(|d| (d - now).to_std().unwrap_or(Duration::ZERO))
            .unwrap_or(TIMER_MAX_SLEEP)
            .min(TIMER_MAX_SLEEP)
            .max(Duration::from_millis(50));
        let (m, cv) = &e.wake;
        let guard = lock(m);
        let (mut g, _) = cv
            .wait_timeout_while(guard, sleep, |w| !*w)
            .unwrap_or_else(|e| e.into_inner());
        *g = false;
        drop(g);
        drop(e);
    }
}

/* ---------- Giri su disco ---------- */

/// I giri di una pipeline su disco, dal più recente. Un `running` che non gira in questa istanza
/// era di una sessione dell'app finita: diventa `interrupted` (scritto solo se `writable`).
pub fn list_runs(pdir: &Path, live: &dyn Fn(&str) -> bool, writable: bool) -> Vec<RunRecord> {
    let mut out = vec![];
    let Ok(rd) = std::fs::read_dir(pdir.join(RUNS_DIR)) else {
        return out;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        // Un giro che è un link non si legge né si riscrive (potrebbe portare fuori).
        if !valid_run_id(&name) || e.file_type().is_ok_and(|t| t.is_symlink()) {
            continue;
        }
        let file = e.path().join(RUN_FILE);
        let Some(mut r) = std::fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str::<RunRecord>(&t).ok())
        else {
            continue;
        };
        if r.status == RunStatus::Running && !live(&r.id) {
            r.status = RunStatus::Interrupted;
            r.note = Some("l'app si è chiusa mentre girava".into());
            if writable {
                let _ = json_io::write_json_atomic_unescaped(&file, &r);
            }
        }
        out.push(r);
    }
    out.sort_by(|a, b| b.id.cmp(&a.id));
    out
}

/// Un giro dal disco (per un giro non vivo).
pub fn load_run(pdir: &Path, run_id: &str) -> CortexResult<RunView> {
    if !valid_run_id(run_id) {
        return Err(CortexError::NotFound("Giro non trovato.".into()));
    }
    let rdir = pdir.join(RUNS_DIR).join(run_id);
    if std::fs::symlink_metadata(&rdir).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(CortexError::NotFound("Giro non trovato.".into()));
    }
    let record: RunRecord = std::fs::read_to_string(rdir.join(RUN_FILE))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or_else(|| CortexError::NotFound("Giro non trovato.".into()))?;
    let path = rdir.join(notary::NOTARY_FILE);
    let pipeline = super::load_file(pdir).ok();
    Ok(RunView {
        where_now: pipeline.map(|p| where_now(&p, &record)).unwrap_or_default(),
        notary: notary::read(&path),
        check: notary::verify(&path),
        record,
        live: false,
    })
}
