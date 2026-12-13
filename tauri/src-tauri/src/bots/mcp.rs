//! The internal `cortex_*` MCP server (bot spec §6.1, §6.2, §10).
//!
//! **How it runs.** Claude Code starts the server from the turn's `--mcp-config`: it is Cortex's own
//! executable with `--cortex-mcp <socket>`, which is only a **stdio relay**: JSON-RPC lines from stdin
//! to the turn's Unix socket, answers from the socket to stdout. The logic (and every check) lives in
//! the app, in [`McpServer`]: the socket is born with the turn, in a `0700` folder, accepts only whoever
//! presents the turn's token and disappears when the turn ends ([`TurnServer`]). Outside the turn
//! there is no server.
//!
//! **Checks.** Every call looks, in order, at (1) is the project enabled? (2) does the bot's mode allow
//! it? ([`decide`], table §6.2). Outside the enabled projects: refused. Beyond the mode: it becomes a
//! **proposal** (`botProposal` Attention with Approve/Reject; Approve carries out the proposed action).
//! The bot never has direct write access to other projects' files: Claude's tools are
//! `Read Glob Grep` plus these.
//!
//! **T18d.** The same server carries `cortex_search` and `cortex_read` (`search/tools.rs`), scoped to
//! the bot's enabled areas; an Ask chat's turn gets a server with only those two ([`McpHandler`] is
//! what a turn's socket serves).

use super::memory;
use super::model::{BotConfig, Disturb, PermissionMode};
use super::store::BotStore;
use crate::attentions::{Attention, AttentionAction, AttentionKind, AttentionSource, SourceType};
use crate::chat::model::{iso_secs, new_id, Date};
use crate::error::{CortexError, CortexResult};
use crate::hub::Hub;
use crate::platform::fs_safety;
use crate::platform::ipc::{LocalListener as UnixListener, LocalStream as UnixStream};
use crate::tasks::{Party, Task, TaskStatus, TaskStore};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub const SERVER_NAME: &str = "cortex";
pub const RELAY_FLAG: &str = "--cortex-mcp";
pub const TOKEN_ENV: &str = "CORTEX_MCP_TOKEN";
pub const PROPOSALS_FILE: &str = "proposte.json";
const PROTOCOLS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/* ---------- Mode × action (spec §6.2) ---------- */

/// What the bot wants to do, with what is needed to decide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    /// List and state of the projects: titles and states, of all of them.
    ReadStatus,
    /// Content of a chat or diff of a Session: only in enabled projects (*default, editable*: open
    /// question §14.4).
    ReadContent,
    StartSession,
    /// `main` = in the main folder (not in a Session's worktree).
    OpenTerminal {
        main: bool,
    },
    /// `writes_main` = the chat writes in the main folder (Edit or Bash without a worktree).
    SendToChat {
        writes_main: bool,
    },
    /// `own` = a Session started by this bot.
    MergeSession {
        own: bool,
    },
    Propose,
    /// T20b: a repo-declared check; `in_session` = in a Session's worktree (not the main folder).
    RunCheck {
        in_session: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow,
    /// Becomes an Attention to approve (the reason says why it did not do it by itself).
    Propose(String),
    Deny(String),
}

/// Why a bot-started Session waits (T12).
pub const SESSION_WAITS: &str =
    "Sessions started by a bot wait for your approval, except in “Full access”.";

/// The `status` of a tool result that became a proposal (T12): the bot reads it and stops.
pub const PENDING_APPROVAL: &str = "pendingApproval";

pub fn decide(mode: PermissionMode, action: ActionKind, enabled: bool) -> Decision {
    use ActionKind::*;
    use PermissionMode::*;
    if action == ReadStatus {
        return Decision::Allow;
    }
    if !enabled {
        return Decision::Deny(
            "The area is not enabled for this bot: no work outside the enabled areas.".into(),
        );
    }
    match action {
        ReadStatus | ReadContent | Propose => Decision::Allow,
        // T12: a Session (worktree + agent) started by a bot waits for you in every mode but
        // «Full access», where you explicitly gave the bot full access.
        StartSession if mode == FullAccess => Decision::Allow,
        StartSession => Decision::Propose(SESSION_WAITS.into()),
        // T20b: «Full access» runs it anywhere; «Accept edits» and «Approve for me» only inside a
        // Session; «Ask» proposes (below).
        RunCheck { .. } if mode == FullAccess => Decision::Allow,
        RunCheck { in_session: true } if mode != Ask => Decision::Allow,
        RunCheck { in_session: false } if mode != Ask => Decision::Propose(format!(
            "In “{}” the bot runs checks only inside a Session.",
            mode.label()
        )),
        _ if mode == Ask => {
            Decision::Propose("In “Ask” the bot proposes and waits for your yes.".into())
        }
        OpenTerminal { main: true } | SendToChat { writes_main: true } if mode != FullAccess => {
            Decision::Propose(format!(
                "In “{}” the bot edits files only in a Session's worktree.",
                mode.label()
            ))
        }
        OpenTerminal { .. } | SendToChat { .. } => Decision::Allow,
        MergeSession { .. } if mode == FullAccess => Decision::Allow,
        MergeSession { own: true } if mode == ApproveForMe => Decision::Allow,
        MergeSession { .. } => Decision::Propose(match mode {
            ApproveForMe => {
                "In “Approve for me” the bot merges only the Sessions it started.".into()
            }
            _ => format!("In “{}” merging a Session waits for you.", mode.label()),
        }),
        RunCheck { .. } => {
            Decision::Propose("In “Ask” the bot proposes and waits for your yes.".into())
        }
    }
}

/* ---------- T33b: Full set by a bot ---------- */

/// T33b: the tool with which a bot in «Full access» sets Full on an area chat or on its own chat.
pub const SET_CHAT_FULL: &str = "cortex_set_chat_full";

/// T33b: may this bot hold a chat in Full? `area`: the area chat's area; `None`: the bot's own chat.
/// Checked when the bot sets it and again before every turn of that chat (a bot whose mode was
/// lowered, whose area was disabled or that was archived loses it). `Err`: the reason, in words.
pub fn full_by_bot(bot: &BotConfig, area: Option<&str>) -> Result<(), String> {
    if bot.archived {
        return Err(format!("“{}” is archived", bot.name));
    }
    if bot.paused {
        return Err(format!("“{}” is paused", bot.name));
    }
    if bot.permission_mode != PermissionMode::FullAccess {
        return Err(format!(
            "“{}” is in “{}”: only a bot in “Full access” can use Full",
            bot.name,
            bot.permission_mode.label()
        ));
    }
    match area {
        Some(a) if !bot.is_enabled_on(a) => Err(format!(
            "the area is not enabled for “{}”: no work outside the enabled areas",
            bot.name
        )),
        None if bot.agent.provider != super::model::Provider::Claude => Err(format!(
            "Full runs only for Claude Code bots (“{}” runs on {})",
            bot.name,
            bot.agent.provider.label()
        )),
        _ => Ok(()),
    }
}

/// T33b: the `--settings` content of a bot's own Full turn: permission rules and (T34, H2a) the
/// Bash sandbox with `deny_write` out of its writes.
pub fn full_settings_json(allow: &[String], deny: &[String], deny_write: &[String]) -> Value {
    crate::chat::full_sandbox::settings_json(allow, deny, deny_write)
}

/// T33b: the chat stores' check of a bot-set Full, read from the bot's current `bot.json`.
pub fn full_check(store: Arc<BotStore>) -> crate::chat::store::BotFullCheck {
    Arc::new(move |bot_id, area| {
        let bot = store
            .get(bot_id)
            .map_err(|_| "the bot no longer exists".to_string())?;
        full_by_bot(&bot, area)
    })
}

/* ---------- What the app can do for the bot ---------- */

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostProject {
    pub id: String,
    pub name: String,
    pub root_path: String,
    pub missing: bool,
}

