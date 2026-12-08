//! T23a: pinned notes in `tauri-areas.json` (`pinned`). Round trip, unknown keys kept, a corrupt file
//! set aside with a backup, a T22c-only file (icons, no pins) read, moves followed from the watcher's
//! rename pairs (and from a live watcher, the note not open), deletes dropped with the line, a note
//! missing at startup dropped, a removed area dropped at the next write, read-only refused, the note's
//! bytes and `projects.json` never touched. All in /tmp.

mod common;

use cortex_tauri_lib::areas_file::{self, AREAS_FILE};
use cortex_tauri_lib::chat::store::ProjectRef;
use cortex_tauri_lib::data_dir::{DataDirInfo, ReadonlyReason};
use cortex_tauri_lib::error::CortexError;
use cortex_tauri_lib::files::scanner::ScanOptions;
use cortex_tauri_lib::files::watch::{self, Changes, RawEvent, RawKind};
use cortex_tauri_lib::files::FilesService;
use cortex_tauri_lib::gate::WriteGate;
use cortex_tauri_lib::pins::{PinStore, PinsView};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const A: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
const GONE_AREA: &str = "11111111-2222-4333-8444-555555555555";

struct Env {
    _dir: tempfile::TempDir,
    data: PathBuf,
    root: PathBuf,
}

fn env() -> Env {
    let dir = common::tmp();
    let data = dir.path().join("data");
    let root = dir.path().join("area");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(root.join("notes")).unwrap();
    std::fs::write(root.join("kpi-acqua.md"), "# KPI acqua\n\nWater.\n").unwrap();
    std::fs::write(root.join("notes/b.md"), "# Beta\n").unwrap();
    std::fs::write(root.join("report.pdf"), b"%PDF-1.4 fake").unwrap();
    Env {
        _dir: dir,
        data,
        root,
    }
}

impl Env {
    fn area(&self) -> ProjectRef {
        ProjectRef {
            id: A.into(),
            root_path: self.root.to_string_lossy().into_owned(),
        }
    }

    fn store(&self) -> Arc<PinStore> {
        PinStore::open(common::isolated_gate(&self.data), Duration::ZERO)
    }

    fn text(&self) -> String {
        std::fs::read_to_string(self.data.join(AREAS_FILE)).unwrap()
    }

    fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.text()).unwrap()
    }
}

/// The watcher's group for these raw events, as `files::watch` builds it.
fn changes(root: &Path, events: &[(RawKind, &str)]) -> Changes {
    let raw: Vec<RawEvent> = events
        .iter()
        .map(|(k, p)| RawEvent::new(*k, root.join(p), false))
        .collect();
    watch::collect(&raw, &[root.to_path_buf()])
}

fn events(store: &PinStore) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(vec![]));
    let s = Arc::clone(&seen);
    store.set_on_changed(Arc::new(move |pid| s.lock().unwrap().push(pid.to_string())));
    seen
}

#[test]
fn pinned_round_trip_in_order_and_sorted() {
    let e = env();
    let s = e.store();
    let seen = events(&s);
    s.pin(&e.area(), "kpi-acqua.md", None).unwrap();
    s.pin(&e.area(), "./notes//b.md", None).unwrap();
    // A non-note file of the area can be pinned too; at index 0 it goes first.
    let v = s.pin(&e.area(), "report.pdf", Some(0)).unwrap();
    assert_eq!(v.paths, ["report.pdf", "kpi-acqua.md", "notes/b.md"]);
    assert_eq!(seen.lock().unwrap().len(), 3);
    // Pinning again changes nothing (no write, no event).
    let writes = s.writes();
    s.pin(&e.area(), "kpi-acqua.md", None).unwrap();
    assert_eq!(s.writes(), writes);
    assert_eq!(seen.lock().unwrap().len(), 3);
    let text = e.text();
    assert!(text.starts_with("{\n  \"pinned\" : {"), "{text}");
    assert!(text.contains("\"version\" : 1"), "{text}");
    assert!(text.contains("notes\\/b.md"), "{text}");
    // Next launch: the same list.
    let back = e.store().get(A);
    assert_eq!(back.paths, ["report.pdf", "kpi-acqua.md", "notes/b.md"]);
    // Reorder and unpin.
    let v = s
        .reorder(
            A,
            &[
                "notes/b.md".into(),
                "report.pdf".into(),
                "kpi-acqua.md".into(),
            ],
        )
        .unwrap();
    assert_eq!(v.paths, ["notes/b.md", "report.pdf", "kpi-acqua.md"]);
    let err = s.reorder(A, &["notes/b.md".into()]).unwrap_err();
    assert!(matches!(err, CortexError::Conflict(_)));
    let v = s.unpin(A, "report.pdf").unwrap();
    assert_eq!(v.paths, ["notes/b.md", "kpi-acqua.md"]);
    assert_eq!(e.store().get(A).paths, ["notes/b.md", "kpi-acqua.md"]);
    // Unpinning everything removes the key (the file keeps `version`).
    s.unpin(A, "notes/b.md").unwrap();
    s.unpin(A, "kpi-acqua.md").unwrap();
    assert_eq!(e.json(), serde_json::json!({ "version": 1 }));
}

