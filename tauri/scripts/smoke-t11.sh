#!/bin/zsh
# Smoke di T11: riparti da dove eri. Solo /tmp: CORTEX_DATA_DIR=/tmp/cortex-tauri-t11, HOME finto in
# /tmp, shell /bin/sh. Due avvii con la stessa cartella dati.
# Primo: progetto fixture, una shell lasciata viva, tab File su README.md, finestra spostata e
# ridimensionata; Cortex esce e la shell diventa «in pausa · riavvio».
# Secondo: la finestra si apre nella geometria salvata, il progetto su File con README.md aperto,
# nessun processo ripartito da solo. Niente agenti, niente `claude`.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "manca $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=3F2504E0-4F89-11D3-9A0C-0305E82C3301
D=/tmp/cortex-tauri-t11
H=/tmp/cortex-tauri-t11-home
ERR=/tmp/cortex-tauri-t11.stderr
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
print -r -- '{ "shellPath" : "/bin/sh" }' > $D/terminal-settings.json

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
launch() {
  env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR \
    HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
    CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=/nonesiste/claude \
    CORTEX_SMOKE=restore $BIN 2>>$ERR
}
: > $ERR

# --- Primo avvio ---
t0=$(ms)
out=$(launch)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "restore 1: $line"
echo "restore 1: uscita $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FALLITO: codice $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","phase":1,"terminalsLive":1,'* ]] || { echo "  FALLITO: riga inattesa"; fail=1 }
[[ -f $D/tauri-state.json ]] || { echo "  FALLITO: tauri-state.json non scritto"; fail=1 }
grep -q '"liveTerminals"' $D/tauri-state.json 2>/dev/null || { echo "  FALLITO: liveTerminals assente"; fail=1 }
grep -q '"file" *: *"README.md"' $D/tauri-state.json 2>/dev/null || { echo "  FALLITO: file non salvato"; fail=1 }
[[ -n $(grep -rlE '"stopReason" *: *"restart"' $D 2>/dev/null | grep -v tauri-state.json) ]] || { echo "  FALLITO: il terminale non è «in pausa · riavvio»"; fail=1 }
[[ -e $D/tauri-settings.json ]] && grep -q lastLocation $D/tauri-settings.json && { echo "  FALLITO: lastLocation riscritto"; fail=1 }
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FALLITO: $left processi rimasti dopo il primo avvio"; fail=1 }

# --- Secondo avvio ---
t0=$(ms)
out=$(launch)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "restore 2: $line"
echo "restore 2: uscita $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FALLITO: codice $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","location":"project","pane":"files","file":true,"terminalsLive":0,"terminalsPaused":1,"windowRestored":true}' ]] || { echo "  FALLITO: riga inattesa"; fail=1 }

[[ -e $D/.instance.lock ]] && { echo "  FALLITO: .instance.lock non rimosso"; fail=1 }
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FALLITO: $left processi rimasti"; fail=1 }
exit $fail
