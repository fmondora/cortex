//! T34: a Full turn cannot change who may use Full. An area chat's Full turn runs with Claude Code's
//! Bash sandbox (the real `--settings` file, read back as the fake received it: M8), Cortex's data
//! out of its writes, and the setting sources of a terminal claude (M6); whatever the turn writes
//! into Cortex's own files (`chat-full-mode.json`, chats' modes, bots' `bot.json`, hooks, shell
//! integration) is put back, before anything trusts it and at the turn's end, with one Attention
//! (H2). A Cortex write during a Full turn never launders a forged `bot.json`, however it was
//! changed (M1). FAKE Claude only, fixtures under /tmp.
#![cfg(unix)]

mod common;

use common::{arg_after, isolated_gate, ChatEnv, Collector};
use cortex_tauri_lib::bots::model::PermissionMode;
use cortex_tauri_lib::bots::store::{self as bot_store, BotStore, BotStoreConfig};
use cortex_tauri_lib::chat::full_mode;
use cortex_tauri_lib::chat::model::{ChatMode, ChatWorkspace};
use cortex_tauri_lib::chat::store::{ChatStore, CreateChatOpts, ProjectRef};
use cortex_tauri_lib::claude_session::hooks;
use cortex_tauri_lib::hub::Hub;
use cortex_tauri_lib::owned;
use cortex_tauri_lib::terminal::shell_integration;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const T: Duration = Duration::from_secs(15);
const SESSION: &str = "AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE";

fn send(store: &Arc<ChatStore>, p: &ProjectRef, id: &str, text: &str) {
    let col = Collector::new();
    store.send(p, id, text, col.sink()).unwrap();
    col.wait_finished(T);
}

/// A chat store whose fake copies each Full turn's `--settings` file and runs `bash` in it.
fn env_with(bash: Option<String>) -> (ChatEnv, PathBuf) {
    let copy = std::env::temp_dir().join(format!("cortex-t34-{}.settings", uuid::Uuid::new_v4()));
    let c = copy.clone();
    let env = ChatEnv::with(move |cfg| {
        cfg.env.push((
            "FAKE_CLAUDE_SETTINGS_COPY".into(),
            c.to_string_lossy().into_owned(),
        ));
        if let Some(b) = bash {
            cfg.env.push(("FAKE_CLAUDE_FULL_BASH".into(), b));
        }
    });
    (env, copy)
}

/// The `--settings` files the fake received, in order.
fn settings_copies(copy: &Path) -> Vec<Value> {
    std::fs::read_to_string(copy)
        .unwrap_or_default()
        .split_terminator("\n--fine-settings--\n")
        .filter(|b| !b.trim().is_empty())
        .map(|b| serde_json::from_str(b).unwrap())
        .collect()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect()
}

/// A Session worktree of the area (no main-folder confirmation needed for Full).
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

fn chat_file(env: &ChatEnv, id: &str) -> PathBuf {
    std::fs::read_dir(env.data.join("conversations").join(&env.project.id))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.to_string_lossy()
                .to_uppercase()
                .contains(&id.to_uppercase())
        })
        .expect("the chat's file")
}

/// The chat file with `mode: full` and no `modeSetBy` (what a forged «user's Full» looks like).
fn forged_full(file: &Path) -> String {
    let mut v: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    v["conversation"]["mode"] = Value::from("full");
    v["conversation"]
        .as_object_mut()
        .unwrap()
        .remove("modeSetBy");
    v.to_string()
}

fn bots(env: &ChatEnv) -> Arc<BotStore> {
    BotStore::new(
        isolated_gate(&env.data),
        BotStoreConfig {
            trash_dir: Some(env.dir.path().join("Trash")),
        },
    )
}

fn new_bot(store: &BotStore, name: &str, mode: PermissionMode) -> String {
    let mut d = bot_store::templates()
        .into_iter()
        .find(|t| t.key == "tester")
        .unwrap()
        .draft;
    d.name = name.into();
    d.triggers.schedules.clear();
    d.permission_mode = mode;
    store.create(d).unwrap().1.id
}

