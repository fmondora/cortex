//! T4 criterion 4: the cases of the ported Swift tests (`KnowledgeScannerTests`, `NoteFileServiceTests`,
//! `ConflictGuardTests`, `NoSpuriousWriteTests`, `RenameFollowTests`, `EmptyFolderTests`) on the disk
//! side: scanning, conflicts, no spurious writes, rename following, empty folders,
//! encodings/BOM/line endings. Plus criterion 5 (watcher within 300 ms) with real FSEvents. /tmp only.
#![cfg(unix)]

mod common;

use common::{eventually, isolated_gate, tmp};
use cortex_tauri_lib::chat::store::ProjectRef;
use cortex_tauri_lib::data_dir::DataDirInfo;
use cortex_tauri_lib::error::CortexError;
use cortex_tauri_lib::files::doc::{self, ContentKind, FileIdentity, TextFormat, WriteStatus};
use cortex_tauri_lib::files::encoding::{Encoding, Newline};
use cortex_tauri_lib::files::scanner::{self, ScanOptions};
use cortex_tauri_lib::files::watch::{self, Changes, RawEvent, RawKind};
use cortex_tauri_lib::files::{tree, FilesChanged, FilesService};
use cortex_tauri_lib::gate::WriteGate;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

fn write(root: &Path, rel: &str, bytes: impl AsRef<[u8]>) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
}

fn project(root: &Path) -> ProjectRef {
    ProjectRef {
        id: "3F2504E0-4F89-11D3-9A0C-0305E82C3301".into(),
        root_path: root.to_string_lossy().into_owned(),
    }
}

fn service(data: &Path) -> Arc<FilesService> {
    FilesService::with_options(isolated_gate(data), ScanOptions::default(), false)
}

fn mtime(p: &Path) -> SystemTime {
    std::fs::metadata(p).unwrap().modified().unwrap()
}

fn fmt(content: &doc::FileContent) -> TextFormat {
    TextFormat {
        encoding: content.encoding,
        bom: content.bom,
        newline: content.newline,
    }
}

fn paths(r: &scanner::ScanResult) -> Vec<&str> {
    r.entries.iter().map(|e| e.path.as_str()).collect()
}

/* ---------- Scanner (KnowledgeScannerTests, EmptyFolderTests) ---------- */

#[test]
fn finds_files_recursively_and_skips_excluded_folders() {
    let d = tmp();
    let r = d.path();
    write(r, "Idee.md", "# Idee");
    write(r, "docs/Piano.md", "# Piano");
    write(r, "src/main.rs", "fn main() {}");
    write(r, ".git/HEAD", "ref");
    write(r, "node_modules/x/README.md", "# no");
    write(r, ".obsidian/app.md", "# no");
    write(r, "target/debug/x.md", "# no");
    write(r, ".claude/agents/revisore.md", "# Revisore");
    write(r, ".env", "SEGRETO=local");
    write(r, "docs/.DS_Store", "x");
    let res = scanner::scan(r, &HashMap::new(), &ScanOptions::default()).unwrap();
    assert_eq!(
        paths(&res),
        [
            ".claude/agents/revisore.md",
            "Idee.md",
            "docs/Piano.md",
            "src/main.rs"
        ]
    );
    let piano = res
        .entries
        .iter()
        .find(|e| e.path == "docs/Piano.md")
        .unwrap();
    assert_eq!(piano.title.as_deref(), Some("Piano"));
}

#[test]
fn error_if_the_folder_does_not_exist() {
    let e = scanner::scan(
        Path::new("/tmp/cortex-tauri-non-esiste-mai"),
        &HashMap::new(),
        &ScanOptions::default(),
    );
    assert!(matches!(e, Err(CortexError::NotFound(_))));
}

#[test]
fn title_tags_and_name_fallback() {
    let d = tmp();
    write(
        d.path(),
        "a.md",
        "---\ntags: [uno]\n---\n# Titolo #due\n\n#tre",
    );
    write(d.path(), "senza-titolo.md", "solo testo");
    let res = scanner::scan(d.path(), &HashMap::new(), &ScanOptions::default()).unwrap();
    assert_eq!(res.entries[0].title.as_deref(), Some("Titolo"));
    assert_eq!(res.entries[0].tags, ["uno", "due", "tre"]);
    assert_eq!(res.entries[1].title.as_deref(), Some("senza-titolo"));
}

