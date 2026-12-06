//! Trigger a tempo (spec bot §8, opzione A): cron a 5 campi, **un solo timer** armato sulla
//! prossima scadenza di tutti i bot, nessun polling. All'avvio, al risveglio e a ogni scatto si
//! ricalcola; una scadenza persa (app chiusa, Mac a dormire) parte **una volta**, non una per
//! ogni scadenza saltata.
//!
//! Il calcolo è puro e prende l'ora da fuori (`due`), così i test usano un orologio finto.

use chrono::{DateTime, Datelike, Duration as CDuration, NaiveDate, TimeZone, Timelike, Utc};
use std::collections::BTreeSet;

/// Un'espressione cron a 5 campi: minuto, ora, giorno del mese, mese, giorno della settimana
/// (0 o 7 = domenica). Ammessi `*`, liste `a,b`, intervalli `a-b`, passi `*/n` e `a-b/n`.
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
                    .map_err(|_| format!("passo non valido nel campo {name}"))?;
                if s == 0 {
                    return Err(format!("passo zero nel campo {name}"));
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
                .map_err(|_| format!("valore non valido nel campo {name}"))?;
            let b: u32 = b
                .parse()
                .map_err(|_| format!("valore non valido nel campo {name}"))?;
            (a, b)
        } else {
            let a: u32 = range
                .parse()
                .map_err(|_| format!("valore non valido nel campo {name}"))?;
            (a, if part.contains('/') { max } else { a })
        };
        if a < min || b > max || a > b {
            return Err(format!("{name}: valori fuori da {min}–{max}"));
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
            return Err("servono 5 campi: minuto ora giorno mese giorno-della-settimana".into());
        }
        let (minutes, _) = field(parts[0], 0, 59, "minuto")?;
        let (hours, _) = field(parts[1], 0, 23, "ora")?;
        let (days, any_day) = field(parts[2], 1, 31, "giorno")?;
        let (months, _) = field(parts[3], 1, 12, "mese")?;
        let (mut weekdays, any_weekday) = field(parts[4], 0, 7, "giorno della settimana")?;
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

    /// Il giorno va bene? Come cron: con giorno del mese **e** della settimana ristretti basta uno.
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

    /// La prima scadenza **dopo** `after`, nel fuso `tz`. Un'ora che non esiste (passaggio
    /// all'ora legale) si salta; un'ora doppia vale la prima volta. Al massimo 5 anni avanti.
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

/// Una pianificazione da controllare: bot, orario, ultima volta che è partita (o da quando la si
/// conosce, se non è mai partita).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub bot_id: String,
    pub schedule_id: String,
    pub cron: String,
    pub since: DateTime<Utc>,
}

/// Le pianificazioni scadute a `now` (al più una per orario, anche se ne ha perse dieci) e la
/// prossima scadenza fra tutte (per armare l'unico timer).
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

/// Quanto dorme al massimo il timer: il tempo di un Mac che dorme non conta nell'attesa, quindi
/// dopo un risveglio la scadenza persa parte entro questo ritardo (o subito, se la finestra
/// torna in primo piano).
pub const MAX_SLEEP: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// Da ora alla prossima scadenza, con il tetto di [`MAX_SLEEP`].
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

/// Un'ora di un giorno, per i test: `at(2026, 12, 7, 9, 0)` in UTC.
pub fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, mo, d, h, mi, 0)
        .single()
        .unwrap_or_else(Utc::now)
}

/// Il giorno locale di una data (per il budget giornaliero), come `AAAA-MM-GG`.
pub fn local_day(t: DateTime<Utc>) -> String {
    t.with_timezone(&chrono::Local)
        .format("%Y-%m-%d")
        .to_string()
}

/// Mezzanotte di oggi più `d` giorni, in UTC (per i test).
pub fn days(d: i64) -> CDuration {
    CDuration::days(d)
}
