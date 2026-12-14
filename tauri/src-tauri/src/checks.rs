//! T20b: checks declared by a repo (`.cortex/checks.json`), run for a bot by `cortex_run_check`.
//!
//! **What runs.** Only a check the repo declares: `{"checks":{"<name>":{"command":["prog","arg"…],
//! "timeout":<seconds ≤ 3600>,"summary"?:"tests"}}}`. An argv array (no shell string is ever built),
//! never a command or an argument from the bot. The manifest is read from the area's main folder, so a
//! Session's agent cannot declare a new check by editing its worktree; the check then runs in the area
//! folder or in a Session's worktree.
//!
//! **How it runs.** Its own process group (`process_group(0)`), no stdin, output captured with a size
//! cap (the tail is kept for the summary; test counts are parsed line by line as the output streams,
//! so a long output does not lose them). On timeout the whole group gets SIGTERM, then SIGKILL: the
//! children of children too. Whatever the check left behind in its group after it exited is killed as
//! well.

use crate::error::{CortexError, CortexResult};
use crate::platform;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// Where a repo declares its checks, relative to the area folder.
pub const MANIFEST: &str = ".cortex/checks.json";
/// The longest timeout a check may declare (one hour).
pub const MAX_TIMEOUT_SECS: u64 = 3600;
/// Output bytes kept (the tail) for the summary.
pub const OUTPUT_CAP: usize = 256 * 1024;
/// Lines and characters of the summary returned to the bot.
const SUMMARY_LINES: usize = 12;
const SUMMARY_CHARS: usize = 1500;
/// Between SIGTERM and SIGKILL.
const KILL_GRACE: Duration = Duration::from_secs(2);
/// The process groups of the checks running now (`stop_all` on exit).
static RUNNING: Mutex<Vec<i32>> = Mutex::new(Vec::new());

/// On exit: every running check's process group gets SIGTERM, then SIGKILL (no wait).
pub fn stop_all() {
    let groups = RUNNING.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for pid in &groups {
        group_signal(*pid, platform::process::SIGTERM);
    }
    if !groups.is_empty() {
        std::thread::sleep(Duration::from_millis(300));
    }
    for pid in groups {
        if platform::process::group_alive(pid) {
            group_signal(pid, platform::process::SIGKILL);
        }
    }
}

/// Whether a check is running now (tests).
pub fn running() -> usize {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner()).len()
}

fn is_running(pid: i32) -> bool {
    RUNNING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(&pid)
}

/// T28a: «Stop» on one running check: its process group gets SIGTERM, then SIGKILL after the grace if
/// it is still there. Only a group in the running list is signalled (never a reaped one).
pub fn stop_run(pid: i32) {
    if !is_running(pid) {
        return;
    }
    group_signal(pid, platform::process::SIGTERM);
    std::thread::spawn(move || {
        std::thread::sleep(KILL_GRACE);
        if is_running(pid) && platform::process::group_alive(pid) {
            group_signal(pid, platform::process::SIGKILL);
        }
    });
}
/// After the check exits, how long its output pipes may stay open (a leftover child holding them).
const DRAIN: Duration = Duration::from_millis(1500);

/// One declared check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CheckDef {
    pub command: Vec<String>,
    pub timeout: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

impl CheckDef {
    pub fn counts_tests(&self) -> bool {
        self.summary.as_deref() == Some("tests")
    }
}

#[derive(Debug, Deserialize)]
struct ManifestFile {
    checks: BTreeMap<String, CheckDef>,
}

fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 64
        && n.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The checks of the area at `root`. Errors are English sentences shown to the bot.
