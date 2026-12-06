#!/bin/zsh
# Smoke di T8: passaggio ai dati veri e andata e ritorno con Swift. SOLO /tmp: la «cartella reale»
# è quella di un HOME finto (/tmp/cortex-tauri-t8-home/Library/Application Support/Cortex), i backup in
# /tmp/cortex-tauri-t8-backup, l'app Swift «aperta» è un'uscita di ps finta. Mai la vera Application
# Support, mai l'app Swift vera, mai processi non nostri.
#   1. prova (dry-run): niente cambia, nessun backup
#   2. app Swift «aperta» o un'istanza viva sul lock → rifiuto, niente scritto
#   3. --esegui --abilita con un file rotto → backup verificato ma scrittura spenta (uscita 3)
#   4. l'app (debug, HOME finto, senza CORTEX_DATA_DIR) resta in sola lettura e non tocca nulla
#   5. --esegui --abilita --accetta-avvisi → marcatore; l'app parte in scrittura e toglie il lock all'uscita; rilanciato senza --accetta-avvisi dice che resta accesa
#   6. --esegui --disabilita → l'app torna in sola lettura
#   7. --ripristina: prova, poi vero (dati identici al primo backup, quelli di prima messi da parte);
#      un ripristino che fallisce a metà spegne il marcatore copiato;
#      un backup alterato si rifiuta (uscita 4)
#   8. andata e ritorno con Swift (se c'è swiftc): Swift scrive con i suoi store, Tauri legge e
#      riscrive (cargo test), Swift rilegge con i suoi store e riscrive ogni file identico
set -u
cd "${0:A:h}/.."
ROOT=$PWD
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "manca $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }
H=/tmp/cortex-tauri-t8-home
C="$H/Library/Application Support/Cortex"
BK=/tmp/cortex-tauri-t8-backup
PS=/tmp/cortex-tauri-t8-ps.txt
export PASSAGGIO_SOLO_TMP=1 PASSAGGIO_PS_FILE=$PS
fail=0
ko() { echo "  FALLITO: $*"; fail=1 }
impronta() { ( cd -- $1 && find . -type f -print0 | sort -z | xargs -0 shasum -a 256 ) }
passa() { scripts/passaggio-dati.sh --dati $C --backup-in $BK --bin $BIN "$@" }
app() { env -u CORTEX_DATA_DIR -u CORTEX_WRITE_REAL_DATA HOME=$H CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_SMOKE=1 $BIN 2>/dev/null | grep '^{"smoke"' }
app_ok() { [[ $1 == '{"smoke":"ok"'* ]] || ko "l'app non ha disegnato: $1" }
swift_aperta() { /bin/ps -axo comm= | grep -q 'Cortex\.app/Contents/MacOS/Cortex$' }

# Dati di prova: la cartella scritta dagli store Swift (fixture T8), più un log, una chat rotta.
rm -rf $H $BK /tmp/cortex-t8-progetti && mkdir -p "$C" $BK /tmp/cortex-t8-progetti/{alfa,beta,gamma}
cp -R src-tauri/tests/fixtures/swift/t8/dati/. "$C"/
PID_ALFA=3F2504E0-4F89-11D3-9A0C-0305E82C3301
echo '{ "version" : 1, "conversation" : ' > "$C/conversations/$PID_ALFA/99999999-0000-0000-0000-000000000000.json"
: > $PS

echo "== 1. prova"
before=$(impronta $C)
out=$(passa); code=$?
print -r -- "$out" | sed 's/^/   /'
[[ $code == 0 ]] || ko "uscita $code"
[[ $(impronta $C) == $before ]] || ko "la prova ha cambiato i dati"
[[ -z $(ls $BK) ]] || ko "la prova ha creato un backup"
[[ $out == *'1 errori'* && $out == *'1 in formato vecchio'* ]] || ko "la verifica non ha visto il file rotto e il pre-v11"