#[test]
fn follows_note_links_but_not_folders_nor_outside_the_project() {
    let d = tmp();
    let outside = tmp();
    let r = d.path();
    write(r, "AGENTS.md", "# Agenti");
    write(r, "sub/vera.md", "# Vera");
    write(outside.path(), "segreto.md", "# Segreto");
    std::os::unix::fs::symlink(r.join("AGENTS.md"), r.join("CLAUDE.md")).unwrap();
    std::os::unix::fs::symlink(r.join("sub"), r.join("collegata")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("segreto.md"), r.join("fuori.md")).unwrap();
    let res = scanner::scan(r, &HashMap::new(), &ScanOptions::default()).unwrap();
    assert_eq!(paths(&res), ["AGENTS.md", "CLAUDE.md", "sub/vera.md"]);
    // Reading the link leading outside is not possible.
    assert!(doc::read(r, "fuori.md").is_err());
    assert_eq!(
        doc::read(r, "CLAUDE.md").unwrap().0.text.as_deref(),
        Some("# Agenti")
    );
}

#[test]
fn reads_non_utf8_files() {
    let d = tmp();
    write(d.path(), "vecchia.md", b"# Citt\xe0 \x80\n");
    let res = scanner::scan(d.path(), &HashMap::new(), &ScanOptions::default()).unwrap();
    assert_eq!(res.entries[0].title.as_deref(), Some("Città €"));
    let (c, _) = doc::read(d.path(), "vecchia.md").unwrap();
    assert_eq!(c.encoding, Encoding::Windows1252);
    assert_eq!(c.text.as_deref(), Some("# Città €\n"));
}

#[test]
fn reports_truncation_beyond_the_note_limit() {
    let d = tmp();
    for i in 0..5 {
        write(d.path(), &format!("n{i}.md"), "# n");
    }
    write(d.path(), "codice.rs", "x");
    let opts = ScanOptions {
        max_notes: 3,
        ..ScanOptions::default()
    };
    let res = scanner::scan(d.path(), &HashMap::new(), &opts).unwrap();
    assert!(res.notes_truncated);
    assert_eq!(
        res.entries
            .iter()
            .filter(|e| e.kind == scanner::FileKind::Note)
            .count(),
        3
    );
    assert!(res.entries.iter().any(|e| e.path == "codice.rs"));
}

#[test]
fn metadata_only_from_the_prefix_and_nothing_beyond_2_mb() {
    let d = tmp();
    let mut big = "x".repeat(20 * 1024);
    big.push_str("\n# Titolo troppo in fondo\n");
    write(d.path(), "lunga.md", &big);
    let mut huge = "# Enorme\n".to_string();
    huge.push_str(&"y".repeat(2_000_100));
    write(d.path(), "enorme.md", &huge);
    let res = scanner::scan(d.path(), &HashMap::new(), &ScanOptions::default()).unwrap();
    let get = |p: &str| {
        res.entries
            .iter()
            .find(|e| e.path == p)
            .unwrap()
            .title
            .clone()
    };
    assert_eq!(get("lunga.md").as_deref(), Some("lunga"));
    // Beyond 2 MB: it shows up, but without reading the metadata (title = file name).
    assert_eq!(get("enorme.md").as_deref(), Some("enorme"));
}

#[test]
fn reuses_metadata_of_unchanged_files() {
    let d = tmp();
    write(d.path(), "a.md", "# Primo");
    let first = scanner::scan(d.path(), &HashMap::new(), &ScanOptions::default()).unwrap();
    let mut cache: HashMap<_, _> = first
        .entries
        .iter()
        .map(|e| (e.path.clone(), e.clone()))
        .collect();
    // A different title in the cache, same date and size: reused without re-reading.
    cache.get_mut("a.md").unwrap().title = Some("Dalla cache".into());
    let second = scanner::scan(d.path(), &cache, &ScanOptions::default()).unwrap();
    assert_eq!(second.entries[0].title.as_deref(), Some("Dalla cache"));
}

