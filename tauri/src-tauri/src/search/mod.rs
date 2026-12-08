//! T18c: unified local search over the areas' knowledge (SQLite FTS5, `<data>/knowledge-index.sqlite`).
//!
//! - **What**: per area, notes and text files, the memories of the bots enabled in it, chat
//!   transcripts (user and assistant text) and Sessions (prompts and summary). See `sources.rs`. MCP
//!   servers (live sources), secrets, binary files and anything outside the area folders and the data
//!   folder's own sources are never indexed.
//! - **How**: one worker thread, off the UI thread. Changes are queued (`touch_*`: the area watcher,
//!   Cortex's own writes, chat and Session changes) and merged; each round compares stamps and reads
//!   only what changed. Progress is reported (`on_status`), a full build can be cancelled.
//! - **Rebuildable**: a new file — no existing format changes. A deleted file, an unreadable one or
//!   another schema version is built again from scratch.
//! - **Read-only data folder**: the index lives in memory and nothing is written; if the folder
//!   becomes read-only during the session, the index moves to memory.
//! - **Scope**: a query names the areas it may see; nothing else comes back. The `cortex_search`
//!   tool of T18d uses the same call with the caller's enabled areas.

pub mod db;
pub mod snippet;
pub mod sources;
pub mod tools;

use crate::chat::store::ProjectRef;
use crate::error::{CortexError, CortexResult};
use crate::files::scanner::ScanOptions;
use crate::files::{AreaFiles, DirectScan};
use crate::gate::WriteGate;
use db::{Db, NewItem, MARK_CLOSE, MARK_OPEN};
use serde::{Deserialize, Serialize};
use sources::{Area, Candidate, Group, IndexHost};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};

/// The index file in the data folder (new, rebuildable).
pub const INDEX_FILE: &str = "knowledge-index.sqlite";
/// At most this many results per query.
pub const MAX_HITS: usize = 200;
/// Items written per transaction.
const BATCH: usize = 64;
/// Text written per transaction, at most.
const BATCH_BYTES: usize = 4 * 1024 * 1024;
/// Progress is reported at most this often.
const STATUS_EVERY: Duration = Duration::from_millis(250);

/// A source group, as the Knowledge column shows them (MCP servers are never indexed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SearchGroup {
    Notes,
    Memories,
    History,
}

impl SearchGroup {
    fn as_str(self) -> &'static str {
        match self {
            SearchGroup::Notes => "notes",
            SearchGroup::Memories => "memories",
            SearchGroup::History => "history",
        }
    }
    fn parse(s: &str) -> SearchGroup {
        match s {
            "memories" => SearchGroup::Memories,
            "history" => SearchGroup::History,
            _ => SearchGroup::Notes,
        }
    }
}

/// What a result opens as (the tab kinds of T18a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HitKind {
    Note,
    File,
    Memory,
    Chat,
    Session,
}