echo "== 2. app Swift «aperta», istanza viva sul lock"
print '/Applications/Cortex.app/Contents/MacOS/Cortex' > $PS
out=$(passa --esegui --abilita); code=$?
[[ $code == 1 && $out == *"app Cortex (Swift) è aperta"* ]] || ko "Swift aperta: uscita $code"
: > $PS
sleep 30 & SLEEPER=$!
printf '{\n  "app" : "tauri",\n  "pid" : %d,\n  "startedAt" : "2026-12-06T10:00:00Z"\n}' $SLEEPER > "$C/.instance.lock"
out=$(passa --esegui --abilita); code=$?
[[ $code == 1 && $out == *"tiene"* ]] || ko "istanza viva: uscita $code"
kill $SLEEPER; wait $SLEEPER 2>/dev/null
rm -f "$C/.instance.lock"
[[ $(impronta $C) == $before && -z $(ls $BK) ]] && echo "   rifiutato due volte, niente scritto" || ko "qualcosa è stato scritto"

echo "== 3. --esegui --abilita con un file rotto"
out=$(passa --esegui --abilita); code=$?
print -r -- "$out" | sed 's/^/   /'
[[ $code == 3 ]] || ko "uscita $code (attesa 3)"
[[ -e "$C/tauri-scrittura.json" ]] && ko "marcatore scritto nonostante gli errori"
FIRST=$(ls -d $BK/Cortex-* | grep -v '\.' | head -1)
[[ -d $FIRST && -f $FIRST.sha256 && -f $FIRST.verifica.json ]] || ko "backup, impronta o rapporto mancanti"
[[ $(impronta $FIRST) == $before ]] && echo "   backup identico ai dati: $FIRST" || ko "backup diverso dai dati"

echo "== 4. l'app senza marcatore: sola lettura, niente toccato"
line=$(app)
echo "   $line"
app_ok $line
[[ $line == *'"isolated":false,"writable":false,"readonlyReason":"realDataProtected"'* ]] || ko "riga inattesa"
[[ $(impronta $C) == $before ]] || ko "l'app protetta ha cambiato i dati"

echo "== 5. --esegui --abilita --accetta-avvisi → l'app scrive"
sleep 1  # backup con un nome nuovo (al secondo)
out=$(passa --esegui --abilita --accetta-avvisi); code=$?
print -r -- "$out" | sed 's/^/   /'
[[ $code == 0 ]] || ko "uscita $code"
grep -q '"enabled" : true' "$C/tauri-scrittura.json" 2>/dev/null || ko "marcatore non acceso"
line=$(app)
echo "   $line"
app_ok $line
if swift_aperta; then
  echo "   (l'app Swift vera è aperta su questo Mac: l'app resta giustamente in sola lettura)"
  [[ $line == *'"readonlyReason":"swiftAppRunning"'* ]] || ko "riga inattesa"
else
  [[ $line == *'"isolated":false,"writable":true,'*'"lock":true'* ]] || ko "riga inattesa: non scrive"
fi
[[ -e "$C/.instance.lock" ]] && ko ".instance.lock non rimosso"
echo "   di nuovo --esegui --abilita, con la scrittura già accesa e un file rotto"
# L'app in scrittura ha già messo da parte la chat rotta di prima: ne serve un'altra.
echo '{ "version" : 1, "conversation" : ' > "$C/conversations/$PID_ALFA/88888888-0000-0000-0000-000000000000.json"
ls "$C/conversations/$PID_ALFA" | grep -q '^99999999-0000-0000-0000-000000000000\.corrotto-' && echo "   (la chat rotta di prima è stata messa da parte dall'app, con backup accanto)"
sleep 1
out=$(passa --esegui --abilita); code=$?
[[ $code == 3 && $out == *"GIÀ accesa"* ]] && echo "   uscita 3, e dice che la scrittura resta accesa" || ko "riabilita con errori: uscita $code, senza dire che resta accesa"
grep -q '"enabled" : true' "$C/tauri-scrittura.json" || ko "il marcatore acceso è cambiato"
ON_BK=$(ls -d $BK/Cortex-* | grep -v '\.' | tail -1)
grep -q '"enabled" : true' $ON_BK/tauri-scrittura.json 2>/dev/null || ko "manca il backup con il marcatore acceso"

