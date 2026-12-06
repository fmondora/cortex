//! Gli hook dei terminali Claude (T10a §1 «Testo dei turni nel terminale» e §2 «Pausa»).
//!
//! Un terminale Claude con un session-id parte con `--settings <data>/hooks/<terminalID>.json`. Il file
//! dichiara quattro hook (`UserPromptSubmit`, `Stop`, `Notification` con `idle_prompt` e con
//! `permission_prompt`) che lanciano `cortex-hook`: uno script `sh` piccolo, senza rete, che accoda
//! una riga JSON a `<data>/terminal-turns/<terminalID>.jsonl` ed **esce sempre con 0** (un hook di
//! Cortex non blocca mai Claude). Il file dei turni è **di Cortex**: si legge alla chiusura del tratto
//! (testo dei turni nella chat) e quando serve sapere se Claude lavora o aspetta (pausa). Il
//! transcript di Claude Code (`~/.claude/projects/…`) non si legge mai.
//!
//! `cortex-hook` vive nel binario (`SCRIPT`) e si scrive in `<data>/hooks/cortex-hook` alla prima
//! occorrenza: così c'è sia nel bundle sia nelle build di debug senza bundle, ed è uno solo.
//! Il file `--settings` è un oggetto JSON costruito qui ([`settings_json`]): gli hook di T10a e, da
//! T10b, `theme` ([`ClaudeSettings`]); il file si scrive se almeno uno dei due c'è.

use crate::chat::model::{iso_secs, Date, Message, MessageStatus, Role};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const HOOKS_DIR: &str = "hooks";
pub const TURNS_DIR: &str = "terminal-turns";
pub const SCRIPT_NAME: &str = "cortex-hook";
/// Il valore di `via` nei messaggi arrivati da un terminale.
pub const VIA_TERMINAL: &str = "terminal";

/// `cortex-hook <tipo> <file dei turni>`: stdin = il JSON dell'hook (una riga, a capo tolti).
pub const SCRIPT: &str = r#"#!/bin/sh
# cortex-hook (Cortex T10a): accoda una riga JSON al file dei turni del terminale. Niente rete.
# Esce sempre con 0: un hook di Cortex non blocca mai Claude Code.
kind="$1"; out="$2"
[ -n "$kind" ] && [ -n "$out" ] || exit 0
input=$(cat 2>/dev/null | tr '\n\r' '  ' | sed 's/^ *//')
case "$input" in '{'*) ;; *) input='{}' ;; esac
at=$(date -u +%Y-%m-%dT%H:%M:%SZ 2>/dev/null)
printf '{"kind":"%s","at":"%s","input":%s}\n' "$kind" "$at" "$input" >> "$out" 2>/dev/null
exit 0
"#;

/// Gli eventi che Cortex ascolta.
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

    /// Il primo argomento di `cortex-hook` (e `kind` nella riga).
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

    /// Dopo questo evento Claude aspetta te (il conto della pausa parte da qui).
    pub fn waits_for_user(self) -> bool {
        self != HookKind::UserPromptSubmit
    }
}

/// Una riga del file dei turni.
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

/// Scrive `cortex-hook` (eseguibile) se manca o è diverso.
pub fn ensure_script(data: &Path) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let path = script_path(data);
    if std::fs::read_to_string(&path).is_ok_and(|t| t == SCRIPT) {
        return Ok(path);
    }
    std::fs::create_dir_all(hooks_dir(data))?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, SCRIPT)?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

/// Il comando di un hook: script e file quotati da shell (la cartella dati può avere spazi).
pub fn hook_command(script: &Path, kind: HookKind, turns: &Path) -> String {
    use crate::terminal::command::quote;
    format!(
        "{} {} {}",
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

/// Il blocco `hooks` del file `--settings`.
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

/// Che cosa mettere nel file `--settings` di un terminale Claude.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClaudeSettings {
    /// Gli hook di T10a (terminale con un session-id e passo zero 1–2).
    pub hooks: bool,
    /// T10b: `"theme"` (`light-ansi`, `dark-ansi` o `custom:cortex:<slug>`).
    pub theme: Option<String>,
}

impl ClaudeSettings {
    pub fn is_empty(&self) -> bool {
        !self.hooks && self.theme.is_none()
    }
}

/// Il contenuto del file: gli hook (se ci sono) e, accanto, le chiavi di T10b.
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

/// Scrive il file `--settings` del terminale (solo gli hook, come T10a).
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

/// Scrive il file `--settings` del terminale (e, con gli hook, lo script e la cartella dei turni).
/// Il file dei turni parte vuoto.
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

/// Toglie il file `--settings` e quello dei turni di un terminale (a tratto chiuso).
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

/// Le righe leggibili del file dei turni (le altre si saltano). File assente = nessun evento.
pub fn read_events(path: &Path) -> Vec<HookEvent> {
    std::fs::read_to_string(path)
        .map(|t| t.lines().filter_map(parse_line).collect())
        .unwrap_or_default()
}

/// Gli eventi di quella sessione (quelli senza id valgono: l'hook è del terminale).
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

/// I turni del tratto come messaggi della chat (`via: "terminal"`): il tuo testo e la risposta di
/// Claude. Strumenti e permessi non ci sono.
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
    fn righe_e_turni() {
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

    #[test]
    fn settings_con_quattro_hook_e_comandi_quotati() {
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

    #[test]
    fn lo_script_esce_sempre_con_zero() {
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
        // File impossibile da scrivere: esce lo stesso con 0.
        assert_eq!(run(&["stop", "/nonesiste/x/y.jsonl"], "{}"), Some(0));
        assert_eq!(run(&[], ""), Some(0));
        let ev = read_events(&out);
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].text.as_deref(), Some("fatto"));
        assert!(ev[0].at.is_some());
    }
}
