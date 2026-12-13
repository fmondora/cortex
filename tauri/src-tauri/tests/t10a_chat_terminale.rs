//! T10a: a chat that becomes a terminal (same Claude session), cap on agent processes, busy folder.
//! All in /tmp with the FAKE Claude (`tests/fixtures/fake-claude`, interactive mode without `-p`),
//! fake HOME, shell `/bin/sh`. Never the real `claude`.
#![cfg(unix)]

mod common;

use common::{arg_after, fake_claude, Collector as ChatCollector};
use cortex_tauri_lib::agents::store::AgentsConfig;
use cortex_tauri_lib::agents::AgentStore;
use cortex_tauri_lib::chat::model::{ChatMode, ChatWorkspace, Conversation, Role};
use cortex_tauri_lib::chat::store::{ChatStore, CreateChatOpts, ProjectRef};
use cortex_tauri_lib::chat_terminal::ChatTerminals;
use cortex_tauri_lib::claude_session::{hooks, OwnerRegistry};
use cortex_tauri_lib::error::CortexError;
use cortex_tauri_lib::hub::{Focus, Hub};
use cortex_tauri_lib::lock::{EditLock, LockOwner};
use cortex_tauri_lib::pty::PtyOptions;
use cortex_tauri_lib::sessions::git::Git;
use cortex_tauri_lib::sessions::store::{SessionStore, SessionsConfig};
use cortex_tauri_lib::terminal::model::{StopReason, TerminalProgram, TerminalRecord};
use cortex_tauri_lib::terminal::store::{Sink, TerminalConfig, TerminalStore};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const PID: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
const WAIT: Duration = Duration::from_secs(15);
/// A settings «minute» in the tests: with 5 minutes (the minimum) the pause triggers after 1 s.
const MINUTE: Duration = Duration::from_millis(200);
const IDLE_MINUTES: u32 = 5;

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
                "in attesa di {needle} ×{n}; visto: {:?}",
                String::from_utf8_lossy(&g)
            );
            g = cv.wait_timeout(g, left).unwrap().0;
        }
    }
    fn wait(&self, needle: &str) {
        self.wait_count(needle, 1);
    }
}

const PROMPT: &str = "claude-finto pronto> ";

/* ---------- Ambiente ---------- */

struct T {
    dir: tempfile::TempDir,
    data: PathBuf,
    root: PathBuf,
    home: PathBuf,
    log: PathBuf,
    lock: Arc<EditLock>,
    hub: Arc<Hub>,
    owners: Arc<OwnerRegistry>,
    chats: Arc<ChatStore>,
    terminals: Arc<TerminalStore>,
    sessions: Arc<SessionStore>,
    ct: Arc<ChatTerminals>,
}

/// A fake agent that is not Claude (no hooks): stays silent and reads.
const FAKE_CODEX: &str = "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo \"0.0.1 (finto)\"; exit 0; fi\nprintf 'codex-finto> '\nwhile read line; do printf 'ok\\n'; done\n";

struct Opts {
    env: Vec<(&'static str, String)>,
    hooks: bool,
    idle_minutes: u32,
    max_live: u32,
    git: bool,
    chat_scenario: &'static str,
    resume_from_print: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
            env: vec![],
            hooks: true,
            idle_minutes: 0,
            max_live: 20,
            git: false,
            chat_scenario: "ok",
            resume_from_print: true,
        }
    }
}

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

