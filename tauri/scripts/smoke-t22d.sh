#!/bin/zsh
# T22d smoke: reopen where you left off for every view. /tmp only: CORTEX_DATA_DIR=/tmp/cortex-tauri-t22d,
# fake HOME in /tmp, three area folders and a bot in /tmp (written below with python3). No real agent:
# CORTEX_CLAUDE_BIN is a fake in /tmp that only logs that it was started; the area's MCP server is a
# fake that only leaves a mark if started. No Keychain (memory secret backend).
# Launch 1 sets a rich state (split Knowledge with an Ask and an MCP tab and the right pane focused,
# folded groups, open folders, quick open's recents, a live /bin/sh terminal selected; a pipeline run
# and node open in Agents; an open Session; a bot's older chat at the bottom; Settings open on Terminal;
# sidebar 2 at 360 px; the bot as last place) and quits.
# Launch 2 opens every place again and reports the same UI snapshot and the processes it started.
# The script compares, field by field, the WHOLE tauri-state.json of launch 1 with that of launch 2
# and the whole UI snapshot of launch 1 with that of launch 2 (every key, not a sample).
# Launch 3 (the crash pass) picks another area; once the state on disk says so, the script kills THAT
# instance (its own pid, checked by its data folder) with SIGKILL. Launch 4 must reopen on that area.
# Final line: {"smoke":"ok","mismatches":0,"processesStarted":0}.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

ALFA=7A1F0000-1111-4222-8333-000000000001
BETA=7A1F0000-1111-4222-8333-000000000002
GAMMA=7A1F0000-1111-4222-8333-000000000003
BOT=B07B07B0-2222-4333-8444-000000000001
CHAT=C4A70000-2222-4333-8444-000000000001
NEWER=C4A70000-2222-4333-8444-000000000002
SESSION=5E5510A0-2222-4333-8444-000000000001
RUN=20261209-090000-a1b2
D=/tmp/cortex-tauri-t22d
H=/tmp/cortex-tauri-t22d-home
A=/tmp/cortex-tauri-t22d-areas
X=/tmp/cortex-tauri-t22d-fixtures
ERR=/tmp/cortex-tauri-t22d.stderr
LOG=$X/fake-claude.log
MARK=$X/mcp-started
rm -rf $D $H $A $X && mkdir -p $D $H $A/alfa $A/beta $A/gamma $X

/usr/bin/python3 -I - "$D" "$A" "$X" "$PWD/src-tauri/tests/fixtures/pipelines/fonderia/.cortex/pipelines/fonderia-cloudflare/pipeline.json" \
  $ALFA $BETA $GAMMA $BOT $CHAT $NEWER $SESSION $RUN <<'PY'
import json, os, shutil, sys
D, A, X, PIPE, ALFA, BETA, GAMMA, BOT, CHAT, NEWER, SESSION, RUN = sys.argv[1:]
def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(text)
def js(path, value):
    write(path, json.dumps(value, indent=2, sort_keys=True))

# alfa: notes (80 in notes/, so the open one is far down the list), a few files, an MCP server.
alfa = os.path.join(A, "alfa")
write(f"{alfa}/README.md", "# Readme\n\nThe area.\n")
for p in ["docs/a.md", "docs/b.md", "docs/deep/c.md"]:
    write(f"{alfa}/{p}", f"# {p}\n\nA note.\n")
for i in range(80):
    write(f"{alfa}/notes/n{i:03d}.md", f"# Note {i:03d}\n\nText.\n")
write(f"{X}/mcp.py", f"import pathlib\npathlib.Path({os.path.join(X, 'mcp-started')!r}).write_text('started')\n")
js(f"{alfa}/.mcp.json", {"mcpServers": {"docs": {"command": "/usr/bin/python3", "args": ["-I", f"{X}/mcp.py"]}}})

# beta: the Fonderia pipeline and one finished run on disk (nothing runs).
beta = os.path.join(A, "beta")
pdir = f"{beta}/.cortex/pipelines/fonderia-cloudflare"
os.makedirs(pdir)
shutil.copy(PIPE, f"{pdir}/pipeline.json")
js(f"{pdir}/runs/{RUN}/run.json", {
    "version": 1, "id": RUN, "pipelineId": "fonderia-cloudflare", "pipelineName": "Fonderia", "projectId": BETA,
    "status": "done", "startedBy": {"type": "user"}, "startedAt": "2026-12-09T09:00:00Z", "endedAt": "2026-12-09T09:05:00Z",
    "workdir": beta, "nodes": {"plan": {"state": "done"}, "eng": {"state": "done"}}, "turnsUsed": 2, "maxTurns": 40,
})

