#!/bin/zsh
# T21a smoke (I15 A): the cold open of a large area. /tmp only: CORTEX_DATA_DIR=/tmp/cortex-tauri-t21a,
# fake HOME in /tmp, two areas generated here with python3 under /tmp:
#   notes2k          2,006 notes in area/sub/topic folders (14 × 7 × 4), YAML frontmatter (title, tags,
#                    date, aliases), 1–5 wikilinks each, 0.8–6 KB, plus six notes of 100–500 KB;
#   notes2k-clutter  the same plus .git (3,000 objects), two node_modules (9,600 files), 700 attachments
#                    (pdf/docx/xlsx, 40 KB), 500 images, vendor/ (3,500 code files), dist/ (40 files).
# The fake Claude (never the real one; it must not even start), the test secret backend (no Keychain).
# Two launches of the debug build with CORTEX_SMOKE=knowledge-perf:
#   1. no scan-cache.json: per area, open on Knowledge, the notes list to its end and End, Folders,
#      expand «Notes» (longest UI task < 100 ms, < 150 note rows, < 6,000 DOM nodes), every note
#      reached by scrolling, End in the tree, a filter matching 2,000 notes; one tree at most;
#   2. with the cache phase 1 wrote: open each area to its first list, under 300 ms.
# Both: scan_files called once per area open (counted in Rust; the cold scan time is reported), the
# index and triage only after the first screen (not before 2 s after the window), index first.
# Outside: no file in the areas changed, scan-cache.json written, the fake Claude never ran.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

A=7D3E1A52-6B4C-4F8D-9E0A-21A000000001
B=7D3E1A52-6B4C-4F8D-9E0A-21A000000002
D=/tmp/cortex-tauri-t21a
H=/tmp/cortex-tauri-t21a-home
N=/tmp/cortex-tauri-t21a-notes2k
C=/tmp/cortex-tauri-t21a-notes2k-clutter
GEN=/tmp/cortex-tauri-t21a-gen.py
FAKE=/tmp/cortex-tauri-t21a-fake-claude
FAKE_LOG=/tmp/cortex-tauri-t21a-fake-claude.log
ERR=/tmp/cortex-tauri-t21a.stderr
rm -rf $D $H $N $C $GEN $FAKE $FAKE_LOG && mkdir -p $D $H

cat > $GEN <<'PY'
import os, random, sys, pathlib
WORDS = "alpha beta gamma delta roadmap budget meeting design review parser index cache tree window scroll focus area triage launch release".split()
def notes(root, seed=21):
    rnd = random.Random(seed)
    dirs = [f"area-{a:02d}/sub-{s}/topic-{t}" for a in range(14) for s in range(7) for t in range(4)]
    out = [(dirs[n % len(dirs)], f"note-{n:04d}.md", f"{rnd.choice(WORDS).title()} {rnd.choice(WORDS)} {n:04d}", rnd.randint(800, 6000)) for n in range(2000)]
    out += [("big", f"big-{i}.md", f"Big note {i}", kb * 1024) for i, kb in enumerate([100, 180, 250, 320, 400, 500])]
    for d, name, title, target in out:
        p = root / d / name
        p.parent.mkdir(parents=True, exist_ok=True)
        links = " ".join(f"[[{rnd.choice(out)[2]}]]" for _ in range(rnd.randint(1, 5)))
        text = f"---\ntitle: {title}\ntags: [{rnd.choice(WORDS)}, {rnd.choice(WORDS)}]\ndate: 2026-11-{rnd.randint(1, 28):02d}\naliases: [{title.lower()}]\n---\n# {title}\n\n{links}\n\n"
        lines = []
        while len(text) + sum(map(len, lines)) < target:
            lines.append(" ".join(rnd.choice(WORDS) for _ in range(12)) + "\n")
        p.write_text(text + "".join(lines))
