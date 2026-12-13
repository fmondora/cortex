//! T12: «Running» says who started what, and bot-started Sessions are proposals.
//!
//! Everything in /tmp: a git repo, a data folder, the FAKE Claude (`tests/fixtures/fake-claude`)
//! for bot turns (scenario `bot_mcp`, talking to the `cortex_*` server through the app's relay),
//! for Session agents and chat turns (scenario `ok`), and a fake `codex` for terminals. Real
//! stores (chats, terminals, Sessions, bots) behind the real `AppHost`. Never the real `claude`.
#![cfg(unix)]

mod common;

use common::{fake_claude, tmp};
use cortex_tauri_lib::agents::store::AgentsConfig;
use cortex_tauri_lib::agents::{AgentKind, AgentStore};
use cortex_tauri_lib::attentions::{AttentionAction, AttentionKind};
use cortex_tauri_lib::bot_host::AppHost;
use cortex_tauri_lib::bots::mcp::{self, BotHost};
use cortex_tauri_lib::bots::model::{BotConfig, PermissionMode, Schedule};
use cortex_tauri_lib::bots::runner::{BotRunner, RunRequest, RunnerConfig, Trigger};
use cortex_tauri_lib::bots::store::{self, BotStore, BotStoreConfig};
use cortex_tauri_lib::bots::BotsService;
use cortex_tauri_lib::chat::archive::Archive;
use cortex_tauri_lib::chat::model::ChatWorkspace;
use cortex_tauri_lib::chat::store::{ChatStore, CreateChatOpts, ProjectRef};
use cortex_tauri_lib::hub::Hub;
use cortex_tauri_lib::lock::EditLock;
use cortex_tauri_lib::pty::PtyOptions;
use cortex_tauri_lib::running::{RunningItem, RunningKind, Starter, WorkdirKind};
use cortex_tauri_lib::sessions::git::Git;
use cortex_tauri_lib::sessions::store::{SessionStore, SessionsConfig};
use cortex_tauri_lib::starter_names;
use cortex_tauri_lib::tasks::TaskStore;
use cortex_tauri_lib::terminal::model::TerminalProgram;
use cortex_tauri_lib::terminal::store::{TerminalConfig, TerminalStore};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

const PID: &str = "7A1B2C3D-4E5F-4A6B-8C7D-9E0F1A2B3C4D";
const WAIT: Duration = Duration::from_secs(20);
const FAKE_CODEX: &str = "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo \"0.0.1 (fake)\"; exit 0; fi\nprintf 'codex-fake> '\nwhile read line; do printf 'ok\\n'; done\n";

