//! `bot.json` (bot spec §6.1, extended by T5) and the table of capabilities per platform (§6.3).
//!
//! The file is new (Swift has no bots): JSON like Cortex's other files (sorted keys, two spaces,
//! `" : "`), ISO 8601 dates to the second, upper-case UUIDs.

use crate::chat::model::{iso_secs, Date};
use crate::error::{CortexError, CortexResult};
use serde::{Deserialize, Serialize};

pub const BOT_VERSION: i64 = 1;
pub const BOT_FILE: &str = "bot.json";
pub const SOUL_FILE: &str = "SOUL.md";
pub const MEMORY_FILE: &str = "MEMORY.md";
/// Default daily budget (automatic runs per day). *Default, editable.*
pub const DEFAULT_DAILY_RUNS: u32 = 20;

/// Permission mode (bot spec §6.2). The default for a new bot is «Ask».
/// The order of the variants is the permissions' order, from the narrowest to the widest.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "camelCase")]
pub enum PermissionMode {
    #[default]
    Ask,
    AcceptEdits,
    ApproveForMe,
    FullAccess,
}

impl PermissionMode {
    pub const ALL: [PermissionMode; 4] = [
        PermissionMode::Ask,
        PermissionMode::AcceptEdits,
        PermissionMode::ApproveForMe,
        PermissionMode::FullAccess,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PermissionMode::Ask => "Ask",
            PermissionMode::AcceptEdits => "Accept edits",
            PermissionMode::ApproveForMe => "Approve for me",
            PermissionMode::FullAccess => "Full access",
        }
    }

    fn rank(self) -> u8 {
        match self {
            PermissionMode::Ask => 0,
            PermissionMode::AcceptEdits => 1,
            PermissionMode::ApproveForMe => 2,
            PermissionMode::FullAccess => 3,
        }
    }

    /// Starts chats, terminals and Sessions in the enabled projects by itself.
    pub fn acts(self) -> bool {
        self.rank() >= 1
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Provider {
    #[default]
    Claude,
    Codex,
    Qwen,
    Grok,
}

impl Provider {
    pub const ALL: [Provider; 4] = [
        Provider::Claude,
        Provider::Codex,
        Provider::Qwen,
        Provider::Grok,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Provider::Claude => "Claude Code",
            Provider::Codex => "Codex",
            Provider::Qwen => "Qwen Code",
            Provider::Grok => "Grok Build",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotAgent {
    pub provider: Provider,
    #[serde(default)]
    pub model: Option<String>,
}

/// Memory: «proposes and I approve» (default) or «writes by itself» (with Undo).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MemoryMode {
    #[default]
    Propose,
    Auto,
}

/// How much it may disturb you: everything, urgent only, daily digest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Disturb {
    #[default]
    All,
    Urgent,
    Digest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyBudget {
    pub runs: u32,
}

impl Default for DailyBudget {
    fn default() -> Self {
        DailyBudget {
            runs: DEFAULT_DAILY_RUNS,
        }
    }
}

/// A schedule: 5-field cron (minute hour day month day-of-week) and the text to run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub id: String,
    pub cron: String,
    pub prompt: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Triggers {
    /// Starts when you write to it.
    pub chat: bool,
    #[serde(default)]
    pub schedules: Vec<Schedule>,
}

impl Default for Triggers {
    fn default() -> Self {
        Triggers {
            chat: true,
            schedules: vec![],
        }
    }
}

fn default_handoff() -> Vec<String> {
    vec!["*".into()]
}

/// `bot.json`, versione 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotConfig {
    pub version: i64,
    pub id: String,
    pub name: String,
    /// One line: what it does.
    #[serde(default)]
    pub role: String,
    /// Icon (name of a lucide icon among those the UI knows).
    pub symbol: String,
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default)]
    pub group: String,
    pub agent: BotAgent,
    pub permission_mode: PermissionMode,
    #[serde(default)]
    pub enabled_projects: Vec<String>,
    #[serde(default)]
    pub triggers: Triggers,
    #[serde(default = "default_handoff")]
    pub allowed_handoff_to: Vec<String>,
    #[serde(with = "iso_secs")]
    pub created_at: Date,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub memory_mode: MemoryMode,
    #[serde(default)]
    pub disturb: Disturb,
    #[serde(default)]
    pub daily_budget: DailyBudget,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_id: Option<String>,
    /// T20b: receives «To triage» items as tasks (optional key, written only when on: bots are
    /// Tauri-only, Swift has no `bot.json`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub triage_input: bool,
    /// T20c (I6): the language the bot replies in, a code of [`REPLY_LANGUAGES`] (`"it"`); absent =
    /// the language of the last message. Optional key, written only when set.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "reply_language_code"
    )]
    pub reply_language: Option<String>,
    /// T31b (I31): stop a turn with no output for that many minutes (0 = never); absent = the
    /// global default of Settings › Bots. Optional key, written only when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_output_minutes: Option<u32>,
}

