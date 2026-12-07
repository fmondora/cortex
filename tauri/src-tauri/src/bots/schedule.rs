//! Timed triggers (bot spec §8, option A): 5-field cron, **a single timer** armed on the next due time
//! of all bots, no polling. At startup, at wake-up and at every tick it is recomputed; a missed due
//! time (app closed, Mac asleep) fires **once**, not once per skipped due time.
//!
//! The computation is pure and takes the time from outside (`due`), so the tests use a fake clock.

use chrono::{DateTime, Datelike, Duration as CDuration, NaiveDate, TimeZone, Timelike, Utc};
use std::collections::BTreeSet;

/// A 5-field cron expression: minute, hour, day of month, month, day of week (0 or 7 = Sunday).
/// Allowed: `*`, lists `a,b`, ranges `a-b`, steps `*/n` and `a-b/n`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cron {
    minutes: BTreeSet<u32>,
    hours: BTreeSet<u32>,
    days: BTreeSet<u32>,
    months: BTreeSet<u32>,
    weekdays: BTreeSet<u32>,
    any_day: bool,
    any_weekday: bool,
}

fn field(text: &str, min: u32, max: u32, name: &str) -> Result<(BTreeSet<u32>, bool), String> {
    let mut out = BTreeSet::new();
    let any = text == "*";
    for part in text.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((r, s)) => {
                let s: u32 = s
                    .parse()
                    .map_err(|_| format!("invalid step in the {name} field"))?;
                if s == 0 {
                    return Err(format!("zero step in the {name} field"));
                }
                (r, s)
            }
            None => (part, 1),
        };
        let (a, b) = if range == "*" {
            (min, max)
        } else if let Some((a, b)) = range.split_once('-') {
            let a: u32 = a
                .parse()
                .map_err(|_| format!("invalid value in the {name} field"))?;
            let b: u32 = b
                .parse()
                .map_err(|_| format!("invalid value in the {name} field"))?;
            (a, b)
        } else {
            let a: u32 = range
                .parse()
                .map_err(|_| format!("invalid value in the {name} field"))?;
            (a, if part.contains('/') { max } else { a })
        };
        if a < min || b > max || a > b {
            return Err(format!("{name}: values outside {min}–{max}"));
        }
        let mut v = a;
        while v <= b {
            out.insert(v);
            v += step;
        }
    }
    Ok((out, any))
}

impl Cron {
    pub fn parse(expr: &str) -> Result<Cron, String> {
        let parts: Vec<&str> = expr.split_whitespace().collect();
        if parts.len() != 5 {
            return Err("5 fields are needed: minute hour day month day-of-week".into());
        }
        let (minutes, _) = field(parts[0], 0, 59, "minute")?;
        let (hours, _) = field(parts[1], 0, 23, "hour")?;
        let (days, any_day) = field(parts[2], 1, 31, "day")?;
        let (months, _) = field(parts[3], 1, 12, "month")?;
        let (mut weekdays, any_weekday) = field(parts[4], 0, 7, "day of week")?;
        if weekdays.remove(&7) {
            weekdays.insert(0);
        }
        Ok(Cron {
            minutes,
            hours,
            days,
            months,
            weekdays,
            any_day,
            any_weekday,
        })
    }

    /// Is the day fine? Like cron: with both day of month **and** day of week restricted, one is enough.
    fn day_matches(&self, d: NaiveDate) -> bool {
        if !self.months.contains(&d.month()) {
            return false;
        }
        let dom = self.days.contains(&d.day());
        let dow = self.weekdays.contains(&d.weekday().num_days_from_sunday());
        match (self.any_day, self.any_weekday) {
            (true, true) => true,
            (true, false) => dow,
            (false, true) => dom,
            (false, false) => dom || dow,
        }
    }

    /// The first due time **after** `after`, in time zone `tz`. An hour that does not exist (switch to
    /// daylight saving time) is skipped; a doubled hour counts the first time. At most 5 years ahead.
    pub fn next_after<Tz: TimeZone>(&self, after: DateTime<Utc>, tz: &Tz) -> Option<DateTime<Utc>> {
        let local = after.with_timezone(tz).naive_local();
        let mut day = local.date();
        let start_min = local.hour() * 60 + local.minute();
        for i in 0..(366 * 5) {
            if self.day_matches(day) {
                for &h in &self.hours {
                    for &m in &self.minutes {
                        if i == 0 && h * 60 + m <= start_min {
                            continue;
                        }
                        let naive = day.and_hms_opt(h, m, 0)?;
                        if let Some(t) = tz.from_local_datetime(&naive).earliest() {
                            let t = t.with_timezone(&Utc);
                            if t > after {
                                return Some(t);
                            }
                        }
                    }
                }
            }
            day = day.succ_opt()?;
        }
        None
    }
}

/// A schedule to check: bot, schedule, last time it fired (or since when it is known, if it never
/// fired).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub bot_id: String,
    pub schedule_id: String,
    pub cron: String,
    pub since: DateTime<Utc>,
}

