//! Terminali (T2): shell di login e agenti in un PTY, accanto alla chat. Formati Swift.

pub mod activity;
pub mod command;
pub mod model;
pub mod shell_integration;
pub mod store;

pub use model::{TerminalProgram, TerminalRecord, TerminalSettings};
pub use store::{TerminalInfo, TerminalStatus, TerminalStore};

/// ⇧Invio nel terminale: ESC + CR (a capo senza inviare in Claude Code, come Swift). La vista lo
/// manda con `write_terminal`; la stessa sequenza è definita in `src/terminal/keys.ts`.
pub const SHIFT_ENTER: &[u8] = b"\x1b\r";
