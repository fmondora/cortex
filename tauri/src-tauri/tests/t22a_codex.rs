//! T22a (I16): Codex runs bot turns. The engine adapter's argv against the flags the README lists
//! (new thread, resume, read-only, MCP attach), the fake Codex accepting exactly those, event parsing
//! from fixture streams, session id and resume, denial mapping, the capability table following the
//! probe report, Claude's argv unchanged, and a Codex bot's automatic and chat turns end to end with
//! the fake Codex talking to the real `cortex_*` server through the relay. All under /tmp; never the
//! real `codex`.

mod common;

use common::*;
use cortex_tauri_lib::bots::engine::{
    self, CodexEngine, CodexLines, CortexServer, LineParser, TurnInput, CODEX_CONFIG_KEYS,
    CODEX_FLAGS,
};
use cortex_tauri_lib::bots::mcp::{BotHost, HostProject};
use cortex_tauri_lib::bots::model::*;
use cortex_tauri_lib::bots::runner::{BotRunner, RunRequest, RunnerConfig, Trigger};
use cortex_tauri_lib::bots::store::{self, BotStore, BotStoreConfig};
use cortex_tauri_lib::chat::archive::Archive;
use cortex_tauri_lib::chat::store::{ChatEvent, ChatStore, ProjectRef, TurnStatus};
use cortex_tauri_lib::chat::stream::{StreamEvent, StreamLine};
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
const BOT: &str = "B0B0B0B0-0000-4000-8000-0000000000B1";

fn fake_codex() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-codex")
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

/// The list assigned to `NAME = [` in the fake Codex (Python).
fn fake_list(name: &str) -> Vec<String> {
    let text = std::fs::read_to_string(fake_codex()).unwrap();
    let start = text.find(&format!("{name} = [")).expect("list in the fake") + name.len() + 3;
    let end = start + text[start..].find(']').unwrap() + 1;
    serde_json::from_str::<Vec<String>>(&text[start..end].replace('\n', " ")).unwrap()
}

/// Every flag and `-c` key in an argv (values of value flags skipped, positionals ignored).
fn used(args: &[String]) -> (Vec<String>, Vec<String>) {
    let mut flags = vec![];
    let mut keys = vec![];
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "exec" || a == "resume" || a.starts_with('-') {
            flags.push(a.clone());
        }
        if ["-c", "-m", "--sandbox"].contains(&a.as_str()) {
            if a == "-c" {
                keys.push(args[i + 1].split('=').next().unwrap().to_string());
            }
            i += 2;
            continue;
        }
        i += 1;
    }
    (flags, keys)
}

fn server() -> CortexServer {
    CortexServer {
        command: "/tmp/cortex relay/cortex-tauri".into(),
        args: vec!["--cortex-mcp".into(), "/tmp/x/abc.sock".into()],
        token: "TOKEN-123".into(),
    }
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

/// `codex login` in the bot's Codex home, as the user does once (I25): only its presence counts.
fn sign_in(data: &Path, bot: &str) {
    let home = CodexEngine::home(data, bot);
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(engine::CODEX_AUTH_FILE), "{}").unwrap();
}

fn after(args: &[String], flag: &str) -> Vec<String> {
    args.windows(2)
        .filter(|w| w[0] == flag)
        .map(|w| w[1].clone())
        .collect()
}

/* ---------- Flags: README, constants, fake, argv ---------- */

#[test]
fn readme_constants_and_fake_list_the_same_codex_flags() {
    let flags = readme_list("codex-flags");
    let keys = readme_list("codex-config");
    assert_eq!(flags, CODEX_FLAGS.to_vec(), "README vs CODEX_FLAGS");
    assert_eq!(
        keys,
        CODEX_CONFIG_KEYS.to_vec(),
        "README vs CODEX_CONFIG_KEYS"
    );
    assert_eq!(fake_list("FLAGS"), flags, "fake Codex vs README");
    assert_eq!(fake_list("CONFIG_KEYS"), keys, "fake Codex vs README");
}

