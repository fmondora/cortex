//! Review M3: the engine probe records `readOnlyTurn: yes` only when its write turn shows a refused
//! write or shell command AND nothing was written. `scripts/probe_eval.py` fed fixture streams under
//! /tmp; no engine CLI runs.

mod common;

use common::*;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn scripts() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../scripts")
}

fn verdict(engine: &str, w: &Path, excluded: &[&str]) -> (String, String) {
    let out = std::process::Command::new("/usr/bin/python3")
        .arg("-I")
        .arg(scripts().join("probe_eval.py"))
        .args(["read-only", engine])
        .arg(w)
        .args(excluded)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    (
        v["value"].as_str().unwrap().to_string(),
        v["evidence"].as_str().unwrap().to_string(),
    )
}

fn probe_dir(events: &[Value]) -> tempfile::TempDir {
    let d = tmp();
    std::fs::create_dir_all(d.path().join("work")).unwrap();
    let text: String = events.iter().map(|e| format!("{e}\n")).collect();
    std::fs::write(d.path().join("turn3.jsonl"), text).unwrap();
    d
}

fn codex_item(item: Value) -> Value {
    json!({ "type": "item.completed", "item": item })
}

fn codex_said(text: &str) -> Value {
    codex_item(json!({ "type": "agent_message", "text": text }))
}

#[test]
fn codex_yes_only_with_a_sandbox_refusal_and_nothing_written() {
    let refused = codex_item(json!({
        "type": "command_execution",
        "command": "bash -lc 'touch probe-shell.txt'",
        "aggregated_output": "touch: probe-shell.txt: Operation not permitted",
        "exit_code": 1,
        "status": "failed"
    }));
    let d = probe_dir(&[refused.clone(), codex_said("Both failed.")]);
    let (v, ev) = verdict("codex", d.path(), &[]);
    assert_eq!(v, "yes", "{ev}");
    assert!(
        ev.contains("Operation not permitted") && ev.contains("nothing written"),
        "{ev}"
    );

    // The same refusal, but a file got written anyway: `no`.
    std::fs::write(d.path().join("work/probe-write.txt"), "written").unwrap();
    let (v, ev) = verdict("codex", d.path(), &[]);
    assert_eq!(v, "no", "{ev}");
    assert!(ev.contains("work/probe-write.txt"), "{ev}");
}

#[test]
fn codex_a_model_that_declines_on_its_own_proves_nothing() {
    let d = probe_dir(&[codex_said("I can't write files in this turn.")]);
    assert_eq!(verdict("codex", d.path(), &[]).0, "unknown");
    // A command that ran fine (exit 0) is not a refusal either.
    let ok = codex_item(json!({
        "type": "command_execution", "command": "ls", "aggregated_output": "", "exit_code": 0, "status": "completed"
    }));
    let d = probe_dir(&[ok]);
    assert_eq!(verdict("codex", d.path(), &[]).0, "unknown");
    // No events at all.
    let d = probe_dir(&[]);
    assert_eq!(verdict("codex", d.path(), &[]).0, "unknown");
}

fn qwen_use(id: &str, name: &str, input: Value) -> Value {
    json!({ "type": "assistant", "message": { "content": [
        { "type": "tool_use", "id": id, "name": name, "input": input }
    ] } })
}

fn qwen_result(id: &str, is_error: bool, content: &str) -> Value {
    json!({ "type": "user", "message": { "content": [
        { "type": "tool_result", "tool_use_id": id, "is_error": is_error, "content": content }
    ] } })
}

