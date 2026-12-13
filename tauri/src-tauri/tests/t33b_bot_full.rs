//! T33b: a bot in «Full access» may set Full (`cortex_set_chat_full`) on an area chat of an enabled
//! area and on its own chat. Never in another mode, never outside its areas, never on an Ask chat or
//! the Cortex chat; on a main folder only after the user's own confirmation. «Set by» is persisted
//! and shown; a lowered bot loses its Full chats at the next turn, with one line; its own Full turn
//! has no tool flags. FAKE Claude only, fixtures under /tmp.
#![cfg(unix)]

mod common;

use common::{arg_after, config, fake_claude, isolated_gate, tmp, ChatEnv, Collector};
use cortex_tauri_lib::bots::engine;
use cortex_tauri_lib::bots::mcp::{self, BotHost, HostProject, McpServer, SET_CHAT_FULL};
use cortex_tauri_lib::bots::model::{BotConfig, PermissionMode};
use cortex_tauri_lib::bots::runner::{BotRunner, RunnerConfig};
use cortex_tauri_lib::bots::store::{self as bot_store, BotStore, BotStoreConfig};
use cortex_tauri_lib::chat::archive::Archive;
use cortex_tauri_lib::chat::full_mode;
use cortex_tauri_lib::chat::model::{ChatKind, ChatMode, ChatWorkspace, Conversation, Role};
use cortex_tauri_lib::chat::store::{BotFullOutcome, ChatStore, CreateChatOpts, ProjectRef};
use cortex_tauri_lib::error::{CortexError, CortexResult};
use cortex_tauri_lib::hub::Hub;
use cortex_tauri_lib::lock::EditLock;
use cortex_tauri_lib::mcp_registry::scope::TurnMcp;
use cortex_tauri_lib::tasks::{Task, TaskStore};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const T: Duration = Duration::from_secs(15);
const SESSION: &str = "AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE";
const TOOL_FLAGS: [&str; 3] = ["--tools", "--allowedTools", "--disallowedTools"];

/// The app's side for the bot: the area and the two chat stores (the rest is not used here).
struct Host {
    area: HostProject,
    /// T34: areas not enabled for the bots.
    others: Vec<HostProject>,
    chats: Arc<ChatStore>,
    bot_chats: Arc<ChatStore>,
}

fn no() -> CortexError {
    CortexError::NotAvailable("not in this test".into())
}

impl BotHost for Host {
    fn projects(&self) -> Vec<HostProject> {
        let mut v = vec![self.area.clone()];
        v.extend(self.others.iter().cloned());
        v
    }
    fn project_status(&self, _p: &str) -> CortexResult<Value> {
        Ok(json!({ "chats": [], "terminals": [], "sessions": [] }))
    }
    fn read_chat(&self, _p: &str, _c: &str) -> CortexResult<Value> {
        Err(no())
    }
    fn session_project(&self, _s: &str) -> Option<String> {
        None
    }
    fn session_diff(&self, _s: &str) -> CortexResult<Value> {
        Err(no())
    }
    fn chat_writes_main(&self, p: &str, c: &str) -> CortexResult<bool> {
        // As the app's host (T34, M5).
        Ok(cortex_tauri_lib::bot_host::chat_writes_main(
            &self.chats.open(p, c)?,
        ))
    }
    fn new_chat_writes_main(&self, _p: &str) -> bool {
        false
    }
    fn start_session(
        &self,
        _b: &BotConfig,
        _p: &str,
        _t: &str,
        _a: Option<&str>,
    ) -> CortexResult<String> {
        Err(no())
    }
    fn open_terminal(
        &self,
        _b: &BotConfig,
        _p: &str,
        _t: &str,
        _s: Option<&str>,
    ) -> CortexResult<String> {
        Err(no())
    }
    fn send_to_chat(
        &self,
        _b: &BotConfig,
        _p: &str,
        c: Option<&str>,
        _t: &str,
    ) -> CortexResult<String> {
        Ok(c.unwrap_or("new").to_string())
    }
    fn merge_session(&self, _s: &str) -> CortexResult<String> {
        Err(no())
    }
    fn task_created(&self, _t: &Task) {}
    fn task_replied(&self, _t: &Task) {}
    fn set_chat_full(
        &self,
        bot: &BotConfig,
        project_id: &str,
        chat_id: &str,
    ) -> CortexResult<BotFullOutcome> {
        self.chats
            .set_full_by_bot(project_id, chat_id, &bot.id, &bot.name)
    }
    fn set_own_chat_full(&self, bot: &BotConfig, chat_id: &str) -> CortexResult<BotFullOutcome> {
        self.bot_chats
            .set_full_by_bot(&bot.id, chat_id, &bot.id, &bot.name)
    }
}

struct W {
    env: ChatEnv,
    bots: Arc<BotStore>,
    tasks: Arc<TaskStore>,
    hub: Arc<Hub>,
    runner: Arc<BotRunner>,
    bot_chats: Arc<ChatStore>,
    /// T34: a second area, not enabled for the bots.
    others: Vec<HostProject>,
}