#[test]
fn refused_paths() {
    let e = env();
    let s = e.store();
    assert!(matches!(
        s.pin(&e.area(), "../outside.md", None),
        Err(CortexError::InvalidData(_))
    ));
    assert!(matches!(
        s.pin(&e.area(), "missing.md", None),
        Err(CortexError::NotFound(_))
    ));
    // A folder is not a note; a different case is not the file.
    assert!(s.pin(&e.area(), "notes", None).is_err());
    assert!(s.pin(&e.area(), "KPI-ACQUA.md", None).is_err());
    assert!(!e.data.join(AREAS_FILE).exists());
}

#[test]
fn the_pinned_note_bytes_and_projects_json_are_untouched() {
    let e = env();
    common::write_projects_fixture(&e.data, &e.root);
    let projects_before = std::fs::read(e.data.join("projects.json")).unwrap();
    let note_before = std::fs::read(e.root.join("kpi-acqua.md")).unwrap();
    let mtime = std::fs::metadata(e.root.join("kpi-acqua.md"))
        .unwrap()
        .modified()
        .unwrap();
    let s = e.store();
    s.pin(&e.area(), "kpi-acqua.md", None).unwrap();
    s.reorder(A, &["kpi-acqua.md".into()]).unwrap();
    s.unpin(A, "kpi-acqua.md").unwrap();
    s.pin(&e.area(), "kpi-acqua.md", None).unwrap();
    assert_eq!(
        std::fs::read(e.root.join("kpi-acqua.md")).unwrap(),
        note_before
    );
    assert_eq!(
        std::fs::metadata(e.root.join("kpi-acqua.md"))
            .unwrap()
            .modified()
            .unwrap(),
        mtime
    );
    assert_eq!(
        std::fs::read(e.data.join("projects.json")).unwrap(),
        projects_before
    );
    // Nothing new in the area folder.
    let mut names: Vec<String> = std::fs::read_dir(&e.root)
        .unwrap()
        .map(|d| d.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["kpi-acqua.md", "notes", "report.pdf"]);
}

#[test]
fn unknown_keys_kept_and_a_t22c_only_file_reads() {
    let e = env();
    // What T22c writes: icons, no pins, plus a newer build's key.
    let t22c = format!(
        "{{\n  \"future\" : [\n    1\n  ],\n  \"icons\" : {{\n    \"{A}\" : {{\n      \"kind\" : \"emoji\",\n      \"value\" : \"💧\"\n    }}\n  }},\n  \"version\" : 1\n}}"
    );
    std::fs::write(e.data.join(AREAS_FILE), &t22c).unwrap();
    let s = e.store();
    assert!(s.warning().is_none());
    assert_eq!(s.get(A).paths, Vec::<String>::new());
    // Reading writes nothing.
    assert_eq!(e.text(), t22c);
    s.pin(&e.area(), "kpi-acqua.md", None).unwrap();
    let v = e.json();
    assert_eq!(v["icons"][A]["value"], "💧");
    assert_eq!(v["future"], serde_json::json!([1]));
    assert_eq!(v["pinned"][A], serde_json::json!(["kpi-acqua.md"]));
    // Removing the pin leaves the T22c file as it was.
    s.unpin(A, "kpi-acqua.md").unwrap();
    assert_eq!(e.text(), t22c);
}

