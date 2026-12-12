//! The chat model, identical on disk to `Cortex/Models/Conversation.swift`.
//!
//! The keys are Swift's (also `projectID`, `claudeSessionID`, `sessionID`, `toolUseID`,
//! `knownMCPServers`): the frontend receives the same objects. Dates: in the chat file as `.iso8601`
//! (to the second, truncated), in the index to the millisecond (`indexEncoder`). Upper-case UUIDs as
//! Swift writes them; lower-case ones are accepted when reading. The reading tolerances are those of
//! Swift's `init(from:)`: unknown mode → `readOnly`, unreadable permissions → safe, unreadable
//! `lastRun` → absent, unknown error kind → `generic`.

use super::permissions::ChatPermissions;
use chrono::{DateTime, SecondsFormat, TimeZone, Utc};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub type Date = DateTime<Utc>;

/// Now, to the millisecond (as the index keeps it).
pub fn now() -> Date {
    let ms = Utc::now().timestamp_millis();
    Utc.timestamp_millis_opt(ms)
        .single()
        .unwrap_or_else(Utc::now)
}

/// A new UUID, upper-case like `UUID().uuidString`.
pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string().to_uppercase()
}

pub fn is_uuid(s: &str) -> bool {
    crate::projects::is_uuid(s)
}

/// Dates like `JSONEncoder.dateEncodingStrategy = .iso8601`: to the second, truncated, `Z`.
pub mod iso_secs {
    use super::*;

    pub fn format(d: &Date) -> String {
        d.to_rfc3339_opts(SecondsFormat::Secs, true)
    }

    /// Like the default `ISO8601DateFormatter`: no fractions of a second.
    pub fn parse(s: &str) -> Option<Date> {
        if s.contains('.') {
            return None;
        }
        DateTime::parse_from_rfc3339(s)
            .ok()
            .map(|d| d.with_timezone(&Utc))
    }

    pub fn serialize<S: Serializer>(d: &Date, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format(d))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Date, D::Error> {
        let s = String::deserialize(d)?;
        parse(&s).ok_or_else(|| serde::de::Error::custom(format!("date not ISO 8601: {s}")))
    }

    pub mod opt {
        use super::*;
        pub fn serialize<S: Serializer>(d: &Option<Date>, s: S) -> Result<S::Ok, S::Error> {
            match d {
                Some(d) => s.serialize_str(&format(d)),
                None => s.serialize_none(),
            }
        }
        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Date>, D::Error> {
            match Option::<String>::deserialize(d)? {
                Some(s) => parse(&s)
                    .map(Some)
                    .ok_or_else(|| serde::de::Error::custom(format!("date not ISO 8601: {s}"))),
                None => Ok(None),
            }
        }
    }
}

/// Index dates: to the millisecond (`.withFractionalSeconds`); to the second is accepted when reading.
pub mod iso_ms {
    use super::*;

    pub fn format(d: &Date) -> String {
        d.to_rfc3339_opts(SecondsFormat::Millis, true)
    }

    pub fn parse(s: &str) -> Option<Date> {
        DateTime::parse_from_rfc3339(s)
            .ok()
            .map(|d| d.with_timezone(&Utc))
    }

    pub fn serialize<S: Serializer>(d: &Date, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format(d))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Date, D::Error> {
        let s = String::deserialize(d)?;
        parse(&s).ok_or_else(|| serde::de::Error::custom(format!("date not ISO 8601: {s}")))
    }
}

/// UUIDs like `JSONDecoder`: upper or lower case when reading, upper-case in memory and on disk.
pub mod uuid_str {
    use super::*;
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
        let s = String::deserialize(d)?;
        if is_uuid(&s) {
            Ok(s.to_uppercase())
        } else {
            Err(serde::de::Error::custom(format!("invalid UUID: {s}")))
        }
    }
    pub mod opt {
        use super::*;
        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
            match Option::<String>::deserialize(d)? {
                Some(s) if is_uuid(&s) => Ok(Some(s.to_uppercase())),
                Some(s) => Err(serde::de::Error::custom(format!("invalid UUID: {s}"))),
                None => Ok(None),
            }
        }
    }
}

