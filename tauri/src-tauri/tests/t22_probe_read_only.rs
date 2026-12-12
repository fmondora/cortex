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
