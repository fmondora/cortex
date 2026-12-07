//! Parser of `claude -p --output-format stream-json --verbose --include-partial-messages` (port of
//! `Cortex/Services/ClaudeStreamParser.swift`): one line → zero or more domain events. Empty lines,
//! non-JSON lines or lines of an unknown type produce no events; unknown types are counted.
//! The classification of end-of-turn errors (`ChatRunEnd.failure`) is here too.

use super::model::{ChatPermissionDenial, DenialKind, Failure, FailureKind};
use serde_json::{Map, Value};

/// Lines from chunks of bytes: a line split between two chunks (even in the middle of a UTF-8
/// character) is put back together, because the split is on `\n` bytes and only whole lines are decoded.
#[derive(Default)]
pub struct LineBuffer {
    pending: Vec<u8>,
}

impl LineBuffer {
    pub fn append(&mut self, data: &[u8]) -> Vec<String> {
        self.pending.extend_from_slice(data);
        let mut lines = vec![];
        let mut start = 0;
        while let Some(pos) = self.pending[start..].iter().position(|b| *b == b'\n') {
            lines.push(decode(&self.pending[start..start + pos]));
            start += pos + 1;
        }
        self.pending.drain(..start);
        lines
    }

    pub fn finish(&mut self) -> Option<String> {
        if self.pending.is_empty() {
            None
        } else {
            let line = decode(&self.pending);
            self.pending.clear();
            Some(line)
        }
    }
}

fn decode(bytes: &[u8]) -> String {
    let mut s = String::from_utf8_lossy(bytes).into_owned();
    if s.ends_with('\r') {
        s.pop();
    }
    s
}

/// Outcome of a turn, from the `result` event.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TurnResult {
    pub session_id: Option<String>,
    pub subtype: String,
    pub is_error: bool,
    pub text: Option<String>,
    pub errors: Vec<String>,
    pub denials: Vec<ChatPermissionDenial>,
}

/// Usage limit (`rate_limit_event` not `allowed`).
#[derive(Debug, Clone, PartialEq)]
pub struct RateLimit {
    pub status: String,
    pub resets_at: Option<i64>,
}

/// Domain event, from a line.
#[derive(Debug, Clone, PartialEq)]
pub enum StreamEvent {
    SessionStarted {
        id: String,
        model: Option<String>,
    },
    TextDelta(String),
    AssistantText(String),
    ToolStarted {
        id: String,
        name: String,
    },
    ToolInput {
        id: String,
        name: String,
        summary: String,
    },
    ToolResult {
        id: String,
        is_error: bool,
        preview: String,
    },
    ToolDenied {
        id: String,
    },
    ToolUnavailable {
        id: String,
        name: String,
    },
    McpServers(Vec<String>),
    PermissionDenials(Vec<ChatPermissionDenial>),
    RateLimited(RateLimit),
    ApiError {
        code: String,
        text: String,
    },
    Result(TurnResult),
}

/// A classified line.
#[derive(Debug, Clone, PartialEq)]
pub enum StreamLine {
    Events(Vec<StreamEvent>),
    /// Known JSON but without events for the chat (hooks, thinking, status…).
    Ignored,
    Malformed,
    Unknown,
    /// Non-JSON text (stderr: the pipe is shared).
    Plain,
    Empty,
}

const KNOWN_TYPES: &[&str] = &[
    "system",
    "stream_event",
    "assistant",
    "user",
    "rate_limit_event",
    "result",
];

pub fn parse(line: &str) -> Vec<StreamEvent> {
    match classify(line) {
        StreamLine::Events(e) => e,
        _ => vec![],
    }
}

pub fn classify(line: &str) -> StreamLine {
    let trimmed = line.trim_matches(|c: char| c == ' ' || c == '\t');
    if trimmed.is_empty() {
        return StreamLine::Empty;
    }
    if !trimmed.starts_with('{') {
        return StreamLine::Plain;
    }
    let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(trimmed) else {
        return StreamLine::Malformed;
    };
    let Some(ty) = obj.get("type").and_then(Value::as_str) else {
        return StreamLine::Unknown;
    };
    if !KNOWN_TYPES.contains(&ty) {
        return StreamLine::Unknown;
    }
    let events = events_of(&obj, ty);
    if events.is_empty() {
        StreamLine::Ignored
    } else {
        StreamLine::Events(events)
    }
}

fn s<'a>(o: &'a Map<String, Value>, k: &str) -> Option<&'a str> {
    o.get(k).and_then(Value::as_str)
}

