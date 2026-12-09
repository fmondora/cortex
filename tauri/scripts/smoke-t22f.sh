#!/bin/zsh
# T22f smoke (I22): attachments in an area chat and in a bot chat, two starts with the same data folder.
# /tmp only: CORTEX_DATA_DIR=/tmp/cortex-tauri-t22f, fake HOME and Trash in /tmp, one area in /tmp, a png
# and a PDF generated in /tmp (python3). Never the real `claude`: CORTEX_CLAUDE_BIN is the fake, scenario
# `attachments` (it «reads» every path of the prompt's «Attached files» block only inside the turn's folder
# or an --add-dir one, and logs its SHA-256). No Keychain (memory secret backend).
# First start: the two files attached and sent in a new area chat, then in a new Claude Code bot's chat;
# both answers «Read 2 of 2 attached files.», both thumbnails shown. From outside: four copies under
# `attachments/<chat>/` and `bots/<slug>/attachments/<chat>/`, byte-identical to the sources; the sources
# unchanged (bytes and modification time); the area turn got `--add-dir <data>/attachments/<chat>` and
# the Edit/Write denials on it; the bot turn ran in its folder without that `--add-dir`.
# Second start (relaunch): both chats reopened, both thumbnails back from the local copies.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=7F2F0000-1A2B-4C3D-8E4F-22F022F022F0
D=/tmp/cortex-tauri-t22f
H=/tmp/cortex-tauri-t22f-home
A=/tmp/cortex-tauri-t22f-area
X=/tmp/cortex-tauri-t22f-fixtures
T=/tmp/cortex-tauri-t22f-trash
LOG=/tmp/cortex-tauri-t22f-claude.log
ALOG=/tmp/cortex-tauri-t22f-attach.log
ERR=/tmp/cortex-tauri-t22f.stderr
rm -rf $D $H $A $X $T $LOG $LOG.lock $ALOG $ALOG.prompt && mkdir -p $D $H $A $X $T
print -r -- "# Attachments test area" > $A/README.md

# The fixtures: a real png (64×48) and a small valid PDF, named with a space and parentheses.
/usr/bin/python3 -I - "$X" <<'PY'
import os, struct, sys, zlib
out = sys.argv[1]
w, h = 64, 48
raw = b"".join(b"\x00" + bytes(v for x in range(w) for v in ((x * 4) % 256, (y * 5) % 256, 90)) for y in range(h))
def chunk(t, d):
    return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")
open(os.path.join(out, "screen shot.png"), "wb").write(png)
objs = [b"<< /Type /Catalog /Pages 2 0 R >>", b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R >>"]
stream = b"BT /F1 12 Tf 20 50 Td (T22f fixture) Tj ET"
objs.append(b"<< /Length %d >>\nstream\n" % len(stream) + stream + b"\nendstream")
pdf = b"%PDF-1.4\n"
offs = []
for i, o in enumerate(objs, 1):
    offs.append(len(pdf))
    pdf += b"%d 0 obj\n" % i + o + b"\nendobj\n"
xref = len(pdf)
pdf += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1) + b"".join(b"%010d 00000 n \n" % o for o in offs)
pdf += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, xref)
open(os.path.join(out, "spec (v2).pdf"), "wb").write(pdf)
PY
PNG="$X/screen shot.png"
PDF="$X/spec (v2).pdf"

cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-09T09:00:00Z",
      "id" : "$PID",
      "name" : "attachments",
      "rootPath" : "${A//\//\\/}"
    }
  ],
  "version" : 1
}
JSON

sum() { shasum -a 256 "$1" | cut -d' ' -f1 }
stamp() { stat -f '%m %i %z' "$1" }
png_sum=$(sum "$PNG"); pdf_sum=$(sum "$PDF")
png_stamp=$(stamp "$PNG"); pdf_stamp=$(stamp "$PDF")

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
launch() { # phase
  env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR \
    HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 TZ=UTC \
    CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_TRASH_DIR=$T \
    CORTEX_CLAUDE_BIN=$FAKE FAKE_CLAUDE_SCENARIO=attachments FAKE_CLAUDE_LOG=$LOG FAKE_CLAUDE_ATTACH_LOG=$ALOG \
    CORTEX_SECRET_BACKEND=memory CORTEX_SMOKE=chat-attachments CORTEX_SMOKE_PHASE=$1 \
    CORTEX_SMOKE_ATTACH_FILES="$PNG:$PDF" $BIN 2>>$ERR
}
# No process of this run left: the app, or a fake `claude` it started.
leftovers() { pgrep -f "$D|$FAKE" | wc -l | tr -d ' ' }
: > $ERR

# --- First start ---
t0=$(ms)
out=$(launch 1)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "attachments 1: $line"
echo "attachments 1: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","phase":1,"pathsArrived":4,"identical":4,"thumbnails":2}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }

