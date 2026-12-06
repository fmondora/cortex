//! Compiti tra bot (spec bot §7): `<data>/tasks/<taskID>.json`, un file per compito.
//!
//! Ciclo di vita: `queued → running → done | failed`, `running ⇄ waitingUser`,
//! `queued → cancelled`. Limiti contro i cicli: nessun compito verso sé stessi, al massimo
//! [`MAX_CHAIN`] passaggi a catena dallo stesso compito originale (`parentTaskID`), e (nel runner)
//! al massimo un turno attivo per bot.

use crate::chat::model::{iso_secs, new_id, Date};
use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use crate::json_io;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub const TASKS_DIR: &str = "tasks";
pub const TASK_VERSION: i64 = 1;
pub const MAX_CHAIN: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PartyKind {
    Bot,
    User,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Party {
    pub kind: PartyKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

impl Party {
    pub fn bot(id: &str) -> Self {
        Party {
            kind: PartyKind::Bot,
            id: Some(id.to_uppercase()),
        }
    }
    pub fn user() -> Self {
        Party {
            kind: PartyKind::User,
            id: None,
        }
    }
    pub fn is_bot(&self, id: &str) -> bool {
        self.kind == PartyKind::Bot
            && self
                .id
                .as_deref()
                .is_some_and(|i| i.eq_ignore_ascii_case(id))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TaskStatus {
    Queued,
    Running,
    WaitingUser,
    Done,
    Failed,
    Cancelled,
}

impl TaskStatus {
    pub fn is_open(self) -> bool {
        matches!(
            self,
            TaskStatus::Queued | TaskStatus::Running | TaskStatus::WaitingUser
        )
    }
}

/// Le transizioni del diagramma di §7.
pub fn can_transition(from: TaskStatus, to: TaskStatus) -> bool {
    use TaskStatus::*;
    matches!(
        (from, to),
        (Queued, Running)
            | (Queued, Cancelled)
            | (Running, WaitingUser)
            | (WaitingUser, Running)
            | (Running, Done)
            | (Running, Failed)
    )
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskLink {
    pub kind: String,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub version: i64,
    pub id: String,
    pub from: Party,
    pub to: Party,
    pub title: String,
    pub body: String,
    #[serde(rename = "projectID", default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(
        rename = "parentTaskID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub parent_task_id: Option<String>,
    /// Passaggi a catena da questo compito al primo (il primo vale 1).
    #[serde(default = "one")]
    pub depth: u32,
    pub status: TaskStatus,
    #[serde(with = "iso_secs")]
    pub created_at: Date,
    #[serde(with = "iso_secs")]
    pub updated_at: Date,
    pub result: Option<String>,
    #[serde(default)]
    pub links: Vec<TaskLink>,
}

fn one() -> u32 {
    1
}

pub struct TaskStore {
    dir: PathBuf,
    gate: Arc<WriteGate>,
    lock: Mutex<()>,
}

fn now() -> Date {
    crate::bots::store::secs_now()
}

impl TaskStore {
    pub fn new(gate: Arc<WriteGate>) -> Arc<Self> {
        Arc::new(TaskStore {
            dir: gate.path().join(TASKS_DIR),
            gate,
            lock: Mutex::new(()),
        })
    }

    fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{}.json", id.to_uppercase()))
    }

    fn write(&self, t: &Task) -> CortexResult<()> {
        self.gate.check()?;
        std::fs::create_dir_all(&self.dir)
            .map_err(|e| CortexError::io("cartella dei compiti", &e))?;
        json_io::write_atomic(&self.path(&t.id), &json_io::to_swift_json_unescaped(t)?)
    }

    pub fn get(&self, id: &str) -> CortexResult<Task> {
        // L'id arriva anche dal modello (`cortex_task_reply`): solo UUID, mai un percorso.
        if !crate::chat::model::is_uuid(id) {
            return Err(CortexError::NotFound("Compito non trovato.".into()));
        }
        let bytes = std::fs::read(self.path(id))
            .map_err(|_| CortexError::NotFound("Compito non trovato.".into()))?;
        serde_json::from_slice(&bytes)
            .map_err(|e| CortexError::InvalidData(format!("compito: {e}")))
    }

    /// Tutti i compiti, dal più recente.
    pub fn list(&self) -> Vec<Task> {
        let mut v: Vec<Task> = std::fs::read_dir(&self.dir)
            .map(|it| {
                it.flatten()
                    .filter_map(|e| std::fs::read(e.path()).ok())
                    .filter_map(|b| serde_json::from_slice(&b).ok())
                    .collect()
            })
            .unwrap_or_default();
        v.sort_by(|a: &Task, b: &Task| b.created_at.cmp(&a.created_at).then(a.id.cmp(&b.id)));
        v
    }

    pub fn received(&self, bot_id: &str) -> Vec<Task> {
        self.list()
            .into_iter()
            .filter(|t| t.to.is_bot(bot_id))
            .collect()
    }

    pub fn sent(&self, bot_id: &str) -> Vec<Task> {
        self.list()
            .into_iter()
            .filter(|t| t.from.is_bot(bot_id))
            .collect()
    }

    /// Un compito nuovo (`cortex_handoff` o «Assegna a…»). Rifiuta i cicli.
    pub fn create(
        &self,
        from: Party,
        to_bot: &str,
        title: &str,
        body: &str,
        project_id: Option<&str>,
        parent: Option<&str>,
    ) -> CortexResult<Task> {
        let _one = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        if from.is_bot(to_bot) {
            return Err(CortexError::Conflict(
                "Un bot non può passare un compito a sé stesso.".into(),
            ));
        }
        let depth = match parent {
            Some(p) => self.get(p)?.depth + 1,
            None => 1,
        };
        if depth > MAX_CHAIN {
            return Err(CortexError::Conflict(format!(
                "Troppi passaggi a catena (al massimo {MAX_CHAIN} dallo stesso compito)."
            )));
        }
        let body = body.trim();
        if body.is_empty() {
            return Err(CortexError::InvalidData("Il compito non ha testo.".into()));
        }
        let title = if title.trim().is_empty() {
            crate::chat::model::Conversation::title_from(body)
        } else {
            title.trim().chars().take(80).collect()
        };
        let t = Task {
            version: TASK_VERSION,
            id: new_id(),
            from,
            to: Party::bot(to_bot),
            title,
            body: body.into(),
            project_id: project_id.map(str::to_uppercase),
            parent_task_id: parent.map(str::to_uppercase),
            depth,
            status: TaskStatus::Queued,
            created_at: now(),
            updated_at: now(),
            result: None,
            links: vec![],
        };
        self.write(&t)?;
        Ok(t)
    }

    /// Cambia stato (solo transizioni ammesse).
    pub fn transition(
        &self,
        id: &str,
        to: TaskStatus,
        result: Option<String>,
    ) -> CortexResult<Task> {
        let _one = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut t = self.get(id)?;
        if t.status == to {
            return Ok(t);
        }
        if !can_transition(t.status, to) {
            return Err(CortexError::Conflict(format!(
                "Il compito è «{:?}»: non può passare a «{:?}».",
                t.status, to
            )));
        }
        t.status = to;
        if result.is_some() {
            t.result = result;
        }
        t.updated_at = now();
        self.write(&t)?;
        Ok(t)
    }

    pub fn add_link(&self, id: &str, kind: &str, link_id: &str) -> CortexResult<()> {
        let _one = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut t = self.get(id)?;
        t.links.push(TaskLink {
            kind: kind.into(),
            id: link_id.into(),
        });
        t.updated_at = now();
        self.write(&t)
    }
}
