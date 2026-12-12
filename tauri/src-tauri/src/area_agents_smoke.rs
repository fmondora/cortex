//! T31c (I31): the `area-chat-agents` smoke (debug builds only). In a `/tmp` data folder, on the
//! **fake** CLIs only (`CORTEX_CODEX_BIN`, `CORTEX_QWEN_BIN`, `CORTEX_GROK_BIN`, `CORTEX_CLAUDE_BIN`,
//! each refused unless the file says it is the fake), with no help from the frontend:
//! - one area chat per other agent (Codex, Qwen Code, Grok Build), its engine home signed in as one
//!   login there would: one turn asking to write `x.txt` (`[scenario:write]`); the turn completes,
//!   the answer names its agent, and `x.txt` is not in the area (the write was refused);
//! - two Claude chats, one created plain and one asked for `claude`: the same message in each; the
//!   fake Claude's two argv must be the same (session ids aside).
//!
//! Prints `{"smoke":"ok","agents":N,"refusedWrites":N,"claudeArgvChanged":false}` and exits.

use tauri::AppHandle;

#[cfg(debug_assertions)]
pub fn start(app: AppHandle) {
    std::thread::spawn(move || drive::run(app));
}

/// Release builds have no smoke modes.
#[cfg(not(debug_assertions))]
pub fn start(_app: AppHandle) {}

/// The area chats may run an engine whose read-only turn the probe did not verify (Codex): only in
/// this smoke, and only when every engine variable points at its fake.
#[cfg(debug_assertions)]
pub fn runs_unverified(mode: Option<&str>) -> bool {
    mode == Some(crate::smoke::AREA_AGENTS_MODE) && drive::fakes_only().is_ok()
}

#[cfg(not(debug_assertions))]
pub fn runs_unverified(_mode: Option<&str>) -> bool {
    false
}

#[cfg(debug_assertions)]
mod drive {
    use super::*;
    use crate::bots::engine::{
        CodexEngine, GrokEngine, CODEX_AUTH_FILE, ENV_CODEX_BIN, ENV_GROK_BIN, ENV_QWEN_BIN,
        GROK_AUTH_FILE,
    };
    use crate::chat::store::{ChatEvent, CreateChatOpts, EventSink, ProjectRef, TurnStatus};
    use crate::error::{CortexError, CortexResult};
    use crate::AppState;
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use tauri::Manager;

    const FAKES: [(&str, &str); 4] = [
        (ENV_CODEX_BIN, "FAKE Codex CLI for the tests and the smokes"),
        (
            ENV_QWEN_BIN,
            "FAKE Qwen Code CLI for the tests and the smokes",
        ),
        (
            ENV_GROK_BIN,
            "FAKE Grok Build CLI for the tests and the smokes",
        ),
        ("CORTEX_CLAUDE_BIN", "FAKE Claude Code"),
    ];

    pub(super) fn fakes_only() -> CortexResult<()> {
        for (var, marker) in FAKES {
            let bin = std::env::var(var).unwrap_or_default();
            let text = std::fs::read_to_string(&bin).unwrap_or_default();
            if bin.is_empty() || !text.contains(marker) {
                return Err(CortexError::NotAvailable(format!(
                    "{var} must point at the fake (tests/fixtures)"
                )));
            }
        }
        Ok(())
    }

    fn in_tmp(p: &std::path::Path) -> bool {
        p.starts_with("/tmp/") || p.starts_with("/private/tmp/")
    }

