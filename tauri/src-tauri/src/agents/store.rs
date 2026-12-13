//! Agent registry (port of `AgentStore.swift`): `agents.json` and detection on the Mac, lazy, once per
//! launch (or «Detect again»), cached in memory. The chat settings Swift keeps in the same file
//! (`chat`) are kept as they are.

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
/// Fixed PATH to look for agents (tests and smokes): skips the login shell and the known folders.
pub const ENV_AGENTS_PATH: &str = "CORTEX_AGENTS_PATH";

/// The file as Swift writes it (`StoredFile` of `AgentStore`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentsFile {
    pub version: i64,
    pub providers: Vec<AgentProvider>,
    /// Swift's `ChatSettings`: not edited here, kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<Value>,
}

/// Swift's `ChatSettings()`, as `JSONEncoder` writes it.
pub fn default_chat_settings() -> Value {
    serde_json::json!({
        "defaultMode": "readOnly",
        "extraArguments": [],
        "hideEndMarker": false,
        "inactivityTimeout": 120,
        "model": ""
    })
}

/// A command ready for a process: no shell, arguments already split.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCommand {
    pub executable: String,
    pub arguments: Vec<String>,
    /// Ambiente completo, ordinato.
    pub environment: BTreeMap<String, String>,
    pub working_directory: String,
    /// Only the provider's variables: the only ones shown in the log (masked).
    pub provider_environment: BTreeMap<String, String>,
}

impl AgentCommand {
    /// For the log header: arguments quoted as in a shell, for reading only.
    pub fn display_string(&self) -> String {
        std::iter::once(&self.executable)
            .chain(self.arguments.iter())
            .map(|a| crate::terminal::command::quote(a))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// An agent for IPC (`list_agents`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub kind: AgentKind,
    pub name: String,
    pub executable: String,
    pub can_continue: bool,
    /// Dangerous flags in the arguments (red warning).
    pub dangerous: Vec<String>,
    /// `null` until detection has run.
    pub detection: Option<Detection>,
}

#[derive(Clone)]
pub struct AgentsConfig {
    /// PATH already known: skips the login shell and the known folders (tests, smokes).
    pub fixed_search_path: Option<String>,
    pub shell: String,
    pub home: Option<String>,
    pub path_timeout: Duration,
    pub version_timeout: Duration,
    /// I36: forced executables (`CORTEX_<AGENT>_BIN`, [`super::launch::override_var`]): no
    /// `--version`. One agent's override never changes another's detection.
    pub overrides: BTreeMap<AgentKind, String>,
    /// Base environment of the commands (`None` = the process's).
    pub base_env: Option<Vec<(String, String)>>,
}

impl AgentsConfig {
    pub fn from_env() -> Self {
        let fixed = std::env::var(ENV_AGENTS_PATH)
            .ok()
            .filter(|v| !v.trim().is_empty());
        let home = std::env::var(crate::platform::paths::HOME_ENV_KEY)
            .ok()
            .filter(|h| !h.is_empty());
        AgentsConfig {
            home: if fixed.is_some() { None } else { home },
            fixed_search_path: fixed,
            shell: crate::platform::process::shell_env()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| crate::platform::process::FALLBACK_SHELL.into()),
            path_timeout: Duration::from_secs(4),
            version_timeout: Duration::from_secs(4),
            overrides: AgentKind::ALL
                .into_iter()
                .filter_map(|k| {
                    let v = std::env::var(super::launch::override_var(k)?).ok()?;
                    (!v.is_empty()).then_some((k, v))
                })
                .collect(),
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
    /// Serializes detections (one at a time; the others wait for the outcome).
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

    /// Loads `agents.json`: missing kinds and defaults of previous versions go back to the defaults;
    /// unreadable file → set aside (only if writable); newer version → defaults.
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

    /// Atomic write like Swift (`.withoutEscapingSlashes`).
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

    /// Edits a provider (Settings › Agents) and saves; a changed executable is detected again.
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

    /// A provider's «Restore defaults».
    pub fn reset_to_default(&self, kind: AgentKind) -> CortexResult<()> {
        self.update(AgentProvider::defaults(kind))
    }

    /// Swift's `ChatSettings` (the `chat` key of `agents.json`), as it is.
    pub fn chat_settings(&self) -> Value {
        self.chat.lock().map(|c| c.clone()).unwrap_or_default()
    }

    /// Settings › Chat: changes `defaultMode` and `inactivityTimeout` leaving the rest as it is
    /// (`model`, `extraArguments`, `hideEndMarker`, future keys) and saves.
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

    /// Detects if not done yet (blocking: call it off the UI thread).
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

    /// «Detect again»: also rereads the login shell PATH.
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
        let (forced, others): (Vec<_>, Vec<_>) = providers
            .into_iter()
            .partition(|p| self.config.overrides.contains_key(&p.kind));
        let mut found = detect::detect_all(
            &others,
            &search_path,
            self.config.version_timeout,
            self.config.home.as_deref(),
            self.config.fixed_search_path.is_none(),
        );
        for p in forced {
            if let Some(path) = self.config.overrides.get(&p.kind) {
                found.push((
                    p.kind,
                    Detection::Available {
                        path: path.clone(),
                        version: None,
                        timed_out: false,
                    },
                ));
            }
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

    /// Found in a known folder outside PATH: it is appended.
    fn launch_path(search_path: &str, path: &str, provider: &AgentProvider) -> String {
        let dir = Path::new(path)
            .parent()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Review fix (T27 M1, caught by the T29b lint): the platform's list separator, not `:`.
        let sep = crate::platform::process::PATH_LIST_SEPARATOR;
        let parts: Vec<&str> = search_path.split(sep).collect();
        if !crate::platform::process::is_path_like(&provider.executable)
            && !parts.contains(&dir.as_str())
        {
            format!("{search_path}{sep}{dir}")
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
                detection.summary().trim_end_matches('.')
            ));
        };
        let launch = Self::launch_path(&search_path, &path, &provider);
        // I36: a Node script gets its `node` first (next to it, else the login shell's).
        let launch =
            super::launch::launch_path_with(kind, Path::new(&path), Some(&launch), || {
                detect::locate("node", &search_path, &[], None).map(std::path::PathBuf::from)
            })?
            .unwrap_or(launch);
        Ok((provider, path, launch))
    }

    /// Executable, provider and launch PATH for an agent in a terminal.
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

    /// Command to launch `kind` on a worktree (Sessions), from the cached detection.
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
        // On the templates, before the replacement: a prompt containing «--yolo» is not a flag.
        let dangerous = provider.dangerous_arguments();
        let arguments = provider.resolved_arguments(prompt, worktree, continuing);
        if !dangerous.is_empty() {
            return Err(format!(
                "Arguments not allowed: {} (they skip permissions).",
                dangerous.join(" ")
            ));
        }
        // Like terminals: no markers of a Claude Code session Cortex was started from.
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
