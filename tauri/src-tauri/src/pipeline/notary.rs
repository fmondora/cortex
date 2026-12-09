//! A run's notary log: `runs/<runId>/notary.jsonl`, one entry per line, each with the hash of the
//! previous one (`prevHash`) and its own (`hash` = SHA-256 of the entry without `hash`, in compact JSON
//! with the fields in a fixed order). The first entry has `prevHash` = 64 zeros.
//!
//! `verify` rereads the file and says where the chain breaks: an altered entry (the hash does not
//! match), removed or moved (`seq` or `prevHash` do not match), unreadable.

use crate::error::{CortexError, CortexResult};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const NOTARY_FILE: &str = "notary.jsonl";
pub const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotaryKind {
    /// The run starts, ends, stops.
    #[serde(rename = "giro")]
    Run,
    #[serde(rename = "passo")]
    Step,
    #[serde(rename = "cancello")]
    Gate,
    #[serde(rename = "sfida")]
    Challenge,
    /// A questions.md question that unblocks a step (answer or default).
    #[serde(rename = "domanda")]
    Question,
    /// «Where we are»: the run waits (a gate, a question).
    #[serde(rename = "dove")]
    Where,
}

/// A request accepted or rejected (a gate, an answer, a challenge).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    #[serde(rename = "accettata")]
    Accepted,
    #[serde(rename = "respinta")]
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotaryEntry {
    pub seq: u64,
    /// ISO 8601 to the millisecond.
    pub at: String,
    pub kind: NotaryKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    /// Outcome of the step or gate (`done`, `failed`, `approved`, `exit 0`…; runs before T13a have
    /// the Italian codes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
    /// Who: `you`, `agent X`, `bot <id>`, `command`, `timer`, `Cortex` (Italian before T13a).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    pub text: String,
    pub prev_hash: String,
    pub hash: String,
    /// The system state transition this entry records (T22e, optional: older entries have none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<StateMove>,
}

/// A system state transition: `from` the state left (none = not declared), `to` the state reached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateMove {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub to: String,
}

/// What is added: the rest (seq, time, chain) is set by the log.
#[derive(Debug, Clone, Default)]
pub struct Draft {
    pub kind: Option<NotaryKind>,
    pub node_id: Option<String>,
    pub outcome: Option<String>,
    pub verdict: Option<Verdict>,
    pub by: Option<String>,
    pub text: String,
    pub state: Option<StateMove>,
}

impl Draft {
    pub fn new(kind: NotaryKind, text: impl Into<String>) -> Self {
        Draft {
            kind: Some(kind),
            text: text.into(),
            ..Default::default()
        }
    }
    pub fn node(mut self, id: &str) -> Self {
        self.node_id = Some(id.into());
        self
    }
    pub fn outcome(mut self, o: &str) -> Self {
        self.outcome = Some(o.into());
        self
    }
    pub fn verdict(mut self, v: Verdict) -> Self {
        self.verdict = Some(v);
        self
    }
    pub fn by(mut self, b: &str) -> Self {
        self.by = Some(b.into());
        self
    }
    pub fn state(mut self, s: Option<StateMove>) -> Self {
        self.state = s;
        self
    }
}

/// The fields that go into the hash, in a fixed order (it does not depend on how the file is written).
#[derive(Serialize)]
struct Body<'a> {
    seq: u64,
    at: &'a str,
    kind: NotaryKind,
    node_id: &'a Option<String>,
    outcome: &'a Option<String>,
    verdict: &'a Option<Verdict>,
    by: &'a Option<String>,
    text: &'a str,
    prev_hash: &'a str,
    /// T22e: skipped when absent, so the hashes of older entries are unchanged.
    #[serde(skip_serializing_if = "no_state")]
    state: &'a Option<StateMove>,
}

fn no_state(s: &&Option<StateMove>) -> bool {
    s.is_none()
}

