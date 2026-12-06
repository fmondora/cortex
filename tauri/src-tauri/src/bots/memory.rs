//! MEMORY.md di un bot (piano §5.6): `cortex_remember` in due modalità.
//!
//! - **Propone e approvo io** (default): la voce resta in attesa in `memoria-in-attesa.json` e c'è
//!   **un'**Attenzione `memoryPending` per bot («vuole ricordare N cose», Approva tutte / Scarta
//!   tutte); voce per voce si decide nella pagina del bot.
//! - **Scrive da sola**: la voce va in coda a MEMORY.md con la data; resta fra le «recenti» con
//!   Annulla (che toglie esattamente quella riga).
//!
//! Oltre 20 KB Cortex propone una compattazione con un'Attenzione e non tronca mai da solo.

use super::model::{BotConfig, Disturb, MemoryMode, MEMORY_FILE};
use super::store::BotStore;
use crate::attentions::{Attention, AttentionAction, AttentionKind, AttentionSource, SourceType};
use crate::chat::model::{iso_secs, new_id, Date};
use crate::error::{CortexError, CortexResult};
use crate::hub::Hub;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const PENDING_FILE: &str = "memoria-in-attesa.json";
pub const COMPACT_LIMIT: u64 = 20 * 1024;
/// Recenti con Annulla, al massimo.
const RECENT_AUTO: usize = 20;
const MAX_ENTRY: usize = 2_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryEntry {
    pub id: String,
    pub text: String,
    #[serde(with = "iso_secs")]
    pub created_at: Date,
    /// La riga scritta in MEMORY.md (solo per quelle già scritte: serve ad Annulla).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryFile {
    pub pending: Vec<MemoryEntry>,
    pub recent: Vec<MemoryEntry>,
    pub version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "status")]
