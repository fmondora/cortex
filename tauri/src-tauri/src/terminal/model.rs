//! Modello dei terminali, identico su disco a `TerminalSession.swift` e `TerminalStore.StoredFile`:
//! `terminals/<projectID>.json` (senza scrollback) e `terminal-settings.json`.

use crate::chat::model::{iso_secs, uuid_str, ChatWorkspace, Date};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

pub const TERMINALS_DIR: &str = "terminals";
pub const TERMINALS_VERSION: i64 = 1;
pub const TERMINAL_SETTINGS_FILE: &str = "terminal-settings.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TerminalProgram {
    Shell,
    Claude,
    Codex,
    Grok,
    Qwen,
    Gemini,
}

impl TerminalProgram {
    pub const ALL: [TerminalProgram; 6] = [
        TerminalProgram::Shell,
        TerminalProgram::Claude,
        TerminalProgram::Codex,
        TerminalProgram::Grok,
        TerminalProgram::Qwen,
        TerminalProgram::Gemini,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TerminalProgram::Shell => "Shell",
            TerminalProgram::Claude => "Claude Code",
            TerminalProgram::Codex => "Codex",
            TerminalProgram::Grok => "Grok Build",
            TerminalProgram::Qwen => "Qwen Code",
            TerminalProgram::Gemini => "Gemini",
        }
    }

    pub fn agent_kind(self) -> Option<crate::agents::AgentKind> {
        use crate::agents::AgentKind as K;
        match self {
            TerminalProgram::Shell => None,
            TerminalProgram::Claude => Some(K::Claude),
            TerminalProgram::Codex => Some(K::Codex),
            TerminalProgram::Grok => Some(K::Grok),
            TerminalProgram::Qwen => Some(K::Qwen),
            TerminalProgram::Gemini => Some(K::Gemini),
        }
    }

    /// Un agente (non la Shell): prende il lock di scrittura e genera Attenzioni.
    pub fn is_agent(self) -> bool {
        self != TerminalProgram::Shell
    }
}

/// T10a: perché un terminale agente non ha più il processo (`stopReason`, chiave nuova).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StopReason {
    /// In pausa: aspettava te da troppo tempo e non era a schermo.
    Idle,
    /// In pausa: serviva posto sotto il tetto dei terminali agente vivi.
    Limit,
    /// Fermato da te (Torna alla chat, Ferma).
    User,
    /// L'agente è uscito da solo (`/exit`, crash).
    Exited,
    /// T11: era vivo quando Cortex si è chiuso. Torna «in pausa · riavvio», con Riapri; nessun
    /// processo riparte da solo (solo con «Riapri i terminali che erano vivi», all'apertura del
    /// progetto e sotto il tetto). Vale anche per le shell.
    Restart,
}

impl StopReason {
    pub fn is_pause(self) -> bool {
        matches!(self, StopReason::Idle | StopReason::Limit)
    }
}

