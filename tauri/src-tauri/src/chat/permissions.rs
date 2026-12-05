//! Permessi delle chat (porta di `Cortex/Models/ChatPermissions.swift` e
//! `Cortex/Stores/ChatPermissionDefaults.swift`): Bash, impostazioni del progetto, MCP; validazione
//! delle regole; proposte per i rifiuti; predefiniti per progetto in `chat-permissions.json`.

use super::model::{ChatMode, ChatPermissionDenial, DenialKind};
use crate::error::{CortexError, CortexResult};
use crate::json_io;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum BashAccess {
    #[default]
    Off,
    Rules,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum McpAccess {
    #[default]
    None,
    All,
    Allowlist,
}

/// Permessi extra di una chat (o predefiniti di un progetto). Tutto spento = sicuro.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Default)]
pub struct ChatPermissions {
    pub bash: BashAccess,
    #[serde(rename = "bashRules")]
    pub bash_rules: Vec<String>,
    #[serde(rename = "projectServers")]
    pub project_servers: bool,
    pub mcp: McpAccess,
    #[serde(rename = "mcpRules")]
    pub mcp_rules: Vec<String>,
}

/// Tollerante come Swift: valori sconosciuti tornano spenti, le regole non valide si scartano.
impl<'de> Deserialize<'de> for ChatPermissions {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        let obj = v
            .as_object()
            .ok_or_else(|| serde::de::Error::custom("permessi non validi"))?;
        fn get<T: serde::de::DeserializeOwned + Default>(
            o: &serde_json::Map<String, serde_json::Value>,
            k: &str,
        ) -> T {
            o.get(k)
                .and_then(|v| T::deserialize(v.clone()).ok())
                .unwrap_or_default()
        }
        let bash_rules: Vec<String> = get(obj, "bashRules");
        let mcp_rules: Vec<String> = get(obj, "mcpRules");
        Ok(ChatPermissions {
            bash: get(obj, "bash"),
            bash_rules: bash_rules
                .into_iter()
                .filter(|r| issue_bash(r).is_none())
                .collect(),
            project_servers: get(obj, "projectServers"),
            mcp: get(obj, "mcp"),
            mcp_rules: mcp_rules
                .into_iter()
                .filter(|r| issue_mcp(r).is_none())
                .collect(),
        })
    }
}

impl ChatPermissions {
    /// Bash su una cartella equivale a poterci scrivere: prende il lock.
    pub fn writes(&self) -> bool {
        self.bash != BashAccess::Off
    }

    pub fn has_extras(&self) -> bool {
        self.bash != BashAccess::Off || self.project_servers || self.mcp != McpAccess::None
    }

    pub fn active_mcp_rules(&self) -> &[String] {
        if self.mcp == McpAccess::None {
            &[]
        } else {
            &self.mcp_rules
        }
    }

    pub fn mcp_allowed(&self, known: &[String]) -> Vec<String> {
        let mut rules: Vec<String> = vec![];
        if self.mcp == McpAccess::All {
            rules.extend(known.iter().cloned());
        }
        rules.extend(self.active_mcp_rules().iter().cloned());
        let mut seen = std::collections::HashSet::new();
        rules.retain(|r| seen.insert(r.clone()));
        rules
    }

    pub fn issues(&self) -> Vec<String> {
        let mut out = vec![];
        for r in &self.bash_rules {
            if let Some(i) = issue_bash(r) {
                out.push(format!("{r}: {i}"));
            }
        }
        for r in &self.mcp_rules {
            if let Some(i) = issue_mcp(r) {
                out.push(format!("{r}: {i}"));
            }
        }
        out
    }

