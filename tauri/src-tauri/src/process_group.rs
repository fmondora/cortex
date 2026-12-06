//! Signals to a process group (port of `ProcessGroup.swift`): used by terminals and Session agents. The
//! child is the group leader (`setsid` in the PTY, `process_group(0)` for agents), so `kill(-pid, …)`
//! reaches the grandchildren too. No recurring timer: each step of the escalation is a one-off wait on
//! a thread.

use std::sync::Arc;
use std::time::Duration;

/// To the group and to the group leader (if the group is gone, at least to the process).
pub fn signal(pid: i32, sig: i32) {
    if pid <= 0 {
        return;
    }
    // SAFETY: signals to a group we created; the caller guarantees the pid has not been reaped yet
    // (so not reused).
    unsafe {
        libc::kill(-pid, sig);
        libc::kill(pid, sig);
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

pub type IsDone = Arc<dyn Fn() -> bool + Send + Sync>;
pub type WillSend = Arc<dyn Fn(i32) + Send + Sync>;

/// To the group; to the leader only until it has been reaped (`reaped()` false): after reaping its pid
/// may belong to another process.
fn send(pid: i32, sig: i32, reaped: &Option<IsDone>) {
    if reaped.as_ref().is_some_and(|r| r()) {
        // SAFETY: only the group we created; if it is gone, ESRCH.
        unsafe {
            libc::kill(-pid, sig);
        }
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
    signals: &[i32],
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
