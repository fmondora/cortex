#!/bin/zsh
# T22a smoke (I16): a Codex bot on the FAKE Codex. Hidden window, /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t22a, fake HOME and Trash in /tmp, an area in /tmp, TZ=UTC.
# CORTEX_SMOKE=bot-codex: Rust creates a Codex bot (schedule 0 9 * * *), starts the scheduler on the
# injectable clock of smoke-bot-schedule.sh (CORTEX_FAKE_NOW 08:59:00, 10 s per tick), waits for the
# scheduled turn, then sends one message in the bot's chat. Both turns call `cortex_list_projects`
# on the turn's real `cortex_*` server through the relay. Never the real `codex` (the driver refuses
# a CORTEX_CODEX_BIN that is not the fake) nor the real `claude` (CORTEX_CLAUDE_BIN is the fake, and
# its log must stay empty: a Codex bot never starts Claude).
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-codex
FAKE=${FAKE:A}
FAKE_CLAUDE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE_CLAUDE=${FAKE_CLAUDE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=7C0C7C0C-1A2B-4C3D-8E4F-22A022A022A0
H=/tmp/cortex-tauri-t22a-home
D=${CORTEX_DATA_DIR:-/tmp/cortex-tauri-t22a}
[[ $D == /tmp/* ]] || { echo "CORTEX_DATA_DIR must be under /tmp"; exit 2 }
P=/tmp/cortex-tauri-t22a-area
T=/tmp/cortex-tauri-t22a-trash
LOG=/tmp/cortex-tauri-t22a-codex.jsonl
OUT=/tmp/cortex-tauri-t22a-mcp-out.jsonl
CLOG=/tmp/cortex-tauri-t22a-claude.log
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }

rm -rf $H $D $P $T $LOG $OUT $CLOG && mkdir -p $H $D $P $T
print -r -- "# Codex test area" > $P/README.md
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-08T08:00:00Z",
      "id" : "$PID",
      "name" : "codex-test",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON

t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CODEX_HOME \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 TZ=UTC \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_TRASH_DIR=$T \
  CORTEX_CLAUDE_BIN=$FAKE_CLAUDE FAKE_CLAUDE_LOG=$CLOG \
  CORTEX_CODEX_BIN=$FAKE FAKE_CODEX_SCENARIO=cortex FAKE_CODEX_LOG=$LOG FAKE_CODEX_MCP_OUT=$OUT \
  CORTEX_FAKE_NOW=2026-12-08T08:59:00Z CORTEX_FAKE_STEP=10 \
  CORTEX_SMOKE=bot-codex $BIN 2>/tmp/cortex-tauri-t22a.stderr)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "bot-codex: $line"
echo "bot-codex: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: exit code $code (stderr in /tmp/cortex-tauri-t22a.stderr)"; fail=1 }
[[ $line =~ '^\{"smoke":"ok","turns":2,"cortexCalls":([1-9][0-9]*)\}$' ]] || { echo "  FAILED: report not ok"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

# From outside: the fake Codex ran exactly twice (a scheduled turn, then the chat turn), with the
# README's flags only (it exits 2 otherwise), the `cortex` server of the turn (the app as relay, its
# socket, the token forwarded by name and set), its own CODEX_HOME, in the bot's folder; the server
# answered each cortex_list_projects; the run logs name the call; Claude never ran; nothing left in
# .run/; the Trash untouched.
check=$(/usr/bin/python3 - "$D" "$LOG" "$OUT" "$CLOG" "$T" "${BIN:A}" "$PID" <<'PY'
import json, os, re, sys
data, log, out, clog, trash, app, pid = sys.argv[1:]
problems = []
runs = [json.loads(l) for l in open(log)] if os.path.exists(log) else []
if len(runs) != 2: problems.append(f"codex runs={len(runs)}")
bots = os.listdir(os.path.join(data, "bots")) if os.path.isdir(os.path.join(data, "bots")) else []
bot_dirs = [os.path.join(data, "bots", b) for b in bots if os.path.isfile(os.path.join(data, "bots", b, "bot.json"))]
if len(bot_dirs) != 1: problems.append(f"bots={bots}")
bot = json.load(open(os.path.join(bot_dirs[0], "bot.json"))) if bot_dirs else {}
if bot.get("agent", {}).get("provider") != "codex": problems.append(f"agent={bot.get('agent')}")
prompts = []
for r in runs:
    a = r["argv"]
    if a[0] != "exec": problems.append(f"argv0={a[0]}")
    if "--sandbox" in a and a[a.index("--sandbox") + 1] != "read-only": problems.append("sandbox not read-only")
    if "--add-dir" in a: problems.append("--add-dir in a Codex turn")
    m = r["mcp"]
    if os.path.realpath(m["command"] or "") != os.path.realpath(app): problems.append(f"mcp command={m['command']}")
    if not m["args"] or m["args"][0] != "--cortex-mcp": problems.append(f"mcp args={m['args']}")
    if m["envVars"] != {"CORTEX_MCP_TOKEN": True}: problems.append(f"envVars={m['envVars']}")
    if any("CORTEX_MCP_TOKEN=" in x for x in a): problems.append("token in argv")
    want_home = os.path.join(data, "engines", "codex", bot.get("id", "?").upper())
    if r["codexHome"] != want_home: problems.append(f"codexHome={r['codexHome']}")
    if bot_dirs and os.path.realpath(r["cwd"]) != os.path.realpath(bot_dirs[0]): problems.append(f"cwd={r['cwd']}")
    prompts.append(a[-1])
if not any("Morning look." in p for p in prompts): problems.append("no scheduled prompt")
if not any("Anything new?" in p for p in prompts): problems.append("no chat prompt")
if not all(p.startswith("<cortex_instructions>\nYou are “Codex smoke”") for p in prompts): problems.append("instructions not in the prompt")
answers = [json.loads(l) for l in open(out)] if os.path.exists(out) else []
called = [a for a in answers if a.get("id") == 2]
if len(called) != 2 or any(a.get("result", {}).get("isError") for a in called) or not all(pid.lower() in json.dumps(a).lower() for a in called):
    problems.append(f"cortex_list_projects answers={called[:2]}")
logs = []
if bot_dirs:
    reg = os.path.join(bot_dirs[0], "registro")
    logs = [open(os.path.join(reg, f)).read() for f in sorted(os.listdir(reg))] if os.path.isdir(reg) else []
if len(logs) != 2: problems.append(f"run logs={len(logs)}")
if sum("`cortex_*` tools: cortex_list_projects" in l for l in logs) != 2: problems.append("cortex call not in both logs")
if os.path.exists(clog): problems.append("Claude ran")
run = os.path.join(data, ".run")
if os.path.isdir(run) and os.listdir(run): problems.append(f".run={os.listdir(run)}")
if os.listdir(trash): problems.append("Trash touched")
print("ok" if not problems else "no " + " ".join(problems))
PY
)
echo "bot-codex: disk $check"
[[ $check == ok ]] || { echo "  FAILED: outside checks"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
exit $fail
