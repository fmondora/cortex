//! Smoke run: with `CORTEX_SMOKE=1` the window starts hidden, the frontend calls `smoke_report` after
//! the first render, here **one JSON line** is printed on stdout and the app exits with 0. If the
//! frontend does not answer within 15 s, `{"smoke":"timeout",…}` is printed and the app exits with 1.

use crate::data_dir::DataDirInfo;
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const ENV_SMOKE: &str = "CORTEX_SMOKE";
pub const TIMEOUT: Duration = Duration::from_secs(15);
/// The live runs (`CORTEX_SMOKE=chat|terminal|session`) must finish within 30 s.
pub const CHAT_TIMEOUT: Duration = Duration::from_secs(30);
/// T19a: the screen walks (`english`, `areas`, `areas-plant`) visit ~19 screens with the window hidden,
/// where timers are throttled: they take ~29 s (measured before T19a too), a hair under
/// [`CHAT_TIMEOUT`]. Their scripts allow 60 s; the watchdog stops them a little before that.
pub const WALK_TIMEOUT: Duration = Duration::from_secs(55);

/// The watchdog for a smoke run.
pub fn timeout_for(mode: Option<&str>) -> Duration {
    match mode {
        Some("english" | "areas" | "areas-plant") => WALK_TIMEOUT,
        Some(_) => CHAT_TIMEOUT,
        None => TIMEOUT,
    }
}

pub fn enabled() -> bool {
    std::env::var(ENV_SMOKE).is_ok_and(|v| !v.trim().is_empty() && v.trim() != "0")
}

/// `CORTEX_SMOKE=idle` (T8, Release too; the old `riposo` is still accepted): like `CORTEX_SMOKE=1`,
/// but after the report the app stays open (hidden window) to measure the idle RAM.
pub fn resting() -> bool {
    std::env::var(ENV_SMOKE).is_ok_and(|v| matches!(v.trim(), "idle" | "riposo"))
}

/// The live runs, only in debug builds (they do not exist in release builds):
/// `chat` (T1), `terminal` and `session` (T2), `attention` (T3), `files` (T4), `bot` (T5),
/// `agentic` (T6), `pipeline` (T7), `t9` (T9: tables and local plugin agents), `chat-terminal`
/// (T10a), `terminal-theme` (T10b: palette and shell marks), `restore` (T11: two launches, the restore),
/// `bot-session-proposal` (T12: a bot-started Session waits for Approve), `english` (T13a: no Italian
/// on any screen), `review` (T14: forged workspaces and a held worktree through the real IPC), `tabs`
/// (T16a: two launches, the Notes tabs and their restore), `areas` (T17: the T13a walk, looking for
/// the old name «Project»), `areas-plant` (T17: the same with one planted, to prove it bites),
/// `knowledge-sources` (T18a: the four source groups of the Knowledge pane, read-only tabs),
/// `mcp-registry` (T18b: an added MCP with a secret, tested, granted to one bot, two fake turns),
/// `knowledge-search` (T18c: the local search index, its scope, the UI, a rebuild) and
/// `knowledge-ask` (T18d: Ask with citations, a bot's `cortex_search` in and out of its scope) and
/// `split` (T19a: two launches, the Knowledge pane split with typed tabs and its restore) and
/// `checks-triage` (T20b: `cortex_run_check` from a bot turn, a `#triage` note as a task).
pub const MODES: [&str; 25] = [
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
    "review",
    "tabs",
    "areas",
    "areas-plant",
    "knowledge-sources",
    "mcp-registry",
    "knowledge-search",
    "knowledge-ask",
    "split",
    "editor",
    "checks-triage",
];

/// `Some(mode)` with `CORTEX_SMOKE=<mode>` (one of [`MODES`]), only in debug builds.
pub fn mode() -> Option<String> {
    let v = std::env::var(ENV_SMOKE).ok()?;
    let v = v.trim();
    (cfg!(debug_assertions) && MODES.contains(&v)).then(|| v.to_string())
}

/// What the frontend really drew.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmokeReport {
    pub rendered: bool,
    /// Id of the resolved app theme (e.g. `system`).
    pub theme: String,
    /// Projects shown in bar 1.
    pub projects: u32,
    /// Of these, how many marked «missing folder».
    pub missing: u32,
}

/// The line printed on stdout. The field order is the spec's.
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
    /// `.instance.lock` present at the time of the report.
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
