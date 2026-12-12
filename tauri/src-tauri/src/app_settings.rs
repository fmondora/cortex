//! Full settings (T3): a single `get_app_settings` / `set_app_settings` for the Appearance, Chat,
//! Terminal, Agents and Data sections. Each one stays in its own file, in the format of its user:
//!
//! - Appearance and automatic chat archiving: `tauri-settings.json` (Tauri only);
//! - Chat (mode of new chats, inactivity warning): the `chat` key of `agents.json`, like Swift's
//!   `ChatSettings` (the other keys stay as they were);
//! - Terminal: `terminal-settings.json` (Swift) plus WebGL/DOM rendering in `tauri-settings.json`;
//! - Agents: the providers of `agents.json`. Environment variables do not travel to the UI (names
//!   only): they may contain keys, and they are not edited here.

use crate::agents::detect::Detection;
use crate::agents::{AgentKind, AgentStore};
use crate::chat::model::ChatMode;
use crate::chat::store::ChatPrefs;
use crate::data_dir::DataDirInfo;
use crate::error::{CortexError, CortexResult};
use crate::settings::{AppSettings, AppSettingsPatch};
use crate::terminal::TerminalSettings;
use crate::themes::ThemesLoad;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

pub const DEFAULT_INACTIVITY: u64 = 120;
/// Swift's `ChatSettings.inactivityRange`.
pub const INACTIVITY_RANGE: std::ops::RangeInclusive<u64> = 30..=3_600;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatSettingsView {
    pub default_mode: ChatMode,
    /// Seconds without events before «stuck?» (30–3600).
    pub inactivity_timeout: u64,
    /// Days without activity before Archived (0 = never).
    pub auto_archive_days: u32,
}

/// An agent for Settings › Agents: the command (editable) and the detection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentEntry {
    pub kind: AgentKind,
    pub name: String,
    pub executable: String,
    pub arguments: Vec<String>,
    pub continue_arguments: Vec<String>,
    /// Only the names of the provider's environment variables, never the values.
    pub environment_names: Vec<String>,
    pub dangerous: Vec<String>,
    pub issues: Vec<String>,
    pub is_default: bool,
    pub detection: Option<Detection>,
}

/// An agent's command as the UI edits it (the environment stays the saved one).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentEdit {
    pub kind: AgentKind,
    pub name: String,
    pub executable: String,
    pub arguments: Vec<String>,
    pub continue_arguments: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FullSettings {
    pub app: AppSettings,
    pub chat: ChatSettingsView,
    pub terminal: TerminalSettings,
    pub agents: Vec<AgentEntry>,
    /// Detection PATH (`null` until it has run).
    pub search_path: Option<String>,
    pub agents_warning: Option<String>,
    pub data: DataDirInfo,
    pub themes: ThemesLoad,
}

/// Only the sections present change.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FullSettingsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<AppSettingsPatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat: Option<ChatSettingsView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal: Option<TerminalSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentEdit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reset_agent: Option<AgentKind>,
}

/// Mode and inactivity from the `chat` key of `agents.json`, read like Swift: unknown mode →
/// Read-only; inactivity out of range or missing → 120 s. T33: Full is never a default: `"full"`
/// reads as Read-only too.
pub fn chat_prefs_from(value: &Value) -> (ChatMode, u64) {
    let mode = value
        .get("defaultMode")
        .cloned()
        .and_then(|v| serde_json::from_value::<ChatMode>(v).ok())
        .filter(|m| *m != ChatMode::Full)
        .unwrap_or_default();
    let timeout = value
        .get("inactivityTimeout")
        .and_then(Value::as_u64)
        .filter(|t| INACTIVITY_RANGE.contains(t))
        .unwrap_or(DEFAULT_INACTIVITY);
    (mode, timeout)
}

pub fn chat_prefs(agents: &AgentStore) -> ChatPrefs {
    let (mode, timeout) = chat_prefs_from(&agents.chat_settings());
    ChatPrefs {
        default_mode: Some(mode),
        inactivity: Some(Duration::from_secs(timeout)),
    }
}

pub fn chat_view(agents: &AgentStore, app: &AppSettings) -> ChatSettingsView {
    let (default_mode, inactivity_timeout) = chat_prefs_from(&agents.chat_settings());
    ChatSettingsView {
        default_mode,
        inactivity_timeout,
        auto_archive_days: app.chat_auto_archive_days,
    }
}

pub fn validate_chat(c: &ChatSettingsView) -> CortexResult<()> {
    if c.default_mode == ChatMode::Full {
        return Err(CortexError::Conflict(
            "Full is never the default mode: choose it in a chat's mode menu.".into(),
        ));
    }
    if !INACTIVITY_RANGE.contains(&c.inactivity_timeout) {
        return Err(CortexError::Conflict(
            "The inactivity notice goes from 30 seconds to one hour.".into(),
        ));
    }
    Ok(())
}

pub fn mode_id(m: ChatMode) -> &'static str {
    match m {
        ChatMode::ReadOnly => "readOnly",
        ChatMode::Plan => "plan",
        ChatMode::Edit => "edit",
        ChatMode::Full => "full",
    }
}

pub fn agent_entries(agents: &AgentStore) -> Vec<AgentEntry> {
    agents
        .providers()
        .into_iter()
        .map(|p| AgentEntry {
            kind: p.kind,
            name: p.name.clone(),
            executable: p.executable.clone(),
            arguments: p.arguments.clone(),
            continue_arguments: p.continue_arguments.clone(),
            environment_names: p.environment.keys().cloned().collect(),
            dangerous: p.dangerous_arguments(),
            issues: p.configuration_issues(),
            is_default: p.is_default(),
            detection: agents.detection(p.kind),
        })
        .collect()
}

/// Applies an edit of a command (name only for the custom one, like Swift).
pub fn apply_agent_edit(agents: &AgentStore, edit: AgentEdit) -> CortexResult<()> {
    let mut p = agents.provider(edit.kind);
    if edit.kind == AgentKind::Custom && !edit.name.trim().is_empty() {
        p.name = edit.name.trim().to_string();
    }
    p.executable = edit.executable.trim().to_string();
    p.arguments = edit.arguments;
    p.continue_arguments = edit.continue_arguments;
    agents.update(p)
}