check=$(/usr/bin/python3 -I - "$D" "$LOG" "$ALOG" "$PNG" "$PDF" <<'PY'
import hashlib, json, os, sys
data, log, alog, png, pdf = sys.argv[1:]
problems = []
sha = lambda p: hashlib.sha256(open(p, "rb").read()).hexdigest()
src = {os.path.basename(png): sha(png), os.path.basename(pdf): sha(pdf)}
copies = []
for root, dirs, files in os.walk(data):
    parts = os.path.relpath(root, data).split(os.sep)
    if "attachments" in parts:
        for f in files:
            copies.append(os.path.join(root, f))
area = [c for c in copies if os.path.relpath(c, data).startswith("attachments" + os.sep)]
bot = [c for c in copies if os.path.relpath(c, data).startswith("bots" + os.sep)]
if len(area) != 2 or len(bot) != 2: problems.append(f"copies area={len(area)} bot={len(bot)}")
for c in copies:
    n = os.path.basename(c)
    if src.get(n) != sha(c): problems.append(f"copy differs: {os.path.relpath(c, data)}")
    if os.path.islink(c): problems.append(f"a link: {c}")
# The fake's argv: two turns; the area one with --add-dir on its attachments folder and the denials.
calls = [b for b in open(log).read().split("--fine--\n") if b.strip()] if os.path.exists(log) else []
if len(calls) != 2: problems.append(f"claude runs={len(calls)}")
def argv(b): return [a.replace("\x1e", "\n") for a in b.split("--cwd--\n")[0].splitlines()]
def cwd(b): return b.split("--cwd--\n")[1].strip()
# The resolved folder: Claude Code matches its rules on the real path (/tmp → /private/tmp).
area_dir = os.path.realpath(os.path.dirname(area[0])) if area else "?"
area_calls = [b for b in calls if "--add-dir" in argv(b) and area_dir in argv(b)]
if len(area_calls) != 1: problems.append("area turn without --add-dir on its attachments folder")
else:
    a = argv(area_calls[0])
    deny = a[a.index("--disallowedTools") + 1]
    if f"Edit(/{area_dir}/**)" not in deny or f"Write(/{area_dir}/**)" not in deny: problems.append(f"denials={deny}")
bot_calls = [b for b in calls if "--mcp-config" in argv(b)]
if len(bot_calls) != 1: problems.append(f"bot turns={len(bot_calls)}")
else:
    b = argv(bot_calls[0])
    slug_dir = os.path.dirname(os.path.dirname(os.path.dirname(bot[0]))) if bot else "?"
    if os.path.realpath(cwd(bot_calls[0])) != os.path.realpath(slug_dir): problems.append(f"bot cwd={cwd(bot_calls[0])}")
    dirs = [b[i + 1] for i, x in enumerate(b) if x == "--add-dir"]
    if any("attachments" in d for d in dirs): problems.append(f"bot add-dirs={dirs}")
prompts = [p for p in open(alog + ".prompt").read().split("--fine--\n") if p.strip()] if os.path.exists(alog + ".prompt") else []
if len(prompts) != 2 or not all(p.startswith("What is in these files?\n\nAttached files (read them with the Read tool):\n- ") for p in prompts): problems.append(f"prompts={prompts!r}"[:300])
lines = [l.split("\t") for l in open(alog).read().splitlines()] if os.path.exists(alog) else []
if len(lines) != 4 or any(l[2] != "reachable" or l[1] not in src.values() for l in lines): problems.append(f"attach log={lines}")
# The chat files keep the user's text and the optional key, with paths relative to the data folder.
found = 0
for root, dirs, files in os.walk(data):
    for f in files:
        if not f.endswith(".json"): continue
        try:
            c = json.load(open(os.path.join(root, f)))
        except Exception:
            continue
        conv = c.get("conversation") if isinstance(c, dict) else None
        if not isinstance(conv, dict): continue
        for m in conv.get("messages", []):
            if m.get("attachments"):
                found += 1
                if m.get("text") != "What is in these files?": problems.append(f"stored text={m.get('text')!r}")
                if any(a["path"].startswith("/") for a in m["attachments"]): problems.append("absolute path stored")
if found != 2: problems.append(f"messages with attachments={found}")
print("ok" if not problems else "no " + " ".join(problems))
PY
)
echo "attachments 1: disk $check"
[[ $check == ok ]] || { echo "  FAILED: outside checks"; fail=1 }
[[ $(sum "$PNG") == $png_sum && $(sum "$PDF") == $pdf_sum ]] || { echo "  FAILED: a source changed"; fail=1 }
[[ $(stamp "$PNG") == $png_stamp && $(stamp "$PDF") == $pdf_stamp ]] || { echo "  FAILED: a source was touched"; fail=1 }
for _ in 1 2 3 4 5 6 7 8 9 10; do [[ $(leftovers) == 0 ]] && break; sleep 0.3; done
[[ $(leftovers) == 0 ]] || { echo "  FAILED: $(leftovers) processes left after the first start"; fail=1 }

# --- Second start (relaunch) ---
t0=$(ms)
out=$(launch 2)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "attachments 2: $line"
echo "attachments 2: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","pathsArrived":4,"identical":4,"afterRestart":true}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }
[[ $(grep -c -- '--fine--' $LOG) == 2 ]] || { echo "  FAILED: the relaunch started a turn"; fail=1 }
[[ $(sum "$PNG") == $png_sum && $(sum "$PDF") == $pdf_sum ]] || { echo "  FAILED: a source changed"; fail=1 }
[[ -z $(ls -A $T) ]] || { echo "  FAILED: the Trash was touched"; fail=1 }

[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
for _ in 1 2 3 4 5 6 7 8 9 10; do [[ $(leftovers) == 0 ]] && break; sleep 0.3; done
[[ $(leftovers) == 0 ]] || { echo "  FAILED: $(leftovers) processes left"; fail=1 }
exit $fail
