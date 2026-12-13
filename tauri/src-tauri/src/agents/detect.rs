//! Agent detection (port of `AgentDetector.swift`): login shell PATH (once), executable lookup,
//! `--version` with a timeout. All off the UI thread.

use super::provider::{AgentKind, AgentProvider};
use crate::platform;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

pub const BEGIN: &str = "__CORTEX_PATH_BEGIN__";
pub const END: &str = "__CORTEX_PATH_END__";
pub const NOT_FOUND: &str = "not found in PATH";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "state"
)]
pub enum Detection {
    /// `version`: first line of `--version`, `null` if not read (`timedOut` says why).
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

    /// «2.1.332 (Claude Code)», «version not read (timeout)», «not found in PATH».
    pub fn summary(&self) -> String {
        match self {
            Detection::Available {
                version: Some(v), ..
            } => v.clone(),
            Detection::Available {
                timed_out: true, ..
            } => "version not read (timeout)".into(),
            Detection::Available { .. } => "unknown version".into(),
            Detection::Unavailable { reason } => reason.clone(),
        }
    }
}

pub struct ShortResult {
    pub status: Option<i32>,
    pub output: String,
    pub timed_out: bool,
}

/// Short process with a timeout: stdout and stderr together, stdin closed, no extra shell.
/// When the time is up it kills the whole group. `None` if it does not start.
pub fn run_short(
    program: &str,
    args: &[&str],
    env: Option<&[(String, String)]>,
    timeout: Duration,
) -> Option<ShortResult> {
    let (mut reader, writer) = std::io::pipe().ok()?;
    let writer2 = writer.try_clone().ok()?;
    let mut cmd = platform::process::command_in(
        Path::new(program),
        args,
        env.and_then(platform::process::path_in),
    )
    .ok()?;
    cmd.stdin(Stdio::null()).stdout(writer).stderr(writer2);
    if let Some(env) = env {
        cmd.env_clear();
        for (k, v) in env {
            cmd.env(k, v);
        }
    }
    let mut child = platform::process::spawn_in_group(&mut cmd).ok()?;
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
        let st = child.wait();
        platform::process::release(pid);
        let _ = wtx.send(st);
    });
    let (status, timed_out) = match wrx.recv_timeout(timeout) {
        Ok(Ok(st)) => (st.code(), false),
        Ok(Err(_)) => (None, false),
        Err(_) => {
            // Only the group: the child may just have been reaped by the waiting thread.
            // Group created here; if it is gone, ESRCH.
            platform::process::signal_group(pid, platform::process::SIGKILL);
            let _ = wrx.recv_timeout(Duration::from_secs(2));
            (None, true)
        }
    };
    // A grandchild left alive may keep the pipe open: do not wait forever.
    let out = rx.recv_timeout(Duration::from_secs(1)).unwrap_or_default();
    Some(ShortResult {
        status,
        output: String::from_utf8_lossy(&out).into_owned(),
        timed_out,
    })
}

/// The PATH between the markers (the interactive shell may print other things before and after).
pub fn extract_path(output: &str) -> Option<String> {
    let b = output.find(BEGIN)? + BEGIN.len();
    let e = output[b..].find(END)? + b;
    let p = output[b..e].trim();
    (!p.is_empty()).then(|| p.to_string())
}

/// Login shell PATH: interactive first (`-l -i -c`), then login only. The environment is not
/// printed: only `$PATH` is read between two markers.
/// Windows has no login shell: the app's `PATH` as it is.
pub fn login_shell_path(shell: &str, timeout: Duration) -> Option<String> {
    if !platform::process::HAS_LOGIN_SHELL {
        return std::env::var("PATH").ok().filter(|p| !p.is_empty());
    }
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

/// If the login shell does not answer: the app's PATH plus the usual folders.
pub fn fallback_path(app_path: Option<&str>, home: &str) -> String {
    let sep = platform::process::PATH_LIST_SEPARATOR;
    let mut parts: Vec<String> = app_path
        .unwrap_or("")
        .split(sep)
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect();
    for extra in platform::process::usual_bin_dirs(home) {
        if !parts.contains(&extra) {
            parts.push(extra);
        }
    }
    parts.join(&sep.to_string())
}

fn is_executable(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|m| m.is_file() && platform::fs_safety::is_executable(&m, path))
        .unwrap_or(false)
}

