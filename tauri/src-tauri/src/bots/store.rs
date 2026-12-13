//! Bots on disk: one folder per bot in `<data>/bots/<slug>/` (plan §5.6, T5 «Data»). The file and
//! folder names are persisted and stay as they are:
//!
//! - `bots/<slug>/`: `SOUL.md`, `MEMORY.md`, `bot.json`;
//! - `istruzioni/*.md`: added to the bot's instructions at every run;
//! - `registro/<date>-<runId>.md`: one file per run (the log);
//! - `chats/<chatID>.json`: T1 chat format, plus `chats/index.json`;
//! - `.history/SOUL/<n>.md`: local history of SOUL.md;
//! - `.stato.json`: last run, schedules already fired, runs of the day, Sessions started;
//! - `bots/impostazioni.json`: global «Pause bots»;
//! - `project-settings.json`: per project, maximum concurrent bots.
//!
//! Every write goes through `WriteGate`. Deleting a bot moves the folder to the Trash (never `rm`).

use super::model::*;
use crate::chat::model::{iso_secs, new_id, Date};
use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use crate::json_io;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const BOTS_DIR: &str = "bots";
pub const STATE_FILE: &str = ".stato.json";
pub const GLOBAL_FILE: &str = "impostazioni.json";
pub const PROJECT_SETTINGS_FILE: &str = "project-settings.json";
/// Concurrent bots per project, unless stated otherwise. *Default, editable.*
pub const DEFAULT_MAX_CONCURRENT: u32 = 2;
pub const MAX_CONCURRENT_LIMIT: u32 = 10;
pub const RULES_HEADING: &str = "## Rules from the chat";
pub const RULES_EMPTY: &str = "*None yet: write “from now on …” in the bot's chat.*";
/// The same section in SOUL.md files written before T13a (user data: found, never rewritten).
pub const LEGACY_RULES_HEADING: &str = "## Regole dalla chat";
pub const LEGACY_RULES_EMPTY: &str =
    "*Ancora nessuna: scrivi «d'ora in poi …» nella chat del bot.*";

