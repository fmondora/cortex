//! T22a (I16): one engine adapter per bot platform. An adapter builds the turn's argv (prompt, model,
//! working folder, read-only turn, the per-turn `cortex` MCP server and nothing else), its extra
//! environment, and parses the CLI's output into the same [`StreamEvent`]s the Claude path emits
//! (text, tool call, tool result, final result, error, session id for resume, permission denials).
//!
//! - **Claude Code** is the first implementation: its argv is exactly the pre-T22a one.
//! - **Codex** (`codex exec --json`): every flag and config key it uses was read in the installed
//!   CLI's help and is listed in `tauri/README.md` («Platforms» → «Engines»), mirrored by
//!   [`CODEX_FLAGS`] and [`CODEX_CONFIG_KEYS`]; the fake Codex of the tests accepts exactly those.
//!   Whether the turn really runs is decided by the capability table (`model.rs`), which follows the
//!   probe (`scripts/probe-engines.sh`, `engines-probe.json`).

use super::mcp::{RELAY_FLAG, SERVER_NAME, TOKEN_ENV};
use super::model::{capability, Cap, Provider};
use crate::agents::provider::DEFAULT_LOCAL_MODEL;
use crate::chat::model::{ChatPermissionDenial, DenialKind};
use crate::chat::runner as chat_runner;
use crate::chat::stream::{self, StreamEvent, StreamLine, TurnResult};
use crate::error::{CortexError, CortexResult};
use crate::mcp_registry::scope::TurnMcp;
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Claude's tools for the bot's turn: read-only plus the `cortex_*` ones.
pub const BOT_TOOLS: [&str; 3] = ["Read", "Glob", "Grep"];
pub const BOT_DISALLOWED: [&str; 7] = [
    "Bash",
    "Edit",
    "Write",
    "MultiEdit",
    "NotebookEdit",
    "WebFetch",
    "WebSearch",
];

/// The fake (tests, smokes) or a chosen Codex executable.
pub const ENV_CODEX_BIN: &str = "CORTEX_CODEX_BIN";
/// Codex's own home (`$CODEX_HOME`, named in `codex exec --help`): Cortex points it at
/// `<data>/engines/codex/<bot UUID>/`, so the user's `~/.codex` (config, MCP servers, sessions,
/// login) is never read or written by a bot turn, and two bots never share Codex's sessions or its
/// own memories (`memories_1.sqlite`, seen in the probe's home).
pub const ENV_CODEX_HOME: &str = "CODEX_HOME";
pub const CODEX_HOME_DIR: [&str; 2] = ["engines", "codex"];
/// The local provider of `--local-provider` / `model_provider` (§0 item 2: the local Ollama model).
pub const CODEX_LOCAL_PROVIDER: &str = "ollama";
/// A `cortex_*` call may run a check (`cortex_run_check`): as long as an automatic turn may last.
pub const CODEX_TOOL_TIMEOUT_SECS: u64 = 1800;

/// Every subcommand and flag the Codex adapter puts in argv (`tauri/README.md` «Engines»).
pub const CODEX_FLAGS: [&str; 11] = [
    "exec",
    "resume",
    "--json",
    "--skip-git-repo-check",
    "--ignore-user-config",
    "--oss",
    "--local-provider",
    "--sandbox",
    "-m",
    "-c",
    "--version",
];
/// Every `-c key=value` key the Codex adapter uses (`tauri/README.md` «Engines»).
pub const CODEX_CONFIG_KEYS: [&str; 6] = [
    "model_provider",
    "sandbox_mode",
    "mcp_servers.cortex.command",
    "mcp_servers.cortex.args",
    "mcp_servers.cortex.env_vars",
    "mcp_servers.cortex.tool_timeout_sec",
];

