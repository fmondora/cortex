mod common;

use common::{snapshot, tmp};
use cortex_tauri_lib::error::CortexError;
use cortex_tauri_lib::settings::{
    load, save, settings_path, AppSettings, AppSettingsPatch, Location, Variant,
};

#[test]
fn default_quando_manca() {
    let d = tmp();
    let (s, w) = load(d.path(), true);
    assert_eq!(s, AppSettings::default());
    assert_eq!(w, None);
    assert_eq!(s.theme_id, "system");
    assert_eq!(s.variant, Variant::Auto);
}

#[test]
fn andata_e_ritorno() {
    let d = tmp();
    let mut s = AppSettings::default();
    s.apply(AppSettingsPatch {
        theme_id: Some("sacredspace".into()),
        variant: Some(Variant::Dark),
        sidebar2_collapsed: Some(true),
        last_location: Some(Some(Location {
            kind: "project".into(),
            id: "3F2504E0-4F89-11D3-9A0C-0305E82C3301".into(),
        })),
        ..AppSettingsPatch::default()
    });
    save(d.path(), true, &s).unwrap();
    let text = std::fs::read_to_string(settings_path(d.path())).unwrap();
    // Chiavi ordinate, stile Swift.
    assert_eq!(
        text,
        "{\n  \"chatAutoArchiveDays\" : 4,\n  \"claudeRenderer\" : \"auto\",\n  \"lastLocation\" : {\n    \"id\" : \"3F2504E0-4F89-11D3-9A0C-0305E82C3301\",\n    \"kind\" : \"project\"\n  },\n  \"sidebar2Collapsed\" : true,\n  \"terminalRenderer\" : \"webgl\",\n  \"themeId\" : \"sacredspace\",\n  \"variant\" : \"dark\",\n  \"version\" : 1\n}"
    );
    let (back, w) = load(d.path(), true);
    assert_eq!(w, None);
    assert_eq!(back, s);
    // Nessun file temporaneo rimasto.
    let names: Vec<_> = std::fs::read_dir(d.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names.len(), 1);
}

#[test]
fn patch_parziale_e_null() {
    let mut s = AppSettings {
        last_location: Some(Location {
            kind: "project".into(),
            id: "X".into(),
        }),
        ..AppSettings::default()
    };
    let p: AppSettingsPatch = serde_json::from_str(r#"{"sidebar2Collapsed":true}"#).unwrap();
    s.apply(p);
    assert!(s.sidebar2_collapsed);
    assert!(s.last_location.is_some());
    let p: AppSettingsPatch = serde_json::from_str(r#"{"lastLocation":null}"#).unwrap();
    s.apply(p);
    assert_eq!(s.last_location, None);
}

#[test]
fn rifiuta_in_sola_lettura_senza_scrivere() {
    let d = tmp();
    let before = snapshot(d.path());
    let err = save(d.path(), false, &AppSettings::default()).unwrap_err();
    assert!(matches!(err, CortexError::ReadOnly(_)));
    assert_eq!(
        serde_json::to_value(&err).unwrap()["kind"],
        serde_json::json!("readOnly")
    );
    assert_eq!(snapshot(d.path()), before);
}

#[test]
fn campi_mancanti_prendono_il_default() {
    let d = tmp();
    std::fs::write(
        settings_path(d.path()),
        r#"{"version":1,"themeId":"teamsystem"}"#,
    )
    .unwrap();
    let (s, w) = load(d.path(), false);
    assert_eq!(w, None);
    assert_eq!(s.theme_id, "teamsystem");
    assert_eq!(s.variant, Variant::Auto);
    assert!(!s.sidebar2_collapsed);
}

#[test]
fn corrotto_backup_solo_se_scrivibile() {
    let d = tmp();
    std::fs::write(settings_path(d.path()), "{ rotto").unwrap();
    let before = snapshot(d.path());
    let (s, w) = load(d.path(), false);
    assert_eq!(s, AppSettings::default());
    assert!(w.unwrap().contains("lasciato dov'è"));
    assert_eq!(snapshot(d.path()), before);

    let (_, w) = load(d.path(), true);
    assert!(w.unwrap().contains("spostato in tauri-settings.corrupt-"));
    assert!(!settings_path(d.path()).exists());
}