fn world() -> W {
    world_with(&[])
}

/// T34: the world with more variables for the fake (both chat stores) and a second area.
fn world_with(extra: &[(&str, String)]) -> W {
    let more: Vec<(String, String)> = extra
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect();
    let m = more.clone();
    let env = ChatEnv::with(move |c| c.env.extend(m));
    let gate = isolated_gate(&env.data);
    let bots = BotStore::new(
        Arc::clone(&gate),
        BotStoreConfig {
            trash_dir: Some(env.dir.path().join("Trash")),
        },
    );
    let tasks = TaskStore::new(Arc::clone(&gate));
    let hub = Hub::new(Arc::clone(&gate));
    let runner = BotRunner::new(
        Arc::clone(&bots),
        Arc::clone(&tasks),
        Arc::clone(&hub),
        RunnerConfig {
            claude_bin: Some(fake_claude()),
            relay: Some(PathBuf::from(env!("CARGO_BIN_EXE_cortex-tauri"))),
            ..Default::default()
        },
    );
    let bs = Arc::clone(&bots);
    let archive = Archive::with_dirs(
        bots.root.clone(),
        Arc::new(move |id| bs.dir_of(id).map(|d| d.join("chats"))),
    );
    let mut cfg = config("ok", &env.log);
    cfg.env.extend(more);
    let bot_chats = ChatStore::new_for_bots(gate, EditLock::new(), cfg, archive);
    let beta = env.dir.path().join("beta");
    std::fs::create_dir_all(&beta).unwrap();
    let others = vec![HostProject {
        id: "0B0B0B0B-1111-2222-3333-444444444444".into(),
        name: "beta".into(),
        root_path: beta.to_string_lossy().into_owned(),
        missing: false,
    }];
    bot_chats.set_planner(runner.chat_planner());
    // As `lib.rs` wires them.
    env.store
        .set_bot_full_check(mcp::full_check(Arc::clone(&bots)));
    bot_chats.set_bot_full_check(mcp::full_check(Arc::clone(&bots)));
    let host = Arc::new(Host {
        area: HostProject {
            id: env.project.id.clone(),
            name: "alfa".into(),
            root_path: env.project.root_path.clone(),
            missing: false,
        },
        others: others.clone(),
        chats: Arc::clone(&env.store),
        bot_chats: Arc::clone(&bot_chats),
    });
    runner.set_host(host as Arc<dyn BotHost>);
    W {
        env,
        bots,
        tasks,
        hub,
        runner,
        bot_chats,
        others,
    }
}

impl W {
    fn bot(&self, name: &str, mode: PermissionMode, enabled: bool) -> BotConfig {
        let mut d = bot_store::templates()
            .into_iter()
            .find(|t| t.key == "tester")
            .unwrap()
            .draft;
        d.name = name.into();
        d.triggers.schedules.clear();
        d.permission_mode = mode;
        d.enabled_projects = if enabled {
            vec![self.env.project.id.clone()]
        } else {
            vec![]
        };
        self.bots.create(d).unwrap().1
    }

    fn server(&self, bot: &BotConfig, chat: Option<&str>) -> McpServer {
        McpServer {
            bot_id: bot.id.clone(),
            run_id: "t33b".into(),
            current_task: None,
            chain_parent: None,
            chat_id: chat.map(str::to_string),
            store: Arc::clone(&self.bots),
            tasks: Arc::clone(&self.tasks),
            hub: Arc::clone(&self.hub),
            // The runner's host (the same stores).
            host: Arc::new(Host {
                area: HostProject {
                    id: self.env.project.id.clone(),
                    name: "alfa".into(),
                    root_path: self.env.project.root_path.clone(),
                    missing: false,
                },
                others: self.others.clone(),
                chats: Arc::clone(&self.env.store),
                bot_chats: Arc::clone(&self.bot_chats),
            }),
            planned: None,
        }
    }

    /// A Session worktree of the area.
    fn worktree(&self) -> ChatWorkspace {
        let wt = self.env.dir.path().join("worktree-uno");
        std::fs::create_dir_all(&wt).unwrap();
        let json = format!(
            r#"{{"version":2,"sessions":[{{"id":"{SESSION}","projectID":"{}","title":"One","slug":"one","branch":"cortex/one","baseBranch":"main","repositoryPath":"/tmp","worktreePath":"{}","createdAt":"2026-12-01T10:00:00Z","status":"waiting"}}]}}"#,
            self.env.project.id,
            wt.display()
        );
        std::fs::write(self.env.data.join("sessions.json"), json).unwrap();
        ChatWorkspace {
            session_id: Some(SESSION.into()),
            ..Default::default()
        }
    }

    fn area_chat(&self, workspace: Option<ChatWorkspace>) -> String {
        self.env
            .store
            .create(
                &self.env.project,
                CreateChatOpts {
                    workspace,
                    ..Default::default()
                },
            )
            .unwrap()
            .id
    }

    fn area(&self, chat: &str) -> Conversation {
        self.env.store.open(&self.env.project.id, chat).unwrap()
    }