/// What every adapter gets for a turn.
pub struct TurnInput<'a> {
    /// The bot's id (Codex: its own `CODEX_HOME`).
    pub bot_id: &'a str,
    /// The user's (or the schedule's, the task's) text.
    pub prompt: &'a str,
    /// The bot's system prompt (SOUL, MEMORY, instructions, state), with the granted servers'
    /// section when the adapter attaches them.
    pub system: &'a str,
    /// Only the «Cortex state (now)» part (what a resumed Codex turn gets again).
    pub state: &'a str,
    /// The enabled areas' folders (Claude: `--add-dir`; Codex: named in the prompt, read-only).
    pub add_dirs: &'a [String],
    pub model: Option<&'a str>,
    /// `(session id, resume)`: chat turns only.
    pub session: Option<(&'a str, bool)>,
    /// The turn's MCP configuration file written by `TurnServer` (`{"mcpServers":{…,"cortex":…}}`).
    pub mcp_config: &'a Path,
    /// T18b: the granted MCP servers (Claude only, see [`Engine::grants`]).
    pub extra: &'a TurnMcp,
}

/// The process to start: arguments and extra environment (never in argv: the MCP token).
#[derive(Debug, Clone, PartialEq)]
pub struct Prepared {
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// A turn's output reader: one line → the same classification as [`stream::classify`].
pub trait LineParser: Send {
    fn classify(&mut self, line: &str) -> StreamLine;
}

pub type BoxedParser = Box<dyn LineParser>;

pub trait Engine: Send + Sync {
    fn provider(&self) -> Provider;
    /// The executable: from `env` (the runner's extra environment), then the process's
    /// environment, then the login shell PATH. `Err(full message)` if not found.
    fn resolve_bin(&self, env: &[(String, String)]) -> Result<PathBuf, String>;
    /// Argv and environment of the turn; `data_dir` for the engine's own folders.
    fn prepare(&self, t: &TurnInput, data_dir: &Path) -> CortexResult<Prepared>;
    fn parser(&self) -> BoxedParser;
    /// Attaches the granted MCP servers (T18b) besides `cortex`.
    fn grants(&self) -> bool;
}

/// The adapter of a platform whose turns run (`capability(p).runs`), or `None`.
pub fn engine_for(p: Provider) -> Option<&'static dyn Engine> {
    if !capability(p).runs {
        return None;
    }
    adapter(p)
}

/// The adapter of a platform, whether or not its turns run (tests, probe).
pub fn adapter(p: Provider) -> Option<&'static dyn Engine> {
    static CLAUDE: ClaudeEngine = ClaudeEngine;
    static CODEX: CodexEngine = CodexEngine;
    match p {
        Provider::Claude => Some(&CLAUDE),
        Provider::Codex => Some(&CODEX),
        Provider::Qwen | Provider::Grok => None,
    }
}

fn env_value(env: &[(String, String)], key: &str) -> Option<PathBuf> {
    env.iter()
        .rev()
        .find(|(k, v)| k == key && !v.is_empty())
        .map(|(_, v)| PathBuf::from(v))
        .or_else(|| {
            std::env::var_os(key)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        })
}

/* ---------- Claude Code ---------- */

pub struct ClaudeEngine;

impl Engine for ClaudeEngine {
    fn provider(&self) -> Provider {
        Provider::Claude
    }

    fn resolve_bin(&self, _env: &[(String, String)]) -> Result<PathBuf, String> {
        chat_runner::resolve_claude(None).map_err(|s| format!("Claude Code not found: {s}."))
    }

    fn prepare(&self, t: &TurnInput, _data_dir: &Path) -> CortexResult<Prepared> {
        Ok(Prepared {
            args: claude_arguments(t),
            env: vec![],
        })
    }

    fn parser(&self) -> BoxedParser {
        Box::new(ClaudeLines)
    }

    fn grants(&self) -> bool {
        true
    }
}