/// The real actions (chats, terminals, Sessions of the projects), provided by the app. The tests use a
/// fake one that records the calls.
pub trait BotHost: Send + Sync {
    fn projects(&self) -> Vec<HostProject>;
    fn project_status(&self, project_id: &str) -> CortexResult<Value>;
    fn read_chat(&self, project_id: &str, chat_id: &str) -> CortexResult<Value>;
    fn session_project(&self, session_id: &str) -> Option<String>;
    fn session_diff(&self, session_id: &str) -> CortexResult<Value>;
    /// Does the chat write in the main folder (Edit outside a worktree, or Bash anywhere)?
    fn chat_writes_main(&self, project_id: &str, chat_id: &str) -> CortexResult<bool>;
    /// Would a new project chat write in the main folder (Bash in the defaults)?
    fn new_chat_writes_main(&self, project_id: &str) -> bool;
    fn start_session(
        &self,
        bot: &BotConfig,
        project_id: &str,
        prompt: &str,
        agent: Option<&str>,
    ) -> CortexResult<String>;
    fn open_terminal(
        &self,
        bot: &BotConfig,
        project_id: &str,
        program: &str,
        session_id: Option<&str>,
    ) -> CortexResult<String>;
    fn send_to_chat(
        &self,
        bot: &BotConfig,
        project_id: &str,
        chat_id: Option<&str>,
        text: &str,
    ) -> CortexResult<String>;
    fn merge_session(&self, session_id: &str) -> CortexResult<String>;
    /// T33b: sets Full on an area chat for a bot in «Full access» (the server already checked the
    /// bot's mode and the area). Default: not available.
    fn set_chat_full(
        &self,
        _bot: &BotConfig,
        _project_id: &str,
        _chat_id: &str,
    ) -> CortexResult<crate::chat::store::BotFullOutcome> {
        Err(CortexError::NotAvailable(
            "Chat modes cannot be changed right now.".into(),
        ))
    }
    /// T33b: sets Full on one of the bot's own chats. Default: not available.
    fn set_own_chat_full(
        &self,
        _bot: &BotConfig,
        _chat_id: &str,
    ) -> CortexResult<crate::chat::store::BotFullOutcome> {
        Err(CortexError::NotAvailable(
            "Chat modes cannot be changed right now.".into(),
        ))
    }
    /// A new task: the runner starts the recipient.
    fn task_created(&self, task: &Task);
    /// A task closed: the runner notifies the sender.
    fn task_replied(&self, task: &Task);
    /// T18b: the external MCP servers the bot's turn gets (its granted MCPs). Default: none, the
    /// turn has only `cortex_*` as before.
    fn turn_mcp(&self, _bot: &BotConfig) -> crate::mcp_registry::scope::TurnMcp {
        crate::mcp_registry::scope::TurnMcp::default()
    }
    /// T18b: the MCP calls seen in a bot turn's stream, to append to the call log.
    fn mcp_calls(&self, _calls: &[crate::mcp_registry::log::McpCall]) {}
    /// T18d: the knowledge index behind `cortex_search` / `cortex_read` (`None`: not available).
    fn knowledge(&self) -> Option<crate::search::KnowledgeIndex> {
        None
    }
    /// T20b: runs the declared check `name` (already validated against the area's manifest and
    /// allowed by the mode) in the area folder or in the Session's worktree, holding the worktree's
    /// lock while it runs. Default: not available.
    fn run_check(
        &self,
        _bot: &BotConfig,
        _project_id: &str,
        _session_id: Option<&str>,
        _name: &str,
        _def: &crate::checks::CheckDef,
    ) -> CortexResult<crate::checks::CheckReport> {
        Err(CortexError::NotAvailable(
            "Checks cannot run right now.".into(),
        ))
    }
}

/* ---------- A turn's MCP server ---------- */

/// What a turn's socket serves: one JSON-RPC line in, the answer line out (`None` for notifications).
pub trait McpHandler: Send + Sync {
    fn handle_line(&self, line: &str) -> Option<String>;
}

/// The JSON-RPC envelope of Cortex's server (initialize, ping, tools/list, tools/call): `tools` lists
/// the tools, `call` runs one (`Err`: the tool's error text, shown to the model).
pub fn rpc_line(
    line: &str,
    instructions: &str,
    tools: impl Fn() -> Value,
    call: impl Fn(&str, &Value) -> Result<String, String>,
) -> Option<String> {
    let msg: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => {
            return Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "invalid JSON" } }).to_string())
        }
    };
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let id = id?; // notifications (no id): no answer
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    let result: Result<Value, (i64, String)> = match method {
        "initialize" => {
            let asked = params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let version = if PROTOCOLS.contains(&asked) {
                asked
            } else {
                PROTOCOLS[0]
            };
            Ok(json!({
                "protocolVersion": version,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
                "instructions": instructions
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            Ok(match call(name, &args) {
                Ok(text) => {
                    let mut r =
                        json!({ "content": [{ "type": "text", "text": text }], "isError": false });
                    // T12: a proposal is also a structured result, so the bot can tell the
                    // user and stop instead of retrying.
                    if let Ok(v) = serde_json::from_str::<Value>(&text) {
                        if v.get("status").and_then(|s| s.as_str()) == Some(PENDING_APPROVAL) {
                            r["structuredContent"] = v;
                        }
                    }
                    r
                }
                Err(text) => {
                    json!({ "content": [{ "type": "text", "text": text }], "isError": true })
                }
            })
        }
        _ => Err((-32601, format!("Unknown method: {method}"))),
    };
    Some(match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }).to_string(),
        Err((code, m)) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": m } })
                .to_string()
        }
    })
}

/* ---------- Proposals ---------- */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProposalStatus {
    Pending,
    Approved,
    Rejected,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub id: String,
    #[serde(rename = "projectID")]
    pub project_id: String,
    /// Tool and arguments to run with Approve, or `null` for a proposal in words.
    pub tool: Option<String>,
    pub arguments: Value,
    pub action: String,
    pub reason: String,
    pub status: ProposalStatus,
    #[serde(with = "iso_secs")]
    pub created_at: Date,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    /// T12: the task the bot was working on when it proposed (optional, new): on Approve the
    /// started Session is linked to it.
    #[serde(rename = "taskID", default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalsFile {
    pub items: Vec<Proposal>,
    pub version: i64,
}

