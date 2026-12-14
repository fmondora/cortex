//! Cortex Tauri: data folder, instance lock, projects, settings, themes (T0); project chats with Claude
//! Code, write lock per folder, file watching (T1); terminals in the PTY, agent registry and Sessions on
//! git worktrees (T2); unified Attention, «Running now», full Settings and custom themes (T3); files and
//! notes (T4); bots as folders (T5); map of the agentic system (T6); pick up where you left off (T11,
//! `app_state.rs`, `window_geometry.rs`).

pub mod agentic;
pub mod agentic_commands;
pub mod agents;
pub mod app_settings;
pub mod app_state;
pub mod area_agents_smoke;
pub mod area_icons;
pub mod areas_file;
pub mod ask;
pub mod attentions;
pub mod bot_commands;
pub mod bot_host;
pub mod bots;
pub mod chat;
pub mod chat_terminal;
pub mod checks;
pub mod claude_session;
pub mod cortex_agent;
pub mod cortex_commands;
pub mod data_dir;
pub mod engine_smoke;
pub mod error;
pub mod files;
pub mod gate;
pub mod hub;
pub mod instance;
pub mod json_io;
pub mod knowledge;
pub mod knowledge_snapshots;
pub mod launch;
pub mod lock;
pub mod mcp_commands;
pub mod mcp_registry;
pub mod menu;
pub mod owned;
pub mod passaggio;
pub mod pins;
pub mod pipeline;
pub mod pipeline_commands;
pub mod pipeline_host;
pub mod platform;
pub mod projects;
pub mod pty;
pub mod resume_smoke;
pub mod running;
pub mod schedule_smoke;
pub mod search;
pub mod search_commands;
pub mod seed;
pub mod sessions;
pub mod settings;
pub mod smoke;
pub mod starter_names;
pub mod tasks;
pub mod terminal;
pub mod themes;
pub mod triage;
pub mod triage_commands;
pub mod updates;
pub mod verify;
pub mod watcher;
pub mod window_geometry;
pub mod writes_smoke;

use agents::{AgentInfo, AgentKind};
use app_settings::{FullSettings, FullSettingsPatch};
use attentions::{Attention, AttentionAction, AttentionsLoad};
use chat::model::{ChatMode, ChatSummary, ChatWorkspace, Conversation};
use chat::permissions::Suggestion;
use chat::store::{
    ChatConfig, ChatEvent, ChatIndex, ChatStore, CreateChatOpts, EventSink, GrantScope,
    PermissionGrant, ProjectRef,
};
use data_dir::{DataDirInfo, EnvSnapshot, SystemProbe};
use error::{CortexError, CortexResult};
use gate::WriteGate;
use hub::{Focus, Hub};
use instance::InstanceLock;
use lock::{EditLock, LockOwner};
use projects::{Project, ProjectsLoad};
use running::RunningItem;
use serde::{Deserialize, Serialize};
use sessions::diff::SessionDiff;
use sessions::store::{ApproveResult, SessionLogEvent, SessionView};
use settings::{AppSettings, AppSettingsPatch};
use smoke::{SmokeLine, SmokeReport};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};
use terminal::{TerminalInfo, TerminalProgram, TerminalSettings};
use themes::{ThemeMeta, ThemesLoad};

/// Everything the first paint needs, in a single round trip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootInfo {
    pub app_version: String,
    pub data_dir: DataDirInfo,
    pub projects: ProjectsLoad,
    pub settings: AppSettings,
    pub settings_warning: Option<String>,
    pub themes: Vec<ThemeMeta>,
    /// True with `CORTEX_SMOKE`: the frontend calls `smoke_report` after the first render.
    pub smoke: bool,
    /// `chat`, `terminal` or `session` with `CORTEX_SMOKE=<mode>` (debug builds only): the live runs.
    pub smoke_mode: Option<String>,
    /// T11: dove eri rimasto (`tauri-state.json`, o la migrazione da `lastLocation`).
    pub state: app_state::AppStateFile,
    pub state_warning: Option<String>,
    /// T11: the data folder is under `/tmp`, `/private/tmp` or `$TMPDIR`.
    pub temp_data_dir: bool,
    /// T27d: the system, for shortcuts and paths (`windows`, `linux`); absent on macOS, the
    /// frontend's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
}

pub struct AppState {
    pub gate: Arc<WriteGate>,
    pub lock: Mutex<Option<InstanceLock>>,
    /// Who turned on writing to the real folder at startup (T8).
    pub write_source: Option<passaggio::WriteSource>,
    pub settings: Mutex<AppSettings>,
    pub settings_warning: Option<String>,
    pub smoke: bool,
    pub smoke_mode: Option<String>,
    pub smoke_done: Arc<AtomicBool>,
    /// The first warning about `projects.json` (e.g. moved to a backup) stays for the whole session.
    pub projects_warning: Mutex<Option<String>>,
    pub chats: Arc<ChatStore>,
    pub watcher: Mutex<Option<notify::RecommendedWatcher>>,
    pub agents: Arc<agents::AgentStore>,
    pub terminals: Arc<terminal::TerminalStore>,
    pub sessions: Arc<sessions::store::SessionStore>,
    /// Attention, «Running» and what is on screen (T3).
    pub hub: Arc<Hub>,
    /// Scheda File: scansioni, osservatori, note aperte (T4).
    pub files: Arc<files::FilesService>,
    /// Saving the notes before exiting (T4): requested only once.
    pub flush: Arc<FlushOnExit>,
    /// Bot, compiti, orari (T5).
    pub bots: Arc<bots::BotsService>,
    /// Agentic cooperation pipelines (T7).
    pub pipelines: Arc<pipeline::PipelineService>,
    /// T10a: chat and terminal on the same Claude session.
    pub chat_terminals: Arc<chat_terminal::ChatTerminals>,
    /// T11: state of the window and of the places, coalesced writes.
    pub ui_state: Arc<app_state::StateStore>,
    /// T11: the window opened with the saved geometry (`None` = there was none).
    pub window_restored: Mutex<Option<bool>>,
    /// T16a: the Notes pane is visible, so ⌘W closes its active tab, not the window.
    pub notes_tabs: AtomicBool,
    /// T16a: File › Close Tab / Close Window (its text follows `notes_tabs`).
    pub close_item: Mutex<Option<tauri::menu::MenuItem<tauri::Wry>>>,
    /// T18b: the MCP registry (and the agents' MCP scope) and the MCP call log.
    pub mcp: Arc<mcp_registry::McpRegistry>,
    pub mcp_log: Arc<mcp_registry::log::McpLog>,
    /// T18c: the local search index (`knowledge-index.sqlite`).
    pub search: search::KnowledgeIndex,
    /// T20b: the «To triage» items and the tasks they become.
    pub triage: Arc<triage::TriageService>,
    /// T21a: the launch work (index, triage) waits for the first screen.
    pub launch: Arc<launch::Launch>,
    /// T23a: the pinned notes of the areas (`tauri-areas.json`), their only writer.
    pub pins: Arc<pins::PinStore>,
    /// T23b: Cortex as an agent (its tools, action log, Undo) and the Cortex chat.
    pub cortex: Arc<cortex_agent::Cortex>,
    pub cortex_chats: Arc<ChatStore>,
    pub cortex_host: Arc<cortex_commands::AppCortexHost>,
    /// T25a: in-app updates (inert without a key).
    pub updates: Arc<updates::Updates>,
    /// T32a: where ⌘V of files is read: the general pasteboard (a debug smoke's private one).
    pub pasteboard: Arc<dyn chat::pasteboard::Pasteboard>,
}

/// On exit the WebView saves the modified notes (`flushAll`) before the window goes away: Rust holds
/// the close, emits `flush-files` and waits for `files_flushed`, at most [`FLUSH_TIMEOUT`]. Like
/// `willTerminateNotification` in the Swift app.
#[derive(Default)]
pub struct FlushOnExit {
    started: AtomicBool,
    done: Mutex<bool>,
    cv: std::sync::Condvar,
}

pub const FLUSH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

impl FlushOnExit {
    /// `true` the first time: whoever receives it holds the close and asks for the save.
    pub fn begin(&self) -> bool {
        !self.started.swap(true, Ordering::SeqCst)
    }

    pub fn finished(&self) {
        if let Ok(mut d) = self.done.lock() {
            *d = true;
        }
        self.cv.notify_all();
    }

    /// Waits for the save to end (or the maximum time). `true` if it arrived.
    pub fn wait(&self, limit: std::time::Duration) -> bool {
        let Ok(guard) = self.done.lock() else {
            return false;
        };
        self.cv
            .wait_timeout_while(guard, limit, |d| !*d)
            .map(|(d, _)| *d)
            .unwrap_or(false)
    }
}

impl AppState {
    fn release_lock(&self) {
        if let Ok(mut guard) = self.lock.lock() {
            if let Some(mut lock) = guard.take() {
                let _ = lock.release();
            }
        }
    }

    fn data(&self) -> DataDirInfo {
        self.gate.info()
    }

    fn load_projects(&self) -> ProjectsLoad {
        let data = self.data();
        let mut res = projects::load(&data.path, self.gate.check().is_ok());
        if let Ok(mut sticky) = self.projects_warning.lock() {
            match (&res.warning, sticky.as_ref()) {
                (Some(w), _) => *sticky = Some(w.clone()),
                (None, Some(w)) => res.warning = Some(w.clone()),
                (None, None) => {}
            }
        }
        res
    }

    fn project(&self, id: &str) -> CortexResult<ProjectRef> {
        self.project_full(id).map(|p| ProjectRef {
            id: p.id.to_uppercase(),
            root_path: p.root_path,
        })
    }

    fn project_full(&self, id: &str) -> CortexResult<Project> {
        let data = self.data();
        projects::load(&data.path, false)
            .projects
            .into_iter()
            .find(|p| p.id.eq_ignore_ascii_case(id))
            .ok_or_else(|| CortexError::NotFound("Area not found.".into()))
    }

    /// A «place» with files and chats: a project, or a bot (`bot:<UUID>`, its folder).
    fn place(&self, id: &str) -> CortexResult<ProjectRef> {
        if let Some(bot) = bots::place_bot_id(id) {
            let dir = self.bots.store.dir(&bot)?;
            return Ok(ProjectRef {
                id: bots::place_id(&bot),
                root_path: dir.to_string_lossy().into_owned(),
            });
        }
        self.project(id)
    }

    /// A place's chats: the project's or the bot's (`bots/<slug>/chats`), or the Cortex chat's
    /// (`cortex/chats`, T23b).
    fn chat_target(&self, id: &str) -> CortexResult<(Arc<ChatStore>, ProjectRef)> {
        if id.eq_ignore_ascii_case(cortex_agent::PLACE)
            || id.eq_ignore_ascii_case(cortex_agent::OWNER)
        {
            return Ok((
                Arc::clone(&self.cortex_chats),
                ProjectRef {
                    id: cortex_agent::OWNER.into(),
                    root_path: cortex_agent::home(&self.data().path)
                        .to_string_lossy()
                        .into_owned(),
                },
            ));
        }
        if let Some(bot) = bots::place_bot_id(id) {
            let dir = self.bots.store.dir(&bot)?;
            return Ok((
                Arc::clone(&self.bots.chats),
                ProjectRef {
                    id: bot,
                    root_path: dir.to_string_lossy().into_owned(),
                },
            ));
        }
        Ok((Arc::clone(&self.chats), self.project(id)?))
    }

    fn lock_present(&self) -> bool {
        instance::lock_path(&self.data().path).exists()
    }
}

fn sink(channel: Channel<ChatEvent>) -> EventSink {
    Arc::new(move |e| {
        let _ = channel.send(e);
    })
}

/// PTY bytes to the view: raw `Channel` (an `ArrayBuffer` arrives in JS, no JSON).
fn bytes_sink(channel: Channel<InvokeResponseBody>) -> terminal::store::Sink {
    Arc::new(move |b| {
        let _ = channel.send(InvokeResponseBody::Raw(b));
    })
}

fn log_sink(channel: Channel<SessionLogEvent>) -> sessions::store::LogSink {
    Arc::new(move |e| {
        let _ = channel.send(e);
    })
}

/// Long work (git, agent detection, starting a process) off the UI thread.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> CortexResult<T> + Send + 'static,
) -> CortexResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| CortexError::Io(format!("operation interrupted: {e}")))?
}

/* ---------- T0 ---------- */

#[tauri::command]
fn boot_info(app: AppHandle, state: State<'_, AppState>) -> CortexResult<BootInfo> {
    let settings = state
        .settings
        .lock()
        .map_err(|_| CortexError::Io("settings state not available".into()))?
        .clone();
    let data = state.data();
    Ok(BootInfo {
        app_version: app.package_info().version.to_string(),
        projects: state.load_projects(),
        themes: themes::list(&data.path),
        data_dir: state.data(),
        settings,
        settings_warning: state.settings_warning.clone(),
        smoke: state.smoke,
        smoke_mode: state.smoke_mode.clone(),
        state: state.ui_state.snapshot(),
        state_warning: state.ui_state.warning(),
        temp_data_dir: data_dir::is_temporary(
            &data.path,
            std::env::var_os(platform::paths::TEMP_ENV_KEY)
                .map(std::path::PathBuf::from)
                .as_deref(),
        ),
        platform: platform::ui::FRONTEND_PLATFORM.map(str::to_string),
    })
}

/* ---------- T11: riparti da dove eri ---------- */

#[tauri::command]
fn load_state(state: State<'_, AppState>) -> app_state::AppStateFile {
    state.ui_state.snapshot()
}

/// Selection, tab, chat, file, terminal or Session changed: Rust coalesces the writes.
#[tauri::command]
fn update_state(patch: app_state::AppStatePatch, state: State<'_, AppState>) -> CortexResult<()> {
    state.ui_state.update(patch)
}

/// When a project opens, with «Reopen terminals that were alive» on: the terminals to reopen (newest
/// first, under the cap), removed from the list. Off: none. The UI starts them with `reopen_terminal`,
/// one by one with its grid; no process starts from here.
#[tauri::command]
fn take_live_terminals(
    project_id: String,
    state: State<'_, AppState>,
) -> CortexResult<Vec<String>> {
    let p = state.project(&project_id)?;
    Ok(take_live(&state.terminals, &state.ui_state, &p.id))
}

/// The logic of `take_live_terminals` (also for the tests).
pub fn take_live(
    terminals: &Arc<terminal::TerminalStore>,
    ui_state: &Arc<app_state::StateStore>,
    project_id: &str,
) -> Vec<String> {
    if !terminals.settings().reopen_live_terminals {
        return vec![];
    }
    let candidates = ui_state.live_terminals(project_id);
    let plan = terminals.live_resume_plan(project_id, &candidates);
    ui_state.consume_live(project_id, &plan);
    plan
}

/// «Show in Finder» for the data folder.
#[tauri::command]
fn reveal_data_dir(state: State<'_, AppState>) -> CortexResult<()> {
    let path = state.data().path;
    if !path.is_dir() {
        return Err(CortexError::NotFound(
            "The data folder does not exist.".into(),
        ));
    }
    platform::ui::reveal(&path).map_err(|e| CortexError::io(platform::ui::FILE_MANAGER, &e))
}

/// The window's current geometry, in points. Maximized or full screen keeps the «normal» position
/// and size from before; minimized is not saved.
fn window_geometry(
    w: &tauri::WebviewWindow,
    prev: Option<&app_state::WindowGeometry>,
) -> Option<app_state::WindowGeometry> {
    if w.is_minimized().unwrap_or(false) {
        return None;
    }
    let maximized = w.is_maximized().unwrap_or(false);
    let fullscreen = w.is_fullscreen().unwrap_or(false);
    if maximized || fullscreen {
        if let Some(p) = prev {
            return Some(app_state::WindowGeometry {
                maximized,
                fullscreen,
                ..p.clone()
            });
        }
    }
    let scale = w.scale_factor().ok()?;
    let pos = w.outer_position().ok()?.to_logical::<f64>(scale);
    let size = w.inner_size().ok()?.to_logical::<f64>(scale);
    Some(app_state::WindowGeometry {
        x: pos.x.round() as i32,
        y: pos.y.round() as i32,
        width: size.width.round().max(1.0) as u32,
        height: size.height.round().max(1.0) as u32,
        maximized,
        fullscreen,
    })
}

/// Saves the main window's geometry (coalesced like the rest of the state).
fn save_window_geometry(handle: &AppHandle) {
    let Some(w) = handle.get_webview_window("main") else {
        return;
    };
    let state = handle.state::<AppState>();
    if let Some(g) = window_geometry(&w, state.ui_state.window().as_ref()) {
        state.ui_state.set_window(g);
    }
}

/// The usable areas of the current screens and the main one's, in points.
fn screens(app: &tauri::App) -> (Vec<window_geometry::Rect>, Option<window_geometry::Rect>) {
    let rect = |m: &tauri::Monitor| {
        let s = m.scale_factor().max(0.1);
        let a = m.work_area();
        window_geometry::Rect {
            x: a.position.x as f64 / s,
            y: a.position.y as f64 / s,
            width: a.size.width as f64 / s,
            height: a.size.height as f64 / s,
        }
    };
    let all = app
        .available_monitors()
        .map(|l| l.iter().map(rect).collect())
        .unwrap_or_default();
    let primary = app.primary_monitor().ok().flatten().map(|m| rect(&m));
    (all, primary)
}

/* ---------- T8: handover to the real data ---------- */

#[tauri::command]
fn real_data_status(state: State<'_, AppState>) -> passaggio::RealDataStatus {
    let info = state.data();
    passaggio::status(&info.path, info.isolated, state.write_source)
}

/// «Write to real data» turned off from Settings › Data: marker with `enabled: false`, read-only at
/// once, instance lock released. It turns back on only with the handover script.
#[tauri::command]
fn disable_real_data_writing(
    state: State<'_, AppState>,
) -> CortexResult<passaggio::RealDataStatus> {
    let res = passaggio::disable_writing(&state.gate, state.write_source)?;
    state.release_lock();
    Ok(res)
}

#[tauri::command]
fn list_projects(state: State<'_, AppState>) -> ProjectsLoad {
    state.load_projects()
}

#[tauri::command]
fn set_settings(patch: AppSettingsPatch, state: State<'_, AppState>) -> CortexResult<AppSettings> {
    let mut current = state
        .settings
        .lock()
        .map_err(|_| CortexError::Io("settings state not available".into()))?;
    let mut next = current.clone();
    next.apply(patch);
    settings::save(&state.data().path, state.gate.check().is_ok(), &next)?;
    state.terminals.set_claude_renderer(next.claude_renderer);
    *current = next.clone();
    Ok(next)
}

#[tauri::command]
fn smoke_report(
    report: SmokeReport,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    if !state.smoke {
        return Err(CortexError::NotAvailable(
            "smoke_report is available only with CORTEX_SMOKE".into(),
        ));
    }
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let line = SmokeLine::ok(&state.data(), &report, state.lock_present());
    print_line(&line.to_line());
    // `CORTEX_SMOKE=idle` (T8, measurements; `riposo` still accepted): after the first paint the app
    // stays open, with the window hidden, to measure the idle RAM; whoever started it closes it.
    if !smoke::resting() {
        app.exit(0);
    }
    Ok(())
}

