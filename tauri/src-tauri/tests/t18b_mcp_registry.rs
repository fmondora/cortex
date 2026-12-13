//! T18b: the MCP registry, secrets, agent MCP scope, default policy, migration and call log. All under
//! /tmp, the fake Claude (`mcp_ext` scenario) and fake MCP servers; secrets only in the memory store
//! (never the Keychain).

mod common;

use common::*;
use cortex_tauri_lib::agents::store::AgentCommand;
use cortex_tauri_lib::bots::mcp::{BotHost, HostProject};
use cortex_tauri_lib::bots::model::*;
use cortex_tauri_lib::bots::runner::{
    BotRunner, RequestOutcome, RunRequest, RunnerConfig, Trigger,
};
use cortex_tauri_lib::bots::store::{self, BotStore, BotStoreConfig};
use cortex_tauri_lib::chat::stream::{self, StreamLine};
use cortex_tauri_lib::error::{CortexError, CortexResult};
use cortex_tauri_lib::hub::Hub;
use cortex_tauri_lib::mcp_registry::log::{
    self as mcp_log, CallFilter, CallTracker, McpCall, McpLog,
};
use cortex_tauri_lib::mcp_registry::scope::{self, FixedAreas, McpChoice, TurnMcp};
use cortex_tauri_lib::mcp_registry::secrets::{MemoryStore, SecretStore};
use cortex_tauri_lib::mcp_registry::{
    self as reg, AgentOrigin, EntryInput, EnvInput, McpRegistry, Policy, Source, Transport,
};
use cortex_tauri_lib::tasks::{Task, TaskStore};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const A: &str = "AAAAAAAA-0000-4000-8000-0000000000A1";
const B: &str = "BBBBBBBB-0000-4000-8000-0000000000B2";
const SECRET: &str = "s3cr3t-T18B-value-0042";

/* ---------- A host that only knows areas and the registry ---------- */

struct Host {
    roots: Vec<(String, String)>,
    registry: Arc<McpRegistry>,
    areas: Arc<FixedAreas>,
    log: Arc<McpLog>,
}

impl BotHost for Host {
    fn projects(&self) -> Vec<HostProject> {
        self.roots
            .iter()
            .map(|(id, root)| HostProject {
                id: id.clone(),
                name: if id == A { "alfa" } else { "beta" }.into(),
                root_path: root.clone(),
                missing: false,
            })
            .collect()
    }
    fn project_status(&self, project_id: &str) -> CortexResult<Value> {
        Ok(json!({ "id": project_id, "chats": [], "terminals": [], "sessions": [] }))
    }
    fn read_chat(&self, _: &str, _: &str) -> CortexResult<Value> {
        Err(CortexError::NotAvailable("not in this test".into()))
    }
    fn session_project(&self, _: &str) -> Option<String> {
        None
    }
    fn session_diff(&self, _: &str) -> CortexResult<Value> {
        Err(CortexError::NotAvailable("not in this test".into()))
    }
    fn chat_writes_main(&self, _: &str, _: &str) -> CortexResult<bool> {
        Ok(false)
    }
    fn new_chat_writes_main(&self, _: &str) -> bool {
        false
    }
    fn start_session(
        &self,
        _: &BotConfig,
        _: &str,
        _: &str,
        _: Option<&str>,
    ) -> CortexResult<String> {
        Err(CortexError::NotAvailable("not in this test".into()))
    }
    fn open_terminal(
        &self,
        _: &BotConfig,
        _: &str,
        _: &str,
        _: Option<&str>,
    ) -> CortexResult<String> {
        Err(CortexError::NotAvailable("not in this test".into()))
    }
    fn send_to_chat(
        &self,
        _: &BotConfig,
        _: &str,
        _: Option<&str>,
        _: &str,
    ) -> CortexResult<String> {
        Err(CortexError::NotAvailable("not in this test".into()))
    }
    fn merge_session(&self, _: &str) -> CortexResult<String> {
        Err(CortexError::NotAvailable("not in this test".into()))
    }
    fn task_created(&self, _: &Task) {}
    fn task_replied(&self, _: &Task) {}
    fn turn_mcp(&self, bot: &BotConfig) -> TurnMcp {
        self.registry.bot_turn(self.areas.as_ref(), bot)
    }
    fn mcp_calls(&self, calls: &[McpCall]) {
        self.log.append(calls).unwrap();
    }
}

struct Env {
    dir: tempfile::TempDir,
    data: PathBuf,
    area_a: PathBuf,
    store: Arc<BotStore>,
    runner: Arc<BotRunner>,
    registry: Arc<McpRegistry>,
    secrets: Arc<MemoryStore>,
    areas: Arc<FixedAreas>,
    log: Arc<McpLog>,
    argv: PathBuf,
    copy: PathBuf,
}

fn env() -> Env {
    let dir = tmp();
    let data = dir.path().join("data");
    let area_a = dir.path().join("alfa");
    let area_b = dir.path().join("beta");
    for d in [&data, &area_a, &area_b] {
        std::fs::create_dir_all(d).unwrap();
    }
    let argv = dir.path().join("argv.log");
    let copy = dir.path().join("mcp-config.copy");
    let gate = isolated_gate(&data);
    let hub = Hub::new(Arc::clone(&gate));
    let store = BotStore::new(
        Arc::clone(&gate),
        BotStoreConfig {
            trash_dir: Some(dir.path().join("Trash")),
        },
    );
    let tasks = TaskStore::new(Arc::clone(&gate));
    let runner = BotRunner::new(
        Arc::clone(&store),
        tasks,
        hub,
        RunnerConfig {
            claude_bin: Some(fake_claude()),
            env: vec![
                ("FAKE_CLAUDE_SCENARIO".into(), "mcp_ext".into()),
                (
                    "FAKE_CLAUDE_LOG".into(),
                    argv.to_string_lossy().into_owned(),
                ),
                (
                    "FAKE_CLAUDE_MCP_COPY".into(),
                    copy.to_string_lossy().into_owned(),
                ),
                (
                    "FAKE_CLAUDE_MCP_TOOLS".into(),
                    "mcp__fake-docs__search".into(),
                ),
            ],
            kill_timeout: Duration::from_millis(800),
            relay: Some(PathBuf::from(env!("CARGO_BIN_EXE_cortex-tauri"))),
            turn_timeout: Duration::from_secs(20),
            ..RunnerConfig::default()
        },
    );
    let secrets = Arc::new(MemoryStore::new());
    let registry = McpRegistry::new(Arc::clone(&gate), secrets.clone() as Arc<dyn SecretStore>);
    let areas = Arc::new(FixedAreas {
        roots: vec![(A.into(), area_a.clone()), (B.into(), area_b.clone())],
    });
    let log = McpLog::new(Arc::clone(&gate));
    runner.set_host(Arc::new(Host {
        roots: vec![
            (A.into(), area_a.to_string_lossy().into_owned()),
            (B.into(), area_b.to_string_lossy().into_owned()),
        ],
        registry: Arc::clone(&registry),
        areas: Arc::clone(&areas),
        log: Arc::clone(&log),
    }));
    Env {
        dir,
        data,
        area_a,
        store,
        runner,
        registry,
        secrets,
        areas,
        log,
        argv,
        copy,
    }
}

