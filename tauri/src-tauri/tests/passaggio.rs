//! T8, switch to the real data: the marker `tauri-scrittura.json` (the only way, besides
//! `CORTEX_WRITE_REAL_DATA=1`, to write on the real folder) and the read-only check of a data
//! folder. Always with a fake HOME in /tmp: the «real folder» here is
//! `/tmp/…/Library/Application Support/Cortex`, never the real one.

mod common;

use common::{tmp, FakeProbe};
use cortex_tauri_lib::data_dir::{open, write_source, EnvSnapshot, ReadonlyReason};
use cortex_tauri_lib::gate::WriteGate;
use cortex_tauri_lib::passaggio::{
    disable_marker, disable_writing, marker_allows, read_marker, status, WriteMarker, WriteSource,
    MARKER_FILE,
};
use cortex_tauri_lib::verify::{self, State};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn env(home: &Path, data_dir: Option<&str>, write_real: bool) -> EnvSnapshot {
    EnvSnapshot {
        home: Some(home.to_path_buf()),
        data_dir: data_dir.map(String::from),
        write_real,
        cwd: Some(PathBuf::from("/tmp")),
        account_home: Some(home.to_path_buf()),
    }
}

/// Fake HOME with the «real folder» and a backup next to it. Returns (home, real folder, backup).
fn real_home() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let home = tmp();
    let real = home.path().join("Library/Application Support/Cortex");
    let backup = home.path().join("backup/Cortex-20261206-101500");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::create_dir_all(&backup).unwrap();
    std::fs::write(
        real.join("projects.json"),
        "{\"projects\":[],\"version\":1}",
    )
    .unwrap();
    (home, real, backup)
}

fn write_marker(real: &Path, enabled: bool, backup: &str) {
    let m = WriteMarker {
        version: 1,
        enabled,
        enabled_at: "2026-12-06T10:15:00Z".into(),
        backup: backup.into(),
        verified_files: 1,
    };
    std::fs::write(
        real.join(MARKER_FILE),
        cortex_tauri_lib::json_io::to_swift_json_unescaped(&m).unwrap(),
    )
    .unwrap();
}

#[test]
fn without_marker_the_real_folder_stays_protected() {
    let (home, real, _) = real_home();
    let (info, lock) = open(&env(home.path(), None, false), &FakeProbe::quiet());
    assert!(!info.writable);
    assert_eq!(
        info.readonly_reason,
        Some(ReadonlyReason::RealDataProtected)
    );
    assert!(lock.is_none());
    assert!(!real.join(".instance.lock").exists());
    assert_eq!(
        write_source(&env(home.path(), None, false), &real, false),
        None
    );
}

#[test]
fn marker_on_with_real_backup_opens_writable() {
    let (home, real, backup) = real_home();
    write_marker(&real, true, backup.to_str().unwrap());
    assert!(marker_allows(&real));
    let e = env(home.path(), None, false);
    let (info, lock) = open(&e, &FakeProbe::quiet());
    assert!(info.writable, "{info:?}");
    assert!(!info.isolated);
    assert!(lock.is_some());
    assert_eq!(write_source(&e, &real, false), Some(WriteSource::Passaggio));
    // The environment variable takes precedence (and holds even without a marker).
    let e2 = env(home.path(), None, true);
    assert_eq!(write_source(&e2, &real, false), Some(WriteSource::Env));
}

#[test]
fn marker_off_missing_or_with_wrong_backup_is_not_enough() {
    let (home, real, backup) = real_home();
    let e = env(home.path(), None, false);
    let cases: Vec<(bool, String)> = vec![
        (false, backup.display().to_string()), // off
        (true, home.path().join("non-esiste").display().to_string()), // backup gone
        (true, real.join("dentro").display().to_string()), // backup inside the data
        (true, "relativo/backup".into()),      // not absolute
    ];
    std::fs::create_dir_all(real.join("dentro")).unwrap();
    for (enabled, b) in cases {
        write_marker(&real, enabled, &b);
        let (info, _) = open(&e, &FakeProbe::quiet());
        assert_eq!(
            info.readonly_reason,
            Some(ReadonlyReason::RealDataProtected),
            "marcatore {enabled} {b}"
        );
    }
    // Unreadable marker or of another version.
    std::fs::write(real.join(MARKER_FILE), "{ rotto").unwrap();
    assert!(!marker_allows(&real));
    std::fs::write(
        real.join(MARKER_FILE),
        format!(
            "{{\"backup\":\"{}\",\"enabled\":true,\"enabledAt\":\"x\",\"verifiedFiles\":1,\"version\":2}}",
            backup.display()
        ),
    )
    .unwrap();
    assert!(!marker_allows(&real));
}