/// `(try? decodeIfPresent(...)) ?? default`: an unreadable value becomes the default one.
pub fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(
    d: D,
) -> Result<T, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(T::deserialize(v).unwrap_or_default())
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// Chat mode: which tools Claude has (never `bypassPermissions`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ChatMode {
    #[default]
    ReadOnly,
    Plan,
    Edit,
    /// T33: the same tools as a `claude` typed in a terminal: no tool flags and no forced
    /// `--permission-mode` (the user's own settings decide). Set only by the user in the UI, never
    /// the default, never a bot chat's. On disk `"full"`: older readers (Swift's `try?`, Rust's
    /// `lenient`) read an unknown mode as Read.
    Full,
}

impl ChatMode {
    /// The `--permission-mode` Cortex passes (`None`: Full, the user's settings decide).
    pub fn permission_mode(self) -> Option<&'static str> {
        match self {
            ChatMode::ReadOnly => Some("default"),
            ChatMode::Plan => Some("plan"),
            ChatMode::Edit => Some("acceptEdits"),
            ChatMode::Full => None,
        }
    }

    /// Writes in the folder (takes the lock, needs the main-folder confirmation): Edit and Full.
    pub fn writes(self) -> bool {
        matches!(self, ChatMode::Edit | ChatMode::Full)
    }

    pub fn short_label(self) -> &'static str {
        match self {
            ChatMode::ReadOnly => "Read",
            ChatMode::Plan => "Plan",
            ChatMode::Edit => "Edit",
            ChatMode::Full => "Full",
        }
    }

    /// `--tools` of the mode (Full: none, the flag is not passed).
    pub fn tools(self) -> Vec<&'static str> {
        match self {
            ChatMode::ReadOnly | ChatMode::Plan => vec!["Read", "Glob", "Grep"],
            ChatMode::Edit => vec!["Read", "Glob", "Grep", "Edit", "Write"],
            ChatMode::Full => vec![],
        }
    }

    /// `--disallowedTools` of the mode (Full: none, the flag is not passed).
    pub fn disallowed_tools(self) -> Vec<&'static str> {
        match self {
            ChatMode::ReadOnly | ChatMode::Plan => {
                vec!["Edit", "Write", "MultiEdit", "NotebookEdit", "Bash"]
            }
            ChatMode::Edit => vec!["MultiEdit", "NotebookEdit", "Bash"],
            ChatMode::Full => vec![],
        }
    }
}

/// T18d: what kind of chat it is. Absent on disk = an ordinary area chat (every chat before T18d, and
/// the Swift app's). `ask`: a Knowledge › Ask chat, whose agent gets only `cortex_search` and
/// `cortex_read` on its area. New optional key: Swift ignores it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChatKind {
    Ask,
}

/// T33b: who set the chat's mode, when it was a bot (`modeSetBy`, new optional key: Swift and older
/// Cortex ignore it). Kept only while the mode is Full; the user's own choice clears it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ModeSetBy {
    #[serde(rename = "botID")]
    pub bot_id: String,
    pub name: String,
}

/// A present but unreadable `modeSetBy` reads as an unknown bot (never a bot that holds Full), so a
/// damaged key lowers the chat at its next turn instead of turning a bot's Full into the user's.
fn lenient_set_by<'de, D: Deserializer<'de>>(d: D) -> Result<Option<ModeSetBy>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(Some(serde_json::from_value(v).unwrap_or(ModeSetBy {
        bot_id: String::new(),
        name: "an unknown bot".into(),
    })))
}

/// An unknown kind (a later version's) reads as an ordinary chat.
fn lenient_kind<'de, D: Deserializer<'de>>(d: D) -> Result<Option<ChatKind>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).ok())
}

/// Where the chat works: the project folder (`sessionID` absent) or a Session's worktree.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct ChatWorkspace {
    #[serde(
        rename = "sessionID",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "uuid_str::opt::deserialize"
    )]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

