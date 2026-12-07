//! T18c: the local search index. A query finds notes, memories, chats and Sessions of its area and
//! nothing of other areas; the index follows edits and external changes (real watcher); a deleted
//! file, an unreadable one and a schema mismatch are rebuilt; no secret of the registry or of the
//! secret store ever reaches the index; a read-only data folder keeps it in memory; a build can be
//! cancelled and resumed. All under /tmp, with a fake process probe and the file/memory secret stores.

mod common;

use common::tmp;
use cortex_tauri_lib::bots::model::BotConfig;
use cortex_tauri_lib::chat::model::{ChatSummary, Conversation};
use cortex_tauri_lib::chat::store::ProjectRef;
use cortex_tauri_lib::data_dir::DataDirInfo;
use cortex_tauri_lib::error::{CortexError, CortexResult};
use cortex_tauri_lib::files::scanner::ScanOptions;
use cortex_tauri_lib::files::FilesService;
use cortex_tauri_lib::gate::WriteGate;
use cortex_tauri_lib::knowledge::KnowledgeHost;
use cortex_tauri_lib::mcp_registry::secrets::{FileStore, SecretStore};
use cortex_tauri_lib::mcp_registry::{EntryInput, EnvInput, McpRegistry, Transport};
use cortex_tauri_lib::search::db::SCHEMA_VERSION;
use cortex_tauri_lib::search::sources::{Area, IndexHost};
use cortex_tauri_lib::search::{
    HitKind, IndexOptions, IndexState, IndexStatus, KnowledgeIndex, SearchGroup, SearchHit,
    SearchQuery, INDEX_FILE,
};
use cortex_tauri_lib::sessions::diff::SessionDiff;
use cortex_tauri_lib::sessions::store::SessionView;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const A: &str = "AAAAAAAA-0000-4000-8000-0000000000A1";
const B: &str = "BBBBBBBB-0000-4000-8000-0000000000B2";
const BOT_A: &str = "B0000000-0000-4000-8000-0000000000A1";
const BOT_B: &str = "B0000000-0000-4000-8000-0000000000B2";
const CHAT_A: &str = "C0000000-0000-4000-8000-0000000000A1";
const CHAT_B: &str = "C0000000-0000-4000-8000-0000000000B2";
const SESSION_A: &str = "5E000000-0000-4000-8000-0000000000A1";
const SECRET: &str = "s3cr3t-T18C-zx81-value";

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

fn bot(id: &str, name: &str, enabled: &[&str]) -> BotConfig {
    let mut v = sample("bots-load.json")["bots"][0]["config"].clone();
    v["id"] = id.into();
    v["name"] = name.into();
    v["enabledProjects"] = enabled.iter().map(|s| Value::from(*s)).collect();
    v["archived"] = false.into();
    serde_json::from_value(v).unwrap()
}

fn conversation(id: &str, project: &str, title: &str, user: &str, assistant: &str) -> Conversation {
    let mut v = sample("conversation.json");
    v["id"] = id.into();
    v["projectID"] = project.into();
    v["title"] = title.into();
    v["messages"] = json!([
        { "id": "00000000-0000-4000-8000-000000000010", "role": "user", "text": user, "date": "2026-12-07T09:30:01Z", "status": "complete" },
        { "id": "00000000-0000-4000-8000-000000000011", "role": "tool", "text": "", "date": "2026-12-07T09:30:02Z", "status": "complete",
          "tool": { "id": "t1", "name": "Bash", "summary": "grep toolpayloadword", "isError": false, "resultPreview": "toolpayloadword found" } },
        { "id": "00000000-0000-4000-8000-000000000012", "role": "assistant", "text": assistant, "date": "2026-12-07T09:30:03Z", "status": "complete" }
    ]);
    serde_json::from_value(v).unwrap()
}

fn session(id: &str, project: &str, title: &str, prompt: &str) -> SessionView {
    let mut v = sample("sessions-load.json")["sessions"][1].clone();
    v["session"]["id"] = id.into();
    v["session"]["projectID"] = project.into();
    v["session"]["title"] = title.into();
    v["session"]["agent"]["prompt"] = prompt.into();
    v["session"]["agent"]["turns"][0]["prompt"] = prompt.into();
    serde_json::from_value(v).unwrap()
}

