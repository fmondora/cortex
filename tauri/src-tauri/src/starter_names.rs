//! T12: the names behind the starters of «Running» (bot name, chat title, pipeline name and
//! step), resolved in Rust when the list is read, so a renamed bot shows its new name and a
//! deleted one falls back to a generic label (see `running::Starter::generic_name`).

use crate::bots::store::BotStore;
use crate::chat::store::ChatStore;
use crate::pipeline::run::Engine;
use crate::running::{Namer, RunningItem, Starter};
use std::sync::{Arc, Weak};

/// The app's namer. Weak references: the registry outlives nothing it names.
pub fn namer(
    bots: &Arc<BotStore>,
    chats: &Arc<ChatStore>,
    pipelines: Option<&Arc<Engine>>,
) -> Namer {
    let bots: Weak<BotStore> = Arc::downgrade(bots);
    let chats: Weak<ChatStore> = Arc::downgrade(chats);
    let pipelines: Option<Weak<Engine>> = pipelines.map(Arc::downgrade);
    Arc::new(move |item: &RunningItem| match &item.started_by {
        Starter::Bot { id } => bots.upgrade()?.get(id).ok().map(|b| b.name),
        Starter::Chat { id } => chats.upgrade()?.summary(id).map(|s| s.title),
        Starter::Pipeline { id } => pipelines
            .as_ref()?
            .upgrade()?
            .starter_name(id, item.step.as_deref()),
        // Schedules carry their time from the start; terminals and agents have no name source.
        Starter::Schedule | Starter::Terminal { .. } | Starter::Agent { .. } | Starter::User => {
            None
        }
    })
}
