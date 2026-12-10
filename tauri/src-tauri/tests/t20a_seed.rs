//! T20a: the seed/import command (`cortex-tauri --seed <manifest.json> [--dry-run]`), through
//! `seed::run` with a fake process probe. Folders only under /tmp; never the real data, never the
//! Keychain (the seed uses no secret backend at all).

mod common;

use common::FakeProbe;
use cortex_tauri_lib::bots::model::{
    BotAgent, BotDraft, MemoryMode, PermissionMode, Provider, Schedule, Triggers,
};
use cortex_tauri_lib::bots::store::{self, BotStore, BotStoreConfig};
use cortex_tauri_lib::data_dir::{self, DataDirInfo, EnvSnapshot, ReadonlyReason};
use cortex_tauri_lib::gate::WriteGate;
use cortex_tauri_lib::instance::InstanceLock;
use cortex_tauri_lib::mcp_registry::{self, McpRegistry};
use cortex_tauri_lib::projects;
use cortex_tauri_lib::seed::{self, SeedReport, Status};
use cortex_tauri_lib::verify;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const SOUL: &str =
    "# placeholder\n\nI check the {name} things.\n\n## Rules from the chat\n\n*None yet.*\n";
const MEMORY: &str = "# Memory of Dev\n\n- The seed wrote this.\n";

fn env_for(root: &Path, data: &Path) -> EnvSnapshot {
    EnvSnapshot {
        home: Some(root.join("home")),
        data_dir: Some(data.to_string_lossy().into_owned()),
        write_real: false,
        cwd: Some(root.to_path_buf()),
        account_home: None,
    }
}

fn quiet() -> Arc<FakeProbe> {
    Arc::new(FakeProbe::quiet())
}

/// path → (bytes, mtime) of every file and folder under `dir` (missing dir = empty).
fn tree(dir: &Path) -> BTreeMap<PathBuf, (Vec<u8>, std::time::SystemTime)> {
    let mut out = BTreeMap::new();
    fn walk(d: &Path, out: &mut BTreeMap<PathBuf, (Vec<u8>, std::time::SystemTime)>) {
        let Ok(it) = std::fs::read_dir(d) else {
            return;
        };
        for e in it.flatten() {
            let p = e.path();
            let m = std::fs::symlink_metadata(&p).unwrap();
            let bytes = if m.is_file() {
                std::fs::read(&p).unwrap()
            } else {
                vec![]
            };
            out.insert(p.clone(), (bytes, m.modified().unwrap()));
            if m.is_dir() {
                walk(&p, out);
            }
        }
    }
    walk(dir, &mut out);
    out
}

/// A fixture: `<root>/repo` (the area's folder), `<root>/manifest/{seed.json,dev/SOUL.md}`.
fn fixture(root: &Path, mode: &str) -> PathBuf {
    std::fs::create_dir_all(root.join("repo")).unwrap();
    std::fs::create_dir_all(root.join("manifest/dev")).unwrap();
    std::fs::write(root.join("manifest/dev/SOUL.md"), SOUL).unwrap();
    write_manifest(root, mode);
    root.join("manifest/seed.json")
}

fn write_manifest(root: &Path, mode: &str) {
    let m = serde_json::json!({
        "areas": [ { "name": "Cortex repo", "folder": "../repo" } ],
        "bots": [ {
            "name": "Dev",
            "platform": "claude",
            "mode": mode,
            "enabledAreas": ["Cortex repo"],
            "role": "Builds Cortex.",
            "color": "teal",
            "symbol": "flask",
            "soulFile": "dev/SOUL.md",
            "memory": MEMORY,
            "schedules": [ { "cron": "0 8 * * 1-5", "prompt": "Look at the ready Sessions." } ]
        } ]
    });
    std::fs::write(
        root.join("manifest/seed.json"),
        serde_json::to_vec_pretty(&m).unwrap(),
    )
    .unwrap();
}

fn run(manifest: &Path, dry: bool, env: &EnvSnapshot) -> (SeedReport, i32) {
    seed::run(manifest, dry, env, quiet())
}

