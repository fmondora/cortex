//! T22b (I19): Qwen Code runs bot turns on the T22a engine trait. The adapter's argv against the
//! flags the README lists (new session, resume, read-only, MCP attach), its environment, the fake
//! Qwen accepting exactly those flags, event parsing from fixture streams (the `tool_call` meta-tool,
//! Qwen's tool names, a refusal, a failed result, a cut line), session id and resume, the capability
//! table following the probe report, and a Qwen bot's automatic and chat turns end to end with the
//! fake Qwen talking to the real `cortex_*` server through the relay. All under /tmp; never the real
//! `qwen`.
#![cfg(unix)]

mod common;

use common::*;
use cortex_tauri_lib::bots::engine::{
    self, LineParser, QwenEngine, QwenLines, TurnInput, QWEN_ARRAY_FLAGS, QWEN_ENV,
    QWEN_EXCLUDED_TOOLS, QWEN_FLAGS,
};
use cortex_tauri_lib::bots::mcp::{BotHost, HostProject};
use cortex_tauri_lib::bots::model::*;
use cortex_tauri_lib::bots::runner::{BotRunner, RunRequest, RunnerConfig, Trigger};
use cortex_tauri_lib::bots::store::{self, BotStore, BotStoreConfig};
use cortex_tauri_lib::chat::archive::Archive;
use cortex_tauri_lib::chat::model::DenialKind;
use cortex_tauri_lib::chat::store::{ChatEvent, ChatStore, ProjectRef, TurnStatus};
use cortex_tauri_lib::chat::stream::{StreamEvent, StreamLine, TurnResult};
use cortex_tauri_lib::error::{CortexError, CortexResult};
use cortex_tauri_lib::hub::Hub;
use cortex_tauri_lib::lock::EditLock;
use cortex_tauri_lib::mcp_registry::scope::TurnMcp;
use cortex_tauri_lib::tasks::{Task, TaskStore};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

const A: &str = "AAAAAAAA-0000-4000-8000-0000000000A1";
const BOT: &str = "B0B0B0B0-0000-4000-8000-0000000000B2";
const SID: &str = "5a7f8192-b5ea-46dc-b276-1437447a5ddd";
const LOCAL: &str = cortex_tauri_lib::agents::provider::DEFAULT_LOCAL_MODEL;

fn fake_qwen() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-qwen")
}

fn readme() -> String {
    std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../README.md")).unwrap()
}

/// The first backticked word of every table row between two README markers.
fn readme_list(marker: &str) -> Vec<String> {
    let text = readme();
    let begin = format!("<!-- {marker}:begin -->");
    let end = format!("<!-- {marker}:end -->");
    let body =
        &text[text.find(&begin).expect("begin marker")..text.find(&end).expect("end marker")];
    body.lines()
        .skip_while(|l| !l.starts_with("|---"))
        .filter_map(|l| l.strip_prefix("| `"))
        .filter_map(|l| l.split('`').next())
        .map(str::to_string)
        .collect()
}

/// The list assigned to `NAME = [` in the fake Qwen (Python).
fn fake_list(name: &str) -> Vec<String> {
    let text = std::fs::read_to_string(fake_qwen()).unwrap();
    let start = text.find(&format!("{name} = [")).expect("list in the fake") + name.len() + 3;
    let end = start + text[start..].find(']').unwrap() + 1;
    serde_json::from_str::<Vec<String>>(&text[start..end].replace('\n', " ")).unwrap()
}

/// Every flag in an argv, and the values of each (array flags: up to the next flag).
fn flags(args: &[String]) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = vec![];
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        assert!(a.starts_with('-'), "positional {a:?} in {args:?}");
        let mut vals = vec![];
        if QWEN_ARRAY_FLAGS.contains(&a.as_str()) {
            i += 1;
            while i < args.len() && !args[i].starts_with('-') {
                vals.push(args[i].clone());
                i += 1;
            }
        } else {
            vals.push(args[i + 1].clone());
            i += 2;
        }
        out.push((a.clone(), vals));
    }
    out
}

fn values(args: &[String], flag: &str) -> Vec<String> {
    flags(args)
        .into_iter()
        .filter(|(f, _)| f == flag)
        .flat_map(|(_, v)| v)
        .collect()
}

fn input<'a>(
    session: Option<(&'a str, bool)>,
    cfg: &'a Path,
    dirs: &'a [String],
    extra: &'a TurnMcp,
) -> TurnInput<'a> {
    TurnInput {
        bot_id: BOT,
        prompt: "What is new?",
        system: "You are “Tester”, a Cortex bot.\n# SOUL.md\n\nBe brief.",
        state: "Areas:\n- alfa (id X) · enabled",
        add_dirs: dirs,
        model: None,
        session,
        mcp_config: Some(cfg),
        extra,
        cwd: Path::new("/tmp"),
        area_chat: false,
    }
}

fn turn_config(dir: &Path, token: &str) -> PathBuf {
    let cfg = dir.join("turn.json");
    std::fs::write(
        &cfg,
        format!(
            r#"{{"mcpServers":{{"cortex":{{"type":"stdio","command":"/x/relay","args":["--cortex-mcp","/x/s.sock"],"env":{{"CORTEX_MCP_TOKEN":"{token}"}}}}}}}}"#
        ),
    )
    .unwrap();
    cfg
}

/* ---------- Flags: README, constants, fake, argv ---------- */

