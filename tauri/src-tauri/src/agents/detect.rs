//! Rilevamento degli agenti (porta di `AgentDetector.swift`): PATH della shell di login (una volta),
//! ricerca degli eseguibili, `--version` con timeout. Tutto fuori dal thread della UI.

use super::provider::{AgentKind, AgentProvider};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

pub const BEGIN: &str = "__CORTEX_PATH_BEGIN__";
pub const END: &str = "__CORTEX_PATH_END__";
pub const NOT_FOUND: &str = "non trovato nel PATH";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "state"
)]
pub enum Detection {
    /// `version`: prima riga di `--version`, `null` se non letta (`timedOut` dice perché).
    Available {
        path: String,
        version: Option<String>,
        timed_out: bool,
    },
    Unavailable {
        reason: String,
    },
}

impl Detection {
    pub fn path(&self) -> Option<&str> {
        match self {
            Detection::Available { path, .. } => Some(path),
            Detection::Unavailable { .. } => None,
        }
    }

    /// «2.1.332 (Claude Code)», «versione non letta (timeout)», «non trovato nel PATH».
    pub fn summary(&self) -> String {
        match self {
            Detection::Available {
                version: Some(v), ..
            } => v.clone(),
            Detection::Available {
                timed_out: true, ..
            } => "versione non letta (timeout)".into(),
            Detection::Available { .. } => "versione sconosciuta".into(),
            Detection::Unavailable { reason } => reason.clone(),
        }
    }
}

pub struct ShortResult {
    pub status: Option<i32>,
    pub output: String,
    pub timed_out: bool,
}

/// Processo breve con timeout: stdout e stderr insieme, stdin chiuso, nessuna shell aggiunta.
/// Allo scadere uccide l'intero gruppo. `None` se non parte.
pub fn run_short(
    program: &str,
    args: &[&str],
    env: Option<&[(String, String)]>,
    timeout: Duration,
) -> Option<ShortResult> {
    let (mut reader, writer) = std::io::pipe().ok()?;
    let writer2 = writer.try_clone().ok()?;
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(writer)
        .stderr(writer2)
        .process_group(0);
    if let Some(env) = env {
        cmd.env_clear();
        for (k, v) in env {
            cmd.env(k, v);
        }
    }
    let mut child = cmd.spawn().ok()?;
    drop(cmd);
    let pid = child.id() as i32;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = reader.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    let (wtx, wrx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = wtx.send(child.wait());
    });
    let (status, timed_out) = match wrx.recv_timeout(timeout) {
        Ok(Ok(st)) => (st.code(), false),
        Ok(Err(_)) => (None, false),
        Err(_) => {
            // Solo il gruppo: il figlio potrebbe essere appena stato raccolto dal thread d'attesa.
            // SAFETY: gruppo creato qui (`process_group(0)`); se non c'è più, ESRCH.
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
            let _ = wrx.recv_timeout(Duration::from_secs(2));
            (None, true)
        }
    };
    // Un nipote rimasto vivo può tenere aperta la pipe: non si aspetta all'infinito.
    let out = rx.recv_timeout(Duration::from_secs(1)).unwrap_or_default();
    Some(ShortResult {
        status,
        output: String::from_utf8_lossy(&out).into_owned(),
        timed_out,
    })
}

/// Il PATH fra i marcatori (la shell interattiva può stampare altro prima e dopo).
pub fn extract_path(output: &str) -> Option<String> {
    let b = output.find(BEGIN)? + BEGIN.len();
    let e = output[b..].find(END)? + b;
    let p = output[b..e].trim();
    (!p.is_empty()).then(|| p.to_string())
}

