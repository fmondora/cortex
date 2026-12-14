//! Processes (I28, T27a–T27b): spawn in a group, signals to the group (soft, then hard), exit observed
//! without reaping, liveness; the shell, the search PATH and how a program is launched. Port of
//! `ProcessGroup.swift` (was `process_group.rs`).
//!
//! macOS: the child is the group leader (`setsid` in the PTY, `process_group(0)` for the others), so
//! `kill(-pid, …)` reaches the grandchildren too. No recurring timer: each step of the escalation is
//! a one-off wait on a thread.
//! Windows (T27b): one Job Object per spawned tree (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, the child
//! assigned while suspended); the soft signals are a Ctrl+Break to the child's process group, `SIGKILL`
//! is `TerminateJobObject`; the exit is observed with `WaitForSingleObject` on a process handle kept
//! open (so the pid is never reused while Cortex may signal it); liveness from the job's active
//! processes and `GetExitCodeProcess`. Compiled, not run.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

/// A signal number (the Unix numbering; on Windows the same numbers name the same intent).
pub type Signal = i32;

pub use imp::{
    adopt, batch_args_refused, exit_signal, group_alive, is_alive, pid_alive, process_args,
    program_name, pty_foreground_group, release, shell_env, signal, signal_group, spawn_in_group,
    terminal_agent, wait_exit_no_reap, FALLBACK_SHELL, HAS_LOGIN_SHELL, INTERACTIVE_SHELL_ARGS,
    PATH_LIST_SEPARATOR, PLATFORM_INTERPRETERS, PLATFORM_WRAPPERS, PTY_SOFT_STOP_IS_CLOSE,
    SHELL_ENV_KEY, SIGABRT, SIGBUS, SIGHUP, SIGINT, SIGKILL, SIGSEGV, SIGTERM, SMOKE_SHELL_ARGV,
};

pub type IsDone = Arc<dyn Fn() -> bool + Send + Sync>;
pub type WillSend = Arc<dyn Fn(Signal) + Send + Sync>;

/// To the group; to the leader only until it has been reaped (`reaped()` false): after reaping its pid
/// may belong to another process.
fn send(pid: i32, sig: Signal, reaped: &Option<IsDone>) {
    if reaped.as_ref().is_some_and(|r| r()) {
        signal_group(pid, sig);
    } else {
        signal(pid, sig);
    }
}

/// Sends the signals in sequence: the first at once, each following one after `interval` and only if
/// `is_done()` is still false. `will_send` is called before every signal after the first.
/// `reaped`: true when the leader may already have been reaped (from then on only the group).
/// Terminals: `[SIGHUP, SIGTERM, SIGKILL]`; agents: `[SIGTERM, SIGKILL]`.
pub fn escalate(
    pid: i32,
    signals: &[Signal],
    interval: Duration,
    is_done: IsDone,
    will_send: Option<WillSend>,
    reaped: Option<IsDone>,
) {
    let Some((&first, rest)) = signals.split_first() else {
        return;
    };
    if pid <= 0 {
        return;
    }
    send(pid, first, &reaped);
    if rest.is_empty() {
        return;
    }
    let rest = rest.to_vec();
    std::thread::spawn(move || {
        for sig in rest {
            std::thread::sleep(interval);
            if is_done() {
                return;
            }
            if let Some(w) = &will_send {
                w(sig);
            }
            send(pid, sig, &reaped);
        }
    });
}

/// The name of a signal that ends a program (`SIGKILL`…), for the messages.
pub fn signal_name(sig: Signal) -> Option<&'static str> {
    match sig {
        SIGKILL => Some("SIGKILL"),
        SIGTERM => Some("SIGTERM"),
        SIGINT => Some("SIGINT"),
        SIGHUP => Some("SIGHUP"),
        SIGSEGV => Some("SIGSEGV"),
        SIGABRT => Some("SIGABRT"),
        SIGBUS => Some("SIGBUS"),
        _ => None,
    }
}

/// `<shell> -c <command>`: the program and arguments of a pipeline command (Windows:
/// `cmd.exe /d /s /c <command>`).
pub fn shell_command(command: &str) -> (PathBuf, Vec<String>) {
    imp::shell_command(command)
}

/// The command that runs `program` with `args`. macOS: `Command::new(program).args(args)`. Windows: an
/// npm cmd-shim runs as `node.exe <script>` ([`npm_shim_target`], review fix T29b H1); any other
/// `.cmd`/`.bat` through `cmd.exe /d /s /c` with every argument quoted for `cmd.exe` ([`cmd_line`]),
/// or refused by name ([`batch_refusal`]); `cmd.exe /c <command>` (pipelines) passes the command as
/// written.
pub fn command<S: AsRef<OsStr>>(program: &Path, args: &[S]) -> std::io::Result<Command> {
    imp::command(program, args)
}

/// [`command`] for a child whose `PATH` will be `path` (`None`: Cortex's own). macOS: the same as
/// [`command`] (std resolves a bare name with the child's `PATH`). Windows (review fix T27 S1): a bare
/// name (no folder, no extension) is looked up in that `PATH` × `PATHEXT` first, so `npm`/`npx` (`.cmd`
/// shims, which std never finds: it appends `.exe` only) run through `cmd.exe` like any batch file.
pub fn command_in<S: AsRef<OsStr>>(
    program: &Path,
    args: &[S],
    path: Option<&OsStr>,
) -> std::io::Result<Command> {
    imp::command_in(program, args, path)
}

/// Review fix (T27 S2): a `claude -p <prompt>` whose prompt a batch-file launcher cannot carry (a line
/// break, or a command line past cmd.exe's limit) goes on stdin instead: `Some((args without the prompt,
/// prompt))`. macOS: always `None` (the argv is unchanged).
pub fn prompt_on_stdin(
    program: &Path,
    args: &[String],
    path: Option<&OsStr>,
) -> Option<(Vec<String>, String)> {
    imp::prompt_on_stdin(program, args, path)
}

/// The `PATH` of an environment list (Windows names are case-insensitive: `Path`).
pub fn path_in(env: &[(String, String)]) -> Option<&OsStr> {
    env.iter()
        .rev()
        .find(|(k, _)| k.eq_ignore_ascii_case("PATH"))
        .map(|(_, v)| OsStr::new(v.as_str()))
}

/// cmd.exe's command-line limit (8191 characters), with a margin for `cmd.exe` and its switches.
pub const CMD_LINE_LIMIT: usize = 8000;

/// The pure part of [`prompt_on_stdin`]: `-p <prompt>` first, the launcher a batch file, and the line
/// not carriable. Tested on every target.
pub fn split_prompt_for_batch(
    program: &str,
    args: &[String],
    is_batch: bool,
) -> Option<(Vec<String>, String)> {
    if !is_batch || args.len() < 2 || args[0] != "-p" {
        return None;
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let carried = cmd_line(program, &refs).is_some_and(|l| l.len() <= CMD_LINE_LIMIT);
    if carried {
        return None;
    }
    let mut rest = vec![args[0].clone()];
    rest.extend(args[2..].iter().cloned());
    Some((rest, args[1].clone()))
}

/// The folders searched after the login shell's PATH (macOS: Homebrew, `/usr/local/bin`,
/// `~/.local/bin`, the system folders).
pub fn usual_bin_dirs(home: &str) -> Vec<String> {
    imp::usual_bin_dirs(home)
}

/// I36: the folders where agent CLIs are usually installed, named when one is not found (macOS:
/// Homebrew, `/usr/local/bin`, `~/.local/bin`; Windows: none, the PATH is the app's).
pub fn install_bin_dirs(home: &str) -> Vec<String> {
    imp::install_bin_dirs(home)
}

/// A program named with a folder (`./x`, `/usr/bin/x`; on Windows also `C:\x`, `.\x`).
pub fn is_path_like(name: &str) -> bool {
    imp::is_path_like(name)
}

/// An absolute program path (macOS: starts with `/`).
pub fn is_absolute_program(path: &str) -> bool {
    imp::is_absolute_program(path)
}

/// The files that would run `name` from `dir` (macOS: `dir/name`; Windows: `dir\name` plus each
/// `PATHEXT` extension).
pub fn executable_candidates(dir: &str, name: &str) -> Vec<String> {
    imp::executable_candidates(dir, name)
}

/// The order in which [`executable_candidates`] over a whole PATH are tried (macOS: as listed;
/// Windows: [`native_first`], review fix T29b H1).
pub fn search_order(candidates: Vec<String>) -> Vec<String> {
    imp::search_order(candidates)
}

/// The git Cortex runs (review fix T29b H2). macOS: `/usr/bin/git`. Windows: the first `git.exe` on
/// Cortex's PATH (`git.exe` if none: the spawn then says it is missing).
pub fn git_program() -> PathBuf {
    imp::git_program()
}

/// The curl of the MCP HTTP probe (review fix T29b H2). macOS: `/usr/bin/curl`. Windows: the system's
/// `%SystemRoot%\System32\curl.exe` (shipped since Windows 10 1803).
pub fn curl_program() -> PathBuf {
    imp::curl_program()
}

/// What [`windows_program_name`] gives for an ambiguous name: an 8.3 short name or one with a `:`
/// (listed as a wrapper on Windows).
pub const WINDOWS_SHORT_NAME: &str = "~8.3";

/// Extensions Windows may run or hand to a host (dropped from a name, repeatedly).
const RUNNABLE_EXTENSIONS: &[&str] = &[
    ".exe", ".com", ".cmd", ".bat", ".ps1", ".psm1", ".vbs", ".vbe", ".js", ".jse", ".wsf", ".wsh",
    ".msc", ".hta", ".pif", ".scr", ".cpl", ".lnk", ".msi",
];

/// The program's name as the permission lists know it, normalized the way Windows resolves it:
/// the last component split on `\` or `/`, lower case, a drive prefix (`c:cmd.exe`) dropped,
/// trailing dots and spaces trimmed and runnable extensions dropped until nothing changes
/// (`C:\x\POWERSHELL.EXE.` = `powershell`). An 8.3 short name (`~` then a digit) or a name that
/// still has a `:` (an alternate stream) becomes `~8.3`, listed as a wrapper. Pure: tested on every
/// target.
pub fn windows_program_name(program: &str) -> String {
    let mut name = program
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(program)
        .to_lowercase();
    let b = name.as_bytes();
    if b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        name = name[2..].to_string();
    }
    if name.contains(':')
        || name
            .as_bytes()
            .windows(2)
            .any(|w| w[0] == b'~' && w[1].is_ascii_digit())
    {
        return WINDOWS_SHORT_NAME.to_string();
    }
    loop {
        let before = name.clone();
        name = name.trim_end_matches(['.', ' ']).to_string();
        for ext in RUNNABLE_EXTENSIONS {
            if let Some(stem) = name.strip_suffix(ext) {
                if !stem.is_empty() {
                    name = stem.to_string();
                }
            }
        }
        if name == before {
            return name;
        }
    }
}

