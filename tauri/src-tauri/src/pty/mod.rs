//! Our own PTY on `portable-pty`: the child is session leader and group leader (`setsid` at spawn),
//! initial size set **before** the program starts (`openpty` with the real grid), resize, bytes to
//! the UI coalesced (~8 ms) and never cut in the middle of a UTF-8 character, bell and silence
//! recognised in the stream, exit notified after the last byte, gentle escalating close
//! (SIGHUP → SIGTERM → SIGKILL) to the group and to the foreground job.
//!
//! Threads: one reads the master, one waits for the exit, one coalesces and delivers (sleeps on the
//! channel: no polling), one writes (a blocked write never stops the caller).

use crate::platform::process;
use crate::terminal::activity::BellScanner;
use crate::terminal::command::TerminalCommand;
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use std::io::{Read, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Coalescing of bytes to the UI.
pub const COALESCE: Duration = Duration::from_millis(8);
/// After the exit, how long the last byte is awaited (a grandchild may keep the PTY open).
pub const DRAIN: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PtyEvent {
    /// The program's bytes, whole UTF-8 (a character is never split between two events).
    Data(Vec<u8>),
    /// A real bell (not the one closing an OSC).
    Bell,
    /// Silence after some output (once, until more output arrives).
    Silence,
    /// The process exited; it arrives after the last `Data`. `code` `None` = signal.
    Exited { code: Option<i32>, signal: bool },
}

pub type OnEvent = Arc<dyn Fn(PtyEvent) + Send + Sync>;

#[derive(Debug, Clone, Copy)]
pub struct PtyOptions {
    pub coalesce: Duration,
    /// `None` = no silence event.
    pub silence: Option<Duration>,
    pub drain: Duration,
}

impl Default for PtyOptions {
    fn default() -> Self {
        PtyOptions {
            coalesce: COALESCE,
            silence: Some(crate::terminal::activity::SILENCE),
            drain: DRAIN,
        }
    }
}

/// Holds back the incomplete tail of a UTF-8 character until the next block.
#[derive(Debug, Default, Clone)]
pub struct Utf8Chunker {
    tail: Vec<u8>,
}

/// Expected length of a sequence from its first byte (0 = not a valid start).
fn seq_len(b: u8) -> usize {
    match b {
        0x00..=0x7F => 1,
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => 0,
    }
}

impl Utf8Chunker {
    /// The bytes ready to deliver: everything except a sequence started and not finished at the
    /// tail. Invalid bytes pass as they are (they are not held forever).
    pub fn push(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut buf = std::mem::take(&mut self.tail);
        buf.extend_from_slice(bytes);
        // Looks for the last sequence start in the last 3 bytes.
        let n = buf.len();
        let from = n.saturating_sub(3);
        for i in (from..n).rev() {
            let b = buf[i];
            if b & 0xC0 == 0x80 {
                continue; // continuation byte
            }
            let need = seq_len(b);
            if need > 1 && n - i < need {
                self.tail = buf.split_off(i);
            }
            break;
        }
        buf
    }

    /// At the end of the stream: whatever is left, incomplete too.
    pub fn finish(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.tail)
    }
}

enum Msg {
    Data(Vec<u8>),
    Eof,
    Exited { code: Option<i32>, signal: bool },
}

#[derive(Default)]
struct ExitState {
    exited: bool,
    /// Exit delivered (after the last byte).
    delivered: bool,
}

type Killer = Arc<Mutex<Option<Box<dyn ChildKiller + Send + Sync>>>>;

pub struct PtyProcess {
    pid: i32,
    /// `None` once closed as the soft stop (Windows: closing the ConPTY; never on macOS).
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    /// The hard stop when the platform could not adopt the child (Windows, review fix T27 S5):
    /// portable-pty's own kill. `None` on macOS (adopting always succeeds there).
    killer: Killer,
    writer: Sender<Vec<u8>>,
    exit: Arc<(Mutex<ExitState>, Condvar)>,
}

