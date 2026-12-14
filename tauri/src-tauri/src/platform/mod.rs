//! Platform-specific code (I28, T27a): every Unix/macOS-only API Cortex uses lives behind these
//! modules, and no other file names `libc`, `std::os::unix`, `windows-sys` or a platform `cfg`.
//! The macOS side is the code that was in the callers, moved in unchanged (same syscalls, same order,
//! same error text, byte-identical argv). The Windows side may answer [`PlatformError::NotSupported`].
//!
//! - [`process`]: spawn in a group, soft and hard stop, exit observed without reaping, liveness.
//! - [`fs_safety`]: no-follow open, file identity, private folders and files, executable flag.
//! - [`paths`]: home, data folder, trash, single-instance lock.
//! - [`ipc`]: the local socket of a bot turn's MCP server.
//! - [`pasteboard`]: the system pasteboard (T32a: files pasted in a chat).
//! - [`update`]: the quarantine attribute and App Translocation (T35: updates of an ad-hoc build).

pub mod fs_safety;
pub mod ipc;
pub mod pasteboard;
pub mod paths;
pub mod process;
pub mod secrets;
pub mod ui;
pub mod update;

/// What a platform cannot do (yet).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformError {
    NotSupported,
}

impl std::fmt::Display for PlatformError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlatformError::NotSupported => f.write_str("not supported yet on Windows"),
        }
    }
}

impl std::error::Error for PlatformError {}

impl From<PlatformError> for std::io::Error {
    fn from(e: PlatformError) -> Self {
        std::io::Error::new(std::io::ErrorKind::Unsupported, e)
    }
}
