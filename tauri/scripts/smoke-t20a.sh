#!/bin/zsh
# T20a smoke: the headless seed/import command (`cortex-tauri --seed <manifest.json> [--dry-run]`).
# Fake HOME and data folder in /tmp only: /tmp/cortex-tauri-t20a{,-home,-fixture}. Never the real
# Application Support, never the Keychain, no agent is started.
#  1. seed: one area and one bot created (exit 0); the app (CORTEX_SMOKE=1) lists the area in bar 1;
#     `--verifica-dati` decodes every file and counts the bot;
#  2. seed again: everything «exists», no file changed (exit 0);
#  3. a conflicting manifest: the bot is reported (exit 2) and left byte-identical;
#  4. --dry-run with a new area and bot: the report says «created», nothing written (exit 0);
#  5. the fake HOME's real data folder (no write access) and a held instance lock: refused (exit 1).
# Last line: {"smoke":"ok","created":2,"secondRun":"exists","conflict":true,"dryRunWrites":0}
set -u
cd "${0:A:h}/.."
BIN=$PWD/src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }
start=$(perl -MTime::HiRes=time -e 'printf "%.0f", time*1000')

D=/tmp/cortex-tauri-t20a
H=/tmp/cortex-tauri-t20a-home
F=/tmp/cortex-tauri-t20a-fixture
rm -rf $D $H $F
mkdir -p $D $H $F/repo $F/other-repo $F/dev
fail=0

print -r -- '# Dev

I build {name}.

## Rules from the chat

*None yet.*' > $F/dev/SOUL.md
cat > $F/seed.json <<'JSON'
{
  "areas": [ { "name": "Cortex repo", "folder": "repo" } ],
  "bots": [ {
    "name": "Dev", "platform": "claude", "mode": "acceptEdits", "enabledAreas": ["Cortex repo"],
    "role": "Builds Cortex.", "color": "teal", "symbol": "flask", "soulFile": "dev/SOUL.md",
    "memory": "# Memory of Dev\n\n- Seeded.\n",
    "schedules": [ { "cron": "0 8 * * 1-5", "prompt": "Look at the ready Sessions." } ]
  } ]
}
JSON

seed() { # $@ = extra args; env: fake HOME, isolated data folder
  env -u CORTEX_WRITE_REAL_DATA -u CORTEX_SMOKE HOME=$H CORTEX_DATA_DIR=$D CORTEX_TRASH_DIR=$H/.Trash \
    $BIN "$@" 2>>/tmp/cortex-tauri-t20a.stderr
}
snap() { # $1 = folder: every entry (the folder itself included) with mtime, size and content hash
  [[ -d $1 ]] || { echo "absent"; return }
  (cd $1 && find . -exec stat -f '%N %Fm %z' {} + | sort; find . -type f -exec md5 -r {} + | sort)
}
content() { # $1 = folder: the same for what is inside it. A real run takes and removes the instance
  # lock (like the app), which touches only the folder's own mtime.
  (cd $1 && find . -mindepth 1 -exec stat -f '%N %Fm %z' {} + | sort; find . -type f -exec md5 -r {} + | sort)
}
field() { # $1 = JSON line, $2 = python expression on `r` (always a literal of this script, never data)
  /usr/bin/python3 -I -c 'import json,sys; r=json.loads(sys.argv[1]); print(eval(sys.argv[2]))' "$1" "$2"
}
: > /tmp/cortex-tauri-t20a.stderr