/* ---------- cmd.exe quoting (pure, tested on every target) ---------- */

/// One argument quoted for a `cmd.exe /d /s /c "…"` line that runs a batch file: always in double
/// quotes, so `^ & | < > ( )` stay literal both when `cmd.exe` reads the line and when the batch file
/// passes it on with `%*`; an inner `"` is doubled (`""`, still inside the quotes for `cmd.exe`, a
/// literal quote for the program's C runtime); backslashes before a quote or the end are doubled (the
/// C runtime's rule); `%` becomes `%%cd:~,%` (expands to a lone `%`: no variable can be named).
/// `None` for an argument `cmd.exe` cannot carry (a line break or a NUL).
pub fn quote_for_cmd(arg: &str) -> Option<String> {
    if arg.contains(['\n', '\r', '\0']) {
        return None;
    }
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => {
                backslashes += 1;
                continue;
            }
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2));
                out.push_str("\"\"");
            }
            '%' => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                out.push_str("%%cd:~,%");
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                out.push(c);
            }
        }
        backslashes = 0;
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    Some(out)
}

/// The raw text after `cmd.exe` that runs `program` (a batch file) with `args`:
/// `/e:ON /v:OFF /d /s /c ""<program>" "<arg>" …"`. `/v:OFF`: no delayed expansion, so `!VAR!` stays
/// literal even when the registry turns it on (review fix T27 S3, as Rust std's batch launcher);
/// `/e:ON`: command extensions, which `%%cd:~,%` needs; `/d`: no AutoRun commands; `/s`: only the
/// outer quotes are stripped. `None` if an argument cannot be carried.
pub fn cmd_line(program: &str, args: &[&str]) -> Option<String> {
    let mut line = quote_for_cmd(program)?;
    for a in args {
        line.push(' ');
        line.push_str(&quote_for_cmd(a)?);
    }
    Some(format!("/e:ON /v:OFF /d /s /c \"{line}\""))
}

/// Review fix (T27 N3): the characters an argument may not hold when a terminal agent is a batch file
/// (CreateProcess runs it through `cmd.exe /c` with C-runtime quoting, where `%` expands even inside
/// quotes). Tested on every target.
pub const BATCH_ARG_REFUSED: &[char] = &['%', '!', '^', '&', '|', '<', '>', '"', '\n', '\r'];

/// The arguments of [`BATCH_ARG_REFUSED`] (pure).
pub fn refused_batch_args(args: &[String]) -> Vec<String> {
    args.iter()
        .filter(|a| a.contains(BATCH_ARG_REFUSED))
        .cloned()
        .collect()
}

/* ---------- npm cmd-shims (review fix T29b H1; pure, tested on every target) ---------- */

/// What an npm cmd-shim (`claude.cmd`, `gemini.cmd`, …) runs: `node <node_args…> <script> %*`.
/// `script` is relative to the shim's folder, as the shim writes it (`node_modules\@x\y\cli.js`,
/// `..\@x\y\cli.js`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeShim {
    pub node_args: Vec<String>,
    pub script: String,
}

/// The longest shim read (npm's are under 1 KB).
pub const SHIM_MAX_BYTES: u64 = 64 * 1024;

/// The quoted and bare words of one batch line (`"a b" c` → `"a b"`, `c`), quotes kept.
fn batch_words(line: &str) -> Vec<&str> {
    let mut out = vec![];
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        if b[i] == b'"' {
            i += 1;
            while i < b.len() && b[i] != b'"' {
                i += 1;
            }
            i = (i + 1).min(b.len());
        } else {
            while i < b.len() && !b[i].is_ascii_whitespace() {
                i += 1;
            }
        }
        out.push(&line[start..i]);
    }
    out
}

/// The shim-relative path of a `"%dp0%\…"` / `"%~dp0\…"` word, if it names nothing else.
fn dp0_relative(word: &str) -> Option<&str> {
    let inner = word.strip_prefix('"')?.strip_suffix('"')?;
    let rest = ["%dp0%", "%~dp0"].iter().find_map(|p| {
        inner
            .get(..p.len())
            .filter(|h| h.eq_ignore_ascii_case(p))
            .map(|_| &inner[p.len()..])
    })?;
    let rest = rest.trim_start_matches(['\\', '/']);
    (!rest.is_empty() && !rest.contains(['%', '"', '!', '\n', '\r'])).then_some(rest)
}

/// The node script an npm cmd-shim runs, read from its text: the `%*` line's word before `%*` is a
/// `"%dp0%\…\x.js"` (or `.cjs`/`.mjs`) and the interpreter before it is node (`"%_prog%"` set to
/// `node`, `"%~dp0\node.exe"`, `node`). Words between them are node's own arguments (plain only).
/// `None` for any other batch file: it keeps running through cmd.exe.
pub fn npm_shim_target(text: &str) -> Option<NodeShim> {
    let line = text.lines().rev().find(|l| l.contains("%*"))?;
    let words = batch_words(line);
    let star = words.iter().rposition(|w| *w == "%*")?;
    let script = dp0_relative(words.get(star.checked_sub(1)?)?)?;
    let lower = script.to_ascii_lowercase();
    if ![".js", ".cjs", ".mjs"].iter().any(|e| lower.ends_with(e)) {
        return None;
    }
    let mut node_args = vec![];
    for w in words[..star - 1].iter().rev() {
        let unquoted = w.trim_matches('"');
        let is_node_exe = dp0_relative(w).is_some_and(|r| r.eq_ignore_ascii_case("node.exe"));
        let is_prog = unquoted.eq_ignore_ascii_case("%_prog%") && prog_is_node(text);
        if is_node_exe
            || is_prog
            || unquoted.eq_ignore_ascii_case("node")
            || unquoted.eq_ignore_ascii_case("node.exe")
        {
            node_args.reverse();
            return Some(NodeShim {
                node_args,
                script: script.to_string(),
            });
        }
        if w.is_empty() || w.contains(['%', '"', '&', '|', '<', '>', '^', '!']) {
            return None;
        }
        node_args.push(w.to_string());
    }
    None
}

/// Every `SET "_prog=…"` of the shim names node (`node`, `%dp0%\node.exe`), and there is one.
fn prog_is_node(text: &str) -> bool {
    let values: Vec<String> = text
        .lines()
        .map(|l| l.trim().replace('"', "").to_ascii_lowercase())
        .filter_map(|l| l.strip_prefix("set _prog=").map(|v| v.trim().to_string()))
        .collect();
    !values.is_empty()
        && values
            .iter()
            .all(|v| v == "node" || v == "%dp0%\\node.exe" || v == "%~dp0\\node.exe")
}

/// Windows search order (review fix T29b H1): every native program (`.exe`, `.com`) on the whole
/// PATH before any other candidate (`.cmd`, `.bat`, …), each group in PATH order. So the native
/// `claude.exe` wins over an npm `claude.cmd` earlier on PATH.
pub fn native_first(candidates: Vec<String>) -> Vec<String> {
    let native = |c: &String| {
        let l = c.to_ascii_lowercase();
        l.ends_with(".exe") || l.ends_with(".com")
    };
    let (mut first, rest): (Vec<String>, Vec<String>) = candidates.into_iter().partition(native);
    first.extend(rest);
    first
}