/// The fixture: two areas with notes, a bot each, a chat each, a Session in A. Chats can change.
struct Fake {
    areas: Mutex<Vec<Area>>,
    bots: Vec<(PathBuf, BotConfig)>,
    chats: Mutex<HashMap<String, Vec<Conversation>>>,
    sessions: HashMap<String, Vec<SessionView>>,
}

impl KnowledgeHost for Fake {
    fn bots(&self) -> Vec<(PathBuf, BotConfig)> {
        self.bots.clone()
    }
    fn chats(&self, project_id: &str) -> Vec<ChatSummary> {
        self.chats
            .lock()
            .unwrap()
            .get(&project_id.to_uppercase())
            .map(|v| v.iter().map(Conversation::summary).collect())
            .unwrap_or_default()
    }
    fn chat(&self, project_id: &str, chat_id: &str) -> CortexResult<Conversation> {
        self.chats
            .lock()
            .unwrap()
            .get(&project_id.to_uppercase())
            .and_then(|v| {
                v.iter()
                    .find(|c| c.id.eq_ignore_ascii_case(chat_id))
                    .cloned()
            })
            .ok_or_else(|| CortexError::NotFound("Chat not found.".into()))
    }
    fn sessions(&self, project_id: &str) -> Vec<SessionView> {
        self.sessions
            .get(&project_id.to_uppercase())
            .cloned()
            .unwrap_or_default()
    }
    fn session_diff(&self, _id: &str) -> Option<SessionDiff> {
        None
    }
}

impl IndexHost for Fake {
    fn areas(&self) -> Vec<Area> {
        self.areas.lock().unwrap().clone()
    }
    fn knowledge(&self) -> &dyn KnowledgeHost {
        self
    }
}

struct Env {
    _dir: tempfile::TempDir,
    root: PathBuf,
    data: PathBuf,
    area_a: PathBuf,
    area_b: PathBuf,
    host: Arc<Fake>,
    gate: Arc<WriteGate>,
}

fn gate(data: &Path, writable: bool) -> Arc<WriteGate> {
    Arc::new(WriteGate::new(
        DataDirInfo {
            path: data.to_path_buf(),
            isolated: true,
            writable,
            readonly_reason: None,
        },
        Box::new(common::FakeProbe::quiet()),
    ))
}

fn env() -> Env {
    let dir = tmp();
    let root = dir.path().to_path_buf();
    let data = root.join("data");
    let area_a = root.join("alpha");
    let area_b = root.join("beta");
    std::fs::create_dir_all(&data).unwrap();
    // Area A: a note, a text file, and what must never be indexed.
    write(
        &area_a,
        "roadmap.md",
        "# Roadmap\n\nfirst line\nThe quasar parser comes next.\n",
    );
    write(&area_a, "src/main.rs", "fn main() { /* quasar */ }\n");
    write(
        &area_a,
        ".mcp.json",
        "{\"mcpServers\":{\"quasar\":{\"command\":\"x\"}}}\n",
    );
    write(&area_a, ".env", "QUASAR=1\n");
    write(
        &area_a,
        "node_modules/x/readme.md",
        "quasar in a dependency\n",
    );
    std::fs::write(area_a.join("blob.bin"), b"quasar\0\x01\x02binary").unwrap();
    std::fs::write(area_a.join("logo.png"), b"quasar").unwrap();
    std::fs::write(area_a.join("big.txt"), "quasar ".repeat(300_000)).unwrap();
    // Area B: the same word, to prove the scope.
    write(&area_b, "other.md", "# Other\n\nA quasar elsewhere.\n");
    // Bots: one enabled on A, one on B.
    let mut bots = vec![];
    for (id, slug, area) in [(BOT_A, "alpha-bot", A), (BOT_B, "beta-bot", B)] {
        let d = data.join("bots").join(slug);
        write(&d, "SOUL.md", &format!("# Soul of {slug}\n\nCalm.\n"));
        write(
            &d,
            "MEMORY.md",
            &format!("# Memory of {slug}\n\n- The quasar build uses npm.\n"),
        );
        write(
            &d,
            "istruzioni/checklist.md",
            "# Checklist\n\n1. Read the diff.\n",
        );
        bots.push((d, bot(id, slug, &[area])));
    }
    let mut chats = HashMap::new();
    chats.insert(
        A.to_string(),
        vec![conversation(
            CHAT_A,
            A,
            "Parser chat",
            "How is the quasar parser built?",
            "With a lexer.",
        )],
    );
    chats.insert(
        B.to_string(),
        vec![conversation(
            CHAT_B,
            B,
            "Other chat",
            "quasar in B?",
            "Yes.",
        )],
    );
    let mut sessions = HashMap::new();
    sessions.insert(
        A.to_string(),
        vec![session(
            SESSION_A,
            A,
            "Refactor",
            "Refactor the quasar parser",
        )],
    );
    let host = Arc::new(Fake {
        areas: Mutex::new(vec![
            Area {
                id: A.into(),
                root: area_a.clone(),
                missing: false,
            },
            Area {
                id: B.into(),
                root: area_b.clone(),
                missing: false,
            },
        ]),
        bots,
        chats: Mutex::new(chats),
        sessions,
    });
    let gate = gate(&data, true);
    Env {
        _dir: dir,
        root,
        data,
        area_a,
        area_b,
        host,
        gate,
    }
}