impl PtyProcess {
    /// Starts `cmd` in a PTY of `cols`×`rows`. Readable error if the PTY does not start.
    pub fn spawn(
        cmd: &TerminalCommand,
        cols: u16,
        rows: u16,
        opts: PtyOptions,
        on_event: OnEvent,
    ) -> Result<PtyProcess, String> {
        let system = native_pty_system();
        let pair = system
            .openpty(PtySize {
                rows: rows.max(1),
                cols: cols.max(1),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("PTY not available: {e}"))?;
        let mut builder = CommandBuilder::new(&cmd.executable);
        builder.args(&cmd.arguments);
        builder.env_clear();
        for (k, v) in &cmd.environment {
            builder.env(k, v);
        }
        builder.cwd(&cmd.working_directory);
        let mut child = pair
            .slave
            .spawn_command(builder)
            .map_err(|e| format!("The terminal did not start: {e}"))?;
        // The slave stays with the child only: so reading ends when the program closes.
        drop(pair.slave);
        let pid = child.process_id().map(|p| p as i32).unwrap_or(0);
        let killer: Killer = Arc::new(Mutex::new(if process::adopt(pid) {
            None
        } else {
            Some(child.clone_killer())
        }));
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("PTY not readable: {e}"))?;
        let mut pty_writer = pair
            .master
            .take_writer()
            .map_err(|e| format!("PTY not writable: {e}"))?;

        let (tx, rx) = std::sync::mpsc::channel::<Msg>();
        let exit: Arc<(Mutex<ExitState>, Condvar)> = Arc::default();

        // Reading.
        let tx_read = tx.clone();
        std::thread::Builder::new()
            .name("pty-lettura".into())
            .spawn(move || {
                let mut chunk = vec![0u8; 64 * 1024];
                loop {
                    match reader.read(&mut chunk) {
                        Ok(0) => break,
                        Ok(n) => {
                            if tx_read.send(Msg::Data(chunk[..n].to_vec())).is_err() {
                                return;
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break, // EIO: nobody keeps the slave open any more
                    }
                }
                let _ = tx_read.send(Msg::Eof);
            })
            .map_err(|e| e.to_string())?;

        // Waiting for the exit without reaping (WNOWAIT): until the pid is reaped, a concurrent
        // signal cannot hit a reused process.
        let tx_wait = tx;
        let exit_w = Arc::clone(&exit);
        std::thread::Builder::new()
            .name("pty-attesa".into())
            .spawn(move || {
                if pid > 0 {
                    process::wait_exit_no_reap(pid);
                }
                if let Ok(mut s) = exit_w.0.lock() {
                    s.exited = true;
                }
                let waited = child.wait();
                if pid > 0 {
                    process::release(pid);
                }
                let (code, signal) = match waited {
                    Ok(st) if st.signal().is_some() => (None, true),
                    Ok(st) => (Some(st.exit_code() as i32), false),
                    Err(_) => (None, true),
                };
                let _ = tx_wait.send(Msg::Exited { code, signal });
            })
            .map_err(|e| e.to_string())?;

        // Coalescing and delivery.
        let exit_p = Arc::clone(&exit);
        std::thread::Builder::new()
            .name("pty-consegna".into())
            .spawn(move || pump(rx, opts, on_event, exit_p))
            .map_err(|e| e.to_string())?;

        // Writing.
        let (wtx, wrx) = std::sync::mpsc::channel::<Vec<u8>>();
        std::thread::Builder::new()
            .name("pty-scrittura".into())
            .spawn(move || {
                for bytes in wrx {
                    if pty_writer.write_all(&bytes).is_err() {
                        break;
                    }
                    let _ = pty_writer.flush();
                }
            })
            .map_err(|e| e.to_string())?;

        Ok(PtyProcess {
            pid,
            master: Mutex::new(Some(pair.master)),
            killer,
            writer: wtx,
            exit,
        })
    }

    pub fn pid(&self) -> i32 {
        self.pid
    }

    /// Bytes to the program, as if the user had typed them.
    pub fn write(&self, bytes: &[u8]) {
        let _ = self.writer.send(bytes.to_vec());
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), String> {
        let m = self.master.lock().map_err(|_| "PTY not available")?;
        let m = m.as_ref().ok_or("PTY not available")?;
        m.resize(PtySize {
            rows: rows.max(1),
            cols: cols.max(1),
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| e.to_string())
    }

    pub fn size(&self) -> Option<(u16, u16)> {
        let m = self.master.lock().ok()?;
        m.as_ref()?.get_size().ok().map(|s| (s.cols, s.rows))
    }

    /// Group of the foreground job in the PTY (with an interactive shell it may differ from the child).
    pub fn foreground_group(&self) -> Option<i32> {
        let m = self.master.lock().ok()?;
        process::pty_foreground_group(&**m.as_ref()?)
    }

    pub fn has_exited(&self) -> bool {
        self.exit.0.lock().map(|s| s.exited).unwrap_or(true)
    }

    /// The platform's hard stop failed to reach the child (no job): portable-pty's kill, before the
    /// `SIGKILL` step. `None` on macOS.
    fn kill_fallback(&self) -> Option<process::WillSend> {
        self.killer.lock().ok()?.as_ref()?;
        let killer = Arc::clone(&self.killer);
        Some(Arc::new(move |sig| {
            if sig == process::SIGKILL {
                if let Some(k) = killer.lock().ok().as_mut().and_then(|k| k.as_mut()) {
                    let _ = k.kill();
                }
            }
        }))
    }

    /// Escalating signals to the child's group and to the foreground job's.
    pub fn terminate(&self, signals: &[i32], interval: Duration) {
        if self.has_exited() && !process::group_alive(self.pid) {
            return;
        }
        if process::PTY_SOFT_STOP_IS_CLOSE {
            // Windows: closing the pseudo console is the soft stop (CTRL_CLOSE_EVENT to its
            // processes); the signals that follow are the waits and the hard stop.
            if let Ok(mut m) = self.master.lock() {
                m.take();
            }
        }
        let mut groups = vec![self.pid];
        if let Some(fg) = self.foreground_group() {
            if !groups.contains(&fg) {
                groups.push(fg);
            }
        }
        for g in groups {
            let (is_done, reaped): (process::IsDone, process::IsDone) = if g == self.pid {
                let exit = Arc::clone(&self.exit);
                let exit2 = Arc::clone(&self.exit);
                (
                    Arc::new(move || {
                        exit.0.lock().map(|s| s.exited).unwrap_or(true) && !process::group_alive(g)
                    }),
                    Arc::new(move || exit2.0.lock().map(|s| s.exited).unwrap_or(true)),
                )
            } else {
                // The foreground job: only its group counts, and only the group is signalled.
                (
                    Arc::new(move || !process::group_alive(g)),
                    Arc::new(|| true),
                )
            };
            let fallback = if g == self.pid {
                self.kill_fallback()
            } else {
                None
            };
            process::escalate(g, signals, interval, is_done, fallback, Some(reaped));
        }
    }

    /// SIGKILL at once (on app exit, wait expired): to the groups, to the child if not reaped.
    pub fn kill_now(&self) {
        let mut groups = vec![self.pid];
        if let Some(fg) = self.foreground_group() {
            if !groups.contains(&fg) {
                groups.push(fg);
            }
        }
        for g in groups {
            // Groups of our PTY; if they are gone, ESRCH.
            process::signal_group(g, process::SIGKILL);
        }
        if !self.has_exited() {
            process::signal(self.pid, process::SIGKILL);
            if let Some(kill) = self.kill_fallback() {
                kill(process::SIGKILL);
            }
        }
    }

    /// Waits until the exit has been delivered (after the last byte). `false` on timeout.
    pub fn wait_exit(&self, timeout: Duration) -> bool {
        let (m, cv) = &*self.exit;
        let guard = m.lock().unwrap_or_else(|e| e.into_inner());
        let (g, _) = cv
            .wait_timeout_while(guard, timeout, |s| !s.delivered)
            .unwrap_or_else(|e| e.into_inner());
        g.delivered
    }
}

fn pump(
    rx: Receiver<Msg>,
    opts: PtyOptions,
    on_event: OnEvent,
    exit: Arc<(Mutex<ExitState>, Condvar)>,
) {
    let mut utf8 = Utf8Chunker::default();
    let mut bells = BellScanner::default();
    let mut pending: Vec<u8> = Vec::new();
    let mut flush_at: Option<Instant> = None;
    let mut last_output: Option<Instant> = None;
    let mut eof = false;
    let mut exited: Option<(Option<i32>, bool, Instant)> = None;

    let flush = |pending: &mut Vec<u8>, on_event: &OnEvent| {
        if !pending.is_empty() {
            on_event(PtyEvent::Data(std::mem::take(pending)));
        }
    };

    loop {
        if let Some((code, signal, at)) = exited {
            if eof || at.elapsed() >= opts.drain {
                pending.extend(utf8.finish());
                flush(&mut pending, &on_event);
                on_event(PtyEvent::Exited { code, signal });
                let (m, cv) = &*exit;
                if let Ok(mut s) = m.lock() {
                    s.delivered = true;
                }
                cv.notify_all();
                return;
            }
        }
        // The next deadline: coalescing, then end of the wait after the exit, then silence.
        let now = Instant::now();
        let deadline = [
            flush_at,
            exited.map(|(_, _, at)| at + opts.drain),
            match (opts.silence, last_output) {
                (Some(s), Some(t)) => Some(t + s),
                _ => None,
            },
        ]
        .into_iter()
        .flatten()
        .min();
        let msg = match deadline {
            Some(d) => rx.recv_timeout(d.saturating_duration_since(now)),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match msg {
            Ok(Msg::Data(bytes)) => {
                if bells.scan(&bytes) {
                    flush(&mut pending, &on_event);
                    on_event(PtyEvent::Bell);
                }
                pending.extend(utf8.push(&bytes));
                last_output = Some(Instant::now());
                if flush_at.is_none() {
                    flush_at = Some(Instant::now() + opts.coalesce);
                }
            }
            Ok(Msg::Eof) => {
                eof = true;
                pending.extend(utf8.finish());
                flush(&mut pending, &on_event);
                flush_at = None;
            }
            Ok(Msg::Exited { code, signal }) => {
                exited = Some((code, signal, Instant::now()));
                last_output = None;
            }
            Err(RecvTimeoutError::Timeout) => {
                let now = Instant::now();
                if flush_at.is_some_and(|f| f <= now) {
                    flush(&mut pending, &on_event);
                    flush_at = None;
                }
                if let (Some(s), Some(t)) = (opts.silence, last_output) {
                    if t + s <= now {
                        last_output = None;
                        if exited.is_none() {
                            on_event(PtyEvent::Silence);
                        }
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                // All senders closed without an exit (should not happen): close.
                pending.extend(utf8.finish());
                flush(&mut pending, &on_event);
                if exited.is_none() {
                    on_event(PtyEvent::Exited {
                        code: None,
                        signal: true,
                    });
                }
                let (m, cv) = &*exit;
                if let Ok(mut s) = m.lock() {
                    s.delivered = true;
                }
                cv.notify_all();
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_byte_utf8_split_between_two_reads() {
        let s = "a😀b".as_bytes(); // 😀 = F0 9F 98 80
        let mut c = Utf8Chunker::default();
        let first = c.push(&s[..3]); // «a», F0, 9F
        assert_eq!(first, b"a");
        let second = c.push(&s[3..]);
        assert_eq!(second, "😀b".as_bytes());
        assert!(std::str::from_utf8(&first).is_ok() && std::str::from_utf8(&second).is_ok());
        assert!(c.finish().is_empty());
    }

    #[test]
    fn utf8_every_possible_cut() {
        let s = "è→😀ok".as_bytes();
        for cut in 0..=s.len() {
            let mut c = Utf8Chunker::default();
            let a = c.push(&s[..cut]);
            let b = c.push(&s[cut..]);
            assert!(std::str::from_utf8(&a).is_ok(), "taglio {cut}");
            assert!(std::str::from_utf8(&b).is_ok(), "taglio {cut}");
            assert_eq!([a, b].concat(), s);
        }
    }

    #[test]
    fn invalid_bytes_pass() {
        let mut c = Utf8Chunker::default();
        assert_eq!(c.push(&[0xFF, b'a']), vec![0xFF, b'a']);
        assert_eq!(c.push(&[0xE2]), Vec::<u8>::new());
        assert_eq!(c.finish(), vec![0xE2]);
    }
}

/// Windows only (run by the `windows-latest` CI job; compiled, not run from the Mac).
#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn a_conpty_terminal_runs_echo_and_reads_its_output() {
        let cmd = TerminalCommand {
            executable: "cmd.exe".into(),
            arguments: vec!["/d".into(), "/c".into(), "echo cortex-conpty".into()],
            environment: std::env::vars().collect::<BTreeMap<_, _>>(),
            working_directory: std::env::temp_dir().to_string_lossy().into_owned(),
            program: vec!["cmd.exe".into()],
        };
        let out: Arc<Mutex<Vec<u8>>> = Arc::default();
        let sink = Arc::clone(&out);
        let p = PtyProcess::spawn(
            &cmd,
            80,
            24,
            PtyOptions::default(),
            Arc::new(move |e| {
                if let PtyEvent::Data(d) = e {
                    sink.lock().unwrap().extend(d);
                }
            }),
        )
        .unwrap();
        // portable-pty opens the pseudo console with PSEUDOCONSOLE_INHERIT_CURSOR: ConPTY first asks
        // for the cursor position (`ESC[6n`) and runs nothing until the terminal answers. In the app
        // xterm.js answers; here the test does.
        let t0 = std::time::Instant::now();
        while t0.elapsed() < Duration::from_secs(10) {
            if out.lock().unwrap().windows(4).any(|w| w == b"\x1b[6n") {
                p.write(b"\x1b[1;1R");
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(p.wait_exit(Duration::from_secs(20)));
        let text = String::from_utf8_lossy(&out.lock().unwrap()).into_owned();
        assert!(text.contains("cortex-conpty"), "{text}");
    }
}
