//! Plugins and marketplaces **at project level** (Claude Code format):
//!
//! - `.claude-plugin/marketplace.json` in the repo: `{ name, owner?, plugins: [{ name, source,
//!   version?, description?, author? }] }`. `source` is a path in the repo (`./plugins/x`, read) or an
//!   object/URL of a marketplace outside the repo (its list is not read: it would need the network).
//! - `.claude/settings.json` (+ `.local`): `enabledPlugins: { "name@marketplace": true }` (the plugins
//!   installed in the project) and `extraKnownMarketplaces: { name: { source: {…} } }`.
//!
//! Where an enabled plugin's files are (T9), in this order:
//! 1. the folder declared by the project's marketplace (`source` a path in the repo);
//! 2. Claude Code's plugin cache (`ScanOptions::plugins_dir`, `$HOME/.claude/plugins`):
//!    `installed_plugins.json` → `installPath` (v1 format `{ id: {…} }` and v2 `{ id: [{…}] }`),
//!    otherwise `cache/<marketplace>/<plugin>/[<version>/]`.
//!
//! Only that cache, confined like the project (links and `..` that leave are not followed). Never
//! `~/.claude/projects` nor other user files, never the network. **Origin** (`repo` / `marketplace`)
//! and **location** (`local` / `missing`) are two distinct fields: a plugin «from a marketplace»
//! installed on this Mac is local. `plugin_action` writes only `enabledPlugins` in the project's
//! `.claude/settings.json`, keeping the rest of the file as it is.

use super::confined::{join, Places};
use super::scan::{self, Ctx, ScanOptions};
use super::*;
use crate::error::{CortexError, CortexResult};
use crate::files::doc;
use serde::de::{MapAccess, Visitor};
use serde::Deserializer;
use serde_json::value::RawValue;
use std::collections::BTreeMap;
use std::path::Path;

pub const MARKETPLACE_FILE: &str = ".claude-plugin/marketplace.json";
pub const SETTINGS_FILE: &str = ".claude/settings.json";
const SETTINGS_LOCAL: &str = ".claude/settings.local.json";
/// The index of the installed plugins in Claude Code's plugin cache.
const INSTALLED_FILE: &str = "~/.claude/plugins/installed_plugins.json";
const CACHE_DIR: &str = "~/.claude/plugins/cache";

#[derive(Debug, Clone, Default)]
pub struct ProjectSettings {
    /// Union of the two files (`.local` wins).
    pub enabled: BTreeMap<String, bool>,
    /// Declared marketplaces: name → source to show.
    pub extra_markets: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct MarketPlugin {
    pub name: String,
    pub version: Option<String>,
    pub description: String,
    pub author: Option<String>,
    /// The plugin's folder in the repo, if the source is local (and inside the project).
    pub local_dir: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone)]
pub struct Marketplace {
    pub name: String,
    pub file: String,
    pub plugins: Vec<MarketPlugin>,
}

fn source_label(v: &serde_json::Value) -> String {
    if let Some(s) = v.as_str() {
        return s.to_string();
    }
    let kind = v.get("source").and_then(|s| s.as_str()).unwrap_or("");
    let target = v
        .get("repo")
        .or_else(|| v.get("url"))
        .or_else(|| v.get("path"))
        .and_then(|s| s.as_str())
        .unwrap_or("");
    match (kind, target) {
        ("", "") => "unknown source".into(),
        ("", t) => t.into(),
        (k, "") => k.into(),
        (k, t) => format!("{k}: {t}"),
    }
}

pub(crate) fn read_settings(ctx: &mut Ctx) -> ProjectSettings {
    let mut s = ProjectSettings::default();
    for f in [SETTINGS_FILE, SETTINGS_LOCAL] {
        let Some(v) = ctx.json(f) else {
            continue;
        };
        if let Some(m) = v.get("enabledPlugins").and_then(|e| e.as_object()) {
            for (k, b) in m {
                s.enabled.insert(k.clone(), b.as_bool().unwrap_or(false));
            }
        }
        if let Some(m) = v.get("extraKnownMarketplaces").and_then(|e| e.as_object()) {
            for (k, m) in m {
                let src = m.get("source").map(source_label).unwrap_or_default();
                s.extra_markets.insert(k.clone(), src);
            }
        }
    }
    s
}

