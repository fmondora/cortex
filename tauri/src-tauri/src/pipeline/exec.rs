//! The real executor of runs: a Claude Code turn for an agent step (like chat and bot turns: `-p`,
//! stream-json, process in its own group), a bot run (T5) for a bot step, `/bin/sh -c` for a COMMAND
//! gate. In the tests and smokes Claude is always the fake one (`CORTEX_CLAUDE_BIN`).
//!
//! A step's tools: for reading `Read, Glob, Grep`; with `access: edit` also `Edit, Write` (and
//! `--permission-mode acceptEdits`), only in the run's worktree. **Never Bash**: a pipeline's only
//! shell is the commands of the COMMAND gates, written by you in `pipeline.json`.

use super::model::Access;
use super::run::{CommandResult, Executor, StopToken, TurnJob, TurnResult};
use crate::bots::runner::read_turn;
use crate::chat::runner::{self as chat_runner, RunMsg};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const STEP_TOOLS_READ: [&str; 3] = ["Read", "Glob", "Grep"];
pub const STEP_TOOLS_EDIT: [&str; 5] = ["Read", "Glob", "Grep", "Edit", "Write"];
const DISALLOWED: [&str; 7] = [
    "Bash",
    "Edit",
    "Write",
    "MultiEdit",
    "NotebookEdit",
    "WebFetch",
    "WebSearch",
];
/// A step's turn that does not end within this is stopped.
pub const STEP_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const OUTPUT_LIMIT: usize = 64 * 1024;

/// A bot step: run by whoever knows the `BotRunner` (set by the app).
pub type BotBridge = Arc<dyn Fn(&TurnJob, &Arc<StopToken>) -> TurnResult + Send + Sync>;

pub struct CortexExecutor {
    pub claude_bin: Option<PathBuf>,
    pub env: Vec<(String, String)>,
    pub kill_timeout: Duration,
    pub step_timeout: Duration,
    bots: Mutex<Option<BotBridge>>,
}

impl Default for CortexExecutor {
    fn default() -> Self {
        CortexExecutor {
            claude_bin: None,
            env: vec![],
            kill_timeout: Duration::from_millis(1_500),
            step_timeout: STEP_TIMEOUT,
            bots: Mutex::new(None),
        }
    }
}

/// The agent's model only if it is a simple name (no disguised options).
fn clean_model(m: Option<&str>) -> Option<String> {
    let m = m?.trim();
    (!m.is_empty()
        && m != "inherit"
        && !m.starts_with('-')
        && m.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '[' | ']')))
    .then(|| m.to_string())
}

