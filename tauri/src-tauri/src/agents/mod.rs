//! Agenti (T2): registro `agents.json`, rilevamento nel PATH della shell di login, rifiuto dei flag
//! pericolosi come Swift.

pub mod detect;
pub mod provider;
pub mod store;

pub use provider::{AgentKind, AgentProvider};
pub use store::{AgentCommand, AgentInfo, AgentStore, AgentsConfig};
