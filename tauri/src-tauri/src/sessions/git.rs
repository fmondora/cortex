//! Running git (port of `Git.swift`): the system git ([`crate::platform::process::git_program`],
//! `/usr/bin/git` on macOS) with arguments in an array (never a shell),
//! stdout and stderr captured in parallel, no interactive prompts (credentials, editor).
//! No libgit2.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

/// A `.git` git must not follow: a link, or a `gitdir:` file leading into the folder itself (a
/// worktree where an agent writes could have made itself a gitdir with its own config, and git would
/// run what that config says). Checked before every command.
pub fn untrusted_gitdir(dir: &Path) -> Option<String> {
    let marker = dir.join(".git");
    let meta = std::fs::symlink_metadata(&marker).ok()?;
    if meta.file_type().is_symlink() {
        return Some(format!(
            "{} is a symbolic link: git does not start.",
            marker.display()
        ));
    }
    if !meta.file_type().is_file() {
        return None;
    }
    let text = std::fs::read_to_string(&marker).unwrap_or_default();
    let target = text.lines().find_map(|l| l.strip_prefix("gitdir:"))?.trim();
    let target = dir.join(target);
    let (Ok(target), Ok(root)) = (target.canonicalize(), dir.canonicalize()) else {
        return Some(format!(
            "{}: gitdir not found, git does not start.",
            marker.display()
        ));
    };
    if target.starts_with(&root) {
        return Some(format!(
            "{}: the gitdir is inside the working folder, git does not start.",
            marker.display()
        ));
    }
    // A real gitdir lives in `<repo>/.git/worktrees/<name>` (worktree) or `.git/modules/…` (submodule).
    let names: Vec<_> = target.components().map(|c| c.as_os_str()).collect();
    let known = names
        .windows(2)
        .any(|w| w[0] == ".git" && (w[1] == "worktrees" || w[1] == "modules"));
    (!known).then(|| {
        format!(
            "{}: the gitdir is not a worktree's one, git does not start.",
            marker.display()
        )
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitResult {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

impl GitResult {
    pub fn ok(&self) -> bool {
        self.status == 0
    }

    /// Readable message: stdout and stderr (merge conflicts come out on stdout).
    pub fn message(&self) -> String {
        [self.stdout.trim(), self.stderr.trim()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// How to call git. `extra_env` is for the tests (e.g. `GIT_CONFIG_GLOBAL=/dev/null`: no user
/// configuration read).
#[derive(Debug, Clone, Default)]
pub struct Git {
    pub extra_env: Vec<(String, String)>,
}

impl Git {
    /// For the tests: no global or system configuration, neutral identity and hooks.
    pub fn isolated() -> Self {
        Git {
            extra_env: vec![
                ("GIT_CONFIG_GLOBAL".into(), "/dev/null".into()),
                ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
            ],
        }
    }

    pub fn run(&self, args: &[&str], dir: &Path) -> Result<GitResult, String> {
        if let Some(why) = untrusted_gitdir(dir) {
            return Err(why);
        }
        let mut cmd = Command::new(crate::platform::process::git_program());
        // No fsmonitor: it is a command git runs, and a worktree written by an agent must not be
        // able to choose one.
        cmd.args(["-c", "core.fsmonitor=false"])
            .args(args)
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_EDITOR", "true")
            .env("GIT_MERGE_AUTOEDIT", "no")
            .env("GIT_OPTIONAL_LOCKS", "0");
        for (k, v) in &self.extra_env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().map_err(|e| format!("Cannot run git: {e}"))?;
        // The two pipes in parallel: a full one would block git forever.
        let mut out = child.stdout.take();
        let reader = std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(o) = out.as_mut() {
                let _ = o.read_to_end(&mut buf);
            }
            buf
        });
        let mut err = Vec::new();
        if let Some(mut e) = child.stderr.take() {
            let _ = e.read_to_end(&mut err);
        }
        let stdout = reader.join().unwrap_or_default();
        let status = child.wait().map_err(|e| format!("Cannot run git: {e}"))?;
        Ok(GitResult {
            status: status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&err).into_owned(),
        })
    }

    /// Like `run`, but a non-zero outcome becomes an error with git's message.
    pub fn check(&self, args: &[&str], dir: &Path) -> Result<GitResult, String> {
        let r = self.run(args, dir)?;
        if r.ok() {
            Ok(r)
        } else {
            let m = r.message();
            let cmd = args.first().copied().unwrap_or("");
            Err(if m.is_empty() {
                format!("“git {cmd}” failed.")
            } else {
                format!("“git {cmd}” failed: {m}")
            })
        }
    }
}
