//! Cortex Tauri: cartella dati, lock di istanza, progetti, impostazioni, temi (T0); chat di
//! progetto con Claude Code, lock di scrittura per cartella, osservazione dei file (T1);
//! terminali nel PTY, registro degli agenti e Sessioni su worktree git (T2); Attenzioni unificate,
//! «In esecuzione ora», Impostazioni complete e temi personalizzati (T3); file e note (T4); bot
//! come cartella (T5); mappa del sistema agentico (T6); riparti da dove eri (T11, `app_state.rs`,
//! `window_geometry.rs`).

pub mod agentic;
pub mod agentic_commands;
pub mod agents;
pub mod app_settings;
pub mod app_state;
pub mod attentions;
pub mod bot_commands;
pub mod bot_host;
pub mod bots;
pub mod chat;
pub mod chat_terminal;
pub mod claude_session;
pub mod data_dir;
pub mod error;
pub mod files;
pub mod gate;
pub mod hub;
pub mod instance;
pub mod json_io;
pub mod lock;
pub mod passaggio;
pub mod pipeline;
pub mod pipeline_commands;
pub mod pipeline_host;
pub mod process_group;
pub mod projects;
pub mod pty;
pub mod running;
pub mod sessions;
pub mod settings;
pub mod smoke;
pub mod starter_names;
pub mod tasks;
pub mod terminal;
pub mod themes;
pub mod verify;
pub mod watcher;
pub mod window_geometry;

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

/// Tutto ciò che serve al primo disegno, in un solo giro.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootInfo {
    pub app_version: String,
    pub data_dir: DataDirInfo,
    pub projects: ProjectsLoad,
    pub settings: AppSettings,
    pub settings_warning: Option<String>,
    pub themes: Vec<ThemeMeta>,
    /// Vero con `CORTEX_SMOKE`: il frontend chiama `smoke_report` dopo il primo render.
    pub smoke: bool,
    /// `chat`, `terminal` o `session` con `CORTEX_SMOKE=<modo>` (solo build di debug): le prove dal vivo.
    pub smoke_mode: Option<String>,
    /// T11: dove eri rimasto (`tauri-state.json`, o la migrazione da `lastLocation`).
    pub state: app_state::AppStateFile,
    pub state_warning: Option<String>,
    /// T11: la cartella dati sta sotto `/tmp`, `/private/tmp` o `$TMPDIR`.
    pub temp_data_dir: bool,
}

pub struct AppState {
    pub gate: Arc<WriteGate>,
    pub lock: Mutex<Option<InstanceLock>>,
    /// Chi ha acceso la scrittura sulla cartella reale all'avvio (T8).
    pub write_source: Option<passaggio::WriteSource>,
    pub settings: Mutex<AppSettings>,
    pub settings_warning: Option<String>,
    pub smoke: bool,
    pub smoke_mode: Option<String>,
    pub smoke_done: Arc<AtomicBool>,
    /// Il primo avviso su `projects.json` (es. spostato in backup) resta per tutta la sessione.
    pub projects_warning: Mutex<Option<String>>,
    pub chats: Arc<ChatStore>,
    pub watcher: Mutex<Option<notify::RecommendedWatcher>>,
    pub agents: Arc<agents::AgentStore>,
    pub terminals: Arc<terminal::TerminalStore>,
    pub sessions: Arc<sessions::store::SessionStore>,
    /// Attenzioni, «In esecuzione» e ciò che è a schermo (T3).
    pub hub: Arc<Hub>,
    /// Scheda File: scansioni, osservatori, note aperte (T4).
    pub files: Arc<files::FilesService>,
    /// Salvataggio delle note prima di uscire (T4): richiesto una volta sola.
    pub flush: Arc<FlushOnExit>,
    /// Bot, compiti, orari (T5).
    pub bots: Arc<bots::BotsService>,
    /// Pipeline di cooperazione agentica (T7).
    pub pipelines: Arc<pipeline::PipelineService>,
    /// T10a: chat e terminale sulla stessa sessione di Claude.
    pub chat_terminals: Arc<chat_terminal::ChatTerminals>,
    /// T11: stato della finestra e dei luoghi, scrittura accorpata.
    pub ui_state: Arc<app_state::StateStore>,
    /// T11: la finestra si è aperta nella geometria salvata (`None` = non c'era).
    pub window_restored: Mutex<Option<bool>>,
}

