#!/bin/zsh
# T13a smoke: no Italian on any screen, hidden window. Only /tmp: CORTEX_DATA_DIR=/tmp/cortex-tauri-t13a,
# fake HOME /tmp/cortex-tauri-t13a-home, one project in /tmp/cortex-tauri-t13a-sample and one whose
# folder is gone. The window walks the screens (projects, chat, terminal, files, agents, marketplace,
# new Session, Attention, Running, All bots, New bot, every Settings tab, missing folder, an error from
# Rust) and looks for Italian (`src/ui/italian.ts`). Expected line:
#   {"smoke":"ok","italianStrings":0,"screens":19}
# Never the real `claude`: CORTEX_CLAUDE_BIN points to the fake one, and nothing here sends a turn.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

H=/tmp/cortex-tauri-t13a-home
D=${CORTEX_DATA_DIR:-/tmp/cortex-tauri-t13a}
[[ $D == /tmp/* ]] || { echo "CORTEX_DATA_DIR must be in /tmp"; exit 2 }
P=/tmp/cortex-tauri-t13a-sample
G=/tmp/cortex-tauri-t13a-gone
T=/tmp/cortex-tauri-t13a-trash
LOG=/tmp/cortex-tauri-t13a-argv.log
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }

rm -rf $H $D $P $G $T $LOG $LOG.lock && mkdir -p $H $D $T $P/notes
print -r -- '# Sample project (T13a)' > $P/CLAUDE.md
print -- '# Ideas\n\nOne line.' > $P/notes/ideas.md

cat > $D/projects.json <<JSON
{
  "projects" : [
    { "dateAdded" : "2026-12-06T09:15:00Z", "id" : "C13A0000-0000-4000-8000-000000000001", "name" : "sample", "rootPath" : "${P//\//\\/}" },
    { "dateAdded" : "2026-12-06T09:16:00Z", "id" : "C13A0000-0000-4000-8000-000000000002", "name" : "gone", "rootPath" : "${G//\//\\/}" }
  ],
  "version" : 1
}
JSON

t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CORTEX_CLAUDE_PLUGINS_DIR \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE CORTEX_TRASH_DIR=$T \
  FAKE_CLAUDE_SCENARIO=ok FAKE_CLAUDE_LOG=$LOG \
  CORTEX_SMOKE=english $BIN 2>/tmp/cortex-tauri-t13a.stderr)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "t13a: $line"
echo "t13a: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in /tmp/cortex-tauri-t13a.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok","italianStrings":0,"screens":'* ]] || { echo "  FAILED: report not ok"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }
[[ -e $LOG ]] && { echo "  FAILED: the fake Claude was started"; fail=1 }
[[ -e $G ]] && { echo "  FAILED: the missing folder was created"; fail=1 }
[[ -n $(ls -A $T) ]] && { echo "  FAILED: Trash touched"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
exit $fail
