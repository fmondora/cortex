//! The hooks of Claude terminals (T10a §1 «Turn text in the terminal» and §2 «Pause»).
//!
//! A Claude terminal with a session id starts with `--settings <data>/hooks/<terminalID>.json`. The file
//! declares five hooks (`UserPromptSubmit`, `Stop`, `Notification` with `idle_prompt` and with
//! `permission_prompt`, and since T29a `SessionStart`) that launch `cortex-hook`: a small `sh` script, without network, that appends a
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
    /// T29a: Claude (re)started a session: `startup`, `resume`, `clear` (`/clear`), `compact`. Its
    /// `session_id` is the live one: after `/clear` or `/resume` it is another conversation's.
    SessionStart,
}

impl HookKind {
    pub const ALL: [HookKind; 5] = [
        HookKind::UserPromptSubmit,
        HookKind::Stop,
        HookKind::IdlePrompt,
        HookKind::PermissionPrompt,
        HookKind::SessionStart,
    ];

    /// The first argument of `cortex-hook` (and `kind` in the line).
    pub fn arg(self) -> &'static str {
        match self {
            HookKind::UserPromptSubmit => "user-prompt-submit",
            HookKind::Stop => "stop",
            HookKind::IdlePrompt => "idle-prompt",
            HookKind::PermissionPrompt => "permission-prompt",
            HookKind::SessionStart => "session-start",
        }
    }

    pub fn from_arg(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.arg() == s)
    }

    /// After this event Claude waits for you (the pause count starts here). T29a: `SessionStart` says
    /// nothing about it (it only names the session).
    pub fn waits_for_user(self) -> bool {
        !matches!(self, HookKind::UserPromptSubmit | HookKind::SessionStart)
    }
}

impl HookEvent {
    /// T29a: the conversation has content, so it can be resumed: a prompt, an answer, a permission
    /// asked (a tool call implies a transcript), or (T29b, L1) a `SessionStart` with `source: resume`
    /// (a conversation opened with `/resume` has a transcript by definition).
    pub fn is_content(&self) -> bool {
        match self.kind {
            HookKind::UserPromptSubmit | HookKind::Stop | HookKind::PermissionPrompt => true,
            HookKind::SessionStart => self.text.as_deref() == Some("resume"),
            HookKind::IdlePrompt => false,
        }
    }
}

/// A line of the turns file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookEvent {
    pub kind: HookKind,
    pub at: Option<Date>,
    pub session_id: Option<String>,
    /// `prompt` (UserPromptSubmit), `last_assistant_message` (Stop), `message` (Notification),
    /// `source` (SessionStart).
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
    // T34 (H2b): Cortex's own write (guarded while a Full turn runs).
    crate::owned::wrote(data, &path, Some(SCRIPT.as_bytes()));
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
            "SessionStart": [ entry(c(HookKind::SessionStart), None) ],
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
    std::fs::write(&tmp, &text)?;
    std::fs::rename(&tmp, &path)?;
    crate::owned::wrote(data, &path, Some(text.as_bytes()));
    Ok(path)
}

/// Removes a terminal's `--settings` file and turns file (once the stretch is closed).
pub fn remove_files(data: &Path, terminal_id: &str) {
    let _ = std::fs::remove_file(settings_path(data, terminal_id));
    crate::owned::wrote(data, &settings_path(data, terminal_id), None);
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
        HookKind::SessionStart => s("source"),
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

/// T29a: the events of a stretch whose process had these sessions (those without an id count).
pub fn of_sessions<'a>(
    events: &'a [HookEvent],
    session_ids: &'a [String],
) -> impl Iterator<Item = &'a HookEvent> {
    events.iter().filter(move |e| {
        e.session_id
            .as_deref()
            .is_none_or(|s| session_ids.iter().any(|i| i.eq_ignore_ascii_case(s)))
    })
}