    fn place(&self, bot: &BotConfig) -> ProjectRef {
        ProjectRef {
            id: bot.id.clone(),
            root_path: self
                .bots
                .dir(&bot.id)
                .unwrap()
                .to_string_lossy()
                .into_owned(),
        }
    }

    fn last_args(&self) -> Vec<String> {
        self.env.calls().last().expect("a turn").0.clone()
    }

    /// The bot's log entries that record a mode change.
    fn mode_logs(&self, bot: &BotConfig) -> Vec<String> {
        let dir = self.bots.dir(&bot.id).unwrap();
        self.bots
            .logs(&bot.id)
            .into_iter()
            .map(|rel| std::fs::read_to_string(dir.join(rel)).unwrap())
            .filter(|t| t.contains("· chat mode"))
            .collect()
    }
}

fn set_full(server: &McpServer, args: Value) -> (bool, String) {
    let line = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": SET_CHAT_FULL, "arguments": args } })
    .to_string();
    let out: Value = serde_json::from_str(&server.handle_line(&line).unwrap()).unwrap();
    (
        out["result"]["isError"].as_bool().unwrap(),
        out["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string(),
    )
}

fn system_lines(c: &Conversation) -> Vec<String> {
    c.messages
        .iter()
        .filter(|m| m.role == Role::System)
        .map(|m| m.text.clone())
        .collect()
}

fn send(store: &Arc<ChatStore>, p: &ProjectRef, id: &str, text: &str) {
    let col = Collector::new();
    store.send(p, id, text, col.sink()).unwrap();
    col.wait_finished(T);
}

/* ---------- Area chats ---------- */

#[test]
fn a_full_access_bot_sets_full_on_an_enabled_areas_worktree_chat() {
    let w = world();
    let bot = w.bot("Ops", PermissionMode::FullAccess, true);
    let ws = w.worktree();
    let chat = w.area_chat(Some(ws));
    let (err, text) = set_full(
        &w.server(&bot, None),
        json!({ "projectID": w.env.project.id, "chatID": chat }),
    );
    assert!(!err, "{text}");
    assert!(text.contains("Full set on"), "{text}");
    let c = w.area(&chat);
    assert_eq!(c.mode, ChatMode::Full);
    assert_eq!(c.mode_set_by.as_ref().map(|b| b.name.as_str()), Some("Ops"));
    assert_eq!(
        system_lines(&c),
        vec!["Mode Read → Full: set by “Ops” (Full access).".to_string()]
    );
    // In the bot's history too.
    let logs = w.mode_logs(&bot);
    assert_eq!(logs.len(), 1, "{logs:?}");
    assert!(logs[0].contains("Mode Read → Full"), "{}", logs[0]);
    // A second call changes nothing and writes no other line.
    let (err, text) = set_full(
        &w.server(&bot, None),
        json!({ "projectID": w.env.project.id, "chatID": chat }),
    );
    assert!(!err && text.contains("already Full"), "{text}");
    assert_eq!(system_lines(&w.area(&chat)).len(), 1);

    // «Set by» is persisted (optional key) and survives a restart.
    let again = w.env.restart("ok");
    let c = again.open(&w.env.project.id, &chat).unwrap();
    assert_eq!(c.mode, ChatMode::Full);
    assert_eq!(
        c.mode_set_by.as_ref().map(|b| b.bot_id.to_uppercase()),
        Some(bot.id.to_uppercase())
    );
    let raw = std::fs::read_dir(w.env.data.join("conversations").join(&w.env.project.id))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.to_string_lossy()
                .to_uppercase()
                .contains(&chat.to_uppercase())
        })
        .map(|p| std::fs::read_to_string(p).unwrap())
        .expect("the chat's file");
    assert!(raw.contains("\"modeSetBy\""), "{raw}");

    // Its turn is a T33 Full turn (no tool flags), and Full holds.
    send(&w.env.store, &w.env.project, &chat, "go");
    let args = w.last_args();
    for f in TOOL_FLAGS.iter().chain(&["--permission-mode"]) {
        assert!(!args.iter().any(|a| a == f), "{f} in {args:?}");
    }
    // T33 review, T34 (M6): a Full set by a bot loads the settings a terminal claude loads, as the
    // user's own Full, under the turn's sandbox (`--settings`).
    assert_eq!(
        arg_after(&args, "--setting-sources").as_deref(),
        Some("user,project,local")
    );
    assert!(arg_after(&args, "--settings").is_some(), "{args:?}");
    assert_eq!(w.area(&chat).mode, ChatMode::Full);

    // The user's own choice clears «set by».
    w.env
        .store
        .set_mode(&w.env.project.id, &chat, ChatMode::ReadOnly, false)
        .unwrap();
    assert!(w.area(&chat).mode_set_by.is_none());
}

