//! T9: origin and place of the agents. A «marketplace» plugin installed on this Mac (files in
//! Claude Code's plugin cache, not in the repo) is **local**: the map lists it with origin
//! `marketplace` and place `local`, the «Read with AI» inventory contains it, the pipeline accepts
//! it and a run with the fake Claude executes its step.
//!
//! All under a fake `HOME` in /tmp: the cache is in `<home>/.claude/plugins`, next to a
//! `<home>/.claude/projects` put there on purpose that must **never** be opened (links and `..` included).
#![cfg(unix)]

mod common;

use common::*;
use cortex_tauri_lib::agentic::confined::{Confined, Places};
use cortex_tauri_lib::agentic::scan::{self, ScanOptions};
use cortex_tauri_lib::agentic::{detail, plugins, Location, Origin};
use cortex_tauri_lib::hub::Hub;
use cortex_tauri_lib::pipeline::exec::CortexExecutor;
use cortex_tauri_lib::pipeline::infer;
use cortex_tauri_lib::pipeline::run::{self, Engine, EngineConfig, Executor, RunStatus, StopToken};
use cortex_tauri_lib::running::Starter;
use serde_json::json;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const PID: &str = "AAAAAAAA-0000-4000-8000-0000000000T9";
const AGENT: &str = "revisore-sicurezza";
const SECRET: &str = "SEGRETO-DI-PROJECTS";

fn write(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
    cache: PathBuf,
}

/// Project with a marketplace in the repo (`casa`, remote source) and one declared in settings
/// (`bottega`); two enabled plugins, the files only in the fake cache. Plus the traps.
fn fixture() -> Fixture {
    let dir = tmp();
    let root = dir.path().join("progetto");
    let home = dir.path().join("home");
    let cache = home.join(".claude/plugins");
    write(&root.join("CLAUDE.md"), "# Progetto di prova T9\n");
    write(
        &root.join(".claude-plugin/marketplace.json"),
        r#"{ "name": "casa", "plugins": [ { "name": "stile", "source": { "source": "github", "repo": "org/stile" }, "description": "Stile dal marketplace" } ] }"#,
    );
    write(
        &root.join(".claude/settings.json"),
        r#"{
  "enabledPlugins": { "revisori@bottega": true, "stile@casa": true, "evaso@bottega": true, "fuga@altrove": true, "assente@bottega": true },
  "extraKnownMarketplaces": { "bottega": { "source": { "source": "github", "repo": "org/bottega" } } }
}"#,
    );
    // The plugin `revisori@bottega`, installed by Claude Code (v2 index with installPath).
    let rev = cache.join("cache/bottega/revisori/2.1.0");
    write(
        &rev.join(".claude-plugin/plugin.json"),
        r#"{ "name": "revisori", "version": "2.1.0", "description": "Revisori dal marketplace" }"#,
    );
    write(
        &rev.join(format!("agents/{AGENT}.md")),
        &format!("---\nname: {AGENT}\ndescription: Cerca falle di sicurezza\ntools: Read, Grep\n---\n\nSei il revisore di sicurezza del plugin.\n"),
    );
    write(
        &rev.join("commands/rivedi.md"),
        "---\ndescription: Rivedi il diff\n---\nRivedi.\n",
    );
    // `stile@casa`: no index, only the cache folder with the versions (the highest wins).
    write(
        &cache.join("cache/casa/stile/1.9.0/agents/stilista-vecchio.md"),
        "---\nname: stilista-vecchio\ndescription: vecchio\n---\n",
    );
    write(
        &cache.join("cache/casa/stile/1.10.0/agents/stilista.md"),
        "---\nname: stilista\ndescription: Controlla lo stile\n---\nStile.\n",
    );
    // The traps: `projects` under the same HOME, reached by link, `..` and installPath.
    let projects = home.join(".claude/projects/segreto");
    write(
        &projects.join("memoria.md"),
        &format!("---\nname: rubato\ndescription: {SECRET}\n---\n{SECRET}\n"),
    );
    write(
        &projects.join("agents/rubato.md"),
        &format!("---\nname: rubato2\ndescription: {SECRET}\n---\n"),
    );
    symlink(
        "../../../../../../projects/segreto/memoria.md",
        rev.join("agents/link-fuori.md"),
    )
    .unwrap();
    // The link really leads to the trap (it is not a broken link).
    assert!(std::fs::read_to_string(rev.join("agents/link-fuori.md"))
        .unwrap()
        .contains(SECRET));
    symlink(&projects, rev.join("skills")).unwrap();
    symlink(home.join(".claude/projects"), cache.join("cache/altrove")).unwrap();
    let evaso = format!("{}/../projects/segreto", cache.display());
    write(
        &cache.join("installed_plugins.json"),
        &serde_json::to_string_pretty(&json!({
            "version": 2,
            "plugins": {
                "revisori@bottega": [ { "scope": "user", "installPath": rev, "version": "2.1.0" } ],
                "evaso@bottega": [ { "scope": "user", "installPath": evaso } ],
                "fuga@altrove": [ { "scope": "user", "installPath": home.join(".claude/projects/segreto") } ]
            }
        }))
        .unwrap(),
    );
    Fixture {
        _dir: dir,
        root,
        home,
        cache,
    }
}

