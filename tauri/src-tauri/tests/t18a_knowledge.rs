//! T18a: the Knowledge section's read-only sources. Bot memories of the bots enabled in the area, the
//! area's chats and Sessions, references scoped to the place, reading never writes, and the MCP group
//! lists the fixture `.mcp.json` without starting anything until «Test connection».
//! All under /tmp; the chats and Sessions come from the shared IPC samples.

mod common;

use common::tmp;
use cortex_tauri_lib::agentic::mcp_probe;
use cortex_tauri_lib::agentic::scan::{self, ScanOptions};
use cortex_tauri_lib::bots::model::BotConfig;
use cortex_tauri_lib::chat::model::{ChatSummary, Conversation};
use cortex_tauri_lib::error::{CortexError, CortexResult};
use cortex_tauri_lib::knowledge::{self, ItemKind, KnowledgeHost, MAX_TEXT};
use cortex_tauri_lib::sessions::diff::SessionDiff;
use cortex_tauri_lib::sessions::store::SessionView;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

const P: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
const OTHER: &str = "AAAAAAAA-0000-4000-8000-000000000009";
const ON: &str = "B0000000-0000-4000-8000-000000000001";
const OFF: &str = "B0000000-0000-4000-8000-000000000002";
const ARCHIVED: &str = "B0000000-0000-4000-8000-000000000003";
const CHAT: &str = "8C1CC2B5-7E06-45C9-877D-451B2FB589EC";
const SESSION: &str = "20000000-0000-0000-0000-000000000003";