/// PATH della shell di login: prima interattiva (`-l -i -c`), poi solo login. L'ambiente non si
/// stampa: si legge solo `$PATH` fra due marcatori.
pub fn login_shell_path(shell: &str, timeout: Duration) -> Option<String> {
    let script = format!("printf '%s%s%s' {BEGIN} \"$PATH\" {END}");
    for flags in [&["-l", "-i", "-c"][..], &["-l", "-c"][..]] {
        let mut args: Vec<&str> = flags.to_vec();
        args.push(&script);
        if let Some(r) = run_short(shell, &args, None, timeout) {
            if !r.timed_out {
                if let Some(p) = extract_path(&r.output) {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Se la shell di login non risponde: il PATH dell'app più le cartelle tipiche.
pub fn fallback_path(app_path: Option<&str>, home: &str) -> String {
    let mut parts: Vec<String> = app_path
        .unwrap_or("")
        .split(':')
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect();
    let local = format!("{home}/.local/bin");
    for extra in [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        local.as_str(),
        "/usr/bin",
        "/bin",
        "/usr/sbin",
        "/sbin",
    ] {
        if !parts.iter().any(|p| p == extra) {
            parts.push(extra.into());
        }
    }
    parts.join(":")
}

fn is_executable(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// Percorso assoluto: cercato nel PATH (poi nelle cartelle note) se è un nome, controllato se è
/// un percorso.
pub fn locate(
    executable: &str,
    search_path: &str,
    known: &[String],
    home: Option<&str>,
) -> Option<String> {
    let name = executable.trim();
    if name.is_empty() {
        return None;
    }
    if name.contains('/') {
        let p = match (name.strip_prefix("~/"), home) {
            (Some(rest), Some(h)) => format!("{}/{rest}", h.trim_end_matches('/')),
            _ => name.to_string(),
        };
        return (p.starts_with('/') && is_executable(Path::new(&p))).then_some(p);
    }
    search_path
        .split(':')
        .map(String::from)
        .chain(known.iter().cloned())
        .filter(|d| !d.is_empty())
        .map(|d| format!("{}/{name}", d.trim_end_matches('/')))
        .find(|c| is_executable(Path::new(c)))
}

/// Prima riga non vuota di `<eseguibile> --version` (al massimo 80 caratteri).
pub fn version(path: &str, search_path: &str, timeout: Duration) -> (Option<String>, bool) {
    let mut env: Vec<(String, String)> = std::env::vars().collect();
    env.retain(|(k, _)| k != "PATH");
    env.push(("PATH".into(), search_path.into()));
    match run_short(path, &["--version"], Some(&env), timeout) {
        None => (None, false),
        Some(r) if r.timed_out => (None, true),
        Some(r) if r.status == Some(0) => (
            r.output
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(|l| l.chars().take(80).collect()),
            false,
        ),
        Some(_) => (None, false),
    }
}

/// `home`: dove cercare le cartelle d'installazione note; `None` le salta (test).
pub fn detect(
    provider: &AgentProvider,
    search_path: &str,
    timeout: Duration,
    home: Option<&str>,
) -> Detection {
    if provider.executable.trim().is_empty() {
        return Detection::Unavailable {
            reason: "comando non configurato (Impostazioni › Agenti)".into(),
        };
    }
    let known = home
        .map(|h| AgentProvider::known_directories(provider.kind, h))
        .unwrap_or_default();
    let Some(path) = locate(&provider.executable, search_path, &known, home) else {
        let reason = if provider.executable.contains('/') {
            format!("eseguibile non trovato: {}", provider.executable)
        } else if let (Some(h), false) = (home, known.is_empty()) {
            let shown: Vec<String> = known
                .iter()
                .map(|k| match k.strip_prefix(&format!("{h}/")) {
                    Some(r) => format!("~/{r}"),
                    None => k.clone(),
                })
                .collect();
            format!("{NOT_FOUND} né in {}", shown.join(", "))
        } else {
            NOT_FOUND.into()
        };
        return Detection::Unavailable { reason };
    };
    let (version, timed_out) = version(&path, search_path, timeout);
    Detection::Available {
        path,
        version,
        timed_out,
    }
}

/// Tutti i provider in parallelo (un thread ciascuno).
pub fn detect_all(
    providers: &[AgentProvider],
    search_path: &str,
    timeout: Duration,
    home: Option<&str>,
) -> Vec<(AgentKind, Detection)> {
    std::thread::scope(|scope| {
        let handles: Vec<_> = providers
            .iter()
            .map(|p| scope.spawn(move || (p.kind, detect(p, search_path, timeout, home))))
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    })
}
