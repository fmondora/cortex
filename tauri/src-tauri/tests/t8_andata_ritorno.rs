//! T8, round trip with the Swift app on a complete data folder (/tmp only).
//!
//! Outward: a folder written by the real Swift models and stores (`fixtures/swift/genera-t8.swift`;
//! a copy in `fixtures/swift/t8/`, or a fresh one with `CORTEX_T8_SWIFT_DIR=<dir>` containing `dati/`
//! and `riassunto.json`) is read by Tauri's decoders without losses: same summary as Swift.
//! Return: Tauri's stores work on it (pre-v11 migration, a new chat with a turn of the fake Claude,
//! renames, archive, permissions, a `/bin/sh` terminal, a Session interrupted at restart, settings)
//! and rewrite it; with `CORTEX_T8_TAURI_DIR=/tmp/<dir>` the result stays in `<dir>/dati` with
//! Tauri's summary in `<dir>/riassunto-tauri.json`, which `genera-t8 leggi` must find identical
//! when reading with the Swift stores (`scripts/smoke-t8.sh` does it).

mod common;

use cortex_tauri_lib::agents::store::AgentsConfig;
use cortex_tauri_lib::agents::store::AgentsFile;
use cortex_tauri_lib::agents::AgentStore;
use cortex_tauri_lib::chat::archive::{decode_chat, decode_index, decode_legacy, Decoded};
use cortex_tauri_lib::chat::model::ChatWorkspace;
use cortex_tauri_lib::chat::permissions::{BashAccess, ChatPermissions, PermissionDefaults};
use cortex_tauri_lib::chat::store::{ChatStore, CreateChatOpts, ProjectRef, TurnStatus};
use cortex_tauri_lib::json_io::to_swift_json_unescaped;
use cortex_tauri_lib::lock::EditLock;
use cortex_tauri_lib::projects;
use cortex_tauri_lib::pty::PtyOptions;
use cortex_tauri_lib::sessions::model::SessionsFile;
use cortex_tauri_lib::sessions::store::{SessionStore, SessionsConfig};
use cortex_tauri_lib::terminal::model::{TerminalProgram, TerminalSettings, TerminalsFile};
use cortex_tauri_lib::terminal::store::{TerminalConfig, TerminalStore};
use cortex_tauri_lib::verify::{self, State};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const ALFA: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
const BETA: &str = "9B1DEB4D-3B7D-4BAD-9BDD-2B0D7B3DCB6D";
const GAMMA: &str = "1B4E28BA-2FA1-11D2-883F-0016D3CCA427";
const EMPTY_CHAT: &str = "11111111-2222-3333-4444-555555555555";
const ROOTS: &str = "/tmp/cortex-t8-progetti";

/// The same summary as `genera-t8.swift` (`Summary`), computed with Tauri's decoders.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Summary {
    agents: Vec<String>,
    chats: Vec<String>,
    permissions: Vec<String>,
    projects: Vec<String>,
    sessions: Vec<String>,
    terminal_settings: String,
    terminals: Vec<String>,
}

fn raw<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v)
        .unwrap()
        .trim_matches('"')
        .to_string()
}

