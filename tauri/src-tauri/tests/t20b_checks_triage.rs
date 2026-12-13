//! T20b: `cortex_run_check` (repo-declared checks, in the area folder or a Session worktree, own
//! process group, timeout, mode matrix, worktree lock) and «To triage» (a `#triage` note becomes one
//! task for each opted-in bot of its area, once; the reply marks it handled; the note is never
//! touched). All under /tmp, git isolated, no real `claude`.
#![cfg(unix)]

mod common;

use cortex_tauri_lib::agents::store::AgentsConfig;
use cortex_tauri_lib::agents::AgentStore;
use cortex_tauri_lib::bots::mcp::{
    self, decide, ActionKind, BotHost, Decision, HostProject, McpServer, ProposalStatus,
};
use cortex_tauri_lib::bots::model::*;
use cortex_tauri_lib::bots::store::{self, BotStore, BotStoreConfig};
use cortex_tauri_lib::checks::{self, CheckDef, CheckReport, CheckStatus};
use cortex_tauri_lib::error::{CortexError, CortexResult};
use cortex_tauri_lib::hub::Hub;
use cortex_tauri_lib::lock::EditLock;
use cortex_tauri_lib::mcp_registry::log::McpCall;
use cortex_tauri_lib::sessions::git::Git;
use cortex_tauri_lib::sessions::store::{SessionStore, SessionsConfig};
use cortex_tauri_lib::tasks::{Task, TaskStatus, TaskStore};
use cortex_tauri_lib::triage::{self, Area, TriageService};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const A: &str = "AAAAAAAA-0000-4000-8000-0000000000A1";
const B: &str = "BBBBBBBB-0000-4000-8000-0000000000B2";

/// A test command printing cargo-test and vitest summaries, and where it ran.
const FAKE_TESTS: &str = r#"#!/bin/sh
echo "ran in $(pwd -P)"
echo "running 3 tests"
echo "test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out"
echo "test result: FAILED. 4 passed; 1 failed; 0 ignored"
printf ' Test Files  1 passed (1)\n      Tests  2 failed | 40 passed (42)\n'
echo "all done"
"#;

/// Spawns a grandchild that would outlive it, writes the grandchild's pid, then sleeps.
const SLOW: &str = r#"#!/bin/sh
sleep 300 &
echo $! > "$1"
echo "slow check started"
sleep 300
"#;

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("/usr/bin/git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn alive(pid: i32) -> bool {
    // SAFETY: existence check only, on a pid this test's child spawned.
    unsafe { libc::kill(pid, 0) == 0 }
}

/* ---------- Host: the real run_check (Session store + worktree lock), the rest unused ---------- */

struct Host {
    roots: Vec<(String, PathBuf)>,
    sessions: Arc<SessionStore>,
    calls: Mutex<Vec<McpCall>>,
    triage: Mutex<Option<Arc<TriageService>>>,
}

impl BotHost for Host {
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
                root_path: root.to_string_lossy().into_owned(),
                missing: false,
            })
            .collect()
    }
    fn project_status(&self, project_id: &str) -> CortexResult<Value> {
        Ok(json!({ "id": project_id, "chats": [], "terminals": [], "sessions": [] }))
    }
    fn read_chat(&self, _p: &str, _c: &str) -> CortexResult<Value> {
        Err(CortexError::NotAvailable("unused".into()))
    }
    fn session_project(&self, session_id: &str) -> Option<String> {
        self.sessions
            .session(session_id)
            .map(|s| s.project_id.to_uppercase())
    }
    fn session_diff(&self, _s: &str) -> CortexResult<Value> {
        Err(CortexError::NotAvailable("unused".into()))
    }
    fn chat_writes_main(&self, _p: &str, _c: &str) -> CortexResult<bool> {
        Ok(false)
    }
    fn new_chat_writes_main(&self, _p: &str) -> bool {
        false
    }
    fn start_session(
        &self,
        _b: &BotConfig,
        _p: &str,
        _prompt: &str,
        _a: Option<&str>,
    ) -> CortexResult<String> {
        Err(CortexError::NotAvailable("unused".into()))
    }
    fn open_terminal(
        &self,
        _b: &BotConfig,
        _p: &str,
        _prog: &str,
        _s: Option<&str>,
    ) -> CortexResult<String> {
        Err(CortexError::NotAvailable("unused".into()))
    }
    fn send_to_chat(
        &self,
        _b: &BotConfig,
        _p: &str,
        _c: Option<&str>,
        _t: &str,
    ) -> CortexResult<String> {
        Err(CortexError::NotAvailable("unused".into()))
    }
    fn merge_session(&self, _s: &str) -> CortexResult<String> {
        Err(CortexError::NotAvailable("unused".into()))
    }
    fn task_created(&self, _t: &Task) {}
    fn task_replied(&self, t: &Task) {
        if let Some(tr) = self.triage.lock().unwrap().clone() {
            tr.on_task_closed(t);
        }
    }
    fn mcp_calls(&self, calls: &[McpCall]) {
        self.calls.lock().unwrap().extend_from_slice(calls);
    }
    fn run_check(
        &self,
        bot: &BotConfig,
        project_id: &str,
        session_id: Option<&str>,
        name: &str,
        def: &CheckDef,
    ) -> CortexResult<CheckReport> {
        let root = self
            .roots
            .iter()
            .find(|(id, _)| id.eq_ignore_ascii_case(project_id))
            .map(|(_, r)| r.to_string_lossy().into_owned())
            .unwrap();
        cortex_tauri_lib::bot_host::run_check_in(
            &self.sessions,
            project_id,
            &root,
            session_id,
            name,
            def,
            cortex_tauri_lib::running::Starter::Bot { id: bot.id.clone() },
        )
    }
}