impl ChatWorkspace {
    pub fn is_main(&self) -> bool {
        self.session_id.is_none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    User,
    Assistant,
    System,
    Tool,
}

impl Role {
    pub fn label(self) -> &'static str {
        match self {
            Role::User => "Tu",
            Role::Assistant => "Claude",
            Role::System => "Sistema",
            Role::Tool => "Strumento",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MessageStatus {
    Streaming,
    Complete,
    Interrupted,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DenialKind {
    Denied,
    Unavailable,
}

/// A tool used by Claude.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tool {
    pub id: String,
    pub name: String,
    pub summary: String,
    #[serde(rename = "isError", default, skip_serializing_if = "Option::is_none")]
    pub is_error: Option<bool>,
    #[serde(
        rename = "resultPreview",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub result_preview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub denial: Option<DenialKind>,
}

/// A turn's error kind. `malformedOutput` and `network` are Tauri's: Swift reads them as `generic`
/// (unknown kind), the message stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum FailureKind {
    #[default]
    Generic,
    ClaudeNotFound,
    NotAuthenticated,
    RateLimited,
    SessionNotFound,
    Launch,
    ExitCode,
    Signal,
    StderrOnly,
    WorkspaceMissing,
    SessionInUse,
    MalformedOutput,
    Network,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    #[serde(default, deserialize_with = "lenient")]
    pub lines: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub kind: FailureKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatPermissionDenial {
    #[serde(rename = "toolName")]
    pub tool_name: String,
    #[serde(rename = "toolUseID")]
    pub tool_use_id: String,
    /// Bash: the command; Write/Edit: the path; MCP: the full name.
    pub detail: String,
    pub kind: DenialKind,
}

impl ChatPermissionDenial {
    pub fn id(&self) -> String {
        if self.tool_use_id.is_empty() {
            format!("{}|{}", self.tool_name, self.detail)
        } else {
            self.tool_use_id.clone()
        }
    }

    pub fn is_file_edit(&self) -> bool {
        matches!(
            self.tool_name.as_str(),
            "Write" | "Edit" | "MultiEdit" | "NotebookEdit"
        )
    }

    /// «Bash (./bin/x.sh gmail)», «mcp__fx__ping», «Write (b.txt)».
    pub fn title(&self) -> String {
        if self.tool_name.starts_with("mcp__")
            || self.detail.is_empty()
            || self.detail == self.tool_name
        {
            return self.tool_name.clone();
        }
        let shown = if self.is_file_edit() {
            super::stream::abbreviated(&self.detail)
        } else {
            self.detail.clone()
        };
        format!(
            "{} ({})",
            self.tool_name,
            super::stream::truncate(&super::stream::one_line(&shown), 80)
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoticeState {
    Pending,
    Allowed,
    Dismissed,
    Resent,
}

/// Box of the permissions denied in the turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionNotice {
    pub denials: Vec<ChatPermissionDenial>,
    pub state: NoticeState,
    pub added: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    #[serde(deserialize_with = "uuid_str::deserialize")]
    pub id: String,
    pub role: Role,
    pub text: String,
    #[serde(with = "iso_secs")]
    pub date: Date,
    pub status: MessageStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<Tool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
    #[serde(
        rename = "permissionNotice",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub permission_notice: Option<PermissionNotice>,
    /// T10a: `terminal` for turns coming from a stretch in the terminal (hooks). Swift ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    /// T22f: files attached to a user message (copied into the chat's attachments folder; paths
    /// relative to the data folder). New optional key: Swift ignores it, older files read without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<super::attachments::Attachment>>,
    /// T31c: who answered (`codex`, `qwen`, `grok`) when an area chat's agent is not Claude Code;
    /// absent for Claude and for user messages. New optional key: Swift ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

impl Message {
    pub fn new(role: Role, text: impl Into<String>, status: MessageStatus) -> Self {
        Message {
            id: new_id(),
            role,
            text: text.into(),
            date: now(),
            status,
            tool: None,
            failure: None,
            permission_notice: None,
            via: None,
            attachments: None,
            agent: None,
        }
    }

    pub fn system(text: impl Into<String>) -> Self {
        Message::new(Role::System, text, MessageStatus::Complete)
    }

    /// One-line preview for the list.
    pub fn preview_text(&self) -> String {
        if let Some(t) = &self.tool {
            return format!("{} · {}", t.name, t.summary);
        }
        // T22f: a message with only attachments shows their names.
        if self.text.trim().is_empty() {
            if let Some(a) = self.attachments.as_ref().filter(|a| !a.is_empty()) {
                return a
                    .iter()
                    .map(|a| a.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
            }
        }
        self.text.lines().next().unwrap_or("").to_string()
    }
}

/// A turn's diagnostics: never environment variables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatRunDiagnostics {
    pub arguments: Vec<String>,
    #[serde(rename = "workingDirectory")]
    pub working_directory: String,
    #[serde(rename = "startedAt", with = "iso_secs")]
    pub started_at: Date,
    #[serde(
        rename = "endedAt",
        default,
        skip_serializing_if = "Option::is_none",
        with = "iso_secs::opt"
    )]
    pub ended_at: Option<Date>,
    #[serde(rename = "exitCode", default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signal: Option<i32>,
    pub stopped: bool,
    pub killed: bool,
    #[serde(rename = "stderrTail")]
    pub stderr_tail: Vec<String>,
    #[serde(
        rename = "lockHolder",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub lock_holder: Option<String>,
    #[serde(rename = "unrecognizedLines")]
    pub unrecognized_lines: i64,
}

fn lenient_run<'de, D: Deserializer<'de>>(d: D) -> Result<Option<ChatRunDiagnostics>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(ChatRunDiagnostics::deserialize(v).ok())
}

/// T10a: a stretch of the chat spent in the terminal (`terminalSpans`). The `Message` format does not
/// change: the placeholder in the chat is drawn from here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalSpan {
    #[serde(rename = "terminalID", deserialize_with = "uuid_str::deserialize")]
    pub terminal_id: String,
    #[serde(rename = "startedAt", with = "iso_secs")]
    pub started_at: Date,
    #[serde(
        rename = "endedAt",
        default,
        skip_serializing_if = "Option::is_none",
        with = "iso_secs::opt"
    )]
    pub ended_at: Option<Date>,
}

