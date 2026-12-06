//! Impostazioni complete (T3): un solo `get_app_settings` / `set_app_settings` per le sezioni
//! Aspetto, Chat, Terminale, Agenti e Dati. Ognuna resta nel suo file, nel formato di chi la usa:
//!
//! - Aspetto e archiviazione automatica delle chat: `tauri-settings.json` (solo Tauri);
//! - Chat (modalità delle nuove chat, avviso di inattività): la chiave `chat` di `agents.json`,
//!   come `ChatSettings` di Swift (le altre chiavi restano com'erano);
//! - Terminale: `terminal-settings.json` (Swift) più il disegno WebGL/DOM in `tauri-settings.json`;
//! - Agenti: i provider di `agents.json`. Le variabili d'ambiente non viaggiano verso la UI (solo i
//!   nomi): possono contenere chiavi, e qui non si modificano.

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
/// `ChatSettings.inactivityRange` di Swift.
pub const INACTIVITY_RANGE: std::ops::RangeInclusive<u64> = 30..=3_600;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatSettingsView {
    pub default_mode: ChatMode,
    /// Secondi senza eventi prima di «bloccato?» (30–3600).
    pub inactivity_timeout: u64,
    /// Giorni senza attività prima delle Archiviate (0 = mai).
    pub auto_archive_days: u32,
}

/// Un agente per Impostazioni › Agenti: il comando (modificabile) e il rilevamento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentEntry {
    pub kind: AgentKind,
    pub name: String,
    pub executable: String,
    pub arguments: Vec<String>,
    pub continue_arguments: Vec<String>,
    /// Solo i nomi delle variabili d'ambiente del provider, mai i valori.
    pub environment_names: Vec<String>,
    pub dangerous: Vec<String>,
    pub issues: Vec<String>,
    pub is_default: bool,
    pub detection: Option<Detection>,
}

/// Il comando di un agente come lo modifica la UI (l'ambiente resta quello salvato).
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
    /// PATH del rilevamento (`null` finché non è stato fatto).
    pub search_path: Option<String>,
    pub agents_warning: Option<String>,
    pub data: DataDirInfo,
    pub themes: ThemesLoad,
}

/// Solo le sezioni presenti cambiano.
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

/// Modalità e inattività dalla chiave `chat` di `agents.json`, letti come Swift: modalità
/// sconosciuta → Sola lettura; inattività fuori scala o mancante → 120 s.
pub fn chat_prefs_from(value: &Value) -> (ChatMode, u64) {
    let mode = value
        .get("defaultMode")
        .cloned()
        .and_then(|v| serde_json::from_value::<ChatMode>(v).ok())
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

/// Applica la modifica di un comando (nome solo per il personalizzato, come Swift).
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
