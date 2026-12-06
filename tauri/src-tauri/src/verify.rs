//! Verifica di una cartella dati (T8, passaggio ai dati veri): legge **tutti** i file e decodifica
//! quelli che Cortex conosce con gli stessi decoder dell'app, **senza scrivere, spostare o creare
//! nulla** (nemmeno i backup dei file rotti che l'app farebbe all'apertura). La usa
//! `scripts/passaggio-dati.sh` attraverso `cortex-tauri --verifica-dati <cartella>`.
//!
//! Esiti: `ok`; `legacy` (formato vecchio che l'app migra da sola, con backup, alla prima apertura in
//! scrittura: il file unico delle chat pre-v11); `warning` (link simbolico non seguito, file che si
//! legge ma con un'avvertenza); `newer` (scritto da una versione più recente: l'app non lo tocca);
//! `corrupt` (illeggibile: l'app lo metterebbe da parte); `unreadable` (non si apre). Gli ultimi tre
//! sono errori.

use crate::agents::store::{AgentsFile, AGENTS_VERSION};
use crate::attentions::{AttentionsFile, ATTENTIONS_VERSION};
use crate::bots::model::{BotConfig, BOT_VERSION};
use crate::chat::archive::{self, Decoded};
use crate::chat::permissions::{check_defaults, DefaultsCheck};
use crate::instance::LockInfo;
use crate::passaggio::{WriteMarker, MARKER_FILE};
use crate::sessions::model::SessionsFile;
use crate::sessions::SESSIONS_VERSION;
use crate::settings::AppSettings;
use crate::tasks::{Task, TASK_VERSION};
use crate::terminal::model::{TerminalSettings, TerminalsFile, TERMINALS_VERSION};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Ok,
    Legacy,
    Warning,
    Newer,
    Corrupt,
    Unreadable,
}