pub fn proposals(dir: &Path) -> ProposalsFile {
    std::fs::read(dir.join(PROPOSALS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(ProposalsFile {
            items: vec![],
            version: 1,
        })
}

fn save_proposals(store: &BotStore, dir: &Path, mut f: ProposalsFile) -> CortexResult<()> {
    f.version = 1;
    // The oldest decided ones go away: the last 100 stay.
    if f.items.len() > 100 {
        let drop = f.items.len() - 100;
        let mut removed = 0;
        f.items.retain(|p| {
            if removed < drop && p.status != ProposalStatus::Pending {
                removed += 1;
                false
            } else {
                true
            }
        });
    }
    store.write_text(
        &dir.join(PROPOSALS_FILE),
        &String::from_utf8_lossy(&crate::json_io::to_swift_json_unescaped(&f)?),
    )
}

/* ---------- The server ---------- */

/// A bot's turn: who it is, which run, which task it is working on.
pub struct McpServer {
    pub bot_id: String,
    pub run_id: String,
    pub current_task: Option<String>,
    /// The task the turn descends from (the task itself, or the one whose outcome is being read): the
    /// handoffs made from here inherit its depth (anti-loop, §7).
    pub chain_parent: Option<String>,
    /// T33b: the bot chat this turn answers in (`None`: a background run or an approval), the
    /// target of `cortex_set_chat_full` without an area.
    pub chat_id: Option<String>,
    pub store: Arc<BotStore>,
    pub tasks: Arc<TaskStore>,
    pub hub: Arc<Hub>,
    pub host: Arc<dyn BotHost>,
    /// T34 (M3): the bot as it was when the turn was planned (`None`: an approval, which acts on
    /// the current file). Every `cortex_*` call of the turn uses it, never more than the current
    /// file allows ([`McpServer::bot`]).
    pub planned: Option<BotConfig>,
}

#[derive(Debug)]
struct ToolError(String);

type ToolResult = Result<String, ToolError>;

impl From<CortexError> for ToolError {
    fn from(e: CortexError) -> Self {
        ToolError(e.message().to_string())
    }
}

fn arg<'a>(args: &'a Value, names: &[&str]) -> Option<&'a str> {
    names
        .iter()
        .find_map(|n| args.get(*n).and_then(|v| v.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn need<'a>(args: &'a Value, names: &[&str]) -> Result<&'a str, ToolError> {
    arg(args, names).ok_or_else(|| ToolError(format!("The argument “{}” is missing.", names[0])))
}

const P: [&str; 3] = ["projectID", "projectId", "project_id"];
const SID: [&str; 3] = ["sessionID", "sessionId", "session_id"];
const CHAT: [&str; 3] = ["chatID", "chatId", "chat_id"];

/// T20b: the tool that runs a repo-declared check.
pub const RUN_CHECK: &str = "cortex_run_check";
/// T20b: in a `cortex_run_check` proposal, the check as declared when it was proposed (Cortex's own
/// key, never from the bot: `check_args` refuses any other key).
const DECLARED: &str = "declared";

/// T20b: the only arguments `cortex_run_check` takes: anything else (a command, arguments, a shell,
/// an environment) is refused, never ignored.
fn check_args(args: &Value) -> Result<(), ToolError> {
    let allowed = |k: &str| P.contains(&k) || SID.contains(&k) || k == "check";
    match args.as_object() {
        Some(o) => match o.keys().find(|k| !allowed(k)) {
            Some(k) => Err(ToolError(format!(
                "Refused: cortex_run_check takes only projectID, sessionID and check (not “{k}”): it runs a check the repo declares, never a command you pass."
            ))),
            None => Ok(()),
        },
        None => Err(ToolError("Refused: the arguments must be an object.".into())),
    }
}

pub fn tool_list() -> Value {
    let s = |props: Value, req: &[&str]| json!({ "type": "object", "properties": props, "required": req });
    let str_ = |d: &str| json!({ "type": "string", "description": d });
    let mut list = json!([
        { "name": "cortex_list_projects", "description": "List of all Cortex areas, with the ones enabled for you.", "inputSchema": s(json!({}), &[]) },
        { "name": "cortex_project_status", "description": "State of an area: chats, terminals and Sessions with titles and status.", "inputSchema": s(json!({ "projectID": str_("area id") }), &["projectID"]) },
        { "name": "cortex_read_chat", "description": "Reads a chat of an enabled area.", "inputSchema": s(json!({ "projectID": str_("area id"), "chatID": str_("chat id") }), &["projectID", "chatID"]) },
        { "name": "cortex_read_session_diff", "description": "The diff of a Session of an enabled area.", "inputSchema": s(json!({ "sessionID": str_("Session id") }), &["sessionID"]) },
        { "name": "cortex_start_session", "description": "Starts a Session (worktree + agent) in an enabled area. It waits for the user's approval, except in “Full access”.", "inputSchema": s(json!({ "projectID": str_("area id"), "prompt": str_("the task for the agent"), "agent": str_("agent from the registry (claude, codex, qwen, gemini, grok, custom)") }), &["projectID", "prompt"]) },
        { "name": "cortex_open_terminal", "description": "Opens a terminal in an enabled area (in a Session's worktree, unless “Full access”).", "inputSchema": s(json!({ "projectID": str_("area id"), "program": str_("shell or an agent"), "workspace": str_("Session id, or empty for the main folder") }), &["projectID", "program"]) },
        { "name": "cortex_send_to_chat", "description": "Writes in a chat of an enabled area (without chatID it opens a new one).", "inputSchema": s(json!({ "projectID": str_("area id"), "chatID": str_("chat id (optional)"), "text": str_("the message") }), &["projectID", "text"]) },
        { "name": "cortex_merge_session", "description": "Merges a ready Session (only “Approve for me” for your Sessions, or “Full access”).", "inputSchema": s(json!({ "sessionID": str_("Session id") }), &["sessionID"]) },
        { "name": "cortex_propose", "description": "Proposes an action on an enabled area to the user: creates an Attention item with Approve/Reject.", "inputSchema": s(json!({ "projectID": str_("area id"), "action": str_("what you propose"), "reason": str_("why") }), &["projectID", "action", "reason"]) },
        { "name": "cortex_handoff", "description": "Hands a task to another bot (by name or id).", "inputSchema": s(json!({ "toBot": str_("bot name or id"), "text": str_("the task"), "title": str_("short title"), "projectID": str_("area id (optional)") }), &["toBot", "text"]) },
        { "name": "cortex_task_reply", "description": "Closes a received task with its result.", "inputSchema": s(json!({ "taskID": str_("task id"), "result": str_("the result") }), &["taskID", "result"]) },
        { "name": SET_CHAT_FULL, "description": "Only in “Full access”: sets a chat to Full (the same tools as a terminal claude; the user's Claude Code settings decide permissions). With projectID and chatID: an area chat of an enabled area (never an Ask chat; on the area's main folder only if the user already confirmed Full there). Without projectID: your own chat (this one, or chatID). The chat shows who set it.", "inputSchema": s(json!({ "projectID": str_("area id (empty: your own chat)"), "chatID": str_("chat id (optional for your own chat: this one)") }), &[]) },
        { "name": "cortex_remember", "description": "Adds one thing to your MEMORY.md (or proposes it, if the user approves).", "inputSchema": s(json!({ "text": str_("what to remember") }), &["text"]) },
        { "name": RUN_CHECK, "description": "Runs a check the area's repo declares in .cortex/checks.json (by name only: never a command), in the area folder or in a Session's worktree. Returns {check, status, steps, testsPassed, testsFailed, durationMs}. In “Ask” it is a proposal; in “Accept edits” and “Approve for me” it runs inside Sessions only.", "inputSchema": s(json!({ "projectID": str_("area id"), "sessionID": str_("Session id (optional: empty for the area folder)"), "check": str_("name of a check declared in .cortex/checks.json") }), &["projectID", "check"]) }
    ]);
    // T18d: knowledge search and read, scoped to the enabled areas.
    if let Some(a) = list.as_array_mut() {
        a.extend(crate::search::tools::tool_defs());
    }
    list
}

impl McpHandler for McpServer {
    fn handle_line(&self, line: &str) -> Option<String> {
        McpServer::handle_line(self, line)
    }
}

impl McpServer {
    /// T34 (M3): the bot for this call: the turn's planned settings, lowered by the current file
    /// (a mode lowered, an area disabled, a pause or an archive since then count), never raised by
    /// it: a change made to `bot.json` during the turn (by the user or by the turn itself) never
    /// widens what the turn may do.
    fn bot(&self) -> CortexResult<BotConfig> {
        crate::owned::verify(&self.store.gate().path());
        let now = self.store.get(&self.bot_id)?;
        let Some(p) = &self.planned else {
            return Ok(now);
        };
        let mut b = p.clone();
        b.permission_mode = b.permission_mode.min(now.permission_mode);
        b.enabled_projects.retain(|a| {
            now.enabled_projects
                .iter()
                .any(|x| x.eq_ignore_ascii_case(a))
        });
        b.allowed_handoff_to.retain(|a| {
            now.allowed_handoff_to
                .iter()
                .any(|x| x == "*" || x.eq_ignore_ascii_case(a))
        });
        b.paused |= now.paused;
        b.archived |= now.archived;
        Ok(b)
    }

    fn dir(&self) -> CortexResult<PathBuf> {
        self.store.dir(&self.bot_id)
    }

    fn project_known(&self, id: &str) -> Result<HostProject, ToolError> {
        self.host
            .projects()
            .into_iter()
            .find(|p| p.id.eq_ignore_ascii_case(id))
            .ok_or_else(|| ToolError(format!("Unknown area: {id}.")))
    }

    /// A JSON-RPC line: the answer (if it is a request) as a line.
    pub fn handle_line(&self, line: &str) -> Option<String> {
        rpc_line(
            line,
            "Cortex tools: read the state of the areas and act only on the enabled ones, within the limits of your mode; search and read their knowledge with cortex_search and cortex_read.",
            tool_list,
            |name, args| self.call(name, args).map_err(|ToolError(t)| t),
        )
    }

    /// T18d: `cortex_search` / `cortex_read` on the bot's enabled areas, logged with sizes only.
    fn knowledge_call(&self, bot: &BotConfig, name: &str, args: &Value) -> ToolResult {
        let index = self
            .host
            .knowledge()
            .ok_or_else(|| ToolError("Knowledge search is not available right now.".into()))?;
        let known: Vec<crate::search::tools::AreaName> = self
            .host
            .projects()
            .into_iter()
            .map(|p| crate::search::tools::AreaName {
                id: p.id.to_uppercase(),
                name: p.name,
            })
            .collect();
        let scope = crate::search::tools::Scope {
            enabled: known
                .iter()
                .filter(|a| bot.is_enabled_on(&a.id))
                .map(|a| a.id.clone())
                .collect(),
            known,
        };
        let started = chrono::Utc::now();
        let t0 = std::time::Instant::now();
        let (out, stat) = crate::search::tools::call(&index, &scope, name, args);
        self.host
            .mcp_calls(&[crate::mcp_registry::log::knowledge_call(
                &stat,
                "bot",
                &bot.id,
                started,
                t0.elapsed().as_millis() as u64,
                out.is_ok(),
            )]);
        out.map_err(ToolError)
    }

    /// A `cortex_*` tool, with the project and mode checks.
    fn call(&self, name: &str, args: &Value) -> ToolResult {
        let bot = self.bot()?;
        if bot.paused || bot.archived {
            return Err(ToolError(
                "The bot is paused or archived: no action.".into(),
            ));
        }
        match name {
            "cortex_list_projects" => {
                let list: Vec<Value> = self
                    .host
                    .projects()
                    .into_iter()
                    .map(|p| json!({ "id": p.id, "name": p.name, "enabled": bot.is_enabled_on(&p.id), "missing": p.missing }))
                    .collect();
                Ok(serde_json::to_string_pretty(&list).unwrap_or_default())
            }
            "cortex_project_status" => {
                let pid = need(args, &P)?;
                let p = self.project_known(pid)?;
                let mut v = self.host.project_status(&p.id)?;
                if let Some(o) = v.as_object_mut() {
                    o.insert("enabled".into(), json!(bot.is_enabled_on(&p.id)));
                }
                Ok(serde_json::to_string_pretty(&v).unwrap_or_default())
            }
            "cortex_read_chat" => {
                let pid = need(args, &P)?;
                let cid = need(args, &["chatID", "chatId", "chat_id"])?;
                let p = self.project_known(pid)?;
                self.gate(&bot, ActionKind::ReadContent, &p.id, name, args, "")?;
                let v = self.host.read_chat(&p.id, cid)?;
                Ok(serde_json::to_string_pretty(&v).unwrap_or_default())
            }
            "cortex_read_session_diff" => {
                let sid = need(args, &["sessionID", "sessionId", "session_id"])?;
                let pid = self
                    .host
                    .session_project(sid)
                    .ok_or_else(|| ToolError("Session not found.".into()))?;
                self.gate(&bot, ActionKind::ReadContent, &pid, name, args, "")?;
                let v = self.host.session_diff(sid)?;
                Ok(serde_json::to_string_pretty(&v).unwrap_or_default())
            }
            "cortex_start_session" => {
                let pid = need(args, &P)?;
                let prompt = need(args, &["prompt"])?;
                let p = self.project_known(pid)?;
                let what = format!("start a Session in {}: {}", p.name, one_line(prompt));
                if let Some(r) =
                    self.gate(&bot, ActionKind::StartSession, &p.id, name, args, &what)?
                {
                    return Ok(r);
                }
                self.do_start_session(&bot, &p.id, args)
            }
            "cortex_open_terminal" => {
                let pid = need(args, &P)?;
                let program = need(args, &["program"])?;
                let ws = arg(args, &["workspace", "sessionID", "sessionId"]);
                let p = self.project_known(pid)?;
                if let Some(s) = ws {
                    if self
                        .host
                        .session_project(s)
                        .is_none_or(|sp| !sp.eq_ignore_ascii_case(&p.id))
                    {
                        return Err(ToolError(
                            "Refused: the Session is not from this area.".into(),
                        ));
                    }
                }
                let what = format!(
                    "Terminal “{program}”{}",
                    if ws.is_some() {
                        " in the worktree"
                    } else {
                        " in the main folder"
                    }
                );
                if let Some(r) = self.gate(
                    &bot,
                    ActionKind::OpenTerminal { main: ws.is_none() },
                    &p.id,
                    name,
                    args,
                    &what,
                )? {
                    return Ok(r);
                }
                let id = self.host.open_terminal(&bot, &p.id, program, ws)?;
                Ok(format!("Terminal opened: {id}"))
            }
            "cortex_send_to_chat" => {
                let pid = need(args, &P)?;
                let text = need(args, &["text", "testo"])?;
                let cid = arg(args, &["chatID", "chatId", "chat_id"]);
                let p = self.project_known(pid)?;
                let writes_main = match cid {
                    Some(c) => self.host.chat_writes_main(&p.id, c)?,
                    // A new chat is born in the main folder with the project's defaults: if Bash is on
                    // there, it writes like a chat in Edit.
                    None => self.host.new_chat_writes_main(&p.id),
                };
                let what = format!("Message in chat: {}", one_line(text));
                if let Some(r) = self.gate(
                    &bot,
                    ActionKind::SendToChat { writes_main },
                    &p.id,
                    name,
                    args,
                    &what,
                )? {
                    return Ok(r);
                }
                let id = self.host.send_to_chat(&bot, &p.id, cid, text)?;
                Ok(format!("Message sent in the chat {id}"))
            }
            "cortex_merge_session" => {
                let sid = need(args, &["sessionID", "sessionId", "session_id"])?;
                let pid = self
                    .host
                    .session_project(sid)
                    .ok_or_else(|| ToolError("Session not found.".into()))?;
                let own = self
                    .store
                    .state(&bot.id)
                    .launched_sessions
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case(sid));
                let what = format!("Merge the Session {sid}");
                if let Some(r) = self.gate(
                    &bot,
                    ActionKind::MergeSession { own },
                    &pid,
                    name,
                    args,
                    &what,
                )? {
                    return Ok(r);
                }
                let commit = self.host.merge_session(sid)?;
                self.merged_notice(&bot, &pid, sid, &commit);
                Ok(format!("Session merged: {commit}"))
            }
            "cortex_propose" => {
                let pid = need(args, &P)?;
                let action = need(args, &["action", "azione"])?;
                // `motivo`, `testo`, `esito`: the argument names before T13a, still accepted.
                let reason = need(args, &["reason", "motivo"])?;
                let p = self.project_known(pid)?;
                match decide(
                    bot.permission_mode,
                    ActionKind::Propose,
                    bot.is_enabled_on(&p.id),
                ) {
                    Decision::Deny(why) => Err(ToolError(format!("Refused: {why}"))),
                    _ => {
                        let (id, _) = self.propose(&bot, &p.id, None, json!({}), action, reason)?;
                        Ok(format!(
                            "Proposal created ({id}): the user will see it in Attention."
                        ))
                    }
                }
            }
            "cortex_handoff" => {
                let to = need(args, &["toBot", "to", "bot"])?;
                let text = need(args, &["text", "testo"])?;
                let target = self
                    .store
                    .find(to)
                    .ok_or_else(|| ToolError(format!("No bot is called “{to}”.")))?;
                if target.archived {
                    return Err(ToolError(format!("The bot “{}” is archived.", target.name)));
                }
                let allowed = bot.allowed_handoff_to.iter().any(|a| {
                    a == "*"
                        || a.eq_ignore_ascii_case(&target.id)
                        || a.eq_ignore_ascii_case(&target.name)
                });
                if !allowed {
                    return Err(ToolError(format!(
                        "Refused: you cannot hand tasks to “{}”.",
                        target.name
                    )));
                }
                // No delegation towards someone who can do more: a bot in «Ask» does not make one in
                // «Full access» act on its behalf.
                if target.permission_mode > bot.permission_mode {
                    return Err(ToolError(format!(
                        "Refused: “{}” works in “{}”, with wider permissions than yours (“{}”). \
                         Propose it to the user with cortex_propose.",
                        target.name,
                        target.permission_mode.label(),
                        bot.permission_mode.label()
                    )));
                }
                // Nor towards a bot working on projects the sender does not have.
                let foreign = target
                    .enabled_projects
                    .iter()
                    .any(|p| !bot.is_enabled_on(p));
                if foreign {
                    return Err(ToolError(format!(
                        "Refused: “{}” is enabled on areas that are not yours.",
                        target.name
                    )));
                }
                let project = arg(args, &P);
                if let Some(p) = project {
                    let p = self.project_known(p)?;
                    if !bot.is_enabled_on(&p.id) {
                        return Err(ToolError(format!(
                            "Refused: {}",
                            "The area is not enabled for this bot: no work outside the enabled areas."
                        )));
                    }
                }
                let task = self.tasks.create(
                    Party::bot(&bot.id),
                    &target.id,
                    arg(args, &["title", "titolo"]).unwrap_or(""),
                    text,
                    project,
                    self.chain_parent
                        .as_deref()
                        .or(self.current_task.as_deref()),
                )?;
                self.host.task_created(&task);
                Ok(format!("Task {} handed to “{}”.", task.id, target.name))
            }
            "cortex_task_reply" => {
                let tid = need(args, &["taskID", "taskId", "task_id"])?;
                let result = need(args, &["result", "esito"])?;
                let task = self.tasks.get(tid)?;
                if !task.to.is_bot(&bot.id) {
                    return Err(ToolError("Refused: the task is not yours.".into()));
                }
                if task.status == TaskStatus::Queued {
                    self.tasks.transition(tid, TaskStatus::Running, None)?;
                }
                let done = self
                    .tasks
                    .transition(tid, TaskStatus::Done, Some(result.into()))?;
                self.host.task_replied(&done);
                Ok(format!("Task {} closed.", done.id))
            }
            crate::search::tools::SEARCH | crate::search::tools::READ => {
                self.knowledge_call(&bot, name, args)
            }
            RUN_CHECK => self.run_check_call(&bot, args),
            SET_CHAT_FULL => self.set_chat_full_call(&bot, args),
            "cortex_remember" => {
                let text = need(args, &["text", "testo"])?;
                Ok(
                    match memory::remember(&self.store, &self.hub, &bot, text)? {
                        memory::RememberOutcome::Pending { .. } => {
                            "Pending: the user approves the things to remember.".into()
                        }
                        memory::RememberOutcome::Written { .. } => "Written in MEMORY.md.".into(),
                        memory::RememberOutcome::Duplicate => "You already remembered it.".into(),
                    },
                )
            }
            _ => Err(ToolError(format!("Unknown tool: {name}"))),
        }
    }

    /// T33b: `cortex_set_chat_full`. Only «Full access»; an area chat only in an enabled area; the
    /// store refuses Ask chats, the Cortex chat, another bot's chat, and keeps the mode on a main
    /// folder the user has not confirmed. A change is written in the chat and in the bot's log.
    fn set_chat_full_call(&self, bot: &BotConfig, args: &Value) -> ToolResult {
        if bot.permission_mode != PermissionMode::FullAccess {
            return Err(ToolError(format!(
                "Refused: only a bot in “Full access” sets Full; you are in “{}”.",
                bot.permission_mode.label()
            )));
        }
        let cid = arg(args, &CHAT);
        let (outcome, place) = match arg(args, &P) {
            Some(pid) => {
                let p = self.project_known(pid)?;
                full_by_bot(bot, Some(&p.id)).map_err(|w| ToolError(format!("Refused: {w}.")))?;
                let cid = cid.ok_or_else(|| {
                    ToolError(
                        "The argument “chatID” is missing: Full is set on an existing area chat."
                            .into(),
                    )
                })?;
                (
                    self.host.set_chat_full(bot, &p.id, cid)?,
                    format!("the chat {} of the area {}", cid.to_uppercase(), p.name),
                )
            }
            None => {
                let own = cid.map(str::to_string).or_else(|| self.chat_id.clone()).ok_or_else(|| {
                    ToolError("Refused: without projectID Full is for your own chat, and this turn is not answering in one.".into())
                })?;
                full_by_bot(bot, None).map_err(|w| ToolError(format!("Refused: {w}.")))?;
                (
                    self.host.set_own_chat_full(bot, &own)?,
                    format!("your chat {}", own.to_uppercase()),
                )
            }
        };
        match outcome {
            crate::chat::store::BotFullOutcome::Set { from } => {
                let text = format!(
                    "# {} · chat mode\n\n- Run: `{}`\n- Mode {} → Full on {place}, set by the bot (`{SET_CHAT_FULL}`, “Full access”).\n",
                    bot.name,
                    self.run_id,
                    from.short_label()
                );
                let now = chrono::Utc::now();
                let _ = self.store.write_log(
                    &bot.id,
                    &new_id(),
                    &super::schedule::local_day(now),
                    &text,
                );
                Ok(format!(
                    "Full set on {place} (it was {}): its next turn runs in Full.",
                    from.short_label()
                ))
            }
            crate::chat::store::BotFullOutcome::Already => Ok(format!("{place} is already Full.")),
            crate::chat::store::BotFullOutcome::NeedsConfirmation(why) => {
                Err(ToolError(format!("Refused: {why}")))
            }
        }
    }

    /// T20b: `cortex_run_check`, logged in the MCP call log whatever the outcome (never the output):
    /// a refusal and a failed check are `ok: false`, a proposal and a passing check `ok: true`.
    fn run_check_call(&self, bot: &BotConfig, args: &Value) -> ToolResult {
        let started = chrono::Utc::now();
        let t0 = std::time::Instant::now();
        let out = self.run_check_inner(bot, args);
        let area = self
            .project_known(arg(args, &P).unwrap_or(""))
            .map(|p| p.id)
            .unwrap_or_default();
        self.host.mcp_calls(&[crate::mcp_registry::log::cortex_call(
            RUN_CHECK,
            &area,
            "bot",
            &bot.id,
            started,
            t0.elapsed().as_millis() as u64,
            matches!(out, Ok((_, true))),
        )]);
        out.map(|(text, _)| text)
    }

    /// Arguments, area, Session, declared check, then the mode. `(text, ok)`.
    fn run_check_inner(&self, bot: &BotConfig, args: &Value) -> Result<(String, bool), ToolError> {
        check_args(args)?;
        let pid = need(args, &P)?;
        let check = need(args, &["check"])?;
        let sid = arg(args, &SID);
        let p = self.project_known(pid)?;
        if !bot.is_enabled_on(&p.id) {
            return Err(ToolError(format!(
                "Refused: {}",
                "The area is not enabled for this bot: no work outside the enabled areas."
            )));
        }
        if let Some(s) = sid {
            if self
                .host
                .session_project(s)
                .is_none_or(|sp| !sp.eq_ignore_ascii_case(&p.id))
            {
                return Err(ToolError(
                    "Refused: the Session is not from this area.".into(),
                ));
            }
        }
        let manifest = crate::checks::load_manifest(Path::new(&p.root_path))
            .map_err(|e| ToolError(format!("Refused: {e}")))?;
        let def = manifest.get(check).cloned().ok_or_else(|| {
            ToolError(format!(
                "Refused: the check “{check}” is not declared in {} of {}. Declared: {}.",
                crate::checks::MANIFEST,
                p.name,
                if manifest.is_empty() {
                    "none".to_string()
                } else {
                    manifest.keys().cloned().collect::<Vec<_>>().join(", ")
                }
            ))
        })?;
        // Only the validated arguments go into a proposal, plus what the check is now (written by
        // Cortex, shown in the Attention): Approve runs it only if the manifest still says the same.
        let mut clean = json!({ "projectID": p.id, "check": check, DECLARED: def });
        if let Some(s) = sid {
            clean["sessionID"] = json!(s.to_uppercase());
        }
        let what = format!(
            "run the check “{check}” in {}{}",
            p.name,
            if sid.is_some() {
                " (Session worktree)"
            } else {
                " (area folder)"
            }
        );
        if let Some(r) = self.gate(
            bot,
            ActionKind::RunCheck {
                in_session: sid.is_some(),
            },
            &p.id,
            RUN_CHECK,
            &clean,
            &what,
        )? {
            return Ok((r, true));
        }
        let report = self
            .host
            .run_check(bot, &p.id, sid, check, &def)
            .map_err(|e| ToolError(format!("Refused: {}", e.message())))?;
        let ok = report.status == crate::checks::CheckStatus::Ok;
        Ok((
            serde_json::to_string_pretty(&report).unwrap_or_default(),
            ok,
        ))
    }

    /// Project and mode: `Ok(None)` = go ahead, `Ok(Some(text))` = it became a proposal, `Err` =
    /// refused.
    fn gate(
        &self,
        bot: &BotConfig,
        kind: ActionKind,
        project_id: &str,
        tool: &str,
        args: &Value,
        what: &str,
    ) -> Result<Option<String>, ToolError> {
        match decide(bot.permission_mode, kind, bot.is_enabled_on(project_id)) {
            Decision::Allow => Ok(None),
            Decision::Deny(why) => Err(ToolError(format!("Refused: {why}"))),
            Decision::Propose(why) => {
                let (id, created) =
                    self.propose(bot, project_id, Some(tool), args.clone(), what, &why)?;
                Ok(Some(pending_text(&id, created, &why)))
            }
        }
    }

    fn do_start_session(&self, bot: &BotConfig, project_id: &str, args: &Value) -> ToolResult {
        self.start_session_for(bot, project_id, args, self.current_task.as_deref())
    }

    /// Starts the Session (started by the bot) and links it to `task`, if any.
    fn start_session_for(
        &self,
        bot: &BotConfig,
        project_id: &str,
        args: &Value,
        task: Option<&str>,
    ) -> ToolResult {
        let prompt = need(args, &["prompt"])?;
        let sid = self
            .host
            .start_session(bot, project_id, prompt, arg(args, &["agent"]))?;
        self.store
            .update_state(&bot.id, |s| s.launched_sessions.push(sid.clone()))?;
        if let Some(t) = task {
            let _ = self.tasks.add_link(t, "session", &sid);
        }
        Ok(format!("Session started: {sid}"))
    }

    /// A merge done by the bot: informational Attention with the diff to review (§6.2).
    fn merged_notice(&self, bot: &BotConfig, project_id: &str, session_id: &str, commit: &str) {
        self.hub.attentions.raise(
            Attention::new(
                AttentionKind::Info,
                AttentionSource::new(SourceType::Session, &format!("{session_id}:unita")),
                &format!("“{}” merged a Session", bot.name),
                &format!(
                    "Merge commit {commit}: review the diff; until you push it can be undone."
                ),
            )
            .project(project_id)
            .bot(&bot.id),
        );
    }

    /// A proposal: on disk (to run it with Approve) and as an Attention. `(id, created)`: the same
    /// proposal still pending is returned, not duplicated.
    fn propose(
        &self,
        bot: &BotConfig,
        project_id: &str,
        tool: Option<&str>,
        arguments: Value,
        action: &str,
        reason: &str,
    ) -> CortexResult<(String, bool)> {
        let dir = self.dir()?;
        let _one = self.store.files_lock();
        let mut f = proposals(&dir);
        let key = dedupe_key(tool, &arguments, action);
        if let Some(p) = f.items.iter().find(|p| {
            p.status == ProposalStatus::Pending
                && p.project_id.eq_ignore_ascii_case(project_id)
                && p.tool.as_deref() == tool
                && dedupe_key(p.tool.as_deref(), &p.arguments, &p.action) == key
        }) {
            return Ok((p.id.clone(), false));
        }
        let p = Proposal {
            id: new_id(),
            project_id: project_id.to_uppercase(),
            tool: tool.map(String::from),
            arguments,
            action: action.chars().take(400).collect(),
            reason: reason.chars().take(400).collect(),
            status: ProposalStatus::Pending,
            created_at: super::store::secs_now(),
            outcome: None,
            task_id: self.current_task.clone(),
        };
        let id = p.id.clone();
        f.items.push(p.clone());
        save_proposals(&self.store, &dir, f)?;
        raise_proposal(&self.hub, bot, &p);
        Ok((id, true))
    }
}

