//! T21b: one incremental snapshot per area (I15 A). The listed files of an area (with the notes' titles
//! and tags) and its folders, kept in memory by `FilesService`; the tree, the search index and triage
//! all read it. A full walk builds it (first scan, `rescan` events); after that the watcher's paths
//! update it: each path is looked at on disk ([`probe`]: a stat, the first 16 KB of a changed note, a
//! walk of a folder that appeared or moved) and the result is applied ([`Snapshot::apply`]).
//!
//! Every change bumps the snapshot's **revision** and logs the paths it touched, so the WebView asks for
//! what changed since the revision it holds ([`Snapshot::changes_since`]) instead of the whole tree.
//! The log is bounded: a revision older than it (or one from before the last full walk) gets
//! `full: true` and the WebView reloads the tree.
//!
//! The caps are the scanner's (see `scanner::scan_from`): notes up to `max_notes` first, the other files
//! in what is left of `max_entries`. A note added at the cap is not listed (`notesTruncated`); a note
//! added when the entries are at the cap takes the place of the last other file (in path order).

use super::scanner::{self, FileEntry, FileKind, ScanOptions, ScanResult, EXCLUDED};
use super::tree;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Changed paths kept for the WebView's patches; older revisions reload the tree.
pub const LOG_LIMIT: usize = 20_000;

/// What changed in an area since a revision (`files_changes`). `full`: the revision is too old (or from
/// before a full walk): reload the tree with `scan_files`. Otherwise: `removed` paths (files or
/// folders: the node and whatever is under it go), then `folders` that exist now, then the `entries`
/// added or changed. The totals are the snapshot's now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilesPatch {
    pub project_id: String,
    pub revision: u64,
    pub full: bool,
    pub entries: Vec<FileEntry>,
    pub folders: Vec<String>,
    pub removed: Vec<String>,
    pub files: usize,
    pub notes: usize,
    pub truncated: bool,
    pub notes_truncated: bool,
}

/// One path as it is now on disk, read without any lock.
#[derive(Debug, Clone)]
pub enum Probe {
    /// A listed file.
    File(FileEntry),
    /// Gone, or not listed: the entry at the path, and everything under it, goes.
    Gone(String),
    /// A folder (created, moved here, or reported without a type): what is under it now.
    Folder { path: String, scan: ScanResult },
}

/// The two maps of a snapshot, shared: a reader (the entries list, the scan cache) copies them outside
/// the service's lock; a change while one is held copies the map it changes (copy on write).
pub type Shared = Arc<BTreeMap<String, FileEntry>>;

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    notes: Shared,
    others: Shared,
    folders: BTreeSet<String>,
    pub truncated: bool,
    pub notes_truncated: bool,
    revision: u64,
    /// Changes after this revision are all in `log`.
    floor: u64,
    log: VecDeque<(u64, String)>,
    /// The entries in path order, built when asked, until the next change.
    entries: Option<Arc<Vec<FileEntry>>>,
}

fn upper_bound(prefix: &str) -> String {
    // '0' is the character after '/': `a/` ..< `a0` holds exactly the paths under `a/`.
    format!("{prefix}0")
}

fn under_range(path: &str) -> (String, String) {
    (format!("{path}/"), upper_bound(path))
}

impl Snapshot {
    /// From a full walk. `after`: the revision of the snapshot it replaces (revisions keep growing, so
    /// a WebView holding an older one is told to reload).
    pub fn from_scan(result: ScanResult, after: u64) -> Self {
        let mut s = Snapshot {
            truncated: result.truncated,
            notes_truncated: result.notes_truncated,
            folders: result.folders,
            revision: after + 1,
            floor: after + 1,
            ..Default::default()
        };
        let (mut notes, mut others) = (BTreeMap::new(), BTreeMap::new());
        for e in result.entries {
            if e.kind == FileKind::Note {
                notes.insert(e.path.clone(), e);
            } else {
                others.insert(e.path.clone(), e);
            }
        }
        s.notes = Arc::new(notes);
        s.others = Arc::new(others);
        s
    }

    /// The maps and the revision, to read outside a lock ([`merge`]).
    pub fn parts(&self) -> (Shared, Shared, u64) {
        (
            Arc::clone(&self.notes),
            Arc::clone(&self.others),
            self.revision,
        )
    }