/// Permissions already granted, only inside the step's working folder: `Read(./**)`, `Edit(./**)`,
/// `Write(./**)`. Glob and Grep stay available but without a granted permission: Read's rules apply to
/// them too, and outside the folder they would ask for a yes that nobody gives in `-p`.
pub fn allowed_in_workdir(tools: &[&str]) -> String {
    tools
        .iter()
        .filter(|t| !matches!(**t, "Glob" | "Grep"))
        .map(|t| format!("{t}(./**)"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Empty `--mcp-config` (with `--strict-mcp-config`): steps see no MCP servers.
pub const NO_MCP: &str = r#"{"mcpServers":{}}"#;

/// Deny rules for `.git` (they win over the granted permissions).
pub const GIT_DENY: [&str; 4] = [
    "Edit(./.git)",
    "Edit(./.git/**)",
    "Write(./.git)",
    "Write(./.git/**)",
];

/// Claude Code's arguments for a step.
pub fn step_arguments(job: &TurnJob) -> Vec<String> {
    let (tools, mode): (&[&str], &str) = match job.access {
        Access::Read => (&STEP_TOOLS_READ, "default"),
        Access::Edit => (&STEP_TOOLS_EDIT, "acceptEdits"),
    };
    let mut disallowed: Vec<&str> = DISALLOWED
        .iter()
        .copied()
        .filter(|d| !tools.contains(d))
        .collect();
    // The worktree's gitdir is not touched: the check after each step puts it back as it was anyway.
    disallowed.extend(GIT_DENY);
    let mut args: Vec<String> = vec![
        "-p".into(),
        chat_runner::safe_prompt(&job.prompt),
        "--output-format".into(),
        "stream-json".into(),
        "--verbose".into(),
        "--include-partial-messages".into(),
        "--append-system-prompt".into(),
        job.system.clone(),
        "--permission-mode".into(),
        mode.into(),
        "--setting-sources".into(),
        chat_runner::USER_SETTING_SOURCES.into(),
        // No MCP server: neither the user's nor the project's.
        "--mcp-config".into(),
        NO_MCP.into(),
        "--strict-mcp-config".into(),
        "--tools".into(),
        tools.join(","),
        "--allowedTools".into(),
        allowed_in_workdir(tools),
        "--disallowedTools".into(),
        disallowed.join(" "),
    ];
    if let Some(m) = clean_model(job.model.as_deref()) {
        args.push("--model".into());
        args.push(m);
    }
    args
}

impl CortexExecutor {
    pub fn new(claude_bin: Option<PathBuf>, env: Vec<(String, String)>) -> Self {
        CortexExecutor {
            claude_bin,
            env,
            ..Default::default()
        }
    }

    pub fn set_bot_bridge(&self, b: BotBridge) {
        *self.bots.lock().unwrap_or_else(|e| e.into_inner()) = Some(b);
    }

    fn claude_turn(&self, job: &TurnJob, stop: &Arc<StopToken>) -> TurnResult {
        let mut env = self.env.clone();
        // I36: the executable and the PATH it needs, both from the shared launch environment.
        let bin = match chat_runner::resolve_claude(self.claude_bin.as_deref()).and_then(|b| {
            crate::agents::launch::apply(crate::agents::AgentKind::Claude, &b, &mut env).map(|_| b)
        }) {
            Ok(b) => b,
            Err(message) => {
                return TurnResult {
                    ok: false,
                    text: String::new(),
                    error: Some(message),
                }
            }
        };
        let args = step_arguments(job);
        let running = match chat_runner::spawn(
            &bin,
            &args,
            &job.cwd.to_string_lossy(),
            &env,
            self.kill_timeout,
        ) {
            Ok(r) => r,
            Err(e) => {
                return TurnResult {
                    ok: false,
                    text: String::new(),
                    error: Some(format!("Claude Code failed to start: {e}")),
                }
            }
        };
        let control = Arc::clone(&running.control);
        stop.on_stop(Box::new(move || control.stop()));
        let out = read_turn(running, self.step_timeout);
        TurnResult {
            ok: out.ok(),
            error: (!out.ok()).then(|| {
                out.errors
                    .first()
                    .cloned()
                    .map(|e| format!("{} ({e})", out.describe()))
                    .unwrap_or_else(|| out.describe())
            }),
            text: out.text,
        }
    }
}

impl Executor for CortexExecutor {
    fn turn(&self, job: &TurnJob, stop: &Arc<StopToken>) -> TurnResult {
        if job.bot_id.is_some() {
            let bridge = self.bots.lock().ok().and_then(|b| b.clone());
            return match bridge {
                Some(b) => b(job, stop),
                None => TurnResult {
                    ok: false,
                    text: String::new(),
                    error: Some("The bots are not available here.".into()),
                },
            };
        }
        self.claude_turn(job, stop)
    }

    fn command(
        &self,
        command: &str,
        cwd: &Path,
        timeout: Duration,
        stop: &Arc<StopToken>,
    ) -> CommandResult {
        run_command(command, cwd, timeout, stop, &self.env, self.kill_timeout)
    }
}

/// `/bin/sh -c <command>` in its own group, stdout and stderr together (at most 64 KB kept).
pub fn run_command(
    command: &str,
    cwd: &Path,
    timeout: Duration,
    stop: &Arc<StopToken>,
    env: &[(String, String)],
    kill_timeout: Duration,
) -> CommandResult {
    let (shell, args) = crate::platform::process::shell_command(command);
    let running = match chat_runner::spawn(&shell, &args, &cwd.to_string_lossy(), env, kill_timeout)
    {
        Ok(r) => r,
        Err(e) => {
            return CommandResult {
                code: None,
                output: format!("The command failed to start: {e}"),
                timed_out: false,
                stopped: false,
            }
        }
    };
    let control = Arc::clone(&running.control);
    stop.on_stop(Box::new(move || control.stop()));
    let mut out = CommandResult::default();
    let deadline = Instant::now() + timeout;
    let (mut eof, mut exited) = (false, false);
    while !(eof && exited) {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() && !out.timed_out {
            out.timed_out = true;
            running.control.stop();
        }
        let wait = if out.timed_out {
            Duration::from_secs(5)
        } else {
            left
        };
        match running.rx.recv_timeout(wait) {
            Ok(RunMsg::Line(l)) => {
                if out.output.len() < OUTPUT_LIMIT {
                    out.output.push_str(&l);
                    out.output.push('\n');
                }
            }
            Ok(RunMsg::Eof) => eof = true,
            Ok(RunMsg::Exited { code, .. }) => {
                exited = true;
                out.code = code;
            }
            Ok(RunMsg::ContinueWaiting) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if out.timed_out {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    out.stopped = stop.is_stopped();
    out
}
