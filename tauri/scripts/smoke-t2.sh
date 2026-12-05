#!/bin/zsh
# Smoke di T2: terminale e Sessioni dal vivo. Solo /tmp: CORTEX_DATA_DIR=/tmp/cortex-tauri-t2 (e
# -session), HOME finto in /tmp, git senza configurazione globale o di sistema dell'utente, shell
# /bin/sh, agente finto in /tmp. Mai il `claude` vero (CORTEX_CLAUDE_BIN punta al finto, comunque
# non usato qui) né altri agenti reali (PATH degli agenti fisso a /usr/bin:/bin).
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "manca $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=3F2504E0-4F89-11D3-9A0C-0305E82C3301
H=/tmp/cortex-tauri-t2-home
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }

projects() { # $1 = cartella dati
  cat > $1/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-11-02T09:15:00Z",
      "id" : "$PID",
      "name" : "alfa",
      "rootPath" : "${1//\//\\/}\/progetti\/alfa"
    }
  ],
  "version" : 1
}
JSON
}

run() { # $1 = cartella dati, $2 = modo, $3 = file stderr
  env -u CORTEX_WRITE_REAL_DATA -u GIT_DIR -u GIT_WORK_TREE \
    HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
    GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 GIT_TERMINAL_PROMPT=0 \
    CORTEX_DATA_DIR=$1 CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE \
    CORTEX_SMOKE=$2 $BIN 2>$3
}

rm -rf $H && mkdir -p $H

# ---------- terminal: /bin/sh nel progetto, echo cortex-ok dal Channel, chiusura ----------
D=/tmp/cortex-tauri-t2
rm -rf $D && mkdir -p $D/progetti/alfa
print -r -- "# alfa" > $D/progetti/alfa/README.md
projects $D
print -r -- '{ "shellPath" : "/bin/sh" }' > $D/terminal-settings.json
t0=$(ms)
out=$(run $D terminal /tmp/cortex-tauri-t2.stderr)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "terminal: $line"
echo "terminal: uscita $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FALLITO: codice $code (stderr in /tmp/cortex-tauri-t2.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok","received":true,"closed":true,"terminalsFile":true}' ]] || { echo "  FALLITO: riga inattesa"; fail=1 }
(( t1 - t0 < 30000 )) || { echo "  FALLITO: oltre 30 s"; fail=1 }
tf=$D/terminals/$PID.json
compact=$(tr -d ' \n' < $tf 2>/dev/null)
echo "terminal: file $tf: $compact"
[[ $compact == *'"terminals":[]'* ]] || { echo "  FALLITO: $tf non vuoto"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FALLITO: .instance.lock non rimosso"; fail=1 }
left=$(pgrep -f "cortex-tauri-t2/progetti" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FALLITO: $left processi rimasti"; fail=1 }

# ---------- session: agente finto, diff, Approva (merge --no-ff) in un repo fixture ----------
S=/tmp/cortex-tauri-t2-session
R=$S/progetti/alfa
rm -rf $S /tmp/cortex-tauri-t2-session-wt && mkdir -p $R $S/bin
projects $S
g() { env GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 HOME=$H /usr/bin/git -C $R "$@" }
g init -q -b main
g config user.name "Prova Smoke"
g config user.email "smoke@example.invalid"
g config commit.gpgsign false
g config core.hooksPath /dev/null
print -r -- "# alfa" > $R/README.md
g add -A && g commit -q -m "Commit iniziale"
cat > $S/bin/agente-finto <<'SH'
#!/bin/sh
# Agente finto: con «crea…» scrive pagina.md nel worktree e committa; con --version risponde ed esce.
[ "$1" = "--version" ] && { echo "agente-finto 1.0"; exit 0; }
echo "agente finto: $1"
case "$1" in
  crea*) printf 'ciao\nmondo\n' > pagina.md && git add -A && git commit -q -m "Pagina dall'agente" && echo fatto ;;
esac
SH
chmod +x $S/bin/agente-finto
cat > $S/agents.json <<JSON
{
  "providers" : [
    {
      "arguments" : [ "{prompt}" ],
      "environment" : {},
      "executable" : "${S//\//\\/}\/bin\/agente-finto",
      "kind" : "custom",
      "name" : "Agente finto"
    }
  ],
  "version" : 1
}
JSON
base=$(g rev-parse HEAD)
t0=$(ms)
out=$(run $S session /tmp/cortex-tauri-t2-session.stderr)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "session: $line"
echo "session: uscita $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FALLITO: codice $code (stderr in /tmp/cortex-tauri-t2-session.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok","status":"completed","diffFiles":1,"mergeParents":2,"worktreeRemoved":true,"branchRemoved":true}' ]] || { echo "  FALLITO: riga inattesa"; fail=1 }
(( t1 - t0 < 30000 )) || { echo "  FALLITO: oltre 30 s"; fail=1 }
parents=( $(g rev-list --parents -n 1 HEAD) )
[[ ${parents[2]} == $base ]] || { echo "  FALLITO: il primo genitore del merge non è la base"; fail=1 }
[[ $(cat $R/pagina.md 2>/dev/null) == $'ciao\nmondo' ]] || { echo "  FALLITO: pagina.md non unita"; fail=1 }
echo "session: merge $(g log -1 --format='%h «%s»') con genitori ${parents[2,-1]}"
logs=( $S/logs/*.log(N) )
(( ${#logs} == 1 )) && grep -q fatto $logs[1] || { echo "  FALLITO: log della sessione mancante"; fail=1 }
echo "session: log ${logs[1]:t} ($(wc -l < ${logs[1]} | tr -d ' ') righe)"
[[ -z $(g status --porcelain) ]] || { echo "  FALLITO: repo sporco dopo il merge"; fail=1 }
[[ -e $S/.instance.lock ]] && { echo "  FALLITO: .instance.lock non rimosso"; fail=1 }
exit $fail
