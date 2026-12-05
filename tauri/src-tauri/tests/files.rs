//! Criterio 4 di T4: i casi dei test Swift portati (`KnowledgeScannerTests`, `NoteFileServiceTests`,
//! `ConflictGuardTests`, `NoSpuriousWriteTests`, `RenameFollowTests`, `EmptyFolderTests`) sul lato
//! disco: scansione, conflitti, nessuna scrittura spuria, rinomina che segue, cartelle vuote,
//! codifiche/BOM/a capo. Più il criterio 5 (osservatore entro 300 ms) con FSEvents veri. Solo /tmp.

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
fn trova_i_file_ricorsivamente_e_salta_le_cartelle_escluse() {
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
fn errore_se_la_cartella_non_esiste() {
    let e = scanner::scan(
        Path::new("/tmp/cortex-tauri-non-esiste-mai"),
        &HashMap::new(),
        &ScanOptions::default(),
    );
    assert!(matches!(e, Err(CortexError::NotFound(_))));
}

#[test]
fn titolo_tag_e_ripiego_sul_nome() {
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
fn segue_i_link_alle_note_ma_non_le_cartelle_ne_fuori_dal_progetto() {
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
    // Leggere il link che porta fuori non si può.
    assert!(doc::read(r, "fuori.md").is_err());
    assert_eq!(
        doc::read(r, "CLAUDE.md").unwrap().0.text.as_deref(),
        Some("# Agenti")
    );
}

#[test]
fn legge_file_non_utf8() {
    let d = tmp();
    write(d.path(), "vecchia.md", b"# Citt\xe0 \x80\n");
    let res = scanner::scan(d.path(), &HashMap::new(), &ScanOptions::default()).unwrap();
    assert_eq!(res.entries[0].title.as_deref(), Some("Città €"));
    let (c, _) = doc::read(d.path(), "vecchia.md").unwrap();
    assert_eq!(c.encoding, Encoding::Windows1252);
    assert_eq!(c.text.as_deref(), Some("# Città €\n"));
}

#[test]
fn segnala_il_troncamento_oltre_il_massimo_di_note() {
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
fn metadati_solo_dal_prefisso_e_niente_oltre_2_mb() {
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
    // Oltre 2 MB: compare, ma senza leggere i metadati (titolo = nome del file).
    assert_eq!(get("enorme.md").as_deref(), Some("enorme"));
}

#[test]
fn riusa_i_metadati_dei_file_invariati() {
    let d = tmp();
    write(d.path(), "a.md", "# Primo");
    let first = scanner::scan(d.path(), &HashMap::new(), &ScanOptions::default()).unwrap();
    let mut cache: HashMap<_, _> = first
        .entries
        .iter()
        .map(|e| (e.path.clone(), e.clone()))
        .collect();
    // Un titolo diverso in cache, stessa data e dimensione: si riusa senza rileggere.
    cache.get_mut("a.md").unwrap().title = Some("Dalla cache".into());
    let second = scanner::scan(d.path(), &cache, &ScanOptions::default()).unwrap();
    assert_eq!(second.entries[0].title.as_deref(), Some("Dalla cache"));
}

#[test]
fn cartelle_vuote_si_ma_non_nascoste_ne_escluse() {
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
fn una_cartella_creata_resta_dopo_una_nuova_scansione() {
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

/* ---------- Lettura e scrittura (NoteFileServiceTests, NoSpuriousWriteTests) ---------- */

#[test]
fn il_salvataggio_e_atomico_e_mantiene_la_codifica() {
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
    // Il salvataggio atomico sostituisce il file: nuova identità.
    assert_ne!(FileIdentity::of(&d.path().join("w.md")), id);
    // Nessun temporaneo lasciato in giro.
    let left: Vec<_> = std::fs::read_dir(d.path())
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert_eq!(left.len(), 1);
}

#[test]
fn testo_non_rappresentabile_passa_a_utf8() {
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
fn bom_e_a_capo_si_conservano() {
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
fn aprire_salvare_e_chiudere_senza_modifiche_non_tocca_il_file() {
    let d = tmp();
    let f = d.path().join("m.md");
    // A capo misti: il WebView li vede tutti come \n; se il testo non cambia, il file resta com'è.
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
fn modifica_e_annulla_non_scrive() {
    let d = tmp();
    let f = d.path().join("n.md");
    write(d.path(), "n.md", "# N\n");
    let before = mtime(&f);
    let (c, _) = doc::read(d.path(), "n.md").unwrap();
    std::thread::sleep(Duration::from_millis(20));
    // L'utente scrive e poi torna al testo di prima: l'autosalvataggio manda il testo originale.
    let out = doc::write(d.path(), "n.md", "# N\n", Some(&c.hash), fmt(&c)).unwrap();
    assert_eq!(out.status, WriteStatus::Unchanged);
    assert_eq!(mtime(&f), before);
}

#[test]
fn modifica_scrive_una_volta_e_poi_piu_niente() {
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
fn una_modifica_esterna_fra_lettura_e_salvataggio_e_un_conflitto() {
    let d = tmp();
    let f = d.path().join("c.md");
    write(d.path(), "c.md", "# C\n");
    let (c, _) = doc::read(d.path(), "c.md").unwrap();
    write(d.path(), "c.md", "# C da fuori\n");
    let out = doc::write(d.path(), "c.md", "# C mia\n", Some(&c.hash), fmt(&c)).unwrap();
    assert_eq!(out.status, WriteStatus::Conflict);
    // Nulla è stato scritto: c'è ancora la versione esterna.
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "# C da fuori\n");
    assert_eq!(out.hash, Some(doc::hash(b"# C da fuori\n")));
    // «Mantieni la mia versione»: scrittura senza impronta attesa.
    let keep = doc::write(d.path(), "c.md", "# C mia\n", None, fmt(&c)).unwrap();
    assert_eq!(keep.status, WriteStatus::Saved);
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "# C mia\n");
}

#[test]
fn un_touch_non_e_un_conflitto() {
    let d = tmp();
    write(d.path(), "t.md", "# T\n");
    let (c, _) = doc::read(d.path(), "t.md").unwrap();
    std::thread::sleep(Duration::from_millis(20));
    write(d.path(), "t.md", "# T\n"); // stesso contenuto, data nuova
    let out = doc::write(d.path(), "t.md", "# T\ndopo\n", Some(&c.hash), fmt(&c)).unwrap();
    assert_eq!(out.status, WriteStatus::Saved);
}

#[test]
fn un_file_cancellato_non_si_resuscita_in_silenzio() {
    let d = tmp();
    write(d.path(), "sub/x.md", "# X\n");
    let (c, _) = doc::read(d.path(), "sub/x.md").unwrap();
    std::fs::remove_dir_all(d.path().join("sub")).unwrap();
    let out = doc::write(d.path(), "sub/x.md", "# X mia\n", Some(&c.hash), fmt(&c));
    // La cartella non c'è più: il percorso non si risolve, niente scrittura.
    assert!(out.is_err() || out.unwrap().status == WriteStatus::Missing);
    assert!(!d.path().join("sub").exists());
    // «Ricrea il file»: anche la cartella.
    let again = doc::write(d.path(), "sub/x.md", "# X mia\n", None, fmt(&c)).unwrap();
    assert_eq!(again.status, WriteStatus::Saved);
    assert_eq!(
        std::fs::read_to_string(d.path().join("sub/x.md")).unwrap(),
        "# X mia\n"
    );
}

#[test]
fn file_tornato_come_prima_durante_un_conflitto_si_salva() {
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
    write(d.path(), "r.md", "# R\n"); // l'altro editor annulla
    assert_eq!(
        doc::write(d.path(), "r.md", "# R mia\n", Some(&c.hash), fmt(&c))
            .unwrap()
            .status,
        WriteStatus::Saved
    );
}

#[test]
fn in_sola_lettura_non_si_scrive_nulla() {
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
fn solo_le_note_si_modificano_e_non_si_esce_dal_progetto() {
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
fn binari_e_troppo_grandi_non_portano_testo() {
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

/* ---------- Nomi ---------- */

#[test]
fn nuova_nota_con_nome_unico_dal_titolo() {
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
        "Senza titolo.md"
    );
}

#[test]
fn rinomina_mantiene_l_estensione_e_rifiuta_le_collisioni() {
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
    // Solo maiuscole (APFS non le distingue): passa da un nome temporaneo.
    assert_eq!(
        doc::rename(d.path(), "docs/Piano.md", "piano").unwrap(),
        "docs/piano.md"
    );
    assert!(scanner::exists_with_exact_case(d.path(), "docs/piano.md"));
    assert!(!scanner::exists_with_exact_case(d.path(), "docs/Piano.md"));
    // Una cartella.
    assert_eq!(
        doc::rename(d.path(), "docs", "Documenti").unwrap(),
        "Documenti"
    );
}

/* ---------- Rinomina che segue (RenameFollowTests) ---------- */

fn ev(kind: RawKind, root: &str, rel: &str, dir: bool) -> RawEvent {
    RawEvent::new(kind, PathBuf::from(format!("{root}/{rel}")), dir)
}

#[test]
fn rinomina_di_file_e_di_cartella_producono_candidati() {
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
fn segue_lo_stesso_file_per_identita() {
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
fn un_salvataggio_atomico_allo_stesso_percorso_non_e_una_rinomina() {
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
fn ripiego_sul_contenuto_solo_fra_i_rinominati_dello_stesso_gruppo() {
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
fn una_nota_aperta_segue_lo_spostamento_di_una_cartella() {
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
fn una_nota_cancellata_senza_candidati_resta_mancante() {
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
fn il_proprio_salvataggio_aggiorna_l_identita_cosi_una_rinomina_dopo_si_segue() {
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

/* ---------- Osservatore vero (criterio 5, realMvIsFollowed, externalMoveWithRealFSEvents) ---------- */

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
    // FSEvents parte in modo asincrono: un attimo prima di toccare i file.
    std::thread::sleep(Duration::from_millis(300));
    (svc, p, got)
}

#[test]
fn osservatore_vede_una_modifica_esterna_entro_300_ms() {
    let d = tmp();
    write(d.path(), "Alfa.md", "# Alfa\n");
    let (_svc, _p, got) = watched(d.path());
    let mut worst = Duration::ZERO;
    for i in 0..3 {
        got.lock().unwrap().clear();
        let t0 = Instant::now();
        std::fs::write(d.path().join("Alfa.md"), format!("# Alfa {i}\n")).unwrap();
        assert!(
            eventually(Duration::from_secs(3), || got
                .lock()
                .unwrap()
                .iter()
                .any(|(_, e)| e.paths.contains(&"Alfa.md".to_string()))),
            "nessun evento"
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
    eprintln!("osservatore: peggiore {} ms", worst.as_millis());
    assert!(worst < Duration::from_millis(300), "{worst:?}");
}

#[test]
fn osservatore_segue_un_mv_vero_della_nota_aperta() {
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
fn osservatore_segue_lo_spostamento_esterno_di_una_cartella() {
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
fn il_salvataggio_atomico_esterno_allo_stesso_percorso_non_sposta_la_nota() {
    let d = tmp();
    write(d.path(), "Alfa.md", "# Alfa\n");
    let (svc, p, got) = watched(d.path());
    svc.read(&p, "Alfa.md").unwrap();
    // Come fanno molti editor: scrivono un temporaneo e lo rinominano sopra l'originale.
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