# gamma: one Session waiting for review (no worktree to read).
gamma = os.path.join(A, "gamma")
write(f"{gamma}/README.md", "# gamma\n")
js(f"{D}/sessions.json", {"version": 2, "sessions": [{
    "agent": {"logPath": f"{D}/logs/{SESSION}.log", "prompt": "Tidy the readme", "provider": "claude", "providerName": "Claude Code",
              "turns": [{"endedAt": "2026-12-09T08:05:00Z", "exitCode": 0, "isFollowUp": False, "prompt": "Tidy the readme", "startedAt": "2026-12-09T08:00:00Z"}]},
    "baseBranch": "main", "branch": "cortex/tidy-the-readme", "createdAt": "2026-12-09T08:00:00Z", "id": SESSION,
    "projectID": GAMMA, "repositoryPath": gamma, "slug": "tidy-the-readme", "status": "waiting", "title": "Tidy the readme",
    "worktreePath": "/tmp/cortex-tauri-t22d-no-worktree",
}]})

js(f"{D}/projects.json", {"version": 1, "projects": [
    {"dateAdded": f"2026-12-09T09:0{i}:00Z", "id": pid, "name": name, "rootPath": os.path.join(A, name)}
    for i, (pid, name) in enumerate([(ALFA, "alfa"), (BETA, "beta"), (GAMMA, "gamma")])]})
write(f"{D}/terminal-settings.json", '{ "shellPath" : "/bin/sh" }\n')

# The bot, enabled on alfa, with two chats: an older long one (the one left open) and a newer one.
B = f"{D}/bots/reviewer"
js(f"{B}/bot.json", {
    "agent": {"model": None, "provider": "claude"}, "allowedHandoffTo": ["*"], "archived": False, "color": "teal",
    "createdAt": "2026-12-09T09:00:00Z", "dailyBudget": {"runs": 20}, "disturb": "all", "enabledProjects": [ALFA],
    "group": "", "id": BOT, "memoryMode": "propose", "name": "Reviewer", "paused": False, "permissionMode": "ask",
    "pinned": False, "role": "Reads the diffs.", "symbol": "eye", "triggers": {"chat": True, "schedules": []}, "version": 1,
})
write(f"{B}/SOUL.md", "# Reviewer\n\nCalm.\n")
write(f"{B}/MEMORY.md", "# Memory\n\n- npm.\n")
perms = {"bash": "off", "bashRules": [], "mcp": "none", "mcpRules": [], "projectServers": False}
def chat(cid, title, n, day):
    msgs = [{"date": f"2026-12-0{day}T10:{i // 60:02d}:{i % 60:02d}Z", "id": f"00000000-0000-4000-8000-{day}{i:011d}",
             "role": "user" if i % 2 == 0 else "assistant", "status": "complete",
             "text": f"Message {i}: " + "a line of text that wraps. " * (3 if i % 2 else 1)} for i in range(n)]
    js(f"{B}/chats/{cid}.json", {"version": 1, "conversation": {
        "createdAt": f"2026-12-0{day}T10:00:00Z", "id": cid, "knownMCPServers": [], "messages": msgs, "mode": "readOnly",
        "permissions": perms, "projectID": BOT, "sessionStarted": False, "title": title,
        "updatedAt": f"2026-12-0{day}T11:00:00Z", "workspace": {}}})
    return {"archived": False, "createdAt": f"2026-12-0{day}T10:00:00.000Z", "id": cid, "knownMCPServers": [], "lastTurn": "complete",
            "mode": "readOnly", "permissions": perms, "title": title, "updatedAt": f"2026-12-0{day}T11:00:00.000Z", "workspace": {}}
js(f"{B}/chats/index.json", {"version": 1, "projectID": BOT, "chats": [chat(CHAT, "The long review", 60, 8), chat(NEWER, "A newer chat", 2, 9)]})
PY
cat > $X/claude <<SH
#!/bin/sh
# Fake \`claude\` for the T22d smoke: it only notes that it was started.
echo "started \$*" >> $LOG
exit 0
SH
chmod +x $X/claude

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
envs=(HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 CORTEX_DATA_DIR=$D
  CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$X/claude CORTEX_SECRET_BACKEND=memory CORTEX_SMOKE=resume-all)
launch() { env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR $envs CORTEX_SMOKE_PHASE=$1 $BIN 2>>$ERR }
: > $ERR