pub(crate) fn print_line(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/* ---------- Projects ---------- */

#[tauri::command]
fn add_project(path: String, app: AppHandle, state: State<'_, AppState>) -> CortexResult<Project> {
    let p = projects::add(&state.data().path, &state.gate, &path)?;
    let _ = app.emit("projects-changed", ());
    Ok(p)
}

#[tauri::command]
fn remove_project(id: String, app: AppHandle, state: State<'_, AppState>) -> CortexResult<()> {
    projects::remove(&state.data().path, &state.gate, &id)?;
    state.files.forget(&id);
    let _ = app.emit("projects-changed", ());
    Ok(())
}

#[tauri::command]
fn rename_project(
    id: String,
    name: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<Project> {
    let p = projects::rename(&state.data().path, &state.gate, &id, &name)?;
    let _ = app.emit("projects-changed", ());
    Ok(p)
}

#[tauri::command]
fn set_project_theme(
    id: String,
    theme_id: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<Project> {
    let p = projects::set_theme(&state.data().path, &state.gate, &id, theme_id)?;
    let _ = app.emit("projects-changed", ());
    Ok(p)
}

/* ---------- Chat ---------- */

#[tauri::command]
fn list_chats(project_id: String, state: State<'_, AppState>) -> CortexResult<ChatIndex> {
    let (chats, p) = state.chat_target(&project_id)?;
    Ok(chats.list(&p.id))
}

#[tauri::command]
fn load_chat(
    project_id: String,
    chat_id: String,
    state: State<'_, AppState>,
) -> CortexResult<Conversation> {
    let (chats, p) = state.chat_target(&project_id)?;
    chats.open(&p.id, &chat_id)
}

#[tauri::command]
fn create_chat(
    project_id: String,
    opts: Option<CreateChatOpts>,
    state: State<'_, AppState>,
) -> CortexResult<ChatSummary> {
    let (chats, p) = state.chat_target(&project_id)?;
    chats.create(&p, opts.unwrap_or_default())
}

#[tauri::command]
fn rename_chat(
    project_id: String,
    chat_id: String,
    title: String,
    state: State<'_, AppState>,
) -> CortexResult<ChatSummary> {
    let (chats, p) = state.chat_target(&project_id)?;
    chats.rename(&p.id, &chat_id, &title)
}

#[tauri::command]
fn archive_chat(
    project_id: String,
    chat_id: String,
    state: State<'_, AppState>,
) -> CortexResult<ChatSummary> {
    let (chats, p) = state.chat_target(&project_id)?;
    chats.archive_chat(&p.id, &chat_id)
}

#[tauri::command]
fn unarchive_chat(
    project_id: String,
    chat_id: String,
    state: State<'_, AppState>,
) -> CortexResult<ChatSummary> {
    let (chats, p) = state.chat_target(&project_id)?;
    chats.unarchive_chat(&p.id, &chat_id)
}

#[tauri::command]
fn duplicate_chat(
    project_id: String,
    chat_id: String,
    state: State<'_, AppState>,
) -> CortexResult<ChatSummary> {
    let (chats, p) = state.chat_target(&project_id)?;
    chats.duplicate(&p.id, &chat_id)
}

#[tauri::command]
fn set_chat_mode(
    project_id: String,
    chat_id: String,
    mode: ChatMode,
    confirm_main_folder_write: Option<bool>,
    state: State<'_, AppState>,
) -> CortexResult<ChatSummary> {
    let (chats, p) = state.chat_target(&project_id)?;
    chats.set_mode(
        &p.id,
        &chat_id,
        mode,
        confirm_main_folder_write.unwrap_or(false),
    )
}

/// T33: the area's main folder may host Full chats (its sidebar shows «Revoke»).
#[tauri::command]
fn chat_full_mode_confirmed(project_id: String, state: State<'_, AppState>) -> CortexResult<bool> {
    let p = state.project(&project_id)?;
    Ok(state.chats.full_mode_confirmed(&p.id))
}

/// T33: forgets the area's Full confirmation (the next Full on its main folder asks again).
#[tauri::command]
fn revoke_chat_full_mode(project_id: String, state: State<'_, AppState>) -> CortexResult<()> {
    let p = state.project(&project_id)?;
    state.chat_terminals.revoke_full_mode(&p.id).map(|_| ())
}

#[tauri::command]
fn set_chat_workspace(
    project_id: String,
    chat_id: String,
    workspace: ChatWorkspace,
    state: State<'_, AppState>,
) -> CortexResult<ChatSummary> {
    let (chats, p) = state.chat_target(&project_id)?;
    chats.set_workspace(&p.id, &chat_id, workspace)
}

#[tauri::command]
fn list_workspaces(
    project_id: String,
    state: State<'_, AppState>,
) -> CortexResult<Vec<ChatWorkspace>> {
    if bots::place_bot_id(&project_id).is_some()
        || project_id.eq_ignore_ascii_case(cortex_agent::PLACE)
    {
        return Ok(vec![ChatWorkspace::default()]);
    }
    let p = state.project(&project_id)?;
    Ok(sessions::available_workspaces(&state.data().path, &p.id))
}

/// T22f: `attachments` = files already copied into the chat's folder (`attach_files`,
/// `attach_pasted`), relative to the data folder. Absent: the turn as before.
#[tauri::command]
fn send_message(
    project_id: String,
    chat_id: String,
    text: String,
    attachments: Option<Vec<String>>,
    on_event: Channel<ChatEvent>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<String> {
    let (chats, p) = state.chat_target(&project_id)?;
    if let Some(bot) = bots::place_bot_id(&project_id) {
        // «From now on …»: a proposal to edit SOUL.md (Apply or Discard in the chat); never for an
        // «@cortex …» message.
        if let Ok(dir) = state.bots.store.dir(&bot) {
            if let Ok(Some(_)) =
                bots::soul::propose_from_chat_message(&state.bots.store, &dir, &text)
            {
                let _ = app.emit("bots-changed", ());
            }
        }
    }
    match attachments.filter(|a| !a.is_empty()) {
        Some(files) => chats.send_with_attachments(&p, &chat_id, &text, &files, sink(on_event)),
        None => chats.send(&p, &chat_id, &text, sink(on_event)),
    }
}

/* ---------- T22f: attachments ---------- */

/// Copies the chosen or dropped files (never moves them) into the chat's attachments folder.
#[tauri::command]
async fn attach_files(
    project_id: String,
    chat_id: String,
    paths: Vec<String>,
    state: State<'_, AppState>,
) -> CortexResult<chat::attachments::AttachOutcome> {
    let (chats, p) = state.chat_target(&project_id)?;
    blocking(move || chats.attach_files(&p, &chat_id, &paths)).await
}

/// T32a: ⌘V in a chat's composer. The page says only that a paste happened (and how many chips
/// already wait for Send); Rust reads the files on the pasteboard itself and copies them like a drop.
/// Both lists empty: no file on the pasteboard (the page then pastes the image bytes as before).
/// T32b: `names` = the file names the paste event showed (never a path): a pasteboard file not
/// named there is refused; the pasteboard is read on the main thread.
#[tauri::command]
async fn paste_attachments(
    project_id: String,
    chat_id: String,
    pending: Option<u32>,
    names: Option<Vec<String>>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<chat::attachments::AttachOutcome> {
    let (chats, p) = state.chat_target(&project_id)?;
    let board = MainThreadPasteboard {
        app,
        inner: Arc::clone(&state.pasteboard),
    };
    let pending = pending.unwrap_or(0) as usize;
    let names = names.unwrap_or_default();
    blocking(move || chats.paste_files(&p, &chat_id, &board, &names, pending)).await
}

/// T32b (L5): a pasteboard read on the main thread (AppKit does not document `NSPasteboard` as
/// thread safe); the caller, a blocking worker, waits for it.
struct MainThreadPasteboard {
    app: AppHandle,
    inner: Arc<dyn chat::pasteboard::Pasteboard>,
}

impl chat::pasteboard::Pasteboard for MainThreadPasteboard {
    fn read(&self) -> CortexResult<chat::pasteboard::PasteRead> {
        let unread = || CortexError::NotAvailable("The clipboard could not be read.".into());
        let (tx, rx) = std::sync::mpsc::channel();
        let inner = Arc::clone(&self.inner);
        self.app
            .run_on_main_thread(move || {
                let _ = tx.send(inner.read());
            })
            .map_err(|_| unread())?;
        rx.recv_timeout(std::time::Duration::from_secs(10))
            .map_err(|_| unread())?
    }
}

/// A pasted image (bytes, base64): saved as `pasted-<yyyyMMdd-HHmmss>.png` in the chat's folder.
#[tauri::command]
async fn attach_pasted(
    project_id: String,
    chat_id: String,
    data: String,
    state: State<'_, AppState>,
) -> CortexResult<chat::attachments::Attachment> {
    use base64::Engine as _;
    if data.len() as u64 > chat::attachments::MAX_FILE_BYTES / 3 * 4 + 8 {
        return Err(CortexError::InvalidData(
            "Larger than 20 MB: attach a smaller file.".into(),
        ));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.as_bytes())
        .map_err(|_| CortexError::InvalidData("The pasted image could not be read.".into()))?;
    let (chats, p) = state.chat_target(&project_id)?;
    let name = chat::attachments::pasted_name(chrono::Local::now(), &bytes);
    blocking(move || chats.attach_bytes(&p, &chat_id, &name, &bytes)).await
}

/// A chip removed before Send: its copy is removed (a sent attachment stays).
#[tauri::command]
fn discard_attachment(
    project_id: String,
    chat_id: String,
    path: String,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    let (chats, p) = state.chat_target(&project_id)?;
    chats.discard_attachment(&p, &chat_id, &path)
}

/// The bytes of a stored attachment (thumbnail, read-only viewer), from the local copy, ≤ 20 MB.
/// The asset protocol stays off: the bytes come through this `invoke`.
#[tauri::command]
async fn read_attachment(
    path: String,
    state: State<'_, AppState>,
) -> CortexResult<tauri::ipc::Response> {
    let data = state.data().path;
    blocking(move || chat::attachments::read(&data, &path))
        .await
        .map(tauri::ipc::Response::new)
}

/// For each stored attachment path: is the copy still there?
#[tauri::command]
fn attachments_exist(paths: Vec<String>, state: State<'_, AppState>) -> Vec<bool> {
    let data = state.data().path;
    paths
        .iter()
        .map(|p| chat::attachments::resolve(&data, p).is_ok())
        .collect()
}

/// «Show in Finder» for a stored attachment.
#[tauri::command]
fn reveal_attachment(path: String, state: State<'_, AppState>) -> CortexResult<()> {
    let file = chat::attachments::resolve(&state.data().path, &path)?;
    platform::ui::reveal(&file).map_err(|e| CortexError::io(platform::ui::FILE_MANAGER, &e))
}

#[tauri::command]
fn retry_turn(
    project_id: String,
    chat_id: String,
    on_event: Channel<ChatEvent>,
    state: State<'_, AppState>,
) -> CortexResult<String> {
    let (chats, p) = state.chat_target(&project_id)?;
    chats.retry(&p, &chat_id, sink(on_event))
}

#[tauri::command]
fn stop_turn(chat_id: String, state: State<'_, AppState>) {
    state.chats.stop(&chat_id);
    state.bots.chats.stop(&chat_id);
    state.cortex_chats.stop(&chat_id);
}

#[tauri::command]
fn continue_waiting(chat_id: String, state: State<'_, AppState>) {
    state.chats.continue_waiting(&chat_id);
    state.bots.chats.continue_waiting(&chat_id);
    state.cortex_chats.continue_waiting(&chat_id);
}

#[tauri::command]
// The arguments are the IPC ones (one per JSON field): grouping them would change the call's shape.
#[allow(clippy::too_many_arguments)]
fn allow_denied(
    project_id: String,
    chat_id: String,
    notice_id: String,
    rule: PermissionGrant,
    scope: GrantScope,
    confirm_main_folder_write: Option<bool>,
    on_event: Channel<ChatEvent>,
    state: State<'_, AppState>,
) -> CortexResult<Option<String>> {
    let (chats, p) = state.chat_target(&project_id)?;
    chats.allow_denied(
        &p,
        &chat_id,
        &notice_id,
        rule,
        scope,
        confirm_main_folder_write.unwrap_or(false),
        sink(on_event),
    )
}

#[tauri::command]
fn dismiss_notice(
    project_id: String,
    chat_id: String,
    notice_id: String,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    let (chats, p) = state.chat_target(&project_id)?;
    chats.dismiss_notice(&p.id, &chat_id, &notice_id)
}

#[tauri::command]
fn notice_suggestions(
    project_id: String,
    chat_id: String,
    notice_id: String,
    state: State<'_, AppState>,
) -> CortexResult<Vec<Suggestion>> {
    let (chats, p) = state.chat_target(&project_id)?;
    chats.notice_suggestions(&p, &chat_id, &notice_id)
}

#[tauri::command]
fn restart_with_summary(
    project_id: String,
    chat_id: String,
    on_event: Channel<ChatEvent>,
    state: State<'_, AppState>,
) -> CortexResult<Option<String>> {
    let (chats, p) = state.chat_target(&project_id)?;
    chats.restart_with_summary(&p, &chat_id, sink(on_event))
}

/// T31c: area UUID → the agent of its new chats (absent = Claude Code).
#[tauri::command]
fn area_default_agents(state: State<'_, AppState>) -> std::collections::BTreeMap<String, String> {
    state.pins.default_agents()
}

/// T31c: the agent of an area's new chats (`null` or `claude` = Claude Code).
#[tauri::command]
fn set_area_default_agent(
    project_id: String,
    agent: Option<String>,
    state: State<'_, AppState>,
) -> CortexResult<std::collections::BTreeMap<String, String>> {
    state.project(&project_id)?;
    if let Some(a) = agent.as_deref() {
        if chat::area_agents::parse_agent(a).is_none() {
            return Err(CortexError::InvalidData(format!(
                "“{a}” is not an agent Cortex knows."
            )));
        }
    }
    state.pins.set_default_agent(&project_id, agent.as_deref())
}

/// T31c: «Continue with another agent»: a new chat on `agent`, seeded with the summary.
#[tauri::command]
fn continue_with_agent(
    project_id: String,
    chat_id: String,
    agent: String,
    state: State<'_, AppState>,
) -> CortexResult<ChatSummary> {
    let (chats, p) = state.chat_target(&project_id)?;
    chats.continue_with_agent(&p, &chat_id, &agent)
}

#[tauri::command]
fn lock_status(path: String, state: State<'_, AppState>) -> Option<LockOwner> {
    state.chats.lock_status(&path)
}

/* ---------- Agents (T2) ---------- */

#[tauri::command]
fn list_agents(state: State<'_, AppState>) -> Vec<AgentInfo> {
    state.agents.list()
}

/// Detects the installed agents (`force` = also reread the login shell PATH).
#[tauri::command]
async fn detect_agents(
    force: Option<bool>,
    state: State<'_, AppState>,
) -> CortexResult<Vec<AgentInfo>> {
    let agents = Arc::clone(&state.agents);
    blocking(move || {
        if force.unwrap_or(false) {
            agents.redetect();
        } else {
            agents.ensure_detected();
        }
        Ok(agents.list())
    })
    .await
}

/* ---------- Terminals (T2) ---------- */

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalsLoad {
    pub terminals: Vec<TerminalInfo>,
    pub warning: Option<String>,
}

#[tauri::command]
fn list_terminals(project_id: String, state: State<'_, AppState>) -> CortexResult<TerminalsLoad> {
    let p = state.project(&project_id)?;
    let mut terminals = state.terminals.list(&p);
    // T24a: a stopped Claude terminal shows the mode it will start in (review fix N5: also when its
    // bound chat changed mode since, or the stored mode needs a main-folder confirmation); a live one
    // the mode it was started with.
    for t in terminals.iter_mut() {
        if t.terminal.program == TerminalProgram::Claude && !t.status.is_live() {
            t.terminal.permission_mode = Some(state.terminals.claude_mode(&t.terminal));
        }
    }
    Ok(TerminalsLoad {
        terminals,
        warning: state.terminals.warning(&p.id),
    })
}

/// New terminal in the view's real grid (`cols`×`rows`); `force` = confirmation given to an agent in a
/// folder already being written. The bytes arrive on `on_data`.
#[tauri::command]
// The arguments are the IPC ones (one per JSON field).
#[allow(clippy::too_many_arguments)]
async fn open_terminal(
    project_id: String,
    program: TerminalProgram,
    workspace: Option<ChatWorkspace>,
    cols: u16,
    rows: u16,
    force: Option<bool>,
    profile: Option<String>,
    model: Option<String>,
    confirm: Option<bool>,
    on_data: Channel<InvokeResponseBody>,
    state: State<'_, AppState>,
) -> CortexResult<TerminalInfo> {
    let p = state.project(&project_id)?;
    let store = Arc::clone(&state.terminals);
    // T36: the user's terminal: the profile and model picked (or the area's, or the brain's default:
    // Full for Claude Code, with the area's confirmation in the main folder).
    blocking(move || {
        store.open_user(
            &p,
            program,
            workspace.unwrap_or_default(),
            profile.as_deref(),
            model.as_deref(),
            confirm.unwrap_or(false),
            cols,
            rows,
            force.unwrap_or(false),
            bytes_sink(on_data),
        )
    })
    .await
}

/// T36: the brains of the picker (state, profiles, models) and the area's remembered default.
#[tauri::command]
fn terminal_brains(
    project_id: String,
    state: State<'_, AppState>,
) -> CortexResult<terminal::brains::TerminalBrains> {
    let p = state.project(&project_id)?;
    Ok(state.terminals.brains(&p.id))
}

/// T36: the header's switch: another brain, profile or model, restarting the terminal in its tab.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn switch_terminal(
    project_id: String,
    id: String,
    program: TerminalProgram,
    profile: Option<String>,
    model: Option<String>,
    confirm: Option<bool>,
    cols: u16,
    rows: u16,
    on_data: Channel<InvokeResponseBody>,
    state: State<'_, AppState>,
) -> CortexResult<TerminalInfo> {
    let p = state.project(&project_id)?;
    let ct = Arc::clone(&state.chat_terminals);
    blocking(move || {
        ct.switch_terminal(
            &p,
            &id,
            program,
            profile.as_deref(),
            model.as_deref(),
            confirm.unwrap_or(false),
            cols,
            rows,
            bytes_sink(on_data),
        )
    })
    .await
}

/// «Reopen»: new process (Claude with `--resume` if the session was used).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn reopen_terminal(
    project_id: String,
    id: String,
    cols: u16,
    rows: u16,
    force: Option<bool>,
    on_data: Channel<InvokeResponseBody>,
    state: State<'_, AppState>,
) -> CortexResult<TerminalInfo> {
    let p = state.project(&project_id)?;
    let store = Arc::clone(&state.terminals);
    blocking(move || {
        store.reopen(
            &p,
            &id,
            cols,
            rows,
            force.unwrap_or(false),
            bytes_sink(on_data),
        )
    })
    .await
}

/* ---------- T25a: updates ---------- */

#[tauri::command]
fn updater_status(state: State<'_, AppState>) -> updates::UpdateView {
    state.updates.view()
}

/// The WebView painted its first frame: the first check (and the 6 h timer) may start. The inert
/// build starts nothing.
#[tauri::command]
fn updater_window_shown(app: AppHandle, state: State<'_, AppState>) -> updates::UpdateView {
    let u = Arc::clone(&state.updates);
    if u.window_shown(chrono::Utc::now()) {
        updates::spawn_timer(Arc::clone(&u), app);
    }
    u.view()
}

/// «Check for updates» in About.
#[tauri::command]
async fn updater_check(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<updates::UpdateView> {
    let u = Arc::clone(&state.updates);
    if !u.configured() {
        return Err(CortexError::NotAvailable(updates::NOT_CONFIGURED.into()));
    }
    u.check(&app, chrono::Utc::now(), true).await;
    Ok(u.view())
}

/// T35: the Download click, the only way an update is downloaded: verified by the plugin, then kept
/// on disk (outside the data folder) for Restart now / Later.
#[tauri::command]
async fn updater_download(state: State<'_, AppState>) -> CortexResult<updates::UpdateView> {
    let u = Arc::clone(&state.updates);
    u.download().await.map_err(CortexError::NotAvailable)?;
    Ok(u.view())
}

/// T35: Cancel: the running download stops and nothing is kept.
#[tauri::command]
fn updater_cancel(state: State<'_, AppState>) -> updates::UpdateView {
    state.updates.cancel();
    state.updates.view()
}

/// T35: «Later»: the kept update installs at the next quit or launch.
#[tauri::command]
fn updater_later(state: State<'_, AppState>) -> CortexResult<updates::UpdateView> {
    state
        .updates
        .later()
        .map_err(CortexError::NotAvailable)?;
    Ok(state.updates.view())
}

/// T35: «Restart now». Restarts through the normal quit path (notes saved, agent sessions, terminals
/// and bots stopped, the instance lock released), at whose very end `RunEvent::Exit` installs the kept
/// update; then the app relaunches (macOS: Tauri's restart; Windows: the installer reopens it). A debug
/// build records the update instead and stays open.
#[tauri::command]
fn updater_restart_now(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<updates::UpdateView> {
    let u = Arc::clone(&state.updates);
    let restart = u.restart_now().map_err(CortexError::NotAvailable)?;
    let view = u.view();
    if restart {
        app.request_restart();
    }
    Ok(view)
}

/// T24a: a Claude terminal's permission mode, chosen on its tab: Claude (re)starts in it in the same
/// tab (`--resume`), a bound chat follows.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn set_terminal_mode(
    project_id: String,
    id: String,
    mode: ChatMode,
    confirm_main_folder_write: Option<bool>,
    cols: u16,
    rows: u16,
    on_data: Channel<InvokeResponseBody>,
    state: State<'_, AppState>,
) -> CortexResult<TerminalInfo> {
    let p = state.project(&project_id)?;
    let ct = Arc::clone(&state.chat_terminals);
    let confirm = confirm_main_folder_write.unwrap_or(false);
    blocking(move || ct.set_terminal_mode(&p, &id, mode, confirm, cols, rows, bytes_sink(on_data)))
        .await
}

#[tauri::command]
fn write_terminal(id: String, data: String, state: State<'_, AppState>) -> CortexResult<()> {
    state.terminals.write(&id, data.as_bytes())
}

#[tauri::command]
fn resize_terminal(
    id: String,
    cols: u16,
    rows: u16,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    state.terminals.resize(&id, cols, rows)
}

/// Closes the terminal (the confirmation, if the process is alive, is asked by the UI).
#[tauri::command]
fn close_terminal(id: String, state: State<'_, AppState>) -> CortexResult<()> {
    state.terminals.close(&id)
}

#[tauri::command]
fn terminal_settings(state: State<'_, AppState>) -> TerminalSettings {
    state.terminals.settings()
}

#[tauri::command]
fn set_terminal_settings(
    settings: TerminalSettings,
    state: State<'_, AppState>,
) -> CortexResult<TerminalSettings> {
    let s = state.terminals.update_settings(settings)?;
    state.terminals.wake_idle();
    Ok(s)
}

/* ---------- T10a: chat and terminal, busy folder ---------- */

/// «Continue in terminal»: Claude terminal bound to the chat, same session.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn continue_in_terminal(
    project_id: String,
    chat_id: String,
    cols: u16,
    rows: u16,
    force: Option<bool>,
    on_data: Channel<InvokeResponseBody>,
    state: State<'_, AppState>,
) -> CortexResult<TerminalInfo> {
    let p = state.project(&project_id)?;
    let ct = Arc::clone(&state.chat_terminals);
    blocking(move || {
        ct.continue_in_terminal(
            &p,
            &chat_id,
            cols,
            rows,
            force.unwrap_or(false),
            bytes_sink(on_data),
        )
    })
    .await
}

/// «Back to chat»: gracefully closes the bound terminal and releases the session.
#[tauri::command]
async fn return_to_chat(chat_id: String, state: State<'_, AppState>) -> CortexResult<()> {
    let ct = Arc::clone(&state.chat_terminals);
    blocking(move || ct.return_to_chat(&chat_id)).await
}

#[tauri::command]
fn claude_session_owner(
    claude_session_id: String,
    state: State<'_, AppState>,
) -> Option<claude_session::SessionOwner> {
    state.chat_terminals.owner(&claude_session_id)
}

/// An «empty» Session as a working folder (busy folder).
#[tauri::command]
async fn create_workspace_session(
    project_id: String,
    title: String,
    state: State<'_, AppState>,
) -> CortexResult<SessionView> {
    let p = state.project_full(&project_id)?;
    let store = Arc::clone(&state.sessions);
    blocking(move || store.create_workspace_session(&p.id, &p.name, &p.root_path, &title)).await
}

/// The state of the working folder: who holds it, whether it is a repository, how many modified files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderCheck {
    pub path: String,
    pub owner: Option<LockOwner>,
    pub repository: bool,
    pub dirty_files: u32,
}

#[tauri::command]
async fn folder_check(
    project_id: String,
    workspace: Option<ChatWorkspace>,
    state: State<'_, AppState>,
) -> CortexResult<FolderCheck> {
    let p = state.project(&project_id)?;
    let store = Arc::clone(&state.sessions);
    let lock = Arc::clone(&state.chats.lock);
    let data = state.data().path.clone();
    blocking(move || {
        // T14 (R-2): the worktree's path comes from its Session.
        let ws = sessions::resolve_workspace(&data, &p.id, &workspace.unwrap_or_default())
            .map_err(CortexError::Conflict)?;
        let path = match (&ws.session_id, &ws.path) {
            (Some(_), Some(path)) => path.clone(),
            _ => p.root_path.clone(),
        };
        let dirty = store.dirty_files(&path);
        Ok(FolderCheck {
            owner: lock.holder(&path),
            repository: dirty.is_some(),
            dirty_files: dirty.unwrap_or(0) as u32,
            path,
        })
    })
    .await
}

/// «Use a new Session» for a chat: creates the Session and moves the chat there (or a copy of it with
/// the summary, according to step zero). Returns the chat to write in.
#[tauri::command]
async fn chat_to_new_session(
    project_id: String,
    chat_id: String,
    state: State<'_, AppState>,
) -> CortexResult<ChatSummary> {
    let p = state.project_full(&project_id)?;
    let store = Arc::clone(&state.sessions);
    let chats = Arc::clone(&state.chats);
    let across = state.chat_terminals.compat().resume_across_worktrees;
    blocking(move || {
        let c = chats.open(&p.id, &chat_id)?;
        let v = store.create_workspace_session(&p.id, &p.name, &p.root_path, &c.title)?;
        let ws = ChatWorkspace {
            session_id: Some(v.session.id.clone()),
            path: Some(v.session.worktree_path.clone()),
            title: Some(v.session.title.clone()),
        };
        chats.move_to_session(&p.id, &chat_id, ws, across)
    })
    .await
}

/* ---------- Sessions (T2) ---------- */

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionsLoad {
    pub sessions: Vec<SessionView>,
    /// The project is a git repository (otherwise no Sessions).
    pub repository: bool,
    pub warning: Option<String>,
}

#[tauri::command]
async fn list_sessions(
    project_id: String,
    state: State<'_, AppState>,
) -> CortexResult<SessionsLoad> {
    let p = state.project(&project_id)?;
    let store = Arc::clone(&state.sessions);
    blocking(move || {
        Ok(SessionsLoad {
            sessions: store.list(&p.id),
            repository: store.is_repository(&p.root_path),
            warning: store.warning.lock().ok().and_then(|w| w.clone()),
        })
    })
    .await
}

/// Creates branch `cortex/<slug>` and the worktree and launches the agent with the prompt; the log
/// arrives on `on_log` (and in the file `logs/<id>.log`).
#[tauri::command]
async fn start_session(
    project_id: String,
    prompt: String,
    agent_id: AgentKind,
    title: Option<String>,
    mcp: Option<Vec<mcp_registry::scope::McpChoice>>,
    on_log: Channel<SessionLogEvent>,
    state: State<'_, AppState>,
) -> CortexResult<SessionView> {
    let p = state.project_full(&project_id)?;
    let store = Arc::clone(&state.sessions);
    blocking(move || {
        store.start_with(
            &p.id,
            &p.name,
            &p.root_path,
            title.as_deref(),
            &prompt,
            agent_id,
            Some(log_sink(on_log)),
            running::Starter::User,
            mcp,
        )
    })
    .await
}

/// Pane reopened: the log tail so far and, if the agent is working, the rest on `on_log`.
#[tauri::command]
fn attach_session_log(
    session_id: String,
    on_log: Channel<SessionLogEvent>,
    state: State<'_, AppState>,
) -> CortexResult<String> {
    state
        .sessions
        .attach_log(&session_id, Some(log_sink(on_log)))
}

#[tauri::command]
async fn session_diff(session_id: String, state: State<'_, AppState>) -> CortexResult<SessionDiff> {
    let store = Arc::clone(&state.sessions);
    blocking(move || store.diff(&session_id)).await
}

#[tauri::command]
async fn approve_session(
    session_id: String,
    state: State<'_, AppState>,
) -> CortexResult<ApproveResult> {
    let store = Arc::clone(&state.sessions);
    blocking(move || store.approve(&session_id)).await
}

#[tauri::command]
async fn discard_session(session_id: String, state: State<'_, AppState>) -> CortexResult<()> {
    let store = Arc::clone(&state.sessions);
    blocking(move || store.discard(&session_id)).await
}

#[tauri::command]
fn stop_session(session_id: String, state: State<'_, AppState>) {
    state.sessions.stop_agent(&session_id);
}

/* ---------- Attention and «Running» (T3) ---------- */

#[tauri::command]
fn list_attentions(state: State<'_, AppState>) -> AttentionsLoad {
    state.hub.attentions.load_view()
}

/// An action on an Attention: it resolves it. What «Open» opens is decided by the UI.
/// Off the main thread: Approve of a proposal may create a worktree or do a merge.
#[tauri::command]
async fn resolve_attention(
    id: String,
    action: AttentionAction,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<Attention> {
    let hub = Arc::clone(&state.hub);
    let bots = Arc::clone(&state.bots);
    let pipelines = Arc::clone(&state.pipelines);
    tauri::async_runtime::spawn_blocking(move || {
        // Bot proposals and pending memories: Approve/Reject have an effect before resolving.
        // Pipeline gates (T7): Approve/Reject decide the gate.
        if let Some(a) = hub.attentions.get(&id).filter(|a| a.is_open()) {
            if bots.on_attention(&a, action)? {
                let _ = app.emit("bots-changed", ());
            }
            pipelines.on_attention(&a, action)?;
        }
        hub.attentions.resolve(&id, action)
    })
    .await
    .map_err(|e| CortexError::Io(format!("operation interrupted: {e}")))?
}

#[tauri::command]
fn list_running(state: State<'_, AppState>) -> Vec<RunningItem> {
    state.hub.running.list()
}

#[tauri::command]
fn stop_running(id: String, state: State<'_, AppState>) -> CortexResult<()> {
    state.hub.running.stop(&id)
}

/// What is on screen with the window in front: no Attention for that, and its own are resolved (like
/// looking back at a terminal in Swift).
#[tauri::command]
fn set_focus(focus: Focus, state: State<'_, AppState>) {
    let terminal = focus.terminal_id.clone();
    state.hub.set_focus(focus);
    if let Some(t) = terminal {
        state.terminals.shown(&t);
    }
    // T10a: the focus changes who may be paused.
    state.terminals.wake_idle();
}

/// T10b: Cortex's effective variant (and the terminal's accent and background) for Claude's theme in
/// the terminals started from now on.
#[tauri::command]
fn set_terminal_appearance(
    appearance: claude_session::theme::TerminalAppearance,
    state: State<'_, AppState>,
) {
    state.terminals.set_appearance(appearance);
}

/* ---------- Full settings and themes (T3) ---------- */

fn full_settings(state: &AppState) -> FullSettings {
    let app = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let data = state.data();
    FullSettings {
        chat: app_settings::chat_view(&state.agents, &app),
        app,
        terminal: state.terminals.settings(),
        agents: app_settings::agent_entries(&state.agents),
        search_path: state.agents.search_path(),
        agents_warning: state.agents.warning.lock().ok().and_then(|w| w.clone()),
        themes: themes::load(&data.path),
        data,
    }
}

#[tauri::command]
fn get_app_settings(state: State<'_, AppState>) -> FullSettings {
    full_settings(&state)
}

/// Applies the sections present, each in its own file; returns the updated settings.
#[tauri::command]
fn set_app_settings(
    patch: FullSettingsPatch,
    state: State<'_, AppState>,
) -> CortexResult<FullSettings> {
    if let Some(c) = &patch.chat {
        app_settings::validate_chat(c)?;
    }
    let mut app_patch = patch.app.clone().unwrap_or_default();
    if let Some(c) = &patch.chat {
        app_patch.chat_auto_archive_days = Some(c.auto_archive_days);
        state
            .agents
            .set_chat_settings(app_settings::mode_id(c.default_mode), c.inactivity_timeout)?;
        state
            .chats
            .set_prefs(app_settings::chat_prefs(&state.agents));
    }
    if app_patch != settings::AppSettingsPatch::default() {
        let mut current = state
            .settings
            .lock()
            .map_err(|_| CortexError::Io("settings state not available".into()))?;
        let mut next = current.clone();
        next.apply(app_patch);
        settings::save(&state.data().path, state.gate.check().is_ok(), &next)?;
        state.terminals.set_claude_renderer(next.claude_renderer);
        state
            .bots
            .runner
            .set_no_output_default(next.no_output_minutes());
        *current = next;
    }
    if let Some(t) = patch.terminal {
        state.terminals.update_settings(t)?;
    }
    if let Some(edit) = patch.agent {
        app_settings::apply_agent_edit(&state.agents, edit)?;
    }
    if let Some(kind) = patch.reset_agent {
        state.agents.reset_to_default(kind)?;
    }
    Ok(full_settings(&state))
}

#[tauri::command]
fn list_themes(state: State<'_, AppState>) -> ThemesLoad {
    themes::load(&state.data().path)
}

/// «Import theme…»: the chosen JSON, validated like `DesignTokens.decode`, into `Themes/<id>.json`.
#[tauri::command]
fn import_theme(path: String, state: State<'_, AppState>) -> CortexResult<ThemeMeta> {
    themes::import(&state.gate, std::path::Path::new(&path))
}

/* ---------- T3 smoke (debug builds only) ---------- */

/// The Attention as it is **on disk** now (the run checks that it is already persisted).
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_attention_file(id: String, state: State<'_, AppState>) -> Option<Attention> {
    if state.smoke_mode.as_deref() != Some("attention") {
        return None;
    }
    let bytes = std::fs::read(state.hub.attentions.file()).ok()?;
    let file: attentions::AttentionsFile = serde_json::from_slice(&bytes).ok()?;
    file.items.into_iter().find(|a| a.id == id)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AttentionSmokeLine {
    smoke: &'static str,
    created: bool,
    persisted_open: bool,
    resolved: bool,
    kind: String,
}

/// After «Seen»: rereads `attentions.json` from disk (resolved?) and closes the terminal.
#[cfg(debug_assertions)]
#[tauri::command]
async fn smoke_attention_report(
    attention_id: Option<String>,
    terminal_id: String,
    persisted_open: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    if state.smoke_mode.as_deref() != Some("attention") || state.smoke_done.load(Ordering::SeqCst) {
        return Ok(());
    }
    let file = state.hub.attentions.file().clone();
    let on_disk = attention_id.as_ref().and_then(|id| {
        let bytes = std::fs::read(&file).ok()?;
        let f: attentions::AttentionsFile = serde_json::from_slice(&bytes).ok()?;
        f.items.into_iter().find(|a| &a.id == id)
    });
    let _ = state.terminals.close(&terminal_id);
    let store = Arc::clone(&state.terminals);
    let tid = terminal_id.clone();
    let _ = blocking(move || {
        store.wait_exit(&tid, std::time::Duration::from_secs(8));
        Ok(())
    })
    .await;
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let created = attention_id.is_some();
    let resolved = on_disk.as_ref().is_some_and(|a| a.resolved_at.is_some());
    let kind = on_disk
        .as_ref()
        .and_then(|a| serde_json::to_value(a.kind).ok())
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_default();
    let ok = created && persisted_open && resolved && kind == "terminalBell";
    let line = AttentionSmokeLine {
        smoke: if ok { "ok" } else { "error" },
        created,
        persisted_open,
        resolved,
        kind,
    };
    print_line(&serde_json::to_string(&line).unwrap_or_default());
    app.exit(if ok { 0 } else { 1 });
    Ok(())
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_attention_file() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the Attention test exists only in debug builds".into(),
    ))
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_attention_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the Attention test exists only in debug builds".into(),
    ))
}