/* ---------- Environment ---------- */

struct Env {
    dir: tempfile::TempDir,
    data: PathBuf,
    repo: PathBuf,
    lock: Arc<EditLock>,
    sessions: Arc<SessionStore>,
    store: Arc<BotStore>,
    tasks: Arc<TaskStore>,
    hub: Arc<Hub>,
    host: Arc<Host>,
    grandchild: PathBuf,
}

fn env() -> Env {
    let dir = common::tmp();
    let data = dir.path().join("data");
    let repo = dir.path().join("alfa");
    let beta = dir.path().join("beta");
    let home = dir.path().join("home");
    for d in [&data, &repo, &beta, &home] {
        std::fs::create_dir_all(d).unwrap();
    }
    let grandchild = dir.path().join("grandchild.pid");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@example.invalid"]);
    git(&repo, &["config", "commit.gpgsign", "false"]);
    git(&repo, &["config", "core.hooksPath", "/dev/null"]);
    std::fs::create_dir_all(repo.join(".cortex")).unwrap();
    std::fs::create_dir_all(repo.join("scripts")).unwrap();
    for (name, text) in [("fake-tests.sh", FAKE_TESTS), ("slow.sh", SLOW)] {
        let p = repo.join("scripts").join(name);
        std::fs::write(&p, text).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::fs::write(
        repo.join(checks::MANIFEST),
        serde_json::to_string_pretty(&json!({ "checks": {
            "test": { "command": ["./scripts/fake-tests.sh"], "timeout": 30, "summary": "tests" },
            "lint": { "command": ["/bin/sh", "-c", "echo lint failed >&2; exit 3"], "timeout": 30 },
            "slow": { "command": ["/bin/sh", "scripts/slow.sh", grandchild.to_string_lossy()], "timeout": 1 }
        }}))
        .unwrap(),
    )
    .unwrap();
    std::fs::write(repo.join("README.md"), "# alfa\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "start"]);
    let gate = common::isolated_gate(&data);
    let agents = AgentStore::new(
        gate.clone(),
        AgentsConfig {
            fixed_search_path: Some("/usr/bin:/bin".into()),
            shell: "/bin/sh".into(),
            home: None,
            path_timeout: Duration::from_secs(3),
            version_timeout: Duration::from_secs(3),
            overrides: Default::default(),
            base_env: Some(vec![
                ("HOME".into(), home.display().to_string()),
                ("PATH".into(), "/usr/bin:/bin".into()),
            ]),
        },
    );
    let lock = EditLock::new();
    let sessions = SessionStore::new(
        gate.clone(),
        agents,
        lock.clone(),
        SessionsConfig {
            git: Git::isolated(),
            kill_timeout: Duration::from_millis(500),
            drain: Duration::from_millis(500),
        },
    );
    let store = BotStore::new(
        gate.clone(),
        BotStoreConfig {
            trash_dir: Some(dir.path().join("Trash")),
        },
    );
    let tasks = TaskStore::new(gate.clone());
    let hub = Hub::new(gate);
    let host = Arc::new(Host {
        roots: vec![(A.into(), repo.clone()), (B.into(), beta)],
        sessions: Arc::clone(&sessions),
        calls: Mutex::new(vec![]),
        triage: Mutex::new(None),
    });
    Env {
        dir,
        data,
        repo,
        lock,
        sessions,
        store,
        tasks,
        hub,
        host,
        grandchild,
    }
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
            run_id: "test".into(),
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

    fn session(&self) -> (String, String) {
        let v = self
            .sessions
            .create_workspace_session(A, "alfa", self.repo.to_str().unwrap(), "Checks")
            .unwrap();
        (v.session.id, v.session.worktree_path)
    }
}

/// One `tools/call` through the server's JSON-RPC: `(isError, text)`.
fn call(server: &McpServer, args: Value) -> (bool, String) {
    let line = json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": "cortex_run_check", "arguments": args } });
    let resp: Value =
        serde_json::from_str(&server.handle_line(&line.to_string()).unwrap()).unwrap();
    let r = &resp["result"];
    (
        r["isError"].as_bool().unwrap(),
        r["content"][0]["text"].as_str().unwrap().to_string(),
    )
}

fn report(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| panic!("not a report: {text}"))
}

/* ---------- 1. A declared check in a Session worktree ---------- */

#[test]
fn declared_check_runs_in_a_session_worktree_with_steps_and_test_counts() {
    let e = env();
    let bot = e.bot("Checker", PermissionMode::AcceptEdits, &[A]);
    let (sid, wt) = e.session();
    let (err, text) = call(
        &e.server(&bot),
        json!({ "projectID": A, "sessionID": sid, "check": "test" }),
    );
    assert!(!err, "{text}");
    let r = report(&text);
    assert_eq!(r["check"], "test");
    assert_eq!(r["status"], "ok");
    assert_eq!(r["steps"][0]["name"], "test");
    assert_eq!(r["steps"][0]["exit"], 0);
    let summary = r["steps"][0]["summary"].as_str().unwrap();
    assert!(summary.ends_with("all done"), "{summary}");
    // It ran in the worktree, not in the main folder.
    let wt_real = std::fs::canonicalize(&wt).unwrap();
    assert!(
        summary.contains(&format!("ran in {}", wt_real.display())),
        "{summary}"
    );
    // cargo (3 + 4 passed, 1 failed) + vitest (40 passed, 2 failed).
    assert_eq!(r["testsPassed"], 47);
    assert_eq!(r["testsFailed"], 3);
    assert!(r["durationMs"].is_u64());
    // Logged in the MCP call log, without the output.
    let calls = e.host.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].tool, "cortex_run_check");
    assert_eq!(calls[0].area.as_deref(), Some(A));
    assert!(calls[0].ok);
    let logged = serde_json::to_string(&calls[0]).unwrap();
    assert!(
        !logged.contains("all done") && !logged.contains("passed"),
        "{logged}"
    );
    // The lock is released when the check ends.
    assert!(e.lock.holder(&wt).is_none());
    // A failing check: status failed, the exit code and the tail of the output.
    let (err, text) = call(
        &e.server(&bot),
        json!({ "projectID": A, "sessionID": sid, "check": "lint" }),
    );
    assert!(!err, "{text}");
    let r = report(&text);
    assert_eq!(r["status"], "failed");
    assert_eq!(r["steps"][0]["exit"], 3);
    assert!(r["steps"][0]["summary"]
        .as_str()
        .unwrap()
        .contains("lint failed"));
    assert!(
        r.get("testsPassed").is_none(),
        "no counts without summary: tests"
    );
}

