//! A terminal's command (port of `TerminalCommandBuilder.swift`): what to launch in the PTY (always
//! the user's login shell), arguments, full environment and folder. Pure function.
//!
//! - Shell: `$SHELL -l` in a PTY (interactive: reads `.zprofile` and `.zshrc`).
//! - Agents: `$SHELL -l -i -c 'exec "$@"' cortex-terminal <executable> <arguments…>`: executable and
//!   arguments arrive as positional parameters, no user string is interpolated.
//!
//! Intended difference from Swift (bot spec §12.4): `TERM_PROGRAM=Cortex` and `TERM_PROGRAM_VERSION`
//! instead of removing `TERM_PROGRAM`, and the Claude renderer chosen in Settings (§12.5) passes
//! only as an environment variable of the terminal.

use super::model::{ClaudeLaunch, TerminalProgram};
use crate::agents::provider::{dangerous_arguments, AgentProvider, PROMPT, WORKTREE};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SCRIPT_NAME: &str = "cortex-terminal";
pub const AGENT_SCRIPT: &str = r#"exec "$@""#;
/// fish has no `"$@"`: `$argv` is already a list.
pub const FISH_AGENT_SCRIPT: &str = "exec $argv";
pub const SUPPORTED_SHELLS: [&str; 6] = ["zsh", "bash", "sh", "ksh", "dash", "fish"];
pub const FALLBACK_SHELL: &str = crate::platform::process::FALLBACK_SHELL;
pub const TERM_PROGRAM: &str = "Cortex";

/// Claude Code session markers and the identity of the terminal Cortex was started from.
pub const INHERITED_MARKERS: [&str; 14] = [
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_CHILD_NOTES_DIR",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_PID",
    "TERM_PROGRAM",
    "TERM_PROGRAM_VERSION",
    "TERM_SESSION_ID",
    "ITERM_SESSION_ID",
];

/// Claude's renderer in the terminal (Settings › Terminal, bot spec §12.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClaudeRenderer {
    /// Touches nothing.
    #[default]
    Auto,
    /// `CLAUDE_CODE_NO_FLICKER=1`.
    Fullscreen,
    /// `CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN=1`.
    Classic,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalCommand {
    pub executable: String,
    pub arguments: Vec<String>,
    pub environment: BTreeMap<String, String>,
    pub working_directory: String,
    /// The real program (for the «$ …» line and the tests).
    pub program: Vec<String>,
}

impl TerminalCommand {
    pub fn display_string(&self) -> String {
        self.program
            .iter()
            .map(|a| quote(a))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    MissingExecutable(String),
    DangerousArguments(Vec<String>),
    /// Windows: the agent is a batch file and an argument holds a character cmd.exe reads (review
    /// fix T27 N3). Never on macOS.
    BatchArguments(Vec<String>),
}

impl std::fmt::Display for BuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BuildError::MissingExecutable(n) => {
                write!(f, "{n} is not available: check Settings › Agents.")
            }
            BuildError::DangerousArguments(a) => {
                write!(f, "Arguments not allowed in the terminal: {}.", a.join(" "))
            }
            BuildError::BatchArguments(a) => write!(
                f,
                "The agent is a .cmd/.bat file and these arguments hold characters cmd.exe reads \
                 (% ! ^ & | < > \" or a line break): {}. Use the agent's .exe, or change them.",
                a.join(" ")
            ),
        }
    }
}

/// Shell to use: explicit setting, then `$SHELL`, then /bin/zsh.
pub fn shell_path(setting: &str, env: &BTreeMap<String, String>) -> String {
    let configured = setting.trim();
    if !configured.is_empty() {
        if let (Some(rest), Some(home)) = (configured.strip_prefix("~/"), env.get("HOME")) {
            return format!("{}/{rest}", home.trim_end_matches('/'));
        }
        return configured.into();
    }
    match env.get(crate::platform::process::SHELL_ENV_KEY) {
        Some(s) if !s.is_empty() => s.clone(),
        _ => FALLBACK_SHELL.into(),
    }
}

/// An agent's interactive arguments: never `-p` nor the prompt. Codex is the Codex TUI, with no
/// flags: account, model and provider come from `~/.codex`. Qwen keeps only the local-model
/// arguments, from a closed list.
pub fn interactive_arguments(
    program: TerminalProgram,
    provider: Option<&AgentProvider>,
    claude: &ClaudeLaunch,
) -> Vec<String> {
    let args = provider.map(|p| p.arguments.as_slice()).unwrap_or(&[]);
    match program {
        TerminalProgram::Shell | TerminalProgram::Grok | TerminalProgram::Gemini => vec![],
        TerminalProgram::Claude => match claude {
            ClaudeLaunch::New(id) => vec!["--session-id".into(), id.clone()],
            ClaudeLaunch::Resume(id) => vec!["--resume".into(), id.clone()],
            ClaudeLaunch::ContinueLatest => vec!["--continue".into()],
        },
        TerminalProgram::Codex => vec![],
        TerminalProgram::Qwen => model_arguments(args, &[], &["--auth-type", "-m", "--model"]),
    }
}

