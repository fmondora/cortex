//! Chat permissions (port of `Cortex/Models/ChatPermissions.swift` and
//! `Cortex/Stores/ChatPermissionDefaults.swift`): Bash, project settings, MCP; rule validation;
//! proposals for denials; per-project defaults in `chat-permissions.json`.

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

/// A chat's extra permissions (or a project's defaults). Everything off = safe.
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

/// Tolerant like Swift: unknown values go back to off, invalid rules are dropped.
impl<'de> Deserialize<'de> for ChatPermissions {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        let obj = v
            .as_object()
            .ok_or_else(|| serde::de::Error::custom("invalid permissions"))?;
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
    /// Bash on a folder is the same as being able to write there: it takes the lock.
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
            // Only unambiguous names: a server with «__» in its name would cover other servers' tools.
            rules.extend(
                known
                    .iter()
                    .filter(|k| mcp_parts(k).is_some_and(|p| p.len() == 1))
                    .cloned(),
            );
        }
        // A rule Claude Code might read as another known server is not passed: `mcp__srv` with a
        // `srv__x` server among the known ones (Claude Code might split at the first `__`), or
        // `mcp__srv__x` when `srv__x` is a server (T4).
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

    /// Adds a rule (Bash or MCP) turning the category on if it was off.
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

    /// One-line summary.
    pub fn summary(&self) -> String {
        let mut parts = vec![];
        match self.bash {
            BashAccess::Off => {}
            BashAccess::Rules => parts.push(format!("Bash: rules ({})", self.bash_rules.len())),
            BashAccess::Full => parts.push("Bash: full".into()),
        }
        match self.mcp {
            McpAccess::None => {}
            McpAccess::All => parts.push("MCP: all".into()),
            McpAccess::Allowlist => parts.push(format!("MCP: rules ({})", self.mcp_rules.len())),
        }
        if self.project_servers {
            parts.push("Area: settings loaded".into());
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

/// Programs that run other commands with certain options or internal commands (`rg --pre`, `fd -x`,
/// `vim -c '!…'`, `sqlite3 '.shell'`, `lldb -o 'platform shell'`, `man -P`, `zip -TT`, `gsed e`…):
/// only the exact command, never with `:*` (T4; in Swift they passed with the prefix).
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

/// Extensions that make an argument «a script» for an interpreter (`python3 scripts/x.py:*`).
const SCRIPT_EXTENSIONS: &[&str] = &[
    "py", "js", "mjs", "cjs", "ts", "mts", "cts", "sh", "bash", "zsh", "rb", "pl", "php", "lua",
    "r", "jl", "swift", "tcl", "exs", "groovy", "kts", "ps1", "awk",
];

/// `w` is the path of a script (not an option nor a subcommand like `run`, `eval`, `x`).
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

/// Subcommands that run code of the project or of packages (build, test, `package.json` scripts,
/// `build.rs`, package plugins) and that have options able to launch other commands
/// (`cargo --config`, `npm --script-shell`…): only the exact command, never with `:*`.
/// Difference from Swift (T4): there `cargo test:*`, `npm test:*`, `swift build:*` were proposed with
/// the prefix and `npm run:*`, `cargo run:*` were allowed.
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

/// Build programs that run the project's recipes whatever the argument: no `:*`.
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

/// Options that run commands or write files wherever they like: after an allowed prefix they are not
/// covered (and a rule containing them is not valid).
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

/// The only subcommands allowed with `:*` (and proposed with the prefix): for programs with
/// subcommands (`git`, `npm`, `cargo`…) it is an **allowlist**, everything else only as an exact
/// command. Difference from Swift (T4): there a denylist applied, and aliases (`cargo t`, `npm rum`),
/// toolchains (`cargo +nightly`) or unlisted subcommands (`git rebase --exec`, `npm init`,
/// `brew ruby`) passed with the prefix; `swift build`, `cargo test`, `npm test`… were proposed with
/// the prefix.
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

/// Claude permission modes that approve on their own (T24a): refused like `bypassPermissions`.
const UNATTENDED_PERMISSION_MODES: &[&str] = &["auto"];

/// Arguments that skip permissions or sandbox (`AgentSafety`). T24a: also `--permission-mode auto`
/// (as two arguments or as `--permission-mode=auto`).
pub fn dangerous_arguments(args: &[String]) -> Vec<String> {
    let unattended =
        |v: &str| UNATTENDED_PERMISSION_MODES.contains(&v.trim().to_lowercase().as_str());
    let mut out = vec![];
    for (i, a) in args.iter().enumerate() {
        let l = a.to_lowercase();
        let after_mode_flag = i > 0 && args[i - 1] == "--permission-mode" && unattended(a);
        let mode_flag_with_value =
            a == "--permission-mode" && args.get(i + 1).is_some_and(|v| unattended(v));
        let inline = l.strip_prefix("--permission-mode=").is_some_and(unattended);
        if a.as_str() == "-y"
            || DANGEROUS_FRAGMENTS.iter().any(|f| l.contains(f))
            || after_mode_flag
            || mode_flag_with_value
            || inline
        {
            out.push(a.clone());
        }
    }
    out
}

pub fn program_name(program: &str) -> String {
    crate::platform::process::program_name(program)
}

/// The name without the trailing version number: `python3.12` → `python`, `node20` → `node`,
/// `pip3.11` → `pip`. Difference from Swift (T4): there interpreters were recognized only by exact
/// name and `Bash(python3.12:*)` passed the check.
pub fn program_family(name: &str) -> &str {
    let t = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '-' || c == '_');
    if t.is_empty() {
        name
    } else {
        t
    }
}

/// `name` (or its family without version) is in `list`.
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
        return Some("empty rule.".into());
    }
    if rule.chars().any(|c| c.is_control()) {
        return Some("the rule cannot contain line breaks or control characters.".into());
    }
    if !dangerous_arguments(&[rule.to_string()]).is_empty() {
        return Some("not allowed: it skips permissions.".into());
    }
    None
}

