mod common;

use common::{snapshot, tmp};
use cortex_tauri_lib::error::CortexError;
use cortex_tauri_lib::settings::{
    load, save, settings_path, AppSettings, AppSettingsPatch, Location, Variant,
};

#[test]
fn default_when_missing() {
    let d = tmp();
    let (s, w) = load(d.path(), true);
    assert_eq!(s, AppSettings::default());
    assert_eq!(w, None);
    assert_eq!(s.theme_id, "system");
    assert_eq!(s.variant, Variant::Auto);
}

#[test]
fn round_trip() {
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
        "{\n  \"chatAutoArchiveDays\" : 4,\n  \"claudeRenderer\" : \"auto\",\n  \"editorFont\" : \"ui-monospace\",\n  \"editorFontSize\" : 14,\n  \"lastLocation\" : {\n    \"id\" : \"3F2504E0-4F89-11D3-9A0C-0305E82C3301\",\n    \"kind\" : \"project\"\n  },\n  \"notesView\" : \"knowledge\",\n  \"sidebar2Collapsed\" : true,\n  \"terminalRenderer\" : \"webgl\",\n  \"themeId\" : \"sacredspace\",\n  \"variant\" : \"dark\",\n  \"version\" : 1\n}"
    );
    let (back, w) = load(d.path(), true);
    assert_eq!(w, None);
    assert_eq!(back, s);
    // No temporary file left.
    let names: Vec<_> = std::fs::read_dir(d.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names.len(), 1);
}

