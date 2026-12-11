//! T29a (I30): the `terminal-resume-latest` smoke (debug builds only). On the **fake** Claude
//! (`CORTEX_CLAUDE_BIN`, refused unless the file says it is the fake: never the real `claude`), in a
//! `/tmp` data folder, with no help from the frontend:
//! - a Claude terminal: a line, `/clear` (the fake fires `SessionStart` `clear` with a new id), a
//!   line; the idle policy pauses it (the fixture's 5 «minutes» last 400 ms each in this mode, see
//!   [`crate::smoke::terminal_config`]); «Reopen» must launch `--resume <new id>`;
//! - a chat: a turn, «Continue in terminal», a line, `/clear`, a line, «Back to chat», a turn: that
//!   turn must launch `--resume <new id>`.
//!
//! Prints `{"smoke":"ok","terminalResume":"new","chatResume":"new","fallbackToContinue":0}` (`new`,
//! `old` or `other`: which id the launch resumed; the last number counts `--continue` launches) and
//! exits.

use tauri::AppHandle;

#[cfg(debug_assertions)]
pub fn start(app: AppHandle) {
    std::thread::spawn(move || drive::run(app));
}

/// Release builds have no smoke modes.
#[cfg(not(debug_assertions))]
pub fn start(_app: AppHandle) {}

#[cfg(debug_assertions)]
mod drive {
    use super::*;
    use crate::chat::model::ChatWorkspace;
    use crate::chat::store::{ChatEvent, EventSink, ProjectRef, TurnStatus};
    use crate::claude_session::hooks;
    use crate::error::{CortexError, CortexResult};
    use crate::terminal::model::{StopReason, TerminalProgram};
    use crate::terminal::store::Sink;
    use crate::AppState;
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::{Duration, Instant};
    use tauri::Manager;

    /// The fake's prompt ends with this (nothing else it prints does).
    const PROMPT: &str = "> ";
    const WAIT: Duration = Duration::from_secs(10);
    /// The fake Claude's own words (its first lines): never the real CLI.
    const FAKE_MARKER: &str = "FAKE Claude Code";

    struct Report {
        terminal: &'static str,
        chat: &'static str,
        continues: usize,
    }

    pub fn run(app: AppHandle) {
        let state = app.state::<AppState>();
        let mut opened = vec![];
        let result = drive(&state, &mut opened);
        // No fake process is left behind (stopped terminals stay, with their record on disk).
        for id in opened.iter().filter(|id| state.terminals.is_running(id)) {
            let _ = state.terminals.close(id);
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while state.terminals.live_count() > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let (line, ok) = match result {
            Ok(r) => {
                let ok = r.terminal == "new" && r.chat == "new" && r.continues == 0;
                (
                    format!(
                        r#"{{"smoke":"{}","terminalResume":"{}","chatResume":"{}","fallbackToContinue":{}}}"#,
                        if ok { "ok" } else { "error" },
                        r.terminal,
                        r.chat,
                        r.continues
                    ),
                    ok,
                )
            }
            Err(e) => (
                format!(
                    r#"{{"smoke":"error","error":{}}}"#,
                    serde_json::to_string(e.message()).unwrap_or_default()
                ),
                false,
            ),
        };
        if state.smoke_done.swap(true, Ordering::SeqCst) {
            return;
        }
        crate::print_line(&line);
        app.exit(if ok { 0 } else { 1 });
    }

    fn in_tmp(p: &std::path::Path) -> bool {
        p.starts_with("/tmp/") || p.starts_with("/private/tmp/")
    }

    /// What one process printed, and a wait on it.
    #[derive(Clone, Default)]
    struct Screen(Arc<(Mutex<String>, Condvar)>);

    impl Screen {
        fn sink(&self) -> Sink {
            let s = self.clone();
            Arc::new(move |b| {
                let (m, cv) = &*s.0;
                m.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push_str(&String::from_utf8_lossy(&b));
                cv.notify_all();
            })
        }
        fn text(&self) -> String {
            self.0 .0.lock().unwrap_or_else(|e| e.into_inner()).clone()
        }
        fn count(&self, needle: &str) -> usize {
            self.text().matches(needle).count()
        }
        fn wait(&self, needle: &str, n: usize) -> CortexResult<()> {
            let (m, cv) = &*self.0;
            let deadline = Instant::now() + WAIT;
            let mut g = m.lock().unwrap_or_else(|e| e.into_inner());
            while g.matches(needle).count() < n {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(CortexError::Conflict(format!(
                        "«{needle}» not seen in the terminal"
                    )));
                }
                g = cv
                    .wait_timeout(g, left)
                    .unwrap_or_else(|e| e.into_inner())
                    .0;
            }
            Ok(())
        }
    }