#[test]
fn empty_folders_yes_but_not_hidden_or_excluded() {
    let d = tmp();
    let r = d.path();
    write(r, "Idee.md", "# Idee");
    std::fs::create_dir_all(r.join("vuota")).unwrap();
    std::fs::create_dir_all(r.join("annidata/solo-sotto")).unwrap();
    write(r, "docs/Piano.md", "# Piano");
    write(r, "src/main.swift", "print(1)");
    std::fs::create_dir_all(r.join("src/Vuota")).unwrap();
    std::fs::create_dir_all(r.join(".claude/vuota")).unwrap();
    std::fs::create_dir_all(r.join("node_modules/pkg")).unwrap();
    let res = scanner::scan(r, &HashMap::new(), &ScanOptions::default()).unwrap();
    let t = tree::build(&res.entries, &res.folders);
    let folders: BTreeSet<String> = tree::folder_paths(&t);
    let want: BTreeSet<String> = [
        "annidata",
        "annidata/solo-sotto",
        "docs",
        "src",
        "src/Vuota",
        "vuota",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert_eq!(folders, want);
    assert_eq!(t.iter().find(|n| n.path == "vuota").unwrap().count, 0);
}

#[test]
fn a_created_folder_stays_after_a_new_scan() {
    let d = tmp();
    write(d.path(), "Idee.md", "# Idee");
    let svc = service(d.path());
    let p = project(d.path());
    svc.scan(&p).unwrap();
    std::fs::create_dir_all(d.path().join("Progetti/2026")).unwrap();
    let t = svc.scan(&p).unwrap();
    let folders = tree::folder_paths(&t.nodes);
    assert!(folders.contains("Progetti") && folders.contains("Progetti/2026"));
}

/* ---------- Reading and writing (NoteFileServiceTests, NoSpuriousWriteTests) ---------- */

#[test]
fn save_is_atomic_and_keeps_the_encoding() {
    let d = tmp();
    write(d.path(), "w.md", b"# Caff\xe8\r\n");
    let (c, id) = doc::read(d.path(), "w.md").unwrap();
    assert_eq!(
        (c.encoding, c.newline),
        (Encoding::Windows1252, Newline::Crlf)
    );
    let out = doc::write(d.path(), "w.md", "# Caffè lungo\n", Some(&c.hash), fmt(&c)).unwrap();
    assert_eq!(out.status, WriteStatus::Saved);
    assert_eq!(
        std::fs::read(d.path().join("w.md")).unwrap(),
        b"# Caff\xe8 lungo\r\n"
    );
    // The atomic save replaces the file: new identity.
    assert_ne!(FileIdentity::of(&d.path().join("w.md")), id);
    // No temporary file left around.
    let left: Vec<_> = std::fs::read_dir(d.path())
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert_eq!(left.len(), 1);
}

#[test]
fn unrepresentable_text_switches_to_utf8() {
    let d = tmp();
    write(d.path(), "w.md", b"\xe8");
    let (c, _) = doc::read(d.path(), "w.md").unwrap();
    let out = doc::write(d.path(), "w.md", "è 🙂", Some(&c.hash), fmt(&c)).unwrap();
    assert_eq!(out.encoding, Encoding::Utf8);
    assert_eq!(
        std::fs::read_to_string(d.path().join("w.md")).unwrap(),
        "è 🙂"
    );
}

#[test]
fn bom_and_line_endings_are_kept() {
    let d = tmp();
    write(d.path(), "b.md", b"\xEF\xBB\xBF# T\r\nriga\r\n");
    let (c, _) = doc::read(d.path(), "b.md").unwrap();
    assert!(c.bom);
    assert_eq!(c.text.as_deref(), Some("# T\r\nriga\r\n"));
    doc::write(d.path(), "b.md", "# T\nriga due\n", Some(&c.hash), fmt(&c)).unwrap();
    assert_eq!(
        std::fs::read(d.path().join("b.md")).unwrap(),
        b"\xEF\xBB\xBF# T\r\nriga due\r\n"
    );
}

#[test]
fn open_save_and_close_without_changes_does_not_touch_the_file() {
    let d = tmp();
    let f = d.path().join("m.md");
    // Mixed line endings: the WebView sees them all as \n; if the text does not change, the file stays as it is.
    write(d.path(), "m.md", b"# M\r\nuno\ndue\r");
    let before = (mtime(&f), std::fs::read(&f).unwrap(), FileIdentity::of(&f));
    let (c, _) = doc::read(d.path(), "m.md").unwrap();
    assert_eq!(c.newline, Newline::Mixed);
    std::thread::sleep(Duration::from_millis(20));
    let out = doc::write(d.path(), "m.md", "# M\nuno\ndue\n", Some(&c.hash), fmt(&c)).unwrap();
    assert_eq!(out.status, WriteStatus::Unchanged);
    assert_eq!(out.hash.as_deref(), Some(c.hash.as_str()));
    assert_eq!(
        (mtime(&f), std::fs::read(&f).unwrap(), FileIdentity::of(&f)),
        before
    );
}

#[test]
fn edit_and_undo_does_not_write() {
    let d = tmp();
    let f = d.path().join("n.md");
    write(d.path(), "n.md", "# N\n");
    let before = mtime(&f);
    let (c, _) = doc::read(d.path(), "n.md").unwrap();
    std::thread::sleep(Duration::from_millis(20));
    // The user types and then goes back to the previous text: autosave sends the original text.
    let out = doc::write(d.path(), "n.md", "# N\n", Some(&c.hash), fmt(&c)).unwrap();
    assert_eq!(out.status, WriteStatus::Unchanged);
    assert_eq!(mtime(&f), before);
}

#[test]
fn edit_writes_once_and_then_nothing_more() {
    let d = tmp();
    let f = d.path().join("n.md");
    write(d.path(), "n.md", "# N\n");
    let (c, _) = doc::read(d.path(), "n.md").unwrap();
    let first = doc::write(d.path(), "n.md", "# N\nnuovo\n", Some(&c.hash), fmt(&c)).unwrap();
    assert_eq!(first.status, WriteStatus::Saved);
    let after = mtime(&f);
    std::thread::sleep(Duration::from_millis(20));
    let again = doc::write(
        d.path(),
        "n.md",
        "# N\nnuovo\n",
        first.hash.as_deref(),
        fmt(&c),
    )
    .unwrap();
    assert_eq!(again.status, WriteStatus::Unchanged);
    assert_eq!(mtime(&f), after);
}

/* ---------- Conflitti (ConflictGuardTests, NoteFileServiceTests) ---------- */

#[test]
fn an_external_change_between_read_and_save_is_a_conflict() {
    let d = tmp();
    let f = d.path().join("c.md");
    write(d.path(), "c.md", "# C\n");
    let (c, _) = doc::read(d.path(), "c.md").unwrap();
    write(d.path(), "c.md", "# C da fuori\n");
    let out = doc::write(d.path(), "c.md", "# C mia\n", Some(&c.hash), fmt(&c)).unwrap();
    assert_eq!(out.status, WriteStatus::Conflict);
    // Nothing was written: the external version is still there.
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "# C da fuori\n");
    assert_eq!(out.hash, Some(doc::hash(b"# C da fuori\n")));
    // «Keep my version»: write without an expected fingerprint.
    let keep = doc::write(d.path(), "c.md", "# C mia\n", None, fmt(&c)).unwrap();
    assert_eq!(keep.status, WriteStatus::Saved);
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "# C mia\n");
}