fn lenient_spans<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<TerminalSpan>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(match v {
        serde_json::Value::Array(items) => items
            .into_iter()
            .filter_map(|i| TerminalSpan::deserialize(i).ok())
            .collect(),
        _ => vec![],
    })
}

/// Project chat, persisted in `conversations/<projectID>/<id>.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conversation {
    #[serde(deserialize_with = "uuid_str::deserialize")]
    pub id: String,
    #[serde(rename = "projectID", deserialize_with = "uuid_str::deserialize")]
    pub project_id: String,
    pub title: String,
    #[serde(
        rename = "claudeSessionID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub claude_session_id: Option<String>,
    #[serde(rename = "sessionStarted", default)]
    pub session_started: bool,
    #[serde(rename = "createdAt", with = "iso_secs")]
    pub created_at: Date,
    /// If missing it is `createdAt` (see `fix_defaults`).
    #[serde(
        rename = "updatedAt",
        default,
        serialize_with = "ser_updated",
        deserialize_with = "iso_secs::opt::deserialize"
    )]
    pub updated_at: Option<Date>,
    #[serde(default, deserialize_with = "lenient")]
    pub mode: ChatMode,
    #[serde(default)]
    pub workspace: ChatWorkspace,
    #[serde(default, deserialize_with = "lenient")]
    pub permissions: ChatPermissions,
    #[serde(rename = "knownMCPServers", default, deserialize_with = "lenient")]
    pub known_mcp_servers: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(
        rename = "lastTurnDirectory",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub last_turn_directory: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub archived: bool,
    #[serde(
        rename = "resumeSummaryPending",
        default,
        skip_serializing_if = "is_false"
    )]
    pub resume_summary_pending: bool,
    #[serde(rename = "workspaceLost", default, skip_serializing_if = "is_false")]
    pub workspace_lost: bool,
    #[serde(
        rename = "lastRun",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_run"
    )]
    pub last_run: Option<ChatRunDiagnostics>,
    #[serde(rename = "turnActive", default, skip_serializing_if = "is_false")]
    pub turn_active: bool,
    /// T10a: the stretches in the terminal. New key: Swift ignores it (and drops it when rewriting).
    #[serde(
        rename = "terminalSpans",
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "lenient_spans"
    )]
    pub terminal_spans: Vec<TerminalSpan>,
    /// T18d: `ask` for a Knowledge › Ask chat; absent for an ordinary chat.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_kind"
    )]
    pub kind: Option<ChatKind>,
    /// T33b: the bot that set Full (absent: the user's choice, or not Full).
    #[serde(
        rename = "modeSetBy",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_set_by"
    )]
    pub mode_set_by: Option<ModeSetBy>,
    /// T31c: the chat's agent for life (`codex`, `qwen`, `grok`); absent = Claude Code, and `claude`
    /// reads as absent, so a Claude chat never writes the key. Swift ignores it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_agent"
    )]
    pub agent: Option<String>,
    #[serde(default)]
    pub messages: Vec<Message>,
}

