//! Cortex Tauri: cartella dati, lock di istanza, progetti, impostazioni, temi (T0); chat di
//! progetto con Claude Code, lock di scrittura per cartella, osservazione dei file (T1).

pub mod chat;
pub mod data_dir;
pub mod error;
pub mod gate;
pub mod instance;
pub mod json_io;
pub mod lock;
pub mod projects;
pub mod sessions;
pub mod settings;
pub mod smoke;
pub mod themes;
pub mod watcher;

use chat::model::{ChatMode, ChatSummary, ChatWorkspace, Conversation};
use chat::permissions::Suggestion;
use chat::store::{
    ChatConfig, ChatEvent, ChatIndex, ChatStore, CreateChatOpts, EventSink, GrantScope,
    PermissionGrant, ProjectRef,
};
use data_dir::{DataDirInfo, EnvSnapshot, SystemProbe};
use error::{CortexError, CortexResult};
use gate::WriteGate;
use instance::InstanceLock;
use lock::{EditLock, LockOwner};
use projects::{Project, ProjectsLoad};
use serde::{Deserialize, Serialize};
use settings::{AppSettings, AppSettingsPatch};
use smoke::{SmokeLine, SmokeReport};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};
use themes::ThemeMeta;

/// Tutto ciò che serve al primo disegno, in un solo giro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    /// `chat` con `CORTEX_SMOKE=chat` (solo build di debug): la prova della chat.
    pub smoke_mode: Option<String>,
}

pub struct AppState {
    pub gate: Arc<WriteGate>,
    pub lock: Mutex<Option<InstanceLock>>,
    pub settings: Mutex<AppSettings>,
    pub settings_warning: Option<String>,
    pub smoke: bool,
    pub smoke_mode: Option<String>,
    pub smoke_done: Arc<AtomicBool>,
    /// Il primo avviso su `projects.json` (es. spostato in backup) resta per tutta la sessione.
    pub projects_warning: Mutex<Option<String>>,
    pub chats: Arc<ChatStore>,
    pub watcher: Mutex<Option<notify::RecommendedWatcher>>,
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
        let data = self.data();
        projects::load(&data.path, false)
            .projects
            .into_iter()
            .find(|p| p.id.eq_ignore_ascii_case(id))
            .map(|p| ProjectRef {
                id: p.id.to_uppercase(),
                root_path: p.root_path,
            })
            .ok_or_else(|| CortexError::NotFound("Progetto non trovato.".into()))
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

/* ---------- T0 ---------- */

#[tauri::command]
fn boot_info(app: AppHandle, state: State<'_, AppState>) -> CortexResult<BootInfo> {
    let settings = state
        .settings
        .lock()
        .map_err(|_| CortexError::Io("stato delle impostazioni non disponibile".into()))?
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
    })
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
        .map_err(|_| CortexError::Io("stato delle impostazioni non disponibile".into()))?;
    let mut next = current.clone();
    next.apply(patch);
    settings::save(&state.data().path, state.gate.check().is_ok(), &next)?;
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
            "smoke_report è disponibile solo con CORTEX_SMOKE".into(),
        ));
    }
    if state.smoke_done.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let line = SmokeLine::ok(&state.data(), &report, state.lock_present());
    print_line(&line.to_line());
    app.exit(0);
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
    let p = state.project(&project_id)?;
    Ok(state.chats.list(&p.id))
}

#[tauri::command]
fn load_chat(
    project_id: String,
    chat_id: String,
    state: State<'_, AppState>,
) -> CortexResult<Conversation> {
    let p = state.project(&project_id)?;
    state.chats.open(&p.id, &chat_id)
}

#[tauri::command]
fn create_chat(
    project_id: String,
    opts: Option<CreateChatOpts>,
    state: State<'_, AppState>,
) -> CortexResult<ChatSummary> {
    let p = state.project(&project_id)?;
    state.chats.create(&p, opts.unwrap_or_default())
}

#[tauri::command]
fn rename_chat(
    project_id: String,
    chat_id: String,
    title: String,
    state: State<'_, AppState>,
) -> CortexResult<ChatSummary> {
    let p = state.project(&project_id)?;
    state.chats.rename(&p.id, &chat_id, &title)
}

#[tauri::command]
fn archive_chat(
    project_id: String,
    chat_id: String,
    state: State<'_, AppState>,
) -> CortexResult<ChatSummary> {
    let p = state.project(&project_id)?;
    state.chats.archive_chat(&p.id, &chat_id)
}

#[tauri::command]
fn unarchive_chat(
    project_id: String,
    chat_id: String,
    state: State<'_, AppState>,
) -> CortexResult<ChatSummary> {
    let p = state.project(&project_id)?;
    state.chats.unarchive_chat(&p.id, &chat_id)
}

