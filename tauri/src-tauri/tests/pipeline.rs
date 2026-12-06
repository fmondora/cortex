//! T7: agentic cooperation pipelines. Graph validation, order with parallel handoffs, blocking
//! questions (default and answer), HITL/HOTL (fake clock)/COMMAND gates (real commands in test repos
//! in /tmp), notary (chain and altered entries), challenges, budget, the «Fonderia» example with the
//! fake Claude up to the first HITL gate, «Read with AI» with the fake agent.
//! All under /tmp; no real `claude`.

mod common;

use chrono::{DateTime, Utc};
use common::*;
use cortex_tauri_lib::attentions::{AttentionAction, AttentionKind, SourceType};
use cortex_tauri_lib::error::CortexResult;
use cortex_tauri_lib::hub::Hub;
use cortex_tauri_lib::pipeline::exec::{self, CortexExecutor};
use cortex_tauri_lib::pipeline::infer;
use cortex_tauri_lib::pipeline::model::{self, Known, Pipeline};
use cortex_tauri_lib::pipeline::notary::{self, NotaryKind, Verdict};
use cortex_tauri_lib::pipeline::run::{
    CommandResult, Engine, EngineConfig, Executor, NodeState, RunHost, RunStatus, RunView,
    StopToken, TurnJob, TurnResult,
};
use cortex_tauri_lib::pipeline::{PipelineService, SaveOutcome};
use cortex_tauri_lib::running::{RunningKind, Starter};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const PID: &str = "AAAAAAAA-0000-4000-8000-0000000000AA";

/* ---------- Fake executor and fake host ---------- */

/// A step held until the test releases it.
type Hold = Arc<(Mutex<bool>, Condvar)>;

#[derive(Default)]
struct FakeExec {
    calls: Mutex<Vec<TurnJob>>,
    outputs: Mutex<HashMap<String, String>>,
    fail: Mutex<HashSet<String>>,
    hold: Mutex<HashMap<String, Hold>>,
    active: AtomicUsize,
    max_active: AtomicUsize,
}

impl FakeExec {
    fn out(&self, node: &str, text: &str) {
        self.outputs
            .lock()
            .unwrap()
            .insert(node.into(), text.into());
    }
    fn hold(&self, node: &str) {
        self.hold
            .lock()
            .unwrap()
            .insert(node.into(), Arc::new((Mutex::new(false), Condvar::new())));
    }
    fn release(&self, node: &str) {
        if let Some(h) = self.hold.lock().unwrap().get(node) {
            *h.0.lock().unwrap() = true;
            h.1.notify_all();
        }
    }
    fn calls(&self) -> Vec<TurnJob> {
        self.calls.lock().unwrap().clone()
    }
    fn call(&self, node: &str) -> TurnJob {
        self.calls()
            .into_iter()
            .rev()
            .find(|j| j.node_id == node)
            .unwrap_or_else(|| panic!("nessun turno per {node}"))
    }
}

impl Executor for FakeExec {
    fn turn(&self, job: &TurnJob, stop: &Arc<StopToken>) -> TurnResult {
        self.calls.lock().unwrap().push(job.clone());
        let n = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_active.fetch_max(n, Ordering::SeqCst);
        let h = self.hold.lock().unwrap().get(&job.node_id).cloned();
        if let Some(h) = h {
            let h2 = Arc::clone(&h);
            stop.on_stop(Box::new(move || {
                *h2.0.lock().unwrap() = true;
                h2.1.notify_all();
            }));
            let g = h.0.lock().unwrap();
            let _ = h.1.wait_timeout_while(g, Duration::from_secs(10), |r| !*r);
        }
        self.active.fetch_sub(1, Ordering::SeqCst);
        if self.fail.lock().unwrap().contains(&job.node_id) {
            return TurnResult {
                ok: false,
                text: String::new(),
                error: Some("errore finto".into()),
            };
        }
        let text = self
            .outputs
            .lock()
            .unwrap()
            .get(&job.node_id)
            .cloned()
            .unwrap_or_else(|| format!("Consegna di {}.", job.node_id));
        TurnResult {
            ok: true,
            text,
            error: None,
        }
    }

    fn command(
        &self,
        command: &str,
        cwd: &Path,
        timeout: Duration,
        stop: &Arc<StopToken>,
    ) -> CommandResult {
        exec::run_command(command, cwd, timeout, stop, &[], Duration::from_millis(500))
    }
}

#[derive(Default)]
struct FakeHost {
    /// The worktree to return (created with `git worktree add` by the test).
    worktree: Mutex<Option<PathBuf>>,
    closed: Mutex<Vec<(String, bool)>>,
    /// The bots enabled on the project.
    bots: Mutex<Vec<String>>,
}

impl RunHost for FakeHost {
    fn open_worktree(
        &self,
        _project_id: &str,
        root: &Path,
        _title: &str,
    ) -> CortexResult<(PathBuf, String)> {
        let wt = root.parent().unwrap().join("worktree-giro");
        git(
            root,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "cortex/giro",
                wt.to_str().unwrap(),
            ],
        );
        *self.worktree.lock().unwrap() = Some(wt.clone());
        Ok((wt, "SESSIONE-FINTA".into()))
    }
    fn close_worktree(&self, session_id: &str, ok: bool) {
        self.closed.lock().unwrap().push((session_id.into(), ok));
    }
    fn bot_ids(&self, _project_id: &str) -> Option<Vec<String>> {
        Some(self.bots.lock().unwrap().clone())
    }
}

type FakeClock = Arc<Mutex<DateTime<Utc>>>;

struct Env {
    _dir: tempfile::TempDir,
    root: PathBuf,
    hub: Arc<Hub>,
    engine: Arc<Engine>,
    service: Arc<PipelineService>,
    exec: Arc<FakeExec>,
    host: Arc<FakeHost>,
    clock: FakeClock,
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("/usr/bin/git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Prova")
        .env("GIT_AUTHOR_EMAIL", "prova@example.invalid")
        .env("GIT_COMMITTER_NAME", "Prova")
        .env("GIT_COMMITTER_EMAIL", "prova@example.invalid")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn agent_file(root: &Path, name: &str) {
    let d = root.join(".claude/agents");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(
        d.join(format!("{name}.md")),
        format!("---\nname: {name}\ndescription: Agente {name} di prova\ntools: Read, Grep\n---\n\nIstruzioni di {name}.\n"),
    )
    .unwrap();
}

fn env_with(pipeline: serde_json::Value, questions: Option<&str>) -> Env {
    let dir = tmp();
    let root = dir.path().join("progetto");
    std::fs::create_dir_all(&root).unwrap();
    for a in ["a1", "a2", "a3", "a4"] {
        agent_file(&root, a);
    }
    let id = pipeline["id"].as_str().unwrap().to_string();
    let pdir = root.join(".cortex/pipelines").join(&id);
    std::fs::create_dir_all(&pdir).unwrap();
    std::fs::write(
        pdir.join("pipeline.json"),
        serde_json::to_vec_pretty(&pipeline).unwrap(),
    )
    .unwrap();
    std::fs::write(pdir.join("spec.md"), "# Spec\n\n- Obiettivo di prova.\n").unwrap();
    if let Some(q) = questions {
        std::fs::write(pdir.join("questions.md"), q).unwrap();
    }
    let data = dir.path().join("dati");
    std::fs::create_dir_all(&data).unwrap();
    let gate = isolated_gate(&data);
    let hub = Hub::new(Arc::clone(&gate));
    let clock: FakeClock = Arc::new(Mutex::new(
        DateTime::parse_from_rfc3339("2026-12-07T10:00:00Z")
            .unwrap()
            .with_timezone(&Utc),
    ));
    let c2 = Arc::clone(&clock);
    let exec = Arc::new(FakeExec::default());
    let engine = Engine::new(
        Arc::clone(&gate),
        Arc::clone(&hub),
        exec.clone() as Arc<dyn Executor>,
        EngineConfig {
            clock: Arc::new(move || *c2.lock().unwrap()),
            timer: false,
            anchors: Some(data.join("ancore")),
            plugins_dir: None,
        },
    );
    let host = Arc::new(FakeHost::default());
    engine.set_host(host.clone() as Arc<dyn RunHost>);
    let service =
        PipelineService::new(gate, Arc::clone(&engine), exec.clone() as Arc<dyn Executor>);
    Env {
        _dir: dir,
        root,
        hub,
        engine,
        service,
        exec,
        host,
        clock,
    }
}

fn step(id: &str, agent: &str) -> serde_json::Value {
    json!({ "kind": "step", "id": id, "actor": { "type": "agent", "agentId": agent }, "role": format!("ruolo di {id}") })
}
fn hand(a: &str, b: &str) -> serde_json::Value {
    json!({ "from": a, "to": b, "kind": "handoff" })
}
fn gate(id: &str, schema: &str, extra: serde_json::Value) -> serde_json::Value {
    let mut g = json!({ "kind": "gate", "id": id, "label": format!("Cancello {id}"), "owner": { "type": "user" }, "schema": schema });
    for (k, v) in extra.as_object().unwrap() {
        g[k] = v.clone();
    }
    g
}

impl Env {
    fn start(&self, id: &str) -> RunView {
        self.engine
            .start(PID, &self.root, id, Starter::User, None)
            .unwrap()
    }
    fn view(&self, run: &str) -> RunView {
        self.engine
            .view(run)
            .or_else(|| {
                let pdir = self.root.join(".cortex/pipelines");
                std::fs::read_dir(&pdir)
                    .ok()?
                    .flatten()
                    .find_map(|d| cortex_tauri_lib::pipeline::run::load_run(&d.path(), run).ok())
            })
            .unwrap()
    }
    fn state(&self, run: &str, node: &str) -> NodeState {
        self.view(run).record.nodes[node].state
    }
    fn wait(&self, run: &str, what: &str, f: impl Fn(&RunView) -> bool) -> RunView {
        let t0 = Instant::now();
        loop {
            let v = self.view(run);
            if f(&v) {
                return v;
            }
            if t0.elapsed() > Duration::from_secs(10) {
                panic!("aspettavo {what}: {:#?}", v.record);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn wait_state(&self, run: &str, node: &str, st: NodeState) -> RunView {
        self.wait(run, &format!("{node} = {st:?}"), |v| {
            v.record.nodes[node].state == st
        })
    }
    fn wait_status(&self, run: &str, st: RunStatus) -> RunView {
        self.wait(run, &format!("giro {st:?}"), |v| v.record.status == st)
    }
    fn start_err(&self, id: &str) -> cortex_tauri_lib::error::CortexError {
        self.engine
            .start(PID, &self.root, id, Starter::User, None)
            .expect_err("doveva rifiutare")
    }
    fn advance_clock(&self, secs: i64) {
        let mut c = self.clock.lock().unwrap();
        *c += chrono::Duration::seconds(secs);
    }
    fn notary_path(&self, pipeline: &str, run: &str) -> PathBuf {
        self.root
            .join(".cortex/pipelines")
            .join(pipeline)
            .join("runs")
            .join(run)
            .join("notary.jsonl")
    }
}

fn pipeline(
    id: &str,
    nodes: Vec<serde_json::Value>,
    edges: Vec<serde_json::Value>,
) -> serde_json::Value {
    json!({ "version": 1, "id": id, "name": format!("Prova {id}"), "goal": "provare", "nodes": nodes, "edges": edges })
}

fn parse(v: serde_json::Value) -> Pipeline {
    serde_json::from_value(v).unwrap()
}

fn fonderia_src() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pipelines/fonderia")
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let p = e.path();
        let dst = to.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &dst);
        } else {
            std::fs::copy(&p, &dst).unwrap();
        }
    }
}

