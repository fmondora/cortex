//! T18d: Knowledge › Ask, a chat over an area's knowledge.
//!
//! An Ask chat is an area chat (`kind: "ask"`, stored with the others) whose turns are prepared here
//! instead of by the chat's mode: the agent (Claude Code, the fake one in tests) gets **only** Cortex's
//! own server with `cortex_search` and `cortex_read` scoped to the chat's area: `--tools ""` (no
//! built-in tool: no Read, Glob, Grep, Bash, Edit, Write), `--mcp-config` with the turn's socket and
//! `--strict-mcp-config` (no other server). The system prompt asks for citations: Markdown links to
//! the `cite` references the tools return, which the UI renders as numbered links that open the item
//! at the cited lines.

use crate::bots::mcp::{self, McpHandler, TurnServer};
use crate::chat::runner::{safe_prompt, USER_SETTING_SOURCES};
use crate::chat::store::{TurnPlan, TurnPlanRequest, TurnPlanner};
use crate::mcp_registry::log::{knowledge_call, McpCall};
use crate::search::tools::{self, AreaName, Scope};
use crate::search::KnowledgeIndex;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;

/// The only tools of an Ask turn, as Claude Code names them.
pub const ASK_ALLOWED: [&str; 2] = ["mcp__cortex__cortex_search", "mcp__cortex__cortex_read"];
/// Denied anyway (the built-in set is already empty with `--tools ""`).
pub const ASK_DISALLOWED: [&str; 11] = [
    "Bash",
    "Edit",
    "Write",
    "MultiEdit",
    "NotebookEdit",
    "WebFetch",
    "WebSearch",
    "Read",
    "Glob",
    "Grep",
    "Task",
];

pub type AreasFn = Arc<dyn Fn() -> Vec<AreaName> + Send + Sync>;
pub type CallLog = Arc<dyn Fn(&[McpCall]) + Send + Sync>;

/// The MCP server of one Ask turn: `cortex_search` and `cortex_read` on one area, nothing else.
pub struct AskServer {
    pub area_id: String,
    pub chat_id: String,
    pub index: KnowledgeIndex,
    pub areas: AreasFn,
    pub log: Option<CallLog>,
}

impl AskServer {
    fn call(&self, name: &str, args: &Value) -> Result<String, String> {
        if name != tools::SEARCH && name != tools::READ {
            return Err(format!(
                "Unknown tool: {name}. An Ask chat has only cortex_search and cortex_read."
            ));
        }
        let scope = Scope {
            known: (self.areas)(),
            enabled: vec![self.area_id.to_uppercase()],
        };
        let started = chrono::Utc::now();
        let t0 = std::time::Instant::now();
        let (out, stat) = tools::call(&self.index, &scope, name, args);
        if let Some(log) = &self.log {
            log(&[knowledge_call(
                &stat,
                "chat",
                &self.chat_id,
                started,
                t0.elapsed().as_millis() as u64,
                out.is_ok(),
            )]);
        }
        out
    }
}

impl McpHandler for AskServer {
    fn handle_line(&self, line: &str) -> Option<String> {
        mcp::rpc_line(
            line,
            "Cortex knowledge tools: search this area's knowledge with cortex_search, read items with cortex_read, and cite them with the `cite` references.",
            || json!(tools::tool_defs()),
            |name, args| self.call(name, args),
        )
    }
}

/// The system prompt of an Ask turn.
pub fn system_prompt(area_name: &str) -> String {
    format!(
        "You are Cortex's Ask assistant for the area “{area_name}”. Answer only from what this area knows: \
         use `cortex_search` to find notes and files, bot memories, chats and Sessions, then `cortex_read` to read the parts you need. \
         You have no other tools: you cannot run commands, browse the web or edit anything.\n\n\
         Cite every fact you take from an item with a Markdown link whose target is the `cite` value returned by `cortex_read` \
         (or by `cortex_search` for a single matching line), for example [1](cortex:<area>/file:notes/plan.md#L3-8). \
         Number the citations [1], [2], … in order of first use and reuse a number for the same item and lines. \
         Never invent a `cite`: copy it exactly. If the knowledge does not hold the answer, say so plainly.\n\n\
         Answer in the language the user writes in."
    )
}

/// The Claude Code arguments of an Ask turn.
pub fn arguments(
    message: &str,
    session_id: &str,
    resume: bool,
    mcp_config: &std::path::Path,
    area_name: &str,
    model: Option<&str>,
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "-p".into(),
        safe_prompt(message),
        "--output-format".into(),
        "stream-json".into(),
        "--verbose".into(),
        "--include-partial-messages".into(),
        if resume { "--resume" } else { "--session-id" }.into(),
        session_id.into(),
        "--append-system-prompt".into(),
        system_prompt(area_name),
        "--permission-mode".into(),
        "default".into(),
        "--setting-sources".into(),
        USER_SETTING_SOURCES.into(),
        "--mcp-config".into(),
        mcp_config.to_string_lossy().into_owned(),
        "--strict-mcp-config".into(),
        // No built-in tool at all: only the two MCP tools below.
        "--tools".into(),
        String::new(),
        "--allowedTools".into(),
        ASK_ALLOWED.join(" "),
        "--disallowedTools".into(),
        ASK_DISALLOWED.join(" "),
    ];
    if let Some(m) = model
        .map(str::trim)
        .filter(|m| !m.is_empty() && !m.starts_with('-') && !m.contains(char::is_whitespace))
    {
        args.push("--model".into());
        args.push(m.into());
    }
    args
}

/// What the Ask planner needs.
#[derive(Clone)]
pub struct AskConfig {
    /// Where the turn's socket and configuration go (`bots::mcp::run_dir`).
    pub run_dir: PathBuf,
    /// The MCP relay executable (the app itself). `None`: the current executable.
    pub relay: Option<PathBuf>,
    pub index: KnowledgeIndex,
    pub areas: AreasFn,
    pub log: Option<CallLog>,
    pub model: Option<String>,
}

/// The planner of Ask chats (for `ChatStore::set_ask_planner`): the turn's server lives as long as the
/// turn (its guard).
pub fn planner(cfg: AskConfig) -> TurnPlanner {
    Arc::new(
        move |req: &TurnPlanRequest| -> Result<TurnPlan, Vec<String>> {
            let areas = (cfg.areas)();
            let area = areas
                .iter()
                .find(|a| a.id.eq_ignore_ascii_case(&req.owner_id))
                .cloned()
                .ok_or_else(|| vec!["This Ask chat's area no longer exists.".to_string()])?;
            let relay = cfg
                .relay
                .clone()
                .or_else(|| std::env::current_exe().ok())
                .ok_or_else(|| {
                    vec!["Cortex executable not found: no knowledge tools for Ask.".to_string()]
                })?;
            let server = Arc::new(AskServer {
                area_id: area.id.clone(),
                chat_id: req.chat_id.to_uppercase(),
                index: cfg.index.clone(),
                areas: Arc::clone(&cfg.areas),
                log: cfg.log.clone(),
            });
            let turn = TurnServer::start(&cfg.run_dir, &relay, server)
                .map_err(|e| vec![e.message().to_string()])?;
            let args = arguments(
                &req.message,
                &req.session_id,
                req.resume,
                &turn.config,
                &area.name,
                cfg.model.as_deref(),
            );
            Ok(TurnPlan {
                args,
                env: vec![],
                guard: Box::new(turn),
                mcp_targets: vec![],
                parser: None,
                watchdog: None,
            })
        },
    )
}
