//! A Claude Code turn (port of `ClaudeChatRunner`/`ChatInvocation`/`AgentProcess`): arguments,
//! executable, process in its own group with stdout and stderr on the same pipe (like Swift), reading
//! by lines, waiting for the exit without reaping the process until it is known to have exited (so a
//! Stop never signals a reused pid), Stop = SIGTERM to the group and SIGKILL after the timeout. No
//! shell: the arguments are passed separately, the prompt is the argument after `-p`.

use super::model::ChatMode;
use super::permissions::{dangerous_arguments, BashAccess, ChatPermissions, McpAccess};
use crate::platform;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

pub const ENV_CLAUDE_BIN: &str = "CORTEX_CLAUDE_BIN";

pub const USER_SETTING_SOURCES: &str = "user";
pub const PROJECT_SETTING_SOURCES: &str = "user,project,local";

/// The prompt after `-p`: if it starts with «-» a space is prepended.
pub fn safe_prompt(prompt: &str) -> String {
    if prompt.starts_with('-') {
        format!(" {prompt}")
    } else {
        prompt.to_string()
    }
}

/// Edit and Write granted only inside the working folder, and never on its `.git` (T14, R-3): for an
/// Edit chat in a Session's worktree, which bots treat as a safe target.
pub const WORKTREE_EDIT_GRANTS: [&str; 2] = ["Edit(./**)", "Write(./**)"];
pub const WORKTREE_GIT_DENY: [&str; 4] = [
    "Edit(./.git)",
    "Edit(./.git/**)",
    "Write(./.git)",
    "Write(./.git/**)",
];

/// `--tools`/`--allowedTools`/`--disallowedTools`: the mode decides Edit/Write, the Bash and MCP
/// permissions. `in_worktree`: Edit and Write are granted only inside the folder (T14, R-3); in the
/// main folder they stay as in Swift.
pub fn tool_arguments(
    mode: ChatMode,
    p: &ChatPermissions,
    known_mcp: &[String],
    in_worktree: bool,
) -> Vec<String> {
    let mut tools: Vec<String> = mode.tools().into_iter().map(String::from).collect();
    let mut allowed = tools.clone();
    let mut disallowed: Vec<String> = mode
        .disallowed_tools()
        .into_iter()
        .map(String::from)
        .collect();
    if in_worktree && mode.writes() {
        allowed.retain(|t| t != "Edit" && t != "Write");
        allowed.extend(WORKTREE_EDIT_GRANTS.iter().map(|s| s.to_string()));
        disallowed.extend(WORKTREE_GIT_DENY.iter().map(|s| s.to_string()));
    }
    match p.bash {
        BashAccess::Off => {}
        BashAccess::Rules => {
            tools.push("Bash".into());
            allowed.extend(p.bash_rules.iter().cloned());
            disallowed.retain(|t| t != "Bash");
        }
        BashAccess::Full => {
            tools.push("Bash".into());
            allowed.push("Bash".into());
            disallowed.retain(|t| t != "Bash");
        }
    }
    allowed.extend(p.mcp_allowed(known_mcp));
    vec![
        "--tools".into(),
        tools.join(","),
        "--allowedTools".into(),
        allowed.join(" "),
        "--disallowedTools".into(),
        disallowed.join(" "),
    ]
}

