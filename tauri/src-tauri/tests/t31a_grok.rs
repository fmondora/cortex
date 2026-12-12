//! T31a (I31): Grok Build on the engine trait, and the capability table held to the probe's evidence.
//! The adapter's argv against the flags the README lists (new session, resume, read-only, MCP
//! attach, an area chat with no server), its environment and the config it writes in the owner's
//! Grok home (no secret in it), the sign-in check, the fake Grok accepting exactly those flags,
//! `GrokLines` on fixture streams in the shape Grok's shipped docs give (text, tool calls, result,
//! error, cut line, resume id, denials), and `engines_probe_matches_capability`: every probed
//! engine's capabilities equal what `engines-probe.json` records. All under /tmp; never the real `grok`.
#![cfg(unix)]

mod common;

use common::*;
use cortex_tauri_lib::bots::engine::{
    self, GrokEngine, GrokLines, LineParser, TurnInput, GROK_ENV, GROK_FLAGS,
};
use cortex_tauri_lib::bots::model::*;
use cortex_tauri_lib::chat::model::DenialKind;
use cortex_tauri_lib::chat::stream::{StreamEvent, StreamLine, TurnResult};
use cortex_tauri_lib::error::CortexError;
use cortex_tauri_lib::mcp_registry::scope::TurnMcp;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

const BOT: &str = "B0B0B0B0-0000-4000-8000-0000000000B3";
const SID: &str = "0199a213-81c0-7800-8aa1-bbab2a035a53";

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn fake_grok() -> PathBuf {
    manifest().join("tests/fixtures/fake-grok")
}

fn readme() -> String {
    std::fs::read_to_string(manifest().join("../README.md")).unwrap()
}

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

fn fake_list(name: &str) -> Vec<String> {
    let text = std::fs::read_to_string(fake_grok()).unwrap();
    let start = text.find(&format!("{name} = [")).expect("list in the fake") + name.len() + 3;
    let end = start + text[start..].find(']').unwrap() + 1;
    serde_json::from_str::<Vec<String>>(&text[start..end].replace('\n', " ")).unwrap()
}

fn input<'a>(
    session: Option<(&'a str, bool)>,
    cfg: Option<&'a Path>,
    dirs: &'a [String],
    extra: &'a TurnMcp,
    area_chat: bool,
) -> TurnInput<'a> {
    TurnInput {
        bot_id: BOT,
        prompt: "What is new?",
        system: "You are “Tester”, a Cortex bot.",
        state: "",
        add_dirs: dirs,
        model: None,
        session,
        mcp_config: cfg,
        extra,
        cwd: Path::new("/tmp"),
        area_chat,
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

/// `(flag, value)` pairs of an argv (booleans with `None`).
fn pairs(args: &[String]) -> Vec<(String, Option<String>)> {
    let bools = ["--disable-web-search", "--no-subagents", "--no-memory"];
    let mut out = vec![];
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        assert!(a.starts_with('-'), "positional {a:?} in {args:?}");
        if bools.contains(&a.as_str()) {
            out.push((a.clone(), None));
            i += 1;
        } else {
            out.push((a.clone(), Some(args[i + 1].clone())));
            i += 2;
        }
    }
    out
}

fn values(args: &[String], flag: &str) -> Vec<String> {
    pairs(args)
        .into_iter()
        .filter(|(f, _)| f == flag)
        .filter_map(|(_, v)| v)
        .collect()
}

/* ---------- Flags: README, constants, fake, argv ---------- */

#[test]
fn readme_constants_and_fake_list_the_same_grok_flags() {
    let readme_flags = readme_list("grok-flags");
    assert_eq!(readme_flags, GROK_FLAGS.to_vec(), "README vs GROK_FLAGS");
    assert_eq!(fake_list("FLAGS"), readme_flags, "fake vs README");
    assert_eq!(
        readme_list("grok-env"),
        GROK_ENV.to_vec(),
        "README vs GROK_ENV"
    );
}

