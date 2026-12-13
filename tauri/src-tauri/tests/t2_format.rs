//! T2 criterion 3: the files `terminals/<id>.json`, `terminal-settings.json`, `agents.json` and
//! `sessions.json` written by the Swift app (fixtures generated with the real `JSONEncoder`s by
//! `fixtures/swift/genera-t2.swift`) are read with the decoders ported to Rust, and those written by
//! Tauri are identical byte for byte (so they are read by the Swift decoders).

mod common;

use cortex_tauri_lib::agents::store::{AgentsConfig, AgentsFile};
use cortex_tauri_lib::agents::{AgentKind, AgentProvider, AgentStore};
use cortex_tauri_lib::json_io::{to_swift_json, to_swift_json_unescaped};
use cortex_tauri_lib::lock::EditLock;
use cortex_tauri_lib::sessions::model::{SessionStatus, SessionsFile};
use cortex_tauri_lib::sessions::store::{SessionStore, SessionsConfig};
use cortex_tauri_lib::terminal::model::{
    ClaudeLaunch, TerminalProgram, TerminalSettings, TerminalsFile,
};
use cortex_tauri_lib::terminal::store::{TerminalConfig, TerminalStore};
use std::path::PathBuf;
use std::time::Duration;

const PID: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/swift/t2")
            .join(name),
    )
    .unwrap()
}

fn agents_config() -> AgentsConfig {
    AgentsConfig {
        fixed_search_path: Some("/nonesiste".into()),
        shell: "/bin/sh".into(),
        home: None,
        path_timeout: Duration::from_secs(2),
        version_timeout: Duration::from_secs(2),
        overrides: Default::default(),
        base_env: Some(vec![]),
    }
}

#[test]
fn swift_terminals_read_and_rewritten_identical() {
    let bytes = fixture(&format!("terminals/{PID}.json"));
    let f: TerminalsFile = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(f.terminals.len(), 3);
    assert_eq!(f.terminals[0].program, TerminalProgram::Shell);
    assert!(f.terminals[0].workspace.is_main());
    assert_eq!(
        f.terminals[1].claude_launch(),
        ClaudeLaunch::Resume("6f1c3c1e-2b1a-4c55-9a0e-1d2c3b4a5f60".into())
    );
    assert_eq!(
        f.terminals[1].workspace.session_id.as_deref(),
        Some("AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE")
    );
    assert_eq!(to_swift_json_unescaped(&f).unwrap(), bytes);
    let empty = fixture("terminals-empty.json");
    let e: TerminalsFile = serde_json::from_slice(&empty).unwrap();
    assert_eq!(to_swift_json_unescaped(&e).unwrap(), empty);
}

#[test]
fn terminal_store_rewrites_the_swift_file_identical() {
    let dir = common::tmp();
    let data = dir.path().join("data");
    std::fs::create_dir_all(data.join("terminals")).unwrap();
    let file = data.join(format!("terminals/{PID}.json"));
    std::fs::write(&file, fixture(&format!("terminals/{PID}.json"))).unwrap();
    std::fs::write(
        data.join("terminal-settings.json"),
        fixture("terminal-settings.json"),
    )
    .unwrap();
    let gate = common::isolated_gate(&data);
    let agents = AgentStore::new(gate.clone(), agents_config());
    let store = TerminalStore::new(gate, agents, EditLock::new(), TerminalConfig::default());
    store.ensure_loaded(PID);
    assert!(store.warning(PID).is_none());
    store.save(PID).unwrap();
    assert_eq!(
        std::fs::read(&file).unwrap(),
        fixture(&format!("terminals/{PID}.json"))
    );
    // Settings: read like Swift, rewritten identical.
    let s = store.settings();
    assert_eq!(s.font_size, 17.0);
    assert!(s.option_as_meta);
    assert_eq!(s.default_program, TerminalProgram::Claude);
    store.update_settings(s).unwrap();
    assert_eq!(
        std::fs::read(data.join("terminal-settings.json")).unwrap(),
        fixture("terminal-settings.json")
    );
}

#[test]
fn terminal_settings_like_swift() {
    let def = fixture("terminal-settings-default.json");
    let s: TerminalSettings = serde_json::from_slice(&def).unwrap();
    assert_eq!(s, TerminalSettings::default());
    assert_eq!(to_swift_json_unescaped(&s).unwrap(), def);
}