fn git(dir: &Path, args: &[&str]) -> String {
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
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// `git worktree list` of the /tmp repo: 1 = only the main folder.
fn worktrees(repo: &Path) -> usize {
    git(repo, &["worktree", "list", "--porcelain"])
        .lines()
        .filter(|l| l.starts_with("worktree "))
        .count()
}

/// Processes the fake Claude ran with this log (one block per process).
fn processes(log: &Path) -> usize {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    common::fake_log_blocks(&text)
        .filter(|b| !b.trim().is_empty())
        .count()
}

struct T {
    _dir: tempfile::TempDir,
    repo: PathBuf,
    agent_log: PathBuf,
    mcp_in: PathBuf,
    mcp_out: PathBuf,
    hub: Arc<Hub>,
    chats: Arc<ChatStore>,
    terminals: Arc<TerminalStore>,
    sessions: Arc<SessionStore>,
    store: Arc<BotStore>,
    runner: Arc<BotRunner>,
    service: Arc<BotsService>,
    host: Arc<AppHost>,
}

fn env() -> T {
    let dir = tmp();
    let data = dir.path().join("data");
    let repo = dir.path().join("alfa");
    let bin = dir.path().join("bin");
    let home = dir.path().join("home");
    let trash = dir.path().join("Trash");
    for d in [&data, &repo, &bin, &home, &trash] {
        std::fs::create_dir_all(d).unwrap();
    }
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join("README.md"), "# alfa\n").unwrap();
    git(&repo, &["add", "."]);
    git(
        &repo,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-q",
            "-m",
            "start",
        ],
    );
    let escaped = repo.to_string_lossy().replace('/', "\\/");
    std::fs::write(
        data.join("projects.json"),
        format!(
            "{{\n  \"projects\" : [\n    {{\n      \"dateAdded\" : \"2026-12-06T09:00:00Z\",\n      \"id\" : \"{PID}\",\n      \"name\" : \"alfa\",\n      \"rootPath\" : \"{escaped}\"\n    }}\n  ],\n  \"version\" : 1\n}}\n"
        ),
    )
    .unwrap();
    let codex = bin.join("codex");
    std::fs::write(&codex, FAKE_CODEX).unwrap();
    std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).unwrap();

    let agent_log = dir.path().join("agent-argv.log");
    let bot_log = dir.path().join("bot-argv.log");
    let chat_log = dir.path().join("chat-argv.log");
    let mcp_in = dir.path().join("mcp-in.jsonl");
    let mcp_out = dir.path().join("mcp-out.jsonl");
    std::fs::write(&mcp_in, "").unwrap();
    let base: BTreeMap<String, String> = [
        ("HOME", home.display().to_string()),
        ("PATH", format!("{}:/usr/bin:/bin", bin.display())),
        ("SHELL", "/bin/sh".into()),
        ("LANG", "en_US.UTF-8".into()),
        ("GIT_CONFIG_GLOBAL", "/dev/null".into()),
        ("GIT_CONFIG_NOSYSTEM", "1".into()),
        ("FAKE_CLAUDE_LOG", agent_log.display().to_string()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();

    let gate = common::isolated_gate(&data);
    let agents = AgentStore::new(
        gate.clone(),
        AgentsConfig {
            fixed_search_path: Some(format!("{}:/usr/bin:/bin", bin.display())),
            shell: "/bin/sh".into(),
            home: Some(home.display().to_string()),
            path_timeout: Duration::from_secs(3),
            version_timeout: Duration::from_secs(3),
            overrides: [(
                cortex_tauri_lib::agents::AgentKind::Claude,
                fake_claude().display().to_string(),
            )]
            .into(),
            base_env: Some(base.clone().into_iter().collect()),
        },
    );
    let lock = EditLock::new();
    let hub = Hub::new(gate.clone());
    let mut cc = common::config("ok", &chat_log);
    cc.env.push(("HOME".into(), home.display().to_string()));
    let chats = ChatStore::new(gate.clone(), lock.clone(), cc);
    chats.set_hub(Arc::clone(&hub));
    let terminals = TerminalStore::new(
        gate.clone(),
        Arc::clone(&agents),
        lock.clone(),
        TerminalConfig {
            base_env: Some(base),
            termination_interval: Duration::from_millis(300),
            pty: PtyOptions {
                silence: None,
                ..PtyOptions::default()
            },
            app_version: "0.0.0-test".into(),
            ..TerminalConfig::default()
        },
    );
    terminals.set_hub(Arc::clone(&hub));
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
    sessions.set_hub(Arc::clone(&hub));

    let store = BotStore::new(
        gate.clone(),
        BotStoreConfig {
            trash_dir: Some(trash),
        },
    );
    let tasks = TaskStore::new(gate.clone());
    let runner = BotRunner::new(
        Arc::clone(&store),
        Arc::clone(&tasks),
        Arc::clone(&hub),
        RunnerConfig {
            claude_bin: Some(fake_claude()),
            env: vec![
                ("FAKE_CLAUDE_SCENARIO".into(), "bot_mcp".into()),
                ("FAKE_CLAUDE_LOG".into(), bot_log.display().to_string()),
                ("FAKE_CLAUDE_MCP".into(), mcp_in.display().to_string()),
                ("FAKE_CLAUDE_MCP_OUT".into(), mcp_out.display().to_string()),
            ],
            kill_timeout: Duration::from_millis(800),
            relay: Some(PathBuf::from(env!("CARGO_BIN_EXE_cortex-tauri"))),
            turn_timeout: Duration::from_secs(20),
            ..RunnerConfig::default()
        },
    );
    let bs = Arc::clone(&store);
    let archive = Archive::with_dirs(
        store.root.clone(),
        Arc::new(move |id| bs.dir_of(id).map(|d| d.join("chats"))),
    );
    let bot_chats = ChatStore::new_for_bots(
        gate.clone(),
        lock.clone(),
        common::config("ok", &chat_log),
        archive,
    );
    bot_chats.set_hub(Arc::clone(&hub));
    bot_chats.set_planner(runner.chat_planner());
    let service = BotsService::new(
        Arc::clone(&store),
        Arc::clone(&tasks),
        Arc::clone(&runner),
        bot_chats,
        Arc::clone(&hub),
    );
    let host = Arc::new(AppHost {
        gate,
        chats: Arc::clone(&chats),
        bot_chats: None,
        terminals: Arc::clone(&terminals),
        sessions: Arc::clone(&sessions),
        runner: Arc::downgrade(&runner),
        mcp: None,
        knowledge: None,
    });
    service.set_host(host.clone() as Arc<dyn BotHost>);
    // The app's namer, as `lib.rs` installs it (no pipeline engine here).
    hub.running
        .set_namer(starter_names::namer(&store, &chats, None));
    T {
        _dir: dir,
        repo,
        agent_log,
        mcp_in,
        mcp_out,
        hub,
        chats,
        terminals,
        sessions,
        store,
        runner,
        service,
        host,
    }
}

impl T {
    fn project(&self) -> ProjectRef {
        ProjectRef {
            id: PID.into(),
            root_path: self.repo.to_string_lossy().into_owned(),
        }
    }

    fn bot(&self, name: &str, mode: PermissionMode, schedules: Vec<Schedule>) -> BotConfig {
        let mut d = store::templates()
            .into_iter()
            .find(|t| t.key == "tester")
            .unwrap()
            .draft;
        d.name = name.into();
        d.permission_mode = mode;
        d.enabled_projects = vec![PID.into()];
        d.triggers.schedules = schedules;
        self.store.create(d).unwrap().1
    }

    /// The fake bot asks these `tools/call` (after initialize and tools/list).
    fn bot_calls(&self, calls: &[Value]) {
        let text: String = calls.iter().map(|c| format!("{c}\n")).collect();
        std::fs::write(&self.mcp_in, text).unwrap();
    }

    fn run_bot(&self, bot: &BotConfig) {
        self.service
            .run_now(&bot.id, Some("Start the session.".into()))
            .unwrap();
        self.wait_idle(bot);
    }

    fn wait_idle(&self, bot: &BotConfig) {
        let deadline = Instant::now() + WAIT;
        std::thread::sleep(Duration::from_millis(50));
        while self.runner.is_active(&bot.id) || self.runner.is_queued(&bot.id) {
            assert!(Instant::now() < deadline, "the bot turn does not end");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// MCP responses of the fake bot, by JSON-RPC id.
    fn responses(&self) -> BTreeMap<i64, Value> {
        std::fs::read_to_string(&self.mcp_out)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter_map(|v| Some((v.get("id")?.as_i64()?, v)))
            .collect()
    }

    /// A running or finished item, as «Running» lists it (names resolved).
    fn item(&self, f: impl Fn(&RunningItem) -> bool) -> RunningItem {
        let deadline = Instant::now() + WAIT;
        loop {
            let all: Vec<RunningItem> = self
                .hub
                .running
                .list()
                .into_iter()
                .chain(self.hub.running.recent().into_iter().map(|r| r.item))
                .collect();
            if let Some(i) = all.into_iter().find(|i| f(i)) {
                return i;
            }
            assert!(Instant::now() < deadline, "no such running item");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn proposals(&self, bot: &BotConfig) -> Vec<mcp::Proposal> {
        mcp::proposals(&self.store.dir(&bot.id).unwrap()).items
    }

    fn session_proposal_attentions(
        &self,
        bot: &BotConfig,
    ) -> Vec<cortex_tauri_lib::attentions::Attention> {
        self.hub
            .attentions
            .list()
            .into_iter()
            .filter(|a| {
                a.kind == AttentionKind::BotProposal && a.bot_id.as_deref() == Some(bot.id.as_str())
            })
            .collect()
    }
}

fn start_session_call(id: i64, prompt: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": "cortex_start_session", "arguments": { "projectID": PID, "prompt": prompt } } })
}

/* ---------- Criteria 2, 3, 4: Accept edits → proposal; Approve (twice at once) → one Session ---------- */

#[test]
fn bot_session_in_accept_edits_is_a_proposal_until_approved() {
    let t = env();
    let bot = t.bot("Reviewer", PermissionMode::AcceptEdits, vec![]);
    // Two identical calls in the same turn: one proposal, returned twice.
    t.bot_calls(&[
        start_session_call(20, "fix the tests"),
        start_session_call(21, "fix the tests"),
    ]);
    t.run_bot(&bot);

    // Nothing started: no worktree, no Session, no agent process, nothing in «Running».
    assert_eq!(worktrees(&t.repo), 1, "only the main folder");
    assert!(t.sessions.list(PID).is_empty());
    assert_eq!(processes(&t.agent_log), 0, "no agent process");
    assert!(t
        .hub
        .running
        .list()
        .iter()
        .all(|i| i.kind != RunningKind::Session));

    // The bot got a structured «waiting for approval» with the proposal id, both times.
    let r = t.responses();
    let first = &r[&20]["result"];
    let again = &r[&21]["result"];
    assert_eq!(first["isError"], false);
    assert_eq!(first["structuredContent"]["status"], mcp::PENDING_APPROVAL);
    assert_eq!(first["structuredContent"]["created"], true);
    assert_eq!(again["structuredContent"]["created"], false, "{again}");
    let pid = first["structuredContent"]["proposalId"].as_str().unwrap();
    assert_eq!(again["structuredContent"]["proposalId"], pid);

    // One botProposal Attention with Approve and Reject, saying who, where and what.
    let atts = t.session_proposal_attentions(&bot);
    assert_eq!(atts.len(), 1, "{atts:?}");
    let a = &atts[0];
    assert_eq!(
        a.actions,
        vec![
            AttentionAction::Approve,
            AttentionAction::Reject,
            AttentionAction::Open
        ]
    );
    assert_eq!(
        a.title,
        "Reviewer wants to start a Session in alfa: fix the tests"
    );
    assert!(a.detail.contains("Agent: claude"), "{}", a.detail);
    assert_eq!(a.source.id, pid);
    let p = t.proposals(&bot);
    assert_eq!(p.len(), 1);
    assert_eq!(p[0].status, mcp::ProposalStatus::Pending);

    // Double Approve (two threads, two windows): exactly one Session and one worktree.
    let (s1, s2) = (Arc::clone(&t.service), Arc::clone(&t.service));
    let (a1, a2) = (a.clone(), a.clone());
    let h1 = std::thread::spawn(move || s1.on_attention(&a1, AttentionAction::Approve));
    let h2 = std::thread::spawn(move || s2.on_attention(&a2, AttentionAction::Approve));
    h1.join().unwrap().unwrap();
    h2.join().unwrap().unwrap();
    let list = t.sessions.list(PID);
    assert_eq!(list.len(), 1);
    assert_eq!(worktrees(&t.repo), 2);
    let session = list[0].session.clone();
    assert!(t.sessions.wait_for_agent(&session.id, WAIT));
    assert_eq!(processes(&t.agent_log), 1, "one agent process");

    // In «Running»: started by the bot, by name, in the Session worktree.
    let item = t.item(|i| i.kind == RunningKind::Session && i.source_id == session.id);
    assert_eq!(item.started_by, Starter::Bot { id: bot.id.clone() });
    assert_eq!(item.started_by_name.as_deref(), Some("Reviewer"));
    let w = item.workdir.expect("workdir");
    assert_eq!(w.kind, WorkdirKind::Session);
    assert_eq!(w.session_slug.as_deref(), Some(session.slug.as_str()));
    assert!(!item.title.contains("Claude Code · Claude Code"));

    // The proposal is approved with its outcome, the Session counts as the bot's.
    let p = t.proposals(&bot);
    assert_eq!(p[0].status, mcp::ProposalStatus::Approved);
    assert!(
        p[0].outcome
            .as_deref()
            .is_some_and(|o| o.starts_with("Session started:")),
        "{:?}",
        p[0].outcome
    );
    assert!(t
        .store
        .state(&bot.id)
        .launched_sessions
        .contains(&session.id));
    // …and the bot reads it in its next turn.
    assert!(t
        .runner
        .state_summary(&t.store.get(&bot.id).unwrap())
        .contains("Session started:"));
}

/* ---------- Criterion 3: Reject → nothing, rejected, bot notified ---------- */

#[test]
fn rejected_bot_session_starts_nothing_and_the_bot_knows() {
    let t = env();
    let bot = t.bot("Planner", PermissionMode::ApproveForMe, vec![]);
    t.bot_calls(&[start_session_call(20, "rewrite the README")]);
    t.run_bot(&bot);
    let atts = t.session_proposal_attentions(&bot);
    assert_eq!(atts.len(), 1);
    t.service
        .on_attention(&atts[0], AttentionAction::Reject)
        .unwrap();
    // A late Approve of the same proposal does nothing either.
    t.service
        .on_attention(&atts[0], AttentionAction::Approve)
        .unwrap();
    assert_eq!(worktrees(&t.repo), 1);
    assert!(t.sessions.list(PID).is_empty());
    assert_eq!(processes(&t.agent_log), 0);
    let p = t.proposals(&bot);
    assert_eq!(p[0].status, mcp::ProposalStatus::Rejected);
    assert_eq!(
        p[0].outcome.as_deref(),
        Some("Rejected by the user: no Session was started.")
    );
    let summary = t.runner.state_summary(&t.store.get(&bot.id).unwrap());
    assert!(
        summary.contains("Rejected") && summary.contains("no Session was started"),
        "{summary}"
    );
}

/* ---------- Criterion 1 end to end: «Full access» starts directly ---------- */

#[test]
fn full_access_starts_the_session_directly() {
    let t = env();
    let bot = t.bot("Builder", PermissionMode::FullAccess, vec![]);
    t.bot_calls(&[start_session_call(20, "add a test")]);
    t.run_bot(&bot);
    assert!(t.session_proposal_attentions(&bot).is_empty());
    assert_eq!(t.sessions.list(PID).len(), 1);
    assert_eq!(worktrees(&t.repo), 2);
    let r = t.responses();
    assert!(r[&20]["result"].get("structuredContent").is_none());
    let sid = t.sessions.list(PID)[0].session.id.clone();
    let item = t.item(|i| i.kind == RunningKind::Session && i.source_id == sid);
    assert_eq!(item.started_by, Starter::Bot { id: bot.id.clone() });
    assert_eq!(item.started_by_name.as_deref(), Some("Builder"));
    assert!(t.sessions.wait_for_agent(&sid, WAIT));
}

/* ---------- Criterion 5: every start path, its Starter and a resolved name ---------- */

#[test]
fn starter_audit_every_start_path() {
    let t = env();
    let p = t.project();
    let bot = t.bot(
        "Auditor",
        PermissionMode::FullAccess,
        vec![Schedule {
            id: "morning".into(),
            cron: "0 9 * * 1-5".into(),
            prompt: "Morning round.".into(),
            enabled: true,
        }],
    );
    let by_bot = Starter::Bot { id: bot.id.clone() };

    // 1. Chat turn, yours: by you, in the project folder.
    let c = t.chats.create(&p, CreateChatOpts::default()).unwrap();
    t.chats.send(&p, &c.id, "hello", Arc::new(|_| {})).unwrap();
    let i = t.item(|i| i.kind == RunningKind::ChatTurn && i.source_id == c.id);
    assert_eq!(i.started_by, Starter::User);
    assert_eq!(i.started_by_name, None);
    assert_eq!(i.workdir.unwrap().kind, WorkdirKind::Project);

    // 2. Chat turn by a bot (`cortex_send_to_chat`): by the bot, by name.
    let cid = t
        .host
        .send_to_chat(&bot, PID, None, "from the bot")
        .unwrap();
    let i = t.item(|i| i.kind == RunningKind::ChatTurn && i.source_id == cid);
    assert_eq!(i.started_by, by_bot);
    assert_eq!(i.started_by_name.as_deref(), Some("Auditor"));

    // 3. Terminal, yours: by you; the title does not repeat the program.
    let info = t
        .terminals
        .open(
            &p,
            TerminalProgram::Codex,
            ChatWorkspace::default(),
            80,
            24,
            false,
            Arc::new(|_| {}),
        )
        .unwrap();
    let tid = info.terminal.id.clone();
    let i = t.item(|i| i.kind == RunningKind::Terminal && i.source_id == tid);
    assert_eq!(i.started_by, Starter::User);
    assert_eq!(i.title, "Codex", "no «Codex · Codex»");
    assert_eq!(i.workdir.unwrap().kind, WorkdirKind::Project);
    t.terminals.stop_and_wait(&tid);

    // 4. Terminal by a bot (`cortex_open_terminal`): by the bot.
    let tid = t.host.open_terminal(&bot, PID, "codex", None).unwrap();
    let i = t.item(|i| i.kind == RunningKind::Terminal && i.source_id == tid);
    assert_eq!(i.started_by, by_bot);
    assert_eq!(i.started_by_name.as_deref(), Some("Auditor"));
    t.terminals.stop_and_wait(&tid);

    // 5. Session, yours: by you, in its worktree.
    let v = t
        .sessions
        .start(
            PID,
            "alfa",
            &p.root_path,
            None,
            "a task of mine",
            AgentKind::Claude,
            None,
        )
        .unwrap();
    let sid = v.session.id.clone();
    let i = t.item(|i| i.kind == RunningKind::Session && i.source_id == sid);
    assert_eq!(i.started_by, Starter::User);
    assert_eq!(
        i.workdir.unwrap().session_slug.as_deref(),
        Some(v.session.slug.as_str())
    );
    assert!(t.sessions.wait_for_agent(&sid, WAIT));

    // 6. Session by a bot (`cortex_start_session`, here allowed by «Full access»).
    let sid = t
        .host
        .start_session(&bot, PID, "a task of the bot", None)
        .unwrap();
    let i = t.item(|i| i.kind == RunningKind::Session && i.source_id == sid);
    assert_eq!(i.started_by, by_bot);
    assert_eq!(i.started_by_name.as_deref(), Some("Auditor"));
    assert!(t.sessions.wait_for_agent(&sid, WAIT));

    // 7. Bot turn from «Run now»: by you.
    t.run_bot(&bot);
    let i = t.item(|i| i.kind == RunningKind::Bot && i.started_by == Starter::User);
    assert_eq!(i.started_by_name, None);

    // 8. Bot turn from a schedule: «by the 9:00 schedule».
    t.runner
        .request(RunRequest {
            bot_id: bot.id.clone(),
            trigger: Trigger::Schedule {
                schedule_id: "morning".into(),
            },
            prompt: "Morning round.".into(),
        })
        .unwrap();
    t.wait_idle(&bot);
    let i = t.item(|i| i.kind == RunningKind::Bot && i.started_by == Starter::Schedule);
    assert_eq!(i.started_by_name.as_deref(), Some("9:00"));

    // 9. Bot turn as a pipeline step: by the pipeline, with its node. Without a live run the name
    //    falls back to a generic label (the live name is tested in `tests/pipeline.rs`).
    t.runner
        .request(RunRequest {
            bot_id: bot.id.clone(),
            trigger: Trigger::Pipeline {
                run_id: "20261206-090000-abcd".into(),
                node_id: "review".into(),
            },
            prompt: "Pipeline step.".into(),
        })
        .unwrap();
    t.wait_idle(&bot);
    let i =
        t.item(|i| i.kind == RunningKind::Bot && matches!(i.started_by, Starter::Pipeline { .. }));
    assert_eq!(i.step.as_deref(), Some("review"));
    assert_eq!(i.started_by_name.as_deref(), Some("a pipeline"));

    // A deleted bot: a generic label, never the id.
    t.store.delete(&bot.id).unwrap();
    let i = t.item(|i| i.kind == RunningKind::Session && i.started_by == by_bot);
    assert_eq!(i.started_by_name.as_deref(), Some("a bot"));
}
