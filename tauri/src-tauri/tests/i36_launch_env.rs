//! I36: one launch environment for every agent CLI, with fixtures only (fake Node-script CLIs and a
//! fake `node` in `/tmp` folders; never a real agent, never the real `node`).
//! - The bare GUI PATH reproduces the bug (exit 127, `env: node`), and every Node-script agent runs
//!   through the shared launch environment: `node` next to it, else the login shell's.
//! - No `node` anywhere: «<Agent> needs Node.js» before the turn starts (launch, chat, terminal).
//! - A native binary needs no `node`. Codex starts with no Claude installed. One agent's override
//!   leaves the others working.
//! - End to end: a Codex area chat and a Claude chat whose CLI is a Node script, on the bare PATH.
//!
//! This binary sets `CORTEX_AGENTS_PATH` to an empty folder before anything else, so the «login
//! shell» has no `node` and no agent: the machine's own never leak in.
#![cfg(unix)]

mod common;

use common::*;
use cortex_tauri_lib::agents::launch::{self, Interpreter};
use cortex_tauri_lib::agents::{AgentKind, AgentStore, AgentsConfig};
use cortex_tauri_lib::bots::engine::{self, CodexEngine, CODEX_AUTH_FILE};
use cortex_tauri_lib::bots::model::Provider;
use cortex_tauri_lib::chat::area_agents::{AreaAgents, EngineAreaAgents};
use cortex_tauri_lib::chat::model::Role;
use cortex_tauri_lib::chat::runner::{self as chat_runner, RunMsg};
use cortex_tauri_lib::chat::store::CreateChatOpts;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Once};
use std::time::Duration;

/// What an app opened from the Finder or the Dock gets.
const BARE: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
const AGENTS: [AgentKind; 5] = [
    AgentKind::Claude,
    AgentKind::Codex,
    AgentKind::Qwen,
    AgentKind::Gemini,
    AgentKind::Grok,
];

fn init() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // A folder that does not exist: nothing is found there, and nothing is left behind.
        std::env::set_var(
            cortex_tauri_lib::agents::store::ENV_AGENTS_PATH,
            "/tmp/cortex-i36-no-such-folder",
        );
        for k in AGENTS {
            std::env::remove_var(launch::override_var(k).unwrap());
        }
    });
}

