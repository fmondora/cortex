//! Sessioni (T2): worktree `cortex/<slug>` + agente + log + diff + Approva/Scarta, con
//! `sessions.json` e `logs/<id>.log` nel formato dell'app Swift (`store`, `model`, `worktree`).
//!
//! Qui sotto la lettura leggera usata dalle chat (da T1): spazio di lavoro di una chat (worktree di
//! una Sessione esistente) e avviso quando la Sessione è stata unita, scartata o eliminata. Si
//! leggono solo i campi utili; un file di versione più recente o illeggibile = nessuna sessione nota.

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

/// `None` = file assente, illeggibile o più recente: non si sa nulla delle sessioni.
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

/// Spazi sceglibili: la cartella principale e i worktree delle Sessioni non unite che esistono.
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

/// Perché il worktree della chat non è utilizzabile (`None` = lo è, o è la cartella principale).
pub fn workspace_issue(data_dir: &Path, ws: &ChatWorkspace) -> Option<String> {
    let session_id = ws.session_id.as_ref()?;
    let title = ws.title.clone().unwrap_or_else(|| "sessione".into());
    let path = ws.path.clone().unwrap_or_default();
    let shown = crate::chat::stream::abbreviated(&path);
    let Some(sessions) = load(data_dir) else {
        return (!Path::new(&path).is_dir())
            .then(|| format!("Il worktree «{title}» non esiste più ({shown})."));
    };
    let Some(s) = sessions.iter().find(|s| &s.id == session_id) else {
        return Some(format!(
            "La Sessione «{title}» è stata scartata o eliminata: il suo worktree non c'è più."
        ));
    };
    if s.status == "completed" {
        return Some(format!(
            "La Sessione «{title}» è stata unita: il suo worktree non c'è più."
        ));
    }
    if !Path::new(&s.worktree_path).is_dir() {
        return Some(format!(
            "Il worktree della Sessione «{title}» non esiste più ({}).",
            crate::chat::stream::abbreviated(&s.worktree_path)
        ));
    }
    None
}
