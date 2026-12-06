//! The Sessions model, identical on disk to `WorktreeSession.swift` (`sessions.json`, version 2,
//! `.iso8601` dates to the second, upper-case UUIDs, sorted keys, `/` written `\/`).

use crate::agents::AgentKind;
use crate::chat::model::{iso_secs, uuid_str, Date};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionStatus {
    Running,
    /// Ready for review: the user's turn.
    Waiting,
    /// Merged into the base branch.
    Completed,
    /// The agent exited with a non-zero code (or did not start).
    Failed,
    /// Stopped by the user, or the app closed while it was running.
    Interrupted,
}

impl SessionStatus {
    pub fn label(self) -> &'static str {
        match self {
            SessionStatus::Running => "Running",
            SessionStatus::Waiting => "Waiting for you",
            SessionStatus::Completed => "Completed",
            SessionStatus::Failed => "Error",
            SessionStatus::Interrupted => "Interrupted",
        }
    }

    pub fn needs_user(self) -> bool {
        matches!(
            self,
            SessionStatus::Waiting | SessionStatus::Failed | SessionStatus::Interrupted
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub prompt: String,
    pub is_follow_up: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "iso_secs::opt"
    )]
    pub started_at: Option<Date>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "iso_secs::opt"
    )]
    pub ended_at: Option<Date>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signal: Option<i32>,
}

/// The Session's agent: a turn-based conversation (the first turn is the task).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentRun {
    pub provider: AgentKind,
    pub provider_name: String,
    pub prompt: String,
    /// `<data>/logs/<session-id>.log` (all the turns appended).
    pub log_path: String,
    /// Never empty.
    pub turns: Vec<Turn>,
}

impl AgentRun {
    pub fn new(provider: AgentKind, provider_name: &str, prompt: &str, log_path: &str) -> Self {
        AgentRun {
            provider,
            provider_name: provider_name.into(),
            prompt: prompt.into(),
            log_path: log_path.into(),
            turns: vec![Turn {
                prompt: prompt.into(),
                is_follow_up: false,
                started_at: None,
                ended_at: None,
                exit_code: None,
                signal: None,
            }],
        }
    }

    pub fn last_turn(&self) -> &Turn {
        self.turns.last().expect("at least one turn")
    }

    pub fn last_turn_mut(&mut self) -> &mut Turn {
        self.turns.last_mut().expect("at least one turn")
    }
}

/// Like Swift's `encode(to:)`: the turns plus the last one's outcome at the top level (for earlier
/// builds), with `encodeIfPresent`.
impl Serialize for AgentRun {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let last = self.last_turn();
        let mut m = s.serialize_map(None)?;
        m.serialize_entry("provider", &self.provider)?;
        m.serialize_entry("providerName", &self.provider_name)?;
        m.serialize_entry("prompt", &self.prompt)?;
        m.serialize_entry("logPath", &self.log_path)?;
        m.serialize_entry("turns", &self.turns)?;
        if let Some(c) = last.exit_code {
            m.serialize_entry("exitCode", &c)?;
        }
        if let Some(c) = last.signal {
            m.serialize_entry("signal", &c)?;
        }
        if let Some(d) = &last.started_at {
            m.serialize_entry("startedAt", &iso_secs::format(d))?;
        }
        if let Some(d) = &last.ended_at {
            m.serialize_entry("endedAt", &iso_secs::format(d))?;
        }
        m.end()
    }
}

impl<'de> Deserialize<'de> for AgentRun {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Raw {
            provider: AgentKind,
            provider_name: String,
            prompt: String,
            log_path: String,
            #[serde(default)]
            turns: Option<Vec<Turn>>,
            #[serde(default)]
            exit_code: Option<i32>,
            #[serde(default)]
            signal: Option<i32>,
            #[serde(default, with = "iso_secs::opt")]
            started_at: Option<Date>,
            #[serde(default, with = "iso_secs::opt")]
            ended_at: Option<Date>,
        }
        let r = Raw::deserialize(d)?;
        let turns = match r.turns {
            Some(t) if !t.is_empty() => t,
            _ => vec![Turn {
                prompt: r.prompt.clone(),
                is_follow_up: false,
                started_at: r.started_at,
                ended_at: r.ended_at,
                exit_code: r.exit_code,
                signal: r.signal,
            }],
        };
        Ok(AgentRun {
            provider: r.provider,
            provider_name: r.provider_name,
            prompt: r.prompt,
            log_path: r.log_path,
            turns,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeSession {
    #[serde(deserialize_with = "uuid_str::deserialize")]
    pub id: String,
    #[serde(rename = "projectID", deserialize_with = "uuid_str::deserialize")]
    pub project_id: String,
    pub title: String,
    pub slug: String,
    /// `cortex/<slug>`.
    pub branch: String,
    /// Branch it started from and into which it merges.
    pub base_branch: String,
    /// The repository's main folder (toplevel, real path).
    pub repository_path: String,
    pub worktree_path: String,
    #[serde(with = "iso_secs")]
    pub created_at: Date,
    pub status: SessionStatus,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "iso_secs::opt"
    )]
    pub completed_at: Option<Date>,
    /// Merge commit on the base branch, after «Approve».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentRun>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionsFile {
    pub version: i64,
    pub sessions: Vec<WorktreeSession>,
}

/// Now, to the second (in `sessions.json` dates have no fractions).
pub fn whole_seconds_now() -> Date {
    let n = chrono::Utc::now();
    iso_secs::parse(&iso_secs::format(&n)).unwrap_or(n)
}
