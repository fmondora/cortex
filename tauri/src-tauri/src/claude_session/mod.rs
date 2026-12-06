//! T10a: the Claude session under a chat and a terminal.
//!
//! - `owner`: who keeps a Claude session alive (a chat turn or a terminal), one at a time.
//! - `hooks`: the `--settings` file of Claude terminals, the `cortex-hook` script and the captured turns.
//! - `compat`: the outcomes of step zero (what the real CLI supports), switchable in a single place.
//! - `theme` (T10b): Claude's theme in the `--settings` file (`light-ansi` / `dark-ansi`).

pub mod compat;
pub mod hooks;
pub mod owner;
pub mod theme;

pub use owner::{OwnerChanged, OwnerGuard, OwnerRegistry, SessionOwner};