/// `replyLanguage` as read: trimmed and lower-case (`"IT"` → `"it"`, as the UI's choices), blank =
/// absent. An unknown code stays as written: [`BotConfig::validate`] names the valid ones.
fn reply_language_code<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(Option::<String>::deserialize(d)?
        .map(|c| c.trim().to_ascii_lowercase())
        .filter(|c| !c.is_empty()))
}

/// T20c (I6): the languages of «Reply language», by code; the prompt line names the language in
/// English («Reply in Italian.»).
pub const REPLY_LANGUAGES: [(&str, &str); 6] = [
    ("en", "English"),
    ("it", "Italian"),
    ("fr", "French"),
    ("de", "German"),
    ("es", "Spanish"),
    ("pt", "Portuguese"),
];

/// The English name of a reply-language code (`"it"` → `"Italian"`), case-insensitive.
pub fn reply_language_name(code: &str) -> Option<&'static str> {
    REPLY_LANGUAGES
        .iter()
        .find(|(c, _)| c.eq_ignore_ascii_case(code.trim()))
        .map(|(_, n)| *n)
}

fn default_color() -> String {
    "slate".into()
}

impl BotConfig {
    pub fn is_enabled_on(&self, project_id: &str) -> bool {
        self.enabled_projects
            .iter()
            .any(|p| p.eq_ignore_ascii_case(project_id))
    }

    /// Checks before writing (also from the raw file): messages in English.
    pub fn validate(&self) -> CortexResult<()> {
        let bad = |m: &str| Err(CortexError::InvalidData(m.into()));
        if self.version != BOT_VERSION {
            return bad("bot.json: “version” must be 1.");
        }
        if !crate::chat::model::is_uuid(&self.id) {
            return bad("bot.json: “id” is not a UUID.");
        }
        if self.name.trim().is_empty() {
            return bad("The bot name cannot be empty.");
        }
        if self.name.chars().count() > 60 {
            return bad("The bot name is too long (at most 60 characters).");
        }
        if self
            .no_output_minutes
            .is_some_and(|m| m > super::watchdog::MAX_NO_OUTPUT_MINUTES)
        {
            return bad("“No output limit” goes from 0 (off) to 1440 minutes.");
        }
        if let Some(m) = &self.agent.model {
            let m = m.trim();
            if !m.is_empty() && (m.contains(char::is_whitespace) || m.starts_with('-')) {
                return bad("The model must be a single name, without spaces (e.g. sonnet, opus).");
            }
        }
        if let Some(l) = &self.reply_language {
            if reply_language_name(l).is_none() {
                return Err(CortexError::InvalidData(format!(
                    "bot.json: unknown “replyLanguage” “{l}” (one of: {}).",
                    REPLY_LANGUAGES.map(|(c, _)| c).join(", ")
                )));
            }
        }
        if self.daily_budget.runs == 0 || self.daily_budget.runs > 1000 {
            return bad("The daily budget goes from 1 to 1000 runs.");
        }
        for p in &self.enabled_projects {
            if !crate::chat::model::is_uuid(p) {
                return bad("bot.json: “enabledProjects” contains an invalid id.");
            }
        }
        let mut ids = std::collections::HashSet::new();
        for s in &self.triggers.schedules {
            if !ids.insert(s.id.to_uppercase()) {
                return bad("Two schedules have the same id.");
            }
            if let Err(e) = super::schedule::Cron::parse(&s.cron) {
                return Err(CortexError::InvalidData(format!(
                    "Schedule “{}”: {e}",
                    s.cron
                )));
            }
            if s.prompt.trim().is_empty() {
                return bad("Every schedule needs a text to run.");
            }
        }
        if !capability(self.agent.provider).supports(self.permission_mode) {
            return Err(CortexError::InvalidData(format!(
                "{}: the mode “{}” is not verified yet on this platform.",
                self.agent.provider.label(),
                self.permission_mode.label()
            )));
        }
        Ok(())
    }
}

/* ---------- Capabilities per platform (bot spec §6.3) ---------- */

/// «yes» only after a real check; the rest «to verify» (never an invented certainty).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Cap {
    Yes,
    ToVerify,
    No,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capability {
    pub provider: Provider,
    pub label: String,
    pub model: Cap,
    pub headless: Cap,
    pub stream_json: Cap,
    pub resume: Cap,
    pub mcp_per_turn: Cap,
    pub read_only_turn: Cap,
    pub structured_denials: Cap,
    /// T31a: a turn reads a file with a file-read tool and quotes it (the probe's `fileRead`).
    pub file_read: Cap,
    /// The bot's turns really run (verified adapter). The others can be chosen and saved.
    pub runs: bool,
    /// Why a platform is disabled (the card's tooltip).
    pub note: Option<String>,
    /// T22a: the model a new bot on this platform starts with (Qwen: the local Ollama one; none for
    /// Codex since I25: Codex's own default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
}

impl Capability {
    /// The modes all rely on the `cortex_*` tools: without verified MCP none is safe; «Approve for me»
    /// also needs structured refusals.
    pub fn supports(&self, mode: PermissionMode) -> bool {
        match mode {
            PermissionMode::Ask => true,
            PermissionMode::ApproveForMe => {
                self.mcp_per_turn == Cap::Yes && self.structured_denials == Cap::Yes
            }
            _ => self.mcp_per_turn == Cap::Yes,
        }
    }