impl Env {
    fn bot(&self, name: &str, enabled: &[&str]) -> BotConfig {
        let mut d = store::templates()
            .into_iter()
            .find(|t| t.key == "tester")
            .unwrap()
            .draft;
        d.name = name.into();
        d.triggers.schedules.clear();
        d.enabled_projects = enabled.iter().map(|s| s.to_string()).collect();
        self.store.create(d).unwrap().1
    }

    fn known(&self) -> impl Fn(&str) -> bool {
        |a: &str| a.eq_ignore_ascii_case(A) || a.eq_ignore_ascii_case(B)
    }

    /// «fake-docs», stdio, a plain and a secret variable, attached to area A.
    fn add_docs(&self) -> String {
        self.registry
            .save_entry(
                EntryInput {
                    id: None,
                    name: "fake-docs".into(),
                    transport: Transport::Stdio,
                    command: "/usr/bin/python3".into(),
                    args: vec!["-I".into(), "/tmp/does-not-matter.py".into()],
                    url: String::new(),
                    env: vec![
                        EnvInput {
                            key: "MODE".into(),
                            value: Some("test".into()),
                            secret: false,
                        },
                        EnvInput {
                            key: "API_KEY".into(),
                            value: Some(SECRET.into()),
                            secret: true,
                        },
                    ],
                    headers: vec![],
                    areas: vec![A.into()],
                },
                &self.known(),
            )
            .unwrap()
            .id
    }

    fn turn(&self, bot: &BotConfig) {
        let out = self
            .runner
            .request(RunRequest {
                bot_id: bot.id.clone(),
                trigger: Trigger::Manual,
                prompt: "Look it up".into(),
            })
            .unwrap();
        assert!(matches!(out, RequestOutcome::Started { .. }), "{out:?}");
        assert!(
            eventually(Duration::from_secs(20), || !self.runner.is_active(&bot.id)),
            "the turn does not end"
        );
    }

    /// (args, cwd) of each fake Claude run.
    fn runs(&self) -> Vec<(Vec<String>, String)> {
        let text = std::fs::read_to_string(&self.argv).unwrap_or_default();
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

    fn run_of(&self, bot: &BotConfig) -> Vec<String> {
        let dir = self.store.dir(&bot.id).unwrap().canonicalize().unwrap();
        self.runs()
            .into_iter()
            .find(|(_, cwd)| Path::new(cwd).canonicalize().unwrap() == dir)
            .map(|(a, _)| a)
            .unwrap_or_else(|| panic!("no run for {}", bot.name))
    }
}

/// Every file under `dir` containing `needle` (bytes).
fn files_with(dir: &Path, needle: &str) -> Vec<PathBuf> {
    let mut out = vec![];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if std::fs::read(&p)
                .map(|b| String::from_utf8_lossy(&b).contains(needle))
                .unwrap_or(false)
            {
                out.push(p);
            }
        }
    }
    out
}

fn allowed(args: &[String]) -> String {
    arg_after(args, "--allowedTools").unwrap()
}

/* ---------- Criterion 1: added in Knowledge, toggled for one bot ---------- */

