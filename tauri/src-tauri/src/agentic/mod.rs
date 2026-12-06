//! The map of a folder's agentic system (T6, plan §5.4): instructions, agents, commands, skills, hooks,
//! MCP servers, plugins and marketplaces, pipelines. All **read-only**, inside the folder (see
//! [`confined`]), without network, with depth and size limits. The only writes: an agent edited by
//! hand (`write_agent`, with the hash) and the list of enabled plugins in `.claude/settings.json`
//! (`plugin_action`), both confirmed by the user.

pub mod confined;
pub mod detail;
pub mod frontmatter;
pub mod mcp_probe;
pub mod plugins;
pub mod scan;
pub mod usage;

use serde::{Deserialize, Serialize};

/// Where an agent or a plugin comes from (T9). It does **not** say where it runs: that is [`Location`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    /// Project files (also a plugin from the repo's marketplace, with its folder in the repo).
    #[default]
    Repo,
    /// A plugin installed from a marketplace (the name is in the id `plugin@marketplace`).
    Marketplace,
}

/// Where it runs (T9). A plugin «from a marketplace» with its files on this Mac is `Local`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Location {
    /// The files are on this Mac and the process starts here.
    #[default]
    Local,
    /// It really runs elsewhere (`http`/`sse` MCP server, cloud agent).
    Remote,
    /// Enabled in the project but the files are neither in the repo nor in the plugin cache.
    Missing,
}

/// The platforms that can read a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Platform {
    Claude,
    Codex,
    Qwen,
    Gemini,
    Cursor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Instruction {
    /// Relative path (also the id).
    pub path: String,
    pub name: String,
    pub platforms: Vec<Platform>,
    pub lines: u32,
    pub summary: String,
    /// In a subfolder (it applies only there).
    pub nested: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentDef {
    pub path: String,
    pub name: String,
    pub platforms: Vec<Platform>,
    pub description: String,
    pub model: Option<String>,
    pub tools: Vec<String>,
    /// `permissionMode` (Claude) or similar, if declared.
    pub permission: Option<String>,
    /// The frontmatter's `memory:` (`project`, `local`, `user` or a path).
    pub memory: Option<String>,
    /// `name@marketplace` if it comes from a plugin.
    pub plugin: Option<String>,
    /// Repo o marketplace (T9).
    #[serde(default)]
    pub origin: Origin,
    /// Where it runs: an agent read from disk is always local (T9).
    #[serde(default)]
    pub location: Location,
    /// Undocumented format for that platform: read «the Claude way», to be verified.
    pub to_verify: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandDef {
    pub path: String,
    /// Without the slash: `review`, `git:commit`.
    pub name: String,
    pub platforms: Vec<Platform>,
    pub description: String,
    pub plugin: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillDef {
    pub path: String,
    pub name: String,
    pub platforms: Vec<Platform>,
    pub description: String,
    pub plugin: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookDef {
    /// `<file>#<evento>#<i>#<j>`.
    pub id: String,
    pub event: String,
    pub matcher: Option<String>,
    pub command: String,
    pub path: String,
    pub plugin: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum McpTransport {
    Stdio,
    Http,
    Sse,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServer {
    /// `<file>#<nome>`.
    pub id: String,
    pub name: String,
    pub path: String,
    pub platforms: Vec<Platform>,
    pub transport: McpTransport,
    /// Command and arguments (or the URL), with values that look like secrets masked.
    pub command: String,
    /// Only the names of the environment variables, never the values.
    pub env_keys: Vec<String>,
    pub plugin: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginRef {
    /// `nome@marketplace`.
    pub id: String,
    pub name: String,
    pub marketplace: String,
    /// Enabled in `.claude/settings.json` (or `.local`): installed at project level.
    pub enabled: bool,
    /// `Repo` if the plugin's folder is in the project, `Marketplace` if it comes from Claude Code's
    /// plugin cache (or is not there yet).
    pub origin: Origin,
    /// `Local` if the files are on this Mac (read), `Missing` if not.
    pub location: Location,
    /// Where the files were read (`plugins/x` or `~/.claude/plugins/cache/…`).
    pub dir: Option<String>,
    pub version: Option<String>,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineRef {
    pub id: String,
    pub name: String,
    /// `.cortex/pipelines/<id>/pipeline.json`.
    pub path: String,
    pub steps: u32,
    pub gates: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanWarning {
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgenticMap {
    pub place_id: String,
    pub root: String,
    /// A bot's folder (`SOUL.md`, `istruzioni/`, `MEMORY.md` among the instructions).
    pub bot: bool,
    pub instructions: Vec<Instruction>,
    pub agents: Vec<AgentDef>,
    pub commands: Vec<CommandDef>,
    pub skills: Vec<SkillDef>,
    pub hooks: Vec<HookDef>,
    pub mcp: Vec<McpServer>,
    pub plugins: Vec<PluginRef>,
    /// `.claude-plugin/marketplace.json`, if present.
    pub marketplace_file: Option<String>,
    pub pipelines: Vec<PipelineRef>,
    pub platforms: Vec<Platform>,
    pub warnings: Vec<ScanWarning>,
    /// Limits reached (too many entries or too deep): something may be missing.
    pub truncated: bool,
    pub elapsed_ms: f64,
}

impl AgenticMap {
    /// Is there anything to show?
    pub fn is_empty(&self) -> bool {
        self.instructions.is_empty()
            && self.agents.is_empty()
            && self.commands.is_empty()
            && self.skills.is_empty()
            && self.hooks.is_empty()
            && self.mcp.is_empty()
            && self.plugins.is_empty()
            && self.pipelines.is_empty()
            && self.marketplace_file.is_none()
    }
}

/// A frontmatter field, as Configuration shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FmField {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentMemory {
    pub path: String,
    pub line: u32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provenance {
    /// `repo` o `plugin`.
    pub kind: String,
    pub path: String,
    pub plugin: Option<String>,
    pub marketplace: Option<String>,
    #[serde(default)]
    pub origin: Origin,
    #[serde(default)]
    pub location: Location,
}

/// Who mentions the agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UsedByKind {
    Chat,
    Bot,
    Session,
    Pipeline,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsedBy {
    pub kind: UsedByKind,
    /// Id of the chat, bot, Session, pipeline; path for an agent.
    pub id: String,
    pub title: String,
    /// Where it mentions it (`SOUL.md`, `istruzioni/x.md`, `task`…).
    pub r#where: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RunStatus {
    Running,
    Done,
    Failed,
    Stopped,
    /// Finished, outcome not recorded (chat turns and terminals from the in-memory registry).
    Ended,
}

/// A run by whoever mentions the agent: from the «running» registry (running and finished in this app
/// session), from the Sessions (`sessions.json`) and from the bots' log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentRun {
    pub id: String,
    pub kind: UsedByKind,
    pub source_id: String,
    pub title: String,
    pub status: RunStatus,
    pub started_by: Option<crate::running::Starter>,
    /// ISO 8601.
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentDetail {
    pub agent: AgentDef,
    pub raw: String,
    /// Hash of the file (for `write_agent`).
    pub hash: String,
    pub fields: Vec<FmField>,
    pub memories: Vec<AgentMemory>,
    /// Why there are no memories (e.g. «the user's: not read»).
    pub memory_note: Option<String>,
    pub provenance: Provenance,
    pub used_by: Vec<UsedBy>,
    pub runs: Vec<RecentRun>,
    /// It can be edited (file in the repo, not too large, writable folder).
    pub editable: bool,
}
