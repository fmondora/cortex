#!/bin/zsh
# Smoke di T6: mappa del sistema agentico, finestra nascosta. Solo /tmp: CORTEX_DATA_DIR=/tmp/cortex-tauri-t6,
# HOME finto in /tmp (con un ~/.claude/agents finto che la mappa NON deve leggere), Cestino finto,
# quattro progetti fixture in /tmp: ricco, minimale, vuoto, grande (5.000 file).
# Dall'interfaccia: chat e bot veri che citano il revisore («Usato da»), mappa con i conteggi,
# conflitto sul salvataggio di un agente (banner, niente scritto), stato vuoto, scansione del repo
# grande sotto 300 ms. Da fuori: il file in conflitto è quello scritto da fuori, il server MCP
# dichiarato non è mai partito, niente di ~/.claude finito nella mappa.
# Mai il `claude` vero: CORTEX_CLAUDE_BIN punta al finto (e qui non serve nemmeno un turno).
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "manca $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

H=/tmp/cortex-tauri-t6-home
D=${CORTEX_DATA_DIR:-/tmp/cortex-tauri-t6}
[[ $D == /tmp/* ]] || { echo "CORTEX_DATA_DIR deve stare in /tmp"; exit 2 }
R=/tmp/cortex-tauri-t6-ricco
M=/tmp/cortex-tauri-t6-minimale
V=/tmp/cortex-tauri-t6-vuoto
G=/tmp/cortex-tauri-t6-grande
T=/tmp/cortex-tauri-t6-cestino
MARK=/tmp/cortex-tauri-t6-mcp-partito
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }

rm -rf $H $D $R $M $V $G $T $MARK && mkdir -p $H/.claude/agents $D $R $M $V $G $T

# ~/.claude finto: se la mappa lo leggesse, «fuori-segreto» comparirebbe nel rapporto.
printf -- '---\nname: fuori-segreto-utente\ndescription: non deve uscire\n---\n' > $H/.claude/agents/utente.md

# Progetto ricco.
mkdir -p $R/.claude/agents $R/.claude/commands $R/.claude/skills/stile $R/.claude/agent-memory/revisore $R/.qwen/agents
print -r -- "# Regole del progetto" > $R/CLAUDE.md
print -r -- "# Regole per Codex" > $R/AGENTS.md
printf -- '---\nname: revisore\ndescription: Rivede i diff\nmodel: sonnet\ntools: Read, Grep\nmemory: project\n---\nSei il revisore.\n' > $R/.claude/agents/revisore.md
printf -- '---\nname: tester\ndescription: Scrive i test\n---\nScrivi i test.\n' > $R/.claude/agents/tester.md
printf -- '---\nname: traduttore\ndescription: Traduce\n---\n' > $R/.qwen/agents/traduttore.md
# Un link che porta in ~/.claude: va scartato, non seguito.
ln -s $H/.claude/agents/utente.md $R/.claude/agents/utente.md
printf -- '---\ndescription: Sistema un bug\n---\nSistema $ARGUMENTS\n' > $R/.claude/commands/fix.md
printf -- '---\nname: stile\ndescription: Lo stile di casa\n---\n' > $R/.claude/skills/stile/SKILL.md
print -r -- "- Il modulo pagamenti è fragile." > $R/.claude/agent-memory/revisore/MEMORY.md
# Un server MCP che, se partisse, lascerebbe un segno: non deve partire mai.
cat > $R/.mcp.json <<JSON
{ "mcpServers": { "docs": { "command": "/bin/sh", "args": ["-c", "touch $MARK"] } } }
JSON
cat > $R/.claude/settings.json <<'JSON'
{ "hooks": { "PostToolUse": [ { "matcher": "Edit", "hooks": [ { "type": "command", "command": "echo fatto" } ] } ] } }
JSON

# Progetto minimale e vuoto.
print -r -- "# Solo istruzioni" > $M/CLAUDE.md
print -r -- "niente di agentico" > $V/LEGGIMI.txt

# Repo grande: 5.000 file sparsi e qualche agente.
/usr/bin/python3 -I - "$G" <<'PY'
import os, sys
root = sys.argv[1]
for i in range(5000):
    d = os.path.join(root, "src", f"m{i // 100:02d}", f"s{i // 10 % 10}")
    os.makedirs(d, exist_ok=True)
    open(os.path.join(d, f"f{i}.txt"), "w").write("x\n")
os.makedirs(os.path.join(root, ".claude", "agents"), exist_ok=True)
for n in ("uno", "due", "tre"):
    open(os.path.join(root, ".claude", "agents", f"{n}.md"), "w").write(f"---\nname: {n}\ndescription: agente {n}\n---\n")
open(os.path.join(root, "CLAUDE.md"), "w").write("# Grande\n")
PY

proj() { print -r -- "    { \"dateAdded\" : \"2026-12-06T09:1$1:00Z\", \"id\" : \"$2\", \"name\" : \"$3\", \"rootPath\" : \"${4//\//\\/}\" }" }
cat > $D/projects.json <<JSON
{
  "projects" : [
$(proj 1 7A1B2C3D-4E5F-4061-8293-A4B5C6D7E8F9 ricco $R),
$(proj 2 8B2C3D4E-5F60-4172-93A4-B5C6D7E8F9A0 minimale $M),
$(proj 3 9C3D4E5F-6071-4283-A4B5-C6D7E8F9A0B1 vuoto $V),
$(proj 4 AD4E5F60-7182-4394-B5C6-D7E8F9A0B1C2 grande $G)
  ],
  "version" : 1
}
JSON

t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE CORTEX_TRASH_DIR=$T \
  CORTEX_SMOKE=agentic $BIN 2>/tmp/cortex-tauri-t6.stderr)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "agentic: $line"
echo "agentic: uscita $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FALLITO: codice $code (stderr in /tmp/cortex-tauri-t6.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok",'* ]] || { echo "  FALLITO: rapporto non ok"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FALLITO: oltre 60 s"; fail=1 }

# Da fuori: conteggi del progetto ricco, nessuna fuga da ~/.claude, MCP mai partito, il file in
# conflitto è quello scritto da fuori, Cestino intatto.
check=$(/usr/bin/python3 -I - "$line" "$R" "$MARK" "$T" <<'PY'
import json, os, sys
line, ricco, mark, trash = sys.argv[1:]
problems = []
try:
    r = json.loads(line)
except Exception:
    print("no rapporto illeggibile"); sys.exit()
c = r.get("counts", {})
for k, v in {"agents": 3, "instructions": 2, "mcp": 1}.items():
    if c.get(k) != v:
        problems.append(f"{k}={c.get(k)}")
if r.get("homeLeak") is not False: problems.append("homeLeak")
if r.get("mcpStates") != ["non provato"]: problems.append(f"mcp={r.get('mcpStates')}")
if os.path.exists(mark): problems.append("server MCP partito")
if r.get("bigAgents") != 3: problems.append(f"bigAgents={r.get('bigAgents')}")
if not r.get("saveRefused"): problems.append("salvataggio non rifiutato")
if "cambiato da fuori" not in open(os.path.join(ricco, ".claude/agents/revisore.md")).read(): problems.append("conflitto sovrascritto")
if os.listdir(trash): problems.append("Cestino toccato")
print("ok" if not problems else "no " + " ".join(problems))
PY
)
echo "agentic: disco $check"
[[ $check == ok ]] || { echo "  FALLITO: controlli da fuori"; fail=1 }
[[ -L $R/.claude/agents/utente.md ]] || { echo "  FALLITO: link toccato"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FALLITO: .instance.lock non rimosso"; fail=1 }
exit $fail
