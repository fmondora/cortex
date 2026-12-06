#!/bin/zsh
# T11 smoke: pick up where you were. /tmp only: CORTEX_DATA_DIR=/tmp/cortex-tauri-t11, fake HOME in
# /tmp, shell /bin/sh. Two starts with the same data folder.
# First: fixture project, a shell left alive, Files tab on README.md, window moved and resized;
# Cortex exits and the shell becomes «paused · restart».
# Second: the window opens in the saved geometry, the project on Files with README.md open,
# no process restarted on its own. No agents, no `claude`.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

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

# --- First start ---
t0=$(ms)
out=$(launch)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "restore 1: $line"
echo "restore 1: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","phase":1,"terminalsLive":1,'* ]] || { echo "  FAILED: unexpected line"; fail=1 }
[[ -f $D/tauri-state.json ]] || { echo "  FAILED: tauri-state.json not written"; fail=1 }
grep -q '"liveTerminals"' $D/tauri-state.json 2>/dev/null || { echo "  FAILED: liveTerminals missing"; fail=1 }
grep -q '"file" *: *"README.md"' $D/tauri-state.json 2>/dev/null || { echo "  FAILED: file not saved"; fail=1 }
[[ -n $(grep -rlE '"stopReason" *: *"restart"' $D 2>/dev/null | grep -v tauri-state.json) ]] || { echo "  FAILED: the terminal is not «paused · restart»"; fail=1 }
[[ -e $D/tauri-settings.json ]] && grep -q lastLocation $D/tauri-settings.json && { echo "  FAILED: lastLocation rewritten"; fail=1 }
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left after the first start"; fail=1 }

# --- Second start ---
t0=$(ms)
out=$(launch)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "restore 2: $line"
echo "restore 2: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","location":"project","pane":"files","file":true,"terminalsLive":0,"terminalsPaused":1,"windowRestored":true}' ]] || { echo "  FAILED: unexpected line"; fail=1 }

[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left"; fail=1 }
exit $fail