/// What makes two pending proposals the same (T12): for a Session the project (compared by the
/// caller), the full prompt and the agent; for the other tools the action text.
fn dedupe_key(tool: Option<&str>, args: &Value, action: &str) -> String {
    match tool {
        Some("cortex_start_session") => format!(
            "{}\u{1f}{}",
            arg(args, &["prompt"]).unwrap_or(""),
            arg(args, &["agent"]).unwrap_or("claude").to_lowercase()
        ),
        // T20b: the same check in another Session is another proposal.
        Some(RUN_CHECK) => format!(
            "{}\u{1f}{}",
            arg(args, &["check"]).unwrap_or(""),
            arg(args, &SID).unwrap_or("").to_uppercase()
        ),
        _ => action.to_string(),
    }
}

/// The tool result of a proposal (T12): JSON, also sent as `structuredContent`.
fn pending_text(id: &str, created: bool, why: &str) -> String {
    let message = if created {
        format!(
            "Not done yet: {why} Proposal {id} created: the user sees it in Cortex › Attention \
             with Approve and Reject. Tell the user and stop; do not call the tool again."
        )
    } else {
        format!(
            "Already waiting for approval as proposal {id}: nothing new was created. Tell the \
             user and stop; do not call the tool again."
        )
    };
    serde_json::to_string_pretty(&json!({
        "status": PENDING_APPROVAL,
        "proposalId": id,
        "created": created,
        "message": message,
    }))
    .unwrap_or_default()
}

