//! SOUL.md: local history (`.history/SOUL/<n>.md`) and edit proposals from the chat («from now on …»,
//! or the old `d’ora in poi …` → a rule under «Rules from the chat», shown as a diff, Apply or Discard).
//!
//! Every write of SOUL.md (from the form, from the Files tab editor, from Apply, from Restore) first
//! saves the current version in the history: no version is lost.

use super::model::SOUL_FILE;
use super::store::{
    BotStore, LEGACY_RULES_EMPTY, LEGACY_RULES_HEADING, RULES_EMPTY, RULES_HEADING,
};
use crate::chat::model::{iso_secs, Date};
use crate::error::{CortexError, CortexResult};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const PROPOSAL_FILE: &str = "proposta.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoulVersion {
    pub n: u32,
    /// When it was replaced (mtime of the history file).
    pub saved_at: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiffKind {
    Ctx,
    Add,
    Del,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    pub kind: DiffKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoulProposal {
    pub rule: String,
    /// The SOUL.md it started from: if it changed meanwhile, Apply recomputes it.
    pub base: String,
    pub next: String,
    pub diff: Vec<DiffLine>,
    #[serde(with = "iso_secs")]
    pub created_at: Date,
}

fn history_dir(dir: &Path) -> PathBuf {
    dir.join(".history").join("SOUL")
}

/// The saved versions, newest first.
pub fn history(dir: &Path) -> Vec<SoulVersion> {
    let mut v: Vec<SoulVersion> = std::fs::read_dir(history_dir(dir))
        .map(|it| {
            it.flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let n: u32 = name.strip_suffix(".md")?.parse().ok()?;
                    let m = e.metadata().ok()?;
                    let t: chrono::DateTime<chrono::Utc> = m.modified().ok()?.into();
                    Some(SoulVersion {
                        n,
                        saved_at: iso_secs::format(&t),
                        bytes: m.len(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|x| std::cmp::Reverse(x.n));
    v
}

pub fn read_version(dir: &Path, n: u32) -> CortexResult<String> {
    std::fs::read_to_string(history_dir(dir).join(format!("{n}.md")))
        .map_err(|_| CortexError::NotFound("SOUL.md version not found.".into()))
}

/// Saves the current SOUL.md as a new history version (if it exists and is not equal to the last
/// saved one). Returns the number, if it saved.
pub fn snapshot(store: &BotStore, dir: &Path) -> CortexResult<Option<u32>> {
    let Ok(current) = std::fs::read_to_string(dir.join(SOUL_FILE)) else {
        return Ok(None);
    };
    let versions = history(dir);
    if let Some(last) = versions.first() {
        if read_version(dir, last.n).is_ok_and(|t| t == current) {
            return Ok(None);
        }
    }
    let n = versions.first().map(|v| v.n + 1).unwrap_or(1);
    store.write_text(&history_dir(dir).join(format!("{n}.md")), &current)?;
    Ok(Some(n))
}

/// Writes SOUL.md saving the current version first.
pub fn write(store: &BotStore, dir: &Path, text: &str) -> CortexResult<()> {
    snapshot(store, dir)?;
    store.write_text(&dir.join(SOUL_FILE), text)
}

/// «Restore»: version `n` becomes SOUL.md again (the current one goes into the history).
pub fn restore(store: &BotStore, dir: &Path, n: u32) -> CortexResult<String> {
    let text = read_version(dir, n)?;
    write(store, dir, &text)?;
    Ok(text)
}

/* ---------- «From now on …» ---------- */

/// Italian markers stay: bots keep understanding the rules written in Italian.
const MARKERS: [&str; 11] = [
    "from now on",
    "from now onwards",
    "d'ora in poi",
    "d’ora in poi",
    "dora in poi",
    "d'ora in avanti",
    "d’ora in avanti",
    "da ora in poi",
    "da adesso in poi",
    "da oggi in poi",
    "d'ora innanzi",
];

/// The rule inside a «from now on …» (or `d’ora in poi …`), or `None`.
pub fn rule_from(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let (at, len) = MARKERS
        .iter()
        .filter_map(|m| lower.find(m).map(|i| (i, m.len())))
        .min_by_key(|(i, _)| *i)?;
    // `to_lowercase` may change lengths only outside ASCII: it is redone on the original text.
    let after = text.get(at + len..).unwrap_or("");
    let before = text.get(..at).unwrap_or("");
    let picked = if after
        .trim_matches(|c: char| c.is_whitespace() || ",:;–—-".contains(c))
        .is_empty()
    {
        before
    } else {
        after
    };
    let mut r = picked
        .trim_start_matches(|c: char| c.is_whitespace() || ",:;–—-".contains(c))
        .trim()
        .trim_end_matches(|c: char| c.is_whitespace() || ".!…,;:".contains(c))
        .to_string();
    for p in ["please", "per favore", "per piacere", "ti prego di"] {
        if r.to_lowercase().starts_with(p) {
            let rest = &r[p.len()..];
            if rest.starts_with(|c: char| c.is_whitespace() || c == ',') {
                r = rest
                    .trim_start_matches(|c: char| c.is_whitespace() || c == ',')
                    .to_string();
            }
        }
    }
    let mut chars = r.chars();
    let first = chars.next()?;
    Some(format!("{}{}.", first.to_uppercase(), chars.as_str()))
}

/// Where the rule goes in SOUL.md, and the small diff to show.
pub fn rule_diff(soul: &str, rule: &str) -> (String, Vec<DiffLine>) {
    let line = format!("- {rule}");
    let d = |kind, text: &str| DiffLine {
        kind,
        text: text.to_string(),
    };
    let trimmed = soul.trim_end();
    let rows: Vec<&str> = trimmed.split('\n').collect();
    let Some(h) = rows
        .iter()
        .position(|r| r.trim() == RULES_HEADING || r.trim() == LEGACY_RULES_HEADING)
    else {
        let last = rows
            .iter()
            .rev()
            .find(|r| !r.trim().is_empty())
            .copied()
            .unwrap_or("");
        return (
            format!("{trimmed}\n\n{RULES_HEADING}\n\n{line}\n"),
            vec![
                d(DiffKind::Ctx, last),
                d(DiffKind::Add, ""),
                d(DiffKind::Add, RULES_HEADING),
                d(DiffKind::Add, ""),
                d(DiffKind::Add, &line),
            ],
        );
    };
    let end = rows
        .iter()
        .enumerate()
        .position(|(i, r)| i > h && r.starts_with("## "))
        .unwrap_or(rows.len());
    if let Some(ph) = (h + 1..end)
        .find(|&i| rows[i].trim() == RULES_EMPTY || rows[i].trim() == LEGACY_RULES_EMPTY)
    {
        let mut next: Vec<String> = rows.iter().map(|s| s.to_string()).collect();
        let empty = rows[ph].trim().to_string();
        next[ph] = line.clone();
        return (
            format!("{}\n", next.join("\n")),
            vec![
                d(DiffKind::Ctx, rows[h].trim()),
                d(DiffKind::Ctx, ""),
                d(DiffKind::Del, &empty),
                d(DiffKind::Add, &line),
            ],
        );
    }
    let mut last = end - 1;
    while last > h && rows[last].trim().is_empty() {
        last -= 1;
    }
    let mut next: Vec<String> = rows.iter().map(|s| s.to_string()).collect();
    next.insert(last + 1, line.clone());
    let mut diff = vec![];
    if last > h + 1 {
        diff.push(d(DiffKind::Ctx, rows[last - 1]));
    }
    diff.push(d(DiffKind::Ctx, rows[last]));
    diff.push(d(DiffKind::Add, &line));
    (format!("{}\n", next.join("\n")), diff)
}

fn proposal_path(dir: &Path) -> PathBuf {
    history_dir(dir).join(PROPOSAL_FILE)
}

pub fn proposal(dir: &Path) -> Option<SoulProposal> {
    std::fs::read(proposal_path(dir))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
}

/// From the user's chat message: if it contains a rule, prepares (or replaces) the proposal.
/// The «From now on …» proposal for a message the user sent in the bot's chat: none for an
/// `@cortex` message, which is for Cortex, not for the bot (review N3).
pub fn propose_from_chat_message(
    store: &BotStore,
    dir: &Path,
    text: &str,
) -> CortexResult<Option<SoulProposal>> {
    if crate::cortex_agent::is_cortex_message(text) {
        return Ok(None);
    }
    propose_from_message(store, dir, text)
}

pub fn propose_from_message(
    store: &BotStore,
    dir: &Path,
    text: &str,
) -> CortexResult<Option<SoulProposal>> {
    let Some(rule) = rule_from(text) else {
        return Ok(None);
    };
    let base = std::fs::read_to_string(dir.join(SOUL_FILE)).unwrap_or_default();
    let (next, diff) = rule_diff(&base, &rule);
    let p = SoulProposal {
        rule,
        base,
        next,
        diff,
        created_at: super::store::secs_now(),
    };
    store.write_text(
        &proposal_path(dir),
        &String::from_utf8_lossy(&crate::json_io::to_swift_json_unescaped(&p)?),
    )?;
    Ok(Some(p))
}

/// «Apply»: the rule goes into SOUL.md (recomputed on the current SOUL.md, if it changed) and the
/// previous version goes into the history.
pub fn apply_proposal(store: &BotStore, dir: &Path) -> CortexResult<String> {
    let p = proposal(dir).ok_or_else(|| CortexError::NotFound("No proposal to apply.".into()))?;
    let current = std::fs::read_to_string(dir.join(SOUL_FILE)).unwrap_or_default();
    let next = if current == p.base {
        p.next
    } else {
        rule_diff(&current, &p.rule).0
    };
    write(store, dir, &next)?;
    discard_proposal(store, dir)?;
    Ok(next)
}

pub fn discard_proposal(store: &BotStore, dir: &Path) -> CortexResult<()> {
    store.gate().check()?;
    match std::fs::remove_file(proposal_path(dir)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(CortexError::io("proposal", &e)),
    }
}
