//! T18b: the MCP registry (`<data>/mcp-registry.json`, new and additive) and each agent's MCP scope.
//!
//! One registry: an MCP server is configured once and attached to areas; bots and Sessions pick from
//! it. Three sources:
//! - **added** in Knowledge › MCP servers › «Add MCP»: stored in the file (secrets only as
//!   `{ "secretRef": … }`, the values in the [`secrets::SecretStore`]);
//! - **repo**: the area's `.mcp.json` and the like, as the agentic map reads them. Not copied into
//!   the file (no env values copied): listed live, read-only, attached to their area;
//! - **plugin**: servers bundled by a plugin enabled in the area (the agent's «own» MCPs).
//!
//! Ids: an added entry has an upper-case UUID; a repo or plugin entry is `repo:<AREA-ID>:<file>#<name>`
//! / `plugin:<AREA-ID>:<file>#<name>`.
//!
//! **Scope.** `agents` maps an agent key (`bot:<ID>`, `session:<ID>`, `agent:<AREA-ID>:<path>`) to its
//! scope: `allAreaMcps` (decided once, from the default policy, when the agent is first registered),
//! one grant per entry (`enabled`, `readOnly`) and the own MCPs switched off. An agent with no record
//! gets nothing beyond its own MCPs: a missing record never widens anything. The policy only decides
//! the record of agents registered from then on.
//!
//! **Migration.** At the first start with a writable data folder and no registry file, the file is
//! written with every existing bot recorded as `allAreaMcps: false`: they keep exactly the tools they
//! had (only `cortex_*`). Nothing else is written; a second start changes nothing.

pub mod log;
pub mod probe;
pub mod scope;
pub mod secrets;

use crate::agentic::confined::Places;
use crate::agentic::mcp_probe::Launch;
use crate::agentic::scan::{self, ScanOptions};
use crate::agentic::McpTransport;
use crate::chat::model::{iso_secs, new_id};
use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use crate::json_io;
use secrets::SecretStore;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

pub const REGISTRY_FILE: &str = "mcp-registry.json";
pub const REGISTRY_VERSION: u32 = 1;
/// At most this many added entries (the file stays small).
pub const MAX_ENTRIES: usize = 200;

/* ---------- On-disk format ---------- */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Transport {
    Stdio,
    Http,
    /// Only repo entries (a `type: "sse"` server).
    Sse,
}

impl From<McpTransport> for Transport {
    fn from(t: McpTransport) -> Self {
        match t {
            McpTransport::Stdio => Transport::Stdio,
            McpTransport::Http => Transport::Http,
            McpTransport::Sse => Transport::Sse,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Added,
    Repo,
    Plugin,
}

/// An environment value (or header): plain text, or a reference to the secret store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum EnvValue {
    Secret {
        #[serde(rename = "secretRef")]
        secret_ref: String,
    },
    Plain(String),
}

/// An entry added in Knowledge (the only kind stored in the file).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub transport: Transport,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub env: BTreeMap<String, EnvValue>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, EnvValue>,
    #[serde(default)]
    pub areas: Vec<String>,
    pub source: Source,
    /// After «Test connection»: the tools with `readOnlyHint: true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_only_tools: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tested_at: Option<String>,
    #[serde(default)]
    pub created_at: String,
}

/// What «Test connection» learned about a repo or plugin entry (they are not stored as entries).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tested {
    pub tools: Vec<String>,
    pub read_only_tools: Vec<String>,
    pub tested_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Grant {
    pub enabled: bool,
    #[serde(default)]
    pub read_only: bool,
    /// Repo and plugin servers: a fingerprint of the launch (command, args, URL, env, headers) when
    /// it was switched on. If the area's file changes it, the grant no longer applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentScope {
    /// Entries of the agent's areas without a grant of their own are granted (full access).
    #[serde(default)]
    pub all_area_mcps: bool,
    #[serde(default)]
    pub grants: BTreeMap<String, Grant>,
    /// Own MCPs (bundled by the agent's plugin) switched off.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own_off: Vec<String>,
}

fn yes() -> bool {
    true
}