fn executable(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A fake `node`: prints which script it ran and with what.
fn fake_node(dir: &Path) -> PathBuf {
    let p = dir.join("node");
    executable(
        &p,
        "#!/bin/sh\n# FAKE node (I36 tests)\nscript=\"$1\"; shift\necho \"FAKE-NODE ${script##*/} $*\"\n",
    );
    p
}

/// A fake Node-script CLI, as npm installs one.
fn node_cli(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    executable(
        &p,
        &format!("#!/usr/bin/env node\n// FAKE {name} (I36 tests)\n"),
    );
    p
}

/// `bin args` on `env` (after Cortex's environment, as every turn starts): exit code and output.
fn run(bin: &Path, args: &[&str], env: &[(String, String)]) -> (Option<i32>, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let running = chat_runner::spawn(bin, &args, "/tmp", env, Duration::from_secs(2)).unwrap();
    let mut out = String::new();
    loop {
        match running.rx.recv_timeout(Duration::from_secs(10)).unwrap() {
            RunMsg::Line(l) => {
                out.push_str(&l);
                out.push('\n');
            }
            RunMsg::Exited { code, .. } => return (code, out),
            _ => {}
        }
    }
}

fn bare() -> Vec<(String, String)> {
    vec![("PATH".into(), BARE.into())]
}

#[test]
fn the_bare_gui_path_reproduces_the_bug_and_every_node_agent_runs() {
    init();
    assert!(
        BARE.split(':').all(|d| !Path::new(d).join("node").exists()),
        "this Mac has a node on the bare PATH: it cannot reproduce the bug"
    );
    for kind in AGENTS {
        let dir = tmp();
        let name = launch::command_name(kind).unwrap();
        fake_node(dir.path());
        let bin = node_cli(dir.path(), name);
        assert_eq!(launch::interpreter(&bin), Interpreter::NodeOnPath);
        // Before I36: the bare PATH, nothing added.
        let (code, out) = run(&bin, &["--version"], &bare());
        assert_eq!(code, Some(127), "{name}: {out}");
        assert!(out.contains("node"), "{name}: {out}");
        // Now: the shared launch environment puts the `node` next to it first.
        let mut env = bare();
        launch::apply(kind, &bin, &mut env).unwrap();
        let path = &env.last().unwrap().1;
        assert_eq!(path, &format!("{}:{BARE}", dir.path().display()), "{name}");
        let (code, out) = run(&bin, &["exec", "hello"], &env);
        assert_eq!(code, Some(0), "{name}: {out}");
        assert_eq!(out.trim(), format!("FAKE-NODE {name} exec hello"), "{name}");
    }
}

#[test]
fn the_login_shells_node_when_none_is_next_to_it() {
    init();
    let cli = tmp();
    let nvm = tmp();
    let node = fake_node(nvm.path());
    let bin = node_cli(cli.path(), "codex");
    let path = launch::launch_path_with(AgentKind::Codex, &bin, Some(BARE), || Some(node.clone()))
        .unwrap()
        .unwrap();
    assert_eq!(path, format!("{}:{BARE}", nvm.path().display()));
    let (code, out) = run(&bin, &[], &[("PATH".into(), path)]);
    assert_eq!((code, out.trim()), (Some(0), "FAKE-NODE codex"));
    // A `node` already first in the PATH it gets: nothing to add.
    let first = format!("{}:{BARE}", nvm.path().display());
    assert_eq!(
        launch::launch_path_with(AgentKind::Codex, &bin, Some(&first), || Some(node.clone())),
        Ok(None)
    );
}

#[test]
fn no_node_anywhere_fails_before_the_turn_with_a_clear_error() {
    init();
    for kind in AGENTS {
        let dir = tmp();
        let name = launch::command_name(kind).unwrap();
        let bin = node_cli(dir.path(), name);
        // The login shell (here `CORTEX_AGENTS_PATH`, empty) has no `node`, nor has the bare PATH.
        let mut env = bare();
        let err = launch::apply(kind, &bin, &mut env).unwrap_err();
        assert!(
            err.starts_with(&format!("{} needs Node.js:", launch::label(kind))),
            "{err}"
        );
        assert!(err.contains("Install Node.js"), "{err}");
        assert!(err.contains(launch::override_var(kind).unwrap()), "{err}");
        assert!(err.contains(&bin.display().to_string()), "{err}");
        assert_eq!(env, bare(), "{name}: PATH changed on a failure");
    }
    // A `#!/somewhere/node` that is not there either.
    let dir = tmp();
    let bin = dir.path().join("gemini");
    executable(&bin, "#!/nowhere/node\n");
    assert_eq!(
        launch::interpreter(&bin),
        Interpreter::NodeAt(PathBuf::from("/nowhere/node"))
    );
    assert!(launch::launch_path(AgentKind::Gemini, &bin, Some(BARE))
        .unwrap_err()
        .starts_with("Gemini CLI needs Node.js"));
}

#[test]
fn a_native_binary_needs_no_node() {
    init();
    let dir = tmp();
    // A real Mach-O (a link to `/bin/echo`, as `~/.local/bin/claude` links to its binary), and a
    // shell script: neither is a Node script.
    let native = dir.path().join("codex");
    std::os::unix::fs::symlink("/bin/echo", &native).unwrap();
    let script = dir.path().join("grok");
    executable(&script, "#!/bin/sh\necho native grok\n");
    for (kind, bin, want) in [
        (AgentKind::Codex, &native, "hi"),
        (AgentKind::Grok, &script, "native grok"),
    ] {
        assert_eq!(launch::interpreter(bin), Interpreter::Native);
        let never = || -> Option<PathBuf> { panic!("the login shell was asked for node") };
        assert_eq!(
            launch::launch_path_with(kind, bin, Some(BARE), never),
            Ok(None)
        );
        let mut env = bare();
        launch::apply(kind, bin, &mut env).unwrap();
        assert_eq!(env, bare());
        let (code, out) = run(bin, &["hi"], &env);
        assert_eq!((code, out.trim()), (Some(0), want));
    }
}

#[test]
fn the_missing_executable_message_names_the_folders_and_the_override() {
    init();
    for kind in AGENTS {
        let var = launch::override_var(kind).unwrap();
        let err = launch::resolve(kind, &[]).unwrap_err();
        assert!(
            err.starts_with(&format!("{} not found:", launch::label(kind))),
            "{err}"
        );
        assert!(err.contains("~/.local/bin"), "{err}");
        assert!(
            err.contains("/opt/homebrew/bin") && err.contains("/usr/local/bin"),
            "{err}"
        );
        assert!(err.contains(&format!("set {var} to its path")), "{err}");
        if kind == AgentKind::Grok {
            assert!(err.contains("~/.grok/bin"), "{err}");
        }
    }
}

fn store(search_path: String, overrides: &[(AgentKind, &Path)], data: &Path) -> Arc<AgentStore> {
    let agents = AgentStore::new(
        isolated_gate(data),
        AgentsConfig {
            fixed_search_path: Some(search_path),
            shell: "/bin/sh".into(),
            home: None,
            path_timeout: Duration::from_secs(2),
            version_timeout: Duration::from_secs(5),
            overrides: overrides
                .iter()
                .map(|(k, p)| (*k, p.to_string_lossy().into_owned()))
                .collect(),
            base_env: Some(bare()),
        },
    );
    agents.ensure_detected();
    agents
}

#[test]
fn codex_starts_without_claude_installed() {
    init();
    let dir = tmp();
    fake_node(dir.path());
    let codex = node_cli(dir.path(), "codex");
    // Bot turns and area chats: the engine finds Codex through its override; no Claude anywhere.
    let env = vec![(
        "CORTEX_CODEX_BIN".to_string(),
        codex.to_string_lossy().into_owned(),
    )];
    assert!(launch::resolve(AgentKind::Claude, &[]).is_err());
    let eng = engine::adapter(Provider::Codex).unwrap();
    assert_eq!(eng.resolve_bin(&env).unwrap(), codex);
    let area = EngineAreaAgents {
        data_dir: dir.path().join("data"),
        env: env.clone(),
        unverified: true,
    };
    assert_eq!(area.bin(Provider::Codex).unwrap(), codex);
    let mut run_env = bare();
    launch::apply(AgentKind::Codex, &codex, &mut run_env).unwrap();
    assert_eq!(run(&codex, &["exec"], &run_env).0, Some(0));
    // Terminals, Sessions and the probe: Claude is not found, Codex is, with its version read
    // through its `node`.
    let data = tmp();
    let agents = store(format!("{}:{BARE}", dir.path().display()), &[], data.path());
    assert!(agents
        .detection(AgentKind::Claude)
        .unwrap()
        .path()
        .is_none());
    let detected = agents.detection(AgentKind::Codex).unwrap();
    assert_eq!(detected.path(), Some(codex.to_str().unwrap()));
    assert_eq!(detected.summary(), "FAKE-NODE codex --version");
    let (_, exe, path) = agents.terminal_executable(AgentKind::Codex).unwrap();
    assert_eq!(exe, codex.to_string_lossy());
    let (code, out) = run(&codex, &["tui"], &[("PATH".into(), path)]);
    assert_eq!((code, out.trim()), (Some(0), "FAKE-NODE codex tui"));
    let cmd = agents
        .command(
            AgentKind::Codex,
            "do it",
            dir.path().to_str().unwrap(),
            false,
        )
        .unwrap();
    let out = std::process::Command::new(&cmd.executable)
        .args(&cmd.arguments)
        .env_clear()
        .envs(&cmd.environment)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("FAKE-NODE codex exec"));
}

