//! T18c: the search commands (⇧⌘F, the search field in Knowledge) and the app's glue: the areas of
//! `projects.json` with their stores, the paths never indexed, and the area watchers that keep the
//! index current.

use crate::chat::store::ProjectRef;
use crate::error::CortexResult;
use crate::files::FilesService;
use crate::gate::WriteGate;
use crate::knowledge::{AppKnowledge, KnowledgeHost};
use crate::search::sources::{Area, IndexHost};
use crate::search::{IndexStatus, KnowledgeIndex, SearchQuery, SearchResults};
use crate::{blocking, projects, AppState};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;

/* ---------- Glue ---------- */

/// The real stores: the areas are reread from `projects.json` at every round.
pub struct AppIndexHost {
    pub gate: Arc<WriteGate>,
    pub knowledge: AppKnowledge,
}

impl IndexHost for AppIndexHost {
    fn areas(&self) -> Vec<Area> {
        projects::load(&self.gate.path(), false)
            .projects
            .into_iter()
            .map(|p| Area {
                id: p.id.to_uppercase(),
                root: PathBuf::from(p.root_path),
                missing: p.missing,
            })
            .collect()
    }
    fn knowledge(&self) -> &dyn KnowledgeHost {
        &self.knowledge
    }
}

/// Paths never indexed even inside an area: the data folder (its sources come in through their own
/// readers) and the secret store's file of the test backend.
pub fn excluded_paths(data_dir: &std::path::Path) -> Vec<PathBuf> {
    let mut out = vec![data_dir.to_path_buf()];
    if let Ok(v) = std::env::var(crate::mcp_registry::secrets::ENV_BACKEND) {
        if let Some(p) = v.trim().strip_prefix("file:") {
            out.push(PathBuf::from(p));
        }
    }
    out
}

/// Starts the watcher of every area (one FSEvents stream each): external changes reach the index even
/// for areas whose Knowledge pane was never opened.
pub fn watch_areas(gate: &WriteGate, files: &FilesService) {
    for p in projects::load(&gate.path(), false).projects {
        if p.missing {
            continue;
        }
        files.ensure_watch(&ProjectRef {
            id: p.id.to_uppercase(),
            root_path: p.root_path,
        });
    }
}

/// The index is started at launch, except in the smoke runs of other rounds: there it starts at the
/// first search (their timings and files stay as they were).
pub fn ensure_started(state: &AppState) {
    if !state.search.started() {
        state.search.start(std::time::Duration::ZERO);
        let gate = Arc::clone(&state.gate);
        let files = Arc::clone(&state.files);
        std::thread::spawn(move || watch_areas(&gate, &files));
    }
}

/* ---------- Commands ---------- */

/// A query over the areas' knowledge (at most 200 results).
#[tauri::command]
pub async fn search_knowledge(
    query: SearchQuery,
    state: State<'_, AppState>,
) -> CortexResult<SearchResults> {
    ensure_started(&state);
    // Bot memories have no watcher: their stamps are compared at every search (a few stats).
    state.search.touch_memories();
    let index: KnowledgeIndex = state.search.clone();
    blocking(move || index.search(&query)).await
}

#[tauri::command]
pub fn knowledge_index_status(state: State<'_, AppState>) -> IndexStatus {
    ensure_started(&state);
    state.search.status()
}

/// Stops the running build (what is indexed stays searchable).
#[tauri::command]
pub fn cancel_knowledge_index(state: State<'_, AppState>) -> IndexStatus {
    state.search.cancel()
}

/// After a cancel: checks everything again, rereading only what changed.
#[tauri::command]
pub fn resume_knowledge_index(state: State<'_, AppState>) -> IndexStatus {
    ensure_started(&state);
    state.search.resume()
}
