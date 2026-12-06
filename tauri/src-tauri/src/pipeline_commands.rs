//! Pipeline IPC commands (T7). Reads and runs happen off the UI thread; every run that changes emits
//! `pipelines-changed { projectId, pipelineId, runId }` (and the `Channel` of whoever started it
//! receives the whole view of the run).

use crate::agentic::scan;
use crate::error::{CortexError, CortexResult};
use crate::pipeline::infer::{self, BotBrief, InferProgress, Proposal};
use crate::pipeline::model::{self, Issue, Pipeline, Question};
use crate::pipeline::notary::NotaryCheck;
use crate::pipeline::run::{self, RunView, StopToken};
use crate::pipeline::{PipelineSummary, PipelineView, SaveOutcome};
use crate::running::Starter;
use crate::{blocking, AppState};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::State;

fn root(state: &AppState, project_id: &str) -> CortexResult<PathBuf> {
    if crate::bots::place_bot_id(project_id).is_some() {
        return Err(CortexError::NotAvailable(
            "Pipelines live in projects, not in bot folders.".into(),
        ));
    }
    let p = state.project(project_id)?;
    Ok(PathBuf::from(p.root_path))
}

#[tauri::command]
pub async fn list_pipelines(
    project_id: String,
    state: State<'_, AppState>,
) -> CortexResult<Vec<PipelineSummary>> {
    let root = root(&state, &project_id)?;
    let svc = Arc::clone(&state.pipelines);
    blocking(move || Ok(svc.list(&root, &project_id))).await
}

#[tauri::command]
pub async fn load_pipeline(
    project_id: String,
    pipeline_id: String,
    state: State<'_, AppState>,
) -> CortexResult<PipelineView> {
    let root = root(&state, &project_id)?;
    let svc = Arc::clone(&state.pipelines);
    blocking(move || svc.load(&root, &project_id, &pipeline_id)).await
}

#[tauri::command]
pub async fn load_run(
    project_id: String,
    pipeline_id: String,
    run_id: String,
    state: State<'_, AppState>,
) -> CortexResult<RunView> {
    let root = root(&state, &project_id)?;
    let svc = Arc::clone(&state.pipelines);
    blocking(move || svc.load_run(&root, &pipeline_id, &run_id)).await
}

/// Saves a pipeline (the accepted «Read with AI» proposal too): always validated.
#[tauri::command]
pub async fn save_pipeline(
    project_id: String,
    pipeline: Pipeline,
    expected_hash: Option<String>,
    spec: Option<String>,
    questions: Option<Vec<Question>>,
    state: State<'_, AppState>,
) -> CortexResult<SaveOutcome> {
    let root = root(&state, &project_id)?;
    let svc = Arc::clone(&state.pipelines);
    blocking(move || {
        svc.save(
            &root,
            &pipeline,
            expected_hash.as_deref(),
            spec.as_deref(),
            questions.as_deref(),
        )
    })
    .await
}

/// A pipeline's problems (the proposal edited by hand, before Accept).
#[tauri::command]
pub async fn validate_pipeline(
    project_id: String,
    pipeline: Pipeline,
    questions: Option<Vec<Question>>,
    state: State<'_, AppState>,
) -> CortexResult<Vec<Issue>> {
    let root = root(&state, &project_id)?;
    // As at start: only the bots enabled on this project and not archived.
    let bots: Vec<String> = state
        .bots
        .list()
        .bots
        .into_iter()
        .filter(|b| b.config.is_enabled_on(&project_id) && !b.config.archived)
        .map(|b| b.config.id)
        .collect();
    blocking(move || {
        let agents = run::agent_definitions(&root, scan::app_plugins_dir().as_deref())
            .into_keys()
            .collect();
        let mut issues = model::validate(
            &pipeline,
            &model::Known {
                agents: Some(agents),
                bots: Some(bots),
            },
        );
        if let Some(qs) = questions {
            issues.extend(model::validate_questions(&pipeline, &qs));
        }
        Ok(issues)
    })
    .await
}

/// Starts a run of what the user saw: `expected_hash` is the fingerprint of `pipeline.json` of the
/// confirmed view (commands included); if the file changed in the meantime, `conflict`.
#[tauri::command]
pub async fn start_run(
    project_id: String,
    pipeline_id: String,
    expected_hash: Option<String>,
    on_event: Channel<RunView>,
    state: State<'_, AppState>,
) -> CortexResult<RunView> {
    let root = root(&state, &project_id)?;
    let engine = Arc::clone(&state.pipelines.engine);
    blocking(move || {
        let sink: run::Sink = Arc::new(move |v: &RunView| {
            let _ = on_event.send(v.clone());
        });
        engine.start_checked(
            &project_id,
            &root,
            &pipeline_id,
            Starter::User,
            Some(sink),
            expected_hash.as_deref(),
        )
    })
    .await
}

