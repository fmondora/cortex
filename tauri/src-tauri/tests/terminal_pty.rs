//! T2 criterion 1 (second part): PTY with `/bin/sh` in /tmp (echo, resize, 4-byte UTF-8 split
//! between two reads, close without orphan children, ⇧Enter) and the terminals' life cycle (agent
//! locks, conflict, Reopen with `--resume`, persistence). Shell always `/bin/sh` with a temporary
//! HOME; the «agent» is a fake script in /tmp, never the real `claude`.
#![cfg(unix)]

mod common;

use cortex_tauri_lib::agents::store::AgentsConfig;
use cortex_tauri_lib::agents::AgentStore;
use cortex_tauri_lib::chat::model::ChatWorkspace;
use cortex_tauri_lib::chat::store::ProjectRef;
use cortex_tauri_lib::lock::{EditLock, LockOwner};
use cortex_tauri_lib::platform::process as process_group;
use cortex_tauri_lib::pty::{PtyEvent, PtyOptions, PtyProcess};
use cortex_tauri_lib::terminal::command::TerminalCommand;
use cortex_tauri_lib::terminal::model::TerminalProgram;
use cortex_tauri_lib::terminal::store::{Sink, TerminalConfig, TerminalStatus, TerminalStore};
use cortex_tauri_lib::terminal::SHIFT_ENTER;
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const PID: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
const WAIT: Duration = Duration::from_secs(10);

/* ---------- Collecting the events ---------- */

#[derive(Default)]
struct Seen {
    data: Vec<u8>,
    chunks: Vec<Vec<u8>>,
    exited: Option<(Option<i32>, bool)>,
    bells: usize,
}

#[derive(Clone, Default)]
struct Collector(Arc<(Mutex<Seen>, Condvar)>);

impl Collector {
    fn on_event(&self) -> cortex_tauri_lib::pty::OnEvent {
        let c = self.clone();
        Arc::new(move |e| {
            let (m, cv) = &*c.0;
            let mut s = m.lock().unwrap();
            match e {
                PtyEvent::Data(b) => {
                    s.data.extend_from_slice(&b);
                    s.chunks.push(b);
                }
                PtyEvent::Exited { code, signal } => s.exited = Some((code, signal)),
                PtyEvent::Bell => s.bells += 1,
                PtyEvent::Silence => {}
            }
            cv.notify_all();
        })
    }
    fn sink(&self) -> Sink {
        let c = self.clone();
        Arc::new(move |b| {
            let (m, cv) = &*c.0;
            m.lock().unwrap().data.extend_from_slice(&b);
            cv.notify_all();
        })
    }
    fn wait<F: Fn(&Seen) -> bool>(&self, what: &str, f: F) {
        let (m, cv) = &*self.0;
        let deadline = Instant::now() + WAIT;
        let mut s = m.lock().unwrap();
        while !f(&s) {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(
                !left.is_zero(),
                "in attesa di {what}; visto: {:?}",
                String::from_utf8_lossy(&s.data)
            );
            s = cv.wait_timeout(s, left).unwrap().0;
        }
    }
    fn wait_text(&self, needle: &str) {
        self.wait(needle, |s| {
            String::from_utf8_lossy(&s.data).contains(needle)
        });
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0 .0.lock().unwrap().data).into_owned()
    }
}

