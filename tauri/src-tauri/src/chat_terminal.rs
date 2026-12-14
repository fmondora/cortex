//! T10a: chat and terminal on the same Claude session.
//!
//! The coordinator between `ChatStore` and `TerminalStore`: «Continue in terminal», «Back to chat»,
//! the stretches in the terminal, the turns captured by the hooks, the chat born from a Claude
//! terminal opened from scratch. The owner registry (`claude_session::owner`) guarantees that a
//! session has only one live process: a chat turn or a terminal.

use crate::chat::model::{ChatMode, ChatWorkspace};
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

pub const TURN_RUNNING: &str = "A turn is running: wait for it to finish or Stop it.";
/// The same words as `ChatStore::set_mode`: the UI shows the main-folder confirmation on them.
pub const MAIN_FOLDER_WRITE: &str = "Writing in the main area folder needs a confirmation.";

pub struct ChatTerminals {
    chats: Arc<ChatStore>,
    terminals: Weak<TerminalStore>,
    owners: Arc<OwnerRegistry>,
    compat: Compat,
    data_dir: PathBuf,
}

impl ChatTerminals {
    /// Links chats and terminals: same owner registry, terminal life cycle.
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
            .ok_or_else(|| CortexError::NotAvailable("Terminals not available.".into()))
    }

    pub fn compat(&self) -> Compat {
        self.compat
    }

    pub fn owner(&self, claude_session_id: &str) -> Option<SessionOwner> {
        self.owners.owner(claude_session_id)
    }

    /// The terminal bound to the chat (alive or stopped), the most recent one.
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

    /// «Continue in terminal»: Claude terminal bound to the chat, in its folder, with the same session
    /// (`--resume` if started, otherwise `--session-id`), mode and model.
    /// Folder busy with someone else: `Conflict` (the UI asks for confirmation; `force` = start anyway).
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
                "This chat's worktree no longer exists: switch to the main folder or pick another worktree.".into(),
            ));
        }
        // Already open: back to that terminal.
        if let Some(tid) = self.chats.live_terminal(&c.id) {
            if terminals.is_running(&tid) {
                return terminals.info(project, &tid);
            }
        }
        let (sid, started) = self.chats.ensure_session_id(&c.id)?;
        // Step zero, point 3: if interactive `--resume` did not resume sessions born with `-p`, a chat
        // already started does not open in the terminal (it says so, instead of losing the thread).
        if started && !self.compat.resume_from_print {
            return Err(CortexError::NotAvailable(
                "This version of Claude Code cannot resume a chat already started in the terminal: continue here, or open a new chat in the terminal.".into(),
            ));
        }
        if let Some(o) = self.owners.owner(&sid) {
            return Err(CortexError::SessionBusy(match o.kind.as_str() {
                "chat" => TURN_RUNNING.into(),
                _ => format!("The Claude session is already open in {}.", o.description()),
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
                    // T36: the chat's mode decides (`chat_mode`), never a terminal choice.
                    ..OpenSpec::default()
                },
            ),
        }
    }

    /// «Back to chat»: graceful close of the bound terminal, then owner, lock and stretch released.
    /// No live terminal: it does nothing.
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
                "The terminal did not close: try again or close it from its tab.".into(),
            ));
        }
        Ok(())
    }

    fn workspace_of(record: &TerminalRecord) -> ChatWorkspace {
        record.workspace.clone()
    }

    /// T33: Revoke of the area's Full confirmation: its Full chats in the main folder turn Read (with
    /// their line) and a Claude terminal still running one of them is stopped (the tab stays; its next
    /// start is in Read). Returns the chats lowered.
    pub fn revoke_full_mode(&self, project_id: &str) -> CortexResult<Vec<String>> {
        let lowered = self.chats.revoke_full_mode(project_id)?;
        if let Ok(terminals) = self.terminals() {
            for cid in &lowered {
                if let Some(tid) = self.chats.live_terminal(cid) {
                    terminals.interrupt(&tid);
                }
            }
            // T36: a plain Full terminal (or a user profile) in the main folder stops too; it restarts in Read.
            for r in terminals.records(project_id) {
                if r.program == TerminalProgram::Claude
                    && r.chat_id.is_none()
                    && r.permission_mode == Some(ChatMode::Full)
                    && terminals.starts_in_main_folder(&r)
                {
                    terminals.interrupt(&r.id);
                }
            }
        }
        Ok(lowered)
    }

    /// T24a: another permission mode for a Claude terminal, chosen on its tab. A bound chat changes
    /// mode with it (the chat is the source of truth); then Claude restarts in the same tab with
    /// `--resume <session>` (`--session-id` if never used) and the new mode. A turn in progress is
    /// interrupted: the UI asks first when the process is running.
    ///
    /// Review fix (S1): the chat's rule holds on the tab too. A writing mode in the main folder (or a
    /// lost worktree) needs `confirm_main_folder_write`; without it `Conflict` and nothing changes.
    #[allow(clippy::too_many_arguments)]
    pub fn set_terminal_mode(
        &self,
        project: &ProjectRef,
        terminal_id: &str,
        mode: ChatMode,
        confirm_main_folder_write: bool,
        cols: u16,
        rows: u16,
        sink: Sink,
    ) -> CortexResult<TerminalInfo> {
        let terminals = self.terminals()?;
        let record = terminals
            .record(terminal_id)
            .filter(|r| r.project_id.eq_ignore_ascii_case(&project.id))
            .ok_or_else(|| CortexError::NotFound("Terminal not found.".into()))?;
        if record.program != TerminalProgram::Claude {
            return Err(CortexError::NotAvailable(
                "Only a Claude Code terminal has a permission mode.".into(),
            ));
        }
        // T33: a bound terminal takes Full through its chat's `set_mode` (the chat's area confirmation).
        // T36 (supersedes T33's «only through a chat»): a plain terminal takes it too, with the same area
        // confirmation in the main folder (`confirm_main_folder_write` records it, once per area).
        let bound = record
            .chat_id
            .as_ref()
            .is_some_and(|cid| self.chats.open(&project.id, cid).is_ok());
        if mode == ChatMode::Full
            && !bound
            && terminals.starts_in_main_folder(&record)
            && !crate::chat::full_mode::confirmed(terminals.data_dir(), &project.id)
        {
            if !confirm_main_folder_write {
                return Err(CortexError::Conflict(
                    crate::chat::store::FULL_MAIN_FOLDER_CONFIRM.into(),
                ));
            }
            crate::chat::full_mode::confirm(terminals.data_dir(), &project.id)?;
        }
        if mode.writes()
            && mode != ChatMode::Full
            && !confirm_main_folder_write
            && terminals.starts_in_main_folder(&record)
        {
            return Err(CortexError::Conflict(MAIN_FOLDER_WRITE.into()));
        }
        if let Some(cid) = &record.chat_id {
            if self.chats.open(&project.id, cid).is_ok() {
                self.chats
                    .set_mode(&project.id, cid, mode, confirm_main_folder_write)?;
            }
        }
        terminals.set_permission_mode(terminal_id, mode, confirm_main_folder_write)?;
        terminals.reopen(project, terminal_id, cols, rows, false, sink)
    }

    /// T36: the header's switch. A terminal bound to a chat keeps Claude Code: a built-in profile goes through
    /// [`Self::set_terminal_mode`] (the chat's mode), anything else is refused. A plain one goes to
    /// `TerminalStore::switch`.
    #[allow(clippy::too_many_arguments)]
    pub fn switch_terminal(
        &self,
        project: &ProjectRef,
        terminal_id: &str,
        program: TerminalProgram,
        profile: Option<&str>,
        model: Option<&str>,
        confirm: bool,
        cols: u16,
        rows: u16,
        sink: Sink,
    ) -> CortexResult<TerminalInfo> {
        use crate::terminal::brains::Profile;
        let terminals = self.terminals()?;
        let record = terminals
            .record(terminal_id)
            .filter(|r| r.project_id.eq_ignore_ascii_case(&project.id))
            .ok_or_else(|| CortexError::NotFound("Terminal not found.".into()))?;
        if record.chat_id.is_some() {
            // A built-in mode (or none) on Claude Code stays the chat's: its mode goes through the chat.
            if program == TerminalProgram::Claude && model.is_none() {
                match profile.map(|p| Profile::parse(p).ok_or(p)) {
                    Some(Ok(Profile::Mode(m))) => {
                        return self.set_terminal_mode(project, terminal_id, m, confirm, cols, rows, sink)
                    }
                    None => return terminals.reopen(project, terminal_id, cols, rows, false, sink),
                    _ => {}
                }
            }
            // Another brain, a user profile or a model: the terminal leaves the chat (which keeps its
            // conversation). The choice is checked before anything stops.
            let (p, _) = crate::terminal::brains::resolve_choice(
                terminals.data_dir(),
                &project.id,
                program,
                profile,
                model,
            )?;
            terminals.check_choice(
                &project.id,
                terminals.starts_in_main_folder(&record),
                program,
                &p,
                confirm,
            )?;
            if !terminals.stop_and_wait(terminal_id) {
                return Err(CortexError::Conflict(
                    "The terminal did not stop: try again.".into(),
                ));
            }
            terminals.unlink_chat(terminal_id);
            terminals.push_notice(
                terminal_id,
                crate::terminal::store::LEFT_CHAT.to_string(),
            );
        }
        terminals.switch(project, terminal_id, program, profile, model, confirm, cols, rows, sink)
    }
}

