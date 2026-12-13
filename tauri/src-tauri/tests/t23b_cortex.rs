//! T23b: talking to Cortex. Every tool against a /tmp fixture with a fake host backed by the real
//! `PinStore` and `files::doc::create_note`: the scope (enabled, `cortexOff`, missing folder, unknown
//! area), name resolution with 0 / 1 / many matches (accents and case), the undo of each action (a
//! create refused after an edit), the `actions.jsonl` lines, confirm and cancel, read-only refusals.
//! Then the Cortex turn through the chat store with the fake Claude (`cortex` scenario, which talks to
//! the turn's server through the app's relay): its argv (only the `cortex` server, no built-in tools),
//! the handler's tool list, the chat agent's session untouched, the English system prompt with the
//! language rule (the Italian scenario answers only when it is there).
//!
//! All under /tmp; no real `claude`, no keychain.
#![cfg(unix)]

mod common;

use common::*;
use cortex_tauri_lib::areas_file::{self, AREAS_FILE};
use cortex_tauri_lib::bots::mcp::{HostProject, McpHandler};
use cortex_tauri_lib::chat::model::Role;
use cortex_tauri_lib::chat::store::{ChatStore, CreateChatOpts, ProjectRef};
use cortex_tauri_lib::cortex_agent::{
    self as ca, ActionLine, ActionView, AreaFile, BotRef, Choice, Cortex, CortexHost, CortexOpen,
    Origin, PipelineRef, Resolved, TurnInfo, UiContext,
};
use cortex_tauri_lib::error::{CortexError, CortexResult};
use cortex_tauri_lib::files::doc;
use cortex_tauri_lib::lock::EditLock;
use cortex_tauri_lib::pins::PinStore;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WATER: &str = "AAAAAAAA-0000-4000-8000-0000000000A1";
const BETA: &str = "BBBBBBBB-0000-4000-8000-0000000000B2";
const OFF: &str = "CCCCCCCC-0000-4000-8000-0000000000C3";
const GONE: &str = "DDDDDDDD-0000-4000-8000-0000000000D4";
const BOT: &str = "E0E0E0E0-0000-4000-8000-0000000000E5";
const CHAT: &str = "F0F0F0F0-0000-4000-8000-0000000000F6";
const T: Duration = Duration::from_secs(30);

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn relay() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_cortex-tauri"))
}

/* ---------- The fake host: the real pin store, the real note writer ---------- */

struct Fake {
    data: PathBuf,
    trash: PathBuf,
    areas: Vec<HostProject>,
    pins: Arc<PinStore>,
    writable: AtomicBool,
    opened: Mutex<Vec<CortexOpen>>,
    emitted: Mutex<Vec<ActionView>>,
    hits: Mutex<Vec<Choice>>,
    ui: Mutex<UiContext>,
}

/// The area's files (no hidden ones), with the note's `# ` title.
fn walk(root: &Path, rel: &str, out: &mut Vec<AreaFile>) {
    let Ok(rd) = std::fs::read_dir(root.join(rel)) else {
        return;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        if e.path().is_dir() {
            walk(root, &path, out);
        } else {
            let title = name.ends_with(".md").then(|| {
                std::fs::read_to_string(e.path())
                    .unwrap_or_default()
                    .lines()
                    .find_map(|l| l.strip_prefix("# ").map(str::to_string))
            });
            out.push(AreaFile {
                path,
                title: title.flatten(),
            });
        }
    }
}

impl CortexHost for Fake {
    fn data_dir(&self) -> PathBuf {
        self.data.clone()
    }
    fn areas(&self) -> Vec<HostProject> {
        self.areas.clone()
    }
    fn cortex_off(&self) -> Vec<String> {
        self.pins.cortex_off()
    }
    fn writable(&self) -> bool {
        self.writable.load(Ordering::SeqCst)
    }
    fn files(&self, area: &ProjectRef) -> Vec<AreaFile> {
        let mut out = vec![];
        walk(Path::new(&area.root_path), "", &mut out);
        out.sort_by(|a, b| a.path.cmp(&b.path));
        out
    }
    fn title_hits(&self, _area_id: &str, _query: &str) -> Vec<Choice> {
        self.hits.lock().unwrap().clone()
    }
    fn pins(&self, area_id: &str) -> Vec<String> {
        self.pins.get(area_id).paths
    }
    fn pin(&self, area: &ProjectRef, path: &str, index: Option<usize>) -> CortexResult<()> {
        self.pins.pin(area, path, index).map(|_| ())
    }
    fn unpin(&self, area_id: &str, path: &str) -> CortexResult<()> {
        self.pins.unpin(area_id, path).map(|_| ())
    }
    fn create_note(
        &self,
        area: &ProjectRef,
        dir: &str,
        title: &str,
        body: &str,
    ) -> CortexResult<String> {
        doc::create_note(Path::new(&area.root_path), dir, title, body)
    }
    fn open(&self, ev: &CortexOpen) {
        self.opened.lock().unwrap().push(ev.clone());
    }
    fn action(&self, v: &ActionView) {
        self.emitted.lock().unwrap().push(v.clone());
    }
    fn bots(&self) -> Vec<BotRef> {
        vec![
            BotRef {
                id: BOT.into(),
                name: "Scout".into(),
                enabled_projects: vec![WATER.into()],
            },
            BotRef {
                id: "E1E1E1E1-0000-4000-8000-0000000000E6".into(),
                name: "Reviewer".into(),
                enabled_projects: vec![WATER.into(), BETA.into()],
            },
        ]
    }
    fn pipelines(&self, _area: &ProjectRef) -> Vec<PipelineRef> {
        vec![
            PipelineRef {
                id: "weekly-report".into(),
                name: "Weekly report".into(),
            },
            PipelineRef {
                id: "weekly-review".into(),
                name: "Weekly report".into(),
            },
        ]
    }
    fn project_status(&self, project_id: &str) -> CortexResult<Value> {
        Ok(json!({ "id": project_id, "chats": [] }))
    }
    fn trash_dir(&self) -> Option<PathBuf> {
        Some(self.trash.clone())
    }
    fn ui_context(&self) -> UiContext {
        self.ui.lock().unwrap().clone()
    }
}

struct Env {
    _dir: tempfile::TempDir,
    root: PathBuf,
    water: PathBuf,
    host: Arc<Fake>,
    cortex: Arc<Cortex>,
}