/// Settings › MCP: what agents get when they are first registered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Policy {
    /// Agents Francesco creates (bots, Sessions): all MCPs of their areas.
    #[serde(default = "yes")]
    pub own_agents_get_area_mcps: bool,
    /// Marketplace agents: only their own MCPs until granted more.
    #[serde(default)]
    pub marketplace_agents_get_area_mcps: bool,
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            own_agents_get_area_mcps: true,
            marketplace_agents_get_area_mcps: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentOrigin {
    /// Created by Francesco in Cortex (bots, Sessions).
    Own,
    /// Installed from a marketplace (a plugin's agent).
    Marketplace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryFile {
    pub version: u32,
    #[serde(default)]
    pub entries: Vec<Entry>,
    #[serde(default)]
    pub agents: BTreeMap<String, AgentScope>,
    #[serde(default)]
    pub policy: Policy,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tested: BTreeMap<String, Tested>,
}

impl Default for RegistryFile {
    fn default() -> Self {
        RegistryFile {
            version: REGISTRY_VERSION,
            entries: vec![],
            agents: BTreeMap::new(),
            policy: Policy::default(),
            tested: BTreeMap::new(),
        }
    }
}

/* ---------- Agent keys ---------- */

pub fn bot_key(bot_id: &str) -> String {
    format!("bot:{}", bot_id.to_uppercase())
}

pub fn session_key(session_id: &str) -> String {
    format!("session:{}", session_id.to_uppercase())
}

pub fn agent_key(project_id: &str, path: &str) -> String {
    format!("agent:{}:{path}", project_id.to_uppercase())
}

/// Is the key one Cortex knows (`bot:`, `session:`, `agent:`)?
pub fn valid_agent_key(key: &str) -> bool {
    let id_ok = |s: &str| crate::chat::model::is_uuid(s);
    if let Some(b) = key.strip_prefix("bot:") {
        return id_ok(b);
    }
    if let Some(s) = key.strip_prefix("session:") {
        return id_ok(s);
    }
    if let Some(rest) = key.strip_prefix("agent:") {
        return rest
            .split_once(':')
            .is_some_and(|(p, path)| id_ok(p) && !path.is_empty() && path.len() < 1024);
    }
    false
}

/// The stored form of an agent key: ids upper case (as `bot_key`, `session_key`, `agent_key` write
/// them), the path as given.
pub fn canonical_agent_key(key: &str) -> String {
    if let Some(b) = key.strip_prefix("bot:") {
        return bot_key(b);
    }
    if let Some(s) = key.strip_prefix("session:") {
        return session_key(s);
    }
    if let Some((p, path)) = key.strip_prefix("agent:").and_then(|r| r.split_once(':')) {
        return agent_key(p, path);
    }
    key.to_string()
}

/* ---------- Derived (repo / plugin) ids ---------- */

/// `(source, AREA-ID, serverId)` of a repo or plugin entry id.
pub fn parse_derived(id: &str) -> Option<(Source, String, String)> {
    let (kind, rest) = id.split_once(':')?;
    let source = match kind {
        "repo" => Source::Repo,
        "plugin" => Source::Plugin,
        _ => return None,
    };
    let (pid, server) = rest.split_once(':')?;
    (crate::chat::model::is_uuid(pid) && server.contains('#'))
        .then(|| (source, pid.to_uppercase(), server.to_string()))
}

pub fn derived_id(source: Source, project_id: &str, server_id: &str) -> String {
    let kind = if source == Source::Plugin {
        "plugin"
    } else {
        "repo"
    };
    format!("{kind}:{}:{server_id}", project_id.to_uppercase())
}

/* ---------- What the UI sees ---------- */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EnvKind {
    Plain,
    /// In the secret store: never shown again, «Replace» only.
    Secret,
    /// In the repo file: not read for the UI.
    File,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvRowView {
    pub key: String,
    pub kind: EnvKind,
    /// Only for plain values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryView {
    pub id: String,
    pub name: String,
    pub source: Source,
    pub transport: Transport,
    /// The command (added: without arguments; repo: command and arguments with secrets masked).
    pub command: String,
    pub args: Vec<String>,
    pub url: String,
    pub env: Vec<EnvRowView>,
    pub headers: Vec<EnvRowView>,
    pub areas: Vec<String>,
    /// Repo and plugin entries: the file they are read from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
    /// Only added entries are edited here (repo ones in their file).
    pub editable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_only_tools: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tested_at: Option<String>,
}

fn rows(map: &BTreeMap<String, EnvValue>) -> Vec<EnvRowView> {
    map.iter()
        .map(|(k, v)| match v {
            EnvValue::Plain(s) => EnvRowView {
                key: k.clone(),
                kind: EnvKind::Plain,
                value: Some(s.clone()),
            },
            EnvValue::Secret { .. } => EnvRowView {
                key: k.clone(),
                kind: EnvKind::Secret,
                value: None,
            },
        })
        .collect()
}

impl Entry {
    pub fn view(&self) -> EntryView {
        EntryView {
            id: self.id.clone(),
            name: self.name.clone(),
            source: Source::Added,
            transport: self.transport,
            command: self.command.clone(),
            args: self.args.clone(),
            url: self.url.clone(),
            env: rows(&self.env),
            headers: rows(&self.headers),
            areas: self.areas.clone(),
            path: None,
            plugin: None,
            editable: true,
            tools: self.tools.clone(),
            read_only_tools: self.read_only_tools.clone(),
            tested_at: self.tested_at.clone(),
        }
    }

    fn secret_refs(&self) -> Vec<String> {
        self.env
            .values()
            .chain(self.headers.values())
            .filter_map(|v| match v {
                EnvValue::Secret { secret_ref } => Some(secret_ref.clone()),
                _ => None,
            })
            .collect()
    }
}

/* ---------- Input from the «Add MCP» sheet ---------- */

/// A variable (or header) row. `value: None` on a secret row = keep the stored secret.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvInput {
    pub key: String,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub secret: bool,
}

/// Never prints a value (it may be a secret).
impl std::fmt::Debug for EnvInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EnvInput")
            .field("key", &self.key)
            .field("value", &self.value.as_ref().map(|_| "•••"))
            .field("secret", &self.secret)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryInput {
    /// `None` = a new entry.
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    pub transport: Transport,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub env: Vec<EnvInput>,
    #[serde(default)]
    pub headers: Vec<EnvInput>,
    #[serde(default)]
    pub areas: Vec<String>,
}

fn env_key_ok(k: &str) -> bool {
    let mut c = k.chars();
    c.next()
        .is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
        && c.all(|x| x.is_ascii_alphanumeric() || x == '_')
        && k.len() <= 128
}

fn header_ok(k: &str) -> bool {
    !k.is_empty()
        && k.len() <= 128
        && k.chars()
            .all(|x| x.is_ascii_alphanumeric() || matches!(x, '-' | '_'))
}

/* ---------- Where the areas are ---------- */

/// What the registry needs from the app to list repo entries and to launch them.
pub trait AreaSource: Send + Sync {
    /// The area's folder (`None` = unknown area or missing folder).
    fn area_root(&self, project_id: &str) -> Option<PathBuf>;
    /// Claude Code's plugin cache (`None` = not read).
    fn plugins_dir(&self) -> Option<PathBuf>;
}

/* ---------- The store ---------- */

struct Inner {
    file: RegistryFile,
    /// Written by a newer Cortex: read, never written.
    newer: bool,
    exists: bool,
}

pub struct McpRegistry {
    path: PathBuf,
    gate: Arc<WriteGate>,
    secrets: Arc<dyn SecretStore>,
    inner: Mutex<Inner>,
    /// The first problem reading the file (shown in Knowledge).
    pub warning: Mutex<Option<String>>,
}

impl McpRegistry {
    pub fn new(gate: Arc<WriteGate>, secrets: Arc<dyn SecretStore>) -> Arc<Self> {
        let path = gate.path().join(REGISTRY_FILE);
        let mut warning = None;
        let (file, newer, exists) = match std::fs::read(&path) {
            Err(_) => (RegistryFile::default(), false, false),
            Ok(bytes) => match serde_json::from_slice::<serde_json::Value>(&bytes) {
                Ok(v)
                    if v.get("version").and_then(|x| x.as_u64()).unwrap_or(0)
                        > REGISTRY_VERSION as u64 =>
                {
                    warning = Some(
                        "mcp-registry.json is from a newer Cortex: the MCP registry is read-only."
                            .to_string(),
                    );
                    let f = serde_json::from_value::<RegistryFile>(v).unwrap_or_default();
                    (f, true, true)
                }
                Ok(v) => match serde_json::from_value::<RegistryFile>(v) {
                    Ok(f) => (f, false, true),
                    Err(_) => {
                        warning = Some(Self::set_aside(&gate, &path));
                        (RegistryFile::default(), false, false)
                    }
                },
                Err(_) => {
                    warning = Some(Self::set_aside(&gate, &path));
                    (RegistryFile::default(), false, false)
                }
            },
        };
        Arc::new(McpRegistry {
            path,
            gate,
            secrets,
            inner: Mutex::new(Inner {
                file,
                newer,
                exists,
            }),
            warning: Mutex::new(warning),
        })
    }

    /// An unreadable registry goes to a backup next to it (never deleted).
    fn set_aside(gate: &WriteGate, path: &Path) -> String {
        if gate.writable() {
            if let Ok(b) = json_io::move_to_backup(path) {
                return format!(
                    "mcp-registry.json was unreadable: moved to {}.",
                    b.file_name().unwrap_or_default().to_string_lossy()
                );
            }
        }
        "mcp-registry.json is unreadable: the registry starts empty (the file is left as it is)."
            .into()
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn secrets(&self) -> &Arc<dyn SecretStore> {
        &self.secrets
    }

    pub fn file(&self) -> RegistryFile {
        self.inner().file.clone()
    }

    pub fn exists(&self) -> bool {
        self.inner().exists
    }

    pub fn policy(&self) -> Policy {
        self.inner().file.policy
    }

    fn writable_check(&self, inner: &Inner) -> CortexResult<()> {
        self.gate.check()?;
        if inner.newer {
            return Err(CortexError::ReadOnly(
                "mcp-registry.json is from a newer Cortex: the MCP registry is read-only.".into(),
            ));
        }
        Ok(())
    }

    /// Can the registry be changed now (folder writable, file not from a newer Cortex)?
    pub fn writable(&self) -> CortexResult<()> {
        let inner = self.inner();
        self.writable_check(&inner)
    }

    /// Applies `f` to a copy, writes it, keeps it. Nothing changes if the write fails.
    fn mutate<T>(&self, f: impl FnOnce(&mut RegistryFile) -> CortexResult<T>) -> CortexResult<T> {
        let mut inner = self.inner();
        self.writable_check(&inner)?;
        let mut copy = inner.file.clone();
        let out = f(&mut copy)?;
        json_io::write_json_atomic(&self.path, &copy)?;
        inner.file = copy;
        inner.exists = true;
        Ok(out)
    }

    /* ---------- Migration ---------- */

    /// First start of T18b: writes the registry with the existing bots recorded as «no area MCPs».
    /// Idempotent (does nothing if the file exists, is newer, or the folder is read-only). `true` if
    /// it wrote.
    pub fn migrate(&self, bot_ids: &[String]) -> bool {
        let mut inner = self.inner();
        if inner.exists || inner.newer || !self.gate.writable() || self.gate.check().is_err() {
            return false;
        }
        let mut copy = inner.file.clone();
        for b in bot_ids {
            copy.agents.entry(bot_key(b)).or_default();
        }
        if json_io::write_json_atomic(&self.path, &copy).is_err() {
            return false;
        }
        inner.file = copy;
        inner.exists = true;
        true
    }

    /* ---------- Entries ---------- */

    pub fn entry(&self, id: &str) -> Option<Entry> {
        self.inner()
            .file
            .entries
            .iter()
            .find(|e| e.id.eq_ignore_ascii_case(id))
            .cloned()
    }

    pub fn added(&self) -> Vec<Entry> {
        self.inner().file.entries.clone()
    }

    /// Creates or updates an added entry. Secret values go to the secret store first, then the file
    /// gets only their references. `area_ok`: is the area known?
    pub fn save_entry(
        &self,
        input: EntryInput,
        area_ok: &dyn Fn(&str) -> bool,
    ) -> CortexResult<EntryView> {
        let bad = |m: String| Err(CortexError::InvalidData(m));
        {
            let inner = self.inner();
            self.writable_check(&inner)?;
        }
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return bad("Give the MCP server a name.".into());
        }
        if name.chars().count() > 60 {
            return bad("The name is too long (at most 60 characters).".into());
        }
        let (command, url) = match input.transport {
            Transport::Stdio => {
                let c = input.command.trim().to_string();
                if c.is_empty() {
                    return bad("Enter the command that starts the server.".into());
                }
                (c, String::new())
            }
            Transport::Http => {
                let u = input.url.trim().to_string();
                if !(u.starts_with("http://") || u.starts_with("https://"))
                    || u.contains(char::is_whitespace)
                {
                    return bad("Enter the server URL (http:// or https://).".into());
                }
                (String::new(), u)
            }
            Transport::Sse => return bad("SSE servers are read from repo files only.".into()),
        };
        let mut areas: Vec<String> = vec![];
        for a in &input.areas {
            let a = a.to_uppercase();
            if !area_ok(&a) {
                return Err(CortexError::NotFound("Area not found.".into()));
            }
            if !areas.contains(&a) {
                areas.push(a);
            }
        }
        let old = match &input.id {
            Some(id) => Some(self.entry(id).ok_or_else(|| {
                CortexError::NotFound("This MCP server is no longer in the registry.".into())
            })?),
            None => None,
        };
        if old.is_none() && self.inner().file.entries.len() >= MAX_ENTRIES {
            return bad(format!(
                "At most {MAX_ENTRIES} MCP servers in the registry."
            ));
        }
        let id = old.as_ref().map(|o| o.id.clone()).unwrap_or_else(new_id);
        // Values: plain, or secrets (set now, before the file).
        let mut to_set: Vec<(String, String)> = vec![];
        let build = |rows: &[EnvInput],
                     old_map: Option<&BTreeMap<String, EnvValue>>,
                     header: bool,
                     to_set: &mut Vec<(String, String)>|
         -> CortexResult<BTreeMap<String, EnvValue>> {
            let mut out = BTreeMap::new();
            for r in rows {
                let key = r.key.trim().to_string();
                if key.is_empty() && r.value.as_deref().unwrap_or("").is_empty() {
                    continue;
                }
                let ok = if header {
                    header_ok(&key)
                } else {
                    env_key_ok(&key)
                };
                if !ok {
                    return Err(CortexError::InvalidData(if header {
                        format!("“{key}” is not a valid header name.")
                    } else {
                        format!("“{key}” is not a valid variable name (letters, digits, _).")
                    }));
                }
                if out.contains_key(&key) {
                    return Err(CortexError::InvalidData(format!("“{key}” appears twice.")));
                }
                let account = secrets::account(
                    &id,
                    &if header {
                        format!("header:{key}")
                    } else {
                        key.clone()
                    },
                );
                let v = if r.secret {
                    match r.value.as_deref() {
                        Some(v) if !v.is_empty() => {
                            to_set.push((account.clone(), v.to_string()));
                            EnvValue::Secret {
                                secret_ref: account,
                            }
                        }
                        _ => match old_map.and_then(|m| m.get(&key)) {
                            Some(EnvValue::Secret { secret_ref }) => EnvValue::Secret {
                                secret_ref: secret_ref.clone(),
                            },
                            _ => {
                                return Err(CortexError::InvalidData(format!(
                                    "Enter a value for the secret “{key}”."
                                )))
                            }
                        },
                    }
                } else {
                    EnvValue::Plain(r.value.clone().unwrap_or_default())
                };
                out.insert(key, v);
            }
            Ok(out)
        };
        let env = build(&input.env, old.as_ref().map(|o| &o.env), false, &mut to_set)?;
        let headers = if input.transport == Transport::Http {
            build(
                &input.headers,
                old.as_ref().map(|o| &o.headers),
                true,
                &mut to_set,
            )?
        } else {
            BTreeMap::new()
        };
        for (account, value) in &to_set {
            self.secrets.set(account, value)?;
        }
        let entry = Entry {
            id: id.clone(),
            name,
            transport: input.transport,
            command,
            args: if input.transport == Transport::Stdio {
                input.args.iter().map(|a| a.to_string()).collect()
            } else {
                vec![]
            },
            url,
            env,
            headers,
            areas,
            source: Source::Added,
            // A changed launch invalidates what the last test learned.
            read_only_tools: None,
            tools: None,
            tested_at: None,
            created_at: old
                .as_ref()
                .map(|o| o.created_at.clone())
                .unwrap_or_else(|| iso_secs::format(&chrono::Utc::now())),
        };
        // Same launch, same variables and headers, no secret replaced: the test still holds (a new
        // value could change what the server offers or marks read-only).
        let entry = match &old {
            Some(o)
                if o.transport == entry.transport
                    && o.command == entry.command
                    && o.args == entry.args
                    && o.url == entry.url
                    && o.env == entry.env
                    && o.headers == entry.headers
                    && to_set.is_empty() =>
            {
                Entry {
                    read_only_tools: o.read_only_tools.clone(),
                    tools: o.tools.clone(),
                    tested_at: o.tested_at.clone(),
                    ..entry
                }
            }
            _ => entry,
        };
        let saved = entry.clone();
        let editing = old.is_some();
        let written = self.mutate(move |f| {
            match f.entries.iter_mut().find(|e| e.id == saved.id) {
                Some(e) => *e = saved,
                // Removed while the sheet was open: not brought back.
                None if editing => {
                    return Err(CortexError::NotFound(
                        "This MCP server is no longer in the registry.".into(),
                    ))
                }
                None => f.entries.push(saved),
            }
            Ok(())
        });
        if let Err(e) = written {
            for (account, _) in &to_set {
                if !old
                    .as_ref()
                    .is_some_and(|o| o.secret_refs().contains(account))
                {
                    let _ = self.secrets.delete(account);
                }
            }
            return Err(e);
        }
        // Secrets no longer referenced (removed rows, rows made plain) go away.
        if let Some(o) = &old {
            let kept = entry.secret_refs();
            for r in o.secret_refs() {
                if !kept.contains(&r) {
                    let _ = self.secrets.delete(&r);
                }
            }
        }
        Ok(entry.view())
    }

    /// T21d: the launch the «Add/Edit MCP» form describes, before it is saved, and the secret values
    /// in it (to cut them out of the test's result). A secret row without a value keeps the edited
    /// entry's stored secret, read from the store into memory only. Nothing is written.
    pub fn draft_launch(&self, input: &EntryInput) -> CortexResult<(Launch, Vec<String>)> {
        let bad = |m: &str| Err(CortexError::InvalidData(m.into()));
        let (transport, command, url) = match input.transport {
            Transport::Stdio => {
                let c = input.command.trim();
                if c.is_empty() {
                    return bad("Enter the command that starts the server.");
                }
                (McpTransport::Stdio, c.to_string(), String::new())
            }
            Transport::Http => {
                let u = input.url.trim();
                if !(u.starts_with("http://") || u.starts_with("https://"))
                    || u.contains(char::is_whitespace)
                {
                    return bad("Enter the server URL (http:// or https://).");
                }
                (McpTransport::Http, String::new(), u.to_string())
            }
            Transport::Sse => return bad("SSE servers are read from repo files only."),
        };
        let old = input.id.as_deref().and_then(|id| self.entry(id));
        let mut secrets = vec![];
        let mut resolve = |rows: &[EnvInput],
                           old_map: Option<&BTreeMap<String, EnvValue>>|
         -> CortexResult<Vec<(String, String)>> {
            let mut out = vec![];
            for r in rows {
                let key = r.key.trim().to_string();
                if key.is_empty() {
                    continue;
                }
                let value = match (r.secret, r.value.as_deref()) {
                    (_, Some(v)) if !(r.secret && v.is_empty()) => v.to_string(),
                    (true, _) => match old_map.and_then(|m| m.get(&key)) {
                        Some(EnvValue::Secret { secret_ref }) => {
                            self.secrets.get(secret_ref)?.ok_or_else(|| {
                                CortexError::NotFound(format!(
                                    "The secret “{key}” is missing: enter it again."
                                ))
                            })?
                        }
                        _ => {
                            return Err(CortexError::InvalidData(format!(
                                "Enter a value for the secret “{key}”."
                            )))
                        }
                    },
                    (false, _) => String::new(),
                };
                if r.secret {
                    secrets.push(value.clone());
                }
                out.push((key, value));
            }
            Ok(out)
        };
        let env = resolve(&input.env, old.as_ref().map(|o| &o.env))?;
        let headers = if input.transport == Transport::Http {
            resolve(&input.headers, old.as_ref().map(|o| &o.headers))?
        } else {
            vec![]
        };
        Ok((
            Launch {
                transport,
                command,
                args: if input.transport == Transport::Stdio {
                    input.args.clone()
                } else {
                    vec![]
                },
                env,
                url,
                headers,
            },
            secrets,
        ))
    }

    /// Removes an added entry, its grants and its secrets.
    pub fn remove_entry(&self, id: &str) -> CortexResult<()> {
        let old = self.entry(id).ok_or_else(|| {
            CortexError::NotFound("This MCP server is no longer in the registry.".into())
        })?;
        let oid = old.id.clone();
        self.mutate(|f| {
            f.entries.retain(|e| e.id != oid);
            for s in f.agents.values_mut() {
                s.grants.remove(&oid);
            }
            Ok(())
        })?;
        for r in old.secret_refs() {
            let _ = self.secrets.delete(&r);
        }
        Ok(())
    }

    pub fn attach(&self, id: &str, project_id: &str, attached: bool) -> CortexResult<EntryView> {
        let pid = project_id.to_uppercase();
        let old = self.entry(id).ok_or_else(|| {
            CortexError::NotFound("Repo MCP servers belong to their area: edit their file.".into())
        })?;
        let oid = old.id;
        self.mutate(|f| {
            let e = f
                .entries
                .iter_mut()
                .find(|e| e.id == oid)
                .ok_or_else(|| CortexError::NotFound("MCP server not found.".into()))?;
            e.areas.retain(|a| !a.eq_ignore_ascii_case(&pid));
            if attached {
                e.areas.push(pid.clone());
            }
            Ok(e.view())
        })
    }

    /// Remembers the tools a test found (and which are read-only).
    pub fn record_test(
        &self,
        id: &str,
        tools: &[String],
        read_only: &[String],
    ) -> CortexResult<()> {
        let at = iso_secs::format(&chrono::Utc::now());
        let id = id.to_string();
        let (tools, read_only) = (tools.to_vec(), read_only.to_vec());
        self.mutate(move |f| {
            if let Some(e) = f
                .entries
                .iter_mut()
                .find(|e| e.id.eq_ignore_ascii_case(&id))
            {
                e.tools = Some(tools);
                e.read_only_tools = Some(read_only);
                e.tested_at = Some(at);
            } else if parse_derived(&id).is_some() {
                f.tested.insert(
                    id,
                    Tested {
                        tools,
                        read_only_tools: read_only,
                        tested_at: at,
                    },
                );
            } else {
                return Err(CortexError::NotFound("MCP server not found.".into()));
            }
            Ok(())
        })
    }

    /* ---------- Views ---------- */

    /// The repo and plugin servers of an area, as entries (read live, never stored).
    pub fn derived(&self, areas: &dyn AreaSource, project_id: &str) -> Vec<EntryView> {
        let pid = project_id.to_uppercase();
        let Some(root) = areas.area_root(&pid) else {
            return vec![];
        };
        let plugins = areas.plugins_dir();
        let Ok(c) = Places::open(&root, plugins.as_deref()) else {
            return vec![];
        };
        let opts = ScanOptions {
            plugins_dir: plugins,
            ..ScanOptions::default()
        };
        let tested = self.inner().file.tested.clone();
        scan::mcp_only(&c, &opts)
            .into_iter()
            .map(|m| {
                let source = if m.plugin.is_some() {
                    Source::Plugin
                } else {
                    Source::Repo
                };
                let id = derived_id(source, &pid, &m.id);
                let t = tested.get(&id);
                EntryView {
                    name: m.name.clone(),
                    source,
                    transport: m.transport.into(),
                    command: if m.transport == McpTransport::Stdio {
                        m.command.clone()
                    } else {
                        String::new()
                    },
                    args: vec![],
                    url: if m.transport == McpTransport::Stdio {
                        String::new()
                    } else {
                        m.command.clone()
                    },
                    env: m
                        .env_keys
                        .iter()
                        .filter(|k| !k.starts_with("header "))
                        .map(|k| EnvRowView {
                            key: k.clone(),
                            kind: EnvKind::File,
                            value: None,
                        })
                        .collect(),
                    headers: m
                        .env_keys
                        .iter()
                        .filter_map(|k| k.strip_prefix("header "))
                        .map(|k| EnvRowView {
                            key: k.to_string(),
                            kind: EnvKind::File,
                            value: None,
                        })
                        .collect(),
                    areas: vec![pid.clone()],
                    path: Some(m.path.clone()),
                    plugin: m.plugin.clone(),
                    editable: false,
                    tools: t.map(|t| t.tools.clone()),
                    read_only_tools: t.map(|t| t.read_only_tools.clone()),
                    tested_at: t.map(|t| t.tested_at.clone()),
                    id,
                }
            })
            .collect()
    }

    /// The added entries attached to an area, by name.
    pub fn added_in(&self, project_id: &str) -> Vec<EntryView> {
        let mut v: Vec<EntryView> = self
            .inner()
            .file
            .entries
            .iter()
            .filter(|e| e.areas.iter().any(|a| a.eq_ignore_ascii_case(project_id)))
            .map(Entry::view)
            .collect();
        v.sort_by_key(|e| e.name.to_lowercase());
        v
    }

    /// Everything an area has: added entries attached to it, then its repo and plugin servers.
    pub fn area_entries(&self, areas: &dyn AreaSource, project_id: &str) -> Vec<EntryView> {
        let mut v = self.added_in(project_id);
        v.extend(self.derived(areas, project_id));
        v
    }

    /* ---------- Scope ---------- */

    pub fn scope(&self, key: &str) -> AgentScope {
        self.inner()
            .file
            .agents
            .get(key)
            .cloned()
            .unwrap_or_default()
    }

    pub fn has_scope(&self, key: &str) -> bool {
        self.inner().file.agents.contains_key(key)
    }

    /// A new agent: its record follows the policy **now**. An agent already recorded is left as it
    /// is (the policy never widens an existing agent).
    pub fn register_agent(&self, key: &str, origin: AgentOrigin) -> CortexResult<AgentScope> {
        if let Some(s) = self.inner().file.agents.get(key) {
            return Ok(s.clone());
        }
        let key = key.to_string();
        self.mutate(move |f| {
            let all = match origin {
                AgentOrigin::Own => f.policy.own_agents_get_area_mcps,
                AgentOrigin::Marketplace => f.policy.marketplace_agents_get_area_mcps,
            };
            let s = f.agents.entry(key).or_insert_with(|| AgentScope {
                all_area_mcps: all,
                ..AgentScope::default()
            });
            Ok(s.clone())
        })
    }

    /// Records a scope chosen explicitly (a Session started with its toggles).
    pub fn set_scope(&self, key: &str, scope: AgentScope) -> CortexResult<()> {
        let key = key.to_string();
        self.mutate(move |f| {
            f.agents.insert(key, scope);
            Ok(())
        })
    }

    /// One toggle. An agent without a record gets one with `allAreaMcps: false`.
    pub fn set_grant(
        &self,
        key: &str,
        entry_id: &str,
        enabled: bool,
        read_only: bool,
    ) -> CortexResult<AgentScope> {
        self.set_grant_pinned(key, entry_id, enabled, read_only, None)
    }

    /// Like `set_grant`, with the launch fingerprint of a repo or plugin server
    /// ([`scope::launch_pin`]).
    pub fn set_grant_pinned(
        &self,
        key: &str,
        entry_id: &str,
        enabled: bool,
        read_only: bool,
        pin: Option<String>,
    ) -> CortexResult<AgentScope> {
        let (key, entry_id) = (key.to_string(), entry_id.to_string());
        self.mutate(move |f| {
            let s = f.agents.entry(key).or_default();
            s.grants.insert(
                entry_id,
                Grant {
                    enabled,
                    read_only,
                    pin,
                },
            );
            Ok(s.clone())
        })
    }

    pub fn set_own(&self, key: &str, entry_id: &str, enabled: bool) -> CortexResult<AgentScope> {
        let (key, entry_id) = (key.to_string(), entry_id.to_string());
        self.mutate(move |f| {
            let s = f.agents.entry(key).or_default();
            s.own_off.retain(|x| x != &entry_id);
            if !enabled {
                s.own_off.push(entry_id);
            }
            Ok(s.clone())
        })
    }

    pub fn forget_agent(&self, key: &str) -> CortexResult<()> {
        if !self.has_scope(key) {
            return Ok(());
        }
        let key = key.to_string();
        self.mutate(move |f| {
            f.agents.remove(&key);
            Ok(())
        })
    }

    pub fn set_policy(&self, p: Policy) -> CortexResult<Policy> {
        self.mutate(move |f| {
            f.policy = p;
            Ok(p)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_value_shapes() {
        let v: BTreeMap<String, EnvValue> =
            serde_json::from_str(r#"{"A":"x","B":{"secretRef":"E/B"}}"#).unwrap();
        assert_eq!(v["A"], EnvValue::Plain("x".into()));
        assert_eq!(
            v["B"],
            EnvValue::Secret {
                secret_ref: "E/B".into()
            }
        );
        assert_eq!(
            serde_json::to_string(&v).unwrap(),
            r#"{"A":"x","B":{"secretRef":"E/B"}}"#
        );
    }

    #[test]
    fn keys_and_derived_ids() {
        let p = "7D3E1A52-6B4C-4F8D-9E0A-1B2C3D4E5F60";
        assert!(valid_agent_key(&bot_key(&p.to_lowercase())));
        assert!(valid_agent_key(&agent_key(p, "plugins/x/agents/a.md")));
        assert!(!valid_agent_key("bot:nope"));
        assert!(!valid_agent_key("chat:x"));
        let id = derived_id(Source::Repo, p, ".mcp.json#fake");
        assert_eq!(
            parse_derived(&id),
            Some((Source::Repo, p.into(), ".mcp.json#fake".into()))
        );
        assert_eq!(parse_derived("E1"), None);
    }

    #[test]
    fn input_debug_hides_values() {
        let i = EnvInput {
            key: "API_KEY".into(),
            value: Some("hunter2".into()),
            secret: true,
        };
        assert!(!format!("{i:?}").contains("hunter2"));
    }
}
