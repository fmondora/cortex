//! T23a: `<data>/tauri-areas.json`, the Tauri-only per-area app state (the rules of T22c, spec T22 §3):
//! `{ "version": 1, "pinned": { "<UUID>": ["rel/path.md", …] } }`. T22c adds `icons` beside `pinned`.
//! T23b adds `cortexOff: ["<UUID>", …]`: the areas where «Cortex may act here» is off (absent = on
//! everywhere). T22c: `icons: { "<UUID>": { "kind", "value" } }` (see [`crate::area_icons`]). T31c:
//! `defaultAgent: { "<UUID>": "codex" | "qwen" | "grok" }`, the agent of the area's new chats (absent =
//! Claude Code; a value this build does not know is kept).
//!
//! Atomic write, sorted keys (Swift style), keys this build does not know kept on rewrite, an unreadable
//! file moved to a backup beside it (only when the folder is writable) and the defaults used. The file is
//! never created just by reading: only a change writes it. `projects.json` is never touched.

use crate::app_state::is_safe_relative;
use crate::error::CortexResult;
use crate::json_io;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const AREAS_FILE: &str = "tauri-areas.json";
pub const AREAS_VERSION: u64 = 1;
/// The key of the pinned notes.
pub const PINNED_KEY: &str = "pinned";
/// T23b: the key of the areas where Cortex may not act.
pub const CORTEX_OFF_KEY: &str = "cortexOff";
/// T22c: the key of the area icons.
pub const ICONS_KEY: &str = "icons";
/// T31c: the key of the areas' default chat agent.
pub const DEFAULT_AGENT_KEY: &str = "defaultAgent";

/// T22c: one area's icon as stored: `{ "kind": "emoji" | "lucide" | "image", "value": "…" }`. `kind` is
/// kept as text, so the icon of a newer build's kind survives a rewrite (it is just not shown); the
/// entry's other keys are kept too.
#[derive(Debug, Clone, PartialEq)]
pub struct AreaIcon {
    pub kind: String,
    pub value: String,
    pub extra: Map<String, Value>,
}

impl AreaIcon {
    pub fn new(kind: &str, value: &str) -> Self {
        AreaIcon {
            kind: kind.into(),
            value: value.into(),
            extra: Map::new(),
        }
    }

    fn to_value(&self) -> Value {
        let mut m = self.extra.clone();
        m.insert("kind".into(), Value::from(self.kind.clone()));
        m.insert("value".into(), Value::from(self.value.clone()));
        Value::Object(m)
    }
}

/// The file as read. `pinned`: area UUID (uppercase) → relative paths in display order.
#[derive(Debug, Clone, PartialEq)]
pub struct AreasFile {
    pub version: u64,
    pub pinned: BTreeMap<String, Vec<String>>,
    /// T23b: area UUIDs (uppercase) where «Cortex may act here» is off, sorted.
    pub cortex_off: Vec<String>,
    /// T22c: area UUID (uppercase) → its icon.
    pub icons: BTreeMap<String, AreaIcon>,
    /// T31c: area UUID (uppercase) → the agent id of its new chats (never `claude`: absent).
    pub default_agent: BTreeMap<String, String>,
    /// Every other key (those of a newer build), written back as it was read.
    pub other: Map<String, Value>,
}

impl Default for AreasFile {
    fn default() -> Self {
        AreasFile {
            version: AREAS_VERSION,
            pinned: BTreeMap::new(),
            cortex_off: Vec::new(),
            icons: BTreeMap::new(),
            default_agent: BTreeMap::new(),
            other: Map::new(),
        }
    }
}

/// A pinned path as stored: relative, `/` separators, no `./`, inside the folder. `None` if unsafe.
pub fn clean_pin_path(path: &str) -> Option<String> {
    let p = path.replace('\\', "/");
    if p.starts_with('/') {
        return None;
    }
    let parts: Vec<&str> = p
        .split('/')
        .filter(|c| !c.is_empty() && *c != ".")
        .collect();
    let joined = parts.join("/");
    is_safe_relative(&joined).then_some(joined)
}