fn env() -> Env {
    let dir = tmp();
    let root = dir.path().to_path_buf();
    let data = root.join("data");
    let water = root.join("water");
    let beta = root.join("beta");
    let off = root.join("off");
    std::fs::create_dir_all(&data).unwrap();
    write(&water, "kpi-acqua.md", "# KPI acqua\n\nWater.\n");
    write(&water, "Perché così.md", "# Why so\n");
    write(&water, "a/budget.md", "# Budget A\n");
    write(&water, "b/budget.md", "# Budget B\n");
    write(&water, "notes/plan.md", "# Quarterly Plan\n");
    write(&water, "report.pdf", "%PDF fake");
    write(&water, ".hidden.md", "# Hidden\n");
    write(&beta, "kpi-acqua.md", "# KPI acqua of beta\n");
    write(&off, "kpi-acqua.md", "# Off\n");
    let area = |id: &str, name: &str, p: &Path, missing: bool| HostProject {
        id: id.into(),
        name: name.into(),
        root_path: p.to_string_lossy().into_owned(),
        missing,
    };
    let pins = PinStore::open(isolated_gate(&data), Duration::ZERO);
    pins.set_cortex_allowed(OFF, false).unwrap();
    let host = Arc::new(Fake {
        data: data.clone(),
        trash: root.join("Trash"),
        areas: vec![
            area(WATER, "Water", &water, false),
            area(BETA, "Beta", &beta, false),
            area(OFF, "Closed", &off, false),
            area(GONE, "Gone", &root.join("gone"), true),
        ],
        pins,
        writable: AtomicBool::new(true),
        opened: Mutex::default(),
        emitted: Mutex::default(),
        hits: Mutex::default(),
        ui: Mutex::default(),
    });
    let cortex = Cortex::new(host.clone() as Arc<dyn CortexHost>);
    Env {
        _dir: dir,
        root,
        water,
        host,
        cortex,
    }
}

fn turn(origin: Origin) -> TurnInfo {
    TurnInfo {
        chat_id: CHAT.into(),
        origin,
        ui: UiContext::default(),
    }
}

fn in_water() -> TurnInfo {
    turn(Origin::Area {
        area_id: WATER.into(),
        edit: false,
    })
}

fn ok(r: Result<String, String>) -> Value {
    let s = r.expect("the tool answered with an error");
    serde_json::from_str(&s).unwrap_or(Value::String(s))
}

impl Env {
    fn pins(&self, id: &str) -> Vec<String> {
        self.host.pins.get(id).paths
    }
    fn lines(&self) -> Vec<Value> {
        std::fs::read_to_string(self.cortex.log.path())
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }
}

/* ---------- Scope ---------- */

#[test]
fn scope_enabled_off_missing_and_unknown_areas() {
    let e = env();
    let t = in_water();
    // Enabled: the chat's area.
    let v = ok(e.cortex.call(&t, ca::PIN, &json!({ "note": "kpi-acqua" })));
    assert_eq!(v["done"], "Pinned kpi-acqua in Water.");
    assert_eq!(e.pins(WATER), ["kpi-acqua.md"]);
    // Another enabled area by name.
    ok(e.cortex.call(
        &t,
        ca::PIN,
        &json!({ "projectID": "beta", "note": "kpi-acqua" }),
    ));
    assert_eq!(e.pins(BETA), ["kpi-acqua.md"]);
    // «Cortex may act here» off: refused with the reason, nothing pinned.
    let r = e.cortex.call(
        &t,
        ca::PIN,
        &json!({ "projectID": OFF, "note": "kpi-acqua" }),
    );
    assert!(
        r.as_ref()
            .unwrap_err()
            .contains("“Cortex may act here” is off"),
        "{r:?}"
    );
    assert!(e.pins(OFF).is_empty());
    // Missing folder.
    let r = e
        .cortex
        .call(&t, ca::OPEN, &json!({ "target": "area", "name": "Gone" }));
    assert!(r.unwrap_err().contains("folder of “Gone” is missing"));
    // Unknown area.
    let r = e.cortex.call(
        &t,
        ca::PIN,
        &json!({ "projectID": "Nowhere", "note": "kpi-acqua" }),
    );
    assert_eq!(r.unwrap_err(), "Unknown area: Nowhere.");
    // The list says which areas are enabled.
    let list: Value =
        serde_json::from_str(&e.cortex.call(&t, ca::LIST, &json!({})).unwrap()).unwrap();
    let enabled: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["enabled"] == true)
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert_eq!(enabled, ["Water", "Beta"]);
    let names: Vec<String> = e
        .cortex
        .enabled_areas()
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(names, ["Water", "Beta"]);
    // The status of an area off is refused: its chats and Sessions stay its own.
    let r = e
        .cortex
        .call(&t, ca::STATUS, &json!({ "projectID": OFF }))
        .unwrap_err();
    assert!(r.contains("“Cortex may act here” is off"), "{r}");
    let s: Value = serde_json::from_str(
        &e.cortex
            .call(&t, ca::STATUS, &json!({ "projectID": "water" }))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(s["enabled"], true);
}

#[test]
fn area_in_context_chat_bot_and_cortex_chat() {
    let e = env();
    // A bot with one enabled area: that one.
    let t = turn(Origin::Bot { bot_id: BOT.into() });
    assert_eq!(e.cortex.context_area(&t).as_deref(), Some(WATER));
    ok(e.cortex.call(&t, ca::PIN, &json!({ "note": "kpi-acqua" })));
    assert_eq!(e.pins(WATER), ["kpi-acqua.md"]);
    // A bot with two: Cortex asks which.
    let t = turn(Origin::Bot {
        bot_id: "E1E1E1E1-0000-4000-8000-0000000000E6".into(),
    });
    let r = e.cortex.call(&t, ca::PIN, &json!({ "note": "kpi-acqua" }));
    assert!(r.unwrap_err().starts_with("Which area?"));
    // The Cortex chat: the area the user has open, else ask.
    let mut t = turn(Origin::Home);
    assert!(e
        .cortex
        .call(&t, ca::UNPIN, &json!({ "note": "kpi-acqua" }))
        .unwrap_err()
        .starts_with("Which area?"));
    t.ui.area_id = Some(BETA.to_lowercase());
    ok(e.cortex.call(&t, ca::PIN, &json!({ "note": "kpi-acqua" })));
    assert_eq!(e.pins(BETA), ["kpi-acqua.md"]);
}

/* ---------- Name resolution ---------- */

fn files(paths: &[(&str, Option<&str>)]) -> Vec<AreaFile> {
    paths
        .iter()
        .map(|(p, t)| AreaFile {
            path: p.to_string(),
            title: t.map(String::from),
        })
        .collect()
}