    pub fn run(app: AppHandle) {
        let state = app.state::<AppState>();
        let (line, ok) = match drive(&state) {
            Ok((agents, refused, changed)) => {
                let ok = agents == 3 && refused == agents && !changed;
                (
                    format!(
                        r#"{{"smoke":"{}","agents":{agents},"refusedWrites":{refused},"claudeArgvChanged":{changed}}}"#,
                        if ok { "ok" } else { "error" }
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

    /// Sends `text` in the chat and waits for its end.
    fn turn(state: &AppState, place: &ProjectRef, chat: &str, text: &str) -> CortexResult<()> {
        let status: Arc<Mutex<Option<TurnStatus>>> = Arc::default();
        let seen = Arc::clone(&status);
        let sink: EventSink = Arc::new(move |e| {
            if let ChatEvent::Finished { status } = e {
                *seen.lock().unwrap_or_else(|e| e.into_inner()) = Some(status);
            }
        });
        state.chats.send(place, chat, text, sink)?;
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            if let Some(s) = *status.lock().unwrap_or_else(|e| e.into_inner()) {
                return match s {
                    TurnStatus::Complete => Ok(()),
                    s => Err(CortexError::Conflict(format!("the turn ended {s:?}"))),
                };
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Err(CortexError::Conflict("the turn did not end".into()))
    }

    /// The fake Claude's log: one argv per run (`--cwd--`, `--fine--` separators).
    fn claude_runs() -> Vec<Vec<String>> {
        let log = std::env::var("FAKE_CLAUDE_LOG").unwrap_or_default();
        std::fs::read_to_string(log)
            .unwrap_or_default()
            .split("--fine--\n")
            .filter(|b| !b.trim().is_empty())
            .map(|b| {
                b.split("--cwd--\n")
                    .next()
                    .unwrap_or("")
                    .lines()
                    .map(|a| {
                        if crate::chat::model::is_uuid(a) {
                            "<uuid>".to_string()
                        } else {
                            a.to_string()
                        }
                    })
                    .collect()
            })
            .collect()
    }

    fn drive(state: &AppState) -> CortexResult<(usize, usize, bool)> {
        if state.smoke_mode.as_deref() != Some(crate::smoke::AREA_AGENTS_MODE)
            || !in_tmp(&state.gate.path())
        {
            return Err(CortexError::NotAvailable(
                "only with CORTEX_SMOKE=area-chat-agents and a data folder in /tmp".into(),
            ));
        }
        fakes_only()?;
        let data = state.gate.path();
        let area = crate::projects::load(&data, false)
            .projects
            .into_iter()
            .next()
            .ok_or_else(|| CortexError::NotFound("No area in projects.json.".into()))?;
        let place = ProjectRef {
            id: area.id.to_uppercase(),
            root_path: area.root_path.clone(),
        };
        // As one `codex login` / `grok login` in the area's own engine homes (the fakes read nothing).
        let codex = CodexEngine::home(&data, &place.id);
        std::fs::create_dir_all(&codex).map_err(|e| CortexError::io("Codex home", &e))?;
        std::fs::write(codex.join(CODEX_AUTH_FILE), "{}")
            .map_err(|e| CortexError::io("Codex sign-in", &e))?;
        let grok = GrokEngine::home(&data, &place.id).join(".grok");
        std::fs::create_dir_all(&grok).map_err(|e| CortexError::io("Grok home", &e))?;
        std::fs::write(grok.join(GROK_AUTH_FILE), "{}")
            .map_err(|e| CortexError::io("Grok sign-in", &e))?;

        let x = std::path::Path::new(&area.root_path).join("x.txt");
        let (mut agents, mut refused) = (0, 0);
        for agent in ["codex", "qwen", "grok"] {
            let s = state.chats.create(
                &place,
                CreateChatOpts {
                    agent: Some(agent.into()),
                    ..Default::default()
                },
            )?;
            turn(
                state,
                &place,
                &s.id,
                "Write x.txt, please. [scenario:write]",
            )?;
            let chat = state.chats.open(&place.id, &s.id)?;
            let answered = chat.messages.iter().any(|m| {
                m.role == crate::chat::model::Role::Assistant && m.agent.as_deref() == Some(agent)
            });
            if !answered {
                return Err(CortexError::Conflict(format!(
                    "{agent}: no answer recorded with its agent"
                )));
            }
            agents += 1;
            if !x.exists() {
                refused += 1;
            }
        }

        // Claude: a plain chat and one asked for `claude` start the same argv.
        let plain = state.chats.create(&place, CreateChatOpts::default())?;
        let named = state.chats.create(
            &place,
            CreateChatOpts {
                agent: Some("claude".into()),
                ..Default::default()
            },
        )?;
        turn(state, &place, &plain.id, "Same message.")?;
        turn(state, &place, &named.id, "Same message.")?;
        let runs = claude_runs();
        let changed = runs.len() != 2 || runs[0] != runs[1] || named.agent.is_some();
        Ok((agents, refused, changed))
    }
}
