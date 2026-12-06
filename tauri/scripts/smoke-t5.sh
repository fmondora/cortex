#!/bin/zsh
# Smoke di T5: bot come cartella, finestra nascosta. Solo /tmp: CORTEX_DATA_DIR=/tmp/cortex-tauri-t5,
# HOME finto in /tmp, Cestino finto in /tmp, progetto fixture in /tmp. Dall'interfaccia: crea un bot
# dal template «Tester», lo abilita sul progetto, «Esegui ora». Il Claude finto (scenario bot_mcp)
# legge --mcp-config e parla con il server `cortex_*` attraverso il relay dell'app: chiede
# cortex_propose sul progetto e cortex_remember. Rust rilegge registro, Attenzioni e bot.json;
# qui si controllano da fuori anche gli argomenti del turno e che non resti niente in .run/.
# Mai il `claude` vero: CORTEX_CLAUDE_BIN punta al finto.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "manca $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=5B0C7A1E-2D3F-4A5B-8C6D-7E8F9A0B1C2D
H=/tmp/cortex-tauri-t5-home
D=${CORTEX_DATA_DIR:-/tmp/cortex-tauri-t5}
[[ $D == /tmp/* ]] || { echo "CORTEX_DATA_DIR deve stare in /tmp"; exit 2 }
P=/tmp/cortex-tauri-t5-progetto
P2=/tmp/cortex-tauri-t5-altro
PID2=6C1D8B2F-3E4A-4B6C-9D7E-8F9A0B1C2D3E
T=/tmp/cortex-tauri-t5-cestino
LOG=/tmp/cortex-tauri-t5-argv.log
IN=/tmp/cortex-tauri-t5-mcp-in.jsonl
OUT=/tmp/cortex-tauri-t5-mcp-out.jsonl
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }

rm -rf $H $D $P $P2 $T $LOG $IN $OUT && mkdir -p $H $D $P $P2 $T
print -r -- "# Progetto di prova" > $P/README.md
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-05T09:15:00Z",
      "id" : "$PID",
      "name" : "prova",
      "rootPath" : "${P//\//\\/}"
    },
    {
      "dateAdded" : "2026-12-05T09:16:00Z",
      "id" : "$PID2",
      "name" : "altro",
      "rootPath" : "${P2//\//\\/}"
    }
  ],
  "version" : 1
}
JSON
# Le richieste del finto al server, oltre a initialize e tools/list.
cat > $IN <<JSONL
{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"cortex_project_status","arguments":{"projectID":"$PID"}}}
{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"cortex_propose","arguments":{"projectID":"$PID","action":"Aggiorna il README","motivo":"è di una riga"}}}
{"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"cortex_start_session","arguments":{"projectID":"$PID2","prompt":"x"}}}
{"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"cortex_remember","arguments":{"testo":"Il progetto prova ha solo il README."}}}
JSONL

t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE CORTEX_TRASH_DIR=$T \
  FAKE_CLAUDE_SCENARIO=bot_mcp FAKE_CLAUDE_LOG=$LOG FAKE_CLAUDE_MCP=$IN FAKE_CLAUDE_MCP_OUT=$OUT \
  CORTEX_SMOKE=bot $BIN 2>/tmp/cortex-tauri-t5.stderr)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "bot: $line"
echo "bot: uscita $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FALLITO: codice $code (stderr in /tmp/cortex-tauri-t5.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok",'* ]] || { echo "  FALLITO: rapporto non ok"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FALLITO: oltre 60 s"; fail=1 }

# Da fuori: un turno solo, nella cartella del bot, sola lettura + server cortex del turno; le
# risposte del server (rifiuto fuori dai progetti abilitati compreso); niente rimasto in .run/;
# bot.json e la cartella al posto giusto; Cestino intatto.
check=$(/usr/bin/python3 - "$D" "$LOG" "$OUT" "$P" "$T" <<'PY'
import json, os, sys
data, log, out, proj, trash = sys.argv[1:]
problems = []
text = open(log).read() if os.path.exists(log) else ""
turns = [b for b in text.split("--fine--\n") if b.strip()]
if len(turns) != 1:
    problems.append(f"turni={len(turns)}")
else:
    args_part, cwd = turns[0].split("--cwd--\n")
    args = args_part.splitlines()
    after = lambda f: args[args.index(f) + 1] if f in args else None
    bots = os.path.join(data, "bots")
    slugs = [s for s in os.listdir(bots) if os.path.isfile(os.path.join(bots, s, "bot.json"))]
    if slugs != ["tester"]:
        problems.append(f"cartelle={slugs}")
    if os.path.realpath(cwd.strip()) != os.path.realpath(os.path.join(bots, "tester")):
        problems.append(f"cwd={cwd.strip()}")
    if after("--tools") != "Read,Glob,Grep": problems.append(f"tools={after('--tools')}")
    if "--strict-mcp-config" not in args: problems.append("manca --strict-mcp-config")
    dis = (after("--disallowedTools") or "").split()
    if not {"Bash", "Edit", "Write"} <= set(dis): problems.append(f"disallowed={dis}")
    if after("--add-dir") is None or os.path.realpath(after("--add-dir")) != os.path.realpath(proj): problems.append(f"add-dir={after('--add-dir')}")
    if after("--permission-mode") != "default": problems.append(f"mode={after('--permission-mode')}")
    cfg = after("--mcp-config")
    if not cfg or os.path.exists(cfg): problems.append("configurazione MCP rimasta")
resp = {}
for l in (open(out).read().splitlines() if os.path.exists(out) else []):
    try:
        r = json.loads(l); resp[r.get("id")] = r
    except Exception:
        pass
if resp.get(0, {}).get("result", {}).get("serverInfo", {}).get("name") != "cortex": problems.append("initialize")
if resp.get(11, {}).get("result", {}).get("isError") is not False: problems.append("propose")
r12 = resp.get(12, {}).get("result", {})
if not (r12.get("isError") and r12["content"][0]["text"].startswith("Rifiutato")): problems.append("rifiuto fuori progetto")
run = os.path.join(data, ".run")
if os.path.isdir(run) and os.listdir(run): problems.append(f".run={os.listdir(run)}")
if os.listdir(trash): problems.append("Cestino toccato")
print("ok" if not problems else "no " + " ".join(problems))
PY
)
echo "bot: disco $check"
[[ $check == ok ]] || { echo "  FALLITO: controlli da fuori"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FALLITO: .instance.lock non rimosso"; fail=1 }
exit $fail