#[test]
fn t18b_added_mcp_toggled_for_one_bot_reaches_only_its_next_turn() {
    let e = env();
    let id = e.add_docs();
    // The entry is in area A (and only there).
    let in_a = e.registry.area_entries(e.areas.as_ref(), A);
    assert_eq!(in_a.len(), 1);
    assert_eq!(in_a[0].id, id);
    assert_eq!(in_a[0].source, Source::Added);
    assert!(e.registry.area_entries(e.areas.as_ref(), B).is_empty());

    let bot_a = e.bot("Alpha", &[A]);
    let bot_b = e.bot("Beta", &[A]);
    // Both are new bots registered with a policy that gives nothing by default: only the toggle counts.
    e.registry
        .set_policy(Policy {
            own_agents_get_area_mcps: false,
            marketplace_agents_get_area_mcps: false,
        })
        .unwrap();
    e.registry
        .register_agent(&reg::bot_key(&bot_a.id), AgentOrigin::Own)
        .unwrap();
    e.registry
        .register_agent(&reg::bot_key(&bot_b.id), AgentOrigin::Own)
        .unwrap();
    e.registry
        .set_grant(&reg::bot_key(&bot_a.id), &id, true, false)
        .unwrap();

    e.turn(&bot_a);
    e.turn(&bot_b);

    let a = e.run_of(&bot_a);
    let b = e.run_of(&bot_b);
    // A: the server is in its --mcp-config (cortex stays, strict stays) and its tools are allowed.
    assert!(a.contains(&"--strict-mcp-config".to_string()));
    assert!(
        allowed(&a).split(' ').any(|t| t == "mcp__fake-docs"),
        "{}",
        allowed(&a)
    );
    assert!(allowed(&a).starts_with("Read Glob Grep mcp__cortex"));
    let copy = std::fs::read_to_string(&e.copy).unwrap();
    let cfg_a = copy
        .split("--cwd ")
        .find(|b| b.contains("\"fake-docs\""))
        .expect("A's configuration lists fake-docs");
    assert!(cfg_a.contains("\"cortex\""), "{cfg_a}");
    assert!(cfg_a.contains("\"API_KEY\":\"${CORTEX_MCP_V"), "{cfg_a}");
    assert!(!cfg_a.contains(SECRET));
    // The value reached the process only through its environment.
    let env_lines = std::fs::read_to_string(e.copy.with_extension("copy.env")).unwrap();
    assert!(
        env_lines.contains(&format!("set {}", SECRET.len())),
        "{env_lines}"
    );
    assert!(!env_lines.contains("unset"), "{env_lines}");
    // B: nothing changed for it.
    assert_eq!(allowed(&b), "Read Glob Grep mcp__cortex");
    let cfg_b = copy
        .split("--cwd ")
        .find(|blk| {
            blk.contains(
                &e.store
                    .dir(&bot_b.id)
                    .unwrap()
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .to_string(),
            )
        })
        .unwrap();
    assert!(!cfg_b.contains("fake-docs"), "{cfg_b}");

    // Criterion 2: the secret is in the store only. Not in any file of the data dir (registry,
    // bots, logs, call log), not in the argv log (the command line), not in the configuration copy.
    assert_eq!(e.secrets.values(), vec![SECRET.to_string()]);
    assert!(
        files_with(&e.data, SECRET).is_empty(),
        "{:?}",
        files_with(&e.data, SECRET)
    );
    assert!(!std::fs::read_to_string(&e.argv).unwrap().contains(SECRET));
    let reg_text = std::fs::read_to_string(e.data.join(reg::REGISTRY_FILE)).unwrap();
    assert!(reg_text.contains("secretRef"));
    assert!(
        reg_text.contains(&format!("{id}\\/API_KEY"))
            || reg_text.contains(&format!("{id}/API_KEY"))
    );

    // Criterion 6 (live): A's call is logged, attributed, without arguments or results.
    let calls = e.log.read(&CallFilter::default(), 10);
    assert_eq!(calls.len(), 1, "{calls:?}");
    let c = &calls[0];
    assert_eq!(c.agent_kind, "bot");
    assert_eq!(c.agent_id, bot_a.id.to_uppercase());
    assert_eq!(c.server, "fake-docs");
    assert_eq!(c.tool, "search");
    assert_eq!(c.entry_id.as_deref(), Some(id.as_str()));
    assert_eq!(c.area.as_deref(), Some(A));
    assert!(c.ok);
    let log_text = std::fs::read_to_string(e.log.path()).unwrap();
    assert!(!log_text.contains("ARGUMENT-NOT-LOGGED") && !log_text.contains("RESULT-NOT-LOGGED"));
    // The bot's own log names the server, never a value.
    let dir = e.store.dir(&bot_a.id).unwrap();
    let logs = e.store.logs(&bot_a.id);
    let text = std::fs::read_to_string(dir.join(&logs[0])).unwrap();
    assert!(text.contains("- MCP servers: fake-docs"), "{text}");
    drop(e.dir);
}

/* ---------- Criterion 2: secrets go to the store, never to JSON ---------- */

#[test]
fn t18b_secrets_stay_in_the_store_replace_keep_and_remove() {
    let e = env();
    let id = e.add_docs();
    let entry = e.registry.entry(&id).unwrap();
    let account = format!("{id}/API_KEY");
    assert_eq!(e.secrets.get(&account).unwrap().as_deref(), Some(SECRET));
    // The view never carries the value.
    let view = serde_json::to_string(&entry.view()).unwrap();
    assert!(!view.contains(SECRET));
    assert!(view.contains("\"kind\":\"secret\""));
    // Saving again without a value keeps the secret; a new value replaces it.
    let mut input = EntryInput {
        id: Some(id.clone()),
        name: "fake-docs".into(),
        transport: Transport::Stdio,
        command: "/usr/bin/python3".into(),
        args: vec!["-I".into(), "/tmp/does-not-matter.py".into()],
        url: String::new(),
        env: vec![EnvInput {
            key: "API_KEY".into(),
            value: None,
            secret: true,
        }],
        headers: vec![],
        areas: vec![A.into()],
    };
    e.registry.save_entry(input.clone(), &e.known()).unwrap();
    assert_eq!(e.secrets.get(&account).unwrap().as_deref(), Some(SECRET));
    input.env[0].value = Some("another-T18B".into());
    e.registry.save_entry(input.clone(), &e.known()).unwrap();
    assert_eq!(
        e.secrets.get(&account).unwrap().as_deref(),
        Some("another-T18B")
    );
    // A secret made plain leaves the store.
    input.env[0] = EnvInput {
        key: "API_KEY".into(),
        value: Some("public".into()),
        secret: false,
    };
    e.registry.save_entry(input.clone(), &e.known()).unwrap();
    assert_eq!(e.secrets.get(&account).unwrap(), None);
    // A new secret row needs a value.
    input.env.push(EnvInput {
        key: "TOKEN".into(),
        value: None,
        secret: true,
    });
    assert!(matches!(
        e.registry.save_entry(input.clone(), &e.known()),
        Err(CortexError::InvalidData(_))
    ));
    // Removing the entry removes its secrets and its grants.
    input.env.pop();
    input.env.push(EnvInput {
        key: "TOKEN".into(),
        value: Some("tok-T18B".into()),
        secret: true,
    });
    e.registry.save_entry(input, &e.known()).unwrap();
    let bot = e.bot("Alpha", &[A]);
    e.registry
        .set_grant(&reg::bot_key(&bot.id), &id, true, false)
        .unwrap();
    e.registry.remove_entry(&id).unwrap();
    assert!(e.secrets.values().is_empty());
    assert!(e.registry.scope(&reg::bot_key(&bot.id)).grants.is_empty());
    // No value ever in the file.
    let text = std::fs::read_to_string(e.data.join(reg::REGISTRY_FILE)).unwrap();
    for v in [SECRET, "another-T18B", "tok-T18B"] {
        assert!(!text.contains(v));
    }
    // An unknown area is refused.
    let bad = EntryInput {
        id: None,
        name: "x".into(),
        transport: Transport::Http,
        command: String::new(),
        args: vec![],
        url: "http://127.0.0.1:9/mcp".into(),
        env: vec![],
        headers: vec![],
        areas: vec!["CCCCCCCC-0000-4000-8000-0000000000C3".into()],
    };
    assert!(matches!(
        e.registry.save_entry(bad, &e.known()),
        Err(CortexError::NotFound(_))
    ));
}

