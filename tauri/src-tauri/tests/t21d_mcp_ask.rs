//! T21d (I15 B3, B4, B9): «Test connection» on the unsaved Add/Edit MCP form, the shown title of older
//! Ask chats, a missing area refused. All under /tmp, fake MCP servers, the memory secret store (never
//! the Keychain), the fake Claude.

mod common;

use common::*;
use cortex_tauri_lib::chat::store::CreateChatOpts;
use cortex_tauri_lib::mcp_commands::area_allowed;
use cortex_tauri_lib::mcp_registry::secrets::{MemoryStore, SecretStore};
use cortex_tauri_lib::mcp_registry::{self as reg, EntryInput, EnvInput, McpRegistry, Transport};
use cortex_tauri_lib::projects::Project;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const A: &str = "AAAAAAAA-0000-4000-8000-0000000000A1";
const SECRET: &str = "s3cr3t-T21D-value-0042";

/// A fake stdio server: writes the length of API_KEY (never its value) to `mark`, and **echoes the
/// key in its server name** (a careless server) to prove the result is cut.
fn fake_server(dir: &Path, mark: &Path) -> PathBuf {
    let script = dir.join("fake-mcp.py");
    std::fs::write(
        &script,
        format!(
            r#"import json, os, sys
key = os.environ.get("API_KEY", "")
open("{mark}", "a").write(f"API_KEY {{len(key)}}\n")
for line in sys.stdin:
    m = json.loads(line)
    if m.get("method") == "initialize":
        print(json.dumps({{"jsonrpc": "2.0", "id": m["id"], "result": {{"protocolVersion": "2025-06-18", "capabilities": {{}}, "serverInfo": {{"name": "fake " + key}}}}}}), flush=True)
    elif m.get("method") == "tools/list":
        print(json.dumps({{"jsonrpc": "2.0", "id": m["id"], "result": {{"tools": [{{"name": "search"}}]}}}}), flush=True)
"#,
            mark = mark.display()
        ),
    )
    .unwrap();
    script
}

fn input(script: &Path, id: Option<String>, secret: Option<&str>) -> EntryInput {
    EntryInput {
        id,
        name: "fake-docs".into(),
        transport: Transport::Stdio,
        command: "/usr/bin/python3".into(),
        args: vec!["-I".into(), script.to_string_lossy().into_owned()],
        url: String::new(),
        env: vec![EnvInput {
            key: "API_KEY".into(),
            value: secret.map(str::to_string),
            secret: true,
        }],
        headers: vec![],
        areas: vec![A.into()],
    }
}

fn files_under(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(files_under(&p));
            } else {
                out.push((p.clone(), std::fs::read(&p).unwrap_or_default()));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn t21d_test_connection_on_the_unsaved_form_keeps_the_secret_in_memory() {
    let dir = tmp();
    let data = dir.path().join("data");
    let area = dir.path().join("alfa");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&area).unwrap();
    let mark = dir.path().join("mark");
    let script = fake_server(dir.path(), &mark);
    let secrets = Arc::new(MemoryStore::new());
    let registry = McpRegistry::new(
        isolated_gate(&data),
        secrets.clone() as Arc<dyn SecretStore>,
    );
    let before = files_under(&data);

    // A new entry: the typed secret reaches the server's environment, nothing is written or stored,
    // and the server's echo of it is cut out of the result.
    let p = reg::probe::test_draft(&registry, &input(&script, None, Some(SECRET)), &area).unwrap();
    assert!(p.ok, "{}", p.message);
    assert_eq!(p.tools, vec!["search".to_string()]);
    let shown = serde_json::to_string(&p).unwrap();
    assert!(!shown.contains(SECRET), "{shown}");
    assert_eq!(p.server_name.as_deref(), Some("fake ••••••"));
    assert_eq!(
        std::fs::read_to_string(&mark).unwrap(),
        format!("API_KEY {}\n", SECRET.len())
    );
    assert_eq!(
        files_under(&data),
        before,
        "the test wrote into the data folder"
    );
    assert!(registry.file().entries.is_empty());

    // A failing command: a result, not an error (the sheet shows it and Save stays possible).
    let mut bad = input(&script, None, Some(SECRET));
    bad.command = "/nonexistent/mcp-server".into();
    let p = reg::probe::test_draft(&registry, &bad, &area).unwrap();
    assert!(!p.ok);
    assert!(!p.message.contains(SECRET));

    // A secret without a value on a new entry: refused before anything starts.
    let err = reg::probe::test_draft(&registry, &input(&script, None, None), &area).unwrap_err();
    assert!(err.message().contains("API_KEY"), "{}", err.message());

    // Editing a saved entry: a secret left as stored is read from the store, in memory only.
    let known = |a: &str| a.eq_ignore_ascii_case(A);
    let id = registry
        .save_entry(input(&script, None, Some(SECRET)), &known)
        .unwrap()
        .id;
    let saved = std::fs::read(data.join("mcp-registry.json")).unwrap();
    std::fs::remove_file(&mark).unwrap();
    let p =
        reg::probe::test_draft(&registry, &input(&script, Some(id.clone()), None), &area).unwrap();
    assert!(p.ok, "{}", p.message);
    assert_eq!(
        std::fs::read_to_string(&mark).unwrap(),
        format!("API_KEY {}\n", SECRET.len())
    );
    // The draft test records nothing (the saved entry keeps its own test state).
    assert_eq!(
        std::fs::read(data.join("mcp-registry.json")).unwrap(),
        saved
    );
    assert!(registry.entry(&id).unwrap().tested_at.is_none());
    for (p, bytes) in files_under(&data) {
        assert!(
            !String::from_utf8_lossy(&bytes).contains(SECRET),
            "{}",
            p.display()
        );
    }
}