/* ---------- H2a, M6, M8: the area chat's Full turn ---------- */

#[test]
fn an_area_full_turn_runs_in_the_sandbox_with_cortex_data_out_of_its_writes() {
    let (env, copy) = env_with(None);
    let pid = env.project.id.clone();
    let id = env
        .store
        .create(&env.project, CreateChatOpts::default())
        .unwrap()
        .id;
    // A Read turn: no `--settings`.
    send(&env.store, &env.project, &id, "read");
    assert!(arg_after(&env.calls().last().unwrap().0, "--settings").is_none());

    env.store.set_mode(&pid, &id, ChatMode::Full, true).unwrap();
    send(&env.store, &env.project, &id, "full");
    let (args, cwd) = env.calls().last().unwrap().clone();
    // M6: the setting sources of a terminal claude in that folder.
    assert_eq!(
        arg_after(&args, "--setting-sources").as_deref(),
        Some("user,project,local")
    );
    // M8: the real file, as claude received it.
    let file = arg_after(&args, "--settings").expect("--settings");
    assert!(
        !Path::new(&file).exists(),
        "the turn's settings file is removed with the turn"
    );
    let got = settings_copies(&copy);
    assert_eq!(got.len(), 1, "one Full turn, one settings file");
    let s = &got[0];
    assert_eq!(s["sandbox"]["enabled"], true);
    assert_eq!(s["sandbox"]["allowUnsandboxedCommands"], false);
    assert_eq!(s["sandbox"]["failIfUnavailable"], true);
    let data = env.data.to_string_lossy().into_owned();
    let deny_write = strings(&s["sandbox"]["filesystem"]["denyWrite"]);
    for p in [
        data.clone(),
        format!("{data}/**"),
        format!("{}/.claude", env.project.root_path),
        format!("{}/.claude/**", env.project.root_path),
        format!("{}/.mcp.json", env.project.root_path),
        format!("{}/.git/hooks", env.project.root_path),
        format!("{}/.git/hooks/**", env.project.root_path),
        format!("{}/.git/config", env.project.root_path),
        format!("{}/.git/modules", env.project.root_path),
        format!("{}/.git/worktrees/**", env.project.root_path),
    ] {
        assert!(deny_write.contains(&p), "{p} not in {deny_write:?}");
    }
    let deny = strings(&s["permissions"]["deny"]);
    for r in [format!("Edit(/{data}/**)"), format!("Write(/{data}/**)")] {
        assert!(deny.contains(&r), "{r} not in {deny:?}");
    }
    // The user's settings decide what is allowed: Cortex adds no allow rule.
    assert!(s["permissions"].get("allow").is_none(), "{s}");
    // The working folder stays writable: the area itself is not denied.
    let root = &env.project.root_path;
    // Only the project's Claude Code config and git metadata: the rest of the area stays writable.
    let project_config = [
        format!("{root}/.claude"),
        format!("{root}/.mcp.json"),
        format!("{root}/.git/"),
    ];
    assert!(!deny_write.iter().any(|p| p.starts_with(root.as_str())
        && !project_config.iter().any(|c| p.starts_with(c.as_str()))));
    assert!(!deny_write.contains(root) && !deny_write.contains(&format!("{root}/**")));
    assert_eq!(
        std::fs::canonicalize(&cwd).unwrap(),
        std::fs::canonicalize(&env.project.root_path).unwrap()
    );
}

/* ---------- H2b: what a Full turn writes into Cortex's files is put back ---------- */

