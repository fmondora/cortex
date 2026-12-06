#!/bin/zsh
# T8 measurements on the bundle's Release binary (`npm run tauri build`), always with a fake
# CORTEX_DATA_DIR and HOME in /tmp: size of the `.app`, start up to the first draw with the projects
# tree (CORTEX_SMOKE=1, hidden window), idle RAM (CORTEX_SMOKE=idle: after the first draw it stays
# open with the window hidden; main process + WebKit processes born with it). Installs nothing,
# opens no visible window, closes only the process it started. Report on stdout.
set -u
cd "${0:A:h}/.."
APP="src-tauri/target/release/bundle/macos/Cortex Tauri.app"
BIN="$APP/Contents/MacOS/cortex-tauri"
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build"; exit 2 }
D=/tmp/cortex-tauri-t8-misure
H=/tmp/cortex-tauri-t8-misure-home
rm -rf $D $H && mkdir -p $D/progetti/alfa $H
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
run() { env -i PATH=/usr/bin:/bin HOME=$H CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin "$@" }

echo "== Size"
kb=$(du -sk "$APP" | cut -f1)
bytes=$(stat -f %z "$BIN")
printf '.app: %.2f MB (%d KB on disk); executable: %.2f MB\n' $(( kb / 1024.0 )) $kb $(( bytes / 1048576.0 ))

echo "== Start up to the first draw (projects tree in the DOM), 6 runs"
times=()
for i in 1 2 3 4 5 6; do
  t=$(run CORTEX_SMOKE=1 perl -MTime::HiRes=time -e '$t0=time; my $pid = open(my $f, "-|") // die; if (!$pid) { exec { $ARGV[0] } @ARGV; die } while(<$f>){ if(/^\{"smoke":"ok"/){ printf "%.0f", (time-$t0)*1000; } } close $f;' -- $BIN)
  [[ -n $t ]] || { echo "run $i: no report"; exit 1 }
  times+=($t)
done
sorted=(${(on)times})
echo "runs (ms): $times  → first $times[1] ms, median $sorted[4] ms, maximum $sorted[-1] ms"

echo "== Idle RAM (one project, no open chat, hidden window), after 5 s"
before=(${(f)"$(/bin/ps -axo pid=,comm= | grep 'com.apple.WebKit' | awk '{print $1}')"})
out=/tmp/cortex-tauri-t8-misure.out
env -i PATH=/usr/bin:/bin HOME=$H CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_SMOKE=idle $BIN > $out 2>/dev/null &
pid=$!
# If the script is interrupted (Ctrl-C, error) the measured app must not stay open: only its pid.
trap 'kill $pid 2>/dev/null' EXIT INT TERM
for _ in {1..100}; do grep -q '^{"smoke":"ok"' $out 2>/dev/null && break; sleep 0.1; done
grep -q '^{"smoke":"ok"' $out || { echo "no report"; kill $pid; exit 1 }
sleep 5
after=(${(f)"$(/bin/ps -axo pid=,comm= | grep 'com.apple.WebKit' | awk '{print $1}')"})
mine=(${after:|before})
fp() { footprint -p $1 2>/dev/null | sed -n 's/.*Footprint: \([0-9.]* [KMG]B\).*/\1/p' | head -1 }
tomb() { local v=${1% *} u=${1#* }; case $u in KB) printf '%.1f' $(( v / 1024.0 ));; MB) printf '%.1f' $v;; GB) printf '%.1f' $(( v * 1024.0 ));; *) echo 0;; esac }
total_rss=0 total_fp=0
line() { # $1 pid
  local rss name f; rss=$(/bin/ps -o rss= -p $1 | tr -d ' '); name=$(/bin/ps -o comm= -p $1 | sed 's#.*/##')
  f=$(fp $1)
  printf '  %-45s pid %-6s RSS %6.1f MB  footprint %s\n' $name $1 $(( ${rss:-0} / 1024.0 )) ${f:-?}
  total_rss=$(( total_rss + ${rss:-0} ))
  [[ -n $f ]] && total_fp=$(( total_fp + $(tomb $f) ))
}
line $pid
for p in $mine; do line $p; done
printf 'total: RSS %.1f MB, footprint %.1f MB (%d WebKit processes born with the app)\n' $(( total_rss / 1024.0 )) $total_fp ${#mine}
kill $pid; wait $pid 2>/dev/null
rm -f $out
