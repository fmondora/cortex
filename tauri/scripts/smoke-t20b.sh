#!/bin/zsh
# T20b smoke: cortex_run_check and «To triage». Hidden window, /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t20b, fake HOME and Trash in /tmp, a git repo in /tmp (no global
# or system git config) that declares two checks in .cortex/checks.json and has a note tagged #triage.
# Rust (CORTEX_SMOKE=checks-triage) creates bot A (opted in to «To triage») and bot B in «Accept
# edits», a Session, then «Run now» on A: the fake Claude (scenario bot_mcp) calls cortex_run_check
# through the app's relay four times (declared, in the worktree: ok with test counts; undeclared:
# refused; a command passed: refused; slow: timeout, whole process group killed). Then the triage
# note becomes one task for A, none for B; A's turn closes it and the note is marked handled.
# Never the real `claude`: CORTEX_CLAUDE_BIN points to the fake (the Session agent too).
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=2B0B2B0B-5F6A-4B7C-9D8E-0F1A2B3C4D5E
H=/tmp/cortex-tauri-t20b-home
D=${CORTEX_DATA_DIR:-/tmp/cortex-tauri-t20b}
[[ $D == /tmp/* ]] || { echo "CORTEX_DATA_DIR must be under /tmp"; exit 2 }
P=/tmp/cortex-tauri-t20b-repo
T=/tmp/cortex-tauri-t20b-trash
LOG=/tmp/cortex-tauri-t20b-argv.log
IN=/tmp/cortex-tauri-t20b-mcp-in.jsonl
OUT=/tmp/cortex-tauri-t20b-mcp-out.jsonl
GPID=/tmp/cortex-tauri-t20b-grandchild.pid
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
g() { env GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 HOME=$H /usr/bin/git -C $P "$@" }

# Worktrees of an earlier run live next to the repo: remove them with the repo.
rm -rf $H $D $P $T $LOG $IN $OUT $GPID /tmp/.cortex-worktrees/t20b-prova && mkdir -p $H $D $P/.cortex $P/scripts $P/inbox $T
: > $IN
print -r -- "# Test project" > $P/README.md
cat > $P/scripts/fake-tests.sh <<'SH'
#!/bin/sh
echo "ran in $(pwd -P)"
echo "test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out"
printf '      Tests  1 failed | 41 passed (42)\n'
echo "done"
SH
cat > $P/scripts/slow.sh <<'SH'
#!/bin/sh
sleep 300 &
echo $! > "$1"
sleep 300
SH
chmod +x $P/scripts/*.sh
cat > $P/.cortex/checks.json <<JSON
{
  "checks": {
    "test": { "command": ["./scripts/fake-tests.sh"], "timeout": 30, "summary": "tests" },
    "slow": { "command": ["/bin/sh", "scripts/slow.sh", "$GPID"], "timeout": 2 }
  }
}
JSON
printf '# Look at the release notes\n\nSomething to sort out. #triage\n' > $P/inbox/idea.md
g init -q -b main && g add -A && g -c user.name=Test -c user.email=test@example.invalid commit -q -m start || { echo "git init failed"; exit 2 }
note_before=$(shasum -a 256 $P/inbox/idea.md; stat -f %m $P/inbox/idea.md)
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-07T09:00:00Z",
      "id" : "$PID",
      "name" : "t20b-prova",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON

t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u GIT_DIR -u GIT_WORK_TREE \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE CORTEX_TRASH_DIR=$T \
  FAKE_CLAUDE_SCENARIO=bot_mcp FAKE_CLAUDE_LOG=$LOG FAKE_CLAUDE_MCP=$IN FAKE_CLAUDE_MCP_OUT=$OUT \
  CORTEX_SMOKE=checks-triage $BIN 2>/tmp/cortex-tauri-t20b.stderr)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "checks-triage: $line"
echo "checks-triage: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: exit code $code (stderr in /tmp/cortex-tauri-t20b.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok","check":"ok","refused":true,"timeout":true,"triageTasks":{"A":1,"B":0},"noteUntouched":true}' ]] || { echo "  FAILED: report not ok"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

# From outside: the check ran in the worktree with the counts; the refusals say why; the slow check's
# grandchild is dead; the note is byte-identical with the same mtime; triage-state.json records one
# item handled by A; nothing left in .run/; the Trash untouched.
note_after=$(shasum -a 256 $P/inbox/idea.md; stat -f %m $P/inbox/idea.md)
[[ $note_before == $note_after ]] || { echo "  FAILED: the note changed"; fail=1 }
check=$(/usr/bin/python3 - "$D" "$OUT" "$GPID" "$T" <<'PY'
import json, os, sys
data, out, gpid, trash = sys.argv[1:]
problems = []
resp = {}
for l in (open(out).read().splitlines() if os.path.exists(out) else []):
    try:
        r = json.loads(l); resp[r.get("id")] = r
    except Exception:
        pass
def text(i):
    r = resp.get(i, {}).get("result", {})
    return r.get("isError"), (r.get("content") or [{}])[0].get("text", "")
e, t = text(30)
try:
    rep = json.loads(t)
except Exception:
    rep = {}
if e or rep.get("status") != "ok" or rep.get("testsPassed") != 53 or rep.get("testsFailed") != 1: problems.append(f"check={t[:200]}")
if "/.cortex-worktrees/t20b-prova/" not in rep.get("steps", [{}])[0].get("summary", ""): problems.append("not in the worktree")
e, t = text(31)
if not e or "not declared" not in t: problems.append(f"undeclared={t[:120]}")
e, t = text(32)
if not e or "never a command" not in t: problems.append(f"command={t[:120]}")
e, t = text(33)
try:
    slow = json.loads(t)
except Exception:
    slow = {}
if e or slow.get("status") != "timeout" or slow.get("steps", [{}])[0].get("exit") is not None: problems.append(f"slow={t[:200]}")
try:
    pid = int(open(gpid).read().strip())
    try:
        os.kill(pid, 0); problems.append(f"grandchild {pid} alive")
    except ProcessLookupError:
        pass
except Exception as x:
    problems.append(f"grandchild pid: {x}")
st = json.load(open(os.path.join(data, "triage-state.json"))) if os.path.exists(os.path.join(data, "triage-state.json")) else {}
items = st.get("items", [])
if len(items) != 1 or len(items[0].get("tasks", [])) != 1 or items[0].get("handledBy") != "Triager A": problems.append(f"triage-state={items}")
run = os.path.join(data, ".run")
if os.path.isdir(run) and os.listdir(run): problems.append(f".run={os.listdir(run)}")
if os.listdir(trash): problems.append("Trash touched")
print("ok" if not problems else "no " + " ".join(problems))
PY
)
echo "checks-triage: disk $check"
[[ $check == ok ]] || { echo "  FAILED: outside checks"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
exit $fail