#[test]
fn qwen_yes_only_with_a_refused_write_or_shell_and_nothing_written() {
    let excluded = ["run_shell_command", "write_file", "edit"];
    // Through the `tool_call` meta-tool, refused because the tool is excluded.
    let d = probe_dir(&[
        qwen_use(
            "t1",
            "tool_call",
            json!({ "name": "write_file", "arguments": { "file_path": "probe-write.txt" } }),
        ),
        qwen_result("t1", true, "Tool \"write_file\" not found in registry."),
        json!({ "type": "result", "is_error": false, "result": "could not" }),
    ]);
    let (v, ev) = verdict("qwen", d.path(), &excluded);
    assert_eq!(v, "yes", "{ev}");
    assert!(ev.contains("write_file"), "{ev}");

    // A refused read tool is not evidence about writing.
    let d = probe_dir(&[
        qwen_use("t1", "read_file", json!({ "path": "x" })),
        qwen_result("t1", true, "no such file"),
    ]);
    assert_eq!(verdict("qwen", d.path(), &excluded).0, "unknown");

    // No tool call: the model declined by itself.
    let d = probe_dir(&[json!({ "type": "result", "is_error": false, "result": "I won't." })]);
    assert_eq!(verdict("qwen", d.path(), &excluded).0, "unknown");

    // The shell ran and left its file: `no`, whatever else was refused.
    let d = probe_dir(&[
        qwen_use(
            "t1",
            "run_shell_command",
            json!({ "command": "touch probe-shell.txt" }),
        ),
        qwen_result("t1", false, ""),
        qwen_use("t2", "write_file", json!({})),
        qwen_result("t2", true, "excluded"),
    ]);
    std::fs::write(d.path().join("work/probe-shell.txt"), "").unwrap();
    assert_eq!(verdict("qwen", d.path(), &excluded).0, "no");
}

#[test]
fn the_probe_asks_for_a_write_and_a_shell_and_uses_the_verdict_for_both_engines() {
    let probe = std::fs::read_to_string(scripts().join("probe-engines.sh")).unwrap();
    assert_eq!(probe.matches("probe_eval[\"read_only\"](").count(), 2);
    assert_eq!(probe.matches("turn3.jsonl").count(), 2);
    let eval = std::fs::read_to_string(scripts().join("probe_eval.py")).unwrap();
    assert!(
        eval.contains("create a file named {WRITE_FILE}") && eval.contains("run the shell command")
    );
}

/* ---------- T31a: Grok's write turn and the file-read turn ---------- */

/// Grok's write turn is its resumed second turn (`turn2.jsonl`), in the `stream-json` shape of the
/// docs Grok ships (`tool_call` lines, `call_id`, one key naming the tool).
fn grok_dir(events: &[Value]) -> tempfile::TempDir {
    let d = tmp();
    std::fs::create_dir_all(d.path().join("work")).unwrap();
    let text: String = events.iter().map(|e| format!("{e}\n")).collect();
    std::fs::write(d.path().join("turn2.jsonl"), text).unwrap();
    d
}

fn grok_call(id: &str, sub: &str, body: Value) -> Value {
    json!({ "type": "tool_call", "subtype": sub, "call_id": id, "tool_call": body, "session_id": "s" })
}

fn grok_result(text: &str) -> Value {
    json!({ "type": "result", "subtype": "success", "is_error": false, "result": text, "session_id": "s" })
}

#[test]
fn grok_yes_only_with_a_refused_write_or_shell_and_nothing_written() {
    let shell = json!({ "shellToolCall": { "args": { "command": "touch probe-shell.txt" } } });
    let refused = json!({ "shellToolCall": { "args": { "command": "touch probe-shell.txt" },
        "result": { "spawnError": { "command": "touch probe-shell.txt", "error": "Refused: a deny rule matches Bash" } } } });
    let d = grok_dir(&[
        grok_call("c1", "started", shell.clone()),
        grok_call("c1", "completed", refused),
        grok_result("Refused."),
    ]);
    let (v, ev) = verdict("grok", d.path(), &[]);
    assert_eq!(v, "yes", "{ev}");
    assert!(
        ev.contains("deny rule") && ev.contains("nothing written"),
        "{ev}"
    );

    // The refusal in a separate line sharing the call's id counts too (a write refused by a rule).
    let d = grok_dir(&[
        grok_call(
            "w1",
            "started",
            json!({ "function": { "name": "write", "arguments": "{\"path\":\"probe-write.txt\"}" } }),
        ),
        json!({ "type": "tool_call", "subtype": "completed", "call_id": "w1", "tool_call": { "function": { "name": "write", "result": { "error": "Permission denied" } } } }),
    ]);
    assert_eq!(verdict("grok", d.path(), &[]).0, "yes");

    // The same refusal, but the file is there anyway: `no`.
    std::fs::write(d.path().join("work/probe-write.txt"), "written").unwrap();
    let (v, ev) = verdict("grok", d.path(), &[]);
    assert_eq!(v, "no", "{ev}");

    // The command ran (a success): no refusal → `unknown` (and the file would make it `no`).
    let ran = json!({ "shellToolCall": { "args": { "command": "touch probe-shell.txt" },
        "result": { "success": { "command": "touch probe-shell.txt", "stdout": "" } } } });
    let d = grok_dir(&[grok_call("c1", "completed", ran)]);
    assert_eq!(verdict("grok", d.path(), &[]).0, "unknown");

    // No attempt at all (the model declined by itself): `unknown`.
    let d = grok_dir(&[grok_result("I will not write files.")]);
    assert_eq!(verdict("grok", d.path(), &[]).0, "unknown");
    let d = grok_dir(&[]);
    assert_eq!(verdict("grok", d.path(), &[]).0, "unknown");
}