/* ---------- T2 smoke (debug builds only) ---------- */

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TerminalSmokeLine {
    smoke: &'static str,
    received: bool,
    closed: bool,
    terminals_file: bool,
}

/// After `echo cortex-ok` read from the Channel and the close: the terminal must disappear, from the file too.
#[cfg(debug_assertions)]
#[tauri::command]
async fn smoke_terminal_report(
    project_id: String,
    terminal_id: String,
    received: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    if state.smoke_mode.as_deref() != Some("terminal") || state.smoke_done.load(Ordering::SeqCst) {
        return Ok(());
    }
    let store = Arc::clone(&state.terminals);
    let file = store.file_path(&project_id);
    let (closed, on_disk) = blocking(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
        let gone = |store: &terminal::TerminalStore| {
            store.record(&terminal_id).is_none()
                && std::fs::read_to_string(&file).is_ok_and(|t| !t.contains(&terminal_id))
        };
        while !gone(&store) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Ok((store.record(&terminal_id).is_none(), gone(&store)))
    })
    .await?;
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let ok = received && closed && on_disk;
    let line = TerminalSmokeLine {
        smoke: if ok { "ok" } else { "error" },
        received,
        closed,
        terminals_file: on_disk,
    };
    print_line(&serde_json::to_string(&line).unwrap_or_default());
    app.exit(if ok { 0 } else { 1 });
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionSmokeLine {
    smoke: &'static str,
    status: String,
    diff_files: usize,
    merge_parents: usize,
    worktree_removed: bool,
    branch_removed: bool,
}

/// After Approve: rereads `sessions.json` **from disk** and checks the `--no-ff` merge in the repo.
#[cfg(debug_assertions)]
#[tauri::command]
async fn smoke_session_report(
    session_id: String,
    diff_files: usize,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    if state.smoke_mode.as_deref() != Some("session") || state.smoke_done.load(Ordering::SeqCst) {
        return Ok(());
    }
    let data = state.data().path;
    let line = blocking(move || {
        let bytes = std::fs::read(data.join(sessions::SESSIONS_FILE))
            .map_err(|e| CortexError::io("sessions.json", &e))?;
        let file: sessions::model::SessionsFile =
            serde_json::from_slice(&bytes).map_err(|e| CortexError::InvalidData(e.to_string()))?;
        let s = file
            .sessions
            .into_iter()
            .find(|s| s.id.eq_ignore_ascii_case(&session_id))
            .ok_or_else(|| CortexError::NotFound("Session not found.".into()))?;
        let git = sessions::git::Git::default();
        let repo = std::path::Path::new(&s.repository_path);
        let parents = s
            .merge_commit
            .as_deref()
            .and_then(|c| {
                git.check(&["rev-list", "--parents", "-n", "1", c], repo)
                    .ok()
            })
            .map(|r| r.stdout.split_whitespace().count().saturating_sub(1))
            .unwrap_or(0);
        let branch_removed =
            sessions::worktree::branch_exists(&git, &s.branch, repo).is_ok_and(|e| !e);
        let status = serde_json::to_value(s.status)
            .ok()
            .and_then(|v| v.as_str().map(String::from))
            .unwrap_or_default();
        let ok = status == "completed"
            && parents == 2
            && diff_files > 0
            && branch_removed
            && !std::path::Path::new(&s.worktree_path).exists();
        Ok(SessionSmokeLine {
            smoke: if ok { "ok" } else { "error" },
            status,
            diff_files,
            merge_parents: parents,
            worktree_removed: !std::path::Path::new(&s.worktree_path).exists(),
            branch_removed,
        })
    })
    .await;
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let (text, ok) = match line {
        Ok(l) => (
            serde_json::to_string(&l).unwrap_or_default(),
            l.smoke == "ok",
        ),
        Err(e) => (
            serde_json::json!({ "smoke": "error", "message": e.to_string() }).to_string(),
            false,
        ),
    };
    print_line(&text);
    app.exit(if ok { 0 } else { 1 });
    Ok(())
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_terminal_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the terminal test exists only in debug builds".into(),
    ))
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_session_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the Sessions test exists only in debug builds".into(),
    ))
}

/* ---------- Chat smoke (debug builds only) ---------- */

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ChatSmokeLine {
    smoke: &'static str,
    chat_file: bool,
    messages: usize,
    tools: usize,
    resume_next: bool,
}

/// Rereads the chat **from disk** (not from memory) and prints the run's line.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_chat_report(
    project_id: String,
    chat_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    if state.smoke_mode.as_deref() != Some("chat") {
        return Err(CortexError::NotAvailable(
            "smoke_chat_report is available only with CORTEX_SMOKE=chat".into(),
        ));
    }
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let archive = chat::archive::Archive::new(&state.data().path);
    let pid = project_id.to_uppercase();
    let cid = chat_id.to_uppercase();
    let file = archive.chat_path(&pid, &cid);
    let loaded = archive.load_chat(&pid, &cid, false).ok();
    let (messages, tools, resume_next) = loaded
        .as_ref()
        .map(|c| {
            let tools = c.messages.iter().filter(|m| m.tool.is_some()).count();
            let messages = c
                .messages
                .iter()
                .filter(|m| {
                    matches!(
                        m.role,
                        chat::model::Role::User | chat::model::Role::Assistant
                    )
                })
                .count();
            (
                messages,
                tools,
                c.session_started && c.claude_session_id.is_some() && !c.turn_active,
            )
        })
        .unwrap_or((0, 0, false));
    let line = ChatSmokeLine {
        smoke: if loaded.is_some() { "ok" } else { "error" },
        chat_file: file.is_file(),
        messages,
        tools,
        resume_next,
    };
    print_line(&serde_json::to_string(&line).unwrap_or_default());
    app.exit(if loaded.is_some() { 0 } else { 1 });
    Ok(())
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_chat_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the chat test exists only in debug builds".into(),
    ))
}

/* ---------- T4: files and notes ---------- */

/// The WebView finished saving the notes before exiting.
#[tauri::command]
fn files_flushed(state: State<'_, AppState>) {
    state.flush.finished();
}

/// Holds the close (window or app) to save the notes, then runs `then`. Only with a writable folder and
/// outside the smoke runs (which exit by themselves, sometimes without a frontend).
fn flush_before(handle: &AppHandle, then: impl FnOnce(&AppHandle) + Send + 'static) -> bool {
    let state = handle.state::<AppState>();
    if state.smoke || !state.data().writable || !state.flush.begin() {
        return false;
    }
    let flush = Arc::clone(&state.flush);
    let h = handle.clone();
    let _ = handle.emit("flush-files", ());
    std::thread::spawn(move || {
        flush.wait(FLUSH_TIMEOUT);
        then(&h);
    });
    true
}

/* ---------- T18a: Knowledge, the read-only sources ---------- */

impl AppState {
    fn knowledge(&self) -> knowledge::AppKnowledge {
        knowledge::AppKnowledge {
            bots: Arc::clone(&self.bots.store),
            chats: Arc::clone(&self.chats),
            sessions: Arc::clone(&self.sessions),
        }
    }
}

/// The place's bot memories and its chat and Session history (Notes & files and MCP servers come
/// from `scan_files` and `scan_agentic`).
#[tauri::command]
async fn knowledge_sources(
    project_id: String,
    state: State<'_, AppState>,
) -> CortexResult<knowledge::KnowledgeSources> {
    let place = state.place(&project_id)?;
    let host = state.knowledge();
    blocking(move || Ok(knowledge::sources(&host, &place.id))).await
}

/// One read-only item (memory, chat transcript, Session summary). There is no write counterpart.
#[tauri::command]
async fn read_knowledge(
    project_id: String,
    item_ref: String,
    state: State<'_, AppState>,
) -> CortexResult<knowledge::KnowledgeDoc> {
    let place = state.place(&project_id)?;
    let host = state.knowledge();
    blocking(move || knowledge::read(&host, &place.id, &item_ref)).await
}

/* ---------- T19a: read-only snapshots in Knowledge tabs ---------- */

/// Writes a snapshot (an Ask answer, or an MCP result already on screen); with an id, rewrites it.
#[tauri::command]
async fn knowledge_snapshot_save(
    input: knowledge_snapshots::SnapshotInput,
    state: State<'_, AppState>,
) -> CortexResult<knowledge_snapshots::KnowledgeSnapshot> {
    state.gate.check()?;
    let place = state.place(&input.project_id)?;
    let data = state.gate.path();
    blocking(move || {
        knowledge_snapshots::save(
            &data,
            knowledge_snapshots::SnapshotInput {
                project_id: place.id,
                ..input
            },
        )
    })
    .await
}

#[tauri::command]
async fn knowledge_snapshot_read(
    project_id: String,
    id: String,
    state: State<'_, AppState>,
) -> CortexResult<knowledge_snapshots::KnowledgeSnapshot> {
    let place = state.place(&project_id)?;
    let data = state.gate.path();
    blocking(move || knowledge_snapshots::read(&data, &place.id, &id)).await
}

/// No tab holds the snapshot any more.
#[tauri::command]
async fn knowledge_snapshot_delete(
    project_id: String,
    id: String,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    state.gate.check()?;
    let place = state.place(&project_id)?;
    let data = state.gate.path();
    blocking(move || knowledge_snapshots::delete(&data, &place.id, &id)).await
}

#[tauri::command]
async fn scan_files(
    project_id: String,
    state: State<'_, AppState>,
) -> CortexResult<files::FileTree> {
    let project = state.place(&project_id)?;
    let svc = Arc::clone(&state.files);
    blocking(move || svc.scan(&project)).await
}

/// T21b: what changed in an area's files since the WebView's revision (`full`: reload the tree).
#[tauri::command]
async fn files_changes(
    project_id: String,
    since: u64,
    state: State<'_, AppState>,
) -> CortexResult<files::FilesPatch> {
    let project = state.place(&project_id)?;
    let svc = Arc::clone(&state.files);
    blocking(move || Ok(svc.changes(&project, since))).await
}

#[tauri::command]
async fn read_file(
    project_id: String,
    path: String,
    state: State<'_, AppState>,
) -> CortexResult<files::doc::FileContent> {
    let project = state.place(&project_id)?;
    let svc = Arc::clone(&state.files);
    blocking(move || svc.read(&project, &path)).await
}

#[tauri::command]
async fn file_status(
    project_id: String,
    path: String,
    state: State<'_, AppState>,
) -> CortexResult<files::FileStatus> {
    let project = state.place(&project_id)?;
    let svc = Arc::clone(&state.files);
    blocking(move || svc.status(&project, &path)).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn write_note(
    project_id: String,
    path: String,
    text: String,
    expected_hash: Option<String>,
    format: files::doc::TextFormat,
    state: State<'_, AppState>,
) -> CortexResult<files::doc::WriteOutcome> {
    let project = state.place(&project_id)?;
    // A bot's SOUL.md: before overwriting it, the current version goes into the history.
    if let Some(bot) = bots::place_bot_id(&project_id) {
        if path.trim_start_matches("./") == bots::model::SOUL_FILE {
            let dir = state.bots.store.dir(&bot)?;
            bots::soul::snapshot(&state.bots.store, &dir)?;
        }
    }
    let svc = Arc::clone(&state.files);
    blocking(move || svc.write(&project, &path, &text, expected_hash.as_deref(), format)).await
}

#[tauri::command]
async fn rename_path(
    project_id: String,
    path: String,
    new_name: String,
    state: State<'_, AppState>,
) -> CortexResult<String> {
    let project = state.place(&project_id)?;
    let svc = Arc::clone(&state.files);
    let pins = Arc::clone(&state.pins);
    blocking(move || {
        let to = svc.rename(&project, &path, &new_name)?;
        // T23a: a pinned note (or a folder holding some) renamed in Cortex: its pin follows at once.
        if let Ok(from) = files::doc::clean_relative(&path) {
            pins.renamed(&project.id, from, &to);
        }
        Ok(to)
    })
    .await
}

/* ---------- T23a: pinned notes ---------- */

/// The area's pinned notes (and those found deleted during this launch).
#[tauri::command]
fn pins_get(project_id: String, state: State<'_, AppState>) -> pins::PinsView {
    state.pins.get(&project_id)
}

/// Pins a note or file of an area (not a bot's folder), at `index` or last.
#[tauri::command]
async fn pin_note(
    project_id: String,
    path: String,
    index: Option<usize>,
    state: State<'_, AppState>,
) -> CortexResult<pins::PinsView> {
    let project = state.project(&project_id)?;
    let store = Arc::clone(&state.pins);
    blocking(move || {
        let mut v = store.pin(&project, &path, index)?;
        v.project_id = project_id;
        Ok(v)
    })
    .await
}

#[tauri::command]
async fn unpin_note(
    project_id: String,
    path: String,
    state: State<'_, AppState>,
) -> CortexResult<pins::PinsView> {
    let store = Arc::clone(&state.pins);
    blocking(move || store.unpin(&project_id, &path)).await
}

/// The new order of the area's pins (the same paths).
#[tauri::command]
async fn pins_reorder(
    project_id: String,
    paths: Vec<String>,
    state: State<'_, AppState>,
) -> CortexResult<pins::PinsView> {
    let store = Arc::clone(&state.pins);
    blocking(move || store.reorder(&project_id, &paths)).await
}

/* ---------- T22c: area icons ---------- */

/// The icons of the areas that have one (an image's bytes as a data URL, `null` if its file is gone).
#[tauri::command]
fn area_icons(state: State<'_, AppState>) -> Vec<area_icons::AreaIconView> {
    state.pins.icons()
}

/// An emoji or a lucide icon for an area.
#[tauri::command]
async fn set_area_icon(
    project_id: String,
    kind: area_icons::IconKind,
    value: String,
    state: State<'_, AppState>,
) -> CortexResult<Vec<area_icons::AreaIconView>> {
    let project = state.project(&project_id)?;
    let store = Arc::clone(&state.pins);
    blocking(move || store.set_icon(&project.id, kind, &value)).await
}

/// An image (png or jpg ≤ 1 MB, the file the user chose) for an area, resized to 128 px.
#[tauri::command]
async fn set_area_icon_image(
    project_id: String,
    path: String,
    state: State<'_, AppState>,
) -> CortexResult<Vec<area_icons::AreaIconView>> {
    let project = state.project(&project_id)?;
    let store = Arc::clone(&state.pins);
    blocking(move || store.set_icon_image(&project.id, std::path::Path::new(&path))).await
}

/// Back to the initials.
#[tauri::command]
async fn remove_area_icon(
    project_id: String,
    state: State<'_, AppState>,
) -> CortexResult<Vec<area_icons::AreaIconView>> {
    let store = Arc::clone(&state.pins);
    blocking(move || store.remove_icon(&project_id)).await
}

#[tauri::command]
async fn create_note(
    project_id: String,
    dir: String,
    template_id: String,
    title: String,
    body: String,
    state: State<'_, AppState>,
) -> CortexResult<String> {
    let _ = template_id; // the templates live in the WebView (themes/templates.ts): the text arrives here
    let project = state.place(&project_id)?;
    let svc = Arc::clone(&state.files);
    blocking(move || svc.create_note(&project, &dir, &title, &body)).await
}

#[tauri::command]
async fn quick_open(
    project_id: String,
    query: String,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> CortexResult<Vec<files::fuzzy::Hit>> {
    let project = state.place(&project_id)?;
    let svc = Arc::clone(&state.files);
    blocking(move || svc.quick_open(&project, &query, limit.unwrap_or(30))).await
}

/* ---------- T4 smoke (debug builds only) ---------- */

/// Writes a file **from outside** (like another editor: no `FilesService`, no atomic rename) to measure
/// how long the tree and the open note take to notice.
#[cfg(debug_assertions)]
#[tauri::command]
async fn smoke_files_write(
    project_id: String,
    path: String,
    text: String,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    if !matches!(state.smoke_mode.as_deref(), Some("files" | "agentic")) {
        return Err(CortexError::NotAvailable(
            "only with CORTEX_SMOKE=files or agentic".into(),
        ));
    }
    let project = state.place(&project_id)?;
    blocking(move || {
        let root = std::path::PathBuf::from(&project.root_path);
        let p = files::doc::resolve(&root, &path)?;
        std::fs::write(&p, text).map_err(|e| CortexError::io("smoke", &e))
    })
    .await
}

/// Does the file on disk contain `needle`? (autosave really reached the disk)
#[cfg(debug_assertions)]
#[tauri::command]
async fn smoke_files_contains(
    project_id: String,
    path: String,
    needle: String,
    state: State<'_, AppState>,
) -> CortexResult<bool> {
    if state.smoke_mode.as_deref() != Some("files") {
        return Err(CortexError::NotAvailable(
            "only with CORTEX_SMOKE=files".into(),
        ));
    }
    let project = state.place(&project_id)?;
    blocking(move || {
        let root = std::path::PathBuf::from(&project.root_path);
        let p = files::doc::resolve(&root, &path)?;
        Ok(std::fs::read_to_string(p).is_ok_and(|t| t.contains(&needle)))
    })
    .await
}

/// Thresholds of the T4 criteria (ms).
#[cfg(debug_assertions)]
const FILES_LIMITS: [(&str, f64); 6] = [
    ("scanMaxTaskMs", 50.0),
    ("firstFrame200kMs", 100.0),
    ("firstFrame2mMs", 100.0),
    ("keyMedianMs", 16.0),
    ("watchNoteMs", 300.0),
    ("watchTreeMs", 300.0),
];

/// The report of the measurements made by the WebView: Rust checks the thresholds, prints the line, exits.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_files_report(report: serde_json::Value, app: AppHandle, state: State<'_, AppState>) {
    if state.smoke_mode.as_deref() != Some("files") || state.smoke_done.swap(true, Ordering::SeqCst)
    {
        return;
    }
    let num = |k: &str| report.get(k).and_then(|v| v.as_f64());
    let mut ok = report.get("error").is_none()
        && report.get("saved").and_then(|v| v.as_bool()) == Some(true)
        && num("notes").is_some_and(|n| n >= 2000.0);
    for (k, limit) in FILES_LIMITS {
        ok &= num(k).is_some_and(|v| v < limit);
    }
    // «smoke» first (serde_json sorts the keys): the script looks for the `{"smoke":` lines.
    let mut line = format!("{{\"smoke\":\"{}\"", if ok { "ok" } else { "error" });
    if let Some(o) = report.as_object() {
        for (k, v) in o {
            line.push_str(&format!(",{}:{v}", serde_json::Value::String(k.clone())));
        }
    }
    line.push('}');
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_files_write() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the files test exists only in debug builds".into(),
    ))
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_files_contains() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the files test exists only in debug builds".into(),
    ))
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_files_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the files test exists only in debug builds".into(),
    ))
}

/* ---------- T5 smoke (debug builds only) ---------- */

/// After the bot's run (done from the UI): rereads from disk the log, Attention and `bot.json` and
/// prints the run's line.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_bot_report(
    bot_id: String,
    project_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) {
    if state.smoke_mode.as_deref() != Some("bot") || state.smoke_done.swap(true, Ordering::SeqCst) {
        return;
    }
    let store = &state.bots.store;
    let config = store.get(&bot_id).ok();
    let enabled = config
        .as_ref()
        .is_some_and(|c| c.is_enabled_on(&project_id));
    let logs = store.logs(&bot_id);
    let dir = store.dir_of(&bot_id);
    let run_log = logs
        .first()
        .and_then(|l| dir.as_ref().map(|d| d.join(l)))
        .and_then(|p| std::fs::read_to_string(p).ok());
    let completed = run_log
        .as_deref()
        .is_some_and(|t| t.contains("Outcome: completed"));
    let calls_logged = run_log
        .as_deref()
        .is_some_and(|t| t.contains("cortex_propose") && t.contains("cortex_remember"));
    let on_disk: Vec<attentions::Attention> = std::fs::read(state.hub.attentions.file())
        .ok()
        .and_then(|b| serde_json::from_slice::<attentions::AttentionsFile>(&b).ok())
        .map(|f| f.items)
        .unwrap_or_default();
    let mine = |k: attentions::AttentionKind| {
        on_disk.iter().any(|a| {
            a.kind == k
                && a.is_open()
                && a.bot_id
                    .as_deref()
                    .is_some_and(|b| b.eq_ignore_ascii_case(&bot_id))
        })
    };
    let proposal = mine(attentions::AttentionKind::BotProposal);
    let memory = mine(attentions::AttentionKind::MemoryPending);
    let ok = config.is_some() && enabled && completed && calls_logged && proposal && memory;
    let line = serde_json::json!({
        "smoke": if ok { "ok" } else { "error" },
        "created": config.is_some(),
        "enabled": enabled,
        "registro": logs.len(),
        "completed": completed,
        "mcpCalls": calls_logged,
        "proposalAttention": proposal,
        "memoryAttention": memory,
    });
    // «smoke» first: serde_json sorts the keys, the script looks for `{"smoke":`.
    let mut text = format!("{{\"smoke\":\"{}\"", if ok { "ok" } else { "error" });
    if let Some(o) = line.as_object() {
        for (k, v) in o.iter().filter(|(k, _)| k.as_str() != "smoke") {
            text.push_str(&format!(",\"{k}\":{v}"));
        }
    }
    text.push('}');
    print_line(&text);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_bot_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the bot test exists only in debug builds".into(),
    ))
}

/* ---------- T6 smoke (debug builds only) ---------- */

/// Threshold of T6 criterion 4 (ms): scan of a 5,000-file repo.
#[cfg(debug_assertions)]
const AGENTIC_SCAN_LIMIT_MS: f64 = 300.0;

/// The WebView's report (map drawn, conflict, empty state, «Used by»): Rust rechecks from disk that the
/// file in conflict was not overwritten, prints the line, exits.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_agentic_report(
    report: serde_json::Value,
    conflict_project: String,
    conflict_path: String,
    outside_text: String,
    app: AppHandle,
    state: State<'_, AppState>,
) {
    if state.smoke_mode.as_deref() != Some("agentic")
        || state.smoke_done.swap(true, Ordering::SeqCst)
    {
        return;
    }
    let kept = state
        .place(&conflict_project)
        .ok()
        .and_then(|p| files::doc::resolve(std::path::Path::new(&p.root_path), &conflict_path).ok())
        .and_then(|p| std::fs::read_to_string(p).ok())
        .is_some_and(|t| t == outside_text);
    let b = |k: &str| report.get(k).and_then(|v| v.as_bool()) == Some(true);
    let big = report.get("bigScanMs").and_then(|v| v.as_f64());
    let ok = report.get("error").is_none()
        && kept
        && b("mapRendered")
        && b("conflictBanner")
        && b("emptyState")
        && b("usedByChat")
        && b("usedByBot")
        && b("runningStrip")
        && big.is_some_and(|v| v < AGENTIC_SCAN_LIMIT_MS);
    let mut line = format!(
        "{{\"smoke\":\"{}\",\"conflictKept\":{kept}",
        if ok { "ok" } else { "error" }
    );
    if let Some(o) = report.as_object() {
        for (k, v) in o {
            line.push_str(&format!(",{}:{v}", serde_json::Value::String(k.clone())));
        }
    }
    line.push('}');
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_agentic_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the map test exists only in debug builds".into(),
    ))
}

/* ---------- Pipeline smoke (T7) ---------- */

/// The WebView's report (board, run started up to the first HITL gate, «Read with AI» proposal
/// accepted): Rust rechecks from disk the notary's log, `run.json`, the gate's Attention and the
/// accepted pipeline, prints the line and exits.
#[cfg(debug_assertions)]
#[allow(clippy::too_many_arguments)]
#[tauri::command]
fn smoke_pipeline_report(
    report: serde_json::Value,
    project_id: String,
    pipeline_id: String,
    run_id: String,
    gate_id: String,
    accepted_id: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) {
    if state.smoke_mode.as_deref() != Some("pipeline")
        || state.smoke_done.swap(true, Ordering::SeqCst)
    {
        return;
    }
    let root = state
        .project(&project_id)
        .map(|p| std::path::PathBuf::from(p.root_path));
    let check = root
        .as_ref()
        .ok()
        .and_then(|r| state.pipelines.verify(r, &pipeline_id, &run_id).ok());
    let view = root.as_ref().ok().and_then(|r| {
        let pdir = pipeline::run::checked_pipeline_dir(r, &pipeline_id).ok()?;
        pipeline::run::load_run(&pdir, &run_id).ok()
    });
    let gate_waiting = view
        .as_ref()
        .and_then(|v| v.record.nodes.get(&gate_id))
        .is_some_and(|n| n.state == pipeline::run::NodeState::Gate);
    let steps_done = view
        .as_ref()
        .map(|v| {
            v.record
                .nodes
                .values()
                .filter(|n| n.state == pipeline::run::NodeState::Done)
                .count()
        })
        .unwrap_or(0);
    let attention = state.hub.attentions.stored_file().items.iter().any(|a| {
        a.kind == attentions::AttentionKind::PipelineGate
            && a.is_open()
            && a.source.id == format!("{run_id}:{gate_id}")
    });
    let accepted = match (&accepted_id, root.as_ref().ok()) {
        (Some(id), Some(r)) => pipeline::run::checked_pipeline_dir(r, id)
            .and_then(|d| pipeline::load_file(&d))
            .is_ok(),
        _ => false,
    };
    let chain = check.as_ref().is_some_and(|c| c.ok);
    let entries = check.as_ref().map(|c| c.entries).unwrap_or(0);
    let b = |k: &str| report.get(k).and_then(|v| v.as_bool()) == Some(true);
    let ok = report.get("error").is_none()
        && chain
        && gate_waiting
        && attention
        && accepted
        && b("boardRendered")
        && b("gateShown")
        && b("proposalValid");
    let mut line = format!(
        "{{\"smoke\":\"{}\",\"notaryOk\":{chain},\"notaryEntries\":{entries},\"gateWaiting\":{gate_waiting},\"stepsDone\":{steps_done},\"attention\":{attention},\"accepted\":{accepted}",
        if ok { "ok" } else { "error" }
    );
    if let Some(o) = report.as_object() {
        for (k, v) in o {
            line.push_str(&format!(",{}:{v}", serde_json::Value::String(k.clone())));
        }
    }
    line.push('}');
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_pipeline_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the pipeline test exists only in debug builds".into(),
    ))
}

/* ---------- T22e smoke ---------- */

