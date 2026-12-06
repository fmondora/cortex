#!/bin/zsh
# Smoke di T10b: il terminale prende il tema e segna le righe tue. Solo /tmp:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t10b, HOME finto in /tmp con un suo .zshrc, shell /bin/zsh.
# Il frontend apre la shell in un'istanza xterm vera con i colori del tema, scrive `echo a` e
# `false`, conta i segni OSC 133; Rust controlla che nessun file sotto HOME sia stato creato o
# cambiato mentre la shell gira. Niente agenti, niente `claude`.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "manca $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=3F2504E0-4F89-11D3-9A0C-0305E82C3301
D=/tmp/cortex-tauri-t10b
H=/tmp/cortex-tauri-t10b-home
ERR=/tmp/cortex-tauri-t10b.stderr
rm -rf $D $H && mkdir -p $D/progetti/alfa $H
print -r -- "# alfa" > $D/progetti/alfa/README.md
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-11-02T09:15:00Z",
      "id" : "$PID",
      "name" : "alfa",
      "rootPath" : "${D//\//\\/}\/progetti\/alfa"
    }
  ],
  "version" : 1
}
JSON
print -r -- '{ "shellPath" : "/bin/zsh" }' > $D/terminal-settings.json
# Il .zshrc «dell'utente» finto. HISTFILE spento: all'uscita zsh scriverebbe la sua storia in HOME
# (lo fa /etc/zshrc di macOS, non Cortex), e il controllo dopo l'uscita la conterebbe.
print -r -- $'export CORTEX_PROVA_ZSHRC=1\nunset HISTFILE' > $H/.zshrc
before=$(cd $H && ls -lAT)

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR \
  HOME=$H SHELL=/bin/zsh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=/nonesiste/claude \
  CORTEX_SMOKE=terminal-theme $BIN 2>$ERR)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "terminal-theme: $line"
echo "terminal-theme: uscita $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FALLITO: codice $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","ansi16":true,"marks":2,"errorMarks":1,"homeUntouched":true}' ]] || { echo "  FALLITO: riga inattesa"; fail=1 }
(( t1 - t0 < 30000 )) || { echo "  FALLITO: oltre 30 s"; fail=1 }

# Gli script dell'integrazione stanno nella cartella dati; HOME è come prima anche dopo l'uscita.
[[ -f $D/shell-integration/zsh/.zshenv && -f $D/shell-integration/zsh/cortex.zsh ]] || { echo "  FALLITO: script dell'integrazione mancanti"; fail=1 }
after=$(cd $H && ls -lAT)
[[ $before == $after ]] && echo "terminal-theme: HOME finto identico dopo l'uscita" || { echo "  FALLITO: HOME cambiato"; diff <(print -r -- $before) <(print -r -- $after); fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FALLITO: .instance.lock non rimosso"; fail=1 }
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FALLITO: $left processi rimasti"; fail=1 }
exit $fail
