//! T36 (I35, docs/impl/T36-terminal-brain-profiles.md): a terminal the user opens runs Claude Code in Full (no
//! forced mode, no tool flags), with the area's confirmation in the main folder; bots keep the Settings default;
//! user profiles pass exactly their file (`--settings`) or name (`--profile`); the header's switch restarts with
//! a notice; the area remembers the last choice. All in /tmp: the FAKE Claude, fake agents that log their argv,
//! a fixture HOME (never the real `~/.claude` or `~/.codex`), shell `/bin/sh`. Unix only, like the PTY suites.
#![cfg(unix)]

mod common;

use common::{arg_after, fake_claude};
use cortex_tauri_lib::agents::store::{AgentsConfig, AGENTS_FILE};
use cortex_tauri_lib::agents::AgentStore;
use cortex_tauri_lib::chat::model::{ChatMode, ChatWorkspace};
use cortex_tauri_lib::chat::store::{ChatStore, ProjectRef, FULL_MAIN_FOLDER_CONFIRM};
use cortex_tauri_lib::chat_terminal::ChatTerminals;
use cortex_tauri_lib::claude_session::OwnerRegistry;
use cortex_tauri_lib::error::CortexError;
use cortex_tauri_lib::lock::EditLock;
use cortex_tauri_lib::pty::PtyOptions;
use cortex_tauri_lib::terminal::brains;
use cortex_tauri_lib::terminal::model::TerminalProgram;
use cortex_tauri_lib::terminal::store::{Sink, TerminalConfig, TerminalStore};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const PID: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
const WAIT: Duration = Duration::from_secs(15);
const PROMPT: &str = "claude-finto pronto> ";
const AGENT_PROMPT: &str = "agent-ready> ";
const FAKE_AGENT: &str = "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo \"0.0.1 (fake)\"; exit 0; fi\nfor a in \"$@\"; do printf '%s\\n' \"$a\"; done > \"$0.argv\"\nprintf 'agent-ready> '\nwhile read line; do printf 'ok\\n'; done\n";

#[derive(Clone, Default)]
struct Screen(Arc<(Mutex<Vec<u8>>, Condvar)>);

impl Screen {
    fn sink(&self) -> Sink {
        let s = self.clone();
        Arc::new(move |b| {
            let (m, cv) = &*s.0;
            m.lock().unwrap().extend_from_slice(&b);
            cv.notify_all();
        })
    }
    fn wait(&self, needle: &str) {
        let (m, cv) = &*self.0;
        let deadline = Instant::now() + WAIT;
        let mut g = m.lock().unwrap();
        while !String::from_utf8_lossy(&g).contains(needle) {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "waiting for {needle}; seen: {:?}", String::from_utf8_lossy(&g));
            g = cv.wait_timeout(g, left).unwrap().0;
        }
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0 .0.lock().unwrap()).into_owned()
    }
}

struct T {
    _dir: tempfile::TempDir,
    data: PathBuf,
    root: PathBuf,
    bin: PathBuf,
    home: PathBuf,
    log: PathBuf,
    terminals: Arc<TerminalStore>,
    chats: Arc<ChatStore>,
    ct: Arc<ChatTerminals>,
}