/// The refusal for a batch file that cannot carry its arguments (review fix T29b H1): it names the
/// argument (the option before it, else its position). `None` if the line can be carried.
pub fn batch_refusal(program: &str, args: &[&str]) -> Option<String> {
    let advice = "install the native executable, or Node.js for the npm shim";
    if let Some(i) = args.iter().position(|a| a.contains(['\n', '\r', '\0'])) {
        let name = match i.checked_sub(1).map(|p| args[p]) {
            Some(prev) if prev.starts_with('-') && !args[i].starts_with('-') => {
                format!("the value of {prev}")
            }
            _ => format!("argument {}", i + 1),
        };
        return Some(format!(
            "{program} is a batch file and cmd.exe cannot carry {name} (it has a line break): {advice}."
        ));
    }
    match cmd_line(program, args) {
        Some(l) if l.len() <= CMD_LINE_LIMIT => None,
        _ => Some(format!(
            "{program} is a batch file and its command line is longer than cmd.exe allows (8191 characters): {advice}."
        )),
    }
}

#[cfg(unix)]
mod imp {
    use super::Signal;
    use std::os::unix::process::{CommandExt, ExitStatusExt};
    use std::path::PathBuf;
    use std::process::{Child, Command, ExitStatus};

    pub const SIGHUP: Signal = libc::SIGHUP;
    pub const SIGINT: Signal = libc::SIGINT;
    pub const SIGKILL: Signal = libc::SIGKILL;
    pub const SIGTERM: Signal = libc::SIGTERM;
    pub const SIGSEGV: Signal = libc::SIGSEGV;
    pub const SIGABRT: Signal = libc::SIGABRT;
    pub const SIGBUS: Signal = libc::SIGBUS;

    /// The shell when `$SHELL` is not set.
    pub const FALLBACK_SHELL: &str = "/bin/zsh";
    /// The environment variable that names the user's shell.
    pub const SHELL_ENV_KEY: &str = "SHELL";
    /// A terminal's shell runs as a login shell.
    pub const INTERACTIVE_SHELL_ARGS: &[&str] = &["-l"];
    /// Review fix (T27 N2): the Shell argv the T24a smoke expects, as a literal (the smoke sets
    /// `SHELL=/bin/sh`), not derived from the code under test.
    pub const SMOKE_SHELL_ARGV: Option<&str> = Some("/bin/sh -l");
    /// The agents' PATH comes from a login shell (`$SHELL -l -c`).
    pub const HAS_LOGIN_SHELL: bool = true;
    pub const PATH_LIST_SEPARATOR: char = ':';
    /// Programs that run other commands, beyond the shared lists (none on macOS).
    pub const PLATFORM_WRAPPERS: &[&str] = &[];
    pub const PLATFORM_INTERPRETERS: &[&str] = &[];
    /// A PTY's soft stop is a signal (SIGHUP/SIGTERM), never closing the PTY.
    pub const PTY_SOFT_STOP_IS_CLOSE: bool = false;

    pub fn command<S: AsRef<std::ffi::OsStr>>(
        program: &std::path::Path,
        args: &[S],
    ) -> std::io::Result<Command> {
        let mut c = Command::new(program);
        c.args(args);
        Ok(c)
    }

    pub fn install_bin_dirs(home: &str) -> Vec<String> {
        vec![
            "/opt/homebrew/bin".into(),
            "/usr/local/bin".into(),
            format!("{home}/.local/bin"),
        ]
    }

    pub fn usual_bin_dirs(home: &str) -> Vec<String> {
        let mut dirs = install_bin_dirs(home);
        dirs.extend(["/usr/bin", "/bin", "/usr/sbin", "/sbin"].map(String::from));
        dirs
    }

    pub fn is_path_like(name: &str) -> bool {
        name.contains('/')
    }

    pub fn is_absolute_program(path: &str) -> bool {
        path.starts_with('/')
    }

    pub fn executable_candidates(dir: &str, name: &str) -> Vec<String> {
        vec![format!("{}/{name}", dir.trim_end_matches('/'))]
    }

    /// PATH order, unchanged.
    pub fn search_order(candidates: Vec<String>) -> Vec<String> {
        candidates
    }

    /// The system git, never one found on PATH (moved from `sessions/git.rs`, unchanged).
    pub fn git_program() -> PathBuf {
        PathBuf::from("/usr/bin/git")
    }

    /// The system curl (moved from `mcp_registry/probe.rs`, unchanged).
    pub fn curl_program() -> PathBuf {
        PathBuf::from("/usr/bin/curl")
    }

    /// The program's name as the permission lists know it: the last path component, lower case.
    pub fn program_name(program: &str) -> String {
        program.rsplit('/').next().unwrap_or(program).to_lowercase()
    }

    /// An agent in a terminal runs through the shell wrapper (`None`: the caller builds it).
    pub fn terminal_agent(_exe: &str, _args: &[String]) -> Option<(String, Vec<String>)> {
        None
    }

    /// Puts an already started process (the PTY's child) in a group: on macOS it already leads one.
    pub fn adopt(_pid: i32) -> bool {
        true
    }

    /// Nothing is kept per process on Unix.
    pub fn release(_pid: i32) {}

    /// std resolves a bare name with the child's `PATH`: the same as [`command`].
    pub fn command_in<S: AsRef<std::ffi::OsStr>>(
        program: &std::path::Path,
        args: &[S],
        _path: Option<&std::ffi::OsStr>,
    ) -> std::io::Result<Command> {
        command(program, args)
    }

    /// Every argument is carried by `exec`: never on stdin.
    pub fn prompt_on_stdin(
        _program: &std::path::Path,
        _args: &[String],
        _path: Option<&std::ffi::OsStr>,
    ) -> Option<(Vec<String>, String)> {
        None
    }

    /// No batch files: nothing refused.
    pub fn batch_args_refused(_exe: &str, _args: &[String]) -> Vec<String> {
        vec![]
    }

    /// `$SHELL`, as the environment has it.
    pub fn shell_env() -> Option<String> {
        std::env::var("SHELL").ok()
    }

    pub fn shell_command(command: &str) -> (PathBuf, Vec<String>) {
        (
            PathBuf::from("/bin/sh"),
            vec!["-c".to_string(), command.to_string()],
        )
    }

    /// Starts `cmd` as the leader of a new process group (`process_group(0)`).
    pub fn spawn_in_group(cmd: &mut Command) -> std::io::Result<Child> {
        cmd.process_group(0);
        cmd.spawn()
    }

    /// To the group and to the group leader (if the group is gone, at least to the process).
    pub fn signal(pid: i32, sig: Signal) {
        if pid <= 0 {
            return;
        }
        // SAFETY: signals to a group we created; the caller guarantees the pid has not been reaped
        // yet (so not reused).
        unsafe {
            libc::kill(-pid, sig);
            libc::kill(pid, sig);
        }
    }

    /// To the group only (`kill(-pid, sig)`), never to a bare pid: safe after the leader was reaped.
    /// Review fix (T27 N1): never for `pid <= 0` (`kill(0, …)` would hit Cortex's own group).
    pub fn signal_group(pid: i32, sig: Signal) {
        if pid <= 0 {
            return;
        }
        // SAFETY: only the group we created; if it is gone, ESRCH.
        unsafe {
            libc::kill(-pid, sig);
        }
    }

    /// Some member of the group is still alive (also zombies not reaped yet).
    pub fn is_alive(pid: i32) -> bool {
        if pid <= 0 {
            return false;
        }
        // SAFETY: signal 0 = existence check only.
        unsafe { libc::kill(-pid, 0) == 0 || libc::kill(pid, 0) == 0 }
    }

    /// The whole group (not the leader) still has members.
    pub fn group_alive(pid: i32) -> bool {
        // SAFETY: as above.
        pid > 0 && unsafe { libc::kill(-pid, 0) == 0 }
    }

