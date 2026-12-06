#!/bin/zsh
# Smoke di T10a: chat e terminale sulla stessa sessione di Claude, con il Claude FINTO. Solo /tmp:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t10a, HOME finto in /tmp, shell /bin/sh, PATH degli agenti fisso.
# Il frontend crea una chat, invia «ciao», Continua nel terminale (il finto in modalità interattiva),
# scrive una riga nel PTY, Torna alla chat, secondo turno; Rust rilegge chat e log del finto e stampa
# l'esito. Mai il `claude` vero.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "manca $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }
[[ -x $FAKE ]] || { echo "manca il Claude finto: $FAKE"; exit 2 }

PID=3F2504E0-4F89-11D3-9A0C-0305E82C3301
D=/tmp/cortex-tauri-t10a
H=/tmp/cortex-tauri-t10a-home
LOG=/tmp/cortex-tauri-t10a.claude.log
ERR=/tmp/cortex-tauri-t10a.stderr
rm -rf $D $H $LOG $LOG.settings && mkdir -p $D/progetti/alfa $H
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
t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE \
  FAKE_CLAUDE_SCENARIO=ok FAKE_CLAUDE_LOG=$LOG CORTEX_SMOKE=chat-terminal $BIN 2>$ERR)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "chat-terminal: $line"
echo "chat-terminal: uscita $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FALLITO: codice $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","resumeInTerminal":true,"resumeInChat":true,"spans":1,"turnsCaptured":1,"leftoverProcesses":0}' ]] || { echo "  FALLITO: riga inattesa"; fail=1 }
(( t1 - t0 < 45000 )) || { echo "  FALLITO: oltre 45 s"; fail=1 }

# Tre chiamate al finto: turno in chat, terminale interattivo (con --settings), secondo turno.
calls=$(grep -c -- '--fine--' $LOG 2>/dev/null || echo 0)
echo "chat-terminal: Claude finto chiamato $calls volte"
[[ $calls == 3 ]] || { echo "  FALLITO: attese 3 chiamate"; fail=1 }
grep -qx -- '--settings' $LOG || { echo "  FALLITO: il terminale non ha --settings"; fail=1 }
# Hook e turni solo nella cartella dati di Cortex, e ripuliti alla chiusura del tratto.
left_hooks=( $D/hooks/*.json(N) $D/terminal-turns/*.jsonl(N) )
echo "chat-terminal: file di hook e turni rimasti: ${#left_hooks}"
(( ${#left_hooks} == 0 )) || { echo "  FALLITO: file degli hook non ripuliti"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FALLITO: .instance.lock non rimosso"; fail=1 }
[[ -e $H/.claude ]] && { echo "  FALLITO: qualcuno ha scritto in \$HOME/.claude"; fail=1 }
left=$(pgrep -f "$FAKE" | wc -l | tr -d ' ')
echo "chat-terminal: processi del finto rimasti: $left"
[[ $left == 0 ]] || { echo "  FALLITO: $left processi del finto rimasti"; fail=1 }
exit $fail
