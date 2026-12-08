//! T18b: the MCP registry's commands (Knowledge › MCP servers, bot settings, Agents view, Session
//! start, Settings › MCP) and the app's glue: where the areas are, the Sessions' hook, the call log of
//! chat turns.

use crate::agentic::mcp_probe::McpProbe;
use crate::agentic::scan::{self, ScanOptions};
use crate::agentic::Origin;
use crate::chat::store::McpTurnCalls;
use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use crate::mcp_registry::log::{self as mcp_log, CallFilter, McpCall, McpLog};
use crate::mcp_registry::scope::{self, McpChoice, McpTarget, TurnMcp};
use crate::mcp_registry::{
    self, AgentOrigin, AreaSource, EntryInput, EntryView, McpRegistry, Policy, Source,
};
use crate::sessions::store::SessionMcpHook;
use crate::{blocking, projects, AppState};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;

/* ---------- Glue ---------- */

/// The areas of `projects.json` (a missing folder counts as unknown).
pub struct AppAreas {
    pub gate: Arc<WriteGate>,
}

impl AreaSource for AppAreas {
    fn area_root(&self, project_id: &str) -> Option<PathBuf> {
        projects::load(&self.gate.path(), false)
            .projects
            .into_iter()
            .find(|p| p.id.eq_ignore_ascii_case(project_id) && !p.missing)
            .map(|p| PathBuf::from(p.root_path))
    }
    fn plugins_dir(&self) -> Option<PathBuf> {
        scan::app_plugins_dir()
    }
}

/// The Sessions' hook: the choices at start become the Session's record; Claude turns get them.
pub struct AppSessionMcp {
    pub registry: Arc<McpRegistry>,
    pub areas: Arc<AppAreas>,
}

impl SessionMcpHook for AppSessionMcp {
    fn writable(&self) -> CortexResult<()> {
        self.registry.writable()
    }
    fn record(&self, session_id: &str, choices: &[McpChoice]) -> CortexResult<()> {
        self.registry.set_scope(
            &mcp_registry::session_key(session_id),
            scope::scope_of_choices(choices),
        )
    }
    fn turn(&self, session_id: &str, project_id: &str) -> TurnMcp {
        self.registry
            .session_turn(self.areas.as_ref(), session_id, project_id)
    }
}

/// Claude Code's name for a server in tool ids (`[A-Za-z0-9_-]`, others `_`).
fn claude_server_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// The chats' call log: bot chats carry their targets; area chats map the server names to the area's
/// repo servers (the `.mcp.json` ones a chat loads).
pub fn chat_call_sink(
    registry: Arc<McpRegistry>,
    areas: Arc<AppAreas>,
    log: Arc<McpLog>,
) -> crate::chat::store::McpCallSink {
    Arc::new(move |t: McpTurnCalls| {
        let calls = if t.bot_mode {
            mcp_log::attribute(&t.calls, "bot", &t.owner_id, None, &t.targets)
        } else {
            let targets: Vec<McpTarget> = registry
                .derived(areas.as_ref(), &t.owner_id)
                .into_iter()
                .map(|e| McpTarget {
                    server: claude_server_name(&e.name),
                    entry_id: e.id,
                    name: e.name,
                    area: Some(t.owner_id.to_uppercase()),
                    read_only: false,
                })
                .collect();
            mcp_log::attribute(&t.calls, "chat", &t.chat_id, Some(&t.owner_id), &targets)
        };
        let _ = log.append(&calls);
    })
}

