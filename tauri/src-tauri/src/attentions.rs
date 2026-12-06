//! Attenzioni unificate (spec bot §9, piano §5.7): un solo elenco persistente di ciò che aspetta
//! l'utente, in `<data>/attentions.json` (`{ "items": [...], "version": 1 }`, JSON come Swift).
//!
//! - **Una per sorgente**: `raise` con una sorgente (`{ type, id }`) che ne ha già una la aggiorna
//!   (se è risolta la riapre) invece di aggiungerne un'altra.
//! - Si risolvono con un'azione (`resolve`) o da sole quando la causa sparisce (`resolve_source`:
//!   terminale che riprende, chat riaperta, Sessione unita o scartata).
//! - Scadenze: le informative aperte dopo 24 ore, le risolte dopo 7 giorni.
//! - Sola lettura: l'elenco vive in memoria e non si scrive. File illeggibile → backup accanto (solo
//!   se scrivibile); di versione più recente → non caricato e **mai sovrascritto**.
//!
//! Sorgenti in T3: terminali, chat, Sessioni (collegate in `hub.rs`). Proposte dei bot, memorie in
//! attesa e cancelli delle pipeline hanno già il loro tipo (T5, T7).

use crate::chat::model::{iso_secs, new_id, Date};
use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use crate::json_io;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

