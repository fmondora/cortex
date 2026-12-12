//! T31b (I31): the bot watchdog on a real (fake) engine process, with the injected monotonic clock:
//! a silent turn is stopped by N + 10 s and its process is gone; a line every 60 s for 10 min keeps
//! it alive; a `cortex_*` call in flight for N + 1 min keeps it alive; no watchdog, never stopped.
//! No test sleeps for more than a few milliseconds at a time.

mod common;

use common::*;
use cortex_tauri_lib::bots::engine::{Engine, GrokEngine};
use cortex_tauri_lib::bots::runner::{read_turn_watched, TurnOutcome};
use cortex_tauri_lib::bots::watchdog::{ManualClock, Watchdog};
use cortex_tauri_lib::chat::runner::{self as chat_runner, RunMsg};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};

const N: u32 = 1;

fn fake_grok() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-grok")
}

struct Turn {
    _dir: tempfile::TempDir,
    pid: i32,
    tx: Sender<RunMsg>,
    done: std::thread::JoinHandle<TurnOutcome>,
}

/// The fake Grok asked to stay silent for 20 s (real time), read with the watchdog (`Some`) or
/// without it.
fn start(clock: &ManualClock, busy: &Arc<AtomicUsize>, minutes: Option<u32>) -> Turn {
    let dir = tmp();
    let env = vec![
        (
            "GROK_HOME".to_string(),
            dir.path().join(".grok").to_string_lossy().into_owned(),
        ),
        ("FAKE_GROK_SLEEP".to_string(), "20".to_string()),
    ];
    let args: Vec<String> = [
        "-p",
        "wait [scenario:silent]",
        "--output-format",
        "stream-json",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let running = chat_runner::spawn(
        &fake_grok(),
        &args,
        &dir.path().to_string_lossy(),
        &env,
        Duration::from_millis(500),
    )
    .unwrap();
    let pid = running.control.pid();
    let tx = running.tx.clone();
    let dog = minutes
        .map(|m| Watchdog::new(m, clock.clock(), Arc::clone(busy), Duration::from_millis(2)));
    // The fake writes its first lines (init) before going silent: let them arrive before the
    // clock moves, or they count as activity at a later fake time.
    let sessions = dir.path().join(".grok").join("sessions");
    assert!(eventually(Duration::from_secs(10), || {
        std::fs::read_dir(&sessions).is_ok_and(|mut d| d.next().is_some())
    }));
    std::thread::sleep(Duration::from_millis(150));
    let done = std::thread::spawn(move || {
        read_turn_watched(running, Duration::from_secs(60), GrokEngine.parser(), dog)
    });
    Turn {
        _dir: dir,
        pid,
        tx,
        done,
    }
}

fn alive(pid: i32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Steps the clock by 1 s every few ms until `until`, calling `each` at every step.
fn run_clock(clock: &ManualClock, until: Duration, mut each: impl FnMut(Duration) -> bool) {
    while clock.now() < until {
        if !each(clock.now()) {
            return;
        }
        clock.advance(Duration::from_secs(1));
        std::thread::sleep(Duration::from_millis(3));
    }
}

#[test]
fn silent_turn_is_stopped_by_n_plus_10s_and_its_process_is_gone() {
    let clock = ManualClock::default();
    let busy = Arc::new(AtomicUsize::new(0));
    let t = start(&clock, &busy, Some(N));
    let t0 = Instant::now();
    let limit = Duration::from_secs(u64::from(N) * 60);
    // Up to one second before the limit: still running.
    run_clock(&clock, limit - Duration::from_secs(1), |_| {
        !t.done.is_finished()
    });
    assert!(!t.done.is_finished(), "stopped before {limit:?}");
    // The clock then stays at N + 10 s: the turn must end on its own (real time, a few seconds).
    run_clock(&clock, limit + Duration::from_secs(10), |_| true);
    assert!(
        eventually(Duration::from_secs(5), || t.done.is_finished()),
        "not stopped by N + 10 s (process alive: {})",
        alive(t.pid)
    );
    let out = t.done.join().unwrap();
    assert_eq!(out.no_output, Some(N));
    assert!(!out.timed_out && !out.ok());
    assert_eq!(out.describe(), "stopped: no output for 1 min");
    assert!(t0.elapsed() < Duration::from_secs(10), "{:?}", t0.elapsed());
    assert!(!alive(t.pid), "the engine process is still there");
}

#[test]
fn a_line_every_60s_for_10_min_keeps_the_turn_alive() {
    let clock = ManualClock::default();
    let busy = Arc::new(AtomicUsize::new(0));
    // The default N = 5 min: a line every 60 s keeps it alive for 10 min.
    let t = start(&clock, &busy, Some(5));
    let tx = t.tx.clone();
    run_clock(&clock, Duration::from_secs(10 * 60), |now| {
        if now.as_secs() % 60 == 0 {
            let _ = tx.send(RunMsg::Line(
                r#"{"type":"thinking","subtype":"delta","text":"…"}"#.into(),
            ));
            std::thread::sleep(Duration::from_millis(5));
        }
        !t.done.is_finished()
    });
    assert!(!t.done.is_finished(), "stopped despite the lines");
    assert!(alive(t.pid));
    // Then silence: stopped five minutes after the last line.
    run_clock(&clock, Duration::from_secs(16 * 60), |_| {
        !t.done.is_finished()
    });
    let out = t.done.join().unwrap();
    assert_eq!(out.no_output, Some(5));
}

#[test]
fn a_cortex_call_in_flight_keeps_the_turn_alive() {
    let clock = ManualClock::default();
    let busy = Arc::new(AtomicUsize::new(0));
    let t = start(&clock, &busy, Some(N));
    busy.store(1, Ordering::SeqCst);
    run_clock(&clock, Duration::from_secs(u64::from(N) * 60 + 60), |_| {
        !t.done.is_finished()
    });
    assert!(!t.done.is_finished(), "stopped during a cortex_* call");
    busy.store(0, Ordering::SeqCst);
    let ended = clock.now();
    let mut stopped_at = None;
    run_clock(&clock, ended + Duration::from_secs(5 * 60), |now| {
        if t.done.is_finished() {
            stopped_at = Some(now);
            return false;
        }
        true
    });
    let at = stopped_at.expect("never stopped after the call");
    assert!(at >= ended + Duration::from_secs(60), "{at:?}");
    assert_eq!(t.done.join().unwrap().no_output, Some(N));
}

#[test]
fn without_a_watchdog_the_turn_is_never_stopped() {
    let clock = ManualClock::default();
    let busy = Arc::new(AtomicUsize::new(0));
    let t = start(&clock, &busy, None);
    for _ in 0..60 {
        clock.advance(Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!t.done.is_finished());
    assert!(alive(t.pid));
    // End it (as Stop would): no `no_output`.
    kill_term(t.pid);
    let out = t.done.join().unwrap();
    assert_eq!(out.no_output, None);
}

fn kill_term(pid: i32) {
    let _ = std::process::Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .status();
}