/// T31c: `agent` as read: lower-case, trimmed; `claude`, blank or not a string = absent.
fn lenient_agent<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_str()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty() && s != "claude"))
}

fn ser_updated<S: Serializer>(d: &Option<Date>, s: S) -> Result<S::Ok, S::Error> {
    match d {
        Some(d) => iso_secs::serialize(d, s),
        None => s.serialize_none(),
    }
}

pub const DEFAULT_TITLE: &str = "Nuova conversazione";
pub const TITLE_LENGTH: usize = 50;
pub const PREVIEW_LENGTH: usize = 120;

/// State of the last turn (in the index).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ChatTurnState {
    #[default]
    None,
    Running,
    Complete,
    Interrupted,
    Error,
}

impl Conversation {
    pub fn new(
        project_id: &str,
        mode: ChatMode,
        workspace: ChatWorkspace,
        permissions: ChatPermissions,
    ) -> Self {
        let created = now();
        Conversation {
            id: new_id(),
            project_id: project_id.to_uppercase(),
            title: DEFAULT_TITLE.into(),
            claude_session_id: None,
            session_started: false,
            created_at: created,
            updated_at: Some(created),
            mode,
            workspace,
            permissions,
            known_mcp_servers: vec![],
            model: None,
            last_turn_directory: None,
            archived: false,
            resume_summary_pending: false,
            workspace_lost: false,
            last_run: None,
            turn_active: false,
            terminal_spans: vec![],
            kind: None,
            mode_set_by: None,
            agent: None,
            messages: vec![],
        }
    }

    /// T18d: a Knowledge › Ask chat.
    pub fn is_ask(&self) -> bool {
        self.kind == Some(ChatKind::Ask)
    }

    /// The open stretch in the terminal, if any.
    pub fn open_span(&self) -> Option<&TerminalSpan> {
        self.terminal_spans
            .iter()
            .rev()
            .find(|s| s.ended_at.is_none())
    }

    /// After reading: missing `updatedAt` = `createdAt` (like Swift).
    pub fn fix_defaults(&mut self) {
        if self.updated_at.is_none() {
            self.updated_at = Some(self.created_at);
        }
    }

    pub fn updated(&self) -> Date {
        self.updated_at.unwrap_or(self.created_at)
    }

    pub fn touch(&mut self) {
        self.updated_at = Some(now());
    }

    pub fn last_turn_state(&self) -> ChatTurnState {
        if self.turn_active {
            return ChatTurnState::Running;
        }
        let Some(last_user) = self.messages.iter().rposition(|m| m.role == Role::User) else {
            return ChatTurnState::None;
        };
        let after = &self.messages[last_user + 1..];
        if after.iter().any(|m| m.status == MessageStatus::Streaming) {
            return ChatTurnState::Running;
        }
        if after.iter().any(|m| m.failure.is_some()) {
            return ChatTurnState::Error;
        }
        if after.is_empty() || after.iter().any(|m| m.status == MessageStatus::Interrupted) {
            return ChatTurnState::Interrupted;
        }
        ChatTurnState::Complete
    }

