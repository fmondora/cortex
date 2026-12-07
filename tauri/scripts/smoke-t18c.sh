#!/bin/zsh
# T18c smoke: the local search index (SQLite FTS5). /tmp only: CORTEX_DATA_DIR=/tmp/cortex-tauri-t18c,
# fake HOME in /tmp, two areas in /tmp with the same word («quasar») in a note, a bot memory, a chat
# and (area «search» only) a Session. No agents, no `claude` (CORTEX_CLAUDE_BIN points nowhere).
# The app, through the UI: ⇧⌘F on the area, the word typed, grouped results, Return opens one at its
# match; then the index file is deleted under the running app and rebuilt.
# Checks: the line {"smoke":"ok","indexed":<n>,"hits":{...},"otherAreaHits":0,"rebuild":true}, exit 0
# under 60 s; outside: the index file only in the /tmp data folder, no fixture file changed, nothing
# new in the areas.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=5EA4C000-1111-4222-8333-944455566601
OID=07E40000-1111-4222-8333-944455566602
BOT=B07B07B0-1111-4222-8333-944455566601
BOT2=B07B07B0-1111-4222-8333-944455566602
CHAT=C4A70000-1111-4222-8333-944455566601
CHAT2=C4A70000-1111-4222-8333-944455566602
SESSION=5E5510A0-1111-4222-8333-944455566601
D=/tmp/cortex-tauri-t18c
H=/tmp/cortex-tauri-t18c-home
P=/tmp/cortex-tauri-t18c-search
Q=/tmp/cortex-tauri-t18c-other
ERR=/tmp/cortex-tauri-t18c.stderr
rm -rf $D $H $P $Q && mkdir -p $D $H $P/notes $Q

# The two areas: the same word in both.
print -r -- $'# Roadmap\n\nfirst line\nThe quasar parser comes next.' > $P/roadmap.md
print -r -- $'# Ideas\n\nSmall ones.' > $P/notes/ideas.md
print -r -- 'fn main() { /* quasar */ }' > $P/main.rs
print -r -- $'# Other\n\nA quasar in the other area.' > $Q/other.md

cat > $D/projects.json <<JSON
{
  "projects" : [
    { "dateAdded" : "2026-12-07T09:15:00Z", "id" : "$PID", "name" : "search", "rootPath" : "${P//\//\\/}" },
    { "dateAdded" : "2026-12-07T09:16:00Z", "id" : "$OID", "name" : "other", "rootPath" : "${Q//\//\\/}" }
  ],
  "version" : 1
}
JSON

# A bot per area, with its memories.
bot() { # slug id area name memory
  local B=$D/bots/$1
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
  "enabledProjects" : [ "$3" ],
  "group" : "",
  "id" : "$2",
  "memoryMode" : "propose",
  "name" : "$4",
  "paused" : false,
  "permissionMode" : "ask",
  "pinned" : false,
  "role" : "Reads the diffs.",
  "symbol" : "eye",
  "triggers" : { "chat" : true, "schedules" : [ ] },
  "version" : 1
}
JSON
  print -r -- "# $4"$'\n\nYou read diffs calmly.' > $B/SOUL.md
  print -r -- "# Memory of $4"$'\n\n'"$5" > $B/MEMORY.md
}
bot reviewer $BOT $PID Reviewer '- The quasar build uses npm.'
bot elsewhere $BOT2 $OID Elsewhere '- quasar lives here too.'