#[test]
fn a_touch_is_not_a_conflict() {
    let d = tmp();
    write(d.path(), "t.md", "# T\n");
    let (c, _) = doc::read(d.path(), "t.md").unwrap();
    std::thread::sleep(Duration::from_millis(20));
    write(d.path(), "t.md", "# T\n"); // same content, new date
    let out = doc::write(d.path(), "t.md", "# T\ndopo\n", Some(&c.hash), fmt(&c)).unwrap();
    assert_eq!(out.status, WriteStatus::Saved);
}

#[test]
fn a_deleted_file_is_not_silently_resurrected() {
    let d = tmp();
    write(d.path(), "sub/x.md", "# X\n");
    let (c, _) = doc::read(d.path(), "sub/x.md").unwrap();
    std::fs::remove_dir_all(d.path().join("sub")).unwrap();
    let out = doc::write(d.path(), "sub/x.md", "# X mia\n", Some(&c.hash), fmt(&c));
    // The folder is gone: the path does not resolve, no write.
    assert!(out.is_err() || out.unwrap().status == WriteStatus::Missing);
    assert!(!d.path().join("sub").exists());
    // «Recreate the file»: the folder too.
    let again = doc::write(d.path(), "sub/x.md", "# X mia\n", None, fmt(&c)).unwrap();
    assert_eq!(again.status, WriteStatus::Saved);
    assert_eq!(
        std::fs::read_to_string(d.path().join("sub/x.md")).unwrap(),
        "# X mia\n"
    );
}