pub(crate) fn read_marketplace(ctx: &mut Ctx) -> Option<Marketplace> {
    if !ctx.c.is_file(MARKETPLACE_FILE) {
        return None;
    }
    let Some(v) = ctx.json(MARKETPLACE_FILE) else {
        return Some(Marketplace {
            name: "repo".into(),
            file: MARKETPLACE_FILE.into(),
            plugins: vec![],
        });
    };
    let name = v
        .get("name")
        .and_then(|n| n.as_str())
        .unwrap_or("repo")
        .to_string();
    let root = v
        .get("metadata")
        .and_then(|m| m.get("pluginRoot"))
        .and_then(|r| r.as_str())
        .unwrap_or("");
    let mut plugins = vec![];
    for p in v
        .get("plugins")
        .and_then(|p| p.as_array())
        .into_iter()
        .flatten()
    {
        let Some(pname) = p.get("name").and_then(|n| n.as_str()) else {
            ctx.warn(MARKETPLACE_FILE, "A plugin without “name”: skipped.");
            continue;
        };
        let source = p.get("source").cloned().unwrap_or(serde_json::Value::Null);
        let local_dir = source
            .as_str()
            .filter(|s| !s.contains("://"))
            .map(|s| {
                let base = if s.starts_with("./") || s.starts_with("../") || root.is_empty() {
                    s.to_string()
                } else {
                    format!("{}/{s}", root.trim_end_matches('/'))
                };
                normalize(&base)
            })
            // `~…` is the plugin cache prefix: a repo path never gets there.
            .and_then(|rel| rel.filter(|r| !r.starts_with('~') && ctx.c.is_dir(r)));
        if source.as_str().is_some_and(|s| !s.contains("://")) && local_dir.is_none() {
            ctx.warn(
                MARKETPLACE_FILE,
                format!(
                    "The plugin “{pname}” points to a folder that is not there (or outside the area)."
                ),
            );
        }
        let manifest = local_dir.as_ref().and_then(|d| {
            let f = join(d, ".claude-plugin/plugin.json");
            ctx.c.is_file(&f).then(|| ctx.json(&f)).flatten()
        });
        let field = |k: &str| {
            p.get(k)
                .and_then(|x| x.as_str())
                .or_else(|| {
                    manifest
                        .as_ref()
                        .and_then(|m| m.get(k))
                        .and_then(|x| x.as_str())
                })
                .map(str::to_string)
        };
        let author = p
            .get("author")
            .or_else(|| manifest.as_ref().and_then(|m| m.get("author")))
            .and_then(|a| {
                a.get("name")
                    .and_then(|n| n.as_str())
                    .or_else(|| a.as_str())
            })
            .map(str::to_string);
        plugins.push(MarketPlugin {
            name: pname.to_string(),
            version: field("version"),
            description: field("description").unwrap_or_default(),
            author,
            source: if local_dir.is_some() {
                local_dir.clone().unwrap_or_default()
            } else {
                source_label(&source)
            },
            local_dir,
        });
    }
    Some(Marketplace {
        name,
        file: MARKETPLACE_FILE.into(),
        plugins,
    })
}

/// `./a/../b` → `b`; `None` if it leaves the root.
fn normalize(rel: &str) -> Option<String> {
    let mut out: Vec<&str> = vec![];
    for c in rel.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                out.pop()?;
            }
            x => out.push(x),
        }
    }
    Some(out.join("/"))
}

fn split_id(id: &str) -> (String, String) {
    match id.rsplit_once('@') {
        Some((n, m)) => (n.to_string(), m.to_string()),
        None => (id.to_string(), String::new()),
    }
}

/// A name usable as a folder (no `/`, `.`, `..`, `~`).
fn safe_component(s: &str) -> bool {
    !s.is_empty() && s != "." && s != ".." && !s.contains(['/', '\\', '\0']) && !s.starts_with('~')
}

/// `1.10.0` > `1.9.2`: compared by numeric pieces, the rest as text.
fn version_key(s: &str) -> Vec<(u64, String)> {
    s.split(['.', '-', '+'])
        .map(|p| (p.parse::<u64>().unwrap_or(0), p.to_string()))
        .collect()
}

