#!/bin/zsh
# T0 smoke: isolated (CORTEX_DATA_DIR in /tmp) and protected (fake HOME in /tmp).
# Touches only /tmp/cortex-tauri-t0 and /tmp/cortex-tauri-t0-home. Never the real Application Support.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

projects_json() { # $1 = projects folder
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

# ---------- 1. Isolated ----------
D=/tmp/cortex-tauri-t0
rm -rf $D && mkdir -p $D/progetti/alfa $D/progetti/beta   # gamma is missing on purpose
projects_json $D/progetti > $D/projects.json
t0=$(perl -MTime::HiRes=time -e 'printf "%.0f", time*1000')
out=$(env -u CORTEX_WRITE_REAL_DATA CORTEX_DATA_DIR=$D CORTEX_SMOKE=1 $BIN 2>/tmp/cortex-tauri-t0.stderr)
code=$?
t1=$(perl -MTime::HiRes=time -e 'printf "%.0f", time*1000')
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "isolated: $line"
echo "isolated: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code"; fail=1 }
[[ $line == '{"smoke":"ok","isolated":true,"writable":true,"projects":3,"missing":1,"theme":"system","rendered":true,"lock":true}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 } || echo "isolated: .instance.lock created (lock:true) and removed"

# ---------- 2. Protected (fake HOME) ----------
H=/tmp/cortex-tauri-t0-home
C="$H/Library/Application Support/Cortex"
rm -rf $H && mkdir -p "$C" $H/progetti/alfa $H/progetti/beta
projects_json $H/progetti > "$C/projects.json"
before=$(cd "$C" && find . -exec stat -f '%N %Fm %z' {} + | sort; find . -type f -exec md5 -r {} + | sort)
out=$(env -u CORTEX_DATA_DIR -u CORTEX_WRITE_REAL_DATA HOME=$H CORTEX_SMOKE=1 $BIN 2>/tmp/cortex-tauri-t0-home.stderr)
code=$?
after=$(cd "$C" && find . -exec stat -f '%N %Fm %z' {} + | sort; find . -type f -exec md5 -r {} + | sort)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "protected: $line"
echo "protected: exit $code"
[[ $code == 0 ]] || { echo "  FAILED: code $code"; fail=1 }
[[ $line == *'"writable":false,"readonlyReason":"realDataProtected"'* ]] || { echo "  FAILED: unexpected reason"; fail=1 }
if [[ "$before" == "$after" ]]; then
  echo "protected: no file changed or created in $C ($(print -r -- "$after" | wc -l | tr -d ' ') entries, same mtimes and contents)"
else
  echo "  FAILED: the folder changed"; diff <(print -r -- "$before") <(print -r -- "$after"); fail=1
fi

exit $fail
