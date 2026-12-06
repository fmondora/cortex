//! T10a: la sessione di Claude sotto una chat e un terminale.
//!
//! - `owner`: chi tiene viva una sessione di Claude (un turno di chat o un terminale), uno alla volta.
//! - `hooks`: il file `--settings` dei terminali Claude, lo script `cortex-hook` e i turni catturati.
//! - `compat`: gli esiti del passo zero (che cosa regge il CLI vero), commutabili in un punto solo.
//! - `theme` (T10b): il tema di Claude nel file `--settings` (`light-ansi` / `dark-ansi`).

pub mod compat;
pub mod hooks;
pub mod owner;
pub mod theme;

pub use owner::{OwnerChanged, OwnerGuard, OwnerRegistry, SessionOwner};