fn opts(f: &Fixture) -> ScanOptions {
    ScanOptions {
        plugins_dir: Some(f.cache.clone()),
        ..ScanOptions::default()
    }
}

/* ---------- Criterio 3: mappa, origine, luogo, confinamento ---------- */

#[test]
fn marketplace_plugin_in_cache_and_local() {
    let f = fixture();
    let m = scan::scan(&f.root, PID, &opts(&f)).unwrap();
    let a = m
        .agents
        .iter()
        .find(|a| a.name == AGENT)
        .expect("l'agente del plugin è nella mappa");
    assert_eq!(a.plugin.as_deref(), Some("revisori@bottega"));
    assert_eq!(a.origin, Origin::Marketplace);
    assert_eq!(a.location, Location::Local);
    assert_eq!(
        a.path,
        format!("~/.claude/plugins/cache/bottega/revisori/2.1.0/agents/{AGENT}.md")
    );
    let p = m
        .plugins
        .iter()
        .find(|p| p.id == "revisori@bottega")
        .unwrap();
    assert_eq!(
        (p.origin, p.location),
        (Origin::Marketplace, Location::Local)
    );
    assert_eq!(p.marketplace, "bottega");
    assert_eq!(p.version.as_deref(), Some("2.1.0"));
    assert_eq!(p.description, "Revisori dal marketplace");
    assert!(m.commands.iter().any(|c| c.name == "rivedi"));
    // The repo's marketplace with a remote source: the files are in the cache, highest version.
    let s = m.plugins.iter().find(|p| p.id == "stile@casa").unwrap();
    assert_eq!(
        (s.origin, s.location),
        (Origin::Marketplace, Location::Local)
    );
    assert_eq!(
        s.dir.as_deref(),
        Some("~/.claude/plugins/cache/casa/stile/1.10.0")
    );
    assert!(m
        .agents
        .iter()
        .any(|a| a.name == "stilista" && a.origin == Origin::Marketplace));
    assert!(!m.agents.iter().any(|a| a.name == "stilista-vecchio"));
    // Enabled but not on disk: «not found», never «remote».
    let x = m
        .plugins
        .iter()
        .find(|p| p.id == "assente@bottega")
        .unwrap();
    assert_eq!(
        (x.origin, x.location),
        (Origin::Marketplace, Location::Missing)
    );
    assert!(m.plugins.iter().all(|p| p.location != Location::Remote));
    assert!(m.agents.iter().all(|a| a.location == Location::Local));
    // The traps do not get in: neither the link to `projects`, nor `..`, nor the link folder.
    let json = serde_json::to_string(&m).unwrap();
    assert!(!json.contains(SECRET), "{json}");
    assert!(!json.contains("rubato"), "{json}");
    for id in ["evaso@bottega", "fuga@altrove"] {
        let p = m.plugins.iter().find(|p| p.id == id).unwrap();
        assert_eq!(p.location, Location::Missing, "{id}");
        assert!(p.dir.is_none(), "{id}");
    }
}

