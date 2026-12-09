//! T19a: the Knowledge pane's split layout in `tauri-state.json` (`knowledgeLayout` per area, beside
//! the T16a `tabs`), its lenient reader and bounds, and the read-only snapshots of MCP results and Ask
//! answers (`knowledge-snapshots/`), with Refresh re-running a fake MCP server. All in /tmp; secrets
//! only in the memory store (never the Keychain).

mod common;

use cortex_tauri_lib::app_state::{
    self, AppStatePatch, KnowledgeLayout, LayoutNode, LayoutPane, LayoutTab, PlaceState, SplitDir,
    StateStore, TabItem, TabsState, STATE_FILE,
};
use cortex_tauri_lib::error::CortexError;
use cortex_tauri_lib::knowledge_snapshots::{self as snaps, SnapshotKind};
use cortex_tauri_lib::mcp_registry::scope::FixedAreas;
use cortex_tauri_lib::mcp_registry::secrets::{MemoryStore, SecretStore};
use cortex_tauri_lib::mcp_registry::{self as reg, EntryInput, McpRegistry, Transport};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const PID: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";

fn store(data: &Path) -> Arc<StateStore> {
    StateStore::open(common::isolated_gate(data), None, Duration::from_millis(50))
}

fn note(path: &str) -> LayoutTab {
    LayoutTab {
        kind: "note".into(),
        reference: path.into(),
        pinned: false,
        title: None,
    }
}

fn item(kind: &str, r: &str, title: &str) -> LayoutTab {
    LayoutTab {
        kind: kind.into(),
        reference: r.into(),
        pinned: false,
        title: Some(title.into()),
    }
}

fn split(dir: SplitDir, ratio: u16, a: LayoutNode, b: LayoutNode) -> LayoutNode {
    LayoutNode::Split {
        dir,
        ratio,
        a: Box::new(a),
        b: Box::new(b),
    }
}

fn patch(p: PlaceState) -> AppStatePatch {
    AppStatePatch {
        location: None,
        places: BTreeMap::from([(PID.to_string(), p)]),
        ..AppStatePatch::default()
    }
}

fn two_panes() -> KnowledgeLayout {
    KnowledgeLayout {
        panes: vec![
            LayoutPane {
                tabs: vec![note("a.md")],
                active: 0,
            },
            LayoutPane {
                tabs: vec![
                    note("b.md"),
                    item(
                        "mcpResult",
                        "snapshot:11111111-2222-4333-8444-555555555555",
                        "fake · test result",
                    ),
                ],
                active: 1,
            },
        ],
        split: split(SplitDir::Row, 420, LayoutNode::Pane(0), LayoutNode::Pane(1)),
        active: 1,
    }
}

#[test]
fn t19a_layout_round_trip_beside_tabs() {
    let dir = common::tmp();
    let data = dir.path();
    let s = store(data);
    let layout = two_panes();
    let tabs = TabsState {
        items: vec![TabItem {
            path: "a.md".into(),
            pinned: false,
        }],
        active: 0,
    };
    s.update(patch(PlaceState {
        pane: Some("files".into()),
        file: Some("b.md".into()),
        tabs: Some(tabs.clone()),
        knowledge_layout: Some(layout.clone()),
        ..PlaceState::default()
    }))
    .unwrap();
    s.flush();
    let text = std::fs::read_to_string(data.join(STATE_FILE)).unwrap();
    assert!(text.contains("\"knowledgeLayout\" : {"), "{text}");
    assert!(text.contains("\"ratio\" : 420"), "{text}");
    assert!(text.contains("\"ref\" : \"a.md\""), "{text}");
    // The older key is still there for older builds.
    assert!(text.contains("\"tabs\" : {"), "{text}");
    let back = store(data).snapshot();
    let p = &back.projects[PID];
    assert_eq!(p.knowledge_layout.as_ref(), Some(&layout));
    assert_eq!(p.tabs.as_ref(), Some(&tabs));
    // The lenient reader agrees with the strict one.
    assert_eq!(app_state::parse(text.as_bytes()), Some(back));
}

