//! Agents (T2): `agents.json` registry, detection in the login shell PATH, dangerous flags refused
//! as in Swift.

pub mod detect;
pub mod launch;
pub mod provider;
pub mod store;

pub use provider::{AgentKind, AgentProvider};
pub use store::{AgentCommand, AgentInfo, AgentStore, AgentsConfig};
