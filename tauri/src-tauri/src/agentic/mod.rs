//! La mappa del sistema agentico di una cartella (T6, piano §5.4): istruzioni, agenti, comandi,
//! skill, hook, server MCP, plugin e marketplace, pipeline. Tutto **in sola lettura**, dentro la
//! cartella (vedi [`confined`]), senza rete, con limiti di profondità e dimensione. Le uniche
//! scritture: un agente modificato a mano (`write_agent`, con l'impronta) e l'elenco dei plugin
//! abilitati in `.claude/settings.json` (`plugin_action`), entrambe confermate dall'utente.

pub mod confined;
pub mod detail;
pub mod frontmatter;
pub mod mcp_probe;
pub mod plugins;
pub mod scan;
pub mod usage;

use serde::{Deserialize, Serialize};

/// Da dove viene un agente o un plugin (T9). **Non** dice dove gira: per quello c'è [`Location`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    /// File del progetto (anche un plugin del marketplace del repo, con la cartella nel repo).
    #[default]
    Repo,
    /// Un plugin installato da un marketplace (il nome sta nell'id `plugin@marketplace`).
    Marketplace,
}

/// Dove gira (T9). Un plugin «da marketplace» con i file su questo Mac è `Local`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Location {
    /// I file stanno su questo Mac e il processo parte qui.
    #[default]
    Local,
    /// Gira davvero fuori (server MCP `http`/`sse`, agente cloud).
    Remote,
    /// Abilitato nel progetto ma i file non sono né nel repo né nella cache dei plugin.
    Missing,
}

/// Le piattaforme che sanno leggere un file.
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
    /// Percorso relativo (anche id).
    pub path: String,
    pub name: String,
    pub platforms: Vec<Platform>,
    pub lines: u32,
    pub summary: String,
    /// In una sottocartella (vale solo lì).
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
    /// `permissionMode` (Claude) o simili, se dichiarato.
    pub permission: Option<String>,
    /// `memory:` del frontmatter (`project`, `local`, `user` o un percorso).
    pub memory: Option<String>,
    /// `nome@marketplace` se viene da un plugin.
    pub plugin: Option<String>,
    /// Repo o marketplace (T9).
    #[serde(default)]
    pub origin: Origin,
    /// Dove gira: un agente letto dal disco è sempre locale (T9).
    #[serde(default)]
    pub location: Location,
    /// Formato non documentato per quella piattaforma: letto «alla Claude», da verificare.
    pub to_verify: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandDef {
    pub path: String,
    /// Senza la barra: `review`, `git:commit`.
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
    /// Comando e argomenti (o l'URL), con i valori che sembrano segreti mascherati.
    pub command: String,
    /// Solo i nomi delle variabili d'ambiente, mai i valori.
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
    /// Abilitato in `.claude/settings.json` (o `.local`): installato a livello di progetto.
    pub enabled: bool,
    /// `Repo` se la cartella del plugin sta nel progetto, `Marketplace` se viene dalla cache dei
    /// plugin di Claude Code (o non c'è ancora).
    pub origin: Origin,
    /// `Local` se i file sono su questo Mac (letti), `Missing` se non ci sono.
    pub location: Location,
    /// Dove sono stati letti i file (`plugins/x` o `~/.claude/plugins/cache/…`).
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
    /// Cartella di un bot (SOUL.md, istruzioni/, MEMORY.md tra le istruzioni).
    pub bot: bool,
    pub instructions: Vec<Instruction>,
    pub agents: Vec<AgentDef>,
    pub commands: Vec<CommandDef>,
    pub skills: Vec<SkillDef>,
    pub hooks: Vec<HookDef>,
    pub mcp: Vec<McpServer>,
    pub plugins: Vec<PluginRef>,
    /// `.claude-plugin/marketplace.json`, se c'è.
    pub marketplace_file: Option<String>,
    pub pipelines: Vec<PipelineRef>,
    pub platforms: Vec<Platform>,
    pub warnings: Vec<ScanWarning>,
    /// Limiti raggiunti (troppe voci o troppa profondità): qualcosa può mancare.
    pub truncated: bool,
    pub elapsed_ms: f64,
}

impl AgenticMap {
    /// C'è qualcosa da mostrare?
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

/// Un campo del frontmatter, come lo mostra la Configurazione.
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

/// Chi cita l'agente.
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
    /// Id della chat, del bot, della Sessione, della pipeline; percorso per un agente.
    pub id: String,
    pub title: String,
    /// Dove lo cita (`SOUL.md`, `istruzioni/x.md`, `task`…).
    pub r#where: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RunStatus {
    Running,
    Done,
    Failed,
    Stopped,
    /// Finito, esito non registrato (turni di chat e terminali dal registro in memoria).
    Ended,
}

/// Un giro di chi cita l'agente: dal registro «in esecuzione» (in corso e finiti in questa
/// sessione dell'app), dalle Sessioni (`sessions.json`) e dal registro dei bot.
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
    /// Impronta del file (per `write_agent`).
    pub hash: String,
    pub fields: Vec<FmField>,
    pub memories: Vec<AgentMemory>,
    /// Perché non ci sono memorie (es. «dell'utente: non si leggono»).
    pub memory_note: Option<String>,
    pub provenance: Provenance,
    pub used_by: Vec<UsedBy>,
    pub runs: Vec<RecentRun>,
    /// Si può modificare (file nel repo, non troppo grande, cartella scrivibile).
    pub editable: bool,
}
