//! T5: bots as folders. Mode × action matrix of the `cortex_*` server (pure and via JSON-RPC), the
//! bot's turn with the fake Claude (which really talks to the server through the stdio relay), chat
//! with the bot, memory in both modes, SOUL with history, duplicate/archive/delete (fake Trash in
//! /tmp), schedules with a fake clock, budget and queue per project, tasks between bots, 50 bots.
//! All under /tmp; no real `claude`.
#![cfg(unix)]

mod common;

use chrono::{DateTime, Utc};
use common::*;
use cortex_tauri_lib::attentions::{AttentionAction, AttentionKind, SourceType};
use cortex_tauri_lib::bots::mcp::{
    self, decide, ActionKind, BotHost, Decision, HostProject, McpServer,
};
use cortex_tauri_lib::bots::model::*;
use cortex_tauri_lib::bots::runner::{
    BotRunner, RequestOutcome, RunRequest, RunnerConfig, Trigger,
};
use cortex_tauri_lib::bots::schedule::{self, at, Cron};
use cortex_tauri_lib::bots::store::{self, BotStore, BotStoreConfig};
use cortex_tauri_lib::bots::watchdog::ManualClock;
use cortex_tauri_lib::bots::{memory, soul, BotsService};
use cortex_tauri_lib::chat::archive::Archive;
use cortex_tauri_lib::chat::store::ChatStore;
use cortex_tauri_lib::error::{CortexError, CortexResult};
use cortex_tauri_lib::hub::Hub;
use cortex_tauri_lib::lock::EditLock;
use cortex_tauri_lib::tasks::{self, Party, Task, TaskStatus, TaskStore};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const A: &str = "AAAAAAAA-0000-4000-8000-000000000001";
const B: &str = "BBBBBBBB-0000-4000-8000-000000000002";
const S_OWN: &str = "5E55105E-0000-4000-8000-0000000000AA";
const S_OTHER: &str = "5E55105E-0000-4000-8000-0000000000BB";
const CHAT_RO: &str = "C0000000-0000-4000-8000-000000000001";
const CHAT_EDIT: &str = "C0000000-0000-4000-8000-000000000002";

/* ---------- Fake host: records the real actions ---------- */

#[derive(Default)]
struct FakeHost {
    calls: Mutex<Vec<String>>,
    roots: Vec<(String, String)>,
    runner: Mutex<Option<std::sync::Weak<BotRunner>>>,
    /// Bash on in the project's chat defaults: a new chat would write in the main folder.
    bash_default: std::sync::atomic::AtomicBool,
    /// Milliseconds of waiting in `start_session` (for races between two approvals).
    slow_ms: std::sync::atomic::AtomicU64,
}

impl FakeHost {
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
    fn log(&self, s: String) {
        self.calls.lock().unwrap().push(s);
    }
}

impl BotHost for FakeHost {
    fn projects(&self) -> Vec<HostProject> {
        self.roots
            .iter()
            .map(|(id, root)| HostProject {
                id: id.clone(),
                name: if id == A {
                    "alfa".into()
                } else {
                    "beta".into()
                },
                root_path: root.clone(),
                missing: false,
            })
            .collect()
    }
    fn project_status(&self, project_id: &str) -> CortexResult<Value> {
        Ok(
            json!({ "id": project_id, "chats": [{ "id": CHAT_RO, "title": "Domande" }], "terminals": [], "sessions": [] }),
        )
    }
    fn read_chat(&self, _p: &str, chat_id: &str) -> CortexResult<Value> {
        self.log(format!("read_chat {chat_id}"));
        Ok(json!({ "id": chat_id, "messages": [] }))
    }
    fn session_project(&self, session_id: &str) -> Option<String> {
        [S_OWN, S_OTHER]
            .contains(&session_id)
            .then(|| A.to_string())
    }
    fn session_diff(&self, session_id: &str) -> CortexResult<Value> {
        self.log(format!("diff {session_id}"));
        Ok(json!({ "summary": "1 file" }))
    }
    fn chat_writes_main(&self, _p: &str, chat_id: &str) -> CortexResult<bool> {
        Ok(chat_id == CHAT_EDIT)
    }
    fn new_chat_writes_main(&self, _p: &str) -> bool {
        self.bash_default.load(std::sync::atomic::Ordering::SeqCst)
    }
    fn start_session(
        &self,
        _b: &BotConfig,
        project_id: &str,
        prompt: &str,
        _a: Option<&str>,
    ) -> CortexResult<String> {
        let ms = self.slow_ms.load(std::sync::atomic::Ordering::SeqCst);
        if ms > 0 {
            std::thread::sleep(Duration::from_millis(ms));
        }
        self.log(format!("start_session {project_id} {prompt}"));
        Ok(S_OWN.into())
    }
    fn open_terminal(
        &self,
        _b: &BotConfig,
        project_id: &str,
        program: &str,
        ws: Option<&str>,
    ) -> CortexResult<String> {
        self.log(format!(
            "open_terminal {project_id} {program} {}",
            ws.unwrap_or("principale")
        ));
        Ok("T1".into())
    }
    fn send_to_chat(
        &self,
        _b: &BotConfig,
        project_id: &str,
        chat_id: Option<&str>,
        text: &str,
    ) -> CortexResult<String> {
        self.log(format!(
            "send_to_chat {project_id} {} {text}",
            chat_id.unwrap_or("nuova")
        ));
        Ok(chat_id.unwrap_or("NUOVA").into())
    }
    fn merge_session(&self, session_id: &str) -> CortexResult<String> {
        self.log(format!("merge {session_id}"));
        Ok("abc123".into())
    }
    fn task_created(&self, task: &Task) {
        self.log(format!("task_created {}", task.id));
        if let Some(r) = self
            .runner
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|w| w.upgrade())
        {
            r.task_created(task);
        }
    }
    fn task_replied(&self, task: &Task) {
        self.log(format!("task_replied {}", task.id));
        if let Some(r) = self
            .runner
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|w| w.upgrade())
        {
            r.notify_sender(task);
        }
    }
}

/* ---------- Ambiente ---------- */

type FakeClock = Arc<Mutex<DateTime<Utc>>>;

struct Env {
    _dir: tempfile::TempDir,
    data: PathBuf,
    hub: Arc<Hub>,
    store: Arc<BotStore>,
    tasks: Arc<TaskStore>,
    runner: Arc<BotRunner>,
    host: Arc<FakeHost>,
    service: Arc<BotsService>,
    log: PathBuf,
    mcp_in: PathBuf,
    mcp_out: PathBuf,
    trash: PathBuf,
    clock: FakeClock,
    /// T31b: the watchdog's monotonic clock (moved by hand; never by itself).
    mono: ManualClock,
}

fn relay() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_cortex-tauri"))
}

fn env_with(scenario: &str) -> Env {
    env_clocked(scenario, None)
}

/// T20c: with `Some(clock)` the runner and the scheduler read the schedule smoke's fake clock.
fn env_clocked(scenario: &str, fake: Option<Arc<schedule::FakeClock>>) -> Env {
    let dir = tmp();
    let data = dir.path().join("dati");
    let ra = dir.path().join("alfa");
    let rb = dir.path().join("beta");
    for d in [&data, &ra, &rb] {
        std::fs::create_dir_all(d).unwrap();
    }
    let trash = dir.path().join("Cestino");
    let log = dir.path().join("argv.log");
    let mcp_in = dir.path().join("mcp-in.jsonl");
    let mcp_out = dir.path().join("mcp-out.jsonl");
    std::fs::write(&mcp_in, "").unwrap();
    let gate = isolated_gate(&data);
    let hub = Hub::new(Arc::clone(&gate));
    let store = BotStore::new(
        Arc::clone(&gate),
        BotStoreConfig {
            trash_dir: Some(trash.clone()),
        },
    );
    let tasks = TaskStore::new(Arc::clone(&gate));
    let clock: FakeClock = Arc::new(Mutex::new(at(2026, 12, 7, 10, 0)));
    let c2 = Arc::clone(&clock);
    let mono = ManualClock::default();
    let runner = BotRunner::new(
        Arc::clone(&store),
        Arc::clone(&tasks),
        Arc::clone(&hub),
        RunnerConfig {
            claude_bin: Some(fake_claude()),
            env: vec![
                ("FAKE_CLAUDE_SCENARIO".into(), scenario.into()),
                ("FAKE_CLAUDE_LOG".into(), log.to_string_lossy().into_owned()),
                (
                    "FAKE_CLAUDE_MCP".into(),
                    mcp_in.to_string_lossy().into_owned(),
                ),
                (
                    "FAKE_CLAUDE_MCP_OUT".into(),
                    mcp_out.to_string_lossy().into_owned(),
                ),
            ],
            kill_timeout: Duration::from_millis(800),
            relay: Some(relay()),
            clock: match &fake {
                Some(f) => f.clock(),
                None => Arc::new(move || *c2.lock().unwrap()),
            },
            turn_timeout: Duration::from_secs(20),
            unverified_engines: false,
            mono: mono.clock(),
            watchdog_poll: Duration::from_millis(5),
        },
    );
    let host = Arc::new(FakeHost {
        roots: vec![
            (A.into(), ra.to_string_lossy().into_owned()),
            (B.into(), rb.to_string_lossy().into_owned()),
        ],
        ..Default::default()
    });
    *host.runner.lock().unwrap() = Some(Arc::downgrade(&runner));
    let bs = Arc::clone(&store);
    let archive = Archive::with_dirs(
        store.root.clone(),
        Arc::new(move |id| bs.dir_of(id).map(|d| d.join("chats"))),
    );
    let mut cfg = config(scenario, &log);
    cfg.env.push((
        "FAKE_CLAUDE_MCP".into(),
        mcp_in.to_string_lossy().into_owned(),
    ));
    cfg.env.push((
        "FAKE_CLAUDE_MCP_OUT".into(),
        mcp_out.to_string_lossy().into_owned(),
    ));
    let chats = ChatStore::new_for_bots(Arc::clone(&gate), EditLock::new(), cfg, archive);
    chats.set_hub(Arc::clone(&hub));
    chats.set_planner(runner.chat_planner());
    let service = BotsService::new(
        Arc::clone(&store),
        Arc::clone(&tasks),
        Arc::clone(&runner),
        chats,
        Arc::clone(&hub),
    );
    service.set_host(host.clone() as Arc<dyn BotHost>);
    if let Some(f) = fake {
        service.scheduler.use_fake_clock(f);
    }
    Env {
        _dir: dir,
        data,
        hub,
        store,
        tasks,
        runner,
        host,
        service,
        log,
        mcp_in,
        mcp_out,
        trash,
        clock,
        mono,
    }
}

fn env() -> Env {
    env_with("bot_mcp")
}

fn draft(name: &str) -> BotDraft {
    let mut d = store::templates()
        .into_iter()
        .find(|t| t.key == "tester")
        .unwrap()
        .draft;
    d.name = name.into();
    d.triggers.schedules.clear();
    d
}

impl Env {
    fn bot(&self, name: &str, mode: PermissionMode, enabled: &[&str]) -> BotConfig {
        let mut d = draft(name);
        d.permission_mode = mode;
        d.enabled_projects = enabled.iter().map(|s| s.to_string()).collect();
        self.store.create(d).unwrap().1
    }

    fn server(&self, bot: &BotConfig) -> McpServer {
        McpServer {
            bot_id: bot.id.clone(),
            run_id: "prova".into(),
            current_task: None,
            chain_parent: None,
            chat_id: None,
            store: Arc::clone(&self.store),
            tasks: Arc::clone(&self.tasks),
            hub: Arc::clone(&self.hub),
            host: self.host.clone(),
            planned: None,
        }
    }

    fn calls(&self) -> Vec<(Vec<String>, String)> {
        let text = std::fs::read_to_string(&self.log).unwrap_or_default();
        common::fake_log_blocks(&text)
            .filter(|b| !b.trim().is_empty())
            .map(|b| {
                let (args, cwd) = b.split_once("--cwd--\n").unwrap();
                (
                    args.lines().map(|a| a.replace('\u{1e}', "\n")).collect(),
                    cwd.trim_end().to_string(),
                )
            })
            .collect()
    }

    fn wait_idle(&self, bot: &str) {
        assert!(
            eventually(Duration::from_secs(20), || !self.runner.is_active(bot)
                && !self.runner.is_queued(bot)),
            "il giro non finisce"
        );
    }

    fn set_clock(&self, t: DateTime<Utc>) {
        *self.clock.lock().unwrap() = t;
    }
}

