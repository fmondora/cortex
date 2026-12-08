#!/bin/zsh
# T22b smoke (I19): a Qwen Code bot on the FAKE Qwen. Hidden window, /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t22b, fake HOME and Trash in /tmp, an area in /tmp, TZ=UTC.
# CORTEX_SMOKE=bot-qwen: Rust creates a Qwen bot (schedule 0 9 * * *), starts the scheduler on the
# injectable clock of smoke-bot-schedule.sh (CORTEX_FAKE_NOW 08:59:00, 10 s per tick), waits for the
# scheduled turn, then sends one message in the bot's chat. Both turns call `cortex_list_projects`
# (through Qwen's `tool_call`, as the real CLI does) on the turn's real `cortex_*` server through the
# relay. Never the real `qwen` (the driver refuses a CORTEX_QWEN_BIN that is not the fake) nor the
# real `claude` (CORTEX_CLAUDE_BIN is the fake, and its log must stay empty: a Qwen bot never starts
# Claude).
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-qwen
FAKE=${FAKE:A}
FAKE_CLAUDE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE_CLAUDE=${FAKE_CLAUDE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=7C0C7C0C-1A2B-4C3D-8E4F-22B022B022B0
H=/tmp/cortex-tauri-t22b-home
D=${CORTEX_DATA_DIR:-/tmp/cortex-tauri-t22b}
[[ $D == /tmp/* ]] || { echo "CORTEX_DATA_DIR must be under /tmp"; exit 2 }
P=/tmp/cortex-tauri-t22b-area
T=/tmp/cortex-tauri-t22b-trash
LOG=/tmp/cortex-tauri-t22b-qwen.jsonl
OUT=/tmp/cortex-tauri-t22b-mcp-out.jsonl
CLOG=/tmp/cortex-tauri-t22b-claude.log
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }

rm -rf $H $D $P $T $LOG $OUT $CLOG && mkdir -p $H $D $P $T
print -r -- "# Qwen test area" > $P/README.md
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-08T08:00:00Z",
      "id" : "$PID",
      "name" : "qwen-test",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON

t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u QWEN_HOME -u OPENAI_BASE_URL -u OPENAI_API_KEY \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 TZ=UTC \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_TRASH_DIR=$T \
  CORTEX_CLAUDE_BIN=$FAKE_CLAUDE FAKE_CLAUDE_LOG=$CLOG \
  CORTEX_QWEN_BIN=$FAKE FAKE_QWEN_SCENARIO=cortex FAKE_QWEN_LOG=$LOG FAKE_QWEN_MCP_OUT=$OUT \
  CORTEX_FAKE_NOW=2026-12-08T08:59:00Z CORTEX_FAKE_STEP=10 \
  CORTEX_SMOKE=bot-qwen $BIN 2>/tmp/cortex-tauri-t22b.stderr)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "bot-qwen: $line"
echo "bot-qwen: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: exit code $code (stderr in /tmp/cortex-tauri-t22b.stderr)"; fail=1 }
[[ $line =~ '^\{"smoke":"ok","turns":2,"cortexCalls":([1-9][0-9]*)\}$' ]] || { echo "  FAILED: report not ok"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

# From outside: the fake Qwen ran exactly twice (a scheduled turn, then the chat turn), with the
# README's flags only (it exits 1 otherwise), read-only (default approval mode, the write, shell and
# network tools excluded), the area as an include directory, only the `cortex` server of the turn's
# file (the app as relay, its socket, the token set in the file, never in argv), pre-approved; its
# own QWEN_HOME, the local Ollama endpoint, key "local", usage statistics off, in the bot's folder;
# the system prompt and the message in their flags; the chat turn names its session; the server
# answered each cortex_list_projects; the run logs name the call; Claude never ran; nothing left in
# .run/; the Trash untouched.
check=$(/usr/bin/python3 - "$D" "$LOG" "$OUT" "$CLOG" "$T" "${BIN:A}" "$PID" "$P" "$PWD/src-tauri/src/bots/engine.rs" "$PWD/src-tauri/src/agents/provider.rs" <<'PY'
import json, os, re, sys
data, log, out, clog, trash, app, pid, area, engine_rs, provider_rs = sys.argv[1:]
problems = []
src = open(engine_rs).read()
excluded = re.findall(r'"([a-z_]+)"', re.search(r"QWEN_EXCLUDED_TOOLS: \[&str; \d+\] = \[(.*?)\];", src, re.S).group(1))
arrays = re.findall(r'"(--[a-z-]+)"', re.search(r"QWEN_ARRAY_FLAGS: \[&str; \d+\] = \[(.*?)\];", src, re.S).group(1))
ollama = re.search(r'OLLAMA_BASE_URL: &str = "(.*?)"', open(provider_rs).read()).group(1)
def flags(a):
    out, i = {}, 0
    while i < len(a):
        f = a[i]
        if not f.startswith("-"):
            problems.append(f"positional {f[:30]!r}"); i += 1; continue
        if f in arrays:
            i += 1; vals = []
            while i < len(a) and not a[i].startswith("-"):
                vals.append(a[i]); i += 1
        else:
            vals = [a[i + 1]]; i += 2
        out.setdefault(f, []).extend(vals)
    return out
runs = [json.loads(l) for l in open(log)] if os.path.exists(log) else []
if len(runs) != 2: problems.append(f"qwen runs={len(runs)}")
bots = os.listdir(os.path.join(data, "bots")) if os.path.isdir(os.path.join(data, "bots")) else []
bot_dirs = [os.path.join(data, "bots", b) for b in bots if os.path.isfile(os.path.join(data, "bots", b, "bot.json"))]
if len(bot_dirs) != 1: problems.append(f"bots={bots}")
bot = json.load(open(os.path.join(bot_dirs[0], "bot.json"))) if bot_dirs else {}
if bot.get("agent", {}).get("provider") != "qwen": problems.append(f"agent={bot.get('agent')}")
prompts, sessions = [], []
for r in runs:
    a = r["argv"]
    f = flags(a)
    if a[0] != "-p": problems.append(f"argv0={a[0]}")
    if f.get("--output-format") != ["stream-json"]: problems.append("not stream-json")
    if f.get("--approval-mode") != ["default"]: problems.append(f"approval={f.get('--approval-mode')}")
    if f.get("--exclude-tools") != excluded: problems.append(f"excluded={f.get('--exclude-tools')}")
    if f.get("--allowed-mcp-server-names") != ["cortex"] or f.get("--allowed-tools") != ["mcp__cortex"]: problems.append("MCP not only cortex")
    if [os.path.realpath(x) for x in f.get("--include-directories", [])] != [os.path.realpath(area)]: problems.append(f"include={f.get('--include-directories')}")
    if f.get("--auth-type") != ["openai"] or not f.get("-m"): problems.append("auth/model")
    if r["mcpServers"] != ["cortex"]: problems.append(f"servers={r['mcpServers']}")
    m = r["mcp"]
    if os.path.realpath(m["command"] or "") != os.path.realpath(app): problems.append(f"mcp command={m['command']}")
    if not m["args"] or m["args"][0] != "--cortex-mcp": problems.append(f"mcp args={m['args']}")
    if m["envSet"] != {"CORTEX_MCP_TOKEN": True}: problems.append(f"envSet={m['envSet']}")
    if any("CORTEX_MCP_TOKEN" in x for x in a): problems.append("token in argv")
    want_home = os.path.join(data, "engines", "qwen", bot.get("id", "?").upper())
    if r["qwenHome"] != want_home: problems.append(f"qwenHome={r['qwenHome']}")
    if r["openaiBaseUrl"] != ollama or not r["openaiKeyIsLocal"] or r["usageStatistics"] != "false": problems.append("environment")
    if bot_dirs and os.path.realpath(r["cwd"]) != os.path.realpath(bot_dirs[0]): problems.append(f"cwd={r['cwd']}")
    # HOME = the working folder's real path (no `.env` of the user's is read); the area reaches Qwen whole.
    if bot_dirs and r.get("home") != os.path.realpath(bot_dirs[0]): problems.append(f"home={r.get('home')}")
    if [os.path.realpath(x) for x in r.get("includeDirs", [])] != [os.path.realpath(area)]: problems.append(f"includeDirs={r.get('includeDirs')}")
    sys_prompt = (f.get("--append-system-prompt") or [""])[0]
    if not sys_prompt.startswith("You are “Qwen smoke”"): problems.append("system prompt")
    prompts.append(f["-p"][0])
    sessions.append(r.get("sessionId"))
if not any("Morning look." in p for p in prompts): problems.append("no scheduled prompt")
if not any("Anything new?" in p for p in prompts): problems.append("no chat prompt")
by_prompt = dict(zip(prompts, sessions))
if any(s for p, s in by_prompt.items() if "Morning look." in p): problems.append("a scheduled turn with a session")
if not all(s for p, s in by_prompt.items() if "Anything new?" in p): problems.append("the chat turn names no session")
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
echo "bot-qwen: disk $check"
[[ $check == ok ]] || { echo "  FAILED: outside checks"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
exit $fail