#[test]
fn resolution_zero_one_many_with_accents_and_case() {
    let fs = files(&[
        ("kpi-acqua.md", Some("KPI acqua")),
        ("Perché così.md", None),
        ("a/budget.md", Some("Budget A")),
        ("b/budget.md", Some("Budget B")),
        ("notes/plan.md", Some("Quarterly Plan")),
    ]);
    let one = |q: &str| match ca::resolve_note(&fs, &[], q) {
        Resolved::One(c) => c.path,
        other => panic!("{q}: {other:?}"),
    };
    // Exact path, with or without the extension.
    assert_eq!(one("notes/plan.md"), "notes/plan.md");
    assert_eq!(one("notes/plan"), "notes/plan.md");
    // File name without extension, case- and accent-insensitive.
    assert_eq!(one("KPI-ACQUA"), "kpi-acqua.md");
    assert_eq!(one("perche cosi"), "Perché così.md");
    assert_eq!(one("PERCHÉ COSÌ"), "Perché così.md");
    // Title.
    assert_eq!(one("quarterly plan"), "notes/plan.md");
    assert_eq!(one("budget a"), "a/budget.md");
    // Many: both, acting on nothing.
    match ca::resolve_note(&fs, &[], "Budget") {
        Resolved::Many(cs) => assert_eq!(
            cs.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(),
            ["a/budget.md", "b/budget.md"]
        ),
        other => panic!("{other:?}"),
    }
    // None.
    assert!(matches!(
        ca::resolve_note(&fs, &[], "kpi-terra"),
        Resolved::None
    ));
    // Then the index's title hits.
    let hits = vec![Choice {
        path: "notes/plan.md".into(),
        title: "Plan for the quarter".into(),
    }];
    assert!(
        matches!(ca::resolve_note(&fs, &hits, "plan for the quarter"), Resolved::One(c) if c.path == "notes/plan.md")
    );
    // At most 8 choices.
    let many: Vec<AreaFile> = (0..12)
        .map(|i| AreaFile {
            path: format!("d{i}/same.md"),
            title: None,
        })
        .collect();
    assert!(
        matches!(ca::resolve_note(&many, &[], "same"), Resolved::Many(cs) if cs.len() == ca::MAX_CHOICES)
    );
}

#[test]
fn an_ambiguous_or_unknown_name_acts_on_nothing() {
    let e = env();
    let t = in_water();
    let v = ok(e.cortex.call(&t, ca::PIN, &json!({ "note": "budget" })));
    let paths: Vec<&str> = v["ambiguous"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["a/budget.md", "b/budget.md"]);
    assert!(v["message"].as_str().unwrap().contains("nothing was done"));
    let r = e
        .cortex
        .call(&t, ca::PIN, &json!({ "note": "kpi-terra" }))
        .unwrap();
    assert_eq!(r, "No note matches “kpi-terra” in Water.");
    // Pipelines and bots follow the same rule.
    let v = ok(e.cortex.call(
        &t,
        ca::OPEN,
        &json!({ "target": "pipeline", "name": "weekly report" }),
    ));
    assert_eq!(v["ambiguous"].as_array().unwrap().len(), 2);
    assert_eq!(
        e.cortex
            .call(&t, ca::OPEN, &json!({ "target": "bot", "name": "Nobody" }))
            .unwrap(),
        "No bot is called “Nobody”."
    );
    // Nothing pinned, nothing opened, nothing logged.
    assert!(e.pins(WATER).is_empty());
    assert!(e.host.opened.lock().unwrap().is_empty());
    assert!(e.lines().is_empty());
    assert!(e.host.emitted.lock().unwrap().is_empty());
}

/* ---------- Actions, undo and the log ---------- */

#[test]
fn pin_and_unpin_undo_restores_the_old_position() {
    let e = env();
    let t = in_water();
    let area = ProjectRef {
        id: WATER.into(),
        root_path: e.water.to_string_lossy().into_owned(),
    };
    for p in ["notes/plan.md", "kpi-acqua.md", "a/budget.md"] {
        e.host.pins.pin(&area, p, None).unwrap();
    }
    // Pinned already: nothing changed, nothing logged.
    let v = ok(e.cortex.call(&t, ca::PIN, &json!({ "note": "kpi-acqua" })));
    assert_eq!(v["changed"], false);
    assert!(e.lines().is_empty());
    let v = ok(e
        .cortex
        .call(&t, ca::UNPIN, &json!({ "note": "KPI acqua" })));
    assert_eq!(v["done"], "Unpinned kpi-acqua in Water.");
    assert_eq!(e.pins(WATER), ["notes/plan.md", "a/budget.md"]);
    let id = v["actionId"].as_str().unwrap();
    let u = e.cortex.undo(id).unwrap();
    assert_eq!(u.state, "undone");
    assert_eq!(
        e.pins(WATER),
        ["notes/plan.md", "kpi-acqua.md", "a/budget.md"]
    );
    // Twice: refused.
    assert!(matches!(e.cortex.undo(id), Err(CortexError::Conflict(_))));
    // A pin's undo unpins.
    let v = ok(e
        .cortex
        .call(&t, ca::PIN, &json!({ "note": "perche cosi" })));
    assert_eq!(e.pins(WATER).last().unwrap(), "Perché così.md");
    e.cortex.undo(v["actionId"].as_str().unwrap()).unwrap();
    assert_eq!(
        e.pins(WATER),
        ["notes/plan.md", "kpi-acqua.md", "a/budget.md"]
    );
    // On disk, the pins are T23a's: `tauri-areas.json` `pinned`.
    let file = areas_file::parse(&std::fs::read(e.host.data.join(AREAS_FILE)).unwrap()).unwrap();
    assert_eq!(
        file.pinned[WATER],
        ["notes/plan.md", "kpi-acqua.md", "a/budget.md"]
    );
}

#[test]
fn open_emits_cortex_open_and_its_undo_is_logged() {
    let e = env();
    let t = in_water();
    let v = ok(e.cortex.call(
        &t,
        ca::OPEN,
        &json!({ "target": "note", "name": "quarterly plan" }),
    ));
    assert_eq!(v["done"], "Opened plan in Water.");
    let v2 = ok(e.cortex.call(
        &t,
        ca::OPEN,
        &json!({ "target": "pane", "name": "knowledge" }),
    ));
    let v3 = ok(e.cortex.call(
        &t,
        ca::OPEN,
        &json!({ "target": "pipeline", "name": "weekly-report" }),
    ));
    let v4 = ok(e
        .cortex
        .call(&t, ca::OPEN, &json!({ "target": "bot", "name": "scout" })));
    let v5 = ok(e
        .cortex
        .call(&t, ca::OPEN, &json!({ "target": "area", "name": "BETA" })));
    let opened = e.host.opened.lock().unwrap().clone();
    assert_eq!(opened.len(), 5);
    assert_eq!(
        (opened[0].target.as_str(), opened[0].path.as_deref()),
        ("note", Some("notes/plan.md"))
    );
    assert_eq!(opened[1].pane.as_deref(), Some("files"));
    assert_eq!(opened[2].pipeline_id.as_deref(), Some("weekly-report"));
    assert_eq!(opened[3].bot_id.as_deref(), Some(BOT));
    assert_eq!(opened[4].project_id.as_deref(), Some(BETA));
    for (o, v) in opened.iter().zip([&v, &v2, &v3, &v4, &v5]) {
        assert_eq!(o.action_id, v["actionId"].as_str().unwrap());
    }
    // An unknown pane lists the panes the UI has.
    let r = e
        .cortex
        .call(
            &t,
            ca::OPEN,
            &json!({ "target": "pane", "name": "Kitchen" }),
        )
        .unwrap_err();
    assert_eq!(
        r,
        "No pane is called “Kitchen”. The panes: Chat, Terminal, Knowledge, Agents."
    );
    // Undo: the UI goes back; Rust logs it.
    let u = e.cortex.undo(v["actionId"].as_str().unwrap()).unwrap();
    assert_eq!(u.state, "undone");
    assert!(e.lines().last().unwrap()["undoneAt"].is_string());
}

