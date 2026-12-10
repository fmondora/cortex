//! The Files tab (T4): scan, tree, opening, notes, watcher, ⌘P.
//!
//! `FilesService` keeps per project the metadata of the last scan (cache for the next one), the
//! folder watcher and the files open in the WebView (identity and hash: needed to follow a note
//! renamed outside Cortex). All disk work runs off the UI thread (the commands call it from
//! `spawn_blocking`). Every write goes through `WriteGate`: when read-only no file is touched, not
//! even the project's.
//!
//! T21a: one scan per area at a time (a per-area lock; a caller that waited takes the result of the
//! scan that finished meanwhile instead of walking again), and the cache is shared, never taken: a
//! concurrent caller still finds it warm. The notes' titles and tags persist in `scan-cache.json`
//! ([`scan_cache`]) so the first scan after a launch reads only the notes that changed.
//!
//! T21b: the scan is an incremental [`snapshot`] per area. A full walk builds it once; then the
//! watcher's paths (and Cortex's own writes, at once) update it, and `scan_files` answers from it while
//! the watcher runs. The search index and triage read it through [`AreaFiles`] instead of walking the
//! folder themselves. `files-changed` is coalesced per area ([`coalesce`]) and the WebView asks for a
//! patch ([`FilesService::changes`]) instead of the whole tree.

pub mod coalesce;
pub mod doc;
pub mod encoding;
pub mod fuzzy;
pub mod parser;
pub mod scan_cache;
pub mod scanner;
pub mod snapshot;
pub mod tree;
pub mod watch;

use crate::chat::store::ProjectRef;
use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use doc::{FileContent, FileIdentity, TextFormat, WriteOutcome, WriteStatus};
use scanner::{FileEntry, FileKind, ScanOptions};
use serde::{Deserialize, Serialize};
pub use snapshot::FilesPatch;
use snapshot::Snapshot;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use tree::TreeNode;

/// A project's tree, as the WebView receives it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileTree {
    pub project_id: String,
    pub nodes: Vec<TreeNode>,
    pub files: usize,
    pub notes: usize,
    /// Beyond 20,000 files: the others do not show.
    pub truncated: bool,
    /// Beyond 5,000 notes: the others do not show.
    pub notes_truncated: bool,
    /// T21b: the snapshot's revision (the WebView asks `files_changes` for what changed after it).
    #[serde(default)]
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Moved {
    pub from: String,
    pub to: String,
}

/// `files-changed` event: paths touched outside (or inside) Cortex and open notes that moved.
/// `rescan`: events lost, reread everything.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilesChanged {
    pub project_id: String,
    pub paths: Vec<String>,
    pub moved: Vec<Moved>,
    pub rescan: bool,
}

/// The file now: is it there? what hash does it have?
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileStatus {
    pub exists: bool,
    pub hash: Option<String>,
}

pub type ChangedSink = Arc<dyn Fn(FilesChanged) + Send + Sync>;
/// `agentic-changed` (T6): the id of the place whose agentic map must be reread.
pub type AgenticSink = Arc<dyn Fn(String) + Send + Sync>;
/// T18c: Cortex wrote these relative paths of a place (saved, created, renamed: old and new path).
pub type WrittenSink = Arc<dyn Fn(&str, &[String]) + Send + Sync>;
/// T23a: every group of watcher changes of an area (after our own saves' echo is dropped), for the
/// pinned notes, which follow a move even when the note is not open.
pub type WatchSink = Arc<dyn Fn(&ProjectRef, &watch::Changes) + Send + Sync>;

/// T21b: an area's listed files (the scanner's rules), as the search index and triage read them.
pub trait AreaFiles: Send + Sync {
    /// Every listed file, in path order. `None`: the folder cannot be read.
    fn area_entries(&self, area: &ProjectRef) -> Option<Arc<Vec<FileEntry>>>;
    /// The listed files at these paths or under them (a folder's contents).
    fn area_entries_at(&self, area: &ProjectRef, paths: &[String]) -> Option<Vec<FileEntry>>;
}

/// A walk every time (the tests, and whoever has no `FilesService`).
pub struct DirectScan(pub ScanOptions);

impl AreaFiles for DirectScan {
    fn area_entries(&self, area: &ProjectRef) -> Option<Arc<Vec<FileEntry>>> {
        scanner::scan(Path::new(&area.root_path), &HashMap::new(), &self.0)
            .ok()
            .map(|r| Arc::new(r.entries))
    }

    fn area_entries_at(&self, area: &ProjectRef, paths: &[String]) -> Option<Vec<FileEntry>> {
        let all = self.area_entries(area)?;
        Some(
            all.iter()
                .filter(|e| {
                    paths
                        .iter()
                        .any(|p| e.path == *p || e.path.starts_with(&format!("{p}/")))
                })
                .cloned()
                .collect(),
        )
    }
}