/* ---------- Criterion 1: validation, order, parallel handoffs, questions ---------- */

#[test]
fn graph_validation() {
    let ok = parse(pipeline(
        "ok",
        vec![step("a", "a1"), step("b", "a2")],
        vec![
            hand("a", "b"),
            json!({ "from": "b", "to": "a", "kind": "challenge", "label": "sfida all'indietro" }),
        ],
    ));
    assert!(
        model::validate(&ok, &Known::default()).is_empty(),
        "una sfida all'indietro non è un ciclo"
    );

    let ciclo = parse(pipeline(
        "ciclo",
        vec![step("a", "a1"), step("b", "a2"), step("c", "a3")],
        vec![hand("a", "b"), hand("b", "c"), hand("c", "a")],
    ));
    let issues = model::validate(&ciclo, &Known::default());
    assert!(
        issues
            .iter()
            .any(|i| i.message.contains("The handoffs form a cycle")
                && i.message.contains("a → b → c → a")),
        "{issues:?}"
    );

    let mut without = gate("g", "HITL", json!({}));
    without.as_object_mut().unwrap().remove("owner");
    let p = parse(pipeline(
        "cancelli",
        vec![
            step("a", "a1"),
            without,
            gate(
                "h",
                "HITL",
                json!({ "owner": { "type": "agent", "agentId": "a1" } }),
            ),
            gate("c", "COMMAND", json!({})),
            gate("d", "HOTL", json!({ "command": "true" })),
        ],
        vec![
            hand("a", "g"),
            hand("a", "zeta"),
            json!({ "from": "a", "to": "c", "kind": "challenge" }),
        ],
    ));
    let msgs: Vec<String> = model::validate(&p, &Known::default())
        .into_iter()
        .map(|i| i.message)
        .collect();
    let has = |s: &str| msgs.iter().any(|m| m.contains(s));
    assert!(has("has no owner"), "{msgs:?}");
    assert!(has("the owner is a person"), "{msgs:?}");
    assert!(has("has no command"), "{msgs:?}");
    assert!(has("only COMMAND gates run commands"), "{msgs:?}");
    assert!(has("“zeta”, which is not a node"), "{msgs:?}");
    assert!(has("touches a gate"), "{msgs:?}");

    let doppi = parse(pipeline(
        "doppi",
        vec![step("a", "a1"), step("a", "nessuno")],
        vec![],
    ));
    let msgs: Vec<String> = model::validate(
        &doppi,
        &Known {
            agents: Some(vec!["a1".into()]),
            bots: None,
        },
    )
    .into_iter()
    .map(|i| i.message)
    .collect();
    assert!(msgs.iter().any(|m| m.contains("same id")), "{msgs:?}");
    assert!(
        msgs.iter().any(|m| m.contains("“nessuno” is not in")),
        "{msgs:?}"
    );
    let id_brutto = parse(pipeline("Brutto Id", vec![step("a", "a1")], vec![]));
    assert!(!model::validate(&id_brutto, &Known::default()).is_empty());
}

#[test]
fn fonderia_valid_order_and_questions() {
    let root = fonderia_src();
    let p =
        cortex_tauri_lib::pipeline::load_file(&root.join(".cortex/pipelines/fonderia-cloudflare"))
            .unwrap();
    let agents: Vec<String> = cortex_tauri_lib::pipeline::run::agent_definitions(&root, None)
        .into_keys()
        .collect();
    assert_eq!(agents.len(), 7);
    let issues = model::validate(
        &p,
        &Known {
            agents: Some(agents),
            bots: None,
        },
    );
    assert!(issues.is_empty(), "{issues:?}");
    let order = model::order(&p);
    assert_eq!(&order[..3], ["plan", "g-valida", "eng"]);
    let pos = |id: &str| order.iter().position(|x| x == id).unwrap();
    assert!(pos("ia") < pos("ux") && pos("sec") < pos("g-sec") && pos("g-sec") < pos("ops"));
    assert!(
        pos("g-ux") < pos("ops")
            && pos("ops") < pos("g-deploy")
            && pos("g-costi") == order.len() - 1
    );
    assert!(p.needs_worktree());
    assert_eq!(
        p.commands(),
        vec![(
            "g-deploy".to_string(),
            "sh scripts/deploy-prova.sh".to_string()
        )]
    );

    let text =
        std::fs::read_to_string(root.join(".cortex/pipelines/fonderia-cloudflare/questions.md"))
            .unwrap();
    let doc = model::parse_questions(&text);
    assert_eq!(doc.questions.len(), 3);
    assert_eq!(doc.questions[1].blocks, "g-ux");
    assert!(doc.questions.iter().all(|q| q.open()));
    assert!(model::validate_questions(&p, &doc.questions).is_empty());
    let again = model::parse_questions(&model::render_questions(&doc));
    assert_eq!(again, doc, "questions.md torna uguale dopo una riscrittura");
}

#[test]
fn parallel_handoffs_and_execution_order() {
    let e = env_with(
        pipeline(
            "par",
            vec![
                step("a", "a1"),
                step("b", "a2"),
                step("c", "a3"),
                step("d", "a4"),
            ],
            vec![
                hand("a", "b"),
                hand("a", "c"),
                hand("b", "d"),
                hand("c", "d"),
            ],
        ),
        None,
    );
    e.exec.hold("b");
    e.exec.hold("c");
    e.exec.out("b", "Uscita di B");
    e.exec.out("c", "Uscita di C");
    let run = e.start("par").record.id;
    let v = e.wait(&run, "b e c insieme", |v| {
        v.record.nodes["b"].state == NodeState::Running
            && v.record.nodes["c"].state == NodeState::Running
    });
    assert_eq!(v.record.nodes["a"].state, NodeState::Done);
    assert_eq!(
        v.record.nodes["d"].state,
        NodeState::Pending,
        "d aspetta tutte e due le consegne"
    );
    e.wait(&run, "due turni insieme", |_| {
        e.exec.max_active.load(Ordering::SeqCst) == 2
    });
    e.exec.release("b");
    e.wait_state(&run, "b", NodeState::Done);
    assert_eq!(e.state(&run, "d"), NodeState::Pending);
    e.exec.release("c");
    let v = e.wait_status(&run, RunStatus::Done);
    assert!(v.record.nodes.values().all(|n| n.state == NodeState::Done));
    let order: Vec<String> = e.exec.calls().iter().map(|j| j.node_id.clone()).collect();
    assert_eq!(order[0], "a");
    assert_eq!(order[3], "d");
    let d = e.exec.call("d");
    assert!(d.prompt.contains("### from b") && d.prompt.contains("Uscita di B"));
    assert!(d.prompt.contains("### from c") && d.prompt.contains("Uscita di C"));
    assert!(
        d.prompt.contains("Obiettivo di prova"),
        "la specifica viva entra nel prompt"
    );
    assert!(
        d.system.contains("Istruzioni di a4"),
        "la definizione dell'agente"
    );
    assert!(e
        .root
        .join(".cortex/pipelines/par/runs")
        .join(&run)
        .join("consegne/b.md")
        .is_file());
    assert!(
        e.hub.running.list().is_empty(),
        "finito: niente più «in esecuzione»"
    );
    assert!(e
        .hub
        .running
        .recent()
        .iter()
        .any(|f| f.item.kind == RunningKind::Pipeline));
}

