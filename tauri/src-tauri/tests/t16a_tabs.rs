//! T16a: the Notes pane's tabs in `tauri-state.json` (`tabs` per project). Round trip, the lenient
//! reader (wrong entries dropped one by one, at most 30, the active one follows its tab), paths outside
//! the folder refused in a change, and `file` still read and written beside `tabs`. All in /tmp.

mod common;

use cortex_tauri_lib::app_state::{
    AppStatePatch, PlaceState, StateStore, TabItem, TabsState, MAX_TABS, STATE_FILE,
};
use cortex_tauri_lib::error::CortexError;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

const PID: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";

fn store(data: &Path) -> std::sync::Arc<StateStore> {
    StateStore::open(common::isolated_gate(data), None, Duration::from_millis(50))
}

fn tab(path: &str, pinned: bool) -> TabItem {
    TabItem {
        path: path.into(),
        pinned,
    }
}

fn patch(p: PlaceState) -> AppStatePatch {
    AppStatePatch {
        location: None,
        places: BTreeMap::from([(PID.to_string(), p)]),
        ..AppStatePatch::default()
    }
}

#[test]
fn tabs_round_trip_with_file_beside_them() {
    let dir = common::tmp();
    let data = dir.path();
    let s = store(data);
    let tabs = TabsState {
        items: vec![
            tab("pinned.md", true),
            tab("notes/b.md", false),
            tab("c.md", false),
        ],
        active: 2,
    };
    s.update(patch(PlaceState {
        pane: Some("files".into()),
        file: Some("c.md".into()),
        tabs: Some(tabs.clone()),
        ..PlaceState::default()
    }))
    .unwrap();
    s.flush();
    let text = std::fs::read_to_string(data.join(STATE_FILE)).unwrap();
    assert!(text.contains("\"tabs\" : {"), "{text}");
    assert!(text.contains("\"file\" : \"c.md\""), "{text}");
    // Next start: the same tabs, the same active one, and `file` for older builds.
    let back = store(data).snapshot();
    let p = &back.projects[PID];
    assert_eq!(p.tabs.as_ref(), Some(&tabs));
    assert_eq!(p.file.as_deref(), Some("c.md"));
}

#[test]
fn a_file_without_tabs_still_reads_file() {
    let dir = common::tmp();
    let data = dir.path();
    std::fs::write(
        data.join(STATE_FILE),
        format!(r#"{{ "version": 1, "projects": {{ "{PID}": {{ "pane": "files", "file": "README.md" }} }} }}"#),
    )
    .unwrap();
    let p = store(data).snapshot().projects[PID].clone();
    assert_eq!(p.file.as_deref(), Some("README.md"));
    assert_eq!(p.tabs, None);
}

#[test]
fn wrong_tab_entries_are_dropped_one_by_one() {
    let dir = common::tmp();
    let data = dir.path();
    let text = format!(
        r#"{{ "version": 1, "projects": {{ "{PID}": {{ "tabs": {{ "items": [
          {{ "path": "a.md", "pinned": true }},
          {{ "path": "/etc/passwd", "pinned": false }},
          {{ "path": "../outside.md" }},
          {{ "pinned": true }},
          "not an object",
          {{ "path": 12 }},
          {{ "path": "b.md", "pinned": "yes", "future": 1 }},
          {{ "path": "a.md", "pinned": false }},
          {{ "path": "c.md" }}
        ], "active": 6, "extra": true }} }} }} }}"#
    );
    std::fs::write(data.join(STATE_FILE), text).unwrap();
    let tabs = store(data).snapshot().projects[PID].tabs.clone().unwrap();
    // The duplicate of a.md goes, a wrong `pinned` is false; the active one (b.md) follows its tab.
    assert_eq!(
        tabs.items,
        vec![tab("a.md", true), tab("b.md", false), tab("c.md", false)]
    );
    assert_eq!(tabs.active, 1);
}

#[test]
fn active_out_of_range_or_dropped_falls_back_to_the_first() {
    let dir = common::tmp();
    let data = dir.path();
    let text = format!(
        r#"{{ "version": 1, "projects": {{ "{PID}": {{ "tabs": {{ "items": [ {{ "path": "a.md", "pinned": false }}, {{ "path": "/abs.md", "pinned": false }} ], "active": 1 }} }} }} }}"#
    );
    std::fs::write(data.join(STATE_FILE), text).unwrap();
    let tabs = store(data).snapshot().projects[PID].tabs.clone().unwrap();
    assert_eq!((tabs.items.len(), tabs.active), (1, 0));
    // Nothing valid left: no `tabs` at all (and an empty place is not kept).
    let text = format!(
        r#"{{ "version": 1, "projects": {{ "{PID}": {{ "tabs": {{ "items": [ {{ "path": "../x.md" }} ], "active": 0 }} }} }} }}"#
    );
    std::fs::write(data.join(STATE_FILE), text).unwrap();
    assert!(!store(data).snapshot().projects.contains_key(PID));
}

#[test]
fn at_most_30_tabs() {
    let dir = common::tmp();
    let data = dir.path();
    let items: Vec<String> = (0..45)
        .map(|i| format!(r#"{{ "path": "n{i}.md", "pinned": false }}"#))
        .collect();
    let text = format!(
        r#"{{ "version": 1, "projects": {{ "{PID}": {{ "tabs": {{ "items": [{}], "active": 40 }} }} }} }}"#,
        items.join(",")
    );
    std::fs::write(data.join(STATE_FILE), text).unwrap();
    let tabs = store(data).snapshot().projects[PID].tabs.clone().unwrap();
    assert_eq!(tabs.items.len(), MAX_TABS);
    assert_eq!(tabs.items[29].path, "n29.md");
    assert_eq!(tabs.active, 0, "the active tab was past the limit");
    // A change with too many tabs is trimmed the same way.
    let s = store(data);
    s.update(patch(PlaceState {
        tabs: Some(TabsState {
            items: (0..40).map(|i| tab(&format!("m{i}.md"), false)).collect(),
            active: 3,
        }),
        ..PlaceState::default()
    }))
    .unwrap();
    let t = s.snapshot().projects[PID].tabs.clone().unwrap();
    assert_eq!((t.items.len(), t.active), (MAX_TABS, 3));
}

#[test]
fn a_change_with_a_tab_outside_the_folder_is_refused() {
    let dir = common::tmp();
    let data = dir.path();
    let s = store(data);
    for bad in ["/etc/passwd", "../outside.md", "a/../../b.md", "~/x.md"] {
        let err = s
            .update(patch(PlaceState {
                tabs: Some(TabsState {
                    items: vec![tab("ok.md", false), tab(bad, false)],
                    active: 0,
                }),
                ..PlaceState::default()
            }))
            .unwrap_err();
        assert!(matches!(err, CortexError::InvalidData(_)), "{bad}");
    }
    assert!(s.snapshot().projects.is_empty());
    s.flush();
    assert!(!data.join(STATE_FILE).exists(), "nothing written");
}
