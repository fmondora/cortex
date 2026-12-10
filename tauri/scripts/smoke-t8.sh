#!/bin/zsh
# T8 smoke: switch to the real data and round trip with Swift. /tmp ONLY: the «real folder» is
# that of a fake HOME (/tmp/cortex-tauri-t8-home/Library/Application Support/Cortex), the backups in
# /tmp/cortex-tauri-t8-backup, the «open» Swift app is a fake ps output. Never the real Application
# Support, never the real Swift app, never processes that are not ours.
#   1. dry run: nothing changes, no backup
#   2. Swift app «open» or a live instance on the lock → refusal, nothing written
#   3. --esegui --abilita with a broken file → verified backup but writing off (exit 3)
#   4. the app (debug, fake HOME, without CORTEX_DATA_DIR) stays read-only and touches nothing
#   5. --esegui --abilita --accetta-avvisi → marker; the app starts writable and removes the lock on exit; run again without --accetta-avvisi it says writing stays on
#   6. --esegui --disabilita → the app is read-only again
#   7. --ripristina: dry run, then for real (data identical to the first backup, the previous data set aside);
#      a restore failing halfway turns off the copied marker;
#      an altered backup is refused (exit 4)
#   8. round trip with Swift: Swift writes with its stores, Tauri reads and rewrites (cargo test),
#      Swift reads back with its stores and rewrites every file identical. swiftc, cargo and rustc are
#      required: without one the smoke fails before starting (a skipped step is never a pass).
set -u
cd "${0:A:h}/.."
ROOT=$PWD
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }
for tool in swiftc cargo rustc; do
  command -v $tool >/dev/null || { echo "smoke T8: FAILED: $tool not found on PATH (step 8 needs it; a skipped step is not a pass)"; exit 1 }
done
H=/tmp/cortex-tauri-t8-home
C="$H/Library/Application Support/Cortex"
BK=/tmp/cortex-tauri-t8-backup
PS=/tmp/cortex-tauri-t8-ps.txt
export PASSAGGIO_SOLO_TMP=1 PASSAGGIO_PS_FILE=$PS
fail=0
ko() { echo "  FAILED: $*"; fail=1 }
fingerprint() { ( cd -- $1 && find . -type f -print0 | sort -z | xargs -0 shasum -a 256 ) }
switch_data() { scripts/passaggio-dati.sh --dati $C --backup-in $BK --bin $BIN "$@" }
app() { env -u CORTEX_DATA_DIR -u CORTEX_WRITE_REAL_DATA HOME=$H CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_SMOKE=1 $BIN 2>/dev/null | grep '^{"smoke"' }
app_ok() { [[ $1 == '{"smoke":"ok"'* ]] || ko "the app did not draw: $1" }
swift_open() { /bin/ps -axo comm= | grep -q 'Cortex\.app/Contents/MacOS/Cortex$' }

# Test data: the folder written by the Swift stores (T8 fixture), plus a log, a broken chat.
rm -rf $H $BK /tmp/cortex-t8-progetti && mkdir -p "$C" $BK /tmp/cortex-t8-progetti/{alfa,beta,gamma}
cp -R src-tauri/tests/fixtures/swift/t8/dati/. "$C"/
PID_ALFA=3F2504E0-4F89-11D3-9A0C-0305E82C3301
echo '{ "version" : 1, "conversation" : ' > "$C/conversations/$PID_ALFA/99999999-0000-0000-0000-000000000000.json"
: > $PS

echo "== 1. dry run"
before=$(fingerprint $C)
out=$(switch_data); code=$?
print -r -- "$out" | sed 's/^/   /'
[[ $code == 0 ]] || ko "exit $code"
[[ $(fingerprint $C) == $before ]] || ko "the dry run changed the data"
[[ -z $(ls $BK) ]] || ko "the dry run created a backup"
[[ $out == *'1 errors'* && $out == *'1 in old format'* ]] || ko "the verification did not see the broken file and the pre-v11 one"

