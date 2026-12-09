//! The run engine (T7 spec, `pipeline/run.rs`). A run is event-driven, with no polling:
//!
//! - a **step** starts when everyone handing off to it is done (an `ON` gate counts as done while it
//!   waits) and no open question of `questions.md` blocks it; parallel handoffs = steps in parallel,
//!   each on its own thread (an agent or bot turn through [`Executor`], with the fake CLI in the
//!   tests);
//! - an **HITL** gate waits for you: Attention `pipelineGate` (Approve / Reject / Open);
//! - **HOTL** waits until the timeout, then passes if nobody stepped in (injectable clock: in the
//!   tests it is fake and [`Engine::tick`] is called; in the app a single timer sleeps until the
//!   next deadline);
//! - **COMMAND** runs the command in the run's working folder and passes if it exits 0;
//! - a **challenge** A → B: A receives B's output; the «CHALLENGE:» lines of its answer go into the
//!   log and B redoes the step once with the challenge (whoever starts after gets the correction);
//! - every fact goes into the notary's log (SHA-256 chain) and into `run.json`.
//!
//! A no at a gate, a failed step, the budget used up: the run ends `failed` and whatever was running
//! stops. When the app restarts a run left `running` becomes `interrupted`.

use super::model::{self, Access, Actor, Control, EdgeKind, GateSchema, Node, Pipeline, Question};
use super::notary::{
    self, Draft, NotaryCheck, NotaryEntry, NotaryKind, NotaryWriter, StateMove, Verdict,
};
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
/// Text of a handoff in the receiver's prompt (beyond this it is truncated in the prompt, never in the file).
const HANDOFF_LIMIT: usize = 32 * 1024;
const SPEC_LIMIT: usize = 48 * 1024;
/// The timer never sleeps longer than this (wake from Mac sleep, clock changed).
const TIMER_MAX_SLEEP: Duration = Duration::from_secs(15 * 60);

pub type Clock = Arc<dyn Fn() -> DateTime<Utc> + Send + Sync>;

/* ---------- Types on disk and in IPC ---------- */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RunStatus {
    Running,
    Done,
    Failed,
    Stopped,
    /// The app closed while it was running.
    Interrupted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NodeState {
    #[default]
    Pending,
    Running,
    /// A gate waits for a decision (HITL, HOTL).
    Gate,
    /// Ready, but a question of questions.md holds it.
    Blocked,
    Done,
    /// Gate rejected (by you or by the command).
    Rejected,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeRun {
    pub state: NodeState,
    /// Who runs or decides it: `agent X`, `bot <id>`, `command`, `you`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// HOTL: when it passes on its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline: Option<String>,
    /// Turns done (more than one = corrected after a challenge).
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
    /// Where steps and commands run: the project folder or the run's worktree.
    pub workdir: String,
    /// The worktree's Session (T2), if the run has one: it is approved or discarded from there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    pub nodes: BTreeMap<String, NodeRun>,
    pub turns_used: u32,
    pub max_turns: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A run for the UI: the record, the notary's log, the verification, «where we are».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunView {
    pub record: RunRecord,
    pub notary: Vec<NotaryEntry>,
    pub check: NotaryCheck,
    pub where_now: String,
    /// Running in this app instance (it can be decided, stopped).
    pub live: bool,
}

/* ---------- Esecutore ---------- */

/// To stop a turn or a command: whoever runs it registers how to stop it.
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

    /// Registers how to stop; if already stopped, calls it at once.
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

/// An agent (or bot) turn for a step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnJob {
    pub project_id: String,
    pub pipeline_id: String,
    pub run_id: String,
    pub node_id: String,
    pub cwd: PathBuf,
    pub prompt: String,
    /// The agent's definition (body of its `.md`) and the step's rules.
    pub system: String,
    pub access: Access,
    pub model: Option<String>,
    /// A bot's step: the run goes through the `BotRunner` (T5) with the bot's permissions.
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
    /// A turn, blocking (it runs on its own thread). Must return even when stopped.
    fn turn(&self, job: &TurnJob, stop: &Arc<StopToken>) -> TurnResult;
    /// A command of a COMMAND gate, blocking, in its own process group.
    fn command(
        &self,
        command: &str,
        cwd: &Path,
        timeout: Duration,
        stop: &Arc<StopToken>,
    ) -> CommandResult;
}

/// What the engine asks of the app: the worktree of a run that edits files (a T2 Session), its
/// closing, the agents' definitions and the bots that exist.
pub trait RunHost: Send + Sync {
    /// `(folder, Session id)`.
    fn open_worktree(
        &self,
        project_id: &str,
        root: &Path,
        title: &str,
    ) -> CortexResult<(PathBuf, String)>;
    /// The run is over: `ok` = ready for review (Approve/Discard in the Session).
    fn close_worktree(&self, session_id: &str, ok: bool);
    /// The bots a step may use in this project: enabled here and not archived.
    fn bot_ids(&self, project_id: &str) -> Option<Vec<String>>;
}

/// The definition of an agent of the folder: body of the `.md` (without frontmatter) and model.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AgentDefinition {
    pub path: String,
    pub body: String,
    pub model: Option<String>,
}

