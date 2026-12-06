//! L'esecutore vero dei giri: un turno di Claude Code per un passo di agente (come i turni delle
//! chat e dei bot: `-p`, stream-json, processo nel suo gruppo), un giro del bot (T5) per un passo
//! di bot, `/bin/sh -c` per un cancello COMMAND. Nei test e negli smoke Claude è sempre il finto
//! (`CORTEX_CLAUDE_BIN`).
//!
//! Strumenti di un passo: in lettura `Read, Glob, Grep`; con `access: edit` anche `Edit, Write`
//! (e `--permission-mode acceptEdits`), solo nel worktree del giro. **Mai Bash**: l'unica shell di
//! una pipeline sono i comandi dei cancelli COMMAND, scritti da te in `pipeline.json`.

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
/// Un turno di un passo che non finisce entro tanto viene fermato.
pub const STEP_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const OUTPUT_LIMIT: usize = 64 * 1024;

/// Un passo di bot: lo esegue chi conosce il `BotRunner` (impostato dall'app).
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

/// Il modello dell'agente solo se è un nome semplice (niente opzioni travestite).
fn clean_model(m: Option<&str>) -> Option<String> {
    let m = m?.trim();
    (!m.is_empty()
        && m != "inherit"
        && !m.starts_with('-')
        && m.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '[' | ']')))
    .then(|| m.to_string())
}

/// I permessi già dati, solo dentro la cartella di lavoro del passo: `Read(./**)`, `Edit(./**)`,
/// `Write(./**)`. Glob e Grep restano disponibili ma senza permesso preso: le regole di Read valgono
/// anche per loro, e fuori dalla cartella chiederebbero un sì che in `-p` nessuno dà.
pub fn allowed_in_workdir(tools: &[&str]) -> String {
    tools
        .iter()
        .filter(|t| !matches!(**t, "Glob" | "Grep"))
        .map(|t| format!("{t}(./**)"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `--mcp-config` vuoto (con `--strict-mcp-config`): i passi non vedono server MCP.
pub const NO_MCP: &str = r#"{"mcpServers":{}}"#;

/// Regole di divieto per `.git` (vincono sui permessi dati).
pub const GIT_DENY: [&str; 4] = [
    "Edit(./.git)",
    "Edit(./.git/**)",
    "Write(./.git)",
    "Write(./.git/**)",
];

/// Gli argomenti di Claude Code per un passo.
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
    // Il gitdir del worktree non si tocca: il controllo dopo ogni passo lo rimette comunque com'era.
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
        // Nessun server MCP: né quelli dell'utente né quelli del progetto.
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
        let bin = match chat_runner::resolve_claude(self.claude_bin.as_deref()) {
            Ok(b) => b,
            Err(s) => {
                return TurnResult {
                    ok: false,
                    text: String::new(),
                    error: Some(format!("Claude Code non trovato: {s}.")),
                }
            }
        };
        let args = step_arguments(job);
        let running = match chat_runner::spawn(
            &bin,
            &args,
            &job.cwd.to_string_lossy(),
            &self.env,
            self.kill_timeout,
        ) {
            Ok(r) => r,
            Err(e) => {
                return TurnResult {
                    ok: false,
                    text: String::new(),
                    error: Some(format!("Avvio di Claude Code non riuscito: {e}")),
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
                    error: Some("I bot non sono disponibili qui.".into()),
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

/// `/bin/sh -c <comando>` nel suo gruppo, stdout e stderr insieme (al più 64 KB conservati).
pub fn run_command(
    command: &str,
    cwd: &Path,
    timeout: Duration,
    stop: &Arc<StopToken>,
    env: &[(String, String)],
    kill_timeout: Duration,
) -> CommandResult {
    let args = vec!["-c".to_string(), command.to_string()];
    let running = match chat_runner::spawn(
        Path::new("/bin/sh"),
        &args,
        &cwd.to_string_lossy(),
        env,
        kill_timeout,
    ) {
        Ok(r) => r,
        Err(e) => {
            return CommandResult {
                code: None,
                output: format!("Avvio del comando non riuscito: {e}"),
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
