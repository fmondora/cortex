//! T21a: the work that runs once at launch (the search index's first pass, the first «To triage»
//! pass) waits for the first screen, then runs one thing at a time. The frontend says when the first
//! screen is up (`first_screen`); without that signal (an old frontend, a hidden error) the work
//! starts anyway after [`FIRST_SCREEN_WAIT`]. Never before [`AFTER_WINDOW`] from the window's creation.
//! The index goes first; triage when the index has had its first pass, at most [`TRIAGE_BY`] after
//! launch. What they do is unchanged.

use serde::Serialize;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// Nothing starts before this, counted from the window's creation.
pub const AFTER_WINDOW: Duration = Duration::from_secs(2);
/// The longest wait for the frontend's «first screen».
pub const FIRST_SCREEN_WAIT: Duration = Duration::from_secs(10);
/// Triage starts at the latest this long after launch (if the first screen came by then).
pub const TRIAGE_BY: Duration = Duration::from_secs(8);

/// When each thing happened, in ms from launch (for the perf smoke).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchStamps {
    pub window_ms: Option<f64>,
    pub first_screen_ms: Option<f64>,
    pub index_start_ms: Option<f64>,
    pub index_first_pass_ms: Option<f64>,
    pub triage_start_ms: Option<f64>,
    pub triage_end_ms: Option<f64>,
}

pub struct Launch {
    started: Instant,
    window: Mutex<Option<Instant>>,
    first_screen: Mutex<Option<Instant>>,
    signal: Condvar,
    stamps: Mutex<LaunchStamps>,
}

/// When the index may start: after the first screen and at least [`AFTER_WINDOW`] after the window.
/// Times from launch. `first_screen: None`: the signal never came (the wait ran out).
pub fn index_start(window: Duration, first_screen: Option<Duration>) -> Duration {
    let screen = first_screen.unwrap_or(window + FIRST_SCREEN_WAIT);
    screen.max(window + AFTER_WINDOW)
}

/// How long triage waits for the index's first pass, from `now` (from launch): until [`TRIAGE_BY`],
/// never negative.
pub fn triage_wait(now: Duration) -> Duration {
    TRIAGE_BY.saturating_sub(now)
}

impl Default for Launch {
    fn default() -> Self {
        Self::new()
    }
}

impl Launch {
    pub fn new() -> Self {
        Launch {
            started: Instant::now(),
            window: Mutex::new(None),
            first_screen: Mutex::new(None),
            signal: Condvar::new(),
            stamps: Mutex::new(LaunchStamps::default()),
        }
    }

    fn ms(&self, at: Instant) -> f64 {
        at.duration_since(self.started).as_secs_f64() * 1000.0
    }