#[test]
fn a_fixed_path_never_reaches_the_machines_install_folders() {
    init();
    // `home/.local/bin` is one of the usual install folders: found only when they are searched.
    let home = tmp();
    let local = home.path().join(".local/bin");
    std::fs::create_dir_all(&local).unwrap();
    fake_node(&local);
    node_cli(&local, "codex");
    let empty = tmp();
    let provider = cortex_tauri_lib::agents::AgentProvider::defaults(AgentKind::Codex);
    let h = home.path().to_str().unwrap();
    let e = empty.path().to_str().unwrap();
    let t = Duration::from_secs(5);
    let fixed = cortex_tauri_lib::agents::detect::detect(&provider, e, t, Some(h), false);
    assert!(fixed.path().is_none(), "{fixed:?}");
    let usual = cortex_tauri_lib::agents::detect::detect(&provider, e, t, Some(h), true);
    assert_eq!(usual.summary(), "FAKE-NODE codex --version");
    // The registry with a fixed PATH (tests, smokes): the same, whatever `home` is.
    let data = tmp();
    let agents = AgentStore::new(
        isolated_gate(data.path()),
        AgentsConfig {
            fixed_search_path: Some(e.into()),
            shell: "/bin/sh".into(),
            home: Some(h.into()),
            path_timeout: Duration::from_secs(2),
            version_timeout: Duration::from_secs(5),
            overrides: Default::default(),
            base_env: Some(bare()),
        },
    );
    agents.ensure_detected();
    for kind in AGENTS {
        assert!(agents.detection(kind).unwrap().path().is_none(), "{kind:?}");
    }
}

