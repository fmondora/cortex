//! T33 (I33): chat mode Full. The argv of every mode (Read, Plan, Edit byte-identical to T32; Full with
//! no tool flags, no forced permission mode), the per-area confirmation on the main folder (remembered
//! across a restart, revocable), the one-line notice of every downgrade, the mode line of every area
//! turn, and the hard rule: only the user's mode menu sets Full (no bot, tool, default or file).
//! FAKE Claude only, fixtures under /tmp.
#![cfg(unix)]

mod common;

use common::{arg_after, config, isolated_gate, ChatEnv, Collector};
use cortex_tauri_lib::app_settings::{self, ChatSettingsView};
use cortex_tauri_lib::chat::archive::Archive;
use cortex_tauri_lib::chat::full_mode;
use cortex_tauri_lib::chat::model::{ChatMode, ChatWorkspace, Conversation, Role};
use cortex_tauri_lib::chat::permissions::{BashAccess, ChatPermissions, McpAccess, Suggestion};
use cortex_tauri_lib::chat::runner;
use cortex_tauri_lib::chat::store::{
    self as chat_store, ChatEvent, ChatPrefs, ChatStore, CreateChatOpts, GrantScope,
    PermissionGrant, ProjectRef,
};
use cortex_tauri_lib::error::CortexError;
use cortex_tauri_lib::lock::EditLock;
use cortex_tauri_lib::terminal::store::terminal_tool_arguments;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const T: Duration = Duration::from_secs(15);
const SESSION: &str = "AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE";

fn v(xs: &[&str]) -> Vec<String> {
    xs.iter().map(|s| s.to_string()).collect()
}

fn new_chat(env: &ChatEnv) -> String {
    env.store
        .create(&env.project, CreateChatOpts::default())
        .unwrap()
        .id
}

fn send(store: &Arc<ChatStore>, p: &ProjectRef, id: &str, text: &str) -> Arc<Collector> {
    let col = Collector::new();
    store.send(p, id, text, col.sink()).unwrap();
    col.wait_finished(T);
    col
}

fn last_args(env: &ChatEnv) -> Vec<String> {
    env.calls().last().expect("a turn").0.clone()
}

fn mode_lines(c: &Conversation) -> Vec<String> {
    c.messages
        .iter()
        .filter(|m| m.role == Role::System && m.text.starts_with("Mode "))
        .map(|m| m.text.clone())
        .collect()
}

/// A Session worktree of the env's area, so a chat can leave the main folder.
fn worktree(env: &ChatEnv) -> ChatWorkspace {
    let wt = env.dir.path().join("worktree-uno");
    std::fs::create_dir_all(&wt).unwrap();
    let json = format!(
        r#"{{"version":2,"sessions":[{{"id":"{SESSION}","projectID":"{}","title":"One","slug":"one","branch":"cortex/one","baseBranch":"main","repositoryPath":"/tmp","worktreePath":"{}","createdAt":"2026-12-01T10:00:00Z","status":"waiting"}}]}}"#,
        env.project.id,
        wt.display()
    );
    std::fs::write(env.data.join("sessions.json"), json).unwrap();
    ChatWorkspace {
        session_id: Some(SESSION.into()),
        ..Default::default()
    }
}

/* ---------- 1. argv per mode ---------- */

const HEAD: [&str; 8] = [
    "-p",
    "hi",
    "--output-format",
    "stream-json",
    "--verbose",
    "--include-partial-messages",
    "--session-id",
    "sid",
];

/// The T32 argv, written out: Read, Plan, Edit must not change by a byte.
fn t32_argv(mode: &str, tools: &str, allowed: &str, denied: &str) -> Vec<String> {
    let mut a = v(&HEAD);
    a.extend(v(&[
        "--permission-mode",
        mode,
        "--setting-sources",
        "user",
        "--tools",
        tools,
        "--allowedTools",
        allowed,
        "--disallowedTools",
        denied,
    ]));
    a
}

