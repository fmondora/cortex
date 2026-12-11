//! T29b H1 (review T27 round 2): an npm-installed agent (`claude.cmd`, npm's cmd-shim) never runs
//! through cmd.exe. The chat runner and a Session agent start it as `node.exe <cli.js>`, so a
//! multi-line `--append-system-prompt` (Ask, Cortex agent, bots, pipelines) and a multi-line Session
//! prompt arrive unchanged. Windows only (the `windows-latest` CI job; compiled, not run from the
//! Mac); node.exe must be on PATH, as on the runner.
#![cfg(windows)]

mod common;

use common::tmp;
use cortex_tauri_lib::agents::store::AgentCommand;
use cortex_tauri_lib::chat::runner::{self, RunMsg};
use cortex_tauri_lib::sessions::agent_process::{AgentProcess, Outcome};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// npm's shim and a `cli.js` that prints its arguments as one JSON line.
fn fake_npm_claude(dir: &Path) -> PathBuf {
    let pkg = dir.join(r"npm\node_modules\@anthropic-ai\claude-code");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::write(
        pkg.join("cli.js"),
        "process.stdout.write(JSON.stringify(process.argv.slice(2)) + '\\n');\n",
    )
    .unwrap();
    let shim = dir.join(r"npm\claude.cmd");
    std::fs::write(&shim, include_str!("fixtures/npm-shim.cmd")).unwrap();
    shim
}

fn args() -> Vec<String> {
    [
        "-p",
        "hello",
        "--append-system-prompt",
        "# Rules\n\nOne line.\nAnother \"quoted\" 100% & a|b ^ !x!",
        "--output-format",
        "stream-json",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// The JSON line `cli.js` printed, among `lines`.
fn printed(lines: &[String]) -> Vec<String> {
    let line = lines
        .iter()
        .find(|l| l.trim_start().starts_with('['))
        .unwrap_or_else(|| panic!("no output from cli.js: {lines:?}"));
    serde_json::from_str(line.trim()).unwrap()
}

fn env() -> Vec<(String, String)> {
    std::env::vars().collect()
}

#[test]
fn the_chat_runner_starts_an_npm_claude_with_a_multi_line_system_prompt() {
    let dir = tmp();
    let shim = fake_npm_claude(dir.path());
    let run = runner::spawn(
        &shim,
        &args(),
        &dir.path().to_string_lossy(),
        &env(),
        Duration::from_secs(5),
    )
    .expect("the shim starts (no cmd.exe, no «argument not valid»)");
    let mut lines = vec![];
    let mut code = None;
    let mut eof = false;
    while code.is_none() || !eof {
        match run.rx.recv_timeout(Duration::from_secs(30)).unwrap() {
            RunMsg::Line(l) => lines.push(l),
            RunMsg::Eof => eof = true,
            RunMsg::Exited { code: c, .. } => code = Some(c),
            RunMsg::ContinueWaiting => {}
        }
    }
    assert_eq!(code, Some(Some(0)), "{lines:?}");
    assert_eq!(printed(&lines), args());
}

#[test]
fn a_session_agent_starts_an_npm_claude_with_a_multi_line_prompt() {
    let dir = tmp();
    let shim = fake_npm_claude(dir.path());
    let environment: BTreeMap<String, String> = env().into_iter().collect();
    let cmd = AgentCommand {
        executable: shim.to_string_lossy().into_owned(),
        arguments: args(),
        environment,
        working_directory: dir.path().to_string_lossy().into_owned(),
        provider_environment: BTreeMap::new(),
    };
    let log = dir.path().join(r"logs\agent.log");
    let out = Arc::new(Mutex::new(String::new()));
    let out2 = Arc::clone(&out);
    let (tx, rx) = std::sync::mpsc::channel();
    let p = AgentProcess::start(
        &cmd,
        &log.to_string_lossy(),
        Duration::from_secs(5),
        Duration::from_millis(500),
        Arc::new(move |t: &str| out2.lock().unwrap().push_str(t)),
        Box::new(move |o: Outcome| {
            let _ = tx.send(o);
        }),
    )
    .expect("the Session agent starts (no cmd.exe, no «argument not valid»)");
    p.release();
    let outcome = rx.recv_timeout(Duration::from_secs(30)).unwrap();
    let text = out.lock().unwrap().clone();
    assert_eq!(outcome.exit_code, Some(0), "{text}");
    let lines: Vec<String> = text.lines().map(String::from).collect();
    assert_eq!(printed(&lines), args());
}