fn env(o: Opts) -> T {
    let dir = common::tmp();
    let data = dir.path().join("dati");
    let root = dir.path().join("alfa");
    let bin = dir.path().join("bin");
    let home = dir.path().join("home");
    for d in [&data, &root, &bin, &home] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(root.join("README.md"), "# alfa\n").unwrap();
    if o.git {
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["add", "."]);
        git(
            &root,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "-q",
                "-m",
                "inizio",
            ],
        );
    }
    let codex = bin.join("codex");
    std::fs::write(&codex, FAKE_CODEX).unwrap();
    std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).unwrap();
    let log = dir.path().join("argv.log");
    let mut base: BTreeMap<String, String> = [
        ("HOME", home.to_str().unwrap().to_string()),
        ("PATH", format!("{}:/usr/bin:/bin", bin.display())),
        ("SHELL", "/bin/sh".into()),
        ("LANG", "en_US.UTF-8".into()),
        ("FAKE_CLAUDE_LOG", log.to_str().unwrap().to_string()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    for (k, v) in &o.env {
        base.insert(k.to_string(), v.clone());
    }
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
    let mut tc = TerminalConfig {
        base_env: Some(base),
        termination_interval: Duration::from_millis(300),
        pty: PtyOptions {
            silence: None,
            ..PtyOptions::default()
        },
        app_version: "0.0.0-test".into(),
        claude_grace: Duration::from_millis(300),
        idle_minute: MINUTE,
        limit_quiet: Duration::from_millis(400),
        ..TerminalConfig::default()
    };
    tc.compat.hooks = o.hooks;
    tc.compat.resume_from_print = o.resume_from_print;
    let terminals = TerminalStore::new(gate.clone(), Arc::clone(&agents), lock.clone(), tc);
    let mut s = terminals.settings();
    s.shell_path = "/bin/sh".into();
    s.agent_idle_minutes = o.idle_minutes;
    s.max_live_agents = o.max_live;
    terminals.update_settings(s).unwrap();
    let mut cc = common::config(o.chat_scenario, &log);
    cc.env.push(("HOME".into(), home.display().to_string()));
    let chats = ChatStore::new(gate.clone(), lock.clone(), cc);
    let hub = Hub::new(gate.clone());
    chats.set_hub(Arc::clone(&hub));
    terminals.set_hub(Arc::clone(&hub));
    let sessions = SessionStore::new(
        gate,
        agents,
        lock.clone(),
        SessionsConfig {
            git: Git::isolated(),
            ..SessionsConfig::default()
        },
    );
    let owners = OwnerRegistry::new();
    let ct = ChatTerminals::install(Arc::clone(&chats), &terminals, Arc::clone(&owners));
    T {
        dir,
        data,
        root,
        home,
        log,
        lock,
        hub,
        owners,
        chats,
        terminals,
        sessions,
        ct,
    }
}

fn eventually(what: &str, f: impl Fn() -> bool) {
    assert!(common::eventually(WAIT, f), "non è successo: {what}");
}

/// Does not happen for the whole of `d`.
fn never(d: Duration, f: impl Fn() -> bool) -> bool {
    let end = Instant::now() + d;
    while Instant::now() < end {
        if f() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    !f()
}

fn gone(pid: i32) -> bool {
    common::eventually(Duration::from_secs(5), || {
        // SAFETY: only an existence check of processes started by this test.
        unsafe { libc::kill(pid, 0) != 0 }
    })
}

impl T {
    fn project(&self) -> ProjectRef {
        ProjectRef {
            id: PID.into(),
            root_path: self.root.display().to_string(),
        }
    }

    fn real(&self, p: &Path) -> String {
        std::fs::canonicalize(p).unwrap().display().to_string()
    }

    /// The calls to the fake: (arguments, cwd).
    fn calls(&self) -> Vec<(Vec<String>, String)> {
        let text = std::fs::read_to_string(&self.log).unwrap_or_default();
        common::fake_log_blocks(&text)
            .filter(|b| !b.trim().is_empty())
            .map(|b| {
                let (args, cwd) = b.split_once("--cwd--\n").unwrap();
                (
                    args.lines().map(String::from).collect(),
                    cwd.trim_end().to_string(),
                )
            })
            .collect()
    }

    fn interactive_calls(&self) -> Vec<(Vec<String>, String)> {
        self.calls()
            .into_iter()
            .filter(|(a, _)| !a.iter().any(|x| x == "-p"))
            .collect()
    }

    fn print_calls(&self) -> Vec<(Vec<String>, String)> {
        self.calls()
            .into_iter()
            .filter(|(a, _)| a.iter().any(|x| x == "-p"))
            .collect()
    }

    fn new_chat(&self, mode: Option<ChatMode>, ws: Option<ChatWorkspace>) -> String {
        self.chats
            .create(
                &self.project(),
                CreateChatOpts {
                    mode,
                    workspace: ws,
                    ..Default::default()
                },
            )
            .unwrap()
            .id
    }

    fn turn(&self, chat: &str, text: &str) -> Arc<ChatCollector> {
        let c = ChatCollector::new();
        self.chats
            .send(&self.project(), chat, text, c.sink())
            .unwrap();
        c.wait_finished(WAIT);
        eventually("turno chiuso", || !self.chats.is_active(chat));
        c
    }

    fn conv(&self, chat: &str) -> Conversation {
        self.chats.open(PID, chat).unwrap()
    }

    fn continue_(&self, chat: &str) -> (String, Screen) {
        let screen = Screen::default();
        let info = self
            .ct
            .continue_in_terminal(&self.project(), chat, 80, 24, false, screen.sink())
            .unwrap();
        screen.wait(PROMPT);
        (info.terminal.id, screen)
    }

    /// A terminal in the project folder (`force`: several agents in the same folder).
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

    fn pid_of(&self, tid: &str) -> i32 {
        self.terminals.process(tid).expect("processo vivo").pid()
    }

    fn record(&self, tid: &str) -> TerminalRecord {
        self.terminals.record(tid).unwrap()
    }

    fn turns_lines(&self, tid: &str) -> usize {
        std::fs::read_to_string(hooks::turns_path(&self.data, tid))
            .map(|t| t.lines().count())
            .unwrap_or(0)
    }

    /// After the close: no owner, no lock, segment closed, process gone.
    fn assert_released(&self, chat: &str, tid: &str, pid: i32) {
        eventually("chat tornata", || self.chats.live_terminal(chat).is_none());
        assert!(gone(pid), "il processo {pid} è ancora vivo");
        assert!(self.owners.is_empty(), "proprietario rimasto");
        assert!(self.lock.holder(&self.root.display().to_string()).is_none());
        let c = self.conv(chat);
        assert!(!c.terminal_spans.is_empty());
        assert!(c.terminal_spans.iter().all(|s| s.ended_at.is_some()));
        assert!(!self.terminals.is_running(tid));
    }
}

/* ---------- Criterion 2: Continue in terminal ---------- */

#[test]
fn continue_in_terminal_resumes_the_chat_session() {
    let t = env(Opts::default());
    let chat = t.new_chat(None, None);
    t.turn(&chat, "ciao");
    let c = t.conv(&chat);
    assert!(c.session_started);
    let sid = c.claude_session_id.clone().unwrap();
    let (tid, _s) = t.continue_(&chat);
    let calls = t.interactive_calls();
    let (args, cwd) = calls.last().unwrap();
    assert_eq!(arg_after(args, "--resume").as_deref(), Some(sid.as_str()));
    assert_eq!(
        arg_after(args, "--permission-mode").as_deref(),
        Some("default")
    );
    assert!(args.iter().all(|a| a != "--allowedTools"), "{args:?}");
    assert!(arg_after(args, "--settings").is_some());
    assert_eq!(cwd, &t.real(&t.root));
    let r = t.record(&tid);
    assert_eq!(r.chat_id.as_deref(), Some(chat.as_str()));
    let c = t.conv(&chat);
    assert_eq!(c.terminal_spans.len(), 1);
    assert!(c.terminal_spans[0].ended_at.is_none());
    // The chat is taken by the terminal.
    let e = t
        .chats
        .send(&t.project(), &chat, "ancora", ChatCollector::new().sink())
        .unwrap_err();
    assert_eq!(e.kind(), "sessionBusy", "{e:?}");
    assert_eq!(
        t.chats.list(PID).chats[0].live_terminal_id.as_deref(),
        Some(tid.as_str())
    );
    assert_eq!(t.ct.owner(&sid).unwrap().kind, "terminal");
    t.ct.return_to_chat(&chat).unwrap();

    // Chat never started (Plan): `--session-id` with the chat's id.
    let created = t.new_chat(Some(ChatMode::Plan), None);
    let (tid2, _s2) = t.continue_(&created);
    let sid2 = t.conv(&created).claude_session_id.unwrap();
    let (args, _) = t.interactive_calls().last().cloned().unwrap();
    assert_eq!(
        arg_after(&args, "--session-id").as_deref(),
        Some(sid2.as_str())
    );
    assert!(arg_after(&args, "--resume").is_none());
    assert_eq!(
        arg_after(&args, "--permission-mode").as_deref(),
        Some("plan")
    );
    assert_eq!(
        t.record(&tid2).claude_session_id.as_deref(),
        Some(sid2.as_str())
    );
    t.ct.return_to_chat(&created).unwrap();
}

/// Step zero, point 3, with the fallback: an already started chat does not open in the terminal (and
/// no process starts); a never-started chat does, with `--session-id`.
#[test]
fn without_resume_from_print_the_started_chat_stays_in_chat() {
    let t = env(Opts {
        resume_from_print: false,
        ..Opts::default()
    });
    let chat = t.new_chat(None, None);
    t.turn(&chat, "ciao");
    let before = t.interactive_calls().len();
    let e =
        t.ct.continue_in_terminal(&t.project(), &chat, 80, 24, false, Screen::default().sink())
            .unwrap_err();
    assert_eq!(e.kind(), "notAvailable", "{e:?}");
    assert_eq!(t.interactive_calls().len(), before);
    assert!(t.chats.live_terminal(&chat).is_none());
    let created = t.new_chat(None, None);
    let (_tid, _s) = t.continue_(&created);
    let (args, _) = t.interactive_calls().last().cloned().unwrap();
    assert!(arg_after(&args, "--session-id").is_some());
    t.ct.return_to_chat(&created).unwrap();
}

/* ---------- Criterion 3: Back to chat (and exits on their own) ---------- */

#[test]
fn back_to_chat_frees_everything_and_the_next_turn_resumes() {
    let t = env(Opts::default());
    let chat = t.new_chat(None, None);
    t.turn(&chat, "ciao");
    let sid = t.conv(&chat).claude_session_id.unwrap();
    let (tid, s) = t.continue_(&chat);
    let pid = t.pid_of(&tid);
    t.terminals.write(&tid, b"una riga\r").unwrap();
    s.wait("eco: una riga");
    t.ct.return_to_chat(&chat).unwrap();
    t.assert_released(&chat, &tid, pid);
    assert_eq!(t.record(&tid).stop_reason, Some(StopReason::User));
    t.turn(&chat, "di nuovo");
    let (args, _) = t.print_calls().last().cloned().unwrap();
    assert_eq!(arg_after(&args, "--resume").as_deref(), Some(sid.as_str()));
}

fn exit_by_itself(how: &str) {
    let t = env(Opts::default());
    let chat = t.new_chat(None, None);
    t.turn(&chat, "ciao");
    let sid = t.conv(&chat).claude_session_id.unwrap();
    let (tid, s) = t.continue_(&chat);
    let pid = t.pid_of(&tid);
    t.terminals.write(&tid, b"prima\r").unwrap();
    s.wait("eco: prima");
    match how {
        "exit" => t.terminals.write(&tid, b"/exit\r").unwrap(),
        "crash" => t.terminals.write(&tid, b"/crash\r").unwrap(),
        _ => {
            // SAFETY: SIGKILL to the fake's process started by this test.
            unsafe { libc::kill(pid, libc::SIGKILL) };
        }
    }
    t.assert_released(&chat, &tid, pid);
    assert_eq!(t.record(&tid).stop_reason, Some(StopReason::Exited));
    t.turn(&chat, "dopo");
    let (args, _) = t.print_calls().last().cloned().unwrap();
    assert_eq!(
        arg_after(&args, "--resume").as_deref(),
        Some(sid.as_str()),
        "{how}"
    );
}

#[test]
fn back_to_chat_on_its_own_with_exit() {
    exit_by_itself("exit");
}

#[test]
fn back_to_chat_on_its_own_on_crash() {
    exit_by_itself("crash");
}

#[test]
fn back_to_chat_on_its_own_with_sigkill() {
    exit_by_itself("kill");
}

/* ---------- Criterion 4: never two processes on the same session ---------- */

#[test]
fn running_turn_and_live_terminal_exclude_each_other() {
    let t = env(Opts {
        chat_scenario: "slow",
        ..Opts::default()
    });
    let chat = t.new_chat(None, None);
    let c = ChatCollector::new();
    t.chats
        .send(&t.project(), &chat, "lungo", c.sink())
        .unwrap();
    let e =
        t.ct.continue_in_terminal(&t.project(), &chat, 80, 24, false, Screen::default().sink())
            .unwrap_err();
    assert_eq!(e.kind(), "sessionBusy");
    assert!(e.message().contains("A turn is running"), "{}", e.message());
    c.wait_finished(WAIT);
    eventually("turno chiuso", || {
        !t.chats.is_active(&chat) && t.owners.is_empty()
    });
    let (_tid, _s) = t.continue_(&chat);
    for r in [
        t.chats
            .send(&t.project(), &chat, "x", ChatCollector::new().sink())
            .map(|_| ()),
        t.chats
            .retry(&t.project(), &chat, ChatCollector::new().sink())
            .map(|_| ()),
        t.chats
            .restart_with_summary(&t.project(), &chat, ChatCollector::new().sink())
            .map(|_| ()),
    ] {
        assert!(matches!(r, Err(CortexError::SessionBusy(_))), "{r:?}");
    }
    t.ct.return_to_chat(&chat).unwrap();
}

/// Real concurrency: `send_chat` and `continue_in_terminal` start together (barrier) on the same
/// chat. The turn is slow (2 s): if both processes started, they would be alive together.
#[test]
fn real_concurrency_between_turn_and_terminal() {
    let t = Arc::new(env(Opts {
        chat_scenario: "slow",
        ..Opts::default()
    }));
    let mut won = (0, 0);
    for round in 0..6 {
        let chat = t.new_chat(None, None);
        let before = t.print_calls().len();
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let collector = ChatCollector::new();
        let (t1, b1, c1, ch1) = (
            Arc::clone(&t),
            Arc::clone(&barrier),
            Arc::clone(&collector),
            chat.clone(),
        );
        let a = std::thread::spawn(move || {
            b1.wait();
            t1.chats
                .send(&t1.project(), &ch1, "lungo", c1.sink())
                .is_ok()
        });
        let (t2, b2, ch2) = (Arc::clone(&t), Arc::clone(&barrier), chat.clone());
        let screen = Screen::default();
        let sink = screen.sink();
        let b = std::thread::spawn(move || {
            b2.wait();
            t2.ct
                .continue_in_terminal(&t2.project(), &ch2, 80, 24, false, sink)
                .map(|i| i.terminal.id)
                .ok()
        });
        let sent = a.join().unwrap();
        let terminal = b.join().unwrap();
        if sent {
            collector.wait_finished(WAIT);
        }
        let spawned = t.print_calls().len() > before;
        // If the terminal started, no `claude -p` was launched on that session.
        assert!(
            !(terminal.is_some() && spawned),
            "giro {round}: due processi sulla stessa sessione"
        );
        assert!(
            terminal.is_some() || spawned,
            "giro {round}: nessuno è partito"
        );
        if terminal.is_some() {
            won.1 += 1;
            screen.wait(PROMPT);
            t.ct.return_to_chat(&chat).unwrap();
        } else {
            won.0 += 1;
        }
        eventually("tutto chiuso", || {
            !t.chats.is_active(&chat) && t.owners.is_empty() && t.terminals.live_count() == 0
        });
    }
    eprintln!("vinti: turno {} · terminale {}", won.0, won.1);
}

/* ---------- Criterion 5: terminal opened from scratch ---------- */

#[test]
fn fresh_claude_terminal_becomes_a_chat_at_the_first_line() {
    let t = env(Opts::default());
    let (tid, s) = t.open(TerminalProgram::Claude);
    s.wait(PROMPT);
    assert!(t.chats.list(PID).chats.is_empty());
    let r = t.record(&tid);
    t.terminals.write(&tid, b"prima riga\r").unwrap();
    s.wait("eco: prima riga");
    eventually("chat creata", || !t.chats.list(PID).chats.is_empty());
    let list = t.chats.list(PID).chats;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].live_terminal_id.as_deref(), Some(tid.as_str()));
    assert_eq!(list[0].title, r.title);
    let c = t.conv(&list[0].id);
    assert_eq!(c.claude_session_id, r.claude_session_id);
    assert!(c.session_started);
    assert_eq!(c.terminal_spans.len(), 1);
    assert_eq!(t.record(&tid).chat_id.as_deref(), Some(list[0].id.as_str()));
    // Rinominabile come le altre.
    t.chats.rename(PID, &list[0].id, "Dal terminale").unwrap();
    // The fake writes the echo and then fires the Stop hook: back to the chat with the turn closed,
    // as whoever reads the answer does (otherwise the close arrives before the Stop line).
    eventually("2 righe degli hook", || t.turns_lines(&tid) >= 2);
    t.ct.return_to_chat(&list[0].id).unwrap();
    let c = t.conv(&list[0].id);
    assert_eq!(c.messages.iter().filter(|m| m.via.is_some()).count(), 2);
}