#[test]
fn argv_of_every_mode_in_a_worktree_and_in_the_main_folder() {
    let p = ChatPermissions::default();
    let args = |mode, in_worktree| {
        runner::arguments("hi", "sid", false, mode, &p, &[], None, in_worktree).unwrap()
    };
    let read_denied = "Edit Write MultiEdit NotebookEdit Bash";
    for wt in [false, true] {
        assert_eq!(
            args(ChatMode::ReadOnly, wt),
            t32_argv("default", "Read,Glob,Grep", "Read Glob Grep", read_denied),
            "Read, worktree {wt}"
        );
        assert_eq!(
            args(ChatMode::Plan, wt),
            t32_argv("plan", "Read,Glob,Grep", "Read Glob Grep", read_denied),
            "Plan, worktree {wt}"
        );
        // Full: the turn and (T34, M6) the setting sources a terminal claude loads, nothing else.
        let mut full = v(&HEAD);
        full.extend(v(&["--setting-sources", "user,project,local"]));
        assert_eq!(args(ChatMode::Full, wt), full, "Full, worktree {wt}");
    }
    assert_eq!(
        args(ChatMode::Edit, false),
        t32_argv(
            "acceptEdits",
            "Read,Glob,Grep,Edit,Write",
            "Read Glob Grep Edit Write",
            "MultiEdit NotebookEdit Bash"
        )
    );
    assert_eq!(
        args(ChatMode::Edit, true),
        t32_argv(
            "acceptEdits",
            "Read,Glob,Grep,Edit,Write",
            "Read Glob Grep Edit(./**) Write(./**)",
            "MultiEdit NotebookEdit Bash Edit(./.git) Edit(./.git/**) Write(./.git) Write(./.git/**)"
        )
    );

    // Full ignores the chat's rules (Bash, MCP, area settings): the user's settings decide (a headless
    // turn has no workspace-trust prompt, and no mode is forced).
    let wide = ChatPermissions {
        bash: BashAccess::Full,
        bash_rules: vec![],
        project_servers: true,
        mcp: McpAccess::All,
        mcp_rules: vec![],
    };
    let full = runner::arguments(
        "hi",
        "sid",
        true,
        ChatMode::Full,
        &wide,
        &["srv".into()],
        Some("sonnet"),
        false,
    )
    .unwrap();
    for flag in [
        "--tools",
        "--allowedTools",
        "--disallowedTools",
        "--permission-mode",
    ] {
        assert!(!full.iter().any(|a| a == flag), "{flag}: {full:?}");
    }
    // T34 (M6): the sources of a terminal claude (the repo's settings.local.json included), with or
    // without «Area: settings loaded»; the sandbox comes from the turn's `--settings`, above them.
    assert_eq!(
        arg_after(&full, "--setting-sources").as_deref(),
        Some("user,project,local")
    );
    assert_eq!(arg_after(&full, "--resume").as_deref(), Some("sid"));
    assert_eq!(arg_after(&full, "--model").as_deref(), Some("sonnet"));
    // Attachments: only `--add-dir` (there is no deny list to extend).
    let with = runner::arguments_with_attachments(
        "hi",
        "sid",
        false,
        ChatMode::Full,
        &p,
        &[],
        None,
        false,
        &["/d/attachments/C1".into()],
    )
    .unwrap();
    let mut expected = v(&HEAD);
    expected.extend(v(&[
        "--setting-sources",
        "user,project,local",
        "--add-dir",
        "/d/attachments/C1",
    ]));
    assert_eq!(with, expected);
    // A Full chat's terminal: no tool flags either.
    assert!(terminal_tool_arguments(ChatMode::Full, &wide, &["srv".into()]).is_empty());
    assert_eq!(ChatMode::Full.permission_mode(), None);
    assert!(ChatMode::Full.writes());
}

/* ---------- 2. Full on the main folder: once per area ---------- */