#[test]
fn readme_constants_and_fake_list_the_same_qwen_flags() {
    assert_eq!(
        readme_list("qwen-flags"),
        QWEN_FLAGS.to_vec(),
        "README vs QWEN_FLAGS"
    );
    assert_eq!(
        fake_list("FLAGS"),
        QWEN_FLAGS.to_vec(),
        "fake Qwen vs QWEN_FLAGS"
    );
    assert_eq!(
        readme_list("qwen-env"),
        QWEN_ENV.to_vec(),
        "README vs QWEN_ENV"
    );
    assert_eq!(
        readme_list("qwen-excluded"),
        QWEN_EXCLUDED_TOOLS.to_vec(),
        "README vs QWEN_EXCLUDED_TOOLS"
    );
    // The fake knows exactly which flags take several values, as the adapter does.
    let text = std::fs::read_to_string(fake_qwen()).unwrap();
    let line = text
        .lines()
        .find(|l| l.starts_with("ARRAY = {"))
        .expect("ARRAY in the fake");
    let mut fake: Vec<&str> = line
        .trim_start_matches("ARRAY = {")
        .trim_end_matches('}')
        .split(',')
        .map(|x| x.trim().trim_matches('"'))
        .collect();
    let mut ours = QWEN_ARRAY_FLAGS.to_vec();
    fake.sort_unstable();
    ours.sort_unstable();
    assert_eq!(fake, ours, "fake Qwen ARRAY vs QWEN_ARRAY_FLAGS");
}

#[test]
fn qwen_new_turn_argv_uses_only_the_documented_flags() {
    let dirs = vec!["/tmp/area alfa".to_string(), "/tmp/area beta".to_string()];
    let extra = TurnMcp::default();
    let cfg = PathBuf::from("/tmp/cortex run/turn.json");
    let t = input(Some((SID, false)), &cfg, &dirs, &extra);
    let a = QwenEngine::argv(&t, false, true);
    let readme = readme_list("qwen-flags");
    for (f, _) in flags(&a) {
        assert!(readme.contains(&f), "flag {f} not in the README");
    }
    // The prompt with -p (never positional: a message «update» would be a subcommand).
    assert_eq!(&a[..2], ["-p", "What is new?"]);
    assert_eq!(values(&a, "--output-format"), ["stream-json"]);
    // The local model through the OpenAI-compatible endpoint (the environment has the URL).
    assert_eq!(values(&a, "--auth-type"), ["openai"]);
    assert_eq!(values(&a, "-m"), [LOCAL]);
    // Read-only: headless default mode, the write/shell/network tools excluded.
    assert_eq!(values(&a, "--approval-mode"), ["default"]);
    assert_eq!(values(&a, "--exclude-tools"), QWEN_EXCLUDED_TOOLS.to_vec());
    for t in ["run_shell_command", "edit", "write_file", "web_fetch"] {
        assert!(QWEN_EXCLUDED_TOOLS.contains(&t));
    }
    // MCP attach: the turn's file (the token stays in it), only `cortex`, pre-approved.
    assert_eq!(values(&a, "--mcp-config"), ["/tmp/cortex run/turn.json"]);
    assert_eq!(values(&a, "--allowed-mcp-server-names"), ["cortex"]);
    assert_eq!(values(&a, "--allowed-tools"), ["mcp__cortex"]);
    // The system prompt as Claude gets it, plus this platform's tool names and the read-only rule;
    // the areas as include directories, one flag each.
    let system = values(&a, "--append-system-prompt");
    assert_eq!(system.len(), 1);
    assert!(
        system[0].starts_with("You are “Tester”, a Cortex bot.\n# SOUL.md\n\nBe brief.\n\n# On this platform (Qwen Code)"),
        "{system:?}"
    );
    for w in [
        "read-only",
        "`read_file`",
        "`glob`",
        "`grep_search`",
        "`tool_search`",
        "`tool_call`",
        "`cortex_*`",
    ] {
        assert!(system[0].contains(w), "{w} not in {system:?}");
    }
    assert!(!system[0].contains("could not be given"), "{system:?}");
    assert_eq!(
        values(&a, "--include-directories"),
        ["/tmp/area alfa", "/tmp/area beta"]
    );
    assert_eq!(
        flags(&a)
            .iter()
            .filter(|(f, _)| f == "--include-directories")
            .count(),
        2
    );
    // A chat's first turn names its session.
    assert_eq!(values(&a, "--session-id"), [SID]);
    assert!(!a.contains(&"--resume".to_string()));
    // A prompt starting with a dash is not a flag; a model chosen in bot.json wins.
    let mut t2 = input(None, &cfg, &[], &extra);
    t2.prompt = "--yolo please";
    t2.model = Some(" qwen3.8:27b ");
    let a2 = QwenEngine::argv(&t2, false, true);
    assert_eq!(a2[1], " --yolo please");
    assert_eq!(values(&a2, "-m"), ["qwen3.8:27b"]);
    // An automatic turn (no chat session): no session flag.
    assert!(!a2.contains(&"--session-id".to_string()) && !a2.contains(&"--resume".to_string()));
    assert!(!a2.contains(&"--include-directories".to_string()));
    // Qwen splits an include directory on commas and trims it: such a folder is left out (it would
    // become other folders) and named in the system prompt instead.
    let odd = vec![
        "/tmp/a,b".to_string(),
        " /tmp/edge".to_string(),
        "/tmp/fine".to_string(),
    ];
    let a3 = QwenEngine::argv(&input(None, &cfg, &odd, &extra), false, true);
    assert_eq!(values(&a3, "--include-directories"), ["/tmp/fine"]);
    let s3 = &values(&a3, "--append-system-prompt")[0];
    assert!(s3.contains("could not be given"), "{s3}");
    assert!(
        s3.contains("\n- /tmp/a,b") && s3.contains("\n-  /tmp/edge"),
        "{s3}"
    );
    assert!(!s3.contains("- /tmp/fine"), "{s3}");
}

