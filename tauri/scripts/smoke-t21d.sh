#!/bin/zsh
# T21d smoke (I15 B3–B6, B9): MCP, Ask and search usability, hidden window, debug build. /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t21d, fake HOME /tmp/cortex-tauri-t21d-home, an area generated here
# with python3 in /tmp/cortex-tauri-t21d-area (a note full of markdown: frontmatter, **bold**, a code
# fence, links and a wikilink; a note being read), a second area whose folder is missing, a fake stdio
# MCP server in /tmp (it records the LENGTH of the secret it gets, never the value), the FILE secret
# backend in /tmp (never the Keychain), the fake Claude (scenario `ask`, picked by the question).
# CORTEX_SMOKE=mcp-ask-usability, through the live UI:
#   1. with a note open, Add MCP: the missing area disabled with «Folder not found»; a secret; Test
#      connection in the sheet (connected) before saving; Save: the note stays, the entry in a new tab;
#   2. search «quasar»: the note's hit reads «Roadmap», the path as secondary text, a plain snippet;
#   3. Ask: «Ask about this area…», one question, its title in the header, Earlier questions, history;
#   4. user words: no file or store names in those screens.
# Checks: {"smoke":"ok",…,"secretLeaks":0}, exit 0 under 60 s; outside: the secret only in the secret
# file (not in the data folder, stderr, the output, the fake home, the Ask tools' answers), the server
# got it in its environment (test before saving), the registry without the missing area, the Ask
# tools' search results with plain snippets and a path, the area untouched, nothing left running.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=$PWD/src-tauri/tests/fixtures/fake-claude
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=D21D0000-0000-4000-8000-000000000001
MISSING_ID=D21D0000-0000-4000-8000-000000000002
D=/tmp/cortex-tauri-t21d
H=/tmp/cortex-tauri-t21d-home
A=/tmp/cortex-tauri-t21d-area
GONE=/tmp/cortex-tauri-t21d-gone
GEN=/tmp/cortex-tauri-t21d-gen.py
MCP=/tmp/cortex-tauri-t21d-mcp.py
MARK=/tmp/cortex-tauri-t21d-mcp-env
SECRETS=/tmp/cortex-tauri-t21d-secrets.json
LOG=/tmp/cortex-tauri-t21d-argv.log
OUT=/tmp/cortex-tauri-t21d-mcp-out.jsonl
ERR=/tmp/cortex-tauri-t21d.stderr
rm -rf $D $H $A $GONE $GEN $MCP $MARK $SECRETS $LOG $LOG.lock $OUT && mkdir -p $D $H $A

cat > $GEN <<'PY'
import pathlib, sys
root = pathlib.Path(sys.argv[1])
notes = {
    "notes/roadmap.md": """---
title: Roadmap
tags: [plan, parser]
date: 2026-12-01
aliases: [plan]
---
# Roadmap

The **quasar** parser comes next: see [the plan](https://example.dev/plan) and [[notes/lexer|the lexer]].

```rust
let tree = parse_quasar(input);
```

Then the ~~old~~ lexer, with `tokens` one by one.
""",
    "notes/reading.md": "# Reading\n\nA note being read while an MCP server is added.\n",
    "notes/lexer.md": "# Lexer\n\nReads tokens one by one.\n",
}
for rel, text in notes.items():
    p = root / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(text)
PY
/usr/bin/python3 -I $GEN $A || { echo "fixture generation failed"; exit 2 }

# The fake MCP server: records whether API_KEY reached it (its length, never the value), one tool.
cat > $MCP <<PY
import json, os, sys
key = os.environ.get("API_KEY", "")
with open("$MARK", "a") as f:
    f.write(f"API_KEY {len(key)}\n")
for line in sys.stdin:
    msg = json.loads(line)
    if msg.get("method") == "initialize":
        print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}}, "serverInfo": {"name": "fake-docs"}}}), flush=True)
    elif msg.get("method") == "tools/list":
        print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": {"tools": [{"name": "search", "annotations": {"readOnlyHint": True}}]}}), flush=True)
PY

