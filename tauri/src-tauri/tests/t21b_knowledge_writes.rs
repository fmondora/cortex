//! T21b (I15 A): writes in an area. The incremental snapshot (create, modify, delete, rename, folder
//! move, rescan, Cortex's own save), the patch contract (`files_changes`, `full`), the independent caps,
//! triage looking only at changed notes through one coalescing worker, the index reading the snapshot,
//! and the T21b smoke's checks. Folders only under /tmp.

mod common;

use common::{isolated_gate, tmp};
use cortex_tauri_lib::bots::store::{BotStore, BotStoreConfig};
use cortex_tauri_lib::chat::store::ProjectRef;
use cortex_tauri_lib::files::scanner::{self, FileKind, ScanOptions};
use cortex_tauri_lib::files::watch::Changes;
use cortex_tauri_lib::files::{AreaFiles, FilesPatch, FilesService};
use cortex_tauri_lib::tasks::TaskStore;
use cortex_tauri_lib::triage::{self, Area, TriageService};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const ID: &str = "7D3E1A52-6B4C-4F8D-9E0A-21B0000000AA";

fn project(root: &Path) -> ProjectRef {
    ProjectRef {
        id: ID.into(),
        root_path: root.to_string_lossy().into_owned(),
    }
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// A service whose snapshot the test keeps current (no watcher: the test says which paths changed).
fn manual(data: &Path, root: &Path) -> (Arc<FilesService>, ProjectRef) {
    let svc = FilesService::with_options(isolated_gate(data), ScanOptions::default(), false);
    let p = project(root);
    svc.follow_manually(&p);
    svc.scan(&p).unwrap();
    (svc, p)
}

fn changes(paths: &[&str]) -> Changes {
    Changes {
        paths: paths.iter().map(|p| p.to_string()).collect(),
        ..Default::default()
    }
}

fn notes_of(entries: &[scanner::FileEntry]) -> BTreeSet<(String, Option<String>)> {
    entries
        .iter()
        .filter(|e| e.kind == FileKind::Note)
        .map(|e| (e.path.clone(), e.title.clone()))
        .collect()
}

/// The snapshot lists what a fresh walk lists.
fn same_as_fresh(svc: &FilesService, p: &ProjectRef) {
    let mine = svc.area_entries(p).unwrap();
    let fresh = scanner::scan(
        Path::new(&p.root_path),
        &HashMap::new(),
        &ScanOptions::default(),
    )
    .unwrap();
    assert_eq!(notes_of(&mine), notes_of(&fresh.entries));
    let paths = |es: &[scanner::FileEntry]| es.iter().map(|e| e.path.clone()).collect::<Vec<_>>();
    assert_eq!(paths(&mine), paths(&fresh.entries));
}

fn entry_paths(p: &FilesPatch) -> Vec<&str> {
    p.entries.iter().map(|e| e.path.as_str()).collect()
}

fn area_fixture(root: &Path) {
    write(root, "a/one.md", "# One\n");
    write(root, "a/two.md", "# Two\n");
    write(root, "b/three.md", "---\ntags: [x]\n---\n# Three\n");
    write(root, "src/main.rs", "fn main() {}\n");
}

#[test]
fn the_snapshot_follows_create_modify_delete_and_rename_without_walking() {
    let d = tmp();
    let root = d.path().join("area");
    area_fixture(&root);
    let (svc, p) = manual(&d.path().join("data"), &root);
    let r0 = svc.scan(&p).unwrap().revision;
    assert_eq!(svc.scan_stats(ID).walks, 1);

    // Create (in a new folder).
    write(&root, "c/d/new.md", "---\ntitle: Brand new\n---\nbody\n");
    assert!(svc.update_snapshot(&p, &changes(&["c/d/new.md"])));
    let patch = svc.changes(&p, r0);
    assert!(!patch.full);
    assert_eq!(entry_paths(&patch), ["c/d/new.md"]);
    assert_eq!(patch.entries[0].title.as_deref(), Some("Brand new"));
    assert_eq!(patch.folders, ["c", "c/d"]);
    assert_eq!(patch.notes, 4);
    let r1 = patch.revision;

    // Modify: the title is reread from the first bytes.
    write(&root, "a/one.md", "# One, renamed in the text\n");
    svc.update_snapshot(&p, &changes(&["a/one.md"]));
    let patch = svc.changes(&p, r1);
    assert_eq!(entry_paths(&patch), ["a/one.md"]);
    assert_eq!(
        patch.entries[0].title.as_deref(),
        Some("One, renamed in the text")
    );
    let r2 = patch.revision;

    // Nothing changed: no new revision.
    assert!(!svc.update_snapshot(&p, &changes(&["a/one.md"])));
    assert_eq!(svc.changes(&p, r2).revision, r2);

    // Delete.
    std::fs::remove_file(root.join("a/two.md")).unwrap();
    svc.update_snapshot(&p, &changes(&["a/two.md"]));
    let patch = svc.changes(&p, r2);
    assert_eq!(patch.removed, ["a/two.md"]);
    let r3 = patch.revision;

    // Rename (both names reported, as FSEvents does).
    std::fs::rename(root.join("b/three.md"), root.join("b/drei.md")).unwrap();
    svc.update_snapshot(&p, &changes(&["b/three.md", "b/drei.md"]));
    let patch = svc.changes(&p, r3);
    assert_eq!(patch.removed, ["b/three.md"]);
    assert_eq!(entry_paths(&patch), ["b/drei.md"]);
    assert_eq!(patch.entries[0].tags, ["x"]);

    // Everything since the first revision, in one patch.
    let all = svc.changes(&p, r0);
    assert_eq!(entry_paths(&all), ["a/one.md", "b/drei.md", "c/d/new.md"]);
    assert_eq!(all.removed, ["a/two.md", "b/three.md"]);

    let s = svc.scan_stats(ID);
    assert_eq!(s.walks, 1, "no walk after the first one");
    assert_eq!(s.updates, 4);
    same_as_fresh(&svc, &p);
    // scan_files answers from the snapshot.
    let t = svc.scan(&p).unwrap();
    assert_eq!(t.revision, r3 + 1);
    assert_eq!(svc.scan_stats(ID).walks, 1);
}

#[test]
fn a_folder_move_walks_that_folder_only_and_a_rescan_asks_for_a_reload() {
    let d = tmp();
    let root = d.path().join("area");
    area_fixture(&root);
    write(&root, "a/deep/four.md", "# Four\n");
    let (svc, p) = manual(&d.path().join("data"), &root);
    let r0 = svc.scan(&p).unwrap().revision;

    std::fs::rename(root.join("a"), root.join("z")).unwrap();
    svc.update_snapshot(&p, &changes(&["a", "z"]));
    let patch = svc.changes(&p, r0);
    assert!(!patch.full);
    for gone in ["a", "a/one.md", "a/two.md", "a/deep", "a/deep/four.md"] {
        assert!(patch.removed.contains(&gone.to_string()), "{gone}");
    }
    assert_eq!(
        entry_paths(&patch),
        ["z/deep/four.md", "z/one.md", "z/two.md"]
    );
    assert!(
        patch.folders.contains(&"z".to_string()) && patch.folders.contains(&"z/deep".to_string())
    );
    let s = svc.scan_stats(ID);
    assert_eq!((s.walks, s.folder_walks), (1, 1));
    same_as_fresh(&svc, &p);

    // A folder that went away (reported without its files).
    std::fs::remove_dir_all(root.join("z/deep")).unwrap();
    svc.update_snapshot(&p, &changes(&["z/deep"]));
    same_as_fresh(&svc, &p);

    // Events lost: a full walk; a WebView holding an older revision reloads.
    let before = svc.changes(&p, 0).revision;
    write(&root, "lost.md", "# Lost event\n");
    let rescan = Changes {
        rescan: true,
        ..Default::default()
    };
    assert!(svc.update_snapshot(&p, &rescan));
    assert_eq!(svc.scan_stats(ID).walks, 2);
    let patch = svc.changes(&p, before);
    assert!(patch.full, "a revision from before the walk must reload");
    assert!(!svc.changes(&p, patch.revision).full);
    same_as_fresh(&svc, &p);
}

#[cfg(unix)]
#[test]
fn hidden_folders_symlinks_and_excluded_paths_keep_the_scanner_rules() {
    let d = tmp();
    let root = d.path().join("area");
    let outside = d.path().join("outside");
    area_fixture(&root);
    write(&outside, "secret.md", "# Outside the area\n");
    let (svc, p) = manual(&d.path().join("data"), &root);
    let r0 = svc.scan(&p).unwrap().revision;

    write(&root, ".claude/agents/helper.md", "# Helper agent\n");
    write(&root, ".env", "TOKEN=local\n");
    write(&root, "node_modules/x/readme.md", "# Dependency\n");
    std::os::unix::fs::symlink(outside.join("secret.md"), root.join("link-out.md")).unwrap();
    std::os::unix::fs::symlink(root.join("a/one.md"), root.join("link-in.md")).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("door")).unwrap();
    svc.update_snapshot(
        &p,
        &changes(&[
            ".claude/agents/helper.md",
            ".env",
            "node_modules/x/readme.md",
            "link-out.md",
            "link-in.md",
            "door/secret.md",
        ]),
    );
    let patch = svc.changes(&p, r0);
    assert_eq!(
        entry_paths(&patch),
        [".claude/agents/helper.md", "link-in.md"]
    );
    assert!(
        patch.folders.is_empty(),
        "hidden folders are not tree folders"
    );
    same_as_fresh(&svc, &p);
}

