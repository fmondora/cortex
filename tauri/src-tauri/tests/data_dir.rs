mod common;

use common::{snapshot, tmp, FakeProbe};
use cortex_tauri_lib::data_dir::{
    expand_and_normalize, open, resolve_path, swift_app_in_ps_output, EnvSnapshot, ReadonlyReason,
};
use cortex_tauri_lib::instance::{lock_path, LockInfo};
use std::path::{Path, PathBuf};

fn env(home: &Path, data_dir: Option<&str>, write_real: bool) -> EnvSnapshot {
    EnvSnapshot {
        home: Some(home.to_path_buf()),
        data_dir: data_dir.map(String::from),
        write_real,
        cwd: Some(PathBuf::from("/tmp")),
        // Nei test la «home di sistema» è la stessa finta: mai quella vera.
        account_home: Some(home.to_path_buf()),
    }
}

// ---------- Risoluzione del percorso ----------

#[test]
fn senza_cortex_data_dir_usa_home_finto() {
    let home = tmp();
    let (p, isolated) = resolve_path(&env(home.path(), None, false)).unwrap();
    assert_eq!(p, home.path().join("Library/Application Support/Cortex"));
    assert!(!isolated);
}

#[test]
fn con_cortex_data_dir_e_isolata() {
    let (p, isolated) =
        resolve_path(&env(Path::new("/tmp/h"), Some("/tmp/x/dati"), false)).unwrap();
    assert_eq!(p, PathBuf::from("/tmp/x/dati"));
    assert!(isolated);
}

#[test]
fn espande_tilde_e_normalizza() {
    let home = Path::new("/tmp/casa");
    assert_eq!(
        resolve_path(&env(home, Some("~/dati/./a/../b/"), false))
            .unwrap()
            .0,
        PathBuf::from("/tmp/casa/dati/b")
    );
    assert_eq!(
        expand_and_normalize("~", Some(home), None).unwrap(),
        PathBuf::from("/tmp/casa")
    );
    // Relativo: rispetto alla cartella corrente.
    assert_eq!(
        expand_and_normalize("rel/dati", Some(home), Some(Path::new("/tmp/qui"))).unwrap(),
        PathBuf::from("/tmp/qui/rel/dati")
    );
}

#[test]
fn cortex_data_dir_vuota_vale_come_assente() {
    let (_, isolated) = resolve_path(&env(Path::new("/tmp/h"), Some("   "), false)).unwrap();
    assert!(!isolated);
}

#[test]
fn senza_home_e_senza_override_non_scrive() {
    let e = EnvSnapshot::default();
    assert!(resolve_path(&e).is_none());
    let (info, lock) = open(&e, &FakeProbe::quiet());
    assert!(!info.writable);
    assert!(lock.is_none());
}

#[test]
fn riconosce_app_swift_nei_processi() {
    let ps = "  101 /usr/sbin/cfprefsd\n  202 /Applications/Cortex.app/Contents/MacOS/Cortex\n";
    assert!(swift_app_in_ps_output(ps));
    let ps = "  101 /usr/sbin/cfprefsd\n  303 /tmp/target/debug/cortex-tauri\n  404 /Applications/Cortex Tauri.app/Contents/MacOS/cortex-tauri\n";
    assert!(!swift_app_in_ps_output(ps));
}

// ---------- Matrice «scrivibile» ----------

#[test]
fn isolata_e_scrivibile_e_crea_la_cartella() {
    let base = tmp();
    let dir = base.path().join("nuova/dati");
    let (info, lock) = open(
        &env(base.path(), Some(dir.to_str().unwrap()), false),
        &FakeProbe::quiet(),
    );
    assert!(info.isolated && info.writable);
    assert_eq!(info.readonly_reason, None);
    assert!(dir.is_dir());
    assert!(lock.is_some());
    assert!(lock_path(&dir).exists());
    drop(lock);
    assert!(!lock_path(&dir).exists());
}

#[test]
fn isolata_scrivibile_anche_con_app_swift_aperta() {
    let base = tmp();
    let probe = FakeProbe {
        swift: true,
        ..FakeProbe::quiet()
    };
    let (info, _lock) = open(
        &env(base.path(), Some(base.path().to_str().unwrap()), false),
        &probe,
    );
    assert!(info.writable);
}