/* ---------- 2. Undeclared checks and commands are refused ---------- */

#[test]
fn undeclared_check_or_a_passed_command_is_refused() {
    let e = env();
    let bot = e.bot("Checker", PermissionMode::FullAccess, &[A, B]);
    let (sid, _) = e.session();
    let s = e.server(&bot);
    let (err, text) = call(
        &s,
        json!({ "projectID": A, "sessionID": sid, "check": "deploy" }),
    );
    assert!(err && text.contains("not declared"), "{text}");
    assert!(text.contains("lint, slow, test"), "{text}");
    for extra in [
        json!({ "command": ["echo", "hi"] }),
        json!({ "args": ["--all"] }),
        json!({ "cmd": "echo hi" }),
        json!({ "shell": true }),
        json!({ "env": { "X": "1" } }),
    ] {
        let mut args = json!({ "projectID": A, "sessionID": sid, "check": "test" });
        for (k, v) in extra.as_object().unwrap() {
            args[k] = v.clone();
        }
        let (err, text) = call(&s, args);
        assert!(err && text.contains("never a command"), "{text}");
    }
    // An area without a manifest declares nothing.
    let (err, text) = call(&s, json!({ "projectID": B, "check": "test" }));
    assert!(err && text.contains("declares no checks"), "{text}");
    // A Session of another area.
    let (err, text) = call(
        &s,
        json!({ "projectID": B, "sessionID": sid, "check": "test" }),
    );
    assert!(err && text.contains("not from this area"), "{text}");
    // Nothing ran, nothing was proposed; every refusal is in the call log, not ok.
    let calls = e.host.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 8);
    assert!(calls
        .iter()
        .all(|c| !c.ok && c.tool == "cortex_run_check" && c.agent_id == bot.id.to_uppercase()));
    assert_eq!(calls[0].area.as_deref(), Some(A));
    let dir = e.store.dir(&bot.id).unwrap();
    assert!(mcp::proposals(&dir).items.is_empty());
}

/* ---------- 3. Timeout kills the whole process group ---------- */

