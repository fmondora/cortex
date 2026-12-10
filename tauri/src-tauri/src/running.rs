//! Registry of what is running now (plan §5.4, «Running now»): chat turns, terminals with an agent,
//! Session agents; since T5 and T7 also bots and pipelines (the types are already there).
//! For each entry: **who started it**, since when, and how to stop it (`stop`). In memory only: after
//! a restart nothing is running. Every change calls `on_changed` (event `running-changed`).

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
    /// T28a (I29): a declared check (`.cortex/checks.json`) a bot runs in an area or a Session.
    Check,
}

impl RunningKind {
    pub fn id(self) -> &'static str {
        match self {
            RunningKind::ChatTurn => "chatTurn",
            RunningKind::Terminal => "terminal",
            RunningKind::Session => "session",
            RunningKind::Bot => "bot",
            RunningKind::Pipeline => "pipeline",
            RunningKind::Check => "check",
        }
    }
}

/// Who started it: you (`user`), a chat, a terminal, a schedule, a bot, another agent.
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
    /// T7: a pipeline run (a bot doing a step).
    Pipeline {
        id: String,
    },
}

impl Starter {
    /// As the spec says it (and a lock's owner): `user`, `chat <id>`, `bot <id>`…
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

/// Where a running item works (T12): the project folder or a Session worktree `cortex/<slug>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorkdirKind {
    Project,
    Session,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workdir {
    pub kind: WorkdirKind,
    pub path: String,
    /// Only for `session`: the `<slug>` of the branch `cortex/<slug>`.
    pub session_slug: Option<String>,
}

impl Workdir {
    pub fn project(path: &str) -> Self {
        Workdir {
            kind: WorkdirKind::Project,
            path: path.into(),
            session_slug: None,
        }
    }

    pub fn session(path: &str, slug: &str) -> Self {
        Workdir {
            kind: WorkdirKind::Session,
            path: path.into(),
            session_slug: Some(slug.into()),
        }
    }

    /// From a chat/terminal workspace: a Session worktree (the slug is the folder name, see
    /// `sessions::worktree::worktree_path`) or the project folder.
    pub fn of_workspace(ws: &crate::chat::model::ChatWorkspace, root: &str) -> Self {
        match (&ws.path, ws.is_main()) {
            (Some(p), false) => {
                let slug = std::path::Path::new(p)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Workdir::session(p, &slug)
            }
            _ => Workdir::project(root),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningItem {
    /// `<kind>:<sourceId>`: one entry per thing (one turn per chat, one process per terminal…).
    pub id: String,
    pub kind: RunningKind,
    /// Id of the chat, the terminal, the Session, the bot, the pipeline.
    pub source_id: String,
    pub project_id: Option<String>,
    pub bot_id: Option<String>,
    pub title: String,
    pub started_by: Starter,
    /// T12: who started it, by name (bot name, chat title, «Release, step 3», «9:00»). `None` only
    /// for `user`; a source that no longer exists gets a generic label («a bot»), never an id.
    #[serde(default)]
    pub started_by_name: Option<String>,
    /// T12: where it works (`None` for a bot turn, which runs in the bot folder).
    #[serde(default)]
    pub workdir: Option<Workdir>,
    /// The pipeline node behind a `Starter::Pipeline` (for «step N»). Not sent to the UI.
    #[serde(skip)]
    pub step: Option<String>,
    #[serde(with = "iso_ms")]
    pub started_at: Date,
}

/// T20c (I1): a title never repeats its program: «Claude Code · Claude Code» becomes «Claude Code»
/// (parts equal ignoring case are kept once, in order); «T10 review · Claude Code» stays.
pub fn running_title(title: &str) -> String {
    let mut out: Vec<&str> = vec![];
    for p in title.split(" · ").map(str::trim).filter(|p| !p.is_empty()) {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(p)) {
            out.push(p);
        }
    }
    out.join(" · ")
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
            title: running_title(title),
            started_by,
            started_by_name: None,
            workdir: None,
            step: None,
            started_at: crate::chat::model::now(),
        }
    }

    pub fn with_workdir(mut self, w: Option<Workdir>) -> Self {
        self.workdir = w;
        self
    }

    /// A name known by whoever starts it (a schedule time, a chat title): the namer of the
    /// registry can still refresh it when listing.
    pub fn with_name(mut self, name: Option<String>) -> Self {
        self.started_by_name = name.filter(|n| !n.trim().is_empty());
        self
    }