#[test]
fn grok_argv_uses_only_the_documented_flags_read_only_and_with_the_cortex_server() {
    let dir = tmp();
    let cfg = turn_config(dir.path(), "TOKEN-1");
    let extra = TurnMcp::default();
    let dirs = vec!["/areas/alfa".to_string()];
    let new = GrokEngine::argv(
        &input(Some((SID, false)), Some(&cfg), &dirs, &extra, false),
        false,
        true,
    );
    for (f, _) in pairs(&new) {
        assert!(GROK_FLAGS.contains(&f.as_str()), "{f} not documented");
    }
    assert_eq!(values(&new, "-p"), vec!["What is new?"]);
    assert_eq!(values(&new, "--output-format"), vec!["stream-json"]);
    assert_eq!(values(&new, "-s"), vec![SID]);
    assert!(values(&new, "-r").is_empty());
    assert_eq!(values(&new, "--permission-mode"), vec!["default"]);
    assert_eq!(values(&new, "--allow"), vec!["MCPTool(cortex__*)"]);
    assert_eq!(values(&new, "--deny"), vec!["Bash", "Edit", "Write"]);
    for b in ["--disable-web-search", "--no-subagents", "--no-memory"] {
        assert!(new.contains(&b.to_string()), "{b}");
    }
    let rules = values(&new, "--rules").remove(0);
    assert!(rules.starts_with("You are “Tester”"));
    assert!(
        rules.contains("read-only") && rules.contains("- /areas/alfa"),
        "{rules}"
    );
    assert!(rules.contains("cortex_*"));
    // Never the token, the MCP file or the socket in argv.
    let joined = new.join(" ");
    assert!(
        !joined.contains("TOKEN-1") && !joined.contains("s.sock") && !joined.contains("turn.json")
    );
    // No `--add-dir` (refused for an untrusted folder, not with -r): the areas are in the rules.
    assert!(!new.contains(&"--add-dir".to_string()));
    assert!(values(&new, "-m").is_empty());

    // Resume: only a known session, only once the probe confirmed resume.
    let again = input(Some((SID, true)), Some(&cfg), &[], &extra, false);
    assert_eq!(
        values(&GrokEngine::argv(&again, true, true), "-r"),
        vec![SID]
    );
    let unconfirmed = GrokEngine::argv(&again, true, false);
    assert!(values(&unconfirmed, "-r").is_empty() && values(&unconfirmed, "-s").is_empty());
    // An unknown session (a Claude chat before): a new one named with the chat's id.
    assert_eq!(
        values(&GrokEngine::argv(&again, false, true), "-s"),
        vec![SID]
    );
    // Uppercase ids (Cortex writes UUIDs so) go lowercase, as Grok's own.
    let upper = SID.to_uppercase();
    let up = input(Some((&upper, false)), Some(&cfg), &[], &extra, false);
    assert_eq!(values(&GrokEngine::argv(&up, false, true), "-s"), vec![SID]);
    // A model only when the bot names one.
    let mut m = input(None, Some(&cfg), &[], &extra, false);
    m.model = Some("grok-4.6");
    assert_eq!(
        values(&GrokEngine::argv(&m, false, true), "-m"),
        vec!["grok-4.6"]
    );

    // T31c: an area chat's turn has no server: every MCP tool denied, no allow rule.
    let area = GrokEngine::argv(
        &input(Some((SID, false)), None, &[], &extra, true),
        false,
        true,
    );
    assert!(values(&area, "--allow").is_empty());
    assert_eq!(
        values(&area, "--deny"),
        vec!["MCPTool", "Bash", "Edit", "Write"]
    );
    let rules = values(&area, "--rules").remove(0);
    assert!(
        rules.contains("This chat is read-only") && !rules.contains("cortex_*"),
        "{rules}"
    );
}