#[test]
fn a_continue_latest_record_creates_no_chat() {
    let t = env(Opts::default());
    // An old record, without a session id: `--continue`.
    let file = t.terminals.file_path(PID);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let id = "AAAAAAAA-0000-4000-8000-000000000001";
    std::fs::write(
        &file,
        format!(
            r#"{{
  "projectID" : "{PID}",
  "terminals" : [
    {{
      "claudeSessionUsed" : false,
      "createdAt" : "2026-12-01T09:00:00Z",
      "id" : "{id}",
      "lastActivity" : "2026-12-01T09:00:00Z",
      "program" : "claude",
      "projectID" : "{PID}",
      "title" : "Claude Code",
      "workspace" : {{

      }}
    }}
  ],
  "version" : 1
}}"#
        ),
    )
    .unwrap();
    t.terminals.ensure_loaded(PID);
    let s = Screen::default();
    t.terminals
        .start(&t.project(), id, 80, 24, false, s.sink())
        .unwrap();
    s.wait(PROMPT);
    let (args, _) = t.interactive_calls().last().cloned().unwrap();
    assert!(args.iter().any(|a| a == "--continue"), "{args:?}");
    t.terminals.write(id, b"riga\r").unwrap();
    s.wait("eco: riga");
    assert!(never(Duration::from_millis(500), || !t
        .chats
        .list(PID)
        .chats
        .is_empty()));
    t.terminals.close(id).unwrap();
}

