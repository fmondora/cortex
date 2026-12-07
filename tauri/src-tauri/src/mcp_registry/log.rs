//! T18b: the MCP call log, `<data>/mcp-log.jsonl` (new, additive, one JSON object per line).
//!
//! Every MCP tool call an agent makes, as seen in Claude Code's stream (`mcp__<server>__<tool>` tool
//! uses and their results): time, agent kind and id, area, server, tool, registry entry, ok/error,
//! duration. **Never arguments or results** (they may carry secrets). Appended only when the data
//! folder is writable; read from the end for Knowledge › MCP servers › an entry › «Calls» and the
//! agent's page.

use crate::chat::model::iso_secs;
use crate::chat::stream::StreamEvent;
use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use super::scope::McpTarget;

pub const LOG_FILE: &str = "mcp-log.jsonl";
/// Only the last part of the file is read for the views.
const READ_TAIL: u64 = 2 * 1024 * 1024;
pub const MAX_READ: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpCall {
    /// ISO 8601, when the call started.
    pub time: String,
    /// `bot`, `chat` or `session`.
    pub agent_kind: String,
    pub agent_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<String>,
    pub server: String,
    pub tool: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_id: Option<String>,
    pub ok: bool,
    pub duration_ms: u64,
    /// T18d: `cortex_search` only, the query's length in characters (never the query).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query_length: Option<u32>,
    /// T18d: `cortex_search` / `cortex_read`, how many results came back (never the results).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub results: Option<u32>,
}

/// T18d: `cortex_search` and `cortex_read` are logged by Cortex's own server, which knows the query
/// length and the result count: the stream's copy of those calls is left out (no double lines).
pub fn logged_by_server(server: &str, tool: &str) -> bool {
    server == crate::bots::mcp::SERVER_NAME
        && (tool == crate::search::tools::SEARCH
            || tool == crate::search::tools::READ
            || tool == crate::bots::mcp::RUN_CHECK)
}

/// T20b: the call-log line of a `cortex_*` call Cortex's server runs and logs itself
/// (`cortex_run_check`): the area, the time, the outcome; never the arguments or the output.
#[allow(clippy::too_many_arguments)]
pub fn cortex_call(
    tool: &str,
    area: &str,
    agent_kind: &str,
    agent_id: &str,
    started: DateTime<Utc>,
    duration_ms: u64,
    ok: bool,
) -> McpCall {
    McpCall {
        time: iso_secs::format(&started),
        agent_kind: agent_kind.into(),
        agent_id: agent_id.to_uppercase(),
        area: (!area.is_empty()).then(|| area.to_uppercase()),
        server: crate::bots::mcp::SERVER_NAME.into(),
        tool: tool.into(),
        entry_id: None,
        ok,
        duration_ms,
        query_length: None,
        results: None,
    }
}

/// T18d: the call-log line of a knowledge call, written by the server that ran it.
pub fn knowledge_call(
    stat: &crate::search::tools::CallStat,
    agent_kind: &str,
    agent_id: &str,
    started: DateTime<Utc>,
    duration_ms: u64,
    ok: bool,
) -> McpCall {
    McpCall {
        time: iso_secs::format(&started),
        agent_kind: agent_kind.into(),
        agent_id: agent_id.to_uppercase(),
        area: stat.area.as_deref().map(str::to_uppercase),
        server: crate::bots::mcp::SERVER_NAME.into(),
        tool: stat.tool.clone(),
        entry_id: None,
        ok,
        duration_ms,
        query_length: stat.query_length,
        results: stat.results,
    }
}

/// `mcp__<server>__<tool>` → `(server, tool)`.
pub fn split_tool(name: &str) -> Option<(String, String)> {
    let rest = name.strip_prefix("mcp__")?;
    let (server, tool) = rest.split_once("__")?;
    (!server.is_empty() && !tool.is_empty()).then(|| (server.to_string(), tool.to_string()))
}

/// A call seen in a turn's stream (not yet attributed to an agent).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeenCall {
    pub started: DateTime<Utc>,
    pub server: String,
    pub tool: String,
    pub ok: bool,
    pub duration_ms: u64,
}

/// Follows a turn's stream events and pairs MCP tool uses with their results.
#[derive(Debug, Clone, Default)]
pub struct CallTracker {
    open: HashMap<String, (String, String, DateTime<Utc>, Instant)>,
    order: Vec<String>,
    done: Vec<(String, SeenCall)>,
}

impl CallTracker {
    pub fn observe(&mut self, e: &StreamEvent) {
        match e {
            StreamEvent::ToolStarted { id, name } | StreamEvent::ToolInput { id, name, .. } => {
                if id.is_empty() || self.open.contains_key(id) || self.order.contains(id) {
                    return;
                }
                if let Some((server, tool)) = split_tool(name) {
                    self.open
                        .insert(id.clone(), (server, tool, Utc::now(), Instant::now()));
                    self.order.push(id.clone());
                }
            }
            StreamEvent::ToolResult { id, is_error, .. } => self.close(id, !is_error),
            StreamEvent::ToolDenied { id } | StreamEvent::ToolUnavailable { id, .. } => {
                // The result already closed it as an error; a late denial keeps it an error.
                if let Some((_, c)) = self.done.iter_mut().find(|(i, _)| i == id) {
                    c.ok = false;
                }
                self.close(id, false)
            }
            _ => {}
        }
    }