#[test]
fn grok_prepare_signs_in_writes_the_config_without_a_secret_and_sets_its_home() {
    let dir = tmp();
    let data = dir.path().join("data");
    let cfg = turn_config(dir.path(), "TOKEN-SECRET-9");
    let extra = TurnMcp::default();
    let eng = engine::adapter(Provider::Grok).unwrap();
    let t = input(Some((SID, false)), Some(&cfg), &[], &extra, false);
    // Not signed in: the turn does not start and the error says the command, with the path.
    let home = GrokEngine::home(&data, BOT);
    let err = eng.prepare(&t, &data).unwrap_err();
    let CortexError::NotAvailable(msg) = &err else {
        panic!("{err:?}")
    };
    assert!(
        msg.contains(&format!("HOME='{}' grok login", home.display())) && msg.contains("this bot"),
        "{msg}"
    );
    assert_eq!(home, data.join("engines/grok").join(BOT));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&home).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
    }
    // Signed in (`grok login` leaves `.grok/auth.json`; only its presence counts).
    std::fs::write(home.join(".grok/auth.json"), "{}").unwrap();
    let p = eng.prepare(&t, &data).unwrap();
    let env: std::collections::HashMap<_, _> = p.env.iter().cloned().collect();
    assert_eq!(env["HOME"], home.to_string_lossy());
    assert_eq!(env["GROK_HOME"], home.join(".grok").to_string_lossy());
    assert_eq!(env["CORTEX_MCP_TOKEN"], "TOKEN-SECRET-9");
    assert_eq!(env["CORTEX_MCP_SOCKET"], "/x/s.sock");
    for (k, _) in &p.env {
        assert!(GROK_ENV.contains(&k.as_str()), "{k} not documented");
    }
    let toml = std::fs::read_to_string(home.join(".grok/config.toml")).unwrap();
    assert_eq!(toml, GrokEngine::config_toml(Some("/x/relay")));
    assert!(
        toml.contains("[mcp_servers.cortex]\ncommand = \"/x/relay\""),
        "{toml}"
    );
    assert!(
        toml.contains(r#"args = ["--cortex-mcp", "${CORTEX_MCP_SOCKET}"]"#),
        "{toml}"
    );
    assert!(toml.contains("[mcp_servers.cortex.env]\nCORTEX_MCP_TOKEN = \"${CORTEX_MCP_TOKEN}\""));
    assert!(
        toml.contains("[compat.claude]\nmcps = false")
            && toml.contains("[compat.cursor]\nmcps = false")
    );
    assert!(
        !toml.contains("TOKEN-SECRET-9") && !toml.contains("s.sock"),
        "no secret, no socket"
    );
    assert!(!p.args.join(" ").contains("TOKEN-SECRET-9"));

    // The same shape the CLI's own `grok mcp add` wrote in the probe's fake home.
    let report: Value = serde_json::from_str(
        &std::fs::read_to_string(manifest().join("../engines-probe.json")).unwrap(),
    )
    .unwrap();
    if let Some(cli) = report["grok"]["mcpConfig"]["text"].as_str() {
        for line in [
            "[mcp_servers.cortex]",
            "command = ",
            "args = [",
            "enabled = true",
            "[mcp_servers.cortex.env]",
            "CORTEX_MCP_TOKEN = ",
        ] {
            assert!(cli.contains(line) && toml.contains(line), "{line:?}");
        }
    }

    // T31c: an area chat: no server, the area's words, no token.
    let a = input(Some((SID, false)), None, &[], &extra, true);
    let p = eng.prepare(&a, &data).unwrap();
    assert!(p
        .env
        .iter()
        .all(|(k, _)| k != "CORTEX_MCP_TOKEN" && k != "CORTEX_MCP_SOCKET"));
    let toml = std::fs::read_to_string(home.join(".grok/config.toml")).unwrap();
    assert!(!toml.contains("mcp_servers"), "{toml}");
}

#[test]
fn grok_resumes_only_a_session_in_the_owners_home() {
    let dir = tmp();
    let home = dir.path();
    assert!(!GrokEngine::has_session(home, SID));
    std::fs::create_dir_all(home.join(".grok/sessions/-tmp-bot").join(SID)).unwrap();
    assert!(GrokEngine::has_session(home, SID));
    assert!(GrokEngine::has_session(home, &SID.to_uppercase()));
    assert!(!GrokEngine::has_session(home, "../../etc"));
}

/* ---------- The fake Grok ---------- */

