#!/bin/zsh
# T17 smoke: no visible «Project» on any screen (the user-facing name is «Area»), hidden window. Only
# /tmp: CORTEX_DATA_DIR=/tmp/cortex-tauri-t17, fake HOME /tmp/cortex-tauri-t17-home, one area in
# /tmp/cortex-tauri-t17-sample and one whose folder is gone. The data dir is written as before T17:
# a bot with `enabledProjects`, `project-settings.json` and a `tauri-state.json` on a project.
# 1. CORTEX_SMOKE=areas walks the T13a screens looking for «Project» (`src/ui/areaWords.ts`).
#    Expected line: {"smoke":"ok","projectStrings":0,"screens":19}
# 2. CORTEX_SMOKE=areas-plant does the same with a «Project bar» planted: it must fail (bite test).
#    T18d: the plant also has a tab named «Files» (the section is «Knowledge»): it must be caught too.
# 3. The pre-T17 files load without migration: bot.json and project-settings.json are byte for byte
#    the same, tauri-state.json still has its `projects` and a `project` location.
# Never the real `claude`: CORTEX_CLAUDE_BIN points to the fake one, and nothing here sends a turn.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

H=/tmp/cortex-tauri-t17-home
D=${CORTEX_DATA_DIR:-/tmp/cortex-tauri-t17}
[[ $D == /tmp/* ]] || { echo "CORTEX_DATA_DIR must be in /tmp"; exit 2 }
P=/tmp/cortex-tauri-t17-sample
G=/tmp/cortex-tauri-t17-gone
T=/tmp/cortex-tauri-t17-trash
LOG=/tmp/cortex-tauri-t17-argv.log
PID=C1700000-0000-4000-8000-000000000001
BID=B1700000-0000-4000-8000-000000000001
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }

rm -rf $H $D $P $G $T $LOG $LOG.lock && mkdir -p $H $D/bots/reviewer $T $P/notes
print -r -- '# Sample area (T17)' > $P/CLAUDE.md
print -- '# Ideas\n\nOne line.' > $P/notes/ideas.md

cat > $D/projects.json <<JSON
{
  "projects" : [
    { "dateAdded" : "2026-12-07T09:15:00Z", "id" : "$PID", "name" : "sample", "rootPath" : "${P//\//\\/}" },
    { "dateAdded" : "2026-12-07T09:16:00Z", "id" : "C1700000-0000-4000-8000-000000000002", "name" : "gone", "rootPath" : "${G//\//\\/}" }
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
  "name" : "Reviewer",
  "permissionMode" : "ask",
  "symbol" : "eye",
  "version" : 1
}
JSON
print -r -- '# Reviewer' > $D/bots/reviewer/SOUL.md
print -r -- '' > $D/bots/reviewer/MEMORY.md
cat > $D/project-settings.json <<JSON
{
  "projects" : {
    "$PID" : { "maxConcurrentBots" : 3 }
  },
  "version" : 1
}
JSON
cat > $D/tauri-state.json <<JSON
{
  "bots" : {},
  "location" : { "id" : "$PID", "kind" : "project" },
  "projects" : { "$PID" : { "pane" : "chat" } },
  "version" : 1,
  "window" : null
}
JSON
bot_sum=$(shasum $D/bots/reviewer/bot.json | cut -d' ' -f1)
set_sum=$(shasum $D/project-settings.json | cut -d' ' -f1)

run() { # $1 = smoke mode; prints the report line, sets $code and $elapsed
  local t0=$(ms)
  out=$(env -u CORTEX_WRITE_REAL_DATA -u CORTEX_CLAUDE_PLUGINS_DIR \
    HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
    GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
    CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE CORTEX_TRASH_DIR=$T \
    FAKE_CLAUDE_SCENARIO=ok FAKE_CLAUDE_LOG=$LOG \
    CORTEX_SMOKE=$1 $BIN 2>/tmp/cortex-tauri-t17.$1.stderr)
  code=$?
  elapsed=$(( $(ms) - t0 ))
  line=$(print -r -- "$out" | grep '^{"smoke"')
}

run areas
echo "t17: $line"
echo "t17: exit $code in $elapsed ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in /tmp/cortex-tauri-t17.areas.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok","projectStrings":0,"screens":'* ]] || { echo "  FAILED: report not ok"; fail=1 }
(( elapsed < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

# The pre-T17 data loaded and is untouched (zero migration).
[[ $(shasum $D/bots/reviewer/bot.json | cut -d' ' -f1) == $bot_sum ]] || { echo "  FAILED: bot.json was rewritten"; fail=1 }
[[ $(shasum $D/project-settings.json | cut -d' ' -f1) == $set_sum ]] || { echo "  FAILED: project-settings.json was rewritten"; fail=1 }
grep -q '"enabledProjects"' $D/bots/reviewer/bot.json || { echo "  FAILED: enabledProjects gone"; fail=1 }
grep -q "\"$PID\"" $D/tauri-state.json && grep -q '"projects"' $D/tauri-state.json && grep -qE '"kind" *: *"project"' $D/tauri-state.json \
  || { echo "  FAILED: tauri-state.json lost its projects or its project location"; cat $D/tauri-state.json; fail=1 }
[[ -n $(print -l $D/*.corrupt-*(N) $D/bots/reviewer/*.corrupt-*(N)) ]] && { echo "  FAILED: a file was set aside as unreadable"; fail=1 }

# Bite test: a planted «Project bar» must make the same walk fail.
run areas-plant
if [[ $code != 0 && $line == '{"smoke":"error","projectStrings":'* && $line == *'Project bar'* && $line == *'section «Files»'* && $line != *'"projectStrings":0,'* ]]; then
  echo "t17: planted «Project» and «Files» caught (exit $code, ${line[1,60]}…)"
else
  echo "t17: planted «Project» or «Files» NOT caught (exit $code): $line"; fail=1
fi
(( elapsed < 60000 )) || { echo "  FAILED: bite run over 60 s"; fail=1 }

[[ -e $LOG ]] && { echo "  FAILED: the fake Claude was started"; fail=1 }
[[ -e $G ]] && { echo "  FAILED: the missing folder was created"; fail=1 }
[[ -n $(ls -A $T) ]] && { echo "  FAILED: Trash touched"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
exit $fail