/// The `installPath`s of `id` in `installed_plugins.json` (this project's first).
fn install_paths(index: &serde_json::Value, id: &str, root: &Path) -> Vec<String> {
    let Some(entry) = index.get("plugins").and_then(|p| p.get(id)) else {
        return vec![];
    };
    let list: Vec<&serde_json::Value> = match entry.as_array() {
        Some(a) => a.iter().collect(),
        None => vec![entry],
    };
    let real = std::fs::canonicalize(root).ok();
    let mine = |e: &serde_json::Value| {
        e.get("projectPath")
            .and_then(|p| p.as_str())
            .is_some_and(|p| Path::new(p) == root || real.as_deref() == Some(Path::new(p)))
    };
    let mut out: Vec<(bool, String)> = list
        .iter()
        .filter_map(|e| {
            let p = e.get("installPath")?.as_str()?;
            Some((!mine(e), p.to_string()))
        })
        .collect();
    out.sort_by_key(|(other, _)| *other);
    out.into_iter().map(|(_, p)| p).collect()
}

/// The folder of a plugin installed by Claude Code, in the cache (`~/.claude/plugins/…`).
pub(crate) fn installed_dir(
    ctx: &mut Ctx,
    index: Option<&serde_json::Value>,
    id: &str,
) -> Option<String> {
    ctx.c.plugins.as_ref()?;
    let (name, mkt) = split_id(id);
    for abs in index
        .map(|v| install_paths(v, id, ctx.c.root()))
        .unwrap_or_default()
    {
        if let Some(rel) = ctx.c.plugins_rel(Path::new(&abs)) {
            if ctx.c.is_dir(&rel) {
                return Some(rel);
            }
        }
    }
    if !safe_component(&name) || !safe_component(&mkt) {
        return None;
    }
    let base = format!("{CACHE_DIR}/{mkt}/{name}");
    if !ctx.c.is_dir(&base) {
        return None;
    }
    let is_plugin = |c: &Places, d: &str| {
        c.is_file(&join(d, ".claude-plugin/plugin.json"))
            || ["agents", "commands", "skills"]
                .iter()
                .any(|x| c.is_dir(&join(d, x)))
    };
    if is_plugin(ctx.c, &base) {
        return Some(base);
    }
    // `cache/<marketplace>/<plugin>/<version>/`: the highest version; if the folders are not numeric
    // versions (e.g. git commits), the most recent.
    let mut versions: Vec<String> = ctx
        .c
        .read_dir(&base)
        .into_iter()
        .filter(|e| e.is_dir && !e.name.starts_with('.'))
        .map(|e| e.name)
        .collect();
    if versions
        .iter()
        .all(|v| v.starts_with(|c: char| c.is_ascii_digit()))
    {
        versions.sort_by_key(|v| version_key(v));
    } else {
        let mtime = |v: &String| {
            ctx.c
                .resolve(&join(&base, v))
                .and_then(|p| std::fs::metadata(p).ok())
                .and_then(|m| m.modified().ok())
        };
        versions.sort_by_cached_key(mtime);
    }
    versions
        .into_iter()
        .rev()
        .map(|v| join(&base, &v))
        .find(|d| is_plugin(ctx.c, d))
}

/// Claude Code's index of installed plugins, if the plugin cache is there.
pub(crate) fn installed_index(ctx: &mut Ctx) -> Option<serde_json::Value> {
    ctx.c.plugins.as_ref()?;
    ctx.c
        .is_file(INSTALLED_FILE)
        .then(|| ctx.json(INSTALLED_FILE))
        .flatten()
}

/// The `.claude-plugin/plugin.json` manifest of a plugin folder.
fn manifest_of(ctx: &mut Ctx, dir: &str) -> Option<serde_json::Value> {
    let f = join(dir, ".claude-plugin/plugin.json");
    ctx.c.is_file(&f).then(|| ctx.json(&f)).flatten()
}

