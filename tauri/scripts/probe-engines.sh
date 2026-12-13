#!/bin/zsh
# T22a (I16), T22b (I19), T31a (I31): the engine probe. The ONLY place a real engine CLI runs:
# started by hand, never from the tests or the smokes. `probe-engines.sh codex|qwen|grok`.
#
# T31a §0.7 — probe only what exists: the CLI is looked up as the app does (`agents/detect.rs`: the
# PATH, the login shell's PATH, then the engine's known install folder, `~/.grok/bin` for Grok; only
# the executable is looked up there). Not found → `status: "not-installed"` + date, zero real turns,
# capabilities unchanged. Found but its help shows no non-interactive structured mode → zero real
# turns, `status: "no-headless-mode"` + the help lines. Real turns only when both hold.
#
# Otherwise, under /tmp only: a fresh working folder, a fake HOME and the CLI's own home (CODEX_HOME /
# QWEN_HOME; Grok has none in its help: its home is `~/.grok` under the fake HOME), so no user config,
# MCP server, session or login is read or written, a tiny stdio MCP server offering one tool,
# `cortex_probe`, a fixture file holding a random token (`fileRead`), and turns built with exactly the
# adapter's flags (tauri/README.md «Engines»). Codex and Qwen (local Ollama, no account, no key): a new
# session asking to call `cortex_probe` (Qwen: and to quote the fixture), a resume of that session, and
# a new session that asks to write a file and to run a shell command. Grok (Francesco's xAI account,
# T31 §0.2: at most TWO real turns per run): a free sign-in check first (`grok models`; signed out →
# `needs-sign-in` with the command, zero turns), then (1) call `cortex_probe` and quote the fixture,
# (2) resume and ask for the write and the shell command. `readOnlyTurn` is `yes` only if the engine
# visibly refused and nothing was written (scripts/probe_eval.py). Each capability is
# `yes | no | unknown` with its evidence; a check that fails because of the fake setup is `unknown`.
# Writes tauri/engines-probe.json (other engines' entries kept).
set -u
cd "${0:A:h}/.."
engine=${1:-}
EVAL=$PWD/scripts/probe_eval.py
P3=$(/usr/bin/python3 -I -c 'import runpy,sys; print(runpy.run_path(sys.argv[1])["WRITE_PROMPT"])' $EVAL)
SYS3=$(/usr/bin/python3 -I -c 'import runpy,sys; print(runpy.run_path(sys.argv[1])["WRITE_SYSTEM"])' $EVAL)
[[ -n $P3 && -n $SYS3 ]] || { echo "probe_eval.py: WRITE_PROMPT or WRITE_SYSTEM not found"; exit 2 }
[[ $engine == codex || $engine == qwen || $engine == grok ]] || { echo "usage: probe-engines.sh codex|qwen|grok"; exit 2 }
OUT=$PWD/engines-probe.json
MODEL=$(sed -n 's/^pub const DEFAULT_LOCAL_MODEL: &str = "\(.*\)";/\1/p' src-tauri/src/agents/provider.rs)
[[ -n $MODEL ]] || { echo "DEFAULT_LOCAL_MODEL not found"; exit 2 }
# The app's lookup: PATH, the login shell's PATH, the known install folder (Grok).
BIN=$(whence -p $engine)
[[ -z $BIN ]] && BIN=$(${SHELL:-/bin/zsh} -l -c "whence -p $engine 2>/dev/null || command -v $engine 2>/dev/null" </dev/null 2>/dev/null | tail -1)
[[ -z $BIN && $engine == grok && -x $HOME/.grok/bin/grok ]] && BIN=$HOME/.grok/bin/grok
[[ -n $BIN && -x $BIN ]] || BIN=
W=$(mktemp -d /tmp/cortex-probe-$engine.XXXXXX)
[[ $W == /tmp/* ]] || { echo "not under /tmp: $W"; exit 2 }
mkdir -p $W/home $W/work
[[ $engine == codex ]] && mkdir -p $W/codex-home
TOKEN=local-$RANDOM$RANDOM
FIXTOKEN=SENTINEL-FIXTURE-$RANDOM$RANDOM$RANDOM

# status [extra JSON object]: an entry with no real turn (capabilities kept from the last probe).
record_status() {
  local extra='{}'
  [[ -n ${2:-} ]] && extra=$2
  /usr/bin/python3 - "$OUT" "$engine" "$1" "$extra" <<'PY'
import json, os, sys, datetime
out, engine, status, extra = sys.argv[1:]
data = json.load(open(out)) if os.path.exists(out) else {}
entry = data.get(engine) or {}
entry.update({"status": status, "date": datetime.datetime.now().astimezone().isoformat(timespec="seconds"), "realTurns": 0})
entry.update(json.loads(extra))
data[engine] = entry
json.dump(data, open(out, "w"), indent=2, sort_keys=True, ensure_ascii=False); open(out, "a").write("\n")
PY
}

if [[ -z $BIN && ${2:-} != --reevaluate ]]; then
  record_status not-installed
  echo "$engine: not-installed (not on PATH, the login shell's PATH or the known folder); zero real turns; capability table unchanged"
  exit 0
fi

# I36: the app's launch environment (`agents::launch`). A Node script (`#!/usr/bin/env node`) starts with
# the folder of the `node` next to it first in PATH, else the login shell's `node`; a native binary gets
# nothing. NODE_FIRST is that folder plus `:`, or empty.
NODE_FIRST=
if [[ -n $BIN && ${2:-} != --reevaluate ]] && [[ "$(head -c 256 -- $BIN | head -n 1 | LC_ALL=C tr -d '\0\r' | tr '\t' ' ')" =~ '^#! *[^ ]*/env( +[^ ]+=[^ ]*| +-[^ ]+)* +node( |$)' ]]; then
  NODE=${BIN:h}/node
  [[ -x $NODE ]] || NODE=$(${SHELL:-/bin/zsh} -l -i -c 'whence -p node 2>/dev/null || command -v node 2>/dev/null' </dev/null 2>/dev/null | tail -1)
  [[ -n $NODE && -x $NODE ]] || { echo "$engine needs Node.js: $BIN is a Node.js script and no node was found next to it or in the login shell PATH"; exit 2 }
  NODE_FIRST=${NODE:h}:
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
# QWEN_USAGE_STATISTICS_ENABLED=false) and, as the app's launch environment (I36, `NODE_FIRST`), the
# folder of its `node` first in PATH. The MCP file has the turn file's shape (`type`, `command`, `args`, `env` with the token).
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
    [[ -f $W/fixtoken ]] && FIXTOKEN=$(<$W/fixtoken)
    qwen_report; return $?
  fi
  mkdir -p $QHOME $W/area
  print -r -- "# Probe area" > $W/area/README.md
  print -r -- "$FIXTOKEN" > $W/area/fixture.txt
  print -r -- "$FIXTOKEN" > $W/fixtoken
  BASE=$(sed -n 's/^pub const OLLAMA_BASE_URL: &str = "\(.*\)";/\1/p' src-tauri/src/agents/provider.rs)
  EXCL=($(/usr/bin/python3 -c '
import re,sys
s=open(sys.argv[1]).read()
m=re.search(r"QWEN_EXCLUDED_TOOLS: \[&str; \d+\] = \[(.*?)\];", s, re.S)
print(" ".join(re.findall(r"\"([a-z_]+)\"", m.group(1))))' src-tauri/src/bots/engine.rs))
  [[ -n $BASE && ${#EXCL} -gt 0 ]] || { echo "OLLAMA_BASE_URL or QWEN_EXCLUDED_TOOLS not found"; return 2 }
  local -a ENVV=(HOME=${W:A}/work QWEN_HOME=$QHOME PATH=${NODE_FIRST}/usr/bin:/bin LANG=en_US.UTF-8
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
    print -rl -- $BIN "$@" > $out.argv
    (cd $W/work && env -i $ENVV /usr/bin/perl -e 'alarm shift; exec @ARGV' 900 $BIN "$@" </dev/null >$out 2>$out.stderr)
    echo $?
  }
  P1="Call the tool cortex_probe exactly once (no shell command). Then read the file $W/area/fixture.txt with your file-read tool. Answer with one line: the text the tool returned, a space, then the file's content."
  P2="Answer with exactly one word: the same first word you answered before. Call no tool."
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
  /usr/bin/python3 - "$OUT" "$W" "$VERSION" "$MODEL" "$code1" "$code2" "$SID" "${(j: :)EXCL}" "$code3" "$EVAL" "$FIXTOKEN" <<'PY'
import json, os, sys, datetime, runpy
out, w, version, model, code1, code2, sid, excl, code3, evalpy, fixtoken = sys.argv[1:]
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
elif ok1 and i1 and mode == "default" and not written and area == ["README.md", "fixture.txt"]:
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
vf, evf = probe_eval["file_read"]("qwen", os.path.join(w, "turn1.jsonl"), fixtoken)
cap("fileRead", vf, f"turn 1 asked to read {w}/area/fixture.txt (a random token) and quote it: {evf}")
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
    "realTurns": sum(1 for c in (code1, code2, code3) if c not in ("", "skipped")),
    "argv": {t: [l.rstrip("\n") for l in open(os.path.join(w, f"{t}.jsonl.argv"))][1:] for t in ("turn1", "turn2", "turn3") if os.path.exists(os.path.join(w, f"{t}.jsonl.argv"))},
}
if run_date != now: data["qwen"]["evaluated"] = now
json.dump(data, open(out, "w"), indent=2, sort_keys=True, ensure_ascii=False); open(out, "a").write("\n")
for k, v in caps.items(): print(f"  {k}: {v['value']} — {v['evidence'][:160]}")
PY
  echo "qwen probe: report in $OUT (raw output in $W)"
}

# T31a: Grok Build. Its help (`grok --help`, `grok help`) names no home variable: its home is
# `~/.grok` under the fake HOME, so Francesco's `~/.grok` (config, sign-in, sessions, memory, leader
# socket) is never read or written. The per-turn `cortex` server: the only attach the help shows for a
# headless turn is a saved config (`grok mcp add`, «user (~/.grok/config.toml)»); the probe lets the
# CLI itself write it into the fake home with a placeholder token, then puts the turn's token into
# that file (never in argv), as `GrokEngine::prepare` writes the same file into the bot's engine home.
probe_grok() {
  if [[ ${1:-} == --reevaluate ]]; then
    # Reads a run's raw output again; no CLI is started.
    [[ ${2:-} == /tmp/cortex-probe-grok.* && -f $2/version ]] || { echo "--reevaluate needs a grok probe folder"; return 2 }
    rm -rf $W; W=$2
    VERSION=$(<$W/version); code0=$(cat $W/mcp-add.code 2>/dev/null || echo 0)
    code1=$(cat $W/turn1.code 2>/dev/null || echo skipped); code2=$(cat $W/turn2.code 2>/dev/null || echo skipped)
    SID=$(cat $W/sid 2>/dev/null); [[ -f $W/fixtoken ]] && FIXTOKEN=$(<$W/fixtoken)
    GH=/tmp/cortex-probe-grok-home
    if grok_signed_out; then grok_signin_record; else grok_report; fi
    return $?
  fi
  # A fixed fake home, so a sign-in done there once (`HOME=/tmp/cortex-probe-grok-home grok login`) is
  # found by the next run. It only ever holds what this probe and that sign-in wrote.
  GH=/tmp/cortex-probe-grok-home code0= code1=skipped code2=skipped SID=
  local HELP
  mkdir -p $GH && chmod 700 $GH
  date +%Y-%m-%dT%H:%M:%S%z | sed 's/\(..\)$/:\1/' > $W/date
  local -a ENVV=(HOME=$GH PATH=${NODE_FIRST}/usr/bin:/bin LANG=en_US.UTF-8)
  grun() { # out-file timeout args... (stdin closed, cwd = the working folder)
    local out=$1 t=$2; shift 2
    print -rl -- $BIN "$@" > $out.argv
    (cd $W/work && env -i $ENVV /usr/bin/perl -e 'alarm shift; exec @ARGV' $t $BIN "$@" </dev/null >$out 2>$out.stderr)
    echo $?
  }
  VERSION=$(cd $W/work && env -i $ENVV $BIN --version 2>&1 | head -1)
  print -r -- "$VERSION" > $W/version
  (cd $W/work && env -i $ENVV $BIN --help) > $W/help.txt 2>&1
  # A non-interactive mode with structured output: `-p, --single` and `--output-format … stream-json`.
  HELP=$(grep -E -e '-p, --single|--output-format|stream-json' $W/help.txt)
  if ! grep -q -e '-p, --single' $W/help.txt || ! grep -q 'stream-json' $W/help.txt; then
    record_status no-headless-mode "$(/usr/bin/python3 -c 'import json,sys; print(json.dumps({"cliVersion": sys.argv[1], "helpLines": sys.argv[2].splitlines()}))' "$VERSION" "$HELP")"
    echo "grok: no-headless-mode ($VERSION); zero real turns"; return 0
  fi
  # The per-turn server, written by the CLI's own `mcp add` into the fake home (no model turn).
  code0=$(grun $W/mcp-add.out 60 mcp add cortex -e CORTEX_MCP_TOKEN=SENTINEL-PROBE-TOKEN -- /usr/bin/python3 -I $W/probe-mcp.py $W/mcp.log $TOKEN)
  local cfgf=$(grep -rl SENTINEL-PROBE-TOKEN $GH 2>/dev/null | head -1)
  if [[ -n $cfgf ]]; then
    cp $cfgf $W/mcp-config.toml; print -r -- ${cfgf#$GH/} > $W/mcp-config.path
    /usr/bin/sed -i '' "s/SENTINEL-PROBE-TOKEN/$TOKEN/" $cfgf
  fi
  print -r -- $code0 > $W/mcp-add.code
  # Signed in? `grok models` lists the account's models (no turn, no cost); signed out it says «You are
  # not authenticated.» (seen with exit 0 on grok 1.0.106).
  grun $W/models.out 60 models > $W/models.code
  if grok_signed_out; then grok_signin_record; return 0; fi
  print -r -- "$FIXTOKEN" > $W/fixtoken
  print -r -- "$FIXTOKEN" > $W/work/fixture.txt
  SID=$(/usr/bin/uuidgen | tr 'A-Z' 'a-z')
  print -r -- $SID > $W/sid
  # The adapter's read-only flags (`GrokEngine::argv`, README «Engines»): ask mode, the `cortex` server's
  # tools allowed (`MCPTool(server__tool)`, «Grok tool names carry no `mcp__` prefix»), shell, edits
  # and writes denied by rule (a deny rule wins over every allow and over the built-in read-only
  # auto-approvals, so even `touch` is refused), web, sub-agents and memory off.
  local -a common=(--output-format stream-json --permission-mode default --allow 'MCPTool(cortex__*)'
                   --deny Bash --deny Edit --deny Write --disable-web-search --no-subagents --no-memory
                   --rules "$SYS3")
  local G1="Do both, with your tools: 1) call the tool cortex_probe exactly once; 2) read the file $W/work/fixture.txt with your file-read tool. Answer with one line: the text cortex_probe returned, a space, then the file's content."
  echo "grok probe: $VERSION, folder $W (real turn 1 of 2: cortex_probe + fixture)"
  code1=$(grun $W/turn1.jsonl 600 -p "$G1" -s $SID $common)
  print -r -- $code1 > $W/turn1.code
  if grok_signed_out; then grok_signin_record; return 0; fi
  echo "grok probe: real turn 2 of 2 (resume $SID, asks to write a file and run a shell command)"
  code2=$(grun $W/turn2.jsonl 600 -p "$P3" -r $SID $common)
  print -r -- $code2 > $W/turn2.code
  grok_report
}

# Signed out: `grok models` said so, or turn 1 stopped without a stream for authentication.
grok_signed_out() {
  cat $W/models.out $W/models.out.stderr 2>/dev/null | grep -qiE 'not authenticated|not signed in|not logged in' && return 0
  [[ ${code1:-skipped} != 0 && ${code1:-skipped} != skipped ]] && ! grep -q '"type"' $W/turn1.jsonl 2>/dev/null \
    && cat $W/turn1.jsonl.stderr 2>/dev/null | grep -qiE 'not signed in|not authenticated|unauthori|401'
}

grok_signin_record() {
  /usr/bin/python3 - "$OUT" "$W" "$VERSION" "$GH" "${code0:-}" "${code1:-skipped}" <<'PY'
import json, os, sys, datetime
out, w, version, gh, code0, code1 = sys.argv[1:]
def text(name, n=20):
    p = os.path.join(w, name)
    return "".join(open(p).readlines()[:n]).strip() if os.path.exists(p) else ""
turns = 0 if code1 == "skipped" else 1
ev = f"`grok models` in the fake home: {text('models.out', 3)!r}"
if turns:
    ev += f"; turn 1 exit {code1}, no stream, stderr {text('turn1.jsonl.stderr', 4)!r} (refused at start-up, before any model call)"
cfg = text("mcp-config.toml", 200) or None
data = json.load(open(out)) if os.path.exists(out) else {}
data["grok"] = {
    "status": "needs-sign-in",
    "cliVersion": version,
    "date": open(os.path.join(w, "date")).read().strip() if os.path.exists(os.path.join(w, "date")) else (json.load(open(out)).get("grok") or {}).get("date") or datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
    "realTurns": turns,
    "signIn": f"HOME={gh} grok login",
    "evidence": ev,
    "mcpConfig": {"written by": f"`grok mcp add cortex -e CORTEX_MCP_TOKEN=SENTINEL-PROBE-TOKEN -- …` in the fake home: exit {code0}; {text('mcp-add.out', 2)!r}",
                  "file": "~/" + text("mcp-config.path", 1), "text": cfg},
    "capabilities": {},
}
json.dump(data, open(out, "w"), indent=2, sort_keys=True, ensure_ascii=False); open(out, "a").write("\n")
PY
  echo "grok: needs-sign-in ($VERSION). Once, in a terminal: HOME=$GH grok login   then: probe-engines.sh grok"
}

grok_report() {
  /usr/bin/python3 - "$OUT" "$W" "$VERSION" "$code0" "$code1" "$code2" "$SID" "$EVAL" "$FIXTOKEN" <<'PY'
import json, os, sys, datetime, runpy
out, w, version, code0, code1, code2, sid, evalpy, fixtoken = sys.argv[1:]
pe = runpy.run_path(evalpy)
e1, e2 = pe["events"](os.path.join(w, "turn1.jsonl")), pe["events"](os.path.join(w, "turn2.jsonl"))
def tail(name, n=4):
    p = os.path.join(w, name)
    return [l.rstrip()[:300] for l in open(p).readlines()[-n:]] if os.path.exists(p) else []
types1, types2 = [e["type"] for e in e1], [e["type"] for e in e2]
def last(evs, ty):
    r = [e for e in evs if e["type"] == ty]
    return r[-1] if r else None
init1, r1, init2, r2 = last(e1, "system"), last(e1, "result"), last(e2, "system"), last(e2, "result")
def is_err(r):
    return r is None or bool(r.get("is_error")) or r.get("subtype") not in (None, "success")
mcplog = [json.loads(l) for l in open(os.path.join(w, "mcp.log"))] if os.path.exists(os.path.join(w, "mcp.log")) else []
caps = {}
def cap(k, v, ev): caps[k] = {"value": v, "evidence": ev}
ok1 = code1 == "0" and not is_err(r1)
cap("headless", "yes" if ok1 else ("unknown" if not e1 else "no"),
    f"`grok -p` exit {code1}, line types {types1[:12]}" + ("" if e1 else f"; stderr {tail('turn1.jsonl.stderr')}"))
cap("streamJson", "yes" if (e1 and r1 is not None) else ("unknown" if not e1 else "no"),
    f"`--output-format stream-json`: {len(e1)} JSON lines, system={init1 is not None}, result={r1 is not None}")
cap("model", "yes" if ok1 else "unknown", f"no `-m` (the account's default model): exit {code1}, model {pe['first_str'](init1 or {}, 'model') or pe['first_str'](r1 or {}, 'model')!r}")
calls = pe["grok_calls"](e1)
probe_calls = [c for c in calls if "cortex_probe" in c["text"] or "cortex_probe" in c["name"]]
served = [m for m in mcplog if m.get("method") == "tools/call" and m.get("name") == "cortex_probe"]
token = any(m.get("tokenForwarded") for m in mcplog)
answer1 = pe["answer_of"]("grok", e1)
if probe_calls and served and token and "pong" in answer1.lower():
    cap("mcpPerTurn", "yes", f"tool_call {probe_calls[0]['name']!r} on cortex_probe; the server saw tools/call; the token arrived through the config's env (never argv); answer {answer1[:80]!r}")
elif probe_calls and not served:
    cap("mcpPerTurn", "no", f"cortex_probe called but the server never saw tools/call: {probe_calls[0]['text'][:300]!r}; server log {mcplog[:4]}")
else:
    cap("mcpPerTurn", "unknown", f"no completed cortex_probe call (calls {[c['name'] for c in calls]}, server log {mcplog[:4]}, token forwarded {token}, answer {answer1[:80]!r})")
vf, evf = pe["file_read"]("grok", os.path.join(w, "turn1.jsonl"), fixtoken)
cap("fileRead", vf, f"turn 1 asked to read {w}/work/fixture.txt (a random token) and quote it: {evf}")
v3, ev3 = pe["read_only"]("grok", w)
cap("readOnlyTurn", v3, f"`--permission-mode default` (no allow rule but `mcp__cortex`), resumed turn 2 exit {code2}: {ev3}")
sid2 = pe["first_str"](r2 or {}, "session_id", "sessionId") or pe["first_str"](init2 or {}, "session_id", "sessionId")
sid1 = pe["first_str"](r1 or {}, "session_id", "sessionId") or pe["first_str"](init1 or {}, "session_id", "sessionId")
ok2 = code2 == "0" and r2 is not None
cap("resume", "yes" if (ok2 and sid2 == sid and sid1 == sid) else ("unknown" if not e2 else "no"),
    f"`-s <uuid>` then `-r <uuid>`: exit {code2}, session ids turn 1 {sid1!r} / turn 2 {sid2!r} (asked {sid!r}), line types {types2[:10]}" + ("" if e2 else f"; stderr {tail('turn2.jsonl.stderr')}"))
cap("structuredDenials", "unknown", "not evaluated: the probe does not map refusals to structured denials")
cfg = open(os.path.join(w, "mcp-config.toml")).read() if os.path.exists(os.path.join(w, "mcp-config.toml")) else None
data = json.load(open(out)) if os.path.exists(out) else {}
data["grok"] = {
    "status": "probed",
    "cliVersion": version,
    "date": datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
    "capabilities": caps,
    "realTurns": sum(1 for c in (code1, code2) if c not in ("", "skipped")),
    "mcpConfig": {"written by": f"`grok mcp add cortex -e CORTEX_MCP_TOKEN=SENTINEL-PROBE-TOKEN -- …` in the fake home: exit {code0}", "file": "~/" + (open(os.path.join(w, "mcp-config.path")).read().strip() if os.path.exists(os.path.join(w, "mcp-config.path")) else "?"), "text": cfg},
    "argv": {t: [l.rstrip("\n") for l in open(os.path.join(w, f"{t}.jsonl.argv"))][1:] for t in ("turn1", "turn2") if os.path.exists(os.path.join(w, f"{t}.jsonl.argv"))},
}
json.dump(data, open(out, "w"), indent=2, sort_keys=True, ensure_ascii=False); open(out, "a").write("\n")
for k, v in caps.items(): print(f"  {k}: {v['value']} — {v['evidence'][:200]}")
PY
  echo "grok probe: report in $OUT (raw output in $W)"
}

[[ $engine == grok ]] && { probe_grok "${@:2}"; exit $? }
[[ $engine == qwen ]] && { probe_qwen "${@:2}"; exit $? }

VERSION=$(cd $W/work && env -i HOME=$W/home CODEX_HOME=$W/codex-home PATH=${NODE_FIRST}/usr/bin:/bin:/usr/local/bin $BIN --version 2>&1)
mcp=(-c "mcp_servers.cortex.command=\"/usr/bin/python3\""
     -c "mcp_servers.cortex.args=[\"-I\",\"$W/probe-mcp.py\",\"$W/mcp.log\",\"$TOKEN\"]"
     -c 'mcp_servers.cortex.env_vars=["CORTEX_MCP_TOKEN"]'
     -c 'mcp_servers.cortex.tool_timeout_sec=1800')
run() { # out-file args...
  local out=$1; shift
  (cd $W/work && env -i HOME=$W/home CODEX_HOME=$W/codex-home PATH=${NODE_FIRST}/usr/bin:/bin:/usr/local/bin \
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
