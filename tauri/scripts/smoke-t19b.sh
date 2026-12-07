#!/bin/zsh
# T19b smoke: the monospaced live-preview Markdown editor, hidden window, one start.
# /tmp only: CORTEX_DATA_DIR=/tmp/cortex-tauri-t19b, fake HOME in /tmp, an area folder in /tmp with the
# fixture set (CRLF, no trailing newline, BOM, tabs, trailing spaces, unicode, front-matter, table, code
# fence, mixed endings, Windows-1252, tasks), the FILE secret backend in /tmp (never the Keychain), no
# agents (CORTEX_CLAUDE_BIN points nowhere).
# Every fixture is opened and saved without edits, one line of crlf.md is edited, the first task of
# tasks.md is toggled with a click, the editor font becomes Menlo 17 px. Checks the line
# {"smoke":"ok","roundTrip":12,"changedBytesOnlyEdited":true,"taskToggled":true,"fontApplied":true};
# outside: the ten untouched fixtures byte-identical with the same mtime, crlf.md different only in its
# edited line, tasks.md in one byte, the font in tauri-settings.json; under 60 s, no process left.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=4E7B1C93-2D6A-4F58-9A0B-7C3D5E1F2A84
D=/tmp/cortex-tauri-t19b
H=/tmp/cortex-tauri-t19b-home
P=/tmp/cortex-tauri-t19b-project
SECRETS=/tmp/cortex-tauri-t19b-secrets.json
ERR=/tmp/cortex-tauri-t19b.stderr
BEFORE=/tmp/cortex-tauri-t19b-before.json
rm -rf $D $H $P $SECRETS $BEFORE && mkdir -p $D $H $P

# The fixtures, byte for byte, and their bytes and mtimes before the start.
/usr/bin/python3 -I - $P $BEFORE <<'PY'
import json, os, sys
root, out = sys.argv[1], sys.argv[2]
bom = b"\xef\xbb\xbf"
fx = {
    "crlf.md": b"# CRLF\r\n\r\nLine one\r\nLine two\r\n",
    "no-newline.md": b"# No trailing newline\n\nMiddle\nLast line",
    "bom.md": bom + b"# BOM\n\nText\nMore text\n",
    "tabs.md": b"# Tabs\n\n\tindented\n- a\t\tb\n\t\n",
    "trailing-spaces.md": b"# Spaces  \n\nhard break  \nend   \n \n",
    "unicode.md": "# Unicode città 🙂\n\nnaïve — “quotes” 日本語\nZWJ 👩‍💻 é\n".encode(),
    "front-matter.md": b"---\ntitle: Front\ntags: [a, b]\n---\n# Body\n\nText with [[tasks]] and [[Nowhere]].\n",
    "table.md": b"| a | b |\n| --- | :-: |\n| 1 | 2 |\n| 3 | 4 |\n",
    "fence.md": b"Before\n\n```ts\nconst a = 1   \n\tconst b = 2\n```\nAfter\n",
    "mixed.md": b"# Mixed\r\none\ntwo\r\nthree\rfour",
    "cp1252.md": b"# Caf\xe9\r\n\r\nNa\xefve \x80 text\r\nEnd\r\n",
    "tasks.md": b"# Tasks\r\n- [ ] open\r\n- [x] done\r\n",
}
info = {}
for name, data in fx.items():
    p = os.path.join(root, name)
    with open(p, "wb") as f:
        f.write(data)
    os.utime(p, (1_700_000_000, 1_700_000_000))
    info[name] = {"bytes": data.hex(), "mtime": os.stat(p).st_mtime_ns}
json.dump(info, open(out, "w"))
PY
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-07T09:15:00Z",
      "id" : "$PID",
      "name" : "editor",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON
sum_before=$(shasum $D/projects.json)

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
: > $ERR
t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=/nonexistent/claude \
  CORTEX_SECRET_BACKEND=file:$SECRETS \
  CORTEX_SMOKE=editor $BIN 2>>$ERR)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "editor: $line"
echo "editor: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","roundTrip":12,"changedBytesOnlyEdited":true,"taskToggled":true,"fontApplied":true}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }
[[ $(shasum $D/projects.json) == $sum_before ]] || { echo "  FAILED: projects.json changed"; fail=1 }

# The bytes on disk, checked here and not only by the app.
/usr/bin/python3 -I - $P $BEFORE $D <<'PY' || { echo "  FAILED: bytes on disk"; fail=1 }
import json, os, re, sys
root, before, data = sys.argv[1], json.load(open(sys.argv[2])), sys.argv[3]
def lines(b):
    return re.findall(rb"[^\r\n]*(?:\r\n|\r|\n)|[^\r\n]+$", b)
for name, info in before.items():
    old = bytes.fromhex(info["bytes"])
    p = os.path.join(root, name)
    new = open(p, "rb").read()
    if name == "crlf.md":
        a, b = lines(old), lines(new)
        diff = [i for i in range(max(len(a), len(b))) if i >= len(a) or i >= len(b) or a[i] != b[i]]
        assert diff == [2] and b[2] == b"Line one edited\r\n", (name, new)
    elif name == "tasks.md":
        assert len(new) == len(old), (name, new)
        diff = [i for i in range(len(old)) if old[i] != new[i]]
        assert diff == [12] and new[12:13] == b"x", (name, new)
    else:
        assert new == old, (name, new)
        assert os.stat(p).st_mtime_ns == info["mtime"], (name, "mtime changed: the file was written")
extra = sorted(set(os.listdir(root)) - set(before))
assert not extra, ("new files in the area", extra)
s = json.load(open(os.path.join(data, "tauri-settings.json")))
assert s["editorFont"] == "Menlo" and s["editorFontSize"] == 17, s
PY

[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left"; fail=1 }
rm -f $BEFORE
(( fail == 0 )) && echo 't19b: ok' || echo 't19b: FAILED'
exit $fail