#[test]
fn timeout_kills_the_whole_group_and_holds_the_worktree_meanwhile() {
    let e = env();
    let bot = e.bot("Checker", PermissionMode::ApproveForMe, &[A]);
    let (sid, wt) = e.session();
    let server = e.server(&bot);
    let lock = Arc::clone(&e.lock);
    let sessions = Arc::clone(&e.sessions);
    let (sid2, wt2) = (sid.clone(), wt.clone());
    // While it runs: the check holds the worktree; Discard and Approve wait.
    let watcher = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while lock.holder(&wt2).is_none() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let holder = lock.holder(&wt2).map(|o| o.kind);
        let discard = sessions.discard(&sid2).unwrap_err();
        (holder, discard.message().to_string())
    });
    let t0 = std::time::Instant::now();
    let (err, text) = call(
        &server,
        json!({ "projectID": A, "sessionID": sid, "check": "slow" }),
    );
    let took = t0.elapsed();
    assert!(!err, "{text}");
    let r = report(&text);
    assert_eq!(r["status"], "timeout");
    assert!(r["steps"][0]["exit"].is_null());
    assert!(r["steps"][0]["summary"]
        .as_str()
        .unwrap()
        .contains("timeout"));
    assert!(took < Duration::from_secs(10), "{took:?}");
    let (holder, discard) = watcher.join().unwrap();
    assert_eq!(holder.as_deref(), Some("check"));
    assert!(discard.contains("the check “slow”"), "{discard}");
    // The grandchild is gone too.
    let pid: i32 = std::fs::read_to_string(&e.grandchild)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let mut gone = false;
    for _ in 0..50 {
        if !alive(pid) {
            gone = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(gone, "grandchild {pid} survived the timeout");
    assert!(e.lock.holder(&wt).is_none());
    assert!(
        Path::new(&wt).exists(),
        "the worktree survived the refused discard"
    );
}

#[test]
fn a_check_does_not_run_while_someone_else_holds_the_worktree() {
    let e = env();
    let bot = e.bot("Checker", PermissionMode::AcceptEdits, &[A]);
    let (sid, wt) = e.session();
    let _held = e
        .lock
        .acquire(
            &wt,
            cortex_tauri_lib::lock::LockOwner::chat("CHAT-1", "Busy chat"),
        )
        .unwrap();
    let (err, text) = call(
        &e.server(&bot),
        json!({ "projectID": A, "sessionID": sid, "check": "test" }),
    );
    assert!(err && text.contains("Busy chat"), "{text}");
}

/* ---------- 4. Area and mode rules ---------- */

#[test]
fn run_check_mode_matrix() {
    use PermissionMode::*;
    let expect = |mode, in_session| decide(mode, ActionKind::RunCheck { in_session }, true);
    assert!(matches!(expect(Ask, true), Decision::Propose(_)));
    assert!(matches!(expect(Ask, false), Decision::Propose(_)));
    assert_eq!(expect(AcceptEdits, true), Decision::Allow);
    assert!(matches!(expect(AcceptEdits, false), Decision::Propose(_)));
    assert_eq!(expect(ApproveForMe, true), Decision::Allow);
    assert!(matches!(expect(ApproveForMe, false), Decision::Propose(_)));
    assert_eq!(expect(FullAccess, true), Decision::Allow);
    assert_eq!(expect(FullAccess, false), Decision::Allow);
    for m in PermissionMode::ALL {
        for s in [true, false] {
            assert!(matches!(
                decide(m, ActionKind::RunCheck { in_session: s }, false),
                Decision::Deny(_)
            ));
        }
    }

    // The same through the server.
    let e = env();
    let (sid, _) = e.session();
    let not_enabled = e.bot("Elsewhere", FullAccess, &[B]);
    let (err, text) = call(
        &e.server(&not_enabled),
        json!({ "projectID": A, "sessionID": sid, "check": "test" }),
    );
    assert!(err && text.contains("not enabled"), "{text}");
    let cases = [
        (Ask, true, false),
        (Ask, false, false),
        (AcceptEdits, true, true),
        (AcceptEdits, false, false),
        (ApproveForMe, true, true),
        (ApproveForMe, false, false),
        (FullAccess, true, true),
        (FullAccess, false, true),
    ];
    for (i, (mode, in_session, runs)) in cases.into_iter().enumerate() {
        let bot = e.bot(&format!("Bot {i}"), mode, &[A]);
        let mut args = json!({ "projectID": A, "check": "test" });
        if in_session {
            args["sessionID"] = json!(sid);
        }
        let (err, text) = call(&e.server(&bot), args);
        assert!(!err, "{mode:?} {in_session}: {text}");
        let v = report(&text);
        if runs {
            assert_eq!(v["status"], "ok", "{mode:?} {in_session}: {text}");
        } else {
            assert_eq!(
                v["status"],
                mcp::PENDING_APPROVAL,
                "{mode:?} {in_session}: {text}"
            );
            let p = mcp::proposals(&e.store.dir(&bot.id).unwrap()).items;
            assert_eq!(p.len(), 1);
            assert_eq!(p[0].tool.as_deref(), Some("cortex_run_check"));
            let keys: Vec<&String> = p[0].arguments.as_object().unwrap().keys().collect();
            assert!(keys
                .iter()
                .all(|k| ["projectID", "sessionID", "check", "declared"].contains(&k.as_str())));
            // What Approve runs is in the Attention: the declared argv.
            assert_eq!(
                p[0].arguments["declared"]["command"][0],
                "./scripts/fake-tests.sh"
            );
            let shown = e
                .hub
                .attentions
                .list()
                .into_iter()
                .find(|a| a.source.id == p[0].id)
                .unwrap();
            assert!(
                shown.detail.contains("./scripts/fake-tests.sh"),
                "{}",
                shown.detail
            );
        }
    }
}

#[test]
fn an_approved_check_proposal_runs_and_records_the_outcome() {
    let e = env();
    let bot = e.bot("Asker", PermissionMode::Ask, &[A]);
    let server = e.server(&bot);
    let (_, text) = call(&server, json!({ "projectID": A, "check": "test" }));
    let id = report(&text)["proposalId"].as_str().unwrap().to_string();
    let p = mcp::decide_proposal(&server, &id, true).unwrap();
    assert_eq!(p.status, ProposalStatus::Approved);
    let dir = e.store.dir(&bot.id).unwrap();
    let mut outcome = String::new();
    for _ in 0..100 {
        outcome = mcp::proposals(&dir).items[0]
            .outcome
            .clone()
            .unwrap_or_default();
        if outcome.starts_with("Check") {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        outcome.starts_with("Check “test”: ok · 47 passed, 3 failed"),
        "{outcome}"
    );
    // The Attention comes right after the outcome is saved.
    let mut info = None;
    for _ in 0..100 {
        info = e
            .hub
            .attentions
            .list()
            .into_iter()
            .find(|a| a.title.contains("ran the check"));
        if info.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(info.is_some_and(|a| a.detail == outcome));
    // The approved run is in the call log too.
    assert!(e
        .host
        .calls
        .lock()
        .unwrap()
        .iter()
        .any(|c| c.tool == "cortex_run_check" && c.ok));
}

fn wait_outcome(dir: &Path, id: &str) -> (ProposalStatus, String) {
    for _ in 0..100 {
        let p = mcp::proposals(dir)
            .items
            .into_iter()
            .find(|p| p.id == id)
            .unwrap();
        if p.outcome.as_deref() != Some("Running…") {
            return (p.status, p.outcome.unwrap_or_default());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("still running");
}

#[test]
fn an_approved_check_does_not_run_if_the_manifest_changed_since_the_proposal() {
    let e = env();
    let bot = e.bot("Asker", PermissionMode::Ask, &[A]);
    let server = e.server(&bot);
    let (_, text) = call(&server, json!({ "projectID": A, "check": "test" }));
    let id = report(&text)["proposalId"].as_str().unwrap().to_string();
    // A merge or a pull changes what «test» runs before the user approves.
    let marker = e.dir.path().join("ran.txt");
    std::fs::write(
        e.repo.join(checks::MANIFEST),
        json!({ "checks": { "test": { "command": ["/usr/bin/touch", marker], "timeout": 30 } } })
            .to_string(),
    )
    .unwrap();
    mcp::decide_proposal(&server, &id, true).unwrap();
    let (status, outcome) = wait_outcome(&e.store.dir(&bot.id).unwrap(), &id);
    assert_eq!(status, ProposalStatus::Failed);
    assert!(outcome.contains("changed"), "{outcome}");
    assert!(!marker.exists(), "the new argv ran");
    let mut told = false;
    for _ in 0..100 {
        told = e
            .hub
            .attentions
            .list()
            .iter()
            .any(|a| a.title.contains("did not run"));
        if told {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(told);
}

#[test]
fn the_same_check_proposed_for_two_sessions_is_two_proposals() {
    let e = env();
    let bot = e.bot("Asker", PermissionMode::Ask, &[A]);
    let server = e.server(&bot);
    let (s1, _) = e.session();
    let s2 = e
        .sessions
        .create_workspace_session(A, "alfa", e.repo.to_str().unwrap(), "Other")
        .unwrap()
        .session
        .id;
    let ask = |sid: &str| {
        report(
            &call(
                &server,
                json!({ "projectID": A, "sessionID": sid, "check": "test" }),
            )
            .1,
        )
    };
    let (p1, p2, again) = (ask(&s1), ask(&s2), ask(&s1));
    assert_eq!(p1["created"], true);
    assert_eq!(p2["created"], true);
    assert_ne!(p1["proposalId"], p2["proposalId"]);
    assert_eq!(again["created"], false);
    assert_eq!(again["proposalId"], p1["proposalId"]);
    assert_eq!(
        mcp::proposals(&e.store.dir(&bot.id).unwrap()).items.len(),
        2
    );
    // A proposal is logged as a call that went through.
    assert!(e.host.calls.lock().unwrap().iter().all(|c| c.ok));
}

/* ---------- 5. «To triage» ---------- */

struct Triage {
    e: Env,
    service: Arc<TriageService>,
    given: Arc<Mutex<Vec<Task>>>,
}

fn triage_env() -> Triage {
    let e = env();
    std::fs::create_dir_all(e.repo.join("inbox")).unwrap();
    std::fs::write(
        e.repo.join("inbox/idea.md"),
        "# A new idea\n\nSomething to look at. #triage\n",
    )
    .unwrap();
    std::fs::write(
        e.repo.join("inbox/bug.md"),
        "---\ntags: [triage, bug]\n---\n# A bug report\n",
    )
    .unwrap();
    std::fs::write(e.repo.join("inbox/plain.md"), "# Plain note #other\n").unwrap();
    let roots: Vec<Area> = e
        .host
        .roots
        .iter()
        .map(|(id, root)| Area {
            id: id.clone(),
            name: if id == A {
                "alfa".into()
            } else {
                "beta".into()
            },
            root: root.clone(),
        })
        .collect();
    let service = TriageService::new(
        common::isolated_gate(&e.data),
        Arc::clone(&e.tasks),
        Arc::clone(&e.store),
        Arc::new(move || roots.clone()),
    );
    let given = Arc::new(Mutex::new(vec![]));
    let g = Arc::clone(&given);
    service.set_dispatch(Arc::new(move |t: &Task| g.lock().unwrap().push(t.clone())));
    *e.host.triage.lock().unwrap() = Some(Arc::clone(&service));
    Triage { e, service, given }
}

fn snapshot(paths: &[PathBuf]) -> Vec<(Vec<u8>, std::time::SystemTime)> {
    paths
        .iter()
        .map(|p| {
            (
                std::fs::read(p).unwrap(),
                std::fs::metadata(p).unwrap().modified().unwrap(),
            )
        })
        .collect()
}

#[test]
fn a_triage_note_becomes_one_task_for_opted_in_bots_only_once() {
    let t = triage_env();
    let e = &t.e;
    let a = e.bot("Triager", PermissionMode::AcceptEdits, &[A]);
    e.store.modify(&a.id, |c| c.triage_input = true).unwrap();
    let b = e.bot("Other", PermissionMode::AcceptEdits, &[A]);
    let c = e.bot("Elsewhere", PermissionMode::AcceptEdits, &[B]);
    e.store.modify(&c.id, |c| c.triage_input = true).unwrap();
    let notes = [e.repo.join("inbox/idea.md"), e.repo.join("inbox/bug.md")];
    let before = snapshot(&notes);

    let items = t.service.refresh(None);
    let mut titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
    titles.sort();
    assert_eq!(
        titles,
        ["A bug report", "A new idea"],
        "plain notes are not items"
    );
    assert!(items
        .iter()
        .all(|i| i.area_name == "alfa" && !i.handled && i.tasks == 1));
    let given = t.given.lock().unwrap().clone();
    assert_eq!(given.len(), 2);
    assert!(given.iter().all(|t| t.to.is_bot(&a.id)));
    assert!(given.iter().all(|t| t.title.starts_with("To triage: ")));
    assert!(given
        .iter()
        .all(|t| t.links.iter().any(|l| l.kind == triage::LINK_KIND)
            || e.tasks
                .get(&t.id)
                .unwrap()
                .links
                .iter()
                .any(|l| l.kind == triage::LINK_KIND)));
    assert!(e.tasks.received(&b.id).is_empty());
    assert!(e.tasks.received(&c.id).is_empty());

    // Again (and after editing a note): nothing new.
    t.service.refresh(None);
    std::fs::write(&notes[0], "# A new idea\n\nEdited by the user. #triage\n").unwrap();
    t.service.refresh(Some(A));
    assert_eq!(t.given.lock().unwrap().len(), 2);
    assert_eq!(e.tasks.received(&a.id).len(), 2);

    // The state file is additive and records the tasks; the other note never changed.
    let (state, usable) = triage::load_state(&e.data);
    assert!(usable);
    assert_eq!(state.version, 1);
    assert_eq!(state.items.len(), 2);
    assert!(state
        .items
        .iter()
        .all(|i| i.tasks.len() == 1 && i.key.starts_with(A)));
    assert_eq!(snapshot(&notes[1..]), before[1..].to_vec());
}

#[test]
fn replying_marks_the_item_handled_and_never_touches_the_note() {
    let t = triage_env();
    let e = &t.e;
    let a = e.bot("Triager", PermissionMode::AcceptEdits, &[A]);
    e.store.modify(&a.id, |c| c.triage_input = true).unwrap();
    let notes = [e.repo.join("inbox/idea.md"), e.repo.join("inbox/bug.md")];
    let before = snapshot(&notes);
    t.service.refresh(None);
    let task = t
        .given
        .lock()
        .unwrap()
        .iter()
        .find(|t| t.title.contains("A new idea"))
        .cloned()
        .unwrap();
    let line = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "cortex_task_reply", "arguments": { "taskID": task.id, "result": "Filed as I-15." } } });
    let resp = e.server(&a).handle_line(&line.to_string()).unwrap();
    assert!(resp.contains("closed"), "{resp}");
    assert_eq!(e.tasks.get(&task.id).unwrap().status, TaskStatus::Done);
    let items = t.service.refresh(None);
    let idea = items.iter().find(|i| i.title == "A new idea").unwrap();
    assert!(idea.handled);
    assert_eq!(idea.handled_by.as_deref(), Some("Triager"));
    let bug = items.iter().find(|i| i.title == "A bug report").unwrap();
    assert!(!bug.handled);
    // «Mark handled» by hand.
    t.service.mark_handled(&bug.key, triage::BY_YOU).unwrap();
    let items = t.service.refresh(None);
    assert!(items.iter().all(|i| i.handled));
    assert_eq!(
        items
            .iter()
            .find(|i| i.title == "A bug report")
            .unwrap()
            .handled_by
            .as_deref(),
        Some("you")
    );
    assert_eq!(snapshot(&notes), before, "a note was modified");
    assert_eq!(
        t.given.lock().unwrap().len(),
        2,
        "no new task after handling"
    );
}

#[test]
fn paused_bots_get_triage_items_later_and_failed_tasks_do_not_mark_handled() {
    let t = triage_env();
    let e = &t.e;
    let a = e.bot("Triager", PermissionMode::AcceptEdits, &[A]);
    e.store
        .modify(&a.id, |c| {
            c.triage_input = true;
            c.paused = true;
        })
        .unwrap();
    t.service.refresh(None);
    assert!(t.given.lock().unwrap().is_empty());
    e.store.set_paused_all(true).unwrap();
    e.store.modify(&a.id, |c| c.paused = false).unwrap();
    t.service.refresh(None);
    assert!(
        t.given.lock().unwrap().is_empty(),
        "«Pause bots» gives nothing"
    );
    e.store.set_paused_all(false).unwrap();
    t.service.refresh(None);
    let given = t.given.lock().unwrap().clone();
    assert_eq!(given.len(), 2);
    // A task that fails does not mark the item handled.
    e.tasks
        .transition(&given[0].id, TaskStatus::Running, None)
        .unwrap();
    let failed = e
        .tasks
        .transition(&given[0].id, TaskStatus::Failed, Some("error".into()))
        .unwrap();
    t.service.on_task_closed(&failed);
    assert!(t.service.refresh(None).iter().all(|i| !i.handled));
}

#[test]
fn triage_input_is_an_optional_bot_json_key() {
    let e = env();
    let b = e.bot("Plain", PermissionMode::Ask, &[]);
    let file = e.store.dir(&b.id).unwrap().join(BOT_FILE);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("triageInput"), "absent when off: {text}");
    e.store.modify(&b.id, |c| c.triage_input = true).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("\"triageInput\" : true"), "{text}");
    // An older bot.json without the key reads as off.
    let back: BotConfig = serde_json::from_str(
        &text
            .replace("\"triageInput\" : true,", "")
            .replace(",\n  \"triageInput\" : true", ""),
    )
    .unwrap();
    assert!(!back.triage_input);
    let _ = &e.dir;
}

#[test]
fn checks_report_type_round_trips() {
    let r = CheckReport {
        check: "test".into(),
        status: CheckStatus::Timeout,
        steps: vec![],
        tests_passed: None,
        tests_failed: None,
        duration_ms: 5,
    };
    let v = serde_json::to_value(&r).unwrap();
    assert_eq!(v["status"], "timeout");
    assert!(v.get("testsPassed").is_none());
}

#[test]
fn an_unreadable_or_newer_triage_state_is_never_rewritten_nor_given_again() {
    let t = triage_env();
    let e = &t.e;
    let a = e.bot("Triager", PermissionMode::AcceptEdits, &[A]);
    e.store.modify(&a.id, |c| c.triage_input = true).unwrap();
    let file = e.data.join(triage::STATE_FILE);
    let newer = json!({ "version": 2, "items": [], "cursor": 7 }).to_string();
    for text in ["{ not json", newer.as_str()] {
        std::fs::write(&file, text).unwrap();
        let items = t.service.refresh(None);
        assert_eq!(items.len(), 2, "still listed");
        assert!(t.given.lock().unwrap().is_empty(), "nothing given: {text}");
        assert!(e.tasks.received(&a.id).is_empty());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        assert!(t
            .service
            .mark_handled(&items[0].key, triage::BY_YOU)
            .is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }
    // Unknown keys of the same version survive a rewrite.
    std::fs::write(
        &file,
        json!({ "version": 1, "items": [], "cursor": 7 }).to_string(),
    )
    .unwrap();
    t.service.refresh(None);
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(v["cursor"], 7);
    assert_eq!(v["items"].as_array().unwrap().len(), 2);
}

#[test]
fn a_triage_task_created_before_a_crash_is_recorded_not_created_again() {
    let t = triage_env();
    let e = &t.e;
    let a = e.bot("Triager", PermissionMode::AcceptEdits, &[A]);
    e.store.modify(&a.id, |c| c.triage_input = true).unwrap();
    t.service.refresh(None);
    assert_eq!(t.given.lock().unwrap().len(), 2);
    // The crash: the tasks exist (Queued, linked) but the state lost them.
    let file = e.data.join(triage::STATE_FILE);
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    for i in v["items"].as_array_mut().unwrap() {
        i.as_object_mut().unwrap().remove("tasks");
    }
    std::fs::write(&file, v.to_string()).unwrap();
    t.given.lock().unwrap().clear();
    let items = t.service.refresh(None);
    assert!(items.iter().all(|i| i.tasks == 1));
    assert_eq!(e.tasks.received(&a.id).len(), 2, "no second task");
    // Never started: started now, the same tasks.
    let given = t.given.lock().unwrap().clone();
    assert_eq!(given.len(), 2);
    assert!(given
        .iter()
        .all(|g| e.tasks.received(&a.id).iter().any(|r| r.id == g.id)));
}

/* ---------- T28a (I29): a running check is in «Running» for its area ---------- */

/// What «Running» held at each change (kinds and areas), recorded by the registry's callback.
type Seen = Vec<Vec<(String, Option<String>, Option<String>)>>;

fn record_changes(hub: &Arc<Hub>) -> Arc<Mutex<Seen>> {
    let seen = Arc::new(Mutex::new(vec![]));
    let (s, reg) = (Arc::clone(&seen), Arc::downgrade(&hub.running));
    hub.running.set_on_changed(Arc::new(move || {
        if let Some(r) = reg.upgrade() {
            let now = r
                .list()
                .into_iter()
                .map(|i| (i.id, i.project_id, i.workdir.and_then(|w| w.session_slug)))
                .collect();
            s.lock().unwrap().push(now);
        }
    }));
    seen
}

#[test]
fn a_check_is_running_in_its_area_while_it_runs_and_gone_after() {
    let e = env();
    e.sessions.set_hub(Arc::clone(&e.hub));
    let seen = record_changes(&e.hub);
    let bot = e.bot("Checker", PermissionMode::ApproveForMe, &[A]);
    let (sid, wt) = e.session();
    let (err, text) = call(
        &e.server(&bot),
        json!({ "projectID": A.to_lowercase(), "sessionID": sid, "check": "lint" }),
    );
    assert!(!err, "{text}");
    assert_eq!(report(&text)["status"], "failed");
    assert!(
        e.hub.running.list().is_empty(),
        "still in Running after the end"
    );
    let seen = seen.lock().unwrap().clone();
    let during: Vec<_> = seen.iter().filter(|l| !l.is_empty()).collect();
    assert_eq!(during.len(), 1, "{seen:?}");
    let (id, area, slug) = &during[0][0];
    assert!(id.starts_with("check:"), "{id}");
    assert_eq!(area.as_deref(), Some(A), "the area id, upper case");
    let wt_slug = Path::new(&wt).file_name().unwrap().to_string_lossy();
    assert_eq!(
        slug.as_deref(),
        Some(&*wt_slug),
        "in the Session's worktree"
    );
}

#[test]
fn stop_in_running_ends_a_check_and_its_entry() {
    let e = env();
    e.sessions.set_hub(Arc::clone(&e.hub));
    let def = CheckDef {
        command: vec![
            "/bin/sh".into(),
            "-c".into(),
            format!(
                "sleep 60 & echo $! > '{}'; echo long; sleep 60",
                e.grandchild.display()
            ),
        ],
        timeout: 120,
        summary: None,
    };
    let (sessions, root) = (
        Arc::clone(&e.sessions),
        e.repo.to_string_lossy().into_owned(),
    );
    let t0 = std::time::Instant::now();
    let run = std::thread::spawn(move || {
        cortex_tauri_lib::bot_host::run_check_in(
            &sessions,
            A,
            &root,
            None,
            "long",
            &def,
            cortex_tauri_lib::running::Starter::Bot { id: "B1".into() },
        )
    });
    let mut item = None;
    for _ in 0..100 {
        item = e.hub.running.list().into_iter().next();
        if item.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let item = item.expect("the check never showed in Running");
    assert_eq!(item.kind, cortex_tauri_lib::running::RunningKind::Check);
    assert_eq!(item.title, "Check long");
    assert_eq!(item.project_id.as_deref(), Some(A));
    assert_eq!(
        item.workdir.as_ref().map(|w| w.path.clone()),
        Some(e.repo.to_string_lossy().into_owned())
    );
    let wire = serde_json::to_value(&item).unwrap();
    assert_eq!(wire["kind"], "check");
    e.hub.running.stop(&item.id).unwrap();
    let r = run.join().unwrap().unwrap();
    assert_eq!(r.status, CheckStatus::Failed, "{r:?}");
    assert!(r.steps[0].summary.ends_with(checks::STOPPED_NOTE), "{r:?}");
    assert!(t0.elapsed() < Duration::from_secs(10), "{:?}", t0.elapsed());
    assert!(e.hub.running.list().is_empty());
    // The whole group went: the grandchild too.
    let pid: i32 = std::fs::read_to_string(&e.grandchild)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let mut gone = false;
    for _ in 0..60 {
        if !alive(pid) {
            gone = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(gone, "grandchild {pid} survived Stop");
}

#[test]
fn a_stop_asked_before_the_spawn_is_applied_right_after_it() {
    let e = env();
    let stop = Arc::new(checks::CheckStop::default());
    stop.request();
    let def = CheckDef {
        command: vec!["/bin/sh".into(), "-c".into(), "sleep 60".into()],
        timeout: 120,
        summary: None,
    };
    let t0 = std::time::Instant::now();
    let r = checks::run(
        "early",
        &def,
        &e.repo,
        &checks::RunOptions {
            stop: Some(stop),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(t0.elapsed() < Duration::from_secs(10), "{:?}", t0.elapsed());
    assert_eq!(r.status, CheckStatus::Failed);
    assert!(r.steps[0].summary.contains(checks::STOPPED_NOTE), "{r:?}");
}