impl TerminalLifecycle for ChatTerminals {
    fn claude_args(&self, record: &TerminalRecord) -> Vec<String> {
        if record.chat_id.is_none() {
            return vec![];
        }
        // T24a: the mode is no longer here: every Claude terminal gets it (`TerminalStore::start`).
        let mut args = vec![];
        if let Some(m) = self.chats.config().model.as_deref() {
            args.push("--model".to_string());
            args.push(m.to_string());
        }
        args
    }

    fn chat_mode(&self, record: &TerminalRecord) -> Option<(ChatMode, bool)> {
        let cid = record.chat_id.as_ref()?;
        self.chats.open(&record.project_id, cid).ok().map(|c| {
            // T33: a Full chat in the main folder passed only with the area's confirmation.
            let ok = c.workspace.is_main()
                && !c.workspace_lost
                && self.chats.main_folder_mode_confirmed(&c);
            // T33b: a Full set by a bot that may no longer hold it starts the terminal in Read
            // (the chat's own next turn writes the line).
            if c.mode == ChatMode::Full && !self.chats.bot_full_holds(&c) {
                return (ChatMode::ReadOnly, false);
            }
            (c.mode, ok)
        })
    }

    fn chat_tools(
        &self,
        record: &TerminalRecord,
        directory: &str,
    ) -> Option<(crate::chat::permissions::ChatPermissions, Vec<String>)> {
        let cid = record.chat_id.as_ref()?;
        self.chats
            .terminal_tools(&record.project_id, cid, directory)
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

    fn exited(&self, record: &TerminalRecord, _reason: StopReason, session_ids: &[String]) {
        if let Some(cid) = &record.chat_id {
            let turns = match (&record.claude_session_id, self.compat.hooks) {
                (Some(sid), true) => {
                    let events = hooks::read_events(&hooks::turns_path(&self.data_dir, &record.id));
                    // T29a: the turns of every conversation the terminal had in the stretch, in order.
                    if session_ids.is_empty() {
                        hooks::turn_messages(&events, sid)
                    } else {
                        hooks::turn_messages_of(&events, session_ids)
                    }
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

    /// T29a: the bound chat takes the terminal's latest conversation, so its next turn and its next
    /// «Continue in terminal» resume it.
    fn session_followed(&self, record: &TerminalRecord) {
        let (Some(cid), Some(sid)) = (&record.chat_id, &record.claude_session_id) else {
            return;
        };
        if let Err(e) = self.chats.follow_session(&record.project_id, cid, sid) {
            eprintln!("cortex: chat {cid} did not follow the terminal's Claude session: {e}");
        }
    }

    fn first_submit(&self, record: &TerminalRecord) {
        if record.chat_id.is_some() {
            return;
        }
        // Old records (`ContinueLatest`, without an id) are not bound.
        let Some(sid) = &record.claude_session_id else {
            return;
        };
        // Review fix (T36 H1): a terminal on a profile of the user's runs the user's settings file, without
        // Cortex's hooks: no chat could follow its turns, so it stays a plain terminal.
        if record.user_profile().is_some() {
            return;
        }
        let Ok(terminals) = self.terminals() else {
            return;
        };
        // T24a: the chat takes the mode the process was started with (not the Settings default).
        // Review fix (S1): an Edit in the main folder carries over only with the tab's confirmation.
        let started_in = record
            .permission_mode
            .unwrap_or_else(|| terminals.claude_mode(record));
        let Ok(chat) = self.chats.create_linked_in_mode(
            &record.project_id,
            &record.title,
            Self::workspace_of(record),
            sid,
            Some(started_in),
            record.main_folder_write_confirmed,
            // T36: a plain terminal in Full is the user's choice (bots never open one: `TerminalStore::open`).
            started_in == ChatMode::Full,
        ) else {
            return;
        };
        terminals.link_chat(&record.id, &chat.id);
        let _ = self.chats.open_span(&chat.id, &record.id);
        self.chats.set_live_terminal(&chat.id, Some(&record.id));
    }
}