/// The arguments of the closed list, in the order they appear (with their value).
pub fn model_arguments(args: &[String], flags: &[&str], options: &[&str]) -> Vec<String> {
    let mut out = vec![];
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if flags.contains(&a) {
            out.push(a.to_string());
        } else if options.contains(&a)
            && i + 1 < args.len()
            && !args[i + 1].contains(PROMPT)
            && !args[i + 1].contains(WORKTREE)
        {
            out.push(a.to_string());
            out.push(args[i + 1].clone());
            i += 1;
        }
        i += 1;
    }
    out
}

pub fn is_utf8(locale: Option<&str>) -> bool {
    locale.is_some_and(|l| {
        let l = l.to_lowercase();
        l.ends_with(".utf-8") || l.ends_with(".utf8")
    })
}

/// «it_IT.UTF-8» from the locale; «en_US.UTF-8» if it is not an installed language_COUNTRY pair.
pub fn default_locale(identifier: &str, is_installed: impl Fn(&str) -> bool) -> String {
    let fallback = "en_US.UTF-8".to_string();
    let base = identifier.split('@').next().unwrap_or(identifier);
    let base = base.split('.').next().unwrap_or(base);
    let parts: Vec<&str> = base.split('_').collect();
    if parts.len() != 2 || parts[0].len() != 2 || parts[1].len() != 2 {
        return fallback;
    }
    let candidate = format!("{base}.UTF-8");
    if is_installed(&candidate) {
        candidate
    } else {
        fallback
    }
}

/// The system locale (from `LANG`/`LC_ALL` if present), checked in /usr/share/locale.
pub fn system_default_locale(env: &BTreeMap<String, String>) -> String {
    let id = env
        .get("LC_ALL")
        .or_else(|| env.get("LANG"))
        .cloned()
        .unwrap_or_default();
    default_locale(&id, |c| {
        std::path::Path::new(&format!("/usr/share/locale/{c}")).exists()
    })
}

/// The PTY's environment: the app's without the inherited markers, resolved PATH, 256-colour xterm
/// and truecolor, `TERM_PROGRAM=Cortex`, UTF-8 locale if missing, provider variables last.
pub fn environment(
    base: &BTreeMap<String, String>,
    search_path: Option<&str>,
    provider: &BTreeMap<String, String>,
    default_locale: &str,
    app_version: &str,
) -> BTreeMap<String, String> {
    let mut e: BTreeMap<String, String> = base
        .iter()
        .filter(|(k, _)| !INHERITED_MARKERS.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if let Some(p) = search_path.filter(|p| !p.is_empty()) {
        e.insert("PATH".into(), p.into());
    }
    e.insert("TERM".into(), "xterm-256color".into());
    e.insert("COLORTERM".into(), "truecolor".into());
    e.insert("TERM_PROGRAM".into(), TERM_PROGRAM.into());
    e.insert("TERM_PROGRAM_VERSION".into(), app_version.into());
    if !is_utf8(e.get("LANG").map(String::as_str)) {
        e.insert("LANG".into(), default_locale.into());
    }
    let lang = e.get("LANG").cloned().unwrap_or_default();
    for k in ["LC_ALL", "LC_CTYPE"] {
        if e.get(k).is_some_and(|v| !is_utf8(Some(v))) {
            e.insert(k.into(), lang.clone());
        }
    }
    for (k, v) in provider {
        e.insert(k.clone(), v.clone());
    }
    e
}

/// Everything needed to build the command.
pub struct BuildInput<'a> {
    pub program: TerminalProgram,
    pub working_directory: &'a str,
    pub shell: &'a str,
    pub provider: Option<&'a AgentProvider>,
    /// Absolute path of the agent from the registry (ignored for the Shell).
    pub executable_path: Option<&'a str>,
    /// PATH of the login shell from the registry (`None` = the app's).
    pub search_path: Option<&'a str>,
    pub claude: ClaudeLaunch,
    /// T10a: extra arguments for Claude after the session's (`--permission-mode`, `--model`,
    /// `--settings`). They go through the dangerous-arguments check like the others. T36: Codex's
    /// `--profile <name>` too (the only extra argument Codex gets).
    pub claude_extra: Vec<String>,
    pub claude_renderer: ClaudeRenderer,
    pub base_environment: &'a BTreeMap<String, String>,
    pub default_locale: &'a str,
    pub app_version: &'a str,
}