#[test]
fn file_back_as_before_during_a_conflict_saves() {
    let d = tmp();
    write(d.path(), "r.md", "# R\n");
    let (c, _) = doc::read(d.path(), "r.md").unwrap();
    write(d.path(), "r.md", "# R esterna\n");
    assert_eq!(
        doc::write(d.path(), "r.md", "# R mia\n", Some(&c.hash), fmt(&c))
            .unwrap()
            .status,
        WriteStatus::Conflict
    );
    write(d.path(), "r.md", "# R\n"); // the other editor undoes
    assert_eq!(
        doc::write(d.path(), "r.md", "# R mia\n", Some(&c.hash), fmt(&c))
            .unwrap()
            .status,
        WriteStatus::Saved
    );
}

#[test]
fn read_only_writes_nothing() {
    let d = tmp();
    write(d.path(), "s.md", "# S\n");
    let gate = Arc::new(WriteGate::new(
        DataDirInfo {
            path: d.path().join("dati"),
            isolated: false,
            writable: false,
            readonly_reason: None,
        },
        Box::new(common::FakeProbe::quiet()),
    ));
    let svc = FilesService::with_options(gate, ScanOptions::default(), false);
    let p = project(d.path());
    let c = svc.read(&p, "s.md").unwrap();
    let e = svc.write(&p, "s.md", "# S mia\n", Some(&c.hash), fmt(&c));
    assert!(matches!(e, Err(CortexError::ReadOnly(_))));
    assert!(matches!(
        svc.create_note(&p, "", "Nuova", "# Nuova"),
        Err(CortexError::ReadOnly(_))
    ));
    assert!(matches!(
        svc.rename(&p, "s.md", "altra"),
        Err(CortexError::ReadOnly(_))
    ));
    assert_eq!(
        std::fs::read_to_string(d.path().join("s.md")).unwrap(),
        "# S\n"
    );
}

#[test]
fn only_notes_are_edited_and_nothing_leaves_the_project() {
    let d = tmp();
    write(d.path(), "main.rs", "fn main() {}");
    let svc = service(d.path());
    let p = project(d.path());
    let c = svc.read(&p, "main.rs").unwrap();
    assert!(!c.note);
    assert!(svc
        .write(&p, "main.rs", "x", Some(&c.hash), fmt(&c))
        .is_err());
    for bad in ["../fuori.md", "/etc/passwd", "a/../../b.md", "./x.md", ""] {
        assert!(svc.read(&p, bad).is_err(), "{bad}");
    }
}

#[test]
fn binary_and_too_big_carry_no_text() {
    let d = tmp();
    write(d.path(), "img.png", b"\x89PNG\r\n");
    write(d.path(), "dati.bin", b"ab\0cd");
    let f = std::fs::File::create(d.path().join("enorme.log")).unwrap();
    f.set_len(doc::TEXT_LIMIT + 1).unwrap();
    assert_eq!(
        doc::read(d.path(), "img.png").unwrap().0.kind,
        ContentKind::Binary
    );
    assert_eq!(
        doc::read(d.path(), "dati.bin").unwrap().0.kind,
        ContentKind::Binary
    );
    let (big, _) = doc::read(d.path(), "enorme.log").unwrap();
    assert_eq!(big.kind, ContentKind::TooLarge);
    assert!(big.text.is_none());
}

/* ---------- Names ---------- */

#[test]
fn new_note_with_unique_name_from_the_title() {
    let d = tmp();
    let a = doc::create_note(d.path(), "", "Riunione: lunedì", "# Riunione").unwrap();
    let b = doc::create_note(d.path(), "", "Riunione: lunedì", "# Altra").unwrap();
    let c = doc::create_note(d.path(), "note/2026", "../.nascosta", "x").unwrap();
    assert_eq!(a, "Riunione- lunedì.md");
    assert_eq!(b, "Riunione- lunedì 2.md");
    assert_eq!(c, "note/2026/-.nascosta.md");
    assert_eq!(
        std::fs::read_to_string(d.path().join(&a)).unwrap(),
        "# Riunione"
    );
    assert_eq!(
        std::fs::read_to_string(d.path().join(&b)).unwrap(),
        "# Altra"
    );
    assert_eq!(
        doc::create_note(d.path(), "", "   ", "").unwrap(),
        "Untitled.md"
    );
}

