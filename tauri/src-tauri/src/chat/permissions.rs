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
            // Solo nomi non ambigui: un server con «__» nel nome coprirebbe strumenti di altri.
            rules.extend(
                known
                    .iter()
                    .filter(|k| mcp_parts(k).is_some_and(|p| p.len() == 1))
                    .cloned(),
            );
        }
        // Una regola che Claude Code potrebbe leggere come un altro server noto non si passa:
        // `mcp__srv` con un server `srv__x` fra quelli noti (Claude Code potrebbe dividere al primo
        // `__`), o `mcp__srv__x` quando `srv__x` è un server (T4).
        rules.extend(
            self.active_mcp_rules()
                .iter()
                .filter(|r| !mcp_rule_ambiguous_with(r, known))
                .cloned(),
        );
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
    "corepack",
];

/// Programmi che con certe opzioni o comandi interni eseguono altri comandi (`rg --pre`, `fd -x`,
/// `vim -c '!…'`, `sqlite3 '.shell'`, `lldb -o 'platform shell'`, `man -P`, `zip -TT`, `gsed e`…):
/// solo il comando esatto, mai con `:*` (T4; in Swift passavano col prefisso).
const COMMAND_RUNNING_PROGRAMS: &[&str] = &[
    "rg",
    "fd",
    "fdfind",
    "lldb",
    "gdb",
    "sqlite3",
    "vim",
    "nvim",
    "vi",
    "ex",
    "view",
    "emacs",
    "man",
    "zip",
    "busybox",
    "gsed",
    "less",
    "more",
    "ssh-agent",
    "git-lfs",
];

/// Estensioni che rendono un argomento «uno script» per un interprete (`python3 scripts/x.py:*`).
const SCRIPT_EXTENSIONS: &[&str] = &[
    "py", "js", "mjs", "cjs", "ts", "mts", "cts", "sh", "bash", "zsh", "rb", "pl", "php", "lua",
    "r", "jl", "swift", "tcl", "exs", "groovy", "kts", "ps1", "awk",
];

/// `w` è il percorso di uno script (non un'opzione né un sottocomando come `run`, `eval`, `x`).
fn is_script_arg(w: &str) -> bool {
    if w.starts_with('-') || w.starts_with('+') {
        return false;
    }
    let ext = w.rsplit_once('.').map(|(_, e)| e.to_lowercase());
    w.contains('/') || ext.is_some_and(|e| SCRIPT_EXTENSIONS.contains(&e.as_str()))
}

const INTERPRETERS: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "fish",
    "dash",
    "ksh",
    "csh",
    "tcsh",
    "pwsh",
    "tclsh",
    "wish",
    "expect",
    "python",
    "python3",
    "node",
    "ruby",
    "perl",
    "php",
    "lua",
    "deno",
    "bun",
    "awk",
    "gawk",
    "npx",
    "bunx",
    "uvx",
    "pipx",
    "pypy",
    "julia",
    "rscript",
    "r",
    "irb",
    "jshell",
    "ts-node",
    "tsx",
    "elixir",
    "groovy",
    "scala",
    "kotlin",
    "powershell",
    "mawk",
    "nawk",
    "pnpx",
];

/// Sottocomandi che eseguono codice del progetto o dei pacchetti (build, test, script di
/// `package.json`, `build.rs`, plugin dei pacchetti) e che hanno opzioni capaci di lanciare altri
/// comandi (`cargo --config`, `npm --script-shell`…): solo il comando esatto, mai con `:*`.
/// Differenza da Swift (T4): lì `cargo test:*`, `npm test:*`, `swift build:*` si proponevano col
/// prefisso e `npm run:*`, `cargo run:*` erano ammessi.
const PROJECT_CODE_SUBCOMMANDS: &[&str] = &[
    "npm run",
    "npm run-script",
    "npm start",
    "npm test",
    "npm t",
    "npm restart",
    "npm stop",
    "npm install",
    "npm i",
    "npm ci",
    "pnpm run",
    "pnpm test",
    "pnpm start",
    "pnpm install",
    "pnpm i",
    "yarn run",
    "yarn test",
    "yarn start",
    "yarn install",
    "cargo run",
    "cargo test",
    "cargo build",
    "cargo check",
    "cargo clippy",
    "cargo bench",
    "cargo doc",
    "cargo install",
    "swift build",
    "swift test",
    "swift run",
    "go test",
    "go build",
    "go generate",
    "go install",
    "go vet",
    "brew install",
    "brew reinstall",
    "brew upgrade",
    "poetry install",
    "docker build",
    "docker compose",
];