# --- Launch 1: the rich state ---
t0=$(ms); out=$(launch 1); code=$?; t1=$(ms)
line1=$(print -r -- "$out" | grep '"smoke":"')
echo "resume-all 1: exit $code in $(( t1 - t0 )) ms: ${line1[1,200]}…"
[[ $code == 0 && $line1 == '{"phase":1,'*'"smoke":"ok"'* ]] || { echo "  FAILED: launch 1 (stderr in $ERR): $line1"; fail=1 }
cp $D/tauri-state.json $X/state-1.json 2>/dev/null || { echo "  FAILED: tauri-state.json not written"; fail=1 }
cp $D/tauri-settings.json $X/settings-1.json 2>/dev/null
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left after launch 1"; fail=1 }
: > $LOG

# --- Launch 2: every place again, the same snapshot ---
t0=$(ms); out=$(launch 2); code=$?; t1=$(ms)
line2=$(print -r -- "$out" | grep '"smoke":"')
echo "resume-all 2: exit $code in $(( t1 - t0 )) ms: ${line2[1,200]}…"
[[ $code == 0 ]] || { echo "  FAILED: launch 2 (stderr in $ERR): $line2"; fail=1 }
cp $D/tauri-state.json $X/state-2.json 2>/dev/null
cp $D/tauri-settings.json $X/settings-2.json 2>/dev/null
started_log=$(wc -l < $LOG | tr -d ' ')
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left after launch 2"; fail=1 }

# --- Field-by-field comparison of the whole saved state and the whole UI snapshot ---
print -r -- "$line1" > $X/line-1.json
print -r -- "$line2" > $X/line-2.json
cmp=$(/usr/bin/python3 -I - "$X" "$ALFA" "$BETA" "$GAMMA" "$BOT" "$CHAT" "$SESSION" "$RUN" <<'PY'
import json, sys
X, ALFA, BETA, GAMMA, BOT, CHAT, SESSION, RUN = sys.argv[1:]
def load(p):
    try:
        return json.load(open(f"{X}/{p}"))
    except Exception as e:
        return {"__unreadable__": str(e)}
mismatches = []
def diff(a, b, path):
    if isinstance(a, dict) and isinstance(b, dict):
        for k in sorted(set(a) | set(b)):
            if k not in a or k not in b:
                mismatches.append(f"{path}.{k}: only in launch {1 if k in a else 2}")
            else:
                diff(a[k], b[k], f"{path}.{k}")
    elif isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        for i, (x, y) in enumerate(zip(a, b)):
            diff(x, y, f"{path}[{i}]")
    elif a != b:
        mismatches.append(f"{path}: {json.dumps(a)[:120]} != {json.dumps(b)[:120]}")
s1, s2 = load("state-1.json"), load("state-2.json")
l1, l2 = load("line-1.json"), load("line-2.json")
u1, u2 = l1.get("ui", {}), l2.get("ui", {})
diff(s1, s2, "tauri-state.json")
diff(u1, u2, "ui")
diff(load("settings-1.json").get("sidebar2Width"), load("settings-2.json").get("sidebar2Width"), "tauri-settings.json.sidebar2Width")
keys = 0
def count(v):
    global keys
    if isinstance(v, dict):
        for x in v.values():
            keys += 1
            count(x)
    elif isinstance(v, list):
        for x in v:
            count(x)
count(s1); count(u1)
# The rich state really was set (so «0 mismatches» is not about an empty state).
rich = []
def need(ok, what):
    if not ok:
        rich.append(what)
p = s1.get("projects", {})
a = p.get(ALFA, {}); b = p.get(BETA, {}); g = p.get(GAMMA, {}); bot = s1.get("bots", {}).get(BOT, {})
lay = a.get("knowledgeLayout") or {}
kinds = [[t["kind"] for t in pane["tabs"]] for pane in lay.get("panes", [])]
need(kinds == [["note", "note"], ["ask", "mcp", "note"]], f"alfa layout {kinds}")
need(lay.get("active") == 1, "alfa: right pane focused")
need(a.get("pane") == "files" and a.get("terminalID") and a.get("liveTerminals"), "alfa: Knowledge, a selected live terminal")
need(a.get("collapsedGroups") == ["history", "memories"], "alfa: folded groups")
need(a.get("treeExpanded") == ["d:docs", "d:docs/deep", "d:notes"], "alfa: open folders")
need(len(a.get("recents", [])) >= 5 and a["recents"][0] == "notes/n070.md", "alfa: recents")
need(b.get("pane") == "agents" and b.get("agentsPage") == {"type": "pipeline", "id": "fonderia-cloudflare", "run": RUN, "node": "eng"}, "beta: pipeline, run and node")
need(g.get("pane") == "session" and g.get("sessionID") == SESSION, "gamma: the open Session")
need(bot.get("pane") == "chat" and bot.get("chatID") == CHAT, "bot: its older chat")
need(s1.get("location") == {"kind": "bot", "id": BOT}, "the bot as last place")
need(s1.get("settingsPane") == {"open": True, "section": "terminal"}, "Settings open on Terminal")
need(load("settings-1.json").get("sidebar2Width") == 360, "sidebar 2 at 360 px")
dom = u1.get("dom", {})
need(dom.get("alfa", {}).get("noteInView") is True, "launch 1: the note in view")
need(dom.get("bot", {}).get("chatAtBottom") is True, "launch 1: chat at the bottom")
need(dom.get("settings") == "Terminal" and dom.get("sidebar2Px") == 360, "launch 1: Settings and width on screen")
loc = l2.get("location", {})
need(loc.get("pausedRestart") == 1, f"launch 2: the shell «Paused · restart» ({loc})")
print(json.dumps({"mismatches": len(mismatches), "keys": keys, "notRich": rich, "detail": mismatches[:20]}))
PY
)
echo "compare: ${cmp[1,600]}"
mism=$(print -r -- "$cmp" | /usr/bin/python3 -I -c 'import json,sys; print(json.load(sys.stdin)["mismatches"])')
[[ $mism == 0 ]] || { echo "  FAILED: $mism mismatches"; fail=1 }
[[ $cmp == *'"notRich": []'* ]] || { echo "  FAILED: the rich state was not set"; fail=1 }
started=$(print -r -- "$line2" | /usr/bin/python3 -I -c 'import json,sys; print(json.load(sys.stdin).get("processesStarted", -1))' 2>/dev/null || echo -1)
started=$(( started + started_log ))
[[ $started == 0 ]] || { echo "  FAILED: $started processes started by the restore (fake claude log: $started_log)"; fail=1 }
[[ -e $MARK ]] && { echo "  FAILED: the MCP server was started"; fail=1 }