impl Env {
    fn index(&self) -> KnowledgeIndex {
        self.index_with(Arc::clone(&self.gate), vec![self.data.clone()])
    }
    fn index_with(&self, gate: Arc<WriteGate>, excluded: Vec<PathBuf>) -> KnowledgeIndex {
        KnowledgeIndex::new(
            gate,
            Arc::clone(&self.host) as Arc<dyn IndexHost>,
            IndexOptions {
                scan: ScanOptions::default(),
                excluded,
            },
        )
    }
}

fn find(index: &KnowledgeIndex, q: &str, areas: Option<&[&str]>) -> Vec<SearchHit> {
    index
        .search(&SearchQuery {
            query: q.into(),
            areas: areas.map(|a| a.iter().map(|s| s.to_string()).collect()),
            groups: None,
            limit: None,
        })
        .unwrap()
        .hits
}

fn refs(hits: &[SearchHit]) -> Vec<String> {
    let mut r: Vec<String> = hits.iter().map(|h| h.item_ref.clone()).collect();
    r.sort();
    r
}

/// Polls until `cond` (the watcher and the worker run on their own threads).
fn eventually(what: &str, mut cond: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        if cond() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("timed out waiting for {what}");
}

#[test]
fn a_query_finds_every_source_of_its_area_and_nothing_else() {
    let e = env();
    let index = e.index();
    assert!(index.process_pending());
    let s = index.status();
    assert_eq!(s.state, IndexState::Ready);
    assert!(!s.in_memory);
    assert!(e.data.join(INDEX_FILE).is_file());

    let hits = find(&index, "quasar", Some(&[A]));
    assert!(hits.iter().all(|h| h.area_id == A), "{hits:?}");
    assert_eq!(
        refs(&hits),
        vec![
            format!("chat:{CHAT_A}"),
            "file:roadmap.md".into(),
            "file:src/main.rs".into(),
            format!("memory:{BOT_A}:MEMORY.md"),
            format!("session:{SESSION_A}"),
        ]
    );
    let kind = |r: &str| hits.iter().find(|h| h.item_ref == r).unwrap().clone();
    let note = kind("file:roadmap.md");
    assert_eq!(note.kind, HitKind::Note);
    assert_eq!(note.group, SearchGroup::Notes);
    assert_eq!(note.title, "Roadmap");
    assert_eq!(note.line, Some(4));
    assert_eq!(note.term.as_deref(), Some("quasar"));
    assert!(note
        .snippet
        .iter()
        .any(|p| p.is_match && p.text == "quasar"));
    assert_eq!(kind("file:src/main.rs").kind, HitKind::File);
    assert_eq!(
        kind(&format!("memory:{BOT_A}:MEMORY.md")).group,
        SearchGroup::Memories
    );
    assert_eq!(kind(&format!("chat:{CHAT_A}")).group, SearchGroup::History);
    assert_eq!(kind(&format!("session:{SESSION_A}")).kind, HitKind::Session);

    // B sees only its own; no area filter sees both.
    let b = find(&index, "quasar", Some(&[B]));
    assert_eq!(
        refs(&b),
        vec![
            format!("chat:{CHAT_B}"),
            "file:other.md".into(),
            format!("memory:{BOT_B}:MEMORY.md"),
        ]
    );
    assert!(b.iter().all(|h| h.area_id == B));
    assert_eq!(find(&index, "quasar", None).len(), 8);
    assert!(find(&index, "quasar", Some(&[])).is_empty());
    assert!(find(
        &index,
        "quasar",
        Some(&["CCCCCCCC-0000-4000-8000-0000000000C3"])
    )
    .is_empty());

    // Group filter.
    let only = index
        .search(&SearchQuery {
            query: "quasar".into(),
            areas: Some(vec![A.into()]),
            groups: Some(vec![SearchGroup::Memories, SearchGroup::History]),
            limit: Some(2),
        })
        .unwrap();
    assert_eq!(only.hits.len(), 2);
    assert!(only.truncated);
    assert!(only.hits.iter().all(|h| h.group != SearchGroup::Notes));

    // Never indexed: tool payloads, hidden non-notes (.mcp.json, .env), excluded folders, binary,
    // images, files over 2 MB.
    assert!(find(&index, "toolpayloadword", None).is_empty());
    for r in [
        "file:.mcp.json",
        "file:.env",
        "file:node_modules/x/readme.md",
        "file:blob.bin",
        "file:logo.png",
        "file:big.txt",
    ] {
        assert!(
            !refs(&find(&index, "quasar", None)).contains(&r.to_string()),
            "{r}"
        );
    }
    // Prefix and diacritics-free matching.
    assert_eq!(find(&index, "quas", Some(&[A])).len(), 5);
    assert!(find(&index, "", Some(&[A])).is_empty());
}

