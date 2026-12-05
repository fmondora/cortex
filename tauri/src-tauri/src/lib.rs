//! Cortex Tauri, round T0: cartella dati, lock di istanza, progetti, impostazioni, temi, smoke.

pub mod data_dir;
pub mod error;
pub mod instance;
pub mod json_io;
pub mod projects;
pub mod settings;
pub mod smoke;
pub mod themes;

use data_dir::{DataDirInfo, EnvSnapshot, SystemProbe};
use error::{CortexError, CortexResult};
use instance::InstanceLock;
use projects::ProjectsLoad;
use serde::{Deserialize, Serialize};
use settings::{AppSettings, AppSettingsPatch};
use smoke::{SmokeLine, SmokeReport};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};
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
}

pub struct AppState {
    pub data: DataDirInfo,
    pub lock: Mutex<Option<InstanceLock>>,
    pub settings: Mutex<AppSettings>,
    pub settings_warning: Option<String>,
    pub smoke: bool,
    pub smoke_done: Arc<AtomicBool>,
    /// Il primo avviso su `projects.json` (es. spostato in backup) resta per tutta la sessione:
    /// alla lettura successiva il file non c'è più e l'avviso sparirebbe.
    pub projects_warning: Mutex<Option<String>>,
}

impl AppState {
    fn release_lock(&self) {
        if let Ok(mut guard) = self.lock.lock() {
            if let Some(mut lock) = guard.take() {
                let _ = lock.release();
            }
        }
    }

    fn load_projects(&self) -> ProjectsLoad {
        let mut res = projects::load(&self.data.path, self.data.writable);
        if let Ok(mut sticky) = self.projects_warning.lock() {
            match (&res.warning, sticky.as_ref()) {
                (Some(w), _) => *sticky = Some(w.clone()),
                (None, Some(w)) => res.warning = Some(w.clone()),
                (None, None) => {}
            }
        }
        res
    }

    fn lock_present(&self) -> bool {
        instance::lock_path(&self.data.path).exists()
    }
}

#[tauri::command]
fn boot_info(app: AppHandle, state: State<'_, AppState>) -> CortexResult<BootInfo> {
    let settings = state
        .settings
        .lock()
        .map_err(|_| CortexError::Io("stato delle impostazioni non disponibile".into()))?
        .clone();
    Ok(BootInfo {
        app_version: app.package_info().version.to_string(),
        data_dir: state.data.clone(),
        projects: state.load_projects(),
        settings,
        settings_warning: state.settings_warning.clone(),
        themes: themes::list(&state.data.path),
        smoke: state.smoke,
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
    settings::save(&state.data.path, state.data.writable, &next)?;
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
    let line = SmokeLine::ok(&state.data, &report, state.lock_present());
    print_line(&line.to_line());
    app.exit(0);
    Ok(())
}

fn print_line(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let env = EnvSnapshot::from_process();
    let (data, lock) = data_dir::open(&env, &SystemProbe);
    let (loaded_settings, settings_warning) = settings::load(&data.path, data.writable);
    let smoke = smoke::enabled();
    let state = AppState {
        data,
        lock: Mutex::new(lock),
        settings: Mutex::new(loaded_settings),
        settings_warning,
        smoke,
        smoke_done: Arc::new(AtomicBool::new(false)),
        projects_warning: Mutex::new(None),
    };

    let app = tauri::Builder::default()
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            boot_info,
            list_projects,
            set_settings,
            smoke_report
        ])
        .setup(move |app| {
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("Cortex")
                .inner_size(1280.0, 820.0)
                .min_inner_size(900.0, 600.0)
                .visible(!smoke)
                .build()?;
            if smoke {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(smoke::TIMEOUT);
                    let state = handle.state::<AppState>();
                    if !state.smoke_done.swap(true, Ordering::SeqCst) {
                        print_line(
                            &SmokeLine::timeout(&state.data, state.lock_present()).to_line(),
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
        // Il lock si toglie all'uscita, anche quando si chiude l'ultima finestra.
        if let RunEvent::Exit = event {
            handle.state::<AppState>().release_lock();
        }
    });
}
