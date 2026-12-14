#!/bin/zsh
# T32a smoke (I32): files pasted (⌘V) in an area chat and in a bot chat, from a PRIVATE named pasteboard.
# /tmp only: CORTEX_DATA_DIR=/tmp/cortex-tauri-t32a, fake HOME and Trash in /tmp, one area in /tmp, a png and
# a PDF generated in /tmp (python3), named with a space and parentheses (percent-encoded in their file URLs).
# Never the real `claude`: CORTEX_CLAUDE_BIN is the fake, scenario `attachments` (it «reads» every path of the
# prompt's «Attached files» block only inside the turn's folder or an --add-dir one, and logs its SHA-256).
# No Keychain (memory secret backend).
# Francesco's clipboard is never touched: the app reads and writes only the private pasteboard named by
# CORTEX_PASTEBOARD_NAME (debug builds only); this script reads only the general pasteboard's change count
# (no contents) before and after, and the app checks the same from inside.
# One start: Rust puts the two files on the private pasteboard as file URLs; the page fires a paste event shaped
# like a Finder copy («Files», the icon image, the names as text) on the composer of a new area chat, then of a
# new Claude Code bot's chat; each shows two chips (no icon chip, no text) and is sent; both answers «Read 2 of
# 2 attached files.». From outside: four copies, byte-identical to the sources; the sources unchanged (bytes and
# modification time); the area turn got `--add-dir <data>/attachments/<chat>`; the prompts carry T22f's block.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=7F2F0000-1A2B-4C3D-8E4F-32A032A032A0
D=/tmp/cortex-tauri-t32a
H=/tmp/cortex-tauri-t32a-home
A=/tmp/cortex-tauri-t32a-area
X=/tmp/cortex-tauri-t32a-fixtures
T=/tmp/cortex-tauri-t32a-trash
LOG=/tmp/cortex-tauri-t32a-claude.log
ALOG=/tmp/cortex-tauri-t32a-attach.log
ERR=/tmp/cortex-tauri-t32a.stderr
BOARD=cortex-smoke-t32a  # T32b: a private pasteboard's name must start with cortex-smoke-
rm -rf $D $H $A $X $T $LOG $LOG.lock $ALOG $ALOG.prompt && mkdir -p $D $H $A $X $T
print -r -- "# Paste test area" > $A/README.md

# The fixtures: a real png (40×30) and a small valid PDF.
/usr/bin/python3 -I - "$X" <<'PY'
import os, struct, sys, zlib
out = sys.argv[1]
w, h = 40, 30
raw = b"".join(b"\x00" + bytes(v for x in range(w) for v in ((x * 6) % 256, (y * 7) % 256, 200)) for y in range(h))
def chunk(t, d):
    return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")
open(os.path.join(out, "pasted shot.png"), "wb").write(png)
objs = [b"<< /Type /Catalog /Pages 2 0 R >>", b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R >>"]
stream = b"BT /F1 12 Tf 20 50 Td (T32a fixture) Tj ET"
objs.append(b"<< /Length %d >>\nstream\n" % len(stream) + stream + b"\nendstream")
pdf = b"%PDF-1.4\n"
offs = []
for i, o in enumerate(objs, 1):
    offs.append(len(pdf))
    pdf += b"%d 0 obj\n" % i + o + b"\nendobj\n"
xref = len(pdf)
pdf += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1) + b"".join(b"%010d 00000 n \n" % o for o in offs)
pdf += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, xref)
open(os.path.join(out, "report (v3).pdf"), "wb").write(pdf)
PY
PNG="$X/pasted shot.png"
PDF="$X/report (v3).pdf"

cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-13T09:00:00Z",
      "id" : "$PID",
      "name" : "paste",
      "rootPath" : "${A//\//\\/}"
    }
  ],
  "version" : 1
}
JSON