/// `claude -p --output-format stream-json`: the pre-T22a argv, unchanged.
pub fn claude_arguments(t: &TurnInput) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "-p".into(),
        chat_runner::safe_prompt(t.prompt),
        "--output-format".into(),
        "stream-json".into(),
        "--verbose".into(),
        "--include-partial-messages".into(),
    ];
    if let Some((sid, resume)) = t.session {
        args.push(if resume { "--resume" } else { "--session-id" }.into());
        args.push(sid.into());
    }
    let mut allowed = format!("{} mcp__{}", BOT_TOOLS.join(" "), SERVER_NAME);
    for a in &t.extra.allowed {
        allowed.push(' ');
        allowed.push_str(a);
    }
    let mut disallowed = BOT_DISALLOWED.join(" ");
    for d in &t.extra.disallowed {
        disallowed.push(' ');
        disallowed.push_str(d);
    }
    args.extend([
        "--append-system-prompt".into(),
        t.system.to_string(),
        "--permission-mode".into(),
        "default".into(),
        "--setting-sources".into(),
        chat_runner::USER_SETTING_SOURCES.into(),
        "--mcp-config".into(),
        t.mcp_config.to_string_lossy().into_owned(),
        "--strict-mcp-config".into(),
        "--tools".into(),
        BOT_TOOLS.join(","),
        "--allowedTools".into(),
        allowed,
        "--disallowedTools".into(),
        disallowed,
    ]);
    for d in t.add_dirs {
        args.push("--add-dir".into());
        args.push(d.clone());
    }
    if let Some(m) = t.model.map(str::trim).filter(|m| !m.is_empty()) {
        args.push("--model".into());
        args.push(m.into());
    }
    args
}

pub struct ClaudeLines;

impl LineParser for ClaudeLines {
    fn classify(&mut self, line: &str) -> StreamLine {
        stream::classify(line)
    }
}

/* ---------- Codex ---------- */

pub struct CodexEngine;

static LOGIN_SHELL_CODEX: OnceLock<Option<PathBuf>> = OnceLock::new();

/// The `cortex` entry of the turn's MCP configuration: command, args and token.
#[derive(Debug, Clone, PartialEq)]
pub struct CortexServer {
    pub command: String,
    pub args: Vec<String>,
    pub token: String,
}

pub fn read_cortex_server(config: &Path) -> CortexResult<CortexServer> {
    let bad = || {
        CortexError::InvalidData(format!(
            "The turn's MCP configuration has no “{SERVER_NAME}” server."
        ))
    };
    let text = std::fs::read_to_string(config)
        .map_err(|e| CortexError::io("turn MCP configuration", &e))?;
    let v: Value = serde_json::from_str(&text).map_err(|_| bad())?;
    let s = v
        .get("mcpServers")
        .and_then(|m| m.get(SERVER_NAME))
        .ok_or_else(bad)?;
    let command = s
        .get("command")
        .and_then(Value::as_str)
        .ok_or_else(bad)?
        .to_string();
    let args: Vec<String> = s
        .get("args")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let token = s
        .get("env")
        .and_then(|e| e.get(TOKEN_ENV))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if args.first().map(String::as_str) != Some(RELAY_FLAG) {
        return Err(bad());
    }
    Ok(CortexServer {
        command,
        args,
        token,
    })
}

/// A TOML basic string (a JSON string is one: same escapes).
fn toml_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

fn toml_array(items: &[String]) -> String {
    format!(
        "[{}]",
        items
            .iter()
            .map(|s| toml_str(s))
            .collect::<Vec<_>>()
            .join(",")
    )
}

/// The text Codex gets: on a new thread the bot's instructions (Codex has no system-prompt flag
/// verified, so they travel with the message), on a resumed one only the refreshed state.
pub fn codex_prompt(t: &TurnInput, resuming: bool) -> String {
    let head = if resuming {
        format!(
            "<cortex_state>\n# Cortex state (now)\n\n{}\n</cortex_state>",
            t.state.trim_end()
        )
    } else {
        let mut note = String::from(
            "\n\n# On this platform (Codex)\n\nThe turn is read-only (sandbox `read-only`): read files with read-only shell commands; write nothing. To act, use only the `cortex_*` tools.",
        );
        if !t.add_dirs.is_empty() {
            note.push_str("\nThe enabled areas' folders (read-only):\n");
            for d in t.add_dirs {
                note.push_str(&format!("- {d}\n"));
            }
        }
        format!(
            "<cortex_instructions>\n{}{}\n</cortex_instructions>",
            t.system.trim_end(),
            note.trim_end()
        )
    };
    format!("{head}\n\n{}", t.prompt)
}