/// The schedules due at `now` (at most one per schedule, even if it missed ten) and the next due time
/// among all (to arm the single timer).
pub fn due<Tz: TimeZone>(
    slots: &[Slot],
    now: DateTime<Utc>,
    tz: &Tz,
) -> (Vec<Slot>, Option<DateTime<Utc>>) {
    let mut fire = vec![];
    let mut next: Option<DateTime<Utc>> = None;
    for s in slots {
        let Ok(cron) = Cron::parse(&s.cron) else {
            continue;
        };
        let Some(t) = cron.next_after(s.since, tz) else {
            continue;
        };
        let upcoming = if t <= now {
            fire.push(s.clone());
            cron.next_after(now, tz)
        } else {
            Some(t)
        };
        if let Some(u) = upcoming {
            next = Some(next.map_or(u, |n| n.min(u)));
        }
    }
    (fire, next)
}

/// The longest the timer sleeps: the time of a sleeping Mac does not count in the wait, so after a
/// wake-up the missed due time fires within this delay (or at once, if the window comes back to the
/// front).
pub const MAX_SLEEP: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// From now to the next due time, capped at [`MAX_SLEEP`].
pub fn sleep_for(now: DateTime<Utc>, next: Option<DateTime<Utc>>) -> std::time::Duration {
    match next {
        Some(n) if n > now => (n - now)
            .to_std()
            .unwrap_or(MAX_SLEEP)
            .min(MAX_SLEEP)
            .max(std::time::Duration::from_millis(50)),
        Some(_) => std::time::Duration::from_millis(50),
        None => MAX_SLEEP,
    }
}

/// T20c (I7): an injectable clock for the scheduler, used **only** by the `bot-schedule` smoke mode
/// (`CORTEX_FAKE_NOW`, `CORTEX_FAKE_STEP`) and by the tests: it starts at `start`, and the timer thread
/// wakes every `interval` of real time and moves it on by `step`. `jump` simulates a sleeping Mac
/// (time passes, the timer does not tick).
pub struct FakeClock {
    now: std::sync::Mutex<DateTime<Utc>>,
    pub step: CDuration,
    pub interval: std::time::Duration,
}

/// The real time between two ticks of a fake clock (short: the smoke must end in seconds).
pub const FAKE_INTERVAL: std::time::Duration = std::time::Duration::from_millis(200);

impl FakeClock {
    pub fn new(
        start: DateTime<Utc>,
        step: CDuration,
        interval: std::time::Duration,
    ) -> std::sync::Arc<Self> {
        std::sync::Arc::new(FakeClock {
            now: std::sync::Mutex::new(start),
            step,
            interval,
        })
    }

    pub fn now(&self) -> DateTime<Utc> {
        *self.now.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// One step forward (after every tick of the timer).
    pub fn advance(&self) {
        self.jump(self.step);
    }

    /// Time passes without ticks (a sleep of the Mac, the app closed).
    pub fn jump(&self, by: CDuration) {
        let mut g = self.now.lock().unwrap_or_else(|e| e.into_inner());
        *g += by;
    }

    /// The clock for [`super::runner::RunnerConfig`]: the runner and the scheduler read the same time.
    pub fn clock(self: &std::sync::Arc<Self>) -> super::runner::Clock {
        let me = std::sync::Arc::clone(self);
        std::sync::Arc::new(move || me.now())
    }
}

/// `CORTEX_FAKE_NOW` (RFC 3339) and `CORTEX_FAKE_STEP` (seconds per real tick, default 60, 1–86400):
/// the fake clock, or `None` if the start is missing or unreadable. Whether it is honored at all is
/// decided by the caller (only the `bot-schedule` smoke mode).
pub fn fake_clock_from(now: Option<&str>, step: Option<&str>) -> Option<std::sync::Arc<FakeClock>> {
    let start = DateTime::parse_from_rfc3339(now?.trim())
        .ok()?
        .with_timezone(&Utc);
    let step = match step.map(str::trim).filter(|s| !s.is_empty()) {
        None => 60,
        Some(s) => s.parse::<i64>().ok().filter(|s| (1..=86_400).contains(s))?,
    };
    Some(FakeClock::new(
        start,
        CDuration::seconds(step),
        FAKE_INTERVAL,
    ))
}

/// A time of a day, for the tests: `at(2026, 12, 7, 9, 0)` in UTC.
pub fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, mo, d, h, mi, 0)
        .single()
        .unwrap_or_else(Utc::now)
}

/// The local day of a date (for the daily budget), as `YYYY-MM-DD`.
pub fn local_day(t: DateTime<Utc>) -> String {
    t.with_timezone(&chrono::Local)
        .format("%Y-%m-%d")
        .to_string()
}

/// Midnight today plus `d` days, in UTC (for the tests).
pub fn days(d: i64) -> CDuration {
    CDuration::days(d)
}
