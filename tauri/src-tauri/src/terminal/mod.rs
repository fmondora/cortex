//! Terminals (T2): login shell and agents in a PTY, next to the chat. Swift formats.

pub mod activity;
pub mod brains;
pub mod command;
pub mod model;
pub mod shell_integration;
pub mod store;

pub use model::{TerminalProgram, TerminalRecord, TerminalSettings};
pub use store::{TerminalInfo, TerminalStatus, TerminalStore};

/// ⇧Enter in the terminal: ESC + CR (newline without sending in Claude Code, like Swift). The view
/// sends it with `write_terminal`; the same sequence is defined in `src/terminal/keys.ts`.
pub const SHIFT_ENTER: &[u8] = b"\x1b\r";