#[test]
fn rename_keeps_the_extension_and_refuses_collisions() {
    let d = tmp();
    write(d.path(), "docs/nota.md", "# n");
    write(d.path(), "docs/altra.md", "# a");
    assert_eq!(
        doc::rename(d.path(), "docs/nota.md", "Piano.md").unwrap(),
        "docs/Piano.md"
    );
    assert!(d.path().join("docs/Piano.md").exists());
    let e = doc::rename(d.path(), "docs/Piano.md", "altra");
    assert!(matches!(e, Err(CortexError::InvalidData(m)) if m.contains("altra.md")));
    assert!(doc::rename(d.path(), "docs/Piano.md", "  ").is_err());
    // Case only (APFS does not distinguish it): goes through a temporary name.
    assert_eq!(
        doc::rename(d.path(), "docs/Piano.md", "piano").unwrap(),
        "docs/piano.md"
    );
    assert!(scanner::exists_with_exact_case(d.path(), "docs/piano.md"));
    assert!(!scanner::exists_with_exact_case(d.path(), "docs/Piano.md"));
    // A folder.
    assert_eq!(
        doc::rename(d.path(), "docs", "Documenti").unwrap(),
        "Documenti"
    );
}

/* ---------- Rename following (RenameFollowTests) ---------- */

fn ev(kind: RawKind, root: &str, rel: &str, dir: bool) -> RawEvent {
    RawEvent::new(kind, PathBuf::from(format!("{root}/{rel}")), dir)
}

#[test]
fn file_and_folder_renames_produce_candidates() {
    let roots = vec![PathBuf::from("/p")];
    let c = watch::collect(
        &[
            ev(RawKind::Renamed, "/p", "docs/Alfa.md", false),
            ev(RawKind::Renamed, "/p", "docs/Beta.md", false),
            ev(RawKind::Modified, "/p", "docs/Gamma.md", false),
            ev(RawKind::Created, "/p", "docs/.cortex-tmp-abc", false),
            ev(RawKind::Created, "/p", ".git/index", false),
        ],
        &roots,
    );
    let set = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
    assert_eq!(c.renamed, set(&["docs/Alfa.md", "docs/Beta.md"]));
    assert_eq!(c.arrived, set(&["docs/Alfa.md", "docs/Beta.md"]));
    assert_eq!(c.move_candidates("docs/Alfa.md"), ["docs/Beta.md"]);
    assert_eq!(
        c.paths,
        set(&["docs/Alfa.md", "docs/Beta.md", "docs/Gamma.md"])
    );

    let f = watch::collect(
        &[
            ev(RawKind::Renamed, "/p", "progetti", true),
            ev(RawKind::Renamed, "/p", "archivio/progetti-2026", true),
            ev(RawKind::Created, "/p", "archivio", true),
        ],
        &roots,
    );
    let cands = f.move_candidates("progetti/alfa/Alfa.md");
    assert!(cands.contains(&"archivio/progetti-2026/alfa/Alfa.md".to_string()));
    assert!(!cands.contains(&"progetti/alfa/Alfa.md".to_string()));
}

const MINE: FileIdentity = FileIdentity {
    device: 1,
    inode: 42,
};
const OTHER: FileIdentity = FileIdentity {
    device: 1,
    inode: 7,
};

fn cand(path: &str, id: Option<FileIdentity>, hash: Option<&str>, renamed: bool) -> doc::Candidate {
    doc::Candidate {
        path: path.into(),
        identity: id,
        hash: hash.map(String::from),
        renamed_in_batch: renamed,
    }
}

#[test]
fn follows_the_same_file_by_identity() {
    let got = doc::new_location(
        Some(MINE),
        Some("h"),
        false,
        true,
        &[
            cand("Altra.md", Some(OTHER), None, false),
            cand("Beta.md", Some(MINE), None, false),
        ],
    );
    assert_eq!(got.as_deref(), Some("Beta.md"));
}

