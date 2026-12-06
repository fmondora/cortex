//! Registro degli agenti (porta di `AgentStore.swift`): `agents.json` e rilevamento sul Mac, lazy,
//! una volta per avvio (o «Rileva di nuovo»), con cache in memoria. Le impostazioni della chat che
//! Swift tiene nello stesso file (`chat`) si conservano tali e quali.

use super::detect::{self, Detection};
use super::provider::{AgentKind, AgentProvider};
use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use crate::json_io;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const AGENTS_FILE: &str = "agents.json";
pub const AGENTS_VERSION: i64 = 1;
/// PATH fisso per cercare gli agenti (prove e smoke): salta la shell di login e le cartelle note.
pub const ENV_AGENTS_PATH: &str = "CORTEX_AGENTS_PATH";

/// Il file come lo scrive Swift (`StoredFile` di `AgentStore`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentsFile {
    pub version: i64,
    pub providers: Vec<AgentProvider>,
    /// `ChatSettings` di Swift: qui non si modifica, si conserva.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<Value>,
}

/// `ChatSettings()` di Swift, come lo scrive `JSONEncoder`.
pub fn default_chat_settings() -> Value {
    serde_json::json!({
        "defaultMode": "readOnly",
        "extraArguments": [],
        "hideEndMarker": false,
        "inactivityTimeout": 120,
        "model": ""
    })
}

/// Comando pronto per un processo: niente shell, argomenti già separati.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCommand {
    pub executable: String,
    pub arguments: Vec<String>,
    /// Ambiente completo, ordinato.
    pub environment: BTreeMap<String, String>,
    pub working_directory: String,
    /// Solo le variabili del provider: le uniche mostrate nel log (mascherate).
    pub provider_environment: BTreeMap<String, String>,
}

impl AgentCommand {
    /// Per l'intestazione del log: argomenti quotati come in shell, solo da leggere.
    pub fn display_string(&self) -> String {
        std::iter::once(&self.executable)
            .chain(self.arguments.iter())
            .map(|a| crate::terminal::command::quote(a))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Un agente per l'IPC (`list_agents`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub kind: AgentKind,
    pub name: String,
    pub executable: String,
    pub can_continue: bool,
    /// Flag pericolosi negli argomenti (avviso rosso).
    pub dangerous: Vec<String>,
    /// `null` finché il rilevamento non è stato fatto.
    pub detection: Option<Detection>,
}

#[derive(Clone)]
pub struct AgentsConfig {
    /// PATH già noto: salta la shell di login e le cartelle note (test, smoke).
    pub fixed_search_path: Option<String>,
    pub shell: String,
    pub home: Option<String>,
    pub path_timeout: Duration,
    pub version_timeout: Duration,
    /// Eseguibile di Claude forzato (`CORTEX_CLAUDE_BIN`): nessun `--version`.
    pub claude_override: Option<String>,
    /// Ambiente di base dei comandi (`None` = quello del processo).
    pub base_env: Option<Vec<(String, String)>>,
}

impl AgentsConfig {
    pub fn from_env() -> Self {
        let fixed = std::env::var(ENV_AGENTS_PATH)
            .ok()
            .filter(|v| !v.trim().is_empty());
        let home = std::env::var("HOME").ok().filter(|h| !h.is_empty());
        AgentsConfig {
            home: if fixed.is_some() { None } else { home },
            fixed_search_path: fixed,
            shell: std::env::var("SHELL")
                .ok()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "/bin/zsh".into()),
            path_timeout: Duration::from_secs(4),
            version_timeout: Duration::from_secs(4),
            claude_override: std::env::var(crate::chat::runner::ENV_CLAUDE_BIN)
                .ok()
                .filter(|v| !v.is_empty()),
            base_env: None,
        }
    }
}

#[derive(Default)]
struct Detected {
    search_path: Option<String>,
    detections: BTreeMap<AgentKind, Detection>,
}