    fn wait(limit: Duration, f: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        f()
    }

    /// The fake's launches (one argv per launch).
    fn launches() -> Vec<Vec<String>> {
        let log = std::env::var("FAKE_CLAUDE_LOG")
            .ok()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default();
        log.split("--fine--\n")
            .filter(|b| !b.trim().is_empty())
            .map(|b| {
                b.split("--cwd--\n")
                    .next()
                    .unwrap_or("")
                    .lines()
                    .map(String::from)
                    .collect()
            })
            .collect()
    }

    fn after(args: &[String], flag: &str) -> Option<String> {
        args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
    }

    fn which(resumed: Option<String>, new: &str, old: &str) -> &'static str {
        match resumed {
            Some(r) if r.eq_ignore_ascii_case(new) => "new",
            Some(r) if r.eq_ignore_ascii_case(old) => "old",
            _ => "other",
        }
    }

    /// A line typed in the terminal; then its echo and its Stop hook line.
    fn line(state: &AppState, tid: &str, s: &Screen, text: &str) -> CortexResult<()> {
        let echo = format!("eco: {text}");
        let n = s.count(&echo);
        state.terminals.write(tid, format!("{text}\r").as_bytes())?;
        s.wait(&echo, n + 1)?;
        let turns = hooks::turns_path(&state.gate.path(), tid);
        let stop = format!("\"last_assistant_message\":\"{echo}\"");
        if !wait(WAIT, || {
            std::fs::read_to_string(&turns).is_ok_and(|t| t.contains(&stop))
        }) {
            return Err(CortexError::Conflict(format!("no Stop hook for «{text}»")));
        }
        Ok(())
    }

    /// `/clear` in the fake: the id of the new session, as it prints it.
    fn clear(state: &AppState, tid: &str, s: &Screen) -> CortexResult<String> {
        let n = s.count("(cleared: ");
        let prompts = s.count(PROMPT);
        state.terminals.write(tid, b"/clear\r")?;
        s.wait("(cleared: ", n + 1)?;
        // The fake prints the id and its prompt at once: the prompt means the id is all there.
        s.wait(PROMPT, prompts + 1)?;
        let text = s.text();
        let id = text
            .rsplit("(cleared: ")
            .next()
            .and_then(|t| t.split(')').next())
            .unwrap_or("")
            .trim()
            .to_string();
        if !crate::chat::model::is_uuid(&id) {
            return Err(CortexError::Conflict(format!("/clear gave «{id}»")));
        }
        Ok(id)
    }

    fn turn(state: &AppState, place: &ProjectRef, chat: &str, text: &str) -> CortexResult<()> {
        let status: Arc<Mutex<Option<TurnStatus>>> = Arc::default();
        let seen = Arc::clone(&status);
        let sink: EventSink = Arc::new(move |e| {
            if let ChatEvent::Finished { status } = e {
                *seen.lock().unwrap_or_else(|e| e.into_inner()) = Some(status);
            }
        });
        state.chats.send(place, chat, text, sink)?;
        wait(WAIT, || status.lock().map(|s| s.is_some()).unwrap_or(false));
        wait(WAIT, || !state.chats.is_active(chat));
        let finished = *status.lock().unwrap_or_else(|e| e.into_inner());
        if finished != Some(TurnStatus::Complete) {
            return Err(CortexError::Conflict(format!(
                "the chat turn ended {finished:?}"
            )));
        }
        Ok(())
    }

    fn drive(state: &AppState, opened: &mut Vec<String>) -> CortexResult<Report> {
        if state.smoke_mode.as_deref() != Some(crate::smoke::RESUME_LATEST_MODE)
            || !in_tmp(&state.gate.path())
        {
            return Err(CortexError::NotAvailable(
                "only with CORTEX_SMOKE=terminal-resume-latest and a data folder in /tmp".into(),
            ));
        }
        let bin = std::env::var("CORTEX_CLAUDE_BIN").unwrap_or_default();
        if bin.is_empty() || !std::fs::read_to_string(&bin).is_ok_and(|t| t.contains(FAKE_MARKER)) {
            return Err(CortexError::NotAvailable(
                "CORTEX_CLAUDE_BIN must point at the fake Claude (tests/fixtures/fake-claude)"
                    .into(),
            ));
        }
        let area = crate::projects::load(&state.gate.path(), false)
            .projects
            .into_iter()
            .next()
            .ok_or_else(|| CortexError::NotFound("No area in projects.json.".into()))?;
        let place = ProjectRef {
            id: area.id.clone(),
            root_path: area.root_path.clone(),
        };
        let terminals = Arc::clone(&state.terminals);

        // 1. A Claude terminal: a line, `/clear`, a line, paused by the idle policy, reopened.
        let s = Screen::default();
        let info = terminals.open(
            &place,
            TerminalProgram::Claude,
            ChatWorkspace::default(),
            80,
            24,
            true,
            s.sink(),
        )?;
        let tid = info.terminal.id.clone();
        opened.push(tid.clone());
        let old = info.terminal.claude_session_id.clone().unwrap_or_default();
        s.wait(PROMPT, 1)?;
        line(state, &tid, &s, "one")?;
        let new = clear(state, &tid, &s)?;
        line(state, &tid, &s, "two")?;
        if !wait(Duration::from_secs(20), || {
            terminals.record(&tid).and_then(|r| r.stop_reason) == Some(StopReason::Idle)
        }) {
            return Err(CortexError::Conflict(
                "the terminal was not paused by the idle policy".into(),
            ));
        }
        let record = terminals.record(&tid);
        eprintln!(
            "terminal-resume-latest: paused · record {:?} · history {:?}",
            record.as_ref().and_then(|r| r.claude_session_id.clone()),
            record
                .map(|r| r.claude_session_history())
                .unwrap_or_default()
        );
        let s2 = Screen::default();
        terminals.reopen(&place, &tid, 80, 24, true, s2.sink())?;
        s2.wait(PROMPT, 1)?;
        let last = launches()
            .into_iter()
            .rfind(|a| !a.iter().any(|x| x == "-p"))
            .unwrap_or_default();
        let terminal = which(after(&last, "--resume"), &new, &old);
        let _ = terminals.close(&tid);

        // 2. The same in a chat's live terminal (no idle pause there: «Back to chat» closes it).
        let mut settings = terminals.settings();
        settings.agent_idle_minutes = 0;
        terminals.update_settings(settings)?;
        let chat = state.chats.create(&place, Default::default())?.id;
        turn(state, &place, &chat, "hello")?;
        let chat_old = state
            .chats
            .open(&place.id, &chat)?
            .claude_session_id
            .unwrap_or_default();
        let s3 = Screen::default();
        let info =
            state
                .chat_terminals
                .continue_in_terminal(&place, &chat, 80, 24, true, s3.sink())?;
        opened.push(info.terminal.id.clone());
        let tid2 = info.terminal.id;
        s3.wait(PROMPT, 1)?;
        line(state, &tid2, &s3, "one")?;
        let chat_new = clear(state, &tid2, &s3)?;
        line(state, &tid2, &s3, "two")?;
        state.chat_terminals.return_to_chat(&chat)?;
        turn(state, &place, &chat, "again")?;
        let last = launches()
            .into_iter()
            .rfind(|a| a.iter().any(|x| x == "-p"))
            .unwrap_or_default();
        let chat_resume = which(after(&last, "--resume"), &chat_new, &chat_old);
        let c = state.chats.open(&place.id, &chat)?;
        let via = c
            .messages
            .iter()
            .filter(|m| m.via.as_deref() == Some(hooks::VIA_TERMINAL))
            .count();
        eprintln!("terminal-resume-latest: chat turns from the terminal {via} (4 expected)");
        if via != 4 {
            return Err(CortexError::Conflict(format!(
                "the chat got {via} terminal turns, 4 expected (both conversations)"
            )));
        }
        let continues = launches()
            .iter()
            .filter(|a| a.iter().any(|x| x == "--continue"))
            .count();
        Ok(Report {
            terminal,
            chat: chat_resume,
            continues,
        })
    }
}