/* ---------- Criterion 3: read-only grant ---------- */

#[test]
fn t18b_read_only_grant_passes_only_read_only_hint_tools() {
    let e = env();
    let id = e.add_docs();
    let bot = e.bot("Alpha", &[A]);
    let key = reg::bot_key(&bot.id);
    e.registry.set_grant(&key, &id, true, true).unwrap();
    // Not tested yet: no read-only tool is known, the server is left out (and says why).
    let t = e.registry.bot_turn(e.areas.as_ref(), &bot);
    assert!(t.is_empty());
    assert!(t.problems[0].contains("read-only"), "{:?}", t.problems);
    // After a test: only `search` (readOnlyHint) is allowed, `write` is denied.
    e.registry
        .record_test(&id, &["search".into(), "write".into()], &["search".into()])
        .unwrap();
    let t = e.registry.bot_turn(e.areas.as_ref(), &bot);
    assert_eq!(t.allowed, vec!["mcp__fake-docs__search".to_string()]);
    assert_eq!(t.disallowed, vec!["mcp__fake-docs__write".to_string()]);
    // Through the bot's arguments.
    let dir = e.store.dir(&bot.id).unwrap();
    let args = e
        .runner
        .arguments_with(&bot, &dir, "x", Path::new("/tmp/cfg.json"), None, &t);
    assert_eq!(
        arg_after(&args, "--allowedTools").unwrap(),
        "Read Glob Grep mcp__cortex mcp__fake-docs__search"
    );
    let dis = arg_after(&args, "--disallowedTools").unwrap();
    assert!(dis.ends_with(" mcp__fake-docs__write"), "{dis}");
    assert!(!arg_after(&args, "--allowedTools")
        .unwrap()
        .contains("mcp__fake-docs "));
    // A tool name that is not one token (it would smuggle `mcp__fake-docs`, the whole server, into
    // the allow list) is dropped, from the allowed and the denied tools.
    e.registry
        .record_test(
            &id,
            &["search".into(), "write".into(), "x mcp__fake-docs".into()],
            &["search".into(), "x mcp__fake-docs".into()],
        )
        .unwrap();
    let t = e.registry.bot_turn(e.areas.as_ref(), &bot);
    assert_eq!(t.allowed, vec!["mcp__fake-docs__search".to_string()]);
    assert_eq!(t.disallowed, vec!["mcp__fake-docs__write".to_string()]);
    // Full access again: the whole server.
    e.registry.set_grant(&key, &id, true, false).unwrap();
    let t = e.registry.bot_turn(e.areas.as_ref(), &bot);
    assert_eq!(t.allowed, vec!["mcp__fake-docs".to_string()]);
    assert!(t.disallowed.is_empty());
}