    /// Aggiunge una regola (Bash o MCP) attivando la categoria se era spenta.
    pub fn adding(&self, rule: &str) -> ChatPermissions {
        let mut c = self.clone();
        let rule = rule.trim().to_string();
        if is_bash(&rule) {
            if !c.bash_rules.contains(&rule) {
                c.bash_rules.push(rule);
            }
            if c.bash == BashAccess::Off {
                c.bash = BashAccess::Rules;
            }
        } else if is_mcp(&rule) {
            if !c.mcp_rules.contains(&rule) {
                c.mcp_rules.push(rule);
            }
            if c.mcp == McpAccess::None {
                c.mcp = McpAccess::Allowlist;
            }
        }
        c
    }

    pub fn allows_bash(&self, command: &str) -> bool {
        match self.bash {
            BashAccess::Off => false,
            BashAccess::Full => true,
            BashAccess::Rules => self.bash_rules.iter().any(|r| bash_rule_covers(r, command)),
        }
    }

    pub fn allows_mcp(&self, tool: &str, known: &[String]) -> bool {
        self.mcp_allowed(known)
            .iter()
            .any(|r| mcp_rule_covers(r, tool))
    }

    /// Riassunto di una riga.
    pub fn summary(&self) -> String {
        let mut parts = vec![];
        match self.bash {
            BashAccess::Off => {}
            BashAccess::Rules => parts.push(format!("Bash: regole ({})", self.bash_rules.len())),
            BashAccess::Full => parts.push("Bash: completo".into()),
        }
        match self.mcp {
            McpAccess::None => {}
            McpAccess::All => parts.push("MCP: tutti".into()),
            McpAccess::Allowlist => parts.push(format!("MCP: regole ({})", self.mcp_rules.len())),
        }
        if self.project_servers {
            parts.push("Progetto: impostazioni caricate".into());
        }
        parts.join(" · ")
    }
}

/* ---------- Regole ---------- */

const SHELL_META: &str = ";&|<>$`(){}[]*?!\\\"'#";

const WRAPPERS: &[&str] = &[
    "env",
    "sudo",
    "su",
    "doas",
    "eval",
    "exec",
    "xargs",
    "nohup",
    "time",
    "command",
    "builtin",
    "nice",
    "timeout",
    "watch",
    "osascript",
    "find",
    "script",
    "caffeinate",
    "source",
    ".",
    "claude",
    "xcrun",
    "arch",
    "sandbox-exec",
    "screen",
    "tmux",
    "stdbuf",
    "flock",
    "parallel",
    "unbuffer",
    "jrunscript",
    "open",
];

const INTERPRETERS: &[&str] = &[
    "sh", "bash", "zsh", "fish", "dash", "ksh", "csh", "tcsh", "pwsh", "tclsh", "wish", "expect",
    "python", "python3", "node", "ruby", "perl", "php", "lua", "deno", "bun", "awk", "gawk", "npx",
    "bunx", "uvx", "pipx",
];

const CODE_RUNNING_SUBCOMMANDS: &[&str] = &[
    "npm exec",
    "npm x",
    "pnpm exec",
    "pnpm dlx",
    "yarn exec",
    "yarn dlx",
    "uv run",
    "uv tool",
    "poetry run",
    "pip install",
    "pip3 install",
    "go run",
    "docker run",
    "docker exec",
    "kubectl exec",
    "git config",
    "gh alias",
    "swift package",
    "git submodule",
    "gh extension",
];

const EXACT_SUBCOMMANDS: &[&str] = &[
    "git push",
    "git pull",
    "git fetch",
    "git clone",
    "git ls-remote",
];

pub const SUBCOMMAND_PROGRAMS: &[&str] = &[
    "git",
    "gh",
    "npm",
    "pnpm",
    "yarn",
    "cargo",
    "docker",
    "kubectl",
    "brew",
    "go",
    "uv",
    "pip",
    "pip3",
    "terraform",
    "gcloud",
    "az",
    "aws",
    "make",
    "just",
    "poetry",
    "swift",
];

pub const EXACT_PROGRAMS: &[&str] = &[
    "rm",
    "rmdir",
    "mv",
    "cp",
    "chmod",
    "chown",
    "dd",
    "kill",
    "killall",
    "pkill",
    "curl",
    "wget",
    "ssh",
    "scp",
    "rsync",
    "launchctl",
    "defaults",
    "tar",
];

