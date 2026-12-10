//! The hooks of Claude terminals (T10a §1 «Turn text in the terminal» and §2 «Pause»).
//!
//! A Claude terminal with a session id starts with `--settings <data>/hooks/<terminalID>.json`. The file
//! declares four hooks (`UserPromptSubmit`, `Stop`, `Notification` with `idle_prompt` and with
//! `permission_prompt`) that launch `cortex-hook`: a small `sh` script, without network, that appends a
//! JSON line to `<data>/terminal-turns/<terminalID>.jsonl` and **always exits with 0** (a Cortex hook
//! never blocks Claude). The turns file is **Cortex's**: it is read when the stretch closes (turn text
//! in the chat) and when it is needed to know whether Claude is working or waiting (pause). Claude
//! Code's transcript (`~/.claude/projects/…`) is never read.
//!
//! `cortex-hook` lives in the binary (`SCRIPT`) and is written to `<data>/hooks/cortex-hook` the first
//! time it is needed: so it is there both in the bundle and in debug builds without a bundle, and
//! there is only one. The `--settings` file is a JSON object built here ([`settings_json`]): the T10a
//! hooks and, since T10b, `theme` ([`ClaudeSettings`]); the file is written if at least one of them is there.

use crate::chat::model::{iso_secs, Date, Message, MessageStatus, Role};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const HOOKS_DIR: &str = "hooks";
pub const TURNS_DIR: &str = "terminal-turns";
pub const SCRIPT_NAME: &str = "cortex-hook";
/// The value of `via` in messages coming from a terminal.
pub const VIA_TERMINAL: &str = "terminal";

/// `cortex-hook <kind> <turns file>`: stdin = the hook's JSON (one line, newlines removed).
pub const SCRIPT: &str = r#"#!/bin/sh
# cortex-hook (Cortex T10a): appends a JSON line to the terminal's turns file. No network.
# Always exits 0: a Cortex hook never blocks Claude Code.
kind="$1"; out="$2"
[ -n "$kind" ] && [ -n "$out" ] || exit 0
input=$(cat 2>/dev/null | tr '\n\r' '  ' | sed 's/^ *//')
case "$input" in '{'*) ;; *) input='{}' ;; esac
at=$(date -u +%Y-%m-%dT%H:%M:%SZ 2>/dev/null)
printf '{"kind":"%s","at":"%s","input":%s}\n' "$kind" "$at" "$input" >> "$out" 2>/dev/null
exit 0
"#;

/// The events Cortex listens to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookKind {
    UserPromptSubmit,
    Stop,
    IdlePrompt,
    PermissionPrompt,
}

impl HookKind {
    pub const ALL: [HookKind; 4] = [
        HookKind::UserPromptSubmit,
        HookKind::Stop,
        HookKind::IdlePrompt,
        HookKind::PermissionPrompt,
    ];

    /// The first argument of `cortex-hook` (and `kind` in the line).
    pub fn arg(self) -> &'static str {
        match self {
            HookKind::UserPromptSubmit => "user-prompt-submit",
            HookKind::Stop => "stop",
            HookKind::IdlePrompt => "idle-prompt",
            HookKind::PermissionPrompt => "permission-prompt",
        }
    }

    pub fn from_arg(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.arg() == s)
    }

    /// After this event Claude waits for you (the pause count starts here).
    pub fn waits_for_user(self) -> bool {
        self != HookKind::UserPromptSubmit
    }
}

/// A line of the turns file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookEvent {
    pub kind: HookKind,
    pub at: Option<Date>,
    pub session_id: Option<String>,
    /// `prompt` (UserPromptSubmit), `last_assistant_message` (Stop), `message` (Notification).
    pub text: Option<String>,
}

pub fn hooks_dir(data: &Path) -> PathBuf {
    data.join(HOOKS_DIR)
}

pub fn settings_path(data: &Path, terminal_id: &str) -> PathBuf {
    hooks_dir(data).join(format!("{}.json", terminal_id.to_uppercase()))
}

pub fn turns_path(data: &Path, terminal_id: &str) -> PathBuf {
    data.join(TURNS_DIR)
        .join(format!("{}.jsonl", terminal_id.to_uppercase()))
}

pub fn script_path(data: &Path) -> PathBuf {
    hooks_dir(data).join(SCRIPT_NAME)
}

/// Writes `cortex-hook` (executable) if missing or different.
pub fn ensure_script(data: &Path) -> std::io::Result<PathBuf> {
    let path = script_path(data);
    if std::fs::read_to_string(&path).is_ok_and(|t| t == SCRIPT) {
        return Ok(path);
    }
    std::fs::create_dir_all(hooks_dir(data))?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, SCRIPT)?;
    crate::platform::fs_safety::make_executable(&tmp)?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