/// The WebView's report (the Fonderia with states run up to the first HITL gate, the States view with
/// the current state highlighted and its history, zoom 200 % and Fit, the agent popover opened and
/// closed): Rust rechecks from disk the notary chain, the waiting gate and the state transition the
/// plan step recorded, prints the line and exits.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_states_report(
    report: serde_json::Value,
    project_id: String,
    pipeline_id: String,
    run_id: String,
    gate_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) {
    if state.smoke_mode.as_deref() != Some(smoke::STATES_MODE)
        || state.smoke_done.swap(true, Ordering::SeqCst)
    {
        return;
    }
    let root = state
        .project(&project_id)
        .map(|p| std::path::PathBuf::from(p.root_path));
    let check = root
        .as_ref()
        .ok()
        .and_then(|r| state.pipelines.verify(r, &pipeline_id, &run_id).ok());
    let view = root.as_ref().ok().and_then(|r| {
        let pdir = pipeline::run::checked_pipeline_dir(r, &pipeline_id).ok()?;
        pipeline::run::load_run(&pdir, &run_id).ok()
    });
    let gate_waiting = view
        .as_ref()
        .and_then(|v| v.record.nodes.get(&gate_id))
        .is_some_and(|n| n.state == pipeline::run::NodeState::Gate);
    let moves: Vec<String> = view
        .as_ref()
        .map(|v| {
            v.notary
                .iter()
                .filter_map(|e| {
                    let s = e.state.as_ref()?;
                    Some(format!(
                        "{}:{}>{}",
                        e.node_id.clone().unwrap_or_default(),
                        s.from.clone().unwrap_or_default(),
                        s.to
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let state_recorded = moves == ["plan:idea>planned"];
    let chain = check.as_ref().is_some_and(|c| c.ok);
    let b = |k: &str| report.get(k).and_then(|v| v.as_bool()) == Some(true);
    let ok = report.get("error").is_none()
        && chain
        && gate_waiting
        && state_recorded
        && [
            "boardRendered",
            "gateShown",
            "statesShown",
            "currentHighlighted",
            "zoom200",
            "fitApplied",
            "popoverOpened",
            "popoverClosed",
            "focusReturned",
            "popoverClosedOutside",
            "zoomRemembered",
        ]
        .iter()
        .all(|k| b(k))
        && report.get("historyRows").and_then(|v| v.as_u64()) == Some(1);
    let mut line = format!(
        "{{\"smoke\":\"{}\",\"notaryOk\":{chain},\"gateWaiting\":{gate_waiting},\"stateRecorded\":{state_recorded}",
        if ok { "ok" } else { "error" }
    );
    if let Some(o) = report.as_object() {
        for (k, v) in o {
            line.push_str(&format!(",{}:{v}", serde_json::Value::String(k.clone())));
        }
    }
    line.push('}');
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_states_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the pipeline states test exists only in debug builds".into(),
    ))
}

/* ---------- T9 smoke ---------- */

/// The WebView's report (table in the note, map and «Read with AI» with the plugin's agent): Rust
/// rechecks from disk that the app's scan (with the fake HOME's plugin cache) finds the agent with
/// origin marketplace and location local and that a run can start it.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_t9_report(
    report: serde_json::Value,
    project_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) {
    if state.smoke_mode.as_deref() != Some("t9") || state.smoke_done.swap(true, Ordering::SeqCst) {
        return;
    }
    let plugins_dir = agentic::scan::app_plugins_dir();
    let root = state
        .project(&project_id)
        .map(|p| std::path::PathBuf::from(p.root_path))
        .ok();
    let map = root.as_ref().and_then(|r| {
        agentic::scan::scan(r, &project_id, &agentic::scan::ScanOptions::for_app(false)).ok()
    });
    let agent = map
        .as_ref()
        .and_then(|m| m.agents.iter().find(|a| a.name == "revisore-sicurezza"));
    let origin = agent.map(|a| a.origin) == Some(agentic::Origin::Marketplace);
    let local = agent.map(|a| a.location) == Some(agentic::Location::Local);
    let runnable = root.as_ref().is_some_and(|r| {
        pipeline::run::agent_definitions(r, plugins_dir.as_deref())
            .contains_key("revisore-sicurezza")
    });
    let b = |k: &str| report.get(k).and_then(|v| v.as_bool()) == Some(true);
    let ok = report.get("error").is_none()
        && origin
        && local
        && runnable
        && [
            "noteTableLive",
            "noteTableRead",
            "sourcePipes",
            "mapAgent",
            "noRemoteBadge",
            "proposalValid",
            "inventoryAgent",
            "nodeOrigin",
            "noRemoteText",
            "noRepeats",
        ]
        .iter()
        .all(|k| b(k));
    let mut line = format!(
        "{{\"smoke\":\"{}\",\"originMarketplace\":{origin},\"locationLocal\":{local},\"runnable\":{runnable},\"pluginsDir\":{}",
        if ok { "ok" } else { "error" },
        serde_json::Value::String(
            plugins_dir
                .map(|d| d.to_string_lossy().into_owned())
                .unwrap_or_default()
        )
    );
    if let Some(o) = report.as_object() {
        for (k, v) in o {
            line.push_str(&format!(",{}:{v}", serde_json::Value::String(k.clone())));
        }
    }
    line.push('}');
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

/* ---------- T13a smoke ---------- */

/// How many screens the `english` smoke must see (see `shell/smokeEnglish.ts`).
#[cfg(debug_assertions)]
const ENGLISH_SCREENS: u64 = 19;

/// The WebView walked the screens looking for Italian: print
/// `{"smoke":"ok","italianStrings":0,"screens":N}` (with what went wrong otherwise) and quit.
/// T17: with `areas` / `areas-plant` it looked for «Project»: `{"smoke":"ok","projectStrings":0,…}`.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_english_report(report: serde_json::Value, app: AppHandle, state: State<'_, AppState>) {
    let key = match state.smoke_mode.as_deref() {
        Some("english") => "italianStrings",
        Some("areas" | "areas-plant") => "projectStrings",
        _ => return,
    };
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return;
    }
    let screens = report.get("screens").and_then(|v| v.as_u64()).unwrap_or(0);
    let found = report
        .get("found")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let missing = report
        .get("missing")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let ok = report.get("error").is_none()
        && found.is_empty()
        && missing.is_empty()
        && screens >= ENGLISH_SCREENS;
    let mut line = format!(
        "{{\"smoke\":\"{}\",\"{key}\":{},\"screens\":{screens}",
        if ok { "ok" } else { "error" },
        found.len()
    );
    if !ok {
        for k in ["found", "missing", "seen", "error"] {
            if let Some(v) = report.get(k) {
                line.push_str(&format!(",\"{k}\":{v}"));
            }
        }
    }
    line.push('}');
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

/// T25a: every file under the data folder with its SHA-256 (the update path must change none).
#[cfg(debug_assertions)]
fn data_hashes(root: &std::path::Path) -> std::collections::BTreeMap<String, String> {
    use sha2::{Digest, Sha256};
    let mut out = std::collections::BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(bytes) = std::fs::read(&p) {
                let sha: String = Sha256::digest(&bytes)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                out.insert(p.display().to_string(), sha);
            }
        }
    }
    out
}

#[cfg(debug_assertions)]
static UPDATES_SMOKE_START: std::sync::OnceLock<std::collections::BTreeMap<String, String>> =
    std::sync::OnceLock::new();
#[cfg(debug_assertions)]
static UPDATES_SMOKE_WAITED: std::sync::OnceLock<(usize, usize)> = std::sync::OnceLock::new();

/// T25a: the phases of the `updates` smoke. `start`: the data folder's hashes; `waited`: 3 s after
/// the update was found, with no click, how many downloads and recordings there were; `end`: the
/// report and the exit. T35: every phase answers the variant (`CORTEX_SMOKE_UPDATE_VARIANT`), which
/// drives the page: `""` (tampered, then verified and kept, Later), `wrong-key` / `version-mismatch`
/// (both refused, nothing kept), `cancel` (Cancel mid-download, then Download, Restart now → recorder),
/// `launch` / `launch-tampered` / `launch-old` (an update kept by an earlier run: recorded at launch,
/// or deleted because its bytes do not verify or it is not newer). T35c: `launch-older` (strictly
/// older than the app: deleted; review N6) and `launch-other-bundle` (kept for another copy of Cortex:
/// left alone, neither recorded nor deleted; review M1).
#[cfg(debug_assertions)]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdatesSmoke {
    phase: String,
    found: Option<String>,
    tampered_refused: bool,
    /// Review fix (N1): the second Download was refused too (the smoke's `wrong-key` and
    /// `version-mismatch` variants expect it; the default run expects a verified artifact).
    #[serde(default)]
    second_refused: bool,
    /// T35 (`cancel`): Cancel brought «Update available» back, with nothing kept.
    #[serde(default)]
    cancelled: bool,
    /// T35: the state after the last click (`later`, `recorded`, …).
    #[serde(default)]
    last_state: Option<String>,
    error: Option<String>,
}

#[cfg(debug_assertions)]
#[tauri::command]
async fn smoke_updates_report(
    report: UpdatesSmoke,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<String> {
    let variant = std::env::var("CORTEX_SMOKE_UPDATE_VARIANT").unwrap_or_default();
    if state.smoke_mode.as_deref() != Some(smoke::UPDATES_MODE)
        || state.smoke_done.load(Ordering::SeqCst)
    {
        return Ok(variant);
    }
    let data = state.data().path;
    let u = Arc::clone(&state.updates);
    match report.phase.as_str() {
        "start" => {
            // The app's own start-up writes (scan cache, window state) are not the update path:
            // wait until the data folder holds still (two equal snapshots 1 s apart, at most 20 s)
            // before the first check is allowed to run, then take the snapshot.
            let settled = tauri::async_runtime::spawn_blocking(move || {
                let mut before = data_hashes(&data);
                for _ in 0..20 {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    let now = data_hashes(&data);
                    if now == before {
                        break;
                    }
                    before = now;
                }
                before
            })
            .await
            .unwrap_or_default();
            let _ = UPDATES_SMOKE_START.set(settled);
            return Ok(variant);
        }
        "waited" => {
            let _ = UPDATES_SMOKE_WAITED.set((u.downloads(), u.recorded().len()));
            return Ok(variant);
        }
        _ => {}
    }
    let recorded = u.recorded();
    let expected = std::env::var("CORTEX_SMOKE_UPDATE_SHA256").unwrap_or_default();
    let valid_recorded = recorded.len() == 1
        && !expected.is_empty()
        && recorded[0].sha256 == expected
        && recorded[0].version == "0.1.1";
    // T35: what is kept on disk, and where (never inside the data folder).
    let stage = u.stage_dir();
    let kept = stage.as_deref().and_then(updates::stage_read);
    let kept_valid = kept
        .as_ref()
        .is_some_and(|k| k.version == "0.1.1" && sha256_hex(&k.bytes) == expected);
    let stage_outside = stage.as_deref().is_some_and(|d| !d.starts_with(&data));
    let nothing_kept = stage.as_deref().is_none_or(|d| !updates::stage_exists(d));
    let waited = UPDATES_SMOKE_WAITED.get().copied();
    let without_click = waited.is_none_or(|(d, r)| d > 0 || r > 0);
    let after = data_hashes(&data);
    let changed: Vec<String> = match UPDATES_SMOKE_START.get() {
        Some(before) => before
            .keys()
            .chain(after.keys())
            .filter(|k| before.get(*k) != after.get(*k))
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect(),
        None => vec!["(no snapshot at the start)".into()],
    };
    let data_changed = !changed.is_empty();
    if data_changed {
        eprintln!("updates: data files changed: {changed:?}");
    }
    let found = report.found.clone().unwrap_or_default();
    let last = report.last_state.clone().unwrap_or_default();
    // Review fix (N1): a variant serves an intact artifact whose signature must still be refused
    // (another key; signed for 0.1.0 while 0.1.1 is announced): both clicks refused, nothing kept.
    let refused_twice = report.tampered_refused && report.second_refused;
    let flow_ok = match variant.as_str() {
        "" => {
            found == "0.1.1"
                && !without_click
                && report.tampered_refused
                && kept_valid
                && stage_outside
                && last == "later"
                && recorded.is_empty()
                && u.downloads() == 2
        }
        "wrong-key" | "version-mismatch" => {
            found == "0.1.1"
                && !without_click
                && refused_twice
                && nothing_kept
                && recorded.is_empty()
                && u.downloads() == 2
        }
        "cancel" => {
            found == "0.1.1"
                && report.cancelled
                && last == "recorded"
                && valid_recorded
                && nothing_kept
                && u.downloads() == 2
        }
        "launch" => valid_recorded && nothing_kept && u.downloads() == 0,
        "launch-tampered" | "launch-old" | "launch-older" => {
            recorded.is_empty() && nothing_kept && u.downloads() == 0
        }
        "launch-other-bundle" => recorded.is_empty() && !nothing_kept && u.downloads() == 0,
        _ => false,
    };
    let ok = report.error.is_none() && flow_ok && !data_changed;
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return Ok(variant);
    }
    eprintln!(
        "updates: downloads {} · recorded {:?} · kept {:?} in {:?} · last {last:?} · waited {:?}",
        u.downloads(),
        recorded
            .iter()
            .map(|r| format!("{} {} bytes", r.version, r.bytes))
            .collect::<Vec<_>>(),
        kept.as_ref().map(|k| format!("{} {} bytes", k.version, k.bytes.len())),
        stage,
        waited
    );
    let verdict = if ok { "ok" } else { "error" };
    let line = match (&report.error, variant.as_str()) {
        (Some(e), _) => serde_json::json!({ "smoke": "error", "message": e }).to_string(),
        (None, "") => format!(
            "{{\"smoke\":\"{verdict}\",\"found\":\"{found}\",\"downloadedWithoutClick\":{without_click},\"tamperedRefused\":{},\"keptOutsideData\":{},\"state\":\"{last}\",\"dataChanged\":{data_changed}}}",
            report.tampered_refused,
            kept_valid && stage_outside
        ),
        (None, "wrong-key" | "version-mismatch") => format!(
            "{{\"smoke\":\"{verdict}\",\"variant\":\"{variant}\",\"found\":\"{found}\",\"refusedTwice\":{refused_twice},\"kept\":{},\"recorded\":{},\"dataChanged\":{data_changed}}}",
            !nothing_kept,
            recorded.len()
        ),
        (None, "cancel") => format!(
            "{{\"smoke\":\"{verdict}\",\"variant\":\"cancel\",\"found\":\"{found}\",\"cancelled\":{},\"state\":\"{last}\",\"recorded\":{},\"kept\":{},\"dataChanged\":{data_changed}}}",
            report.cancelled,
            recorded.len(),
            !nothing_kept
        ),
        (None, _) => format!(
            "{{\"smoke\":\"{verdict}\",\"variant\":\"{variant}\",\"recorded\":{},\"kept\":{},\"dataChanged\":{data_changed}}}",
            recorded.len(),
            !nothing_kept
        ),
    };
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
    Ok(variant)
}

#[cfg(debug_assertions)]
fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// T24a: what the UI saw while driving the `terminal-mode` smoke.
#[cfg(debug_assertions)]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TerminalModeSmoke {
    project_id: String,
    claude_id: String,
    shell_id: String,
    chat_id: Option<String>,
    linked_chat_mode: Option<ChatMode>,
    restart_ms: u64,
    error: Option<String>,
}

/// T24a: a new Claude Code terminal with no chat, Enter (linked chat), Plan on the tab (restart), a
/// Shell. Rereads the fake Claude's log (one `--permission-mode` per launch, the restart resumes the
/// session in Plan), the chat **from disk** (Plan) and the Shell's real argv (`ps`), then exits.
#[cfg(debug_assertions)]
#[tauri::command]
async fn smoke_terminal_mode_report(
    report: TerminalModeSmoke,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    if state.smoke_mode.as_deref() != Some(smoke::TERMINAL_MODE_MODE)
        || state.smoke_done.load(Ordering::SeqCst)
    {
        return Ok(());
    }
    let archive = chat::archive::Archive::new(&state.data().path);
    let terminals = Arc::clone(&state.terminals);
    let r = &report;
    let pid = r.project_id.to_uppercase();
    let shell_pid = terminals.process(&r.shell_id).map(|p| p.pid());
    let shell_argv = shell_pid
        .and_then(platform::process::process_args)
        .unwrap_or_default();
    let record = terminals.record(&r.claude_id);
    let sid = record
        .as_ref()
        .and_then(|t| t.claude_session_id.clone())
        .unwrap_or_default();
    let chat_on_disk = r
        .chat_id
        .as_deref()
        .and_then(|c| archive.load_chat(&pid, &c.to_uppercase(), false).ok());
    let log = std::env::var("FAKE_CLAUDE_LOG")
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    let launches: Vec<Vec<&str>> = log
        .split("--fine--\n")
        .filter(|b| !b.trim().is_empty())
        .map(|b| b.split("--cwd--\n").next().unwrap_or("").lines().collect())
        .filter(|b: &Vec<&str>| !b.contains(&"-p"))
        .collect();
    let modes = |b: &Vec<&str>| -> Vec<String> {
        b.windows(2)
            .filter(|w| w[0] == "--permission-mode")
            .map(|w| w[1].to_string())
            .collect()
    };
    let after = |b: &Vec<&str>, flag: &str| {
        b.windows(2)
            .find(|w| w[0] == flag)
            .map(|w| w[1].to_string())
    };
    let first = launches.first();
    let last = launches.last();
    let no_chat_mode = first
        .map(modes)
        .filter(|m| m.len() == 1)
        .and_then(|m| m.into_iter().next());
    let restart_mode = last
        .filter(|_| launches.len() == 2)
        .map(modes)
        .filter(|m| m.len() == 1)
        .and_then(|m| m.into_iter().next());
    let first_new = first.and_then(|b| after(b, "--session-id")).as_deref() == Some(sid.as_str());
    let restart_resumes = last.and_then(|b| after(b, "--resume")).as_deref() == Some(sid.as_str());
    let chat_follows = chat_on_disk.as_ref().map(|c| c.mode) == Some(ChatMode::Plan)
        && record.as_ref().and_then(|t| t.permission_mode) == Some(ChatMode::Plan)
        && record
            .as_ref()
            .and_then(|t| t.chat_id.clone())
            .zip(r.chat_id.clone())
            .is_some_and(|(a, b)| a.eq_ignore_ascii_case(&b));
    // The Shell is `$SHELL -l` as before T24a: nothing about permissions. Review fix (T27 N2): on
    // Unix the literal `/bin/sh -l` (the smoke sets SHELL=/bin/sh), not derived from the code.
    let derived_shell = std::iter::once(
        platform::process::shell_env()
            .unwrap_or_else(|| platform::process::FALLBACK_SHELL.to_string()),
    )
    .chain(
        platform::process::INTERACTIVE_SHELL_ARGS
            .iter()
            .map(|a| a.to_string()),
    )
    .collect::<Vec<_>>()
    .join(" ");
    let expected_shell = platform::process::SMOKE_SHELL_ARGV
        .map(String::from)
        .unwrap_or(derived_shell);
    let shell_ok = shell_argv == expected_shell;
    let mode_id = |m: Option<ChatMode>| m.map(app_settings::mode_id).unwrap_or("none");
    let ok = r.error.is_none()
        && no_chat_mode.as_deref() == Some("default")
        && r.linked_chat_mode == Some(ChatMode::ReadOnly)
        && restart_mode.as_deref() == Some("plan")
        && first_new
        && restart_resumes
        && chat_follows
        && shell_ok
        && r.restart_ms <= 1000;
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    eprintln!(
        "terminal-mode: launches {} · first new session {first_new} · restart resumes {restart_resumes} · chat follows {chat_follows} · shell argv «{shell_argv}»",
        launches.len()
    );
    let line = match &r.error {
        Some(e) => serde_json::json!({ "smoke": "error", "message": e }).to_string(),
        None => format!(
            "{{\"smoke\":\"{}\",\"noChatMode\":\"{}\",\"linkedChatMode\":\"{}\",\"restartMode\":\"{}\",\"restartMs\":{}}}",
            if ok { "ok" } else { "error" },
            no_chat_mode.as_deref().unwrap_or("none"),
            mode_id(r.linked_chat_mode),
            restart_mode.as_deref().unwrap_or("none"),
            r.restart_ms
        ),
    };
    // The terminals close before the exit: no fake process is left behind.
    for id in [&r.claude_id, &r.shell_id] {
        let _ = terminals.close(id);
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while terminals.live_count() > 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
    Ok(())
}

/// T10a: after chat, «ciao», Continue in terminal, a line in the PTY, Back to chat and a second turn,
/// rereads the chat **from disk** and the fake Claude's log.
#[cfg(debug_assertions)]
#[tauri::command]
async fn smoke_chat_terminal_report(
    project_id: String,
    chat_id: String,
    error: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    if state.smoke_mode.as_deref() != Some("chat-terminal")
        || state.smoke_done.load(Ordering::SeqCst)
    {
        return Ok(());
    }
    let archive = chat::archive::Archive::new(&state.data().path);
    let (pid, cid) = (project_id.to_uppercase(), chat_id.to_uppercase());
    let terminals = Arc::clone(&state.terminals);
    let chats = Arc::clone(&state.chats);
    let line = blocking(move || {
        // The turn just finished closes its process: a moment to let it go.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while (terminals.live_count() > 0 || chats.active_count() > 0)
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let c = archive
            .load_chat(&pid, &cid, false)
            .map_err(|_| CortexError::NotFound("Chat not found on disk.".into()))?;
        let sid = c.claude_session_id.clone().unwrap_or_default();
        let log = std::env::var("FAKE_CLAUDE_LOG")
            .ok()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default();
        let blocks: Vec<Vec<&str>> = log
            .split("--fine--\n")
            .filter(|b| !b.trim().is_empty())
            .map(|b| b.lines().collect())
            .collect();
        let resumes = |b: &Vec<&str>| {
            b.windows(2)
                .any(|w| w[0] == "--resume" && w[1].eq_ignore_ascii_case(&sid))
        };
        let print = |b: &Vec<&str>| b.contains(&"-p");
        let resume_in_terminal = blocks.iter().any(|b| !print(b) && resumes(b));
        let resume_in_chat = blocks.last().is_some_and(|b| print(b) && resumes(b));
        let spans = c
            .terminal_spans
            .iter()
            .filter(|s| s.ended_at.is_some())
            .count();
        let via = c
            .messages
            .iter()
            .filter(|m| m.via.as_deref() == Some("terminal"))
            .count();
        let leftover = terminals.live_count() + chats.active_count();
        Ok((resume_in_terminal, resume_in_chat, spans, via / 2, leftover))
    })
    .await;
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let (text, ok) = match (line, error) {
        (Ok((rt, rc, spans, turns, left)), None) => {
            let ok = rt && rc && spans == 1 && turns == 1 && left == 0;
            (
                format!(
                    "{{\"smoke\":\"{}\",\"resumeInTerminal\":{rt},\"resumeInChat\":{rc},\"spans\":{spans},\"turnsCaptured\":{turns},\"leftoverProcesses\":{left}}}",
                    if ok { "ok" } else { "error" }
                ),
                ok,
            )
        }
        (Err(e), _) => (
            serde_json::json!({ "smoke": "error", "message": e.to_string() }).to_string(),
            false,
        ),
        (_, Some(e)) => (
            serde_json::json!({ "smoke": "error", "message": e }).to_string(),
            false,
        ),
    };
    print_line(&text);
    app.exit(if ok { 0 } else { 1 });
    Ok(())
}

/// T10b: the `HOME` folder (fake, in /tmp) as it was when the `terminal-theme` smoke started.
static HOME_SNAPSHOT: std::sync::OnceLock<Option<Vec<String>>> = std::sync::OnceLock::new();

/// Every file and folder under `HOME` with size and modification date. Only if `HOME` is in `/tmp`
/// (never the real folder): otherwise `None`.
fn home_snapshot() -> Option<Vec<String>> {
    let home = std::path::PathBuf::from(std::env::var(platform::paths::HOME_ENV_KEY).ok()?);
    let canonical = home.canonicalize().ok()?;
    if !(canonical.starts_with("/tmp") || canonical.starts_with("/private/tmp")) {
        return None;
    }
    let mut out = vec![];
    let mut stack = vec![canonical];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            let Ok(m) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            let mtime = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            out.push(format!("{}|{}|{mtime}", p.display(), m.len()));
            if m.is_dir() {
                stack.push(p);
            }
        }
    }
    out.sort();
    Some(out)
}

/// T10b: after `echo a` and `false` in `/bin/zsh`, the frontend reports palette and marks; here it is
/// checked that no file under `HOME` was created or changed.
#[cfg(debug_assertions)]
#[tauri::command]
async fn smoke_terminal_theme_report(
    ansi16: bool,
    marks: u32,
    error_marks: u32,
    error: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    if state.smoke_mode.as_deref() != Some("terminal-theme")
        || state.smoke_done.swap(true, Ordering::SeqCst)
    {
        return Ok(());
    }
    let before = HOME_SNAPSHOT.get().cloned().flatten();
    let after = home_snapshot();
    let home_untouched = before.is_some() && before == after;
    let text = match error {
        Some(e) => serde_json::json!({ "smoke": "error", "message": e }).to_string(),
        None => {
            let ok = ansi16 && marks == 2 && error_marks == 1 && home_untouched;
            format!(
                "{{\"smoke\":\"{}\",\"ansi16\":{ansi16},\"marks\":{marks},\"errorMarks\":{error_marks},\"homeUntouched\":{home_untouched}}}",
                if ok { "ok" } else { "error" }
            )
        }
    };
    let ok = text.starts_with("{\"smoke\":\"ok\"");
    print_line(&text);
    app.exit(if ok { 0 } else { 1 });
    Ok(())
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_terminal_theme_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T10b test exists only in debug builds".into(),
    ))
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_updates_report() -> CortexResult<String> {
    Err(CortexError::NotAvailable(
        "the T25a test exists only in debug builds".into(),
    ))
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_terminal_mode_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T24a test exists only in debug builds".into(),
    ))
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_chat_terminal_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T10a test exists only in debug builds".into(),
    ))
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_t9_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T9 test exists only in debug builds".into(),
    ))
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_english_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T13a test exists only in debug builds".into(),
    ))
}

/* ---------- T14 smoke (debug builds only) ---------- */

/// T14: after the webview sent forged workspaces and tried Discard on a held worktree, rereads the chat
/// and `sessions.json` from disk: the chat and the terminal are in the Session's worktree, Discard was
/// refused, the worktree is still there and held by the terminal.
#[cfg(debug_assertions)]
#[tauri::command]
async fn smoke_review_report(
    report: serde_json::Value,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    if state.smoke_mode.as_deref() != Some("review") || state.smoke_done.load(Ordering::SeqCst) {
        return Ok(());
    }
    let s = |k: &str| {
        report
            .get(k)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let session = state.sessions.session(&s("sessionId"));
    let worktree = session
        .as_ref()
        .map(|x| x.worktree_path.clone())
        .unwrap_or_default();
    let project_id = session
        .as_ref()
        .map(|x| x.project_id.clone())
        .unwrap_or_default();
    let on_disk = state
        .chats
        .open(&project_id, &s("chatId"))
        .ok()
        .and_then(|c| c.workspace.path);
    let holder = state.chats.lock.holder(&worktree).map(|o| o.kind);
    let chat_ok = !worktree.is_empty()
        && s("chatPath") == worktree
        && on_disk.as_deref() == Some(worktree.as_str());
    let terminal_ok = !worktree.is_empty() && s("terminalPath") == worktree;
    let refused = report.get("discardRefused").and_then(|v| v.as_bool()) == Some(true);
    let kept = !worktree.is_empty() && std::path::Path::new(&worktree).is_dir();
    let ok = report.get("error").is_none()
        && chat_ok
        && terminal_ok
        && refused
        && kept
        && holder.as_deref() == Some("terminale");
    #[derive(serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Line {
        smoke: &'static str,
        chat_in_worktree: bool,
        terminal_in_worktree: bool,
        discard_refused: bool,
        worktree_kept: bool,
        held_by: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        report: Option<serde_json::Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        worktree: Option<String>,
    }
    let line = Line {
        smoke: if ok { "ok" } else { "error" },
        chat_in_worktree: chat_ok,
        terminal_in_worktree: terminal_ok,
        discard_refused: refused,
        worktree_kept: kept,
        held_by: holder,
        report: (!ok).then(|| report.clone()),
        worktree: (!ok).then_some(worktree),
    };
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    print_line(&serde_json::to_string(&line).unwrap_or_default());
    app.exit(if ok { 0 } else { 1 });
    Ok(())
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_review_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T14 test exists only in debug builds".into(),
    ))
}