fn store_on(data: &Path) -> Arc<BotStore> {
    let gate = Arc::new(WriteGate::new(
        DataDirInfo {
            path: data.to_path_buf(),
            isolated: true,
            writable: false,
            readonly_reason: Some(ReadonlyReason::NotWritable),
        },
        Box::new(FakeProbe::quiet()),
    ));
    BotStore::new(gate, BotStoreConfig::default())
}

#[test]
fn seed_creates_one_area_and_one_bot_that_the_stores_list() {
    let tmp = common::tmp();
    let data = tmp.path().join("data");
    let manifest = fixture(tmp.path(), "acceptEdits");
    let (r, code) = run(&manifest, false, &env_for(tmp.path(), &data));
    assert_eq!(code, 0, "{r:?}");
    assert!(r.ok && !r.dry_run && r.errors.is_empty());
    assert_eq!(r.areas.len(), 1);
    assert_eq!(r.areas[0].status, Status::Created);
    assert_eq!(r.bots[0].status, Status::Created);
    assert_eq!(r.bots[0].folder, "dev");
    let area_id = r.areas[0].id.clone().unwrap();

    // The area, as the UI's list reads it (`list_projects` → `projects::load`).
    let load = projects::load(&data, false);
    assert!(load.warning.is_none());
    assert_eq!(load.projects.len(), 1);
    let p = &load.projects[0];
    assert_eq!(p.id, area_id);
    assert_eq!(p.name, "Cortex repo");
    assert_eq!(p.root_path, tmp.path().join("repo").to_string_lossy());
    assert!(!p.missing);

    // The bot, as the UI's list reads it (`list_bots` → `BotStore::list`).
    let bots = store_on(&data).list();
    assert_eq!(bots.len(), 1);
    let (slug, c) = &bots[0];
    assert_eq!(slug, "dev");
    assert_eq!(Some(&c.id), r.bots[0].id.as_ref());
    assert_eq!(c.name, "Dev");
    assert_eq!(c.agent.provider, Provider::Claude);
    assert_eq!(c.permission_mode, PermissionMode::AcceptEdits);
    assert_eq!(c.enabled_projects, vec![area_id.to_uppercase()]);
    assert_eq!(
        (c.role.as_str(), c.color.as_str(), c.symbol.as_str()),
        ("Builds Cortex.", "teal", "flask")
    );
    assert_eq!(c.triggers.schedules.len(), 1);
    assert_eq!(c.triggers.schedules[0].cron, "0 8 * * 1-5");
    assert!(c.triggers.schedules[0].enabled);
    let dir = data.join("bots/dev");
    assert_eq!(
        std::fs::read_to_string(dir.join("SOUL.md")).unwrap(),
        store::with_name(SOUL, "Dev")
    );
    assert!(std::fs::read_to_string(dir.join("SOUL.md"))
        .unwrap()
        .starts_with("# Dev\n"));
    assert_eq!(
        std::fs::read_to_string(dir.join("MEMORY.md")).unwrap(),
        MEMORY
    );
    assert!(dir.join("istruzioni/README.md").is_file());
    assert!(dir.join("registro").is_dir() && dir.join("chats").is_dir());

    // MCP scope as «+ New bot» gives it (own agent: the default policy).
    let reg: serde_json::Value =
        serde_json::from_slice(&std::fs::read(data.join("mcp-registry.json")).unwrap()).unwrap();
    assert!(
        reg["agents"][mcp_registry::bot_key(&c.id)].is_object(),
        "{reg}"
    );

    // The lock is released, and every file decodes with the app's decoders.
    assert!(!data.join(".instance.lock").exists());
    let v = verify::verify_data_dir(&data);
    assert!(v.ok, "{v:?}");
    assert_eq!((v.counts.projects, v.counts.bots), (1, 1));
}

