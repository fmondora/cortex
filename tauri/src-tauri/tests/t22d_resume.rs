//! T22d (I18): reopen where you left off for every view added after T11. The new optional keys of
//! `tauri-state.json` (`agentsPage`, `treeExpanded`, `collapsedGroups`, `recents` per place;
//! `cortexChat`, `settingsPane` at the top) round-trip; a T11-era file is read and rewritten without
//! loss; a newer build's unknown keys survive a rewrite; wrong values are dropped one by one; the writes
//! stay coalesced. All in /tmp.

mod common;

use cortex_tauri_lib::app_state::{
    self, AgentsPage, AppStateFile, AppStatePatch, CortexChatState, PlaceState, SettingsPaneState,
    StateStore, STATE_FILE,
};
use cortex_tauri_lib::error::CortexError;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const PID: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
const BOT: &str = "6BA7B810-9DAD-11D1-80B4-00C04FD430C8";
const CHAT: &str = "44444444-5555-4666-8777-888888888888";

fn store(data: &Path) -> Arc<StateStore> {
    StateStore::open(common::isolated_gate(data), None, Duration::from_millis(30))
}

fn on_disk(data: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(data.join(STATE_FILE)).unwrap()).unwrap()
}

fn sample(name: &str) -> Value {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../ipc-samples")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn pipeline_page() -> AgentsPage {
    AgentsPage {
        kind: "pipeline".into(),
        id: Some("fonderia-cloudflare".into()),
        run: Some("20261209-090000-a1b2".into()),
        node: Some("plan".into()),
        path: None,
        market: None,
        plugin: None,
    }
}

fn rich_place() -> PlaceState {
    PlaceState {
        pane: Some("agents".into()),
        agents_page: Some(pipeline_page()),
        tree_expanded: Some(vec![
            "smart:note".into(),
            "d:docs".into(),
            "d:docs/impl".into(),
        ]),
        collapsed_groups: Some(vec!["history".into(), "memories".into()]),
        recents: vec!["docs/impl/T22.md".into(), "README.md".into()],
        ..PlaceState::default()
    }
}

fn patch(place: &str, p: PlaceState) -> AppStatePatch {
    AppStatePatch {
        places: BTreeMap::from([(place.to_string(), p)]),
        ..AppStatePatch::default()
    }
}

#[test]
fn every_new_key_round_trips_through_the_file() {
    let dir = common::tmp();
    let data = dir.path();
    let s = store(data);
    s.update(AppStatePatch {
        cortex_chat: Some(CortexChatState {
            open: true,
            chat_id: Some(CHAT.into()),
        }),
        settings_pane: Some(SettingsPaneState {
            open: true,
            section: Some("terminal".into()),
        }),
        ..patch(PID, rich_place())
    })
    .unwrap();
    s.update(patch(
        &format!("bot:{BOT}"),
        PlaceState {
            agents_page: Some(AgentsPage {
                kind: "market".into(),
                id: None,
                run: None,
                node: None,
                path: None,
                market: Some("local".into()),
                plugin: Some("docs".into()),
            }),
            tree_expanded: Some(vec![]),
            ..PlaceState::default()
        },
    ))
    .unwrap();
    s.flush();
    let v = on_disk(data);
    assert_eq!(
        v["projects"][PID]["agentsPage"],
        json!({ "type": "pipeline", "id": "fonderia-cloudflare", "run": "20261209-090000-a1b2", "node": "plan" })
    );
    assert_eq!(
        v["projects"][PID]["treeExpanded"],
        json!(["smart:note", "d:docs", "d:docs/impl"])
    );
    assert_eq!(
        v["projects"][PID]["collapsedGroups"],
        json!(["history", "memories"])
    );
    assert_eq!(
        v["projects"][PID]["recents"],
        json!(["docs/impl/T22.md", "README.md"])
    );
    assert_eq!(v["cortexChat"], json!({ "open": true, "chatID": CHAT }));
    assert_eq!(
        v["settingsPane"],
        json!({ "open": true, "section": "terminal" })
    );
    // An empty tree list is «everything folded», not «the default»: it is written.
    assert_eq!(v["bots"][BOT]["treeExpanded"], json!([]));
    // Read back by a new launch: identical.
    let again = store(data).snapshot();
    assert_eq!(again, s.snapshot());
    assert_eq!(again.projects[PID], rich_place());
    // The strict format and the lenient reader agree.
    let strict: AppStateFile = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(strict, again);
    assert_eq!(
        app_state::parse(&serde_json::to_vec(&v).unwrap()),
        Some(again)
    );
}

