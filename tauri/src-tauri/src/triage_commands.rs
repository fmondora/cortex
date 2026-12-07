//! T20b: the «To triage» commands of the Attention page, and the `checks-triage` smoke (debug builds
//! only): a bot turn calls `cortex_run_check` in a Session worktree, then a `#triage` note becomes a
//! task for the opted-in bot only.

use crate::error::{CortexError, CortexResult};
use crate::triage::TriageItem;
use crate::AppState;
use tauri::State;

/// The «To triage» items of every area (a fresh scan: new items are recorded and given to the
/// opted-in bots here too).
#[tauri::command]
pub async fn list_triage(state: State<'_, AppState>) -> CortexResult<Vec<TriageItem>> {
    let triage = std::sync::Arc::clone(&state.triage);
    tauri::async_runtime::spawn_blocking(move || Ok(triage.refresh(None)))
        .await
        .map_err(|e| CortexError::Io(format!("operation interrupted: {e}")))?
}

/// «Mark handled» on an item: recorded in `triage-state.json`, never in the note.
#[tauri::command]
pub fn mark_triage_handled(key: String, state: State<'_, AppState>) -> CortexResult<()> {
    state.triage.mark_handled(&key, crate::triage::BY_YOU)
}

/// `CORTEX_SMOKE=checks-triage` (see [`smoke::run`]).
#[cfg(debug_assertions)]
#[tauri::command]
pub async fn smoke_checks_triage(
    project_id: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    smoke::run(project_id, app, state).await
}

#[cfg(not(debug_assertions))]
#[tauri::command]
pub fn smoke_checks_triage() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T20b test exists only in debug builds".into(),
    ))
}

#[cfg(debug_assertions)]
mod smoke {
    use super::*;
    use crate::bots::model::PermissionMode;
    use crate::running::Starter;
    use crate::tasks::TaskStatus;
    use serde_json::{json, Value};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::Ordering;
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use tauri::AppHandle;

    fn in_tmp(p: &Path) -> bool {
        p.starts_with("/tmp/") || p.starts_with("/private/tmp/")
    }

    fn env_path(k: &str) -> CortexResult<PathBuf> {
        let p = std::env::var(k)
            .map(PathBuf::from)
            .map_err(|_| CortexError::NotAvailable(format!("{k} is not set")))?;
        if !in_tmp(&p) {
            return Err(CortexError::NotAvailable(format!("{k} must be under /tmp")));
        }
        Ok(p)
    }

    fn wait(timeout: Duration, f: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        f()
    }

    /// The fake Claude's answers (`FAKE_CLAUDE_MCP_OUT`), by request id.
    fn answers(out: &Path) -> std::collections::HashMap<i64, Value> {
        std::fs::read_to_string(out)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter_map(|v| Some((v.get("id")?.as_i64()?, v)))
            .collect()
    }

    fn tool_text(v: Option<&Value>) -> (bool, Value) {
        let Some(r) = v.and_then(|v| v.get("result")) else {
            return (true, Value::Null);
        };
        let is_error = r.get("isError").and_then(|e| e.as_bool()).unwrap_or(true);
        let text = r
            .pointer("/content/0/text")
            .and_then(|t| t.as_str())
            .unwrap_or("");
        (
            is_error,
            serde_json::from_str(text).unwrap_or(Value::String(text.into())),
        )
    }

