//! Tauri-only settings: `<data>/tauri-settings.json`.
//!
//! `{ "version": 1, "themeId": "system", "variant": "auto", "sidebar2Collapsed": false, "lastLocation": null,
//!    "terminalRenderer": "webgl", "claudeRenderer": "auto", "chatAutoArchiveDays": 4 }` (the renderers
//! since T2, Settings › Terminal; automatic archiving since T3, Settings › Chat; an earlier file
//! without these keys is read with the defaults). T16: `notesView` (`"knowledge"` | `"folders"`, default
//! knowledge), the Notes pane's left column; an unknown value is read as the default. T19b: `editorFont`
//! (a family name, default `ui-monospace`) and `editorFontSize` (11–24 px, default 14), the note
//! editor's font (Settings › Appearance); missing or wrong values are read as the defaults.
//! If the folder is not writable, the changes stay in memory (the UI keeps them).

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

/// Terminal drawing: WebGL (default) or DOM. The automatic fallback at the first WebGL error holds
/// for the session; this is the user's explicit choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TerminalRenderer {
    #[default]
    Webgl,
    Dom,
}

/// T16: what the Notes pane's left column shows (the toggle arrives in T16b).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum NotesView {
    #[default]
    Knowledge,
    Folders,
}

/// A wrong or unknown `notesView` is the default, not an unreadable file.
fn lenient_notes_view<'de, D: Deserializer<'de>>(d: D) -> Result<NotesView, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

pub const DEFAULT_EDITOR_FONT: &str = "ui-monospace";
pub const DEFAULT_EDITOR_FONT_SIZE: u32 = 14;
pub const EDITOR_FONT_SIZE_RANGE: (u32, u32) = (11, 24);

fn default_editor_font() -> String {
    DEFAULT_EDITOR_FONT.into()
}

/// A family name, at most 100 characters; anything else (or empty) is the default.
fn clean_editor_font(v: &str) -> String {
    let v = v.trim();
    if v.is_empty() || v.chars().count() > 100 || v.chars().any(|c| c.is_control()) {
        default_editor_font()
    } else {
        v.to_string()
    }
}

fn clamp_editor_font_size(n: u32) -> u32 {
    n.clamp(EDITOR_FONT_SIZE_RANGE.0, EDITOR_FONT_SIZE_RANGE.1)
}

fn lenient_editor_font<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_str()
        .map(clean_editor_font)
        .unwrap_or_else(default_editor_font))
}

fn lenient_editor_font_size<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_f64()
        .filter(|n| n.is_finite())
        .map(|n| clamp_editor_font_size(n.round().clamp(0.0, 1000.0) as u32))
        .unwrap_or(DEFAULT_EDITOR_FONT_SIZE))
}

/// Where you left off. In T0 only `{ "kind": "project", "id": "<UUID>" }`.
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
    /// Chats idle for that many days go among the Archived (a view rule, no file changes);
    /// 0 = never (T3, Settings › Chat).
    pub chat_auto_archive_days: u32,
    /// T16: the Notes pane's left column.
    #[serde(deserialize_with = "lenient_notes_view")]
    pub notes_view: NotesView,
    /// T19b: the note editor's font family (Settings › Appearance).
    #[serde(deserialize_with = "lenient_editor_font")]
    pub editor_font: String,
    /// T19b: the note editor's font size in px (11–24).
    #[serde(deserialize_with = "lenient_editor_font_size")]
    pub editor_font_size: u32,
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
            notes_view: NotesView::Knowledge,
            editor_font: default_editor_font(),
            editor_font_size: DEFAULT_EDITOR_FONT_SIZE,
        }
    }
}

/// `Some(None)` = «set to null», `None` = «do not touch».
fn double_option<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// The changes: only the fields present change.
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes_view: Option<NotesView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editor_font: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editor_font_size: Option<u32>,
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
        if let Some(v) = patch.notes_view {
            self.notes_view = v;
        }
        if let Some(f) = patch.editor_font {
            self.editor_font = clean_editor_font(&f);
        }
        if let Some(n) = patch.editor_font_size {
            self.editor_font_size = clamp_editor_font_size(n);
        }
    }
}

pub fn settings_path(dir: &Path) -> PathBuf {
    dir.join(SETTINGS_FILE)
}

/// Reads the settings. Missing file = default values. Unreadable file: warning, and a backup next to
/// it only if the folder is writable.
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
                Some(format!("{SETTINGS_FILE} not readable: {e}")),
            )
        }
    };
    match serde_json::from_slice::<AppSettings>(&bytes) {
        Ok(s) => (s, None),
        Err(err) if writable => {
            let warning = match json_io::move_to_backup(&path) {
                Ok(b) => format!(
                    "{SETTINGS_FILE} unreadable, moved to {}: {err}",
                    b.file_name().unwrap_or_default().to_string_lossy()
                ),
                Err(_) => format!("{SETTINGS_FILE} unreadable and cannot be moved: {err}"),
            };
            (AppSettings::default(), Some(warning))
        }
        Err(err) => (
            AppSettings::default(),
            Some(format!(
                "{SETTINGS_FILE} unreadable, left where it is: {err}"
            )),
        ),
    }
}

/// Saves atomically. Read-only refuses with `CortexError::ReadOnly`.
pub fn save(dir: &Path, writable: bool, settings: &AppSettings) -> CortexResult<()> {
    if !writable {
        return Err(CortexError::ReadOnly(
            "Read-only: the settings apply only until Cortex closes.".into(),
        ));
    }
    json_io::write_json_atomic(&settings_path(dir), settings)
}