impl CodexEngine {
    pub fn home(data_dir: &Path, bot_id: &str) -> PathBuf {
        CODEX_HOME_DIR
            .iter()
            .fold(data_dir.to_path_buf(), |p, s| p.join(s))
            .join(bot_id.to_uppercase())
    }

    /// Argv of a turn. Resume only once the probe confirmed it; otherwise every turn is a new thread.
    pub fn arguments(t: &TurnInput, server: &CortexServer) -> Vec<String> {
        Self::argv(t, server, capability(Provider::Codex).resume == Cap::Yes)
    }

    /// Codex keeps a thread as `sessions/<yyyy>/<mm>/<dd>/rollout-<time>-<thread id>.jsonl` under its
    /// home (seen in the probe's home): only a thread that is there is resumed. A chat whose session
    /// id is not one of this bot's Codex threads (it was a Claude bot before, or the folder went)
    /// starts a new thread instead of failing.
    pub fn has_thread(home: &Path, id: &str) -> bool {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
            return false;
        }
        let suffix = format!("-{}.jsonl", id.to_lowercase());
        fn walk(dir: &Path, depth: u8, suffix: &str) -> bool {
            let Ok(it) = std::fs::read_dir(dir) else {
                return false;
            };
            it.flatten().any(|e| {
                let p = e.path();
                match e.file_type() {
                    Ok(t) if t.is_dir() && depth > 0 => walk(&p, depth - 1, suffix),
                    Ok(t) if t.is_file() => e
                        .file_name()
                        .to_string_lossy()
                        .to_lowercase()
                        .ends_with(suffix),
                    _ => false,
                }
            })
        }
        walk(&home.join("sessions"), 3, &suffix)
    }

    /// Argv of a turn, `resume_ok` given (no file is read or written here: tests compare it to the
    /// README's list).
    pub fn argv(t: &TurnInput, server: &CortexServer, resume_ok: bool) -> Vec<String> {
        let resume = t
            .session
            .filter(|(id, r)| *r && !id.is_empty() && resume_ok)
            .map(|(id, _)| id.to_string());
        let model = t
            .model
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .unwrap_or(DEFAULT_LOCAL_MODEL);
        let mut a: Vec<String> = vec!["exec".into()];
        if resume.is_some() {
            a.push("resume".into());
        }
        a.extend(
            ["--json", "--skip-git-repo-check", "--ignore-user-config"]
                .iter()
                .map(|s| s.to_string()),
        );
        if resume.is_none() {
            a.extend(
                [
                    "--oss",
                    "--local-provider",
                    CODEX_LOCAL_PROVIDER,
                    "--sandbox",
                    "read-only",
                ]
                .iter()
                .map(|s| s.to_string()),
            );
        }
        a.push("-m".into());
        a.push(model.into());
        if resume.is_some() {
            // `exec resume` has no --oss, --local-provider nor --sandbox: the same through config.
            a.push("-c".into());
            a.push(format!("model_provider={}", toml_str(CODEX_LOCAL_PROVIDER)));
            a.push("-c".into());
            a.push(format!("sandbox_mode={}", toml_str("read-only")));
        }
        let key = |k: &str| format!("mcp_servers.{SERVER_NAME}.{k}");
        a.extend([
            "-c".into(),
            format!("{}={}", key("command"), toml_str(&server.command)),
            "-c".into(),
            format!("{}={}", key("args"), toml_array(&server.args)),
            "-c".into(),
            format!(
                "{}={}",
                key("env_vars"),
                toml_array(&[TOKEN_ENV.to_string()])
            ),
            "-c".into(),
            format!("{}={CODEX_TOOL_TIMEOUT_SECS}", key("tool_timeout_sec")),
        ]);
        let resuming = resume.is_some();
        if let Some(id) = resume {
            a.push(id);
        }
        a.push(codex_prompt(t, resuming));
        a
    }
}