/// Reads the bytes. `None`: not a JSON object (the file is corrupt). Wrong entries of `pinned` are
/// dropped one by one (a key that is not a UUID, a path outside the folder, a duplicate).
pub fn parse(bytes: &[u8]) -> Option<AreasFile> {
    let Value::Object(mut map) = serde_json::from_slice::<Value>(bytes).ok()? else {
        return None;
    };
    let version = map
        .remove("version")
        .and_then(|v| v.as_u64())
        .unwrap_or(AREAS_VERSION)
        .max(AREAS_VERSION);
    let mut pinned = BTreeMap::new();
    if let Some(Value::Object(areas)) = map.remove(PINNED_KEY) {
        for (id, list) in areas {
            if !crate::projects::is_uuid(&id) {
                continue;
            }
            let Value::Array(items) = list else { continue };
            let mut paths: Vec<String> = Vec::new();
            for item in items {
                if let Some(p) = item.as_str().and_then(clean_pin_path) {
                    if !paths.contains(&p) {
                        paths.push(p);
                    }
                }
            }
            if !paths.is_empty() {
                pinned
                    .entry(id.to_uppercase())
                    .or_insert_with(Vec::new)
                    .extend(paths);
            }
        }
    }
    let mut cortex_off: Vec<String> = match map.remove(CORTEX_OFF_KEY) {
        Some(Value::Array(ids)) => ids
            .iter()
            .filter_map(|v| v.as_str())
            .filter(|id| crate::projects::is_uuid(id))
            .map(|id| id.to_uppercase())
            .collect(),
        _ => vec![],
    };
    cortex_off.sort();
    cortex_off.dedup();
    // T22c: an entry whose key is not a UUID, or without a text `kind` and `value`, is dropped.
    let mut icons = BTreeMap::new();
    if let Some(Value::Object(areas)) = map.remove(ICONS_KEY) {
        for (id, entry) in areas {
            if !crate::projects::is_uuid(&id) {
                continue;
            }
            let Value::Object(mut e) = entry else {
                continue;
            };
            let (Some(Value::String(kind)), Some(Value::String(value))) =
                (e.remove("kind"), e.remove("value"))
            else {
                continue;
            };
            icons.insert(
                id.to_uppercase(),
                AreaIcon {
                    kind,
                    value,
                    extra: e,
                },
            );
        }
    }
    let mut default_agent = BTreeMap::new();
    if let Some(Value::Object(areas)) = map.remove(DEFAULT_AGENT_KEY) {
        for (id, agent) in areas {
            let Some(a) = agent.as_str().map(|a| a.trim().to_ascii_lowercase()) else {
                continue;
            };
            if crate::projects::is_uuid(&id) && !a.is_empty() && a != "claude" {
                default_agent.insert(id.to_uppercase(), a);
            }
        }
    }
    Some(AreasFile {
        version,
        pinned,
        cortex_off,
        icons,
        default_agent,
        other: map,
    })
}

/// The JSON written: the unknown keys, `version`, `pinned`, `cortexOff` and `icons` (each absent when
/// empty).
pub fn to_value(file: &AreasFile) -> Value {
    let mut map = file.other.clone();
    map.insert("version".into(), Value::from(file.version));
    let pinned: Map<String, Value> = file
        .pinned
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| (k.clone(), Value::from(v.clone())))
        .collect();
    if pinned.is_empty() {
        map.remove(PINNED_KEY);
    } else {
        map.insert(PINNED_KEY.into(), Value::Object(pinned));
    }
    if file.cortex_off.is_empty() {
        map.remove(CORTEX_OFF_KEY);
    } else {
        map.insert(CORTEX_OFF_KEY.into(), Value::from(file.cortex_off.clone()));
    }
    if file.icons.is_empty() {
        map.remove(ICONS_KEY);
    } else {
        let icons: Map<String, Value> = file
            .icons
            .iter()
            .map(|(k, v)| (k.clone(), v.to_value()))
            .collect();
        map.insert(ICONS_KEY.into(), Value::Object(icons));
    }
    if file.default_agent.is_empty() {
        map.remove(DEFAULT_AGENT_KEY);
    } else {
        let agents: Map<String, Value> = file
            .default_agent
            .iter()
            .map(|(k, v)| (k.clone(), Value::from(v.clone())))
            .collect();
        map.insert(DEFAULT_AGENT_KEY.into(), Value::Object(agents));
    }
    Value::Object(map)
}

