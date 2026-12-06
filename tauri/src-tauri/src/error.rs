//! Command errors: serialized as `{ "kind": "...", "message": "..." }`, messages in English, never
//! secrets nor file contents.

use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CortexError {
    /// The data folder is read-only (protected real data, another instance, Swift app open).
    ReadOnly(String),
    /// Read or write error on disk.
    Io(String),
    /// A file exists but does not have the expected format.
    InvalidData(String),
    /// The command is not available in this mode (e.g. `smoke_report` without `CORTEX_SMOKE`).
    NotAvailable(String),
    /// Nonexistent project, chat or box.
    NotFound(String),
    /// Not now: a running turn, a missing confirmation, a vanished workspace.
    Conflict(String),
    /// T10a: the Claude session already has a live owner (a chat turn or a terminal).
    SessionBusy(String),
    /// T10a: the cap on live agent terminals is reached and all of them are working.
    AgentLimit(String),
}

impl CortexError {
    pub fn kind(&self) -> &'static str {
        match self {
            CortexError::ReadOnly(_) => "readOnly",
            CortexError::Io(_) => "io",
            CortexError::InvalidData(_) => "invalidData",
            CortexError::NotAvailable(_) => "notAvailable",
            CortexError::NotFound(_) => "notFound",
            CortexError::Conflict(_) => "conflict",
            CortexError::SessionBusy(_) => "sessionBusy",
            CortexError::AgentLimit(_) => "agentLimit",
        }
    }

    pub fn message(&self) -> &str {
        match self {
            CortexError::ReadOnly(m)
            | CortexError::Io(m)
            | CortexError::InvalidData(m)
            | CortexError::NotAvailable(m)
            | CortexError::NotFound(m)
            | CortexError::Conflict(m)
            | CortexError::SessionBusy(m)
            | CortexError::AgentLimit(m) => m,
        }
    }

    pub fn io(context: &str, err: &std::io::Error) -> Self {
        CortexError::Io(format!("{context}: {err}"))
    }
}

impl fmt::Display for CortexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for CortexError {}

impl Serialize for CortexError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut s = serializer.serialize_struct("CortexError", 2)?;
        s.serialize_field("kind", self.kind())?;
        s.serialize_field("message", self.message())?;
        s.end()
    }
}

impl<'de> serde::Deserialize<'de> for CortexError {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        struct Raw {
            kind: String,
            message: String,
        }
        let raw = Raw::deserialize(d)?;
        Ok(match raw.kind.as_str() {
            "readOnly" => CortexError::ReadOnly(raw.message),
            "io" => CortexError::Io(raw.message),
            "invalidData" => CortexError::InvalidData(raw.message),
            "notAvailable" => CortexError::NotAvailable(raw.message),
            "notFound" => CortexError::NotFound(raw.message),
            "conflict" => CortexError::Conflict(raw.message),
            "sessionBusy" => CortexError::SessionBusy(raw.message),
            "agentLimit" => CortexError::AgentLimit(raw.message),
            other => {
                return Err(serde::de::Error::unknown_variant(
                    other,
                    &[
                        "readOnly",
                        "io",
                        "invalidData",
                        "notAvailable",
                        "notFound",
                        "conflict",
                        "sessionBusy",
                        "agentLimit",
                    ],
                ))
            }
        })
    }
}

pub type CortexResult<T> = Result<T, CortexError>;