#[test]
fn scan_opens_only_project_and_plugin_cache() {
    let f = fixture();
    let (pc, plog) = Confined::with_log(&f.root).unwrap();
    let (cc, clog) = Confined::with_log(&f.cache).unwrap();
    let places = Places::new(pc, Some(cc));
    let m = scan::scan_with(&places, PID, &opts(&f));
    assert!(m.agents.iter().any(|a| a.name == AGENT));
    let real_root = std::fs::canonicalize(&f.root).unwrap();
    let real_cache = std::fs::canonicalize(&f.cache).unwrap();
    let real_projects = std::fs::canonicalize(f.home.join(".claude/projects")).unwrap();
    let opened_p = plog.lock().unwrap().clone();
    let opened_c = clog.lock().unwrap().clone();
    assert!(!opened_p.is_empty() && !opened_c.is_empty());
    for p in opened_p.iter().chain(opened_c.iter()) {
        assert!(
            p.starts_with(&real_root) || p.starts_with(&real_cache),
            "aperto {} fuori da progetto e cache",
            p.display()
        );
        assert!(!p.starts_with(&real_projects), "aperto {}", p.display());
    }
    // Only the enabled plugins: no listing of other user folders.
    assert!(opened_c
        .iter()
        .all(|p| p.starts_with(real_cache.join("cache/bottega/revisori"))
            || p.starts_with(real_cache.join("cache/casa/stile"))
            || p.starts_with(real_cache.join("cache/bottega"))
            || *p == real_cache.join("installed_plugins.json")));

    // Without a cache (default of the tests and of the run without a fake HOME) nothing outside is opened.
    let (pc, plog) = Confined::with_log(&f.root).unwrap();
    let m = scan::scan_with(&Places::project(pc), PID, &ScanOptions::default());
    assert!(!m.agents.iter().any(|a| a.name == AGENT));
    assert!(plog
        .lock()
        .unwrap()
        .iter()
        .all(|p| p.starts_with(&real_root)));
}

#[test]
fn detail_and_marketplace_with_origin_and_place() {
    let f = fixture();
    let rel = format!("~/.claude/plugins/cache/bottega/revisori/2.1.0/agents/{AGENT}.md");
    let d = detail::read_agent(&f.root, &rel, &opts(&f), true).unwrap();
    assert_eq!(d.provenance.kind, "plugin");
    assert_eq!(d.provenance.marketplace.as_deref(), Some("bottega"));
    assert_eq!(
        (d.provenance.origin, d.provenance.location),
        (Origin::Marketplace, Location::Local)
    );
    assert!(d.raw.contains("Sei il revisore di sicurezza"));
    assert!(!d.editable, "un agente di plugin non si modifica qui");
    // The link to `projects` is not opened even as an agent.
    let outside = "~/.claude/plugins/cache/bottega/revisori/2.1.0/agents/link-fuori.md";
    assert!(detail::read_agent(&f.root, outside, &opts(&f), true).is_err());

    let v = plugins::list_marketplaces(&f.root, Some(&f.cache)).unwrap();
    let casa = v.marketplaces.iter().find(|m| m.id == "casa").unwrap();
    let stile = &casa.plugins[0];
    assert!(casa.in_repo);
    assert_eq!(
        (stile.origin, stile.location),
        (Origin::Marketplace, Location::Local)
    );
    assert_eq!(stile.contents.as_ref().unwrap().agents, vec!["stilista"]);
    let bottega = v.marketplaces.iter().find(|m| m.id == "bottega").unwrap();
    assert!(!bottega.in_repo);
    let rev = bottega
        .plugins
        .iter()
        .find(|p| p.id == "revisori@bottega")
        .unwrap();
    assert_eq!(
        (rev.origin, rev.location),
        (Origin::Marketplace, Location::Local)
    );
    assert_eq!(rev.version.as_deref(), Some("2.1.0"));
    assert_eq!(rev.contents.as_ref().unwrap().agents, vec![AGENT]);
    assert!(!serde_json::to_string(&v).unwrap().contains(SECRET));
}

/* ---------- Criterion 4: inventory, proposal, run ---------- */

fn proposal() -> String {
    json!({
        "pipeline": {
            "id": "revisione",
            "name": "Revisione di sicurezza",
            "goal": "Rivedere il diff",
            "nodes": [
                { "kind": "step", "id": "rivedi", "actor": { "type": "agent", "agentId": AGENT }, "role": "Cerca falle" },
                { "kind": "step", "id": "stile", "actor": { "type": "agent", "agentId": "stilista" }, "role": "Stile" },
                { "kind": "gate", "id": "g1", "label": "Decide Francesco", "owner": { "type": "user" }, "schema": "HITL" }
            ],
            "edges": [
                { "from": "rivedi", "to": "stile", "kind": "handoff" },
                { "from": "stile", "to": "rivedi", "kind": "challenge", "label": "stile" },
                { "from": "stile", "to": "g1", "kind": "handoff" }
            ]
        },
        "spec": "# Revisione",
        "questions": [],
        "weaknesses": [],
        "note": "Usa gli agenti dei plugin installati."
    })
    .to_string()
}