#[test]
fn the_probe_reports_a_node_script_without_node_as_not_available() {
    init();
    let dir = tmp();
    node_cli(dir.path(), "gemini");
    let data = tmp();
    let agents = store(format!("{}:{BARE}", dir.path().display()), &[], data.path());
    let d = agents.detection(AgentKind::Gemini).unwrap();
    assert!(d.path().is_none(), "{d:?}");
    assert!(
        d.summary().starts_with("Gemini CLI needs Node.js:"),
        "{d:?}"
    );
}

#[test]
fn a_pipeline_step_without_node_fails_before_it_starts() {
    use cortex_tauri_lib::pipeline::exec::CortexExecutor;
    use cortex_tauri_lib::pipeline::run::{Executor, StopToken, TurnJob};
    init();
    let dir = tmp();
    let claude = dir.path().join("claude");
    // `#!/somewhere/node` that is not there: no login shell is asked.
    executable(&claude, "#!/tmp/cortex-i36-no-such-folder/node\n");
    let exec = CortexExecutor::new(Some(claude.clone()), bare());
    let job = TurnJob {
        project_id: PROJECT_ID.into(),
        pipeline_id: "p".into(),
        run_id: "r".into(),
        node_id: "n".into(),
        cwd: dir.path().to_path_buf(),
        prompt: "x".into(),
        system: String::new(),
        access: Default::default(),
        model: None,
        bot_id: None,
    };
    let r = exec.turn(&job, &StopToken::new());
    assert!(!r.ok);
    let err = r.error.unwrap_or_default();
    assert!(err.starts_with("Claude Code needs Node.js:"), "{err}");
    assert!(err.contains("CORTEX_CLAUDE_BIN"), "{err}");
}

#[test]
fn terminals_and_sessions_without_node_say_so() {
    init();
    let dir = tmp();
    node_cli(dir.path(), "qwen");
    let data = tmp();
    let agents = store(format!("{}:{BARE}", dir.path().display()), &[], data.path());
    let err = agents.terminal_executable(AgentKind::Qwen).unwrap_err();
    assert!(
        err.starts_with("Qwen Code is not available: Qwen Code needs Node.js:"),
        "{err}"
    );
    assert!(err.ends_with("without it."), "{err}");
    let err = agents
        .command(AgentKind::Qwen, "x", dir.path().to_str().unwrap(), false)
        .unwrap_err();
    assert!(
        err.starts_with("Qwen Code is not available: Qwen Code needs Node.js:"),
        "{err}"
    );
    assert!(err.ends_with("without it."), "{err}");
}

#[test]
fn one_agents_override_leaves_the_others_working() {
    init();
    let dir = tmp();
    fake_node(dir.path());
    for name in ["codex", "qwen", "gemini"] {
        node_cli(dir.path(), name);
    }
    let other = tmp();
    fake_node(other.path());
    let moved = node_cli(other.path(), "codex-nightly");
    // Process-level resolution: changing Codex's override changes Codex only.
    let qwen = dir.path().join("qwen");
    let env_a = vec![
        (
            "CORTEX_CODEX_BIN".to_string(),
            dir.path().join("codex").display().to_string(),
        ),
        ("CORTEX_QWEN_BIN".to_string(), qwen.display().to_string()),
    ];
    let mut env_b = env_a.clone();
    env_b.push(("CORTEX_CODEX_BIN".into(), moved.display().to_string()));
    assert_eq!(launch::resolve(AgentKind::Codex, &env_b).unwrap(), moved);
    for env in [&env_a, &env_b] {
        assert_eq!(launch::resolve(AgentKind::Qwen, env).unwrap(), qwen);
        assert!(launch::resolve(AgentKind::Claude, env).is_err());
    }
    // An empty override is no override.
    let empty = vec![("CORTEX_CODEX_BIN".to_string(), String::new())];
    assert!(launch::resolve(AgentKind::Codex, &empty).is_err());
    // The registry (terminals, Sessions, probe): Codex overridden, Qwen and Gemini as detected.
    let data = tmp();
    let agents = store(
        format!("{}:{BARE}", dir.path().display()),
        &[(AgentKind::Codex, &moved)],
        data.path(),
    );
    let (_, exe, path) = agents.terminal_executable(AgentKind::Codex).unwrap();
    assert_eq!(exe, moved.to_string_lossy());
    assert!(
        path.starts_with(&format!("{}:", other.path().display())),
        "{path}"
    );
    assert_eq!(
        run(&moved, &[], &[("PATH".into(), path)]).1.trim(),
        "FAKE-NODE codex-nightly"
    );
    for (kind, name) in [(AgentKind::Qwen, "qwen"), (AgentKind::Gemini, "gemini")] {
        assert_eq!(
            agents.detection(kind).unwrap().summary(),
            format!("FAKE-NODE {name} --version")
        );
        let (_, exe, path) = agents.terminal_executable(kind).unwrap();
        assert_eq!(exe, dir.path().join(name).to_string_lossy());
        assert_eq!(
            run(Path::new(&exe), &["go"], &[("PATH".into(), path)])
                .1
                .trim(),
            format!("FAKE-NODE {name} go")
        );
    }
}

