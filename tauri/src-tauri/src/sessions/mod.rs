//! Sessions (T2): worktree `cortex/<slug>` + agent + log + diff + Approve/Discard, with
//! `sessions.json` and `logs/<id>.log` in the Swift app's format (`store`, `model`, `worktree`).
//!
//! Below, the light read used by the chats (since T1): a chat's workspace (worktree of an existing
//! Session) and a notice when the Session was merged, discarded or deleted. Only the useful fields
//! are read; a file of a newer version or unreadable = no known session.

pub mod agent_process;
pub mod diff;
pub mod git;
pub mod model;
pub mod store;
pub mod worktree;

use crate::chat::model::ChatWorkspace;
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

pub const SESSIONS_FILE: &str = "sessions.json";
pub const SESSIONS_VERSION: i64 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub worktree_path: String,
    /// `running`, `waiting`, `completed` (= unita), `failed`, `interrupted`.
    pub status: String,
}

/// `None` = file missing, unreadable or newer: nothing is known about the sessions.
pub fn load(data_dir: &Path) -> Option<Vec<SessionInfo>> {
    let bytes = std::fs::read(data_dir.join(SESSIONS_FILE)).ok()?;
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    if v.get("version")?.as_i64()? > SESSIONS_VERSION {
        return None;
    }
    let list = v.get("sessions")?.as_array()?;
    Some(
        list.iter()
            .filter_map(|s| {
                let g = |k: &str| s.get(k).and_then(Value::as_str).map(str::to_string);
                Some(SessionInfo {
                    id: g("id")?.to_uppercase(),
                    project_id: g("projectID")?.to_uppercase(),
                    title: g("title").unwrap_or_default(),
                    worktree_path: g("worktreePath")?,
                    status: g("status").unwrap_or_default(),
                })
            })
            .collect(),
    )
}

/// Selectable spaces: the main folder and the worktrees of the unmerged Sessions that exist.
pub fn available_workspaces(data_dir: &Path, project_id: &str) -> Vec<ChatWorkspace> {
    let mut out = vec![ChatWorkspace::default()];
    for s in load(data_dir).unwrap_or_default() {
        if s.project_id == project_id.to_uppercase()
            && s.status != "completed"
            && Path::new(&s.worktree_path).is_dir()
        {
            out.push(ChatWorkspace {
                session_id: Some(s.id),
                path: Some(s.worktree_path),
                title: Some(s.title),
            });
        }
    }
    out
}

/// The sessions as far as a workspace check is concerned: a missing file = no sessions at all;
/// `None` = unreadable or newer (nothing can be checked).
pub fn load_for_check(data_dir: &Path) -> Option<Vec<SessionInfo>> {
    if !data_dir.join(SESSIONS_FILE).exists() {
        return Some(vec![]);
    }
    load(data_dir)
}

/// T14 (R-2): a workspace chosen by the webview (or read from a file) is trusted only through its
/// Session: the id must be a live Session of the same project, and the path and title are taken from
/// `sessions.json`, never from the caller. The main folder passes as it is.
pub fn resolve_workspace(
    data_dir: &Path,
    project_id: &str,
    ws: &ChatWorkspace,
) -> Result<ChatWorkspace, String> {
    let Some(session_id) = ws.session_id.as_ref() else {
        return Ok(ChatWorkspace::default());
    };
    let Some(sessions) = load_for_check(data_dir) else {
        return Err("The Sessions file cannot be read: the worktree cannot be checked.".into());
    };
    let s = sessions
        .iter()
        .find(|s| s.id.eq_ignore_ascii_case(session_id))
        .ok_or_else(|| "The Session was discarded or deleted: its worktree is gone.".to_string())?;
    if !s.project_id.eq_ignore_ascii_case(project_id) {
        return Err(format!(
            "The Session “{}” belongs to another project.",
            s.title
        ));
    }
    if s.status == "completed" {
        return Err(format!(
            "The Session “{}” was merged: its worktree is gone.",
            s.title
        ));
    }
    if !Path::new(&s.worktree_path).is_dir() {
        return Err(format!(
            "The worktree of the Session “{}” no longer exists ({}).",
            s.title,
            crate::chat::stream::abbreviated(&s.worktree_path)
        ));
    }
    Ok(ChatWorkspace {
        session_id: Some(s.id.clone()),
        path: Some(s.worktree_path.clone()),
        title: Some(s.title.clone()),
    })
}

/// Why the chat's worktree is not usable (`None` = it is, or it is the main folder). T14 (R-2): a
/// workspace whose path or project does not match its Session is not usable either.
pub fn workspace_issue(data_dir: &Path, project_id: &str, ws: &ChatWorkspace) -> Option<String> {
    let session_id = ws.session_id.as_ref()?;
    let title = ws.title.clone().unwrap_or_else(|| "session".into());
    let path = ws.path.clone().unwrap_or_default();
    let shown = crate::chat::stream::abbreviated(&path);
    let Some(sessions) = load_for_check(data_dir) else {
        return (!Path::new(&path).is_dir())
            .then(|| format!("The worktree “{title}” no longer exists ({shown})."));
    };
    let Some(s) = sessions
        .iter()
        .find(|s| s.id.eq_ignore_ascii_case(session_id))
    else {
        return Some(format!(
            "The Session “{title}” was discarded or deleted: its worktree is gone."
        ));
    };
    // Same folder written differently (`/tmp` = `/private/tmp`, trailing slash) is the same folder.
    let same_folder =
        s.worktree_path == path || crate::lock::key(&s.worktree_path) == crate::lock::key(&path);
    if !s.project_id.eq_ignore_ascii_case(project_id) || !same_folder {
        return Some(format!(
            "The workspace “{title}” does not match its Session ({shown} is not the Session's worktree)."
        ));
    }
    if s.status == "completed" {
        return Some(format!(
            "The Session “{title}” was merged: its worktree is gone."
        ));
    }
    if !Path::new(&s.worktree_path).is_dir() {
        return Some(format!(
            "The worktree of the Session “{title}” no longer exists ({}).",
            crate::chat::stream::abbreviated(&s.worktree_path)
        ));
    }
    None
}