#[test]
fn full_on_main_asks_once_per_area_survives_a_restart_and_revoking_asks_again() {
    let env = ChatEnv::new("ok");
    let a = new_chat(&env);
    let pid = env.project.id.clone();
    let err = env
        .store
        .set_mode(&pid, &a, ChatMode::Full, false)
        .unwrap_err();
    assert!(
        matches!(&err, CortexError::Conflict(m) if m == chat_store::FULL_MAIN_FOLDER_CONFIRM),
        "{err:?}"
    );
    assert_eq!(env.store.open(&pid, &a).unwrap().mode, ChatMode::ReadOnly);
    assert!(!env.store.full_mode_confirmed(&pid));
    // Confirmed once: the area is remembered on disk.
    let s = env.store.set_mode(&pid, &a, ChatMode::Full, true).unwrap();
    assert_eq!(s.mode, ChatMode::Full);
    assert!(full_mode::path(&env.data).is_file());
    assert!(env.store.full_mode_confirmed(&pid));
    // Another chat of the area: no confirmation asked.
    let b = new_chat(&env);
    assert_eq!(
        env.store
            .set_mode(&pid, &b, ChatMode::Full, false)
            .unwrap()
            .mode,
        ChatMode::Full
    );

    // Restart: the chat is still Full and runs as Full; a new chat goes Full without asking.
    let store = env.restart("ok");
    assert!(store.full_mode_confirmed(&pid));
    assert_eq!(store.open(&pid, &a).unwrap().mode, ChatMode::Full);
    send(&store, &env.project, &a, "work").wait_finished(T);
    let args = last_args(&env);
    assert!(!args.iter().any(|x| x == "--permission-mode"), "{args:?}");
    assert!(!args.iter().any(|x| x == "--tools"), "{args:?}");
    assert!(mode_lines(&store.open(&pid, &a).unwrap()).is_empty());
    let c = store
        .create(&env.project, CreateChatOpts::default())
        .unwrap();
    assert_eq!(
        store
            .set_mode(&pid, &c.id, ChatMode::Full, false)
            .unwrap()
            .mode,
        ChatMode::Full
    );

    // Revoke: a new Full asks again; every Full chat of the main folder turns Read at once, with
    // one line each (so its next turn and its terminal agree).
    let mut lowered = store.revoke_full_mode(&pid).unwrap();
    lowered.sort();
    let mut expected = vec![a.to_uppercase(), b.to_uppercase(), c.id.to_uppercase()];
    expected.sort();
    assert_eq!(lowered, expected);
    assert!(!store.full_mode_confirmed(&pid));
    for id in [&a, &b, &c.id] {
        let conv = store.open(&pid, id).unwrap();
        assert_eq!(conv.mode, ChatMode::ReadOnly);
        assert_eq!(mode_lines(&conv).len(), 1, "{id}");
    }
    let d = store
        .create(&env.project, CreateChatOpts::default())
        .unwrap();
    assert!(matches!(
        store.set_mode(&pid, &d.id, ChatMode::Full, false),
        Err(CortexError::Conflict(_))
    ));
    send(&store, &env.project, &a, "again").wait_finished(T);
    let args = last_args(&env);
    assert_eq!(
        arg_after(&args, "--permission-mode").as_deref(),
        Some("default")
    );
    let conv = store.open(&pid, &a).unwrap();
    assert_eq!(conv.mode, ChatMode::ReadOnly);
    assert_eq!(
        mode_lines(&conv),
        vec![chat_store::downgrade_line(
            ChatMode::Full,
            ChatMode::ReadOnly,
            chat_store::DOWNGRADE_FULL_AREA
        )]
    );

    // A chat file saying Full on the main folder without the area's confirmation (edited by hand,
    // or written before a Revoke by another build) runs as Read, says so once, and stays Read.
    let file = env
        .data
        .join("conversations")
        .join(&pid)
        .join(format!("{}.json", d.id));
    let mut doc: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    doc["conversation"]["mode"] = json!("full");
    std::fs::write(&file, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
    let store = env.restart("ok");
    assert_eq!(store.open(&pid, &d.id).unwrap().mode, ChatMode::Full);
    send(&store, &env.project, &d.id, "go").wait_finished(T);
    assert_eq!(
        arg_after(&last_args(&env), "--permission-mode").as_deref(),
        Some("default")
    );
    let conv = store.open(&pid, &d.id).unwrap();
    assert_eq!(conv.mode, ChatMode::ReadOnly);
    assert_eq!(
        mode_lines(&conv),
        vec![chat_store::downgrade_line(
            ChatMode::Full,
            ChatMode::ReadOnly,
            chat_store::DOWNGRADE_FULL_AREA
        )]
    );
}

#[test]
fn full_in_a_worktree_needs_no_confirmation() {
    let env = ChatEnv::new("ok");
    let pid = env.project.id.clone();
    let ws = worktree(&env);
    let id = new_chat(&env);
    env.store.set_workspace(&pid, &id, ws).unwrap();
    assert_eq!(
        env.store
            .set_mode(&pid, &id, ChatMode::Full, false)
            .unwrap()
            .mode,
        ChatMode::Full
    );
    assert!(!env.store.full_mode_confirmed(&pid));
    // A bot drives a Full chat only with a proposal (unless «Full access»), even in a worktree:
    // Bash and the user's MCP servers do not stay there.
    let conv = env.store.open(&pid, &id).unwrap();
    assert!(cortex_tauri_lib::bot_host::chat_writes_main(&conv));
}

/* ---------- 3. Every downgrade has its line ---------- */

#[test]
fn every_downgrade_writes_one_line_with_its_reason() {
    let env = ChatEnv::new("ok");
    let pid = env.project.id.clone();
    let line = |from, to, why| chat_store::downgrade_line(from, to, why);

    // A new chat whose default is Edit, in the main folder.
    env.store.set_prefs(ChatPrefs {
        default_mode: Some(ChatMode::Edit),
        inactivity: None,
    });
    let a = new_chat(&env);
    let c = env.store.open(&pid, &a).unwrap();
    assert_eq!(c.mode, ChatMode::ReadOnly);
    assert_eq!(
        mode_lines(&c),
        vec![line(
            ChatMode::Edit,
            ChatMode::ReadOnly,
            chat_store::DOWNGRADE_MAIN_FOLDER
        )]
    );

    // A chat born from a terminal started in Edit without the tab's confirmation.
    let b = env
        .store
        .create_linked_in_mode(
            &pid,
            "t",
            ChatWorkspace::default(),
            "11111111-2222-3333-4444-555555555555",
            Some(ChatMode::Edit),
            false,
            false,
        )
        .unwrap();
    assert_eq!(
        mode_lines(&env.store.open(&pid, &b.id).unwrap()),
        vec![line(
            ChatMode::Edit,
            ChatMode::ReadOnly,
            chat_store::DOWNGRADE_MAIN_FOLDER
        )]
    );
    // A terminal record that says Full never makes a Full chat.
    let c2 = env
        .store
        .create_linked_in_mode(
            &pid,
            "t2",
            ChatWorkspace::default(),
            "11111111-2222-3333-4444-666666666666",
            Some(ChatMode::Full),
            true,
            false,
        )
        .unwrap();
    assert_eq!(c2.mode, ChatMode::ReadOnly);
    assert_eq!(
        mode_lines(&env.store.open(&pid, &c2.id).unwrap()),
        vec![line(
            ChatMode::Full,
            ChatMode::ReadOnly,
            chat_store::DOWNGRADE_NOT_HERE
        )]
    );

    // A folder change drops writing (Edit and Full alike).
    let ws = worktree(&env);
    for mode in [ChatMode::Edit, ChatMode::Full] {
        env.store.set_prefs(ChatPrefs::default());
        let id = new_chat(&env);
        env.store.set_workspace(&pid, &id, ws.clone()).unwrap();
        env.store.set_mode(&pid, &id, mode, false).unwrap();
        env.store
            .set_workspace(&pid, &id, ChatWorkspace::default())
            .unwrap();
        let c = env.store.open(&pid, &id).unwrap();
        assert_eq!(c.mode, ChatMode::ReadOnly);
        assert_eq!(
            mode_lines(&c),
            vec![line(
                mode,
                ChatMode::ReadOnly,
                chat_store::DOWNGRADE_FOLDER_CHANGE
            )],
            "{mode:?}"
        );
    }

    // No line when nothing is lowered (a Read default, a worktree Edit).
    env.store.set_prefs(ChatPrefs::default());
    let plain = new_chat(&env);
    assert!(mode_lines(&env.store.open(&pid, &plain).unwrap()).is_empty());
}

/* ---------- 4. The mode line ---------- */

#[test]
fn every_area_turn_carries_its_mode_line() {
    let env = ChatEnv::new("ok");
    let pid = env.project.id.clone();
    let ws = worktree(&env);
    for mode in [
        ChatMode::ReadOnly,
        ChatMode::Plan,
        ChatMode::Edit,
        ChatMode::Full,
    ] {
        let id = new_chat(&env);
        env.store.set_workspace(&pid, &id, ws.clone()).unwrap();
        env.store.set_mode(&pid, &id, mode, false).unwrap();
        send(&env.store, &env.project, &id, "which mode?");
        let args = last_args(&env);
        let line = arg_after(&args, "--append-system-prompt").expect("the mode line");
        assert_eq!(
            line,
            runner::mode_line(mode, &ChatPermissions::default()),
            "{mode:?}"
        );
        assert!(
            line.starts_with(&format!("Cortex chat, mode {}:", mode.short_label())),
            "{line}"
        );
        assert!(!line.contains('\n'));
        assert_eq!(
            args.iter()
                .filter(|a| *a == "--append-system-prompt")
                .count(),
            1
        );
        // Everything before the line is `arguments`, unchanged.
        let sid = arg_after(&args, "--session-id").unwrap();
        let base = runner::arguments(
            "which mode?",
            &sid,
            false,
            mode,
            &ChatPermissions::default(),
            &[],
            None,
            true,
        )
        .unwrap();
        assert_eq!(&args[..base.len()], &base[..], "{mode:?}");
        // T34 (H2a): a Full turn also gets its `--settings` (the sandbox), after the mode line.
        let tail = if mode == ChatMode::Full { 4 } else { 2 };
        assert_eq!(args.len(), base.len() + tail, "{mode:?}");
        assert_eq!(
            arg_after(&args, "--settings").is_some(),
            mode == ChatMode::Full,
            "{mode:?}"
        );
    }
    assert!(runner::mode_line(ChatMode::Plan, &ChatPermissions::default()).contains("no Bash"));
    assert!(
        runner::mode_line(ChatMode::Full, &ChatPermissions::default())
            .contains("same tools as a terminal")
    );
    // The main folder's Read chat too.
    let id = new_chat(&env);
    send(&env.store, &env.project, &id, "hi");
    assert!(arg_after(&last_args(&env), "--append-system-prompt")
        .unwrap()
        .starts_with("Cortex chat, mode Read:"));
}

/* ---------- 5. Only the user's menu sets Full ---------- */

fn bot_store(env: &ChatEnv, dir: &Path) -> Arc<ChatStore> {
    let chats = dir.join("chats");
    let archive = Archive::with_dirs(
        env.data.join("bots"),
        Arc::new(move |_id: &str| Some(chats.clone())),
    );
    ChatStore::new_for_bots(
        isolated_gate(&env.data),
        EditLock::new(),
        config("ok", &env.log),
        archive,
    )
}

#[test]
fn no_non_ui_path_sets_full() {
    let env = ChatEnv::new("ok");
    let bot_dir = env.dir.path().join("bot");
    std::fs::create_dir_all(&bot_dir).unwrap();
    let bot = ProjectRef {
        id: "9D1E2F30-0000-4000-8000-00000000B0B1".into(),
        root_path: bot_dir.to_string_lossy().into_owned(),
    };
    let bots = bot_store(&env, &bot_dir);
    let id = bots.create(&bot, CreateChatOpts::default()).unwrap().id;
    // A bot chat is never Full, confirmed or not.
    for confirm in [false, true] {
        assert!(matches!(
            bots.set_mode(&bot.id, &id, ChatMode::Full, confirm),
            Err(CortexError::NotAvailable(_))
        ));
    }
    // A bot chat file edited to Full runs as Read, says so, and stays Read.
    let file = std::fs::read_dir(bot_dir.join("chats"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.extension().is_some_and(|x| x == "json")
                && p.file_stem()
                    .is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(&id))
        })
        .expect("the bot chat's file");
    let mut doc: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    doc["conversation"]["mode"] = json!("full");
    std::fs::write(&file, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
    let bots = bot_store(&env, &bot_dir);
    assert_eq!(bots.open(&bot.id, &id).unwrap().mode, ChatMode::Full);
    send(&bots, &bot, &id, "go");
    let args = last_args(&env);
    assert_eq!(
        arg_after(&args, "--permission-mode").as_deref(),
        Some("default")
    );
    assert!(
        arg_after(&args, "--append-system-prompt").is_none(),
        "{args:?}"
    );
    let c = bots.open(&bot.id, &id).unwrap();
    assert_eq!(c.mode, ChatMode::ReadOnly);
    assert_eq!(
        mode_lines(&c),
        vec![chat_store::downgrade_line(
            ChatMode::Full,
            ChatMode::ReadOnly,
            chat_store::DOWNGRADE_NOT_HERE
        )]
    );

    // A new chat is never born Full (not even asked by the UI).
    assert!(matches!(
        env.store.create(
            &env.project,
            CreateChatOpts {
                mode: Some(ChatMode::Full),
                ..Default::default()
            }
        ),
        Err(CortexError::InvalidData(_))
    ));
    // Never a default: `agents.json` saying Full reads as Read; Settings refuses it.
    assert_eq!(
        app_settings::chat_prefs_from(&json!({ "defaultMode": "full" })).0,
        ChatMode::ReadOnly
    );
    assert!(app_settings::validate_chat(&ChatSettingsView {
        default_mode: ChatMode::Full,
        inactivity_timeout: 120,
        auto_archive_days: 0,
    })
    .is_err());

    // Unknown values on disk read as Read; only `full` is Full (a value the UI wrote).
    let sample = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ipc-samples/conversation.json"),
    )
    .unwrap();
    let base: Value = serde_json::from_slice(&sample).unwrap();
    for (raw, expected) in [
        (json!("auto"), ChatMode::ReadOnly),
        (json!("bypassPermissions"), ChatMode::ReadOnly),
        (json!("FULL"), ChatMode::ReadOnly),
        (json!("fullAccess"), ChatMode::ReadOnly),
        (json!(42), ChatMode::ReadOnly),
        (json!("full"), ChatMode::Full),
    ] {
        let mut d = base.clone();
        d["mode"] = raw.clone();
        let c: Conversation = serde_json::from_value(d).unwrap();
        assert_eq!(c.mode, expected, "{raw}");
    }

    // The only callers of `set_mode` are the two UI commands (`set_chat_mode`, the terminal's mode
    // menu): no `cortex_*` tool, bot, pipeline, proposal or handoff reaches it.
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut callers = vec![];
    let mut stack = vec![src.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                if text.contains(".set_mode(") {
                    callers.push(p.strip_prefix(&src).unwrap().display().to_string());
                }
            }
        }
    }
    callers.sort();
    assert_eq!(callers, vec!["chat_terminal.rs", "lib.rs"]);
}