#[test]
fn with_the_marker_the_open_swift_app_still_wins() {
    let (home, real, backup) = real_home();
    write_marker(&real, true, backup.to_str().unwrap());
    let probe = FakeProbe {
        swift: true,
        ..FakeProbe::quiet()
    };
    let (info, lock) = open(&env(home.path(), None, false), &probe);
    assert_eq!(info.readonly_reason, Some(ReadonlyReason::SwiftAppRunning));
    assert!(lock.is_none());
}

#[test]
fn on_the_isolated_folder_the_marker_does_not_count() {
    let dir = tmp();
    let data = dir.path().join("dati");
    std::fs::create_dir_all(&data).unwrap();
    write_marker(&data, false, "/nessuno");
    let e = env(dir.path(), Some(data.to_str().unwrap()), false);
    let (info, _) = open(&e, &FakeProbe::quiet());
    assert!(info.writable && info.isolated);
    assert_eq!(write_source(&e, &data, true), None);
    let st = status(&data, true, None);
    assert!(st.isolated && st.marker.is_none() && st.source.is_none());
}

#[test]
fn disabling_rewrites_the_marker_and_the_folder_is_protected_again() {
    let (home, real, backup) = real_home();
    write_marker(&real, true, backup.to_str().unwrap());
    let st = status(&real, false, Some(WriteSource::Passaggio));
    assert!(st.backup_exists && st.marker.as_ref().unwrap().enabled);
    assert!(st.enable_command.contains("passaggio-dati.sh"));

    // The gate goes read-only and tells the listeners (the UI banner).
    let (info, lock) = open(&env(home.path(), None, false), &FakeProbe::quiet());
    let gate = WriteGate::new(info, Box::new(FakeProbe::quiet()));
    let seen = Arc::new(Mutex::new(vec![]));
    let s2 = seen.clone();
    gate.set_on_change(Box::new(move |i| s2.lock().unwrap().push(i.clone())));
    gate.check().unwrap();
    let m = disable_marker(&real).unwrap();
    gate.set_readonly(ReadonlyReason::RealDataProtected);
    assert!(gate.check().is_err());
    assert_eq!(seen.lock().unwrap().len(), 1);
    gate.set_readonly(ReadonlyReason::RealDataProtected);
    assert_eq!(seen.lock().unwrap().len(), 1, "una volta sola");
    drop(lock);

    assert!(!m.enabled);
    let back = read_marker(&real).unwrap();
    assert_eq!(back.backup, backup.display().to_string(), "il resto resta");
    assert!(!back.enabled);
    let (info, _) = open(&env(home.path(), None, false), &FakeProbe::quiet());
    assert_eq!(
        info.readonly_reason,
        Some(ReadonlyReason::RealDataProtected)
    );
    // The file is JSON like Swift (sorted keys, " : ", no final newline).
    let text = std::fs::read_to_string(real.join(MARKER_FILE)).unwrap();
    assert!(
        text.starts_with("{\n  \"backup\" : ") && !text.ends_with('\n'),
        "{text}"
    );
}