pub enum RememberOutcome {
    /// In attesa della tua approvazione.
    Pending { id: String },
    /// Scritta in MEMORY.md (con Annulla).
    Written { id: String },
    /// Già in memoria o già in attesa: niente di nuovo.
    Duplicate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryView {
    pub text: String,
    pub bytes: u64,
    pub pending: Vec<MemoryEntry>,
    pub recent: Vec<MemoryEntry>,
    pub too_big: bool,
}

pub fn load(dir: &Path) -> MemoryFile {
    std::fs::read(dir.join(PENDING_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(MemoryFile {
            version: 1,
            ..Default::default()
        })
}

fn save(store: &BotStore, dir: &Path, f: &MemoryFile) -> CortexResult<()> {
    let mut f = f.clone();
    f.version = 1;
    store.write_text(
        &dir.join(PENDING_FILE),
        &String::from_utf8_lossy(&crate::json_io::to_swift_json_unescaped(&f)?),
    )
}

pub fn view(dir: &Path) -> MemoryView {
    let text = std::fs::read_to_string(dir.join(MEMORY_FILE)).unwrap_or_default();
    let f = load(dir);
    let bytes = text.len() as u64;
    MemoryView {
        text,
        bytes,
        pending: f.pending,
        recent: f.recent,
        too_big: bytes > COMPACT_LIMIT,
    }
}

fn clean(text: &str) -> CortexResult<String> {
    let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        return Err(CortexError::InvalidData("Niente da ricordare.".into()));
    }
    Ok(t.chars().take(MAX_ENTRY).collect())
}

fn line_for(entry: &MemoryEntry) -> String {
    let day = entry
        .created_at
        .with_timezone(&chrono::Local)
        .format("%Y-%m-%d");
    format!("- {day} · {}", entry.text)
}

/// Accoda una riga a MEMORY.md (con un a capo prima, se serve).
fn append_line(store: &BotStore, dir: &Path, line: &str) -> CortexResult<()> {
    let path = dir.join(MEMORY_FILE);
    let mut text = std::fs::read_to_string(&path).unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(line);
    text.push('\n');
    store.write_text(&path, &text)
}

/// `cortex_remember`: secondo la modalità del bot.
pub fn remember(
    store: &BotStore,
    hub: &Hub,
    bot: &BotConfig,
    text: &str,
) -> CortexResult<RememberOutcome> {
    let dir = store.dir(&bot.id)?;
    let text = clean(text)?;
    let _one = store.files_lock();
    let mut f = load(&dir);
    let memory = std::fs::read_to_string(dir.join(MEMORY_FILE)).unwrap_or_default();
    if f.pending.iter().any(|e| e.text == text)
        || memory.lines().any(|l| l.ends_with(&format!("· {text}")))
    {
        return Ok(RememberOutcome::Duplicate);
    }
    let mut entry = MemoryEntry {
        id: new_id(),
        text,
        created_at: super::store::secs_now(),
        line: None,
    };
    let id = entry.id.clone();
    let out = match bot.memory_mode {
        MemoryMode::Propose => {
            f.pending.push(entry);
            save(store, &dir, &f)?;
            raise_pending(hub, bot, f.pending.len());
            RememberOutcome::Pending { id }
        }
        MemoryMode::Auto => {
            let line = line_for(&entry);
            append_line(store, &dir, &line)?;
            entry.line = Some(line);
            f.recent.insert(0, entry);
            f.recent.truncate(RECENT_AUTO);
            save(store, &dir, &f)?;
            RememberOutcome::Written { id }
        }
    };
    check_size(store, hub, bot)?;
    Ok(out)
}

fn quiet(bot: &BotConfig) -> bool {
    bot.disturb != Disturb::All
}

/// L'Attenzione unica «vuole ricordare N cose» (o nessuna se non resta niente in attesa).
pub fn raise_pending(hub: &Hub, bot: &BotConfig, n: usize) {
    if n == 0 {
        hub.attentions.resolve_source(SourceType::Memory, &bot.id);
        return;
    }
    let title = if n == 1 {
        format!("«{}» vuole ricordare una cosa", bot.name)
    } else {
        format!("«{}» vuole ricordare {n} cose", bot.name)
    };
    hub.attentions.raise(
        Attention::new(
            AttentionKind::MemoryPending,
            AttentionSource::new(SourceType::Memory, &bot.id),
            &title,
            "Approva per aggiungerle a MEMORY.md, Scarta per lasciarle perdere; una per una nella pagina del bot.",
        )
        .bot(&bot.id)
        .quiet(quiet(bot))
        .actions(&[AttentionAction::Approve, AttentionAction::Reject, AttentionAction::Open]),
    );
}

/// Oltre 20 KB: un'Attenzione che propone di compattare (mai troncare da soli).
pub fn check_size(store: &BotStore, hub: &Hub, bot: &BotConfig) -> CortexResult<()> {
    let dir = store.dir(&bot.id)?;
    let bytes = std::fs::metadata(dir.join(MEMORY_FILE))
        .map(|m| m.len())
        .unwrap_or(0);
    let source = format!("{}:compatta", bot.id);
    if bytes > COMPACT_LIMIT {
        hub.attentions.raise(
            Attention::new(
                AttentionKind::Info,
                AttentionSource::new(SourceType::Memory, &source),
                &format!("La memoria di «{}» supera 20 KB", bot.name),
                "Aprila e accorciala tenendo l'essenziale: Cortex non la taglia mai da solo.",
            )
            .bot(&bot.id)
            .actions(&[AttentionAction::Open, AttentionAction::Ack]),
        );
    } else {
        hub.attentions.resolve_source(SourceType::Memory, &source);
    }
    Ok(())
}

/// Approva le voci in attesa (`None` = tutte): finiscono in MEMORY.md.
pub fn approve(
    store: &BotStore,
    hub: &Hub,
    bot: &BotConfig,
    id: Option<&str>,
) -> CortexResult<usize> {
    let dir = store.dir(&bot.id)?;
    let _one = store.files_lock();
    let mut f = load(&dir);
    let (take, keep): (Vec<_>, Vec<_>) = f
        .pending
        .drain(..)
        .partition(|e| id.is_none_or(|i| e.id.eq_ignore_ascii_case(i)));
    f.pending = keep;
    if take.is_empty() {
        return Err(CortexError::NotFound("Voce di memoria non trovata.".into()));
    }
    for e in &take {
        append_line(store, &dir, &line_for(e))?;
    }
    save(store, &dir, &f)?;
    raise_pending(hub, bot, f.pending.len());
    check_size(store, hub, bot)?;
    Ok(take.len())
}

/// Scarta le voci in attesa (`None` = tutte).
pub fn reject(
    store: &BotStore,
    hub: &Hub,
    bot: &BotConfig,
    id: Option<&str>,
) -> CortexResult<usize> {
    let dir = store.dir(&bot.id)?;
    let _one = store.files_lock();
    let mut f = load(&dir);
    let before = f.pending.len();
    f.pending
        .retain(|e| !id.is_none_or(|i| e.id.eq_ignore_ascii_case(i)));
    let n = before - f.pending.len();
    if n == 0 {
        return Err(CortexError::NotFound("Voce di memoria non trovata.".into()));
    }
    save(store, &dir, &f)?;
    raise_pending(hub, bot, f.pending.len());
    Ok(n)
}

/// «Annulla» di una voce scritta da sola: toglie da MEMORY.md esattamente quella riga (l'ultima
/// uguale, se ce ne fossero due).
pub fn undo(store: &BotStore, bot: &BotConfig, id: &str) -> CortexResult<()> {
    let dir = store.dir(&bot.id)?;
    let _one = store.files_lock();
    let mut f = load(&dir);
    let pos = f
        .recent
        .iter()
        .position(|e| e.id.eq_ignore_ascii_case(id))
        .ok_or_else(|| CortexError::NotFound("Voce di memoria non trovata.".into()))?;
    let entry = f.recent.remove(pos);
    if let Some(line) = &entry.line {
        let path = dir.join(MEMORY_FILE);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let mut lines: Vec<&str> = text.split('\n').collect();
        if let Some(i) = lines.iter().rposition(|l| l == line) {
            lines.remove(i);
            store.write_text(&path, &lines.join("\n"))?;
        }
    }
    save(store, &dir, &f)
}

/// MEMORY.md corretta a mano dall'utente.
pub fn write(store: &BotStore, hub: &Hub, bot: &BotConfig, text: &str) -> CortexResult<()> {
    let dir = store.dir(&bot.id)?;
    {
        let _one = store.files_lock();
        store.write_text(&dir.join(MEMORY_FILE), text)?;
    }
    check_size(store, hub, bot)
}
