//! T24a (I25): every Claude that Cortex starts in a terminal carries exactly one explicit
//! `--permission-mode`, never `auto` nor `bypassPermissions` by default; the linked chat takes the
//! process's mode; a mode change restarts Claude with `--resume`; the other terminals' argv is
//! unchanged; `permissionMode` on the terminal record is additive. All in /tmp with the FAKE Claude
//! (`tests/fixtures/fake-claude`), fake agents that only log their argv, fake HOME, shell `/bin/sh`.
//! Unix only (`/bin/sh` fake agents, Unix permissions, `ps`), like the other PTY suites gated in T27a.
#![cfg(unix)]

mod common;

use common::{arg_after, fake_claude};
use cortex_tauri_lib::agents::provider::dangerous_arguments;
use cortex_tauri_lib::agents::store::{AgentsConfig, AGENTS_FILE};
use cortex_tauri_lib::agents::AgentStore;
use cortex_tauri_lib::chat::model::{ChatMode, ChatWorkspace, Conversation};
use cortex_tauri_lib::chat::store::{ChatStore, CreateChatOpts, ProjectRef};
use cortex_tauri_lib::chat_terminal::ChatTerminals;
use cortex_tauri_lib::claude_session::OwnerRegistry;
use cortex_tauri_lib::lock::EditLock;
use cortex_tauri_lib::pty::PtyOptions;
use cortex_tauri_lib::terminal::command::{build, BuildError, BuildInput, ClaudeRenderer};
use cortex_tauri_lib::terminal::model::{ClaudeLaunch, TerminalProgram, TerminalsFile};
use cortex_tauri_lib::terminal::store::{Sink, TerminalConfig, TerminalStore};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const PID: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
const WAIT: Duration = Duration::from_secs(15);
const PROMPT: &str = "claude-finto pronto> ";

/* ---------- Terminal bytes ---------- */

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
    fn wait_count(&self, needle: &str, n: usize) {
        let (m, cv) = &*self.0;
        let deadline = Instant::now() + WAIT;
        let mut g = m.lock().unwrap();
        while String::from_utf8_lossy(&g).matches(needle).count() < n {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(
                !left.is_zero(),
                "waiting for {needle} ×{n}; seen: {:?}",
                String::from_utf8_lossy(&g)
            );
            g = cv.wait_timeout(g, left).unwrap().0;
        }
    }
    fn wait_any(&self) {
        let (m, cv) = &*self.0;
        let deadline = Instant::now() + WAIT;
        let mut g = m.lock().unwrap();
        while g.is_empty() {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "no output");
            g = cv.wait_timeout(g, left).unwrap().0;
        }
    }
}

/* ---------- Environment ---------- */

/// A fake agent that is not Claude: logs its argv (one per line) to `<bin>/<name>.argv` and reads.
const FAKE_AGENT: &str = "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo \"0.0.1 (fake)\"; exit 0; fi\nfor a in \"$@\"; do printf '%s\\n' \"$a\"; done > \"$0.argv\"\nprintf 'agent-ready> '\nwhile read line; do printf 'ok\\n'; done\n";

