//! `bot.json` (spec bot §6.1, esteso da T5) e la tabella delle capacità per piattaforma (§6.3).
//!
//! Il file è nuovo (Swift non ha bot): JSON come gli altri file di Cortex (chiavi ordinate, due
//! spazi, `" : "`), date ISO 8601 al secondo, UUID maiuscoli.

use crate::chat::model::{iso_secs, Date};
use crate::error::{CortexError, CortexResult};
use serde::{Deserialize, Serialize};

pub const BOT_VERSION: i64 = 1;
pub const BOT_FILE: &str = "bot.json";
pub const SOUL_FILE: &str = "SOUL.md";
pub const MEMORY_FILE: &str = "MEMORY.md";
/// Budget giornaliero predefinito (giri automatici al giorno). *Default, modificabile.*
pub const DEFAULT_DAILY_RUNS: u32 = 20;

/// Modalità di permesso (spec bot §6.2). Il default per un bot nuovo è «Chiedi».
/// L'ordine delle varianti è quello dei permessi, dal più stretto al più ampio.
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
            PermissionMode::Ask => "Chiedi",
            PermissionMode::AcceptEdits => "Accetta modifiche",
            PermissionMode::ApproveForMe => "Approva per me",
            PermissionMode::FullAccess => "Accesso completo",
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

    /// Lancia da solo chat, terminali e Sessioni nei progetti abilitati.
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

/// Memoria: «propone e approvo io» (default) o «scrive da sola» (con Annulla).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MemoryMode {
    #[default]
    Propose,
    Auto,
}

/// Quanto può disturbarti: tutto, solo urgenti, riepilogo giornaliero.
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

/// Un orario: cron a 5 campi (minuto ora giorno mese giorno-della-settimana) e il testo da eseguire.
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
    /// Parte quando gli scrivi.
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
    /// Una riga: che cosa fa.
    #[serde(default)]
    pub role: String,
    /// Icona (nome di un'icona lucide fra quelle note alla UI).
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

    /// Controlli prima di scrivere (anche dal file grezzo): messaggi in italiano.
    pub fn validate(&self) -> CortexResult<()> {
        let bad = |m: &str| Err(CortexError::InvalidData(m.into()));
        if self.version != BOT_VERSION {
            return bad("bot.json: «version» deve essere 1.");
        }
        if !crate::chat::model::is_uuid(&self.id) {
            return bad("bot.json: «id» non è un UUID.");
        }
        if self.name.trim().is_empty() {
            return bad("Il nome del bot non può essere vuoto.");
        }
        if self.name.chars().count() > 60 {
            return bad("Il nome del bot è troppo lungo (al massimo 60 caratteri).");
        }
        if let Some(m) = &self.agent.model {
            let m = m.trim();
            if !m.is_empty() && (m.contains(char::is_whitespace) || m.starts_with('-')) {
                return bad("Il modello deve essere un solo nome, senza spazi (es. sonnet, opus).");
            }
        }
        if self.daily_budget.runs == 0 || self.daily_budget.runs > 1000 {
            return bad("Il budget giornaliero va da 1 a 1000 giri.");
        }
        for p in &self.enabled_projects {
            if !crate::chat::model::is_uuid(p) {
                return bad("bot.json: «enabledProjects» contiene un id non valido.");
            }
        }
        let mut ids = std::collections::HashSet::new();
        for s in &self.triggers.schedules {
            if !ids.insert(s.id.to_uppercase()) {
                return bad("Due orari hanno lo stesso id.");
            }
            if let Err(e) = super::schedule::Cron::parse(&s.cron) {
                return Err(CortexError::InvalidData(format!(
                    "Orario «{}»: {e}",
                    s.cron
                )));
            }
            if s.prompt.trim().is_empty() {
                return bad("Ogni orario ha bisogno di un testo da eseguire.");
            }
        }
        if !capability(self.agent.provider).supports(self.permission_mode) {
            return Err(CortexError::InvalidData(format!(
                "{}: la modalità «{}» non è ancora verificata su questa piattaforma.",
                self.agent.provider.label(),
                self.permission_mode.label()
            )));
        }
        Ok(())
    }
}

/* ---------- Capacità per piattaforma (spec bot §6.3) ---------- */

/// «sì» solo dopo una verifica reale; il resto «da verificare» (mai una certezza inventata).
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
    /// I turni del bot girano davvero (adattatore verificato). Le altre si scelgono e si salvano.
    pub runs: bool,
    /// Perché una piattaforma è disattivata (tooltip della scheda).
    pub note: Option<String>,
}

impl Capability {
    /// Le modalità si appoggiano tutte agli strumenti `cortex_*`: senza MCP verificato nessuna è
    /// sicura; «Approva per me» vuole anche i rifiuti strutturati.
    pub fn supports(&self, mode: PermissionMode) -> bool {
        match mode {
            PermissionMode::Ask => true,
            PermissionMode::ApproveForMe => {
                self.mcp_per_turn == Cap::Yes && self.structured_denials == Cap::Yes
            }
            _ => self.mcp_per_turn == Cap::Yes,
        }
    }

    /// Cambio di piattaforma: si scende alla modalità supportata più vicina, mai si sale.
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
            runs: true,
            note: None,
        },
        Provider::Codex => Capability {
            provider: p,
            label: p.label().into(),
            model: Yes,
            headless: Yes,
            stream_json: ToVerify,
            resume: ToVerify,
            mcp_per_turn: ToVerify,
            read_only_turn: Yes,
            structured_denials: ToVerify,
            runs: false,
            note: Some("Codex: server MCP per turno e output strutturato da verificare.".into()),
        },
        Provider::Qwen => Capability {
            provider: p,
            label: p.label().into(),
            model: Yes,
            headless: Yes,
            stream_json: ToVerify,
            resume: ToVerify,
            mcp_per_turn: ToVerify,
            read_only_turn: ToVerify,
            structured_denials: ToVerify,
            runs: false,
            note: Some("Qwen Code: server MCP per turno e sola lettura da verificare.".into()),
        },
        Provider::Grok => Capability {
            provider: p,
            label: p.label().into(),
            model: ToVerify,
            headless: Yes,
            stream_json: ToVerify,
            resume: ToVerify,
            mcp_per_turn: ToVerify,
            read_only_turn: ToVerify,
            structured_denials: ToVerify,
            runs: false,
            note: Some("Grok Build: server MCP per turno e sola lettura da verificare.".into()),
        },
    }
}

pub fn capabilities() -> Vec<Capability> {
    Provider::ALL.iter().map(|p| capability(*p)).collect()
}

/* ---------- Viste per la UI ---------- */

/// Che cosa fa il bot adesso (pallino: grigio, blu, arancione; sempre con l'etichetta).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BotActivity {
    Idle,
    Running,
    Queued,
    /// Ti cerca: un'Attenzione aperta che disturba.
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
    /// Ultimo giro (o creazione), ISO 8601: per «inattivo da 3 settimane».
    pub last_active_at: String,
    pub soul_proposal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotsLoad {
    pub bots: Vec<BotView>,
    pub warnings: Vec<String>,
    /// «Pausa bot» globale: nessun orario parte.
    pub paused: bool,
}

/// Bozza dal foglio «+ Nuovo bot».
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
