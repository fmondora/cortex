//! Scansione del sistema agentico di una cartella (sola lettura, nessuna rete, fuori dal thread
//! della UI). Tutto passa da [`Confined`]: niente fuori dalla cartella, link compresi.
//!
//! Formati letti (lettori tolleranti: ciò che non si capisce diventa un avviso, mai un errore):
//! - Istruzioni: `CLAUDE.md` / `CLAUDE.local.md` (anche annidati e in `.claude/`), `AGENTS.md`,
//!   `QWEN.md`, `GEMINI.md`, `.cursor/rules/**` (`.mdc`/`.md`), `.cursorrules`. Nei bot anche
//!   `SOUL.md`, `MEMORY.md` e `istruzioni/**`.
//! - Agenti: `.claude/agents/**/*.md` e `.qwen/agents/**/*.md` (stesso formato, documentato);
//!   `.codex/agents/` e `.gemini/agents/` letti allo stesso modo ma **da verificare**.
//! - Comandi: `.claude/commands/**/*.md`, `.cursor/commands/**/*.md`, `.qwen/commands/**/*.toml`,
//!   `.gemini/commands/**/*.toml`. Skill: `.claude/skills/**/SKILL.md`.
//! - Hook: `.claude/settings.json` e `.claude/settings.local.json` → `hooks`.
//! - Server MCP: `.mcp.json`, `.cursor/mcp.json`, `.qwen/settings.json`, `.gemini/settings.json`
//!   (`mcpServers`), `.codex/config.toml` (`[mcp_servers.x]`). Stato sempre «non provato».
//! - Plugin e marketplace: vedi [`super::plugins`]. Pipeline: `.cortex/pipelines/*/pipeline.json`.
//!
//! Fuori dalla cartella si legge **solo** la cache dei plugin di Claude Code
//! (`ScanOptions::plugins_dir`, di solito `$HOME/.claude/plugins`), e solo per i plugin abilitati
//! nel progetto (T9). Mai `~/.claude/projects` né altri file dell'utente.

use super::confined::{join, Places};
use super::frontmatter::{self, Frontmatter};
use super::plugins;
use super::*;
use crate::error::CortexResult;
use crate::files::scanner::EXCLUDED;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct ScanOptions {
    /// Profondità massima per cercare le istruzioni annidate.
    pub max_depth: usize,
    /// Voci di cartella visitate al massimo (poi `truncated`).
    pub max_entries: usize,
    /// Byte letti al massimo per file.
    pub max_file: usize,
    pub bot: bool,
    /// La cache dei plugin di Claude Code (`$HOME/.claude/plugins`). `None` = non si legge (default:
    /// i test non toccano mai la vera; l'app la imposta con [`app_plugins_dir`]).
    pub plugins_dir: Option<PathBuf>,
}

impl Default for ScanOptions {
    fn default() -> Self {
        ScanOptions {
            max_depth: 8,
            max_entries: 100_000,
            max_file: 256 * 1024,
            bot: false,
            plugins_dir: None,
        }
    }
}

impl ScanOptions {
    /// Le opzioni dell'app: con la cache dei plugin di [`app_plugins_dir`].
    pub fn for_app(bot: bool) -> Self {
        ScanOptions {
            bot,
            plugins_dir: app_plugins_dir(),
            ..ScanOptions::default()
        }
    }
}

/// La cache dei plugin di Claude Code che l'app legge: `CORTEX_CLAUDE_PLUGINS_DIR` se impostata,
/// altrimenti `$HOME/.claude/plugins`. In una prova `CORTEX_SMOKE` la cache si legge solo se sta in
/// `/tmp` (HOME finto): una prova non tocca mai i plugin veri.
pub fn app_plugins_dir() -> Option<PathBuf> {
    plugins_dir_from(
        std::env::var_os("CORTEX_CLAUDE_PLUGINS_DIR"),
        std::env::var_os("HOME"),
        std::env::var_os("CORTEX_SMOKE").is_some_and(|s| !s.is_empty()),
    )
}

