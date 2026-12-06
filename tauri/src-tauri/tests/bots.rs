//! T5: bot come cartella. Matrice modalità × azione del server `cortex_*` (pura e via JSON-RPC),
//! turno del bot con il Claude finto (che parla davvero con il server attraverso il relay stdio),
//! chat col bot, memoria nelle due modalità, SOUL con cronologia, duplica/archivia/elimina
//! (Cestino finto in /tmp), orari con orologio finto, budget e coda per progetto, compiti tra bot,
//! 50 bot. Tutto sotto /tmp; nessun `claude` vero.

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

/* ---------- Host finto: registra le azioni vere ---------- */

#[derive(Default)]
struct FakeHost {
    calls: Mutex<Vec<String>>,
    roots: Vec<(String, String)>,
    runner: Mutex<Option<std::sync::Weak<BotRunner>>>,
    /// Bash acceso nei predefiniti chat del progetto: una chat nuova scriverebbe nella principale.
    bash_default: std::sync::atomic::AtomicBool,
    /// Millisecondi di attesa in `start_session` (per le corse fra due approvazioni).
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
}

fn relay() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_cortex-tauri"))
}

fn env_with(scenario: &str) -> Env {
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
            clock: Arc::new(move || *c2.lock().unwrap()),
            turn_timeout: Duration::from_secs(20),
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
            store: Arc::clone(&self.store),
            tasks: Arc::clone(&self.tasks),
            hub: Arc::clone(&self.hub),
            host: self.host.clone(),
        }
    }

    fn calls(&self) -> Vec<(Vec<String>, String)> {
        let text = std::fs::read_to_string(&self.log).unwrap_or_default();
        text.split("--fine--\n")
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

/// Una chiamata `tools/call` al server: (testo, isError).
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

/* ---------- 1. Matrice modalità × azione ---------- */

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
    // Attese per progetto abilitato: A = Allow, P = proposta. (Riga per modalità, colonna per azione.)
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
            // Fuori dai progetti abilitati: rifiutata sempre, tranne la lettura dello stato.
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
            // Lo stesso su un progetto non abilitato: rifiutato, nessuna azione, nessuna Attenzione.
            let mut off = args.clone();
            if off.get("projectID").is_some() {
                off["projectID"] = json!(B);
                let (calls, atts) = (e.host.calls().len(), e.hub.attentions.all().len());
                let (text, err) = call(&srv, tool, off);
                assert!(err, "{mode:?} {tool} su B: {text}");
                assert!(text.starts_with("Rifiutato"), "{text}");
                assert_eq!(
                    (e.host.calls().len(), e.hub.attentions.all().len()),
                    (calls, atts)
                );
            }
        }
        // Stato di tutti i progetti: sempre.
        let (text, err) = call(&srv, "cortex_project_status", json!({ "projectID": B }));
        assert!(!err && text.contains("\"enabled\": false"), "{text}");
        let (text, err) = call(&srv, "cortex_list_projects", json!({}));
        assert!(!err && text.contains("alfa") && text.contains("beta"));
    }
}

