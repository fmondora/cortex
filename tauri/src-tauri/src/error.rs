//! Errori dei comandi: si serializzano come `{ "kind": "...", "message": "..." }`,
//! messaggi in italiano, mai segreti né contenuti di file.

use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CortexError {
    /// La cartella dati è in sola lettura (dati reali protetti, altra istanza, app Swift aperta).
    ReadOnly(String),
    /// Errore di lettura o scrittura su disco.
    Io(String),
    /// Un file esiste ma non ha il formato atteso.
    InvalidData(String),
    /// Il comando non è disponibile in questa modalità (es. `smoke_report` senza `CORTEX_SMOKE`).
    NotAvailable(String),
    /// Progetto, chat o riquadro inesistente.
    NotFound(String),
    /// Non ora: un turno in corso, una conferma che manca, uno spazio di lavoro sparito.
    Conflict(String),
    /// T10a: la sessione di Claude ha già un proprietario vivo (un turno di chat o un terminale).
    SessionBusy(String),
    /// T10a: il tetto dei terminali agente vivi è raggiunto e lavorano tutti.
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