/// Absolute path: looked up in PATH (then in the known folders) if it is a name, checked if it is a
/// path.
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
    if platform::process::is_path_like(name) {
        let p = match (name.strip_prefix("~/"), home) {
            (Some(rest), Some(h)) => format!("{}/{rest}", h.trim_end_matches('/')),
            _ => name.to_string(),
        };
        return (platform::process::is_absolute_program(&p) && is_executable(Path::new(&p)))
            .then_some(p);
    }
    // Review fix (T29b H1): Windows tries a native `.exe` on the whole PATH before any `.cmd`.
    let candidates: Vec<String> = search_path
        .split(platform::process::PATH_LIST_SEPARATOR)
        .map(String::from)
        .chain(known.iter().cloned())
        .filter(|d| !d.is_empty())
        .flat_map(|d| platform::process::executable_candidates(&d, name))
        .collect();
    platform::process::search_order(candidates)
        .into_iter()
        .find(|c| is_executable(Path::new(c)))
}

/// First non-empty line of `<executable> --version` (at most 80 characters).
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

/// `home`: where to look for the known install folders; `None` skips them (tests).
/// `install_dirs`: also the usual install folders (`/opt/homebrew/bin`, …); never with a fixed PATH
/// (`CORTEX_AGENTS_PATH`, tests): those are the machine's own.
pub fn detect(
    provider: &AgentProvider,
    search_path: &str,
    timeout: Duration,
    home: Option<&str>,
    install_dirs: bool,
) -> Detection {
    if provider.executable.trim().is_empty() {
        return Detection::Unavailable {
            reason: "command not configured (Settings › Agents)".into(),
        };
    }
    // I36: after the PATH, the usual install folders and the agent's own (as `launch::resolve`).
    let known: Vec<String> = home
        .map(|h| {
            let mut dirs = match install_dirs {
                true => platform::process::install_bin_dirs(h),
                false => vec![],
            };
            for d in AgentProvider::known_directories(provider.kind, h) {
                if !dirs.contains(&d) {
                    dirs.push(d);
                }
            }
            dirs
        })
        .unwrap_or_default();
    let Some(path) = locate(&provider.executable, search_path, &known, home) else {
        let reason = if provider.executable.contains('/') {
            format!("executable not found: {}", provider.executable)
        } else if let (Some(h), false) = (home, known.is_empty()) {
            let shown: Vec<String> = known
                .iter()
                .map(|k| match k.strip_prefix(&format!("{h}/")) {
                    Some(r) => format!("~/{r}"),
                    None => k.clone(),
                })
                .collect();
            let fix = super::launch::override_var(provider.kind)
                .map(|v| format!("; or set {v}"))
                .unwrap_or_default();
            format!("{NOT_FOUND} nor in {}{fix}", shown.join(", "))
        } else {
            NOT_FOUND.into()
        };
        return Detection::Unavailable { reason };
    };
    // I36: the probe runs as a launch would (a Node script with its `node` first); a Node script with
    // no `node` cannot run: it is not available, and the reason says what to do.
    let run_path = match super::launch::launch_path_with(
        provider.kind,
        Path::new(&path),
        Some(search_path),
        || locate("node", search_path, &[], None).map(std::path::PathBuf::from),
    ) {
        Ok(p) => p.unwrap_or_else(|| search_path.to_string()),
        Err(reason) => return Detection::Unavailable { reason },
    };
    let (version, timed_out) = version(&path, &run_path, timeout);
    Detection::Available {
        path,
        version,
        timed_out,
    }
}

/// All providers in parallel (one thread each).
pub fn detect_all(
    providers: &[AgentProvider],
    search_path: &str,
    timeout: Duration,
    home: Option<&str>,
    install_dirs: bool,
) -> Vec<(AgentKind, Detection)> {
    std::thread::scope(|scope| {
        let handles: Vec<_> = providers
            .iter()
            .map(|p| {
                scope.spawn(move || (p.kind, detect(p, search_path, timeout, home, install_dirs)))
            })
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    })
}

/// Windows only (run by the `windows-latest` CI job; compiled, not run from the Mac).
#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    #[test]
    fn a_cmd_shim_is_found_on_a_fake_path_through_pathext() {
        let dir = tempfile::tempdir().unwrap();
        let shim = dir.path().join("claude.cmd");
        std::fs::write(&shim, "@echo 1.0.0 (Fake)\r\n").unwrap();
        let search = format!("C:\\nowhere;{}", dir.path().display());
        let found = locate("claude", &search, &[], None).expect("claude.cmd on the fake PATH");
        assert!(found.to_lowercase().ends_with("claude.cmd"), "{found}");
        let (version, timed_out) = version(&found, &search, Duration::from_secs(10));
        assert!(!timed_out);
        assert_eq!(version.as_deref(), Some("1.0.0 (Fake)"));
    }
}
