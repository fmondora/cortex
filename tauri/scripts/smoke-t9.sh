#!/bin/zsh
# T9 smoke: Markdown tables and agents' origin, hidden window. /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t9, fake HOME /tmp/cortex-tauri-t9-home with a fake Claude Code
# plugin cache (`.claude/plugins/installed_plugins.json` + `cache/bottega/revisori/2.1.0`) and, next
# to it, a trap `.claude/projects` (also reached by a link in the cache) that must never be read.
# From the interface: the note with a GFM table is a <table> in Live and Read (in Source the `|`
# stay); in Chat, Files, Map, «Read with AI» and New session no tab has the title's name
# nor does a level repeat its parent (T9 §3); the map lists the plugin's agent as «from marketplace bottega · local», no «remote»;
# «Read with AI» (the fake Claude's answer) uses it and the proposal is valid. Rust re-checks from
# disk (the app's scan with the fake HOME's cache, agent runnable by a run); here, from outside:
# a single turn of the fake, read only, in the project folder, without the trap's text;
# the fake HOME and the project do not change.
# Never the real `claude`: CORTEX_CLAUDE_BIN points to the fake.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=B0773A9A-7C1E-4B2A-9D3F-0A1B2C3D4E59
H=/tmp/cortex-tauri-t9-home
D=${CORTEX_DATA_DIR:-/tmp/cortex-tauri-t9}
[[ $D == /tmp/* ]] || { echo "CORTEX_DATA_DIR must be in /tmp"; exit 2 }
P=/tmp/cortex-tauri-t9-bottega
T=/tmp/cortex-tauri-t9-cestino
LOG=/tmp/cortex-tauri-t9-argv.log
PROP=/tmp/cortex-tauri-t9-proposta.txt
SECRET=SEGRETO-DI-PROJECTS-T9
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }

rm -rf $H $D $P $T $LOG $LOG.lock $PROP && mkdir -p $H $D $T $P/note $P/.claude

# The project: the «bottega» marketplace is outside the repo (github), the plugin is enabled here.
print -r -- '# Bottega di prova (T9)' > $P/CLAUDE.md
cat > $P/.claude/settings.json <<'JSON'
{
  "enabledPlugins": { "revisori@bottega": true },
  "extraKnownMarketplaces": { "bottega": { "source": { "source": "github", "repo": "org/bottega" } } }
}
JSON
cat > $P/note/costi.md <<'MD'
# Costi

Prima della tabella.

| Nome | Ruolo | Costo |
| :--- | :---: | ---: |
| alfa | `build` | 10 |
| beta | **revisione** | 200 |
| gamma | *prova* | 3.000 |

Dopo la tabella.
MD

# Claude Code's plugin cache in the fake HOME.
C=$H/.claude/plugins
R=$C/cache/bottega/revisori/2.1.0
mkdir -p $R/.claude-plugin $R/agents $H/.claude/projects/segreto
print -r -- '{ "name": "revisori", "version": "2.1.0", "description": "Revisori dal marketplace" }' > $R/.claude-plugin/plugin.json
cat > $R/agents/revisore-sicurezza.md <<'MD'
---
name: revisore-sicurezza
description: Cerca falle di sicurezza
tools: Read, Grep
---

Sei il revisore di sicurezza del plugin.
MD
print -r -- "---
name: rubato
description: $SECRET
---
$SECRET" > $H/.claude/projects/segreto/memoria.md
ln -s ../../../../../../projects/segreto/memoria.md $R/agents/link-fuori.md
cat > $C/installed_plugins.json <<JSON
{
  "version": 2,
  "plugins": {
    "revisori@bottega": [ { "scope": "user", "installPath": "$R", "version": "2.1.0" } ]
  }
}
JSON

cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-06T09:15:00Z",
      "id" : "$PID",
      "name" : "bottega",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON

# The fake's answer to «Read with AI»: a pipeline with the plugin's agent.
cat > $PROP <<'TXT'
Ho letto CLAUDE.md e gli agenti. Ecco la proposta:
```json
{
  "pipeline": {
    "id": "revisione",
    "name": "Revisione di sicurezza",
    "goal": "Rivedere il diff prima del rilascio",
    "nodes": [
      { "kind": "step", "id": "rivedi", "actor": { "type": "agent", "agentId": "revisore-sicurezza" }, "role": "Cerca falle" },
      { "kind": "gate", "id": "g-ok", "label": "Va bene così?", "owner": { "type": "user" }, "schema": "HITL" }
    ],
    "edges": [ { "from": "rivedi", "to": "g-ok", "kind": "handoff" } ]
  },
  "spec": "# Revisione\n",
  "questions": [],
  "weaknesses": [],
  "note": "Usa l'agente del plugin installato."
}
```
TXT

# Fingerprints of the fake HOME and the project: the smoke must change nothing.
snap() { (cd $1 && find . -print0 | sort -z | xargs -0 stat -f '%N %z %m' 2>/dev/null) | shasum | cut -c1-16 }
h0=$(snap $H); p0=$(snap $P)

t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CORTEX_CLAUDE_PLUGINS_DIR \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE CORTEX_TRASH_DIR=$T \
  FAKE_CLAUDE_SCENARIO=pipeline FAKE_CLAUDE_LOG=$LOG FAKE_CLAUDE_PROPOSAL=$PROP \
  CORTEX_SMOKE=t9 $BIN 2>/tmp/cortex-tauri-t9.stderr)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "t9: $line"
echo "t9: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in /tmp/cortex-tauri-t9.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok",'* ]] || { echo "  FAILED: report not ok"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

check=$(/usr/bin/python3 -I - "$line" "$P" "$LOG" "$H" "$T" "$SECRET" <<'PY'
import json, os, sys
line, proj, log, home, trash, secret = sys.argv[1:]
problems = []
try:
    r = json.loads(line)
except Exception:
    print("no unreadable report"); sys.exit()
for k in ("noteTableLive", "noteTableRead", "sourcePipes", "mapAgent", "noRemoteBadge", "proposalValid", "inventoryAgent", "nodeOrigin", "noRemoteText", "noRepeats", "originMarketplace", "locationLocal", "runnable"):
    if r.get(k) is not True: problems.append(f"{k}={r.get(k)}")
if os.path.realpath(r.get("pluginsDir", "")) != os.path.realpath(os.path.join(home, ".claude/plugins")):
    problems.append(f"pluginsDir={r.get('pluginsDir')}")
text = open(log).read() if os.path.exists(log) else ""
turns = []
for b in text.split("--fine--\n"):
    if not b.strip(): continue
    a, cwd = b.split("--cwd--\n")
    turns.append(([x.replace("\x1e", "\n") for x in a.split("\n")], cwd.strip()))
after = lambda args, f: args[args.index(f) + 1] if f in args else None
if len(turns) != 1: problems.append(f"turns={len(turns)}")
for args, cwd in turns:
    p = after(args, "-p") or ""
    if not p.startswith("Read with AI"): problems.append("unexpected turn")
    if "revisore-sicurezza" not in p: problems.append("the inventory lacks the plugin's agent")
    if after(args, "--tools") != "Read,Glob,Grep": problems.append(f"tools={after(args, '--tools')}")
    if os.path.realpath(cwd) != os.path.realpath(proj): problems.append(f"read in {cwd}")
if secret in text or "rubato" in text: problems.append("the trap in projects got into the prompt")
if os.listdir(trash): problems.append("Trash touched")
print("ok" if not problems else "no " + " ".join(problems))
PY
)
echo "t9: disk $check"
[[ $check == ok ]] || { echo "  FAILED: checks from outside"; fail=1 }
[[ $(snap $H) == $h0 ]] || { echo "  FAILED: the fake HOME changed"; fail=1 }
[[ $(snap $P) == $p0 ]] || { echo "  FAILED: the project changed"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
exit $fail
