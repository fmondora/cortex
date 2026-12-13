//! Chats on disk, one file per chat (port of `Cortex/Stores/ConversationArchive.swift`):
//!
//! ```text
//! conversations/<projectID>/<chatID>.json   {version, conversation}   (atomic write)
//! conversations/<projectID>/index.json      {version, projectID, chats: [ChatSummary]}
//! conversations/<projectID>.json            old format: migrated once, pre-v11 backup
//! ```
//!
//! An unreadable chat file is set aside (`<id>.corrotto-<stamp>.json`), one from a newer version as
//! `<id>.v<n>-<stamp>.bak.json`; the other chats stay usable. A missing or unreadable index is rebuilt
//! from the files. When read-only nothing is moved or written: what can be read is read, and it says
//! so.

use super::model::{decode_summaries, ChatMode, ChatSummary, Conversation};
use super::permissions::side_name;
use crate::error::{CortexError, CortexResult};
use crate::json_io;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const CHAT_VERSION: i64 = 1;
pub const INDEX_VERSION: i64 = 1;
pub const LEGACY_VERSION: i64 = 1;
pub const INDEX_NAME: &str = "index.json";

#[derive(Serialize, Deserialize)]
struct ChatFile {
    version: i64,
    conversation: Conversation,
}

#[derive(Serialize)]
struct IndexFileOut<'a> {
    version: i64,
    #[serde(rename = "projectID")]
    project_id: &'a str,
    chats: &'a [ChatSummary],
}

#[derive(Deserialize)]
struct IndexFileIn {
    #[allow(dead_code)]
    version: i64,
    #[serde(
        rename = "projectID",
        deserialize_with = "super::model::uuid_str::deserialize"
    )]
    #[allow(dead_code)]
    project_id: String,
    chats: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct LegacyFile {
    #[allow(dead_code)]
    version: i64,
    #[serde(
        rename = "projectID",
        deserialize_with = "super::model::uuid_str::deserialize"
    )]
    #[allow(dead_code)]
    project_id: String,
    conversations: Vec<Conversation>,
}

#[derive(Deserialize)]
struct VersionOnly {
    version: i64,
}

/// Outcome of decoding a file only (handover check, T8): nothing is moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decoded<T> {
    Ok(T),
    Newer(i64),
    Corrupt(String),
}

/// Decodes `index.json` like `load_index`, without touching anything.
pub fn decode_index(bytes: &[u8]) -> Decoded<Vec<ChatSummary>> {
    match serde_json::from_slice::<VersionOnly>(bytes) {
        Err(e) => return Decoded::Corrupt(e.to_string()),
        Ok(v) if v.version > INDEX_VERSION => return Decoded::Newer(v.version),
        Ok(_) => {}
    }
    match serde_json::from_slice::<IndexFileIn>(bytes) {
        Ok(f) => match decode_summaries(f.chats) {
            Ok(c) => Decoded::Ok(c),
            Err(e) => Decoded::Corrupt(e),
        },
        Err(e) => Decoded::Corrupt(e.to_string()),
    }
}

/// Decodes a chat file like `load_chat` (id and project must match the path), without touching
/// anything.
/// `project_id` `None` = not checked (chat of a bot whose `bot.json` cannot be read).
pub fn decode_chat(bytes: &[u8], project_id: Option<&str>, chat_id: &str) -> Decoded<Conversation> {
    match serde_json::from_slice::<VersionOnly>(bytes) {
        Err(e) => return Decoded::Corrupt(e.to_string()),
        Ok(v) if v.version > CHAT_VERSION => return Decoded::Newer(v.version),
        Ok(_) => {}
    }
    match serde_json::from_slice::<ChatFile>(bytes) {
        Ok(f)
            if f.conversation.id != chat_id
                || project_id.is_some_and(|p| f.conversation.project_id != p) =>
        {
            Decoded::Corrupt("chat or area id differs from the path".into())
        }
        Ok(f) => Decoded::Ok(f.conversation),
        Err(e) => Decoded::Corrupt(e.to_string()),
    }
}