#[test]
fn codex_new_turn_argv_uses_only_the_documented_flags() {
    let dirs = vec!["/tmp/area alfa".to_string()];
    let extra = TurnMcp::default();
    let cfg = PathBuf::from("/tmp/unused.json");
    let t = input(Some(("sid", false)), &cfg, &dirs, &extra);
    let a = CodexEngine::argv(&t, &server(), true);
    let (flags, keys) = used(&a);
    let readme_flags = readme_list("codex-flags");
    let readme_keys = readme_list("codex-config");
    for f in &flags {
        assert!(readme_flags.contains(f), "flag {f} not in the README");
    }
    for k in &keys {
        assert!(readme_keys.contains(k), "config key {k} not in the README");
    }
    assert_eq!(
        &a[..4],
        [
            "exec",
            "--json",
            "--skip-git-repo-check",
            "--ignore-user-config"
        ]
    );
    assert!(!a.contains(&"resume".to_string()));
    // Read-only turn; I25: OpenAI through the user's account, no local provider, no model unless
    // `bot.json` names one (Codex's default).
    assert_eq!(after(&a, "--sandbox"), vec!["read-only"]);
    for f in ["--oss", "--local-provider", "-m"] {
        assert!(!a.contains(&f.to_string()), "{f} in {a:?}");
    }
    // MCP attach: only `cortex`, the relay and its socket, the token by name.
    let c = after(&a, "-c");
    assert_eq!(
        c,
        vec![
            r#"mcp_servers.cortex.command="/tmp/cortex relay/cortex-tauri""#,
            r#"mcp_servers.cortex.args=["--cortex-mcp","/tmp/x/abc.sock"]"#,
            r#"mcp_servers.cortex.env_vars=["CORTEX_MCP_TOKEN"]"#,
            "mcp_servers.cortex.tool_timeout_sec=1800",
        ]
    );
    assert!(!a.iter().any(|x| x.contains("TOKEN-123")), "token in argv");
    // No writable extra folder: Codex's --add-dir means writable.
    assert!(!a.contains(&"--add-dir".to_string()));
    // The prompt: the bot's instructions, the read-only note, the areas, then the message.
    let p = a.last().unwrap();
    assert!(p.starts_with("<cortex_instructions>\nYou are “Tester”"));
    assert!(p.contains("# SOUL.md") && p.contains("read-only") && p.contains("- /tmp/area alfa"));
    assert!(p.ends_with("</cortex_instructions>\n\nWhat is new?"));
    // A model chosen in bot.json wins.
    let mut t2 = input(None, &cfg, &dirs, &extra);
    t2.model = Some("gpt-5.4-codex");
    assert_eq!(
        after(&CodexEngine::argv(&t2, &server(), true), "-m"),
        vec!["gpt-5.4-codex"]
    );
    t2.model = Some("  ");
    assert!(after(&CodexEngine::argv(&t2, &server(), true), "-m").is_empty());
    // A Codex bot saved before I25 with the local default: not an OpenAI model, left out.
    t2.model = Some(cortex_tauri_lib::agents::provider::DEFAULT_LOCAL_MODEL);
    assert!(after(&CodexEngine::argv(&t2, &server(), true), "-m").is_empty());
}