    /// The notes, shared.
    pub fn notes_shared(&self) -> Shared {
        Arc::clone(&self.notes)
    }

    /// The entries already listed in path order, if this revision has them.
    pub fn cached_entries(&self) -> Option<Arc<Vec<FileEntry>>> {
        self.entries.clone()
    }

    /// Keeps a list built by [`merge`] from this revision's [`parts`](Self::parts).
    pub fn keep_entries(&mut self, revision: u64, entries: &Arc<Vec<FileEntry>>) {
        if revision == self.revision {
            self.entries = Some(Arc::clone(entries));
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn notes(&self) -> usize {
        self.notes.len()
    }

    pub fn files(&self) -> usize {
        self.notes.len() + self.others.len()
    }

    pub fn folders(&self) -> &BTreeSet<String> {
        &self.folders
    }

    pub fn get(&self, path: &str) -> Option<&FileEntry> {
        self.notes.get(path).or_else(|| self.others.get(path))
    }

    pub fn note_entries(&self) -> impl Iterator<Item = &FileEntry> {
        self.notes.values()
    }

    /// Every entry, in path order (shared until the next change).
    pub fn entries(&mut self) -> Arc<Vec<FileEntry>> {
        if let Some(e) = &self.entries {
            return Arc::clone(e);
        }
        let arc = Arc::new(merge(&self.notes, &self.others));
        self.entries = Some(Arc::clone(&arc));
        arc
    }

    /// The entries at or under each path (a file, or a folder's contents).
    pub fn entries_at(&self, paths: &[String]) -> Vec<FileEntry> {
        let mut seen = BTreeSet::new();
        let mut out = vec![];
        for p in paths {
            let mut push = |e: &FileEntry| {
                if seen.insert(e.path.clone()) {
                    out.push(e.clone());
                }
            };
            if let Some(e) = self.get(p) {
                push(e);
            }
            let (lo, hi) = under_range(p);
            for (_, e) in self.notes.range(lo.clone()..hi.clone()) {
                push(e);
            }
            for (_, e) in self.others.range(lo..hi) {
                push(e);
            }
        }
        out
    }

    /// What the scanner may reuse for these paths (their entries and those under them).
    pub fn previous_for(&self, paths: &[String]) -> HashMap<String, FileEntry> {
        self.entries_at(paths)
            .into_iter()
            .map(|e| (e.path.clone(), e))
            .collect()
    }

    /// The notes as a scanner cache (for a full walk).
    pub fn previous_notes(&self) -> HashMap<String, FileEntry> {
        self.notes
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    /// The tree as the WebView receives it.
    pub fn tree(&mut self, project_id: &str) -> super::FileTree {
        let entries = self.entries();
        super::FileTree {
            project_id: project_id.to_string(),
            nodes: tree::build(&entries, &self.folders),
            files: entries.len(),
            notes: self.notes.len(),
            truncated: self.truncated,
            notes_truncated: self.notes_truncated,
            revision: self.revision,
        }
    }

    fn remove_under(&mut self, path: &str, log: &mut Vec<String>) {
        for map in [&mut self.notes, &mut self.others] {
            if map.contains_key(path) {
                Arc::make_mut(map).remove(path);
                log.push(path.to_string());
            }
        }
        if self.folders.remove(path) {
            log.push(path.to_string());
        }
        let (lo, hi) = under_range(path);
        for map in [&mut self.notes, &mut self.others] {
            let keys: Vec<String> = map
                .range(lo.clone()..hi.clone())
                .map(|(k, _)| k.clone())
                .collect();
            if keys.is_empty() {
                continue;
            }
            let m = Arc::make_mut(map);
            for k in keys {
                m.remove(&k);
                log.push(k);
            }
        }
        let keys: Vec<String> = self.folders.range(lo..hi).cloned().collect();
        for k in keys {
            self.folders.remove(&k);
            log.push(k);
        }
    }

    fn add_folder(&mut self, path: &str, log: &mut Vec<String>) {
        if path.is_empty() || scanner::is_hidden_path(path) {
            return;
        }
        for a in tree::ancestors(path)
            .into_iter()
            .chain(std::iter::once(path.to_string()))
        {
            if self.folders.insert(a.clone()) {
                log.push(a);
            }
        }
    }

    fn upsert(&mut self, e: FileEntry, opts: &ScanOptions, log: &mut Vec<String>) {
        // A folder at the same path (replaced by a file): it goes, with what was under it.
        if self.folders.contains(&e.path) {
            self.remove_under(&e.path, log);
        }
        let note = e.kind == FileKind::Note;
        let path = e.path.clone();
        let map = if note {
            &mut self.notes
        } else {
            &mut self.others
        };
        if let Some(old) = map.get(&path) {
            if *old != e {
                Arc::make_mut(map).insert(path.clone(), e);
                log.push(path);
            }
            return;
        }
        if note {
            if self.notes.len() >= opts.max_notes {
                self.notes_truncated = true;
                return;
            }
            Arc::make_mut(&mut self.notes).insert(path.clone(), e);
            log.push(path.clone());
            // Notes first: the last other file (in path order) makes room.
            while self.notes.len() + self.others.len() > opts.max_entries {
                let Some(last) = self.others.keys().next_back().cloned() else {
                    break;
                };
                Arc::make_mut(&mut self.others).remove(&last);
                log.push(last);
                self.truncated = true;
            }
        } else {
            if self.notes.len() + self.others.len() >= opts.max_entries {
                self.truncated = true;
                return;
            }
            Arc::make_mut(&mut self.others).insert(path.clone(), e);
            log.push(path.clone());
        }
        if let Some((parent, _)) = path.rsplit_once('/') {
            self.add_folder(parent, log);
        }
    }

    /// Applies what the paths are now. Returns the paths that changed (empty: nothing did, the
    /// revision stays).
    pub fn apply(&mut self, probes: Vec<Probe>, opts: &ScanOptions) -> Vec<String> {
        let mut log: Vec<String> = vec![];
        for p in probes {
            match p {
                Probe::Gone(path) => self.remove_under(&path, &mut log),
                Probe::File(e) => self.upsert(e, opts, &mut log),
                Probe::Folder { path, scan } => {
                    let now: BTreeSet<&str> = scan
                        .entries
                        .iter()
                        .map(|e| e.path.as_str())
                        .chain(scan.folders.iter().map(String::as_str))
                        .collect();
                    // A file at the folder's path, and whatever under it is gone from disk.
                    let (lo, hi) = under_range(&path);
                    for map in [&mut self.notes, &mut self.others] {
                        if map.contains_key(&path) {
                            Arc::make_mut(map).remove(&path);
                            log.push(path.clone());
                        }
                        let gone: Vec<String> = map
                            .range(lo.clone()..hi.clone())
                            .map(|(k, _)| k.clone())
                            .filter(|k| !now.contains(k.as_str()))
                            .collect();
                        if gone.is_empty() {
                            continue;
                        }
                        let m = Arc::make_mut(map);
                        for k in gone {
                            m.remove(&k);
                            log.push(k);
                        }
                    }
                    let gone: Vec<String> = self
                        .folders
                        .range(lo..hi)
                        .filter(|k| !now.contains(k.as_str()))
                        .cloned()
                        .collect();
                    for k in gone {
                        self.folders.remove(&k);
                        log.push(k);
                    }
                    self.add_folder(&path, &mut log);
                    for f in &scan.folders {
                        self.add_folder(f, &mut log);
                    }
                    for e in scan.entries {
                        self.upsert(e, opts, &mut log);
                    }
                    self.truncated |= scan.truncated;
                    self.notes_truncated |= scan.notes_truncated;
                }
            }
        }
        if !log.is_empty() {
            self.revision += 1;
            self.entries = None;
            for p in &log {
                self.log.push_back((self.revision, p.clone()));
            }
            while self.log.len() > LOG_LIMIT {
                if let Some((r, _)) = self.log.pop_front() {
                    self.floor = self.floor.max(r);
                }
            }
        }
        log
    }

    /// What changed after `since` (`None`: unknown, reload everything).
    pub fn changes_since(&self, project_id: &str, since: u64) -> FilesPatch {
        let mut patch = FilesPatch {
            project_id: project_id.to_string(),
            revision: self.revision,
            full: false,
            entries: vec![],
            folders: vec![],
            removed: vec![],
            files: self.files(),
            notes: self.notes.len(),
            truncated: self.truncated,
            notes_truncated: self.notes_truncated,
        };
        if since < self.floor || since > self.revision {
            patch.full = true;
            return patch;
        }
        let paths: BTreeSet<&str> = self
            .log
            .iter()
            .filter(|(r, _)| *r > since)
            .map(|(_, p)| p.as_str())
            .collect();
        for p in paths {
            if let Some(e) = self.get(p) {
                patch.entries.push(e.clone());
            } else if self.folders.contains(p) {
                patch.folders.push(p.to_string());
            } else {
                patch.removed.push(p.to_string());
            }
        }
        patch
    }
}

/// The notes and the other files in one list, in path order.
pub fn merge(
    notes: &BTreeMap<String, FileEntry>,
    others: &BTreeMap<String, FileEntry>,
) -> Vec<FileEntry> {
    let mut out = Vec::with_capacity(notes.len() + others.len());
    let (mut a, mut b) = (notes.values().peekable(), others.values().peekable());
    loop {
        let take_a = match (a.peek(), b.peek()) {
            (Some(x), Some(y)) => x.path <= y.path,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (None, None) => break,
        };
        let e = if take_a { a.next() } else { b.next() };
        out.extend(e.cloned());
    }
    out
}

/// Our own temporary files (atomic saves, case-only renames): never listed.
fn is_own_temp(name: &str) -> bool {
    name.starts_with(".cortex-tmp-") || name.starts_with(".cortex-rename-")
}

/// The file name is in its folder with exactly this case (APFS usually does not tell case apart:
/// after «Idee.md» → «idee.md» the old name answers a stat too).
fn exact_name(dir: &Path, name: &str) -> bool {
    std::fs::read_dir(dir).is_ok_and(|r| {
        r.filter_map(Result::ok)
            .any(|e| e.file_name().to_str() == Some(name))
    })
}

/// What `rel` is now, with the scanner's rules. `None`: a path the scanner never looks at (excluded
/// folders, our temporary files). No lock is held: the caller applies the result.
pub fn probe(
    root: &Path,
    containment: &Path,
    rel: &str,
    previous: &HashMap<String, FileEntry>,
    opts: &ScanOptions,
) -> Option<Probe> {
    let comps: Vec<&str> = rel.split('/').collect();
    if rel.is_empty()
        || comps.iter().any(|c| {
            c.is_empty() || *c == "." || *c == ".." || EXCLUDED.contains(c) || is_own_temp(c)
        })
    {
        return None;
    }
    let gone = || Some(Probe::Gone(rel.to_string()));
    let abs = root.join(rel);
    let Ok(lmeta) = std::fs::symlink_metadata(&abs) else {
        return gone();
    };
    let (parent, name) = rel.rsplit_once('/').unwrap_or(("", rel));
    // No linked folder on the way (the walk never follows one), and the exact name.
    let parent_abs = if parent.is_empty() {
        root.to_path_buf()
    } else {
        root.join(parent)
    };
    let real_parent: PathBuf = if parent.is_empty() {
        containment.to_path_buf()
    } else {
        containment.join(parent)
    };
    if std::fs::canonicalize(&parent_abs).ok().as_deref() != Some(real_parent.as_path())
        || !exact_name(&parent_abs, name)
    {
        return gone();
    }
    if lmeta.is_dir() {
        return match scanner::scan_from(root, rel, previous, opts) {
            Ok(scan) => Some(Probe::Folder {
                path: rel.to_string(),
                scan,
            }),
            Err(_) => gone(),
        };
    }
    let note = scanner::is_markdown(name);
    if scanner::is_hidden_path(rel) && !note {
        return gone();
    }
    let Some(meta) =
        scanner::listed_metadata(&abs, name, lmeta.file_type().is_symlink(), containment)
    else {
        return gone();
    };
    Some(Probe::File(scanner::entry_of(
        &abs,
        rel,
        name,
        &meta,
        previous.get(rel),
        opts,
    )))
}

/// [`probe`] for a set of paths (a folder that holds other paths of the set is walked once).
pub fn probe_all(
    root: &Path,
    paths: &[String],
    previous: &HashMap<String, FileEntry>,
    opts: &ScanOptions,
) -> Vec<Probe> {
    let Ok(containment) = std::fs::canonicalize(root) else {
        return paths.iter().map(|p| Probe::Gone(p.clone())).collect();
    };
    let mut out: Vec<Probe> = vec![];
    let mut walked: Vec<String> = vec![];
    let mut sorted: Vec<&String> = paths.iter().collect();
    sorted.sort();
    for p in sorted {
        // The folder's walk already says what is under it (present or gone).
        if walked.iter().any(|w| p.starts_with(&format!("{w}/"))) {
            continue;
        }
        if let Some(pr) = probe(root, &containment, p, previous, opts) {
            if let Probe::Folder { path, .. } = &pr {
                walked.push(path.clone());
            }
            out.push(pr);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, kind: FileKind) -> FileEntry {
        FileEntry {
            path: path.into(),
            name: path.rsplit('/').next().unwrap().into(),
            kind,
            size: 1,
            mtime: 1.0,
            title: (kind == FileKind::Note).then(|| path.into()),
            tags: vec![],
        }
    }

    fn snap(paths: &[&str]) -> Snapshot {
        let entries: Vec<FileEntry> = paths
            .iter()
            .map(|p| {
                entry(
                    p,
                    if p.ends_with(".md") {
                        FileKind::Note
                    } else {
                        FileKind::File
                    },
                )
            })
            .collect();
        let folders = entries
            .iter()
            .flat_map(|e| tree::ancestors(&e.path))
            .collect();
        Snapshot::from_scan(
            ScanResult {
                entries,
                folders,
                truncated: false,
                notes_truncated: false,
            },
            0,
        )
    }

    #[test]
    fn upsert_and_remove_log_paths_and_bump_the_revision() {
        let mut s = snap(&["a/x.md", "a/y.txt", "b/z.md"]);
        let r0 = s.revision();
        let opts = ScanOptions::default();
        assert!(s
            .apply(vec![Probe::File(entry("a/x.md", FileKind::Note))], &opts)
            .is_empty());
        assert_eq!(s.revision(), r0, "an unchanged entry is no change");
        let mut changed = entry("a/x.md", FileKind::Note);
        changed.size = 2;
        let log = s.apply(
            vec![
                Probe::File(changed),
                Probe::File(entry("c/d/new.md", FileKind::Note)),
                Probe::Gone("b".into()),
            ],
            &opts,
        );
        assert_eq!(s.revision(), r0 + 1);
        for p in ["a/x.md", "c/d/new.md", "c", "c/d", "b/z.md", "b"] {
            assert!(log.contains(&p.to_string()), "{p} in {log:?}");
        }
        let patch = s.changes_since("P", r0);
        assert!(!patch.full);
        let paths: Vec<&str> = patch.entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["a/x.md", "c/d/new.md"]);
        assert_eq!(patch.folders, ["c", "c/d"]);
        assert_eq!(patch.removed, ["b", "b/z.md"]);
        assert_eq!(patch.notes, 2);
        assert!(s.changes_since("P", r0 - 1).full, "before the walk: full");
        assert!(s.changes_since("P", r0 + 5).full, "unknown revision: full");
        let none = s.changes_since("P", r0 + 1);
        assert!(!none.full && none.entries.is_empty() && none.removed.is_empty());
    }

    #[test]
    fn caps_count_notes_first() {
        let opts = ScanOptions {
            max_notes: 3,
            max_entries: 4,
            ..Default::default()
        };
        let mut s = snap(&["n1.md", "n2.md", "z1.txt", "z2.txt"]);
        s.apply(vec![Probe::File(entry("n3.md", FileKind::Note))], &opts);
        assert_eq!(s.notes(), 3);
        assert_eq!(s.files(), 4);
        assert!(s.get("z2.txt").is_none(), "the last other file made room");
        assert!(s.truncated);
        s.apply(vec![Probe::File(entry("n4.md", FileKind::Note))], &opts);
        assert!(s.get("n4.md").is_none());
        assert!(s.notes_truncated);
        s.apply(vec![Probe::File(entry("a.txt", FileKind::File))], &opts);
        assert!(s.get("a.txt").is_none(), "no room for another file");
    }

    #[test]
    fn the_log_is_bounded() {
        let mut s = snap(&[]);
        let r0 = s.revision();
        let opts = ScanOptions {
            max_entries: LOG_LIMIT * 2,
            ..Default::default()
        };
        for i in 0..(LOG_LIMIT + 10) {
            s.apply(
                vec![Probe::File(entry(&format!("n{i}.txt"), FileKind::File))],
                &opts,
            );
        }
        assert!(s.changes_since("P", r0).full);
        assert!(!s.changes_since("P", s.revision() - 5).full);
    }
}