fn one_line(s: &str) -> String {
    let l = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if l.chars().count() > 80 {
        format!("{}…", l.chars().take(80).collect::<String>())
    } else {
        l
    }
}

/// The reason and, for a proposal with a tool, **all** the arguments Approve will run: the title shows
/// only the start.
fn proposal_detail(p: &Proposal) -> String {
    if p.tool.as_deref() == Some("cortex_start_session") {
        return format!(
            "Agent: {}. {}\n\nPrompt:\n{}",
            arg(&p.arguments, &["agent"]).unwrap_or("claude"),
            p.reason,
            arg(&p.arguments, &["prompt"]).unwrap_or("")
        );
    }
    match &p.tool {
        Some(tool) => format!(
            "{}\n\nOn Approve: {tool}\n{}",
            p.reason,
            serde_json::to_string_pretty(&p.arguments).unwrap_or_default()
        ),
        None => p.reason.clone(),
    }
}

/// T12: «Reviewer wants to start a Session in alfa: fix the tests».
fn proposal_title(bot: &BotConfig, p: &Proposal) -> String {
    match p.tool.as_deref() {
        Some("cortex_start_session") => format!("{} wants to {}", bot.name, p.action),
        _ => format!("“{}” proposes: {}", bot.name, p.action),
    }
}