/// La regola di [`app_plugins_dir`], senza leggere l'ambiente (per i test). La variabile deve
/// indicare una cartella che si chiama `plugins` (mai `~/.claude` intera né la HOME: niente
/// `projects` dentro), senza `..`.
pub fn plugins_dir_from(
    var: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
    smoke: bool,
) -> Option<PathBuf> {
    let dir = match var.filter(|d| !d.is_empty()) {
        Some(d) => PathBuf::from(d),
        None => PathBuf::from(home.filter(|h| !h.is_empty())?).join(".claude/plugins"),
    };
    let ok_name = dir.file_name().is_some_and(|n| n == "plugins")
        && dir.is_absolute()
        && !dir
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir));
    let in_tmp = dir.starts_with("/tmp") || dir.starts_with("/private/tmp");
    (ok_name && (!smoke || in_tmp)).then_some(dir)
}

/// Le istruzioni riconosciute per nome, a qualunque profondità.
const INSTRUCTION_FILES: &[(&str, &[Platform])] = &[
    ("CLAUDE.md", &[Platform::Claude]),
    ("CLAUDE.local.md", &[Platform::Claude]),
    ("AGENTS.md", &[Platform::Codex, Platform::Cursor]),
    ("QWEN.md", &[Platform::Qwen]),
    ("GEMINI.md", &[Platform::Gemini]),
];

/// (cartella, piattaforma, formato da verificare)
const AGENT_DIRS: &[(&str, Platform, bool)] = &[
    (".claude/agents", Platform::Claude, false),
    (".qwen/agents", Platform::Qwen, false),
    (".codex/agents", Platform::Codex, true),
    (".gemini/agents", Platform::Gemini, true),
];

/// (cartella, piattaforma, estensione)
const COMMAND_DIRS: &[(&str, Platform, &str)] = &[
    (".claude/commands", Platform::Claude, "md"),
    (".cursor/commands", Platform::Cursor, "md"),
    (".qwen/commands", Platform::Qwen, "toml"),
    (".gemini/commands", Platform::Gemini, "toml"),
];

pub const SETTINGS_FILES: &[&str] = &[".claude/settings.json", ".claude/settings.local.json"];

const MCP_FILES: &[(&str, Platform)] = &[
    (".mcp.json", Platform::Claude),
    (".cursor/mcp.json", Platform::Cursor),
    (".qwen/settings.json", Platform::Qwen),
    (".gemini/settings.json", Platform::Gemini),
];

/// Il raccoglitore di una scansione.
pub(crate) struct Ctx<'a> {
    pub c: &'a Places,
    pub opts: &'a ScanOptions,
    pub warnings: Vec<ScanWarning>,
    pub truncated: bool,
    pub visited: usize,
}

impl<'a> Ctx<'a> {
    pub fn new(c: &'a Places, opts: &'a ScanOptions) -> Self {
        Ctx {
            c,
            opts,
            warnings: vec![],
            truncated: false,
            visited: 0,
        }
    }

    pub fn warn(&mut self, path: &str, message: impl Into<String>) {
        self.warnings.push(ScanWarning {
            path: path.to_string(),
            message: message.into(),
        });
    }

    pub fn read(&mut self, rel: &str) -> Option<String> {
        if let Some(size) = self.c.size(rel) {
            if size as usize > self.opts.max_file {
                self.warn(
                    rel,
                    format!(
                        "File over {} KB: only the beginning was read.",
                        self.opts.max_file / 1024
                    ),
                );
            }
        }
        self.c.read_text(rel, self.opts.max_file)
    }

    pub fn json(&mut self, rel: &str) -> Option<serde_json::Value> {
        let text = self.read(rel)?;
        match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(v) => Some(v),
            Err(e) => {
                self.warn(rel, format!("Invalid JSON (line {}).", e.line()));
                None
            }
        }
    }

    /// File con estensione `ext` sotto `dir` (relativi alla root), fino a `depth` livelli.
    pub fn files_under(&mut self, dir: &str, ext: &str, depth: usize) -> Vec<String> {
        let mut out = vec![];
        let mut stack = vec![(dir.to_string(), 0usize)];
        while let Some((d, lvl)) = stack.pop() {
            for e in self.c.read_dir(&d) {
                self.visited += 1;
                if self.visited > self.opts.max_entries {
                    self.truncated = true;
                    return out;
                }
                let rel = join(&d, &e.name);
                if e.is_dir {
                    if lvl + 1 < depth && !EXCLUDED.contains(&e.name.as_str()) {
                        stack.push((rel, lvl + 1));
                    }
                } else if e.is_file && ext_of(&e.name) == ext {
                    out.push(rel);
                }
            }
        }
        out.sort();
        out
    }
}

