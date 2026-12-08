//! T21a (I15 A): one scan per area at a time with a shared cache, the titles cache on disk
//! (`scan-cache.json`), and the perf smoke's checks. Folders only under /tmp.

mod common;

use common::{isolated_gate, tmp};
use cortex_tauri_lib::chat::store::ProjectRef;
use cortex_tauri_lib::data_dir::DataDirInfo;
use cortex_tauri_lib::files::scan_cache::{self, SCAN_CACHE_FILE};
use cortex_tauri_lib::files::scanner::ScanOptions;
use cortex_tauri_lib::files::tree::TreeNode;
use cortex_tauri_lib::files::{FileTree, FilesService, ScanStats};
use cortex_tauri_lib::gate::WriteGate;
use cortex_tauri_lib::launch::LaunchStamps;
use std::path::Path;
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant, SystemTime};

const ID: &str = "7D3E1A52-6B4C-4F8D-9E0A-1B2C3D4E5F61";

fn project(root: &Path) -> ProjectRef {
    ProjectRef {
        id: ID.into(),
        root_path: root.to_string_lossy().into_owned(),
    }
}

fn service(data: &Path) -> Arc<FilesService> {
    FilesService::with_options(isolated_gate(data), ScanOptions::default(), false)
}

/// `n` notes in a few folders; `same.md` holds the title «Old».
fn area(root: &Path, n: usize) {
    for i in 0..n {
        let p = root.join(format!("f{}/note-{i:04}.md", i % 7));
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(
            p,
            format!(
                "---\ntags: [t{}]\n---\n# Note {i}\n\n{}\n",
                i % 3,
                "text ".repeat(200)
            ),
        )
        .unwrap();
    }
    std::fs::write(root.join("same.md"), "# Old\n").unwrap();
}

/// Rewrites `same.md` with another title of the same size, and puts its date back: only a cache
/// (date and size equal) still answers «Old».
fn swap_title_keeping_date_and_size(root: &Path) {
    let p = root.join("same.md");
    let before = std::fs::metadata(&p).unwrap().modified().unwrap();
    std::fs::write(&p, "# New\n").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&p)
        .unwrap()
        .set_modified(before)
        .unwrap();
}

fn title_of(tree: &FileTree, path: &str) -> Option<String> {
    fn walk(ns: &[TreeNode], path: &str) -> Option<String> {
        for n in ns {
            if n.path == path && !n.dir {
                return n.title.clone();
            }
            if let Some(t) = walk(&n.children, path) {
                return Some(t);
            }
        }
        None
    }
    walk(&tree.nodes, path)
}