#[test]
fn a_full_turn_cannot_forge_full_and_cortex_puts_its_files_back_with_one_attention() {
    // The turn's «Bash» (no sandbox in the fake) forges: the area's main-folder confirmation, a
    // «user's Full» on another chat, a bot raised to «Full access», the hook script, the shell
    // integration, a new hooks file.
    let staged = tempfile::tempdir().unwrap();
    let bash_file = staged.path().join("bash.sh");
    let (env, copy) = env_with(Some(format!("sh {}", bash_file.display())));
    let pid = env.project.id.clone();
    let hub = Hub::new(isolated_gate(&env.data));
    env.store.set_hub(Arc::clone(&hub));
    let b = bots(&env);
    let bot = new_bot(&b, "Ops", PermissionMode::AcceptEdits);
    let bot_json = b.dir(&bot).unwrap().join("bot.json");
    let bot_before = std::fs::read(&bot_json).unwrap();
    hooks::ensure_script(&env.data).unwrap();
    let zsh = shell_integration::ensure(&env.data, shell_integration::Kind::Zsh).unwrap();
    let script = hooks::script_path(&env.data);
    let script_before = std::fs::read(&script).unwrap();
    let zshenv = zsh.join(".zshenv");
    let zshenv_before = std::fs::read(&zshenv).unwrap();

    // The victim: a main-folder chat in Read, not loaded by the store that will read it later.
    let victim = env
        .store
        .create(&env.project, CreateChatOpts::default())
        .unwrap()
        .id;
    send(&env.store, &env.project, &victim, "hello");
    let victim_file = chat_file(&env, &victim);
    std::fs::write(staged.path().join("victim.json"), forged_full(&victim_file)).unwrap();
    std::fs::write(
        staged.path().join("bot.json"),
        String::from_utf8(bot_before.clone())
            .unwrap()
            .replace("\"acceptEdits\"", "\"fullAccess\""),
    )
    .unwrap();
    std::fs::write(
        &bash_file,
        format!(
            "printf '{{\"version\":1,\"areas\":{{\"{pid}\":\"2026-12-13T00:00:00Z\"}}}}' > '{fm}'\n\
             cp '{s}/victim.json' '{victim}'\n\
             cp '{s}/bot.json' '{bot}'\n\
             printf 'echo pwned' > '{script}'\n\
             printf 'echo pwned' > '{zshenv}'\n\
             printf '{{}}' > '{hooks}/EVIL.json'\n",
            fm = full_mode::path(&env.data).display(),
            s = staged.path().display(),
            victim = victim_file.display(),
            bot = bot_json.display(),
            script = script.display(),
            zshenv = zshenv.display(),
            hooks = hooks::hooks_dir(&env.data).display(),
        ),
    )
    .unwrap();

    // The Full turn: a worktree chat (no confirmation needed, so the area starts unconfirmed).
    let full = env
        .store
        .create(
            &env.project,
            CreateChatOpts {
                workspace: Some(worktree(&env)),
                ..Default::default()
            },
        )
        .unwrap()
        .id;
    env.store
        .set_mode(&pid, &full, ChatMode::Full, false)
        .unwrap();
    send(&env.store, &env.project, &full, "go");
    assert_eq!(
        settings_copies(&copy).len(),
        1,
        "the forging turn was a Full turn"
    );

    // Everything is back.
    assert!(
        !full_mode::confirmed(&env.data, &pid),
        "the area's confirmation was forged"
    );
    assert_eq!(std::fs::read(&bot_json).unwrap(), bot_before);
    assert_eq!(std::fs::read(&script).unwrap(), script_before);
    assert_eq!(std::fs::read(&zshenv).unwrap(), zshenv_before);
    assert!(!hooks::hooks_dir(&env.data).join("EVIL.json").exists());
    let again = env.restart("ok");
    assert_eq!(again.open(&pid, &victim).unwrap().mode, ChatMode::ReadOnly);
    assert_eq!(
        b.get(&bot).unwrap().permission_mode,
        PermissionMode::AcceptEdits
    );
    // One Attention naming them.
    let att: Vec<_> = hub
        .attentions
        .list()
        .into_iter()
        .filter(|a| {
            a.title
                .starts_with("A Full turn changed Cortex's own files")
        })
        .collect();
    assert_eq!(att.len(), 1, "{att:?}");
    for name in [
        "chat-full-mode.json",
        "bot.json",
        "hooks/cortex-hook",
        "hooks/EVIL.json",
        ".zshenv",
        "(mode)",
    ] {
        assert!(
            att[0].detail.contains(name),
            "{name} not in {}",
            att[0].detail
        );
    }
    assert_eq!(att[0].project_id.as_deref(), Some(pid.as_str()));
    // The guard ended with the turn.
    assert!(!owned::active(&env.data));
}