pub fn areas_path(dir: &Path) -> PathBuf {
    dir.join(AREAS_FILE)
}

/// The result of the read at startup.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub file: AreasFile,
    pub warning: Option<String>,
}

/// Reads the file. Missing: defaults (nothing is written). Unreadable: backup beside it (only if the
/// folder is writable) and defaults.
pub fn load(dir: &Path, writable: bool) -> Loaded {
    let fresh = |warning| Loaded {
        file: AreasFile::default(),
        warning,
    };
    let path = areas_path(dir);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return fresh(None),
        Err(e) => return fresh(Some(format!("{AREAS_FILE} not readable: {e}"))),
    };
    match parse(&bytes) {
        Some(file) => Loaded {
            file,
            warning: None,
        },
        None if writable => fresh(Some(match json_io::move_to_backup(&path) {
            Ok(b) => format!(
                "{AREAS_FILE} unreadable, moved to {}: starting again from the defaults.",
                b.file_name().unwrap_or_default().to_string_lossy()
            ),
            Err(_) => format!("{AREAS_FILE} unreadable and cannot be moved."),
        })),
        None => fresh(Some(format!("{AREAS_FILE} unreadable, left where it is."))),
    }
}

/// Writes the file atomically (sorted keys, Swift-style pretty print).
pub fn save(dir: &Path, file: &AreasFile) -> CortexResult<()> {
    json_io::write_json_atomic(&areas_path(dir), &to_value(file))
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";

    /// T31c: `defaultAgent` is optional, round-trips, drops `claude`, blanks and non-UUID keys, and
    /// keeps an agent id this build does not know.
    #[test]
    fn default_agent_round_trips() {
        let text = format!(
            r#"{{"version":1,"defaultAgent":{{"{}":"Qwen","not-a-uuid":"codex","0A0B0C0D-0000-4000-8000-000000000001":"claude","0A0B0C0D-0000-4000-8000-000000000002":"future-agent"}}}}"#,
            A.to_lowercase()
        );
        let f = parse(text.as_bytes()).unwrap();
        assert_eq!(f.default_agent.get(A).map(String::as_str), Some("qwen"));
        assert_eq!(f.default_agent.len(), 2);
        let v = to_value(&f);
        assert_eq!(v["defaultAgent"][A], "qwen");
        assert_eq!(
            v["defaultAgent"]["0A0B0C0D-0000-4000-8000-000000000002"],
            "future-agent"
        );
        let none = to_value(&parse(br#"{"version":1}"#).unwrap());
        assert!(none.get("defaultAgent").is_none());
    }

    #[test]
    fn lenient_entries() {
        let text = format!(
            r#"{{"version":1,"pinned":{{"{}":["a.md","./b/c.md","../x.md","/abs.md","a.md",3],"not-a-uuid":["z.md"]}},"icons":{{"{A}":{{"kind":"emoji","value":"💧"}}}}}}"#,
            A.to_lowercase()
        );
        let f = parse(text.as_bytes()).unwrap();
        assert_eq!(
            f.pinned.get(A).unwrap(),
            &vec!["a.md".to_string(), "b/c.md".into()]
        );
        assert_eq!(f.pinned.len(), 1);
        assert_eq!(f.icons[A], AreaIcon::new("emoji", "💧"));
        assert!(f.other.is_empty());
        assert!(parse(b"[1]").is_none());
        assert!(parse(b"{nope").is_none());
    }

    #[test]
    fn clean_paths() {
        assert_eq!(clean_pin_path("a//b/./c.md").as_deref(), Some("a/b/c.md"));
        assert_eq!(clean_pin_path("a\\b.md").as_deref(), Some("a/b.md"));
        assert!(clean_pin_path("../a.md").is_none());
        assert!(clean_pin_path("").is_none());
        assert!(clean_pin_path("~/a.md").is_none());
    }
}