/// `None` = valid Bash rule.
pub fn issue_bash(rule: &str) -> Option<String> {
    if let Some(i) = common_issue(rule) {
        return Some(i);
    }
    if !(rule.starts_with("Bash(") && rule.ends_with(')') && rule.chars().count() > 6) {
        return Some("a Bash rule is written Bash(prefix:*) or Bash(command).".into());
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
        return Some("Bash(*) is full Bash: choose it as “Full”, not as a rule.".into());
    }
    if trimmed != prefix {
        return Some("no spaces at the start or end of the command.".into());
    }
    if prefix.chars().any(|c| SHELL_META.contains(c)) {
        return Some(
            "shell metacharacters are not allowed: use Bash(prefix:*) with a simple command."
                .into(),
        );
    }
    let words: Vec<&str> = prefix.split(' ').filter(|w| !w.is_empty()).collect();
    let program = words.first().copied().unwrap_or(prefix);
    let name = program_name(program);
    if program.contains('=') {
        return Some(format!("it starts with a variable assignment ({program}): it changes the command's environment, not allowed."));
    }
    if listed(&name, WRAPPERS) || listed(&name, crate::platform::process::PLATFORM_WRAPPERS) {
        return Some(format!("“{program}” runs other commands: a rule that starts with “{program}” is the same as full Bash."));
    }
    if let Some(opt) = words.iter().find(|w| dangerous_option(w)) {
        return Some(format!(
            "the option “{opt}” can run commands or write any file: not allowed in a rule."
        ));
    }
    if wildcard && listed(&name, BUILD_RUNNERS) {
        return Some(format!("“{program}” runs the area’s recipes whatever the argument: allow only the exact command, without “:*”."));
    }
    if wildcard && listed(&name, COMMAND_RUNNING_PROGRAMS) {
        return Some(format!("“{program}” can run other commands through its options: allow only the exact command, without “:*”."));
    }
    if wildcard
        && (listed(&name, INTERPRETERS)
            || listed(&name, crate::platform::process::PLATFORM_INTERPRETERS))
        && !words.get(1).is_some_and(|w| is_script_arg(w))
    {
        return Some(format!("“{program}” without a script runs arbitrary code: it is the same as full Bash. Name the script (e.g. Bash({program} scripts/x.py:*))."));
    }
    if wildcard && listed(&name, SUBCOMMAND_PROGRAMS) {
        if words.len() == 1 || words[1].starts_with('-') || words[1].starts_with('+') {
            return Some(format!("too broad: name the subcommand right after “{program}” (e.g. Bash({program} status:*))."));
        }
        let pair = format!("{} {}", program_family(&name), words[1].to_lowercase());
        let exact_pair = format!("{name} {}", words[1].to_lowercase());
        if PROJECT_CODE_SUBCOMMANDS.contains(&pair.as_str())
            || PROJECT_CODE_SUBCOMMANDS.contains(&exact_pair.as_str())
        {
            return Some(format!("“{program} {}” runs the area’s or a package’s code, with options that can launch other commands: allow only the exact command, without “:*”.", words[1]));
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
                "“{program} {}” runs any command or package: it is the same as full Bash.",
                words[1]
            ));
        }
        if EXACT_SUBCOMMANDS.contains(&pair.as_str()) {
            return Some(format!("“{program} {}” talks to remotes (options like --upload-pack run commands): allow only the exact command.", words[1]));
        }
        // Allowlist: aliases, abbreviations and unlisted subcommands stay out.
        if !PREFIX_SAFE_SUBCOMMANDS.contains(&pair.as_str()) {
            let safe = PREFIX_SAFE_SUBCOMMANDS
                .iter()
                .filter(|p| p.starts_with(&format!("{} ", program_family(&name))))
                .map(|p| format!("“{p}”"))
                .collect::<Vec<_>>();
            let hint = if safe.is_empty() {
                String::new()
            } else {
                format!(" (with a prefix only {})", safe.join(", "))
            };
            return Some(format!("“{program} {}” with “:*” could run commands or edit files through its options: allow only the exact command{hint}.", words[1]));
        }
    }
    if wildcard && listed(&name, EXACT_PROGRAMS) {
        return Some(format!(
            "“{program}” edits or deletes: allow only the exact command, without “:*”."
        ));
    }
    None
}

