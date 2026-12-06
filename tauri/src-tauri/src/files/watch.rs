//! Watcher of a project folder (`notify` + `notify-debouncer-full`, FSEvents on macOS): a single stream
//! for the tree, no polling, no descriptor per file (a note deleted and recreated is found again by
//! path). Port of `ProjectWatcher.swift`: here only **which paths** to look at is decided; whoever
//! applies the changes checks the disk (the event flags do not reliably say *what* happened).

use super::scanner::{is_markdown, EXCLUDED};
use crate::error::{CortexError, CortexResult};
use notify_debouncer_full::notify::event::{CreateKind, EventKind, ModifyKind, RemoveKind};
use notify_debouncer_full::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{new_debouncer_opt, DebounceEventResult, Debouncer, NoCache};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Quiet time before delivering a group of events (the criterion is 300 ms overall).
pub const DEBOUNCE: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawKind {
    Created,
    Removed,
    Modified,
    Renamed,
    Other,
}

/// A raw event, one path per event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawEvent {
    pub kind: RawKind,
    pub path: PathBuf,
    pub is_dir: bool,
    /// Events lost: a full scan is needed.
    pub rescan: bool,
}

impl RawEvent {
    pub fn new(kind: RawKind, path: impl Into<PathBuf>, is_dir: bool) -> Self {
        RawEvent {
            kind,
            path: path.into(),
            is_dir,
            rescan: false,
        }
    }
}

/// What to reread after a group of events (port of `ProjectChanges`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    /// Relative paths touched (files and folders).
    pub paths: BTreeSet<String>,
    /// Files that appeared (created or arrived with a rename): where a moved note may have gone.
    pub arrived: BTreeSet<String>,
    /// Files with the rename flag (old and new name).
    pub renamed: BTreeSet<String>,
    /// Folders created, deleted or renamed.
    pub moved_folders: BTreeSet<String>,
    pub rescan: bool,
    /// A file of the agentic system was touched (instructions, `.claude/`, `.mcp.json`…): T6 rereads the
    /// map (`agentic-changed`). This holds also for hidden files the tree ignores.
    pub agentic: bool,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.paths.is_empty() && !self.rescan && !self.agentic
    }

    /// Something for the file tree (not only for the agentic map).
    pub fn touches_tree(&self) -> bool {
        !self.paths.is_empty() || self.rescan
    }

    /// Paths where `path` may have gone if it was moved in this group: the files that appeared and, for
    /// every folder that appeared, the path it would have if an ancestor had been renamed like that
    /// (FSEvents reports only the folder, not the files inside). Whoever uses them checks the identity.
    pub fn move_candidates(&self, path: &str) -> Vec<String> {
        let mut out: BTreeSet<String> = self.arrived.clone();
        let comps: Vec<&str> = path.split('/').collect();
        for folder in &self.moved_folders {
            for depth in 1..comps.len().max(1) {
                out.insert(format!("{folder}/{}", comps[depth..].join("/")));
            }
        }
        out.remove(path);
        out.into_iter().collect()
    }
}

/// Path relative to the root, `""` for the root, `None` if outside. APFS usually does not tell case
/// apart: the chosen root may differ from the reported one.
pub fn relative_path(path: &Path, roots: &[PathBuf]) -> Option<String> {
    for root in roots {
        if let Ok(rest) = path.strip_prefix(root) {
            return rest.to_str().map(|s| s.trim_end_matches('/').to_string());
        }
    }
    let lowered = path.to_str()?.to_lowercase();
    for root in roots {
        let r = root.to_str()?.trim_end_matches('/').to_lowercase();
        if lowered == r {
            return Some(String::new());
        }
        if lowered.starts_with(&format!("{r}/")) {
            return Some(path.to_str()?[r.len() + 1..].to_string());
        }
    }
    None
}

/// Temporary files of our atomic saves and of case-only renames.
fn is_own_temp(name: &str) -> bool {
    name.starts_with(".cortex-tmp-") || name.starts_with(".cortex-rename-")
}