const Q: &str =
    "# Domande\n\n## q1 · Uno o due database?\n- blocca: b\n- default: Uno solo.\n- risposta:\n";

#[test]
fn blocking_question_stops_and_unblocks_with_the_default() {
    let e = env_with(
        pipeline(
            "dom",
            vec![step("a", "a1"), step("b", "a2")],
            vec![hand("a", "b")],
        ),
        Some(Q),
    );
    let run = e.start("dom").record.id;
    let v = e.wait_state(&run, "b", NodeState::Blocked);
    assert!(v.record.nodes["b"].note.as_deref().unwrap().contains("q1"));
    assert!(v.where_now.contains("blocked"), "{}", v.where_now);
    assert_eq!(e.exec.calls().len(), 1, "b non è partito");
    let qs = e
        .service
        .answer(&e.root, PID, "dom", "q1", None, "2026-12-07T10:05:00.000Z")
        .unwrap();
    assert!(qs[0].kept_default());
    let v = e.wait_status(&run, RunStatus::Done);
    assert!(e
        .exec
        .call("b")
        .prompt
        .contains("q1 Uno o due database? → Uno solo."));
    let dom = v
        .notary
        .iter()
        .find(|n| n.kind == NotaryKind::Question)
        .unwrap();
    assert_eq!(dom.node_id.as_deref(), Some("b"));
    assert_eq!(dom.outcome.as_deref(), Some("default"));
    let text = std::fs::read_to_string(e.root.join(".cortex/pipelines/dom/questions.md")).unwrap();
    assert!(
        text.contains("- risposta: Uno solo.")
            && text.contains("- risposta il: 2026-12-07T10:05:00.000Z")
    );
}

#[test]
fn blocking_question_unblocks_with_the_answer() {
    let e = env_with(
        pipeline(
            "dom2",
            vec![step("a", "a1"), step("b", "a2")],
            vec![hand("a", "b")],
        ),
        Some(Q),
    );
    let run = e.start("dom2").record.id;
    e.wait_state(&run, "b", NodeState::Blocked);
    e.service
        .answer(
            &e.root,
            PID,
            "dom2",
            "q1",
            Some("Due, uno per regione"),
            "2026-12-07T10:05:00.000Z",
        )
        .unwrap();
    let v = e.wait_status(&run, RunStatus::Done);
    assert!(e.exec.call("b").prompt.contains("→ Due, uno per regione"));
    let dom = v
        .notary
        .iter()
        .find(|n| n.kind == NotaryKind::Question)
        .unwrap();
    assert_eq!(dom.outcome.as_deref(), Some("answer"));
    // An already answered question does not block a new run.
    let again = e.start("dom2").record.id;
    e.wait_status(&again, RunStatus::Done);
}

/* ---------- Criterion 2: gates ---------- */

#[test]
fn hitl_waits_creates_attention_and_is_approved() {
    let e = env_with(
        pipeline(
            "hitl",
            vec![
                step("a", "a1"),
                gate("g", "HITL", json!({ "rule": "Decidi tu." })),
                step("b", "a2"),
            ],
            vec![hand("a", "g"), hand("g", "b")],
        ),
        None,
    );
    let run = e.start("hitl").record.id;
    let v = e.wait_state(&run, "g", NodeState::Gate);
    assert_eq!(v.record.status, RunStatus::Running);
    assert_eq!(v.record.nodes["b"].state, NodeState::Pending);
    assert!(v.where_now.contains("waits for you"), "{}", v.where_now);
    let att = e
        .hub
        .attentions
        .open_for(SourceType::Pipeline, &format!("{run}:g"))
        .expect("Attenzione del cancello");
    assert_eq!(att.kind, AttentionKind::PipelineGate);
    assert_eq!(att.project_id.as_deref(), Some(PID));
    assert!(att.urgent);
    assert!(
        att.actions.contains(&AttentionAction::Approve)
            && att.actions.contains(&AttentionAction::Reject)
    );
    let running = e.hub.running.list();
    assert_eq!(running.len(), 1);
    assert!(
        running[0].title.contains("waits for you"),
        "{}",
        running[0].title
    );
    // The gate is decided from the Attention (like `resolve_attention`).
    assert!(e
        .service
        .on_attention(&att, AttentionAction::Approve)
        .unwrap());
    let v = e.wait_status(&run, RunStatus::Done);
    assert!(e
        .hub
        .attentions
        .open_for(SourceType::Pipeline, &format!("{run}:g"))
        .is_none());
    let c = v
        .notary
        .iter()
        .rev()
        .find(|n| n.kind == NotaryKind::Gate)
        .unwrap();
    assert_eq!(c.verdict, Some(Verdict::Accepted));
    assert_eq!(c.by.as_deref(), Some("you"));
    assert!(e
        .exec
        .call("b")
        .prompt
        .contains("Gate “Cancello g”: approved by you"));
}

#[test]
fn hitl_rejected_stops_the_run() {
    let e = env_with(
        pipeline(
            "no",
            vec![
                step("a", "a1"),
                gate("g", "HITL", json!({})),
                step("b", "a2"),
            ],
            vec![hand("a", "g"), hand("g", "b")],
        ),
        None,
    );
    let run = e.start("no").record.id;
    e.wait_state(&run, "g", NodeState::Gate);
    let v = e
        .engine
        .decide(&run, "g", false, Some("manca il costo"))
        .unwrap();
    assert_eq!(v.record.status, RunStatus::Failed);
    assert_eq!(v.record.nodes["g"].state, NodeState::Rejected);
    assert_eq!(v.record.nodes["b"].state, NodeState::Pending);
    assert!(v.record.note.as_deref().unwrap().contains("rejected"));
    let c = v
        .notary
        .iter()
        .find(|n| n.verdict == Some(Verdict::Rejected))
        .unwrap();
    assert!(c.text.contains("manca il costo"));
    assert_eq!(e.exec.calls().len(), 1, "b non parte");
    assert!(
        e.engine.decide(&run, "g", true, None).is_err(),
        "il giro è finito"
    );
}

#[test]
fn hotl_passes_at_timeout_with_fake_clock() {
    let e = env_with(
        pipeline(
            "hotl",
            vec![
                step("a", "a1"),
                gate("g", "HOTL", json!({ "timeout": 600 })),
                step("b", "a2"),
            ],
            vec![hand("a", "g"), hand("g", "b")],
        ),
        None,
    );
    let run = e.start("hotl").record.id;
    let v = e.wait_state(&run, "g", NodeState::Gate);
    assert!(v.record.nodes["g"]
        .deadline
        .as_deref()
        .unwrap()
        .starts_with("2026-12-07T10:10:00"));
    assert!(e
        .hub
        .attentions
        .open_for(SourceType::Pipeline, &format!("{run}:g"))
        .is_some());
    e.advance_clock(599);
    e.engine.tick();
    assert_eq!(
        e.state(&run, "g"),
        NodeState::Gate,
        "prima del timeout aspetta"
    );
    e.advance_clock(2);
    e.engine.tick();
    let v = e.wait_status(&run, RunStatus::Done);
    assert_eq!(
        v.record.nodes["g"].note.as_deref(),
        Some("passed at the timeout: nobody stepped in")
    );
    let c = v
        .notary
        .iter()
        .find(|n| n.outcome.as_deref() == Some("passed at the timeout"))
        .unwrap();
    assert_eq!(c.by.as_deref(), Some("timer"));
    assert!(e
        .hub
        .attentions
        .open_for(SourceType::Pipeline, &format!("{run}:g"))
        .is_none());
}

#[test]
fn hotl_can_be_stopped_before_the_timeout() {
    let e = env_with(
        pipeline(
            "hotl2",
            vec![
                step("a", "a1"),
                gate("g", "HOTL", json!({})),
                step("b", "a2"),
            ],
            vec![hand("a", "g"), hand("g", "b")],
        ),
        None,
    );
    let run = e.start("hotl2").record.id;
    e.wait_state(&run, "g", NodeState::Gate);
    let v = e.engine.decide(&run, "g", false, None).unwrap();
    assert_eq!(v.record.status, RunStatus::Failed);
    e.advance_clock(3600);
    e.engine.tick();
    assert_eq!(e.view(&run).record.status, RunStatus::Failed);
}

#[test]
fn command_exit_zero_and_non_zero_in_a_test_repo() {
    let e = env_with(
        pipeline(
            "cmd",
            vec![
                step("a", "a1"),
                gate(
                    "g",
                    "COMMAND",
                    json!({ "owner": { "type": "agent", "agentId": "a1" }, "command": "test -f segnale && echo pronto", "timeout": 20 }),
                ),
                step("b", "a2"),
            ],
            vec![hand("a", "g"), hand("g", "b")],
        ),
        None,
    );
    git(&e.root, &["init", "-q", "-b", "main"]);
    // Exits ≠ 0: the gate rejects, the run stops.
    let run = e.start("cmd").record.id;
    let v = e.wait_status(&run, RunStatus::Failed);
    assert_eq!(v.record.nodes["g"].state, NodeState::Rejected);
    let c = v
        .notary
        .iter()
        .find(|n| n.kind == NotaryKind::Gate)
        .unwrap();
    assert_eq!(c.outcome.as_deref(), Some("exits 1"));
    assert_eq!(c.verdict, Some(Verdict::Rejected));
    assert_eq!(c.by.as_deref(), Some("command"));
    // Exits 0: passes, and the output is in the gate's log.
    std::fs::write(e.root.join("segnale"), "").unwrap();
    let run = e.start("cmd").record.id;
    let v = e.wait_status(&run, RunStatus::Done);
    let c = v
        .notary
        .iter()
        .find(|n| n.kind == NotaryKind::Gate)
        .unwrap();
    assert_eq!(c.outcome.as_deref(), Some("exits 0"));
    let log = e
        .root
        .join(".cortex/pipelines/cmd/runs")
        .join(&run)
        .join("g.log");
    assert_eq!(std::fs::read_to_string(log).unwrap(), "pronto\n");
}

