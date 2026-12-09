#!/bin/zsh
# T22c smoke: area icons, two starts with the same data folder. /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t22c, fake HOME in /tmp, three area folders in /tmp (`water`,
# `rocket`, `photo`), one open Attention per area, a generated 300×200 png and an svg saved as `.png`
# in /tmp. No real agent: CORTEX_CLAUDE_BIN is a fake in /tmp that only sleeps (the «claude»
# terminals that make «Running» list each area). No Keychain (memory secret backend).
# First: an emoji (sidebar 1's menu), a lucide icon (sidebar 2's Icon row, search) and the png (the
# fake one refused first): `tauri-areas.json` holds the three, `area-icons/<UUID>.png` is 128 px.
# Second: each icon in the five places (sidebar 1, the area header, quick open, Attention, Running),
# never the initials; then the emoji removed from the menu: two left, the image file kept.
# Every run: `projects.json` byte-identical, no process left behind.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

W=6C1D2E3F-4A5B-4C6D-8E9F-0A1B2C3D4E01
R=6C1D2E3F-4A5B-4C6D-8E9F-0A1B2C3D4E02
F=6C1D2E3F-4A5B-4C6D-8E9F-0A1B2C3D4E03
D=/tmp/cortex-tauri-t22c
H=/tmp/cortex-tauri-t22c-home
A=/tmp/cortex-tauri-t22c-areas
X=/tmp/cortex-tauri-t22c-fixtures
ERR=/tmp/cortex-tauri-t22c.stderr
rm -rf $D $H $A $X && mkdir -p $D $H $A/water $A/rocket $A/photo $X
for n in water rocket photo; do print "# $n\n\nA note.\n" > $A/$n/readme.md; done

# The fixtures: a real png (300×200), an svg named .png, a fake `claude` that only sleeps.
/usr/bin/python3 -I - "$X" <<'PY'
import os, struct, sys, zlib
out = sys.argv[1]
w, h = 300, 200
raw = b"".join(b"\x00" + bytes(v for x in range(w) for v in (x % 256, y % 256, 120)) for y in range(h))
def chunk(t, d):
    return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")
open(os.path.join(out, "icon.png"), "wb").write(png)
open(os.path.join(out, "logo.png"), "w").write('<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"/>')
PY
cat > $X/claude <<'SH'
#!/bin/sh
# Fake `claude` for the T22c smoke: an agent terminal that only waits.
exec /bin/sleep 120
SH
chmod +x $X/claude

cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-09T09:00:00Z",
      "id" : "$W",
      "name" : "water",
      "rootPath" : "${A//\//\\/}\\/water"
    },
    {
      "dateAdded" : "2026-12-09T09:01:00Z",
      "id" : "$R",
      "name" : "rocket",
      "rootPath" : "${A//\//\\/}\\/rocket"
    },
    {
      "dateAdded" : "2026-12-09T09:02:00Z",
      "id" : "$F",
      "name" : "photo",
      "rootPath" : "${A//\//\\/}\\/photo"
    }
  ],
  "version" : 1
}
JSON
now=$(date -u +%Y-%m-%dT%H:%M:%SZ)
/usr/bin/python3 -I - "$D/attentions.json" "$now" $W $R $F <<'PY'
import json, sys
path, now, *ids = sys.argv[1:]
items = [{
    "id": f"7A0C2B8E-0D7A-4C7B-9A4E-2F7E7D1B3C1{i}",
    "kind": "sessionFailed",
    "projectId": pid,
    "title": f"The Session “t22c-{i}” failed",
    "detail": "a fixture",
    "urgent": False,
    "createdAt": now,
    "source": {"type": "session", "id": f"A1B2C3D4-0000-4000-8000-00000000000{i}"},
    "actions": ["open", "ack"],
} for i, pid in enumerate(ids)]
json.dump({"items": items, "version": 1}, open(path, "w"), indent=2, sort_keys=True)
PY
projects_sum=$(shasum $D/projects.json | cut -d' ' -f1)

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
launch() {
  env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR \
    HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
    CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$X/claude \
    CORTEX_SECRET_BACKEND=memory CORTEX_SMOKE=area-icons \
    CORTEX_SMOKE_ICON_IMAGE=$X/icon.png CORTEX_SMOKE_ICON_BAD=$X/logo.png $BIN 2>>$ERR
}
icons_on_disk() {
  /usr/bin/python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])).get("icons",{}); print(",".join(k[-2:] + "=" + v["kind"] for k, v in sorted(d.items())))' $D/tauri-areas.json 2>/dev/null
}
# No process of this run left: the app, or a fake `claude` it started.
leftovers() { pgrep -f "$D|$X/claude" | wc -l | tr -d ' ' }
: > $ERR

# --- First start ---
t0=$(ms)
out=$(launch)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "icons 1: $line"
echo "icons 1: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","phase":1,"setThroughUi":2,"refused":true,"onDisk":["emoji","image","lucide"],"imagePx":128}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }
[[ $(icons_on_disk) == "01=emoji,02=lucide,03=image" ]] || { echo "  FAILED: tauri-areas.json icons = '$(icons_on_disk)'"; fail=1 }
grep -q '"version" : 1' $D/tauri-areas.json 2>/dev/null || { echo "  FAILED: tauri-areas.json without version 1"; fail=1 }
[[ -f $D/area-icons/$F.png ]] || { echo "  FAILED: no area-icons/$F.png"; fail=1 }
[[ $(ls -A $D/area-icons 2>/dev/null | wc -l | tr -d ' ') == 1 ]] || { echo "  FAILED: area-icons holds $(ls -A $D/area-icons)"; fail=1 }
[[ $(shasum $D/projects.json | cut -d' ' -f1) == $projects_sum ]] || { echo "  FAILED: projects.json changed"; fail=1 }
[[ $(leftovers) == 0 ]] || { echo "  FAILED: $(leftovers) processes left after the first start"; fail=1 }

# --- Second start (relaunch) ---
t0=$(ms)
out=$(launch)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "icons 2: $line"
echo "icons 2: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","phase":2,"places":5,"marks":15,"initialsWithIcon":0,"removed":true,"onDisk":["image","lucide"],"imagePx":128}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }
[[ $(icons_on_disk) == "02=lucide,03=image" ]] || { echo "  FAILED: tauri-areas.json icons = '$(icons_on_disk)'"; fail=1 }
[[ -f $D/area-icons/$F.png ]] || { echo "  FAILED: the image went with the emoji"; fail=1 }
[[ $(shasum $D/projects.json | cut -d' ' -f1) == $projects_sum ]] || { echo "  FAILED: projects.json changed"; fail=1 }

[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
for _ in 1 2 3 4 5 6 7 8 9 10; do [[ $(leftovers) == 0 ]] && break; sleep 0.3; done
[[ $(leftovers) == 0 ]] || { echo "  FAILED: $(leftovers) processes left"; fail=1 }
exit $fail
