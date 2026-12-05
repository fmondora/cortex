#!/bin/zsh
# Smoke di T0: isolato (CORTEX_DATA_DIR in /tmp) e protetto (HOME finto in /tmp).
# Tocca solo /tmp/cortex-tauri-t0 e /tmp/cortex-tauri-t0-home. Mai la vera Application Support.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "manca $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

projects_json() { # $1 = cartella dei progetti
  local r=${1//\//\\/}
  cat <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-11-02T09:15:00Z",
      "id" : "3F2504E0-4F89-11D3-9A0C-0305E82C3301",
      "name" : "alfa",
      "rootPath" : "$r\/alfa"
    },
    {
      "dateAdded" : "2026-11-20T17:40:12Z",
      "id" : "9B1DEB4D-3B7D-4BAD-9BDD-2B0D7B3DCB6D",
      "name" : "beta",
      "rootPath" : "$r\/beta",
      "themeID" : "teamsystem"
    },
    {
      "dateAdded" : "2026-12-01T08:00:00Z",
      "id" : "1B4E28BA-2FA1-11D2-883F-0016D3CCA427",
      "name" : "gamma",
      "rootPath" : "$r\/gamma"
    }
  ],
  "version" : 1
}
JSON
}

fail=0

# ---------- 1. Isolato ----------
D=/tmp/cortex-tauri-t0
rm -rf $D && mkdir -p $D/progetti/alfa $D/progetti/beta   # gamma manca apposta
projects_json $D/progetti > $D/projects.json
t0=$(perl -MTime::HiRes=time -e 'printf "%.0f", time*1000')
out=$(env -u CORTEX_WRITE_REAL_DATA CORTEX_DATA_DIR=$D CORTEX_SMOKE=1 $BIN 2>/tmp/cortex-tauri-t0.stderr)
code=$?
t1=$(perl -MTime::HiRes=time -e 'printf "%.0f", time*1000')
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "isolato: $line"
echo "isolato: uscita $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FALLITO: codice $code"; fail=1 }
[[ $line == '{"smoke":"ok","isolated":true,"writable":true,"projects":3,"missing":1,"theme":"system","rendered":true,"lock":true}' ]] || { echo "  FALLITO: riga inattesa"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FALLITO: .instance.lock non rimosso"; fail=1 } || echo "isolato: .instance.lock creato (lock:true) e rimosso"

# ---------- 2. Protetto (HOME finto) ----------
H=/tmp/cortex-tauri-t0-home
C="$H/Library/Application Support/Cortex"
rm -rf $H && mkdir -p "$C" $H/progetti/alfa $H/progetti/beta
projects_json $H/progetti > "$C/projects.json"
before=$(cd "$C" && find . -exec stat -f '%N %Fm %z' {} + | sort; find . -type f -exec md5 -r {} + | sort)
out=$(env -u CORTEX_DATA_DIR -u CORTEX_WRITE_REAL_DATA HOME=$H CORTEX_SMOKE=1 $BIN 2>/tmp/cortex-tauri-t0-home.stderr)
code=$?
after=$(cd "$C" && find . -exec stat -f '%N %Fm %z' {} + | sort; find . -type f -exec md5 -r {} + | sort)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "protetto: $line"
echo "protetto: uscita $code"
[[ $code == 0 ]] || { echo "  FALLITO: codice $code"; fail=1 }
[[ $line == *'"writable":false,"readonlyReason":"realDataProtected"'* ]] || { echo "  FALLITO: motivo inatteso"; fail=1 }
if [[ "$before" == "$after" ]]; then
  echo "protetto: nessun file cambiato o nato in $C ($(print -r -- "$after" | wc -l | tr -d ' ') voci, stessi mtime e contenuti)"
else
  echo "  FALLITO: la cartella è cambiata"; diff <(print -r -- "$before") <(print -r -- "$after"); fail=1
fi

exit $fail