fn content_blocks(o: &Map<String, Value>) -> Vec<&Map<String, Value>> {
    o.get("message")
        .and_then(|m| m.get("content"))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_object).collect())
        .unwrap_or_default()
}

fn events_of(o: &Map<String, Value>, ty: &str) -> Vec<StreamEvent> {
    // Sub-agent events: they are not the chat's answer.
    if let Some(p) = o.get("parent_tool_use_id") {
        if !p.is_null() {
            return vec![];
        }
    }
    match ty {
        "system" => {
            if s(o, "subtype") != Some("init") {
                return vec![];
            }
            let Some(id) = s(o, "session_id") else {
                return vec![];
            };
            let mut ev = vec![StreamEvent::SessionStarted {
                id: id.to_string(),
                model: s(o, "model").map(str::to_string),
            }];
            let mut servers: Vec<String> = o
                .get("tools")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .filter_map(super::permissions::mcp_server_of_tool)
                        .collect()
                })
                .unwrap_or_default();
            servers.sort();
            servers.dedup();
            if !servers.is_empty() {
                ev.push(StreamEvent::McpServers(servers));
            }
            ev
        }
        "stream_event" => {
            let Some(event) = o.get("event").and_then(Value::as_object) else {
                return vec![];
            };
            match s(event, "type") {
                Some("content_block_start") => {
                    let Some(block) = event.get("content_block").and_then(Value::as_object) else {
                        return vec![];
                    };
                    if s(block, "type") != Some("tool_use") {
                        return vec![];
                    }
                    vec![StreamEvent::ToolStarted {
                        id: s(block, "id").unwrap_or("").into(),
                        name: s(block, "name").unwrap_or("?").into(),
                    }]
                }
                Some("content_block_delta") => {
                    let Some(delta) = event.get("delta").and_then(Value::as_object) else {
                        return vec![];
                    };
                    match (s(delta, "type"), s(delta, "text")) {
                        (Some("text_delta"), Some(t)) if !t.is_empty() => {
                            vec![StreamEvent::TextDelta(t.into())]
                        }
                        _ => vec![],
                    }
                }
                _ => vec![],
            }
        }
        "assistant" => {
            let api_error = o.get("is_api_error_message").and_then(Value::as_bool) == Some(true)
                || o.get("error").is_some_and(Value::is_string);
            if api_error {
                let text = content_blocks(o)
                    .iter()
                    .filter_map(|b| s(b, "text"))
                    .collect::<Vec<_>>()
                    .join("\n");
                return vec![StreamEvent::ApiError {
                    code: s(o, "error").unwrap_or("").into(),
                    text,
                }];
            }
            content_blocks(o)
                .into_iter()
                .filter_map(|b| match s(b, "type") {
                    Some("text") => Some(StreamEvent::AssistantText(
                        s(b, "text").unwrap_or("").into(),
                    )),
                    Some("tool_use") => {
                        let name = s(b, "name").unwrap_or("?").to_string();
                        let empty = Map::new();
                        let input = b.get("input").and_then(Value::as_object).unwrap_or(&empty);
                        Some(StreamEvent::ToolInput {
                            id: s(b, "id").unwrap_or("").into(),
                            summary: tool_summary(&name, input),
                            name,
                        })
                    }
                    _ => None,
                })
                .collect()
        }
        "user" => content_blocks(o)
            .into_iter()
            .flat_map(|b| {
                if s(b, "type") != Some("tool_result") {
                    return vec![];
                }
                let id = s(b, "tool_use_id").unwrap_or("").to_string();
                let is_error = b.get("is_error").and_then(Value::as_bool).unwrap_or(false);
                let mut ev = vec![StreamEvent::ToolResult {
                    id: id.clone(),
                    is_error,
                    preview: preview_of(b.get("content")),
                }];
                if is_error {
                    let text = text_of(b.get("content"));
                    if let Some(missing) = unavailable_tool(&text) {
                        ev.push(StreamEvent::ToolUnavailable { id, name: missing });
                    } else if is_permission_denial(&text) {
                        ev.push(StreamEvent::ToolDenied { id });
                    }
                }
                ev
            })
            .collect(),
        "rate_limit_event" => {
            let info = o.get("rate_limit_info").and_then(Value::as_object);
            let status = info
                .and_then(|i| s(i, "status"))
                .unwrap_or("allowed")
                .to_string();
            if status == "allowed" {
                return vec![];
            }
            vec![StreamEvent::RateLimited(RateLimit {
                status,
                resets_at: info.and_then(|i| i.get("resetsAt")).and_then(Value::as_i64),
            })]
        }
        "result" => {
            let denials: Vec<ChatPermissionDenial> = o
                .get("permission_denials")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_object).map(denial).collect())
                .unwrap_or_default();
            let result = TurnResult {
                session_id: s(o, "session_id").map(str::to_string),
                subtype: s(o, "subtype").unwrap_or("").into(),
                is_error: o.get("is_error").and_then(Value::as_bool).unwrap_or(false),
                text: s(o, "result").map(str::to_string),
                errors: o
                    .get("errors")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default(),
                denials: denials.clone(),
            };
            let mut ev = vec![StreamEvent::Result(result)];
            if !denials.is_empty() {
                ev.push(StreamEvent::PermissionDenials(denials));
            }
            ev
        }
        _ => vec![],
    }
}

