//! T21b: `files-changed` coalesced per area. An agent writing ten notes a second used to cost one event
//! (and one tree reload, one triage thread) per write; now an area's events are merged (the union of
//! the paths, the moves in order, `rescan` if any had it) and delivered at most every [`EVERY`] per
//! area. The first event after a quiet time goes at once; the rest wait for the window to end
//! (trailing edge), so the last change is always delivered. One worker thread, started on demand and
//! gone after a quiet [`IDLE`].

use super::{ChangedSink, FilesChanged};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

/// At most one `files-changed` per area in this time.
pub const EVERY: Duration = Duration::from_millis(250);
/// The worker stops after this long with nothing to send (and starts again with the next event).
const IDLE: Duration = Duration::from_secs(2);

/// `b` folded into `a` (same area).
pub fn merge(a: &mut FilesChanged, b: FilesChanged) {
    let mut paths: BTreeSet<String> = std::mem::take(&mut a.paths).into_iter().collect();
    paths.extend(b.paths);
    a.paths = paths.into_iter().collect();
    for m in b.moved {
        if !a.moved.contains(&m) {
            a.moved.push(m);
        }
    }
    a.rescan |= b.rescan;
}

#[derive(Default)]
struct State {
    pending: HashMap<String, FilesChanged>,
    last: HashMap<String, Instant>,
    running: bool,
    /// Events delivered (for the tests and the smoke).
    sent: u64,
}

pub struct Coalescer {
    every: Duration,
    state: Mutex<State>,
    wake: Condvar,
    sink: Arc<Mutex<Option<ChangedSink>>>,
    me: Weak<Coalescer>,
}

impl Coalescer {
    pub fn new(every: Duration, sink: Arc<Mutex<Option<ChangedSink>>>) -> Arc<Self> {
        Arc::new_cyclic(|me| Coalescer {
            every,
            state: Mutex::new(State::default()),
            wake: Condvar::new(),
            sink,
            me: me.clone(),
        })
    }

    pub fn sent(&self) -> u64 {
        self.state.lock().map(|s| s.sent).unwrap_or(0)
    }

    pub fn push(&self, e: FilesChanged) {
        let start = {
            let mut g = self.state.lock().unwrap_or_else(|x| x.into_inner());
            match g.pending.get_mut(&e.project_id) {
                Some(p) => merge(p, e),
                None => {
                    g.pending.insert(e.project_id.clone(), e);
                }
            }
            !std::mem::replace(&mut g.running, true)
        };
        if start {
            let me = self.me.clone();
            let ok = std::thread::Builder::new()
                .name("files-changed".into())
                .spawn(move || {
                    if let Some(c) = me.upgrade() {
                        c.worker();
                    }
                })
                .is_ok();
            if !ok {
                if let Ok(mut g) = self.state.lock() {
                    g.running = false;
                }
            }
        } else {
            self.wake.notify_all();
        }
    }

    fn worker(&self) {
        let mut g = self.state.lock().unwrap_or_else(|x| x.into_inner());
        loop {
            let now = Instant::now();
            let due: Vec<String> = g
                .pending
                .keys()
                .filter(|k| {
                    g.last
                        .get(*k)
                        .is_none_or(|t| now.duration_since(*t) >= self.every)
                })
                .cloned()
                .collect();
            if !due.is_empty() {
                let events: Vec<FilesChanged> =
                    due.iter().filter_map(|k| g.pending.remove(k)).collect();
                for k in due {
                    g.last.insert(k, now);
                }
                g.sent += events.len() as u64;
                drop(g);
                let sink = self.sink.lock().ok().and_then(|s| s.clone());
                if let Some(sink) = sink {
                    for e in events {
                        sink(e);
                    }
                }
                g = self.state.lock().unwrap_or_else(|x| x.into_inner());
                continue;
            }
            if g.pending.is_empty() {
                let (next, _) = self
                    .wake
                    .wait_timeout(g, IDLE)
                    .unwrap_or_else(|x| x.into_inner());
                g = next;
                if g.pending.is_empty() {
                    g.running = false;
                    return;
                }
                continue;
            }
            let wait = g
                .pending
                .keys()
                .filter_map(|k| g.last.get(k))
                .map(|t| self.every.saturating_sub(now.duration_since(*t)))
                .min()
                .unwrap_or(Duration::ZERO);
            let (next, _) = self
                .wake
                .wait_timeout(g, wait)
                .unwrap_or_else(|x| x.into_inner());
            g = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::Moved;

    fn ev(area: &str, paths: &[&str]) -> FilesChanged {
        FilesChanged {
            project_id: area.into(),
            paths: paths.iter().map(|p| p.to_string()).collect(),
            moved: vec![],
            rescan: false,
        }
    }

    #[test]
    fn merge_unions_paths_and_keeps_moves_in_order() {
        let mut a = ev("A", &["x.md", "y.md"]);
        let mut b = ev("A", &["y.md", "z.md"]);
        b.moved.push(Moved {
            from: "x.md".into(),
            to: "z.md".into(),
        });
        b.rescan = true;
        merge(&mut a, b);
        assert_eq!(a.paths, ["x.md", "y.md", "z.md"]);
        assert_eq!(a.moved.len(), 1);
        assert!(a.rescan);
    }

    #[test]
    fn a_burst_is_delivered_at_most_every_window_with_every_path() {
        let got: Arc<Mutex<Vec<(Instant, FilesChanged)>>> = Arc::default();
        let g = Arc::clone(&got);
        let sink: Arc<Mutex<Option<ChangedSink>>> =
            Arc::new(Mutex::new(Some(Arc::new(move |e: FilesChanged| {
                g.lock().unwrap().push((Instant::now(), e))
            }))));
        let c = Coalescer::new(Duration::from_millis(100), sink);
        let t0 = Instant::now();
        for i in 0..40 {
            c.push(ev("A", &[&format!("n{i}.md")]));
            if i % 2 == 0 {
                c.push(ev("B", &[&format!("m{i}.md")]));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let pushed = t0.elapsed();
        std::thread::sleep(Duration::from_millis(300));
        let got = got.lock().unwrap();
        for area in ["A", "B"] {
            let mine: Vec<&(Instant, FilesChanged)> =
                got.iter().filter(|(_, e)| e.project_id == area).collect();
            let windows = (pushed.as_millis() / 100) as usize + 2;
            assert!(mine.len() <= windows, "{area}: {} events", mine.len());
            assert!(mine.len() >= 2, "{area}: coalesced, not held back");
            for w in mine.windows(2) {
                assert!(
                    w[1].0 - w[0].0 >= Duration::from_millis(95),
                    "{area}: too close"
                );
            }
            let all: BTreeSet<&String> = mine.iter().flat_map(|(_, e)| &e.paths).collect();
            assert_eq!(all.len(), if area == "A" { 40 } else { 20 });
        }
    }
}