/// In uscita il WebView salva le note modificate (`flushAll`) prima che la finestra sparisca: Rust
/// trattiene la chiusura, emette `flush-files` e aspetta `files_flushed`, al massimo
/// [`FLUSH_TIMEOUT`]. Come `willTerminateNotification` nell'app Swift.
#[derive(Default)]
pub struct FlushOnExit {
    started: AtomicBool,
    done: Mutex<bool>,
    cv: std::sync::Condvar,
}

pub const FLUSH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

impl FlushOnExit {
    /// `true` la prima volta: chi la riceve trattiene la chiusura e chiede il salvataggio.
    pub fn begin(&self) -> bool {
        !self.started.swap(true, Ordering::SeqCst)
    }

    pub fn finished(&self) {
        if let Ok(mut d) = self.done.lock() {
            *d = true;
        }
        self.cv.notify_all();
    }

    /// Aspetta la fine del salvataggio (o il tempo massimo). `true` se è arrivata.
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
            .ok_or_else(|| CortexError::NotFound("Project not found.".into()))
    }

    /// Un «luogo» con file e chat: un progetto, o un bot (`bot:<UUID>`, la sua cartella).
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

    /// Le chat di un luogo: quelle del progetto o quelle del bot (`bots/<slug>/chats`).
    fn chat_target(&self, id: &str) -> CortexResult<(Arc<ChatStore>, ProjectRef)> {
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

/// Byte del PTY verso la vista: `Channel` grezzo (in JS arriva un `ArrayBuffer`, niente JSON).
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

/// Lavoro lungo (git, rilevamento degli agenti, avvio di un processo) fuori dal thread della UI.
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
            std::env::var_os("TMPDIR")
                .map(std::path::PathBuf::from)
                .as_deref(),
        ),
    })
}

/* ---------- T11: riparti da dove eri ---------- */

#[tauri::command]
fn load_state(state: State<'_, AppState>) -> app_state::AppStateFile {
    state.ui_state.snapshot()
}

/// Selezione, tab, chat, file, terminale o Sessione cambiati: Rust accorpa le scritture.
#[tauri::command]
fn update_state(patch: app_state::AppStatePatch, state: State<'_, AppState>) -> CortexResult<()> {
    state.ui_state.update(patch)
}

/// All'apertura di un progetto, con «Riapri i terminali che erano vivi» acceso: i terminali da
/// riaprire (dal più recente, sotto il tetto), tolti dalla lista. Spento: nessuno. Li avvia la UI
/// con `reopen_terminal`, uno per uno con la sua griglia; nessun processo parte da qui.
#[tauri::command]
fn take_live_terminals(
    project_id: String,
    state: State<'_, AppState>,
) -> CortexResult<Vec<String>> {
    let p = state.project(&project_id)?;
    Ok(take_live(&state.terminals, &state.ui_state, &p.id))
}

/// La logica di `take_live_terminals` (anche per i test).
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

/// «Mostra nel Finder» della cartella dati.
#[tauri::command]
fn reveal_data_dir(state: State<'_, AppState>) -> CortexResult<()> {
    let path = state.data().path;
    if !path.is_dir() {
        return Err(CortexError::NotFound(
            "The data folder does not exist.".into(),
        ));
    }
    std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(&path)
        .spawn()
        .map(|_| ())
        .map_err(|e| CortexError::io("Finder", &e))
}

/// La geometria attuale della finestra, in punti. Massimizzata o a schermo intero tiene la
/// posizione e la dimensione «normali» di prima; ridotta a icona non si salva.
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