#[test]
fn running_twice_is_a_no_op() {
    let tmp = common::tmp();
    let data = tmp.path().join("data");
    let manifest = fixture(tmp.path(), "acceptEdits");
    let env = env_for(tmp.path(), &data);
    let (first, code) = run(&manifest, false, &env);
    assert_eq!(code, 0, "{first:?}");
    let before = tree(&data);
    let (second, code) = run(&manifest, false, &env);
    assert_eq!(code, 0, "{second:?}");
    assert!(second.ok);
    assert!(second.areas.iter().all(|a| a.status == Status::Exists));
    assert!(second.bots.iter().all(|b| b.status == Status::Exists));
    assert_eq!(second.areas[0].id, first.areas[0].id);
    assert_eq!(second.bots[0].id, first.bots[0].id);
    assert_eq!(before, tree(&data), "the second run changed files");
}

#[test]
fn a_conflicting_bot_and_area_are_reported_and_left_byte_identical() {
    let tmp = common::tmp();
    let data = tmp.path().join("data");
    let manifest = fixture(tmp.path(), "acceptEdits");
    let env = env_for(tmp.path(), &data);
    assert_eq!(run(&manifest, false, &env).1, 0);
    let before = tree(&data);

    // Other mode, other soul, other area name.
    let m = serde_json::json!({
        "areas": [ { "name": "Renamed", "folder": tmp.path().join("repo") } ],
        "bots": [ {
            "name": "dev", "platform": "Claude Code", "mode": "Full access",
            "enabledAreas": [tmp.path().join("repo")], "soul": "# x\n\nOther.\n"
        } ]
    });
    std::fs::write(&manifest, serde_json::to_vec(&m).unwrap()).unwrap();
    let (r, code) = run(&manifest, false, &env);
    assert_eq!(code, 2, "{r:?}");
    assert!(!r.ok && r.errors.is_empty());
    assert_eq!(r.areas[0].status, Status::Conflict);
    assert_eq!(r.areas[0].conflicts, vec!["name"]);
    assert_eq!(r.bots[0].status, Status::Conflict);
    assert_eq!(r.bots[0].conflicts, vec!["mode", "soul"]);
    assert_eq!(before, tree(&data), "a conflict must never overwrite");
}

#[test]
fn a_manifest_with_an_error_writes_nothing() {
    let tmp = common::tmp();
    let data = tmp.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(tmp.path().join("repo")).unwrap();
    let manifest = tmp.path().join("seed.json");
    let cases = [
        // Unknown area for the bot.
        serde_json::json!({"areas":[{"name":"A","folder":"repo"}],
            "bots":[{"name":"B","platform":"claude","mode":"ask","enabledAreas":["Nowhere"]}]}),
        // Unknown platform.
        serde_json::json!({"areas":[{"name":"A","folder":"repo"}],
            "bots":[{"name":"B","platform":"gpt","mode":"ask","enabledAreas":["A"]}]}),
        // A mode the platform does not support yet (store validation).
        serde_json::json!({"areas":[{"name":"A","folder":"repo"}],
            "bots":[{"name":"B","platform":"grok","mode":"fullAccess","enabledAreas":["A"]}]}),
        // A bad cron.
        serde_json::json!({"areas":[{"name":"A","folder":"repo"}],
            "bots":[{"name":"B","platform":"claude","mode":"ask","enabledAreas":["A"],
                     "schedules":[{"cron":"every day","prompt":"x"}]}]}),
        // A folder that does not exist.
        serde_json::json!({"areas":[{"name":"A","folder":"missing"}]}),
        // A typo in a key.
        serde_json::json!({"areas":[{"name":"A","folder":"repo","colour":"x"}]}),
        // The same bot twice.
        serde_json::json!({"bots":[{"name":"B","platform":"claude","mode":"ask","enabledAreas":[]},
            {"name":"b","platform":"claude","mode":"ask","enabledAreas":[]}]}),
    ];
    for m in cases {
        std::fs::write(&manifest, serde_json::to_vec(&m).unwrap()).unwrap();
        let before = tree(&data);
        let (r, code) = run(&manifest, false, &env_for(tmp.path(), &data));
        assert_eq!(code, 1, "{m}: {r:?}");
        assert!(!r.ok && !r.errors.is_empty(), "{m}: {r:?}");
        assert_eq!(before, tree(&data), "{m}: something was written");
    }
}