impl HitKind {
    fn parse(s: &str) -> HitKind {
        match s {
            "note" => HitKind::Note,
            "memory" => HitKind::Memory,
            "chat" => HitKind::Chat,
            "session" => HitKind::Session,
            _ => HitKind::File,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchQuery {
    pub query: String,
    /// The areas to look in (`None`: every area).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub areas: Option<Vec<String>>,
    /// The source groups to look in (`None`: all).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub groups: Option<Vec<SearchGroup>>,
    /// At most [`MAX_HITS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// A piece of a snippet; `match` pieces are the words found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnippetPart {
    pub text: String,
    #[serde(rename = "match")]
    pub is_match: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub area_id: String,
    pub group: SearchGroup,
    pub kind: HitKind,
    /// `file:<path>` for notes and files; otherwise the T18a reference (`memory:…`, `chat:…`,
    /// `session:…`).
    #[serde(rename = "ref")]
    pub item_ref: String,
    pub title: String,
    pub snippet: Vec<SnippetPart>,
    /// The 1-based line of the first match in the item's text (`None`: the match is in the title).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// The first word found, as written in the text (to put the cursor on it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub term: Option<String>,
    /// T21d: the snippet is already plain text cut on words (`snippet::plain`); the UI shows it as is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plain: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum IndexState {
    /// Not built yet in this session (it starts on its own, or at the first search).
    #[default]
    Waiting,
    Indexing,
    Ready,
    /// A build was stopped: what was indexed so far is searchable.
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct IndexStatus {
    pub state: IndexState,
    /// Items checked in the current round, and how many there are.
    pub done: u64,
    pub total: u64,
    /// Items in the index.
    pub items: u64,
    /// The data folder is read-only: the index is in memory, nothing is written.
    pub in_memory: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub hits: Vec<SearchHit>,
    /// More than the limit matched.
    pub truncated: bool,
    pub status: IndexStatus,
}

pub type StatusSink = Arc<dyn Fn(&IndexStatus) + Send + Sync>;

pub const READ_ONLY_MESSAGE: &str =
    "The data folder is read-only: the search index is kept in memory and nothing is written.";

/// What changed since the last round.
#[derive(Debug, Default)]
struct Pending {
    /// Every area, every source (and areas gone are dropped).
    all: bool,
    areas: BTreeSet<String>,
    rescan: BTreeSet<String>,
    paths: BTreeMap<String, BTreeSet<String>>,
    chats: BTreeSet<String>,
    sessions: BTreeSet<String>,
    memories: bool,
}

impl Pending {
    fn is_empty(&self) -> bool {
        !self.all
            && !self.memories
            && self.areas.is_empty()
            && self.rescan.is_empty()
            && self.paths.is_empty()
            && self.chats.is_empty()
            && self.sessions.is_empty()
    }
}

/// One unit of work of a round.
enum Step {
    /// Compare an area's group with these candidates; refs not among them are removed.
    Sync {
        area: String,
        grp: Group,
        cands: Vec<Candidate>,
    },
    /// Single paths: write the candidates, remove the gone ones (and what was under them).
    Paths {
        area: String,
        cands: Vec<Candidate>,
        gone: Vec<String>,
    },
}

impl Step {
    fn size(&self) -> u64 {
        match self {
            Step::Sync { cands, .. } => cands.len() as u64,
            Step::Paths { cands, gone, .. } => (cands.len() + gone.len()) as u64,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct IndexOptions {
    pub scan: ScanOptions,
    /// Absolute paths never indexed even inside an area (the data folder, the secret store's file).
    pub excluded: Vec<PathBuf>,
}

struct Inner {
    gate: Arc<WriteGate>,
    host: Arc<dyn IndexHost>,
    opts: IndexOptions,
    /// T21b: where an area's notes and files come from (the app: `FilesService`'s snapshots; by
    /// default a walk with `opts.scan`).
    files: RwLock<Arc<dyn AreaFiles>>,
    db: Mutex<Option<Db>>,
    pending: Mutex<Pending>,
    wake: Condvar,
    cancel: AtomicBool,
    stop: AtomicBool,
    started: AtomicBool,
    /// A full build was cancelled: the index misses items until [`KnowledgeIndex::resume`].
    incomplete: AtomicBool,
    /// A round is running (or queued work is waiting for the worker).
    busy: Mutex<bool>,
    idle: Condvar,
    status: Mutex<IndexStatus>,
    sink: Mutex<Option<StatusSink>>,
    last_sent: Mutex<Option<Instant>>,
}

/// The search index service. Cheap to clone.
#[derive(Clone)]
pub struct KnowledgeIndex {
    inner: Arc<Inner>,
}

fn up(s: &str) -> String {
    s.to_uppercase()
}

impl KnowledgeIndex {
    pub fn new(gate: Arc<WriteGate>, host: Arc<dyn IndexHost>, opts: IndexOptions) -> Self {
        KnowledgeIndex {
            inner: Arc::new(Inner {
                gate,
                host,
                files: RwLock::new(Arc::new(DirectScan(opts.scan.clone()))),
                opts,
                db: Mutex::new(None),
                pending: Mutex::new(Pending {
                    all: true,
                    ..Default::default()
                }),
                wake: Condvar::new(),
                cancel: AtomicBool::new(false),
                stop: AtomicBool::new(false),
                started: AtomicBool::new(false),
                incomplete: AtomicBool::new(false),
                busy: Mutex::new(false),
                idle: Condvar::new(),
                status: Mutex::new(IndexStatus::default()),
                sink: Mutex::new(None),
                last_sent: Mutex::new(None),
            }),
        }
    }

    /// T21b: read the areas' files from here (the app: `FilesService`, whose snapshots the watcher
    /// keeps current) instead of walking each area.
    pub fn set_area_files(&self, files: Arc<dyn AreaFiles>) {
        *self.inner.files.write().unwrap_or_else(|e| e.into_inner()) = files;
    }

    /// The area's notes and files as index candidates.
    fn file_candidates(&self, a: &Area) -> Option<Vec<Candidate>> {
        if a.missing {
            return None;
        }
        let files = Arc::clone(&self.inner.files.read().unwrap_or_else(|e| e.into_inner()));
        let entries = files.area_entries(&ProjectRef {
            id: a.id.clone(),
            root_path: a.root.to_string_lossy().into_owned(),
        })?;
        Some(sources::file_candidates(
            a,
            &entries,
            &self.inner.opts.excluded,
        ))
    }

    pub fn set_on_status(&self, sink: StatusSink) {
        if let Ok(mut g) = self.inner.sink.lock() {
            *g = Some(sink);
        }
    }

    /// Where the index file goes (or is): `<data>/knowledge-index.sqlite`.
    pub fn file_path(&self) -> PathBuf {
        self.inner.gate.path().join(INDEX_FILE)
    }

    /// Starts the worker (once). `delay`: a pause before the first round (the first paint goes first).
    pub fn start(&self, delay: Duration) {
        if self.inner.started.swap(true, Ordering::SeqCst) {
            return;
        }
        let me = self.clone();
        let _ = std::thread::Builder::new()
            .name("knowledge-index".into())
            .spawn(move || {
                if !delay.is_zero() {
                    std::thread::sleep(delay);
                }
                me.worker();
            });
    }

    pub fn started(&self) -> bool {
        self.inner.started.load(Ordering::SeqCst)
    }

    /// T18d: where the index reads from (`cortex_read` reads the same sources natively).
    pub fn host(&self) -> Arc<dyn IndexHost> {
        Arc::clone(&self.inner.host)
    }

    /// T18d: the paths never indexed, never read by `cortex_read` either.
    pub fn excluded(&self) -> &[PathBuf] {
        &self.inner.opts.excluded
    }

    /// Stops the worker (tests; the app keeps it for its whole life).
    pub fn shutdown(&self) {
        self.inner.stop.store(true, Ordering::SeqCst);
        self.inner.cancel.store(true, Ordering::SeqCst);
        self.inner.wake.notify_all();
    }

    fn worker(&self) {
        loop {
            {
                let mut p = self.inner.pending.lock().unwrap_or_else(|e| e.into_inner());
                while p.is_empty() && !self.inner.stop.load(Ordering::SeqCst) {
                    p = self.inner.wake.wait(p).unwrap_or_else(|e| e.into_inner());
                }
            }
            if self.inner.stop.load(Ordering::SeqCst) {
                return;
            }
            self.process_pending();
        }
    }

    fn queue(&self, f: impl FnOnce(&mut Pending)) {
        {
            let mut p = self.inner.pending.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut p);
        }
        self.inner.wake.notify_all();
    }

    /* ---------- What changed ---------- */

    /// Everything again (areas added or removed, a resume after a cancel).
    pub fn touch_all(&self) {
        self.queue(|p| p.all = true);
    }

    pub fn touch_area(&self, area: &str) {
        let a = up(area);
        self.queue(|p| {
            p.areas.insert(a);
        });
    }

    /// The area watcher (or a Cortex write): these relative paths changed; `rescan`: events were lost.
    pub fn touch_paths(&self, area: &str, paths: &[String], rescan: bool) {
        let a = up(area);
        self.queue(|p| {
            if rescan {
                p.rescan.insert(a);
            } else if !paths.is_empty() {
                p.paths.entry(a).or_default().extend(paths.iter().cloned());
            }
        });
    }

    pub fn touch_chats(&self, area: &str) {
        let a = up(area);
        self.queue(|p| {
            p.chats.insert(a);
        });
    }

    pub fn touch_sessions(&self, area: &str) {
        let a = up(area);
        self.queue(|p| {
            p.sessions.insert(a);
        });
    }

    /// Bot memories (a bot enabled or disabled, a memory written): only file stamps are compared.
    pub fn touch_memories(&self) {
        self.queue(|p| p.memories = true);
    }

    /// Stops the running build; what is indexed stays searchable. Queued changes are dropped until
    /// [`resume`](Self::resume) (or the next change).
    pub fn cancel(&self) -> IndexStatus {
        let running = self.status().state == IndexState::Indexing;
        {
            let mut p = self.inner.pending.lock().unwrap_or_else(|e| e.into_inner());
            *p = Pending::default();
        }
        if running {
            self.inner.cancel.store(true, Ordering::SeqCst);
        }
        self.status()
    }

    /// After a cancel: everything is checked again (only changed items are reread).
    pub fn resume(&self) -> IndexStatus {
        self.touch_all();
        self.status()
    }

    pub fn status(&self) -> IndexStatus {
        self.inner
            .status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default()
    }

    fn set_status(&self, f: impl FnOnce(&mut IndexStatus), force: bool) {
        let s = {
            let mut g = self.inner.status.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut g);
            g.clone()
        };
        let now = Instant::now();
        {
            let mut last = self
                .inner
                .last_sent
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !force && last.is_some_and(|t| now.duration_since(t) < STATUS_EVERY) {
                return;
            }
            *last = Some(now);
        }
        let sink = self.inner.sink.lock().ok().and_then(|g| g.clone());
        if let Some(sink) = sink {
            sink(&s);
        }
    }

    /// Waits until no work is queued or running (tests and smokes). `false` on timeout.
    pub fn wait_idle(&self, timeout: Duration) -> bool {
        let end = Instant::now() + timeout;
        loop {
            let queued = !self
                .inner
                .pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_empty();
            let busy = *self.inner.busy.lock().unwrap_or_else(|e| e.into_inner());
            if !queued && !busy {
                return true;
            }
            let now = Instant::now();
            if now >= end {
                return false;
            }
            let g = self.inner.busy.lock().unwrap_or_else(|e| e.into_inner());
            let _ = self
                .inner
                .idle
                .wait_timeout(g, (end - now).min(Duration::from_millis(20)));
        }
    }

    /* ---------- A round ---------- */

    /// Opens the index if needed: a file in a writable data folder, memory otherwise. `true` = it is
    /// empty and must be filled from scratch.
    fn ensure_db(&self) -> CortexResult<bool> {
        let gate = &self.inner.gate;
        let dir = gate.path();
        let want_file = dir.is_absolute() && dir.is_dir() && gate.check().is_ok();
        let mut g = self.inner.db.lock().unwrap_or_else(|e| e.into_inner());
        let reopen = match g.as_ref() {
            None => true,
            Some(d) if d.in_memory() => false,
            Some(d) => !want_file || d.file_gone(),
        };
        if !reopen {
            return Ok(false);
        }
        *g = None;
        let db = if want_file {
            match Db::open_file(&dir.join(INDEX_FILE)) {
                Ok((db, fresh)) => {
                    *g = Some(db);
                    drop(g);
                    self.set_status(
                        |s| {
                            s.in_memory = false;
                            s.message = None;
                        },
                        true,
                    );
                    return Ok(fresh);
                }
                // The file cannot be created: memory, with the reason.
                Err(_) => Db::open_memory()?,
            }
        } else {
            Db::open_memory()?
        };
        *g = Some(db);
        drop(g);
        self.set_status(
            |s| {
                s.in_memory = true;
                s.message = Some(READ_ONLY_MESSAGE.into());
            },
            true,
        );
        Ok(true)
    }

    fn with_db<T>(&self, f: impl FnOnce(&Db) -> CortexResult<T>) -> CortexResult<T> {
        let g = self.inner.db.lock().unwrap_or_else(|e| e.into_inner());
        match g.as_ref() {
            Some(db) => f(db),
            None => Err(CortexError::NotAvailable(
                "The search index is not ready yet.".into(),
            )),
        }
    }

    /// Runs the queued work now, in this thread (the worker's loop; tests call it directly).
    /// `false` if there was nothing to do.
    pub fn process_pending(&self) -> bool {
        *self.inner.busy.lock().unwrap_or_else(|e| e.into_inner()) = true;
        let did = self.round();
        *self.inner.busy.lock().unwrap_or_else(|e| e.into_inner()) = false;
        self.inner.idle.notify_all();
        did
    }

    fn round(&self) -> bool {
        let mut p = {
            let mut g = self.inner.pending.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *g)
        };
        if p.is_empty() {
            return false;
        }
        self.inner.cancel.store(false, Ordering::SeqCst);
        let full = p.all;
        match self.ensure_db() {
            Ok(true) => p.all = true,
            Ok(false) => {}
            Err(e) => {
                self.set_status(
                    |s| {
                        s.state = IndexState::Failed;
                        s.message = Some(e.message().to_string());
                    },
                    true,
                );
                return true;
            }
        }
        self.set_status(
            |s| {
                s.state = IndexState::Indexing;
                s.done = 0;
                s.total = 0;
            },
            true,
        );
        let full = full || p.all;
        let result = self.run(p);
        let items = self.with_db(|db| Ok(db.count())).unwrap_or(0);
        let cancelled = self.inner.cancel.swap(false, Ordering::SeqCst);
        if cancelled {
            self.inner.incomplete.store(true, Ordering::SeqCst);
        } else if full && result.is_ok() {
            self.inner.incomplete.store(false, Ordering::SeqCst);
        }
        let incomplete = self.inner.incomplete.load(Ordering::SeqCst);
        self.set_status(
            |s| {
                s.items = items;
                match &result {
                    Err(e) => {
                        s.state = IndexState::Failed;
                        s.message = Some(e.message().to_string());
                    }
                    Ok(()) if incomplete => s.state = IndexState::Cancelled,
                    Ok(()) => {
                        s.state = IndexState::Ready;
                        if !s.in_memory {
                            s.message = None;
                        }
                    }
                }
            },
            true,
        );
        true
    }

    fn plan(&self, p: Pending) -> CortexResult<Vec<Step>> {
        let host = &self.inner.host;
        let areas: Vec<Area> = host.areas();
        let by_id: HashMap<String, &Area> = areas.iter().map(|a| (a.id.clone(), a)).collect();
        let k = host.knowledge();
        let mut steps = vec![];
        if p.all {
            // Areas no longer in Cortex leave the index.
            let known: BTreeSet<&String> = by_id.keys().collect();
            let gone: Vec<String> = self
                .with_db(|db| db.areas())?
                .into_iter()
                .filter(|a| !known.contains(a))
                .collect();
            if !gone.is_empty() {
                self.with_db(|db| {
                    db.begin()?;
                    for a in &gone {
                        if let Err(e) = db.delete_area(a) {
                            db.rollback();
                            return Err(e);
                        }
                    }
                    db.commit()
                })?;
            }
        }
        for a in &areas {
            let id = &a.id;
            let full = p.all || p.areas.contains(id);
            if full || p.rescan.contains(id) {
                if let Some(cands) = self.file_candidates(a) {
                    steps.push(Step::Sync {
                        area: id.clone(),
                        grp: Group::Notes,
                        cands,
                    });
                }
            } else if let Some(paths) = p.paths.get(id) {
                let mut cands = vec![];
                let mut gone = vec![];
                let mut folder = false;
                for rel in paths {
                    match sources::file_candidate(a, rel, &self.inner.opts.excluded) {
                        sources::PathNow::File(c) => cands.push(c),
                        sources::PathNow::Gone => gone.push(sources::file_ref(rel)),
                        sources::PathNow::Folder => folder = true,
                    }
                }
                if folder {
                    // A folder appeared, moved or went: the area's notes are compared again.
                    if let Some(cands) = self.file_candidates(a) {
                        steps.push(Step::Sync {
                            area: id.clone(),
                            grp: Group::Notes,
                            cands,
                        });
                    }
                } else {
                    steps.push(Step::Paths {
                        area: id.clone(),
                        cands,
                        gone,
                    });
                }
            }
            if full || p.memories {
                steps.push(Step::Sync {
                    area: id.clone(),
                    grp: Group::Memories,
                    cands: sources::memory_candidates(k, id),
                });
            }
            if full || p.chats.contains(id) || p.sessions.contains(id) {
                // Chats and Sessions share the history group: both lists are compared together.
                let mut cands = sources::chat_candidates(k, id);
                cands.extend(sources::session_candidates(k, id));
                steps.push(Step::Sync {
                    area: id.clone(),
                    grp: Group::History,
                    cands,
                });
            }
        }
        Ok(steps)
    }

    fn run(&self, p: Pending) -> CortexResult<()> {
        let steps = self.plan(p)?;
        let total: u64 = steps.iter().map(Step::size).sum();
        self.set_status(|s| s.total = total, true);
        let mut batch = Batch::default();
        for step in steps {
            if self.cancelled() {
                break;
            }
            match step {
                Step::Sync { area, grp, cands } => {
                    let mut old = self.with_db(|db| db.stamps(&area, grp.as_str()))?;
                    for c in cands {
                        if self.cancelled() {
                            break;
                        }
                        let same = old.remove(&c.item_ref).is_some_and(|s| s == c.stamp);
                        if !same {
                            self.add(&mut batch, &area, c)?;
                        }
                        self.tick(&mut batch, 1)?;
                    }
                    if !self.cancelled() {
                        for r in old.into_keys() {
                            batch.deletes.push((area.clone(), r, false));
                        }
                    }
                }
                Step::Paths { area, cands, gone } => {
                    // T21b: only these items' stamps (an agent writing ten notes a second must not
                    // cost a read of the whole area's stamps per round).
                    for c in cands {
                        let old =
                            self.with_db(|db| db.stamp(&area, Group::Notes.as_str(), &c.item_ref))?;
                        if old.as_deref() != Some(c.stamp.as_str()) {
                            self.add(&mut batch, &area, c)?;
                        }
                        self.tick(&mut batch, 1)?;
                    }
                    let n = gone.len() as u64;
                    for r in gone {
                        batch.deletes.push((area.clone(), r, true));
                    }
                    self.tick(&mut batch, n)?;
                }
            }
        }
        self.flush(&mut batch)
    }

    fn cancelled(&self) -> bool {
        self.inner.cancel.load(Ordering::SeqCst) || self.inner.stop.load(Ordering::SeqCst)
    }

    /// Reads the candidate's text (outside the index lock) and queues the write.
    fn add(&self, batch: &mut Batch, area: &str, c: Candidate) -> CortexResult<()> {
        let body = sources::text_of(self.inner.host.knowledge(), area, &c);
        batch.bytes += body.as_ref().map_or(0, String::len);
        batch.items.push(NewItem {
            area: area.to_string(),
            item_ref: c.item_ref,
            grp: c.grp.as_str(),
            kind: c.kind,
            title: c.title,
            stamp: c.stamp,
            body,
        });
        Ok(())
    }

    fn tick(&self, batch: &mut Batch, n: u64) -> CortexResult<()> {
        if batch.items.len() + batch.deletes.len() >= BATCH || batch.bytes >= BATCH_BYTES {
            self.flush(batch)?;
        }
        self.set_status(|s| s.done += n, false);
        Ok(())
    }

    fn flush(&self, batch: &mut Batch) -> CortexResult<()> {
        if batch.items.is_empty() && batch.deletes.is_empty() {
            return Ok(());
        }
        let items = std::mem::take(&mut batch.items);
        let deletes = std::mem::take(&mut batch.deletes);
        batch.bytes = 0;
        self.with_db(|db| {
            db.begin()?;
            let r = (|| {
                for it in &items {
                    db.upsert(it)?;
                }
                for (area, r, prefix) in &deletes {
                    db.delete(area, r, *prefix)?;
                }
                Ok(())
            })();
            match r {
                Ok(()) => db.commit(),
                Err(e) => {
                    db.rollback();
                    Err(e)
                }
            }
        })?;
        let n = self.with_db(|db| Ok(db.count())).unwrap_or(0);
        self.set_status(|s| s.items = n, false);
        Ok(())
    }

    /* ---------- Queries ---------- */

    /// The best items for `q`, only in the areas it names (and only those the index knows).
    pub fn search(&self, q: &SearchQuery) -> CortexResult<SearchResults> {
        let status = self.status();
        let Some(expr) = db::fts_query(&q.query) else {
            return Ok(SearchResults {
                hits: vec![],
                truncated: false,
                status,
            });
        };
        let limit = q
            .limit
            .map(|l| l as usize)
            .unwrap_or(MAX_HITS)
            .clamp(1, MAX_HITS);
        let areas: Option<Vec<String>> =
            q.areas.as_ref().map(|a| a.iter().map(|s| up(s)).collect());
        let groups: Option<Vec<&str>> = q
            .groups
            .as_ref()
            .map(|g| g.iter().map(|g| g.as_str()).collect());
        let raw = {
            let g = self.inner.db.lock().unwrap_or_else(|e| e.into_inner());
            match g.as_ref() {
                Some(db) => db.search(&expr, areas.as_deref(), groups.as_deref(), limit + 1)?,
                None => vec![],
            }
        };
        let truncated = raw.len() > limit;
        Ok(SearchResults {
            hits: raw
                .into_iter()
                .take(limit)
                .map(|h| SearchHit {
                    area_id: h.area,
                    group: SearchGroup::parse(&h.grp),
                    kind: HitKind::parse(&h.kind),
                    title: hit_title(&h.kind, &h.item_ref, h.title),
                    item_ref: h.item_ref,
                    snippet: snippet_parts(&snippet::plain(&h.snippet)),
                    line: h.line,
                    term: h.term,
                    plain: true,
                })
                .collect(),
            truncated,
            status,
        })
    }
}

#[derive(Default)]
struct Batch {
    items: Vec<NewItem>,
    /// (area, ref, with what is under it)
    deletes: Vec<(String, String, bool)>,
    bytes: usize,
}

/// T21d (I15 B5): a hit's main line. A note or file indexed under its path (no title of its own) is
/// shown by its name, a note without its extension, as the Knowledge column does; the path is the
/// secondary text.
pub fn hit_title(kind: &str, item_ref: &str, title: String) -> String {
    let Some(path) = item_ref.strip_prefix("file:") else {
        return title;
    };
    if !title.trim().is_empty() && title != path {
        return title;
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    if kind == "note" {
        let lower = name.to_ascii_lowercase();
        for ext in [".md", ".markdown"] {
            if lower.ends_with(ext) && name.len() > ext.len() {
                return name[..name.len() - ext.len()].to_string();
            }
        }
    }
    name.to_string()
}

/// The snippet as pieces, the matches marked.
pub fn snippet_parts(s: &str) -> Vec<SnippetPart> {
    let mut out: Vec<SnippetPart> = vec![];
    let mut cur = String::new();
    let mut inside = false;
    let mut push = |text: &mut String, is_match: bool| {
        if !text.is_empty() {
            out.push(SnippetPart {
                text: std::mem::take(text),
                is_match,
            });
        }
    };
    for ch in s.chars() {
        if ch == MARK_OPEN || ch == MARK_CLOSE {
            push(&mut cur, inside);
            inside = ch == MARK_OPEN;
        } else {
            cur.push(if ch == '\n' || ch == '\r' || ch == '\t' {
                ' '
            } else {
                ch
            });
        }
    }
    push(&mut cur, inside);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_by_name_not_path() {
        assert_eq!(
            hit_title("note", "file:notes/Roadmap.md", "notes/Roadmap.md".into()),
            "Roadmap"
        );
        assert_eq!(
            hit_title("note", "file:notes/Roadmap.md", "The roadmap".into()),
            "The roadmap"
        );
        assert_eq!(
            hit_title("file", "file:src/main.rs", "src/main.rs".into()),
            "main.rs"
        );
        assert_eq!(hit_title("chat", "chat:X", "A chat".into()), "A chat");
    }

    #[test]
    fn parts() {
        let p = snippet_parts("a \u{1}Parser\u{2} b\nc");
        assert_eq!(
            p,
            vec![
                SnippetPart {
                    text: "a ".into(),
                    is_match: false
                },
                SnippetPart {
                    text: "Parser".into(),
                    is_match: true
                },
                SnippetPart {
                    text: " b c".into(),
                    is_match: false
                },
            ]
        );
    }
}
