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
//! - **Qwen Code** (T22b, `qwen -p … --output-format stream-json`): the same rules, its flags in
//!   [`QWEN_FLAGS`] and its environment in [`QWEN_ENV`] (README «Engines»). Its stream-json is
//!   Claude-shaped, so [`QwenLines`] reuses Claude's reader and only maps what differs.
//! - **Grok Build** (T31a, `grok -p … --output-format stream-json`): flags read in the installed
//!   CLI's `grok --help`, stream and config read in the docs it ships (README «Engines»), in
//!   [`GROK_FLAGS`] and [`GROK_ENV`]; [`GrokLines`] reads its own stream-json lines.
//!
//! T31c: the same adapters run an area chat's turn on another agent ([`TurnInput::area_chat`]): the
//! area is the owner (its own engine home), the working folder is the area's (or a Session's
//! worktree), and there is no MCP server ([`TurnInput::mcp_config`] `None`).

use super::mcp::{RELAY_FLAG, SERVER_NAME, TOKEN_ENV};
use super::model::{capability, Cap, Provider};
use crate::agents::provider::{DEFAULT_LOCAL_MODEL, OLLAMA_BASE_URL};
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
/// Codex's sign-in in its home (`codex login` writes it there). A Codex bot works with your OpenAI
/// account (ChatGPT or API key), signed in once per bot in the bot's own home: Cortex only checks it is
/// there, it never reads, copies or writes it.
pub const CODEX_AUTH_FILE: &str = "auth.json";
/// The provider of a Codex bot's threads (I25): OpenAI, Codex's built-in default.
pub const CODEX_PROVIDER: &str = "openai";
/// Codex also signs in with an API key from the environment (`codex exec`): its presence counts.
pub const CODEX_API_KEY_ENV: &str = "CODEX_API_KEY";
/// A `cortex_*` call may run a check (`cortex_run_check`): as long as an automatic turn may last.
pub const CODEX_TOOL_TIMEOUT_SECS: u64 = 1800;

/// Every subcommand and flag the Codex adapter puts in argv (`tauri/README.md` «Engines»).
pub const CODEX_FLAGS: [&str; 9] = [
    "exec",
    "resume",
    "--json",
    "--skip-git-repo-check",
    "--ignore-user-config",
    "--sandbox",
    "-m",
    "-c",
    "--version",
];
/// Every `-c key=value` key the Codex adapter uses (`tauri/README.md` «Engines»).
pub const CODEX_CONFIG_KEYS: [&str; 5] = [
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
    /// T31c: `None` for an area chat's turn on another agent: no MCP server at all.
    pub mcp_config: Option<&'a Path>,
    /// T18b: the granted MCP servers (Claude only, see [`Engine::grants`]).
    pub extra: &'a TurnMcp,
    /// T22b: the turn's working folder (`bots/<slug>/`; Qwen: its `HOME` and its session key).
    pub cwd: &'a Path,
    /// T31c: an area chat's turn (the owner is the area, `bot_id` holds its id): read-only, no MCP
    /// server, the wording of the platform note and of the sign-in hint is the area's.
    pub area_chat: bool,
}

impl TurnInput<'_> {
    /// The turn's MCP file, which every bot turn has (`Err` for an area chat's turn).
    fn mcp_file(&self) -> CortexResult<&Path> {
        self.mcp_config
            .ok_or_else(|| CortexError::InvalidData("The turn has no MCP configuration.".into()))
    }

    /// Who the engine's home belongs to, in words.
    fn owner_words(&self) -> &'static str {
        if self.area_chat {
            "this area's chats"
        } else {
            "this bot"
        }
    }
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
    /// T22b: environment that depends on the executable found (Qwen Code is a Node script: the
    /// folder it was found in, where its `node` is, goes first in `PATH`).
    fn launch_env(&self, _bin: &Path) -> Vec<(String, String)> {
        vec![]
    }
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
    static QWEN: QwenEngine = QwenEngine;
    static GROK: GrokEngine = GrokEngine;
    match p {
        Provider::Claude => Some(&CLAUDE),
        Provider::Codex => Some(&CODEX),
        Provider::Qwen => Some(&QWEN),
        Provider::Grok => Some(&GROK),
    }
}