/// Open files watched per project: the WebView shows at most two (pane and next to the chat); a few
/// extra entries cover quick switches.
const OPEN_LIMIT: usize = 8;

struct OpenDoc {
    identity: Option<FileIdentity>,
    hash: String,
    seq: u64,
}

/// T21a: what the scans of an area cost (counted for the perf smokes and the tests).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanStats {
    /// `scan` calls (the `scan_files` command, ⌘P on a cold area).
    pub calls: u64,
    /// Full walks of the folder (whoever asked: the tree, the index, triage, a `rescan`).
    pub walks: u64,
    /// The first walk of this launch, in ms (cold, unless `scan-cache.json` had the area).
    pub first_walk_ms: f64,
    pub last_walk_ms: f64,
    /// Notes whose title and tags came from `scan-cache.json` at the first walk.
    pub from_disk_cache: u64,
    /// T21b: batches of paths applied to the snapshot (watcher events, Cortex's own writes) that
    /// changed it.
    pub updates: u64,
    /// T21b: folders walked for a folder event (not a full walk).
    pub folder_walks: u64,
    /// T21b: `files_changes` answers, and of these how many said `full`.
    pub patches: u64,
    pub full_patches: u64,
    /// T21b: bytes of the `scan_files` and `files_changes` answers (only counted in the perf smokes).
    pub scan_bytes: u64,
    pub patch_bytes: u64,
}

struct ProjectFiles {
    root: PathBuf,
    snapshot: Option<Snapshot>,
    /// The tree of the snapshot's current revision.
    tree: Option<FileTree>,
    watcher: Option<watch::ProjectWatcher>,
    open: HashMap<String, OpenDoc>,
    /// One walk or snapshot update of this area at a time.
    scan_lock: Arc<Mutex<()>>,
    /// Walks finished (a caller that waited on `scan_lock` compares it with what it saw before).
    scans_done: u64,
    stats: ScanStats,
    /// Tests: the snapshot counts as current without a watcher ([`FilesService::follow_manually`]).
    manual: bool,
}

impl ProjectFiles {
    fn new(root: PathBuf) -> Self {
        ProjectFiles {
            root,
            snapshot: None,
            tree: None,
            watcher: None,
            open: HashMap::new(),
            scan_lock: Arc::new(Mutex::new(())),
            scans_done: 0,
            stats: ScanStats::default(),
            manual: false,
        }
    }

    /// The snapshot follows the disk by itself (the watcher runs, or a test applies the changes).
    fn live(&self) -> bool {
        (self.watcher.is_some() || self.manual) && self.snapshot.is_some()
    }

    fn tree_now(&mut self, id: &str) -> Option<FileTree> {
        if self.tree.is_none() {
            self.tree = self.snapshot.as_mut().map(|s| s.tree(id));
        }
        self.tree.clone()
    }
}

/// `scan-cache.json`, read once and kept in memory; written at most every [`DISK_CACHE_EVERY`] (with
/// one trailing write).
#[derive(Default)]
struct DiskCache {
    file: Option<scan_cache::ScanCacheFile>,
    last_write: Option<std::time::Instant>,
    /// A trailing write is waiting for [`DISK_CACHE_EVERY`] to pass.
    pending: bool,
    /// Areas whose notes changed since the last write.
    dirty: HashSet<String>,
}

/// The scan cache on disk is rewritten at most this often.
const DISK_CACHE_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

type Projects = Arc<Mutex<HashMap<String, ProjectFiles>>>;

pub struct FilesService {
    gate: Arc<WriteGate>,
    projects: Projects,
    sink: Arc<Mutex<Option<ChangedSink>>>,
    agentic_sink: Arc<Mutex<Option<AgenticSink>>>,
    written_sink: Mutex<Option<WrittenSink>>,
    watch_sink: Mutex<Option<WatchSink>>,
    options: ScanOptions,
    seq: std::sync::atomic::AtomicU64,
    /// In the tests the watcher can be turned off.
    watch_enabled: bool,
    disk_cache: Arc<Mutex<DiskCache>>,
    /// T21b: `files-changed`, at most every 250 ms per area.
    events: Arc<coalesce::Coalescer>,
    /// T21b: count the bytes of the answers (the perf smokes).
    count_bytes: AtomicBool,
    /// Notes Cortex itself saved, as they were on disk right after the save (area, path).
    own_writes: Mutex<HashMap<(String, String), OwnWrite>>,
    me: Weak<FilesService>,
}

