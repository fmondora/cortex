//! Un agente da riga di comando (porta di `AgentProvider.swift`): eseguibile e argomenti in array
//! (con i segnaposto `{prompt}` e `{worktree}`), variabili d'ambiente. Mai interpretato da una
//! shell. Persistito in `agents.json` con le chiavi di Swift.

use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

pub const PROMPT: &str = "{prompt}";
pub const WORKTREE: &str = "{worktree}";
/// Modello locale (Ollama) dei default di Codex e Qwen.
pub const DEFAULT_LOCAL_MODEL: &str = "gemma4:26b-a4b-it-q8_0";
pub const OLLAMA_BASE_URL: &str = "http://127.0.0.1:11434/v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentKind {
    Claude,
    Codex,
    Qwen,
    Gemini,
    Grok,
    Custom,
}

impl AgentKind {
    /// Nell'ordine di `Kind.allCases` (l'ordine dei provider in `agents.json`).
    pub const ALL: [AgentKind; 6] = [
        AgentKind::Claude,
        AgentKind::Codex,
        AgentKind::Qwen,
        AgentKind::Gemini,
        AgentKind::Grok,
        AgentKind::Custom,
    ];

    pub fn id(self) -> &'static str {
        match self {
            AgentKind::Claude => "claude",
            AgentKind::Codex => "codex",
            AgentKind::Qwen => "qwen",
            AgentKind::Gemini => "gemini",
            AgentKind::Grok => "grok",
            AgentKind::Custom => "custom",
        }
    }

    pub fn from_id(id: &str) -> Option<AgentKind> {
        AgentKind::ALL.into_iter().find(|k| k.id() == id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentProvider {
    pub kind: AgentKind,
    pub name: String,
    /// Nome da cercare nel PATH (`claude`) oppure percorso assoluto (anche con `~`).
    pub executable: String,
    pub arguments: Vec<String>,
    pub continue_arguments: Vec<String>,
    /// Ordinato per chiave (come `.sortedKeys`).
    pub environment: BTreeMap<String, String>,
}

/// Lettura come `init(from:)` Swift: senza `environment` = vuoto; senza `continueArguments` prende
/// quelli predefiniti solo se gli argomenti sono i predefiniti (altrimenti vuoti).
impl<'de> Deserialize<'de> for AgentProvider {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Raw {
            kind: AgentKind,
            name: String,
            executable: String,
            arguments: Vec<String>,
            continue_arguments: Option<Vec<String>>,
            environment: Option<BTreeMap<String, String>>,
        }
        let r = Raw::deserialize(d)?;
        let fallback = AgentProvider::defaults(r.kind);
        let continue_arguments = r.continue_arguments.unwrap_or_else(|| {
            if r.arguments == fallback.arguments {
                fallback.continue_arguments.clone()
            } else {
                vec![]
            }
        });
        Ok(AgentProvider {
            kind: r.kind,
            name: r.name,
            executable: r.executable,
            arguments: r.arguments,
            continue_arguments,
            environment: r.environment.unwrap_or_default(),
        })
    }
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn env(v: &[(&str, &str)]) -> BTreeMap<String, String> {
    v.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

impl AgentProvider {
    pub fn id(&self) -> &'static str {
        self.kind.id()
    }

    /// I default di Swift (nessuno salta i permessi: un test lo verifica).
    pub fn defaults(kind: AgentKind) -> AgentProvider {
        let m = DEFAULT_LOCAL_MODEL;
        let (name, executable, arguments, continue_arguments, environment) = match kind {
            AgentKind::Claude => (
                "Claude Code",
                "claude",
                s(&[
                    "-p",
                    PROMPT,
                    "--permission-mode",
                    "acceptEdits",
                    "--allowedTools",
                    "Bash Edit Write Read Glob Grep",
                ]),
                s(&[
                    "-p",
                    PROMPT,
                    "--continue",
                    "--permission-mode",
                    "acceptEdits",
                    "--allowedTools",
                    "Bash Edit Write Read Glob Grep",
                ]),
                env(&[("CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS", "60000")]),
            ),
            AgentKind::Codex => (
                "Codex",
                "codex",
                s(&[
                    "exec",
                    "--oss",
                    "--local-provider",
                    "ollama",
                    "-m",
                    m,
                    "--sandbox",
                    "workspace-write",
                    "--color",
                    "never",
                    "-C",
                    WORKTREE,
                    PROMPT,
                ]),
                s(&[
                    "exec",
                    "resume",
                    "--last",
                    "-m",
                    m,
                    "-c",
                    "model_provider=ollama",
                    "-c",
                    "sandbox_mode=workspace-write",
                    PROMPT,
                ]),
                BTreeMap::new(),
            ),
            AgentKind::Qwen => (
                "Qwen Code",
                "qwen",
                s(&[
                    "--auth-type",
                    "openai",
                    "-m",
                    m,
                    "--approval-mode",
                    "auto-edit",
                    "--output-format",
                    "text",
                    PROMPT,
                ]),
                s(&[
                    "--continue",
                    "--auth-type",
                    "openai",
                    "-m",
                    m,
                    "--approval-mode",
                    "auto-edit",
                    "--output-format",
                    "text",
                    PROMPT,
                ]),
                env(&[
                    ("OPENAI_BASE_URL", OLLAMA_BASE_URL),
                    ("OPENAI_API_KEY", "local"),
                ]),
            ),
            AgentKind::Gemini => (
                "Gemini CLI",
                "gemini",
                s(&["-p", PROMPT, "--approval-mode", "auto_edit"]),
                s(&[
                    "--resume",
                    "latest",
                    "-p",
                    PROMPT,
                    "--approval-mode",
                    "auto_edit",
                ]),
                BTreeMap::new(),
            ),
            AgentKind::Grok => (
                "Grok Build",
                "grok",
                s(&[
                    "-p",
                    PROMPT,
                    "--permission-mode",
                    "acceptEdits",
                    "--cwd",
                    WORKTREE,
                    "--output-format",
                    "plain",
                    "--no-alt-screen",
                ]),
                s(&[
                    "-p",
                    PROMPT,
                    "--continue",
                    "--permission-mode",
                    "acceptEdits",
                    "--cwd",
                    WORKTREE,
                    "--output-format",
                    "plain",
                    "--no-alt-screen",
                ]),
                BTreeMap::new(),
            ),
            AgentKind::Custom => ("Personalizzato", "", s(&[PROMPT]), vec![], BTreeMap::new()),
        };
        AgentProvider {
            kind,
            name: name.into(),
            executable: executable.into(),
            arguments,
            continue_arguments,
            environment,
        }
    }

    pub fn all_defaults() -> Vec<AgentProvider> {
        AgentKind::ALL.into_iter().map(Self::defaults).collect()
    }

    /// Default delle versioni precedenti (mai personalizzati): passano ai default attuali.
    pub fn legacy_defaults(kind: AgentKind) -> Vec<AgentProvider> {
        match kind {
            AgentKind::Codex => vec![AgentProvider {
                kind,
                name: "Codex".into(),
                executable: "codex".into(),
                arguments: s(&[
                    "exec",
                    "--sandbox",
                    "workspace-write",
                    "--color",
                    "never",
                    "-C",
                    WORKTREE,
                    PROMPT,
                ]),
                continue_arguments: vec![],
                environment: BTreeMap::new(),
            }],
            AgentKind::Qwen => vec![AgentProvider {
                kind,
                name: "Qwen Code".into(),
                executable: "qwen".into(),
                arguments: s(&[
                    "--approval-mode",
                    "auto-edit",
                    "--output-format",
                    "text",
                    PROMPT,
                ]),
                continue_arguments: vec![],
                environment: BTreeMap::new(),
            }],
            _ => vec![],
        }
    }

    pub fn is_default(&self) -> bool {
        *self == Self::defaults(self.kind)
    }

    pub fn can_continue(&self) -> bool {
        !self.continue_arguments.is_empty()
    }

    /// Cartelle d'installazione note, cercate dopo il PATH (`~/.grok/bin`).
    pub fn known_directories(kind: AgentKind, home: &str) -> Vec<String> {
        match kind {
            AgentKind::Grok => vec![format!("{}/.grok/bin", home.trim_end_matches('/'))],
            _ => vec![],
        }
    }

    /// Argomenti finali: segnaposto sostituiti in un solo passaggio; il prompt resta un argomento.
    pub fn resolved_arguments(
        &self,
        prompt: &str,
        worktree: &str,
        continuing: bool,
    ) -> Vec<String> {
        let prompt = safe_prompt(prompt);
        let values = [(PROMPT, prompt.as_str()), (WORKTREE, worktree)];
        let list = if continuing {
            &self.continue_arguments
        } else {
            &self.arguments
        };
        list.iter().map(|t| substitute(t, &values)).collect()
    }

    /// Argomenti che saltano permessi o sandbox (in entrambi gli elenchi, senza ripetizioni).
    pub fn dangerous_arguments(&self) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        dangerous_arguments(&self.arguments)
            .into_iter()
            .chain(dangerous_arguments(&self.continue_arguments))
            .filter(|a| seen.insert(a.clone()))
            .collect()
    }

    pub fn configuration_issues(&self) -> Vec<String> {
        let mut issues = vec![];
        if self.executable.trim().is_empty() {
            issues.push("Manca l'eseguibile.".into());
        }
        if !self.arguments.iter().any(|a| a.contains(PROMPT)) {
            issues.push(
                "Nessun argomento contiene {prompt}: il prompt non verrà passato all'agente."
                    .into(),
            );
        }
        if self.can_continue() && !self.continue_arguments.iter().any(|a| a.contains(PROMPT)) {
            issues.push("Nessun argomento per continuare contiene {prompt}: i messaggi di seguito non verranno passati all'agente.".into());
        }
        issues
    }
}

/// Se il prompt comincia con «-» gli si antepone uno spazio (la CLI non lo scambia per un'opzione).
pub fn safe_prompt(prompt: &str) -> String {
    crate::chat::runner::safe_prompt(prompt)
}

/// Sostituzione in un solo passaggio: un `{worktree}` scritto nel prompt resta testo.
pub fn substitute(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::new();
    let mut rest = template;
    'outer: while !rest.is_empty() {
        for (ph, v) in values {
            if let Some(after) = rest.strip_prefix(ph) {
                out.push_str(v);
                rest = after;
                continue 'outer;
            }
        }
        let c = rest.chars().next().unwrap_or_default();
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// Flag che saltano conferme o sandbox (stessa regola di `AgentSafety` e della chat).
pub fn dangerous_arguments(args: &[String]) -> Vec<String> {
    crate::chat::permissions::dangerous_arguments(args)
}

/// Variabili d'ambiente: valori sensibili mascherati nel log.
pub mod environment {
    pub const SENSITIVE: [&str; 9] = [
        "KEY", "TOKEN", "SECRET", "PASSWORD", "PASS", "AUTH", "CRED", "COOKIE", "PRIVATE",
    ];
    pub const MASK: &str = "••••••";

    pub fn is_sensitive(name: &str) -> bool {
        let u = name.to_uppercase();
        SENSITIVE.iter().any(|f| u.contains(f))
    }

    /// Maschera per i nomi sensibili; un URL perde utente e password.
    pub fn display_value(name: &str, value: &str) -> String {
        if is_sensitive(name) {
            return MASK.into();
        }
        let Some(scheme) = value.find("://") else {
            return value.into();
        };
        let after = &value[scheme + 3..];
        let authority_end = after.find(['/', '?', '#']).unwrap_or(after.len());
        match after[..authority_end].rfind('@') {
            Some(at) => format!("{}{}{}", &value[..scheme + 3], MASK, &after[at..]),
            None => value.into(),
        }
    }

    /// «NOME=valore» in ordine alfabetico, segreti mascherati.
    pub fn display_lines(env: &std::collections::BTreeMap<String, String>) -> Vec<String> {
        env.iter()
            .map(|(k, v)| format!("{k}={}", display_value(k, v)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nessun_default_salta_i_permessi() {
        for p in AgentProvider::all_defaults() {
            assert!(p.dangerous_arguments().is_empty(), "{:?}", p.kind);
        }
    }

    #[test]
    fn segnaposto_in_un_passaggio_e_prompt_con_trattino() {
        let mut p = AgentProvider::defaults(AgentKind::Custom);
        p.arguments = s(&["--w", "{worktree}", "{prompt}", "x{prompt}y"]);
        let a = p.resolved_arguments("usa {worktree}", "/tmp/w", false);
        assert_eq!(
            a,
            s(&["--w", "/tmp/w", "usa {worktree}", "xusa {worktree}y"])
        );
        assert_eq!(p.resolved_arguments("-rf", "/w", false)[2], " -rf");
    }

    #[test]
    fn continue_arguments_mancanti_come_swift() {
        let j = r#"{"kind":"qwen","name":"Q","executable":"qwen","arguments":["--auth-type","openai","-m","gemma4:26b-a4b-it-q8_0","--approval-mode","auto-edit","--output-format","text","{prompt}"]}"#;
        let p: AgentProvider = serde_json::from_str(j).unwrap();
        assert_eq!(
            p.continue_arguments,
            AgentProvider::defaults(AgentKind::Qwen).continue_arguments
        );
        assert!(p.environment.is_empty());
        let j = r#"{"kind":"qwen","name":"Q","executable":"qwen","arguments":["{prompt}"]}"#;
        let p: AgentProvider = serde_json::from_str(j).unwrap();
        assert!(p.continue_arguments.is_empty());
    }

    #[test]
    fn maschera_dei_valori() {
        use environment::*;
        assert_eq!(display_value("OPENAI_API_KEY", "x"), MASK);
        assert_eq!(
            display_value("URL", "http://u:p@host/x"),
            format!("http://{MASK}@host/x")
        );
        assert_eq!(display_value("URL", "http://host/a@b"), "http://host/a@b");
    }
}