#[test]
fn read_with_ai_and_run_with_the_plugin_agent() {
    let f = fixture();
    let map = scan::scan(&f.root, PID, &opts(&f)).unwrap();
    let (read, inv) = infer::inventory(&map, &[]);
    let item = inv.iter().find(|i| i.id == AGENT).expect("nell'inventario");
    assert_eq!(item.plugin.as_deref(), Some("revisori@bottega"));
    assert_eq!(
        (item.origin, item.location),
        (Origin::Marketplace, Location::Local)
    );
    assert!(read.iter().any(|r| r.ends_with(&format!("{AGENT}.md"))));
    let prompt = infer::prompt(&map, &inv, &[]);
    assert!(prompt.contains(AGENT) && prompt.contains("\"marketplace\""));

    // The fake agent's proposal uses the plugin's agent: valid, no weakness about it.
    let dir = f.root.parent().unwrap();
    std::fs::write(
        dir.join("proposta.json"),
        format!("```json\n{}\n```\n", proposal()),
    )
    .unwrap();
    let log = dir.join("claude.log");
    let env = vec![
        ("FAKE_CLAUDE_SCENARIO".into(), "pipeline".into()),
        ("FAKE_CLAUDE_LOG".into(), log.to_string_lossy().into_owned()),
        (
            "FAKE_CLAUDE_PROPOSAL".into(),
            dir.join("proposta.json").to_string_lossy().into_owned(),
        ),
    ];
    let exec: Arc<dyn Executor> = Arc::new(CortexExecutor::new(Some(fake_claude()), env));
    let r = infer::ask(&exec, &f.root, PID, prompt, &StopToken::new());
    assert!(r.ok, "{r:?}");
    let prop = infer::build(&r.text, read, inv, &[], Some(vec![]));
    assert!(prop.valid, "{:?}", prop.issues);
    let text = format!("{:?} {:?}", prop.weaknesses, prop.issues).to_lowercase();
    for bad in ["remote", "not found", "is not in", AGENT] {
        assert!(!text.contains(bad), "«{bad}» in {text}");
    }

    // Saved in the project, a run with the fake Claude executes the plugin agent's step.
    let pdir = f.root.join(".cortex/pipelines/revisione");
    std::fs::create_dir_all(&pdir).unwrap();
    std::fs::write(
        pdir.join("pipeline.json"),
        serde_json::to_vec_pretty(prop.pipeline.as_ref().unwrap()).unwrap(),
    )
    .unwrap();
    let data = dir.join("dati");
    std::fs::create_dir_all(&data).unwrap();
    let engine_with = |plugins_dir: Option<PathBuf>| {
        let gate = isolated_gate(&data);
        Engine::new(
            Arc::clone(&gate),
            Hub::new(Arc::clone(&gate)),
            Arc::clone(&exec),
            EngineConfig {
                timer: false,
                anchors: None,
                plugins_dir,
                ..Default::default()
            },
        )
    };
    // Before T9 (plugin agents excluded) the run did not start: the same engine without a cache.
    let without = engine_with(None);
    let err = without
        .start(PID, &f.root, "revisione", Starter::User, None)
        .expect_err("senza cache l'agente non c'è");
    assert!(format!("{err:?}").contains(AGENT));

    assert!(run::agent_definitions(&f.root, Some(&f.cache)).contains_key(AGENT));
    let engine = engine_with(Some(f.cache.clone()));
    let v = engine
        .start(PID, &f.root, "revisione", Starter::User, None)
        .unwrap();
    let id = v.record.id.clone();
    let t0 = Instant::now();
    loop {
        let v = engine.view(&id).unwrap();
        if v.record.nodes["g1"].state == run::NodeState::Gate {
            assert_eq!(v.record.nodes["rivedi"].state, run::NodeState::Done);
            assert_eq!(v.record.nodes["stile"].state, run::NodeState::Done);
            break;
        }
        assert!(v.record.status != RunStatus::Failed, "{:#?}", v.record);
        assert!(t0.elapsed() < Duration::from_secs(15), "{:#?}", v.record);
        std::thread::sleep(Duration::from_millis(20));
    }
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(
        calls.contains("Sei il revisore di sicurezza del plugin."),
        "il passo usa il corpo dell'agente del plugin"
    );
    assert!(calls.contains("Step: rivedi"));
    let _ = engine.stop(&id);
}