fn ext_of(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => ext.to_lowercase(),
        _ => String::new(),
    }
}

fn stem(name: &str) -> &str {
    name.rsplit('/')
        .next()
        .unwrap_or(name)
        .rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(name)
}

pub fn scan(root: &Path, place_id: &str, opts: &ScanOptions) -> CortexResult<AgenticMap> {
    let c = Places::open(root, opts.plugins_dir.as_deref())?;
    Ok(scan_with(&c, place_id, opts))
}

/// La scansione su un progetto già confinato (e, se c'è, la cache dei plugin in `c.plugins`).
pub fn scan_with(c: &Places, place_id: &str, opts: &ScanOptions) -> AgenticMap {
    let t0 = Instant::now();
    let mut ctx = Ctx::new(c, opts);
    let instructions = instructions(&mut ctx);
    let mut agents = vec![];
    for (dir, platform, to_verify) in AGENT_DIRS {
        for rel in ctx.files_under(dir, "md", 4) {
            if let Some(a) = agent(&mut ctx, &rel, *platform, *to_verify, None) {
                agents.push(a);
            }
        }
    }
    let mut commands = vec![];
    for (dir, platform, ext) in COMMAND_DIRS {
        for rel in ctx.files_under(dir, ext, 4) {
            commands.push(command(&mut ctx, dir, &rel, *platform, None));
        }
    }
    let mut skills = vec![];
    for rel in ctx.files_under(".claude/skills", "md", 4) {
        if rel.ends_with("/SKILL.md") {
            skills.push(skill(&mut ctx, &rel, None));
        }
    }
    let mut hooks = vec![];
    for f in SETTINGS_FILES {
        if let Some(v) = ctx.json(f) {
            hooks.extend(hooks_of(&v, f, None));
        }
    }
    let mut mcp = vec![];
    for (f, platform) in MCP_FILES {
        if let Some(v) = ctx.json(f) {
            mcp.extend(mcp_of(&v, f, *platform, None));
        }
    }
    if let Some(text) = ctx.read(".codex/config.toml") {
        mcp.extend(codex_mcp(&text, ".codex/config.toml"));
    }

    // Plugin: quelli abilitati nel progetto, con il contenuto se i file sono su questo Mac (nel
    // repo o nella cache dei plugin di Claude Code).
    let settings = plugins::read_settings(&mut ctx);
    let market = plugins::read_marketplace(&mut ctx);
    let plugin_refs = plugins::plugin_refs(&mut ctx, &settings, market.as_ref());
    for p in plugin_refs.iter().filter(|p| p.enabled) {
        if let Some(dir) = p.dir.clone() {
            let found = plugins::contents(&mut ctx, &dir, &p.id);
            agents.extend(found.agents);
            commands.extend(found.commands);
            skills.extend(found.skills);
            hooks.extend(found.hooks);
            mcp.extend(found.mcp);
        }
    }

    // Due agenti con lo stesso nome: nei giri e nell'inventario vale il primo (il repo prima dei
    // plugin), come in `pipeline::run::agent_definitions`. Si dice sull'altro.
    let mut seen: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
    let mut shadowed = vec![];
    for a in &agents {
        match seen.get(a.name.as_str()) {
            Some(first) => shadowed.push((
                a.path.clone(),
                format!(
                    "Another agent is called “{}” ({first}): in pipelines and in “Read with AI” that one counts.",
                    a.name
                ),
            )),
            None => {
                seen.insert(&a.name, &a.path);
            }
        }
    }
    for (path, msg) in shadowed {
        ctx.warn(&path, msg);
    }

    let pipelines = pipelines(&mut ctx);
    let mut platforms: BTreeSet<Platform> = BTreeSet::new();
    platforms.extend(
        instructions
            .iter()
            .flat_map(|i| i.platforms.iter().copied()),
    );
    platforms.extend(agents.iter().flat_map(|a| a.platforms.iter().copied()));
    platforms.extend(commands.iter().flat_map(|a| a.platforms.iter().copied()));
    platforms.extend(skills.iter().flat_map(|a| a.platforms.iter().copied()));
    platforms.extend(mcp.iter().flat_map(|a| a.platforms.iter().copied()));
    if !hooks.is_empty() {
        platforms.insert(Platform::Claude);
    }
    AgenticMap {
        place_id: place_id.to_string(),
        root: c.root().to_string_lossy().into_owned(),
        bot: opts.bot,
        instructions,
        agents,
        commands,
        skills,
        hooks,
        mcp,
        plugins: plugin_refs,
        marketplace_file: market.map(|m| m.file),
        pipelines,
        platforms: platforms.into_iter().collect(),
        warnings: ctx.warnings,
        truncated: ctx.truncated,
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
    }
}

