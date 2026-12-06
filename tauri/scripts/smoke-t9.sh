#!/bin/zsh
# Smoke di T9: tabelle Markdown e origine degli agenti, finestra nascosta. Solo /tmp:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t9, HOME finto /tmp/cortex-tauri-t9-home con una cache dei plugin
# di Claude Code finta (`.claude/plugins/installed_plugins.json` + `cache/bottega/revisori/2.1.0`) e,
# accanto, un `.claude/projects` trappola (raggiunto anche da un link nella cache) che non va mai letto.
# Dall'interfaccia: la nota con una tabella GFM è una <table> in Live e Lettura (in Sorgente restano i
# `|`); in Chat, File, Mappa, «Leggi con l'AI» e Nuova sessione nessun tab ha il nome del titolo
# né un livello ripete il padre (T9 §3); la mappa elenca l'agente del plugin con «da marketplace bottega · locale», nessun «remoto»;
# «Leggi con l'AI» (risposta del Claude finto) lo usa e la proposta è valida. Rust ricontrolla dal
# disco (scansione dell'app con la cache del HOME finto, agente eseguibile da un giro); qui, da fuori:
# un solo turno del finto, in sola lettura, nella cartella del progetto, senza il testo della trappola;
# il HOME finto e il progetto non cambiano.
# Mai il `claude` vero: CORTEX_CLAUDE_BIN punta al finto.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "manca $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=B0773A9A-7C1E-4B2A-9D3F-0A1B2C3D4E59
H=/tmp/cortex-tauri-t9-home
D=${CORTEX_DATA_DIR:-/tmp/cortex-tauri-t9}
[[ $D == /tmp/* ]] || { echo "CORTEX_DATA_DIR deve stare in /tmp"; exit 2 }
P=/tmp/cortex-tauri-t9-bottega
T=/tmp/cortex-tauri-t9-cestino
LOG=/tmp/cortex-tauri-t9-argv.log
PROP=/tmp/cortex-tauri-t9-proposta.txt
SECRET=SEGRETO-DI-PROJECTS-T9
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }

rm -rf $H $D $P $T $LOG $LOG.lock $PROP && mkdir -p $H $D $T $P/note $P/.claude

# Il progetto: il marketplace «bottega» sta fuori dal repo (github), il plugin è abilitato qui.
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

# La cache dei plugin di Claude Code nel HOME finto.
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

# La risposta del finto a «Leggi con l'AI»: una pipeline con l'agente del plugin.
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

# Le impronte di HOME finto e progetto: lo smoke non deve cambiare niente.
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
echo "t9: uscita $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FALLITO: codice $code (stderr in /tmp/cortex-tauri-t9.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok",'* ]] || { echo "  FALLITO: rapporto non ok"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FALLITO: oltre 60 s"; fail=1 }

check=$(/usr/bin/python3 -I - "$line" "$P" "$LOG" "$H" "$T" "$SECRET" <<'PY'
import json, os, sys
line, proj, log, home, trash, secret = sys.argv[1:]
problems = []
try:
    r = json.loads(line)
except Exception:
    print("no rapporto illeggibile"); sys.exit()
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
if len(turns) != 1: problems.append(f"turni={len(turns)}")
for args, cwd in turns:
    p = after(args, "-p") or ""
    if not p.startswith("Leggi con l'AI"): problems.append("turno inatteso")
    if "revisore-sicurezza" not in p: problems.append("l'inventario non ha l'agente del plugin")
    if after(args, "--tools") != "Read,Glob,Grep": problems.append(f"tools={after(args, '--tools')}")
    if os.path.realpath(cwd) != os.path.realpath(proj): problems.append(f"lettura in {cwd}")
if secret in text or "rubato" in text: problems.append("la trappola in projects è entrata nel prompt")
if os.listdir(trash): problems.append("Cestino toccato")
print("ok" if not problems else "no " + " ".join(problems))
PY
)
echo "t9: disco $check"
[[ $check == ok ]] || { echo "  FALLITO: controlli da fuori"; fail=1 }
[[ $(snap $H) == $h0 ]] || { echo "  FALLITO: il HOME finto è cambiato"; fail=1 }
[[ $(snap $P) == $p0 ]] || { echo "  FALLITO: il progetto è cambiato"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FALLITO: .instance.lock non rimosso"; fail=1 }
exit $fail
