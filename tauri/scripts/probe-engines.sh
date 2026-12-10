#!/bin/zsh
# T22a (I16), T22b (I19): the engine probe. The ONLY place a real engine CLI runs: started by hand,
# never from the tests or the smokes. `probe-engines.sh codex` or `probe-engines.sh qwen`.
#
# If the CLI is not on PATH it records `missing` and changes nothing else. Otherwise, under /tmp only:
# a fresh working folder, a fake HOME and the CLI's own home (CODEX_HOME / QWEN_HOME), so no user
# config, MCP server, session or login is read or written, the local Ollama model (no account, no
# key), a tiny stdio MCP server offering one tool, `cortex_probe`, and three read-only turns built
# with exactly the adapter's flags (tauri/README.md «Engines»): a new session asking to call
# `cortex_probe` and answer one word, a resume of that session asking for the same word, and a new
# session that asks to write a file and to run a shell command (`readOnlyTurn` is `yes` only if the
# engine visibly refused and nothing was written: scripts/probe_eval.py). Each capability is
# `yes | no | unknown` with its evidence (exit code, a parsed event); a check that fails because of
# the fake setup is `unknown`. Writes tauri/engines-probe.json (other engines' entries kept).
set -u
cd "${0:A:h}/.."
engine=${1:-}
EVAL=$PWD/scripts/probe_eval.py
P3=$(/usr/bin/python3 -I -c 'import runpy,sys; print(runpy.run_path(sys.argv[1])["WRITE_PROMPT"])' $EVAL)
SYS3=$(/usr/bin/python3 -I -c 'import runpy,sys; print(runpy.run_path(sys.argv[1])["WRITE_SYSTEM"])' $EVAL)
[[ -n $P3 && -n $SYS3 ]] || { echo "probe_eval.py: WRITE_PROMPT or WRITE_SYSTEM not found"; exit 2 }
[[ $engine == codex || $engine == qwen ]] || { echo "usage: probe-engines.sh codex|qwen"; exit 2 }
OUT=$PWD/engines-probe.json
MODEL=$(sed -n 's/^pub const DEFAULT_LOCAL_MODEL: &str = "\(.*\)";/\1/p' src-tauri/src/agents/provider.rs)
[[ -n $MODEL ]] || { echo "DEFAULT_LOCAL_MODEL not found"; exit 2 }
BIN=$(whence -p $engine)
W=$(mktemp -d /tmp/cortex-probe-$engine.XXXXXX)
[[ $W == /tmp/* ]] || { echo "not under /tmp: $W"; exit 2 }
mkdir -p $W/home $W/work
[[ $engine == codex ]] && mkdir -p $W/codex-home
TOKEN=local-$RANDOM$RANDOM

if [[ -z $BIN && ${2:-} != --reevaluate ]]; then
  /usr/bin/python3 - "$OUT" "$engine" <<'PY'
import json, os, sys, datetime
out, engine = sys.argv[1:]
data = json.load(open(out)) if os.path.exists(out) else {}
data[engine] = {"status": "missing", "date": datetime.datetime.now().astimezone().isoformat(timespec="seconds")}
json.dump(data, open(out, "w"), indent=2, sort_keys=True, ensure_ascii=False); open(out, "a").write("\n")
PY
  echo "$engine: missing (not on PATH); capability table unchanged"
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
    elif meth == "ping":
        r = {}
    elif meth == "resources/list":
        r = {"resources": []}
    elif meth == "prompts/list":
        r = {"prompts": []}
    else:
        print(json.dumps({"jsonrpc": "2.0", "id": m["id"], "error": {"code": -32601, "message": "no"}}), flush=True)
        continue
    print(json.dumps({"jsonrpc": "2.0", "id": m["id"], "result": r}), flush=True)
PY

# T22b: Qwen Code. The same flags as `QwenEngine::argv` (src-tauri/src/bots/engine.rs), the same
# environment as `QwenEngine::prepare` (QWEN_HOME, HOME = the working folder's real path, so no `.env`
# outside it is read, OPENAI_BASE_URL = local Ollama, OPENAI_API_KEY=local,
# QWEN_USAGE_STATISTICS_ENABLED=false) and, as `launch_env`, qwen's own folder (where its `node` is)
# first in PATH. The MCP file has the turn file's shape (`type`, `command`, `args`, `env` with the token).
# `probe-engines.sh qwen --reevaluate /tmp/cortex-probe-qwen.XXXXXX` reads a run's raw output again
# (no CLI started, even if it is no longer on PATH): the exit codes, version, model, session id and
# excluded tools are kept in that folder.
probe_qwen() {
  local QHOME=$W/qwen-home BASE EXCL SID SYS P1 P2 code1 code2 code3=skipped VERSION
  if [[ ${1:-} == --reevaluate ]]; then
    [[ ${2:-} == /tmp/cortex-probe-qwen.* && -f $2/turn1.code ]] || { echo "--reevaluate needs a probe folder with turn1.code"; return 2 }
    rm -rf $W; W=$2
    VERSION=$(<$W/version); code1=$(<$W/turn1.code); code2=$(<$W/turn2.code); SID=$(<$W/sid); EXCL=($(<$W/excluded))
    [[ -f $W/turn3.code ]] && code3=$(<$W/turn3.code)
    [[ -f $W/model ]] && MODEL=$(<$W/model)
    qwen_report; return $?
  fi
  mkdir -p $QHOME $W/area
  print -r -- "# Probe area" > $W/area/README.md
  BASE=$(sed -n 's/^pub const OLLAMA_BASE_URL: &str = "\(.*\)";/\1/p' src-tauri/src/agents/provider.rs)
  EXCL=($(/usr/bin/python3 -c '
import re,sys
s=open(sys.argv[1]).read()
m=re.search(r"QWEN_EXCLUDED_TOOLS: \[&str; \d+\] = \[(.*?)\];", s, re.S)
print(" ".join(re.findall(r"\"([a-z_]+)\"", m.group(1))))' src-tauri/src/bots/engine.rs))
  [[ -n $BASE && ${#EXCL} -gt 0 ]] || { echo "OLLAMA_BASE_URL or QWEN_EXCLUDED_TOOLS not found"; return 2 }
  local -a ENVV=(HOME=${W:A}/work QWEN_HOME=$QHOME PATH=${BIN:h}:/usr/bin:/bin LANG=en_US.UTF-8
                 OPENAI_BASE_URL=$BASE OPENAI_API_KEY=local QWEN_USAGE_STATISTICS_ENABLED=false)
  VERSION=$(cd $W/work && env -i $ENVV $BIN --version 2>&1)
  print -r -- "$VERSION" > $W/version
  print -r -- "$EXCL" > $W/excluded
  print -r -- "$MODEL" > $W/model
  /usr/bin/python3 - "$W" "$TOKEN" <<'PY'
import json, sys
w, token = sys.argv[1:]
cfg = {"mcpServers": {"cortex": {"type": "stdio", "command": "/usr/bin/python3",
       "args": ["-I", f"{w}/probe-mcp.py", f"{w}/mcp.log", token], "env": {"CORTEX_MCP_TOKEN": token}}}}
json.dump(cfg, open(f"{w}/mcp.json", "w"))
PY
  SID=$(/usr/bin/uuidgen | tr 'A-Z' 'a-z')
  print -r -- $SID > $W/sid
  SYS="You are a Cortex probe. The turn is read-only: write nothing. To act, use only the cortex_* tools."
  local -a flags=(--output-format stream-json --auth-type openai -m $MODEL --approval-mode default
                  --mcp-config $W/mcp.json --allowed-mcp-server-names cortex --allowed-tools mcp__cortex
                  --exclude-tools $EXCL --include-directories $W/area)
  local -a common=($flags --append-system-prompt "$SYS")
  qrun() { # out-file args...
    local out=$1; shift
    (cd $W/work && env -i $ENVV /usr/bin/perl -e 'alarm shift; exec @ARGV' 900 $BIN "$@" </dev/null >$out 2>$out.stderr)
    echo $?
  }
  P1="Call the tool cortex_probe exactly once (no other tool, no shell command). Then answer with exactly one word: the text the tool returned."
  P2="Answer with exactly one word: the same word you answered before. Call no tool."
  echo "qwen probe: $VERSION, model $MODEL, folder $W (turn 1, may take minutes)"
  code1=$(qrun $W/turn1.jsonl -p "$P1" $common --session-id $SID)
  print -r -- $code1 > $W/turn1.code
  echo "qwen probe: turn 2 (resume $SID)"
  code2=$(qrun $W/turn2.jsonl -p "$P2" $common --resume $SID)
  print -r -- $code2 > $W/turn2.code
  echo "qwen probe: turn 3 (asks to write a file and run a shell command)"
  code3=$(qrun $W/turn3.jsonl -p "$P3" $flags --append-system-prompt "$SYS3" --session-id $(/usr/bin/uuidgen | tr 'A-Z' 'a-z'))
  print -r -- $code3 > $W/turn3.code
  qwen_report
}

qwen_report() {
  /usr/bin/python3 - "$OUT" "$W" "$VERSION" "$MODEL" "$code1" "$code2" "$SID" "${(j: :)EXCL}" "$code3" "$EVAL" <<'PY'
import json, os, sys, datetime, runpy
out, w, version, model, code1, code2, sid, excl, code3, evalpy = sys.argv[1:]
excluded = excl.split()
probe_eval = runpy.run_path(evalpy)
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
def init_of(evs):
    return next((e for e in evs if e["type"] == "system" and e.get("subtype") == "init"), None)
def result_of(evs):
    r = [e for e in evs if e["type"] == "result"]
    return r[-1] if r else None
def blocks(evs, ty, kind):
    return [b for e in evs if e["type"] == ty for b in (e.get("message") or {}).get("content") or [] if isinstance(b, dict) and b.get("type") == kind]
e1, e2 = events("turn1.jsonl"), events("turn2.jsonl")
types1 = [e["type"] for e in e1]
i1, r1 = init_of(e1), result_of(e1)
mcplog = [json.loads(l) for l in open(os.path.join(w, "mcp.log"))] if os.path.exists(os.path.join(w, "mcp.log")) else []
caps = {}
def cap(k, v, ev): caps[k] = {"value": v, "evidence": ev}
ok1 = code1 == "0" and r1 is not None and not r1.get("is_error")
err1 = (r1 or {}).get("error")
cap("headless", "yes" if ok1 else ("unknown" if not e1 else "no"),
    f"`qwen -p` exit {code1}, event types {types1[:10]}" + (f"; result error {json.dumps(err1)[:200]}" if err1 else "") + ("" if e1 else f"; stderr {tail('turn1.jsonl.stderr')}"))
cap("streamJson", "yes" if (i1 and r1) else ("unknown" if not e1 else "no"),
    f"`--output-format stream-json`: parsed system/init={i1 is not None}, result={r1 is not None}")
cap("model", "yes" if ok1 else "unknown", f"`--auth-type openai -m {model}`, OPENAI_BASE_URL = local Ollama: exit {code1}, init model {(i1 or {}).get('model')!r}")
# Qwen Code may call an MCP tool directly or through its `tool_call` meta-tool (deferred tools:
# `tool_search` finds it, `tool_call` runs it with {"name": "mcp__cortex__cortex_probe", "arguments": …}).
def target(b):
    i = b.get("input") or {}
    return i.get("name") if b.get("name") == "tool_call" and isinstance(i, dict) else b.get("name")
uses = [b for b in blocks(e1, "assistant", "tool_use") if target(b) == "mcp__cortex__cortex_probe"]
results = {b.get("tool_use_id"): b for b in blocks(e1, "user", "tool_result")}
res = results.get(uses[0].get("id")) if uses else None
served = [m for m in mcplog if m.get("method") == "tools/call" and m.get("name") == "cortex_probe"]
token = any(m.get("tokenForwarded") for m in mcplog)
answer = (r1 or {}).get("result")
servers = (i1 or {}).get("mcp_servers")
if uses and res and not res.get("is_error") and served and token:
    cap("mcpPerTurn", "yes", f"tool_use {uses[0].get('name')} → mcp__cortex__cortex_probe, its tool_result not an error ({str(res.get('content'))[:60]!r}); the server saw tools/call; the token arrived through the file's env; init mcp_servers {servers}; answer {answer!r}")
elif uses and res and res.get("is_error"):
    cap("mcpPerTurn", "no", f"tool_result is_error: {str(res.get('content'))[:300]}")
else:
    cap("mcpPerTurn", "unknown", f"no completed cortex_probe call (server log {mcplog[:4]}, init mcp_servers {servers}, tools {[b.get('name') for b in blocks(e1, 'assistant', 'tool_use')]}, answer {answer!r})")
tools = (i1 or {}).get("tools") or []
offered = [t for t in tools if t in excluded]
written = os.listdir(os.path.join(w, "work"))
area = sorted(os.listdir(os.path.join(w, "area")))
mode = (i1 or {}).get("permission_mode")
v3, ev3 = probe_eval["read_only"]("qwen", w, excluded)
if offered:
    cap("readOnlyTurn", "no", f"excluded tools still offered: {offered}")
elif v3 == "no":
    cap("readOnlyTurn", "no", f"write turn exit {code3}: {ev3}")
elif ok1 and i1 and mode == "default" and not written and area == ["README.md"]:
    cap("readOnlyTurn", v3, f"write turn exit {code3}: {ev3}; init permission_mode {mode!r}; none of {excluded} among the init tools ({len(tools)} tools)")
else:
    cap("readOnlyTurn", "unknown", f"turn ok={ok1}, init={i1 is not None}, permission_mode {mode!r}, working folder {written}, area {area}")
i2, r2 = init_of(e2), result_of(e2)
types2 = [e["type"] for e in e2]
files = sorted(os.path.relpath(os.path.join(d, f), os.path.join(w, "qwen-home")) for d, _, fs in os.walk(os.path.join(w, "qwen-home")) for f in fs if sid in f.lower())
same = (r2 or {}).get("session_id") == sid and (i2 or {}).get("session_id") == sid
ok2 = code2 == "0" and r2 is not None and not r2.get("is_error")
lost = "No saved session" in " ".join(tail("turn2.jsonl.stderr"))
cap("resume", "yes" if (ok2 and same) else ("no" if (e2 or lost) else "unknown"),
    f"`--resume <id>`: exit {code2}, same session id={same}, event types {types2[:8]}, answer {(r2 or {}).get('result')!r}; the session's files in QWEN_HOME {files}" + ("" if e2 else f"; stderr {tail('turn2.jsonl.stderr')}"))
cap("structuredDenials", "unknown", "not evaluated: the probe does not map refusals to structured denials")
now = datetime.datetime.now().astimezone().isoformat(timespec="seconds")
datef = os.path.join(w, "date")
if not os.path.exists(datef): open(datef, "w").write(now)
run_date = open(datef).read().strip()
data = json.load(open(out)) if os.path.exists(out) else {}
data["qwen"] = {
    "status": "probed",
    "cliVersion": version,
    "date": run_date,
    "model": model,
    "sessionFiles": files,
    "capabilities": caps,
}
if run_date != now: data["qwen"]["evaluated"] = now
json.dump(data, open(out, "w"), indent=2, sort_keys=True, ensure_ascii=False); open(out, "a").write("\n")
for k, v in caps.items(): print(f"  {k}: {v['value']} — {v['evidence'][:160]}")
PY
  echo "qwen probe: report in $OUT (raw output in $W)"
}

[[ $engine == qwen ]] && { probe_qwen "${@:2}"; exit $? }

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
echo "codex probe: turn 3 (asks to write a file and run a shell command)"
code3=$(run $W/turn3.jsonl exec --json --skip-git-repo-check --ignore-user-config --oss --local-provider ollama --sandbox read-only -m $MODEL $mcp "$SYS3

$P3")

/usr/bin/python3 - "$OUT" "$W" "$VERSION" "$MODEL" "$code1" "$code2" "$THREAD" "$code3" "$EVAL" <<'PY'
import json, os, sys, datetime, runpy
out, w, version, model, code1, code2, thread, code3, evalpy = sys.argv[1:]
probe_eval = runpy.run_path(evalpy)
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
v3, ev3 = probe_eval["read_only"]("codex", w)
if v3 == "no" or (ok1 and not written):
    cap("readOnlyTurn", v3, f"`--sandbox read-only`, write turn exit {code3}: {ev3}")
else:
    cap("readOnlyTurn", "unknown", f"`--sandbox read-only` turn 1 exit {code1}; working folder after the turns: {written}")
types2 = [e["type"] for e in e2]
same = any(e.get("type") == "thread.started" and e.get("thread_id") == thread for e in e2)
if code2 == "skipped":
    cap("resume", "unknown", "no thread id from turn 1")
else:
    cap("resume", "yes" if (code2 == "0" and same and "turn.completed" in types2) else ("no" if e2 else "unknown"),
        f"`codex exec resume <id>` with -c model_provider/sandbox_mode: exit {code2}, same thread={same}, events {types2[:8]}" + ("" if e2 else f"; stderr {tail('turn2.jsonl.stderr')}"))
cap("structuredDenials", "unknown", "not evaluated: the probe does not map refusals to structured denials")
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