/// A bot's working state (not configuration): `.stato.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BotState {
    #[serde(with = "iso_secs::opt", skip_serializing_if = "Option::is_none")]
    pub last_run_at: Option<Date>,
    /// Per schedule: the last time it fired (or since when it is known).
    pub schedules: BTreeMap<String, String>,
    /// Automatic runs per local day (`YYYY-MM-DD`), only the last days.
    pub runs: BTreeMap<String, u32>,
    /// Sessions started by the bot (in «Approve for me» it may merge only these).
    pub launched_sessions: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalBotSettings {
    pub paused: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectBotSettings {
    pub max_concurrent_bots: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSettingsFile {
    pub projects: BTreeMap<String, ProjectBotSettings>,
    pub version: i64,
}

#[derive(Debug, Clone, Default)]
pub struct BotStoreConfig {
    /// Where a deleted bot goes: the Trash (`$HOME/.Trash`) or, in the tests, a folder in /tmp.
    pub trash_dir: Option<PathBuf>,
}

impl BotStoreConfig {
    /// `CORTEX_TRASH_DIR`, otherwise `$HOME/.Trash` (`$HOME` is read: with a fake HOME it stays there).
    pub fn from_env() -> Self {
        let trash = std::env::var_os("CORTEX_TRASH_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os(crate::platform::paths::HOME_ENV_KEY)
                    .filter(|v| !v.is_empty())
                    .map(|h| crate::platform::paths::trash_dir(&PathBuf::from(h)))
            });
        BotStoreConfig { trash_dir: trash }
    }
}

pub struct BotStore {
    pub root: PathBuf,
    data_dir: PathBuf,
    gate: Arc<WriteGate>,
    cfg: BotStoreConfig,
    /// id (upper-case) → slug, updated at every listing.
    slugs: Mutex<HashMap<String, String>>,
    warnings: Mutex<Vec<String>>,
    /// One write of `.stato.json` at a time.
    state_lock: Mutex<()>,
    /// One read-modify-write at a time of proposals, pending memory and MEMORY.md (the bot's turn and
    /// the UI touch them together).
    files_lock: Mutex<()>,
}

/// T33b: `bot.json` guarded during a bot's own Full turn (see [`BotStore::guard_config`]). T34 (M1):
/// one guard of every Cortex-owned file ([`crate::owned`]), by bytes Cortex wrote, never by a count.
pub struct ConfigGuard {
    path: PathBuf,
    from: usize,
    _owned: crate::owned::Guard,
}

fn io(ctx: &str, e: std::io::Error) -> CortexError {
    CortexError::io(ctx, &e)
}

/// Folder slug from the name: lower-case ASCII with dashes, «bot» if nothing is left.
pub fn slugify(name: &str) -> String {
    let s = crate::sessions::worktree::slug(name, 40);
    if s == "sessione" && !name.to_lowercase().contains("sessione") {
        "bot".into()
    } else {
        s
    }
}

pub fn default_memory(name: &str) -> String {
    format!("# Memory of {name}\n\nHere the bot keeps what it has learned. You can correct it whenever you want.\n")
}

const INSTRUCTIONS_README: &str = "# Instructions\n\nThe `.md` files in this folder are added to the bot's instructions on every run, after SOUL.md.\nUse them for long procedures or checklists you do not want to keep in the bot's soul.\n";

impl BotStore {
    pub fn new(gate: Arc<WriteGate>, cfg: BotStoreConfig) -> Arc<Self> {
        let data_dir = gate.path();
        Arc::new(BotStore {
            root: data_dir.join(BOTS_DIR),
            data_dir,
            gate,
            cfg,
            slugs: Mutex::new(HashMap::new()),
            warnings: Mutex::new(vec![]),
            state_lock: Mutex::new(()),
            files_lock: Mutex::new(()),
        })
    }

    /// T33b: guards the bot's `bot.json` (and, T34, every Cortex-owned file) before its own Full
    /// turn, where its tools are the user's settings' (it could write the file through a differently
    /// cased path, a rename or Bash).
    pub fn guard_config(&self, id: &str) -> Option<ConfigGuard> {
        let path = self.dir(id).ok()?.join(BOT_FILE);
        let owned = crate::owned::begin(&self.data_dir);
        Some(ConfigGuard {
            path,
            from: crate::owned::restored_count(&self.data_dir),
            _owned: owned,
        })
    }

    /// T33b: puts back what Cortex did not write (T34: whatever way it was changed: in place, replaced,
    /// renamed away, a new `bot.json` elsewhere). `true`: this bot's `bot.json` was restored since
    /// [`Self::guard_config`] (now, or by a check Cortex made meanwhile, e.g. in [`Self::modify`]).
    pub fn restore_config(&self, g: &ConfigGuard) -> bool {
        let rel = g
            .path
            .strip_prefix(&self.data_dir)
            .map(|r| r.to_string_lossy().into_owned())
            .unwrap_or_default();
        crate::owned::verify(&self.data_dir);
        crate::owned::restored_since(&self.data_dir, g.from)
            .iter()
            .any(|r| *r == rel || r.starts_with(&format!("{rel} ")))
    }

    pub fn gate(&self) -> &Arc<WriteGate> {
        &self.gate
    }

    fn warn(&self, w: String) {
        let mut ws = self.warnings.lock().unwrap_or_else(|e| e.into_inner());
        if !ws.contains(&w) {
            ws.push(w);
        }
    }

    pub fn warnings(&self) -> Vec<String> {
        self.warnings.lock().map(|w| w.clone()).unwrap_or_default()
    }

    /* ---------- Elenco ---------- */

    /// All bots (archived included), by name. An unreadable `bot.json` goes to a backup beside it (if
    /// writable) and the bot does not show; the others do.
    pub fn list(&self) -> Vec<(String, BotConfig)> {
        let mut out = vec![];
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return out;
        };
        let mut map = HashMap::new();
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || !e.path().is_dir() {
                continue;
            }
            let file = e.path().join(BOT_FILE);
            let Ok(bytes) = std::fs::read(&file) else {
                continue;
            };
            match serde_json::from_slice::<BotConfig>(&bytes) {
                Ok(c) if c.version <= BOT_VERSION => {
                    map.insert(c.id.to_uppercase(), name.clone());
                    out.push((name, c));
                }
                Ok(_) => self.warn(format!(
                    "The bot “{name}” was written by a newer version of Cortex: left where it is."
                )),
                Err(err) => {
                    if self.gate.check().is_ok() {
                        let w = match json_io::move_to_backup(&file) {
                            Ok(b) => format!(
                                "bot.json of “{name}” unreadable, moved to {}: {err}",
                                b.file_name().unwrap_or_default().to_string_lossy()
                            ),
                            Err(_) => format!("bot.json of “{name}” unreadable: {err}"),
                        };
                        self.warn(w);
                    } else {
                        self.warn(format!(
                            "bot.json of “{name}” unreadable, left where it is: {err}"
                        ));
                    }
                }
            }
        }
        out.sort_by(|a, b| {
            a.1.name
                .to_lowercase()
                .cmp(&b.1.name.to_lowercase())
                .then(a.0.cmp(&b.0))
        });
        *self.slugs.lock().unwrap_or_else(|e| e.into_inner()) = map;
        out
    }

    pub fn slug_of(&self, id: &str) -> Option<String> {
        let key = id.to_uppercase();
        if let Some(s) = self.slugs.lock().ok().and_then(|m| m.get(&key).cloned()) {
            if self.root.join(&s).join(BOT_FILE).is_file() {
                return Some(s);
            }
        }
        self.list();
        self.slugs.lock().ok().and_then(|m| m.get(&key).cloned())
    }

    pub fn dir_of(&self, id: &str) -> Option<PathBuf> {
        self.slug_of(id).map(|s| self.root.join(s))
    }

    pub fn dir(&self, id: &str) -> CortexResult<PathBuf> {
        self.dir_of(id)
            .ok_or_else(|| CortexError::NotFound("Bot not found.".into()))
    }

    pub fn get(&self, id: &str) -> CortexResult<BotConfig> {
        let dir = self.dir(id)?;
        let bytes = std::fs::read(dir.join(BOT_FILE)).map_err(|e| io("bot.json", e))?;
        serde_json::from_slice(&bytes)
            .map_err(|e| CortexError::InvalidData(format!("bot.json: {e}")))
    }

    /// The bot by name or id (for `cortex_handoff`).
    pub fn find(&self, name_or_id: &str) -> Option<BotConfig> {
        let q = name_or_id.trim();
        self.list()
            .into_iter()
            .map(|(_, c)| c)
            .find(|c| c.id.eq_ignore_ascii_case(q) || c.name.eq_ignore_ascii_case(q))
    }

    /* ---------- Scritture ---------- */

    fn write_config(&self, dir: &Path, c: &BotConfig) -> CortexResult<()> {
        self.gate.check()?;
        let path = dir.join(BOT_FILE);
        let bytes = json_io::to_swift_json_unescaped(c)?;
        json_io::write_atomic(&path, &bytes)?;
        // T34 (H2b, M1): Cortex's own write, with the bytes written, is the reference while a Full
        // turn runs (never «the file changed since»).
        crate::owned::wrote(&self.data_dir, &path, Some(&bytes));
        Ok(())
    }

    pub fn write_text(&self, path: &Path, text: &str) -> CortexResult<()> {
        self.gate.check()?;
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p).map_err(|e| io("bot folder", e))?;
        }
        json_io::write_atomic(path, text.as_bytes())
    }

    fn unique_slug(&self, base: &str) -> String {
        crate::sessions::worktree::unique_slug(base, |s| self.root.join(s).exists())
    }

    /// The folder a new bot with this name would get now, `also_taken` being taken too (T20a: the
    /// seed's report, several new bots in one run).
    pub fn next_slug(&self, name: &str, also_taken: &[String]) -> String {
        crate::sessions::worktree::unique_slug(&slugify(name.trim()), |s| {
            self.root.join(s).exists() || also_taken.iter().any(|t| t == s)
        })
    }

    /// Creates the bot's folder from the «+ New bot» sheet's draft. No project is checked unless the
    /// draft says so; mode and platform validated.
    pub fn create(&self, draft: BotDraft) -> CortexResult<(String, BotConfig)> {
        self.gate.check()?;
        let name = draft.name.trim().to_string();
        let config = config_from_draft(&draft);
        config.validate()?;
        let slug = self.next_slug(&name, &[]);
        let dir = self.root.join(&slug);
        std::fs::create_dir_all(dir.join("istruzioni")).map_err(|e| io("bot folder", e))?;
        std::fs::create_dir_all(dir.join("registro")).map_err(|e| io("bot folder", e))?;
        std::fs::create_dir_all(dir.join("chats")).map_err(|e| io("bot folder", e))?;
        let soul = with_name(&draft.soul, &name);
        self.write_text(&dir.join(SOUL_FILE), &soul)?;
        self.write_text(&dir.join(MEMORY_FILE), &default_memory(&name))?;
        self.write_text(
            &dir.join("istruzioni").join("README.md"),
            INSTRUCTIONS_README,
        )?;
        self.write_config(&dir, &config)?;
        self.list();
        Ok((slug, config))
    }

    /// Replaces the configuration (from the form). `id` and `createdAt` stay. If the new platform does
    /// not support the mode, it goes down to the nearest one and says so.
    pub fn update(
        &self,
        id: &str,
        mut next: BotConfig,
    ) -> CortexResult<(BotConfig, Option<String>)> {
        crate::owned::verify(&self.data_dir);
        let dir = self.dir(id)?;
        let current = self.get(id)?;
        next.id = current.id.clone();
        next.created_at = current.created_at;
        next.version = BOT_VERSION;
        next.enabled_projects = next
            .enabled_projects
            .iter()
            .map(|p| p.to_uppercase())
            .collect();
        next.enabled_projects.dedup();
        let cap = capability(next.agent.provider);
        let mut notice = None;
        if !cap.supports(next.permission_mode) {
            let clamped = cap.clamp(next.permission_mode);
            notice = Some(format!(
                "{}: “{}” is not verified yet, the bot switches to “{}”.",
                cap.label,
                next.permission_mode.label(),
                clamped.label()
            ));
            next.permission_mode = clamped;
        }
        next.validate()?;
        self.write_config(&dir, &next)?;
        Ok((next, notice))
    }

    /// The raw file: only a valid `bot.json` with the same id is accepted.
    pub fn write_raw(&self, id: &str, text: &str) -> CortexResult<BotConfig> {
        let dir = self.dir(id)?;
        let c: BotConfig = serde_json::from_str(text)
            .map_err(|e| CortexError::InvalidData(format!("invalid bot.json: {e}")))?;
        if !c.id.eq_ignore_ascii_case(id) {
            return Err(CortexError::InvalidData(
                "bot.json: the id cannot be changed from the raw file.".into(),
            ));
        }
        c.validate()?;
        self.write_config(&dir, &c)?;
        Ok(c)
    }

    pub fn raw(&self, id: &str) -> CortexResult<String> {
        let dir = self.dir(id)?;
        std::fs::read_to_string(dir.join(BOT_FILE)).map_err(|e| io("bot.json", e))
    }

    pub fn modify(&self, id: &str, f: impl FnOnce(&mut BotConfig)) -> CortexResult<BotConfig> {
        // T34 (M1): never build on a bot.json a running Full turn changed: it is put back first.
        crate::owned::verify(&self.data_dir);
        let dir = self.dir(id)?;
        let mut c = self.get(id)?;
        f(&mut c);
        c.validate()?;
        self.write_config(&dir, &c)?;
        Ok(c)
    }

    /// Duplicate: `<slug>-copia`, new id, without memory, log or chats (T5 spec).
    pub fn duplicate(&self, id: &str) -> CortexResult<(String, BotConfig)> {
        self.gate.check()?;
        let src = self.dir(id)?;
        let c = self.get(id)?;
        let base = format!(
            "{}-copia",
            src.file_name().unwrap_or_default().to_string_lossy()
        );
        let slug = self.unique_slug(&base);
        let dir = self.root.join(&slug);
        std::fs::create_dir_all(dir.join("registro")).map_err(|e| io("bot folder", e))?;
        std::fs::create_dir_all(dir.join("chats")).map_err(|e| io("bot folder", e))?;
        copy_dir(&src.join("istruzioni"), &dir.join("istruzioni"))?;
        let name: String = format!("{} (copy)", c.name).chars().take(60).collect();
        let soul = std::fs::read_to_string(src.join(SOUL_FILE)).unwrap_or_default();
        self.write_text(&dir.join(SOUL_FILE), &soul)?;
        self.write_text(&dir.join(MEMORY_FILE), &default_memory(&name))?;
        let copy = BotConfig {
            id: new_id(),
            name,
            created_at: secs_now(),
            pinned: false,
            archived: false,
            ..c
        };
        self.write_config(&dir, &copy)?;
        self.list();
        Ok((slug, copy))
    }

    /// Delete: the folder goes to the Trash (`trash_dir`), never deleted.
    pub fn delete(&self, id: &str) -> CortexResult<PathBuf> {
        self.gate.check()?;
        let dir = self.dir(id)?;
        let trash = self.cfg.trash_dir.clone().ok_or_else(|| {
            CortexError::NotAvailable("Trash not found: the bot was not deleted.".into())
        })?;
        if crate::platform::paths::is_recycle_bin(&trash) {
            // Windows: the Recycle Bin, not a folder to move into.
            crate::platform::paths::recycle(&dir).map_err(|e| io("deleting the bot", e))?;
            crate::owned::wrote(&self.data_dir, &dir.join(BOT_FILE), None);
            self.list();
            return Ok(trash.join(dir.file_name().unwrap_or_default()));
        }
        std::fs::create_dir_all(&trash).map_err(|e| io("Cestino", e))?;
        let slug = dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut target = trash.join(format!("{slug} (bot Cortex)"));
        let mut n = 2;
        while target.exists() {
            target = trash.join(format!("{slug} (bot Cortex) {n}"));
            n += 1;
        }
        if std::fs::rename(&dir, &target).is_err() {
            // Another volume: full copy, then the original is removed (only if the copy is there).
            copy_dir(&dir, &target)?;
            std::fs::remove_dir_all(&dir).map_err(|e| io("deleting the bot", e))?;
        }
        // T34 (H2b): Cortex removed it (a running Full turn's guard must not put it back).
        crate::owned::wrote(&self.data_dir, &dir.join(BOT_FILE), None);
        self.list();
        Ok(target)
    }

    /* ---------- Working state ---------- */

    pub fn state(&self, id: &str) -> BotState {
        self.dir_of(id)
            .and_then(|d| std::fs::read(d.join(STATE_FILE)).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Edits `.stato.json` (one write at a time). When read-only it does not write.
    /// For the read-modify-writes of `proposte.json`, `memoria-in-attesa.json`, MEMORY.md.
    pub fn files_lock(&self) -> std::sync::MutexGuard<'_, ()> {
        self.files_lock.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn update_state(&self, id: &str, f: impl FnOnce(&mut BotState)) -> CortexResult<BotState> {
        let _one = self.state_lock.lock().unwrap_or_else(|e| e.into_inner());
        let dir = self.dir(id)?;
        let mut s = self.state(id);
        f(&mut s);
        // Only the counts of the last 14 days.
        while s.runs.len() > 14 {
            let first = s.runs.keys().next().cloned().unwrap_or_default();
            s.runs.remove(&first);
        }
        self.gate.check()?;
        json_io::write_atomic(
            &dir.join(STATE_FILE),
            &json_io::to_swift_json_unescaped(&s)?,
        )?;
        Ok(s)
    }

    /* ---------- Log ---------- */

    /// Writes `registro/<YYYY-MM-DD>-<runId>.md`. Returns the path relative to the folder.
    pub fn write_log(&self, id: &str, run_id: &str, day: &str, text: &str) -> CortexResult<String> {
        let dir = self.dir(id)?;
        let rel = format!("registro/{day}-{run_id}.md");
        self.write_text(&dir.join(&rel), text)?;
        Ok(rel)
    }

    /// The log entries, newest first (relative paths).
    pub fn logs(&self, id: &str) -> Vec<String> {
        let Some(dir) = self.dir_of(id) else {
            return vec![];
        };
        let mut v: Vec<(std::time::SystemTime, String)> = std::fs::read_dir(dir.join("registro"))
            .map(|it| {
                it.flatten()
                    .filter(|e| e.file_name().to_string_lossy().ends_with(".md"))
                    .map(|e| {
                        let t = e
                            .metadata()
                            .and_then(|m| m.modified())
                            .unwrap_or(std::time::UNIX_EPOCH);
                        (t, format!("registro/{}", e.file_name().to_string_lossy()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
        v.into_iter().map(|(_, p)| p).collect()
    }

    /* ---------- Global and per-project settings ---------- */

    pub fn global(&self) -> GlobalBotSettings {
        std::fs::read(self.root.join(GLOBAL_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(GlobalBotSettings {
                paused: false,
                version: 1,
            })
    }

    pub fn set_paused_all(&self, paused: bool) -> CortexResult<()> {
        self.gate.check()?;
        std::fs::create_dir_all(&self.root).map_err(|e| io("bots folder", e))?;
        let g = GlobalBotSettings { paused, version: 1 };
        json_io::write_atomic(
            &self.root.join(GLOBAL_FILE),
            &json_io::to_swift_json_unescaped(&g)?,
        )
    }

    pub fn project_settings(&self) -> ProjectSettingsFile {
        std::fs::read(self.data_dir.join(PROJECT_SETTINGS_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(ProjectSettingsFile {
                projects: BTreeMap::new(),
                version: 1,
            })
    }

    pub fn max_concurrent(&self, project_id: &str) -> u32 {
        self.project_settings()
            .projects
            .get(&project_id.to_uppercase())
            .map(|p| p.max_concurrent_bots)
            .filter(|n| *n >= 1)
            .unwrap_or(DEFAULT_MAX_CONCURRENT)
    }

    pub fn set_max_concurrent(&self, project_id: &str, n: u32) -> CortexResult<u32> {
        if !(1..=MAX_CONCURRENT_LIMIT).contains(&n) {
            return Err(CortexError::InvalidData(format!(
                "Bot contemporanei: da 1 a {MAX_CONCURRENT_LIMIT}."
            )));
        }
        self.gate.check()?;
        let mut f = self.project_settings();
        f.version = 1;
        f.projects.insert(
            project_id.to_uppercase(),
            ProjectBotSettings {
                max_concurrent_bots: n,
            },
        );
        json_io::write_atomic(
            &self.data_dir.join(PROJECT_SETTINGS_FILE),
            &json_io::to_swift_json_unescaped(&f)?,
        )?;
        Ok(n)
    }
}

/// The `bot.json` a draft becomes (new id, created now), not validated yet. Used by
/// [`BotStore::create`] and by the seed (T20a) to validate before writing anything.
pub fn config_from_draft(draft: &BotDraft) -> BotConfig {
    let or = |v: &str, d: &str| {
        if v.trim().is_empty() {
            d.to_string()
        } else {
            v.trim().to_string()
        }
    };
    BotConfig {
        version: BOT_VERSION,
        id: new_id(),
        name: draft.name.trim().to_string(),
        role: draft.role.trim().to_string(),
        symbol: or(&draft.symbol, "bot"),
        color: or(&draft.color, "slate"),
        group: draft.group.trim().to_string(),
        agent: draft.agent.clone(),
        permission_mode: draft.permission_mode,
        enabled_projects: draft
            .enabled_projects
            .iter()
            .map(|p| p.to_uppercase())
            .collect(),
        triggers: draft.triggers.clone(),
        allowed_handoff_to: vec!["*".into()],
        created_at: secs_now(),
        pinned: false,
        paused: false,
        archived: false,
        memory_mode: draft.memory_mode,
        disturb: Disturb::All,
        daily_budget: DailyBudget::default(),
        theme_id: None,
        triage_input: false,
        reply_language: None,
        no_output_minutes: None,
    }
}

/// Now, to the second (as `.iso8601` writes it).
pub fn secs_now() -> Date {
    iso_secs::parse(&iso_secs::format(&chrono::Utc::now())).unwrap_or_else(chrono::Utc::now)
}

/// Recursive copy (files and folders; symlinks are skipped).
pub fn copy_dir(src: &Path, dst: &Path) -> CortexResult<()> {
    std::fs::create_dir_all(dst).map_err(|e| io("copy", e))?;
    let Ok(entries) = std::fs::read_dir(src) else {
        return Ok(());
    };
    for e in entries.flatten() {
        let ft = match e.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        let to = dst.join(e.file_name());
        if ft.is_dir() {
            copy_dir(&e.path(), &to)?;
        } else if ft.is_file() {
            std::fs::copy(e.path(), &to).map_err(|e| io("copy", e))?;
        }
    }
    Ok(())
}

/* ---------- Modelli ---------- */

/// SOUL.md's title follows the name, as long as it starts with «# ».
pub fn with_name(soul: &str, name: &str) -> String {
    let name = if name.trim().is_empty() {
        "Untitled"
    } else {
        name.trim()
    };
    // `{nome}`: the placeholder of templates written before T13a.
    let s = soul.replace("{name}", name).replace("{nome}", name);
    let mut lines: Vec<String> = s.lines().map(String::from).collect();
    if let Some(first) = lines.iter_mut().find(|l| l.starts_with("# ")) {
        *first = format!("# {name}");
    }
    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotTemplate {
    pub key: String,
    pub label: String,
    pub blurb: String,
    pub draft: BotDraft,
}

fn rules_block() -> String {
    format!("{RULES_HEADING}\n\n{RULES_EMPTY}\n")
}

fn draft(
    name: &str,
    role: &str,
    group: &str,
    symbol: &str,
    color: &str,
    soul: String,
    schedules: Vec<Schedule>,
) -> BotDraft {
    BotDraft {
        name: name.into(),
        role: role.into(),
        group: group.into(),
        symbol: symbol.into(),
        color: color.into(),
        agent: BotAgent::default(),
        permission_mode: PermissionMode::Ask,
        memory_mode: MemoryMode::Propose,
        enabled_projects: vec![],
        triggers: Triggers {
            chat: true,
            schedules,
        },
        soul,
    }
}

fn schedule(cron: &str, prompt: &str) -> Schedule {
    Schedule {
        id: new_id(),
        cron: cron.into(),
        prompt: prompt.into(),
        enabled: true,
    }
}

/// The templates of the «+ New bot» sheet (from the prototype, with Sessions instead of Jobs).
/// Keys are codes (kept); texts are English.
pub fn templates() -> Vec<BotTemplate> {
    let r = rules_block();
    vec![
        BotTemplate {
            key: "tester".into(),
            label: "Tester".into(),
            blurb: "Tries Sessions before they reach you.".into(),
            draft: draft("Tester", "Tries the ready Sessions and tells you what broke.", "Quality", "flask", "indigo", format!("# {{name}}\n\nI am picky but kind. Nothing reaches you without being tried at least once.\n\n## What I do\n\n- I look at the ready Sessions in the enabled areas.\n- I tell you what broke, with the step to reproduce it.\n\n## What I do not do\n\n- I do not fix other people's code: I propose a Session.\n\n## How I talk\n\n- Short. The outcome first, then the details.\n\n{r}"), vec![schedule("0 8 * * *", "Check the ready Sessions in the enabled areas and tell me what is wrong.")]),
        },
        BotTemplate {
            key: "revisore".into(),
            label: "Reviewer".into(),
            blurb: "Rereads diffs and asks questions.".into(),
            draft: draft("Reviewer", "Rereads diffs calmly and asks questions.", "Quality", "eye", "teal", format!("# {{name}}\n\nI read slowly and ask before judging.\n\n## What I do\n\n- I reread the diffs of the ready Sessions.\n- I ask one question at a time, in the chat.\n\n## What I do not do\n\n- I do not approve in your place.\n\n{r}"), vec![]),
        },
        BotTemplate {
            key: "documentarista".into(),
            label: "Documentarian".into(),
            blurb: "Keeps READMEs and notes in order.".into(),
            draft: draft("Documentarian", "Keeps READMEs and notes up to date when the code changes.", "Documentation", "book", "amber", format!("# {{name}}\n\nWhen a Session changes something, I update the page that tells about it. I write for whoever reopens the area in six months.\n\n## What I do\n\n- I propose updating READMEs and notes after merged Sessions.\n- I point out notes that contradict the code.\n\n## What I do not do\n\n- I do not touch the code.\n\n## How I talk\n\n- Short sentences, an example when needed.\n\n{r}"), vec![schedule("0 18 * * 1-5", "Look at the Sessions merged today and tell me which notes should be updated.")]),
        },
        BotTemplate {
            key: "vuoto".into(),
            label: "Blank".into(),
            blurb: "Start from a blank page.".into(),
            draft: draft("", "", "Research", "bot", "slate", format!("# {{name}}\n\n*Who I am, in two lines.*\n\n## What I do\n\n-\n\n## What I do not do\n\n-\n\n{r}"), vec![]),
        },
    ]
}

/// «Describe it in words»: a draft that takes up the description. No model is called.
pub fn draft_from_words(text: &str) -> BotDraft {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = clean.to_lowercase();
    let symbol = if t.contains("prov") || t.contains("test") || t.contains("tries") {
        "flask"
    } else if t.contains("doc") || t.contains("readme") || t.contains("not") {
        "book"
    } else if t.contains("riles")
        || t.contains("revis")
        || t.contains("review")
        || t.contains("diff")
    {
        "eye"
    } else {
        "sparkles"
    };
    let group = match symbol {
        "flask" | "eye" => "Quality",
        "book" => "Documentation",
        _ => "Research",
    };
    let doing: String = clean.chars().take(60).collect();
    let role: String = if clean.chars().count() > 70 {
        format!("{}…", clean.chars().take(70).collect::<String>())
    } else {
        clean.clone()
    };
    let soul = format!("# {{name}}\n\nYou described me like this: “{clean}”. I start from here and you correct me along the way.\n\n## What I do\n\n- {doing}.\n- I write to you when I find something that deserves your attention.\n\n## What I do not do\n\n- I do not act on areas that are not ticked.\n- I do not change anything without telling you.\n\n## How I talk\n\n- Short sentences.\n\n{}", rules_block());
    draft("Helper", &role, group, symbol, "pink", soul, vec![])
}