def clutter(root):
    def put(path, data):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    for i in range(3000):
        put(root / ".git" / "objects" / f"{i % 256:02x}" / f"obj{i:05d}", bytes(64))
    for tree in ("node_modules", "tools/node_modules"):
        for i in range(4800):
            put(root / tree / f"pkg-{i // 40:03d}" / f"f{i:04d}.js", b"module.exports = 1\n")
    for i in range(700):
        put(root / "attachments" / f"a{i // 100}" / f"file-{i:03d}.{['pdf', 'docx', 'xlsx'][i % 3]}", bytes(40 * 1024))
    for i in range(500):
        put(root / "images" / f"img-{i:03d}.png", b"\x89PNG" + bytes(2000))
    for i in range(3500):
        put(root / "vendor" / f"lib{i // 100:02d}" / f"mod{i:04d}.ts", f"export const v{i} = {i}\n".encode())
    for i in range(40):
        put(root / "dist" / f"chunk-{i:02d}.js", b"console.log(1)\n")
kind, dest = sys.argv[1], pathlib.Path(sys.argv[2])
notes(dest)
if kind == "clutter":
    clutter(dest)
PY
/usr/bin/python3 -I $GEN notes $N || { echo "fixture generation failed"; exit 2 }
/usr/bin/python3 -I $GEN clutter $C || { echo "fixture generation failed"; exit 2 }
print -r -- '#!/bin/sh
echo "started $*" >> '"$FAKE_LOG"'
exit 1' > $FAKE && chmod +x $FAKE

cat > $D/projects.json <<JSON
{
  "projects" : [
    { "dateAdded" : "2026-12-08T09:00:00Z", "id" : "$A", "name" : "notes2k", "rootPath" : "${N//\//\\/}" },
    { "dateAdded" : "2026-12-08T09:01:00Z", "id" : "$B", "name" : "notes2k-clutter", "rootPath" : "${C//\//\\/}" }
  ],
  "version" : 1
}
JSON

sum_areas() { (cd /tmp && find ${N:t} ${C:t} -type f -print0 | xargs -0 stat -f '%N %z %m' | sort | shasum) }
before=$(sum_areas)

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
: > $ERR
run() {
  local t0=$(ms)
  out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR \
    HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
    CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE \
    FAKE_CLAUDE_SCENARIO=none FAKE_CLAUDE_LOG=$FAKE_LOG CORTEX_SECRET_BACKEND=memory \
    CORTEX_SMOKE=knowledge-perf $BIN 2>>$ERR)
  code=$?
  elapsed=$(( $(ms) - t0 ))
  line=$(print -r -- "$out" | grep '^{"smoke"')
}

for phase in 1 2; do
  run
  echo "knowledge-perf phase $phase: $line"
  echo "knowledge-perf phase $phase: exit $code in $elapsed ms"
  [[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
  [[ $line == "{\"smoke\":\"ok\",\"phase\":$phase,"* ]] || { echo "  FAILED: not ok"; fail=1 }
  [[ $line == *'"failed":[]}' ]] || { echo "  FAILED: $(print -r -- $line | sed -E 's/.*"failed":(.*)}$/\1/')"; fail=1 }
  (( elapsed < 60000 )) || { echo "  FAILED: over 60 s"; fail=1 }
  [[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
  if [[ $phase == 1 ]]; then
    [[ -s $D/scan-cache.json ]] || { echo "  FAILED: scan-cache.json not written"; fail=1 }
  fi
done

# Outside: the areas untouched, the fake Claude never started, nothing left running.
[[ $(sum_areas) == $before ]] || { echo "  FAILED: a file in the areas changed"; fail=1 }
[[ -s $FAKE_LOG ]] && { echo "  FAILED: the fake Claude was started: $(cat $FAKE_LOG)"; fail=1 }
left=$(pgrep -f "$D(/| |$)" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left"; fail=1 }
(( fail == 0 )) && echo 't21a: ok' || echo 't21a: FAILED'
exit $fail