/// A turn's arguments. `Err` with the problems (invalid rules, invalid model).
#[allow(clippy::too_many_arguments)]
pub fn arguments(
    prompt: &str,
    session_id: &str,
    resume: bool,
    mode: ChatMode,
    permissions: &ChatPermissions,
    known_mcp: &[String],
    model: Option<&str>,
    in_worktree: bool,
) -> Result<Vec<String>, Vec<String>> {
    let mut issues = permissions.issues();
    let model = model.map(str::trim).filter(|m| !m.is_empty());
    if let Some(m) = model {
        if m.contains(char::is_whitespace) || m.starts_with('-') {
            issues.push(
                "The model must be a single name, without spaces (e.g. sonnet, opus).".into(),
            );
        }
        if !dangerous_arguments(&[m.to_string()]).is_empty() {
            issues.push(format!(
                "Arguments not allowed in the chat (they skip permissions): {m}."
            ));
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let mut args: Vec<String> = vec![
        "-p".into(),
        safe_prompt(prompt),
        "--output-format".into(),
        "stream-json".into(),
        "--verbose".into(),
        "--include-partial-messages".into(),
        if resume { "--resume" } else { "--session-id" }.into(),
        session_id.into(),
    ];
    // T33: Full passes no permission mode and no tool flags: the built-in tools (Bash included) and
    // the user's settings and MCP servers decide, as in a terminal. Its setting sources are always
    // the user's only: a headless turn has no workspace-trust prompt, and with no mode forced a
    // repo's own `.claude` settings (hooks, allow rules, `defaultMode`) would govern the turn.
    if let Some(pm) = mode.permission_mode() {
        args.extend(["--permission-mode".into(), pm.into()]);
    }
    args.extend([
        "--setting-sources".into(),
        if permissions.project_servers && mode != ChatMode::Full {
            PROJECT_SETTING_SOURCES
        } else {
            USER_SETTING_SOURCES
        }
        .into(),
    ]);
    if mode != ChatMode::Full {
        args.extend(tool_arguments(mode, permissions, known_mcp, in_worktree));
    }
    if let Some(m) = model {
        args.push("--model".into());
        args.push(m.into());
    }
    Ok(args)
}

/// T22f: an area chat turn whose messages have attachments: [`arguments`] plus, for each attachments
/// folder, `--add-dir <dir>` (the flag bot turns already pass) and `Edit(/<dir>/**)` `Write(/<dir>/**)`
/// in `--disallowedTools` (a rule's `//` prefix is an absolute path in Claude Code's permission rules),
/// so `Read` reaches the copies and nothing writes there. With `attach_dirs` empty the arguments are
/// exactly [`arguments`]' (byte-identical argv without attachments).
#[allow(clippy::too_many_arguments)]
pub fn arguments_with_attachments(
    prompt: &str,
    session_id: &str,
    resume: bool,
    mode: ChatMode,
    permissions: &ChatPermissions,
    known_mcp: &[String],
    model: Option<&str>,
    in_worktree: bool,
    attach_dirs: &[String],
) -> Result<Vec<String>, Vec<String>> {
    let mut args = arguments(
        prompt,
        session_id,
        resume,
        mode,
        permissions,
        known_mcp,
        model,
        in_worktree,
    )?;
    if attach_dirs.is_empty() {
        return Ok(args);
    }
    if let Some(i) = args.iter().position(|a| a == "--disallowedTools") {
        if let Some(list) = args.get_mut(i + 1) {
            for d in attach_dirs {
                for tool in ["Edit", "Write"] {
                    if !list.is_empty() {
                        list.push(' ');
                    }
                    list.push_str(&format!("{tool}(/{d}/**)"));
                }
            }
        }
    }
    for d in attach_dirs {
        args.push("--add-dir".into());
        args.push(d.clone());
    }
    Ok(args)
}

/// T33: the one-line note on the chat's mode, sent to the agent with every area chat turn, so it
/// can tell the user why a tool is missing (`mode`: the turn's effective mode, after any downgrade).
pub fn mode_line(mode: ChatMode, p: &ChatPermissions) -> String {
    let bash = match p.bash {
        BashAccess::Off => "no Bash".to_string(),
        BashAccess::Rules => format!("Bash only for: {}", p.bash_rules.join(", ")),
        BashAccess::Full => "Bash allowed".to_string(),
    };
    let bash = if p.mcp != McpAccess::None || p.project_servers {
        format!("{bash}, plus the MCP tools this chat allows")
    } else {
        bash
    };
    let tail = "If a tool you need is missing or refused, say which one and that the user can change the mode in the chat's mode menu.";
    match mode {
        ChatMode::ReadOnly => {
            format!("Cortex chat, mode Read: Read Glob Grep only, {bash}, no file edits. {tail}")
        }
        ChatMode::Plan => format!(
            "Cortex chat, mode Plan: Read Glob Grep only, {bash}, no file edits; propose a plan. {tail}"
        ),
        ChatMode::Edit => format!(
            "Cortex chat, mode Edit: Read Glob Grep Edit Write, {bash}, edits inside the working folder. {tail}"
        ),
        ChatMode::Full => "Cortex chat, mode Full: same tools as a terminal claude; the user's Claude Code settings decide permissions, and a tool they do not allow is refused without asking (this turn is headless). If a tool is refused, say which one: the user can allow it in their Claude Code settings or continue in a terminal.".to_string(),
    }
}

/// T33: `args` plus the mode line as `--append-system-prompt` (area chats only; bot, Ask and Cortex
/// turns have their own system prompt).
pub fn with_mode_line(mut args: Vec<String>, line: String) -> Vec<String> {
    args.push("--append-system-prompt".into());
    args.push(line);
    args
}

/* ---------- Eseguibile ---------- */

static LOGIN_SHELL_CLAUDE: OnceLock<Option<PathBuf>> = OnceLock::new();

/// `claude` in the login shell PATH, only once, with a timeout (like `AgentDetector`: only
/// `command -v` is asked, no environment printed, `claude` is not run).
fn claude_from_login_shell() -> Option<PathBuf> {
    from_login_shell("claude", &LOGIN_SHELL_CLAUDE)
}

static LOGIN_SHELL_PATH: OnceLock<String> = OnceLock::new();

/// The login shell PATH, read once: interactive first (`.zshrc`, where `~/.local/bin`, nvm and the
/// like often live), then login only, then the app's PATH plus the usual folders.
fn login_search_path() -> &'static str {
    LOGIN_SHELL_PATH.get_or_init(|| {
        let shell = platform::process::shell_env()
            .unwrap_or_else(|| platform::process::FALLBACK_SHELL.into());
        crate::agents::detect::login_shell_path(&shell, Duration::from_secs(5)).unwrap_or_else(
            || {
                let home = std::env::var(platform::paths::HOME_ENV_KEY).unwrap_or_default();
                crate::agents::detect::fallback_path(std::env::var("PATH").ok().as_deref(), &home)
            },
        )
    })
}

/// T22a: an executable `name` (a plain word) in the login shell PATH (then in the usual folders),
/// asked once per `cache`; the executable is never run.
pub fn from_login_shell(name: &str, cache: &'static OnceLock<Option<PathBuf>>) -> Option<PathBuf> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    cache
        .get_or_init(|| {
            let home = std::env::var(platform::paths::HOME_ENV_KEY).unwrap_or_default();
            let known: Vec<String> = crate::agents::detect::fallback_path(None, &home)
                .split(platform::process::PATH_LIST_SEPARATOR)
                .map(String::from)
                .collect();
            crate::agents::detect::locate(name, login_search_path(), &known, None)
                .map(PathBuf::from)
        })
        .clone()
}

/// The executable: the configured one, then `CORTEX_CLAUDE_BIN`, then the login shell.
/// `Err(path searched)` if it is not there.
pub fn resolve_claude(configured: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(p) = configured {
        return Ok(p.to_path_buf());
    }
    if let Some(v) = std::env::var_os(ENV_CLAUDE_BIN).filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(v));
    }
    claude_from_login_shell().ok_or_else(|| "claude (login shell PATH)".into())
}