    /// A running process's command line as `ps -o args=` prints it (the smokes read a Shell's argv).
    pub fn process_args(pid: i32) -> Option<String> {
        let out = Command::new("/bin/ps")
            .args(["-o", "args=", "-p", &pid.to_string()])
            .output()
            .ok()?;
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    /// `kill(pid, 0)`: 0 or `EPERM` = alive, `ESRCH` = dead. No signal is sent.
    pub fn pid_alive(pid: u32) -> bool {
        if pid == 0 || pid > i32::MAX as u32 {
            return false;
        }
        // SAFETY: kill with signal 0 only checks that the process exists.
        let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
        rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }

    /// Waits for the exit of our child `pid` WITHOUT reaping it (`waitid(WNOWAIT)`): until the pid is
    /// reaped a concurrent signal cannot hit a reused process.
    pub fn wait_exit_no_reap(pid: i32) {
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
    }

    /// The signal that ended the process, if any.
    pub fn exit_signal(status: &ExitStatus) -> Option<Signal> {
        status.signal()
    }

    /// Group of the foreground job in a PTY (with an interactive shell it may differ from the child).
    pub fn pty_foreground_group(master: &dyn portable_pty::MasterPty) -> Option<i32> {
        master.process_group_leader().filter(|p| *p > 0)
    }
}

#[cfg(windows)]
mod imp {
    use super::Signal;
    use std::collections::BTreeMap;
    use std::ffi::{c_void, OsStr};
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, ExitStatus};
    use std::sync::Mutex;
    use windows_sys::Win32::Foundation::{
        CloseHandle, DuplicateHandle, GetLastError, DUPLICATE_SAME_ACCESS, ERROR_ACCESS_DENIED,
        HANDLE, INVALID_HANDLE_VALUE, STILL_ACTIVE,
    };
    use windows_sys::Win32::System::Console::{
        GenerateConsoleCtrlEvent, GetConsoleWindow, CTRL_BREAK_EVENT,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicAccountingInformation,
        JobObjectBasicProcessIdList, JobObjectExtendedLimitInformation, QueryInformationJobObject,
        SetInformationJobObject, TerminateJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
        JOBOBJECT_BASIC_PROCESS_ID_LIST, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetExitCodeProcess, OpenProcess, OpenThread, ResumeThread,
        WaitForSingleObject, CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, CREATE_SUSPENDED,
        INFINITE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA, PROCESS_SYNCHRONIZE,
        PROCESS_TERMINATE, THREAD_SUSPEND_RESUME,
    };

    pub const SIGHUP: Signal = 1;
    pub const SIGINT: Signal = 2;
    pub const SIGKILL: Signal = 9;
    pub const SIGTERM: Signal = 15;
    pub const SIGSEGV: Signal = 11;
    pub const SIGABRT: Signal = 6;
    pub const SIGBUS: Signal = 10;

    /// README «Windows»: `%COMSPEC%` (cmd.exe), not PowerShell.
    pub const FALLBACK_SHELL: &str = "cmd.exe";
    pub const SHELL_ENV_KEY: &str = "COMSPEC";
    pub const INTERACTIVE_SHELL_ARGS: &[&str] = &[];
    /// The T24a smoke runs on macOS only: no literal here (the smoke derives it).
    pub const SMOKE_SHELL_ARGV: Option<&str> = None;
    /// No login shell: the agents' PATH is the app's `PATH` (with `PATHEXT`).
    pub const HAS_LOGIN_SHELL: bool = false;
    pub const PATH_LIST_SEPARATOR: char = ';';
    /// The Windows programs that run other commands (the Bash permission lists).
    /// Names as [`program_name`] gives them (no extension, lower case: an `.exe` entry could never
    /// match, review fix T27 N4); `~8.3` stands for any 8.3 short name (`POWERS~1.EXE`), which could
    /// alias anything. With the common LOLBins that download, build or run code.
    pub const PLATFORM_WRAPPERS: &[&str] = &[
        "cmd",
        "start",
        "runas",
        "schtasks",
        "wmic",
        "rundll32",
        "regsvr32",
        "mshta",
        "msiexec",
        "wsl",
        "forfiles",
        "pcalua",
        "conhost",
        "bitsadmin",
        "certutil",
        "msbuild",
        "installutil",
        "regasm",
        "regsvcs",
        "cmstp",
        "mavinject",
        "odbcconf",
        "msdt",
        "ftp",
        "explorer",
        super::WINDOWS_SHORT_NAME,
    ];
    pub const PLATFORM_INTERPRETERS: &[&str] = &[
        "powershell",
        "powershell_ise",
        "pwsh",
        "wscript",
        "cscript",
        "hh",
        "bash",
    ];
    /// A ConPTY child's soft stop is closing the pseudo console (it sends `CTRL_CLOSE_EVENT`): the
    /// child is in no process group of ours (review fix T27 S5).
    pub const PTY_SOFT_STOP_IS_CLOSE: bool = true;

    /// See [`super::windows_program_name`].
    pub fn program_name(program: &str) -> String {
        super::windows_program_name(program)
    }

    pub fn shell_env() -> Option<String> {
        std::env::var("COMSPEC").ok()
    }