echo "== 6. --esegui --disabilita"
out=$(passa --esegui --disabilita); code=$?
[[ $code == 0 ]] || ko "uscita $code"
grep -q '"enabled" : false' "$C/tauri-scrittura.json" || ko "marcatore non spento"
line=$(app)
echo "   $line"
app_ok $line
[[ $line == *'"writable":false,"readonlyReason":"realDataProtected"'* ]] || ko "riga inattesa"

echo "== 7. --ripristina"
echo "nota a mano" > "$C/logs/dopo.log"
now=$(impronta $C)
out=$(passa --ripristina $FIRST); code=$?
[[ $code == 0 && $(impronta $C) == $now ]] || ko "la prova del ripristino ha cambiato qualcosa ($code)"
out=$(passa --esegui --ripristina $FIRST); code=$?
print -r -- "$out" | sed 's/^/   /'
[[ $code == 0 ]] || ko "uscita $code"
[[ $(impronta $C) == $before ]] || ko "dati ripristinati diversi dal backup"
[[ -e "$C/tauri-scrittura.json" ]] && ko "il marcatore è rimasto dopo il ripristino"
aside=( "$C".prima-del-ripristino-*(N) )
[[ ${#aside} == 1 && -f $aside[1]/logs/dopo.log ]] && echo "   i dati di prima sono in $aside[1]" || ko "dati di prima non messi da parte"
cp -R $FIRST /tmp/cortex-tauri-t8-backup/Cortex-alterato && cp $FIRST.sha256 /tmp/cortex-tauri-t8-backup/Cortex-alterato.sha256
echo x >> /tmp/cortex-tauri-t8-backup/Cortex-alterato/projects.json
out=$(passa --esegui --ripristina /tmp/cortex-tauri-t8-backup/Cortex-alterato); code=$?
[[ $code == 4 && $(impronta $C) == $before ]] && echo "   backup alterato rifiutato (uscita 4)" || ko "backup alterato: uscita $code"
# Ripristino che fallisce a metà da un backup col marcatore acceso: un `ditto` finto (solo in /tmp)
# copia e poi esce con errore. Il marcatore copiato deve restare spento.
FD=/tmp/cortex-tauri-t8-ditto; mkdir -p $FD
printf '#!/bin/sh\n/usr/bin/ditto "$@"\nexit 1\n' > $FD/ditto; chmod +x $FD/ditto
sleep 1
out=$(PATH=$FD:$PATH passa --esegui --ripristina $ON_BK); code=$?
print -r -- "$out" | grep -E 'NO:|marcatore' | sed 's/^/   /'
[[ $code == 1 ]] || ko "ripristino a metà: uscita $code (attesa 1)"
grep -q '"enabled" : false' "$C/tauri-scrittura.json" 2>/dev/null && echo "   ripristino a metà: marcatore copiato spento" || ko "ripristino a metà: marcatore ancora acceso"
line=$(app)
app_ok $line
[[ $line == *'"writable":false,"readonlyReason":"realDataProtected"'* ]] || ko "dopo un ripristino a metà l'app non è in sola lettura: $line"

echo "== 8. andata e ritorno con Swift"
if ! command -v swiftc >/dev/null; then
  echo "   swiftc non c'è: resta il test cargo sulle fixture Swift (t8_andata_ritorno)"
else
  S=/tmp/cortex-t8-swift; T=/tmp/cortex-tauri-t8-ritorno; CS=$ROOT/../Cortex
  mkdir -p $S
  src=src-tauri/tests/fixtures/swift/genera-t8.swift
  if [[ ! -x $S/genera-t8 || $src -nt $S/genera-t8 ]]; then
    cp $src $S/main.swift
    ( cd $S && swiftc -o genera-t8 $CS/Models/Conversation.swift $CS/Models/ChatPermissions.swift $CS/Models/Project.swift \
        $CS/Models/WorktreeSession.swift $CS/Models/AgentProvider.swift $CS/Models/TerminalSession.swift \
        $CS/Services/TerminalCommandBuilder.swift $CS/Services/ClaudeStreamParser.swift $CS/Services/AgentProcess.swift \
        $CS/Services/ProcessGroup.swift $CS/Services/DateText.swift $CS/Services/CortexData.swift \
        $CS/Stores/ProjectStore.swift $CS/Stores/ConversationArchive.swift $CS/Stores/ChatPermissionDefaults.swift main.swift ) \
      || ko "compilazione Swift"
  fi
  $S/genera-t8 scrivi $S/dati $S/riassunto.json | sed 's/^/   swift /'
  diff -r $S/dati src-tauri/tests/fixtures/swift/t8/dati >/dev/null && diff -q $S/riassunto.json src-tauri/tests/fixtures/swift/t8/riassunto.json >/dev/null \
    && echo "   le fixture del repo sono quelle che Swift scrive oggi" || ko "fixture Swift non aggiornate"
  # `cargo test` ricompila anche target/debug/cortex-tauri: con `tauri/custom-protocol`, come fa
  # `npm run tauri build -- --debug`, così il binario resta quello che disegna da solo (senza, cerca il
  # server di Vite e gli smoke successivi vanno in timeout).
  ( cd src-tauri && CORTEX_T8_SWIFT_DIR=$S CORTEX_T8_TAURI_DIR=$T cargo test -q --features tauri/custom-protocol --test t8_andata_ritorno 2>&1 | grep -E 'test result|panicked' | sed 's/^/   tauri /' )
  [[ -f $T/riassunto-tauri.json ]] || ko "Tauri non ha scritto"
  $S/genera-t8 leggi $T/dati $T/riassunto-swift.json | sed 's/^/   swift /' || ko "Swift non rilegge i file di Tauri (o non li riscrive identici)"
  diff $T/riassunto-tauri.json $T/riassunto-swift.json && echo "   Swift legge esattamente ciò che Tauri ha scritto" || ko "riassunti diversi"
  ls -d /tmp/cortex-t8-progetti >/dev/null

  echo "== 9. chiavi di T10a lette da Swift"
  # I dati di Swift con le chiavi nuove (chatID, stopReason, terminalSpans, via, agentIdleMinutes,
  # maxLiveAgents): Swift li decodifica tutti, con lo stesso riassunto; riscrivendo le perde (atteso).
  N=/tmp/cortex-t10a-swift; rm -rf $N && mkdir -p $N && cp -R $S/dati $N/dati
  python3 - $N/dati <<'PY'
import json, sys
d = sys.argv[1]; P = '3F2504E0-4F89-11D3-9A0C-0305E82C3301'
def edit(path, f):
    v = json.load(open(path)); f(v); json.dump(v, open(path, 'w'), indent=2, sort_keys=True)
def term(v):
    for r in v['terminals']: r['chatID'] = '22222222-3333-4444-5555-666666666666'; r['stopReason'] = 'idle'
def conv(v):
    v['conversation']['terminalSpans'] = [{'terminalID': 'AAAAAAAA-0000-4000-8000-000000000001',
        'startedAt': '2026-12-03T09:00:00Z', 'endedAt': '2026-12-03T09:30:00Z'}]
    for m in v['conversation']['messages']: m['via'] = 'terminal'
edit(f'{d}/terminals/{P}.json', term)
edit(f'{d}/conversations/{P}/22222222-3333-4444-5555-666666666666.json', conv)
edit(f'{d}/terminal-settings.json', lambda v: v.update(agentIdleMinutes=30, maxLiveAgents=6))
PY
  out=$($S/genera-t8 leggi $N/dati $N/riassunto.json 2>&1); print -r -- "$out" | tail -1 | sed 's/^/   swift /'
  bad=$(print -r -- "$out" | grep -v 'non si riscrive identico' | grep -v 'pre-v11' | grep -E 'PROBLEMA|errore')
  [[ -z $bad ]] || ko "Swift non decodifica le chiavi di T10a: $bad"
  diff -q $N/riassunto.json $S/riassunto.json >/dev/null && echo "   Swift legge i file con le chiavi di T10a (e riscrivendo le perde, come previsto)" \
    || ko "con le chiavi di T10a Swift legge altro"
fi

[[ $fail == 0 ]] && echo "smoke T8: ok" || echo "smoke T8: FALLITO"
exit $fail
