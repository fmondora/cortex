//! Il punto d'incontro fra le sorgenti (terminali, chat, Sessioni; poi bot e pipeline) e le due
//! viste globali: Attenzioni (`attentions.rs`) e «In esecuzione ora» (`running.rs`). Le sorgenti
//! chiamano le funzioni qui sotto e non sanno nulla dei file o degli eventi.
//!
//! Conosce anche ciò che è **a schermo** (`Focus`, dalla UI): un terminale che suona mentre lo
//! guardi, o una chat che fallisce mentre è aperta, non creano Attenzioni.

use crate::attentions::{
    Attention, AttentionAction, AttentionKind, AttentionSource, AttentionStore, SourceType,
};
use crate::gate::WriteGate;
use crate::running::{RunningItem, RunningKind, RunningRegistry, Starter, Stopper};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

/// Ciò che l'utente ha davanti, con la finestra in primo piano (`set_focus` dalla UI).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Focus {
    pub terminal_id: Option<String>,
    pub chat_id: Option<String>,
}

pub struct Hub {
    pub attentions: Arc<AttentionStore>,
    pub running: Arc<RunningRegistry>,
    focus: Mutex<Focus>,
}

impl Hub {
    pub fn new(gate: Arc<WriteGate>) -> Arc<Self> {
        Self::with(AttentionStore::new(gate), RunningRegistry::new())
    }

    pub fn with(attentions: Arc<AttentionStore>, running: Arc<RunningRegistry>) -> Arc<Self> {
        Arc::new(Hub {
            attentions,
            running,
            focus: Mutex::new(Focus::default()),
        })
    }

    pub fn focus(&self) -> Focus {
        self.focus.lock().map(|f| f.clone()).unwrap_or_default()
    }

    /// Nuovo fuoco: una chat che torna a schermo risolve le sue Attenzioni (il terminale lo fa da
    /// sé, con l'evento «mostrato» della sua attività).
    pub fn set_focus(&self, f: Focus) {
        if let Some(c) = &f.chat_id {
            self.attentions.resolve_source(SourceType::Chat, c);
        }
        *self.focus.lock().unwrap_or_else(|e| e.into_inner()) = f;
    }

    pub fn terminal_focused(&self, id: &str) -> bool {
        self.focus().terminal_id.as_deref() == Some(id)
    }

    pub fn chat_focused(&self, id: &str) -> bool {
        self.focus()
            .chat_id
            .is_some_and(|c| c.eq_ignore_ascii_case(id))
    }

    /* ---------- Terminali ---------- */

    /// Un agente nel terminale ti aspetta (campanella o 8 s di silenzio). Testi come Swift.
    pub fn terminal_waiting(
        &self,
        project_id: &str,
        terminal_id: &str,
        title: &str,
        program: &str,
        bell: bool,
    ) {
        let kind = if bell {
            AttentionKind::TerminalBell
        } else {
            AttentionKind::TerminalSilence
        };
        let detail = format!(
            "{program} nel terminale «{title}» è fermo: forse aspetta una tua risposta o una conferma."
        );
        self.attentions.raise(
            Attention::new(
                kind,
                AttentionSource::new(SourceType::Terminal, terminal_id),
                &format!("«{title}» ti aspetta"),
                &detail,
            )
            .project(project_id),
        );
    }

    /// T10a: Claude nel terminale aspetta un permesso (`Notification` / `permission_prompt`).
    pub fn terminal_permission(&self, project_id: &str, terminal_id: &str, title: &str) {
        self.attentions.raise(
            Attention::new(
                AttentionKind::TerminalBell,
                AttentionSource::new(SourceType::Terminal, terminal_id),
                &format!("«{title}» chiede un permesso"),
                &format!("Claude Code nel terminale «{title}» aspetta che tu consenta o rifiuti un'azione."),
            )
            .project(project_id)
            .urgent(true),
        );
    }

    /// T10a: il terminale va in pausa. Un'Attenzione aperta resta, col testo della pausa; se non ce
    /// n'era una, non se ne crea.
    pub fn terminal_paused(&self, project_id: &str, terminal_id: &str, title: &str) {
        let Some(open) = self.attentions.open_for(SourceType::Terminal, terminal_id) else {
            return;
        };
        self.attentions.raise(
            Attention::new(
                open.kind,
                AttentionSource::new(SourceType::Terminal, terminal_id),
                &format!("«{title}» in pausa"),
                "Messo in pausa mentre aspettava te · Riapri. Riaprendo, Claude riprende il contesto; una richiesta di permesso in sospeso può essersi persa.",
            )
            .project(project_id)
            .urgent(open.urgent),
        );
    }

