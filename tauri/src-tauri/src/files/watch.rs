//! Osservatore della cartella di un progetto (`notify` + `notify-debouncer-full`, FSEvents su
//! macOS): un solo flusso per l'albero, nessun polling, nessun descrittore per file (una nota
//! cancellata e ricreata si ritrova per percorso). Porta di `ProjectWatcher.swift`: qui si decide
//! solo **quali percorsi** guardare; chi applica le modifiche controlla il disco (i flag degli
//! eventi non dicono in modo affidabile *cosa* è successo).

use super::scanner::{is_markdown, EXCLUDED};
use crate::error::{CortexError, CortexResult};
use notify_debouncer_full::notify::event::{CreateKind, EventKind, ModifyKind, RemoveKind};
use notify_debouncer_full::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{new_debouncer_opt, DebounceEventResult, Debouncer, NoCache};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Attesa di quiete prima di consegnare un gruppo di eventi (il criterio è 300 ms in tutto).
pub const DEBOUNCE: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawKind {
    Created,
    Removed,
    Modified,
    Renamed,
    Other,
}

/// Un evento grezzo, un percorso per evento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawEvent {
    pub kind: RawKind,
    pub path: PathBuf,
    pub is_dir: bool,
    /// Eventi persi: serve una scansione completa.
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

/// Cosa rileggere dopo un gruppo di eventi (porta di `ProjectChanges`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    /// Percorsi relativi toccati (file e cartelle).
    pub paths: BTreeSet<String>,
    /// File comparsi (creati o arrivati con una rinomina): dove può essere finita una nota spostata.
    pub arrived: BTreeSet<String>,
    /// File con il flag di rinomina (nome vecchio e nuovo).
    pub renamed: BTreeSet<String>,
    /// Cartelle create, cancellate o rinominate.
    pub moved_folders: BTreeSet<String>,
    pub rescan: bool,
    /// Toccato un file del sistema agentico (istruzioni, `.claude/`, `.mcp.json`…): T6 rilegge la
    /// mappa (`agentic-changed`). Vale anche per i file nascosti che l'albero ignora.
    pub agentic: bool,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.paths.is_empty() && !self.rescan && !self.agentic
    }

    /// Qualcosa per l'albero dei file (non solo per la mappa agentica).
    pub fn touches_tree(&self) -> bool {
        !self.paths.is_empty() || self.rescan
    }

    /// Percorsi in cui può essere finita `path` se è stata spostata in questo gruppo: i file comparsi
    /// e, per ogni cartella comparsa, il percorso che avrebbe se un'antenata fosse stata rinominata
    /// così (FSEvents riporta solo la cartella, non i file dentro). Chi li usa verifica l'identità.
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

/// Percorso relativo alla root, `""` per la root, `None` se fuori. APFS di solito non distingue le
/// maiuscole: la root scelta può differire da quella riportata.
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

/// File temporanei dei nostri salvataggi atomici e delle rinomine di sole maiuscole.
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
    // Ciò che sta dentro una cartella toccata resta: il WebView rilegge comunque l'albero intero.
    c
}

/// Percorsi con cui FSEvents può riportare la root (reale e come scelta dall'utente).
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

/// Tiene vivo il flusso finché esiste.
pub struct ProjectWatcher {
    _debouncer: Debouncer<RecommendedWatcher, NoCache>,
}

/// Osserva `root`; `on_events` riceve i gruppi già raccolti (mai vuoti) dal thread del debouncer.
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
    .map_err(|e| CortexError::Io(format!("Osservatore dei file non avviato: {e}")))?;
    debouncer
        .watch(
            roots.first().map(PathBuf::as_path).unwrap_or(root),
            RecursiveMode::Recursive,
        )
        .map_err(|e| CortexError::Io(format!("Osservatore dei file non avviato: {e}")))?;
    Ok(ProjectWatcher {
        _debouncer: debouncer,
    })
}