#[test]
fn a_corrupt_file_goes_to_a_backup() {
    let e = env();
    std::fs::write(e.data.join(AREAS_FILE), "{ not json").unwrap();
    let s = e.store();
    assert!(
        s.warning().unwrap().contains("unreadable"),
        "{:?}",
        s.warning()
    );
    assert_eq!(s.get(A).paths, Vec::<String>::new());
    let backups: Vec<_> = std::fs::read_dir(&e.data)
        .unwrap()
        .map(|d| d.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("tauri-areas.corrupt-"))
        .collect();
    assert_eq!(backups.len(), 1, "{backups:?}");
    assert_eq!(
        std::fs::read_to_string(e.data.join(&backups[0])).unwrap(),
        "{ not json"
    );
    // The defaults work: a pin writes a fresh file.
    s.pin(&e.area(), "kpi-acqua.md", None).unwrap();
    assert_eq!(e.json()["pinned"][A][0], "kpi-acqua.md");
}

#[test]
fn a_move_is_followed_from_the_rename_pair() {
    let e = env();
    let s = e.store();
    let seen = events(&s);
    s.pin(&e.area(), "kpi-acqua.md", None).unwrap();
    s.pin(&e.area(), "notes/b.md", None).unwrap();
    std::fs::create_dir_all(e.root.join("archive")).unwrap();
    std::fs::rename(
        e.root.join("kpi-acqua.md"),
        e.root.join("archive/kpi-water.md"),
    )
    .unwrap();
    let c = changes(
        &e.root,
        &[
            (RawKind::Renamed, "kpi-acqua.md"),
            (RawKind::Renamed, "archive/kpi-water.md"),
        ],
    );
    s.on_changes(&e.area(), &c);
    assert_eq!(s.get(A).paths, ["archive/kpi-water.md", "notes/b.md"]);
    assert_eq!(s.pending(), 0);
    assert_eq!(seen.lock().unwrap().last().map(String::as_str), Some(A));
    assert_eq!(e.json()["pinned"][A][0], "archive/kpi-water.md");
    // A folder renamed: the note inside follows (FSEvents reports only the folder).
    std::fs::rename(e.root.join("notes"), e.root.join("papers")).unwrap();
    let raw = vec![
        RawEvent::new(RawKind::Renamed, e.root.join("notes"), true),
        RawEvent::new(RawKind::Renamed, e.root.join("papers"), true),
    ];
    s.on_changes(
        &e.area(),
        &watch::collect(&raw, std::slice::from_ref(&e.root)),
    );
    assert_eq!(s.get(A).paths, ["archive/kpi-water.md", "papers/b.md"]);
}

#[test]
fn a_move_whose_halves_come_in_two_groups_is_followed() {
    let e = env();
    let s = PinStore::open(common::isolated_gate(&e.data), Duration::from_secs(60));
    s.pin(&e.area(), "kpi-acqua.md", None).unwrap();
    std::fs::rename(e.root.join("kpi-acqua.md"), e.root.join("kpi-water.md")).unwrap();
    s.on_changes(
        &e.area(),
        &changes(&e.root, &[(RawKind::Renamed, "kpi-acqua.md")]),
    );
    assert_eq!(s.pending(), 1);
    s.on_changes(
        &e.area(),
        &changes(&e.root, &[(RawKind::Renamed, "kpi-water.md")]),
    );
    assert_eq!(s.get(A).paths, ["kpi-water.md"]);
    assert_eq!(s.pending(), 0);
}

#[test]
fn a_saved_note_is_still_followed_after_a_move() {
    // An atomic save gives the file a new inode: the pin learns it from the watcher (outside saves) or
    // from `touched` (Cortex's own saves, whose echo the watcher drops).
    let e = env();
    let s = e.store();
    s.pin(&e.area(), "kpi-acqua.md", None).unwrap();
    let tmp = e.root.join(".cortex-tmp-x");
    std::fs::write(&tmp, "# KPI acqua\n\nSaved.\n").unwrap();
    std::fs::rename(&tmp, e.root.join("kpi-acqua.md")).unwrap();
    s.touched(A, &["kpi-acqua.md".into()]);
    std::fs::rename(e.root.join("kpi-acqua.md"), e.root.join("kpi-moved.md")).unwrap();
    s.on_changes(
        &e.area(),
        &changes(
            &e.root,
            &[
                (RawKind::Renamed, "kpi-acqua.md"),
                (RawKind::Renamed, "kpi-moved.md"),
            ],
        ),
    );
    assert_eq!(s.get(A).paths, ["kpi-moved.md"]);
}

