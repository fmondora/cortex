//! Write lock per workspace (port of `WorkspaceEditLock`): several chats may point to the same folder,
//! only one at a time writes there. The key is the canonical path (symlinks resolved, `/tmp` =
//! `/private/tmp`). Whoever finds it busy does not wait: the turn starts read-only and says so. Release
//! is guaranteed by the guard's `Drop` (end, Stop, crash, SIGKILL of the process, panic of the turn's
//! thread). Owners: chats (T1), terminals with an agent and Sessions with the agent working (T2); bots
//! come later with the same `LockOwner`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockOwner {
    /// `chat`, `terminale`, `sessione` (in futuro `bot`).
    pub kind: String,
    pub id: String,
    pub title: String,
}

impl LockOwner {
    pub fn chat(id: &str, title: &str) -> Self {
        LockOwner {
            kind: "chat".into(),
            id: id.into(),
            title: title.into(),
        }
    }

    /// A terminal with a live agent (`terminale <id>`: the kind is a stored code).
    pub fn terminal(id: &str, title: &str) -> Self {
        LockOwner {
            kind: "terminale".into(),
            id: id.into(),
            title: title.into(),
        }
    }

    /// A Session with the agent working in the worktree (`sessione <id>`: the kind is a stored code).
    pub fn session(id: &str, title: &str) -> Self {
        LockOwner {
            kind: "sessione".into(),
            id: id.into(),
            title: title.into(),
        }
    }

    /// T20b: a repo-declared check running in a Session's worktree (`check <runId>`).
    pub fn check(id: &str, title: &str) -> Self {
        LockOwner {
            kind: "check".into(),
            id: id.into(),
            title: title.into(),
        }
    }

    /// `chat <id>`.
    pub fn label(&self) -> String {
        format!("{} {}", self.kind, self.id)
    }

    /// “the chat “Title””. The kinds stay Italian codes (shared with the UI and on disk).
    pub fn description(&self) -> String {
        match self.kind.as_str() {
            "chat" => format!("the chat “{}”", self.title),
            "terminale" => format!("the terminal “{}”", self.title),
            "sessione" => format!("the session “{}”", self.title),
            "check" => format!("the check “{}”", self.title),
            other => format!("{other} “{}”", self.title),
        }
    }

    /// “by the chat “Title””.
    pub fn by_description(&self) -> String {
        match self.kind.as_str() {
            "chat" => format!("by the chat “{}”", self.title),
            "terminale" => format!("by the terminal “{}”", self.title),
            "sessione" => format!("by the session “{}”", self.title),
            "check" => format!("by the check “{}”", self.title),
            other => format!("by {other} “{}”", self.title),
        }
    }
}

type OnChange = Box<dyn Fn(&str, Option<&LockOwner>) + Send + Sync>;

#[derive(Default)]
pub struct EditLock {
    holders: Mutex<HashMap<String, LockOwner>>,
    on_change: Mutex<Option<OnChange>>,
}

/// Canonical path: symlinks resolved (like `realpath`); if it does not exist, the normalized path.
pub fn key(path: &str) -> String {
    match std::fs::canonicalize(path) {
        Ok(p) => p.to_string_lossy().into_owned(),
        Err(_) => crate::data_dir::expand_and_normalize(path, None, None)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string()),
    }
}

/// The guard: as long as it lives, the lock belongs to whoever took it.
pub struct LockGuard {
    lock: Arc<EditLock>,
    key: String,
    owner_id: String,
}

impl LockGuard {
    pub fn key(&self) -> &str {
        &self.key
    }
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        self.lock.release_key(&self.key, &self.owner_id);
    }
}

impl EditLock {
    pub fn new() -> Arc<Self> {
        Arc::new(EditLock::default())
    }

    pub fn set_on_change(&self, f: OnChange) {
        if let Ok(mut g) = self.on_change.lock() {
            *g = Some(f);
        }
    }

    fn notify(&self, key: &str, owner: Option<&LockOwner>) {
        if let Ok(g) = self.on_change.lock() {
            if let Some(f) = g.as_ref() {
                f(key, owner);
            }
        }
    }

    pub fn holder(&self, path: &str) -> Option<LockOwner> {
        let k = key(path);
        self.holders.lock().ok()?.get(&k).cloned()
    }

    /// Takes the lock. `Err(owner)` if it belongs to someone else. Whoever takes it releases those it
    /// held elsewhere (it writes in a single workspace at a time).
    pub fn acquire(self: &Arc<Self>, path: &str, owner: LockOwner) -> Result<LockGuard, LockOwner> {
        let k = key(path);
        let mut released = vec![];
        {
            let mut h = self.holders.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(current) = h.get(&k) {
                if current.id != owner.id || current.kind != owner.kind {
                    return Err(current.clone());
                }
            }
            h.retain(|kk, o| {
                let other = kk != &k && o.id == owner.id && o.kind == owner.kind;
                if other {
                    released.push(kk.clone());
                }
                !other
            });
            h.insert(k.clone(), owner.clone());
        }
        for r in released {
            self.notify(&r, None);
        }
        self.notify(&k, Some(&owner));
        Ok(LockGuard {
            lock: Arc::clone(self),
            key: k,
            owner_id: owner.id,
        })
    }

    fn release_key(&self, key: &str, owner_id: &str) {
        let removed = {
            let mut h = self.holders.lock().unwrap_or_else(|e| e.into_inner());
            if h.get(key).is_some_and(|o| o.id == owner_id) {
                h.remove(key);
                true
            } else {
                false
            }
        };
        if removed {
            self.notify(key, None);
        }
    }

    pub fn is_held_by(&self, owner_id: &str) -> bool {
        self.holders
            .lock()
            .map(|h| h.values().any(|o| o.id == owner_id))
            .unwrap_or(false)
    }

    pub fn is_empty(&self) -> bool {
        self.holders.lock().map(|h| h.is_empty()).unwrap_or(true)
    }
}

/// True if the path is a folder.
pub fn is_dir(path: &str) -> bool {
    Path::new(path).is_dir()
}
