#!/bin/zsh
# T7 smoke: agentic cooperation pipelines, hidden window. /tmp only: CORTEX_DATA_DIR=
# /tmp/cortex-tauri-t7, fake HOME in /tmp, fake Trash, the «Fonderia» (the tests' sample data)
# copied into a git repo in /tmp. From the interface: opens the pipeline, Start (confirmation for the
# COMMAND), the run works in a worktree with the fake Claude up to the first HITL gate, which
# waits with the Attention and the «Running» entry; then «Read with AI» proposes a new pipeline
# (the fake's answer), validated, and it is accepted. Rust re-checks from disk (notary chain,
# run.json, Attention, accepted pipeline); here, from outside: the turns' arguments (read only,
# never Bash, the agent's prompt, cwd in the worktree), the deploy command never run, nothing in
# ~/.claude, and the notary chain stitched back by hand.
# Never the real `claude`: CORTEX_CLAUDE_BIN points to the fake.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
FIX=${0:A:h}/../src-tauri/tests/fixtures/pipelines/fonderia
FIX=${FIX:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=F0D3A1A0-7C1E-4B2A-9D3F-0A1B2C3D4E5F
H=/tmp/cortex-tauri-t7-home
D=${CORTEX_DATA_DIR:-/tmp/cortex-tauri-t7}
[[ $D == /tmp/* ]] || { echo "CORTEX_DATA_DIR must be in /tmp"; exit 2 }
P=/tmp/cortex-tauri-t7-fonderia
T=/tmp/cortex-tauri-t7-cestino
LOG=/tmp/cortex-tauri-t7-argv.log
PROP=/tmp/cortex-tauri-t7-proposta.txt
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }

# The run's worktree sits next to the repo, like the Sessions' ones (T2): /tmp/.cortex-worktrees/fonderia.
W=/tmp/.cortex-worktrees/fonderia
rm -rf $H $D $P $T $W $LOG $LOG.lock $PROP && mkdir -p $H $D $T
cp -R $FIX $P
G=(env GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 HOME=$H /usr/bin/git -C $P)
$G init -q -b main && $G add -A && $G -c user.name=Prova -c user.email=prova@example.invalid commit -q -m "Fonderia di prova" || { echo "git init failed"; exit 2 }

cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-07T09:15:00Z",
      "id" : "$PID",
      "name" : "fonderia",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON

# The fake's answer to «Read with AI»: a new pipeline, with text around the JSON.
cat > $PROP <<'TXT'
Ho letto CLAUDE.md e gli agenti. Ecco la proposta:
```json
{
  "pipeline": {
    "id": "revisione-sicurezza",
    "name": "Revisione di sicurezza",
    "goal": "Rivedere isolamento e segreti prima di un rilascio",
    "nodes": [
      { "kind": "step", "id": "sec", "actor": { "type": "agent", "agentId": "aicybersec" }, "role": "Cerca fughe tra utenti" },
      { "kind": "gate", "id": "g-ok", "label": "Va bene così?", "owner": { "type": "user" }, "schema": "HITL" },
      { "kind": "step", "id": "fix", "actor": { "type": "agent", "agentId": "AIEngineer" }, "role": "Corregge", "access": "edit" }
    ],
    "edges": [
      { "from": "sec", "to": "g-ok", "kind": "handoff" },
      { "from": "g-ok", "to": "fix", "kind": "handoff" },
      { "from": "sec", "to": "fix", "kind": "challenge", "label": "isolamento" }
    ]
  },
  "spec": "# Revisione di sicurezza\n\n- Nessuna chiave condivisa tra utenti.\n",
  "questions": [ { "id": "q1", "text": "Quali ambienti?", "default": "Solo prova.", "blocks": "fix" } ],
  "weaknesses": ["Nessuno verifica i costi."],
  "note": "Una revisione corta, separata dalla Fonderia."
}
```
TXT

t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE CORTEX_TRASH_DIR=$T \
  FAKE_CLAUDE_SCENARIO=pipeline FAKE_CLAUDE_LOG=$LOG FAKE_CLAUDE_PROPOSAL=$PROP \
  CORTEX_SMOKE=pipeline $BIN 2>/tmp/cortex-tauri-t7.stderr)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "pipeline: $line"
echo "pipeline: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in /tmp/cortex-tauri-t7.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok",'* ]] || { echo "  FAILED: report not ok"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

check=$(/usr/bin/python3 -I - "$line" "$P" "$LOG" "$H" "$T" <<'PY'
import json, os, sys
line, proj, log, home, trash = sys.argv[1:]
problems = []
try:
    r = json.loads(line)
except Exception:
    print("no unreadable report"); sys.exit()
for k in ("boardRendered", "confirmAsked", "gateShown", "attentionShown", "runningShown", "proposalValid", "acceptedPage", "notaryShown"):
    if r.get(k) is not True: problems.append(f"{k}={r.get(k)}")
if r.get("stepsDone") != 1: problems.append(f"stepsDone={r.get('stepsDone')}")

# The fake's turns: the plan step (in the worktree) and the read (in the project folder).
text = open(log).read() if os.path.exists(log) else ""
turns = []
for b in text.split("--fine--\n"):
    if not b.strip(): continue
    a, cwd = b.split("--cwd--\n")
    turns.append(([x.replace("\x1e", "\n") for x in a.split("\n")], cwd.strip()))
after = lambda args, f: args[args.index(f) + 1] if f in args else None
if len(turns) != 2: problems.append(f"turns={len(turns)}")
real = os.path.realpath(proj)
for args, cwd in turns:
    p = after(args, "-p") or ""
    if after(args, "--tools") != "Read,Glob,Grep": problems.append(f"tools={after(args, '--tools')}")
    if "Bash" not in (after(args, "--disallowedTools") or "").split(): problems.append("Bash not forbidden")
    if after(args, "--permission-mode") != "default": problems.append("not read only")
    if p.startswith("Read with AI"):
        if os.path.realpath(cwd) != real: problems.append(f"read in {cwd}")
    elif "Step: plan" in p:
        if os.path.realpath(cwd) == real or not os.path.isdir(cwd): problems.append(f"step outside the worktree: {cwd}")
        if "Sei AIPlanner della Fonderia" not in (after(args, "--append-system-prompt") or ""): problems.append("agent's system prompt")
    else:
        problems.append("unexpected turn")

# The run on disk: a single run, notary chain stitched back, the deploy never run.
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
    if os.path.exists(os.path.join(rd, "g-deploy.log")): problems.append("deploy run")
    if open(os.path.join(rd, "consegne/plan.md")).read() != "Consegna di plan: fatto.": problems.append("plan handoff")
    rec = json.load(open(os.path.join(rd, "run.json")))
    if rec["status"] not in ("stopped", "interrupted"): problems.append(f"run {rec['status']} after the exit")

# The accepted pipeline: validated and written, with spec and questions; the Fonderia intact.
acc = os.path.join(proj, ".cortex/pipelines/revisione-sicurezza")
try:
    p = json.load(open(os.path.join(acc, "pipeline.json")))
    if [n["id"] for n in p["nodes"]] != ["sec", "g-ok", "fix"]: problems.append("accepted nodes")
    if p["nodes"][0]["actor"]["agentId"] != "AICyberSec": problems.append("agent id not normalized")
    if "## q1" not in open(os.path.join(acc, "questions.md")).read(): problems.append("questions.md")
    if "chiave condivisa" not in open(os.path.join(acc, "spec.md")).read(): problems.append("spec.md")
except Exception as e:
    problems.append(f"accepted: {e}")
if os.path.exists(os.path.join(home, ".claude")): problems.append("~/.claude touched")
if os.listdir(trash): problems.append("Trash touched")
print("ok" if not problems else "no " + " ".join(problems))
PY
)
echo "pipeline: disk $check"
[[ $check == ok ]] || { echo "  FAILED: checks from outside"; fail=1 }
dirty=$($G status --porcelain -- . ':!.cortex/pipelines/fonderia-cloudflare/runs' ':!.cortex/pipelines/revisione-sicurezza' 2>/dev/null)
[[ -z $dirty ]] || { echo "  FAILED: the main repo changed: $dirty"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
exit $fail
