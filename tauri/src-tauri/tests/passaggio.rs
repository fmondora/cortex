//! T8, passaggio ai dati veri: il marcatore `tauri-scrittura.json` (unico modo, oltre a
//! `CORTEX_WRITE_REAL_DATA=1`, di scrivere sulla cartella reale) e la verifica in sola lettura di una
//! cartella dati. Sempre con un HOME finto in /tmp: la «cartella reale» qui è
//! `/tmp/…/Library/Application Support/Cortex`, mai quella vera.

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

/// HOME finto con la «cartella reale» e un backup accanto. Ritorna (home, cartella reale, backup).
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
fn senza_marcatore_la_cartella_reale_resta_protetta() {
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
fn marcatore_acceso_con_backup_vero_apre_in_scrittura() {
    let (home, real, backup) = real_home();
    write_marker(&real, true, backup.to_str().unwrap());
    assert!(marker_allows(&real));
    let e = env(home.path(), None, false);
    let (info, lock) = open(&e, &FakeProbe::quiet());
    assert!(info.writable, "{info:?}");
    assert!(!info.isolated);
    assert!(lock.is_some());
    assert_eq!(write_source(&e, &real, false), Some(WriteSource::Passaggio));
    // La variabile d'ambiente ha la precedenza (e vale anche senza marcatore).
    let e2 = env(home.path(), None, true);
    assert_eq!(write_source(&e2, &real, false), Some(WriteSource::Env));
}

#[test]
fn marcatore_spento_mancante_o_con_backup_sbagliato_non_basta() {
    let (home, real, backup) = real_home();
    let e = env(home.path(), None, false);
    let cases: Vec<(bool, String)> = vec![
        (false, backup.display().to_string()), // spento
        (true, home.path().join("non-esiste").display().to_string()), // backup sparito
        (true, real.join("dentro").display().to_string()), // backup dentro i dati
        (true, "relativo/backup".into()),      // non assoluto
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
    // Marcatore illeggibile o di un'altra versione.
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
fn con_il_marcatore_l_app_swift_aperta_vince_ancora() {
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
fn sulla_cartella_isolata_il_marcatore_non_conta() {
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
fn spegnere_riscrive_il_marcatore_e_la_cartella_torna_protetta() {
    let (home, real, backup) = real_home();
    write_marker(&real, true, backup.to_str().unwrap());
    let st = status(&real, false, Some(WriteSource::Passaggio));
    assert!(st.backup_exists && st.marker.as_ref().unwrap().enabled);
    assert!(st.enable_command.contains("passaggio-dati.sh"));

    // Il cancello passa in sola lettura e lo dice a chi ascolta (il banner della UI).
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
    // Il file è JSON come Swift (chiavi ordinate, " : ", niente a capo finale).
    let text = std::fs::read_to_string(real.join(MARKER_FILE)).unwrap();
    assert!(
        text.starts_with("{\n  \"backup\" : ") && !text.ends_with('\n'),
        "{text}"
    );
}

#[test]
fn il_comando_spegni_rifiuta_env_e_isolata_e_con_swift_aperta_non_scrive() {
    let (home, real, backup) = real_home();
    write_marker(&real, true, backup.to_str().unwrap());
    let e = env(home.path(), None, false);
    let marker_text = || std::fs::read_to_string(real.join(MARKER_FILE)).unwrap();
    let before = marker_text();

    // Scrittura accesa dalla variabile o già spenta: rifiuto, marcatore intatto.
    for source in [Some(WriteSource::Env), None] {
        let (info, _lock) = open(&e, &FakeProbe::quiet());
        let gate = WriteGate::new(info, Box::new(FakeProbe::quiet()));
        assert!(disable_writing(&gate, source).is_err(), "{source:?}");
        assert!(gate.check().is_ok());
        assert_eq!(marker_text(), before);
    }

    // Cartella isolata: rifiuto anche con un marcatore dentro.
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

    // L'app Swift si è aperta durante la sessione: il cancello dice no, il marcatore resta acceso.
    let (info, lock) = open(&e, &FakeProbe::quiet());
    let swift = FakeProbe {
        swift: true,
        ..FakeProbe::quiet()
    };
    let gate = WriteGate::new(info, Box::new(swift));
    assert!(disable_writing(&gate, Some(WriteSource::Passaggio)).is_err());
    assert_eq!(marker_text(), before);
    drop(lock);

    // Il caso buono: marcatore spento, cancello in sola lettura, stato coerente; la seconda volta
    // restituisce lo stato senza riscrivere.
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

/* ---------- Verifica in sola lettura ---------- */

/// Tutti i file (percorso, contenuto, mtime) sotto `dir`, per dire «nulla è cambiato».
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

#[test]
fn verifica_trova_rotti_piu_recenti_legacy_e_link_senza_toccare_nulla() {
    let dir = tmp();
    let data = dir.path().join("dati");
    copy_dir(&fixture_dir(), &data);
    let pid = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
    // Una chat rotta, terminali di una versione futura, un tema non valido, un link che esce.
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
    // Un backup di un file rotto lasciato da Cortex: si legge, non si decodifica.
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
    // Tutti i file sono stati letti (il link no: non si segue).
    assert_eq!(r.files, before.len());
}

#[test]
fn verifica_della_cartella_swift_pulita_e_del_cli() {
    let r = verify::verify_data_dir(&fixture_dir());
    assert!(r.ok, "{:#?}", r.items);
    assert_eq!(r.errors, 0);
    // Il comando del binario: rapporto JSON e codice d'uscita (0 pulita, 2 cartella inesistente).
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
fn verifica_permessi_e_chat_dei_bot_con_le_regole_dell_app() {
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

    // `chat-permissions.json` con la struttura sbagliata: l'app lo metterebbe da parte.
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
    // Una voce non UUID: l'app la scarta (permessi sicuri), il file resta.
    std::fs::write(
        data.join("chat-permissions.json"),
        "{\"version\":1,\"projects\":{\"non-uuid\":{}}}",
    )
    .unwrap();
    let r = verify::verify_data_dir(&data);
    assert_eq!(state(&r, "chat-permissions.json"), State::Warning);

    // Chat di un bot: il progetto deve essere l'id del bot (l'app sposta le altre).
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