fn run_fake(
    args: &[String],
    scenario: &str,
    log: &Path,
    home: &Path,
    cwd: &Path,
) -> (i32, String, String) {
    let out = Command::new(fake_grok())
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("FAKE_GROK_SCENARIO", scenario)
        .env("FAKE_GROK_LOG", log)
        .env("HOME", home)
        .env("GROK_HOME", home.join(".grok"))
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn fake_grok_accepts_the_adapter_argv_and_refuses_anything_else() {
    let dir = tmp();
    let log = dir.path().join("grok.log");
    let home = dir.path().join("home");
    let cfg = turn_config(dir.path(), "TOKEN-123");
    let extra = TurnMcp::default();
    let new = GrokEngine::argv(
        &input(Some((SID, false)), Some(&cfg), &[], &extra, false),
        false,
        true,
    );
    let (code, out, err) = run_fake(&new, "ok", &log, &home, dir.path());
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("\"type\": \"result\""), "{out}");
    let resumed = GrokEngine::argv(
        &input(Some((SID, true)), Some(&cfg), &[], &extra, false),
        true,
        true,
    );
    let (code, out, err) = run_fake(&resumed, "ok", &log, &home, dir.path());
    assert_eq!(code, 0, "{err}");
    assert!(out.contains(&format!("resumed {SID}")), "{out}");
    let lines: Vec<Value> = std::fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines[0]["sessionId"], json!(SID));
    assert_eq!(lines[1]["resume"], json!(SID));
    assert_eq!(lines[0]["deny"], json!(["Bash", "Edit", "Write"]));
    // A second `-s` of the same id fails as the real CLI's help says (the id must be new).
    let (code, _, err) = run_fake(&new, "ok", &log, &home, dir.path());
    assert_eq!(code, 1, "{err}");
    // A resume of a session that is not there fails.
    let other = "11111111-2222-4333-8444-555555555555";
    let lost = GrokEngine::argv(
        &input(Some((other, true)), Some(&cfg), &[], &extra, false),
        true,
        true,
    );
    let (code, _, err) = run_fake(&lost, "ok", &log, &home, dir.path());
    assert_eq!(code, 1);
    assert!(err.contains("no session found"), "{err}");
    let with = |mut a: Vec<String>, at: usize, extra: &[&str]| {
        for (i, x) in extra.iter().enumerate() {
            a.insert(at + i, x.to_string());
        }
        a
    };
    let fresh = GrokEngine::argv(&input(None, Some(&cfg), &[], &extra, false), false, true);
    for bad in [
        with(fresh.clone(), 2, &["--always-approve"]),
        with(fresh.clone(), 2, &["--add-dir", "/tmp"]),
        with(fresh.clone(), 2, &["--sandbox", "read-only"]),
        with(fresh.clone(), 2, &["--tools", "read_file"]),
        with(fresh.clone(), 2, &["--permission-mode", "plan"]),
        with(fresh.clone(), 0, &["What is new?"]),
        fresh[2..].to_vec(),
    ] {
        let (code, _, err) = run_fake(&bad, "ok", &log, &home, dir.path());
        assert_ne!(code, 0, "{bad:?} accepted");
        assert!(!err.is_empty(), "{bad:?}");
    }
}