    /// `CORTEX_SMOKE=checks-triage`: bots A (opted in to «To triage») and B, a Session, one bot turn
    /// with four `cortex_run_check` calls (declared in the worktree: ok; undeclared: refused; a
    /// command passed: refused; slow: timeout), then a triage refresh twice. Prints the line, exits.
    pub async fn run(
        project_id: String,
        app: AppHandle,
        state: State<'_, AppState>,
    ) -> CortexResult<()> {
        if state.smoke_mode.as_deref() != Some("checks-triage")
            || state.smoke_done.load(Ordering::SeqCst)
            || !in_tmp(&state.gate.path())
        {
            return Err(CortexError::NotAvailable(
                "only with CORTEX_SMOKE=checks-triage and a data folder in /tmp".into(),
            ));
        }
        let project = state.project_full(&project_id)?;
        let (bots, sessions, triage) = (
            Arc::clone(&state.bots),
            Arc::clone(&state.sessions),
            Arc::clone(&state.triage),
        );
        let done = Arc::clone(&state.smoke_done);
        let result = tauri::async_runtime::spawn_blocking(move || -> CortexResult<(String, bool)> {
            let mcp_in = env_path("FAKE_CLAUDE_MCP")?;
            let mcp_out = env_path("FAKE_CLAUDE_MCP_OUT")?;
            let pid = project.id.to_uppercase();
            let draft = |name: &str| {
                let mut d = crate::bots::store::templates()
                    .into_iter()
                    .find(|t| t.key == "tester")
                    .map(|t| t.draft)
                    .expect("tester template");
                d.name = name.into();
                d.permission_mode = PermissionMode::AcceptEdits;
                d.enabled_projects = vec![pid.clone()];
                d.triggers.schedules.clear();
                d
            };
            let a = bots.create(draft("Triager A"))?.config;
            let b = bots.create(draft("Triager B"))?.config;
            bots.store.modify(&a.id, |c| c.triage_input = true)?;
            // A Session with a worktree (its fake agent ends at once).
            let s = sessions.start_by(
                &pid,
                &project.name,
                &project.root_path,
                Some("Checks"),
                "prepare [scenario:ok]",
                crate::agents::AgentKind::Claude,
                None,
                Starter::User,
            )?;
            let sid = s.session.id.clone();
            sessions.wait_for_agent(&sid, Duration::from_secs(15));
            let call = |id: i64, args: Value| {
                json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": "cortex_run_check", "arguments": args } }).to_string()
            };
            let lines = [
                call(30, json!({ "projectID": pid, "sessionID": sid, "check": "test" })),
                call(31, json!({ "projectID": pid, "sessionID": sid, "check": "deploy" })),
                call(32, json!({ "projectID": pid, "sessionID": sid, "check": "test", "command": ["echo", "hi"] })),
                call(33, json!({ "projectID": pid, "sessionID": sid, "check": "slow" })),
            ];
            std::fs::write(&mcp_in, lines.join("\n") + "\n")
                .map_err(|e| CortexError::io("FAKE_CLAUDE_MCP", &e))?;
            bots.run_now(&a.id, Some("Run the checks of the Session.".into()))?;
            let runner = Arc::clone(&bots.runner);
            let idle = |id: &str| !runner.is_active(id) && !runner.is_queued(id);
            std::thread::sleep(Duration::from_millis(200));
            wait(Duration::from_secs(25), || idle(&a.id));
            let got = answers(&mcp_out);
            let (e30, r30) = tool_text(got.get(&30));
            let (e31, _) = tool_text(got.get(&31));
            let (e32, _) = tool_text(got.get(&32));
            let (e33, r33) = tool_text(got.get(&33));
            let check = if !e30
                && r30.get("status") == Some(&json!("ok"))
                && r30.get("testsPassed").is_some()
                && r30.get("testsFailed").is_some()
            {
                "ok"
            } else {
                eprintln!("check 30: {r30}");
                "error"
            };
            let refused = e31 && e32;
            let timeout = !e33 && r33.get("status") == Some(&json!("timeout"));
            if !timeout {
                eprintln!("check 33: {r33}");
            }
            // «To triage»: the tagged note becomes one task for A, never for B; twice = once. The
            // new tasks are held back a moment, so A's turn can be told to close its task with
            // `cortex_task_reply` (the only way an item becomes handled by a bot).
            let held: Arc<std::sync::Mutex<Vec<crate::tasks::Task>>> = Arc::default();
            {
                let h = Arc::clone(&held);
                triage.set_dispatch(Arc::new(move |t| {
                    h.lock().unwrap_or_else(|e| e.into_inner()).push(t.clone())
                }));
            }
            let note = triage
                .refresh(None)
                .into_iter()
                .find(|i| i.project_id == pid)
                .map(|i| PathBuf::from(&project.root_path).join(i.path));
            {
                let r = Arc::downgrade(&runner);
                triage.set_dispatch(Arc::new(move |t| {
                    if let Some(r) = r.upgrade() {
                        r.task_created(t);
                    }
                }));
            }
            let held = std::mem::take(&mut *held.lock().unwrap_or_else(|e| e.into_inner()));
            // The triage turn does not replay the checks: it replies.
            let replies: Vec<String> = held
                .iter()
                .enumerate()
                .map(|(n, t)| {
                    json!({ "jsonrpc": "2.0", "id": 40 + n as i64, "method": "tools/call", "params": { "name": "cortex_task_reply", "arguments": { "taskID": t.id, "result": "Looked at it: nothing to do." } } }).to_string()
                })
                .collect();
            let _ = std::fs::write(&mcp_in, replies.join("\n") + "\n");
            for t in &held {
                runner.task_created(t);
            }
            let before = note.as_ref().and_then(|n| std::fs::read(n).ok());
            let before_mtime = note
                .as_ref()
                .and_then(|n| std::fs::metadata(n).ok())
                .and_then(|m| m.modified().ok());
            std::thread::sleep(Duration::from_millis(300));
            wait(Duration::from_secs(15), || idle(&a.id));
            let _ = triage.refresh(None);
            std::thread::sleep(Duration::from_millis(300));
            wait(Duration::from_secs(10), || idle(&a.id));
            let triage_tasks = |bot: &str| {
                bots.tasks
                    .received(bot)
                    .into_iter()
                    .filter(|t| t.links.iter().any(|l| l.kind == crate::triage::LINK_KIND))
                    .collect::<Vec<_>>()
            };
            let (ta, tb) = (triage_tasks(&a.id), triage_tasks(&b.id));
            let handled = triage
                .refresh(None)
                .into_iter()
                .any(|i| i.handled && i.handled_by.as_deref() == Some("Triager A"));
            let after = note.as_ref().and_then(|n| std::fs::read(n).ok());
            let after_mtime = note
                .as_ref()
                .and_then(|n| std::fs::metadata(n).ok())
                .and_then(|m| m.modified().ok());
            let untouched = before.is_some() && before == after && before_mtime == after_mtime;
            let done_a = ta.iter().all(|t| t.status == TaskStatus::Done);
            let ok = check == "ok"
                && refused
                && timeout
                && ta.len() == 1
                && tb.is_empty()
                && done_a
                && handled
                && untouched;
            if !handled || !done_a {
                eprintln!("triage: handled={handled} tasksA={:?}", ta.iter().map(|t| t.status).collect::<Vec<_>>());
            }
            Ok((
                format!(
                    r#"{{"smoke":"{}","check":"{check}","refused":{refused},"timeout":{timeout},"triageTasks":{{"A":{},"B":{}}},"noteUntouched":{untouched}}}"#,
                    if ok { "ok" } else { "error" },
                    ta.len(),
                    tb.len(),
                ),
                ok,
            ))
        })
        .await
        .map_err(|e| CortexError::Io(format!("operation interrupted: {e}")))?;
        let (line, ok) = match result {
            Ok(x) => x,
            Err(e) => (
                format!(
                    r#"{{"smoke":"error","error":{}}}"#,
                    serde_json::to_string(e.message()).unwrap_or_default()
                ),
                false,
            ),
        };
        if done.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        crate::print_line(&line);
        app.exit(if ok { 0 } else { 1 });
        Ok(())
    }
}