impl State {
    pub fn is_error(self) -> bool {
        matches!(self, State::Newer | State::Corrupt | State::Unreadable)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Relativo alla cartella dati.
    pub path: String,
    pub kind: String,
    pub state: State,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub projects: usize,
    pub chats: usize,
    pub legacy_chats: usize,
    pub terminals: usize,
    pub sessions: usize,
    pub bots: usize,
    pub themes: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub path: String,
    pub ok: bool,
    pub files: usize,
    pub errors: usize,
    pub warnings: usize,
    pub legacy: usize,
    pub counts: Counts,
    pub items: Vec<Item>,
}

/// Il campo `version` (intero) di un JSON, o l'errore di decodifica.
fn version_of(bytes: &[u8]) -> Result<i64, String> {
    let v: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    v.get("version")
        .and_then(|v| v.as_i64())
        .ok_or_else(|| "manca «version»".to_string())
}

fn is_backup(name: &str) -> bool {
    name.contains(".corrotto-")
        || name.contains(".corrupt-")
        || name.contains(".pre-v11-")
        || name.ends_with(".bak")
        || name.ends_with(".bak.json")
}

fn is_uuid_name(name: &str) -> Option<&str> {
    let stem = name.strip_suffix(".json")?;
    crate::projects::is_uuid(stem).then_some(stem)
}

/// Decodifica con controllo della versione: `max` è l'ultima che l'app conosce.
fn versioned<T: for<'de> Deserialize<'de>>(
    bytes: &[u8],
    max: i64,
    detail: impl FnOnce(T) -> (State, String),
) -> (State, String) {
    match version_of(bytes) {
        Err(e) => (State::Corrupt, e),
        Ok(v) if v > max => (
            State::Newer,
            format!("versione {v}: scritto da un Cortex più recente, l'app non lo tocca"),
        ),
        Ok(_) => match serde_json::from_slice::<T>(bytes) {
            Ok(t) => detail(t),
            Err(e) => (State::Corrupt, e.to_string()),
        },
    }
}

fn plain_json(bytes: &[u8]) -> (State, String) {
    match serde_json::from_slice::<serde_json::Value>(bytes) {
        Ok(_) => (State::Ok, "JSON leggibile".into()),
        Err(e) => (State::Corrupt, e.to_string()),
    }
}

fn chat_detail(
    d: Decoded<crate::chat::model::Conversation>,
    counts: &mut Counts,
) -> (State, String) {
    match d {
        Decoded::Ok(c) => {
            counts.chats += 1;
            (
                State::Ok,
                format!("chat «{}», {} messaggi", c.title, c.messages.len()),
            )
        }
        Decoded::Newer(v) => (State::Newer, format!("chat di versione {v}")),
        Decoded::Corrupt(e) => (State::Corrupt, e),
    }
}

/// L'`id` del bot in `<root>/bots/<cartella>/bot.json`, se si legge: le sue chat devono averlo come
/// progetto (l'app le carica così). Solo lettura.
fn bot_id(root: &Path, folder: &str) -> Option<String> {
    let bytes = std::fs::read(root.join("bots").join(folder).join("bot.json")).ok()?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    v.get("id")?.as_str().map(String::from)
}

/// Classifica e decodifica un file. `root` = cartella dati, `rel` = componenti del percorso relativo.
fn check(
    root: &Path,
    rel: &[String],
    bytes: &[u8],
    counts: &mut Counts,
) -> (String, State, String) {
    let name = rel.last().map(String::as_str).unwrap_or_default();
    let parts: Vec<&str> = rel.iter().map(String::as_str).collect();
    if is_backup(name) {
        return (
            "backup".into(),
            State::Ok,
            "copia di sicurezza lasciata da Cortex: letta, non decodificata".into(),
        );
    }
    let (kind, (state, detail)) = match parts.as_slice() {
        ["projects.json"] => (
            "projects",
            match crate::projects::decode(bytes) {
                Ok(f) => {
                    counts.projects += f.projects.len();
                    (State::Ok, format!("{} progetti", f.projects.len()))
                }
                Err(e) => (State::Corrupt, e),
            },
        ),
        ["sessions.json"] => (
            "sessions",
            versioned::<SessionsFile>(bytes, SESSIONS_VERSION, |f| {
                counts.sessions += f.sessions.len();
                (
                    State::Ok,
                    format!("{} Sessioni (versione {})", f.sessions.len(), f.version),
                )
            }),
        ),
        ["agents.json"] => (
            "agents",
            versioned::<AgentsFile>(bytes, AGENTS_VERSION, |f| {
                (State::Ok, format!("{} agenti", f.providers.len()))
            }),
        ),
        ["chat-permissions.json"] => (
            "chatPermissions",
            // Stesse regole di `PermissionDefaults::load`: struttura sbagliata = corrotto (l'app lo
            // metterebbe da parte), voci non valide o troppo larghe = scartate (permessi sicuri).
            match check_defaults(bytes) {
                DefaultsCheck::Ok { kept, dropped: 0 } => {
                    (State::Ok, format!("permessi di {kept} progetti"))
                }
                DefaultsCheck::Ok { kept, dropped } => (
                    State::Warning,
                    format!("{dropped} voci non valide: l'app le ignora e usa i permessi sicuri ({kept} tenute)"),
                ),
                DefaultsCheck::Newer(v) => (
                    State::Newer,
                    format!("versione {v}: scritto da un Cortex più recente, l'app non lo tocca"),
                ),
                DefaultsCheck::Corrupt(e) => (State::Corrupt, e),
            },
        ),
        ["terminal-settings.json"] => (
            "terminalSettings",
            match serde_json::from_slice::<serde_json::Value>(bytes) {
                Ok(v) if v.is_object() => match serde_json::from_value::<TerminalSettings>(v) {
                    Ok(s) => (State::Ok, format!("{} {}", s.font_name, s.font_size)),
                    Err(e) => (State::Corrupt, e.to_string()),
                },
                Ok(_) => (State::Corrupt, "non è un oggetto JSON".into()),
                Err(e) => (State::Corrupt, e.to_string()),
            },
        ),
        ["attentions.json"] => (
            "attentions",
            versioned::<AttentionsFile>(bytes, ATTENTIONS_VERSION, |f| {
                (State::Ok, format!("{} Attenzioni", f.items.len()))
            }),
        ),
        ["tauri-settings.json"] => (
            "tauriSettings",
            match serde_json::from_slice::<AppSettings>(bytes) {
                Ok(_) => (State::Ok, "impostazioni di Cortex Tauri".into()),
                Err(e) => (State::Corrupt, e.to_string()),
            },
        ),
        [".instance.lock"] => (
            "instanceLock",
            match serde_json::from_slice::<LockInfo>(bytes) {
                Ok(l) => (
                    State::Warning,
                    format!(
                        "lock di {} (pid {}): un'istanza è aperta o si è chiusa male",
                        l.app, l.pid
                    ),
                ),
                Err(e) => (State::Warning, format!("lock illeggibile: {e}")),
            },
        ),
        [m] if *m == MARKER_FILE => (
            "writeMarker",
            match serde_json::from_slice::<WriteMarker>(bytes) {
                Ok(m) => (
                    State::Ok,
                    format!(
                        "scrittura di Cortex Tauri {} (backup {})",
                        if m.enabled { "accesa" } else { "spenta" },
                        m.backup
                    ),
                ),
                Err(e) => (State::Corrupt, e.to_string()),
            },
        ),
        ["terminals", file] => match is_uuid_name(file) {
            Some(pid) => (
                "terminals",
                versioned::<TerminalsFile>(bytes, TERMINALS_VERSION, |f| {
                    if !f.project_id.eq_ignore_ascii_case(pid) {
                        return (State::Corrupt, "projectID diverso dal nome del file".into());
                    }
                    counts.terminals += f.terminals.len();
                    (State::Ok, format!("{} terminali", f.terminals.len()))
                }),
            ),
            None => ("other", (State::Ok, "letto".into())),
        },
        ["conversations", file] => match is_uuid_name(file) {
            Some(_) => (
                "legacyChats",
                match archive::decode_legacy(bytes) {
                    Decoded::Ok(list) => {
                        counts.legacy_chats += list.len();
                        (
                            State::Legacy,
                            format!(
                                "formato pre-v11 con {} chat: l'app lo migra alla prima apertura in scrittura (backup pre-v11 accanto)",
                                list.len()
                            ),
                        )
                    }
                    Decoded::Newer(v) => (State::Newer, format!("versione {v}")),
                    Decoded::Corrupt(e) => (State::Corrupt, e),
                },
            ),
            None => ("other", (State::Ok, "letto".into())),
        },
        ["conversations", pid, "index.json"] if crate::projects::is_uuid(pid) => (
            "chatIndex",
            match archive::decode_index(bytes) {
                Decoded::Ok(list) => (State::Ok, format!("indice di {} chat", list.len())),
                Decoded::Newer(v) => (State::Newer, format!("versione {v}")),
                Decoded::Corrupt(e) => (
                    State::Warning,
                    format!("indice illeggibile ({e}): l'app lo ricostruisce dai file delle chat"),
                ),
            },
        ),
        ["conversations", pid, file] if crate::projects::is_uuid(pid) => match is_uuid_name(file) {
            Some(cid) => (
                "chat",
                chat_detail(
                    archive::decode_chat(bytes, Some(&pid.to_uppercase()), &cid.to_uppercase()),
                    counts,
                ),
            ),
            None => ("other", (State::Ok, "letto".into())),
        },
        ["Themes", file] if file.ends_with(".json") => (
            "theme",
            match crate::themes::decode(bytes) {
                Ok(t) => {
                    counts.themes += 1;
                    (State::Ok, format!("tema «{}»", t.name))
                }
                Err(e) => (State::Corrupt, format!("{e:?}")),
            },
        ),
        ["bots", "impostazioni.json"] => ("botsSettings", plain_json(bytes)),
        ["bots", _, "bot.json"] => (
            "bot",
            versioned::<BotConfig>(bytes, BOT_VERSION, |b| match b.validate() {
                Ok(()) => {
                    counts.bots += 1;
                    (State::Ok, format!("bot «{}»", b.name))
                }
                Err(e) => (State::Corrupt, e.to_string()),
            }),
        ),
        ["bots", _, "chats", "index.json"] => (
            "chatIndex",
            match archive::decode_index(bytes) {
                Decoded::Ok(list) => (State::Ok, format!("indice di {} chat", list.len())),
                Decoded::Newer(v) => (State::Newer, format!("versione {v}")),
                Decoded::Corrupt(e) => (
                    State::Warning,
                    format!("indice illeggibile ({e}): l'app lo ricostruisce"),
                ),
            },
        ),
        ["bots", folder, "chats", file] => match is_uuid_name(file) {
            Some(cid) => (
                "chat",
                chat_detail(
                    archive::decode_chat(
                        bytes,
                        bot_id(root, folder).as_deref(),
                        &cid.to_uppercase(),
                    ),
                    counts,
                ),
            ),
            None => ("other", (State::Ok, "letto".into())),
        },
        ["tasks", file] if file.ends_with(".json") => (
            "task",
            versioned::<Task>(bytes, TASK_VERSION, |t| {
                (State::Ok, format!("compito «{}»", t.title))
            }),
        ),
        [.., file] if file.ends_with(".json") => ("json", plain_json(bytes)),
        ["logs", _] => ("log", (State::Ok, format!("{} byte", bytes.len()))),
        _ => ("other", (State::Ok, format!("{} byte", bytes.len()))),
    };
    (kind.to_string(), state, detail)
}

fn walk(root: &Path, dir: &Path, rel: &mut Vec<String>, out: &mut Vec<Item>, counts: &mut Counts) {
    let mut entries: Vec<_> = match std::fs::read_dir(dir) {
        Ok(it) => it.filter_map(Result::ok).collect(),
        Err(e) => {
            out.push(Item {
                path: rel.join("/"),
                kind: "dir".into(),
                state: State::Unreadable,
                detail: e.to_string(),
            });
            return;
        }
    };
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        rel.push(name);
        let path = e.path();
        let shown = rel.join("/");
        match std::fs::symlink_metadata(&path) {
            Ok(m) if m.file_type().is_symlink() => out.push(Item {
                path: shown,
                kind: "link".into(),
                state: State::Warning,
                detail: format!(
                    "link simbolico verso {}: non seguito",
                    std::fs::read_link(&path)
                        .map(|t| t.display().to_string())
                        .unwrap_or_default()
                ),
            }),
            Ok(m) if m.is_dir() => walk(root, &path, rel, out, counts),
            Ok(m) if m.is_file() => match std::fs::read(&path) {
                Ok(bytes) => {
                    counts.bytes += bytes.len() as u64;
                    let (kind, state, detail) = check(root, rel, &bytes, counts);
                    out.push(Item {
                        path: shown,
                        kind,
                        state,
                        detail,
                    });
                }
                Err(e) => out.push(Item {
                    path: shown,
                    kind: "file".into(),
                    state: State::Unreadable,
                    detail: e.to_string(),
                }),
            },
            Ok(_) => out.push(Item {
                path: shown,
                kind: "other".into(),
                state: State::Warning,
                detail: "né file né cartella: saltato".into(),
            }),
            Err(e) => out.push(Item {
                path: shown,
                kind: "file".into(),
                state: State::Unreadable,
                detail: e.to_string(),
            }),
        }
        rel.pop();
    }
}

