//! T22a (I16), T22b (I19), T31a (I31): the `bot-codex`, `bot-qwen` and `bot-grok` smokes (debug
//! builds only). A bot runs on the **fake** engine CLI (`CORTEX_CODEX_BIN` / `CORTEX_QWEN_BIN` /
//! `CORTEX_GROK_BIN`, refused unless the file says it is the fake: never the real CLI) in a `/tmp`
//! data folder, with no help from the frontend:
//! - one **scheduled** turn, on the injectable clock of the `bot-schedule` smoke (`CORTEX_FAKE_NOW`,
//!   `CORTEX_FAKE_STEP`, honored only in these modes): the schedule `0 9 * * *`, the clock a little
//!   before 9:00;
//! - one **chat** turn in the bot's chat.
//!
//! Both talk to the turn's real `cortex_*` server through the relay. Prints
//! `{"smoke":"ok","turns":2,"cortexCalls":N}` (N = `cortex_*` calls in the bot's run logs) and exits.

use crate::AppState;
use tauri::AppHandle;

#[cfg(debug_assertions)]
pub fn start(app: AppHandle) {
    std::thread::spawn(move || drive::run(app));
}

/// Release builds have no smoke modes.
#[cfg(not(debug_assertions))]
pub fn start(_app: AppHandle) {}

/// The runner may run an adapter the capability table does not let run yet
/// (`RunnerConfig::unverified_engines`): only in a `bot-codex` / `bot-qwen` / `bot-grok` smoke whose
/// engine variable points at the fake CLI. T31a: and only for a platform the table keeps off (Grok);
/// the `bot-codex` and `bot-qwen` smokes run with it off, as the app does.
#[cfg(debug_assertions)]
pub fn runs_unverified(mode: Option<&str>) -> bool {
    drive::smoke_for(mode).is_some_and(|s| {
        !crate::bots::model::capability(s.provider).runs && drive::fake_only(&s).is_ok()
    })
}

#[cfg(not(debug_assertions))]
pub fn runs_unverified(_mode: Option<&str>) -> bool {
    false
}

#[cfg(debug_assertions)]
mod drive {
    use super::*;
    use crate::bots::model::{BotAgent, PermissionMode, Provider, Schedule};
    use crate::chat::store::{ChatEvent, EventSink, ProjectRef, TurnStatus};
    use crate::error::{CortexError, CortexResult};
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use tauri::Manager;

    /// The smoke's engine: platform, the variable naming the fake, the fake's marker, the bot's name.
    pub(super) struct Smoke {
        pub(super) provider: Provider,
        bin_env: &'static str,
        marker: &'static str,
        fixture: &'static str,
        name: &'static str,
    }

    pub(super) fn smoke_for(mode: Option<&str>) -> Option<Smoke> {
        match mode {
            Some(crate::smoke::CODEX_MODE) => Some(Smoke {
                provider: Provider::Codex,
                bin_env: crate::bots::engine::ENV_CODEX_BIN,
                marker: "FAKE Codex CLI for the tests and the smokes",
                fixture: "tests/fixtures/fake-codex",
                name: "Codex smoke",
            }),
            Some(crate::smoke::QWEN_MODE) => Some(Smoke {
                provider: Provider::Qwen,
                bin_env: crate::bots::engine::ENV_QWEN_BIN,
                marker: "FAKE Qwen Code CLI for the tests and the smokes",
                fixture: "tests/fixtures/fake-qwen",
                name: "Qwen smoke",
            }),
            Some(crate::smoke::GROK_MODE) => Some(Smoke {
                provider: Provider::Grok,
                bin_env: crate::bots::engine::ENV_GROK_BIN,
                marker: "FAKE Grok Build CLI for the tests and the smokes",
                fixture: "tests/fixtures/fake-grok",
                name: "Grok smoke",
            }),
            _ => None,
        }
    }

    fn wait(timeout: Duration, f: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        f()
    }

    fn in_tmp(p: &std::path::Path) -> bool {
        p.starts_with("/tmp/") || p.starts_with("/private/tmp/")
    }