#[test]
fn qwen_resumes_only_a_known_session_once_confirmed() {
    let extra = TurnMcp::default();
    let cfg = PathBuf::from("/tmp/turn.json");
    let t = input(Some((SID, true)), &cfg, &[], &extra);
    // Known session, resume confirmed: --resume.
    let a = QwenEngine::argv(&t, true, true);
    assert_eq!(values(&a, "--resume"), [SID]);
    assert!(!a.contains(&"--session-id".to_string()));
    // Known but resume not confirmed: a session of Qwen's own (never the same id twice).
    let a = QwenEngine::argv(&t, true, false);
    assert!(!a.contains(&"--resume".to_string()) && !a.contains(&"--session-id".to_string()));
    // Not one of this bot's Qwen sessions (it was a Claude bot): named as a new one, no failing resume.
    let a = QwenEngine::argv(&t, false, true);
    assert_eq!(values(&a, "--session-id"), [SID]);
    // A session id that is not UUID-like is never passed.
    let bad = input(Some(("../x", false)), &cfg, &[], &extra);
    assert!(!QwenEngine::argv(&bad, false, true).contains(&"--session-id".to_string()));
    // The table says resume is confirmed.
    assert_eq!(capability(Provider::Qwen).resume, Cap::Yes);
}

#[test]
fn qwen_prepare_sets_its_home_the_local_model_and_keeps_the_token_in_the_file() {
    let dir = tmp();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let cfg = turn_config(dir.path(), "SECRET-TOKEN");
    let extra = TurnMcp::default();
    let eng = engine::adapter(Provider::Qwen).unwrap();
    let work = dir.path().join("bot work");
    std::fs::create_dir_all(&work).unwrap();
    let real_work = std::fs::canonicalize(&work).unwrap();
    let with_cwd = |session| {
        let mut t = input(session, &cfg, &[], &extra);
        t.cwd = &work;
        t
    };
    let p = eng.prepare(&with_cwd(Some((SID, false))), &data).unwrap();
    assert!(
        !p.args.iter().any(|a| a.contains("SECRET-TOKEN")),
        "token in argv"
    );
    assert!(
        !p.env.iter().any(|(_, v)| v.contains("SECRET-TOKEN")),
        "token in env"
    );
    let home = data.join("engines/qwen").join(BOT);
    assert_eq!(
        p.env,
        vec![
            ("QWEN_HOME".to_string(), home.to_string_lossy().into_owned()),
            // HOME = the working folder's real path: no `.env` of the user's is read.
            ("HOME".to_string(), real_work.to_string_lossy().into_owned()),
            (
                "OPENAI_BASE_URL".to_string(),
                cortex_tauri_lib::agents::provider::OLLAMA_BASE_URL.to_string()
            ),
            ("OPENAI_API_KEY".to_string(), "local".to_string()),
            (
                "QWEN_USAGE_STATISTICS_ENABLED".to_string(),
                "false".to_string()
            ),
        ]
    );
    for (k, _) in &p.env {
        assert!(QWEN_ENV.contains(&k.as_str()), "{k} not in QWEN_ENV");
    }
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        std::fs::metadata(&home).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(values(&p.args, "--session-id"), [SID]);
    // Qwen's key of the working folder: its real path, every non-alphanumeric unit a dash.
    let key = QwenEngine::project_key(&work);
    let expected: String = real_work
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    assert_eq!(key, expected);
    assert!(key.ends_with("-bot-work"), "{key}");
    assert_eq!(QwenEngine::project_key(Path::new("/tmp/é😀")), "-tmp----");
    // A session under another folder's key is not resumed (Qwen would not find it from here).
    let elsewhere = home.join("projects/-private-tmp-x/chats");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join(format!("{SID}.jsonl")), "{}").unwrap();
    assert!(!QwenEngine::has_session(&home, &work, SID));
    let p = eng.prepare(&with_cwd(Some((SID, true))), &data).unwrap();
    assert!(!p.args.contains(&"--resume".to_string()));
    // Its own session, where Qwen keeps it (the layout of the probe's home): resumed.
    let chats = home.join("projects").join(&key).join("chats");
    std::fs::create_dir_all(&chats).unwrap();
    std::fs::write(chats.join(format!("{SID}.jsonl")), "{}").unwrap();
    assert!(QwenEngine::has_session(&home, &work, SID));
    assert!(QwenEngine::has_session(&home, &work, &SID.to_uppercase()));
    let p = eng.prepare(&with_cwd(Some((SID, true))), &data).unwrap();
    assert_eq!(values(&p.args, "--resume"), [SID]);
    // Another bot's home does not have it; a path is never a session id.
    assert!(!QwenEngine::has_session(
        &QwenEngine::home(&data, A),
        &work,
        SID
    ));
    assert!(!QwenEngine::has_session(&home, &work, "../x"));
    // A configuration without `cortex` does not start a turn; nor does a bot id that is not a UUID.
    std::fs::write(&cfg, r#"{"mcpServers":{"other":{"command":"x"}}}"#).unwrap();
    assert!(eng.prepare(&input(None, &cfg, &[], &extra), &data).is_err());
}

#[test]
fn qwen_finds_its_node_next_to_it() {
    // I36: the shared launch environment (`agents::launch`), the same for every agent.
    use cortex_tauri_lib::agents::launch::{self, Interpreter};
    use cortex_tauri_lib::agents::AgentKind;
    use std::os::unix::fs::PermissionsExt;
    let dir = tmp();
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("qwen"), "#!/usr/bin/env node\n").unwrap();
    assert_eq!(
        launch::interpreter(&bin.join("qwen")),
        Interpreter::NodeOnPath
    );
    // A Qwen that is not a Node script: PATH untouched (no login shell asked).
    std::fs::write(bin.join("qwen-sh"), "#!/bin/sh\nexit 0\n").unwrap();
    assert_eq!(
        launch::interpreter(&bin.join("qwen-sh")),
        Interpreter::Native
    );
    assert_eq!(
        launch::interpreter(&bin.join("missing")),
        Interpreter::Native
    );
    let never = || -> Option<std::path::PathBuf> { panic!("login shell asked") };
    assert_eq!(
        launch::launch_path_with(
            AgentKind::Qwen,
            &bin.join("qwen-sh"),
            Some("/usr/bin"),
            never
        ),
        Ok(None)
    );
    let node = bin.join("node");
    std::fs::write(&node, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&node, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path =
        launch::launch_path_with(AgentKind::Qwen, &bin.join("qwen"), Some("/usr/bin"), never)
            .unwrap()
            .unwrap();
    assert_eq!(path, format!("{}:/usr/bin", bin.display()));
    // The engine adapter no longer sets PATH itself: the launch does, for every agent.
    assert!(!QWEN_ENV.contains(&"PATH"));
}