#[test]
fn an_atomic_save_to_the_same_path_is_not_a_rename() {
    assert_eq!(
        doc::new_location(
            Some(MINE),
            Some("h"),
            true,
            true,
            &[cand("Alfa~.md", Some(MINE), None, true)]
        ),
        None
    );
}

#[test]
fn content_fallback_only_among_renamed_of_the_same_batch() {
    let copy = cand("Beta.md", Some(OTHER), Some("h"), true);
    assert_eq!(
        doc::new_location(
            Some(MINE),
            Some("h"),
            false,
            true,
            std::slice::from_ref(&copy)
        )
        .as_deref(),
        Some("Beta.md")
    );
    assert_eq!(
        doc::new_location(
            Some(MINE),
            Some("h"),
            false,
            true,
            &[cand("Beta.md", Some(OTHER), Some("h"), false)]
        ),
        None
    );
    assert_eq!(
        doc::new_location(
            Some(MINE),
            Some("h"),
            false,
            false,
            std::slice::from_ref(&copy)
        ),
        None
    );
    let twin = cand(
        "Gamma.md",
        Some(FileIdentity {
            device: 1,
            inode: 9,
        }),
        Some("h"),
        true,
    );
    assert_eq!(
        doc::new_location(Some(MINE), Some("h"), false, true, &[copy, twin]),
        None
    );
    assert_eq!(
        doc::new_location(Some(MINE), Some("h"), false, true, &[]),
        None
    );
}

#[test]
fn an_open_note_follows_a_folder_move() {
    let d = tmp();
    write(d.path(), "progetti/alfa/Alfa.md", "# Alfa\n\ncontenuto");
    let svc = service(d.path());
    let p = project(d.path());
    svc.read(&p, "progetti/alfa/Alfa.md").unwrap();
    std::fs::create_dir_all(d.path().join("archivio")).unwrap();
    std::fs::rename(
        d.path().join("progetti"),
        d.path().join("archivio/progetti-2026"),
    )
    .unwrap();
    let mut changes = Changes::default();
    for rel in ["progetti", "archivio/progetti-2026", "archivio"] {
        changes.paths.insert(rel.into());
        changes.moved_folders.insert(rel.into());
    }
    let moved = svc.apply_changes(&p, &changes);
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].to, "archivio/progetti-2026/alfa/Alfa.md");
}

#[test]
fn a_deleted_note_without_candidates_stays_missing() {
    let d = tmp();
    write(d.path(), "Alfa.md", "# Alfa");
    let svc = service(d.path());
    let p = project(d.path());
    svc.read(&p, "Alfa.md").unwrap();
    std::fs::remove_file(d.path().join("Alfa.md")).unwrap();
    let mut changes = Changes::default();
    changes.paths.insert("Alfa.md".into());
    assert!(svc.apply_changes(&p, &changes).is_empty());
}

#[test]
fn own_save_updates_identity_so_a_later_rename_is_followed() {
    let d = tmp();
    write(d.path(), "Alfa.md", "# Alfa\n");
    let svc = service(d.path());
    let p = project(d.path());
    let c = svc.read(&p, "Alfa.md").unwrap();
    svc.write(&p, "Alfa.md", "# Alfa\nscritto\n", Some(&c.hash), fmt(&c))
        .unwrap();
    std::fs::rename(d.path().join("Alfa.md"), d.path().join("Beta.md")).unwrap();
    let mut changes = Changes::default();
    for rel in ["Alfa.md", "Beta.md"] {
        changes.paths.insert(rel.into());
        changes.renamed.insert(rel.into());
    }
    changes.arrived.insert("Beta.md".into());
    let moved = svc.apply_changes(&p, &changes);
    assert_eq!(moved.first().map(|m| m.to.as_str()), Some("Beta.md"));
}

/* ---------- Real watcher (criterion 5, realMvIsFollowed, externalMoveWithRealFSEvents) ---------- */

type Log = Arc<Mutex<Vec<(Instant, FilesChanged)>>>;

fn watched(d: &Path) -> (Arc<FilesService>, ProjectRef, Log) {
    let svc = FilesService::with_options(isolated_gate(d), ScanOptions::default(), true);
    let got: Log = Arc::new(Mutex::new(vec![]));
    let g = Arc::clone(&got);
    svc.set_on_changed(Arc::new(move |e| {
        g.lock().unwrap().push((Instant::now(), e))
    }));
    let p = project(d);
    svc.scan(&p).unwrap();
    // FSEvents starts asynchronously: a moment before touching the files.
    std::thread::sleep(Duration::from_millis(300));
    (svc, p, got)
}