#[test]
fn create_runs_from_an_edit_chat_and_undo_moves_it_to_the_trash() {
    let e = env();
    let t = turn(Origin::Area {
        area_id: WATER.into(),
        edit: true,
    });
    let v = ok(e.cortex.call(
        &t,
        ca::CREATE,
        &json!({ "title": "Weekly plan", "template": "airy note", "folder": "notes" }),
    ));
    assert_eq!(v["done"], "Created Weekly plan in Water.");
    assert_eq!(v["path"], "notes/Weekly plan.md");
    let file = e.water.join("notes/Weekly plan.md");
    let body = std::fs::read_to_string(&file).unwrap();
    // The template's body (one source with the UI), its first heading the title.
    let today = ca::today_label(chrono::Local::now().date_naive());
    assert_eq!(body, format!("# Weekly plan\n\nOne line to say what it is about, then the rest.\n\n## Notes\n\n- \n\n> Water · {today}\n"));
    let u = e.cortex.undo(v["actionId"].as_str().unwrap()).unwrap();
    assert_eq!(u.state, "undone");
    assert!(!file.exists());
    assert_eq!(
        std::fs::read_to_string(e.root.join("Trash/Weekly plan.md")).unwrap(),
        body
    );
}

#[test]
fn create_refuses_hidden_folders_and_instruction_files() {
    let e = env();
    // A symlink inside the area that leads to a hidden folder.
    std::fs::create_dir_all(e.water.join(".claude/commands")).unwrap();
    std::os::unix::fs::symlink(e.water.join(".claude"), e.water.join("tools")).unwrap();
    let before = walk_all(&e.water);
    for origin in [
        turn(Origin::Area {
            area_id: WATER.into(),
            edit: true,
        }),
        in_water(),
    ] {
        for (args, says) in [
            (
                json!({ "title": "deploy", "folder": ".claude/commands" }),
                "“.claude” is a hidden folder",
            ),
            (
                json!({ "title": "x", "folder": "a/.hidden/b" }),
                "“.hidden” is a hidden folder",
            ),
            (
                json!({ "title": "x", "folder": "./.git" }),
                "“.git” is a hidden folder",
            ),
            (
                json!({ "title": "x", "folder": "tools/commands" }),
                "leads to the hidden folder “.claude”",
            ),
            (
                json!({ "title": "x", "folder": "tools/commands/new" }),
                "leads to the hidden folder “.claude”",
            ),
            (
                json!({ "title": "CLAUDE" }),
                "“CLAUDE.md” would become instructions",
            ),
            (
                json!({ "title": "claude.md" }),
                "“CLAUDE.md” would become instructions",
            ),
            (
                json!({ "title": "CLAUDE.local" }),
                "“CLAUDE.local.md” would become instructions",
            ),
            (
                json!({ "title": " Agents " }),
                "“AGENTS.md” would become instructions",
            ),
            (
                json!({ "title": "AGENT\u{17F}" }),
                "“AGENTS.md” would become instructions",
            ),
            (
                json!({ "title": "agents.override" }),
                "“AGENTS.override.md” would become instructions",
            ),
            (
                json!({ "title": "QWEN" }),
                "“QWEN.md” would become instructions",
            ),
            (
                json!({ "title": "Claude", "folder": "notes" }),
                "“CLAUDE.md” would become instructions",
            ),
        ] {
            let err = e.cortex.call(&origin, ca::CREATE, &args).unwrap_err();
            assert!(err.contains(says), "{args}: {err}");
        }
    }
    assert_eq!(walk_all(&e.water), before, "nothing was written");
    assert!(e.lines().is_empty(), "no pending question either");
    // A visible folder and an ordinary title still work.
    let t = turn(Origin::Area {
        area_id: WATER.into(),
        edit: true,
    });
    let v = ok(e.cortex.call(
        &t,
        ca::CREATE,
        &json!({ "title": "Claude notes", "folder": "notes" }),
    ));
    assert_eq!(v["path"], "notes/Claude notes.md");
}

fn walk_all(root: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for en in std::fs::read_dir(&d).unwrap() {
            let p = en.unwrap().path();
            if p.is_dir() && !p.is_symlink() {
                stack.push(p.clone());
            }
            out.push(p);
        }
    }
    out.sort();
    out
}

#[test]
fn create_undo_is_refused_after_an_edit() {
    let e = env();
    let t = turn(Origin::Area {
        area_id: WATER.into(),
        edit: true,
    });
    let v = ok(e.cortex.call(&t, ca::CREATE, &json!({ "title": "Draft" })));
    let file = e.water.join("Draft.md");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "# Draft\n");
    std::fs::write(&file, "# Draft\n\nMy own words.\n").unwrap();
    let r = e.cortex.undo(v["actionId"].as_str().unwrap());
    match r {
        Err(CortexError::Conflict(m)) => assert_eq!(m, "Draft changed since Cortex created it: Undo would lose those edits, so the note stays."),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "# Draft\n\nMy own words.\n"
    );
    assert!(!e.root.join("Trash").exists());
}

