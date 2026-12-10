//! Processes (I28, T27a): spawn in a group, signals to the group (soft, then hard), exit observed
//! without reaping, liveness. Port of `ProcessGroup.swift` (was `process_group.rs`).
//!
//! macOS: the child is the group leader (`setsid` in the PTY, `process_group(0)` for the others), so
//! `kill(-pid, …)` reaches the grandchildren too. No recurring timer: each step of the escalation is
//! a one-off wait on a thread.
//! Windows (T27a): compiles; signals, liveness and the exit wait are not supported yet (no-ops).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// A signal number (the Unix numbering; on Windows the same numbers name the same intent).
pub type Signal = i32;

pub use imp::{
    exit_signal, group_alive, is_alive, pid_alive, pty_foreground_group, shell_env, signal,
    signal_group, spawn_in_group, wait_exit_no_reap, FALLBACK_SHELL, SIGABRT, SIGBUS, SIGHUP,
    SIGINT, SIGKILL, SIGSEGV, SIGTERM,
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

/// `<shell> -c <command>`: the program and arguments of a pipeline command.
pub fn shell_command(command: &str) -> (PathBuf, Vec<String>) {
    imp::shell_command(command)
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
    pub fn signal_group(pid: i32, sig: Signal) {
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
    use crate::platform::PlatformError;
    use std::path::PathBuf;
    use std::process::{Child, Command, ExitStatus};

    pub const SIGHUP: Signal = 1;
    pub const SIGINT: Signal = 2;
    pub const SIGKILL: Signal = 9;
    pub const SIGTERM: Signal = 15;
    pub const SIGSEGV: Signal = 11;
    pub const SIGABRT: Signal = 6;
    pub const SIGBUS: Signal = 10;

    pub const FALLBACK_SHELL: &str = "cmd.exe";

    pub fn shell_env() -> Option<String> {
        None
    }

    pub fn shell_command(command: &str) -> (PathBuf, Vec<String>) {
        (
            PathBuf::from("cmd.exe"),
            vec!["/c".to_string(), command.to_string()],
        )
    }

    pub fn spawn_in_group(_cmd: &mut Command) -> std::io::Result<Child> {
        Err(PlatformError::NotSupported.into())
    }

    pub fn signal(_pid: i32, _sig: Signal) {}

    pub fn signal_group(_pid: i32, _sig: Signal) {}

    pub fn is_alive(_pid: i32) -> bool {
        false
    }

    pub fn group_alive(_pid: i32) -> bool {
        false
    }

    pub fn pid_alive(_pid: u32) -> bool {
        false
    }

    pub fn wait_exit_no_reap(_pid: i32) {}

    pub fn exit_signal(_status: &ExitStatus) -> Option<Signal> {
        None
    }

    pub fn pty_foreground_group(_master: &dyn portable_pty::MasterPty) -> Option<i32> {
        None
    }
}