# A chat per area (file and index, as Swift writes them).
chat() { # area chat text
  local C=$D/conversations/$1
  mkdir -p $C
  cat > $C/$2.json <<JSON
{
  "conversation" : {
    "createdAt" : "2026-12-07T09:30:00Z",
    "id" : "$2",
    "knownMCPServers" : [ ],
    "messages" : [
      { "date" : "2026-12-07T09:30:01Z", "id" : "00000000-0000-4000-8000-000000000010", "role" : "user", "status" : "complete", "text" : "$3" },
      { "date" : "2026-12-07T09:30:02Z", "id" : "00000000-0000-4000-8000-000000000011", "role" : "assistant", "status" : "complete", "text" : "With a small hand-written lexer." }
    ],
    "mode" : "readOnly",
    "permissions" : { "bash" : "off", "bashRules" : [ ], "mcp" : "none", "mcpRules" : [ ], "projectServers" : false },
    "projectID" : "$1",
    "sessionStarted" : false,
    "title" : "$3",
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
      "id" : "$2",
      "knownMCPServers" : [ ],
      "lastTurn" : "complete",
      "mode" : "readOnly",
      "permissions" : { "bash" : "off", "bashRules" : [ ], "mcp" : "none", "mcpRules" : [ ], "projectServers" : false },
      "title" : "$3",
      "updatedAt" : "2026-12-07T09:30:02.000Z",
      "workspace" : { }
    }
  ],
  "projectID" : "$1",
  "version" : 1
}
JSON
}
chat $PID $CHAT 'How is the quasar parser built?'
chat $OID $CHAT2 'Is there a quasar here?'

# A merged Session of the area «search» (no worktree to read).
cat > $D/sessions.json <<JSON
{
  "sessions" : [
    {
      "agent" : {
        "logPath" : "${D//\//\\/}\/logs\/$SESSION.log",
        "prompt" : "Refactor the quasar parser",
        "provider" : "claude",
        "providerName" : "Claude Code",
        "turns" : [ { "endedAt" : "2026-12-07T08:05:00Z", "exitCode" : 0, "isFollowUp" : false, "prompt" : "Refactor the quasar parser", "startedAt" : "2026-12-07T08:00:00Z" } ]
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
      "worktreePath" : "\/tmp\/cortex-tauri-t18c-worktree"
    }
  ],
  "version" : 2
}
JSON

fixture=($P/roadmap.md $P/notes/ideas.md $P/main.rs $Q/other.md $D/bots/*/bot.json $D/bots/*/SOUL.md $D/bots/*/MEMORY.md $D/conversations/*/*.json $D/sessions.json $D/projects.json)
sum_before=$(shasum $fixture)

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
: > $ERR
t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR -u CORTEX_SECRET_BACKEND \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=/nonexistent/claude \
  CORTEX_SMOKE=knowledge-search $BIN 2>>$ERR)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "knowledge-search: $line"
echo "knowledge-search: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line =~ '^\{"smoke":"ok","indexed":[0-9]+,"hits":\{"notes":[1-9][0-9]*,"memories":[1-9][0-9]*,"chats":[1-9][0-9]*,"sessions":[1-9][0-9]*\},"otherAreaHits":0,"rebuild":true\}$' ]] || { echo "  FAILED: unexpected line"; fail=1 }
[[ $line == *'"hits":{"notes":2,"memories":1,"chats":1,"sessions":1}'* ]] || { echo "  FAILED: hits differ from the fixture (2 files, 1 memory, 1 chat, 1 Session)"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

# Outside: the index only in the /tmp data folder, nothing else changed.
[[ -f $D/knowledge-index.sqlite ]] || { echo "  FAILED: no index file in $D"; fail=1 }
stray=$(find $H $P $Q -name 'knowledge-index*' 2>/dev/null)
[[ -z $stray ]] || { echo "  FAILED: index files outside the data folder: $stray"; fail=1 }
[[ $(shasum $fixture) == $sum_before ]] || { echo "  FAILED: a fixture file changed"; shasum $fixture | diff - <(print -r -- $sum_before); fail=1 }
extra=$( (cd $P && find . -type f; cd $Q && find . -type f) | sort | grep -vxE './roadmap.md|./notes/ideas.md|./main.rs|./other.md')
[[ -z $extra ]] || { echo "  FAILED: new files in the areas: $extra"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left"; fail=1 }
(( fail == 0 )) && echo 't18c: ok' || echo 't18c: FAILED'
exit $fail