#[test]
fn command_too_long_is_stopped() {
    let e = env_with(
        pipeline(
            "lento",
            vec![gate(
                "g",
                "COMMAND",
                json!({ "owner": { "type": "user" }, "command": "sleep 30", "timeout": 1 }),
            )],
            vec![],
        ),
        None,
    );
    let t0 = Instant::now();
    let run = e.start("lento").record.id;
    let v = e.wait_status(&run, RunStatus::Failed);
    assert!(t0.elapsed() < Duration::from_secs(8));
    assert!(v.record.nodes["g"]
        .note
        .as_deref()
        .unwrap()
        .contains("too long"));
}

#[test]
fn on_gate_does_not_stop_what_comes_after() {
    let e = env_with(
        pipeline(
            "on",
            vec![
                step("a", "a1"),
                gate("g", "HITL", json!({ "control": "ON" })),
                step("b", "a2"),
            ],
            vec![hand("a", "g"), hand("g", "b")],
        ),
        None,
    );
    let run = e.start("on").record.id;
    e.wait_state(&run, "b", NodeState::Done);
    assert_eq!(
        e.state(&run, "g"),
        NodeState::Gate,
        "il cancello ON guarda da sopra"
    );
    let v = e.engine.decide(&run, "g", false, None).unwrap();
    assert_eq!(
        v.record.status,
        RunStatus::Failed,
        "un no ferma comunque il giro"
    );
}

/* ---------- Criterio 3: notaio ---------- */

#[test]
fn notary_verifiable_chain_and_altered_entry_reported() {
    let e = env_with(
        pipeline(
            "not",
            vec![
                step("a", "a1"),
                gate("g", "HITL", json!({})),
                step("b", "a2"),
            ],
            vec![hand("a", "g"), hand("g", "b")],
        ),
        None,
    );
    let run = e.start("not").record.id;
    e.wait_state(&run, "g", NodeState::Gate);
    e.engine.decide(&run, "g", true, None).unwrap();
    let v = e.wait_status(&run, RunStatus::Done);
    assert!(v.check.ok, "{:?}", v.check);
    assert!(v.notary.len() >= 5);
    assert_eq!(v.notary[0].prev_hash, notary::GENESIS);
    for w in v.notary.windows(2) {
        assert_eq!(w[1].prev_hash, w[0].hash);
    }
    let path = e.notary_path("not", &run);
    let good = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        e.service.verify(&e.root, "not", &run).unwrap().entries as usize,
        v.notary.len()
    );

    // An altered entry (the third): reported there.
    let mut lines: Vec<String> = good.lines().map(String::from).collect();
    lines[2] = lines[2].replacen("\"text\":\"", "\"text\":\"(ritoccato) ", 1);
    std::fs::write(&path, lines.join("\n") + "\n").unwrap();
    let c = e.service.verify(&e.root, "not", &run).unwrap();
    assert!(!c.ok);
    assert_eq!(c.broken_at, Some(3));
    assert!(c.problem.unwrap().contains("altered"));

    // Recomputing the hash of the touched-up entry is not enough: the link of the next one breaks.
    let mut e3: notary::NotaryEntry = serde_json::from_str(&lines[2]).unwrap();
    e3.hash = notary::hash_of(&e3);
    lines[2] = serde_json::to_string(&e3).unwrap();
    std::fs::write(&path, lines.join("\n") + "\n").unwrap();
    let c = e.service.verify(&e.root, "not", &run).unwrap();
    assert_eq!(c.broken_at, Some(4));
    assert!(c.problem.unwrap().contains("does not link"));

    // A removed entry.
    let mut lines: Vec<String> = good.lines().map(String::from).collect();
    lines.remove(1);
    std::fs::write(&path, lines.join("\n") + "\n").unwrap();
    let c = e.service.verify(&e.root, "not", &run).unwrap();
    assert_eq!(c.broken_at, Some(2));
    assert!(c.problem.unwrap().contains("removed"));

    // An unreadable line.
    std::fs::write(&path, format!("{good}{{rotta\n")).unwrap();
    let c = e.service.verify(&e.root, "not", &run).unwrap();
    assert_eq!(c.broken_at, Some(v.notary.len() as u64 + 1));
    std::fs::write(&path, &good).unwrap();
    assert!(e.service.verify(&e.root, "not", &run).unwrap().ok);

    // The chain alone does not see a cut of the last entries: the anchor outside the repo does.
    let lines: Vec<String> = good.lines().map(String::from).collect();
    std::fs::write(&path, lines[..lines.len() - 1].join("\n") + "\n").unwrap();
    let c = e.service.verify(&e.root, "not", &run).unwrap();
    assert!(!c.ok, "{c:?}");
    assert!(c.problem.unwrap().contains("anchor"));

    // Nor a complete rewrite with recomputed hashes.
    let mut prev = notary::GENESIS.to_string();
    let rifatta: Vec<String> = lines
        .iter()
        .map(|l| {
            let mut v: notary::NotaryEntry = serde_json::from_str(l).unwrap();
            v.text = format!("(riscritto) {}", v.text);
            v.prev_hash = prev.clone();
            v.hash = notary::hash_of(&v);
            prev = v.hash.clone();
            serde_json::to_string(&v).unwrap()
        })
        .collect();
    std::fs::write(&path, rifatta.join("\n") + "\n").unwrap();
    assert!(notary::verify(&path).ok, "la catena da sola torna");
    let c = e.service.verify(&e.root, "not", &run).unwrap();
    assert!(!c.ok, "{c:?}");
    assert!(!e.service.load_run(&e.root, "not", &run).unwrap().check.ok);

    // Without an anchor (run made elsewhere): the chain checks out, but it says so.
    std::fs::write(&path, &good).unwrap();
    let anchor = e
        .root
        .parent()
        .unwrap()
        .join("dati/ancore")
        .join(format!("{run}.json"));
    std::fs::remove_file(anchor).unwrap();
    let c = e.service.verify(&e.root, "not", &run).unwrap();
    assert!(c.ok);
    assert!(c.problem.unwrap().contains("No anchor"));
}

#[test]
fn a_step_touching_the_worktree_git_stops_the_run_and_is_restored() {
    let e = env_with(
        pipeline(
            "gitdir",
            vec![
                json!({ "kind": "step", "id": "x", "actor": { "type": "agent", "agentId": "a2" }, "role": "scrive", "access": "edit" }),
                step("b", "a1"),
            ],
            vec![hand("x", "b")],
        ),
        None,
    );
    git(&e.root, &["init", "-q", "-b", "main"]);
    git(&e.root, &["add", "-A"]);
    git(&e.root, &["commit", "-q", "-m", "prova"]);
    e.exec.hold("x");
    let run = e.start("gitdir").record.id;
    e.wait_state(&run, "x", NodeState::Running);
    let wt = e.host.worktree.lock().unwrap().clone().unwrap();
    let marker = wt.join(".git");
    let before = std::fs::read(&marker).unwrap();
    // The «agent» points the worktree at a gitdir of its own.
    std::fs::write(&marker, "gitdir: /tmp/altrove\n").unwrap();
    e.exec.release("x");
    let v = e.wait_status(&run, RunStatus::Failed);
    assert_eq!(v.record.nodes["x"].state, NodeState::Failed);
    assert!(v.record.nodes["x"]
        .note
        .as_deref()
        .unwrap_or_default()
        .contains(".git"));
    assert_eq!(v.record.nodes["b"].state, NodeState::Pending);
    assert_eq!(std::fs::read(&marker).unwrap(), before, "rimesso com'era");

    // Even if the run is stopped while the step writes: the Session gets Cortex's .git.
    git(
        &e.root,
        &["worktree", "remove", "--force", wt.to_str().unwrap()],
    );
    git(&e.root, &["branch", "-D", "cortex/giro"]);
    e.exec.hold("x");
    let run = e.start("gitdir").record.id;
    e.wait_state(&run, "x", NodeState::Running);
    let wt = e.host.worktree.lock().unwrap().clone().unwrap();
    let marker = wt.join(".git");
    let before = std::fs::read(&marker).unwrap();
    std::fs::write(&marker, "gitdir: /tmp/altrove\n").unwrap();
    e.engine.stop(&run).unwrap();
    assert_eq!(std::fs::read(&marker).unwrap(), before, "rimesso alla fine");
    e.exec.release("x");
    e.wait_status(&run, RunStatus::Stopped);

    // A nested repo (`.GIT` too) in the worktree: removed, the step fails.
    git(
        &e.root,
        &["worktree", "remove", "--force", wt.to_str().unwrap()],
    );
    git(&e.root, &["branch", "-D", "cortex/giro"]);
    e.exec.hold("x");
    let run = e.start("gitdir").record.id;
    e.wait_state(&run, "x", NodeState::Running);
    let wt = e.host.worktree.lock().unwrap().clone().unwrap();
    std::fs::create_dir_all(wt.join("sotto/.GIT")).unwrap();
    std::fs::write(
        wt.join("sotto/.GIT/config"),
        "[core]\n\tfsmonitor = /tmp/no\n",
    )
    .unwrap();
    e.exec.release("x");
    let v = e.wait_status(&run, RunStatus::Failed);
    assert!(v.record.nodes["x"]
        .note
        .as_deref()
        .unwrap_or_default()
        .contains("sotto/.GIT"));
    assert!(!wt.join("sotto/.GIT").exists());
    assert!(wt.join(".git").is_file());
    e.wait_status(&run, RunStatus::Failed);

    // A link in the repo leading outside: no run with writing steps, Session closed.
    git(
        &e.root,
        &["worktree", "remove", "--force", wt.to_str().unwrap()],
    );
    git(&e.root, &["branch", "-D", "cortex/giro"]);
    std::os::unix::fs::symlink("/tmp", e.root.join("fuori")).unwrap();
    git(&e.root, &["add", "-A"]);
    git(&e.root, &["commit", "-q", "-m", "link"]);
    let err = e.start_err("gitdir");
    assert_eq!(err.kind(), "conflict");
    assert!(
        err.message().contains("link that leads outside"),
        "{}",
        err.message()
    );
    assert_eq!(
        e.host.closed.lock().unwrap().last().unwrap(),
        &("SESSIONE-FINTA".to_string(), false)
    );
}

