#!/bin/zsh
# T1 smoke: the live chat, with the FAKE Claude. /tmp only: CORTEX_DATA_DIR=/tmp/cortex-tauri-t1.
# The frontend creates a chat in the fixture project, sends «ciao», waits for the end of the turn; Rust
# reads the chat back from disk and prints the outcome. Never the real `claude`.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }
[[ -x $FAKE ]] || { echo "fake Claude missing: $FAKE"; exit 2 }

D=/tmp/cortex-tauri-t1
LOG=/tmp/cortex-tauri-t1.claude.log
rm -rf $D $LOG && mkdir -p $D/progetti/alfa
print -r -- "# alfa" > $D/progetti/alfa/README.md
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-11-02T09:15:00Z",
      "id" : "3F2504E0-4F89-11D3-9A0C-0305E82C3301",
      "name" : "alfa",
      "rootPath" : "${D//\//\\/}\/progetti\/alfa"
    }
  ],
  "version" : 1
}
JSON

fail=0
t0=$(perl -MTime::HiRes=time -e 'printf "%.0f", time*1000')
out=$(env -u CORTEX_WRITE_REAL_DATA CORTEX_DATA_DIR=$D CORTEX_CLAUDE_BIN=$FAKE FAKE_CLAUDE_SCENARIO=tools FAKE_CLAUDE_LOG=$LOG CORTEX_SMOKE=chat $BIN 2>/tmp/cortex-tauri-t1.stderr)
code=$?
t1=$(perl -MTime::HiRes=time -e 'printf "%.0f", time*1000')
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "chat: $line"
echo "chat: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in /tmp/cortex-tauri-t1.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok","chatFile":true,"messages":2,"tools":2,"resumeNext":true}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 30000 )) || { echo "  FAILED: over 30 s"; fail=1 }

# The fake CLI was called once, in the project folder, with --session-id and in Read mode.
calls=$(grep -c -- '--fine--' $LOG 2>/dev/null || echo 0)
[[ $calls == 1 ]] || { echo "  FAILED: $calls calls to the fake Claude"; fail=1 }
grep -qx -- '--session-id' $LOG || { echo "  FAILED: --session-id missing"; fail=1 }
grep -qx -- 'default' $LOG || { echo "  FAILED: mode other than Read"; fail=1 }
cwd=$(sed -n '/^--cwd--$/{n;p;}' $LOG)
[[ $cwd == ${${:-$D/progetti/alfa}:A} ]] || { echo "  FAILED: folder $cwd"; fail=1 }
echo "chat: fake Claude called $calls time(s) in $cwd with --session-id, Read mode"

# Files written: the chat and the index, in the Swift format, only inside $D.
chats=( $D/conversations/3F2504E0-4F89-11D3-9A0C-0305E82C3301/*.json(N) )
echo "chat: file in $D/conversations: ${#chats}"
(( ${#chats} == 2 )) || { echo "  FAILED: expected chat + index.json"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
exit $fail
