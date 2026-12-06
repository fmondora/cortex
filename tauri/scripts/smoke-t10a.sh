#!/bin/zsh
# T10a smoke: chat and terminal on the same Claude session, with the FAKE Claude. /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t10a, fake HOME in /tmp, shell /bin/sh, agents' PATH fixed.
# The frontend creates a chat, sends «ciao», Continue in terminal (the fake in interactive mode),
# writes a line in the PTY, Back to chat, second turn; Rust reads back the chat and the fake's log and
# prints the outcome. Never the real `claude`.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }
[[ -x $FAKE ]] || { echo "fake Claude missing: $FAKE"; exit 2 }

PID=3F2504E0-4F89-11D3-9A0C-0305E82C3301
D=/tmp/cortex-tauri-t10a
H=/tmp/cortex-tauri-t10a-home
LOG=/tmp/cortex-tauri-t10a.claude.log
ERR=/tmp/cortex-tauri-t10a.stderr
rm -rf $D $H $LOG $LOG.settings && mkdir -p $D/progetti/alfa $H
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
t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE \
  FAKE_CLAUDE_SCENARIO=ok FAKE_CLAUDE_LOG=$LOG CORTEX_SMOKE=chat-terminal $BIN 2>$ERR)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "chat-terminal: $line"
echo "chat-terminal: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","resumeInTerminal":true,"resumeInChat":true,"spans":1,"turnsCaptured":1,"leftoverProcesses":0}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 45000 )) || { echo "  FAILED: over 45 s"; fail=1 }

# Three calls to the fake: chat turn, interactive terminal (with --settings), second turn.
calls=$(grep -c -- '--fine--' $LOG 2>/dev/null || echo 0)
echo "chat-terminal: fake Claude called $calls times"
[[ $calls == 3 ]] || { echo "  FAILED: 3 calls expected"; fail=1 }
grep -qx -- '--settings' $LOG || { echo "  FAILED: the terminal has no --settings"; fail=1 }
# Hooks and turns only in Cortex's data folder, and cleaned up when the segment closes.
left_hooks=( $D/hooks/*.json(N) $D/terminal-turns/*.jsonl(N) )
echo "chat-terminal: hook and turn files left: ${#left_hooks}"
(( ${#left_hooks} == 0 )) || { echo "  FAILED: hook files not cleaned up"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
[[ -e $H/.claude ]] && { echo "  FAILED: someone wrote in \$HOME/.claude"; fail=1 }
left=$(pgrep -f "$FAKE" | wc -l | tr -d ' ')
echo "chat-terminal: fake's processes left: $left"
[[ $left == 0 ]] || { echo "  FAILED: $left fake's processes left"; fail=1 }
exit $fail
