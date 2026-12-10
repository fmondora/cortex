#!/bin/zsh
# T24a smoke: every Claude Code terminal starts in an explicit permission mode (I25), with the FAKE
# Claude. /tmp only: CORTEX_DATA_DIR=/tmp/cortex-tauri-t24a, fake HOME in /tmp, shell /bin/sh, agents'
# PATH fixed, no `chat` key in agents.json (so Settings › Chat's default is Read).
# The frontend opens a Claude Code terminal with no chat, sends one line (the linked chat is born),
# switches the terminal to Plan (Claude restarts in the same tab) and opens a Shell. Rust rereads the
# fake's log (exactly one `--permission-mode` per launch: `default`, then `plan` with `--resume`), the
# chat from disk (Plan) and the Shell's real argv (`/bin/sh -l`), and prints the outcome.
# Final line: {"smoke":"ok","noChatMode":"default","linkedChatMode":"readOnly","restartMode":"plan","restartMs":N}
# with N ≤ 1000. Never the real `claude`.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }
[[ -x $FAKE ]] || { echo "fake Claude missing: $FAKE"; exit 2 }

PID=3F2504E0-4F89-11D3-9A0C-0305E82C3301
D=/tmp/cortex-tauri-t24a
H=/tmp/cortex-tauri-t24a-home
LOG=/tmp/cortex-tauri-t24a.claude.log
ERR=/tmp/cortex-tauri-t24a.stderr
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
print -r -- '{ "shellPath" : "/bin/sh" }' > $D/terminal-settings.json

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE \
  FAKE_CLAUDE_SCENARIO=ok FAKE_CLAUDE_LOG=$LOG CORTEX_SMOKE=terminal-mode $BIN 2>$ERR)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "terminal-mode: $line"
grep '^terminal-mode:' $ERR
echo "terminal-mode: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
if [[ $line =~ '^\{"smoke":"ok","noChatMode":"default","linkedChatMode":"readOnly","restartMode":"plan","restartMs":([0-9]+)\}$' ]]; then
  (( match[1] <= 1000 )) || { echo "  FAILED: restartMs ${match[1]} over 1000"; fail=1 }
else
  echo "  FAILED: unexpected line"; fail=1
fi
(( t1 - t0 < 45000 )) || { echo "  FAILED: over 45 s"; fail=1 }

# Two interactive launches of the fake, each with exactly one --permission-mode.
calls=$(grep -c -- '--fine--' $LOG 2>/dev/null || echo 0)
modes=$(grep -cx -- '--permission-mode' $LOG 2>/dev/null || echo 0)
echo "terminal-mode: fake Claude launched $calls times, --permission-mode $modes times"
[[ $calls == 2 ]] || { echo "  FAILED: 2 launches expected"; fail=1 }
[[ $modes == 2 ]] || { echo "  FAILED: one --permission-mode per launch expected"; fail=1 }
grep -qix -- 'auto' $LOG && { echo "  FAILED: an argv carries auto"; fail=1 }
grep -qi -- 'bypassPermissions' $LOG && { echo "  FAILED: an argv carries bypassPermissions"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
[[ -e $H/.claude ]] && { echo "  FAILED: someone wrote in \$HOME/.claude"; fail=1 }
left=$(pgrep -f "$FAKE" | wc -l | tr -d ' ')
echo "terminal-mode: fake's processes left: $left"
[[ $left == 0 ]] || { echo "  FAILED: $left fake's processes left"; fail=1 }
exit $fail