/* ---------- End to end: chats on the bare PATH ---------- */

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// A fake CLI as a Node script: `#!/usr/bin/env node` first, and a `node` next to it that hands the
/// script to the fake's own interpreter (Python or sh: `#` is a comment in both).
fn as_node_script(fake: &str, dir: &Path, name: &str, with_node: bool) -> PathBuf {
    let text = std::fs::read_to_string(fixture(fake)).unwrap();
    let (shebang, body) = text.split_once('\n').unwrap();
    let interpreter = shebang.trim_start_matches("#!").trim();
    let p = dir.join(name);
    executable(&p, &format!("#!/usr/bin/env node\n{body}"));
    if with_node {
        executable(
            &dir.join("node"),
            &format!("#!/bin/sh\nexec {interpreter} \"$@\"\n"),
        );
    }
    p
}

fn codex_area_chat(with_node: bool) -> (ChatEnv, Vec<String>, Option<String>) {
    let e = ChatEnv::new("ok");
    let bin_dir = e.dir.path().join("npm-bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let codex = as_node_script("fake-codex", &bin_dir, "codex", with_node);
    let home = CodexEngine::home(&e.data, PROJECT_ID);
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(CODEX_AUTH_FILE), "{}").unwrap();
    e.store.set_area_agents(Arc::new(EngineAreaAgents {
        data_dir: e.data.clone(),
        env: vec![
            (
                "CORTEX_CODEX_BIN".into(),
                codex.to_string_lossy().into_owned(),
            ),
            ("PATH".into(), BARE.into()),
        ],
        unverified: true,
    }));
    let s = e
        .store
        .create(
            &e.project,
            CreateChatOpts {
                agent: Some("codex".into()),
                ..Default::default()
            },
        )
        .unwrap();
    let c = Collector::new();
    e.store.send(&e.project, &s.id, "hello", c.sink()).unwrap();
    c.wait_finished(Duration::from_secs(20));
    let chat = e.store.open(PROJECT_ID, &s.id).unwrap();
    let failure = chat.messages.iter().find_map(|m| m.failure.clone());
    let answers = chat
        .messages
        .iter()
        .filter(|m| m.role == Role::Assistant)
        .map(|m| m.text.clone())
        .collect();
    (e, answers, failure.map(|f| f.lines.join("\n")))
}

#[test]
fn a_codex_area_chat_runs_on_the_bare_path() {
    init();
    let (e, answers, failure) = codex_area_chat(true);
    assert!(failure.is_none(), "{failure:?}");
    assert!(
        answers.iter().any(|a| a.starts_with("Hello from Codex")),
        "{answers:?}"
    );
    assert!(e.calls().is_empty(), "Claude ran");
}

#[test]
fn a_codex_area_chat_without_node_fails_before_it_starts() {
    init();
    let (_e, answers, failure) = codex_area_chat(false);
    let failure = failure.expect("no failure");
    assert!(failure.starts_with("Codex needs Node.js:"), "{failure}");
    assert!(failure.contains("CORTEX_CODEX_BIN"), "{failure}");
    assert!(answers.iter().all(|a| a.is_empty()), "{answers:?}");
}

#[test]
fn a_claude_chat_whose_claude_is_a_node_script_runs_on_the_bare_path() {
    init();
    let dir = tmp();
    let claude = as_node_script("fake-claude", dir.path(), "claude", true);
    let e = ChatEnv::with(|c| {
        c.claude_bin = Some(claude.clone());
        c.env.push(("PATH".into(), BARE.into()));
    });
    let s = e
        .store
        .create(&e.project, CreateChatOpts::default())
        .unwrap();
    let c = Collector::new();
    e.store.send(&e.project, &s.id, "hello", c.sink()).unwrap();
    c.wait_finished(Duration::from_secs(20));
    let chat = e.store.open(PROJECT_ID, &s.id).unwrap();
    assert!(
        chat.messages.iter().all(|m| m.failure.is_none()),
        "{:?}",
        chat.messages
    );
    assert_eq!(e.calls().len(), 1, "the fake Claude did not run");
}