pub fn raise_proposal(hub: &Hub, bot: &BotConfig, p: &Proposal) {
    hub.attentions.raise(
        Attention::new(
            AttentionKind::BotProposal,
            AttentionSource::new(SourceType::Bot, &p.id),
            &proposal_title(bot, p),
            &proposal_detail(p),
        )
        .project(&p.project_id)
        .bot(&bot.id)
        .quiet(bot.disturb != Disturb::All)
        .actions(&[
            AttentionAction::Approve,
            AttentionAction::Reject,
            AttentionAction::Open,
        ]),
    );
}

/// Approves or rejects a proposal (from the Attention). Approve runs the proposed action with the bot's
/// permissions, **without** the mode's limit (you approved it), but always only on a project that is
/// still enabled.
pub fn decide_proposal(
    server: &McpServer,
    proposal_id: &str,
    approve: bool,
) -> CortexResult<Proposal> {
    let bot = server.bot()?;
    let dir = server.dir()?;
    // First the decision is marked on disk (under the lock), then it runs outside the lock: the same
    // proposal does not start twice and a turn writing proposals meanwhile is not lost.
    let p = {
        let _one = server.store.files_lock();
        let mut f = proposals(&dir);
        let p = f
            .items
            .iter_mut()
            .find(|p| p.id.eq_ignore_ascii_case(proposal_id))
            .ok_or_else(|| CortexError::NotFound("Proposal not found.".into()))?;
        if p.status != ProposalStatus::Pending {
            return Ok(p.clone());
        }
        if !approve {
            p.status = ProposalStatus::Rejected;
            // T12: what the bot reads among its decided proposals in its next turn.
            p.outcome = Some(match p.tool.as_deref() {
                Some("cortex_start_session") => {
                    "Rejected by the user: no Session was started.".into()
                }
                _ => "Rejected by the user.".into(),
            });
        } else if !bot.is_enabled_on(&p.project_id) {
            p.status = ProposalStatus::Failed;
            p.outcome = Some("The area is no longer enabled for the bot.".into());
        } else {
            p.status = ProposalStatus::Approved;
            p.outcome = Some("Running…".into());
        }
        let out = p.clone();
        save_proposals(&server.store, &dir, f)?;
        if !approve || out.status == ProposalStatus::Failed {
            return Ok(out);
        }
        out
    };
    let mut p = p;
    if p.tool.as_deref() == Some(RUN_CHECK) {
        approved_check(server, &bot, &dir, p.clone());
        return Ok(p);
    }
    {
        let args = p.arguments.clone();
        let outcome: Result<String, ToolError> = match p.tool.as_deref() {
            None => Ok("Approved.".into()),
            // Linked to the task the bot was working on when it proposed.
            Some("cortex_start_session") => {
                server.start_session_for(&bot, &p.project_id, &args, p.task_id.as_deref())
            }
            Some("cortex_open_terminal") => server
                .host
                .open_terminal(
                    &bot,
                    &p.project_id,
                    arg(&args, &["program"]).unwrap_or("shell"),
                    arg(&args, &["workspace", "sessionID", "sessionId"]),
                )
                .map(|id| format!("Terminal opened: {id}"))
                .map_err(Into::into),
            Some("cortex_send_to_chat") => server
                .host
                .send_to_chat(
                    &bot,
                    &p.project_id,
                    arg(&args, &["chatID", "chatId", "chat_id"]),
                    arg(&args, &["text", "testo"]).unwrap_or(""),
                )
                .map(|id| format!("Message sent in the chat {id}"))
                .map_err(Into::into),
            Some("cortex_merge_session") => {
                let sid = arg(&args, &["sessionID", "sessionId", "session_id"])
                    .unwrap_or("")
                    .to_string();
                server
                    .host
                    .merge_session(&sid)
                    .map(|c| format!("Session merged: {c}"))
                    .map_err(Into::into)
            }
            Some(other) => Err(ToolError(format!("Action cannot be run: {other}"))),
        };
        match outcome {
            Ok(o) => {
                p.status = ProposalStatus::Approved;
                p.outcome = Some(o);
            }
            Err(ToolError(e)) => {
                p.status = ProposalStatus::Failed;
                p.outcome = Some(e);
            }
        }
    }
    let _one = server.store.files_lock();
    let mut f = proposals(&dir);
    if let Some(x) = f.items.iter_mut().find(|x| x.id == p.id) {
        *x = p.clone();
    }
    save_proposals(&server.store, &dir, f)?;
    Ok(p)
}