    pub fn terminal_resumed(&self, terminal_id: &str) {
        self.attentions
            .resolve_source(SourceType::Terminal, terminal_id);
    }

    /* ---------- Chat ---------- */

    /// Un turno fallito in una chat che non hai davanti.
    pub fn chat_failed(&self, project_id: &str, chat_id: &str, title: &str, reason: &str) {
        if self.chat_focused(chat_id) {
            return;
        }
        self.attentions.raise(
            Attention::new(
                AttentionKind::ChatFailed,
                AttentionSource::new(SourceType::Chat, chat_id),
                &format!("La chat «{title}» si è fermata con un errore"),
                reason,
            )
            .project(project_id)
            .urgent(true),
        );
    }

    /// Un permesso rifiutato in una chat che non hai davanti: serve un Consenti o un Rimanda.
    pub fn chat_denied(&self, project_id: &str, chat_id: &str, title: &str, what: &str) {
        if self.chat_focused(chat_id) {
            return;
        }
        self.attentions.raise(
            Attention::new(
                AttentionKind::ChatDenied,
                AttentionSource::new(SourceType::Chat, chat_id),
                &format!("La chat «{title}» chiede un permesso"),
                &format!(
                    "Claude non ha potuto usare {what}: apri la chat per consentirlo o rimandare."
                ),
            )
            .project(project_id),
        );
    }

    pub fn chat_resumed(&self, chat_id: &str) {
        self.attentions.resolve_source(SourceType::Chat, chat_id);
    }

    /* ---------- Sessioni ---------- */

    pub fn session_ready(&self, project_id: &str, session_id: &str, title: &str, diff: &str) {
        let detail = if diff.trim().is_empty() {
            "L'agente ha finito: rivedi il diff, poi approva o scarta.".to_string()
        } else {
            format!("L'agente ha finito ({diff}): rivedi il diff, poi approva o scarta.")
        };
        self.attentions.raise(
            Attention::new(
                AttentionKind::SessionReady,
                AttentionSource::new(SourceType::Session, session_id),
                &format!("La Sessione «{title}» è pronta"),
                &detail,
            )
            .project(project_id)
            .actions(&[AttentionAction::Open]),
        );
    }

    pub fn session_failed(&self, project_id: &str, session_id: &str, title: &str, reason: &str) {
        let detail = if reason.trim().is_empty() {
            "L'agente è uscito con un errore: guarda il log.".to_string()
        } else {
            reason.to_string()
        };
        self.attentions.raise(
            Attention::new(
                AttentionKind::SessionFailed,
                AttentionSource::new(SourceType::Session, session_id),
                &format!("La Sessione «{title}» è fallita"),
                &detail,
            )
            .project(project_id)
            .urgent(true),
        );
    }

    pub fn session_closed(&self, session_id: &str) {
        self.attentions
            .resolve_source(SourceType::Session, session_id);
    }

    /* ---------- Bot (T5) ---------- */

    /// Un giro di un bot parte: una voce per bot (al massimo un turno attivo per bot).
    /// `name`/`step`: what the starter knows of itself (a schedule time, a pipeline node).
    pub fn bot_started(
        &self,
        bot_id: &str,
        title: &str,
        by: Starter,
        name: Option<String>,
        step: Option<String>,
        stopper: Stopper,
    ) {
        let mut item = RunningItem::new(RunningKind::Bot, bot_id, None, title, by)
            .with_name(name)
            .with_step(step);
        item.bot_id = Some(bot_id.to_string());
        self.running.start(item, stopper);
    }

    /// Un giro fallito o non partito. Sorgente `bot:<id>`: un'Attenzione sola per bot (deduplica).
    pub fn bot_failed(&self, bot_id: &str, what: &str, reason: &str) {
        self.attentions.raise(
            Attention::new(
                AttentionKind::BotFailed,
                AttentionSource::new(SourceType::Bot, &format!("{bot_id}:giro")),
                &format!("Un giro del bot si è fermato: {what}"),
                reason,
            )
            .bot(bot_id)
            .urgent(true),
        );
    }

    /* ---------- In esecuzione ---------- */

    pub fn started(
        &self,
        kind: RunningKind,
        source_id: &str,
        project_id: Option<&str>,
        title: &str,
        by: Starter,
        stopper: Stopper,
    ) {
        self.start_item(
            RunningItem::new(kind, source_id, project_id, title, by),
            stopper,
        );
    }

    /// T12: an item already built (with its workdir and the starter's name).
    pub fn start_item(&self, item: RunningItem, stopper: Stopper) {
        self.running.start(item, stopper);
    }

    pub fn ended(&self, kind: RunningKind, source_id: &str) {
        self.running
            .finish(&crate::running::running_id(kind, source_id));
    }
}