/* ---------- 6. Denials in Full ---------- */

#[test]
fn a_full_denial_is_explained_and_cannot_be_allowed_by_a_chat_rule() {
    let env = ChatEnv::new("denial");
    let pid = env.project.id.clone();
    let ws = worktree(&env);
    let id = new_chat(&env);
    env.store.set_workspace(&pid, &id, ws).unwrap();
    env.store
        .set_mode(&pid, &id, ChatMode::Full, false)
        .unwrap();
    let col = send(&env.store, &env.project, &id, "run it");
    let notice = col
        .events()
        .iter()
        .find_map(|e| match e {
            ChatEvent::PermissionDenied { message_id, .. } => Some(message_id.clone()),
            _ => None,
        })
        .expect("a denial box");
    let sugg = env
        .store
        .notice_suggestions(&env.project, &id, &notice)
        .unwrap();
    assert!(!sugg.is_empty());
    for s in &sugg {
        match s {
            Suggestion::Explain { text } => {
                assert!(text.contains("Bash was refused"), "{text}");
                assert!(text.contains("Full"), "{text}");
                assert!(text.contains("Continue in terminal"), "{text}");
            }
            other => panic!("Full proposes no grant: {other:?}"),
        }
    }
    let err = env
        .store
        .allow_denied(
            &env.project,
            &id,
            &notice,
            PermissionGrant::Rule {
                rule: "Bash(echo:*)".into(),
            },
            GrantScope::Chat,
            false,
            Collector::new().sink(),
        )
        .unwrap_err();
    assert!(matches!(err, CortexError::Conflict(_)), "{err:?}");
    assert_eq!(env.store.open(&pid, &id).unwrap().mode, ChatMode::Full);
}