/* ---------- Views ---------- */

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryView {
    pub project_id: String,
    pub entries: Vec<EntryView>,
    pub policy: Policy,
    /// `keychain`, `file`, `memory` or `unavailable`.
    pub secret_store: String,
    pub writable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeRow {
    pub entry: EntryView,
    pub enabled: bool,
    pub read_only: bool,
    /// A grant of its own (else it follows `allAreaMcps`).
    pub explicit: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeView {
    pub agent_key: String,
    pub origin: AgentOrigin,
    /// The agent has a record (else: nothing beyond its own MCPs).
    pub recorded: bool,
    pub all_area_mcps: bool,
    pub own: Vec<ScopeRow>,
    pub granted: Vec<ScopeRow>,
    pub areas: Vec<String>,
    pub policy: Policy,
    /// Where the scope takes effect (shown under the list).
    pub applies: String,
    pub writable: bool,
}

fn areas_of(state: &AppState) -> Arc<AppAreas> {
    Arc::new(AppAreas {
        gate: Arc::clone(&state.gate),
    })
}

fn registry_view(state: &AppState, project_id: &str) -> CortexResult<RegistryView> {
    let p = state.project_full(project_id)?;
    let areas = areas_of(state);
    Ok(RegistryView {
        project_id: p.id.to_uppercase(),
        entries: state.mcp.area_entries(areas.as_ref(), &p.id),
        policy: state.mcp.policy(),
        secret_store: state.mcp.secrets().kind().into(),
        writable: state.gate.writable(),
        warning: state.mcp.warning.lock().ok().and_then(|w| w.clone()),
    })
}

/// The agent's areas, own MCPs, origin, whether repo/plugin servers count, where its scope applies.
type AgentContext = (Vec<String>, Vec<EntryView>, AgentOrigin, bool, String);

fn agent_context(state: &AppState, key: &str) -> CortexResult<AgentContext> {
    let areas = areas_of(state);
    if let Some(bot) = key.strip_prefix("bot:") {
        let b = state.bots.store.get(bot)?;
        return Ok((
            b.enabled_projects
                .iter()
                .map(|p| p.to_uppercase())
                .collect(),
            vec![],
            AgentOrigin::Own,
            true,
            "The bot’s turns get these servers besides cortex_* (calls are logged).".into(),
        ));
    }
    if let Some(sid) = key.strip_prefix("session:") {
        let pid = state
            .sessions
            .session(sid)
            .map(|s| s.project_id)
            .ok_or_else(|| CortexError::NotFound("Session not found.".into()))?;
        return Ok((
            vec![pid.to_uppercase()],
            vec![],
            AgentOrigin::Own,
            false,
            "Claude Code Sessions get these servers at every turn; other agents keep their own configuration."
                .into(),
        ));
    }
    if let Some(rest) = key.strip_prefix("agent:") {
        let (pid, path) = rest
            .split_once(':')
            .ok_or_else(|| CortexError::InvalidData("Invalid agent.".into()))?;
        let p = state.project_full(pid)?;
        let opts = ScanOptions::for_app(false);
        let map = scan::scan(std::path::Path::new(&p.root_path), &p.id, &opts)?;
        let agent = map
            .agents
            .iter()
            .find(|a| a.path == path)
            .ok_or_else(|| CortexError::NotFound("Agent not found.".into()))?;
        let marketplace = agent.origin == Origin::Marketplace || agent.plugin.is_some();
        let own: Vec<EntryView> = match &agent.plugin {
            Some(plugin) => state
                .mcp
                .derived(areas.as_ref(), &p.id)
                .into_iter()
                .filter(|e| e.source == Source::Plugin && e.plugin.as_deref() == Some(plugin))
                .collect(),
            None => vec![],
        };
        return Ok((
            vec![p.id.to_uppercase()],
            own,
            if marketplace {
                AgentOrigin::Marketplace
            } else {
                AgentOrigin::Own
            },
            true,
            "Recorded for this agent. Pipeline steps still run without MCP servers.".into(),
        ));
    }
    Err(CortexError::InvalidData("Invalid agent.".into()))
}

/// The launch fingerprint of a repo or plugin server as its file says now (`None`: not readable).
fn current_pin(state: &AppState, areas: &dyn AreaSource, id: &str) -> Option<String> {
    state
        .mcp
        .launch(areas, id)
        .ok()
        .map(|l| scope::launch_pin(&l))
}

fn scope_view(state: &AppState, key: &str) -> CortexResult<ScopeView> {
    if !mcp_registry::valid_agent_key(key) {
        return Err(CortexError::InvalidData("Invalid agent.".into()));
    }
    let (area_ids, own, origin, derived, applies) = agent_context(state, key)?;
    let areas = areas_of(state);
    let scope = state.mcp.scope(key);
    let available: Vec<EntryView> = state
        .mcp
        .entries_of(areas.as_ref(), &area_ids, derived)
        .into_iter()
        .filter(|e| !own.iter().any(|o| o.id == e.id))
        .collect();
    let granted = available
        .into_iter()
        .map(|e| {
            let g = scope.grants.get(&e.id).cloned();
            // A repo or plugin server changed in its file since it was switched on: shown off (the
            // turn leaves it out until it is switched on again).
            let stale = g.as_ref().is_some_and(|g| {
                g.enabled
                    && e.source != Source::Added
                    && current_pin(state, areas.as_ref(), &e.id) != g.pin
            });
            ScopeRow {
                // As `scope::effective`: «all area MCPs» covers added servers only.
                enabled: !stale
                    && g.as_ref()
                        .map(|g| g.enabled)
                        .unwrap_or(scope.all_area_mcps && e.source == Source::Added),
                read_only: g.as_ref().map(|g| g.read_only).unwrap_or(false),
                explicit: g.is_some(),
                entry: e,
            }
        })
        .collect();
    let own = own
        .into_iter()
        .map(|e| ScopeRow {
            enabled: !scope.own_off.contains(&e.id),
            read_only: false,
            explicit: scope.own_off.contains(&e.id),
            entry: e,
        })
        .collect();
    Ok(ScopeView {
        agent_key: key.to_string(),
        origin,
        recorded: state.mcp.has_scope(key),
        all_area_mcps: scope.all_area_mcps,
        own,
        granted,
        areas: area_ids,
        policy: state.mcp.policy(),
        applies,
        writable: state.gate.writable(),
    })
}

/* ---------- Commands ---------- */

#[tauri::command]
pub async fn mcp_registry(
    project_id: String,
    state: State<'_, AppState>,
) -> CortexResult<RegistryView> {
    registry_view(&state, &project_id)
}

/// T21d (I15 B9): an area can be added to an entry only if its folder is there. An area the entry
/// already had stays while its folder is missing (nothing is lost until it comes back).
pub fn area_allowed(projects: &[projects::Project], kept: &[String], area: &str) -> bool {
    projects
        .iter()
        .find(|p| p.id.eq_ignore_ascii_case(area))
        .is_some_and(|p| !p.missing || kept.iter().any(|k| k.eq_ignore_ascii_case(area)))
}

#[tauri::command]
pub fn mcp_save_entry(input: EntryInput, state: State<'_, AppState>) -> CortexResult<EntryView> {
    let known = crate::projects::load(&state.gate.path(), false).projects;
    let kept = input
        .id
        .as_deref()
        .and_then(|id| state.mcp.entry(id))
        .map(|e| e.areas)
        .unwrap_or_default();
    if let Some(a) = input.areas.iter().find(|a| {
        known.iter().any(|p| p.id.eq_ignore_ascii_case(a)) && !area_allowed(&known, &kept, a)
    }) {
        let name = known
            .iter()
            .find(|p| p.id.eq_ignore_ascii_case(a))
            .map(|p| p.name.clone())
            .unwrap_or_default();
        return Err(CortexError::NotFound(format!(
            "The folder of “{name}” is not found: pick another area."
        )));
    }
    state.mcp.save_entry(input, &|a: &str| {
        known.iter().any(|p| p.id.eq_ignore_ascii_case(a))
    })
}

/// T21d (I15 B3): «Test connection» in the Add/Edit MCP sheet, before saving: the same probe as
/// `mcp_test`, on the form's values, started in the area's folder. Secrets in memory only; nothing
/// is written (see `probe::test_draft`).
#[tauri::command]
pub async fn mcp_test_draft(
    project_id: String,
    input: EntryInput,
    state: State<'_, AppState>,
) -> CortexResult<McpProbe> {
    state.gate.check()?;
    let p = state.project_full(&project_id)?;
    if p.missing {
        return Err(CortexError::NotFound(
            "The area folder is not found: the server cannot start there.".into(),
        ));
    }
    let registry = Arc::clone(&state.mcp);
    let cwd = PathBuf::from(&p.root_path);
    blocking(move || crate::mcp_registry::probe::test_draft(&registry, &input, &cwd)).await
}

#[tauri::command]
pub fn mcp_remove_entry(id: String, state: State<'_, AppState>) -> CortexResult<()> {
    state.mcp.remove_entry(&id)
}

#[tauri::command]
pub fn mcp_attach(
    id: String,
    project_id: String,
    attached: bool,
    state: State<'_, AppState>,
) -> CortexResult<EntryView> {
    let p = state.project_full(&project_id)?;
    if attached && p.missing {
        return Err(CortexError::NotFound(format!(
            "The folder of “{}” is not found: pick another area.",
            p.name
        )));
    }
    state.mcp.attach(&id, &p.id, attached)
}

/// «Test connection»: only on explicit request (the UI asks first). Read-only Cortex starts nothing.
#[tauri::command]
pub async fn mcp_test(
    project_id: String,
    id: String,
    state: State<'_, AppState>,
) -> CortexResult<McpProbe> {
    state.gate.check()?;
    let p = state.project_full(&project_id)?;
    let registry = Arc::clone(&state.mcp);
    let areas = areas_of(&state);
    let cwd = PathBuf::from(&p.root_path);
    blocking(move || crate::mcp_registry::probe::test_entry(&registry, areas.as_ref(), &id, &cwd))
        .await
}

/// T19a: «Test connection» into a read-only snapshot (a Knowledge tab): the same explicit test (the
/// UI asks first, like `mcp_test`), its result written to `knowledge-snapshots/`. With `snapshot_id`
/// it is a Refresh: the same snapshot, rewritten with the new result and time.
#[tauri::command]
pub async fn knowledge_snapshot_mcp(
    project_id: String,
    entry_id: String,
    snapshot_id: Option<String>,
    state: State<'_, AppState>,
) -> CortexResult<crate::knowledge_snapshots::KnowledgeSnapshot> {
    state.gate.check()?;
    let p = state.project_full(&project_id)?;
    let registry = Arc::clone(&state.mcp);
    let areas = areas_of(&state);
    let data = state.gate.path();
    let place = p.id.to_uppercase();
    blocking(move || {
        let name = registry
            .area_entries(areas.as_ref(), &p.id)
            .into_iter()
            .find(|e| e.id == entry_id)
            .map(|e| e.name)
            .ok_or_else(|| CortexError::NotFound("This MCP server is not in the area.".into()))?;
        let cwd = PathBuf::from(&p.root_path);
        let probe =
            crate::mcp_registry::probe::test_entry(&registry, areas.as_ref(), &entry_id, &cwd)?;
        crate::knowledge_snapshots::save(
            &data,
            crate::knowledge_snapshots::mcp_input(&place, &entry_id, &name, &probe, snapshot_id),
        )
    })
    .await
}

#[tauri::command]
pub async fn mcp_scope(agent_key: String, state: State<'_, AppState>) -> CortexResult<ScopeView> {
    scope_view(&state, &mcp_registry::canonical_agent_key(&agent_key))
}

/// The row's own id for an entry the agent can see (`own`: its own MCPs, else the granted ones).
fn row_id(view: &ScopeView, entry_id: &str, own: bool) -> CortexResult<String> {
    let rows = if own { &view.own } else { &view.granted };
    rows.iter()
        .find(|r| r.entry.id.eq_ignore_ascii_case(entry_id))
        .map(|r| r.entry.id.clone())
        .ok_or_else(|| {
            CortexError::NotFound("This MCP server is not available to this agent.".into())
        })
}

#[tauri::command]
pub async fn mcp_set_grant(
    agent_key: String,
    entry_id: String,
    enabled: bool,
    read_only: bool,
    state: State<'_, AppState>,
) -> CortexResult<ScopeView> {
    let key = mcp_registry::canonical_agent_key(&agent_key);
    let id = row_id(&scope_view(&state, &key)?, &entry_id, false)?;
    // A repo or plugin server is granted as its file says now (the user sees that launch).
    let pin = if enabled && mcp_registry::parse_derived(&id).is_some() {
        Some(
            current_pin(&state, areas_of(&state).as_ref(), &id).ok_or_else(|| {
                CortexError::NotFound(
                    "This MCP server is not (or no longer) in the area’s files.".into(),
                )
            })?,
        )
    } else {
        None
    };
    state
        .mcp
        .set_grant_pinned(&key, &id, enabled, read_only, pin)?;
    scope_view(&state, &key)
}

#[tauri::command]
pub async fn mcp_set_own(
    agent_key: String,
    entry_id: String,
    enabled: bool,
    state: State<'_, AppState>,
) -> CortexResult<ScopeView> {
    let key = mcp_registry::canonical_agent_key(&agent_key);
    let id = row_id(&scope_view(&state, &key)?, &entry_id, true)?;
    state.mcp.set_own(&key, &id, enabled)?;
    scope_view(&state, &key)
}

#[tauri::command]
pub fn mcp_policy(state: State<'_, AppState>) -> Policy {
    state.mcp.policy()
}

#[tauri::command]
pub fn mcp_set_policy(policy: Policy, state: State<'_, AppState>) -> CortexResult<Policy> {
    state.mcp.set_policy(policy)
}

#[tauri::command]
pub fn mcp_calls(
    filter: CallFilter,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Vec<McpCall> {
    state.mcp_log.read(&filter, limit.unwrap_or(100))
}