#[test]
fn our_own_save_updates_one_entry_at_once() {
    let d = tmp();
    let root = d.path().join("area");
    area_fixture(&root);
    let (svc, p) = manual(&d.path().join("data"), &root);
    let r0 = svc.scan(&p).unwrap().revision;
    let read = svc.read(&p, "a/one.md").unwrap();
    svc.write(
        &p,
        "a/one.md",
        "# One, typed by hand\n\nmore text\n",
        Some(&read.hash),
        Default::default(),
    )
    .unwrap();
    // No watcher event needed: the save itself updated the snapshot.
    let patch = svc.changes(&p, r0);
    assert_eq!(entry_paths(&patch), ["a/one.md"]);
    assert!(patch.removed.is_empty() && patch.folders.is_empty());
    assert_eq!(
        patch.entries[0].title.as_deref(),
        Some("One, typed by hand")
    );
    let s = svc.scan_stats(ID);
    assert_eq!(
        (s.calls, s.walks),
        (2, 1),
        "the save neither scans nor walks"
    );
}

#[test]
fn without_a_watcher_or_a_snapshot_the_patch_says_full() {
    let d = tmp();
    let root = d.path().join("area");
    area_fixture(&root);
    let svc = FilesService::with_options(isolated_gate(d.path()), ScanOptions::default(), false);
    let p = project(&root);
    assert!(svc.changes(&p, 0).full, "no snapshot yet");
    let t = svc.scan(&p).unwrap();
    assert!(svc.changes(&p, t.revision).full, "not kept current");
    assert_eq!(svc.scan_stats(ID).full_patches, 2);
}

