//! T10b §2 «Segni sulle righe tue»: integrazione della shell con le sequenze OSC 133 (inizio prompt
//! `A`, fine prompt `B`, inizio comando `C`, fine comando `D;<codice>`), come fanno altri terminali.
//! xterm le riceve e mette una barretta sulle righe di comando (`src/terminal/marks.ts`).
//!
//! **Mai nei file dell'utente.** Gli script stanno in `<data>/shell-integration/` e si iniettano
//! all'avvio della sola Shell (gli agenti no):
//! - zsh: `ZDOTDIR=<data>/shell-integration/zsh`. Il nostro `.zshenv` rimette la `ZDOTDIR`
//!   dell'utente (o la toglie, se non c'era: zsh torna a `$HOME`), carica il suo `.zshenv` e, solo se
//!   la shell è interattiva, l'integrazione; da lì zsh legge `.zprofile`, `.zshrc` e `.zlogin`
//!   dell'utente come sempre. I nostri `precmd`/`preexec` si aggiungono al primo prompt, cioè **dopo**
//!   tutti i file dell'utente, e non tolgono i suoi.
//! - bash: `bash --init-file <script> -i`. Lo script fa ciò che fa una shell di login (`/etc/profile`,
//!   poi il primo fra `~/.bash_profile`, `~/.bash_login`, `~/.profile`), poi aggiunge
//!   `PROMPT_COMMAND` e una trap `DEBUG` (non se l'utente ne ha già una: allora niente segni).
//! - fish: `fish -l --init-command 'source <script>'` (dopo la configurazione dell'utente).
//! - sh, ksh, dash e shell sconosciute: niente integrazione, il terminale è quello di sempre.
//!
//! Se un file dell'utente rompe l'integrazione (azzera `precmd_functions`, ridefinisce la trap) il
//! terminale funziona come prima, senza segni.

use super::command::{quote_for_fish, TerminalCommand};
use std::path::{Path, PathBuf};

pub const DIR: &str = "shell-integration";

/// Variabile con la `ZDOTDIR` dell'utente (solo se era impostata).
pub const USER_ZDOTDIR: &str = "CORTEX_USER_ZDOTDIR";
/// Variabile con il percorso dello script di zsh.
pub const ZSH_SCRIPT_VAR: &str = "CORTEX_ZSH_INTEGRATION";

pub const ZSHENV: &str = r#"# Cortex: integrazione della shell (OSC 133). File generato da Cortex, non modificarlo: viene
# riscritto. Rimette la ZDOTDIR dell'utente, carica il suo .zshenv e, nelle shell interattive,
# l'integrazione di Cortex (che si aggancia al primo prompt, dopo .zprofile, .zshrc e .zlogin).
if [[ -n "${CORTEX_USER_ZDOTDIR+x}" ]]; then
  ZDOTDIR="$CORTEX_USER_ZDOTDIR"
  unset CORTEX_USER_ZDOTDIR
else
  unset ZDOTDIR
fi
if [[ -r "${ZDOTDIR:-$HOME}/.zshenv" ]]; then
  builtin source -- "${ZDOTDIR:-$HOME}/.zshenv"
fi
if [[ -o interactive && -n "${CORTEX_ZSH_INTEGRATION-}" && -r "$CORTEX_ZSH_INTEGRATION" ]]; then
  builtin source -- "$CORTEX_ZSH_INTEGRATION"
fi
unset CORTEX_ZSH_INTEGRATION
"#;

pub const ZSH: &str = r#"# Cortex: segni OSC 133 per zsh. File generato da Cortex, non modificarlo.
[[ -n "${_cortex_si_loaded-}" ]] && return 0
typeset -g _cortex_si_loaded=1
typeset -g _cortex_si_running=0
_cortex_si_precmd() {
  local ret=$?
  if (( _cortex_si_running )); then
    builtin printf '\e]133;D;%s\a' "$ret"
    _cortex_si_running=0
  fi
  builtin printf '\e]133;A\a'
  if [[ -o promptpercent && "$PS1" != *$'\e]133;B\a'* ]]; then
    PS1="${PS1}%{"$'\e]133;B\a'"%}"
  fi
  return $ret
}
_cortex_si_preexec() {
  _cortex_si_running=1
  builtin printf '\e]133;C\a'
}
_cortex_si_install() {
  add-zsh-hook -d precmd _cortex_si_install
  add-zsh-hook precmd _cortex_si_precmd
  add-zsh-hook preexec _cortex_si_preexec
  builtin printf '\e]133;A\a'
}
autoload -Uz add-zsh-hook 2>/dev/null && add-zsh-hook precmd _cortex_si_install
"#;

pub const BASH: &str = r#"# Cortex: integrazione della shell (OSC 133) per bash. File generato da Cortex, non modificarlo.
# Come una shell di login: /etc/profile, poi il primo dei file di profilo dell'utente.
if [ -r /etc/profile ]; then . /etc/profile; fi
for _cortex_f in "$HOME/.bash_profile" "$HOME/.bash_login" "$HOME/.profile"; do
  if [ -r "$_cortex_f" ]; then . "$_cortex_f"; break; fi
done
unset _cortex_f
if [ -z "${_cortex_si_loaded-}" ] && [ -z "$(trap -p DEBUG)" ]; then
  _cortex_si_loaded=1
  _cortex_si_running=0
  _cortex_si_ready=0
  _cortex_si_prompt() {
    local ret=$?
    _cortex_si_ready=0
    if [ "$_cortex_si_running" = 1 ]; then
      printf '\033]133;D;%s\007' "$ret"
      _cortex_si_running=0
    fi
    printf '\033]133;A\007'
    return $ret
  }
  _cortex_si_armed() { _cortex_si_ready=1; }
  _cortex_si_debug() {
    [ "$_cortex_si_ready" = 1 ] || return 0
    case "$BASH_COMMAND" in _cortex_si_*) return 0 ;; esac
    _cortex_si_ready=0
    _cortex_si_running=1
    printf '\033]133;C\007'
  }
  PROMPT_COMMAND="_cortex_si_prompt${PROMPT_COMMAND:+;$PROMPT_COMMAND};_cortex_si_armed"
  trap '_cortex_si_debug' DEBUG