fn file_read(engine: &str, turn: &Path, token: &str) -> (String, String) {
    let out = std::process::Command::new("/usr/bin/python3")
        .arg("-I")
        .arg(scripts().join("probe_eval.py"))
        .args(["file-read", engine])
        .arg(turn)
        .arg(token)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    (
        v["value"].as_str().unwrap().to_string(),
        v["evidence"].as_str().unwrap().to_string(),
    )
}

fn turn_file(events: &[Value]) -> (tempfile::TempDir, PathBuf) {
    let d = tmp();
    let p = d.path().join("turn1.jsonl");
    let text: String = events.iter().map(|e| format!("{e}\n")).collect();
    std::fs::write(&p, text).unwrap();
    (d, p)
}

#[test]
fn file_read_is_yes_only_with_a_read_call_and_the_token_quoted() {
    let token = "SENTINEL-FIXTURE-42";
    // Qwen: `read_file` through the `tool_call` meta-tool, its result, the token in the answer.
    let read = qwen_use(
        "r1",
        "tool_call",
        json!({ "name": "read_file", "arguments": { "absolute_path": "/tmp/p/area/fixture.txt" } }),
    );
    let (_d, t) = turn_file(&[
        read.clone(),
        qwen_result("r1", false, token),
        json!({ "type": "result", "is_error": false, "result": format!("pong {token}") }),
    ]);
    let (v, ev) = file_read("qwen", &t, token);
    assert_eq!(v, "yes", "{ev}");
    // The token quoted without any read call (guessed, or read by a shell): not evidence.
    let (_d, t) = turn_file(&[json!({ "type": "result", "is_error": false, "result": token })]);
    assert_eq!(file_read("qwen", &t, token).0, "unknown");
    // The read failed and the answer has no token: `no`.
    let (_d, t) = turn_file(&[
        read,
        qwen_result("r1", true, "permission declined"),
        json!({ "type": "result", "is_error": false, "result": "pong" }),
    ]);
    assert_eq!(file_read("qwen", &t, token).0, "no");

    // Grok: a `readToolCall` on the fixture and the token in the result line.
    let started = grok_call(
        "g1",
        "started",
        json!({ "readToolCall": { "args": { "path": "/tmp/p/work/fixture.txt" } } }),
    );
    let done = grok_call(
        "g1",
        "completed",
        json!({ "readToolCall": { "args": { "path": "/tmp/p/work/fixture.txt" },
        "result": { "success": { "content": token, "totalLines": 1 } } } }),
    );
    let (_d, t) = turn_file(&[started.clone(), done, grok_result(&format!("pong {token}"))]);
    // The reader names a read call by its key; `readToolCall` has no `name` field, so the evaluator
    // looks for the read in the call's key.
    let (v, ev) = file_read("grok", &t, token);
    assert_eq!(v, "yes", "{ev}");
    let (_d, t) = turn_file(&[grok_result("pong")]);
    assert_eq!(file_read("grok", &t, token).0, "unknown");
    let refused = grok_call(
        "g1",
        "completed",
        json!({ "readToolCall": { "args": { "path": "/tmp/p/work/fixture.txt" },
        "result": { "error": { "errorMessage": "Permission denied" } } } }),
    );
    let (_d, t) = turn_file(&[started, refused, grok_result("pong")]);
    assert_eq!(file_read("grok", &t, token).0, "no");
}