echo "== 2. Swift app «open», live instance on the lock"
print '/Applications/Cortex.app/Contents/MacOS/Cortex' > $PS
out=$(switch_data --esegui --abilita); code=$?
[[ $code == 1 && $out == *"Cortex app (Swift) is open"* ]] || ko "Swift open: exit $code"
: > $PS
sleep 30 & SLEEPER=$!
printf '{\n  "app" : "tauri",\n  "pid" : %d,\n  "startedAt" : "2026-12-06T10:00:00Z"\n}' $SLEEPER > "$C/.instance.lock"
out=$(switch_data --esegui --abilita); code=$?
[[ $code == 1 && $out == *"holds"* ]] || ko "live instance: exit $code"
kill $SLEEPER; wait $SLEEPER 2>/dev/null
rm -f "$C/.instance.lock"
[[ $(fingerprint $C) == $before && -z $(ls $BK) ]] && echo "   refused twice, nothing written" || ko "something was written"

echo "== 3. --esegui --abilita with a broken file"
out=$(switch_data --esegui --abilita); code=$?
print -r -- "$out" | sed 's/^/   /'
[[ $code == 3 ]] || ko "exit $code (expected 3)"
[[ -e "$C/tauri-scrittura.json" ]] && ko "marker written despite the errors"
FIRST=$(ls -d $BK/Cortex-* | grep -v '\.' | head -1)
[[ -d $FIRST && -f $FIRST.sha256 && -f $FIRST.verifica.json ]] || ko "backup, fingerprint or report missing"
[[ $(fingerprint $FIRST) == $before ]] && echo "   backup identical to the data: $FIRST" || ko "backup different from the data"

echo "== 4. the app without a marker: read only, nothing touched"
line=$(app)
echo "   $line"
app_ok $line
[[ $line == *'"isolated":false,"writable":false,"readonlyReason":"realDataProtected"'* ]] || ko "unexpected line"
[[ $(fingerprint $C) == $before ]] || ko "the protected app changed the data"

echo "== 5. --esegui --abilita --accetta-avvisi → the app writes"
sleep 1  # backup with a new name (to the second)
out=$(switch_data --esegui --abilita --accetta-avvisi); code=$?
print -r -- "$out" | sed 's/^/   /'
[[ $code == 0 ]] || ko "exit $code"
grep -q '"enabled" : true' "$C/tauri-scrittura.json" 2>/dev/null || ko "marker not on"
line=$(app)
echo "   $line"
app_ok $line
if swift_open; then
  echo "   (the real Swift app is open on this Mac: the app rightly stays read-only)"
  [[ $line == *'"readonlyReason":"swiftAppRunning"'* ]] || ko "unexpected line"
else
  [[ $line == *'"isolated":false,"writable":true,'*'"lock":true'* ]] || ko "unexpected line: not writing"
fi
[[ -e "$C/.instance.lock" ]] && ko ".instance.lock not removed"
echo "   --esegui --abilita again, with writing already on and a broken file"
# The writable app has already set aside the earlier broken chat: another one is needed.
echo '{ "version" : 1, "conversation" : ' > "$C/conversations/$PID_ALFA/88888888-0000-0000-0000-000000000000.json"
ls "$C/conversations/$PID_ALFA" | grep -q '^99999999-0000-0000-0000-000000000000\.corrotto-' && echo "   (the earlier broken chat was set aside by the app, with a backup next to it)"
sleep 1
out=$(switch_data --esegui --abilita); code=$?
[[ $code == 3 && $out == *"ALREADY on"* ]] && echo "   exit 3, and it says writing stays on" || ko "re-enable with errors: exit $code, without saying it stays on"
grep -q '"enabled" : true' "$C/tauri-scrittura.json" || ko "the marker that was on changed"
ON_BK=$(ls -d $BK/Cortex-* | grep -v '\.' | tail -1)
grep -q '"enabled" : true' $ON_BK/tauri-scrittura.json 2>/dev/null || ko "the backup with the marker on is missing"