pub fn build(i: BuildInput<'_>) -> Result<TerminalCommand, BuildError> {
    let mut provider_env = if i.program.is_agent() {
        i.provider
            .map(|p| p.environment.clone())
            .unwrap_or_default()
    } else {
        BTreeMap::new()
    };
    if i.program == TerminalProgram::Claude {
        match i.claude_renderer {
            ClaudeRenderer::Auto => {}
            ClaudeRenderer::Fullscreen => {
                provider_env.insert("CLAUDE_CODE_NO_FLICKER".into(), "1".into());
            }
            ClaudeRenderer::Classic => {
                provider_env.insert("CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN".into(), "1".into());
            }
        }
    }
    let env = environment(
        i.base_environment,
        i.search_path,
        &provider_env,
        i.default_locale,
        i.app_version,
    );
    if !i.program.is_agent() {
        let login: Vec<String> = crate::platform::process::INTERACTIVE_SHELL_ARGS
            .iter()
            .map(|a| a.to_string())
            .collect();
        let mut program = vec![i.shell.to_string()];
        program.extend(login.iter().cloned());
        return Ok(TerminalCommand {
            executable: i.shell.into(),
            arguments: login,
            environment: env,
            working_directory: i.working_directory.into(),
            program,
        });
    }
    let name = i
        .provider
        .map(|p| p.name.clone())
        .unwrap_or_else(|| i.program.label().into());
    let exe = match i.executable_path {
        Some(p) if crate::platform::process::is_absolute_program(p) => p.to_string(),
        _ => return Err(BuildError::MissingExecutable(name)),
    };
    let mut args = interactive_arguments(i.program, i.provider, &i.claude);
    if matches!(i.program, TerminalProgram::Claude | TerminalProgram::Codex) {
        args.extend(i.claude_extra.iter().cloned());
    }
    let dangerous = dangerous_arguments(&args);
    if !dangerous.is_empty() {
        return Err(BuildError::DangerousArguments(dangerous));
    }
    let refused = crate::platform::process::batch_args_refused(&exe, &args);
    if !refused.is_empty() {
        return Err(BuildError::BatchArguments(refused));
    }
    if let Some((launch, arguments)) = crate::platform::process::terminal_agent(&exe, &args) {
        let mut program = vec![exe];
        program.extend(args);
        return Ok(TerminalCommand {
            executable: launch,
            arguments,
            environment: env,
            working_directory: i.working_directory.into(),
            program,
        });
    }
    let shell_name = i.shell.rsplit('/').next().unwrap_or(i.shell);
    let launch = if SUPPORTED_SHELLS.contains(&shell_name) {
        i.shell
    } else {
        FALLBACK_SHELL
    };
    let fish = launch.rsplit('/').next() == Some("fish");
    let mut shell_args: Vec<String> = vec![
        "-l".into(),
        "-i".into(),
        "-c".into(),
        if fish {
            FISH_AGENT_SCRIPT
        } else {
            AGENT_SCRIPT
        }
        .into(),
    ];
    if !fish {
        shell_args.push(SCRIPT_NAME.into());
    }
    shell_args.push(exe.clone());
    shell_args.extend(args.iter().cloned());
    let mut program = vec![exe];
    program.extend(args);
    Ok(TerminalCommand {
        executable: launch.into(),
        arguments: shell_args,
        environment: env,
        working_directory: i.working_directory.into(),
        program,
    })
}

const SAFE: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-./=:@%+,";

fn is_safe(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| SAFE.contains(c))
}

/// POSIX shell quoting: safe text as is, otherwise in single quotes with «'» → `'\''`.
pub fn quote(text: &str) -> String {
    if is_safe(text) {
        return text.into();
    }
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// fish: inside single quotes backslashes are special too.
pub fn quote_for_fish(text: &str) -> String {
    if is_safe(text) {
        return text.into();
    }
    format!("'{}'", text.replace('\\', r"\\").replace('\'', r"\'"))
}

pub fn has_control_characters(text: &str) -> bool {
    text.chars().any(|c| {
        let v = c as u32;
        v < 0x20 || v == 0x7F || (0x80..=0x9F).contains(&v)
    })
}

/// Dragged paths: quoted, space-separated, trailing space; those with control characters dropped
/// (they would arrive as Enter or control sequences).
pub fn dropped_paths(paths: &[String], fish: bool) -> String {
    let safe: Vec<String> = paths
        .iter()
        .filter(|p| !has_control_characters(p))
        .map(|p| if fish { quote_for_fish(p) } else { quote(p) })
        .collect();
    if safe.is_empty() {
        String::new()
    } else {
        format!("{} ", safe.join(" "))
    }
}