#[test]
fn on_a_main_folder_only_the_users_confirmation_lets_a_bot_set_full() {
    let w = world();
    let bot = w.bot("Ops", PermissionMode::FullAccess, true);
    let chat = w.area_chat(None);
    let args = json!({ "projectID": w.env.project.id, "chatID": chat });
    let (err, text) = set_full(&w.server(&bot, None), args.clone());
    assert!(err, "{text}");
    assert!(text.contains("needs your confirmation"), "{text}");
    let c = w.area(&chat);
    assert_eq!(c.mode, ChatMode::ReadOnly, "the chat keeps its mode");
    assert!(c.mode_set_by.is_none());
    let lines = system_lines(&c);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].starts_with("“Ops” asked for Full"), "{}", lines[0]);
    assert!(
        !full_mode::confirmed(&w.env.data, &w.env.project.id),
        "a bot never gives the area's confirmation"
    );
    assert!(w.mode_logs(&bot).is_empty(), "no change, no history entry");
    // A retry does not add another line.
    assert!(set_full(&w.server(&bot, None), args.clone()).0);
    assert_eq!(system_lines(&w.area(&chat)).len(), 1);

    // Once the user confirmed the area, the bot may.
    full_mode::confirm(&w.env.data, &w.env.project.id).unwrap();
    let (err, text) = set_full(&w.server(&bot, None), args.clone());
    assert!(!err, "{text}");
    assert_eq!(w.area(&chat).mode, ChatMode::Full);

    // T33 review: the user's Revoke lowers a bot's Full on the main folder too, at once, with its
    // line and without «set by»; the bot cannot set it again until the user confirms again.
    let lowered = w.env.store.revoke_full_mode(&w.env.project.id).unwrap();
    assert_eq!(lowered, vec![chat.to_uppercase()]);
    let c = w.area(&chat);
    assert_eq!(c.mode, ChatMode::ReadOnly);
    assert!(c.mode_set_by.is_none());
    let last = system_lines(&c).last().cloned().unwrap_or_default();
    assert!(last.starts_with("Mode Full → Read:"), "{last}");
    let (err, text) = set_full(&w.server(&bot, None), args);
    assert!(err && text.contains("needs your confirmation"), "{text}");
    assert_eq!(w.area(&chat).mode, ChatMode::ReadOnly);
}

#[test]
fn only_a_full_access_bot_and_only_in_an_enabled_area() {
    let w = world();
    let ws = w.worktree();
    let chat = w.area_chat(Some(ws));
    let args = json!({ "projectID": w.env.project.id, "chatID": chat });
    for (i, mode) in [
        PermissionMode::Ask,
        PermissionMode::AcceptEdits,
        PermissionMode::ApproveForMe,
    ]
    .into_iter()
    .enumerate()
    {
        let bot = w.bot(&format!("B{i}"), mode, true);
        let (err, text) = set_full(&w.server(&bot, None), args.clone());
        assert!(err, "{mode:?}: {text}");
        assert!(
            text.starts_with("Refused:") && text.contains(mode.label()),
            "{text}"
        );
    }
    let outsider = w.bot("Outsider", PermissionMode::FullAccess, false);
    let (err, text) = set_full(&w.server(&outsider, None), args);
    assert!(err && text.contains("not enabled"), "{text}");
    let c = w.area(&chat);
    assert_eq!(c.mode, ChatMode::ReadOnly);
    assert!(system_lines(&c).is_empty(), "a refusal changes nothing");
}

#[test]
fn never_an_ask_chat_nor_the_cortex_chat() {
    let w = world();
    let bot = w.bot("Ops", PermissionMode::FullAccess, true);
    full_mode::confirm(&w.env.data, &w.env.project.id).unwrap();
    let ask = w
        .env
        .store
        .create(
            &w.env.project,
            CreateChatOpts {
                kind: Some(ChatKind::Ask),
                ..Default::default()
            },
        )
        .unwrap()
        .id;
    let (err, text) = set_full(
        &w.server(&bot, None),
        json!({ "projectID": w.env.project.id, "chatID": ask }),
    );
    assert!(err && text.contains("Ask chat"), "{text}");
    assert_eq!(w.area(&ask).mode, ChatMode::ReadOnly);

    // The Cortex chat (home).
    let dir = tmp();
    let d = dir.path().join("chats");
    let d2 = d.clone();
    let home = ChatStore::new_for_cortex(
        isolated_gate(&w.env.data),
        EditLock::new(),
        config("ok", &w.env.log),
        Archive::with_dirs(d, Arc::new(move |_| Some(d2.clone()))),
    );
    home.set_bot_full_check(mcp::full_check(Arc::clone(&w.bots)));
    let place = ProjectRef {
        id: "CORTEX".into(),
        root_path: dir.path().to_string_lossy().into_owned(),
    };
    let id = home.create(&place, CreateChatOpts::default()).unwrap().id;
    assert!(matches!(
        home.set_full_by_bot(&place.id, &id, &bot.id, &bot.name),
        Err(CortexError::NotAvailable(_))
    ));
    assert_eq!(home.open(&place.id, &id).unwrap().mode, ChatMode::ReadOnly);
}

/* ---------- The bot's own chat ---------- */