/// T20b: an approved `cortex_run_check` runs off the approval's thread (a check may take up to an
/// hour): the proposal stays «Running…», then gets the one-line result, and an informational
/// Attention says how it went. The bot reads the outcome among its decided proposals.
fn approved_check(server: &McpServer, bot: &BotConfig, dir: &Path, p: Proposal) {
    let (store, hub, host) = (
        Arc::clone(&server.store),
        Arc::clone(&server.hub),
        Arc::clone(&server.host),
    );
    let (bot, dir) = (bot.clone(), dir.to_path_buf());
    std::thread::spawn(move || {
        let args = &p.arguments;
        let check = arg(args, &["check"]).unwrap_or("").to_string();
        let sid = arg(args, &SID).map(str::to_string);
        let root = host
            .projects()
            .into_iter()
            .find(|x| x.id.eq_ignore_ascii_case(&p.project_id))
            .map(|x| x.root_path);
        let started = chrono::Utc::now();
        let t0 = std::time::Instant::now();
        let result: Result<crate::checks::CheckReport, String> = (|| {
            let root = root.ok_or_else(|| "The area no longer exists.".to_string())?;
            let manifest = crate::checks::load_manifest(Path::new(&root))?;
            let def = manifest
                .get(&check)
                .ok_or_else(|| format!("The check “{check}” is no longer declared."))?;
            let approved = args
                .get(DECLARED)
                .and_then(|d| serde_json::from_value::<crate::checks::CheckDef>(d.clone()).ok());
            if approved.as_ref() != Some(def) {
                return Err(format!(
                    "The check “{check}” changed in {} after the proposal: it did not run. The bot \
                     can propose it again.",
                    crate::checks::MANIFEST
                ));
            }
            if let Some(s) = sid.as_deref() {
                if host
                    .session_project(s)
                    .is_none_or(|sp| !sp.eq_ignore_ascii_case(&p.project_id))
                {
                    return Err("The Session is not from this area.".into());
                }
            }
            host.run_check(&bot, &p.project_id, sid.as_deref(), &check, def)
                .map_err(|e| e.message().to_string())
        })();
        host.mcp_calls(&[crate::mcp_registry::log::cortex_call(
            RUN_CHECK,
            &p.project_id,
            "bot",
            &bot.id,
            started,
            t0.elapsed().as_millis() as u64,
            result
                .as_ref()
                .is_ok_and(|r| r.status == crate::checks::CheckStatus::Ok),
        )]);
        let (status, outcome, title) = match &result {
            Ok(r) => (
                ProposalStatus::Approved,
                r.one_line(),
                format!("“{}” ran the check “{check}”", bot.name),
            ),
            Err(e) => (
                ProposalStatus::Failed,
                e.clone(),
                format!("The check “{check}” of “{}” did not run", bot.name),
            ),
        };
        {
            let _one = store.files_lock();
            let mut f = proposals(&dir);
            if let Some(x) = f.items.iter_mut().find(|x| x.id == p.id) {
                x.status = status;
                x.outcome = Some(outcome.clone());
            }
            let _ = save_proposals(&store, &dir, f);
        }
        hub.attentions.raise(
            Attention::new(
                AttentionKind::Info,
                AttentionSource::new(SourceType::Bot, &format!("{}:check", p.id)),
                &title,
                &outcome,
            )
            .project(&p.project_id)
            .bot(&bot.id)
            .quiet(bot.disturb != Disturb::All),
        );
    });
}

/* ---------- Turn socket and relay ---------- */

/// A turn's socket: it exists only as long as this value does.
pub struct TurnServer {
    pub socket: PathBuf,
    pub config: PathBuf,
    pub token: String,
    stop: Arc<AtomicBool>,
    pub calls: Arc<Mutex<Vec<String>>>,
    /// T31b: `tools/call` requests being answered right now (the watchdog counts them as activity).
    pub in_flight: Arc<AtomicUsize>,
    /// T33b: the `--settings` file of a bot's own Full chat turn (removed with the turn).
    pub settings: Option<PathBuf>,
}

/// Where to put socket and configuration: `<data>/.run/` if the path is short (Unix sockets have a
/// limit of ~104 bytes), otherwise the user's temporary folder. Folder `0700`.
pub fn run_dir(data_dir: &Path) -> PathBuf {
    let candidate = data_dir.join(".run");
    if candidate.as_os_str().len() < 60 {
        candidate
    } else {
        std::env::temp_dir().join("cortex-mcp")
    }
}

/// The turn's folder is ours and only ours: no symlinks, `chmod 0700` succeeded (only the owner can)
/// and mode read back. Otherwise the turn does not start.
fn private_dir(dir: &Path) -> CortexResult<()> {
    let refuse = |why: &str| {
        Err(CortexError::InvalidData(format!(
            "Turn folder {} not safe: {why}.",
            dir.display()
        )))
    };
    let meta = std::fs::symlink_metadata(dir).map_err(|e| CortexError::io("turn folder", &e))?;
    if !meta.is_dir() {
        return refuse("not a folder");
    }
    if fs_safety::make_private_dir(dir).is_err() {
        return refuse("not owned by the user");
    }
    let meta = std::fs::symlink_metadata(dir).map_err(|e| CortexError::io("turn folder", &e))?;
    if !fs_safety::is_private(&meta, dir) {
        return refuse("open to others");
    }
    Ok(())
}

