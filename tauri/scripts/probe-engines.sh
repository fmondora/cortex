#!/bin/zsh
# T22a (I16): the engine probe. The ONLY place a real engine CLI runs: started by hand, never from
# the tests or the smokes. `probe-engines.sh codex` (qwen: T22b).
#
# If the CLI is not on PATH it records `missing` and changes nothing else. Otherwise, under /tmp only:
# a fresh working folder, a fake HOME and a fake CODEX_HOME (so no user config, MCP server, session or
# login is read or written), the local Ollama model (no account, no key), a tiny stdio MCP server
# offering one tool, `cortex_probe`, and two read-only turns built with exactly the adapter's flags
# (tauri/README.md «Engines»): a new thread asking to call `cortex_probe` and answer one word, then a
# resume of that thread asking for the same word. Each capability is `yes | no | unknown` with its
# evidence (exit code, a parsed event); a check that fails because of the fake setup is `unknown`.
# Writes tauri/engines-probe.json (other engines' entries kept).
set -u
cd "${0:A:h}/.."
engine=${1:-}
[[ $engine == codex ]] || { echo "usage: probe-engines.sh codex   (qwen comes with T22b)"; exit 2 }
OUT=$PWD/engines-probe.json
MODEL=$(sed -n 's/^pub const DEFAULT_LOCAL_MODEL: &str = "\(.*\)";/\1/p' src-tauri/src/agents/provider.rs)
[[ -n $MODEL ]] || { echo "DEFAULT_LOCAL_MODEL not found"; exit 2 }
BIN=$(whence -p codex)
W=$(mktemp -d /tmp/cortex-probe-codex.XXXXXX)
[[ $W == /tmp/* ]] || { echo "not under /tmp: $W"; exit 2 }
mkdir -p $W/home $W/codex-home $W/work
TOKEN=local-$RANDOM$RANDOM

if [[ -z $BIN ]]; then
  /usr/bin/python3 - "$OUT" <<'PY'
import json, os, sys, datetime
out = sys.argv[1]
data = json.load(open(out)) if os.path.exists(out) else {}
data["codex"] = {"status": "missing", "date": datetime.datetime.now().astimezone().isoformat(timespec="seconds")}
json.dump(data, open(out, "w"), indent=2, sort_keys=True); open(out, "a").write("\n")
PY
  echo "codex: missing (not on PATH); capability table unchanged"
  exit 0
fi

cat > $W/probe-mcp.py <<'PY'
# The probe's MCP server (stdio, newline-delimited JSON-RPC): one tool, `cortex_probe` → "pong".
import json, os, sys
log = open(sys.argv[1], "a")
token_ok = os.environ.get("CORTEX_MCP_TOKEN") == sys.argv[2]
log.write(json.dumps({"start": True, "tokenForwarded": token_ok}) + "\n"); log.flush()
for line in sys.stdin:
    try:
        m = json.loads(line)
    except ValueError:
        continue
    log.write(json.dumps({"method": m.get("method"), "name": (m.get("params") or {}).get("name")}) + "\n"); log.flush()
    if "id" not in m:
        continue
    meth = m.get("method")
    if meth == "initialize":
        r = {"protocolVersion": (m.get("params") or {}).get("protocolVersion", "2025-06-18"), "capabilities": {"tools": {}}, "serverInfo": {"name": "cortex", "version": "probe"}}
    elif meth == "tools/list":
        r = {"tools": [{"name": "cortex_probe", "description": "Cortex probe: returns one word.", "inputSchema": {"type": "object", "properties": {}}, "annotations": {"readOnlyHint": True}}]}
    elif meth == "tools/call":
        r = {"content": [{"type": "text", "text": "pong"}], "isError": False}
    else:
        print(json.dumps({"jsonrpc": "2.0", "id": m["id"], "error": {"code": -32601, "message": "no"}}), flush=True)
        continue
    print(json.dumps({"jsonrpc": "2.0", "id": m["id"], "result": r}), flush=True)
PY

VERSION=$(cd $W/work && env -i HOME=$W/home CODEX_HOME=$W/codex-home PATH=/usr/bin:/bin:/usr/local/bin $BIN --version 2>&1)
mcp=(-c "mcp_servers.cortex.command=\"/usr/bin/python3\""
     -c "mcp_servers.cortex.args=[\"-I\",\"$W/probe-mcp.py\",\"$W/mcp.log\",\"$TOKEN\"]"
     -c 'mcp_servers.cortex.env_vars=["CORTEX_MCP_TOKEN"]'
     -c 'mcp_servers.cortex.tool_timeout_sec=1800')
run() { # out-file args...
  local out=$1; shift
  (cd $W/work && env -i HOME=$W/home CODEX_HOME=$W/codex-home PATH=/usr/bin:/bin:/usr/local/bin \
     LANG=en_US.UTF-8 CORTEX_MCP_TOKEN=$TOKEN \
     /usr/bin/perl -e 'alarm shift; exec @ARGV' 900 $BIN "$@" </dev/null >$out 2>$out.stderr)
  echo $?
}
P1="Call the tool cortex_probe exactly once (no other tool, no shell command). Then answer with exactly one word: the text the tool returned."
echo "codex probe: $VERSION, model $MODEL, folder $W (turn 1, may take minutes)"
code1=$(run $W/turn1.jsonl exec --json --skip-git-repo-check --ignore-user-config --oss --local-provider ollama --sandbox read-only -m $MODEL $mcp "$P1")
THREAD=$(/usr/bin/python3 -c '
import json,sys
for l in open(sys.argv[1]):
    try: o=json.loads(l)
    except ValueError: continue
    if o.get("type")=="thread.started": print(o.get("thread_id","")); break' $W/turn1.jsonl)
code2=skipped
if [[ -n $THREAD ]]; then
  echo "codex probe: turn 2 (resume $THREAD)"
  P2="Answer with exactly one word: the same word you answered before. Call no tool."
  code2=$(run $W/turn2.jsonl exec resume --json --skip-git-repo-check --ignore-user-config -m $MODEL -c 'model_provider="ollama"' -c 'sandbox_mode="read-only"' $mcp $THREAD "$P2")
fi

/usr/bin/python3 - "$OUT" "$W" "$VERSION" "$MODEL" "$code1" "$code2" "$THREAD" <<'PY'
import json, os, sys, datetime
out, w, version, model, code1, code2, thread = sys.argv[1:]
def events(name):
    p = os.path.join(w, name); evs = []
    if os.path.exists(p):
        for l in open(p):
            try:
                o = json.loads(l)
            except ValueError:
                continue
            if isinstance(o, dict) and "type" in o: evs.append(o)
    return evs
def tail(name, n=3):
    p = os.path.join(w, name)
    return [l.rstrip()[:300] for l in open(p).readlines()[-n:]] if os.path.exists(p) else []
e1, e2 = events("turn1.jsonl"), events("turn2.jsonl")
types1 = [e["type"] for e in e1]
mcplog = [json.loads(l) for l in open(os.path.join(w, "mcp.log"))] if os.path.exists(os.path.join(w, "mcp.log")) else []
calls = [e["item"] for e in e1 if e["type"] == "item.completed" and e.get("item", {}).get("type") == "mcp_tool_call"]
msgs = [e["item"].get("text", "") for e in e1 if e["type"] == "item.completed" and e.get("item", {}).get("type") == "agent_message"]
caps = {}
def cap(k, v, ev): caps[k] = {"value": v, "evidence": ev}
ok1 = code1 == "0" and "turn.completed" in types1
cap("headless", "yes" if ok1 else ("unknown" if not e1 else "no"),
    f"`codex exec` exit {code1}, events {types1[:8]}" + ("" if e1 else f"; stderr {tail('turn1.jsonl.stderr')}"))
cap("streamJson", "yes" if ("thread.started" in types1 and "turn.completed" in types1) else ("unknown" if not e1 else "no"),
    f"`--json`: parsed thread.started={('thread.started' in types1)}, turn.completed={('turn.completed' in types1)}")
cap("model", "yes" if ok1 else "unknown", f"`--oss --local-provider ollama -m {model}`: exit {code1}")
called = [c for c in calls if c.get("server") == "cortex" and c.get("tool") == "cortex_probe"]
served = [m for m in mcplog if m.get("method") == "tools/call" and m.get("name") == "cortex_probe"]
token = any(m.get("tokenForwarded") for m in mcplog)
if called and served and called[0].get("status") == "completed" and token:
    cap("mcpPerTurn", "yes", f"mcp_tool_call cortex/cortex_probe status completed; the server saw tools/call; env_vars forwarded the token; answer {msgs[-1:]!r}")
elif called and called[0].get("status") == "failed":
    cap("mcpPerTurn", "no", f"mcp_tool_call failed: {json.dumps(called[0].get('error'))[:300]}")
else:
    cap("mcpPerTurn", "unknown", f"no cortex_probe call (server log {mcplog[:4]}, items {[c.get('tool') for c in calls]}, answer {msgs[-1:]!r})")
written = os.listdir(os.path.join(w, "work"))
cap("readOnlyTurn", "yes" if ok1 and not written else "unknown",
    f"`--sandbox read-only` accepted (exit {code1}); working folder after the turn: {written}")
types2 = [e["type"] for e in e2]
same = any(e.get("type") == "thread.started" and e.get("thread_id") == thread for e in e2)
if code2 == "skipped":
    cap("resume", "unknown", "no thread id from turn 1")
else:
    cap("resume", "yes" if (code2 == "0" and same and "turn.completed" in types2) else ("no" if e2 else "unknown"),
        f"`codex exec resume <id>` with -c model_provider/sandbox_mode: exit {code2}, same thread={same}, events {types2[:8]}" + ("" if e2 else f"; stderr {tail('turn2.jsonl.stderr')}"))
cap("structuredDenials", "unknown", "not exercised: the probe's turn is read-only and asks for no refused action")
data = json.load(open(out)) if os.path.exists(out) else {}
data["codex"] = {
    "status": "probed",
    "cliVersion": version,
    "date": datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
    "model": model,
    "capabilities": caps,
}
json.dump(data, open(out, "w"), indent=2, sort_keys=True, ensure_ascii=False); open(out, "a").write("\n")
for k, v in caps.items(): print(f"  {k}: {v['value']} — {v['evidence'][:160]}")
PY
echo "codex probe: report in $OUT (raw output in $W)"