/// How long the watcher's echo of one of our own saves is recognised as such.
const OWN_ECHO: std::time::Duration = std::time::Duration::from_secs(5);

/// A note as Cortex left it after saving it: when, and its size, mtime and inode.
struct OwnWrite {
    at: std::time::Instant,
    stamp: Option<DiskStamp>,
}

#[derive(PartialEq, Eq)]
struct DiskStamp {
    len: u64,
    modified: Option<std::time::SystemTime>,
    inode: u64,
}

impl DiskStamp {
    fn of(path: &Path) -> Option<DiskStamp> {
        let m = std::fs::metadata(path).ok()?;
        Some(DiskStamp {
            len: m.len(),
            modified: m.modified().ok(),
            inode: crate::platform::fs_safety::id_from_meta(&m, path, true)
                .ok()?
                .ino,
        })
    }
}

fn up(id: &str) -> String {
    id.to_uppercase()
}

fn json_len<T: Serialize>(v: &T) -> u64 {
    serde_json::to_vec(v).map(|b| b.len() as u64).unwrap_or(0)
}

impl FilesService {
    pub fn new(gate: Arc<WriteGate>) -> Arc<Self> {
        Self::with_options(gate, ScanOptions::default(), true)
    }

    pub fn with_options(
        gate: Arc<WriteGate>,
        options: ScanOptions,
        watch_enabled: bool,
    ) -> Arc<Self> {
        let sink: Arc<Mutex<Option<ChangedSink>>> = Arc::new(Mutex::new(None));
        Arc::new_cyclic(|me| FilesService {
            gate,
            projects: Arc::new(Mutex::new(HashMap::new())),
            events: coalesce::Coalescer::new(coalesce::EVERY, Arc::clone(&sink)),
            sink,
            agentic_sink: Arc::new(Mutex::new(None)),
            written_sink: Mutex::new(None),
            watch_sink: Mutex::new(None),
            options,
            seq: std::sync::atomic::AtomicU64::new(0),
            watch_enabled,
            disk_cache: Arc::new(Mutex::new(DiskCache::default())),
            count_bytes: AtomicBool::new(false),
            own_writes: Mutex::new(HashMap::new()),
            me: me.clone(),
        })
    }

    /// The perf smokes: count the bytes of the `scan_files` and `files_changes` answers.
    pub fn count_answer_bytes(&self, on: bool) {
        self.count_bytes.store(on, Ordering::SeqCst);
    }

    /// `files-changed` events delivered so far (all areas).
    pub fn events_sent(&self) -> u64 {
        self.events.sent()
    }

    pub fn set_on_changed(&self, sink: ChangedSink) {
        if let Ok(mut g) = self.sink.lock() {
            *g = Some(sink);
        }
    }

    pub fn set_on_agentic_changed(&self, sink: AgenticSink) {
        if let Ok(mut g) = self.agentic_sink.lock() {
            *g = Some(sink);
        }
    }

    pub fn set_on_written(&self, sink: WrittenSink) {
        if let Ok(mut g) = self.written_sink.lock() {
            *g = Some(sink);
        }
    }

    pub fn set_on_watch(&self, sink: WatchSink) {
        if let Ok(mut g) = self.watch_sink.lock() {
            *g = Some(sink);
        }
    }

    /// Cortex wrote these paths: the snapshot follows at once (the WebView may ask before the
    /// watcher's event comes), then the index and triage hear of them.
    fn written(&self, project: &ProjectRef, paths: &[String]) {
        self.update_paths(project, paths, false);
        let s = self.written_sink.lock().ok().and_then(|g| g.clone());
        if let Some(s) = s {
            s(&up(&project.id), paths);
        }
    }

    /// Starts the folder watcher if it is not there yet (the agentic map uses it without going
    /// through the file scan).
    pub fn ensure_watch(&self, project: &ProjectRef) {
        let needs = self.with_project(project, |p| self.watch_enabled && p.watcher.is_none());
        if needs {
            self.start_watch(project);
        }
    }

    fn with_project<T>(&self, project: &ProjectRef, f: impl FnOnce(&mut ProjectFiles) -> T) -> T {
        let mut g = self.projects.lock().unwrap_or_else(|e| e.into_inner());
        let root = PathBuf::from(&project.root_path);
        let entry = g
            .entry(up(&project.id))
            .or_insert_with(|| ProjectFiles::new(root.clone()));
        if entry.root != root {
            *entry = ProjectFiles::new(root);
        }
        f(entry)
    }

