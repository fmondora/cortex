//! I36: one launch environment for every agent CLI (Claude Code, Codex, Qwen Code, Gemini, Grok).
//!
//! Every place that starts one (bot turns, area and bot chats, Cortex and Ask turns, pipeline steps,
//! terminals, Sessions, the detection probe) asks here for two things:
//! - **the executable** ([`resolve`]): `CORTEX_<AGENT>_BIN`, then the login shell PATH, then the usual
//!   install folders and the agent's own ([`AgentProvider::known_directories`]);
//! - **the PATH it starts with** ([`launch_path`]): a Node script (`#!/usr/bin/env node`) gets the folder
//!   of the `node` next to it first, else the folder of the login shell's `node`; a native binary gets
//!   nothing. No `node` anywhere: «<Agent> needs Node.js», before the turn starts.
//!
//! An app opened from the Finder or the Dock has the bare PATH `/usr/bin:/bin:/usr/sbin:/sbin`: the
//! login shell finds `codex` in nvm's folder, but `env node` then finds no `node` and exits 127.
//! Windows is unchanged: an npm `.cmd` shim has no `#!` line (it runs as `node.exe <script>`,
//! `platform::process`), so it is a native launcher here.

use super::{detect, AgentKind, AgentProvider};
use crate::platform;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

/// The variable that names an agent's executable (`None`: a custom agent).
pub fn override_var(kind: AgentKind) -> Option<&'static str> {
    Some(match kind {
        AgentKind::Claude => "CORTEX_CLAUDE_BIN",
        AgentKind::Codex => "CORTEX_CODEX_BIN",
        AgentKind::Qwen => "CORTEX_QWEN_BIN",
        AgentKind::Gemini => "CORTEX_GEMINI_BIN",
        AgentKind::Grok => "CORTEX_GROK_BIN",
        AgentKind::Custom => return None,
    })
}

/// The command looked up in the login shell PATH (`None`: a custom agent).
pub fn command_name(kind: AgentKind) -> Option<&'static str> {
    (kind != AgentKind::Custom).then(|| kind.id())
}

/// The name in messages: the agent's default name («Codex», «Gemini CLI»).
pub fn label(kind: AgentKind) -> String {
    match kind {
        AgentKind::Custom => "The agent".into(),
        k => AgentProvider::defaults(k).name,
    }
}

/// A bot engine's agent.
pub fn kind_of(p: crate::bots::model::Provider) -> AgentKind {
    use crate::bots::model::Provider;
    match p {
        Provider::Claude => AgentKind::Claude,
        Provider::Codex => AgentKind::Codex,
        Provider::Qwen => AgentKind::Qwen,
        Provider::Grok => AgentKind::Grok,
    }
}

/// The agent an executable stands for, from its file name (`codex`, `qwen.cmd`); `Custom` otherwise.
pub fn kind_of_bin(bin: &Path) -> AgentKind {
    let stem = bin
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    AgentKind::ALL
        .into_iter()
        .find(|k| command_name(*k) == Some(stem.as_str()))
        .unwrap_or(AgentKind::Custom)
}

/* ---------- The login shell ---------- */

/// Where commands are looked up: the login shell PATH (read once) and the folders searched after it.
/// `CORTEX_AGENTS_PATH` (tests, smokes) replaces both: no login shell, no usual folders.
struct Search {
    path: String,
    after: Vec<String>,
    fixed: bool,
}

fn search() -> &'static Search {
    static SEARCH: OnceLock<Search> = OnceLock::new();
    SEARCH.get_or_init(|| {
        let home = std::env::var(platform::paths::HOME_ENV_KEY).unwrap_or_default();
        if let Some(fixed) = std::env::var(super::store::ENV_AGENTS_PATH)
            .ok()
            .filter(|v| !v.trim().is_empty())
        {
            return Search {
                path: fixed,
                after: vec![],
                fixed: true,
            };
        }
        let shell = platform::process::shell_env()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| platform::process::FALLBACK_SHELL.into());
        let path = detect::login_shell_path(&shell, Duration::from_secs(5))
            .unwrap_or_else(|| detect::fallback_path(std::env::var("PATH").ok().as_deref(), &home));
        Search {
            path,
            after: platform::process::usual_bin_dirs(&home),
            fixed: false,
        }
    })
}

