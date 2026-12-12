#!/bin/zsh
# T31a smoke (I31): a Grok Build bot on the FAKE Grok. Hidden window, /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t31a, fake HOME and Trash in /tmp, an area in /tmp, TZ=UTC.
# CORTEX_SMOKE=bot-grok: Rust creates a Grok bot (schedule 0 9 * * *), marks it signed in in its own
# Grok home (as one `grok login` there would), starts the scheduler on the injectable clock of
# smoke-bot-schedule.sh (CORTEX_FAKE_NOW 08:59:00, 10 s per tick), waits for the scheduled turn, then
# sends one message in the bot's chat. Both turns call `cortex_list_projects` (a `function` tool call
# `cortex__cortex_list_projects`, as Grok names MCP tools) on the turn's real `cortex_*` server, which
# the fake starts from the `config.toml` Cortex wrote in the bot's Grok home. Never the real `grok`
# (the driver refuses a CORTEX_GROK_BIN that is not the fake) nor the real `claude` (CORTEX_CLAUDE_BIN
# is the fake, and its log must stay empty: a Grok bot never starts Claude).
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-grok
FAKE=${FAKE:A}
FAKE_CLAUDE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE_CLAUDE=${FAKE_CLAUDE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=7C0C7C0C-1A2B-4C3D-8E4F-31A031A031A0
H=/tmp/cortex-tauri-t31a-home
D=${CORTEX_DATA_DIR:-/tmp/cortex-tauri-t31a}
[[ $D == /tmp/* ]] || { echo "CORTEX_DATA_DIR must be under /tmp"; exit 2 }
P=/tmp/cortex-tauri-t31a-area
T=/tmp/cortex-tauri-t31a-trash
LOG=/tmp/cortex-tauri-t31a-grok.jsonl
OUT=/tmp/cortex-tauri-t31a-mcp-out.jsonl
CLOG=/tmp/cortex-tauri-t31a-claude.log
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }

rm -rf $H $D $P $T $LOG $OUT $CLOG && mkdir -p $H $D $P $T
print -r -- "# Grok test area" > $P/README.md
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-12T08:00:00Z",
      "id" : "$PID",
      "name" : "grok-test",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON

t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u GROK_HOME -u XAI_API_KEY \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 TZ=UTC \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_TRASH_DIR=$T \
  CORTEX_CLAUDE_BIN=$FAKE_CLAUDE FAKE_CLAUDE_LOG=$CLOG \
  CORTEX_GROK_BIN=$FAKE FAKE_GROK_SCENARIO=cortex FAKE_GROK_LOG=$LOG FAKE_GROK_MCP_OUT=$OUT \
  CORTEX_FAKE_NOW=2026-12-12T08:59:00Z CORTEX_FAKE_STEP=10 \
  CORTEX_SMOKE=bot-grok $BIN 2>/tmp/cortex-tauri-t31a.stderr)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "bot-grok: $line"
echo "bot-grok: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: exit code $code (stderr in /tmp/cortex-tauri-t31a.stderr)"; fail=1 }
[[ $line =~ '^\{"smoke":"ok","turns":2,"cortexCalls":([1-9][0-9]*)\}$' ]] || { echo "  FAILED: report not ok"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

# From outside: the fake Grok ran exactly twice (a scheduled turn, then the chat turn), with the
# README's flags only (it exits 2 otherwise), read-only (`--permission-mode default`, Bash, Edit and
# Write denied), only the `cortex_*` tools allowed; its HOME and GROK_HOME are the bot's own Grok home
# (never the fake user HOME); the config there names only the `cortex` server (the app as relay, socket
# and token as `${VAR}`, so the file holds no secret), the Claude and Cursor MCP sources off; the token
# and socket reach Grok through the environment, never argv; the system prompt in `--rules`; the chat
# turn names its session (`-s`), the scheduled one none; the server answered each cortex_list_projects;
# the run logs name the call; Claude never ran; nothing left in .run/; the Trash untouched.
check=$(/usr/bin/python3 - "$D" "$LOG" "$OUT" "$CLOG" "$T" "${BIN:A}" "$PID" "$H" "$PWD/src-tauri/src/bots/engine.rs" <<'PY'
import json, os, re, sys
data, log, out, clog, trash, app, pid, fake_home, engine_rs = sys.argv[1:]
problems = []
src = open(engine_rs).read()
deny = re.findall(r'"([A-Za-z]+)"', re.search(r"GROK_DENY: \[&str; \d+\] = \[(.*?)\];", src, re.S).group(1))
runs = [json.loads(l) for l in open(log)] if os.path.exists(log) else []
if len(runs) != 2: problems.append(f"grok runs={len(runs)}")
bots = os.listdir(os.path.join(data, "bots")) if os.path.isdir(os.path.join(data, "bots")) else []
bot_dirs = [os.path.join(data, "bots", b) for b in bots if os.path.isfile(os.path.join(data, "bots", b, "bot.json"))]
if len(bot_dirs) != 1: problems.append(f"bots={bots}")
bot = json.load(open(os.path.join(bot_dirs[0], "bot.json"))) if bot_dirs else {}
if bot.get("agent", {}).get("provider") != "grok": problems.append(f"agent={bot.get('agent')}")
want_home = os.path.join(data, "engines", "grok", bot.get("id", "?").upper())
prompts, sessions = [], []
for r in runs:
    a = r["argv"]
    if a[0] != "-p": problems.append(f"argv0={a[0]}")
    def val(f):
        return [a[i + 1] for i, x in enumerate(a[:-1]) if x == f]
    if val("--output-format") != ["stream-json"]: problems.append("not stream-json")
    if val("--permission-mode") != ["default"]: problems.append(f"mode={val('--permission-mode')}")
    if r["allow"] != ["MCPTool(cortex__*)"]: problems.append(f"allow={r['allow']}")
    if r["deny"] != deny: problems.append(f"deny={r['deny']} want {deny}")
    for b in ("--disable-web-search", "--no-subagents", "--no-memory"):
        if b not in a: problems.append(f"missing {b}")
    if r["resume"]: problems.append("resumed (resume is not verified)")
    if r["home"] != want_home or r["grokHome"] != os.path.join(want_home, ".grok"): problems.append(f"home={r['home']} grokHome={r['grokHome']}")
    if r["home"] == fake_home: problems.append("the user's HOME")
    if r["mcpServers"] != ["cortex"]: problems.append(f"servers={r['mcpServers']}")
    if r["compat"] != {"claude.mcps": False, "cursor.mcps": False}: problems.append(f"compat={r['compat']}")
    m = r["mcp"]
    if os.path.realpath(m["command"] or "") != os.path.realpath(app): problems.append(f"mcp command={m['command']}")
    if m["args"] != ["--cortex-mcp", "${CORTEX_MCP_SOCKET}"]: problems.append(f"mcp args={m['args']}")
    if m["envKeys"] != ["CORTEX_MCP_TOKEN"]: problems.append(f"envKeys={m['envKeys']}")
    if not (r["tokenSet"] and r["socketSet"]): problems.append("token/socket not in env")
    if any("CORTEX_MCP" in x or ".sock" in x for x in a): problems.append("token or socket in argv")
    if bot_dirs and os.path.realpath(r["cwd"]) != os.path.realpath(bot_dirs[0]): problems.append(f"cwd={r['cwd']}")
    rules = val("--rules")
    if len(rules) != 1 or not rules[0].startswith("You are “Grok smoke”") or "# On this platform (Grok Build)" not in rules[0]:
        problems.append("rules")
    prompts.append(val("-p")[0])
    sessions.append(r.get("sessionId"))
cfg = os.path.join(want_home, ".grok", "config.toml")
text = open(cfg).read() if os.path.exists(cfg) else ""
if "${CORTEX_MCP_TOKEN}" not in text or "${CORTEX_MCP_SOCKET}" not in text: problems.append("config.toml without ${VAR}")
if not os.path.isdir(want_home) or (os.stat(want_home).st_mode & 0o777) != 0o700: problems.append("home not 0700")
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
if os.path.exists(os.path.join(fake_home, ".grok")): problems.append("the user's ~/.grok touched")
run = os.path.join(data, ".run")
if os.path.isdir(run) and os.listdir(run): problems.append(f".run={os.listdir(run)}")
if os.listdir(trash): problems.append("Trash touched")
print("ok" if not problems else "no " + " ".join(problems))
PY
)
echo "bot-grok: disk $check"
[[ $check == ok ]] || { echo "  FAILED: outside checks"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
exit $fail