#[test]
fn the_caps_count_notes_first() {
    let d = tmp();
    let root = d.path().join("area");
    // Code at the root (walked first by the old scanner), notes in a folder.
    for i in 0..30 {
        write(&root, &format!("a{i:02}.ts"), "export {}\n");
    }
    for i in 0..6 {
        write(&root, &format!("z-notes/n{i}.md"), &format!("# Note {i}\n"));
    }
    let opts = ScanOptions {
        max_notes: 5,
        max_entries: 12,
        ..Default::default()
    };
    let r = scanner::scan(&root, &HashMap::new(), &opts).unwrap();
    let notes = r
        .entries
        .iter()
        .filter(|e| e.kind == FileKind::Note)
        .count();
    assert_eq!(notes, 5, "notes up to their cap, never cut by code files");
    assert_eq!(r.entries.len(), 12, "other files fill what is left");
    assert!(r.truncated && r.notes_truncated);
    // The notes kept are the first in path order, and so are the other files.
    assert_eq!(
        r.entries
            .iter()
            .filter(|e| e.kind != FileKind::Note)
            .map(|e| e.path.as_str())
            .collect::<Vec<_>>(),
        ["a00.ts", "a01.ts", "a02.ts", "a03.ts", "a04.ts", "a05.ts", "a06.ts"]
    );

    // The repo20k shape: 4 notes + many code files, then a burst brings the notes to the cap; the
    // snapshot keeps every note and matches a fresh walk with the same caps.
    let d2 = tmp();
    let root2 = d2.path().join("area");
    for i in 0..20 {
        write(&root2, &format!("src/u{i:02}.ts"), "export {}\n");
    }
    for i in 0..4 {
        write(&root2, &format!("notes/n{i}.md"), &format!("# Note {i}\n"));
    }
    let opts = ScanOptions {
        max_notes: 6,
        max_entries: 12,
        ..Default::default()
    };
    let svc = FilesService::with_options(isolated_gate(d2.path()), opts.clone(), false);
    let p = project(&root2);
    svc.follow_manually(&p);
    let t = svc.scan(&p).unwrap();
    assert_eq!((t.notes, t.files, t.truncated), (4, 12, true));
    write(&root2, "notes/n4.md", "# Note 4\n");
    write(&root2, "notes/n5.md", "# Note 5\n");
    write(&root2, "notes/n6.md", "# Note 6\n");
    svc.update_snapshot(&p, &changes(&["notes/n4.md", "notes/n5.md", "notes/n6.md"]));
    let patch = svc.changes(&p, t.revision);
    assert_eq!((patch.notes, patch.files), (6, 12));
    assert!(
        patch.notes_truncated,
        "the seventh note is over the notes cap"
    );
    assert!(
        patch.removed.contains(&"src/u07.ts".to_string()),
        "the last code files made room: {:?}",
        patch.removed
    );
    let fresh = scanner::scan(&root2, &HashMap::new(), &opts).unwrap();
    let mine = svc.area_entries(&p).unwrap();
    let paths = |es: &[scanner::FileEntry]| es.iter().map(|e| e.path.clone()).collect::<Vec<_>>();
    assert_eq!(
        paths(&mine).len(),
        fresh.entries.len(),
        "same number of entries as a fresh walk"
    );
    assert_eq!(
        paths(&mine)
            .into_iter()
            .filter(|p| p.ends_with(".ts"))
            .collect::<Vec<_>>(),
        paths(&fresh.entries)
            .into_iter()
            .filter(|p| p.ends_with(".ts"))
            .collect::<Vec<_>>()
    );
}