    pub fn run(app: AppHandle) {
        let state = app.state::<AppState>();
        let (line, ok) = match drive(&state) {
            Ok((turns, calls)) => {
                let ok = turns == 2 && calls >= 1;
                (
                    format!(
                        r#"{{"smoke":"{}","turns":{turns},"cortexCalls":{calls}}}"#,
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

    /// The fake CLI only: the executable must say so (never the real CLI from a smoke).
    pub(super) fn fake_only(s: &Smoke) -> CortexResult<()> {
        let bin = std::env::var(s.bin_env).unwrap_or_default();
        let text = std::fs::read_to_string(&bin).unwrap_or_default();
        if bin.is_empty() || !text.contains(s.marker) {
            return Err(CortexError::NotAvailable(format!(
                "{} must point at the fake ({})",
                s.bin_env, s.fixture
            )));
        }
        Ok(())
    }

    fn drive(state: &AppState) -> CortexResult<(usize, usize)> {
        let smoke = smoke_for(state.smoke_mode.as_deref())
            .filter(|_| in_tmp(&state.gate.path()))
            .ok_or_else(|| {
                CortexError::NotAvailable(
                    "only with CORTEX_SMOKE=bot-codex, bot-qwen or bot-grok and a data folder in /tmp".into(),
                )
            })?;
        fake_only(&smoke)?;
        let bots = Arc::clone(&state.bots);
        // The runner and the scheduler got it at launch (`smoke::engine_fake_clock_from_env`).
        let clock = bots.scheduler.fake_clock().ok_or_else(|| {
            CortexError::NotAvailable("CORTEX_FAKE_NOW is missing or unreadable".into())
        })?;
        let area = crate::projects::load(&state.gate.path(), false)
            .projects
            .into_iter()
            .next()
            .ok_or_else(|| CortexError::NotFound("No area in projects.json.".into()))?;
        let mut d = crate::bots::store::templates()
            .into_iter()
            .find(|t| t.key == "tester")
            .map(|t| t.draft)
            .ok_or_else(|| CortexError::NotFound("tester template".into()))?;
        d.name = smoke.name.into();
        d.permission_mode = PermissionMode::Ask;
        d.enabled_projects = vec![area.id.to_uppercase()];
        d.agent = BotAgent {
            provider: smoke.provider,
            model: None,
        };
        d.triggers.schedules = vec![Schedule {
            id: crate::chat::model::new_id(),
            cron: "0 9 * * *".into(),
            prompt: "Morning look. [scenario:cortex]".into(),
            enabled: true,
        }];
        let bot = bots.create(d)?.config;
        if smoke.provider == Provider::Codex {
            // I25: as the user's one `codex login` in the bot's home (the fake reads nothing).
            let home = crate::bots::engine::CodexEngine::home(&state.gate.path(), &bot.id);
            std::fs::create_dir_all(&home).map_err(|e| CortexError::io("Codex home", &e))?;
            std::fs::write(home.join(crate::bots::engine::CODEX_AUTH_FILE), "{}")
                .map_err(|e| CortexError::io("Codex sign-in", &e))?;
        }
        if smoke.provider == Provider::Grok {
            // T31a: as the user's one `grok login` in the bot's home (the fake reads nothing).
            let home = crate::bots::engine::GrokEngine::home(&state.gate.path(), &bot.id);
            let grok = home.join(".grok");
            std::fs::create_dir_all(&grok).map_err(|e| CortexError::io("Grok home", &e))?;
            std::fs::write(grok.join(crate::bots::engine::GROK_AUTH_FILE), "{}")
                .map_err(|e| CortexError::io("Grok sign-in", &e))?;
        }
        let runner = Arc::clone(&bots.runner);
        let logs = |id: &str| bots.store.logs(id);
        let idle = |id: &str| !runner.is_active(id) && !runner.is_queued(id);

        // The scheduled turn: the timer starts only now, so 9:00 is the schedule's first slot.
        bots.scheduler.spawn();
        if !wait(Duration::from_secs(15), || {
            !logs(&bot.id).is_empty() && idle(&bot.id)
        }) {
            return Err(CortexError::Conflict(format!(
                "no scheduled turn (fake clock at {})",
                clock.now().to_rfc3339()
            )));
        }

        // The chat turn.
        let dir = bots.store.dir(&bot.id)?;
        let place = ProjectRef {
            id: bot.id.clone(),
            root_path: dir.to_string_lossy().into_owned(),
        };
        let chat = bots.chats.create(&place, Default::default())?;
        let status: Arc<Mutex<Option<TurnStatus>>> = Arc::default();
        let seen = Arc::clone(&status);
        let sink: EventSink = Arc::new(move |e| {
            if let ChatEvent::Finished { status } = e {
                *seen.lock().unwrap_or_else(|e| e.into_inner()) = Some(status);
            }
        });
        bots.chats
            .send(&place, &chat.id, "Anything new? [scenario:cortex]", sink)?;
        wait(Duration::from_secs(15), || {
            status.lock().map(|s| s.is_some()).unwrap_or(false)
        });
        let finished = *status.lock().unwrap_or_else(|e| e.into_inner());
        if finished != Some(TurnStatus::Complete) {
            return Err(CortexError::Conflict(format!(
                "the chat turn ended {finished:?}"
            )));
        }
        wait(Duration::from_secs(5), || {
            logs(&bot.id).len() >= 2 && idle(&bot.id)
        });
        bots.scheduler.shutdown();

        // From the bot's run logs: how many turns, how many `cortex_*` calls, the scheduled one done.
        let texts: Vec<String> = logs(&bot.id)
            .iter()
            .filter_map(|l| std::fs::read_to_string(dir.join(l)).ok())
            .collect();
        let scheduled_ok = texts
            .iter()
            .any(|t| t.contains("· scheduled run") && t.contains("- Outcome: completed"));
        if !scheduled_ok {
            return Err(CortexError::Conflict(
                "the scheduled turn did not complete".into(),
            ));
        }
        let calls = texts
            .iter()
            .filter_map(|t| {
                t.lines()
                    .find_map(|l| l.strip_prefix("- `cortex_*` tools: "))
                    .map(|l| l.split(", ").filter(|n| n.starts_with("cortex_")).count())
            })
            .sum();
        Ok((texts.len(), calls))
    }
}