/// Legge e decodifica tutto ciò che sta sotto `dir`. Solo letture.
pub fn verify_data_dir(dir: &Path) -> Report {
    let mut items = vec![];
    let mut counts = Counts::default();
    if dir.is_dir() {
        walk(dir, dir, &mut vec![], &mut items, &mut counts);
    } else {
        items.push(Item {
            path: String::new(),
            kind: "dir".into(),
            state: State::Unreadable,
            detail: "la cartella non esiste".into(),
        });
    }
    let errors = items.iter().filter(|i| i.state.is_error()).count();
    Report {
        path: dir.display().to_string(),
        ok: errors == 0,
        files: items.iter().filter(|i| i.kind != "dir").count(),
        errors,
        warnings: items.iter().filter(|i| i.state == State::Warning).count(),
        legacy: items.iter().filter(|i| i.state == State::Legacy).count(),
        counts,
        items,
    }
}

/// `cortex-tauri --verifica-dati <cartella>`: rapporto JSON su stdout. Uscita 0 senza errori, 1 con
/// errori, 2 se la cartella non c'è o manca l'argomento.
pub fn cli_main(args: &[String]) -> i32 {
    let Some(pos) = args.iter().position(|a| a == VERIFY_FLAG) else {
        return 2;
    };
    let Some(raw) = args.get(pos + 1) else {
        eprintln!("uso: cortex-tauri {VERIFY_FLAG} <cartella dati>");
        return 2;
    };
    let dir = PathBuf::from(raw);
    if !dir.is_dir() {
        eprintln!("cartella dati inesistente: {}", dir.display());
        return 2;
    }
    let report = verify_data_dir(&dir);
    match serde_json::to_string(&report) {
        Ok(s) => println!("{s}"),
        Err(e) => {
            eprintln!("rapporto non serializzabile: {e}");
            return 2;
        }
    }
    if report.ok {
        0
    } else {
        1
    }
}

pub const VERIFY_FLAG: &str = "--verifica-dati";