    /// The tree (`scan_files`). T21b: from the snapshot while the watcher keeps it current; otherwise
    /// a walk (with the previous one's titles). Starts the watcher the first time. T21a: one walk per
    /// area at a time; a caller that waited for one takes its result.
    pub fn scan(&self, project: &ProjectRef) -> CortexResult<FileTree> {
        let id = up(&project.id);
        let live = self.with_project(project, |p| {
            p.stats.calls += 1;
            if p.live() {
                p.tree_now(&id)
            } else {
                None
            }
        });
        let tree = match live {
            Some(t) => t,
            None => {
                self.walk_if_needed(project, false)?;
                self.with_project(project, |p| p.tree_now(&id))
                    .ok_or_else(|| CortexError::Io("The folder could not be read.".into()))?
            }
        };
        if self.count_bytes.load(Ordering::Relaxed) {
            let n = json_len(&tree);
            self.with_project(project, |p| p.stats.scan_bytes += n);
        }
        Ok(tree)
    }

    /// A full walk unless the snapshot is live (`force`: always; a `rescan`). A caller that waited for
    /// a walk takes it. Starts the watcher the first time.
    fn walk_if_needed(&self, project: &ProjectRef, force: bool) -> CortexResult<()> {
        let (lock, seen, live) = self.with_project(project, |p| {
            (Arc::clone(&p.scan_lock), p.scans_done, p.live())
        });
        if live && !force {
            return Ok(());
        }
        let walking = lock.lock().unwrap_or_else(|e| e.into_inner());
        // A walk finished while this caller waited: it started after the caller asked, or ran
        // alongside; either way it is as fresh as a new walk would be a moment later.
        let done = self.with_project(project, |p| p.scans_done > seen && p.snapshot.is_some());
        if !done {
            self.walk_locked(project)?;
        }
        drop(walking);
        let needs_watch = self.with_project(project, |p| self.watch_enabled && p.watcher.is_none());
        if needs_watch {
            self.start_watch(project);
        }
        Ok(())
    }

    /// The full walk; the caller holds the area's `scan_lock`.
    fn walk_locked(&self, project: &ProjectRef) -> CortexResult<()> {
        let root = PathBuf::from(&project.root_path);
        let (previous, from_disk) = {
            let old = self.with_project(project, |p| {
                p.snapshot.as_ref().map(Snapshot::previous_notes)
            });
            match old {
                Some(m) => (m, 0),
                None => {
                    let disk = self.disk_previous(project, &root);
                    let n = disk.len() as u64;
                    (disk, n)
                }
            }
        };
        let started = std::time::Instant::now();
        let result = scanner::scan(&root, &previous, &self.options)?;
        let walk_ms = started.elapsed().as_secs_f64() * 1000.0;
        let changed = notes_changed(&previous, &result.entries);
        self.with_project(project, |p| {
            let after = p.snapshot.as_ref().map(Snapshot::revision).unwrap_or(0);
            p.snapshot = Some(Snapshot::from_scan(result, after));
            p.tree = None;
            p.scans_done += 1;
            if p.stats.walks == 0 {
                p.stats.first_walk_ms = walk_ms;
                p.stats.from_disk_cache = from_disk;
            }
            p.stats.walks += 1;
            p.stats.last_walk_ms = walk_ms;
        });
        if changed {
            self.persist(project);
        }
        Ok(())
    }

    /// T21b: the paths as they are now, applied to the snapshot (if there is one). `rescan`: a full
    /// walk. Returns whether the snapshot changed.
    fn update_paths(&self, project: &ProjectRef, paths: &[String], rescan: bool) -> bool {
        let root = PathBuf::from(&project.root_path);
        let lock = self.with_project(project, |p| Arc::clone(&p.scan_lock));
        let _updating = lock.lock().unwrap_or_else(|e| e.into_inner());
        let (has, previous) = self.with_project(project, |p| match &p.snapshot {
            Some(s) => (
                true,
                if rescan {
                    HashMap::new()
                } else {
                    s.previous_for(paths)
                },
            ),
            None => (false, HashMap::new()),
        });
        if !has {
            return false;
        }
        if rescan {
            return self.walk_locked(project).is_ok();
        }
        let probes = snapshot::probe_all(&root, paths, &previous, &self.options);
        let folders = probes
            .iter()
            .filter(|p| matches!(p, snapshot::Probe::Folder { .. }))
            .count() as u64;
        let changed = self.with_project(project, |p| {
            let Some(s) = p.snapshot.as_mut() else {
                return vec![];
            };
            let log = s.apply(probes, &self.options);
            if !log.is_empty() {
                p.tree = None;
                p.stats.updates += 1;
            }
            p.stats.folder_walks += folders;
            log
        });
        if changed.iter().any(|p| scanner::is_markdown(p)) || folders > 0 {
            self.persist(project);
        }
        !changed.is_empty()
    }

