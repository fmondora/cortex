#!/bin/zsh
# T19a smoke: split view and typed tabs in the Knowledge pane, two starts with the same data folder.
# /tmp only: CORTEX_DATA_DIR=/tmp/cortex-tauri-t19a, fake HOME in /tmp, an area folder in /tmp with two
# notes, a fake MCP server script in /tmp, the FILE secret backend in /tmp (never the Keychain), no
# agents (CORTEX_CLAUDE_BIN points nowhere).
# First: ⌘\ splits the pane, `a.md` | `b.md`, the fake MCP server tested into a read-only snapshot tab
# beside `b.md`, `a.md` edited; notes flushed, state written, Cortex exits. Checks the line
# {"smoke":"ok","phase":1,"panes":2,"tabs":3,"mcpTab":true}; outside: the edit in a.md only, the
# layout in tauri-state.json, one snapshot under knowledge-snapshots/.
# Second: {"smoke":"ok","phase":2,"layoutRestored":true,"panes":2,"tabs":3}; each under 60 s, no
# process left.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=9C4D2A71-5E3B-4F6A-8B9C-0D1E2F3A4B5C
D=/tmp/cortex-tauri-t19a
H=/tmp/cortex-tauri-t19a-home
P=/tmp/cortex-tauri-t19a-project
MCP=/tmp/cortex-tauri-t19a-mcp.py
MARK=/tmp/cortex-tauri-t19a-mcp-starts
SECRETS=/tmp/cortex-tauri-t19a-secrets.json
ERR=/tmp/cortex-tauri-t19a.stderr
rm -rf $D $H $P $MCP $MARK $SECRETS && mkdir -p $D $H $P
print -r -- $'# Alpha\n\nThe left note.' > $P/a.md
print -r -- $'# Beta\n\nThe right note.' > $P/b.md
# The fake MCP server: counts its starts, answers with two tools (one read-only).
cat > $MCP <<PY
import json, sys
with open("$MARK", "a") as f:
    f.write("start\n")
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
      "name" : "split",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON
sum_before=$(shasum $P/b.md $D/projects.json $MCP)

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
launch() {
  env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR \
    HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
    CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=/nonexistent/claude \
    CORTEX_SECRET_BACKEND=file:$SECRETS \
    CORTEX_SMOKE=split $BIN 2>>$ERR
}
: > $ERR

# --- First start ---
t0=$(ms)
out=$(launch)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "split 1: $line"
echo "split 1: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","phase":1,"panes":2,"tabs":3,"mcpTab":true}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }
grep -q 'T19A-EDITED-IN-THE-LEFT-PANE' $P/a.md || { echo "  FAILED: the edit did not reach a.md"; fail=1 }
[[ $(shasum $P/b.md $D/projects.json $MCP) == $sum_before ]] || { echo "  FAILED: an untouched file changed"; fail=1 }
extra=$(ls -A $P | grep -vxE 'a.md|b.md')
[[ -z $extra ]] || { echo "  FAILED: new files in the area: $extra"; fail=1 }
/usr/bin/python3 -I - $D $PID <<'PY' || { echo "  FAILED: layout or snapshot on disk"; fail=1 }
import json, os, sys
d, pid = sys.argv[1], sys.argv[2]
st = json.load(open(os.path.join(d, "tauri-state.json")))
p = st["projects"][pid]
l = p["knowledgeLayout"]
assert len(l["panes"]) == 2, l
kinds = [[t["kind"] for t in pane["tabs"]] for pane in l["panes"]]
assert kinds == [["note"], ["note", "mcpResult"]], kinds
assert l["split"]["dir"] == "row" and l["split"]["ratio"] == 400, l["split"]
# Older builds still find the first pane's notes.
assert [t["path"] for t in p["tabs"]["items"]] == ["a.md"], p["tabs"]
snaps = os.listdir(os.path.join(d, "knowledge-snapshots"))
assert len(snaps) == 1, snaps
s = json.load(open(os.path.join(d, "knowledge-snapshots", snaps[0])))
assert s["kind"] == "mcpResult" and s["source"] == "fake-docs" and s["mcp"]["ok"], s
assert l["panes"][1]["tabs"][1]["ref"] == "snapshot:" + s["id"]
PY
[[ $(wc -l < $MARK 2>/dev/null | tr -d ' ') == 1 ]] || { echo "  FAILED: the fake MCP server should have started once"; fail=1 }
left=$( (pgrep -f "$D"; pgrep -f "$MCP") | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left after the first start"; fail=1 }

# --- Second start ---
t0=$(ms)
out=$(launch)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "split 2: $line"
echo "split 2: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","phase":2,"layoutRestored":true,"panes":2,"tabs":3}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }
# The restore reads the snapshot; it does not run the server again.
[[ $(wc -l < $MARK 2>/dev/null | tr -d ' ') == 1 ]] || { echo "  FAILED: the restore started the MCP server"; fail=1 }

[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
left=$( (pgrep -f "$D"; pgrep -f "$MCP") | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left"; fail=1 }
(( fail == 0 )) && echo 't19a: ok' || echo 't19a: FAILED'
exit $fail
