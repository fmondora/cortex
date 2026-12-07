#!/bin/zsh
# T18b smoke: MCP registry, secret in the secret store, one bot's MCP scope, call log. /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t18b, fake HOME in /tmp, an area folder in /tmp, two bots
# («Alpha», «Beta») enabled on it as they were before T18b (no registry file yet), a fake MCP server
# script in /tmp, the FILE secret backend in /tmp (never the Keychain), the fake Claude in `mcp_ext`.
# The app adds an MCP server with a secret, tests it, grants it to Alpha only and runs both bots.
# Checks: the line {"smoke":"ok","added":true,"tested":true,"tools":<n>,"grantedA":true,
# "grantedB":false,"secretLeaks":0,"logged":<n>}, exit 0 under 60 s; outside: the secret is in the
# secret file only (not in the data folder, the argv log, the MCP config copies, stderr), the MCP
# server got it in its environment, the registry file records the migration of both bots, the call
# log has no arguments or results, no process left.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=$PWD/src-tauri/tests/fixtures/fake-claude
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=7D3E1A52-6B4C-4F8D-9E0A-1B2C3D4E5F60
BOT_A=B07B07B0-1111-4222-8333-944455566601
BOT_B=B07B07B0-1111-4222-8333-944455566602
D=/tmp/cortex-tauri-t18b
H=/tmp/cortex-tauri-t18b-home
P=/tmp/cortex-tauri-t18b-project
MCP=/tmp/cortex-tauri-t18b-mcp.py
MARK=/tmp/cortex-tauri-t18b-mcp-env
SECRETS=/tmp/cortex-tauri-t18b-secrets.json
ARGV=/tmp/cortex-tauri-t18b-argv.log
COPY=/tmp/cortex-tauri-t18b-mcp-copy
ERR=/tmp/cortex-tauri-t18b.stderr
rm -rf $D $H $P $MCP $MARK $SECRETS $ARGV $ARGV.lock $COPY $COPY.env && mkdir -p $D $H $P

print -r -- $'# Docs\n\nThe area of the smoke.' > $P/README.md
# The fake MCP server: says whether API_KEY reached it (its length, never the value), two tools,
# one read-only.
cat > $MCP <<PY
import json, os, sys, pathlib
key = os.environ.get("API_KEY", "")
with open("$MARK", "a") as f:
    f.write(f"API_KEY {len(key)}\n")
for line in sys.stdin:
    msg = json.loads(line)
    if msg.get("method") == "initialize":
        print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}}, "serverInfo": {"name": "fake-docs"}}}), flush=True)
    elif msg.get("method") == "tools/list":
        tools = [{"name": "search", "annotations": {"readOnlyHint": True}}, {"name": "write"}]
        print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": {"tools": tools}}), flush=True)
PY

cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-07T09:15:00Z",
      "id" : "$PID",
      "name" : "docs",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON

bot() { # id folder name
  local B=$D/bots/$2
  mkdir -p $B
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
  "id" : "$1",
  "memoryMode" : "propose",
  "name" : "$3",
  "paused" : false,
  "permissionMode" : "ask",
  "pinned" : false,
  "role" : "Looks things up.",
  "symbol" : "eye",
  "triggers" : { "chat" : true, "schedules" : [ ] },
  "version" : 1
}
JSON
  print -r -- "# $3"$'\n\nYou look things up.' > $B/SOUL.md
}
bot $BOT_A alpha Alpha
bot $BOT_B beta Beta
fixture=($D/projects.json $D/bots/alpha/bot.json $D/bots/beta/bot.json $P/README.md $MCP)
sum_before=$(shasum $fixture)

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
: > $ERR
t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE \
  CORTEX_SECRET_BACKEND=file:$SECRETS \
  FAKE_CLAUDE_SCENARIO=mcp_ext FAKE_CLAUDE_LOG=$ARGV FAKE_CLAUDE_MCP_COPY=$COPY \
  FAKE_CLAUDE_MCP_TOOLS=mcp__fake-docs__search \
  CORTEX_SMOKE=mcp-registry $BIN 2>>$ERR)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "mcp-registry: $line"
echo "mcp-registry: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line =~ '^\{"smoke":"ok","added":true,"tested":true,"tools":[0-9]+,"grantedA":true,"grantedB":false,"secretLeaks":0,"logged":[0-9]+\}$' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

# Outside: the secret is only in the secret file.
secret=$(/usr/bin/python3 -I -c 'import json,sys; v=list(json.load(open(sys.argv[1])).values()); print(v[0] if len(v)==1 else "")' $SECRETS 2>/dev/null)
if [[ -z $secret ]]; then
  echo "  FAILED: no single secret in $SECRETS"; fail=1
else
  leaks=$(grep -rlF -- "$secret" $D $ARGV $COPY $COPY.env $ERR $MARK $H 2>/dev/null)
  [[ -z $leaks ]] || { echo "  FAILED: the secret is in: $leaks"; fail=1 }
  print -r -- "$out" | grep -qF -- "$secret" && { echo "  FAILED: the secret is in the app's output"; fail=1 }
  # The MCP server got it (test connection and Alpha's turn are the only starts that pass it).
  grep -q "^API_KEY ${#secret}\$" $MARK 2>/dev/null || { echo "  FAILED: the MCP server did not get the secret in its environment"; fail=1 }
fi
# Alpha's turn: the placeholder set in the agent's environment; Beta's turn: no fake-docs server.
grep -q 'CORTEX_MCP_V[0-9]* set' $COPY.env 2>/dev/null || { echo "  FAILED: no placeholder value in Alpha's environment"; fail=1 }
grep -q 'CORTEX_MCP_V[0-9]* unset' $COPY.env 2>/dev/null && { echo "  FAILED: a placeholder without value"; fail=1 }
[[ $(grep -c '"fake-docs"' $COPY 2>/dev/null) == 1 ]] || { echo "  FAILED: fake-docs should be in exactly one turn's config"; fail=1 }
# Migration: both pre-T18b bots recorded with nothing granted by default.
/usr/bin/python3 -I - $D/mcp-registry.json $BOT_A $BOT_B <<'PY' || { echo "  FAILED: registry file"; fail=1 }
import json, sys
r = json.load(open(sys.argv[1]))
a, b = r["agents"]["bot:" + sys.argv[2]], r["agents"]["bot:" + sys.argv[3]]
assert a["allAreaMcps"] is False and b["allAreaMcps"] is False, "migration widened a bot"
assert any(g.get("enabled") for g in a.get("grants", {}).values()), "Alpha not granted"
assert not any(g.get("enabled") for g in b.get("grants", {}).values()), "Beta granted"
PY
# The call log: Alpha's call, never arguments or results.
grep -q '"agentKind":"bot"' $D/mcp-log.jsonl 2>/dev/null || { echo "  FAILED: no call logged"; fail=1 }
grep -rlE 'ARGUMENT-NOT-LOGGED|RESULT-NOT-LOGGED' $D/mcp-log.jsonl $D/mcp-registry.json 2>/dev/null && { echo "  FAILED: arguments or results in the call log"; fail=1 }
[[ $(shasum $fixture) == $sum_before ]] || { echo "  FAILED: a fixture file changed"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
left=$( (pgrep -f "$D"; pgrep -f "$MCP") | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left"; fail=1 }
(( fail == 0 )) && echo 't18b: ok' || echo 't18b: FAILED'
exit $fail