#[test]
fn no_write_access_or_a_held_lock_refuses_and_writes_nothing() {
    let tmp = common::tmp();
    let manifest = fixture(tmp.path(), "ask");

    // Real data folder (fake HOME) without write access turned on.
    let home = tmp.path().join("home");
    let real = home.join("Library/Application Support/Cortex");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::write(
        real.join("projects.json"),
        "{\"projects\" : [], \"version\" : 1}",
    )
    .unwrap();
    let env = EnvSnapshot {
        home: Some(home.clone()),
        data_dir: None,
        write_real: false,
        cwd: Some(tmp.path().to_path_buf()),
        account_home: None,
    };
    for dry in [false, true] {
        let before = tree(&home);
        let (r, code) = run(&manifest, dry, &env);
        assert_eq!(code, 1);
        assert!(!r.ok);
        assert!(
            r.errors[0].contains("is read-only") && r.errors[0].ends_with("Nothing was written."),
            "{r:?}"
        );
        assert!(r.areas.is_empty() && r.bots.is_empty());
        assert_eq!(before, tree(&home));
    }

    // Write access on, but the Swift app is open.
    let env_swift = EnvSnapshot {
        write_real: true,
        ..env.clone()
    };
    let before = tree(&home);
    let swift = Arc::new(FakeProbe {
        swift: true,
        ..FakeProbe::quiet()
    });
    let (r, code) = seed::run(&manifest, false, &env_swift, swift);
    assert_eq!(code, 1);
    assert!(r.errors[0].contains("Swift app is open"), "{r:?}");
    assert_eq!(before, tree(&home));

    // An isolated folder held by another instance.
    let data = tmp.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let probe = FakeProbe::quiet();
    let lock = InstanceLock::acquire(&data, &probe).unwrap_or_else(|_| panic!("lock"));
    let env_iso = env_for(tmp.path(), &data);
    for dry in [false, true] {
        let before = tree(&data);
        let (r, code) = run(&manifest, dry, &env_iso);
        assert_eq!(code, 1, "{r:?}");
        assert!(r.errors[0].contains("Another Cortex instance"), "{r:?}");
        assert_eq!(before, tree(&data));
        // `check` (dry run) and `open` agree.
        assert!(matches!(
            data_dir::check(&env_iso, &probe).readonly_reason,
            Some(ReadonlyReason::OtherInstance { .. })
        ));
    }
    drop(lock);
    assert_eq!(run(&manifest, false, &env_iso).1, 0);
}