    /// For the tests (the watcher off): the area's snapshot counts as current, the test applies the
    /// changes itself ([`FilesService::update_snapshot`]).
    pub fn follow_manually(&self, project: &ProjectRef) {
        self.with_project(project, |p| p.manual = true);
    }

    /// For the tests: apply a group of watcher changes to the snapshot as the watcher would.
    pub fn update_snapshot(&self, project: &ProjectRef, changes: &watch::Changes) -> bool {
        let paths: Vec<String> = changes.paths.iter().cloned().collect();
        self.update_paths(project, &paths, changes.rescan)
    }

    /// T21b: what changed in the area after `since` (`full` when the WebView must reload the tree).
    pub fn changes(&self, project: &ProjectRef, since: u64) -> FilesPatch {
        let id = up(&project.id);
        let count = self.count_bytes.load(Ordering::Relaxed);
        self.with_project(project, |p| {
            let patch = match (&p.snapshot, p.live()) {
                (Some(s), true) => s.changes_since(&id, since),
                (s, _) => FilesPatch {
                    project_id: id.clone(),
                    revision: s.as_ref().map(Snapshot::revision).unwrap_or(0),
                    full: true,
                    entries: vec![],
                    folders: vec![],
                    removed: vec![],
                    files: 0,
                    notes: 0,
                    truncated: false,
                    notes_truncated: false,
                },
            };
            p.stats.patches += 1;
            if patch.full {
                p.stats.full_patches += 1;
            }
            if count {
                p.stats.patch_bytes += json_len(&patch);
            }
            patch
        })
    }

    /// The area's entries: the live snapshot, or a walk.
    fn entries_of(&self, project: &ProjectRef) -> CortexResult<Arc<Vec<FileEntry>>> {
        let live = self.with_project(project, |p| p.live());
        if !live {
            // Not live (no watcher): a new walk, as before T21b.
            self.walk_if_needed(project, true)?;
        }
        // The list is built outside the lock (the watcher's updates do not wait for it).
        let parts = self.with_project(project, |p| {
            p.snapshot
                .as_ref()
                .map(|s| s.cached_entries().ok_or_else(|| s.parts()))
        });
        match parts {
            None => Err(CortexError::Io("The folder could not be read.".into())),
            Some(Ok(e)) => Ok(e),
            Some(Err((notes, others, revision))) => {
                let list = Arc::new(snapshot::merge(&notes, &others));
                self.with_project(project, |p| {
                    if let Some(s) = p.snapshot.as_mut() {
                        s.keep_entries(revision, &list);
                    }
                });
                Ok(list)
            }
        }
    }

    /// T21a: what the scans of an area cost so far.
    pub fn scan_stats(&self, project_id: &str) -> ScanStats {
        let g = self.projects.lock().unwrap_or_else(|e| e.into_inner());
        g.get(&up(project_id)).map(|p| p.stats).unwrap_or_default()
    }

    /// The area's notes from `scan-cache.json` (read once per launch), for the first walk.
    fn disk_previous(&self, project: &ProjectRef, root: &Path) -> HashMap<String, FileEntry> {
        let mut g = self.disk_cache.lock().unwrap_or_else(|e| e.into_inner());
        let file = g
            .file
            .get_or_insert_with(|| scan_cache::load(&self.gate.path()));
        file.areas
            .get(&up(&project.id))
            .map(|a| a.to_previous(root))
            .unwrap_or_default()
    }

    /// The area's notes go into `scan-cache.json`, off the caller's thread, only when writes are
    /// allowed and at most every [`DISK_CACHE_EVERY`]: changes within that time are written once the
    /// time is up (one trailing write that reads the snapshots then), or at exit
    /// ([`FilesService::flush_scan_cache`]). The cache is rebuildable: a lost write only costs reads at
    /// the next launch.
    fn persist(&self, project: &ProjectRef) {
        if self.gate.check().is_err() {
            return;
        }
        let wait = {
            let mut g = self.disk_cache.lock().unwrap_or_else(|e| e.into_inner());
            g.dirty.insert(up(&project.id));
            if g.pending {
                return;
            }
            g.pending = true;
            g.last_write
                .map(|t| DISK_CACHE_EVERY.saturating_sub(t.elapsed()))
                .unwrap_or_default()
        };
        let me = self.me.clone();
        let _ = std::thread::Builder::new()
            .name("scan-cache".into())
            .spawn(move || {
                if !wait.is_zero() {
                    std::thread::sleep(wait);
                }
                if let Some(s) = me.upgrade() {
                    s.write_scan_cache();
                }
            });
    }