/// A piece of an MCP name (server or tool): letters, digits, `_` and `-`, without `_` at the start or
/// at the end (so `___` does not hide an ambiguous boundary between server and tool).
fn mcp_part_ok(part: &str) -> bool {
    !part.is_empty()
        && !part.starts_with('_')
        && !part.ends_with('_')
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// `mcp__server` → `[server]`, `mcp__server__tool` → `[server, tool]`; `None` if the name is not valid
/// or is ambiguous (more than one `__` after the server: it is unclear where the server ends).
pub fn mcp_parts(name: &str) -> Option<Vec<&str>> {
    let body = name.strip_prefix("mcp__")?;
    let parts: Vec<&str> = body.split("__").collect();
    (parts.len() <= 2 && parts.iter().all(|p| mcp_part_ok(p))).then_some(parts)
}

/// Might the rule, for Claude Code, also touch a known server other than the one it names?
pub fn mcp_rule_ambiguous_with(rule: &str, known: &[String]) -> bool {
    let base = rule.strip_suffix("__*").unwrap_or(rule);
    known.iter().any(|k| {
        k.strip_prefix(base)
            .is_some_and(|rest| rest.starts_with("__"))
            || (base.matches("__").count() >= 2 && k == base)
    })
}

/// `None` = valid MCP rule.
pub fn issue_mcp(rule: &str) -> Option<String> {
    if let Some(i) = common_issue(rule) {
        return Some(i);
    }
    if rule == "mcp__*" || rule == "mcp__" {
        return Some("there is no wildcard for all servers: choose “All”.".into());
    }
    let Some(mut body) = rule.strip_prefix("mcp__") else {
        return Some("an MCP rule is written mcp__server or mcp__server__tool.".into());
    };
    let wildcard = body.ends_with("__*");
    if let Some(b) = body.strip_suffix("__*") {
        body = b;
    }
    if body.matches("__").count() > usize::from(!wildcard) {
        return Some("ambiguous name: write mcp__server or mcp__server__tool, with a single “__” between server and tool.".into());
    }
    if mcp_parts(&format!("mcp__{body}")).is_none() {
        return Some(
            "invalid name: only letters, digits, “_” and “-”, without “_” at the start or end (e.g. mcp__server__tool).".into(),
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
    Some("rule not recognized: use Bash(prefix:*) or mcp__server[__tool].".into())
}

/// Server of an MCP tool: `mcp__fx__ping` → `mcp__fx`. `None` if the name is not
/// `mcp__server__tool` with a single separating `__` (ambiguous name).
pub fn mcp_server_of_tool(name: &str) -> Option<String> {
    match mcp_parts(name)?.as_slice() {
        [server, _tool] => Some(format!("mcp__{server}")),
        _ => None,
    }
}

/// Does the rule cover the tool? Exact comparison of server and tool (T4, stricter than Swift):
/// `mcp__srv__tool` covers only `mcp__srv__tool`; `mcp__srv` (or `mcp__srv__*`) covers the tools
/// `mcp__srv__x` with a single `__`, never those of `mcp__srv__other__x` nor of `mcp__srv_bis__x`.
/// An invalid rule covers nothing.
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

/// Characters that, anywhere in the command (even inside quotes), make it not covered by a rule:
/// chaining (`;`, `&&`, `||`, `|`, `&`), substitutions (`$(`, `` ` ``, `$`), redirections (`<`, `>`),
/// subshells and groups, globs, history, comments, escapes, newlines.
const COMMAND_META: &str = ";&|<>$`(){}[]*?!#\\\n\r";

/// Does the rule cover the command? (Used to say «Not now is enough» and to close a denial box.)
///
/// Stricter than Swift (T4): the rule must be valid; the command must be **a single simple one** (no
/// shell metacharacters, see [`COMMAND_META`], no leading variable assignments); the comparison is by
/// whole words after removing the quotes: a prefix rule covers the command if its words are the
/// command's first ones, an exact rule if all the words match. After a prefix, the options in
/// [`DANGEROUS_OPTIONS`] are not covered. In Swift `Bash(git status:*)` also covered
/// `git status && rm -rf ~`.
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

/// Servers declared in the folder's `.mcp.json`.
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

/// Do the project settings (`.claude/settings.json` or `settings.local.json` in the project folder,
/// never the user's) enable at least one plugin?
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

/* ---------- Proposals for denials ---------- */

/// What to propose for a denied action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Suggestion {
    /// A rule; for MCP a wider alternative (the server).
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

/// Splits on `&&`, `||`, `;`, `|` and newlines (respecting quotes). `None` = unclosed quotes.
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

/// Narrowest reasonable rule for a denied command: `(rule, note)`.
pub fn bash_proposal(command: &str) -> (Option<String>, Option<String>) {
    let command = command.trim();
    if command.is_empty() {
        return (None, Some("Empty command.".into()));
    }
    if command.contains("$(") || command.contains('`') {
        return (None, Some("The command contains substitutions ($(…) or `…`): write the rule by hand in Permissions.".into()));
    }
    let Some(parts) = simple_commands(command) else {
        return (
            None,
            Some("Unclosed quotes: write the rule by hand in Permissions.".into()),
        );
    };
    let meaningful: Vec<&Vec<String>> = parts
        .iter()
        .filter(|p| p.first().map(String::as_str) != Some("cd"))
        .collect();
    let Some(first) = meaningful.first() else {
        return (None, Some("No command to allow.".into()));
    };
    let program = &first[0];
    if program.contains('=') {
        return (None, Some(format!("The command sets environment variables ({program}): write the rule by hand in Permissions.")));
    }
    let name = program_name(program);
    if listed(&name, WRAPPERS)
        || listed(&name, INTERPRETERS)
        || listed(&name, crate::platform::process::PLATFORM_WRAPPERS)
        || listed(&name, crate::platform::process::PLATFORM_INTERPRETERS)
    {
        return (None, Some(format!("“{program}” runs other commands: a rule on “{program}” would be the same as full Bash. Write a narrower rule by hand in Permissions.")));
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
            return (None, Some(format!("For “{program}” only the exact command is proposed, and this one has quotes or escapes. Write the rule by hand in Permissions.")));
        }
        let p = first.join(" ");
        (p.clone(), format!("Bash({p})"))
    };
    if let Some(i) = issue_bash(&rule) {
        return (
            None,
            Some(format!(
                "No safe rule to propose ({i}) Write it by hand in Permissions."
            )),
        );
    }
    let note = (meaningful.len() > 1).then(|| format!("Compound command: the rule covers only “{prefix}”; the other parts may need other rules."));
    (Some(rule), note)
}

/// T33: why a Full chat cannot «Allow» a refused tool.
pub const FULL_DENIAL: &str = "This chat is in Full: Claude Code's own settings decide permissions, and a chat turn cannot ask. Allow the tool in your Claude Code settings (permissions.allow) or use Continue in terminal, where Claude asks.";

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
    // T33: in Full no chat rule and no area setting is passed, so no «Allow» could help: the
    // refusal is explained.
    if mode == ChatMode::Full {
        return explain(if denial.kind == DenialKind::Unavailable {
            format!("The tool {name} does not exist in this Claude Code session (your settings and MCP servers decide which tools exist in Full).")
        } else {
            format!("{name} was refused. {FULL_DENIAL}")
        });
    }
    if denial.kind == DenialKind::Unavailable {
        if name.starts_with("mcp__") && !permissions.project_servers {
            if let Some(server) = mcp_server_of_tool(name) {
                // A plugin server is proposed only if the project settings enable plugins (T4; Swift
                // always proposed it, loading the project's hooks and permissions for no reason).
                if declared.contains(&server)
                    || (name.starts_with("mcp__plugin_") && project_plugins)
                {
                    return Suggestion::EnableProjectServers { server };
                }
            }
        }
        if name == "Bash" && permissions.bash == BashAccess::Off {
            return explain(
                "Bash is off in this chat: turn it on from Permissions (Rules only… or Full)."
                    .into(),
            );
        }
        return explain(format!("The tool {name} does not exist in this Claude Code session: no rule makes it available."));
    }
    if name == "Bash" {
        if permissions.allows_bash(&denial.detail) {
            return explain("Claude Code asked for confirmation of this command even though the rules allow it (Claude Code's own checks): Cortex cannot approve it.".into());
        }
        let (rule, note) = bash_proposal(&denial.detail);
        return match rule {
            Some(rule) => Suggestion::Rule {
                rule,
                alternative: None,
                note,
            },
            None => explain(note.unwrap_or_else(|| "No rule to propose.".into())),
        };
    }
    if name.starts_with("mcp__") {
        if permissions.allows_mcp(name, known) {
            return Suggestion::AlreadyAllowed {
                text: format!("{name} is now allowed (server known from this turn): just send the message again."),
            };
        }
        if issue_mcp(name).is_some() {
            return explain(format!("Invalid MCP tool name: {name}."));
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
            return explain("The mode is already Edit: Claude Code does not write outside the workspace, or writing was taken by another chat or session.".into());
        }
        return Suggestion::SwitchToEdit;
    }
    explain(format!("{name} is not handled by the chat permissions."))
}

/* ---------- chat-permissions.json ---------- */

pub const DEFAULTS_FILE: &str = "chat-permissions.json";
pub const DEFAULTS_VERSION: i64 = 1;

#[derive(Serialize, Deserialize)]
struct StoredDefaults {
    version: i64,
    projects: BTreeMap<String, serde_json::Value>,
}

/// Outcome of decoding `chat-permissions.json` only (handover check, T8), with the same rules as
/// `PermissionDefaults::load`, without touching anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefaultsCheck {
    /// Projects kept and entries dropped (key not a UUID, permissions invalid or too wide).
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

/// Per-project defaults. Missing or unreadable file = safe; an unreadable file is set aside
/// (`chat-permissions.corrotto-<stamp>.json`), never overwritten.
#[derive(Debug, Default, Clone)]
pub struct PermissionDefaults {
    pub by_project: BTreeMap<String, ChatPermissions>,
    pub warning: Option<String>,
    /// Newer than us: not overwritten.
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
                out.warning = Some(format!("{DEFAULTS_FILE} is from a newer version of Cortex: the safe permissions are used."));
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
                    "{DEFAULTS_FILE} was not readable and was renamed to {}: the safe permissions are used.",
                    backup.file_name().unwrap_or_default().to_string_lossy()
                ));
            }
            Err(_) => {
                out.newer = true;
                out.warning = Some(format!(
                    "{DEFAULTS_FILE} is not readable: the safe permissions are used."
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

    /// Adds rules (and the project's servers) to the defaults: «Allow in the project».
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

    /// `true` if it changed (and must be saved).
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
                "{DEFAULTS_FILE} is not overwritten (newer version or unreadable)."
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

/// `<dir>/<base>.<ext>`, with `-1`, `-2`… if the name already exists.
pub fn side_name(dir: &Path, base: &str, ext: &str) -> PathBuf {
    let mut candidate = dir.join(format!("{base}.{ext}"));
    let mut n = 1;
    while candidate.exists() {
        candidate = dir.join(format!("{base}-{n}.{ext}"));
        n += 1;
    }
    candidate
}