/* ---------- The fake Qwen ---------- */

fn run_fake(
    args: &[String],
    scenario: &str,
    log: &Path,
    home: &Path,
    cwd: &Path,
) -> (i32, String, String) {
    let out = Command::new(fake_qwen())
        .args(args)
        .current_dir(cwd)
        .env("FAKE_QWEN_SCENARIO", scenario)
        .env("FAKE_QWEN_LOG", log)
        .env("QWEN_HOME", home)
        .env("OPENAI_API_KEY", "local")
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn fake_qwen_accepts_the_adapter_argv_and_refuses_anything_else() {
    let dir = tmp();
    let log = dir.path().join("qwen.log");
    let home = dir.path().join("home");
    let cfg = turn_config(dir.path(), "TOKEN-123");
    let extra = TurnMcp::default();
    let dirs = vec![dir.path().to_string_lossy().into_owned()];
    let new = QwenEngine::argv(&input(Some((SID, false)), &cfg, &dirs, &extra), false, true);
    let (code, out, err) = run_fake(&new, "ok", &log, &home, dir.path());
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("\"type\": \"result\""), "{out}");
    let resumed = QwenEngine::argv(&input(Some((SID, true)), &cfg, &dirs, &extra), true, true);
    let (code, out, err) = run_fake(&resumed, "ok", &log, &home, dir.path());
    assert_eq!(code, 0, "{err}");
    assert!(out.contains(&format!("resumed {SID}")), "{out}");
    // The log: argv, the cortex server of the file (which env keys it sets, never a value).
    let lines: Vec<Value> = std::fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["mcp"]["command"], json!("/x/relay"));
    assert_eq!(
        lines[0]["mcp"]["args"],
        json!(["--cortex-mcp", "/x/s.sock"])
    );
    assert_eq!(lines[0]["mcp"]["envSet"], json!({"CORTEX_MCP_TOKEN": true}));
    assert_eq!(lines[0]["mcpServers"], json!(["cortex"]));
    assert_eq!(lines[0]["sessionId"], json!(SID));
    assert_eq!(lines[1]["resume"], json!(SID));
    assert!(!std::fs::read_to_string(&log).unwrap().contains("TOKEN-123"));
    // A resume of a session that is not there fails as the real CLI does.
    let other = "11111111-2222-4333-8444-555555555555";
    let lost = QwenEngine::argv(&input(Some((other, true)), &cfg, &[], &extra), true, true);
    let (code, _, err) = run_fake(&lost, "ok", &log, &home, dir.path());
    assert_eq!(code, 1);
    assert!(err.contains("No saved session found"), "{err}");
    // Anything not documented exits 1 with yargs' words.
    let with = |mut a: Vec<String>, at: usize, extra: &[&str]| {
        for (i, x) in extra.iter().enumerate() {
            a.insert(at + i, x.to_string());
        }
        a
    };
    for bad in [
        with(new.clone(), 2, &["--yolo"]),
        with(new.clone(), 2, &["--core-tools", "read_file"]),
        with(new.clone(), 2, &["--openai-api-key", "local"]),
        with(new.clone(), 2, &["--sandbox", "true"]),
        with(new.clone(), 2, &["--approval-mode", "plan"]),
        with(new.clone(), 0, &["What is new?"]),
        with(new.clone(), 2, &["--resume", SID]),
        new[2..].to_vec(),
    ] {
        let (code, _, err) = run_fake(&bad, "ok", &log, &home, dir.path());
        assert_ne!(code, 0, "{bad:?} accepted");
        assert!(!err.is_empty(), "{bad:?}");
    }
}

fn parse(out: &str) -> (Vec<StreamEvent>, usize) {
    let mut p = QwenLines;
    let mut ev = vec![];
    let mut bad = 0;
    for l in out.lines() {
        match p.classify(l) {
            StreamLine::Events(e) => ev.extend(e),
            StreamLine::Malformed | StreamLine::Unknown => bad += 1,
            _ => {}
        }
    }
    (ev, bad)
}

fn result(ev: &[StreamEvent]) -> TurnResult {
    ev.iter()
        .find_map(|e| match e {
            StreamEvent::Result(r) => Some(r.clone()),
            _ => None,
        })
        .expect("a final result")
}

#[test]
fn fake_qwen_streams_parse_into_the_same_turn_events() {
    let dir = tmp();
    let log = dir.path().join("qwen.log");
    let home = dir.path().join("home");
    let cfg = turn_config(dir.path(), "t");
    let extra = TurnMcp::default();
    let new = QwenEngine::argv(&input(Some((SID, false)), &cfg, &[], &extra), false, true);
    // ok: session id (from init), text, final with the same id.
    let (_, out, _) = run_fake(&new, "ok", &log, &home, dir.path());
    let (ev, bad) = parse(&out);
    assert_eq!(bad, 0);
    assert_eq!(
        ev[0],
        StreamEvent::SessionStarted {
            id: SID.into(),
            model: Some(LOCAL.into())
        }
    );
    let r = result(&ev);
    assert!(!r.is_error);
    assert_eq!(r.session_id.as_deref(), Some(SID));
    assert!(ev.contains(&StreamEvent::AssistantText(format!(
        "Hello from Qwen (new {SID})"
    ))));
    // error: a failed result whose message is Qwen's `error.message`; the process exits 1.
    let (code, out, _) = run_fake(&new, "error", &log, &home, dir.path());
    assert_eq!(code, 1);
    let r = result(&parse(&out).0);
    assert!(
        r.is_error && r.errors == vec!["model “missing” not found".to_string()],
        "{r:?}"
    );
    // truncated: a cut line counted, the rest still parsed.
    let (_, out, _) = run_fake(&new, "truncated", &log, &home, dir.path());
    let (ev, bad) = parse(&out);
    assert_eq!(bad, 1);
    assert_eq!(result(&ev).text.as_deref(), Some("After a cut line."));
    // denial: Qwen's refusal → a tool denial and a structured denial, under Claude's tool name.
    let (_, out, _) = run_fake(&new, "denial", &log, &home, dir.path());
    let (ev, _) = parse(&out);
    assert!(
        ev.contains(&StreamEvent::ToolDenied {
            id: "call_w1".into()
        }),
        "{ev:?}"
    );
    assert!(ev.iter().any(|e| matches!(e, StreamEvent::ToolInput { id, name, .. } if id == "call_w1" && name == "Write")));
    let d = result(&ev).denials;
    assert_eq!(d.len(), 1);
    assert_eq!(
        (d[0].tool_name.as_str(), d[0].detail.as_str()),
        ("Write", "/tmp/x")
    );
    assert_eq!(d[0].kind, DenialKind::Denied);
}