    fn comspec() -> PathBuf {
        PathBuf::from(
            std::env::var_os("COMSPEC")
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "cmd.exe".into()),
        )
    }

    pub fn shell_command(command: &str) -> (PathBuf, Vec<String>) {
        (
            comspec(),
            vec!["/d".into(), "/s".into(), "/c".into(), command.to_string()],
        )
    }

    fn is_batch(program: &Path) -> bool {
        program
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
    }

    fn is_cmd_exe(program: &Path) -> bool {
        program
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("cmd.exe") || n.eq_ignore_ascii_case("cmd"))
    }

    /// `name` (no folder) found in `path` (`None`: Cortex's `PATH`) × `PATHEXT`, a native program on
    /// the whole PATH first (review fix T29b H1, [`super::native_first`]).
    fn find_on_path(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
        if name.is_empty() || is_path_like(name) {
            return None;
        }
        let path = path
            .map(OsStr::to_os_string)
            .or_else(|| std::env::var_os("PATH"))?;
        let candidates: Vec<String> = std::env::split_paths(&path)
            .filter(|d| !d.as_os_str().is_empty())
            .flat_map(|d| executable_candidates(&d.to_string_lossy(), name))
            .collect();
        search_order(candidates)
            .into_iter()
            .map(PathBuf::from)
            .find(|c| c.is_file())
    }

    /// A bare name (no folder, no extension) found on `path`.
    fn resolve_bare(program: &Path, path: Option<&OsStr>) -> Option<PathBuf> {
        if program.extension().is_some() {
            return None;
        }
        find_on_path(program.to_str()?, path)
    }

    fn is_native(p: &Path) -> bool {
        p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("com"))
    }

    /// Review fix (T29b H1): the `node.exe <args> <script>` an npm cmd-shim stands for: the script
    /// from the shim's text (or `node_modules\@anthropic-ai\claude-code\cli.js` beside a `claude.cmd`),
    /// node from beside the shim or from `path`. `None`: not a node shim, or no node.
    fn node_shim(shim: &Path, path: Option<&OsStr>) -> Option<(PathBuf, Vec<String>)> {
        use std::io::Read;
        let dir = shim.parent()?;
        let mut text = String::new();
        std::fs::File::open(shim)
            .ok()?
            .take(super::SHIM_MAX_BYTES)
            .read_to_string(&mut text)
            .ok()?;
        let parsed = super::npm_shim_target(&text).or_else(|| {
            let stem = shim.file_stem()?.to_str()?;
            stem.eq_ignore_ascii_case("claude")
                .then(|| super::NodeShim {
                    node_args: vec![],
                    script: "node_modules\\@anthropic-ai\\claude-code\\cli.js".into(),
                })
        })?;
        let script = dir.join(&parsed.script);
        if !script.is_file() {
            return None;
        }
        let beside = dir.join("node.exe");
        let node = if beside.is_file() {
            beside
        } else {
            find_on_path("node", path).filter(|p| is_native(p))?
        };
        let mut pre = parsed.node_args;
        pre.push(script.to_string_lossy().into_owned());
        Some((node, pre))
    }

    /// How a program is started: directly (with arguments before the caller's: an npm shim's node
    /// script), or as a batch file through cmd.exe.
    enum Launch {
        Direct(PathBuf, Vec<String>),
        Batch(PathBuf),
    }

    fn launch_of(program: &Path, path: Option<&OsStr>) -> Launch {
        let found = if is_batch(program) {
            Some(program.to_path_buf())
        } else {
            resolve_bare(program, path)
        };
        match found {
            Some(b) if is_batch(&b) => match node_shim(&b, path) {
                Some((node, pre)) => Launch::Direct(node, pre),
                None => Launch::Batch(b),
            },
            Some(p) if is_native(&p) => Launch::Direct(p, vec![]),
            _ => Launch::Direct(program.to_path_buf(), vec![]),
        }
    }

    /// Review fix (T27 S1, T29b H1): an npm shim runs as `node.exe <script>` (normal CreateProcess
    /// quoting: line breaks and long lines are fine); any other batch file through cmd.exe; anything
    /// else directly, a bare name as found on `path` (a native program first).
    pub fn command_in<S: AsRef<OsStr>>(
        program: &Path,
        args: &[S],
        path: Option<&OsStr>,
    ) -> std::io::Result<Command> {
        match launch_of(program, path) {
            Launch::Direct(p, pre) if pre.is_empty() => resolved_command(&p, args),
            Launch::Direct(p, pre) => {
                let mut c = Command::new(p);
                c.args(pre).args(args);
                Ok(c)
            }
            Launch::Batch(b) => resolved_command(&b, args),
        }
    }

    pub fn command<S: AsRef<OsStr>>(program: &Path, args: &[S]) -> std::io::Result<Command> {
        command_in(program, args, None)
    }

    /// Review fix (T27 S2): see [`super::prompt_on_stdin`]. Only for a batch file that stays one (an
    /// npm shim runs node directly).
    pub fn prompt_on_stdin(
        program: &Path,
        args: &[String],
        path: Option<&OsStr>,
    ) -> Option<(Vec<String>, String)> {
        match launch_of(program, path) {
            Launch::Batch(b) => super::split_prompt_for_batch(&b.to_string_lossy(), args, true),
            Launch::Direct(..) => None,
        }
    }

    /// Review fix (T27 N3): a terminal agent that is a batch file gets CreateProcess's own
    /// `cmd.exe /c` and C-runtime quoting (portable-pty), so cmd.exe's special characters are refused.
    /// An npm shim runs node directly ([`terminal_agent`]): nothing is refused.
    pub fn batch_args_refused(exe: &str, args: &[String]) -> Vec<String> {
        match launch_of(Path::new(exe), None) {
            Launch::Batch(_) => super::refused_batch_args(args),
            Launch::Direct(..) => vec![],
        }
    }

    fn resolved_command<S: AsRef<OsStr>>(program: &Path, args: &[S]) -> std::io::Result<Command> {
        let invalid =
            || std::io::Error::new(std::io::ErrorKind::InvalidInput, "argument not valid");
        let strs: Vec<&str> = args
            .iter()
            .map(|a| a.as_ref().to_str().ok_or_else(invalid))
            .collect::<Result<_, _>>()?;
        if is_cmd_exe(program) {
            // `cmd.exe /d /s /c <command>`: the switches as they are, the command in one pair of quotes
            // and otherwise as written (it is meant for cmd.exe).
            if let Some(i) = strs.iter().position(|a| a.eq_ignore_ascii_case("/c")) {
                let mut c = Command::new(program);
                let mut line = strs[..=i].join(" ");
                line.push_str(&format!(" \"{}\"", strs[i + 1..].join(" ")));
                c.raw_arg(line);
                return Ok(c);
            }
        }
        if is_batch(program) {
            let shown = program.to_string_lossy();
            if let Some(why) = super::batch_refusal(&shown, &strs) {
                return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, why));
            }
            let line = super::cmd_line(&shown, &strs).ok_or_else(invalid)?;
            let mut c = Command::new(comspec());
            c.raw_arg(line);
            return Ok(c);
        }
        let mut c = Command::new(program);
        c.args(args);
        Ok(c)
    }

    pub fn usual_bin_dirs(_home: &str) -> Vec<String> {
        vec![]
    }

    pub fn install_bin_dirs(_home: &str) -> Vec<String> {
        vec![]
    }

    pub fn is_path_like(name: &str) -> bool {
        name.contains('/') || name.contains('\\')
    }

    pub fn is_absolute_program(path: &str) -> bool {
        Path::new(path).is_absolute()
    }

    pub fn executable_candidates(dir: &str, name: &str) -> Vec<String> {
        let base = format!("{}\\{name}", dir.trim_end_matches(['/', '\\']));
        let mut out = vec![];
        if Path::new(name).extension().is_some() {
            out.push(base.clone());
        }
        let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        for ext in exts.split(';').filter(|e| !e.is_empty()) {
            out.push(format!("{base}{}", ext.to_ascii_lowercase()));
        }
        out
    }

    /// Review fix (T29b H1): see [`super::native_first`].
    pub fn search_order(candidates: Vec<String>) -> Vec<String> {
        super::native_first(candidates)
    }

    /// The first `git.exe` on Cortex's PATH (Git for Windows puts `cmd\git.exe` there).
    pub fn git_program() -> PathBuf {
        find_on_path("git", None)
            .filter(|p| is_native(p))
            .unwrap_or_else(|| PathBuf::from("git.exe"))
    }

    /// The system curl (`%SystemRoot%\System32\curl.exe`), never one found on PATH.
    pub fn curl_program() -> PathBuf {
        let root = std::env::var_os("SystemRoot")
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "C:\\Windows".into());
        PathBuf::from(root).join("System32").join("curl.exe")
    }

    /// An agent in a terminal: run directly in the ConPTY (no shell wrapper on Windows); an npm shim
    /// as `node.exe <script>` (review fix T29b H1).
    pub fn terminal_agent(exe: &str, args: &[String]) -> Option<(String, Vec<String>)> {
        match launch_of(Path::new(exe), None) {
            Launch::Direct(node, mut pre) if !pre.is_empty() => {
                pre.extend(args.iter().cloned());
                Some((node.to_string_lossy().into_owned(), pre))
            }
            _ => Some((exe.to_string(), args.to_vec())),
        }
    }

    /* ---------- Job Objects ---------- */

    /// A spawned tree: its job and a handle to its first process, kept open until the tree is gone.
    struct Tree {
        job: HANDLE,
        process: HANDLE,
        /// Spawned by us with `CREATE_NEW_PROCESS_GROUP`: Ctrl+Break reaches this group only. An
        /// adopted ConPTY child is in no group of ours (review fix T27 S5).
        own_group: bool,
    }

    // SAFETY: kernel handles, usable from any thread; closed once, under the registry's lock.
    unsafe impl Send for Tree {}

    impl Drop for Tree {
        fn drop(&mut self) {
            // SAFETY: handles owned by this entry. Closing the job kills what is left in it
            // (KILL_ON_JOB_CLOSE): an entry is dropped only once its tree is empty.
            unsafe {
                CloseHandle(self.process);
                CloseHandle(self.job);
            }
        }
    }

    static TREES: Mutex<BTreeMap<i32, Tree>> = Mutex::new(BTreeMap::new());

    fn trees() -> std::sync::MutexGuard<'static, BTreeMap<i32, Tree>> {
        TREES.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A new job that kills every process in it when its last handle closes (also when Cortex
    /// exits, however it exits).
    fn new_job() -> std::io::Result<HANDLE> {
        // SAFETY: plain Win32 calls with valid pointers to stack values.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) == 0
            {
                let e = std::io::Error::last_os_error();
                CloseHandle(job);
                return Err(e);
            }
            Ok(job)
        }
    }

    /// Resumes the threads of a process started suspended (its first thread).
    fn resume_threads(pid: u32) -> std::io::Result<()> {
        // SAFETY: a thread snapshot read with a correctly sized entry; handles closed.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            if snap == INVALID_HANDLE_VALUE {
                return Err(std::io::Error::last_os_error());
            }
            let mut entry: THREADENTRY32 = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
            let mut resumed = false;
            let mut ok = Thread32First(snap, &mut entry);
            while ok != 0 {
                if entry.th32OwnerProcessID == pid {
                    let t = OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID);
                    if !t.is_null() {
                        if ResumeThread(t) != u32::MAX {
                            resumed = true;
                        }
                        CloseHandle(t);
                    }
                }
                ok = Thread32Next(snap, &mut entry);
            }
            CloseHandle(snap);
            if resumed {
                Ok(())
            } else {
                Err(std::io::Error::other("the process could not be resumed"))
            }
        }
    }

    fn duplicate(h: HANDLE) -> std::io::Result<HANDLE> {
        let mut out: HANDLE = std::ptr::null_mut();
        // SAFETY: duplicating a valid handle of ours into our own process.
        let ok = unsafe {
            DuplicateHandle(
                GetCurrentProcess(),
                h,
                GetCurrentProcess(),
                &mut out,
                0,
                0,
                DUPLICATE_SAME_ACCESS,
            )
        };
        if ok == 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(out)
        }
    }

    /// Starts `cmd` suspended in a new process group, puts it in a new job before it runs any code,
    /// then resumes it. Without a console of our own (the app) the child gets a hidden one.
    pub fn spawn_in_group(cmd: &mut Command) -> std::io::Result<Child> {
        // SAFETY: GetConsoleWindow only reads.
        let no_console = unsafe { GetConsoleWindow() }.is_null();
        let mut flags = CREATE_NEW_PROCESS_GROUP | CREATE_SUSPENDED;
        if no_console {
            flags |= CREATE_NO_WINDOW;
        }
        cmd.creation_flags(flags);
        let mut child = cmd.spawn()?;
        let pid = child.id();
        let setup = (|| -> std::io::Result<Tree> {
            let job = new_job()?;
            let process = match duplicate(child.as_raw_handle() as HANDLE) {
                Ok(p) => p,
                Err(e) => {
                    // SAFETY: the job we just created, still empty.
                    unsafe { CloseHandle(job) };
                    return Err(e);
                }
            };
            let tree = Tree {
                job,
                process,
                own_group: true,
            };
            // SAFETY: valid job and process handles.
            if unsafe { AssignProcessToJobObject(tree.job, tree.process) } == 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(tree)
        })();
        match setup {
            Ok(tree) => {
                trees().insert(pid as i32, tree);
                if let Err(e) = resume_threads(pid) {
                    signal(pid as i32, SIGKILL);
                    let _ = child.wait();
                    return Err(e);
                }
                Ok(child)
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                Err(e)
            }
        }
    }

    /// Puts a process already running (the PTY's child, started by ConPTY) in a new job. Processes
    /// it started before this call are not in the job (README «Windows»). `false`: no job, so the
    /// signals cannot reach it (the caller keeps another way to end it, review fix T27 S5).
    pub fn adopt(pid: i32) -> bool {
        if pid <= 0 {
            return false;
        }
        if trees().contains_key(&pid) {
            return true;
        }
        // SAFETY: plain Win32 calls; every handle is owned by the entry or closed here.
        unsafe {
            let process = OpenProcess(
                PROCESS_SET_QUOTA
                    | PROCESS_TERMINATE
                    | PROCESS_SYNCHRONIZE
                    | PROCESS_QUERY_LIMITED_INFORMATION,
                0,
                pid as u32,
            );
            if process.is_null() {
                return false;
            }
            let Ok(job) = new_job() else {
                CloseHandle(process);
                return false;
            };
            let tree = Tree {
                job,
                process,
                own_group: false,
            };
            if AssignProcessToJobObject(tree.job, tree.process) == 0 {
                return false;
            }
            trees().insert(pid, tree);
            true
        }
    }

    /// Review fix (T27 S4): after the waiter has reaped the child, its entry (a job and a process
    /// handle) is dropped once the tree is empty. A tree with processes left keeps its entry: closing
    /// the job would kill them; `is_alive`/`group_alive` drop it once they are gone.
    pub fn release(pid: i32) {
        if pid <= 0 {
            return;
        }
        let mut t = trees();
        let empty = t
            .get(&pid)
            .is_some_and(|tree| active_processes(tree.job) == 0 && !process_alive(tree.process));
        if empty {
            t.remove(&pid);
        }
    }

    fn active_processes(job: HANDLE) -> u32 {
        // SAFETY: a correctly sized output struct for this information class.
        unsafe {
            let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = std::mem::zeroed();
            let ok = QueryInformationJobObject(
                job,
                JobObjectBasicAccountingInformation,
                &mut info as *mut _ as *mut c_void,
                std::mem::size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                std::ptr::null_mut(),
            );
            if ok == 0 {
                0
            } else {
                info.ActiveProcesses
            }
        }
    }

    /// The processes in the tree of `pid` (tests: no survivor after a stop).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn job_process_ids(pid: i32) -> Vec<u32> {
        let t = trees();
        let Some(tree) = t.get(&pid) else {
            return vec![];
        };
        #[repr(C)]
        struct List {
            head: JOBOBJECT_BASIC_PROCESS_ID_LIST,
            more: [usize; 255],
        }
        // SAFETY: the list struct has room for 256 ids, its size is passed.
        unsafe {
            let mut list: List = std::mem::zeroed();
            let ok = QueryInformationJobObject(
                tree.job,
                JobObjectBasicProcessIdList,
                &mut list as *mut _ as *mut c_void,
                std::mem::size_of::<List>() as u32,
                std::ptr::null_mut(),
            );
            if ok == 0 {
                return vec![];
            }
            let n = list.head.NumberOfProcessIdsInList as usize;
            let ids = std::slice::from_raw_parts(list.head.ProcessIdList.as_ptr(), n.min(256));
            ids.iter().map(|&p| p as u32).collect()
        }
    }

    fn process_alive(h: HANDLE) -> bool {
        let mut code = 0u32;
        // SAFETY: a process handle with query access.
        unsafe { GetExitCodeProcess(h, &mut code) != 0 && code == STILL_ACTIVE as u32 }
    }

    /// `SIGKILL`: `TerminateJobObject` (the whole tree). The soft ones: Ctrl+Break to the child's
    /// process group, which only reaches it when Cortex shares its console (README «Windows»), and
    /// only for a group we created (an adopted ConPTY child gets nothing).
    pub fn signal(pid: i32, sig: Signal) {
        if pid <= 0 {
            return;
        }
        let t = trees();
        let Some(tree) = t.get(&pid) else {
            return;
        };
        // SAFETY: the job of a tree we created.
        unsafe {
            if sig == SIGKILL {
                TerminateJobObject(tree.job, 1);
            } else if tree.own_group {
                GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, pid as u32);
            }
        }
    }

    /// The job is the group: the same as [`signal`].
    pub fn signal_group(pid: i32, sig: Signal) {
        signal(pid, sig);
    }

    /// Some process of the tree is still running; an empty tree's entry is released.
    pub fn is_alive(pid: i32) -> bool {
        if pid <= 0 {
            return false;
        }
        {
            let mut t = trees();
            if let Some(tree) = t.get(&pid) {
                let alive = active_processes(tree.job) > 0 || process_alive(tree.process);
                if !alive {
                    t.remove(&pid);
                }
                return alive;
            }
        }
        pid_alive(pid as u32)
    }

    /// The tree still has processes; an empty tree's entry is released.
    pub fn group_alive(pid: i32) -> bool {
        if pid <= 0 {
            return false;
        }
        let mut t = trees();
        let Some(tree) = t.get(&pid) else {
            return false;
        };
        let alive = active_processes(tree.job) > 0;
        if !alive && !process_alive(tree.process) {
            t.remove(&pid);
        }
        alive
    }

    /// Another process's command line is not read on Windows (only the debug smokes ask).
    pub fn process_args(_pid: i32) -> Option<String> {
        None
    }

    /// `GetExitCodeProcess` = `STILL_ACTIVE`; a process we may not open (access denied) is alive.
    pub fn pid_alive(pid: u32) -> bool {
        if pid == 0 {
            return false;
        }
        // SAFETY: a query-only handle, closed.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return GetLastError() == ERROR_ACCESS_DENIED;
            }
            let alive = process_alive(h);
            CloseHandle(h);
            alive
        }
    }

    /// `WaitForSingleObject` on the kept process handle: nothing is reaped (the handle stays open, so
    /// the pid is not reused while the entry lives).
    pub fn wait_exit_no_reap(pid: i32) {
        let h = {
            let t = trees();
            t.get(&pid).and_then(|tree| duplicate(tree.process).ok())
        };
        // SAFETY: our own duplicate (or a fresh synchronize handle), closed after the wait.
        unsafe {
            let h = h.unwrap_or_else(|| OpenProcess(PROCESS_SYNCHRONIZE, 0, pid as u32));
            if h.is_null() {
                return;
            }
            WaitForSingleObject(h, INFINITE);
            CloseHandle(h);
        }
    }

    /// No signals on Windows: a process ends with an exit code.
    pub fn exit_signal(_status: &ExitStatus) -> Option<Signal> {
        None
    }

    /// No foreground job groups in a ConPTY.
    pub fn pty_foreground_group(_master: &dyn portable_pty::MasterPty) -> Option<i32> {
        None
    }
}