impl TurnServer {
    /// T33b: writes the `--settings` file of a bot's own Full chat turn next to the turn's MCP
    /// configuration (same private folder, removed with the turn): only permission rules for the
    /// bot's own MCP servers (`allow`: `cortex` and its granted ones; `deny`: the write tools of a
    /// read-only grant). Everything else is the user's Claude Code settings, as in a terminal.
    pub fn write_full_settings(
        &mut self,
        allow: &[String],
        deny: &[String],
        deny_write: &[String],
    ) -> CortexResult<PathBuf> {
        let path = self.config.with_extension("settings.json");
        let text = full_settings_json(allow, deny, deny_write).to_string();
        let mut f = fs_safety::open_private(
            &path,
            fs_safety::PrivateOpen {
                create_new: true,
                no_follow: true,
                ..Default::default()
            },
        )
        .map_err(|e| CortexError::io("turn settings", &e))?;
        self.settings = Some(path.clone());
        f.write_all(text.as_bytes())
            .map_err(|e| CortexError::io("turn settings", &e))?;
        Ok(path)
    }

    pub fn start<H: McpHandler + 'static>(
        run_dir: &Path,
        relay: &Path,
        server: Arc<H>,
    ) -> CortexResult<TurnServer> {
        Self::start_with(run_dir, relay, server, &serde_json::Map::new())
    }

    /// T18b: the turn's configuration also lists `extra` servers (granted MCPs, values only as
    /// `${…}` placeholders), written **before** `cortex`, which stays the last entry of the line.
    pub fn start_with<H: McpHandler + 'static>(
        run_dir: &Path,
        relay: &Path,
        server: Arc<H>,
        extra: &serde_json::Map<String, Value>,
    ) -> CortexResult<TurnServer> {
        let server: Arc<dyn McpHandler> = server;
        std::fs::create_dir_all(run_dir).map_err(|e| CortexError::io("turn folder", &e))?;
        private_dir(run_dir)?;
        let short = new_id().replace('-', "")[..12].to_lowercase();
        let socket = run_dir.join(format!("{short}.sock"));
        let config = run_dir.join(format!("{short}.json"));
        let token = new_id();
        let listener =
            UnixListener::bind(&socket).map_err(|e| CortexError::io("turn socket", &e))?;
        let _ = fs_safety::make_private_file(&socket);
        // The turn's MCP configuration, compact and in a fixed order.
        let q = |s: &str| serde_json::to_string(s).unwrap_or_default();
        let before: String = extra
            .iter()
            .filter(|(k, _)| k.as_str() != SERVER_NAME)
            .map(|(k, v)| format!("{}:{},", q(k), v))
            .collect();
        let text = format!(
            "{{\"mcpServers\":{{{before}\"{SERVER_NAME}\":{{\"type\":\"stdio\",\"command\":{},\"args\":[{},{}],\"env\":{{\"{TOKEN_ENV}\":{}}}}}}}}}",
            q(&relay.to_string_lossy()),
            q(RELAY_FLAG),
            q(&socket.to_string_lossy()),
            q(&token)
        );
        let write_config = || -> std::io::Result<()> {
            let mut f = fs_safety::open_private(
                &config,
                fs_safety::PrivateOpen {
                    create_new: true,
                    ..Default::default()
                },
            )?;
            f.write_all(text.as_bytes())
        };
        if let Err(e) = write_config() {
            let _ = std::fs::remove_file(&socket);
            return Err(CortexError::io("turn MCP configuration", &e));
        }
        let stop = Arc::new(AtomicBool::new(false));
        let calls = Arc::new(Mutex::new(vec![]));
        let in_flight = Arc::new(AtomicUsize::new(0));
        let (stop2, token2, calls2) = (Arc::clone(&stop), token.clone(), Arc::clone(&calls));
        let busy2 = Arc::clone(&in_flight);
        std::thread::Builder::new()
            .name("mcp-turno".into())
            .spawn(move || {
                for conn in listener.incoming() {
                    if stop2.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(conn) = conn else { continue };
                    let (server, token, calls, busy) = (
                        Arc::clone(&server),
                        token2.clone(),
                        Arc::clone(&calls2),
                        Arc::clone(&busy2),
                    );
                    std::thread::spawn(move || serve(conn, server.as_ref(), &token, &calls, &busy));
                }
            })
            .map_err(|e| CortexError::io("MCP server thread", &e))?;
        Ok(TurnServer {
            socket,
            config,
            token,
            stop,
            calls,
            in_flight,
            settings: None,
        })
    }
}

impl Drop for TurnServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wake the blocked `accept`, then remove socket and configuration.
        let _ = UnixStream::connect(&self.socket);
        let _ = std::fs::remove_file(&self.socket);
        let _ = std::fs::remove_file(&self.config);
        if let Some(f) = &self.settings {
            let _ = std::fs::remove_file(f);
        }
    }
}

/// A connection: first line = the turn's token, then JSON-RPC line by line.
fn serve(
    conn: UnixStream,
    server: &dyn McpHandler,
    token: &str,
    calls: &Mutex<Vec<String>>,
    in_flight: &AtomicUsize,
) {
    let Ok(mut out) = conn.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(conn);
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return;
    }
    let ok = serde_json::from_str::<Value>(first.trim())
        .ok()
        .and_then(|v| {
            v.get("cortexToken")
                .and_then(|t| t.as_str())
                .map(|t| t == token)
        })
        .unwrap_or(false);
    if !ok {
        return;
    }
    for line in reader.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let mut call = false;
        if let Ok(v) = serde_json::from_str::<Value>(&line) {
            if v.get("method").and_then(|m| m.as_str()) == Some("tools/call") {
                call = true;
                let name = v
                    .pointer("/params/name")
                    .and_then(|n| n.as_str())
                    .unwrap_or("")
                    .to_string();
                if let Ok(mut c) = calls.lock() {
                    c.push(name);
                }
            }
        }
        // T31b: a call being answered keeps the turn alive (the watchdog sees it in flight).
        if call {
            in_flight.fetch_add(1, Ordering::SeqCst);
        }
        let answer = server.handle_line(&line);
        if call {
            in_flight.fetch_sub(1, Ordering::SeqCst);
        }
        if let Some(resp) = answer {
            if out
                .write_all(resp.as_bytes())
                .and_then(|_| out.write_all(b"\n"))
                .and_then(|_| out.flush())
                .is_err()
            {
                break;
            }
        }
    }
}

/// `cortex-tauri --cortex-mcp <socket>`: the stdio relay Claude Code starts. Returns the exit code. No
/// window, no data folder: only bytes back and forth.
pub fn relay_main(args: &[String]) -> i32 {
    let Some(sock) = args
        .iter()
        .position(|a| a == RELAY_FLAG)
        .and_then(|i| args.get(i + 1))
    else {
        eprintln!("usage: {RELAY_FLAG} <socket>");
        return 2;
    };
    let token = std::env::var(TOKEN_ENV).unwrap_or_default();
    let Ok(mut stream) = UnixStream::connect(sock) else {
        eprintln!("Cortex MCP server not reachable (has the turn ended?)");
        return 1;
    };
    if stream
        .write_all(format!("{}\n", json!({ "cortexToken": token })).as_bytes())
        .is_err()
    {
        return 1;
    }
    let Ok(mut up) = stream.try_clone() else {
        return 1;
    };
    std::thread::spawn(move || {
        let mut stdin = std::io::stdin().lock();
        let mut buf = [0u8; 16 * 1024];
        loop {
            match stdin.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if up.write_all(&buf[..n]).is_err() {
                        break;
                    }
                }
            }
        }
        let _ = up.shutdown(std::net::Shutdown::Write);
    });
    let mut stdout = std::io::stdout().lock();
    let mut buf = [0u8; 16 * 1024];
    loop {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if stdout
                    .write_all(&buf[..n])
                    .and_then(|_| stdout.flush())
                    .is_err()
                {
                    break;
                }
            }
        }
    }
    0
}