#[test]
fn a_delete_is_dropped_with_the_line() {
    let e = env();
    let s = e.store();
    let seen = events(&s);
    s.pin(&e.area(), "kpi-acqua.md", None).unwrap();
    s.pin(&e.area(), "notes/b.md", None).unwrap();
    std::fs::remove_file(e.root.join("kpi-acqua.md")).unwrap();
    s.on_changes(
        &e.area(),
        &changes(&e.root, &[(RawKind::Removed, "kpi-acqua.md")]),
    );
    s.sweep(Instant::now() + Duration::from_secs(1));
    let v: PinsView = s.get(A);
    assert_eq!(v.paths, ["notes/b.md"]);
    assert_eq!(v.dropped, ["kpi-acqua.md"]);
    assert_eq!(e.json()["pinned"][A], serde_json::json!(["notes/b.md"]));
    assert_eq!(seen.lock().unwrap().len(), 3);
    // A note deleted and written again before the grace ends stays pinned.
    let s2 = PinStore::open(common::isolated_gate(&e.data), Duration::from_secs(60));
    std::fs::remove_file(e.root.join("notes/b.md")).unwrap();
    s2.on_changes(
        &e.area(),
        &changes(&e.root, &[(RawKind::Removed, "notes/b.md")]),
    );
    assert_eq!(s2.pending(), 1);
    std::fs::write(e.root.join("notes/b.md"), "# Beta again\n").unwrap();
    s2.sweep(Instant::now() + Duration::from_secs(120));
    assert_eq!(s2.get(A).paths, ["notes/b.md"]);
}

#[test]
fn a_note_missing_at_startup_is_dropped() {
    let e = env();
    let s = e.store();
    s.pin(&e.area(), "kpi-acqua.md", None).unwrap();
    s.pin(&e.area(), "notes/b.md", None).unwrap();
    drop(s);
    std::fs::remove_file(e.root.join("notes/b.md")).unwrap();
    let s = e.store();
    s.check_areas(&[e.area()]);
    let v = s.get(A);
    assert_eq!(v.paths, ["kpi-acqua.md"]);
    assert_eq!(v.dropped, ["notes/b.md"]);
    assert_eq!(e.json()["pinned"][A], serde_json::json!(["kpi-acqua.md"]));
    // An area whose folder is missing (unplugged disk) keeps its pins.
    let gone = ProjectRef {
        id: A.into(),
        root_path: "/tmp/cortex-tauri-test-no-such-folder".into(),
    };
    s.check_areas(&[gone]);
    assert_eq!(s.get(A).paths, ["kpi-acqua.md"]);
}

#[test]
fn a_rename_in_cortex_moves_the_pin() {
    let e = env();
    let s = e.store();
    s.pin(&e.area(), "notes/b.md", None).unwrap();
    s.pin(&e.area(), "kpi-acqua.md", None).unwrap();
    s.renamed(A, "notes", "papers");
    s.renamed(A, "kpi-acqua.md", "kpi-water.md");
    assert_eq!(s.get(A).paths, ["papers/b.md", "kpi-water.md"]);
}

#[test]
fn a_removed_area_is_dropped_at_the_next_write() {
    let e = env();
    let gone_root = e.root.join("notes");
    let gone = ProjectRef {
        id: GONE_AREA.into(),
        root_path: gone_root.to_string_lossy().into_owned(),
    };
    let s = e.store();
    s.pin(&gone, "b.md", None).unwrap();
    assert!(e.json()["pinned"].get(GONE_AREA).is_some());
    s.set_known(Arc::new(|| Some(vec![A.to_string()])));
    s.pin(&e.area(), "kpi-acqua.md", None).unwrap();
    let v = e.json();
    assert!(v["pinned"].get(GONE_AREA).is_none(), "{v}");
    assert_eq!(v["pinned"][A], serde_json::json!(["kpi-acqua.md"]));
}

