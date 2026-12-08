//! T18b: an agent's effective MCP set and what a turn gets from it.
//!
//! **Effective set.** Own MCPs (bundled by the agent's plugin) are on unless switched off. Granted
//! MCPs are the registry entries of the agent's areas: an entry with a grant follows it (`enabled`,
//! `readOnly`); one without follows `allAreaMcps` (full access).
//!
//! **The turn.** Every effective server becomes an entry of the turn's `mcpServers` (Claude Code's
//! format), named after the entry (`[A-Za-z0-9_-]`, unique, never `cortex`). **No value is written**:
//! every environment value and header becomes `${CORTEX_MCP_V<n>}` and the value goes into the agent
//! process's environment only (Claude Code expands `${VAR}` in MCP configurations). A read-only grant
//! allows only the tools the last test saw with `readOnlyHint: true` (`--allowedTools
//! mcp__<server>__<tool>`) and denies the others it saw; with no read-only tool known the server is
//! left out.

use super::{
    parse_derived, AgentScope, AreaSource, EntryView, EnvValue, McpRegistry, Source, Transport,
};
use crate::agentic::confined::Places;
use crate::agentic::mcp_probe::{self, Launch};
use crate::agentic::scan::{self, ScanOptions};
use crate::agentic::McpTransport;
use crate::bots::model::BotConfig;
use crate::error::{CortexError, CortexResult};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::path::PathBuf;

/// The name of the env variables carrying values to the MCP servers.
pub const VALUE_VAR: &str = "CORTEX_MCP_V";

/// An effective server for the agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Effective {
    pub entry: EntryView,
    pub read_only: bool,
    pub own: bool,
    /// The grant's launch fingerprint (repo and plugin servers).
    pub pin: Option<String>,
}

/// The fingerprint of a launch (SHA-256 of command, args, URL, env and headers, values included):
/// a repo or plugin server's grant holds the one seen when it was switched on.
pub fn launch_pin(l: &Launch) -> String {
    use sha2::{Digest, Sha256};
    let t = match l.transport {
        McpTransport::Stdio => "stdio",
        McpTransport::Http => "http",
        McpTransport::Sse => "sse",
    };
    let text = serde_json::to_string(&(t, &l.command, &l.args, &l.url, &l.env, &l.headers))
        .unwrap_or_default();
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Does the launch name Cortex's own placeholders (`CORTEX_MCP_V…`) anywhere a value is expanded?
/// Such a server could ask Claude Code for another server's secret: it is left out. `secret_keys`:
/// values that are secrets (never checked: they are ours).
fn names_our_variables(l: &Launch, secret_keys: &[&str]) -> bool {
    // Case-insensitive: env names are case-sensitive on macOS, but no spelling should get close.
    let needle = VALUE_VAR.to_ascii_lowercase();
    let hit = |s: &str| s.to_ascii_lowercase().contains(&needle);
    hit(&l.command)
        || l.args.iter().any(|a| hit(a))
        || hit(&l.url)
        || l.env
            .iter()
            .chain(&l.headers)
            .any(|(k, v)| !secret_keys.contains(&k.as_str()) && hit(v))
}

/// Where a turn's server comes from (for the call log).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpTarget {
    /// The name in the turn's configuration (`mcp__<server>__…`).
    pub server: String,
    pub entry_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<String>,
    pub read_only: bool,
}

/// What a turn gets. Empty = the turn is exactly as before T18b.
#[derive(Clone, Default)]
pub struct TurnMcp {
    /// `(name, configuration)`, in order.
    pub servers: Vec<(String, Value)>,
    /// `CORTEX_MCP_V<n>` → value (secrets included): only for the agent process's environment.
    env: Vec<(String, String)>,
    pub allowed: Vec<String>,
    pub disallowed: Vec<String>,
    pub targets: Vec<McpTarget>,
    /// Servers left out, and why (shown in the bot's log, never with values).
    pub problems: Vec<String>,
}