fn sample(name: &str) -> Value {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../ipc-samples")
        .join(name);
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn bot(id: &str, name: &str, enabled: &[&str], archived: bool) -> BotConfig {
    let mut v = sample("bots-load.json")["bots"][0]["config"].clone();
    v["id"] = id.into();
    v["name"] = name.into();
    v["enabledProjects"] = enabled.iter().map(|s| Value::from(*s)).collect();
    v["archived"] = archived.into();
    serde_json::from_value(v).unwrap()
}

struct Fake {
    bots: Vec<(PathBuf, BotConfig)>,
    conversation: Conversation,
}

impl Fake {
    fn new(root: &Path) -> Fake {
        let mut bots = vec![];
        for (id, slug, enabled, archived) in [
            (ON, "reviewer", vec![P], false),
            (OFF, "elsewhere", vec![OTHER], false),
            (ARCHIVED, "old", vec![P], true),
        ] {
            let dir = root.join("bots").join(slug);
            write(&dir, "bot.json", "{}");
            write(
                &dir,
                "SOUL.md",
                &format!("# Soul of {slug}\n\nBe careful.\n"),
            );
            write(
                &dir,
                "MEMORY.md",
                &format!("# Memory of {slug}\n\n- The build uses npm.\n"),
            );
            write(
                &dir,
                "istruzioni/checklist.md",
                "# Checklist\n\n1. Read the diff.\n",
            );
            write(&dir, "istruzioni/.hidden.md", "hidden\n");
            write(&dir, "istruzioni/notes.txt", "not markdown\n");
            write(&dir, "proposta.json", "{}");
            bots.push((dir, bot(id, slug, &enabled, archived)));
        }
        Fake {
            bots,
            conversation: serde_json::from_value(sample("conversation.json")).unwrap(),
        }
    }
}

impl KnowledgeHost for Fake {
    fn bots(&self) -> Vec<(PathBuf, BotConfig)> {
        self.bots.clone()
    }
    fn chats(&self, project_id: &str) -> Vec<ChatSummary> {
        if !project_id.eq_ignore_ascii_case(P) {
            return vec![];
        }
        vec![self.conversation.summary()]
    }
    fn chat(&self, project_id: &str, chat_id: &str) -> CortexResult<Conversation> {
        if project_id.eq_ignore_ascii_case(P) && chat_id.eq_ignore_ascii_case(CHAT) {
            Ok(self.conversation.clone())
        } else {
            Err(CortexError::NotFound("Chat not found.".into()))
        }
    }
    fn sessions(&self, project_id: &str) -> Vec<SessionView> {
        if !project_id.eq_ignore_ascii_case(P) {
            return vec![];
        }
        serde_json::from_value(sample("sessions-load.json")["sessions"].clone()).unwrap()
    }
    fn session_diff(&self, _id: &str) -> Option<SessionDiff> {
        None
    }
}

/// Every file under `dir` with its bytes and modification time.
fn fingerprint(dir: &Path) -> Vec<(PathBuf, Vec<u8>, std::time::SystemTime)> {
    let mut out = vec![];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push((
                    p.clone(),
                    std::fs::read(&p).unwrap(),
                    e.metadata().unwrap().modified().unwrap(),
                ));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[test]
fn sources_of_an_area_list_enabled_bots_chats_and_sessions() {
    let d = tmp();
    let host = Fake::new(d.path());
    let s = knowledge::sources(&host, &P.to_lowercase());
    assert_eq!(s.place_id, P);
    // Only the bot enabled here; the archived one and the one of another area are not listed.
    assert_eq!(s.memories.len(), 1);
    let m = &s.memories[0];
    assert_eq!(m.bot_id, ON);
    let refs: Vec<&str> = m.items.iter().map(|i| i.item_ref.as_str()).collect();
    assert_eq!(
        refs,
        vec![
            format!("memory:{ON}:SOUL.md"),
            format!("memory:{ON}:MEMORY.md"),
            format!("memory:{ON}:istruzioni/checklist.md"),
        ]
    );
    assert_eq!(m.items[2].title, "Instructions · checklist");
    assert!(m
        .items
        .iter()
        .all(|i| i.kind == ItemKind::Memory && i.date.is_some()));
    // One chat and the sample's Sessions, newest first.
    let kinds: Vec<ItemKind> = s.history.iter().map(|h| h.kind).collect();
    assert_eq!(kinds.iter().filter(|k| **k == ItemKind::Chat).count(), 1);
    let sessions = kinds.iter().filter(|k| **k == ItemKind::Session).count();
    assert!(sessions >= 2);
    assert_eq!(s.history[0].item_ref, format!("chat:{CHAT}"));
    let dates: Vec<&str> = s
        .history
        .iter()
        .map(|h| h.date.as_deref().unwrap())
        .collect();
    let mut sorted = dates.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(dates, sorted);
    let failed = s
        .history
        .iter()
        .find(|h| h.item_ref == format!("session:{SESSION}"))
        .unwrap();
    assert_eq!(failed.detail, "Session · Error");
}

#[test]
fn another_area_and_a_bot_place() {
    let d = tmp();
    let host = Fake::new(d.path());
    let other = knowledge::sources(&host, OTHER);
    assert_eq!(other.memories.len(), 1);
    assert_eq!(other.memories[0].bot_id, OFF);
    assert!(other.history.is_empty());
    // The bot's own place: its memories (even if archived), no area history.
    let own = knowledge::sources(&host, &format!("bot:{ARCHIVED}"));
    assert_eq!(own.place_id, format!("bot:{ARCHIVED}"));
    assert_eq!(own.memories.len(), 1);
    assert_eq!(own.memories[0].bot_id, ARCHIVED);
    assert!(own.history.is_empty());
}

#[test]
fn items_open_read_only_with_their_link() {
    let d = tmp();
    let host = Fake::new(d.path());
    let soul = knowledge::read(&host, P, &format!("memory:{ON}:SOUL.md")).unwrap();
    assert!(soul.read_only && !soul.truncated);
    assert_eq!(soul.kind, ItemKind::Memory);
    assert!(soul.text.starts_with("# Soul of reviewer"));
    assert_eq!(soul.link.as_ref().unwrap().kind, "bot");
    let ins = knowledge::read(&host, P, &format!("memory:{ON}:istruzioni/checklist.md")).unwrap();
    assert!(ins.text.contains("Read the diff"));

    let chat = knowledge::read(&host, P, &format!("chat:{CHAT}")).unwrap();
    assert!(chat.read_only);
    assert_eq!(chat.kind, ItemKind::Chat);
    assert!(
        chat.text
            .contains("**You** · 2026-12-05T15:08:05Z\n\nesegui"),
        "{}",
        chat.text
    );
    assert!(chat.text.contains("**Claude**"));
    // Tools are one line, never their payload.
    assert!(chat.text.contains("*Bash · echo ciao*"));
    assert!(!chat.text.contains("This command requires approval"));
    assert_eq!(chat.link.as_ref().unwrap().id, CHAT);

    let session = knowledge::read(&host, P, &format!("session:{SESSION}")).unwrap();
    assert!(session.read_only);
    assert!(session.text.contains("**Status:** Error"));
    assert!(session.text.contains("## Prompt\n\nfallisci"));
    assert_eq!(session.link.as_ref().unwrap().kind, "session");
}

#[cfg(unix)]
#[test]
fn references_outside_the_place_are_refused() {
    let d = tmp();
    let host = Fake::new(d.path());
    let not_found = |place: &str, r: &str| {
        matches!(
            knowledge::read(&host, place, r),
            Err(CortexError::NotFound(_))
        )
    };
    // A bot not enabled here, an archived one, files that are not memories, ways out of the folder.
    assert!(not_found(P, &format!("memory:{OFF}:SOUL.md")));
    assert!(not_found(P, &format!("memory:{ARCHIVED}:SOUL.md")));
    for f in [
        "bot.json",
        "proposta.json",
        "../reviewer/SOUL.md",
        "istruzioni/../bot.json",
        "istruzioni/.hidden.md",
        "istruzioni/notes.txt",
        "/etc/passwd",
    ] {
        assert!(not_found(P, &format!("memory:{ON}:{f}")), "{f}");
    }
    // Chats and Sessions of another area, and none in a bot's place.
    assert!(not_found(OTHER, &format!("chat:{CHAT}")));
    assert!(not_found(OTHER, &format!("session:{SESSION}")));
    assert!(not_found(&format!("bot:{ON}"), &format!("chat:{CHAT}")));
    for bad in [
        "",
        "chat",
        "nope:1",
        "chat:not-a-uuid",
        "memory:only-one-part",
    ] {
        assert!(knowledge::read(&host, P, bad).is_err(), "{bad}");
    }
    // A memory file that is a link is not followed.
    let outside = d.path().join("outside.md");
    std::fs::write(&outside, "secret\n").unwrap();
    let ins = host.bots[0].0.join("istruzioni/link.md");
    std::os::unix::fs::symlink(&outside, &ins).unwrap();
    assert!(not_found(P, &format!("memory:{ON}:istruzioni/link.md")));
    assert!(!knowledge::sources(&host, P).memories[0]
        .items
        .iter()
        .any(|i| i.item_ref.ends_with("link.md")));
}

#[test]
fn listing_and_reading_never_write() {
    let d = tmp();
    let host = Fake::new(d.path());
    let before = fingerprint(d.path());
    let s = knowledge::sources(&host, P);
    for m in &s.memories {
        for i in &m.items {
            knowledge::read(&host, P, &i.item_ref).unwrap();
        }
    }
    for h in &s.history {
        knowledge::read(&host, P, &h.item_ref).unwrap();
    }
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(
        fingerprint(d.path()),
        before,
        "reading the knowledge changed a file"
    );
}

#[test]
fn big_memory_is_cut() {
    let d = tmp();
    let host = Fake::new(d.path());
    let big = "é".repeat(MAX_TEXT / 2 + 10);
    std::fs::write(host.bots[0].0.join("MEMORY.md"), &big).unwrap();
    let m = knowledge::read(&host, P, &format!("memory:{ON}:MEMORY.md")).unwrap();
    assert!(m.truncated);
    assert!(m.text.len() <= MAX_TEXT);
}

/* ---------- MCP servers: listed from the repo files, started only on request ---------- */

const FAKE_SERVER: &str = r#"
import json, sys, pathlib
pathlib.Path(sys.argv[1]).write_text("started")
for line in sys.stdin:
    msg = json.loads(line)
    if msg.get("method") == "initialize":
        print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": {"protocolVersion": "2025-06-18", "capabilities": {}, "serverInfo": {"name": "fake"}}}), flush=True)
    elif msg.get("method") == "tools/list":
        print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": {"tools": [{"name": "search"}]}}), flush=True)
"#;

#[test]
fn mcp_group_lists_the_fixture_and_tests_only_on_request() {
    let d = tmp();
    let server = d.path().join("server.py");
    let marker = d.path().join("started");
    std::fs::write(&server, FAKE_SERVER).unwrap();
    write(
        d.path(),
        ".mcp.json",
        &format!(
            r#"{{ "mcpServers": {{ "fake": {{ "command": "/usr/bin/python3", "args": ["-I", "{}", "{}"] }} }} }}"#,
            server.display(),
            marker.display()
        ),
    );
    let map = scan::scan(d.path(), P, &ScanOptions::default()).unwrap();
    assert_eq!(map.mcp.len(), 1);
    assert_eq!(map.mcp[0].name, "fake");
    assert_eq!(map.mcp[0].path, ".mcp.json");
    std::thread::sleep(Duration::from_millis(100));
    assert!(!marker.exists(), "listing started the MCP server");
    let p = mcp_probe::probe(d.path(), ".mcp.json#fake", None).unwrap();
    assert!(p.ok, "{p:?}");
    assert_eq!(p.tools, vec!["search"]);
    assert!(marker.exists());
}