const PREFIX_SAFE_SUBCOMMANDS: &[&str] = &[
    "git status",
    "git blame",
    "swift build",
    "swift test",
    "cargo build",
    "cargo test",
    "npm test",
];

const DANGEROUS_FRAGMENTS: &[&str] = &[
    "dangerously",
    "yolo",
    "danger-full-access",
    "bypasspermissions",
    "always-approve",
    "bypass-approvals",
    "skip-permissions",
];

/// Argomenti che saltano permessi o sandbox (`AgentSafety`).
pub fn dangerous_arguments(args: &[String]) -> Vec<String> {
    args.iter()
        .filter(|a| {
            let l = a.to_lowercase();
            a.as_str() == "-y" || DANGEROUS_FRAGMENTS.iter().any(|f| l.contains(f))
        })
        .cloned()
        .collect()
}

pub fn program_name(program: &str) -> String {
    program.rsplit('/').next().unwrap_or(program).to_lowercase()
}

pub fn is_bash(rule: &str) -> bool {
    rule.starts_with("Bash(")
}

pub fn is_mcp(rule: &str) -> bool {
    rule.starts_with("mcp__")
}

fn common_issue(rule: &str) -> Option<String> {
    if rule.trim().is_empty() {
        return Some("regola vuota.".into());
    }
    if rule.chars().any(|c| c.is_control()) {
        return Some("la regola non può andare a capo né contenere caratteri di controllo.".into());
    }
    if !dangerous_arguments(&[rule.to_string()]).is_empty() {
        return Some("non ammessa: salta i permessi.".into());
    }
    None
}

/// `None` = regola Bash valida.
pub fn issue_bash(rule: &str) -> Option<String> {
    if let Some(i) = common_issue(rule) {
        return Some(i);
    }
    if !(rule.starts_with("Bash(") && rule.ends_with(')') && rule.chars().count() > 6) {
        return Some("una regola Bash si scrive Bash(prefisso:*) o Bash(comando).".into());
    }
    let inner = &rule[5..rule.len() - 1];
    let wildcard = inner.ends_with(":*") || inner.ends_with(" *");
    let prefix = if wildcard {
        &inner[..inner.len() - 2]
    } else {
        inner
    };
    let trimmed = prefix.trim_matches(|c: char| c == ' ' || c == '\t');
    if trimmed.is_empty() || trimmed == "*" || trimmed == ":" {
        return Some("Bash(*) è Bash completo: sceglilo come «Completo», non come regola.".into());
    }
    if trimmed != prefix {
        return Some("niente spazi all'inizio o alla fine del comando.".into());
    }
    if prefix.chars().any(|c| SHELL_META.contains(c)) {
        return Some(
            "metacaratteri di shell non ammessi: usa Bash(prefisso:*) con un comando semplice."
                .into(),
        );
    }
    let words: Vec<&str> = prefix.split(' ').filter(|w| !w.is_empty()).collect();
    let program = words.first().copied().unwrap_or(prefix);
    let name = program_name(program);
    if program.contains('=') {
        return Some(format!("comincia con un'assegnazione di variabile ({program}): cambia l'ambiente del comando, non ammessa."));
    }
    if WRAPPERS.contains(&name.as_str()) {
        return Some(format!("«{program}» esegue altri comandi: una regola che comincia con «{program}» equivale a Bash completo."));
    }
    if wildcard
        && INTERPRETERS.contains(&name.as_str())
        && (words.len() == 1 || words[1].starts_with('-'))
    {
        return Some(format!("«{program}» senza uno script esegue codice arbitrario: equivale a Bash completo. Indica lo script (es. Bash({program} scripts/x:*))."));
    }
    if wildcard && SUBCOMMAND_PROGRAMS.contains(&name.as_str()) {
        if words.len() == 1 || words[1].starts_with('-') {
            return Some(format!("troppo larga: indica il sottocomando subito dopo «{program}» (es. Bash({program} status:*))."));
        }
        let pair = format!("{name} {}", words[1].to_lowercase());
        if CODE_RUNNING_SUBCOMMANDS.contains(&pair.as_str()) {
            return Some(format!(
                "«{program} {}» esegue comandi o pacchetti qualunque: equivale a Bash completo.",
                words[1]
            ));
        }
        if EXACT_SUBCOMMANDS.contains(&pair.as_str()) {
            return Some(format!("«{program} {}» parla con i remoti (opzioni come --upload-pack eseguono comandi): consenti solo il comando esatto.", words[1]));
        }
    }
    if wildcard && EXACT_PROGRAMS.contains(&name.as_str()) {
        return Some(format!(
            "«{program}» modifica o cancella: consenti solo il comando esatto, senza «:*»."
        ));
    }
    None
}