/* ---------- T16a: ⌘W and the Notes tabs ---------- */

/// The Notes pane became visible (`true`) or went away: ⌘W closes its active tab, or the window. A
/// plain (main-thread) command, so the calls are applied in order and the menu text can change.
#[tauri::command]
fn set_notes_tabs(active: bool, state: State<'_, AppState>) {
    state.notes_tabs.store(active, Ordering::SeqCst);
    let item = state.close_item.lock().ok().and_then(|g| g.clone());
    if let Some(item) = item {
        let _ = item.set_text(menu::close_label(active));
    }
}

/// T16a smoke (`CORTEX_SMOKE=tabs`), two launches. Phase 1: three notes in tabs, one pinned, one moved,
/// unsaved text kept across a switch; the state is written at once and the app exits. Phase 2: the
/// tabs came back (order, pinned, active).
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_tabs_report(report: serde_json::Value, app: AppHandle, state: State<'_, AppState>) {
    if state.smoke_mode.as_deref() != Some("tabs") || state.smoke_done.load(Ordering::SeqCst) {
        return;
    }
    let num = |k: &str| report.get(k).and_then(|v| v.as_u64()).unwrap_or(0);
    let flag = |k: &str| report.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    let phase = num("phase");
    let error = report.get("error").cloned();
    let (ok, mut line) = if phase == 1 {
        state.ui_state.flush();
        // §2.9: back to a 2 MB note's tab in under 100 ms (the T4 first-frame measure).
        let switch_ms = report.get("switch2mMs").and_then(|v| v.as_f64());
        let ok = error.is_none()
            && num("tabs") == 3
            && num("pinned") == 1
            && flag("unsavedKept")
            && switch_ms.is_some_and(|m| (0.0..100.0).contains(&m));
        (
            ok,
            format!(
                r#"{{"smoke":"{}","phase":1,"tabs":{},"pinned":{},"unsavedKept":{},"switch2mMs":{}"#,
                if ok { "ok" } else { "error" },
                num("tabs"),
                num("pinned"),
                flag("unsavedKept"),
                report
                    .get("switch2mMs")
                    .cloned()
                    .unwrap_or(serde_json::Value::Null)
            ),
        )
    } else {
        let ok = error.is_none() && num("tabsRestored") == 3 && flag("order") && flag("active");
        (
            ok,
            format!(
                r#"{{"smoke":"{}","phase":2,"tabsRestored":{},"order":{},"active":{}"#,
                if ok { "ok" } else { "error" },
                num("tabsRestored"),
                flag("order"),
                flag("active")
            ),
        )
    };
    if let Some(e) = error {
        line.push_str(&format!(r#","error":{e}"#));
    }
    if !ok {
        if let Some(seen) = report.get("seen") {
            line.push_str(&format!(r#","seen":{seen}"#));
        }
    }
    line.push('}');
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return;
    }
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_tabs_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T16a test exists only in debug builds".into(),
    ))
}

/* ---------- T19a smoke (debug builds only) ---------- */

/// T19a smoke (`CORTEX_SMOKE=split`), two launches. Phase 1: the Knowledge pane split in two, two notes
/// and an MCP result in three tabs, one note edited and flushed; the state and the snapshot are on disk
/// (checked here) and the app exits. Phase 2: the layout came back (panes, tabs, active pane), the
/// edited text is in the editor, the MCP tab shows its snapshot.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_split_report(report: serde_json::Value, app: AppHandle, state: State<'_, AppState>) {
    if state.smoke_mode.as_deref() != Some("split") || state.smoke_done.load(Ordering::SeqCst) {
        return;
    }
    let num = |k: &str| report.get(k).and_then(|v| v.as_u64()).unwrap_or(0);
    let flag = |k: &str| report.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    let phase = num("phase");
    let mut error = report.get("error").cloned();
    let (ok, mut line) = if phase == 1 {
        state.ui_state.flush();
        // On disk: the layout in `tauri-state.json` and the MCP result's snapshot file.
        let saved = state.ui_state.snapshot();
        let layout = saved
            .projects
            .values()
            .find_map(|p| p.knowledge_layout.clone());
        let snapshot_ok = report
            .get("snapshotId")
            .and_then(|v| v.as_str())
            .and_then(|id| knowledge_snapshots::path_for(&state.gate.path(), id).ok())
            .is_some_and(|p| p.is_file());
        if error.is_none() && layout.as_ref().is_none_or(|l| l.panes.len() != 2) {
            error = Some(serde_json::Value::String(
                "knowledgeLayout not saved".into(),
            ));
        } else if error.is_none() && !snapshot_ok {
            error = Some(serde_json::Value::String("snapshot file missing".into()));
        }
        let ok = error.is_none() && num("panes") == 2 && num("tabs") == 3 && flag("mcpTab");
        (
            ok,
            format!(
                r#"{{"smoke":"{}","phase":1,"panes":{},"tabs":{},"mcpTab":{}"#,
                if ok { "ok" } else { "error" },
                num("panes"),
                num("tabs"),
                flag("mcpTab")
            ),
        )
    } else {
        let ok = error.is_none() && flag("layoutRestored") && num("panes") == 2 && num("tabs") == 3;
        (
            ok,
            format!(
                r#"{{"smoke":"{}","phase":2,"layoutRestored":{},"panes":{},"tabs":{}"#,
                if ok { "ok" } else { "error" },
                flag("layoutRestored"),
                num("panes"),
                num("tabs")
            ),
        )
    };
    if let Some(e) = error {
        line.push_str(&format!(r#","error":{e}"#));
    }
    if !ok {
        if let Some(seen) = report.get("seen") {
            line.push_str(&format!(r#","seen":{seen}"#));
        }
    }
    line.push('}');
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return;
    }
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_split_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T19a test exists only in debug builds".into(),
    ))
}

/* ---------- T19b smoke (debug builds only) ---------- */

/// T19b smoke (`CORTEX_SMOKE=editor`): the fixture set opened and saved without edits (`roundTrip`, how
/// many stayed byte-identical by Rust's own «unchanged»), one line edited, a task toggled, the editor
/// font changed. The script checks the bytes on disk again; here the editor font must be in the
/// settings file.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_editor_report(report: serde_json::Value, app: AppHandle, state: State<'_, AppState>) {
    if state.smoke_mode.as_deref() != Some("editor") || state.smoke_done.load(Ordering::SeqCst) {
        return;
    }
    let num = |k: &str| report.get(k).and_then(|v| v.as_u64()).unwrap_or(0);
    let flag = |k: &str| report.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    let mut error = report.get("error").cloned();
    let saved = settings::load(&state.gate.path(), false).0;
    if error.is_none() && (saved.editor_font != "Menlo" || saved.editor_font_size != 17) {
        error = Some(serde_json::Value::String(format!(
            "editor font not saved: {} {}",
            saved.editor_font, saved.editor_font_size
        )));
    }
    let ok = error.is_none()
        && num("roundTrip") == 12
        && flag("changedBytesOnlyEdited")
        && flag("taskToggled")
        && flag("fontApplied");
    let mut line = format!(
        r#"{{"smoke":"{}","roundTrip":{},"changedBytesOnlyEdited":{},"taskToggled":{},"fontApplied":{}"#,
        if ok { "ok" } else { "error" },
        num("roundTrip"),
        flag("changedBytesOnlyEdited"),
        flag("taskToggled"),
        flag("fontApplied")
    );
    if let Some(e) = error {
        line.push_str(&format!(r#","error":{e}"#));
    }
    if !ok {
        if let Some(seen) = report.get("seen") {
            line.push_str(&format!(r#","seen":{seen}"#));
        }
    }
    line.push('}');
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return;
    }
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_editor_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T19b test exists only in debug builds".into(),
    ))
}

/* ---------- T21c smoke (debug builds only) ---------- */

/// T21c smoke (`CORTEX_SMOKE=shell-usability`): the frontend walked the panes (one switcher, sidebar 2
/// following them), measured sidebar 2's texts at its minimum width, resized and reset it, checked the
/// editor header of a 360 px split pane and pressed ⌘,. Here: after the reset, `tauri-settings.json`
/// must not hold `sidebar2Width` (absent = the default; no format change).
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_shell_report(report: serde_json::Value, app: AppHandle, state: State<'_, AppState>) {
    if state.smoke_mode.as_deref() != Some(smoke::SHELL_MODE)
        || state.smoke_done.load(Ordering::SeqCst)
    {
        return;
    }
    let num = |k: &str| report.get(k).and_then(|v| v.as_u64()).unwrap_or(u64::MAX);
    let flag = |k: &str| report.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    let mut error = report.get("error").cloned();
    let file =
        std::fs::read_to_string(settings::settings_path(&state.gate.path())).unwrap_or_default();
    let key_on_disk = file.contains("sidebar2Width");
    if error.is_none() && key_on_disk {
        error = Some(serde_json::Value::String(
            "sidebar2Width still in tauri-settings.json after the reset".into(),
        ));
    }
    let headers = num("headers");
    let ok = error.is_none()
        && num("switchers") == 1
        && num("trees") <= 1
        && num("clippedWithoutTooltip") == 0
        && num("clippedWithTooltip") >= 1
        && num("savedWidth") == 360
        && num("widthAfterReset") == 300
        && flag("resetRemovesKey")
        && headers == 2
        && num("narrowHeaders") >= 1
        && num("modeMenus") == num("narrowHeaders")
        && num("headerOverlaps") == 0
        && num("namesWhole") == headers
        && flag("fromField")
        && num("settingsDialogs") == 1;
    let field = |k: &str| report.get(k).cloned().unwrap_or(serde_json::Value::Null);
    let mut line = format!(
        r#"{{"smoke":"{}","switchers":{},"trees":{},"sections":{},"clippedWithoutTooltip":{},"clippedWithTooltip":{},"savedWidth":{},"widthAfterReset":{},"keyAfterReset":{},"headerWidths":{},"narrowHeaders":{},"modeMenus":{},"headerOverlaps":{},"namesWhole":{},"settingsDialogs":{}"#,
        if ok { "ok" } else { "error" },
        field("switchers"),
        field("trees"),
        field("sections"),
        field("clippedWithoutTooltip"),
        field("clippedWithTooltip"),
        field("savedWidth"),
        field("widthAfterReset"),
        key_on_disk,
        field("headerWidths"),
        field("narrowHeaders"),
        field("modeMenus"),
        field("headerOverlaps"),
        field("namesWhole"),
        field("settingsDialogs"),
    );
    if let Some(e) = error {
        line.push_str(&format!(r#","error":{e}"#));
    }
    if !ok {
        for k in ["clipped", "overlapping", "steps", "fromField", "names"] {
            if let Some(v) = report.get(k) {
                line.push_str(&format!(r#","{k}":{v}"#));
            }
        }
    }
    line.push('}');
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return;
    }
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_shell_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T21c test exists only in debug builds".into(),
    ))
}

/* ---------- T21d smoke (debug builds only) ---------- */

/// T21d smoke (`CORTEX_SMOKE=mcp-ask-usability`): the frontend added an MCP with a secret after a
/// successful «Test connection» in the sheet (the note being read kept), asked one question in Ask,
/// searched, and checked each point on the live UI. Here, from disk: the entry saved without the
/// missing area and without a recorded test (the draft test records nothing), and the secret (read
/// back from the test secret store) in no file of the data folder nor in the report.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_usability_report(report: serde_json::Value, app: AppHandle, state: State<'_, AppState>) {
    if state.smoke_mode.as_deref() != Some(smoke::USABILITY_MODE)
        || state.smoke_done.load(Ordering::SeqCst)
    {
        return;
    }
    let flag = |k: &str| report.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    let num = |k: &str| report.get(k).and_then(|v| v.as_u64()).unwrap_or(u64::MAX);
    let mut error = report.get("error").cloned();
    let mut fail = |e: &str| {
        if error.is_none() {
            error = Some(serde_json::Value::from(e));
        }
    };
    let entry_id = report.get("entryId").and_then(|v| v.as_str()).unwrap_or("");
    let missing_id = report
        .get("missingAreaId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_uppercase();
    let entry = state.mcp.entry(entry_id);
    let mut leaks = 0u64;
    match &entry {
        None => fail("the entry is not in the registry"),
        Some(e) => {
            if missing_id.is_empty() || e.areas.iter().any(|a| a.eq_ignore_ascii_case(&missing_id))
            {
                fail("the entry was saved into the missing area");
            }
            if e.tested_at.is_some() {
                fail("the test before saving was recorded in the registry");
            }
            let values: Vec<String> = e
                .env
                .values()
                .filter_map(|v| match v {
                    mcp_registry::EnvValue::Secret { secret_ref } => {
                        state.mcp.secrets().get(secret_ref).ok().flatten()
                    }
                    _ => None,
                })
                .collect();
            if values.is_empty() {
                fail("no secret in the secret store");
            }
            let mut files = vec![];
            let mut stack = vec![state.gate.path()];
            while let Some(d) = stack.pop() {
                for f in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                    let p = f.path();
                    if p.is_dir() {
                        stack.push(p);
                    } else {
                        files.push(p);
                    }
                }
            }
            let text = report.to_string();
            for v in &values {
                leaks += files
                    .iter()
                    .filter(|p| {
                        std::fs::read(p)
                            .map(|b| String::from_utf8_lossy(&b).contains(v.as_str()))
                            .unwrap_or(false)
                    })
                    .count() as u64;
                if text.contains(v.as_str()) {
                    leaks += 1;
                }
            }
        }
    }
    let ok = error.is_none()
        && leaks == 0
        && flag("testedBeforeSave")
        && flag("noteKept")
        && num("askTitled") == 3
        && flag("askPlaceholder")
        && flag("titleFirst")
        && flag("plainSnippet")
        && flag("userWords")
        && flag("missingDisabled");
    let field = |k: &str| report.get(k).cloned().unwrap_or(serde_json::Value::Null);
    let mut line = format!(
        r#"{{"smoke":"{}","testedBeforeSave":{},"noteKept":{},"askTitled":{},"askPlaceholder":{},"titleFirst":{},"plainSnippet":{},"userWords":{},"missingDisabled":{},"secretLeaks":{}"#,
        if ok { "ok" } else { "error" },
        field("testedBeforeSave"),
        field("noteKept"),
        field("askTitled"),
        field("askPlaceholder"),
        field("titleFirst"),
        field("plainSnippet"),
        field("userWords"),
        field("missingDisabled"),
        leaks,
    );
    if let Some(e) = error {
        line.push_str(&format!(r#","error":{e}"#));
    }
    if !ok {
        for k in ["snippet", "hitTitle", "hitWhere", "tabs", "titles", "steps"] {
            if let Some(v) = report.get(k) {
                line.push_str(&format!(r#","{k}":{v}"#));
            }
        }
    }
    line.push('}');
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return;
    }
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_usability_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T21d test exists only in debug builds".into(),
    ))
}

/* ---------- T23a smoke (debug builds only) ---------- */

/// T23a smoke (`CORTEX_SMOKE=pinned-notes`): a change on disk made «outside Cortex» (a plain rename or
/// delete inside the smoke's area in /tmp, never through Cortex), so the watcher sees it as a user's.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_pins_disk(
    project_id: String,
    op: String,
    path: String,
    to: Option<String>,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    if state.smoke_mode.as_deref() != Some(smoke::PINS_MODE) {
        return Err(CortexError::NotAvailable("only in the T23a smoke".into()));
    }
    let project = state.project(&project_id)?;
    let root = std::path::Path::new(&project.root_path);
    if !root.starts_with("/tmp") && !root.starts_with("/private/tmp") {
        return Err(CortexError::NotAvailable(
            "the smoke's area must be in /tmp".into(),
        ));
    }
    let clean = |p: &str| {
        areas_file::clean_pin_path(p)
            .ok_or_else(|| CortexError::InvalidData("path outside the area".into()))
    };
    let from = root.join(clean(&path)?);
    match (op.as_str(), to) {
        ("rename", Some(t)) => std::fs::rename(&from, root.join(clean(&t)?)),
        ("delete", None) => std::fs::remove_file(&from),
        _ => return Err(CortexError::InvalidData("unknown smoke operation".into())),
    }
    .map_err(|e| CortexError::io("smoke disk change failed", &e))
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_pins_disk() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T23a test exists only in debug builds".into(),
    ))
}

/// T23a smoke report. Phase 1 (pinned through the UI's menus, reordered, a pinned note renamed and
/// another deleted on disk): the UI saw it; here, from disk, `tauri-areas.json` holds the final list.
/// Phase 2 (after a relaunch, one more pinned note deleted while Cortex was closed): the group came
/// back, the missing note was dropped at startup with its line, and the file says so too.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_pins_report(report: serde_json::Value, app: AppHandle, state: State<'_, AppState>) {
    if state.smoke_mode.as_deref() != Some(smoke::PINS_MODE)
        || state.smoke_done.load(Ordering::SeqCst)
    {
        return;
    }
    let num = |k: &str| report.get(k).and_then(|v| v.as_u64()).unwrap_or(0);
    let flag = |k: &str| report.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    let strs = |k: &str| -> Vec<String> {
        report
            .get(k)
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    };
    let phase = num("phase");
    let error = report.get("error").cloned();
    let pid = report
        .get("projectId")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_uppercase();
    let on_disk: Vec<String> = std::fs::read(areas_file::areas_path(&state.gate.path()))
        .ok()
        .and_then(|b| areas_file::parse(&b))
        .and_then(|f| f.pinned.get(&pid).cloned())
        .unwrap_or_default();
    let shown = strs("shown");
    let (ok, mut line) = if phase == 1 {
        let want = ["kpi-water.md", "c.md"];
        let ok = error.is_none()
            && num("pinnedViaMenus") == 3
            && flag("reordered")
            && flag("followed")
            && flag("droppedLine")
            && shown == want
            && on_disk == want;
        (
            ok,
            format!(
                r#"{{"smoke":"{}","phase":1,"pinnedViaMenus":{},"reordered":{},"followed":{},"followMs":{},"droppedLine":{},"shown":{},"onDisk":{}"#,
                if ok { "ok" } else { "error" },
                num("pinnedViaMenus"),
                flag("reordered"),
                flag("followed"),
                report
                    .get("followMs")
                    .cloned()
                    .unwrap_or(serde_json::Value::Null),
                flag("droppedLine"),
                serde_json::json!(shown),
                serde_json::json!(on_disk)
            ),
        )
    } else {
        let want = ["kpi-water.md"];
        let ok = error.is_none() && flag("startupDropLine") && shown == want && on_disk == want;
        (
            ok,
            format!(
                r#"{{"smoke":"{}","phase":2,"shown":{},"startupDropLine":{},"onDisk":{}"#,
                if ok { "ok" } else { "error" },
                serde_json::json!(shown),
                flag("startupDropLine"),
                serde_json::json!(on_disk)
            ),
        )
    };
    if let Some(e) = error {
        line.push_str(&format!(r#","error":{e}"#));
    }
    line.push('}');
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return;
    }
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_pins_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T23a test exists only in debug builds".into(),
    ))
}

/* ---------- T22c smoke (debug builds only) ---------- */

/// T22c smoke: the fixture images the script made in /tmp (`CORTEX_SMOKE_ICON_IMAGE`, a real png, and
/// `CORTEX_SMOKE_ICON_BAD`, an svg saved as `.png`), since the system dialog cannot be driven.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_icons_image(state: State<'_, AppState>) -> Vec<String> {
    if state.smoke_mode.as_deref() != Some(smoke::ICONS_MODE) {
        return vec![];
    }
    ["CORTEX_SMOKE_ICON_IMAGE", "CORTEX_SMOKE_ICON_BAD"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .filter(|p| p.starts_with("/tmp/") || p.starts_with("/private/tmp/"))
        .collect()
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_icons_image() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T22c test exists only in debug builds".into(),
    ))
}

/// T22c smoke report. Phase 1: one icon of each kind set through the UI (the image through the store,
/// the system dialog cannot be driven) and an svg refused; here, from disk, `tauri-areas.json` holds
/// the three and the stored image is a 128 px png. Phase 2 (a relaunch): the UI found each icon in the
/// five places, never the initials, then removed one; the file holds the other two.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_icons_report(report: serde_json::Value, app: AppHandle, state: State<'_, AppState>) {
    if state.smoke_mode.as_deref() != Some(smoke::ICONS_MODE)
        || state.smoke_done.load(Ordering::SeqCst)
    {
        return;
    }
    let num = |k: &str| report.get(k).and_then(|v| v.as_u64()).unwrap_or(0);
    let flag = |k: &str| report.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    let phase = num("phase");
    let error = report.get("error").cloned();
    let dir = state.gate.path();
    let file = std::fs::read(areas_file::areas_path(&dir))
        .ok()
        .and_then(|b| areas_file::parse(&b))
        .unwrap_or_default();
    let mut kinds: Vec<String> = file.icons.values().map(|i| i.kind.clone()).collect();
    kinds.sort();
    let image = file.icons.values().find(|i| i.kind == "image");
    let px = image
        .and_then(|i| std::fs::read(area_icons::icons_dir(&dir).join(&i.value)).ok())
        .and_then(|b| image::load_from_memory_with_format(&b, image::ImageFormat::Png).ok())
        .map(|img| img.width().max(img.height()))
        .unwrap_or(0);
    let (ok, mut line) = if phase == 1 {
        let ok = error.is_none()
            && num("setThroughUi") == 2
            && flag("refused")
            && kinds == ["emoji", "image", "lucide"]
            && px == area_icons::ICON_PX;
        (
            ok,
            format!(
                r#"{{"smoke":"{}","phase":1,"setThroughUi":{},"refused":{},"onDisk":{},"imagePx":{}"#,
                if ok { "ok" } else { "error" },
                num("setThroughUi"),
                flag("refused"),
                serde_json::json!(kinds),
                px
            ),
        )
    } else {
        let ok = error.is_none()
            && num("places") == 5
            && num("marks") == 15
            && num("initialsWithIcon") == 0
            && flag("removed")
            && kinds == ["image", "lucide"]
            && px == area_icons::ICON_PX;
        (
            ok,
            format!(
                r#"{{"smoke":"{}","phase":2,"places":{},"marks":{},"initialsWithIcon":{},"removed":{},"onDisk":{},"imagePx":{}"#,
                if ok { "ok" } else { "error" },
                num("places"),
                num("marks"),
                num("initialsWithIcon"),
                flag("removed"),
                serde_json::json!(kinds),
                px
            ),
        )
    };
    if let Some(e) = error {
        line.push_str(&format!(r#","error":{e}"#));
    }
    line.push('}');
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return;
    }
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_icons_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T22c test exists only in debug builds".into(),
    ))
}

/* ---------- T22f smoke (debug builds only) ---------- */

/// T22f smoke: which launch this is (`CORTEX_SMOKE_PHASE`, 1 or 2) and the fixture files the script made
/// in /tmp (`CORTEX_SMOKE_ATTACH_FILES`, colon-separated; anything outside /tmp is dropped).
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_attach_info(state: State<'_, AppState>) -> serde_json::Value {
    if state.smoke_mode.as_deref() != Some(smoke::ATTACH_MODE) {
        return serde_json::json!({ "phase": 0, "files": [] });
    }
    let phase: u32 = std::env::var(smoke::ENV_SMOKE_PHASE)
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(1);
    serde_json::json!({ "phase": phase, "files": smoke_attach_files() })
}

#[cfg(debug_assertions)]
fn smoke_attach_files() -> Vec<String> {
    std::env::var("CORTEX_SMOKE_ATTACH_FILES")
        .unwrap_or_default()
        .split(':')
        .filter(|p| p.starts_with("/tmp/") || p.starts_with("/private/tmp/"))
        .map(String::from)
        .collect()
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_attach_info() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T22f test exists only in debug builds".into(),
    ))
}

/// T22f smoke report. From the fake Claude's log (`FAKE_CLAUDE_ATTACH_LOG`: one line per path it found
/// in a prompt's «Attached files» block, with its SHA-256 if the path was reachable): `pathsArrived` =
/// the reachable paths, `identical` = those whose bytes equal a fixture source's and the copy's in the
/// data folder (an `attachments/` folder). Launch 1 also needs both thumbnails seen; launch 2 (the
/// relaunch) both thumbnails back from the copies.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_attach_report(report: serde_json::Value, app: AppHandle, state: State<'_, AppState>) {
    use sha2::{Digest, Sha256};
    if state.smoke_mode.as_deref() != Some(smoke::ATTACH_MODE)
        || state.smoke_done.load(Ordering::SeqCst)
    {
        return;
    }
    let hex = |b: &[u8]| -> String {
        Sha256::digest(b)
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect()
    };
    let sources: Vec<String> = smoke_attach_files()
        .iter()
        .filter_map(|p| std::fs::read(p).ok())
        .map(|b| hex(&b))
        .collect();
    let data = state.data().path;
    let log = std::env::var("FAKE_CLAUDE_ATTACH_LOG")
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    let (mut arrived, mut identical) = (0u64, 0u64);
    for line in log.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        let [path, sum, reach] = parts.as_slice() else {
            continue;
        };
        if *reach != "reachable" {
            continue;
        }
        arrived += 1;
        let copy_ok = std::path::Path::new(path)
            .strip_prefix(&data)
            .ok()
            .map(|r| r.to_string_lossy().into_owned())
            .and_then(|r| chat::attachments::read(&data, &r).ok())
            .is_some_and(|b| hex(&b) == *sum);
        if copy_ok && sources.iter().any(|s| s == sum) {
            identical += 1;
        }
    }
    let phase = report.get("phase").and_then(|v| v.as_u64()).unwrap_or(0);
    let thumbs = report
        .get("thumbnails")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let error = report.get("error").cloned();
    let base_ok =
        error.is_none() && sources.len() == 2 && arrived == 4 && identical == 4 && thumbs == 2;
    let (ok, mut line) = if phase == 2 {
        (
            base_ok,
            format!(
                r#"{{"smoke":"{}","pathsArrived":{arrived},"identical":{identical},"afterRestart":{}"#,
                if base_ok { "ok" } else { "error" },
                base_ok
            ),
        )
    } else {
        (
            base_ok,
            format!(
                r#"{{"smoke":"{}","phase":1,"pathsArrived":{arrived},"identical":{identical},"thumbnails":{thumbs}"#,
                if base_ok { "ok" } else { "error" }
            ),
        )
    };
    if let Some(e) = error {
        line.push_str(&format!(r#","error":{e}"#));
    }
    line.push('}');
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return;
    }
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_attach_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T22f test exists only in debug builds".into(),
    ))
}

/* ---------- T32a smoke (debug builds only) ---------- */

/// T32a: the general pasteboard's change count when the `chat-paste-files` run started.
#[cfg(debug_assertions)]
static PASTE_GENERAL_AT_START: std::sync::OnceLock<Option<i64>> = std::sync::OnceLock::new();

