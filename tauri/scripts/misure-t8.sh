#!/bin/zsh
# Misure di T8 sul binario Release del bundle (`npm run tauri build`), sempre con CORTEX_DATA_DIR e
# HOME finti in /tmp: dimensione dell'`.app`, avvio fino al primo disegno con l'albero dei progetti
# (CORTEX_SMOKE=1, finestra nascosta), RAM a riposo (CORTEX_SMOKE=riposo: dopo il primo disegno resta
# aperta a finestra nascosta; processo principale + processi WebKit nati con lei). Non installa nulla,
# non apre finestre visibili, chiude solo il processo che ha avviato. Rapporto su stdout.
set -u
cd "${0:A:h}/.."
APP="src-tauri/target/release/bundle/macos/Cortex Tauri.app"
BIN="$APP/Contents/MacOS/cortex-tauri"
[[ -x $BIN ]] || { echo "manca $BIN: npm run tauri build"; exit 2 }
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

echo "== Dimensione"
kb=$(du -sk "$APP" | cut -f1)
bytes=$(stat -f %z "$BIN")
printf '.app: %.2f MB (%d KB su disco); eseguibile: %.2f MB\n' $(( kb / 1024.0 )) $kb $(( bytes / 1048576.0 ))

echo "== Avvio fino al primo disegno (albero dei progetti nel DOM), 6 giri"
times=()
for i in 1 2 3 4 5 6; do
  t=$(run CORTEX_SMOKE=1 perl -MTime::HiRes=time -e '$t0=time; my $pid = open(my $f, "-|") // die; if (!$pid) { exec { $ARGV[0] } @ARGV; die } while(<$f>){ if(/^\{"smoke":"ok"/){ printf "%.0f", (time-$t0)*1000; } } close $f;' -- $BIN)
  [[ -n $t ]] || { echo "giro $i: nessun rapporto"; exit 1 }
  times+=($t)
done
sorted=(${(on)times})
echo "giri (ms): $times  → primo $times[1] ms, mediana $sorted[4] ms, massimo $sorted[-1] ms"

echo "== RAM a riposo (un progetto, nessuna chat aperta, finestra nascosta), dopo 5 s"
before=(${(f)"$(/bin/ps -axo pid=,comm= | grep 'com.apple.WebKit' | awk '{print $1}')"})
out=/tmp/cortex-tauri-t8-misure.out
env -i PATH=/usr/bin:/bin HOME=$H CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_SMOKE=riposo $BIN > $out 2>/dev/null &
pid=$!
# Se lo script si interrompe (Ctrl-C, errore) l'app di misura non deve restare aperta: solo il suo pid.
trap 'kill $pid 2>/dev/null' EXIT INT TERM
for _ in {1..100}; do grep -q '^{"smoke":"ok"' $out 2>/dev/null && break; sleep 0.1; done
grep -q '^{"smoke":"ok"' $out || { echo "nessun rapporto"; kill $pid; exit 1 }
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
printf 'totale: RSS %.1f MB, footprint %.1f MB (%d processi WebKit nati con l'\''app)\n' $(( total_rss / 1024.0 )) $total_fp ${#mine}
kill $pid; wait $pid 2>/dev/null
rm -f $out