pub struct AgentStore {
    file: PathBuf,
    gate: Arc<WriteGate>,
    config: AgentsConfig,
    providers: Mutex<Vec<AgentProvider>>,
    chat: Mutex<Value>,
    detected: Mutex<Detected>,
    /// Serializza i rilevamenti (uno alla volta; gli altri aspettano l'esito).
    detecting: Mutex<()>,
    pub warning: Mutex<Option<String>>,
}

impl AgentStore {
    pub fn new(gate: Arc<WriteGate>, config: AgentsConfig) -> Arc<Self> {
        let file = gate.path().join(AGENTS_FILE);
        let store = AgentStore {
            file,
            gate,
            config,
            providers: Mutex::new(AgentProvider::all_defaults()),
            chat: Mutex::new(default_chat_settings()),
            detected: Mutex::new(Detected::default()),
            detecting: Mutex::new(()),
            warning: Mutex::new(None),
        };
        store.load();
        Arc::new(store)
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    fn set_warning(&self, w: String) {
        if let Ok(mut g) = self.warning.lock() {
            *g = Some(w);
        }
    }

    /// Carica `agents.json`: tipi mancanti e default di versioni precedenti tornano ai default;
    /// file illeggibile → messo da parte (solo se scrivibile); versione più recente → default.
    pub fn load(&self) {
        let bytes = match std::fs::read(&self.file) {
            Ok(b) => b,
            Err(_) => return,
        };
        let stored = match serde_json::from_slice::<AgentsFile>(&bytes) {
            Ok(s) => s,
            Err(_) => {
                if self.gate.check().is_ok() {
                    let stamp = chrono::Utc::now().timestamp();
                    let backup = self
                        .file
                        .with_file_name(format!("agents.corrupt-{stamp}.json"));
                    let _ = std::fs::rename(&self.file, &backup);
                    self.set_warning(format!(
                        "agents.json was not readable and was renamed to {}.",
                        backup.file_name().unwrap_or_default().to_string_lossy()
                    ));
                } else {
                    self.set_warning(
                        "agents.json is not readable: the default commands are used.".into(),
                    );
                }
                return;
            }
        };
        if stored.version > AGENTS_VERSION {
            self.set_warning(
                "agents.json is from a newer version of Cortex: the default commands are used."
                    .into(),
            );
            return;
        }
        if let Some(chat) = stored.chat {
            *self.chat.lock().unwrap_or_else(|e| e.into_inner()) = chat;
        }
        let mut migrated = false;
        let providers: Vec<AgentProvider> = AgentKind::ALL
            .into_iter()
            .map(
                |kind| match stored.providers.iter().find(|p| p.kind == kind) {
                    None => AgentProvider::defaults(kind),
                    Some(p) if AgentProvider::legacy_defaults(kind).contains(p) => {
                        migrated = true;
                        AgentProvider::defaults(kind)
                    }
                    Some(p) => p.clone(),
                },
            )
            .collect();
        *self.providers.lock().unwrap_or_else(|e| e.into_inner()) = providers;
        if migrated {
            let _ = self.persist();
        }
    }

    pub fn stored_file(&self) -> AgentsFile {
        AgentsFile {
            version: AGENTS_VERSION,
            providers: self.providers(),
            chat: Some(self.chat.lock().map(|c| c.clone()).unwrap_or_default()),
        }
    }

    /// Scrittura atomica come Swift (`.withoutEscapingSlashes`).
    pub fn persist(&self) -> CortexResult<()> {
        self.gate.check()?;
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| CortexError::io("data folder", &e))?;
        }
        json_io::write_json_atomic_unescaped(&self.file, &self.stored_file())
    }

    pub fn providers(&self) -> Vec<AgentProvider> {
        self.providers.lock().map(|p| p.clone()).unwrap_or_default()
    }

    pub fn provider(&self, kind: AgentKind) -> AgentProvider {
        self.providers()
            .into_iter()
            .find(|p| p.kind == kind)
            .unwrap_or_else(|| AgentProvider::defaults(kind))
    }

    /// Modifica un provider (Impostazioni › Agenti) e salva; l'eseguibile cambiato si rileva di nuovo.
    pub fn update(&self, provider: AgentProvider) -> CortexResult<()> {
        let changed_exe = {
            let mut list = self.providers.lock().unwrap_or_else(|e| e.into_inner());
            let Some(i) = list.iter().position(|p| p.kind == provider.kind) else {
                return Ok(());
            };
            if list[i] == provider {
                return Ok(());
            }
            let changed = list[i].executable != provider.executable;
            list[i] = provider.clone();
            changed
        };
        self.persist()?;
        if changed_exe {
            if let Ok(mut d) = self.detected.lock() {
                d.detections.remove(&provider.kind);
            }
        }
        Ok(())
    }

    /// «Ripristina predefiniti» di un provider.
    pub fn reset_to_default(&self, kind: AgentKind) -> CortexResult<()> {
        self.update(AgentProvider::defaults(kind))
    }

    /// `ChatSettings` di Swift (la chiave `chat` di `agents.json`), così com'è.
    pub fn chat_settings(&self) -> Value {
        self.chat.lock().map(|c| c.clone()).unwrap_or_default()
    }

    /// Impostazioni › Chat: cambia `defaultMode` e `inactivityTimeout` lasciando com'è il resto
    /// (`model`, `extraArguments`, `hideEndMarker`, chiavi future) e salva.
    pub fn set_chat_settings(
        &self,
        default_mode: &str,
        inactivity_timeout: u64,
    ) -> CortexResult<()> {
        let next = {
            let current = self.chat_settings();
            let mut obj = match current {
                Value::Object(m) => m,
                _ => match default_chat_settings() {
                    Value::Object(m) => m,
                    _ => Default::default(),
                },
            };
            obj.insert("defaultMode".into(), Value::String(default_mode.into()));
            obj.insert("inactivityTimeout".into(), Value::from(inactivity_timeout));
            Value::Object(obj)
        };
        if next == self.chat_settings() {
            return Ok(());
        }
        let previous = std::mem::replace(
            &mut *self.chat.lock().unwrap_or_else(|e| e.into_inner()),
            next,
        );
        if let Err(e) = self.persist() {
            *self.chat.lock().unwrap_or_else(|e| e.into_inner()) = previous;
            return Err(e);
        }
        Ok(())
    }

    pub fn has_detected(&self) -> bool {
        self.detected
            .lock()
            .map(|d| d.search_path.is_some())
            .unwrap_or(false)
    }

    /// Rileva se non è ancora stato fatto (bloccante: da chiamare fuori dal thread della UI).
    pub fn ensure_detected(&self) {
        let _one = self.detecting.lock().unwrap_or_else(|e| e.into_inner());
        let missing = {
            let d = self.detected.lock().unwrap_or_else(|e| e.into_inner());
            d.search_path.is_none() || AgentKind::ALL.iter().any(|k| !d.detections.contains_key(k))
        };
        if missing {
            self.run_detection(!self.has_detected());
        }
    }

    /// «Rileva di nuovo»: rilegge anche il PATH della shell di login.
    pub fn redetect(&self) {
        let _one = self.detecting.lock().unwrap_or_else(|e| e.into_inner());
        self.run_detection(true);
    }

    fn run_detection(&self, resolve_path: bool) {
        let search_path = {
            let current = self
                .detected
                .lock()
                .ok()
                .and_then(|d| d.search_path.clone());
            match (resolve_path, current) {
                (false, Some(p)) => p,
                _ => match &self.config.fixed_search_path {
                    Some(p) => p.clone(),
                    None => detect::login_shell_path(&self.config.shell, self.config.path_timeout)
                        .unwrap_or_else(|| {
                            detect::fallback_path(
                                std::env::var("PATH").ok().as_deref(),
                                self.config.home.as_deref().unwrap_or("/"),
                            )
                        }),
                },
            }
        };
        let providers = self.providers();
        let (claude, others): (Vec<_>, Vec<_>) = providers
            .into_iter()
            .partition(|p| p.kind == AgentKind::Claude && self.config.claude_override.is_some());
        let mut found = detect::detect_all(
            &others,
            &search_path,
            self.config.version_timeout,
            self.config.home.as_deref(),
        );
        if let (Some(_), Some(path)) = (claude.first(), &self.config.claude_override) {
            found.push((
                AgentKind::Claude,
                Detection::Available {
                    path: path.clone(),
                    version: None,
                    timed_out: false,
                },
            ));
        }
        if let Ok(mut d) = self.detected.lock() {
            d.search_path = Some(search_path);
            d.detections = found.into_iter().collect();
        }
    }

    pub fn search_path(&self) -> Option<String> {
        self.detected
            .lock()
            .ok()
            .and_then(|d| d.search_path.clone())
    }

    pub fn detection(&self, kind: AgentKind) -> Option<Detection> {
        self.detected
            .lock()
            .ok()
            .and_then(|d| d.detections.get(&kind).cloned())
    }

    pub fn list(&self) -> Vec<AgentInfo> {
        self.providers()
            .into_iter()
            .map(|p| AgentInfo {
                kind: p.kind,
                name: p.name.clone(),
                executable: p.executable.clone(),
                can_continue: p.can_continue(),
                dangerous: p.dangerous_arguments(),
                detection: self.detection(p.kind),
            })
            .collect()
    }

    /// Trovato in una cartella nota fuori dal PATH: la si aggiunge in coda.
    fn launch_path(search_path: &str, path: &str, provider: &AgentProvider) -> String {
        let dir = Path::new(path)
            .parent()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default();
        let parts: Vec<&str> = search_path.split(':').collect();
        if !provider.executable.contains('/') && !parts.contains(&dir.as_str()) {
            format!("{search_path}:{dir}")
        } else {
            search_path.to_string()
        }
    }

    fn resolved(&self, kind: AgentKind) -> Result<(AgentProvider, String, String), String> {
        let provider = self.provider(kind);
        let (Some(search_path), Some(detection)) = (self.search_path(), self.detection(kind))
        else {
            return Err("Agent detection not finished yet.".into());
        };
        let Some(path) = detection.path().map(String::from) else {
            return Err(format!(
                "{} is not available: {}.",
                provider.name,
                detection.summary()
            ));
        };
        let launch = Self::launch_path(&search_path, &path, &provider);
        Ok((provider, path, launch))
    }

    /// Eseguibile, provider e PATH di lancio per un agente in un terminale.
    pub fn terminal_executable(
        &self,
        kind: AgentKind,
    ) -> Result<(AgentProvider, String, String), String> {
        self.resolved(kind)
    }

    fn base_env(&self) -> Vec<(String, String)> {
        self.config
            .base_env
            .clone()
            .unwrap_or_else(|| std::env::vars().collect())
    }

    /// Comando per lanciare `kind` su un worktree (Sessioni), dal rilevamento in cache.
    pub fn command(
        &self,
        kind: AgentKind,
        prompt: &str,
        worktree: &str,
        continuing: bool,
    ) -> Result<AgentCommand, String> {
        let provider = self.provider(kind);
        if continuing && !provider.can_continue() {
            return Err(format!(
                "{} has no arguments to continue the Session: set them in Settings › Agents.",
                provider.name
            ));
        }
        let (provider, path, launch) = self.resolved(kind)?;
        // Sui modelli, prima della sostituzione: un prompt che contiene «--yolo» non è un flag.
        let dangerous = provider.dangerous_arguments();
        let arguments = provider.resolved_arguments(prompt, worktree, continuing);
        if !dangerous.is_empty() {
            return Err(format!(
                "Arguments not allowed: {} (they skip permissions).",
                dangerous.join(" ")
            ));
        }
        // Come i terminali: niente marcatori di una sessione di Claude Code da cui Cortex è partito.
        let mut environment: BTreeMap<String, String> = self
            .base_env()
            .into_iter()
            .filter(|(k, _)| !crate::terminal::command::INHERITED_MARKERS.contains(&k.as_str()))
            .collect();
        environment.insert("PATH".into(), launch);
        for (k, v) in &provider.environment {
            environment.insert(k.clone(), v.clone());
        }
        Ok(AgentCommand {
            executable: path,
            arguments,
            environment,
            working_directory: worktree.to_string(),
            provider_environment: provider.environment.clone(),
        })
    }
}
