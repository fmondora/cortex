#!/bin/zsh
# T2 smoke: terminal and Sessions live. /tmp only: CORTEX_DATA_DIR=/tmp/cortex-tauri-t2 (and
# -session), fake HOME in /tmp, git without the user's global or system configuration, shell
# /bin/sh, fake agent in /tmp. Never the real `claude` (CORTEX_CLAUDE_BIN points to the fake, not
# used here anyway) nor other real agents (agents' PATH fixed to /usr/bin:/bin).
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=3F2504E0-4F89-11D3-9A0C-0305E82C3301
H=/tmp/cortex-tauri-t2-home
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }

projects() { # $1 = data folder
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

run() { # $1 = data folder, $2 = mode, $3 = stderr file
  env -u CORTEX_WRITE_REAL_DATA -u GIT_DIR -u GIT_WORK_TREE \
    HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
    GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 GIT_TERMINAL_PROMPT=0 \
    CORTEX_DATA_DIR=$1 CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE \
    CORTEX_SMOKE=$2 $BIN 2>$3
}

rm -rf $H && mkdir -p $H

# ---------- terminal: /bin/sh in the project, echo cortex-ok from the Channel, close ----------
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
echo "terminal: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in /tmp/cortex-tauri-t2.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok","received":true,"closed":true,"terminalsFile":true}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 30000 )) || { echo "  FAILED: over 30 s"; fail=1 }
tf=$D/terminals/$PID.json
compact=$(tr -d ' \n' < $tf 2>/dev/null)
echo "terminal: file $tf: $compact"
[[ $compact == *'"terminals":[]'* ]] || { echo "  FAILED: $tf not empty"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
left=$(pgrep -f "cortex-tauri-t2/progetti" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left"; fail=1 }

# ---------- session: fake agent, diff, Approve (merge --no-ff) in a fixture repo ----------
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
cat > $S/bin/fake-agent <<'SH'
#!/bin/sh
# Fake agent: with `crea…` writes pagina.md in the worktree and commits; with --version answers and exits.
[ "$1" = "--version" ] && { echo "fake-agent 1.0"; exit 0; }
echo "fake agent: $1"
case "$1" in
  crea*) printf 'ciao\nmondo\n' > pagina.md && git add -A && git commit -q -m "Pagina dall'agente" && echo fatto ;;
esac
SH
chmod +x $S/bin/fake-agent
cat > $S/agents.json <<JSON
{
  "providers" : [
    {
      "arguments" : [ "{prompt}" ],
      "environment" : {},
      "executable" : "${S//\//\\/}\/bin\/fake-agent",
      "kind" : "custom",
      "name" : "Fake agent"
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
echo "session: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in /tmp/cortex-tauri-t2-session.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok","status":"completed","diffFiles":1,"mergeParents":2,"worktreeRemoved":true,"branchRemoved":true}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 30000 )) || { echo "  FAILED: over 30 s"; fail=1 }
parents=( $(g rev-list --parents -n 1 HEAD) )
[[ ${parents[2]} == $base ]] || { echo "  FAILED: the merge's first parent is not the base"; fail=1 }
[[ $(cat $R/pagina.md 2>/dev/null) == $'ciao\nmondo' ]] || { echo "  FAILED: pagina.md not merged"; fail=1 }
echo "session: merge $(g log -1 --format='%h «%s»') with parents ${parents[2,-1]}"
logs=( $S/logs/*.log(N) )
(( ${#logs} == 1 )) && grep -q fatto $logs[1] || { echo "  FAILED: session log missing"; fail=1 }
echo "session: log ${logs[1]:t} ($(wc -l < ${logs[1]} | tr -d ' ') lines)"
[[ -z $(g status --porcelain) ]] || { echo "  FAILED: dirty repo after the merge"; fail=1 }
[[ -e $S/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
exit $fail