#[test]
fn t19a_a_state_without_layout_still_reads_tabs() {
    let dir = common::tmp();
    let data = dir.path();
    std::fs::write(
        data.join(STATE_FILE),
        format!(
            r#"{{ "version": 1, "projects": {{ "{PID}": {{ "tabs": {{ "items": [{{ "path": "a.md", "pinned": true }}], "active": 0 }} }} }} }}"#
        ),
    )
    .unwrap();
    let p = store(data).snapshot().projects[PID].clone();
    assert_eq!(p.knowledge_layout, None);
    assert_eq!(p.tabs.unwrap().items[0].path, "a.md");
}

#[test]
fn t19a_lenient_reader_drops_wrong_tabs_and_closes_empty_panes() {
    let dir = common::tmp();
    let data = dir.path();
    std::fs::write(
        data.join(STATE_FILE),
        format!(
            r#"{{ "version": 1, "projects": {{ "{PID}": {{ "knowledgeLayout": {{
              "panes": [
                {{ "tabs": [ {{ "kind": "note", "ref": "../out.md" }}, {{ "kind": "weird", "ref": "x" }}, 7 ], "active": 0 }},
                {{ "tabs": [ {{ "kind": "note", "ref": "b.md" }}, {{ "kind": "note", "ref": "b.md" }}, {{ "kind": "chat", "ref": "chat:X", "title": "A chat" }} ], "active": 2 }},
                {{ "tabs": [ {{ "kind": "note", "ref": "c.md", "pinned": true }} ] }}
              ],
              "split": {{ "dir": "row", "ratio": 5, "a": 0, "b": {{ "dir": "column", "ratio": 2000, "a": 1, "b": 2 }} }},
              "active": 2
            }} }} }} }}"#
        ),
    )
    .unwrap();
    let l = store(data).snapshot().projects[PID]
        .knowledge_layout
        .clone()
        .expect("layout kept");
    // Pane 0 had only wrong tabs: closed, its split collapsed, ratios clamped, panes renumbered.
    assert_eq!(l.panes.len(), 2);
    assert_eq!(
        l.panes[0].tabs,
        vec![note("b.md"), item("chat", "chat:X", "A chat")]
    );
    assert_eq!(l.panes[0].active, 1, "the active tab follows its tab");
    assert!(l.panes[1].tabs[0].pinned);
    assert_eq!(
        l.split,
        split(
            SplitDir::Column,
            app_state::MAX_RATIO,
            LayoutNode::Pane(0),
            LayoutNode::Pane(1)
        )
    );
    assert_eq!(l.active, 1, "the active pane follows its pane");
}

#[test]
fn t19a_at_most_four_panes_in_two_by_two() {
    let pane = |p: &str| LayoutPane {
        tabs: vec![note(p)],
        active: 0,
    };
    let grid = KnowledgeLayout {
        panes: vec![pane("a.md"), pane("b.md"), pane("c.md"), pane("d.md")],
        split: split(
            SplitDir::Row,
            500,
            split(
                SplitDir::Column,
                500,
                LayoutNode::Pane(0),
                LayoutNode::Pane(1),
            ),
            split(
                SplitDir::Column,
                500,
                LayoutNode::Pane(2),
                LayoutNode::Pane(3),
            ),
        ),
        active: 3,
    };
    assert_eq!(grid.clone().sanitized(), Some(grid.clone()));
    // Three side by side: not a 2×2 layout.
    let three = KnowledgeLayout {
        panes: vec![pane("a.md"), pane("b.md"), pane("c.md")],
        split: split(
            SplitDir::Row,
            500,
            LayoutNode::Pane(0),
            split(SplitDir::Row, 500, LayoutNode::Pane(1), LayoutNode::Pane(2)),
        ),
        active: 0,
    };
    assert_eq!(three.sanitized(), None);
    // A repeated or out-of-range leaf is dropped.
    let dup = KnowledgeLayout {
        panes: vec![pane("a.md")],
        split: split(SplitDir::Row, 500, LayoutNode::Pane(0), LayoutNode::Pane(0)),
        active: 0,
    };
    assert_eq!(dup.sanitized().unwrap().split, LayoutNode::Pane(0));
    let out = KnowledgeLayout {
        panes: vec![pane("a.md")],
        split: LayoutNode::Pane(3),
        active: 0,
    };
    assert_eq!(out.sanitized(), None);
}

