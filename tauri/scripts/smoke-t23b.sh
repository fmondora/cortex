#!/bin/zsh
# T23b smoke: talking to Cortex. /tmp only: CORTEX_DATA_DIR=/tmp/cortex-tauri-t23b, fake HOME and Trash in
# /tmp, an area folder in /tmp with `kpi-acqua.md` and two notes named `budget` in different folders.
# Never the real `claude`: CORTEX_CLAUDE_BIN points to the fake one (scenario `cortex`, which calls
# `cortex_pin_note { note }` on the turn's `cortex` server through the app's relay). No Keychain.
# «@cortex pinna kpi-acqua» in an area chat: the note is in the Pinned group within 500 ms of the tool
# result; the toast's Undo removes it; «@cortex pinna budget» answers `ambiguous` and pins nothing.
# Then: the Cortex turns' argv (only the `cortex` server, no built-in tools, `<data>/cortex/` as the
# folder, `0700`), the action log, the notes' bytes and `projects.json` unchanged.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=$PWD/src-tauri/tests/fixtures/fake-claude
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=7D2E3F4A-5B6C-4D7E-8F90-1A2B3C4D5E6F
D=/tmp/cortex-tauri-t23b
H=/tmp/cortex-tauri-t23b-home
P=/tmp/cortex-tauri-t23b-area
TRASH=/tmp/cortex-tauri-t23b-trash
LOG=/tmp/cortex-tauri-t23b.argv
OUT=/tmp/cortex-tauri-t23b.mcp
ERR=/tmp/cortex-tauri-t23b.stderr
rm -rf $D $H $P $TRASH $LOG $OUT && mkdir -p $D $H $P
/usr/bin/python3 -I - "$P" <<'PY'
import os, sys
root = sys.argv[1]
notes = {
    "kpi-acqua.md": "# KPI acqua\n\nWater use per site.\n",
    "a/budget.md": "# Budget of A\n",
    "b/budget.md": "# Budget of B\n",
}
for name, text in notes.items():
    path = os.path.join(root, name)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(text)
PY
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-08T09:15:00Z",
      "id" : "$PID",
      "name" : "water",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON
sum_before=$(cd $P && shasum kpi-acqua.md a/budget.md b/budget.md; shasum $D/projects.json)

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
: > $ERR
t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE CORTEX_TRASH_DIR=$TRASH \
  CORTEX_SECRET_BACKEND=memory FAKE_CLAUDE_SCENARIO=cortex FAKE_CLAUDE_LOG=$LOG FAKE_CLAUDE_MCP_OUT=$OUT \
  CORTEX_SMOKE=talk-to-cortex $BIN 2>>$ERR)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "talk-to-cortex: $line"
echo "talk-to-cortex: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","pinnedMs":'<0-500>',"undone":true,"ambiguousActed":0}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

# The Cortex turns: two, each with only the `cortex` server and no built-in tools, in <data>/cortex.
/usr/bin/python3 -I - "$LOG" "$D" <<'PY' || fail=1
import os, sys
log, data = sys.argv[1], sys.argv[2]
blocks = [b for b in open(log).read().split("--fine--\n") if b.strip()]
home = os.path.realpath(os.path.join(data, "cortex"))
turns = 0
for b in blocks:
    args, cwd = b.split("--cwd--\n")
    args = [a.replace("\x1e", "\n") for a in args.split("\n")[:-1]]
    after = lambda f: args[args.index(f) + 1] if f in args else None
    if after("--allowedTools") != "mcp__cortex":
        continue
    turns += 1
    ok = (after("--tools") == "" and "--strict-mcp-config" in args and cwd.strip() == home
          and "Answer in the language the user writes in." in (after("--append-system-prompt") or "")
          and not args[1].startswith("@cortex"))
    if not ok:
        print("  FAILED: a Cortex turn's argv", args, cwd.strip())
        sys.exit(1)
if turns != 2:
    print(f"  FAILED: {turns} Cortex turns, expected 2")
    sys.exit(1)
mode = os.stat(home).st_mode & 0o777
if mode != 0o700:
    print(f"  FAILED: {home} mode {oct(mode)}")
    sys.exit(1)
print("talk-to-cortex: 2 Cortex turns, --tools \"\", only mcp__cortex, --strict-mcp-config, cwd <data>/cortex (0700)")
PY
# The handler listed only Cortex's tools, through the relay.
grep -q '"name":"cortex_pin_note"' $OUT 2>/dev/null || { echo "  FAILED: no tools/list in $OUT"; fail=1 }
grep -q 'cortex_send_to_chat\|cortex_open_terminal\|cortex_start_session' $OUT && { echo "  FAILED: a non-Cortex tool was listed"; fail=1 }
# The action log: the pin and its undo, nothing for the ambiguous name.
[[ $(grep -c '"tool":"cortex_pin_note"' $D/cortex/actions.jsonl 2>/dev/null) == 2 ]] || { echo "  FAILED: actions.jsonl lines"; fail=1 }
[[ $(grep -c '"undoneAt"' $D/cortex/actions.jsonl 2>/dev/null) == 1 ]] || { echo "  FAILED: the undo is not in actions.jsonl"; fail=1 }

sum_after=$(cd $P && shasum kpi-acqua.md a/budget.md b/budget.md; shasum $D/projects.json)
[[ $sum_after == $sum_before ]] || { echo "  FAILED: the notes or projects.json changed"; fail=1 }
extra=$(cd $P && find . -type f | grep -vxE './kpi-acqua.md|./a/budget.md|./b/budget.md')
[[ -z $extra ]] || { echo "  FAILED: new files in the area: $extra"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left"; fail=1 }
exit $fail
