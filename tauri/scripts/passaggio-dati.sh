#!/bin/zsh
# Switch to the real data (T8). By default it is a DRY RUN: it looks, checks read-only and says what
# it would do, without writing anything. Only with --esegui does it really do things.
#
#   scripts/passaggio-dati.sh                         dry run: checks + verification (read only)
#   scripts/passaggio-dati.sh --esegui                full, dated backup + verification of the backup
#   scripts/passaggio-dati.sh --esegui --abilita      as above, then turns on writing for Cortex Tauri
#   scripts/passaggio-dati.sh --esegui --disabilita   turns off writing (the marker stays, off)
#   scripts/passaggio-dati.sh --esegui --ripristina <backup>
#                                                     puts the backup back in place of the data (the
#                                                     current data is set aside, never deleted)
# Options: --dati <folder>         (default: ~/Library/Application Support/Cortex)
#          --backup-in <folder>    (default: ~/Library/Application Support/Cortex-backup-tauri)
#          --bin <cortex-tauri>    (default: the Release binary, then the debug one)
#          --accetta-avvisi        turns on writing even if the verification finds unreadable or
#                                  newer files (the app sets them aside or leaves them alone)
# Never with the Swift app open nor with Cortex Tauri open on the same folder: it only looks
# (ps), it touches no process.
# Exit: 0 done (or successful dry run), 1 conditions not met, 2 wrong usage, 3 the verification
# found errors and writing is not turned on, 4 the backup does not match the data.
# For tests: PASSAGGIO_SOLO_TMP=1 refuses any folder outside /tmp; PASSAGGIO_PS_FILE=<file>
# uses that text instead of the output of `ps -axo comm=`.
set -u
setopt pipefail extendedglob
export LC_ALL=C  # the fingerprint (file order) must not depend on the terminal's language
SELF=${0:A}

MARKER=tauri-scrittura.json
ON_RE='"enabled"[[:space:]]*:[[:space:]]*true'
OFF_RE='"enabled"[[:space:]]*:[[:space:]]*false'
DATA="$HOME/Library/Application Support/Cortex"
BACKUP_IN="$HOME/Library/Application Support/Cortex-backup-tauri"
BIN=""
EXECUTE=0 ENABLE=0 DISABLE=0 ACCEPT=0 RESTORE=""

usage() { sed -n '2,25p' $SELF | sed 's/^# \{0,1\}//'; exit 2 }
while (( $# )); do
  case $1 in
    --dati) DATA=${2:?}; shift ;;
    --backup-in) BACKUP_IN=${2:?}; shift ;;
    --bin) BIN=${2:?}; shift ;;
    --esegui) EXECUTE=1 ;;
    --abilita) ENABLE=1 ;;
    --disabilita) DISABLE=1 ;;
    --ripristina) RESTORE=${2:?}; shift ;;
    --accetta-avvisi) ACCEPT=1 ;;
    -h|--help) usage ;;
    *) echo "unknown option: $1"; usage ;;
  esac
  shift