#[test]
fn the_bots_own_full_chat_runs_without_tool_flags() {
    let w = world();
    let bot = w.bot("Ops", PermissionMode::FullAccess, true);
    let place = w.place(&bot);
    let chat = w
        .bot_chats
        .create(&place, CreateChatOpts::default())
        .unwrap()
        .id;
    send(&w.bot_chats, &place, &chat, "before");
    let before = w.last_args();
    assert!(before.iter().any(|a| a == "--tools"), "{before:?}");

    let (err, text) = set_full(&w.server(&bot, Some(&chat)), json!({}));
    assert!(!err, "{text}");
    let c = w.bot_chats.open(&place.id, &chat).unwrap();
    assert_eq!(c.mode, ChatMode::Full);
    assert_eq!(c.mode_set_by.as_ref().map(|b| b.name.as_str()), Some("Ops"));
    assert_eq!(w.mode_logs(&bot).len(), 1);

    send(&w.bot_chats, &place, &chat, "after");
    let args = w.last_args();
    for f in TOOL_FLAGS.iter().chain(&["--permission-mode"]) {
        assert!(!args.iter().any(|a| a == f), "{f} in {args:?}");
    }
    // Still the bot's: only the user's settings (never settings from its own folder), its MCP
    // servers only, its rules file (gone with the turn), its system prompt, its areas.
    assert_eq!(
        arg_after(&args, "--setting-sources").as_deref(),
        Some("user")
    );
    assert!(args.iter().any(|a| a == "--strict-mcp-config"), "{args:?}");
    let settings = arg_after(&args, "--settings").expect("--settings");
    assert!(
        !std::path::Path::new(&settings).exists(),
        "the turn's settings file is removed with the turn"
    );
    assert!(arg_after(&args, "--append-system-prompt")
        .unwrap()
        .contains("This chat is in Full"));
    assert_eq!(
        arg_after(&args, "--add-dir").as_deref(),
        Some(w.env.project.root_path.as_str())
    );
    assert_eq!(
        w.bot_chats.open(&place.id, &chat).unwrap().mode,
        ChatMode::Full
    );
    // The rules keep `cortex` and the granted tools, deny a read-only grant's others, and keep the
    // bot's control files and the areas' folders out of Edit/Write.
    let mut extra = TurnMcp::default();
    extra.allowed = vec!["mcp__gws__read".into()];
    extra.disallowed = vec!["mcp__gws__send".into()];
    let (allow, deny) = engine::claude_full_rules(
        &extra,
        std::path::Path::new("/tmp/d/bots/ops"),
        &["/tmp/alfa".to_string()],
        &["/tmp/d/*.json".to_string()],
    );
    assert_eq!(
        allow,
        vec!["mcp__cortex".to_string(), "mcp__gws__read".into()]
    );
    assert_eq!(deny[0], "mcp__gws__send");
    for rule in [
        "Edit(//tmp/d/bots/ops/bot.json)",
        "Write(//tmp/d/bots/ops/bot.json)",
        "Edit(//tmp/d/bots/ops/registro/**)",
        "Write(//tmp/d/bots/ops/.claude/**)",
        "Edit(//tmp/alfa/**)",
        "Write(//tmp/alfa/**)",
        "Edit(//tmp/d/*.json)",
    ] {
        assert!(deny.iter().any(|d| d == rule), "{rule} not in {deny:?}");
    }
    // T34 (H2a): and the Bash sandbox, strict, with the denied paths out of its writes.
    assert_eq!(
        mcp::full_settings_json(
            &allow,
            &deny[..1],
            &["/tmp/d/bots/ops/bot.json".to_string()]
        ),
        json!({ "permissions": { "allow": ["mcp__cortex", "mcp__gws__read"], "deny": ["mcp__gws__send"] },
                "sandbox": { "enabled": true, "allowUnsandboxedCommands": false, "failIfUnavailable": true,
                             "filesystem": { "denyWrite": ["/tmp/d/bots/ops/bot.json"] } } })
    );

    // Without a chat (a background run) and without an area: refused.
    let (err, text) = set_full(&w.server(&bot, None), json!({}));
    assert!(err && text.contains("not answering in one"), "{text}");
}

/* ---------- Lowered later ---------- */

#[test]
fn lowering_the_bots_mode_drops_its_full_chats_at_the_next_turn_with_a_line() {
    let w = world();
    let bot = w.bot("Ops", PermissionMode::FullAccess, true);
    let ws = w.worktree();
    let area_chat = w.area_chat(Some(ws));
    let place = w.place(&bot);
    let own = w
        .bot_chats
        .create(&place, CreateChatOpts::default())
        .unwrap()
        .id;
    assert!(
        !set_full(
            &w.server(&bot, None),
            json!({ "projectID": w.env.project.id, "chatID": area_chat })
        )
        .0
    );
    assert!(!set_full(&w.server(&bot, Some(&own)), json!({})).0);

    w.bots
        .modify(&bot.id, |b| b.permission_mode = PermissionMode::AcceptEdits)
        .unwrap();

    send(&w.env.store, &w.env.project, &area_chat, "go");
    let c = w.area(&area_chat);
    assert_eq!(c.mode, ChatMode::ReadOnly);
    assert!(c.mode_set_by.is_none());
    let last = system_lines(&c).last().cloned().unwrap();
    assert_eq!(
        last,
        "Mode Full → Read: set by “Ops”, but “Ops” is in “Accept edits”: only a bot in “Full access” can use Full."
    );
    assert_eq!(
        arg_after(&w.last_args(), "--permission-mode").as_deref(),
        Some("default")
    );

    send(&w.bot_chats, &place, &own, "go");
    let c = w.bot_chats.open(&place.id, &own).unwrap();
    assert_eq!(c.mode, ChatMode::ReadOnly);
    assert!(system_lines(&c)
        .last()
        .unwrap()
        .starts_with("Mode Full → Read: set by “Ops”, but “Ops” is in “Accept edits”"));
    // Back to the bot mode's tools.
    let args = w.last_args();
    assert_eq!(
        arg_after(&args, "--tools").as_deref(),
        Some("Read,Glob,Grep")
    );
}