/// Come avviare Claude: nuova sessione con l'id di Cortex, ripresa per id o «l'ultima».
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaudeLaunch {
    New(String),
    Resume(String),
    ContinueLatest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalRecord {
    pub id: String,
    #[serde(rename = "projectID")]
    pub project_id: String,
    pub title: String,
    pub program: TerminalProgram,
    pub workspace: ChatWorkspace,
    /// Claude Code: id generato da Cortex (`--session-id`), minuscolo come in Swift.
    #[serde(rename = "claudeSessionID", skip_serializing_if = "Option::is_none")]
    pub claude_session_id: Option<String>,
    /// L'utente ha inviato almeno una riga a Claude: «Riapri» usa `--resume`.
    pub claude_session_used: bool,
    #[serde(with = "iso_secs")]
    pub created_at: Date,
    #[serde(with = "iso_secs")]
    pub last_activity: Date,
    /// T10a: la chat legata (stessa sessione di Claude). Chiave nuova, Swift la ignora.
    #[serde(rename = "chatID", skip_serializing_if = "Option::is_none")]
    pub chat_id: Option<String>,
    /// T10a: perché il processo non c'è più (pausa, tu, uscita). Chiave nuova.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_reason: Option<StopReason>,
}

impl<'de> Deserialize<'de> for TerminalRecord {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Raw {
            #[serde(deserialize_with = "uuid_str::deserialize")]
            id: String,
            #[serde(rename = "projectID", deserialize_with = "uuid_str::deserialize")]
            project_id: String,
            title: String,
            program: TerminalProgram,
            #[serde(default)]
            workspace: Option<ChatWorkspace>,
            #[serde(rename = "claudeSessionID", default)]
            claude_session_id: Option<String>,
            #[serde(default)]
            claude_session_used: Option<bool>,
            #[serde(with = "iso_secs")]
            created_at: Date,
            #[serde(default, with = "iso_secs::opt")]
            last_activity: Option<Date>,
            #[serde(rename = "chatID", default)]
            chat_id: Option<Value>,
            #[serde(default)]
            stop_reason: Option<Value>,
        }
        let r = Raw::deserialize(d)?;
        Ok(TerminalRecord {
            id: r.id,
            project_id: r.project_id,
            title: r.title,
            program: r.program,
            workspace: r.workspace.unwrap_or_default(),
            claude_session_id: r.claude_session_id,
            claude_session_used: r.claude_session_used.unwrap_or(false),
            created_at: r.created_at,
            last_activity: r.last_activity.unwrap_or(r.created_at),
            // Tolleranti: un valore illeggibile vale «assente», il record si legge lo stesso.
            chat_id: r
                .chat_id
                .and_then(|v| v.as_str().map(String::from))
                .filter(|s| crate::chat::model::is_uuid(s))
                .map(|s| s.to_uppercase()),
            stop_reason: r.stop_reason.and_then(|v| serde_json::from_value(v).ok()),
        })
    }
}

impl TerminalRecord {
    pub fn claude_launch(&self) -> ClaudeLaunch {
        match &self.claude_session_id {
            None => ClaudeLaunch::ContinueLatest,
            Some(id) if self.claude_session_used => ClaudeLaunch::Resume(id.clone()),
            Some(id) => ClaudeLaunch::New(id.clone()),
        }
    }

    /// «Shell», poi «Shell 2», «Shell 3»…
    pub fn default_title(program: TerminalProgram, existing: &[TerminalRecord]) -> String {
        let n = existing.iter().filter(|r| r.program == program).count();
        if n == 0 {
            program.label().into()
        } else {
            format!("{} {}", program.label(), n + 1)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalsFile {
    pub version: i64,
    #[serde(rename = "projectID", deserialize_with = "uuid_str::deserialize")]
    pub project_id: String,
    pub terminals: Vec<TerminalRecord>,
}

/// Impostazioni del terminale (Impostazioni › Terminale), in `terminal-settings.json`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalSettings {
    pub font_name: String,
    #[serde(serialize_with = "swift_double")]
    pub font_size: f64,
    pub scrollback: i64,
    pub option_as_meta: bool,
    /// Vuoto = `$SHELL` (ripiego /bin/zsh).
    pub shell_path: String,
    pub default_program: TerminalProgram,
    /// T10a: minuti di attesa dopo cui un terminale agente non a schermo va in pausa (0 = mai).
    /// Chiave solo di Tauri: se l'app Swift riscrive il file la perde e torna il predefinito.
    /// Scritta solo se diversa dal predefinito (il file di Swift resta identico).
    #[serde(skip_serializing_if = "is_default_idle")]
    pub agent_idle_minutes: u32,
    /// T10a: tetto dei terminali agente vivi in tutta l'app. Chiave solo di Tauri, scritta solo se
    /// diversa dal predefinito.
    #[serde(skip_serializing_if = "is_default_max")]
    pub max_live_agents: u32,
    /// T10b: colori del terminale, «dal tema» (predefinito) o «classici» (xterm). Chiave solo di
    /// Tauri, scritta solo se diversa dal predefinito.
    #[serde(skip_serializing_if = "TerminalColors::is_default")]
    pub colors: TerminalColors,
    /// T10b: i terminali Claude ricevono `"theme": "light-ansi" | "dark-ansi"` (acceso per default).
    #[serde(skip_serializing_if = "is_true")]
    pub claude_theme_colors: bool,
    /// T10b: integrazione della shell (OSC 133) e segni sulle righe tue (acceso per default).
    #[serde(skip_serializing_if = "is_true")]
    pub shell_marks: bool,
    /// T11: all'apertura di un progetto riparte chi era vivo alla chiusura di Cortex (spento per
    /// default). Chiave solo di Tauri, scritta solo se accesa.
    #[serde(skip_serializing_if = "is_false")]
    pub reopen_live_terminals: bool,
}

/// T10b: da dove vengono i 16 colori ANSI del terminale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TerminalColors {
    #[default]
    Theme,
    Classic,
}

impl TerminalColors {
    fn is_default(&self) -> bool {
        *self == TerminalColors::Theme
    }
}

fn is_true(v: &bool) -> bool {
    *v
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_default_idle(v: &u32) -> bool {
    *v == DEFAULT_AGENT_IDLE_MINUTES
}

fn is_default_max(v: &u32) -> bool {
    *v == DEFAULT_MAX_LIVE_AGENTS
}

/// `Double` come lo scrive `JSONEncoder`: `13`, non `13.0`.
fn swift_double<S: Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        s.serialize_i64(*v as i64)
    } else {
        s.serialize_f64(*v)
    }
}