/* ---------- Criterion 6: turns captured by the hooks ---------- */

#[test]
fn two_lines_in_the_terminal_become_two_pairs_in_the_chat() {
    let t = env(Opts::default());
    let chat = t.new_chat(None, None);
    t.turn(&chat, "ciao");
    let (tid, s) = t.continue_(&chat);
    // The hooks' files: only in <data>/hooks/ and <data>/terminal-turns/.
    let settings = hooks::settings_path(&t.data, &tid);
    assert!(settings.is_file());
    assert!(settings.starts_with(t.data.join("hooks")));
    let (args, _) = t.interactive_calls().last().cloned().unwrap();
    assert_eq!(
        arg_after(&args, "--settings").as_deref(),
        Some(settings.to_str().unwrap())
    );
    t.terminals.write(&tid, b"uno\r").unwrap();
    s.wait("eco: uno");
    t.terminals.write(&tid, b"due \"virgolette\"\r").unwrap();
    s.wait("eco: due");
    eventually("4 righe degli hook", || t.turns_lines(&tid) >= 4);
    assert!(hooks::turns_path(&t.data, &tid).starts_with(t.data.join("terminal-turns")));
    t.ct.return_to_chat(&chat).unwrap();
    let c = t.conv(&chat);
    let via: Vec<(Role, String)> = c
        .messages
        .iter()
        .filter(|m| m.via.as_deref() == Some("terminal"))
        .map(|m| (m.role, m.text.clone()))
        .collect();
    assert_eq!(
        via,
        vec![
            (Role::User, "uno".to_string()),
            (Role::Assistant, "eco: uno".to_string()),
            (Role::User, "due \"virgolette\"".to_string()),
            (Role::Assistant, "eco: due \"virgolette\"".to_string()),
        ]
    );
    // With the segment closed, the terminal's files do not stay.
    assert!(!settings.exists());
    assert!(!hooks::turns_path(&t.data, &tid).exists());
    // Nothing else written outside the data folder, apart from the fake's log.
    let mut outside = vec![];
    for e in std::fs::read_dir(t.dir.path()).unwrap() {
        let n = e.unwrap().file_name().to_string_lossy().into_owned();
        outside.push(n);
    }
    outside.sort();
    assert!(
        outside.iter().all(|n| [
            "alfa",
            "argv.log",
            "argv.log.settings",
            "bin",
            "dati",
            "home"
        ]
        .contains(&n.as_str())),
        "{outside:?}"
    );
}

#[test]
fn if_cortex_hook_fails_claude_goes_on_and_the_placeholder_stays() {
    let t = env(Opts::default());
    let chat = t.new_chat(None, None);
    t.turn(&chat, "ciao");
    let (tid, s) = t.continue_(&chat);
    // The hooks' script now exits with an error and writes nothing.
    let script = hooks::script_path(&t.data);
    std::fs::write(&script, "#!/bin/sh\nexit 1\n").unwrap();
    t.terminals.write(&tid, b"uno\r").unwrap();
    s.wait("eco: uno");
    t.terminals.write(&tid, b"due\r").unwrap();
    s.wait("eco: due");
    t.ct.return_to_chat(&chat).unwrap();
    let c = t.conv(&chat);
    assert_eq!(c.terminal_spans.len(), 1);
    assert!(c.terminal_spans[0].ended_at.is_some());
    assert!(c.messages.iter().all(|m| m.via.is_none()));
}

#[test]
fn cortex_hook_script_always_exits_zero() {
    let t = env(Opts::default());
    let script = hooks::ensure_script(&t.data).unwrap();
    for args in [
        vec![],
        vec!["stop".to_string()],
        vec![
            "stop".to_string(),
            "/nessuna/cartella/turni.jsonl".to_string(),
        ],
    ] {
        let mut child = Command::new(&script)
            .args(&args)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        child.stdin.take().unwrap().write_all(b"non json").unwrap();
        assert!(child.wait().unwrap().success(), "{args:?}");
    }
}

/* ---------- Criterio 7: formati ---------- */

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

const CHAT_ID: &str = "22222222-3333-4444-5555-666666666666";

/// A chat from the file: decoded, written by the archive, read back (bytes of the written file).
fn chat_round_trip(bytes: &[u8]) -> (Conversation, Vec<u8>) {
    use cortex_tauri_lib::chat::archive::{decode_chat, Archive, Decoded};
    let Decoded::Ok(c) = decode_chat(bytes, None, CHAT_ID) else {
        panic!("chat non decodificata")
    };
    let dir = common::tmp();
    let a = Archive::new(dir.path());
    a.write_chat(&c).unwrap();
    let written = std::fs::read(a.chat_path(&c.project_id, &c.id)).unwrap();
    let Decoded::Ok(again) = decode_chat(&written, None, CHAT_ID) else {
        panic!("chat riscritta non decodificata")
    };
    assert_eq!(again, c);
    (c, written)
}