/// An engine's session id as Cortex accepts it in a file name (UUID-like: hex digits and dashes).
fn session_like(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// A file under `dir`, at most `depth` folders down, whose lowercased name satisfies `f` (an
/// engine's own session files; symlinks are not followed).
fn find_file(dir: &Path, depth: u8, f: &dyn Fn(&str) -> bool) -> Option<PathBuf> {
    let it = std::fs::read_dir(dir).ok()?;
    it.flatten().find_map(|e| match e.file_type() {
        Ok(t) if t.is_dir() && depth > 0 => find_file(&e.path(), depth - 1, f),
        Ok(t) if t.is_file() && f(&e.file_name().to_string_lossy().to_lowercase()) => {
            Some(e.path())
        }
        _ => None,
    })
}

/// The provider a Codex thread was recorded with: `payload.model_provider` of its first line
/// (`session_meta`, seen in a bot's home). Only that line is read.
fn codex_thread_provider(rollout: &Path) -> Option<String> {
    use std::io::{BufRead, Read};
    let f = std::fs::File::open(rollout).ok()?;
    let mut line = String::new();
    std::io::BufReader::new(f.take(1 << 20))
        .read_line(&mut line)
        .ok()?;
    let v: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
    v.pointer("/payload/model_provider")
        .and_then(|p| p.as_str())
        .map(str::to_string)
}

/// An engine's own home: `<data>/engines/<engine>/<bot UUID>/`, `0700`.
fn engine_home(data_dir: &Path, dirs: &[&str], bot_id: &str) -> PathBuf {
    dirs.iter()
        .fold(data_dir.to_path_buf(), |p, s| p.join(s))
        .join(bot_id.to_uppercase())
}

fn make_engine_home(home: &Path, what: &str) -> CortexResult<()> {
    std::fs::create_dir_all(home).map_err(|e| CortexError::io(what, &e))?;
    for d in [home.parent(), Some(home)].into_iter().flatten() {
        let _ = crate::platform::fs_safety::make_private_dir(d);
    }
    Ok(())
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
    ]);
    if let Some(c) = t.mcp_config {
        args.extend([
            "--mcp-config".into(),
            c.to_string_lossy().into_owned(),
            "--strict-mcp-config".into(),
        ]);
    }
    args.extend([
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

/// T33b: what a bot's own Full turn may never write with Edit/Write: the files of its folder that are
/// Cortex's record of the bot (its limits, prompt, memory, history, chats, run state) and the settings
/// Claude Code could load from it.
pub const BOT_CONTROL_FILES: [&str; 10] = [
    "bot.json",
    "SOUL.md",
    "MEMORY.md",
    ".stato.json",
    "istruzioni/**",
    "registro/**",
    "chats/**",
    ".history/**",
    ".claude/**",
    "CLAUDE.md",
];

/// T33b: the permission rules of a bot's own Full chat turn (`--settings`). Allowed: `cortex` and the
/// granted servers' allowed tools (without them a headless turn would refuse the bot's own
/// `cortex_*` tools). Denied: a read-only grant's other tools; Edit and Write on the bot's control
/// files (`bot_dir`), on every enabled area's folder (`areas`): areas stay read-only, as before
/// (edits go through a Session or an area chat), and on Cortex's own data (`cortex`: its top-level
/// files, chats, other bots' folders, turn sockets). A rule's `//` prefix is an absolute path.
pub fn claude_full_rules(
    extra: &TurnMcp,
    bot_dir: &Path,
    areas: &[String],
    cortex: &[String],
) -> (Vec<String>, Vec<String>) {
    let mut allow = vec![format!("mcp__{SERVER_NAME}")];
    allow.extend(extra.allowed.iter().cloned());
    let mut deny = extra.disallowed.clone();
    let dir = bot_dir.to_string_lossy();
    let dir = dir.trim_end_matches('/');
    let mut paths: Vec<String> = BOT_CONTROL_FILES
        .iter()
        .map(|f| format!("{dir}/{f}"))
        .collect();
    paths.extend(
        areas
            .iter()
            .map(|a| format!("{}/**", a.trim_end_matches('/'))),
    );
    paths.extend(cortex.iter().cloned());
    for p in paths {
        for tool in ["Edit", "Write"] {
            deny.push(format!("{tool}(/{p})"));
        }
    }
    (allow, deny)
}

/// T33b: a bot's own chat turn in Full (only a Claude Code bot in «Full access»): the T33 rule, no
/// `--tools`, `--allowedTools`, `--disallowedTools` or `--permission-mode`, so the user's Claude
/// Code settings decide the built-in tools and the permission mode, as in a terminal. Like an area
/// chat's Full (T33 review) it keeps `--setting-sources user`: here also because the bot's folder is
/// not the user's project, and settings the bot could write there (`.claude/settings.local.json`)
/// must never be loaded. What stays
/// the bot's: its system prompt, its working folder (the cwd), the enabled areas' folders
/// (`--add-dir`, still read-only), its MCP servers only (`--mcp-config` + `--strict-mcp-config`) and
/// `settings` (the rules of [`claude_full_rules`]).
pub fn claude_full_arguments(t: &TurnInput, settings: &Path) -> Vec<String> {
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
    args.extend([
        "--append-system-prompt".into(),
        t.system.to_string(),
        "--setting-sources".into(),
        chat_runner::USER_SETTING_SOURCES.into(),
    ]);
    if let Some(c) = t.mcp_config {
        args.extend([
            "--mcp-config".into(),
            c.to_string_lossy().into_owned(),
            "--strict-mcp-config".into(),
        ]);
    }
    args.extend(["--settings".into(), settings.to_string_lossy().into_owned()]);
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
        let mut note = String::from(if t.area_chat {
            "\n\n# On this platform (Codex)\n\nThis chat is read-only (sandbox `read-only`): read files with read-only shell commands; write nothing."
        } else {
            "\n\n# On this platform (Codex)\n\nThe turn is read-only (sandbox `read-only`): read files with read-only shell commands; write nothing. To act, use only the `cortex_*` tools."
        });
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
        engine_home(data_dir, &CODEX_HOME_DIR, bot_id)
    }

    /// The bot's Codex is signed in: `codex login` left its file in the bot's home (only its presence
    /// is checked).
    pub fn signed_in(home: &Path) -> bool {
        home.join(CODEX_AUTH_FILE).is_file()
            || std::env::var_os(CODEX_API_KEY_ENV).is_some_and(|v| !v.is_empty())
    }

    /// What to do when it is not: one `codex login` with the bot's home, in a terminal.
    pub fn sign_in_hint(home: &Path) -> String {
        Self::sign_in_hint_for(home, "this bot")
    }

    /// T31c: the same for another owner (an area's chats).
    pub fn sign_in_hint_for(home: &Path, owner: &str) -> String {
        format!(
            "Codex is not signed in for {owner}. Once, in a terminal: CODEX_HOME='{}' codex login (your OpenAI account, ChatGPT or API key).",
            home.display()
        )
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
        if !session_like(id) {
            return false;
        }
        let suffix = format!("-{}.jsonl", id.to_lowercase());
        // I25: a thread recorded on the local Ollama model (before Codex bots moved to OpenAI) is not
        // resumed: `exec resume` would keep its provider. The chat starts a new thread on OpenAI.
        find_file(&home.join("sessions"), 3, &|name| name.ends_with(&suffix))
            .is_some_and(|f| codex_thread_provider(&f).is_none_or(|p| p == CODEX_PROVIDER))
    }

    /// Argv of a turn, `resume_ok` given (no file is read or written here: tests compare it to the
    /// README's list). T31c: `server` `None` (an area chat) leaves out every MCP key.
    pub fn argv(t: &TurnInput, server: &CortexServer, resume_ok: bool) -> Vec<String> {
        Self::argv_with(t, Some(server), resume_ok)
    }

    pub fn argv_with(t: &TurnInput, server: Option<&CortexServer>, resume_ok: bool) -> Vec<String> {
        let resume = t
            .session
            .filter(|(id, r)| *r && !id.is_empty() && resume_ok)
            .map(|(id, _)| id.to_string());
        // OpenAI's models through your account: no model in `bot.json` = Codex's own default. The
        // local default a Codex bot got saved with before I25 is not an OpenAI model: dropped too.
        let model = t
            .model
            .map(str::trim)
            .filter(|m| !m.is_empty() && *m != DEFAULT_LOCAL_MODEL);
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
            a.extend(["--sandbox", "read-only"].iter().map(|s| s.to_string()));
        }
        if let Some(m) = model {
            a.push("-m".into());
            a.push(m.into());
        }
        if resume.is_some() {
            // `exec resume` has no --sandbox: the same through config.
            a.push("-c".into());
            a.push(format!("sandbox_mode={}", toml_str("read-only")));
        }
        let key = |k: &str| format!("mcp_servers.{SERVER_NAME}.{k}");
        if let Some(server) = server {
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
        }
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
        let server = match t.area_chat {
            true => None,
            false => Some(read_cortex_server(t.mcp_file()?)?),
        };
        if !crate::chat::model::is_uuid(t.bot_id) {
            return Err(CortexError::InvalidData(
                "Codex: the bot id is not a UUID.".into(),
            ));
        }
        let home = Self::home(data_dir, t.bot_id);
        make_engine_home(&home, "Codex home")?;
        if !Self::signed_in(&home) {
            // Without it Codex retries a 401 five times (~20 s) and fails with an HTTP message.
            return Err(CortexError::NotAvailable(Self::sign_in_hint_for(
                &home,
                t.owner_words(),
            )));
        }
        let known = t
            .session
            .is_some_and(|(id, resume)| resume && Self::has_thread(&home, id));
        let resume_ok = capability(Provider::Codex).resume == Cap::Yes && known;
        let mut env = vec![(ENV_CODEX_HOME.into(), home.to_string_lossy().into_owned())];
        let args = Self::argv_with(t, server.as_ref(), resume_ok);
        if let Some(server) = server {
            env.push((TOKEN_ENV.into(), server.token));
        }
        Ok(Prepared { args, env })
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

/* ---------- Qwen Code ---------- */

/// The fake (tests, smokes) or a chosen Qwen Code executable.
pub const ENV_QWEN_BIN: &str = "CORTEX_QWEN_BIN";
/// Qwen Code's own home (`$QWEN_HOME`, «Config files remain at ~/.qwen (or QWEN_HOME if set)» in the
/// settings schema shipped with the CLI): Cortex points it at `<data>/engines/qwen/<bot UUID>/`, so
/// the user's `~/.qwen` (settings, `.env`, MCP servers, sessions, memories) is never read or written
/// by a bot turn, and two bots never share Qwen's sessions.
pub const ENV_QWEN_HOME: &str = "QWEN_HOME";
pub const QWEN_HOME_DIR: [&str; 2] = ["engines", "qwen"];
/// What a bot must not have, in Qwen's tool names (the CLI's `ToolNames`, and the tools its init
/// line listed in the probe): Claude's `BOT_DISALLOWED` (shell, edits, network) plus Qwen's own
/// memory writes, sub-agents and messages, git worktrees, PR fixing and scheduled prompts. With
/// `--approval-mode default` a headless run also refuses every other tool that asks for a
/// confirmation (only the `cortex` server is pre-approved). The probe ran with the first eight; the
/// others only take more away.
pub const QWEN_EXCLUDED_TOOLS: [&str; 17] = [
    "run_shell_command",
    "exec",
    "edit",
    "write_file",
    "web_fetch",
    "web_search",
    "save_memory",
    "agent",
    "manage_memory",
    "enter_worktree",
    "exit_worktree",
    "autofix_pr",
    "cron_create",
    "cron_delete",
    "loop_wakeup",
    "send_message",
    "record_artifact",
];

/// Every flag the Qwen adapter puts in argv (`tauri/README.md` «Engines»).
pub const QWEN_FLAGS: [&str; 14] = [
    "-p",
    "--output-format",
    "--auth-type",
    "-m",
    "--approval-mode",
    "--mcp-config",
    "--allowed-mcp-server-names",
    "--allowed-tools",
    "--exclude-tools",
    "--append-system-prompt",
    "--include-directories",
    "--session-id",
    "--resume",
    "--version",
];
/// The flags above that take several values (yargs arrays: values up to the next flag).
pub const QWEN_ARRAY_FLAGS: [&str; 4] = [
    "--allowed-mcp-server-names",
    "--allowed-tools",
    "--exclude-tools",
    "--include-directories",
];
/// Every environment variable the Qwen adapter sets (`tauri/README.md` «Engines»).
pub const QWEN_ENV: [&str; 6] = [
    "QWEN_HOME",
    "HOME",
    "OPENAI_BASE_URL",
    "OPENAI_API_KEY",
    "QWEN_USAGE_STATISTICS_ENABLED",
    "PATH",
];

pub struct QwenEngine;

static LOGIN_SHELL_QWEN: OnceLock<Option<PathBuf>> = OnceLock::new();
static LOGIN_SHELL_NODE: OnceLock<Option<PathBuf>> = OnceLock::new();

/// The executable is a Node script (`#!/usr/bin/env node`; only its first bytes are read).
pub fn node_script(bin: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 128];
    let n = std::fs::File::open(bin)
        .and_then(|mut f| f.read(&mut head))
        .unwrap_or(0);
    let text = String::from_utf8_lossy(&head[..n]);
    let first = text.lines().next().unwrap_or("");
    first.starts_with("#!") && first.split_whitespace().last() == Some("node")
}

impl QwenEngine {
    pub fn home(data_dir: &Path, bot_id: &str) -> PathBuf {
        engine_home(data_dir, &QWEN_HOME_DIR, bot_id)
    }

    /// Qwen keeps a session as `projects/<folder key>/chats/<session id>.jsonl` under its home (the
    /// CLI's `Storage.getProjectDir`; confirmed in the probe's home) and resumes it only from the same
    /// working folder: only a session under this folder's key is resumed.
    pub fn has_session(home: &Path, cwd: &Path, id: &str) -> bool {
        session_like(id)
            && home
                .join("projects")
                .join(Self::project_key(cwd))
                .join("chats")
                .join(format!("{}.jsonl", id.to_lowercase()))
                .is_file()
    }

    /// Qwen's key of a working folder (the CLI's `sanitizeCwd` of the real path: every UTF-16 unit
    /// that is not an ASCII letter or digit becomes `-`).
    pub fn project_key(cwd: &Path) -> String {
        let real = std::fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
        real.to_string_lossy()
            .encode_utf16()
            .map(|u| match char::from_u32(u32::from(u)) {
                Some(c) if c.is_ascii_alphanumeric() => c,
                _ => '-',
            })
            .collect()
    }

    /// Qwen splits each `--include-directories` value on commas and trims it: a folder whose path
    /// has a comma or edge spaces cannot be passed as it is (it would become other folders).
    pub fn includable(dir: &str) -> bool {
        !dir.is_empty() && !dir.contains(',') && dir.trim() == dir
    }

    /// The system prompt plus what this platform needs to know (its tool names, folders left out).
    pub fn system_prompt(t: &TurnInput) -> String {
        let mut note = String::from(if t.area_chat {
            "\n\n# On this platform (Qwen Code)\n\nThis chat is read-only: write nothing. Your file tools are `read_file`, `glob` and `grep_search` (find a tool with `tool_search`, run it with `tool_call`)."
        } else {
            "\n\n# On this platform (Qwen Code)\n\nThe turn is read-only: write nothing. Your file tools are `read_file`, `glob` and `grep_search` (find a tool with `tool_search`, run it with `tool_call`). To act, use only the `cortex_*` tools."
        });
        let left: Vec<&String> = t.add_dirs.iter().filter(|d| !Self::includable(d)).collect();
        if !left.is_empty() {
            note.push_str("\nThese enabled areas' folders could not be given to you (a comma or edge spaces in the path), so you cannot read them:");
            for d in left {
                note.push_str(&format!("\n- {d}"));
            }
        }
        format!("{}{note}", t.system.trim_end())
    }

    /// Argv of a turn. `known`: the chat's session is one of this bot's Qwen sessions; `resume_ok`:
    /// the probe confirmed resume. A chat's first turn names its session (`--session-id`), a later
    /// one resumes it (`--resume`) only when both hold; otherwise Qwen starts a session of its own.
    pub fn argv(t: &TurnInput, known: bool, resume_ok: bool) -> Vec<String> {
        let model = t
            .model
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .unwrap_or(DEFAULT_LOCAL_MODEL);
        let mut a: Vec<String> = vec![
            "-p".into(),
            chat_runner::safe_prompt(t.prompt),
            "--output-format".into(),
            "stream-json".into(),
            "--auth-type".into(),
            "openai".into(),
            "-m".into(),
            model.into(),
            "--approval-mode".into(),
            "default".into(),
        ];
        // T31c: an area chat has no MCP server; the allowed names still list only `cortex`, so no
        // server of the area's own Qwen settings is loaded either.
        if let Some(c) = t.mcp_config {
            a.extend(["--mcp-config".into(), c.to_string_lossy().into_owned()]);
        }
        a.extend(["--allowed-mcp-server-names".into(), SERVER_NAME.into()]);
        if t.mcp_config.is_some() {
            a.extend(["--allowed-tools".into(), format!("mcp__{SERVER_NAME}")]);
        }
        a.push("--exclude-tools".into());
        a.extend(QWEN_EXCLUDED_TOOLS.iter().map(|s| s.to_string()));
        a.push("--append-system-prompt".into());
        a.push(Self::system_prompt(t));
        for d in t.add_dirs.iter().filter(|d| Self::includable(d)) {
            a.push("--include-directories".into());
            a.push(d.clone());
        }
        // Qwen names its session files with the lowercase id (Cortex writes UUIDs uppercase).
        match t.session {
            Some((id, true)) if known && resume_ok => {
                a.push("--resume".into());
                a.push(id.to_lowercase());
            }
            Some((id, _)) if !known && session_like(id) => {
                a.push("--session-id".into());
                a.push(id.to_lowercase());
            }
            _ => {}
        }
        a
    }
}

impl Engine for QwenEngine {
    fn provider(&self) -> Provider {
        Provider::Qwen
    }

    fn resolve_bin(&self, env: &[(String, String)]) -> Result<PathBuf, String> {
        if let Some(p) = env_value(env, ENV_QWEN_BIN) {
            return Ok(p);
        }
        chat_runner::from_login_shell("qwen", &LOGIN_SHELL_QWEN).ok_or_else(|| {
            format!("Qwen Code not found: qwen (login shell PATH), or set {ENV_QWEN_BIN}.")
        })
    }

    fn prepare(&self, t: &TurnInput, data_dir: &Path) -> CortexResult<Prepared> {
        // Only the `cortex` server: the turn's file must have it (the token stays in that file).
        if !t.area_chat {
            read_cortex_server(t.mcp_file()?)?;
        }
        if !crate::chat::model::is_uuid(t.bot_id) {
            return Err(CortexError::InvalidData(
                "Qwen Code: the bot id is not a UUID.".into(),
            ));
        }
        let home = Self::home(data_dir, t.bot_id);
        make_engine_home(&home, "Qwen Code home")?;
        let known = t
            .session
            .is_some_and(|(id, _)| Self::has_session(&home, t.cwd, id));
        let resume_ok = capability(Provider::Qwen).resume == Cap::Yes;
        // HOME = the working folder (real path): even with QWEN_HOME set, Qwen looks for `.env` files
        // from its working folder up to HOME and then in `~/.qwen/` and `~/`; when the two are the
        // same folder it reads only that folder's and QWEN_HOME's (the CLI's `findEnvFiles`), so the
        // user's `~/.qwen/.env` and `~/.env` stay out.
        let cwd = std::fs::canonicalize(t.cwd).unwrap_or_else(|_| t.cwd.to_path_buf());
        Ok(Prepared {
            args: Self::argv(t, known, resume_ok),
            env: vec![
                (ENV_QWEN_HOME.into(), home.to_string_lossy().into_owned()),
                ("HOME".into(), cwd.to_string_lossy().into_owned()),
                ("OPENAI_BASE_URL".into(), OLLAMA_BASE_URL.into()),
                ("OPENAI_API_KEY".into(), "local".into()),
                ("QWEN_USAGE_STATISTICS_ENABLED".into(), "false".into()),
            ],
        })
    }

    fn parser(&self) -> BoxedParser {
        Box::new(QwenLines)
    }

    fn grants(&self) -> bool {
        false
    }

    /// `qwen` starts with `#!/usr/bin/env node`: an app opened from the Finder has no `node` in its
    /// PATH, so the folder `qwen` was found in goes first when its `node` is there (npm's global
    /// bin, nvm, Homebrew).
    fn launch_env(&self, bin: &Path) -> Vec<(String, String)> {
        let next_to = bin
            .parent()
            .filter(|d| d.join("node").is_file())
            .map(Path::to_path_buf);
        // Not next to it (a custom npm prefix): the login shell's `node`, only for a Node script.
        let dir = next_to.or_else(|| {
            node_script(bin)
                .then(|| chat_runner::from_login_shell("node", &LOGIN_SHELL_NODE))
                .flatten()
                .and_then(|n| n.parent().map(Path::to_path_buf))
        });
        let Some(dir) = dir else {
            return vec![];
        };
        let rest = std::env::var("PATH").unwrap_or_default();
        let dir = dir.to_string_lossy();
        let path = if rest.is_empty() {
            dir.into_owned()
        } else {
            format!("{dir}:{rest}")
        };
        vec![("PATH".into(), path)]
    }
}

/// `qwen --output-format stream-json`: the same `system` (init) / `assistant` / `user` / `result`
/// lines as Claude Code (read in the CLI's stream-json writer), so Claude's reader is reused. What
/// differs: a failed `result` carries `error.message` instead of `errors`, and a refused tool says
/// «Qwen Code requires permission to use "<tool>", but that permission was declined.» (its
/// scheduler's words), which becomes a tool denial as Claude's refusals do. The structured denials
/// come, as with Claude, from the result's `permission_denials`.
pub struct QwenLines;

/// The refusals of Qwen's tool scheduler (a deny rule, or a headless run that cannot ask to confirm).
pub const QWEN_DENIALS: [&str; 2] = [
    "but that permission was declined",
    "could not ask the user to confirm",
];

/// Qwen's built-in tools (the CLI's `ToolNames`) under Claude's names, so the transcript, the tool
/// summaries and the denials read as with Claude (as Codex's `command_execution` becomes `Bash`).
pub const QWEN_TOOL_NAMES: [(&str, &str); 9] = [
    ("run_shell_command", "Bash"),
    ("read_file", "Read"),
    ("write_file", "Write"),
    ("edit", "Edit"),
    ("glob", "Glob"),
    ("grep_search", "Grep"),
    ("web_fetch", "WebFetch"),
    ("web_search", "WebSearch"),
    ("agent", "Agent"),
];

fn claude_tool_name(name: &str) -> Option<&'static str> {
    QWEN_TOOL_NAMES
        .iter()
        .find(|(q, _)| *q == name)
        .map(|(_, c)| *c)
}

