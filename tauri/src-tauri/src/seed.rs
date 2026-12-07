//! Seed/import (T20a, improvement I4): `cortex-tauri --seed <manifest.json> [--dry-run]` (alias
//! `--import`). Headless: no window, no WebView, no timers. It reads a manifest of areas and bots,
//! creates what is missing through the same store code the UI uses (`projects::add_named`,
//! `BotStore::create`, the MCP registry's `register_agent`), prints one JSON report on stdout and exits:
//! 0 = nothing in conflict and no error, 2 = conflicts, 1 = errors.
//!
//! Manifest (a new input format, so it may use «area» words; on disk the keys stay as they are):
//!
//! ```json
//! { "areas": [ { "name": "Cortex", "folder": "~/wip/cortex" } ],
//!   "bots": [ { "name": "Dev", "platform": "claude", "mode": "acceptEdits",
//!               "enabledAreas": ["Cortex"], "role": "…", "color": "teal", "symbol": "flask",
//!               "soulFile": "dev/SOUL.md", "memory": "# Memory of Dev\n…",
//!               "schedules": [ { "cron": "0 8 * * 1-5", "prompt": "…" } ] } ] }
//! ```
//!
//! Relative paths (`folder`, `soulFile`, `memoryFile`, an `enabledAreas` entry written as a path) resolve
//! against the manifest's folder. Idempotent: an area is matched by folder (canonical path), a bot by name
//! (case-insensitive); an existing item with different settings is a `conflict` with the field names and
//! is **never** overwritten. The data folder follows the app's rules (`CORTEX_DATA_DIR`, the real-data
//! protection, the Swift-app check, the instance lock): first `data_dir::check` and the whole plan,
//! read-only, so a refusal or any error writes nothing (not even the folder or the lock file); then
//! `data_dir::open` (lock held for the run), the plan again under the lock, and the writes. `--dry-run`
//! stops after the read-only plan.

use crate::bots::model::{BotAgent, BotConfig, BotDraft, MemoryMode, PermissionMode, Provider};
use crate::bots::model::{Schedule, Triggers, MEMORY_FILE, SOUL_FILE};
use crate::bots::store::{self, BotStore, BotStoreConfig};
use crate::data_dir::{self, DataDirInfo, EnvSnapshot, ProcessProbe, ReadonlyReason};
use crate::gate::WriteGate;
use crate::projects::{self, StoredProject};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const SEED_FLAG: &str = "--seed";
pub const IMPORT_FLAG: &str = "--import";
pub const DRY_RUN_FLAG: &str = "--dry-run";

/// Exit codes.
pub const EXIT_OK: i32 = 0;
pub const EXIT_ERRORS: i32 = 1;
pub const EXIT_CONFLICTS: i32 = 2;

