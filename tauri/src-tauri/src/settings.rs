//! Impostazioni solo di Tauri: `<data>/tauri-settings.json`.
//!
//! `{ "version": 1, "themeId": "system", "variant": "auto", "sidebar2Collapsed": false, "lastLocation": null,
//!    "terminalRenderer": "webgl", "claudeRenderer": "auto", "chatAutoArchiveDays": 4 }` (i renderer
//! da T2, Impostazioni › Terminale; l'archiviazione automatica da T3, Impostazioni › Chat; un file
//! precedente senza queste chiavi si legge con i predefiniti).
//! Se la cartella non è scrivibile, le modifiche restano in memoria (le tiene la UI).

use crate::error::{CortexError, CortexResult};
use crate::json_io;
pub use crate::terminal::command::ClaudeRenderer;
use serde::{Deserialize, Deserializer, Serialize};
use std::path::{Path, PathBuf};

pub const SETTINGS_FILE: &str = "tauri-settings.json";
pub const SETTINGS_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Variant {
    #[default]
    Auto,
    Light,
    Dark,
}

/// Disegno del terminale: WebGL (predefinito) o DOM. Il ripiego automatico al primo errore di
/// WebGL vale per la sessione; questa è la scelta esplicita dell'utente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TerminalRenderer {
    #[default]
    Webgl,
    Dom,
}

/// Dove eri rimasto. In T0 solo `{ "kind": "project", "id": "<UUID>" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    pub kind: String,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub version: u32,
    pub theme_id: String,
    pub variant: Variant,
    pub sidebar2_collapsed: bool,
    pub last_location: Option<Location>,
    pub terminal_renderer: TerminalRenderer,
    pub claude_renderer: ClaudeRenderer,
    /// Chat ferme da tanti giorni vanno fra le Archiviate (regola di vista, nessun file cambia);
    /// 0 = mai (T3, Impostazioni › Chat).
    pub chat_auto_archive_days: u32,
}

pub const DEFAULT_AUTO_ARCHIVE_DAYS: u32 = 4;

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            version: SETTINGS_VERSION,
            theme_id: "system".into(),
            variant: Variant::Auto,
            sidebar2_collapsed: false,
            last_location: None,
            terminal_renderer: TerminalRenderer::Webgl,
            claude_renderer: ClaudeRenderer::Auto,
            chat_auto_archive_days: DEFAULT_AUTO_ARCHIVE_DAYS,
        }
    }
}

/// `Some(None)` = «metti a null», `None` = «non toccare».
fn double_option<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// Le modifiche: solo i campi presenti cambiano.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppSettingsPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<Variant>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar2_collapsed: Option<bool>,
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub last_location: Option<Option<Location>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_renderer: Option<TerminalRenderer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_renderer: Option<ClaudeRenderer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_auto_archive_days: Option<u32>,
}

impl AppSettings {
    pub fn apply(&mut self, patch: AppSettingsPatch) {
        if let Some(t) = patch.theme_id {
            self.theme_id = t;
        }
        if let Some(v) = patch.variant {
            self.variant = v;
        }
        if let Some(c) = patch.sidebar2_collapsed {
            self.sidebar2_collapsed = c;
        }
        if let Some(l) = patch.last_location {
            self.last_location = l;
        }
        if let Some(r) = patch.terminal_renderer {
            self.terminal_renderer = r;
        }
        if let Some(r) = patch.claude_renderer {
            self.claude_renderer = r;
        }
        if let Some(d) = patch.chat_auto_archive_days {
            self.chat_auto_archive_days = d.min(365);
        }
    }
}

pub fn settings_path(dir: &Path) -> PathBuf {
    dir.join(SETTINGS_FILE)
}

/// Legge le impostazioni. File mancante = valori di default. File illeggibile: avviso, e backup
/// accanto solo se la cartella è scrivibile.
pub fn load(dir: &Path, writable: bool) -> (AppSettings, Option<String>) {
    if !dir.is_absolute() {
        return (AppSettings::default(), None);
    }
    let path = settings_path(dir);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return (AppSettings::default(), None)
        }
        Err(e) => {
            return (
                AppSettings::default(),
                Some(format!("{SETTINGS_FILE} non leggibile: {e}")),
            )
        }
    };
    match serde_json::from_slice::<AppSettings>(&bytes) {
        Ok(s) => (s, None),
        Err(err) if writable => {
            let warning = match json_io::move_to_backup(&path) {
                Ok(b) => format!(
                    "{SETTINGS_FILE} illeggibile, spostato in {}: {err}",
                    b.file_name().unwrap_or_default().to_string_lossy()
                ),
                Err(_) => format!("{SETTINGS_FILE} illeggibile e non spostabile: {err}"),
            };
            (AppSettings::default(), Some(warning))
        }
        Err(err) => (
            AppSettings::default(),
            Some(format!(
                "{SETTINGS_FILE} illeggibile, lasciato dov'è: {err}"
            )),
        ),
    }
}

/// Salva in modo atomico. In sola lettura rifiuta con `CortexError::ReadOnly`.
pub fn save(dir: &Path, writable: bool, settings: &AppSettings) -> CortexResult<()> {
    if !writable {
        return Err(CortexError::ReadOnly(
            "Sola lettura: le impostazioni valgono solo per questa sessione.".into(),
        ));
    }
    json_io::write_json_atomic(&settings_path(dir), settings)
}