pub fn load_manifest(root: &Path) -> Result<BTreeMap<String, CheckDef>, String> {
    let path = root.join(MANIFEST);
    let bytes = std::fs::read(&path)
        .map_err(|_| format!("The area declares no checks ({MANIFEST} not found)."))?;
    let file: ManifestFile =
        serde_json::from_slice(&bytes).map_err(|e| format!("{MANIFEST} cannot be read: {e}."))?;
    for (name, def) in &file.checks {
        if !valid_name(name) {
            return Err(format!(
                "{MANIFEST}: the check name “{name}” is not valid (letters, digits, - _ . only)."
            ));
        }
        if def.command.is_empty() || def.command[0].trim().is_empty() {
            return Err(format!("{MANIFEST}: the check “{name}” has no command."));
        }
        if def.command.iter().any(|a| a.contains('\0')) {
            return Err(format!(
                "{MANIFEST}: the check “{name}” has an invalid argument."
            ));
        }
        if def.timeout == 0 || def.timeout > MAX_TIMEOUT_SECS {
            return Err(format!(
                "{MANIFEST}: the timeout of “{name}” must be from 1 to {MAX_TIMEOUT_SECS} seconds."
            ));
        }
        if def.summary.as_deref().is_some_and(|s| s != "tests") {
            return Err(format!(
                "{MANIFEST}: “summary” of “{name}” can only be “tests”."
            ));
        }
    }
    Ok(file.checks)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CheckStatus {
    Ok,
    Failed,
    Timeout,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckStep {
    pub name: String,
    /// `null` when the step was killed (timeout) or ended by a signal.
    pub exit: Option<i32>,
    /// A short tail of the output.
    pub summary: String,
}

/// What `cortex_run_check` returns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckReport {
    pub check: String,
    pub status: CheckStatus,
    pub steps: Vec<CheckStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tests_passed: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tests_failed: Option<u32>,
    pub duration_ms: u64,
}

impl CheckReport {
    /// One line for a proposal's outcome and an Attention: «ok · 12 passed, 0 failed · 3.2 s».
    pub fn one_line(&self) -> String {
        let status = match self.status {
            CheckStatus::Ok => "ok",
            CheckStatus::Failed => "failed",
            CheckStatus::Timeout => "timeout",
        };
        let tests = match (self.tests_passed, self.tests_failed) {
            (None, None) => String::new(),
            (p, f) => format!(" · {} passed, {} failed", p.unwrap_or(0), f.unwrap_or(0)),
        };
        format!(
            "Check “{}”: {status}{tests} · {:.1} s",
            self.check,
            self.duration_ms as f64 / 1000.0
        )
    }
}

/* ---------- Test counts ---------- */

/// Running totals of the known test summaries (cargo test, vitest).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TestCounts {
    pub passed: u32,
    pub failed: u32,
    pub seen: bool,
}

/// Without ANSI escape sequences (vitest colors its summary).
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' {
            if it.peek() == Some(&'[') {
                it.next();
                for d in it.by_ref() {
                    if d.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// `<n> <word>` pairs in a summary line: «3 passed», «1 failed».
fn count_before(words: &[&str], word: &str) -> Option<u32> {
    words
        .windows(2)
        .find(|w| w[1].trim_matches(|c: char| !c.is_ascii_alphabetic()) == word)
        .and_then(|w| w[0].parse().ok())
}

impl TestCounts {
    /// Adds what one output line says, if it is a known summary line:
    /// - cargo test: `test result: ok. 12 passed; 0 failed; 0 ignored; …` (one per test binary, summed);
    /// - vitest: ` Tests  1 failed | 41 passed (42)` (not the `Test Files` line).
    pub fn observe(&mut self, line: &str) {
        let l = strip_ansi(line);
        let t = l.trim();
        if let Some(rest) = t.strip_prefix("test result:") {
            let words: Vec<&str> = rest.split_whitespace().collect();
            self.passed += count_before(&words, "passed").unwrap_or(0);
            self.failed += count_before(&words, "failed").unwrap_or(0);
            self.seen = true;
            return;
        }
        if let Some(rest) = t.strip_prefix("Tests") {
            if !rest.starts_with(char::is_whitespace) {
                return;
            }
            let words: Vec<&str> = rest.split_whitespace().collect();
            let p = count_before(&words, "passed");
            let f = count_before(&words, "failed");
            if p.is_some() || f.is_some() {
                self.passed += p.unwrap_or(0);
                self.failed += f.unwrap_or(0);
                self.seen = true;
            }
        }
    }
}

/// The counts of a whole output (for tests and one-off use).
pub fn parse_test_counts(output: &str) -> Option<(u32, u32)> {
    let mut c = TestCounts::default();
    for l in output.lines() {
        c.observe(l);
    }
    c.seen.then_some((c.passed, c.failed))
}

/// The last non-empty lines of the output, ANSI-free, at most [`SUMMARY_CHARS`].
pub fn summary_tail(output: &str) -> String {
    let lines: Vec<String> = output
        .lines()
        .map(|l| strip_ansi(l).trim_end().to_string())
        .filter(|l| !l.trim().is_empty())
        .collect();
    let start = lines.len().saturating_sub(SUMMARY_LINES);
    let text = lines[start..].join("\n");
    let n = text.chars().count();
    if n > SUMMARY_CHARS {
        let skip = n - SUMMARY_CHARS;
        format!("…{}", text.chars().skip(skip).collect::<String>())
    } else {
        text
    }
}

/* ---------- Running ---------- */

/// The captured output: the tail (capped) and the test counts so far.
#[derive(Default)]
struct Capture {
    tail: VecDeque<u8>,
    partial: Vec<u8>,
    counts: TestCounts,
}

impl Capture {
    fn push(&mut self, bytes: &[u8]) {
        for &b in bytes {
            if b == b'\n' {
                let line = String::from_utf8_lossy(&self.partial).into_owned();
                self.counts.observe(&line);
                self.partial.clear();
            } else if self.partial.len() < 64 * 1024 {
                self.partial.push(b);
            }
        }
        self.tail.extend(bytes.iter().copied());
        let over = self.tail.len().saturating_sub(OUTPUT_CAP);
        if over > 0 {
            self.tail.drain(..over);
        }
    }

    fn finish(&mut self) {
        if !self.partial.is_empty() {
            let line = String::from_utf8_lossy(&self.partial).into_owned();
            self.counts.observe(&line);
            self.partial.clear();
        }
    }
}

/// How a check is launched: the folder, an optional `PATH`, the extra environment (tests).
#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    pub path_env: Option<String>,
    pub env: Vec<(String, String)>,
    /// Overrides the declared timeout (tests only).
    pub timeout: Option<Duration>,
    /// T28a: «Stop» from «Running» for this run.
    pub stop: Option<Arc<CheckStop>>,
}

/// The text the bot reads when you stopped its check: not a failure of the code.
pub const STOPPED_NOTE: &str = "[stopped by the user from Running: not a failure of the code; do not run it again in this turn]";

/// T28a: «Stop» for one run. A stop asked before the spawn is kept and applied right after it; one
/// asked while it runs signals its process group ([`stop_run`]).
#[derive(Debug, Default)]
pub struct CheckStop {
    pid: Mutex<Option<i32>>,
    requested: std::sync::atomic::AtomicBool,
}

impl CheckStop {
    pub fn request(&self) {
        self.requested
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let pid = *self.pid.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = pid {
            stop_run(p);
        }
    }

    pub fn requested(&self) -> bool {
        self.requested.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn set_pid(&self, pid: Option<i32>) {
        *self.pid.lock().unwrap_or_else(|e| e.into_inner()) = pid;
    }
}

fn reader(mut r: impl Read + Send + 'static, cap: Arc<Mutex<Capture>>, done: mpsc::Sender<()>) {
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            match r.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if let Ok(mut c) = cap.lock() {
                        c.push(&buf[..n]);
                    }
                }
            }
        }
        let _ = done.send(());
    });
}

