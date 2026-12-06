//! Criterion 3: the files written by the Swift app are read and those written by Tauri are identical
//! byte for byte to `JSONEncoder`'s output (fixtures in `fixtures/swift/`, generated with
//! `fixtures/swift/genera.swift` compiled against the real models of `Cortex/`).

mod common;

use common::{isolated_gate, tmp, PROJECT_ID};
use cortex_tauri_lib::chat::archive::Archive;
use cortex_tauri_lib::chat::model::{iso_ms, ChatTurnState, MessageStatus, Role};
use cortex_tauri_lib::chat::permissions::PermissionDefaults;
use cortex_tauri_lib::json_io;
use cortex_tauri_lib::projects;
use std::path::Path;

const FULL_CHAT: &str = "0F0E0D0C-0B0A-0908-0706-050403020100";
const EMPTY_CHAT: &str = "11111111-2222-3333-4444-555555555555";
const FINISHED_CHAT: &str = "22222222-3333-4444-5555-666666666666";

fn fixture(name: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/swift")
            .join(name),
    )
    .unwrap()
}

/// Puts the Swift chats in `data/conversations/<project>/`.
fn swift_data(data: &Path, with_index: bool) -> Archive {
    let a = Archive::new(data);
    let dir = a.project_dir(PROJECT_ID);
    std::fs::create_dir_all(&dir).unwrap();
    for (id, f) in [
        (FULL_CHAT, "chat-piena.json"),
        (EMPTY_CHAT, "chat-vuota.json"),
        (FINISHED_CHAT, "chat-finita.json"),
    ] {
        std::fs::write(dir.join(format!("{id}.json")), fixture(f)).unwrap();
    }
    if with_index {
        std::fs::write(dir.join("index.json"), fixture("index.json")).unwrap();
    }
    a
}

#[test]
fn swift_chats_are_read_and_rewritten_identical() {
    let d = tmp();
    let a = swift_data(&d.path().join("swift"), true);
    let out = Archive::new(&d.path().join("tauri"));
    for (id, f) in [
        (FULL_CHAT, "chat-piena.json"),
        (EMPTY_CHAT, "chat-vuota.json"),
        (FINISHED_CHAT, "chat-finita.json"),
    ] {
        let c = a
            .load_chat(PROJECT_ID, id, false)
            .unwrap_or_else(|e| panic!("{f}: {e:?}"));
        out.write_chat(&c).unwrap();
        let written = std::fs::read_to_string(out.chat_path(PROJECT_ID, id)).unwrap();
        assert_eq!(written, fixture(f), "{f}: diverso dall'uscita di Swift");
    }
    let c = a.load_chat(PROJECT_ID, FULL_CHAT, false).unwrap();
    assert_eq!(c.messages.len(), 7);
    assert_eq!(
        c.messages[0].text,
        "ciao\n\"virgolette\" \\ tab\t ctrl\u{1} emoji 🙂"
    );
    assert_eq!(c.messages[2].status, MessageStatus::Streaming);
    assert_eq!(c.messages[2].role, Role::Tool);
    assert!(c.turn_active && c.archived && c.workspace_lost && c.resume_summary_pending);
    assert_eq!(
        c.workspace.session_id.as_deref(),
        Some("AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE")
    );
}

#[test]
fn swift_index_is_read_and_rewritten_identical() {
    let d = tmp();
    let a = swift_data(d.path(), true);
    let idx = a.load_index(PROJECT_ID, false);
    assert!(idx.warnings.is_empty(), "{:?}", idx.warnings);
    assert!(!idx.rebuilt);
    assert_eq!(idx.chats.len(), 3);
    let out = Archive::new(&d.path().join("tauri"));
    out.write_index(PROJECT_ID, &idx.chats).unwrap();
    assert_eq!(
        std::fs::read_to_string(out.index_path(PROJECT_ID)).unwrap(),
        fixture("index.json")
    );
    // Millisecondi conservati.
    let full = idx.chats.iter().find(|s| s.id == FULL_CHAT).unwrap();
    assert_eq!(iso_ms::format(&full.updated_at), "2026-12-02T08:00:07.500Z");
}

#[test]
fn computed_summary_matches_swift() {
    let d = tmp();
    let a = swift_data(d.path(), true);
    let idx = a.load_index(PROJECT_ID, false);
    for id in [FULL_CHAT, EMPTY_CHAT, FINISHED_CHAT] {
        let mut c = a.load_chat(PROJECT_ID, id, false).unwrap();
        let swift = idx.chats.iter().find(|s| s.id == id).unwrap().clone();
        c.updated_at = Some(swift.updated_at);
        c.created_at = swift.created_at;
        assert_eq!(c.summary(), swift, "{id}");
    }
    let full = idx.chats.iter().find(|s| s.id == FULL_CHAT).unwrap();
    assert_eq!(full.last_turn, ChatTurnState::Running);
    assert_eq!(full.preview.as_deref(), Some("Sistema: x"));
}

#[test]
fn projects_json_identico_a_swift() {
    for name in ["projects.json", "projects-empty.json"] {
        let file = projects::decode(fixture(name).as_bytes()).unwrap();
        let out = String::from_utf8(json_io::to_swift_json(&file).unwrap()).unwrap();
        assert_eq!(out, fixture(name), "{name}");
    }
}