    pub fn with_step(mut self, step: Option<String>) -> Self {
        self.step = step;
        self
    }
}

impl Starter {
    /// What the UI says when the source is gone: never an id.
    pub fn generic_name(&self) -> Option<&'static str> {
        match self {
            Starter::User => None,
            Starter::Chat { .. } => Some("a chat"),
            Starter::Terminal { .. } => Some("a terminal"),
            Starter::Schedule => Some("a schedule"),
            Starter::Bot { .. } => Some("a bot"),
            Starter::Agent { .. } => Some("an agent"),
            Starter::Pipeline { .. } => Some("a pipeline"),
        }
    }
}

/// Resolves the display name behind a starter id (bot name, chat title, pipeline name and step)
/// when the list is read. Installed by the app ([`RunningRegistry::set_namer`]).
pub type Namer = Arc<dyn Fn(&RunningItem) -> Option<String> + Send + Sync>;

/// A five-field cron as a time of day when it is one («0 9 * * 1-5» → «9:00»), else the cron.
pub fn schedule_name(cron: &str) -> String {
    let f: Vec<&str> = cron.split_whitespace().collect();
    if f.len() == 5 {
        if let (Ok(m), Ok(h)) = (f[0].parse::<u32>(), f[1].parse::<u32>()) {
            if m < 60 && h < 24 {
                return format!("{h}:{m:02}");
            }
        }
    }
    cron.trim().to_string()
}

pub fn running_id(kind: RunningKind, source_id: &str) -> String {
    format!("{}:{}", kind.id(), source_id)
}

/// How an entry is stopped: provided by whoever registers it (with a `Weak` on its store).
pub type Stopper = Arc<dyn Fn() + Send + Sync>;
pub type OnChanged = Arc<dyn Fn() + Send + Sync>;

/// A finished entry, with its end time: the «Recent runs» of the agents map (T6). In memory only,
/// the last [`RECENT_LIMIT`].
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
    namer: Mutex<Option<Namer>>,
}

impl RunningRegistry {
    pub fn new() -> Arc<Self> {
        Arc::new(RunningRegistry::default())
    }

    pub fn set_on_changed(&self, f: OnChanged) {
        *self.on_changed.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    pub fn set_namer(&self, f: Namer) {
        *self.namer.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    /// The name behind the starter, resolved now: the namer first (current name), then the one
    /// given at start, then a generic label. Called outside the items lock.
    fn named(&self, mut item: RunningItem) -> RunningItem {
        if item.started_by == Starter::User {
            item.started_by_name = None;
            return item;
        }
        let namer = self.namer.lock().ok().and_then(|g| g.clone());
        if let Some(n) = namer
            .and_then(|f| f(&item))
            .filter(|n| !n.trim().is_empty())
        {
            item.started_by_name = Some(n);
        }
        if item.started_by_name.is_none() {
            item.started_by_name = item.started_by.generic_name().map(String::from);
        }
        item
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

    /// Registers (or replaces, same id) something starting now.
    pub fn start(&self, item: RunningItem, stopper: Stopper) {
        // Names are resolved when listing, never here: a source may call this under its own lock
        // (a pipeline run), and the namer reads the sources.
        {
            let mut items = self.items();
            items.retain(|(i, _)| i.id != item.id);
            items.push((item, stopper));
        }
        self.changed();
    }

    /// It finished (on its own, stopped, failed). No effect if it was not there.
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

    /// The entries finished in this app session, most recent first.
    pub fn recent(&self) -> Vec<FinishedItem> {
        let list: Vec<FinishedItem> = self
            .recent
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .cloned()
            .collect();
        list.into_iter()
            .map(|f| FinishedItem {
                item: self.named(f.item),
                ended_at: f.ended_at,
            })
            .collect()
    }

    /// Oldest first.
    pub fn list(&self) -> Vec<RunningItem> {
        let list: Vec<RunningItem> = self.items().iter().map(|(i, _)| i.clone()).collect();
        let mut list: Vec<RunningItem> = list.into_iter().map(|i| self.named(i)).collect();
        // Stable: on equal milliseconds the start order stays.
        list.sort_by_key(|i| i.started_at);
        list
    }

    pub fn get(&self, id: &str) -> Option<RunningItem> {
        let item = self
            .items()
            .iter()
            .find(|(i, _)| i.id == id)
            .map(|(i, _)| i.clone());
        item.map(|i| self.named(i))
    }

    pub fn count(&self) -> usize {
        self.items().len()
    }

    /// «Stop»: asks whoever runs it to stop it. The entry disappears when it really finishes
    /// (`finish` of the source), not here.
    pub fn stop(&self, id: &str) -> CortexResult<()> {
        let stopper = self
            .items()
            .iter()
            .find(|(i, _)| i.id == id)
            .map(|(_, s)| Arc::clone(s))
            .ok_or_else(|| CortexError::NotFound("It is no longer running.".into()))?;
        stopper();
        Ok(())
    }
}