/// `{tool_name, tool_use_id, tool_input}` → denial with the useful detail.
pub fn denial(o: &Map<String, Value>) -> ChatPermissionDenial {
    let name = s(o, "tool_name").unwrap_or("?").to_string();
    let empty = Map::new();
    let input = o
        .get("tool_input")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let detail = match name.as_str() {
        "Bash" => s(input, "command").unwrap_or("").to_string(),
        "Write" | "Edit" | "MultiEdit" | "Read" => s(input, "file_path").unwrap_or("").to_string(),
        "NotebookEdit" => s(input, "notebook_path").unwrap_or("").to_string(),
        _ if name.starts_with("mcp__") => name.clone(),
        _ => tool_summary(&name, input),
    };
    ChatPermissionDenial {
        tool_name: name,
        tool_use_id: s(o, "tool_use_id").unwrap_or("").into(),
        detail,
        kind: DenialKind::Denied,
    }
}

/* ---------- Tool summary ---------- */

pub const SUMMARY_LENGTH: usize = 80;
pub const PREVIEW_LINES: usize = 12;
pub const PREVIEW_CHARACTERS: usize = 2_000;

/// Path with the home abbreviated to `~` (like `abbreviatingWithTildeInPath`).
pub fn abbreviated(path: &str) -> String {
    if let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()) {
        let home = home.to_string_lossy().trim_end_matches('/').to_string();
        if !home.is_empty() {
            if path == home {
                return "~".into();
            }
            if let Some(rest) = path.strip_prefix(&format!("{home}/")) {
                return format!("~/{rest}");
            }
        }
    }
    path.to_string()
}

pub fn one_line(text: &str) -> String {
    text.split(['\n', '\r'])
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ⏎ ")
}

pub fn truncate(text: &str, len: usize) -> String {
    if text.chars().count() > len {
        let head: String = text.chars().take(len.saturating_sub(1)).collect();
        format!("{head}…")
    } else {
        text.to_string()
    }
}

pub fn tool_summary(name: &str, input: &Map<String, Value>) -> String {
    let string = |k: &str| s(input, k).filter(|v| !v.is_empty()).map(str::to_string);
    let value = match name {
        "Read" | "Write" | "Edit" | "MultiEdit" | "NotebookEdit" => string("file_path")
            .or_else(|| string("notebook_path"))
            .map(|p| if !p.contains('/') { p } else { abbreviated(&p) }),
        "Bash" => string("command"),
        "Grep" => string("pattern").map(|pat| match string("path") {
            Some(path) => format!("{pat} in {}", abbreviated(&path)),
            None => pat,
        }),
        "Glob" => string("pattern"),
        "WebFetch" => string("url"),
        "WebSearch" => string("query"),
        "Task" | "Agent" => string("description"),
        _ => {
            let mut keys: Vec<&String> = input.keys().collect();
            keys.sort();
            keys.into_iter().find_map(|k| string(k))
        }
    };
    truncate(&one_line(&value.unwrap_or_default()), SUMMARY_LENGTH)
}

