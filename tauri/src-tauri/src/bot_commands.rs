//! Bot IPC commands (T5). Every change emits `bots-changed` (the UI rereads the list).

use crate::bots::mcp::Proposal;
use crate::bots::memory::MemoryView;
use crate::bots::model::{capabilities, BotConfig, BotDraft, BotView, BotsLoad, Capability};
use crate::bots::runner::{ProjectQueue, RequestOutcome};
use crate::bots::soul::{SoulProposal, SoulVersion};
use crate::bots::store::BotTemplate;
use crate::bots::{memory, soul};
use crate::error::{CortexError, CortexResult};
use crate::tasks::Task;
use crate::AppState;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

fn changed(app: &AppHandle) {
    let _ = app.emit("bots-changed", ());
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> CortexResult<T> + Send + 'static,
) -> CortexResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| CortexError::Io(format!("operation interrupted: {e}")))?
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotUpdate {
    pub bot: BotView,
    /// E.g. «Codex: «Accept edits» is not verified yet, the bot switches to «Ask».»
    pub notice: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotTasks {
    pub received: Vec<Task>,
    pub sent: Vec<Task>,
}

#[tauri::command]
pub fn list_bots(state: State<'_, AppState>) -> BotsLoad {
    state.bots.list()
}

#[tauri::command]
pub fn get_bot(id: String, state: State<'_, AppState>) -> CortexResult<BotView> {
    state.bots.view(&id)
}

#[tauri::command]
pub fn bot_templates() -> Vec<BotTemplate> {
    crate::bots::store::templates()
}

#[tauri::command]
pub fn bot_draft_from_words(text: String) -> BotDraft {
    crate::bots::store::draft_from_words(&text)
}

#[tauri::command]
pub fn bot_capabilities() -> Vec<Capability> {
    capabilities()
}

#[tauri::command]
pub fn create_bot(
    draft: BotDraft,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<BotView> {
    let v = state.bots.create(draft)?;
    // T18b: a new bot's MCP scope follows the default policy now (never changed later by it).
    let _ = state.mcp.register_agent(
        &crate::mcp_registry::bot_key(&v.config.id),
        crate::mcp_registry::AgentOrigin::Own,
    );
    changed(&app);
    Ok(v)
}

#[tauri::command]
pub fn update_bot(
    id: String,
    config: BotConfig,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<BotUpdate> {
    let (bot, notice) = state.bots.update(&id, config)?;
    changed(&app);
    Ok(BotUpdate { bot, notice })
}

#[tauri::command]
pub fn bot_raw(id: String, state: State<'_, AppState>) -> CortexResult<String> {
    state.bots.store.raw(&id)
}

#[tauri::command]
pub fn write_bot_raw(
    id: String,
    text: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<BotView> {
    let v = state.bots.write_raw(&id, &text)?;
    changed(&app);
    Ok(v)
}

#[tauri::command]
pub fn set_bot_flags(
    id: String,
    pinned: Option<bool>,
    paused: Option<bool>,
    archived: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<BotView> {
    let v = state.bots.set_flags(&id, pinned, paused, archived)?;
    changed(&app);
    Ok(v)
}

#[tauri::command]
pub fn duplicate_bot(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<BotView> {
    let v = state.bots.duplicate(&id)?;
    // T18b: the copy keeps the original's MCP scope (no wider, no narrower).
    let scope = state.mcp.scope(&crate::mcp_registry::bot_key(&id));
    let _ = state
        .mcp
        .set_scope(&crate::mcp_registry::bot_key(&v.config.id), scope);
    changed(&app);
    Ok(v)
}

/// Delete: the folder goes to the Trash. Returns where it went.
#[tauri::command]
pub async fn delete_bot(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<String> {
    let bots = Arc::clone(&state.bots);
    let key = crate::mcp_registry::bot_key(&id);
    let r = blocking(move || bots.delete(&id)).await?;
    let _ = state.mcp.forget_agent(&key);
    changed(&app);
    Ok(r)
}

#[tauri::command]
pub fn set_bot_enabled(
    bot_id: String,
    project_id: String,
    enabled: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<BotView> {
    let v = state.bots.set_enabled(&bot_id, &project_id, enabled)?;
    changed(&app);
    Ok(v)
}

/// Global «Pause bots»: no schedule starts (running runs finish).
#[tauri::command]
pub fn set_bots_paused(
    paused: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<BotsLoad> {
    state.bots.set_paused_all(paused)?;
    changed(&app);
    Ok(state.bots.list())
}

#[tauri::command]
pub async fn run_bot_now(
    id: String,
    prompt: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<RequestOutcome> {
    let bots = Arc::clone(&state.bots);
    let r = blocking(move || bots.run_now(&id, prompt)).await;
    changed(&app);
    r
}

#[tauri::command]
pub fn stop_bot(id: String, app: AppHandle, state: State<'_, AppState>) {
    state.bots.stop_bot(&id);
    changed(&app);
}

#[tauri::command]
pub fn bot_logs(id: String, state: State<'_, AppState>) -> Vec<String> {
    state.bots.store.logs(&id)
}

#[tauri::command]
pub fn soul_history(id: String, state: State<'_, AppState>) -> CortexResult<Vec<SoulVersion>> {
    Ok(soul::history(&state.bots.store.dir(&id)?))
}

#[tauri::command]
pub fn soul_version(id: String, n: u32, state: State<'_, AppState>) -> CortexResult<String> {
    soul::read_version(&state.bots.store.dir(&id)?, n)
}

#[tauri::command]
pub fn restore_soul(
    id: String,
    n: u32,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<String> {
    let t = soul::restore(&state.bots.store, &state.bots.store.dir(&id)?, n)?;
    changed(&app);
    Ok(t)
}

#[tauri::command]
pub fn soul_proposal(id: String, state: State<'_, AppState>) -> CortexResult<Option<SoulProposal>> {
    Ok(soul::proposal(&state.bots.store.dir(&id)?))
}

#[tauri::command]
pub fn apply_soul_proposal(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<String> {
    let t = soul::apply_proposal(&state.bots.store, &state.bots.store.dir(&id)?)?;
    changed(&app);
    Ok(t)
}

#[tauri::command]
pub fn discard_soul_proposal(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    soul::discard_proposal(&state.bots.store, &state.bots.store.dir(&id)?)?;
    changed(&app);
    Ok(())
}

#[tauri::command]
pub fn bot_memory(id: String, state: State<'_, AppState>) -> CortexResult<MemoryView> {
    Ok(memory::view(&state.bots.store.dir(&id)?))
}

#[tauri::command]
pub fn write_bot_memory(
    id: String,
    text: String,
    state: State<'_, AppState>,
) -> CortexResult<MemoryView> {
    let bot = state.bots.store.get(&id)?;
    memory::write(&state.bots.store, &state.hub, &bot, &text)?;
    Ok(memory::view(&state.bots.store.dir(&id)?))
}

#[tauri::command]
pub fn approve_memory(
    id: String,
    entry_id: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<MemoryView> {
    let bot = state.bots.store.get(&id)?;
    memory::approve(&state.bots.store, &state.hub, &bot, entry_id.as_deref())?;
    changed(&app);
    Ok(memory::view(&state.bots.store.dir(&id)?))
}

#[tauri::command]
pub fn reject_memory(
    id: String,
    entry_id: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<MemoryView> {
    let bot = state.bots.store.get(&id)?;
    memory::reject(&state.bots.store, &state.hub, &bot, entry_id.as_deref())?;
    changed(&app);
    Ok(memory::view(&state.bots.store.dir(&id)?))
}

#[tauri::command]
pub fn undo_memory(
    id: String,
    entry_id: String,
    state: State<'_, AppState>,
) -> CortexResult<MemoryView> {
    let bot = state.bots.store.get(&id)?;
    memory::undo(&state.bots.store, &bot, &entry_id)?;
    Ok(memory::view(&state.bots.store.dir(&id)?))
}

#[tauri::command]
pub fn bot_tasks(id: String, state: State<'_, AppState>) -> BotTasks {
    BotTasks {
        received: state.bots.tasks.received(&id),
        sent: state.bots.tasks.sent(&id),
    }
}

/// «Assign to…»: a task from the user to a bot.
#[tauri::command]
pub async fn assign_task(
    bot_id: String,
    title: String,
    body: String,
    project_id: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<Task> {
    let bots = Arc::clone(&state.bots);
    let t = blocking(move || bots.assign(&bot_id, &title, &body, project_id.as_deref())).await?;
    changed(&app);
    Ok(t)
}

#[tauri::command]
pub fn bot_proposals(id: String, state: State<'_, AppState>) -> CortexResult<Vec<Proposal>> {
    Ok(crate::bots::mcp::proposals(&state.bots.store.dir(&id)?).items)
}

/// «Concurrent bots: N of M · queued: K» for a project.
#[tauri::command]
pub fn project_bot_queue(project_id: String, state: State<'_, AppState>) -> ProjectQueue {
    state.bots.runner.project_queue(&project_id)
}

#[tauri::command]
pub fn set_project_max_bots(
    project_id: String,
    max: u32,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<ProjectQueue> {
    state.bots.store.set_max_concurrent(&project_id, max)?;
    state.bots.runner.pump();
    changed(&app);
    Ok(state.bots.runner.project_queue(&project_id))
}