echo "== 6. --esegui --disabilita"
out=$(switch_data --esegui --disabilita); code=$?
[[ $code == 0 ]] || ko "exit $code"
grep -q '"enabled" : false' "$C/tauri-scrittura.json" || ko "marker not off"
line=$(app)
echo "   $line"
app_ok $line
[[ $line == *'"writable":false,"readonlyReason":"realDataProtected"'* ]] || ko "unexpected line"

echo "== 7. --ripristina"
echo "note by hand" > "$C/logs/dopo.log"
now=$(fingerprint $C)
out=$(switch_data --ripristina $FIRST); code=$?
[[ $code == 0 && $(fingerprint $C) == $now ]] || ko "the restore dry run changed something ($code)"
out=$(switch_data --esegui --ripristina $FIRST); code=$?
print -r -- "$out" | sed 's/^/   /'
[[ $code == 0 ]] || ko "exit $code"
[[ $(fingerprint $C) == $before ]] || ko "restored data different from the backup"
[[ -e "$C/tauri-scrittura.json" ]] && ko "the marker stayed after the restore"
aside=( "$C".prima-del-ripristino-*(N) )
[[ ${#aside} == 1 && -f $aside[1]/logs/dopo.log ]] && echo "   the previous data is in $aside[1]" || ko "previous data not set aside"
cp -R $FIRST /tmp/cortex-tauri-t8-backup/Cortex-alterato && cp $FIRST.sha256 /tmp/cortex-tauri-t8-backup/Cortex-alterato.sha256
echo x >> /tmp/cortex-tauri-t8-backup/Cortex-alterato/projects.json
out=$(switch_data --esegui --ripristina /tmp/cortex-tauri-t8-backup/Cortex-alterato); code=$?
[[ $code == 4 && $(fingerprint $C) == $before ]] && echo "   altered backup refused (exit 4)" || ko "altered backup: exit $code"
# Restore failing halfway from a backup with the marker on: a fake `ditto` (only in /tmp)
# copies and then exits with an error. The copied marker must stay off.
FD=/tmp/cortex-tauri-t8-ditto; mkdir -p $FD
printf '#!/bin/sh\n/usr/bin/ditto "$@"\nexit 1\n' > $FD/ditto; chmod +x $FD/ditto
sleep 1
out=$(PATH=$FD:$PATH switch_data --esegui --ripristina $ON_BK); code=$?
print -r -- "$out" | grep -E 'NO:|marker' | sed 's/^/   /'
[[ $code == 1 ]] || ko "restore halfway: exit $code (expected 1)"
grep -q '"enabled" : false' "$C/tauri-scrittura.json" 2>/dev/null && echo "   restore halfway: copied marker off" || ko "restore halfway: marker still on"
line=$(app)
app_ok $line
[[ $line == *'"writable":false,"readonlyReason":"realDataProtected"'* ]] || ko "after a restore halfway the app is not read-only: $line"

echo "== 8. round trip with Swift"
{
  S=/tmp/cortex-t8-swift; T=/tmp/cortex-tauri-t8-ritorno; CS=$ROOT/../Cortex
  # No result of an earlier run may stand in for this one.
  rm -rf $T
  mkdir -p $S
  src=src-tauri/tests/fixtures/swift/genera-t8.swift
  if [[ ! -x $S/genera-t8 || $src -nt $S/genera-t8 ]]; then
    cp $src $S/main.swift
    ( cd $S && swiftc -o genera-t8 $CS/Models/Conversation.swift $CS/Models/ChatPermissions.swift $CS/Models/Project.swift \
        $CS/Models/WorktreeSession.swift $CS/Models/AgentProvider.swift $CS/Models/TerminalSession.swift \
        $CS/Services/TerminalCommandBuilder.swift $CS/Services/ClaudeStreamParser.swift $CS/Services/AgentProcess.swift \
        $CS/Services/ProcessGroup.swift $CS/Services/DateText.swift $CS/Services/CortexData.swift \
        $CS/Stores/ProjectStore.swift $CS/Stores/ConversationArchive.swift $CS/Stores/ChatPermissionDefaults.swift main.swift ) \
      || ko "Swift build"
  fi
  $S/genera-t8 scrivi $S/dati $S/riassunto.json | sed 's/^/   swift /'
  diff -r $S/dati src-tauri/tests/fixtures/swift/t8/dati >/dev/null && diff -q $S/riassunto.json src-tauri/tests/fixtures/swift/t8/riassunto.json >/dev/null \
    && echo "   the repo's fixtures are those Swift writes today" || ko "Swift fixtures not up to date"
  # `cargo test` also rebuilds target/debug/cortex-tauri: with `tauri/custom-protocol`, as
  # `npm run tauri build -- --debug` does, so the binary stays the one that draws on its own (without
  # it, it looks for the Vite server and the following smokes time out).
  tout=$( cd src-tauri && CORTEX_T8_SWIFT_DIR=$S CORTEX_T8_TAURI_DIR=$T cargo test -q --features tauri/custom-protocol --test t8_andata_ritorno 2>&1 ); tcode=$?
  print -r -- "$tout" | grep -E 'test result|panicked' | sed 's/^/   tauri /'
  [[ $tcode == 0 && $tout == *'test result: ok. '[1-9]* ]] || ko "cargo test t8_andata_ritorno: exit $tcode, no passing test result"
  [[ -f $T/riassunto-tauri.json ]] || ko "Tauri did not write"
  $S/genera-t8 leggi $T/dati $T/riassunto-swift.json | sed 's/^/   swift /' || ko "Swift does not read Tauri's files back (or does not rewrite them identical)"
  diff $T/riassunto-tauri.json $T/riassunto-swift.json && echo "   Swift reads exactly what Tauri wrote" || ko "different summaries"
  ls -d /tmp/cortex-t8-progetti >/dev/null

  echo "== 9. T10a keys read by Swift"
  # Swift's data with the new keys (chatID, stopReason, terminalSpans, via, agentIdleMinutes,
  # maxLiveAgents): Swift decodes them all, with the same summary; when rewriting it loses them (expected).
  N=/tmp/cortex-t10a-swift; rm -rf $N && mkdir -p $N && cp -R $S/dati $N/dati
  python3 - $N/dati <<'PY'
import json, sys
d = sys.argv[1]; P = '3F2504E0-4F89-11D3-9A0C-0305E82C3301'
def edit(path, f):
    v = json.load(open(path)); f(v); json.dump(v, open(path, 'w'), indent=2, sort_keys=True)
def term(v):
    for r in v['terminals']: r['chatID'] = '22222222-3333-4444-5555-666666666666'; r['stopReason'] = 'idle'
def conv(v):
    v['conversation']['terminalSpans'] = [{'terminalID': 'AAAAAAAA-0000-4000-8000-000000000001',
        'startedAt': '2026-12-03T09:00:00Z', 'endedAt': '2026-12-03T09:30:00Z'}]
    for m in v['conversation']['messages']: m['via'] = 'terminal'
edit(f'{d}/terminals/{P}.json', term)
edit(f'{d}/conversations/{P}/22222222-3333-4444-5555-666666666666.json', conv)
edit(f'{d}/terminal-settings.json', lambda v: v.update(agentIdleMinutes=30, maxLiveAgents=6))
PY
  out=$($S/genera-t8 leggi $N/dati $N/riassunto.json 2>&1); print -r -- "$out" | tail -1 | sed 's/^/   swift /'
  bad=$(print -r -- "$out" | grep -v 'non si riscrive identico' | grep -v 'pre-v11' | grep -E 'PROBLEMA|errore')
  [[ -z $bad ]] || ko "Swift does not decode the T10a keys: $bad"
  diff -q $N/riassunto.json $S/riassunto.json >/dev/null && echo "   Swift reads the files with the T10a keys (and loses them when rewriting, as expected)" \
    || ko "with the T10a keys Swift reads something else"
}

[[ $fail == 0 ]] && echo "smoke T8: ok" || echo "smoke T8: FAILED"
exit $fail