#[test]
fn codex_resume_argv_and_resume_only_when_confirmed() {
    let extra = TurnMcp::default();
    let cfg = PathBuf::from("/tmp/unused.json");
    let thread = "01a257a0-c9f5-79f3-ae74-1356f79a9a0d";
    let t = input(Some((thread, true)), &cfg, &[], &extra);
    let a = CodexEngine::argv(&t, &server(), true);
    let (flags, keys) = used(&a);
    for f in &flags {
        assert!(CODEX_FLAGS.contains(&f.as_str()), "flag {f}");
    }
    for k in &keys {
        assert!(CODEX_CONFIG_KEYS.contains(&k.as_str()), "key {k}");
    }
    assert_eq!(&a[..2], ["exec", "resume"]);
    // `exec resume` has none of these (its help): the same through config.
    for f in ["--oss", "--local-provider", "--sandbox"] {
        assert!(!a.contains(&f.to_string()), "{f} on resume");
    }
    let c = after(&a, "-c");
    assert_eq!(c[0], r#"sandbox_mode="read-only""#);
    assert!(!c.iter().any(|x| x.starts_with("model_provider")), "{c:?}");
    // The thread id, then the prompt: only the refreshed state, not the SOUL again.
    assert_eq!(a[a.len() - 2], thread);
    let p = a.last().unwrap();
    assert!(p.starts_with("<cortex_state>\n# Cortex state (now)\n\nAreas:"));
    assert!(!p.contains("SOUL"));
    assert!(p.ends_with("What is new?"));
    // Without a confirmed resume every turn is a new thread.
    let a = CodexEngine::argv(&t, &server(), false);
    assert!(!a.contains(&"resume".to_string()) && a.contains(&"--sandbox".to_string()));
    // The table says resume is confirmed: the public argv resumes.
    assert_eq!(capability(Provider::Codex).resume, Cap::Yes);
    assert_eq!(CodexEngine::arguments(&t, &server())[1], "resume");
}

#[cfg(unix)]
#[test]
fn codex_prepare_puts_the_token_and_its_own_home_in_the_environment() {
    let dir = tmp();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let cfg = dir.path().join("turn.json");
    std::fs::write(
        &cfg,
        r#"{"mcpServers":{"cortex":{"type":"stdio","command":"/x/relay","args":["--cortex-mcp","/x/s.sock"],"env":{"CORTEX_MCP_TOKEN":"SECRET-TOKEN"}}}}"#,
    )
    .unwrap();
    let extra = TurnMcp::default();
    let t = input(None, &cfg, &[], &extra);
    // I25: not signed in for this bot: no turn, and the error says the command with the bot's home.
    let home = data.join("engines/codex").join(BOT);
    let Err(err) = engine::adapter(Provider::Codex).unwrap().prepare(&t, &data) else {
        panic!("a turn without Codex's sign-in");
    };
    assert!(matches!(err, CortexError::NotAvailable(_)), "{err:?}");
    assert!(
        err.message()
            .contains(&format!("CODEX_HOME='{}' codex login", home.display())),
        "{}",
        err.message()
    );
    sign_in(&data, BOT);
    let p = engine::adapter(Provider::Codex)
        .unwrap()
        .prepare(&t, &data)
        .unwrap();
    assert!(!p.args.iter().any(|a| a.contains("SECRET-TOKEN")));
    let home = data.join("engines/codex").join(BOT);
    assert_eq!(
        p.env,
        vec![
            (
                "CODEX_HOME".to_string(),
                home.to_string_lossy().into_owned()
            ),
            ("CORTEX_MCP_TOKEN".to_string(), "SECRET-TOKEN".to_string()),
        ]
    );
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        std::fs::metadata(&home).unwrap().permissions().mode() & 0o777,
        0o700
    );
    // A configuration without `cortex` does not start a turn.
    std::fs::write(&cfg, r#"{"mcpServers":{"other":{"command":"x"}}}"#).unwrap();
    assert!(engine::adapter(Provider::Codex)
        .unwrap()
        .prepare(&t, &data)
        .is_err());
}

#[test]
fn codex_resumes_only_a_thread_of_this_bot() {
    let dir = tmp();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let cfg = dir.path().join("turn.json");
    std::fs::write(
        &cfg,
        r#"{"mcpServers":{"cortex":{"command":"/x/relay","args":["--cortex-mcp","/x/s.sock"],"env":{"CORTEX_MCP_TOKEN":"t"}}}}"#,
    )
    .unwrap();
    let extra = TurnMcp::default();
    let eng = engine::adapter(Provider::Codex).unwrap();
    sign_in(&data, BOT);
    // A Claude session id (the bot was on Claude before): a new thread, not a failing resume.
    let claude = "5c1b8f0e-3b7a-4c55-9b51-2f8f3e1a0c11";
    let a = eng
        .prepare(&input(Some((claude, true)), &cfg, &[], &extra), &data)
        .unwrap()
        .args;
    assert!(!a.contains(&"resume".to_string()), "{a:?}");
    // Its own thread, as Codex keeps it: resumed.
    let thread = "01a257a0-c9f5-79f3-ae74-1356f79a9a0d";
    let day = CodexEngine::home(&data, BOT).join("sessions/2026/12/08");
    std::fs::create_dir_all(&day).unwrap();
    std::fs::write(
        day.join(format!("rollout-2026-12-08T22-48-04-{thread}.jsonl")),
        "{}",
    )
    .unwrap();
    let a = eng
        .prepare(&input(Some((thread, true)), &cfg, &[], &extra), &data)
        .unwrap()
        .args;
    assert_eq!(&a[..2], ["exec", "resume"]);
    assert_eq!(a[a.len() - 2], thread);
    // I25: a thread recorded on OpenAI is resumed; one recorded on the local Ollama model is not (the
    // chat starts a new thread on OpenAI instead of going back to Ollama).
    let rollout = day.join(format!("rollout-2026-12-08T22-48-04-{thread}.jsonl"));
    let meta = |provider: &str| {
        format!(
            "{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{thread}\",\"model_provider\":\"{provider}\"}}}}\n{{\"type\":\"turn\"}}\n"
        )
    };
    let home = CodexEngine::home(&data, BOT);
    std::fs::write(&rollout, meta("openai")).unwrap();
    assert!(CodexEngine::has_thread(&home, thread));
    std::fs::write(&rollout, meta("ollama")).unwrap();
    assert!(!CodexEngine::has_thread(&home, thread));
    let a = eng
        .prepare(&input(Some((thread, true)), &cfg, &[], &extra), &data)
        .unwrap()
        .args;
    assert!(
        !a.contains(&"resume".to_string()),
        "an Ollama thread resumed: {a:?}"
    );
    // Another bot's thread is not this bot's.
    assert!(!CodexEngine::has_thread(
        &CodexEngine::home(&data, A),
        thread
    ));
    assert!(!CodexEngine::has_thread(
        &CodexEngine::home(&data, BOT),
        "../x"
    ));
}

/* ---------- The fake Codex ---------- */

fn run_fake(
    args: &[String],
    scenario: &str,
    log: &Path,
    extra_env: &[(&str, &str)],
) -> (i32, String, String) {
    let mut c = Command::new(fake_codex());
    c.args(args)
        .env("FAKE_CODEX_SCENARIO", scenario)
        .env("FAKE_CODEX_LOG", log)
        .env_remove("CORTEX_MCP_TOKEN");
    for (k, v) in extra_env {
        c.env(k, v);
    }
    let out = c.output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn fake_codex_accepts_the_adapter_argv_and_refuses_anything_else() {
    let dir = tmp();
    let log = dir.path().join("codex.log");
    let extra = TurnMcp::default();
    let cfg = PathBuf::from("/tmp/unused.json");
    let new = CodexEngine::argv(&input(None, &cfg, &[], &extra), &server(), true);
    let (code, out, err) = run_fake(&new, "ok", &log, &[("CORTEX_MCP_TOKEN", "t")]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("turn.completed"));
    let thread = "11111111-2222-4333-8444-555555555555";
    let resumed = CodexEngine::argv(
        &input(Some((thread, true)), &cfg, &[], &extra),
        &server(),
        true,
    );
    let (code, out, err) = run_fake(&resumed, "ok", &log, &[]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains(thread));
    // The log: argv, the cortex server it got, whether the token variable was set (never its value).
    let lines: Vec<Value> = std::fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(
        lines[0]["mcp"]["command"],
        json!("/tmp/cortex relay/cortex-tauri")
    );
    assert_eq!(
        lines[0]["mcp"]["args"],
        json!(["--cortex-mcp", "/tmp/x/abc.sock"])
    );
    assert_eq!(
        lines[0]["mcp"]["envVars"],
        json!({"CORTEX_MCP_TOKEN": true})
    );
    assert_eq!(
        lines[1]["mcp"]["envVars"],
        json!({"CORTEX_MCP_TOKEN": false})
    );
    assert_eq!(lines[1]["resume"], json!(thread));
    // Anything not documented exits 2, as the real CLI would.
    let with = |mut a: Vec<String>, at: usize, extra: &[&str]| {
        for (i, x) in extra.iter().enumerate() {
            a.insert(at + i, x.to_string());
        }
        a
    };
    for bad in [
        with(new.clone(), 1, &["--add-dir", "/tmp"]),
        with(new.clone(), 1, &["--full-auto"]),
        with(new.clone(), 1, &["-c", "approval_policy=\"never\""]),
        with(resumed.clone(), 2, &["--sandbox", "read-only"]),
        with(resumed.clone(), 2, &["--oss"]),
        vec!["review".to_string(), "x".to_string()],
    ] {
        let (code, _, err) = run_fake(&bad, "ok", &log, &[]);
        assert_eq!(code, 2, "{bad:?} accepted");
        assert!(err.starts_with("error: "), "{err}");
    }
}

fn parse(out: &str) -> (Vec<StreamEvent>, usize) {
    let mut p = CodexLines::default();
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

fn result(ev: &[StreamEvent]) -> cortex_tauri_lib::chat::stream::TurnResult {
    ev.iter()
        .find_map(|e| match e {
            StreamEvent::Result(r) => Some(r.clone()),
            _ => None,
        })
        .expect("a final result")
}

#[test]
fn fake_codex_streams_parse_into_the_same_turn_events() {
    let dir = tmp();
    let log = dir.path().join("codex.log");
    let extra = TurnMcp::default();
    let cfg = PathBuf::from("/tmp/unused.json");
    let new = CodexEngine::argv(&input(None, &cfg, &[], &extra), &server(), true);
    // ok: session id, text, final.
    let (_, out, _) = run_fake(&new, "ok", &log, &[]);
    let (ev, bad) = parse(&out);
    assert_eq!(bad, 0);
    let StreamEvent::SessionStarted { id, .. } = &ev[0] else {
        panic!("{ev:?}")
    };
    let r = result(&ev);
    assert!(!r.is_error);
    assert_eq!(r.session_id.as_ref(), Some(id));
    assert!(ev.contains(&StreamEvent::AssistantText(format!(
        "Hello from Codex (new {id})"
    ))));
    // Resume: the same thread id comes back.
    let resumed = CodexEngine::argv(&input(Some((id, true)), &cfg, &[], &extra), &server(), true);
    let (_, out, _) = run_fake(&resumed, "ok", &log, &[]);
    assert_eq!(result(&parse(&out).0).session_id.as_ref(), Some(id));
    // error: an API error line and a failed result; the process exits 1.
    let (code, out, _) = run_fake(&new, "error", &log, &[]);
    assert_eq!(code, 1);
    let (ev, _) = parse(&out);
    assert!(ev
        .iter()
        .any(|e| matches!(e, StreamEvent::ApiError { text, .. } if text.contains("not found"))));
    let r = result(&ev);
    assert!(r.is_error && r.errors[0].contains("not found"));
    // truncated: a cut line counted, the rest still parsed.
    let (_, out, _) = run_fake(&new, "truncated", &log, &[]);
    let (ev, bad) = parse(&out);
    assert_eq!(bad, 1);
    assert_eq!(result(&ev).text.as_deref(), Some("After a cut line."));
    // denial: a declined command → a tool denial and a structured denial.
    let (_, out, _) = run_fake(&new, "denial", &log, &[]);
    let (ev, _) = parse(&out);
    assert!(ev.contains(&StreamEvent::ToolDenied {
        id: "item_c1".into()
    }));
    let d = result(&ev).denials;
    assert_eq!(d.len(), 1);
    assert_eq!(
        (d[0].tool_name.as_str(), d[0].detail.as_str()),
        ("Bash", "touch x")
    );
}

/* ---------- Claude unchanged, capability from the probe ---------- */

#[test]
fn claude_argv_is_the_pre_t22a_one() {
    let extra = TurnMcp::default();
    let cfg = PathBuf::from("/tmp/c.json");
    let dirs = vec!["/a".to_string(), "/b".to_string()];
    let mut t = input(Some(("sid", false)), &cfg, &dirs, &extra);
    t.prompt = "-hi";
    t.system = "SYS";
    t.model = Some(" sonnet ");
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert_eq!(
        engine::claude_arguments(&t),
        s(&[
            "-p",
            " -hi",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            "--session-id",
            "sid",
            "--append-system-prompt",
            "SYS",
            "--permission-mode",
            "default",
            "--setting-sources",
            "user",
            "--mcp-config",
            "/tmp/c.json",
            "--strict-mcp-config",
            "--tools",
            "Read,Glob,Grep",
            "--allowedTools",
            "Read Glob Grep mcp__cortex",
            "--disallowedTools",
            "Bash Edit Write MultiEdit NotebookEdit WebFetch WebSearch",
            "--add-dir",
            "/a",
            "--add-dir",
            "/b",
            "--model",
            "sonnet",
        ])
    );
    t.session = Some(("sid", true));
    t.model = None;
    let a = engine::claude_arguments(&t);
    assert_eq!(&a[6..8], ["--resume", "sid"]);
    assert!(!a.contains(&"--model".to_string()));
}

#[test]
fn codex_capability_follows_the_probe_report() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../engines-probe.json");
    let report: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let c = capability(Provider::Codex);
    let codex = &report["codex"];
    if codex["status"] == json!("missing") {
        assert!(!c.runs);
        return;
    }
    let probe = |k: &str| codex["capabilities"][k]["value"] == json!("yes");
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
            codex["capabilities"][k]
        );
    }
    assert_eq!(
        c.runs,
        probe("headless") && probe("streamJson") && probe("mcpPerTurn")
    );
    // I25: OpenAI's models through the user's account: no local default, Codex picks.
    assert_eq!(c.default_model, None);
    // `supports` / `clamp` unchanged: «Approve for me» needs structured denials.
    assert!(!c.supports(PermissionMode::ApproveForMe));
    assert_eq!(
        c.clamp(PermissionMode::ApproveForMe),
        PermissionMode::AcceptEdits
    );
    assert!(c.supports(PermissionMode::Ask) && c.supports(PermissionMode::AcceptEdits));
    assert!(engine::engine_for(Provider::Codex).is_some());
    // T22b: Qwen Code runs too; Grok is still unverified.
    assert!(engine::engine_for(Provider::Grok).is_none());
}

