#!/bin/zsh
# Smoke di T1: la chat dal vivo, con il Claude FINTO. Solo /tmp: CORTEX_DATA_DIR=/tmp/cortex-tauri-t1.
# Il frontend crea una chat nel progetto fixture, invia «ciao», aspetta la fine del turno; Rust
# rilegge la chat dal disco e stampa l'esito. Mai il `claude` vero.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "manca $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }
[[ -x $FAKE ]] || { echo "manca il Claude finto: $FAKE"; exit 2 }

D=/tmp/cortex-tauri-t1
LOG=/tmp/cortex-tauri-t1.claude.log
rm -rf $D $LOG && mkdir -p $D/progetti/alfa
print -r -- "# alfa" > $D/progetti/alfa/README.md
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-11-02T09:15:00Z",
      "id" : "3F2504E0-4F89-11D3-9A0C-0305E82C3301",
      "name" : "alfa",
      "rootPath" : "${D//\//\\/}\/progetti\/alfa"
    }
  ],
  "version" : 1
}
JSON

fail=0
t0=$(perl -MTime::HiRes=time -e 'printf "%.0f", time*1000')
out=$(env -u CORTEX_WRITE_REAL_DATA CORTEX_DATA_DIR=$D CORTEX_CLAUDE_BIN=$FAKE FAKE_CLAUDE_SCENARIO=tools FAKE_CLAUDE_LOG=$LOG CORTEX_SMOKE=chat $BIN 2>/tmp/cortex-tauri-t1.stderr)
code=$?
t1=$(perl -MTime::HiRes=time -e 'printf "%.0f", time*1000')
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "chat: $line"
echo "chat: uscita $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FALLITO: codice $code (stderr in /tmp/cortex-tauri-t1.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok","chatFile":true,"messages":2,"tools":2,"resumeNext":true}' ]] || { echo "  FALLITO: riga inattesa"; fail=1 }
(( t1 - t0 < 30000 )) || { echo "  FALLITO: oltre 30 s"; fail=1 }

# Il CLI finto è stato chiamato una volta, nella cartella del progetto, con --session-id e in Lettura.
calls=$(grep -c -- '--fine--' $LOG 2>/dev/null || echo 0)
[[ $calls == 1 ]] || { echo "  FALLITO: $calls chiamate al Claude finto"; fail=1 }
grep -qx -- '--session-id' $LOG || { echo "  FALLITO: manca --session-id"; fail=1 }
grep -qx -- 'default' $LOG || { echo "  FALLITO: modalità diversa da Lettura"; fail=1 }
cwd=$(sed -n '/^--cwd--$/{n;p;}' $LOG)
[[ $cwd == ${${:-$D/progetti/alfa}:A} ]] || { echo "  FALLITO: cartella $cwd"; fail=1 }
echo "chat: Claude finto chiamato $calls volta in $cwd con --session-id, modalità Lettura"

# File scritti: la chat e l'indice, nel formato Swift, solo dentro $D.
chats=( $D/conversations/3F2504E0-4F89-11D3-9A0C-0305E82C3301/*.json(N) )
echo "chat: file in $D/conversations: ${#chats}"
(( ${#chats} == 2 )) || { echo "  FALLITO: attesi chat + index.json"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FALLITO: .instance.lock non rimosso"; fail=1 }
exit $fail