/// The login shell PATH (or `CORTEX_AGENTS_PATH`), read once.
pub fn login_path() -> &'static str {
    &search().path
}

/// A command (a plain word) in the login shell PATH, then in the usual folders and `extra`. Looked up
/// at every call (a few `stat`s: an agent or a `node` installed later is found without a restart, as
/// long as it lands in a folder already searched); the command is never run.
pub fn find_command(name: &str, extra: &[String]) -> Option<PathBuf> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    let s = search();
    let mut after = s.after.clone();
    after.extend(extra.iter().cloned());
    detect::locate(name, &s.path, &after, None).map(PathBuf::from)
}

/// The agent's own install folders (`~/.grok/bin`): not with `CORTEX_AGENTS_PATH`.
fn own_dirs(kind: AgentKind) -> Vec<String> {
    if search().fixed {
        return vec![];
    }
    let home = std::env::var(platform::paths::HOME_ENV_KEY).unwrap_or_default();
    match home.is_empty() {
        true => vec![],
        false => AgentProvider::known_directories(kind, &home),
    }
}

/* ---------- The executable ---------- */

/// `var` in `extra` (the last one wins), then in Cortex's environment; an empty value is no value.
pub fn override_value(extra: &[(String, String)], var: &str) -> Option<PathBuf> {
    extra
        .iter()
        .rev()
        .find(|(k, v)| k == var && !v.is_empty())
        .map(|(_, v)| PathBuf::from(v))
        .or_else(|| {
            std::env::var_os(var)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        })
}

/// `~/x` for a folder under `home`.
fn shown(dir: &str, home: &str) -> String {
    match (home.is_empty(), dir.strip_prefix(&format!("{home}/"))) {
        (false, Some(rest)) => format!("~/{rest}"),
        _ => dir.to_string(),
    }
}

/// «Codex not found: `codex` is not in the login shell PATH nor in ~/.local/bin, … Install it, or set
/// CORTEX_CODEX_BIN to its path.»
pub fn not_found_message(kind: AgentKind) -> String {
    let name = command_name(kind).unwrap_or("the command");
    let home = std::env::var(platform::paths::HOME_ENV_KEY).unwrap_or_default();
    let mut dirs = platform::process::install_bin_dirs(&home);
    for d in AgentProvider::known_directories(kind, &home) {
        if !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    let shown: Vec<String> = dirs.iter().map(|d| shown(d, &home)).collect();
    let where_ = match (platform::process::HAS_LOGIN_SHELL, shown.is_empty()) {
        (true, true) => "in the login shell PATH".to_string(),
        (true, false) => format!("in the login shell PATH nor in {}", shown.join(", ")),
        (false, true) => "in the PATH".to_string(),
        (false, false) => format!("in the PATH nor in {}", shown.join(", ")),
    };
    let fix = match override_var(kind) {
        Some(v) => format!("Install it, or set {v} to its path."),
        None => "Install it, or set its path in Settings › Agents.".into(),
    };
    format!("{} not found: `{name}` is not {where_}. {fix}", label(kind))
}

/// The executable of `kind`: `CORTEX_<AGENT>_BIN` (`extra` first, then Cortex's environment), then the
/// login shell PATH, the usual folders and the agent's own. `Err`: [`not_found_message`].
pub fn resolve(kind: AgentKind, extra: &[(String, String)]) -> Result<PathBuf, String> {
    if let Some(p) = override_var(kind).and_then(|v| override_value(extra, v)) {
        return Ok(p);
    }
    command_name(kind)
        .and_then(|name| find_command(name, &own_dirs(kind)))
        .ok_or_else(|| not_found_message(kind))
}

/* ---------- The PATH it starts with ---------- */

/// What runs an executable, from its `#!` line (only its first bytes are read).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Interpreter {
    /// A binary, or a script whose interpreter is not Node: nothing to add.
    Native,
    /// `#!/usr/bin/env node` (or `env -S node …`): `node` must be on the PATH.
    NodeOnPath,
    /// `#!/some/where/node`: that file.
    NodeAt(PathBuf),
}

fn base_name(token: &str) -> &str {
    token.rsplit(['/', '\\']).next().unwrap_or(token)
}