/// Programmi di build che eseguono le ricette del progetto qualunque sia l'argomento: niente `:*`.
const BUILD_RUNNERS: &[&str] = &[
    "make",
    "gmake",
    "just",
    "rake",
    "gradle",
    "gradlew",
    "mvn",
    "ant",
    "ninja",
    "bazel",
    "xcodebuild",
    "gnumake",
    "bmake",
    "cmake",
    "meson",
    "scons",
    "sbt",
];

/// Opzioni che eseguono comandi o scrivono file dove vogliono: dopo un prefisso consentito non
/// sono coperte (e una regola che le contiene non è valida).
const DANGEROUS_OPTIONS: &[&str] = &[
    "--config",
    "--exec",
    "--upload-pack",
    "--receive-pack",
    "--output",
    "--script-shell",
    "--ext-diff",
    "--textconv",
    "--open-files-in-pager",
    "--run",
    "--eval",
    "--command",
    "--shell",
    "--to-command",
    "--use-compress-program",
    "--checkpoint-action",
    "--rsh",
];

fn dangerous_option(word: &str) -> bool {
    let w = word.to_lowercase();
    DANGEROUS_OPTIONS
        .iter()
        .any(|o| w == *o || w.starts_with(&format!("{o}=")))
}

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
    "docker-compose",
    "podman",
    "bun",
    "deno",
    "pipx",
    "pixi",
    "conda",
    "mamba",
    "rustup",
    "npx",
    "dotnet",
    "mix",
    "bundle",
    "gem",
    "composer",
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
    "sed",
    "tee",
    "ln",
    "truncate",
    "install",
    "shred",
    "unlink",
];

/// I soli sottocomandi ammessi con `:*` (e proposti col prefisso): per i programmi con
/// sottocomandi (`git`, `npm`, `cargo`…) è un **elenco di cose ammesse**, tutto il resto solo come
/// comando esatto. Differenza da Swift (T4): lì valeva un elenco di divieti, e alias (`cargo t`,
/// `npm rum`), toolchain (`cargo +nightly`) o sottocomandi non elencati (`git rebase --exec`,
/// `npm init`, `brew ruby`) passavano col prefisso; `swift build`, `cargo test`, `npm test`… si
/// proponevano col prefisso.
const PREFIX_SAFE_SUBCOMMANDS: &[&str] = &["git status", "git blame"];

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

/// Il nome senza il numero di versione in coda: `python3.12` → `python`, `node20` → `node`,
/// `pip3.11` → `pip`. Differenza da Swift (T4): lì gli interpreti si riconoscevano solo per nome
/// esatto e `Bash(python3.12:*)` passava il controllo.
pub fn program_family(name: &str) -> &str {
    let t = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '-' || c == '_');
    if t.is_empty() {
        name
    } else {
        t
    }
}

