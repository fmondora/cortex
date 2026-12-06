//! Riassunto LOCALE della storia (porta di `ChatContextSummary`): gli ultimi scambi
//! utente/assistente, testo troncato, al massimo ~4.000 caratteri, nessun modello. Serve a
//! «Riparti con un riassunto» e a «Duplica». Qui anche il marcatore «◇» e la pulizia degli
//! argomenti salvati nella diagnostica (`ChatDiagnostics.redacted`).

use super::model::{Message, MessageStatus, Role, TerminalSpan};

pub const HEADER: &str = "[Context resumed by Cortex]";
pub const FOOTER: &str = "[End of resumed context]";
pub const INTRO: &str = "The previous session of this chat is not available: these are the latest exchanges, summarized by Cortex (truncated text). Take them into account when answering the message that follows.";
pub const MAX_CHARACTERS: usize = 4_000;
pub const MAX_EXCHANGES: usize = 6;
pub const MESSAGE_CHARACTERS: usize = 600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exchange {
    pub user: String,
    pub assistant: String,
}

fn count(s: &str) -> usize {
    s.chars().count()
}

/// Spazi e a capo compressi in uno spazio.
pub fn normalized(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn truncate(text: &str, len: usize) -> String {
    if count(text) > len {
        let head: String = text.chars().take(len.saturating_sub(1).max(1)).collect();
        format!("{head}…")
    } else {
        text.to_string()
    }
}

/// Corpo senza una riga finale fatta solo di «◇» (fuori da un blocco di codice aperto).
pub fn split_end_marker(text: &str) -> (String, bool) {
    let trimmed = text.trim_end();
    let line_start = trimmed.rfind('\n').map(|i| i + 1).unwrap_or(0);
    if trimmed[line_start..].trim_matches(|c: char| c == ' ' || c == '\t') != "◇" {
        return (text.to_string(), false);
    }
    let body = trimmed[..line_start].trim_end().to_string();
    let fences = body
        .split('\n')
        .filter(|l| {
            let t = l.trim_matches(|c: char| c == ' ' || c == '\t');
            t.starts_with("```") || t.starts_with("~~~")
        })
        .count();
    if fences % 2 != 0 {
        return (text.to_string(), false);
    }
    (body, true)
}

pub fn exchanges(messages: &[Message]) -> Vec<Exchange> {
    let mut out: Vec<Exchange> = vec![];
    for m in messages {
        let raw = if m.role == Role::Assistant {
            split_end_marker(&m.text).0
        } else {
            m.text.clone()
        };
        let text = normalized(&raw);
        if text.is_empty() {
            continue;
        }
        match m.role {
            Role::User => out.push(Exchange {
                user: text,
                assistant: String::new(),
            }),
            Role::Assistant => {
                let Some(last) = out.last_mut() else {
                    continue;
                };
                let suffix = if m.status == MessageStatus::Interrupted {
                    " (interrupted)"
                } else {
                    ""
                };
                last.assistant = if last.assistant.is_empty() {
                    format!("{text}{suffix}")
                } else {
                    format!("{} {text}{suffix}", last.assistant)
                };
            }
            Role::System | Role::Tool => {}
        }
    }
    out
}

fn render(ex: &[Exchange]) -> String {
    let body = ex
        .iter()
        .map(|e| {
            let mut lines = vec![format!("User: {}", truncate(&e.user, MESSAGE_CHARACTERS))];
            if !e.assistant.is_empty() {
                lines.push(format!(
                    "Claude: {}",
                    truncate(&e.assistant, MESSAGE_CHARACTERS)
                ));
            }
            lines.join("\n")
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    format!("{HEADER}\n{INTRO}\n\n{body}\n{FOOTER}")
}

/// Il riassunto, o `None` se non c'è nessuno scambio.
pub fn build(messages: &[Message]) -> Option<String> {
    let all = exchanges(messages);
    let mut selected: Vec<Exchange> = all[all.len().saturating_sub(MAX_EXCHANGES)..].to_vec();
    if selected.is_empty() {
        return None;
    }
    let mut text = render(&selected);
    while count(&text) > MAX_CHARACTERS && selected.len() > 1 {
        selected.remove(0);
        text = render(&selected);
    }
    if count(&text) > MAX_CHARACTERS {
        let overhead = count(&render(&[Exchange {
            user: String::new(),
            assistant: String::new(),
        }]));
        let room = 40.max(MAX_CHARACTERS.saturating_sub(overhead) / 2);
        selected = selected
            .iter()
            .map(|e| Exchange {
                user: truncate(&e.user, room),
                assistant: truncate(&e.assistant, room),
            })
            .collect();
        text = render(&selected);
        if count(&text) > MAX_CHARACTERS {
            let head: String = text
                .chars()
                .take(MAX_CHARACTERS - count(FOOTER) - 2)
                .collect();
            text = format!("{head}…\n{FOOTER}");
        }
    }
    Some(text)
}

/// Messaggio per Claude: riassunto, riga vuota, prompt.
pub fn prompt_after(prompt: &str, messages: &[Message]) -> String {
    match build(messages) {
        Some(s) => format!("{s}\n\n{prompt}"),
        None => prompt.to_string(),
    }
}

/// T10a: tratti nel terminale senza testo catturato (nessun messaggio `via: "terminal"` dentro).
pub fn spans_without_text(spans: &[TerminalSpan], messages: &[Message]) -> usize {
    spans
        .iter()
        .filter(|s| {
            !messages.iter().any(|m| {
                m.via.as_deref() == Some("terminal")
                    && m.date >= s.started_at - chrono::Duration::seconds(1)
                    && s.ended_at.is_none_or(|e| m.date <= e)
            })
        })
        .count()
}

/// T10a: la riga del riassunto che segnala i tratti senza testo.
pub fn spans_note(count: usize) -> String {
    let what = if count == 1 {
        "one stretch".to_string()
    } else {
        format!("{count} stretches")
    };
    format!("[Cortex note: this conversation also has {what} in the terminal whose text the summary does not have.]")
}

/* ---------- Diagnostica ripulita ---------- */

pub const HIDDEN: &str = "‹hidden›";
pub const PROMPT_CHARACTERS: usize = 200;

fn token_like(s: &str) -> bool {
    s.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '_' || c == '-' || c == '=')
}

/// Nasconde ciò che sembra una chiave: `sk-…`, `NOME_KEY=…`, `Bearer …`/`Basic …`, token lunghi.
/// Versione senza espressioni regolari di `ChatDiagnostics.redactedText` (stessi casi tranne le
/// coppie JSON `"token": "…"`, che negli argomenti della chat non compaiono).
pub fn redacted_text(text: &str) -> String {
    let mut out: Vec<String> = vec![];
    let mut hide_next = false;
    for word in text.split(' ') {
        if hide_next && !word.is_empty() {
            out.push(HIDDEN.into());
            hide_next = false;
            continue;
        }
        let lower = word.to_lowercase();
        if lower == "bearer" || lower == "basic" {
            out.push(word.into());
            hide_next = true;
            continue;
        }
        if let Some(i) = word.find("sk-") {
            let rest = &word[i + 3..];
            if rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .count()
                >= 8
            {
                out.push(format!("{}{HIDDEN}", &word[..i]));
                continue;
            }
        }
        if let Some((name, value)) = word.split_once('=') {
            let up = name.to_uppercase();
            if !value.is_empty()
                && ["KEY", "TOKEN", "SECRET", "PASSWORD"]
                    .iter()
                    .any(|f| up.contains(f))
            {
                out.push(format!("{name}={HIDDEN}"));
                continue;
            }
        }
        if word.chars().count() >= 40 && token_like(word) {
            out.push(HIDDEN.into());
            continue;
        }
        out.push(word.into());
    }
    out.join(" ")
}

/// Argomenti senza segreti: il prompt (dopo `-p`) ripulito e troncato; i flag sono di Cortex.
pub fn redacted_arguments(args: &[String]) -> Vec<String> {
    let mut out = vec![];
    let mut prompt_next = false;
    for a in args {
        if prompt_next {
            out.push(truncate(&redacted_text(&normalized(a)), PROMPT_CHARACTERS));
            prompt_next = false;
            continue;
        }
        if a == "-p" || a == "--print" {
            prompt_next = true;
        }
        out.push(redacted_text(a));
    }
    out
}
