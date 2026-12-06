//! Le chat di progetto in memoria e i loro turni (porta di `ConversationStore`/`ChatTranscript`).
//!
//! - La lista legge solo l'indice; la storia si carica quando si apre la chat o serve a un turno.
//! - Ogni modifica passa da `mutate`: si applica in memoria sotto un mutex breve, poi (fuori dal
//!   mutex) si scrive. Le scritture di una chat sono ordinate per versione: una copia più vecchia
//!   non sovrascrive mai una più nuova, anche con più thread. Nessun lock tenuto durante l'I/O.
//! - Un turno per chat; chat diverse girano in parallelo, ognuna con il suo processo, il suo thread
//!   e il suo `Channel`. Il thread del turno ha **un solo timer** (`recv_timeout`) riarmato a ogni
//!   riga: scadenza del salvataggio differito (testo parziale al massimo ogni 2 s) e timeout di
//!   inattività («bloccato?», non uccide nulla).
//! - Il lock di scrittura è una guardia posseduta dal thread del turno: si rilascia comunque
//!   finisca (fine, Stop, crash, SIGKILL, panic).

use super::archive::{corrupt_warning, newer_warning, Archive, LoadFailure};
use super::model::*;
use super::permissions::{self, ChatPermissions, PermissionDefaults, Suggestion};
use super::runner::{self, ProcControl, RunMsg, Running};
use super::stream::{self, RunEnd, StreamEvent, StreamLine};
use super::summary;
use crate::claude_session::{OwnerGuard, OwnerRegistry, SessionOwner};
use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use crate::hub::Hub;
use crate::lock::{self, EditLock, LockGuard, LockOwner};
use crate::running::{RunningItem, RunningKind, Starter, Workdir};
use crate::sessions;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/* ---------- Configurazione ed eventi ---------- */

#[derive(Debug, Clone)]
pub struct ChatConfig {
    /// `None` = `CORTEX_CLAUDE_BIN`, poi `claude` nel PATH della shell di login.
    pub claude_bin: Option<PathBuf>,
    /// Variabili in più per il processo (i test passano qui `FAKE_CLAUDE_*`).
    pub env: Vec<(String, String)>,
    pub inactivity: Duration,
    pub kill_timeout: Duration,
    pub save_interval: Duration,
    /// Dopo l'uscita del processo, quanto si aspetta ancora l'uscita sulla pipe (nipoti).
    pub drain: Duration,
    pub model: Option<String>,
}

