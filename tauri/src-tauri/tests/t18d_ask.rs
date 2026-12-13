//! T18d: Ask over the knowledge, `cortex_search` and `cortex_read`.
//!
//! - The scope matrix: the tools return only items of the caller's areas and refuse the others (an
//!   area outside the scope, a cite of another area, hidden files, paths outside the area, MCP).
//! - An Ask turn with the fake Claude (scenario `ask`, which really talks to the turn's server through
//!   the app's stdio relay): only the two tools, `--strict-mcp-config`, an answer with two citations
//!   that resolve to the cited item and lines; calls logged with sizes only.
//! - A bot turn: both tools in its list and prompt, `Read Glob Grep` kept (R-1), a search on an enabled
//!   area answered and one on a not-enabled area refused.
//!
//! All under /tmp with fixtures; no real `claude`, no keychain.

mod common;

use common::*;
use cortex_tauri_lib::ask::{self, AskConfig};
use cortex_tauri_lib::bots::mcp::{BotHost, HostProject};
use cortex_tauri_lib::bots::model::BotConfig;
use cortex_tauri_lib::bots::runner::{
    BotRunner, RequestOutcome, RunRequest, RunnerConfig, Trigger,
};
use cortex_tauri_lib::bots::store::{self as bot_store, BotStore, BotStoreConfig};
use cortex_tauri_lib::chat::model::{ChatKind, ChatSummary, Conversation, Role};
use cortex_tauri_lib::chat::store::{ChatStore, CreateChatOpts, ProjectRef, TurnStatus};
use cortex_tauri_lib::error::{CortexError, CortexResult};
use cortex_tauri_lib::hub::Hub;
use cortex_tauri_lib::knowledge::KnowledgeHost;
use cortex_tauri_lib::lock::EditLock;
use cortex_tauri_lib::mcp_registry::log::{self as mcp_log, McpCall, SeenCall};
use cortex_tauri_lib::search::sources::{Area, IndexHost};
use cortex_tauri_lib::search::tools::{self, AreaName, Scope};
use cortex_tauri_lib::search::{IndexOptions, KnowledgeIndex};
use cortex_tauri_lib::sessions::diff::SessionDiff;
use cortex_tauri_lib::sessions::store::SessionView;
use cortex_tauri_lib::tasks::{Task, TaskStore};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const A: &str = "AAAAAAAA-0000-4000-8000-0000000000A1";
const B: &str = "BBBBBBBB-0000-4000-8000-0000000000B2";
const SESSION_A: &str = "5E000000-0000-4000-8000-0000000000A1";
const T: Duration = Duration::from_secs(30);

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

fn relay() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_cortex-tauri"))
}

/* ---------- The fixture ---------- */

/// The real bot and chat stores, a Session fixture in A.
struct Host {
    areas: Vec<Area>,
    bots: Arc<BotStore>,
    chats: Arc<ChatStore>,
    sessions: HashMap<String, Vec<SessionView>>,
}

