//! T29a (I30): a Claude terminal follows its live session (`/clear`, `/resume`) and «Reopen» resumes
//! the latest conversation. All in /tmp with the FAKE Claude (`tests/fixtures/fake-claude`, interactive
//! mode: `/clear <id>` and `/resume <id>` fire `SessionStart`), fake HOME, shell `/bin/sh`. Some tests
//! write hook lines straight into the terminal's turns file, as `cortex-hook` does. Never the real
//! `claude`; `~/.claude/` is never read.
#![cfg(unix)]

mod common;

use common::{arg_after, fake_claude};
use cortex_tauri_lib::agents::store::AgentsConfig;
use cortex_tauri_lib::agents::AgentStore;
use cortex_tauri_lib::chat::model::{ChatWorkspace, Conversation};
use cortex_tauri_lib::chat::store::{ChatStore, ProjectRef};
use cortex_tauri_lib::chat_terminal::ChatTerminals;
use cortex_tauri_lib::claude_session::SessionOwner;
use cortex_tauri_lib::claude_session::{hooks, OwnerRegistry};
use cortex_tauri_lib::lock::EditLock;
use cortex_tauri_lib::pty::PtyOptions;
use cortex_tauri_lib::terminal::model::{StopReason, TerminalProgram, TerminalRecord};
use cortex_tauri_lib::terminal::store::{Sink, TerminalConfig, TerminalStore};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const PID: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
const WAIT: Duration = Duration::from_secs(15);
const PROMPT: &str = "claude-finto pronto> ";
const B: &str = "bbbbbbbb-0000-4000-8000-00000000000b";
const C: &str = "cccccccc-0000-4000-8000-00000000000c";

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
    fn wait(&self, needle: &str) {
        self.wait_count(needle, 1);
    }
}

struct T {
    _dir: tempfile::TempDir,
    data: PathBuf,
    root: PathBuf,
    log: PathBuf,
    owners: Arc<OwnerRegistry>,
    chats: Arc<ChatStore>,
    terminals: Arc<TerminalStore>,
    ct: Arc<ChatTerminals>,
}

fn env(extra: &[(&str, String)]) -> T {
    env_window(extra, TerminalConfig::default().resume_failure_window)
}