pub fn text_of(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

pub fn preview_of(content: Option<&Value>) -> String {
    let text = text_of(content);
    let lines: Vec<&str> = text.split('\n').collect();
    let mut preview = lines
        .iter()
        .take(PREVIEW_LINES)
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    if preview.chars().count() > PREVIEW_CHARACTERS {
        preview = preview.chars().take(PREVIEW_CHARACTERS).collect();
    }
    if lines.len() > PREVIEW_LINES || text.chars().count() > preview.chars().count() {
        preview.push_str("\n…");
    }
    preview
}

pub fn is_permission_denial(text: &str) -> bool {
    let l = text.to_lowercase();
    [
        "haven't granted it yet",
        "requested permissions to",
        "requires approval",
        "needs approval",
    ]
    .iter()
    .any(|f| l.contains(f))
}

pub fn unavailable_tool(text: &str) -> Option<String> {
    let idx = text.find("No such tool available: ")?;
    let rest = &text[idx + "No such tool available: ".len()..];
    let name: String = rest
        .chars()
        .take_while(|c| !c.is_whitespace() && *c != '<')
        .collect();
    (!name.is_empty()).then_some(name)
}

/* ---------- End-of-turn errors ---------- */

pub const HINT_CLAUDE_NOT_FOUND: &str = "Install Claude Code or set its path with CORTEX_CLAUDE_BIN (in Tauri the agent settings come later).";
pub const HINT_LOGIN: &str = "Run `claude` in Terminal and sign in with /login.";
pub const HINT_SESSION_MISSING: &str = "The Claude session no longer exists: “Start over with a summary” opens a new session and passes it the latest exchanges (the history stays visible).";
pub const HINT_STDERR_ONLY: &str = "Claude Code wrote only error messages, without events: check the Claude Code version, then “Retry”.";
pub const HINT_SESSION_IN_USE: &str =
    "Claude Code already has a session with this id: “Retry” resumes it (--resume).";
pub const HINT_WORKSPACE_MISSING: &str = "The working folder no longer exists: switch to the main folder or pick another worktree, then “Retry”.";
pub const HINT_MALFORMED: &str = "Claude Code wrote JSON lines that Cortex does not recognize and no result: update Claude Code or “Retry”.";
pub const HINT_NETWORK: &str =
    "It looks like a network problem: check the connection, then “Retry”.";

pub fn hint_exit_code(code: i32) -> String {
    format!("Claude Code exited with code {code} without finishing the turn: “Retry”.")
}

pub fn signal_name(sig: i32) -> Option<&'static str> {
    match sig {
        libc::SIGKILL => Some("SIGKILL"),
        libc::SIGTERM => Some("SIGTERM"),
        libc::SIGINT => Some("SIGINT"),
        libc::SIGHUP => Some("SIGHUP"),
        libc::SIGSEGV => Some("SIGSEGV"),
        libc::SIGABRT => Some("SIGABRT"),
        libc::SIGBUS => Some("SIGBUS"),
        _ => None,
    }
}

pub fn hint_signal(sig: i32) -> String {
    let name = signal_name(sig)
        .map(|n| format!(" ({n})"))
        .unwrap_or_default();
    format!("Claude Code was terminated by signal {sig}{name} without finishing the turn: “Retry”.")
}

fn has_401(text: &str) -> bool {
    let b = text.as_bytes();
    text.match_indices("401").any(|(i, _)| {
        let before = i == 0 || !b[i - 1].is_ascii_digit();
        let after = i + 3 >= b.len() || !b[i + 3].is_ascii_digit();
        before && after
    })
}

/// Error kind from the output lines (real texts of Claude Code 2.1.332, see Swift).
pub fn failure_kind(
    lines: &[String],
    rate_limit: Option<&RateLimit>,
    api_error: Option<&str>,
) -> FailureKind {
    let text = lines.join("\n").to_lowercase();
    let has = |fs: &[&str]| fs.iter().any(|f| text.contains(f));
    if has(&["no conversation found with session id"]) {
        return FailureKind::SessionNotFound;
    }
    if has(&["is already in use"]) {
        return FailureKind::SessionInUse;
    }
    if api_error == Some("authentication_failed") {
        return FailureKind::NotAuthenticated;
    }
    if api_error == Some("rate_limit") {
        return FailureKind::RateLimited;
    }
    if has(&[
        "please run /login",
        "not logged in",
        "invalid api key",
        "authentication_error",
        "authentication_failed",
        "oauth token has expired",
    ]) || has_401(&text)
    {
        return FailureKind::NotAuthenticated;
    }
    if rate_limit.is_some()
        || has(&[
            "rate limit",
            "rate_limit",
            "usage limit",
            "limit reached",
            "429",
        ])
    {
        return FailureKind::RateLimited;
    }
    if has(&[
        "enotfound",
        "econnrefused",
        "econnreset",
        "etimedout",
        "getaddrinfo",
        "network error",
        "connection error",
        "unable to connect",
    ]) {
        return FailureKind::Network;
    }
    FailureKind::Generic
}