#[test]
fn disable_command_refuses_env_and_isolated_and_with_swift_open_does_not_write() {
    let (home, real, backup) = real_home();
    write_marker(&real, true, backup.to_str().unwrap());
    let e = env(home.path(), None, false);
    let marker_text = || std::fs::read_to_string(real.join(MARKER_FILE)).unwrap();
    let before = marker_text();

    // Writing on from the variable or already off: refusal, marker intact.
    for source in [Some(WriteSource::Env), None] {
        let (info, _lock) = open(&e, &FakeProbe::quiet());
        let gate = WriteGate::new(info, Box::new(FakeProbe::quiet()));
        assert!(disable_writing(&gate, source).is_err(), "{source:?}");
        assert!(gate.check().is_ok());
        assert_eq!(marker_text(), before);
    }

    // Isolated folder: refusal even with a marker inside.
    let iso = tmp();
    let data = iso.path().join("dati");
    std::fs::create_dir_all(&data).unwrap();
    write_marker(&data, true, backup.to_str().unwrap());
    let (info, _) = open(
        &env(iso.path(), Some(data.to_str().unwrap()), false),
        &FakeProbe::quiet(),
    );
    let gate = WriteGate::new(info, Box::new(FakeProbe::quiet()));
    assert!(disable_writing(&gate, Some(WriteSource::Passaggio)).is_err());
    assert!(read_marker(&data).unwrap().enabled);

    // The Swift app opened during the session: the gate says no, the marker stays on.
    let (info, lock) = open(&e, &FakeProbe::quiet());
    let swift = FakeProbe {
        swift: true,
        ..FakeProbe::quiet()
    };
    let gate = WriteGate::new(info, Box::new(swift));
    assert!(disable_writing(&gate, Some(WriteSource::Passaggio)).is_err());
    assert_eq!(marker_text(), before);
    drop(lock);

    // The good case: marker off, gate read-only, consistent state; the second time it returns the
    // state without rewriting.
    let (info, lock) = open(&e, &FakeProbe::quiet());
    let gate = WriteGate::new(info, Box::new(FakeProbe::quiet()));
    let st = disable_writing(&gate, Some(WriteSource::Passaggio)).unwrap();
    assert!(!st.marker.as_ref().unwrap().enabled && st.backup_exists && !st.isolated);
    assert!(gate.check().is_err());
    assert_eq!(
        gate.info().readonly_reason,
        Some(ReadonlyReason::RealDataProtected)
    );
    let after = marker_text();
    let st2 = disable_writing(&gate, Some(WriteSource::Passaggio)).unwrap();
    assert_eq!(st2, st);
    assert_eq!(marker_text(), after);
    drop(lock);
    assert!(!marker_allows(&real));
}

/* ---------- Read-only check ---------- */

/// All the files (path, content, mtime) under `dir`, to say «nothing changed».
fn fingerprint(dir: &Path) -> Vec<(PathBuf, Vec<u8>, std::time::SystemTime)> {
    let mut out = vec![];
    fn walk(d: &Path, out: &mut Vec<(PathBuf, Vec<u8>, std::time::SystemTime)>) {
        for e in std::fs::read_dir(d).unwrap() {
            let e = e.unwrap();
            let m = std::fs::symlink_metadata(e.path()).unwrap();
            if m.is_dir() {
                walk(&e.path(), out);
            } else if m.is_file() {
                out.push((
                    e.path(),
                    std::fs::read(e.path()).unwrap(),
                    m.modified().unwrap(),
                ));
            } else {
                out.push((e.path(), vec![], m.modified().unwrap()));
            }
        }
    }
    walk(dir, &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/swift/t8/dati")
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), t).unwrap();
        }
    }
}

#[cfg(unix)]
#[test]
fn check_finds_broken_newer_legacy_and_links_without_touching_anything() {
    let dir = tmp();
    let data = dir.path().join("dati");
    copy_dir(&fixture_dir(), &data);
    let pid = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
    // A broken chat, terminals of a future version, an invalid theme, a link that leads out.
    std::fs::write(
        data.join(format!(
            "conversations/{pid}/99999999-0000-0000-0000-000000000000.json"
        )),
        "{ \"version\" : 1, \"conversation\" : ",
    )
    .unwrap();
    std::fs::write(
        data.join("terminals/9B1DEB4D-3B7D-4BAD-9BDD-2B0D7B3DCB6D.json"),
        "{ \"version\" : 7, \"projectID\" : \"9B1DEB4D-3B7D-4BAD-9BDD-2B0D7B3DCB6D\", \"terminals\" : [] }",
    )
    .unwrap();
    std::fs::create_dir_all(data.join("Themes")).unwrap();
    std::fs::write(data.join("Themes/rotto.json"), "{}").unwrap();
    std::os::unix::fs::symlink("/etc/hosts", data.join("fuori.json")).unwrap();
    // A backup of a broken file left by Cortex: it is read, not decoded.
    std::fs::write(data.join("agents.corrupt-1764000000.json"), "spazzatura").unwrap();

    let before = fingerprint(&data);
    let r = verify::verify_data_dir(&data);
    assert_eq!(fingerprint(&data), before, "la verifica non scrive nulla");

    let state = |p: &str| {
        r.items
            .iter()
            .find(|i| i.path == p)
            .unwrap_or_else(|| panic!("{p} non c'è: {:#?}", r.items))
            .state
    };
    assert_eq!(
        state(&format!(
            "conversations/{pid}/99999999-0000-0000-0000-000000000000.json"
        )),
        State::Corrupt
    );
    assert_eq!(
        state("terminals/9B1DEB4D-3B7D-4BAD-9BDD-2B0D7B3DCB6D.json"),
        State::Newer
    );
    assert_eq!(state("Themes/rotto.json"), State::Corrupt);
    assert_eq!(state("fuori.json"), State::Warning);
    assert_eq!(state("agents.corrupt-1764000000.json"), State::Ok);
    assert_eq!(
        state("conversations/9B1DEB4D-3B7D-4BAD-9BDD-2B0D7B3DCB6D.json"),
        State::Legacy
    );
    assert_eq!(state("projects.json"), State::Ok);
    assert_eq!(state("sessions.json"), State::Ok);
    assert_eq!(
        state("logs/20000000-0000-0000-0000-000000000002.log"),
        State::Ok
    );
    assert!(!r.ok);
    assert_eq!(r.errors, 3);
    assert_eq!(r.legacy, 1);
    assert_eq!(r.counts.chats, 3);
    // All the files were read (not the link: it is not followed).
    assert_eq!(r.files, before.len());
}

