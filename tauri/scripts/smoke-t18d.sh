#!/bin/zsh
# T18d smoke: Knowledge › Ask with citations, cortex_search and cortex_read. /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t18d, fake HOME in /tmp, two areas in /tmp with the same word
# («quasar») in their notes, a bot enabled on the area «ask» only, with a memory that says it too.
# Never the real `claude`: CORTEX_CLAUDE_BIN points to the fake one.
# Through the UI: Knowledge › Ask on «ask», a question; the fake Claude (scenario `ask`, picked by the
# question) calls cortex_search then cortex_read through the app's relay and answers with two
# citations; a click on the first opens the item at the cited lines. Then «Run now» on the bot (the
# fake in scenario `bot_mcp`) calls cortex_search on «ask» (answered) and on «other» (refused).
# Checks: the line {"smoke":"ok","citations":2,"opened":true,"botScoped":true,"refused":1}, exit 0
# under 60 s; outside: the Ask turn had only the two Cortex tools (no built-in tool, no --add-dir),
# the bot turn kept Read Glob Grep, no text from «other» reached the bot, no fixture file changed.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=A5C00000-1111-4222-8333-944455566601
OID=07E40000-1111-4222-8333-944455566603
BOT=B07B07B0-1111-4222-8333-944455566603
D=/tmp/cortex-tauri-t18d
H=/tmp/cortex-tauri-t18d-home
P=/tmp/cortex-tauri-t18d-ask
Q=/tmp/cortex-tauri-t18d-other
LOG=/tmp/cortex-tauri-t18d-argv.log
IN=/tmp/cortex-tauri-t18d-mcp-in.jsonl
OUT=/tmp/cortex-tauri-t18d-mcp-out.jsonl
ERR=/tmp/cortex-tauri-t18d.stderr
rm -rf $D $H $P $Q $LOG $LOG.lock $IN $OUT && mkdir -p $D $H $P/notes $Q

# The two areas: the same word in both; «other» has a sentence that must never reach the bot.
print -r -- $'# Roadmap\n\nfirst line\nThe quasar parser comes next.\nThen the lexer.' > $P/roadmap.md
print -r -- $'# Parser notes\n\nThe quasar parser reads tokens one by one.' > $P/notes/parser.md
print -r -- $'# Other\n\nA secret quasar plan of the other area.' > $Q/other.md

cat > $D/projects.json <<JSON
{
  "projects" : [
    { "dateAdded" : "2026-12-07T09:15:00Z", "id" : "$PID", "name" : "ask", "rootPath" : "${P//\//\\/}" },
    { "dateAdded" : "2026-12-07T09:16:00Z", "id" : "$OID", "name" : "other", "rootPath" : "${Q//\//\\/}" }
  ],
  "version" : 1
}
JSON

B=$D/bots/reviewer
mkdir -p $B/istruzioni $B/registro
cat > $B/bot.json <<JSON
{
  "agent" : { "model" : null, "provider" : "claude" },
  "allowedHandoffTo" : [ "*" ],
  "archived" : false,
  "color" : "teal",
  "createdAt" : "2026-12-07T09:00:00Z",
  "dailyBudget" : { "runs" : 20 },
  "disturb" : "all",
  "enabledProjects" : [ "$PID" ],
  "group" : "",
  "id" : "$BOT",
  "memoryMode" : "propose",
  "name" : "Reviewer",
  "paused" : false,
  "permissionMode" : "ask",
  "pinned" : false,
  "role" : "Reads the diffs.",
  "symbol" : "eye",
  "triggers" : { "chat" : true, "schedules" : [ ] },
  "version" : 1
}
JSON
print -r -- $'# Reviewer\n\nYou read diffs calmly.' > $B/SOUL.md
print -r -- $'# Memory of Reviewer\n\n- The quasar build uses npm.' > $B/MEMORY.md

# The bot's requests, after initialize and tools/list: its enabled area, then the other one.
cat > $IN <<JSONL
{"jsonrpc":"2.0","id":30,"method":"tools/call","params":{"name":"cortex_search","arguments":{"query":"quasar","projectID":"$PID"}}}
{"jsonrpc":"2.0","id":31,"method":"tools/call","params":{"name":"cortex_search","arguments":{"query":"quasar","projectID":"$OID"}}}
JSONL