    fn close(&mut self, id: &str, ok: bool) {
        if let Some((server, tool, started, t0)) = self.open.remove(id) {
            self.done.push((
                id.to_string(),
                SeenCall {
                    started,
                    server,
                    tool,
                    ok,
                    duration_ms: t0.elapsed().as_millis() as u64,
                },
            ));
        }
    }

    /// The calls of the turn; those without a result count as errors.
    pub fn finish(mut self) -> Vec<SeenCall> {
        let ids: Vec<String> = self
            .order
            .iter()
            .filter(|i| self.open.contains_key(*i))
            .cloned()
            .collect();
        for id in ids {
            self.close(&id, false);
        }
        let mut out: Vec<SeenCall> = self.done.into_iter().map(|(_, c)| c).collect();
        out.sort_by_key(|c| c.started);
        out
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }
}

/// The calls of a turn, attributed: `targets` maps the turn's server names to registry entries.
pub fn attribute(
    seen: &[SeenCall],
    agent_kind: &str,
    agent_id: &str,
    area: Option<&str>,
    targets: &[McpTarget],
) -> Vec<McpCall> {
    seen.iter()
        .filter(|c| !logged_by_server(&c.server, &c.tool))
        .map(|c| {
            let t = targets.iter().find(|t| t.server == c.server);
            McpCall {
                time: iso_secs::format(&c.started),
                agent_kind: agent_kind.into(),
                agent_id: agent_id.to_uppercase(),
                area: area
                    .map(str::to_uppercase)
                    .or_else(|| t.and_then(|t| t.area.clone())),
                server: c.server.clone(),
                tool: c.tool.clone(),
                entry_id: t.map(|t| t.entry_id.clone()),
                ok: c.ok,
                duration_ms: c.duration_ms,
                query_length: None,
                results: None,
            }
        })
        .collect()
}

/// What the views ask for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallFilter {
    #[serde(default)]
    pub entry_id: Option<String>,
    #[serde(default)]
    pub agent_kind: Option<String>,
    #[serde(default)]
    pub agent_id: Option<String>,
    #[serde(default)]
    pub area: Option<String>,
}

impl CallFilter {
    fn keeps(&self, c: &McpCall) -> bool {
        let eq = |want: &Option<String>, got: Option<&str>| {
            want.as_deref()
                .is_none_or(|w| got.is_some_and(|g| g.eq_ignore_ascii_case(w)))
        };
        eq(&self.entry_id, c.entry_id.as_deref())
            && eq(&self.agent_kind, Some(&c.agent_kind))
            && eq(&self.agent_id, Some(&c.agent_id))
            && eq(&self.area, c.area.as_deref())
    }
}

pub struct McpLog {
    path: PathBuf,
    gate: Arc<WriteGate>,
    lock: Mutex<()>,
}

impl McpLog {
    pub fn new(gate: Arc<WriteGate>) -> Arc<Self> {
        Arc::new(McpLog {
            path: gate.path().join(LOG_FILE),
            gate,
            lock: Mutex::new(()),
        })
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Appends the calls (nothing if the folder is read-only).
    pub fn append(&self, calls: &[McpCall]) -> CortexResult<()> {
        if calls.is_empty() {
            return Ok(());
        }
        self.gate.check()?;
        let mut text = String::new();
        for c in calls {
            text.push_str(&serde_json::to_string(c).map_err(|e| CortexError::Io(e.to_string()))?);
            text.push('\n');
        }
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|e| CortexError::io("MCP call log", &e))?;
        f.write_all(text.as_bytes())
            .map_err(|e| CortexError::io("MCP call log", &e))
    }

    /// The newest calls first, at most `limit` (≤ [`MAX_READ`]).
    pub fn read(&self, filter: &CallFilter, limit: usize) -> Vec<McpCall> {
        let Ok(mut f) = std::fs::File::open(&self.path) else {
            return vec![];
        };
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        let skip_first = len > READ_TAIL;
        if skip_first && f.seek(SeekFrom::Start(len - READ_TAIL)).is_err() {
            return vec![];
        }
        let mut buf = String::new();
        if f.read_to_string(&mut buf).is_err() {
            let mut bytes = vec![];
            if f.seek(SeekFrom::Start(len.saturating_sub(READ_TAIL)))
                .is_err()
                || f.read_to_end(&mut bytes).is_err()
            {
                return vec![];
            }
            buf = String::from_utf8_lossy(&bytes).into_owned();
        }
        let mut lines: Vec<&str> = buf.lines().collect();
        if skip_first && !lines.is_empty() {
            lines.remove(0);
        }
        lines
            .into_iter()
            .rev()
            .filter_map(|l| serde_json::from_str::<McpCall>(l).ok())
            .filter(|c| filter.keeps(c))
            .take(limit.min(MAX_READ))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_names() {
        assert_eq!(
            split_tool("mcp__docs__search"),
            Some(("docs".into(), "search".into()))
        );
        assert_eq!(split_tool("Read"), None);
        assert_eq!(split_tool("mcp__docs"), None);
    }
}