/// The agents a step may start: those of the repo **and** those of the enabled plugins with their
/// files on this Mac (in the repo or in Claude Code's plugin cache, `plugins_dir`). On equal names
/// the first in the map wins (the repo before the plugins).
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

/* ---------- The engine ---------- */

#[derive(Clone)]
pub struct EngineConfig {
    pub clock: Clock,
    /// The timer for HOTL and the time budget (off in the tests: `tick` is called).
    pub timer: bool,
    /// Where to keep the notary's anchors (outside the repo, in the app's data). `None` = no anchors.
    pub anchors: Option<PathBuf>,
    /// Claude Code's plugin cache, from which to take the agents of installed plugins (T9).
    /// `None` = the repo only (default, and always in the tests that do not prepare it in `/tmp`).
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

/// Who listens to a run (the `Channel` of `start_run`).
pub type Sink = Arc<dyn Fn(&RunView) + Send + Sync>;
/// A run changed: `(projectId, pipelineId, runId)` (event `pipelines-changed`).
pub type OnChanged = Arc<dyn Fn(&str, &str, &str) + Send + Sync>;

struct Live {
    pipeline: Pipeline,
    pdir: PathBuf,
    rdir: PathBuf,
    record: RunRecord,
    notary: NotaryWriter,
    stops: HashMap<String, Arc<StopToken>>,
    /// Last output of each step (the handoff).
    outputs: HashMap<String, String>,
    /// Challenges already used for a correction (one per pair).
    challenged: HashSet<(String, String)>,
    /// Step to redo with this challenge.
    corrections: HashMap<String, String>,
    /// COMMAND gates after `edit` steps that you approved: the command may start.
    cleared: HashSet<String>,
    /// `edit` steps finished in this run: a yes to a COMMAND holds for the files you saw.
    edits_done: u64,
    /// For each waiting COMMAND, `edits_done` when it asked for your yes.
    gate_edits: HashMap<String, u64>,
    /// The worktree's `.git` file as it was at start: a writing step must not touch it (it would
    /// point Cortex's git commands at a gitdir of its choosing, with its config).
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

/// A symbolic link along the pipeline's path (folders, `runs/`, the files Cortex reads and writes):
/// a cloned repo may contain one leading outside, and Cortex would write runs there or send the
/// agent a file from outside. It is not followed.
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

/// The pipeline's folder, if no piece of the path is a link.
pub fn checked_pipeline_dir(root: &Path, id: &str) -> CortexResult<PathBuf> {
    if !model::valid_pipeline_id(id) {
        return Err(CortexError::NotFound("Pipeline not found.".into()));
    }
    if let Some(p) = link_in(root, id) {
        let shown = p.strip_prefix(root).unwrap_or(&p).display().to_string();
        return Err(CortexError::Conflict(format!(
            "{shown} is a symbolic link: for safety Cortex does not follow it (it could lead outside the area)."
        )));
    }
    Ok(pipeline_dir(root, id))
}

/// A pipeline's questions (missing file = none).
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
    format!("{}\n…(cut)", &s[..cut])
}

fn short(s: &str, n: usize) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= n {
        one
    } else {
        format!("{}…", one.chars().take(n).collect::<String>())
    }
}

/// The «CHALLENGE: …» lines of an answer (`SFIDA: …`, the marker before T13a, still counts).
pub fn challenges_in(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let t = l.trim().trim_start_matches(['-', '*', ' ']);
            ["CHALLENGE:", "SFIDA:"].iter().find_map(|m| {
                let up = t.get(..m.len())?.to_uppercase();
                (up == *m).then(|| t[m.len()..].trim().to_string())
            })
        })
        .filter(|s| !s.is_empty())
        .collect()
}