done
(( ENABLE + DISABLE + (${#RESTORE} > 0) > 1 )) && { echo "only one of --abilita, --disabilita, --ripristina"; exit 2 }

would() { (( EXECUTE )) || print -r -- "  [dry run] $*" }
tell() { print -r -- "  $*" }
abort() {
  print -r -- "NO: $1"
  # If writing was already on from an earlier switch, it stays on: say so, do not let anyone
  # believe otherwise.
  if (( EXECUTE )) && [[ -f $DATA/$MARKER ]] && grep -Eq -e "$ON_RE" $DATA/$MARKER 2>/dev/null; then
    print -r -- "note: writing for Cortex Tauri was ALREADY on from an earlier switch and stays on ($DATA/$MARKER); to turn it off: --esegui --disabilita"
  fi
  exit ${2:-1}
}

# --- Paths (relative to the folder you launch the script from, resolved before moving) ---
if [[ ! -d $DATA ]]; then
  # To restore, the folder containing it is enough (the data may be gone).
  [[ -n $RESTORE && ! -e $DATA && -d ${DATA:A:h} ]] || abort "the data folder is not there: $DATA"
fi
[[ -L $DATA ]] && print -r -- "note: $DATA is a link, using ${DATA:A}"
DATA=${DATA:A}
BACKUP_IN=${BACKUP_IN:A}
[[ -n $RESTORE ]] && RESTORE=${RESTORE:A}
[[ -n $BIN ]] && BIN=${BIN:A}
cd "${SELF:h}/.."
if [[ ${PASSAGGIO_SOLO_TMP:-} == 1 ]]; then
  for p in $DATA $BACKUP_IN ${RESTORE:+$RESTORE}; do
    [[ $p == /tmp/* || $p == /private/tmp/* ]] || abort "PASSAGGIO_SOLO_TMP: $p is not in /tmp" 2
  done
fi
[[ $BACKUP_IN == $DATA || $BACKUP_IN == $DATA/* ]] && abort "the backup cannot be inside the data folder" 2
[[ $DATA == $BACKUP_IN/* ]] && abort "the data folder cannot be inside the backups folder" 2

if [[ -z $BIN ]]; then
  for b in "src-tauri/target/release/bundle/macos/Cortex Tauri.app/Contents/MacOS/cortex-tauri" \
           src-tauri/target/release/cortex-tauri src-tauri/target/debug/cortex-tauri; do
    [[ -x $b ]] && { BIN=$b; break }
  done
fi
[[ -n $BIN && -x $BIN ]] || abort "the Cortex Tauri binary for the verification is missing (npm run tauri build)"

# --- Who is open (observation only) ---
processes() { if [[ -n ${PASSAGGIO_PS_FILE:-} ]]; then cat -- $PASSAGGIO_PS_FILE; else /bin/ps -axo comm= || echo "?ps-failed?"; fi }
check_apps() {
  local ps; ps=$(processes)
  [[ $ps == *'?ps-failed?'* ]] && abort "cannot look at the processes: to be safe, not going on"
  # Here-string, not a pipe: with pipefail `print | grep -q` may give 141 (SIGPIPE) and not stop.
  grep -q 'Cortex\.app/Contents/MacOS/Cortex$' <<< "$ps" && abort "the Cortex app (Swift) is open: close it and try again"
  grep -q 'Cortex Tauri\.app/Contents/MacOS/cortex-tauri$' <<< "$ps" && abort "Cortex Tauri is open: close it and try again"
  local lock=$DATA/.instance.lock
  if [[ -f $lock ]]; then
    local pid app
    pid=$(sed -n 's/.*"pid" *: *\([0-9][0-9]*\).*/\1/p' $lock | head -1)
    app=$(sed -n 's/.*"app" *: *"\([a-z]*\)".*/\1/p' $lock | head -1)
    if [[ -n $pid ]] && /bin/ps -p $pid >/dev/null 2>&1; then
      abort "a Cortex instance (${app:-?}, pid $pid) holds $lock: close it and try again"
    fi
    print -r -- "note: $lock belongs to a closed instance (pid ${pid:-?}): left as it is"
  fi
}

# --- Fingerprints (sha256 of every file, links with their target) ---
fingerprint() { # $1 = folder
  ( cd -- $1 || exit 1
    local -a files; files=(**/*(.DN))
    local i
    for (( i = 1; i <= $#files; i += 400 )); do shasum -a 256 -- ${files[$i,$((i + 399))]} || exit 1; done
    for l in **/*(@DN); do print -r -- "link $l -> $(readlink -- $l)"; done )
}

field() { print -r -- "$2" | grep -o "\"$1\":[0-9]*" | head -1 | cut -d: -f2 } # the first: those at the top of the report
verify() { # $1 = folder, $2 = report file (or empty)
  local out code
  out=$("$BIN" --verifica-dati $1 2>&1); code=$?
  [[ -n ${2:-} ]] && print -r -- "$out" > $2
  [[ $out == '{"path"'* ]] || abort "the verification did not start ($code): $out"
  FILES=$(field files "$out") ERRS=$(field errors "$out") WARNS=$(field warnings "$out") LEGACY=$(field legacy "$out")
  tell "verification with Cortex Tauri's decoders: $FILES files read, $ERRS errors, $WARNS warnings, $LEGACY in old format"
  print -r -- "$out" | grep -o '"path":"[^"]*","kind":"[^"]*","state":"\(corrupt\|newer\|unreadable\|legacy\|warning\)","detail":"[^"]*"' \
    | sed 's/"path":"\([^"]*\)","kind":"[^"]*","state":"\([^"]*\)","detail":"\([^"]*\)"/    \2: \1 (\3)/'
  return $code
}

write_marker() { # $1 = enabled, $2 = backup, $3 = verified files
  local m=$DATA/$MARKER tmp=$DATA/.$MARKER.tmp-$$
  local b=${2//\\/\\\\}; b=${b//\"/\\\"}
  printf '{\n  "backup" : "%s",\n  "enabled" : %s,\n  "enabledAt" : "%s",\n  "verifiedFiles" : %s,\n  "version" : 1\n}' \
    "$b" $1 "$(date -u +%Y-%m-%dT%H:%M:%SZ)" ${3:-0} > $tmp && mv -f -- $tmp $m || { rm -f -- $tmp; abort "marker not written" }
}

turn_off_marker() { # rewrites enabled: false and checks the file again; aborts if it cannot
  local m=$DATA/$MARKER tmp=$DATA/.$MARKER.tmp-$$
  sed -E "s/$ON_RE/\"enabled\" : false/" $m > $tmp && mv -f -- $tmp $m \
    || { rm -f -- $tmp; abort "cannot rewrite $m: writing may still be on" }
  grep -Eq -e "$ON_RE" $m && abort "$m still says \"enabled\" : true: turn it off by hand"
  grep -Eq -e "$OFF_RE" $m || abort "$m does not have \"enabled\" : false: check it by hand (Cortex Tauri does not accept it if it is not valid)"
}

if (( EXECUTE )); then echo "Cortex Tauri, switch to the real data: EXECUTING"; else echo "Cortex Tauri, switch to the real data: DRY RUN (nothing is written)"; fi
echo "  data:    $DATA"
echo "  backup:  $BACKUP_IN"
echo "  binary:  $BIN"
check_apps
tell "Swift app closed, no instance open on this data"

# ---------- Turning off ----------
if (( DISABLE )); then
  [[ -f $DATA/$MARKER ]] || { tell "no marker: writing is already off"; exit 0 }
  if ! (( EXECUTE )); then would "would turn off writing in $DATA/$MARKER"; exit 0; fi
  turn_off_marker
  tell "writing off: Cortex Tauri starts read-only on the real data"
  exit 0
fi

# ---------- Restoring ----------
if [[ -n $RESTORE ]]; then
  BK=$RESTORE
  [[ -d $BK ]] || abort "the backup is not there: $BK"
  [[ -f $BK.sha256 ]] || abort "the backup's fingerprint is missing ($BK.sha256): cannot tell whether it is intact"
  [[ $BK == $DATA || $BK == $DATA/* ]] && abort "the backup is inside the data folder" 2
  if [[ "$(fingerprint $BK)" != "$(cat -- $BK.sha256)" ]]; then abort "the backup does not match its fingerprint: not using it" 4; fi
  tell "backup intact ($(wc -l < $BK.sha256 | tr -d ' ') entries in the fingerprint)"
  verify $BK "" ; [[ $? == 2 ]] && exit 1
  ASIDE="$DATA.prima-del-ripristino-$(date +%Y%m%d-%H%M%S)"
  if ! (( EXECUTE )); then
    if [[ -d $DATA ]]; then would "would move the current data to $ASIDE"; else would "the data folder is not there: nothing to set aside"; fi
    would "would copy $BK to $DATA and check the fingerprint again"
    [[ -f $BK/$MARKER ]] && would "the backup has the marker: would turn it off after the copy"
    exit 0
  fi
  check_apps  # again: fingerprint and verification may have taken minutes
  if [[ -d $DATA ]]; then
    [[ -e $ASIDE ]] && abort "$ASIDE already exists"
    mv -- $DATA $ASIDE || abort "cannot move the current data"
    tell "current data moved to $ASIDE"
  else
    ASIDE="(none: the data folder was not there)"
  fi
  # From here any error leaves half-done data: a marker that is on, copied from the backup (made
  # with writing already on), is turned off before exiting, so Cortex Tauri does not write over it.
  abort_half_done() {
    if [[ -f $DATA/$MARKER ]] && grep -Eq -e "$ON_RE" $DATA/$MARKER; then
      local tmp=$DATA/.$MARKER.tmp-$$
      sed -E "s/$ON_RE/\"enabled\" : false/" $DATA/$MARKER > $tmp && mv -f -- $tmp $DATA/$MARKER || rm -f -- $tmp
      grep -Eq -e "$ON_RE" $DATA/$MARKER \
        && print -r -- "WARNING: $DATA/$MARKER is still on: turn it off by hand before opening Cortex Tauri" \
        || print -r -- "marker copied from the backup turned off: Cortex Tauri stays read-only"
    fi
    abort "$1" ${2:-1}
  }
  ditto -- $BK $DATA || abort_half_done "copy of the backup failed: the previous data is in $ASIDE"
  if [[ "$(fingerprint $DATA)" != "$(cat -- $BK.sha256)" ]]; then abort_half_done "after the copy the data does not match the backup: the previous data is in $ASIDE" 4; fi
  tell "restored from $BK (identical fingerprint)"
  # A backup made with writing already on contains the marker turned on: it is always turned off.
  if [[ -f $DATA/$MARKER ]]; then
    turn_off_marker
    tell "the backup had the marker: turned off ($DATA/$MARKER). Cortex Tauri starts read-only"
  else
    tell "no marker: Cortex Tauri starts read-only"
  fi
  exit 0
fi

# ---------- Backup, verification, (enable) ----------
STAMP=$(date +%Y%m%d-%H%M%S)
BK=$BACKUP_IN/Cortex-$STAMP
if ! (( EXECUTE )); then
  would "would copy $DATA to $BK (ditto), with the fingerprint in $BK.sha256"
  verify $DATA ""; code=$?
  [[ $code == 2 ]] && exit 1
  if (( ENABLE )); then
    if (( code != 0 && ! ACCEPT )); then would "would NOT turn on writing: the verification found errors (--accetta-avvisi to turn it on anyway)"; exit 3; fi
    would "would turn on writing by writing $DATA/$MARKER"
  fi
  exit 0
fi

[[ -e $BK ]] && abort "$BK already exists"
mkdir -p -- $BACKUP_IN || abort "cannot create $BACKUP_IN"
BEFORE=$(fingerprint $DATA) || abort "cannot read all the files of $DATA"
ditto -- $DATA $BK || abort "copy failed"
AFTER=$(fingerprint $BK)
NOW=$(fingerprint $DATA)
[[ $BEFORE == $AFTER ]] || abort "the backup does not match the data: $BK (to be checked by hand)" 4
[[ $BEFORE == $NOW ]] || abort "the data changed during the copy: is someone using it? Backup in $BK, to be redone" 4
print -r -- "$AFTER" > $BK.sha256
tell "backup in $BK: $(print -r -- "$AFTER" | wc -l | tr -d ' ') entries, fingerprint identical to the data ($BK.sha256)"
verify $BK $BK.verifica.json; code=$?
[[ $code == 2 ]] && exit 1
tell "full report in $BK.verifica.json"
(( ENABLE )) || exit 0
if (( code != 0 && ! ACCEPT )); then
  abort "the verification found errors: with this backup writing is not turned on (look at the report; --accetta-avvisi to turn it on anyway)" 3
fi
check_apps
write_marker true $BK ${FILES:-0}
tell "writing ON: $DATA/$MARKER. Cortex Tauri will write on the real data from the next start (never with the Swift app open)."
tell "to go back: --esegui --disabilita (turns it off) or --esegui --ripristina $BK (puts back the data as it is now)"
exit 0
