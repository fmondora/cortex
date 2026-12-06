//! Esecuzione di git (porta di `Git.swift`): `/usr/bin/git` con argomenti in array (mai una shell),
//! stdout e stderr catturati in parallelo, nessuna richiesta interattiva (credenziali, editor).
//! Niente libgit2.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

pub const GIT: &str = "/usr/bin/git";

/// Un `.git` che git non deve seguire: un link, o un file `gitdir:` che porta dentro la cartella
/// stessa (un worktree dove un agente scrive potrebbe essersi fatto un gitdir con la sua config, e
/// git eseguirebbe ciò che quella config dice). Controllato prima di ogni comando.
pub fn untrusted_gitdir(dir: &Path) -> Option<String> {
    let marker = dir.join(".git");
    let meta = std::fs::symlink_metadata(&marker).ok()?;
    if meta.file_type().is_symlink() {
        return Some(format!(
            "{} è un link simbolico: git non parte.",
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
            "{}: gitdir non trovato, git non parte.",
            marker.display()
        ));
    };
    if target.starts_with(&root) {
        return Some(format!(
            "{}: il gitdir sta dentro la cartella di lavoro, git non parte.",
            marker.display()
        ));
    }
    // Un gitdir vero sta in `<repo>/.git/worktrees/<nome>` (worktree) o `.git/modules/…` (submodule).
    let names: Vec<_> = target.components().map(|c| c.as_os_str()).collect();
    let known = names
        .windows(2)
        .any(|w| w[0] == ".git" && (w[1] == "worktrees" || w[1] == "modules"));
    (!known).then(|| {
        format!(
            "{}: il gitdir non è quello di un worktree, git non parte.",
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

    /// Messaggio leggibile: stdout e stderr (i conflitti di merge escono su stdout).
    pub fn message(&self) -> String {
        [self.stdout.trim(), self.stderr.trim()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Come chiamare git. `extra_env` serve ai test (es. `GIT_CONFIG_GLOBAL=/dev/null`: nessuna
/// configurazione dell'utente letta).
#[derive(Debug, Clone, Default)]
pub struct Git {
    pub extra_env: Vec<(String, String)>,
}

impl Git {
    /// Per i test: niente configurazione globale o di sistema, identità e hook neutri.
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
        let mut cmd = Command::new(GIT);
        // Niente fsmonitor: è un comando che git esegue, e un worktree scritto da un agente non deve
        // poterne scegliere uno.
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
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Impossibile eseguire git: {e}"))?;
        // Le due pipe in parallelo: una piena bloccherebbe git per sempre.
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
        let status = child
            .wait()
            .map_err(|e| format!("Impossibile eseguire git: {e}"))?;
        Ok(GitResult {
            status: status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&err).into_owned(),
        })
    }

    /// Come `run`, ma un esito non zero diventa un errore con il messaggio di git.
    pub fn check(&self, args: &[&str], dir: &Path) -> Result<GitResult, String> {
        let r = self.run(args, dir)?;
        if r.ok() {
            Ok(r)
        } else {
            let m = r.message();
            let cmd = args.first().copied().unwrap_or("");
            Err(if m.is_empty() {
                format!("«git {cmd}» non è riuscito.")
            } else {
                format!("«git {cmd}» non è riuscito: {m}")
            })
        }
    }
}
