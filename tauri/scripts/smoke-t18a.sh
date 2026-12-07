#!/bin/zsh
# T18a smoke: the Knowledge section's four source groups and read-only tabs. /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t18a, fake HOME in /tmp, an area folder in /tmp with three notes,
# a file and a `.mcp.json` pointing at a fake MCP server script in /tmp; a bot enabled on the area
# with SOUL.md, MEMORY.md and an instruction file; a chat and a Session of the area on disk.
# No agents, no `claude` (CORTEX_CLAUDE_BIN points nowhere).
# Checks: the line {"smoke":"ok","groups":4,...,"readOnlyTabs":true}, exit 0 under 60 s; outside:
# no fixture file changed, nothing new in the area folder, the fake MCP server never started.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=7D3E1A52-6B4C-4F8D-9E0A-1B2C3D4E5F60
BOT=B07B07B0-1111-4222-8333-944455566677
CHAT=C4A70000-1111-4222-8333-944455566677
SESSION=5E5510A0-1111-4222-8333-944455566677
D=/tmp/cortex-tauri-t18a
H=/tmp/cortex-tauri-t18a-home
P=/tmp/cortex-tauri-t18a-project
MCP=/tmp/cortex-tauri-t18a-mcp.py
MARK=/tmp/cortex-tauri-t18a-mcp-started
ERR=/tmp/cortex-tauri-t18a.stderr
rm -rf $D $H $P $MCP $MARK && mkdir -p $D $H $P/notes

# The area: notes, a file, an MCP server in .mcp.json.
print -r -- $'# Roadmap\n\nWhat comes next.' > $P/roadmap.md
print -r -- $'# Meeting notes\n\nDecisions of the week.' > $P/notes/meeting.md
print -r -- $'# Ideas\n\nSmall ones.' > $P/notes/ideas.md
print -r -- 'fn main() {}' > $P/main.rs
cat > $MCP <<PY
import json, sys, pathlib
pathlib.Path("$MARK").write_text("started")
for line in sys.stdin:
    msg = json.loads(line)
    if msg.get("method") == "initialize":
        print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": {"protocolVersion": "2025-06-18", "capabilities": {}, "serverInfo": {"name": "fake"}}}), flush=True)
    elif msg.get("method") == "tools/list":
        print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": {"tools": [{"name": "search"}]}}), flush=True)
PY
cat > $P/.mcp.json <<JSON
{ "mcpServers": { "fake": { "command": "/usr/bin/python3", "args": ["-I", "$MCP"] } } }
JSON

cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-07T09:15:00Z",
      "id" : "$PID",
      "name" : "knowledge",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON

# A bot enabled on the area, with its memories.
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
print -r -- $'# Reviewer\n\nYou read diffs calmly and ask questions.' > $B/SOUL.md
print -r -- $'# Memory of Reviewer\n\n- The build uses npm.' > $B/MEMORY.md
print -r -- $'# Checklist\n\n1. Read the diff.' > $B/istruzioni/checklist.md

# A chat of the area (file and index, as Swift writes them).
C=$D/conversations/$PID
mkdir -p $C
cat > $C/$CHAT.json <<JSON
{
  "conversation" : {
    "createdAt" : "2026-12-07T09:30:00Z",
    "id" : "$CHAT",
    "knownMCPServers" : [ ],
    "messages" : [
      { "date" : "2026-12-07T09:30:01Z", "id" : "00000000-0000-4000-8000-000000000010", "role" : "user", "status" : "complete", "text" : "How is the parser built?" },
      { "date" : "2026-12-07T09:30:02Z", "id" : "00000000-0000-4000-8000-000000000011", "role" : "assistant", "status" : "complete", "text" : "With a small hand-written lexer." }
    ],
    "mode" : "readOnly",
    "permissions" : { "bash" : "off", "bashRules" : [ ], "mcp" : "none", "mcpRules" : [ ], "projectServers" : false },
    "projectID" : "$PID",
    "sessionStarted" : false,
    "title" : "How is the parser built?",
    "updatedAt" : "2026-12-07T09:30:02Z",
    "workspace" : { }
  },
  "version" : 1
}
JSON
cat > $C/index.json <<JSON
{
  "chats" : [
    {
      "archived" : false,
      "createdAt" : "2026-12-07T09:30:00.000Z",
      "id" : "$CHAT",
      "knownMCPServers" : [ ],
      "lastTurn" : "complete",
      "mode" : "readOnly",
      "permissions" : { "bash" : "off", "bashRules" : [ ], "mcp" : "none", "mcpRules" : [ ], "projectServers" : false },
      "title" : "How is the parser built?",
      "updatedAt" : "2026-12-07T09:30:02.000Z",
      "workspace" : { }
    }
  ],
  "projectID" : "$PID",
  "version" : 1
}
JSON