/* ---------- Istruzioni ---------- */

fn instruction(ctx: &mut Ctx, rel: &str, platforms: &[Platform], nested: bool) -> Instruction {
    let text = ctx.read(rel).unwrap_or_default();
    let (_, body) = frontmatter::parse(&text);
    Instruction {
        path: rel.to_string(),
        name: rel.rsplit('/').next().unwrap_or(rel).to_string(),
        platforms: platforms.to_vec(),
        lines: text.lines().count() as u32,
        summary: frontmatter::summary(&body),
        nested,
    }
}

fn instructions(ctx: &mut Ctx) -> Vec<Instruction> {
    let mut out = vec![];
    // Le istruzioni per nome, a ogni profondità (cartelle nascoste e pesanti escluse).
    let mut stack = vec![(String::new(), 0usize)];
    let mut found: Vec<(String, usize)> = vec![];
    'walk: while let Some((dir, depth)) = stack.pop() {
        for e in ctx.c.read_dir(&dir) {
            ctx.visited += 1;
            if ctx.visited > ctx.opts.max_entries {
                ctx.truncated = true;
                break 'walk;
            }
            let rel = join(&dir, &e.name);
            if e.is_dir {
                if e.name.starts_with('.') || EXCLUDED.contains(&e.name.as_str()) {
                    continue;
                }
                // Le cartelle dei bot non sono cartelle di progetto: niente istruzioni annidate lì.
                if ctx.opts.bot && depth == 0 && matches!(e.name.as_str(), "chats" | "registro") {
                    continue;
                }
                if depth + 1 > ctx.opts.max_depth {
                    ctx.truncated = true;
                    continue;
                }
                stack.push((rel, depth + 1));
            } else if e.is_file && INSTRUCTION_FILES.iter().any(|(n, _)| *n == e.name) {
                found.push((rel, depth));
            }
        }
    }
    found.sort_by(|a, b| (a.1, &a.0).cmp(&(b.1, &b.0)));
    for (rel, depth) in found {
        let name = rel.rsplit('/').next().unwrap_or(&rel).to_string();
        let plats = INSTRUCTION_FILES
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, p)| *p)
            .unwrap_or(&[]);
        out.push(instruction(ctx, &rel, plats, depth > 0));
    }
    for rel in [".claude/CLAUDE.md", ".claude/CLAUDE.local.md"] {
        if ctx.c.is_file(rel) {
            out.push(instruction(ctx, rel, &[Platform::Claude], false));
        }
    }
    if ctx.c.is_file(".cursorrules") {
        out.push(instruction(ctx, ".cursorrules", &[Platform::Cursor], false));
    }
    let mut rules = ctx.files_under(".cursor/rules", "mdc", 4);
    rules.extend(ctx.files_under(".cursor/rules", "md", 4));
    rules.sort();
    for rel in rules {
        out.push(instruction(ctx, &rel, &[Platform::Cursor], false));
    }
    if ctx.opts.bot {
        for rel in ["SOUL.md", "MEMORY.md"] {
            if ctx.c.is_file(rel) {
                out.push(instruction(ctx, rel, &[Platform::Claude], false));
            }
        }
        for rel in ctx.files_under("istruzioni", "md", 4) {
            out.push(instruction(ctx, &rel, &[Platform::Claude], false));
        }
    }
    out
}