    /// Writes the dirty areas' notes now.
    fn write_scan_cache(&self) {
        let dirty: Vec<String> = {
            let mut g = self.disk_cache.lock().unwrap_or_else(|e| e.into_inner());
            g.pending = false;
            g.dirty.drain().collect()
        };
        if dirty.is_empty() || self.gate.check().is_err() {
            return;
        }
        // Only the shared maps are taken under the lock; the cache is built outside it.
        let shared: Vec<(String, PathBuf, snapshot::Shared)> = {
            let g = self.projects.lock().unwrap_or_else(|e| e.into_inner());
            dirty
                .iter()
                .filter_map(|id| {
                    let p = g.get(id)?;
                    Some((
                        id.clone(),
                        p.root.clone(),
                        p.snapshot.as_ref()?.notes_shared(),
                    ))
                })
                .collect()
        };
        let areas: Vec<(String, scan_cache::AreaCache)> = shared
            .into_iter()
            .map(|(id, root, notes)| {
                let notes: Vec<FileEntry> = notes.values().cloned().collect();
                (id, scan_cache::AreaCache::from_entries(&root, &notes))
            })
            .collect();
        // The file is taken out while it is serialized and written: `persist` (called by the
        // watcher's updates) never waits for the disk.
        let taken = self
            .disk_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .file
            .take();
        let mut file = taken.unwrap_or_else(|| scan_cache::load(&self.gate.path()));
        for (id, a) in areas {
            file.areas.insert(id, a);
        }
        let saved = scan_cache::save(&self.gate.path(), &file).is_ok();
        let mut g = self.disk_cache.lock().unwrap_or_else(|e| e.into_inner());
        g.file = Some(file);
        if saved {
            g.last_write = Some(std::time::Instant::now());
        }
    }

    /// At exit: a change of the scan cache still waiting is written now.
    pub fn flush_scan_cache(&self) {
        self.write_scan_cache();
    }