#[test]
fn watcher_sees_an_external_change_within_300_ms() {
    let d = tmp();
    write(d.path(), "Alfa.md", "# Alfa\n");
    let (_svc, _p, got) = watched(d.path());
    // A round is three writes; it passes if the slowest event is under 300 ms. FSEvents latency is
    // system-wide (fseventsd): when the whole machine is busy (the full `cargo test` next to other
    // work) a round can miss, so up to three rounds, each held to the same 300 ms. A slow pipeline
    // (debounce, coalescing) misses every round and still fails.
    let mut rounds = vec![];
    for round in 0..3 {
        let mut worst = Duration::ZERO;
        for i in 0..3 {
            got.lock().unwrap().clear();
            let t0 = Instant::now();
            std::fs::write(d.path().join("Alfa.md"), format!("# Alfa {round} {i}\n")).unwrap();
            assert!(
                eventually(Duration::from_secs(3), || got
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|(_, e)| e.paths.contains(&"Alfa.md".to_string()))),
                "no event"
            );
            let at = got
                .lock()
                .unwrap()
                .iter()
                .find(|(_, e)| e.paths.contains(&"Alfa.md".to_string()))
                .unwrap()
                .0;
            worst = worst.max(at - t0);
            std::thread::sleep(Duration::from_millis(150));
        }
        eprintln!("watcher: round {round}, slowest {} ms", worst.as_millis());
        rounds.push(worst);
        if worst < Duration::from_millis(300) {
            return;
        }
    }
    panic!("every round had an event over 300 ms: {rounds:?}");
}

#[test]
fn watcher_follows_a_real_mv_of_the_open_note() {
    let d = tmp();
    write(d.path(), "docs/Alfa.md", "# Alfa\n");
    let (svc, p, got) = watched(d.path());
    svc.read(&p, "docs/Alfa.md").unwrap();
    let st = std::process::Command::new("/bin/mv")
        .arg(d.path().join("docs/Alfa.md"))
        .arg(d.path().join("docs/Beta.md"))
        .status()
        .unwrap();
    assert!(st.success());
    assert!(eventually(Duration::from_secs(3), || got
        .lock()
        .unwrap()
        .iter()
        .any(|(_, e)| e.moved.iter().any(
            |m| m.from == "docs/Alfa.md" && m.to == "docs/Beta.md"
        ))));
}

#[test]
fn watcher_follows_an_external_folder_move() {
    let d = tmp();
    write(d.path(), "progetti/alfa/Alfa.md", "# Alfa\n");
    let (svc, p, got) = watched(d.path());
    svc.read(&p, "progetti/alfa/Alfa.md").unwrap();
    std::fs::create_dir_all(d.path().join("archivio")).unwrap();
    std::fs::rename(
        d.path().join("progetti"),
        d.path().join("archivio/progetti-2026"),
    )
    .unwrap();
    assert!(eventually(Duration::from_secs(3), || got
        .lock()
        .unwrap()
        .iter()
        .any(|(_, e)| e
            .moved
            .iter()
            .any(|m| m.to == "archivio/progetti-2026/alfa/Alfa.md"))));
}

#[test]
fn external_atomic_save_to_the_same_path_does_not_move_the_note() {
    let d = tmp();
    write(d.path(), "Alfa.md", "# Alfa\n");
    let (svc, p, got) = watched(d.path());
    svc.read(&p, "Alfa.md").unwrap();
    // As many editors do: they write a temporary file and rename it over the original.
    std::fs::write(d.path().join("Alfa.md.tmp"), "# Alfa 2\n").unwrap();
    std::fs::rename(d.path().join("Alfa.md.tmp"), d.path().join("Alfa.md")).unwrap();
    assert!(eventually(Duration::from_secs(3), || got
        .lock()
        .unwrap()
        .iter()
        .any(|(_, e)| e.paths.contains(&"Alfa.md".to_string()))));
    std::thread::sleep(Duration::from_millis(200));
    assert!(got.lock().unwrap().iter().all(|(_, e)| e.moved.is_empty()));
}