# ---------- 1. Seed ----------
out=$(seed --seed $F/seed.json); code=$?
echo "seed: exit $code: $out"
[[ $code == 0 ]] || { echo "  FAILED: exit $code"; fail=1 }
created=$(field "$out" 'sum(1 for x in r["areas"]+r["bots"] if x["status"]=="created")' 2>/dev/null || echo 0)
[[ $created == 2 ]] || { echo "  FAILED: created $created"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: lock left behind"; fail=1 }
# The UI lists the area (bar 1, the T0 smoke report), the app's decoders read every file.
ui=$(env -u CORTEX_WRITE_REAL_DATA HOME=$H CORTEX_DATA_DIR=$D CORTEX_SMOKE=1 $BIN 2>>/tmp/cortex-tauri-t20a.stderr | grep '^{"smoke"')
echo "app: $ui"
[[ $ui == *'"smoke":"ok"'*'"projects":1,"missing":0'* ]] || { echo "  FAILED: the app does not list the area"; fail=1 }
ver=$(env -u CORTEX_DATA_DIR HOME=$H $BIN --verifica-dati $D 2>>/tmp/cortex-tauri-t20a.stderr)
counts=$(field "$ver" '"%s %d %d" % (r["ok"], r["counts"]["projects"], r["counts"]["bots"])' 2>/dev/null)
echo "verify: $counts"
[[ $counts == "True 1 1" ]] || { echo "  FAILED: verify $counts"; fail=1 }

# ---------- 2. Seed again ----------
before=$(content $D)
out=$(seed --import $F/seed.json); code=$?
echo "second: exit $code: $out"
second=$(field "$out" '"exists" if all(x["status"]=="exists" for x in r["areas"]+r["bots"]) else "changed"' 2>/dev/null || echo error)
[[ $code == 0 && $second == exists ]] || { echo "  FAILED: second run $second, exit $code"; fail=1 }
[[ "$before" == "$(content $D)" ]] || { echo "  FAILED: the second run changed files"; fail=1; second=changed }

# ---------- 3. Conflict ----------
sed -e 's/"acceptEdits"/"fullAccess"/' $F/seed.json > $F/conflict.json
before=$(snap $D/bots)
out=$(seed --seed $F/conflict.json); code=$?
echo "conflict: exit $code: $out"
conflict=false
c=$(field "$out" '",".join(r["bots"][0]["conflicts"]) if r["bots"][0]["status"]=="conflict" else "-"' 2>/dev/null)
[[ $code == 2 && $c == mode ]] && conflict=true || { echo "  FAILED: conflict '$c', exit $code"; fail=1 }
[[ "$before" == "$(snap $D/bots)" ]] || { echo "  FAILED: the conflicting bot changed"; fail=1; conflict=false }

# ---------- 4. Dry run ----------
cat > $F/dry.json <<'JSON'
{ "areas": [ { "name": "Other", "folder": "other-repo" } ],
  "bots": [ { "name": "Reviewer", "platform": "claude", "mode": "ask", "enabledAreas": ["Other", "Cortex repo"] } ] }
JSON
before=$(snap $D)
out=$(seed --seed $F/dry.json --dry-run); code=$?
echo "dry-run: exit $code: $out"
dry=$(field "$out" '"%s %d" % (r["dryRun"], sum(1 for x in r["areas"]+r["bots"] if x["status"]=="created"))' 2>/dev/null)
[[ $code == 0 && $dry == "True 2" ]] || { echo "  FAILED: dry run '$dry', exit $code"; fail=1 }
after=$(snap $D)
writes=$(diff <(print -r -- "$before") <(print -r -- "$after") | grep -c '^[<>]')
[[ $writes == 0 ]] || { echo "  FAILED: the dry run changed $writes entries"; diff <(print -r -- "$before") <(print -r -- "$after"); fail=1 }

# ---------- 5. Refusals ----------
C="$H/Library/Application Support/Cortex"
mkdir -p "$C"
print -r -- '{"projects" : [], "version" : 1}' > "$C/projects.json"
before=$(snap "$C")
out=$(env -u CORTEX_WRITE_REAL_DATA -u CORTEX_DATA_DIR -u CORTEX_SMOKE HOME=$H $BIN --seed $F/seed.json 2>>/tmp/cortex-tauri-t20a.stderr); code=$?
echo "real data, read-only: exit $code: $out"
[[ $code == 1 && $out == *'is read-only'*'Nothing was written.'* ]] || { echo "  FAILED: not refused"; fail=1 }
[[ "$before" == "$(snap "$C")" ]] || { echo "  FAILED: the real folder changed"; fail=1 }
# A held lock: an app instance on the seeded folder (idle smoke: it stays open with the lock).
env -u CORTEX_WRITE_REAL_DATA HOME=$H CORTEX_DATA_DIR=$D CORTEX_SMOKE=idle $BIN >/tmp/cortex-tauri-t20a.app.out 2>>/tmp/cortex-tauri-t20a.stderr &
app=$!
trap 'kill $app 2>/dev/null' EXIT INT TERM
for i in {1..100}; do grep -q '^{"smoke"' /tmp/cortex-tauri-t20a.app.out 2>/dev/null && break; sleep 0.1; done
before=$(snap $D/bots)
out=$(seed --seed $F/dry.json); code=$?
echo "held lock: exit $code: $out"
[[ $code == 1 && $out == *'Another Cortex instance'* ]] || { echo "  FAILED: not refused"; fail=1 }
[[ "$before" == "$(snap $D/bots)" ]] || { echo "  FAILED: files changed under the lock"; fail=1 }
kill $app 2>/dev/null; wait $app 2>/dev/null

end=$(perl -MTime::HiRes=time -e 'printf "%.0f", time*1000')
echo "time: $(( end - start )) ms"
(( end - start < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }
if [[ $fail == 0 ]]; then
  echo "{\"smoke\":\"ok\",\"created\":$created,\"secondRun\":\"$second\",\"conflict\":$conflict,\"dryRunWrites\":$writes}"
else
  echo "{\"smoke\":\"failed\",\"created\":$created,\"secondRun\":\"$second\",\"conflict\":$conflict,\"dryRunWrites\":${writes:-0}}"
fi
exit $fail