    fn start_watch(&self, project: &ProjectRef) {
        let pid = up(&project.id);
        let root = PathBuf::from(&project.root_path);
        let me = self.me.clone();
        let target = ProjectRef {
            id: pid.clone(),
            root_path: project.root_path.clone(),
        };
        let Ok(w) = watch::watch(&root, move |changes| {
            if let Some(s) = me.upgrade() {
                s.on_watch(&target, changes);
            }
        }) else {
            return;
        };
        let mut g = self.projects.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pf) = g.get_mut(&pid) {
            if pf.root == root && pf.watcher.is_none() {
                pf.watcher = Some(w);
            }
        }
    }

    /// A group of watcher changes: the agentic map, the snapshot, the open notes that moved, then one
    /// coalesced `files-changed`.
    fn on_watch(&self, project: &ProjectRef, changes: watch::Changes) {
        if changes.agentic || changes.rescan {
            let s = self.agentic_sink.lock().ok().and_then(|g| g.clone());
            if let Some(s) = s {
                s(project.id.clone());
            }
        }
        let changes = self.without_own_echo(project, changes);
        if !changes.touches_tree() {
            return;
        }
        self.update_snapshot(project, &changes);
        let moved = follow_moves(
            &self.projects,
            &project.id,
            Path::new(&project.root_path),
            &changes,
        );
        let watched = self.watch_sink.lock().ok().and_then(|g| g.clone());
        if let Some(w) = watched {
            w(project, &changes);
        }
        self.events.push(FilesChanged {
            project_id: project.id.clone(),
            paths: changes.paths.into_iter().collect(),
            moved,
            rescan: changes.rescan,
        });
    }

    /// Our own save: the snapshot, the index and triage already know (see [`FilesService::written`]), and
    /// the WebView asks for the patch itself. Its echo from the watcher would only open the 250 ms
    /// window of `files-changed` and hold back a real change from outside that follows (T4: a note
    /// written outside right after an autosave). A path is dropped only while it is on disk exactly as
    /// we left it (size, mtime, inode); anything else is a change from outside and goes through.
    fn without_own_echo(
        &self,
        project: &ProjectRef,
        mut changes: watch::Changes,
    ) -> watch::Changes {
        if changes.rescan || changes.paths.is_empty() {
            return changes;
        }
        let mut own = self.own_writes.lock().unwrap_or_else(|e| e.into_inner());
        if own.is_empty() {
            return changes;
        }
        let now = std::time::Instant::now();
        own.retain(|_, w| now.duration_since(w.at) < OWN_ECHO);
        let id = up(&project.id);
        let root = Path::new(&project.root_path);
        let mut echoes = vec![];
        for path in &changes.paths {
            let key = (id.clone(), path.clone());
            let Some(w) = own.get(&key) else { continue };
            if w.stamp.is_some() && w.stamp == DiskStamp::of(&root.join(path)) {
                echoes.push(path.clone());
            } else {
                own.remove(&key);
            }
        }
        drop(own);
        for path in echoes {
            changes.paths.remove(&path);
            changes.arrived.remove(&path);
            changes.renamed.remove(&path);
        }
        changes
    }

    /// Remembers how a note we just saved is on disk (its watcher echo is then ours).
    fn remember_own_write(&self, project: &ProjectRef, rel: &str) {
        let stamp = DiskStamp::of(&Path::new(&project.root_path).join(rel));
        let now = std::time::Instant::now();
        let mut own = self.own_writes.lock().unwrap_or_else(|e| e.into_inner());
        own.retain(|_, w| now.duration_since(w.at) < OWN_ECHO);
        own.insert(
            (up(&project.id), rel.to_string()),
            OwnWrite { at: now, stamp },
        );
    }

    /// Stops watching (project removed).
    pub fn forget(&self, project_id: &str) {
        if let Ok(mut g) = self.projects.lock() {
            g.remove(&up(project_id));
        }
    }

    fn remember_open(
        &self,
        project: &ProjectRef,
        path: &str,
        identity: Option<FileIdentity>,
        hash: String,
    ) {
        let seq = self.seq.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.with_project(project, |p| {
            p.open.insert(
                path.to_string(),
                OpenDoc {
                    identity,
                    hash,
                    seq,
                },
            );
            while p.open.len() > OPEN_LIMIT {
                let oldest = p
                    .open
                    .iter()
                    .min_by_key(|(_, d)| d.seq)
                    .map(|(k, _)| k.clone());
                match oldest {
                    Some(k) => {
                        p.open.remove(&k);
                    }
                    None => break,
                }
            }
        });
    }

    pub fn read(&self, project: &ProjectRef, path: &str) -> CortexResult<FileContent> {
        let root = PathBuf::from(&project.root_path);
        let (content, identity) = doc::read(&root, path)?;
        // A symlink is not followed in renames (like Swift): no identity.
        let link = std::fs::symlink_metadata(root.join(&content.path))
            .is_ok_and(|m| m.file_type().is_symlink());
        self.remember_open(
            project,
            &content.path,
            if link { None } else { identity },
            content.hash.clone(),
        );
        Ok(content)
    }

    pub fn status(&self, project: &ProjectRef, path: &str) -> CortexResult<FileStatus> {
        let root = PathBuf::from(&project.root_path);
        let hash = doc::disk_hash(&root, path)?;
        Ok(FileStatus {
            exists: hash.is_some(),
            hash,
        })
    }

    pub fn write(
        &self,
        project: &ProjectRef,
        path: &str,
        text: &str,
        expected: Option<&str>,
        format: TextFormat,
    ) -> CortexResult<WriteOutcome> {
        self.gate.check()?;
        let root = PathBuf::from(&project.root_path);
        let rel = doc::clean_relative(path)?.to_string();
        if !scanner::is_markdown(&rel) {
            return Err(CortexError::NotAvailable(
                "In this version only notes (.md) can be edited.".into(),
            ));
        }
        let out = doc::write(&root, &rel, text, expected, format)?;
        if matches!(out.status, WriteStatus::Saved | WriteStatus::Unchanged) {
            if let Some(h) = out.hash.clone() {
                let target = doc::real_target(&root, &root.join(&rel)).ok();
                let identity = target.as_deref().and_then(FileIdentity::of);
                let link = target.is_some_and(|t| t != root.join(&rel));
                self.remember_open(project, &rel, if link { None } else { identity }, h);
            }
        }
        if out.status == WriteStatus::Saved {
            self.remember_own_write(project, &rel);
            self.written(project, std::slice::from_ref(&rel));
        }
        Ok(out)
    }

    pub fn create_note(
        &self,
        project: &ProjectRef,
        dir: &str,
        title: &str,
        body: &str,
    ) -> CortexResult<String> {
        self.gate.check()?;
        let rel = doc::create_note(Path::new(&project.root_path), dir, title, body)?;
        self.written(project, std::slice::from_ref(&rel));
        Ok(rel)
    }

    pub fn rename(&self, project: &ProjectRef, path: &str, new_name: &str) -> CortexResult<String> {
        self.gate.check()?;
        let new_rel = doc::rename(Path::new(&project.root_path), path, new_name)?;
        let old = doc::clean_relative(path)?.to_string();
        self.with_project(project, |p| {
            // An open file (or the open files inside a renamed folder) follow.
            let keys: Vec<String> = p.open.keys().cloned().collect();
            for k in keys {
                let moved = if k == old {
                    Some(new_rel.clone())
                } else {
                    k.strip_prefix(&format!("{old}/"))
                        .map(|rest| format!("{new_rel}/{rest}"))
                };
                if let (Some(to), Some(d)) = (moved, p.open.remove(&k)) {
                    p.open.insert(to, d);
                }
            }
        });
        self.written(project, &[old, new_rel.clone()]);
        Ok(new_rel)
    }

    /// ⌘P and `@file`: the best `max` files of the last scan (which runs if missing).
    pub fn quick_open(
        &self,
        project: &ProjectRef,
        query: &str,
        max: usize,
    ) -> CortexResult<Vec<fuzzy::Hit>> {
        let entries = self.entries_of(project)?;
        Ok(fuzzy::rank(query, &entries, max.clamp(1, 100)))
    }

    /// For the tests: follows the moves as the watcher would.
    pub fn apply_changes(&self, project: &ProjectRef, changes: &watch::Changes) -> Vec<Moved> {
        follow_moves(
            &self.projects,
            &up(&project.id),
            Path::new(&project.root_path),
            changes,
        )
    }
}