#[test]
fn dry_run_writes_nothing() {
    let tmp = common::tmp();
    let manifest = fixture(tmp.path(), "acceptEdits");

    // A data folder that does not exist yet: not even created.
    let fresh = tmp.path().join("fresh");
    let (r, code) = run(&manifest, true, &env_for(tmp.path(), &fresh));
    assert_eq!(code, 0, "{r:?}");
    assert!(r.ok && r.dry_run);
    assert_eq!(r.areas[0].status, Status::Created);
    assert_eq!(r.areas[0].id, None);
    assert_eq!(r.bots[0].status, Status::Created);
    assert_eq!(r.bots[0].folder, "dev");
    assert!(!fresh.exists());

    // An existing folder with data: same tree after (contents and mtimes), no lock file left.
    let data = tmp.path().join("data");
    let env = env_for(tmp.path(), &data);
    let other = tmp.path().join("other-repo");
    std::fs::create_dir_all(&other).unwrap();
    let m2 = tmp.path().join("other.json");
    std::fs::write(
        &m2,
        serde_json::to_vec(&serde_json::json!({"areas":[{"name":"Other","folder":other}]}))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(run(&m2, false, &env).1, 0);
    let before = tree(&data);
    let (r, code) = run(&manifest, true, &env);
    assert_eq!(code, 0, "{r:?}");
    assert_eq!(r.bots[0].status, Status::Created);
    assert_eq!(before, tree(&data));
    assert!(!data.join(".instance.lock").exists());
    assert!(data_dir::check(&env, &FakeProbe::quiet()).writable);
}

/// Acceptance 5: on the Swift fixture folder of T8, the seed's files are byte-identical to what the
/// UI's commands write (`add_project` + `rename_project`, `create_bot` + its MCP registration), and
/// the Swift projects are left as Swift wrote them.
#[test]
fn seed_files_are_byte_compatible_with_the_ui_on_the_swift_fixtures() {
    const ROOTS: &str = "/tmp/cortex-t8-progetti";
    for p in ["alfa", "beta", "gamma", "t20a-delta"] {
        std::fs::create_dir_all(Path::new(ROOTS).join(p)).unwrap();
    }
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/swift/t8/dati");
    let tmp = common::tmp();
    let (seeded, ui) = (tmp.path().join("seeded"), tmp.path().join("ui"));
    copy_dir(&src, &seeded);
    copy_dir(&src, &ui);
    let swift_before =
        projects::decode(&std::fs::read(src.join("projects.json")).unwrap()).unwrap();
    const ALFA: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";

    let manifest = tmp.path().join("seed.json");
    std::fs::write(
        &manifest,
        serde_json::to_vec(&serde_json::json!({
            "areas": [
                { "name": "alfa «uno»", "folder": format!("{ROOTS}/alfa") },
                { "name": "Delta", "folder": format!("{ROOTS}/t20a-delta") }
            ],
            "bots": [ {
                "name": "Tester", "platform": "claude", "mode": "ask",
                "enabledAreas": ["alfa «uno»", "Delta"], "role": "Tries Sessions.",
                "soul": SOUL,
                "schedules": [ { "cron": "0 8 * * *", "prompt": "Check." } ]
            } ]
        }))
        .unwrap(),
    )
    .unwrap();
    let (r, code) = run(&manifest, false, &env_for(tmp.path(), &seeded));
    assert_eq!(code, 0, "{r:?}");
    assert_eq!(r.areas[0].status, Status::Exists);
    assert_eq!(r.areas[0].id.as_deref(), Some(ALFA));
    assert_eq!(r.areas[1].status, Status::Created);
    let delta = r.areas[1].id.clone().unwrap();
    let bot_id = r.bots[0].id.clone().unwrap();

    // The same through the UI's code paths.
    let gate = Arc::new(WriteGate::new(
        DataDirInfo {
            path: ui.clone(),
            isolated: true,
            writable: true,
            readonly_reason: None,
        },
        Box::new(FakeProbe::quiet()),
    ));
    let p = projects::add(&ui, &gate, &format!("{ROOTS}/t20a-delta")).unwrap();
    projects::rename(&ui, &gate, &p.id, "Delta").unwrap();
    let bots = BotStore::new(Arc::clone(&gate), BotStoreConfig::default());
    let registry = McpRegistry::new(
        Arc::clone(&gate),
        Arc::new(mcp_registry::secrets::MemoryStore::default()),
    );
    let (_, c) = bots
        .create(BotDraft {
            name: "Tester".into(),
            role: "Tries Sessions.".into(),
            group: String::new(),
            symbol: String::new(),
            color: String::new(),
            agent: BotAgent {
                provider: Provider::Claude,
                model: None,
            },
            permission_mode: PermissionMode::Ask,
            memory_mode: MemoryMode::Propose,
            enabled_projects: vec![ALFA.into(), p.id.clone()],
            triggers: Triggers {
                chat: true,
                schedules: vec![Schedule {
                    id: cortex_tauri_lib::chat::model::new_id(),
                    cron: "0 8 * * *".into(),
                    prompt: "Check.".into(),
                    enabled: true,
                }],
            },
            soul: SOUL.into(),
        })
        .unwrap();
    registry
        .register_agent(
            &mcp_registry::bot_key(&c.id),
            mcp_registry::AgentOrigin::Own,
        )
        .unwrap();

    // Same bytes once the generated values (ids, dates) are lined up.
    let seeded_bot: serde_json::Value =
        serde_json::from_slice(&std::fs::read(seeded.join("bots/tester/bot.json")).unwrap())
            .unwrap();
    let ui_bot: serde_json::Value =
        serde_json::from_slice(&std::fs::read(ui.join("bots/tester/bot.json")).unwrap()).unwrap();
    let mut subst: Vec<(String, String)> = vec![
        (delta.clone(), p.id.clone()),
        (bot_id.clone(), c.id.clone()),
        (
            seeded_bot["createdAt"].as_str().unwrap().into(),
            ui_bot["createdAt"].as_str().unwrap().into(),
        ),
        (
            seeded_bot["triggers"]["schedules"][0]["id"]
                .as_str()
                .unwrap()
                .into(),
            c.triggers.schedules[0].id.clone(),
        ),
    ];
    let seeded_projects =
        projects::decode(&std::fs::read(seeded.join("projects.json")).unwrap()).unwrap();
    let ui_projects = projects::decode(&std::fs::read(ui.join("projects.json")).unwrap()).unwrap();
    subst.push((
        seeded_projects.projects[3].date_added.clone(),
        ui_projects.projects[3].date_added.clone(),
    ));
    let line_up = |bytes: Vec<u8>| {
        let mut s = String::from_utf8(bytes).unwrap();
        for (a, b) in &subst {
            s = s.replace(a.as_str(), b.as_str());
        }
        s
    };
    for f in [
        "projects.json",
        "bots/tester/bot.json",
        "bots/tester/SOUL.md",
        "bots/tester/MEMORY.md",
        "bots/tester/istruzioni/README.md",
        "mcp-registry.json",
    ] {
        let a = line_up(std::fs::read(seeded.join(f)).unwrap());
        let b = String::from_utf8(std::fs::read(ui.join(f)).unwrap()).unwrap();
        assert_eq!(a, b, "{f} differs from what the UI writes");
    }

    // The Swift projects untouched, the new one appended; every file decodes.
    assert_eq!(&seeded_projects.projects[..3], &swift_before.projects[..]);
    assert_eq!(seeded_projects.projects[3].name, "Delta");
    let v = verify::verify_data_dir(&seeded);
    assert!(v.ok, "{v:?}");
    assert_eq!((v.counts.projects, v.counts.bots), (4, 1));
    let _ = std::fs::remove_dir_all(Path::new(ROOTS).join("t20a-delta"));
}

#[cfg(unix)]
/// Review findings: a registry that cannot be written does not stop the seed (as `create_bot`), a
/// non-writable folder is refused by the dry run too, a manifest error never creates the data folder,
/// a bare folder works in `enabledAreas`, a repeated area counts once, dry-run folders skip taken ones.
#[test]
fn review_edge_cases() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = common::tmp();
    std::fs::create_dir_all(tmp.path().join("repo")).unwrap();
    let manifest = tmp.path().join("seed.json");
    let write =
        |m: serde_json::Value| std::fs::write(&manifest, serde_json::to_vec(&m).unwrap()).unwrap();

    // A newer mcp-registry.json: both bots created, without a record, like «+ New bot».
    let data = tmp.path().join("newer-registry");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("mcp-registry.json"), "{\"version\":99}").unwrap();
    write(serde_json::json!({"bots":[
        {"name":"One","platform":"claude","mode":"ask","enabledAreas":[]},
        {"name":"Two","platform":"claude","mode":"ask","enabledAreas":[]}]}));
    let (r, code) = run(&manifest, false, &env_for(tmp.path(), &data));
    assert_eq!(code, 0, "{r:?}");
    assert!(r
        .bots
        .iter()
        .all(|b| b.status == Status::Created && b.id.is_some()));
    assert_eq!(
        std::fs::read_to_string(data.join("mcp-registry.json")).unwrap(),
        "{\"version\":99}"
    );

    // A folder that cannot be written: dry run and real run both refuse.
    let ro = tmp.path().join("read-only");
    std::fs::create_dir_all(&ro).unwrap();
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
    for dry in [true, false] {
        let (r, code) = run(&manifest, dry, &env_for(tmp.path(), &ro));
        assert_eq!(code, 1, "dry {dry}: {r:?}");
        assert!(r.errors[0].contains("is not writable"), "{r:?}");
    }
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
    let ro_child = ro.join("sub");
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
    assert!(!data_dir::check(&env_for(tmp.path(), &ro_child), &FakeProbe::quiet()).writable);
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();

    // A manifest error: the isolated data folder is not even created.
    let fresh = tmp.path().join("fresh");
    write(serde_json::json!({"areas":[{"name":"A","folder":"nope"}]}));
    assert_eq!(run(&manifest, false, &env_for(tmp.path(), &fresh)).1, 1);
    assert!(!fresh.exists());

    // A bare folder in enabledAreas, and the same area three times: one id.
    let data = tmp.path().join("bare");
    write(serde_json::json!({"areas":[{"name":"A","folder":"repo"}],
        "bots":[{"name":"B","platform":"claude","mode":"ask","enabledAreas":["repo","A","./repo/"]}]}));
    let (r, code) = run(&manifest, false, &env_for(tmp.path(), &data));
    assert_eq!(code, 0, "{r:?}");
    let c = &store_on(&data).list()[0].1;
    assert_eq!(c.enabled_projects, vec![r.areas[0].id.clone().unwrap()]);
    assert_eq!(run(&manifest, false, &env_for(tmp.path(), &data)).1, 0);

    // Dry-run folders: `dev-2` is taken on disk, two new names slug to `dev`.
    std::fs::create_dir_all(data.join("bots/dev-2")).unwrap();
    std::fs::create_dir_all(data.join("bots/dev")).unwrap();
    write(serde_json::json!({"bots":[
        {"name":"Dev","platform":"claude","mode":"ask","enabledAreas":[]},
        {"name":"Dev!","platform":"claude","mode":"ask","enabledAreas":[]}]}));
    let (dry, _) = run(&manifest, true, &env_for(tmp.path(), &data));
    let (real, code) = run(&manifest, false, &env_for(tmp.path(), &data));
    assert_eq!(code, 0, "{real:?}");
    let folders = |r: &SeedReport| r.bots.iter().map(|b| b.folder.clone()).collect::<Vec<_>>();
    assert_eq!(folders(&dry), vec!["dev-3", "dev-4"]);
    assert_eq!(folders(&dry), folders(&real));
}