/// What is in `agents.json` before the stores start.
#[derive(Clone, Copy, Debug)]
enum AgentsJson {
    Missing,
    NoChatKey,
    Corrupt,
    DefaultMode(&'static str),
}

struct T {
    _dir: tempfile::TempDir,
    data: PathBuf,
    root: PathBuf,
    bin: PathBuf,
    log: PathBuf,
    agents: Arc<AgentStore>,
    chats: Arc<ChatStore>,
    terminals: Arc<TerminalStore>,
    ct: Arc<ChatTerminals>,
}

fn env(agents_json: AgentsJson) -> T {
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
    let chat = |mode: &str| {
        format!(
            r#"{{"version":1,"providers":[],"chat":{{"defaultMode":"{mode}","inactivityTimeout":120}}}}"#
        )
    };
    match agents_json {
        AgentsJson::Missing => {}
        AgentsJson::NoChatKey => {
            std::fs::write(data.join(AGENTS_FILE), r#"{"version":1,"providers":[]}"#).unwrap()
        }
        AgentsJson::Corrupt => std::fs::write(data.join(AGENTS_FILE), "{ not json").unwrap(),
        AgentsJson::DefaultMode(m) => std::fs::write(data.join(AGENTS_FILE), chat(m)).unwrap(),
    }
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
    let owners = OwnerRegistry::new();
    let ct = ChatTerminals::install(Arc::clone(&chats), &terminals, owners);
    T {
        _dir: dir,
        data,
        root,
        bin,
        log,
        agents,
        chats,
        terminals,
        ct,
    }
}

fn eventually(what: &str, f: impl Fn() -> bool) {
    assert!(common::eventually(WAIT, f), "did not happen: {what}");
}

impl T {
    fn project(&self) -> ProjectRef {
        ProjectRef {
            id: PID.into(),
            root_path: self.root.display().to_string(),
        }
    }

    /// The fake Claude's interactive launches (without `-p`), oldest first.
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

    fn open(&self, program: TerminalProgram) -> (String, Screen) {
        let screen = Screen::default();
        let info = self
            .terminals
            .open(
                &self.project(),
                program,
                ChatWorkspace::default(),
                80,
                24,
                true,
                screen.sink(),
            )
            .unwrap();
        (info.terminal.id, screen)
    }

    /// A Claude Code terminal from «New terminal» (no chat), at its prompt.
    fn open_claude(&self) -> (String, Screen) {
        let (id, s) = self.open(TerminalProgram::Claude);
        s.wait_count(PROMPT, 1);
        (id, s)
    }

    fn new_chat(&self, mode: ChatMode) -> String {
        let id = self
            .chats
            .create(&self.project(), CreateChatOpts::default())
            .unwrap()
            .id;
        self.chats.set_mode(PID, &id, mode, true).unwrap();
        id
    }

    fn conv(&self, chat: &str) -> Conversation {
        self.chats.open(PID, chat).unwrap()
    }

    /// One line sent to Claude: from the first one the session is used and the linked chat is born.
    fn submit(&self, tid: &str, screen: &Screen, n: usize) -> String {
        self.terminals.write(tid, b"ciao\r").unwrap();
        screen.wait_count(PROMPT, n);
        eventually("the linked chat", || {
            self.terminals.record(tid).unwrap().chat_id.is_some()
        });
        self.terminals.record(tid).unwrap().chat_id.unwrap()
    }

    fn set_mode(&self, tid: &str, mode: ChatMode) -> Screen {
        self.set_mode_confirmed(tid, mode, false)
    }

    /// `confirm`: the main-folder confirmation given on the tab (review fix S1).
    fn set_mode_confirmed(&self, tid: &str, mode: ChatMode, confirm: bool) -> Screen {
        let screen = Screen::default();
        self.ct
            .set_terminal_mode(&self.project(), tid, mode, confirm, 80, 24, screen.sink())
            .unwrap();
        screen.wait_count(PROMPT, 1);
        screen
    }
}

/// Exactly one `--permission-mode`, right after the session flag (before `--settings`).
fn single_mode(args: &[String]) -> String {
    let at: Vec<usize> = args
        .iter()
        .enumerate()
        .filter(|(_, a)| a.as_str() == "--permission-mode")
        .map(|(i, _)| i)
        .collect();
    assert_eq!(at.len(), 1, "exactly one --permission-mode: {args:?}");
    let session = args
        .iter()
        .position(|a| a == "--session-id" || a == "--resume" || a == "--continue")
        .expect("a session flag");
    let width = if args[session] == "--continue" { 1 } else { 2 };
    assert_eq!(
        at[0],
        session + width,
        "right after the session flag: {args:?}"
    );
    if let Some(s) = args.iter().position(|a| a == "--settings") {
        assert!(at[0] < s, "before --settings: {args:?}");
    }
    args[at[0] + 1].clone()
}

/// Review fix (S2, T24 round 2 M4): a terminal carries the chat's own rules for its mode (default
/// permissions here): Read and Plan deny every writing tool and Bash, Read also has the chat's tool set;
/// Edit is denied on the folder's `.git`. Nothing is pre-approved (in a terminal Claude asks).
fn read_tools_removed(args: &[String], mode: &str) {
    let (tools, denied) = match mode {
        "default" => (Some("Read,Glob,Grep"), "Edit Write MultiEdit NotebookEdit Bash"),
        "plan" => (None, "Edit Write MultiEdit NotebookEdit Bash"),
        "acceptEdits" => (
            None,
            "MultiEdit NotebookEdit Bash Edit(./.git) Edit(./.git/**) Write(./.git) Write(./.git/**)",
        ),
        other => panic!("unexpected mode {other}"),
    };
    let once = |flag: &str| args.iter().filter(|a| *a == flag).count();
    assert_eq!(once("--disallowedTools"), 1, "{mode}: {args:?}");
    assert_eq!(
        arg_after(args, "--disallowedTools").as_deref(),
        Some(denied),
        "{mode}: {args:?}"
    );
    assert_eq!(
        once("--tools"),
        usize::from(tools.is_some()),
        "{mode}: {args:?}"
    );
    assert_eq!(
        arg_after(args, "--tools").as_deref(),
        tools,
        "{mode}: {args:?}"
    );
    assert_eq!(
        once("--allowedTools"),
        0,
        "nothing pre-approved in {mode}: {args:?}"
    );
}

/* ---------- Path 1: a new terminal with no chat, for every default ---------- */

/// Settings › Chat's default for each value, absent and corrupt: one explicit mode, never `auto` nor
/// `bypassPermissions`. Review fix (S1): a default Edit in the main folder starts as Read, as a chat
/// would (Edit there needs the confirmation on the tab).
#[test]
fn new_terminal_without_chat_uses_the_settings_default() {
    let table = [
        (AgentsJson::DefaultMode("readOnly"), "default"),
        (AgentsJson::DefaultMode("plan"), "plan"),
        (AgentsJson::DefaultMode("edit"), "default"),
        (AgentsJson::DefaultMode("auto"), "default"),
        (AgentsJson::DefaultMode("bypassPermissions"), "default"),
        (AgentsJson::NoChatKey, "default"),
        (AgentsJson::Missing, "default"),
        (AgentsJson::Corrupt, "default"),
    ];
    for (json, expected) in table {
        let t = env(json);
        let (tid, _s) = t.open_claude();
        let args = t.last_launch();
        assert!(
            arg_after(&args, "--session-id").is_some(),
            "{json:?}: {args:?}"
        );
        assert_eq!(single_mode(&args), expected, "{json:?}");
        read_tools_removed(&args, expected);
        assert!(
            !args
                .iter()
                .any(|a| a.eq_ignore_ascii_case("auto") || a.contains("bypassPermissions")),
            "{json:?}: {args:?}"
        );
        // The mode it started in is on the record (the tab shows it).
        let r = t.terminals.record(&tid).unwrap();
        assert_eq!(
            r.permission_mode.and_then(|m| m.permission_mode()),
            Some(expected),
            "{json:?}"
        );
        t.terminals.close(&tid).unwrap();
    }
}

/* ---------- Path 2: «Continue in terminal», a bound chat in each mode ---------- */

#[test]
fn continue_in_terminal_carries_the_chat_mode() {
    let t = env(AgentsJson::DefaultMode("plan"));
    for mode in [ChatMode::ReadOnly, ChatMode::Plan, ChatMode::Edit] {
        let chat = t.new_chat(mode);
        let screen = Screen::default();
        let info =
            t.ct.continue_in_terminal(&t.project(), &chat, 80, 24, true, screen.sink())
                .unwrap();
        screen.wait_count(PROMPT, 1);
        let args = t.last_launch();
        let expected = mode.permission_mode().unwrap();
        assert_eq!(single_mode(&args), expected, "{mode:?}");
        read_tools_removed(&args, expected);
        assert_eq!(
            t.terminals
                .record(&info.terminal.id)
                .unwrap()
                .permission_mode,
            Some(mode)
        );
        t.ct.return_to_chat(&chat).unwrap();
    }
}

/* ---------- Path 3: reopen ---------- */

/// A paused terminal with no chat reopens in the mode it had (not in a later default); a used one
/// resumes with `--resume` in its chat's mode.
#[test]
fn reopened_terminal_keeps_one_explicit_mode() {
    let t = env(AgentsJson::DefaultMode("plan"));
    let (tid, _s) = t.open_claude();
    assert_eq!(single_mode(&t.last_launch()), "plan");
    assert!(t.terminals.stop_and_wait(&tid));
    t.agents.set_chat_settings("edit", 120).unwrap();
    let screen = Screen::default();
    t.terminals
        .reopen(&t.project(), &tid, 80, 24, true, screen.sink())
        .unwrap();
    screen.wait_count(PROMPT, 1);
    let args = t.last_launch();
    assert!(arg_after(&args, "--session-id").is_some(), "{args:?}");
    assert_eq!(single_mode(&args), "plan");

    // Used: the linked chat is born (Plan), Reopen resumes the session in the chat's mode.
    let chat = t.submit(&tid, &screen, 2);
    assert!(t.terminals.stop_and_wait(&tid));
    t.chats
        .set_mode(PID, &chat, ChatMode::ReadOnly, true)
        .unwrap();
    let again = Screen::default();
    t.terminals
        .reopen(&t.project(), &tid, 80, 24, true, again.sink())
        .unwrap();
    again.wait_count(PROMPT, 1);
    let args = t.last_launch();
    let sid = t.terminals.record(&tid).unwrap().claude_session_id.unwrap();
    assert_eq!(arg_after(&args, "--resume").as_deref(), Some(sid.as_str()));
    assert_eq!(single_mode(&args), "default");
    assert_eq!(
        t.terminals.record(&tid).unwrap().permission_mode,
        Some(ChatMode::ReadOnly)
    );
    t.terminals.close(&tid).unwrap();
}

/* ---------- Paths 4 and 5: first Enter, restart after a mode change ---------- */

/// The linked chat takes the mode in the process argv: the default (Plan here, Read in the chat
/// store's own default). Review fix (S1): in the main folder a Settings default Edit starts as Read
/// and its chat is Read; Edit chosen on the tab needs the main-folder confirmation (refused without it,
/// nothing restarted), and with it process and chat are both Edit.
#[test]
fn first_submit_links_a_chat_in_the_process_mode() {
    let t = env(AgentsJson::DefaultMode("plan"));
    let (tid, s) = t.open_claude();
    assert_eq!(single_mode(&t.last_launch()), "plan");
    let chat = t.submit(&tid, &s, 2);
    assert_eq!(t.conv(&chat).mode, ChatMode::Plan);
    t.terminals.close(&tid).unwrap();

    // Settings › Chat says Edit: in the main folder the process and its chat are Read.
    t.agents.set_chat_settings("edit", 120).unwrap();
    let (tid, s) = t.open_claude();
    assert_eq!(single_mode(&t.last_launch()), "default");
    let chat = t.submit(&tid, &s, 2);
    assert_eq!(t.conv(&chat).mode, ChatMode::ReadOnly);
    t.terminals.close(&tid).unwrap();
    t.agents.set_chat_settings("plan", 120).unwrap();

    // Edit on the tab without the confirmation: Conflict, no restart, nothing stored.
    let (tid, _s) = t.open_claude();
    let before = t.launches().len();
    let err =
        t.ct.set_terminal_mode(
            &t.project(),
            &tid,
            ChatMode::Edit,
            false,
            80,
            24,
            Screen::default().sink(),
        )
        .unwrap_err();
    assert_eq!(err.kind(), "conflict", "{err}");
    assert!(err.to_string().contains("main area folder"), "{err}");
    assert_eq!(t.launches().len(), before);
    let r = t.terminals.record(&tid).unwrap();
    assert_eq!(r.permission_mode, Some(ChatMode::Plan));
    assert!(!r.main_folder_write_confirmed);

    // With the confirmation: Edit, and the chat born at the first Enter is Edit too.
    let screen = t.set_mode_confirmed(&tid, ChatMode::Edit, true);
    let args = t.last_launch();
    assert!(
        arg_after(&args, "--session-id").is_some(),
        "never used: {args:?}"
    );
    assert_eq!(single_mode(&args), "acceptEdits");
    let chat = t.submit(&tid, &screen, 2);
    assert_eq!(t.conv(&chat).mode, ChatMode::Edit);
    let r = t.terminals.record(&tid).unwrap();
    assert_eq!(r.permission_mode, Some(ChatMode::Edit));
    assert!(r.main_folder_write_confirmed);
    // Back to Read: the confirmation is not kept for a later Edit.
    let _s = t.set_mode(&tid, ChatMode::ReadOnly);
    assert!(
        !t.terminals
            .record(&tid)
            .unwrap()
            .main_folder_write_confirmed
    );
    t.terminals.close(&tid).unwrap();
}

/// Review fix (S1): in a Session's worktree Edit needs no confirmation, on the tab or from the
/// Settings default; the linked chat is Edit as well. When the worktree is gone the terminal goes
/// back to the main folder and its unconfirmed Edit starts as Read.
#[test]
fn edit_in_a_worktree_needs_no_confirmation() {
    let t = env(AgentsJson::DefaultMode("edit"));
    let wt = t._dir.path().join("worktree-uno");
    std::fs::create_dir_all(&wt).unwrap();
    let sessions = |list: &str| std::fs::write(t.data.join("sessions.json"), list).unwrap();
    sessions(&format!(
        r#"{{"version":2,"sessions":[{{"id":"AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE","projectID":"{PID}","title":"Sessione uno","slug":"uno","branch":"cortex/uno","baseBranch":"main","repositoryPath":"/tmp","worktreePath":"{}","createdAt":"2026-12-01T10:00:00Z","status":"waiting"}}]}}"#,
        wt.display()
    ));
    let ws = cortex_tauri_lib::sessions::available_workspaces(&t.data, PID)
        .into_iter()
        .find(|w| !w.is_main())
        .expect("the Session's workspace");
    let screen = Screen::default();
    let tid = t
        .terminals
        .open(
            &t.project(),
            TerminalProgram::Claude,
            ws,
            80,
            24,
            true,
            screen.sink(),
        )
        .unwrap()
        .terminal
        .id;
    screen.wait_count(PROMPT, 1);
    let args = t.last_launch();
    assert_eq!(single_mode(&args), "acceptEdits");
    read_tools_removed(&args, "acceptEdits");
    let chat = t.submit(&tid, &screen, 2);
    assert_eq!(t.conv(&chat).mode, ChatMode::Edit);
    // On the tab: Plan, then Edit again, never asked.
    let _s = t.set_mode(&tid, ChatMode::Plan);
    let _s = t.set_mode(&tid, ChatMode::Edit);
    assert_eq!(single_mode(&t.last_launch()), "acceptEdits");
    assert!(
        !t.terminals
            .record(&tid)
            .unwrap()
            .main_folder_write_confirmed
    );
    assert!(t.terminals.stop_and_wait(&tid));
    // The Session is gone: neither the chat's worktree Edit nor the record's own was confirmed for
    // the main folder, where the terminal now restarts.
    sessions(r#"{"version":2,"sessions":[]}"#);
    let before = t.launches().len();
    let again = Screen::default();
    t.terminals
        .reopen(&t.project(), &tid, 80, 24, true, again.sink())
        .unwrap();
    again.wait_any();
    eventually("the restart in the main folder", || {
        t.launches().len() > before
            && t.terminals
                .record(&tid)
                .is_some_and(|r| r.workspace.is_main())
    });
    let args = t.last_launch();
    assert_eq!(single_mode(&args), "default", "{args:?}");
    read_tools_removed(&args, "default");
    t.terminals.close(&tid).unwrap();
}

/// Plan chosen on the tab of a running, used terminal: a new process with `--resume <id>` and exactly
/// one `--permission-mode plan`, in the same tab; the bound chat follows.
#[test]
fn mode_change_restarts_with_resume_and_the_chat_follows() {
    let t = env(AgentsJson::Missing);
    let (tid, s) = t.open_claude();
    let chat = t.submit(&tid, &s, 2);
    assert_eq!(t.conv(&chat).mode, ChatMode::ReadOnly);
    let before = t.launches().len();
    let old_pid = t.terminals.process(&tid).unwrap().pid();
    let started = Instant::now();
    let _screen = t.set_mode(&tid, ChatMode::Plan);
    let elapsed = started.elapsed();
    assert_eq!(t.launches().len(), before + 1);
    let args = t.last_launch();
    let sid = t.terminals.record(&tid).unwrap().claude_session_id.unwrap();
    assert_eq!(arg_after(&args, "--resume").as_deref(), Some(sid.as_str()));
    assert_eq!(single_mode(&args), "plan");
    assert_ne!(t.terminals.process(&tid).unwrap().pid(), old_pid);
    assert_eq!(t.conv(&chat).mode, ChatMode::Plan);
    let r = t.terminals.record(&tid).unwrap();
    assert_eq!(r.permission_mode, Some(ChatMode::Plan));
    assert_eq!(r.chat_id.as_deref(), Some(chat.as_str()));
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
    // Not a Claude terminal: no mode to change.
    let (shell, _s) = t.open(TerminalProgram::Shell);
    assert!(t
        .ct
        .set_terminal_mode(
            &t.project(),
            &shell,
            ChatMode::Plan,
            false,
            80,
            24,
            Screen::default().sink()
        )
        .is_err());
    t.terminals.close(&tid).unwrap();
    t.terminals.close(&shell).unwrap();
}

/* ---------- Guard ---------- */

#[test]
fn guard_refuses_auto_and_bypass_permissions() {
    let s = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
    for bad in [
        s(&["--permission-mode", "auto"]),
        s(&["--permission-mode", "AUTO"]),
        s(&["--permission-mode=auto"]),
        s(&["--permission-mode", "bypassPermissions"]),
        s(&["--permission-mode=bypassPermissions"]),
    ] {
        assert!(!dangerous_arguments(&bad).is_empty(), "{bad:?}");
    }
    for ok in [
        s(&["--permission-mode", "default"]),
        s(&["--permission-mode", "plan"]),
        s(&["--permission-mode", "acceptEdits"]),
        s(&["--approval-mode", "auto-edit"]),
        s(&["-m", "auto"]),
    ] {
        assert!(dangerous_arguments(&ok).is_empty(), "{ok:?}");
    }
    // A refused argv does not start: the build says why.
    let base = BTreeMap::new();
    let e = build(BuildInput {
        program: TerminalProgram::Claude,
        working_directory: "/tmp",
        shell: "/bin/zsh",
        provider: None,
        executable_path: Some("/usr/local/bin/claude"),
        search_path: None,
        claude: ClaudeLaunch::New("id".into()),
        claude_extra: s(&["--permission-mode", "auto"]),
        claude_renderer: ClaudeRenderer::Auto,
        base_environment: &base,
        default_locale: "en_US.UTF-8",
        app_version: "0",
    })
    .unwrap_err();
    assert!(matches!(e, BuildError::DangerousArguments(_)), "{e:?}");
    assert!(e.to_string().contains("--permission-mode auto"), "{e}");
}

/* ---------- The other terminals: argv unchanged (golden) ---------- */

#[test]
fn other_terminals_argv_is_unchanged() {
    let t = env(AgentsJson::DefaultMode("edit"));
    let golden: [(TerminalProgram, &str, &[&str]); 4] = [
        (TerminalProgram::Codex, "codex", &[]),
        (
            TerminalProgram::Qwen,
            "qwen",
            &["--auth-type", "openai", "-m", "gemma4:26b-a4b-it-q8_0"],
        ),
        (TerminalProgram::Grok, "grok", &[]),
        (TerminalProgram::Gemini, "gemini", &[]),
    ];
    for (program, name, expected) in golden {
        let (tid, s) = t.open(program);
        s.wait_count("agent-ready> ", 1);
        let argv = std::fs::read_to_string(t.bin.join(format!("{name}.argv"))).unwrap();
        let argv: Vec<&str> = argv.lines().collect();
        assert_eq!(argv, expected, "{program:?}");
        assert!(t.terminals.record(&tid).unwrap().permission_mode.is_none());
        t.terminals.close(&tid).unwrap();
    }
    // The Shell: `$SHELL -l`, nothing else (the real argv of the process).
    let (tid, s) = t.open(TerminalProgram::Shell);
    s.wait_any();
    let pid = t.terminals.process(&tid).unwrap().pid();
    let out = std::process::Command::new("/bin/ps")
        .args(["-o", "args=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "/bin/sh -l");
    assert!(t.terminals.record(&tid).unwrap().permission_mode.is_none());
    t.terminals.close(&tid).unwrap();
    // No Claude was launched by any of them.
    assert!(t.launches().is_empty());
}

/* ---------- Persistence: additive, unknown keys kept ---------- */

fn terminals_file(data: &Path) -> PathBuf {
    data.join("terminals").join(format!("{PID}.json"))
}

#[test]
fn permission_mode_is_additive_on_the_terminal_record() {
    let rec = |extra: &str| {
        format!(
            r#"{{"id":"10000000-0000-4000-8000-00000000000{n}","projectID":"{PID}","title":"Claude Code","program":"claude","workspace":{{}},"claudeSessionID":"5a7f8192-b5ea-46dc-b276-1437447a5dd{n}","claudeSessionUsed":false,"createdAt":"2026-12-10T09:00:00Z","lastActivity":"2026-12-10T09:00:00Z"{extra}}}"#,
            n = if extra.is_empty() {
                1
            } else if extra.contains("plan") {
                2
            } else {
                3
            }
        )
    };
    let old = rec("");
    let with = rec(r#","permissionMode":"plan","futureKey":{"a":[1,2]}"#);
    let unknown = rec(r#","permissionMode":"auto""#);
    let text =
        format!(r#"{{"version":1,"projectID":"{PID}","terminals":[{old},{with},{unknown}]}}"#);
    let f: TerminalsFile = serde_json::from_str(&text).unwrap();
    assert_eq!(f.terminals[0].permission_mode, None);
    assert_eq!(f.terminals[1].permission_mode, Some(ChatMode::Plan));
    // An unknown mode is never passed on: it reads as absent.
    assert_eq!(f.terminals[2].permission_mode, None);
    let back: serde_json::Value = serde_json::to_value(&f).unwrap();
    assert!(back["terminals"][0].get("permissionMode").is_none());
    assert_eq!(back["terminals"][1]["permissionMode"], "plan");
    assert_eq!(back["terminals"][1]["futureKey"]["a"][1], 2);

    // Through the store: the file is read, a save keeps the unknown key and adds the mode.
    let t = env(AgentsJson::Missing);
    std::fs::create_dir_all(terminals_file(&t.data).parent().unwrap()).unwrap();
    std::fs::write(terminals_file(&t.data), &text).unwrap();
    let list = t.terminals.list(&t.project());
    assert_eq!(list.len(), 3);
    let id1 = "10000000-0000-4000-8000-000000000001";
    t.terminals
        .set_permission_mode(id1, ChatMode::Edit, false)
        .unwrap();
    let saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(terminals_file(&t.data)).unwrap()).unwrap();
    let by_id = |id: &str| {
        saved["terminals"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"].as_str().unwrap().eq_ignore_ascii_case(id))
            .cloned()
            .unwrap()
    };
    assert_eq!(by_id(id1)["permissionMode"], "edit");
    // Review fix (S1): the confirmation key is written only when given.
    assert!(by_id(id1).get("mainFolderWriteConfirmed").is_none());
    t.terminals
        .set_permission_mode(id1, ChatMode::Edit, true)
        .unwrap();
    let saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(terminals_file(&t.data)).unwrap()).unwrap();
    let confirmed = saved["terminals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"].as_str().unwrap().eq_ignore_ascii_case(id1))
        .unwrap()["mainFolderWriteConfirmed"]
        .clone();
    assert_eq!(confirmed, serde_json::Value::Bool(true));
    let id2 = "10000000-0000-4000-8000-000000000002";
    assert_eq!(by_id(id2)["permissionMode"], "plan");
    assert_eq!(by_id(id2)["futureKey"]["a"][0], 1);
    // The record with an unknown mode opens in the default, never in it.
    let id3 = "10000000-0000-4000-8000-000000000003";
    assert!(by_id(id3).get("futureKey").is_none());
    let screen = Screen::default();
    t.terminals
        .start(&t.project(), id3, 80, 24, true, screen.sink())
        .unwrap();
    screen.wait_count(PROMPT, 1);
    assert_eq!(single_mode(&t.last_launch()), "default");
    t.terminals.close(id3).unwrap();
}

/// T24 round 2 (M4): the terminal's rules come from the chat's source, so a bound chat's Bash grant
/// reaches its terminal as it reaches its turns (and nothing is pre-approved).
#[test]
fn a_chats_bash_grant_reaches_its_terminal_from_the_same_source() {
    use cortex_tauri_lib::chat::permissions::{BashAccess, ChatPermissions};
    use cortex_tauri_lib::terminal::store::terminal_tool_arguments;
    let rules = ChatPermissions {
        bash: BashAccess::Rules,
        bash_rules: vec!["Bash(git status:*)".into()],
        ..ChatPermissions::default()
    };
    let read = terminal_tool_arguments(ChatMode::ReadOnly, &rules, &[]);
    assert_eq!(
        arg_after(&read, "--tools").as_deref(),
        Some("Read,Glob,Grep,Bash")
    );
    assert_eq!(
        arg_after(&read, "--disallowedTools").as_deref(),
        Some("Edit Write MultiEdit NotebookEdit")
    );
    assert!(!read.iter().any(|a| a == "--allowedTools"), "{read:?}");
    let edit = terminal_tool_arguments(ChatMode::Edit, &ChatPermissions::default(), &[]);
    assert!(arg_after(&edit, "--disallowedTools")
        .unwrap()
        .contains("Edit(./.git/**)"));
    assert!(
        !edit.iter().any(|a| a == "--tools" || a == "--allowedTools"),
        "{edit:?}"
    );
}

/// T33: a terminal bound to a Full chat starts like a plain terminal `claude` (no mode, no tool
/// flags); once the area's confirmation is revoked it starts in Read.
#[test]
fn a_full_chats_terminal_forces_nothing_until_the_area_is_revoked() {
    let t = env(AgentsJson::DefaultMode("plan"));
    let chat = t.new_chat(ChatMode::Full);
    assert_eq!(t.conv(&chat).mode, ChatMode::Full);
    let screen = Screen::default();
    let info =
        t.ct.continue_in_terminal(&t.project(), &chat, 80, 24, true, screen.sink())
            .unwrap();
    screen.wait_count(PROMPT, 1);
    let args = t.last_launch();
    for flag in [
        "--permission-mode",
        "--tools",
        "--allowedTools",
        "--disallowedTools",
    ] {
        assert!(!args.iter().any(|a| a == flag), "{flag}: {args:?}");
    }
    assert!(arg_after(&args, "--session-id").is_some() || arg_after(&args, "--resume").is_some());
    let tid = info.terminal.id.clone();
    assert_eq!(
        t.terminals.record(&tid).unwrap().permission_mode,
        Some(ChatMode::Full)
    );
    t.ct.return_to_chat(&chat).unwrap();
    // T36 (supersedes T33's «never a terminal's own»): a plain terminal's menu picks Full too, with the area's
    // confirmation in the main folder (here already given: the Full chat had it).
    let (plain, _s) = t.open_claude();
    assert!(t
        .ct
        .set_terminal_mode(
            &t.project(),
            &plain,
            ChatMode::Full,
            false,
            80,
            24,
            Screen::default().sink()
        )
        .is_ok());
    t.terminals.close(&plain).unwrap();
    // Revoked while its terminal runs in Full: the chat turns Read at once (with its line), the
    // running Claude is stopped, and the terminal's next start is in Read.
    let screen = Screen::default();
    let info =
        t.ct.continue_in_terminal(&t.project(), &chat, 80, 24, true, screen.sink())
            .unwrap();
    screen.wait_count(PROMPT, 1);
    let tid = info.terminal.id.clone();
    assert!(t.terminals.is_running(&tid));
    let lowered = t.ct.revoke_full_mode(PID).unwrap();
    assert_eq!(lowered, vec![chat.to_uppercase()]);
    eventually("the Full terminal stops", || !t.terminals.is_running(&tid));
    let c = t.conv(&chat);
    assert_eq!(c.mode, ChatMode::ReadOnly);
    assert_eq!(
        c.messages
            .iter()
            .filter(|m| m.text.starts_with("Mode Full → Read:"))
            .count(),
        1
    );
    let screen = Screen::default();
    t.ct.continue_in_terminal(&t.project(), &chat, 80, 24, true, screen.sink())
        .unwrap();
    screen.wait_count(PROMPT, 1);
    assert_eq!(single_mode(&t.last_launch()), "default");
}

#[test]
fn a_half_written_launch_block_is_not_read() {
    let done = "-p\nuno\n--cwd--\n/tmp/a\n--fine--\n";
    for partial in ["", "--resume\n", "--resume\nx\n--cwd--\n/tmp/b\n--fi"] {
        let text = format!("{done}{partial}");
        let blocks: Vec<&str> = common::fake_log_blocks(&text).collect();
        assert_eq!(blocks, ["-p\nuno\n--cwd--\n/tmp/a\n"], "{partial:?}");
    }
    assert_eq!(common::fake_log_blocks("-p\nuno\n").count(), 0);
}