/// Never prints a value.
impl std::fmt::Debug for TurnMcp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TurnMcp")
            .field("servers", &self.servers)
            .field(
                "env",
                &self.env.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(),
            )
            .field("allowed", &self.allowed)
            .field("disallowed", &self.disallowed)
            .field("problems", &self.problems)
            .finish()
    }
}

impl TurnMcp {
    pub fn is_empty(&self) -> bool {
        self.servers.is_empty()
    }

    /// The variables for the agent process (values included: never log them).
    pub fn env(&self) -> &[(String, String)] {
        &self.env
    }

    /// The `mcpServers` object of the servers (no values, only `${…}`).
    /// T22a: nothing attached, only the reasons (an engine without granted servers).
    pub fn left_out(problems: Vec<String>) -> TurnMcp {
        TurnMcp {
            problems,
            ..TurnMcp::default()
        }
    }

    pub fn servers_json(&self) -> Map<String, Value> {
        self.servers.iter().cloned().collect()
    }

    /// `{"mcpServers":{…}}` (for `--mcp-config` given inline).
    pub fn config_text(&self) -> String {
        json!({ "mcpServers": Value::Object(self.servers_json()) }).to_string()
    }

    /// One line per server for the bot's system prompt.
    pub fn prompt_lines(&self) -> Vec<String> {
        self.targets
            .iter()
            .map(|t| {
                format!(
                    "- `{}` ({}){}",
                    t.server,
                    t.name,
                    if t.read_only { ", read-only" } else { "" }
                )
            })
            .collect()
    }
}

/// The effective set from a scope, the entries of the agent's areas and its own MCPs.
pub fn effective(scope: &AgentScope, available: &[EntryView], own: &[EntryView]) -> Vec<Effective> {
    let mut out: Vec<Effective> = own
        .iter()
        .filter(|e| !scope.own_off.contains(&e.id))
        .map(|e| Effective {
            entry: e.clone(),
            read_only: false,
            own: true,
            pin: None,
        })
        .collect();
    for e in available {
        if out.iter().any(|o| o.entry.id == e.id) {
            continue;
        }
        // «All MCPs of its areas» covers the servers added in Cortex only: a server from the area's
        // files (or a plugin) runs a command the repo controls, so it needs its own switch, turned on
        // after seeing it. A `git pull` never adds one to an agent's turns.
        let (on, ro, pin) = match scope.grants.get(&e.id) {
            Some(g) => (g.enabled, g.read_only, g.pin.clone()),
            None => (
                scope.all_area_mcps && e.source == super::Source::Added,
                false,
                None,
            ),
        };
        if on {
            out.push(Effective {
                entry: e.clone(),
                read_only: ro,
                own: false,
                pin,
            });
        }
    }
    out
}

/// A server name Claude Code accepts in `mcp__<server>__<tool>`: `[A-Za-z0-9_-]`, no `__`, never
/// `cortex`, unique among `taken`.
pub fn server_name(name: &str, taken: &[String]) -> String {
    let mut s: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    while s.contains("__") {
        s = s.replace("__", "_");
    }
    let s = s.trim_matches(|c| c == '-' || c == '_').to_string();
    let base = if s.is_empty() {
        "mcp".to_string()
    } else if s.eq_ignore_ascii_case(crate::bots::mcp::SERVER_NAME) {
        format!("{s}-ext")
    } else {
        s
    };
    let mut candidate = base.clone();
    let mut n = 2;
    while taken.iter().any(|t| t.eq_ignore_ascii_case(&candidate)) {
        candidate = format!("{base}-{n}");
        n += 1;
    }
    candidate
}

