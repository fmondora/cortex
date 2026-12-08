#!/bin/zsh
# T23a smoke: pinned notes in Knowledge, two starts with the same data folder. /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t23a, fake HOME in /tmp, an area folder in /tmp with three notes.
# No agents, no `claude` (CORTEX_CLAUDE_BIN points nowhere), no Keychain.
# First: three notes pinned through the three menus, one moved up with ⌥↑, then (outside Cortex)
# `kpi-acqua.md` renamed — it is never opened — and `report.md` deleted: the group follows the rename and
# drops the deleted note with its line; `tauri-areas.json` holds the list. Between the starts `c.md` is
# deleted. Second: the group is back with the renamed note, `c.md` dropped at startup with its line.
# Every run: the notes' bytes unchanged (pins are app state), `projects.json` byte-identical.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=6C1D2E3F-4A5B-4C6D-8E9F-0A1B2C3D4E5F
D=/tmp/cortex-tauri-t23a
H=/tmp/cortex-tauri-t23a-home
P=/tmp/cortex-tauri-t23a-area
ERR=/tmp/cortex-tauri-t23a.stderr
rm -rf $D $H $P && mkdir -p $D $H $P
/usr/bin/python3 -I - "$P" <<'PY'
import os, sys
root = sys.argv[1]
notes = {
    "kpi-acqua.md": "# KPI acqua\n\nWater use per site, CORTEX-MARK-PIN.\n",
    "report.md": "# Report\n\nThe quarterly report.\n",
    "c.md": "# Gamma\n\nA third note.\n",
}
for name, text in notes.items():
    with open(os.path.join(root, name), "w") as f:
        f.write(text)
PY
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-08T09:15:00Z",
      "id" : "$PID",
      "name" : "water",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON
projects_sum=$(shasum $D/projects.json | cut -d' ' -f1)
kpi_sum=$(shasum $P/kpi-acqua.md | cut -d' ' -f1)
c_sum=$(shasum $P/c.md | cut -d' ' -f1)

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
launch() {
  env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR \
    HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
    CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=/nonexistent/claude \
    CORTEX_SECRET_BACKEND=memory CORTEX_SMOKE=pinned-notes $BIN 2>>$ERR
}
pinned_on_disk() {
  /usr/bin/python3 -I -c 'import json,sys; print(",".join(json.load(open(sys.argv[1])).get("pinned",{}).get(sys.argv[2],[])))' $D/tauri-areas.json $PID 2>/dev/null
}
: > $ERR

# --- First start ---
t0=$(ms)
out=$(launch)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "pins 1: $line"
echo "pins 1: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","phase":1,"pinnedViaMenus":3,"reordered":true,"followed":true,'*'"droppedLine":true,"shown":["kpi-water.md","c.md"],"onDisk":["kpi-water.md","c.md"]}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }
[[ $(pinned_on_disk) == "kpi-water.md,c.md" ]] || { echo "  FAILED: tauri-areas.json pinned = '$(pinned_on_disk)'"; fail=1 }
grep -q '"version" : 1' $D/tauri-areas.json 2>/dev/null || { echo "  FAILED: tauri-areas.json without version 1"; fail=1 }
[[ -e $P/kpi-water.md && ! -e $P/kpi-acqua.md && ! -e $P/report.md ]] || { echo "  FAILED: the disk changes did not happen"; fail=1 }
[[ $(shasum $P/kpi-water.md | cut -d' ' -f1) == $kpi_sum ]] || { echo "  FAILED: the pinned note's bytes changed"; fail=1 }
[[ $(shasum $P/c.md | cut -d' ' -f1) == $c_sum ]] || { echo "  FAILED: c.md's bytes changed"; fail=1 }
[[ $(shasum $D/projects.json | cut -d' ' -f1) == $projects_sum ]] || { echo "  FAILED: projects.json changed"; fail=1 }
extra=$(ls -A $P | grep -vxE 'kpi-water.md|c.md')
[[ -z $extra ]] || { echo "  FAILED: new files in the area: $extra"; fail=1 }
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left after the first start"; fail=1 }

# --- While Cortex is closed: a pinned note goes away ---
rm -f $P/c.md

# --- Second start ---
t0=$(ms)
out=$(launch)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "pins 2: $line"
echo "pins 2: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","phase":2,"shown":["kpi-water.md"],"startupDropLine":true,"onDisk":["kpi-water.md"]}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }
[[ $(pinned_on_disk) == "kpi-water.md" ]] || { echo "  FAILED: tauri-areas.json pinned = '$(pinned_on_disk)'"; fail=1 }
[[ $(shasum $P/kpi-water.md | cut -d' ' -f1) == $kpi_sum ]] || { echo "  FAILED: the pinned note's bytes changed"; fail=1 }
[[ $(shasum $D/projects.json | cut -d' ' -f1) == $projects_sum ]] || { echo "  FAILED: projects.json changed"; fail=1 }

[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left"; fail=1 }
exit $fail