/// Renames a mapped tool in place; Qwen's file tools may say `absolute_path` where Claude's say
/// `file_path`.
fn rename_tool(o: &mut Map<String, Value>, name_key: &str, input_key: &str) {
    let Some(c) = o
        .get(name_key)
        .and_then(Value::as_str)
        .and_then(claude_tool_name)
    else {
        return;
    };
    o.insert(name_key.into(), Value::String(c.into()));
    if let Some(Value::Object(input)) = o.get_mut(input_key) {
        if !input.contains_key("file_path") {
            if let Some(p) = input.get("absolute_path").cloned() {
                input.insert("file_path".into(), p);
            }
        }
    }
}

/// Qwen Code 0.29 defers tools: the model finds one with `tool_search` and runs it with the
/// `tool_call` meta-tool, `{"name": "mcp__cortex__cortex_probe", "arguments": {…}}` (seen in the
/// probe). The call shows as the tool it runs, as with Claude.
fn unwrap_tool_call(b: &mut Map<String, Value>, name_key: &str, input_key: &str) {
    if b.get(name_key).and_then(Value::as_str) != Some(QWEN_TOOL_CALL) {
        return;
    }
    let Some(Value::Object(input)) = b.get(input_key).cloned() else {
        return;
    };
    let Some(name) = input
        .get("name")
        .and_then(Value::as_str)
        .filter(|n| !n.is_empty())
    else {
        return;
    };
    // Local models sometimes send the arguments as a JSON string.
    let arguments = match input.get("arguments") {
        Some(Value::Object(a)) => Value::Object(a.clone()),
        Some(Value::String(text)) => match serde_json::from_str::<Value>(text) {
            Ok(Value::Object(a)) => Value::Object(a),
            _ => Value::Object(Map::new()),
        },
        _ => Value::Object(Map::new()),
    };
    b.insert(name_key.into(), Value::String(name.into()));
    b.insert(input_key.into(), arguments);
}