impl Engine for CodexEngine {
    fn provider(&self) -> Provider {
        Provider::Codex
    }

    fn resolve_bin(&self, env: &[(String, String)]) -> Result<PathBuf, String> {
        if let Some(p) = env_value(env, ENV_CODEX_BIN) {
            return Ok(p);
        }
        chat_runner::from_login_shell("codex", &LOGIN_SHELL_CODEX).ok_or_else(|| {
            format!("Codex not found: codex (login shell PATH), or set {ENV_CODEX_BIN}.")
        })
    }

    fn prepare(&self, t: &TurnInput, data_dir: &Path) -> CortexResult<Prepared> {
        let server = read_cortex_server(t.mcp_config)?;
        if !crate::chat::model::is_uuid(t.bot_id) {
            return Err(CortexError::InvalidData(
                "Codex: the bot id is not a UUID.".into(),
            ));
        }
        let home = Self::home(data_dir, t.bot_id);
        std::fs::create_dir_all(&home).map_err(|e| CortexError::io("Codex home", &e))?;
        {
            use std::os::unix::fs::PermissionsExt;
            for d in [home.parent(), Some(home.as_path())].into_iter().flatten() {
                let _ = std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700));
            }
        }
        let known = t
            .session
            .is_some_and(|(id, resume)| resume && Self::has_thread(&home, id));
        let resume_ok = capability(Provider::Codex).resume == Cap::Yes && known;
        Ok(Prepared {
            args: Self::argv(t, &server, resume_ok),
            env: vec![
                (ENV_CODEX_HOME.into(), home.to_string_lossy().into_owned()),
                (TOKEN_ENV.into(), server.token),
            ],
        })
    }

    fn parser(&self) -> BoxedParser {
        Box::new(CodexLines::default())
    }

    fn grants(&self) -> bool {
        false
    }
}

/// `codex exec --json` (JSONL, one `{"type": …}` object per line): `thread.started`,
/// `turn.started`, `turn.completed`, `turn.failed`, `item.started|updated|completed` (items
/// `agent_message`, `reasoning`, `command_execution`, `file_change`, `mcp_tool_call`, `web_search`,
/// `todo_list`, `error`) and `error`, translated into Claude's events.
#[derive(Default)]
pub struct CodexLines {
    thread: Option<String>,
    last_text: Option<String>,
    denials: Vec<ChatPermissionDenial>,
    started: HashSet<String>,
}

const CODEX_TYPES: [&str; 8] = [
    "thread.started",
    "turn.started",
    "turn.completed",
    "turn.failed",
    "item.started",
    "item.updated",
    "item.completed",
    "error",
];

fn st<'a>(o: &'a Map<String, Value>, k: &str) -> Option<&'a str> {
    o.get(k).and_then(Value::as_str)
}

/// A refusal in Codex's words (approval policy, sandbox) or in the `cortex_*` server's.
pub fn codex_denial_text(text: &str) -> bool {
    let l = text.to_lowercase();
    stream::is_permission_denial(text)
        || ["rejected", "declined", "not approved", "denied by"]
            .iter()
            .any(|f| l.contains(f))
}

impl CodexLines {
    fn tool_name(item: &Map<String, Value>) -> String {
        match st(item, "type") {
            Some("mcp_tool_call") => format!(
                "mcp__{}__{}",
                st(item, "server").unwrap_or("?"),
                st(item, "tool").unwrap_or("?")
            ),
            Some("command_execution") => "Bash".into(),
            Some("file_change") => "Edit".into(),
            Some("web_search") => "WebSearch".into(),
            _ => "?".into(),
        }
    }