impl AreaFiles for FilesService {
    fn area_entries(&self, area: &ProjectRef) -> Option<Arc<Vec<FileEntry>>> {
        self.entries_of(area).ok()
    }

    fn area_entries_at(&self, area: &ProjectRef, paths: &[String]) -> Option<Vec<FileEntry>> {
        let live = self.with_project(area, |p| {
            if p.live() {
                p.snapshot.as_ref().map(|s| s.entries_at(paths))
            } else {
                None
            }
        });
        if live.is_some() {
            return live;
        }
        self.entries_of(area).ok()?;
        self.with_project(area, |p| p.snapshot.as_ref().map(|s| s.entries_at(paths)))
    }
}

/// The notes of a scan differ from those it started from (added, gone, or another date, size, title
/// or tags): the disk cache is worth rewriting.
fn notes_changed(before: &HashMap<String, FileEntry>, after: &[FileEntry]) -> bool {
    let before_notes = before.values().filter(|e| e.kind == FileKind::Note).count();
    if before_notes != after.iter().filter(|e| e.kind == FileKind::Note).count() {
        return true;
    }
    after.iter().filter(|e| e.kind == FileKind::Note).any(|e| {
        before.get(&e.path).is_none_or(|b| {
            b.mtime != e.mtime || b.size != e.size || b.title != e.title || b.tags != e.tags
        })
    })
}

/// Open notes gone from their path but showing up elsewhere (rename or move outside Cortex) are
/// followed: by file identity, or by content among the files renamed together.
fn follow_moves(
    projects: &Projects,
    pid: &str,
    root: &Path,
    changes: &watch::Changes,
) -> Vec<Moved> {
    let open: Vec<(String, Option<FileIdentity>, String)> = {
        let g = projects.lock().unwrap_or_else(|e| e.into_inner());
        match g.get(pid) {
            Some(p) => p
                .open
                .iter()
                .map(|(k, d)| (k.clone(), d.identity, d.hash.clone()))
                .collect(),
            None => return vec![],
        }
    };
    let mut moved = vec![];
    for (path, identity, hash) in open {
        if identity.is_none()
            || !(changes.rescan
                || changes
                    .paths
                    .iter()
                    .any(|p| path == *p || path.starts_with(&format!("{p}/"))))
        {
            continue;
        }
        let exists = root.join(&path).exists() && scanner::exists_with_exact_case(root, &path);
        if exists {
            continue;
        }
        let renamed_at_path = changes.renamed.contains(&path);
        let candidates: Vec<doc::Candidate> = changes
            .move_candidates(&path)
            .into_iter()
            .map(|c| {
                let exists = scanner::exists_with_exact_case(root, &c);
                let id = if exists {
                    FileIdentity::of(&root.join(&c))
                } else {
                    None
                };
                let renamed = changes.renamed.contains(&c);
                let needs_content = renamed && renamed_at_path && id.is_some() && id != identity;
                doc::Candidate {
                    hash: needs_content
                        .then(|| std::fs::read(root.join(&c)).ok().map(|b| doc::hash(&b)))
                        .flatten(),
                    path: c,
                    identity: id,
                    renamed_in_batch: renamed,
                }
            })
            .collect();
        if let Some(to) =
            doc::new_location(identity, Some(&hash), false, renamed_at_path, &candidates)
        {
            moved.push(Moved { from: path, to });
        }
    }
    if !moved.is_empty() {
        let mut g = projects.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = g.get_mut(pid) {
            for m in &moved {
                if let Some(mut d) = p.open.remove(&m.from) {
                    d.identity = FileIdentity::of(&root.join(&m.to)).or(d.identity);
                    p.open.insert(m.to.clone(), d);
                }
            }
        }
    }
    moved
}