/// «Where we are, now»: who is in progress, who waits for whom, who is blocked.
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
        parts.push(format!("{} running", running.join(", ")));
    }
    for n in p.nodes.iter().filter(|n| st(n.id()) == NodeState::Gate) {
        if let Node::Gate { schema, .. } = n {
            parts.push(match schema {
                GateSchema::Hotl => format!("“{}” waits for you (passes by itself)", n.name()),
                _ => format!("“{}” waits for you", n.name()),
            });
        }
    }
    for n in p.nodes.iter().filter(|n| st(n.id()) == NodeState::Blocked) {
        let why = r
            .nodes
            .get(n.id())
            .and_then(|x| x.note.clone())
            .unwrap_or_default();
        parts.push(format!("{} blocked ({why})", n.name()));
    }
    match r.status {
        RunStatus::Running if parts.is_empty() => "The run is moving on.".into(),
        RunStatus::Running => parts.join(" · "),
        RunStatus::Done => "Done: all steps are closed.".into(),
        RunStatus::Failed => format!(
            "Run stopped: {}",
            r.note.clone().unwrap_or_else(|| "failed".into())
        ),
        RunStatus::Stopped => "Run stopped.".into(),
        RunStatus::Interrupted => "Run interrupted: the app closed while it was running.".into(),
    }
}

impl Engine {
    /// Claude Code's plugin cache that the engine reads (see [`EngineConfig::plugins_dir`]).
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

    /// The live run (in this instance), if any.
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

