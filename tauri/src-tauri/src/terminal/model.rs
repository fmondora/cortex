//! The terminals model, identical on disk to `TerminalSession.swift` and `TerminalStore.StoredFile`:
//! `terminals/<projectID>.json` (without scrollback) and `terminal-settings.json`.

use crate::chat::model::{iso_secs, uuid_str, ChatMode, ChatWorkspace, Date};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

pub const TERMINALS_DIR: &str = "terminals";
pub const TERMINALS_VERSION: i64 = 1;
pub const TERMINAL_SETTINGS_FILE: &str = "terminal-settings.json";
/// T29a: how many earlier Claude session ids a terminal record keeps (`claudeSessionHistory`).
pub const SESSION_HISTORY_MAX: usize = 5;
const SESSION_HISTORY_KEY: &str = "claudeSessionHistory";
/// T36: a terminal's user profile (a Claude settings file or a Codex profile, by name) and its model; new optional
/// keys in the record's `extra`, so its shape does not change (Swift ignores them).
const PROFILE_KEY: &str = "brainProfile";
const MODEL_KEY: &str = "brainModel";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TerminalProgram {
    Shell,
    Claude,
    Codex,
    Grok,
    Qwen,
    Gemini,
}

impl TerminalProgram {
    pub const ALL: [TerminalProgram; 6] = [
        TerminalProgram::Shell,
        TerminalProgram::Claude,
        TerminalProgram::Codex,
        TerminalProgram::Grok,
        TerminalProgram::Qwen,
        TerminalProgram::Gemini,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TerminalProgram::Shell => "Shell",
            TerminalProgram::Claude => "Claude Code",
            TerminalProgram::Codex => "Codex",
            TerminalProgram::Grok => "Grok Build",
            TerminalProgram::Qwen => "Qwen Code",
            TerminalProgram::Gemini => "Gemini",
        }
    }

    pub fn agent_kind(self) -> Option<crate::agents::AgentKind> {
        use crate::agents::AgentKind as K;
        match self {
            TerminalProgram::Shell => None,
            TerminalProgram::Claude => Some(K::Claude),
            TerminalProgram::Codex => Some(K::Codex),
            TerminalProgram::Grok => Some(K::Grok),
            TerminalProgram::Qwen => Some(K::Qwen),
            TerminalProgram::Gemini => Some(K::Gemini),
        }
    }

    /// An agent (not the Shell): takes the write lock and generates Attentions.
    pub fn is_agent(self) -> bool {
        self != TerminalProgram::Shell
    }
}

/// T10a: why an agent terminal no longer has its process (`stopReason`, new key).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StopReason {
    /// Paused: it had been waiting for you too long and was not on screen.
    Idle,
    /// Paused: room was needed under the cap of live agent terminals.
    Limit,
    /// Stopped by you (Back to chat, Stop).
    User,
    /// The agent exited on its own (`/exit`, crash).
    Exited,
    /// T11: it was live when Cortex closed. It comes back «paused · restart», with Reopen; no
    /// process restarts on its own (only with «Reopen the terminals that were live», when the
    /// project opens and under the cap). Shells too.
    Restart,
    /// T29a: Claude could not resume the latest conversation, nor the previous one (both exited at
    /// once with an error). New value: older versions read it as «absent».
    #[serde(rename = "resumeFailed")]
    ResumeFailed,
}

impl StopReason {
    pub fn is_pause(self) -> bool {
        matches!(self, StopReason::Idle | StopReason::Limit)
    }
}