/* ---------- Agenti, comandi, skill ---------- */

/// Avvisi del frontmatter di un agente (anche nella mappa).
fn agent_warnings(fm: &Frontmatter) -> Vec<String> {
    let mut w = fm.warnings.clone();
    if !fm.present {
        w.push(
            "The frontmatter is missing (name, description): the agent may not be loaded.".into(),
        );
    } else {
        if fm.text("name").is_none() {
            w.push("“name” is missing in the frontmatter.".into());
        }
        if fm.text("description").is_none() {
            w.push("“description” is missing in the frontmatter.".into());
        }
    }
    w
}

/// Un agente dal suo testo (già letto).
pub fn agent_from_text(
    rel: &str,
    text: &str,
    platform: Platform,
    to_verify: bool,
    plugin: Option<&str>,
) -> AgentDef {
    let (fm, body) = frontmatter::parse(text);
    let warnings = agent_warnings(&fm);
    let tools = fm.get("tools").map(|v| v.list()).unwrap_or_default();
    AgentDef {
        path: rel.to_string(),
        name: fm.text("name").unwrap_or_else(|| stem(rel).to_string()),
        platforms: vec![platform],
        description: fm
            .text("description")
            .map(|d| frontmatter::short_n(&d.replace('\n', " "), 400))
            .unwrap_or_else(|| frontmatter::summary(&body)),
        model: fm.text("model"),
        tools,
        permission: fm
            .text("permissionMode")
            .or_else(|| fm.text("permission-mode"))
            .or_else(|| fm.text("approval_policy")),
        memory: fm.text("memory"),
        plugin: plugin.map(str::to_string),
        // Dal repo o dalla cache dei plugin di Claude Code: in tutti e due i casi gira qui.
        origin: if rel.starts_with(super::confined::PLUGINS_PREFIX) {
            Origin::Marketplace
        } else {
            Origin::Repo
        },
        location: Location::Local,
        to_verify,
        warnings,
    }
}

pub(crate) fn agent(
    ctx: &mut Ctx,
    rel: &str,
    platform: Platform,
    to_verify: bool,
    plugin: Option<&str>,
) -> Option<AgentDef> {
    let text = ctx.read(rel)?;
    let a = agent_from_text(rel, &text, platform, to_verify, plugin);
    for w in &a.warnings {
        ctx.warn(rel, w.clone());
    }
    Some(a)
}

/// `description = "…"` (o `'…'`) in un TOML, senza crate: basta la riga.
fn toml_string(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == key)
            .then(|| frontmatter::unquote(v.trim()))
            .filter(|v| !v.is_empty() && !v.starts_with("\"\""))
    })
}

pub(crate) fn command(
    ctx: &mut Ctx,
    dir: &str,
    rel: &str,
    platform: Platform,
    plugin: Option<&str>,
) -> CommandDef {
    let inner = rel
        .strip_prefix(&format!("{}/", dir.trim_matches('/')))
        .unwrap_or(rel);
    let name = inner
        .rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(inner)
        .replace('/', ":");
    let text = ctx.read(rel).unwrap_or_default();
    let description = if rel.ends_with(".toml") {
        toml_string(&text, "description").unwrap_or_default()
    } else {
        let (fm, body) = frontmatter::parse(&text);
        for w in &fm.warnings {
            ctx.warn(rel, w.clone());
        }
        fm.text("description")
            .unwrap_or_else(|| frontmatter::summary(&body))
    };
    CommandDef {
        path: rel.to_string(),
        name,
        platforms: vec![platform],
        description,
        plugin: plugin.map(str::to_string),
    }
}