/// A signal to the check's process group only (never to a bare pid).
fn group_signal(pid: i32, sig: i32) {
    if pid > 0 {
        // The group the check leads; `-pid` never names a lone process.
        platform::process::signal_group(pid, sig);
    }
}

/// The environment handed to a check: the inherited one without Cortex's own keys.
pub fn check_env(vars: impl Iterator<Item = (String, String)>) -> Vec<(String, String)> {
    vars.filter(|(k, _)| {
        !k.starts_with("CORTEX_")
            && k != crate::bots::mcp::TOKEN_ENV
            && !crate::terminal::command::INHERITED_MARKERS.contains(&k.as_str())
    })
    .collect()
}

/// The program: a relative path with a `/` (`./scripts/verify.sh`) is taken from the run folder.
fn program(dir: &Path, prog: &str) -> PathBuf {
    let p = Path::new(prog);
    if p.is_relative() && prog.contains('/') {
        dir.join(p)
    } else {
        p.to_path_buf()
    }
}

/// Runs the declared check `name` in `dir` and waits for it (at most its timeout plus the kill grace).
pub fn run(name: &str, def: &CheckDef, dir: &Path, opts: &RunOptions) -> CortexResult<CheckReport> {
    if !dir.is_dir() {
        return Err(CortexError::NotFound(format!(
            "The folder {} does not exist.",
            dir.display()
        )));
    }
    let timeout = opts
        .timeout
        .unwrap_or_else(|| Duration::from_secs(def.timeout.clamp(1, MAX_TIMEOUT_SECS)));
    let mut cmd = match platform::process::command_in(
        &program(dir, &def.command[0]),
        &def.command[1..],
        opts.path_env.as_deref().map(std::ffi::OsStr::new),
    ) {
        Ok(c) => c,
        Err(e) => {
            return Ok(CheckReport {
                check: name.into(),
                status: CheckStatus::Failed,
                steps: vec![CheckStep {
                    name: name.into(),
                    exit: None,
                    summary: format!("The check did not start: {e}."),
                }],
                tests_passed: None,
                tests_failed: None,
                duration_ms: 0,
            })
        }
    };
    cmd.current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // The environment of a Session agent (the agents' base environment), minus what is Cortex's own:
    // no `CORTEX_*` override (data folder, write switch, fake agents), no turn MCP token, no markers
    // of a Claude Code session Cortex was started from.
    cmd.env_clear().envs(check_env(std::env::vars()));
    if let Some(p) = &opts.path_env {
        cmd.env("PATH", p);
    }
    for (k, v) in &opts.env {
        cmd.env(k, v);
    }
    let started = Instant::now();
    let mut child = match platform::process::spawn_in_group(&mut cmd) {
        Ok(c) => c,
        Err(e) => {
            return Ok(CheckReport {
                check: name.into(),
                status: CheckStatus::Failed,
                steps: vec![CheckStep {
                    name: name.into(),
                    exit: None,
                    summary: format!("The check did not start: {e}."),
                }],
                tests_passed: None,
                tests_failed: None,
                duration_ms: started.elapsed().as_millis() as u64,
            })
        }
    };
    let pid = child.id() as i32;
    RUNNING.lock().unwrap_or_else(|e| e.into_inner()).push(pid);
    if let Some(stop) = &opts.stop {
        stop.set_pid(Some(pid));
        // Asked before the spawn (or in between): applied now.
        if stop.requested() {
            stop_run(pid);
        }
    }
    let cap = Arc::new(Mutex::new(Capture::default()));
    let (done_tx, done_rx) = mpsc::channel();
    if let Some(out) = child.stdout.take() {
        reader(out, Arc::clone(&cap), done_tx.clone());
    }
    if let Some(err) = child.stderr.take() {
        reader(err, Arc::clone(&cap), done_tx.clone());
    }
    drop(done_tx);
    let (exit_tx, exit_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = exit_tx.send(child.wait());
    });
    let mut timed_out = false;
    let status = match exit_rx.recv_timeout(timeout) {
        Ok(s) => s.ok(),
        Err(_) => {
            timed_out = true;
            // Only to the group: the waiter may reap the leader at any instant, and a bare `kill(pid)`
            // could then reach a reused pid. The leader is in its group until reaped.
            group_signal(pid, platform::process::SIGTERM);
            match exit_rx.recv_timeout(KILL_GRACE) {
                Ok(s) => s.ok(),
                Err(_) => {
                    group_signal(pid, platform::process::SIGKILL);
                    exit_rx.recv_timeout(KILL_GRACE).ok().and_then(|s| s.ok())
                }
            }
        }
    };
    // The leader is reaped now: only the group may still have members (children of children). On a
    // timeout they get the same end; after a normal exit, leftovers of the check go too.
    if platform::process::group_alive(pid) {
        group_signal(pid, platform::process::SIGTERM);
        let deadline = Instant::now() + KILL_GRACE;
        while platform::process::group_alive(pid) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        if platform::process::group_alive(pid) {
            group_signal(pid, platform::process::SIGKILL);
        }
    }
    if let Some(stop) = &opts.stop {
        stop.set_pid(None);
    }
    RUNNING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|p| *p != pid);
    // The output readers end when the pipes close.
    let drain_until = Instant::now() + DRAIN;
    for _ in 0..2 {
        let left = drain_until.saturating_duration_since(Instant::now());
        if done_rx.recv_timeout(left).is_err() {
            break;
        }
    }
    let (output, counts) = {
        let mut c = cap.lock().unwrap_or_else(|e| e.into_inner());
        c.finish();
        let bytes: Vec<u8> = c.tail.iter().copied().collect();
        (String::from_utf8_lossy(&bytes).into_owned(), c.counts)
    };
    let exit = if timed_out {
        None
    } else {
        status.and_then(|s| s.code())
    };
    let signal = status.and_then(|s| platform::process::exit_signal(&s));
    let mut summary = summary_tail(&output);
    if timed_out {
        let note = format!("[stopped: over the {} s timeout]", timeout.as_secs());
        summary = if summary.is_empty() {
            note
        } else {
            format!("{summary}\n{note}")
        };
    } else if let (None, Some(sig)) = (exit, signal) {
        summary = format!("{summary}\n[ended by signal {sig}]")
            .trim_start()
            .to_string();
    }
    if opts.stop.as_ref().is_some_and(|s| s.requested()) {
        summary = format!("{summary}\n{STOPPED_NOTE}")
            .trim_start()
            .to_string();
    }
    let status = if timed_out {
        CheckStatus::Timeout
    } else if exit == Some(0) {
        CheckStatus::Ok
    } else {
        CheckStatus::Failed
    };
    let (tests_passed, tests_failed) = if def.counts_tests() && counts.seen {
        (Some(counts.passed), Some(counts.failed))
    } else {
        (None, None)
    };
    Ok(CheckReport {
        check: name.into(),
        status,
        steps: vec![CheckStep {
            name: name.into(),
            exit,
            summary,
        }],
        tests_passed,
        tests_failed,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cargo_and_vitest_counts() {
        let cargo = "running 3 tests\ntest a ... ok\ntest result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n\
                     test result: FAILED. 5 passed; 2 failed; 1 ignored; 0 measured\n";
        assert_eq!(parse_test_counts(cargo), Some((8, 2)));
        let vitest = " Test Files  1 failed | 3 passed (4)\n      \u{1b}[1mTests\u{1b}[22m  \u{1b}[31m1 failed\u{1b}[39m | \u{1b}[32m41 passed\u{1b}[39m (42)\n";
        assert_eq!(parse_test_counts(vitest), Some((41, 1)));
        assert_eq!(parse_test_counts(" Tests  42 passed (42)"), Some((42, 0)));
        assert_eq!(parse_test_counts("nothing here\nTestsuite 3 passed"), None);
    }

    #[test]
    fn summary_is_a_short_tail() {
        let out: String = (1..=40).map(|i| format!("line {i}\n\n")).collect();
        let s = summary_tail(&out);
        assert!(s.starts_with("line 29"));
        assert!(s.ends_with("line 40"));
        assert_eq!(s.lines().count(), SUMMARY_LINES);
    }

    #[test]
    fn manifest_rules() {
        let dir = tempfile::Builder::new()
            .prefix("cortex-tauri-test-")
            .tempdir_in(crate::platform::paths::test_tmp())
            .unwrap();
        assert!(load_manifest(dir.path()).is_err());
        std::fs::create_dir_all(dir.path().join(".cortex")).unwrap();
        let write = |s: &str| std::fs::write(dir.path().join(MANIFEST), s).unwrap();
        write(
            r#"{"checks":{"test":{"command":["cargo","test"],"timeout":600,"summary":"tests"}}}"#,
        );
        let m = load_manifest(dir.path()).unwrap();
        assert!(m["test"].counts_tests());
        write(r#"{"checks":{"test":{"command":"cargo test","timeout":600}}}"#);
        assert!(
            load_manifest(dir.path()).is_err(),
            "a shell string is not a command"
        );
        write(r#"{"checks":{"test":{"command":["x"],"timeout":3601}}}"#);
        assert!(load_manifest(dir.path()).is_err());
        write(r#"{"checks":{"a b":{"command":["x"],"timeout":1}}}"#);
        assert!(load_manifest(dir.path()).is_err());
        write(r#"{"checks":{"t":{"command":["x"],"timeout":1,"shell":true}}}"#);
        assert!(load_manifest(dir.path()).is_err(), "unknown keys refused");
    }

    #[test]
    fn the_environment_drops_cortex_keys() {
        let vars = [
            ("HOME", "/tmp/h"),
            ("CORTEX_DATA_DIR", "/tmp/d"),
            ("CORTEX_MCP_TOKEN", "t"),
            ("CLAUDECODE", "1"),
            ("LANG", "en_US.UTF-8"),
        ]
        .map(|(k, v)| (k.to_string(), v.to_string()));
        let env = check_env(vars.into_iter());
        let keys: Vec<&str> = env.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["HOME", "LANG"]);
    }

    #[test]
    fn stop_all_ends_a_running_check() {
        let dir = tempfile::tempdir().unwrap();
        let def = CheckDef {
            command: platform::process::test_long_tree_command(),
            timeout: 30,
            summary: None,
        };
        let d = dir.path().to_path_buf();
        let t0 = Instant::now();
        let h = std::thread::spawn(move || run("long", &def, &d, &RunOptions::default()).unwrap());
        while running() == 0 && t0.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        stop_all();
        let r = h.join().unwrap();
        assert_eq!(r.status, CheckStatus::Failed);
        // Ended from outside: by a signal on Unix (no exit code), with the job's exit code on Windows
        // (no signals there).
        let step = &r.steps[0];
        assert!(
            step.summary.contains("signal") || step.exit.is_some_and(|c| c != 0),
            "{:?}",
            r.steps
        );
        assert!(t0.elapsed() < Duration::from_secs(10));
        assert_eq!(running(), 0);
    }
}