#[test]
fn t19a_a_change_with_a_note_outside_the_folder_is_refused() {
    let dir = common::tmp();
    let s = store(dir.path());
    let mut l = two_panes();
    l.panes[0].tabs[0].reference = "/etc/passwd".into();
    let err = s
        .update(patch(PlaceState {
            knowledge_layout: Some(l),
            ..PlaceState::default()
        }))
        .unwrap_err();
    assert!(matches!(err, CortexError::InvalidData(_)), "{err:?}");
    assert!(s.snapshot().projects.is_empty());
}

/* ---------- Snapshots: an MCP result refreshed against a fake server ---------- */

#[test]
fn t19a_mcp_result_snapshot_and_refresh_rerun_the_fake_server() {
    let dir = common::tmp();
    let data = dir.path().join("data");
    let area = dir.path().join("area");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&area).unwrap();
    let marks = dir.path().join("starts.log");
    let script = dir.path().join("fake-mcp.py");
    std::fs::write(
        &script,
        format!(
            r#"import json, sys
with open({marks:?}, "a") as f:
    f.write("start\n")
n = sum(1 for _ in open({marks:?}))
for line in sys.stdin:
    m = json.loads(line)
    if m.get("method") == "initialize":
        print(json.dumps({{"jsonrpc": "2.0", "id": m["id"], "result": {{"protocolVersion": "2025-06-18", "capabilities": {{}}, "serverInfo": {{"name": "fake-docs"}}}}}}), flush=True)
    elif m.get("method") == "tools/list":
        tools = [{{"name": "search", "annotations": {{"readOnlyHint": True}}}}] + [{{"name": "tool%d" % i}} for i in range(n)]
        print(json.dumps({{"jsonrpc": "2.0", "id": m["id"], "result": {{"tools": tools}}}}), flush=True)
"#,
            marks = marks.to_string_lossy()
        ),
    )
    .unwrap();
    let gate = common::isolated_gate(&data);
    let secrets = Arc::new(MemoryStore::new());
    let registry = McpRegistry::new(Arc::clone(&gate), secrets as Arc<dyn SecretStore>);
    let areas = FixedAreas {
        roots: vec![(PID.into(), area.clone())],
    };
    let id = registry
        .save_entry(
            EntryInput {
                id: None,
                name: "fake-docs".into(),
                transport: Transport::Stdio,
                command: "/usr/bin/python3".into(),
                args: vec!["-I".into(), script.to_string_lossy().into_owned()],
                url: String::new(),
                env: vec![],
                headers: vec![],
                areas: vec![PID.into()],
            },
            &|a: &str| a.eq_ignore_ascii_case(PID),
        )
        .unwrap()
        .id;
    let take = |snapshot: Option<String>| {
        let probe = reg::probe::test_entry(&registry, &areas, &id, &area).unwrap();
        snaps::save(
            &data,
            snaps::mcp_input(PID, &id, "fake-docs", &probe, snapshot),
        )
        .unwrap()
    };
    let first = take(None);
    assert_eq!(first.kind, SnapshotKind::McpResult);
    assert_eq!(first.source, "fake-docs");
    let m = first.mcp.as_ref().unwrap();
    assert!(m.ok, "{}", m.message);
    assert_eq!(m.tools, vec!["search", "tool0"]);
    assert_eq!(m.read_only_tools, vec!["search"]);
    // Survives a restart: it is a file under knowledge-snapshots/.
    assert!(data
        .join(snaps::SNAPSHOTS_DIR)
        .join(format!("{}.json", first.id))
        .is_file());
    assert_eq!(snaps::read(&data, PID, &first.id).unwrap(), first);
    // Refresh: the server is started again, the same snapshot now holds the new result.
    let again = take(Some(first.id.clone()));
    assert_eq!(again.id, first.id);
    assert_eq!(
        again.mcp.as_ref().unwrap().tools,
        vec!["search", "tool0", "tool1"]
    );
    assert_eq!(std::fs::read_to_string(&marks).unwrap().lines().count(), 2);
    assert_eq!(
        snaps::read(&data, PID, &first.id)
            .unwrap()
            .mcp
            .unwrap()
            .tools
            .len(),
        3
    );
    // One file only (rewritten, not added).
    assert_eq!(
        std::fs::read_dir(data.join(snaps::SNAPSHOTS_DIR))
            .unwrap()
            .count(),
        1
    );
}