#[test]
fn projects_json_written_by_tauri_has_the_swift_format() {
    let d = tmp();
    let data = d.path().join("dati");
    let folder = d.path().join("x y").join("alfa");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    let gate = isolated_gate(&data);
    let p = projects::add(&data, &gate, &folder.to_string_lossy()).unwrap();
    assert_eq!(p.name, "alfa");
    assert!(projects::is_uuid(&p.id) && p.id == p.id.to_uppercase());
    // Same folder: same project.
    assert_eq!(
        projects::add(&data, &gate, &format!("{}/", folder.display()))
            .unwrap()
            .id,
        p.id
    );
    let text = std::fs::read_to_string(data.join("projects.json")).unwrap();
    let escaped = folder.to_string_lossy().replace('/', "\\/");
    let expected = format!(
        "{{\n  \"projects\" : [\n    {{\n      \"dateAdded\" : \"{}\",\n      \"id\" : \"{}\",\n      \"name\" : \"alfa\",\n      \"rootPath\" : \"{escaped}\"\n    }}\n  ],\n  \"version\" : 1\n}}",
        p.date_added, p.id
    );
    assert_eq!(text, expected);
    assert!(projects::is_iso8601(&p.date_added));
    let p = projects::set_theme(&data, &gate, &p.id, Some("teamsystem".into())).unwrap();
    assert_eq!(p.theme_id.as_deref(), Some("teamsystem"));
    let p = projects::rename(&data, &gate, &p.id, "Alfa «uno»").unwrap();
    assert_eq!(p.name, "Alfa «uno»");
    projects::remove(&data, &gate, &p.id).unwrap();
    assert_eq!(
        std::fs::read_to_string(data.join("projects.json")).unwrap(),
        fixture("projects-empty.json")
    );
}

#[test]
fn chat_permissions_identico_a_swift() {
    let d = tmp();
    std::fs::write(
        d.path().join("chat-permissions.json"),
        fixture("chat-permissions.json"),
    )
    .unwrap();
    let mut p = PermissionDefaults::load(d.path(), true);
    assert_eq!(p.by_project.len(), 3);
    assert!(p.warning.is_none());
    let out = d.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    p.save(&out).unwrap();
    // The third project has safe permissions: Swift removes it only when it is saved from `set`.
    assert_eq!(
        std::fs::read_to_string(out.join("chat-permissions.json")).unwrap(),
        fixture("chat-permissions.json")
    );
    for id in p.by_project.keys().cloned().collect::<Vec<_>>() {
        p.by_project.remove(&id);
    }
    p.save(&out).unwrap();
    assert_eq!(
        std::fs::read_to_string(out.join("chat-permissions.json")).unwrap(),
        fixture("chat-permissions-empty.json")
    );
}

#[test]
fn migration_from_the_single_file_lossless_and_idempotent() {
    let d = tmp();
    let a = Archive::new(d.path());
    std::fs::create_dir_all(&a.root).unwrap();
    std::fs::write(a.legacy_path(PROJECT_ID), fixture("legacy.json")).unwrap();
    let m = a.migrate_if_needed(PROJECT_ID, true).unwrap();
    assert_eq!(m.written, 2);
    assert!(m.warning.is_none());
    let backup = m.backup.unwrap();
    assert!(backup.starts_with(&format!("{PROJECT_ID}.pre-v11-")) && backup.ends_with(".bak.json"));
    assert_eq!(
        std::fs::read_to_string(a.root.join(&backup)).unwrap(),
        fixture("legacy.json")
    );
    assert!(!a.legacy_path(PROJECT_ID).exists());
    // The written files are those Swift would have written for the same chats.
    assert_eq!(
        std::fs::read_to_string(a.chat_path(PROJECT_ID, FINISHED_CHAT)).unwrap(),
        fixture("chat-finita.json")
    );
    assert_eq!(
        std::fs::read_to_string(a.chat_path(PROJECT_ID, EMPTY_CHAT)).unwrap(),
        fixture("chat-vuota.json")
    );
    let idx = a.load_index(PROJECT_ID, true);
    assert_eq!(idx.chats.len(), 2);
    let finished = a.load_chat(PROJECT_ID, FINISHED_CHAT, true).unwrap();
    assert_eq!(finished.messages.len(), 2);
    // Again: nothing to do.
    assert!(a.migrate_if_needed(PROJECT_ID, true).is_none());
    // Interrupted and resumed (single file put back, one chat already written): no duplicate, one backup only.
    std::fs::write(a.legacy_path(PROJECT_ID), fixture("legacy.json")).unwrap();
    let m = a.migrate_if_needed(PROJECT_ID, true).unwrap();
    assert_eq!(m.written, 0);
    assert_eq!(m.backup.as_deref(), Some(backup.as_str()));
    let backups = std::fs::read_dir(&a.root)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains("pre-v11")
        })
        .count();
    assert_eq!(backups, 1);
    assert_eq!(a.load_index(PROJECT_ID, true).chats.len(), 2);
}