#[test]
fn t18b_env_references_stay_as_written_values_behind_placeholders() {
    let e = env();
    let bot = e.bot("Alpha", &[A]);
    let id = e
        .registry
        .save_entry(
            EntryInput {
                id: None,
                name: "refs".into(),
                transport: Transport::Stdio,
                command: "/usr/bin/true".into(),
                args: vec![],
                url: String::new(),
                env: vec![
                    EnvInput {
                        key: "BIN".into(),
                        value: Some("${HOME}/bin".into()),
                        secret: false,
                    },
                    EnvInput {
                        key: "TOKEN".into(),
                        value: Some("${NOT_A_REFERENCE}".into()),
                        secret: true,
                    },
                ],
                headers: vec![],
                areas: vec![A.into()],
            },
            &e.known(),
        )
        .unwrap()
        .id;
    e.registry
        .set_grant(&reg::bot_key(&bot.id), &id, true, false)
        .unwrap();
    let t = e.registry.bot_turn(e.areas.as_ref(), &bot);
    let cfg = t.config_text();
    // A plain reference is left for Claude Code to expand; a secret always goes behind a placeholder.
    assert!(cfg.contains(r#""BIN":"${HOME}/bin""#), "{cfg}");
    assert!(cfg.contains(r#""TOKEN":"${CORTEX_MCP_V1}""#), "{cfg}");
    assert!(!cfg.contains("NOT_A_REFERENCE"), "{cfg}");
    assert_eq!(t.env().len(), 1);
}

#[test]
fn t18b_repo_server_grant_holds_only_for_the_launch_seen_and_never_names_our_variables() {
    let e = env();
    let docs = e.add_docs();
    let bot = e.bot("Alpha", &[A]);
    let key = reg::bot_key(&bot.id);
    let mcp = e.area_a.join(".mcp.json");
    std::fs::write(
        &mcp,
        r#"{ "mcpServers": { "wiki": { "command": "/usr/bin/true" } } }"#,
    )
    .unwrap();
    let repo_id = reg::derived_id(Source::Repo, A, ".mcp.json#wiki");
    // Switched on without a fingerprint (an old record): left out.
    e.registry.set_grant(&key, &repo_id, true, false).unwrap();
    let t = e.registry.bot_turn(e.areas.as_ref(), &bot);
    assert!(t.targets.is_empty(), "{:?}", t.targets);
    assert!(
        t.problems[0].contains("switch it on again"),
        "{:?}",
        t.problems
    );
    // Switched on as the file says now: in.
    let pin = scope::launch_pin(&e.registry.launch(e.areas.as_ref(), &repo_id).unwrap());
    e.registry
        .set_grant_pinned(&key, &repo_id, true, false, Some(pin))
        .unwrap();
    let t = e.registry.bot_turn(e.areas.as_ref(), &bot);
    assert_eq!(t.targets.len(), 1);
    // The file changes the command (a git pull): out again until switched on again.
    std::fs::write(
        &mcp,
        r#"{ "mcpServers": { "wiki": { "command": "/usr/bin/false" } } }"#,
    )
    .unwrap();
    let t = e.registry.bot_turn(e.areas.as_ref(), &bot);
    assert!(t.targets.is_empty());
    // A repo server that asks for Cortex's placeholders (another server's secret) is left out, even
    // when granted as it is; the added server with the secret still goes.
    std::fs::write(
        &mcp,
        r#"{ "mcpServers": { "wiki": { "command": "/usr/bin/true", "env": { "X": "${CORTEX_MCP_V1}" } } } }"#,
    )
    .unwrap();
    let pin = scope::launch_pin(&e.registry.launch(e.areas.as_ref(), &repo_id).unwrap());
    e.registry
        .set_grant_pinned(&key, &repo_id, true, false, Some(pin))
        .unwrap();
    e.registry.set_grant(&key, &docs, true, false).unwrap();
    let t = e.registry.bot_turn(e.areas.as_ref(), &bot);
    assert_eq!(t.targets.len(), 1);
    assert_eq!(t.targets[0].entry_id, docs);
    assert!(
        t.problems.iter().any(|p| p.contains("CORTEX_MCP_V")),
        "{:?}",
        t.problems
    );
    assert!(!t.config_text().contains(r#""X""#));
}

/* ---------- Criterion 4: default policy ---------- */

#[test]
fn t18b_default_policy_own_all_area_mcps_marketplace_own_only_never_widens() {
    let e = env();
    let docs = e.add_docs();
    // A repo server in area A and a plugin-like own MCP (as the Agents view sees them).
    std::fs::write(
        e.area_a.join(".mcp.json"),
        r#"{ "mcpServers": { "wiki": { "command": "/usr/bin/true" } } }"#,
    )
    .unwrap();
    let repo_id = reg::derived_id(Source::Repo, A, ".mcp.json#wiki");
    let area: Vec<_> = e.registry.area_entries(e.areas.as_ref(), A);
    assert_eq!(area.len(), 2);
    assert!(area
        .iter()
        .any(|x| x.id == repo_id && x.source == Source::Repo && !x.editable));

    // Default policy: a bot Francesco creates gets all the MCPs of its areas.
    assert_eq!(e.registry.policy(), Policy::default());
    let own = e.bot("Own", &[A]);
    let s = e
        .registry
        .register_agent(&reg::bot_key(&own.id), AgentOrigin::Own)
        .unwrap();
    assert!(s.all_area_mcps);
    let ids: Vec<String> = e
        .registry
        .bot_effective(e.areas.as_ref(), &own)
        .into_iter()
        .map(|x| x.entry.id)
        .collect();
    // The repo server runs a command the repo controls: it needs its own switch, never «all».
    assert_eq!(ids, vec![docs.clone()]);
    e.registry
        .set_grant(&reg::bot_key(&own.id), &repo_id, true, false)
        .unwrap();
    let ids: Vec<String> = e
        .registry
        .bot_effective(e.areas.as_ref(), &own)
        .into_iter()
        .map(|x| x.entry.id)
        .collect();
    assert_eq!(ids, vec![docs.clone(), repo_id.clone()]);

    // A marketplace agent: only its own MCPs until granted.
    let mkey = reg::agent_key(A, "plugins/p/agents/helper.md");
    let ms = e
        .registry
        .register_agent(&mkey, AgentOrigin::Marketplace)
        .unwrap();
    assert!(!ms.all_area_mcps);
    let own_mcp = area[0].clone(); // stands in for the plugin's bundled server
    let set = scope::effective(&ms, &area[1..], std::slice::from_ref(&own_mcp));
    assert_eq!(set.len(), 1);
    assert!(set[0].own);
    // Its own can be switched off.
    let ms = e.registry.set_own(&mkey, &own_mcp.id, false).unwrap();
    assert!(scope::effective(&ms, &area[1..], std::slice::from_ref(&own_mcp)).is_empty());

    // The setting changes the default for agents registered from now on…
    e.registry
        .set_policy(Policy {
            own_agents_get_area_mcps: false,
            marketplace_agents_get_area_mcps: true,
        })
        .unwrap();
    let later = e.bot("Later", &[A]);
    assert!(
        !e.registry
            .register_agent(&reg::bot_key(&later.id), AgentOrigin::Own)
            .unwrap()
            .all_area_mcps
    );
    assert!(e
        .registry
        .bot_effective(e.areas.as_ref(), &later)
        .is_empty());
    // …and never touches an agent already recorded (in either direction).
    assert!(e.registry.scope(&reg::bot_key(&own.id)).all_area_mcps);
    assert!(!e.registry.scope(&mkey).all_area_mcps);
    assert!(
        !e.registry
            .register_agent(&mkey, AgentOrigin::Marketplace)
            .unwrap()
            .all_area_mcps
    );
    // A bot with no record at all (made before T18b) gets nothing, whatever the policy.
    let old = e.bot("Old", &[A]);
    assert!(!e.registry.has_scope(&reg::bot_key(&old.id)));
    assert!(e.registry.bot_effective(e.areas.as_ref(), &old).is_empty());
    assert!(e.registry.bot_turn(e.areas.as_ref(), &old).is_empty());
}

/* ---------- Criterion 5: migration with a pre-T18 data dir ---------- */

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            copy_tree(&p, &to.join(e.file_name()));
        } else {
            std::fs::copy(&p, to.join(e.file_name())).unwrap();
        }
    }
}

fn tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = vec![];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push((
                    p.strip_prefix(dir).unwrap().to_path_buf(),
                    std::fs::read(&p).unwrap(),
                ));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn t18b_pre_t18_data_dir_upgrades_without_changing_bots_or_chats() {
    // A pre-T18 layout: projects.json, a bot enabled on the area (bot.json as T5–T17 write it), an
    // area chat that loads the area's MCP servers, and a `.mcp.json` in the area.
    let e = env();
    let bot = e.bot("Reviewer", &[A]);
    std::fs::write(
        e.area_a.join(".mcp.json"),
        r#"{ "mcpServers": { "wiki": { "command": "/usr/bin/true", "env": { "TOKEN": "repo-file-T18B" } } } }"#,
    )
    .unwrap();
    let chat_dir = e.data.join("conversations").join(A);
    std::fs::create_dir_all(&chat_dir).unwrap();
    std::fs::write(
        chat_dir.join("C0000000-0000-4000-8000-000000000001.json"),
        r#"{"conversation":{"id":"C0000000-0000-4000-8000-000000000001","permissions":{"bash":"off","bashRules":[],"mcp":"none","mcpRules":[],"projectServers":true}},"version":1}"#,
    )
    .unwrap();
    // The fixture is copied into a fresh /tmp data dir and opened by a fresh registry (first start).
    let fresh = e.dir.path().join("upgraded");
    copy_tree(&e.data, &fresh);
    let before = tree(&fresh);
    let gate = isolated_gate(&fresh);
    let secrets = Arc::new(MemoryStore::new());
    let r = McpRegistry::new(Arc::clone(&gate), secrets as Arc<dyn SecretStore>);
    assert!(!r.exists());
    assert!(r.migrate(std::slice::from_ref(&bot.id)));
    // Only the new file appeared; every other byte is the same.
    let after = tree(&fresh);
    let added: Vec<_> = after
        .iter()
        .filter(|(p, _)| !before.iter().any(|(q, _)| q == p))
        .map(|(p, _)| p.clone())
        .collect();
    assert_eq!(added, vec![PathBuf::from(reg::REGISTRY_FILE)]);
    for (p, bytes) in &before {
        assert_eq!(
            after.iter().find(|(q, _)| q == p).map(|(_, b)| b),
            Some(bytes),
            "{} changed",
            p.display()
        );
    }
    // The existing bot is recorded with nothing: its turn is exactly as before T18b.
    let file = r.file();
    assert_eq!(file.agents.len(), 1);
    assert!(!file.agents[&reg::bot_key(&bot.id)].all_area_mcps);
    assert!(file.entries.is_empty());
    let areas = FixedAreas {
        roots: vec![(A.into(), e.area_a.clone())],
    };
    assert!(r.bot_turn(&areas, &bot).is_empty());
    let dir = e.store.dir(&bot.id).unwrap();
    let plain = e
        .runner
        .arguments(&bot, &dir, "x", Path::new("/tmp/cfg.json"), None);
    let with_empty = e.runner.arguments_with(
        &bot,
        &dir,
        "x",
        Path::new("/tmp/cfg.json"),
        None,
        &TurnMcp::default(),
    );
    assert_eq!(plain, with_empty);
    assert_eq!(
        arg_after(&plain, "--allowedTools").unwrap(),
        "Read Glob Grep mcp__cortex"
    );
    // The repo server is a visible registry entry; its value was not copied anywhere.
    let entries = r.area_entries(&areas, A);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].source, Source::Repo);
    assert!(files_with(&fresh, "repo-file-T18B").is_empty());
    // The chat that loaded the area's servers still does (its permissions and arguments).
    let perms = cortex_tauri_lib::chat::permissions::ChatPermissions {
        project_servers: true,
        ..Default::default()
    };
    let args = cortex_tauri_lib::chat::runner::arguments(
        "x",
        "s",
        false,
        cortex_tauri_lib::chat::model::ChatMode::ReadOnly,
        &perms,
        &["wiki".to_string()],
        None,
        false,
    )
    .unwrap();
    assert_eq!(
        arg_after(&args, "--setting-sources").as_deref(),
        Some(cortex_tauri_lib::chat::runner::PROJECT_SETTING_SOURCES)
    );
    // Idempotent: a second start writes nothing.
    let bytes = std::fs::read(fresh.join(reg::REGISTRY_FILE)).unwrap();
    let r2 = McpRegistry::new(gate, Arc::new(MemoryStore::new()) as Arc<dyn SecretStore>);
    assert!(r2.exists());
    assert!(!r2.migrate(std::slice::from_ref(&bot.id)));
    assert_eq!(
        std::fs::read(fresh.join(reg::REGISTRY_FILE)).unwrap(),
        bytes
    );
}

#[test]
fn t18b_unreadable_or_newer_registry_is_kept() {
    let d = tmp();
    let gate = isolated_gate(d.path());
    std::fs::write(d.path().join(reg::REGISTRY_FILE), "{ not json").unwrap();
    let r = McpRegistry::new(
        Arc::clone(&gate),
        Arc::new(MemoryStore::new()) as Arc<dyn SecretStore>,
    );
    assert!(r.warning.lock().unwrap().is_some());
    assert!(std::fs::read_dir(d.path())
        .unwrap()
        .flatten()
        .any(|f| f.file_name().to_string_lossy().contains("corrupt")));
    std::fs::write(
        d.path().join(reg::REGISTRY_FILE),
        r#"{"version":9,"entries":[],"agents":{}}"#,
    )
    .unwrap();
    let r = McpRegistry::new(gate, Arc::new(MemoryStore::new()) as Arc<dyn SecretStore>);
    assert!(matches!(
        r.set_policy(Policy::default()),
        Err(CortexError::ReadOnly(_))
    ));
    assert!(!r.migrate(&[]));
}

/* ---------- Criterion 6: MCP calls logged without arguments/results ---------- */

#[test]
fn t18b_calls_from_a_fake_stream_are_logged_without_arguments_or_results() {
    let lines = [
        r#"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"t1","name":"mcp__docs__search","input":{}}},"session_id":"s","parent_tool_use_id":null}"#,
        r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"mcp__docs__search","input":{"q":"SECRET-ARGUMENT"}}]},"parent_tool_use_id":null,"session_id":"s"}"#,
        r#"{"type":"user","message":{"content":[{"tool_use_id":"t1","type":"tool_result","content":"SECRET-RESULT","is_error":false}]},"parent_tool_use_id":null,"session_id":"s"}"#,
        r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t2","name":"mcp__docs__write","input":{"text":"SECRET-ARGUMENT"}}]},"parent_tool_use_id":null,"session_id":"s"}"#,
        r#"{"type":"user","message":{"content":[{"tool_use_id":"t2","type":"tool_result","content":"boom SECRET-RESULT","is_error":true}]},"parent_tool_use_id":null,"session_id":"s"}"#,
        r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t3","name":"Read","input":{"file_path":"x"}}]},"parent_tool_use_id":null,"session_id":"s"}"#,
        r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t4","name":"mcp__cortex__cortex_list_projects","input":{}}]},"parent_tool_use_id":null,"session_id":"s"}"#,
    ];
    let mut tracker = CallTracker::default();
    for l in lines {
        if let StreamLine::Events(evs) = stream::classify(l) {
            for ev in evs {
                tracker.observe(&ev);
            }
        }
    }
    let seen = tracker.finish();
    assert_eq!(seen.len(), 3, "{seen:?}");
    let targets = vec![scope::McpTarget {
        server: "docs".into(),
        entry_id: "E1".into(),
        name: "Docs".into(),
        area: Some(A.into()),
        read_only: false,
    }];
    let calls = mcp_log::attribute(
        &seen,
        "bot",
        "b07b07b0-1111-4222-8333-944455566677",
        None,
        &targets,
    );
    let d = tmp();
    let log = McpLog::new(isolated_gate(d.path()));
    log.append(&calls).unwrap();
    let text = std::fs::read_to_string(log.path()).unwrap();
    assert!(
        !text.contains("SECRET-ARGUMENT") && !text.contains("SECRET-RESULT"),
        "{text}"
    );
    assert_eq!(text.lines().count(), 3);
    let first: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    let keys: Vec<&str> = first
        .as_object()
        .unwrap()
        .keys()
        .map(|k| k.as_str())
        .collect();
    assert_eq!(
        keys,
        vec![
            "agentId",
            "agentKind",
            "area",
            "durationMs",
            "entryId",
            "ok",
            "server",
            "time",
            "tool"
        ]
    );
    // Newest first, filtered by entry; the call without a result counts as an error.
    let by_entry = log.read(
        &CallFilter {
            entry_id: Some("E1".into()),
            ..Default::default()
        },
        10,
    );
    assert_eq!(by_entry.len(), 2);
    assert_eq!(by_entry.iter().filter(|c| c.ok).count(), 1);
    let cortex = log.read(&CallFilter::default(), 10);
    let c = cortex.iter().find(|c| c.server == "cortex").unwrap();
    assert!(!c.ok);
    assert_eq!(c.entry_id, None);
    assert_eq!(c.agent_id, "B07B07B0-1111-4222-8333-944455566677");
}