#[test]
fn create_asks_outside_an_edit_area_chat_then_create_or_cancel() {
    let e = env();
    for origin in [
        Origin::Area {
            area_id: WATER.into(),
            edit: false,
        },
        Origin::Bot { bot_id: BOT.into() },
        Origin::Home,
        // An Edit chat of another area: it asks too.
        Origin::Area {
            area_id: BETA.into(),
            edit: true,
        },
    ] {
        let t = turn(origin.clone());
        let v = ok(e.cortex.call(&t, ca::CREATE, &json!({ "projectID": "water", "title": "Roadmap", "folder": "notes", "template": "ariosa" })));
        assert_eq!(
            v["pending"], "Create “Roadmap” in notes/ from Airy note?",
            "{origin:?}"
        );
        assert!(
            !e.water.join("notes/Roadmap.md").exists(),
            "{origin:?}: written before Create"
        );
    }
    let pending: Vec<ActionView> = e
        .cortex
        .actions(CHAT)
        .into_iter()
        .filter(|a| a.state == "pending")
        .collect();
    assert_eq!(pending.len(), 4);
    // Cancel: nothing written.
    let c = e.cortex.confirm(&pending[0].id, false).unwrap();
    assert_eq!(c.state, "cancelled");
    assert!(!e.water.join("notes/Roadmap.md").exists());
    // Create: written, then undoable.
    let d = e.cortex.confirm(&pending[1].id, true).unwrap();
    assert_eq!(
        (d.state.as_str(), d.path.as_deref()),
        ("done", Some("notes/Roadmap.md"))
    );
    assert!(e.water.join("notes/Roadmap.md").exists());
    assert!(d.undoable);
    // A confirmed one again: unchanged.
    assert_eq!(
        e.cortex.confirm(&pending[1].id, true).unwrap().state,
        "done"
    );
    // The pending text without a folder.
    let v = ok(e
        .cortex
        .call(&in_water(), ca::CREATE, &json!({ "title": "Root note" })));
    assert_eq!(v["pending"], "Create “Root note” in the area's root?");
}

#[test]
fn a_read_only_data_folder_refuses_pins_and_create() {
    let e = env();
    e.host.writable.store(false, Ordering::SeqCst);
    let t = turn(Origin::Area {
        area_id: WATER.into(),
        edit: true,
    });
    let r = e
        .cortex
        .call(&t, ca::PIN, &json!({ "note": "kpi-acqua" }))
        .unwrap_err();
    assert_eq!(
        r,
        "Refused: the data folder is read-only, so nothing can be pinned."
    );
    let r = e
        .cortex
        .call(&t, ca::CREATE, &json!({ "title": "X" }))
        .unwrap_err();
    assert_eq!(
        r,
        "Refused: the data folder is read-only, so no note can be created."
    );
    assert!(e.pins(WATER).is_empty());
    assert!(!e.water.join("X.md").exists());
    // An open still works (UI state), and its undo too, but nothing is written in the data folder.
    let v = ok(e.cortex.call(
        &t,
        ca::OPEN,
        &json!({ "target": "note", "name": "kpi-acqua" }),
    ));
    e.cortex.undo(v["actionId"].as_str().unwrap()).unwrap();
    assert_eq!(e.cortex.actions(CHAT)[0].state, "undone");
    assert!(!e.host.data.join("cortex").exists());
}

#[test]
fn the_action_log_is_append_only_jsonl() {
    let e = env();
    let t = in_water();
    let v = ok(e.cortex.call(&t, ca::PIN, &json!({ "note": "kpi-acqua" })));
    let id = v["actionId"].as_str().unwrap().to_string();
    e.cortex.undo(&id).unwrap();
    let path = e.cortex.log.path();
    assert_eq!(path, e.host.data.join("cortex/actions.jsonl"));
    let lines = e.lines();
    assert_eq!(lines.len(), 2);
    for l in &lines {
        for k in ["id", "at", "chatId", "tool", "args", "result"] {
            assert!(l.get(k).is_some(), "{k} missing in {l}");
        }
        assert_eq!(l["chatId"], CHAT);
        assert_eq!(l["tool"], ca::PIN);
        assert_eq!(l["args"], json!({ "note": "kpi-acqua" }));
        assert_eq!(l["id"], id.as_str());
    }
    assert!(lines[0].get("undoneAt").is_none());
    assert!(lines[1]["undoneAt"].is_string());
    assert_eq!(lines[0]["result"]["status"], "done");
    assert_eq!(lines[0]["result"]["path"], "kpi-acqua.md");
    // The UI's view: the last line of each action, and the event for each line.
    let views = e.cortex.actions(CHAT);
    assert_eq!(views.len(), 1);
    assert_eq!(views[0].state, "undone");
    assert_eq!(e.host.emitted.lock().unwrap().len(), 2);
    // Folder and file modes: private.
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        std::fs::metadata(path.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    // Parsed back as written.
    let parsed: Vec<ActionLine> = e.cortex.log.lines();
    assert_eq!(parsed.len(), 2);
}

#[test]
fn ipc_samples_round_trip() {
    for (name, is_action) in [("cortex-action.json", true), ("cortex-open.json", false)] {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../ipc-samples")
            .join(name);
        let v: Value = serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap();
        let back = if is_action {
            serde_json::to_value(serde_json::from_value::<ActionView>(v.clone()).unwrap()).unwrap()
        } else {
            serde_json::to_value(serde_json::from_value::<CortexOpen>(v.clone()).unwrap()).unwrap()
        };
        assert_eq!(back, v, "{name}");
    }
}

/* ---------- The MCP handler, the prompt, the argv ---------- */

#[test]
fn the_handler_lists_only_the_t23b_tools() {
    let e = env();
    let server = ca::CortexServer {
        cortex: Arc::clone(&e.cortex),
        turn: in_water(),
    };
    let out = server
        .handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)
        .unwrap();
    let v: Value = serde_json::from_str(&out).unwrap();
    let mut names: Vec<String> = v["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    names.sort();
    let mut want: Vec<String> = ca::TOOLS.iter().map(|s| s.to_string()).collect();
    want.sort();
    assert_eq!(names, want);
    for no in [
        "cortex_send_to_chat",
        "cortex_open_terminal",
        "cortex_start_session",
        "cortex_remember",
        "cortex_merge_session",
    ] {
        assert!(!names.iter().any(|n| n == no), "{no}");
    }
    // A tool outside the list is refused.
    let out = server
        .handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"cortex_send_to_chat","arguments":{}}}"#)
        .unwrap();
    assert!(out.contains("Unknown tool"), "{out}");
    // The pane enum is the UI's panes.
    let open = v["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == ca::OPEN)
        .unwrap();
    assert_eq!(
        open["inputSchema"]["properties"]["pane"]["enum"],
        json!(["Chat", "Terminal", "Knowledge", "Agents"])
    );
}

#[test]
fn the_system_prompt_is_english_and_carries_the_rules() {
    let e = env();
    let mut t = in_water();
    t.ui = UiContext {
        area_id: Some(WATER.into()),
        note: Some("kpi-acqua.md".into()),
    };
    let ctx = ca::context_line(&e.cortex, &t);
    assert_eq!(ctx, format!("This message comes from the chat of the area “Water” (id {WATER}). The user has the area “Water” (id {WATER}) open, with the note kpi-acqua.md. The area in context is “Water” (id {WATER})."));
    let p = ca::system_prompt(&ctx);
    for rule in [
        "Answer in the language the user writes in.",
        "Never guess a note",
        "ask the user which one",
        "Do one action at a time",
    ] {
        assert!(p.contains(rule), "{rule}");
    }
    assert!(
        common::italian::italian(&p).is_none(),
        "{:?}",
        common::italian::italian(&p)
    );
    assert!(common::italian::italian(ca::INSTRUCTIONS).is_none());
    let tools = ca::tool_list().to_string();
    assert!(
        common::italian::italian(&tools).is_none(),
        "{:?}",
        common::italian::italian(&tools)
    );
}