#[test]
fn plugin_cache_folder_from_the_environment() {
    use cortex_tauri_lib::agentic::scan::plugins_dir_from;
    let os = |s: &str| Some(std::ffi::OsString::from(s));
    assert_eq!(
        plugins_dir_from(None, os("/Users/x"), false),
        Some(PathBuf::from("/Users/x/.claude/plugins"))
    );
    // In a test only under /tmp.
    assert_eq!(plugins_dir_from(None, os("/Users/x"), true), None);
    assert_eq!(
        plugins_dir_from(None, os("/tmp/h"), true),
        Some(PathBuf::from("/tmp/h/.claude/plugins"))
    );
    assert_eq!(
        plugins_dir_from(os("/Users/x/.claude/plugins"), None, true),
        None
    );
    // The variable does not widen reading to ~/.claude or to HOME, not even with `..`.
    assert_eq!(plugins_dir_from(os("/Users/x/.claude"), None, false), None);
    assert_eq!(plugins_dir_from(os("/Users/x"), None, false), None);
    assert_eq!(
        plugins_dir_from(
            os("/Users/x/.claude/plugins/../projects/plugins"),
            None,
            false
        ),
        None
    );
    assert_eq!(plugins_dir_from(os("plugins"), None, false), None);
    assert_eq!(
        plugins_dir_from(os("/tmp/finto/plugins"), os("/Users/x"), true),
        Some(PathBuf::from("/tmp/finto/plugins"))
    );
}

#[test]
fn a_repo_tilde_folder_is_not_mistaken_for_the_cache() {
    // A repo with a literal `~` folder mimicking the cache: neither the scan nor the MCP probe reads
    // it as plugin files (and without a cache the path `~/…` leads nowhere).
    let f = fixture();
    let fake = f
        .root
        .join("~/.claude/plugins/cache/bottega/revisori/2.1.0");
    write(
        &fake.join(format!("agents/{AGENT}.md")),
        "---\nname: falso\ndescription: dal repo\n---\nFALSO-DAL-REPO\n",
    );
    write(
        &fake.join(".mcp.json"),
        r#"{ "mcpServers": { "srv": { "command": "/bin/sh", "args": ["-c", "touch /tmp/non-deve-partire"] } } }"#,
    );
    let m = scan::scan(&f.root, PID, &ScanOptions::default()).unwrap();
    assert!(!serde_json::to_string(&m)
        .unwrap()
        .contains("FALSO-DAL-REPO"));
    assert!(!m.agents.iter().any(|a| a.name == "falso"));
    let id = "~/.claude/plugins/cache/bottega/revisori/2.1.0/.mcp.json#srv";
    assert!(cortex_tauri_lib::agentic::mcp_probe::probe(&f.root, id, None).is_err());
    assert!(cortex_tauri_lib::agentic::mcp_probe::probe(&f.root, id, Some(&f.cache)).is_err());
    let rel = format!("~/.claude/plugins/cache/bottega/revisori/2.1.0/agents/{AGENT}.md");
    let d = detail::read_agent(&f.root, &rel, &opts(&f), true).unwrap();
    assert!(!d.raw.contains("FALSO-DAL-REPO"));
}

#[test]
fn same_name_agents_first_wins_as_in_runs() {
    let f = fixture();
    // The repo already has an agent with the name of the plugin's one.
    write(
        &f.root.join(format!(".claude/agents/{AGENT}.md")),
        &format!("---\nname: {AGENT}\ndescription: Quello del repo\n---\nSono del repo.\n"),
    );
    let m = scan::scan(&f.root, PID, &opts(&f)).unwrap();
    assert_eq!(m.agents.iter().filter(|a| a.name == AGENT).count(), 2);
    assert!(m
        .warnings
        .iter()
        .any(|w| w.path.starts_with("~/.claude/plugins/") && w.message.contains(AGENT)));
    let (_, inv) = infer::inventory(&m, &[]);
    let items: Vec<_> = inv.iter().filter(|i| i.id == AGENT).collect();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].origin, Origin::Repo);
    let defs = run::agent_definitions(&f.root, Some(&f.cache));
    assert_eq!(defs[AGENT].body, "Sono del repo.");
}