fixture=($P/roadmap.md $P/notes/parser.md $Q/other.md $B/bot.json $B/SOUL.md $B/MEMORY.md $D/projects.json)
sum_before=$(shasum $fixture)

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
: > $ERR
t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR -u CORTEX_SECRET_BACKEND \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE \
  FAKE_CLAUDE_SCENARIO=bot_mcp FAKE_CLAUDE_LOG=$LOG FAKE_CLAUDE_MCP=$IN FAKE_CLAUDE_MCP_OUT=$OUT \
  CORTEX_SMOKE=knowledge-ask $BIN 2>>$ERR)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "knowledge-ask: $line"
echo "knowledge-ask: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","citations":2,"opened":true,"botScoped":true,"refused":1}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

# Outside: the two agent processes and what each could do; what the bot got back.
check=$(/usr/bin/python3 - "$LOG" "$OUT" "$PID" "$OID" "$P" <<'PY'
import json, os, sys
log, out, pid, oid, root = sys.argv[1:]
problems = []
text = open(log).read() if os.path.exists(log) else ""
turns = [b.split("--cwd--\n")[0].splitlines() for b in text.split("--fine--\n") if b.strip()]
def val(argv, flag):
    return argv[argv.index(flag) + 1] if flag in argv else None
ask = [a for a in turns if "[scenario:ask]" in (val(a, "-p") or "")]
bot = [a for a in turns if a not in ask]
if len(ask) != 1 or len(bot) != 1: problems.append(f"turns ask={len(ask)} bot={len(bot)}")
if ask:
    a = ask[0]
    if val(a, "--tools") != "": problems.append(f"ask --tools={val(a, '--tools')!r}")
    if val(a, "--allowedTools") != "mcp__cortex__cortex_search mcp__cortex__cortex_read": problems.append(f"ask allowed={val(a, '--allowedTools')}")
    if "--strict-mcp-config" not in a: problems.append("ask without --strict-mcp-config")
    if "--add-dir" in a: problems.append("ask with --add-dir")
    for t in ("Read", "Glob", "Grep", "Bash", "Edit", "Write"):
        if t not in (val(a, "--disallowedTools") or "").split(): problems.append(f"ask does not deny {t}")
if bot:
    b = bot[0]
    if val(b, "--allowedTools") != "Read Glob Grep mcp__cortex": problems.append(f"bot allowed={val(b, '--allowedTools')}")
resp = {}
tools = []
for l in (open(out).read().splitlines() if os.path.exists(out) else []):
    try:
        r = json.loads(l)
    except Exception:
        continue
    resp.setdefault(r.get("id"), r)
    # The bot's tools/list (the Ask turn's ids overlap: it is the answer with a tool list).
    if isinstance(r.get("result"), dict) and "tools" in r["result"]:
        tools = [t["name"] for t in r["result"]["tools"]]
for t in ("cortex_search", "cortex_read"):
    if t not in tools: problems.append(f"bot tools/list without {t}")
r30 = resp.get(30, {}).get("result", {})
t30 = "".join(c.get("text", "") for c in r30.get("content", []))
if r30.get("isError") or f"cortex:{pid}/" not in t30: problems.append("enabled-area search not answered")
r31 = resp.get(31, {}).get("result", {})
t31 = "".join(c.get("text", "") for c in r31.get("content", []))
if not r31.get("isError") or not t31.startswith("Refused:"): problems.append(f"other-area search not refused: {t31[:80]}")
all_out = open(out).read() if os.path.exists(out) else ""
if f"cortex:{oid}/" in all_out or "secret quasar plan" in all_out: problems.append("text of the other area reached an agent")
print("ok" if not problems else "no " + "; ".join(problems))
PY
)
echo "knowledge-ask: outside $check"
[[ $check == ok ]] || { echo "  FAILED: outside checks"; fail=1 }
[[ $(shasum $fixture) == $sum_before ]] || { echo "  FAILED: a fixture file changed"; shasum $fixture | diff - <(print -r -- $sum_before); fail=1 }
extra=$( (cd $P && find . -type f; cd $Q && find . -type f) | sort | grep -vxE './roadmap.md|./notes/parser.md|./other.md')
[[ -z $extra ]] || { echo "  FAILED: new files in the areas: $extra"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left"; fail=1 }
(( fail == 0 )) && echo 't18d: ok' || echo 't18d: FAILED'
exit $fail