/* ---------- A Codex bot end to end (fake Codex, real cortex_* server) ---------- */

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
    let log = dir.path().join("codex.log");
    let claude_log = dir.path().join("claude.log");
    let mcp_out = dir.path().join("mcp-out.jsonl");
    let fake_env: Vec<(String, String)> = vec![
        (
            "CORTEX_CODEX_BIN".into(),
            fake_codex().to_string_lossy().into_owned(),
        ),
        ("FAKE_CODEX_SCENARIO".into(), "cortex".into()),
        ("FAKE_CODEX_LOG".into(), log.to_string_lossy().into_owned()),
        (
            "FAKE_CODEX_MCP_OUT".into(),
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
            // Claude is the fake too: a Codex bot that started it would show in its log.
            claude_bin: Some(fake_claude()),
            env: fake_env.clone(),
            kill_timeout: Duration::from_millis(800),
            relay: Some(PathBuf::from(env!("CARGO_BIN_EXE_cortex-tauri"))),
            turn_timeout: Duration::from_secs(20),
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
        store,
        runner,
        chats,
        log,
        claude_log,
        mcp_out,
    }
}

impl Env {
    fn codex_bot(&self, name: &str) -> BotConfig {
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
            provider: Provider::Codex,
            model: None,
        };
        let bot = self.store.create(d).unwrap().1;
        sign_in(&self.data, &bot.id.to_uppercase());
        bot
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
fn a_codex_bot_runs_an_automatic_turn_and_calls_cortex() {
    let e = env();
    let bot = e.codex_bot("Codex tester");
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
    // The real server answered the call (through the relay, with the forwarded token).
    let out = std::fs::read_to_string(&e.mcp_out).unwrap();
    assert!(out.contains("\"id\":2") && out.contains("alfa"), "{out}");
    let runs = e.runs();
    assert_eq!(runs.len(), 1);
    let r = &runs[0];
    assert_eq!(r["argv"][0], json!("exec"));
    assert_eq!(r["mcp"]["envVars"], json!({"CORTEX_MCP_TOKEN": true}));
    assert_eq!(
        r["codexHome"],
        json!(e
            .data
            .join("engines/codex")
            .join(bot.id.to_uppercase())
            .to_string_lossy())
    );
    assert_eq!(
        Path::new(r["cwd"].as_str().unwrap())
            .canonicalize()
            .unwrap(),
        e.store.dir(&bot.id).unwrap().canonicalize().unwrap()
    );
    assert!(!e.claude_log.exists(), "Claude ran for a Codex bot");
    // Nothing of the turn left in .run/.
    let run = e.data.join(".run");
    assert!(!run.is_dir() || std::fs::read_dir(&run).unwrap().next().is_none());
}

#[test]
fn a_codex_bot_chat_starts_a_thread_then_resumes_it() {
    let e = env();
    let bot = e.codex_bot("Codex chat");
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
    assert!(text.starts_with("Hello from Codex (new "), "{text}");
    let thread = text
        .trim_start_matches("Hello from Codex (new ")
        .trim_end_matches(')')
        .to_string();
    let file: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("chats").join(format!("{}.json", s.id))).unwrap(),
    )
    .unwrap();
    assert_eq!(file["conversation"]["claudeSessionID"], json!(thread));
    assert!(eventually(Duration::from_secs(5), || !e
        .runner
        .is_active(&bot.id)));
    let c2 = Collector::new();
    e.chats
        .send(&place, &s.id, "again [scenario:cortex]", c2.sink())
        .unwrap();
    let ev = c2.wait_finished(Duration::from_secs(20));
    assert_eq!(c2.status(), Some(TurnStatus::Complete), "{ev:?}");
    // The tool call shows in the transcript as with Claude.
    assert!(ev.iter().any(|e| matches!(e, ChatEvent::ToolStarted { tool, .. } if tool.name == "mcp__cortex__cortex_list_projects")), "{ev:?}");
    let runs = e.runs();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0]["resume"], Value::Null);
    assert_eq!(runs[1]["resume"], json!(thread));
    assert_eq!(runs[1]["argv"][0], json!("exec"));
    assert_eq!(runs[1]["argv"][1], json!("resume"));
    assert!(!e.claude_log.exists(), "Claude ran for a Codex bot");
    // Both chat turns logged, the second with its cortex_* call.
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
fn a_codex_chat_turn_failure_and_a_codex_that_cannot_start_are_reported() {
    let e = env();
    let bot = e.codex_bot("Codex fails");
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
    // A Codex executable that is not there (never the login shell's: that would be the real one).
    let missing = BotRunner::new(
        Arc::clone(&e.store),
        TaskStore::new(isolated_gate(&e.data)),
        Hub::new(isolated_gate(&e.data)),
        RunnerConfig {
            claude_bin: Some(fake_claude()),
            env: vec![(
                "CORTEX_CODEX_BIN".into(),
                "/tmp/cortex-t22a-no-such-dir/codex".into(),
            )],
            relay: Some(PathBuf::from(env!("CARGO_BIN_EXE_cortex-tauri"))),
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
        err.message().contains("Codex failed to start"),
        "{}",
        err.message()
    );
    // I36: a Codex that is a Node script with no `node` (its `#!` names one that is not there): the
    // run fails before it starts, with what to do.
    let scripts = tmp();
    let no_node = scripts.path().join("codex");
    std::fs::write(&no_node, "#!/tmp/cortex-t22a-no-such-dir/node\n").unwrap();
    let needs_node = BotRunner::new(
        Arc::clone(&e.store),
        TaskStore::new(isolated_gate(&e.data)),
        Hub::new(isolated_gate(&e.data)),
        RunnerConfig {
            claude_bin: Some(fake_claude()),
            env: vec![(
                "CORTEX_CODEX_BIN".into(),
                no_node.to_string_lossy().into_owned(),
            )],
            relay: Some(PathBuf::from(env!("CARGO_BIN_EXE_cortex-tauri"))),
            ..RunnerConfig::default()
        },
    );
    needs_node.set_host(Arc::new(Host {
        root: "/tmp".into(),
    }));
    let err = needs_node
        .request(RunRequest {
            bot_id: bot.id.clone(),
            trigger: Trigger::Manual,
            prompt: "x".into(),
        })
        .unwrap_err();
    assert!(
        err.message().starts_with("Codex needs Node.js:")
            && err.message().contains("CORTEX_CODEX_BIN"),
        "{}",
        err.message()
    );
    assert!(!e.claude_log.exists());
}