/* ---------- Manifest ---------- */

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    #[serde(default)]
    pub areas: Vec<AreaSpec>,
    #[serde(default)]
    pub bots: Vec<BotSpec>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AreaSpec {
    pub name: String,
    pub folder: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BotSpec {
    pub name: String,
    pub platform: String,
    pub mode: String,
    pub enabled_areas: Vec<String>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub symbol: Option<String>,
    #[serde(default)]
    pub soul: Option<String>,
    #[serde(default)]
    pub soul_file: Option<String>,
    #[serde(default)]
    pub memory: Option<String>,
    #[serde(default)]
    pub memory_file: Option<String>,
    #[serde(default)]
    pub schedules: Option<Vec<ScheduleSpec>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScheduleSpec {
    pub cron: String,
    pub prompt: String,
}

/* ---------- Report ---------- */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    /// Created (with `--dry-run`: would be created).
    Created,
    Exists,
    Conflict,
    /// Not attempted: an earlier write failed (see `errors`).
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaReport {
    pub name: String,
    pub folder: String,
    pub status: Status,
    /// `None` only for an area a dry run would create.
    pub id: Option<String>,
    pub conflicts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotReport {
    pub name: String,
    pub status: Status,
    /// `None` only for a bot a dry run would create.
    pub id: Option<String>,
    /// The bot's folder under `<data>/bots/` (for a dry run: the one it would get).
    pub folder: String,
    pub conflicts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeedReport {
    pub ok: bool,
    pub dry_run: bool,
    pub areas: Vec<AreaReport>,
    pub bots: Vec<BotReport>,
    pub errors: Vec<String>,
    pub data_dir: String,
}

impl SeedReport {
    fn new(dry_run: bool) -> Self {
        SeedReport {
            ok: false,
            dry_run,
            areas: vec![],
            bots: vec![],
            errors: vec![],
            data_dir: String::new(),
        }
    }

    fn has_conflicts(&self) -> bool {
        self.areas.iter().any(|a| a.status == Status::Conflict)
            || self.bots.iter().any(|b| b.status == Status::Conflict)
    }

    /// Sets `ok` and returns the exit code.
    fn finish(&mut self) -> i32 {
        self.ok = self.errors.is_empty() && !self.has_conflicts();
        if !self.errors.is_empty() {
            EXIT_ERRORS
        } else if self.has_conflicts() {
            EXIT_CONFLICTS
        } else {
            EXIT_OK
        }
    }

    fn failed(mut self, error: String) -> (Self, i32) {
        self.errors.push(error);
        let code = self.finish();
        (self, code)
    }

    pub fn to_line(&self) -> String {
        serde_json::to_string(self)
            .unwrap_or_else(|_| "{\"ok\":false,\"errors\":[\"report not serializable\"]}".into())
    }
}

/* ---------- CLI ---------- */

/// True for `--seed`, `--import` and their `=<path>` forms.
pub fn is_seed_flag(arg: &str) -> bool {
    [SEED_FLAG, IMPORT_FLAG]
        .iter()
        .any(|f| arg == *f || arg.starts_with(&format!("{f}=")))
}

/// `(manifest, dry_run)` from the process arguments.
pub fn parse_args(args: &[String]) -> Result<(String, bool), String> {
    let dry_run = args.iter().any(|a| a == DRY_RUN_FLAG);
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        for f in [SEED_FLAG, IMPORT_FLAG] {
            if a == f {
                return match it.next() {
                    Some(p) if !p.starts_with("--") && !p.trim().is_empty() => {
                        Ok((p.clone(), dry_run))
                    }
                    _ => Err(format!(
                        "{f} needs the path of a manifest: cortex-tauri {f} <manifest.json> [--dry-run]"
                    )),
                };
            }
            if let Some(p) = a.strip_prefix(&format!("{f}=")) {
                if p.trim().is_empty() {
                    return Err(format!("{f}= needs the path of a manifest."));
                }
                return Ok((p.to_string(), dry_run));
            }
        }
    }
    Err("Usage: cortex-tauri --seed <manifest.json> [--dry-run]".into())
}

/// The real entry point (`main.rs`): prints the report, returns the exit code.
pub fn cli_main(args: &[String]) -> i32 {
    let (report, code) = match parse_args(args) {
        Ok((manifest, dry_run)) => run(
            Path::new(&manifest),
            dry_run,
            &EnvSnapshot::from_process(),
            Arc::new(data_dir::SystemProbe),
        ),
        Err(e) => SeedReport::new(args.iter().any(|a| a == DRY_RUN_FLAG)).failed(e),
    };
    crate::print_line(&report.to_line());
    code
}

/* ---------- The run ---------- */

/// The same probe for `data_dir::open` and for the write gate.
struct SharedProbe(Arc<dyn ProcessProbe + Send + Sync>);

impl ProcessProbe for SharedProbe {
    fn swift_app_running(&self) -> bool {
        self.0.swift_app_running()
    }
    fn pid_alive(&self, pid: u32) -> bool {
        self.0.pid_alive(pid)
    }
    fn own_pid(&self) -> u32 {
        self.0.own_pid()
    }
}

/// Why the seed does not write, in English, always ending with «Nothing was written.».
pub fn refusal_message(info: &DataDirInfo) -> String {
    let why = match info.readonly_reason.as_ref() {
        Some(ReadonlyReason::RealDataProtected) => format!(
            "The real data folder {} is read-only: writing to it is not turned on (run {} from the repo's tauri/ folder, or point CORTEX_DATA_DIR at another folder).",
            info.path.display(),
            crate::passaggio::ENABLE_COMMAND
        ),
        Some(ReadonlyReason::OtherInstance { app, pid }) => format!(
            "Another Cortex instance ({app}, pid {pid}) is using the data folder {}: close it first.",
            info.path.display()
        ),
        Some(ReadonlyReason::SwiftAppRunning) => {
            "The Cortex Swift app is open on the real data: close it first.".to_string()
        }
        Some(ReadonlyReason::NotWritable) | None => {
            if info.path.as_os_str().is_empty() {
                "The data folder is unknown: set CORTEX_DATA_DIR or HOME.".to_string()
            } else {
                format!("The data folder {} is not writable.", info.path.display())
            }
        }
    };
    format!("{why} Nothing was written.")
}

/// Runs the seed. Testable: the environment and the process probe come from outside.
pub fn run(
    manifest_path: &Path,
    dry_run: bool,
    env: &EnvSnapshot,
    probe: Arc<dyn ProcessProbe + Send + Sync>,
) -> (SeedReport, i32) {
    let mut report = SeedReport::new(dry_run);

    // 1. The manifest, before the data folder: a broken manifest never takes the lock.
    let Some(manifest_path) = data_dir::expand_and_normalize(
        &manifest_path.to_string_lossy(),
        env.home.as_deref(),
        env.cwd.as_deref(),
    ) else {
        return report.failed("The manifest path cannot be resolved.".into());
    };
    let manifest: Manifest = match std::fs::read(&manifest_path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(m) => m,
            Err(e) => {
                return report.failed(format!(
                    "The manifest {} is not valid: {e}",
                    manifest_path.display()
                ))
            }
        },
        Err(e) => {
            return report.failed(format!(
                "The manifest {} cannot be read: {e}",
                manifest_path.display()
            ))
        }
    };
    let base = manifest_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("/"));

    // 2. The data folder: first the app's decision without side effects, and the whole plan read-only,
    //    so a refusal or any error in the manifest writes nothing (not even the folder or the lock).
    let read_plan = |info: &DataDirInfo, report: &mut SeedReport| {
        report.areas.clear();
        report.bots.clear();
        report.errors.clear();
        // A gate that refuses every write: not even backups of broken files.
        let read_gate = Arc::new(WriteGate::new(
            DataDirInfo {
                writable: false,
                readonly_reason: Some(ReadonlyReason::NotWritable),
                ..info.clone()
            },
            Box::new(SharedProbe(Arc::clone(&probe))),
        ));
        let read_store = BotStore::new(read_gate, BotStoreConfig::default());
        plan(&manifest, &base, &info.path, env, &read_store, report)
    };
    let checked = data_dir::check(env, &SharedProbe(Arc::clone(&probe)));
    report.data_dir = checked.path.to_string_lossy().into_owned();
    if !checked.writable {
        return report.failed(refusal_message(&checked));
    }
    let planned = read_plan(&checked, &mut report);
    if !report.errors.is_empty() || dry_run {
        let code = report.finish();
        return (report, code);
    }

    // 3. Exactly like the app: `open` (creates an isolated folder, takes the instance lock for the whole
    //    run, removed at the end), then the plan again under the lock (nothing changed meanwhile).
    let (info, _lock) = data_dir::open(env, &SharedProbe(Arc::clone(&probe)));
    if !info.writable {
        report.areas.clear();
        report.bots.clear();
        return report.failed(refusal_message(&info));
    }
    drop(planned);
    let planned = read_plan(&info, &mut report);
    if !report.errors.is_empty() {
        let code = report.finish();
        return (report, code);
    }

    // 4. The writes, through the stores the UI uses.
    let dir = info.path.clone();
    let gate = Arc::new(WriteGate::new(info, Box::new(SharedProbe(probe))));
    apply(planned, &dir, &gate, &mut report);
    let code = report.finish();
    (report, code)
}

/* ---------- Plan ---------- */

/// A bot's area, resolved.
#[derive(Debug, Clone)]
enum AreaRef {
    Existing(String),
    /// Index in the manifest's `areas`: created by this run.
    New(usize),
}

struct BotPlan {
    report_index: usize,
    draft: BotDraft,
    areas: Vec<AreaRef>,
    memory: Option<String>,
}

struct Plan {
    /// (report index, folder as given, name) of the areas to create.
    new_areas: Vec<(usize, String, String)>,
    new_bots: Vec<BotPlan>,
}

fn resolve(raw: &str, base: &Path, env: &EnvSnapshot) -> Option<PathBuf> {
    data_dir::expand_and_normalize(raw, env.home.as_deref(), Some(base))
}

/// Canonical key of a folder (symlinks resolved, `/tmp` = `/private/tmp`), as the edit lock does.
fn folder_key(path: &str) -> String {
    crate::lock::key(path)
}

fn read_text(kind: &str, raw: &str, base: &Path, env: &EnvSnapshot) -> Result<String, String> {
    let path = resolve(raw, base, env).ok_or_else(|| format!("{kind} {raw}: path not valid."))?;
    std::fs::read_to_string(&path)
        .map_err(|e| format!("{kind} {} cannot be read: {e}", path.display()))
}

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

/// `claude`, `codex`, `qwen`, `grok` (or their labels, e.g. «Claude Code»).
pub fn parse_platform(s: &str) -> Option<Provider> {
    let n = norm(s);
    Provider::ALL.into_iter().find(|p| {
        let key = serde_json::to_string(p).unwrap_or_default();
        norm(&key) == n || norm(p.label()) == n
    })
}

/// `ask`, `acceptEdits`, `approveForMe`, `fullAccess` (or their labels, e.g. «Accept edits»).
pub fn parse_mode(s: &str) -> Option<PermissionMode> {
    let n = norm(s);
    PermissionMode::ALL.into_iter().find(|m| {
        let key = serde_json::to_string(m).unwrap_or_default();
        norm(&key) == n || norm(m.label()) == n
    })
}

fn blank_soul() -> String {
    store::templates()
        .into_iter()
        .find(|t| t.key == "vuoto")
        .map(|t| t.draft.soul)
        .unwrap_or_else(|| "# {name}\n".into())
}

fn plan(
    manifest: &Manifest,
    base: &Path,
    dir: &Path,
    env: &EnvSnapshot,
    bots: &BotStore,
    report: &mut SeedReport,
) -> Plan {
    let mut out = Plan {
        new_areas: vec![],
        new_bots: vec![],
    };
    let errors = &mut report.errors;

    // Existing areas: an unreadable or newer projects.json stops the seed (never set aside here).
    let existing: Vec<StoredProject> = match std::fs::read(projects::projects_path(dir)) {
        Ok(bytes) => match projects::decode(&bytes) {
            Ok(f) if f.version > 1 => {
                errors.push(
                    "projects.json is from a newer version of Cortex: it is not modified.".into(),
                );
                vec![]
            }
            Ok(f) => f.projects,
            Err(e) => {
                errors.push(format!(
                    "projects.json is unreadable ({e}): open Cortex once to set it aside, then seed again."
                ));
                vec![]
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
        Err(e) => {
            errors.push(format!("projects.json cannot be read: {e}"));
            vec![]
        }
    };

    // Areas.
    // (manifest index → (canonical key, id if it already exists)).
    let mut keys: Vec<Option<(String, Option<String>)>> = vec![];
    for a in &manifest.areas {
        let name = a.name.trim().to_string();
        let Some(folder) = resolve(&a.folder, base, env) else {
            errors.push(format!("Area “{}”: the folder path is not valid.", a.name));
            keys.push(None);
            continue;
        };
        let folder_s = folder.to_string_lossy().into_owned();
        if name.is_empty() {
            errors.push(format!("Area {folder_s}: the name cannot be empty."));
            keys.push(None);
            continue;
        }
        if !folder.is_dir() {
            errors.push(format!("Area “{name}”: {folder_s} is not a folder."));
            keys.push(None);
            continue;
        }
        let key = folder_key(&folder_s);
        if keys.iter().flatten().any(|(k, _)| *k == key) {
            errors.push(format!(
                "Area “{name}”: the folder {folder_s} appears twice in the manifest."
            ));
            keys.push(None);
            continue;
        }
        match existing.iter().find(|p| folder_key(&p.root_path) == key) {
            Some(p) => {
                let conflicts = if p.name == name {
                    vec![]
                } else {
                    vec!["name".to_string()]
                };
                report.areas.push(AreaReport {
                    name,
                    folder: folder_s,
                    status: if conflicts.is_empty() {
                        Status::Exists
                    } else {
                        Status::Conflict
                    },
                    id: Some(p.id.clone()),
                    conflicts,
                });
                keys.push(Some((key, Some(p.id.clone()))));
            }
            None => {
                out.new_areas
                    .push((report.areas.len(), folder_s.clone(), name.clone()));
                report.areas.push(AreaReport {
                    name,
                    folder: folder_s,
                    status: Status::Created,
                    id: None,
                    conflicts: vec![],
                });
                keys.push(Some((key, None)));
            }
        }
    }

    // Bots: an unreadable bot.json could hide a bot with the same name, so it stops the seed.
    let listed = bots.list();
    for w in bots.warnings() {
        errors.push(format!("{w} (fix it before seeding)"));
    }
    let mut names: Vec<String> = vec![];
    for b in &manifest.bots {
        let name = b.name.trim().to_string();
        let mut bad = |m: String| errors.push(format!("Bot “{name}”: {m}"));
        if names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            bad("appears twice in the manifest.".into());
            continue;
        }
        names.push(name.clone());
        let Some(provider) = parse_platform(&b.platform) else {
            bad(format!(
                "unknown platform “{}” (claude, codex, qwen, grok).",
                b.platform
            ));
            continue;
        };
        let Some(mode) = parse_mode(&b.mode) else {
            bad(format!(
                "unknown mode “{}” (ask, acceptEdits, approveForMe, fullAccess).",
                b.mode
            ));
            continue;
        };

        // Areas, first by name (the manifest's, then Cortex's), then by folder (same order). The same
        // area named twice counts once.
        let mut refs: Vec<AreaRef> = vec![];
        let mut area_error = false;
        for r in &b.enabled_areas {
            let rt = r.trim();
            let key = resolve(rt, base, env).map(|p| folder_key(&p.to_string_lossy()));
            let m_name: Vec<usize> = (0..manifest.areas.len())
                .filter(|i| manifest.areas[*i].name.trim().eq_ignore_ascii_case(rt))
                .collect();
            let e_name: Vec<&StoredProject> = existing
                .iter()
                .filter(|p| p.name.trim().eq_ignore_ascii_case(rt))
                .collect();
            let m_key: Vec<usize> = (0..manifest.areas.len())
                .filter(|i| matches!((&key, &keys[*i]), (Some(k), Some((kk, _))) if k == kk))
                .collect();
            let e_key: Vec<&StoredProject> = existing
                .iter()
                .filter(|p| key.as_deref() == Some(folder_key(&p.root_path).as_str()))
                .collect();
            let manifest_hit = |i: usize| match &keys[i] {
                Some((_, Some(id))) => Some(AreaRef::Existing(id.to_uppercase())),
                Some((_, None)) => Some(AreaRef::New(i)),
                // That area has its own error already.
                None => None,
            };
            let found: Result<Option<AreaRef>, String> = match (
                m_name.as_slice(),
                e_name.as_slice(),
                m_key.as_slice(),
                e_key.as_slice(),
            ) {
                ([i], _, _, _) => Ok(manifest_hit(*i)),
                ([], [p], _, _) => Ok(Some(AreaRef::Existing(p.id.to_uppercase()))),
                ([], [], [i], _) => Ok(manifest_hit(*i)),
                ([], [], [], [p]) => Ok(Some(AreaRef::Existing(p.id.to_uppercase()))),
                ([], [], [], []) => Err(format!(
                    "the area “{rt}” is neither in the manifest nor in Cortex."
                )),
                _ => Err(format!("the area “{rt}” is ambiguous: use its folder.")),
            };
            match found {
                Ok(Some(f)) => {
                    let dup = refs.iter().any(|x| match (x, &f) {
                        (AreaRef::Existing(a), AreaRef::Existing(b)) => a.eq_ignore_ascii_case(b),
                        (AreaRef::New(a), AreaRef::New(b)) => a == b,
                        _ => false,
                    });
                    if !dup {
                        refs.push(f);
                    }
                }
                Ok(None) => area_error = true,
                Err(e) => {
                    bad(e);
                    area_error = true;
                }
            }
        }
        if area_error {
            continue;
        }

        let soul = match (&b.soul, &b.soul_file) {
            (Some(_), Some(_)) => {
                bad("give either soul or soulFile, not both.".into());
                continue;
            }
            (Some(s), None) => Some(s.clone()),
            (None, Some(f)) => match read_text("soulFile", f, base, env) {
                Ok(s) => Some(s),
                Err(e) => {
                    bad(e);
                    continue;
                }
            },
            (None, None) => None,
        };
        let memory = match (&b.memory, &b.memory_file) {
            (Some(_), Some(_)) => {
                bad("give either memory or memoryFile, not both.".into());
                continue;
            }
            (Some(s), None) => Some(s.clone()),
            (None, Some(f)) => match read_text("memoryFile", f, base, env) {
                Ok(s) => Some(s),
                Err(e) => {
                    bad(e);
                    continue;
                }
            },
            (None, None) => None,
        };

        let draft = BotDraft {
            name: name.clone(),
            role: b.role.clone().unwrap_or_default(),
            group: String::new(),
            symbol: b.symbol.clone().unwrap_or_default(),
            color: b.color.clone().unwrap_or_default(),
            agent: BotAgent {
                provider,
                model: None,
            },
            permission_mode: mode,
            memory_mode: MemoryMode::Propose,
            // Placeholders for the areas this run creates: only to validate.
            enabled_projects: refs
                .iter()
                .map(|r| match r {
                    AreaRef::Existing(id) => id.clone(),
                    AreaRef::New(_) => crate::chat::model::new_id(),
                })
                .collect(),
            triggers: Triggers {
                chat: true,
                schedules: b
                    .schedules
                    .iter()
                    .flatten()
                    .map(|s| Schedule {
                        id: crate::chat::model::new_id(),
                        cron: s.cron.trim().to_string(),
                        prompt: s.prompt.clone(),
                        enabled: true,
                    })
                    .collect(),
            },
            soul: soul.clone().unwrap_or_else(blank_soul),
        };
        if let Err(e) = store::config_from_draft(&draft).validate() {
            bad(e.to_string());
            continue;
        }

        match listed
            .iter()
            .find(|(_, c)| c.name.trim().eq_ignore_ascii_case(&name))
        {
            Some((slug, c)) => {
                let conflicts = bot_conflicts(
                    c,
                    &bots.root.join(slug),
                    b,
                    &draft,
                    &refs,
                    soul.as_deref(),
                    memory.as_deref(),
                );
                report.bots.push(BotReport {
                    name,
                    status: if conflicts.is_empty() {
                        Status::Exists
                    } else {
                        Status::Conflict
                    },
                    id: Some(c.id.clone()),
                    folder: slug.clone(),
                    conflicts,
                });
            }
            None => {
                let mut draft = draft;
                draft.enabled_projects.clear();
                out.new_bots.push(BotPlan {
                    report_index: report.bots.len(),
                    draft,
                    areas: refs,
                    memory,
                });
                report.bots.push(BotReport {
                    folder: String::new(),
                    name,
                    status: Status::Created,
                    id: None,
                    conflicts: vec![],
                });
            }
        }
    }
    // The folders the new bots will get, in order (two names may slug the same).
    let mut taken: Vec<String> = vec![];
    for p in &out.new_bots {
        let slug = bots.next_slug(&p.draft.name, &taken);
        report.bots[p.report_index].folder = slug.clone();
        taken.push(slug);
    }
    out
}

/// The manifest's fields that differ from the existing bot (only those the manifest gives).
fn bot_conflicts(
    c: &BotConfig,
    dir: &Path,
    spec: &BotSpec,
    draft: &BotDraft,
    refs: &[AreaRef],
    soul: Option<&str>,
    memory: Option<&str>,
) -> Vec<String> {
    let mut out = vec![];
    if c.agent.provider != draft.agent.provider {
        out.push("platform");
    }
    if c.permission_mode != draft.permission_mode {
        out.push("mode");
    }
    let mut want: Vec<String> = refs
        .iter()
        .map(|r| match r {
            AreaRef::Existing(id) => id.to_uppercase(),
            // An area this run would create cannot be enabled on an existing bot yet.
            AreaRef::New(i) => format!("new:{i}"),
        })
        .collect();
    let mut have: Vec<String> = c
        .enabled_projects
        .iter()
        .map(|p| p.to_uppercase())
        .collect();
    want.sort();
    want.dedup();
    have.sort();
    have.dedup();
    if want != have {
        out.push("enabledAreas");
    }
    let wanted = store::config_from_draft(draft);
    if spec.role.is_some() && c.role != wanted.role {
        out.push("role");
    }
    if spec.color.is_some() && c.color != wanted.color {
        out.push("color");
    }
    if spec.symbol.is_some() && c.symbol != wanted.symbol {
        out.push("symbol");
    }
    if let Some(s) = soul {
        let on_disk = std::fs::read_to_string(dir.join(SOUL_FILE)).unwrap_or_default();
        if on_disk != store::with_name(s, &c.name) {
            out.push("soul");
        }
    }
    if let Some(m) = memory {
        let on_disk = std::fs::read_to_string(dir.join(MEMORY_FILE)).unwrap_or_default();
        if on_disk != m {
            out.push("memory");
        }
    }
    if spec.schedules.is_some() {
        let pairs = |v: &[Schedule]| {
            v.iter()
                .map(|s| (s.cron.trim().to_string(), s.prompt.clone()))
                .collect::<Vec<_>>()
        };
        if pairs(&c.triggers.schedules) != pairs(&draft.triggers.schedules) {
            out.push("schedules");
        }
    }
    out.into_iter().map(String::from).collect()
}

/* ---------- Apply ---------- */

/// Marks every item this run would still create as not attempted (after a write error).
fn skip_rest(report: &mut SeedReport) {
    for a in report
        .areas
        .iter_mut()
        .filter(|a| a.status == Status::Created && a.id.is_none())
    {
        a.status = Status::Skipped;
    }
    for b in report
        .bots
        .iter_mut()
        .filter(|b| b.status == Status::Created && b.id.is_none())
    {
        b.status = Status::Skipped;
    }
}

/// Writes the plan. The first write error stops it: what was created keeps its id, the rest becomes
/// `skipped`, and the error says which item failed and why.
fn apply(plan: Plan, dir: &Path, gate: &Arc<WriteGate>, report: &mut SeedReport) {
    // Areas: `projects::add_named`, the code behind «Add area» (one atomic write each).
    for (i, folder, name) in &plan.new_areas {
        match projects::add_named(dir, gate, folder, Some(name)) {
            Ok(p) => report.areas[*i].id = Some(p.id),
            Err(e) => {
                report
                    .errors
                    .push(format!("Area “{name}” not created: {}", e.message()));
                skip_rest(report);
                return;
            }
        }
    }
    if plan.new_bots.is_empty() {
        return;
    }
    let bots = BotStore::new(Arc::clone(gate), BotStoreConfig::default());
    // The MCP registry as at the app's start (T18b first-start migration of the bots already there),
    // then each new bot registered like «+ New bot» does (`create_bot`, which ignores a registry that
    // cannot be written: a bot without a record gets nothing beyond `cortex_*`). No secret is touched.
    let registry = crate::mcp_registry::McpRegistry::new(
        Arc::clone(gate),
        Arc::new(crate::mcp_registry::secrets::Unavailable(
            "The seed does not use secrets.".into(),
        )),
    );
    registry.migrate(
        &bots
            .list()
            .into_iter()
            .map(|(_, c)| c.id)
            .collect::<Vec<_>>(),
    );
    for b in &plan.new_bots {
        let mut draft = b.draft.clone();
        // Apply runs only without errors, so the report has one entry per manifest area, in order,
        // and every area created above has its id.
        draft.enabled_projects = b
            .areas
            .iter()
            .filter_map(|r| match r {
                AreaRef::Existing(id) => Some(id.clone()),
                AreaRef::New(i) => report.areas.get(*i).and_then(|a| a.id.clone()),
            })
            .collect();
        let name = report.bots[b.report_index].name.clone();
        let (slug, c) = match bots.create(draft) {
            Ok(v) => v,
            Err(e) => {
                report
                    .errors
                    .push(format!("Bot “{name}” not created: {}", e.message()));
                skip_rest(report);
                return;
            }
        };
        report.bots[b.report_index].id = Some(c.id.clone());
        report.bots[b.report_index].folder = slug.clone();
        let _ = registry.register_agent(
            &crate::mcp_registry::bot_key(&c.id),
            crate::mcp_registry::AgentOrigin::Own,
        );
        if let Some(m) = &b.memory {
            let res = {
                let _one = bots.files_lock();
                bots.write_text(&bots.root.join(&slug).join(MEMORY_FILE), m)
            };
            if let Err(e) = res {
                report.errors.push(format!(
                    "Bot “{name}” was created, but its MEMORY.md was not written: {}",
                    e.message()
                ));
                skip_rest(report);
                return;
            }
        }
    }
}
