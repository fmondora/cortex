#!/bin/zsh
# T20c smoke (I7, I6): the bot scheduler on a fake clock. Hidden window, /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-bot-schedule, fake HOME and Trash in /tmp, an area in /tmp, TZ=UTC.
# CORTEX_SMOKE=bot-schedule is the only smoke mode that starts timers; the fake clock
# (CORTEX_FAKE_NOW, CORTEX_FAKE_STEP) is honored only there. Rust creates two bots, then the timer:
# «Hourly» (0 * * * *, reply language Italian) and «Quiet» (0 9 * * *, disturbs only if urgent, its
# turn proposes something in the area through the app's relay). The clock starts at 8:58 and moves
# 10 s per real tick (200 ms): at 9:00 one run each; more ticks in the same hour start nothing; a
# jump of five hours (a sleeping Mac) gives exactly one catch-up; «Quiet»'s Attention is quiet.
# Never the real `claude`: CORTEX_CLAUDE_BIN points to the fake.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=7C0C7C0C-1A2B-4C3D-8E4F-5A6B7C8D9E0F
H=/tmp/cortex-tauri-bot-schedule-home
D=${CORTEX_DATA_DIR:-/tmp/cortex-tauri-bot-schedule}
[[ $D == /tmp/* ]] || { echo "CORTEX_DATA_DIR must be under /tmp"; exit 2 }
P=/tmp/cortex-tauri-bot-schedule-area
T=/tmp/cortex-tauri-bot-schedule-trash
LOG=/tmp/cortex-tauri-bot-schedule-argv.log
IN=/tmp/cortex-tauri-bot-schedule-mcp-in.jsonl
OUT=/tmp/cortex-tauri-bot-schedule-mcp-out.jsonl
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }

rm -rf $H $D $P $T $LOG $IN $OUT && mkdir -p $H $D $P $T
print -r -- "# Test area" > $P/README.md
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-07T08:00:00Z",
      "id" : "$PID",
      "name" : "schedule-test",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON
# «Quiet»'s turn (scenario bot_mcp) proposes something in the area.
cat > $IN <<JSONL
{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"cortex_propose","arguments":{"projectID":"$PID","action":"Update the README","reason":"it is one line"}}}
JSONL

t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 TZ=UTC \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE CORTEX_TRASH_DIR=$T \
  FAKE_CLAUDE_SCENARIO=ok FAKE_CLAUDE_LOG=$LOG FAKE_CLAUDE_MCP=$IN FAKE_CLAUDE_MCP_OUT=$OUT \
  CORTEX_FAKE_NOW=2026-12-07T08:58:00Z CORTEX_FAKE_STEP=10 \
  CORTEX_SMOKE=bot-schedule $BIN 2>/tmp/cortex-tauri-bot-schedule.stderr)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "bot-schedule: $line"
echo "bot-schedule: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: exit code $code (stderr in /tmp/cortex-tauri-bot-schedule.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok","scheduledRuns":1,"secondTickRuns":0,"catchUpRuns":1,"silentInDisturb":true}' ]] || { echo "  FAILED: report not ok"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

# From outside: three turns in all (Hourly twice, Quiet once), the prompts of the schedules, the
# reply-language line only in Hourly's system prompt, no Italian in it; the proposal answered; the
# schedule state records the fake times; nothing left in .run/; the Trash untouched.
check=$(/usr/bin/python3 - "$D" "$LOG" "$OUT" "$T" <<'PY'
import json, os, re, sys
data, log, out, trash = sys.argv[1:]
problems = []
blocks = [b for b in (open(log).read().split("--fine--\n") if os.path.exists(log) else []) if b.strip()]
turns = []
for b in blocks:
    # split("\n"), not splitlines(): that one also breaks at \x1e, the fake's inner newlines.
    args = [a.replace("\x1e", "\n") for a in b.split("--cwd--\n")[0].split("\n")]
    val = lambda f: args[args.index(f) + 1] if f in args else ""
    turns.append((val("-p"), val("--append-system-prompt")))
hourly = [t for t in turns if t[0].startswith("Hourly look")]
quiet = [t for t in turns if t[0].startswith("Morning look")]
if len(turns) != 3 or len(hourly) != 2 or len(quiet) != 1: problems.append(f"turns={[t[0] for t in turns]}")
for p, s in hourly:
    if "Reply in Italian." not in s.split("\n"): problems.append("no reply-language line in Hourly")
    prose = " ".join(s.split("`")[0::2]).lower()
    words = re.findall(r"[a-zà-ù']+", prose)
    it = [w for w in words if w in {"il", "di", "che", "non", "una", "della", "rispondi", "sei", "progetto", "cartella"}] + re.findall(r"[àèéìòù]", prose)
    if it: problems.append(f"Italian in the prompt: {it[:5]}")
for p, s in quiet:
    if "Reply in" in s: problems.append("reply-language line in Quiet")
    if "answer in the language the user writes in" not in s: problems.append("default language line missing in Quiet")
answered = [l for l in (open(out).read().splitlines() if os.path.exists(out) else []) if '"id":11' in l]
if not answered or '"isError":true' in answered[0]: problems.append(f"propose={answered[:1]}")
states = []
for slug in os.listdir(os.path.join(data, "bots")):
    st = os.path.join(data, "bots", slug, ".stato.json")
    if os.path.exists(st):
        states += list(json.load(open(st)).get("schedules", {}).values())
if not any(s.startswith("2026-12-07T14:") for s in states): problems.append(f"schedule state={states}")
run = os.path.join(data, ".run")
if os.path.isdir(run) and os.listdir(run): problems.append(f".run={os.listdir(run)}")
if os.listdir(trash): problems.append("Trash touched")
print("ok" if not problems else "no " + " ".join(problems))
PY
)
echo "bot-schedule: disk $check"
[[ $check == ok ]] || { echo "  FAILED: outside checks"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
exit $fail