/* ---------- Triage: only the changed notes, one worker ---------- */

struct Tri {
    _d: tempfile::TempDir,
    root: std::path::PathBuf,
    data: std::path::PathBuf,
    svc: Arc<FilesService>,
    p: ProjectRef,
    triage: Arc<TriageService>,
}

fn tri() -> Tri {
    let d = tmp();
    let root = d.path().join("area");
    let data = d.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    area_fixture(&root);
    let (svc, p) = manual(&data, &root);
    let gate = isolated_gate(&data);
    let area = Area {
        id: ID.into(),
        name: "alfa".into(),
        root: root.clone(),
    };
    let triage = TriageService::new(
        Arc::clone(&gate),
        TaskStore::new(Arc::clone(&gate)),
        BotStore::new(
            Arc::clone(&gate),
            BotStoreConfig {
                trash_dir: Some(d.path().join("Trash")),
            },
        ),
        Arc::new(move || vec![area.clone()]),
    );
    triage.set_area_files(Arc::clone(&svc) as Arc<dyn AreaFiles>);
    Tri {
        _d: d,
        root,
        data,
        svc,
        p,
        triage,
    }
}

fn recorded(data: &Path, path: &str) -> usize {
    triage::load_state(data)
        .0
        .items
        .iter()
        .filter(|e| e.path == path)
        .count()
}