#[test]
fn partial_patch_and_null() {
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
fn refuses_read_only_without_writing() {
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
fn missing_fields_take_the_default() {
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
fn corrupt_backup_only_if_writable() {
    let d = tmp();
    std::fs::write(settings_path(d.path()), "{ rotto").unwrap();
    let before = snapshot(d.path());
    let (s, w) = load(d.path(), false);
    assert_eq!(s, AppSettings::default());
    assert!(w.unwrap().contains("left where it is"));
    assert_eq!(snapshot(d.path()), before);

    let (_, w) = load(d.path(), true);
    assert!(w.unwrap().contains("moved to tauri-settings.corrupt-"));
    assert!(!settings_path(d.path()).exists());
}

#[test]
fn notes_view_is_optional_and_tolerant() {
    use cortex_tauri_lib::settings::NotesView;
    // Missing (a file written before T16): the knowledge view.
    let s: AppSettings = serde_json::from_str(r#"{"version":1,"themeId":"system"}"#).unwrap();
    assert_eq!(s.notes_view, NotesView::Knowledge);
    let s: AppSettings = serde_json::from_str(r#"{"version":1,"notesView":"folders"}"#).unwrap();
    assert_eq!(s.notes_view, NotesView::Folders);
    // A wrong value is the default, the rest of the file stays.
    let s: AppSettings =
        serde_json::from_str(r#"{"version":1,"notesView":"grid","themeId":"sacredspace"}"#)
            .unwrap();
    assert_eq!(s.notes_view, NotesView::Knowledge);
    assert_eq!(s.theme_id, "sacredspace");
    let s: AppSettings = serde_json::from_str(r#"{"version":1,"notesView":7}"#).unwrap();
    assert_eq!(s.notes_view, NotesView::Knowledge);
    let mut s = AppSettings::default();
    s.apply(serde_json::from_str(r#"{"notesView":"folders"}"#).unwrap());
    assert_eq!(s.notes_view, NotesView::Folders);
}

#[test]
fn editor_font_is_optional_clamped_and_tolerant() {
    // T19b. Missing (a file written before T19b): the defaults, monospaced.
    let s: AppSettings = serde_json::from_str(r#"{"version":1,"themeId":"system"}"#).unwrap();
    assert_eq!(s.editor_font, "ui-monospace");
    assert_eq!(s.editor_font_size, 14);
    let s: AppSettings =
        serde_json::from_str(r#"{"version":1,"editorFont":"Menlo","editorFontSize":17}"#).unwrap();
    assert_eq!((s.editor_font.as_str(), s.editor_font_size), ("Menlo", 17));
    // Wrong values are the defaults or the bounds, the rest of the file stays.
    let s: AppSettings = serde_json::from_str(
        r#"{"version":1,"themeId":"teamsystem","editorFont":42,"editorFontSize":"big"}"#,
    )
    .unwrap();
    assert_eq!(s.theme_id, "teamsystem");
    assert_eq!(
        (s.editor_font.as_str(), s.editor_font_size),
        ("ui-monospace", 14)
    );
    let s: AppSettings =
        serde_json::from_str(r#"{"version":1,"editorFont":"  ","editorFontSize":99}"#).unwrap();
    assert_eq!(
        (s.editor_font.as_str(), s.editor_font_size),
        ("ui-monospace", 24)
    );
    // The patch: only what is sent changes, clamped.
    let mut s = AppSettings::default();
    s.apply(serde_json::from_str(r#"{"editorFont":"SF Mono","editorFontSize":5}"#).unwrap());
    assert_eq!(
        (s.editor_font.as_str(), s.editor_font_size),
        ("SF Mono", 11)
    );
    s.apply(serde_json::from_str(r#"{"editorFontSize":20}"#).unwrap());
    assert_eq!(
        (s.editor_font.as_str(), s.editor_font_size),
        ("SF Mono", 20)
    );
}

#[test]
fn sidebar2_width_is_optional_clamped_and_removable() {
    let d = tmp();
    // A file written before T21c: no key, the default width, and saving does not add the key.
    std::fs::write(
        settings_path(d.path()),
        r#"{"version":1,"themeId":"system"}"#,
    )
    .unwrap();
    let (mut s, w) = load(d.path(), true);
    assert_eq!(w, None);
    assert_eq!(s.sidebar2_width, None);
    save(d.path(), true, &s).unwrap();
    let text = std::fs::read_to_string(settings_path(d.path())).unwrap();
    assert!(!text.contains("sidebar2Width"), "{text}");
    // Dragging the edge: the key appears, clamped to 240–480.
    s.apply(serde_json::from_str(r#"{"sidebar2Width":360}"#).unwrap());
    assert_eq!(s.sidebar2_width, Some(360));
    s.apply(serde_json::from_str(r#"{"sidebar2Width":9000}"#).unwrap());
    assert_eq!(s.sidebar2_width, Some(480));
    s.apply(serde_json::from_str(r#"{"sidebar2Width":10}"#).unwrap());
    assert_eq!(s.sidebar2_width, Some(240));
    save(d.path(), true, &s).unwrap();
    let text = std::fs::read_to_string(settings_path(d.path())).unwrap();
    assert!(text.contains("\"sidebar2Width\" : 240"), "{text}");
    assert_eq!(load(d.path(), true).0.sidebar2_width, Some(240));
    // Double-click resets: `null` removes the key.
    s.apply(serde_json::from_str(r#"{"sidebar2Width":null}"#).unwrap());
    assert_eq!(s.sidebar2_width, None);
    save(d.path(), true, &s).unwrap();
    let text = std::fs::read_to_string(settings_path(d.path())).unwrap();
    assert!(!text.contains("sidebar2Width"), "{text}");
    // A wrong value on disk is the default, not an unreadable file.
    let s: AppSettings =
        serde_json::from_str(r#"{"version":1,"sidebar2Width":"wide","themeId":"x"}"#).unwrap();
    assert_eq!(s.sidebar2_width, None);
    assert_eq!(s.theme_id, "x");
    let s: AppSettings = serde_json::from_str(r#"{"version":1,"sidebar2Width":333.4}"#).unwrap();
    assert_eq!(s.sidebar2_width, Some(333));
}

/// T31b: Settings › Bots «No output limit»: an optional key (absent = 5, not written), a number of
/// minutes (0 = off, at most 1440), anything else read as absent.
#[test]
fn t31b_bot_no_output_minutes_is_optional() {
    use cortex_tauri_lib::settings::{AppSettings, AppSettingsPatch};
    let s = AppSettings::default();
    assert_eq!(s.no_output_minutes(), 5);
    assert!(!serde_json::to_string(&s)
        .unwrap()
        .contains("botNoOutputMinutes"));
    let mut v = serde_json::to_value(&s).unwrap();
    v["botNoOutputMinutes"] = serde_json::json!(0);
    let read: AppSettings = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(read.no_output_minutes(), 0);
    assert!(serde_json::to_string(&read)
        .unwrap()
        .contains("\"botNoOutputMinutes\":0"));
    v["botNoOutputMinutes"] = serde_json::json!("soon");
    let read: AppSettings = serde_json::from_value(v).unwrap();
    assert_eq!(read.no_output_minutes(), 5);
    let mut s = AppSettings::default();
    s.apply(AppSettingsPatch {
        bot_no_output_minutes: Some(99_999),
        ..Default::default()
    });
    assert_eq!(s.no_output_minutes(), 1440);
}