#[test]
fn check_of_the_clean_swift_folder_and_the_cli() {
    let r = verify::verify_data_dir(&fixture_dir());
    assert!(r.ok, "{:#?}", r.items);
    assert_eq!(r.errors, 0);
    // The binary's command: JSON report and exit code (0 clean, 2 missing folder).
    assert_eq!(
        verify::cli_main(&[
            "x".into(),
            verify::VERIFY_FLAG.into(),
            "/tmp/cortex-tauri-non-esiste-davvero".into()
        ]),
        2
    );
    assert_eq!(
        verify::cli_main(&["x".into(), verify::VERIFY_FLAG.into()]),
        2
    );
}

#[test]
fn check_permissions_and_bot_chats_with_the_app_rules() {
    let dir = tmp();
    let data = dir.path().join("dati");
    copy_dir(&fixture_dir(), &data);
    let state = |r: &verify::Report, p: &str| {
        r.items
            .iter()
            .find(|i| i.path == p)
            .unwrap_or_else(|| panic!("{p} non c'è: {:#?}", r.items))
            .state
    };

    // `chat-permissions.json` with the wrong structure: the app would set it aside.
    for bad in [
        "{\"version\":1,\"projects\":[1,2]}",
        "{\"version\":1}",
        "{\"version\":9,\"projects\":[]}",
    ] {
        std::fs::write(data.join("chat-permissions.json"), bad).unwrap();
        let r = verify::verify_data_dir(&data);
        assert_eq!(state(&r, "chat-permissions.json"), State::Corrupt, "{bad}");
    }
    std::fs::write(
        data.join("chat-permissions.json"),
        "{\"version\":9,\"projects\":{}}",
    )
    .unwrap();
    let r = verify::verify_data_dir(&data);
    assert_eq!(state(&r, "chat-permissions.json"), State::Newer);
    // A non-UUID entry: the app drops it (safe permissions), the file stays.
    std::fs::write(
        data.join("chat-permissions.json"),
        "{\"version\":1,\"projects\":{\"non-uuid\":{}}}",
    )
    .unwrap();
    let r = verify::verify_data_dir(&data);
    assert_eq!(state(&r, "chat-permissions.json"), State::Warning);

    // A bot's chat: the project must be the bot's id (the app moves the others).
    let pid = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
    let bot = "B0B0B0B0-0000-4000-8000-000000000001";
    let chats = data.join("bots/revisore/chats");
    std::fs::create_dir_all(&chats).unwrap();
    std::fs::write(
        data.join("bots/revisore/bot.json"),
        format!("{{\"version\":1,\"id\":\"{bot}\"}}"),
    )
    .unwrap();
    let src = std::fs::read_to_string(data.join(format!(
        "conversations/{pid}/11111111-2222-3333-4444-555555555555.json"
    )))
    .unwrap();
    std::fs::write(
        chats.join("11111111-2222-3333-4444-555555555555.json"),
        &src,
    )
    .unwrap();
    std::fs::write(
        chats.join("22222222-2222-3333-4444-555555555555.json"),
        src.replace(pid, bot)
            .replace("11111111-2222", "22222222-2222"),
    )
    .unwrap();
    let r = verify::verify_data_dir(&data);
    assert_eq!(
        state(
            &r,
            "bots/revisore/chats/11111111-2222-3333-4444-555555555555.json"
        ),
        State::Corrupt
    );
    assert_eq!(
        state(
            &r,
            "bots/revisore/chats/22222222-2222-3333-4444-555555555555.json"
        ),
        State::Ok
    );
}