/// Salva la geometria della finestra principale (accorpata come il resto dello stato).
fn save_window_geometry(handle: &AppHandle) {
    let Some(w) = handle.get_webview_window("main") else {
        return;
    };
    let state = handle.state::<AppState>();
    if let Some(g) = window_geometry(&w, state.ui_state.window().as_ref()) {
        state.ui_state.set_window(g);
    }
}

/// Le zone utili degli schermi di adesso e quella del principale, in punti.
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

/* ---------- T8: passaggio ai dati veri ---------- */

#[tauri::command]
fn real_data_status(state: State<'_, AppState>) -> passaggio::RealDataStatus {
    let info = state.data();
    passaggio::status(&info.path, info.isolated, state.write_source)
}

/// «Scrivi sui dati reali» spento da Impostazioni › Dati: marcatore con `enabled: false`, sola
/// lettura da subito, lock di istanza rilasciato. Si riaccende solo con lo script del passaggio.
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
    // `CORTEX_SMOKE=riposo` (T8, misure): dopo il primo disegno l'app resta aperta, a finestra
    // nascosta, per misurare la RAM a riposo; la chiude chi l'ha avviata.
    if !smoke::resting() {
        app.exit(0);
    }
    Ok(())
}

fn print_line(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/* ---------- Progetti ---------- */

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
    if bots::place_bot_id(&project_id).is_some() {
        return Ok(vec![ChatWorkspace::default()]);
    }
    let p = state.project(&project_id)?;
    Ok(sessions::available_workspaces(&state.data().path, &p.id))
}