fn sh(dir: &Path, args: &[&str]) -> TerminalCommand {
    let env: BTreeMap<String, String> = [
        ("HOME", dir.to_str().unwrap()),
        ("PATH", "/usr/bin:/bin"),
        ("TERM", "xterm-256color"),
        ("LANG", "en_US.UTF-8"),
        ("PS1", "$ "),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let mut program = vec!["/bin/sh".to_string()];
    program.extend(args.iter().map(|a| a.to_string()));
    TerminalCommand {
        executable: "/bin/sh".into(),
        arguments: args.iter().map(|a| a.to_string()).collect(),
        environment: env,
        working_directory: dir.to_str().unwrap().into(),
        program,
    }
}

fn opts() -> PtyOptions {
    PtyOptions {
        silence: None,
        ..PtyOptions::default()
    }
}

fn gone(pid: i32) -> bool {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        // SAFETY: only an existence check of processes started by this test.
        if unsafe { libc::kill(pid, 0) } != 0 {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/* ---------- PTY ---------- */

#[test]
fn pty_echo_and_exit() {
    let dir = common::tmp();
    let c = Collector::default();
    let p = PtyProcess::spawn(&sh(dir.path(), &["-i"]), 80, 24, opts(), c.on_event()).unwrap();
    p.write(b"echo cortex-$((40+2))\n");
    c.wait_text("cortex-42");
    p.write(b"exit 3\n");
    c.wait("uscita", |s| s.exited.is_some());
    assert_eq!(c.0 .0.lock().unwrap().exited, Some((Some(3), false)));
    assert!(p.has_exited());
}

#[test]
fn pty_initial_size_and_resize() {
    let dir = common::tmp();
    let c = Collector::default();
    let p = PtyProcess::spawn(
        &sh(dir.path(), &["-c", "stty size; read x; stty size"]),
        101,
        33,
        opts(),
        c.on_event(),
    )
    .unwrap();
    // The real grid is there before the program starts.
    c.wait_text("33 101");
    p.resize(120, 40).unwrap();
    assert_eq!(p.size(), Some((120, 40)));
    p.write(b"\n");
    c.wait_text("40 120");
    c.wait("uscita", |s| s.exited.is_some());
}

#[test]
fn pty_4_byte_character_split_between_two_reads() {
    let dir = common::tmp();
    let c = Collector::default();
    // 😀 = F0 9F 98 80: two bytes, a pause longer than the coalescing, the other two.
    let script = r"printf '\360\237'; sleep 0.3; printf '\230\200 fine'";
    let _p = PtyProcess::spawn(
        &sh(dir.path(), &["-c", script]),
        80,
        24,
        opts(),
        c.on_event(),
    )
    .unwrap();
    c.wait("uscita", |s| s.exited.is_some());
    let s = c.0 .0.lock().unwrap();
    for chunk in &s.chunks {
        assert!(
            std::str::from_utf8(chunk).is_ok(),
            "blocco spezzato: {chunk:?}"
        );
    }
    assert!(String::from_utf8_lossy(&s.data).contains("😀 fine"));
}

#[test]
fn escalating_close_without_orphan_children() {
    let dir = common::tmp();
    let c = Collector::default();
    // Shell and children ignore SIGHUP and SIGTERM: SIGKILL to the group is needed.
    let script =
        r#"trap '' HUP TERM; sleep 1000 & a=$!; sleep 1000 & b=$!; echo "figli $a $b ."; wait"#;
    let p = PtyProcess::spawn(
        &sh(dir.path(), &["-c", script]),
        80,
        24,
        opts(),
        c.on_event(),
    )
    .unwrap();
    c.wait_text(" .");
    let text = c.text();
    let line = text.lines().find(|l| l.starts_with("figli")).unwrap();
    let kids: Vec<i32> = line
        .split_whitespace()
        .filter_map(|w| w.parse().ok())
        .collect();
    assert_eq!(kids.len(), 2);
    let leader = p.pid();
    let started = Instant::now();
    p.terminate(
        &[libc::SIGHUP, libc::SIGTERM, libc::SIGKILL],
        Duration::from_millis(200),
    );
    assert!(p.wait_exit(WAIT));
    // All three steps were needed.
    assert!(started.elapsed() >= Duration::from_millis(350));
    for k in kids {
        assert!(gone(k), "figlio {k} ancora vivo");
    }
    assert!(!process_group::group_alive(leader));
}

#[test]
fn close_reaches_the_foreground_job() {
    let dir = common::tmp();
    let c = Collector::default();
    let p = PtyProcess::spawn(&sh(dir.path(), &["-i"]), 80, 24, opts(), c.on_event()).unwrap();
    p.write(b"echo pronto-$((1+1))\n");
    c.wait_text("pronto-2");
    p.write(b"sleep 1000\n");
    // With job control the command has its own group, in the foreground on the PTY.
    let deadline = Instant::now() + WAIT;
    let fg = loop {
        let fg = p.foreground_group().unwrap_or(0);
        if fg > 0 && fg != p.pid() {
            break fg;
        }
        assert!(
            Instant::now() < deadline,
            "il job non è arrivato in primo piano"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    p.terminate(
        &[libc::SIGHUP, libc::SIGTERM, libc::SIGKILL],
        Duration::from_millis(200),
    );
    assert!(p.wait_exit(WAIT));
    assert!(gone(fg), "il job in primo piano {fg} è sopravvissuto");
    assert!(!process_group::group_alive(fg));
}

#[test]
fn shift_enter_arrives_as_esc_cr() {
    assert_eq!(SHIFT_ENTER, b"\x1b\r");
    let dir = common::tmp();
    let c = Collector::default();
    let p = PtyProcess::spawn(
        &sh(dir.path(), &["-c", "stty -echo; echo via; od -An -c"]),
        80,
        24,
        opts(),
        c.on_event(),
    )
    .unwrap();
    c.wait_text("via");
    p.write(SHIFT_ENTER);
    p.write(b"\x04");
    c.wait("uscita", |s| s.exited.is_some());
    // od shows ESC (033) followed by the CR's newline (ICRNL turns it into \n).
    let text = c.text();
    assert!(text.contains("033  \\n"), "{text:?}");
}

#[test]
fn real_bell_and_not_the_osc_one() {
    let dir = common::tmp();
    let c = Collector::default();
    let _p = PtyProcess::spawn(
        &sh(
            dir.path(),
            &[
                "-c",
                r"printf '\033]0;titolo\007'; sleep 0.1; printf 'ding\007'",
            ],
        ),
        80,
        24,
        opts(),
        c.on_event(),
    )
    .unwrap();
    c.wait("uscita", |s| s.exited.is_some());
    assert_eq!(c.0 .0.lock().unwrap().bells, 1);
}

/* ---------- Terminals' life cycle ---------- */

struct Env {
    _dir: tempfile::TempDir,
    data: std::path::PathBuf,
    root: std::path::PathBuf,
    bin: std::path::PathBuf,
    lock: Arc<EditLock>,
    store: Arc<TerminalStore>,
}

const FAKE_CLAUDE: &str = r#"#!/bin/sh
if [ "$1" = "--version" ]; then echo "9.9.9 (finto)"; exit 0; fi
echo "claude-finto $*"
echo "cwd $PWD"
while read line; do echo "ricevuto:$line"; done
"#;

fn env() -> Env {
    let dir = common::tmp();
    let data = dir.path().join("data");
    let root = dir.path().join("progetto");
    let bin = dir.path().join("bin");
    let home = dir.path().join("home");
    for d in [&data, &root, &bin, &home] {
        std::fs::create_dir_all(d).unwrap();
    }
    let claude = bin.join("claude");
    std::fs::write(&claude, FAKE_CLAUDE).unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
    let base: BTreeMap<String, String> = [
        ("HOME", home.to_str().unwrap()),
        ("PATH", "/usr/bin:/bin"),
        ("SHELL", "/bin/sh"),
        ("LANG", "en_US.UTF-8"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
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
            overrides: Default::default(),
            base_env: Some(base.clone().into_iter().collect()),
        },
    );
    let lock = EditLock::new();
    let store = TerminalStore::new(
        gate,
        agents,
        lock.clone(),
        TerminalConfig {
            base_env: Some(base),
            termination_interval: Duration::from_millis(300),
            pty: opts(),
            app_version: "0.0.0-test".into(),
            claude_grace: Duration::from_millis(300),
            ..TerminalConfig::default()
        },
    );
    Env {
        _dir: dir,
        data,
        root,
        bin,
        lock,
        store,
    }
}

impl Env {
    fn project(&self) -> ProjectRef {
        ProjectRef {
            id: PID.into(),
            root_path: self.root.display().to_string(),
        }
    }
    fn root_str(&self) -> String {
        self.root.display().to_string()
    }
}

#[test]
fn shell_in_project_without_lock_and_closed_without_leftovers() {
    let e = env();
    let c = Collector::default();
    let info = e
        .store
        .open(
            &e.project(),
            TerminalProgram::Shell,
            ChatWorkspace::default(),
            80,
            24,
            false,
            c.sink(),
        )
        .unwrap();
    assert_eq!(info.status, TerminalStatus::Running);
    assert_eq!(info.terminal.title, "Shell");
    let id = info.terminal.id.clone();
    // The Shell does not take the write lock.
    assert!(e.lock.holder(&e.root_str()).is_none());
    e.store.write(&id, b"echo cortex-$((6*7)) $PWD\n").unwrap();
    c.wait_text("cortex-42");
    c.wait_text("progetto");
    // The project's file is there, with the record.
    let file = e.data.join(format!("terminals/{PID}.json"));
    assert!(std::fs::read_to_string(&file)
        .unwrap()
        .contains("\"program\" : \"shell\""));
    let pid = e.store.process(&id).unwrap().pid();
    e.store.close(&id).unwrap();
    c.wait_text("Process ended");
    assert!(gone(pid));
    let deadline = Instant::now() + WAIT;
    while e.store.record(&id).is_some() || std::fs::read_to_string(&file).unwrap().contains(&id) {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn agent_takes_the_lock_and_releases_it_on_exit() {
    let e = env();
    let c = Collector::default();
    let info = e
        .store
        .open(
            &e.project(),
            TerminalProgram::Claude,
            ChatWorkspace::default(),
            80,
            24,
            false,
            c.sink(),
        )
        .unwrap();
    let id = info.terminal.id.clone();
    let sid = info.terminal.claude_session_id.clone().unwrap();
    c.wait_text("claude-finto --session-id");
    assert!(c.text().contains(&sid));
    let holder = e.lock.holder(&e.root_str()).unwrap();
    assert_eq!(holder, LockOwner::terminal(&id, "Claude Code"));
    // A second agent in the same folder asks for confirmation and creates nothing.
    let err = e
        .store
        .open(
            &e.project(),
            TerminalProgram::Claude,
            ChatWorkspace::default(),
            80,
            24,
            false,
            Collector::default().sink(),
        )
        .unwrap_err();
    assert!(err.to_string().contains("has an agent at work"), "{err}");
    assert_eq!(e.store.list(&e.project()).len(), 1);
    // The line sent marks the session as used.
    e.store.write(&id, b"ciao\r").unwrap();
    c.wait_text("ricevuto:ciao");
    assert!(e.store.record(&id).unwrap().claude_session_used);
    // End of the program (EOF): the lock is released.
    e.store.write(&id, b"\x04").unwrap();
    c.wait_text("Process ended (code 0)");
    assert!(e.lock.holder(&e.root_str()).is_none());
    assert_eq!(
        e.store.status(&id),
        TerminalStatus::Exited { code: Some(0) }
    );
}

#[test]
fn reopen_after_restart_resumes_claude() {
    let e = env();
    let c = Collector::default();
    let info = e
        .store
        .open(
            &e.project(),
            TerminalProgram::Claude,
            ChatWorkspace::default(),
            80,
            24,
            false,
            c.sink(),
        )
        .unwrap();
    let id = info.terminal.id.clone();
    let sid = info.terminal.claude_session_id.clone().unwrap();
    c.wait_text("claude-finto");
    e.store.write(&id, b"primo\r").unwrap();
    c.wait_text("ricevuto:primo");
    e.store.terminate_all(Duration::from_secs(5));
    assert!(e.store.wait_exit(&id, WAIT));

    // «Restart»: a new store on the same data sees the stopped terminal.
    let gate = common::isolated_gate(&e.data);
    let agents = AgentStore::new(
        gate.clone(),
        AgentsConfig {
            fixed_search_path: Some(format!("{}:/usr/bin:/bin", e.bin.display())),
            shell: "/bin/sh".into(),
            home: None,
            path_timeout: Duration::from_secs(3),
            version_timeout: Duration::from_secs(3),
            overrides: Default::default(),
            base_env: Some(vec![("PATH".into(), "/usr/bin:/bin".into())]),
        },
    );
    let mut cfg = TerminalConfig {
        termination_interval: Duration::from_millis(300),
        pty: opts(),
        claude_grace: Duration::from_millis(300),
        ..TerminalConfig::default()
    };
    cfg.base_env = Some(
        [
            ("HOME", e.root_str().as_str()),
            ("PATH", "/usr/bin:/bin"),
            ("SHELL", "/bin/sh"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect(),
    );
    let store2 = TerminalStore::new(gate, agents, EditLock::new(), cfg);
    let list = store2.list(&e.project());
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].status, TerminalStatus::NotStarted);
    assert_eq!(list[0].label, "ended");
    let c2 = Collector::default();
    store2
        .reopen(&e.project(), &id, 80, 24, false, c2.sink())
        .unwrap();
    c2.wait_text(&format!("claude-finto --resume {sid}"));
    store2.terminate_all(Duration::from_secs(5));
}

#[test]
fn gone_worktree_restarts_in_the_main_folder() {
    let e = env();
    let c = Collector::default();
    let ws = ChatWorkspace {
        session_id: Some("AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE".into()),
        path: Some("/tmp/cortex-non-esiste-mai/wt".into()),
        title: Some("Task".into()),
    };
    let info = e
        .store
        .open(
            &e.project(),
            TerminalProgram::Shell,
            ws,
            80,
            24,
            false,
            c.sink(),
        )
        .unwrap();
    c.wait_text("no longer exists");
    assert!(info.terminal.workspace.session_id.is_none());
    assert_eq!(info.working_path, e.root_str());
    e.store.terminate_all(Duration::from_secs(5));
}

#[test]
fn broken_or_newer_terminals_file_set_aside() {
    let e = env();
    std::fs::create_dir_all(e.data.join("terminals")).unwrap();
    let file = e.data.join(format!("terminals/{PID}.json"));
    std::fs::write(&file, "{ rotto").unwrap();
    assert!(e.store.list(&e.project()).is_empty());
    assert!(e.store.warning(PID).unwrap().contains("was not readable"));
    let names: Vec<String> = std::fs::read_dir(e.data.join("terminals"))
        .unwrap()
        .map(|d| d.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(names.iter().any(|n| n.contains(".corrotto-")), "{names:?}");

    let e2 = env();
    std::fs::create_dir_all(e2.data.join("terminals")).unwrap();
    let file2 = e2.data.join(format!("terminals/{PID}.json"));
    std::fs::write(
        &file2,
        r#"{"version": 7, "projectID": "x", "terminals": []}"#,
    )
    .unwrap();
    assert!(e2.store.list(&e2.project()).is_empty());
    assert!(e2.store.warning(PID).unwrap().contains("newer version"));
    assert!(!file2.exists());
}

#[test]
fn shift_enter_does_not_mark_claude_used_and_double_start_refused() {
    let e = env();
    let c = Collector::default();
    let info = e
        .store
        .open(
            &e.project(),
            TerminalProgram::Claude,
            ChatWorkspace::default(),
            80,
            24,
            false,
            c.sink(),
        )
        .unwrap();
    let id = info.terminal.id.clone();
    c.wait_text("claude-finto");
    // Already running: a second start does not create a second process.
    let again = e.store.start(&e.project(), &id, 80, 24, false, c.sink());
    assert!(
        matches!(
            again,
            Err(cortex_tauri_lib::error::CortexError::NotAvailable(_))
        ),
        "{again:?}"
    );
    e.store.write(&id, SHIFT_ENTER).unwrap();
    assert!(!e.store.record(&id).unwrap().claude_session_used);
    e.store.write(&id, b"primo\r").unwrap();
    assert!(e.store.record(&id).unwrap().claude_session_used);
    e.store.terminate_all(Duration::from_secs(5));
}

/* ---------- T3: Attentions and «Running» from the terminals ---------- */

#[test]
fn agent_bell_creates_an_attention_and_coming_back_resolves_it() {
    use cortex_tauri_lib::attentions::{AttentionKind, SourceType};
    use cortex_tauri_lib::hub::{Focus, Hub};
    use cortex_tauri_lib::running::{RunningKind, Starter};
    let e = env();
    let hub = Hub::new(common::isolated_gate(&e.data));
    e.store.set_hub(hub.clone());
    let c = Collector::default();
    let id = e
        .store
        .open(
            &e.project(),
            TerminalProgram::Claude,
            ChatWorkspace::default(),
            80,
            24,
            false,
            c.sink(),
        )
        .unwrap()
        .terminal
        .id;
    c.wait_text("claude-finto");
    // In esecuzione, avviato da te.
    let running = hub.running.list();
    assert_eq!(running.len(), 1);
    assert_eq!(running[0].kind, RunningKind::Terminal);
    assert_eq!(running[0].source_id, id);
    assert_eq!(running[0].started_by, Starter::User);
    assert_eq!(running[0].project_id.as_deref(), Some(PID));

    // The agent rings the bell (real BEL in the output) and you are not looking at it.
    e.store.write(&id, b"uno\x07\r").unwrap();
    c.wait_text("ricevuto:uno");
    assert!(common::eventually(WAIT, || hub
        .attentions
        .open_for(SourceType::Terminal, &id)
        .is_some()));
    let a = hub.attentions.open_for(SourceType::Terminal, &id).unwrap();
    assert_eq!(a.kind, AttentionKind::TerminalBell);
    assert_eq!(a.title, "“Claude Code” is waiting for you");
    assert_eq!(a.project_id.as_deref(), Some(PID));
    let file = std::fs::read_to_string(e.data.join("attentions.json")).unwrap();
    assert!(file.contains(&a.id), "persistita");
    // Again: still only one.
    e.store.write(&id, b"due\x07\r").unwrap();
    c.wait_text("ricevuto:due");
    assert!(common::eventually(WAIT, || hub
        .attentions
        .open_for(SourceType::Terminal, &id)
        .is_some()));
    assert_eq!(hub.attentions.all().len(), 1);

    // Looking at it again resolves it.
    hub.set_focus(Focus {
        terminal_id: Some(id.clone()),
        chat_id: None,
    });
    e.store.shown(&id);
    assert!(hub.attentions.open_for(SourceType::Terminal, &id).is_none());
    // On screen, the bell creates nothing.
    e.store.write(&id, b"tre\x07\r").unwrap();
    c.wait_text("ricevuto:tre");
    std::thread::sleep(Duration::from_millis(200));
    assert!(hub.attentions.open_for(SourceType::Terminal, &id).is_none());

    // Stop from the registry: the process exits, the entry disappears, the terminal stays.
    hub.running.stop(&running[0].id).unwrap();
    c.wait_text("Process ended");
    assert!(common::eventually(WAIT, || hub.running.count() == 0));
    assert!(e.store.record(&id).is_some());
}