#[test]
fn the_index_follows_edits_and_external_changes() {
    let e = env();
    let files = FilesService::with_options(Arc::clone(&e.gate), ScanOptions::default(), true);
    let index = e.index();
    {
        let i = index.clone();
        files.set_on_written(Arc::new(move |pid, paths| i.touch_paths(pid, paths, false)));
        let i = index.clone();
        files.set_on_changed(Arc::new(move |c| {
            i.touch_paths(&c.project_id, &c.paths, c.rescan)
        }));
    }
    let project = ProjectRef {
        id: A.into(),
        root_path: e.area_a.to_string_lossy().into_owned(),
    };
    files.ensure_watch(&project);
    index.start(Duration::ZERO);
    assert!(index.wait_idle(Duration::from_secs(10)));
    assert!(find(&index, "nebula", Some(&[A])).is_empty());

    // An edit through Cortex (the note editor's save).
    let read = files.read(&project, "roadmap.md").unwrap();
    files
        .write(
            &project,
            "roadmap.md",
            "# Roadmap\n\nThe nebula plan.\n",
            Some(&read.hash),
            Default::default(),
        )
        .unwrap();
    eventually("the edited note", || {
        refs(&find(&index, "nebula", Some(&[A]))) == vec!["file:roadmap.md".to_string()]
    });
    assert!(!refs(&find(&index, "quasar", Some(&[A]))).contains(&"file:roadmap.md".into()));

    // An external change (another editor, git): the watcher.
    write(
        &e.area_a,
        "notes/pulsar.md",
        "# Pulsar\n\nWritten outside Cortex.\n",
    );
    eventually("the external note", || {
        refs(&find(&index, "pulsar", Some(&[A]))) == vec!["file:notes/pulsar.md".to_string()]
    });
    std::fs::remove_file(e.area_a.join("notes/pulsar.md")).unwrap();
    eventually("the deleted note gone", || {
        find(&index, "pulsar", Some(&[A])).is_empty()
    });
    // A whole folder moved outside.
    write(&e.area_a, "docs/deep/comet.md", "# Comet\n");
    eventually("the new folder", || {
        find(&index, "comet", Some(&[A])).len() == 1
    });
    std::fs::rename(e.area_a.join("docs"), e.area_a.join("papers")).unwrap();
    eventually("the moved folder", || {
        refs(&find(&index, "comet", Some(&[A]))) == vec!["file:papers/deep/comet.md".to_string()]
    });

    // A chat that changes (Cortex's own write: the chat store's change hook).
    e.host.chats.lock().unwrap().get_mut(A).unwrap()[0] = conversation(
        CHAT_A,
        A,
        "Parser chat",
        "And the galaxy tokenizer?",
        "Later.",
    );
    index.touch_chats(A);
    eventually("the changed chat", || {
        refs(&find(&index, "galaxy", Some(&[A]))) == vec![format!("chat:{CHAT_A}")]
    });
    index.shutdown();
}