#[test]
fn proposta_approvata_esegue_l_azione_e_rifiutata_no() {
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
    // La Sessione approvata conta come lanciata dal bot.
    assert!(e
        .store
        .state(&bot.id)
        .launched_sessions
        .contains(&S_OWN.to_string()));
    // Rifiutata: niente azione. E la stessa proposta in attesa non si duplica.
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
    // Progetto tolto prima dell'approvazione: fallisce, nessuna azione.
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
fn jsonrpc_initialize_elenco_e_errori() {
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
    // Bot in pausa: nessuna azione.
    e.store.modify(&bot.id, |c| c.paused = true).unwrap();
    let (_, err) = call(&srv, "cortex_list_projects", json!({}));
    assert!(err);
}

/* ---------- 2. Turno del bot con il CLI finto ---------- */

fn mcp_requests(lines: &[Value]) -> String {
    lines.iter().map(|l| format!("{l}\n")).collect()
}

#[test]
fn turno_del_bot_argomenti_cwd_mcp_e_sola_lettura() {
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
    // cwd = cartella del bot.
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
    // Sola lettura: solo Read Glob Grep e i cortex_*, niente Bash/Edit/Write.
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
    // Solo il progetto abilitato in lettura.
    let add: Vec<&String> = args
        .iter()
        .enumerate()
        .filter(|(i, _)| *i > 0 && args[i - 1] == "--add-dir")
        .map(|(_, a)| a)
        .collect();
    assert_eq!(add.len(), 1);
    assert!(add[0].ends_with("/alfa"));
    // Prompt di sistema: SOUL, MEMORY, istruzioni, stato.
    let sys = arg_after(args, "--append-system-prompt").unwrap();
    assert!(
        sys.contains("# Tester")
            && sys.contains("# MEMORY.md")
            && sys.contains("Controlla sempre i titoli.")
    );
    assert!(
        sys.contains("alfa (id")
            && sys.contains("abilitato")
            && sys.contains("beta (id")
            && sys.contains("non abilitato")
    );
    assert!(sys.contains("Modalità di permesso: Chiedi"));
    // Configurazione MCP: il relay di Cortex, con il socket del turno; tutto sparito a turno finito.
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

    // Il finto ha parlato davvero con il server: risposte, rifiuto, proposta, memoria.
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
        .starts_with("Rifiutato"));
    let open = e.hub.attentions.list();
    assert!(open
        .iter()
        .any(|a| a.kind == AttentionKind::BotProposal && a.bot_id.as_deref() == Some(&bot.id)));
    assert!(open
        .iter()
        .any(|a| a.kind == AttentionKind::MemoryPending && a.source.id == bot.id));
    // Registro del giro.
    let logs = e.store.logs(&bot.id);
    assert_eq!(logs.len(), 1);
    let text = std::fs::read_to_string(dir.join(&logs[0])).unwrap();
    assert!(
        text.contains("Esito: completato")
            && text.contains("cortex_propose")
            && text.contains("Ho parlato con Cortex"),
        "{text}"
    );
    // Conta nel budget e segna l'ultimo giro.
    let st = e.store.state(&bot.id);
    assert_eq!(st.runs.values().sum::<u32>(), 1);
    assert!(st.last_run_at.is_some());
    assert!(e.hub.running.list().is_empty());
}