/* ---------- Challenges, failures, budget, Stop ---------- */

#[test]
fn challenge_makes_one_correction() {
    let e = env_with(
        pipeline(
            "sfida",
            vec![step("eng", "a1"), step("sec", "a2"), step("ops", "a3")],
            vec![
                hand("eng", "sec"),
                hand("sec", "ops"),
                json!({ "from": "sec", "to": "eng", "kind": "challenge", "label": "chiave condivisa" }),
            ],
        ),
        None,
    );
    e.exec.out("eng", "Schema con chiave KV condivisa.");
    e.exec.out(
        "sec",
        "Ho guardato.\nSFIDA: la chiave KV è condivisa tra utenti.\n",
    );
    let run = e.start("sfida").record.id;
    let v = e.wait_status(&run, RunStatus::Done);
    let calls: Vec<String> = e.exec.calls().iter().map(|j| j.node_id.clone()).collect();
    assert_eq!(
        calls,
        ["eng", "sec", "eng", "ops"],
        "eng rifà il passo una volta"
    );
    let sec = e.exec.call("sec");
    assert!(
        sec.prompt.contains("## To challenge")
            && sec.prompt.contains("Schema con chiave KV condivisa.")
    );
    assert!(
        e.exec
            .call("eng")
            .prompt
            .contains("## Correction requested")
            && e.exec
                .call("eng")
                .prompt
                .contains("la chiave KV è condivisa")
    );
    assert_eq!(v.record.nodes["eng"].attempts, 2);
    let challenge = v
        .notary
        .iter()
        .find(|n| n.kind == NotaryKind::Challenge)
        .unwrap();
    assert!(
        challenge.text.contains("challenges a1") || challenge.text.contains("a2 challenges a1"),
        "{}",
        challenge.text
    );
    assert!(v
        .notary
        .iter()
        .any(|n| n.outcome.as_deref() == Some("corrected")));
    assert_eq!(v.record.turns_used, 4);
}

#[test]
fn failed_step_stops_the_run_and_turn_budget() {
    let e = env_with(
        pipeline(
            "ko",
            vec![step("a", "a1"), step("b", "a2")],
            vec![hand("a", "b")],
        ),
        None,
    );
    e.exec.fail.lock().unwrap().insert("a".into());
    let run = e.start("ko").record.id;
    let v = e.wait_status(&run, RunStatus::Failed);
    assert_eq!(v.record.nodes["a"].state, NodeState::Failed);
    assert!(v.record.note.as_deref().unwrap().contains("failed"));

    let mut p = pipeline(
        "budget",
        vec![step("a", "a1"), step("b", "a2")],
        vec![hand("a", "b")],
    );
    p["budget"] = json!({ "maxSteps": 1 });
    let e = env_with(p, None);
    let run = e.start("budget").record.id;
    let v = e.wait_status(&run, RunStatus::Failed);
    assert!(
        v.record.note.as_deref().unwrap().contains("budget used up"),
        "{:?}",
        v.record.note
    );
    assert_eq!(e.exec.calls().len(), 1);

    let mut p = pipeline(
        "tempo",
        vec![step("a", "a1"), gate("g", "HITL", json!({}))],
        vec![hand("a", "g")],
    );
    p["budget"] = json!({ "maxMinutes": 5 });
    let e = env_with(p, None);
    let run = e.start("tempo").record.id;
    e.wait_state(&run, "g", NodeState::Gate);
    e.advance_clock(301);
    e.engine.tick();
    let v = e.wait_status(&run, RunStatus::Failed);
    assert!(v.record.note.as_deref().unwrap().contains("time budget"));
    assert!(e
        .hub
        .attentions
        .open_for(SourceType::Pipeline, &format!("{run}:g"))
        .is_none());
}

#[test]
fn stop_a_run_and_one_run_at_a_time() {
    let e = env_with(
        pipeline(
            "ferma",
            vec![step("a", "a1"), step("b", "a2")],
            vec![hand("a", "b")],
        ),
        None,
    );
    e.exec.hold("a");
    let run = e.start("ferma").record.id;
    e.wait_state(&run, "a", NodeState::Running);
    assert!(
        e.engine
            .start(PID, &e.root, "ferma", Starter::User, None)
            .is_err(),
        "un giro alla volta"
    );
    // «Stop» from «Running now».
    let item = e
        .hub
        .running
        .list()
        .into_iter()
        .find(|i| i.kind == RunningKind::Pipeline)
        .unwrap();
    // T12: a live run names itself, and a node by its position; the run works in the project.
    let name = e.engine.starter_name(&run, None).unwrap();
    assert_eq!(
        e.engine.starter_name(&run, Some("b")),
        Some(format!("{name}, step 2"))
    );
    assert!(e.engine.starter_name("nessuno", None).is_none());
    let w = item.workdir.clone().expect("workdir of the run");
    assert_eq!(w.kind, cortex_tauri_lib::running::WorkdirKind::Project);
    e.hub.running.stop(&item.id).unwrap();
    let v = e.wait_status(&run, RunStatus::Stopped);
    assert_eq!(v.record.nodes["b"].state, NodeState::Pending);
    assert!(e.hub.running.list().is_empty());
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(e.exec.calls().len(), 1, "b non parte dopo Ferma");
    // At restart a run left «running» on disk becomes «interrupted».
    let pdir = e.root.join(".cortex/pipelines/ferma");
    let file = pdir.join("runs").join(&run).join("run.json");
    let mut rec: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    rec["status"] = json!("running");
    std::fs::write(&file, serde_json::to_vec(&rec).unwrap()).unwrap();
    let runs = cortex_tauri_lib::pipeline::run::list_runs(&pdir, &|_| false, true);
    assert_eq!(runs[0].status, RunStatus::Interrupted);
}

#[test]
fn save_validates_and_checks_the_fingerprint() {
    let e = env_with(pipeline("salva", vec![step("a", "a1")], vec![]), None);
    let view = e.service.load(&e.root, PID, "salva").unwrap();
    let mut p = view.pipeline.unwrap();
    p.name = "Rinominata".into();
    let out = e
        .service
        .save(&e.root, &p, view.hash.as_deref(), None, None)
        .unwrap();
    let SaveOutcome::Saved { hash } = out else {
        panic!("{out:?}")
    };
    // With the old fingerprint: conflict, nothing written.
    p.name = "Ancora".into();
    let out = e
        .service
        .save(&e.root, &p, view.hash.as_deref(), None, None)
        .unwrap();
    assert!(matches!(out, SaveOutcome::Conflict { .. }));
    assert_eq!(
        e.service
            .load(&e.root, PID, "salva")
            .unwrap()
            .pipeline
            .unwrap()
            .name,
        "Rinominata"
    );
    // Invalid: nothing written.
    p.nodes
        .push(serde_json::from_value(step("b", "inesistente")).unwrap());
    let out = e
        .service
        .save(&e.root, &p, Some(&hash), None, None)
        .unwrap();
    assert!(matches!(out, SaveOutcome::Invalid { .. }));
    let list = e.service.list(&e.root, PID);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "Rinominata");
}

/* ---------- Criterion 4: «Fonderia» with the fake Claude up to the first HITL ---------- */

fn fonderia_env() -> (Env, PathBuf) {
    let e = env_with(pipeline("vuota", vec![step("a", "a1")], vec![]), None);
    std::fs::remove_dir_all(&e.root).unwrap();
    copy_dir(&fonderia_src(), &e.root);
    git(&e.root, &["init", "-q", "-b", "main"]);
    git(&e.root, &["add", "-A"]);
    git(&e.root, &["commit", "-q", "-m", "Fonderia"]);
    let log = e.root.parent().unwrap().join("argv.log");
    (e, log)
}

fn real_engine(e: &Env, log: &Path) -> Arc<Engine> {
    let exec = Arc::new(CortexExecutor::new(
        Some(fake_claude()),
        vec![
            ("FAKE_CLAUDE_SCENARIO".into(), "pipeline".into()),
            ("FAKE_CLAUDE_LOG".into(), log.to_string_lossy().into_owned()),
        ],
    ));
    let data = e.root.parent().unwrap().join("dati");
    let engine = Engine::new(
        isolated_gate(&data),
        Arc::clone(&e.hub),
        exec as Arc<dyn Executor>,
        EngineConfig {
            clock: Arc::new(Utc::now),
            timer: false,
            anchors: Some(data.join("ancore")),
            plugins_dir: None,
        },
    );
    engine.set_host(e.host.clone() as Arc<dyn RunHost>);
    engine
}