# --- Launch 3: the crash pass ---
python_loc() { /usr/bin/python3 -I -c 'import json,sys
try: print(json.load(open(sys.argv[1])).get("location", {}).get("id", ""))
except Exception: print("")' $D/tauri-state.json }
env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR $envs CORTEX_SMOKE_PHASE=3 $BIN >$X/out-3.txt 2>>$ERR &
pid3=$!
landed=0
for i in {1..200}; do
  if [[ $(python_loc) == $ALFA ]]; then landed=1; break; fi
  kill -0 $pid3 2>/dev/null || break
  sleep 0.1
done
# The last batched write has landed: wait for the writer to be quiet, then kill only our own instance.
sleep 0.7
if [[ $(ps -p $pid3 -o command= 2>/dev/null) == *cortex-tauri* && $(ps -p $pid3 -o ppid= 2>/dev/null | tr -d ' ') == $$ ]]; then
  kill -9 $pid3
else
  echo "  FAILED: launch 3 is not running as expected (pid $pid3)"; fail=1
fi
wait $pid3 2>/dev/null
echo "resume-all 3: crash after the state landed: $landed ($(head -c 120 $X/out-3.txt))"
(( landed == 1 )) || { echo "  FAILED: the area of launch 3 never reached tauri-state.json"; fail=1 }
sleep 0.3
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left after the crash"; fail=1 }
: > $LOG

# --- Launch 4: reopens on the same area ---
out=$(launch 4); code=$?
line4=$(print -r -- "$out" | grep '"smoke":"')
echo "resume-all 4: exit $code: $line4"
[[ $code == 0 && ( $line4 == *"\"location\":{\"id\":\"$ALFA\",\"kind\":\"project\"}"* || $line4 == *"\"location\":{\"kind\":\"project\",\"id\":\"$ALFA\"}"* ) ]] || { echo "  FAILED: launch 4 did not reopen on alfa"; fail=1 }
started4=$(print -r -- "$line4" | /usr/bin/python3 -I -c 'import json,sys; print(json.load(sys.stdin).get("processesStarted", -1))' 2>/dev/null || echo -1)
started4=$(( started4 + $(wc -l < $LOG | tr -d ' ') ))
[[ $started4 == 0 ]] || { echo "  FAILED: $started4 processes started after the crash"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left"; fail=1 }

total=$(( started + started4 ))
if (( fail == 0 )); then
  echo "{\"smoke\":\"ok\",\"mismatches\":$mism,\"processesStarted\":$total}"
else
  echo "{\"smoke\":\"error\",\"mismatches\":${mism:-null},\"processesStarted\":$total}"
fi
exit $fail