fn parse(out: &str) -> (Vec<StreamEvent>, usize) {
    let mut p = GrokLines::default();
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

/// The example stream of `user-guide/14-headless-mode.md` («stream-json»), as the docs shipped with
/// grok 1.0.106 print it.
const DOCS_STREAM: &str = r#"{"type":"system","subtype":"init","apiKeySource":"env","cwd":"/repo","session_id":"sess-1","model":"grok-4","permissionMode":"default"}
{"type":"user","message":{"role":"user","content":[{"type":"text","text":"list the files"}]},"session_id":"sess-1"}
{"type":"thinking","subtype":"delta","text":"The user wants a listing.","session_id":"sess-1","timestamp_ms":1700000000000}
{"type":"thinking","subtype":"completed","session_id":"sess-1","timestamp_ms":1700000000000}
{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Listing them."}]},"session_id":"sess-1","model_call_id":"msg-1","timestamp_ms":1700000000000}
{"type":"tool_call","subtype":"started","call_id":"call-1","tool_call":{"shellToolCall":{"args":{"command":"ls"}},"startedAtMs":"1700000000000"},"model_call_id":"msg-1","session_id":"sess-1","timestamp_ms":1700000000000}
{"type":"tool_call","subtype":"completed","call_id":"call-1","tool_call":{"shellToolCall":{"args":{"command":"ls"},"result":{"success":{"command":"ls","stdout":"a.rs\n","outputTruncated":false,"outputTotalBytes":"5"},"isBackground":false}},"startedAtMs":"1700000000000","completedAtMs":"1700000000000"},"model_call_id":"msg-1","session_id":"sess-1","timestamp_ms":1700000000000}
{"type":"tool_call","subtype":"started","call_id":"call-2","tool_call":{"readToolCall":{"args":{"path":"/home/user/repo/src/main.rs","offset":1,"limit":20}},"startedAtMs":"1700000000000"},"model_call_id":"msg-1","session_id":"sess-1","timestamp_ms":1700000000000}
{"type":"tool_call","subtype":"completed","call_id":"call-2","tool_call":{"readToolCall":{"args":{"path":"/home/user/repo/src/main.rs","offset":1,"limit":20},"result":{"success":{"content":"fn main() {}\n","totalLines":1,"path":"/home/user/repo/src/main.rs"}}},"startedAtMs":"1700000000000","completedAtMs":"1700000000000"},"model_call_id":"msg-1","session_id":"sess-1","timestamp_ms":1700000000000}
{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"One file: a.rs"}]},"session_id":"sess-1"}
{"type":"result","subtype":"success","duration_ms":4242,"duration_api_ms":4242,"is_error":false,"result":"Listing them.One file: a.rs","session_id":"sess-1","request_id":"req-1","usage":{"inputTokens":30,"outputTokens":7,"cacheReadTokens":60,"cacheWriteTokens":10,"reasoningTokens":3}}"#;

#[test]
fn grok_lines_read_the_documented_stream() {
    let (ev, bad) = parse(DOCS_STREAM);
    assert_eq!(bad, 0, "{ev:?}");
    assert_eq!(
        ev[0],
        StreamEvent::SessionStarted {
            id: "sess-1".into(),
            model: Some("grok-4".into())
        }
    );
    assert!(ev.contains(&StreamEvent::AssistantText("Listing them.".into())));
    assert!(ev.contains(&StreamEvent::ToolStarted {
        id: "call-1".into(),
        name: "Bash".into()
    }));
    assert!(ev.contains(&StreamEvent::ToolInput {
        id: "call-1".into(),
        name: "Bash".into(),
        summary: "ls".into()
    }));
    assert!(ev.contains(&StreamEvent::ToolResult {
        id: "call-1".into(),
        is_error: false,
        preview: "a.rs\n".into()
    }));
    assert!(ev.contains(&StreamEvent::ToolStarted {
        id: "call-2".into(),
        name: "Read".into()
    }));
    assert!(ev.iter().any(|e| matches!(e, StreamEvent::ToolInput { id, name, summary } if id == "call-2" && name == "Read" && summary.ends_with("main.rs"))));
    let r = result(&ev);
    assert!(!r.is_error);
    assert_eq!(r.text.as_deref(), Some("Listing them.One file: a.rs"));
    assert_eq!(r.session_id.as_deref(), Some("sess-1"));
    assert!(r.denials.is_empty());
}

