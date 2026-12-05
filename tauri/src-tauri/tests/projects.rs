mod common;

use common::{snapshot, tmp, write_projects_fixture};
use cortex_tauri_lib::projects::{decode, is_uuid, load, projects_path};

fn setup() -> tempfile::TempDir {
    let d = tmp();
    let root = d.path().join("progetti");
    std::fs::create_dir_all(root.join("alfa")).unwrap();
    std::fs::create_dir_all(root.join("beta")).unwrap();
    // gamma manca apposta.
    let data = d.path().join("dati");
    std::fs::create_dir_all(&data).unwrap();
    write_projects_fixture(&data, &root);
    d
}

#[test]
fn legge_il_file_scritto_da_swift() {
    let d = setup();
    let data = d.path().join("dati");
    let res = load(&data, true);
    assert_eq!(res.warning, None);
    assert_eq!(res.projects.len(), 3);
    let a = &res.projects[0];
    assert_eq!(a.id, "3F2504E0-4F89-11D3-9A0C-0305E82C3301");
    assert_eq!(a.name, "alfa");
    assert_eq!(
        a.root_path,
        d.path().join("progetti/alfa").to_string_lossy()
    );
    assert_eq!(a.date_added, "2026-11-02T09:15:00Z");
    // Senza themeID: nessun tema (usa quello dell'app).
    assert_eq!(a.theme_id, None);
    assert!(!a.missing);
    assert_eq!(res.projects[1].theme_id.as_deref(), Some("teamsystem"));
    assert!(!res.projects[1].missing);
    assert!(res.projects[2].missing);
}

#[test]
fn file_assente_elenco_vuoto() {
    let d = tmp();
    let res = load(d.path(), true);
    assert!(res.projects.is_empty());
    assert_eq!(res.warning, None);
}

#[test]
fn ipc_usa_camel_case_themeid() {
    let d = setup();
    let res = load(&d.path().join("dati"), false);
    let v = serde_json::to_value(&res.projects[1]).unwrap();
    assert_eq!(v["themeId"], "teamsystem");
    assert!(v["rootPath"].as_str().unwrap().ends_with("/beta"));
    assert!(v.get("themeID").is_none());
}

#[test]
fn corrotto_scrivibile_va_in_backup() {
    let d = tmp();
    std::fs::write(
        projects_path(d.path()),
        include_str!("fixtures/projects-corrupt.json"),
    )
    .unwrap();
    let res = load(d.path(), true);
    assert!(res.projects.is_empty());
    let w = res.warning.unwrap();
    assert!(
        w.contains("illeggibile, spostato in projects.corrupt-"),
        "{w}"
    );
    assert!(!projects_path(d.path()).exists());
    let backups: Vec<_> = std::fs::read_dir(d.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("projects.corrupt-") && n.ends_with(".json"))
        .collect();
    assert_eq!(backups.len(), 1);
    let kept = std::fs::read_to_string(d.path().join(&backups[0])).unwrap();
    assert_eq!(kept, include_str!("fixtures/projects-corrupt.json"));
}

#[test]
fn corrotto_in_sola_lettura_resta_dov_e() {
    let d = tmp();
    std::fs::write(
        projects_path(d.path()),
        include_str!("fixtures/projects-corrupt.json"),
    )
    .unwrap();
    let before = snapshot(d.path());
    let res = load(d.path(), false);
    assert!(res.projects.is_empty());
    assert!(res.warning.unwrap().contains("lasciato dov'è"));
    assert_eq!(snapshot(d.path()), before);
}

#[test]
fn uuid_e_data_non_validi_sono_illeggibili() {
    let bad_id = br#"{"version":1,"projects":[{"id":"x","name":"a","rootPath":"/tmp","dateAdded":"2026-11-02T09:15:00Z"}]}"#;
    assert!(decode(bad_id).is_err());
    let bad_date = br#"{"version":1,"projects":[{"id":"3F2504E0-4F89-11D3-9A0C-0305E82C3301","name":"a","rootPath":"/tmp","dateAdded":"ieri"}]}"#;
    assert!(decode(bad_date).is_err());
    let fractional = br#"{"version":1,"projects":[{"id":"3F2504E0-4F89-11D3-9A0C-0305E82C3301","name":"a","rootPath":"/tmp","dateAdded":"2026-11-02T09:15:00.123Z"}]}"#;
    assert!(decode(fractional).is_err());
    let no_version = br#"{"projects":[]}"#;
    assert!(decode(no_version).is_err());
    assert!(is_uuid("3f2504e0-4f89-11d3-9a0c-0305e82c3301"));
}

#[test]
fn il_backup_non_sovrascrive_un_backup_dello_stesso_secondo() {
    let d = tmp();
    for i in 0..3 {
        std::fs::write(projects_path(d.path()), format!("rotto {i}")).unwrap();
        let _ = load(d.path(), true);
    }
    let mut kept: Vec<String> = std::fs::read_dir(d.path())
        .unwrap()
        .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
        .collect();
    kept.sort();
    assert_eq!(kept, vec!["rotto 0", "rotto 1", "rotto 2"]);
}