#[test]
fn old_and_new_formats() {
    use cortex_tauri_lib::json_io::to_swift_json_unescaped;
    use cortex_tauri_lib::terminal::model::TerminalsFile;
    // Without the new keys (files written by Swift): read as before, rewritten identical.
    let old = fixture(&format!("swift/t2/terminals/{PID}.json"));
    let f: TerminalsFile = serde_json::from_slice(&old).unwrap();
    assert!(f
        .terminals
        .iter()
        .all(|r| r.chat_id.is_none() && r.stop_reason.is_none()));
    assert_eq!(to_swift_json_unescaped(&f).unwrap(), old);
    let old = fixture("swift/chat-finita.json");
    let (c, written) = chat_round_trip(&old);
    assert!(c.terminal_spans.is_empty());
    assert!(c.messages.iter().all(|m| m.via.is_none()));
    assert_eq!(written, old);
    // With the new keys: full round trip (identical for the terminals, stable for the chat).
    let new = fixture("t10a/terminals-new.json");
    let f: TerminalsFile = serde_json::from_slice(&new).unwrap();
    assert_eq!(f.terminals[0].stop_reason, Some(StopReason::Idle));
    assert_eq!(f.terminals[0].chat_id.as_deref(), Some(CHAT_ID));
    assert_eq!(to_swift_json_unescaped(&f).unwrap(), new);
    let (c, written) = chat_round_trip(&fixture("t10a/conversation-new.json"));
    assert_eq!(c.terminal_spans.len(), 2);
    assert!(c.terminal_spans[1].ended_at.is_none());
    assert_eq!(c.messages.iter().filter(|m| m.via.is_some()).count(), 2);
    let text = String::from_utf8(written).unwrap();
    assert!(text.contains("\"terminalSpans\" : [") && text.contains("\"via\" : \"terminal\""));
    // Swift style, with unknown keys (which Swift ignores, like us).
    let f: TerminalsFile =
        serde_json::from_slice(&fixture("t10a/terminals-swift-unknown.json")).unwrap();
    assert_eq!(f.terminals.len(), 1);
    assert_eq!(f.terminals[0].stop_reason, Some(StopReason::Limit));
    let (c, _) = chat_round_trip(&fixture("t10a/conversation-swift-unknown.json"));
    assert_eq!(c.terminal_spans.len(), 1);
    // Odd values in the new keys: ignored, not errors.
    let f: TerminalsFile =
        serde_json::from_slice(&fixture("t10a/terminals-bad-values.json")).unwrap();
    assert!(f.terminals[0].chat_id.is_none() && f.terminals[0].stop_reason.is_none());
}

/* ---------- Criterion 8: no reads of ~/.claude/projects ---------- */

/// Fake HOME with a planted `.claude/projects/`: the transcript is a FIFO. Whoever opened it for
/// reading would block (and the test would time out); at the end nobody keeps it open.
#[test]
fn no_reads_of_claude_projects() {
    let t = env(Opts::default());
    let chat = t.new_chat(None, None);
    t.turn(&chat, "ciao");
    let sid = t.conv(&chat).claude_session_id.unwrap();
    let dir = t.home.join(".claude/projects/-tmp-alfa");
    std::fs::create_dir_all(&dir).unwrap();
    let fifo = dir.join(format!("{sid}.jsonl"));
    let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
    // SAFETY: creates a FIFO in a temporary folder of the test.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o644) }, 0);
    std::fs::write(dir.join("segreto.jsonl"), "SEGRETO-DEL-TRANSCRIPT\n").unwrap();
    let t = Arc::new(t);
    let t2 = Arc::clone(&t);
    let chat2 = chat.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (tid, s) = t2.continue_(&chat2);
        t2.terminals.write(&tid, b"riga\r").unwrap();
        s.wait("eco: riga");
        t2.ct.return_to_chat(&chat2).unwrap();
        t2.turn(&chat2, "dopo");
        let _ = tx.send(());
    });
    rx.recv_timeout(Duration::from_secs(40))
        .expect("bloccato: qualcuno ha aperto il transcript in ~/.claude/projects");
    // No reader on the FIFO: opening it for writing without blocking gives ENXIO.
    // SAFETY: open/close of a FIFO of the test.
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_WRONLY | libc::O_NONBLOCK) };
    assert!(fd < 0, "la FIFO del transcript ha un lettore");
    let json = serde_json::to_string(&t.conv(&chat)).unwrap();
    assert!(!json.contains("SEGRETO"));
}

/* ---------- Criterion 9: pause for inactivity ---------- */

#[test]
fn claude_with_hooks_pauses_after_stop_and_reopen_resumes() {
    let t = env(Opts {
        idle_minutes: IDLE_MINUTES,
        ..Opts::default()
    });
    let paused = Arc::new(Mutex::new(vec![]));
    let p2 = Arc::clone(&paused);
    t.terminals
        .set_on_paused(Arc::new(move |n| p2.lock().unwrap().push(n.clone())));
    let chat = t.new_chat(None, None);
    t.turn(&chat, "ciao");
    let sid = t.conv(&chat).claude_session_id.unwrap();
    let (tid, s) = t.continue_(&chat);
    t.terminals.write(&tid, b"riga\r").unwrap();
    s.wait("eco: riga");
    let after_stop = Instant::now();
    eventually("in pausa", || {
        t.record(&tid).stop_reason == Some(StopReason::Idle)
    });
    assert!(
        after_stop.elapsed() >= Duration::from_millis(700),
        "troppo presto"
    );
    assert!(!t.terminals.is_running(&tid));
    eventually("avviso di pausa", || !paused.lock().unwrap().is_empty());
    assert_eq!(paused.lock().unwrap()[0].reason, StopReason::Idle);
    // The chat is free again, the segment is closed.
    eventually("chat libera", || t.chats.live_terminal(&chat).is_none());
    // Reopen: `--resume` and a new segment.
    let s2 = Screen::default();
    t.terminals
        .reopen(&t.project(), &tid, 80, 24, false, s2.sink())
        .unwrap();
    s2.wait(PROMPT);
    let (args, _) = t.interactive_calls().last().cloned().unwrap();
    assert_eq!(arg_after(&args, "--resume").as_deref(), Some(sid.as_str()));
    assert_eq!(t.record(&tid).stop_reason, None);
    assert_eq!(t.conv(&chat).terminal_spans.len(), 2);
    t.ct.return_to_chat(&chat).unwrap();
}

#[test]
fn claude_working_silently_is_not_paused() {
    let t = env(Opts {
        idle_minutes: IDLE_MINUTES,
        env: vec![("FAKE_CLAUDE_WORK_MS", "3000".into())],
        ..Opts::default()
    });
    let (tid, s) = t.open(TerminalProgram::Claude);
    s.wait(PROMPT);
    t.terminals.write(&tid, b"lavora\r").unwrap();
    eventually("UserPromptSubmit", || t.turns_lines(&tid) >= 1);
    // Works 3 s silently: with N = 1 s it must not pause.
    assert!(never(Duration::from_millis(2_500), || !t
        .terminals
        .is_running(&tid)));
    s.wait("eco: lavora");
    // Finished (Stop): now yes.
    eventually("in pausa dopo Stop", || {
        t.record(&tid).stop_reason == Some(StopReason::Idle)
    });
}