/// A hook's command: script and file shell-quoted (the data folder may contain spaces). Where
/// scripts have no executable bit (Windows) the interpreter comes first.
pub fn hook_command(script: &Path, kind: HookKind, turns: &Path) -> String {
    use crate::terminal::command::quote;
    let interpreter = crate::platform::fs_safety::script_interpreter()
        .map(|i| format!("{i} "))
        .unwrap_or_default();
    format!(
        "{interpreter}{} {} {}",
        quote(&script.to_string_lossy()),
        kind.arg(),
        quote(&turns.to_string_lossy())
    )
}

fn entry(command: String, matcher: Option<&str>) -> Value {
    let mut e = json!({ "hooks": [ { "type": "command", "command": command, "timeout": 10 } ] });
    if let Some(m) = matcher {
        e["matcher"] = Value::String(m.into());
    }
    e
}

/// The `hooks` block of the `--settings` file.
pub fn settings_value(script: &Path, turns: &Path) -> Value {
    let c = |k| hook_command(script, k, turns);
    json!({
        "hooks": {
            "UserPromptSubmit": [ entry(c(HookKind::UserPromptSubmit), None) ],
            "Stop": [ entry(c(HookKind::Stop), None) ],
            "Notification": [
                entry(c(HookKind::IdlePrompt), Some("idle_prompt")),
                entry(c(HookKind::PermissionPrompt), Some("permission_prompt")),
            ],
        }
    })
}

/// What to put in a Claude terminal's `--settings` file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClaudeSettings {
    /// The T10a hooks (terminal with a session id and step zero 1–2).
    pub hooks: bool,
    /// T10b: `"theme"` (`light-ansi`, `dark-ansi` o `custom:cortex:<slug>`).
    pub theme: Option<String>,
}

impl ClaudeSettings {
    pub fn is_empty(&self) -> bool {
        !self.hooks && self.theme.is_none()
    }
}

/// The file's content: the hooks (if any) and, next to them, the T10b keys.
pub fn settings_json(hooks: Option<(&Path, &Path)>, theme: Option<&str>) -> Value {
    let mut v = match hooks {
        Some((script, turns)) => settings_value(script, turns),
        None => json!({}),
    };
    if let Some(t) = theme {
        v["theme"] = Value::String(t.into());
    }
    v
}

/// Writes the terminal's `--settings` file (hooks only, as in T10a).
pub fn write_settings(data: &Path, terminal_id: &str) -> std::io::Result<PathBuf> {
    write_claude_settings(
        data,
        terminal_id,
        &ClaudeSettings {
            hooks: true,
            theme: None,
        },
    )
}

/// Writes the terminal's `--settings` file (and, with the hooks, the script and the turns folder).
/// The turns file starts empty.
pub fn write_claude_settings(
    data: &Path,
    terminal_id: &str,
    what: &ClaudeSettings,
) -> std::io::Result<PathBuf> {
    let turns = turns_path(data, terminal_id);
    let script = if what.hooks {
        if let Some(dir) = turns.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Some(ensure_script(data)?)
    } else {
        None
    };
    std::fs::create_dir_all(hooks_dir(data))?;
    let path = settings_path(data, terminal_id);
    let value = settings_json(
        script.as_deref().map(|s| (s, turns.as_path())),
        what.theme.as_deref(),
    );
    let text = serde_json::to_string_pretty(&value).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

/// Removes a terminal's `--settings` file and turns file (once the stretch is closed).
pub fn remove_files(data: &Path, terminal_id: &str) {
    let _ = std::fs::remove_file(settings_path(data, terminal_id));
    let _ = std::fs::remove_file(turns_path(data, terminal_id));
}

fn parse_line(line: &str) -> Option<HookEvent> {
    let v: Value = serde_json::from_str(line.trim()).ok()?;
    let kind = HookKind::from_arg(v.get("kind")?.as_str()?)?;
    let at = v
        .get("at")
        .and_then(Value::as_str)
        .and_then(iso_secs::parse);
    let input = v.get("input").cloned().unwrap_or(Value::Null);
    let s = |k: &str| {
        input
            .get(k)
            .and_then(Value::as_str)
            .map(String::from)
            .filter(|t| !t.trim().is_empty())
    };
    let text = match kind {
        HookKind::UserPromptSubmit => s("prompt"),
        HookKind::Stop => s("last_assistant_message"),
        HookKind::IdlePrompt | HookKind::PermissionPrompt => s("message"),
    };
    Some(HookEvent {
        kind,
        at,
        session_id: s("session_id"),
        text,
    })
}

/// The readable lines of the turns file (the others are skipped). Missing file = no events.
pub fn read_events(path: &Path) -> Vec<HookEvent> {
    std::fs::read_to_string(path)
        .map(|t| t.lines().filter_map(parse_line).collect())
        .unwrap_or_default()
}

/// The events of that session (those without an id count: the hook belongs to the terminal).
pub fn of_session<'a>(
    events: &'a [HookEvent],
    session_id: &'a str,
) -> impl Iterator<Item = &'a HookEvent> {
    events.iter().filter(move |e| {
        e.session_id
            .as_deref()
            .is_none_or(|s| s.eq_ignore_ascii_case(session_id))
    })
}