#[test]
fn a_t11_era_file_is_read_and_rewritten_without_loss() {
    let dir = common::tmp();
    let data = dir.path();
    // The T11 sample with only the keys T11 wrote (no tabs, no layout, nothing of T22d).
    let mut t11 = sample("app-state.json");
    for k in ["cortexChat", "settingsPane"] {
        t11.as_object_mut().unwrap().remove(k);
    }
    for map in ["projects", "bots"] {
        for p in t11[map].as_object_mut().unwrap().values_mut() {
            let o = p.as_object_mut().unwrap();
            for k in [
                "tabs",
                "knowledgeLayout",
                "agentsPage",
                "treeExpanded",
                "collapsedGroups",
                "recents",
            ] {
                o.remove(k);
            }
        }
    }
    std::fs::write(
        data.join(STATE_FILE),
        serde_json::to_vec_pretty(&t11).unwrap(),
    )
    .unwrap();
    let s = store(data);
    assert!(s.warning().is_none());
    // A change somewhere else (a bot's Agents page): everything T11 wrote is still there, as it was.
    s.update(patch(
        &format!("bot:{BOT}"),
        PlaceState {
            pane: Some("chat".into()),
            sidebar_tab: Some("chat".into()),
            chat_id: Some(CHAT.into()),
            file: Some("SOUL.md".into()),
            agents_page: Some(AgentsPage {
                kind: "map".into(),
                id: None,
                run: None,
                node: None,
                path: None,
                market: None,
                plugin: None,
            }),
            ..PlaceState::default()
        },
    ))
    .unwrap();
    s.flush();
    let v = on_disk(data);
    let mut expected = t11.clone();
    expected["bots"][BOT]["agentsPage"] = json!({ "type": "map" });
    assert_eq!(v, expected);
    // No T22d key appears by itself.
    for k in ["cortexChat", "settingsPane"] {
        assert!(v.get(k).is_none(), "{k}");
    }
}

#[test]
fn a_newer_builds_unknown_keys_survive_a_rewrite() {
    let dir = common::tmp();
    let data = dir.path();
    let file = json!({
        "version": 1,
        "window": null,
        "location": { "kind": "project", "id": PID },
        "projects": { PID: { "pane": "files", "futureView": { "zoom": 2, "pinned": [1, 2] }, "recents": ["a.md"] } },
        "bots": { BOT: { "pane": "chat", "botFuture": true } },
        "workspaces": [{ "name": "one" }],
        "settingsPane": { "open": false, "section": "agents" }
    });
    std::fs::write(data.join(STATE_FILE), serde_json::to_vec(&file).unwrap()).unwrap();
    let s = store(data);
    // The view sends the place back without the key it does not know: Rust keeps it anyway.
    s.update(AppStatePatch {
        location: None,
        cortex_chat: Some(CortexChatState {
            open: false,
            chat_id: None,
        }),
        ..patch(
            PID,
            PlaceState {
                pane: Some("agents".into()),
                recents: vec!["b.md".into(), "a.md".into()],
                ..PlaceState::default()
            },
        )
    })
    .unwrap();
    s.flush();
    let v = on_disk(data);
    assert_eq!(v["workspaces"], json!([{ "name": "one" }]));
    assert_eq!(
        v["projects"][PID]["futureView"],
        json!({ "zoom": 2, "pinned": [1, 2] })
    );
    assert_eq!(v["projects"][PID]["pane"], "agents");
    assert_eq!(v["projects"][PID]["recents"], json!(["b.md", "a.md"]));
    assert_eq!(v["bots"][BOT]["botFuture"], true);
    assert_eq!(
        v["settingsPane"],
        json!({ "open": false, "section": "agents" })
    );
    assert_eq!(v["cortexChat"], json!({ "open": false }));
    // And once more through a new launch.
    let again = store(data).snapshot();
    assert_eq!(again.extra["workspaces"], json!([{ "name": "one" }]));
    assert_eq!(again.projects[PID].extra["futureView"]["zoom"], 2);
    // A place holding only a newer build's key is not «empty»: it stays.
    assert!(!again.bots[BOT].is_empty());
}