fn mcp_name_ok(body: &str) -> bool {
    !body.is_empty()
        && !body.starts_with('_')
        && body
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// `None` = regola MCP valida.
pub fn issue_mcp(rule: &str) -> Option<String> {
    if let Some(i) = common_issue(rule) {
        return Some(i);
    }
    if rule == "mcp__*" || rule == "mcp__" {
        return Some("non esiste un jolly per tutti i server: scegli «Tutti».".into());
    }
    let Some(mut body) = rule.strip_prefix("mcp__") else {
        return Some("una regola MCP si scrive mcp__server o mcp__server__strumento.".into());
    };
    if let Some(b) = body.strip_suffix("__*") {
        body = b;
    }
    if !mcp_name_ok(body) {
        return Some(
            "nome non valido: solo lettere, cifre, «_» e «-» (es. mcp__server__strumento).".into(),
        );
    }
    None
}

/// Qualunque regola.
pub fn issue(rule: &str) -> Option<String> {
    let rule = rule.trim();
    if is_bash(rule) {
        return issue_bash(rule);
    }
    if is_mcp(rule) {
        return issue_mcp(rule);
    }
    if let Some(i) = common_issue(rule) {
        return Some(i);
    }
    Some("regola non riconosciuta: usa Bash(prefisso:*) o mcp__server[__strumento].".into())
}

/// Server di uno strumento MCP: `mcp__fx__ping` → `mcp__fx`.
pub fn mcp_server_of_tool(name: &str) -> Option<String> {
    let body = name.strip_prefix("mcp__")?;
    let (server, _) = body.split_once("__")?;
    if server.is_empty() {
        None
    } else {
        Some(format!("mcp__{server}"))
    }
}

pub fn mcp_rule_covers(rule: &str, tool: &str) -> bool {
    if rule == tool {
        return true;
    }
    let server = rule.strip_suffix("__*").unwrap_or(rule);
    mcp_server_of_tool(tool).as_deref() == Some(server)
        && !server.get(5..).unwrap_or("").contains("__")
}

pub fn bash_rule_covers(rule: &str, command: &str) -> bool {
    if !(rule.starts_with("Bash(") && rule.ends_with(')')) {
        return false;
    }
    let inner = &rule[5..rule.len() - 1];
    let command = command.trim();
    if inner.ends_with(":*") || inner.ends_with(" *") {
        let prefix = &inner[..inner.len() - 2];
        return command == prefix || command.starts_with(&format!("{prefix} "));
    }
    command == inner
}

/// Server dichiarati nel `.mcp.json` della cartella.
pub fn project_mcp_servers(directory: &str) -> Vec<String> {
    let Ok(bytes) = std::fs::read(Path::new(directory).join(".mcp.json")) else {
        return vec![];
    };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return vec![];
    };
    let Some(servers) = v.get("mcpServers").and_then(|s| s.as_object()) else {
        return vec![];
    };
    let mut names: Vec<&String> = servers.keys().collect();
    names.sort();
    names
        .into_iter()
        .map(|n| {
            let safe: String = n
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            format!("mcp__{safe}")
        })
        .collect()
}

/* ---------- Proposte per i rifiuti ---------- */