#[test]
fn cortex_turn_argv_has_only_the_cortex_server_and_no_built_in_tools() {
    let args = ca::arguments(
        "pin kpi",
        "SID",
        false,
        Path::new("/tmp/x/mcp.json"),
        "PROMPT",
        None,
    );
    let after = |f: &str| arg_after(&args, f);
    assert_eq!(after("--tools").as_deref(), Some(""));
    assert_eq!(after("--allowedTools").as_deref(), Some("mcp__cortex"));
    assert_eq!(after("--mcp-config").as_deref(), Some("/tmp/x/mcp.json"));
    assert!(args.iter().any(|a| a == "--strict-mcp-config"));
    assert_eq!(after("--session-id").as_deref(), Some("SID"));
    assert_eq!(after("--append-system-prompt").as_deref(), Some("PROMPT"));
    assert_eq!(after("--permission-mode").as_deref(), Some("default"));
    assert!(!args
        .iter()
        .any(|a| a == "--dangerously-skip-permissions" || a == "--add-dir"));
    let resumed = ca::arguments(
        "x",
        "SID",
        true,
        Path::new("/tmp/m.json"),
        "P",
        Some("opus"),
    );
    assert_eq!(arg_after(&resumed, "--resume").as_deref(), Some("SID"));
    assert_eq!(arg_after(&resumed, "--model").as_deref(), Some("opus"));
}

#[test]
fn templates_are_the_uis_json_rendered_in_one_pass() {
    let all = ca::templates();
    assert_eq!(
        all.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        ["ariosa", "ts-copertina", "ss-carta"]
    );
    let t = &all[2];
    assert_eq!(
        ca::render(&t.body, "Acqua {{today}}", "8 December 2026"),
        "# A page\n\nThe text starts here, left-aligned and never justified. One column only, no more than sixty-two characters per line.\n\n## Section\n\n> A quotation, if needed.\n\nAcqua {{today}}, 8 December 2026\n"
    );
    assert_eq!(
        ca::today_label(chrono::NaiveDate::from_ymd_opt(2026, 12, 5).unwrap()),
        "5 December 2026"
    );
}

/* ---------- The Cortex turn through the chat store ---------- */

struct Turn {
    _e: Env,
    data: PathBuf,
    log: PathBuf,
    mcp_out: PathBuf,
    chats: Arc<ChatStore>,
    project: ProjectRef,
    pins: Arc<PinStore>,
}

fn turn_env() -> Turn {
    let e = env();
    let data = e.host.data.clone();
    let log = e.root.join("argv.log");
    let mcp_out = e.root.join("mcp-out.jsonl");
    let mut cfg = config("ok", &log);
    cfg.env.push((
        "FAKE_CLAUDE_MCP_OUT".into(),
        mcp_out.to_string_lossy().into_owned(),
    ));
    let chats = ChatStore::new(isolated_gate(&data), EditLock::new(), cfg);
    chats.set_cortex_planner(ca::planner(ca::PlannerConfig {
        run_dir: cortex_tauri_lib::bots::mcp::run_dir(&data),
        relay: Some(relay()),
        cortex: Arc::clone(&e.cortex),
        model: None,
    }));
    let project = ProjectRef {
        id: WATER.into(),
        root_path: e.water.to_string_lossy().into_owned(),
    };
    let pins = Arc::clone(&e.host.pins);
    Turn {
        data,
        log,
        mcp_out,
        chats,
        project,
        pins,
        _e: e,
    }
}

fn calls(log: &Path) -> Vec<(Vec<String>, String)> {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    common::fake_log_blocks(&text)
        .filter(|b| !b.trim().is_empty())
        .map(|b| {
            let (args, cwd) = b.split_once("--cwd--\n").unwrap();
            (
                args.lines().map(|a| a.replace('\u{1e}', "\n")).collect(),
                cwd.trim_end().to_string(),
            )
        })
        .collect()
}

#[test]
fn an_at_cortex_turn_pins_in_italian_and_leaves_the_chat_agents_session_alone() {
    let t = turn_env();
    let c = t
        .chats
        .create(&t.project, CreateChatOpts::default())
        .unwrap();
    // A normal turn first: the chat agent's session.
    let col = Collector::new();
    t.chats.send(&t.project, &c.id, "ciao", col.sink()).unwrap();
    col.wait_finished(T);
    let before = t.chats.open(WATER, &c.id).unwrap();
    let agent_session = before
        .claude_session_id
        .clone()
        .expect("the agent's session");
    let dir_before = before.last_turn_directory.clone();
    let run_before = serde_json::to_value(&before.last_run).unwrap();

    // The Cortex turn: «@cortex pinna kpi-acqua [scenario:cortex]».
    let col = Collector::new();
    t.chats
        .send(
            &t.project,
            &c.id,
            "@cortex pinna kpi-acqua [scenario:cortex]",
            col.sink(),
        )
        .unwrap();
    col.wait_finished(T);
    assert_eq!(t.pins.get(WATER).paths, ["kpi-acqua.md"]);

    let after = t.chats.open(WATER, &c.id).unwrap();
    assert_eq!(
        after.claude_session_id.as_deref(),
        Some(agent_session.as_str())
    );
    assert_eq!(after.last_turn_directory, dir_before);
    assert_eq!(serde_json::to_value(&after.last_run).unwrap(), run_before);
    assert_eq!(after.title, before.title);
    let new: Vec<_> = after.messages[before.messages.len()..].to_vec();
    assert!(!new.is_empty());
    assert!(
        new.iter().all(|m| m.via.as_deref() == Some(ca::VIA)),
        "{new:?}"
    );
    assert!(new
        .iter()
        .any(|m| m.role == Role::User && m.text.starts_with("@cortex")));
    // The Italian scenario answers in Italian only if the prompt carries the language rule.
    let reply = new
        .iter()
        .rev()
        .find(|m| m.role == Role::Assistant)
        .unwrap();
    assert_eq!(reply.text, "Fatto: ho fissato kpi-acqua.");
    let tool = new
        .iter()
        .find(|m| m.role == Role::Tool)
        .unwrap()
        .tool
        .clone()
        .unwrap();
    assert_eq!(tool.name, "mcp__cortex__cortex_pin_note");
    assert!(tool.result_preview.unwrap().contains("\"actionId\""));

    // Its argv: only the `cortex` server, no built-in tools, Cortex's own folder.
    let all = calls(&t.log);
    let (args, cwd) = all.last().unwrap();
    assert_eq!(arg_after(args, "--tools").as_deref(), Some(""));
    assert_eq!(
        arg_after(args, "--allowedTools").as_deref(),
        Some("mcp__cortex")
    );
    assert!(args.iter().any(|a| a == "--strict-mcp-config"));
    assert_eq!(args[1], "pinna kpi-acqua [scenario:cortex]");
    assert_ne!(
        arg_after(args, "--session-id").as_deref(),
        Some(agent_session.as_str())
    );
    assert!(arg_after(args, "--resume").is_none());
    assert!(arg_after(args, "--append-system-prompt")
        .unwrap()
        .contains("Answer in the language the user writes in."));
    let home = std::fs::canonicalize(t.data.join("cortex")).unwrap();
    assert_eq!(Path::new(cwd), home);
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        std::fs::metadata(&home).unwrap().permissions().mode() & 0o777,
        0o700
    );
    // The server listed only Cortex's tools, through the relay.
    let out = std::fs::read_to_string(&t.mcp_out).unwrap();
    let list: Value = out
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|v| v["id"] == 1)
        .unwrap();
    assert_eq!(
        list["result"]["tools"].as_array().unwrap().len(),
        ca::TOOLS.len()
    );

    // The agent's next turn resumes its own session: the Cortex exchange is not in it.
    let col = Collector::new();
    t.chats
        .send(&t.project, &c.id, "e adesso?", col.sink())
        .unwrap();
    col.wait_finished(T);
    let all = calls(&t.log);
    let (args, _) = all.last().unwrap();
    assert_eq!(
        arg_after(args, "--resume").as_deref(),
        Some(agent_session.as_str())
    );
    assert_ne!(arg_after(args, "--tools").as_deref(), Some(""));
    assert_ne!(
        arg_after(args, "--allowedTools").as_deref(),
        Some("mcp__cortex")
    );
}