pub(crate) fn skill(ctx: &mut Ctx, rel: &str, plugin: Option<&str>) -> SkillDef {
    let text = ctx.read(rel).unwrap_or_default();
    let (fm, body) = frontmatter::parse(&text);
    for w in &fm.warnings {
        ctx.warn(rel, w.clone());
    }
    let dir_name = rel.rsplit('/').nth(1).unwrap_or("skill").to_string();
    SkillDef {
        path: rel.to_string(),
        name: fm.text("name").unwrap_or(dir_name),
        platforms: vec![Platform::Claude],
        description: fm
            .text("description")
            .unwrap_or_else(|| frontmatter::summary(&body)),
        plugin: plugin.map(str::to_string),
    }
}

/* ---------- Hook e server MCP ---------- */

pub fn hooks_of(v: &serde_json::Value, path: &str, plugin: Option<&str>) -> Vec<HookDef> {
    let mut out = vec![];
    let Some(events) = v.get("hooks").and_then(|h| h.as_object()) else {
        return out;
    };
    for (event, list) in events {
        let Some(list) = list.as_array() else {
            continue;
        };
        for (i, entry) in list.iter().enumerate() {
            let matcher = entry
                .get("matcher")
                .and_then(|m| m.as_str())
                .filter(|m| !m.is_empty())
                .map(str::to_string);
            let inner: Vec<&serde_json::Value> = match entry.get("hooks").and_then(|h| h.as_array())
            {
                Some(a) => a.iter().collect(),
                None => vec![entry],
            };
            for (j, h) in inner.iter().enumerate() {
                let Some(cmd) = h.get("command").and_then(|c| c.as_str()) else {
                    continue;
                };
                out.push(HookDef {
                    id: format!("{path}#{event}#{i}#{j}"),
                    event: event.clone(),
                    matcher: matcher.clone(),
                    command: mask_line(cmd),
                    path: path.to_string(),
                    plugin: plugin.map(str::to_string),
                });
            }
        }
    }
    out
}

const SECRET_WORDS: &[&str] = &[
    "token",
    "key",
    "secret",
    "password",
    "passwd",
    "auth",
    "bearer",
    "cookie",
    "credential",
];
pub const MASK: &str = "•••";

fn secretish(s: &str) -> bool {
    let l = s.to_lowercase();
    SECRET_WORDS.iter().any(|w| l.contains(w))
}

/// Un valore che sembra una chiave (lungo, senza spazi, misto di lettere e cifre) o un prefisso noto.
fn looks_like_secret(s: &str) -> bool {
    let known = [
        "sk-",
        "ghp_",
        "gho_",
        "github_pat_",
        "xox",
        "AKIA",
        "glpat-",
    ];
    if known.iter().any(|k| s.starts_with(k)) {
        return true;
    }
    s.len() >= 32
        && !s.contains('/')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        && s.chars().any(|c| c.is_ascii_digit())
        && s.chars().any(|c| c.is_ascii_alphabetic())
}

fn mask_url(s: &str) -> String {
    if let Some((base, _)) = s.split_once('?') {
        format!("{base}?{MASK}")
    } else {
        s.to_string()
    }
}

/// Maschera argomenti e assegnazioni che sembrano segreti.
pub fn mask_args(parts: &[String]) -> Vec<String> {
    let mut out = vec![];
    let mut hide_next = false;
    for p in parts {
        if hide_next {
            out.push(MASK.to_string());
            hide_next = false;
            continue;
        }
        if let Some((k, _)) = p.split_once('=') {
            if secretish(k) {
                out.push(format!("{k}={MASK}"));
                continue;
            }
        }
        if p.starts_with('-') && secretish(p) {
            out.push(p.clone());
            hide_next = true;
            continue;
        }
        if p.contains("://") {
            out.push(mask_url(p));
            continue;
        }
        if looks_like_secret(p) {
            out.push(MASK.to_string());
            continue;
        }
        out.push(p.clone());
    }
    out
}

pub fn mask_line(line: &str) -> String {
    let parts: Vec<String> = line.split(' ').map(str::to_string).collect();
    mask_args(&parts).join(" ")
}