/// A `tools/call` call to the server: (text, isError).
fn call(server: &McpServer, tool: &str, args: Value) -> (String, bool) {
    let req = json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": tool, "arguments": args } });
    let resp: Value = serde_json::from_str(&server.handle_line(&req.to_string()).unwrap()).unwrap();
    assert_eq!(resp["id"], 7);
    (
        resp["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string(),
        resp["result"]["isError"].as_bool().unwrap(),
    )
}

/* ---------- 1. Mode × action matrix ---------- */

#[test]
fn matrice_modalita_azione_pura() {
    use ActionKind::*;
    use PermissionMode::*;
    let acts = [
        ReadStatus,
        ReadContent,
        StartSession,
        OpenTerminal { main: false },
        OpenTerminal { main: true },
        SendToChat { writes_main: false },
        SendToChat { writes_main: true },
        MergeSession { own: true },
        MergeSession { own: false },
        Propose,
    ];
    // Expected per enabled project: A = Allow, P = proposal. (Row per mode, column per action.)
    // T12: a bot-started Session (third column) is a proposal in every mode but «Full access».
    let expect = [
        (Ask, "AAPPPPPPPA"),
        (AcceptEdits, "AAPAPAPPPA"),
        (ApproveForMe, "AAPAPAPAPA"),
        (FullAccess, "AAAAAAAAAA"),
    ];
    for (mode, row) in expect {
        for (i, act) in acts.iter().enumerate() {
            let d = decide(mode, *act, true);
            let want = row.as_bytes()[i];
            match (want, &d) {
                (b'A', Decision::Allow) | (b'P', Decision::Propose(_)) => {}
                _ => panic!(
                    "{mode:?} × {act:?}: atteso {}, ottenuto {d:?}",
                    want as char
                ),
            }
            // Outside the enabled projects: always refused, except reading the state.
            let off = decide(mode, *act, false);
            if *act == ReadStatus {
                assert_eq!(off, Decision::Allow);
            } else {
                assert!(
                    matches!(off, Decision::Deny(_)),
                    "{mode:?} × {act:?} fuori progetto: {off:?}"
                );
            }
        }
    }
}

#[test]
fn matrice_via_server_jsonrpc() {
    let e = env();
    for mode in PermissionMode::ALL {
        let bot = e.bot(&format!("Bot {}", mode.label()), mode, &[A]);
        e.store
            .update_state(&bot.id, |s| s.launched_sessions.push(S_OWN.into()))
            .unwrap();
        let srv = e.server(&bot);
        let cases: Vec<(&str, Value, ActionKind)> = vec![
            (
                "cortex_read_chat",
                json!({ "projectID": A, "chatID": CHAT_RO }),
                ActionKind::ReadContent,
            ),
            (
                "cortex_read_session_diff",
                json!({ "sessionID": S_OTHER }),
                ActionKind::ReadContent,
            ),
            (
                "cortex_start_session",
                json!({ "projectID": A, "prompt": "rifai il README" }),
                ActionKind::StartSession,
            ),
            (
                "cortex_open_terminal",
                json!({ "projectID": A, "program": "shell", "workspace": S_OTHER }),
                ActionKind::OpenTerminal { main: false },
            ),
            (
                "cortex_open_terminal",
                json!({ "projectID": A, "program": "shell" }),
                ActionKind::OpenTerminal { main: true },
            ),
            (
                "cortex_send_to_chat",
                json!({ "projectID": A, "chatID": CHAT_RO, "text": "ciao" }),
                ActionKind::SendToChat { writes_main: false },
            ),
            (
                "cortex_send_to_chat",
                json!({ "projectID": A, "chatID": CHAT_EDIT, "text": "scrivi" }),
                ActionKind::SendToChat { writes_main: true },
            ),
            (
                "cortex_merge_session",
                json!({ "sessionID": S_OWN }),
                ActionKind::MergeSession { own: true },
            ),
            (
                "cortex_merge_session",
                json!({ "sessionID": S_OTHER }),
                ActionKind::MergeSession { own: false },
            ),
            (
                "cortex_propose",
                json!({ "projectID": A, "action": "aggiorna le note", "motivo": "sono vecchie" }),
                ActionKind::Propose,
            ),
        ];
        for (tool, args, kind) in cases {
            let before_calls = e.host.calls().len();
            let before_att = e.hub.attentions.all().len();
            let (text, err) = call(&srv, tool, args.clone());
            match decide(mode, kind, true) {
                Decision::Allow if tool == "cortex_propose" => {
                    assert!(!err, "{tool}: {text}");
                    assert_eq!(
                        e.hub.attentions.all().len(),
                        before_att + 1,
                        "{tool}: la proposta è un'Attenzione"
                    );
                }
                Decision::Allow => {
                    assert!(!err, "{mode:?} {tool}: {text}");
                    assert_eq!(
                        e.host.calls().len(),
                        before_calls + 1,
                        "{mode:?} {tool}: azione eseguita"
                    );
                }
                Decision::Propose(_) => {
                    assert!(!err, "{mode:?} {tool}: {text}");
                    assert!(text.contains("\"pendingApproval\""), "{text}");
                    assert_eq!(
                        e.host.calls().len(),
                        before_calls,
                        "{mode:?} {tool}: niente azione"
                    );
                    let a = e
                        .hub
                        .attentions
                        .all()
                        .into_iter()
                        .rfind(|a| {
                            a.kind == AttentionKind::BotProposal
                                && a.bot_id.as_deref() == Some(&bot.id)
                        })
                        .unwrap();
                    assert_eq!(
                        a.actions,
                        vec![
                            AttentionAction::Approve,
                            AttentionAction::Reject,
                            AttentionAction::Open
                        ]
                    );
                    assert_eq!(a.project_id.as_deref(), Some(A));
                }
                Decision::Deny(_) => unreachable!(),
            }
            // The same on a project that is not enabled: refused, no action, no Attention.
            let mut off = args.clone();
            if off.get("projectID").is_some() {
                off["projectID"] = json!(B);
                let (calls, atts) = (e.host.calls().len(), e.hub.attentions.all().len());
                let (text, err) = call(&srv, tool, off);
                assert!(err, "{mode:?} {tool} su B: {text}");
                assert!(text.starts_with("Refused"), "{text}");
                assert_eq!(
                    (e.host.calls().len(), e.hub.attentions.all().len()),
                    (calls, atts)
                );
            }
        }
        // State of all projects: always.
        let (text, err) = call(&srv, "cortex_project_status", json!({ "projectID": B }));
        assert!(!err && text.contains("\"enabled\": false"), "{text}");
        let (text, err) = call(&srv, "cortex_list_projects", json!({}));
        assert!(!err && text.contains("alfa") && text.contains("beta"));
    }
}

#[test]
fn approved_proposal_runs_the_action_and_rejected_does_not() {
    let e = env();
    let bot = e.bot("Prudente", PermissionMode::Ask, &[A]);
    let srv = e.server(&bot);
    let (text, _) = call(
        &srv,
        "cortex_start_session",
        json!({ "projectID": A, "prompt": "sistema i test" }),
    );
    assert!(text.contains("\"pendingApproval\""), "{text}");
    let att = e
        .hub
        .attentions
        .list()
        .into_iter()
        .find(|a| a.kind == AttentionKind::BotProposal)
        .unwrap();
    assert!(e.host.calls().is_empty());
    assert!(e
        .service
        .on_attention(&att, AttentionAction::Approve)
        .unwrap());
    assert_eq!(
        e.host.calls(),
        vec![format!("start_session {A} sistema i test")]
    );
    let p = mcp::proposals(&e.store.dir(&bot.id).unwrap()).items;
    assert_eq!(p[0].status, mcp::ProposalStatus::Approved);
    // The approved Session counts as launched by the bot.
    assert!(e
        .store
        .state(&bot.id)
        .launched_sessions
        .contains(&S_OWN.to_string()));
    // Rejected: no action. And the same pending proposal is not duplicated.
    call(
        &srv,
        "cortex_send_to_chat",
        json!({ "projectID": A, "text": "ciao" }),
    );
    call(
        &srv,
        "cortex_send_to_chat",
        json!({ "projectID": A, "text": "ciao" }),
    );
    let pending: Vec<_> = mcp::proposals(&e.store.dir(&bot.id).unwrap())
        .items
        .into_iter()
        .filter(|p| p.status == mcp::ProposalStatus::Pending)
        .collect();
    assert_eq!(pending.len(), 1);
    let att = e
        .hub
        .attentions
        .list()
        .into_iter()
        .find(|a| a.kind == AttentionKind::BotProposal)
        .unwrap();
    e.service
        .on_attention(&att, AttentionAction::Reject)
        .unwrap();
    assert_eq!(e.host.calls().len(), 1);
    // Project removed before approval: fails, no action.
    call(
        &srv,
        "cortex_open_terminal",
        json!({ "projectID": A, "program": "shell" }),
    );
    e.service.set_enabled(&bot.id, A, false).unwrap();
    let att = e
        .hub
        .attentions
        .list()
        .into_iter()
        .find(|a| a.kind == AttentionKind::BotProposal)
        .unwrap();
    e.service
        .on_attention(&att, AttentionAction::Approve)
        .unwrap();
    assert_eq!(e.host.calls().len(), 1);
}

#[test]
fn jsonrpc_initialize_list_and_errors() {
    let e = env();
    let bot = e.bot("Rpc", PermissionMode::Ask, &[]);
    let srv = e.server(&bot);
    let init: Value = serde_json::from_str(&srv.handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#).unwrap()).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(init["result"]["serverInfo"]["name"], "cortex");
    assert!(srv
        .handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
        .is_none());
    let list: Value = serde_json::from_str(
        &srv.handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#)
            .unwrap(),
    )
    .unwrap();
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for n in [
        "cortex_list_projects",
        "cortex_project_status",
        "cortex_read_chat",
        "cortex_read_session_diff",
        "cortex_start_session",
        "cortex_open_terminal",
        "cortex_send_to_chat",
        "cortex_propose",
        "cortex_handoff",
        "cortex_task_reply",
        "cortex_remember",
    ] {
        assert!(names.contains(&n), "manca {n}");
    }
    let unknown: Value = serde_json::from_str(
        &srv.handle_line(r#"{"jsonrpc":"2.0","id":3,"method":"resources/list"}"#)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(unknown["error"]["code"], -32601);
    let bad: Value = serde_json::from_str(&srv.handle_line("{rotto").unwrap()).unwrap();
    assert_eq!(bad["error"]["code"], -32700);
    // Paused bot: no action.
    e.store.modify(&bot.id, |c| c.paused = true).unwrap();
    let (_, err) = call(&srv, "cortex_list_projects", json!({}));
    assert!(err);
}

/* ---------- 2. The bot's turn with the fake CLI ---------- */

fn mcp_requests(lines: &[Value]) -> String {
    lines.iter().map(|l| format!("{l}\n")).collect()
}

#[test]
fn bot_turn_arguments_cwd_mcp_and_read_only() {
    let e = env();
    let bot = e.bot("Tester", PermissionMode::Ask, &[A]);
    let dir = e.store.dir(&bot.id).unwrap();
    std::fs::write(
        dir.join("istruzioni/controlli.md"),
        "Controlla sempre i titoli.",
    )
    .unwrap();
    std::fs::write(
        &e.mcp_in,
        mcp_requests(&[
            json!({ "jsonrpc": "2.0", "id": 10, "method": "tools/call", "params": { "name": "cortex_list_projects", "arguments": {} } }),
            json!({ "jsonrpc": "2.0", "id": 11, "method": "tools/call", "params": { "name": "cortex_propose", "arguments": { "projectID": A, "action": "aggiorna il README", "motivo": "è vecchio" } } }),
            json!({ "jsonrpc": "2.0", "id": 12, "method": "tools/call", "params": { "name": "cortex_start_session", "arguments": { "projectID": B, "prompt": "x" } } }),
            json!({ "jsonrpc": "2.0", "id": 13, "method": "tools/call", "params": { "name": "cortex_remember", "arguments": { "testo": "Su alfa i test sono lenti." } } }),
        ]),
    )
    .unwrap();
    let out = e
        .runner
        .request(RunRequest {
            bot_id: bot.id.clone(),
            trigger: Trigger::Manual,
            prompt: "Fai un giro".into(),
        })
        .unwrap();
    assert!(matches!(out, RequestOutcome::Started { .. }));
    e.wait_idle(&bot.id);

    let calls = e.calls();
    assert_eq!(calls.len(), 1);
    let (args, cwd) = &calls[0];
    // cwd = the bot's folder.
    assert_eq!(
        Path::new(cwd).canonicalize().unwrap(),
        dir.canonicalize().unwrap()
    );
    assert_eq!(arg_after(args, "-p").as_deref(), Some("Fai un giro"));
    assert_eq!(
        arg_after(args, "--output-format").as_deref(),
        Some("stream-json")
    );
    assert_eq!(
        arg_after(args, "--permission-mode").as_deref(),
        Some("default")
    );
    assert_eq!(
        arg_after(args, "--setting-sources").as_deref(),
        Some("user")
    );
    assert!(args.contains(&"--strict-mcp-config".to_string()));
    // Read only: only Read Glob Grep and the cortex_*, no Bash/Edit/Write.
    assert_eq!(
        arg_after(args, "--tools").as_deref(),
        Some("Read,Glob,Grep")
    );
    assert_eq!(
        arg_after(args, "--allowedTools").as_deref(),
        Some("Read Glob Grep mcp__cortex")
    );
    let dis = arg_after(args, "--disallowedTools").unwrap();
    for t in ["Bash", "Edit", "Write"] {
        assert!(dis.split(' ').any(|x| x == t), "{t} non vietato: {dis}");
    }
    assert!(!args
        .iter()
        .any(|a| a.contains("bypassPermissions") || a == "--dangerously-skip-permissions"));
    // Only the enabled project, read only.
    let add: Vec<&String> = args
        .iter()
        .enumerate()
        .filter(|(i, _)| *i > 0 && args[i - 1] == "--add-dir")
        .map(|(_, a)| a)
        .collect();
    assert_eq!(add.len(), 1);
    assert!(add[0].ends_with("/alfa"));
    // System prompt: SOUL, MEMORY, instructions, state.
    let sys = arg_after(args, "--append-system-prompt").unwrap();
    assert!(
        sys.contains("# Tester")
            && sys.contains("# MEMORY.md")
            && sys.contains("Controlla sempre i titoli.")
    );
    assert!(
        sys.contains("alfa (id")
            && sys.contains("enabled")
            && sys.contains("beta (id")
            && sys.contains("not enabled")
    );
    assert!(sys.contains("Permission mode: Ask"));
    // MCP configuration: Cortex's relay, with the turn's socket; all gone when the turn ends.
    let cfg_path = arg_after(args, "--mcp-config").unwrap();
    assert!(
        !Path::new(&cfg_path).exists(),
        "la configurazione del turno resta su disco"
    );
    let run = e.data.join(".run");
    assert_eq!(
        std::fs::read_dir(&run).unwrap().count(),
        0,
        "socket o configurazione rimasti"
    );

    // The fake really talked to the server: answers, refusal, proposal, memory.
    let out = std::fs::read_to_string(&e.mcp_out).unwrap();
    let resp: Vec<Value> = out
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let by_id = |id: i64| {
        resp.iter()
            .find(|r| r["id"] == id)
            .cloned()
            .unwrap_or_else(|| panic!("manca la risposta {id}: {out}"))
    };
    assert_eq!(by_id(0)["result"]["serverInfo"]["name"], "cortex");
    assert!(by_id(1)["result"]["tools"].as_array().unwrap().len() >= 11);
    assert_eq!(by_id(11)["result"]["isError"], false);
    assert_eq!(by_id(12)["result"]["isError"], true);
    assert!(by_id(12)["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .starts_with("Refused"));
    let open = e.hub.attentions.list();
    assert!(open
        .iter()
        .any(|a| a.kind == AttentionKind::BotProposal && a.bot_id.as_deref() == Some(&bot.id)));
    assert!(open
        .iter()
        .any(|a| a.kind == AttentionKind::MemoryPending && a.source.id == bot.id));
    // Log of the run.
    let logs = e.store.logs(&bot.id);
    assert_eq!(logs.len(), 1);
    let text = std::fs::read_to_string(dir.join(&logs[0])).unwrap();
    assert!(
        text.contains("Outcome: completed")
            && text.contains("cortex_propose")
            && text.contains("Ho parlato con Cortex"),
        "{text}"
    );
    // Counts in the budget and marks the last run.
    let st = e.store.state(&bot.id);
    assert_eq!(st.runs.values().sum::<u32>(), 1);
    assert!(st.last_run_at.is_some());
    assert!(e.hub.running.list().is_empty());
}

#[test]
fn relay_without_the_right_token_does_not_answer() {
    let e = env();
    let bot = e.bot("Chiuso", PermissionMode::Ask, &[]);
    let server = Arc::new(e.server(&bot));
    let ts = mcp::TurnServer::start(&e.data.join(".run"), &relay(), server).unwrap();
    let run = |token: &str| {
        use std::io::Write;
        let mut child = std::process::Command::new(relay())
            .args([mcp::RELAY_FLAG, &ts.socket.to_string_lossy()])
            .env(mcp::TOKEN_ENV, token)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n")
            .unwrap();
        String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
    };
    assert!(run("sbagliato").is_empty());
    assert!(run(&ts.token).contains("\"result\""));
    let sock = ts.socket.clone();
    drop(ts);
    assert!(!sock.exists());
}

#[test]
fn unverified_platforms_do_not_run() {
    let e = env();
    let mut d = draft("Codice");
    // T22a, T22b: Codex and Qwen Code run now (probe); Grok is still unverified.
    d.agent.provider = Provider::Grok;
    let bot = e.store.create(d).unwrap().1;
    let err = e
        .runner
        .request(RunRequest {
            bot_id: bot.id.clone(),
            trigger: Trigger::Manual,
            prompt: "x".into(),
        })
        .unwrap_err();
    assert!(matches!(err, CortexError::NotAvailable(_)));
    assert!(e.calls().is_empty());
    // Unsupported mode: it goes down, never up, and says so.
    let mut c = bot.clone();
    c.permission_mode = PermissionMode::FullAccess;
    let (saved, notice) = e.store.update(&bot.id, c).unwrap();
    assert_eq!(saved.permission_mode, PermissionMode::Ask);
    assert!(notice.unwrap().contains("Grok"));
    assert!(capability(Provider::Claude).supports(PermissionMode::ApproveForMe));
    assert_eq!(
        capability(Provider::Grok).clamp(PermissionMode::ApproveForMe),
        PermissionMode::Ask
    );
}

/* ---------- Chat col bot ---------- */

/// When the chat says «finished» the bot is already free: whoever writes the next message at once
/// does not find «already working» (the slot was freed after `Finished`, and under load it showed).
#[test]
fn bot_chat_free_when_the_turn_ends() {
    use cortex_tauri_lib::chat::store::{ChatEvent, EventSink};
    let e = env_with("ok");
    let bot = e.bot("Svelto", PermissionMode::Ask, &[A]);
    let dir = e.store.dir(&bot.id).unwrap();
    let place = cortex_tauri_lib::chat::store::ProjectRef {
        id: bot.id.clone(),
        root_path: dir.to_string_lossy().into_owned(),
    };
    let chats = Arc::clone(&e.service.chats);
    let s = chats.create(&place, Default::default()).unwrap();
    let c = Collector::new();
    let busy_at_finish: Arc<Mutex<Option<bool>>> = Arc::default();
    let (inner, runner, id, seen) = (
        c.sink(),
        Arc::clone(&e.runner),
        bot.id.clone(),
        Arc::clone(&busy_at_finish),
    );
    let sink: EventSink = Arc::new(move |ev| {
        if matches!(ev, ChatEvent::Finished { .. }) {
            *seen.lock().unwrap() = Some(runner.is_active(&id));
        }
        inner(ev)
    });
    chats.send(&place, &s.id, "ciao", sink).unwrap();
    c.wait_finished(Duration::from_secs(20));
    assert_eq!(*busy_at_finish.lock().unwrap(), Some(false));
    // The turn's log is already written.
    assert_eq!(e.store.logs(&bot.id).len(), 1);
}

/// I25: a background run (here «Run now», the same slot as a schedule) does not lock the bot's chat:
/// the chat answers while the run still works, and the run keeps going after the chat's turn.
#[test]
fn bot_chat_answers_while_a_background_run_works() {
    let e = env_with("ok");
    let bot = e.bot("Indaffarato", PermissionMode::Ask, &[A]);
    let dir = e.store.dir(&bot.id).unwrap();
    let place = cortex_tauri_lib::chat::store::ProjectRef {
        id: bot.id.clone(),
        root_path: dir.to_string_lossy().into_owned(),
    };
    let out = e
        .runner
        .request(RunRequest {
            bot_id: bot.id.clone(),
            trigger: Trigger::Manual,
            prompt: "Lungo giro [scenario:silence]".into(),
        })
        .unwrap();
    assert!(matches!(out, RequestOutcome::Started { .. }));
    assert!(e.runner.is_active(&bot.id));

    let chats = Arc::clone(&e.service.chats);
    let s = chats.create(&place, Default::default()).unwrap();
    let c = Collector::new();
    chats.send(&place, &s.id, "ciao", c.sink()).unwrap();
    c.wait_finished(Duration::from_secs(20));
    let reply = chats.open(&bot.id, &s.id).unwrap();
    let last = reply.messages.last().unwrap();
    assert!(
        !last.text.contains("already working"),
        "the chat was locked by the background run: {}",
        last.text
    );
    assert!(last.text.starts_with("Ciao da"), "{}", last.text);
    // The background run is still there; the chat's end did not free its slot.
    assert!(e.runner.is_active(&bot.id));
    assert!(e.runner.active_chats(&bot.id).is_empty());
    // «Running» still lists it (and Stop there stops it): the chat's turn had its own entry, which
    // went away with the turn and did not take the run's away.
    use cortex_tauri_lib::running::RunningKind;
    let listed = e.hub.running.list();
    assert!(
        listed
            .iter()
            .any(|r| r.kind == RunningKind::Bot && r.source_id.eq_ignore_ascii_case(&bot.id)),
        "the background run left «Running»: {listed:?}"
    );
    assert!(!listed.iter().any(|r| r.kind == RunningKind::ChatTurn));
    let chat_turn = e
        .hub
        .running
        .recent()
        .into_iter()
        .find(|f| f.item.kind == RunningKind::ChatTurn)
        .expect("the chat's turn among the recent ones");
    assert_eq!(chat_turn.item.source_id, s.id);
    assert!(chat_turn
        .item
        .bot_id
        .as_deref()
        .is_some_and(|b| b.eq_ignore_ascii_case(&bot.id)));

    e.service.stop_bot(&bot.id);
    e.wait_idle(&bot.id);
}

#[test]
fn bot_chat_in_its_folder_with_resume() {
    let e = env_with("ok");
    let bot = e.bot("Chiacchierone", PermissionMode::Ask, &[A]);
    let dir = e.store.dir(&bot.id).unwrap();
    let place = cortex_tauri_lib::chat::store::ProjectRef {
        id: bot.id.clone(),
        root_path: dir.to_string_lossy().into_owned(),
    };
    let chats = Arc::clone(&e.service.chats);
    let s = chats.create(&place, Default::default()).unwrap();
    let c1 = Collector::new();
    chats.send(&place, &s.id, "ciao bot", c1.sink()).unwrap();
    c1.wait_finished(Duration::from_secs(20));
    assert!(dir.join("chats").join(format!("{}.json", s.id)).is_file());
    assert!(dir.join("chats/index.json").is_file());
    assert!(
        !e.data.join("conversations").exists(),
        "le chat del bot non vanno fra quelle dei progetti"
    );
    let c2 = Collector::new();
    chats.send(&place, &s.id, "e ancora", c2.sink()).unwrap();
    c2.wait_finished(Duration::from_secs(20));
    let calls = e.calls();
    assert_eq!(calls.len(), 2);
    assert!(arg_after(&calls[0].0, "--session-id").is_some());
    assert_eq!(
        arg_after(&calls[1].0, "--resume"),
        arg_after(&calls[0].0, "--session-id")
    );
    assert!(arg_after(&calls[0].0, "--mcp-config").is_some());
    assert_eq!(
        arg_after(&calls[0].0, "--tools").as_deref(),
        Some("Read,Glob,Grep")
    );
    assert!(arg_after(&calls[0].0, "--append-system-prompt")
        .unwrap()
        .contains("# Chiacchierone"));
    assert_eq!(
        Path::new(&calls[0].1).canonicalize().unwrap(),
        dir.canonicalize().unwrap()
    );
    assert!(eventually(Duration::from_secs(5), || e
        .store
        .logs(&bot.id)
        .len()
        == 2));
    // The log is written a moment before freeing the slot.
    assert!(eventually(Duration::from_secs(5), || !e
        .runner
        .is_active(&bot.id)));
    // Chats do not count in the automatic runs' budget.
    assert_eq!(e.store.state(&bot.id).runs.values().sum::<u32>(), 0);
    // «chat» trigger off: the turn does not start and says so.
    e.store
        .modify(&bot.id, |c| c.triggers.chat = false)
        .unwrap();
    let c3 = Collector::new();
    chats.send(&place, &s.id, "ci sei?", c3.sink()).unwrap();
    c3.wait_finished(Duration::from_secs(10));
    assert_eq!(e.calls().len(), 2);
}

/* ---------- 3. Memory, SOUL, duplicate/archive/delete ---------- */

#[test]
fn memory_proposes_and_i_approve() {
    let e = env();
    let bot = e.bot("Memore", PermissionMode::Ask, &[]);
    assert_eq!(
        bot.memory_mode,
        MemoryMode::Propose,
        "default «propone e approvo io»"
    );
    let dir = e.store.dir(&bot.id).unwrap();
    let before = std::fs::read_to_string(dir.join("MEMORY.md")).unwrap();
    assert!(matches!(
        memory::remember(&e.store, &e.hub, &bot, "Prima cosa").unwrap(),
        memory::RememberOutcome::Pending { .. }
    ));
    assert!(matches!(
        memory::remember(&e.store, &e.hub, &bot, "Seconda cosa").unwrap(),
        memory::RememberOutcome::Pending { .. }
    ));
    assert_eq!(
        memory::remember(&e.store, &e.hub, &bot, "Prima   cosa").unwrap(),
        memory::RememberOutcome::Duplicate
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("MEMORY.md")).unwrap(),
        before,
        "in attesa: MEMORY.md non cambia"
    );
    let att = e
        .hub
        .attentions
        .open_for(SourceType::Memory, &bot.id)
        .unwrap();
    assert_eq!(att.kind, AttentionKind::MemoryPending);
    assert!(att.title.contains("2 things"));
    // One by one: approve the first, discard the second.
    let v = memory::view(&dir);
    memory::approve(&e.store, &e.hub, &bot, Some(&v.pending[0].id)).unwrap();
    assert!(e
        .hub
        .attentions
        .open_for(SourceType::Memory, &bot.id)
        .unwrap()
        .title
        .contains("one thing"));
    memory::reject(&e.store, &e.hub, &bot, Some(&v.pending[1].id)).unwrap();
    let text = std::fs::read_to_string(dir.join("MEMORY.md")).unwrap();
    assert!(text.contains("· Prima cosa") && !text.contains("Seconda cosa"));
    assert!(
        e.hub
            .attentions
            .open_for(SourceType::Memory, &bot.id)
            .is_none(),
        "niente in attesa: Attenzione chiusa"
    );
    // From the Attention: Approve = all.
    memory::remember(&e.store, &e.hub, &bot, "Terza").unwrap();
    memory::remember(&e.store, &e.hub, &bot, "Quarta").unwrap();
    let att = e
        .hub
        .attentions
        .open_for(SourceType::Memory, &bot.id)
        .unwrap();
    e.service
        .on_attention(&att, AttentionAction::Approve)
        .unwrap();
    let text = std::fs::read_to_string(dir.join("MEMORY.md")).unwrap();
    assert!(text.contains("· Terza") && text.contains("· Quarta"));
    assert!(memory::view(&dir).pending.is_empty());
}

#[test]
fn memory_writes_by_itself_with_undo_and_compaction() {
    let e = env();
    let mut bot = e.bot("Autonomo", PermissionMode::Ask, &[]);
    bot = e
        .store
        .modify(&bot.id, |c| c.memory_mode = MemoryMode::Auto)
        .unwrap();
    let dir = e.store.dir(&bot.id).unwrap();
    let out = memory::remember(&e.store, &e.hub, &bot, "Il venerdì niente Sessioni").unwrap();
    let memory::RememberOutcome::Written { id } = out else {
        panic!("{out:?}")
    };
    assert!(std::fs::read_to_string(dir.join("MEMORY.md"))
        .unwrap()
        .contains("· Il venerdì niente Sessioni"));
    assert!(e
        .hub
        .attentions
        .open_for(SourceType::Memory, &bot.id)
        .is_none());
    memory::undo(&e.store, &bot, &id).unwrap();
    assert!(!std::fs::read_to_string(dir.join("MEMORY.md"))
        .unwrap()
        .contains("venerdì"));
    assert!(memory::view(&dir).recent.is_empty());
    // Beyond 20 KB: an Attention proposing to compact; the file is not touched.
    let big = "x".repeat(21 * 1024);
    memory::write(&e.store, &e.hub, &bot, &big).unwrap();
    let src = format!("{}:compatta", bot.id);
    assert!(e
        .hub
        .attentions
        .open_for(SourceType::Memory, &src)
        .is_some());
    assert_eq!(std::fs::read_to_string(dir.join("MEMORY.md")).unwrap(), big);
    memory::write(&e.store, &e.hub, &bot, "corta").unwrap();
    assert!(e
        .hub
        .attentions
        .open_for(SourceType::Memory, &src)
        .is_none());
}

#[test]
fn soul_history_restore_and_proposal_from_the_chat() {
    let e = env();
    let bot = e.bot("Anima", PermissionMode::Ask, &[]);
    let dir = e.store.dir(&bot.id).unwrap();
    let v0 = std::fs::read_to_string(dir.join("SOUL.md")).unwrap();
    assert!(v0.starts_with("# Anima\n"));
    soul::write(&e.store, &dir, "# Anima\n\nVersione due.\n").unwrap();
    soul::write(&e.store, &dir, "# Anima\n\nVersione tre.\n").unwrap();
    let h = soul::history(&dir);
    assert_eq!(h.iter().map(|v| v.n).collect::<Vec<_>>(), vec![2, 1]);
    assert_eq!(soul::read_version(&dir, 1).unwrap(), v0);
    // Restore the first: the third goes into the history, no version is lost.
    soul::restore(&e.store, &dir, 1).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("SOUL.md")).unwrap(), v0);
    assert_eq!(soul::history(&dir).len(), 3);
    assert_eq!(
        soul::read_version(&dir, 3).unwrap(),
        "# Anima\n\nVersione tre.\n"
    );
    // A snapshot equal to the last is not repeated.
    assert_eq!(soul::snapshot(&e.store, &dir).unwrap(), Some(4));
    assert_eq!(soul::snapshot(&e.store, &dir).unwrap(), None);
    // «From now on …» → proposal with diff; Apply → rule in SOUL.md, version in the history.
    assert_eq!(
        soul::rule_from("Ciao! D'ora in poi scrivi più corto."),
        Some("Scrivi più corto.".into())
    );
    assert_eq!(
        soul::rule_from("rispondi in inglese d'ora in poi"),
        Some("Rispondi in inglese.".into())
    );
    assert_eq!(soul::rule_from("ciao come stai"), None);
    let p = soul::propose_from_message(
        &e.store,
        &dir,
        "d'ora in poi, per favore, cita sempre il file",
    )
    .unwrap()
    .unwrap();
    assert_eq!(p.rule, "Cita sempre il file.");
    assert!(p
        .diff
        .iter()
        .any(|d| d.kind == soul::DiffKind::Del && d.text == store::RULES_EMPTY));
    assert!(p
        .diff
        .iter()
        .any(|d| d.kind == soul::DiffKind::Add && d.text == "- Cita sempre il file."));
    let before = std::fs::read_to_string(dir.join("SOUL.md")).unwrap();
    let next = soul::apply_proposal(&e.store, &dir).unwrap();
    assert!(next.contains("- Cita sempre il file.") && !next.contains(store::RULES_EMPTY));
    // The previous version stays in the history (it was already there: no duplicate).
    assert_eq!(
        soul::read_version(&dir, soul::history(&dir)[0].n).unwrap(),
        before
    );
    assert!(soul::proposal(&dir).is_none());
    // Review N3: «@cortex …» in the bot's chat is for Cortex: no proposal to edit SOUL.md.
    for text in [
        "@cortex from now on pin the weekly note",
        "@Cortex: d'ora in poi apri sempre il piano",
    ] {
        assert!(soul::propose_from_chat_message(&e.store, &dir, text)
            .unwrap()
            .is_none());
        assert!(soul::proposal(&dir).is_none(), "{text}");
    }
    // The same words without the mention: the bot's.
    assert!(
        soul::propose_from_chat_message(&e.store, &dir, "from now on pin the weekly note")
            .unwrap()
            .is_some()
    );
    soul::discard_proposal(&e.store, &dir).unwrap();
    // Second rule: appended to the rules.
    soul::propose_from_message(&e.store, &dir, "da ora in poi niente emoji").unwrap();
    let next = soul::apply_proposal(&e.store, &dir).unwrap();
    let i1 = next.find("- Cita sempre il file.").unwrap();
    let i2 = next.find("- Niente emoji.").unwrap();
    assert!(i2 > i1);
}

#[test]
fn duplicate_archive_delete_to_trash() {
    let e = env();
    let bot = e.bot("Originale", PermissionMode::AcceptEdits, &[A]);
    let dir = e.store.dir(&bot.id).unwrap();
    memory::write(&e.store, &e.hub, &bot, "# Memoria\n\n- segreto di lavoro\n").unwrap();
    e.store
        .write_log(&bot.id, "R1", "2026-12-07", "giro")
        .unwrap();
    std::fs::write(dir.join("chats/x.json"), "{}").unwrap();
    std::fs::write(dir.join("istruzioni/passi.md"), "passi").unwrap();
    let copy = e.service.duplicate(&bot.id).unwrap();
    assert_eq!(copy.slug, "originale-copia");
    assert_ne!(copy.config.id, bot.id);
    assert_eq!(copy.config.name, "Originale (copy)");
    assert_eq!(copy.config.permission_mode, PermissionMode::AcceptEdits);
    let cdir = PathBuf::from(&copy.path);
    assert!(
        !std::fs::read_to_string(cdir.join("MEMORY.md"))
            .unwrap()
            .contains("segreto"),
        "senza memoria"
    );
    assert_eq!(
        std::fs::read_dir(cdir.join("registro")).unwrap().count(),
        0,
        "senza registro"
    );
    assert_eq!(
        std::fs::read_dir(cdir.join("chats")).unwrap().count(),
        0,
        "senza chat"
    );
    assert!(cdir.join("istruzioni/passi.md").is_file());
    assert_eq!(
        std::fs::read_to_string(cdir.join("SOUL.md")).unwrap(),
        std::fs::read_to_string(dir.join("SOUL.md")).unwrap()
    );
    assert_eq!(
        e.service.duplicate(&bot.id).unwrap().slug,
        "originale-copia-2"
    );
    // Archive and restore.
    let v = e
        .service
        .set_flags(&bot.id, Some(true), None, None)
        .unwrap();
    assert!(v.config.pinned);
    let v = e
        .service
        .set_flags(&bot.id, None, None, Some(true))
        .unwrap();
    assert!(v.config.archived && !v.config.pinned);
    assert!(e
        .runner
        .request(RunRequest {
            bot_id: bot.id.clone(),
            trigger: Trigger::Manual,
            prompt: "x".into()
        })
        .is_err());
    let v = e
        .service
        .set_flags(&bot.id, None, None, Some(false))
        .unwrap();
    assert!(!v.config.archived);
    // Delete: to the Trash (fake, in /tmp), never deleted; its Attentions close.
    memory::remember(&e.store, &e.hub, &bot, "da chiudere").unwrap();
    let target = PathBuf::from(e.service.delete(&bot.id).unwrap());
    assert!(target.starts_with(&e.trash));
    assert!(!dir.exists());
    assert!(
        target.join("bot.json").is_file() && target.join("registro/2026-12-07-R1.md").is_file()
    );
    assert!(e
        .hub
        .attentions
        .list()
        .iter()
        .all(|a| a.bot_id.as_deref() != Some(&bot.id)));
    assert!(e.store.get(&bot.id).is_err());
}

#[test]
fn bot_json_format_and_validation() {
    let e = env();
    let bot = e.bot("Formato", PermissionMode::Ask, &[A]);
    let dir = e.store.dir(&bot.id).unwrap();
    let raw = std::fs::read_to_string(dir.join("bot.json")).unwrap();
    assert!(raw.starts_with("{\n  \"agent\" : {"), "{raw}");
    assert!(
        raw.contains("\"memoryMode\" : \"propose\"")
            && raw.contains("\"disturb\" : \"all\"")
            && raw.contains("\"dailyBudget\" : {")
    );
    assert!(raw.contains("\"triggers\" : {") && raw.contains("\"permissionMode\" : \"ask\""));
    assert!(!raw.ends_with('\n'));
    let back: BotConfig = serde_json::from_str(&raw).unwrap();
    assert_eq!(back, bot);
    // Raw file: valid yes, different id or broken cron no.
    let edited = raw.replace("\"Formato\"", "\"Formato 2\"");
    assert_eq!(
        e.store.write_raw(&bot.id, &edited).unwrap().name,
        "Formato 2"
    );
    let other = raw.replace(&bot.id, "11111111-1111-4111-8111-111111111111");
    assert!(e.store.write_raw(&bot.id, &other).is_err());
    let mut c = bot.clone();
    c.triggers.schedules.push(Schedule {
        id: "S".into(),
        cron: "61 * * * *".into(),
        prompt: "x".into(),
        enabled: true,
    });
    assert!(e.store.update(&bot.id, c).is_err());
    let mut c = bot.clone();
    c.name = "  ".into();
    assert!(e.store.update(&bot.id, c).is_err());
    // An unreadable bot.json goes to a backup next to it, the others stay.
    let broken = e.store.root.join("rotto");
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::write(broken.join("bot.json"), "{ rotto").unwrap();
    let list = e.store.list();
    assert_eq!(list.len(), 1);
    assert!(std::fs::read_dir(&broken).unwrap().any(|f| f
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with("bot.corrupt-")));
    assert!(!e.store.warnings().is_empty());
}

/* ---------- 4. Schedules with a fake clock, budget and queue ---------- */

#[test]
fn cron_prossima_scadenza() {
    let c = Cron::parse("0 9 * * 1-5").unwrap();
    // Saturday 5/12/2026 → Monday 7/12 at 9.
    assert_eq!(
        c.next_after(at(2026, 12, 5, 12, 0), &Utc),
        Some(at(2026, 12, 7, 9, 0))
    );
    assert_eq!(
        c.next_after(at(2026, 12, 7, 9, 0), &Utc),
        Some(at(2026, 12, 8, 9, 0))
    );
    let c = Cron::parse("*/15 * * * *").unwrap();
    assert_eq!(
        c.next_after(at(2026, 12, 7, 10, 7), &Utc),
        Some(at(2026, 12, 7, 10, 15))
    );
    // End of month: the 31st skips the months without one.
    let c = Cron::parse("0 0 31 * *").unwrap();
    assert_eq!(
        c.next_after(at(2026, 11, 1, 0, 0), &Utc),
        Some(at(2026, 12, 31, 0, 0))
    );
    // Day of the month or of the week (like cron): the 1st or on Sunday.
    let c = Cron::parse("0 8 1 * 0").unwrap();
    assert_eq!(
        c.next_after(at(2026, 12, 2, 0, 0), &Utc),
        Some(at(2026, 12, 6, 8, 0))
    );
    assert_eq!(
        Cron::parse("0 8 * * 7").unwrap(),
        Cron::parse("0 8 * * 0").unwrap()
    );
    for bad in [
        "",
        "* * * *",
        "60 * * * *",
        "* 24 * * *",
        "* * 0 * *",
        "*/0 * * * *",
        "a * * * *",
    ] {
        assert!(Cron::parse(bad).is_err(), "{bad}");
    }
    // A time zone with the skipped DST hour (2:30 does not exist): go to the first valid time after.
    let fixed = chrono::FixedOffset::east_opt(3600).unwrap();
    assert_eq!(
        Cron::parse("30 2 * * *")
            .unwrap()
            .next_after(at(2026, 12, 7, 0, 0), &fixed),
        Some(at(2026, 12, 7, 1, 30))
    );
}

#[test]
fn missed_deadlines_start_once() {
    let slot = schedule::Slot {
        bot_id: "B".into(),
        schedule_id: "S".into(),
        cron: "0 * * * *".into(),
        since: at(2026, 12, 7, 8, 30),
    };
    // From 8:30 to 13:10 five were missed: only one starts, the next is at 14.
    let (fire, next) = schedule::due(std::slice::from_ref(&slot), at(2026, 12, 7, 13, 10), &Utc);
    assert_eq!(fire.len(), 1);
    assert_eq!(next, Some(at(2026, 12, 7, 14, 0)));
    let (fire, next) = schedule::due(&[slot], at(2026, 12, 7, 8, 40), &Utc);
    assert!(fire.is_empty());
    assert_eq!(next, Some(at(2026, 12, 7, 9, 0)));
    // The timer sleeps until the deadline, at most 15 minutes (the Mac's sleep does not count).
    assert_eq!(
        schedule::sleep_for(at(2026, 12, 7, 8, 59), Some(at(2026, 12, 7, 9, 0))),
        Duration::from_secs(60)
    );
    assert_eq!(
        schedule::sleep_for(at(2026, 12, 7, 8, 0), Some(at(2026, 12, 7, 9, 0))),
        schedule::MAX_SLEEP
    );
}

#[test]
fn schedules_with_fake_clock_and_global_pause() {
    let e = env_with("ok");
    let mut d = draft("Mattiniero");
    d.triggers.schedules = vec![Schedule {
        id: "AB000000-0000-4000-8000-000000000001".into(),
        cron: "0 9 * * *".into(),
        prompt: "Buongiorno".into(),
        enabled: true,
    }];
    let bot = e.store.create(d).unwrap().1;
    // First look at 10: the schedule is recorded «from now», nothing starts for the past.
    e.set_clock(at(2026, 12, 7, 10, 0));
    let next = e.service.scheduler.tick(at(2026, 12, 7, 10, 0), &Utc);
    assert_eq!(next, Some(at(2026, 12, 8, 9, 0)));
    assert!(e.calls().is_empty());
    // The app stays closed two days: on wake-up it starts only once.
    e.set_clock(at(2026, 12, 10, 7, 0));
    e.service.scheduler.tick(at(2026, 12, 10, 7, 0), &Utc);
    e.wait_idle(&bot.id);
    assert_eq!(e.calls().len(), 1);
    assert_eq!(
        arg_after(&e.calls()[0].0, "-p").as_deref(),
        Some("Buongiorno")
    );
    e.service.scheduler.tick(at(2026, 12, 10, 7, 1), &Utc);
    assert_eq!(e.calls().len(), 1);
    let log = std::fs::read_to_string(
        e.store
            .dir(&bot.id)
            .unwrap()
            .join(&e.store.logs(&bot.id)[0]),
    )
    .unwrap();
    assert!(log.contains("scheduled run"));
    // Global pause and paused bot: nothing starts.
    e.store.set_paused_all(true).unwrap();
    assert_eq!(
        e.service.scheduler.tick(at(2026, 12, 11, 9, 30), &Utc),
        None
    );
    e.store.set_paused_all(false).unwrap();
    e.store.modify(&bot.id, |c| c.paused = true).unwrap();
    e.service.scheduler.tick(at(2026, 12, 12, 9, 30), &Utc);
    assert_eq!(e.calls().len(), 1);
}

#[test]
fn budget_giornaliero() {
    let e = env_with("ok");
    let bot = e.bot("Parsimonioso", PermissionMode::Ask, &[]);
    e.store
        .modify(&bot.id, |c| c.daily_budget.runs = 2)
        .unwrap();
    for _ in 0..2 {
        e.runner
            .request(RunRequest {
                bot_id: bot.id.clone(),
                trigger: Trigger::Manual,
                prompt: "giro".into(),
            })
            .unwrap();
        e.wait_idle(&bot.id);
    }
    let err = e
        .runner
        .request(RunRequest {
            bot_id: bot.id.clone(),
            trigger: Trigger::Manual,
            prompt: "giro".into(),
        })
        .unwrap_err();
    assert!(err.message().contains("Daily budget used up"));
    assert_eq!(e.calls().len(), 2);
    let att = e
        .hub
        .attentions
        .list()
        .into_iter()
        .find(|a| a.kind == AttentionKind::BotFailed)
        .unwrap();
    assert_eq!(att.bot_id.as_deref(), Some(bot.id.as_str()));
    // The next day it starts again.
    e.set_clock(at(2026, 12, 8, 10, 0));
    assert!(e
        .runner
        .request(RunRequest {
            bot_id: bot.id.clone(),
            trigger: Trigger::Manual,
            prompt: "giro".into()
        })
        .is_ok());
    e.wait_idle(&bot.id);
}

#[test]
fn queue_per_project_and_one_turn_per_bot() {
    let e = env_with("silence");
    let b1 = e.bot("Uno", PermissionMode::Ask, &[A]);
    let b2 = e.bot("Due", PermissionMode::Ask, &[A]);
    let b3 = e.bot("Tre", PermissionMode::Ask, &[B]);
    e.store.set_max_concurrent(A, 1).unwrap();
    let r1 = e
        .runner
        .request(RunRequest {
            bot_id: b1.id.clone(),
            trigger: Trigger::Manual,
            prompt: "a".into(),
        })
        .unwrap();
    assert!(matches!(r1, RequestOutcome::Started { .. }));
    let r2 = e
        .runner
        .request(RunRequest {
            bot_id: b2.id.clone(),
            trigger: Trigger::Manual,
            prompt: "b".into(),
        })
        .unwrap();
    assert_eq!(r2, RequestOutcome::Queued { position: 1 });
    // On another project there is room.
    let r3 = e
        .runner
        .request(RunRequest {
            bot_id: b3.id.clone(),
            trigger: Trigger::Manual,
            prompt: "c".into(),
        })
        .unwrap();
    assert!(matches!(r3, RequestOutcome::Started { .. }));
    let q = e.runner.project_queue(A);
    assert_eq!((q.running, q.max, q.queued), (1, 1, 1));
    // The same schedule is queued only once; the same bot does not start twice.
    let sch = Trigger::Schedule {
        schedule_id: "X".into(),
    };
    assert_eq!(
        e.runner
            .request(RunRequest {
                bot_id: b2.id.clone(),
                trigger: sch.clone(),
                prompt: "s".into()
            })
            .unwrap(),
        RequestOutcome::Queued { position: 2 }
    );
    assert_eq!(
        e.runner
            .request(RunRequest {
                bot_id: b2.id.clone(),
                trigger: sch,
                prompt: "s".into()
            })
            .unwrap(),
        RequestOutcome::AlreadyQueued
    );
    assert!(matches!(
        e.runner
            .request(RunRequest {
                bot_id: b3.id.clone(),
                trigger: Trigger::Manual,
                prompt: "c2".into()
            })
            .unwrap(),
        RequestOutcome::Queued { .. }
    ));
    // «Stop» the first: the second starts on its own from the queue.
    e.runner.stop(&b1.id);
    assert!(eventually(Duration::from_secs(10), || e
        .runner
        .is_active(&b2.id)));
    assert!(eventually(Duration::from_secs(10), || e
        .hub
        .running
        .list()
        .iter()
        .any(|r| r.bot_id.as_deref() == Some(b2.id.as_str()))));
    // Raising the maximum frees the queue.
    e.store.set_max_concurrent(A, 3).unwrap();
    for b in [&b1, &b2, &b3] {
        e.runner.stop(&b.id);
    }
    for b in [&b1, &b2, &b3] {
        e.wait_idle(&b.id);
    }
    assert!(e.store.set_max_concurrent(A, 0).is_err());
}

/* ---------- Tasks between bots ---------- */

#[test]
fn tasks_states_and_anti_cycle_limits() {
    use TaskStatus::*;
    assert!(tasks::can_transition(Queued, Running));
    assert!(
        tasks::can_transition(Running, WaitingUser) && tasks::can_transition(WaitingUser, Running)
    );
    assert!(tasks::can_transition(Running, Done) && tasks::can_transition(Running, Failed));
    assert!(tasks::can_transition(Queued, Cancelled));
    assert!(
        !tasks::can_transition(Done, Running)
            && !tasks::can_transition(Queued, Done)
            && !tasks::can_transition(Running, Cancelled)
    );
    let e = env();
    let a = e.bot("Alice", PermissionMode::Ask, &[]);
    let b = e.bot("Bruno", PermissionMode::Ask, &[]);
    assert!(e
        .tasks
        .create(Party::bot(&a.id), &a.id, "", "a me stesso", None, None)
        .is_err());
    let t1 = e
        .tasks
        .create(Party::bot(&a.id), &b.id, "", "uno", None, None)
        .unwrap();
    let t2 = e
        .tasks
        .create(Party::bot(&b.id), &a.id, "", "due", None, Some(&t1.id))
        .unwrap();
    let t3 = e
        .tasks
        .create(Party::bot(&a.id), &b.id, "", "tre", None, Some(&t2.id))
        .unwrap();
    assert_eq!(t3.depth, 3);
    let err = e
        .tasks
        .create(Party::bot(&b.id), &a.id, "", "quattro", None, Some(&t3.id))
        .unwrap_err();
    assert!(err.message().contains("chained handoffs"));
    assert!(e.tasks.transition(&t1.id, Done, None).is_err());
    let raw =
        std::fs::read_to_string(e.data.join("tasks").join(format!("{}.json", t2.id))).unwrap();
    assert!(raw.contains("\"parentTaskID\" : ") && raw.contains("\"from\" : {"));
}

#[test]
fn task_handoff_recipient_turn_and_return_to_sender() {
    let e = env();
    let a = e.bot("Mittente", PermissionMode::Ask, &[]);
    let b = e.bot("Ricevente", PermissionMode::Ask, &[]);
    e.store
        .modify(&a.id, |c| c.allowed_handoff_to = vec!["Ricevente".into()])
        .unwrap();
    let srv = e.server(&a);
    let (text, err) = call(
        &srv,
        "cortex_handoff",
        json!({ "toBot": "Ricevente", "testo": "Rivedi il diff", "title": "Revisione" }),
    );
    assert!(!err, "{text}");
    let task = e.tasks.sent(&a.id).pop().unwrap();
    // The recipient does a run with the task as the message.
    assert!(eventually(Duration::from_secs(20), || e
        .store
        .logs(&b.id)
        .len()
        == 1));
    e.wait_idle(&b.id);
    let first = e
        .calls()
        .into_iter()
        .find(|(args, _)| {
            arg_after(args, "-p")
                .unwrap_or_default()
                .contains("Rivedi il diff")
        })
        .unwrap();
    assert!(arg_after(&first.0, "-p").unwrap().contains(&task.id));
    // Finished without cortex_task_reply: closed with the run's text, and the sender is notified.
    let done = e.tasks.get(&task.id).unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    assert!(done.result.unwrap().contains("Ho parlato con Cortex"));
    assert!(eventually(Duration::from_secs(20), || e
        .store
        .logs(&a.id)
        .len()
        == 1));
    e.wait_idle(&a.id);
    assert!(e.calls().iter().any(|(args, _)| arg_after(args, "-p")
        .unwrap_or_default()
        .contains("is finished")));
    // Towards a bot not allowed or archived: refused.
    let c = e.bot("Terzo", PermissionMode::Ask, &[]);
    let (text, err) = call(
        &srv,
        "cortex_handoff",
        json!({ "toBot": c.name, "testo": "x" }),
    );
    assert!(err && text.starts_with("Refused"));
    // cortex_task_reply only from the recipient.
    let t = e
        .tasks
        .create(Party::user(), &b.id, "", "per Bruno", None, None)
        .unwrap();
    let (text, err) = call(
        &srv,
        "cortex_task_reply",
        json!({ "taskID": t.id, "esito": "fatto" }),
    );
    assert!(err && text.contains("not yours"));
    let (_, err) = call(
        &e.server(&b),
        "cortex_task_reply",
        json!({ "taskID": t.id, "esito": "fatto" }),
    );
    assert!(!err);
    assert_eq!(e.tasks.get(&t.id).unwrap().status, TaskStatus::Done);
}

/* ---------- 5. Scala a 50 ---------- */

#[test]
fn cinquanta_bot_elenco_veloce() {
    let e = env();
    for i in 0..50 {
        let mut d = draft(&format!("Bot {i:02}"));
        d.group = ["Qualità", "Documentazione", "Ricerca"][i % 3].into();
        let (_, c) = e.store.create(d).unwrap();
        if i % 7 == 0 {
            e.store.modify(&c.id, |c| c.pinned = true).unwrap();
        }
    }
    let t = std::time::Instant::now();
    let load = e.service.list();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(load.bots.len(), 50);
    assert_eq!(load.bots.iter().filter(|b| b.config.pinned).count(), 8);
    assert!(ms < 250.0, "elenco di 50 bot in {ms:.1} ms");
    eprintln!("50 bot elencati in {ms:.1} ms");
}

/* ---------- From the review: regressions ---------- */

#[test]
fn new_chat_with_project_bash_counts_as_main_folder() {
    let e = env();
    let bot = e.bot("Scrittore", PermissionMode::AcceptEdits, &[A]);
    let srv = e.server(&bot);
    // Defaults without Bash: the new chat only reads, «Accept edits» opens it.
    let (text, err) = call(
        &srv,
        "cortex_send_to_chat",
        json!({ "projectID": A, "text": "ciao" }),
    );
    assert!(!err && !text.contains("pendingApproval"), "{text}");
    assert_eq!(e.host.calls().len(), 1);
    // Defaults with Bash: it would write in the main folder, so it is a proposal.
    e.host
        .bash_default
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let (text, _) = call(
        &srv,
        "cortex_send_to_chat",
        json!({ "projectID": A, "text": "scrivi" }),
    );
    assert!(text.contains("\"pendingApproval\""), "{text}");
    assert_eq!(e.host.calls().len(), 1);
    // In «Full access» yes.
    e.store
        .modify(&bot.id, |c| c.permission_mode = PermissionMode::FullAccess)
        .unwrap();
    let (text, _) = call(
        &srv,
        "cortex_send_to_chat",
        json!({ "projectID": A, "text": "scrivi" }),
    );
    assert!(!text.contains("pendingApproval"), "{text}");
    assert_eq!(e.host.calls().len(), 2);
}

#[test]
fn proposal_approved_twice_at_once_runs_once() {
    let e = env();
    let bot = e.bot("Doppio", PermissionMode::Ask, &[A]);
    call(
        &e.server(&bot),
        "cortex_start_session",
        json!({ "projectID": A, "prompt": "una volta" }),
    );
    let att = e
        .hub
        .attentions
        .list()
        .into_iter()
        .find(|a| a.kind == AttentionKind::BotProposal)
        .unwrap();
    e.host
        .slow_ms
        .store(200, std::sync::atomic::Ordering::SeqCst);
    let (s1, s2) = (Arc::clone(&e.service), Arc::clone(&e.service));
    let (a1, a2) = (att.clone(), att.clone());
    let t1 = std::thread::spawn(move || s1.on_attention(&a1, AttentionAction::Approve));
    let t2 = std::thread::spawn(move || s2.on_attention(&a2, AttentionAction::Approve));
    t1.join().unwrap().unwrap();
    t2.join().unwrap().unwrap();
    assert_eq!(e.host.calls(), vec![format!("start_session {A} una volta")]);
    // A new proposal written during the execution is not lost.
    let bot2 = e.bot("Altro", PermissionMode::Ask, &[A]);
    let srv = Arc::new(e.server(&bot2));
    call(
        &srv,
        "cortex_start_session",
        json!({ "projectID": A, "prompt": "prima" }),
    );
    let att = e
        .hub
        .attentions
        .list()
        .into_iter()
        .find(|a| a.kind == AttentionKind::BotProposal && a.bot_id.as_deref() == Some(&bot2.id))
        .unwrap();
    let s = Arc::clone(&e.service);
    let t = std::thread::spawn(move || s.on_attention(&att, AttentionAction::Approve));
    std::thread::sleep(Duration::from_millis(50));
    call(
        &srv,
        "cortex_open_terminal",
        json!({ "projectID": A, "program": "shell" }),
    );
    t.join().unwrap().unwrap();
    let items = mcp::proposals(&e.store.dir(&bot2.id).unwrap()).items;
    assert_eq!(items.len(), 2);
    assert_eq!(
        items
            .iter()
            .filter(|p| p.status == mcp::ProposalStatus::Approved)
            .count(),
        1
    );
    assert_eq!(
        items
            .iter()
            .filter(|p| p.status == mcp::ProposalStatus::Pending)
            .count(),
        1
    );
}

#[test]
fn task_that_does_not_start_is_closed_and_the_sender_knows() {
    let e = env();
    let a = e.bot("Mandante", PermissionMode::Ask, &[]);
    let b = e.bot("Dormiente", PermissionMode::Ask, &[]);
    e.store.modify(&b.id, |c| c.paused = true).unwrap();
    let (text, err) = call(
        &e.server(&a),
        "cortex_handoff",
        json!({ "toBot": "Dormiente", "testo": "svegliati" }),
    );
    assert!(!err, "{text}");
    let t = e.tasks.sent(&a.id).pop().unwrap();
    assert!(eventually(Duration::from_secs(10), || e
        .tasks
        .get(&t.id)
        .unwrap()
        .status
        == TaskStatus::Cancelled));
    // The sender does a run with the outcome.
    assert!(eventually(Duration::from_secs(20), || e
        .store
        .logs(&a.id)
        .len()
        == 1));
    e.wait_idle(&a.id);
    // A queued task removed by «Stop»: closed too.
    let c = e.bot("Occupato", PermissionMode::Ask, &[]);
    std::fs::write(&e.mcp_in, "").unwrap();
    e.runner
        .request(RunRequest {
            bot_id: c.id.clone(),
            trigger: Trigger::Manual,
            prompt: "lungo".into(),
        })
        .unwrap();
    let t2 = e
        .tasks
        .create(Party::user(), &c.id, "", "dopo", None, None)
        .unwrap();
    e.runner.task_created(&t2);
    e.runner.stop(&c.id);
    assert!(eventually(Duration::from_secs(10), || matches!(
        e.tasks.get(&t2.id).unwrap().status,
        TaskStatus::Cancelled | TaskStatus::Done
    )));
    e.wait_idle(&c.id);
    assert!(tasks::TaskStore::get(&e.tasks, "../../etc/passwd").is_err());
}

#[test]
fn ping_pong_between_two_bots_stops_at_three_handoffs() {
    let e = env();
    let a = e.bot("Alfa", PermissionMode::Ask, &[]);
    let b = e.bot("Beta", PermissionMode::Ask, &[]);
    // Each run passes a task to the other (the one towards itself is refused).
    std::fs::write(
        &e.mcp_in,
        mcp_requests(&[
            json!({ "jsonrpc": "2.0", "id": 20, "method": "tools/call", "params": { "name": "cortex_handoff", "arguments": { "toBot": "Alfa", "testo": "tocca a te" } } }),
            json!({ "jsonrpc": "2.0", "id": 21, "method": "tools/call", "params": { "name": "cortex_handoff", "arguments": { "toBot": "Beta", "testo": "tocca a te" } } }),
        ]),
    )
    .unwrap();
    e.runner
        .request(RunRequest {
            bot_id: a.id.clone(),
            trigger: Trigger::Manual,
            prompt: "inizia".into(),
        })
        .unwrap();
    // It calms down on its own: no runs or queue for a while.
    let quiet = || {
        for _ in 0..10 {
            if e.runner.is_active(&a.id)
                || e.runner.is_active(&b.id)
                || e.runner.is_queued(&a.id)
                || e.runner.is_queued(&b.id)
            {
                return false;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        true
    };
    assert!(
        eventually(Duration::from_secs(60), quiet),
        "il ping-pong non si ferma"
    );
    let all = e.tasks.list();
    assert!(all.iter().all(|t| t.depth <= 3), "profondità oltre 3");
    assert!(all.iter().any(|t| t.depth == 3));
    let runs: u32 = [&a, &b]
        .iter()
        .map(|x| e.store.state(&x.id).runs.values().sum::<u32>())
        .sum();
    assert!(runs < 20, "{runs} giri: l'anti-ciclo non ha tenuto");
}

#[test]
fn changing_a_schedule_or_resuming_from_pause_does_not_start_missed_runs() {
    let e = env_with("ok");
    let mut d = draft("Puntuale");
    d.triggers.schedules = vec![Schedule {
        id: "AB000000-0000-4000-8000-000000000002".into(),
        cron: "0 8 * * *".into(),
        prompt: "Mattina".into(),
        enabled: true,
    }];
    let bot = e.store.create(d).unwrap().1;
    e.service.scheduler.tick(at(2026, 12, 7, 7, 0), &Utc);
    e.set_clock(at(2026, 12, 7, 8, 30));
    e.service.scheduler.tick(at(2026, 12, 7, 8, 30), &Utc);
    e.wait_idle(&bot.id);
    assert_eq!(e.calls().len(), 1);
    // At 15 the cron becomes «at 12»: no run at once.
    e.set_clock(at(2026, 12, 7, 15, 0));
    let mut c = e.store.get(&bot.id).unwrap();
    c.triggers.schedules[0].cron = "0 12 * * *".into();
    e.service.update(&bot.id, c).unwrap();
    e.service.scheduler.tick(at(2026, 12, 7, 15, 0), &Utc);
    assert_eq!(e.calls().len(), 1);
    // Paused for two days, then resumed: no missed runs.
    e.service
        .set_flags(&bot.id, None, Some(true), None)
        .unwrap();
    e.service.scheduler.tick(at(2026, 12, 8, 12, 30), &Utc);
    e.set_clock(at(2026, 12, 9, 15, 0));
    e.service
        .set_flags(&bot.id, None, Some(false), None)
        .unwrap();
    e.service.scheduler.tick(at(2026, 12, 9, 15, 0), &Utc);
    assert_eq!(e.calls().len(), 1);
    // Pause of all bots: the same on resume.
    e.service.set_paused_all(true).unwrap();
    e.set_clock(at(2026, 12, 11, 15, 0));
    e.service.set_paused_all(false).unwrap();
    e.service.scheduler.tick(at(2026, 12, 11, 15, 0), &Utc);
    assert_eq!(e.calls().len(), 1);
    // The next day at 12 it starts, as it should.
    e.set_clock(at(2026, 12, 12, 12, 1));
    e.service.scheduler.tick(at(2026, 12, 12, 12, 1), &Utc);
    e.wait_idle(&bot.id);
    assert_eq!(e.calls().len(), 2);
}

/// Security review: no delegation towards a bot with broader permissions, nor tasks on a project
/// not enabled for whoever passes them; a project's state does not carry the diff.
#[test]
fn task_handoff_does_not_widen_permissions() {
    let e = env();
    let chiedi = e.bot("Chiedi", PermissionMode::Ask, &[A]);
    let pari = e.bot("Pari", PermissionMode::Ask, &[A]);
    e.bot("Pieno", PermissionMode::FullAccess, &[A]);
    let srv = e.server(&chiedi);
    let (text, err) = call(
        &srv,
        "cortex_handoff",
        json!({ "toBot": "Pieno", "testo": "fai tu" }),
    );
    assert!(err && text.starts_with("Refused"), "{text}");
    let (text, err) = call(
        &srv,
        "cortex_handoff",
        json!({ "toBot": "Pari", "testo": "guarda B", "projectID": B }),
    );
    assert!(err && text.starts_with("Refused"), "{text}");
    assert!(e.tasks.list().is_empty());
    let (text, err) = call(
        &srv,
        "cortex_handoff",
        json!({ "toBot": "Pari", "testo": "guarda A", "projectID": A }),
    );
    assert!(!err, "{text}");
    assert_eq!(e.tasks.list().len(), 1);
    assert!(e.tasks.list()[0].to.is_bot(&pari.id));
    let (status, err) = call(&srv, "cortex_project_status", json!({ "projectID": B }));
    assert!(!err && !status.contains("diffText"), "{status}");
    // A peer that also works on B: no tasks from whoever has only A.
    e.bot("Largo", PermissionMode::Ask, &[A, B]);
    let (text, err) = call(
        &srv,
        "cortex_handoff",
        json!({ "toBot": "Largo", "testo": "x" }),
    );
    assert!(err && text.starts_with("Refused"), "{text}");
    assert_eq!(e.tasks.list().len(), 1);
    // A proposal's Attention shows all the text Approve will send, not just the beginning.
    let long = format!("{} FINE-NASCOSTA", "parola ".repeat(30));
    let (text, err) = call(
        &srv,
        "cortex_send_to_chat",
        json!({ "projectID": A, "text": long }),
    );
    assert!(!err, "{text}");
    let att = e
        .hub
        .attentions
        .list()
        .into_iter()
        .find(|a| a.kind == AttentionKind::BotProposal)
        .expect("proposta");
    assert!(!att.title.contains("FINE-NASCOSTA"));
    assert!(att.detail.contains("FINE-NASCOSTA"), "{}", att.detail);
}

/// Security review: with «Pause bots» on only the runs requested by hand start; a task passed in the
/// meantime is closed.
#[test]
fn global_pause_stops_automatic_runs() {
    let e = env();
    let a = e.bot("Alfa", PermissionMode::Ask, &[]);
    let b = e.bot("Beta", PermissionMode::Ask, &[]);
    e.service.set_paused_all(true).unwrap();
    let srv = e.server(&a);
    let (text, err) = call(
        &srv,
        "cortex_handoff",
        json!({ "toBot": "Beta", "testo": "fai" }),
    );
    assert!(!err, "{text}");
    assert!(eventually(Duration::from_secs(5), || e
        .tasks
        .list()
        .iter()
        .all(|t| t.status == TaskStatus::Cancelled)));
    assert_eq!(e.store.state(&b.id).runs.values().sum::<u32>(), 0);
    assert!(e
        .runner
        .request(RunRequest {
            bot_id: b.id.clone(),
            trigger: Trigger::Schedule {
                schedule_id: "X".into()
            },
            prompt: "s".into(),
        })
        .is_err());
    assert!(e
        .runner
        .request(RunRequest {
            bot_id: b.id.clone(),
            trigger: Trigger::Manual,
            prompt: "a mano".into(),
        })
        .is_ok());
    e.wait_idle(&b.id);
}

/// Security review: the turn's folder (socket and MCP configuration) cannot be a symbolic link nor
/// stay open to others.
#[test]
fn turn_folder_only_for_the_user() {
    let e = env();
    let bot = e.bot("Alfa", PermissionMode::Ask, &[A]);
    let server = Arc::new(e.server(&bot));
    let real = e.data.join("vera");
    std::fs::create_dir_all(&real).unwrap();
    let link = e.data.join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert!(mcp::TurnServer::start(&link, &relay(), Arc::clone(&server)).is_err());
    let open = e.data.join("aperta");
    std::fs::create_dir_all(&open).unwrap();
    std::fs::set_permissions(&open, std::os::unix::fs::PermissionsExt::from_mode(0o777)).unwrap();
    let ts = mcp::TurnServer::start(&open, &relay(), server).unwrap();
    let mode =
        std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&open).unwrap().permissions());
    assert_eq!(mode & 0o777, 0o700);
    drop(ts);
}

/* ---------- T7: a pipeline step given to a bot ---------- */

#[test]
fn pipeline_step_given_to_a_bot_goes_through_the_runner() {
    use cortex_tauri_lib::pipeline::model::Access;
    use cortex_tauri_lib::pipeline::run::{StopToken, TurnJob};
    use cortex_tauri_lib::pipeline_host::BotSteps;
    use cortex_tauri_lib::running::{RunningKind, Starter};
    let e = env_with("pipeline");
    let bot = e.bot("Revisore", PermissionMode::Ask, &[A]);
    let steps = BotSteps::new(&e.runner, Arc::clone(&e.store));
    let job = TurnJob {
        project_id: A.into(),
        pipeline_id: "prova".into(),
        run_id: "20261207-100000-abcd".into(),
        node_id: "rev".into(),
        cwd: e.data.clone(),
        prompt: "Pipeline «Prova»\nPasso: rev\nRivedi la consegna.".into(),
        system: String::new(),
        access: Access::Read,
        model: None,
        bot_id: Some(bot.id.clone()),
    };
    let r = steps.turn(&job, &StopToken::new());
    assert!(r.ok, "{r:?}");
    assert!(r.text.contains("Consegna di rev"), "{}", r.text);
    // It is a bot run like the others: it shows up among the recent ones, started by the pipeline.
    // The result reaches the step as soon as it is there; the runner closes the run right after.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let recent = loop {
        let r = e.hub.running.recent();
        if r.iter().any(|f| f.item.kind == RunningKind::Bot) || std::time::Instant::now() > deadline
        {
            break r;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let item = recent
        .iter()
        .find(|f| f.item.kind == RunningKind::Bot)
        .expect("giro del bot fra i recenti");
    assert!(
        matches!(&item.item.started_by, Starter::Pipeline { .. }),
        "{:?}",
        item.item.started_by
    );
    let calls = e.calls();
    assert_eq!(calls.len(), 1);
    assert!(calls[0].0.iter().any(|a| a.contains("Passo: rev")));
    // A project on which the bot is not enabled: the step fails, no run.
    let mut other = job.clone();
    other.project_id = B.into();
    let r = steps.turn(&other, &StopToken::new());
    assert!(!r.ok && r.error.unwrap().contains("is not enabled"));
    assert_eq!(e.calls().len(), 1);
    // A bot that does not exist: the step fails without waiting.
    let mut ghost = job.clone();
    ghost.bot_id = Some("nessuno".into());
    let r = steps.turn(&ghost, &StopToken::new());
    assert!(!r.ok && r.error.unwrap().contains("The bot is not there"));
}

/// T14 (R-6): a chat with project MCP servers or MCP access reaches outside its folder: bots in
/// «Accept edits» and «Approve for me» must propose before driving it.
#[test]
fn t14_chat_with_mcp_access_counts_as_writing_for_bots() {
    use cortex_tauri_lib::bot_host::chat_writes_main;
    use cortex_tauri_lib::chat::model::{ChatMode, ChatWorkspace, Conversation};
    use cortex_tauri_lib::chat::permissions::{ChatPermissions, McpAccess};
    let worktree = ChatWorkspace {
        session_id: Some("S".into()),
        path: Some("/tmp/x".into()),
        title: None,
    };
    let chat = |mode, ws: ChatWorkspace, p: ChatPermissions| Conversation::new(A, mode, ws, p);
    let servers = ChatPermissions {
        project_servers: true,
        ..ChatPermissions::default()
    };
    let mcp_all = ChatPermissions {
        mcp: McpAccess::All,
        ..ChatPermissions::default()
    };
    let mcp_rules = ChatPermissions {
        mcp: McpAccess::Allowlist,
        mcp_rules: vec!["mcp__mail".into()],
        ..ChatPermissions::default()
    };
    for p in [servers, mcp_all, mcp_rules] {
        for (mode, ws) in [
            (ChatMode::ReadOnly, ChatWorkspace::default()),
            (ChatMode::Edit, worktree.clone()),
        ] {
            let c = chat(mode, ws, p.clone());
            let w = chat_writes_main(&c);
            assert!(w, "{p:?} counted as not writing");
            for m in [PermissionMode::AcceptEdits, PermissionMode::ApproveForMe] {
                assert!(
                    matches!(
                        decide(m, ActionKind::SendToChat { writes_main: w }, true),
                        Decision::Propose(_)
                    ),
                    "{m:?} {p:?}"
                );
            }
        }
    }
    // Plain read-only chat, and Edit in a worktree: no proposal needed.
    let plain = chat(
        ChatMode::ReadOnly,
        ChatWorkspace::default(),
        ChatPermissions::default(),
    );
    assert!(!chat_writes_main(&plain));
    let wt = chat(ChatMode::Edit, worktree, ChatPermissions::default());
    assert!(!chat_writes_main(&wt));
}

/* ---------- T17: the bot reads «area», the tool and parameter names stay ---------- */

/// True if `s` has the word «project» / «projects» (any case), outside the kept names.
fn says_project(s: &str) -> bool {
    let kept = ["cortex_list_projects", "cortex_project_status", "projectID"];
    let mut rest = s.to_string();
    for k in kept {
        rest = rest.replace(k, " ");
    }
    let lower = rest.to_lowercase();
    lower.match_indices("project").any(|(i, _)| {
        let before = lower[..i].chars().next_back();
        let after = lower[i + "project".len()..].chars().next();
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        !word(before)
            && (!word(after) || (after == Some('s') && !word(lower[i + 8..].chars().next())))
    })
}

#[test]
fn t17_tools_and_prompt_say_area_names_unchanged() {
    assert!(
        says_project("Unknown project: x.")
            && says_project("Projects:")
            && !says_project("cortex_list_projects")
    );
    let e = env();
    let bot = e.bot("Areas", PermissionMode::AcceptEdits, &[A]);
    let srv = e.server(&bot);
    let list: Value = serde_json::from_str(
        &srv.handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)
            .unwrap(),
    )
    .unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    // The names and the `projectID` parameter are unchanged.
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"cortex_list_projects") && names.contains(&"cortex_project_status"));
    let status = tools
        .iter()
        .find(|t| t["name"] == "cortex_project_status")
        .unwrap();
    assert_eq!(status["inputSchema"]["required"], json!(["projectID"]));
    assert_eq!(
        status["inputSchema"]["properties"]["projectID"]["description"],
        "area id"
    );
    // Every description (tool and parameter) speaks of areas.
    for t in tools {
        let d = t["description"].as_str().unwrap();
        assert!(!says_project(d), "{}: {d}", t["name"]);
        for (p, v) in t["inputSchema"]["properties"].as_object().unwrap() {
            let d = v["description"].as_str().unwrap_or("");
            assert!(!says_project(d), "{} › {p}: {d}", t["name"]);
        }
    }
    let list_desc = tools
        .iter()
        .find(|t| t["name"] == "cortex_list_projects")
        .unwrap()["description"]
        .as_str()
        .unwrap();
    assert!(
        list_desc.starts_with("List of all Cortex areas"),
        "{list_desc}"
    );
    let init: Value = serde_json::from_str(&srv.handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#).unwrap()).unwrap();
    let instr = init["result"]["instructions"].as_str().unwrap_or("");
    assert!(!says_project(instr) && instr.contains("areas"), "{instr}");
    // The errors the bot reads.
    let (unknown, err) = call(
        &srv,
        "cortex_project_status",
        json!({ "projectID": "00000000-0000-4000-8000-000000000000" }),
    );
    assert!(err && unknown.contains("Unknown area: "), "{unknown}");
    let (off, err) = call(
        &srv,
        "cortex_read_chat",
        json!({ "projectID": B, "chatID": CHAT_RO }),
    );
    assert!(
        err && off.contains("The area is not enabled for this bot") && !says_project(&off),
        "{off}"
    );
    // The system prompt: «Areas:» heading, «enabled areas», no «project» as a concept.
    let dir = e.store.dir(&bot.id).unwrap();
    let sys = e.runner.system_prompt(&e.store.get(&bot.id).unwrap(), &dir);
    assert!(
        sys.contains("\nAreas:\n") || sys.contains("# Cortex state (now)\n\nAreas:\n"),
        "{sys}"
    );
    assert!(
        sys.contains("the files of the enabled areas") && sys.contains("(area enabled? mode?)"),
        "{sys}"
    );
    let cortex_part = sys.split("# SOUL.md").next().unwrap().to_string()
        + sys.split("# Cortex state (now)").nth(1).unwrap_or("");
    assert!(!says_project(&cortex_part), "{cortex_part}");
    // The starter SOULs and run prompts, the SOUL written from a description, «Run now».
    let words = store::draft_from_words("reads the diffs and asks questions");
    assert!(
        !says_project(&words.soul) && words.soul.contains("areas that are not ticked"),
        "{}",
        words.soul
    );
    assert!(
        !says_project(cortex_tauri_lib::bots::DEFAULT_RUN_PROMPT)
            && cortex_tauri_lib::bots::DEFAULT_RUN_PROMPT.contains("enabled areas")
    );
    for t in store::templates() {
        assert!(!says_project(&t.draft.soul), "{}", t.key);
        for s in &t.draft.triggers.schedules {
            assert!(!says_project(&s.prompt), "{}: {}", t.key, s.prompt);
        }
    }
}

/// T17, zero migration: a `bot.json` written before the round (key `enabledProjects`) loads and is
/// written back with the same key.
#[test]
fn t17_bot_json_before_the_round_round_trips() {
    let raw = r#"{
  "agent" : { "model" : null, "provider" : "claude" },
  "createdAt" : "2026-12-01T09:00:00Z",
  "enabledProjects" : [ "AAAAAAAA-0000-4000-8000-000000000001" ],
  "id" : "B1700000-0000-4000-8000-000000000001",
  "name" : "Reviewer",
  "permissionMode" : "ask",
  "symbol" : "eye",
  "version" : 1
}"#;
    let c: BotConfig = serde_json::from_str(raw).unwrap();
    assert!(c.is_enabled_on(A));
    let back = serde_json::to_value(&c).unwrap();
    assert_eq!(back["enabledProjects"], json!([A]));
    assert!(back.get("enabledAreas").is_none());
}

/* ---------- T20c: the scheduler on the fake clock (I7), the reply language (I6) ---------- */

/// A bot with a quarter-hourly schedule on a fake clock that starts at 8:58 UTC and moves one minute
/// per pass. The timer uses the local time zone; every UTC offset is a multiple of 15 minutes, so
/// `*/15` falls on :00, :15, :30, :45 UTC everywhere.
fn quarter_env(scenario: &str) -> (Env, Arc<schedule::FakeClock>, BotConfig) {
    let clock = schedule::FakeClock::new(
        at(2026, 12, 7, 8, 58),
        chrono::Duration::minutes(1),
        Duration::from_millis(10),
    );
    let e = env_clocked(scenario, Some(Arc::clone(&clock)));
    let mut d = draft("Hourly");
    d.triggers.schedules = vec![Schedule {
        id: "AB000000-0000-4000-8000-0000000000C1".into(),
        cron: "*/15 * * * *".into(),
        prompt: "Hourly look".into(),
        enabled: true,
    }];
    let bot = e.store.create(d).unwrap().1;
    (e, clock, bot)
}

/// Passes of the timer until (and including) the clock's `h:m`.
fn pass_until(e: &Env, clock: &schedule::FakeClock, h: u32, m: u32) {
    while clock.now() <= at(2026, 12, 7, h, m) {
        assert_eq!(e.service.scheduler.pass(), Duration::from_millis(10));
    }
}

#[test]
fn t20c_scheduler_runs_at_the_due_time_on_the_fake_clock() {
    let (e, clock, bot) = quarter_env("ok");
    // 8:58 and 8:59: the schedule is seen «from now», nothing starts.
    pass_until(&e, &clock, 8, 59);
    assert!(e.calls().is_empty());
    assert_eq!(clock.now(), at(2026, 12, 7, 9, 0));
    // 9:00: one scheduled run, started by the schedule.
    e.service.scheduler.pass();
    e.wait_idle(&bot.id);
    assert_eq!(e.calls().len(), 1);
    assert_eq!(
        arg_after(&e.calls()[0].0, "-p").as_deref(),
        Some("Hourly look")
    );
    assert_eq!(e.service.scheduler.ticks(), 3);
    let log = std::fs::read_to_string(
        e.store
            .dir(&bot.id)
            .unwrap()
            .join(&e.store.logs(&bot.id)[0]),
    )
    .unwrap();
    assert!(log.contains("scheduled run") && log.contains("Outcome: completed"));
}

#[test]
fn t20c_scheduler_no_double_run_in_the_same_slot() {
    let (e, clock, bot) = quarter_env("ok");
    pass_until(&e, &clock, 9, 0);
    e.wait_idle(&bot.id);
    assert_eq!(e.calls().len(), 1);
    // Fourteen more passes inside the 9:00 slot (the next is 9:15): nothing new.
    pass_until(&e, &clock, 9, 14);
    e.wait_idle(&bot.id);
    assert_eq!(e.calls().len(), 1);
    assert_eq!(e.store.logs(&bot.id).len(), 1);
}

#[test]
fn t20c_scheduler_exactly_one_catch_up_after_a_sleep() {
    let (e, clock, bot) = quarter_env("ok");
    pass_until(&e, &clock, 9, 5);
    e.wait_idle(&bot.id);
    assert_eq!(e.calls().len(), 1);
    // The Mac sleeps from 9:06 to 14:06: twenty slots (9:15 … 14:00) missed, one catch-up run.
    clock.jump(chrono::Duration::hours(5));
    e.service.scheduler.pass();
    e.wait_idle(&bot.id);
    assert_eq!(e.calls().len(), 2);
    // Up to 14:14, before the next slot: still one.
    pass_until(&e, &clock, 14, 14);
    e.wait_idle(&bot.id);
    assert_eq!(e.calls().len(), 2, "only one catch-up");
}

#[test]
fn t20c_scheduler_disturb_window_runs_with_a_silent_attention() {
    for (disturb, quiet) in [
        (Disturb::Urgent, true),
        (Disturb::Digest, true),
        (Disturb::All, false),
    ] {
        let (e, clock, bot) = quarter_env("bot_mcp");
        e.store
            .modify(&bot.id, |c| {
                c.disturb = disturb;
                c.enabled_projects = vec![A.into()];
            })
            .unwrap();
        std::fs::write(
            &e.mcp_in,
            mcp_requests(&[json!({ "jsonrpc": "2.0", "id": 11, "method": "tools/call", "params": { "name": "cortex_propose", "arguments": { "projectID": A, "action": "Update the README", "reason": "it is one line" } } })]),
        )
        .unwrap();
        pass_until(&e, &clock, 9, 0);
        e.wait_idle(&bot.id);
        // The turn ran (scheduled, completed) …
        assert_eq!(e.calls().len(), 1, "{disturb:?}");
        let log = std::fs::read_to_string(
            e.store
                .dir(&bot.id)
                .unwrap()
                .join(&e.store.logs(&bot.id)[0]),
        )
        .unwrap();
        assert!(log.contains("Outcome: completed"), "{disturb:?}: {log}");
        // … and its Attention is quiet outside «Always».
        let mine: Vec<_> = e
            .hub
            .attentions
            .list()
            .into_iter()
            .filter(|a| a.bot_id.as_deref() == Some(bot.id.as_str()))
            .collect();
        assert!(
            mine.iter().any(|a| a.kind == AttentionKind::BotProposal),
            "{disturb:?}"
        );
        assert!(mine.iter().all(|a| a.quiet == quiet), "{disturb:?}");
    }
}

/// The rendered prompt without the code spans (paths, tool names, ids are data).
fn prose(text: &str) -> String {
    text.split('`').step_by(2).collect::<Vec<_>>().join(" ")
}

#[test]
fn t20c_reply_language_line_in_the_prompt_and_no_italian() {
    let e = env();
    let bot = e.bot("Tester", PermissionMode::AcceptEdits, &[A]);
    let dir = e.store.dir(&bot.id).unwrap();
    // Absent: the language of the last message, as before.
    let before = e.runner.system_prompt(&bot, &dir);
    assert!(before.contains("answer in the language the user writes in"));
    assert!(!before.contains("Reply in"));
    let bot = e
        .store
        .modify(&bot.id, |c| c.reply_language = Some("it".into()))
        .unwrap();
    let text = std::fs::read_to_string(dir.join("bot.json")).unwrap();
    assert!(text.contains("\"replyLanguage\" : \"it\""), "{text}");
    let prompt = e.runner.system_prompt(&bot, &dir);
    assert_eq!(
        prompt.lines().filter(|l| *l == "Reply in Italian.").count(),
        1,
        "{prompt}"
    );
    assert!(!prompt.contains("answer in the language the user writes in"));
    // The whole rendered prompt (SOUL, MEMORY, state, rules) has no Italian.
    for (n, line) in prompt.lines().enumerate() {
        if let Some(why) = common::italian::italian(&prose(line)) {
            panic!("line {}: {why}: {line}", n + 1);
        }
    }
    // The codes are the ones the UI offers (src/ui/labels.ts REPLY_LANGUAGES).
    assert_eq!(
        REPLY_LANGUAGES.map(|(c, _)| c),
        ["en", "it", "fr", "de", "es", "pt"]
    );
    assert_eq!(reply_language_name("IT"), Some("Italian"));
    let raw = std::fs::read_to_string(dir.join("bot.json"))
        .unwrap()
        .replace("\"it\"", "\" IT \"");
    let read: BotConfig = serde_json::from_str(&raw).unwrap();
    assert_eq!(read.reply_language.as_deref(), Some("it"));
    // An unknown code is refused; going back to «Same as the last message» drops the key.
    assert!(e
        .store
        .modify(&bot.id, |c| c.reply_language = Some("klingon".into()))
        .is_err());
    e.store
        .modify(&bot.id, |c| c.reply_language = None)
        .unwrap();
    assert!(!std::fs::read_to_string(dir.join("bot.json"))
        .unwrap()
        .contains("replyLanguage"));
}

#[test]
fn t20c_reply_language_reaches_the_fake_cli_argv() {
    let e = env_with("ok");
    let bot = e.bot("Tester", PermissionMode::Ask, &[A]);
    e.store
        .modify(&bot.id, |c| c.reply_language = Some("it".into()))
        .unwrap();
    e.service
        .run_now(&bot.id, Some("Ciao, come va?".into()))
        .unwrap();
    e.wait_idle(&bot.id);
    let calls = e.calls();
    assert_eq!(calls.len(), 1);
    let system = arg_after(&calls[0].0, "--append-system-prompt").unwrap();
    assert!(system.lines().any(|l| l == "Reply in Italian."), "{system}");
}

#[test]
fn t20c_legacy_italian_headers_are_read_and_new_entries_are_english() {
    let e = env();
    let bot = e.bot("Tester", PermissionMode::Ask, &[A]);
    let dir = e.store.dir(&bot.id).unwrap();
    // A SOUL.md and a MEMORY.md written before T13 (Italian headers): user data.
    let soul = "# Tester\n\nSono pignolo.\n\n## Regole dalla chat\n\n- Rispondi breve.\n";
    let memory = "# Memoria di Tester\n\n- 2026-12-01 · Il progetto alfa ha solo il README.\n";
    std::fs::write(dir.join("SOUL.md"), soul).unwrap();
    std::fs::write(dir.join("MEMORY.md"), memory).unwrap();
    // Read: both reach the prompt as they are.
    let prompt = e.runner.system_prompt(&bot, &dir);
    assert!(
        prompt.contains("- Rispondi breve.")
            && prompt.contains("Il progetto alfa ha solo il README.")
    );
    // A new rule goes under the old heading (no second section), the rest untouched.
    let (next, _) = soul::rule_diff(soul, "Answer in bullet points.");
    assert_eq!(next, format!("{soul}- Answer in bullet points.\n"));
    // A SOUL.md without the section gets the English heading.
    let (fresh, _) = soul::rule_diff("# Tester\n\nShort.\n", "Answer in bullet points.");
    assert!(fresh.contains(store::RULES_HEADING) && !fresh.contains(store::LEGACY_RULES_HEADING));
    // A memory entry written by itself is appended after the old content, byte for byte.
    let bot = e
        .store
        .modify(&bot.id, |c| c.memory_mode = MemoryMode::Auto)
        .unwrap();
    memory::remember(&e.store, &e.hub, &bot, "The alfa area has a CI now.").unwrap();
    let after = std::fs::read_to_string(dir.join("MEMORY.md")).unwrap();
    assert!(after.starts_with(memory), "{after}");
    let added = &after[memory.len()..];
    assert!(added.starts_with("- ") && added.trim_end().ends_with("· The alfa area has a CI now."));
    assert!(common::italian::italian(added).is_none());
}

#[test]
fn t20c_running_title_never_repeats_the_program() {
    use cortex_tauri_lib::running::{running_title, RunningItem, RunningKind, Starter};
    assert_eq!(running_title("Claude Code · Claude Code"), "Claude Code");
    assert_eq!(running_title("claude code · Claude Code"), "claude code");
    assert_eq!(
        running_title("T10 review · Claude Code"),
        "T10 review · Claude Code"
    );
    assert_eq!(
        running_title("Tester · scheduled run"),
        "Tester · scheduled run"
    );
    let item = RunningItem::new(
        RunningKind::Terminal,
        "T1",
        Some(A),
        "Claude Code · Claude Code",
        Starter::User,
    );
    assert_eq!(item.title, "Claude Code");
}

/* ---------- T31b: the bot watchdog ---------- */

/// Moves the watchdog's clock one second per step (a few ms of real time) up to `minutes` minus one
/// second, checks `done` is still false, then up to `minutes` + 10 s, where it stays: `done` must
/// then hold within a few seconds of real time.
fn stops_by_n_plus_10s(mono: &ManualClock, minutes: u64, done: impl Fn() -> bool) {
    let limit = Duration::from_secs(minutes * 60);
    while mono.now() < limit - Duration::from_secs(1) {
        mono.advance(Duration::from_secs(1));
        std::thread::sleep(Duration::from_millis(3));
    }
    assert!(!done(), "stopped before {limit:?}");
    while mono.now() < limit + Duration::from_secs(10) {
        mono.advance(Duration::from_secs(1));
        std::thread::sleep(Duration::from_millis(3));
    }
    assert!(
        eventually(Duration::from_secs(10), done),
        "not stopped by N + 10 s"
    );
}

fn no_output_attentions(e: &Env) -> Vec<cortex_tauri_lib::attentions::Attention> {
    e.hub
        .attentions
        .all()
        .into_iter()
        .filter(|a| a.title.starts_with("No output for"))
        .collect()
}

/// A silent background run is stopped by N + 10 s (here the bot's 1 min beats the default 5), with
/// exactly one Attention naming bot and engine, logged as stopped (not failed, not timed out).
#[test]
fn t31b_silent_run_is_stopped_with_one_attention_and_the_bot_value_beats_the_default() {
    let e = env_with("silence");
    e.runner.set_no_output_default(5);
    let mut d = draft("Muto");
    d.enabled_projects = vec![A.into()];
    let mut bot = e.store.create(d).unwrap().1;
    bot.no_output_minutes = Some(1);
    let bot = e.store.update(&bot.id.clone(), bot).unwrap().0;
    assert_eq!(bot.no_output_minutes, Some(1));
    let t0 = std::time::Instant::now();
    e.runner
        .request(RunRequest {
            bot_id: bot.id.clone(),
            trigger: Trigger::Manual,
            prompt: "x".into(),
        })
        .unwrap();
    stops_by_n_plus_10s(&e.mono, 1, || !e.runner.is_active(&bot.id));
    // Stopped long before the fake's 30 s of sleep or the 20 s outer limit: the process is gone.
    assert!(t0.elapsed() < Duration::from_secs(15), "{:?}", t0.elapsed());
    let atts = no_output_attentions(&e);
    assert_eq!(atts.len(), 1, "{atts:?}");
    assert_eq!(atts[0].title, "No output for 1 min: turn stopped");
    assert!(atts[0].detail.contains("“Muto”") && atts[0].detail.contains("Claude Code"));
    assert!(
        !e.hub
            .attentions
            .all()
            .iter()
            .any(|a| a.title.starts_with("A bot run stopped")),
        "not a failure"
    );
    let dir = e.store.dir(&bot.id).unwrap();
    let logs = e.store.logs(&bot.id);
    assert_eq!(logs.len(), 1);
    let text = std::fs::read_to_string(dir.join(&logs[0])).unwrap();
    assert!(
        text.contains("- Outcome: stopped: no output for 1 min"),
        "{text}"
    );
}

/// `noOutputMinutes: 0`: the watchdog never stops the turn (an hour of silence on its clock).
#[test]
fn t31b_zero_turns_the_watchdog_off() {
    let e = env_with("silence");
    e.runner.set_no_output_default(1);
    let mut d = draft("Paziente");
    d.enabled_projects = vec![A.into()];
    let mut bot = e.store.create(d).unwrap().1;
    bot.no_output_minutes = Some(0);
    let bot = e.store.update(&bot.id.clone(), bot).unwrap().0;
    e.runner
        .request(RunRequest {
            bot_id: bot.id.clone(),
            trigger: Trigger::Manual,
            prompt: "x".into(),
        })
        .unwrap();
    for _ in 0..60 {
        e.mono.advance(Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(e.runner.is_active(&bot.id), "stopped by the watchdog");
    assert!(no_output_attentions(&e).is_empty());
    e.runner.stop(&bot.id);
    e.wait_idle(&bot.id);
}

/// The default applies when the bot has no value; the bot's own chat has the watchdog too.
#[test]
fn t31b_bot_chat_turn_is_stopped_by_the_default() {
    let e = env_with("silence");
    e.runner.set_no_output_default(2);
    let bot = e.bot("Chiacchierone", PermissionMode::Ask, &[A]);
    assert_eq!(bot.no_output_minutes, None);
    let dir = e.store.dir(&bot.id).unwrap();
    let place = cortex_tauri_lib::chat::store::ProjectRef {
        id: bot.id.clone(),
        root_path: dir.to_string_lossy().into_owned(),
    };
    let chats = Arc::clone(&e.service.chats);
    let s = chats.create(&place, Default::default()).unwrap();
    let c = Collector::new();
    chats.send(&place, &s.id, "ciao", c.sink()).unwrap();
    stops_by_n_plus_10s(&e.mono, 2, || !no_output_attentions(&e).is_empty());
    c.wait_finished(Duration::from_secs(10));
    assert_eq!(no_output_attentions(&e).len(), 1);
    assert_eq!(
        no_output_attentions(&e)[0].title,
        "No output for 2 min: turn stopped"
    );
    let chat = chats.open(&bot.id, &s.id).unwrap();
    assert!(chat
        .messages
        .iter()
        .any(|m| m.text == "No output for 2 min: Cortex stopped the turn."));
}

/// `bot.json` without the key reads (absent = the default); with it, it round-trips.
#[test]
fn t31b_no_output_minutes_key_is_optional_and_round_trips() {
    let e = env();
    let bot = e.bot("Formato", PermissionMode::Ask, &[A]);
    let path = e.store.dir(&bot.id).unwrap().join("bot.json");
    let raw = std::fs::read_to_string(&path).unwrap();
    assert!(!raw.contains("noOutputMinutes"), "{raw}");
    let mut c = bot.clone();
    c.no_output_minutes = Some(7);
    e.store.update(&bot.id, c).unwrap();
    let raw: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(raw["noOutputMinutes"], json!(7));
    let back: BotConfig = serde_json::from_value(raw).unwrap();
    assert_eq!(back.no_output_minutes, Some(7));
    let mut c = back.clone();
    c.no_output_minutes = Some(5000);
    assert!(c.validate().is_err());
}