/// `name` (o la sua famiglia senza versione) è in `list`.
fn listed(name: &str, list: &[&str]) -> bool {
    list.contains(&name) || list.contains(&program_family(name))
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
    if listed(&name, WRAPPERS) {
        return Some(format!("«{program}» esegue altri comandi: una regola che comincia con «{program}» equivale a Bash completo."));
    }
    if let Some(opt) = words.iter().find(|w| dangerous_option(w)) {
        return Some(format!(
            "l'opzione «{opt}» può eseguire comandi o scrivere file qualunque: non ammessa in una regola."
        ));
    }
    if wildcard && listed(&name, BUILD_RUNNERS) {
        return Some(format!("«{program}» esegue le ricette del progetto qualunque sia l'argomento: consenti solo il comando esatto, senza «:*»."));
    }
    if wildcard && listed(&name, COMMAND_RUNNING_PROGRAMS) {
        return Some(format!("«{program}» può eseguire altri comandi con le sue opzioni: consenti solo il comando esatto, senza «:*»."));
    }
    if wildcard && listed(&name, INTERPRETERS) && !words.get(1).is_some_and(|w| is_script_arg(w)) {
        return Some(format!("«{program}» senza uno script esegue codice arbitrario: equivale a Bash completo. Indica lo script (es. Bash({program} scripts/x.py:*))."));
    }
    if wildcard && listed(&name, SUBCOMMAND_PROGRAMS) {
        if words.len() == 1 || words[1].starts_with('-') || words[1].starts_with('+') {
            return Some(format!("troppo larga: indica il sottocomando subito dopo «{program}» (es. Bash({program} status:*))."));
        }
        let pair = format!("{} {}", program_family(&name), words[1].to_lowercase());
        let exact_pair = format!("{name} {}", words[1].to_lowercase());
        if PROJECT_CODE_SUBCOMMANDS.contains(&pair.as_str())
            || PROJECT_CODE_SUBCOMMANDS.contains(&exact_pair.as_str())
        {
            return Some(format!("«{program} {}» esegue codice del progetto o dei pacchetti, con opzioni che possono lanciare altri comandi: consenti solo il comando esatto, senza «:*».", words[1]));
        }
        let pair = if CODE_RUNNING_SUBCOMMANDS.contains(&exact_pair.as_str())
            || EXACT_SUBCOMMANDS.contains(&exact_pair.as_str())
        {
            exact_pair
        } else {
            pair
        };
        if CODE_RUNNING_SUBCOMMANDS.contains(&pair.as_str()) {
            return Some(format!(
                "«{program} {}» esegue comandi o pacchetti qualunque: equivale a Bash completo.",
                words[1]
            ));
        }
        if EXACT_SUBCOMMANDS.contains(&pair.as_str()) {
            return Some(format!("«{program} {}» parla con i remoti (opzioni come --upload-pack eseguono comandi): consenti solo il comando esatto.", words[1]));
        }
        // Elenco di cose ammesse: alias, abbreviazioni e sottocomandi non elencati restano fuori.
        if !PREFIX_SAFE_SUBCOMMANDS.contains(&pair.as_str()) {
            let safe = PREFIX_SAFE_SUBCOMMANDS
                .iter()
                .filter(|p| p.starts_with(&format!("{} ", program_family(&name))))
                .map(|p| format!("«{p}»"))
                .collect::<Vec<_>>();
            let hint = if safe.is_empty() {
                String::new()
            } else {
                format!(" (col prefisso solo {})", safe.join(", "))
            };
            return Some(format!("«{program} {}» con «:*» potrebbe eseguire comandi o modificare file con le sue opzioni: consenti solo il comando esatto{hint}.", words[1]));
        }
    }
    if wildcard && listed(&name, EXACT_PROGRAMS) {
        return Some(format!(
            "«{program}» modifica o cancella: consenti solo il comando esatto, senza «:*»."
        ));
    }
    None
}

