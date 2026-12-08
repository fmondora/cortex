//! T23b: the app's side of Cortex ([`AppCortexHost`]: the same backend the UI uses) and its IPC
//! commands: the actions of a chat, Undo, Create / Cancel of a note waiting for its confirmation, and
//! «Cortex may act here» per area.

use crate::bots::mcp::{BotHost, HostProject};
use crate::chat::store::ProjectRef;
use crate::cortex_agent::{
    ActionView, AreaFile, BotRef, Choice, Cortex, CortexHost, CortexOpen, PipelineRef, UiContext,
};
use crate::error::CortexResult;
use crate::files::AreaFiles;
use crate::gate::WriteGate;
use crate::AppState;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::State;

/// Where Cortex's events go (`cortex-open`, `cortex-action`): set once the window exists.
pub type Emit = Arc<dyn Fn(&str, Value) + Send + Sync>;

pub struct AppCortexHost {
    pub gate: Arc<WriteGate>,
    pub pins: Arc<crate::pins::PinStore>,
    pub files: Arc<crate::files::FilesService>,
    pub index: crate::search::KnowledgeIndex,
    pub bots: Arc<crate::bots::store::BotStore>,
    pub pipelines: Arc<crate::pipeline::PipelineService>,
    pub ui_state: Arc<crate::app_state::StateStore>,
    pub status: Arc<crate::bot_host::AppHost>,
    pub emit: Mutex<Option<Emit>>,
}

impl AppCortexHost {
    fn send(&self, event: &str, payload: Value) {
        let e = self.emit.lock().ok().and_then(|g| g.clone());
        if let Some(e) = e {
            e(event, payload);
        }
    }
}

impl CortexHost for AppCortexHost {
    fn data_dir(&self) -> PathBuf {
        self.gate.path()
    }

    fn areas(&self) -> Vec<HostProject> {
        crate::projects::load(&self.gate.path(), false)
            .projects
            .into_iter()
            .map(|p| HostProject {
                id: p.id.to_uppercase(),
                name: p.name,
                root_path: p.root_path,
                missing: p.missing,
            })
            .collect()
    }

    fn cortex_off(&self) -> Vec<String> {
        self.pins.cortex_off()
    }

    fn writable(&self) -> bool {
        self.gate.check().is_ok()
    }

    fn files(&self, area: &ProjectRef) -> Vec<AreaFile> {
        self.files
            .area_entries(area)
            .map(|entries| {
                entries
                    .iter()
                    .map(|e| AreaFile {
                        path: e.path.clone(),
                        title: e.title.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn title_hits(&self, area_id: &str, query: &str) -> Vec<Choice> {
        let q = crate::search::SearchQuery {
            query: query.to_string(),
            areas: Some(vec![area_id.to_uppercase()]),
            groups: Some(vec![crate::search::SearchGroup::Notes]),
            limit: Some(20),
        };
        self.index
            .search(&q)
            .map(|r| {
                r.hits
                    .into_iter()
                    .filter(|h| h.line.is_none())
                    .filter_map(|h| {
                        h.item_ref.strip_prefix("file:").map(|p| Choice {
                            path: p.to_string(),
                            title: h.title.clone(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn pins(&self, area_id: &str) -> Vec<String> {
        self.pins.get(area_id).paths
    }

    fn pin(&self, area: &ProjectRef, path: &str, index: Option<usize>) -> CortexResult<()> {
        self.pins.pin(area, path, index).map(|_| ())
    }

    fn unpin(&self, area_id: &str, path: &str) -> CortexResult<()> {
        self.pins.unpin(area_id, path).map(|_| ())
    }

    fn create_note(
        &self,
        area: &ProjectRef,
        dir: &str,
        title: &str,
        body: &str,
    ) -> CortexResult<String> {
        self.files.create_note(area, dir, title, body)
    }

    fn open(&self, ev: &CortexOpen) {
        self.send(
            "cortex-open",
            serde_json::to_value(ev).unwrap_or(Value::Null),
        );
    }

    fn action(&self, v: &ActionView) {
        self.send(
            "cortex-action",
            serde_json::to_value(v).unwrap_or(Value::Null),
        );
    }

    fn bots(&self) -> Vec<BotRef> {
        self.bots
            .list()
            .into_iter()
            .filter(|(_, c)| !c.archived)
            .map(|(_, c)| BotRef {
                id: c.id.to_uppercase(),
                name: c.name,
                enabled_projects: c.enabled_projects,
            })
            .collect()
    }

    fn pipelines(&self, area: &ProjectRef) -> Vec<PipelineRef> {
        self.pipelines
            .list(std::path::Path::new(&area.root_path), &area.id)
            .into_iter()
            .map(|p| PipelineRef {
                id: p.id,
                name: p.name,
            })
            .collect()
    }

    fn project_status(&self, project_id: &str) -> CortexResult<Value> {
        self.status.project_status(project_id)
    }

    fn knowledge(&self) -> Option<crate::search::KnowledgeIndex> {
        Some(self.index.clone())
    }

    fn trash_dir(&self) -> Option<PathBuf> {
        crate::bots::store::BotStoreConfig::from_env().trash_dir
    }

    fn ui_context(&self) -> UiContext {
        let s = self.ui_state.snapshot();
        let area_id = s
            .location
            .filter(|l| l.kind == crate::app_state::LocationKind::Project)
            .and_then(|l| l.id)
            .map(|id| id.to_uppercase());
        let note = area_id.as_ref().and_then(|id| {
            s.projects
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(id))
                .and_then(|(_, p)| p.file.clone())
        });
        UiContext { area_id, note }
    }
}

/* ---------- IPC ---------- */

/// The Cortex actions of a chat, oldest first (the transcript's lines and their Undo state).
#[tauri::command]
pub fn cortex_actions(chat_id: String, state: State<'_, AppState>) -> Vec<ActionView> {
    state.cortex.actions(&chat_id)
}

/// Undo of a Cortex action (the transcript's link, the toast).
#[tauri::command]
pub async fn cortex_undo(
    action_id: String,
    state: State<'_, AppState>,
) -> CortexResult<ActionView> {
    let c: Arc<Cortex> = Arc::clone(&state.cortex);
    crate::blocking(move || c.undo(&action_id)).await
}

/// «Create» (`create: true`) or «Cancel» on a note Cortex proposed.
#[tauri::command]
pub async fn cortex_confirm(
    action_id: String,
    create: bool,
    state: State<'_, AppState>,
) -> CortexResult<ActionView> {
    let c: Arc<Cortex> = Arc::clone(&state.cortex);
    crate::blocking(move || c.confirm(&action_id, create)).await
}

/// The areas where «Cortex may act here» is off.
#[tauri::command]
pub fn cortex_off_areas(state: State<'_, AppState>) -> Vec<String> {
    state.pins.cortex_off()
}

/// «Cortex may act here» for an area (on by default).
#[tauri::command]
pub fn set_cortex_allowed(
    project_id: String,
    allowed: bool,
    state: State<'_, AppState>,
) -> CortexResult<Vec<String>> {
    state.project(&project_id)?;
    state.pins.set_cortex_allowed(&project_id, allowed)
}