/// T32a smoke: puts the fixture files (`CORTEX_SMOKE_ATTACH_FILES`, under /tmp) on the **private**
/// pasteboard (`CORTEX_PASTEBOARD_NAME`) as file URLs, one item each. Refused without a private
/// pasteboard: the general one is never written.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_paste_prepare(state: State<'_, AppState>) -> CortexResult<Vec<String>> {
    if state.smoke_mode.as_deref() != Some(smoke::PASTE_MODE) {
        return Err(CortexError::NotAvailable("not the T32a smoke".into()));
    }
    let name = chat::pasteboard::private_name().ok_or_else(|| {
        CortexError::NotAvailable(format!(
            "{} must name a private pasteboard",
            chat::pasteboard::ENV_PASTEBOARD_NAME
        ))
    })?;
    let files = smoke_attach_files();
    let urls: Vec<String> = files
        .iter()
        .map(|f| chat::pasteboard::file_url_of(std::path::Path::new(f)))
        .collect();
    platform::pasteboard::put_file_urls(&name, &urls).map_err(CortexError::NotAvailable)?;
    Ok(files)
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_paste_prepare() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T32a test exists only in debug builds".into(),
    ))
}

/// T32a smoke report. `pasted`: the chips the two pastes made (the page's count); from the fake
/// Claude's log (`FAKE_CLAUDE_ATTACH_LOG`), `identical`: the reachable paths whose bytes equal a
/// fixture's and the copy's; `generalPasteboardTouched`: the general pasteboard's change count moved
/// since the run started (or could not be read). The private pasteboard is released.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_paste_report(report: serde_json::Value, app: AppHandle, state: State<'_, AppState>) {
    use sha2::{Digest, Sha256};
    if state.smoke_mode.as_deref() != Some(smoke::PASTE_MODE)
        || state.smoke_done.load(Ordering::SeqCst)
    {
        return;
    }
    let hex = |b: &[u8]| -> String {
        Sha256::digest(b)
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect()
    };
    let sources: Vec<String> = smoke_attach_files()
        .iter()
        .filter_map(|p| std::fs::read(p).ok())
        .map(|b| hex(&b))
        .collect();
    let data = state.data().path;
    let log = std::env::var("FAKE_CLAUDE_ATTACH_LOG")
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    let (mut arrived, mut identical) = (0u64, 0u64);
    for line in log.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        let [path, sum, reach] = parts.as_slice() else {
            continue;
        };
        if *reach != "reachable" {
            continue;
        }
        arrived += 1;
        let copy_ok = std::path::Path::new(path)
            .strip_prefix(&data)
            .ok()
            .map(|r| r.to_string_lossy().into_owned())
            .and_then(|r| chat::attachments::read(&data, &r).ok())
            .is_some_and(|b| hex(&b) == *sum);
        if copy_ok && sources.iter().any(|s| s == sum) {
            identical += 1;
        }
    }
    let at_start = PASTE_GENERAL_AT_START.get().copied().flatten();
    let now = platform::pasteboard::change_count(None);
    let touched = at_start.is_none() || at_start != now;
    if let Some(name) = chat::pasteboard::private_name() {
        platform::pasteboard::release(&name);
    }
    let pasted = report.get("pasted").and_then(|v| v.as_u64()).unwrap_or(0);
    let error = report.get("error").cloned();
    let ok = error.is_none()
        && sources.len() == 2
        && pasted == 4
        && arrived == 4
        && identical == 4
        && !touched;
    let mut line = format!(
        r#"{{"smoke":"{}","pasted":{pasted},"identical":{identical},"generalPasteboardTouched":{touched}"#,
        if ok { "ok" } else { "error" }
    );
    if !ok {
        line.push_str(&format!(r#","pathsArrived":{arrived}"#));
    }
    if let Some(e) = error {
        line.push_str(&format!(r#","error":{e}"#));
    }
    line.push('}');
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return;
    }
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_paste_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T32a test exists only in debug builds".into(),
    ))
}

/// T32a: `CORTEX_SMOKE=pasteboard-dump` (debug builds only): one JSON line with the item types of the
/// general pasteboard (or the private one `CORTEX_PASTEBOARD_NAME` names), **types and counts only,
/// never contents**: what Preview, Safari or the screenshot tool put there, for Francesco.
#[cfg(debug_assertions)]
fn pasteboard_dump() -> String {
    let name = chat::pasteboard::private_name();
    let items = platform::pasteboard::item_types(name.as_deref());
    serde_json::json!({
        "smoke": smoke::PASTEBOARD_DUMP_MODE,
        "pasteboard": if name.is_some() { "private" } else { "general" },
        "changeCount": platform::pasteboard::change_count(name.as_deref()),
        "items": items.len(),
        "fileUrls": items.iter().filter(|t| t.iter().any(|x| x == "public.file-url")).count(),
        "types": items,
    })
    .to_string()
}

/* ---------- T23b smoke (debug builds only) ---------- */

/// T23b smoke report (`CORTEX_SMOKE=talk-to-cortex`): the UI sent «@cortex pinna kpi-acqua» in an area
/// chat (the fake Claude called `cortex_pin_note`), saw the row in the Pinned group (`pinnedMs` from
/// the action's time), clicked Undo, then sent a name with two matches. Here, from disk: no pin left
/// in `tauri-areas.json`, and `actions.jsonl` holds exactly the pin and its undo.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_cortex_report(report: serde_json::Value, app: AppHandle, state: State<'_, AppState>) {
    if state.smoke_mode.as_deref() != Some(smoke::CORTEX_MODE)
        || state.smoke_done.load(Ordering::SeqCst)
    {
        return;
    }
    let num = |k: &str| report.get(k).and_then(|v| v.as_u64());
    let flag = |k: &str| report.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    let error = report.get("error").cloned();
    let pid = report
        .get("projectId")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_uppercase();
    let on_disk: Vec<String> = std::fs::read(areas_file::areas_path(&state.gate.path()))
        .ok()
        .and_then(|b| areas_file::parse(&b))
        .and_then(|f| f.pinned.get(&pid).cloned())
        .unwrap_or_default();
    let lines = state.cortex.log.lines();
    let ids: std::collections::BTreeSet<String> = lines.iter().map(|l| l.id.clone()).collect();
    let pin_undone = lines
        .iter()
        .any(|l| l.tool == cortex_agent::PIN && l.undone_at.is_some());
    // Every action but the one pin was taken on the ambiguous name.
    let extra = ids.len().saturating_sub(1) as u64;
    let ambiguous_acted = num("ambiguousActed").unwrap_or(1) + extra;
    let pinned_ms = num("pinnedMs");
    let undone = flag("undone") && pin_undone && on_disk.is_empty();
    let ok = error.is_none()
        && pinned_ms.is_some_and(|n| n <= 500)
        && undone
        && ambiguous_acted == 0
        && flag("ambiguousAnswered");
    let mut line = format!(
        r#"{{"smoke":"{}","pinnedMs":{},"undone":{},"ambiguousActed":{}"#,
        if ok { "ok" } else { "error" },
        pinned_ms
            .map(|n| n.to_string())
            .unwrap_or_else(|| "null".into()),
        undone,
        ambiguous_acted
    );
    if !ok {
        line.push_str(&format!(
            r#","ambiguousAnswered":{},"actions":{},"onDisk":{}"#,
            flag("ambiguousAnswered"),
            lines.len(),
            serde_json::json!(on_disk)
        ));
    }
    if let Some(e) = error {
        line.push_str(&format!(r#","error":{e}"#));
    }
    line.push('}');
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return;
    }
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_cortex_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T23b test exists only in debug builds".into(),
    ))
}

/* ---------- T18a smoke (debug builds only) ---------- */

/// T18a smoke (`CORTEX_SMOKE=knowledge-sources`): the frontend opened the Knowledge pane, counted the
/// four groups and opened a memory, a chat and a Session in read-only tabs.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_knowledge_report(report: serde_json::Value, app: AppHandle, state: State<'_, AppState>) {
    if state.smoke_mode.as_deref() != Some("knowledge-sources")
        || state.smoke_done.load(Ordering::SeqCst)
    {
        return;
    }
    let num = |k: &str| report.get(k).and_then(|v| v.as_u64()).unwrap_or(0);
    let read_only = report
        .get("readOnlyTabs")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let error = report.get("error").cloned();
    let ok = error.is_none()
        && num("groups") == 4
        && num("notes") > 0
        && num("mcp") > 0
        && num("memories") > 0
        && num("history") > 0
        && read_only;
    let mut line = format!(
        r#"{{"smoke":"{}","groups":{},"notes":{},"mcp":{},"memories":{},"history":{},"readOnlyTabs":{}"#,
        if ok { "ok" } else { "error" },
        num("groups"),
        num("notes"),
        num("mcp"),
        num("memories"),
        num("history"),
        read_only
    );
    if let Some(e) = error {
        line.push_str(&format!(r#","error":{e}"#));
    }
    line.push('}');
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return;
    }
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_knowledge_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T18a test exists only in debug builds".into(),
    ))
}

/* ---------- T21a: launch work and the Knowledge perf smoke ---------- */

/// T21a: the frontend drew its first screen: the launch work (index, triage) may start.
#[tauri::command]
fn first_screen(state: State<'_, AppState>) {
    state.launch.first_screen();
}

/// The T21a thresholds (debug build, see `scripts/smoke-t21a.sh`).
const PERF_OPEN_MS: f64 = 300.0;
const PERF_TASK_MS: f64 = 100.0;
const PERF_NOTE_ROWS: u64 = 150;
const PERF_DOM_NODES: u64 = 6000;
/// Triage starts at the latest 8 s after launch; this much slack for the thread to be scheduled.
const PERF_TRIAGE_SLACK_MS: f64 = 1000.0;

/// What failed in one area's measures (`phase` 1: the cold launch; 2: the launch with
/// `scan-cache.json`). Pure, for the tests.
pub fn perf_failures(
    phase: u64,
    area: &serde_json::Value,
    stats: &files::ScanStats,
) -> Vec<String> {
    let num = |k: &str| area.get(k).and_then(|v| v.as_f64());
    let flag = |k: &str| area.get(k).and_then(|v| v.as_bool()) == Some(true);
    let name = area.get("name").and_then(|v| v.as_str()).unwrap_or("?");
    let mut out = vec![];
    let mut fail = |what: &str| out.push(format!("{name}: {what}"));
    if stats.calls != 1 || stats.walks != 1 {
        fail(&format!(
            "scan_files calls {} walks {} (want 1 and 1)",
            stats.calls, stats.walks
        ));
    }
    if phase == 2 {
        if !num("openMs").is_some_and(|v| v < PERF_OPEN_MS) {
            fail("open to first list not under 300 ms");
        }
        if stats.from_disk_cache == 0 {
            fail("scan-cache.json not used");
        }
        return out;
    }
    if !num("expandMaxTaskMs").is_some_and(|v| v < PERF_TASK_MS) {
        fail("expanding Notes: a UI task of 100 ms or more");
    }
    if !num("expandNoteRows").is_some_and(|v| (v as u64) < PERF_NOTE_ROWS) {
        fail("too many note rows in the DOM");
    }
    if !num("expandDomNodes").is_some_and(|v| (v as u64) < PERF_DOM_NODES) {
        fail("too many DOM nodes");
    }
    if !num("filterMaxTaskMs").is_some_and(|v| v < PERF_TASK_MS) {
        fail("filter: a UI task of 100 ms or more");
    }
    if !num("filterNoteRows").is_some_and(|v| (v as u64) < PERF_NOTE_ROWS) {
        fail("filter: too many rows in the DOM");
    }
    let notes = num("notes").unwrap_or(0.0);
    if notes < 2000.0 || num("reachable") != Some(notes) {
        fail("not every note reachable by scrolling the tree");
    }
    if num("listReachable") != Some(notes) {
        fail("not every note reachable by scrolling the notes list");
    }
    for k in [
        "lastNoteShown",
        "endFocusesLast",
        "treeEndFocusesLast",
        "oneTree",
    ] {
        if !flag(k) {
            fail(k);
        }
    }
    out
}

/// The launch work's order (T21a criterion 5). Pure, for the tests.
pub fn launch_failures(s: &launch::LaunchStamps) -> Vec<String> {
    let mut out = vec![];
    let (Some(screen), Some(index), Some(triage)) =
        (s.first_screen_ms, s.index_start_ms, s.triage_start_ms)
    else {
        return vec![format!("launch work not seen: {s:?}")];
    };
    let window = s.window_ms.unwrap_or(0.0);
    if index < screen || index < window + 2000.0 - 1.0 {
        out.push("the index started before the first screen (or before 2 s)".into());
    }
    if triage < index || s.index_first_pass_ms.is_some_and(|p| triage < p) {
        out.push("triage started before the index's first pass".into());
    }
    if s.index_first_pass_ms.is_none() && triage + 1.0 < launch::TRIAGE_BY.as_secs_f64() * 1000.0 {
        out.push("triage did not wait for the index".into());
    }
    if triage > (launch::TRIAGE_BY.as_secs_f64() * 1000.0).max(index) + PERF_TRIAGE_SLACK_MS {
        out.push("triage later than 8 s after launch".into());
    }
    out
}

/// T21a smoke (`CORTEX_SMOKE=knowledge-perf`): the counters and the launch stamps so far.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_perf_stats(
    project_ids: Vec<String>,
    state: State<'_, AppState>,
) -> CortexResult<serde_json::Value> {
    if state.smoke_mode.as_deref() != Some(smoke::PERF_MODE) {
        return Err(CortexError::NotAvailable("only in the T21a smoke".into()));
    }
    let areas: serde_json::Map<String, serde_json::Value> = project_ids
        .iter()
        .map(|id| (id.clone(), serde_json::json!(state.files.scan_stats(id))))
        .collect();
    Ok(serde_json::json!({ "launch": state.launch.stamps(), "areas": areas }))
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_perf_stats() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T21a test exists only in debug builds".into(),
    ))
}

/// T21a smoke: the frontend's measures per area; here the Rust counters are added, every threshold
/// checked, one line printed, and the app exits.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_perf_report(report: serde_json::Value, app: AppHandle, state: State<'_, AppState>) {
    if state.smoke_mode.as_deref() != Some(smoke::PERF_MODE)
        || state.smoke_done.load(Ordering::SeqCst)
    {
        return;
    }
    let phase = report.get("phase").and_then(|v| v.as_u64()).unwrap_or(0);
    let mut failed: Vec<String> = vec![];
    if let Some(e) = report.get("error") {
        failed.push(format!("error: {e}"));
    }
    let mut areas = vec![];
    for a in report
        .get("areas")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
    {
        let id = a
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let stats = state.files.scan_stats(&id);
        failed.extend(perf_failures(phase, &a, &stats));
        let mut a = a;
        if let Some(o) = a.as_object_mut() {
            o.insert("scanCalls".into(), stats.calls.into());
            o.insert("scanWalks".into(), stats.walks.into());
            o.insert(
                "coldScanMs".into(),
                serde_json::json!((stats.first_walk_ms * 10.0).round() / 10.0),
            );
            o.insert("fromDiskCache".into(), stats.from_disk_cache.into());
        }
        areas.push(a);
    }
    if areas.len() != 2 {
        failed.push(format!("{} areas measured (want 2)", areas.len()));
    }
    let stamps = state.launch.stamps();
    failed.extend(launch_failures(&stamps));
    let ok = failed.is_empty();
    let line = format!(
        r#"{{"smoke":"{}","phase":{},"areas":{},"launch":{},"failed":{}}}"#,
        if ok { "ok" } else { "error" },
        phase,
        serde_json::Value::Array(areas),
        serde_json::json!(stamps),
        serde_json::json!(failed)
    );
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return;
    }
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_perf_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T21a test exists only in debug builds".into(),
    ))
}

/* ---------- T18b smoke (debug builds only) ---------- */

/// T18b smoke (`CORTEX_SMOKE=mcp-registry`): the frontend added a stdio fake MCP with a secret
/// (file backend), attached it, tested it, granted it to bot A only and ran one fake turn for A and B.
/// Here everything is rechecked from disk: the entry, its test, the fake Claude's argv log
/// (`FAKE_CLAUDE_LOG`), the call log, and every file of the data folder and the argv log searched for
/// the secret's value.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_mcp_report(report: serde_json::Value, app: AppHandle, state: State<'_, AppState>) {
    if state.smoke_mode.as_deref() != Some("mcp-registry")
        || state.smoke_done.load(Ordering::SeqCst)
    {
        return;
    }
    let s = |k: &str| {
        report
            .get(k)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let error = report.get("error").cloned();
    let entry = state.mcp.entry(&s("entryId"));
    let secret_ref = entry.as_ref().and_then(|e| {
        e.env.values().find_map(|v| match v {
            mcp_registry::EnvValue::Secret { secret_ref } => Some(secret_ref.clone()),
            _ => None,
        })
    });
    let secret = secret_ref
        .as_deref()
        .and_then(|r| state.mcp.secrets().get(r).ok().flatten());
    let added = entry.is_some()
        && secret.is_some()
        && report.get("masked") == Some(&serde_json::Value::Bool(true));
    let tested = entry.as_ref().is_some_and(|e| e.tested_at.is_some());
    let tools = entry
        .as_ref()
        .and_then(|e| e.tools.as_ref())
        .map(|t| t.len())
        .unwrap_or(0);
    // The fake Claude's runs: (args, cwd).
    let argv_log = std::env::var("FAKE_CLAUDE_LOG")
        .ok()
        .map(std::path::PathBuf::from);
    let runs: Vec<(Vec<String>, String)> = argv_log
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default()
        .split("--fine--\n")
        .filter_map(|b| b.split_once("--cwd--\n"))
        .map(|(a, c)| {
            (
                a.lines().map(str::to_string).collect(),
                c.trim().to_string(),
            )
        })
        .collect();
    let granted = |bot: &str| -> bool {
        let Some(dir) = state
            .bots
            .store
            .dir_of(bot)
            .and_then(|d| d.canonicalize().ok())
        else {
            return false;
        };
        runs.iter()
            .filter(|(_, cwd)| std::path::Path::new(cwd).canonicalize().ok().as_ref() == Some(&dir))
            .any(|(args, _)| {
                args.iter()
                    .position(|a| a == "--allowedTools")
                    .and_then(|i| args.get(i + 1))
                    .is_some_and(|v| v.split(' ').any(|t| t == "mcp__fake-docs"))
            })
    };
    let ran = |bot: &str| -> bool {
        let Some(dir) = state
            .bots
            .store
            .dir_of(bot)
            .and_then(|d| d.canonicalize().ok())
        else {
            return false;
        };
        runs.iter()
            .any(|(_, cwd)| std::path::Path::new(cwd).canonicalize().ok().as_ref() == Some(&dir))
    };
    let (a, b) = (s("botA"), s("botB"));
    let granted_a = granted(&a);
    let granted_b = granted(&b);
    // Leaks: every file under the data folder, and the argv log (the command lines).
    let mut leaks = 0u32;
    if let Some(secret) = secret.as_deref().filter(|s| !s.is_empty()) {
        let mut stack = vec![state.gate.path()];
        let mut files: Vec<std::path::PathBuf> = argv_log.into_iter().collect();
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else {
                    files.push(p);
                }
            }
        }
        for f in files {
            if std::fs::read(&f).is_ok_and(|b| String::from_utf8_lossy(&b).contains(secret)) {
                leaks += 1;
                eprintln!("secret found in {}", f.display());
            }
        }
    } else {
        leaks = u32::MAX;
    }
    let logged = state
        .mcp_log
        .read(
            &mcp_registry::log::CallFilter {
                entry_id: Some(s("entryId")),
                ..Default::default()
            },
            100,
        )
        .len();
    let ok = error.is_none()
        && added
        && tested
        && tools > 0
        && granted_a
        && !granted_b
        && ran(&a)
        && ran(&b)
        && leaks == 0
        && logged > 0;
    let mut line = format!(
        r#"{{"smoke":"{}","added":{added},"tested":{tested},"tools":{tools},"grantedA":{granted_a},"grantedB":{granted_b},"secretLeaks":{leaks},"logged":{logged}"#,
        if ok { "ok" } else { "error" },
    );
    if let Some(e) = error {
        line.push_str(&format!(r#","error":{e}"#));
    }
    line.push('}');
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return;
    }
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_mcp_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T18b test exists only in debug builds".into(),
    ))
}

/* ---------- T18c smoke (debug builds only) ---------- */

fn in_tmp(p: &std::path::Path) -> bool {
    p.starts_with("/tmp/") || p.starts_with("/private/tmp/")
}

/// T18c smoke (`CORTEX_SMOKE=knowledge-search`): deletes the index file under the running worker
/// (only in a /tmp data folder); the next round notices and builds it again from scratch.
#[cfg(debug_assertions)]
#[tauri::command]
async fn smoke_search_drop_index(state: State<'_, AppState>) -> CortexResult<()> {
    let path = state.search.file_path();
    if state.smoke_mode.as_deref() != Some("knowledge-search") || !in_tmp(&path) {
        return Err(CortexError::NotAvailable(
            "only in the knowledge-search smoke, with a data folder in /tmp".into(),
        ));
    }
    std::fs::remove_file(&path).map_err(|e| CortexError::io("Index file", &e))?;
    let index = state.search.clone();
    index.touch_all();
    // Back once the worker has noticed and built it again.
    blocking(move || {
        index.wait_idle(std::time::Duration::from_secs(20));
        Ok(())
    })
    .await
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_search_drop_index() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T18c test exists only in debug builds".into(),
    ))
}

/// T18c smoke: the frontend searched through the UI (⇧⌘F, grouped results, Enter opened one), deleted
/// the index file and searched again. Here the same is rechecked in Rust: the index file in the /tmp
/// data folder, the hits of each kind in the area, none from the other area (which has hits of its
/// own), and the rebuilt file.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_search_report(report: serde_json::Value, app: AppHandle, state: State<'_, AppState>) {
    if state.smoke_mode.as_deref() != Some("knowledge-search")
        || state.smoke_done.load(Ordering::SeqCst)
    {
        return;
    }
    let s = |k: &str| {
        report
            .get(k)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let ui = |k: &str| {
        report
            .get("hits")
            .and_then(|h| h.get(k))
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
    };
    let mut error = report.get("error").cloned();
    let (area, other, query) = (s("areaId"), s("otherAreaId"), s("query"));
    state.search.wait_idle(std::time::Duration::from_secs(10));
    let search = |areas: Vec<String>| {
        state
            .search
            .search(&search::SearchQuery {
                query: query.clone(),
                areas: Some(areas),
                groups: None,
                limit: None,
            })
            .map(|r| r.hits)
            .unwrap_or_default()
    };
    let mine = search(vec![area.clone()]);
    let theirs = search(vec![other.clone()]);
    let kind_count = |k: search::HitKind| mine.iter().filter(|h| h.kind == k).count();
    let rust_ok = (kind_count(search::HitKind::Note) + kind_count(search::HitKind::File)) > 0
        && kind_count(search::HitKind::Memory) > 0
        && kind_count(search::HitKind::Chat) > 0
        && kind_count(search::HitKind::Session) > 0;
    let other_hits = mine
        .iter()
        .filter(|h| !h.area_id.eq_ignore_ascii_case(&area))
        .count() as u64
        + report
            .get("uiOtherAreaHits")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
    let path = state.search.file_path();
    let data = state.data();
    let file_ok =
        path.is_file() && in_tmp(&path) && data.isolated && path.parent() == Some(&*data.path);
    let rebuild = report.get("rebuilt") == Some(&serde_json::Value::Bool(true)) && file_ok;
    let status = state.search.status();
    if error.is_none() && theirs.is_empty() {
        error = Some(serde_json::Value::from(
            "the other area has no hits: the scope check proves nothing",
        ));
    }
    if error.is_none() && !rust_ok {
        error = Some(serde_json::Value::from(
            "the Rust search misses a kind of hit",
        ));
    }
    let opened = report.get("opened") == Some(&serde_json::Value::Bool(true));
    if error.is_none() && !opened {
        error = Some(serde_json::Value::from("Enter did not open the result"));
    }
    let ok = error.is_none()
        && status.items > 0
        && ["notes", "memories", "chats", "sessions"]
            .iter()
            .all(|k| ui(k) > 0)
        && other_hits == 0
        && rebuild;
    let mut line = format!(
        r#"{{"smoke":"{}","indexed":{},"hits":{{"notes":{},"memories":{},"chats":{},"sessions":{}}},"otherAreaHits":{},"rebuild":{}"#,
        if ok { "ok" } else { "error" },
        status.items,
        ui("notes"),
        ui("memories"),
        ui("chats"),
        ui("sessions"),
        other_hits,
        rebuild
    );
    if let Some(e) = error {
        line.push_str(&format!(r#","error":{e}"#));
    }
    line.push('}');
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return;
    }
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_search_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T18c test exists only in debug builds".into(),
    ))
}

/// T18d smoke (`CORTEX_SMOKE=knowledge-ask`): the frontend asked through Knowledge › Ask (the fake
/// Claude called `cortex_search` and `cortex_read` and answered with citations), opened the first
/// citation, and had the bot run a turn that searched its enabled area and the other one. Rechecked
/// here from the call log: the Ask chat's calls, the citations inside the area, the bot's search
/// answered in its area and refused outside it.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_ask_report(report: serde_json::Value, app: AppHandle, state: State<'_, AppState>) {
    use crate::mcp_registry::log::CallFilter;
    if state.smoke_mode.as_deref() != Some("knowledge-ask")
        || state.smoke_done.load(Ordering::SeqCst)
    {
        return;
    }
    let s = |k: &str| {
        report
            .get(k)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_uppercase()
    };
    let (area, other, chat, bot) = (s("areaId"), s("otherAreaId"), s("askChatId"), s("botId"));
    let mut error = report.get("error").cloned();
    let mut fail = |e: &str| {
        if error.is_none() {
            error = Some(serde_json::Value::from(e));
        }
    };
    let calls = state.mcp_log.read(&CallFilter::default(), 500);
    let of = |kind: &str, id: &str, tool: &str| {
        calls
            .iter()
            .filter(|c| {
                c.agent_kind == kind && c.agent_id.eq_ignore_ascii_case(id) && c.tool == tool
            })
            .cloned()
            .collect::<Vec<_>>()
    };
    // The Ask turn: a search, then the reads, all in the area, all logged with sizes only.
    let ask_search = of("chat", &chat, search::tools::SEARCH);
    let ask_read = of("chat", &chat, search::tools::READ);
    if ask_search
        .iter()
        .filter(|c| c.ok && c.results.unwrap_or(0) > 0)
        .count()
        == 0
    {
        fail("the Ask turn has no logged cortex_search with results");
    }
    if ask_read.iter().filter(|c| c.ok).count() < 2 {
        fail("the Ask turn has fewer than two logged cortex_read");
    }
    if ask_search.iter().any(|c| c.query_length.is_none()) {
        fail("a cortex_search line without its query length");
    }
    // The citations: in the asked area, two different ones.
    let cites: Vec<String> = report
        .get("cites")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|c| c.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let parsed: Vec<_> = cites
        .iter()
        .filter_map(|c| search::tools::parse_cite(c))
        .collect();
    if parsed.len() != cites.len() || parsed.iter().any(|c| !c.area.eq_ignore_ascii_case(&area)) {
        fail("a citation is not a reference into the asked area");
    }
    if report.get("askHidden") != Some(&serde_json::Value::Bool(true)) {
        fail("the Ask chat shows in the Chat list");
    }
    let opened = report.get("opened") == Some(&serde_json::Value::Bool(true));
    if !opened {
        fail("the citation did not open its item");
    }
    // The bot: answered in its enabled area, refused in the other one.
    let bot_search = of("bot", &bot, search::tools::SEARCH);
    let in_scope = bot_search
        .iter()
        .filter(|c| {
            c.ok && c
                .area
                .as_deref()
                .is_some_and(|a| a.eq_ignore_ascii_case(&area))
                && c.results.unwrap_or(0) > 0
        })
        .count();
    let leaked = bot_search
        .iter()
        .filter(|c| {
            c.ok && c
                .area
                .as_deref()
                .is_some_and(|a| a.eq_ignore_ascii_case(&other))
        })
        .count();
    let refused = bot_search.iter().filter(|c| !c.ok).count();
    let bot_scoped = in_scope == 1 && leaked == 0;
    if !bot_scoped {
        fail("the bot's search was not answered in its area only");
    }
    let ok = error.is_none() && parsed.len() == 2 && opened && bot_scoped && refused == 1;
    let mut line = format!(
        r#"{{"smoke":"{}","citations":{},"opened":{opened},"botScoped":{bot_scoped},"refused":{refused}"#,
        if ok { "ok" } else { "error" },
        parsed.len()
    );
    if let Some(e) = error {
        line.push_str(&format!(r#","error":{e}"#));
    }
    line.push('}');
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return;
    }
    print_line(&line);
    app.exit(if ok { 0 } else { 1 });
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_ask_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T18d test exists only in debug builds".into(),
    ))
}

