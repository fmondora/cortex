#!/bin/zsh
# Passaggio ai dati veri (T8). Di default è una PROVA: guarda, verifica in sola lettura e dice che
# cosa farebbe, senza scrivere nulla. Solo con --esegui fa davvero le cose.
#
#   scripts/passaggio-dati.sh                         prova: controlli + verifica (sola lettura)
#   scripts/passaggio-dati.sh --esegui                backup completo e datato + verifica del backup
#   scripts/passaggio-dati.sh --esegui --abilita      come sopra, poi accende la scrittura per Cortex Tauri
#   scripts/passaggio-dati.sh --esegui --disabilita   spegne la scrittura (il marcatore resta, spento)
#   scripts/passaggio-dati.sh --esegui --ripristina <backup>
#                                                     rimette il backup al posto dei dati (quelli di
#                                                     adesso vanno da parte, mai cancellati)
# Opzioni: --dati <cartella>       (predefinita: ~/Library/Application Support/Cortex)
#          --backup-in <cartella>  (predefinita: ~/Library/Application Support/Cortex-backup-tauri)
#          --bin <cortex-tauri>    (predefinito: il binario Release, poi quello di debug)
#          --accetta-avvisi        accende la scrittura anche se la verifica trova file illeggibili
#                                  o più recenti (l'app li mette da parte o li lascia stare)
# Mai con l'app Swift aperta né con Cortex Tauri aperto sulla stessa cartella: si guarda soltanto
# (ps), non si tocca nessun processo.
# Uscita: 0 fatto (o prova riuscita), 1 condizioni non rispettate, 2 uso sbagliato, 3 la verifica ha
# trovato errori e la scrittura non si accende, 4 il backup non coincide con i dati.
# Per le prove: PASSAGGIO_SOLO_TMP=1 rifiuta ogni cartella fuori da /tmp; PASSAGGIO_PS_FILE=<file>
# usa quel testo al posto dell'uscita di `ps -axo comm=`.
set -u
setopt pipefail extendedglob
export LC_ALL=C  # l'impronta (ordine dei file) non deve dipendere dalla lingua del terminale
SELF=${0:A}

MARKER=tauri-scrittura.json
ACCESO_RE='"enabled"[[:space:]]*:[[:space:]]*true'
SPENTO_RE='"enabled"[[:space:]]*:[[:space:]]*false'
DATI="$HOME/Library/Application Support/Cortex"
BACKUP_IN="$HOME/Library/Application Support/Cortex-backup-tauri"
BIN=""
ESEGUI=0 ABILITA=0 DISABILITA=0 ACCETTA=0 RIPRISTINA=""

uso() { sed -n '2,25p' $SELF | sed 's/^# \{0,1\}//'; exit 2 }
while (( $# )); do
  case $1 in
    --dati) DATI=${2:?}; shift ;;
    --backup-in) BACKUP_IN=${2:?}; shift ;;
    --bin) BIN=${2:?}; shift ;;
    --esegui) ESEGUI=1 ;;
    --abilita) ABILITA=1 ;;
    --disabilita) DISABILITA=1 ;;
    --ripristina) RIPRISTINA=${2:?}; shift ;;
    --accetta-avvisi) ACCETTA=1 ;;
    -h|--help) uso ;;
    *) echo "opzione sconosciuta: $1"; uso ;;
  esac
  shift