pub const SYSTEM_FONT: &str = "SF Mono";
pub const DEFAULT_FONT_SIZE: f64 = 13.0;
pub const FONT_SIZE_RANGE: (f64, f64) = (8.0, 36.0);
pub const SCROLLBACK_RANGE: (i64, i64) = (1_000, 100_000);
/// T10a: pausa per inattività, *default, modificabile*: 30 minuti, da 5 a 240 (0 = mai).
pub const DEFAULT_AGENT_IDLE_MINUTES: u32 = 30;
pub const AGENT_IDLE_RANGE: (u32, u32) = (5, 240);
/// T10a: tetto dei terminali agente vivi, *default, modificabile*: 6, da 1 a 20.
pub const DEFAULT_MAX_LIVE_AGENTS: u32 = 6;
pub const MAX_LIVE_AGENTS_RANGE: (u32, u32) = (1, 20);

impl Default for TerminalSettings {
    fn default() -> Self {
        TerminalSettings {
            font_name: SYSTEM_FONT.into(),
            font_size: DEFAULT_FONT_SIZE,
            scrollback: 10_000,
            option_as_meta: false,
            shell_path: String::new(),
            default_program: TerminalProgram::Shell,
            agent_idle_minutes: DEFAULT_AGENT_IDLE_MINUTES,
            max_live_agents: DEFAULT_MAX_LIVE_AGENTS,
            colors: TerminalColors::Theme,
            claude_theme_colors: true,
            shell_marks: true,
            reopen_live_terminals: false,
        }
    }
}

/// Chiavi mancanti, di tipo sbagliato o fuori scala = predefiniti (come `init(from:)` Swift).
impl<'de> Deserialize<'de> for TerminalSettings {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        let Some(o) = v.as_object() else {
            return Err(serde::de::Error::custom("impostazioni non valide"));
        };
        let f = TerminalSettings::default();
        Ok(TerminalSettings {
            font_name: o
                .get("fontName")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or(f.font_name),
            font_size: o
                .get("fontSize")
                .and_then(Value::as_f64)
                .unwrap_or(f.font_size),
            scrollback: o
                .get("scrollback")
                .and_then(Value::as_i64)
                .unwrap_or(f.scrollback),
            option_as_meta: o
                .get("optionAsMeta")
                .and_then(Value::as_bool)
                .unwrap_or(f.option_as_meta),
            shell_path: o
                .get("shellPath")
                .and_then(Value::as_str)
                .map(String::from)
                .unwrap_or(f.shell_path),
            default_program: o
                .get("defaultProgram")
                .and_then(|p| serde_json::from_value(p.clone()).ok())
                .unwrap_or(f.default_program),
            agent_idle_minutes: o
                .get("agentIdleMinutes")
                .and_then(Value::as_u64)
                .map(|v| v.min(u32::MAX as u64) as u32)
                .unwrap_or(f.agent_idle_minutes),
            max_live_agents: o
                .get("maxLiveAgents")
                .and_then(Value::as_u64)
                .map(|v| v.min(u32::MAX as u64) as u32)
                .unwrap_or(f.max_live_agents),
            colors: o
                .get("colors")
                .and_then(|p| serde_json::from_value(p.clone()).ok())
                .unwrap_or(f.colors),
            claude_theme_colors: o
                .get("claudeThemeColors")
                .and_then(Value::as_bool)
                .unwrap_or(f.claude_theme_colors),
            shell_marks: o
                .get("shellMarks")
                .and_then(Value::as_bool)
                .unwrap_or(f.shell_marks),
            reopen_live_terminals: o
                .get("reopenLiveTerminals")
                .and_then(Value::as_bool)
                .unwrap_or(f.reopen_live_terminals),
        }
        .normalized())
    }
}