#[test]
fn a_deleted_or_unreadable_index_or_another_schema_is_rebuilt() {
    let e = env();
    let path = e.data.join(INDEX_FILE);
    let index = e.index();
    index.process_pending();
    let before = index.status().items;
    assert!(before >= 8, "{before}");
    let all = refs(&find(&index, "quasar", None));

    // Deleted while running: the next round notices and rebuilds from scratch.
    std::fs::remove_file(&path).unwrap();
    index.touch_memories();
    index.process_pending();
    assert!(path.is_file());
    assert_eq!(index.status().items, before);
    assert_eq!(refs(&find(&index, "quasar", None)), all);
    drop(index);

    // Deleted between two launches.
    std::fs::remove_file(&path).unwrap();
    let index = e.index();
    index.process_pending();
    assert_eq!(index.status().items, before);
    assert_eq!(refs(&find(&index, "quasar", None)), all);
    drop(index);

    // Another schema version (with a stale row that must not survive).
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute(
            "INSERT INTO items (area, ref, grp, kind, title, stamp) VALUES (?1, 'file:stale.md', 'notes', 'note', 'Stale', '1')",
            [A],
        )
        .unwrap();
        c.execute_batch("PRAGMA user_version = 999;").unwrap();
    }
    let index = e.index();
    index.process_pending();
    let c = rusqlite::Connection::open(&path).unwrap();
    let v: i64 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(v, SCHEMA_VERSION);
    let stale: i64 = c
        .query_row(
            "SELECT count(*) FROM items WHERE ref = 'file:stale.md'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(stale, 0);
    drop(c);
    assert_eq!(index.status().items, before);
    drop(index);

    // Not a database at all.
    std::fs::write(&path, b"this is not sqlite").unwrap();
    let index = e.index();
    index.process_pending();
    assert_eq!(index.status().state, IndexState::Ready);
    assert_eq!(refs(&find(&index, "quasar", None)), all);
}

#[test]
fn no_secret_of_the_registry_or_the_secret_store_reaches_the_index() {
    let e = env();
    // The secret store's file and the registry live in the data folder, which here sits inside an
    // area (the worst case: an area that contains the data folder).
    let secrets_file = e.data.join("secrets.json");
    let store = Arc::new(FileStore::new(&secrets_file).unwrap());
    let registry = McpRegistry::new(
        Arc::clone(&e.gate),
        Arc::clone(&store) as Arc<dyn SecretStore>,
    );
    let view = registry
        .save_entry(
            EntryInput {
                id: None,
                name: "docs".into(),
                transport: Transport::Stdio,
                command: "/usr/bin/true".into(),
                args: vec![],
                url: String::new(),
                env: vec![EnvInput {
                    key: "API_KEY".into(),
                    value: Some(SECRET.into()),
                    secret: true,
                }],
                headers: vec![],
                areas: vec![A.into()],
            },
            &|_| true,
        )
        .unwrap();
    assert!(!view.id.is_empty());
    assert!(std::fs::read_to_string(&secrets_file)
        .unwrap()
        .contains(SECRET));
    // An area whose root contains the data folder.
    e.host.areas.lock().unwrap().push(Area {
        id: "CCCCCCCC-0000-4000-8000-0000000000C3".into(),
        root: e.root.clone(),
        missing: false,
    });
    let index = e.index_with(
        Arc::clone(&e.gate),
        vec![e.data.clone(), secrets_file.clone()],
    );
    index.process_pending();
    assert!(index.status().items > 0);
    assert!(find(&index, SECRET, None).is_empty());
    assert!(find(&index, "zx81", None).is_empty());
    assert!(find(&index, "API_KEY", None).is_empty());
    // The area that contains the others indexes their notes, never the data folder.
    let c = find(
        &index,
        "quasar",
        Some(&["CCCCCCCC-0000-4000-8000-0000000000C3"]),
    );
    assert!(refs(&c).contains(&"file:alpha/roadmap.md".to_string()));
    assert!(c.iter().all(|h| !h.item_ref.starts_with("file:data/")));
    drop(index);
    // Byte by byte: not in the index file nor anything next to it.
    for entry in std::fs::read_dir(&e.data).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(INDEX_FILE) {
            let bytes = std::fs::read(entry.path()).unwrap();
            assert!(
                !bytes.windows(SECRET.len()).any(|w| w == SECRET.as_bytes()),
                "secret in {name}"
            );
        }
    }
}

