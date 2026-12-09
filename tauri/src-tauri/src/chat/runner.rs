//! A Claude Code turn (port of `ClaudeChatRunner`/`ChatInvocation`/`AgentProcess`): arguments,
//! executable, process in its own group with stdout and stderr on the same pipe (like Swift), reading
//! by lines, waiting for the exit without reaping the process until it is known to have exited (so a
//! Stop never signals a reused pid), Stop = SIGTERM to the group and SIGKILL after the timeout. No
//! shell: the arguments are passed separately, the prompt is the argument after `-p`.

use super::model::ChatMode;
use super::permissions::{dangerous_arguments, BashAccess, ChatPermissions};
use std::io::Read;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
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
        "--permission-mode".into(),
        mode.permission_mode().into(),
        "--setting-sources".into(),
        if permissions.project_servers {
            PROJECT_SETTING_SOURCES
        } else {
            USER_SETTING_SOURCES
        }
        .into(),
    ];
    args.extend(tool_arguments(mode, permissions, known_mcp, in_worktree));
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

/* ---------- Eseguibile ---------- */

static LOGIN_SHELL_CLAUDE: OnceLock<Option<PathBuf>> = OnceLock::new();

/// `claude` in the login shell PATH, only once, with a timeout (like `AgentDetector`: only
/// `command -v` is asked, no environment printed, `claude` is not run).
fn claude_from_login_shell() -> Option<PathBuf> {
    from_login_shell("claude", &LOGIN_SHELL_CLAUDE)
}

/// T22a: an executable `name` (a plain word) in the login shell PATH, asked once per `cache`, with a
/// timeout; the executable is never run.
pub fn from_login_shell(name: &str, cache: &'static OnceLock<Option<PathBuf>>) -> Option<PathBuf> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    cache
        .get_or_init(|| {
            let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
            let child = Command::new(shell)
                .args(["-l", "-c", &format!("command -v {name}")])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .process_group(0)
                .spawn()
                .ok()?;
            let pid = child.id() as i32;
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(child.wait_with_output());
            });
            match rx.recv_timeout(Duration::from_secs(5)) {
                Ok(Ok(out)) if out.status.success() => {
                    let line = String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .last()
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let p = PathBuf::from(line);
                    (p.is_absolute() && p.is_file()).then_some(p)
                }
                Ok(_) => None,
                Err(_) => {
                    // SAFETY: signal to the group of the shell we launched.
                    unsafe {
                        libc::kill(-pid, libc::SIGKILL);
                    }
                    None
                }
            }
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

fn signal_group(pid: i32, sig: i32) {
    if pid <= 0 {
        return;
    }
    // SAFETY: signals to the group (and the group leader) we created; the pid has not been reaped
    // yet, so it cannot have been reused.
    unsafe {
        libc::kill(-pid, sig);
        libc::kill(pid, sig);
    }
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
            signal_group(self.pid, libc::SIGTERM);
        }
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            std::thread::sleep(me.kill_timeout);
            let mut s = me.state.lock().unwrap_or_else(|e| e.into_inner());
            if !s.exited {
                s.killed = true;
                signal_group(me.pid, libc::SIGKILL);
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
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(writer)
        .stderr(writer2)
        .process_group(0);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn()?;
    // The write ends live in the `Command`: they must be closed here, or the read never ends.
    drop(cmd);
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
        // SAFETY: siginfo_t zeroed and filled by waitid; pid is our child.
        unsafe {
            let mut info: libc::siginfo_t = std::mem::zeroed();
            loop {
                let rc = libc::waitid(
                    libc::P_PID,
                    pid as libc::id_t,
                    &mut info,
                    libc::WEXITED | libc::WNOWAIT,
                );
                if rc == 0 || std::io::Error::last_os_error().raw_os_error() != Some(libc::EINTR) {
                    break;
                }
            }
        }
        if let Ok(mut s) = ctl.state.lock() {
            s.exited = true;
        }
        let (code, signal) = match child.wait() {
            Ok(st) => (st.code(), st.signal()),
            Err(_) => (None, None),
        };
        let _ = tx_wait.send(RunMsg::Exited { code, signal });
    });

    Ok(Running { control, rx, tx })
}
