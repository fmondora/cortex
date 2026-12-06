//! Le chat su disco, un file per chat (porta di `Cortex/Stores/ConversationArchive.swift`):
//!
//! ```text
//! conversations/<projectID>/<chatID>.json   {version, conversation}   (scrittura atomica)
//! conversations/<projectID>/index.json      {version, projectID, chats: [ChatSummary]}
//! conversations/<projectID>.json            formato vecchio: migrazione una volta, backup pre-v11
//! ```
//!
//! Un file di chat illeggibile si mette da parte (`<id>.corrotto-<stamp>.json`), uno di versione più
//! recente in `<id>.v<n>-<stamp>.bak.json`; le altre chat restano utilizzabili. Un indice mancante o
//! illeggibile si ricostruisce dai file. In sola lettura nulla si sposta né si scrive: si legge
//! quello che si può e lo si dice.

use super::model::{decode_summaries, ChatSummary, Conversation};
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

/// Esito della sola decodifica di un file (verifica del passaggio, T8): niente si sposta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decoded<T> {
    Ok(T),
    Newer(i64),
    Corrupt(String),
}

/// Decodifica `index.json` come `load_index`, senza toccare nulla.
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

/// Decodifica un file di chat come `load_chat` (id e progetto devono coincidere con il percorso),
/// senza toccare nulla.
/// `project_id` `None` = non controllato (chat di un bot il cui `bot.json` non si legge).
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
            Decoded::Corrupt("id della chat o del progetto diverso dal percorso".into())
        }
        Ok(f) => Decoded::Ok(f.conversation),
        Err(e) => Decoded::Corrupt(e.to_string()),
    }
}

/// Decodifica il file unico pre-v11 `conversations/<projectID>.json` come `migrate_if_needed`
/// (che lo migrerà alla prima apertura in scrittura), senza toccare nulla: le chat che contiene.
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
    /// Messo da parte con questo nome (o lasciato dov'è in sola lettura: `None`).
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

/// Dove stanno le chat di un'entità (T5: un bot tiene le sue in `bots/<slug>/chats`).
pub type DirResolver = std::sync::Arc<dyn Fn(&str) -> Option<PathBuf> + Send + Sync>;

#[derive(Clone)]
pub struct Archive {
    /// `<data>/conversations`.
    pub root: PathBuf,
    /// Con un risolutore (chat dei bot) la cartella di un'entità la decide lui e non c'è il file
    /// unico da migrare; `None` = la cartella non esiste (nessuna chat).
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
        Some(b) => format!("Una chat non era leggibile ed è stata messa da parte in {b}: le altre si aprono normalmente."),
        None => "Una chat non è leggibile (lasciata dov'è: sola lettura): le altre si aprono normalmente.".into(),
    }
}

pub fn newer_warning(backup: Option<&str>) -> String {
    match backup {
        Some(b) => format!("Una chat è stata scritta da una versione più recente di Cortex ed è stata messa da parte in {b}."),
        None => "Una chat è stata scritta da una versione più recente di Cortex (lasciata dov'è).".into(),
    }
}

impl Archive {
    pub fn new(data_dir: &Path) -> Self {
        Archive {
            root: data_dir.join("conversations"),
            dirs: None,
        }
    }

    /// Un archivio le cui cartelle sono decise da `dirs` (chat dei bot). `root` serve solo come
    /// ripiego per un'entità sconosciuta: lì non c'è niente.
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

    /// Legge una chat. Illeggibile = messa da parte (se `writable`), mai sovrascritta.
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
            .map_err(|e| CortexError::io("cartella delle chat non creata", &e))?;
        json_io::write_json_atomic_unescaped(
            &self.chat_path(&c.project_id, &c.id),
            &ChatFile {
                version: CHAT_VERSION,
                conversation: c.clone(),
            },
        )
    }

    /// Id delle chat che hanno un file (`<UUID>.json` nella cartella del progetto).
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

    /// Legge l'indice e lo riconcilia con i file presenti. Mancante o illeggibile = ricostruito
    /// (e riscritto se `writable`).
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
                        Some(b) => format!("L'indice delle chat è di una versione più recente di Cortex: messo da parte in {b} e ricostruito dai file delle chat."),
                        None => "L'indice delle chat è di una versione più recente di Cortex: ricostruito in memoria dai file delle chat.".into(),
                    });
                }
                Some((bytes, _)) => {
                    match serde_json::from_slice::<IndexFileIn>(&bytes)
                        .map_err(|e| e.to_string())
                        .and_then(|f| decode_summaries(f.chats))
                    {
                        Ok(chats) => entries = chats,
                        Err(_) => warnings.push(
                            "L'indice delle chat non era leggibile: ricostruito dai file delle chat."
                                .into(),
                        ),
                    }
                }
                None => warnings.push(
                    "L'indice delle chat non era leggibile: ricostruito dai file delle chat."
                        .into(),
                ),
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
            .map_err(|e| CortexError::io("cartella delle chat non creata", &e))?;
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

    /// Migra `conversations/<projectID>.json`, se c'è. Ordine: backup (una volta sola), file delle
    /// chat che mancano, indice, poi cancellazione del file unico. Idempotente. Solo se `writable`.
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
                warning: Some("Le chat di questo progetto sono nel formato precedente: si migrano quando Cortex può scrivere.".into()),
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
                    warning: Some(format!("Le conversazioni sono state scritte da una versione più recente di Cortex: il file è stato messo da parte in {}.", backup.clone().unwrap_or_default())),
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
                    "Il file delle conversazioni non era leggibile ed è stato rinominato in {}.",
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
                        warning: Some(format!("Migrazione delle chat rimandata: impossibile scrivere il backup ({e}).")),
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
            if self.chat_path(project_id, &c.id).exists() {
                continue;
            }
            if let Err(e) = self.write_chat(&c) {
                return Some(Migration {
                    written,
                    backup: Some(backup_name),
                    warning: Some(format!("Migrazione delle chat interrotta ({e}): riprenderà alla prossima apertura del progetto.")),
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