/// Cosa proporre per un'azione negata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Suggestion {
    /// Una regola; per MCP un'alternativa più larga (il server).
    Rule {
        rule: String,
        alternative: Option<String>,
        note: Option<String>,
    },
    EnableProjectServers {
        server: String,
    },
    SwitchToEdit,
    AlreadyAllowed {
        text: String,
    },
    Explain {
        text: String,
    },
}

fn is_workspace_script(program: &str) -> bool {
    program.contains('/')
        && !program.starts_with('/')
        && !program.starts_with('~')
        && !program.split('/').any(|p| p == "..")
}

/// Divide su `&&`, `||`, `;`, `|` e a capo (rispettando le virgolette). `None` = virgolette aperte.
pub fn simple_commands(command: &str) -> Option<Vec<Vec<String>>> {
    let mut commands = vec![];
    let mut words: Vec<String> = vec![];
    let mut word = String::new();
    let mut has_word = false;
    let mut quote: Option<char> = None;
    let chars: Vec<char> = command.chars().collect();
    let mut i = 0;
    let end_word = |words: &mut Vec<String>, word: &mut String, has_word: &mut bool| {
        if *has_word {
            words.push(std::mem::take(word));
        }
        word.clear();
        *has_word = false;
    };
    while i < chars.len() {
        let c = chars[i];
        if let Some(open) = quote {
            if c == open {
                quote = None;
            } else {
                word.push(c);
            }
        } else if c == '\'' || c == '"' {
            quote = Some(c);
            has_word = true;
        } else if c == '\\' && i + 1 < chars.len() {
            i += 1;
            word.push(chars[i]);
            has_word = true;
        } else if c == ';' || c == '|' || c == '&' || c == '\n' || c == '\r' {
            end_word(&mut words, &mut word, &mut has_word);
            if !words.is_empty() {
                commands.push(std::mem::take(&mut words));
            }
            if i + 1 < chars.len() && chars[i + 1] == c {
                i += 1;
            }
        } else if c.is_whitespace() {
            end_word(&mut words, &mut word, &mut has_word);
        } else {
            word.push(c);
            has_word = true;
        }
        i += 1;
    }
    if quote.is_some() {
        return None;
    }
    end_word(&mut words, &mut word, &mut has_word);
    if !words.is_empty() {
        commands.push(words);
    }
    Some(commands)
}

/// Regola più stretta ragionevole per un comando negato: `(regola, nota)`.
pub fn bash_proposal(command: &str) -> (Option<String>, Option<String>) {
    let command = command.trim();
    if command.is_empty() {
        return (None, Some("Comando vuoto.".into()));
    }
    if command.contains("$(") || command.contains('`') {
        return (None, Some("Il comando contiene sostituzioni ($(…) o `…`): scrivi la regola a mano nei Permessi.".into()));
    }
    let Some(parts) = simple_commands(command) else {
        return (
            None,
            Some("Virgolette non chiuse: scrivi la regola a mano nei Permessi.".into()),
        );
    };
    let meaningful: Vec<&Vec<String>> = parts
        .iter()
        .filter(|p| p.first().map(String::as_str) != Some("cd"))
        .collect();
    let Some(first) = meaningful.first() else {
        return (None, Some("Nessun comando da consentire.".into()));
    };
    let program = &first[0];
    if program.contains('=') {
        return (None, Some(format!("Il comando imposta variabili d'ambiente ({program}): scrivi la regola a mano nei Permessi.")));
    }
    let name = program_name(program);
    if WRAPPERS.contains(&name.as_str()) || INTERPRETERS.contains(&name.as_str()) {
        return (None, Some(format!("«{program}» esegue altri comandi: una regola su «{program}» equivarrebbe a Bash completo. Scrivi a mano una regola più stretta nei Permessi.")));
    }
    let (prefix, rule) = if is_workspace_script(program) {
        (program.clone(), format!("Bash({program}:*)"))
    } else if first.len() >= 2
        && PREFIX_SAFE_SUBCOMMANDS.contains(&format!("{name} {}", first[1].to_lowercase()).as_str())
    {
        let p = format!("{program} {}", first[1]);
        (p.clone(), format!("Bash({p}:*)"))
    } else {
        if command.contains(['\'', '"', '\\']) {
            return (None, Some(format!("Per «{program}» si propone solo il comando esatto, e questo ha virgolette o escape. Scrivi la regola a mano nei Permessi.")));
        }
        let p = first.join(" ");
        (p.clone(), format!("Bash({p})"))
    };
    if let Some(i) = issue_bash(&rule) {
        return (
            None,
            Some(format!(
                "Nessuna regola sicura da proporre ({i}) Scrivila a mano nei Permessi."
            )),
        );
    }
    let note = (meaningful.len() > 1).then(|| format!("Comando composto: la regola copre solo «{prefix}»; le altre parti possono richiedere altre regole."));
    (Some(rule), note)
}