/// Qwen's meta-tool that runs a deferred tool by name.
pub const QWEN_TOOL_CALL: &str = "tool_call";

/// The line with Qwen's tool names turned into Claude's (`assistant` tool calls, the result's
/// `permission_denials`); any other line unchanged.
fn qwen_line(line: &str) -> Option<String> {
    let Ok(Value::Object(mut o)) = serde_json::from_str::<Value>(line.trim()) else {
        return None;
    };
    match o.get("type").and_then(Value::as_str) {
        Some("assistant") => {
            let blocks = o
                .get_mut("message")
                .and_then(|m| m.get_mut("content"))
                .and_then(Value::as_array_mut)?;
            for b in blocks.iter_mut().filter_map(Value::as_object_mut) {
                if b.get("type").and_then(Value::as_str) == Some("tool_use") {
                    unwrap_tool_call(b, "name", "input");
                    rename_tool(b, "name", "input");
                }
            }
        }
        Some("result") => {
            let denials = o
                .get_mut("permission_denials")
                .and_then(Value::as_array_mut)?;
            // A refused deferred tool is recorded as the `tool_call` request itself.
            for d in denials.iter_mut().filter_map(Value::as_object_mut) {
                unwrap_tool_call(d, "tool_name", "tool_input");
                rename_tool(d, "tool_name", "tool_input");
            }
        }
        _ => return None,
    }
    serde_json::to_string(&o).ok()
}