#[tauri::command]
fn duplicate_chat(
    project_id: String,
    chat_id: String,
    state: State<'_, AppState>,
) -> CortexResult<ChatSummary> {
    let p = state.project(&project_id)?;
    state.chats.duplicate(&p.id, &chat_id)
}

#[tauri::command]
fn set_chat_mode(
    project_id: String,
    chat_id: String,
    mode: ChatMode,
    confirm_main_folder_write: Option<bool>,
    state: State<'_, AppState>,
) -> CortexResult<ChatSummary> {
    let p = state.project(&project_id)?;
    state.chats.set_mode(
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
    let p = state.project(&project_id)?;
    state.chats.set_workspace(&p.id, &chat_id, workspace)
}

#[tauri::command]
fn list_workspaces(
    project_id: String,
    state: State<'_, AppState>,
) -> CortexResult<Vec<ChatWorkspace>> {
    let p = state.project(&project_id)?;
    Ok(sessions::available_workspaces(&state.data().path, &p.id))
}

#[tauri::command]
fn send_message(
    project_id: String,
    chat_id: String,
    text: String,
    on_event: Channel<ChatEvent>,
    state: State<'_, AppState>,
) -> CortexResult<String> {
    let p = state.project(&project_id)?;
    state.chats.send(&p, &chat_id, &text, sink(on_event))
}

#[tauri::command]
fn retry_turn(
    project_id: String,
    chat_id: String,
    on_event: Channel<ChatEvent>,
    state: State<'_, AppState>,
) -> CortexResult<String> {
    let p = state.project(&project_id)?;
    state.chats.retry(&p, &chat_id, sink(on_event))
}

#[tauri::command]
fn stop_turn(chat_id: String, state: State<'_, AppState>) {
    state.chats.stop(&chat_id);
}

#[tauri::command]
fn continue_waiting(chat_id: String, state: State<'_, AppState>) {
    state.chats.continue_waiting(&chat_id);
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
    let p = state.project(&project_id)?;
    state.chats.allow_denied(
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
    let p = state.project(&project_id)?;
    state.chats.dismiss_notice(&p.id, &chat_id, &notice_id)
}

#[tauri::command]
fn notice_suggestions(
    project_id: String,
    chat_id: String,
    notice_id: String,
    state: State<'_, AppState>,
) -> CortexResult<Vec<Suggestion>> {
    let p = state.project(&project_id)?;
    state.chats.notice_suggestions(&p, &chat_id, &notice_id)
}

#[tauri::command]
fn restart_with_summary(
    project_id: String,
    chat_id: String,
    on_event: Channel<ChatEvent>,
    state: State<'_, AppState>,
) -> CortexResult<Option<String>> {
    let p = state.project(&project_id)?;
    state
        .chats
        .restart_with_summary(&p, &chat_id, sink(on_event))
}

#[tauri::command]
fn lock_status(path: String, state: State<'_, AppState>) -> Option<LockOwner> {
    state.chats.lock_status(&path)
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
            "smoke_chat_report è disponibile solo con CORTEX_SMOKE=chat".into(),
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
        "la prova della chat esiste solo nelle build di debug".into(),
    ))
}

/* ---------- Avvio ---------- */

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let env = EnvSnapshot::from_process();
    let (data, lock) = data_dir::open(&env, &SystemProbe);
    let (loaded_settings, settings_warning) = settings::load(&data.path, data.writable);
    let smoke = smoke::enabled();
    let smoke_mode = smoke::mode();
    let gate = Arc::new(WriteGate::new(data, Box::new(SystemProbe)));
    let edit_lock = EditLock::new();
    let chats = ChatStore::new(
        Arc::clone(&gate),
        Arc::clone(&edit_lock),
        ChatConfig::default(),
    );
    let state = AppState {
        gate: Arc::clone(&gate),
        lock: Mutex::new(lock),
        settings: Mutex::new(loaded_settings),
        settings_warning,
        smoke,
        smoke_mode: smoke_mode.clone(),
        smoke_done: Arc::new(AtomicBool::new(false)),
        projects_warning: Mutex::new(None),
        chats: Arc::clone(&chats),
        watcher: Mutex::new(None),
    };

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            boot_info,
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
            smoke_chat_report
        ])
        .setup(move |app| {
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("Cortex")
                .inner_size(1280.0, 820.0)
                .min_inner_size(900.0, 600.0)
                .visible(!smoke)
                .build()?;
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
            if smoke {
                let limit = if smoke_mode.as_deref() == Some("chat") {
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
        .expect("avvio di Cortex Tauri non riuscito");

    app.run(|handle, event| {
        // All'uscita: si fermano i turni (il testo arrivato resta), poi si toglie il lock.
        if let RunEvent::Exit = event {
            let state = handle.state::<AppState>();
            state.chats.stop_all(std::time::Duration::from_secs(3));
            state.release_lock();
        }
    });
}