#[test]
fn reale_protetta_non_tocca_nulla() {
    let home = tmp();
    let real = home.path().join("Library/Application Support/Cortex");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::write(real.join("projects.json"), "{}").unwrap();
    let before = snapshot(&real);
    let (info, lock) = open(&env(home.path(), None, false), &FakeProbe::quiet());
    assert!(!info.isolated && !info.writable);
    assert_eq!(
        info.readonly_reason,
        Some(ReadonlyReason::RealDataProtected)
    );
    assert!(lock.is_none());
    assert_eq!(snapshot(&real), before);
}

#[test]
fn reale_protetta_non_crea_la_cartella() {
    let home = tmp();
    let (info, _) = open(&env(home.path(), None, false), &FakeProbe::quiet());
    assert!(!info.writable);
    assert!(!home.path().join("Library").exists());
}

#[test]
fn reale_con_write_real_e_scrivibile() {
    let home = tmp();
    let real = home.path().join("Library/Application Support/Cortex");
    std::fs::create_dir_all(&real).unwrap();
    let (info, lock) = open(&env(home.path(), None, true), &FakeProbe::quiet());
    assert!(info.writable && !info.isolated);
    assert!(lock.is_some());
}

#[test]
fn reale_con_write_real_ma_app_swift_aperta() {
    let home = tmp();
    std::fs::create_dir_all(home.path().join("Library/Application Support/Cortex")).unwrap();
    let probe = FakeProbe {
        swift: true,
        ..FakeProbe::quiet()
    };
    let (info, lock) = open(&env(home.path(), None, true), &probe);
    assert!(!info.writable);
    assert_eq!(info.readonly_reason, Some(ReadonlyReason::SwiftAppRunning));
    assert!(lock.is_none());
}

#[test]
fn reale_con_write_real_ma_cartella_assente() {
    let home = tmp();
    let (info, _) = open(&env(home.path(), None, true), &FakeProbe::quiet());
    assert_eq!(info.readonly_reason, Some(ReadonlyReason::NotWritable));
    assert!(!home.path().join("Library").exists());
}

fn write_lock(dir: &Path, app: &str, pid: u32) {
    let info = LockInfo {
        app: app.into(),
        pid,
        started_at: "2026-12-05T10:00:00Z".into(),
    };
    std::fs::write(lock_path(dir), serde_json::to_vec(&info).unwrap()).unwrap();
}

#[test]
fn altra_istanza_viva_sola_lettura() {
    let base = tmp();
    // Un lock di chi non usa flock (Swift): conta il pid.
    write_lock(base.path(), "swift", 777);
    let probe = FakeProbe {
        alive: vec![777],
        ..FakeProbe::quiet()
    };
    let (info, lock) = open(
        &env(base.path(), Some(base.path().to_str().unwrap()), false),
        &probe,
    );
    assert!(!info.writable);
    assert_eq!(
        info.readonly_reason,
        Some(ReadonlyReason::OtherInstance {
            app: "swift".into(),
            pid: 777
        })
    );
    assert!(lock.is_none());
    // Il lock dell'altra istanza resta com'era.
    assert_eq!(
        cortex_tauri_lib::instance::read_lock(base.path())
            .unwrap()
            .pid,
        777
    );
}

#[test]
fn pid_morto_si_sostituisce() {
    let base = tmp();
    write_lock(base.path(), "swift", 778);
    let (info, lock) = open(
        &env(base.path(), Some(base.path().to_str().unwrap()), false),
        &FakeProbe::quiet(),
    );
    assert!(info.writable);
    assert!(lock.is_some());
    let now = cortex_tauri_lib::instance::read_lock(base.path()).unwrap();
    assert_eq!((now.app.as_str(), now.pid), ("tauri", 4242));
}