impl KnowledgeHost for Host {
    fn bots(&self) -> Vec<(PathBuf, BotConfig)> {
        self.bots
            .list()
            .into_iter()
            .map(|(slug, c)| (self.bots.root.join(slug), c))
            .collect()
    }
    fn chats(&self, project_id: &str) -> Vec<ChatSummary> {
        self.chats.list(project_id).chats
    }
    fn chat(&self, project_id: &str, chat_id: &str) -> CortexResult<Conversation> {
        self.chats.read_only(project_id, chat_id)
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

impl IndexHost for Host {
    fn areas(&self) -> Vec<Area> {
        self.areas.clone()
    }
    fn knowledge(&self) -> &dyn KnowledgeHost {
        self
    }
}

struct Env {
    _dir: tempfile::TempDir,
    data: PathBuf,
    alpha: PathBuf,
    log: PathBuf,
    mcp_out: PathBuf,
    bots: Arc<BotStore>,
    chats: Arc<ChatStore>,
    index: KnowledgeIndex,
    bot_a: BotConfig,
    calls: Arc<Mutex<Vec<McpCall>>>,
}

fn names() -> Vec<AreaName> {
    vec![
        AreaName {
            id: A.into(),
            name: "Alpha".into(),
        },
        AreaName {
            id: B.into(),
            name: "Beta".into(),
        },
    ]
}

fn draft(name: &str, enabled: &[&str]) -> cortex_tauri_lib::bots::model::BotDraft {
    let mut d = bot_store::templates()
        .into_iter()
        .find(|t| t.key == "tester")
        .unwrap()
        .draft;
    d.name = name.into();
    d.triggers.schedules.clear();
    d.enabled_projects = enabled.iter().map(|s| s.to_string()).collect();
    d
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

fn project(id: &str, root: &Path) -> ProjectRef {
    ProjectRef {
        id: id.into(),
        root_path: root.to_string_lossy().into_owned(),
    }
}

#[cfg(unix)]
fn env() -> Env {
    let dir = tmp();
    let root = dir.path().to_path_buf();
    let data = root.join("data");
    let alpha = root.join("alpha");
    let beta = root.join("beta");
    std::fs::create_dir_all(&data).unwrap();
    // Area A: notes (one long), and what must never be readable.
    write(
        &alpha,
        "roadmap.md",
        "# Roadmap\n\nfirst line\nThe quasar parser comes next.\nThen the tests.\n",
    );
    let mut long = String::from("# Plan\n");
    for i in 2..=900 {
        if i == 700 {
            long.push_str("The quasar launch is on line 700.\n");
        } else {
            long.push_str(&format!("line {i} of the plan\n"));
        }
    }
    write(&alpha, "notes/plan (v2).md", &long);
    write(&alpha, ".env", "QUASAR_TOKEN=local\n");
    write(&alpha, ".mcp.json", "{\"mcpServers\":{\"quasar\":{}}}\n");
    write(
        &alpha,
        "node_modules/x/readme.md",
        "quasar in a dependency\n",
    );
    std::fs::write(alpha.join("blob.bin"), b"quasar\0\x01binary").unwrap();
    // Area B: the same word, to prove the scope; a link from A into B.
    write(&beta, "other.md", "# Other\n\nA quasar elsewhere.\n");
    std::os::unix::fs::symlink(beta.join("other.md"), alpha.join("leak.md")).unwrap();
    // A folder link out of the area: what is under it is not the area's.
    std::os::unix::fs::symlink(&beta, alpha.join("door")).unwrap();

    let gate = isolated_gate(&data);
    let bots = BotStore::new(Arc::clone(&gate), BotStoreConfig { trash_dir: None });
    let (_, bot_a) = bots.create(draft("Scout", &[A])).unwrap();
    let (_, bot_b) = bots.create(draft("Other", &[B])).unwrap();
    write(
        &bots.dir(&bot_a.id).unwrap(),
        "MEMORY.md",
        "# Memory\n\n- the quasar demo is on Friday\n",
    );
    write(
        &bots.dir(&bot_b.id).unwrap(),
        "MEMORY.md",
        "# Memory\n\n- quasar secrets of beta\n",
    );

    let log = root.join("argv.log");
    let mcp_out = root.join("mcp-out.jsonl");
    let mut cfg = config("ask", &log);
    cfg.env.push((
        "FAKE_CLAUDE_MCP_OUT".into(),
        mcp_out.to_string_lossy().into_owned(),
    ));
    let chats = ChatStore::new(Arc::clone(&gate), EditLock::new(), cfg);

    // A chat in each area (their user text is indexed).
    for (id, root, text) in [
        (A, &alpha, "Where is the quasar plan? [scenario:ok]"),
        (B, &beta, "Beta quasar budget [scenario:ok]"),
    ] {
        let p = project(id, root);
        let c = chats.create(&p, CreateChatOpts::default()).unwrap();
        let col = Collector::new();
        chats.send(&p, &c.id, text, col.sink()).unwrap();
        col.wait_finished(T);
    }

    let mut sessions = HashMap::new();
    sessions.insert(
        A.to_string(),
        vec![session(
            SESSION_A,
            A,
            "Quasar refactor",
            "Refactor the quasar module",
        )],
    );
    let host = Arc::new(Host {
        areas: vec![
            Area {
                id: A.into(),
                root: alpha.clone(),
                missing: false,
            },
            Area {
                id: B.into(),
                root: beta.clone(),
                missing: false,
            },
        ],
        bots: Arc::clone(&bots),
        chats: Arc::clone(&chats),
        sessions,
    });
    let index = KnowledgeIndex::new(
        Arc::clone(&gate),
        host,
        IndexOptions {
            excluded: vec![data.clone()],
            ..Default::default()
        },
    );
    index.start(Duration::ZERO);
    assert!(index.wait_idle(T));

    let calls: Arc<Mutex<Vec<McpCall>>> = Arc::default();
    let sink = Arc::clone(&calls);
    chats.set_ask_planner(ask::planner(AskConfig {
        run_dir: data.join(".run"),
        relay: Some(relay()),
        index: index.clone(),
        areas: Arc::new(names),
        log: Some(Arc::new(move |c| {
            sink.lock().unwrap().extend(c.iter().cloned())
        })),
        model: None,
    }));
    Env {
        _dir: dir,
        data,
        alpha,
        log,
        mcp_out,
        bots,
        chats,
        index,
        bot_a,
        calls,
    }
}

fn scope(enabled: &[&str]) -> Scope {
    Scope {
        known: names(),
        enabled: enabled.iter().map(|s| s.to_string()).collect(),
    }
}

fn run(e: &Env, s: &Scope, tool: &str, args: Value) -> Result<Value, String> {
    let (out, _) = tools::call(&e.index, s, tool, &args);
    out.map(|t| serde_json::from_str(&t).unwrap())
}

fn hit_areas(v: &Value) -> Vec<String> {
    v["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["areaID"].as_str().unwrap().to_string())
        .collect()
}

/* ---------- The scope matrix ---------- */

#[cfg(unix)]
#[test]
fn search_returns_only_enabled_areas_and_refuses_others() {
    let e = env();
    let only_a = scope(&[A]);
    let v = run(&e, &only_a, "cortex_search", json!({ "query": "quasar" })).unwrap();
    let areas = hit_areas(&v);
    assert!(!areas.is_empty());
    assert!(areas.iter().all(|a| a == A), "{v}");
    let groups: Vec<&str> = v["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["group"].as_str().unwrap())
        .collect();
    for g in ["notes", "memories", "history"] {
        assert!(groups.contains(&g), "no {g} hit: {v}");
    }
    // Never hidden files, dependencies, binaries, the other area's bot memory.
    let refs: Vec<&str> = v["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["ref"].as_str().unwrap())
        .collect();
    assert!(!refs.iter().any(|r| r.contains(".env")
        || r.contains(".mcp.json")
        || r.contains("node_modules")
        || r.contains("blob.bin")));
    let text = v.to_string();
    assert!(!text.contains("secrets of beta") && !text.contains("Beta quasar budget"));
    // Every hit has a cite of its own area and line.
    for h in v["hits"].as_array().unwrap() {
        let c = tools::parse_cite(h["cite"].as_str().unwrap()).unwrap();
        assert_eq!(c.area, A);
        assert_eq!(c.item_ref, h["ref"].as_str().unwrap());
    }
    // One group only.
    let mem = run(
        &e,
        &only_a,
        "cortex_search",
        json!({ "query": "quasar", "group": "memories" }),
    )
    .unwrap();
    assert!(mem["hits"]
        .as_array()
        .unwrap()
        .iter()
        .all(|h| h["group"] == "memories"));
    assert_eq!(mem["hits"].as_array().unwrap().len(), 1);
    // Limit 1.
    let one = run(
        &e,
        &only_a,
        "cortex_search",
        json!({ "query": "quasar", "limit": 1 }),
    )
    .unwrap();
    assert_eq!(one["hits"].as_array().unwrap().len(), 1);
    // The not-enabled area: refused, by id or by name; unknown area; MCP group.
    for area in [B, "Beta"] {
        let err = run(
            &e,
            &only_a,
            "cortex_search",
            json!({ "query": "quasar", "projectID": area }),
        )
        .unwrap_err();
        assert!(err.starts_with("Refused") && err.contains("Beta"), "{err}");
    }
    let err = run(
        &e,
        &only_a,
        "cortex_search",
        json!({ "query": "quasar", "projectID": "CCCCCCCC-0000-4000-8000-0000000000C3" }),
    )
    .unwrap_err();
    assert!(err.starts_with("Unknown area"), "{err}");
    let err = run(
        &e,
        &only_a,
        "cortex_search",
        json!({ "query": "quasar", "group": "mcp" }),
    )
    .unwrap_err();
    assert!(err.contains("live sources"), "{err}");
    assert!(run(&e, &only_a, "cortex_search", json!({})).is_err());
    // No area at all.
    let err = run(
        &e,
        &scope(&[]),
        "cortex_search",
        json!({ "query": "quasar" }),
    )
    .unwrap_err();
    assert!(err.contains("No area"), "{err}");
    // Both areas enabled: both come back; one named: only that one.
    let both = run(
        &e,
        &scope(&[A, B]),
        "cortex_search",
        json!({ "query": "quasar", "limit": 50 }),
    )
    .unwrap();
    let areas = hit_areas(&both);
    assert!(areas.iter().any(|a| a == A) && areas.iter().any(|a| a == B));
    let just_b = run(
        &e,
        &scope(&[A, B]),
        "cortex_search",
        json!({ "query": "quasar", "projectID": B }),
    )
    .unwrap();
    assert!(hit_areas(&just_b).iter().all(|a| a == B));
}

#[cfg(unix)]
#[test]
fn read_returns_only_enabled_items_with_lines_and_cites() {
    let e = env();
    let only_a = scope(&[A]);
    // A note by ref, with line numbers and a cite of the lines returned.
    let v = run(
        &e,
        &only_a,
        "cortex_read",
        json!({ "ref": "file:roadmap.md" }),
    )
    .unwrap();
    assert_eq!(v["areaID"], A);
    assert_eq!(v["title"], "Roadmap");
    assert_eq!(v["totalLines"], 5);
    assert!(v["text"]
        .as_str()
        .unwrap()
        .contains("    4\tThe quasar parser comes next."));
    let c = tools::parse_cite(v["cite"].as_str().unwrap()).unwrap();
    assert_eq!(
        (c.area.as_str(), c.item_ref.as_str(), c.lines),
        (A, "file:roadmap.md", Some((1, 5)))
    );
    // A range, by path.
    let v = run(
        &e,
        &only_a,
        "cortex_read",
        json!({ "path": "roadmap.md", "fromLine": 4, "toLine": 4 }),
    )
    .unwrap();
    assert_eq!(v["text"], "    4\tThe quasar parser comes next.\n");
    // A cite (from a search hit) reads its lines.
    let hits = run(
        &e,
        &only_a,
        "cortex_search",
        json!({ "query": "launch", "group": "notes" }),
    )
    .unwrap();
    let cite = hits["hits"][0]["cite"].as_str().unwrap().to_string();
    assert!(cite.contains("#L700-700"), "{cite}");
    let v = run(&e, &only_a, "cortex_read", json!({ "ref": cite })).unwrap();
    assert_eq!(v["text"], "  700\tThe quasar launch is on line 700.\n");
    assert_eq!(v["ref"], "file:notes/plan (v2).md");
    // A long item comes in parts.
    let v = run(
        &e,
        &only_a,
        "cortex_read",
        json!({ "path": "notes/plan (v2).md" }),
    )
    .unwrap();
    assert_eq!(v["toLine"], tools::READ_MAX_LINES as u64);
    assert_eq!(v["truncated"], true);
    assert_eq!(v["nextFromLine"], tools::READ_MAX_LINES as u64 + 1);
    let err = run(
        &e,
        &only_a,
        "cortex_read",
        json!({ "path": "roadmap.md", "fromLine": 99 }),
    )
    .unwrap_err();
    assert!(err.contains("only 5 lines"), "{err}");
    // Memories, chats and Sessions of A.
    let mem = format!("memory:{}:MEMORY.md", e.bot_a.id.to_uppercase());
    let v = run(&e, &only_a, "cortex_read", json!({ "ref": mem })).unwrap();
    assert!(v["text"].as_str().unwrap().contains("quasar demo"));
    let v = run(
        &e,
        &only_a,
        "cortex_read",
        json!({ "group": "history", "id": SESSION_A }),
    )
    .unwrap();
    assert_eq!(v["kind"], "session");
    let chat_a = e.chats.list(A).chats[0].id.clone();
    let v = run(
        &e,
        &only_a,
        "cortex_read",
        json!({ "ref": format!("chat:{chat_a}") }),
    )
    .unwrap();
    assert!(v["text"].as_str().unwrap().contains("quasar plan"));

    // Refusals: the other area (by projectID, by cite), its chat, its bot's memory.
    let err = run(
        &e,
        &only_a,
        "cortex_read",
        json!({ "ref": "file:other.md", "projectID": B }),
    )
    .unwrap_err();
    assert!(err.starts_with("Refused"), "{err}");
    let err = run(
        &e,
        &only_a,
        "cortex_read",
        json!({ "ref": tools::cite(B, "file:other.md", 1, 3) }),
    )
    .unwrap_err();
    assert!(err.starts_with("Refused"), "{err}");
    let chat_b = e.chats.list(B).chats[0].id.clone();
    let other_bot = e
        .bots
        .list()
        .into_iter()
        .find(|(_, c)| c.name == "Other")
        .unwrap()
        .1;
    for r in [
        "file:other.md".to_string(),
        format!("chat:{chat_b}"),
        format!("memory:{}:MEMORY.md", other_bot.id.to_uppercase()),
        // Never: hidden files, paths out of the area, a link out of it, dependencies.
        "file:.env".into(),
        "file:.mcp.json".into(),
        "file:../beta/other.md".into(),
        format!("file:{}", e.alpha.join("roadmap.md").display()),
        "file:leak.md".into(),
        "file:door/other.md".into(),
        "file:node_modules/x/readme.md".into(),
    ] {
        let err = run(&e, &only_a, "cortex_read", json!({ "ref": r })).unwrap_err();
        assert!(err.starts_with("Not found"), "{r}: {err}");
    }
    let err = run(
        &e,
        &only_a,
        "cortex_read",
        json!({ "ref": "file:blob.bin" }),
    )
    .unwrap_err();
    assert!(err.contains("cannot be read as text"), "{err}");
    let err = run(&e, &only_a, "cortex_read", json!({ "ref": "mcp:quasar" })).unwrap_err();
    assert!(err.contains("live sources"), "{err}");
    let err = run(
        &e,
        &only_a,
        "cortex_read",
        json!({ "ref": "https://example.com" }),
    )
    .unwrap_err();
    assert!(err.starts_with("Invalid"), "{err}");
    // With both areas enabled the B note is found by its plain ref.
    let v = run(
        &e,
        &scope(&[A, B]),
        "cortex_read",
        json!({ "ref": "file:other.md" }),
    )
    .unwrap();
    assert_eq!(v["areaID"], B);
}

#[test]
fn stream_copies_of_knowledge_calls_are_left_to_the_server_log() {
    let seen = |tool: &str| SeenCall {
        started: chrono::Utc::now(),
        server: "cortex".into(),
        tool: tool.into(),
        ok: true,
        duration_ms: 1,
    };
    let calls = mcp_log::attribute(
        &[
            seen("cortex_search"),
            seen("cortex_read"),
            seen("cortex_list_projects"),
        ],
        "bot",
        "B1",
        None,
        &[],
    );
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].tool, "cortex_list_projects");
}

/* ---------- Ask with the fake Claude ---------- */

fn last_answer(c: &Conversation) -> String {
    c.messages
        .iter()
        .rev()
        .find(|m| m.role == Role::Assistant)
        .map(|m| m.text.clone())
        .unwrap_or_default()
}

/// The `cortex:` link targets of an answer, in order.
fn cites_in(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest = text;
    while let Some(i) = rest.find("](cortex:") {
        let tail = &rest[i + 2..];
        let end = tail.find(')').unwrap();
        out.push(tail[..end].to_string());
        rest = &tail[end..];
    }
    out
}

#[cfg(unix)]
#[test]
fn ask_answers_with_citations_that_open_the_cited_lines() {
    let e = env();
    let p = project(A, &e.alpha);
    let s = e
        .chats
        .create(
            &p,
            CreateChatOpts {
                kind: Some(ChatKind::Ask),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(s.kind, Some(ChatKind::Ask));
    // Its tools and folder are fixed.
    assert!(e
        .chats
        .set_mode(
            A,
            &s.id,
            cortex_tauri_lib::chat::model::ChatMode::Edit,
            true
        )
        .is_err());
    let col = Collector::new();
    e.chats
        .send(&p, &s.id, "What do we know about the quasar?", col.sink())
        .unwrap();
    col.wait_finished(T);
    assert_eq!(col.status(), Some(TurnStatus::Complete));

    // Only Cortex's server, only the two tools, no built-in tool, no folder access.
    let calls = e.calls_log();
    let (args, cwd) = calls.last().unwrap();
    assert_eq!(arg_after(args, "--tools").as_deref(), Some(""));
    assert_eq!(
        arg_after(args, "--allowedTools").as_deref(),
        Some("mcp__cortex__cortex_search mcp__cortex__cortex_read")
    );
    let dis = arg_after(args, "--disallowedTools").unwrap();
    for t in ["Read", "Glob", "Grep", "Bash", "Edit", "Write", "WebFetch"] {
        assert!(dis.split(' ').any(|x| x == t), "{t} not denied: {dis}");
    }
    assert!(args.contains(&"--strict-mcp-config".to_string()));
    assert!(!args.iter().any(|a| a == "--add-dir"));
    assert_eq!(
        arg_after(args, "--permission-mode").as_deref(),
        Some("default")
    );
    let sys = arg_after(args, "--append-system-prompt").unwrap();
    assert!(sys.contains("“Alpha”") && sys.contains("cite"), "{sys}");
    assert_eq!(
        Path::new(cwd).canonicalize().unwrap(),
        e.alpha.canonicalize().unwrap()
    );
    // The turn's configuration and socket are gone.
    assert!(!Path::new(&arg_after(args, "--mcp-config").unwrap()).exists());

    // The server answered the real calls: one search, two reads.
    let out = std::fs::read_to_string(&e.mcp_out).unwrap();
    let resp: Vec<Value> = out
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .filter(|v: &Value| v.get("result").and_then(|r| r.get("content")).is_some())
        .collect();
    assert_eq!(resp.len(), 3, "{out}");
    assert!(
        resp.iter().all(|r| r["result"]["isError"] == false),
        "{out}"
    );

    // Two numbered citations, each resolving to its item and lines in A.
    let conv = e.chats.read_only(A, &s.id).unwrap();
    assert_eq!(conv.kind, Some(ChatKind::Ask));
    let answer = last_answer(&conv);
    assert!(
        answer.contains("[1](cortex:") && answer.contains("[2](cortex:"),
        "{answer}"
    );
    let cites = cites_in(&answer);
    assert_eq!(cites.len(), 2);
    let mut items = vec![];
    for c in &cites {
        let parsed = tools::parse_cite(c).unwrap();
        assert_eq!(parsed.area, A);
        let (from, to) = parsed.lines.unwrap();
        let v = run(&e, &scope(&[A]), "cortex_read", json!({ "ref": c })).unwrap();
        assert_eq!(
            (v["fromLine"].as_u64(), v["toLine"].as_u64()),
            (Some(from as u64), Some(to as u64))
        );
        // The cited lines hold the word (or, for a title match, the item's title does).
        let found = format!("{} {}", v["text"], v["title"]).to_lowercase();
        assert!(found.contains("quasar"), "{v}");
        items.push(parsed.item_ref);
    }
    assert_ne!(items[0], items[1]);

    // Logged like other MCP calls: kind, chat, area, sizes only.
    let logged = e.calls.lock().unwrap().clone();
    assert_eq!(logged.len(), 3);
    assert_eq!(logged[0].tool, "cortex_search");
    assert_eq!(logged[0].query_length, Some("quasar".len() as u32));
    assert!(logged[0].results.unwrap() >= 2);
    assert!(logged.iter().all(|c| c.agent_kind == "chat"
        && c.agent_id == s.id.to_uppercase()
        && c.area.as_deref() == Some(A)
        && c.server == "cortex"
        && c.ok));
    assert!(logged[1..]
        .iter()
        .all(|c| c.tool == "cortex_read" && c.query_length.is_none()));
    let text = serde_json::to_string(&logged).unwrap();
    assert!(
        !text.contains("quasar\"") && !text.contains("cortex:"),
        "{text}"
    );
    let _ = &e.data;
}

#[cfg(unix)]
#[test]
fn ask_without_a_planner_does_not_start() {
    let e = env();
    let bare = ChatStore::new(
        isolated_gate(&e.data),
        EditLock::new(),
        config("ask", &e.log),
    );
    let p = project(A, &e.alpha);
    let s = bare
        .create(
            &p,
            CreateChatOpts {
                kind: Some(ChatKind::Ask),
                ..Default::default()
            },
        )
        .unwrap();
    let col = Collector::new();
    bare.send(&p, &s.id, "quasar?", col.sink()).unwrap();
    col.wait_finished(T);
    assert_eq!(col.status(), Some(TurnStatus::Failed));
}

impl Env {
    fn calls_log(&self) -> Vec<(Vec<String>, String)> {
        let text = std::fs::read_to_string(&self.log).unwrap_or_default();
        common::fake_log_blocks(&text)
            .filter(|b| !b.trim().is_empty())
            .map(|b| {
                let (args, cwd) = b.split_once("--cwd--\n").unwrap();
                (
                    args.lines().map(|a| a.replace('\u{1e}', "\n")).collect(),
                    cwd.trim_end().to_string(),
                )
            })
            .collect()
    }
}

/* ---------- Bots ---------- */

struct BotFake {
    roots: Vec<(String, String, String)>,
    index: KnowledgeIndex,
    calls: Mutex<Vec<McpCall>>,
}

fn nope<T>() -> CortexResult<T> {
    Err(CortexError::NotAvailable("not in this test".into()))
}

impl BotHost for BotFake {
    fn projects(&self) -> Vec<HostProject> {
        self.roots
            .iter()
            .map(|(id, name, root)| HostProject {
                id: id.clone(),
                name: name.clone(),
                root_path: root.clone(),
                missing: false,
            })
            .collect()
    }
    fn project_status(&self, id: &str) -> CortexResult<Value> {
        Ok(json!({ "id": id, "chats": [], "terminals": [], "sessions": [] }))
    }
    fn read_chat(&self, _p: &str, _c: &str) -> CortexResult<Value> {
        nope()
    }
    fn session_project(&self, _s: &str) -> Option<String> {
        None
    }
    fn session_diff(&self, _s: &str) -> CortexResult<Value> {
        nope()
    }
    fn chat_writes_main(&self, _p: &str, _c: &str) -> CortexResult<bool> {
        Ok(false)
    }
    fn new_chat_writes_main(&self, _p: &str) -> bool {
        false
    }
    fn start_session(
        &self,
        _b: &BotConfig,
        _p: &str,
        _x: &str,
        _a: Option<&str>,
    ) -> CortexResult<String> {
        nope()
    }
    fn open_terminal(
        &self,
        _b: &BotConfig,
        _p: &str,
        _x: &str,
        _s: Option<&str>,
    ) -> CortexResult<String> {
        nope()
    }
    fn send_to_chat(
        &self,
        _b: &BotConfig,
        _p: &str,
        _c: Option<&str>,
        _t: &str,
    ) -> CortexResult<String> {
        nope()
    }
    fn merge_session(&self, _s: &str) -> CortexResult<String> {
        nope()
    }
    fn task_created(&self, _t: &Task) {}
    fn task_replied(&self, _t: &Task) {}
    fn mcp_calls(&self, calls: &[McpCall]) {
        self.calls.lock().unwrap().extend(calls.iter().cloned());
    }
    fn knowledge(&self) -> Option<KnowledgeIndex> {
        Some(self.index.clone())
    }
}

#[cfg(unix)]
#[test]
fn bots_get_both_tools_keep_read_glob_grep_and_stay_in_scope() {
    let e = env();
    let root = e.data.parent().unwrap().to_path_buf();
    let log = root.join("bot-argv.log");
    let mcp_in = root.join("bot-mcp-in.jsonl");
    let mcp_out = root.join("bot-mcp-out.jsonl");
    let reqs = [
        json!({ "jsonrpc": "2.0", "id": 20, "method": "tools/call", "params": { "name": "cortex_search", "arguments": { "query": "quasar", "projectID": A } } }),
        json!({ "jsonrpc": "2.0", "id": 21, "method": "tools/call", "params": { "name": "cortex_search", "arguments": { "query": "quasar", "projectID": B } } }),
        json!({ "jsonrpc": "2.0", "id": 22, "method": "tools/call", "params": { "name": "cortex_read", "arguments": { "ref": "file:other.md", "projectID": B } } }),
        json!({ "jsonrpc": "2.0", "id": 23, "method": "tools/call", "params": { "name": "cortex_read", "arguments": { "ref": "file:roadmap.md" } } }),
    ];
    std::fs::write(
        &mcp_in,
        reqs.iter().map(|r| format!("{r}\n")).collect::<String>(),
    )
    .unwrap();
    let gate = isolated_gate(&e.data);
    let hub = Hub::new(Arc::clone(&gate));
    let tasks = TaskStore::new(Arc::clone(&gate));
    let runner = BotRunner::new(
        Arc::clone(&e.bots),
        tasks,
        hub,
        RunnerConfig {
            claude_bin: Some(fake_claude()),
            env: vec![
                ("FAKE_CLAUDE_SCENARIO".into(), "bot_mcp".into()),
                ("FAKE_CLAUDE_LOG".into(), log.to_string_lossy().into_owned()),
                (
                    "FAKE_CLAUDE_MCP".into(),
                    mcp_in.to_string_lossy().into_owned(),
                ),
                (
                    "FAKE_CLAUDE_MCP_OUT".into(),
                    mcp_out.to_string_lossy().into_owned(),
                ),
            ],
            kill_timeout: Duration::from_millis(800),
            relay: Some(relay()),
            turn_timeout: Duration::from_secs(20),
            ..Default::default()
        },
    );
    let host = Arc::new(BotFake {
        roots: vec![
            (
                A.into(),
                "Alpha".into(),
                e.alpha.to_string_lossy().into_owned(),
            ),
            (
                B.into(),
                "Beta".into(),
                root.join("beta").to_string_lossy().into_owned(),
            ),
        ],
        index: e.index.clone(),
        calls: Mutex::default(),
    });
    runner.set_host(host.clone() as Arc<dyn BotHost>);
    let out = runner
        .request(RunRequest {
            bot_id: e.bot_a.id.clone(),
            trigger: Trigger::Manual,
            prompt: "Look around".into(),
        })
        .unwrap();
    assert!(matches!(out, RequestOutcome::Started { .. }));
    assert!(eventually(T, || !runner.is_active(&e.bot_a.id)));

    // The turn's arguments: Read Glob Grep kept (R-1), Cortex's server allowed, both tools in the prompt.
    let text = std::fs::read_to_string(&log).unwrap();
    let block = common::fake_log_blocks(&text).next().unwrap();
    let args: Vec<String> = block
        .split_once("--cwd--\n")
        .unwrap()
        .0
        .lines()
        .map(|a| a.replace('\u{1e}', "\n"))
        .collect();
    assert_eq!(
        arg_after(&args, "--tools").as_deref(),
        Some("Read,Glob,Grep")
    );
    assert_eq!(
        arg_after(&args, "--allowedTools").as_deref(),
        Some("Read Glob Grep mcp__cortex")
    );
    let sys = arg_after(&args, "--append-system-prompt").unwrap();
    assert!(
        sys.contains("`cortex_search`") && sys.contains("`cortex_read`"),
        "{sys}"
    );

    // The server lists both tools; enabled area answered, the other refused.
    let out = std::fs::read_to_string(&mcp_out).unwrap();
    let resp: Vec<Value> = out
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let by_id = |id: i64| {
        resp.iter()
            .find(|r| r["id"] == id)
            .cloned()
            .unwrap_or_else(|| panic!("no answer {id}: {out}"))
    };
    let names: Vec<String> = by_id(1)["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    assert!(names.contains(&"cortex_search".into()) && names.contains(&"cortex_read".into()));
    assert!(names.contains(&"cortex_remember".into()));
    assert_eq!(by_id(20)["result"]["isError"], false);
    let found: Value =
        serde_json::from_str(by_id(20)["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(!found["hits"].as_array().unwrap().is_empty());
    assert!(hit_areas(&found).iter().all(|a| a == A));
    for id in [21, 22] {
        assert_eq!(by_id(id)["result"]["isError"], true);
        assert!(by_id(id)["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("Refused"));
    }
    assert_eq!(by_id(23)["result"]["isError"], false);

    // Logged with the bot, sizes only.
    let logged = host.calls.lock().unwrap().clone();
    assert_eq!(logged.len(), 4);
    assert!(logged
        .iter()
        .all(|c| c.agent_kind == "bot" && c.agent_id == e.bot_a.id.to_uppercase()));
    assert_eq!(logged.iter().filter(|c| !c.ok).count(), 2);
    assert_eq!(logged[0].query_length, Some(6));
    assert_eq!(logged[0].area.as_deref(), Some(A));
    assert!(!serde_json::to_string(&logged).unwrap().contains("roadmap"));
}