#[test]
fn ask_chats_never_route_and_a_mid_text_mention_goes_to_the_agent() {
    let t = turn_env();
    let c = t
        .chats
        .create(&t.project, CreateChatOpts::default())
        .unwrap();
    let col = Collector::new();
    t.chats
        .send(&t.project, &c.id, "write to email@cortex.it", col.sink())
        .unwrap();
    col.wait_finished(T);
    let conv = t.chats.open(WATER, &c.id).unwrap();
    assert!(conv.messages.iter().all(|m| m.via.is_none()));
    assert!(conv.claude_session_id.is_some());
    let (args, _) = calls(&t.log).pop().unwrap();
    assert_ne!(arg_after(&args, "--tools").as_deref(), Some(""));
    assert!(t.pins.get(WATER).paths.is_empty());
}

#[test]
fn without_the_language_rule_the_italian_scenario_fails() {
    // The scenario itself checks the prompt: a prompt without the rule gets no Italian answer.
    let e = env();
    let log = e.root.join("argv.log");
    let out = std::process::Command::new(fake_claude())
        .args([
            "-p",
            "pinna kpi-acqua",
            "--session-id",
            "S",
            "--append-system-prompt",
            "You are Cortex.",
        ])
        .env("FAKE_CLAUDE_SCENARIO", "cortex")
        .env("FAKE_CLAUDE_LOG", &log)
        .output()
        .unwrap();
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("No language rule") && !text.contains("Fatto"),
        "{text}"
    );
}

#[test]
fn the_cortex_chat_resumes_its_session_in_its_own_folder() {
    let t = turn_env();
    let dir = ca::home(&t.data).join(ca::CHATS_DIR);
    let d = dir.clone();
    let archive = cortex_tauri_lib::chat::archive::Archive::with_dirs(
        dir.clone(),
        Arc::new(move |_| Some(d.clone())),
    );
    let mut cfg = config("cortex", &t.log);
    cfg.env.push((
        "FAKE_CLAUDE_MCP_OUT".into(),
        t.mcp_out.to_string_lossy().into_owned(),
    ));
    let home = ChatStore::new_for_cortex(isolated_gate(&t.data), EditLock::new(), cfg, archive);
    home.set_cortex_planner(ca::planner(ca::PlannerConfig {
        run_dir: cortex_tauri_lib::bots::mcp::run_dir(&t.data),
        relay: Some(relay()),
        cortex: Arc::clone(&t._e.cortex),
        model: None,
    }));
    let place = ProjectRef {
        id: ca::OWNER.into(),
        root_path: ca::home(&t.data).to_string_lossy().into_owned(),
    };
    // The user has Beta open: the Cortex chat acts there.
    *t._e.host.ui.lock().unwrap() = UiContext {
        area_id: Some(BETA.into()),
        note: None,
    };
    let c = home.create(&place, CreateChatOpts::default()).unwrap();
    for text in ["pinna kpi-acqua", "pinna kpi-acqua again"] {
        let col = Collector::new();
        home.send(&place, &c.id, text, col.sink()).unwrap();
        col.wait_finished(T);
    }
    assert_eq!(t.pins.get(BETA).paths, ["kpi-acqua.md"]);
    assert!(
        dir.join(format!("{}.json", c.id)).exists() || std::fs::read_dir(&dir).unwrap().count() > 0
    );
    let all = calls(&t.log);
    let (first, second) = (&all[all.len() - 2].0, &all[all.len() - 1].0);
    let sid = arg_after(first, "--session-id").unwrap();
    assert_eq!(arg_after(second, "--resume").as_deref(), Some(sid.as_str()));
    let conv = home.open(ca::OWNER, &c.id).unwrap();
    assert_eq!(conv.claude_session_id.as_deref(), Some(sid.as_str()));
    assert_eq!(conv.project_id, ca::OWNER);
}

#[test]
fn a_bot_writing_at_cortex_into_a_chat_does_not_reach_cortex() {
    // `cortex_send_to_chat` (a bot) starts the turn with `Starter::Bot`: plain text for the agent.
    let t = turn_env();
    let c = t
        .chats
        .create(&t.project, CreateChatOpts::default())
        .unwrap();
    let col = Collector::new();
    t.chats
        .send_by(
            &t.project,
            &c.id,
            "@cortex pinna kpi-acqua",
            col.sink(),
            cortex_tauri_lib::running::Starter::Bot { id: BOT.into() },
        )
        .unwrap();
    col.wait_finished(T);
    assert!(t.pins.get(WATER).paths.is_empty());
    let conv = t.chats.open(WATER, &c.id).unwrap();
    assert!(conv.messages.iter().all(|m| m.via.is_none()));
    let (args, _) = calls(&t.log).pop().unwrap();
    assert_ne!(
        arg_after(&args, "--allowedTools").as_deref(),
        Some("mcp__cortex")
    );
    // «Retry» by the user does not read the text again: the bot's message stays the agent's.
    let col = Collector::new();
    t.chats.retry(&t.project, &c.id, col.sink()).unwrap();
    col.wait_finished(T);
    assert!(t.pins.get(WATER).paths.is_empty());
    let (args, _) = calls(&t.log).pop().unwrap();
    assert_ne!(
        arg_after(&args, "--allowedTools").as_deref(),
        Some("mcp__cortex")
    );
}