/// The stretch's turns as chat messages (`via: "terminal"`): your text and Claude's answer. Tools and
/// permissions are not there.
pub fn turn_messages(events: &[HookEvent], session_id: &str) -> Vec<Message> {
    of_session(events, session_id)
        .filter_map(|e| {
            let role = match e.kind {
                HookKind::UserPromptSubmit => Role::User,
                HookKind::Stop => Role::Assistant,
                _ => return None,
            };
            let mut m = Message::new(role, e.text.clone()?, MessageStatus::Complete);
            if let Some(at) = e.at {
                m.date = at;
            }
            m.via = Some(VIA_TERMINAL.into());
            Some(m)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_and_turns() {
        let lines = [
            r#"{"kind":"user-prompt-submit","at":"2026-12-06T10:00:00Z","input":{"session_id":"AB","prompt":"ciao"}}"#,
            "rotta",
            r#"{"kind":"stop","at":"2026-12-06T10:00:05Z","input":{"session_id":"ab","last_assistant_message":"eco: ciao"}}"#,
            r#"{"kind":"stop","at":"2026-12-06T10:00:06Z","input":{"session_id":"altra","last_assistant_message":"no"}}"#,
            r#"{"kind":"idle-prompt","at":"2026-12-06T10:01:05Z","input":{"session_id":"ab","message":"aspetto"}}"#,
        ];
        let events: Vec<HookEvent> = lines.iter().filter_map(|l| parse_line(l)).collect();
        assert_eq!(events.len(), 4);
        let ms = turn_messages(&events, "AB");
        assert_eq!(ms.len(), 2);
        assert_eq!(ms[0].role, Role::User);
        assert_eq!(ms[1].text, "eco: ciao");
        assert!(ms.iter().all(|m| m.via.as_deref() == Some("terminal")));
        assert_eq!(iso_secs::format(&ms[1].date), "2026-12-06T10:00:05Z");
    }

    #[cfg(unix)]
    #[test]
    fn settings_with_four_hooks_and_quoted_commands() {
        let v = settings_value(
            Path::new("/tmp/a b/hooks/cortex-hook"),
            Path::new("/tmp/a b/terminal-turns/X.jsonl"),
        );
        let stop = v["hooks"]["Stop"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap();
        assert_eq!(
            stop,
            "'/tmp/a b/hooks/cortex-hook' stop '/tmp/a b/terminal-turns/X.jsonl'"
        );
        assert_eq!(
            v["hooks"]["Notification"][1]["matcher"],
            "permission_prompt"
        );
        assert!(v["hooks"]["UserPromptSubmit"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .contains(" user-prompt-submit "));
    }

    /// Windows (T27c): no executable bit, the hook command names its interpreter first.
    #[cfg(windows)]
    #[test]
    fn the_windows_hook_command_names_its_interpreter() {
        let v = settings_value(
            Path::new(r"C:\Users\a b\Cortex\hooks\cortex-hook"),
            Path::new(r"C:\Users\a b\Cortex\terminal-turns\X.jsonl"),
        );
        let stop = v["hooks"]["Stop"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap();
        assert_eq!(
            stop,
            r"sh 'C:\Users\a b\Cortex\hooks\cortex-hook' stop 'C:\Users\a b\Cortex\terminal-turns\X.jsonl'"
        );
    }

    #[cfg(unix)]
    #[test]
    fn script_always_exits_zero() {
        let dir = tempfile::Builder::new()
            .prefix("cortex-hook-")
            .tempdir_in("/tmp")
            .unwrap();
        let script = ensure_script(dir.path()).unwrap();
        let out = dir.path().join("t.jsonl");
        let run = |args: &[&str], input: &str| {
            use std::io::Write;
            let mut c = std::process::Command::new(&script)
                .args(args)
                .stdin(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            c.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
            c.wait().unwrap().code()
        };
        assert_eq!(
            run(
                &["stop", out.to_str().unwrap()],
                "{\"session_id\":\"s\",\n\"last_assistant_message\":\"fatto\"}"
            ),
            Some(0)
        );
        // File that cannot be written: it exits with 0 anyway.
        assert_eq!(run(&["stop", "/nonesiste/x/y.jsonl"], "{}"), Some(0));
        assert_eq!(run(&[], ""), Some(0));
        let ev = read_events(&out);
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].text.as_deref(), Some("fatto"));
        assert!(ev[0].at.is_some());
    }
}