/// The stretch's turns as chat messages (`via: "terminal"`): your text and Claude's answer. Tools and
/// permissions are not there.
pub fn turn_messages(events: &[HookEvent], session_id: &str) -> Vec<Message> {
    turn_messages_of(events, &[session_id.to_string()])
}

/// T29a: like [`turn_messages`], for every session the process had in the stretch, in file order.
pub fn turn_messages_of(events: &[HookEvent], session_ids: &[String]) -> Vec<Message> {
    of_sessions(events, session_ids)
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

/// T29a: the Claude sessions of one process, read from its own turns file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionTrail {
    /// The session Claude is in now (it moves at once on `/clear` and `/resume`).
    pub live: String,
    /// The latest session with content (a prompt or an answer): what «Reopen» resumes. A `/clear`
    /// followed by nothing does not move it (that session may have no transcript).
    pub target: String,
    /// Every session the process had, the launch one first, in the order they appeared.
    pub ids: Vec<String>,
    /// T29b (L1): the sessions with content (lowercased), the launch one included if it had some.
    pub content: Vec<String>,
}

impl SessionTrail {
    /// T29b (L1): this session had content in this process (or before it, for the launch one).
    pub fn has_content(&self, session_id: &str) -> bool {
        self.content
            .iter()
            .any(|c| c.eq_ignore_ascii_case(session_id))
    }

    /// T29b (L1): this session appears in the trail.
    pub fn knows(&self, session_id: &str) -> bool {
        self.ids.iter().any(|c| c.eq_ignore_ascii_case(session_id))
    }
}

