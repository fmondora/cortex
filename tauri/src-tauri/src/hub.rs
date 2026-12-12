//! The meeting point between the sources (terminals, chats, Sessions; later bots and pipelines) and the
//! two global views: Attention (`attentions.rs`) and «Running now» (`running.rs`). The sources call the
//! functions below and know nothing about files or events.
//!
//! It also knows what is **on screen** (`Focus`, from the UI): a terminal that rings while you look at
//! it, or a chat that fails while open, creates no Attention.

use crate::attentions::{
    Attention, AttentionAction, AttentionKind, AttentionSource, AttentionStore, SourceType,
};
use crate::gate::WriteGate;
use crate::running::{RunningItem, RunningKind, RunningRegistry, Starter, Stopper};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

/// What the user has in front of them, with the window in front (`set_focus` from the UI).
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

    /// New focus: a chat coming back on screen resolves its Attention (the terminal does it by itself,
    /// with the «shown» event of its activity).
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

    /* ---------- Terminals ---------- */

    /// An agent in the terminal is waiting for you (bell or 8 s of silence). Texts like Swift.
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
            "{program} in the terminal “{title}” is idle: it may be waiting for your answer or a confirmation."
        );
        self.attentions.raise(
            Attention::new(
                kind,
                AttentionSource::new(SourceType::Terminal, terminal_id),
                &format!("“{title}” is waiting for you"),
                &detail,
            )
            .project(project_id),
        );
    }

    /// T10a: Claude in the terminal waits for a permission (`Notification` / `permission_prompt`).
    pub fn terminal_permission(&self, project_id: &str, terminal_id: &str, title: &str) {
        self.attentions.raise(
            Attention::new(
                AttentionKind::TerminalBell,
                AttentionSource::new(SourceType::Terminal, terminal_id),
                &format!("“{title}” asks for a permission"),
                &format!("Claude Code in the terminal “{title}” is waiting for you to allow or deny an action."),
            )
            .project(project_id)
            .urgent(true),
        );
    }

    /// T10a: the terminal is paused. An open Attention stays, with the pause text; if there was none,
    /// none is created.
    pub fn terminal_paused(&self, project_id: &str, terminal_id: &str, title: &str) {
        let Some(open) = self.attentions.open_for(SourceType::Terminal, terminal_id) else {
            return;
        };
        self.attentions.raise(
            Attention::new(
                open.kind,
                AttentionSource::new(SourceType::Terminal, terminal_id),
                &format!("“{title}” paused"),
                "Paused while it was waiting for you · Reopen. On reopening, Claude picks up the context; a pending permission request may have been lost.",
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

    /// A failed turn in a chat you are not looking at.
    pub fn chat_failed(&self, project_id: &str, chat_id: &str, title: &str, reason: &str) {
        if self.chat_focused(chat_id) {
            return;
        }
        self.attentions.raise(
            Attention::new(
                AttentionKind::ChatFailed,
                AttentionSource::new(SourceType::Chat, chat_id),
                &format!("The chat “{title}” stopped with an error"),
                reason,
            )
            .project(project_id)
            .urgent(true),
        );
    }

    /// A permission denied in a chat you are not looking at: it needs an Allow or a Not now.
    pub fn chat_denied(&self, project_id: &str, chat_id: &str, title: &str, what: &str) {
        if self.chat_focused(chat_id) {
            return;
        }
        self.attentions.raise(
            Attention::new(
                AttentionKind::ChatDenied,
                AttentionSource::new(SourceType::Chat, chat_id),
                &format!("The chat “{title}” asks for a permission"),
                &format!("Claude could not use {what}: open the chat to allow it or put it off."),
            )
            .project(project_id),
        );
    }

    pub fn chat_resumed(&self, chat_id: &str) {
        self.attentions.resolve_source(SourceType::Chat, chat_id);
    }

    /* ---------- Sessions ---------- */

    pub fn session_ready(&self, project_id: &str, session_id: &str, title: &str, diff: &str) {
        let detail = if diff.trim().is_empty() {
            "The agent is done: review the diff, then approve or discard.".to_string()
        } else {
            format!("The agent is done ({diff}): review the diff, then approve or discard.")
        };
        self.attentions.raise(
            Attention::new(
                AttentionKind::SessionReady,
                AttentionSource::new(SourceType::Session, session_id),
                &format!("The Session “{title}” is ready"),
                &detail,
            )
            .project(project_id)
            .actions(&[AttentionAction::Open]),
        );
    }

    pub fn session_failed(&self, project_id: &str, session_id: &str, title: &str, reason: &str) {
        let detail = if reason.trim().is_empty() {
            "The agent exited with an error: see the log.".to_string()
        } else {
            reason.to_string()
        };
        self.attentions.raise(
            Attention::new(
                AttentionKind::SessionFailed,
                AttentionSource::new(SourceType::Session, session_id),
                &format!("The Session “{title}” failed"),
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

    /// A bot run starts: one entry per bot (at most one active turn per bot).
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

    /// A run that failed or did not start. Source `bot:<id>`: a single Attention per bot (deduplicated).
    pub fn bot_failed(&self, bot_id: &str, what: &str, reason: &str) {
        self.attentions.raise(
            Attention::new(
                AttentionKind::BotFailed,
                AttentionSource::new(SourceType::Bot, &format!("{bot_id}:giro")),
                &format!("A bot run stopped: {what}"),
                reason,
            )
            .bot(bot_id)
            .urgent(true),
        );
    }

    /// T31b: the watchdog stopped a bot's turn (no output for `minutes`): one Attention naming the
    /// bot and its engine. Same source as a failed run, so the next good run resolves it.
    pub fn bot_no_output(&self, bot_id: &str, bot_name: &str, engine: &str, minutes: u32) {
        self.attentions.raise(
            Attention::new(
                AttentionKind::BotFailed,
                AttentionSource::new(SourceType::Bot, &format!("{bot_id}:giro")),
                &format!("No output for {minutes} min: turn stopped"),
                &format!("“{bot_name}” ({engine}) wrote nothing and called no Cortex tool for {minutes} min, so Cortex stopped the turn. Change the limit in the bot's settings (0 = never)."),
            )
            .bot(bot_id),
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
