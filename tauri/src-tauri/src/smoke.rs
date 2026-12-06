//! Prova smoke: con `CORTEX_SMOKE=1` la finestra parte nascosta, il frontend chiama `smoke_report`
//! dopo il primo render, qui si stampa **una riga JSON** su stdout e si esce con 0. Se il frontend
//! non risponde entro 15 s si stampa `{"smoke":"timeout",…}` e si esce con 1.

use crate::data_dir::DataDirInfo;
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const ENV_SMOKE: &str = "CORTEX_SMOKE";
pub const TIMEOUT: Duration = Duration::from_secs(15);
/// Le prove dal vivo (`CORTEX_SMOKE=chat|terminal|session`) devono finire entro 30 s.
pub const CHAT_TIMEOUT: Duration = Duration::from_secs(30);

pub fn enabled() -> bool {
    std::env::var(ENV_SMOKE).is_ok_and(|v| !v.trim().is_empty() && v.trim() != "0")
}

/// `CORTEX_SMOKE=riposo` (T8, anche in Release): come `CORTEX_SMOKE=1`, ma dopo il rapporto l'app
/// resta aperta (finestra nascosta) per misurare la RAM a riposo.
pub fn resting() -> bool {
    std::env::var(ENV_SMOKE).is_ok_and(|v| v.trim() == "riposo")
}

/// Le prove dal vivo, solo nelle build di debug (non esistono in quelle di rilascio):
/// `chat` (T1), `terminal` e `session` (T2), `attention` (T3), `files` (T4), `bot` (T5),
/// `agentic` (T6), `pipeline` (T7), `t9` (T9: tabelle e agenti dei plugin locali), `chat-terminal`
/// (T10a), `terminal-theme` (T10b: palette e segni della shell), `restore` (T11: due avvii, la ripresa),
/// `bot-session-proposal` (T12: a bot-started Session waits for Approve), `english` (T13a: no Italian
/// on any screen).
pub const MODES: [&str; 14] = [
    "chat",
    "terminal",
    "session",
    "attention",
    "files",
    "bot",
    "agentic",
    "pipeline",
    "t9",
    "chat-terminal",
    "terminal-theme",
    "restore",
    "bot-session-proposal",
    "english",
];

/// `Some(modo)` con `CORTEX_SMOKE=<modo>` (uno di [`MODES`]), solo nelle build di debug.
pub fn mode() -> Option<String> {
    let v = std::env::var(ENV_SMOKE).ok()?;
    let v = v.trim();
    (cfg!(debug_assertions) && MODES.contains(&v)).then(|| v.to_string())
}

/// Ciò che il frontend ha davvero disegnato.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmokeReport {
    pub rendered: bool,
    /// Id del tema dell'app risolto (es. `system`).
    pub theme: String,
    /// Progetti mostrati in barra 1.
    pub projects: u32,
    /// Di questi, quanti segnati «cartella mancante».
    pub missing: u32,
}

/// La riga stampata su stdout. L'ordine dei campi è quello della spec.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SmokeLine {
    pub smoke: &'static str,
    pub isolated: bool,
    pub writable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub readonly_reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub projects: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub missing: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    pub rendered: bool,
    /// `.instance.lock` presente al momento del rapporto.
    pub lock: bool,
}

impl SmokeLine {
    pub fn ok(data: &DataDirInfo, report: &SmokeReport, lock: bool) -> Self {
        SmokeLine {
            smoke: "ok",
            isolated: data.isolated,
            writable: data.writable,
            readonly_reason: data.readonly_reason.as_ref().map(|r| r.kind()),
            projects: Some(report.projects),
            missing: Some(report.missing),
            theme: Some(report.theme.clone()),
            rendered: report.rendered,
            lock,
        }
    }

    pub fn timeout(data: &DataDirInfo, lock: bool) -> Self {
        SmokeLine {
            smoke: "timeout",
            isolated: data.isolated,
            writable: data.writable,
            readonly_reason: data.readonly_reason.as_ref().map(|r| r.kind()),
            projects: None,
            missing: None,
            theme: None,
            rendered: false,
            lock,
        }
    }

    pub fn to_line(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{\"smoke\":\"error\"}".into())
    }
}