    /// The live runs of a project's pipeline.
    pub fn live_runs(&self, project_id: &str, pipeline_id: &str) -> Vec<String> {
        // First the runs are copied, then looked at: never the list's lock together with a run's in
        // this order (`changed` takes them the other way round).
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

    /// Starts a run. The pipeline must be valid; one run at a time per pipeline.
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

    /// Like `start`, but only if `pipeline.json` is still the one the user saw and confirmed
    /// (`expected_hash`): if it changed in the meantime (commands included), no run.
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
                "pipeline.json changed after you opened it: reload the pipeline before starting it.".into(),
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
                "The pipeline is not valid: {}",
                issues
                    .iter()
                    .map(|i| i.message.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            )));
        }
        if !self.live_runs(project_id, pipeline_id).is_empty() {
            return Err(CortexError::Conflict(
                "A run of this pipeline is already in progress: wait for it or stop it.".into(),
            ));
        }
        let (workdir, session_id) = if p.needs_worktree() {
            let host = host.ok_or_else(|| {
                CortexError::NotAvailable("Worktrees not available in this test.".into())
            })?;
            let (dir, sid) =
                host.open_worktree(project_id, root, &format!("Pipeline {}", p.name))?;
            // A repo link leading outside would be a door for Edit/Write (towards the gitdir too).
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
            .map_err(|e| CortexError::io("run folder", &e))?;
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
            "Run started by {} · {}, {}, {} · works in {}",
            starter_text(&by),
            count(live.pipeline.steps(), "step", "steps"),
            count(live.pipeline.gates(), "gate", "gates"),
            count(live.pipeline.challenges(), "challenge", "challenges"),
            live.record.workdir
        );
        self.note(
            &mut live,
            Draft::new(NotaryKind::Run, text).by(&starter_text(&by)),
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

    /// The chain's outcome compared with the run's anchor (if anchors are on).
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

    /// A predecessor lets whoever comes after start: done, or an `ON` gate that is waiting.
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

    /// A step upstream (along the handoffs) is redoing its work after a challenge: whoever comes
    /// after waits for the correction, even if its direct predecessor has already handed off.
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

    /// Starts everything that can start, then checks whether the run is over.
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
                    let why = format!("waits for the answer to {} in questions.md", q.id);
                    self.set(l, &id, |n| {
                        n.state = NodeState::Blocked;
                        n.note = Some(why);
                    });
                    continue;
                }
                // An approved command runs on the files you saw: no writing step starts in the
                // same worktree until it has finished (retried when the command closes).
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
        // Nothing in progress: the run waits for someone. «Where we are» in the log, once.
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
                    Draft::new(NotaryKind::Where, format!("Where we are: {w}")).by("Cortex"),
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
                        "budget used up: {} agent turns out of {}",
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
                        n.executor = Some("you".into());
                        n.started_at = Some(at);
                        n.deadline = deadline.map(|d| iso_ms::format(&d));
                    });
                    let name = node_name(l, id);
                    let text = match deadline {
                        Some(d) => format!(
                            "“{name}” (HOTL) waits for you: it passes by itself at {} if nobody steps in.",
                            d.with_timezone(&chrono::Local).format("%H:%M")
                        ),
                        None => format!("“{name}” (HITL) waits for you: without your yes it does not pass."),
                    };
                    self.note(
                        l,
                        Draft::new(NotaryKind::Gate, text)
                            .node(id)
                            .outcome("waiting")
                            .by("Cortex"),
                    );
                    let mut detail = if rule.trim().is_empty() {
                        format!(
                            "Gate {} of the pipeline “{}”.",
                            schema.as_str(),
                            l.pipeline.name
                        )
                    } else {
                        rule.clone()
                    };
                    if let Some(d) = deadline {
                        detail.push_str(&format!(
                            " If you do not step in it passes by itself at {}.",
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
                            &format!("“{}” waits for you: {name}", l.pipeline.name),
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
                    // An agent with Edit/Write (on any branch: the worktree is one) may have changed
                    // the files, the script too: the command does not start without your yes, after the diff.
                    let cmd = command.unwrap_or_default();
                    let edits = l.edits_done;
                    l.gate_edits.insert(id.to_string(), edits);
                    self.set(l, id, |n| {
                        n.state = NodeState::Gate;
                        n.executor = Some("you".into());
                        n.started_at = Some(at);
                        n.note = Some(format!("your yes is needed before running “{cmd}”"));
                    });
                    let name = node_name(l, id);
                    self.note(
                        l,
                        Draft::new(
                            NotaryKind::Gate,
                            format!("“{name}” (COMMAND) waits for you: “{cmd}” would run on files that agents or bots may have changed."),
                        )
                        .node(id)
                        .outcome("waiting")
                        .by("Cortex"),
                    );
                    self.hub.attentions.raise(
                        Attention::new(
                            AttentionKind::PipelineGate,
                            AttentionSource::new(
                                SourceType::Pipeline,
                                &gate_source(&l.record.id, id),
                            ),
                            &format!("“{}” waits for you: {name}", l.pipeline.name),
                            &if l.pipeline.needs_worktree() {
                                format!("It is about to run “{cmd}” in the working folder, where agents or bots may have changed files. Look at the Session diff before approving.")
                            } else {
                                format!("It is about to run “{cmd}” in the area, after steps given to bots that may have changed files. Look at the state of the repo before approving.")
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
                        n.executor = Some("command".into());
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

    /// A step's prompt: who it is, what it receives, what it challenges, spec and answers.
    fn job_for(&self, l: &Live, id: &str, actor: &Actor, access: Access) -> TurnJob {
        let p = &l.pipeline;
        let Some(Node::Step { role, checks, .. }) = p.node(id) else {
            unreachable!("job_for on a gate")
        };
        let mut prompt = format!(
            "Pipeline “{}” · run {}\nStep: {id}\nRole: {}\n",
            p.name,
            l.record.id,
            if role.trim().is_empty() {
                "(not declared)"
            } else {
                role
            }
        );
        if !p.goal.trim().is_empty() {
            prompt.push_str(&format!("Pipeline goal: {}\n", p.goal.trim()));
        }
        for c in checks {
            prompt.push_str(&format!(
                "Check {}: {}\n",
                match c.kind {
                    Control::In => "IN (before starting)",
                    Control::On => "ON (on your output)",
                },
                c.label
            ));
        }
        let spec = std::fs::read_to_string(l.pdir.join(model::SPEC_FILE)).unwrap_or_default();
        prompt.push_str("\n## Living spec (spec.md)\n\n");
        prompt.push_str(if spec.trim().is_empty() {
            "(none)"
        } else {
            spec.trim()
        });
        prompt.push('\n');
        let qs: Vec<Question> = read_questions(&l.pdir)
            .into_iter()
            .filter(|q| !q.open())
            .collect();
        if !qs.is_empty() {
            prompt.push_str("\n## Decisions from questions.md\n\n");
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
        prompt.push_str("\n## Handoffs received\n");
        if preds.is_empty() {
            prompt.push_str("\nNone: start from here.\n");
        }
        for pr in preds {
            let text = handoff_of(l, pr);
            prompt.push_str(&format!(
                "\n### from {pr} ({})\n\n{}\n",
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
            prompt.push_str("\n## To challenge\n\nQuestion the work below. For every problem write a line that starts with “CHALLENGE:”; if you find none, do not write any.\n");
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
                "\n## Correction requested\n\nYour work was challenged:\n\n{c}\n\nRevise your handoff taking it into account.\n"
            ));
        }
        prompt.push_str("\nAnswer with your handoff for whoever comes next: concrete.\n");

        let (agent_id, sub) = match actor {
            Actor::Agent { agent_id } => (Some(agent_id.as_str()), None),
            Actor::Sub { agent_id, name } => (Some(agent_id.as_str()), Some(name.as_str())),
            Actor::Bot { .. } => (None, None),
        };
        let def = agent_id.and_then(|a| l.agents.get(a));
        let mut system = String::new();
        if let Some(d) = def {
            system.push_str(&format!(
                "You are the agent “{}” ({}).",
                agent_id.unwrap_or(""),
                d.path
            ));
            if let Some(s) = sub {
                system.push_str(&format!(" In this step you act as the sub-agent “{s}”."));
            }
            system.push_str("\n\n");
            system.push_str(&cap(&d.body, SPEC_LIMIT));
            system.push_str("\n\n");
        }
        system.push_str(&format!(
            "You work in a step of the Cortex pipeline “{}”: cooperation between agents, not a CI. {}",
            p.name,
            match access {
                Access::Read => "In this step you only read: do not edit files.",
                Access::Edit => "In this step you can edit the files of the working folder (a git worktree): no shell commands.",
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
        // The worktree's `.git` is always checked, even if the run is already stopped or failed.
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
            let why = r.error.clone().unwrap_or_else(|| "turn failed".into());
            self.set(&mut l, id, |n| {
                n.state = NodeState::Failed;
                n.ended_at = Some(at);
                n.note = Some(why.clone());
            });
            let name = node_name(&l, id);
            self.note(
                &mut l,
                Draft::new(NotaryKind::Step, format!("{name} failed: {why}"))
                    .node(id)
                    .outcome("failed")
                    .by(&by),
            );
            let msg = format!("the step “{}” failed", node_name(&l, id));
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
        // A correction re-reaches a state already reached: no new transition,
        // or the run's current state would move backwards.
        let mv = if corrected { None } else { moved(&l, id, true) };
        self.note(
            &mut l,
            Draft::new(
                NotaryKind::Step,
                format!(
                    "{name} {}: {}",
                    if corrected {
                        "corrects after the challenge and hands off"
                    } else {
                        "hands off"
                    },
                    short(&r.text, 240)
                ),
            )
            .node(id)
            .outcome(if corrected { "corrected" } else { "done" })
            .by(&by)
            .state(mv),
        );
        // This step's challenges towards steps already done.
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
                        NotaryKind::Challenge,
                        format!("{name} has no objections to {tname}."),
                    )
                    .node(id)
                    .outcome("no objections")
                    .verdict(Verdict::Accepted)
                    .by(&by),
                );
                continue;
            }
            let joined = lines.join(" · ");
            let first = l.challenged.insert((id.to_string(), t.clone()));
            self.note(
                &mut l,
                Draft::new(
                    NotaryKind::Challenge,
                    format!(
                        "{name} challenges {tname}: {joined}{}",
                        if first {
                            ". It gets corrected."
                        } else {
                            ". Already corrected once: it stays on record."
                        }
                    ),
                )
                .node(id)
                .outcome("challenge")
                .by(&by),
            );
            if first {
                l.corrections.insert(t.clone(), lines.join("\n"));
                self.set(&mut l, &t, |n| {
                    n.state = NodeState::Pending;
                    n.note = Some(format!("challenged by {name}: it gets corrected"));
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
                n.note = Some(format!("$ {cmd} → exits 0"));
            });
            let mv = moved(&l, id, true);
            self.note(
                &mut l,
                Draft::new(
                    NotaryKind::Gate,
                    format!("“{name}”: $ {cmd} exits 0, passes."),
                )
                .node(id)
                .outcome("exits 0")
                .verdict(Verdict::Accepted)
                .by("command")
                .state(mv),
            );
            self.advance(arc, &mut l);
        } else {
            let how = if r.timed_out {
                "stopped: too long".to_string()
            } else if r.stopped {
                "stopped".to_string()
            } else {
                match r.code {
                    Some(c) => format!("exits {c}"),
                    None => "terminated by a signal".into(),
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
            let mv = moved(&l, id, false);
            self.note(
                &mut l,
                Draft::new(
                    NotaryKind::Gate,
                    format!(
                        "“{name}”: $ {cmd} {how}{}. Rejected.",
                        if tail.is_empty() {
                            String::new()
                        } else {
                            format!(" ({tail})")
                        }
                    ),
                )
                .node(id)
                .outcome(&how)
                .verdict(Verdict::Rejected)
                .by("command")
                .state(mv),
            );
            let msg = format!("the gate “{name}” rejected the run ({how})");
            self.fail(&mut l, &msg);
        }
        self.changed(&mut l);
    }

    /* ---------- Decisions, questions, time ---------- */

    /// Approve or reject a waiting HITL/HOTL gate.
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
            .ok_or_else(|| CortexError::NotFound("The run is no longer in progress.".into()))?;
        let mut l = lock(&arc);
        if l.record.status != RunStatus::Running {
            return Err(CortexError::Conflict(
                "The run is no longer in progress.".into(),
            ));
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
                "This gate is not waiting for a decision.".into(),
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
            // The yes holds for the files as they are now: with a writing step still at work, it
            // waits (and the Attention stays open).
            let writing: Vec<String> = l
                .pipeline
                .nodes
                .iter()
                .filter(|n| n.may_write() && Self::state(&l, n.id()) == NodeState::Running)
                .map(|n| node_name(&l, n.id()))
                .collect();
            if !writing.is_empty() {
                return Err(CortexError::Conflict(format!(
                    "{} is still editing files: approve the command when it has finished.",
                    writing.join(", ")
                )));
            }
            // A writing step finished after the request: the files are no longer the ones you saw.
            // The yes does not hold; the next one holds for the files as they are now.
            let edits = l.edits_done;
            if l.gate_edits.get(gate_id).copied() != Some(edits) {
                l.gate_edits.insert(gate_id.to_string(), edits);
                self.note(
                    &mut l,
                    Draft::new(
                        NotaryKind::Gate,
                        format!("“{name}”: yes not used, the files changed after the request."),
                    )
                    .node(gate_id)
                    .outcome("to review again")
                    .by("Cortex"),
                );
                return Err(CortexError::Conflict(
                    "A step that writes changed files after the request: look at the diff again and approve again.".into(),
                ));
            }
        }
        self.hub
            .attentions
            .resolve_source(SourceType::Pipeline, &gate_source(run_id, gate_id));
        if approve && is_command {
            // The yes starts the command; the command still decides the outcome.
            l.cleared.insert(gate_id.to_string());
            self.note(
                &mut l,
                Draft::new(
                    NotaryKind::Gate,
                    format!("“{name}”: command approved by you{extra}, it starts."),
                )
                .node(gate_id)
                .outcome("command approved")
                .verdict(Verdict::Accepted)
                .by("you"),
            );
            self.start_node(&arc, &mut l, gate_id);
            self.register_running(&l);
        } else if approve {
            self.set(&mut l, gate_id, |n| {
                n.state = NodeState::Done;
                n.ended_at = Some(at);
                n.deadline = None;
                n.note = Some(format!("approved by you{extra}"));
            });
            let mv = moved(&l, gate_id, true);
            self.note(
                &mut l,
                Draft::new(
                    NotaryKind::Gate,
                    format!("“{name}”: approved by you{extra}."),
                )
                .node(gate_id)
                .outcome("approved")
                .verdict(Verdict::Accepted)
                .by("you")
                .state(mv),
            );
            self.register_running(&l);
            self.advance(&arc, &mut l);
        } else {
            self.set(&mut l, gate_id, |n| {
                n.state = NodeState::Rejected;
                n.ended_at = Some(at);
                n.deadline = None;
                n.note = Some(format!("rejected by you{extra}"));
            });
            let mv = moved(&l, gate_id, false);
            self.note(
                &mut l,
                Draft::new(
                    NotaryKind::Gate,
                    format!("“{name}”: rejected by you{extra}."),
                )
                .node(gate_id)
                .outcome("rejected")
                .verdict(Verdict::Rejected)
                .by("you")
                .state(mv),
            );
            let msg = format!("rejected at the gate “{name}”");
            self.fail(&mut l, &msg);
        }
        self.changed(&mut l);
        Ok(self.view_of(&l))
    }

    /// A question got an answer (or the default): the live runs log it and restart.
    pub fn question_answered(&self, project_id: &str, pipeline_id: &str, q: &Question) {
        for id in self.live_runs(project_id, pipeline_id) {
            let Some(arc) = self.live(&id) else { continue };
            let mut l = lock(&arc);
            if l.record.status != RunStatus::Running {
                continue;
            }
            let how = if q.kept_default() {
                format!("kept the default “{}”", q.default)
            } else {
                format!("answer “{}”", q.answer.clone().unwrap_or_default())
            };
            self.note(
                &mut l,
                Draft::new(NotaryKind::Question, format!("{} {}: {how}.", q.id, q.text))
                    .node(&q.blocks)
                    .outcome(if q.kept_default() {
                        "default"
                    } else {
                        "answer"
                    })
                    .verdict(Verdict::Accepted)
                    .by("you"),
            );
            self.advance(&arc, &mut l);
            self.changed(&mut l);
        }
    }

    /// Deadlines: HOTLs that pass, time budget. Returns the next deadline.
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
                    let msg = format!("time budget used up ({} minutes)", l.pipeline.max_minutes());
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
                    n.note = Some("passed at the timeout: nobody stepped in".into());
                });
                let mv = moved(&l, &id, true);
                self.note(
                    &mut l,
                    Draft::new(
                        NotaryKind::Gate,
                        format!("“{name}” (HOTL): nobody stepped in, it passes at the timeout."),
                    )
                    .node(&id)
                    .outcome("passed at the timeout")
                    .verdict(Verdict::Accepted)
                    .by("timer")
                    .state(mv),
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

    /// «Stop»: everything running stops, the run is `stopped`.
    pub fn stop(&self, run_id: &str) -> CortexResult<RunView> {
        let arc = self
            .live(run_id)
            .ok_or_else(|| CortexError::NotFound("The run is no longer in progress.".into()))?;
        let mut l = lock(&arc);
        if l.record.status == RunStatus::Running {
            self.end(&mut l, RunStatus::Stopped, Some("stopped by you".into()));
            self.changed(&mut l);
        }
        Ok(self.view_of(&l))
    }

    /// When the app exits: runs stop and stay `interrupted`.
    pub fn stop_all(&self) {
        let runs: Vec<Arc<Mutex<Live>>> = lock(&self.runs).values().cloned().collect();
        for arc in runs {
            let mut l = lock(&arc);
            if l.record.status == RunStatus::Running {
                self.end(
                    &mut l,
                    RunStatus::Interrupted,
                    Some("the app closed".into()),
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
                    n.note = Some("the run stopped here".into());
                });
            }
        }
        let text = match status {
            RunStatus::Done => "Run finished: all steps are closed.".to_string(),
            RunStatus::Stopped => "Run stopped by you.".into(),
            RunStatus::Interrupted => "Run interrupted: the app closed.".into(),
            _ => format!("Run failed: {}.", note.unwrap_or_default()),
        };
        let outcome = match status {
            RunStatus::Done => "finished",
            RunStatus::Stopped => "stopped",
            RunStatus::Interrupted => "interrupted",
            _ => "failed",
        };
        self.note(
            l,
            Draft::new(NotaryKind::Run, text)
                .outcome(outcome)
                .by("Cortex"),
        );
        // Before handing the worktree to the Session (diff, Approve), `.git` must be Cortex's.
        let tampered = restore_git_marker(l).is_some();
        if tampered {
            self.note(
                l,
                Draft::new(
                    NotaryKind::Run,
                    "The working folder's .git had changed: put back as it was.",
                )
                .outcome(".git restored")
                .by("Cortex"),
            );
        }
        if let (Some(sid), Some(host)) = (l.record.session_id.clone(), lock(&self.host).clone()) {
            host.close_worktree(&sid, status == RunStatus::Done && !tampered);
        }
        self.hub.ended(RunningKind::Pipeline, &l.record.id);
    }

    /// Saves `run.json`, notifies listeners; a finished run leaves the live list.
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

/// A worktree's `.git` file (a plain file, not a link or a folder).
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

/// The `.git` entries (upper or lower case) inside the worktree, apart from the root's. Does not
/// follow links. `Err` if the folder is too big to check entirely: treated as tampered with.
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

/// The worktree's first symbolic link leading outside (or not resolving), if any.
fn links_out_of(root: &Path) -> Option<String> {
    let Ok(base) = root.canonicalize() else {
        return Some("Working folder unreadable.".into());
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
                    "The repo has more than {STRAY_SCAN_LIMIT} entries: Cortex cannot check the links, no steps that write."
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
                        "The repo has a link that leads outside ({}): a step that writes would go through it. No run.",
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

/// Entries beyond which the `.git` check gives up (and the step fails).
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

/// If a step touched the worktree's `.git` (or created another one further down), puts it back and
/// says why the step fails.
fn restore_git_marker(l: &Live) -> Option<String> {
    let want = l.git_marker.as_ref()?;
    let root = Path::new(&l.record.workdir);
    // The root first, which does not depend on the scan.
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
                "The working folder has more than {STRAY_SCAN_LIMIT} entries: Cortex cannot check .git, run stopped."
            ))
        }
    };
    for p in &stray {
        remove_entry(p);
    }
    if !same {
        return Some(
            "The step changed the working folder's .git: put back as it was, run stopped.".into(),
        );
    }
    (!stray.is_empty()).then(|| {
        format!(
            "The step created a git repo inside the working folder ({}): removed, run stopped.",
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

/// `(runId, gateId)` from an Attention source.
pub fn parse_gate_source(s: &str) -> Option<(String, String)> {
    let (r, g) = s.split_once(':')?;
    (valid_run_id(r) && model::valid_node_id(g)).then(|| (r.to_string(), g.to_string()))
}

/// The system state transition of a node that passed (`passed`) or a gate that rejected (T22e):
/// only when the pipeline declares `states` and the node names the state it leads to.
pub fn state_move(p: &Pipeline, id: &str, passed: bool) -> Option<StateMove> {
    if p.states.is_empty() {
        return None;
    }
    let n = p.node(id)?;
    let (from, to) = n.states();
    let to = if passed { to } else { n.on_reject() }?;
    Some(StateMove {
        from: from.map(String::from),
        to: to.to_string(),
    })
}

fn moved(l: &Live, id: &str, passed: bool) -> Option<StateMove> {
    state_move(&l.pipeline, id, passed)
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
            // A gate passes on what it received, plus the decision.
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
            s.push_str(&format!("\n(Gate “{}”: {note})", node_name(l, id)));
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
        format!("Pipeline “{}”", l.pipeline.name)
    } else {
        format!(
            "Pipeline “{}” · waits for you: {}",
            l.pipeline.name,
            waiting.join(", ")
        )
    }
}

fn starter_text(by: &Starter) -> String {
    match by {
        Starter::User => "you".into(),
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

/* ---------- Runs on disk ---------- */

/// A pipeline's runs on disk, most recent first. A `running` that is not running in this instance
/// belonged to a finished app session: it becomes `interrupted` (written only if `writable`).
pub fn list_runs(pdir: &Path, live: &dyn Fn(&str) -> bool, writable: bool) -> Vec<RunRecord> {
    let mut out = vec![];
    let Ok(rd) = std::fs::read_dir(pdir.join(RUNS_DIR)) else {
        return out;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        // A run that is a link is neither read nor rewritten (it might lead outside).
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
            r.note = Some("the app closed while it was running".into());
            if writable {
                let _ = json_io::write_json_atomic_unescaped(&file, &r);
            }
        }
        out.push(r);
    }
    out.sort_by(|a, b| b.id.cmp(&a.id));
    out
}

/// A run from disk (for a run that is not live).
pub fn load_run(pdir: &Path, run_id: &str) -> CortexResult<RunView> {
    if !valid_run_id(run_id) {
        return Err(CortexError::NotFound("Run not found.".into()));
    }
    let rdir = pdir.join(RUNS_DIR).join(run_id);
    if std::fs::symlink_metadata(&rdir).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(CortexError::NotFound("Run not found.".into()));
    }
    let record: RunRecord = std::fs::read_to_string(rdir.join(RUN_FILE))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or_else(|| CortexError::NotFound("Run not found.".into()))?;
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
