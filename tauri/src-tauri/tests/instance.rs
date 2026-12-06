mod common;

use common::{tmp, FakeProbe};
use cortex_tauri_lib::data_dir::{pid_alive, SystemProbe};
use cortex_tauri_lib::instance::{lock_path, read_lock, AcquireError, InstanceLock, LockInfo};
use std::path::Path;
use std::process::Command;

fn write_lock(dir: &Path, app: &str, pid: u32) {
    let info = LockInfo {
        app: app.into(),
        pid,
        started_at: "2026-12-05T10:00:00Z".into(),
    };
    std::fs::write(lock_path(dir), serde_json::to_vec(&info).unwrap()).unwrap();
}

#[test]
fn creates_the_lock_in_swift_format() {
    let d = tmp();
    let lock = InstanceLock::acquire(d.path(), &SystemProbe).unwrap();
    let text = std::fs::read_to_string(lock_path(d.path())).unwrap();
    assert!(
        text.starts_with("{\n  \"app\" : \"tauri\",\n  \"pid\" : "),
        "{text}"
    );
    let info = read_lock(d.path()).unwrap();
    assert_eq!(info.app, "tauri");
    assert_eq!(info.pid, std::process::id());
    assert!(chrono::DateTime::parse_from_rfc3339(&info.started_at).is_ok());
    assert!(info.started_at.ends_with('Z'));
    drop(lock);
}

#[test]
fn refuses_if_the_owner_is_alive() {
    let d = tmp();
    // A real live process, started by us (and closed by us at the end).
    let mut child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
    // Lock of someone not using flock (the Swift app): the pid counts.
    write_lock(d.path(), "swift", child.id());
    let res = InstanceLock::acquire(d.path(), &SystemProbe);
    let _ = child.kill();
    let _ = child.wait();
    match res {
        Err(AcquireError::Held { app, pid }) => {
            assert_eq!(app, "swift");
            assert_eq!(pid, child.id());
        }
        other => panic!("atteso Held, ottenuto {other:?}"),
    }
}

#[test]
fn replaces_if_the_pid_is_dead() {
    let d = tmp();
    let mut child = Command::new("/usr/bin/true").spawn().unwrap();
    let dead = child.id();
    child.wait().unwrap();
    assert!(!pid_alive(dead));
    write_lock(d.path(), "tauri", dead);
    let lock = InstanceLock::acquire(d.path(), &SystemProbe).unwrap();
    assert_eq!(read_lock(d.path()).unwrap().pid, std::process::id());
    drop(lock);
}

#[test]
fn sostituisce_un_lock_illeggibile() {
    let d = tmp();
    std::fs::write(lock_path(d.path()), "non è json").unwrap();
    let _lock = InstanceLock::acquire(d.path(), &FakeProbe::quiet()).unwrap();
    assert_eq!(read_lock(d.path()).unwrap().pid, 4242);
}

#[test]
fn removes_on_exit_and_only_if_ours() {
    let d = tmp();
    let mut lock = InstanceLock::acquire(d.path(), &FakeProbe::quiet()).unwrap();
    assert!(lock_path(d.path()).exists());
    lock.release().unwrap();
    assert!(!lock_path(d.path()).exists());
    lock.release().unwrap(); // idempotente

    // If in the meantime the file belongs to someone else, it is not touched.
    let lock = InstanceLock::acquire(d.path(), &FakeProbe::quiet()).unwrap();
    write_lock(d.path(), "swift", 9999);
    drop(lock);
    assert_eq!(read_lock(d.path()).unwrap().pid, 9999);
}

#[test]
fn pid_alive_on_itself() {
    assert!(pid_alive(std::process::id()));
    assert!(!pid_alive(0));
}

#[test]
fn two_tauri_instances_the_second_is_refused_by_flock() {
    let d = tmp();
    let a = FakeProbe {
        own: 1001,
        ..FakeProbe::quiet()
    };
    let b = FakeProbe {
        own: 1002,
        ..FakeProbe::quiet()
    };
    let mut first = InstanceLock::acquire(d.path(), &a).unwrap();
    match InstanceLock::acquire(d.path(), &b) {
        Err(AcquireError::Held { app, pid }) => assert_eq!((app.as_str(), pid), ("tauri", 1001)),
        other => panic!("atteso Held, ottenuto {other:?}"),
    }
    first.release().unwrap();
    let _second = InstanceLock::acquire(d.path(), &b).unwrap();
    assert_eq!(read_lock(d.path()).unwrap().pid, 1002);
}

#[test]
fn tauri_lock_without_flock_is_replaced_even_if_the_pid_is_reused() {
    let d = tmp();
    // A dead Tauri instance whose pid now belongs to another live process.
    let mut child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
    write_lock(d.path(), "tauri", child.id());
    let res = InstanceLock::acquire(d.path(), &SystemProbe);
    let _ = child.kill();
    let _ = child.wait();
    let _lock = res.unwrap();
    assert_eq!(read_lock(d.path()).unwrap().pid, std::process::id());
}
