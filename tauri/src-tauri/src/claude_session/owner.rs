//! The registry of Claude session owners (T10a §1). A session (session id, compared case-insensitively)
//! has at most **one live owner**: a running chat turn or a live terminal. Two processes on the same
//! session write to the same transcript and on resume messages may be missing.
//!
//! It lives in memory. Release is guaranteed by the guard's `Drop`, which stays with the process: it is
//! let go when the turn ends (end, Stop, crash, SIGKILL, thread panic) or when the terminal exits (even
//! by SIGKILL: `waitid` sees the exit).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Who keeps the session alive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionOwner {
    /// `chat` (a running turn) or `terminal`.
    pub kind: String,
    /// The id of the chat or of the terminal.
    pub id: String,
    pub title: String,
    /// The bound chat (for a terminal), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_id: Option<String>,
}

/// The `session-owner-changed` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnerChanged {
    pub claude_session_id: String,
    pub owner: Option<SessionOwner>,
}

impl SessionOwner {
    pub fn chat(id: &str, title: &str) -> Self {
        SessionOwner {
            kind: "chat".into(),
            id: id.into(),
            title: title.into(),
            chat_id: Some(id.into()),
        }
    }

    pub fn terminal(id: &str, title: &str, chat_id: Option<&str>) -> Self {
        SessionOwner {
            kind: "terminal".into(),
            id: id.into(),
            title: title.into(),
            chat_id: chat_id.map(String::from),
        }
    }

    /// «the terminal «Claude Code»», «a turn of the chat «Title»».
    pub fn description(&self) -> String {
        match self.kind.as_str() {
            "terminal" => format!("the terminal “{}”", self.title),
            _ => format!("a turn of the chat “{}”", self.title),
        }
    }
}

type OnChange = Box<dyn Fn(&str, Option<&SessionOwner>) + Send + Sync>;

#[derive(Default)]
pub struct OwnerRegistry {
    owners: Mutex<HashMap<String, SessionOwner>>,
    on_change: Mutex<Option<OnChange>>,
}

fn key(session_id: &str) -> String {
    session_id.trim().to_lowercase()
}

/// As long as it lives, the session belongs to whoever took it.
pub struct OwnerGuard {
    registry: Arc<OwnerRegistry>,
    key: String,
    owner: SessionOwner,
}

impl OwnerGuard {
    pub fn session_id(&self) -> &str {
        &self.key
    }
}

impl std::fmt::Debug for OwnerGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "OwnerGuard({} → {})", self.key, self.owner.id)
    }
}

impl Drop for OwnerGuard {
    fn drop(&mut self) {
        let removed = {
            let mut m = self
                .registry
                .owners
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if m.get(&self.key)
                .is_some_and(|o| o.id == self.owner.id && o.kind == self.owner.kind)
            {
                m.remove(&self.key);
                true
            } else {
                false
            }
        };
        if removed {
            self.registry.notify(&self.key, None);
        }
    }
}

impl OwnerRegistry {
    pub fn new() -> Arc<Self> {
        Arc::new(OwnerRegistry::default())
    }

    /// `session-owner-changed { claudeSessionId, owner }`.
    pub fn set_on_change(&self, f: OnChange) {
        *self.on_change.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    fn notify(&self, key: &str, owner: Option<&SessionOwner>) {
        if let Ok(g) = self.on_change.lock() {
            if let Some(f) = g.as_ref() {
                f(key, owner);
            }
        }
    }

    /// Takes the session. `Err(owner)` if it already belongs to someone else (never to two).
    pub fn claim(
        self: &Arc<Self>,
        session_id: &str,
        owner: SessionOwner,
    ) -> Result<OwnerGuard, SessionOwner> {
        let k = key(session_id);
        {
            let mut m = self.owners.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(cur) = m.get(&k) {
                return Err(cur.clone());
            }
            m.insert(k.clone(), owner.clone());
        }
        self.notify(&k, Some(&owner));
        Ok(OwnerGuard {
            registry: Arc::clone(self),
            key: k,
            owner,
        })
    }

    pub fn owner(&self, session_id: &str) -> Option<SessionOwner> {
        self.owners.lock().ok()?.get(&key(session_id)).cloned()
    }

    pub fn len(&self) -> usize {
        self.owners.lock().map(|m| m.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_owner_at_a_time_case_insensitive() {
        let r = OwnerRegistry::new();
        let g = r.claim("ABC-1", SessionOwner::chat("C1", "Chat")).unwrap();
        let other = r
            .claim("abc-1", SessionOwner::terminal("T1", "Claude Code", None))
            .unwrap_err();
        assert_eq!(other.kind, "chat");
        assert_eq!(r.owner("Abc-1").unwrap().id, "C1");
        drop(g);
        assert!(r.owner("abc-1").is_none());
        let _t = r
            .claim("abc-1", SessionOwner::terminal("T1", "Claude Code", None))
            .unwrap();
        assert_eq!(r.len(), 1);
    }

    #[test]
    fn real_concurrency_single_winner() {
        for _ in 0..50 {
            let r = OwnerRegistry::new();
            let start = Arc::new(std::sync::Barrier::new(8));
            let tried = Arc::new(std::sync::Barrier::new(8));
            let wins = Arc::new(Mutex::new(vec![]));
            let threads: Vec<_> = (0..8)
                .map(|i| {
                    let (r, s, t, w) = (
                        Arc::clone(&r),
                        Arc::clone(&start),
                        Arc::clone(&tried),
                        Arc::clone(&wins),
                    );
                    std::thread::spawn(move || {
                        s.wait();
                        let g = r.claim("s", SessionOwner::chat(&format!("C{i}"), "x")).ok();
                        if g.is_some() {
                            w.lock().unwrap().push(i);
                        }
                        // Everyone tried before the winner lets go.
                        t.wait();
                        drop(g);
                    })
                })
                .collect();
            for t in threads {
                t.join().unwrap();
            }
            assert_eq!(wins.lock().unwrap().len(), 1);
            assert!(r.is_empty());
        }
    }
}