#[test]
fn qwen_tool_call_meta_tool_shows_as_the_tool_it_runs() {
    // As in the probe: `tool_search`, then `tool_call` {"name": "mcp__cortex__cortex_probe"}.
    let mut p = QwenLines;
    let lines = [
        r#"{"type":"system","subtype":"init","uuid":"s","session_id":"5a7f8192-b5ea-46dc-b276-1437447a5ddd","cwd":"/tmp/w","tools":["tool_call","tool_search","read_file","mcp__cortex__cortex_probe"],"mcp_servers":[{"name":"cortex","status":"connected"}],"model":"gemma4:26b-a4b-it-q8_0","permission_mode":"default","slash_commands":[],"qwen_code_version":"0.29.0","agents":[]}"#,
        r#"{"type":"stream_event","uuid":"g","session_id":"5a7f8192-b5ea-46dc-b276-1437447a5ddd","parent_tool_use_id":null,"event":{"type":"goal_state","goal_state":null}}"#,
        r#"{"type":"assistant","uuid":"a","session_id":"5a7f8192-b5ea-46dc-b276-1437447a5ddd","parent_tool_use_id":null,"message":{"id":"a","type":"message","role":"assistant","model":"m","content":[{"type":"thinking","thinking":"..."}],"stop_reason":null,"usage":{}}}"#,
        r#"{"type":"assistant","uuid":"b","session_id":"5a7f8192-b5ea-46dc-b276-1437447a5ddd","parent_tool_use_id":null,"message":{"id":"b","type":"message","role":"assistant","model":"m","content":[{"type":"tool_use","id":"call_va6cl2bg","name":"tool_call","input":{"arguments":{},"name":"mcp__cortex__cortex_probe"}}],"stop_reason":"tool_use","usage":{}}}"#,
        r#"{"type":"user","uuid":"c","session_id":"5a7f8192-b5ea-46dc-b276-1437447a5ddd","parent_tool_use_id":null,"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"call_va6cl2bg","is_error":false,"content":"pong"}]}}"#,
        r#"{"type":"assistant","uuid":"d","session_id":"5a7f8192-b5ea-46dc-b276-1437447a5ddd","parent_tool_use_id":null,"message":{"id":"d","type":"message","role":"assistant","model":"m","content":[{"type":"text","text":"pong"}],"stop_reason":null,"usage":{}}}"#,
        r#"{"type":"result","subtype":"success","uuid":"e","session_id":"5a7f8192-b5ea-46dc-b276-1437447a5ddd","is_error":false,"duration_ms":13286,"duration_api_ms":13242,"num_turns":3,"result":"pong","usage":{},"permission_denials":[]}"#,
    ];
    let ev: Vec<StreamEvent> = lines
        .iter()
        .flat_map(|l| match p.classify(l) {
            StreamLine::Events(e) => e,
            StreamLine::Ignored => vec![],
            other => panic!("{other:?} for {l}"),
        })
        .collect();
    // The init's tools name the attached servers as Claude's do.
    assert!(
        ev.contains(&StreamEvent::McpServers(vec!["mcp__cortex".into()])),
        "{ev:?}"
    );
    assert!(ev.iter().any(|e| matches!(e, StreamEvent::ToolInput { id, name, .. } if id == "call_va6cl2bg" && name == "mcp__cortex__cortex_probe")), "{ev:?}");
    assert!(ev.contains(&StreamEvent::ToolResult {
        id: "call_va6cl2bg".into(),
        is_error: false,
        preview: "pong".into()
    }));
    let r = result(&ev);
    assert_eq!(
        (r.text.as_deref(), r.session_id.as_deref()),
        (Some("pong"), Some(SID))
    );
    // Arguments sent as a JSON string (local models do) are read as the object they hold.
    let stringy = r#"{"type":"assistant","uuid":"b","session_id":"s","parent_tool_use_id":null,"message":{"content":[{"type":"tool_use","id":"y","name":"tool_call","input":{"name":"read_file","arguments":"{\"absolute_path\":\"/tmp/n.md\"}"}}]}}"#;
    let StreamLine::Events(e) = p.classify(stringy) else {
        panic!("no events")
    };
    assert!(
        matches!(&e[0], StreamEvent::ToolInput { name, summary, .. } if name == "Read" && summary.ends_with("n.md")),
        "{e:?}"
    );
    // A refused deferred tool: the denial names the tool it would have run, not `tool_call`.
    let refused = r#"{"type":"result","subtype":"success","uuid":"e","session_id":"s","is_error":false,"duration_ms":1,"num_turns":1,"result":"no","usage":{},"permission_denials":[{"tool_name":"tool_call","tool_use_id":"z","tool_input":{"name":"write_file","arguments":{"file_path":"/tmp/x","content":"y"}}}]}"#;
    let StreamLine::Events(e) = p.classify(refused) else {
        panic!("no events")
    };
    let d = result(&e).denials;
    assert_eq!(
        (d[0].tool_name.as_str(), d[0].detail.as_str()),
        ("Write", "/tmp/x")
    );
    // Both of Qwen's refusals mark the tool as denied.
    for text in [
        "Qwen Code requires permission to use \"edit\", but that permission was declined.",
        "Qwen Code could not ask the user to confirm \"edit\" in non-interactive mode.",
    ] {
        let line = json!({"type":"user","uuid":"u","session_id":"s","parent_tool_use_id":null,"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"q","is_error":true,"content":text}]}}).to_string();
        let StreamLine::Events(e) = p.classify(&line) else {
            panic!("no events")
        };
        assert!(
            e.contains(&StreamEvent::ToolDenied { id: "q".into() }),
            "{text}: {e:?}"
        );
    }
    // A `tool_call` without a name stays as it is.
    let odd = r#"{"type":"assistant","uuid":"b","session_id":"s","parent_tool_use_id":null,"message":{"content":[{"type":"tool_use","id":"x","name":"tool_call","input":{}}]}}"#;
    assert!(
        matches!(p.classify(odd), StreamLine::Events(e) if matches!(&e[0], StreamEvent::ToolInput { name, .. } if name == "tool_call"))
    );
}

/* ---------- Capability from the probe ---------- */

#[test]
fn qwen_capability_follows_the_probe_report() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../engines-probe.json");
    let report: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    // The Codex entry is kept.
    assert!(report["codex"]["status"].is_string());
    let c = capability(Provider::Qwen);
    let qwen = &report["qwen"];
    if qwen["status"] == json!("missing") {
        assert!(!c.runs);
        return;
    }
    let probe = |k: &str| qwen["capabilities"][k]["value"] == json!("yes");
    let pairs = [
        ("model", c.model),
        ("headless", c.headless),
        ("streamJson", c.stream_json),
        ("resume", c.resume),
        ("mcpPerTurn", c.mcp_per_turn),
        ("readOnlyTurn", c.read_only_turn),
        ("structuredDenials", c.structured_denials),
    ];
    for (k, v) in pairs {
        assert_eq!(
            v == Cap::Yes,
            probe(k),
            "{k}: table {v:?}, probe {}",
            qwen["capabilities"][k]
        );
    }
    assert_eq!(
        c.runs,
        probe("headless") && probe("streamJson") && probe("mcpPerTurn")
    );
    assert_eq!(c.default_model.as_deref(), Some(LOCAL));
    // The session layout `has_session` looks for is the one the probe saw.
    let files: Vec<String> = serde_json::from_value(qwen["sessionFiles"].clone()).unwrap();
    assert!(
        files.iter().any(|f| {
            let parts: Vec<&str> = f.split('/').collect();
            parts.len() == 4
                && parts[0] == "projects"
                && parts[2] == "chats"
                && parts[3].ends_with(".jsonl")
        }),
        "{files:?}"
    );
    // T31a: the probe verified the per-turn server and the read-only turn: Qwen bots run, every
    // mode but «Approve for me» (structured denials still to verify).
    assert_eq!(c.mcp_per_turn, Cap::Yes);
    assert_eq!(c.read_only_turn, Cap::Yes);
    assert_eq!(c.file_read, Cap::Yes);
    assert!(c.runs);
    assert!(c.note.as_deref().unwrap().contains("still to verify"));
    for m in [PermissionMode::AcceptEdits, PermissionMode::FullAccess] {
        assert!(c.supports(m), "{m:?}");
    }
    assert!(!c.supports(PermissionMode::ApproveForMe));
    assert_eq!(
        c.clamp(PermissionMode::ApproveForMe),
        PermissionMode::AcceptEdits
    );
    assert!(c.supports(PermissionMode::Ask));
    assert!(engine::engine_for(Provider::Qwen).is_some());
    assert!(engine::adapter(Provider::Qwen).is_some());
    // Grok: an adapter (T31a), but nothing verified, so no turn of it runs in the app.
    assert!(engine::engine_for(Provider::Grok).is_none());
    assert!(engine::adapter(Provider::Grok).is_some());
}

/* ---------- A Qwen bot end to end (fake Qwen, real cortex_* server) ---------- */

struct Host {
    root: String,
}

impl BotHost for Host {
    fn projects(&self) -> Vec<HostProject> {
        vec![HostProject {
            id: A.into(),
            name: "alfa".into(),
            root_path: self.root.clone(),
            missing: false,
        }]
    }
    fn project_status(&self, id: &str) -> CortexResult<Value> {
        Ok(json!({ "id": id, "chats": [], "terminals": [], "sessions": [] }))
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
}

struct Env {
    _dir: tempfile::TempDir,
    data: PathBuf,
    area: PathBuf,
    store: Arc<BotStore>,
    runner: Arc<BotRunner>,
    chats: Arc<ChatStore>,
    log: PathBuf,
    claude_log: PathBuf,
    mcp_out: PathBuf,
}

fn env() -> Env {
    let dir = tmp();
    let data = dir.path().join("data");
    let area = dir.path().join("alfa");
    for d in [&data, &area] {
        std::fs::create_dir_all(d).unwrap();
    }
    let log = dir.path().join("qwen.log");
    let claude_log = dir.path().join("claude.log");
    let mcp_out = dir.path().join("mcp-out.jsonl");
    let fake_env: Vec<(String, String)> = vec![
        (
            "CORTEX_QWEN_BIN".into(),
            fake_qwen().to_string_lossy().into_owned(),
        ),
        ("FAKE_QWEN_SCENARIO".into(), "cortex".into()),
        ("FAKE_QWEN_LOG".into(), log.to_string_lossy().into_owned()),
        (
            "FAKE_QWEN_MCP_OUT".into(),
            mcp_out.to_string_lossy().into_owned(),
        ),
    ];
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
        Arc::clone(&hub),
        RunnerConfig {
            // Claude is the fake too: a Qwen bot that started it would show in its log.
            claude_bin: Some(fake_claude()),
            env: fake_env.clone(),
            kill_timeout: Duration::from_millis(800),
            relay: Some(PathBuf::from(env!("CARGO_BIN_EXE_cortex-tauri"))),
            turn_timeout: Duration::from_secs(20),
            // The adapter on the fake CLI, while the capability table keeps Qwen off.
            unverified_engines: true,
            ..RunnerConfig::default()
        },
    );
    runner.set_host(Arc::new(Host {
        root: area.to_string_lossy().into_owned(),
    }));
    let bs = Arc::clone(&store);
    let archive = Archive::with_dirs(
        store.root.clone(),
        Arc::new(move |id| bs.dir_of(id).map(|d| d.join("chats"))),
    );
    let mut cfg = config("ok", &claude_log);
    cfg.env.extend(fake_env);
    let chats = ChatStore::new_for_bots(Arc::clone(&gate), EditLock::new(), cfg, archive);
    chats.set_hub(Arc::clone(&hub));
    chats.set_planner(runner.chat_planner());
    let r = Arc::downgrade(&runner);
    chats.set_bin_resolver(Arc::new(move |id| r.upgrade().and_then(|r| r.chat_bin(id))));
    Env {
        _dir: dir,
        data,
        area,
        store,
        runner,
        chats,
        log,
        claude_log,
        mcp_out,
    }
}

impl Env {
    fn qwen_bot(&self, name: &str) -> BotConfig {
        let mut d = store::templates()
            .into_iter()
            .find(|t| t.key == "tester")
            .unwrap()
            .draft;
        d.name = name.into();
        d.triggers.schedules.clear();
        d.permission_mode = PermissionMode::Ask;
        d.enabled_projects = vec![A.into()];
        d.agent = BotAgent {
            provider: Provider::Qwen,
            model: None,
        };
        self.store.create(d).unwrap().1
    }

    fn runs(&self) -> Vec<Value> {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn log_texts(&self, bot: &BotConfig) -> Vec<String> {
        let dir = self.store.dir(&bot.id).unwrap();
        self.store
            .logs(&bot.id)
            .iter()
            .map(|l| std::fs::read_to_string(dir.join(l)).unwrap())
            .collect()
    }
}

#[test]
fn a_qwen_bot_runs_an_automatic_turn_and_calls_cortex() {
    let e = env();
    let bot = e.qwen_bot("Qwen tester");
    e.runner
        .request(RunRequest {
            bot_id: bot.id.clone(),
            trigger: Trigger::Manual,
            prompt: "Look around.".into(),
        })
        .unwrap();
    assert!(eventually(Duration::from_secs(20), || !e
        .runner
        .is_active(&bot.id)
        && !e.store.logs(&bot.id).is_empty()));
    let logs = e.log_texts(&bot);
    assert_eq!(logs.len(), 1);
    assert!(logs[0].contains("- Outcome: completed"), "{}", logs[0]);
    assert!(
        logs[0].contains("- `cortex_*` tools: cortex_list_projects"),
        "{}",
        logs[0]
    );
    assert!(
        logs[0].contains("Talked to Cortex: 3 answers."),
        "{}",
        logs[0]
    );
    // The real server answered the call (through the relay, with the token from the file).
    let out = std::fs::read_to_string(&e.mcp_out).unwrap();
    assert!(out.contains("\"id\":2") && out.contains("alfa"), "{out}");
    let runs = e.runs();
    assert_eq!(runs.len(), 1);
    let r = &runs[0];
    let argv: Vec<String> = serde_json::from_value(r["argv"].clone()).unwrap();
    assert_eq!(&argv[..2], ["-p", "Look around."]);
    assert_eq!(values(&argv, "--approval-mode"), ["default"]);
    assert_eq!(
        values(&argv, "--include-directories"),
        [e.area.to_string_lossy()]
    );
    let system = values(&argv, "--append-system-prompt");
    assert!(system[0].starts_with("You are “Qwen tester”"), "{system:?}");
    assert!(!argv.contains(&"--session-id".to_string()));
    assert_eq!(r["mcp"]["envSet"], json!({"CORTEX_MCP_TOKEN": true}));
    assert_eq!(r["mcpServers"], json!(["cortex"]));
    assert_eq!(
        Path::new(r["mcp"]["command"].as_str().unwrap())
            .canonicalize()
            .unwrap(),
        PathBuf::from(env!("CARGO_BIN_EXE_cortex-tauri"))
            .canonicalize()
            .unwrap()
    );
    assert_eq!(
        r["qwenHome"],
        json!(e
            .data
            .join("engines/qwen")
            .join(bot.id.to_uppercase())
            .to_string_lossy())
    );
    assert_eq!(
        r["openaiBaseUrl"],
        json!(cortex_tauri_lib::agents::provider::OLLAMA_BASE_URL)
    );
    assert_eq!(r["openaiKeyIsLocal"], json!(true));
    assert_eq!(r["usageStatistics"], json!("false"));
    assert_eq!(
        Path::new(r["cwd"].as_str().unwrap())
            .canonicalize()
            .unwrap(),
        e.store.dir(&bot.id).unwrap().canonicalize().unwrap()
    );
    // Qwen's HOME is that folder (its real path): no `.env` of the user's is read.
    assert_eq!(
        r["home"],
        json!(e
            .store
            .dir(&bot.id)
            .unwrap()
            .canonicalize()
            .unwrap()
            .to_string_lossy())
    );
    // The areas reach Qwen as they are (after its comma split).
    assert_eq!(r["includeDirs"], json!([e.area.to_string_lossy()]));
    assert!(!e.claude_log.exists(), "Claude ran for a Qwen bot");
    // Nothing of the turn left in .run/.
    let run = e.data.join(".run");
    assert!(!run.is_dir() || std::fs::read_dir(&run).unwrap().next().is_none());
}

#[test]
fn a_qwen_bot_chat_names_its_session_then_resumes_it() {
    let e = env();
    let bot = e.qwen_bot("Qwen chat");
    let dir = e.store.dir(&bot.id).unwrap();
    let place = ProjectRef {
        id: bot.id.clone(),
        root_path: dir.to_string_lossy().into_owned(),
    };
    let s = e.chats.create(&place, Default::default()).unwrap();
    let c1 = Collector::new();
    e.chats
        .send(&place, &s.id, "hello [scenario:ok]", c1.sink())
        .unwrap();
    let ev = c1.wait_finished(Duration::from_secs(20));
    assert_eq!(c1.status(), Some(TurnStatus::Complete), "{ev:?}");
    let text: String = ev
        .iter()
        .filter_map(|e| match e {
            ChatEvent::TextDelta { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert!(text.starts_with("Hello from Qwen (new "), "{text}");
    let session = text
        .trim_start_matches("Hello from Qwen (new ")
        .trim_end_matches(')')
        .to_string();
    let file: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("chats").join(format!("{}.json", s.id))).unwrap(),
    )
    .unwrap();
    assert_eq!(
        file["conversation"]["claudeSessionID"]
            .as_str()
            .map(str::to_lowercase),
        Some(session.clone())
    );
    assert!(eventually(Duration::from_secs(5), || !e
        .runner
        .is_active(&bot.id)));
    let c2 = Collector::new();
    e.chats
        .send(&place, &s.id, "again [scenario:cortex]", c2.sink())
        .unwrap();
    let ev = c2.wait_finished(Duration::from_secs(20));
    assert_eq!(c2.status(), Some(TurnStatus::Complete), "{ev:?}");
    // The `tool_call` meta-tool shows in the transcript as the cortex tool it ran, as with Claude.
    assert!(ev.iter().any(|e| matches!(e, ChatEvent::ToolStarted { tool, .. } if tool.name == "mcp__cortex__cortex_list_projects")), "{ev:?}");
    let runs = e.runs();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0]["resume"], Value::Null);
    assert_eq!(
        runs[0]["sessionId"].as_str().map(str::to_lowercase),
        Some(session.clone())
    );
    assert_eq!(
        runs[1]["resume"].as_str().map(str::to_lowercase),
        Some(session)
    );
    assert!(!e.claude_log.exists(), "Claude ran for a Qwen bot");
    assert!(eventually(Duration::from_secs(5), || e
        .store
        .logs(&bot.id)
        .len()
        == 2));
    assert!(e
        .log_texts(&bot)
        .iter()
        .any(|l| l.contains("`cortex_*` tools: cortex_list_projects")));
}

#[test]
fn the_app_runner_runs_a_qwen_bot_since_the_t31a_probe() {
    // The runner the app builds (`unverified_engines` off): T31a's probe verified Qwen Code, so its
    // turns run (the chat store gets the fake's executable); Grok Build is still refused.
    let e = env();
    let bot = e.qwen_bot("Qwen on");
    let app = BotRunner::new(
        Arc::clone(&e.store),
        TaskStore::new(isolated_gate(&e.data)),
        Hub::new(isolated_gate(&e.data)),
        RunnerConfig {
            claude_bin: Some(fake_claude()),
            env: vec![(
                "CORTEX_QWEN_BIN".into(),
                fake_qwen().to_string_lossy().into_owned(),
            )],
            relay: Some(PathBuf::from(env!("CARGO_BIN_EXE_cortex-tauri"))),
            ..RunnerConfig::default()
        },
    );
    app.set_host(Arc::new(Host {
        root: e.area.to_string_lossy().into_owned(),
    }));
    assert!(app.runs(Provider::Qwen) && app.runs(Provider::Claude));
    assert!(!app.runs(Provider::Grok));
    assert_eq!(
        app.chat_bin(&bot.id).unwrap().unwrap(),
        fake_qwen(),
        "a Qwen bot chat runs the configured Qwen"
    );
    assert!(app.reads_files(&bot.id), "Qwen's file read is verified");
    assert!(!e.claude_log.exists(), "never Claude in its place");
}

#[test]
fn a_qwen_chat_turn_failure_and_a_qwen_that_cannot_start_are_reported() {
    let e = env();
    let bot = e.qwen_bot("Qwen fails");
    let dir = e.store.dir(&bot.id).unwrap();
    let place = ProjectRef {
        id: bot.id.clone(),
        root_path: dir.to_string_lossy().into_owned(),
    };
    let s = e.chats.create(&place, Default::default()).unwrap();
    let c = Collector::new();
    e.chats
        .send(&place, &s.id, "x [scenario:error]", c.sink())
        .unwrap();
    let ev = c.wait_finished(Duration::from_secs(20));
    assert_eq!(c.status(), Some(TurnStatus::Failed));
    assert!(ev.iter().any(|e| matches!(e, ChatEvent::Failed { failure, .. } if failure.lines.iter().any(|l| l.contains("not found")))), "{ev:?}");
    let _ = &e.mcp_out;
    // A Qwen executable that is not there (never the login shell's: that would be the real one).
    let missing = BotRunner::new(
        Arc::clone(&e.store),
        TaskStore::new(isolated_gate(&e.data)),
        Hub::new(isolated_gate(&e.data)),
        RunnerConfig {
            claude_bin: Some(fake_claude()),
            env: vec![(
                "CORTEX_QWEN_BIN".into(),
                "/tmp/cortex-t22b-no-such-dir/qwen".into(),
            )],
            relay: Some(PathBuf::from(env!("CARGO_BIN_EXE_cortex-tauri"))),
            unverified_engines: true,
            ..RunnerConfig::default()
        },
    );
    missing.set_host(Arc::new(Host {
        root: "/tmp".into(),
    }));
    let err = missing
        .request(RunRequest {
            bot_id: bot.id.clone(),
            trigger: Trigger::Manual,
            prompt: "x".into(),
        })
        .unwrap_err();
    assert!(
        err.message().contains("Qwen Code failed to start"),
        "{}",
        err.message()
    );
    assert!(!e.claude_log.exists());
}