#[test]
fn t21d_a_missing_area_cannot_be_added_but_an_attached_one_is_kept() {
    let p = |id: &str, missing: bool| Project {
        id: id.into(),
        name: id.into(),
        root_path: "/tmp/x".into(),
        date_added: "2026-12-08T09:00:00Z".into(),
        theme_id: None,
        missing,
    };
    let projects = vec![p("A", false), p("GONE", true)];
    assert!(area_allowed(&projects, &[], "a"));
    assert!(!area_allowed(&projects, &[], "GONE"));
    assert!(area_allowed(&projects, &["gone".into()], "GONE"));
    assert!(!area_allowed(&projects, &[], "UNKNOWN"));
}

#[test]
fn t21d_older_ask_chats_show_their_first_question_without_rewriting_files() {
    let env = ChatEnv::new("ok");
    let s = env
        .store
        .create(&env.project, CreateChatOpts::default())
        .unwrap();
    let col = Collector::new();
    env.store
        .send(
            &env.project,
            &s.id,
            "What is the quasar plan?\nSecond line",
            col.sink(),
        )
        .unwrap();
    col.wait_finished(Duration::from_secs(30));
    let conv_dir = env.data.join("conversations").join(PROJECT_ID);
    // Rust titles a new chat from its first message (Ask chats too): wait for it on disk.
    assert!(eventually(Duration::from_secs(10), || {
        std::fs::read_to_string(conv_dir.join("index.json"))
            .is_ok_and(|t| t.contains("What is the quasar plan?") && !t.contains("\"running\""))
    }));

    // As an Ask chat of before T21d: `kind: ask`, still the default title on disk.
    let rewrite = |path: PathBuf| {
        let mut v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let fix = |c: &mut serde_json::Value| {
            c["kind"] = "ask".into();
            c["title"] = "Nuova conversazione".into();
        };
        if let Some(chats) = v["chats"].as_array_mut() {
            chats.iter_mut().for_each(fix);
        } else {
            fix(&mut v["conversation"]);
        }
        std::fs::write(&path, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    };
    rewrite(conv_dir.join("index.json"));
    rewrite(conv_dir.join(format!("{}.json", s.id)));
    let before = files_under(&env.data);

    let store = env.restart("ok");
    let list = store.list(PROJECT_ID);
    let c = list.chats.iter().find(|c| c.id == s.id).unwrap();
    assert_eq!(c.title, "What is the quasar plan?");
    assert_eq!(
        store.summary(&s.id).unwrap().title,
        "What is the quasar plan?"
    );
    // Read again (cached), and the files are as they were.
    assert_eq!(
        store.list(PROJECT_ID).chats[0].title,
        "What is the quasar plan?"
    );
    assert_eq!(files_under(&env.data), before);

    // A regular chat titled «Nuova conversazione» keeps it (only Ask chats are titled on display).
    let empty = store
        .create(&env.project, CreateChatOpts::default())
        .unwrap();
    let shown = store.list(PROJECT_ID);
    assert_eq!(
        shown.chats.iter().find(|c| c.id == empty.id).unwrap().title,
        "Nuova conversazione"
    );
}
