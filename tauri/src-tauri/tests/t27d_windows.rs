//! T27d: Windows twins of the macOS data-folder, instance and trash tests (CI only, «compiled, not
//! run» until the `windows-latest` job is green). On Windows the real folder is
//! `%APPDATA%\Cortex`, this app's alone: created and written without `CORTEX_WRITE_REAL_DATA`;
//! one instance holds it (`LockFileEx`); a deleted bot goes to the Recycle Bin.
#![cfg(windows)]

mod common;

use common::{isolated_gate, tmp, FakeProbe};
use cortex_tauri_lib::bots::store::{self, BotStore, BotStoreConfig};
use cortex_tauri_lib::data_dir::{open, EnvSnapshot, ReadonlyReason};
use cortex_tauri_lib::instance::lock_path;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn env(home: &Path, data_dir: Option<&str>) -> EnvSnapshot {
    EnvSnapshot {
        home: Some(home.to_path_buf()),
        data_dir: data_dir.map(String::from),
        write_real: false,
        cwd: Some(home.to_path_buf()),
        // The «system home» is the same fake one: never the real profile.
        account_home: Some(home.to_path_buf()),
    }
}

#[test]
fn the_real_folder_is_under_app_data_created_and_written() {
    let home = tmp();
    // A Swift app «running» does not matter: there is none on Windows.
    let probe = FakeProbe {
        swift: true,
        ..FakeProbe::quiet()
    };
    let (info, lock) = open(&env(home.path(), None), &probe);
    let real = home.path().join(r"AppData\Roaming\Cortex");
    assert_eq!(info.path, real);
    assert!(!info.isolated);
    assert!(info.writable, "{:?}", info.readonly_reason);
    assert!(real.is_dir());
    assert!(lock.is_some());
    assert!(lock_path(&real).exists());
    drop(lock);
    assert!(!lock_path(&real).exists());
}

#[test]
fn cortex_data_dir_still_wins() {
    let home = tmp();
    let dir = home.path().join(r"altrove\dati");
    let (info, lock) = open(
        &env(home.path(), Some(dir.to_str().unwrap())),
        &FakeProbe::quiet(),
    );
    assert!(info.isolated && info.writable);
    assert_eq!(info.path, dir);
    assert!(lock.is_some());
}

#[test]
fn a_second_instance_opens_read_only() {
    let home = tmp();
    let dir = home.path().join("dati");
    let e = env(home.path(), Some(dir.to_str().unwrap()));
    let (first, lock) = open(&e, &FakeProbe::quiet());
    assert!(first.writable);
    assert!(lock.is_some());
    let other = FakeProbe {
        own: 5151,
        ..FakeProbe::quiet()
    };
    let (second, none) = open(&e, &other);
    assert!(!second.writable);
    assert_eq!(
        second.readonly_reason,
        Some(ReadonlyReason::OtherInstance {
            app: "tauri".into(),
            pid: FakeProbe::quiet().own
        })
    );
    assert!(none.is_none());
    drop(lock);
    let (third, again) = open(&e, &other);
    assert!(third.writable, "free once the first instance closes");
    assert!(again.is_some());
}

#[test]
fn a_deleted_bot_goes_to_the_recycle_bin() {
    let home = tmp();
    let data = home.path().join("dati");
    std::fs::create_dir_all(&data).unwrap();
    let gate = isolated_gate(&data);
    let bin = PathBuf::from(cortex_tauri_lib::platform::paths::RECYCLE_BIN.unwrap());
    let bots = BotStore::new(
        Arc::clone(&gate),
        BotStoreConfig {
            trash_dir: Some(bin),
        },
    );
    let mut draft = store::templates()
        .into_iter()
        .find(|t| t.key == "tester")
        .unwrap()
        .draft;
    draft.name = "Recycled".into();
    draft.triggers.schedules.clear();
    let (id, _) = bots.create(draft).unwrap();
    let dir = bots.dir(&id).unwrap();
    assert!(dir.is_dir());
    bots.delete(&id).unwrap();
    assert!(!dir.exists(), "moved to the Recycle Bin");
    assert!(!home.path().join("shell:RecycleBinFolder").exists());
}