/// An agent turn («ciao»), then an `@cortex` turn: the last user message is Cortex's.
fn chat_ending_with_cortex(t: &Turn, first: &str) -> String {
    let c = t
        .chats
        .create(&t.project, CreateChatOpts::default())
        .unwrap();
    for text in [first, "@cortex pinna kpi-acqua [scenario:cortex]"] {
        let col = Collector::new();
        t.chats.send(&t.project, &c.id, text, col.sink()).unwrap();
        col.wait_finished(T);
    }
    let conv = t.chats.open(WATER, &c.id).unwrap();
    let last = conv.last_user_message().unwrap();
    assert_eq!(last.via.as_deref(), Some(ca::VIA));
    c.id
}

fn assert_agent_prompt(t: &Turn, expected: &str) {
    let (args, _) = calls(&t.log).pop().unwrap();
    assert_ne!(
        arg_after(&args, "--allowedTools").as_deref(),
        Some("mcp__cortex")
    );
    assert!(args[1].contains(expected), "{:?}", args[1]);
    assert!(!args[1].contains("pinna kpi-acqua"), "{:?}", args[1]);
}

#[test]
fn restart_with_summary_never_sends_the_at_cortex_message_to_the_agent() {
    let t = turn_env();
    let id = chat_ending_with_cortex(&t, "ciao");
    let col = Collector::new();
    let turn = t
        .chats
        .restart_with_summary(&t.project, &id, col.sink())
        .unwrap();
    assert!(turn.is_some());
    col.wait_finished(T);
    assert_agent_prompt(&t, "ciao");
}

#[test]
fn allow_after_an_at_cortex_turn_resends_the_agents_message() {
    use cortex_tauri_lib::chat::store::{GrantScope, PermissionGrant};
    let t = turn_env();
    let id = chat_ending_with_cortex(&t, "run it [scenario:denial]");
    let conv = t.chats.open(WATER, &id).unwrap();
    let notice = conv
        .messages
        .iter()
        .find(|m| m.permission_notice.is_some())
        .expect("the denial box")
        .id
        .clone();
    let col = Collector::new();
    let turn = t
        .chats
        .allow_denied(
            &t.project,
            &id,
            &notice,
            PermissionGrant::Rule {
                rule: "Bash(echo ciao)".into(),
            },
            GrantScope::Chat,
            false,
            col.sink(),
        )
        .unwrap();
    assert!(turn.is_some(), "the agent's message is sent again");
    col.wait_finished(T);
    assert_agent_prompt(&t, "run it");
}

#[test]
fn retry_of_an_at_cortex_message_without_cortex_is_refused() {
    let t = turn_env();
    let id = chat_ending_with_cortex(&t, "ciao");
    let before = calls(&t.log).len();
    // The same chats without a Cortex planner: the message must not fall back to the agent.
    let bare = ChatStore::new(
        isolated_gate(&t.data),
        EditLock::new(),
        config("ok", &t.log),
    );
    let col = Collector::new();
    let err = bare.retry(&t.project, &id, col.sink()).unwrap_err();
    assert_eq!(err.kind(), "conflict", "{err}");
    assert_eq!(calls(&t.log).len(), before);
}

/* ---------- Review L2: symbolic links in `<data>/cortex/` ---------- */

fn action_line(id: &str) -> ActionLine {
    ActionLine {
        id: id.into(),
        at: "2026-12-10T08:00:00Z".into(),
        chat_id: CHAT.into(),
        tool: ca::PIN.into(),
        args: json!({}),
        result: json!({ "status": "done", "text": "Pinned." }),
        undone_at: None,
    }
}

#[test]
fn a_symlinked_cortex_folder_is_refused_and_nothing_outside_is_touched() {
    use std::os::unix::fs::PermissionsExt;
    let d = tmp();
    let data = d.path().join("data");
    let outside = d.path().join("outside");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    let theirs = format!(
        "{}\n",
        serde_json::to_string(&action_line("THEIRS")).unwrap()
    );
    std::fs::write(outside.join(ca::ACTIONS_FILE), &theirs).unwrap();
    std::fs::set_permissions(&outside, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink(&outside, ca::home(&data)).unwrap();

    // No chmod of the target, no folder made through the link.
    let err = ca::ensure_home(&data).unwrap_err();
    assert!(err.message().contains("symbolic link"), "{}", err.message());
    assert_eq!(
        std::fs::metadata(&outside).unwrap().permissions().mode() & 0o777,
        0o755
    );
    // The log neither reads nor appends through it.
    let log = ca::ActionLog::new(&data);
    assert!(log.lines().is_empty());
    assert!(log.append(&action_line("MINE"), true).is_err());
    assert_eq!(
        std::fs::read_to_string(outside.join(ca::ACTIONS_FILE)).unwrap(),
        theirs
    );
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 1);
}

#[test]
fn a_symlinked_action_log_is_neither_read_nor_appended() {
    let d = tmp();
    let data = d.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let home = ca::ensure_home(&data).unwrap();
    let outside = d.path().join("elsewhere.jsonl");
    let theirs = format!(
        "{}\n",
        serde_json::to_string(&action_line("THEIRS")).unwrap()
    );
    std::fs::write(&outside, &theirs).unwrap();
    std::os::unix::fs::symlink(&outside, home.join(ca::ACTIONS_FILE)).unwrap();
    let log = ca::ActionLog::new(&data);
    assert!(log.lines().is_empty());
    assert!(log.append(&action_line("MINE"), true).is_err());
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), theirs);
}

#[test]
fn trash_move_never_deletes_and_picks_a_free_name() {
    let dir = tmp();
    let trash = dir.path().join("Trash");
    write(&trash, "Draft.md", "older");
    let f = dir.path().join("Draft.md");
    std::fs::write(&f, "new").unwrap();
    let to = ca::move_to_trash(&f, &trash).unwrap();
    assert_eq!(to, trash.join("Draft 2.md"));
    assert!(!f.exists());
    assert_eq!(
        std::fs::read_to_string(trash.join("Draft.md")).unwrap(),
        "older"
    );
    assert_eq!(std::fs::read_to_string(to).unwrap(), "new");
}