impl LineParser for QwenLines {
    fn classify(&mut self, line: &str) -> StreamLine {
        let renamed = qwen_line(line);
        let classified = stream::classify(renamed.as_deref().unwrap_or(line));
        let StreamLine::Events(mut events) = classified else {
            return classified;
        };
        let denied: Vec<String> = events
            .iter()
            .filter_map(|e| match e {
                StreamEvent::ToolResult {
                    id,
                    is_error: true,
                    preview,
                } if QWEN_DENIALS.iter().any(|d| preview.contains(d)) => Some(id.clone()),
                _ => None,
            })
            .filter(|id| {
                !events
                    .iter()
                    .any(|e| matches!(e, StreamEvent::ToolDenied { id: d } if d == id))
            })
            .collect();
        events.extend(denied.into_iter().map(|id| StreamEvent::ToolDenied { id }));
        let message = serde_json::from_str::<Value>(line.trim())
            .ok()
            .and_then(|v| {
                v.get("error")
                    .and_then(|e| e.get("message"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
            });
        for e in &mut events {
            if let StreamEvent::Result(r) = e {
                if r.is_error && r.errors.is_empty() {
                    r.errors.push(
                        message
                            .clone()
                            .unwrap_or_else(|| "Qwen Code: the turn failed.".into()),
                    );
                }
            }
        }
        StreamLine::Events(events)
    }
}

/* ---------- Grok Build ---------- */

/// The fake (tests, smokes) or a chosen Grok Build executable.
pub const ENV_GROK_BIN: &str = "CORTEX_GROK_BIN";
/// Grok's own home is `~/.grok` («Set `GROK_HOME` to override the base directory; when it is unset,
/// Grok uses `~/.grok`», docs shipped with the CLI, `user-guide/17-sessions.md`): Cortex sets `HOME`
/// to `<data>/engines/grok/<owner UUID>/` and `GROK_HOME` to its `.grok`, so the user's `~/.grok`
/// (config, sign-in, sessions, memory, leader socket) and the `~/.claude` / `~/.cursor` settings Grok
/// also reads are never read or written by a Cortex turn, and two owners never share Grok's sessions.
pub const GROK_HOME_DIR: [&str; 2] = ["engines", "grok"];
pub const ENV_GROK_HOME: &str = "GROK_HOME";
/// Grok's sign-in in its home (`grok login` writes it: «Grok stores credentials in
/// `~/.grok/auth.json`», `user-guide/02-authentication.md`). Only its presence is checked.
pub const GROK_AUTH_FILE: &str = "auth.json";
/// Grok also signs in with an API key from the environment (`grok -p` names it when signed out).
pub const GROK_API_KEY_ENV: &str = "XAI_API_KEY";
/// The variable naming the turn's MCP socket: the config in Grok's home names it, never the value
/// (Grok expands `${VAR}` in `[mcp_servers.*]` `command`, `args` and `env`, `07-mcp-servers.md`).
pub const GROK_SOCKET_ENV: &str = "CORTEX_MCP_SOCKET";

/// Every flag the Grok adapter puts in argv (`tauri/README.md` «Engines», read in `grok --help`).
pub const GROK_FLAGS: [&str; 13] = [
    "-p",
    "--output-format",
    "-s",
    "-r",
    "-m",
    "--permission-mode",
    "--allow",
    "--deny",
    "--disable-web-search",
    "--no-subagents",
    "--no-memory",
    "--rules",
    "--version",
];
/// Every environment variable the Grok adapter sets (`tauri/README.md` «Engines»).
pub const GROK_ENV: [&str; 4] = ["HOME", "GROK_HOME", "CORTEX_MCP_TOKEN", "CORTEX_MCP_SOCKET"];
/// What a turn may never do, as Grok permission rules (`--deny`; «a bare prefix matches all
/// invocations of that type», a deny rule wins over every allow rule and over the built-in read-only
/// auto-approvals, `user-guide/22-permissions-and-safety.md`): shell, edits, writes.
pub const GROK_DENY: [&str; 3] = ["Bash", "Edit", "Write"];
/// The `cortex` server's tools, allowed («Grok tool names carry no `mcp__` prefix»: `server__tool`).
pub const GROK_ALLOW_CORTEX: &str = "MCPTool(cortex__*)";
/// An area chat's turn: every MCP tool denied (it has no server; the area's own `.mcp.json` or
/// `.grok/config.toml` must not give it one).
pub const GROK_DENY_MCP: &str = "MCPTool";

pub struct GrokEngine;

static LOGIN_SHELL_GROK: OnceLock<Option<PathBuf>> = OnceLock::new();

impl GrokEngine {
    /// The owner's `HOME` for Grok (its `.grok` inside).
    pub fn home(data_dir: &Path, owner_id: &str) -> PathBuf {
        engine_home(data_dir, &GROK_HOME_DIR, owner_id)
    }

    pub fn signed_in(home: &Path) -> bool {
        home.join(".grok").join(GROK_AUTH_FILE).is_file()
            || std::env::var_os(GROK_API_KEY_ENV).is_some_and(|v| !v.is_empty())
    }

    pub fn sign_in_hint(home: &Path, owner: &str) -> String {
        format!(
            "Grok Build is not signed in for {owner}. Once, in a terminal: HOME='{}' grok login (your xAI account).",
            home.display()
        )
    }

    /// Grok keeps a session as `~/.grok/sessions/<encoded-cwd>/<session-id>/` (`17-sessions.md`):
    /// only a session that is there is resumed.
    pub fn has_session(home: &Path, id: &str) -> bool {
        if !session_like(id) {
            return false;
        }
        let id = id.to_lowercase();
        std::fs::read_dir(home.join(".grok").join("sessions"))
            .map(|it| it.flatten().any(|e| e.path().join(&id).is_dir()))
            .unwrap_or(false)
    }

    /// The config Grok reads from its home for the turn: only Cortex's `cortex` server (its socket and
    /// token through `${VAR}` from the turn's environment, so the file is the same for every turn and
    /// holds no secret), the Claude and Cursor MCP sources off (`[compat.<vendor>] mcps = false`,
    /// `07-mcp-servers.md`). `relay` `None` (an area chat): no server at all.
    pub fn config_toml(relay: Option<&str>) -> String {
        let mut s = String::from(
            "# Written by Cortex before each turn: Grok runs here with Cortex's tools only.\n\n[compat.claude]\nmcps = false\n\n[compat.cursor]\nmcps = false\n",
        );
        if let Some(cmd) = relay {
            s.push_str(&format!(
                "\n[mcp_servers.{SERVER_NAME}]\ncommand = {}\nargs = [{}, {}]\nenabled = true\ntool_timeout_sec = {CODEX_TOOL_TIMEOUT_SECS}\n\n[mcp_servers.{SERVER_NAME}.env]\n{TOKEN_ENV} = {}\n",
                toml_str(cmd),
                toml_str(RELAY_FLAG),
                toml_str(&format!("${{{GROK_SOCKET_ENV}}}")),
                toml_str(&format!("${{{TOKEN_ENV}}}")),
            ));
        }
        s
    }

    /// The rules Grok gets (`--rules`, «Extra rules to append to the system prompt»).
    pub fn rules(t: &TurnInput) -> String {
        let mut note = String::from(if t.area_chat {
            "\n\n# On this platform (Grok Build)\n\nThis chat is read-only: write nothing, run no shell command (they are refused). Read files with `read_file`, `grep` and `list_dir`."
        } else {
            "\n\n# On this platform (Grok Build)\n\nThe turn is read-only: write nothing, run no shell command (they are refused). Read files with `read_file`, `grep` and `list_dir`. To act, use only the `cortex_*` tools."
        });
        if !t.add_dirs.is_empty() {
            note.push_str("\nThe enabled areas' folders (read-only):");
            for d in t.add_dirs {
                note.push_str(&format!("\n- {d}"));
            }
        }
        format!("{}{note}", t.system.trim_end())
    }

    /// Argv of a turn. `known`: the chat's session is one of this owner's Grok sessions; `resume_ok`:
    /// the probe confirmed resume. A chat's first turn names its session (`-s <uuid>`, «a new
    /// session»), a later one resumes it (`-r <id>`) only when both hold.
    pub fn argv(t: &TurnInput, known: bool, resume_ok: bool) -> Vec<String> {
        let mut a: Vec<String> = vec![
            "-p".into(),
            chat_runner::safe_prompt(t.prompt),
            "--output-format".into(),
            "stream-json".into(),
        ];
        match t.session {
            Some((id, true)) if known && resume_ok => {
                a.push("-r".into());
                a.push(id.to_lowercase());
            }
            Some((id, _)) if !known && session_like(id) => {
                a.push("-s".into());
                a.push(id.to_lowercase());
            }
            _ => {}
        }
        a.extend(["--permission-mode".into(), "default".into()]);
        if t.mcp_config.is_some() {
            a.extend(["--allow".into(), GROK_ALLOW_CORTEX.into()]);
        } else {
            a.extend(["--deny".into(), GROK_DENY_MCP.into()]);
        }
        for d in GROK_DENY {
            a.extend(["--deny".into(), d.into()]);
        }
        a.extend([
            "--disable-web-search".into(),
            "--no-subagents".into(),
            "--no-memory".into(),
            "--rules".into(),
            Self::rules(t),
        ]);
        if let Some(m) = t.model.map(str::trim).filter(|m| !m.is_empty()) {
            a.extend(["-m".into(), m.into()]);
        }
        a
    }
}

impl Engine for GrokEngine {
    fn provider(&self) -> Provider {
        Provider::Grok
    }

    fn resolve_bin(&self, env: &[(String, String)]) -> Result<PathBuf, String> {
        if let Some(p) = env_value(env, ENV_GROK_BIN) {
            return Ok(p);
        }
        chat_runner::from_login_shell("grok", &LOGIN_SHELL_GROK)
            .or_else(|| {
                // Grok's own installer puts it in `~/.grok/bin` (the app's detection looks there too).
                let home = std::env::var_os(crate::platform::paths::HOME_ENV_KEY)?;
                let p = PathBuf::from(home).join(".grok").join("bin").join("grok");
                p.is_file().then_some(p)
            })
            .ok_or_else(|| {
                format!("Grok Build not found: grok (login shell PATH, ~/.grok/bin), or set {ENV_GROK_BIN}.")
            })
    }

    fn prepare(&self, t: &TurnInput, data_dir: &Path) -> CortexResult<Prepared> {
        let server = match t.area_chat {
            true => None,
            false => Some(read_cortex_server(t.mcp_file()?)?),
        };
        if !crate::chat::model::is_uuid(t.bot_id) {
            return Err(CortexError::InvalidData(
                "Grok Build: the owner id is not a UUID.".into(),
            ));
        }
        let home = Self::home(data_dir, t.bot_id);
        make_engine_home(&home, "Grok Build home")?;
        let grok_home = home.join(".grok");
        make_engine_home(&grok_home, "Grok Build home")?;
        if !Self::signed_in(&home) {
            return Err(CortexError::NotAvailable(Self::sign_in_hint(
                &home,
                t.owner_words(),
            )));
        }
        let config = Self::config_toml(server.as_ref().map(|s| s.command.as_str()));
        crate::json_io::write_atomic(&grok_home.join("config.toml"), config.as_bytes())?;
        let known = t
            .session
            .is_some_and(|(id, resume)| resume && Self::has_session(&home, id));
        let resume_ok = capability(Provider::Grok).resume == Cap::Yes;
        let mut env = vec![
            ("HOME".into(), home.to_string_lossy().into_owned()),
            (
                ENV_GROK_HOME.into(),
                grok_home.to_string_lossy().into_owned(),
            ),
        ];
        if let Some(s) = server {
            env.push((TOKEN_ENV.into(), s.token));
            env.push((
                GROK_SOCKET_ENV.into(),
                s.args.get(1).cloned().unwrap_or_default(),
            ));
        }
        Ok(Prepared {
            args: Self::argv(t, known, resume_ok),
            env,
        })
    }

    fn parser(&self) -> BoxedParser {
        Box::new(GrokLines::default())
    }

    fn grants(&self) -> bool {
        false
    }
}

/// `grok -p … --output-format stream-json` (`user-guide/14-headless-mode.md`, «stream-json»): one
/// event per line, switched on `type` then `subtype`: `system`/`init` (`session_id`, `model`),
/// `user` (the prompt), `thinking`, `assistant` (a whole message, one `text` block), `tool_call`
/// `started` / `completed` (`call_id`; `tool_call` holds one key naming the tool: `readToolCall`,
/// `shellToolCall`, or `function` with `name` and `arguments` as a JSON string, then its `result`),
/// `retry`, and `result` (`subtype`, `is_error`, `result` = all the assistant text, `session_id`).
/// «A run that fails writes no `result` line»: the exit code and stderr say why.
#[derive(Default)]
pub struct GrokLines {
    session: Option<String>,
    last_text: Option<String>,
    denials: Vec<ChatPermissionDenial>,
    started: HashSet<String>,
}

const GROK_TYPES: [&str; 7] = [
    "system",
    "user",
    "assistant",
    "thinking",
    "tool_call",
    "retry",
    "result",
];

/// Grok's built-in tool ids under Claude's names (`14-headless-mode.md`, «Tool Filtering»), so the
/// transcript, the summaries and the denials read as with Claude.
pub const GROK_TOOL_NAMES: [(&str, &str); 9] = [
    ("run_terminal_cmd", "Bash"),
    ("run_terminal_command", "Bash"),
    ("read_file", "Read"),
    ("search_replace", "Edit"),
    ("write", "Write"),
    ("grep", "Grep"),
    ("list_dir", "Glob"),
    ("web_search", "WebSearch"),
    ("web_fetch", "WebFetch"),
];

/// A refusal in Grok's words (a deny rule, a headless run that cannot ask) or the `cortex_*` server's.
pub fn grok_denial_text(text: &str) -> bool {
    let l = text.to_lowercase();
    codex_denial_text(text)
        || ["permission", "not allowed", "refused", "blocked"]
            .iter()
            .any(|f| l.contains(f))
}

impl GrokLines {
    /// `(name, input, kind)` of a `tool_call` body: Claude's name, Claude-shaped input.
    fn tool(body: &Map<String, Value>) -> (String, Map<String, Value>, &'static str) {
        let mut input = Map::new();
        if let Some(r) = body.get("readToolCall").and_then(Value::as_object) {
            if let Some(p) = r.get("args").and_then(|a| a.get("path")) {
                input.insert("file_path".into(), p.clone());
            }
            return ("Read".into(), input, "readToolCall");
        }
        if let Some(r) = body.get("shellToolCall").and_then(Value::as_object) {
            if let Some(c) = r.get("args").and_then(|a| a.get("command")) {
                input.insert("command".into(), c.clone());
            }
            return ("Bash".into(), input, "shellToolCall");
        }
        if let Some(f) = body.get("function").and_then(Value::as_object) {
            let raw = st(f, "name").unwrap_or("?");
            if let Some(Value::Object(a)) = f
                .get("arguments")
                .and_then(Value::as_str)
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
            {
                input = a;
            } else if let Some(Value::Object(a)) = f.get("arguments") {
                input = a.clone();
            }
            let name = match GROK_TOOL_NAMES.iter().find(|(g, _)| *g == raw) {
                Some((_, c)) => c.to_string(),
                // An MCP tool: `server__tool` → Claude's `mcp__server__tool`.
                None if raw.contains("__") && !raw.starts_with("mcp__") => format!("mcp__{raw}"),
                None => raw.to_string(),
            };
            if !input.contains_key("file_path") {
                if let Some(p) = input.get("path").cloned() {
                    input.insert("file_path".into(), p);
                }
            }
            return (name, input, "function");
        }
        let key = body.keys().find(|k| k.ends_with("ToolCall")).cloned();
        (key.unwrap_or_else(|| "?".into()), input, "other")
    }

    /// `(failed, refused, text)` of a completed call's `result`.
    fn outcome(body: &Map<String, Value>, kind: &str) -> (bool, bool, String) {
        let call = match kind {
            "function" => body.get("function"),
            "other" => body.values().find(|v| v.get("result").is_some()),
            k => body.get(k),
        };
        let Some(result) = call.and_then(|c| c.get("result")) else {
            return (false, false, String::new());
        };
        let text_of = |v: Option<&Value>| match v {
            Some(Value::String(s)) => s.clone(),
            Some(v @ Value::Object(_)) => {
                let o = v.as_object().cloned().unwrap_or_default();
                ["content", "stdout", "errorMessage", "error", "text"]
                    .iter()
                    .find_map(|k| o.get(*k).and_then(Value::as_str).map(str::to_string))
                    .unwrap_or_else(|| stream::text_of(o.get("content")))
            }
            Some(v) => stream::text_of(Some(v)),
            None => String::new(),
        };
        if let Some(e) = result.get("spawnError") {
            let t = text_of(Some(e));
            return (true, true, t);
        }
        if let Some(e) = result.get("error") {
            let t = text_of(Some(e));
            let refused = grok_denial_text(&t);
            return (true, refused, t);
        }
        if let Some(f) = result.get("failure") {
            return (true, false, text_of(Some(f)));
        }
        (false, false, text_of(result.get("success")))
    }

    fn tool_line(&mut self, o: &Map<String, Value>) -> Vec<StreamEvent> {
        let id = st(o, "call_id").unwrap_or("").to_string();
        let Some(body) = o.get("tool_call").and_then(Value::as_object) else {
            return vec![];
        };
        let (name, input, kind) = Self::tool(body);
        let mut ev = vec![];
        if self.started.insert(id.clone()) {
            ev.push(StreamEvent::ToolStarted {
                id: id.clone(),
                name: name.clone(),
            });
            ev.push(StreamEvent::ToolInput {
                id: id.clone(),
                name: name.clone(),
                summary: stream::tool_summary(&name, &input),
            });
        }
        if st(o, "subtype") != Some("completed") {
            return ev;
        }
        let (failed, refused, text) = Self::outcome(body, kind);
        ev.push(StreamEvent::ToolResult {
            id: id.clone(),
            is_error: failed,
            preview: stream::preview_of(Some(&Value::String(text))),
        });
        if failed && refused {
            let detail = match name.as_str() {
                "Bash" => input
                    .get("command")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                n if n.starts_with("mcp__") => name.clone(),
                _ => stream::tool_summary(&name, &input),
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
}

impl LineParser for GrokLines {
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
        if !GROK_TYPES.contains(&ty) {
            return StreamLine::Unknown;
        }
        let events = match ty {
            "system" if st(&o, "subtype") == Some("init") => match st(&o, "session_id") {
                Some(id) => {
                    self.session = Some(id.to_string());
                    vec![StreamEvent::SessionStarted {
                        id: id.to_string(),
                        model: st(&o, "model")
                            .filter(|m| *m != "unknown")
                            .map(str::to_string),
                    }]
                }
                None => vec![],
            },
            "assistant" => {
                let text = stream::text_of(o.get("message").and_then(|m| m.get("content")));
                if text.is_empty() {
                    vec![]
                } else {
                    self.last_text = Some(text.clone());
                    vec![StreamEvent::AssistantText(text)]
                }
            }
            "tool_call" => self.tool_line(&o),
            "result" => {
                if let Some(id) = st(&o, "session_id") {
                    self.session = Some(id.to_string());
                }
                let is_error = o.get("is_error").and_then(Value::as_bool).unwrap_or(false)
                    || st(&o, "subtype").is_some_and(|s| s != "success");
                let mut errors: Vec<String> = o
                    .get("errors")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                if is_error && errors.is_empty() {
                    errors.push("Grok Build: the turn failed.".into());
                }
                let text = st(&o, "result")
                    .filter(|t| !t.is_empty())
                    .map(str::to_string)
                    .or_else(|| self.last_text.clone());
                let denials = std::mem::take(&mut self.denials);
                let mut ev = vec![StreamEvent::Result(TurnResult {
                    session_id: self.session.clone(),
                    subtype: st(&o, "subtype").unwrap_or("success").into(),
                    is_error,
                    text,
                    errors,
                    denials: denials.clone(),
                })];
                if !denials.is_empty() {
                    ev.push(StreamEvent::PermissionDenials(denials));
                }
                ev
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