#[test]
fn silent_agent_without_hooks_is_paused() {
    let t = env(Opts {
        idle_minutes: IDLE_MINUTES,
        ..Opts::default()
    });
    let (tid, s) = t.open(TerminalProgram::Codex);
    s.wait("codex-finto> ");
    eventually("in pausa", || {
        t.record(&tid).stop_reason == Some(StopReason::Idle)
    });
    // Claude with hooks off too (step zero failed): pause on silence.
    let t = env(Opts {
        idle_minutes: IDLE_MINUTES,
        hooks: false,
        ..Opts::default()
    });
    let (tid, s) = t.open(TerminalProgram::Claude);
    s.wait(PROMPT);
    let (args, _) = t.interactive_calls().last().cloned().unwrap();
    // T10b: the `--settings` file may be there for Claude's theme, but without hooks.
    if let Some(file) = arg_after(&args, "--settings") {
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        assert!(v.get("hooks").is_none(), "{v}");
    }
    eventually("in pausa", || {
        t.record(&tid).stop_reason == Some(StopReason::Idle)
    });
}

#[test]
fn never_paused_shell_spinner_and_visible() {
    // Shell silenziosa.
    let t = env(Opts {
        idle_minutes: IDLE_MINUTES,
        ..Opts::default()
    });
    let (shell, _s) = t.open(TerminalProgram::Shell);
    // Agent visible in a focused window.
    let (visible, s) = t.open(TerminalProgram::Codex);
    s.wait("codex-finto> ");
    t.hub.set_focus(Focus {
        terminal_id: Some(visible.clone()),
        chat_id: None,
    });
    t.terminals.wake_idle();
    assert!(never(Duration::from_millis(2_500), || {
        !t.terminals.is_running(&shell) || !t.terminals.is_running(&visible)
    }));
    // Focus removed, it pauses.
    t.hub.set_focus(Focus::default());
    t.terminals.wake_idle();
    eventually("in pausa senza fuoco", || {
        t.record(&visible).stop_reason == Some(StopReason::Idle)
    });
    assert!(t.terminals.is_running(&shell));
    t.terminals.close(&shell).unwrap();

    // Agent with the spinner (continuous output).
    let t = env(Opts {
        idle_minutes: IDLE_MINUTES,
        env: vec![("FAKE_CLAUDE_SPINNER", "1".into())],
        ..Opts::default()
    });
    let (spin, s) = t.open(TerminalProgram::Claude);
    s.wait(PROMPT);
    assert!(never(Duration::from_millis(2_500), || !t
        .terminals
        .is_running(&spin)));
    t.terminals.close(&spin).unwrap();

    // «never»: no pause even for a silent agent.
    let t = env(Opts {
        idle_minutes: 0,
        ..Opts::default()
    });
    let (quiet, s) = t.open(TerminalProgram::Codex);
    s.wait("codex-finto> ");
    assert!(never(Duration::from_millis(2_000), || !t
        .terminals
        .is_running(&quiet)));
    t.terminals.close(&quiet).unwrap();
}

#[test]
fn permission_prompt_creates_an_attention_that_stays_when_paused() {
    use cortex_tauri_lib::attentions::SourceType;
    let t = env(Opts {
        idle_minutes: IDLE_MINUTES,
        ..Opts::default()
    });
    let (tid, s) = t.open(TerminalProgram::Claude);
    s.wait(PROMPT);
    t.terminals.write(&tid, b"/permesso\r").unwrap();
    s.wait("Permesso? (finto)");
    eventually("Attenzione del permesso", || {
        t.hub
            .attentions
            .open_for(SourceType::Terminal, &tid)
            .is_some_and(|a| a.title.contains("permission"))
    });
    // The count starts from the permission: paused, and the Attention stays with the pause text.
    eventually("in pausa", || {
        t.record(&tid).stop_reason == Some(StopReason::Idle)
    });
    let a = t
        .hub
        .attentions
        .open_for(SourceType::Terminal, &tid)
        .expect("l'Attenzione resta");
    assert!(a.title.contains("paused"), "{}", a.title);
    assert!(a.detail.contains("Paused while it was waiting for you"));
    assert!(a.detail.contains("permission"));
}

/* ---------- Criterio 10: tetto ---------- */

#[test]
fn cap_pauses_the_idlest() {
    let t = env(Opts {
        max_live: 2,
        ..Opts::default()
    });
    let (a, sa) = t.open(TerminalProgram::Claude);
    sa.wait(PROMPT);
    std::thread::sleep(Duration::from_millis(150));
    let (b, sb) = t.open(TerminalProgram::Codex);
    sb.wait("codex-finto> ");
    std::thread::sleep(Duration::from_millis(600));
    // A shell does not count.
    let (_sh, _ss) = t.open(TerminalProgram::Shell);
    let (c, sc) = t.open(TerminalProgram::Claude);
    sc.wait(PROMPT);
    eventually("il più fermo in pausa", || {
        t.record(&a).stop_reason == Some(StopReason::Limit)
    });
    assert!(t.terminals.is_running(&b));
    assert!(t.terminals.is_running(&c));
    assert_eq!(t.terminals.live_agents(), 2);
}

#[test]
fn cap_with_working_agents_refuses_and_closes_nothing() {
    let t = env(Opts {
        max_live: 2,
        env: vec![("FAKE_CLAUDE_SPINNER", "1".into())],
        ..Opts::default()
    });
    let (a, sa) = t.open(TerminalProgram::Claude);
    let (b, sb) = t.open(TerminalProgram::Claude);
    sa.wait(PROMPT);
    sb.wait(PROMPT);
    std::thread::sleep(Duration::from_millis(600));
    let e = t
        .terminals
        .open(
            &t.project(),
            TerminalProgram::Claude,
            ChatWorkspace::default(),
            80,
            24,
            true,
            Screen::default().sink(),
        )
        .unwrap_err();
    assert_eq!(e.kind(), "agentLimit", "{e:?}");
    assert!(e.message().contains("Claude Code"), "{}", e.message());
    assert!(never(Duration::from_millis(800), || {
        !t.terminals.is_running(&a) || !t.terminals.is_running(&b)
    }));
    // No orphan record of the third.
    assert_eq!(t.terminals.records(PID).len(), 2);
}

/* ---------- Criterion 11: busy folder ---------- */

