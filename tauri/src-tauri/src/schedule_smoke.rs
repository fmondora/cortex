//! T20c (I7): the `bot-schedule` smoke (debug builds only). The bot scheduler runs on the fake clock
//! (`CORTEX_FAKE_NOW`, `CORTEX_FAKE_STEP`) in a `/tmp` data folder with the fake Claude, with no help
//! from the frontend. Two bots: «Hourly» (`0 * * * *`, reply language Italian) and «Quiet» (`0 9 * * *`,
//! «How much it may disturb you» = urgent only, its turn proposes something in the first area).
//! The clock starts a little before 9:00; it checks:
//! - `scheduledRuns`: at 9:00 «Hourly» runs once;
//! - `secondTickRuns`: more ticks inside the same hour start nothing;
//! - `catchUpRuns`: after a jump of five hours (a sleeping Mac) exactly one catch-up run;
//! - `silentInDisturb`: «Quiet» ran and its Attention is quiet (outside the badge).
//!
//! Prints one line and exits.

use crate::AppState;
use tauri::AppHandle;

/// Starts the smoke: creates the bots, then the scheduler, then drives the clock.
#[cfg(debug_assertions)]
pub fn start(app: AppHandle) {
    std::thread::spawn(move || drive::run(app));
}

/// Release builds have no smoke modes: the scheduler as in the app.
#[cfg(not(debug_assertions))]
pub fn start(app: AppHandle) {
    use tauri::Manager;
    app.state::<AppState>().bots.scheduler.spawn();
}

#[cfg(debug_assertions)]
mod drive {
    use super::*;
    use crate::attentions::AttentionKind;
    use crate::bots::model::{BotConfig, Disturb, PermissionMode, Schedule};
    use crate::error::{CortexError, CortexResult};
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};
    use tauri::Manager;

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

    struct Outcome {
        scheduled: usize,
        second: usize,
        catch_up: usize,
        silent: bool,
    }

    pub fn run(app: AppHandle) {
        let state = app.state::<AppState>();
        let (line, ok) = match drive(&state) {
            Ok(o) => {
                let ok = o.scheduled == 1 && o.second == 0 && o.catch_up == 1 && o.silent;
                (
                    format!(
                        r#"{{"smoke":"{}","scheduledRuns":{},"secondTickRuns":{},"catchUpRuns":{},"silentInDisturb":{}}}"#,
                        if ok { "ok" } else { "error" },
                        o.scheduled,
                        o.second,
                        o.catch_up,
                        o.silent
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

    fn schedule(cron: &str, prompt: &str) -> Schedule {
        Schedule {
            id: crate::chat::model::new_id(),
            cron: cron.into(),
            prompt: prompt.into(),
            enabled: true,
        }
    }

    fn drive(state: &AppState) -> CortexResult<Outcome> {
        let refuse = |m: &str| Err(CortexError::NotAvailable(m.into()));
        if state.smoke_mode.as_deref() != Some(crate::smoke::SCHEDULE_MODE)
            || !in_tmp(&state.gate.path())
        {
            return refuse("only with CORTEX_SMOKE=bot-schedule and a data folder in /tmp");
        }
        let bots = std::sync::Arc::clone(&state.bots);
        let Some(clock) = bots.scheduler.fake_clock() else {
            return refuse("CORTEX_FAKE_NOW is missing or unreadable");
        };
        let area = crate::projects::load(&state.gate.path(), false)
            .projects
            .into_iter()
            .next()
            .ok_or_else(|| CortexError::NotFound("No area in projects.json.".into()))?;
        let make = |name: &str,
                    sch: Schedule,
                    areas: Vec<String>,
                    edit: &dyn Fn(&mut BotConfig)|
         -> CortexResult<BotConfig> {
            let mut d = crate::bots::store::templates()
                .into_iter()
                .find(|t| t.key == "tester")
                .map(|t| t.draft)
                .ok_or_else(|| CortexError::NotFound("tester template".into()))?;
            d.name = name.into();
            d.permission_mode = PermissionMode::Ask;
            d.enabled_projects = areas;
            d.triggers.schedules = vec![sch];
            let c = bots.create(d)?.config;
            bots.store.modify(&c.id, edit)
        };
        let hourly = make(
            "Hourly",
            schedule("0 * * * *", "Hourly look. [scenario:ok]"),
            vec![],
            &|c| c.reply_language = Some("it".into()),
        )?;
        let quiet = make(
            "Quiet",
            schedule("0 9 * * *", "Morning look. [scenario:bot_mcp]"),
            vec![area.id.to_uppercase()],
            &|c| c.disturb = Disturb::Urgent,
        )?;
        // The timer starts only now: the schedules are first seen at the fake start.
        bots.scheduler.spawn();
        let runner = std::sync::Arc::clone(&bots.runner);
        let runs = |id: &str| bots.store.logs(id).len();
        let idle = |id: &str| !runner.is_active(id) && !runner.is_queued(id);
        let ticks_more = |n: u64| -> CortexResult<()> {
            let from = bots.scheduler.ticks();
            if wait(Duration::from_secs(10), || {
                bots.scheduler.ticks() >= from + n
            }) {
                Ok(())
            } else {
                Err(CortexError::Conflict("the timer stopped ticking".into()))
            }
        };

        // 9:00: one run of each bot.
        wait(Duration::from_secs(15), || {
            runs(&hourly.id) >= 1 && idle(&hourly.id) && runs(&quiet.id) >= 1 && idle(&quiet.id)
        });
        let scheduled = runs(&hourly.id);
        // More ticks inside the same hour: nothing new.
        ticks_more(4)?;
        wait(Duration::from_secs(5), || idle(&hourly.id));
        let second = runs(&hourly.id) - scheduled;
        let hour = clock.now().format("%H").to_string();
        if hour != "09" {
            return Err(CortexError::Conflict(format!(
                "the fake clock left the 9 o'clock hour ({hour}) before the second-tick check"
            )));
        }

        // The Mac sleeps five hours (five slots missed): one catch-up when it wakes.
        let before = runs(&hourly.id);
        clock.jump(chrono::Duration::hours(5));
        bots.scheduler.wake();
        wait(Duration::from_secs(10), || {
            runs(&hourly.id) > before && idle(&hourly.id)
        });
        ticks_more(4)?;
        wait(Duration::from_secs(5), || idle(&hourly.id));
        let catch_up = runs(&hourly.id) - before;

        // «Quiet» ran once (its run completed) and its proposal is a quiet Attention.
        let quiet_dir = bots.store.dir(&quiet.id)?;
        let completed = bots.store.logs(&quiet.id).iter().any(|l| {
            std::fs::read_to_string(quiet_dir.join(l))
                .is_ok_and(|t| t.contains("Outcome: completed"))
        });
        let mine: Vec<_> = state
            .hub
            .attentions
            .list()
            .into_iter()
            .filter(|a| {
                a.is_open()
                    && a.bot_id
                        .as_deref()
                        .is_some_and(|b| b.eq_ignore_ascii_case(&quiet.id))
            })
            .collect();
        let silent = runs(&quiet.id) == 1
            && completed
            && mine.iter().any(|a| a.kind == AttentionKind::BotProposal)
            && mine.iter().all(|a| a.quiet);
        if second != 0 {
            eprintln!("second tick: {second} runs");
        }
        if !silent {
            eprintln!(
                "quiet bot: runs={} completed={completed} attentions={:?}",
                runs(&quiet.id),
                mine.iter().map(|a| (a.kind, a.quiet)).collect::<Vec<_>>()
            );
        }
        Ok(Outcome {
            scheduled,
            second,
            catch_up,
            silent,
        })
    }
}