#[test]
fn relay_senza_gettone_giusto_non_risponde() {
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
fn piattaforme_non_verificate_non_girano() {
    let e = env();
    let mut d = draft("Codice");
    d.agent.provider = Provider::Codex;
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
    // Modalità non supportata: si scende, mai si sale, e lo si dice.
    let mut c = bot.clone();
    c.permission_mode = PermissionMode::FullAccess;
    let (saved, notice) = e.store.update(&bot.id, c).unwrap();
    assert_eq!(saved.permission_mode, PermissionMode::Ask);
    assert!(notice.unwrap().contains("Codex"));
    assert!(capability(Provider::Claude).supports(PermissionMode::ApproveForMe));
    assert_eq!(
        capability(Provider::Qwen).clamp(PermissionMode::ApproveForMe),
        PermissionMode::Ask
    );
}

/* ---------- Chat col bot ---------- */

/// Quando la chat dice «finito» il bot è già libero: chi scrive subito il messaggio dopo non
/// trova «sta già lavorando» (il posto si liberava dopo `Finished`, e sotto carico si vedeva).
#[test]
fn chat_col_bot_libero_quando_il_turno_finisce() {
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
    // Il registro del turno è già scritto.
    assert_eq!(e.store.logs(&bot.id).len(), 1);
}

#[test]
fn chat_col_bot_nella_sua_cartella_con_ripresa() {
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
    // Il registro si scrive un attimo prima di liberare il posto.
    assert!(eventually(Duration::from_secs(5), || !e
        .runner
        .is_active(&bot.id)));
    // Le chat non contano nel budget dei giri automatici.
    assert_eq!(e.store.state(&bot.id).runs.values().sum::<u32>(), 0);
    // Trigger «chat» spento: il turno non parte e lo dice.
    e.store
        .modify(&bot.id, |c| c.triggers.chat = false)
        .unwrap();
    let c3 = Collector::new();
    chats.send(&place, &s.id, "ci sei?", c3.sink()).unwrap();
    c3.wait_finished(Duration::from_secs(10));
    assert_eq!(e.calls().len(), 2);
}

/* ---------- 3. Memoria, SOUL, duplica/archivia/elimina ---------- */

#[test]
fn memoria_propone_e_approvo_io() {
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
    assert!(att.title.contains("2 cose"));
    // Una per una: approva la prima, scarta la seconda.
    let v = memory::view(&dir);
    memory::approve(&e.store, &e.hub, &bot, Some(&v.pending[0].id)).unwrap();
    assert!(e
        .hub
        .attentions
        .open_for(SourceType::Memory, &bot.id)
        .unwrap()
        .title
        .contains("una cosa"));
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
    // Dall'Attenzione: Approva = tutte.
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
fn memoria_scrive_da_sola_con_annulla_e_compattazione() {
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
    // Oltre 20 KB: un'Attenzione che propone di compattare; il file non si tocca.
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
fn soul_cronologia_ripristina_e_proposta_dalla_chat() {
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
    // Ripristina la prima: la tre va nella cronologia, nessuna versione si perde.
    soul::restore(&e.store, &dir, 1).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("SOUL.md")).unwrap(), v0);
    assert_eq!(soul::history(&dir).len(), 3);
    assert_eq!(
        soul::read_version(&dir, 3).unwrap(),
        "# Anima\n\nVersione tre.\n"
    );
    // Uno snapshot uguale all'ultimo non si ripete.
    assert_eq!(soul::snapshot(&e.store, &dir).unwrap(), Some(4));
    assert_eq!(soul::snapshot(&e.store, &dir).unwrap(), None);
    // «D'ora in poi …» → proposta con diff; Applica → regola in SOUL.md, versione in cronologia.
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
    // La versione di prima resta in cronologia (qui c'era già: nessun doppione).
    assert_eq!(
        soul::read_version(&dir, soul::history(&dir)[0].n).unwrap(),
        before
    );
    assert!(soul::proposal(&dir).is_none());
    // Seconda regola: va in coda alle regole.
    soul::propose_from_message(&e.store, &dir, "da ora in poi niente emoji").unwrap();
    let next = soul::apply_proposal(&e.store, &dir).unwrap();
    let i1 = next.find("- Cita sempre il file.").unwrap();
    let i2 = next.find("- Niente emoji.").unwrap();
    assert!(i2 > i1);
}

#[test]
fn duplica_archivia_elimina_nel_cestino() {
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
    assert_eq!(copy.config.name, "Originale (copia)");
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
    // Archivia e ripristina.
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
    // Elimina: nel Cestino (finto, in /tmp), mai cancellato; le sue Attenzioni si chiudono.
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
fn bot_json_formato_e_validazione() {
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
    // File grezzo: valido sì, id diverso o cron rotto no.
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
    // Un bot.json illeggibile va in backup accanto, gli altri restano.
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

/* ---------- 4. Orari con orologio finto, budget e coda ---------- */

#[test]
fn cron_prossima_scadenza() {
    let c = Cron::parse("0 9 * * 1-5").unwrap();
    // Sabato 5/12/2026 → lunedì 7/12 alle 9.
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
    // Fine mese: il 31 salta i mesi che non ce l'hanno.
    let c = Cron::parse("0 0 31 * *").unwrap();
    assert_eq!(
        c.next_after(at(2026, 11, 1, 0, 0), &Utc),
        Some(at(2026, 12, 31, 0, 0))
    );
    // Giorno del mese o della settimana (come cron): il 1° oppure di domenica.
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
    // Un fuso con l'ora legale saltata (2:30 non esiste): si va alla prima ora valida dopo.
    let fixed = chrono::FixedOffset::east_opt(3600).unwrap();
    assert_eq!(
        Cron::parse("30 2 * * *")
            .unwrap()
            .next_after(at(2026, 12, 7, 0, 0), &fixed),
        Some(at(2026, 12, 7, 1, 30))
    );
}

#[test]
fn scadenze_perse_partono_una_volta() {
    let slot = schedule::Slot {
        bot_id: "B".into(),
        schedule_id: "S".into(),
        cron: "0 * * * *".into(),
        since: at(2026, 12, 7, 8, 30),
    };
    // Dalle 8:30 alle 13:10 se ne sono perse cinque: una sola parte, la prossima è alle 14.
    let (fire, next) = schedule::due(std::slice::from_ref(&slot), at(2026, 12, 7, 13, 10), &Utc);
    assert_eq!(fire.len(), 1);
    assert_eq!(next, Some(at(2026, 12, 7, 14, 0)));
    let (fire, next) = schedule::due(&[slot], at(2026, 12, 7, 8, 40), &Utc);
    assert!(fire.is_empty());
    assert_eq!(next, Some(at(2026, 12, 7, 9, 0)));
    // Il timer dorme fino alla scadenza, al più 15 minuti (il sonno del Mac non conta).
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
fn orari_con_orologio_finto_e_pausa_globale() {
    let e = env_with("ok");
    let mut d = draft("Mattiniero");
    d.triggers.schedules = vec![Schedule {
        id: "AB000000-0000-4000-8000-000000000001".into(),
        cron: "0 9 * * *".into(),
        prompt: "Buongiorno".into(),
        enabled: true,
    }];
    let bot = e.store.create(d).unwrap().1;
    // Primo sguardo alle 10: l'orario si registra «da adesso», niente parte per il passato.
    e.set_clock(at(2026, 12, 7, 10, 0));
    let next = e.service.scheduler.tick(at(2026, 12, 7, 10, 0), &Utc);
    assert_eq!(next, Some(at(2026, 12, 8, 9, 0)));
    assert!(e.calls().is_empty());
    // L'app resta chiusa due giorni: al risveglio parte una volta sola.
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
    assert!(log.contains("giro pianificato"));
    // Pausa globale e bot in pausa: niente parte.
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
    assert!(err.message().contains("Budget giornaliero esaurito"));
    assert_eq!(e.calls().len(), 2);
    let att = e
        .hub
        .attentions
        .list()
        .into_iter()
        .find(|a| a.kind == AttentionKind::BotFailed)
        .unwrap();
    assert_eq!(att.bot_id.as_deref(), Some(bot.id.as_str()));
    // Il giorno dopo si riparte.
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
fn coda_per_progetto_e_un_turno_per_bot() {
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
    // Su un altro progetto c'è posto.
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
    // Lo stesso orario si accoda una volta sola; lo stesso bot non parte due volte.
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
    // «Ferma» il primo: il secondo parte da solo dalla coda.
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
    // Alzare il massimo libera la coda.
    e.store.set_max_concurrent(A, 3).unwrap();
    for b in [&b1, &b2, &b3] {
        e.runner.stop(&b.id);
    }
    for b in [&b1, &b2, &b3] {
        e.wait_idle(&b.id);
    }
    assert!(e.store.set_max_concurrent(A, 0).is_err());
}

/* ---------- Compiti tra bot ---------- */

#[test]
fn compiti_stati_e_limiti_anti_ciclo() {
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
    assert!(err.message().contains("passaggi a catena"));
    assert!(e.tasks.transition(&t1.id, Done, None).is_err());
    let raw =
        std::fs::read_to_string(e.data.join("tasks").join(format!("{}.json", t2.id))).unwrap();
    assert!(raw.contains("\"parentTaskID\" : ") && raw.contains("\"from\" : {"));
}

#[test]
fn passaggio_di_compito_turno_del_destinatario_e_ritorno_al_mittente() {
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
    // Il destinatario fa un giro con il compito come messaggio.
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
    // Finito senza cortex_task_reply: chiuso con il testo del giro, e il mittente viene avvisato.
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
        .contains("è finito")));
    // Verso un bot non ammesso o archiviato: rifiutato.
    let c = e.bot("Terzo", PermissionMode::Ask, &[]);
    let (text, err) = call(
        &srv,
        "cortex_handoff",
        json!({ "toBot": c.name, "testo": "x" }),
    );
    assert!(err && text.starts_with("Rifiutato"));
    // cortex_task_reply solo dal destinatario.
    let t = e
        .tasks
        .create(Party::user(), &b.id, "", "per Bruno", None, None)
        .unwrap();
    let (text, err) = call(
        &srv,
        "cortex_task_reply",
        json!({ "taskID": t.id, "esito": "fatto" }),
    );
    assert!(err && text.contains("non è tuo"));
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

/* ---------- Dalla revisione: regressioni ---------- */

#[test]
fn chat_nuova_con_bash_del_progetto_conta_come_cartella_principale() {
    let e = env();
    let bot = e.bot("Scrittore", PermissionMode::AcceptEdits, &[A]);
    let srv = e.server(&bot);
    // Predefiniti senza Bash: la chat nuova legge soltanto, «Accetta modifiche» la apre.
    let (text, err) = call(
        &srv,
        "cortex_send_to_chat",
        json!({ "projectID": A, "text": "ciao" }),
    );
    assert!(!err && !text.contains("pendingApproval"), "{text}");
    assert_eq!(e.host.calls().len(), 1);
    // Predefiniti con Bash: scriverebbe nella principale, quindi è una proposta.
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
    // In «Accesso completo» sì.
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
fn proposta_approvata_due_volte_insieme_si_esegue_una_volta() {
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
    // Una proposta nuova scritta durante l'esecuzione non si perde.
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
fn compito_che_non_parte_si_chiude_e_il_mittente_lo_sa() {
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
    // Il mittente fa un giro con l'esito.
    assert!(eventually(Duration::from_secs(20), || e
        .store
        .logs(&a.id)
        .len()
        == 1));
    e.wait_idle(&a.id);
    // Un compito in coda tolto da «Ferma»: chiuso anch'esso.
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
fn ping_pong_fra_due_bot_si_ferma_a_tre_passaggi() {
    let e = env();
    let a = e.bot("Alfa", PermissionMode::Ask, &[]);
    let b = e.bot("Beta", PermissionMode::Ask, &[]);
    // Ogni giro passa un compito all'altro (quello verso se stesso è rifiutato).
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
    // Si calma da solo: nessun giro né coda per un po'.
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
fn cambiare_un_orario_o_riprendere_dalla_pausa_non_fa_partire_giri_persi() {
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
    // Alle 15 il cron diventa «alle 12»: niente giro subito.
    e.set_clock(at(2026, 12, 7, 15, 0));
    let mut c = e.store.get(&bot.id).unwrap();
    c.triggers.schedules[0].cron = "0 12 * * *".into();
    e.service.update(&bot.id, c).unwrap();
    e.service.scheduler.tick(at(2026, 12, 7, 15, 0), &Utc);
    assert_eq!(e.calls().len(), 1);
    // In pausa per due giorni, poi riprende: niente giri persi.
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
    // Pausa di tutti i bot: alla ripresa lo stesso.
    e.service.set_paused_all(true).unwrap();
    e.set_clock(at(2026, 12, 11, 15, 0));
    e.service.set_paused_all(false).unwrap();
    e.service.scheduler.tick(at(2026, 12, 11, 15, 0), &Utc);
    assert_eq!(e.calls().len(), 1);
    // Il giorno dopo alle 12 parte, come deve.
    e.set_clock(at(2026, 12, 12, 12, 1));
    e.service.scheduler.tick(at(2026, 12, 12, 12, 1), &Utc);
    e.wait_idle(&bot.id);
    assert_eq!(e.calls().len(), 2);
}

/// Revisione di sicurezza: niente deleghe verso un bot con permessi più ampi, né compiti su un
/// progetto non abilitato per chi li passa; lo stato di un progetto non porta il diff.
#[test]
fn passaggio_di_compito_non_allarga_i_permessi() {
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
    assert!(err && text.starts_with("Rifiutato"), "{text}");
    let (text, err) = call(
        &srv,
        "cortex_handoff",
        json!({ "toBot": "Pari", "testo": "guarda B", "projectID": B }),
    );
    assert!(err && text.starts_with("Rifiutato"), "{text}");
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
    // Un pari che lavora anche su B: niente compiti da chi ha solo A.
    e.bot("Largo", PermissionMode::Ask, &[A, B]);
    let (text, err) = call(
        &srv,
        "cortex_handoff",
        json!({ "toBot": "Largo", "testo": "x" }),
    );
    assert!(err && text.starts_with("Rifiutato"), "{text}");
    assert_eq!(e.tasks.list().len(), 1);
    // L'Attenzione di una proposta mostra tutto il testo che Approva manderà, non solo l'inizio.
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

/// Revisione di sicurezza: con «Pausa bot» accesa partono solo i giri chiesti a mano; un compito
/// passato nel frattempo si chiude.
#[test]
fn pausa_globale_ferma_i_giri_automatici() {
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

/// Revisione di sicurezza: la cartella del turno (socket e configurazione MCP) non può essere un
/// link simbolico né restare aperta ad altri.
#[test]
fn cartella_del_turno_solo_dell_utente() {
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

/* ---------- T7: un passo di pipeline affidato a un bot ---------- */

#[test]
fn passo_di_pipeline_affidato_a_un_bot_passa_dal_runner() {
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
    // È un giro del bot come gli altri: compare fra i recenti, avviato dalla pipeline.
    // Il risultato arriva al passo appena c'è; il runner chiude il giro subito dopo.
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
    // Un progetto su cui il bot non è abilitato: il passo fallisce, niente giro.
    let mut other = job.clone();
    other.project_id = B.into();
    let r = steps.turn(&other, &StopToken::new());
    assert!(!r.ok && r.error.unwrap().contains("non è abilitato"));
    assert_eq!(e.calls().len(), 1);
    // Un bot che non c'è: il passo fallisce senza aspettare.
    let mut ghost = job.clone();
    ghost.bot_id = Some("nessuno".into());
    let r = steps.turn(&ghost, &StopToken::new());
    assert!(!r.ok && r.error.unwrap().contains("Il bot non c"));
}