#[test]
fn wrong_values_of_the_new_keys_are_dropped_one_by_one() {
    let file = json!({
        "version": 1, "window": null, "location": null, "bots": {},
        "projects": { PID: {
            "agentsPage": { "type": "read" },
            "treeExpanded": ["d:../outside", "d:/etc", "smart:note", 3, "d:docs", "d:docs", "x:docs"],
            "collapsedGroups": ["notes", "Bad Group", "", "mcp"],
            "recents": ["/etc/passwd", "../x.md", "ok.md", 7, "ok.md"],
            "pane": "files"
        } },
        "cortexChat": { "open": true, "chatID": "not-a-uuid" },
        "settingsPane": { "open": true, "section": "../../x" }
    });
    let s = app_state::parse(&serde_json::to_vec(&file).unwrap()).unwrap();
    let p = &s.projects[PID];
    assert_eq!(p.agents_page, None, "«Read with AI» is never restored");
    assert_eq!(
        p.tree_expanded.as_deref(),
        Some(&["smart:note".to_string(), "d:docs".into()][..])
    );
    assert_eq!(
        p.collapsed_groups.as_deref(),
        Some(&["notes".to_string(), "mcp".into()][..])
    );
    assert_eq!(p.recents, vec!["ok.md".to_string()]);
    assert_eq!(
        s.cortex_chat,
        Some(CortexChatState {
            open: true,
            chat_id: None
        })
    );
    assert_eq!(
        s.settings_pane,
        Some(SettingsPaneState {
            open: true,
            section: None
        })
    );
    // A pipeline page without its id goes; a node without its run goes.
    let page = |v: Value| serde_json::from_value::<AgentsPage>(v).unwrap().sanitized();
    assert_eq!(page(json!({ "type": "pipeline", "run": "r1" })), None);
    assert_eq!(
        page(json!({ "type": "pipeline", "id": "p", "node": "n" })),
        Some(AgentsPage {
            kind: "pipeline".into(),
            id: Some("p".into()),
            run: None,
            node: None,
            path: None,
            market: None,
            plugin: None
        })
    );
    assert_eq!(page(json!({ "type": "agent" })), None);
    assert_eq!(
        page(json!({ "type": "map", "id": "dropped" })).unwrap().id,
        None
    );
}

#[test]
fn recents_outside_the_folder_are_refused_by_the_patch() {
    let dir = common::tmp();
    let s = store(dir.path());
    for bad in ["/etc/passwd", "../x.md", "~/x.md"] {
        let r = s.update(patch(
            PID,
            PlaceState {
                recents: vec!["ok.md".into(), bad.into()],
                ..PlaceState::default()
            },
        ));
        assert!(matches!(r, Err(CortexError::InvalidData(_))), "{bad}");
    }
    assert!(s.snapshot().projects.is_empty());
}

#[test]
fn a_burst_of_new_key_changes_still_makes_one_write() {
    let dir = common::tmp();
    let s = StateStore::open(
        common::isolated_gate(dir.path()),
        None,
        Duration::from_millis(300),
    );
    for i in 0..50 {
        s.update(AppStatePatch {
            settings_pane: Some(SettingsPaneState {
                open: i % 2 == 0,
                section: Some(if i % 3 == 0 { "chat" } else { "data" }.into()),
            }),
            ..patch(
                PID,
                PlaceState {
                    recents: vec![format!("n{i}.md")],
                    tree_expanded: Some(vec![format!("d:f{i}")]),
                    ..PlaceState::default()
                },
            )
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(4));
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while s.writes() == 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(s.writes(), 1);
    assert_eq!(
        on_disk(dir.path())["projects"][PID]["recents"],
        json!(["n49.md"])
    );
}

#[test]
fn the_ipc_samples_carry_the_new_keys() {
    let v = sample("app-state.json");
    let s: AppStateFile = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(&s).unwrap(),
        v,
        "the sample round-trips"
    );
    assert!(s.cortex_chat.is_some() && s.settings_pane.is_some());
    let p = &s.projects[PID];
    assert!(p.agents_page.is_some() && p.tree_expanded.is_some() && p.collapsed_groups.is_some());
    assert!(!p.recents.is_empty());
    assert_eq!(app_state::parse(&serde_json::to_vec(&v).unwrap()), Some(s));
    let patch: AppStatePatch = serde_json::from_value(sample("app-state-patch.json")).unwrap();
    assert!(patch.settings_pane.is_some() && patch.cortex_chat.is_some());
}