/* ---------- Processo ---------- */

/// Messages from the process to the turn loop (plus `ContinueWaiting` from the UI).
#[derive(Debug)]
pub enum RunMsg {
    Line(String),
    Eof,
    Exited {
        code: Option<i32>,
        signal: Option<i32>,
    },
    ContinueWaiting,
}

#[derive(Default)]
struct ProcState {
    exited: bool,
    stopped: bool,
    killed: bool,
}

/// Control of the running process: Stop and state.
pub struct ProcControl {
    pid: i32,
    state: Mutex<ProcState>,
    kill_timeout: Duration,
}

impl ProcControl {
    pub fn pid(&self) -> i32 {
        self.pid
    }

    /// «Stop»: SIGTERM to the group, SIGKILL after the timeout if it has not exited yet.
    pub fn stop(self: &Arc<Self>) {
        {
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if s.exited || s.stopped {
                return;
            }
            s.stopped = true;
            platform::process::signal(self.pid, platform::process::SIGTERM);
        }
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            std::thread::sleep(me.kill_timeout);
            let mut s = me.state.lock().unwrap_or_else(|e| e.into_inner());
            if !s.exited {
                s.killed = true;
                platform::process::signal(me.pid, platform::process::SIGKILL);
            }
        });
    }

    pub fn stopped_killed(&self) -> (bool, bool) {
        let s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        (s.stopped, s.killed)
    }

    pub fn has_exited(&self) -> bool {
        self.state.lock().map(|s| s.exited).unwrap_or(true)
    }
}