pub fn suggestion(
    denial: &ChatPermissionDenial,
    permissions: &ChatPermissions,
    mode: ChatMode,
    known: &[String],
    declared: &[String],
) -> Suggestion {
    let name = denial.tool_name.as_str();
    let explain = |t: String| Suggestion::Explain { text: t };
    if denial.kind == DenialKind::Unavailable {
        if name.starts_with("mcp__") && !permissions.project_servers {
            if let Some(server) = mcp_server_of_tool(name) {
                if declared.contains(&server) || name.starts_with("mcp__plugin_") {
                    return Suggestion::EnableProjectServers { server };
                }
            }
        }
        if name == "Bash" && permissions.bash == BashAccess::Off {
            return explain(
                "Bash è spento in questa chat: abilitalo da Permessi (Solo regole… o Completo)."
                    .into(),
            );
        }
        return explain(format!("Lo strumento {name} non esiste in questa sessione di Claude Code: nessuna regola lo rende disponibile."));
    }
    if name == "Bash" {
        if permissions.allows_bash(&denial.detail) {
            return explain("Claude Code ha chiesto conferma per questo comando anche se le regole lo consentono (controlli propri di Claude Code): Cortex non può approvarlo.".into());
        }
        let (rule, note) = bash_proposal(&denial.detail);
        return match rule {
            Some(rule) => Suggestion::Rule {
                rule,
                alternative: None,
                note,
            },
            None => explain(note.unwrap_or_else(|| "Nessuna regola da proporre.".into())),
        };
    }
    if name.starts_with("mcp__") {
        if permissions.allows_mcp(name, known) {
            return Suggestion::AlreadyAllowed {
                text: format!("{name} ora è consentito (server noto da questo turno): basta rimandare il messaggio."),
            };
        }
        if issue_mcp(name).is_some() {
            return explain(format!("Nome di strumento MCP non valido: {name}."));
        }
        let alternative = mcp_server_of_tool(name).filter(|s| issue_mcp(s).is_none());
        return Suggestion::Rule {
            rule: name.to_string(),
            alternative,
            note: None,
        };
    }
    if denial.is_file_edit() {
        if mode.writes() {
            return explain("La modalità è già Modifica: Claude Code non scrive fuori dallo spazio di lavoro, oppure la scrittura era occupata da un'altra chat o sessione.".into());
        }
        return Suggestion::SwitchToEdit;
    }
    explain(format!("{name} non è gestito dai permessi della chat."))
}

/* ---------- chat-permissions.json ---------- */

pub const DEFAULTS_FILE: &str = "chat-permissions.json";
pub const DEFAULTS_VERSION: i64 = 1;

#[derive(Serialize, Deserialize)]
struct StoredDefaults {
    version: i64,
    projects: BTreeMap<String, serde_json::Value>,
}

/// Predefiniti per progetto. File mancante o illeggibile = sicuri; un file illeggibile si mette da
/// parte (`chat-permissions.corrotto-<stamp>.json`), mai sovrascritto.
#[derive(Debug, Default, Clone)]
pub struct PermissionDefaults {
    pub by_project: BTreeMap<String, ChatPermissions>,
    pub warning: Option<String>,
    /// Più recente di noi: non si sovrascrive.
    pub newer: bool,
}