#[test]
fn cartella_isolata_non_scrivibile() {
    use std::os::unix::fs::PermissionsExt;
    let base = tmp();
    let dir = base.path().join("chiusa");
    std::fs::create_dir(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
    let (info, lock) = open(
        &env(base.path(), Some(dir.to_str().unwrap()), false),
        &FakeProbe::quiet(),
    );
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(!info.writable);
    assert_eq!(info.readonly_reason, Some(ReadonlyReason::NotWritable));
    assert!(lock.is_none());
}

// ---------- CORTEX_DATA_DIR che punta alla cartella reale ----------

#[test]
fn tilde_senza_home_non_si_risolve() {
    let e = EnvSnapshot {
        data_dir: Some("~/dati".into()),
        cwd: Some(PathBuf::from("/tmp")),
        ..EnvSnapshot::default()
    };
    assert!(resolve_path(&e).is_none());
}

#[test]
fn override_sulla_cartella_reale_non_e_isolato() {
    let home = tmp();
    let real = home.path().join("Library/Application Support/Cortex");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::write(real.join("projects.json"), "{ rotto").unwrap();
    let before = snapshot(&real);
    for raw in [
        real.to_string_lossy().into_owned(),
        "~/Library/Application Support/Cortex/".into(),
        format!("{}/sotto/cartella", real.display()),
    ] {
        let (info, lock) = open(&env(home.path(), Some(&raw), false), &FakeProbe::quiet());
        assert!(!info.isolated, "{raw}");
        assert_eq!(
            info.readonly_reason,
            Some(ReadonlyReason::RealDataProtected),
            "{raw}"
        );
        assert!(lock.is_none());
        // Anche la lettura dei file non sposta nulla.
        let _ = cortex_tauri_lib::projects::load(&info.path, info.writable);
        let _ = cortex_tauri_lib::settings::load(&info.path, info.writable);
    }
    assert_eq!(snapshot(&real), before);
    assert!(!real.join("sotto").exists());
}

#[test]
fn override_via_symlink_alla_cartella_reale_non_e_isolato() {
    let home = tmp();
    let real = home.path().join("Library/Application Support/Cortex");
    std::fs::create_dir_all(&real).unwrap();
    let link = home.path().join("scorciatoia");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let (info, _) = open(
        &env(home.path(), Some(link.to_str().unwrap()), false),
        &FakeProbe::quiet(),
    );
    assert!(!info.isolated);
    assert!(!info.writable);
}

#[test]
fn override_sulla_reale_di_un_altra_home_di_sistema() {
    // $HOME finto, ma la cartella reale dell'utente di sistema resta protetta.
    let fake = tmp();
    let account = tmp();
    let real = account.path().join("Library/Application Support/Cortex");
    std::fs::create_dir_all(&real).unwrap();
    let e = EnvSnapshot {
        home: Some(fake.path().to_path_buf()),
        data_dir: Some(real.to_string_lossy().into_owned()),
        write_real: false,
        cwd: Some(PathBuf::from("/tmp")),
        account_home: Some(account.path().to_path_buf()),
    };
    let (info, lock) = open(&e, &FakeProbe::quiet());
    assert!(!info.isolated && !info.writable);
    assert!(lock.is_none());
}

#[test]
fn avvio_protetto_con_file_corrotti_non_tocca_nulla() {
    let home = tmp();
    let real = home.path().join("Library/Application Support/Cortex");
    std::fs::create_dir_all(real.join("Themes")).unwrap();
    std::fs::write(real.join("projects.json"), "{ rotto").unwrap();
    std::fs::write(real.join("tauri-settings.json"), "{ rotto").unwrap();
    std::fs::write(real.join("Themes/x.json"), "{ rotto").unwrap();
    let before = snapshot(&real);
    let (info, lock) = open(&env(home.path(), None, false), &FakeProbe::quiet());
    let p = cortex_tauri_lib::projects::load(&info.path, info.writable);
    let (_, w) = cortex_tauri_lib::settings::load(&info.path, info.writable);
    let themes = cortex_tauri_lib::themes::list(&info.path);
    assert!(lock.is_none());
    assert!(p.warning.unwrap().contains("left where it is"));
    assert!(w.unwrap().contains("left where it is"));
    assert_eq!(themes.len(), 3);
    assert_eq!(snapshot(&real), before);
}
