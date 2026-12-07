//! T19a: read-only snapshots of knowledge items that are not files: an MCP server's test result and
//! an Ask answer. A Knowledge tab can hold one (`mcpResult`, `askAnswer`); the snapshot keeps what was
//! seen, when and from where, so the tab survives a restart. «Refresh» re-runs the test (MCP, after the
//! same confirmation as «Test connection») or asks the question again (Ask, a new turn), and the
//! snapshot is rewritten under the same id.
//!
//! One file per snapshot, `<data>/knowledge-snapshots/<UUID>.json` (new folder, additive; nothing
//! else reads it). Atomic writes; an unreadable file goes to a backup beside it. A snapshot belongs to
//! one place (area id, or `bot:<UUID>`): another place cannot read or delete it. The UI deletes a
//! snapshot when no tab holds it any more.

use crate::agentic::mcp_probe::McpProbe;
use crate::chat::model::iso_secs;
use crate::error::{CortexError, CortexResult};
use crate::json_io;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const SNAPSHOTS_DIR: &str = "knowledge-snapshots";
pub const SNAPSHOT_VERSION: u32 = 1;
/// Bounds on what a snapshot keeps (an answer is text, not a dump).
pub const MAX_TEXT: usize = 256 * 1024;
pub const MAX_TITLE: usize = 200;
const MAX_TOOLS: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SnapshotKind {
    McpResult,
    AskAnswer,
}

/// What «Test connection» answered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpResultBody {
    /// The registry entry that was tested.
    pub entry_id: String,
    pub ok: bool,
    #[serde(default)]
    pub server_name: Option<String>,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub read_only_tools: Vec<String>,
    pub message: String,
    #[serde(default)]
    pub elapsed_ms: f64,
}

/// One Ask question and its answer (with its `cortex:` citations, as written).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AskAnswerBody {
    /// The Ask chat the answer came from (a refresh asks again there).
    pub chat_id: String,
    pub question: String,
    pub answer: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeSnapshot {
    pub version: u32,
    /// Uppercase UUID, the file's name.
    pub id: String,
    pub kind: SnapshotKind,
    /// The place it belongs to: an area id, or `bot:<UUID>`.
    pub project_id: String,
    pub title: String,
    /// Where it came from, in words (the MCP server's name, «Ask»).
    pub source: String,
    /// When it was taken (ISO 8601, to the second).
    pub taken_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp: Option<McpResultBody>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<AskAnswerBody>,
}

/// What the UI sends: no id for a new snapshot, the old one to rewrite it (Refresh).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotInput {
    #[serde(default)]
    pub id: Option<String>,
    pub kind: SnapshotKind,
    pub project_id: String,
    pub title: String,
    pub source: String,
    #[serde(default)]
    pub mcp: Option<McpResultBody>,
    #[serde(default)]
    pub ask: Option<AskAnswerBody>,
}

pub fn dir(data: &Path) -> PathBuf {
    data.join(SNAPSHOTS_DIR)
}

fn bad(msg: &str) -> CortexError {
    CortexError::InvalidData(msg.into())
}

/// The canonical id (uppercase UUID) or an error.
fn canonical_id(id: &str) -> CortexResult<String> {
    if crate::chat::model::is_uuid(id) {
        Ok(id.to_uppercase())
    } else {
        Err(bad("Invalid snapshot id."))
    }
}

/// An area id or `bot:<UUID>`, canonical (uppercase UUID).
fn canonical_place(place: &str) -> CortexResult<String> {
    if let Some(bot) = crate::bots::place_bot_id(place) {
        return Ok(crate::bots::place_id(&bot));
    }
    if crate::chat::model::is_uuid(place) {
        return Ok(place.to_uppercase());
    }
    Err(bad("Unknown place for a snapshot."))
}