/// Un pezzo di nome MCP (server o strumento): lettere, cifre, `_` e `-`, senza `_` all'inizio o
/// alla fine (così `___` non nasconde un confine ambiguo fra server e strumento).
fn mcp_part_ok(part: &str) -> bool {
    !part.is_empty()
        && !part.starts_with('_')
        && !part.ends_with('_')
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// `mcp__server` → `[server]`, `mcp__server__strumento` → `[server, strumento]`; `None` se il nome
/// non è valido o è ambiguo (più di un `__` dopo il server: non si sa dove finisce il server).
pub fn mcp_parts(name: &str) -> Option<Vec<&str>> {
    let body = name.strip_prefix("mcp__")?;
    let parts: Vec<&str> = body.split("__").collect();
    (parts.len() <= 2 && parts.iter().all(|p| mcp_part_ok(p))).then_some(parts)
}

/// La regola, per Claude Code, potrebbe toccare anche un server noto diverso da quello che dice?
pub fn mcp_rule_ambiguous_with(rule: &str, known: &[String]) -> bool {
    let base = rule.strip_suffix("__*").unwrap_or(rule);
    known.iter().any(|k| {
        k.strip_prefix(base)
            .is_some_and(|rest| rest.starts_with("__"))
            || (base.matches("__").count() >= 2 && k == base)
    })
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
    let wildcard = body.ends_with("__*");
    if let Some(b) = body.strip_suffix("__*") {
        body = b;
    }
    if body.matches("__").count() > usize::from(!wildcard) {
        return Some("nome ambiguo: si scrive mcp__server o mcp__server__strumento, con un solo «__» fra server e strumento.".into());
    }
    if mcp_parts(&format!("mcp__{body}")).is_none() {
        return Some(
            "nome non valido: solo lettere, cifre, «_» e «-», senza «_» all'inizio o alla fine (es. mcp__server__strumento).".into(),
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

/// Server di uno strumento MCP: `mcp__fx__ping` → `mcp__fx`. `None` se il nome non è
/// `mcp__server__strumento` con un solo `__` di separazione (nome ambiguo).
pub fn mcp_server_of_tool(name: &str) -> Option<String> {
    match mcp_parts(name)?.as_slice() {
        [server, _tool] => Some(format!("mcp__{server}")),
        _ => None,
    }
}

/// La regola copre lo strumento? Confronto esatto di server e strumento (T4, più stretto di
/// Swift): `mcp__srv__tool` copre solo `mcp__srv__tool`; `mcp__srv` (o `mcp__srv__*`) copre gli
/// strumenti `mcp__srv__x` con un solo `__`, mai quelli di `mcp__srv__altro__x` né di
/// `mcp__srv_bis__x`. Una regola non valida non copre nulla.
pub fn mcp_rule_covers(rule: &str, tool: &str) -> bool {
    if issue_mcp(rule).is_some() {
        return false;
    }
    let Some(tool_parts) = mcp_parts(tool) else {
        return false;
    };
    let [tool_server, tool_name] = tool_parts[..] else {
        return false;
    };
    let rule = rule.strip_suffix("__*").unwrap_or(rule);
    match mcp_parts(rule).as_deref() {
        Some([server]) => *server == tool_server,
        Some([server, name]) => *server == tool_server && *name == tool_name,
        _ => false,
    }
}

/// Caratteri che, ovunque nel comando (anche fra virgolette), lo rendono non coperto da una regola:
/// concatenazioni (`;`, `&&`, `||`, `|`, `&`), sostituzioni (`$(`, `` ` ``, `$`), redirezioni
/// (`<`, `>`), sottoshell e gruppi, glob, storia, commenti, escape, a capo.
const COMMAND_META: &str = ";&|<>$`(){}[]*?!#\\\n\r";

/// La regola copre il comando? (Serve a dire «basta rimandare» e a chiudere un riquadro di rifiuto.)
///
/// Più stretta di Swift (T4): la regola deve essere valida; il comando dev'essere **uno solo e
/// semplice** (nessun metacarattere di shell, vedi [`COMMAND_META`], niente assegnazioni di
/// variabili in testa); il confronto è per parole intere dopo aver tolto le virgolette: una regola
/// con prefisso copre il comando se le sue parole sono le prime del comando, una regola esatta se
/// le parole coincidono tutte. Dopo un prefisso, le opzioni di [`DANGEROUS_OPTIONS`] non sono
/// coperte. In Swift `Bash(git status:*)` copriva anche `git status && rm -rf ~`.
pub fn bash_rule_covers(rule: &str, command: &str) -> bool {
    if issue_bash(rule).is_some() {
        return false;
    }
    let inner = &rule[5..rule.len() - 1];
    let command = command.trim();
    if command.is_empty()
        || command
            .chars()
            .any(|c| COMMAND_META.contains(c) || c.is_control())
    {
        return false;
    }
    let Some(parts) = simple_commands(command) else {
        return false;
    };
    let [words] = parts.as_slice() else {
        return false;
    };
    if words.first().is_some_and(|w| w.contains('=')) {
        return false;
    }
    let wildcard = inner.ends_with(":*") || inner.ends_with(" *");
    let prefix = if wildcard {
        &inner[..inner.len() - 2]
    } else {
        inner
    };
    let rule_words: Vec<&str> = prefix.split(' ').filter(|w| !w.is_empty()).collect();
    if words.len() < rule_words.len() || words.iter().zip(&rule_words).any(|(a, b)| a != b) {
        return false;
    }
    if wildcard {
        !words[rule_words.len()..]
            .iter()
            .any(|w| dangerous_option(w))
    } else {
        words.len() == rule_words.len()
    }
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

/// Le impostazioni del progetto (`.claude/settings.json` o `settings.local.json` nella cartella del
/// progetto, mai quelle dell'utente) abilitano almeno un plugin?
pub fn project_enables_plugins(directory: &str) -> bool {
    ["settings.json", "settings.local.json"].iter().any(|f| {
        let Ok(bytes) = std::fs::read(Path::new(directory).join(".claude").join(f)) else {
            return false;
        };
        serde_json::from_slice::<serde_json::Value>(&bytes)
            .ok()
            .and_then(|v| v.get("enabledPlugins").cloned())
            .and_then(|p| {
                p.as_object()
                    .map(|o| o.values().any(|v| v.as_bool() == Some(true)))
            })
            .unwrap_or(false)
    })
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
    if listed(&name, WRAPPERS) || listed(&name, INTERPRETERS) {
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
    project_plugins: bool,
) -> Suggestion {
    let name = denial.tool_name.as_str();
    let explain = |t: String| Suggestion::Explain { text: t };
    if denial.kind == DenialKind::Unavailable {
        if name.starts_with("mcp__") && !permissions.project_servers {
            if let Some(server) = mcp_server_of_tool(name) {
                // Un server di plugin si propone solo se le impostazioni del progetto abilitano dei
                // plugin (T4; Swift lo proponeva sempre, caricando hook e permessi del progetto
                // senza motivo).
                if declared.contains(&server)
                    || (name.starts_with("mcp__plugin_") && project_plugins)
                {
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

/// Esito della sola decodifica di `chat-permissions.json` (verifica del passaggio, T8), con le stesse
/// regole di `PermissionDefaults::load`, senza toccare nulla.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefaultsCheck {
    /// Progetti tenuti e voci scartate (chiave non UUID, permessi non validi o troppo larghi).
    Ok {
        kept: usize,
        dropped: usize,
    },
    Newer(i64),
    Corrupt(String),
}

pub fn check_defaults(bytes: &[u8]) -> DefaultsCheck {
    match serde_json::from_slice::<StoredDefaults>(bytes) {
        Ok(s) if s.version > DEFAULTS_VERSION => DefaultsCheck::Newer(s.version),
        Ok(s) => {
            let kept = s
                .projects
                .iter()
                .filter(|(k, v)| {
                    super::model::is_uuid(k)
                        && ChatPermissions::deserialize((*v).clone())
                            .is_ok_and(|p| p.issues().is_empty())
                })
                .count();
            DefaultsCheck::Ok {
                kept,
                dropped: s.projects.len() - kept,
            }
        }
        Err(e) => DefaultsCheck::Corrupt(e.to_string()),
    }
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
