//! T31b (I31): the bot watchdog. A bot turn (a background run or a turn in the bot's own chat) with
//! no activity for N minutes is stopped: the engine may be waiting for an answer nobody can give
//! (a headless turn that cannot ask) or be stuck. Activity is a line from the engine (stdout or
//! stderr) or a `cortex_*` call in flight on the turn's server (e.g. `cortex_run_check`, which may
//! take minutes): while a call is in flight the turn is busy, not silent. The 30-minute
//! `turn_timeout` stays as the outer limit.
//!
//! Time comes from an injectable **monotonic** clock ([`MonoClock`]): tests advance it by hand and
//! never sleep for minutes.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Time elapsed since an arbitrary origin; only differences are used.
pub type MonoClock = Arc<dyn Fn() -> Duration + Send + Sync>;

/// The global default (Settings › Bots), in minutes, when `settings.json` has no key.
pub const DEFAULT_NO_OUTPUT_MINUTES: u32 = 5;
/// The largest value accepted (one day); `0` turns the watchdog off.
pub const MAX_NO_OUTPUT_MINUTES: u32 = 24 * 60;
/// How often a turn reader with no line to read looks at the clock (real time).
pub const DEFAULT_POLL: Duration = Duration::from_secs(1);

/// The real monotonic clock.
pub fn system_clock() -> MonoClock {
    let origin = Instant::now();
    Arc::new(move || origin.elapsed())
}

/// A clock the tests move by hand (milliseconds since its start).
#[derive(Clone, Default)]
pub struct ManualClock(Arc<AtomicU64>);

impl ManualClock {
    pub fn advance(&self, d: Duration) {
        self.0.fetch_add(d.as_millis() as u64, Ordering::SeqCst);
    }

    pub fn now(&self) -> Duration {
        Duration::from_millis(self.0.load(Ordering::SeqCst))
    }

    pub fn clock(&self) -> MonoClock {
        let me = self.clone();
        Arc::new(move || me.now())
    }
}

/// The minutes that apply to a bot: its own `noOutputMinutes`, else the global default. `None`:
/// the watchdog is off (`0`).
pub fn minutes_for(bot: Option<u32>, default: u32) -> Option<u32> {
    let m = bot.unwrap_or(default).min(MAX_NO_OUTPUT_MINUTES);
    (m > 0).then_some(m)
}

/// One turn's watchdog.
pub struct Watchdog {
    minutes: u32,
    limit: Duration,
    clock: MonoClock,
    busy: Arc<AtomicUsize>,
    last: Duration,
    /// How long the reader waits for a line before looking at the clock again.
    pub poll: Duration,
}

impl Watchdog {
    /// `busy`: the number of `cortex_*` calls in flight on the turn's server.
    pub fn new(minutes: u32, clock: MonoClock, busy: Arc<AtomicUsize>, poll: Duration) -> Self {
        let last = clock();
        Watchdog {
            minutes,
            limit: Duration::from_secs(u64::from(minutes) * 60),
            clock,
            busy,
            last,
            poll,
        }
    }

    pub fn minutes(&self) -> u32 {
        self.minutes
    }

    /// A line arrived.
    pub fn activity(&mut self) {
        self.last = (self.clock)();
    }

    /// No activity for the limit (a call in flight counts as activity until it ends).
    pub fn expired(&mut self) -> bool {
        let now = (self.clock)();
        if self.busy.load(Ordering::SeqCst) > 0 {
            self.last = now;
            return false;
        }
        now.saturating_sub(self.last) >= self.limit
    }

    /// The Attention's title.
    pub fn title(&self) -> String {
        format!("No output for {} min: turn stopped", self.minutes)
    }
}

/// A bot chat's turn (read by the chat store): the watchdog and what to do when it fires (the
/// Attention), called once with the minutes.
pub struct ChatWatchdog {
    pub dog: Watchdog,
    pub fired: Arc<dyn Fn(u32) + Send + Sync>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_bot_value_beats_the_default_and_zero_is_off() {
        assert_eq!(minutes_for(None, 5), Some(5));
        assert_eq!(minutes_for(Some(2), 5), Some(2));
        assert_eq!(minutes_for(Some(0), 5), None);
        assert_eq!(minutes_for(None, 0), None);
        assert_eq!(minutes_for(Some(99_999), 5), Some(MAX_NO_OUTPUT_MINUTES));
    }

    #[test]
    fn expires_after_the_limit_unless_busy() {
        let c = ManualClock::default();
        let busy = Arc::new(AtomicUsize::new(0));
        let mut w = Watchdog::new(1, c.clock(), Arc::clone(&busy), DEFAULT_POLL);
        c.advance(Duration::from_secs(59));
        assert!(!w.expired());
        w.activity();
        c.advance(Duration::from_secs(59));
        assert!(!w.expired());
        busy.store(1, Ordering::SeqCst);
        c.advance(Duration::from_secs(600));
        assert!(!w.expired());
        busy.store(0, Ordering::SeqCst);
        c.advance(Duration::from_secs(59));
        assert!(!w.expired());
        c.advance(Duration::from_secs(1));
        assert!(w.expired());
        assert_eq!(w.title(), "No output for 1 min: turn stopped");
    }
}
