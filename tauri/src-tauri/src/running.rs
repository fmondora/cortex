//! Registro di ciò che gira adesso (piano §5.4, «In esecuzione ora»): turni delle chat, terminali
//! con un agente, agenti delle Sessioni; da T5 e T7 anche bot e pipeline (i tipi ci sono già).
//! Per ogni voce: **chi l'ha avviata**, da quando, e come fermarla (`stop`). Solo in memoria: dopo
//! un riavvio non gira più niente. Ogni cambio chiama `on_changed` (evento `running-changed`).

use crate::chat::model::{iso_ms, Date};
use crate::error::{CortexError, CortexResult};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RunningKind {
    ChatTurn,
    Terminal,
    Session,
    Bot,
    Pipeline,
}

impl RunningKind {
    pub fn id(self) -> &'static str {
        match self {
            RunningKind::ChatTurn => "chatTurn",
            RunningKind::Terminal => "terminal",
            RunningKind::Session => "session",
            RunningKind::Bot => "bot",
            RunningKind::Pipeline => "pipeline",
        }
    }
}

/// Chi l'ha avviato: tu (`user`), una chat, un terminale, un orario, un bot, un altro agente.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Starter {
    User,
    Chat {
        id: String,
    },
    Terminal {
        id: String,
    },
    Schedule,
    Bot {
        id: String,
    },
    Agent {
        id: String,
    },
    /// T7: un giro di pipeline (un bot che fa un passo).
    Pipeline {
        id: String,
    },
}

impl Starter {
    /// Come lo dice la spec (e il proprietario di un lock): `user`, `chat <id>`, `bot <id>`…
    pub fn label(&self) -> String {
        match self {
            Starter::User => "user".into(),
            Starter::Chat { id } => format!("chat {id}"),
            Starter::Terminal { id } => format!("terminal {id}"),
            Starter::Schedule => "schedule".into(),
            Starter::Bot { id } => format!("bot {id}"),
            Starter::Agent { id } => format!("agent {id}"),
            Starter::Pipeline { id } => format!("pipeline {id}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningItem {
    /// `<kind>:<sourceId>`: una voce per cosa (un turno per chat, un processo per terminale…).
    pub id: String,
    pub kind: RunningKind,
    /// Id della chat, del terminale, della Sessione, del bot, della pipeline.
    pub source_id: String,
    pub project_id: Option<String>,
    pub bot_id: Option<String>,
    pub title: String,
    pub started_by: Starter,
    #[serde(with = "iso_ms")]
    pub started_at: Date,
}

impl RunningItem {
    pub fn new(
        kind: RunningKind,
        source_id: &str,
        project_id: Option<&str>,
        title: &str,
        started_by: Starter,
    ) -> Self {
        RunningItem {
            id: running_id(kind, source_id),
            kind,
            source_id: source_id.into(),
            project_id: project_id.map(str::to_uppercase),
            bot_id: None,
            title: title.into(),
            started_by,
            started_at: crate::chat::model::now(),
        }
    }
}

pub fn running_id(kind: RunningKind, source_id: &str) -> String {
    format!("{}:{}", kind.id(), source_id)
}

/// Come si ferma una voce: lo fornisce chi la registra (con un `Weak` sul suo store).
pub type Stopper = Arc<dyn Fn() + Send + Sync>;
pub type OnChanged = Arc<dyn Fn() + Send + Sync>;

/// Una voce finita, con l'ora di fine: i «Giri recenti» della mappa degli agenti (T6). Solo in
/// memoria, le ultime [`RECENT_LIMIT`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishedItem {
    pub item: RunningItem,
    #[serde(with = "iso_ms")]
    pub ended_at: Date,
}

pub const RECENT_LIMIT: usize = 200;

#[derive(Default)]
pub struct RunningRegistry {
    items: Mutex<Vec<(RunningItem, Stopper)>>,
    recent: Mutex<std::collections::VecDeque<FinishedItem>>,
    on_changed: Mutex<Option<OnChanged>>,
}

impl RunningRegistry {
    pub fn new() -> Arc<Self> {
        Arc::new(RunningRegistry::default())
    }

    pub fn set_on_changed(&self, f: OnChanged) {
        *self.on_changed.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    fn items(&self) -> MutexGuard<'_, Vec<(RunningItem, Stopper)>> {
        self.items.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn changed(&self) {
        let f = self.on_changed.lock().ok().and_then(|g| g.clone());
        if let Some(f) = f {
            f();
        }
    }

    /// Registra (o sostituisce, stesso id) una cosa che parte adesso.
    pub fn start(&self, item: RunningItem, stopper: Stopper) {
        {
            let mut items = self.items();
            items.retain(|(i, _)| i.id != item.id);
            items.push((item, stopper));
        }
        self.changed();
    }

    /// È finita (da sola, fermata, fallita). Nessun effetto se non c'era.
    pub fn finish(&self, id: &str) {
        let removed: Vec<RunningItem> = {
            let mut items = self.items();
            let (gone, keep): (Vec<_>, Vec<_>) = items.drain(..).partition(|(i, _)| i.id == id);
            *items = keep;
            gone.into_iter().map(|(i, _)| i).collect()
        };
        if removed.is_empty() {
            return;
        }
        {
            let mut recent = self.recent.lock().unwrap_or_else(|e| e.into_inner());
            for item in removed {
                recent.push_front(FinishedItem {
                    item,
                    ended_at: crate::chat::model::now(),
                });
            }
            recent.truncate(RECENT_LIMIT);
        }
        self.changed();
    }

    /// Le voci finite in questa sessione dell'app, dalla più recente.
    pub fn recent(&self) -> Vec<FinishedItem> {
        self.recent
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .cloned()
            .collect()
    }

    /// Dalla più vecchia.
    pub fn list(&self) -> Vec<RunningItem> {
        let mut list: Vec<RunningItem> = self.items().iter().map(|(i, _)| i.clone()).collect();
        // Stabile: a parità di millisecondo resta l'ordine di avvio.
        list.sort_by_key(|i| i.started_at);
        list
    }

    pub fn get(&self, id: &str) -> Option<RunningItem> {
        self.items()
            .iter()
            .find(|(i, _)| i.id == id)
            .map(|(i, _)| i.clone())
    }

    pub fn count(&self) -> usize {
        self.items().len()
    }

    /// «Ferma»: chiede a chi la fa girare di fermarla. La voce sparisce quando finisce davvero
    /// (`finish` della sorgente), non qui.
    pub fn stop(&self, id: &str) -> CortexResult<()> {
        let stopper = self
            .items()
            .iter()
            .find(|(i, _)| i.id == id)
            .map(|(_, s)| Arc::clone(s))
            .ok_or_else(|| CortexError::NotFound("Non è più in esecuzione.".into()))?;
        stopper();
        Ok(())
    }
}