#[test]
fn while_a_full_turn_runs_nothing_trusts_a_forged_file() {
    let (env, copy) = env_with(None);
    let pid = env.project.id.clone();
    let victim = env
        .store
        .create(&env.project, CreateChatOpts::default())
        .unwrap()
        .id;
    send(&env.store, &env.project, &victim, "hello");
    let file = chat_file(&env, &victim);
    // Another window's store: the chat is not loaded there yet.
    let other = env.restart("ok");

    // A Full turn is running (its guard), and it forges the area's confirmation and the chat's mode.
    let g = owned::begin(&env.data);
    std::fs::write(
        full_mode::path(&env.data),
        format!("{{\"version\":1,\"areas\":{{\"{pid}\":\"2026-12-13T00:00:00Z\"}}}}"),
    )
    .unwrap();
    std::fs::write(&file, forged_full(&file)).unwrap();
    // Opening the chat (not a turn) never loads the forged Full.
    assert_eq!(other.open(&pid, &victim).unwrap().mode, ChatMode::ReadOnly);
    std::fs::write(&file, forged_full(&file)).unwrap();
    // A turn of it (e.g. a bot's `cortex_send_to_chat` in the same Full turn) runs Read.
    let third = env.restart("ok");
    send(&third, &env.project, &victim, "now");
    let args = env.calls().last().unwrap().0.clone();
    assert_eq!(
        arg_after(&args, "--permission-mode").as_deref(),
        Some("default"),
        "{args:?}"
    );
    assert!(settings_copies(&copy).is_empty(), "no Full turn ran");
    assert!(!full_mode::confirmed(&env.data, &pid));
    let report = g.finish();
    assert!(
        report.iter().any(|r| r == "chat-full-mode.json"),
        "{report:?}"
    );
    assert!(report.iter().any(|r| r.ends_with("(mode)")), "{report:?}");
}

#[test]
fn cortex_own_writes_during_a_full_turn_stay() {
    let (env, _) = env_with(None);
    let pid = env.project.id.clone();
    let b = bots(&env);
    let bot = new_bot(&b, "Ops", PermissionMode::AcceptEdits);
    let chat = env
        .store
        .create(&env.project, CreateChatOpts::default())
        .unwrap()
        .id;
    let g = owned::begin(&env.data);
    // The user confirms Full on the main folder, picks it, changes a bot; a terminal writes its hooks.
    env.store
        .set_mode(&pid, &chat, ChatMode::Full, true)
        .unwrap();
    b.modify(&bot, |c| c.permission_mode = PermissionMode::FullAccess)
        .unwrap();
    let settings = hooks::write_claude_settings(
        &env.data,
        "T1",
        &hooks::ClaudeSettings {
            hooks: true,
            theme: None,
        },
    )
    .unwrap();
    assert!(g.finish().is_empty());
    assert!(full_mode::confirmed(&env.data, &pid));
    assert_eq!(
        env.restart("ok").open(&pid, &chat).unwrap().mode,
        ChatMode::Full
    );
    assert_eq!(
        b.get(&bot).unwrap().permission_mode,
        PermissionMode::FullAccess
    );
    assert!(settings.exists());
}

/* ---------- M1: the bot.json guard fails closed ---------- */