done
(( ABILITA + DISABILITA + (${#RIPRISTINA} > 0) > 1 )) && { echo "una sola fra --abilita, --disabilita, --ripristina"; exit 2 }

prova() { (( ESEGUI )) || print -r -- "  [prova] $*" }
fai() { print -r -- "  $*" }
ferma() {
  print -r -- "NO: $1"
  # Se la scrittura era già accesa da un passaggio precedente, resta accesa: dirlo, non lasciar
  # credere il contrario.
  if (( ESEGUI )) && [[ -f $DATI/$MARKER ]] && grep -Eq -e "$ACCESO_RE" $DATI/$MARKER 2>/dev/null; then
    print -r -- "nota: la scrittura per Cortex Tauri era GIÀ accesa da un passaggio precedente e resta accesa ($DATI/$MARKER); per spegnerla: --esegui --disabilita"
  fi
  exit ${2:-1}
}

# --- Percorsi (relativi alla cartella da cui lanci lo script, risolti prima di spostarsi) ---
if [[ ! -d $DATI ]]; then
  # Per ripristinare basta che ci sia la cartella che la contiene (i dati possono essere spariti).
  [[ -n $RIPRISTINA && ! -e $DATI && -d ${DATI:A:h} ]] || ferma "la cartella dati non c'è: $DATI"
fi
[[ -L $DATI ]] && print -r -- "nota: $DATI è un link, uso ${DATI:A}"
DATI=${DATI:A}
BACKUP_IN=${BACKUP_IN:A}
[[ -n $RIPRISTINA ]] && RIPRISTINA=${RIPRISTINA:A}
[[ -n $BIN ]] && BIN=${BIN:A}
cd "${SELF:h}/.."
if [[ ${PASSAGGIO_SOLO_TMP:-} == 1 ]]; then
  for p in $DATI $BACKUP_IN ${RIPRISTINA:+$RIPRISTINA}; do
    [[ $p == /tmp/* || $p == /private/tmp/* ]] || ferma "PASSAGGIO_SOLO_TMP: $p non è in /tmp" 2
  done
fi
[[ $BACKUP_IN == $DATI || $BACKUP_IN == $DATI/* ]] && ferma "il backup non può stare dentro la cartella dati" 2
[[ $DATI == $BACKUP_IN/* ]] && ferma "la cartella dati non può stare dentro quella dei backup" 2

if [[ -z $BIN ]]; then
  for b in "src-tauri/target/release/bundle/macos/Cortex Tauri.app/Contents/MacOS/cortex-tauri" \
           src-tauri/target/release/cortex-tauri src-tauri/target/debug/cortex-tauri; do
    [[ -x $b ]] && { BIN=$b; break }
  done
fi
[[ -n $BIN && -x $BIN ]] || ferma "manca il binario di Cortex Tauri per la verifica (npm run tauri build)"

# --- Chi è aperto (solo osservazione) ---
processi() { if [[ -n ${PASSAGGIO_PS_FILE:-} ]]; then cat -- $PASSAGGIO_PS_FILE; else /bin/ps -axo comm= || echo "?ps-fallito?"; fi }
controlla_app() {
  local ps; ps=$(processi)
  [[ $ps == *'?ps-fallito?'* ]] && ferma "non riesco a guardare i processi: per prudenza non continuo"
  # Here-string, non pipe: con pipefail `print | grep -q` può valere 141 (SIGPIPE) e non fermare.
  grep -q 'Cortex\.app/Contents/MacOS/Cortex$' <<< "$ps" && ferma "l'app Cortex (Swift) è aperta: chiudila e riprova"
  grep -q 'Cortex Tauri\.app/Contents/MacOS/cortex-tauri$' <<< "$ps" && ferma "Cortex Tauri è aperto: chiudilo e riprova"
  local lock=$DATI/.instance.lock
  if [[ -f $lock ]]; then
    local pid app
    pid=$(sed -n 's/.*"pid" *: *\([0-9][0-9]*\).*/\1/p' $lock | head -1)
    app=$(sed -n 's/.*"app" *: *"\([a-z]*\)".*/\1/p' $lock | head -1)
    if [[ -n $pid ]] && /bin/ps -p $pid >/dev/null 2>&1; then
      ferma "un'istanza di Cortex (${app:-?}, pid $pid) tiene $lock: chiudila e riprova"
    fi
    print -r -- "nota: $lock è di un'istanza chiusa (pid ${pid:-?}): resta com'è"
  fi
}

# --- Impronte (sha256 di ogni file, link con la loro destinazione) ---
impronta() { # $1 = cartella
  ( cd -- $1 || exit 1
    local -a files; files=(**/*(.DN))
    local i
    for (( i = 1; i <= $#files; i += 400 )); do shasum -a 256 -- ${files[$i,$((i + 399))]} || exit 1; done
    for l in **/*(@DN); do print -r -- "link $l -> $(readlink -- $l)"; done )
}

campo() { print -r -- "$2" | grep -o "\"$1\":[0-9]*" | head -1 | cut -d: -f2 } # il primo: quelli in testa al rapporto
verifica() { # $1 = cartella, $2 = file del rapporto (o vuoto)
  local out code
  out=$("$BIN" --verifica-dati $1 2>&1); code=$?
  [[ -n ${2:-} ]] && print -r -- "$out" > $2
  [[ $out == '{"path"'* ]] || ferma "la verifica non è partita ($code): $out"
  FILES=$(campo files "$out") ERRS=$(campo errors "$out") WARNS=$(campo warnings "$out") LEGACY=$(campo legacy "$out")
  fai "verifica con i decoder di Cortex Tauri: $FILES file letti, $ERRS errori, $WARNS avvisi, $LEGACY in formato vecchio"
  print -r -- "$out" | grep -o '"path":"[^"]*","kind":"[^"]*","state":"\(corrupt\|newer\|unreadable\|legacy\|warning\)","detail":"[^"]*"' \
    | sed 's/"path":"\([^"]*\)","kind":"[^"]*","state":"\([^"]*\)","detail":"\([^"]*\)"/    \2: \1 (\3)/'
  return $code
}

scrivi_marcatore() { # $1 = enabled, $2 = backup, $3 = file verificati
  local m=$DATI/$MARKER tmp=$DATI/.$MARKER.tmp-$$
  local b=${2//\\/\\\\}; b=${b//\"/\\\"}
  printf '{\n  "backup" : "%s",\n  "enabled" : %s,\n  "enabledAt" : "%s",\n  "verifiedFiles" : %s,\n  "version" : 1\n}' \
    "$b" $1 "$(date -u +%Y-%m-%dT%H:%M:%SZ)" ${3:-0} > $tmp && mv -f -- $tmp $m || { rm -f -- $tmp; ferma "marcatore non scritto" }
}

spegni_marcatore() { # riscrive enabled: false e ricontrolla il file; ferma se non ci riesce
  local m=$DATI/$MARKER tmp=$DATI/.$MARKER.tmp-$$
  sed -E "s/$ACCESO_RE/\"enabled\" : false/" $m > $tmp && mv -f -- $tmp $m \
    || { rm -f -- $tmp; ferma "non riesco a riscrivere $m: la scrittura potrebbe essere ancora accesa" }
  grep -Eq -e "$ACCESO_RE" $m && ferma "$m dice ancora \"enabled\" : true: spegnilo a mano"
  grep -Eq -e "$SPENTO_RE" $m || ferma "$m non ha \"enabled\" : false: controllalo a mano (Cortex Tauri non lo accetta se non è valido)"
}

if (( ESEGUI )); then echo "Cortex Tauri, passaggio ai dati veri: ESEGUO"; else echo "Cortex Tauri, passaggio ai dati veri: PROVA (niente viene scritto)"; fi
echo "  dati:    $DATI"
echo "  backup:  $BACKUP_IN"
echo "  binario: $BIN"
controlla_app
fai "app Swift chiusa, nessuna istanza aperta su questi dati"

# ---------- Spegnere ----------
if (( DISABILITA )); then
  [[ -f $DATI/$MARKER ]] || { fai "nessun marcatore: la scrittura è già spenta"; exit 0 }
  if ! (( ESEGUI )); then prova "spegnerei la scrittura in $DATI/$MARKER"; exit 0; fi
  spegni_marcatore
  fai "scrittura spenta: Cortex Tauri riparte in sola lettura sui dati reali"
  exit 0
fi

# ---------- Ripristinare ----------
if [[ -n $RIPRISTINA ]]; then
  BK=$RIPRISTINA
  [[ -d $BK ]] || ferma "il backup non c'è: $BK"
  [[ -f $BK.sha256 ]] || ferma "manca l'impronta del backup ($BK.sha256): non so se è integro"
  [[ $BK == $DATI || $BK == $DATI/* ]] && ferma "il backup è dentro la cartella dati" 2
  if [[ "$(impronta $BK)" != "$(cat -- $BK.sha256)" ]]; then ferma "il backup non coincide con la sua impronta: non lo uso" 4; fi
  fai "backup integro ($(wc -l < $BK.sha256 | tr -d ' ') voci nell'impronta)"
  verifica $BK "" ; [[ $? == 2 ]] && exit 1
  PARTE="$DATI.prima-del-ripristino-$(date +%Y%m%d-%H%M%S)"
  if ! (( ESEGUI )); then
    if [[ -d $DATI ]]; then prova "sposterei i dati di adesso in $PARTE"; else prova "la cartella dati non c'è: niente da mettere da parte"; fi
    prova "copierei $BK in $DATI e ricontrollerei l'impronta"
    [[ -f $BK/$MARKER ]] && prova "il backup ha il marcatore: lo spegnerei dopo la copia"
    exit 0
  fi
  controlla_app  # di nuovo: impronta e verifica possono aver preso minuti
  if [[ -d $DATI ]]; then
    [[ -e $PARTE ]] && ferma "c'è già $PARTE"
    mv -- $DATI $PARTE || ferma "non riesco a spostare i dati di adesso"
    fai "dati di adesso spostati in $PARTE"
  else
    PARTE="(nessuna: la cartella dati non c'era)"
  fi
  # Da qui ogni errore lascia dati a metà: un marcatore acceso copiato dal backup (fatto a scrittura
  # già accesa) va spento prima di uscire, così Cortex Tauri non ci scrive sopra.
  ferma_a_meta() {
    if [[ -f $DATI/$MARKER ]] && grep -Eq -e "$ACCESO_RE" $DATI/$MARKER; then
      local tmp=$DATI/.$MARKER.tmp-$$
      sed -E "s/$ACCESO_RE/\"enabled\" : false/" $DATI/$MARKER > $tmp && mv -f -- $tmp $DATI/$MARKER || rm -f -- $tmp
      grep -Eq -e "$ACCESO_RE" $DATI/$MARKER \
        && print -r -- "ATTENZIONE: $DATI/$MARKER è ancora acceso: spegnilo a mano prima di aprire Cortex Tauri" \
        || print -r -- "marcatore copiato dal backup spento: Cortex Tauri resta in sola lettura"
    fi
    ferma "$1" ${2:-1}
  }
  ditto -- $BK $DATI || ferma_a_meta "copia del backup non riuscita: i dati di prima sono in $PARTE"
  if [[ "$(impronta $DATI)" != "$(cat -- $BK.sha256)" ]]; then ferma_a_meta "dopo la copia i dati non coincidono col backup: quelli di prima sono in $PARTE" 4; fi
  fai "ripristinato da $BK (impronta identica)"
  # Un backup fatto a scrittura già accesa contiene il marcatore acceso: si spegne sempre.
  if [[ -f $DATI/$MARKER ]]; then
    spegni_marcatore
    fai "il backup aveva il marcatore: spento ($DATI/$MARKER). Cortex Tauri riparte in sola lettura"
  else
    fai "nessun marcatore: Cortex Tauri riparte in sola lettura"
  fi
  exit 0
fi

# ---------- Backup, verifica, (abilita) ----------
STAMP=$(date +%Y%m%d-%H%M%S)
BK=$BACKUP_IN/Cortex-$STAMP
if ! (( ESEGUI )); then
  prova "copierei $DATI in $BK (ditto), con l'impronta in $BK.sha256"
  verifica $DATI ""; code=$?
  [[ $code == 2 ]] && exit 1
  if (( ABILITA )); then
    if (( code != 0 && ! ACCETTA )); then prova "NON accenderei la scrittura: la verifica ha trovato errori (--accetta-avvisi per accenderla lo stesso)"; exit 3; fi
    prova "accenderei la scrittura scrivendo $DATI/$MARKER"
  fi
  exit 0
fi

[[ -e $BK ]] && ferma "c'è già $BK"
mkdir -p -- $BACKUP_IN || ferma "non riesco a creare $BACKUP_IN"
PRIMA=$(impronta $DATI) || ferma "non riesco a leggere tutti i file di $DATI"
ditto -- $DATI $BK || ferma "copia non riuscita"
DOPO=$(impronta $BK)
ORA=$(impronta $DATI)
[[ $PRIMA == $DOPO ]] || ferma "il backup non coincide con i dati: $BK (da controllare a mano)" 4
[[ $PRIMA == $ORA ]] || ferma "i dati sono cambiati durante la copia: qualcuno li sta usando? Backup in $BK, da rifare" 4
print -r -- "$DOPO" > $BK.sha256
fai "backup in $BK: $(print -r -- "$DOPO" | wc -l | tr -d ' ') voci, impronta identica ai dati ($BK.sha256)"
verifica $BK $BK.verifica.json; code=$?
[[ $code == 2 ]] && exit 1
fai "rapporto completo in $BK.verifica.json"
(( ABILITA )) || exit 0
if (( code != 0 && ! ACCETTA )); then
  ferma "la verifica ha trovato errori: con questo backup la scrittura non si accende (guarda il rapporto; --accetta-avvisi per accenderla lo stesso)" 3
fi
controlla_app
scrivi_marcatore true $BK ${FILES:-0}
fai "scrittura ACCESA: $DATI/$MARKER. Cortex Tauri scriverà sui dati reali dal prossimo avvio (mai con l'app Swift aperta)."
fai "per tornare indietro: --esegui --disabilita (spegne) oppure --esegui --ripristina $BK (rimette i dati di adesso)"
exit 0
