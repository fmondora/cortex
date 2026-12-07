//! The Files tab (T4): scan, tree, opening, notes, watcher, ⌘P.
//!
//! `FilesService` keeps per project the metadata of the last scan (cache for the next one), the
//! folder watcher and the files open in the WebView (identity and hash: needed to follow a note
//! renamed outside Cortex). All disk work runs off the UI thread (the commands call it from
//! `spawn_blocking`). Every write goes through `WriteGate`: when read-only no file is touched, not
//! even the project's.

pub mod doc;
pub mod encoding;
pub mod fuzzy;
pub mod parser;
pub mod scanner;
pub mod tree;
pub mod watch;

use crate::chat::store::ProjectRef;
use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use doc::{FileContent, FileIdentity, TextFormat, WriteOutcome, WriteStatus};
use scanner::{FileEntry, FileKind, ScanOptions};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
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

/// Open files watched per project: the WebView shows at most two (pane and next to the chat); a few
/// extra entries cover quick switches.
const OPEN_LIMIT: usize = 8;

struct OpenDoc {
    identity: Option<FileIdentity>,
    hash: String,
    seq: u64,
}

struct ProjectFiles {
    root: PathBuf,
    cache: HashMap<String, FileEntry>,
    entries: Arc<Vec<FileEntry>>,
    watcher: Option<watch::ProjectWatcher>,
    open: HashMap<String, OpenDoc>,
}

impl ProjectFiles {
    fn new(root: PathBuf) -> Self {
        ProjectFiles {
            root,
            cache: HashMap::new(),
            entries: Arc::new(vec![]),
            watcher: None,
            open: HashMap::new(),
        }
    }
}

type Projects = Arc<Mutex<HashMap<String, ProjectFiles>>>;

pub struct FilesService {
    gate: Arc<WriteGate>,
    projects: Projects,
    sink: Arc<Mutex<Option<ChangedSink>>>,
    agentic_sink: Arc<Mutex<Option<AgenticSink>>>,
    written_sink: Mutex<Option<WrittenSink>>,
    options: ScanOptions,
    seq: std::sync::atomic::AtomicU64,
    /// In the tests the watcher can be turned off.
    watch_enabled: bool,
}

fn up(id: &str) -> String {
    id.to_uppercase()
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
        Arc::new(FilesService {
            gate,
            projects: Arc::new(Mutex::new(HashMap::new())),
            sink: Arc::new(Mutex::new(None)),
            agentic_sink: Arc::new(Mutex::new(None)),
            written_sink: Mutex::new(None),
            options,
            seq: std::sync::atomic::AtomicU64::new(0),
            watch_enabled,
        })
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

    fn written(&self, project: &ProjectRef, paths: &[String]) {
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

    /// Scan (with the previous one's cache) and tree. Starts the watcher the first time.
    pub fn scan(&self, project: &ProjectRef) -> CortexResult<FileTree> {
        let root = PathBuf::from(&project.root_path);
        let previous = self.with_project(project, |p| std::mem::take(&mut p.cache));
        let result = scanner::scan(&root, &previous, &self.options);
        let result = match result {
            Ok(r) => r,
            Err(e) => {
                self.with_project(project, |p| p.cache = previous);
                return Err(e);
            }
        };
        let nodes = tree::build(&result.entries, &result.folders);
        let notes = result
            .entries
            .iter()
            .filter(|e| e.kind == FileKind::Note)
            .count();
        let files = result.entries.len();
        let cache: HashMap<String, FileEntry> = result
            .entries
            .iter()
            .map(|e| (e.path.clone(), e.clone()))
            .collect();
        let needs_watch = self.with_project(project, |p| {
            p.cache = cache;
            p.entries = Arc::new(result.entries);
            self.watch_enabled && p.watcher.is_none()
        });
        if needs_watch {
            self.start_watch(project);
        }
        Ok(FileTree {
            project_id: up(&project.id),
            nodes,
            files,
            notes,
            truncated: result.truncated,
            notes_truncated: result.notes_truncated,
        })
    }

    fn start_watch(&self, project: &ProjectRef) {
        let pid = up(&project.id);
        let root = PathBuf::from(&project.root_path);
        let projects = Arc::clone(&self.projects);
        let sink = Arc::clone(&self.sink);
        let agentic = Arc::clone(&self.agentic_sink);
        let r = root.clone();
        let p = pid.clone();
        let Ok(w) = watch::watch(&root, move |changes| {
            if changes.agentic || changes.rescan {
                let s = agentic.lock().ok().and_then(|g| g.clone());
                if let Some(s) = s {
                    s(p.clone());
                }
            }
            if !changes.touches_tree() {
                return;
            }
            let moved = follow_moves(&projects, &p, &r, &changes);
            let event = FilesChanged {
                project_id: p.clone(),
                paths: changes.paths.into_iter().collect(),
                moved,
                rescan: changes.rescan,
            };
            let s = sink.lock().ok().and_then(|g| g.clone());
            if let Some(s) = s {
                s(event);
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
        let entries = self.with_project(project, |p| Arc::clone(&p.entries));
        let entries = if entries.is_empty() {
            self.scan(project)?;
            self.with_project(project, |p| Arc::clone(&p.entries))
        } else {
            entries
        };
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