/// Tests: the argv of a command that runs for 30 s with a child of its own, so a stop has a tree to
/// end (`sleep 30 & sleep 30`; on Windows two `ping`s through cmd.exe, as the tree tests below).
#[cfg(test)]
pub(crate) fn test_long_tree_command() -> Vec<String> {
    #[cfg(windows)]
    let argv: &[&str] = &[
        "cmd.exe",
        "/d",
        "/s",
        "/c",
        "start /b ping -n 30 127.0.0.1 >nul & ping -n 30 127.0.0.1 >nul",
    ];
    #[cfg(not(windows))]
    let argv: &[&str] = &["/bin/sh", "-c", "sleep 30 & sleep 30"];
    argv.iter().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cmd_quoting_spaces_and_the_empty_argument() {
        assert_eq!(quote_for_cmd("a b").as_deref(), Some("\"a b\""));
        assert_eq!(quote_for_cmd("").as_deref(), Some("\"\""));
        assert_eq!(quote_for_cmd("plain").as_deref(), Some("\"plain\""));
    }

    #[test]
    fn cmd_quoting_inner_quotes_are_doubled() {
        assert_eq!(
            quote_for_cmd(r#"say "hi""#).as_deref(),
            Some(r#""say ""hi""""#)
        );
    }

    #[test]
    fn cmd_quoting_metacharacters_stay_inside_the_quotes() {
        assert_eq!(
            quote_for_cmd("a^b&c|d<e>f(g)").as_deref(),
            Some("\"a^b&c|d<e>f(g)\"")
        );
    }

    #[test]
    fn cmd_quoting_percent_names_no_variable() {
        assert_eq!(
            quote_for_cmd("%PATH% 100%").as_deref(),
            Some("\"%%cd:~,%PATH%%cd:~,% 100%%cd:~,%\"")
        );
    }

    #[test]
    fn cmd_quoting_backslashes_before_a_quote_or_the_end() {
        assert_eq!(quote_for_cmd(r"C:\dir\").as_deref(), Some(r#""C:\dir\\""#));
        assert_eq!(quote_for_cmd(r#"a\"b"#).as_deref(), Some(r#""a\\""b""#));
        assert_eq!(quote_for_cmd(r"a\b").as_deref(), Some(r#""a\b""#));
    }

    #[test]
    fn cmd_quoting_refuses_line_breaks() {
        assert_eq!(quote_for_cmd("a\nb"), None);
        assert_eq!(quote_for_cmd("a\rb"), None);
        assert_eq!(cmd_line("x.cmd", &["ok", "a\nb"]), None);
    }

    #[test]
    fn cmd_line_runs_the_batch_file_with_every_argument_quoted() {
        assert_eq!(
            cmd_line(
                r"C:\Program Files\nodejs\claude.cmd",
                &["--resume", "a b", "x&y"]
            )
            .as_deref(),
            Some(
                r#"/e:ON /v:OFF /d /s /c ""C:\Program Files\nodejs\claude.cmd" "--resume" "a b" "x&y"""#
            )
        );
        assert!(cmd_line("x.cmd", &["!PATH!"])
            .unwrap()
            .starts_with("/e:ON /v:OFF /d /s /c "));
    }

    #[test]
    fn a_prompt_a_batch_file_cannot_carry_goes_on_stdin() {
        let args = |p: &str| -> Vec<String> { vec!["-p".into(), p.into(), "--verbose".into()] };
        // Not a batch file, or a prompt the line carries: the argv is unchanged.
        assert_eq!(
            split_prompt_for_batch("claude.exe", &args("a\nb"), false),
            None
        );
        assert_eq!(
            split_prompt_for_batch("claude.cmd", &args("one line"), true),
            None
        );
        // A line break, or past cmd.exe's limit: the prompt leaves the argv.
        let expected = |p: &str| {
            Some((
                vec!["-p".to_string(), "--verbose".to_string()],
                p.to_string(),
            ))
        };
        assert_eq!(
            split_prompt_for_batch("claude.cmd", &args("a\nb"), true),
            expected("a\nb")
        );
        let long = "x".repeat(CMD_LINE_LIMIT);
        assert_eq!(
            split_prompt_for_batch("claude.cmd", &args(&long), true),
            expected(&long)
        );
        // Only `-p <prompt>` first.
        let other = vec!["--resume".to_string(), "a\nb".to_string()];
        assert_eq!(split_prompt_for_batch("claude.cmd", &other, true), None);
    }

    #[test]
    fn a_batch_agent_refuses_the_characters_cmd_reads() {
        let args: Vec<String> = [
            "--model",
            "sonnet",
            "C:\\100%\\x",
            "a!b",
            "a^b",
            "a&b",
            "a|b",
            "a<b",
            "a>b",
            "a\"b",
            "a\nb",
            "a\rb",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(refused_batch_args(&args), args[2..].to_vec());
        assert!(refused_batch_args(&["--model".into(), "C:\\Users\\a b".into()]).is_empty());
    }

    /// npm's cmd-shim (cmd-shim 4+, npm 7+) for `@anthropic-ai/claude-code`, as npm writes it.
    pub(crate) const NPM_SHIM: &str = include_str!("../../tests/fixtures/npm-shim.cmd");

    #[test]
    fn an_npm_shim_names_its_node_script() {
        assert_eq!(
            npm_shim_target(NPM_SHIM),
            Some(NodeShim {
                node_args: vec![],
                script: r"node_modules\@anthropic-ai\claude-code\cli.js".into(),
            })
        );
        // The older shim (before cmd-shim 3): node beside it, else `node` on PATH.
        let old = "@IF EXIST \"%~dp0\\node.exe\" (\r\n  \"%~dp0\\node.exe\"  \"%~dp0\\..\\x\\cli.js\" %*\r\n\
            ) ELSE (\r\n  @SETLOCAL\r\n  @SET PATHEXT=%PATHEXT:;.JS;=;%\r\n  node  \"%~dp0\\..\\x\\cli.js\" %*\r\n)\r\n";
        assert_eq!(npm_shim_target(old).unwrap().script, r"..\x\cli.js");
        // Node's own options from the script's shebang are kept, in order.
        let with_args = NPM_SHIM.replace("\"%_prog%\"  ", "\"%_prog%\" --no-warnings --x=1 ");
        assert_eq!(
            npm_shim_target(&with_args).unwrap().node_args,
            vec!["--no-warnings".to_string(), "--x=1".to_string()]
        );
    }

    #[test]
    fn any_other_batch_file_is_not_a_node_shim() {
        // A shim for a `sh` script, a plain batch file, a script that is not JavaScript, a script path
        // cmd.exe would expand, an option cmd.exe would read.
        let sh = NPM_SHIM
            .replace("SET \"_prog=node\"", "SET \"_prog=sh\"")
            .replace("%dp0%\\node.exe\"\r\n)", "%dp0%\\sh.exe\"\r\n)");
        assert_eq!(npm_shim_target(&sh), None);
        assert_eq!(npm_shim_target("@echo off\r\necho %*\r\n"), None);
        assert_eq!(
            npm_shim_target(&NPM_SHIM.replace("cli.js", "cli.exe")),
            None
        );
        assert_eq!(
            npm_shim_target(&NPM_SHIM.replace("cli.js", "%X%cli.js")),
            None
        );
        assert_eq!(
            npm_shim_target(&NPM_SHIM.replace("\"%_prog%\"  ", "\"%_prog%\" a&b ")),
            None
        );
        assert_eq!(npm_shim_target(&NPM_SHIM.replace(" %*", "")), None);
    }

    #[test]
    fn a_native_program_anywhere_on_the_path_comes_before_a_batch_file() {
        let c = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            native_first(c(&[
                r"A\claude.bat",
                r"A\claude.cmd",
                r"B\claude.EXE",
                r"C\claude.com",
                r"C\claude.exe",
            ])),
            c(&[
                r"B\claude.EXE",
                r"C\claude.com",
                r"C\claude.exe",
                r"A\claude.bat",
                r"A\claude.cmd",
            ])
        );
    }

    #[test]
    fn a_batch_file_that_cannot_carry_an_argument_is_refused_by_name() {
        let why = batch_refusal(
            "claude.cmd",
            &["-p", "hi", "--append-system-prompt", "one\n\ntwo"],
        )
        .unwrap();
        assert!(why.contains("the value of --append-system-prompt"), "{why}");
        assert!(why.contains("claude.cmd"), "{why}");
        assert!(batch_refusal("x.cmd", &["a\rb"])
            .unwrap()
            .contains("argument 1"));
        let long = "a".repeat(CMD_LINE_LIMIT);
        assert!(batch_refusal("x.cmd", &[&long]).unwrap().contains("longer"));
        assert_eq!(batch_refusal("x.cmd", &["-p", "one line", "a&b"]), None);
    }

    #[test]
    fn windows_program_names_match_windows_rules() {
        assert_eq!(
            windows_program_name(r"C:\Windows\System32\WindowsPowerShell\v1.0\POWERSHELL.EXE"),
            "powershell"
        );
        assert_eq!(windows_program_name("Cmd.Exe"), "cmd");
        assert_eq!(
            windows_program_name(r"C:\Program Files\Git\bin\bash.exe"),
            "bash"
        );
        assert_eq!(windows_program_name("npx.cmd"), "npx");
        assert_eq!(windows_program_name("node"), "node");
        assert_eq!(windows_program_name("cmd.exe."), "cmd");
        assert_eq!(windows_program_name("POWERSHELL.EXE. "), "powershell");
        assert_eq!(windows_program_name("wsl.exe.exe"), "wsl");
        assert_eq!(windows_program_name("cmd.exe:stream"), "~8.3");
        assert_eq!(windows_program_name("C:cmd.exe"), "cmd");
        assert_eq!(windows_program_name("c:powershell.exe"), "powershell");
        assert_eq!(windows_program_name("c:x:y"), "~8.3");
        assert_eq!(windows_program_name(r"C:\PROGRA~1\POWERS~1.EXE"), "~8.3");
    }

    #[test]
    fn signal_names() {
        assert_eq!(signal_name(SIGKILL), Some("SIGKILL"));
        assert_eq!(signal_name(SIGTERM), Some("SIGTERM"));
        assert_eq!(signal_name(12345), None);
    }
}

/// Windows only (run by the `windows-latest` CI job; compiled, not run from the Mac).
#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use std::process::Stdio;
    use std::time::Instant;

    #[test]
    fn a_tree_of_three_processes_is_stopped_with_no_survivor() {
        stop_a_tree_of_three(&[SIGTERM, SIGKILL]);
    }

    /// Review fix (T27 S10): under `cargo test` the first Ctrl+Break already ends the tree, so the
    /// twin above never reaches `TerminateJobObject`. This one sends the hard stop only.
    #[test]
    fn a_tree_of_three_processes_is_killed_by_its_job() {
        stop_a_tree_of_three(&[SIGKILL]);
    }

    fn stop_a_tree_of_three(signals: &[Signal]) {
        let mut cmd = command(
            Path::new("cmd.exe"),
            &[
                "/d",
                "/s",
                "/c",
                "start /b ping -n 60 127.0.0.1 >nul & start /b ping -n 60 127.0.0.1 >nul & ping -n 60 127.0.0.1 >nul",
            ],
        )
        .unwrap();
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = spawn_in_group(&mut cmd).unwrap();
        let pid = child.id() as i32;
        let t0 = Instant::now();
        while imp::job_process_ids(pid).len() < 3 && t0.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(50));
        }
        let ids = imp::job_process_ids(pid);
        assert!(ids.len() >= 3, "tree: {ids:?}");
        assert!(is_alive(pid) && group_alive(pid));
        escalate(
            pid,
            signals,
            Duration::from_millis(300),
            Arc::new(move || !group_alive(pid)),
            None,
            None,
        );
        let _ = child.wait();
        let t1 = Instant::now();
        while !imp::job_process_ids(pid).is_empty() && t1.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(imp::job_process_ids(pid).is_empty());
        for id in ids {
            assert!(!pid_alive(id), "survivor {id}");
        }
    }

    #[test]
    fn the_exit_is_seen_without_reaping_and_the_code_is_kept() {
        let mut cmd = command(Path::new("cmd.exe"), &["/d", "/s", "/c", "exit 3"]).unwrap();
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = spawn_in_group(&mut cmd).unwrap();
        let pid = child.id() as i32;
        wait_exit_no_reap(pid);
        // The tree is the job: the console host of a child started without our console
        // (CREATE_NO_WINDOW, a hosted runner) may stay in it a moment after cmd.exe has exited.
        let t0 = Instant::now();
        while is_alive(pid) && t0.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!is_alive(pid));
        assert_eq!(child.wait().unwrap().code(), Some(3));
        release(pid);
        assert!(imp::job_process_ids(pid).is_empty());
    }

    #[test]
    fn a_batch_file_runs_through_cmd_with_its_arguments() {
        let dir = tempfile::tempdir().unwrap();
        let bat = dir.path().join("echo args.cmd");
        // The arguments are echoed through delayed expansion: `echo [%~2]` would hand `x&y` back to
        // cmd.exe's parser, which runs `y]` as a second command (the arguments arrived intact).
        std::fs::write(
            &bat,
            "@echo off\r\nsetlocal EnableDelayedExpansion\r\nset \"a=%~1\"\r\nset \"b=%~2\"\r\necho [!a!][!b!]\r\n",
        )
        .unwrap();
        let out = command(&bat, &["a b", "x&y"])
            .unwrap()
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "[a b][x&y]");
    }

    /// Review fix (T27 S1): a bare name that is a `.cmd` shim on the child's PATH (npm, npx) starts,
    /// through `command_in` and through a declared check.
    #[test]
    fn a_bare_cmd_shim_on_the_path_starts() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("cortex-t27-npx.cmd"),
            "@echo off\r\necho shim [%~1]\r\n",
        )
        .unwrap();
        let path = std::env::join_paths(std::iter::once(dir.path().to_path_buf()).chain(
            std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()),
        ))
        .unwrap();
        let out = command_in(Path::new("cortex-t27-npx"), &["a b"], Some(&path))
            .unwrap()
            .env("PATH", &path)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "shim [a b]");

        let def = crate::checks::CheckDef {
            command: vec!["cortex-t27-npx".into(), "x".into()],
            timeout: 30,
            summary: None,
        };
        let opts = crate::checks::RunOptions {
            path_env: Some(path.to_string_lossy().into_owned()),
            ..Default::default()
        };
        let report = crate::checks::run("shim", &def, dir.path(), &opts).unwrap();
        assert_eq!(report.steps[0].exit, Some(0), "{:?}", report.steps);
    }

    /// An npm-style install in `dir`: `claude.cmd` (npm's shim) and a `cli.js` that prints its
    /// arguments as JSON. Node is the one on the runner's PATH.
    pub(crate) fn fake_npm_claude(dir: &Path) -> PathBuf {
        let script = dir.join(r"node_modules\@anthropic-ai\claude-code");
        std::fs::create_dir_all(&script).unwrap();
        std::fs::write(
            script.join("cli.js"),
            "process.stdout.write(JSON.stringify(process.argv.slice(2)) + '\\n');\n",
        )
        .unwrap();
        let shim = dir.join("claude.cmd");
        std::fs::write(&shim, super::tests::NPM_SHIM).unwrap();
        assert!(
            Command::new("node").arg("--version").output().is_ok(),
            "these tests need node.exe on PATH"
        );
        shim
    }

    fn printed_args(out: &std::process::Output) -> Vec<String> {
        let text = String::from_utf8_lossy(&out.stdout);
        serde_json::from_str(text.trim())
            .unwrap_or_else(|e| panic!("{e}: {text} / {}", String::from_utf8_lossy(&out.stderr)))
    }

    /// Review fix (T29b H1): an npm shim runs as `node.exe <cli.js>`: a multi-line system prompt and
    /// cmd.exe's special characters arrive unchanged, by path and by bare name on the child's PATH.
    #[test]
    fn an_npm_shim_runs_node_with_a_multi_line_argument() {
        let dir = tempfile::tempdir().unwrap();
        let shim = fake_npm_claude(dir.path());
        let args: Vec<String> = [
            "-p",
            "hi",
            "--append-system-prompt",
            "one\n\ntwo \"q\" 100% & a|b ^ !x!",
            "--model",
            "sonnet",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(prompt_on_stdin(&shim, &args, None), None);
        let out = command(&shim, &args)
            .unwrap()
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(printed_args(&out), args);

        let path = std::env::join_paths(std::iter::once(dir.path().to_path_buf()).chain(
            std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()),
        ))
        .unwrap();
        let out = command_in(Path::new("claude"), &args, Some(&path))
            .unwrap()
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(printed_args(&out), args);

        // In a terminal the shim runs node directly too: nothing is refused.
        let exe = shim.to_string_lossy().into_owned();
        assert!(batch_args_refused(&exe, &args).is_empty());
        let (launch, argv) = terminal_agent(&exe, &args).unwrap();
        assert!(
            launch.to_ascii_lowercase().ends_with("node.exe"),
            "{launch}"
        );
        assert!(argv[0].ends_with("cli.js"), "{argv:?}");
        assert_eq!(argv[1..], args[..]);
    }

    /// Review fix (T29b H1): a batch file that is not a node shim cannot carry a line break: the
    /// refusal names the option.
    #[test]
    fn a_plain_batch_file_refuses_a_multi_line_argument_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let bat = dir.path().join("agent.cmd");
        std::fs::write(&bat, "@echo off\r\necho %*\r\n").unwrap();
        let err = command(&bat, &["--append-system-prompt", "one\ntwo"]).unwrap_err();
        assert!(
            err.to_string()
                .contains("the value of --append-system-prompt"),
            "{err}"
        );
    }

    /// Review fix (T29b H1): a native `.exe` later on PATH wins over a `.cmd` earlier on it.
    #[test]
    fn a_native_program_later_on_the_path_wins_over_a_batch_file() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        std::fs::write(
            a.path().join("cortex-t29b.cmd"),
            "@echo off\r\necho from cmd\r\n",
        )
        .unwrap();
        let root = std::env::var_os("SystemRoot").unwrap();
        std::fs::copy(
            Path::new(&root).join(r"System32\hostname.exe"),
            b.path().join("cortex-t29b.exe"),
        )
        .unwrap();
        let path = std::env::join_paths([a.path(), b.path()]).unwrap();
        let out = command_in(Path::new("cortex-t29b"), &[] as &[&str], Some(&path))
            .unwrap()
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(out.status.success());
        assert_ne!(String::from_utf8_lossy(&out.stdout).trim(), "from cmd");
    }

    /// Review fix (T29b H2): git and curl are found without a Unix path.
    #[test]
    fn git_and_curl_are_windows_programs() {
        assert!(curl_program().ends_with(r"System32\curl.exe"));
        let git = git_program();
        assert!(git
            .to_string_lossy()
            .to_ascii_lowercase()
            .ends_with("git.exe"));
    }

    /// Review fix (T27 S2): a prompt with a line break for a `.cmd` agent leaves the argv.
    #[test]
    fn a_multi_line_prompt_for_a_cmd_agent_goes_on_stdin() {
        let dir = tempfile::tempdir().unwrap();
        let shim = dir.path().join("claude.cmd");
        std::fs::write(&shim, "@echo off\r\n").unwrap();
        let args: Vec<String> = vec!["-p".into(), "one\ntwo".into(), "--verbose".into()];
        let (rest, prompt) = prompt_on_stdin(&shim, &args, None).unwrap();
        assert_eq!(rest, vec!["-p".to_string(), "--verbose".to_string()]);
        assert_eq!(prompt, "one\ntwo");
        assert_eq!(prompt_on_stdin(Path::new("claude.exe"), &args, None), None);
    }
}