#[test]
fn grok_lines_mcp_calls_errors_cut_lines_and_denials() {
    let mut p = GrokLines::default();
    assert_eq!(
        p.classify(r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"te"#),
        StreamLine::Malformed
    );
    assert_eq!(
        p.classify(r#"{"type":"session.weird"}"#),
        StreamLine::Unknown
    );
    assert_eq!(p.classify("Error: Not signed in."), StreamLine::Plain);
    assert_eq!(p.classify(""), StreamLine::Empty);
    assert_eq!(
        p.classify(r#"{"type":"retry","subtype":"starting","attempt":1}"#),
        StreamLine::Ignored
    );

    // An MCP tool (`server__tool`) shows as Claude's `mcp__server__tool`, its arguments a JSON string.
    let mcp = [
        r#"{"type":"tool_call","subtype":"started","call_id":"c1","tool_call":{"function":{"name":"cortex__cortex_remember","arguments":"{\"text\":\"likes tea\"}"}},"session_id":"s"}"#,
        r#"{"type":"tool_call","subtype":"completed","call_id":"c1","tool_call":{"function":{"name":"cortex__cortex_remember","arguments":"{\"text\":\"likes tea\"}","result":{"success":"Saved."}}},"session_id":"s"}"#,
    ];
    let (ev, _) = parse(&mcp.join("\n"));
    assert!(ev.contains(&StreamEvent::ToolStarted {
        id: "c1".into(),
        name: "mcp__cortex__cortex_remember".into()
    }));
    assert!(ev.contains(&StreamEvent::ToolInput {
        id: "c1".into(),
        name: "mcp__cortex__cortex_remember".into(),
        summary: "likes tea".into()
    }));
    assert!(ev.contains(&StreamEvent::ToolResult {
        id: "c1".into(),
        is_error: false,
        preview: "Saved.".into()
    }));

    // Refusals: a shell `spawnError`, a write refused by a rule, a `cortex_*` that asks for approval.
    // A failed command (exit 1) is not a refusal.
    let denials = [
        r#"{"type":"tool_call","subtype":"completed","call_id":"d1","tool_call":{"shellToolCall":{"args":{"command":"touch x"},"result":{"spawnError":{"command":"touch x","error":"Refused: a deny rule matches Bash"}}}},"session_id":"s"}"#,
        r#"{"type":"tool_call","subtype":"completed","call_id":"d2","tool_call":{"function":{"name":"write","arguments":"{\"path\":\"/tmp/x.txt\"}","result":{"error":"Permission denied: a deny rule matches Write"}}},"session_id":"s"}"#,
        r#"{"type":"tool_call","subtype":"completed","call_id":"d3","tool_call":{"function":{"name":"cortex__cortex_start_chat","arguments":"{}","result":{"error":"This action requires approval: propose it with cortex_propose."}}},"session_id":"s"}"#,
        r#"{"type":"tool_call","subtype":"completed","call_id":"f1","tool_call":{"shellToolCall":{"args":{"command":"false"},"result":{"failure":{"command":"false","exitCode":1,"stdout":""}}}},"session_id":"s"}"#,
        r#"{"type":"result","subtype":"success","is_error":false,"result":"I could not.","session_id":"s"}"#,
    ];
    let (ev, _) = parse(&denials.join("\n"));
    for id in ["d1", "d2", "d3"] {
        assert!(
            ev.contains(&StreamEvent::ToolDenied { id: id.into() }),
            "{id}: {ev:?}"
        );
    }
    assert!(!ev.contains(&StreamEvent::ToolDenied { id: "f1".into() }));
    assert!(ev.contains(&StreamEvent::ToolResult {
        id: "f1".into(),
        is_error: true,
        preview: "".into()
    }));
    let Some(StreamEvent::PermissionDenials(d)) = ev.last() else {
        panic!("{ev:?}")
    };
    assert_eq!(d.len(), 3);
    assert_eq!(
        (d[0].tool_name.as_str(), d[0].detail.as_str()),
        ("Bash", "touch x")
    );
    assert_eq!(d[1].tool_name, "Write");
    assert_eq!(d[2].tool_name, "mcp__cortex__cortex_start_chat");
    assert_eq!(d[0].kind, DenialKind::Denied);
    assert_eq!(result(&ev).denials.len(), 3);

    // A failed result (e.g. `--json-schema`'s) carries its errors.
    let (ev, _) = parse(
        r#"{"type":"result","subtype":"error_max_structured_output_retries","is_error":true,"errors":["no answer fits"],"session_id":"s"}"#,
    );
    let r = result(&ev);
    assert!(r.is_error);
    assert_eq!(r.errors, vec!["no answer fits".to_string()]);
}

#[test]
fn fake_grok_streams_parse_into_the_same_turn_events() {
    let dir = tmp();
    let log = dir.path().join("grok.log");
    let home = dir.path().join("home");
    let cfg = turn_config(dir.path(), "T");
    let extra = TurnMcp::default();
    let args = GrokEngine::argv(&input(None, Some(&cfg), &[], &extra, false), false, true);
    let (code, out, _) = run_fake(&args, "ok", &log, &home, dir.path());
    assert_eq!(code, 0);
    let (ev, bad) = parse(&out);
    assert_eq!(bad, 0);
    let r = result(&ev);
    assert!(!r.is_error && r.text.unwrap().starts_with("Hello from Grok (new "));
    assert!(r.session_id.is_some());
    let (_, out, _) = run_fake(&args, "truncated", &log, &home, dir.path());
    let (ev, bad) = parse(&out);
    assert_eq!(bad, 1, "the cut line");
    assert_eq!(result(&ev).text.as_deref(), Some("After a cut line."));
    let (_, out, _) = run_fake(&args, "denial", &log, &home, dir.path());
    let (ev, _) = parse(&out);
    assert!(ev.contains(&StreamEvent::ToolDenied {
        id: "call-w1".into()
    }));
    let (code, out, err) = run_fake(&args, "error", &log, &home, dir.path());
    assert_eq!(code, 1);
    assert!(err.contains("not found"));
    assert!(
        !out.contains("\"result\""),
        "a failed run writes no result line"
    );
}

/* ---------- The capability table follows the probe ---------- */

/// §0.1: a `Cap` is `Yes` only from `engines-probe.json`. For every probed engine each field equals
/// the recorded value (`yes` → `Yes`, anything else → not `Yes`), and `runs` ⇔ headless ∧
/// streamJson ∧ mcpPerTurn = yes. An engine not probed (not installed, no headless mode, signed out)
/// claims no `Yes` at all and does not run.
#[test]
fn engines_probe_matches_capability() {
    let report: Value = serde_json::from_str(
        &std::fs::read_to_string(manifest().join("../engines-probe.json")).unwrap(),
    )
    .unwrap();
    let all = [
        ("codex", Provider::Codex),
        ("qwen", Provider::Qwen),
        ("grok", Provider::Grok),
    ];
    for (key, p) in all {
        let c = capability(p);
        let fields = [
            ("model", c.model),
            ("headless", c.headless),
            ("streamJson", c.stream_json),
            ("resume", c.resume),
            ("mcpPerTurn", c.mcp_per_turn),
            ("readOnlyTurn", c.read_only_turn),
            ("structuredDenials", c.structured_denials),
            ("fileRead", c.file_read),
        ];
        let entry = &report[key];
        let probed = entry["status"] == json!("probed");
        let yes = |k: &str| probed && entry["capabilities"][k]["value"] == json!("yes");
        for (k, v) in fields {
            assert_eq!(
                v == Cap::Yes,
                yes(k),
                "{key}.{k}: table {v:?}, probe {} (status {})",
                entry["capabilities"][k],
                entry["status"]
            );
        }
        assert_eq!(
            c.runs,
            yes("headless") && yes("streamJson") && yes("mcpPerTurn"),
            "{key}.runs"
        );
        if !probed {
            assert!(!c.runs && c.note.is_some(), "{key}");
        }
        if probed {
            assert!(
                entry["realTurns"].as_u64().is_some() || entry["date"].is_string(),
                "{key}: a probed engine records when"
            );
        }
    }
    // T31a §0.7: the status recorded for Grok and Qwen is one of the four.
    for key in ["grok", "qwen"] {
        let st = report[key]["status"].as_str().unwrap();
        assert!(
            [
                "probed",
                "not-installed",
                "no-headless-mode",
                "needs-sign-in"
            ]
            .contains(&st),
            "{key}: {st}"
        );
    }
    // Qwen: the installed version and the per-turn server's evidence.
    assert!(report["qwen"]["cliVersion"]
        .as_str()
        .unwrap()
        .starts_with("0.29"));
    assert!(report["qwen"]["capabilities"]["mcpPerTurn"]["evidence"]
        .as_str()
        .unwrap()
        .contains("tools/call"));
    // Grok signed out: the command for Francesco, zero turns that reached the model.
    if report["grok"]["status"] == json!("needs-sign-in") {
        assert!(report["grok"]["signIn"]
            .as_str()
            .unwrap()
            .ends_with("grok login"));
        assert_eq!(capability(Provider::Grok).note.as_deref(), Some(GROK_NOTE));
    }
    // Claude needs no probe; its file read is the `Read` tool.
    assert_eq!(capability(Provider::Claude).file_read, Cap::Yes);
}