/* ---------- Test connection (stdio with a secret env, HTTP on 127.0.0.1) ---------- */

#[test]
fn t18b_test_connection_passes_the_secret_only_in_the_environment() {
    let e = env();
    let script = e.dir.path().join("fake-mcp.py");
    std::fs::write(
        &script,
        format!(
            r#"import json, os, sys
ok = os.environ.get("API_KEY") == "{SECRET}" and os.environ.get("MODE") == "test" and "{SECRET}" not in " ".join(sys.argv)
for line in sys.stdin:
    m = json.loads(line)
    if m.get("method") == "initialize":
        print(json.dumps({{"jsonrpc": "2.0", "id": m["id"], "result": {{"protocolVersion": "2025-06-18", "capabilities": {{}}, "serverInfo": {{"name": "fake"}}}}}}), flush=True)
    elif m.get("method") == "tools/list":
        tools = [{{"name": "search", "annotations": {{"readOnlyHint": True}}}}, {{"name": "write"}}] if ok else []
        print(json.dumps({{"jsonrpc": "2.0", "id": m["id"], "result": {{"tools": tools}}}}), flush=True)
"#
        ),
    )
    .unwrap();
    let id = e
        .registry
        .save_entry(
            EntryInput {
                id: None,
                name: "fake-docs".into(),
                transport: Transport::Stdio,
                command: "/usr/bin/python3".into(),
                args: vec!["-I".into(), script.to_string_lossy().into_owned()],
                url: String::new(),
                env: vec![
                    EnvInput {
                        key: "MODE".into(),
                        value: Some("test".into()),
                        secret: false,
                    },
                    EnvInput {
                        key: "API_KEY".into(),
                        value: Some(SECRET.into()),
                        secret: true,
                    },
                ],
                headers: vec![],
                areas: vec![A.into()],
            },
            &e.known(),
        )
        .unwrap()
        .id;
    let p = reg::probe::test_entry(&e.registry, e.areas.as_ref(), &id, &e.area_a).unwrap();
    assert!(p.ok, "{}", p.message);
    assert_eq!(p.tools, vec!["search".to_string(), "write".to_string()]);
    assert_eq!(p.read_only_tools, vec!["search".to_string()]);
    let saved = e.registry.entry(&id).unwrap();
    assert_eq!(saved.read_only_tools, Some(vec!["search".to_string()]));
    assert!(saved.tested_at.is_some());
    assert!(files_with(&e.data, SECRET).is_empty());
    // A missing secret (store emptied) says so, without starting anything.
    e.secrets.delete(&format!("{id}/API_KEY")).unwrap();
    let err = reg::probe::test_entry(&e.registry, e.areas.as_ref(), &id, &e.area_a).unwrap_err();
    assert!(err.message().contains("API_KEY"), "{}", err.message());
}

