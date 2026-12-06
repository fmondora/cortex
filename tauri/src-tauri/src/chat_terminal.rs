//! T10a: chat e terminale sulla stessa sessione di Claude.
//!
//! Il coordinatore fra `ChatStore` e `TerminalStore`: «Continua nel terminale», «Torna alla chat»,
//! i tratti nel terminale, i turni catturati dagli hook, la chat che nasce da un terminale Claude
//! aperto da zero. Il registro dei proprietari (`claude_session::owner`) garantisce che una
//! sessione abbia un solo processo vivo: un turno di chat oppure un terminale.

use crate::chat::model::ChatWorkspace;
use crate::chat::store::{ChatStore, ProjectRef};
use crate::claude_session::compat::Compat;
use crate::claude_session::hooks;
use crate::claude_session::{OwnerRegistry, SessionOwner};
use crate::error::{CortexError, CortexResult};
use crate::terminal::model::{StopReason, TerminalProgram, TerminalRecord};
use crate::terminal::store::{OpenSpec, Sink, TerminalInfo, TerminalLifecycle, TerminalStore};
use std::path::PathBuf;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

pub const TURN_RUNNING: &str = "Turno in corso: aspetta che finisca o Ferma.";

pub struct ChatTerminals {
    chats: Arc<ChatStore>,
    terminals: Weak<TerminalStore>,
    owners: Arc<OwnerRegistry>,
    compat: Compat,
    data_dir: PathBuf,
}

impl ChatTerminals {
    /// Collega chat e terminali: stesso registro dei proprietari, ciclo di vita dei terminali.
    pub fn install(
        chats: Arc<ChatStore>,
        terminals: &Arc<TerminalStore>,
        owners: Arc<OwnerRegistry>,
    ) -> Arc<Self> {
        chats.set_owners(Arc::clone(&owners));
        terminals.set_owners(Arc::clone(&owners));
        let me = Arc::new(ChatTerminals {
            chats,
            terminals: Arc::downgrade(terminals),
            owners,
            compat: terminals.config().compat,
            data_dir: terminals.data_dir().to_path_buf(),
        });
        terminals.set_lifecycle(Arc::clone(&me) as Arc<dyn TerminalLifecycle>);
        me
    }

    fn terminals(&self) -> CortexResult<Arc<TerminalStore>> {
        self.terminals
            .upgrade()
            .ok_or_else(|| CortexError::NotAvailable("Terminali non disponibili.".into()))
    }

    pub fn compat(&self) -> Compat {
        self.compat
    }

    pub fn owner(&self, claude_session_id: &str) -> Option<SessionOwner> {
        self.owners.owner(claude_session_id)
    }

    /// Il terminale legato alla chat (vivo o fermo), il più recente.
    fn linked(&self, project_id: &str, chat_id: &str) -> CortexResult<Option<TerminalRecord>> {
        let list: Vec<TerminalRecord> = self
            .terminals()?
            .records(project_id)
            .into_iter()
            .filter(|r| {
                r.program == TerminalProgram::Claude
                    && r.chat_id
                        .as_deref()
                        .is_some_and(|c| c.eq_ignore_ascii_case(chat_id))
            })
            .collect();
        Ok(list
            .into_iter()
            .max_by(|a, b| a.created_at.cmp(&b.created_at)))
    }

