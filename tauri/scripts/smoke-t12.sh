#!/bin/zsh
# T12 smoke: a bot-started Session is a proposal. Hidden window, /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t12, fake HOME and Trash in /tmp, a git repo in /tmp (no global
# or system git config). From the UI: create the bot «Reviewer» from the «Tester» template in
# «Accept edits», enable it on the project, «Run now». The fake Claude (scenario bot_mcp) talks to
# the `cortex_*` server through the app's relay and asks cortex_start_session twice (same prompt).
# Nothing starts: one botProposal Attention appears; the UI approves it via IPC; Rust checks one
# Session, one worktree, and that «Running» says it was started by the bot, by name.
# Never the real `claude`: CORTEX_CLAUDE_BIN points to the fake (the Session agent too).
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=8B2C3D4E-5F6A-4B7C-9D8E-0F1A2B3C4D5E
H=/tmp/cortex-tauri-t12-home
D=${CORTEX_DATA_DIR:-/tmp/cortex-tauri-t12}
[[ $D == /tmp/* ]] || { echo "CORTEX_DATA_DIR must be under /tmp"; exit 2 }
P=/tmp/cortex-tauri-t12-repo
T=/tmp/cortex-tauri-t12-trash
LOG=/tmp/cortex-tauri-t12-argv.log
IN=/tmp/cortex-tauri-t12-mcp-in.jsonl
OUT=/tmp/cortex-tauri-t12-mcp-out.jsonl
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
g() { env GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 HOME=$H /usr/bin/git -C $P "$@" }

# Worktrees of an earlier run live next to the repo: remove them with the repo.
rm -rf $H $D $P $T $LOG $IN $OUT /tmp/.cortex-worktrees/t12-prova && mkdir -p $H $D $P $T
print -r -- "# Test project" > $P/README.md
g init -q -b main && g add -A && g -c user.name=Test -c user.email=test@example.invalid commit -q -m start || { echo "git init failed"; exit 2 }
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-06T09:00:00Z",
      "id" : "$PID",
      "name" : "t12-prova",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON
# The fake bot's requests, after initialize and tools/list: the same Session twice.
cat > $IN <<JSONL
{"jsonrpc":"2.0","id":20,"method":"tools/call","params":{"name":"cortex_start_session","arguments":{"projectID":"$PID","prompt":"fix the tests [scenario:ok]"}}}
{"jsonrpc":"2.0","id":21,"method":"tools/call","params":{"name":"cortex_start_session","arguments":{"projectID":"$PID","prompt":"fix the tests [scenario:ok]"}}}
JSONL

t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u GIT_DIR -u GIT_WORK_TREE \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE CORTEX_TRASH_DIR=$T \
  FAKE_CLAUDE_SCENARIO=bot_mcp FAKE_CLAUDE_LOG=$LOG FAKE_CLAUDE_MCP=$IN FAKE_CLAUDE_MCP_OUT=$OUT \
  CORTEX_SMOKE=bot-session-proposal $BIN 2>/tmp/cortex-tauri-t12.stderr)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "bot-session-proposal: $line"
echo "bot-session-proposal: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: exit code $code (stderr in /tmp/cortex-tauri-t12.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok","proposal":true,"worktreesBefore":0,"approved":true,"worktreesAfter":1,"startedBy":"bot","startedByName":"Reviewer"}' ]] || { echo "  FAILED: report not ok"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

# From outside: the bot got a structured «waiting for approval», the same proposal both times;
# two fake Claude processes (the bot turn, then the Session agent after Approve); one worktree;
# nothing left in .run/; the Trash untouched.
check=$(/usr/bin/python3 - "$D" "$LOG" "$OUT" "$P" "$T" <<'PY'
import json, os, subprocess, sys
data, log, out, repo, trash = sys.argv[1:]
problems = []
resp = {}
for l in (open(out).read().splitlines() if os.path.exists(out) else []):
    try:
        r = json.loads(l); resp[r.get("id")] = r
    except Exception:
        pass
s20 = resp.get(20, {}).get("result", {}).get("structuredContent", {})
s21 = resp.get(21, {}).get("result", {}).get("structuredContent", {})
if s20.get("status") != "pendingApproval" or not s20.get("proposalId"): problems.append(f"first={s20}")
if s21.get("proposalId") != s20.get("proposalId") or s21.get("created") is not False: problems.append(f"second={s21}")
text = open(log).read() if os.path.exists(log) else ""
turns = [b for b in text.split("--fine--\n") if b.strip()]
if len(turns) != 2: problems.append(f"processes={len(turns)}")
env = dict(os.environ, GIT_CONFIG_GLOBAL="/dev/null", GIT_CONFIG_NOSYSTEM="1")
wt = subprocess.run(["/usr/bin/git", "-C", repo, "worktree", "list", "--porcelain"], capture_output=True, text=True, env=env).stdout
n = sum(1 for l in wt.splitlines() if l.startswith("worktree "))
if n != 2: problems.append(f"worktrees={n}")
props = json.load(open(os.path.join(data, "bots", "tester", "proposte.json"))) if os.path.exists(os.path.join(data, "bots", "tester", "proposte.json")) else None
if props is None:
    # The bot folder is named after the bot: find it.
    for d in os.listdir(os.path.join(data, "bots")):
        f = os.path.join(data, "bots", d, "proposte.json")
        if os.path.exists(f): props = json.load(open(f))
items = (props or {}).get("items", [])
if len(items) != 1 or items[0].get("status") != "approved": problems.append(f"proposals={[(i.get('status'), i.get('tool')) for i in items]}")
run = os.path.join(data, ".run")
if os.path.isdir(run) and os.listdir(run): problems.append(f".run={os.listdir(run)}")
if os.listdir(trash): problems.append("Trash touched")
print("ok" if not problems else "no " + " ".join(problems))
PY
)
echo "bot-session-proposal: disk $check"
[[ $check == ok ]] || { echo "  FAILED: outside checks"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
exit $fail
