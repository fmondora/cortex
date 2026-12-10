//! The data folder on macOS: the real folder is the Swift app's (protected, never created), paths
//! under `Library/Application Support`. Windows has its own twins in `t27d_windows.rs` (T27d).
#![cfg(unix)]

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
        // In the tests the «system home» is the same fake one: never the real one.
        account_home: Some(home.to_path_buf()),
    }
}

// ---------- Path resolution ----------

#[test]
fn without_cortex_data_dir_uses_fake_home() {
    let home = tmp();
    let (p, isolated) = resolve_path(&env(home.path(), None, false)).unwrap();
    assert_eq!(p, home.path().join("Library/Application Support/Cortex"));
    assert!(!isolated);
}

#[test]
fn with_cortex_data_dir_it_is_isolated() {
    let (p, isolated) =
        resolve_path(&env(Path::new("/tmp/h"), Some("/tmp/x/dati"), false)).unwrap();
    assert_eq!(p, PathBuf::from("/tmp/x/dati"));
    assert!(isolated);
}

#[test]
fn expands_tilde_and_normalizes() {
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
    // Relative: to the current folder.
    assert_eq!(
        expand_and_normalize("rel/dati", Some(home), Some(Path::new("/tmp/qui"))).unwrap(),
        PathBuf::from("/tmp/qui/rel/dati")
    );
}

#[test]
fn empty_cortex_data_dir_counts_as_absent() {
    let (_, isolated) = resolve_path(&env(Path::new("/tmp/h"), Some("   "), false)).unwrap();
    assert!(!isolated);
}

#[test]
fn without_home_and_override_does_not_write() {
    let e = EnvSnapshot::default();
    assert!(resolve_path(&e).is_none());
    let (info, lock) = open(&e, &FakeProbe::quiet());
    assert!(!info.writable);
    assert!(lock.is_none());
}

#[test]
fn recognizes_swift_app_in_processes() {
    let ps = "  101 /usr/sbin/cfprefsd\n  202 /Applications/Cortex.app/Contents/MacOS/Cortex\n";
    assert!(swift_app_in_ps_output(ps));
    let ps = "  101 /usr/sbin/cfprefsd\n  303 /tmp/target/debug/cortex-tauri\n  404 /Applications/Cortex Tauri.app/Contents/MacOS/cortex-tauri\n";
    assert!(!swift_app_in_ps_output(ps));
}

// ---------- Matrice «scrivibile» ----------

#[test]
fn isolated_is_writable_and_creates_the_folder() {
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
fn isolated_writable_even_with_swift_app_open() {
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
fn protected_real_touches_nothing() {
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
fn protected_real_does_not_create_the_folder() {
    let home = tmp();
    let (info, _) = open(&env(home.path(), None, false), &FakeProbe::quiet());
    assert!(!info.writable);
    assert!(!home.path().join("Library").exists());
}

#[test]
fn real_with_write_real_is_writable() {
    let home = tmp();
    let real = home.path().join("Library/Application Support/Cortex");
    std::fs::create_dir_all(&real).unwrap();
    let (info, lock) = open(&env(home.path(), None, true), &FakeProbe::quiet());
    assert!(info.writable && !info.isolated);
    assert!(lock.is_some());
}

#[test]
fn real_with_write_real_but_swift_app_open() {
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
fn real_with_write_real_but_folder_missing() {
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
fn other_live_instance_read_only() {
    let base = tmp();
    // A lock of someone not using flock (Swift): the pid counts.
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
    // The other instance's lock stays as it was.
    assert_eq!(
        cortex_tauri_lib::instance::read_lock(base.path())
            .unwrap()
            .pid,
        777
    );
}

#[test]
fn dead_pid_is_replaced() {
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

#[cfg(unix)]
#[test]
fn isolated_folder_not_writable() {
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

// ---------- CORTEX_DATA_DIR pointing at the real folder ----------

#[test]
fn tilde_without_home_does_not_resolve() {
    let e = EnvSnapshot {
        data_dir: Some("~/dati".into()),
        cwd: Some(PathBuf::from("/tmp")),
        ..EnvSnapshot::default()
    };
    assert!(resolve_path(&e).is_none());
}

#[test]
fn override_on_the_real_folder_is_not_isolated() {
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
        // Reading the files does not move anything either.
        let _ = cortex_tauri_lib::projects::load(&info.path, info.writable);
        let _ = cortex_tauri_lib::settings::load(&info.path, info.writable);
    }
    assert_eq!(snapshot(&real), before);
    assert!(!real.join("sotto").exists());
}

#[cfg(unix)]
#[test]
fn override_via_symlink_to_the_real_folder_is_not_isolated() {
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
fn override_on_the_real_folder_of_another_system_home() {
    // Fake $HOME, but the real folder of the system user stays protected.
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
fn protected_start_with_corrupt_files_touches_nothing() {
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