/// Where a plugin's files are: the repo folder (origin `repo`) or Claude Code's plugin cache (origin
/// `marketplace`); `None` if they are not on this Mac.
pub(crate) fn locate(
    ctx: &mut Ctx,
    index: Option<&serde_json::Value>,
    id: &str,
    found: Option<&MarketPlugin>,
) -> (Origin, Option<String>) {
    if let Some(d) = found.and_then(|p| p.local_dir.clone()) {
        return (Origin::Repo, Some(d));
    }
    (Origin::Marketplace, installed_dir(ctx, index, id))
}

/// The plugins enabled in the project, with origin and location. The caller reads the content from `dir`.
pub(crate) fn plugin_refs(
    ctx: &mut Ctx,
    s: &ProjectSettings,
    market: Option<&Marketplace>,
) -> Vec<PluginRef> {
    let index = if s.enabled.values().any(|on| *on) {
        installed_index(ctx)
    } else {
        None
    };
    let mut out = vec![];
    for (id, _) in s.enabled.iter().filter(|(_, on)| **on) {
        let (name, mkt) = split_id(id);
        let found = market
            .filter(|m| m.name == mkt)
            .and_then(|m| m.plugins.iter().find(|p| p.name == name));
        let (origin, dir) = locate(ctx, index.as_ref(), id, found);
        let manifest = match (&dir, origin) {
            (Some(d), Origin::Marketplace) => manifest_of(ctx, d),
            _ => None,
        };
        let from_manifest = |k: &str| {
            manifest
                .as_ref()
                .and_then(|m| m.get(k))
                .and_then(|x| x.as_str())
                .map(str::to_string)
        };
        out.push(PluginRef {
            id: id.clone(),
            name: name.clone(),
            marketplace: mkt,
            enabled: true,
            origin,
            location: if dir.is_some() {
                Location::Local
            } else {
                Location::Missing
            },
            version: found
                .and_then(|p| p.version.clone())
                .or_else(|| from_manifest("version")),
            description: found
                .map(|p| p.description.clone())
                .filter(|d| !d.is_empty())
                .or_else(|| from_manifest("description"))
                .unwrap_or_default(),
            dir,
        });
    }
    out
}

/// A plugin's content (in the repo or in the cache): agents, commands, skills, hooks, MCP.
#[derive(Debug, Clone, Default)]
pub struct Contents {
    pub agents: Vec<AgentDef>,
    pub commands: Vec<CommandDef>,
    pub skills: Vec<SkillDef>,
    pub hooks: Vec<HookDef>,
    pub mcp: Vec<McpServer>,
}

pub(crate) fn contents(ctx: &mut Ctx, dir: &str, id: &str) -> Contents {
    let mut out = Contents::default();
    for rel in ctx.files_under(&join(dir, "agents"), "md", 3) {
        if let Some(a) = scan::agent(ctx, &rel, Platform::Claude, false, Some(id)) {
            out.agents.push(a);
        }
    }
    let cmd_dir = join(dir, "commands");
    for rel in ctx.files_under(&cmd_dir, "md", 3) {
        out.commands.push(scan::command(
            ctx,
            &cmd_dir,
            &rel,
            Platform::Claude,
            Some(id),
        ));
    }
    for rel in ctx.files_under(&join(dir, "skills"), "md", 4) {
        if rel.ends_with("/SKILL.md") {
            out.skills.push(scan::skill(ctx, &rel, Some(id)));
        }
    }
    let hooks = join(dir, "hooks/hooks.json");
    if ctx.c.is_file(&hooks) {
        if let Some(v) = ctx.json(&hooks) {
            out.hooks = scan::hooks_of(&v, &hooks, Some(id));
        }
    }
    out.mcp = mcp_of_plugin(ctx, dir, id);
    out
}

/// A plugin's MCP servers only (its `.mcp.json`), for the T18b registry.
pub(crate) fn mcp_of_plugin(ctx: &mut Ctx, dir: &str, id: &str) -> Vec<McpServer> {
    let mcp = join(dir, ".mcp.json");
    if ctx.c.is_file(&mcp) {
        if let Some(v) = ctx.json(&mcp) {
            return scan::mcp_of(&v, &mcp, Platform::Claude, Some(id));
        }
    }
    vec![]
}

