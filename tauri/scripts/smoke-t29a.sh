#!/bin/zsh
# T29a smoke: a Claude terminal follows its live session (I30), with the FAKE Claude. /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t29a, fake HOME in /tmp, shell /bin/sh, agents' PATH fixed, a short
# idle limit in the fixture settings (5 «minutes», 400 ms each in this mode only: 2 s).
# Rust drives it (`resume_smoke.rs`): a Claude terminal, a line, `/clear` (the fake fires SessionStart
# `clear` with a new id), a line, paused by the idle policy, reopened → `--resume <new>`. Then a chat:
# a turn, Continue in terminal, a line, `/clear`, a line, Back to chat, a turn → `--resume <new>`.
# Final line: {"smoke":"ok","terminalResume":"new","chatResume":"new","fallbackToContinue":0}.
# Never the real `claude`.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }
[[ -x $FAKE ]] || { echo "fake Claude missing: $FAKE"; exit 2 }

PID=3F2504E0-4F89-11D3-9A0C-0305E82C3301
D=/tmp/cortex-tauri-t29a
H=/tmp/cortex-tauri-t29a-home
LOG=/tmp/cortex-tauri-t29a.claude.log
ERR=/tmp/cortex-tauri-t29a.stderr
rm -rf $D $H $LOG $LOG.settings $LOG.lock && mkdir -p $D/areas/alfa $H
print -r -- "# alfa" > $D/areas/alfa/README.md
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-11-02T09:15:00Z",
      "id" : "$PID",
      "name" : "alfa",
      "rootPath" : "${D//\//\\/}\/areas\/alfa"
    }
  ],
  "version" : 1
}
JSON
print -r -- '{ "shellPath" : "/bin/sh", "agentIdleMinutes" : 5 }' > $D/terminal-settings.json

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE \
  FAKE_CLAUDE_SCENARIO=ok FAKE_CLAUDE_LOG=$LOG FAKE_CLAUDE_SESSION_START=1 \
  CORTEX_SMOKE=terminal-resume-latest $BIN 2>$ERR)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "terminal-resume-latest: $line"
grep '^terminal-resume-latest:' $ERR
echo "terminal-resume-latest: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","terminalResume":"new","chatResume":"new","fallbackToContinue":0}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 45000 )) || { echo "  FAILED: over 45 s"; fail=1 }

# The fake's launches: terminal (new session), its reopen (--resume), chat turn, the chat's terminal
# (--resume), the second chat turn (--resume). Never --continue.
calls=$(cat $LOG 2>/dev/null | grep -c -- '--fine--')
resumes=$(cat $LOG 2>/dev/null | grep -cx -- '--resume')
continues=$(cat $LOG 2>/dev/null | grep -cx -- '--continue')
echo "terminal-resume-latest: fake Claude launched $calls times, --resume $resumes times, --continue $continues times"
[[ $calls == 5 ]] || { echo "  FAILED: 5 launches expected"; fail=1 }
[[ $resumes == 3 ]] || { echo "  FAILED: 3 --resume expected"; fail=1 }
[[ $continues == 0 ]] || { echo "  FAILED: a launch used --continue"; fail=1 }
# The --settings file declares SessionStart (five hooks).
grep -q '"SessionStart"' $LOG.settings 2>/dev/null || { echo "  FAILED: no SessionStart hook in --settings"; fail=1 }
# The terminal record on disk: the new id, the old one in the history.
grep -q '"claudeSessionHistory"' $D/terminals/$PID.json 2>/dev/null || { echo "  FAILED: no claudeSessionHistory on disk"; fail=1 }
left_hooks=( $D/hooks/*.json(N) $D/terminal-turns/*.jsonl(N) )
echo "terminal-resume-latest: hook and turn files left: ${#left_hooks}"
(( ${#left_hooks} == 0 )) || { echo "  FAILED: hook files not cleaned up"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
[[ -e $H/.claude ]] && { echo "  FAILED: someone wrote in \$HOME/.claude"; fail=1 }
left=$(pgrep -f "$FAKE" | wc -l | tr -d ' ')
echo "terminal-resume-latest: fake's processes left: $left"
[[ $left == 0 ]] || { echo "  FAILED: $left fake's processes left"; fail=1 }
exit $fail