    /// Platform change: go down to the nearest supported mode, never up.
    pub fn clamp(&self, mode: PermissionMode) -> PermissionMode {
        let mut m = mode;
        loop {
            if self.supports(m) || m == PermissionMode::Ask {
                return m;
            }
            m = match m {
                PermissionMode::FullAccess => PermissionMode::ApproveForMe,
                PermissionMode::ApproveForMe => PermissionMode::AcceptEdits,
                _ => PermissionMode::Ask,
            };
        }
    }
}

/// T31a: why Grok Build does not run yet (the probe's `needs-sign-in`).
pub const GROK_NOTE: &str = "Grok Build: not verified yet. The probe needs Grok signed in once in its own folder (HOME=/tmp/cortex-probe-grok-home grok login, then scripts/probe-engines.sh grok).";

pub fn capability(p: Provider) -> Capability {
    use Cap::*;
    match p {
        Provider::Claude => Capability {
            provider: p,
            label: p.label().into(),
            model: Yes,
            headless: Yes,
            stream_json: Yes,
            resume: Yes,
            mcp_per_turn: Yes,
            read_only_turn: Yes,
            structured_denials: Yes,
            file_read: Yes,
            runs: true,
            note: None,
            default_model: None,
        },
        // T22a: as confirmed by the probe on codex-cli 0.140.0-alpha.2 with the local Ollama model
        // (`tauri/engines-probe.json`). Not confirmed: structured denials, and the read-only turn (the
        // probe never asked for a write, so no refusal was seen; review M3). Since then (I25) Codex bots
        // use OpenAI through your account; the probe was not run again on it.
        Provider::Codex => Capability {
            provider: p,
            label: p.label().into(),
            model: Yes,
            headless: Yes,
            stream_json: Yes,
            resume: Yes,
            mcp_per_turn: Yes,
            read_only_turn: ToVerify,
            structured_denials: ToVerify,
            // T31: Codex is not probed again (no real `codex` may run): its file read stays unverified.
            file_read: ToVerify,
            runs: true,
            note: Some("Codex: structured permission denials and the read-only turn still to verify, so “Approve for me” stays off.".into()),
            // OpenAI's models through your account (sign in once per bot): empty = Codex's default.
            default_model: None,
        },
        // T31a: as confirmed by the probe on Qwen Code 0.29.0 with the local Ollama model
        // (`tauri/engines-probe.json`, 12 Dec 2026): the per-turn `cortex` server answered
        // `cortex_probe`, a write and a shell command were refused with nothing written, and the
        // fixture was read with `read_file` and quoted. Not confirmed: structured denials.
        Provider::Qwen => Capability {
            provider: p,
            label: p.label().into(),
            model: Yes,
            headless: Yes,
            stream_json: Yes,
            resume: Yes,
            mcp_per_turn: Yes,
            read_only_turn: Yes,
            structured_denials: ToVerify,
            file_read: Yes,
            runs: true,
            note: Some("Qwen Code: structured permission denials still to verify, so “Approve for me” stays off.".into()),
            default_model: Some(crate::agents::provider::DEFAULT_LOCAL_MODEL.into()),
        },
        // T31a: the adapter exists (`GrokEngine`, from `grok --help` and the docs it ships), but the
        // probe found Grok signed out in its fake home (`needs-sign-in`, `engines-probe.json`), so
        // nothing is verified and no turn of it runs.
        Provider::Grok => Capability {
            provider: p,
            label: p.label().into(),
            model: ToVerify,
            headless: ToVerify,
            stream_json: ToVerify,
            resume: ToVerify,
            mcp_per_turn: ToVerify,
            read_only_turn: ToVerify,
            structured_denials: ToVerify,
            file_read: ToVerify,
            runs: false,
            note: Some(GROK_NOTE.into()),
            default_model: None,
        },
    }
}

pub fn capabilities() -> Vec<Capability> {
    Provider::ALL.iter().map(|p| capability(*p)).collect()
}

/* ---------- Viste per la UI ---------- */

/// What the bot is doing now (dot: gray, blue, orange; always with the label).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BotActivity {
    Idle,
    Running,
    Queued,
    /// Wants you: an open Attention that disturbs.
    Seeking,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotView {
    pub config: BotConfig,
    pub slug: String,
    pub path: String,
    pub activity: BotActivity,
    pub pending_memory: usize,
    /// Last run (or creation), ISO 8601: for «idle for 3 weeks».
    pub last_active_at: String,
    pub soul_proposal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotsLoad {
    pub bots: Vec<BotView>,
    pub warnings: Vec<String>,
    /// Global «Pause bots»: no schedule starts.
    pub paused: bool,
}

/// Draft from the «+ New bot» sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotDraft {
    pub name: String,
    pub role: String,
    pub group: String,
    pub symbol: String,
    pub color: String,
    pub agent: BotAgent,
    pub permission_mode: PermissionMode,
    pub memory_mode: MemoryMode,
    pub enabled_projects: Vec<String>,
    pub triggers: Triggers,
    pub soul: String,
}