sum() { shasum -a 256 "$1" | cut -d' ' -f1 }
stamp() { stat -f '%m %i %z' "$1" }
# The general pasteboard's change count only (no contents are read).
general_count() { /usr/bin/osascript -l JavaScript -e 'ObjC.import("AppKit"); $.NSPasteboard.generalPasteboard.changeCount' 2>/dev/null }
png_sum=$(sum "$PNG"); pdf_sum=$(sum "$PDF")
png_stamp=$(stamp "$PNG"); pdf_stamp=$(stamp "$PDF")

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
leftovers() { pgrep -f "$D|$FAKE" | wc -l | tr -d ' ' }
: > $ERR

general_before=$(general_count)
[[ -n $general_before ]] || { echo "  FAILED: the general pasteboard's change count cannot be read"; fail=1 }
t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR \
    HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 TZ=UTC \
    CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_TRASH_DIR=$T \
    CORTEX_CLAUDE_BIN=$FAKE FAKE_CLAUDE_SCENARIO=attachments FAKE_CLAUDE_LOG=$LOG FAKE_CLAUDE_ATTACH_LOG=$ALOG \
    CORTEX_SECRET_BACKEND=memory CORTEX_SMOKE=chat-paste-files CORTEX_PASTEBOARD_NAME=$BOARD \
    CORTEX_SMOKE_ATTACH_FILES="$PNG:$PDF" $BIN 2>>$ERR)
code=$?
t1=$(ms)
general_after=$(general_count)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "paste: $line"
echo "paste: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","pasted":4,"identical":4,"generalPasteboardTouched":false}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }
[[ $general_before == $general_after ]] || { echo "  FAILED: the general pasteboard changed ($general_before → $general_after)"; fail=1 }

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
    if src.get(n) != sha(c): problems.append(f"copy differs or renamed: {os.path.relpath(c, data)}")
    if os.path.islink(c): problems.append(f"a link: {c}")
calls = [b for b in open(log).read().split("--fine--\n") if b.strip()] if os.path.exists(log) else []
if len(calls) != 2: problems.append(f"claude runs={len(calls)}")
def argv(b): return [a.replace("\x1e", "\n") for a in b.split("--cwd--\n")[0].splitlines()]
area_dir = os.path.realpath(os.path.dirname(area[0])) if area else "?"
if len([b for b in calls if "--add-dir" in argv(b) and area_dir in argv(b)]) != 1: problems.append("area turn without --add-dir on its attachments folder")
prompts = [p for p in open(alog + ".prompt").read().split("--fine--\n") if p.strip()] if os.path.exists(alog + ".prompt") else []
if len(prompts) != 2 or not all(p.startswith("What is in these files?\n\nAttached files (read them with the Read tool):\n- ") for p in prompts): problems.append(f"prompts={prompts!r}"[:300])
lines = [l.split("\t") for l in open(alog).read().splitlines()] if os.path.exists(alog) else []
if len(lines) != 4 or any(l[2] != "reachable" or l[1] not in src.values() for l in lines): problems.append(f"attach log={lines}")
print("ok" if not problems else "no " + " ".join(problems))
PY
)
echo "paste: disk $check"
[[ $check == ok ]] || { echo "  FAILED: outside checks"; fail=1 }
[[ $(sum "$PNG") == $png_sum && $(sum "$PDF") == $pdf_sum ]] || { echo "  FAILED: a source changed"; fail=1 }
[[ $(stamp "$PNG") == $png_stamp && $(stamp "$PDF") == $pdf_stamp ]] || { echo "  FAILED: a source was touched"; fail=1 }
[[ -z $(ls -A $T) ]] || { echo "  FAILED: the Trash was touched"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
for _ in 1 2 3 4 5 6 7 8 9 10; do [[ $(leftovers) == 0 ]] && break; sleep 0.3; done
[[ $(leftovers) == 0 ]] || { echo "  FAILED: $(leftovers) processes left"; fail=1 }
exit $fail