#[test]
fn arguments_and_names() {
    let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        seed::parse_args(&a(&["bin", "--seed", "m.json"])),
        Ok(("m.json".into(), false))
    );
    assert_eq!(
        seed::parse_args(&a(&["bin", "--dry-run", "--import", "m.json"])),
        Ok(("m.json".into(), true))
    );
    assert_eq!(
        seed::parse_args(&a(&["bin", "--import=m.json", "--dry-run"])),
        Ok(("m.json".into(), true))
    );
    assert!(seed::parse_args(&a(&["bin", "--seed"])).is_err());
    assert!(seed::parse_args(&a(&["bin", "--seed", "--dry-run"])).is_err());
    assert!(seed::is_seed_flag("--seed") && seed::is_seed_flag("--import=x"));
    assert!(!seed::is_seed_flag("--seeds"));
    assert_eq!(seed::parse_platform("claude"), Some(Provider::Claude));
    assert_eq!(seed::parse_platform("Qwen Code"), Some(Provider::Qwen));
    assert_eq!(seed::parse_platform("gpt"), None);
    assert_eq!(
        seed::parse_mode("acceptEdits"),
        Some(PermissionMode::AcceptEdits)
    );
    assert_eq!(
        seed::parse_mode("Approve for me"),
        Some(PermissionMode::ApproveForMe)
    );
    assert_eq!(
        seed::parse_mode("full-access"),
        Some(PermissionMode::FullAccess)
    );
    assert_eq!(seed::parse_mode("yolo"), None);
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let target = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &target);
        } else {
            std::fs::copy(e.path(), target).unwrap();
        }
    }
}