    /// «Continua nel terminale»: terminale Claude legato alla chat, nella sua cartella, con la
    /// stessa sessione (`--resume` se iniziata, altrimenti `--session-id`), modalità e modello.
    /// Cartella occupata da un altro: `Conflict` (la UI chiede conferma; `force` = parti comunque).
    #[allow(clippy::too_many_arguments)]
    pub fn continue_in_terminal(
        &self,
        project: &ProjectRef,
        chat_id: &str,
        cols: u16,
        rows: u16,
        force: bool,
        sink: Sink,
    ) -> CortexResult<TerminalInfo> {
        let terminals = self.terminals()?;
        let c = self.chats.open(&project.id, chat_id)?;
        if self.chats.is_active(&c.id) {
            return Err(CortexError::SessionBusy(TURN_RUNNING.into()));
        }
        if c.workspace_lost {
            return Err(CortexError::Conflict(
                "Il worktree di questa chat non esiste più: passa alla cartella principale o scegli un altro worktree.".into(),
            ));
        }
        // Già aperta: si torna a quel terminale.
        if let Some(tid) = self.chats.live_terminal(&c.id) {
            if terminals.is_running(&tid) {
                return terminals.info(project, &tid);
            }
        }
        let (sid, started) = self.chats.ensure_session_id(&c.id)?;
        // Passo zero, punto 3: se `--resume` interattivo non riprendesse le sessioni nate con `-p`,
        // una chat già iniziata non si apre nel terminale (lo dice, invece di perdere il filo).
        if started && !self.compat.resume_from_print {
            return Err(CortexError::NotAvailable(
                "Questa versione di Claude Code non riprende nel terminale una chat già iniziata: continua qui, o apri una chat nuova nel terminale.".into(),
            ));
        }
        if let Some(o) = self.owners.owner(&sid) {
            return Err(CortexError::SessionBusy(match o.kind.as_str() {
                "chat" => TURN_RUNNING.into(),
                _ => format!("La sessione di Claude è già aperta in {}.", o.description()),
            }));
        }
        match self.linked(&project.id, &c.id)? {
            Some(r) if !terminals.is_running(&r.id) => {
                terminals.relink(&r.id, &c.id, &sid, started);
                terminals.reopen(project, &r.id, cols, rows, force, sink)
            }
            _ => terminals.open_spec(
                project,
                TerminalProgram::Claude,
                c.workspace.clone(),
                cols,
                rows,
                force,
                sink,
                OpenSpec {
                    title: Some(c.title.clone()),
                    chat_id: Some(c.id.clone()),
                    claude_session_id: Some(sid),
                    claude_session_used: started,
                    // Your click; the title already is the chat's (no «from chat» repetition).
                    started_by: None,
                },
            ),
        }
    }

    /// «Torna alla chat»: chiusura gentile del terminale legato, poi proprietario, lock e tratto
    /// liberi. Niente terminale vivo: non fa niente.
    pub fn return_to_chat(&self, chat_id: &str) -> CortexResult<()> {
        let terminals = self.terminals()?;
        let Some(tid) = self.chats.live_terminal(chat_id) else {
            return Ok(());
        };
        terminals.stop_and_wait(&tid);
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.chats.live_terminal(chat_id).is_some() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        if self.chats.live_terminal(chat_id).is_some() {
            return Err(CortexError::NotAvailable(
                "Il terminale non si è chiuso: riprova o chiudilo dal suo tab.".into(),
            ));
        }
        Ok(())
    }

    fn workspace_of(record: &TerminalRecord) -> ChatWorkspace {
        record.workspace.clone()
    }
}

impl TerminalLifecycle for ChatTerminals {
    fn claude_args(&self, record: &TerminalRecord) -> Vec<String> {
        let Some(cid) = &record.chat_id else {
            return vec![];
        };
        let mut args = vec![];
        if let Ok(c) = self.chats.open(&record.project_id, cid) {
            args.push("--permission-mode".to_string());
            args.push(c.mode.permission_mode().to_string());
        }
        if let Some(m) = self.chats.config().model.as_deref() {
            args.push("--model".to_string());
            args.push(m.to_string());
        }
        args
    }

    fn started(&self, record: &TerminalRecord) {
        let Some(cid) = &record.chat_id else {
            return;
        };
        if self.chats.open(&record.project_id, cid).is_err() {
            return;
        }
        let _ = self.chats.open_span(cid, &record.id);
        self.chats.set_live_terminal(cid, Some(&record.id));
    }

    fn exited(&self, record: &TerminalRecord, _reason: StopReason) {
        if let Some(cid) = &record.chat_id {
            let turns = match (&record.claude_session_id, self.compat.hooks) {
                (Some(sid), true) => {
                    let events = hooks::read_events(&hooks::turns_path(&self.data_dir, &record.id));
                    hooks::turn_messages(&events, sid)
                }
                _ => vec![],
            };
            let _ = self.chats.close_span(
                &record.project_id,
                cid,
                &record.id,
                turns,
                record.claude_session_used,
            );
            self.chats.set_live_terminal(cid, None);
        }
        hooks::remove_files(&self.data_dir, &record.id);
    }

    fn first_submit(&self, record: &TerminalRecord) {
        if record.chat_id.is_some() {
            return;
        }
        // I record vecchi (`ContinueLatest`, senza id) non si legano.
        let Some(sid) = &record.claude_session_id else {
            return;
        };
        let Ok(terminals) = self.terminals() else {
            return;
        };
        let Ok(chat) = self.chats.create_linked(
            &record.project_id,
            &record.title,
            Self::workspace_of(record),
            sid,
        ) else {
            return;
        };
        terminals.link_chat(&record.id, &chat.id);
        let _ = self.chats.open_span(&chat.id, &record.id);
        self.chats.set_live_terminal(&chat.id, Some(&record.id));
    }
}