#[test]
fn swift_agents_read_and_rewritten_identical() {
    for name in ["agents.json", "agents-chat.json"] {
        let bytes = fixture(name);
        let f: AgentsFile = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(f.providers.len(), 6);
        assert_eq!(to_swift_json_unescaped(&f).unwrap(), bytes, "{name}");
    }
    // Through the store: loaded and saved without changing a byte (chat included).
    let dir = common::tmp();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("agents.json"), fixture("agents-chat.json")).unwrap();
    let store = AgentStore::new(common::isolated_gate(&data), agents_config());
    assert_eq!(store.provider(AgentKind::Claude).name, "Claude Code");
    store.persist().unwrap();
    assert_eq!(
        std::fs::read(data.join("agents.json")).unwrap(),
        fixture("agents-chat.json")
    );
    // The same file from the version where Codex started on Ollama: the never-customized Codex
    // migrates on load and the store writes exactly what Swift writes with today's defaults.
    let legacy = fixture("agents-chat-codex-ollama.json");
    assert_ne!(legacy, fixture("agents-chat.json"));
    let old: AgentsFile = serde_json::from_slice(&legacy).unwrap();
    assert_eq!(to_swift_json_unescaped(&old).unwrap(), legacy);
    std::fs::write(data.join("agents.json"), &legacy).unwrap();
    let store = AgentStore::new(common::isolated_gate(&data), agents_config());
    let codex = store.provider(AgentKind::Codex);
    assert_eq!(codex, AgentProvider::defaults(AgentKind::Codex));
    assert!(!codex.arguments.iter().any(|a| a == "--oss"));
    assert_eq!(
        std::fs::read(data.join("agents.json")).unwrap(),
        fixture("agents-chat.json")
    );
    let custom: AgentsFile = serde_json::from_slice(&fixture("agents.json")).unwrap();
    let c = custom
        .providers
        .iter()
        .find(|p| p.kind == AgentKind::Custom)
        .unwrap();
    assert_eq!(c.executable, "/tmp/x y/agente");
    assert_eq!(
        c.environment.get("A_TOKEN").map(String::as_str),
        Some("local")
    );
}

#[test]
fn legacy_agents_migrated_and_broken_file_set_aside() {
    let dir = common::tmp();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    // A Codex with the defaults of an earlier version moves to the current defaults.
    std::fs::write(
        data.join("agents.json"),
        r#"{"version":1,"providers":[{"kind":"codex","name":"Codex","executable":"codex","arguments":["exec","--oss","--local-provider","ollama","-m","gemma4:26b-a4b-it-q8_0","--sandbox","workspace-write","--color","never","-C","{worktree}","{prompt}"],"continueArguments":["exec","resume","--last","-m","gemma4:26b-a4b-it-q8_0","-c","model_provider=ollama","-c","sandbox_mode=workspace-write","{prompt}"],"environment":{}}]}"#,
    )
    .unwrap();
    let store = AgentStore::new(common::isolated_gate(&data), agents_config());
    assert!(store.provider(AgentKind::Codex).is_default());
    let written: AgentsFile =
        serde_json::from_slice(&std::fs::read(data.join("agents.json")).unwrap()).unwrap();
    assert_eq!(written.providers.len(), 6);
    std::fs::write(data.join("agents.json"), "{ rotto").unwrap();
    let store = AgentStore::new(common::isolated_gate(&data), agents_config());
    assert!(store.warning.lock().unwrap().is_some());
    assert!(std::fs::read_dir(&data).unwrap().any(|e| e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with("agents.corrupt-")));
}

#[test]
fn swift_sessions_read_and_rewritten_identical() {
    for name in ["sessions.json", "sessions-empty.json"] {
        let bytes = fixture(name);
        let f: SessionsFile = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(to_swift_json(&f).unwrap(), bytes, "{name}");
    }
    let f: SessionsFile = serde_json::from_slice(&fixture("sessions.json")).unwrap();
    let merged = &f.sessions[1];
    assert_eq!(merged.status, SessionStatus::Completed);
    let run = merged.agent.as_ref().unwrap();
    assert_eq!(run.turns.len(), 2);
    assert!(run.turns[1].is_follow_up);
    assert_eq!(
        f.sessions[2].agent.as_ref().unwrap().last_turn().signal,
        Some(9)
    );
}