fn same_place(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

pub fn path_for(data: &Path, id: &str) -> CortexResult<PathBuf> {
    Ok(dir(data).join(format!("{}.json", canonical_id(id)?)))
}

/// Cut to `max` bytes on a character boundary.
fn clip(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

fn one_line(s: &str, max: usize) -> String {
    clip(&s.split_whitespace().collect::<Vec<_>>().join(" "), max)
}

/// Checks and bounds the input; the kind and its body must agree.
fn checked(input: SnapshotInput, id: String, now: String) -> CortexResult<KnowledgeSnapshot> {
    let project_id = canonical_place(&input.project_id)?;
    let (mcp, ask) = match input.kind {
        SnapshotKind::McpResult => {
            let m = input
                .mcp
                .ok_or_else(|| bad("An MCP result snapshot needs its result."))?;
            if m.entry_id.trim().is_empty() || m.entry_id.len() > 1024 {
                return Err(bad("Invalid MCP entry in the snapshot."));
            }
            let tools = |v: Vec<String>| -> Vec<String> {
                v.into_iter()
                    .take(MAX_TOOLS)
                    .map(|t| one_line(&t, 200))
                    .collect()
            };
            let body = McpResultBody {
                entry_id: m.entry_id,
                ok: m.ok,
                server_name: m.server_name.map(|n| one_line(&n, MAX_TITLE)),
                tools: tools(m.tools),
                read_only_tools: tools(m.read_only_tools),
                message: clip(&m.message, 4096),
                // A tenth of a millisecond: short decimals read back to the same value.
                elapsed_ms: if m.elapsed_ms.is_finite() && m.elapsed_ms >= 0.0 {
                    (m.elapsed_ms * 10.0).round() / 10.0
                } else {
                    0.0
                },
            };
            (Some(body), None)
        }
        SnapshotKind::AskAnswer => {
            let a = input
                .ask
                .ok_or_else(|| bad("An Ask answer snapshot needs its answer."))?;
            if !crate::chat::model::is_uuid(&a.chat_id) {
                return Err(bad("Invalid Ask chat in the snapshot."));
            }
            if a.question.trim().is_empty() {
                return Err(bad("An Ask answer snapshot needs its question."));
            }
            let body = AskAnswerBody {
                chat_id: a.chat_id.to_uppercase(),
                question: clip(&a.question, MAX_TEXT),
                answer: clip(&a.answer, MAX_TEXT),
            };
            (None, Some(body))
        }
    };
    let title = one_line(&input.title, MAX_TITLE);
    Ok(KnowledgeSnapshot {
        version: SNAPSHOT_VERSION,
        id,
        kind: input.kind,
        project_id,
        title: if title.is_empty() {
            "Snapshot".into()
        } else {
            title
        },
        source: one_line(&input.source, MAX_TITLE),
        taken_at: now,
        mcp,
        ask,
    })
}

/// Writes a new snapshot, or rewrites one of the same place (Refresh: same id, new time).
pub fn save(data: &Path, input: SnapshotInput) -> CortexResult<KnowledgeSnapshot> {
    let id = match input.id.as_deref() {
        Some(id) => {
            let id = canonical_id(id)?;
            // Rewriting needs the same place (never another area's snapshot).
            if let Some(old) = read_raw(data, &id)? {
                if !same_place(&old.project_id, &input.project_id) {
                    return Err(CortexError::NotFound("Snapshot not found.".into()));
                }
            }
            id
        }
        None => uuid::Uuid::new_v4().to_string().to_uppercase(),
    };
    let snap = checked(input, id, iso_secs::format(&chrono::Utc::now()))?;
    std::fs::create_dir_all(dir(data))
        .map_err(|e| CortexError::io("creating the snapshots folder failed", &e))?;
    json_io::write_json_atomic(&path_for(data, &snap.id)?, &snap)?;
    Ok(snap)
}

/// The file as it is: `None` if there is none; an unreadable one is moved to a backup (when
/// writable) and counts as gone.
fn read_raw(data: &Path, id: &str) -> CortexResult<Option<KnowledgeSnapshot>> {
    let path = path_for(data, id)?;
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(CortexError::io("reading the snapshot failed", &e)),
    };
    match serde_json::from_slice::<KnowledgeSnapshot>(&bytes) {
        Ok(s) if s.version <= SNAPSHOT_VERSION && s.id.eq_ignore_ascii_case(id) => Ok(Some(s)),
        _ => {
            let _ = json_io::move_to_backup(&path);
            Ok(None)
        }
    }
}

/// A place's snapshot.
pub fn read(data: &Path, place: &str, id: &str) -> CortexResult<KnowledgeSnapshot> {
    match read_raw(data, id)? {
        Some(s) if same_place(&s.project_id, place) => Ok(s),
        _ => Err(CortexError::NotFound("Snapshot not found.".into())),
    }
}

/// Removes a place's snapshot (no tab holds it any more). Missing: nothing to do.
pub fn delete(data: &Path, place: &str, id: &str) -> CortexResult<()> {
    match read_raw(data, id)? {
        Some(s) if same_place(&s.project_id, place) => std::fs::remove_file(path_for(data, id)?)
            .map_err(|e| CortexError::io("removing the snapshot failed", &e)),
        Some(_) => Err(CortexError::NotFound("Snapshot not found.".into())),
        None => Ok(()),
    }
}

/// The snapshot input for a test result (`source`: the entry's name).
pub fn mcp_input(
    place: &str,
    entry_id: &str,
    name: &str,
    probe: &McpProbe,
    id: Option<String>,
) -> SnapshotInput {
    SnapshotInput {
        id,
        kind: SnapshotKind::McpResult,
        project_id: place.to_string(),
        title: format!("{name} · test result"),
        source: name.to_string(),
        mcp: Some(McpResultBody {
            entry_id: entry_id.to_string(),
            ok: probe.ok,
            server_name: probe.server_name.clone(),
            tools: probe.tools.clone(),
            read_only_tools: probe.read_only_tools.clone(),
            message: probe.message.clone(),
            elapsed_ms: probe.elapsed_ms,
        }),
        ask: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
    const B: &str = "6BA7B810-9DAD-11D1-80B4-00C04FD430C8";
    const CHAT: &str = "11111111-2222-4333-8444-555555555555";

    fn ask(place: &str, id: Option<String>, answer: &str) -> SnapshotInput {
        SnapshotInput {
            id,
            kind: SnapshotKind::AskAnswer,
            project_id: place.into(),
            title: "What is \n the plan?".into(),
            source: "Ask".into(),
            mcp: None,
            ask: Some(AskAnswerBody {
                chat_id: CHAT.to_lowercase(),
                question: "What is the plan?".into(),
                answer: answer.into(),
            }),
        }
    }

    #[test]
    fn save_read_rewrite_delete() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        let s = save(data, ask(A, None, "First [1](cortex:x)")).unwrap();
        assert_eq!(s.id, s.id.to_uppercase());
        assert_eq!(s.title, "What is the plan?");
        assert_eq!(s.ask.as_ref().unwrap().chat_id, CHAT);
        assert!(iso_secs::parse(&s.taken_at).is_some());
        assert!(path_for(data, &s.id).unwrap().is_file());
        assert_eq!(read(data, &A.to_lowercase(), &s.id).unwrap(), s);
        // Another place sees nothing and cannot rewrite or delete it.
        assert!(read(data, B, &s.id).is_err());
        assert!(save(data, ask(B, Some(s.id.clone()), "x")).is_err());
        assert!(delete(data, B, &s.id).is_err());
        // Refresh: same id, new answer.
        let s2 = save(data, ask(A, Some(s.id.to_lowercase()), "Second")).unwrap();
        assert_eq!(s2.id, s.id);
        assert_eq!(read(data, A, &s.id).unwrap().ask.unwrap().answer, "Second");
        delete(data, A, &s.id).unwrap();
        assert!(read(data, A, &s.id).is_err());
        delete(data, A, &s.id).unwrap();
    }

    #[test]
    fn kind_and_body_must_agree_and_ids_are_checked() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        let mut i = ask(A, None, "x");
        i.kind = SnapshotKind::McpResult;
        assert!(save(data, i).is_err());
        assert!(save(data, ask("not-a-place", None, "x")).is_err());
        assert!(save(data, ask(A, Some("../../etc".into()), "x")).is_err());
        assert!(read(data, A, "../x").is_err());
        let mut q = ask(A, None, "x");
        q.ask.as_mut().unwrap().question = "  ".into();
        assert!(save(data, q).is_err());
    }

    #[test]
    fn an_unreadable_snapshot_goes_to_a_backup() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        let s = save(data, ask(A, None, "x")).unwrap();
        let p = path_for(data, &s.id).unwrap();
        std::fs::write(&p, b"{ not json").unwrap();
        assert!(read(data, A, &s.id).is_err());
        assert!(!p.exists());
        let backups = std::fs::read_dir(dir(data)).unwrap().count();
        assert_eq!(backups, 1, "the unreadable file is kept as a backup");
    }

    #[test]
    fn long_text_is_bounded() {
        let tmp = tempfile::tempdir().unwrap();
        let s = save(tmp.path(), ask(A, None, &"é".repeat(MAX_TEXT))).unwrap();
        assert!(s.ask.unwrap().answer.len() <= MAX_TEXT);
    }
}