fi
"#;

pub const FISH: &str = r#"# Cortex: segni OSC 133 per fish. File generato da Cortex, non modificarlo.
if not set -q _cortex_si_loaded
    set -g _cortex_si_loaded 1
    function __cortex_si_prompt --on-event fish_prompt
        printf '\e]133;A\a'
    end
    function __cortex_si_preexec --on-event fish_preexec
        printf '\e]133;C\a'
    end
    function __cortex_si_postexec --on-event fish_postexec
        printf '\e]133;D;%s\a' $status
    end
end
"#;

/// Le shell che hanno l'integrazione.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Zsh,
    Bash,
    Fish,
}

pub fn kind_of(shell: &str) -> Option<Kind> {
    match shell.rsplit('/').next().unwrap_or(shell) {
        "zsh" => Some(Kind::Zsh),
        "bash" => Some(Kind::Bash),
        "fish" => Some(Kind::Fish),
        _ => None,
    }
}

pub fn dir(data: &Path) -> PathBuf {
    data.join(DIR)
}

fn write_if_changed(path: &Path, text: &str) -> std::io::Result<()> {
    if std::fs::read_to_string(path).is_ok_and(|t| t == text) {
        return Ok(());
    }
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// Scrive (se mancano o sono cambiati) gli script della shell e dice dove stanno.
pub fn ensure(data: &Path, kind: Kind) -> std::io::Result<PathBuf> {
    let d = dir(data);
    Ok(match kind {
        Kind::Zsh => {
            let z = d.join("zsh");
            write_if_changed(&z.join(".zshenv"), ZSHENV)?;
            write_if_changed(&z.join("cortex.zsh"), ZSH)?;
            z
        }
        Kind::Bash => {
            let p = d.join("bash").join("cortex.bash");
            write_if_changed(&p, BASH)?;
            p
        }
        Kind::Fish => {
            let p = d.join("fish").join("cortex.fish");
            write_if_changed(&p, FISH)?;
            p
        }
    })
}

/// Aggiunge l'integrazione al comando di una Shell (`<shell> -l`). Se gli script non si scrivono
/// o la shell non è fra quelle note, il comando resta quello di sempre.
pub fn apply(cmd: &mut TerminalCommand, data: &Path) -> bool {
    let Some(kind) = kind_of(&cmd.executable) else {
        return false;
    };
    let path = match ensure(data, kind) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("cortex: integrazione della shell non scritta: {e}");
            return false;
        }
    };
    let p = path.to_string_lossy().into_owned();
    match kind {
        Kind::Zsh => {
            let env = &mut cmd.environment;
            match env.get("ZDOTDIR").cloned() {
                Some(z) if !z.is_empty() => {
                    env.insert(USER_ZDOTDIR.into(), z);
                }
                _ => {
                    env.remove(USER_ZDOTDIR);
                }
            }
            env.insert("ZDOTDIR".into(), p.clone());
            env.insert(
                ZSH_SCRIPT_VAR.into(),
                path.join("cortex.zsh").to_string_lossy().into_owned(),
            );
        }
        Kind::Bash => {
            cmd.arguments = vec!["--init-file".into(), p, "-i".into()];
        }
        Kind::Fish => {
            cmd.arguments = vec![
                "-l".into(),
                "--init-command".into(),
                format!("source {}", quote_for_fish(&p)),
            ];
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn shell(exe: &str, env: &[(&str, &str)]) -> TerminalCommand {
        TerminalCommand {
            executable: exe.into(),
            arguments: vec!["-l".into()],
            environment: env
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<BTreeMap<_, _>>(),
            working_directory: "/tmp".into(),
            program: vec![exe.into(), "-l".into()],
        }
    }

    #[test]
    fn zsh_bash_fish_e_le_altre() {
        let d = tempfile::Builder::new()
            .prefix("cortex-si-")
            .tempdir_in("/tmp")
            .unwrap();
        let mut z = shell("/bin/zsh", &[("ZDOTDIR", "/tmp/mia zdot")]);
        assert!(apply(&mut z, d.path()));
        assert_eq!(z.arguments, ["-l"]);
        assert_eq!(z.environment["CORTEX_USER_ZDOTDIR"], "/tmp/mia zdot");
        assert!(z.environment["ZDOTDIR"].ends_with("shell-integration/zsh"));
        assert!(d.path().join("shell-integration/zsh/.zshenv").is_file());
        let mut z2 = shell("/bin/zsh", &[]);
        apply(&mut z2, d.path());
        assert!(!z2.environment.contains_key("CORTEX_USER_ZDOTDIR"));

        let mut b = shell("/bin/bash", &[]);
        assert!(apply(&mut b, d.path()));
        assert_eq!(b.arguments[0], "--init-file");
        assert!(b.arguments[1].ends_with("shell-integration/bash/cortex.bash"));
        let mut f = shell("/opt/homebrew/bin/fish", &[]);
        assert!(apply(&mut f, d.path()));
        assert_eq!(f.arguments[1], "--init-command");
        assert!(f.arguments[2].starts_with("source "));

        let mut s = shell("/bin/sh", &[]);
        assert!(!apply(&mut s, d.path()));
        assert_eq!(s, shell("/bin/sh", &[]));
    }
}