pub const ATTENTIONS_FILE: &str = "attentions.json";
pub const ATTENTIONS_VERSION: i64 = 1;
/// Un'informativa aperta da più di tanto se ne va da sola.
pub const INFO_TTL_SECS: i64 = 24 * 3600;
/// Le risolte restano (per la deduplica e per la storia) al massimo tanto.
pub const RESOLVED_TTL_SECS: i64 = 7 * 24 * 3600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AttentionKind {
    TerminalBell,
    TerminalSilence,
    ChatFailed,
    ChatDenied,
    SessionReady,
    SessionFailed,
    BotProposal,
    MemoryPending,
    PipelineGate,
    /// T5: un giro di un bot è fallito (o non è partito: budget, piattaforma).
    BotFailed,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AttentionAction {
    Approve,
    Reject,
    Open,
    Ack,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceType {
    Terminal,
    Chat,
    Session,
    Bot,
    Memory,
    Pipeline,
    App,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AttentionSource {
    #[serde(rename = "type")]
    pub kind: SourceType,
    pub id: String,
}

impl AttentionSource {
    pub fn new(kind: SourceType, id: &str) -> Self {
        AttentionSource {
            kind,
            id: id.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attention {
    pub id: String,
    pub kind: AttentionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot_id: Option<String>,
    pub title: String,
    pub detail: String,
    pub urgent: bool,
    #[serde(with = "iso_secs")]
    pub created_at: Date,
    pub source: AttentionSource,
    pub actions: Vec<AttentionAction>,
    #[serde(
        default,
        with = "iso_secs::opt",
        skip_serializing_if = "Option::is_none"
    )]
    pub resolved_at: Option<Date>,
    /// T5: non disturba (bot con «quanto può disturbarti» = solo urgenti o riepilogo): va fra
    /// «Non disturbano» e non conta nel badge.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quiet: bool,
}

impl Attention {
    /// Un'Attenzione nuova, aperta, con «Apri» e «Ho visto».
    pub fn new(kind: AttentionKind, source: AttentionSource, title: &str, detail: &str) -> Self {
        Attention {
            id: new_id(),
            kind,
            project_id: None,
            bot_id: None,
            title: title.into(),
            detail: detail.into(),
            urgent: false,
            created_at: secs(chrono::Utc::now()),
            source,
            actions: vec![AttentionAction::Open, AttentionAction::Ack],
            resolved_at: None,
            quiet: false,
        }
    }

    pub fn quiet(mut self, quiet: bool) -> Self {
        self.quiet = quiet;
        self
    }

    pub fn project(mut self, id: &str) -> Self {
        self.project_id = Some(id.to_uppercase());
        self
    }

    pub fn bot(mut self, id: &str) -> Self {
        self.bot_id = Some(id.into());
        self
    }

    pub fn urgent(mut self, urgent: bool) -> Self {
        self.urgent = urgent;
        self
    }

    pub fn actions(mut self, actions: &[AttentionAction]) -> Self {
        self.actions = actions.to_vec();
        self
    }

    pub fn is_open(&self) -> bool {
        self.resolved_at.is_none()
    }

    /// Gli stessi contenuti (a parte id, date e stato).
    fn same_content(&self, o: &Attention) -> bool {
        self.kind == o.kind
            && self.project_id == o.project_id
            && self.bot_id == o.bot_id
            && self.title == o.title
            && self.detail == o.detail
            && self.urgent == o.urgent
            && self.actions == o.actions
            && self.quiet == o.quiet
    }
}

/// Date al secondo, come le scrive `.iso8601` (così la memoria coincide con il file).
fn secs(d: Date) -> Date {
    iso_secs::parse(&iso_secs::format(&d)).unwrap_or(d)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttentionsFile {
    pub items: Vec<Attention>,
    pub version: i64,
}

/// `list_attentions`: le aperte (urgenti prima, poi le più recenti) più l'avviso sul file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttentionsLoad {
    pub attentions: Vec<Attention>,
    pub warning: Option<String>,
}

pub type Clock = Arc<dyn Fn() -> Date + Send + Sync>;
pub type OnChanged = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct Inner {
    items: Vec<Attention>,
    /// `attentions.json` di una versione più recente: mai sovrascritto.
    newer_file: bool,
}

pub struct AttentionStore {
    file: PathBuf,
    gate: Arc<WriteGate>,
    inner: Mutex<Inner>,
    /// Una scrittura alla volta, con l'istantanea presa dentro: vince sempre la più recente.
    writer: Mutex<()>,
    warning: Mutex<Option<String>>,
    on_changed: Mutex<Option<OnChanged>>,
    clock: Clock,
}

impl AttentionStore {
    pub fn new(gate: Arc<WriteGate>) -> Arc<Self> {
        Self::with_clock(gate, Arc::new(|| secs(chrono::Utc::now())))
    }

    /// Con un orologio a scelta (i test delle scadenze).
    pub fn with_clock(gate: Arc<WriteGate>, clock: Clock) -> Arc<Self> {
        let store = AttentionStore {
            file: gate.path().join(ATTENTIONS_FILE),
            gate,
            inner: Mutex::new(Inner::default()),
            writer: Mutex::new(()),
            warning: Mutex::new(None),
            on_changed: Mutex::new(None),
            clock,
        };
        store.load();
        Arc::new(store)
    }

    pub fn set_on_changed(&self, f: OnChanged) {
        *self.on_changed.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn file(&self) -> &PathBuf {
        &self.file
    }

    pub fn warning(&self) -> Option<String> {
        self.warning.lock().ok().and_then(|w| w.clone())
    }

    fn set_warning(&self, w: String) {
        *self.warning.lock().unwrap_or_else(|e| e.into_inner()) = Some(w);
    }

    fn now(&self) -> Date {
        (self.clock)()
    }

    /* ---------- Persistenza ---------- */

    fn load(&self) {
        if !self.file.is_absolute() {
            return;
        }
        let bytes = match std::fs::read(&self.file) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(e) => {
                self.set_warning(format!("{ATTENTIONS_FILE} not readable: {e}"));
                return;
            }
        };
        let version = serde_json::from_slice::<serde_json::Value>(&bytes)
            .ok()
            .and_then(|v| v.get("version").and_then(|v| v.as_i64()));
        if version.is_some_and(|v| v > ATTENTIONS_VERSION) {
            self.set_warning(format!("{ATTENTIONS_FILE} is from a newer version of Cortex: the saved Attention items were not loaded and the file will not be touched."));
            self.inner().newer_file = true;
            return;
        }
        match serde_json::from_slice::<AttentionsFile>(&bytes) {
            Ok(f) => {
                let mut inner = self.inner();
                inner.items = f.items;
                let now = self.now();
                prune(&mut inner.items, now);
            }
            Err(err) => {
                if self.gate.check().is_ok() {
                    let w = match json_io::move_to_backup(&self.file) {
                        Ok(b) => format!(
                            "{ATTENTIONS_FILE} unreadable, moved to {}: {err}",
                            b.file_name().unwrap_or_default().to_string_lossy()
                        ),
                        Err(_) => {
                            format!("{ATTENTIONS_FILE} unreadable and cannot be moved: {err}")
                        }
                    };
                    self.set_warning(w);
                } else {
                    self.set_warning(format!(
                        "{ATTENTIONS_FILE} unreadable, left where it is: {err}"
                    ));
                }
            }
        }
    }

    pub fn stored_file(&self) -> AttentionsFile {
        AttentionsFile {
            items: self.inner().items.clone(),
            version: ATTENTIONS_VERSION,
        }
    }

    /// Scrive se si può (cartella scrivibile, file non più recente); altrimenti resta in memoria.
    fn persist(&self) {
        let _one = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        if self.inner().newer_file || self.gate.check().is_err() || !self.file.is_absolute() {
            return;
        }
        let snapshot = self.stored_file();
        let _ = json_io::write_json_atomic(&self.file, &snapshot);
    }

    fn changed(&self) {
        self.persist();
        let f = self.on_changed.lock().ok().and_then(|g| g.clone());
        if let Some(f) = f {
            f();
        }
    }

    /* ---------- Operazioni ---------- */

    /// Aggiunge un'Attenzione, una sola per sorgente: se la sorgente ne ha già una, la aggiorna (e
    /// se era risolta la riapre, con la data di adesso). Restituisce l'id dell'Attenzione.
    pub fn raise(&self, a: Attention) -> String {
        let now = self.now();
        let (id, changed) = {
            let mut inner = self.inner();
            let pruned = prune(&mut inner.items, now);
            match inner.items.iter_mut().find(|x| x.source == a.source) {
                Some(x) if x.is_open() && x.same_content(&a) => (x.id.clone(), pruned),
                Some(x) => {
                    let reopen = !x.is_open();
                    x.kind = a.kind;
                    x.project_id = a.project_id;
                    x.bot_id = a.bot_id;
                    x.title = a.title;
                    x.detail = a.detail;
                    x.urgent = a.urgent;
                    x.actions = a.actions;
                    x.quiet = a.quiet;
                    if reopen {
                        x.resolved_at = None;
                        x.created_at = now;
                    }
                    (x.id.clone(), true)
                }
                None => {
                    let mut a = a;
                    a.created_at = now;
                    a.resolved_at = None;
                    let id = a.id.clone();
                    inner.items.push(a);
                    (id, true)
                }
            }
        };
        if changed {
            self.changed();
        }
        id
    }

    /// Risolve con un'azione fra quelle dell'Attenzione («Ho visto» vale sempre). Già risolta: va
    /// bene così (due clic, due finestre).
    pub fn resolve(&self, id: &str, action: AttentionAction) -> CortexResult<Attention> {
        let now = self.now();
        let out = {
            let mut inner = self.inner();
            let a = inner
                .items
                .iter_mut()
                .find(|a| a.id.eq_ignore_ascii_case(id))
                .ok_or_else(|| CortexError::NotFound("Attention item not found.".into()))?;
            if !a.is_open() {
                return Ok(a.clone());
            }
            if action != AttentionAction::Ack && !a.actions.contains(&action) {
                return Err(CortexError::Conflict(
                    "This Attention item has no such action.".into(),
                ));
            }
            a.resolved_at = Some(now);
            a.clone()
        };
        self.changed();
        Ok(out)
    }

    /// La causa è sparita: risolve le Attenzioni aperte di questa sorgente. Vero se ne ha risolta
    /// qualcuna (se no, niente scritture né eventi: si chiama a ogni tasto nel terminale).
    pub fn resolve_source(&self, kind: SourceType, id: &str) -> bool {
        let now = self.now();
        let changed = {
            let mut inner = self.inner();
            let mut n = 0;
            for a in inner.items.iter_mut() {
                if a.is_open() && a.source.kind == kind && a.source.id.eq_ignore_ascii_case(id) {
                    a.resolved_at = Some(now);
                    n += 1;
                }
            }
            n > 0
        };
        if changed {
            self.changed();
        }
        changed
    }

    /// Un bot eliminato: le sue Attenzioni aperte si chiudono.
    pub fn resolve_bot(&self, bot_id: &str) -> bool {
        let now = self.now();
        let changed = {
            let mut inner = self.inner();
            let mut n = 0;
            for a in inner.items.iter_mut() {
                if a.is_open()
                    && a.bot_id
                        .as_deref()
                        .is_some_and(|b| b.eq_ignore_ascii_case(bot_id))
                {
                    a.resolved_at = Some(now);
                    n += 1;
                }
            }
            n > 0
        };
        if changed {
            self.changed();
        }
        changed
    }

    /// Un'Attenzione per id (anche risolta).
    pub fn get(&self, id: &str) -> Option<Attention> {
        self.inner()
            .items
            .iter()
            .find(|a| a.id.eq_ignore_ascii_case(id))
            .cloned()
    }

    /// Le aperte: prima le urgenti, poi le più recenti.
    pub fn list(&self) -> Vec<Attention> {
        let now = self.now();
        let (mut list, pruned) = {
            let mut inner = self.inner();
            let pruned = prune(&mut inner.items, now);
            let list: Vec<Attention> = inner
                .items
                .iter()
                .filter(|a| a.is_open())
                .cloned()
                .collect();
            (list, pruned)
        };
        if pruned {
            self.changed();
        }
        sort(&mut list);
        list
    }

    /// Tutte, anche le risolte (test, diagnosi).
    pub fn all(&self) -> Vec<Attention> {
        self.inner().items.clone()
    }

    pub fn load_view(&self) -> AttentionsLoad {
        AttentionsLoad {
            attentions: self.list(),
            warning: self.warning(),
        }
    }

    /// L'Attenzione aperta di una sorgente, se c'è.
    pub fn open_for(&self, kind: SourceType, id: &str) -> Option<Attention> {
        self.inner()
            .items
            .iter()
            .find(|a| a.is_open() && a.source.kind == kind && a.source.id.eq_ignore_ascii_case(id))
            .cloned()
    }
}

/// Urgenti prima, poi dalla più recente; a parità, per id (ordine stabile).
pub fn sort(list: &mut [Attention]) {
    list.sort_by(|a, b| {
        b.urgent
            .cmp(&a.urgent)
            .then(b.created_at.cmp(&a.created_at))
            .then(a.id.cmp(&b.id))
    });
}

/// Scadenze: via le informative aperte da più di 24 ore e le risolte da più di 7 giorni. Vero se
/// ha tolto qualcosa.
pub fn prune(items: &mut Vec<Attention>, now: Date) -> bool {
    let before = items.len();
    items.retain(|a| match a.resolved_at {
        Some(r) => (now - r).num_seconds() < RESOLVED_TTL_SECS,
        None if a.kind == AttentionKind::Info => (now - a.created_at).num_seconds() < INFO_TTL_SECS,
        None => true,
    });
    items.len() != before
}
