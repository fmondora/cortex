#!/bin/zsh
# T21b smoke (I15 A): an agent writing into an area open on Knowledge. /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t21b, fake HOME in /tmp, two areas generated here with python3:
#   vault5k   4,850 notes in 12 × 9 × 5 folders (YAML frontmatter, wikilinks, 0.8–6 KB), 1,500
#             attachments (pdf/docx/xlsx), an empty inbox/;
#   repo20k   the same 4,850 notes plus 15,500 code files (20,350 entries: the 20,000 cap bites), inbox/.
# The burst adds 150 notes to each, so both end at exactly 5,000 notes (the notes cap): every note must
# be listed (notes are counted before the other files). One note of the burst is tagged #triage.
# The fake Claude (never the real one; it must not even start), the test secret backend (no Keychain).
# One launch of the debug build with CORTEX_SMOKE=knowledge-writes; the search index starts at launch.
# Per area, with the area open on Knowledge:
#   1. Rust's writer puts 150 notes into inbox/, one every 100 ms: at most 1 full walk and under 200 KB
#      of scan_files answers during the burst; each note in the notes list within 500 ms; the longest
#      UI task under 100 ms;
#   2. typing in a note (autosave): no scan_files, no walk, no triage pass, no tree reload, one entry
#      of the tree changed;
#   3. search finds the 150 notes; the notes list holds all 5,000 notes;
#   Rust: the snapshot lists the same notes as a fresh walk; the #triage note recorded exactly once.
# Outside: triage-state.json holds the two items, the fake Claude never ran, nothing left running.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

A=7D3E1A52-6B4C-4F8D-9E0A-21B000000001
B=7D3E1A52-6B4C-4F8D-9E0A-21B000000002
D=/tmp/cortex-tauri-t21b
H=/tmp/cortex-tauri-t21b-home
V=/tmp/cortex-tauri-t21b-vault5k
R=/tmp/cortex-tauri-t21b-repo20k
GEN=/tmp/cortex-tauri-t21b-gen.py
FAKE=/tmp/cortex-tauri-t21b-fake-claude
FAKE_LOG=/tmp/cortex-tauri-t21b-fake-claude.log
ERR=/tmp/cortex-tauri-t21b.stderr
rm -rf $D $H $V $R $GEN $FAKE $FAKE_LOG && mkdir -p $D $H

cat > $GEN <<'PY'
import random, sys, pathlib
WORDS = "alpha beta gamma delta roadmap budget meeting design review parser index cache tree window scroll focus area launch release".split()
def notes(root, seed=21):
    rnd = random.Random(seed)
    dirs = [f"area-{a:02d}/sub-{s}/topic-{t}" for a in range(12) for s in range(9) for t in range(5)]
    out = [(dirs[n % len(dirs)], f"note-{n:04d}.md", f"{rnd.choice(WORDS).title()} {rnd.choice(WORDS)} {n:04d}", rnd.randint(800, 6000)) for n in range(4850)]
    for d, name, title, target in out:
        p = root / d / name
        p.parent.mkdir(parents=True, exist_ok=True)
        links = " ".join(f"[[{rnd.choice(out)[2]}]]" for _ in range(rnd.randint(1, 5)))
        text = f"---\ntitle: {title}\ntags: [{rnd.choice(WORDS)}, {rnd.choice(WORDS)}]\ndate: 2026-11-{rnd.randint(1, 28):02d}\naliases: [{title.lower()}]\n---\n# {title}\n\n{links}\n\n"
        body = []
        while len(text) + sum(map(len, body)) < target:
            body.append(" ".join(rnd.choice(WORDS) for _ in range(12)) + "\n")
        p.write_text(text + "".join(body))
    (root / "inbox").mkdir(exist_ok=True)
def put(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
def attachments(root):
    for i in range(1500):
        put(root / "attachments" / f"a{i // 100:02d}" / f"file-{i:04d}.{['pdf', 'docx', 'xlsx'][i % 3]}", bytes(4 * 1024))
def code(root):
    for i in range(15500):
        put(root / "src" / f"mod{i // 250:02d}" / f"unit{i:05d}.ts", f"export const v{i} = {i}\n".encode())
kind, dest = sys.argv[1], pathlib.Path(sys.argv[2])
notes(dest)
if kind == "vault":
    attachments(dest)
else:
    code(dest)
PY
/usr/bin/python3 -I $GEN vault $V || { echo "fixture generation failed"; exit 2 }
/usr/bin/python3 -I $GEN repo $R || { echo "fixture generation failed"; exit 2 }
print -r -- '#!/bin/sh
echo "started $*" >> '"$FAKE_LOG"'
exit 1' > $FAKE && chmod +x $FAKE

cat > $D/projects.json <<JSON
{
  "projects" : [
    { "dateAdded" : "2026-12-08T09:00:00Z", "id" : "$A", "name" : "vault5k", "rootPath" : "${V//\//\\/}" },
    { "dateAdded" : "2026-12-08T09:01:00Z", "id" : "$B", "name" : "repo20k", "rootPath" : "${R//\//\\/}" }
  ],
  "version" : 1
}
JSON

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
: > $ERR
t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE \
  FAKE_CLAUDE_SCENARIO=none FAKE_CLAUDE_LOG=$FAKE_LOG CORTEX_SECRET_BACKEND=memory \
  CORTEX_SMOKE=knowledge-writes $BIN 2>>$ERR)
code=$?
elapsed=$(( $(ms) - t0 ))
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "knowledge-writes: $line"
echo "knowledge-writes: exit $code in $elapsed ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok",'* ]] || { echo "  FAILED: not ok"; fail=1 }
[[ $line == *'"failed":[]}' ]] || { echo "  FAILED: $(print -r -- $line | sed -E 's/.*"failed":(.*)}$/\1/')"; fail=1 }
(( elapsed < 170000 )) || { echo "  FAILED: over 170 s"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }

# Outside: the two #triage items on disk, the burst on disk, the fake Claude never started.
items=$(grep -c '"path" : "inbox/burst-007.md"' $D/triage-state.json 2>/dev/null)
[[ $items == 2 ]] || { echo "  FAILED: triage-state.json holds $items burst items (want 2)"; fail=1 }
for area in $V $R; do
  n=$(ls $area/inbox | wc -l | tr -d ' ')
  [[ $n == 150 ]] || { echo "  FAILED: $area/inbox holds $n notes (want 150)"; fail=1 }
done
[[ -s $FAKE_LOG ]] && { echo "  FAILED: the fake Claude was started: $(cat $FAKE_LOG)"; fail=1 }
left=$(pgrep -f "$D(/| |$)" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left"; fail=1 }
(( fail == 0 )) && echo 't21b: ok' || echo 't21b: FAILED'
exit $fail