#[test]
fn busy_folder_terminal_new_session_or_start_anyway() {
    let t = env(Opts {
        git: true,
        ..Opts::default()
    });
    let root = t.root.display().to_string();
    let _held = t
        .lock
        .acquire(&root, LockOwner::chat("CHAT-1", "Altra chat"))
        .unwrap();
    // Without confirmation: conflict (the UI proposes the new Session first).
    let e = t
        .terminals
        .open(
            &t.project(),
            TerminalProgram::Claude,
            ChatWorkspace::default(),
            80,
            24,
            false,
            Screen::default().sink(),
        )
        .unwrap_err();
    assert_eq!(e.kind(), "conflict");
    assert!(e.message().contains("Altra chat"), "{}", e.message());
    // «Open in a new Session».
    let v = t
        .sessions
        .create_workspace_session(PID, "alfa", &root, "Claude Code")
        .unwrap();
    assert!(v.session.branch.starts_with("cortex/"));
    assert!(!git(&t.root, &["branch", "--list", &v.session.branch]).is_empty());
    assert!(v.session.agent.is_none());
    let ws = ChatWorkspace {
        session_id: Some(v.session.id.clone()),
        path: Some(v.session.worktree_path.clone()),
        title: Some(v.session.title.clone()),
    };
    let s = Screen::default();
    let info = t
        .terminals
        .open(
            &t.project(),
            TerminalProgram::Claude,
            ws,
            80,
            24,
            false,
            s.sink(),
        )
        .unwrap();
    s.wait(PROMPT);
    let (_, cwd) = t.interactive_calls().last().cloned().unwrap();
    assert_eq!(cwd, t.real(Path::new(&v.session.worktree_path)));
    assert_eq!(
        t.lock.holder(&v.session.worktree_path).map(|o| o.id),
        Some(info.terminal.id.clone())
    );
    // «Start anyway»: today's force, in the project folder and without a lock.
    let s2 = Screen::default();
    t.terminals
        .open(
            &t.project(),
            TerminalProgram::Codex,
            ChatWorkspace::default(),
            80,
            24,
            true,
            s2.sink(),
        )
        .unwrap();
    s2.wait("codex-finto> ");
    assert_eq!(t.lock.holder(&root).map(|o| o.id), Some("CHAT-1".into()));
}

#[test]
fn dirty_folder_and_project_without_git() {
    let t = env(Opts {
        git: true,
        ..Opts::default()
    });
    let root = t.root.display().to_string();
    assert_eq!(t.sessions.dirty_files(&root), Some(0));
    std::fs::write(t.root.join("README.md"), "# cambiato\n").unwrap();
    std::fs::write(t.root.join("nuovo.txt"), "x\n").unwrap();
    std::fs::write(t.root.join("altro.txt"), "y\n").unwrap();
    assert_eq!(t.sessions.dirty_files(&root), Some(3));
    let t = env(Opts::default());
    let root = t.root.display().to_string();
    assert_eq!(t.sessions.dirty_files(&root), None);
    assert!(t
        .sessions
        .create_workspace_session(PID, "alfa", &root, "Prova")
        .is_err());
}

#[test]
fn edit_chat_with_busy_folder() {
    let t = env(Opts {
        git: true,
        ..Opts::default()
    });
    let root = t.root.display().to_string();
    let held = t
        .lock
        .acquire(&root, LockOwner::terminal("TERM-1", "Claude Code"))
        .unwrap();
    // «This turn read only»: as in T1, the lock really holds.
    let main = t.new_chat(Some(ChatMode::Edit), None);
    t.chats.set_mode(PID, &main, ChatMode::Edit, true).unwrap();
    t.turn(&main, "scrivi");
    let (args, _) = t.print_calls().last().cloned().unwrap();
    assert_eq!(
        arg_after(&args, "--permission-mode").as_deref(),
        Some("default")
    );
    // «Use a new Session» for a never-started chat: it just changes folder, stays in Edit.
    let fresh = t.new_chat(None, None);
    t.chats.set_mode(PID, &fresh, ChatMode::Edit, true).unwrap();
    let v = t
        .sessions
        .create_workspace_session(PID, "alfa", &root, "Nuova chat")
        .unwrap();
    let ws = ChatWorkspace {
        session_id: Some(v.session.id.clone()),
        path: Some(v.session.worktree_path.clone()),
        title: Some(v.session.title.clone()),
    };
    let moved = t.chats.move_to_session(PID, &fresh, ws, false).unwrap();
    assert_eq!(moved.id, fresh);
    t.turn(&fresh, "scrivi qui");
    let (args, cwd) = t.print_calls().last().cloned().unwrap();
    assert_eq!(cwd, t.real(Path::new(&v.session.worktree_path)));
    assert_eq!(
        arg_after(&args, "--permission-mode").as_deref(),
        Some("acceptEdits")
    );
    drop(held);
}

#[test]
fn started_chat_moves_to_the_session_according_to_step_zero() {
    let t = env(Opts {
        git: true,
        ..Opts::default()
    });
    let root = t.root.display().to_string();
    let chat = t.new_chat(None, None);
    t.turn(&chat, "ciao");
    let before = t.conv(&chat);
    let old_sid = before.claude_session_id.clone().unwrap();
    let session_ws = |title: &str| {
        let v = t
            .sessions
            .create_workspace_session(PID, "alfa", &root, title)
            .unwrap();
        ChatWorkspace {
            session_id: Some(v.session.id.clone()),
            path: Some(v.session.worktree_path.clone()),
            title: Some(v.session.title.clone()),
        }
    };
    // Fallback (resume from another folder not verified): new chat with the summary.
    let ws = session_ws("Ciao");
    let copy = t
        .chats
        .move_to_session(PID, &chat, ws.clone(), false)
        .unwrap();
    assert_ne!(copy.id, chat);
    let after = t.conv(&chat);
    assert_eq!(
        after.messages, before.messages,
        "la vecchia chat resta com'era"
    );
    assert_eq!(after.workspace, before.workspace);
    t.turn(&copy.id, "continua");
    let (args, cwd) = t.print_calls().last().cloned().unwrap();
    let new_sid = arg_after(&args, "--session-id").expect("sessione nuova");
    assert_ne!(new_sid, old_sid);
    assert!(arg_after(&args, "--resume").is_none());
    assert_eq!(cwd, t.real(Path::new(ws.path.as_deref().unwrap())));
    assert!(
        args.iter()
            .any(|a| a.contains("[Context resumed by Cortex]")),
        "{args:?}"
    );
    // With point 4 verified: the same chat moves to the Session and resumes.
    let ws2 = session_ws("Ciao due");
    let same = t
        .chats
        .move_to_session(PID, &chat, ws2.clone(), true)
        .unwrap();
    assert_eq!(same.id, chat);
    t.turn(&chat, "riprendi");
    let (args, cwd) = t.print_calls().last().cloned().unwrap();
    assert_eq!(
        arg_after(&args, "--resume").as_deref(),
        Some(old_sid.as_str())
    );
    assert_eq!(cwd, t.real(Path::new(ws2.path.as_deref().unwrap())));
}

/* ---------- T14: review fixes ---------- */

fn t14_files_named(dir: &Path, name: &str, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            t14_files_named(&p, name, out);
        } else if p.file_name().is_some_and(|n| n == name) {
            out.push(p);
        }
    }
}