fn summary(dir: &Path) -> Summary {
    let mut s = Summary::default();
    let stored = projects::decode(&std::fs::read(dir.join("projects.json")).unwrap()).unwrap();
    let perms = PermissionDefaults::load(dir, false);
    assert!(perms.warning.is_none(), "{:?}", perms.warning);
    for p in &stored.projects {
        s.projects.push(format!(
            "{}|{}|{}|{}",
            p.id,
            p.name,
            p.root_path,
            p.theme_id.as_deref().unwrap_or("-")
        ));
        let chat_line = |c: &cortex_tauri_lib::chat::model::Conversation| {
            format!(
                "{}|{}|{}|{}|{}",
                p.id,
                c.id,
                c.title,
                c.messages.len(),
                c.archived
            )
        };
        let legacy = dir.join(format!("conversations/{}.json", p.id));
        if let Ok(b) = std::fs::read(&legacy) {
            let Decoded::Ok(list) = decode_legacy(&b) else {
                panic!("pre-v11 illeggibile")
            };
            s.chats.extend(list.iter().map(chat_line));
        }
        let pdir = dir.join(format!("conversations/{}", p.id));
        if let Ok(b) = std::fs::read(pdir.join("index.json")) {
            let Decoded::Ok(index) = decode_index(&b) else {
                panic!("indice illeggibile")
            };
            for e in index {
                let b = std::fs::read(pdir.join(format!("{}.json", e.id))).unwrap();
                let Decoded::Ok(c) = decode_chat(&b, Some(&p.id), &e.id) else {
                    panic!("chat {} illeggibile", e.id)
                };
                s.chats.push(chat_line(&c));
            }
        }
        let x = perms.get(&p.id);
        if x != ChatPermissions::default() {
            s.permissions.push(format!(
                "{}|{}|{}|{}|{}|{}",
                p.id,
                raw(&x.bash),
                x.bash_rules.join(","),
                x.project_servers,
                raw(&x.mcp),
                x.mcp_rules.join(",")
            ));
        }
        if let Ok(b) = std::fs::read(dir.join(format!("terminals/{}.json", p.id))) {
            let t: TerminalsFile = serde_json::from_slice(&b).unwrap();
            for r in t.terminals {
                s.terminals
                    .push(format!("{}|{}|{}|{}", p.id, r.id, r.title, raw(&r.program)));
            }
        }
    }
    let ts: TerminalSettings =
        serde_json::from_slice(&std::fs::read(dir.join("terminal-settings.json")).unwrap())
            .unwrap();
    s.terminal_settings = format!(
        "{}|{}|{}|{}|{}",
        ts.font_name,
        ts.font_size as i64,
        ts.scrollback,
        ts.shell_path,
        raw(&ts.default_program)
    );
    let ag: AgentsFile =
        serde_json::from_slice(&std::fs::read(dir.join("agents.json")).unwrap()).unwrap();
    s.agents = ag
        .providers
        .iter()
        .map(|a| format!("{}|{}|{}", raw(&a.kind), a.name, a.executable))
        .collect();
    let se: SessionsFile =
        serde_json::from_slice(&std::fs::read(dir.join("sessions.json")).unwrap()).unwrap();
    s.sessions = se
        .sessions
        .iter()
        .map(|x| format!("{}|{}|{}", x.id, x.title, raw(&x.status)))
        .collect();
    for v in [
        &mut s.agents,
        &mut s.chats,
        &mut s.permissions,
        &mut s.projects,
        &mut s.sessions,
        &mut s.terminals,
    ] {
        v.sort();
    }
    s
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let target = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &target);
        } else {
            std::fs::copy(e.path(), target).unwrap();
        }
    }
}

/// The folder written by Swift and its summary.
fn swift_side() -> (PathBuf, PathBuf) {
    let base = match std::env::var("CORTEX_T8_SWIFT_DIR") {
        Ok(d) => {
            assert!(d.starts_with("/tmp/"), "CORTEX_T8_SWIFT_DIR solo in /tmp");
            PathBuf::from(d)
        }
        Err(_) => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/swift/t8"),
    };
    (base.join("dati"), base.join("riassunto.json"))
}

fn agents_config() -> AgentsConfig {
    AgentsConfig {
        fixed_search_path: Some("/usr/bin:/bin".into()),
        shell: "/bin/sh".into(),
        home: None,
        path_timeout: Duration::from_secs(2),
        version_timeout: Duration::from_secs(2),
        overrides: Default::default(),
        base_env: Some(vec![]),
    }
}