pub fn collect(events: &[RawEvent], roots: &[PathBuf]) -> Changes {
    let mut c = Changes::default();
    for e in events {
        if e.rescan {
            c.rescan = true;
            continue;
        }
        let Some(rel) = relative_path(&e.path, roots) else {
            continue;
        };
        if rel.is_empty() {
            continue;
        }
        if !is_own_temp(rel.rsplit('/').next().unwrap_or(""))
            && crate::agentic::scan::is_agentic_path(&rel)
        {
            c.agentic = true;
        }
        let comps: Vec<&str> = rel.split('/').collect();
        if comps.iter().any(|p| EXCLUDED.contains(p) || is_own_temp(p)) {
            continue;
        }
        let hidden = comps.iter().any(|p| p.starts_with('.'));
        if e.is_dir {
            if hidden || e.kind == RawKind::Modified {
                continue;
            }
            if matches!(
                e.kind,
                RawKind::Created | RawKind::Removed | RawKind::Renamed
            ) {
                c.moved_folders.insert(rel.clone());
            }
            c.paths.insert(rel);
            continue;
        }
        let note = is_markdown(&rel);
        if hidden && !note {
            continue;
        }
        if e.kind == RawKind::Renamed {
            c.renamed.insert(rel.clone());
        }
        if matches!(e.kind, RawKind::Renamed | RawKind::Created) {
            c.arrived.insert(rel.clone());
        }
        c.paths.insert(rel);
    }
    // What is inside a touched folder stays: the WebView rereads the whole tree anyway.
    c
}

/// Paths with which FSEvents may report the root (real and as chosen by the user).
pub fn candidate_roots(root: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    if let Ok(real) = std::fs::canonicalize(root) {
        out.push(real);
    }
    if !out.iter().any(|r| r == root) {
        out.push(root.to_path_buf());
    }
    out
}

fn raw_events(ev: &notify_debouncer_full::notify::Event) -> Vec<RawEvent> {
    let rescan = ev.need_rescan();
    let (kind, dir_hint) = match ev.kind {
        EventKind::Create(CreateKind::Folder) => (RawKind::Created, Some(true)),
        EventKind::Create(_) => (RawKind::Created, None),
        EventKind::Remove(RemoveKind::Folder) => (RawKind::Removed, Some(true)),
        EventKind::Remove(RemoveKind::File) => (RawKind::Removed, Some(false)),
        EventKind::Remove(_) => (RawKind::Removed, None),
        EventKind::Modify(ModifyKind::Name(_)) => (RawKind::Renamed, None),
        EventKind::Modify(_) => (RawKind::Modified, None),
        _ => (RawKind::Other, None),
    };
    if rescan {
        return vec![RawEvent {
            kind,
            path: PathBuf::new(),
            is_dir: false,
            rescan: true,
        }];
    }
    ev.paths
        .iter()
        .map(|p| RawEvent {
            kind,
            path: p.clone(),
            is_dir: dir_hint.unwrap_or_else(|| p.is_dir()),
            rescan: false,
        })
        .collect()
}

/// Keeps the stream alive as long as it exists.
pub struct ProjectWatcher {
    _debouncer: Debouncer<RecommendedWatcher, NoCache>,
}

/// Watches `root`; `on_events` receives the groups already collected (never empty) from the debouncer's thread.
pub fn watch(
    root: &Path,
    on_events: impl Fn(Changes) + Send + 'static,
) -> CortexResult<ProjectWatcher> {
    let roots = candidate_roots(root);
    let roots_c = roots.clone();
    let mut debouncer = new_debouncer_opt::<_, RecommendedWatcher, NoCache>(
        DEBOUNCE,
        None,
        move |res: DebounceEventResult| {
            let Ok(events) = res else {
                return;
            };
            let raw: Vec<RawEvent> = events.iter().flat_map(|e| raw_events(&e.event)).collect();
            let changes = collect(&raw, &roots_c);
            if !changes.is_empty() {
                on_events(changes);
            }
        },
        NoCache,
        notify_debouncer_full::notify::Config::default(),
    )
    .map_err(|e| CortexError::Io(format!("File watcher not started: {e}")))?;
    debouncer
        .watch(
            roots.first().map(PathBuf::as_path).unwrap_or(root),
            RecursiveMode::Recursive,
        )
        .map_err(|e| CortexError::Io(format!("File watcher not started: {e}")))?;
    Ok(ProjectWatcher {
        _debouncer: debouncer,
    })
}