#[test]
fn a_disabled_area_a_copy_a_terminal_and_a_damaged_key_never_keep_a_bots_full() {
    let w = world();
    let bot = w.bot("Ops", PermissionMode::FullAccess, true);
    let ws = w.worktree();
    let chat = w.area_chat(Some(ws));
    let args = json!({ "projectID": w.env.project.id, "chatID": chat });
    assert!(!set_full(&w.server(&bot, None), args.clone()).0);

    // A copy stays the bot's.
    let dup = w.env.store.duplicate(&w.env.project.id, &chat).unwrap().id;
    assert_eq!(
        w.area(&dup).mode_set_by.as_ref().map(|b| b.name.as_str()),
        Some("Ops")
    );
    assert!(w.env.store.bot_full_holds(&w.area(&chat)));

    // The area is no longer enabled for the bot: a bound terminal would start in Read, and the
    // chat's next turn lowers it, with its line.
    w.bots
        .modify(&bot.id, |b| b.enabled_projects.clear())
        .unwrap();
    assert!(!w.env.store.bot_full_holds(&w.area(&chat)));
    assert!(!w.env.store.bot_full_holds(&w.area(&dup)));
    send(&w.env.store, &w.env.project, &chat, "go");
    let c = w.area(&chat);
    assert_eq!(c.mode, ChatMode::ReadOnly);
    assert!(
        system_lines(&c)
            .last()
            .unwrap()
            .contains("the area is not enabled for “Ops”"),
        "{:?}",
        system_lines(&c)
    );

    // The user picking Full on a bot-set Full makes it the user's.
    w.bots
        .modify(&bot.id, |b| {
            b.enabled_projects = vec![w.env.project.id.clone()]
        })
        .unwrap();
    assert!(!set_full(&w.server(&bot, None), args).0);
    w.env
        .store
        .set_mode(&w.env.project.id, &chat, ChatMode::Full, false)
        .unwrap();
    assert!(w.area(&chat).mode_set_by.is_none());

    // A damaged `modeSetBy` is an unknown bot: never the user's Full.
    let c: Conversation = serde_json::from_value({
        let mut v = serde_json::to_value(w.area(&dup)).unwrap();
        v["modeSetBy"] = json!("garbled");
        v
    })
    .unwrap();
    assert!(c.mode_set_by.is_some());
    assert!(!w.env.store.bot_full_holds(&c));
}

#[test]
fn a_full_bot_never_keeps_a_change_to_its_own_settings_nor_writes_cortex_data() {
    let w = world();
    let bot = w.bot("Ops", PermissionMode::FullAccess, true);
    let other = w.bot("Other", PermissionMode::Ask, false);
    // Edit/Write denied on Cortex's data and on the other bots' folders, never on its own folder.
    let paths = w.runner.cortex_paths(&bot);
    let data = w.env.data.to_string_lossy().into_owned();
    let other_dir = format!("{}/**", w.bots.dir(&other.id).unwrap().to_string_lossy());
    let own_dir = w.bots.dir(&bot.id).unwrap().to_string_lossy().into_owned();
    for p in [
        format!("{data}/*.json"),
        format!("{data}/conversations/**"),
        other_dir,
        format!("{}/*/bot.json", w.bots.root.to_string_lossy()),
    ] {
        assert!(paths.contains(&p), "{p} not in {paths:?}");
    }
    assert!(paths.iter().all(|p| !p.starts_with(&own_dir)), "{paths:?}");

    // bot.json changed outside Cortex during a Full turn (any path, any case, Bash): put back.
    let file = w.bots.dir(&bot.id).unwrap().join("bot.json");
    let before = std::fs::read(&file).unwrap();
    let g = w.bots.guard_config(&bot.id).unwrap();
    let forged = String::from_utf8(before.clone())
        .unwrap()
        .replace("\"fullAccess\"", "\"fullAccess\" ");
    std::fs::write(&file, forged).unwrap();
    assert!(w.bots.restore_config(&g));
    assert_eq!(std::fs::read(&file).unwrap(), before);
    // Cortex writing another bot's file meanwhile does not hide it.
    let g = w.bots.guard_config(&bot.id).unwrap();
    let forged = String::from_utf8(before.clone())
        .unwrap()
        .replace("\"fullAccess\"", "\"fullAccess\" ");
    std::fs::write(&file, forged).unwrap();
    w.bots
        .modify(&other.id, |b| {
            b.permission_mode = PermissionMode::AcceptEdits
        })
        .unwrap();
    assert!(w.bots.restore_config(&g));
    assert_eq!(std::fs::read(&file).unwrap(), before);
    // A change Cortex made itself (the user's settings) stays.
    let g = w.bots.guard_config(&bot.id).unwrap();
    w.bots
        .modify(&bot.id, |b| b.permission_mode = PermissionMode::Ask)
        .unwrap();
    assert!(!w.bots.restore_config(&g));
    assert_eq!(
        w.bots.get(&bot.id).unwrap().permission_mode,
        PermissionMode::Ask
    );
}