pub fn hash_of(e: &NotaryEntry) -> String {
    let body = Body {
        seq: e.seq,
        at: &e.at,
        kind: e.kind,
        node_id: &e.node_id,
        outcome: &e.outcome,
        verdict: &e.verdict,
        by: &e.by,
        text: &e.text,
        prev_hash: &e.prev_hash,
        state: &e.state,
    };
    let json = serde_json::to_vec(&body).unwrap_or_default();
    let digest = Sha256::digest(&json);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Who writes a run's log: keeps `seq` and the last hash (a single writer per run).
pub struct NotaryWriter {
    path: PathBuf,
    seq: u64,
    last: String,
    /// The entries written (for the run's view without rereading the file).
    pub entries: Vec<NotaryEntry>,
}

impl NotaryWriter {
    pub fn new(path: PathBuf) -> Self {
        NotaryWriter {
            path,
            seq: 0,
            last: GENESIS.into(),
            entries: vec![],
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Adds an entry (`append` + `fsync`). `at` = ISO 8601.
    pub fn append(&mut self, d: Draft, at: String) -> CortexResult<NotaryEntry> {
        let mut e = NotaryEntry {
            seq: self.seq + 1,
            at,
            kind: d.kind.unwrap_or(NotaryKind::Step),
            node_id: d.node_id,
            outcome: d.outcome,
            verdict: d.verdict,
            by: d.by,
            text: d.text,
            prev_hash: self.last.clone(),
            hash: String::new(),
            state: d.state,
        };
        e.hash = hash_of(&e);
        let mut line = serde_json::to_vec(&e)
            .map_err(|err| CortexError::InvalidData(format!("notary entry: {err}")))?;
        line.push(b'\n');
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|err| CortexError::io("notary log", &err))?;
        f.write_all(&line)
            .and_then(|_| f.sync_data())
            .map_err(|err| CortexError::io("notary log", &err))?;
        self.seq = e.seq;
        self.last = e.hash.clone();
        self.entries.push(e.clone());
        Ok(e)
    }
}

/// Outcome of the chain check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotaryCheck {
    pub ok: bool,
    pub entries: u64,
    /// Number (from 1) of the first entry that does not match.
    pub broken_at: Option<u64>,
    pub problem: Option<String>,
}

/// The last entry written by Cortex, kept outside the repo (in the app's data): the chain alone does
/// not see a complete rewrite (hashes recomputed) nor a cut of the last entries; the anchor does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Anchor {
    pub seq: u64,
    pub hash: String,
}

/// Compares the chain's outcome with the anchor. `None` = no anchor for this run (run made elsewhere
/// or before the anchors): the chain matches, but it says so.
pub fn with_anchor(
    check: NotaryCheck,
    entries: &[NotaryEntry],
    anchor: Option<&Anchor>,
) -> NotaryCheck {
    if !check.ok {
        return check;
    }
    let Some(a) = anchor else {
        return NotaryCheck {
            problem: Some(
                "No anchor in Cortex for this run: the chain adds up, but a complete rewrite would not show."
                    .into(),
            ),
            ..check
        };
    };
    match entries.last() {
        Some(last) if last.seq == a.seq && last.hash == a.hash => check,
        _ => NotaryCheck {
            ok: false,
            entries: check.entries,
            broken_at: Some(a.seq.min(check.entries + 1).max(1)),
            problem: Some(format!(
                "The log does not match the anchor Cortex keeps outside the repo (entry {}): it was rewritten or cut.",
                a.seq
            )),
        },
    }
}

/// The readable entries (broken ones are skipped: `verify` is there to see them).
pub fn read(path: &Path) -> Vec<NotaryEntry> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

pub fn verify(path: &Path) -> NotaryCheck {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return NotaryCheck {
                ok: true,
                entries: 0,
                broken_at: None,
                problem: None,
            }
        }
        Err(e) => {
            return NotaryCheck {
                ok: false,
                entries: 0,
                broken_at: Some(1),
                problem: Some(format!("Log unreadable: {e}")),
            }
        }
    };
    verify_text(&text)
}

pub fn verify_text(text: &str) -> NotaryCheck {
    let mut prev = GENESIS.to_string();
    let mut n = 0u64;
    let broken = |n: u64, p: String| NotaryCheck {
        ok: false,
        entries: n.saturating_sub(1),
        broken_at: Some(n),
        problem: Some(p),
    };
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        n += 1;
        let e: NotaryEntry = match serde_json::from_str(line) {
            Ok(e) => e,
            Err(_) => return broken(n, format!("Entry {n} is unreadable.")),
        };
        if e.seq != n {
            return broken(
                n,
                format!(
                    "Entry {n} carries the number {}: an entry was removed, added or moved.",
                    e.seq
                ),
            );
        }
        if e.prev_hash != prev {
            return broken(
                n,
                format!("Entry {n} does not link to the previous one: the chain was changed."),
            );
        }
        if hash_of(&e) != e.hash {
            return broken(
                n,
                format!("Entry {n} was altered: its hash does not add up."),
            );
        }
        prev = e.hash;
    }
    NotaryCheck {
        ok: true,
        entries: n,
        broken_at: None,
        problem: None,
    }
}