cat > $D/projects.json <<JSON
{
  "projects" : [
    { "dateAdded" : "2026-12-08T09:00:00Z", "id" : "$PID", "name" : "docs", "rootPath" : "${A//\//\\/}" },
    { "dateAdded" : "2026-12-08T09:01:00Z", "id" : "$MISSING_ID", "name" : "gone", "rootPath" : "${GONE//\//\\/}" }
  ],
  "version" : 1
}
JSON

sum_area() { (cd /tmp && find ${A:t} -type f -print0 | xargs -0 stat -f '%N %z %m' | sort | shasum) }
before=$(sum_area)

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
: > $ERR
t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE \
  CORTEX_SECRET_BACKEND=file:$SECRETS \
  FAKE_CLAUDE_SCENARIO=ok FAKE_CLAUDE_LOG=$LOG FAKE_CLAUDE_MCP_OUT=$OUT \
  CORTEX_SMOKE=mcp-ask-usability $BIN 2>>$ERR)
code=$?
elapsed=$(( $(ms) - t0 ))
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "mcp-ask-usability: $line"
echo "mcp-ask-usability: exit $code in $elapsed ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","testedBeforeSave":true,"noteKept":true,"askTitled":3,"askPlaceholder":true,"titleFirst":true,"plainSnippet":true,"userWords":true,"missingDisabled":true,"secretLeaks":0}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( elapsed < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

# Outside: the secret only in the secret file.
secret=$(/usr/bin/python3 -I -c 'import json,sys; v=list(json.load(open(sys.argv[1])).values()); print(v[0] if len(v)==1 else "")' $SECRETS 2>/dev/null)
if [[ -z $secret ]]; then
  echo "  FAILED: no single secret in $SECRETS"; fail=1
else
  leaks=$(grep -rlF -- "$secret" $D $H $ERR $LOG $OUT $MARK $A 2>/dev/null)
  [[ -z $leaks ]] || { echo "  FAILED: the secret is in: $leaks"; fail=1 }
  print -r -- "$out" | grep -qF -- "$secret" && { echo "  FAILED: the secret is in the app's output"; fail=1 }
  # Test connection before saving started the server with the secret in its environment.
  grep -q "^API_KEY ${#secret}\$" $MARK 2>/dev/null || { echo "  FAILED: the MCP server did not get the secret in its environment"; fail=1 }
fi
# The registry: the entry in the area only (never the missing one), no test recorded by the sheet.
/usr/bin/python3 -I - $D/mcp-registry.json $PID $MISSING_ID <<'PY' || { echo "  FAILED: registry file"; fail=1 }
import json, sys
r = json.load(open(sys.argv[1]))
e = [x for x in r["entries"] if x["name"] == "fake-docs"]
assert len(e) == 1, "one fake-docs entry"
assert [a.upper() for a in e[0]["areas"]] == [sys.argv[2]], f"areas {e[0]['areas']}"
assert "testedAt" not in e[0], "the draft test was recorded"
assert e[0]["env"]["API_KEY"].get("secretRef"), "the secret is not a reference"
PY
# The Ask tools: the search results (what the agent reads) have plain snippets and a path.
/usr/bin/python3 -I - $OUT <<'PY' || { echo "  FAILED: Ask tools' search results"; fail=1 }
import json, sys
hits = []
for l in open(sys.argv[1]).read().splitlines():
    try:
        r = json.loads(l)
    except Exception:
        continue
    for c in (r.get("result") or {}).get("content", []):
        try:
            v = json.loads(c.get("text", ""))
        except Exception:
            continue
        hits += v.get("hits", [])
road = [h for h in hits if h.get("ref") == "file:notes/roadmap.md"]
assert road, "the roadmap note not found by cortex_search"
h = road[0]
assert h["title"] == "Roadmap" and h.get("path") == "notes/roadmap.md", h
s = h["snippet"]
for bad in ("**", "```", "](", "[[", "tags:", "---"):
    assert bad not in s, f"{bad!r} in {s!r}"
assert "«quasar»" in s.lower(), s
PY
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
[[ -e $GONE ]] && { echo "  FAILED: the missing area's folder was created"; fail=1 }
[[ $(sum_area) == $before ]] || { echo "  FAILED: a file in the area changed"; fail=1 }
left=$( (pgrep -f "$D(/| |$)"; pgrep -f "$MCP") | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left"; fail=1 }
(( fail == 0 )) && echo 't21d: ok' || echo 't21d: FAILED'
exit $fail
