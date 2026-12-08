#!/bin/zsh
# T21c smoke (I15 B1, B2, B7, B8): shell usability, hidden window, debug build. /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t21c, fake HOME /tmp/cortex-tauri-t21c-home, one area generated here
# with python3 in /tmp/cortex-tauri-t21c-area (a long area name, deep notes with long titles), one bot
# enabled on it. The fake Claude (never the real one; nothing here sends a turn), the test secret backend
# (no Keychain).
# CORTEX_SMOKE=shell-usability walks the three states:
#   1. the pane's Chat · Terminal · Knowledge · Agents is the only switcher; sidebar 2 follows each pane;
#      at most one tree;
#   2. sidebar 2 at 240 px: no text cut without a tooltip on any pane; dragged to 360 px (saved as
#      sidebar2Width), double-click back to 300 (the key removed from tauri-settings.json);
#   3. a 360 px split pane: no overlapping header controls (bounding boxes), the file name whole, the
#      mode switch as one menu;
#   and ⌘, from a focused text field: one Settings dialog, also when pressed twice.
# Outside: the area untouched, the fake Claude never ran, nothing left running.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=C21C0000-0000-4000-8000-000000000001
BID=B21C0000-0000-4000-8000-000000000001
D=/tmp/cortex-tauri-t21c
H=/tmp/cortex-tauri-t21c-home
A=/tmp/cortex-tauri-t21c-area
GEN=/tmp/cortex-tauri-t21c-gen.py
FAKE=/tmp/cortex-tauri-t21c-fake-claude
FAKE_LOG=/tmp/cortex-tauri-t21c-fake-claude.log
ERR=/tmp/cortex-tauri-t21c.stderr
rm -rf $D $H $A $GEN $FAKE $FAKE_LOG && mkdir -p $D/bots/reviewer $H $A

cat > $GEN <<'PY'
import pathlib, sys
root = pathlib.Path(sys.argv[1])
notes = {
    "notes/projects/2027/q1/roadmap-2027.md": "Roadmap for the whole of 2027 with every milestone and its owner",
    "notes/team/weekly-review.md": "Weekly review of the team with the decisions taken this week",
    "notes/a-note-with-an-unusually-long-file-name-that-does-not-fit-anywhere.md": "A note whose title is long enough to be cut in a narrow sidebar column",
}
for i in range(12):
    notes[f"notes/archive/2026/meeting-{i:02d}.md"] = f"Meeting {i:02d} about the budget, the hiring plan and the release calendar"
for rel, title in notes.items():
    p = root / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(f"---\ntitle: {title}\ntags: [plan]\n---\n# {title}\n\nSome text for the note.\n")
(root / "CLAUDE.md").write_text("# Instructions for the agents of this area\n")
PY
/usr/bin/python3 -I $GEN $A || { echo "fixture generation failed"; exit 2 }
print -r -- '#!/bin/sh
echo "started $*" >> '"$FAKE_LOG"'
exit 1' > $FAKE && chmod +x $FAKE

cat > $D/projects.json <<JSON
{
  "projects" : [
    { "dateAdded" : "2026-12-08T09:00:00Z", "id" : "$PID", "name" : "An area with a rather long name for the column", "rootPath" : "${A//\//\\/}" }
  ],
  "version" : 1
}
JSON
cat > $D/bots/reviewer/bot.json <<JSON
{
  "agent" : { "model" : null, "provider" : "claude" },
  "createdAt" : "2026-12-01T09:00:00Z",
  "enabledProjects" : [ "$PID" ],
  "id" : "$BID",
  "name" : "Reviewer of everything written in this area",
  "permissionMode" : "ask",
  "symbol" : "eye",
  "version" : 1
}
JSON
print -r -- '# Reviewer' > $D/bots/reviewer/SOUL.md
print -r -- '' > $D/bots/reviewer/MEMORY.md

sum_area() { (cd /tmp && find ${A:t} -type f -print0 | xargs -0 stat -f '%N %z %m' | sort | shasum) }
before=$(sum_area)

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
: > $ERR
t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE \
  FAKE_CLAUDE_SCENARIO=none FAKE_CLAUDE_LOG=$FAKE_LOG CORTEX_SECRET_BACKEND=memory \
  CORTEX_SMOKE=shell-usability $BIN 2>>$ERR)
code=$?
elapsed=$(( $(ms) - t0 ))
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "shell-usability: $line"
echo "shell-usability: exit $code in $elapsed ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok",'* ]] || { echo "  FAILED: not ok"; fail=1 }
[[ $line == *'"switchers":1,'* ]] || { echo "  FAILED: not one switcher"; fail=1 }
[[ $line == *'"clippedWithoutTooltip":0,'* ]] || { echo "  FAILED: text cut without a tooltip"; fail=1 }
[[ $line == *'"headerOverlaps":0,'* ]] || { echo "  FAILED: overlapping header controls"; fail=1 }
[[ $line == *'"settingsDialogs":1'* ]] || { echo "  FAILED: ⌘, did not open one Settings"; fail=1 }
(( elapsed < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
grep -q sidebar2Width $D/tauri-settings.json 2>/dev/null && { echo "  FAILED: sidebar2Width left in tauri-settings.json"; fail=1 }

[[ $(sum_area) == $before ]] || { echo "  FAILED: a file in the area changed"; fail=1 }
[[ -s $FAKE_LOG ]] && { echo "  FAILED: the fake Claude was started: $(cat $FAKE_LOG)"; fail=1 }
left=$(pgrep -f "$D(/| |$)" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left"; fail=1 }
(( fail == 0 )) && echo 't21c: ok' || echo 't21c: FAILED'
exit $fail