pub fn interpreter(bin: &Path) -> Interpreter {
    use std::io::Read;
    let mut head = [0u8; 256];
    let n = std::fs::File::open(bin)
        .and_then(|mut f| f.read(&mut head))
        .unwrap_or(0);
    let text = String::from_utf8_lossy(&head[..n]);
    let Some(line) = text.lines().next().and_then(|l| l.strip_prefix("#!")) else {
        return Interpreter::Native;
    };
    let mut tokens = line.split_whitespace();
    let Some(program) = tokens.next() else {
        return Interpreter::Native;
    };
    match base_name(program) {
        "node" => Interpreter::NodeAt(PathBuf::from(program)),
        "env" => {
            // The first word that is neither an option of `env` nor a `NAME=value`.
            let target = tokens.find(|t| !t.starts_with('-') && !t.contains('='));
            match target {
                Some("node") => Interpreter::NodeOnPath,
                _ => Interpreter::Native,
            }
        }
        _ => Interpreter::Native,
    }
}

fn executable(p: &Path) -> bool {
    std::fs::metadata(p)
        .map(|m| m.is_file() && platform::fs_safety::is_executable(&m, p))
        .unwrap_or(false)
}

/// «Codex needs Node.js: …» with what to do.
pub fn needs_node_message(kind: AgentKind, bin: &Path) -> String {
    let install = "Install Node.js (from nodejs.org, Homebrew or nvm) and restart Cortex";
    let fix = match override_var(kind) {
        Some(v) => format!("{install}, or set {v} to a build that runs without it."),
        None => format!("{install}."),
    };
    format!(
        "{} needs Node.js: {} is a Node.js script and no `node` was found next to it, in the login shell \
         PATH or in Cortex's PATH. {fix}",
        label(kind),
        bin.display()
    )
}

/// The PATH `bin` starts with, built on `base` (the PATH it would get otherwise; `None`: empty).
/// `login_node`: the login shell's `node`, asked only when there is none next to `bin`.
/// `Ok(None)`: nothing to change. `Err`: [`needs_node_message`].
pub fn launch_path_with(
    kind: AgentKind,
    bin: &Path,
    base: Option<&str>,
    login_node: impl FnOnce() -> Option<PathBuf>,
) -> Result<Option<String>, String> {
    let base = base.unwrap_or("");
    match interpreter(bin) {
        Interpreter::Native => Ok(None),
        Interpreter::NodeAt(node) if executable(&node) => Ok(None),
        Interpreter::NodeAt(_) => Err(needs_node_message(kind, bin)),
        Interpreter::NodeOnPath => {
            // The folder `bin` was found in (not its link target): npm's global bin, nvm, Homebrew.
            let next_to = bin
                .parent()
                .filter(|d| !d.as_os_str().is_empty() && executable(&d.join("node")))
                .map(Path::to_path_buf);
            let dir =
                next_to.or_else(|| login_node().and_then(|n| n.parent().map(Path::to_path_buf)));
            let sep = platform::process::PATH_LIST_SEPARATOR;
            match dir {
                Some(d) => {
                    let d = d.to_string_lossy().into_owned();
                    if base.split(sep).next() == Some(d.as_str()) {
                        return Ok(None);
                    }
                    Ok(Some(match base.is_empty() {
                        true => d,
                        false => format!("{d}{sep}{base}"),
                    }))
                }
                // Not found elsewhere, but on the PATH it would get anyway: nothing to add.
                None if detect::locate("node", base, &[], None).is_some() => Ok(None),
                None => Err(needs_node_message(kind, bin)),
            }
        }
    }
}

/// [`launch_path_with`] with the login shell's `node` (or `CORTEX_AGENTS_PATH`'s).
pub fn launch_path(
    kind: AgentKind,
    bin: &Path,
    base: Option<&str>,
) -> Result<Option<String>, String> {
    launch_path_with(kind, bin, base, || find_command("node", &[]))
}

/// The environment of a process about to start `bin`: `env` (its own entries; spawned after Cortex's
/// environment, the last `PATH` wins) gets the `PATH` it needs at the end. Its base is `env`'s own
/// `PATH`, else Cortex's.
pub fn apply(kind: AgentKind, bin: &Path, env: &mut Vec<(String, String)>) -> Result<(), String> {
    let base = platform::process::path_in(env)
        .map(|p| p.to_string_lossy().into_owned())
        .or_else(|| std::env::var("PATH").ok());
    if let Some(p) = launch_path(kind, bin, base.as_deref())? {
        env.push(("PATH".into(), p));
    }
    Ok(())
}