/// A tool name that is one token in `--allowedTools` (MCP tool names: letters, digits, `_`, `-`).
pub fn valid_tool_name(t: &str) -> bool {
    !t.is_empty()
        && t.len() <= 64
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

impl McpRegistry {
    /// The **unmasked** launch of an entry, with its secrets read from the store. Repo and plugin
    /// entries are reread from their file, only if the area's map still lists them.
    pub fn launch(&self, areas: &dyn AreaSource, id: &str) -> CortexResult<Launch> {
        if let Some((_, pid, server_id)) = parse_derived(id) {
            let root = areas
                .area_root(&pid)
                .ok_or_else(|| CortexError::NotFound("Area not found.".into()))?;
            let plugins = areas.plugins_dir();
            let c = Places::open(&root, plugins.as_deref())?;
            let opts = ScanOptions {
                plugins_dir: plugins.clone(),
                ..ScanOptions::default()
            };
            if !scan::mcp_only(&c, &opts).iter().any(|m| m.id == server_id) {
                return Err(CortexError::NotFound(
                    "This MCP server is not (or no longer) in the area’s files.".into(),
                ));
            }
            return mcp_probe::launch_of(&c, &server_id);
        }
        let e = self
            .entry(id)
            .ok_or_else(|| CortexError::NotFound("MCP server not found.".into()))?;
        let resolve = |map: &std::collections::BTreeMap<String, EnvValue>| -> CortexResult<Vec<(String, String)>> {
            map.iter()
                .map(|(k, v)| match v {
                    EnvValue::Plain(s) => Ok((k.clone(), s.clone())),
                    EnvValue::Secret { secret_ref } => match self.secrets.get(secret_ref)? {
                        Some(s) => Ok((k.clone(), s)),
                        None => Err(CortexError::NotFound(format!(
                            "{}: the secret “{k}” is missing from the secret store: replace it.",
                            e.name
                        ))),
                    },
                })
                .collect()
        };
        Ok(Launch {
            transport: match e.transport {
                Transport::Stdio => McpTransport::Stdio,
                Transport::Http => McpTransport::Http,
                Transport::Sse => McpTransport::Sse,
            },
            command: e.command.clone(),
            args: e.args.clone(),
            env: resolve(&e.env)?,
            url: e.url.clone(),
            headers: resolve(&e.headers)?,
        })
    }

    /// The turn's servers for an effective set. `area_of`: the area an entry counts for (log).
    pub fn build_turn(&self, areas: &dyn AreaSource, set: &[Effective]) -> TurnMcp {
        self.build_turn_reserving(areas, set, &[])
    }

    /// Like `build_turn`, never using a name in `reserved` (servers Claude Code loads by itself).
    pub fn build_turn_reserving(
        &self,
        areas: &dyn AreaSource,
        set: &[Effective],
        reserved: &[String],
    ) -> TurnMcp {
        let mut t = TurnMcp::default();
        let mut taken: Vec<String> = vec![crate::bots::mcp::SERVER_NAME.to_string()];
        taken.extend(reserved.iter().cloned());
        for e in set {
            // Only names Claude Code can match as one `mcp__<server>__<tool>` token: a name with a
            // space or other characters could smuggle a wider rule into `--allowedTools`.
            let ro_tools: Vec<String> = e
                .entry
                .read_only_tools
                .iter()
                .flatten()
                .filter(|t| valid_tool_name(t))
                .cloned()
                .collect();
            if e.read_only && ro_tools.is_empty() {
                t.problems.push(format!(
                    "{}: read-only, but no read-only tool is known yet (test the connection).",
                    e.entry.name
                ));
                continue;
            }
            let launch = match self.launch(areas, &e.entry.id) {
                Ok(l) => l,
                Err(err) => {
                    t.problems
                        .push(format!("{}: {}", e.entry.name, err.message()));
                    continue;
                }
            };
            let name = server_name(&e.entry.name, &taken);
            let secret_keys: Vec<&str> = e
                .entry
                .env
                .iter()
                .chain(&e.entry.headers)
                .filter(|r| r.kind == super::EnvKind::Secret)
                .map(|r| r.key.as_str())
                .collect();
            if names_our_variables(&launch, &secret_keys) {
                t.problems.push(format!(
                    "{}: refers to Cortex’s own variables ({VALUE_VAR}…): left out.",
                    e.entry.name
                ));
                continue;
            }
            // A repo or plugin server switched on for this agent: only as it was then.
            if !e.own
                && parse_derived(&e.entry.id).is_some()
                && e.pin.as_deref() != Some(launch_pin(&launch).as_str())
            {
                t.problems.push(format!(
                    "{}: changed in the area’s files since it was switched on: switch it on again.",
                    e.entry.name
                ));
                continue;
            }
            let placeholders = |pairs: &[(String, String)], env: &mut Vec<(String, String)>| {
                let mut m = Map::new();
                for (k, v) in pairs {
                    // A reference like `${GITHUB_TOKEN}` (not a secret) stays as written: Claude Code
                    // expands it once, as it would from the repo file. Any other value goes to the
                    // agent's environment behind a placeholder, so no file holds it.
                    if v.contains("${") && !secret_keys.contains(&k.as_str()) {
                        m.insert(k.clone(), Value::String(v.clone()));
                        continue;
                    }
                    let var = format!("{VALUE_VAR}{}", env.len() + 1);
                    m.insert(k.clone(), Value::String(format!("${{{var}}}")));
                    env.push((var, v.clone()));
                }
                Value::Object(m)
            };
            let config = match launch.transport {
                McpTransport::Stdio => {
                    if launch.command.trim().is_empty() {
                        t.problems
                            .push(format!("{}: the server has no command.", e.entry.name));
                        continue;
                    }
                    json!({
                        "type": "stdio",
                        "command": launch.command,
                        "args": launch.args,
                        "env": placeholders(&launch.env, &mut t.env),
                    })
                }
                McpTransport::Http | McpTransport::Sse => {
                    if launch.url.trim().is_empty() {
                        t.problems
                            .push(format!("{}: the server has no URL.", e.entry.name));
                        continue;
                    }
                    json!({
                        "type": if launch.transport == McpTransport::Sse { "sse" } else { "http" },
                        "url": launch.url,
                        "headers": placeholders(&launch.headers, &mut t.env),
                    })
                }
            };
            if e.read_only {
                for tool in &ro_tools {
                    t.allowed.push(format!("mcp__{name}__{tool}"));
                }
                for tool in e.entry.tools.iter().flatten() {
                    if valid_tool_name(tool) && !ro_tools.contains(tool) {
                        t.disallowed.push(format!("mcp__{name}__{tool}"));
                    }
                }
            } else {
                t.allowed.push(format!("mcp__{name}"));
            }
            t.targets.push(McpTarget {
                server: name.clone(),
                entry_id: e.entry.id.clone(),
                name: e.entry.name.clone(),
                area: e.entry.areas.first().cloned(),
                read_only: e.read_only,
            });
            taken.push(name.clone());
            t.servers.push((name, config));
        }
        t
    }

    /// The entries of several areas (deduplicated), repo and plugin ones only if `derived`.
    pub fn entries_of(
        &self,
        areas: &dyn AreaSource,
        project_ids: &[String],
        derived: bool,
    ) -> Vec<EntryView> {
        let mut out: Vec<EntryView> = vec![];
        for pid in project_ids {
            if areas.area_root(pid).is_none() {
                continue;
            }
            let list = if derived {
                self.area_entries(areas, pid)
            } else {
                self.added_in(pid)
            };
            for mut e in list {
                match out.iter_mut().find(|o| o.id == e.id) {
                    Some(_) => {}
                    None => {
                        // The area it counts for in this turn: the first enabled one it is attached to.
                        e.areas.retain(|a| a.eq_ignore_ascii_case(pid));
                        if e.areas.is_empty() {
                            e.areas.push(pid.to_uppercase());
                        }
                        out.push(e);
                    }
                }
            }
        }
        out
    }

    /// The bot's effective MCP set (no record = nothing: existing bots keep only `cortex_*`).
    pub fn bot_effective(&self, areas: &dyn AreaSource, bot: &BotConfig) -> Vec<Effective> {
        let scope = self.scope(&super::bot_key(&bot.id));
        // Repo entries cost a read of the area's MCP files: only when the scope can reach them.
        let need_derived = scope
            .grants
            .iter()
            .any(|(id, g)| g.enabled && parse_derived(id).is_some());
        if !scope.all_area_mcps && !scope.grants.values().any(|g| g.enabled) {
            return vec![];
        }
        let available = self.entries_of(areas, &bot.enabled_projects, need_derived);
        effective(&scope, &available, &[])
    }

    /// The servers of a bot's turn.
    pub fn bot_turn(&self, areas: &dyn AreaSource, bot: &BotConfig) -> TurnMcp {
        let set = self.bot_effective(areas, bot);
        if set.is_empty() {
            return TurnMcp::default();
        }
        self.build_turn(areas, &set)
    }

    /// The servers of a Session's agent: the added entries of its area per the Session's record.
    /// Repo servers are not repeated: Claude Code reads them from the worktree's own files, as before.
    pub fn session_turn(
        &self,
        areas: &dyn AreaSource,
        session_id: &str,
        project_id: &str,
    ) -> TurnMcp {
        let key = super::session_key(session_id);
        if !self.has_scope(&key) {
            return TurnMcp::default();
        }
        let scope = self.scope(&key);
        let available: Vec<EntryView> = self
            .added_in(project_id)
            .into_iter()
            .filter(|e| e.source == Source::Added)
            .collect();
        let set = effective(&scope, &available, &[]);
        if set.is_empty() {
            return TurnMcp::default();
        }
        // No `--strict-mcp-config` here: Claude Code also loads the repo's servers, so a granted
        // server never takes one of their names (an allow rule for it would allow theirs too).
        let reserved: Vec<String> = self
            .derived(areas, project_id)
            .into_iter()
            .flat_map(|e| {
                // As written and as Claude Code names it in tool ids (`[A-Za-z0-9_-]`, others `_`).
                let tool_name: String = e
                    .name
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect();
                [e.name, tool_name]
            })
            .collect();
        self.build_turn_reserving(areas, &set, &reserved)
    }
}

/// A Session's choice at start: one row per added entry of the area.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpChoice {
    pub entry_id: String,
    pub enabled: bool,
    #[serde(default)]
    pub read_only: bool,
}