/* ---------- T11 smoke (debug builds only) ---------- */

/// The geometry the `restore` smoke moves the window to at the first launch (points).
#[cfg(debug_assertions)]
const SMOKE_WINDOW: (f64, f64, f64, f64) = (140.0, 120.0, 1100.0, 700.0);

/// First launch of the `restore` smoke: the frontend chose project, Files and a file and opened a live
/// shell; here the (hidden) window is moved and resized, the state saved and the app exits.
/// On exit the shell becomes «Paused · restart» and goes into `liveTerminals`.
#[cfg(debug_assertions)]
#[tauri::command]
async fn smoke_restore_first(
    error: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    if state.smoke_mode.as_deref() != Some("restore") || state.smoke_done.load(Ordering::SeqCst) {
        return Ok(());
    }
    let mut geometry = None;
    if let Some(w) = app.get_webview_window("main") {
        let (x, y, width, height) = SMOKE_WINDOW;
        let _ = w.set_position(tauri::LogicalPosition::new(x, y));
        let _ = w.set_size(tauri::LogicalSize::new(width, height));
        let _ = blocking(|| {
            std::thread::sleep(std::time::Duration::from_millis(200));
            Ok(())
        })
        .await;
        geometry = window_geometry(&w, None);
    }
    if let Some(g) = &geometry {
        state.ui_state.set_window(g.clone());
    }
    state.ui_state.flush();
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let live = state.terminals.live_count();
    let ok = error.is_none() && geometry.is_some() && live == 1;
    let text = match error {
        Some(e) => serde_json::json!({ "smoke": "error", "phase": 1, "message": e }).to_string(),
        None => format!(
            "{{\"smoke\":\"{}\",\"phase\":1,\"terminalsLive\":{live},\"window\":{}}}",
            if ok { "ok" } else { "error" },
            serde_json::to_string(&geometry).unwrap_or_default()
        ),
    };
    print_line(&text);
    app.exit(if ok { 0 } else { 1 });
    Ok(())
}

/// Second launch: the frontend says where it reopened; here the terminal processes are counted (none
/// must have restarted), the «Paused · restart» ones, and whether the window opened with the saved
/// geometry.
#[cfg(debug_assertions)]
#[allow(clippy::too_many_arguments)]
#[tauri::command]
async fn smoke_restore_report(
    project_id: String,
    location: String,
    pane: String,
    file: bool,
    error: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    if state.smoke_mode.as_deref() != Some("restore") || state.smoke_done.load(Ordering::SeqCst) {
        return Ok(());
    }
    let terminals = Arc::clone(&state.terminals);
    let (live, paused) = blocking(move || {
        // One more moment: if something were to restart by itself, it would show here.
        std::thread::sleep(std::time::Duration::from_millis(500));
        let paused = terminals
            .records(&project_id)
            .iter()
            .filter(|r| {
                r.stop_reason == Some(terminal::model::StopReason::Restart)
                    && !terminals.is_running(&r.id)
            })
            .count();
        Ok((terminals.live_count(), paused))
    })
    .await?;
    let restored = state
        .window_restored
        .lock()
        .map(|g| *g == Some(true))
        .unwrap_or(false);
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let ok = error.is_none()
        && location == "project"
        && pane == "files"
        && file
        && live == 0
        && paused == 1
        && restored;
    let text = match error {
        Some(e) => serde_json::json!({ "smoke": "error", "message": e }).to_string(),
        None => format!(
            "{{\"smoke\":\"{}\",\"location\":{},\"pane\":{},\"file\":{file},\"terminalsLive\":{live},\"terminalsPaused\":{paused},\"windowRestored\":{restored}}}",
            if ok { "ok" } else { "error" },
            serde_json::Value::String(location),
            serde_json::Value::String(pane),
        ),
    };
    print_line(&text);
    app.exit(if ok { 0 } else { 1 });
    Ok(())
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_restore_first() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T11 test exists only in debug builds".into(),
    ))
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_restore_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T11 test exists only in debug builds".into(),
    ))
}

/* ---------- T22d smoke (debug builds only) ---------- */

/// `CORTEX_SMOKE_PHASE` of the `resume-all` smoke (0 outside it).
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_resume_phase(state: State<'_, AppState>) -> u32 {
    if state.smoke_mode.as_deref() != Some(smoke::RESUME_MODE) {
        return 0;
    }
    std::env::var(smoke::ENV_SMOKE_PHASE)
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0)
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_resume_phase() -> u32 {
    0
}

/// Processes this instance has started and that are alive: its live PTYs plus its child processes
/// (shells, agents, MCP servers), counted after a quiet moment.
#[cfg(debug_assertions)]
fn smoke_processes_started(terminals: &terminal::TerminalStore) -> usize {
    std::thread::sleep(std::time::Duration::from_millis(500));
    let children = std::process::Command::new("/usr/bin/pgrep")
        .args(["-P", &std::process::id().to_string()])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .count()
        })
        .unwrap_or(0);
    terminals.live_count() + children
}

/// T22d smoke report (`CORTEX_SMOKE=resume-all`). Phase 1: the rich state is set; the state is written
/// and the UI snapshot printed, then the app quits (the shell becomes «Paused · restart»). Phase 2: the
/// same snapshot after the restore, with the processes started (none may be). Phase 3: the crash pass,
/// another area picked and its state written; the app stays up, its script kills it. Phase 4: where
/// it reopened. The script compares the two state files and the two snapshots field by field.
#[cfg(debug_assertions)]
#[tauri::command]
async fn smoke_resume_report(
    report: serde_json::Value,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    if state.smoke_mode.as_deref() != Some(smoke::RESUME_MODE)
        || state.smoke_done.load(Ordering::SeqCst)
    {
        return Ok(());
    }
    let phase = report.get("phase").and_then(|v| v.as_u64()).unwrap_or(0);
    let error = report.get("error").cloned().filter(|e| !e.is_null());
    let mut line = serde_json::Map::new();
    line.insert("phase".into(), phase.into());
    if phase == 3 {
        // The crash pass: the state is left to the coalesced writer (no flush), the app stays up.
        line.insert("smoke".into(), "ready".into());
        print_line(&serde_json::Value::Object(line).to_string());
        return Ok(());
    }
    let started = if phase == 2 || phase == 4 {
        let terminals = Arc::clone(&state.terminals);
        Some(blocking(move || Ok(smoke_processes_started(&terminals))).await?)
    } else {
        None
    };
    if phase == 1 {
        state.ui_state.flush();
    }
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let ok = error.is_none() && started.unwrap_or(0) == 0 && (1..=4).contains(&phase);
    line.insert("smoke".into(), if ok { "ok" } else { "error" }.into());
    if let Some(n) = started {
        line.insert("processesStarted".into(), n.into());
    }
    for k in ["ui", "location"] {
        if let Some(v) = report.get(k) {
            line.insert(k.into(), v.clone());
        }
    }
    if let Some(e) = error {
        line.insert("error".into(), e);
    }
    print_line(&serde_json::Value::Object(line).to_string());
    app.exit(if ok { 0 } else { 1 });
    Ok(())
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_resume_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T22d test exists only in debug builds".into(),
    ))
}

/* ---------- T12 smoke (debug builds only) ---------- */

/// Cortex worktrees of a project's repo (`git worktree list` minus the main folder).
#[cfg(debug_assertions)]
fn smoke_count_worktrees(root: &str) -> u32 {
    std::process::Command::new(platform::process::git_program())
        .args(["worktree", "list", "--porcelain"])
        .current_dir(root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .ok()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter(|l| l.starts_with("worktree "))
                .count()
                .saturating_sub(1) as u32
        })
        .unwrap_or(0)
}

#[cfg(debug_assertions)]
#[tauri::command]
async fn smoke_worktrees(project_id: String, state: State<'_, AppState>) -> CortexResult<u32> {
    if state.smoke_mode.as_deref() != Some("bot-session-proposal") {
        return Err(CortexError::NotAvailable(
            "only with CORTEX_SMOKE=bot-session-proposal".into(),
        ));
    }
    let root = state.project(&project_id)?.root_path;
    blocking(move || Ok(smoke_count_worktrees(&root))).await
}

/// After Approve: one Session and one worktree, the «Running» item started by the bot (by name),
/// the proposal approved. Prints the line and exits once the Session agent (fake) is done.
#[cfg(debug_assertions)]
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn smoke_bot_session_report(
    bot_id: String,
    project_id: String,
    proposal: bool,
    worktrees_before: u32,
    approved: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    if state.smoke_mode.as_deref() != Some("bot-session-proposal")
        || state.smoke_done.load(Ordering::SeqCst)
    {
        return Ok(());
    }
    let root = state.project(&project_id)?.root_path;
    let (hub, sessions, store) = (
        Arc::clone(&state.hub),
        Arc::clone(&state.sessions),
        Arc::clone(&state.bots.store),
    );
    let (item, after, n_sessions, name, decided) = blocking(move || {
        let want = running::Starter::Bot { id: bot_id.clone() };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        let item = loop {
            let hit = hub
                .running
                .list()
                .into_iter()
                .chain(hub.running.recent().into_iter().map(|f| f.item))
                .find(|i| i.kind == running::RunningKind::Session && i.started_by == want);
            if hit.is_some() || std::time::Instant::now() > deadline {
                break hit;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        let list = sessions.list(&project_id);
        for s in &list {
            sessions.wait_for_agent(&s.session.id, std::time::Duration::from_secs(10));
        }
        let name = store.get(&bot_id).map(|b| b.name).unwrap_or_default();
        let decided = store
            .dir(&bot_id)
            .map(|d| {
                bots::mcp::proposals(&d).items.iter().any(|p| {
                    p.status == bots::mcp::ProposalStatus::Approved
                        && p.tool.as_deref() == Some("cortex_start_session")
                })
            })
            .unwrap_or(false);
        Ok((
            item,
            smoke_count_worktrees(&root),
            list.len(),
            name,
            decided,
        ))
    })
    .await?;
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let by = item.as_ref().map(|i| match i.started_by {
        running::Starter::Bot { .. } => "bot",
        _ => "other",
    });
    let item_name = item.as_ref().and_then(|i| i.started_by_name.clone());
    let ok = proposal
        && worktrees_before == 0
        && approved
        && decided
        && after == 1
        && n_sessions == 1
        && by == Some("bot")
        && item_name.as_deref() == Some(name.as_str());
    let q = |s: Option<&str>| serde_json::to_string(&s).unwrap_or_else(|_| "null".into());
    print_line(&format!(
        "{{\"smoke\":\"{}\",\"proposal\":{proposal},\"worktreesBefore\":{worktrees_before},\"approved\":{},\"worktreesAfter\":{after},\"startedBy\":{},\"startedByName\":{}}}",
        if ok { "ok" } else { "error" },
        approved && decided,
        q(by),
        q(item_name.as_deref()),
    ));
    app.exit(if ok { 0 } else { 1 });
    Ok(())
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_worktrees() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T12 smoke exists only in debug builds".into(),
    ))
}

#[cfg(not(debug_assertions))]
#[tauri::command]
fn smoke_bot_session_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T12 smoke exists only in debug builds".into(),
    ))
}