#[test]
fn v1_sessions_without_turns_and_agents_interrupted_on_restart() {
    let dir = common::tmp();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    // v1 / without turns: the top-level outcome becomes the first turn.
    let legacy = r#"{"version":1,"sessions":[{"id":"20000000-0000-0000-0000-000000000009","projectID":"3F2504E0-4F89-11D3-9A0C-0305E82C3301","title":"T","slug":"t","branch":"cortex\/t","baseBranch":"main","repositoryPath":"\/tmp\/r","worktreePath":"\/tmp\/w","createdAt":"2026-12-02T08:00:00Z","status":"running","agent":{"provider":"custom","providerName":"A","prompt":"p","logPath":"\/tmp\/l","exitCode":3,"startedAt":"2026-12-02T08:00:01Z"}}]}"#;
    std::fs::write(data.join("sessions.json"), legacy).unwrap();
    let gate = common::isolated_gate(&data);
    let agents = AgentStore::new(gate.clone(), agents_config());
    let store = SessionStore::new(gate, agents, EditLock::new(), SessionsConfig::default());
    let s = store
        .session("20000000-0000-0000-0000-000000000009")
        .unwrap();
    assert_eq!(s.status, SessionStatus::Interrupted);
    assert_eq!(s.agent.as_ref().unwrap().turns[0].exit_code, Some(3));
    // Rewritten in version 2, with turns.
    let f: SessionsFile =
        serde_json::from_slice(&std::fs::read(data.join("sessions.json")).unwrap()).unwrap();
    assert_eq!(f.version, 2);
    let text = std::fs::read_to_string(data.join("sessions.json")).unwrap();
    assert!(text.contains("\"turns\" : ["));
}

#[test]
fn broken_or_newer_sessions_not_overwritten() {
    let dir = common::tmp();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let gate = common::isolated_gate(&data);
    std::fs::write(data.join("sessions.json"), "{ rotto").unwrap();
    let agents = AgentStore::new(gate.clone(), agents_config());
    let store = SessionStore::new(
        gate.clone(),
        agents.clone(),
        EditLock::new(),
        SessionsConfig::default(),
    );
    assert!(store.warning.lock().unwrap().is_some());
    assert!(std::fs::read_dir(&data).unwrap().any(|e| e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with("sessions.corrupt-")));
    let newer = r#"{"version": 99, "sessions": []}"#;
    std::fs::write(data.join("sessions.json"), newer).unwrap();
    let store = SessionStore::new(gate, agents, EditLock::new(), SessionsConfig::default());
    assert!(store.warning.lock().unwrap().is_some());
    assert_eq!(
        std::fs::read_to_string(data.join("sessions.json")).unwrap(),
        newer
    );
}

/// Writes the files produced by Tauri into `CORTEX_T2_SWIFT_CHECK`, to read them back with the Swift
/// generator (`genera-t2 <output> <folder>`). Without the variable it does nothing.
#[test]
fn files_for_the_reverse_check_with_swift() {
    let Ok(out) = std::env::var("CORTEX_T2_SWIFT_CHECK") else {
        return;
    };
    assert!(out.starts_with("/tmp/"));
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap();
    let t: TerminalsFile =
        serde_json::from_slice(&fixture(&format!("terminals/{PID}.json"))).unwrap();
    std::fs::write(
        out.join("terminals.json"),
        to_swift_json_unescaped(&t).unwrap(),
    )
    .unwrap();
    std::fs::write(
        out.join("terminal-settings.json"),
        to_swift_json_unescaped(&TerminalSettings::default()).unwrap(),
    )
    .unwrap();
    let a: AgentsFile = serde_json::from_slice(&fixture("agents.json")).unwrap();
    std::fs::write(
        out.join("agents.json"),
        to_swift_json_unescaped(&a).unwrap(),
    )
    .unwrap();
    let s: SessionsFile = serde_json::from_slice(&fixture("sessions.json")).unwrap();
    std::fs::write(out.join("sessions.json"), to_swift_json(&s).unwrap()).unwrap();
}