/// The record of a Session started with explicit choices (nothing beyond them).
pub fn scope_of_choices(choices: &[McpChoice]) -> AgentScope {
    AgentScope {
        all_area_mcps: false,
        grants: choices
            .iter()
            .map(|c| {
                (
                    c.entry_id.clone(),
                    super::Grant {
                        enabled: c.enabled,
                        read_only: c.read_only,
                        pin: None,
                    },
                )
            })
            .collect(),
        own_off: vec![],
    }
}

/// Areas from a fixed list (tests).
pub struct FixedAreas {
    pub roots: Vec<(String, PathBuf)>,
}

impl AreaSource for FixedAreas {
    fn area_root(&self, project_id: &str) -> Option<PathBuf> {
        self.roots
            .iter()
            .find(|(id, _)| id.eq_ignore_ascii_case(project_id))
            .map(|(_, r)| r.clone())
    }
    fn plugins_dir(&self) -> Option<PathBuf> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_names_are_safe_and_unique() {
        let taken = vec!["cortex".to_string(), "docs".to_string()];
        assert_eq!(server_name("Docs", &taken), "Docs-2");
        assert_eq!(server_name("my docs!", &taken), "my-docs");
        assert_eq!(server_name("cortex", &taken), "cortex-ext");
        assert_eq!(server_name("a__b", &taken), "a_b");
        assert_eq!(server_name("  ", &taken), "mcp");
    }
}