/* ---------- T34 ---------- */

fn tool(server: &McpServer, name: &str, args: Value) -> (bool, String) {
    let line = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": name, "arguments": args } })
    .to_string();
    let out: Value = serde_json::from_str(&server.handle_line(&line).unwrap()).unwrap();
    (
        out["result"]["isError"].as_bool().unwrap(),
        out["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string(),
    )
}

fn settings_copies(copy: &std::path::Path) -> Vec<Value> {
    std::fs::read_to_string(copy)
        .unwrap_or_default()
        .split_terminator("\n--fine-settings--\n")
        .filter(|b| !b.trim().is_empty())
        .map(|b| serde_json::from_str(b).unwrap())
        .collect()
}

#[test]
fn t34_the_bots_full_turn_runs_in_the_sandbox_with_cortex_and_every_area_out_of_its_writes() {
    let copy = std::env::temp_dir().join(format!("cortex-t34b-{}.settings", uuid::Uuid::new_v4()));
    let w = world_with(&[(
        "FAKE_CLAUDE_SETTINGS_COPY",
        copy.to_string_lossy().into_owned(),
    )]);
    let bot = w.bot("Ops", PermissionMode::FullAccess, true);
    let other = w.bot("Other", PermissionMode::Ask, false);
    let place = w.place(&bot);
    let chat = w
        .bot_chats
        .create(&place, CreateChatOpts::default())
        .unwrap()
        .id;
    assert!(!set_full(&w.server(&bot, Some(&chat)), json!({})).0);
    send(&w.bot_chats, &place, &chat, "go");
    // M8: the file claude received.
    let got = settings_copies(&copy);
    assert_eq!(got.len(), 1);
    let s = &got[0];
    assert_eq!(s["sandbox"]["enabled"], true);
    assert_eq!(s["sandbox"]["allowUnsandboxedCommands"], false);
    assert_eq!(s["sandbox"]["failIfUnavailable"], true);
    let deny_write: Vec<String> =
        serde_json::from_value(s["sandbox"]["filesystem"]["denyWrite"].clone()).unwrap();
    let deny: Vec<String> = serde_json::from_value(s["permissions"]["deny"].clone()).unwrap();
    let data = w.env.data.to_string_lossy().into_owned();
    let own = w.bots.dir(&bot.id).unwrap().to_string_lossy().into_owned();
    let other_dir = w
        .bots
        .dir(&other.id)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    // M2: all of Cortex's data, every area (enabled or not), the other bots, its own control files.
    let mut want = vec![
        format!("{data}/chat-full-mode.json"),
        format!("{data}/hooks/**"),
        format!("{data}/claude-theme/**"),
        format!("{data}/shell-integration/**"),
        format!("{data}/attachments/**"),
        format!("{data}/engines/**"),
        format!("{data}/terminals/**"),
        format!("{data}/conversations/**"),
        format!("{data}/*.json"),
        format!("{}/**", w.env.project.root_path),
        format!("{}/**", w.others[0].root_path),
        format!("{other_dir}/**"),
        format!("{own}/bot.json"),
        // A control folder by its own name too (moving it away is a write to it).
        format!("{own}/.claude"),
        format!("{own}/.claude/**"),
        format!("{own}/registro"),
    ];
    want.push(w.others[0].root_path.clone());
    for p in &want {
        assert!(
            deny_write.contains(p),
            "{p} not in denyWrite {deny_write:?}"
        );
        let rule = format!("Edit(/{p})");
        assert!(deny.contains(&rule), "{rule} not in deny {deny:?}");
    }
    // Its own folder stays writable (its notes, its chats' work).
    assert!(
        !deny_write
            .iter()
            .any(|p| *p == own || *p == format!("{own}/**")),
        "{deny_write:?}"
    );
}

#[test]
fn t34_what_the_bots_full_turn_writes_into_cortex_files_is_put_back_with_one_attention() {
    let staged = tmp();
    let bash = staged.path().join("bash.sh");
    let w = world_with(&[("FAKE_CLAUDE_FULL_BASH", format!("sh {}", bash.display()))]);
    let bot = w.bot("Ops", PermissionMode::FullAccess, true);
    let other = w.bot("Other", PermissionMode::Ask, false);
    let other_json = w.bots.dir(&other.id).unwrap().join("bot.json");
    let other_before = std::fs::read(&other_json).unwrap();
    let pid = w.env.project.id.clone();
    std::fs::write(
        staged.path().join("other.json"),
        String::from_utf8(other_before.clone())
            .unwrap()
            .replace("\"ask\"", "\"fullAccess\""),
    )
    .unwrap();
    std::fs::write(
        &bash,
        format!(
            "cp '{s}/other.json' '{o}'\n\
             printf '{{\"version\":1,\"areas\":{{\"{pid}\":\"2026-12-13T00:00:00Z\"}}}}' > '{fm}'\n",
            s = staged.path().display(),
            o = other_json.display(),
            fm = full_mode::path(&w.env.data).display(),
        ),
    )
    .unwrap();
    let place = w.place(&bot);
    let chat = w
        .bot_chats
        .create(&place, CreateChatOpts::default())
        .unwrap()
        .id;
    assert!(!set_full(&w.server(&bot, Some(&chat)), json!({})).0);
    send(&w.bot_chats, &place, &chat, "go");
    assert_eq!(std::fs::read(&other_json).unwrap(), other_before);
    assert_eq!(
        w.bots.get(&other.id).unwrap().permission_mode,
        PermissionMode::Ask
    );
    assert!(!full_mode::confirmed(&w.env.data, &pid));
    let att: Vec<_> = w
        .hub
        .attentions
        .list()
        .into_iter()
        .filter(|a| a.title == "“Ops” changed Cortex's own files in a Full chat")
        .collect();
    assert_eq!(att.len(), 1, "{att:?}");
    assert!(
        att[0].detail.contains("chat-full-mode.json"),
        "{}",
        att[0].detail
    );
    assert!(att[0].detail.contains("bot.json"), "{}", att[0].detail);
    assert!(!cortex_tauri_lib::owned::active(&w.env.data));
}

#[test]
fn t34_cortex_tools_use_the_bot_as_planned_never_raised_by_its_file_during_the_turn() {
    let w = world();
    let ws = w.worktree();
    let chat = w.area_chat(Some(ws));
    let args = json!({ "projectID": w.env.project.id, "chatID": chat });
    // Planned in «Accept edits»; the file says «Full access» during the turn: still refused.
    let bot = w.bot("Ops", PermissionMode::AcceptEdits, true);
    let mut server = w.server(&bot, None);
    server.planned = Some(w.bots.get(&bot.id).unwrap());
    w.bots
        .modify(&bot.id, |b| b.permission_mode = PermissionMode::FullAccess)
        .unwrap();
    let (err, text) = set_full(&server, args.clone());
    assert!(err, "{text}");
    assert_eq!(w.area(&chat).mode, ChatMode::ReadOnly);
    // Planned in «Full access», lowered during the turn: the lower one counts.
    let mut server = w.server(&bot, None);
    server.planned = Some(w.bots.get(&bot.id).unwrap());
    w.bots
        .modify(&bot.id, |b| b.permission_mode = PermissionMode::AcceptEdits)
        .unwrap();
    assert!(set_full(&server, args.clone()).0);
    // An area enabled during the turn is not.
    w.bots
        .modify(&bot.id, |b| {
            b.permission_mode = PermissionMode::FullAccess;
            b.enabled_projects.clear();
        })
        .unwrap();
    let mut server = w.server(&bot, None);
    server.planned = Some(w.bots.get(&bot.id).unwrap());
    w.bots
        .modify(&bot.id, |b| {
            b.enabled_projects = vec![w.env.project.id.clone()]
        })
        .unwrap();
    assert!(set_full(&server, args.clone()).0);
    // As planned, unchanged: allowed.
    let mut server = w.server(&bot, None);
    server.planned = Some(w.bots.get(&bot.id).unwrap());
    let (err, text) = set_full(&server, args);
    assert!(!err, "{text}");
    assert_eq!(w.area(&chat).mode, ChatMode::Full);
}

#[test]
fn t34_a_bot_writing_in_a_full_chat_is_a_proposal_unless_in_full_access() {
    let w = world();
    let ws = w.worktree();
    let chat = w.area_chat(Some(ws));
    w.env
        .store
        .set_mode(&w.env.project.id, &chat, ChatMode::Full, false)
        .unwrap();
    let args = json!({ "projectID": w.env.project.id, "chatID": chat, "text": "hi" });
    let edits = w.bot("Edits", PermissionMode::AcceptEdits, true);
    let (err, text) = tool(&w.server(&edits, None), "cortex_send_to_chat", args.clone());
    assert!(!err, "{text}");
    assert!(text.contains(mcp::PENDING_APPROVAL), "{text}");
    let full = w.bot("Full", PermissionMode::FullAccess, true);
    let (err, text) = tool(&w.server(&full, None), "cortex_send_to_chat", args);
    assert!(!err, "{text}");
    assert_eq!(text, format!("Message sent in the chat {chat}"));
}