pub fn mcp_of(
    v: &serde_json::Value,
    path: &str,
    platform: Platform,
    plugin: Option<&str>,
) -> Vec<McpServer> {
    let Some(servers) = v.get("mcpServers").and_then(|s| s.as_object()) else {
        return vec![];
    };
    servers
        .iter()
        .map(|(name, s)| {
            let url = s
                .get("url")
                .or_else(|| s.get("httpUrl"))
                .or_else(|| s.get("serverUrl"))
                .and_then(|u| u.as_str());
            let kind = s.get("type").and_then(|t| t.as_str()).unwrap_or("");
            let transport = match (kind, url) {
                ("sse", _) => McpTransport::Sse,
                ("http" | "streamable-http", _) => McpTransport::Http,
                (_, Some(_)) => McpTransport::Http,
                _ => McpTransport::Stdio,
            };
            let command = match transport {
                McpTransport::Stdio => {
                    let mut parts = vec![s
                        .get("command")
                        .and_then(|c| c.as_str())
                        .unwrap_or("")
                        .to_string()];
                    if let Some(args) = s.get("args").and_then(|a| a.as_array()) {
                        parts.extend(args.iter().filter_map(|a| a.as_str()).map(str::to_string));
                    }
                    mask_args(&parts).join(" ").trim().to_string()
                }
                _ => mask_url(url.unwrap_or("")),
            };
            let mut env_keys: Vec<String> = s
                .get("env")
                .and_then(|e| e.as_object())
                .map(|e| e.keys().cloned().collect())
                .unwrap_or_default();
            if let Some(h) = s.get("headers").and_then(|e| e.as_object()) {
                env_keys.extend(h.keys().map(|k| format!("header {k}")));
            }
            McpServer {
                id: format!("{path}#{name}"),
                name: name.clone(),
                path: path.to_string(),
                platforms: vec![platform],
                transport,
                command,
                env_keys,
                plugin: plugin.map(str::to_string),
            }
        })
        .collect()
}

/// `[mcp_servers.nome]` con `command`, `args`, `url` (Codex). Lettura per righe, niente crate.
/// (nome, comando, argomenti, url, chiavi d'ambiente) di una sezione `[mcp_servers.x]`.
type CodexServer = (String, String, Vec<String>, Option<String>, Vec<String>);

fn codex_mcp(text: &str, path: &str) -> Vec<McpServer> {
    let mut out: Vec<McpServer> = vec![];
    let mut cur: Option<CodexServer> = None;
    let flush = |cur: &mut Option<CodexServer>, out: &mut Vec<McpServer>| {
        if let Some((name, cmd, args, url, env)) = cur.take() {
            let (transport, command) = match url {
                Some(u) => (McpTransport::Http, mask_url(&u)),
                None => {
                    let mut parts = vec![cmd];
                    parts.extend(args);
                    (McpTransport::Stdio, mask_args(&parts).join(" "))
                }
            };
            out.push(McpServer {
                id: format!("{path}#{name}"),
                name,
                path: path.to_string(),
                platforms: vec![Platform::Codex],
                transport,
                command,
                env_keys: env,
                plugin: None,
            });
        }
    };
    let mut in_env = false;
    for line in text.lines() {
        let t = line.trim();
        if let Some(section) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            in_env = false;
            if let Some(name) = section.strip_prefix("mcp_servers.") {
                if let Some(base) = name.strip_suffix(".env") {
                    if cur.as_ref().is_some_and(|c| c.0 == base) {
                        in_env = true;
                        continue;
                    }
                }
                flush(&mut cur, &mut out);
                cur = Some((
                    frontmatter::unquote(name),
                    String::new(),
                    vec![],
                    None,
                    vec![],
                ));
            } else {
                flush(&mut cur, &mut out);
            }
            continue;
        }
        let Some(c) = cur.as_mut() else {
            continue;
        };
        let Some((k, v)) = t.split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim(), v.trim());
        if in_env {
            c.4.push(k.to_string());
            continue;
        }
        match k {
            "command" => c.1 = frontmatter::unquote(v),
            "url" => c.3 = Some(frontmatter::unquote(v)),
            "args" => {
                c.2 = v
                    .trim_start_matches('[')
                    .trim_end_matches(']')
                    .split(',')
                    .map(|x| frontmatter::unquote(x.trim()))
                    .filter(|x| !x.is_empty())
                    .collect()
            }
            "env" => {
                c.4 = v
                    .trim_start_matches('{')
                    .trim_end_matches('}')
                    .split(',')
                    .filter_map(|kv| kv.split_once('=').map(|(k, _)| k.trim().to_string()))
                    .filter(|k| !k.is_empty())
                    .collect()
            }
            _ => {}
        }
    }
    flush(&mut cur, &mut out);
    out
}