#[tauri::command]
pub async fn stop_run(run_id: String, state: State<'_, AppState>) -> CortexResult<RunView> {
    let engine = Arc::clone(&state.pipelines.engine);
    blocking(move || engine.stop(&run_id)).await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GateDecision {
    Approve,
    Reject,
}

#[tauri::command]
pub async fn gate_decision(
    run_id: String,
    gate_id: String,
    decision: GateDecision,
    note: Option<String>,
    state: State<'_, AppState>,
) -> CortexResult<RunView> {
    let engine = Arc::clone(&state.pipelines.engine);
    blocking(move || {
        engine.decide(
            &run_id,
            &gate_id,
            decision == GateDecision::Approve,
            note.as_deref(),
        )
    })
    .await
}

/// Answers a question of questions.md; `answer` absent = «Keep the default».
#[tauri::command]
pub async fn answer_question(
    project_id: String,
    pipeline_id: String,
    question_id: String,
    answer: Option<String>,
    state: State<'_, AppState>,
) -> CortexResult<Vec<Question>> {
    let root = root(&state, &project_id)?;
    let svc = Arc::clone(&state.pipelines);
    blocking(move || {
        let now = crate::chat::model::iso_ms::format(&crate::chat::model::now());
        svc.answer(
            &root,
            &project_id,
            &pipeline_id,
            &question_id,
            answer.as_deref(),
            &now,
        )
    })
    .await
}

#[tauri::command]
pub async fn verify_notary(
    project_id: String,
    pipeline_id: String,
    run_id: String,
    state: State<'_, AppState>,
) -> CortexResult<NotaryCheck> {
    let root = root(&state, &project_id)?;
    let svc = Arc::clone(&state.pipelines);
    blocking(move || svc.verify(&root, &pipeline_id, &run_id)).await
}

/// «Read with AI»: inventory from the T6 map and a read-only agent turn that proposes a pipeline.
/// No file written: the proposal is accepted with `save_pipeline`.
#[tauri::command]
pub async fn infer_pipeline(
    project_id: String,
    on_progress: Channel<InferProgress>,
    state: State<'_, AppState>,
) -> CortexResult<Proposal> {
    let root = root(&state, &project_id)?;
    let svc = Arc::clone(&state.pipelines);
    let all_bots = state.bots.list().bots;
    let bots_known: Vec<String> = all_bots
        .iter()
        .filter(|b| b.config.is_enabled_on(&project_id) && !b.config.archived)
        .map(|b| b.config.id.clone())
        .collect();
    let briefs: Vec<BotBrief> = all_bots
        .into_iter()
        .filter(|b| b.config.is_enabled_on(&project_id) && !b.config.archived)
        .map(|b| BotBrief {
            id: b.config.id,
            name: b.config.name,
            role: b.config.role,
        })
        .collect();
    blocking(move || {
        let map = scan::scan(&root, &project_id, &scan::ScanOptions::for_app(false))?;
        let (read, inv) = infer::inventory(&map, &briefs);
        let total = read.len() as u32;
        for (i, path) in read.iter().enumerate() {
            let _ = on_progress.send(InferProgress::Reading {
                path: path.clone(),
                done: i as u32 + 1,
                total,
            });
        }
        let existing: Vec<Pipeline> = svc
            .list(&root, &project_id)
            .iter()
            .filter_map(|s| {
                let pdir = run::checked_pipeline_dir(&root, &s.id).ok()?;
                crate::pipeline::load_file(&pdir)
                    .ok()
                    .filter(|p| p.id == s.id)
            })
            .collect();
        let _ = on_progress.send(InferProgress::Asking);
        let prompt = infer::prompt(&map, &inv, &existing);
        let r = infer::ask(&svc.exec, &root, &project_id, prompt, &StopToken::new());
        let _ = on_progress.send(InferProgress::Done);
        if !r.ok {
            return Err(CortexError::Conflict(format!(
                "The reading failed: {}",
                r.error.unwrap_or_else(|| "turn failed".into())
            )));
        }
        Ok(infer::build(
            &r.text,
            read,
            inv,
            &existing,
            Some(bots_known),
        ))
    })
    .await
}
