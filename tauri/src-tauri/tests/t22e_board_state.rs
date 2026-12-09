//! T22e (I20): the pipeline board's zoom and «Agents · States» toggle are remembered per pipeline in
//! `tauri-state.json` (new optional key `pipelineViews` per place). Round trip, a file without the key
//! (T22d era) read and rewritten unchanged, wrong values dropped or clamped one by one. All in /tmp.

mod common;

use cortex_tauri_lib::app_state::{
    self, AppStatePatch, PipelineViewState, PlaceState, StateStore, STATE_FILE,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const PID: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";

fn store(data: &Path) -> Arc<StateStore> {
    StateStore::open(common::isolated_gate(data), None, Duration::from_millis(30))
}

fn on_disk(data: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(data.join(STATE_FILE)).unwrap()).unwrap()
}

fn view(zoom: Option<u16>, mode: Option<&str>) -> PipelineViewState {
    PipelineViewState {
        zoom,
        mode: mode.map(String::from),
    }
}

#[test]
fn pipeline_views_round_trip_through_the_file() {
    let dir = common::tmp();
    let s = store(dir.path());
    let place = PlaceState {
        pane: Some("agents".into()),
        pipeline_views: BTreeMap::from([
            (
                "fonderia-cloudflare".into(),
                view(Some(200), Some("states")),
            ),
            ("consegna".into(), view(Some(75), None)),
        ]),
        ..PlaceState::default()
    };
    s.update(AppStatePatch {
        places: BTreeMap::from([(PID.to_string(), place.clone())]),
        ..AppStatePatch::default()
    })
    .unwrap();
    s.flush();
    let v = on_disk(dir.path());
    assert_eq!(
        v["projects"][PID]["pipelineViews"],
        json!({ "consegna": { "zoom": 75 }, "fonderia-cloudflare": { "mode": "states", "zoom": 200 } })
    );
    let again = store(dir.path()).snapshot();
    assert_eq!(again.projects[PID], place);
    assert_eq!(
        app_state::parse(&serde_json::to_vec(&v).unwrap()),
        Some(again)
    );
}

#[test]
fn a_file_without_pipeline_views_reads_and_rewrites_unchanged() {
    let dir = common::tmp();
    let file = json!({
        "version": 1,
        "window": null,
        "location": { "kind": "project", "id": PID },
        "projects": { PID: { "pane": "agents", "agentsPage": { "type": "pipeline", "id": "fonderia-cloudflare" } } },
        "bots": {}
    });
    std::fs::write(
        dir.path().join(STATE_FILE),
        serde_json::to_vec(&file).unwrap(),
    )
    .unwrap();
    let s = store(dir.path());
    assert!(s.snapshot().projects[PID].pipeline_views.is_empty());
    let text = serde_json::to_string(&s.snapshot()).unwrap();
    assert!(
        !text.contains("pipelineViews"),
        "no empty key written: {text}"
    );
}

#[test]
fn wrong_pipeline_views_are_dropped_or_clamped() {
    let raw = json!({
        "version": 1,
        "window": null,
        "location": null,
        "projects": { PID: { "pipelineViews": {
            "big": { "zoom": 9000 },
            "small": { "zoom": 3, "mode": "states" },
            "odd-mode": { "mode": "graph" },
            "Bad Id!": { "zoom": 100 },
            "text": { "zoom": "200", "mode": "agents" }
        } } },
        "bots": {}
    });
    let s = app_state::parse(&serde_json::to_vec(&raw).unwrap()).unwrap();
    let pv = &s.projects[PID].pipeline_views;
    assert_eq!(pv["big"], view(Some(400), None));
    assert_eq!(pv["small"], view(Some(25), Some("states")));
    assert_eq!(pv["text"], view(None, Some("agents")));
    assert!(!pv.contains_key("odd-mode"), "nothing left to keep");
    assert!(!pv.contains_key("Bad Id!"));
    // The same through the patch.
    let dir = common::tmp();
    let st = store(dir.path());
    st.update(AppStatePatch {
        places: BTreeMap::from([(
            PID.to_string(),
            PlaceState {
                pipeline_views: BTreeMap::from([("x".into(), view(Some(1), Some("nope")))]),
                ..PlaceState::default()
            },
        )]),
        ..AppStatePatch::default()
    })
    .unwrap();
    assert_eq!(
        st.snapshot().projects[PID].pipeline_views["x"],
        view(Some(25), None)
    );
}

#[test]
fn the_ipc_sample_carries_pipeline_views() {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ipc-samples/app-state.json");
    let v: Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    let s: app_state::AppStateFile = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(serde_json::to_value(&s).unwrap(), v);
    assert!(s.projects[PID]
        .pipeline_views
        .contains_key("fonderia-cloudflare"));
}