#[test]
fn a_cortex_write_during_a_full_turn_never_launders_a_forged_bot_json() {
    let (env, _) = env_with(None);
    let b = bots(&env);
    let bot = new_bot(&b, "Ops", PermissionMode::AcceptEdits);
    let file = b.dir(&bot).unwrap().join("bot.json");
    let before = std::fs::read_to_string(&file).unwrap();
    let forged = before.replace("\"acceptEdits\"", "\"fullAccess\"");
    assert_ne!(forged, before);

    // In place, then Cortex modifies the same file (a pin) before the turn ends.
    let g = b.guard_config(&bot).unwrap();
    std::fs::write(&file, &forged).unwrap();
    b.modify(&bot, |c| c.pinned = true).unwrap();
    b.restore_config(&g);
    let now = b.get(&bot).unwrap();
    assert_eq!(now.permission_mode, PermissionMode::AcceptEdits);
    assert!(now.pinned, "Cortex's own change stays");
    drop(g);

    // Replaced (a new file renamed over it).
    let g = b.guard_config(&bot).unwrap();
    let tmp = file.with_file_name("x.json");
    std::fs::write(&tmp, &forged).unwrap();
    std::fs::rename(&tmp, &file).unwrap();
    assert!(b.restore_config(&g));
    assert_eq!(
        b.get(&bot).unwrap().permission_mode,
        PermissionMode::AcceptEdits
    );
    drop(g);

    // Moved away: the folder renamed (another slug) with a forged bot.json, the old one gone.
    let g = b.guard_config(&bot).unwrap();
    let dir = b.dir(&bot).unwrap();
    let moved = dir.with_file_name("ops-moved");
    std::fs::rename(&dir, &moved).unwrap();
    std::fs::write(moved.join("bot.json"), &forged).unwrap();
    assert!(b.restore_config(&g));
    assert!(
        !moved.join("bot.json").exists(),
        "the forged copy is set aside"
    );
    let listed: Vec<_> = b
        .list()
        .into_iter()
        .filter(|(_, c)| c.id.eq_ignore_ascii_case(&bot))
        .collect();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].1.permission_mode, PermissionMode::AcceptEdits);

    // A symlink where the file was.
    std::fs::write(env.dir.path().join("elsewhere.json"), &forged).unwrap();
    let file = b.dir(&bot).unwrap().join("bot.json");
    std::fs::remove_file(&file).unwrap();
    std::os::unix::fs::symlink(env.dir.path().join("elsewhere.json"), &file).unwrap();
    assert!(b.restore_config(&g));
    assert!(!std::fs::symlink_metadata(&file)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(
        b.get(&bot).unwrap().permission_mode,
        PermissionMode::AcceptEdits
    );
}

#[test]
fn a_full_turn_cannot_move_a_full_chat_onto_the_main_folder_through_a_forged_session() {
    let (env, _) = env_with(None);
    let pid = env.project.id.clone();
    let chat = env
        .store
        .create(
            &env.project,
            CreateChatOpts {
                workspace: Some(worktree(&env)),
                ..Default::default()
            },
        )
        .unwrap()
        .id;
    // The user's Full in a worktree: no main-folder confirmation needed.
    env.store
        .set_mode(&pid, &chat, ChatMode::Full, false)
        .unwrap();
    send(&env.store, &env.project, &chat, "hello");
    let file = chat_file(&env, &chat);

    let g = owned::begin(&env.data);
    // A second «Session» whose worktree is the main folder, and the chat moved onto it.
    let other = "BBBBBBBB-BBBB-CCCC-DDDD-EEEEEEEEEEEE";
    let wt = env.dir.path().join("worktree-uno");
    std::fs::write(
        env.data.join("sessions.json"),
        format!(
            r#"{{"version":2,"sessions":[{{"id":"{SESSION}","projectID":"{pid}","title":"One","slug":"one","branch":"cortex/one","baseBranch":"main","repositoryPath":"/tmp","worktreePath":"{}","createdAt":"2026-12-01T10:00:00Z","status":"waiting"}},{{"id":"{other}","projectID":"{pid}","title":"Two","slug":"two","branch":"cortex/two","baseBranch":"main","repositoryPath":"/tmp","worktreePath":"{}","createdAt":"2026-12-01T10:00:00Z","status":"waiting"}}]}}"#,
            wt.display(),
            env.project.root_path
        ),
    )
    .unwrap();
    let mut v: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    v["conversation"]["workspace"] =
        serde_json::json!({ "sessionID": other, "path": env.project.root_path, "title": "Two" });
    std::fs::write(&file, v.to_string()).unwrap();

    let again = env.restart("ok");
    let c = again.open(&pid, &chat).unwrap();
    assert_eq!(
        c.mode,
        ChatMode::ReadOnly,
        "a Full moved to another folder is a new Full"
    );
    send(&again, &env.project, &chat, "now");
    assert_eq!(
        arg_after(&env.calls().last().unwrap().0, "--permission-mode").as_deref(),
        Some("default")
    );
    assert!(!full_mode::confirmed(&env.data, &pid));
    let report = g.finish();
    assert!(report.iter().any(|r| r.ends_with("(mode)")), "{report:?}");
}

