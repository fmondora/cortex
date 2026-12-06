#!/bin/zsh
# T5 smoke: bots as folders, hidden window. /tmp only: CORTEX_DATA_DIR=/tmp/cortex-tauri-t5,
# fake HOME in /tmp, fake Trash in /tmp, fixture project in /tmp. From the interface: creates a bot
# from the «Tester» template, enables it on the project, «Run now». The fake Claude (scenario bot_mcp)
# reads --mcp-config and talks to the `cortex_*` server through the app's relay: it asks for
# cortex_propose on the project and cortex_remember. Rust reads back the log, Attentions and bot.json;
# here the turn's arguments are also checked from outside, and that nothing is left in .run/.
# Never the real `claude`: CORTEX_CLAUDE_BIN points to the fake.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=5B0C7A1E-2D3F-4A5B-8C6D-7E8F9A0B1C2D
H=/tmp/cortex-tauri-t5-home
D=${CORTEX_DATA_DIR:-/tmp/cortex-tauri-t5}
[[ $D == /tmp/* ]] || { echo "CORTEX_DATA_DIR must be in /tmp"; exit 2 }
P=/tmp/cortex-tauri-t5-progetto
P2=/tmp/cortex-tauri-t5-altro
PID2=6C1D8B2F-3E4A-4B6C-9D7E-8F9A0B1C2D3E
T=/tmp/cortex-tauri-t5-cestino
LOG=/tmp/cortex-tauri-t5-argv.log
IN=/tmp/cortex-tauri-t5-mcp-in.jsonl
OUT=/tmp/cortex-tauri-t5-mcp-out.jsonl
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }

rm -rf $H $D $P $P2 $T $LOG $IN $OUT && mkdir -p $H $D $P $P2 $T
print -r -- "# Progetto di prova" > $P/README.md
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-05T09:15:00Z",
      "id" : "$PID",
      "name" : "prova",
      "rootPath" : "${P//\//\\/}"
    },
    {
      "dateAdded" : "2026-12-05T09:16:00Z",
      "id" : "$PID2",
      "name" : "altro",
      "rootPath" : "${P2//\//\\/}"
    }
  ],
  "version" : 1
}
JSON
# The fake's requests to the server, besides initialize and tools/list (with the argument names
# from before T13a, `motivo` and `testo`, still accepted).
cat > $IN <<JSONL
{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"cortex_project_status","arguments":{"projectID":"$PID"}}}
{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"cortex_propose","arguments":{"projectID":"$PID","action":"Aggiorna il README","motivo":"è di una riga"}}}
{"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"cortex_start_session","arguments":{"projectID":"$PID2","prompt":"x"}}}
{"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"cortex_remember","arguments":{"testo":"Il progetto prova ha solo il README."}}}
JSONL

t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE CORTEX_TRASH_DIR=$T \
  FAKE_CLAUDE_SCENARIO=bot_mcp FAKE_CLAUDE_LOG=$LOG FAKE_CLAUDE_MCP=$IN FAKE_CLAUDE_MCP_OUT=$OUT \
  CORTEX_SMOKE=bot $BIN 2>/tmp/cortex-tauri-t5.stderr)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "bot: $line"
echo "bot: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in /tmp/cortex-tauri-t5.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok",'* ]] || { echo "  FAILED: report not ok"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

# From outside: a single turn, in the bot's folder, read only + the turn's cortex server; the
# server's answers (refusal outside the enabled projects included); nothing left in .run/;
# bot.json and the folder in the right place; Trash intact.
check=$(/usr/bin/python3 - "$D" "$LOG" "$OUT" "$P" "$T" <<'PY'
import json, os, sys
data, log, out, proj, trash = sys.argv[1:]
problems = []
text = open(log).read() if os.path.exists(log) else ""
turns = [b for b in text.split("--fine--\n") if b.strip()]
if len(turns) != 1:
    problems.append(f"turns={len(turns)}")
else:
    args_part, cwd = turns[0].split("--cwd--\n")
    args = args_part.splitlines()
    after = lambda f: args[args.index(f) + 1] if f in args else None
    bots = os.path.join(data, "bots")
    slugs = [s for s in os.listdir(bots) if os.path.isfile(os.path.join(bots, s, "bot.json"))]
    if slugs != ["tester"]:
        problems.append(f"folders={slugs}")
    if os.path.realpath(cwd.strip()) != os.path.realpath(os.path.join(bots, "tester")):
        problems.append(f"cwd={cwd.strip()}")
    if after("--tools") != "Read,Glob,Grep": problems.append(f"tools={after('--tools')}")
    if "--strict-mcp-config" not in args: problems.append("--strict-mcp-config missing")
    dis = (after("--disallowedTools") or "").split()
    if not {"Bash", "Edit", "Write"} <= set(dis): problems.append(f"disallowed={dis}")
    if after("--add-dir") is None or os.path.realpath(after("--add-dir")) != os.path.realpath(proj): problems.append(f"add-dir={after('--add-dir')}")
    if after("--permission-mode") != "default": problems.append(f"mode={after('--permission-mode')}")
    cfg = after("--mcp-config")
    if not cfg or os.path.exists(cfg): problems.append("MCP configuration left")
resp = {}
for l in (open(out).read().splitlines() if os.path.exists(out) else []):
    try:
        r = json.loads(l); resp[r.get("id")] = r
    except Exception:
        pass
if resp.get(0, {}).get("result", {}).get("serverInfo", {}).get("name") != "cortex": problems.append("initialize")
if resp.get(11, {}).get("result", {}).get("isError") is not False: problems.append("propose")
r12 = resp.get(12, {}).get("result", {})
if not (r12.get("isError") and r12["content"][0]["text"].startswith("Refused")): problems.append("refusal outside the project")
run = os.path.join(data, ".run")
if os.path.isdir(run) and os.listdir(run): problems.append(f".run={os.listdir(run)}")
if os.listdir(trash): problems.append("Trash touched")
print("ok" if not problems else "no " + " ".join(problems))
PY
)
echo "bot: disk $check"
[[ $check == ok ]] || { echo "  FAILED: checks from outside"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
exit $fail
