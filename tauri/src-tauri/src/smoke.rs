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
/// [`CHAT_TIMEOUT`]. Their scripts allow 60 s; the watchdog stops them a little before that. T20c:
/// `bot-schedule` too (about 4 s, but its driver waits up to ~50 s on slow turns and then says why).
pub const WALK_TIMEOUT: Duration = Duration::from_secs(55);

/// The watchdog for a smoke run.
pub fn timeout_for(mode: Option<&str>) -> Duration {
    match mode {
        Some(WRITES_MODE) => WRITES_TIMEOUT,
        Some(
            "english" | "areas" | "areas-plant" | SCHEDULE_MODE | PERF_MODE | USABILITY_MODE
            | ATTACH_MODE | PASTE_MODE,
        ) => WALK_TIMEOUT,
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
/// `checks-triage` (T20b: `cortex_run_check` from a bot turn, a `#triage` note as a task) and
/// `bot-schedule` (T20c: the bot scheduler on a fake clock, the only mode that starts timers) and
/// `knowledge-perf` (T21a: the cold open of a large area, two launches, and the launch work's order) and
/// `knowledge-writes` (T21b: an agent writing ten notes a second into an area open on Knowledge) and
/// `shell-usability` (T21c: one switcher, the editor header in a 360 px pane, sidebar 2's width and
/// texts, ⌘, for Settings) and `mcp-ask-usability` (T21d: Add MCP tested before saving with a
/// secret, the note kept, an Ask chat titled from its question, plain search results, a missing area)
/// and `pinned-notes` (T23a: pins from the menus, reorder, a rename and a delete on disk, a relaunch)
/// and `talk-to-cortex` (T23b: «@cortex» in an area chat pins a note, Undo, an ambiguous name) and
/// `bot-codex` (T22a: a Codex bot's scheduled and chat turns on the fake Codex) and `bot-qwen` (T22b:
/// the same on the fake Qwen Code) and `area-icons` (T22c: one icon per kind, a relaunch, the five
/// places, one removed) and `resume-all` (T22d: four launches, the whole saved state compared, a crash)
/// and `pipeline-states` (T22e: the Fonderia with states up to the first HITL gate, the States view,
/// zoom and Fit, the agent popover) and `chat-attachments` (T22f: an image and a PDF in an area chat and
/// in a bot chat, the fake Claude hashing every listed path, a relaunch keeping the thumbnails) and
/// `terminal-mode` (T24a: a Claude Code terminal's explicit permission mode, its linked chat, a mode
/// change on the tab, a Shell's argv) and `updates` (T25a: the updater on a loopback server with a
/// throwaway key: found, no install without a click, a tampered artifact refused, the intact one
/// verified and recorded, the data folder unchanged) and `terminal-resume-latest` (T29a: `/clear` in
/// a Claude terminal and in a chat's live terminal, then the reopen and the chat's next turn resume
/// the latest conversation) and `chat-paste-files` (T32a: two files on a private pasteboard pasted in an
/// area chat and a bot chat, the general pasteboard untouched) and `pasteboard-dump` (T32a: the item
/// types of the general pasteboard, types and counts only, for Francesco to run by hand).
pub const MODES: [&str; 45] = [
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
    SCHEDULE_MODE,
    PERF_MODE,
    WRITES_MODE,
    SHELL_MODE,
    USABILITY_MODE,
    PINS_MODE,
    CORTEX_MODE,
    CODEX_MODE,
    QWEN_MODE,
    GROK_MODE,
    ICONS_MODE,
    RESUME_MODE,
    STATES_MODE,
    ATTACH_MODE,
    TERMINAL_MODE_MODE,
    UPDATES_MODE,
    RESUME_LATEST_MODE,
    AREA_AGENTS_MODE,
    PASTE_MODE,
    PASTEBOARD_DUMP_MODE,
];

/// T32a (I32): files pasted in an area chat and a bot chat from a private named pasteboard
/// (`CORTEX_PASTEBOARD_NAME`); its driver is `chat/smokePaste.ts` and `smoke_paste_*` in `lib.rs`.
pub const PASTE_MODE: &str = "chat-paste-files";

/// T32a (I32): prints the item types of the general pasteboard (or the private one named by
/// `CORTEX_PASTEBOARD_NAME`), types and counts only, never contents, and exits before anything else
/// starts (no data folder, no window).
pub const PASTEBOARD_DUMP_MODE: &str = "pasteboard-dump";

/// T29a (I30): a Claude terminal follows `/clear` and reopens on the latest conversation; its driver
/// is `resume_smoke.rs`.
pub const RESUME_LATEST_MODE: &str = "terminal-resume-latest";

/// In this mode only, a «minute» of the idle pause is 400 ms: the fixture's 5 minutes (the minimum)
/// pause the terminal after 2 s.
pub const RESUME_LATEST_IDLE_MINUTE: Duration = Duration::from_millis(400);

/// The terminals' configuration: the default, except the idle «minute» of [`RESUME_LATEST_MODE`]
/// (which exists only in debug builds).
pub fn terminal_config(mode: Option<&str>) -> crate::terminal::store::TerminalConfig {
    let mut c = crate::terminal::store::TerminalConfig::default();
    if mode == Some(RESUME_LATEST_MODE) {
        c.idle_minute = RESUME_LATEST_IDLE_MINUTE;
    }
    c
}

/// T25a (I27): the in-app updater against a loopback server.
pub const UPDATES_MODE: &str = "updates";

/// T24a (I25): every Claude Code terminal starts in an explicit permission mode.
pub const TERMINAL_MODE_MODE: &str = "terminal-mode";

/// T22f (I22): attachments in area and bot chats (two launches).
pub const ATTACH_MODE: &str = "chat-attachments";

/// T22e (I20): the pipeline board's States view, zoom and agent popover on the Fonderia with states.
pub const STATES_MODE: &str = "pipeline-states";

/// T22d (I18): reopen where you left off for every view (four launches; the third is killed by its
/// script). `CORTEX_SMOKE_PHASE` (1–4) says which launch this is.
pub const RESUME_MODE: &str = "resume-all";
#[cfg_attr(not(debug_assertions), allow(dead_code))]
pub const ENV_SMOKE_PHASE: &str = "CORTEX_SMOKE_PHASE";

/// T22c (I17): the area icons smoke (two launches).
pub const ICONS_MODE: &str = "area-icons";

/// T22a (I16): the Codex bot smoke; its driver (`engine_smoke.rs`) starts the scheduler itself, on
/// the fake clock of [`SCHEDULE_MODE`] read again from the environment.
pub const CODEX_MODE: &str = "bot-codex";

/// T22b (I19): the Qwen Code bot smoke, the same driver as [`CODEX_MODE`].
pub const QWEN_MODE: &str = "bot-qwen";

/// T31a (I31): the Grok Build bot smoke on the fake Grok, the same driver as [`CODEX_MODE`].
pub const GROK_MODE: &str = "bot-grok";

/// T31c (I31): area chats on Codex, Qwen Code and Grok (the fakes); its driver is
/// `area_agents_smoke.rs`.
pub const AREA_AGENTS_MODE: &str = "area-chat-agents";

/// The engine smokes (T22a, T22b, T31a): their driver is `engine_smoke.rs`.
pub fn is_engine_mode(mode: Option<&str>) -> bool {
    matches!(mode, Some(CODEX_MODE) | Some(QWEN_MODE) | Some(GROK_MODE))
}

/// T23b (I23): the talk-to-Cortex smoke.
pub const CORTEX_MODE: &str = "talk-to-cortex";

/// T23a (I23): the pinned notes smoke (two launches).
pub const PINS_MODE: &str = "pinned-notes";

/// T21d (I15 B3–B6, B9): the MCP, Ask and search usability smoke; the search index starts at launch.
pub const USABILITY_MODE: &str = "mcp-ask-usability";

/// T21c (I15 B1, B2, B7, B8): the shell usability smoke.
pub const SHELL_MODE: &str = "shell-usability";

/// T21b (I15 A): the Knowledge writes smoke; the search index starts at launch.
pub const WRITES_MODE: &str = "knowledge-writes";
/// T21b: two areas, an index build of 25,000 files and two 15 s bursts in a debug build.
pub const WRITES_TIMEOUT: Duration = Duration::from_secs(150);

/// T21a (I15 A): the Knowledge cold-open smoke; it runs the launch work as the app does.
pub const PERF_MODE: &str = "knowledge-perf";

/// T20c (I7): the smoke mode that runs the bot scheduler, on a fake clock.
pub const SCHEDULE_MODE: &str = "bot-schedule";
pub const ENV_FAKE_NOW: &str = "CORTEX_FAKE_NOW";
pub const ENV_FAKE_STEP: &str = "CORTEX_FAKE_STEP";

/// T20c: does this launch start the timers (the bot scheduler)? The app: yes. A smoke run: only in
/// [`SCHEDULE_MODE`], never in the other modes (their runs must not depend on the clock).
pub fn starts_timers(smoke: bool, mode: Option<&str>) -> bool {
    !smoke || mode == Some(SCHEDULE_MODE)
}

/// T20c: the fake clock (`CORTEX_FAKE_NOW`, `CORTEX_FAKE_STEP`), honored **only** in
/// [`SCHEDULE_MODE`] (which exists only in debug builds): ignored by the app and every other mode.
pub fn fake_clock(
    mode: Option<&str>,
    now: Option<&str>,
    step: Option<&str>,
) -> Option<std::sync::Arc<crate::bots::schedule::FakeClock>> {
    if mode != Some(SCHEDULE_MODE) {
        return None;
    }
    crate::bots::schedule::fake_clock_from(now, step)
}

/// [`fake_clock`] from the environment.
pub fn fake_clock_from_env(
    mode: Option<&str>,
) -> Option<std::sync::Arc<crate::bots::schedule::FakeClock>> {
    let now = std::env::var(ENV_FAKE_NOW).ok();
    let step = std::env::var(ENV_FAKE_STEP).ok();
    fake_clock(mode, now.as_deref(), step.as_deref())
}

/// T22a, T22b: the same fake clock for the `bot-codex` and `bot-qwen` smokes only (their scheduled
/// turn), from the environment; [`fake_clock`] stays the `bot-schedule` one.
pub fn engine_fake_clock_from_env(
    mode: Option<&str>,
) -> Option<std::sync::Arc<crate::bots::schedule::FakeClock>> {
    if !is_engine_mode(mode) {
        return None;
    }
    let now = std::env::var(ENV_FAKE_NOW).ok();
    let step = std::env::var(ENV_FAKE_STEP).ok();
    crate::bots::schedule::fake_clock_from(now.as_deref(), step.as_deref())
}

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

#[cfg(test)]
mod tests {
    use super::*;

    /// T20c: the startup path starts the bot timer in the app and in `bot-schedule` only.
    #[test]
    fn no_timer_in_any_other_smoke_mode() {
        assert!(starts_timers(false, None));
        assert!(!starts_timers(true, None));
        for m in MODES {
            assert_eq!(starts_timers(true, Some(m)), m == SCHEDULE_MODE, "{m}");
        }
        assert!(MODES.contains(&SCHEDULE_MODE));
    }

    /// T20c: the fake clock only in `bot-schedule`; a bad start or step gives none.
    #[test]
    fn fake_clock_only_in_the_schedule_mode() {
        let now = Some("2026-12-07T08:58:00Z");
        assert!(fake_clock(None, now, Some("30")).is_none());
        for m in MODES.iter().filter(|m| **m != SCHEDULE_MODE) {
            assert!(fake_clock(Some(m), now, Some("30")).is_none(), "{m}");
        }
        let c = fake_clock(Some(SCHEDULE_MODE), now, Some("30")).expect("clock");
        assert_eq!(c.now().to_rfc3339(), "2026-12-07T08:58:00+00:00");
        c.advance();
        assert_eq!(c.now().to_rfc3339(), "2026-12-07T08:58:30+00:00");
        assert_eq!(
            fake_clock(Some(SCHEDULE_MODE), now, None).map(|c| c.step.num_seconds()),
            Some(60)
        );
        assert!(fake_clock(Some(SCHEDULE_MODE), Some("yesterday"), None).is_none());
        assert!(fake_clock(Some(SCHEDULE_MODE), now, Some("0")).is_none());
        assert!(fake_clock(Some(SCHEDULE_MODE), now, Some("x")).is_none());
        assert!(fake_clock(Some(SCHEDULE_MODE), None, Some("30")).is_none());
    }
}