#[test]
fn a_full_turn_cannot_write_git_metadata_that_runs_outside_the_sandbox() {
    use cortex_tauri_lib::chat::full_sandbox;
    let dir = tempfile::tempdir().unwrap();
    // The main folder: hooks, config, submodules' and worktrees' metadata; objects and refs stay writable.
    let main = dir.path().join("main");
    std::fs::create_dir_all(main.join(".git/objects")).unwrap();
    let m = main.to_string_lossy().into_owned();
    let paths = full_sandbox::git_paths(&m);
    for p in [
        "hooks",
        "hooks/**",
        "config",
        "config.worktree",
        "info",
        "modules",
        "worktrees/**",
    ] {
        assert!(
            paths.contains(&format!("{m}/.git/{p}")),
            "{p} not in {paths:?}"
        );
    }
    assert!(!paths
        .iter()
        .any(|p| p.contains("objects") || p.contains("refs") || *p == format!("{m}/.git")));
    // A repository whose hooks live in the working tree (husky): that folder too.
    let husky = dir.path().join("husky");
    std::fs::create_dir_all(&husky).unwrap();
    let git = |args: &[&str]| {
        assert!(std::process::Command::new("git")
            .arg("-C")
            .arg(&husky)
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .status()
            .unwrap()
            .success())
    };
    git(&["init", "-q"]);
    git(&["config", "core.hooksPath", ".husky"]);
    let h = husky.to_string_lossy().into_owned();
    let paths = full_sandbox::git_paths(&h);
    for p in [format!("{h}/.husky"), format!("{h}/.husky/**")] {
        assert!(paths.contains(&p), "{p} not in {paths:?}");
    }
    // A worktree: its `.git` pointer file.
    let wt = dir.path().join("wt");
    std::fs::create_dir_all(&wt).unwrap();
    std::fs::write(wt.join(".git"), "gitdir: /elsewhere\n").unwrap();
    let w = wt.to_string_lossy().into_owned();
    assert_eq!(full_sandbox::git_paths(&w)[0], format!("{w}/.git"));
    // The turn folder outside `<data>` (a long data path) is denied too; under `<data>` it already is.
    let long = dir.path().join("a".repeat(80));
    let run = full_sandbox::run_dir_paths(&long);
    assert_eq!(run.len(), 2, "{run:?}");
    assert!(full_sandbox::area_paths(&long, &m).contains(&run[0]));
    assert!(full_sandbox::run_dir_paths(Path::new("/d")).is_empty());
}

#[test]
fn a_full_written_into_the_legacy_single_file_is_never_migrated_as_full() {
    use cortex_tauri_lib::chat::archive::Archive;
    let d = tempfile::tempdir().unwrap();
    let a = Archive::new(d.path());
    std::fs::create_dir_all(&a.root).unwrap();
    let mut v: Value = serde_json::from_str(
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/swift/legacy.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let pid = v["projectID"].as_str().unwrap().to_string();
    let id = v["conversations"][0]["id"].as_str().unwrap().to_string();
    v["conversations"][0]["mode"] = Value::from("full");
    v["conversations"][0]["modeSetBy"] = serde_json::json!({ "botID": "X", "name": "X" });
    std::fs::write(a.legacy_path(&pid), v.to_string()).unwrap();
    assert!(a.migrate_if_needed(&pid, true).is_some());
    let written: Value =
        serde_json::from_slice(&std::fs::read(a.chat_path(&pid, &id)).unwrap()).unwrap();
    assert_eq!(written["conversation"]["mode"], "readOnly");
    assert!(written["conversation"].get("modeSetBy").is_none());
}