#[test]
fn a_read_only_data_folder_keeps_the_index_in_memory() {
    let e = env();
    let ro = gate(&e.data, false);
    let index = e.index_with(ro, vec![e.data.clone()]);
    let seen: Arc<Mutex<Vec<IndexStatus>>> = Arc::default();
    {
        let s = Arc::clone(&seen);
        index.set_on_status(Arc::new(move |st| s.lock().unwrap().push(st.clone())));
    }
    index.process_pending();
    let s = index.status();
    assert!(s.in_memory);
    assert_eq!(s.state, IndexState::Ready);
    assert!(s.message.as_deref().unwrap().contains("read-only"));
    assert_eq!(find(&index, "quasar", Some(&[A])).len(), 5);
    assert!(!e.data.join(INDEX_FILE).exists());
    let names: Vec<_> = std::fs::read_dir(&e.data)
        .unwrap()
        .flatten()
        .map(|d| d.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.iter().all(|n| !n.contains("knowledge-index")),
        "{names:?}"
    );
    // Progress was reported: indexing, then ready.
    let states: Vec<IndexState> = seen.lock().unwrap().iter().map(|s| s.state).collect();
    assert!(states.contains(&IndexState::Indexing));
    assert_eq!(states.last(), Some(&IndexState::Ready));
}

#[test]
fn a_build_can_be_cancelled_and_resumed() {
    let e = env();
    for i in 0..300 {
        write(
            &e.area_b,
            &format!("many/n{i:03}.md"),
            &format!("# N{i}\n\nquasar {i}\n"),
        );
    }
    let index = e.index();
    {
        // Cancel as soon as the build reports that it started.
        let i = index.clone();
        let once = Arc::new(std::sync::atomic::AtomicBool::new(false));
        index.set_on_status(Arc::new(move |st| {
            if st.state == IndexState::Indexing
                && !once.swap(true, std::sync::atomic::Ordering::SeqCst)
            {
                i.cancel();
            }
        }));
    }
    index.process_pending();
    let s = index.status();
    assert_eq!(s.state, IndexState::Cancelled);
    assert!(s.items < 300, "{s:?}");
    // A small change afterwards does not hide that the index is incomplete.
    index.touch_chats(A);
    index.process_pending();
    assert_eq!(index.status().state, IndexState::Cancelled);
    index.resume();
    index.process_pending();
    let s = index.status();
    assert_eq!(s.state, IndexState::Ready);
    assert_eq!(s.done, s.total);
    assert!(s.items > 300, "{s:?}");
    assert_eq!(find(&index, "quasar", Some(&[B])).len(), 200);
    // Nothing queued: cancel is harmless, and a round with nothing to do is a no-op.
    index.cancel();
    assert!(!index.process_pending());
    assert_eq!(index.status().state, IndexState::Ready);
}

#[test]
fn areas_removed_from_cortex_leave_the_index() {
    let e = env();
    let index = e.index();
    index.process_pending();
    assert!(!find(&index, "quasar", Some(&[B])).is_empty());
    e.host.areas.lock().unwrap().retain(|a| a.id != B);
    index.touch_all();
    index.process_pending();
    assert!(find(&index, "quasar", Some(&[B])).is_empty());
    assert!(find(&index, "quasar", None).iter().all(|h| h.area_id == A));
}