/// T29a: follows Claude's live session through the hook events of one process, from the id it was
/// launched with (`launch_has_content`: it was resumed, so it already has a transcript). New ids are
/// lowercased. Malformed ids are ignored; events without an id belong to the live session.
///
/// T29b (M3): only a `SessionStart`, or a UUID not seen yet, moves the live id. A late line of an
/// earlier session (its `Stop` or idle notice racing the new session's start) counts for that
/// session's content, and moves neither the live id nor the target.
pub fn session_trail(
    events: &[HookEvent],
    launch_id: &str,
    launch_has_content: bool,
) -> SessionTrail {
    let mut live = launch_id.to_string();
    let mut target = launch_id.to_string();
    let mut ids = vec![launch_id.to_string()];
    let mut content: Vec<String> = vec![];
    if launch_has_content {
        content.push(launch_id.to_lowercase());
    }
    for e in events {
        // The session this line belongs to.
        let of = match e.session_id.as_deref().map(str::trim) {
            None => live.clone(),
            Some(s) if s.eq_ignore_ascii_case(&live) => live.clone(),
            Some(s) if crate::chat::model::is_uuid(s) => {
                let id = s.to_lowercase();
                match ids.iter().find(|i| i.eq_ignore_ascii_case(&id)) {
                    Some(known) => {
                        let known = known.clone();
                        if e.kind == HookKind::SessionStart {
                            live = known.clone();
                        }
                        known
                    }
                    None => {
                        ids.push(id.clone());
                        live = id.clone();
                        id
                    }
                }
            }
            // Not a UUID (or another session's id that is not one): ignored.
            Some(_) => continue,
        };
        let key = of.to_lowercase();
        if e.is_content() && !content.contains(&key) {
            content.push(key);
        }
        if content.contains(&live.to_lowercase()) {
            target = live.clone();
        }
    }
    SessionTrail {
        live,
        target,
        ids,
        content,
    }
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
    fn settings_with_five_hooks_and_quoted_commands() {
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
        // T29a: the fifth, `SessionStart`, without a matcher (every source).
        assert_eq!(v["hooks"].as_object().unwrap().len(), 4);
        assert_eq!(
            v["hooks"]["SessionStart"][0]["hooks"][0]["command"],
            "'/tmp/a b/hooks/cortex-hook' session-start '/tmp/a b/terminal-turns/X.jsonl'"
        );
        assert!(v["hooks"]["SessionStart"][0].get("matcher").is_none());
        let declared: usize = v["hooks"]
            .as_object()
            .unwrap()
            .values()
            .map(|l| l.as_array().unwrap().len())
            .sum();
        assert_eq!(declared, 5);
    }

    /* ---------- T29a: following the live session ---------- */

    const A: &str = "aaaaaaaa-0000-4000-8000-00000000000a";
    const B: &str = "bbbbbbbb-0000-4000-8000-00000000000b";
    const C: &str = "cccccccc-0000-4000-8000-00000000000c";

    fn ev(kind: &str, sid: Option<&str>, key: &str, text: &str) -> HookEvent {
        let input = match sid {
            Some(s) => serde_json::json!({ "session_id": s, key: text }),
            None => serde_json::json!({ key: text }),
        };
        parse_line(&serde_json::json!({ "kind": kind, "input": input }).to_string()).unwrap()
    }
    fn start(sid: Option<&str>, source: &str) -> HookEvent {
        ev("session-start", sid, "source", source)
    }
    fn prompt(sid: Option<&str>, text: &str) -> HookEvent {
        ev("user-prompt-submit", sid, "prompt", text)
    }
    fn stop(sid: Option<&str>, text: &str) -> HookEvent {
        ev("stop", sid, "last_assistant_message", text)
    }

    #[test]
    fn session_start_is_parsed_and_does_not_wait() {
        let e = start(Some(B), "clear");
        assert_eq!(e.kind, HookKind::SessionStart);
        assert_eq!(e.text.as_deref(), Some("clear"));
        assert!(!HookKind::SessionStart.waits_for_user());
        assert!(HookKind::Stop.waits_for_user());
        assert_eq!(
            HookKind::from_arg("session-start"),
            Some(HookKind::SessionStart)
        );
    }

    #[test]
    fn clear_then_a_prompt_moves_the_target() {
        let events = [
            start(Some(A), "startup"),
            prompt(Some(A), "uno"),
            stop(Some(A), "eco: uno"),
            start(Some(B), "clear"),
            prompt(Some(B), "due"),
        ];
        let t = session_trail(&events, A, false);
        assert_eq!(t.live, B);
        assert_eq!(t.target, B);
        assert_eq!(t.ids, vec![A.to_string(), B.to_string()]);
        // Both conversations' turns, in order.
        let texts: Vec<String> = turn_messages_of(&events, &t.ids)
            .into_iter()
            .map(|m| m.text)
            .collect();
        assert_eq!(texts, ["uno", "eco: uno", "due"]);
    }

    #[test]
    fn clear_with_nothing_after_keeps_the_target() {
        let events = [prompt(Some(A), "uno"), start(Some(B), "clear")];
        let t = session_trail(&events, A, true);
        assert_eq!(t.live, B);
        assert_eq!(t.target, A);
        // Without even a line in the first one, the target stays the launch id.
        let t = session_trail(&[start(Some(B), "clear")], A, false);
        assert_eq!((t.live.as_str(), t.target.as_str()), (B, A));
    }

    #[test]
    fn resume_to_another_conversation_and_back() {
        let events = [
            prompt(Some(A), "uno"),
            start(Some(C), "resume"),
            stop(Some(C), "eco"),
        ];
        assert_eq!(session_trail(&events, A, true).target, C);
        // T29b (L1): `/resume` alone moves the target too (a resumed conversation has a
        // transcript); back to the launch one moves it back.
        let t = session_trail(&[start(Some(C), "resume")], A, true);
        assert_eq!((t.live.as_str(), t.target.as_str()), (C, C));
        assert!(t.has_content(C));
        let events = [
            start(Some(B), "clear"),
            prompt(Some(B), "x"),
            start(Some(A), "resume"),
        ];
        let t = session_trail(&events, A, true);
        assert_eq!((t.live.as_str(), t.target.as_str()), (A, A));
        assert_eq!(t.ids, vec![A.to_string(), B.to_string()]);
    }

    #[test]
    fn malformed_ids_are_ignored_and_case_is_folded() {
        // `abc`, empty and missing: nothing moves (empty and missing belong to the live session).
        let events = [
            start(Some("abc"), "clear"),
            prompt(Some("abc"), "x"),
            start(Some(""), "clear"),
            start(None, "clear"),
            prompt(None, "y"),
        ];
        let t = session_trail(&events, A, false);
        assert_eq!((t.live.as_str(), t.target.as_str()), (A, A));
        assert_eq!(t.ids, vec![A.to_string()]);
        // Uppercase: stored lowercased.
        let up = B.to_uppercase();
        let t = session_trail(&[start(Some(&up), "clear"), stop(Some(&up), "z")], A, true);
        assert_eq!(t.target, B);
        // A case-only difference is not a change.
        let up = A.to_uppercase();
        let t = session_trail(
            &[start(Some(&up), "compact"), prompt(Some(&up), "w")],
            A,
            true,
        );
        assert_eq!((t.live.as_str(), t.target.as_str()), (A, A));
        assert_eq!(t.ids.len(), 1);
    }

    /// T29b (M3): a late line of an earlier session moves neither the live id nor the target.
    #[test]
    fn a_stray_line_of_an_earlier_session_does_not_move_the_live_one() {
        let events = [
            prompt(Some(A), "uno"),
            start(Some(B), "clear"),
            stop(Some(A), "eco: uno"),
            prompt(Some(B), "due"),
        ];
        let t = session_trail(&events, A, false);
        assert_eq!((t.live.as_str(), t.target.as_str()), (B, B));
        let events = [
            prompt(Some(A), "uno"),
            start(Some(B), "clear"),
            prompt(Some(B), "due"),
            stop(Some(A), "eco: uno"),
        ];
        let t = session_trail(&events, A, false);
        assert_eq!((t.live.as_str(), t.target.as_str()), (B, B));
        // Its turns still belong to the stretch, in file order.
        let texts: Vec<String> = turn_messages_of(&events, &t.ids)
            .into_iter()
            .map(|m| m.text)
            .collect();
        assert_eq!(texts, ["uno", "due", "eco: uno"]);
        // Before B has content, the stray line keeps the target on A (and live on B).
        let t = session_trail(&events[..3], A, false);
        assert_eq!((t.live.as_str(), t.target.as_str()), (B, B));
        let t = session_trail(
            &[
                prompt(Some(A), "uno"),
                start(Some(B), "clear"),
                stop(Some(A), "x"),
            ],
            A,
            false,
        );
        assert_eq!((t.live.as_str(), t.target.as_str()), (B, A));
        // A `SessionStart` of a known id does move it (`/resume` back).
        let t = session_trail(
            &[
                start(Some(B), "clear"),
                prompt(Some(B), "x"),
                start(Some(A), "compact"),
            ],
            A,
            true,
        );
        assert_eq!((t.live.as_str(), t.target.as_str()), (A, A));
    }

    /// T29b (L1): a permission asked is content; which sessions had content is in the trail.
    #[test]
    fn content_is_a_prompt_an_answer_a_permission_or_a_resume() {
        let perm = ev("permission-prompt", Some(B), "message", "ok?");
        let t = session_trail(&[start(Some(B), "clear"), perm], A, false);
        assert_eq!(t.target, B);
        assert!(t.has_content(B) && !t.has_content(A));
        assert!(t.knows(A) && t.knows(B) && !t.knows(C));
        let idle = ev("idle-prompt", Some(B), "message", "waiting");
        let t = session_trail(&[start(Some(B), "clear"), idle], A, false);
        assert_eq!(t.target, A);
        assert!(t.content.is_empty());
        // `startup`, `clear` and `compact` are not content.
        let t = session_trail(&[start(Some(B), "startup")], A, false);
        assert_eq!(t.target, A);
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
            .tempdir_in(crate::platform::paths::test_tmp())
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