    pub fn summary(&self) -> ChatSummary {
        ChatSummary {
            id: self.id.clone(),
            title: self.title.clone(),
            workspace: self.workspace.clone(),
            mode: self.mode,
            created_at: self.created_at,
            updated_at: self.updated(),
            archived: self.archived,
            last_turn: self.last_turn_state(),
            preview: self
                .messages
                .last()
                .map(|m| ChatSummary::preview(m.role, &m.preview_text())),
            permissions: self.permissions.clone(),
            known_mcp_servers: self.known_mcp_servers.clone(),
            live_terminal_id: None,
            kind: self.kind,
            agent: self.agent.clone(),
        }
    }

    pub fn last_user_message(&self) -> Option<&Message> {
        self.messages.iter().rev().find(|m| m.role == Role::User)
    }

    /// The last user message meant for the chat's agent: an `@cortex` message (`via: "cortex"`) is
    /// Cortex's and never goes to the agent's session (T23 §3.1).
    pub fn last_agent_message(&self) -> Option<&Message> {
        self.messages
            .iter()
            .rev()
            .find(|m| m.role == Role::User && m.via.as_deref() != Some(crate::cortex_agent::VIA))
    }

    /// Title from the first characters of the first message, on one line.
    pub fn title_from(text: &str) -> String {
        let line = text
            .lines()
            .map(|l| l.trim_matches(|c: char| c == ' ' || c == '\t'))
            .find(|l| !l.is_empty())
            .unwrap_or("");
        if line.is_empty() {
            return DEFAULT_TITLE.into();
        }
        if line.chars().count() > TITLE_LENGTH {
            let head: String = line.chars().take(TITLE_LENGTH - 1).collect();
            format!("{}…", head.trim_matches(|c: char| c == ' ' || c == '\t'))
        } else {
            line.to_string()
        }
    }
}

/// A row of `conversations/<projectID>/index.json`: what the list needs, without the history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatSummary {
    #[serde(deserialize_with = "uuid_str::deserialize")]
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub workspace: ChatWorkspace,
    #[serde(default, deserialize_with = "lenient")]
    pub mode: ChatMode,
    #[serde(rename = "createdAt", with = "iso_ms")]
    pub created_at: Date,
    #[serde(rename = "updatedAt", with = "iso_ms")]
    pub updated_at: Date,
    #[serde(default)]
    pub archived: bool,
    #[serde(rename = "lastTurn", default, deserialize_with = "lenient")]
    pub last_turn: ChatTurnState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub permissions: ChatPermissions,
    #[serde(rename = "knownMCPServers", default, deserialize_with = "lenient")]
    pub known_mcp_servers: Vec<String>,
    /// T10a: the live terminal on this chat's session (IPC only: never in the index on disk).
    #[serde(
        rename = "liveTerminalId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub live_terminal_id: Option<String>,
    /// T18d: `ask` for a Knowledge › Ask chat (new optional key of the index).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_kind"
    )]
    pub kind: Option<ChatKind>,
    /// T31c: the chat's agent when it is not Claude Code (new optional key of the index).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

impl ChatSummary {
    pub fn preview(role: Role, text: &str) -> String {
        let line = format!("{}: {}", role.label(), text);
        if line.chars().count() > PREVIEW_LENGTH {
            let head: String = line.chars().take(PREVIEW_LENGTH - 1).collect();
            format!("{head}…")
        } else {
            line
        }
    }
}

/// Reading a `ChatSummary` with an optional `updatedAt` (Swift: `?? createdAt`).
pub fn decode_summaries(chats: Vec<serde_json::Value>) -> Result<Vec<ChatSummary>, String> {
    chats
        .into_iter()
        .map(|mut v| {
            if let Some(obj) = v.as_object_mut() {
                if !obj.contains_key("updatedAt") {
                    if let Some(c) = obj.get("createdAt").cloned() {
                        obj.insert("updatedAt".into(), c);
                    }
                }
            }
            ChatSummary::deserialize(v).map_err(|e| e.to_string())
        })
        .collect()
}