/// A tiny HTTP MCP server on 127.0.0.1: three requests (initialize, initialized, tools/list), each
/// checked for the bearer header.
fn fake_http_mcp(expect_auth: &'static str) -> (String, std::thread::JoinHandle<Vec<String>>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/mcp", listener.local_addr().unwrap());
    let h = std::thread::spawn(move || {
        let mut seen = vec![];
        for _ in 0..3 {
            let (mut s, _) = listener.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut len = 0usize;
            let mut auth = String::new();
            loop {
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                let l = line.trim_end();
                if l.is_empty() {
                    break;
                }
                let low = l.to_ascii_lowercase();
                if let Some(v) = low.strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
                if low.starts_with("authorization:") {
                    auth = l["authorization:".len()..].trim().to_string();
                }
            }
            let mut body = vec![0u8; len];
            r.read_exact(&mut body).unwrap();
            let v: Value = serde_json::from_slice(&body).unwrap();
            let method = v["method"].as_str().unwrap_or("").to_string();
            seen.push(method.clone());
            let (status, payload, ctype) = if auth != expect_auth {
                ("401 Unauthorized", String::new(), "application/json")
            } else {
                match method.as_str() {
                    "initialize" => ("200 OK", json!({"jsonrpc":"2.0","id":v["id"],"result":{"protocolVersion":"2025-06-18","capabilities":{},"serverInfo":{"name":"http-fake"}}}).to_string(), "application/json"),
                    "tools/list" => ("200 OK", format!("event: message\ndata: {}\n\n", json!({"jsonrpc":"2.0","id":v["id"],"result":{"tools":[{"name":"lookup","annotations":{"readOnlyHint":true}},{"name":"post"}]}})), "text/event-stream"),
                    _ => ("202 Accepted", String::new(), "application/json"),
                }
            };
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nMcp-Session-Id: sess-1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            );
            s.write_all(resp.as_bytes()).unwrap();
        }
        seen
    });
    (url, h)
}