fn env() -> T {
    let dir = common::tmp();
    let data = dir.path().join("data");
    let root = dir.path().join("alfa");
    let bin = dir.path().join("bin");
    let home = dir.path().join("home");
    for d in [&data, &root, &bin, &home] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(root.join("README.md"), "# alfa\n").unwrap();
    for name in ["codex", "qwen", "grok", "gemini"] {
        let p = bin.join(name);
        std::fs::write(&p, FAKE_AGENT).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // Settings › Chat's default is Plan: a terminal without a choice (a bot's) starts there, never in Full.
    std::fs::write(
        data.join(AGENTS_FILE),
        r#"{"version":1,"providers":[],"chat":{"defaultMode":"plan","inactivityTimeout":120}}"#,
    )
    .unwrap();
    let log = dir.path().join("argv.log");
    let base: BTreeMap<String, String> = [
        ("HOME", home.to_str().unwrap().to_string()),
        ("PATH", format!("{}:/usr/bin:/bin", bin.display())),
        ("SHELL", "/bin/sh".into()),
        ("LANG", "en_US.UTF-8".into()),
        ("FAKE_CLAUDE_LOG", log.to_str().unwrap().to_string()),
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
    let tc = TerminalConfig {
        base_env: Some(base),
        termination_interval: Duration::from_millis(300),
        pty: PtyOptions {
            silence: None,
            ..PtyOptions::default()
        },
        app_version: "0.0.0-test".into(),
        claude_grace: Duration::from_millis(300),
        ..TerminalConfig::default()
    };
    let terminals = TerminalStore::new(gate.clone(), Arc::clone(&agents), lock.clone(), tc);
    let mut s = terminals.settings();
    s.shell_path = "/bin/sh".into();
    s.shell_marks = false;
    terminals.update_settings(s).unwrap();
    let mut cc = common::config("ok", &log);
    cc.env.push(("HOME".into(), home.display().to_string()));
    let chats = ChatStore::new(gate, lock, cc);
    let ct = ChatTerminals::install(Arc::clone(&chats), &terminals, OwnerRegistry::new());
    let chats = Arc::clone(&chats);
    T {
        _dir: dir,
        data,
        root,
        bin,
        home,
        log,
        terminals,
        chats,
        ct,
    }
}

impl T {
    fn project(&self) -> ProjectRef {
        ProjectRef {
            id: PID.into(),
            root_path: self.root.display().to_string(),
        }
    }

    fn launches(&self) -> Vec<Vec<String>> {
        let text = std::fs::read_to_string(&self.log).unwrap_or_default();
        common::fake_log_blocks(&text)
            .filter(|b| !b.trim().is_empty())
            .map(|b| {
                let (args, _) = b.split_once("--cwd--\n").unwrap();
                args.lines().map(String::from).collect::<Vec<_>>()
            })
            .filter(|a| !a.iter().any(|x| x == "-p"))
            .collect()
    }

    fn last_launch(&self) -> Vec<String> {
        self.launches().last().cloned().expect("a launch")
    }

    fn agent_argv(&self, name: &str) -> Vec<String> {
        std::fs::read_to_string(self.bin.join(format!("{name}.argv")))
            .unwrap_or_default()
            .lines()
            .map(String::from)
            .collect()
    }

    /// «+ New terminal» with a choice.
    fn open_user(
        &self,
        program: TerminalProgram,
        profile: Option<&str>,
        model: Option<&str>,
        confirm: bool,
    ) -> Result<(String, Screen), CortexError> {
        let screen = Screen::default();
        let info = self.terminals.open_user(
            &self.project(),
            program,
            ChatWorkspace::default(),
            profile,
            model,
            confirm,
            80,
            24,
            true,
            screen.sink(),
        )?;
        Ok((info.terminal.id, screen))
    }

    fn switch(
        &self,
        id: &str,
        program: TerminalProgram,
        profile: Option<&str>,
        model: Option<&str>,
        confirm: bool,
    ) -> Result<Screen, CortexError> {
        let screen = Screen::default();
        self.ct.switch_terminal(
            &self.project(),
            id,
            program,
            profile,
            model,
            confirm,
            80,
            24,
            screen.sink(),
        )?;
        Ok(screen)
    }

    fn area_confirmed(&self) -> bool {
        cortex_tauri_lib::chat::full_mode::confirmed(&self.data, PID)
    }
}

fn no_mode_no_tools(args: &[String]) {
    for flag in ["--permission-mode", "--tools", "--disallowedTools", "--allowedTools"] {
        assert!(!args.iter().any(|a| a == flag), "{flag} in a Full terminal: {args:?}");
    }
    assert!(
        !args.iter().any(|a| a == "auto" || a.contains("bypassPermissions")),
        "{args:?}"
    );
}

/// A new Claude terminal with no area default: Full. In the main folder the first opening asks for the area's
/// confirmation (nothing is created without it); with it the area is confirmed once and the argv has no mode and
/// no tool flags (Cortex keeps its session flag and its `--settings` file).
#[test]
fn a_new_claude_terminal_is_full_after_the_area_confirmation() {
    let t = env();
    match t.open_user(TerminalProgram::Claude, None, None, false) {
        Err(CortexError::Conflict(m)) => assert_eq!(m, FULL_MAIN_FOLDER_CONFIRM),
        other => panic!("expected the area confirmation, got {:?}", other.map(|x| x.0)),
    }
    assert!(t.terminals.records(PID).is_empty(), "nothing created before the confirmation");
    assert!(t.launches().is_empty());
    let (tid, s) = t.open_user(TerminalProgram::Claude, None, None, true).unwrap();
    s.wait(PROMPT);
    let args = t.last_launch();
    no_mode_no_tools(&args);
    assert!(arg_after(&args, "--session-id").is_some(), "{args:?}");
    assert!(arg_after(&args, "--settings").is_some(), "Cortex's own settings file: {args:?}");
    assert!(t.area_confirmed());
    assert_eq!(t.terminals.record(&tid).unwrap().permission_mode, Some(ChatMode::Full));
    // The area asks once: a second one opens without the confirmation.
    let (_t2, s2) = t.open_user(TerminalProgram::Claude, None, None, false).unwrap();
    s2.wait(PROMPT);
    no_mode_no_tools(&t.last_launch());
}

/// A terminal opened without a choice (what bots do, `TerminalStore::open`) keeps Settings › Chat's default:
/// one explicit `--permission-mode`, never Full, even with the area confirmed.
#[test]
fn a_bot_terminal_never_gets_full_by_default() {
    let t = env();
    cortex_tauri_lib::chat::full_mode::confirm(&t.data, PID).unwrap();
    let s = Screen::default();
    let info = t
        .terminals
        .open(&t.project(), TerminalProgram::Claude, ChatWorkspace::default(), 80, 24, true, s.sink())
        .unwrap();
    s.wait(PROMPT);
    let args = t.last_launch();
    assert_eq!(arg_after(&args, "--permission-mode").as_deref(), Some("plan"), "{args:?}");
    assert_eq!(t.terminals.record(&info.terminal.id).unwrap().permission_mode, Some(ChatMode::Plan));
}

/// After a revoke, a Full terminal in the main folder restarts in Read with one line (the T33 rule).
#[test]
fn full_without_the_area_confirmation_restarts_in_read_with_a_line() {
    let t = env();
    let (tid, s) = t.open_user(TerminalProgram::Claude, Some("full"), None, true).unwrap();
    s.wait(PROMPT);
    t.ct.revoke_full_mode(PID).unwrap();
    let screen = Screen::default();
    t.terminals.reopen(&t.project(), &tid, 80, 24, true, screen.sink()).unwrap();
    screen.wait(PROMPT);
    assert!(screen.text().contains("Mode Full → Read:"), "{}", screen.text());
    assert_eq!(arg_after(&t.last_launch(), "--permission-mode").as_deref(), Some("default"));
    assert_eq!(t.terminals.record(&tid).unwrap().permission_mode, Some(ChatMode::ReadOnly));
}

/// A Claude user profile passes exactly its file, once, and no Cortex settings file; a missing one starts in Read
/// with one line. Read, Plan, Edit keep their explicit mode; Edit in the main folder asks the tab's confirmation.
#[test]
fn claude_profiles_pass_exactly_their_file_or_their_mode() {
    let t = env();
    let cfg = t.home.join(".claude");
    std::fs::create_dir_all(&cfg).unwrap();
    let file = cfg.join("settings.work.json");
    std::fs::write(&file, r#"{"permissions":{"defaultMode":"plan"}}"#).unwrap();
    let ids: Vec<String> = t.terminals.brains(PID).brains[1].profiles.iter().map(|p| p.id.clone()).collect();
    assert_eq!(ids, ["readOnly", "plan", "edit", "full", "user:work"]);
    let (tid, s) = t.open_user(TerminalProgram::Claude, Some("user:work"), None, true).unwrap();
    s.wait(PROMPT);
    let args = t.last_launch();
    no_mode_no_tools(&args);
    assert_eq!(args.iter().filter(|a| *a == "--settings").count(), 1, "{args:?}");
    assert_eq!(arg_after(&args, "--settings").as_deref(), Some(file.to_str().unwrap()));
    assert!(s.text().contains("Profile “work”"), "{}", s.text());
    // The file goes: the next start is Read, with its line.
    std::fs::remove_file(&file).unwrap();
    let screen = Screen::default();
    t.terminals.reopen(&t.project(), &tid, 80, 24, true, screen.sink()).unwrap();
    screen.wait(PROMPT);
    assert!(screen.text().contains("Profile “work” not found: Claude Code starts in Read."), "{}", screen.text());
    assert_eq!(arg_after(&t.last_launch(), "--permission-mode").as_deref(), Some("default"));
    assert_eq!(t.terminals.record(&tid).unwrap().user_profile(), None);
    // Built-in modes: one explicit mode each.
    for (p, want) in [("readOnly", "default"), ("plan", "plan")] {
        let (_id, s) = t.open_user(TerminalProgram::Claude, Some(p), None, false).unwrap();
        s.wait(PROMPT);
        assert_eq!(arg_after(&t.last_launch(), "--permission-mode").as_deref(), Some(want));
    }
    match t.open_user(TerminalProgram::Claude, Some("edit"), None, false) {
        Err(CortexError::Conflict(m)) => assert!(m.contains("main area folder"), "{m}"),
        other => panic!("Edit in the main folder must ask: {:?}", other.map(|x| x.0)),
    }
    let (_id, s) = t.open_user(TerminalProgram::Claude, Some("edit"), None, true).unwrap();
    s.wait(PROMPT);
    assert_eq!(arg_after(&t.last_launch(), "--permission-mode").as_deref(), Some("acceptEdits"));
    // No profile id maps to auto / bypassPermissions.
    for bad in ["auto", "bypassPermissions", "user:../x"] {
        assert!(t.open_user(TerminalProgram::Claude, Some(bad), None, true).is_err(), "{bad}");
    }
}

/// A Codex profile passes exactly `--profile <name>`; the default passes nothing; a missing one starts with
/// Codex's defaults and one line. Only the names of `config.toml` are read.
#[test]
fn codex_profiles_pass_exactly_their_name() {
    let t = env();
    let codex = t.home.join(".codex");
    std::fs::create_dir_all(&codex).unwrap();
    std::fs::write(codex.join("config.toml"), "[profiles.fast]\nmodel = \"x\"\n").unwrap();
    let (_id, s) = t.open_user(TerminalProgram::Codex, None, None, false).unwrap();
    s.wait(AGENT_PROMPT);
    assert!(t.agent_argv("codex").is_empty(), "{:?}", t.agent_argv("codex"));
    let (tid, s) = t.open_user(TerminalProgram::Codex, Some("user:fast"), None, false).unwrap();
    s.wait(AGENT_PROMPT);
    assert_eq!(t.agent_argv("codex"), ["--profile", "fast"]);
    std::fs::write(codex.join("config.toml"), "").unwrap();
    let screen = Screen::default();
    t.terminals.reopen(&t.project(), &tid, 80, 24, true, screen.sink()).unwrap();
    screen.wait(AGENT_PROMPT);
    assert!(screen.text().contains("Codex profile “fast” is not in config.toml"), "{}", screen.text());
    assert!(t.agent_argv("codex").is_empty());
    assert!(t.open_user(TerminalProgram::Codex, Some("full"), None, false).is_err(), "Full is Claude Code's");
}

/// The header's switch: Shell → Claude Code (Full, confirmed) → Codex → Claude Code again (it resumes its
/// conversation once used), each with its line; the model goes as `--model`; the area remembers the last.
#[test]
fn the_switch_restarts_with_a_notice_and_the_area_remembers() {
    let t = env();
    let (tid, s) = t.open_user(TerminalProgram::Shell, None, None, false).unwrap();
    s.wait("$");
    assert!(matches!(
        t.switch(&tid, TerminalProgram::Claude, None, None, false),
        Err(CortexError::Conflict(_))
    ));
    let s = t.switch(&tid, TerminalProgram::Claude, None, Some("opus"), true).unwrap();
    s.wait(PROMPT);
    assert!(s.text().contains("Switched to Claude Code · Full · opus: a new conversation."), "{}", s.text());
    let args = t.last_launch();
    no_mode_no_tools(&args);
    assert_eq!(arg_after(&args, "--model").as_deref(), Some("opus"));
    let r = t.terminals.record(&tid).unwrap();
    assert_eq!((r.program, r.title.as_str()), (TerminalProgram::Claude, "Claude Code"));
    // Used once, it becomes a chat (T10a).
    t.terminals.write(&tid, b"ciao\r").unwrap();
    assert!(common::eventually(WAIT, || t.terminals.record(&tid).unwrap().chat_id.is_some()));
    let s = t.switch(&tid, TerminalProgram::Codex, None, None, false).unwrap();
    s.wait(AGENT_PROMPT);
    assert!(s.text().contains(cortex_tauri_lib::terminal::store::LEFT_CHAT), "{}", s.text());
    assert!(s.text().contains("Switched to Codex · Default: a new conversation."), "{}", s.text());
    // Used, it had become a chat: another brain makes it leave the chat, and Claude Code comes back with its own.
    let s = t.switch(&tid, TerminalProgram::Claude, Some("plan"), None, false).unwrap();
    s.wait(PROMPT);
    assert!(s.text().contains("Switched to Claude Code · Plan: a new conversation."), "{}", s.text());
    let args = t.last_launch();
    assert_eq!(arg_after(&args, "--resume"), None, "{args:?}");
    assert_eq!(arg_after(&args, "--permission-mode").as_deref(), Some("plan"));
    assert_eq!(arg_after(&args, "--model"), None);
    // The area's default is the last choice: the next Claude terminal starts in Plan.
    let d = brains::area_default(&t.data, PID).unwrap();
    assert_eq!((d.program, d.profile.as_deref()), (TerminalProgram::Claude, Some("plan")));
    let (_id, s) = t.open_user(TerminalProgram::Claude, None, None, false).unwrap();
    s.wait(PROMPT);
    assert_eq!(arg_after(&t.last_launch(), "--permission-mode").as_deref(), Some("plan"));
}

/// A terminal that continues a chat: a built-in mode goes through the chat; another brain (or a user profile)
/// makes it leave the chat, which keeps its conversation, with one line.
#[test]
fn a_chat_terminal_keeps_its_mode_or_leaves_the_chat() {
    let t = env();
    let chat = t.chats.create(&t.project(), Default::default()).unwrap().id;
    let s = Screen::default();
    let info = t.ct.continue_in_terminal(&t.project(), &chat, 80, 24, true, s.sink()).unwrap();
    s.wait(PROMPT);
    let id = info.terminal.id;
    let sid = t.terminals.record(&id).unwrap().claude_session_id;
    let s = t.switch(&id, TerminalProgram::Claude, Some("plan"), None, false).unwrap();
    s.wait(PROMPT);
    assert_eq!(t.chats.open(PID, &chat).unwrap().mode, ChatMode::Plan);
    assert_eq!(t.terminals.record(&id).unwrap().chat_id.as_deref(), Some(chat.as_str()));
    let s = t.switch(&id, TerminalProgram::Codex, None, None, false).unwrap();
    s.wait(AGENT_PROMPT);
    assert!(s.text().contains(cortex_tauri_lib::terminal::store::LEFT_CHAT), "{}", s.text());
    let r = t.terminals.record(&id).unwrap();
    assert_eq!((r.chat_id, r.program), (None, TerminalProgram::Codex));
    assert_ne!(r.claude_session_id, sid, "the terminal never shares the chat's session");
    assert!(t.chats.open(PID, &chat).is_ok());
}

/// A plain Full terminal that becomes a chat at its first prompt (T10a) stays Full: the user chose it, with the
/// area's confirmation (T33's rule, the same as a chat's menu).
#[test]
fn a_full_terminal_that_becomes_a_chat_stays_full() {
    let t = env();
    let (tid, s) = t.open_user(TerminalProgram::Claude, None, None, true).unwrap();
    s.wait(PROMPT);
    t.terminals.write(&tid, b"ciao\r").unwrap();
    assert!(common::eventually(WAIT, || t.terminals.record(&tid).unwrap().chat_id.is_some()));
    let cid = t.terminals.record(&tid).unwrap().chat_id.unwrap();
    let c = t.chats.open(PID, &cid).unwrap();
    assert_eq!(c.mode, ChatMode::Full, "{:?}", c.messages);
    let screen = Screen::default();
    t.terminals.reopen(&t.project(), &tid, 80, 24, true, screen.sink()).unwrap();
    screen.wait(PROMPT);
    no_mode_no_tools(&t.last_launch());
}

/// Review fix (H1): a terminal on a profile of the user's stays plain at its first prompt (no hooks, no chat to
/// follow its turns); after a revoke it restarts in Read without the user's file.
#[test]
fn a_user_profile_terminal_never_becomes_a_chat_and_drops_its_file_out_of_full() {
    let t = env();
    let cfg = t.home.join(".claude");
    std::fs::create_dir_all(&cfg).unwrap();
    let file = cfg.join("settings.work.json");
    std::fs::write(&file, "{}").unwrap();
    let (tid, s) = t.open_user(TerminalProgram::Claude, Some("user:work"), None, true).unwrap();
    s.wait(PROMPT);
    t.terminals.write(&tid, b"ciao\r").unwrap();
    assert!(common::eventually(WAIT, || t.terminals.record(&tid).unwrap().claude_session_used));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(t.terminals.record(&tid).unwrap().chat_id, None);
    t.ct.revoke_full_mode(PID).unwrap();
    let screen = Screen::default();
    t.terminals.reopen(&t.project(), &tid, 80, 24, true, screen.sink()).unwrap();
    screen.wait(PROMPT);
    let args = t.last_launch();
    assert_eq!(arg_after(&args, "--permission-mode").as_deref(), Some("default"), "{args:?}");
    assert_ne!(arg_after(&args, "--settings").as_deref(), Some(file.to_str().unwrap()), "{args:?}");
    assert_eq!(t.terminals.record(&tid).unwrap().user_profile(), None);
}

/// Review fix (M2): `""` is the explicit Default model; `None` is the area's remembered one.
#[test]
fn the_default_model_is_an_explicit_choice() {
    let t = env();
    let (_a, s) = t.open_user(TerminalProgram::Claude, Some("plan"), Some("opus"), false).unwrap();
    s.wait(PROMPT);
    assert_eq!(arg_after(&t.last_launch(), "--model").as_deref(), Some("opus"));
    let (_b, s) = t.open_user(TerminalProgram::Claude, Some("plan"), None, false).unwrap();
    s.wait(PROMPT);
    assert_eq!(arg_after(&t.last_launch(), "--model").as_deref(), Some("opus"), "the area's");
    let (_c, s) = t.open_user(TerminalProgram::Claude, Some("plan"), Some(""), false).unwrap();
    s.wait(PROMPT);
    assert_eq!(arg_after(&t.last_launch(), "--model"), None);
    assert_eq!(brains::area_default(&t.data, PID).unwrap().model, None);
}