#[test]
fn swift_writes_tauri_reads_losslessly_and_rewrites() {
    let (src, expected) = swift_side();

    // --- Outward: Swift → Tauri, read only ---
    let report = verify::verify_data_dir(&src);
    assert!(report.ok, "{:#?}", report.items);
    assert_eq!(report.legacy, 1, "il file pre-v11 di beta");
    assert_eq!(report.counts.projects, 3);
    assert_eq!(report.counts.chats, 3);
    assert_eq!(report.counts.legacy_chats, 2);
    assert_eq!(report.counts.terminals, 2);
    assert_eq!(report.counts.sessions, 3);
    assert_eq!(
        to_swift_json_unescaped(&summary(&src)).unwrap(),
        std::fs::read(&expected).unwrap(),
        "Tauri legge gli stessi dati che Swift ha scritto"
    );

    // --- Return: Tauri works on it and rewrites ---
    let keep = std::env::var("CORTEX_T8_TAURI_DIR").ok();
    let tmp = common::tmp();
    let base = match &keep {
        Some(d) => {
            assert!(d.starts_with("/tmp/"), "CORTEX_T8_TAURI_DIR solo in /tmp");
            let _ = std::fs::remove_dir_all(d);
            PathBuf::from(d)
        }
        None => tmp.path().to_path_buf(),
    };
    let work = base.join("dati");
    copy_dir(&src, &work);
    for p in ["alfa", "beta", "delta"] {
        std::fs::create_dir_all(Path::new(ROOTS).join(p)).unwrap();
    }
    let gate = common::isolated_gate(&work);

    // Projects: rename and addition.
    projects::rename(&work, &gate, GAMMA, "gamma rinominato").unwrap();
    projects::add(&work, &gate, &format!("{ROOTS}/delta")).unwrap();

    // Chats: pre-v11 migration of beta, a new chat in alfa with a real turn of the fake,
    // renamed; the empty one archived.
    let log = base.join("finto.log");
    let chats = ChatStore::new(gate.clone(), EditLock::new(), common::config("ok", &log));
    assert_eq!(chats.list(BETA).chats.len(), 2);
    assert!(chats.list(BETA).warnings.is_empty());
    assert_eq!(chats.list(ALFA).chats.len(), 3);
    let alfa = ProjectRef {
        id: ALFA.into(),
        root_path: format!("{ROOTS}/alfa"),
    };
    let created = chats.create(&alfa, CreateChatOpts::default()).unwrap();
    let c = common::Collector::new();
    chats
        .send(&alfa, &created.id, "ciao dal giro di ritorno", c.sink())
        .unwrap();
    c.wait_finished(Duration::from_secs(20));
    assert_eq!(c.status(), Some(TurnStatus::Complete));
    chats.rename(ALFA, &created.id, "Scritta da Tauri").unwrap();
    chats.archive_chat(ALFA, EMPTY_CHAT).unwrap();

    // Default permissions of beta.
    let mut perms = PermissionDefaults::load(&work, true);
    assert!(perms.set(
        BETA,
        ChatPermissions {
            bash: BashAccess::Rules,
            bash_rules: vec!["Bash(git status:*)".into()],
            ..ChatPermissions::default()
        }
    ));
    perms.save(&work).unwrap();

    // Agents, Sessions (the «in progress» one with an agent becomes interrupted and is rewritten), terminals.
    let agents = AgentStore::new(gate.clone(), agents_config());
    agents.persist().unwrap();
    let lock = EditLock::new();
    let sessions = SessionStore::new(
        gate.clone(),
        agents.clone(),
        lock.clone(),
        SessionsConfig::default(),
    );
    assert!(sessions.warning.lock().unwrap().is_none());
    let base_env: BTreeMap<String, String> = [
        ("HOME", base.to_str().unwrap()),
        ("PATH", "/usr/bin:/bin"),
        ("SHELL", "/bin/sh"),
        ("LANG", "en_US.UTF-8"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let terminals = TerminalStore::new(
        gate.clone(),
        agents,
        lock,
        TerminalConfig {
            base_env: Some(base_env),
            termination_interval: Duration::from_millis(300),
            pty: PtyOptions {
                silence: None,
                ..PtyOptions::default()
            },
            app_version: "0.0.0-test".into(),
            claude_grace: Duration::from_millis(300),
            ..TerminalConfig::default()
        },
    );
    terminals.ensure_loaded(ALFA);
    assert!(terminals.warning(ALFA).is_none());
    let info = terminals
        .open(
            &alfa,
            TerminalProgram::Shell,
            ChatWorkspace::default(),
            80,
            24,
            false,
            Arc::new(|_| {}),
        )
        .unwrap();
    // The shell exits on its own: the terminal stays in the list (like Swift), saved to disk.
    terminals.write(&info.terminal.id, b"exit\n").unwrap();
    assert!(terminals.wait_exit(&info.terminal.id, Duration::from_secs(5)));
    terminals.save(ALFA).unwrap();
    let mut ts = terminals.settings();
    ts.font_size = 15.0;
    terminals.update_settings(ts).unwrap();

    // --- After Tauri: everything reads back, no pre-v11, nothing lost ---
    let after = verify::verify_data_dir(&work);
    assert!(after.ok, "{:#?}", after.items);
    assert_eq!(after.legacy, 0, "pre-v11 migrato");
    assert!(after
        .items
        .iter()
        .any(|i| i.kind == "backup" && i.path.contains(".pre-v11-") && i.state == State::Ok));
    let s = summary(&work);
    assert_eq!(s.projects.len(), 4);
    assert!(s.projects.iter().any(|p| p.contains("|gamma rinominato|")));
    assert_eq!(s.chats.len(), 6, "{:#?}", s.chats);
    assert!(s
        .chats
        .iter()
        .any(|c| c.contains("|Scritta da Tauri|") && c.ends_with("|false")));
    assert!(s
        .chats
        .iter()
        .any(|c| c.contains(EMPTY_CHAT) && c.ends_with("|true")));
    assert!(s
        .chats
        .iter()
        .any(|c| c.starts_with(BETA) && c.contains("|Legacy uno|2|")));
    assert_eq!(s.permissions.len(), 2);
    assert_eq!(s.terminals.len(), 3);
    assert!(s
        .sessions
        .iter()
        .any(|x| x.ends_with("|Con agente|interrupted")));
    assert!(s.terminal_settings.starts_with("Menlo|15|"));
    // Everything else from Swift arrived intact.
    let before = summary(&src);
    for p in before.projects.iter().filter(|p| !p.starts_with(GAMMA)) {
        assert!(s.projects.contains(p), "{p}");
    }
    assert_eq!(s.agents, before.agents);
    if keep.is_some() {
        std::fs::write(
            base.join("riassunto-tauri.json"),
            to_swift_json_unescaped(&s).unwrap(),
        )
        .unwrap();
    }
}