#[test]
fn in_full_every_denial_is_explained_never_granted() {
    use cortex_tauri_lib::chat::model::{ChatPermissionDenial, DenialKind};
    use cortex_tauri_lib::chat::permissions::suggestion;
    let denial = |tool: &str, kind| ChatPermissionDenial {
        tool_name: tool.into(),
        tool_use_id: "t1".into(),
        detail: tool.into(),
        kind,
    };
    let p = ChatPermissions::default();
    let declared = vec!["mcp__srv".to_string()];
    // In Read a missing project server proposes loading the area's settings; in Full it does not
    // (Full never loads them) and nothing else is granted either.
    assert_eq!(
        suggestion(
            &denial("mcp__srv__x", DenialKind::Unavailable),
            &p,
            ChatMode::ReadOnly,
            &[],
            &declared,
            false
        ),
        Suggestion::EnableProjectServers {
            server: "mcp__srv".into()
        }
    );
    for (tool, kind) in [
        ("mcp__srv__x", DenialKind::Unavailable),
        ("Bash", DenialKind::Denied),
        ("Edit", DenialKind::Denied),
        ("mcp__other__y", DenialKind::Denied),
    ] {
        let s = suggestion(
            &denial(tool, kind),
            &p,
            ChatMode::Full,
            &[],
            &declared,
            false,
        );
        assert!(matches!(s, Suggestion::Explain { .. }), "{tool}: {s:?}");
    }
}