/// T14 (R-2): a workspace sent by the webview with a forged path gets the Session's worktree: Edit
/// without confirmation and the turn both happen in the worktree, never in the claimed folder.
#[test]
fn t14_forged_workspace_path_is_replaced_by_the_sessions_worktree() {
    let t = env(Opts {
        git: true,
        ..Opts::default()
    });
    let root = t.root.display().to_string();
    let v = t
        .sessions
        .create_workspace_session(PID, "alfa", &root, "Lavoro")
        .unwrap();
    let forged = ChatWorkspace {
        session_id: Some(v.session.id.clone()),
        path: Some(root.clone()),
        title: Some("Lavoro".into()),
    };
    let chat = t.new_chat(None, None);
    t.chats.set_workspace(PID, &chat, forged.clone()).unwrap();
    assert_eq!(
        t.conv(&chat).workspace.path.as_deref(),
        Some(v.session.worktree_path.as_str())
    );
    t.chats.set_mode(PID, &chat, ChatMode::Edit, false).unwrap();
    t.turn(&chat, "scrivi");
    let (_, cwd) = t.print_calls().last().cloned().unwrap();
    assert_eq!(cwd, t.real(Path::new(&v.session.worktree_path)));
    // The same at creation.
    let created = t.new_chat(None, Some(forged.clone()));
    assert_eq!(
        t.conv(&created).workspace.path.as_deref(),
        Some(v.session.worktree_path.as_str())
    );
    // A terminal opened with the forged workspace starts in the worktree.
    let info = t
        .terminals
        .open(
            &t.project(),
            TerminalProgram::Shell,
            forged,
            80,
            24,
            false,
            Screen::default().sink(),
        )
        .unwrap();
    assert_eq!(
        info.terminal.workspace.path.as_deref(),
        Some(v.session.worktree_path.as_str())
    );
    assert_eq!(info.working_path, v.session.worktree_path);
    // A Session of another project is refused.
    let other = ChatWorkspace {
        session_id: Some(v.session.id.clone()),
        path: Some(v.session.worktree_path.clone()),
        title: None,
    };
    let e = cortex_tauri_lib::sessions::resolve_workspace(
        &t.data,
        "11111111-2222-3333-4444-555555555555",
        &other,
    )
    .unwrap_err();
    assert!(e.contains("another area"), "{e}");
}

/// T14 (R-2): a chat file whose worktree path does not match its Session (edited by hand, a bug) is
/// a lost worktree: no Edit without the main-folder confirmation, no sending, and bots treat it as
/// writing in the main folder.
#[test]
fn t14_chat_file_with_a_forged_worktree_path_is_not_trusted() {
    let t = env(Opts {
        git: true,
        ..Opts::default()
    });
    let root = t.root.display().to_string();
    let v = t
        .sessions
        .create_workspace_session(PID, "alfa", &root, "Lavoro")
        .unwrap();
    let ws = ChatWorkspace {
        session_id: Some(v.session.id.clone()),
        path: Some(v.session.worktree_path.clone()),
        title: Some(v.session.title.clone()),
    };
    let chat = t.new_chat(None, Some(ws));
    let mut files = vec![];
    t14_files_named(&t.data, &format!("{chat}.json"), &mut files);
    assert_eq!(files.len(), 1, "{files:?}");
    let text = std::fs::read_to_string(&files[0]).unwrap();
    let escaped = |p: &str| p.replace('/', "\\/");
    let wt = &v.session.worktree_path;
    let edited = if text.contains(&escaped(wt)) {
        text.replace(&escaped(wt), &escaped(&root))
    } else {
        text.replace(wt.as_str(), &root)
    };
    assert_ne!(edited, text, "path not found in the chat file");
    std::fs::write(&files[0], edited).unwrap();
    // Cortex restarts.
    let gate = common::isolated_gate(&t.data);
    let chats = ChatStore::new(gate, EditLock::new(), common::config("ok", &t.log));
    let c = chats.open(PID, &chat).unwrap();
    assert!(c.workspace_lost, "a forged worktree was trusted");
    let e = chats
        .set_mode(PID, &chat, ChatMode::Edit, false)
        .unwrap_err();
    assert_eq!(e.kind(), "conflict");
    let e = chats
        .send(&t.project(), &chat, "scrivi", ChatCollector::new().sink())
        .unwrap_err();
    assert_eq!(e.kind(), "conflict");
    // Edit only with the explicit confirmation; then bots treat it as writing in the main folder.
    chats.set_mode(PID, &chat, ChatMode::Edit, true).unwrap();
    assert!(cortex_tauri_lib::bot_host::chat_writes_main(
        &chats.open(PID, &chat).unwrap()
    ));
}

/// T14 (R-3): an Edit chat in a worktree gets Edit and Write only inside its folder (never a bare
/// grant) and never on `.git`; in the main folder they stay as in Swift.
#[test]
fn t14_edit_chat_in_a_worktree_is_confined_to_the_worktree() {
    let t = env(Opts {
        git: true,
        ..Opts::default()
    });
    let root = t.root.display().to_string();
    let v = t
        .sessions
        .create_workspace_session(PID, "alfa", &root, "Lavoro")
        .unwrap();
    let ws = ChatWorkspace {
        session_id: Some(v.session.id.clone()),
        path: Some(v.session.worktree_path.clone()),
        title: Some(v.session.title.clone()),
    };
    let chat = t.new_chat(Some(ChatMode::Edit), Some(ws));
    t.chats.set_mode(PID, &chat, ChatMode::Edit, false).unwrap();
    t.turn(&chat, "scrivi");
    let (args, _) = t.print_calls().last().cloned().unwrap();
    let allowed = arg_after(&args, "--allowedTools").unwrap();
    let rules: Vec<&str> = allowed.split(' ').collect();
    assert!(
        !rules.contains(&"Edit") && !rules.contains(&"Write"),
        "bare grant: {allowed}"
    );
    assert!(
        rules.contains(&"Edit(./**)") && rules.contains(&"Write(./**)"),
        "{allowed}"
    );
    let denied = arg_after(&args, "--disallowedTools").unwrap();
    for r in [
        "Edit(./.git)",
        "Edit(./.git/**)",
        "Write(./.git)",
        "Write(./.git/**)",
    ] {
        assert!(
            denied.split(' ').any(|x| x == r),
            "{r} not denied: {denied}"
        );
    }
    assert_eq!(
        arg_after(&args, "--tools").as_deref(),
        Some("Read,Glob,Grep,Edit,Write")
    );
    // Main folder, Edit confirmed: unchanged (Swift parity).
    let main = t.new_chat(None, None);
    t.chats.set_mode(PID, &main, ChatMode::Edit, true).unwrap();
    t.turn(&main, "scrivi");
    let (args, _) = t.print_calls().last().cloned().unwrap();
    assert_eq!(
        arg_after(&args, "--allowedTools").as_deref(),
        Some("Read Glob Grep Edit Write")
    );
}