pub struct Running {
    pub control: Arc<ProcControl>,
    pub rx: Receiver<RunMsg>,
    pub tx: Sender<RunMsg>,
}

/// Launches the process. `Err(NotFound)` = executable missing.
pub fn spawn(
    bin: &Path,
    args: &[String],
    cwd: &str,
    env: &[(String, String)],
    kill_timeout: Duration,
) -> std::io::Result<Running> {
    let (mut reader, writer) = std::io::pipe()?;
    let writer2 = writer.try_clone()?;
    let path = platform::process::path_in(env);
    // Windows, `claude.cmd` (review fix T27 S2): a prompt the batch line cannot carry goes on stdin.
    let on_stdin = platform::process::prompt_on_stdin(bin, args, path);
    let mut cmd = match &on_stdin {
        Some((rest, _)) => platform::process::command_in(bin, rest, path)?,
        None => platform::process::command_in(bin, args, path)?,
    };
    cmd.current_dir(cwd)
        .stdin(if on_stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(writer)
        .stderr(writer2);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = platform::process::spawn_in_group(&mut cmd)?;
    // The write ends live in the `Command`: they must be closed here, or the read never ends.
    drop(cmd);
    if let (Some((_, prompt)), Some(mut stdin)) = (on_stdin, child.stdin.take()) {
        std::thread::spawn(move || {
            use std::io::Write;
            let _ = stdin.write_all(prompt.as_bytes());
        });
    }
    let pid = child.id() as i32;
    let control = Arc::new(ProcControl {
        pid,
        state: Mutex::new(ProcState::default()),
        kill_timeout,
    });
    let (tx, rx) = std::sync::mpsc::channel();

    let tx_read = tx.clone();
    std::thread::spawn(move || {
        let mut buf = super::stream::LineBuffer::default();
        let mut chunk = vec![0u8; 16 * 1024];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    for l in buf.append(&chunk[..n]) {
                        if tx_read.send(RunMsg::Line(l)).is_err() {
                            return;
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        if let Some(l) = buf.finish() {
            let _ = tx_read.send(RunMsg::Line(l));
        }
        let _ = tx_read.send(RunMsg::Eof);
    });

    let tx_wait = tx.clone();
    let ctl = Arc::clone(&control);
    std::thread::spawn(move || {
        // Wait for the exit WITHOUT reaping (WNOWAIT): until the pid is reaped a concurrent Stop cannot
        // hit a reused process. Then mark «exited» and reap.
        platform::process::wait_exit_no_reap(pid);
        if let Ok(mut s) = ctl.state.lock() {
            s.exited = true;
        }
        let waited = child.wait();
        platform::process::release(pid);
        let (code, signal) = match waited {
            Ok(st) => (st.code(), platform::process::exit_signal(&st)),
            Err(_) => (None, None),
        };
        let _ = tx_wait.send(RunMsg::Exited { code, signal });
    });

    Ok(Running { control, rx, tx })
}