/// How to start Claude: new session with Cortex's id, resume by id or «the latest».
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaudeLaunch {
    New(String),
    Resume(String),
    ContinueLatest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalRecord {
    pub id: String,
    #[serde(rename = "projectID")]
    pub project_id: String,
    pub title: String,
    pub program: TerminalProgram,
    pub workspace: ChatWorkspace,
    /// Claude Code: id generato da Cortex (`--session-id`), minuscolo come in Swift.
    #[serde(rename = "claudeSessionID", skip_serializing_if = "Option::is_none")]
    pub claude_session_id: Option<String>,
    /// The user sent at least one line to Claude: «Reopen» uses `--resume`.
    pub claude_session_used: bool,
    #[serde(with = "iso_secs")]
    pub created_at: Date,
    #[serde(with = "iso_secs")]
    pub last_activity: Date,
    /// T10a: the linked chat (same Claude session). New key, Swift ignores it.
    #[serde(rename = "chatID", skip_serializing_if = "Option::is_none")]
    pub chat_id: Option<String>,
    /// T10a: why the process is gone (pause, you, exit). New key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_reason: Option<StopReason>,
    /// T24a: Claude terminals: the mode Claude is started in (`readOnly`, `plan`, `edit`, as a chat's
    /// `mode`; `--permission-mode default`, `plan`, `acceptEdits`). New optional key: absent = the bound
    /// chat's mode, otherwise Settings › Chat's default. Never `auto` nor `bypassPermissions`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission_mode: Option<ChatMode>,
    /// Review fix (T24a S1): Edit in the area's main folder was confirmed on this terminal's tab (the
    /// same confirmation a chat asks). Without it a writing mode in the main folder starts as Read. New
    /// optional key, written only when true.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub main_folder_write_confirmed: bool,
    /// T24a: keys this version does not know, written back as they were. T29a: also
    /// `claudeSessionHistory` (see [`TerminalRecord::claude_session_history`]), kept here so the
    /// record's shape does not change.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

impl<'de> Deserialize<'de> for TerminalRecord {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Raw {
            #[serde(deserialize_with = "uuid_str::deserialize")]
            id: String,
            #[serde(rename = "projectID", deserialize_with = "uuid_str::deserialize")]
            project_id: String,
            title: String,
            program: TerminalProgram,
            #[serde(default)]
            workspace: Option<ChatWorkspace>,
            #[serde(rename = "claudeSessionID", default)]
            claude_session_id: Option<String>,
            #[serde(default)]
            claude_session_used: Option<bool>,
            #[serde(with = "iso_secs")]
            created_at: Date,
            #[serde(default, with = "iso_secs::opt")]
            last_activity: Option<Date>,
            #[serde(rename = "chatID", default)]
            chat_id: Option<Value>,
            #[serde(default)]
            stop_reason: Option<Value>,
            #[serde(default)]
            permission_mode: Option<Value>,
            #[serde(default)]
            main_folder_write_confirmed: Option<Value>,
            #[serde(flatten)]
            extra: serde_json::Map<String, Value>,
        }
        let r = Raw::deserialize(d)?;
        Ok(TerminalRecord {
            id: r.id,
            project_id: r.project_id,
            title: r.title,
            program: r.program,
            workspace: r.workspace.unwrap_or_default(),
            claude_session_id: r.claude_session_id,
            claude_session_used: r.claude_session_used.unwrap_or(false),
            created_at: r.created_at,
            last_activity: r.last_activity.unwrap_or(r.created_at),
            // Lenient: an unreadable value counts as «absent», the record is read anyway.
            chat_id: r
                .chat_id
                .and_then(|v| v.as_str().map(String::from))
                .filter(|s| crate::chat::model::is_uuid(s))
                .map(|s| s.to_uppercase()),
            stop_reason: r.stop_reason.and_then(|v| serde_json::from_value(v).ok()),
            // Lenient as well: an unknown mode (`auto`, a typo) counts as «absent», never passed on.
            permission_mode: r
                .permission_mode
                .and_then(|v| serde_json::from_value(v).ok()),
            // Lenient and strict at once: only a literal `true` counts as a confirmation.
            main_folder_write_confirmed: r.main_folder_write_confirmed == Some(Value::Bool(true)),
            extra: r.extra,
        })
    }
}

impl TerminalRecord {
    pub fn claude_launch(&self) -> ClaudeLaunch {
        match &self.claude_session_id {
            None => ClaudeLaunch::ContinueLatest,
            Some(id) if self.claude_session_used => ClaudeLaunch::Resume(id.clone()),
            Some(id) => ClaudeLaunch::New(id.clone()),
        }
    }

    /// T36: the user profile's name (`None`: a built-in profile). Lenient: only a valid name counts.
    pub fn user_profile(&self) -> Option<String> {
        self.extra
            .get(PROFILE_KEY)
            .and_then(Value::as_str)
            .filter(|n| super::brains::valid_name(n))
            .map(String::from)
    }

    pub fn set_user_profile(&mut self, name: Option<&str>) {
        match name {
            Some(n) => {
                self.extra.insert(PROFILE_KEY.into(), Value::from(n));
            }
            None => {
                self.extra.remove(PROFILE_KEY);
            }
        }
    }

    /// T36: the model chosen for this terminal (`None`: the CLI's default). Lenient: only a listed one counts.
    pub fn model(&self) -> Option<String> {
        self.extra
            .get(MODEL_KEY)
            .and_then(Value::as_str)
            .filter(|m| super::brains::models(self.program).iter().any(|x| x == m))
            .map(String::from)
    }

    pub fn set_model(&mut self, model: Option<&str>) {
        match model {
            Some(m) => {
                self.extra.insert(MODEL_KEY.into(), Value::from(m));
            }
            None => {
                self.extra.remove(MODEL_KEY);
            }
        }
    }

    /// T29a: the earlier Claude session ids of this terminal (`/clear`, `/resume`), newest first, at
    /// most [`SESSION_HISTORY_MAX`]: new optional key `claudeSessionHistory`, written only when not
    /// empty. The first one is the fallback when the latest cannot be resumed; otherwise diagnosis
    /// only, nothing in the UI. Lenient: only UUID strings count, lowercased.
    pub fn claude_session_history(&self) -> Vec<String> {
        self.extra
            .get(SESSION_HISTORY_KEY)
            .and_then(Value::as_array)
            .map(|l| {
                l.iter()
                    .filter_map(Value::as_str)
                    .filter(|s| crate::chat::model::is_uuid(s))
                    .map(str::to_lowercase)
                    .take(SESSION_HISTORY_MAX)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// T29a: writes the history (absent when empty), at most five.
    pub fn set_claude_session_history(&mut self, mut ids: Vec<String>) {
        ids.truncate(SESSION_HISTORY_MAX);
        if ids.is_empty() {
            self.extra.remove(SESSION_HISTORY_KEY);
        } else {
            self.extra.insert(
                SESSION_HISTORY_KEY.into(),
                Value::Array(ids.into_iter().map(Value::String).collect()),
            );
        }
    }

    /// T29a: Claude moved to another conversation with content: it becomes the resume target
    /// (lowercased), the current one goes first in the history (no repeats, at most five).
    /// False if it already was the target (case-insensitively).
    pub fn follow_session(&mut self, session_id: &str) -> bool {
        self.follow_session_keeping(session_id, true)
    }

    /// T29b (L1): like [`Self::follow_session`]; the current id goes into the history only if
    /// `keep_old` (it had content: an empty session may have no transcript to resume).
    pub fn follow_session_keeping(&mut self, session_id: &str, keep_old: bool) -> bool {
        let new = session_id.trim().to_lowercase();
        if self
            .claude_session_id
            .as_deref()
            .is_some_and(|c| c.eq_ignore_ascii_case(&new))
        {
            return false;
        }
        let old = self.claude_session_id.replace(new.clone());
        let mut history = self.claude_session_history();
        history.retain(|h| *h != new);
        if let Some(o) = old.map(|o| o.to_lowercase()) {
            history.retain(|h| *h != o);
            if keep_old {
                history.insert(0, o);
            }
        }
        self.set_claude_session_history(history);
        self.claude_session_used = true;
        true
    }

    /// «Shell», then «Shell 2», «Shell 3»…
    pub fn default_title(program: TerminalProgram, existing: &[TerminalRecord]) -> String {
        let n = existing.iter().filter(|r| r.program == program).count();
        if n == 0 {
            program.label().into()
        } else {
            format!("{} {}", program.label(), n + 1)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalsFile {
    pub version: i64,
    #[serde(rename = "projectID", deserialize_with = "uuid_str::deserialize")]
    pub project_id: String,
    pub terminals: Vec<TerminalRecord>,
}

/// Terminal settings (Settings › Terminal), in `terminal-settings.json`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalSettings {
    pub font_name: String,
    #[serde(serialize_with = "swift_double")]
    pub font_size: f64,
    pub scrollback: i64,
    pub option_as_meta: bool,
    /// Empty = `$SHELL` (fallback /bin/zsh).
    pub shell_path: String,
    pub default_program: TerminalProgram,
    /// T10a: minutes of waiting after which an agent terminal not on screen is paused (0 = never).
    /// Tauri-only key: if the Swift app rewrites the file it loses it and the default comes back.
    /// Written only if different from the default (Swift's file stays identical).
    #[serde(skip_serializing_if = "is_default_idle")]
    pub agent_idle_minutes: u32,
    /// T10a: cap of live agent terminals in the whole app. Tauri-only key, written only if
    /// different from the default.
    #[serde(skip_serializing_if = "is_default_max")]
    pub max_live_agents: u32,
    /// T10b: terminal colours, «from the theme» (default) or «classic» (xterm). Tauri-only key,
    /// written only if different from the default.
    #[serde(skip_serializing_if = "TerminalColors::is_default")]
    pub colors: TerminalColors,
    /// T10b: Claude terminals receive `"theme": "light-ansi" | "dark-ansi"` (on by default).
    #[serde(skip_serializing_if = "is_true")]
    pub claude_theme_colors: bool,
    /// T10b: shell integration (OSC 133) and marks on your lines (on by default).
    #[serde(skip_serializing_if = "is_true")]
    pub shell_marks: bool,
    /// T11: when a project opens, whatever was live when Cortex closed restarts (off by default).
    /// Tauri-only key, written only if on.
    #[serde(skip_serializing_if = "is_false")]
    pub reopen_live_terminals: bool,
}

/// T10b: where the terminal's 16 ANSI colours come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TerminalColors {
    #[default]
    Theme,
    Classic,
}

impl TerminalColors {
    fn is_default(&self) -> bool {
        *self == TerminalColors::Theme
    }
}

fn is_true(v: &bool) -> bool {
    *v
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_default_idle(v: &u32) -> bool {
    *v == DEFAULT_AGENT_IDLE_MINUTES
}

fn is_default_max(v: &u32) -> bool {
    *v == DEFAULT_MAX_LIVE_AGENTS
}

/// `Double` as `JSONEncoder` writes it: `13`, not `13.0`.
fn swift_double<S: Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        s.serialize_i64(*v as i64)
    } else {
        s.serialize_f64(*v)
    }
}

pub const SYSTEM_FONT: &str = "SF Mono";
pub const DEFAULT_FONT_SIZE: f64 = 13.0;
pub const FONT_SIZE_RANGE: (f64, f64) = (8.0, 36.0);
pub const SCROLLBACK_RANGE: (i64, i64) = (1_000, 100_000);
/// T10a: pause for inactivity, *default, editable*: 30 minutes, from 5 to 240 (0 = never).
pub const DEFAULT_AGENT_IDLE_MINUTES: u32 = 30;
pub const AGENT_IDLE_RANGE: (u32, u32) = (5, 240);
/// T10a: cap of live agent terminals, *default, editable*: 6, from 1 to 20.
pub const DEFAULT_MAX_LIVE_AGENTS: u32 = 6;
pub const MAX_LIVE_AGENTS_RANGE: (u32, u32) = (1, 20);

impl Default for TerminalSettings {
    fn default() -> Self {
        TerminalSettings {
            font_name: SYSTEM_FONT.into(),
            font_size: DEFAULT_FONT_SIZE,
            scrollback: 10_000,
            option_as_meta: false,
            shell_path: String::new(),
            default_program: TerminalProgram::Shell,
            agent_idle_minutes: DEFAULT_AGENT_IDLE_MINUTES,
            max_live_agents: DEFAULT_MAX_LIVE_AGENTS,
            colors: TerminalColors::Theme,
            claude_theme_colors: true,
            shell_marks: true,
            reopen_live_terminals: false,
        }
    }
}

/// Missing keys, of the wrong type or out of range = defaults (like Swift's `init(from:)`).
impl<'de> Deserialize<'de> for TerminalSettings {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        let Some(o) = v.as_object() else {
            return Err(serde::de::Error::custom("invalid settings"));
        };
        let f = TerminalSettings::default();
        Ok(TerminalSettings {
            font_name: o
                .get("fontName")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or(f.font_name),
            font_size: o
                .get("fontSize")
                .and_then(Value::as_f64)
                .unwrap_or(f.font_size),
            scrollback: o
                .get("scrollback")
                .and_then(Value::as_i64)
                .unwrap_or(f.scrollback),
            option_as_meta: o
                .get("optionAsMeta")
                .and_then(Value::as_bool)
                .unwrap_or(f.option_as_meta),
            shell_path: o
                .get("shellPath")
                .and_then(Value::as_str)
                .map(String::from)
                .unwrap_or(f.shell_path),
            default_program: o
                .get("defaultProgram")
                .and_then(|p| serde_json::from_value(p.clone()).ok())
                .unwrap_or(f.default_program),
            agent_idle_minutes: o
                .get("agentIdleMinutes")
                .and_then(Value::as_u64)
                .map(|v| v.min(u32::MAX as u64) as u32)
                .unwrap_or(f.agent_idle_minutes),
            max_live_agents: o
                .get("maxLiveAgents")
                .and_then(Value::as_u64)
                .map(|v| v.min(u32::MAX as u64) as u32)
                .unwrap_or(f.max_live_agents),
            colors: o
                .get("colors")
                .and_then(|p| serde_json::from_value(p.clone()).ok())
                .unwrap_or(f.colors),
            claude_theme_colors: o
                .get("claudeThemeColors")
                .and_then(Value::as_bool)
                .unwrap_or(f.claude_theme_colors),
            shell_marks: o
                .get("shellMarks")
                .and_then(Value::as_bool)
                .unwrap_or(f.shell_marks),
            reopen_live_terminals: o
                .get("reopenLiveTerminals")
                .and_then(Value::as_bool)
                .unwrap_or(f.reopen_live_terminals),
        }
        .normalized())
    }
}

impl TerminalSettings {
    pub fn normalized(mut self) -> Self {
        self.font_size = self
            .font_size
            .round()
            .clamp(FONT_SIZE_RANGE.0, FONT_SIZE_RANGE.1);
        self.scrollback = self
            .scrollback
            .clamp(SCROLLBACK_RANGE.0, SCROLLBACK_RANGE.1);
        if self.agent_idle_minutes != 0 {
            self.agent_idle_minutes = self
                .agent_idle_minutes
                .clamp(AGENT_IDLE_RANGE.0, AGENT_IDLE_RANGE.1);
        }
        self.max_live_agents = self
            .max_live_agents
            .clamp(MAX_LIVE_AGENTS_RANGE.0, MAX_LIVE_AGENTS_RANGE.1);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titoli_numerati() {
        assert_eq!(
            TerminalRecord::default_title(TerminalProgram::Shell, &[]),
            "Shell"
        );
        let one: TerminalRecord = serde_json::from_str(
            r#"{"id":"3F2504E0-4F89-11D3-9A0C-0305E82C3301","projectID":"3F2504E0-4F89-11D3-9A0C-0305E82C3302","title":"T","program":"shell","createdAt":"2026-11-30T10:00:00Z"}"#,
        )
        .unwrap();
        assert_eq!(one.workspace, ChatWorkspace::default());
        assert!(!one.claude_session_used);
        assert_eq!(one.last_activity, one.created_at);
        assert_eq!(
            TerminalRecord::default_title(TerminalProgram::Shell, std::slice::from_ref(&one)),
            "Shell 2"
        );
        assert_eq!(
            TerminalRecord::default_title(TerminalProgram::Claude, &[one]),
            "Claude Code"
        );
    }

    #[test]
    fn claude_start_from_the_record() {
        let mut r: TerminalRecord = serde_json::from_str(
            r#"{"id":"3F2504E0-4F89-11D3-9A0C-0305E82C3301","projectID":"3F2504E0-4F89-11D3-9A0C-0305E82C3302","title":"C","program":"claude","claudeSessionID":"id-1","createdAt":"2026-11-30T10:00:00Z"}"#,
        )
        .unwrap();
        assert_eq!(r.claude_launch(), ClaudeLaunch::New("id-1".into()));
        r.claude_session_used = true;
        assert_eq!(r.claude_launch(), ClaudeLaunch::Resume("id-1".into()));
        r.claude_session_id = None;
        assert_eq!(r.claude_launch(), ClaudeLaunch::ContinueLatest);
    }

    const REC: &str = r#"{"id":"3F2504E0-4F89-11D3-9A0C-0305E82C3301","projectID":"3F2504E0-4F89-11D3-9A0C-0305E82C3302","title":"C","program":"claude","workspace":{},"claudeSessionID":"aaaaaaaa-0000-4000-8000-00000000000a","claudeSessionUsed":true,"createdAt":"2026-11-30T10:00:00Z","lastActivity":"2026-11-30T10:00:00Z","futureKey":{"x":1}}"#;

    /// T29a: a record without the history reads unchanged and is written back unchanged.
    #[test]
    fn a_record_without_history_reads_and_writes_back_unchanged() {
        let r: TerminalRecord = serde_json::from_str(REC).unwrap();
        assert!(r.claude_session_history().is_empty());
        let back = serde_json::to_value(&r).unwrap();
        assert_eq!(back, serde_json::from_str::<Value>(REC).unwrap());
        assert!(back.get("claudeSessionHistory").is_none());
    }

    #[test]
    fn the_history_round_trips_keeps_unknown_keys_and_never_exceeds_five() {
        let mut r: TerminalRecord = serde_json::from_str(REC).unwrap();
        let ids: Vec<String> = (1..=7)
            .map(|i| format!("{i:08x}-0000-4000-8000-000000000000"))
            .collect();
        for id in &ids {
            assert!(r.follow_session(&id.to_uppercase()));
        }
        assert_eq!(r.claude_session_id.as_deref(), Some(ids[6].as_str()));
        assert_eq!(r.claude_session_history().len(), SESSION_HISTORY_MAX);
        assert_eq!(r.claude_session_history()[0], ids[5]);
        // A case-only difference is not a change.
        assert!(!r.follow_session(&ids[6].to_uppercase()));
        // Back to one in the history: no repeats.
        assert!(r.follow_session(&ids[4]));
        assert_eq!(r.claude_session_history()[0], ids[6]);
        assert_eq!(
            r.claude_session_history()
                .iter()
                .filter(|h| **h == ids[4])
                .count(),
            0
        );
        let text = serde_json::to_string(&r).unwrap();
        let again: TerminalRecord = serde_json::from_str(&text).unwrap();
        assert_eq!(again, r);
        assert!(text.contains("\"futureKey\":{\"x\":1}"), "{text}");
        // Lenient read: not a list, or not UUIDs, or too many → only the good ones, at most five.
        let odd = REC.replace(
            "\"futureKey\"",
            "\"claudeSessionHistory\":[\"abc\",7,\"BBBBBBBB-0000-4000-8000-00000000000B\",\"1\",\"2\"],\"futureKey\"",
        );
        let r: TerminalRecord = serde_json::from_str(&odd).unwrap();
        assert_eq!(
            r.claude_session_history(),
            ["bbbbbbbb-0000-4000-8000-00000000000b"]
        );
        let odd = REC.replace(
            "\"futureKey\"",
            "\"claudeSessionHistory\":\"x\",\"futureKey\"",
        );
        let r: TerminalRecord = serde_json::from_str(&odd).unwrap();
        assert!(r.claude_session_history().is_empty());
        let many: Vec<String> = ids.iter().map(|i| format!("\"{i}\"")).collect();
        let odd = REC.replace(
            "\"futureKey\"",
            &format!(
                "\"claudeSessionHistory\":[{}],\"futureKey\"",
                many.join(",")
            ),
        );
        let r: TerminalRecord = serde_json::from_str(&odd).unwrap();
        assert_eq!(r.claude_session_history().len(), SESSION_HISTORY_MAX);
    }

    #[test]
    fn settings_with_defaults_and_in_range() {
        let s: TerminalSettings = serde_json::from_str(
            r#"{"fontSize": 200, "scrollback": 5, "defaultProgram": "sconosciuto"}"#,
        )
        .unwrap();
        assert_eq!(s.font_size, 36.0);
        assert_eq!(s.scrollback, 1_000);
        assert_eq!(s.default_program, TerminalProgram::Shell);
        assert_eq!(s.font_name, SYSTEM_FONT);
        assert!(!s.option_as_meta);
        let j = serde_json::to_string(&TerminalSettings::default()).unwrap();
        assert!(j.contains("\"fontSize\":13,"), "{j}");
    }
}