/// T29b: with a shorter «failed at start» window (the negative tests of the trigger).
fn env_window(extra: &[(&str, String)], window: Duration) -> T {
    let dir = common::tmp();
    let data = dir.path().join("data");
    let root = dir.path().join("alfa");
    let home = dir.path().join("home");
    for d in [&data, &root, &home] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(root.join("README.md"), "# alfa\n").unwrap();
    let log = dir.path().join("argv.log");
    let mut base: BTreeMap<String, String> = [
        ("HOME", home.to_str().unwrap().to_string()),
        ("PATH", "/usr/bin:/bin".to_string()),
        ("SHELL", "/bin/sh".into()),
        ("LANG", "en_US.UTF-8".into()),
        ("FAKE_CLAUDE_LOG", log.to_str().unwrap().to_string()),
        ("FAKE_CLAUDE_SESSION_START", "1".into()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    for (k, v) in extra {
        base.insert(k.to_string(), v.clone());
    }
    let gate = common::isolated_gate(&data);
    let agents = AgentStore::new(
        gate.clone(),
        AgentsConfig {
            fixed_search_path: Some("/usr/bin:/bin".into()),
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
        idle_minute: Duration::from_millis(200),
        limit_quiet: Duration::from_millis(400),
        resume_failure_window: window,
        ..TerminalConfig::default()
    };
    let terminals = TerminalStore::new(gate.clone(), Arc::clone(&agents), lock.clone(), tc);
    let mut s = terminals.settings();
    s.shell_path = "/bin/sh".into();
    s.agent_idle_minutes = 0;
    s.max_live_agents = 20;
    terminals.update_settings(s).unwrap();
    let mut cc = common::config("ok", &log);
    cc.env.push(("HOME".into(), home.display().to_string()));
    let chats = ChatStore::new(gate, lock, cc);
    let owners = OwnerRegistry::new();
    let ct = ChatTerminals::install(Arc::clone(&chats), &terminals, Arc::clone(&owners));
    T {
        _dir: dir,
        data,
        root,
        log,
        owners,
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

    fn interactive_calls(&self) -> Vec<Vec<String>> {
        let text = std::fs::read_to_string(&self.log).unwrap_or_default();
        common::fake_log_blocks(&text)
            .filter(|b| !b.trim().is_empty())
            .map(|b| {
                b.split("--cwd--\n")
                    .next()
                    .unwrap_or("")
                    .lines()
                    .map(String::from)
                    .collect::<Vec<_>>()
            })
            .filter(|a| !a.iter().any(|x| x == "-p"))
            .collect()
    }

    fn print_calls(&self) -> Vec<Vec<String>> {
        let text = std::fs::read_to_string(&self.log).unwrap_or_default();
        common::fake_log_blocks(&text)
            .filter(|b| !b.trim().is_empty())
            .map(|b| {
                b.split("--cwd--\n")
                    .next()
                    .unwrap_or("")
                    .lines()
                    .map(String::from)
                    .collect::<Vec<_>>()
            })
            .filter(|a| a.iter().any(|x| x == "-p"))
            .collect()
    }

    fn last_launch(&self) -> Vec<String> {
        self.interactive_calls().last().cloned().unwrap()
    }

    fn open_claude(&self) -> (String, Screen) {
        let screen = Screen::default();
        let info = self
            .terminals
            .open(
                &self.project(),
                TerminalProgram::Claude,
                ChatWorkspace::default(),
                80,
                24,
                true,
                screen.sink(),
            )
            .unwrap();
        screen.wait(PROMPT);
        (info.terminal.id, screen)
    }

    fn record(&self, tid: &str) -> TerminalRecord {
        self.terminals.record(tid).unwrap()
    }

    fn conv(&self, chat: &str) -> Conversation {
        self.chats.open(PID, chat).unwrap()
    }

    /// A line typed in the terminal, then its echo (and so its Stop hook) is awaited.
    fn line(&self, tid: &str, s: &Screen, text: &str) {
        let echo = format!("eco: {text}");
        let stop = format!("\"last_assistant_message\":\"eco: {text}\"");
        let turns = hooks::turns_path(&self.data, tid);
        let stops = || {
            std::fs::read_to_string(&turns)
                .unwrap_or_default()
                .matches(&stop)
                .count()
        };
        let before = {
            let (m, _) = &*s.0;
            String::from_utf8_lossy(&m.lock().unwrap())
                .matches(&echo)
                .count()
        };
        let stops_before = stops();
        self.terminals
            .write(tid, format!("{text}\r").as_bytes())
            .unwrap();
        s.wait_count(&echo, before + 1);
        // The fake prints the echo, then fires Stop: wait for its line too.
        eventually("the Stop hook line", || stops() > stops_before);
    }

    fn command(&self, tid: &str, s: &Screen, text: &str, answer: &str) {
        self.terminals
            .write(tid, format!("{text}\r").as_bytes())
            .unwrap();
        s.wait(answer);
    }

    fn stop(&self, tid: &str) {
        // T29b: until the process has its handle (output can come before `start` returns), the
        // interrupt finds nothing to stop: it is repeated.
        eventually("stopped", || {
            self.terminals.interrupt(tid);
            std::thread::sleep(Duration::from_millis(50));
            !self.terminals.is_running(tid)
        });
        // The exit is handled to the end (turns copied, files removed) before a reopen.
        let turns = hooks::turns_path(&self.data, tid);
        eventually("exit handled", || !turns.exists());
    }

    fn reopen(&self, tid: &str) -> Screen {
        let s = Screen::default();
        self.terminals
            .reopen(&self.project(), tid, 80, 24, true, s.sink())
            .unwrap();
        s
    }
}

/* ---------- The cause: `/clear`, a line, reopen ---------- */

/// I30's report: after `/clear` and a line, the reopen resumed the first conversation.
#[test]
fn clear_then_a_prompt_and_reopen_resumes_the_new_conversation() {
    let t = env(&[]);
    let (tid, s) = t.open_claude();
    let old = t.record(&tid).claude_session_id.unwrap();
    t.line(&tid, &s, "uno");
    t.command(&tid, &s, &format!("/clear {B}"), "(cleared");
    t.line(&tid, &s, "due");
    // Live, while Claude runs: the record moves, saved on disk, the old id in the history.
    eventually("the record follows", || {
        t.record(&tid).claude_session_id.as_deref() == Some(B)
    });
    assert_eq!(
        t.record(&tid).claude_session_history(),
        std::slice::from_ref(&old)
    );
    // Saved at once (atomically) on disk too.
    eventually("the record on disk", || {
        let on_disk = std::fs::read_to_string(t.terminals.file_path(PID)).unwrap_or_default();
        on_disk.contains(&format!("\"claudeSessionID\" : \"{B}\""))
            && on_disk.contains(&format!("\"claudeSessionHistory\" : [\n        \"{old}\""))
    });
    // The owner claim moved with the live session.
    assert_eq!(t.owners.owner(B).unwrap().id, tid);
    assert!(t.owners.owner(&old).is_none());
    t.stop(&tid);
    let s2 = t.reopen(&tid);
    s2.wait(PROMPT);
    let args = t.last_launch();
    assert_eq!(arg_after(&args, "--resume").as_deref(), Some(B), "{args:?}");
    assert_ne!(old, B);
    t.terminals.close(&tid).unwrap();
}

#[test]
fn clear_with_nothing_after_keeps_the_previous_conversation() {
    let t = env(&[]);
    let (tid, s) = t.open_claude();
    let old = t.record(&tid).claude_session_id.unwrap();
    t.line(&tid, &s, "uno");
    t.command(&tid, &s, &format!("/clear {B}"), "(cleared");
    // The live session moved (its claim too), the resume target did not.
    eventually("the claim follows the live session", || {
        t.owners.owner(B).is_some_and(|o| o.id == tid)
    });
    assert_eq!(
        t.record(&tid).claude_session_id.as_deref(),
        Some(old.as_str())
    );
    t.stop(&tid);
    let s2 = t.reopen(&tid);
    s2.wait(PROMPT);
    let args = t.last_launch();
    assert_eq!(
        arg_after(&args, "--resume").as_deref(),
        Some(old.as_str()),
        "{args:?}"
    );
    assert!(t.record(&tid).claude_session_history().is_empty());
    t.terminals.close(&tid).unwrap();
}

#[test]
fn resume_to_another_conversation_with_an_answer_is_followed() {
    let t = env(&[]);
    let (tid, s) = t.open_claude();
    let old = t.record(&tid).claude_session_id.unwrap();
    t.line(&tid, &s, "uno");
    t.command(&tid, &s, &format!("/resume {C}"), "(resumed");
    t.line(&tid, &s, "tre");
    eventually("the record follows", || {
        t.record(&tid).claude_session_id.as_deref() == Some(C)
    });
    t.stop(&tid);
    let s2 = t.reopen(&tid);
    s2.wait(PROMPT);
    assert_eq!(arg_after(&t.last_launch(), "--resume").as_deref(), Some(C));
    assert_eq!(t.record(&tid).claude_session_history(), [old]);
    t.terminals.close(&tid).unwrap();
}

/* ---------- Hook lines written straight into the turns file ---------- */

fn append(t: &T, tid: &str, lines: &[String]) {
    use std::io::Write;
    let path = hooks::turns_path(&t.data, tid);
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .unwrap();
    for l in lines {
        writeln!(f, "{l}").unwrap();
    }
}

fn hook_line(kind: &str, sid: Option<&str>, key: &str, text: &str) -> String {
    let mut input = serde_json::json!({ key: text });
    if let Some(s) = sid {
        input["session_id"] = serde_json::Value::String(s.into());
    }
    serde_json::json!({ "kind": kind, "at": "2026-12-11T10:00:00Z", "input": input }).to_string()
}

fn start_line(sid: Option<&str>) -> String {
    hook_line("session-start", sid, "source", "clear")
}

fn prompt_line(sid: Option<&str>) -> String {
    hook_line("user-prompt-submit", sid, "prompt", "x")
}

#[test]
fn malformed_ids_are_ignored_and_uppercase_is_lowercased() {
    let t = env(&[]);
    let (tid, s) = t.open_claude();
    let old = t.record(&tid).claude_session_id.unwrap();
    t.line(&tid, &s, "uno");
    // `abc`, empty, missing, and a case-only difference: nothing moves.
    append(
        &t,
        &tid,
        &[
            start_line(Some("abc")),
            prompt_line(Some("abc")),
            start_line(Some("")),
            prompt_line(Some("")),
            start_line(None),
            prompt_line(None),
            start_line(Some(&old.to_uppercase())),
            prompt_line(Some(&old.to_uppercase())),
        ],
    );
    t.line(&tid, &s, "due");
    std::thread::sleep(Duration::from_millis(400));
    let r = t.record(&tid);
    assert_eq!(r.claude_session_id.as_deref(), Some(old.as_str()));
    assert!(r.claude_session_history().is_empty());
    assert_eq!(t.owners.owner(&old).unwrap().id, tid);
    // An uppercase UUID with content: followed, stored lowercased.
    append(
        &t,
        &tid,
        &[
            start_line(Some(&C.to_uppercase())),
            prompt_line(Some(&C.to_uppercase())),
        ],
    );
    eventually("the record follows", || {
        t.record(&tid).claude_session_id.as_deref() == Some(C)
    });
    assert_eq!(t.record(&tid).claude_session_history(), [old]);
    t.stop(&tid);
    let s2 = t.reopen(&tid);
    s2.wait(PROMPT);
    assert_eq!(arg_after(&t.last_launch(), "--resume").as_deref(), Some(C));
    t.terminals.close(&tid).unwrap();
}

#[test]
fn lines_in_another_terminals_turns_file_never_move_this_one() {
    let t = env(&[]);
    let (one, s1) = t.open_claude();
    let (two, s2) = t.open_claude();
    let first = t.record(&one).claude_session_id.unwrap();
    t.line(&one, &s1, "uno");
    t.line(&two, &s2, "due");
    append(&t, &two, &[start_line(Some(B)), prompt_line(Some(B))]);
    eventually("the other terminal follows", || {
        t.record(&two).claude_session_id.as_deref() == Some(B)
    });
    t.line(&one, &s1, "tre");
    std::thread::sleep(Duration::from_millis(300));
    t.stop(&one);
    t.stop(&two);
    let r = t.record(&one);
    assert_eq!(r.claude_session_id.as_deref(), Some(first.as_str()));
    assert!(r.claude_session_history().is_empty());
    let s3 = t.reopen(&one);
    s3.wait(PROMPT);
    assert_eq!(
        arg_after(&t.last_launch(), "--resume").as_deref(),
        Some(first.as_str())
    );
    t.terminals.close(&one).unwrap();
    t.terminals.close(&two).unwrap();
}

/// Spec §0.4: the new id already belongs to someone else: followed anyway, the claim skipped.
#[test]
fn a_new_id_owned_elsewhere_is_followed_without_claiming_it() {
    let t = env(&[]);
    let (tid, s) = t.open_claude();
    let old = t.record(&tid).claude_session_id.unwrap();
    t.line(&tid, &s, "uno");
    let other = t
        .owners
        .claim(B, SessionOwner::chat("CHAT-ELSEWHERE", "Elsewhere"))
        .unwrap();
    t.command(&tid, &s, &format!("/clear {B}"), "(cleared");
    t.line(&tid, &s, "due");
    eventually("the record follows", || {
        t.record(&tid).claude_session_id.as_deref() == Some(B)
    });
    assert_eq!(t.owners.owner(B).unwrap().id, "CHAT-ELSEWHERE");
    // The old session was left: it is free.
    assert!(t.owners.owner(&old).is_none());
    t.terminals.close(&tid).unwrap();
    drop(other);
}

/* ---------- A bound chat ---------- */

#[test]
fn a_bound_chat_follows_and_its_next_turn_resumes_the_new_conversation() {
    let t = env(&[]);
    let chat = t.chats.create(&t.project(), Default::default()).unwrap().id;
    let c = common::Collector::new();
    t.chats.send(&t.project(), &chat, "ciao", c.sink()).unwrap();
    c.wait_finished(WAIT);
    eventually("turn closed", || !t.chats.is_active(&chat));
    let old = t.conv(&chat).claude_session_id.unwrap();
    let s = Screen::default();
    let info =
        t.ct.continue_in_terminal(&t.project(), &chat, 80, 24, false, s.sink())
            .unwrap();
    s.wait(PROMPT);
    let tid = info.terminal.id;
    t.line(&tid, &s, "uno");
    t.command(&tid, &s, &format!("/clear {B}"), "(cleared");
    t.line(&tid, &s, "due");
    eventually("the chat follows", || {
        t.conv(&chat).claude_session_id.as_deref() == Some(B)
    });
    assert!(t.conv(&chat).session_started);
    t.ct.return_to_chat(&chat).unwrap();
    // The span's turns: both conversations', in order.
    let via: Vec<String> = t
        .conv(&chat)
        .messages
        .iter()
        .filter(|m| m.via.as_deref() == Some("terminal"))
        .map(|m| m.text.clone())
        .collect();
    assert_eq!(via, ["uno", "eco: uno", "due", "eco: due"]);
    // The chat's next turn resumes the new conversation.
    let c = common::Collector::new();
    t.chats
        .send(&t.project(), &chat, "di nuovo", c.sink())
        .unwrap();
    c.wait_finished(WAIT);
    eventually("turn closed", || !t.chats.is_active(&chat));
    let args = t.print_calls().last().cloned().unwrap();
    assert_eq!(arg_after(&args, "--resume").as_deref(), Some(B), "{args:?}");
    assert_ne!(old, B);
    // And so does the next «Continue in terminal».
    let s2 = Screen::default();
    t.ct.continue_in_terminal(&t.project(), &chat, 80, 24, false, s2.sink())
        .unwrap();
    s2.wait(PROMPT);
    assert_eq!(arg_after(&t.last_launch(), "--resume").as_deref(), Some(B));
    t.ct.return_to_chat(&chat).unwrap();
}

/* ---------- Spec §0.2: the fallback ---------- */

#[test]
fn a_latest_conversation_that_cannot_be_resumed_falls_back_to_the_previous_one() {
    let list = common::tmp();
    let file = list.path().join("missing");
    let t = env(&[("FAKE_CLAUDE_MISSING", file.to_str().unwrap().to_string())]);
    let (tid, s) = t.open_claude();
    let old = t.record(&tid).claude_session_id.unwrap();
    t.line(&tid, &s, "uno");
    t.command(&tid, &s, &format!("/clear {B}"), "(cleared");
    t.line(&tid, &s, "due");
    eventually("the record follows", || {
        t.record(&tid).claude_session_id.as_deref() == Some(B)
    });
    t.stop(&tid);
    std::fs::write(&file, format!("{B}\n")).unwrap();
    let before = t.interactive_calls().len();
    let s2 = t.reopen(&tid);
    s2.wait("resuming the previous one");
    s2.wait(PROMPT);
    let calls = t.interactive_calls();
    assert_eq!(calls.len(), before + 2, "{calls:?}");
    assert_eq!(arg_after(&calls[before], "--resume").as_deref(), Some(B));
    assert_eq!(
        arg_after(&calls[before + 1], "--resume").as_deref(),
        Some(old.as_str())
    );
    assert!(calls.iter().all(|a| !a.iter().any(|x| x == "--continue")));
    eventually("live again", || t.terminals.is_running(&tid));
    let r = t.record(&tid);
    assert_eq!(r.claude_session_id.as_deref(), Some(old.as_str()));
    // T29b (H1): the latest conversation is not forgotten: first in the history.
    assert_eq!(r.claude_session_history(), [B]);
    assert_eq!(t.owners.owner(&old).unwrap().id, tid);
    t.terminals.close(&tid).unwrap();
}

#[test]
fn when_both_fail_the_record_keeps_the_latest_and_the_tab_says_why() {
    let list = common::tmp();
    let file = list.path().join("missing");
    let t = env(&[("FAKE_CLAUDE_MISSING", file.to_str().unwrap().to_string())]);
    let (tid, s) = t.open_claude();
    let old = t.record(&tid).claude_session_id.unwrap();
    t.line(&tid, &s, "uno");
    t.command(&tid, &s, &format!("/clear {B}"), "(cleared");
    t.line(&tid, &s, "due");
    eventually("the record follows", || {
        t.record(&tid).claude_session_id.as_deref() == Some(B)
    });
    t.stop(&tid);
    std::fs::write(&file, format!("{B}\n{old}\n")).unwrap();
    let before = t.interactive_calls().len();
    let s2 = t.reopen(&tid);
    s2.wait("nor the previous one");
    eventually("resume failed", || {
        t.record(&tid).stop_reason == Some(StopReason::ResumeFailed)
    });
    std::thread::sleep(Duration::from_millis(300));
    let calls = t.interactive_calls();
    assert_eq!(calls.len(), before + 2, "{calls:?}");
    assert!(calls.iter().all(|a| !a.iter().any(|x| x == "--continue")));
    assert!(!t.terminals.is_running(&tid));
    let r = t.record(&tid);
    assert_eq!(r.claude_session_id.as_deref(), Some(B));
    assert_eq!(r.claude_session_history(), [old]);
    // A normal reopen tries the latest again (and the fallback once more).
    std::fs::write(&file, "").unwrap();
    let s3 = t.reopen(&tid);
    s3.wait(PROMPT);
    assert_eq!(arg_after(&t.last_launch(), "--resume").as_deref(), Some(B));
    assert_eq!(t.record(&tid).stop_reason, None);
    t.terminals.close(&tid).unwrap();
}

/* ---------- The record on the IPC (shared sample with the frontend) ---------- */

#[test]
fn the_ipc_sample_with_history_and_resume_failed_round_trips() {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../ipc-samples/terminal-session-history.json");
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap();
    let t: cortex_tauri_lib::TerminalsLoad = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(serde_json::to_value(&t).unwrap(), v);
    let r = &t.terminals[0].terminal;
    assert_eq!(r.stop_reason, Some(StopReason::ResumeFailed));
    assert_eq!(
        r.claude_session_history(),
        ["aaaaaaaa-0000-4000-8000-00000000000a"]
    );
    assert!(!StopReason::ResumeFailed.is_pause());
}

/* ---------- T29b: the fallback's trigger, narrowed (H1, M1, L5) ---------- */

/// A terminal whose record is on B (with content) and history [old], stopped. Returns (t, tid, old).
fn on_b_then_stopped(t: &T) -> (String, String) {
    let (tid, s) = t.open_claude();
    let old = t.record(&tid).claude_session_id.unwrap();
    t.line(&tid, &s, "uno");
    t.command(&tid, &s, &format!("/clear {B}"), "(cleared");
    t.line(&tid, &s, "due");
    eventually("the record follows", || {
        t.record(&tid).claude_session_id.as_deref() == Some(B)
    });
    t.stop(&tid);
    (tid, old)
}

fn missing_env(file: &std::path::Path, extra: &[(&str, &str)]) -> Vec<(&'static str, String)> {
    let mut v: Vec<(&'static str, String)> =
        vec![("FAKE_CLAUDE_MISSING", file.to_str().unwrap().to_string())];
    for (k, val) in extra {
        let k: &'static str = Box::leak(k.to_string().into_boxed_str());
        v.push((k, val.to_string()));
    }
    v
}

fn text(s: &Screen) -> String {
    String::from_utf8_lossy(&s.0 .0.lock().unwrap()).into_owned()
}

/// The reopen ends without any fallback: one launch, `--resume B`, the record unchanged.
fn assert_no_fallback(t: &T, tid: &str, old: &str, before: usize, s: &Screen) {
    std::thread::sleep(Duration::from_millis(600));
    let calls = t.interactive_calls();
    assert_eq!(calls.len(), before + 1, "{calls:?}");
    assert_eq!(arg_after(&calls[before], "--resume").as_deref(), Some(B));
    let r = t.record(tid);
    assert_eq!(r.claude_session_id.as_deref(), Some(B));
    assert_eq!(r.claude_session_history(), [old.to_string()]);
    assert_ne!(r.stop_reason, Some(StopReason::ResumeFailed));
    let shown = text(s);
    assert!(!shown.contains("resume the latest conversation"), "{shown}");
}

/// M1: an early failure that is not a missing conversation keeps the plain message, no retry.
#[test]
fn another_early_failure_keeps_the_plain_message_and_does_not_retry() {
    let list = common::tmp();
    let file = list.path().join("missing");
    let t = env(&missing_env(
        &file,
        &[(
            "FAKE_CLAUDE_MISSING_TEXT",
            "Error: --permission-mode is not allowed by policy",
        )],
    ));
    let (tid, old) = on_b_then_stopped(&t);
    std::fs::write(&file, format!("{B}\n")).unwrap();
    let before = t.interactive_calls().len();
    let s = t.reopen(&tid);
    s.wait("Process ended (code 1)");
    assert_no_fallback(&t, &tid, &old, before, &s);
    assert_eq!(t.record(&tid).stop_reason, Some(StopReason::Exited));
    t.terminals.close(&tid).unwrap();
}

/// H1: a launch that fired `SessionStart` was resumed: its failure is not «failed at start».
#[test]
fn a_launch_that_fired_session_start_does_not_fall_back() {
    let list = common::tmp();
    let file = list.path().join("missing");
    let t = env(&missing_env(&file, &[("FAKE_CLAUDE_MISSING_HOOK", "1")]));
    let (tid, old) = on_b_then_stopped(&t);
    std::fs::write(&file, format!("{B}\n")).unwrap();
    let before = t.interactive_calls().len();
    let s = t.reopen(&tid);
    s.wait("Process ended (code 1)");
    assert_no_fallback(&t, &tid, &old, before, &s);
    t.terminals.close(&tid).unwrap();
}

/// L5: a non-zero exit after the window does not fall back.
#[test]
fn a_failure_after_the_window_does_not_fall_back() {
    let list = common::tmp();
    let file = list.path().join("missing");
    let t = env_window(
        &missing_env(&file, &[("FAKE_CLAUDE_MISSING_SLEEP", "1.6")]),
        Duration::from_millis(1000),
    );
    let (tid, old) = on_b_then_stopped(&t);
    std::fs::write(&file, format!("{B}\n")).unwrap();
    let before = t.interactive_calls().len();
    let s = t.reopen(&tid);
    s.wait("Process ended (code 1)");
    assert_no_fallback(&t, &tid, &old, before, &s);
    t.terminals.close(&tid).unwrap();
}

/// L5: an exit with code 0 does not fall back.
#[test]
fn an_exit_with_code_zero_does_not_fall_back() {
    let list = common::tmp();
    let file = list.path().join("missing");
    let t = env(&missing_env(&file, &[("FAKE_CLAUDE_MISSING_CODE", "0")]));
    let (tid, old) = on_b_then_stopped(&t);
    std::fs::write(&file, format!("{B}\n")).unwrap();
    let before = t.interactive_calls().len();
    let s = t.reopen(&tid);
    s.wait("Process ended (code 0)");
    assert_no_fallback(&t, &tid, &old, before, &s);
    t.terminals.close(&tid).unwrap();
}

/// L5: stopped by you within the window: not «failed at start».
#[test]
fn a_stop_of_yours_within_the_window_does_not_fall_back() {
    let list = common::tmp();
    let file = list.path().join("missing");
    let t = env(&missing_env(&file, &[("FAKE_CLAUDE_MISSING_SLEEP", "3")]));
    let (tid, old) = on_b_then_stopped(&t);
    std::fs::write(&file, format!("{B}\n")).unwrap();
    let before = t.interactive_calls().len();
    let s = t.reopen(&tid);
    s.wait("No conversation found");
    t.stop(&tid);
    assert_no_fallback(&t, &tid, &old, before, &s);
    assert_eq!(t.record(&tid).stop_reason, Some(StopReason::User));
    t.terminals.close(&tid).unwrap();
}

/// L5: paused by the idle policy within the window: not «failed at start».
#[test]
fn an_idle_pause_within_the_window_does_not_fall_back() {
    let list = common::tmp();
    let file = list.path().join("missing");
    let t = env(&missing_env(&file, &[("FAKE_CLAUDE_MISSING_SLEEP", "3")]));
    let (tid, old) = on_b_then_stopped(&t);
    std::fs::write(&file, format!("{B}\n")).unwrap();
    let mut st = t.terminals.settings();
    st.agent_idle_minutes = 1; // 200 ms here
    t.terminals.update_settings(st).unwrap();
    let before = t.interactive_calls().len();
    let s = t.reopen(&tid);
    s.wait("No conversation found");
    eventually("paused", || !t.terminals.is_running(&tid));
    assert_no_fallback(&t, &tid, &old, before, &s);
    assert_eq!(t.record(&tid).stop_reason, Some(StopReason::Idle));
    t.terminals.close(&tid).unwrap();
}

/* ---------- T29b: the fallback with a bound chat (H1, M2) ---------- */

/// A chat with a turn, continued in the terminal, `/clear B` and a line, back to the chat: the
/// chat and the terminal are on B, the history [old]. Returns (chat, tid, old).
fn chat_on_b(t: &T) -> (String, String, String) {
    let chat = t.chats.create(&t.project(), Default::default()).unwrap().id;
    let c = common::Collector::new();
    t.chats.send(&t.project(), &chat, "ciao", c.sink()).unwrap();
    c.wait_finished(WAIT);
    eventually("turn closed", || !t.chats.is_active(&chat));
    let s = Screen::default();
    let info =
        t.ct.continue_in_terminal(&t.project(), &chat, 80, 24, false, s.sink())
            .unwrap();
    s.wait(PROMPT);
    let tid = info.terminal.id;
    let old = t.record(&tid).claude_session_id.unwrap();
    t.line(&tid, &s, "uno");
    t.command(&tid, &s, &format!("/clear {B}"), "(cleared");
    t.line(&tid, &s, "due");
    eventually("the chat follows", || {
        t.conv(&chat).claude_session_id.as_deref() == Some(B)
    });
    t.ct.return_to_chat(&chat).unwrap();
    assert_eq!(
        t.record(&tid).claude_session_history(),
        std::slice::from_ref(&old)
    );
    (chat, tid, old)
}

/// H1: the retry is proven alive (its `SessionStart`): only then the chat follows it; the latest
/// conversation stays in the terminal's history.
#[test]
fn with_a_bound_chat_the_fallback_keeps_the_latest_and_the_chat_follows_a_live_retry() {
    let list = common::tmp();
    let file = list.path().join("missing");
    let t = env(&missing_env(&file, &[]));
    let (chat, tid, old) = chat_on_b(&t);
    std::fs::write(&file, format!("{B}\n")).unwrap();
    let s = Screen::default();
    t.ct.continue_in_terminal(&t.project(), &chat, 80, 24, false, s.sink())
        .unwrap();
    s.wait("resuming the previous one");
    s.wait(PROMPT);
    eventually("the chat follows the live retry", || {
        t.conv(&chat).claude_session_id.as_deref() == Some(old.as_str())
    });
    let r = t.record(&tid);
    assert_eq!(r.claude_session_id.as_deref(), Some(old.as_str()));
    assert_eq!(r.claude_session_history(), [B]);
    t.ct.return_to_chat(&chat).unwrap();
}

/// M2 (and H1): the retry cannot even start (the previous conversation is open elsewhere): the
/// record goes back to the latest, the tab says why, and the chat never moved.
#[test]
fn a_retry_that_cannot_start_goes_back_to_the_latest_and_the_chat_never_moves() {
    let list = common::tmp();
    let file = list.path().join("missing");
    let t = env(&missing_env(&file, &[]));
    let (chat, tid, old) = chat_on_b(&t);
    std::fs::write(&file, format!("{B}\n")).unwrap();
    let elsewhere = t
        .owners
        .claim(&old, SessionOwner::chat("CHAT-ELSEWHERE", "Elsewhere"))
        .unwrap();
    let before = t.interactive_calls().len();
    let s = Screen::default();
    t.ct.continue_in_terminal(&t.project(), &chat, 80, 24, false, s.sink())
        .unwrap();
    s.wait("nor the previous one");
    eventually("resume failed", || {
        t.record(&tid).stop_reason == Some(StopReason::ResumeFailed)
    });
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(t.interactive_calls().len(), before + 1);
    assert!(!t.terminals.is_running(&tid));
    let r = t.record(&tid);
    assert_eq!(r.claude_session_id.as_deref(), Some(B));
    assert_eq!(r.claude_session_history(), std::slice::from_ref(&old));
    assert_eq!(t.conv(&chat).claude_session_id.as_deref(), Some(B));
    drop(elsewhere);
}

/* ---------- T29b: following (M3, M4, M5, L1, L3, the pause filter) ---------- */

/// M3: a late line of the earlier session moves neither the record nor the claim back.
#[test]
fn a_stray_line_of_the_old_session_moves_nothing_back() {
    let t = env(&[]);
    let (tid, s) = t.open_claude();
    let old = t.record(&tid).claude_session_id.unwrap();
    t.line(&tid, &s, "uno");
    t.command(&tid, &s, &format!("/clear {B}"), "(cleared");
    t.line(&tid, &s, "due");
    eventually("the record follows", || {
        t.record(&tid).claude_session_id.as_deref() == Some(B)
    });
    append(
        &t,
        &tid,
        &[
            hook_line("stop", Some(&old), "last_assistant_message", "late"),
            hook_line("idle-prompt", Some(&old), "message", "waiting"),
        ],
    );
    std::thread::sleep(Duration::from_millis(500));
    let r = t.record(&tid);
    assert_eq!(r.claude_session_id.as_deref(), Some(B));
    assert_eq!(r.claude_session_history(), std::slice::from_ref(&old));
    assert_eq!(t.owners.owner(B).unwrap().id, tid);
    assert!(t.owners.owner(&old).is_none());
    t.stop(&tid);
    let s2 = t.reopen(&tid);
    s2.wait(PROMPT);
    assert_eq!(arg_after(&t.last_launch(), "--resume").as_deref(), Some(B));
    t.terminals.close(&tid).unwrap();
}

/// M4: the claim skipped because someone else had the session is taken once it is free.
#[test]
fn a_skipped_claim_is_taken_once_the_session_is_free() {
    let t = env(&[]);
    let (tid, s) = t.open_claude();
    t.line(&tid, &s, "uno");
    let other = t
        .owners
        .claim(B, SessionOwner::chat("CHAT-ELSEWHERE", "Elsewhere"))
        .unwrap();
    t.command(&tid, &s, &format!("/clear {B}"), "(cleared");
    t.line(&tid, &s, "due");
    eventually("the record follows", || {
        t.record(&tid).claude_session_id.as_deref() == Some(B)
    });
    assert_eq!(t.owners.owner(B).unwrap().id, "CHAT-ELSEWHERE");
    drop(other);
    eventually("claimed by the terminal", || {
        t.owners.owner(B).is_some_and(|o| o.id == tid)
    });
    t.stop(&tid);
    assert!(t.owners.owner(B).is_none());
    t.terminals.close(&tid).unwrap();
}

/// M4: a bound chat never moves onto another chat's conversation (the terminal does, §0.4).
#[test]
fn a_bound_chat_never_moves_onto_another_chats_conversation() {
    let t = env(&[]);
    let turn = |chat: &str| {
        let c = common::Collector::new();
        t.chats.send(&t.project(), chat, "ciao", c.sink()).unwrap();
        c.wait_finished(WAIT);
        eventually("turn closed", || !t.chats.is_active(chat));
    };
    let x = t.chats.create(&t.project(), Default::default()).unwrap().id;
    let y = t.chats.create(&t.project(), Default::default()).unwrap().id;
    turn(&x);
    turn(&y);
    let xid = t.conv(&x).claude_session_id.unwrap();
    let yid = t.conv(&y).claude_session_id.unwrap();
    assert_ne!(xid, yid);
    let s = Screen::default();
    let info =
        t.ct.continue_in_terminal(&t.project(), &x, 80, 24, false, s.sink())
            .unwrap();
    s.wait(PROMPT);
    let tid = info.terminal.id;
    t.command(&tid, &s, &format!("/resume {yid}"), "(resumed");
    t.line(&tid, &s, "tre");
    eventually("the terminal follows", || {
        t.record(&tid).claude_session_id.as_deref() == Some(yid.as_str())
    });
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(t.conv(&x).claude_session_id.as_deref(), Some(xid.as_str()));
    assert_eq!(t.conv(&y).claude_session_id.as_deref(), Some(yid.as_str()));
    t.ct.return_to_chat(&x).unwrap();
    assert_eq!(t.conv(&x).claude_session_id.as_deref(), Some(xid.as_str()));
}

/// M5: relinking a stopped terminal to another id puts the replaced one first in the history.
#[test]
fn relink_keeps_the_replaced_id_in_the_history() {
    let t = env(&[]);
    let (tid, s) = t.open_claude();
    let old = t.record(&tid).claude_session_id.unwrap();
    t.line(&tid, &s, "uno");
    t.command(&tid, &s, &format!("/clear {B}"), "(cleared");
    t.line(&tid, &s, "due");
    eventually("the record follows", || {
        t.record(&tid).claude_session_id.as_deref() == Some(B)
    });
    t.stop(&tid);
    t.terminals
        .relink(&tid, "3F2504E0-4F89-11D3-9A0C-0305E82C33FF", C, true);
    let r = t.record(&tid);
    assert_eq!(r.claude_session_id.as_deref(), Some(C));
    assert_eq!(r.claude_session_history(), [B.to_string(), old.clone()]);
    // The same id again: nothing changes.
    t.terminals
        .relink(&tid, "3F2504E0-4F89-11D3-9A0C-0305E82C33FF", C, true);
    assert_eq!(
        t.record(&tid).claude_session_history(),
        [B.to_string(), old]
    );
}

/// L1: an empty launch session never becomes the fallback; `/resume` alone is followed.
#[test]
fn an_empty_launch_session_is_not_kept_and_resume_alone_is_followed() {
    let t = env(&[]);
    let (tid, s) = t.open_claude();
    t.command(&tid, &s, &format!("/clear {B}"), "(cleared");
    t.line(&tid, &s, "due");
    eventually("the record follows", || {
        t.record(&tid).claude_session_id.as_deref() == Some(B)
    });
    assert!(t.record(&tid).claude_session_history().is_empty());
    t.command(&tid, &s, &format!("/resume {C}"), "(resumed");
    eventually("resume alone is followed", || {
        t.record(&tid).claude_session_id.as_deref() == Some(C)
    });
    assert_eq!(t.record(&tid).claude_session_history(), [B]);
    t.terminals.close(&tid).unwrap();
}

/// L3: hooks left by a stretch whose exit was never handled are followed by the next start.
#[test]
fn hooks_left_by_an_unhandled_exit_are_followed_by_the_next_start() {
    let t = env(&[]);
    let (tid, s) = t.open_claude();
    let old = t.record(&tid).claude_session_id.unwrap();
    t.line(&tid, &s, "uno");
    t.stop(&tid);
    // As if Cortex had quit right after a `/clear` and a line: the file is still there.
    append(&t, &tid, &[start_line(Some(B)), prompt_line(Some(B))]);
    let s2 = t.reopen(&tid);
    s2.wait(PROMPT);
    assert_eq!(arg_after(&t.last_launch(), "--resume").as_deref(), Some(B));
    assert_eq!(t.record(&tid).claude_session_history(), [old]);
    t.terminals.close(&tid).unwrap();
}

/// The pause filter (`SessionStart` only names the session): a prompt then a `SessionStart` is
/// still «working», so the idle policy never pauses it. Fails if the filter is removed.
#[test]
fn a_session_start_after_a_prompt_keeps_the_terminal_working() {
    let t = env(&[]);
    let (tid, s) = t.open_claude();
    let old = t.record(&tid).claude_session_id.unwrap();
    t.line(&tid, &s, "uno");
    // Timestamps in the past, so a `SessionStart` taken as the last event would be long idle.
    let past = |l: String| l.replace("2026-12-11T10:00:00Z", "2026-01-01T00:00:00Z");
    append(
        &t,
        &tid,
        &[past(prompt_line(Some(&old))), past(start_line(Some(B)))],
    );
    std::thread::sleep(Duration::from_millis(400));
    let mut st = t.terminals.settings();
    st.agent_idle_minutes = 1; // 200 ms here
    t.terminals.update_settings(st).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert!(t.terminals.is_running(&tid), "paused while working");
    t.terminals.close(&tid).unwrap();
}
