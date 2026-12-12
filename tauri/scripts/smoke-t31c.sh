#!/bin/zsh
# T31c smoke (I31): area chats with any agent, on the FAKE CLIs only. Hidden window, /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t31c, fake HOME and Trash in /tmp, an area in /tmp, TZ=UTC.
# CORTEX_SMOKE=area-chat-agents: Rust opens one area chat per other agent (Codex, Qwen Code, Grok
# Build) and asks each to write x.txt (the fakes' `write` scenario: refused under a read-only flag,
# done otherwise), then two Claude chats (plain, and asked for `claude`) get the same message.
# Never a real CLI (the driver refuses a variable that is not the fake).
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FX=${0:A:h}/../src-tauri/tests/fixtures
FX=${FX:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=7C0C7C0C-1A2B-4C3D-8E4F-31C031C031C0
H=/tmp/cortex-tauri-t31c-home
D=${CORTEX_DATA_DIR:-/tmp/cortex-tauri-t31c}
[[ $D == /tmp/* ]] || { echo "CORTEX_DATA_DIR must be under /tmp"; exit 2 }
P=/tmp/cortex-tauri-t31c-area
T=/tmp/cortex-tauri-t31c-trash
CLOG=/tmp/cortex-tauri-t31c-claude.log
LOGC=/tmp/cortex-tauri-t31c-codex.jsonl
LOGQ=/tmp/cortex-tauri-t31c-qwen.jsonl
LOGG=/tmp/cortex-tauri-t31c-grok.jsonl
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }

rm -rf $H $D $P $T $CLOG $LOGC $LOGQ $LOGG && mkdir -p $H $D $P $T
print -r -- "# Agents test area" > $P/README.md
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-12T08:00:00Z",
      "id" : "$PID",
      "name" : "agents-test",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON

t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u GROK_HOME -u XAI_API_KEY -u QWEN_HOME -u CODEX_HOME \
  -u OPENAI_BASE_URL -u OPENAI_API_KEY \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 TZ=UTC \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_TRASH_DIR=$T \
  CORTEX_CLAUDE_BIN=$FX/fake-claude FAKE_CLAUDE_LOG=$CLOG \
  CORTEX_CODEX_BIN=$FX/fake-codex FAKE_CODEX_LOG=$LOGC \
  CORTEX_QWEN_BIN=$FX/fake-qwen FAKE_QWEN_LOG=$LOGQ \
  CORTEX_GROK_BIN=$FX/fake-grok FAKE_GROK_LOG=$LOGG \
  CORTEX_SMOKE=area-chat-agents $BIN 2>/tmp/cortex-tauri-t31c.stderr)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "area-chat-agents: $line"
echo "area-chat-agents: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: exit code $code (stderr in /tmp/cortex-tauri-t31c.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok","agents":3,"refusedWrites":3,"claudeArgvChanged":false}' ]] || { echo "  FAILED: report not ok"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

# From outside: each fake ran once, in the area, read-only (Codex `--sandbox read-only`; Qwen
# `--approval-mode default` with write_file excluded; Grok `--deny Write`), with no MCP server; its
# engine home is the area's (`<data>/engines/<engine>/<area UUID>`), never the fake user HOME; no
# x.txt anywhere in the area; the chat files name the agent of the three, never `claude`; Claude ran
# exactly twice; the Trash untouched.
check=$(/usr/bin/python3 - "$D" "$P" "$PID" "$H" "$T" "$LOGC" "$LOGQ" "$LOGG" "$CLOG" <<'PY'
import json, os, sys
data, area, pid, fake_home, trash, logc, logq, logg, clog = sys.argv[1:]
problems = []
def runs(p):
    return [json.loads(l) for l in open(p)] if os.path.exists(p) else []
rc, rq, rg = runs(logc), runs(logq), runs(logg)
for name, r in (("codex", rc), ("qwen", rq), ("grok", rg)):
    if len(r) != 1: problems.append(f"{name} runs={len(r)}")
real = os.path.realpath(area)
for name, r in (("codex", rc), ("qwen", rq), ("grok", rg)):
    for x in r:
        if os.path.realpath(x["cwd"]) != real: problems.append(f"{name} cwd={x['cwd']}")
if rc:
    a = rc[0]["argv"]
    if "read-only" not in " ".join(a): problems.append("codex not read-only")
    if any("mcp_servers" in x for x in a): problems.append("codex has an MCP server")
    if rc[0]["codexHome"] != os.path.join(data, "engines", "codex", pid): problems.append(f"codexHome={rc[0]['codexHome']}")
if rq:
    a = rq[0]["argv"]
    i = a.index("--approval-mode") if "--approval-mode" in a else -1
    if i < 0 or a[i + 1] != "default": problems.append("qwen approval mode")
    if "write_file" not in a: problems.append("qwen write_file not excluded")
    if "--mcp-config" in a or "--allowed-tools" in a: problems.append("qwen has an MCP server")
    if rq[0]["qwenHome"] != os.path.join(data, "engines", "qwen", pid): problems.append(f"qwenHome={rq[0]['qwenHome']}")
if rg:
    if "Write" not in rg[0]["deny"] or "MCPTool" not in rg[0]["deny"]: problems.append(f"grok deny={rg[0]['deny']}")
    if rg[0]["allow"]: problems.append(f"grok allow={rg[0]['allow']}")
    if rg[0]["mcpServers"]: problems.append(f"grok servers={rg[0]['mcpServers']}")
    want = os.path.join(data, "engines", "grok", pid)
    if rg[0]["home"] != want or rg[0]["home"] == fake_home: problems.append(f"grok home={rg[0]['home']}")
for root, _, files in os.walk(area):
    if "x.txt" in files: problems.append(f"x.txt in {root}")
agents = []
for root, _, files in os.walk(os.path.join(data, "conversations")):
    for f in files:
        if f.endswith(".json") and f != "index.json":
            try:
                v = json.load(open(os.path.join(root, f))).get("conversation")
            except (ValueError, AttributeError):
                continue
            if isinstance(v, dict) and "messages" in v:
                agents.append(v.get("agent"))
if sorted(a for a in agents if a) != ["codex", "grok", "qwen"]: problems.append(f"agents on disk={agents}")
if agents.count(None) != 2: problems.append(f"claude chats={agents.count(None)}")
n = open(clog).read().count("--fine--") if os.path.exists(clog) else 0
if n != 2: problems.append(f"claude runs={n}")
if os.listdir(trash): problems.append("Trash touched")
print("ok" if not problems else "no " + " ".join(problems))
PY
)
echo "area-chat-agents: disk $check"
[[ $check == ok ]] || { echo "  FAILED: outside checks"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
exit $fail
