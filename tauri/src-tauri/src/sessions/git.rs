//! Esecuzione di git (porta di `Git.swift`): `/usr/bin/git` con argomenti in array (mai una shell),
//! stdout e stderr catturati in parallelo, nessuna richiesta interattiva (credenziali, editor).
//! Niente libgit2.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

pub const GIT: &str = "/usr/bin/git";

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
        let mut cmd = Command::new(GIT);
        cmd.args(args)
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
