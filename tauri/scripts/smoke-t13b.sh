#!/bin/zsh
# T13b smoke: the code speaks English. Runs scripts/check-english.sh on the real tree (must pass), then
# proves the check bites: a copy of the checker in /tmp/cortex-tauri-t13b with one Italian comment, one
# Italian Rust test name and one Italian script message must fail, and the same tree with only the
# allowlisted compatibility names must pass. Starts no app, touches nothing outside /tmp.
set -u
cd "${0:A:h}/.."
fail=0
T=/tmp/cortex-tauri-t13b
[[ $T == /tmp/* ]] || exit 2

out=$(zsh scripts/check-english.sh 2>&1); code=$?
echo "$out" | tail -5
(( code == 0 )) || { echo "t13b: check-english failed on the tree"; fail=1 }

rm -rf $T && mkdir -p $T/scripts $T/src $T/src-tauri/src $T/src-tauri/tests
cp scripts/check-english.mjs $T/scripts/
print -r -- '// Persisted as `istruzioni/`; the flag is --esegui.' > $T/src/ok.ts
print -r -- '/// Reads `registro/<date>-<runId>.md` (see passaggio-dati).' > $T/src-tauri/src/ok.rs
print -r -- '#!/bin/zsh
# Runs passaggio-dati.sh --esegui in /tmp.
echo "done: tauri-scrittura.json written"' > $T/scripts/ok.sh
node $T/scripts/check-english.mjs > $T/clean.out 2>&1 \
  || { echo "t13b: allowlisted names flagged:"; cat $T/clean.out; fail=1 }

print -r -- '// Legge il file della chat e lo riscrive.' > $T/src/bad.ts
print -r -- '#[test]
fn la_chat_resta_uguale() {}' > $T/src-tauri/tests/bad.rs
print -r -- 'echo "manca la cartella dei dati"' > $T/scripts/bad.sh
node $T/scripts/check-english.mjs > $T/dirty.out 2>&1; dirty=$?
n=$(grep -c ': ' $T/dirty.out)
if (( dirty == 1 )) && grep -q 'bad.ts:1' $T/dirty.out && grep -q 'bad.rs:2' $T/dirty.out \
  && grep -q 'bad.sh:1' $T/dirty.out; then
  echo "t13b: planted Italian caught ($n lines)"
else
  echo "t13b: planted Italian NOT caught (exit $dirty):"; cat $T/dirty.out; fail=1
fi

(( fail == 0 )) && echo 't13b: ok' || echo 't13b: FAILED'
exit $fail