#[test]
fn triage_looks_only_at_changed_notes_and_records_an_item_once() {
    let t = tri();
    // A plain note changes (typing in it): nothing to do, no pass.
    write(&t.root, "a/one.md", "# One\n\ntyped\n");
    t.svc.update_snapshot(&t.p, &changes(&["a/one.md"]));
    t.triage.check_paths(ID, &["a/one.md".into()]);
    let s = t.triage.stats();
    assert_eq!((s.full_passes, s.path_passes, s.checks), (0, 0, 1));

    // A note gains #triage: one pass, recorded once.
    write(&t.root, "inbox/idea.md", "# An idea #triage\n");
    t.svc.update_snapshot(&t.p, &changes(&["inbox/idea.md"]));
    t.triage.check_paths(ID, &["inbox/idea.md".into()]);
    assert_eq!(t.triage.stats().path_passes, 1);
    assert_eq!(recorded(&t.data, "inbox/idea.md"), 1);

    // Editing it again (still an item): no pass, not recorded twice.
    write(&t.root, "inbox/idea.md", "# An idea #triage\n\nmore\n");
    t.svc.update_snapshot(&t.p, &changes(&["inbox/idea.md"]));
    t.triage.check_paths(ID, &["inbox/idea.md".into()]);
    assert_eq!(t.triage.stats().path_passes, 1);
    // A full pass afterwards does not record it again (T20b: once per note).
    t.triage.refresh(None);
    assert_eq!(recorded(&t.data, "inbox/idea.md"), 1);
    assert_eq!(t.triage.stats().full_passes, 1);

    // A note inside a moved folder is found through the folder's path.
    write(&t.root, "b/todo.md", "---\ntags: [triage]\n---\n# To do\n");
    std::fs::rename(t.root.join("b"), t.root.join("moved")).unwrap();
    t.svc.update_snapshot(&t.p, &changes(&["b", "moved"]));
    t.triage.check_paths(ID, &["b".into(), "moved".into()]);
    assert_eq!(recorded(&t.data, "moved/todo.md"), 1);
    assert_eq!(t.triage.stats().full_passes, 1, "no full pass for a change");
}

#[test]
fn the_triage_worker_coalesces_a_burst() {
    let t = tri();
    // The notes and the snapshot first, then the burst of 40 separate `queue_paths` calls. Writing
    // between the calls made the burst as slow as the disk: on a loaded machine the worker finished
    // each check before the next call came, so nothing was left to coalesce (40 checks).
    let mut rels = vec![];
    for i in 0..40 {
        let rel = format!("inbox/n{i:02}.md");
        let tag = if i == 7 { " #triage" } else { "" };
        write(&t.root, &rel, &format!("# Note {i}{tag}\n"));
        t.svc.update_snapshot(&t.p, &changes(&[&rel]));
        rels.push(rel);
    }
    for rel in rels {
        t.triage.queue_paths(ID, &[rel]);
    }
    assert!(t.triage.wait_idle(Duration::from_secs(10)));
    let s = t.triage.stats();
    assert!(
        s.checks >= 1 && s.checks < 40,
        "{} checks for 40 changes",
        s.checks
    );
    assert_eq!(s.path_passes, 1);
    assert_eq!(s.full_passes, 0);
    assert_eq!(recorded(&t.data, "inbox/n07.md"), 1);
    // A rescan: one full pass through the worker.
    t.triage.queue_full(ID);
    assert!(t.triage.wait_idle(Duration::from_secs(10)));
    assert_eq!(t.triage.stats().full_passes, 1);
    assert_eq!(recorded(&t.data, "inbox/n07.md"), 1);
}

/* ---------- The real watcher: coalesced events, the snapshot current ---------- */