    fn input(item: &Map<String, Value>) -> Map<String, Value> {
        let mut m = Map::new();
        match st(item, "type") {
            Some("mcp_tool_call") => {
                if let Some(Value::Object(a)) = item.get("arguments") {
                    m = a.clone();
                }
            }
            Some("command_execution") => {
                m.insert(
                    "command".into(),
                    Value::String(st(item, "command").unwrap_or("").into()),
                );
            }
            Some("file_change") => {
                let path = item
                    .get("changes")
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                    .and_then(|c| c.get("path"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                m.insert("file_path".into(), Value::String(path.into()));
            }
            Some("web_search") => {
                m.insert(
                    "query".into(),
                    Value::String(st(item, "query").unwrap_or("").into()),
                );
            }
            _ => {}
        }
        m
    }

    fn tool_start(&mut self, item: &Map<String, Value>) -> Vec<StreamEvent> {
        let id = st(item, "id").unwrap_or("").to_string();
        let name = Self::tool_name(item);
        let summary = stream::tool_summary(&name, &Self::input(item));
        let mut ev = vec![];
        if self.started.insert(id.clone()) {
            ev.push(StreamEvent::ToolStarted {
                id: id.clone(),
                name: name.clone(),
            });
        }
        ev.push(StreamEvent::ToolInput { id, name, summary });
        ev
    }

    fn tool_end(&mut self, item: &Map<String, Value>) -> Vec<StreamEvent> {
        let mut ev = vec![];
        let id = st(item, "id").unwrap_or("").to_string();
        if !self.started.contains(&id) {
            ev.extend(self.tool_start(item));
        }
        let name = Self::tool_name(item);
        let status = st(item, "status").unwrap_or("completed");
        let (failed, text) = match st(item, "type") {
            Some("mcp_tool_call") => {
                let err = item
                    .get("error")
                    .and_then(|e| e.get("message"))
                    .and_then(Value::as_str);
                let result = item.get("result");
                let is_error = result
                    .and_then(|r| r.get("is_error").or_else(|| r.get("isError")))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let text = match err {
                    Some(e) => e.to_string(),
                    None => stream::text_of(result.and_then(|r| r.get("content"))),
                };
                (status == "failed" || err.is_some() || is_error, text)
            }
            Some("command_execution") => {
                let code = item.get("exit_code").and_then(Value::as_i64);
                (
                    status != "completed" || code.is_some_and(|c| c != 0),
                    st(item, "aggregated_output").unwrap_or("").to_string(),
                )
            }
            _ => (status != "completed", String::new()),
        };
        ev.push(StreamEvent::ToolResult {
            id: id.clone(),
            is_error: failed,
            preview: stream::preview_of(Some(&Value::String(text.clone()))),
        });
        if failed && (status == "declined" || codex_denial_text(&text)) {
            let detail = match name.as_str() {
                "Bash" => st(item, "command").unwrap_or("").to_string(),
                "Edit" => stream::tool_summary("Edit", &Self::input(item)),
                n if n.starts_with("mcp__") => name.clone(),
                _ => stream::tool_summary(&name, &Self::input(item)),
            };
            self.denials.push(ChatPermissionDenial {
                tool_name: name,
                tool_use_id: id.clone(),
                detail,
                kind: DenialKind::Denied,
            });
            ev.push(StreamEvent::ToolDenied { id });
        }
        ev
    }

    fn item(&mut self, ty: &str, item: &Map<String, Value>) -> Option<Vec<StreamEvent>> {
        let kind = st(item, "type")?;
        Some(match (ty, kind) {
            (
                "item.started",
                "mcp_tool_call" | "command_execution" | "file_change" | "web_search",
            ) => self.tool_start(item),
            (
                "item.completed",
                "mcp_tool_call" | "command_execution" | "file_change" | "web_search",
            ) => self.tool_end(item),
            ("item.completed", "agent_message") => {
                let text = st(item, "text").unwrap_or("").to_string();
                if text.is_empty() {
                    vec![]
                } else {
                    self.last_text = Some(text.clone());
                    vec![StreamEvent::AssistantText(text)]
                }
            }
            (
                _,
                "agent_message" | "reasoning" | "todo_list" | "error" | "mcp_tool_call"
                | "command_execution" | "file_change" | "web_search",
            ) => vec![],
            _ => return None,
        })
    }

    fn result(&mut self, is_error: bool, errors: Vec<String>) -> Vec<StreamEvent> {
        let denials = std::mem::take(&mut self.denials);
        let mut ev = vec![StreamEvent::Result(TurnResult {
            session_id: self.thread.clone(),
            subtype: if is_error { "error" } else { "success" }.into(),
            is_error,
            text: self.last_text.clone(),
            errors,
            denials: denials.clone(),
        })];
        if !denials.is_empty() {
            ev.push(StreamEvent::PermissionDenials(denials));
        }
        ev
    }
}

impl LineParser for CodexLines {
    fn classify(&mut self, line: &str) -> StreamLine {
        let trimmed = line.trim_matches(|c: char| c == ' ' || c == '\t');
        if trimmed.is_empty() {
            return StreamLine::Empty;
        }
        if !trimmed.starts_with('{') {
            return StreamLine::Plain;
        }
        let Ok(Value::Object(o)) = serde_json::from_str::<Value>(trimmed) else {
            return StreamLine::Malformed;
        };
        let Some(ty) = st(&o, "type") else {
            return StreamLine::Unknown;
        };
        if !CODEX_TYPES.contains(&ty) {
            return StreamLine::Unknown;
        }
        let events = match ty {
            "thread.started" => match st(&o, "thread_id") {
                Some(id) => {
                    self.thread = Some(id.to_string());
                    vec![StreamEvent::SessionStarted {
                        id: id.to_string(),
                        model: None,
                    }]
                }
                None => vec![],
            },
            "turn.completed" => self.result(false, vec![]),
            "turn.failed" => {
                let msg = o
                    .get("error")
                    .and_then(|e| e.get("message"))
                    .and_then(Value::as_str)
                    .unwrap_or("Codex: the turn failed.")
                    .to_string();
                self.result(true, vec![msg])
            }
            "error" => vec![StreamEvent::ApiError {
                code: String::new(),
                text: st(&o, "message").unwrap_or("Codex error.").to_string(),
            }],
            "item.started" | "item.updated" | "item.completed" => {
                let Some(item) = o.get("item").and_then(Value::as_object) else {
                    return StreamLine::Unknown;
                };
                match self.item(ty, item) {
                    Some(e) => e,
                    None => return StreamLine::Unknown,
                }
            }
            _ => vec![],
        };
        if events.is_empty() {
            StreamLine::Ignored
        } else {
            StreamLine::Events(events)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(p: &mut dyn LineParser, ls: &[&str]) -> Vec<StreamEvent> {
        ls.iter()
            .flat_map(|l| match p.classify(l) {
                StreamLine::Events(e) => e,
                _ => vec![],
            })
            .collect()
    }

    #[test]
    fn codex_text_tool_and_final() {
        let mut p = CodexLines::default();
        let ev = lines(
            &mut p,
            &[
                r#"{"type":"thread.started","thread_id":"0199a213-81c0-7800-8aa1-bbab2a035a53"}"#,
                r#"{"type":"turn.started"}"#,
                r#"{"type":"item.started","item":{"id":"item_0","type":"mcp_tool_call","server":"cortex","tool":"cortex_remember","arguments":{"text":"likes tea"},"result":null,"error":null,"status":"in_progress"}}"#,
                r#"{"type":"item.completed","item":{"id":"item_0","type":"mcp_tool_call","server":"cortex","tool":"cortex_remember","arguments":{"text":"likes tea"},"result":{"content":[{"type":"text","text":"Saved."}],"structured_content":null},"error":null,"status":"completed"}}"#,
                r#"{"type":"item.completed","item":{"id":"item_1","type":"agent_message","text":"Done."}}"#,
                r#"{"type":"turn.completed","usage":{"input_tokens":10,"cached_input_tokens":0,"output_tokens":2}}"#,
            ],
        );
        assert_eq!(
            ev[0],
            StreamEvent::SessionStarted {
                id: "0199a213-81c0-7800-8aa1-bbab2a035a53".into(),
                model: None
            }
        );
        assert!(ev.contains(&StreamEvent::ToolStarted {
            id: "item_0".into(),
            name: "mcp__cortex__cortex_remember".into()
        }));
        assert!(ev.contains(&StreamEvent::ToolResult {
            id: "item_0".into(),
            is_error: false,
            preview: "Saved.".into()
        }));
        assert!(ev.contains(&StreamEvent::AssistantText("Done.".into())));
        let StreamEvent::Result(r) = ev.last().unwrap() else {
            panic!("no result: {ev:?}")
        };
        assert!(!r.is_error);
        assert_eq!(r.text.as_deref(), Some("Done."));
        assert_eq!(
            r.session_id.as_deref(),
            Some("0199a213-81c0-7800-8aa1-bbab2a035a53")
        );
    }

    #[test]
    fn codex_failure_error_truncated_and_unknown() {
        let mut p = CodexLines::default();
        assert_eq!(
            p.classify(r#"{"type":"item.completed","item":{"id":"x","type":"agent_mess"#),
            StreamLine::Malformed
        );
        assert_eq!(
            p.classify(r#"{"type":"session.weird"}"#),
            StreamLine::Unknown
        );
        assert_eq!(
            p.classify("2026-12-08 WARN codex_core: x"),
            StreamLine::Plain
        );
        assert_eq!(p.classify(""), StreamLine::Empty);
        assert_eq!(
            p.classify(r#"{"type":"turn.started"}"#),
            StreamLine::Ignored
        );
        let ev = lines(
            &mut p,
            &[
                r#"{"type":"error","message":"model not found"}"#,
                r#"{"type":"turn.failed","error":{"message":"model not found"}}"#,
            ],
        );
        assert_eq!(
            ev[0],
            StreamEvent::ApiError {
                code: String::new(),
                text: "model not found".into()
            }
        );
        let StreamEvent::Result(r) = &ev[1] else {
            panic!()
        };
        assert!(r.is_error);
        assert_eq!(r.errors, vec!["model not found".to_string()]);
    }

    #[test]
    fn codex_denials_map_to_structured_denials() {
        let mut p = CodexLines::default();
        let ev = lines(
            &mut p,
            &[
                r#"{"type":"item.completed","item":{"id":"c1","type":"command_execution","command":"rm -rf x","aggregated_output":"","exit_code":null,"status":"declined"}}"#,
                r#"{"type":"item.completed","item":{"id":"m1","type":"mcp_tool_call","server":"cortex","tool":"cortex_start_chat","arguments":{},"result":{"content":[{"type":"text","text":"This action requires approval: propose it with cortex_propose."}],"is_error":true},"error":null,"status":"failed"}}"#,
                r#"{"type":"item.completed","item":{"id":"m2","type":"mcp_tool_call","server":"cortex","tool":"cortex_search","arguments":{"query":"x"},"result":{"content":[{"type":"text","text":"no results"}]},"error":null,"status":"completed"}}"#,
                r#"{"type":"turn.completed","usage":{}}"#,
            ],
        );
        assert!(ev.contains(&StreamEvent::ToolDenied { id: "c1".into() }));
        assert!(ev.contains(&StreamEvent::ToolDenied { id: "m1".into() }));
        assert!(!ev.contains(&StreamEvent::ToolDenied { id: "m2".into() }));
        let Some(StreamEvent::PermissionDenials(d)) = ev.last() else {
            panic!("{ev:?}")
        };
        assert_eq!(d.len(), 2);
        assert_eq!(
            (d[0].tool_name.as_str(), d[0].detail.as_str()),
            ("Bash", "rm -rf x")
        );
        assert_eq!(d[1].tool_name, "mcp__cortex__cortex_start_chat");
        assert_eq!(d[1].kind, DenialKind::Denied);
    }
}