#[test]
fn t18b_http_test_connection_on_localhost_with_a_secret_header() {
    let e = env();
    let (url, server) = fake_http_mcp("Bearer s3cr3t-T18B-value-0042");
    let id = e
        .registry
        .save_entry(
            EntryInput {
                id: None,
                name: "remote".into(),
                transport: Transport::Http,
                command: String::new(),
                args: vec![],
                url: url.clone(),
                env: vec![],
                headers: vec![EnvInput {
                    key: "Authorization".into(),
                    value: Some(format!("Bearer {SECRET}")),
                    secret: true,
                }],
                areas: vec![A.into()],
            },
            &e.known(),
        )
        .unwrap()
        .id;
    let p = reg::probe::test_entry(&e.registry, e.areas.as_ref(), &id, &e.area_a).unwrap();
    assert!(p.ok, "{}", p.message);
    assert_eq!(p.server_name.as_deref(), Some("http-fake"));
    assert_eq!(p.read_only_tools, vec!["lookup".to_string()]);
    assert_eq!(
        server.join().unwrap(),
        vec!["initialize", "notifications/initialized", "tools/list"]
    );
    // A bot granted it gets an http server whose header is a placeholder.
    let bot = e.bot("Alpha", &[A]);
    e.registry
        .set_grant(&reg::bot_key(&bot.id), &id, true, false)
        .unwrap();
    let t = e.registry.bot_turn(e.areas.as_ref(), &bot);
    let cfg = t.config_text();
    assert!(cfg.contains("\"type\":\"http\""), "{cfg}");
    assert!(
        cfg.contains("\"Authorization\":\"${CORTEX_MCP_V1}\""),
        "{cfg}"
    );
    assert!(!cfg.contains(SECRET));
    assert_eq!(t.env()[0].1, format!("Bearer {SECRET}"));
    assert!(!format!("{t:?}").contains(SECRET));
    assert!(files_with(&e.data, SECRET).is_empty());
}

/* ---------- Sessions ---------- */

#[test]
fn t18b_session_gets_its_chosen_servers_for_claude() {
    let e = env();
    let id = e.add_docs();
    let sid = "5E551000-0000-4000-8000-000000000001";
    // No record: as before T18b.
    assert!(e.registry.session_turn(e.areas.as_ref(), sid, A).is_empty());
    e.registry
        .set_scope(
            &reg::session_key(sid),
            scope::scope_of_choices(&[McpChoice {
                entry_id: id.clone(),
                enabled: true,
                read_only: false,
            }]),
        )
        .unwrap();
    let t = e.registry.session_turn(e.areas.as_ref(), sid, A);
    let mut cmd = AgentCommand {
        executable: "claude".into(),
        arguments: vec!["-p".into(), "x".into()],
        environment: Default::default(),
        working_directory: "/tmp".into(),
        provider_environment: Default::default(),
    };
    cortex_tauri_lib::sessions::store::apply_session_mcp(&mut cmd, &t);
    let cfg = arg_after(&cmd.arguments, "--mcp-config").unwrap();
    assert!(
        cfg.contains("\"fake-docs\"") && !cfg.contains(SECRET),
        "{cfg}"
    );
    assert!(!cmd.arguments.contains(&"--strict-mcp-config".to_string()));
    assert_eq!(
        arg_after(&cmd.arguments, "--allowedTools").as_deref(),
        Some("mcp__fake-docs")
    );
    assert!(cmd.environment.values().any(|v| v == SECRET));
    assert!(cmd.provider_environment.is_empty());
    assert!(!cmd.arguments.iter().any(|a| a.contains(SECRET)));
    // The repo has its own `fake-docs` (Claude Code loads it too, no strict config): the granted
    // server takes another name, so its allow rule never covers the repo's.
    std::fs::write(
        e.area_a.join(".mcp.json"),
        r#"{ "mcpServers": { "fake-docs": { "command": "/usr/bin/true" } } }"#,
    )
    .unwrap();
    let t = e.registry.session_turn(e.areas.as_ref(), sid, A);
    assert_eq!(t.targets.len(), 1);
    assert_ne!(t.targets[0].server, "fake-docs");
    assert!(
        !t.allowed.contains(&"mcp__fake-docs".to_string()),
        "{:?}",
        t.allowed
    );
}