/// Decodes the single pre-v11 file `conversations/<projectID>.json` like `migrate_if_needed` (which
/// will migrate it at the first writable opening), without touching anything: the chats it contains.
pub fn decode_legacy(bytes: &[u8]) -> Decoded<Vec<Conversation>> {
    match serde_json::from_slice::<VersionOnly>(bytes) {
        Err(e) => return Decoded::Corrupt(e.to_string()),
        Ok(v) if v.version > LEGACY_VERSION => return Decoded::Newer(v.version),
        Ok(_) => {}
    }
    match serde_json::from_slice::<LegacyFile>(bytes) {
        Ok(f) => Decoded::Ok(f.conversations),
        Err(e) => Decoded::Corrupt(e.to_string()),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadFailure {
    Missing,
    /// Set aside with this name (or left where it is when read-only: `None`).
    Corrupt(Option<String>),
    Newer {
        version: i64,
        backup: Option<String>,
    },
}

#[derive(Debug, Clone, Default)]
pub struct IndexLoad {
    pub chats: Vec<ChatSummary>,
    pub warnings: Vec<String>,
    pub rebuilt: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migration {
    pub written: usize,
    pub backup: Option<String>,
    pub warning: Option<String>,
}

/// Where an entity's chats are (T5: a bot keeps its own in `bots/<slug>/chats`).
pub type DirResolver = std::sync::Arc<dyn Fn(&str) -> Option<PathBuf> + Send + Sync>;

#[derive(Clone)]
pub struct Archive {
    /// `<data>/conversations`.
    pub root: PathBuf,
    /// With a resolver (bot chats) the resolver decides an entity's folder and there is no single file
    /// to migrate; `None` = the folder does not exist (no chats).
    dirs: Option<DirResolver>,
}

impl std::fmt::Debug for Archive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Archive")
            .field("root", &self.root)
            .field("custom_dirs", &self.dirs.is_some())
            .finish()
    }
}

fn stamp() -> i64 {
    chrono::Utc::now().timestamp()
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn corrupt_warning(backup: Option<&str>) -> String {
    match backup {
        Some(b) => {
            format!("A chat was not readable and was set aside in {b}: the others open normally.")
        }
        None => {
            "A chat is not readable (left where it is: read-only): the others open normally.".into()
        }
    }
}

pub fn newer_warning(backup: Option<&str>) -> String {
    match backup {
        Some(b) => {
            format!("A chat was written by a newer version of Cortex and was set aside in {b}.")
        }
        None => "A chat was written by a newer version of Cortex (left where it is).".into(),
    }
}

impl Archive {
    pub fn new(data_dir: &Path) -> Self {
        Archive {
            root: data_dir.join("conversations"),
            dirs: None,
        }
    }

    /// An archive whose folders are decided by `dirs` (bot chats). `root` is only a fallback for an
    /// unknown entity: there is nothing there.
    pub fn with_dirs(root: PathBuf, dirs: DirResolver) -> Self {
        Archive {
            root,
            dirs: Some(dirs),
        }
    }

    pub fn project_dir(&self, project_id: &str) -> PathBuf {
        if let Some(d) = &self.dirs {
            return d(project_id)
                .unwrap_or_else(|| self.root.join(".sconosciuto").join(project_id));
        }
        self.root.join(project_id)
    }

    pub fn chat_path(&self, project_id: &str, chat_id: &str) -> PathBuf {
        self.project_dir(project_id).join(format!("{chat_id}.json"))
    }

    pub fn index_path(&self, project_id: &str) -> PathBuf {
        self.project_dir(project_id).join(INDEX_NAME)
    }

    pub fn legacy_path(&self, project_id: &str) -> PathBuf {
        self.root.join(format!("{project_id}.json"))
    }

    fn move_aside(path: &Path, base: &str, suffix: &str, ext: &str) -> Option<String> {
        let dir = path.parent()?;
        let target = side_name(dir, &format!("{base}.{suffix}-{}", stamp()), ext);
        std::fs::rename(path, &target).ok()?;
        Some(name_of(&target))
    }

    /// Reads a chat. Unreadable = set aside (if `writable`), never overwritten.
    pub fn load_chat(
        &self,
        project_id: &str,
        chat_id: &str,
        writable: bool,
    ) -> Result<Conversation, LoadFailure> {
        let path = self.chat_path(project_id, chat_id);
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(LoadFailure::Missing),
            Err(_) => return Err(LoadFailure::Corrupt(None)),
        };
        let decoded = (|| {
            let version = serde_json::from_slice::<VersionOnly>(&bytes)
                .map_err(|_| Ok(()))?
                .version;
            if version > CHAT_VERSION {
                return Err(Err(version));
            }
            let mut c = serde_json::from_slice::<ChatFile>(&bytes)
                .map_err(|_| Ok(()))?
                .conversation;
            if c.id != chat_id || c.project_id != project_id {
                return Err(Ok(()));
            }
            c.fix_defaults();
            Ok(c)
        })();
        match decoded {
            Ok(c) => Ok(c),
            Err(Err(version)) => {
                let backup = writable
                    .then(|| Self::move_aside(&path, chat_id, &format!("v{version}"), "bak.json"))
                    .flatten();
                Err(LoadFailure::Newer { version, backup })
            }
            Err(Ok(())) => {
                let backup = writable
                    .then(|| Self::move_aside(&path, chat_id, "corrotto", "json"))
                    .flatten();
                Err(LoadFailure::Corrupt(backup))
            }
        }
    }

    pub fn write_chat(&self, c: &Conversation) -> CortexResult<()> {
        let dir = self.project_dir(&c.project_id);
        std::fs::create_dir_all(&dir)
            .map_err(|e| CortexError::io("chats folder not created", &e))?;
        json_io::write_json_atomic_unescaped(
            &self.chat_path(&c.project_id, &c.id),
            &ChatFile {
                version: CHAT_VERSION,
                conversation: c.clone(),
            },
        )
    }

    /// Ids of the chats that have a file (`<UUID>.json` in the project folder).
    pub fn chat_ids_on_disk(&self, project_id: &str) -> HashSet<String> {
        let Ok(entries) = std::fs::read_dir(self.project_dir(project_id)) else {
            return HashSet::new();
        };
        entries
            .filter_map(Result::ok)
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let stem = name.strip_suffix(".json")?;
                (name != INDEX_NAME && super::model::is_uuid(stem)).then(|| stem.to_uppercase())
            })
            .collect()
    }

    /// Reads the index and reconciles it with the files present. Missing or unreadable = rebuilt (and
    /// rewritten if `writable`).
    pub fn load_index(&self, project_id: &str, writable: bool) -> IndexLoad {
        let path = self.index_path(project_id);
        let mut warnings = vec![];
        let mut entries: Vec<ChatSummary> = vec![];
        let mut dirty = false;
        let exists = path.exists();
        if exists {
            let parsed = std::fs::read(&path).ok().and_then(|bytes| {
                let version = serde_json::from_slice::<VersionOnly>(&bytes).ok()?.version;
                Some((bytes, version))
            });
            match parsed {
                Some((_, version)) if version > INDEX_VERSION => {
                    let backup = writable
                        .then(|| {
                            Self::move_aside(&path, "index", &format!("v{version}"), "bak.json")
                        })
                        .flatten();
                    warnings.push(match backup {
                        Some(b) => format!("The chat index is from a newer version of Cortex: set aside in {b} and rebuilt from the chat files."),
                        None => "The chat index is from a newer version of Cortex: rebuilt in memory from the chat files.".into(),
                    });
                }
                Some((bytes, _)) => {
                    match serde_json::from_slice::<IndexFileIn>(&bytes)
                        .map_err(|e| e.to_string())
                        .and_then(|f| decode_summaries(f.chats))
                    {
                        Ok(chats) => entries = chats,
                        Err(_) => warnings.push(
                            "The chat index was not readable: rebuilt from the chat files.".into(),
                        ),
                    }
                }
                None => warnings
                    .push("The chat index was not readable: rebuilt from the chat files.".into()),
            }
            if entries.is_empty() {
                dirty = true;
            }
        } else {
            dirty = true;
        }

        let on_disk = self.chat_ids_on_disk(project_id);
        let mut seen = HashSet::new();
        let before = entries.len();
        entries.retain(|e| on_disk.contains(&e.id) && seen.insert(e.id.clone()));
        if entries.len() != before {
            dirty = true;
        }
        let mut missing: Vec<&String> = on_disk.iter().filter(|id| !seen.contains(*id)).collect();
        missing.sort();
        for id in missing {
            dirty = true;
            match self.load_chat(project_id, id, writable) {
                Ok(c) => entries.push(c.summary()),
                Err(LoadFailure::Corrupt(b)) => warnings.push(corrupt_warning(b.as_deref())),
                Err(LoadFailure::Newer { backup, .. }) => {
                    warnings.push(newer_warning(backup.as_deref()))
                }
                Err(LoadFailure::Missing) => {}
            }
        }
        if writable && dirty && !(entries.is_empty() && on_disk.is_empty() && !exists) {
            let _ = self.write_index(project_id, &entries);
        }
        IndexLoad {
            chats: entries,
            warnings,
            rebuilt: dirty,
        }
    }

    /// Indice ordinato per `(createdAt, id)` come Swift.
    pub fn write_index(&self, project_id: &str, chats: &[ChatSummary]) -> CortexResult<()> {
        std::fs::create_dir_all(self.project_dir(project_id))
            .map_err(|e| CortexError::io("chats folder not created", &e))?;
        let mut sorted = chats.to_vec();
        sorted.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
        json_io::write_json_atomic_unescaped(
            &self.index_path(project_id),
            &IndexFileOut {
                version: INDEX_VERSION,
                project_id,
                chats: &sorted,
            },
        )
    }

    /// Migrates `conversations/<projectID>.json`, if present. Order: backup (only once), the missing
    /// chat files, index, then deletion of the single file. Idempotent. Only if `writable`.
    pub fn migrate_if_needed(&self, project_id: &str, writable: bool) -> Option<Migration> {
        if self.dirs.is_some() {
            return None;
        }
        let legacy = self.legacy_path(project_id);
        if !legacy.exists() {
            return None;
        }
        if !writable {
            return Some(Migration {
                written: 0,
                backup: None,
                warning: Some("The chats of this area are in the previous format: they are migrated when Cortex can write.".into()),
            });
        }
        let bytes = std::fs::read(&legacy).ok();
        let version = bytes
            .as_ref()
            .and_then(|b| serde_json::from_slice::<VersionOnly>(b).ok())
            .map(|v| v.version);
        let stored = match (bytes.as_ref(), version) {
            (Some(_), Some(v)) if v > LEGACY_VERSION => {
                let backup = Self::move_aside(&legacy, project_id, &format!("v{v}"), "bak.json");
                return Some(Migration {
                    written: 0,
                    warning: Some(format!("The conversations were written by a newer version of Cortex: the file was set aside in {}.", backup.clone().unwrap_or_default())),
                    backup,
                });
            }
            (Some(b), Some(_)) => serde_json::from_slice::<LegacyFile>(b).ok(),
            _ => None,
        };
        let Some(stored) = stored else {
            let backup = Self::move_aside(&legacy, project_id, "corrotto", "json");
            return Some(Migration {
                written: 0,
                warning: Some(format!(
                    "The conversations file was not readable and was renamed to {}.",
                    backup.clone().unwrap_or_default()
                )),
                backup,
            });
        };
        let prefix = format!("{project_id}.pre-v11-");
        let existing = std::fs::read_dir(&self.root).ok().and_then(|it| {
            it.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .find(|n| n.starts_with(&prefix) && n.ends_with(".bak.json"))
        });
        let backup_name = match existing {
            Some(n) => n,
            None => {
                let target = side_name(
                    &self.root,
                    &format!("{project_id}.pre-v11-{}", stamp()),
                    "bak.json",
                );
                if let Err(e) = std::fs::copy(&legacy, &target) {
                    return Some(Migration {
                        written: 0,
                        backup: None,
                        warning: Some(format!(
                            "Chat migration postponed: the backup could not be written ({e})."
                        )),
                    });
                }
                name_of(&target)
            }
        };
        let mut written = 0;
        for mut c in stored.conversations {
            if c.project_id != project_id {
                continue;
            }
            c.fix_defaults();
            // T34: Swift never wrote Full; one in the single file was written by someone else (a Full
            // turn outside the sandbox, say): never migrated as Full.
            if c.mode == ChatMode::Full {
                c.mode = ChatMode::ReadOnly;
                c.mode_set_by = None;
            }
            if self.chat_path(project_id, &c.id).exists() {
                continue;
            }
            if let Err(e) = self.write_chat(&c) {
                return Some(Migration {
                    written,
                    backup: Some(backup_name),
                    warning: Some(format!("Chat migration interrupted ({e}): it will resume the next time the area opens.")),
                });
            }
            written += 1;
        }
        let _ = self.load_index(project_id, true);
        let _ = std::fs::remove_file(&legacy);
        Some(Migration {
            written,
            backup: Some(backup_name),
            warning: None,
        })
    }
}
