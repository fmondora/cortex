//! T34 (H2a): the `--settings` file of every Full turn (an area chat's, a bot's own chat): Claude
//! Code's Bash sandbox on, with Cortex's data folder (and, for a bot, the areas and its control
//! files) out of its writes, and the same paths denied to Edit and Write.
//!
//! - `sandbox.enabled`: Bash runs in Claude Code's sandbox (Seatbelt on macOS, bubblewrap on Linux):
//!   it writes only the working folder, the `--add-dir` folders and the temporary folder, minus
//!   `sandbox.filesystem.denyWrite`.
//! - `sandbox.allowUnsandboxedCommands: false`: no retry outside the sandbox
//!   (`dangerouslyDisableSandbox`).
//! - `sandbox.failIfUnavailable: true`: where the sandbox cannot start (native Windows, Linux without
//!   bubblewrap) the turn refuses to start instead of running Bash unconfined.
//!
//! The flag's settings sit above the user's, the project's and the local files, so these keys win;
//! lists (`permissions.deny`, `sandbox.excludedCommands`, `denyWrite`) merge with theirs. What stays
//! outside the sandbox (the user's `excludedCommands`, hooks, MCP servers) is the documented caveat
//! (docs/impl/T33-chat-mode-full.md, T34); [`crate::owned`] checks the files behind it.

use crate::error::{CortexError, CortexResult};
use crate::platform::fs_safety;
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};

/// `Edit(//<path>)` and `Write(//<path>)` for each absolute path (`//`: absolute in a permission rule).
pub fn write_rules(paths: &[String]) -> Vec<String> {
    let mut out = vec![];
    for p in paths {
        for tool in ["Edit", "Write"] {
            out.push(format!("{tool}(/{p})"));
        }
    }
    out
}

/// The settings: `allow` (omitted when empty: the user's settings decide), `deny`, and the sandbox
/// with `deny_write` (absolute paths, `**` allowed).
pub fn settings_json(allow: &[String], deny: &[String], deny_write: &[String]) -> Value {
    let mut permissions = serde_json::Map::new();
    if !allow.is_empty() {
        permissions.insert("allow".into(), json!(allow));
    }
    permissions.insert("deny".into(), json!(deny));
    json!({
        "permissions": permissions,
        "sandbox": {
            "enabled": true,
            "allowUnsandboxedCommands": false,
            "failIfUnavailable": true,
            "filesystem": { "denyWrite": deny_write },
        },
    })
}

fn trim(p: &str) -> &str {
    let t = p.trim_end_matches(['/', '\\']);
    if t.is_empty() {
        p
    } else {
        t
    }
}

/// An area chat's Full turn: never Cortex's data folder, and never the Claude Code project config of
/// its working folder (`.claude/`: settings, hook scripts; `.mcp.json`): a turn writing them would
/// choose the next turn's hooks, MCP servers and sandbox exclusions, which run outside the sandbox.
/// Nor the repository's git hooks and config (`core.hooksPath`, `core.fsmonitor`, submodules' and
/// worktrees' own config), nor a worktree's `.git` pointer file: Cortex's own git calls and the
/// user's terminal run what they name outside any sandbox. Commits still work. Nor the turn folder
/// when it is outside `<data>` ([`crate::bots::mcp::run_dir`]).
pub fn area_paths(data_dir: &Path, cwd: &str) -> Vec<String> {
    let data = data_dir.to_string_lossy();
    let data = trim(&data);
    let cwd = trim(cwd);
    let mut out = vec![
        data.to_string(),
        format!("{data}/**"),
        format!("{cwd}/.claude"),
        format!("{cwd}/.claude/**"),
        format!("{cwd}/.mcp.json"),
    ];
    out.extend(git_paths(cwd));
    out.extend(run_dir_paths(data_dir));
    out
}

/// The git metadata a Full turn must not write in `cwd` (a folder entry recurses; `/**` for Linux),
/// and the folder `core.hooksPath` names (husky's `.husky/`, say: in the working tree).
pub fn git_paths(cwd: &str) -> Vec<String> {
    let git = format!("{cwd}/.git");
    let mut out = vec![];
    if std::fs::symlink_metadata(&git).is_ok_and(|m| !m.is_dir()) {
        // A worktree: `.git` says where its repository is.
        out.push(git);
    } else {
        for d in ["hooks", "modules", "worktrees", "info"] {
            out.push(format!("{git}/{d}"));
            out.push(format!("{git}/{d}/**"));
        }
        out.push(format!("{git}/config"));
        out.push(format!("{git}/config.worktree"));
    }
    if let Some(h) = hooks_path(cwd) {
        out.push(format!("{h}/**"));
        out.push(h);
    }
    out
}

/// `core.hooksPath` as git resolves it in `cwd` (relative: from the working tree), if set.
fn hooks_path(cwd: &str) -> Option<String> {
    let o = std::process::Command::new("git")
        .args(["-C", cwd, "config", "--get", "core.hooksPath"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let v = String::from_utf8(o.stdout).ok()?;
    let v = v.trim();
    if !o.status.success() || v.is_empty() {
        return None;
    }
    let p = if let Some(rest) = v.strip_prefix("~/") {
        PathBuf::from(std::env::var_os(crate::platform::paths::HOME_ENV_KEY)?).join(rest)
    } else {
        Path::new(cwd).join(v)
    };
    Some(trim(&p.to_string_lossy()).to_string())
}

/// The turn folder, when it is not under `<data>` (a long data path falls back to a temp folder).
pub fn run_dir_paths(data_dir: &Path) -> Vec<String> {
    let run = crate::bots::mcp::run_dir(data_dir);
    if run.starts_with(data_dir) {
        return vec![];
    }
    let run = run.to_string_lossy();
    let run = trim(&run);
    vec![run.to_string(), format!("{run}/**")]
}

/// The settings of an area chat's Full turn.
pub fn area_settings(data: &Path, cwd: &str) -> Value {
    let paths = area_paths(data, cwd);
    settings_json(&[], &write_rules(&paths), &paths)
}

/// Writes `v` to a new private file in Cortex's turn folder (`0700`, the file `0600`, never through
/// a symlink). The caller removes it when the turn ends.
pub fn write_turn_file(data: &Path, v: &Value) -> CortexResult<PathBuf> {
    let dir = crate::bots::mcp::run_dir(data);
    std::fs::create_dir_all(&dir).map_err(|e| CortexError::io("turn folder", &e))?;
    let _ = fs_safety::make_private_dir(&dir);
    let short = crate::chat::model::new_id().replace('-', "")[..12].to_lowercase();
    let path = dir.join(format!("chat-{short}.settings.json"));
    let mut f = fs_safety::open_private(
        &path,
        fs_safety::PrivateOpen {
            create_new: true,
            no_follow: true,
            ..Default::default()
        },
    )
    .map_err(|e| CortexError::io("turn settings", &e))?;
    f.write_all(v.to_string().as_bytes())
        .map_err(|e| CortexError::io("turn settings", &e))?;
    Ok(path)
}
