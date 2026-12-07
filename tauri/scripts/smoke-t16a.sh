#!/bin/zsh
# T16a smoke: tabs in the Notes pane, two starts with the same data folder. /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t16a, fake HOME in /tmp, a project folder in /tmp with three notes
# (one of them 2 MB). No agents, no `claude` (CORTEX_CLAUDE_BIN points nowhere).
# First: three notes in three tabs, one pinned, one dragged, unsaved text kept across a switch, the
# switch back to the 2 MB tab under 100 ms; the notes are flushed, the state written, Cortex exits.
# Second: the same tabs come back (order, pinned, active).
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=5B7C2E91-3D4F-4A6B-8C9D-0E1F2A3B4C5D
D=/tmp/cortex-tauri-t16a
H=/tmp/cortex-tauri-t16a-home
P=/tmp/cortex-tauri-t16a-project
ERR=/tmp/cortex-tauri-t16a.stderr
rm -rf $D $H $P && mkdir -p $D $H $P
print -r -- $'# One\n\nThe first note.' > $P/one.md
print -r -- $'# Two\n\nThe second note.' > $P/two.md
/usr/bin/python3 - "$P/big.md" <<'PY'
import sys
para = "A test paragraph with *italics*, **bold**, `code` and a [link](x.md).\n\n"
out = ["# Big note CORTEX-MARK-TABS-2M\n\n"]
n, i = len(out[0]), 0
while n < 2 * 1024 * 1024 - 4096:
    s = (f"## Section {i}\n\n" if i % 20 == 0 else "") + para
    out.append(s); n += len(s); i += 1
open(sys.argv[1], "w").write("".join(out))
PY
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-07T09:15:00Z",
      "id" : "$PID",
      "name" : "tabs",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON
sum_before=$(shasum $P/two.md $P/big.md)

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
launch() {
  env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR \
    HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
    CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=/nonexistent/claude \
    CORTEX_SMOKE=tabs $BIN 2>>$ERR
}
: > $ERR

# --- First start ---
t0=$(ms)
out=$(launch)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "tabs 1: $line"
echo "tabs 1: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","phase":1,"tabs":3,"pinned":1,"unsavedKept":true,'* ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }
# Rust fails the phase if switching back to the 2 MB tab took 100 ms or more (switch2mMs).
[[ -f $D/tauri-state.json ]] || { echo "  FAILED: tauri-state.json not written"; fail=1 }
grep -q '"tabs" *: *{' $D/tauri-state.json 2>/dev/null || { echo "  FAILED: tabs not saved"; fail=1 }
grep -q '"file" *: *"big.md"' $D/tauri-state.json 2>/dev/null || { echo "  FAILED: file is not the active tab"; fail=1 }
grep -q 'typed-before-switching-' $P/one.md || { echo "  FAILED: the typed text did not reach one.md"; fail=1 }
[[ $(shasum $P/two.md $P/big.md) == $sum_before ]] || { echo "  FAILED: an untouched note changed"; fail=1 }
extra=$(ls -A $P | grep -vxE 'one.md|two.md|big.md')
[[ -z $extra ]] || { echo "  FAILED: new files in the project: $extra"; fail=1 }
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left after the first start"; fail=1 }

# --- Second start ---
t0=$(ms)
out=$(launch)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "tabs 2: $line"
echo "tabs 2: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","phase":2,"tabsRestored":3,"order":true,"active":true}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left"; fail=1 }
exit $fail