# A merged Session of the area (no worktree to read).
cat > $D/sessions.json <<JSON
{
  "sessions" : [
    {
      "agent" : {
        "logPath" : "${D//\//\\/}\/logs\/$SESSION.log",
        "prompt" : "Refactor the parser",
        "provider" : "claude",
        "providerName" : "Claude Code",
        "turns" : [ { "endedAt" : "2026-12-07T08:05:00Z", "exitCode" : 0, "isFollowUp" : false, "prompt" : "Refactor the parser", "startedAt" : "2026-12-07T08:00:00Z" } ]
      },
      "baseBranch" : "main",
      "branch" : "cortex\/refactor-the-parser",
      "completedAt" : "2026-12-07T08:10:00Z",
      "createdAt" : "2026-12-07T08:00:00Z",
      "id" : "$SESSION",
      "mergeCommit" : "abc1234",
      "projectID" : "$PID",
      "repositoryPath" : "${P//\//\\/}",
      "slug" : "refactor-the-parser",
      "status" : "completed",
      "title" : "Refactor the parser",
      "worktreePath" : "\/tmp\/cortex-tauri-t18a-worktree"
    }
  ],
  "version" : 2
}
JSON

fixture=($P/roadmap.md $P/notes/meeting.md $P/notes/ideas.md $P/main.rs $P/.mcp.json $MCP $B/bot.json $B/SOUL.md $B/MEMORY.md $B/istruzioni/checklist.md $C/$CHAT.json $C/index.json $D/sessions.json $D/projects.json)
sum_before=$(shasum $fixture)

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
: > $ERR
t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=/nonexistent/claude \
  CORTEX_SMOKE=knowledge-sources $BIN 2>>$ERR)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "knowledge-sources: $line"
echo "knowledge-sources: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line =~ '^\{"smoke":"ok","groups":4,"notes":[0-9]+,"mcp":[0-9]+,"memories":[0-9]+,"history":[0-9]+,"readOnlyTabs":true\}$' ]] || { echo "  FAILED: unexpected line"; fail=1 }
[[ $line == *'"notes":4,'* && $line == *'"mcp":1,'* && $line == *'"memories":3,'* && $line == *'"history":2,'* ]] || { echo "  FAILED: counts differ from the fixture (4 files, 1 MCP, 3 memories, 2 history)"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

# Outside: nothing in the fixture changed, nothing new in the area, the MCP server never started.
[[ $(shasum $fixture) == $sum_before ]] || { echo "  FAILED: a fixture file changed"; shasum $fixture | diff - <(print -r -- $sum_before); fail=1 }
extra=$(cd $P && find . -type f | sort | grep -vxE './roadmap.md|./notes/meeting.md|./notes/ideas.md|./main.rs|./.mcp.json')
[[ -z $extra ]] || { echo "  FAILED: new files in the area: $extra"; fail=1 }
[[ -e $MARK ]] && { echo "  FAILED: the MCP server was started without a request"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left"; fail=1 }
(( fail == 0 )) && echo 't18a: ok' || echo 't18a: FAILED'
exit $fail
