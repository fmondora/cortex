#!/bin/zsh
# T22e smoke: pipeline states, zoom and pan, agent popover, hidden window. /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t22e, fake HOME in /tmp, fake Trash, the «Fonderia» (the tests'
# sample data) copied into a git repo in /tmp with the states copy of its pipeline.json
# (tests/fixtures/pipelines/fonderia-states). From the interface: Start (confirmation for the COMMAND),
# the run reaches the first HITL gate with the fake Claude; the States view highlights «Plan written»
# and lists one history row; + up to 200 %, then Fit; Enter on the AIPlanner node opens its popover,
# Esc closes it and the focus is back on the node, a click outside closes it too. Rust re-checks from
# disk (notary chain, the gate waiting, the plan step's state transition); here, from outside: the
# notary's `state` field and chain, the deploy never run, the board's zoom and view in
# tauri-state.json, nothing in ~/.claude, the main repo unchanged.
# Never the real `claude`: CORTEX_CLAUDE_BIN points to the fake.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
FIX=${0:A:h}/../src-tauri/tests/fixtures/pipelines/fonderia
FIX=${FIX:A}
STATES=${0:A:h}/../src-tauri/tests/fixtures/pipelines/fonderia-states/pipeline.json
STATES=${STATES:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=F0D3A1A0-7C1E-4B2A-9D3F-0A1B2C3D4E22
H=/tmp/cortex-tauri-t22e-home
D=${CORTEX_DATA_DIR:-/tmp/cortex-tauri-t22e}
[[ $D == /tmp/* ]] || { echo "CORTEX_DATA_DIR must be in /tmp"; exit 2 }
P=/tmp/cortex-tauri-t22e-fonderia
T=/tmp/cortex-tauri-t22e-cestino
LOG=/tmp/cortex-tauri-t22e-argv.log
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }

# The run's worktree sits next to the repo, named after the area (as in the T7 smoke).
W=/tmp/.cortex-worktrees/fonderia
rm -rf $H $D $P $T $W $LOG $LOG.lock && mkdir -p $H $D $T
cp -R $FIX $P
cp $STATES $P/.cortex/pipelines/fonderia-cloudflare/pipeline.json
G=(env GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 HOME=$H /usr/bin/git -C $P)
$G init -q -b main && $G add -A && $G -c user.name=Prova -c user.email=prova@example.invalid commit -q -m "Fonderia con stati" || { echo "git init failed"; exit 2 }

cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-09T09:15:00Z",
      "id" : "$PID",
      "name" : "fonderia",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON

t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE CORTEX_TRASH_DIR=$T \
  FAKE_CLAUDE_SCENARIO=pipeline FAKE_CLAUDE_LOG=$LOG \
  CORTEX_SMOKE=pipeline-states $BIN 2>/tmp/cortex-tauri-t22e.stderr)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "pipeline-states: $line"
echo "pipeline-states: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in /tmp/cortex-tauri-t22e.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok",'* ]] || { echo "  FAILED: report not ok"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

check=$(/usr/bin/python3 -I - "$line" "$P" "$LOG" "$H" "$T" "$D" "$PID" <<'PY'
import json, os, sys
line, proj, log, home, trash, data, pid = sys.argv[1:]
problems = []
try:
    r = json.loads(line)
except Exception:
    print("no unreadable report"); sys.exit()
for k in ("boardRendered", "gateShown", "statesShown", "currentHighlighted", "zoom200", "fitApplied",
          "zoomRemembered", "popoverOpened", "popoverClosed", "focusReturned", "popoverClosedOutside", "stateRecorded", "notaryOk", "gateWaiting"):
    if r.get(k) is not True: problems.append(f"{k}={r.get(k)}")
if r.get("historyRows") != 1: problems.append(f"historyRows={r.get('historyRows')}")
if r.get("historyTo") != "planned": problems.append(f"historyTo={r.get('historyTo')}")
fit = r.get("fitPercent")
if not isinstance(fit, int) or not 25 <= fit < 200: problems.append(f"fitPercent={fit}")

# One turn of the fake: the plan step, read only.
text = open(log).read() if os.path.exists(log) else ""
turns = [b for b in text.split("--fine--\n") if b.strip()]
if len(turns) != 1: problems.append(f"turns={len(turns)}")

# The run on disk: one run, the chain stitched back, the plan step's state, the deploy never run.
runs = os.path.join(proj, ".cortex/pipelines/fonderia-cloudflare/runs")
ids = sorted(os.listdir(runs)) if os.path.isdir(runs) else []
if len(ids) != 1:
    problems.append(f"runs={ids}")
else:
    rd = os.path.join(runs, ids[0])
    entries = [json.loads(l) for l in open(os.path.join(rd, "notary.jsonl")) if l.strip()]
    prev = "0" * 64
    for i, e in enumerate(entries, 1):
        if e["seq"] != i or e["prevHash"] != prev: problems.append(f"chain broken at {i}")
        prev = e["hash"]
    moves = [(e.get("nodeId"), e["state"].get("from"), e["state"]["to"]) for e in entries if "state" in e]
    if moves != [("plan", "idea", "planned")]: problems.append(f"moves={moves}")
    if os.path.exists(os.path.join(rd, "g-deploy.log")): problems.append("deploy run")

# The board's zoom (the Fit percent) and view (back on Agents) in tauri-state.json.
try:
    st = json.load(open(os.path.join(data, "tauri-state.json")))
    pv = st["projects"][pid].get("pipelineViews", {}).get("fonderia-cloudflare")
    if pv != {"mode": "agents", "zoom": fit}: problems.append(f"pipelineViews={pv}")
except Exception as e:
    problems.append(f"tauri-state.json: {e}")
if os.path.exists(os.path.join(home, ".claude")): problems.append("~/.claude touched")
if os.listdir(trash): problems.append("Trash touched")
print("ok" if not problems else "no " + " ".join(problems))
PY
)
echo "pipeline-states: disk $check"
[[ $check == ok ]] || { echo "  FAILED: checks from outside"; fail=1 }
dirty=$($G status --porcelain -- . ':!.cortex/pipelines/fonderia-cloudflare/runs' 2>/dev/null)
[[ -z $dirty ]] || { echo "  FAILED: the main repo changed: $dirty"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
exit $fail
