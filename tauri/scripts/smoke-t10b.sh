#!/bin/zsh
# T10b smoke: the terminal takes the theme and marks your lines. /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t10b, fake HOME in /tmp with its own .zshrc, shell /bin/zsh.
# The frontend opens the shell in a real xterm instance with the theme's colours, types `echo a` and
# `false`, counts the OSC 133 marks; Rust checks that no file under HOME was created or changed
# while the shell runs. No agents, no `claude`.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=3F2504E0-4F89-11D3-9A0C-0305E82C3301
D=/tmp/cortex-tauri-t10b
H=/tmp/cortex-tauri-t10b-home
ERR=/tmp/cortex-tauri-t10b.stderr
rm -rf $D $H && mkdir -p $D/progetti/alfa $H
print -r -- "# alfa" > $D/progetti/alfa/README.md
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-11-02T09:15:00Z",
      "id" : "$PID",
      "name" : "alfa",
      "rootPath" : "${D//\//\\/}\/progetti\/alfa"
    }
  ],
  "version" : 1
}
JSON
print -r -- '{ "shellPath" : "/bin/zsh" }' > $D/terminal-settings.json
# The fake «user's» .zshrc. HISTFILE off: on exit zsh would write its history in HOME
# (macOS's /etc/zshrc does it, not Cortex), and the check after the exit would count it.
print -r -- $'export CORTEX_PROVA_ZSHRC=1\nunset HISTFILE' > $H/.zshrc
before=$(cd $H && ls -lAT)

fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u ZDOTDIR \
  HOME=$H SHELL=/bin/zsh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=/nonesiste/claude \
  CORTEX_SMOKE=terminal-theme $BIN 2>$ERR)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "terminal-theme: $line"
echo "terminal-theme: exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
[[ $line == '{"smoke":"ok","ansi16":true,"marks":2,"errorMarks":1,"homeUntouched":true}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
(( t1 - t0 < 30000 )) || { echo "  FAILED: over 30 s"; fail=1 }

# The integration scripts live in the data folder; HOME is as before even after the exit.
[[ -f $D/shell-integration/zsh/.zshenv && -f $D/shell-integration/zsh/cortex.zsh ]] || { echo "  FAILED: integration scripts missing"; fail=1 }
after=$(cd $H && ls -lAT)
[[ $before == $after ]] && echo "terminal-theme: fake HOME identical after the exit" || { echo "  FAILED: HOME changed"; diff <(print -r -- $before) <(print -r -- $after); fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
left=$(pgrep -f "$D" | wc -l | tr -d ' ')
[[ $left == 0 ]] || { echo "  FAILED: $left processes left"; fail=1 }
exit $fail