    fn stamp(&self, f: impl FnOnce(&mut LaunchStamps, f64)) {
        let now = self.ms(Instant::now());
        let mut g = self.stamps.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut g, now);
    }

    pub fn stamps(&self) -> LaunchStamps {
        *self.stamps.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The main window was created.
    pub fn window_created(&self) {
        let now = Instant::now();
        let mut w = self.window.lock().unwrap_or_else(|e| e.into_inner());
        if w.is_none() {
            *w = Some(now);
            self.stamps
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .window_ms = Some(self.ms(now));
        }
    }

    /// The frontend drew its first screen (only the first call counts).
    pub fn first_screen(&self) {
        let now = Instant::now();
        let mut g = self.first_screen.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_some() {
            return;
        }
        *g = Some(now);
        self.stamps
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .first_screen_ms = Some(self.ms(now));
        self.signal.notify_all();
    }

    /// Blocks until the index may start (see [`index_start`]).
    fn wait_for_index_start(&self) {
        let window = self
            .window
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .unwrap_or(self.started)
            .duration_since(self.started);
        let give_up = self.started + window + FIRST_SCREEN_WAIT;
        let mut g = self.first_screen.lock().unwrap_or_else(|e| e.into_inner());
        while g.is_none() {
            let now = Instant::now();
            if now >= give_up {
                break;
            }
            g = self
                .signal
                .wait_timeout(g, give_up - now)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        let screen = g.map(|t| t.duration_since(self.started));
        drop(g);
        let at = self.started + index_start(window, screen);
        let now = Instant::now();
        if at > now {
            std::thread::sleep(at - now);
        }
    }

    /// Runs the launch work on its own thread: the index (`start` it, then `first_pass` waits for its
    /// first pass up to a timeout and says whether it came), then triage. Either may be absent.
    pub fn run(self: &std::sync::Arc<Self>, index: Option<IndexWork>, triage: Option<Work>) {
        let me = std::sync::Arc::clone(self);
        let _ = std::thread::Builder::new()
            .name("launch-work".into())
            .spawn(move || {
                me.wait_for_index_start();
                if let Some(ix) = index {
                    me.stamp(|s, t| s.index_start_ms = Some(t));
                    (ix.start)();
                    if (ix.first_pass)(triage_wait(me.started.elapsed())) {
                        me.stamp(|s, t| s.index_first_pass_ms = Some(t));
                    }
                }
                if let Some(triage) = triage {
                    me.stamp(|s, t| s.triage_start_ms = Some(t));
                    triage();
                    me.stamp(|s, t| s.triage_end_ms = Some(t));
                }
            });
    }
}

pub type Work = Box<dyn FnOnce() + Send>;

/// The index's part of the launch work.
pub struct IndexWork {
    pub start: Work,
    pub first_pass: Box<dyn FnOnce(Duration) -> bool + Send>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    const S: fn(u64) -> Duration = Duration::from_millis;

    /// T21a: the index never starts before the first screen, nor before 2 s after the window.
    #[test]
    fn the_index_waits_for_the_first_screen_and_two_seconds() {
        assert_eq!(index_start(S(100), Some(S(400))), S(2100));
        assert_eq!(index_start(S(100), Some(S(3000))), S(3000));
        // No signal: the wait runs out.
        assert_eq!(index_start(S(100), None), S(100) + FIRST_SCREEN_WAIT);
        assert_eq!(triage_wait(S(3000)), S(5000));
        assert_eq!(triage_wait(S(9000)), Duration::ZERO);
    }

    /// T21a: the order at run time: nothing before the first screen, index first, triage after its
    /// first pass.
    #[test]
    fn index_then_triage_after_the_first_screen() {
        let l = Arc::new(Launch::new());
        l.window_created();
        let order = Arc::new(Mutex::new(Vec::<&'static str>::new()));
        let (o1, o2, o3) = (Arc::clone(&order), Arc::clone(&order), Arc::clone(&order));
        l.run(
            Some(IndexWork {
                start: Box::new(move || o1.lock().unwrap().push("index")),
                first_pass: Box::new(move |_left| {
                    o2.lock().unwrap().push("first pass");
                    true
                }),
            }),
            Some(Box::new(move || o3.lock().unwrap().push("triage"))),
        );
        std::thread::sleep(S(300));
        assert!(
            order.lock().unwrap().is_empty(),
            "nothing before the first screen"
        );
        l.first_screen();
        let deadline = Instant::now() + S(5000);
        while order.lock().unwrap().len() < 3 && Instant::now() < deadline {
            std::thread::sleep(S(20));
        }
        assert_eq!(
            *order.lock().unwrap(),
            vec!["index", "first pass", "triage"]
        );
        let s = l.stamps();
        let screen = s.first_screen_ms.unwrap();
        assert!(s.index_start_ms.unwrap() >= screen);
        assert!(s.index_start_ms.unwrap() >= s.window_ms.unwrap() + 2000.0 - 1.0);
        assert!(s.triage_start_ms.unwrap() >= s.index_first_pass_ms.unwrap());
    }
}