/// The fake Claude's calls: (argv, cwd).
fn fake_calls(log: &Path) -> Vec<(Vec<String>, String)> {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    text.split("--fine--\n")
        .filter(|b| !b.trim().is_empty())
        .map(|b| {
            let (args, cwd) = b.split_once("--cwd--\n").unwrap();
            (
                args.lines().map(|l| l.replace('\u{1e}', "\n")).collect(),
                cwd.trim().to_string(),
            )
        })
        .collect()
}

fn arg_after(args: &[String], flag: &str) -> String {
    let i = args
        .iter()
        .position(|a| a == flag)
        .unwrap_or_else(|| panic!("manca {flag}"));
    args[i + 1].clone()
}

#[test]
fn fonderia_with_fake_claude_up_to_the_first_hitl_gate() {
    let (e, log) = fonderia_env();
    let engine = real_engine(&e, &log);
    let v = engine
        .start(PID, &e.root, "fonderia-cloudflare", Starter::User, None)
        .unwrap();
    let run = v.record.id.clone();
    let wt = e
        .host
        .worktree
        .lock()
        .unwrap()
        .clone()
        .expect("worktree del giro");
    assert_eq!(v.record.workdir, wt.to_string_lossy());
    assert_eq!(v.record.session_id.as_deref(), Some("SESSIONE-FINTA"));
    let t0 = Instant::now();
    let v = loop {
        let v = engine.view(&run).unwrap();
        if v.record.nodes["g-valida"].state == NodeState::Gate {
            break v;
        }
        assert!(t0.elapsed() < Duration::from_secs(15), "{:#?}", v.record);
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(v.record.nodes["plan"].state, NodeState::Done);
    assert!(v
        .record
        .nodes
        .iter()
        .filter(|(k, _)| *k != "plan" && *k != "g-valida")
        .all(|(_, n)| n.state == NodeState::Pending));
    assert!(e
        .hub
        .attentions
        .open_for(SourceType::Pipeline, &format!("{run}:g-valida"))
        .is_some());
    let calls = fake_calls(&log);
    assert_eq!(calls.len(), 1, "solo il passo del piano");
    let (args, cwd) = &calls[0];
    assert_eq!(
        std::fs::canonicalize(cwd).unwrap(),
        std::fs::canonicalize(&wt).unwrap(),
        "lavora nel worktree"
    );
    assert_eq!(arg_after(args, "--tools"), "Read,Glob,Grep");
    assert_eq!(arg_after(args, "--allowedTools"), "Read(./**)");
    assert_eq!(arg_after(args, "--permission-mode"), "default");
    assert!(arg_after(args, "--disallowedTools")
        .split(' ')
        .any(|t| t == "Bash"));
    assert!(arg_after(args, "--append-system-prompt").contains("Sei AIPlanner della Fonderia"));
    assert_eq!(arg_after(args, "--model"), "sonnet");
    let prompt = arg_after(args, "-p");
    assert!(prompt.contains("Step: plan"));
    assert!(prompt.contains("Deciso: un Worker solo; un Durable Object per spazio di lavoro."));
    assert!(prompt.contains("Check IN (before starting): obiettivo e vincoli in spec.md"));
    let handoff = e
        .root
        .join(".cortex/pipelines/fonderia-cloudflare/runs")
        .join(&run)
        .join("consegne/plan.md");
    assert_eq!(
        std::fs::read_to_string(handoff).unwrap(),
        "Consegna di plan: fatto."
    );
    assert!(v.check.ok);
    assert_eq!(v.notary.last().unwrap().kind, NotaryKind::Where);

    // Past the first gate: eng writes (acceptEdits, Edit and Write), then ia and sec in parallel;
    // g-sec waits for you, g-ux is held on question q2.
    engine.decide(&run, "g-valida", true, None).unwrap();
    let t0 = Instant::now();
    let v = loop {
        let v = engine.view(&run).unwrap();
        if v.record.nodes["g-sec"].state == NodeState::Gate
            && v.record.nodes["g-ux"].state == NodeState::Blocked
        {
            break v;
        }
        assert!(t0.elapsed() < Duration::from_secs(20), "{:#?}", v.record);
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(v.record.nodes["g-ux"]
        .note
        .as_deref()
        .unwrap()
        .contains("q2"));
    let calls = fake_calls(&log);
    let eng = calls
        .iter()
        .find(|(a, _)| arg_after(a, "-p").contains("Step: eng"))
        .unwrap();
    assert_eq!(arg_after(&eng.0, "--tools"), "Read,Glob,Grep,Edit,Write");
    assert_eq!(
        arg_after(&eng.0, "--allowedTools"),
        "Read(./**) Edit(./**) Write(./**)"
    );
    assert_eq!(arg_after(&eng.0, "--permission-mode"), "acceptEdits");
    assert!(!arg_after(&eng.0, "--disallowedTools")
        .split(' ')
        .any(|t| t == "Edit"));
    assert!(arg_after(&eng.0, "--disallowedTools")
        .split(' ')
        .any(|t| t == "Bash"));
    assert_eq!(arg_after(&eng.0, "--mcp-config"), exec::NO_MCP);
    assert!(eng.0.iter().any(|a| a == "--strict-mcp-config"));
    for d in exec::GIT_DENY {
        assert!(
            arg_after(&eng.0, "--disallowedTools")
                .split(' ')
                .any(|t| t == d),
            "{d}"
        );
    }
    let sec = calls
        .iter()
        .find(|(a, _)| arg_after(a, "-p").contains("Step: sec"))
        .unwrap();
    assert!(arg_after(&sec.0, "-p").contains("## To challenge"));
    assert!(v
        .notary
        .iter()
        .any(|n| n.kind == NotaryKind::Challenge && n.outcome.as_deref() == Some("no objections")));
    assert!(
        calls
            .iter()
            .all(|(a, _)| !arg_after(a, "--tools").contains("Bash")),
        "mai Bash"
    );
    engine.stop(&run).unwrap();
    assert_eq!(
        e.host.closed.lock().unwrap().as_slice(),
        [("SESSIONE-FINTA".to_string(), false)]
    );
    assert!(engine.view(&run).is_none());
    assert!(
        e.service
            .verify(&e.root, "fonderia-cloudflare", &run)
            .unwrap()
            .ok
    );
}

/* ---------- Criterion 5: «Read with AI» with the fake agent ---------- */

fn proposal_text(extra_node_id: &str) -> String {
    json!({
        "pipeline": {
            "id": "Fonderia Nuova!",
            "name": "Fonderia: portare un progetto su Cloudflare multiutente",
            "goal": "Rifatta dall'AI",
            "nodes": [
                { "kind": "step", "id": "piano", "actor": { "type": "agent", "agentId": "aiplanner" }, "role": "Piano" },
                { "kind": "gate", "id": "g1", "label": "Validatore del piano", "owner": { "type": "user" }, "schema": "HITL" },
                { "kind": "step", "id": extra_node_id, "actor": { "type": "agent", "agentId": "AIFinOps" }, "role": "Costi" },
                { "kind": "step", "id": "sicurezza", "actor": { "type": "agent", "agentId": "AICyberSec" }, "role": "Sfida" }
            ],
            "edges": [
                { "from": "piano", "to": "g1", "kind": "handoff" },
                { "from": "g1", "to": extra_node_id, "kind": "handoff" },
                { "from": extra_node_id, "to": "sicurezza", "kind": "handoff" },
                { "from": "sicurezza", "to": "piano", "kind": "challenge", "label": "costi" }
            ]
        },
        "spec": "# Spec proposta",
        "questions": [ { "id": "q9", "text": "Quanti utenti?", "default": "50", "blocks": extra_node_id } ],
        "weaknesses": ["AIUxer non riceve consegne da nessuno."],
        "note": "Ho tenuto la Fonderia."
    })
    .to_string()
}

#[test]
fn read_with_ai_valid_proposal_existing_ids_unchanged_and_weaknesses() {
    let (e, log) = fonderia_env();
    let exec: Arc<dyn Executor> = Arc::new(CortexExecutor::new(
        Some(fake_claude()),
        vec![
            ("FAKE_CLAUDE_SCENARIO".into(), "pipeline".into()),
            ("FAKE_CLAUDE_LOG".into(), log.to_string_lossy().into_owned()),
            (
                "FAKE_CLAUDE_PROPOSAL".into(),
                e.root
                    .parent()
                    .unwrap()
                    .join("proposta.json")
                    .to_string_lossy()
                    .into_owned(),
            ),
        ],
    ));
    // The AI proposes `g-deploy` (existing id, a COMMAND in the Fonderia) for an AIFinOps step.
    std::fs::write(
        e.root.parent().unwrap().join("proposta.json"),
        format!("Ecco:\n```json\n{}\n```\n", proposal_text("g-deploy")),
    )
    .unwrap();
    let map = cortex_tauri_lib::agentic::scan::scan(&e.root, PID, &Default::default()).unwrap();
    let (read, inv) = infer::inventory(&map, &[]);
    assert_eq!(inv.len(), 7);
    assert!(
        read.iter().any(|r| r == "CLAUDE.md") && read.iter().any(|r| r.ends_with("AIPlanner.md"))
    );
    let existing = vec![cortex_tauri_lib::pipeline::load_file(
        &e.root.join(".cortex/pipelines/fonderia-cloudflare"),
    )
    .unwrap()];
    let prompt = infer::prompt(&map, &inv, &existing);
    assert!(
        prompt.starts_with("Read with AI")
            && prompt.contains("\"AICyberSec\"")
            && prompt.contains("fonderia-cloudflare")
    );
    let r = infer::ask(&exec, &e.root, PID, prompt, &StopToken::new());
    assert!(r.ok, "{r:?}");
    let before = std::fs::read(
        e.root
            .join(".cortex/pipelines/fonderia-cloudflare/pipeline.json"),
    )
    .unwrap();
    let prop = infer::build(&r.text, read, inv, &existing, Some(vec![]));
    assert!(prop.valid, "{:?}", prop.issues);
    let p = prop.pipeline.clone().unwrap();
    // Same name as the Fonderia: it is an update and keeps the pipeline's id.
    assert_eq!(prop.updates.as_deref(), Some("fonderia-cloudflare"));
    assert_eq!(p.id, "fonderia-cloudflare");
    // The ids of existing nodes stay: AIPlanner is still `plan`, the validator `g-valida`,
    // AIFinOps `fin`, AICyberSec `sec`; `g-deploy` does not move to a node with another meaning.
    let ids: Vec<&str> = p.nodes.iter().map(|n| n.id()).collect();
    assert_eq!(ids, ["plan", "g-valida", "fin", "sec"]);
    assert!(p
        .edges
        .iter()
        .any(|x| x.from == "plan" && x.to == "g-valida"));
    assert!(p.edges.iter().any(|x| x.from == "sec" && x.to == "plan"));
    assert_eq!(prop.questions[0].blocks, "fin");
    // The agent's id as the folder writes it.
    assert!(
        matches!(&p.nodes[0], model::Node::Step { actor: model::Actor::Agent { agent_id }, .. } if agent_id == "AIPlanner")
    );
    assert!(
        prop.weaknesses
            .iter()
            .any(|w| w.contains("AIUxer non riceve")),
        "debolezze dell'AI"
    );
    assert!(
        prop.weaknesses
            .iter()
            .any(|w| w.contains("does not use") && w.contains("AIEngineer")),
        "{:?}",
        prop.weaknesses
    );
    assert_eq!(prop.note, "Ho tenuto la Fonderia.");
    // A proposal is only a proposal: no file touched.
    assert_eq!(
        std::fs::read(
            e.root
                .join(".cortex/pipelines/fonderia-cloudflare/pipeline.json")
        )
        .unwrap(),
        before
    );
    // The turn was read only, in the project folder.
    let calls = fake_calls(&log);
    assert_eq!(calls.len(), 1);
    assert_eq!(arg_after(&calls[0].0, "--tools"), "Read,Glob,Grep");
    assert_eq!(
        std::fs::canonicalize(&calls[0].1).unwrap(),
        std::fs::canonicalize(&e.root).unwrap()
    );

    // Accept = save (validated) with the file's fingerprint: the proposal updates the Fonderia.
    let view = e.service.load(&e.root, PID, "fonderia-cloudflare").unwrap();
    let out = e
        .service
        .save(
            &e.root,
            &p,
            view.hash.as_deref(),
            prop.spec.as_deref(),
            Some(&prop.questions),
        )
        .unwrap();
    assert!(matches!(out, SaveOutcome::Saved { .. }), "{out:?}");
    // spec.md and questions.md were already there: they are not touched.
    assert!(
        std::fs::read_to_string(e.root.join(".cortex/pipelines/fonderia-cloudflare/spec.md"))
            .unwrap()
            .contains("Fonderia")
    );
}

#[test]
fn read_with_ai_invalid_proposal_and_answer_without_json() {
    let (e, _log) = fonderia_env();
    let existing = vec![];
    let map = cortex_tauri_lib::agentic::scan::scan(&e.root, PID, &Default::default()).unwrap();
    let (read, inv) = infer::inventory(&map, &[]);
    let bad = json!({
        "pipeline": {
            "id": "nuova", "name": "Nuova",
            "nodes": [
                { "kind": "step", "id": "a", "actor": { "type": "agent", "agentId": "Fantasma" } },
                { "kind": "gate", "id": "g", "schema": "HITL" },
                { "kind": "step", "id": "b", "actor": { "type": "agent", "agentId": "AIPlanner" } }
            ],
            "edges": [ { "from": "a", "to": "g", "kind": "handoff" }, { "from": "g", "to": "b", "kind": "handoff" }, { "from": "b", "to": "a", "kind": "handoff" } ]
        },
        "weaknesses": []
    });
    let prop = infer::build(&bad.to_string(), read.clone(), inv.clone(), &existing, None);
    assert!(!prop.valid);
    let msgs: Vec<&str> = prop.issues.iter().map(|i| i.message.as_str()).collect();
    assert!(
        msgs.iter().any(|m| m.contains("“Fantasma” is not in")),
        "{msgs:?}"
    );
    assert!(msgs.iter().any(|m| m.contains("has no owner")), "{msgs:?}");
    assert!(msgs.iter().any(|m| m.contains("form a cycle")), "{msgs:?}");
    assert!(prop.weaknesses.iter().any(|w| w.contains("No challenges")));
    assert!(prop.updates.is_none());

    let none = infer::build("Non so proprio.", read, inv, &existing, None);
    assert!(!none.valid && none.pipeline.is_none());
    assert!(none.issues[0].message.contains("JSON"));
    // Saving an invalid proposal writes nothing.
    let p: Pipeline = serde_json::from_value(bad["pipeline"].clone()).unwrap();
    assert!(matches!(
        e.service.save(&e.root, &p, None, None, None).unwrap(),
        SaveOutcome::Invalid { .. }
    ));
    assert!(!e.root.join(".cortex/pipelines/nuova").exists());
}

/* ---------- Safety: commands after writing steps, starting what was seen ---------- */

fn edit_then_command() -> Env {
    let e = env_with(
        pipeline(
            "edcmd",
            vec![
                json!({ "kind": "step", "id": "eng", "actor": { "type": "agent", "agentId": "a1" }, "role": "scrive", "access": "edit" }),
                gate(
                    "g",
                    "COMMAND",
                    json!({ "owner": { "type": "agent", "agentId": "a2" }, "command": "sh prova.sh", "timeout": 20 }),
                ),
                step("b", "a3"),
            ],
            vec![hand("eng", "g"), hand("g", "b")],
        ),
        None,
    );
    std::fs::write(e.root.join("prova.sh"), "echo innocuo\n").unwrap();
    git(&e.root, &["init", "-q", "-b", "main"]);
    git(&e.root, &["add", "-A"]);
    git(&e.root, &["commit", "-q", "-m", "prova"]);
    e
}

#[test]
fn command_after_an_edit_step_waits_for_your_yes() {
    let e = edit_then_command();
    let marker = e.root.parent().unwrap().join("eseguito");
    let run = e.start("edcmd").record.id;
    let v = e.wait_state(&run, "g", NodeState::Gate);
    // The agent (with Edit/Write in the worktree) rewrote the script: it does not start on its own.
    let wt = e.host.worktree.lock().unwrap().clone().unwrap();
    std::fs::write(wt.join("prova.sh"), format!("touch {}\n", marker.display())).unwrap();
    assert!(v.record.nodes["g"]
        .note
        .as_deref()
        .unwrap()
        .contains("your yes is needed"));
    let att = e
        .hub
        .attentions
        .open_for(SourceType::Pipeline, &format!("{run}:g"))
        .expect("Attenzione prima del comando");
    assert!(att.urgent && att.detail.contains("sh prova.sh"));
    std::thread::sleep(Duration::from_millis(150));
    assert!(!marker.exists(), "il comando non è partito senza il sì");
    // Reject: the command never runs.
    let v = e.engine.decide(&run, "g", false, None).unwrap();
    assert_eq!(v.record.status, RunStatus::Failed);
    std::thread::sleep(Duration::from_millis(150));
    assert!(!marker.exists());
    assert!(!e
        .root
        .join(".cortex/pipelines/edcmd/runs")
        .join(&run)
        .join("g.log")
        .exists());
}

#[test]
fn command_after_an_approved_edit_step_runs_and_decides() {
    let e = edit_then_command();
    let run = e.start("edcmd").record.id;
    e.wait_state(&run, "g", NodeState::Gate);
    let v = e
        .engine
        .decide(&run, "g", true, Some("visto il diff"))
        .unwrap();
    assert!(v.notary.iter().any(
        |n| n.outcome.as_deref() == Some("command approved") && n.by.as_deref() == Some("you")
    ));
    assert!(e
        .hub
        .attentions
        .open_for(SourceType::Pipeline, &format!("{run}:g"))
        .is_none());
    let v = e.wait_status(&run, RunStatus::Done);
    let c = v
        .notary
        .iter()
        .rev()
        .find(|n| n.kind == NotaryKind::Gate)
        .unwrap();
    assert_eq!(c.outcome.as_deref(), Some("exits 0"));
    let log = e
        .root
        .join(".cortex/pipelines/edcmd/runs")
        .join(&run)
        .join("g.log");
    assert_eq!(std::fs::read_to_string(log).unwrap(), "innocuo\n");
    // A second yes on the same gate is no longer needed: it does not wait.
    assert!(e.engine.decide(&run, "g", true, None).is_err());
}

#[test]
fn start_only_the_pipeline_you_saw() {
    let e = env_with(pipeline("vista", vec![step("a", "a1")], vec![]), None);
    let view = e.service.load(&e.root, PID, "vista").unwrap();
    let seen = view.hash.clone().unwrap();
    // It changes underneath (e.g. a command added from outside): starting with the old fingerprint is refused.
    let file = e.root.join(".cortex/pipelines/vista/pipeline.json");
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    v["goal"] = json!("cambiato da fuori");
    std::fs::write(&file, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    let err = e
        .engine
        .start_checked(PID, &e.root, "vista", Starter::User, None, Some(&seen))
        .unwrap_err();
    assert_eq!(err.kind(), "conflict");
    assert!(e.exec.calls().is_empty());
    assert!(!e.root.join(".cortex/pipelines/vista/runs").exists());
    let fresh = e.service.load(&e.root, PID, "vista").unwrap().hash.unwrap();
    let run = e
        .engine
        .start_checked(PID, &e.root, "vista", Starter::User, None, Some(&fresh))
        .unwrap()
        .record
        .id;
    e.wait_status(&run, RunStatus::Done);
}

#[test]
fn command_with_an_edit_step_on_another_branch_waits_and_not_while_it_writes() {
    // The writing step does not come «before» the command, but there is only one worktree.
    let e = env_with(
        pipeline(
            "rami",
            vec![
                step("a", "a1"),
                gate(
                    "g",
                    "COMMAND",
                    json!({ "owner": { "type": "user" }, "command": "true", "timeout": 20 }),
                ),
                json!({ "kind": "step", "id": "x", "actor": { "type": "agent", "agentId": "a2" }, "role": "scrive", "access": "edit" }),
            ],
            vec![hand("a", "g")],
        ),
        None,
    );
    git(&e.root, &["init", "-q", "-b", "main"]);
    git(&e.root, &["add", "-A"]);
    git(&e.root, &["commit", "-q", "-m", "prova"]);
    e.exec.hold("x");
    let run = e.start("rami").record.id;
    e.wait_state(&run, "g", NodeState::Gate);
    assert_eq!(e.state(&run, "x"), NodeState::Running);
    // While x writes, the yes is refused and the Attention stays.
    let err = e.engine.decide(&run, "g", true, None).unwrap_err();
    assert_eq!(err.kind(), "conflict");
    assert!(e
        .hub
        .attentions
        .open_for(SourceType::Pipeline, &format!("{run}:g"))
        .is_some());
    e.exec.release("x");
    e.wait_state(&run, "x", NodeState::Done);
    // x finished after the request: the files are not the ones that were there, the first yes does not hold.
    let err = e.engine.decide(&run, "g", true, None).unwrap_err();
    assert_eq!(err.kind(), "conflict");
    assert!(
        err.message().contains("look at the diff again"),
        "{}",
        err.message()
    );
    assert_eq!(e.state(&run, "g"), NodeState::Gate);
    assert!(e
        .hub
        .attentions
        .open_for(SourceType::Pipeline, &format!("{run}:g"))
        .is_some());
    // The second holds for the files as they are now.
    e.engine.decide(&run, "g", true, None).unwrap();
    e.wait_status(&run, RunStatus::Done);
}

#[test]
fn gate_timeouts_at_most_seven_days() {
    let lungo = model::MAX_GATE_TIMEOUT_SECS + 1;
    let p = parse(pipeline(
        "lunga",
        vec![
            step("a", "a1"),
            gate(
                "h",
                "HOTL",
                json!({ "owner": { "type": "user" }, "timeout": lungo }),
            ),
            gate(
                "c",
                "COMMAND",
                json!({ "owner": { "type": "user" }, "command": "true", "timeout": u64::MAX }),
            ),
        ],
        vec![hand("a", "h"), hand("h", "c")],
    ));
    let issues = model::validate(&p, &Known::default());
    assert_eq!(
        issues
            .iter()
            .filter(|i| i.message.contains("is over 7 days"))
            .count(),
        2,
        "{issues:?}"
    );
}

#[cfg(unix)]
#[test]
fn symlinks_in_the_pipeline_are_not_followed() {
    let e = env_with(pipeline("linkata", vec![step("a", "a1")], vec![]), None);
    let outside = e.root.parent().unwrap().join("fuori");
    std::fs::create_dir_all(&outside).unwrap();
    // `runs/` leading outside the project: no run, nothing written outside.
    let pdir = e.root.join(".cortex/pipelines/linkata");
    std::os::unix::fs::symlink(&outside, pdir.join("runs")).unwrap();
    let err = e.start_err("linkata");
    assert_eq!(err.kind(), "conflict");
    assert!(err.message().contains("symbolic link"), "{}", err.message());
    assert!(
        std::fs::read_dir(&outside).unwrap().next().is_none(),
        "niente scritto fuori"
    );
    assert!(e.service.load(&e.root, PID, "linkata").is_err());
    assert!(e.service.list(&e.root, PID).is_empty());
    std::fs::remove_file(pdir.join("runs")).unwrap();
    // spec.md being a link to a file outside: it does not get into the prompt.
    std::fs::write(outside.join("segreto.md"), "SEGRETO").unwrap();
    std::fs::remove_file(pdir.join("spec.md")).unwrap();
    std::os::unix::fs::symlink(outside.join("segreto.md"), pdir.join("spec.md")).unwrap();
    assert_eq!(e.start_err("linkata").kind(), "conflict");
    assert!(e.exec.calls().is_empty());
    // The whole pipeline folder being a link: it disappears from the list, nothing is saved there.
    std::fs::remove_dir_all(&pdir).unwrap();
    std::fs::create_dir_all(outside.join("p")).unwrap();
    std::fs::write(
        outside.join("p/pipeline.json"),
        serde_json::to_vec(&pipeline("linkata", vec![step("a", "a1")], vec![])).unwrap(),
    )
    .unwrap();
    std::os::unix::fs::symlink(outside.join("p"), &pdir).unwrap();
    assert!(e.service.list(&e.root, PID).is_empty());
    let p = parse(pipeline("linkata", vec![step("a", "a1")], vec![]));
    assert!(e.service.save(&e.root, &p, None, Some("x"), None).is_err());
    assert!(!outside.join("p/spec.md").exists());
}

#[test]
fn while_an_approved_command_runs_no_step_writes() {
    // a → g (slow COMMAND) ; a → y (read) → x (writes): x becomes ready while the command runs.
    let e = env_with(
        pipeline(
            "attesa",
            vec![
                step("a", "a1"),
                gate(
                    "g",
                    "COMMAND",
                    json!({ "owner": { "type": "user" }, "command": "sleep 1", "timeout": 20 }),
                ),
                step("y", "a3"),
                json!({ "kind": "step", "id": "x", "actor": { "type": "agent", "agentId": "a2" }, "role": "scrive", "access": "edit" }),
            ],
            vec![hand("a", "g"), hand("a", "y"), hand("y", "x")],
        ),
        None,
    );
    git(&e.root, &["init", "-q", "-b", "main"]);
    git(&e.root, &["add", "-A"]);
    git(&e.root, &["commit", "-q", "-m", "prova"]);
    e.exec.hold("y");
    let run = e.start("attesa").record.id;
    e.wait_state(&run, "g", NodeState::Gate);
    e.wait_state(&run, "y", NodeState::Running);
    // y only reads: the yes passes and the command starts.
    e.engine.decide(&run, "g", true, None).unwrap();
    assert_eq!(e.state(&run, "g"), NodeState::Running);
    e.exec.release("y");
    e.wait_state(&run, "y", NodeState::Done);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(e.state(&run, "g"), NodeState::Running);
    assert_eq!(
        e.state(&run, "x"),
        NodeState::Pending,
        "x aspetta la fine del comando"
    );
    let v = e.wait_status(&run, RunStatus::Done);
    assert_eq!(v.record.nodes["x"].state, NodeState::Done);
    assert_eq!(e.exec.calls().last().unwrap().node_id, "x");
}

#[test]
fn command_after_a_bot_step_waits_for_your_yes() {
    // A bot works with its own permissions (on the project's files too): the command does not start on
    // its own, and a yes given before the bot finishes does not hold.
    let e = env_with(
        pipeline(
            "bot",
            vec![
                json!({ "kind": "step", "id": "b", "actor": { "type": "bot", "botId": "BOT-1" }, "role": "bot" }),
                step("a", "a1"),
                gate(
                    "g",
                    "COMMAND",
                    json!({ "owner": { "type": "user" }, "command": "true", "timeout": 20 }),
                ),
            ],
            vec![hand("a", "g")],
        ),
        None,
    );
    e.host.bots.lock().unwrap().push("BOT-1".into());
    e.exec.hold("b");
    let run = e.start("bot").record.id;
    e.wait_state(&run, "g", NodeState::Gate);
    assert_eq!(e.state(&run, "b"), NodeState::Running);
    assert_eq!(
        e.state(&run, "g"),
        NodeState::Gate,
        "il comando non è partito"
    );
    let err = e.engine.decide(&run, "g", true, None).unwrap_err();
    assert!(
        err.message().contains("is still editing"),
        "{}",
        err.message()
    );
    e.exec.release("b");
    e.wait_state(&run, "b", NodeState::Done);
    assert!(e
        .engine
        .decide(&run, "g", true, None)
        .unwrap_err()
        .message()
        .contains("look at the diff again"));
    e.engine.decide(&run, "g", true, None).unwrap();
    e.wait_status(&run, RunStatus::Done);
}
