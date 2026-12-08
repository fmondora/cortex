#!/bin/zsh
# T14 smoke: the critical review's fixes. /tmp only: CORTEX_DATA_DIR=/tmp/cortex-tauri-t14, fake HOME,
# a git repo in /tmp (no global or system git config), shell /bin/sh. Never the real `claude`.
# 1. Live (hidden window, CORTEX_SMOKE=review): the webview creates a workspace Session, then sends a
#    FORGED workspace (the Session's id with the main folder's path) to set_chat_workspace and
#    open_terminal (R-2): both land in the Session's worktree. The fake Claude terminal holds the
#    worktree, so Discard is refused and the worktree stays (R-4).
# 2. The T14 regression tests (cargo, fake CLI and git in /tmp): R-2…R-8.
# 3. Owner decision of 6 Dec 2026: bot turns keep their read grants (R-1 not changed).
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }
[[ -x $FAKE ]] || { echo "fake Claude missing: $FAKE"; exit 2 }

PID=6A1B2C3D-4E5F-4A6B-8C7D-9E0F1A2B3C4D
D=/tmp/cortex-tauri-t14
H=/tmp/cortex-tauri-t14-home
P=/tmp/cortex-tauri-t14-repo
LOG=/tmp/cortex-tauri-t14.claude.log
ERR=/tmp/cortex-tauri-t14.stderr
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
g() { env GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 HOME=$H /usr/bin/git -C $P "$@" }

# Worktrees of an earlier run live next to the repo: remove them with the repo.
rm -rf $D $H $P $LOG $LOG.settings /tmp/.cortex-worktrees/t14-prova && mkdir -p $D $H $P
print -r -- "# T14 test project" > $P/README.md
g init -q -b main && g add -A && g -c user.name=Test -c user.email=test@example.invalid commit -q -m start || { echo "git init failed"; exit 2 }
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-06T09:00:00Z",
      "id" : "$PID",
      "name" : "t14-prova",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON
print -r -- '{ "shellPath" : "/bin/sh" }' > $D/terminal-settings.json

t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u GIT_DIR -u GIT_WORK_TREE \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE \
  FAKE_CLAUDE_SCENARIO=ok FAKE_CLAUDE_LOG=$LOG CORTEX_SMOKE=review $BIN 2>$ERR)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "review: $line"
echo "review: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: exit code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","chatInWorktree":true,"terminalInWorktree":true,"discardRefused":true,"worktreeKept":true,"heldBy":"terminale"}' ]] || { echo "  FAILED: report not ok"; fail=1 }
(( t1 - t0 < 45000 )) || { echo "  FAILED: over 45 s"; fail=1 }
# From outside: the terminal and the chat saved on disk point at the worktree, never the main folder.
paths=$(/usr/bin/python3 - "$D" "$PID" <<'PY'
import glob, json, os, sys
data, pid = sys.argv[1:]
t = json.load(open(os.path.join(data, "terminals", pid + ".json")))["terminals"]
out = [x["workspace"].get("path", "") for x in t]
for f in glob.glob(os.path.join(data, "conversations", pid, "*.json")):
    if not f.endswith("index.json"):
        out.append(json.load(open(f))["conversation"].get("workspace", {}).get("path", "") or "MISSING")
print(" ".join(out))
PY
)
echo "review: saved workspaces $paths"
for p in ${=paths}; do
  [[ $p == */.cortex-worktrees/t14-prova/* ]] || { echo "  FAILED: $p is not the worktree"; fail=1 }
done
[[ -n $paths ]] || { echo "  FAILED: no saved workspace"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }

# `cargo test` also rebuilds target/debug/cortex-tauri: with `tauri/custom-protocol`, as
# `npm run tauri build -- --debug` does (and smoke-t8 does), so the binary keeps drawing on its own.
# Without it the binary looks for the Vite dev server and every later smoke times out.
tests=$(cd src-tauri && cargo test --quiet --features tauri/custom-protocol --test sessions_git --test t10a_chat_terminale --test bots t14_ 2>&1)
passed=$(print -r -- "$tests" | grep -o '[0-9]* passed' | awk '{s+=$1} END {print s+0}')
echo "review: T14 regression tests passed: $passed"
print -r -- "$tests" | grep -q 'FAILED\|error' && { echo "  FAILED:"; print -r -- "$tests" | tail -20; fail=1 }
(( passed >= 9 )) || { echo "  FAILED: 9 T14 tests expected"; fail=1 }

# R-1 is an owner decision: bot turns keep `Read Glob Grep` granted as before. Since T22a the Claude
# argv is built in bots/engine.rs (moved verbatim from runner.rs, `SERVER_NAME` imported from mcp).
grep -q 'format!("{} mcp__{}", BOT_TOOLS.join(" "), SERVER_NAME)' src-tauri/src/bots/engine.rs \
  && grep -q 'pub const BOT_TOOLS: \[&str; 3\] = \["Read", "Glob", "Grep"\];' src-tauri/src/bots/engine.rs \
  || { echo "  FAILED: the bot read grants changed (R-1 must stay as it was)"; fail=1 }

(( fail == 0 )) && echo 't14: ok' || echo 't14: FAILED'
exit $fail