#[test]
fn read_only_refuses_and_writes_nothing() {
    let e = env();
    e.store().pin(&e.area(), "kpi-acqua.md", None).unwrap();
    let before = e.text();
    let gate = Arc::new(WriteGate::new(
        DataDirInfo {
            path: e.data.clone(),
            isolated: true,
            writable: false,
            readonly_reason: Some(ReadonlyReason::NotWritable),
        },
        Box::new(common::FakeProbe::quiet()),
    ));
    let s = PinStore::open(gate, Duration::ZERO);
    assert_eq!(s.get(A).paths, ["kpi-acqua.md"]);
    for r in [
        s.pin(&e.area(), "notes/b.md", None).map(|_| ()),
        s.unpin(A, "kpi-acqua.md").map(|_| ()),
        s.reorder(A, &["kpi-acqua.md".into()]).map(|_| ()),
    ] {
        assert!(matches!(r, Err(CortexError::ReadOnly(_))), "{r:?}");
    }
    // A move is still followed in memory (identities read at startup), the file stays as it was.
    s.check_areas(&[e.area()]);
    std::fs::rename(e.root.join("kpi-acqua.md"), e.root.join("kpi-water.md")).unwrap();
    s.on_changes(
        &e.area(),
        &changes(
            &e.root,
            &[
                (RawKind::Renamed, "kpi-acqua.md"),
                (RawKind::Renamed, "kpi-water.md"),
            ],
        ),
    );
    assert_eq!(s.get(A).paths, ["kpi-water.md"]);
    assert_eq!(e.text(), before);
    // A corrupt file is left where it is when read-only.
    std::fs::write(e.data.join(AREAS_FILE), "nope").unwrap();
    let gate = Arc::new(WriteGate::new(
        DataDirInfo {
            path: e.data.clone(),
            isolated: true,
            writable: false,
            readonly_reason: Some(ReadonlyReason::NotWritable),
        },
        Box::new(common::FakeProbe::quiet()),
    ));
    let s = PinStore::open(gate, Duration::ZERO);
    assert!(s.warning().unwrap().contains("left where it is"));
    assert_eq!(
        std::fs::read_to_string(e.data.join(AREAS_FILE)).unwrap(),
        "nope"
    );
}

#[test]
fn a_live_watcher_follows_a_move_of_a_note_that_is_not_open() {
    let e = env();
    let s = e.store();
    let svc =
        FilesService::with_options(common::isolated_gate(&e.data), ScanOptions::default(), true);
    let store = Arc::clone(&s);
    svc.set_on_watch(Arc::new(move |area, c| store.on_changes(area, c)));
    s.pin(&e.area(), "kpi-acqua.md", None).unwrap();
    s.pin(&e.area(), "notes/b.md", None).unwrap();
    s.check_areas(&[e.area()]);
    // The area is watched without opening any note.
    svc.ensure_watch(&e.area());
    std::thread::sleep(Duration::from_millis(300));
    std::fs::rename(e.root.join("kpi-acqua.md"), e.root.join("kpi-water.md")).unwrap();
    assert!(
        common::eventually(Duration::from_secs(10), || s.get(A).paths
            == ["kpi-water.md", "notes/b.md"]),
        "{:?}",
        s.get(A)
    );
    std::fs::remove_file(e.root.join("notes/b.md")).unwrap();
    assert!(
        common::eventually(Duration::from_secs(10), || s.get(A).dropped
            == ["notes/b.md"]),
        "{:?}",
        s.get(A)
    );
    assert_eq!(s.get(A).paths, ["kpi-water.md"]);
    assert_eq!(
        areas_file::parse(&std::fs::read(e.data.join(AREAS_FILE)).unwrap())
            .unwrap()
            .pinned[A],
        ["kpi-water.md"]
    );
}

#[test]
fn ipc_sample_round_trips() {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ipc-samples/pins-view.json");
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap();
    let t: PinsView = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(serde_json::to_value(&t).unwrap(), v);
    assert_eq!(t.paths.len(), 2);
}