#[tauri::command]
fn send_message(
    project_id: String,
    chat_id: String,
    text: String,
    on_event: Channel<ChatEvent>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<String> {
    let (chats, p) = state.chat_target(&project_id)?;
    if let Some(bot) = bots::place_bot_id(&project_id) {
        // «D'ora in poi …»: una proposta di modifica a SOUL.md (Applica o Scarta nella chat).
        if let Ok(dir) = state.bots.store.dir(&bot) {
            if let Ok(Some(_)) = bots::soul::propose_from_message(&state.bots.store, &dir, &text) {
                let _ = app.emit("bots-changed", ());
            }
        }
    }
    chats.send(&p, &chat_id, &text, sink(on_event))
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
}

#[tauri::command]
fn continue_waiting(chat_id: String, state: State<'_, AppState>) {
    state.chats.continue_waiting(&chat_id);
    state.bots.chats.continue_waiting(&chat_id);
}

#[tauri::command]
// Gli argomenti sono quelli dell'IPC (uno per campo JSON): raggrupparli cambierebbe la forma della chiamata.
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

#[tauri::command]
fn lock_status(path: String, state: State<'_, AppState>) -> Option<LockOwner> {
    state.chats.lock_status(&path)
}

/* ---------- Agenti (T2) ---------- */

#[tauri::command]
fn list_agents(state: State<'_, AppState>) -> Vec<AgentInfo> {
    state.agents.list()
}

/// Rileva gli agenti installati (`force` = rileggi anche il PATH della shell di login).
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

/* ---------- Terminali (T2) ---------- */

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalsLoad {
    pub terminals: Vec<TerminalInfo>,
    pub warning: Option<String>,
}

#[tauri::command]
fn list_terminals(project_id: String, state: State<'_, AppState>) -> CortexResult<TerminalsLoad> {
    let p = state.project(&project_id)?;
    let terminals = state.terminals.list(&p);
    Ok(TerminalsLoad {
        terminals,
        warning: state.terminals.warning(&p.id),
    })
}

/// Nuovo terminale nella griglia vera della vista (`cols`×`rows`); `force` = conferma data a un
/// agente in una cartella già in scrittura. I byte arrivano su `on_data`.
#[tauri::command]
// Gli argomenti sono quelli dell'IPC (uno per campo JSON).
#[allow(clippy::too_many_arguments)]
async fn open_terminal(
    project_id: String,
    program: TerminalProgram,
    workspace: Option<ChatWorkspace>,
    cols: u16,
    rows: u16,
    force: Option<bool>,
    on_data: Channel<InvokeResponseBody>,
    state: State<'_, AppState>,
) -> CortexResult<TerminalInfo> {
    let p = state.project(&project_id)?;
    let store = Arc::clone(&state.terminals);
    blocking(move || {
        store.open(
            &p,
            program,
            workspace.unwrap_or_default(),
            cols,
            rows,
            force.unwrap_or(false),
            bytes_sink(on_data),
        )
    })
    .await
}

/// «Riapri»: nuovo processo (Claude con `--resume` se la sessione è stata usata).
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

/// Chiude il terminale (la conferma, se il processo è vivo, la chiede la UI).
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

/* ---------- T10a: chat e terminale, cartella occupata ---------- */

/// «Continua nel terminale»: terminale Claude legato alla chat, stessa sessione.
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

/// «Torna alla chat»: chiude con garbo il terminale legato e libera la sessione.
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

/// Una Sessione «vuota» come cartella di lavoro (cartella occupata).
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

/// Com'è la cartella di lavoro: chi la tiene, se è un repository, quanti file modificati.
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
    blocking(move || {
        let ws = workspace.unwrap_or_default();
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

/// «Usa una nuova Sessione» per una chat: crea la Sessione e ci porta la chat (o una sua copia
/// con il riassunto, secondo il passo zero). Restituisce la chat in cui scrivere.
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

/* ---------- Sessioni (T2) ---------- */

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionsLoad {
    pub sessions: Vec<SessionView>,
    /// Il progetto è un repository git (altrimenti niente Sessioni).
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

/// Crea branch `cortex/<slug>` e worktree e lancia l'agente con il prompt; il log arriva su
/// `on_log` (e nel file `logs/<id>.log`).
#[tauri::command]
async fn start_session(
    project_id: String,
    prompt: String,
    agent_id: AgentKind,
    title: Option<String>,
    on_log: Channel<SessionLogEvent>,
    state: State<'_, AppState>,
) -> CortexResult<SessionView> {
    let p = state.project_full(&project_id)?;
    let store = Arc::clone(&state.sessions);
    blocking(move || {
        store.start(
            &p.id,
            &p.name,
            &p.root_path,
            title.as_deref(),
            &prompt,
            agent_id,
            Some(log_sink(on_log)),
        )
    })
    .await
}

/// Riquadro riaperto: la coda del log finora e, se l'agente lavora, il seguito su `on_log`.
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

/* ---------- Attenzioni e «In esecuzione» (T3) ---------- */

#[tauri::command]
fn list_attentions(state: State<'_, AppState>) -> AttentionsLoad {
    state.hub.attentions.load_view()
}

/// Un'azione su un'Attenzione: la risolve. Che cosa apra «Apri» lo decide la UI.
/// Fuori dal thread principale: Approva di una proposta può creare un worktree o fare un merge.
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
        // Proposte dei bot e memorie in attesa: Approva/Rifiuta hanno un effetto prima di risolvere.
        // Cancelli delle pipeline (T7): Approva/Respingi decidono il cancello.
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

/// Ciò che è a schermo con la finestra in primo piano: niente Attenzioni per quello, e le sue si
/// risolvono (come tornare a guardare un terminale in Swift).
#[tauri::command]
fn set_focus(focus: Focus, state: State<'_, AppState>) {
    let terminal = focus.terminal_id.clone();
    state.hub.set_focus(focus);
    if let Some(t) = terminal {
        state.terminals.shown(&t);
    }
    // T10a: il fuoco cambia chi può andare in pausa.
    state.terminals.wake_idle();
}

/// T10b: la variante effettiva di Cortex (e accento e sfondo del terminale) per il tema di Claude
/// dei terminali avviati da qui in poi.
#[tauri::command]
fn set_terminal_appearance(
    appearance: claude_session::theme::TerminalAppearance,
    state: State<'_, AppState>,
) {
    state.terminals.set_appearance(appearance);
}

/* ---------- Impostazioni complete e temi (T3) ---------- */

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

/// Applica le sezioni presenti, ognuna nel suo file; restituisce le impostazioni aggiornate.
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

/// «Importa tema…»: il JSON scelto, validato come `DesignTokens.decode`, in `Themes/<id>.json`.
#[tauri::command]
fn import_theme(path: String, state: State<'_, AppState>) -> CortexResult<ThemeMeta> {
    themes::import(&state.gate, std::path::Path::new(&path))
}

/* ---------- Smoke di T3 (solo build di debug) ---------- */

/// L'Attenzione come è **su disco** adesso (la prova controlla che sia già persistita).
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

/// Dopo «Ho visto»: rilegge `attentions.json` dal disco (risolta?) e chiude il terminale.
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

/* ---------- Smoke di T2 (solo build di debug) ---------- */

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TerminalSmokeLine {
    smoke: &'static str,
    received: bool,
    closed: bool,
    terminals_file: bool,
}

/// Dopo `echo cortex-ok` letto dal Channel e la chiusura: il terminale deve sparire, anche dal file.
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

/// Dopo Approva: rilegge `sessions.json` **dal disco** e controlla il merge `--no-ff` nel repo.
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

/* ---------- Smoke della chat (solo build di debug) ---------- */

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ChatSmokeLine {
    smoke: &'static str,
    chat_file: bool,
    messages: usize,
    tools: usize,
    resume_next: bool,
}

/// Rilegge la chat **dal disco** (non dalla memoria) e stampa la riga della prova.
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

/* ---------- T4: file e note ---------- */

/// Il WebView ha finito di salvare le note prima dell'uscita.
#[tauri::command]
fn files_flushed(state: State<'_, AppState>) {
    state.flush.finished();
}

/// Trattiene la chiusura (finestra o app) per salvare le note, poi esegue `then`. Solo con la
/// cartella scrivibile e fuori dalle prove smoke (che escono da sole, a volte senza frontend).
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

#[tauri::command]
async fn scan_files(
    project_id: String,
    state: State<'_, AppState>,
) -> CortexResult<files::FileTree> {
    let project = state.place(&project_id)?;
    let svc = Arc::clone(&state.files);
    blocking(move || svc.scan(&project)).await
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
    // SOUL.md di un bot: prima di sovrascriverla, la versione attuale va nella cronologia.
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
    blocking(move || svc.rename(&project, &path, &new_name)).await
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
    let _ = template_id; // i template stanno nel WebView (themes/templates.ts): qui arriva il testo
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

/* ---------- Smoke di T4 (solo build di debug) ---------- */

/// Scrive un file **da fuori** (come un altro editor: niente `FilesService`, niente rename
/// atomico) per misurare quanto ci mettono albero e nota aperta ad accorgersene.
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

/// Il file su disco contiene `needle`? (l'autosalvataggio è arrivato davvero sul disco)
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

/// Soglie dei criteri di T4 (ms).
#[cfg(debug_assertions)]
const FILES_LIMITS: [(&str, f64); 6] = [
    ("scanMaxTaskMs", 50.0),
    ("firstFrame200kMs", 100.0),
    ("firstFrame2mMs", 100.0),
    ("keyMedianMs", 16.0),
    ("watchNoteMs", 300.0),
    ("watchTreeMs", 300.0),
];

/// Il rapporto delle misure fatte dal WebView: Rust controlla le soglie, stampa la riga, esce.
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
    // «smoke» per primo (serde_json ordina le chiavi): lo script cerca le righe `{"smoke":`.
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

/* ---------- Smoke di T5 (solo build di debug) ---------- */

/// Dopo il giro del bot (fatto dall'interfaccia): rilegge dal disco registro, Attenzioni e
/// `bot.json` e stampa la riga della prova.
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
    let registro = logs
        .first()
        .and_then(|l| dir.as_ref().map(|d| d.join(l)))
        .and_then(|p| std::fs::read_to_string(p).ok());
    let completed = registro
        .as_deref()
        .is_some_and(|t| t.contains("Outcome: completed"));
    let calls_logged = registro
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
    // «smoke» per primo: serde_json ordina le chiavi, lo script cerca `{"smoke":`.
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

/* ---------- Smoke di T6 (solo build di debug) ---------- */

/// Soglia del criterio 4 di T6 (ms): scansione di un repo da 5.000 file.
#[cfg(debug_assertions)]
const AGENTIC_SCAN_LIMIT_MS: f64 = 300.0;

/// Il rapporto del WebView (mappa disegnata, conflitto, stato vuoto, «Usato da»): Rust ricontrolla
/// dal disco che il file in conflitto non sia stato sovrascritto, stampa la riga, esce.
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

/* ---------- Smoke delle pipeline (T7) ---------- */

/// Il rapporto del WebView (lavagna, giro avviato fino al primo cancello HITL, proposta di «Leggi
/// con l'AI» accettata): Rust ricontrolla dal disco il registro del notaio, `run.json`, l'Attenzione
/// del cancello e la pipeline accettata, stampa la riga ed esce.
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

/* ---------- Smoke di T9 ---------- */

/// Il rapporto del WebView (tabella nella nota, mappa e «Leggi con l'AI» con l'agente del plugin):
/// Rust ricontrolla dal disco che la scansione dell'app (con la cache dei plugin del HOME finto)
/// trovi l'agente con origine marketplace e luogo locale e che un giro lo possa far partire.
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
const ENGLISH_SCREENS: u64 = 18;

/// The WebView walked the screens looking for Italian: print
/// `{"smoke":"ok","italianStrings":0,"screens":N}` (with what went wrong otherwise) and quit.
#[cfg(debug_assertions)]
#[tauri::command]
fn smoke_english_report(report: serde_json::Value, app: AppHandle, state: State<'_, AppState>) {
    if state.smoke_mode.as_deref() != Some("english")
        || state.smoke_done.swap(true, Ordering::SeqCst)
    {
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
        "{{\"smoke\":\"{}\",\"italianStrings\":{},\"screens\":{screens}",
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

/// T10a: dopo chat, «ciao», Continua nel terminale, riga nel PTY, Torna alla chat e secondo
/// turno, rilegge la chat **dal disco** e il log del Claude finto.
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
        // Il turno appena finito chiude il suo processo: un attimo per lasciarlo andare.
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

/// T10b: la cartella `HOME` (finta, in /tmp) com'era all'avvio dello smoke `terminal-theme`.
static HOME_SNAPSHOT: std::sync::OnceLock<Option<Vec<String>>> = std::sync::OnceLock::new();

/// Ogni file e cartella sotto `HOME` con dimensione e data di modifica. Solo se `HOME` sta in
/// `/tmp` (mai la cartella vera): altrimenti `None`.
fn home_snapshot() -> Option<Vec<String>> {
    let home = std::path::PathBuf::from(std::env::var("HOME").ok()?);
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

/// T10b: dopo `echo a` e `false` in `/bin/zsh`, il frontend dice palette e segni; qui si controlla
/// che nessun file sotto `HOME` sia stato creato o cambiato.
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

/* ---------- Smoke di T11 (solo build di debug) ---------- */

/// La geometria in cui lo smoke `restore` sposta la finestra al primo avvio (punti).
#[cfg(debug_assertions)]
const SMOKE_WINDOW: (f64, f64, f64, f64) = (140.0, 120.0, 1100.0, 700.0);

/// Primo avvio dello smoke `restore`: il frontend ha scelto progetto, File e un file e ha aperto una
/// shell viva; qui si sposta e ridimensiona la finestra (nascosta), si salva lo stato e si esce.
/// All'uscita la shell diventa «in pausa · riavvio» ed entra in `liveTerminals`.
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

/// Secondo avvio: il frontend dice dove si è riaperto; qui si contano i processi dei terminali
/// (nessuno deve essere ripartito), quelli «in pausa · riavvio», e se la finestra si è aperta
/// nella geometria salvata.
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
        // Un attimo ancora: se qualcosa dovesse ripartire da solo, lo si vedrebbe qui.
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

/* ---------- T12 smoke (debug builds only) ---------- */

/// Cortex worktrees of a project's repo (`git worktree list` minus the main folder).
#[cfg(debug_assertions)]
fn smoke_count_worktrees(root: &str) -> u32 {
    std::process::Command::new("/usr/bin/git")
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
    let env = EnvSnapshot::from_process();
    let (data, lock) = data_dir::open(&env, &SystemProbe);
    let write_source = data_dir::write_source(&env, &data.path, data.isolated);
    let (loaded_settings, settings_warning) = settings::load(&data.path, data.writable);
    let smoke = smoke::enabled();
    let smoke_mode = smoke::mode();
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
    // Il rilevamento degli agenti non parte all'avvio: alla prima richiesta (terminale, Sessione,
    // Impostazioni › Agenti), fuori dal thread della UI.
    let agent_store =
        agents::AgentStore::new(Arc::clone(&gate), agents::store::AgentsConfig::from_env());
    let terminals = terminal::TerminalStore::new(
        Arc::clone(&gate),
        Arc::clone(&agent_store),
        Arc::clone(&edit_lock),
        terminal::store::TerminalConfig::default(),
    );
    terminals.set_claude_renderer(loaded_settings.claude_renderer);
    chats.set_prefs(app_settings::chat_prefs(&agent_store));
    let session_store = sessions::store::SessionStore::new(
        Arc::clone(&gate),
        Arc::clone(&agent_store),
        Arc::clone(&edit_lock),
        sessions::store::SessionsConfig::default(),
    );
    let hub = Hub::new(Arc::clone(&gate));
    let files_service = files::FilesService::new(Arc::clone(&gate));
    // Bot (T5): cartelle in `<data>/bots/`, chat dei bot nelle loro cartelle, giri e orari.
    let bot_store =
        bots::store::BotStore::new(Arc::clone(&gate), bots::store::BotStoreConfig::from_env());
    let task_store = tasks::TaskStore::new(Arc::clone(&gate));
    let bot_runner = bots::runner::BotRunner::new(
        Arc::clone(&bot_store),
        Arc::clone(&task_store),
        Arc::clone(&hub),
        bots::runner::RunnerConfig::default(),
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
    let bots_service = bots::BotsService::new(
        Arc::clone(&bot_store),
        Arc::clone(&task_store),
        Arc::clone(&bot_runner),
        Arc::clone(&bot_chats),
        Arc::clone(&hub),
    );
    bots_service.set_host(Arc::new(bot_host::AppHost {
        gate: Arc::clone(&gate),
        chats: Arc::clone(&chats),
        terminals: Arc::clone(&terminals),
        sessions: Arc::clone(&session_store),
        runner: Arc::downgrade(&bot_runner),
    }));
    chats.set_hub(Arc::clone(&hub));
    terminals.set_hub(Arc::clone(&hub));
    session_store.set_hub(Arc::clone(&hub));
    // T10a: un solo proprietario vivo per sessione di Claude, fra chat e terminali.
    let owners = claude_session::OwnerRegistry::new();
    let chat_terminals =
        chat_terminal::ChatTerminals::install(Arc::clone(&chats), &terminals, Arc::clone(&owners));
    // Pipeline (T7): passi come turni di Claude Code o giri dei bot, worktree come Sessioni.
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
            // Gli agenti dei plugin installati su questo Mac (T9).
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
    // T11: dove eri rimasto. Le voci di progetti e bot spariti si tolgono alla scrittura (non se
    // `projects.json` è illeggibile: meglio tenerle che perderle).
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
    };

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            boot_info,
            real_data_status,
            disable_real_data_writing,
            list_projects,
            set_settings,
            smoke_report,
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
            set_chat_workspace,
            list_workspaces,
            send_message,
            retry_turn,
            stop_turn,
            continue_waiting,
            allow_denied,
            dismiss_notice,
            notice_suggestions,
            restart_with_summary,
            lock_status,
            smoke_chat_report,
            list_agents,
            detect_agents,
            list_terminals,
            open_terminal,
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
            scan_files,
            read_file,
            file_status,
            write_note,
            rename_path,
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
            smoke_t9_report,
            smoke_english_report,
            continue_in_terminal,
            return_to_chat,
            claude_session_owner,
            create_workspace_session,
            folder_check,
            chat_to_new_session,
            smoke_chat_terminal_report,
            set_terminal_appearance,
            smoke_terminal_theme_report,
            load_state,
            update_state,
            take_live_terminals,
            reveal_data_dir,
            smoke_restore_first,
            smoke_restore_report,
            smoke_worktrees,
            smoke_bot_session_report
        ])
        .setup(move |app| {
            // T11: la geometria salvata, confrontata con gli schermi di adesso, prima di creare la
            // finestra: si apre già lì, senza saltare.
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
                // A finestra nascosta WebKit strozza i timer della pagina: le prove che durano
                // più di un attimo (autosalvataggio, misure di T4) si fermerebbero.
                window = window.background_throttling(
                    tauri::utils::config::BackgroundThrottlingPolicy::Disabled,
                );
            }
            let built = window.build()?;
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
                let h = handle.clone();
                edit_lock.set_on_change(Box::new(move |path, owner| {
                    let _ = h.emit(
                        "lock-changed",
                        serde_json::json!({ "path": path, "owner": owner }),
                    );
                }));
                let h = handle.clone();
                chats.set_on_chats_changed(Arc::new(move |pid| {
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
                session_store.set_on_changed(Arc::new(move |pid| {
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
                files_service.set_on_changed(Arc::new(move |e| {
                    let _ = h.emit("files-changed", e);
                }));
                // T6: un file del sistema agentico è cambiato → la mappa di quel luogo si rilegge.
                let h = handle.clone();
                files_service.set_on_agentic_changed(Arc::new(move |pid| {
                    let id = match pid.get(..4) {
                        Some(p) if p.eq_ignore_ascii_case("bot:") => bots::place_id(&pid[4..]),
                        _ => pid,
                    };
                    let _ = h.emit("agentic-changed", serde_json::json!({ "projectId": id }));
                }));
                let h = handle.clone();
                bot_chats.set_on_chats_changed(Arc::new(move |bid| {
                    let _ = h.emit(
                        "chats-changed",
                        serde_json::json!({ "projectId": bots::place_id(bid) }),
                    );
                }));
                let h = handle.clone();
                bot_runner.set_on_changed(Arc::new(move || {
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
                if let Ok(w) = watcher::watch(&data.path, move |changed| {
                    if changed.projects {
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
            // Un solo timer per tutti gli orari dei bot (nessun polling).
            if !smoke || smoke_mode.as_deref() == Some("bot") {
                bots_service.scheduler.spawn();
            }
            if smoke {
                let limit = if smoke_mode.is_some() {
                    smoke::CHAT_TIMEOUT
                } else {
                    smoke::TIMEOUT
                };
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
        .build(tauri::generate_context!())
        .expect("Cortex Tauri failed to start");

    app.run(|handle, event| {
        // Prima di chiudere la finestra o uscire: le note modificate si salvano (T4).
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
            // La finestra torna in primo piano (anche dopo un risveglio): gli orari si ricalcolano.
            RunEvent::WindowEvent {
                event: tauri::WindowEvent::Focused(true),
                ..
            } => handle.state::<AppState>().bots.scheduler.wake(),
            // T11: posizione e dimensione, accorpate con il resto dello stato.
            RunEvent::WindowEvent {
                label,
                event: tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_),
                ..
            } if label == "main" => save_window_geometry(handle),
            _ => {}
        }
        // All'uscita: si fermano i turni (il testo arrivato resta), i terminali (SIGHUP → SIGTERM →
        // SIGKILL) e gli agenti delle Sessioni, poi si toglie il lock.
        if let RunEvent::Exit = event {
            let state = handle.state::<AppState>();
            // T11: chi è vivo adesso torna «in pausa · riavvio» (scritto prima dei segnali) ed entra
            // in `liveTerminals`; lo stato si scrive subito. Al prossimo avvio nessuno riparte da solo.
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
            let _ = b.join();
            let _ = t.join();
            let _ = s.join();
            state.release_lock();
        }
    });
}