pub fn hint_for(kind: FailureKind, rate_limit: Option<&RateLimit>) -> Option<String> {
    Some(match kind {
        FailureKind::ClaudeNotFound => HINT_CLAUDE_NOT_FOUND.into(),
        FailureKind::NotAuthenticated => HINT_LOGIN.into(),
        FailureKind::RateLimited => match rate_limit.and_then(|r| r.resets_at) {
            Some(ts) => {
                let t = chrono::DateTime::from_timestamp(ts, 0)
                    .map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string())
                    .unwrap_or_default();
                format!("Claude usage limit reached: it resets at {t}.")
            }
            None => "Claude usage limit reached: try again later.".into(),
        },
        FailureKind::SessionNotFound => HINT_SESSION_MISSING.into(),
        FailureKind::StderrOnly => HINT_STDERR_ONLY.into(),
        FailureKind::WorkspaceMissing => HINT_WORKSPACE_MISSING.into(),
        FailureKind::SessionInUse => HINT_SESSION_IN_USE.into(),
        FailureKind::MalformedOutput => HINT_MALFORMED.into(),
        FailureKind::Network => HINT_NETWORK.into(),
        FailureKind::ExitCode
        | FailureKind::Signal
        | FailureKind::Generic
        | FailureKind::Launch => return None,
    })
}

/// Outcome of the process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ProcessOutcome {
    pub exit_code: Option<i32>,
    pub signal: Option<i32>,
    /// Stopped by the user (or by Cortex).
    pub stopped: bool,
    /// SIGKILL was needed.
    pub killed: bool,
}

pub const FAILURE_LINE_COUNT: usize = 12;
pub const STDERR_LINE_COUNT: usize = 20;
pub const UNRECOGNIZED_WARNING_THRESHOLD: i64 = 3;

/// End of a turn: outcome, last `result`, non-JSON lines.
#[derive(Debug, Clone, Default)]
pub struct RunEnd {
    pub process: ProcessOutcome,
    pub result: Option<TurnResult>,
    pub plain_lines: Vec<String>,
    pub rate_limit: Option<RateLimit>,
    pub stderr_tail: Vec<String>,
    pub saw_events: bool,
    pub unrecognized: i64,
    pub api_error: Option<String>,
    /// T18b: the MCP tool calls of the turn.
    pub mcp: crate::mcp_registry::log::CallTracker,
}

impl RunEnd {
    /// Error to show (`None` = turn succeeded or stopped by the user).
    pub fn failure(&self) -> Option<Failure> {
        if self.process.stopped {
            return None;
        }
        let failed = self.process.exit_code != Some(0)
            || self.result.is_none()
            || self.result.as_ref().is_some_and(|r| r.is_error);
        if !failed {
            return None;
        }
        let mut lines: Vec<String> = vec![];
        if let Some(r) = self.result.as_ref().filter(|r| r.is_error) {
            lines.extend(r.errors.iter().cloned());
            if let Some(t) = r.text.as_ref().filter(|t| !t.is_empty()) {
                if !lines.contains(t) {
                    lines.push(t.clone());
                }
            }
        }
        for l in &self.plain_lines {
            if !lines.contains(l) {
                lines.push(l.clone());
            }
        }
        if lines.is_empty() {
            lines = vec![match (self.process.exit_code, self.process.signal) {
                (Some(c), _) if c != 0 => format!("Claude Code exited with exit code {c}."),
                (_, Some(sig)) => format!("Claude Code was terminated by signal {sig}."),
                _ => "Claude Code exited without finishing the turn.".into(),
            }];
        }
        if lines.len() > FAILURE_LINE_COUNT {
            lines = lines.split_off(lines.len() - FAILURE_LINE_COUNT);
        }
        let mut kind = failure_kind(&lines, self.rate_limit.as_ref(), self.api_error.as_deref());
        if kind == FailureKind::Generic && self.result.is_none() {
            if !self.saw_events && !self.plain_lines.is_empty() {
                kind = FailureKind::StderrOnly;
            } else if self.process.signal.is_some() {
                kind = FailureKind::Signal;
            } else if self.unrecognized > 0 && self.plain_lines.is_empty() {
                kind = FailureKind::MalformedOutput;
            } else if self.process.exit_code.is_some_and(|c| c != 0) && self.plain_lines.is_empty()
            {
                kind = FailureKind::ExitCode;
            }
        }
        let mut hint = hint_for(kind, self.rate_limit.as_ref());
        if kind == FailureKind::Signal {
            hint = Some(hint_signal(self.process.signal.unwrap_or(0)));
        }
        if hint.is_none() && self.result.is_none() {
            match self.process.exit_code {
                Some(c) if c != 0 => hint = Some(hint_exit_code(c)),
                _ => hint = Some("Claude Code stopped without finishing the turn: “Retry”.".into()),
            }
        }
        if hint.is_none() {
            hint = Some("“Retry”; if it happens again, check Claude Code in Terminal.".into());
        }
        Some(Failure { lines, hint, kind })
    }
}