impl Default for ChatConfig {
    fn default() -> Self {
        ChatConfig {
            claude_bin: None,
            env: vec![],
            inactivity: Duration::from_secs(120),
            kill_timeout: Duration::from_millis(1_500),
            save_interval: Duration::from_secs(2),
            drain: Duration::from_millis(400),
            model: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TurnStatus {
    Complete,
    Stopped,
    Failed,
    Interrupted,
}

/// Eventi di un turno sul `Channel`, in ordine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ChatEvent {
    TurnStarted {
        turn_id: String,
        chat_id: String,
        read_only_because_locked: bool,
        lock_owner: Option<LockOwner>,
        user_message_id: Option<String>,
    },
    /// `replace`: il blocco completo sostituisce il testo arrivato (o arriva senza delta).
    TextDelta {
        message_id: String,
        text: String,
        replace: bool,
    },
    ToolStarted {
        message_id: String,
        tool: Tool,
    },
    ToolFinished {
        message_id: String,
        tool: Tool,
        status: MessageStatus,
    },
    PermissionDenied {
        message_id: String,
        notice: PermissionNotice,
    },
    Stalled {
        seconds: u64,
    },
    Failed {
        message_id: String,
        failure: Failure,
    },
    Finished {
        status: TurnStatus,
    },
}

pub type EventSink = Arc<dyn Fn(ChatEvent) + Send + Sync>;

/* ---------- T5: turni preparati da fuori (chat dei bot) ---------- */

/// Ciò che serve al planner per preparare il turno di una chat di bot.
#[derive(Debug, Clone)]
pub struct TurnPlanRequest {
    pub chat_id: String,
    /// L'entità della chat (per i bot: l'id del bot).
    pub owner_id: String,
    pub message: String,
    pub session_id: String,
    pub resume: bool,
    pub directory: String,
}

/// Risorse da tenere vive per tutto il turno (si rilasciano con `Drop`).
pub type PlanGuard = Box<dyn std::any::Any + Send>;

/// Il turno preparato: argomenti, variabili in più, eseguibile (se diverso) e la guardia.
pub struct TurnPlan {
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub guard: PlanGuard,
}

/// `Err(problemi)`: il turno non parte e la chat lo dice.
pub type TurnPlanner = Arc<dyn Fn(&TurnPlanRequest) -> Result<TurnPlan, Vec<String>> + Send + Sync>;
pub type ChangeSink = Arc<dyn Fn(&str) + Send + Sync>;

/// Il progetto di un comando: id e cartella (letti da `projects.json`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRef {
    pub id: String,
    pub root_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatIndex {
    pub chats: Vec<ChatSummary>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CreateChatOpts {
    #[serde(default)]
    pub mode: Option<ChatMode>,
    #[serde(default)]
    pub workspace: Option<ChatWorkspace>,
}

/// Cosa si consente da un riquadro dei rifiuti.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PermissionGrant {
    Rule { rule: String },
    ProjectServers,
    EditMode,
}

/// The two fixed grant labels are stored in `PermissionNotice.added` (chat files shared with Swift):
/// they stay Italian on disk and are rendered in English by `grant_display` and in the UI.
pub const GRANT_PROJECT_SERVERS: &str = "Server MCP del progetto";
pub const GRANT_EDIT_MODE: &str = "Modifica";

/// English rendering of a stored grant label (rules are shown as they are).
pub fn grant_display(item: &str) -> &str {
    match item {
        GRANT_PROJECT_SERVERS => "Project MCP servers",
        GRANT_EDIT_MODE => "Edit",
        other => other,
    }
}

impl PermissionGrant {
    pub fn label(&self) -> String {
        match self {
            PermissionGrant::Rule { rule } => rule.clone(),
            PermissionGrant::ProjectServers => GRANT_PROJECT_SERVERS.into(),
            PermissionGrant::EditMode => GRANT_EDIT_MODE.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GrantScope {
    Chat,
    Project,
}

/// Un rifiuto è coperto da ciò che è già stato aggiunto da un riquadro.
pub fn is_granted(d: &ChatPermissionDenial, added: &[String]) -> bool {
    added.iter().any(|item| {
        if item == GRANT_PROJECT_SERVERS {
            return d.kind == DenialKind::Unavailable && d.tool_name.starts_with("mcp__");
        }
        if item == GRANT_EDIT_MODE {
            return d.is_file_edit();
        }
        if permissions::is_bash(item) {
            return d.tool_name == "Bash" && permissions::bash_rule_covers(item, &d.detail);
        }
        if permissions::is_mcp(item) {
            return permissions::mcp_rule_covers(item, &d.tool_name);
        }
        false
    })
}

/* ---------- Trascrizione (puro) ---------- */

fn tool_index(id: &str, messages: &[Message]) -> Option<usize> {
    messages
        .iter()
        .rposition(|m| m.tool.as_ref().is_some_and(|t| t.id == id))
}

fn complete_streaming_text(messages: &mut [Message]) {
    if let Some(last) = messages.last_mut() {
        if last.role == Role::Assistant && last.status == MessageStatus::Streaming {
            last.status = MessageStatus::Complete;
        }
    }
}

fn mark_denied(id: &str, kind: DenialKind, messages: &mut [Message]) -> Option<usize> {
    let i = tool_index(id, messages)?;
    let tool = messages[i].tool.as_mut()?;
    if tool.denial == Some(DenialKind::Unavailable) && kind == DenialKind::Denied {
        return None;
    }
    tool.denial = Some(kind);
    tool.is_error = Some(true);
    messages[i].status = MessageStatus::Error;
    Some(i)
}

fn tool_finished(m: &Message) -> Option<ChatEvent> {
    Some(ChatEvent::ToolFinished {
        message_id: m.id.clone(),
        tool: m.tool.clone()?,
        status: m.status,
    })
}

/// Applica un evento in coda alla cronologia; restituisce gli eventi da mandare alla UI.
pub fn apply_event(e: &StreamEvent, messages: &mut Vec<Message>) -> Vec<ChatEvent> {
    let streaming_assistant = |ms: &Vec<Message>| {
        ms.last()
            .is_some_and(|m| m.role == Role::Assistant && m.status == MessageStatus::Streaming)
    };
    match e {
        StreamEvent::TextDelta(t) => {
            if streaming_assistant(messages) {
                let last = messages.last_mut().expect("ultimo messaggio");
                last.text.push_str(t);
            } else {
                messages.push(Message::new(
                    Role::Assistant,
                    t.clone(),
                    MessageStatus::Streaming,
                ));
            }
            let last = messages.last().expect("ultimo messaggio");
            vec![ChatEvent::TextDelta {
                message_id: last.id.clone(),
                text: t.clone(),
                replace: false,
            }]
        }
        StreamEvent::AssistantText(t) => {
            if streaming_assistant(messages) {
                let last = messages.last_mut().expect("ultimo messaggio");
                let differs = last.text != *t;
                last.text = t.clone();
                last.status = MessageStatus::Complete;
                if differs {
                    return vec![ChatEvent::TextDelta {
                        message_id: last.id.clone(),
                        text: t.clone(),
                        replace: true,
                    }];
                }
                vec![]
            } else if !t.is_empty() {
                let m = Message::new(Role::Assistant, t.clone(), MessageStatus::Complete);
                let id = m.id.clone();
                messages.push(m);
                vec![ChatEvent::TextDelta {
                    message_id: id,
                    text: t.clone(),
                    replace: true,
                }]
            } else {
                vec![]
            }
        }
        StreamEvent::ToolStarted { id, name } => {
            complete_streaming_text(messages);
            if tool_index(id, messages).is_some() {
                return vec![];
            }
            let mut m = Message::new(Role::Tool, "", MessageStatus::Streaming);
            m.tool = Some(Tool {
                id: id.clone(),
                name: name.clone(),
                summary: String::new(),
                is_error: None,
                result_preview: None,
                denial: None,
            });
            let ev = ChatEvent::ToolStarted {
                message_id: m.id.clone(),
                tool: m.tool.clone().expect("strumento"),
            };
            messages.push(m);
            vec![ev]
        }
        StreamEvent::ToolInput { id, name, summary } => {
            complete_streaming_text(messages);
            let i = match tool_index(id, messages) {
                Some(i) => {
                    if let Some(t) = messages[i].tool.as_mut() {
                        t.name = name.clone();
                        t.summary = summary.clone();
                    }
                    i
                }
                None => {
                    let mut m = Message::new(Role::Tool, "", MessageStatus::Streaming);
                    m.tool = Some(Tool {
                        id: id.clone(),
                        name: name.clone(),
                        summary: summary.clone(),
                        is_error: None,
                        result_preview: None,
                        denial: None,
                    });
                    messages.push(m);
                    messages.len() - 1
                }
            };
            let m = &messages[i];
            vec![ChatEvent::ToolStarted {
                message_id: m.id.clone(),
                tool: m.tool.clone().expect("strumento"),
            }]
        }
        StreamEvent::ToolResult {
            id,
            is_error,
            preview,
        } => {
            let Some(i) = tool_index(id, messages) else {
                return vec![];
            };
            if let Some(t) = messages[i].tool.as_mut() {
                t.is_error = Some(*is_error);
                t.result_preview = Some(preview.clone());
            }
            messages[i].status = if *is_error {
                MessageStatus::Error
            } else {
                MessageStatus::Complete
            };
            tool_finished(&messages[i]).into_iter().collect()
        }
        StreamEvent::ToolDenied { id } => mark_denied(id, DenialKind::Denied, messages)
            .and_then(|i| tool_finished(&messages[i]))
            .into_iter()
            .collect(),
        StreamEvent::ToolUnavailable { id, .. } => {
            mark_denied(id, DenialKind::Unavailable, messages)
                .and_then(|i| tool_finished(&messages[i]))
                .into_iter()
                .collect()
        }
        StreamEvent::PermissionDenials(ds) => {
            let marked: Vec<usize> = ds
                .iter()
                .filter(|d| !d.tool_use_id.is_empty())
                .filter_map(|d| mark_denied(&d.tool_use_id, d.kind, messages))
                .collect();
            marked
                .into_iter()
                .filter_map(|i| tool_finished(&messages[i]))
                .collect()
        }
        _ => vec![],
    }
}

/// A fine turno: ciò che era in corso diventa completo (o interrotto; uno strumento senza
/// risultato non è mai «completo»).
pub fn finish_turn(messages: &mut [Message], interrupted: bool) {
    for m in messages.iter_mut() {
        if m.status == MessageStatus::Streaming {
            m.status = if interrupted || m.role == Role::Tool {
                MessageStatus::Interrupted
            } else {
                MessageStatus::Complete
            };
        }
    }
}

/// Rifiuti del turno: quelli del `result` più gli strumenti inesistenti nuovi, una volta ciascuno.
pub fn turn_denials(
    result: &[ChatPermissionDenial],
    new_messages: &[&Message],
) -> Vec<ChatPermissionDenial> {
    let mut out = vec![];
    let mut seen = HashSet::new();
    for d in result {
        if seen.insert(d.id()) {
            out.push(d.clone());
        }
    }
    for m in new_messages {
        if let Some(t) = &m.tool {
            if t.denial == Some(DenialKind::Unavailable) && seen.insert(t.id.clone()) {
                out.push(ChatPermissionDenial {
                    tool_name: t.name.clone(),
                    tool_use_id: t.id.clone(),
                    detail: t.name.clone(),
                    kind: DenialKind::Unavailable,
                });
            }
        }
    }
    out
}

pub fn copy_title(title: &str) -> String {
    // «(copia)»: copies made before T13a.
    if title.ends_with("(copy)") || title.ends_with("(copia)") {
        title.into()
    } else {
        format!("{title} (copy)")
    }
}

pub fn workspace_description(ws: &ChatWorkspace) -> String {
    if ws.is_main() {
        return "the main project folder".into();
    }
    let path = ws
        .path
        .as_deref()
        .map(stream::abbreviated)
        .unwrap_or_default();
    format!(
        "worktree “{}” ({path})",
        ws.title.as_deref().unwrap_or("session")
    )
}

/* ---------- Store ---------- */

struct TurnShared {
    turn_id: String,
    control: Mutex<Option<Arc<ProcControl>>>,
    tx: Mutex<Option<Sender<RunMsg>>>,
    stop_requested: AtomicBool,
    interruption: Mutex<Option<String>>,
}

#[derive(Default)]
struct Inner {
    summaries: HashMap<String, Vec<ChatSummary>>,
    written_index: HashMap<String, Vec<ChatSummary>>,
    loaded: HashMap<String, Conversation>,
    versions: HashMap<String, u64>,
    turns: HashMap<String, Arc<TurnShared>>,
    warnings: HashMap<String, Vec<String>>,
    defaults: Option<PermissionDefaults>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Save {
    Now,
    None,
}

pub struct ChatStore {
    archive: Archive,
    data_dir: PathBuf,
    gate: Arc<WriteGate>,
    pub lock: Arc<EditLock>,
    cfg: ChatConfig,
    inner: Mutex<Inner>,
    on_chats_changed: Mutex<Option<ChangeSink>>,
    chat_writers: Mutex<HashMap<String, Arc<Mutex<u64>>>>,
    index_writers: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    /// Attenzioni e «In esecuzione» (T3); senza, la chat va lo stesso.
    hub: Mutex<Option<Arc<Hub>>>,
    /// Impostazioni › Chat (T3): modalità delle chat nuove e avviso di inattività.
    prefs: Mutex<ChatPrefs>,
    /// T5: le chat dei bot. Il turno lo prepara il planner (SOUL, MEMORY, server `cortex_*`) e
    /// «In esecuzione» e Attenzioni parlano del bot, non di un progetto.
    planner: Mutex<Option<TurnPlanner>>,
    bot_mode: bool,
    /// T10a: i proprietari delle sessioni di Claude (condiviso con i terminali).
    owners: Mutex<Option<Arc<OwnerRegistry>>>,
    /// T10a: chat (id maiuscolo) → terminale vivo che la tiene. Solo in memoria.
    live_terminals: Mutex<HashMap<String, String>>,
}

/// Le impostazioni della chat che la cambiano dal vivo (quelle di Swift, in `agents.json`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChatPrefs {
    /// `None` = Sola lettura.
    pub default_mode: Option<ChatMode>,
    /// `None` = quella di `ChatConfig` (120 s).
    pub inactivity: Option<Duration>,
}

fn not_found(what: &str) -> CortexError {
    CortexError::NotFound(format!("{what} not found."))
}

/// Chiave di un'entità (UUID maiuscolo).
fn up(s: &str) -> String {
    s.to_uppercase()
}

impl ChatStore {
    pub fn new(gate: Arc<WriteGate>, lock: Arc<EditLock>, cfg: ChatConfig) -> Arc<Self> {
        let archive = Archive::new(&gate.path());
        Self::build(gate, lock, cfg, archive, false)
    }

    /// Le chat dei bot (T5): stesso formato, cartelle `bots/<slug>/chats` decise dall'archivio.
    pub fn new_for_bots(
        gate: Arc<WriteGate>,
        lock: Arc<EditLock>,
        cfg: ChatConfig,
        archive: Archive,
    ) -> Arc<Self> {
        Self::build(gate, lock, cfg, archive, true)
    }

    pub fn set_planner(&self, planner: TurnPlanner) {
        *self.planner.lock().unwrap_or_else(|e| e.into_inner()) = Some(planner);
    }

    fn build(
        gate: Arc<WriteGate>,
        lock: Arc<EditLock>,
        cfg: ChatConfig,
        archive: Archive,
        bot_mode: bool,
    ) -> Arc<Self> {
        let data_dir = gate.path();
        Arc::new(ChatStore {
            archive,
            data_dir,
            gate,
            lock,
            cfg,
            inner: Mutex::new(Inner::default()),
            on_chats_changed: Mutex::new(None),
            chat_writers: Mutex::new(HashMap::new()),
            index_writers: Mutex::new(HashMap::new()),
            hub: Mutex::new(None),
            prefs: Mutex::new(ChatPrefs::default()),
            planner: Mutex::new(None),
            bot_mode,
            owners: Mutex::new(None),
            live_terminals: Mutex::new(HashMap::new()),
        })
    }

    pub fn set_owners(&self, owners: Arc<OwnerRegistry>) {
        *self.owners.lock().unwrap_or_else(|e| e.into_inner()) = Some(owners);
    }

    fn owners(&self) -> Option<Arc<OwnerRegistry>> {
        self.owners.lock().ok().and_then(|g| g.clone())
    }

    /// T10a: il terminale vivo che tiene la chat, se c'è.
    pub fn live_terminal(&self, chat_id: &str) -> Option<String> {
        self.live_terminals
            .lock()
            .ok()
            .and_then(|m| m.get(&up(chat_id)).cloned())
    }

    /// T10a: la chat è (o non è più) aperta in un terminale.
    pub fn set_live_terminal(&self, chat_id: &str, terminal_id: Option<&str>) {
        let cid = up(chat_id);
        {
            let mut m = self
                .live_terminals
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            match terminal_id {
                Some(t) => {
                    m.insert(cid.clone(), t.to_string());
                }
                None => {
                    m.remove(&cid);
                }
            }
        }
        let pid = self.inner().loaded.get(&cid).map(|c| c.project_id.clone());
        if let Some(p) = pid {
            self.notify_chats(&p);
        }
    }

    fn decorate(&self, mut s: ChatSummary) -> ChatSummary {
        s.live_terminal_id = self.live_terminal(&s.id);
        s
    }

    /// T10a: rifiuta se la sessione della chat è tenuta da un terminale vivo (`sessionBusy`).
    pub fn check_session_free(&self, chat_id: &str) -> CortexResult<()> {
        let cid = up(chat_id);
        let sid = self
            .inner()
            .loaded
            .get(&cid)
            .and_then(|c| c.claude_session_id.clone());
        let owner = sid
            .and_then(|s| self.owners().and_then(|r| r.owner(&s)))
            .filter(|o| o.kind == "terminal");
        if let Some(o) = owner {
            return Err(CortexError::SessionBusy(format!(
                "This chat is open in {}: go back to the chat to write here.",
                o.description()
            )));
        }
        if self.live_terminal(&cid).is_some() {
            return Err(CortexError::SessionBusy(
                "This chat is open in the terminal: go back to the chat to write here.".into(),
            ));
        }
        Ok(())
    }

    /// T10a: l'id della sessione di Claude della chat, assegnato ora (sotto il lock) se manca, e
    /// se la sessione è già iniziata. Chat e terminale usano così lo stesso id.
    pub fn ensure_session_id(&self, chat_id: &str) -> CortexResult<(String, bool)> {
        let cid = up(chat_id);
        let (sid, started, assigned) = {
            let mut inner = self.inner();
            let c = inner
                .loaded
                .get_mut(&cid)
                .ok_or_else(|| not_found("Chat"))?;
            match c.claude_session_id.clone() {
                Some(s) => (s, c.session_started, false),
                None => {
                    let s = uuid::Uuid::new_v4().to_string().to_lowercase();
                    c.claude_session_id = Some(s.clone());
                    (s, c.session_started, true)
                }
            }
        };
        if assigned {
            self.mutate(&cid, Save::Now, |_| {})?;
        }
        Ok((sid, started))
    }

    /// T10a: apre un tratto nel terminale (chiude quelli rimasti aperti).
    pub fn open_span(&self, chat_id: &str, terminal_id: &str) -> CortexResult<()> {
        let cid = up(chat_id);
        let tid = terminal_id.to_uppercase();
        self.mutate(&cid, Save::Now, |c| {
            let at = now();
            for s in c.terminal_spans.iter_mut() {
                if s.ended_at.is_none() {
                    s.ended_at = Some(at);
                }
            }
            c.terminal_spans.push(TerminalSpan {
                terminal_id: tid,
                started_at: at,
                ended_at: None,
            });
            c.touch();
        })?;
        let pid = self.inner().loaded.get(&cid).map(|c| c.project_id.clone());
        if let Some(p) = pid {
            self.notify_chats(&p);
        }
        Ok(())
    }

    /// T10a: chiude il tratto del terminale e aggiunge i turni catturati dagli hook
    /// (`via: "terminal"`). `used` = nel terminale è stata inviata almeno una riga.
    pub fn close_span(
        &self,
        project_id: &str,
        chat_id: &str,
        terminal_id: &str,
        turns: Vec<Message>,
        used: bool,
    ) -> CortexResult<()> {
        let cid = up(chat_id);
        self.open_loaded(project_id, &cid)?;
        let tid = terminal_id.to_uppercase();
        self.mutate(&cid, Save::Now, |c| {
            let at = now();
            for s in c.terminal_spans.iter_mut() {
                if s.ended_at.is_none() && s.terminal_id.eq_ignore_ascii_case(&tid) {
                    s.ended_at = Some(at);
                }
            }
            let any = !turns.is_empty();
            c.messages.extend(turns);
            if used || any {
                c.session_started = true;
                c.resume_summary_pending = false;
            }
            c.touch();
        })?;
        self.notify_chats(&up(project_id));
        Ok(())
    }

    /// T10a: la chat nata da un terminale Claude aperto da zero (stesso id di sessione, già
    /// iniziata, titolo del terminale).
    pub fn create_linked(
        &self,
        project_id: &str,
        title: &str,
        workspace: ChatWorkspace,
        claude_session_id: &str,
    ) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        let pid = up(project_id);
        self.ensure_loaded(&pid);
        let mut mode = self.prefs().default_mode.unwrap_or_default();
        if mode.writes() && workspace.is_main() {
            mode = ChatMode::ReadOnly;
        }
        let mut c = Conversation::new(&pid, mode, workspace, self.project_defaults(&pid));
        c.title = title.trim().to_string();
        if c.title.is_empty() {
            c.title = DEFAULT_TITLE.into();
        }
        c.claude_session_id = Some(claude_session_id.to_lowercase());
        c.session_started = true;
        let id = c.id.clone();
        {
            let mut inner = self.inner();
            inner.loaded.insert(id.clone(), c);
            *inner.versions.entry(id.clone()).or_default() += 1;
            Self::update_summary_locked(&mut inner, &id);
        }
        self.save_now(&id)?;
        self.summary_or_err(&id)
    }

    /// T10a: «Usa una nuova Sessione» per una chat (cartella occupata). Non iniziata: cambia
    /// cartella e basta. Iniziata: con `resume_across` (passo zero, punto 4) passa alla Sessione e
    /// riprende; altrimenti nasce una chat nuova nella Sessione con «Riparti con un riassunto» e
    /// la vecchia resta com'era. Restituisce la chat da usare.
    pub fn move_to_session(
        &self,
        project_id: &str,
        chat_id: &str,
        workspace: ChatWorkspace,
        resume_across: bool,
    ) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        let src = self.open(project_id, chat_id)?;
        let cid = up(chat_id);
        self.check_session_free(&cid)?;
        if self.is_active(&cid) {
            return Err(CortexError::Conflict(
                "A turn is running: wait for it to finish or Stop it.".into(),
            ));
        }
        let place = workspace_description(&workspace);
        if !src.session_started || resume_across {
            let started = src.session_started;
            self.mutate(&cid, Save::Now, |c| {
                c.workspace = workspace.clone();
                c.workspace_lost = false;
                let tail = if started {
                    " The same Claude session continues."
                } else {
                    ""
                };
                c.messages
                    .push(Message::system(format!("Workspace: {place}.{tail}")));
                c.touch();
            })?;
            return self.summary_or_err(&cid);
        }
        let mut copy = Conversation::new(
            &src.project_id,
            src.mode,
            workspace.clone(),
            src.permissions.clone(),
        );
        copy.title = src.title.clone();
        copy.messages = src
            .messages
            .iter()
            .filter(|m| m.permission_notice.is_none())
            .map(|m| {
                let mut n = m.clone();
                n.id = new_id();
                if n.status == MessageStatus::Streaming {
                    n.status = MessageStatus::Interrupted;
                }
                n
            })
            .collect();
        copy.known_mcp_servers = src.known_mcp_servers.clone();
        copy.resume_summary_pending = true;
        copy.messages.push(Message::system(format!(
            "Moved to {place} with a summary: Claude starts a new session in that folder. The previous chat stays as it was."
        )));
        let id = copy.id.clone();
        {
            let mut inner = self.inner();
            inner.loaded.insert(id.clone(), copy);
            *inner.versions.entry(id.clone()).or_default() += 1;
            Self::update_summary_locked(&mut inner, &id);
        }
        self.save_now(&id)?;
        self.summary_or_err(&id)
    }

    pub fn set_hub(&self, hub: Arc<Hub>) {
        *self.hub.lock().unwrap_or_else(|e| e.into_inner()) = Some(hub);
    }

    fn hub(&self) -> Option<Arc<Hub>> {
        self.hub.lock().ok().and_then(|g| g.clone())
    }

    pub fn set_prefs(&self, prefs: ChatPrefs) {
        *self.prefs.lock().unwrap_or_else(|e| e.into_inner()) = prefs;
    }

    pub fn prefs(&self) -> ChatPrefs {
        *self.prefs.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Il tempo senza eventi dopo cui un turno mostra «bloccato?».
    pub fn inactivity(&self) -> Duration {
        self.prefs().inactivity.unwrap_or(self.cfg.inactivity)
    }

    /// Il sink di un turno, osservato: «In esecuzione» dall'inizio alla fine, Attenzioni per gli
    /// errori e i rifiuti di una chat che non hai davanti, risolte quando la chat riparte.
    fn observed(
        self: &Arc<Self>,
        pid: &str,
        cid: &str,
        title: &str,
        by: Starter,
        workdir: Workdir,
        sink: EventSink,
    ) -> EventSink {
        let Some(hub) = self.hub() else {
            return sink;
        };
        let weak = Arc::downgrade(self);
        let (pid, cid, title) = (pid.to_string(), cid.to_string(), title.to_string());
        if self.bot_mode {
            return Arc::new(move |e: ChatEvent| {
                match &e {
                    ChatEvent::TurnStarted { .. } => {
                        let (w, c) = (weak.clone(), cid.clone());
                        // You wrote to the bot in its chat.
                        hub.bot_started(
                            &pid,
                            &format!("Chat «{title}»"),
                            Starter::User,
                            None,
                            None,
                            Arc::new(move || {
                                if let Some(s) = w.upgrade() {
                                    s.stop(&c);
                                }
                            }),
                        );
                    }
                    ChatEvent::Failed { failure, .. } => {
                        let reason = failure
                            .lines
                            .iter()
                            .find(|l| !l.trim().is_empty())
                            .cloned()
                            .unwrap_or_else(|| "The turn did not succeed.".into());
                        if !hub.chat_focused(&cid) {
                            hub.bot_failed(&pid, &format!("la chat «{title}»"), &reason);
                        }
                    }
                    ChatEvent::Finished { .. } => hub.ended(RunningKind::Bot, &pid),
                    _ => {}
                }
                sink(e)
            });
        }
        Arc::new(move |e: ChatEvent| {
            match &e {
                ChatEvent::TurnStarted { .. } => {
                    hub.chat_resumed(&cid);
                    let (w, c) = (weak.clone(), cid.clone());
                    hub.start_item(
                        RunningItem::new(
                            RunningKind::ChatTurn,
                            &cid,
                            Some(&pid),
                            &title,
                            by.clone(),
                        )
                        .with_workdir(Some(workdir.clone())),
                        Arc::new(move || {
                            if let Some(s) = w.upgrade() {
                                s.stop(&c);
                            }
                        }),
                    );
                }
                ChatEvent::Failed { failure, .. } => {
                    let reason = failure
                        .lines
                        .iter()
                        .find(|l| !l.trim().is_empty())
                        .cloned()
                        .unwrap_or_else(|| "The turn did not succeed.".into());
                    hub.chat_failed(&pid, &cid, &title, &reason);
                }
                ChatEvent::PermissionDenied { notice, .. } => {
                    let what = notice
                        .denials
                        .iter()
                        .map(|d| {
                            if d.detail.is_empty() {
                                d.tool_name.clone()
                            } else {
                                format!("{} ({})", d.tool_name, d.detail)
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    hub.chat_denied(&pid, &cid, &title, &what);
                }
                ChatEvent::Finished { .. } => hub.ended(RunningKind::ChatTurn, &cid),
                _ => {}
            }
            sink(e)
        })
    }

    pub fn set_on_chats_changed(&self, f: ChangeSink) {
        if let Ok(mut g) = self.on_chats_changed.lock() {
            *g = Some(f);
        }
    }

    fn notify_chats(&self, project_id: &str) {
        let f = self.on_chats_changed.lock().ok().and_then(|g| g.clone());
        if let Some(f) = f {
            f(project_id);
        }
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn archive(&self) -> &Archive {
        &self.archive
    }

    pub fn config(&self) -> &ChatConfig {
        &self.cfg
    }

    fn writable_now(&self) -> bool {
        self.gate.check().is_ok()
    }

    fn add_warning(inner: &mut Inner, project_id: &str, w: String) {
        let list = inner.warnings.entry(project_id.into()).or_default();
        if !list.contains(&w) {
            list.push(w);
        }
    }

    /* ----- Persistenza ----- */

    /// Apre il progetto (una volta): migrazione, indice (ricostruito se serve).
    fn ensure_loaded(&self, project_id: &str) {
        if self.inner().summaries.contains_key(project_id) {
            return;
        }
        let writable = self.writable_now();
        let mut warnings = vec![];
        if let Some(m) = self.archive.migrate_if_needed(project_id, writable) {
            warnings.extend(m.warning);
        }
        let idx = self.archive.load_index(project_id, writable);
        warnings.extend(idx.warnings);
        let mut inner = self.inner();
        if inner.summaries.contains_key(project_id) {
            return;
        }
        let list: Vec<ChatSummary> = idx
            .chats
            .iter()
            .cloned()
            .map(|mut s| {
                if s.last_turn == ChatTurnState::Running && !inner.turns.contains_key(&s.id) {
                    s.last_turn = ChatTurnState::Interrupted;
                }
                s
            })
            .collect();
        inner.summaries.insert(project_id.into(), list);
        inner.written_index.insert(project_id.into(), idx.chats);
        for w in warnings {
            Self::add_warning(&mut inner, project_id, w);
        }
    }

    fn update_summary_locked(inner: &mut Inner, chat_id: &str) {
        let Some(c) = inner.loaded.get(chat_id) else {
            return;
        };
        let mut s = c.summary();
        if inner.turns.contains_key(chat_id) {
            s.last_turn = ChatTurnState::Running;
        }
        let pid = c.project_id.clone();
        let list = inner.summaries.entry(pid).or_default();
        match list.iter_mut().find(|x| x.id == s.id) {
            Some(x) => *x = s,
            None => list.push(s),
        }
    }

    /// Scrive la chat se questa copia è più nuova dell'ultima scritta.
    fn write_chat(&self, c: &Conversation, version: u64) -> CortexResult<()> {
        let w = {
            let mut ws = self.chat_writers.lock().unwrap_or_else(|e| e.into_inner());
            Arc::clone(ws.entry(c.id.clone()).or_default())
        };
        let mut written = w.lock().unwrap_or_else(|e| e.into_inner());
        if *written >= version {
            return Ok(());
        }
        self.gate.check()?;
        self.archive.write_chat(c)?;
        *written = version;
        Ok(())
    }

    fn write_index_if_changed(&self, project_id: &str) -> CortexResult<()> {
        let w = {
            let mut ws = self.index_writers.lock().unwrap_or_else(|e| e.into_inner());
            Arc::clone(ws.entry(project_id.into()).or_default())
        };
        let _g = w.lock().unwrap_or_else(|e| e.into_inner());
        let current = {
            let inner = self.inner();
            let current = inner.summaries.get(project_id).cloned().unwrap_or_default();
            if inner.written_index.get(project_id) == Some(&current) {
                return Ok(());
            }
            current
        };
        self.gate.check()?;
        self.archive.write_index(project_id, &current)?;
        self.inner()
            .written_index
            .insert(project_id.into(), current);
        Ok(())
    }

    /// Scrive subito l'ultima versione in memoria della chat (e l'indice se cambia).
    fn save_now(&self, chat_id: &str) -> CortexResult<()> {
        let snap = {
            let inner = self.inner();
            inner
                .loaded
                .get(chat_id)
                .map(|c| (c.clone(), inner.versions.get(chat_id).copied().unwrap_or(0)))
        };
        let Some((c, v)) = snap else {
            return Ok(());
        };
        let r = self.write_chat(&c, v);
        let r2 = self.write_index_if_changed(&c.project_id);
        r.and(r2)
    }

    /// Modifica sul posto, poi indice in memoria e (con `Save::Now`) scrittura fuori dal mutex.
    fn mutate<R>(
        &self,
        chat_id: &str,
        save: Save,
        f: impl FnOnce(&mut Conversation) -> R,
    ) -> CortexResult<R> {
        let r = {
            let mut inner = self.inner();
            let c = inner
                .loaded
                .get_mut(chat_id)
                .ok_or_else(|| not_found("Chat"))?;
            let r = f(c);
            *inner.versions.entry(chat_id.into()).or_default() += 1;
            Self::update_summary_locked(&mut inner, chat_id);
            r
        };
        if save == Save::Now {
            self.save_now(chat_id)?;
        }
        Ok(r)
    }

    /// Carica la storia della chat (dal disco se serve). Un file illeggibile esce dall'indice con
    /// un avviso; le altre chat non ne risentono.
    /// Apre la chat e ricontrolla il suo worktree (unito o scartato → avviso, invio bloccato).
    pub fn open(&self, project_id: &str, chat_id: &str) -> CortexResult<Conversation> {
        let c = self.open_loaded(project_id, chat_id)?;
        if c.workspace.session_id.is_none() || c.workspace_lost {
            return Ok(c);
        }
        self.refresh_workspace_state(&c.id);
        Ok(self.inner().loaded.get(&c.id).cloned().unwrap_or(c))
    }

    fn open_loaded(&self, project_id: &str, chat_id: &str) -> CortexResult<Conversation> {
        let (pid, cid) = (up(project_id), up(chat_id));
        self.ensure_loaded(&pid);
        let indexed = {
            let inner = self.inner();
            if let Some(c) = inner.loaded.get(&cid) {
                if c.project_id != pid {
                    return Err(not_found("Chat"));
                }
                return Ok(c.clone());
            }
            inner
                .summaries
                .get(&pid)
                .and_then(|l| l.iter().find(|s| s.id == cid).cloned())
        };
        let Some(indexed) = indexed else {
            return Err(not_found("Chat"));
        };
        let writable = self.writable_now();
        match self.archive.load_chat(&pid, &cid, writable) {
            Ok(mut c) => {
                // L'indice tiene le date al millisecondo, il file al secondo: stessa attività.
                if indexed.updated_at.timestamp() == c.updated().timestamp() {
                    c.updated_at = Some(indexed.updated_at);
                }
                let mut changed = false;
                let active = self.inner().turns.contains_key(&cid);
                if !active
                    && (c.turn_active
                        || c.messages
                            .iter()
                            .any(|m| m.status == MessageStatus::Streaming))
                {
                    finish_turn(&mut c.messages, true);
                    if c.turn_active {
                        c.messages.push(Message::new(
                            Role::System,
                            "Turn interrupted: Cortex closed while Claude was answering. The text received so far was saved.",
                            MessageStatus::Interrupted,
                        ));
                        if let Some(run) = c.last_run.as_mut() {
                            if run.ended_at.is_none() {
                                run.ended_at = Some(now());
                            }
                        }
                        c.turn_active = false;
                    }
                    changed = true;
                }
                {
                    let mut inner = self.inner();
                    inner.loaded.insert(cid.clone(), c);
                    *inner.versions.entry(cid.clone()).or_default() += 1;
                    Self::update_summary_locked(&mut inner, &cid);
                }
                if changed {
                    let _ = self.save_now(&cid);
                } else if writable {
                    // Il file appena letto è la versione scritta.
                    let v = self.inner().versions.get(&cid).copied().unwrap_or(0);
                    let w = {
                        let mut ws = self.chat_writers.lock().unwrap_or_else(|e| e.into_inner());
                        Arc::clone(ws.entry(cid.clone()).or_default())
                    };
                    let mut g = w.lock().unwrap_or_else(|e| e.into_inner());
                    *g = (*g).max(v);
                }
                self.refresh_workspace_state(&cid);
                self.inner()
                    .loaded
                    .get(&cid)
                    .cloned()
                    .ok_or_else(|| not_found("Chat"))
            }
            Err(f) => {
                let w = match f {
                    LoadFailure::Corrupt(b) => corrupt_warning(b.as_deref()),
                    LoadFailure::Newer { backup, .. } => newer_warning(backup.as_deref()),
                    LoadFailure::Missing => {
                        "A chat no longer had its file: it was removed from the list.".into()
                    }
                };
                {
                    let mut inner = self.inner();
                    Self::add_warning(&mut inner, &pid, w.clone());
                    if let Some(l) = inner.summaries.get_mut(&pid) {
                        l.retain(|s| s.id != cid);
                    }
                }
                let _ = self.write_index_if_changed(&pid);
                Err(CortexError::NotFound(w))
            }
        }
    }

    /* ----- Lettura ----- */

    /// Le chat del progetto (archiviate comprese), dalla più recente, e gli avvisi.
    pub fn list(&self, project_id: &str) -> ChatIndex {
        let pid = up(project_id);
        self.ensure_loaded(&pid);
        let inner = self.inner();
        let mut chats = inner.summaries.get(&pid).cloned().unwrap_or_default();
        chats.sort_by(|a, b| (b.updated_at, &b.id).cmp(&(a.updated_at, &a.id)));
        let warnings = inner.warnings.get(&pid).cloned().unwrap_or_default();
        drop(inner);
        ChatIndex {
            chats: chats.into_iter().map(|s| self.decorate(s)).collect(),
            warnings,
        }
    }

    pub fn summary(&self, chat_id: &str) -> Option<ChatSummary> {
        let cid = up(chat_id);
        let s = self
            .inner()
            .summaries
            .values()
            .flat_map(|l| l.iter())
            .find(|s| s.id == cid)
            .cloned();
        s.map(|s| self.decorate(s))
    }

    fn summary_or_err(&self, chat_id: &str) -> CortexResult<ChatSummary> {
        self.summary(chat_id).ok_or_else(|| not_found("Chat"))
    }

    pub fn is_active(&self, chat_id: &str) -> bool {
        self.inner().turns.contains_key(&up(chat_id))
    }

    pub fn active_count(&self) -> usize {
        self.inner().turns.len()
    }

    pub fn working_path(c: &Conversation, project: &ProjectRef) -> String {
        match (&c.workspace.session_id, &c.workspace.path) {
            (Some(_), Some(p)) => p.clone(),
            _ => project.root_path.clone(),
        }
    }

    fn defaults(&self) -> PermissionDefaults {
        let mut inner = self.inner();
        if inner.defaults.is_none() {
            drop(inner);
            let d = PermissionDefaults::load(&self.data_dir, self.writable_now());
            inner = self.inner();
            if inner.defaults.is_none() {
                inner.defaults = Some(d);
            }
        }
        inner.defaults.clone().unwrap_or_default()
    }

    pub fn project_defaults(&self, project_id: &str) -> ChatPermissions {
        self.defaults().get(project_id)
    }

    fn known_mcp_servers(&self, c: &Conversation, directory: &str) -> Vec<String> {
        let mut servers = c.known_mcp_servers.clone();
        {
            let inner = self.inner();
            for other in inner.summaries.get(&c.project_id).into_iter().flatten() {
                if other.id == c.id {
                    continue;
                }
                match inner.loaded.get(&other.id) {
                    Some(l) => servers.extend(l.known_mcp_servers.iter().cloned()),
                    None => servers.extend(other.known_mcp_servers.iter().cloned()),
                }
            }
        }
        if c.permissions.project_servers {
            servers.extend(permissions::project_mcp_servers(directory));
        }
        let mut seen = HashSet::new();
        servers.retain(|s| seen.insert(s.clone()));
        servers
    }

    /// Proposte per i rifiuti di un riquadro.
    pub fn notice_suggestions(
        &self,
        project: &ProjectRef,
        chat_id: &str,
        message_id: &str,
    ) -> CortexResult<Vec<Suggestion>> {
        let c = self.open(&project.id, chat_id)?;
        let notice = c
            .messages
            .iter()
            .find(|m| m.id == up(message_id))
            .and_then(|m| m.permission_notice.clone())
            .ok_or_else(|| not_found("Notice"))?;
        let dir = Self::working_path(&c, project);
        let known = self.known_mcp_servers(&c, &dir);
        let declared = permissions::project_mcp_servers(&dir);
        let plugins = permissions::project_enables_plugins(&dir);
        Ok(notice
            .denials
            .iter()
            .map(|d| permissions::suggestion(d, &c.permissions, c.mode, &known, &declared, plugins))
            .collect())
    }

    /* ----- Modifiche ----- */

    pub fn create(&self, project: &ProjectRef, opts: CreateChatOpts) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        let pid = up(&project.id);
        self.ensure_loaded(&pid);
        let workspace = opts.workspace.unwrap_or_default();
        let mut mode = opts
            .mode
            .unwrap_or_else(|| self.prefs().default_mode.unwrap_or_default());
        if mode.writes() && workspace.is_main() {
            mode = ChatMode::ReadOnly;
        }
        let c = Conversation::new(&pid, mode, workspace, self.project_defaults(&pid));
        let id = c.id.clone();
        {
            let mut inner = self.inner();
            inner.loaded.insert(id.clone(), c);
            *inner.versions.entry(id.clone()).or_default() += 1;
            Self::update_summary_locked(&mut inner, &id);
        }
        self.save_now(&id)?;
        self.summary_or_err(&id)
    }

    pub fn rename(
        &self,
        project_id: &str,
        chat_id: &str,
        title: &str,
    ) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        let t = title.trim().to_string();
        if t.is_empty() {
            return Err(CortexError::InvalidData(
                "The title cannot be empty.".into(),
            ));
        }
        self.open(project_id, chat_id)?;
        self.mutate(&up(chat_id), Save::Now, |c| c.title = t)?;
        self.summary_or_err(chat_id)
    }

    /// Ferma il turno (anche prima che il processo parta) con un motivo.
    fn interrupt_turn(&self, chat_id: &str, reason: Option<String>) {
        let shared = self.inner().turns.get(chat_id).cloned();
        let Some(s) = shared else {
            return;
        };
        if let Some(r) = reason {
            let mut g = s.interruption.lock().unwrap_or_else(|e| e.into_inner());
            if g.is_none() {
                *g = Some(r);
            }
        }
        Self::stop_shared(&s);
    }

    fn stop_shared(s: &TurnShared) {
        s.stop_requested.store(true, Ordering::SeqCst);
        let control = s.control.lock().ok().and_then(|g| g.clone());
        if let Some(c) = control {
            c.stop();
        }
    }

    pub fn archive_chat(&self, project_id: &str, chat_id: &str) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        self.open(project_id, chat_id)?;
        let cid = up(chat_id);
        self.interrupt_turn(
            &cid,
            Some("Turn interrupted: the chat was archived.".into()),
        );
        self.mutate(&cid, Save::Now, |c| c.archived = true)?;
        self.summary_or_err(&cid)
    }

    pub fn unarchive_chat(&self, project_id: &str, chat_id: &str) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        self.open(project_id, chat_id)?;
        let cid = up(chat_id);
        self.mutate(&cid, Save::Now, |c| {
            c.archived = false;
            c.touch();
        })?;
        self.summary_or_err(&cid)
    }

    /// «Duplica»: stessa storia visibile (senza riquadri dei permessi), stessi spazio, modalità e
    /// permessi, nuova sessione di Claude; il primo turno antepone il riassunto.
    pub fn duplicate(&self, project_id: &str, chat_id: &str) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        let src = self.open(project_id, chat_id)?;
        let mut copy = Conversation::new(
            &src.project_id,
            src.mode,
            src.workspace.clone(),
            src.permissions.clone(),
        );
        copy.title = copy_title(&src.title);
        copy.messages = src
            .messages
            .iter()
            .filter(|m| m.permission_notice.is_none())
            .map(|m| {
                let mut n = m.clone();
                n.id = new_id();
                if n.status == MessageStatus::Streaming {
                    n.status = MessageStatus::Interrupted;
                }
                n
            })
            .collect();
        copy.known_mcp_servers = src.known_mcp_servers.clone();
        copy.workspace_lost = src.workspace_lost;
        copy.resume_summary_pending = true;
        copy.messages.push(Message::system(format!(
            "Duplicated from “{}”. At the first message Claude starts a new session and receives a summary of the latest exchanges.",
            src.title
        )));
        let id = copy.id.clone();
        {
            let mut inner = self.inner();
            inner.loaded.insert(id.clone(), copy);
            *inner.versions.entry(id.clone()).or_default() += 1;
            Self::update_summary_locked(&mut inner, &id);
        }
        self.save_now(&id)?;
        self.summary_or_err(&id)
    }

    /// Cambia modalità. La scrittura sulla cartella principale richiede la conferma esplicita.
    pub fn set_mode(
        &self,
        project_id: &str,
        chat_id: &str,
        mode: ChatMode,
        confirm_main_folder_write: bool,
    ) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        let c = self.open(project_id, chat_id)?;
        let cid = up(chat_id);
        if c.mode == mode {
            return self.summary_or_err(&cid);
        }
        if mode.writes() && c.workspace.is_main() && !confirm_main_folder_write {
            return Err(CortexError::Conflict(
                "Writing in the main project folder needs a confirmation.".into(),
            ));
        }
        self.stop(&cid);
        self.mutate(&cid, Save::Now, |c| c.mode = mode)?;
        self.summary_or_err(&cid)
    }

    /// Cambia spazio di lavoro (solo su richiesta dell'utente): la sessione di Claude continua, la
    /// scrittura non passa da uno spazio all'altro (sola lettura, Bash spento).
    pub fn set_workspace(
        &self,
        project_id: &str,
        chat_id: &str,
        workspace: ChatWorkspace,
    ) -> CortexResult<ChatSummary> {
        self.gate.check()?;
        let c = self.open(project_id, chat_id)?;
        let cid = up(chat_id);
        if c.workspace == workspace && !c.workspace_lost {
            return self.summary_or_err(&cid);
        }
        self.stop(&cid);
        self.mutate(&cid, Save::Now, |c| {
            c.workspace = workspace.clone();
            c.workspace_lost = false;
            if c.mode.writes() {
                c.mode = ChatMode::ReadOnly;
            }
            let bash = if c.permissions.writes() {
                " Bash was turned off (the rules stay)."
            } else {
                ""
            };
            c.permissions.bash = permissions::BashAccess::Off;
            let ro = if workspace.is_main() {
                " read-only"
            } else {
                ""
            };
            c.messages.push(Message::system(format!(
                "Workspace: {}{ro}. The same Claude session continues.{bash}",
                workspace_description(&workspace)
            )));
            c.touch();
        })?;
        self.summary_or_err(&cid)
    }

    /// Se il worktree non c'è più la chat lo scrive (una volta) e blocca l'invio. Non cambia
    /// cartella da sola.
    pub fn refresh_workspace_state(&self, chat_id: &str) {
        let ws = {
            let inner = self.inner();
            match inner.loaded.get(chat_id) {
                Some(c) if !c.workspace_lost => c.workspace.clone(),
                _ => return,
            }
        };
        let Some(issue) = sessions::workspace_issue(&self.data_dir, &ws) else {
            return;
        };
        self.interrupt_turn(chat_id, Some(format!("Turn interrupted: {issue}")));
        let _ = self.mutate(chat_id, Save::Now, |c| {
            c.workspace_lost = true;
            c.messages.push(Message::new(
                Role::System,
                format!("{issue} Sending is blocked: switch to the main folder (read-only) or pick another worktree."),
                MessageStatus::Interrupted,
            ));
        });
    }

    /// Ricontrolla lo spazio di lavoro di tutte le chat aperte (es. `sessions.json` cambiato).
    pub fn refresh_all_workspaces(&self) -> Vec<String> {
        let ids: Vec<(String, String)> = self
            .inner()
            .loaded
            .values()
            .map(|c| (c.id.clone(), c.project_id.clone()))
            .collect();
        let mut changed = vec![];
        for (cid, pid) in ids {
            let before = self.inner().loaded.get(&cid).map(|c| c.workspace_lost);
            self.refresh_workspace_state(&cid);
            let after = self.inner().loaded.get(&cid).map(|c| c.workspace_lost);
            if before != after && !changed.contains(&pid) {
                changed.push(pid);
            }
        }
        changed
    }

    /// «Rimanda»: il riquadro resta nella storia, chiuso.
    pub fn dismiss_notice(
        &self,
        project_id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> CortexResult<()> {
        self.gate.check()?;
        self.open(project_id, chat_id)?;
        let mid = up(message_id);
        self.mutate(&up(chat_id), Save::Now, |c| {
            if let Some(m) = c.messages.iter_mut().find(|m| m.id == mid) {
                if let Some(n) = m.permission_notice.as_mut() {
                    n.state = NoticeState::Dismissed;
                }
            }
        })
    }

    /* ----- Turni ----- */

    /// Invia un messaggio: lo aggiunge (subito su disco) e lancia il turno.
    pub fn send(
        self: &Arc<Self>,
        project: &ProjectRef,
        chat_id: &str,
        text: &str,
        sink: EventSink,
    ) -> CortexResult<String> {
        self.send_by(project, chat_id, text, sink, Starter::User)
    }

    /// T12: like `send`, with who started the turn (a bot through `cortex_send_to_chat`).
    pub fn send_by(
        self: &Arc<Self>,
        project: &ProjectRef,
        chat_id: &str,
        text: &str,
        sink: EventSink,
        by: Starter,
    ) -> CortexResult<String> {
        self.gate.check()?;
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(CortexError::InvalidData("Write a message.".into()));
        }
        let cid = up(chat_id);
        self.open(&project.id, &cid)?;
        self.check_session_free(&cid)?;
        if self.is_active(&cid) {
            return Err(CortexError::Conflict(
                "Claude is already answering in this chat.".into(),
            ));
        }
        self.refresh_workspace_state(&cid);
        if self
            .inner()
            .loaded
            .get(&cid)
            .is_some_and(|c| c.workspace_lost)
        {
            return Err(CortexError::Conflict("This chat's worktree no longer exists: switch to the main folder or pick another worktree.".into()));
        }
        let user_id = self.mutate(&cid, Save::Now, |c| {
            if !c.messages.iter().any(|m| m.role == Role::User) && c.title == DEFAULT_TITLE {
                c.title = Conversation::title_from(trimmed);
            }
            let m = Message::new(Role::User, trimmed, MessageStatus::Complete);
            let id = m.id.clone();
            c.messages.push(m);
            c.touch();
            id
        })?;
        self.launch(project, &cid, trimmed.to_string(), Some(user_id), sink, by)
    }

    /// «Riprova»: rilancia l'ultimo messaggio dell'utente senza duplicarlo (via l'errore).
    pub fn retry(
        self: &Arc<Self>,
        project: &ProjectRef,
        chat_id: &str,
        sink: EventSink,
    ) -> CortexResult<String> {
        self.gate.check()?;
        let cid = up(chat_id);
        let c = self.open(&project.id, &cid)?;
        self.check_session_free(&cid)?;
        if self.is_active(&cid) {
            return Err(CortexError::Conflict(
                "Claude is already answering in this chat.".into(),
            ));
        }
        let prompt = c
            .last_user_message()
            .map(|m| m.text.clone())
            .ok_or_else(|| CortexError::InvalidData("No message to send again.".into()))?;
        self.mutate(&cid, Save::Now, |c| {
            while c.messages.last().is_some_and(|m| m.failure.is_some()) {
                c.messages.pop();
            }
        })?;
        self.refresh_workspace_state(&cid);
        self.launch(project, &cid, prompt, None, sink, Starter::User)
    }

    /// «Riparti con un riassunto»: nuova sessione di Claude e, davanti all'ultimo messaggio, il
    /// riassunto locale degli scambi precedenti.
    pub fn restart_with_summary(
        self: &Arc<Self>,
        project: &ProjectRef,
        chat_id: &str,
        sink: EventSink,
    ) -> CortexResult<Option<String>> {
        self.gate.check()?;
        let cid = up(chat_id);
        self.open(&project.id, &cid)?;
        self.check_session_free(&cid)?;
        if self.is_active(&cid) {
            return Err(CortexError::Conflict(
                "Claude is already answering in this chat.".into(),
            ));
        }
        let prompt = self.mutate(&cid, Save::Now, |c| {
            while c.messages.last().is_some_and(|m| m.failure.is_some()) {
                c.messages.pop();
            }
            c.claude_session_id = None;
            c.session_started = false;
            c.last_turn_directory = None;
            c.resume_summary_pending = true;
            c.messages.push(Message::system(
                "New Claude session with a summary of the latest exchanges (built by Cortex, without a model).",
            ));
            c.last_user_message().map(|m| m.text.clone())
        })?;
        match prompt {
            Some(p) => self
                .launch(project, &cid, p, None, sink, Starter::User)
                .map(Some),
            None => Ok(None),
        }
    }

    /// «Consenti»: aggiunge alla chat (e con `Project` ai predefiniti del progetto, che valgono
    /// per le chat nuove) e, se il riquadro è l'ultimo e ogni rifiuto è coperto, rilancia
    /// l'ultimo messaggio (`--resume`, stesso id di sessione).
    #[allow(clippy::too_many_arguments)]
    pub fn allow_denied(
        self: &Arc<Self>,
        project: &ProjectRef,
        chat_id: &str,
        notice_id: &str,
        grant: PermissionGrant,
        scope: GrantScope,
        confirm_main_folder_write: bool,
        sink: EventSink,
    ) -> CortexResult<Option<String>> {
        self.gate.check()?;
        let cid = up(chat_id);
        let mid = up(notice_id);
        let c = self.open(&project.id, &cid)?;
        self.check_session_free(&cid)?;
        // Come `set_mode` (e come la conferma della UI Swift): Modifica sulla cartella principale
        // solo con una conferma esplicita.
        if grant == PermissionGrant::EditMode && c.workspace.is_main() && !confirm_main_folder_write
        {
            return Err(CortexError::Conflict(
                "Switching to Edit on the main project folder needs a confirmation.".into(),
            ));
        }
        let mut perms = c.permissions.clone();
        let mut rules = vec![];
        match &grant {
            PermissionGrant::Rule { rule } => {
                let rule = rule.trim().to_string();
                if let Some(i) = permissions::issue(&rule) {
                    return Err(CortexError::InvalidData(format!("{rule}: {i}")));
                }
                perms = perms.adding(&rule);
                rules.push(rule);
            }
            PermissionGrant::ProjectServers => perms.project_servers = true,
            PermissionGrant::EditMode => {}
        }
        let issues = perms.issues();
        if !issues.is_empty() {
            return Err(CortexError::InvalidData(issues.join(" ")));
        }
        self.stop(&cid);
        let label = grant.label();
        let resend = self.mutate(&cid, Save::Now, |c| {
            c.permissions = perms.clone();
            if grant == PermissionGrant::EditMode {
                c.mode = ChatMode::Edit;
            }
            let idx = c.messages.iter().position(|m| m.id == mid);
            if let Some(i) = idx {
                if let Some(n) = c.messages[i].permission_notice.as_mut() {
                    n.state = NoticeState::Allowed;
                    if !n.added.contains(&label) {
                        n.added.push(label.clone());
                    }
                }
            }
            c.touch();
            let latest = idx.is_some_and(|i| !c.messages[i + 1..].iter().any(|m| m.role == Role::User));
            let covered = idx
                .and_then(|i| c.messages[i].permission_notice.as_ref())
                .is_some_and(|n| n.denials.iter().all(|d| is_granted(d, &n.added)));
            let prompt = c.last_user_message().map(|m| m.text.clone());
            if latest && covered {
                if let Some(p) = prompt {
                    let added = idx
                        .and_then(|i| c.messages[i].permission_notice.as_mut())
                        .map(|n| {
                            n.state = NoticeState::Resent;
                            n.added.iter().map(|a| grant_display(a)).collect::<Vec<_>>().join(", ")
                        })
                        .unwrap_or_default();
                    c.messages.push(Message::system(format!(
                        "Permission added: {added}. Sending the last message again."
                    )));
                    return Some(format!("[Cortex note: permissions added in this chat: {added}. Try the request again.]\n\n{p}"));
                }
            }
            None
        })?;
        if scope == GrantScope::Project {
            let saved = {
                let mut d = self.defaults();
                let changed = d.add(
                    &project.id,
                    &rules,
                    grant == PermissionGrant::ProjectServers,
                );
                self.inner().defaults = Some(d.clone());
                changed.then_some(d)
            };
            if let Some(d) = saved {
                self.gate.check()?;
                d.save(&self.data_dir)?;
            }
        }
        match resend {
            Some(prompt) if !self.is_active(&cid) => self
                .launch(project, &cid, prompt, None, sink, Starter::User)
                .map(Some),
            _ => Ok(None),
        }
    }

    /// «Ferma»: SIGTERM al gruppo, SIGKILL dopo il timeout; il testo arrivato resta.
    pub fn stop(&self, chat_id: &str) {
        let s = self.inner().turns.get(&up(chat_id)).cloned();
        if let Some(s) = s {
            Self::stop_shared(&s);
        }
    }

    /// «Attendi»: toglie «bloccato?» e riarma il timer.
    pub fn continue_waiting(&self, chat_id: &str) {
        let s = self.inner().turns.get(&up(chat_id)).cloned();
        if let Some(s) = s {
            if let Some(tx) = s.tx.lock().ok().and_then(|g| g.clone()) {
                let _ = tx.send(RunMsg::ContinueWaiting);
            }
        }
    }

    /// Pid del processo del turno in corso (diagnostica e test).
    pub fn turn_pid(&self, chat_id: &str) -> Option<i32> {
        let s = self.inner().turns.get(&up(chat_id)).cloned()?;
        let c = s.control.lock().ok()?.clone()?;
        Some(c.pid())
    }

    pub fn lock_status(&self, path: &str) -> Option<LockOwner> {
        self.lock.holder(path)
    }

    /// Fallimento prima che il processo parta: messaggio d'errore, eventi, turno chiuso.
    fn fail_before_start(
        &self,
        cid: &str,
        pid: &str,
        lines: Vec<String>,
        kind: FailureKind,
        hint: Option<String>,
        sink: &EventSink,
    ) {
        self.inner().turns.remove(cid);
        let failure = Failure { lines, hint, kind };
        let mut m = Message::new(Role::System, failure.lines.join("\n"), MessageStatus::Error);
        m.failure = Some(failure.clone());
        let mid = m.id.clone();
        let _ = self.mutate(cid, Save::Now, |c| {
            c.messages.push(m);
            c.touch();
        });
        sink(ChatEvent::Failed {
            message_id: mid,
            failure,
        });
        sink(ChatEvent::Finished {
            status: TurnStatus::Failed,
        });
        self.notify_chats(pid);
    }

    fn launch(
        self: &Arc<Self>,
        project: &ProjectRef,
        cid: &str,
        prompt: String,
        user_message_id: Option<String>,
        sink: EventSink,
        by: Starter,
    ) -> CortexResult<String> {
        let pid = up(&project.id);
        let turn_id = new_id();
        let shared = Arc::new(TurnShared {
            turn_id: turn_id.clone(),
            control: Mutex::new(None),
            tx: Mutex::new(None),
            stop_requested: AtomicBool::new(false),
            interruption: Mutex::new(None),
        });
        let current = {
            let mut inner = self.inner();
            if inner.turns.contains_key(cid) {
                return Err(CortexError::Conflict(
                    "Claude is already answering in this chat.".into(),
                ));
            }
            let c = inner.loaded.get_mut(cid).ok_or_else(|| not_found("Chat"))?;
            // T10a: l'id si fissa qui, sotto il lock, così un terminale usa lo stesso.
            if c.claude_session_id.is_none() {
                c.claude_session_id = Some(uuid::Uuid::new_v4().to_string().to_lowercase());
            }
            let c = c.clone();
            inner.turns.insert(cid.into(), Arc::clone(&shared));
            Self::update_summary_locked(&mut inner, cid);
            c
        };
        self.notify_chats(&pid);
        let directory = Self::working_path(&current, project);
        let workdir = match &current.workspace.session_id {
            Some(_) => Workdir::of_workspace(&current.workspace, &project.root_path),
            None => Workdir::project(&directory),
        };
        let sink = self.observed(&pid, cid, &current.title, by, workdir, sink);
        let started = |ro: bool, owner: Option<LockOwner>| ChatEvent::TurnStarted {
            turn_id: turn_id.clone(),
            chat_id: cid.into(),
            read_only_because_locked: ro,
            lock_owner: owner,
            user_message_id: user_message_id.clone(),
        };

        // T10a: un solo proprietario vivo per sessione (un terminale può averla presa ora).
        let mut owner: Option<OwnerGuard> = None;
        if let (Some(sid), Some(reg)) = (&current.claude_session_id, self.owners()) {
            match reg.claim(sid, SessionOwner::chat(cid, &current.title)) {
                Ok(g) => owner = Some(g),
                Err(o) => {
                    sink(started(false, None));
                    self.fail_before_start(
                        cid,
                        &pid,
                        vec![format!(
                            "The Claude session is already open in {}.",
                            o.description()
                        )],
                        FailureKind::SessionInUse,
                        Some("Go back to the chat from the terminal, then “Retry”.".into()),
                        &sink,
                    );
                    return Ok(turn_id);
                }
            }
        }
        if current.workspace_lost {
            sink(started(false, None));
            let issue = sessions::workspace_issue(&self.data_dir, &current.workspace)
                .unwrap_or_else(|| "This chat's worktree no longer exists.".into());
            self.fail_before_start(
                cid,
                &pid,
                vec![issue],
                FailureKind::WorkspaceMissing,
                Some(stream::HINT_WORKSPACE_MISSING.into()),
                &sink,
            );
            return Ok(turn_id);
        }
        if !lock::is_dir(&directory) {
            sink(started(false, None));
            self.fail_before_start(
                cid,
                &pid,
                vec![format!("The working folder does not exist: {directory}")],
                FailureKind::WorkspaceMissing,
                Some(stream::HINT_WORKSPACE_MISSING.into()),
                &sink,
            );
            return Ok(turn_id);
        }
        let bin = match runner::resolve_claude(self.cfg.claude_bin.as_deref()) {
            Ok(b) => b,
            Err(searched) => {
                sink(started(false, None));
                self.fail_before_start(
                    cid,
                    &pid,
                    vec![format!("Claude Code not found: {searched}.")],
                    FailureKind::ClaudeNotFound,
                    Some(stream::HINT_CLAUDE_NOT_FOUND.into()),
                    &sink,
                );
                return Ok(turn_id);
            }
        };

        // Scrittura (Modifica o Bash): solo col lock; occupato → questo turno in sola lettura.
        let mut mode = current.mode;
        let mut perms = current.permissions.clone();
        let mut guard: Option<LockGuard> = None;
        let mut lock_holder: Option<String> = None;
        let mut locked_by: Option<LockOwner> = None;
        if mode.writes() || perms.writes() {
            match self
                .lock
                .acquire(&directory, LockOwner::chat(cid, &current.title))
            {
                Ok(g) => {
                    guard = Some(g);
                    lock_holder = Some("this chat".into());
                }
                Err(owner) => {
                    let without_bash = if perms.writes() { ", without Bash" } else { "" };
                    if mode.writes() {
                        mode = ChatMode::ReadOnly;
                    }
                    perms.bash = permissions::BashAccess::Off;
                    lock_holder = Some(owner.description());
                    let text = format!("Writing in this folder is taken {}: this turn starts read-only{without_bash}. When it frees up, the next turn writes again by itself.", owner.by_description());
                    let _ =
                        self.mutate(cid, Save::None, |c| c.messages.push(Message::system(text)));
                    locked_by = Some(owner);
                }
            }
        }
        sink(started(locked_by.is_some(), locked_by.clone()));

        let with_summary = current.resume_summary_pending && !current.session_started;
        let session_id = current
            .claude_session_id
            .clone()
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string().to_lowercase());
        let resume = current.session_started;
        let mut message = prompt;
        if with_summary {
            let last_user = current
                .messages
                .iter()
                .rposition(|m| m.role == Role::User)
                .unwrap_or(current.messages.len());
            message = summary::prompt_after(&message, &current.messages[..last_user]);
            let silent = summary::spans_without_text(&current.terminal_spans, &current.messages);
            if silent > 0 {
                message = format!("{}\n\n{message}", summary::spans_note(silent));
            }
        }
        if resume {
            if let Some(prev) = &current.last_turn_directory {
                if lock::key(prev) != lock::key(&directory) {
                    message = format!("[Cortex note: the working folder is now {directory}. Work here.]\n\n{message}");
                }
            }
        }
        let planner = self.planner.lock().ok().and_then(|g| g.clone());
        let mut env = self.cfg.env.clone();
        let mut plan_guard: Option<PlanGuard> = None;
        let planned = match planner {
            Some(plan) => plan(&TurnPlanRequest {
                chat_id: cid.into(),
                owner_id: pid.clone(),
                message: message.clone(),
                session_id: session_id.clone(),
                resume,
                directory: directory.clone(),
            })
            .map(|p| {
                env.extend(p.env);
                plan_guard = Some(p.guard);
                p.args
            }),
            None => {
                let known = self.known_mcp_servers(&current, &directory);
                runner::arguments(
                    &message,
                    &session_id,
                    resume,
                    mode,
                    &perms,
                    &known,
                    self.cfg.model.as_deref(),
                )
            }
        };
        let args = match planned {
            Ok(a) => a,
            Err(issues) => {
                drop(guard);
                self.fail_before_start(cid, &pid, issues, FailureKind::Launch, None, &sink);
                return Ok(turn_id);
            }
        };
        let running = match runner::spawn(&bin, &args, &directory, &env, self.cfg.kill_timeout) {
            Ok(r) => r,
            Err(e) => {
                drop(guard);
                let (kind, hint, line) = if e.kind() == std::io::ErrorKind::NotFound {
                    (
                        FailureKind::ClaudeNotFound,
                        Some(stream::HINT_CLAUDE_NOT_FOUND.to_string()),
                        format!("Claude Code not found: {}", bin.display()),
                    )
                } else {
                    (
                        FailureKind::Launch,
                        Some(
                            "Check that the Claude Code path is executable, then “Retry”."
                                .to_string(),
                        ),
                        format!("Claude Code failed to start: {e}"),
                    )
                };
                self.fail_before_start(cid, &pid, vec![line], kind, hint, &sink);
                return Ok(turn_id);
            }
        };
        if let Ok(mut g) = shared.control.lock() {
            *g = Some(Arc::clone(&running.control));
        }
        if let Ok(mut g) = shared.tx.lock() {
            *g = Some(running.tx.clone());
        }
        if shared.stop_requested.load(Ordering::SeqCst) {
            running.control.stop();
        }
        let previous: HashSet<String> = current.messages.iter().map(|m| m.id.clone()).collect();
        let redacted = summary::redacted_arguments(&args);
        let _ = self.mutate(cid, Save::Now, |c| {
            c.claude_session_id = Some(session_id.clone());
            c.turn_active = true;
            c.last_run = Some(ChatRunDiagnostics {
                arguments: redacted,
                working_directory: directory.clone(),
                started_at: now(),
                ended_at: None,
                exit_code: None,
                signal: None,
                stopped: false,
                killed: false,
                stderr_tail: vec![],
                lock_holder,
                unrecognized_lines: 0,
            });
            c.touch();
        });
        let me = Arc::clone(self);
        let ctx = TurnCtx {
            chat_id: cid.into(),
            project_id: pid,
            directory,
            previous,
            shared,
            _plan_guard: plan_guard,
            owner,
        };
        std::thread::Builder::new()
            .name(format!("turno-{cid}"))
            .spawn(move || me.run_turn(ctx, running, guard, sink))
            .map_err(|e| CortexError::io("turn thread not started", &e))?;
        Ok(turn_id)
    }

    fn run_turn(
        self: Arc<Self>,
        mut ctx: TurnCtx,
        running: Running,
        guard: Option<LockGuard>,
        sink: EventSink,
    ) {
        let cid = ctx.chat_id.clone();
        let inactivity = self.inactivity();
        let mut end = RunEnd::default();
        let mut last_activity = Instant::now();
        let mut stalled = false;
        let mut dirty = false;
        let mut last_save = Instant::now();
        let mut exited: Option<(Option<i32>, Option<i32>)> = None;
        let mut eof = false;
        let mut drain_deadline: Option<Instant> = None;
        let far = Duration::from_secs(3600);
        loop {
            if eof && exited.is_some() {
                break;
            }
            let now_i = Instant::now();
            if drain_deadline.is_some_and(|d| now_i >= d) {
                break;
            }
            let mut timeout = far;
            if !stalled {
                timeout =
                    timeout.min((last_activity + inactivity).saturating_duration_since(now_i));
            }
            if dirty {
                timeout = timeout
                    .min((last_save + self.cfg.save_interval).saturating_duration_since(now_i));
            }
            if let Some(d) = drain_deadline {
                timeout = timeout.min(d.saturating_duration_since(now_i));
            }
            match running.rx.recv_timeout(timeout) {
                Ok(RunMsg::Line(l)) => {
                    last_activity = Instant::now();
                    stalled = false;
                    if self.handle_line(&cid, &l, &mut end, &sink) {
                        dirty = true;
                    }
                }
                Ok(RunMsg::Eof) => eof = true,
                Ok(RunMsg::Exited { code, signal }) => {
                    exited = Some((code, signal));
                    if !eof {
                        drain_deadline = Some(Instant::now() + self.cfg.drain);
                    }
                }
                Ok(RunMsg::ContinueWaiting) => {
                    last_activity = Instant::now();
                    stalled = false;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            let now_i = Instant::now();
            if dirty && now_i.duration_since(last_save) >= self.cfg.save_interval {
                let _ = self.save_now(&cid);
                dirty = false;
                last_save = now_i;
            }
            if !stalled && exited.is_none() && now_i.duration_since(last_activity) >= inactivity {
                stalled = true;
                sink(ChatEvent::Stalled {
                    seconds: inactivity.as_secs(),
                });
            }
        }
        // Il processo può non essere ancora uscito (pipe chiusa ma processo vivo): si aspetta.
        if exited.is_none() {
            while let Ok(msg) = running.rx.recv() {
                if let RunMsg::Exited { code, signal } = msg {
                    exited = Some((code, signal));
                    break;
                }
            }
        }
        let (code, signal) = exited.unwrap_or((None, None));
        let (stopped, killed) = running.control.stopped_killed();
        end.process = stream::ProcessOutcome {
            exit_code: code,
            signal,
            stopped,
            killed,
        };
        // Rilascio del lock e della sessione: qualunque sia l'esito del processo.
        drop(guard);
        drop(ctx.owner.take());
        if let Ok(mut g) = ctx.shared.tx.lock() {
            *g = None;
        }
        self.finish(&mut ctx, end, &sink);
    }

    /// Una riga: `true` se la chat è cambiata (salvataggio differito).
    fn handle_line(&self, cid: &str, line: &str, end: &mut RunEnd, sink: &EventSink) -> bool {
        match stream::classify(line) {
            StreamLine::Events(events) => {
                end.saw_events = true;
                let mut changed = false;
                for e in events {
                    match &e {
                        StreamEvent::Result(r) => end.result = Some(r.clone()),
                        StreamEvent::RateLimited(r) => end.rate_limit = Some(r.clone()),
                        StreamEvent::ApiError { code, .. } => end.api_error = Some(code.clone()),
                        _ => {}
                    }
                    let out = self.mutate(cid, Save::None, |c| match &e {
                        StreamEvent::SessionStarted { id, model } => {
                            c.claude_session_id = Some(id.clone());
                            c.session_started = true;
                            c.resume_summary_pending = false;
                            if let Some(m) = model {
                                c.model = Some(m.clone());
                            }
                            vec![]
                        }
                        StreamEvent::Result(r) => {
                            if let (Some(sid), false) = (&r.session_id, r.is_error) {
                                c.claude_session_id = Some(sid.clone());
                            }
                            vec![]
                        }
                        StreamEvent::McpServers(servers) => {
                            for s in servers {
                                if !c.known_mcp_servers.contains(s) {
                                    c.known_mcp_servers.push(s.clone());
                                }
                            }
                            vec![]
                        }
                        StreamEvent::ApiError { .. } | StreamEvent::RateLimited(_) => vec![],
                        other => apply_event(other, &mut c.messages),
                    });
                    if let Ok(evs) = out {
                        changed = true;
                        for ev in evs {
                            sink(ev);
                        }
                    }
                }
                changed
            }
            StreamLine::Ignored | StreamLine::Empty => false,
            StreamLine::Malformed | StreamLine::Unknown => {
                end.unrecognized += 1;
                false
            }
            StreamLine::Plain => {
                end.plain_lines.push(line.to_string());
                if end.plain_lines.len() > stream::FAILURE_LINE_COUNT {
                    end.plain_lines.remove(0);
                }
                end.stderr_tail.push(line.to_string());
                if end.stderr_tail.len() > stream::STDERR_LINE_COUNT {
                    end.stderr_tail.remove(0);
                }
                false
            }
        }
    }

    fn finish(&self, ctx: &mut TurnCtx, end: RunEnd, sink: &EventSink) {
        let cid = ctx.chat_id.as_str();
        {
            let mut inner = self.inner();
            if inner
                .turns
                .get(cid)
                .is_some_and(|s| s.turn_id == ctx.shared.turn_id)
            {
                inner.turns.remove(cid);
            }
        }
        let dir_gone = !lock::is_dir(&ctx.directory);
        let interruption = ctx.shared.interruption.lock().ok().and_then(|g| g.clone());
        let failure = end.failure();
        let outcome = self.mutate(cid, Save::Now, |c| {
            let interrupted =
                end.process.stopped || failure.is_some() || interruption.is_some() || dir_gone;
            finish_turn(&mut c.messages, interrupted);
            let mut notice: Option<(String, PermissionNotice)> = None;
            let mut failed: Option<(String, Failure)> = None;
            let status;
            // Prima dell'esito: l'errore resta l'ultimo messaggio, con le sue azioni.
            if end.unrecognized >= stream::UNRECOGNIZED_WARNING_THRESHOLD {
                c.messages.push(Message::system(format!(
                    "Claude Code wrote {} malformed or unknown JSON lines: they were skipped.",
                    end.unrecognized
                )));
            }
            if let Some(reason) = &interruption {
                c.messages.push(Message::new(
                    Role::System,
                    reason.clone(),
                    MessageStatus::Interrupted,
                ));
                status = TurnStatus::Interrupted;
            } else if end.process.stopped {
                c.messages.push(Message::new(
                    Role::System,
                    "Interrupted.",
                    MessageStatus::Interrupted,
                ));
                status = TurnStatus::Stopped;
            } else if dir_gone {
                let mut lines = vec![format!(
                    "The working folder no longer exists: {}",
                    ctx.directory
                )];
                if let Some(f) = &failure {
                    lines.extend(f.lines.iter().take(stream::FAILURE_LINE_COUNT - 1).cloned());
                }
                let f = Failure {
                    lines,
                    hint: Some(stream::HINT_WORKSPACE_MISSING.into()),
                    kind: FailureKind::WorkspaceMissing,
                };
                let mut m = Message::new(Role::System, f.lines.join("\n"), MessageStatus::Error);
                m.failure = Some(f.clone());
                failed = Some((m.id.clone(), f));
                c.messages.push(m);
                status = TurnStatus::Failed;
            } else if let Some(f) = &failure {
                let mut m = Message::new(Role::System, f.lines.join("\n"), MessageStatus::Error);
                m.failure = Some(f.clone());
                failed = Some((m.id.clone(), f.clone()));
                c.messages.push(m);
                status = TurnStatus::Failed;
            } else {
                let new_messages: Vec<&Message> = c
                    .messages
                    .iter()
                    .filter(|m| !ctx.previous.contains(&m.id))
                    .collect();
                let result_denials = end
                    .result
                    .as_ref()
                    .map(|r| r.denials.clone())
                    .unwrap_or_default();
                let denials = turn_denials(&result_denials, &new_messages);
                if !denials.is_empty() {
                    let names = denials
                        .iter()
                        .map(|d| d.title())
                        .collect::<Vec<_>>()
                        .join(", ");
                    let n = PermissionNotice {
                        denials,
                        state: NoticeState::Pending,
                        added: vec![],
                    };
                    let mut m = Message::system(format!(
                        "Permissions denied: Claude could not use {names}."
                    ));
                    m.permission_notice = Some(n.clone());
                    notice = Some((m.id.clone(), n));
                    c.messages.push(m);
                }
                status = TurnStatus::Complete;
            }
            c.last_turn_directory = Some(ctx.directory.clone());
            if failure.as_ref().is_some_and(|f| {
                f.lines
                    .iter()
                    .any(|l| l.to_lowercase().contains("already in use"))
            }) {
                c.session_started = true;
            }
            c.turn_active = false;
            if let Some(run) = c.last_run.as_mut() {
                run.ended_at = Some(now());
                run.exit_code = end.process.exit_code;
                run.signal = end.process.signal;
                run.stopped = end.process.stopped;
                run.killed = end.process.killed;
                run.stderr_tail = end
                    .stderr_tail
                    .iter()
                    .map(|l| summary::redacted_text(l))
                    .collect();
                run.unrecognized_lines = end.unrecognized;
            }
            c.touch();
            (notice, failed, status)
        });
        // Se la scrittura non è riuscita (sola lettura) la memoria è comunque aggiornata.
        let (notice, failed, status) = outcome.unwrap_or_else(|_| {
            let status = if end.process.stopped {
                TurnStatus::Stopped
            } else if failure.is_some() {
                TurnStatus::Failed
            } else {
                TurnStatus::Complete
            };
            (None, None, status)
        });
        // L'ultima scrittura della chat è fatta: il planner libera ciò che teneva (il posto del
        // bot, il suo registro) prima di `Finished`, così il messaggio dopo non lo trova occupato.
        drop(ctx._plan_guard.take());
        if dir_gone {
            self.refresh_workspace_state(cid);
        }
        if let Some((message_id, notice)) = notice {
            sink(ChatEvent::PermissionDenied { message_id, notice });
        }
        if let Some((message_id, failure)) = failed {
            sink(ChatEvent::Failed {
                message_id,
                failure,
            });
        }
        sink(ChatEvent::Finished { status });
        self.notify_chats(&ctx.project_id);
    }

    /// All'uscita dall'app: ferma tutti i turni e aspetta (al massimo `limit`) che finiscano.
    pub fn stop_all(&self, limit: Duration) {
        let all: Vec<Arc<TurnShared>> = self.inner().turns.values().cloned().collect();
        for s in &all {
            Self::stop_shared(s);
        }
        let deadline = Instant::now() + limit;
        while self.active_count() > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

struct TurnCtx {
    chat_id: String,
    project_id: String,
    directory: String,
    previous: HashSet<String>,
    shared: Arc<TurnShared>,
    /// Ciò che il planner tiene vivo per il turno (server MCP dei bot, posto nella coda): si
    /// lascia andare a turno finito, dopo l'ultima scrittura della chat.
    _plan_guard: Option<PlanGuard>,
    /// T10a: la sessione di Claude è di questo turno finché il processo non esce.
    owner: Option<OwnerGuard>,
}
