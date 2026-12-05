#!/bin/zsh
# Smoke di T4: scheda File dal vivo, finestra nascosta. Solo /tmp: CORTEX_DATA_DIR=/tmp/cortex-tauri-t4,
# HOME finto in /tmp, progetto con 2.000 note fixture, una nota da 200 KB e una da 2 MB. Misure (nel
# WebView, soglie controllate da Rust): task più lungo sul thread della UI durante la scansione
# (< 50 ms), primo fotogramma a 200 KB e 2 MB (< 100 ms), mediana per tasto nella nota da 2 MB
# (< 16 ms), autosalvataggio su disco, file scritto da fuori → nota aperta e albero (< 300 ms).
# Nessun agente: CORTEX_CLAUDE_BIN punta comunque al finto.
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
FAKE=${0:A:h}/../src-tauri/tests/fixtures/fake-claude
FAKE=${FAKE:A}
[[ -x $BIN ]] || { echo "manca $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=8C1F3B52-6A1E-4C55-9E2D-3B8F0A7C4D11
H=/tmp/cortex-tauri-t4-home
D=${CORTEX_DATA_DIR:-/tmp/cortex-tauri-t4}
[[ $D == /tmp/* ]] || { echo "CORTEX_DATA_DIR deve stare in /tmp"; exit 2 }
P=$D/progetti/note
fail=0
ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }

rm -rf $H $D && mkdir -p $H $P
# 2.000 note in 20 cartelle, la nota da guardare, le due grandi (il segno nella prima riga).
/usr/bin/python3 - "$P" <<'PY'
import os, sys
root = sys.argv[1]
for d in range(20):
    folder = os.path.join(root, "archivio", f"cartella-{d:02d}")
    os.makedirs(folder, exist_ok=True)
    for n in range(100):
        i = d * 100 + n
        with open(os.path.join(folder, f"nota-{i:04d}.md"), "w") as f:
            f.write(f"---\ntags: [prova, c{d}]\n---\n# Nota {i}\n\nTesto della nota {i} con un [link](altro.md) e **grassetto**.\n")
os.makedirs(os.path.join(root, "big"), exist_ok=True)
def big(path, mark, size):
    para = "Un paragrafo di prova con *corsivo*, **grassetto**, `codice` e un [link](x.md).\n\n"
    out = [f"# Nota grande {mark}\n\n"]
    n = len(out[0])
    i = 0
    while n < size:
        s = (f"## Sezione {i}\n\n" if i % 20 == 0 else "") + para
        out.append(s); n += len(s); i += 1
    with open(path, "w") as f:
        f.write("".join(out))
big(os.path.join(root, "big", "200k.md"), "CORTEX-SEGNO-200K", 200 * 1024)
big(os.path.join(root, "big", "2m.md"), "CORTEX-SEGNO-2M", 2 * 1024 * 1024 - 4096)
with open(os.path.join(root, "watch.md"), "w") as f:
    f.write("# Da guardare\n\nPrima versione.\n")
with open(os.path.join(root, "README.md"), "w") as f:
    f.write("# Note di prova\n")
PY
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-12-05T09:15:00Z",
      "id" : "$PID",
      "name" : "note",
      "rootPath" : "${P//\//\\/}"
    }
  ],
  "version" : 1
}
JSON
size2m=$(stat -f %z $P/big/2m.md)

t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=$FAKE \
  CORTEX_SMOKE=files $BIN 2>/tmp/cortex-tauri-t4.stderr)
code=$?
t1=$(ms)
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "files: $line"
echo "files: uscita $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FALLITO: codice $code (stderr in /tmp/cortex-tauri-t4.stderr)"; fail=1 }
[[ $line == '{"smoke":"ok",'* ]] || { echo "  FALLITO: rapporto non ok"; fail=1 }
(( t1 - t0 < 60000 )) || { echo "  FALLITO: oltre 60 s"; fail=1 }

# Da fuori: la nota grande ha i tasti in testa e nient'altro di cambiato (stessa coda, niente
# a capo convertiti), il file creato da fuori c'è, niente file temporanei lasciati in giro.
check=$(/usr/bin/python3 - "$P" "$size2m" <<'PY'
import os, sys, glob
root, before = sys.argv[1], int(sys.argv[2])
big = open(os.path.join(root, "big", "2m.md"), "rb").read()
ok = big.startswith(b"cortex-tasti-") and len(big) == before + 40 and b"\r" not in big
fresh = glob.glob(os.path.join(root, "nuova-da-fuori-*.md"))
tmp = [p for p in glob.glob(os.path.join(root, "**", "*"), recursive=True) if ".tmp" in os.path.basename(p) or os.path.basename(p).startswith(".cortex-")]
print("ok" if ok and len(fresh) == 1 and not tmp else f"no big={ok} fresh={len(fresh)} tmp={tmp[:3]}")
PY
)
echo "files: disco $check"
[[ $check == ok ]] || { echo "  FALLITO: file su disco inattesi"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FALLITO: .instance.lock non rimosso"; fail=1 }
exit $fail