fn wait_for(p: &Path) -> bool {
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        if p.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// T21a §1.3: two scans of the same area at once walk the folder once, and the second never starts
/// from an empty cache (before T21a `mem::take` left it empty: the second scan reread every note and
/// saw «New»).
#[test]
fn two_scans_at_once_share_the_cache_and_walk_once() {
    let d = tmp();
    let root = d.path().join("area");
    let data = d.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    area(&root, 600);
    let svc = service(&data);
    let p = project(&root);
    let warm = svc.scan(&p).unwrap();
    assert_eq!(title_of(&warm, "same.md").as_deref(), Some("Old"));
    swap_title_keeping_date_and_size(&root);

    let gate = Arc::new(Barrier::new(2));
    let runs: Vec<_> = (0..2)
        .map(|_| {
            let (svc, p, gate) = (Arc::clone(&svc), p.clone(), Arc::clone(&gate));
            std::thread::spawn(move || {
                gate.wait();
                svc.scan(&p).unwrap()
            })
        })
        .collect();
    let trees: Vec<FileTree> = runs.into_iter().map(|h| h.join().unwrap()).collect();
    for t in &trees {
        assert_eq!(
            title_of(t, "same.md").as_deref(),
            Some("Old"),
            "a scan started from an empty cache"
        );
        assert_eq!(t.notes, 601);
    }
    assert_eq!(trees[0], trees[1]);
    let s = svc.scan_stats(ID);
    assert_eq!(s.calls, 3);
    assert_eq!(
        s.walks, 2,
        "the two concurrent scans walked the disk twice: {s:?}"
    );
}

/// T21a §1.3: a scan that fails (folder gone) leaves the cache as it was.
#[test]
fn a_failed_scan_keeps_the_cache() {
    let d = tmp();
    let root = d.path().join("area");
    let data = d.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    area(&root, 5);
    let svc = service(&data);
    let p = project(&root);
    svc.scan(&p).unwrap();
    std::fs::rename(&root, d.path().join("away")).unwrap();
    assert!(svc.scan(&p).is_err());
    std::fs::rename(d.path().join("away"), &root).unwrap();
    swap_title_keeping_date_and_size(&root);
    assert_eq!(
        title_of(&svc.scan(&p).unwrap(), "same.md").as_deref(),
        Some("Old")
    );
}

/// T21a §1.6: a new launch (another service on the same data folder) reads the titles of unchanged
/// notes from `scan-cache.json`, rereads a note whose date changed, and ignores the cache of an area
/// whose folder moved.
#[test]
fn the_disk_cache_spares_the_reads_of_a_cold_launch() {
    let d = tmp();
    let root = d.path().join("area");
    let data = d.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    area(&root, 40);
    let p = project(&root);
    let first = service(&data);
    first.scan(&p).unwrap();
    assert_eq!(first.scan_stats(ID).from_disk_cache, 0);
    assert!(
        wait_for(&data.join(SCAN_CACHE_FILE)),
        "scan-cache.json not written"
    );
    let file = scan_cache::load(&data);
    assert_eq!(file.areas[ID].notes.len(), 41);

    swap_title_keeping_date_and_size(&root);
    std::fs::write(root.join("f0/note-0000.md"), "# Renamed note\n").unwrap();
    let later = SystemTime::now() + Duration::from_secs(5);
    std::fs::File::options()
        .write(true)
        .open(root.join("f0/note-0000.md"))
        .unwrap()
        .set_modified(later)
        .unwrap();

    let second = service(&data);
    let t = second.scan(&p).unwrap();
    let s: ScanStats = second.scan_stats(ID);
    assert_eq!(s.from_disk_cache, 41);
    assert_eq!(
        title_of(&t, "same.md").as_deref(),
        Some("Old"),
        "date and size equal: from the cache"
    );
    assert_eq!(
        title_of(&t, "f0/note-0000.md").as_deref(),
        Some("Renamed note"),
        "date changed: reread"
    );

    // The same area id at another folder: the cache is not used.
    let moved = d.path().join("moved");
    std::fs::rename(&root, &moved).unwrap();
    let third = service(&data);
    let t = third.scan(&project(&moved)).unwrap();
    assert_eq!(title_of(&t, "same.md").as_deref(), Some("New"));
}

/// T21a §1.6: read-only, the cache file is never written; an unreadable one is ignored.
#[test]
fn the_disk_cache_is_not_written_read_only_and_a_bad_file_is_ignored() {
    let d = tmp();
    let root = d.path().join("area");
    let data = d.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    area(&root, 3);
    let gate = Arc::new(WriteGate::new(
        DataDirInfo {
            path: data.clone(),
            isolated: false,
            writable: false,
            readonly_reason: None,
        },
        Box::new(common::FakeProbe::quiet()),
    ));
    let ro = FilesService::with_options(gate, ScanOptions::default(), false);
    ro.scan(&project(&root)).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(!data.join(SCAN_CACHE_FILE).exists());

    std::fs::write(data.join(SCAN_CACHE_FILE), "{ not json").unwrap();
    let svc = service(&data);
    let t = svc.scan(&project(&root)).unwrap();
    assert_eq!(t.notes, 4);
    assert_eq!(svc.scan_stats(ID).from_disk_cache, 0);
}

/// T21a smoke checks: the thresholds bite.
#[test]
fn the_perf_smoke_checks_bite() {
    let one = ScanStats {
        calls: 1,
        walks: 1,
        first_walk_ms: 400.0,
        last_walk_ms: 400.0,
        from_disk_cache: 2006,
        ..Default::default()
    };
    let good = serde_json::json!({
        "name": "notes2k", "notes": 2006, "reachable": 2006, "listReachable": 2006,
        "expandMaxTaskMs": 40, "expandNoteRows": 60, "expandDomNodes": 2500,
        "filterMaxTaskMs": 30, "filterNoteRows": 50,
        "lastNoteShown": true, "endFocusesLast": true, "treeEndFocusesLast": true, "oneTree": true,
        "openMs": 120,
    });
    assert!(cortex_tauri_lib::perf_failures(1, &good, &one).is_empty());
    assert!(cortex_tauri_lib::perf_failures(2, &good, &one).is_empty());
    let mut slow = good.clone();
    slow["expandMaxTaskMs"] = 533.into();
    slow["expandDomNodes"] = 30711.into();
    slow["reachable"] = 200.into();
    assert_eq!(cortex_tauri_lib::perf_failures(1, &slow, &one).len(), 3);
    let two = ScanStats {
        calls: 2,
        walks: 2,
        ..one
    };
    assert_eq!(cortex_tauri_lib::perf_failures(1, &good, &two).len(), 1);
    let mut late = good.clone();
    late["openMs"] = 340.into();
    let cold = ScanStats {
        from_disk_cache: 0,
        ..one
    };
    assert_eq!(cortex_tauri_lib::perf_failures(2, &late, &cold).len(), 2);

    let ok = LaunchStamps {
        window_ms: Some(150.0),
        first_screen_ms: Some(900.0),
        index_start_ms: Some(2150.0),
        index_first_pass_ms: Some(2600.0),
        triage_start_ms: Some(2600.0),
        triage_end_ms: Some(2700.0),
    };
    assert!(cortex_tauri_lib::launch_failures(&ok).is_empty());
    // As before T21a: the index 1.5 s after launch, triage at 3 s whatever the index did.
    let before = LaunchStamps {
        index_start_ms: Some(1500.0),
        index_first_pass_ms: Some(3500.0),
        triage_start_ms: Some(3000.0),
        ..ok
    };
    assert_eq!(cortex_tauri_lib::launch_failures(&before).len(), 2);
    assert_eq!(
        cortex_tauri_lib::launch_failures(&LaunchStamps::default()).len(),
        1
    );
}