pub fn defaults_path(dir: &Path) -> PathBuf {
    dir.join(DEFAULTS_FILE)
}

impl PermissionDefaults {
    pub fn load(dir: &Path, writable: bool) -> Self {
        let path = defaults_path(dir);
        let Ok(bytes) = std::fs::read(&path) else {
            return Self::default();
        };
        let mut out = Self::default();
        match serde_json::from_slice::<StoredDefaults>(&bytes) {
            Ok(stored) if stored.version > DEFAULTS_VERSION => {
                out.newer = true;
                out.warning = Some(format!("{DEFAULTS_FILE} è di una versione più recente di Cortex: si usano i permessi sicuri."));
            }
            Ok(stored) => {
                for (key, value) in stored.projects {
                    let Ok(p) = ChatPermissions::deserialize(value) else {
                        continue;
                    };
                    if super::model::is_uuid(&key) && p.issues().is_empty() {
                        out.by_project.insert(key.to_uppercase(), p);
                    }
                }
            }
            Err(_) if writable => {
                let stamp = chrono::Utc::now().timestamp();
                let backup = side_name(dir, &format!("chat-permissions.corrotto-{stamp}"), "json");
                let _ = std::fs::rename(&path, &backup);
                out.warning = Some(format!(
                    "{DEFAULTS_FILE} non era leggibile ed è stato rinominato in {}: si usano i permessi sicuri.",
                    backup.file_name().unwrap_or_default().to_string_lossy()
                ));
            }
            Err(_) => {
                out.newer = true;
                out.warning = Some(format!(
                    "{DEFAULTS_FILE} non è leggibile: si usano i permessi sicuri."
                ));
            }
        }
        out
    }

    pub fn get(&self, project_id: &str) -> ChatPermissions {
        self.by_project
            .get(&project_id.to_uppercase())
            .cloned()
            .unwrap_or_default()
    }

    /// Aggiunge regole (e i server del progetto) ai predefiniti: «Consenti nel progetto».
    pub fn add(&mut self, project_id: &str, rules: &[String], project_servers: bool) -> bool {
        let mut p = self.get(project_id);
        for r in rules {
            if issue(r).is_none() {
                p = p.adding(r);
            }
        }
        if project_servers {
            p.project_servers = true;
        }
        self.set(project_id, p)
    }

    /// `true` se è cambiato (e va salvato).
    pub fn set(&mut self, project_id: &str, p: ChatPermissions) -> bool {
        if !p.issues().is_empty() || self.get(project_id) == p {
            return false;
        }
        let key = project_id.to_uppercase();
        if p == ChatPermissions::default() {
            self.by_project.remove(&key);
        } else {
            self.by_project.insert(key, p);
        }
        true
    }

    pub fn save(&self, dir: &Path) -> CortexResult<()> {
        if self.newer {
            return Err(CortexError::ReadOnly(format!(
                "{DEFAULTS_FILE} non si sovrascrive (versione più recente o illeggibile)."
            )));
        }
        let projects = self
            .by_project
            .iter()
            .map(|(k, v)| (k.clone(), serde_json::to_value(v).unwrap_or_default()))
            .collect();
        json_io::write_json_atomic_unescaped(
            &defaults_path(dir),
            &StoredDefaults {
                version: DEFAULTS_VERSION,
                projects,
            },
        )
    }
}

/// `<dir>/<base>.<ext>`, con `-1`, `-2`… se il nome c'è già.
pub fn side_name(dir: &Path, base: &str, ext: &str) -> PathBuf {
    let mut candidate = dir.join(format!("{base}.{ext}"));
    let mut n = 1;
    while candidate.exists() {
        candidate = dir.join(format!("{base}-{n}.{ext}"));
        n += 1;
    }
    candidate
}