/* ---------- Pipeline ---------- */

fn pipelines(ctx: &mut Ctx) -> Vec<PipelineRef> {
    let mut out = vec![];
    for e in ctx.c.read_dir(".cortex/pipelines") {
        if !e.is_dir {
            continue;
        }
        let rel = format!(".cortex/pipelines/{}/pipeline.json", e.name);
        if !ctx.c.is_file(&rel) {
            continue;
        }
        let Some(v) = ctx.json(&rel) else {
            out.push(PipelineRef {
                id: e.name.clone(),
                name: e.name.clone(),
                path: rel,
                steps: 0,
                gates: 0,
            });
            continue;
        };
        let nodes = v.get("nodes").and_then(|n| n.as_array());
        let gates = nodes
            .map(|n| {
                n.iter()
                    .filter(|x| x.get("kind").and_then(|k| k.as_str()) == Some("gate"))
                    .count()
            })
            .unwrap_or(0);
        let steps = nodes.map(|n| n.len()).unwrap_or(0) - gates;
        out.push(PipelineRef {
            id: v
                .get("id")
                .and_then(|x| x.as_str())
                .unwrap_or(&e.name)
                .to_string(),
            name: v
                .get("name")
                .and_then(|x| x.as_str())
                .unwrap_or(&e.name)
                .to_string(),
            path: rel,
            steps: steps as u32,
            gates: gates as u32,
        });
    }
    out
}

/* ---------- Percorsi che contano (per l'osservatore) ---------- */

/// Un percorso relativo che cambia la mappa? (Usato dall'osservatore di T4 per `agentic-changed`.)
pub fn is_agentic_path(rel: &str) -> bool {
    let first = rel.split('/').next().unwrap_or("");
    let name = rel.rsplit('/').next().unwrap_or("");
    INSTRUCTION_FILES.iter().any(|(n, _)| *n == name)
        || matches!(
            first,
            ".claude"
                | ".cursor"
                | ".qwen"
                | ".gemini"
                | ".codex"
                | ".claude-plugin"
                | ".mcp.json"
                | ".cursorrules"
                | "istruzioni"
                | "SOUL.md"
                | "MEMORY.md"
        )
        || rel.starts_with(".cortex/pipelines")
        || name == "SKILL.md"
        || name == "plugin.json"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maschera_i_segreti() {
        let parts: Vec<String> = [
            "npx",
            "-y",
            "server",
            "--api-key",
            "abc",
            "TOKEN=xyz",
            "https://x.io/a?k=1",
            "sk-1234",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(
            mask_args(&parts).join(" "),
            "npx -y server --api-key ••• TOKEN=••• https://x.io/a?••• •••"
        );
    }

    #[test]
    fn codex_toml() {
        let s = codex_mcp(
            "model = \"x\"\n[mcp_servers.docs]\ncommand = \"npx\"\nargs = [\"-y\", \"docs\"]\n[mcp_servers.docs.env]\nAPI_KEY = \"segreto\"\n[mcp_servers.web]\nurl = \"https://e.x/mcp?t=1\"\n",
            ".codex/config.toml",
        );
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].command, "npx -y docs");
        assert_eq!(s[0].env_keys, vec!["API_KEY"]);
        assert_eq!(s[1].transport, McpTransport::Http);
        assert!(!format!("{s:?}").contains("segreto"));
    }

    #[test]
    fn percorsi_agentici() {
        assert!(is_agentic_path(".claude/agents/x.md"));
        assert!(is_agentic_path("pkg/CLAUDE.md"));
        assert!(is_agentic_path(".mcp.json"));
        assert!(!is_agentic_path("src/main.rs"));
    }
}