#[test]
fn a_burst_of_writes_is_coalesced_and_the_snapshot_follows_the_watcher() {
    let d = tmp();
    let root = d.path().join("area");
    area_fixture(&root);
    let svc = FilesService::with_options(isolated_gate(d.path()), ScanOptions::default(), true);
    let got: Arc<std::sync::Mutex<Vec<cortex_tauri_lib::files::FilesChanged>>> = Arc::default();
    let g = Arc::clone(&got);
    svc.set_on_changed(Arc::new(move |e| g.lock().unwrap().push(e)));
    let p = project(&root);
    let r0 = svc.scan(&p).unwrap().revision;
    std::thread::sleep(Duration::from_millis(300));
    for i in 0..30 {
        write(
            &root,
            &format!("a/burst-{i:02}.md"),
            &format!("# Burst {i}\n"),
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let want: BTreeSet<String> = (0..30).map(|i| format!("a/burst-{i:02}.md")).collect();
    assert!(common::eventually(Duration::from_secs(5), || {
        let seen: BTreeSet<String> = got
            .lock()
            .unwrap()
            .iter()
            .flat_map(|e| e.paths.clone())
            .collect();
        want.is_subset(&seen)
    }));
    let events = got.lock().unwrap().len();
    assert!(events < 15, "{events} events for 30 writes in ~0.6 s");
    let patch = svc.changes(&p, r0);
    assert!(!patch.full);
    let added: BTreeSet<String> = patch.entries.iter().map(|e| e.path.clone()).collect();
    assert!(want.is_subset(&added));
    let s = svc.scan_stats(ID);
    assert_eq!(s.walks, 1, "the burst cost no walk");
    // scan_files now answers from the snapshot.
    let t = svc.scan(&p).unwrap();
    assert_eq!(t.notes, 33);
    assert_eq!(svc.scan_stats(ID).walks, 1);
}

#[test]
fn the_echo_of_our_own_save_sends_nothing_and_a_change_from_outside_still_goes_at_once() {
    let d = tmp();
    let root = d.path().join("area");
    area_fixture(&root);
    let svc = FilesService::with_options(isolated_gate(d.path()), ScanOptions::default(), true);
    let got: Arc<
        std::sync::Mutex<Vec<(std::time::Instant, cortex_tauri_lib::files::FilesChanged)>>,
    > = Arc::default();
    let g = Arc::clone(&got);
    svc.set_on_changed(Arc::new(move |e| {
        g.lock().unwrap().push((std::time::Instant::now(), e))
    }));
    let p = project(&root);
    let r0 = svc.scan(&p).unwrap().revision;
    std::thread::sleep(Duration::from_millis(300));
    got.lock().unwrap().clear();
    let read = svc.read(&p, "a/one.md").unwrap();
    svc.write(
        &p,
        "a/one.md",
        "# One, typed by hand\n",
        Some(&read.hash),
        Default::default(),
    )
    .unwrap();
    // The watcher's echo (50 ms debounce, FSEvents latency) has come and gone by now.
    std::thread::sleep(Duration::from_millis(700));
    assert!(
        got.lock().unwrap().is_empty(),
        "our own save sent files-changed: {:?}",
        got.lock()
            .unwrap()
            .iter()
            .map(|(_, e)| &e.paths)
            .collect::<Vec<_>>()
    );
    // The snapshot has the save anyway (one entry).
    assert_eq!(entry_paths(&svc.changes(&p, r0)), ["a/one.md"]);
    // The same note written from outside right after: not an echo, delivered on the leading edge.
    let t = std::time::Instant::now();
    write(&root, "a/one.md", "# One, from outside\n\nlonger text\n");
    assert!(common::eventually(Duration::from_secs(3), || {
        got.lock()
            .unwrap()
            .iter()
            .any(|(_, e)| e.paths.iter().any(|x| x == "a/one.md"))
    }));
    let (at, _) = got.lock().unwrap()[0].clone();
    assert!(
        at - t < Duration::from_millis(250),
        "held back by the coalescing window: {:?}",
        at - t
    );
    let patch = svc.changes(&p, r0);
    assert_eq!(patch.entries[0].title.as_deref(), Some("One, from outside"));
}

/* ---------- The T21b smoke's checks ---------- */

#[test]
fn the_writes_smoke_checks_bite() {
    use cortex_tauri_lib::writes_smoke::writes_failures;
    let good = serde_json::json!({
        "name": "vault5k", "count": 150, "seen": 150, "maxLatencyMs": 320, "burstMaxTaskMs": 25,
        "burstWalks": 0, "burstScanBytes": 0, "autosaveScanCalls": 0, "autosaveWalks": 0,
        "autosaveTriagePasses": 0, "autosaveTreeLoads": 0, "autosaveSaved": true,
        "autosaveEntryUpdated": true, "searchHits": 150, "expectedNotes": 5000, "notesListed": 5000,
    });
    assert!(
        writes_failures(&good).is_empty(),
        "{:?}",
        writes_failures(&good)
    );
    for (k, v) in [
        ("seen", serde_json::json!(149)),
        ("maxLatencyMs", serde_json::json!(500)),
        ("burstMaxTaskMs", serde_json::json!(100)),
        ("burstWalks", serde_json::json!(2)),
        ("burstScanBytes", serde_json::json!(204800)),
        ("autosaveScanCalls", serde_json::json!(1)),
        ("autosaveWalks", serde_json::json!(1)),
        ("autosaveTriagePasses", serde_json::json!(1)),
        ("autosaveTreeLoads", serde_json::json!(1)),
        ("autosaveEntryUpdated", serde_json::json!(false)),
        ("searchHits", serde_json::json!(149)),
        ("notesListed", serde_json::json!(4850)),
    ] {
        let mut bad = good.clone();
        bad[k] = v;
        assert!(!writes_failures(&bad).is_empty(), "{k} must fail");
    }
}