/* ---------- Avvio ---------- */

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // T32a: the pasteboard dump touches nothing else (no data folder, no lock, no window).
    #[cfg(debug_assertions)]
    if smoke::mode().as_deref() == Some(smoke::PASTEBOARD_DUMP_MODE) {
        print_line(&pasteboard_dump());
        std::process::exit(0);
    }
    // T21a: «launch» for the staggered launch work is here.
    let launch_work = Arc::new(launch::Launch::new());
    let env = EnvSnapshot::from_process();
    let (data, lock) = data_dir::open(&env, &SystemProbe);
    let write_source = data_dir::write_source(&env, &data.path, data.isolated);
    let (loaded_settings, settings_warning) = settings::load(&data.path, data.writable);
    let smoke = smoke::enabled();
    let smoke_mode = smoke::mode();
    #[cfg(debug_assertions)]
    if smoke_mode.as_deref() == Some(smoke::PASTE_MODE) {
        let _ = PASTE_GENERAL_AT_START.set(platform::pasteboard::change_count(None));
    }
    if smoke_mode.as_deref() == Some("terminal-theme") {
        let _ = HOME_SNAPSHOT.set(home_snapshot());
    }
    let gate = Arc::new(WriteGate::new(data, Box::new(SystemProbe)));
    let edit_lock = EditLock::new();
    let chats = ChatStore::new(
        Arc::clone(&gate),
        Arc::clone(&edit_lock),
        ChatConfig::default(),
    );
    // Agent detection does not start at launch: at the first request (terminal, Session,
    // Settings › Agents), off the UI thread.
    let agent_store =
        agents::AgentStore::new(Arc::clone(&gate), agents::store::AgentsConfig::from_env());
    let terminals = terminal::TerminalStore::new(
        Arc::clone(&gate),
        Arc::clone(&agent_store),
        Arc::clone(&edit_lock),
        smoke::terminal_config(smoke_mode.as_deref()),
    );
    terminals.set_claude_renderer(loaded_settings.claude_renderer);
    chats.set_prefs(app_settings::chat_prefs(&agent_store));
    // T31c: area chats on another agent (Codex, Qwen Code, Grok), read-only, each in its engine home.
    chats.set_area_agents(Arc::new(chat::area_agents::EngineAreaAgents {
        data_dir: gate.path(),
        env: vec![],
        unverified: area_agents_smoke::runs_unverified(smoke_mode.as_deref()),
    }));
    let session_store = sessions::store::SessionStore::new(
        Arc::clone(&gate),
        Arc::clone(&agent_store),
        Arc::clone(&edit_lock),
        sessions::store::SessionsConfig::default(),
    );
    let hub = Hub::new(Arc::clone(&gate));
    let files_service = files::FilesService::new(Arc::clone(&gate));
    // Bots (T5): folders in `<data>/bots/`, bot chats in their folders, runs and schedules.
    let bot_store =
        bots::store::BotStore::new(Arc::clone(&gate), bots::store::BotStoreConfig::from_env());
    let task_store = tasks::TaskStore::new(Arc::clone(&gate));
    // T20c: the fake clock of the `bot-schedule` smoke (ignored by the app and every other mode).
    let fake_clock = smoke::fake_clock_from_env(smoke_mode.as_deref())
        .or_else(|| smoke::engine_fake_clock_from_env(smoke_mode.as_deref()));
    let mut runner_config = bots::runner::RunnerConfig::default();
    if let Some(c) = &fake_clock {
        runner_config.clock = c.clock();
    }
    // The `bot-codex` / `bot-qwen` smokes drive the adapter on the fake CLI even while the
    // capability table keeps the platform off (never the real CLI, never outside a debug smoke).
    runner_config.unverified_engines = engine_smoke::runs_unverified(smoke_mode.as_deref());
    let bot_runner = bots::runner::BotRunner::new(
        Arc::clone(&bot_store),
        Arc::clone(&task_store),
        Arc::clone(&hub),
        runner_config,
    );
    let bot_chats = {
        let bs = Arc::clone(&bot_store);
        let archive = chat::archive::Archive::with_dirs(
            bot_store.root.clone(),
            Arc::new(move |id| bs.dir_of(id).map(|d| d.join("chats"))),
        );
        ChatStore::new_for_bots(
            Arc::clone(&gate),
            Arc::clone(&edit_lock),
            ChatConfig::default(),
            archive,
        )
    };
    bot_chats.set_hub(Arc::clone(&hub));
    bot_chats.set_planner(bot_runner.chat_planner());
    // T31b: the watchdog's default from Settings › Bots.
    bot_runner.set_no_output_default(loaded_settings.no_output_minutes());
    {
        // T22a: a bot chat on another platform (Codex) starts its own CLI.
        let runner = Arc::downgrade(&bot_runner);
        bot_chats.set_bin_resolver(Arc::new(move |bot_id| {
            runner.upgrade().and_then(|r| r.chat_bin(bot_id))
        }));
        // T22f: attachments only where the turn reads files (Claude Code bots).
        let runner = Arc::downgrade(&bot_runner);
        bot_chats.set_file_reader(Arc::new(move |bot_id| {
            runner.upgrade().is_some_and(|r| r.reads_files(bot_id))
        }));
    }
    let bots_service = bots::BotsService::new(
        Arc::clone(&bot_store),
        Arc::clone(&task_store),
        Arc::clone(&bot_runner),
        Arc::clone(&bot_chats),
        Arc::clone(&hub),
    );
    if let Some(c) = fake_clock {
        bots_service.scheduler.use_fake_clock(c);
    }
    // T20b: «To triage» (notes tagged #triage) as tasks for the opted-in bots; a closed triage task
    // marks its item handled.
    let triage_service = triage::TriageService::new(
        Arc::clone(&gate),
        Arc::clone(&task_store),
        Arc::clone(&bot_store),
        triage::TriageService::project_areas(gate.path()),
    );
    {
        let runner = Arc::downgrade(&bot_runner);
        triage_service.set_dispatch(Arc::new(move |t| {
            if let Some(r) = runner.upgrade() {
                r.task_created(t);
            }
        }));
        let tr = Arc::downgrade(&triage_service);
        bot_runner.set_on_task_closed(Arc::new(move |t| {
            if let Some(x) = tr.upgrade() {
                x.on_task_closed(t);
            }
        }));
    }
    // T18b: the MCP registry (secrets in the Keychain; a test backend only in debug builds with
    // CORTEX_SECRET_BACKEND), the call log, and the first-start migration (existing bots keep only
    // `cortex_*`).
    let mcp_registry = mcp_registry::McpRegistry::new(
        Arc::clone(&gate),
        Arc::from(mcp_registry::secrets::from_env(&gate.path())),
    );
    let mcp_log = mcp_registry::log::McpLog::new(Arc::clone(&gate));
    let mcp_areas = Arc::new(mcp_commands::AppAreas {
        gate: Arc::clone(&gate),
    });
    mcp_registry.migrate(
        &bot_store
            .list()
            .into_iter()
            .map(|(_, c)| c.id)
            .collect::<Vec<_>>(),
    );
    session_store.set_mcp_hook(Arc::new(mcp_commands::AppSessionMcp {
        registry: Arc::clone(&mcp_registry),
        areas: Arc::clone(&mcp_areas),
    }));
    let call_sink = mcp_commands::chat_call_sink(
        Arc::clone(&mcp_registry),
        Arc::clone(&mcp_areas),
        Arc::clone(&mcp_log),
    );
    chats.set_mcp_sink(Arc::clone(&call_sink));
    bot_chats.set_mcp_sink(call_sink);
    // T18c: the search index over the areas' knowledge (built off the UI thread, kept current by the
    // area watchers and by Cortex's own writes).
    let knowledge_index = search::KnowledgeIndex::new(
        Arc::clone(&gate),
        Arc::new(search_commands::AppIndexHost {
            gate: Arc::clone(&gate),
            knowledge: knowledge::AppKnowledge {
                bots: Arc::clone(&bot_store),
                chats: Arc::clone(&chats),
                sessions: Arc::clone(&session_store),
            },
        }),
        search::IndexOptions {
            excluded: search_commands::excluded_paths(&gate.path()),
            ..Default::default()
        },
    );
    // T18d: Knowledge › Ask: its turns get only `cortex_search` / `cortex_read` on the chat's area.
    {
        let dir = gate.path();
        let log = Arc::clone(&mcp_log);
        chats.set_ask_planner(ask::planner(ask::AskConfig {
            run_dir: bots::mcp::run_dir(&gate.path()),
            relay: None,
            index: knowledge_index.clone(),
            areas: Arc::new(move || {
                projects::load(&dir, false)
                    .projects
                    .into_iter()
                    .map(|p| search::tools::AreaName {
                        id: p.id.to_uppercase(),
                        name: p.name,
                    })
                    .collect()
            }),
            log: Some(Arc::new(move |calls| {
                let _ = log.append(calls);
            })),
            model: None,
        }));
    }
    // T33b: a Full set by a bot holds only while the bot may hold it (checked before every turn).
    {
        let full_check = bots::mcp::full_check(Arc::clone(&bot_store));
        chats.set_bot_full_check(Arc::clone(&full_check));
        bot_chats.set_bot_full_check(full_check);
    }
    let bot_app_host = Arc::new(bot_host::AppHost {
        gate: Arc::clone(&gate),
        chats: Arc::clone(&chats),
        bot_chats: Some(Arc::clone(&bot_chats)),
        terminals: Arc::clone(&terminals),
        sessions: Arc::clone(&session_store),
        runner: Arc::downgrade(&bot_runner),
        mcp: Some((
            Arc::clone(&mcp_registry),
            Arc::clone(&mcp_areas),
            Arc::clone(&mcp_log),
        )),
        knowledge: Some(knowledge_index.clone()),
    });
    bots_service.set_host(Arc::clone(&bot_app_host) as Arc<dyn bots::mcp::BotHost>);
    chats.set_hub(Arc::clone(&hub));
    terminals.set_hub(Arc::clone(&hub));
    session_store.set_hub(Arc::clone(&hub));
    // T10a: a single live owner per Claude session, between chats and terminals.
    let owners = claude_session::OwnerRegistry::new();
    let chat_terminals =
        chat_terminal::ChatTerminals::install(Arc::clone(&chats), &terminals, Arc::clone(&owners));
    // Pipelines (T7): steps as Claude Code turns or bot runs, worktrees as Sessions.
    let pipeline_exec = Arc::new(pipeline::exec::CortexExecutor::default());
    let bot_steps = pipeline_host::BotSteps::new(&bot_runner, Arc::clone(&bot_store));
    pipeline_exec.set_bot_bridge(Arc::new(move |job, stop| bot_steps.turn(job, stop)));
    let pipeline_exec: Arc<dyn pipeline::run::Executor> = pipeline_exec;
    let pipeline_engine = pipeline::run::Engine::new(
        Arc::clone(&gate),
        Arc::clone(&hub),
        Arc::clone(&pipeline_exec),
        pipeline::run::EngineConfig {
            anchors: Some(gate.path().join("pipeline-anchors")),
            // The agents of the plugins installed on this Mac (T9).
            plugins_dir: agentic::scan::app_plugins_dir(),
            ..Default::default()
        },
    );
    pipeline_engine.set_host(Arc::new(pipeline_host::AppPipelineHost {
        gate: Arc::clone(&gate),
        sessions: Arc::clone(&session_store),
        bots: Arc::clone(&bot_store),
    }));
    // T12: the names behind the starters of «Running», resolved when the list is read.
    hub.running.set_namer(starter_names::namer(
        &bot_store,
        &chats,
        Some(&pipeline_engine),
    ));
    let pipelines_service = pipeline::PipelineService::new(
        Arc::clone(&gate),
        Arc::clone(&pipeline_engine),
        pipeline_exec,
    );
    // T11: where you left off. Entries of vanished projects and bots are removed at write time (not if
    // `projects.json` is unreadable: better keep them than lose them).
    let ui_state = app_state::StateStore::open(
        Arc::clone(&gate),
        loaded_settings.last_location.as_ref(),
        app_state::STATE_DEBOUNCE,
    );
    {
        let dir = gate.path();
        let bs = Arc::clone(&bot_store);
        ui_state.set_known(Arc::new(move || {
            let p = projects::load(&dir, false);
            if p.warning.is_some() && p.projects.is_empty() {
                return None;
            }
            Some(app_state::Known {
                projects: p.projects.into_iter().map(|p| p.id).collect(),
                bots: bs.list().into_iter().map(|(_, c)| c.id).collect(),
            })
        }));
    }
    // T23a: the pinned notes. Entries of vanished areas go at the next write (not if `projects.json`
    // is unreadable); moves are followed from every area watcher's groups.
    let pins = pins::PinStore::open(Arc::clone(&gate), pins::DROP_GRACE);
    {
        let dir = gate.path();
        pins.set_known(Arc::new(move || {
            let p = projects::load(&dir, false);
            if p.warning.is_some() && p.projects.is_empty() {
                return None;
            }
            Some(p.projects.into_iter().map(|p| p.id).collect())
        }));
        let store = Arc::clone(&pins);
        files_service.set_on_watch(Arc::new(move |area, changes| {
            store.on_changes(area, changes)
        }));
    }
    // T23b: Cortex as an agent: `@cortex` in area and bot chats, and the Cortex chat
    // (`<data>/cortex/chats/`, resumed like a bot chat: no process at startup).
    let cortex_host = Arc::new(cortex_commands::AppCortexHost {
        gate: Arc::clone(&gate),
        pins: Arc::clone(&pins),
        files: Arc::clone(&files_service),
        index: knowledge_index.clone(),
        bots: Arc::clone(&bot_store),
        pipelines: Arc::clone(&pipelines_service),
        ui_state: Arc::clone(&ui_state),
        status: Arc::clone(&bot_app_host),
        emit: Mutex::new(None),
    });
    let cortex =
        cortex_agent::Cortex::new(Arc::clone(&cortex_host) as Arc<dyn cortex_agent::CortexHost>);
    let cortex_chats = {
        let dir = cortex_agent::home(&gate.path()).join(cortex_agent::CHATS_DIR);
        let d = dir.clone();
        let archive = chat::archive::Archive::with_dirs(dir, Arc::new(move |_| Some(d.clone())));
        ChatStore::new_for_cortex(
            Arc::clone(&gate),
            Arc::clone(&edit_lock),
            ChatConfig::default(),
            archive,
        )
    };
    {
        let planner = cortex_agent::planner(cortex_agent::PlannerConfig {
            run_dir: bots::mcp::run_dir(&gate.path()),
            relay: None,
            cortex: Arc::clone(&cortex),
            model: None,
        });
        chats.set_cortex_planner(Arc::clone(&planner));
        bot_chats.set_cortex_planner(Arc::clone(&planner));
        cortex_chats.set_cortex_planner(planner);
    }
    // T21b: the index and triage read the areas' snapshots (no walks of their own).
    knowledge_index.set_area_files(Arc::clone(&files_service) as Arc<dyn files::AreaFiles>);
    triage_service.set_area_files(Arc::clone(&files_service) as Arc<dyn files::AreaFiles>);
    if matches!(
        smoke_mode.as_deref(),
        Some(smoke::PERF_MODE | smoke::WRITES_MODE)
    ) {
        files_service.count_answer_bytes(true);
        writes_smoke::no_app_nap();
    }
    {
        // Cortex's own writes: the watcher's echo of a save is dropped (FilesService), so the index
        // and triage hear of them here.
        let index = knowledge_index.clone();
        let tr = Arc::clone(&triage_service);
        let pin_store = Arc::clone(&pins);
        files_service.set_on_written(Arc::new(move |pid, paths| {
            pin_store.touched(pid, paths);
            index.touch_paths(pid, paths, false);
            tr.queue_paths(pid, paths);
        }));
    }
    // T25a: the updater's config (bundled through a CI overlay, or the debug-only override). Without a
    // key and an endpoint the plugin is not registered at all: no timer, no request.
    let mut context = tauri::generate_context!();
    let updater_config = updates::resolve(
        context.config().plugins.0.get("updater"),
        updates::override_from_env(),
    );
    match &updater_config {
        Some(v) => {
            context
                .config_mut()
                .plugins
                .0
                .insert("updater".into(), v.clone());
        }
        None => {
            context.config_mut().plugins.0.remove("updater");
        }
    }
    let updates_service = updates::Updates::new(
        updater_config.is_some(),
        context.config().version.as_deref().unwrap_or("0.0.0"),
    );
    // T35: a build made with RELEASE_UNSIGNED_MAC_UPDATES (About: «Updates from GitHub (not Apple-signed)»).
    updates_service.set_unsigned_updates(
        context
            .config()
            .plugins
            .0
            .get("cortex")
            .and_then(|c| c.get("unsignedMacUpdates"))
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
    );
    let state = AppState {
        gate: Arc::clone(&gate),
        lock: Mutex::new(lock),
        write_source,
        settings: Mutex::new(loaded_settings),
        settings_warning,
        smoke,
        smoke_mode: smoke_mode.clone(),
        smoke_done: Arc::new(AtomicBool::new(false)),
        projects_warning: Mutex::new(None),
        chats: Arc::clone(&chats),
        watcher: Mutex::new(None),
        agents: agent_store,
        terminals: Arc::clone(&terminals),
        sessions: Arc::clone(&session_store),
        hub: Arc::clone(&hub),
        files: Arc::clone(&files_service),
        flush: Arc::new(FlushOnExit::default()),
        bots: Arc::clone(&bots_service),
        pipelines: Arc::clone(&pipelines_service),
        chat_terminals,
        ui_state: Arc::clone(&ui_state),
        window_restored: Mutex::new(None),
        notes_tabs: AtomicBool::new(false),
        close_item: Mutex::new(None),
        mcp: mcp_registry,
        mcp_log,
        search: knowledge_index.clone(),
        triage: Arc::clone(&triage_service),
        launch: Arc::clone(&launch_work),
        pins: Arc::clone(&pins),
        cortex: Arc::clone(&cortex),
        cortex_chats: Arc::clone(&cortex_chats),
        cortex_host: Arc::clone(&cortex_host),
        updates: Arc::clone(&updates_service),
        pasteboard: chat::pasteboard::app_pasteboard(),
    };

    let mut builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init());
    if updater_config.is_some() {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }
    let app = builder
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            boot_info,
            real_data_status,
            disable_real_data_writing,
            list_projects,
            set_settings,
            smoke_report,
            first_screen,
            smoke_perf_stats,
            smoke_perf_report,
            writes_smoke::smoke_writes_start,
            writes_smoke::smoke_writes_stats,
            writes_smoke::smoke_writes_report,
            add_project,
            remove_project,
            rename_project,
            set_project_theme,
            list_chats,
            load_chat,
            create_chat,
            rename_chat,
            archive_chat,
            unarchive_chat,
            duplicate_chat,
            set_chat_mode,
            chat_full_mode_confirmed,
            revoke_chat_full_mode,
            set_chat_workspace,
            list_workspaces,
            send_message,
            attach_files,
            paste_attachments,
            attach_pasted,
            discard_attachment,
            read_attachment,
            attachments_exist,
            reveal_attachment,
            retry_turn,
            stop_turn,
            continue_waiting,
            allow_denied,
            dismiss_notice,
            notice_suggestions,
            restart_with_summary,
            continue_with_agent,
            area_default_agents,
            set_area_default_agent,
            lock_status,
            smoke_chat_report,
            list_agents,
            detect_agents,
            list_terminals,
            open_terminal,
            terminal_brains,
            switch_terminal,
            reopen_terminal,
            write_terminal,
            resize_terminal,
            close_terminal,
            terminal_settings,
            set_terminal_settings,
            list_sessions,
            start_session,
            attach_session_log,
            session_diff,
            approve_session,
            discard_session,
            stop_session,
            smoke_terminal_report,
            smoke_session_report,
            list_attentions,
            resolve_attention,
            list_running,
            stop_running,
            set_focus,
            get_app_settings,
            set_app_settings,
            list_themes,
            import_theme,
            smoke_attention_file,
            smoke_attention_report,
            knowledge_sources,
            mcp_commands::mcp_registry,
            mcp_commands::mcp_save_entry,
            mcp_commands::mcp_remove_entry,
            mcp_commands::mcp_attach,
            mcp_commands::mcp_test,
            mcp_commands::mcp_test_draft,
            mcp_commands::knowledge_snapshot_mcp,
            mcp_commands::mcp_scope,
            mcp_commands::mcp_set_grant,
            mcp_commands::mcp_set_own,
            mcp_commands::mcp_policy,
            mcp_commands::mcp_set_policy,
            mcp_commands::mcp_calls,
            search_commands::search_knowledge,
            search_commands::knowledge_index_status,
            search_commands::cancel_knowledge_index,
            search_commands::resume_knowledge_index,
            smoke_search_drop_index,
            smoke_search_report,
            smoke_ask_report,
            read_knowledge,
            knowledge_snapshot_save,
            knowledge_snapshot_read,
            knowledge_snapshot_delete,
            scan_files,
            files_changes,
            read_file,
            file_status,
            write_note,
            rename_path,
            pins_get,
            pin_note,
            unpin_note,
            pins_reorder,
            area_icons,
            set_area_icon,
            set_area_icon_image,
            remove_area_icon,
            create_note,
            quick_open,
            smoke_files_write,
            smoke_files_contains,
            smoke_files_report,
            files_flushed,
            bot_commands::list_bots,
            bot_commands::get_bot,
            bot_commands::bot_templates,
            bot_commands::bot_draft_from_words,
            bot_commands::bot_capabilities,
            bot_commands::create_bot,
            bot_commands::update_bot,
            bot_commands::bot_raw,
            bot_commands::write_bot_raw,
            bot_commands::set_bot_flags,
            bot_commands::duplicate_bot,
            bot_commands::delete_bot,
            bot_commands::set_bot_enabled,
            bot_commands::set_bots_paused,
            bot_commands::run_bot_now,
            bot_commands::stop_bot,
            bot_commands::bot_logs,
            bot_commands::soul_history,
            bot_commands::soul_version,
            bot_commands::restore_soul,
            bot_commands::soul_proposal,
            bot_commands::apply_soul_proposal,
            bot_commands::discard_soul_proposal,
            bot_commands::bot_memory,
            bot_commands::write_bot_memory,
            bot_commands::approve_memory,
            bot_commands::reject_memory,
            bot_commands::undo_memory,
            bot_commands::bot_tasks,
            bot_commands::assign_task,
            bot_commands::bot_proposals,
            bot_commands::project_bot_queue,
            bot_commands::set_project_max_bots,
            smoke_bot_report,
            agentic_commands::scan_agentic,
            agentic_commands::read_agent,
            agentic_commands::write_agent,
            agentic_commands::list_marketplaces,
            agentic_commands::plugin_action,
            agentic_commands::probe_mcp,
            smoke_agentic_report,
            pipeline_commands::list_pipelines,
            pipeline_commands::load_pipeline,
            pipeline_commands::load_run,
            pipeline_commands::save_pipeline,
            pipeline_commands::validate_pipeline,
            pipeline_commands::start_run,
            pipeline_commands::stop_run,
            pipeline_commands::gate_decision,
            pipeline_commands::answer_question,
            pipeline_commands::verify_notary,
            pipeline_commands::infer_pipeline,
            smoke_pipeline_report,
            smoke_states_report,
            smoke_t9_report,
            smoke_english_report,
            smoke_review_report,
            continue_in_terminal,
            return_to_chat,
            claude_session_owner,
            create_workspace_session,
            folder_check,
            chat_to_new_session,
            smoke_chat_terminal_report,
            set_terminal_mode,
            smoke_terminal_mode_report,
            updater_status,
            updater_window_shown,
            updater_check,
            updater_download,
            updater_cancel,
            updater_later,
            updater_restart_now,
            smoke_updates_report,
            set_terminal_appearance,
            smoke_terminal_theme_report,
            load_state,
            update_state,
            take_live_terminals,
            reveal_data_dir,
            set_notes_tabs,
            smoke_tabs_report,
            smoke_split_report,
            smoke_editor_report,
            smoke_shell_report,
            smoke_usability_report,
            smoke_pins_disk,
            smoke_pins_report,
            smoke_icons_image,
            smoke_icons_report,
            smoke_attach_info,
            smoke_paste_prepare,
            smoke_paste_report,
            smoke_attach_report,
            smoke_knowledge_report,
            smoke_mcp_report,
            smoke_restore_first,
            smoke_restore_report,
            smoke_resume_phase,
            smoke_resume_report,
            smoke_worktrees,
            smoke_bot_session_report,
            triage_commands::list_triage,
            triage_commands::mark_triage_handled,
            triage_commands::smoke_checks_triage,
            cortex_commands::cortex_actions,
            cortex_commands::cortex_undo,
            cortex_commands::cortex_confirm,
            cortex_commands::cortex_off_areas,
            cortex_commands::set_cortex_allowed,
            smoke_cortex_report
        ])
        .on_menu_event(|app, event| {
            // T21c: «Settings…» (⌘,) opens Settings in the UI.
            if menu::opens_settings(event.id().as_ref()) {
                let _ = app.emit_to("main", menu::OPEN_SETTINGS_EVENT, ());
                return;
            }
            // T35: «About Cortex Tauri» opens the in-app About (version, updates).
            if menu::opens_about(event.id().as_ref()) {
                let _ = app.emit_to("main", menu::OPEN_ABOUT_EVENT, ());
                return;
            }
            let state = app.state::<AppState>();
            let notes = state.notes_tabs.load(Ordering::SeqCst);
            match menu::close_action(event.id().as_ref(), notes) {
                Some(menu::CloseAction::CloseTab) => {
                    let _ = app.emit_to("main", menu::CLOSE_TAB_EVENT, ());
                }
                Some(menu::CloseAction::CloseWindow) => {
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.close();
                    }
                }
                None => {}
            }
        })
        .setup(move |app| {
            // T35: where a verified update is kept (the app's cache folder, never the data folder), and
            // a kept one installs now, before the window opens (Later, then a quit that did not install
            // it). Installed: relaunch into it. Debug builds record it instead.
            {
                let state = app.state::<AppState>();
                let u = Arc::clone(&state.updates);
                u.set_stage_dir(updates::stage_dir_for(
                    app.path().app_cache_dir().ok(),
                    &state.data().path,
                ));
                // T35c (review M1): only the instance holding the data folder's lock downloads or installs.
                u.set_owner(state.lock.lock().is_ok_and(|g| g.is_some()));
                // T35c (review L1): the error a failed install left, for About.
                u.load_last_install_error();
                // T35c (review M3): this build was installed by an in-app update: a Keychain refusal says why.
                crate::platform::secrets::set_after_update(
                    u.installed_by_update() && u.view().unsigned_updates,
                );
                match u.install_at_launch(app.handle()) {
                    Ok(true) => {
                        state.release_lock();
                        tauri::process::restart(&app.handle().env());
                    }
                    Ok(false) => {}
                    Err(_) => {} // already on stderr and kept for About (review L1)
                }
            }
            // T16a: the app menu with a ⌘W that closes a Notes tab while that pane is visible.
            let (app_menu, close_item) = menu::build(app.handle())?;
            app.set_menu(app_menu)?;
            if let Ok(mut g) = app.state::<AppState>().close_item.lock() {
                *g = Some(close_item);
            }
            // T11: the saved geometry, compared with the current screens, before creating the window:
            // it opens right there, without jumping.
            let saved = ui_state.window();
            let (all, primary) = screens(app);
            let placement = window_geometry::choose(saved.as_ref(), &all, primary);
            let (w, h) = window_geometry::DEFAULT_SIZE;
            let mut window =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .title("Cortex")
                    .inner_size(w, h)
                    .min_inner_size(window_geometry::MIN_SIZE.0, window_geometry::MIN_SIZE.1)
                    .visible(!smoke);
            if let Some(p) = &placement {
                window = window
                    .inner_size(p.width, p.height)
                    .position(p.x, p.y)
                    .maximized(p.maximized)
                    .fullscreen(p.fullscreen);
            }
            if smoke {
                // With the window hidden WebKit throttles the page's timers: runs lasting more than a
                // moment (autosave, T4 measurements) would stall.
                window = window.background_throttling(
                    tauri::utils::config::BackgroundThrottlingPolicy::Disabled,
                );
            }
            let built = window.build()?;
            launch_work.window_created();
            if matches!(
                smoke_mode.as_deref(),
                Some(smoke::PERF_MODE | smoke::WRITES_MODE)
            ) {
                writes_smoke::page_in_foreground(&built);
            }
            if let (Some(p), true) = (&placement, saved.is_some()) {
                let near = |a: f64, b: f64| (a - b).abs() <= 2.0;
                let ok = p.restored
                    && if p.maximized || p.fullscreen {
                        built.is_maximized().unwrap_or(false) == p.maximized
                            && built.is_fullscreen().unwrap_or(false) == p.fullscreen
                    } else {
                        window_geometry(&built, None).is_some_and(|g| {
                            near(g.x as f64, p.x)
                                && near(g.y as f64, p.y)
                                && near(g.width as f64, p.width)
                                && near(g.height as f64, p.height)
                        })
                    };
                if let Ok(mut r) = app.state::<AppState>().window_restored.lock() {
                    *r = Some(ok);
                }
            }
            let handle = app.handle().clone();
            {
                // T25a: About (T35) follows the updater's state (a rare event).
                let h = handle.clone();
                updates_service.set_emit(Arc::new(move |v| {
                    let _ = h.emit("update-changed", v);
                }));
            }
            {
                let h = handle.clone();
                edit_lock.set_on_change(Box::new(move |path, owner| {
                    let _ = h.emit(
                        "lock-changed",
                        serde_json::json!({ "path": path, "owner": owner }),
                    );
                }));
                let h = handle.clone();
                let index = knowledge_index.clone();
                chats.set_on_chats_changed(Arc::new(move |pid| {
                    index.touch_chats(pid);
                    let _ = h.emit("chats-changed", serde_json::json!({ "projectId": pid }));
                }));
                let h = handle.clone();
                terminals.set_on_activity(Arc::new(move |id, kind| {
                    let _ = h.emit(
                        "terminal-activity",
                        serde_json::json!({ "id": id, "kind": kind }),
                    );
                }));
                let h = handle.clone();
                {
                    let h = handle.clone();
                    owners.set_on_change(Box::new(move |sid, owner| {
                        let _ = h.emit(
                            "session-owner-changed",
                            claude_session::OwnerChanged {
                                claude_session_id: sid.to_string(),
                                owner: owner.cloned(),
                            },
                        );
                    }));
                }
                {
                    let h = handle.clone();
                    terminals.set_on_paused(Arc::new(move |n| {
                        let _ = h.emit("agent-paused", n);
                    }));
                }
                terminals.set_on_changed(Arc::new(move |pid| {
                    let _ = h.emit("terminals-changed", serde_json::json!({ "projectId": pid }));
                }));
                let h = handle.clone();
                let index = knowledge_index.clone();
                session_store.set_on_changed(Arc::new(move |pid| {
                    index.touch_sessions(pid);
                    let _ = h.emit("sessions-changed", serde_json::json!({ "projectId": pid }));
                }));
                let h = handle.clone();
                hub.attentions.set_on_changed(Arc::new(move || {
                    let _ = h.emit("attentions-changed", ());
                }));
                let h = handle.clone();
                hub.running.set_on_changed(Arc::new(move || {
                    let _ = h.emit("running-changed", ());
                }));
                let h = handle.clone();
                let index = knowledge_index.clone();
                let tr = Arc::clone(&triage_service);
                // T21b: already coalesced per area (at most every 250 ms). Triage gets one worker
                // and looks only at what changed: notes, and folders (a moved folder carries its notes).
                files_service.set_on_changed(Arc::new(move |e| {
                    index.touch_paths(&e.project_id, &e.paths, e.rescan);
                    if e.rescan {
                        tr.queue_full(&e.project_id);
                    } else {
                        tr.queue_paths(&e.project_id, &e.paths);
                    }
                    let _ = h.emit("files-changed", e);
                }));
                let h = handle.clone();
                triage_service.set_on_changed(Arc::new(move || {
                    let _ = h.emit("triage-changed", ());
                }));
                // T18c: the index's progress (throttled by the index itself).
                let h = handle.clone();
                knowledge_index.set_on_status(Arc::new(move |s| {
                    let _ = h.emit("knowledge-index-changed", s);
                }));
                // T6: a file of the agentic system changed → that place's map is reread.
                let h = handle.clone();
                files_service.set_on_agentic_changed(Arc::new(move |pid| {
                    let id = match pid.get(..4) {
                        Some(p) if p.eq_ignore_ascii_case("bot:") => bots::place_id(&pid[4..]),
                        _ => pid,
                    };
                    let _ = h.emit("agentic-changed", serde_json::json!({ "projectId": id }));
                }));
                // T23a: a pin changed (here, from Cortex's tools, or a move or delete on disk).
                let h = handle.clone();
                pins.set_on_changed(Arc::new(move |pid| {
                    let _ = h.emit(
                        "pins-changed",
                        pins::PinsChanged {
                            project_id: pid.to_string(),
                        },
                    );
                }));
                {
                    // Pinned notes missing at startup are dropped; the areas with pins are watched,
                    // so a move is followed even before the area is opened.
                    let store = Arc::clone(&pins);
                    let svc = Arc::clone(&files_service);
                    let dir = gate.path();
                    let _ = std::thread::Builder::new()
                        .name("pins-startup".into())
                        .spawn(move || {
                            let with_pins = store.areas();
                            if with_pins.is_empty() {
                                return;
                            }
                            let areas: Vec<ProjectRef> = projects::load(&dir, false)
                                .projects
                                .into_iter()
                                .filter(|p| with_pins.iter().any(|a| a.eq_ignore_ascii_case(&p.id)))
                                .map(|p| ProjectRef {
                                    id: p.id.to_uppercase(),
                                    root_path: p.root_path,
                                })
                                .collect();
                            store.check_areas(&areas);
                            for a in &areas {
                                svc.ensure_watch(a);
                            }
                        });
                }
                // T23b: Cortex's events, and the Cortex chat's list.
                let h = handle.clone();
                if let Ok(mut g) = cortex_host.emit.lock() {
                    *g = Some(Arc::new(move |event: &str, payload: serde_json::Value| {
                        let _ = h.emit(event, payload);
                    }));
                }
                let h = handle.clone();
                cortex_chats.set_on_chats_changed(Arc::new(move |_| {
                    let _ = h.emit(
                        "chats-changed",
                        serde_json::json!({ "projectId": cortex_agent::PLACE }),
                    );
                }));
                let h = handle.clone();
                bot_chats.set_on_chats_changed(Arc::new(move |bid| {
                    let _ = h.emit(
                        "chats-changed",
                        serde_json::json!({ "projectId": bots::place_id(bid) }),
                    );
                }));
                let h = handle.clone();
                let index = knowledge_index.clone();
                bot_runner.set_on_changed(Arc::new(move || {
                    index.touch_memories();
                    let _ = h.emit("bots-changed", ());
                }));
                let h = handle.clone();
                pipeline_engine.set_on_changed(Arc::new(move |pid, pipeline, run| {
                    let _ = h.emit(
                        "pipelines-changed",
                        serde_json::json!({ "projectId": pid, "pipelineId": pipeline, "runId": run }),
                    );
                }));
                let h = handle.clone();
                gate.set_on_change(Box::new(move |info| {
                    let _ = h.emit("readonly-changed", info);
                }));
            }
            let data = gate.info();
            if data.path.is_absolute() && data.path.is_dir() {
                let h = handle.clone();
                let store = Arc::clone(&chats);
                let index = knowledge_index.clone();
                let watch_gate = Arc::clone(&gate);
                let watch_files = Arc::clone(&files_service);
                if let Ok(w) = watcher::watch(&data.path, move |changed| {
                    if changed.projects {
                        // T18c: areas added or removed: their watchers and the index follow.
                        if index.started() {
                            search_commands::watch_areas(&watch_gate, &watch_files);
                            index.touch_all();
                        }
                        let _ = h.emit("projects-changed", ());
                    }
                    if changed.sessions {
                        for pid in store.refresh_all_workspaces() {
                            let _ =
                                h.emit("chats-changed", serde_json::json!({ "projectId": pid }));
                        }
                    }
                }) {
                    if let Ok(mut g) = handle.state::<AppState>().watcher.lock() {
                        *g = Some(w);
                    }
                }
            }
            // T18c: the search index; T20b: the «To triage» items once at launch (then on note changes
            // and on the Attention page). T21a: both after the first screen, one after the other (see
            // `launch.rs`). In the smoke runs of other rounds the index starts at the first search (or
            // at once for the T18c/T18d runs) and triage never runs by itself (the T20b smoke drives
            // it); the T21a run (`knowledge-perf`) does what the app does.
            let perf = smoke_mode.as_deref() == Some(smoke::PERF_MODE);
            if !smoke || perf {
                let ix = knowledge_index.clone();
                let waiting = knowledge_index.clone();
                let gate = Arc::clone(&gate);
                let files = Arc::clone(&files_service);
                let tr = Arc::clone(&triage_service);
                launch_work.run(
                    Some(launch::IndexWork {
                        start: Box::new(move || {
                            ix.start(std::time::Duration::ZERO);
                            std::thread::spawn(move || search_commands::watch_areas(&gate, &files));
                        }),
                        first_pass: Box::new(move |limit| waiting.wait_idle(limit)),
                    }),
                    Some(Box::new(move || {
                        tr.refresh(None);
                    })),
                );
            } else if matches!(
                smoke_mode.as_deref(),
                Some("knowledge-search" | "knowledge-ask" | smoke::WRITES_MODE | smoke::USABILITY_MODE)
            ) {
                knowledge_index.start(std::time::Duration::ZERO);
                let gate = Arc::clone(&gate);
                let files = Arc::clone(&files_service);
                std::thread::spawn(move || search_commands::watch_areas(&gate, &files));
            }
            // A single timer for all bot schedules (no polling). T20c: in a smoke run only in
            // `bot-schedule`, whose driver creates its bots first and then starts it.
            // T22a, T22b: the `bot-codex` / `bot-qwen` smokes' driver (it starts the scheduler itself).
            if smoke::is_engine_mode(smoke_mode.as_deref()) {
                engine_smoke::start(handle.clone());
            }
            // T31c: the `area-chat-agents` smoke's driver.
            if smoke_mode.as_deref() == Some(smoke::AREA_AGENTS_MODE) {
                area_agents_smoke::start(handle.clone());
            }
            // T29a: the `terminal-resume-latest` smoke's driver.
            if smoke_mode.as_deref() == Some(smoke::RESUME_LATEST_MODE) {
                resume_smoke::start(handle.clone());
            }
            if smoke::starts_timers(smoke, smoke_mode.as_deref()) {
                if smoke_mode.as_deref() == Some(smoke::SCHEDULE_MODE) {
                    schedule_smoke::start(handle.clone());
                } else {
                    bots_service.scheduler.spawn();
                }
            }
            if smoke {
                let limit = smoke::timeout_for(smoke_mode.as_deref());
                let handle = handle.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(limit);
                    let state = handle.state::<AppState>();
                    if !state.smoke_done.swap(true, Ordering::SeqCst) {
                        print_line(
                            &SmokeLine::timeout(&state.data(), state.lock_present()).to_line(),
                        );
                        handle.exit(1);
                    }
                });
            }
            Ok(())
        })
        .build(context)
        .expect("Cortex Tauri failed to start");

    app.run(|handle, event| {
        // Before closing the window or exiting: modified notes are saved (T4).
        match &event {
            RunEvent::WindowEvent {
                label,
                event: tauri::WindowEvent::CloseRequested { api, .. },
                ..
            } if label == "main" => {
                save_window_geometry(handle);
                let l = label.clone();
                if flush_before(handle, move |h| {
                    if let Some(w) = h.get_webview_window(&l) {
                        let _ = w.close();
                    }
                }) {
                    api.prevent_close();
                }
            }
            RunEvent::ExitRequested { api, code, .. } => {
                save_window_geometry(handle);
                let code = code.unwrap_or(0);
                if flush_before(handle, move |h| h.exit(code)) {
                    api.prevent_exit();
                }
            }
            // The window comes back to the front (also after a wake-up): schedules are recomputed.
            RunEvent::WindowEvent {
                event: tauri::WindowEvent::Focused(true),
                ..
            } => handle.state::<AppState>().bots.scheduler.wake(),
            // T11: position and size, coalesced with the rest of the state.
            RunEvent::WindowEvent {
                label,
                event: tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_),
                ..
            } if label == "main" => save_window_geometry(handle),
            _ => {}
        }
        // On exit: turns stop (the text received stays), terminals (SIGHUP → SIGTERM → SIGKILL) and
        // Session agents, then the lock is removed.
        if let RunEvent::Exit = event {
            let state = handle.state::<AppState>();
            // T11: whatever is alive now goes back to «Paused · restart» (written before the signals)
            // and into `liveTerminals`; the state is written at once. At the next launch nothing restarts by itself.
            let live = state.terminals.mark_restart_all();
            let t = Arc::clone(&state.terminals);
            state
                .ui_state
                .set_live_terminals(&live, |pid| t.restart_pending(pid));
            state.ui_state.flush();
            let limit = std::time::Duration::from_secs(3);
            let terminals = Arc::clone(&state.terminals);
            let sessions = Arc::clone(&state.sessions);
            let t = std::thread::spawn(move || terminals.terminate_all(limit));
            let s = std::thread::spawn(move || sessions.stop_all(limit));
            let bots = Arc::clone(&state.bots);
            let b = std::thread::spawn(move || {
                bots.scheduler.shutdown();
                bots.runner.stop_all(limit);
                bots.chats.stop_all(limit);
            });
            state.pipelines.engine.stop_all();
            state.chats.stop_all(limit);
            state.cortex_chats.stop_all(limit);
            // T20b: running checks end with the app (their timeout thread would die with it).
            checks::stop_all();
            // T21a: the scan cache's last change, if it was still waiting.
            state.files.flush_scan_cache();
            let _ = b.join();
            let _ = t.join();
            let _ = s.join();
            // T35: a kept update (Restart now or Later) installs now that everything above has
            // stopped. macOS: in place, then Tauri relaunches the app if Restart now asked for it
            // (`request_restart`). Windows: the plugin starts the installer and exits; it reopens
            // Cortex only after Restart now. Never in a debug build (the recorder).
            // T35c (review M1): before the instance lock goes, so no other Cortex starting now can
            // install the same kept update at the same time (the kernel drops the lock if the
            // Windows installer ends the process first).
            state.updates.finish_at_exit(handle);
            state.release_lock();
        }
    });
}

/// Unit tests: the folder their temporary dirs go in. `/tmp` on Unix (short paths, as the smokes use);
/// Windows has none (T27d), so the system's temporary folder there.
#[cfg(test)]
pub(crate) fn test_tmp() -> std::path::PathBuf {
    #[cfg(windows)]
    return std::env::temp_dir();
    #[cfg(not(windows))]
    return std::path::PathBuf::from("/tmp");
}
