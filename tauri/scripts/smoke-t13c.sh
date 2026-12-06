#!/bin/zsh
# T13c smoke: the docs speak English and their links resolve. Runs scripts/check-english.sh --docs on
# the real tree (must pass), then proves the check bites: a copy of the checker in /tmp/cortex-tauri-t13c
# with a clean tauri/ + docs/ tree (translated quote, code spans, a fenced command with Italian data, a
# valid link and anchor) must pass, and a dirty tree must fail on exactly its four planted problems:
# Italian prose, an Italian shell comment, a broken link, a missing anchor. Starts no app, touches
# nothing outside /tmp.
set -u
cd "${0:A:h}/.."
fail=0
T=/tmp/cortex-tauri-t13c
[[ $T == /tmp/* ]] || exit 2

out=$(zsh scripts/check-english.sh --docs 2>&1); code=$?
echo "$out" | tail -5
(( code == 0 )) || { echo "t13c: check-english --docs failed on the tree"; fail=1 }

rm -rf $T && mkdir -p $T/clean/tauri/scripts $T/clean/docs/impl $T/dirty/tauri/scripts $T/dirty/docs
cp scripts/check-english.mjs $T/clean/tauri/scripts/
cp scripts/check-english.mjs $T/dirty/tauri/scripts/

print -r -- '# Cortex Tauri

See [the plan](../docs/plan.md#data-switch) and `impl/T0.md`.' > $T/clean/tauri/README.md
print -r -- '# Plan

## Data switch

Francesco asked: «tutto in inglese» (“everything in English”). The marker is `tauri-scrittura.json`,
the folder `istruzioni/`, the flag `passaggio-dati.sh --esegui`. Back to [the top](#plan).

```sh
mkdir -p /tmp/cortex-prova/progetti/alfa   # a test project
echo "ciao" > /tmp/cortex-prova/progetti/alfa/nota.md
```' > $T/clean/docs/plan.md
print -r -- '# T0

Back to the [plan](../plan.md).' > $T/clean/docs/impl/T0.md
node $T/clean/tauri/scripts/check-english.mjs --docs > $T/clean.out 2>&1 \
  || { echo "t13c: clean docs flagged:"; cat $T/clean.out; fail=1 }

print -r -- '# Prose

La cartella dei dati resta quella di prima.' > $T/dirty/docs/prose.md
# One line, so the planted shell comment stays inside quotes for the code check.
printf '# Shell\n\n```sh\nls /tmp\n# controlla che la cartella esista\n```\n' > $T/dirty/docs/shell.md
print -r -- '# Link

See [the missing spec](missing.md).' > $T/dirty/docs/link.md
print -r -- '# Anchor

See [the switch](link.md#no-such-heading).' > $T/dirty/docs/anchor.md
node $T/dirty/tauri/scripts/check-english.mjs --docs > $T/dirty.out 2>&1; dirty=$?
n=$(grep -c ': ' $T/dirty.out)
if (( dirty == 1 )) && grep -q 'prose.md:3' $T/dirty.out && grep -q 'shell.md:5' $T/dirty.out \
  && grep -q 'link.md:3' $T/dirty.out && grep -q 'anchor.md:3' $T/dirty.out; then
  echo "t13c: planted Italian and broken links caught ($n lines)"
else
  echo "t13c: planted problems NOT caught (exit $dirty):"; cat $T/dirty.out; fail=1
fi

(( fail == 0 )) && echo 't13c: ok' || echo 't13c: FAILED'
exit $fail