/* ---------- Esploratore Marketplace ---------- */

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginContents {
    pub agents: Vec<String>,
    pub skills: Vec<String>,
    pub commands: Vec<String>,
    pub mcp: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub description: String,
    pub author: Option<String>,
    pub installed: bool,
    /// `repo` (folder in the project) or `marketplace`.
    pub origin: Origin,
    /// `local` if the files are on this Mac (repo or plugin cache), `missing` if not.
    pub location: Location,
    /// Where the files were read.
    pub dir: Option<String>,
    pub source: String,
    /// Only for plugins with their files on this Mac.
    pub contents: Option<PluginContents>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketplaceInfo {
    pub id: String,
    pub name: String,
    pub source: String,
    /// The repo file declaring it.
    pub file: Option<String>,
    /// The marketplace's list is in the repo (`.claude-plugin/marketplace.json`).
    pub in_repo: bool,
    pub plugins: Vec<PluginInfo>,
    /// Why the list is empty or partial.
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketplacesView {
    pub marketplaces: Vec<MarketplaceInfo>,
    /// `.claude/settings.json`: where it is written.
    pub settings_file: String,
    /// Hash of `.claude/settings.json` (`None` if missing): `plugin_action` checks it.
    pub settings_hash: Option<String>,
    pub warnings: Vec<ScanWarning>,
}

fn summary_of(c: Contents) -> PluginContents {
    PluginContents {
        agents: c.agents.into_iter().map(|a| a.name).collect(),
        skills: c.skills.into_iter().map(|s| s.name).collect(),
        commands: c
            .commands
            .into_iter()
            .map(|c| format!("/{}", c.name))
            .collect(),
        mcp: c.mcp.into_iter().map(|m| m.name).collect(),
    }
}

/// The project's marketplaces. `plugins_dir`: Claude Code's plugin cache (`None` = not read), from
/// which the plugins installed on this Mac are read.
pub fn list_marketplaces(
    root: &Path,
    plugins_dir: Option<&Path>,
) -> CortexResult<MarketplacesView> {
    let c = Places::open(root, plugins_dir)?;
    let opts = ScanOptions::default();
    let mut ctx = Ctx::new(&c, &opts);
    let settings = read_settings(&mut ctx);
    let market = read_marketplace(&mut ctx);
    let index = installed_index(&mut ctx);
    let mut out = vec![];
    if let Some(m) = &market {
        let mut plugins = vec![];
        for p in &m.plugins {
            let id = format!("{}@{}", p.name, m.name);
            let (origin, dir) = locate(&mut ctx, index.as_ref(), &id, Some(p));
            let contents = dir.as_ref().map(|d| summary_of(contents(&mut ctx, d, &id)));
            plugins.push(PluginInfo {
                installed: settings.enabled.get(&id).copied().unwrap_or(false),
                id,
                name: p.name.clone(),
                version: p.version.clone(),
                description: p.description.clone(),
                author: p.author.clone(),
                origin,
                location: if dir.is_some() {
                    Location::Local
                } else {
                    Location::Missing
                },
                dir,
                source: p.source.clone(),
                contents,
            });
        }
        out.push(MarketplaceInfo {
            id: m.name.clone(),
            name: m.name.clone(),
            source: m.file.clone(),
            file: Some(m.file.clone()),
            in_repo: true,
            plugins,
            note: None,
        });
    }
    // Marketplaces declared in settings or mentioned by an enabled plugin: their list is outside.
    let mut outside: BTreeMap<String, String> = settings.extra_markets.clone();
    for id in settings.enabled.keys() {
        let (_, m) = split_id(id);
        if !m.is_empty() && market.as_ref().is_none_or(|x| x.name != m) {
            outside
                .entry(m)
                .or_insert_with(|| "not declared in the area".into());
        }
    }
    for (name, source) in outside {
        if market.as_ref().is_some_and(|m| m.name == name) {
            continue;
        }
        let mut plugins = vec![];
        for (id, on) in settings
            .enabled
            .iter()
            .filter(|(id, _)| split_id(id).1 == name)
        {
            let dir = installed_dir(&mut ctx, index.as_ref(), id);
            let manifest = dir.as_ref().and_then(|d| manifest_of(&mut ctx, d));
            let field = |k: &str| {
                manifest
                    .as_ref()
                    .and_then(|m| m.get(k))
                    .and_then(|x| x.as_str())
                    .map(str::to_string)
            };
            let contents = dir.as_ref().map(|d| summary_of(contents(&mut ctx, d, id)));
            plugins.push(PluginInfo {
                id: id.clone(),
                name: split_id(id).0,
                version: field("version"),
                description: field("description").unwrap_or_default(),
                author: manifest
                    .as_ref()
                    .and_then(|m| m.get("author"))
                    .and_then(|a| {
                        a.get("name")
                            .and_then(|n| n.as_str())
                            .or_else(|| a.as_str())
                    })
                    .map(str::to_string),
                installed: *on,
                origin: Origin::Marketplace,
                location: if dir.is_some() {
                    Location::Local
                } else {
                    Location::Missing
                },
                dir,
                source: source.clone(),
                contents,
            });
        }
        out.push(MarketplaceInfo {
            id: name.clone(),
            name,
            source,
            file: Some(SETTINGS_FILE.into()),
            in_repo: false,
            plugins,
            note: Some(
                "Full list not read: the marketplace is outside the area (it would need the network). The plugins installed on this Mac are read from the Claude Code cache.".into(),
            ),
        });
    }
    let settings_hash = c
        .project
        .resolve(SETTINGS_FILE)
        .filter(|p| p.is_file())
        .and_then(|p| std::fs::read(p).ok())
        .map(|b| doc::hash(&b));
    Ok(MarketplacesView {
        marketplaces: out,
        settings_file: SETTINGS_FILE.into(),
        settings_hash,
        warnings: ctx.warnings,
    })
}

/* ---------- Install / Update / Remove ---------- */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PluginAction {
    Install,
    Update,
    Remove,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginActionResult {
    /// `done` or `conflict` (the file changed on disk: nothing written).
    pub status: String,
    pub message: String,
    pub settings_hash: Option<String>,
}

/// The top-level keys of a JSON object with the **original text** of the values: only what changes is
/// rewritten, the rest stays as it was (order and form).
struct Entries(Vec<(String, Box<RawValue>)>);

impl<'de> Deserialize<'de> for Entries {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Entries;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a JSON object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Entries, A::Error> {
                let mut out = vec![];
                while let Some((k, v)) = map.next_entry::<String, Box<RawValue>>()? {
                    out.push((k, v));
                }
                Ok(Entries(out))
            }
        }
        d.deserialize_map(V)
    }
}

/// Rewrites `enabledPlugins` in `text` (a JSON object), leaving the rest as it is.
pub fn set_enabled_plugin(text: &str, id: &str, on: bool) -> CortexResult<String> {
    let mut entries = if text.trim().is_empty() {
        vec![]
    } else {
        serde_json::from_str::<Entries>(text)
            .map_err(|e| {
                CortexError::InvalidData(format!(
                    "{SETTINGS_FILE} is not a valid JSON object (line {}): left untouched.",
                    e.line()
                ))
            })?
            .0
    };
    let pos = entries.iter().position(|(k, _)| k == "enabledPlugins");
    let mut map: serde_json::Map<String, serde_json::Value> = match pos {
        Some(i) => serde_json::from_str(entries[i].1.get()).map_err(|_| {
            CortexError::InvalidData(format!(
                "“enabledPlugins” in {SETTINGS_FILE} is not an object: left untouched."
            ))
        })?,
        None => serde_json::Map::new(),
    };
    if on {
        map.insert(id.to_string(), serde_json::Value::Bool(true));
    } else {
        map.remove(id);
    }
    let pretty = serde_json::to_string_pretty(&map)
        .map_err(|e| CortexError::Io(format!("JSON not written: {e}")))?
        .replace('\n', "\n  ");
    let raw = RawValue::from_string(pretty)
        .map_err(|e| CortexError::Io(format!("JSON not written: {e}")))?;
    match pos {
        Some(i) if map.is_empty() => {
            entries.remove(i);
        }
        Some(i) => entries[i].1 = raw,
        None if map.is_empty() => {}
        None => entries.push(("enabledPlugins".into(), raw)),
    }
    let body: Vec<String> = entries
        .iter()
        .map(|(k, v)| {
            format!(
                "  {}: {}",
                serde_json::to_string(k).unwrap_or_default(),
                v.get()
            )
        })
        .collect();
    Ok(if body.is_empty() {
        "{}\n".into()
    } else {
        format!("{{\n{}\n}}\n", body.join(",\n"))
    })
}

/// Runs the action on the project's `.claude/settings.json`. `expected`: the hash read by
/// `list_marketplaces` (`None` = the file was not there): if the file changed, no write.
pub fn plugin_action(
    root: &Path,
    plugin_id: &str,
    action: PluginAction,
    expected: Option<&str>,
) -> CortexResult<PluginActionResult> {
    // Only `enabledPlugins`: the plugin cache is not needed (nor read) to write.
    let view = list_marketplaces(root, None)?;
    let info = view
        .marketplaces
        .iter()
        .flat_map(|m| m.plugins.iter())
        .find(|p| p.id == plugin_id)
        .cloned();
    let Some(info) = info else {
        return Err(CortexError::NotFound(
            "Unknown plugin: it is in no marketplace of the area.".into(),
        ));
    };
    let on = match action {
        PluginAction::Update => {
            return Err(CortexError::NotAvailable(if info.origin == Origin::Repo {
                "The plugin is in the repo: it is already at the latest version.".into()
            } else {
                "Updating a plugin from a marketplace needs the network: in v1 it is not done from Cortex."
                    .into()
            }))
        }
        PluginAction::Install => true,
        PluginAction::Remove => false,
    };
    if view.settings_hash.as_deref() != expected {
        return Ok(PluginActionResult {
            status: "conflict".into(),
            message: format!("{SETTINGS_FILE} changed on disk: reload and try again."),
            settings_hash: view.settings_hash,
        });
    }
    let c = super::confined::Confined::new(root)?;
    // The file (or the `.claude` folder) must be inside the project: no links leading outside.
    if !c.is_dir(".claude") {
        if std::fs::symlink_metadata(root.join(".claude")).is_ok() {
            return Err(CortexError::InvalidData(
                ".claude leads outside the area: not written.".into(),
            ));
        }
        std::fs::create_dir(root.join(".claude"))
            .map_err(|e| CortexError::io(".claude folder not created", &e))?;
    }
    let target = match c.resolve(SETTINGS_FILE) {
        Some(p) => p,
        None if std::fs::symlink_metadata(root.join(SETTINGS_FILE)).is_ok() => {
            return Err(CortexError::InvalidData(format!(
                "{SETTINGS_FILE} leads outside the area: not written."
            )))
        }
        None => c
            .resolve(".claude")
            .map(|d| d.join("settings.json"))
            .ok_or_else(|| CortexError::InvalidData("Invalid path.".into()))?,
    };
    let current = std::fs::read_to_string(&target).unwrap_or_default();
    let next = set_enabled_plugin(&current, plugin_id, on)?;
    doc::write_atomic(&target, next.as_bytes())
        .map_err(|e| CortexError::io("Saving failed", &e))?;
    let name = info.name;
    Ok(PluginActionResult {
        status: "done".into(),
        message: if on {
            format!("“{name}” enabled in the area ({SETTINGS_FILE}).")
        } else {
            format!("“{name}” removed from the area ({SETTINGS_FILE}).")
        },
        settings_hash: Some(doc::hash(next.as_bytes())),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn riscrive_solo_enabled_plugins() {
        let text =
            "{\n  \"permissions\": {\n    \"allow\": [\"Bash(ls)\"]\n  },\n  \"hooks\": {}\n}\n";
        let out = set_enabled_plugin(text, "rev@repo", true).unwrap();
        assert_eq!(
            out,
            "{\n  \"permissions\": {\n    \"allow\": [\"Bash(ls)\"]\n  },\n  \"hooks\": {},\n  \"enabledPlugins\": {\n    \"rev@repo\": true\n  }\n}\n"
        );
        let back = set_enabled_plugin(&out, "rev@repo", false).unwrap();
        assert_eq!(back, text);
        assert_eq!(set_enabled_plugin("", "a@b", false).unwrap(), "{}\n");
        assert!(set_enabled_plugin("[1]", "a@b", true).is_err());
    }

    #[test]
    fn normalizza() {
        assert_eq!(normalize("./plugins/x").as_deref(), Some("plugins/x"));
        assert_eq!(normalize("../fuori"), None);
    }
}