impl TerminalSettings {
    pub fn normalized(mut self) -> Self {
        self.font_size = self
            .font_size
            .round()
            .clamp(FONT_SIZE_RANGE.0, FONT_SIZE_RANGE.1);
        self.scrollback = self
            .scrollback
            .clamp(SCROLLBACK_RANGE.0, SCROLLBACK_RANGE.1);
        if self.agent_idle_minutes != 0 {
            self.agent_idle_minutes = self
                .agent_idle_minutes
                .clamp(AGENT_IDLE_RANGE.0, AGENT_IDLE_RANGE.1);
        }
        self.max_live_agents = self
            .max_live_agents
            .clamp(MAX_LIVE_AGENTS_RANGE.0, MAX_LIVE_AGENTS_RANGE.1);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titoli_numerati() {
        assert_eq!(
            TerminalRecord::default_title(TerminalProgram::Shell, &[]),
            "Shell"
        );
        let one: TerminalRecord = serde_json::from_str(
            r#"{"id":"3F2504E0-4F89-11D3-9A0C-0305E82C3301","projectID":"3F2504E0-4F89-11D3-9A0C-0305E82C3302","title":"T","program":"shell","createdAt":"2026-11-30T10:00:00Z"}"#,
        )
        .unwrap();
        assert_eq!(one.workspace, ChatWorkspace::default());
        assert!(!one.claude_session_used);
        assert_eq!(one.last_activity, one.created_at);
        assert_eq!(
            TerminalRecord::default_title(TerminalProgram::Shell, std::slice::from_ref(&one)),
            "Shell 2"
        );
        assert_eq!(
            TerminalRecord::default_title(TerminalProgram::Claude, &[one]),
            "Claude Code"
        );
    }

    #[test]
    fn avvio_di_claude_dal_record() {
        let mut r: TerminalRecord = serde_json::from_str(
            r#"{"id":"3F2504E0-4F89-11D3-9A0C-0305E82C3301","projectID":"3F2504E0-4F89-11D3-9A0C-0305E82C3302","title":"C","program":"claude","claudeSessionID":"id-1","createdAt":"2026-11-30T10:00:00Z"}"#,
        )
        .unwrap();
        assert_eq!(r.claude_launch(), ClaudeLaunch::New("id-1".into()));
        r.claude_session_used = true;
        assert_eq!(r.claude_launch(), ClaudeLaunch::Resume("id-1".into()));
        r.claude_session_id = None;
        assert_eq!(r.claude_launch(), ClaudeLaunch::ContinueLatest);
    }

    #[test]
    fn impostazioni_con_default_e_in_scala() {
        let s: TerminalSettings = serde_json::from_str(
            r#"{"fontSize": 200, "scrollback": 5, "defaultProgram": "sconosciuto"}"#,
        )
        .unwrap();
        assert_eq!(s.font_size, 36.0);
        assert_eq!(s.scrollback, 1_000);
        assert_eq!(s.default_program, TerminalProgram::Shell);
        assert_eq!(s.font_name, SYSTEM_FONT);
        assert!(!s.option_as_meta);
        let j = serde_json::to_string(&TerminalSettings::default()).unwrap();
        assert!(j.contains("\"fontSize\":13,"), "{j}");
    }
}
