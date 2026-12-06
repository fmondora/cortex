#!/bin/zsh
# T3 smoke: Attentions live. /tmp only: CORTEX_DATA_DIR=/tmp/cortex-tauri-t3, fake HOME in /tmp,
# shell /bin/sh. The terminal opens the `gemini` program, which in agents.json points to a fake agent
# in /tmp: it prints a line, rings the bell (BEL) and goes silent. Never the real `claude`
# (CORTEX_CLAUDE_BIN points to the fake, not used here anyway) nor other real agents (agents' PATH
# fixed to /usr/bin:/bin).
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=3F2504E0-4F89-11D3-9A0C-0305E82C3301
H=/tmp/cortex-tauri-t3-home
D=${CORTEX_DATA_DIR:-/tmp/cortex-tauri-t3}
[[ $D == /tmp/* ]] || { echo "CORTEX_DATA_DIR must be in /tmp"; exit 2 }
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }

rm -rf $H $D && mkdir -p $H $D/progetti/alfa $D/bin
print -r -- "# alfa" > $D/progetti/alfa/README.md
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-11-02T09:15:00Z",
      "id" : "$PID",
      "name" : "alfa",
      "rootPath" : "${D//\//\\/}\/progetti\/alfa"
    }
  ],
  "version" : 1
}
JSON
print -r -- '{ "shellPath" : "/bin/sh" }' > $D/terminal-settings.json
cat > $D/bin/fake-gemini <<'SH'
#!/bin/sh
# Fake agent: with --version answers and exits; otherwise prints, rings the bell and waits.
[ "$1" = "--version" ] && { echo "fake-gemini 1.0"; exit 0; }
echo "fake gemini: ready"
printf 'waiting for an answer\a\n'
exec sleep 60
SH
chmod +x $D/bin/fake-gemini
cat > $D/agents.json <<JSON
{
  "providers" : [
    {
      "arguments" : [],
      "environment" : {},
      "executable" : "${D//\//\\/}\/bin\/fake-gemini",
      "kind" : "gemini",
      "name" : "Gemini"
    }
  ],
  "version" : 1
}
JSON

t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE \
  CORTEX_SMOKE=attention $BIN 2>/tmp/cortex-tauri-t3.stderr)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "attention: $line"
echo "attention: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in /tmp/cortex-tauri-t3.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok","created":true,"persistedOpen":true,"resolved":true,"kind":"terminalBell"}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 30000 )) || { echo "  FAILED: over 30 s"; fail=1 }

# The file, read back from outside: a single Attention, from the terminal, resolved, in Swift's format.
af=$D/attentions.json
check=$(/usr/bin/python3 - "$af" "$PID" <<'PY'
import json, sys
text = open(sys.argv[1]).read()
f = json.loads(text)
items = f["items"]
ok = (
    f["version"] == 1
    and len(items) == 1
    and items[0]["kind"] == "terminalBell"
    and items[0]["source"]["type"] == "terminal"
    and items[0]["projectId"] == sys.argv[2]
    and "resolvedAt" in items[0]
    and '" : ' in text
)
print("ok" if ok else "no", items[0]["title"] if items else "-")
PY
)
echo "attention: file $af: $check"
[[ $check == ok* ]] || { echo "  FAILED: unexpected attentions.json"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
left=$(pgrep -f "$D/bin/fake-gemini" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left fake agents left"; pkill -f "$D/bin/fake-gemini"; fail=1 }
exit $fail
