# Cortex Tauri

L'app Cortex rifatta in Tauri 2 (React nel WebView, Rust per file e processi). Spec: `../docs/impl/`
(regole comuni in `00-regole-comuni.md`, un file per round). Piano: `../docs/piano-tauri.md`.

**Stato: round T4**: scheda **File** di un progetto: albero (fuori dal thread della UI, cartelle
vuote comprese, cartella «Note» con tutti i `.md`), filtro per nome/titolo/tag, tastiera, briciole,
recenti, **⌘P** fuzzy (in Rust). Note in **CodeMirror 6** con **Live** (marcatori nascosti fuori dalla
riga del cursore, titoli stilizzati, decorazioni solo sul viewport), **Sorgente** e **Lettura**;
autosalvataggio (~1 s) con controllo di conflitto sull'impronta, banner «il file è cambiato su disco»
(Ricarica / Mantieni la mia / Salva come copia), file sparito che resta nell'editor, rinomina che segue
la nota (anche un `mv` fatto fuori), codifica/BOM/a capo conservati; codice in sola lettura con
evidenziazione leggera; binari e file troppo grandi senza anteprima; **nuova nota da template** per
tema. **@file** nel compositore (stessa ricerca di ⌘P, il file entra come percorso tra backtick) e
**file affiancato** alla chat (riquadro diviso ridimensionabile, chiudibile; i percorsi tra backtick
nei messaggi lo aprono). Regole **Bash e MCP dei permessi più strette** di Swift (sotto, «Permessi»).

T3: **Attenzioni** (`attentions.json`, una per sorgente, risolvibili) create dalle
sorgenti vere: terminale (campanella, 8 s di silenzio), chat non a schermo (errore, permesso
rifiutato), Sessione (pronta, fallita). Registro **«In esecuzione ora»** (turni di chat, agenti nei
terminali, Sessioni; tipi pronti per bot e pipeline) con chi l'ha avviata, da quanto e Ferma. Pagina
Attenzioni (in esecuzione in testa, per progetto o per bot, righe di riepilogo che si aprono, azioni sul
posto, «Non disturbano» in fondo), badge nella barra 1 (solo ciò che disturba) e «In corso» col numero.
Impostazioni a sezioni (Aspetto, Chat, Terminale, Agenti, Dati) e **temi personalizzati** importati e
applicati, validati come `DesignTokens.validate`.

T2: **terminale** come scheda accanto alla chat (Chat · Terminale), con shell di login
o agenti (Claude, Codex, Qwen, Gemini, Grok, personalizzato), più terminali per progetto, xterm 6 con
WebGL e ripiego automatico al DOM, ⇧Invio = ESC+CR, Riapri (Claude con `--resume`), ricerca,
copia/incolla. Poi le **Sessioni**: worktree su `cortex/<slug>`, agente al lavoro nel worktree, log dal
vivo, diff a blocchi per file, Approva (`merge --no-ff`) e Scarta con conferma. Barra 2 › Agenti con
In esecuzione, Sessioni e Terminali. File `terminals/`, `terminal-settings.json`, `agents.json`,
`sessions.json` e `logs/` nel formato Swift, verificato nei due sensi con un generatore Swift.
T1: progetti e chat di progetto con Claude Code. T0: scaffold, cartella dati protetta, lock di istanza,
guscio a due barre, temi. Bot e pipeline arrivano da T5 in poi: la UI lo dice negli stati
vuoti.

## Comandi

```sh
npm ci
npm run build                                # tsc + vite → dist/
npm test                                     # vitest
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cd ..
npm run tauri build -- --debug --no-bundle   # → src-tauri/target/debug/cortex-tauri
scripts/smoke-t0.sh                          # smoke isolato e protetto (solo /tmp)
scripts/smoke-t1.sh                          # la chat dal vivo con il Claude finto (solo /tmp)
scripts/smoke-t2.sh                          # terminale /bin/sh e Sessione con agente finto (solo /tmp)
CORTEX_DATA_DIR=/tmp/cortex-tauri-t3 scripts/smoke-t3.sh   # campanella → Attenzione su disco → risolta
scripts/smoke-t4.sh                          # scheda File: 2.000 note, primo fotogramma, tasti, osservatore (solo /tmp)
```

`npm test` esegue i bench (streaming T1, CodeMirror T4) a parte, dopo gli altri test e uno alla volta:
misurano tempi al millisecondo e, in parallelo con i test di xterm, i picchi superavano le soglie.

Per provarla a mano, **sempre** con dati isolati:

```sh
CORTEX_DATA_DIR=/tmp/cortex-prova src-tauri/target/debug/cortex-tauri
```

### Provare la chat a mano

Con il **Claude finto** (nessuna rete, nessun account): cartella dati e progetto in `/tmp`.

```sh
mkdir -p /tmp/cortex-prova/progetti/alfa && echo '# alfa' > /tmp/cortex-prova/progetti/alfa/README.md
CORTEX_DATA_DIR=/tmp/cortex-prova \
CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude \
FAKE_CLAUDE_SCENARIO=tools \
  src-tauri/target/debug/cortex-tauri
```

Poi **+** in barra 1 → scegli `/tmp/cortex-prova/progetti/alfa` → **+ Nuova chat** → scrivi. Lo
scenario si cambia per un messaggio scrivendo `[scenario:nome]` nel testo: `ok`, `tools`, `denial`
(rifiuto di `Bash(echo ciao)`: prova Consenti), `session_missing` (al secondo turno: prova «Riparti
con un riassunto»), `silence` (aspetta 120 s il «bloccato?»), `crash`, `malformed`, `login_expired`,
`network`, `slow` (20 KB in streaming), `ignore_term` (Stop deve arrivare al SIGKILL).

Con il **Claude vero** basta togliere `CORTEX_CLAUDE_BIN` e `FAKE_CLAUDE_SCENARIO`: l'app cerca
`claude` nel PATH della shell di login. I dati di Cortex restano in `/tmp/cortex-prova`; Claude Code
lavora nella cartella del progetto scelto (in Lettura non scrive) e usa il suo account e la sua
`~/.claude` come da terminale.

### Provare terminale e Sessioni a mano (criterio 6)

Il criterio 6 (WebGL o DOM, nessun ghosting evidente con l'output di un agente) va verificato a mano:
non l'ho fatto io. Tutto in `/tmp`, con un HOME finto e un agente finto, mai il `claude` vero:

```sh
P=/tmp/cortex-prova-t2; rm -rf $P; mkdir -p $P/home $P/bin $P/progetti/alfa
cd $P/progetti/alfa && git init -q -b main && git config user.name Prova \
  && git config user.email prova@example.invalid && git config commit.gpgsign false \
  && echo '# alfa' > README.md && git add -A && git commit -qm iniziale && cd -
cat > $P/bin/agente-finto <<'SH'
#!/bin/sh
# Agente finto: tanto output colorato (per il ghosting), poi un file e un commit nel worktree.
[ "$1" = "--version" ] && { echo "agente-finto 1.0"; exit 0; }
i=1; while [ $i -le 400 ]; do printf '\033[3%dmriga %d di output dell agente finto\033[0m\n' $((i % 7 + 1)) $i; i=$((i+1)); sleep 0.01; done
printf 'ciao\n' > pagina.md && git add -A && git commit -qm "Pagina" && echo fatto
SH
chmod +x $P/bin/agente-finto
cat > $P/agents.json <<JSON
{ "providers" : [ { "arguments" : [ "{prompt}" ], "environment" : {}, "executable" : "$P/bin/agente-finto", "kind" : "custom", "name" : "Agente finto" } ], "version" : 1 }
JSON
echo '{ "shellPath" : "/bin/sh" }' > $P/terminal-settings.json
env HOME=$P/home SHELL=/bin/sh GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
  CORTEX_DATA_DIR=$P CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude \
  src-tauri/target/debug/cortex-tauri
```

Poi: **+** in barra 1 → `/tmp/cortex-prova-t2/progetti/alfa` → scheda **Terminale** → *Nuovo
terminale › Shell* (o *Agente finto*). Nella barra del terminale l'etichetta **WebGL** o **DOM** dice
il renderer (passandoci sopra, il motivo del ripiego). Prove: `for i in $(seq 2000); do echo "riga
$i"; done`, ridimensionare la finestra, ⇧Invio, ⌘F, chiudere con il programma vivo (conferma),
Impostazioni › Terminale › WebGL spento (vale per i terminali nuovi). Sessioni: barra 2 › Agenti ›
**Nuova sessione** → un task qualsiasi → l'agente finto scrive 400 righe a colori nel log e committa
`pagina.md` → diff → **Approva e unisci** (o **Scarta**). Con `CORTEX_AGENTS_PATH=/usr/bin:/bin` gli
agenti veri non si trovano: compare solo l'agente finto, e «Claude» nel terminale è il finto.

### Provare Attenzioni, «In corso» e Impostazioni a mano (T3)

Con la stessa cartella di `smoke-t3.sh` (dopo averlo eseguito c'è già il `gemini` finto che suona la
campanella):

```sh
HOME=/tmp/cortex-tauri-t3-home CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_DATA_DIR=/tmp/cortex-tauri-t3 src-tauri/target/debug/cortex-tauri
```

Progetto alfa › Terminale › `+` › Gemini: il finto suona e tace. Torna alla chat (il terminale non è più
a schermo) e aspetta 8 s, o passa a un'altra app: compare l'Attenzione «Gemini» ti aspetta, badge nella
barra 1; «In corso» mostra il terminale con Ferma. Apri → torni al terminale e l'Attenzione si risolve.
Un tema: Impostazioni › Aspetto › Importa tema… con un JSON in `/tmp` (es. una copia del campione in
`ipc-samples/boot-info.json`, la chiave `tokens` di «Notte blu»); un JSON senza `id` dà «Manca la
chiave «id».».

### Provare file e note a mano (T4)

Con la stessa cartella di `smoke-t4.sh` (dopo averlo eseguito: progetto `note` con 2.000 note, una da
200 KB e una da 2 MB):

```sh
HOME=/tmp/cortex-tauri-t4-home CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude \
  CORTEX_DATA_DIR=/tmp/cortex-tauri-t4 src-tauri/target/debug/cortex-tauri
```

Progetto «note» → scheda **File** (in alto) o barra 2 › File. Prove: filtro («0042», un titolo, il tag
`c3`), ↑↓ → ← Invio nell'albero, ⌘P e ⌘Invio (accanto alla chat), `big/2m.md` (apertura e scrittura),
Live/Sorgente/Lettura, **Nuova nota** (il template del tema per primo; cambia tema al progetto nella
barra 2 per vedere gli altri in testa). Conflitto: scrivi in una nota e, entro un secondo, da un
terminale `echo altro >> /tmp/cortex-tauri-t4/progetti/note/watch.md` → banner. Osservatore: con la
nota aperta e salvata, modificala da fuori → si aggiorna; `mv` della nota aperta → la segue. In chat:
`@wat` → Invio → `` `watch.md` `` nel messaggio; un percorso tra backtick in una risposta (es. scenario
`ok` del finto) si apre accanto; il separatore si trascina o si sposta con ← →.

## Dati

- Cartella: `CORTEX_DATA_DIR` (con `~` espanso, percorso normalizzato; se manca si crea), altrimenti
  `$HOME/Library/Application Support/Cortex` (letto da `$HOME`, mai `appDataDir()`). Una
  `CORTEX_DATA_DIR` che punta alla cartella reale o dentro di essa (anche via symlink, e anche quella
  della home di sistema quando `$HOME` è finto) **non** conta come isolata: resta protetta.
- **La cartella reale è protetta fino a T8**: senza `CORTEX_DATA_DIR` l'app è in sola lettura (banner),
  non crea né modifica alcun file. Si scrive solo con `CORTEX_DATA_DIR` o con
  `CORTEX_WRITE_REAL_DATA=1`, e mai se l'app Swift è aperta (`ps`, sola osservazione) o se un'altra
  istanza viva tiene `.instance.lock`. Con `CORTEX_WRITE_REAL_DATA=1` la cartella reale **non** si crea
  se manca (la crea l'app Swift): in quel caso sola lettura con motivo `notWritable`.
- `.instance.lock`: `{ "app": "tauri", "pid", "startedAt" }`, solo se scrivibile. L'istanza Tauri
  tiene un `flock` esclusivo sul file per tutta la vita: un'altra istanza Tauri viva → sola lettura
  (`otherInstance`), anche se partono insieme; un lock Tauri senza flock è di un'istanza morta e si
  sostituisce (anche se il suo pid è stato riusato). Per un lock di chi non usa `flock` (`app` diverso
  da `tauri`, cioè Swift quando lo scriverà) conta il pid (`kill(pid, 0)`): vivo → sola lettura, morto
  → si sostituisce. Si toglie all'uscita (`RunEvent::Exit`, quindi anche chiudendo la finestra), solo se
  è ancora nostro.
- `projects.json`: formato Swift (`{ projects: [{ dateAdded, id, name, rootPath, themeID? }], version }`).
  UUID e date ISO 8601 (senza frazioni di secondo) validati come farebbe `JSONDecoder`. File illeggibile
  → avviso (che resta per la sessione); spostato in `projects.corrupt-<unix>.json` (`-1`, `-2`… se il
  nome c'è già) **solo se** scrivibile, altrimenti lasciato dov'è.
- `tauri-settings.json` (solo Tauri): `{ version: 1, themeId, variant, sidebar2Collapsed, lastLocation }`,
  con `lastLocation = { kind: "project", id }` o `null`. In sola lettura le modifiche restano in memoria
  e il banner lo dice una volta.
- Scritture: JSON come `JSONEncoder` Swift, file temporaneo + `rename` (`src-tauri/src/json_io.rs`).
  **Verificato in T1 contro un `JSONEncoder` vero** (Swift 6.4, i modelli Swift dell'app compilati in
  `/tmp` con un generatore, copia in `src-tauri/tests/fixtures/swift/genera.swift`): chiavi ordinate
  per byte, `" : "`, rientro di 2 spazi, **nessun a capo finale**, array e oggetti vuoti come
  `[\n\n  ]` / `{\n\n  }`, caratteri di controllo come Swift. `projects.json` scrive `/` come `\/`
  (`ProjectStore` non usa `.withoutEscapingSlashes`); chat, indice e `chat-permissions.json` no. Le
  uscite Swift sono fixture (`tests/fixtures/swift/`) e `tests/chat_format.rs` confronta byte per byte.
- **Ogni scrittura passa da `gate.rs`** (`WriteGate::check`): in sola lettura non si scrive; sulla
  cartella reale (solo con `CORTEX_WRITE_REAL_DATA=1`) l'app Swift si ricontrolla **prima di ogni
  scrittura** e, se è aperta, la scrittura non avviene, la cartella passa in sola lettura per il resto
  della sessione e l'evento `readonly-changed` accende il banner. Sulla cartella isolata l'app Swift
  lavora altrove e non conta (come in T0).
- Chat (formato Swift, `ConversationArchive`): `conversations/<projectID>/<chatID>.json`
  (`{ conversation, version }`, date al secondo), `conversations/<projectID>/index.json` (date al
  millisecondo, come `indexEncoder`), migrazione una volta dal file unico `conversations/<projectID>.json`
  con backup `<projectID>.pre-v11-<stamp>.bak.json`; file corrotto o di versione più recente → messo
  da parte (solo se scrivibile) e le altre chat restano; indice mancante o rotto → ricostruito.
  Testo in streaming salvato al massimo ogni 2 s; all'apertura un messaggio `streaming` diventa
  `interrupted` con l'avviso «Cortex si è chiuso…».
- `chat-permissions.json`: regole predefinite per progetto (valgono per le chat **nuove**).
- `sessions.json` (T2, formato Swift `WorktreeSession`, `/` scritto `\/` come `SessionStore`):
  scritto dalle Sessioni; v1 senza turni si legge (turno sintetizzato dal prompt); una Sessione
  `running` con agente al riavvio diventa `interrupted`. File illeggibile → `sessions.corrupt-<unix>.json`;
  di versione più recente → non caricato, **mai sovrascritto** (le Sessioni restano in sola lettura e
  non se ne avviano). Log dell'agente in `logs/<sessionID>.log`.
- `terminals/<projectID>.json` (formato `TerminalStore`, senza scrollback, ordinati per
  `createdAt, id`), `terminal-settings.json`, `agents.json` (con la migrazione dal formato vecchio e
  il backup dei file rotti, come Swift): scritti senza `\/` (`.withoutEscapingSlashes`).
- **Verifica nei due sensi** (criterio 3): `src-tauri/tests/fixtures/swift/genera-t2.swift` (i
  modelli Swift dell'app compilati in `/tmp`, istruzioni in testa al file) ha scritto le fixture di
  `tests/fixtures/swift/t2/`; `tests/t2_format.rs` le decodifica e le riscrive byte per byte. Il test
  `file_per_la_verifica_inversa_con_swift` scrive i file di Tauri in `$CORTEX_T2_SWIFT_CHECK` (in
  `/tmp`), e il generatore Swift li rilegge tutti con i suoi decoder.
- `attentions.json` (T3): `{ items: [Attention], version: 1 }`, JSON come Swift, scritto da
  `attentions.rs`. Una sola Attenzione per sorgente (`source = { type, id }`): se si ripresenta si
  aggiorna, se era risolta si riapre. Le risolte restano 7 giorni, le `info` 24 ore. File di versione più
  recente → non caricato e **mai sovrascritto** (avviso); file rotto → `attentions.corrupt-<unix>.json`
  solo se scrivibile. In sola lettura restano in memoria. «In esecuzione ora» non ha file: è in memoria
  (`running.rs`), si svuota a ogni avvio.
- Impostazioni della chat: in `agents.json` sotto la chiave `chat`, come `ChatSettings` Swift
  (`defaultMode`, `inactivityTimeout` 30…3600): Tauri modifica solo quelle due chiavi, lascia il resto.
  L'archiviazione automatica (giorni, 0 = mai, predefinito 4) non esiste in Swift: è
  `chatAutoArchiveDays` in `tauri-settings.json`.
- Temi importati: `Themes/<id>.json`, copia byte per byte del file scelto, solo dopo la validazione.
- **File dei progetti (T4).** Cortex scrive solo le note (`.md`) aperte e modificate, le note nuove e
  le rinomine, sempre attraverso `WriteGate` (in sola lettura nessun file del progetto si tocca). Come
  `NoteFileService` Swift: scrittura atomica (`.cortex-tmp-<uuid>` nella stessa cartella, permessi
  dell'originale, `rename`), codifica (UTF-8, Windows-1252, Latin-1), BOM e a capo (LF, CRLF, CR,
  misti) dell'originale; un testo non rappresentabile nella codifica originale passa a UTF-8. Prima di
  scrivere si confronta l'impronta SHA-256 del disco con quella dell'ultima lettura: diversa →
  conflitto, nessuna scrittura; uguale al testo → nessuna scrittura (né mtime toccato). Un file
  sparito non si ricrea da solo. Nessun percorso fuori dalla cartella del progetto (`..`, assoluti,
  symlink che escono). Limiti della scansione come Swift: 5.000 note, metadati dai primi 16 KB, niente
  metadati oltre 2 MB; oltre 2 MB di testo l'anteprima è «troppo grande» (`tooLarge`).
- `tauri-settings.json` ha due chiavi in più: `terminalRenderer` (`webgl` | `dom`, l'interruttore di
  Impostazioni › Terminale) e `claudeRenderer` (`auto` | `classic` | `fullscreen`, spec bot §12).

## IPC

T0: `boot_info`, `list_projects`, `set_settings`, `smoke_report`. T1: i comandi della spec
(`add_project`, `remove_project`, `rename_project`, `set_project_theme`, `list_chats`, `load_chat`,
`create_chat`, `rename_chat`, `archive_chat`, `unarchive_chat`, `duplicate_chat`, `set_chat_mode`,
`set_chat_workspace`, `send_message`, `stop_turn`, `allow_denied`, `restart_with_summary`,
`lock_status`) più quelli elencati negli scostamenti. Eventi: `projects-changed`,
`chats-changed { projectId }`, `lock-changed { path, owner }`, `readonly-changed` (DataDirInfo).
Gli eventi di un turno viaggiano su un `Channel<ChatEvent>` per turno, in ordine.

Tipi Rust con `serde(rename_all = "camelCase")`, specchio TS in `src/ipc/types.ts` con validatori; gli
esempi in `ipc-samples/` (T1: `chat-events.json`, `chat-index.json`, `conversation.json`,
`error-conflict.json`, generati da un turno vero con il Claude finto) sono letti da
`src-tauri/tests/ipc_samples.rs` (andata e ritorno identica) e da `src/test/ipc.test.ts`. Le chat
viaggiano con le chiavi dei file Swift (`projectID`, `claudeSessionID`, …): un solo formato.
Errori: `{ kind, message }` in italiano; `kind` in più da T1: `notFound`, `conflict`. Da T2 `conflict`
vuol dire solo «cartella già in scrittura, avviare comunque?»; agente mancante, cartella sparita o
terminale già vivo sono `notAvailable`.

T2: `list_agents`, `detect_agents(force)`, `list_terminals`, `open_terminal`, `reopen_terminal`,
`write_terminal`, `resize_terminal`, `close_terminal`, `terminal_settings`, `set_terminal_settings`,
`list_sessions`, `start_session`, `attach_session_log`, `session_diff`, `approve_session`,
`discard_session`, `stop_session`. Eventi: `terminal-activity { id, kind }`, `terminals-changed
{ projectId }`, `sessions-changed`, `lock-changed`. I byte del PTY viaggiano su un
`Channel<InvokeResponseBody::Raw>` (in JS un `ArrayBuffer`, niente JSON), accorpati ~8 ms e mai
tagliati a metà di un carattere UTF-8. Campioni in `ipc-samples/` (`terminals-load.json`,
`terminal-settings.json`, `agent-infos.json`, `sessions-load.json`, `session-diff.json`,
`session-log-events.json`, `approve-result.json`), generati dai tipi Rust.

T3: `list_attentions`, `resolve_attention(id, action)`, `list_running`, `stop_running(id)`,
`get_app_settings`, `set_app_settings(patch)` (patch con `app`, `chat`, `terminal`, `agent`,
`resetAgent`), `import_theme(path)`, più `set_focus`, `list_themes` e gli smoke (vedi scostamenti).
Eventi `attentions-changed` e `running-changed` (senza dati: la UI rilegge). Campioni
`attentions-load.json`, `running.json`, `app-settings.json`, `settings-full-patch.json`; `boot-info.json`
ha ora i `tokens` del tema personalizzato e `chatAutoArchiveDays`. Gli agenti viaggiano con i soli
**nomi** delle variabili d'ambiente, mai i valori.

T4: `scan_files`, `read_file`, `file_status`, `write_note(projectId, path, text, expectedHash,
format)`, `rename_path(projectId, path, newName)`, `create_note(projectId, dir, templateId, title,
body)`, `quick_open(projectId, query, limit)`, più gli smoke `smoke_files_write`,
`smoke_files_contains`, `smoke_files_report` (solo debug). Evento `files-changed { projectId, paths,
moved: [{ from, to }], rescan }` (osservatore `notify` + `notify-debouncer-full`, FSEvents, 50 ms di
raccolta). Campioni generati dai tipi Rust su un progetto vero in `/tmp`: `files-tree.json`,
`file-contents.json`, `write-outcomes.json`, `files-changed.json`, `quick-open.json`,
`file-status.json`.

## Permessi: più stretti di Swift (T4)

Il **formato** di `chat-permissions.json` e dei permessi nelle chat è identico a Swift (stesse chiavi,
stessi valori). Cambia solo la semantica, più stretta. Differenze da portare anche nell'app Swift
(`ChatPermissions.swift`), una per una, con il test che la prova (`src-tauri/tests/permissions.rs`).

Chi applica davvero le regole è **Claude Code**: Cortex gli passa le regole valide con
`--allowedTools`. Il cancello di sicurezza è quindi **quali regole Cortex accetta** (`issue_bash`,
`issue_mcp`, punti 2–4); il confronto del punto 1 serve all'interfaccia (chiudere un riquadro di
rifiuto, dire «basta rimandare»).

1. **Copertura di un comando Bash** (`bash_rule_covers`, solo interfaccia). Swift: `command == prefisso ||
   command.hasPrefix(prefisso + " ")`, quindi `Bash(git status:*)` copriva `git status && rm -rf ~`.
   Tauri: il comando dev'essere **uno solo e semplice**: nessun `;`, `&`, `&&`, `|`, `||`, `$`, `$(`,
   backtick, `<`, `>`, `(`, `)`, `{`, `}`, `[`, `]`, `*`, `?`, `!`, `#`, `\`, a capo, nemmeno fra
   virgolette (test `concatenazioni_non_passano_dietro_un_prefisso`, `sostituzioni_non_passano`,
   `redirezioni_non_passano`, `sottoshell_gruppi_glob_e_commenti_non_passano`); niente assegnazioni in
   testa (`FOO=1 git status`, `assegnazioni_in_testa_non_passano`); confronto **a parole intere** dopo
   aver tolto le virgolette (`Bash(git log:*)` non copre `git logx`, `il_prefisso_vale_a_parole_intere`);
   una regola esatta copre solo quel comando (`una_regola_esatta_copre_solo_quel_comando`); dopo un
   prefisso non sono coperte le opzioni che eseguono comandi o scrivono file (`--config`, `--exec`,
   `--upload-pack`, `--output`, `--script-shell`, `--ext-diff`, `--textconv`, …,
   `opzioni_che_eseguono_comandi_non_sono_coperte_dal_prefisso`); una regola non valida non copre nulla
   (`una_regola_non_valida_non_copre_nulla`). Vale per «basta rimandare», per chiudere un riquadro di
   rifiuto e per `allows_bash` (`allows_bash_segue_le_regole_rigorose`).
2. **`:*` è un elenco di cose ammesse, non di divieti** (`issue_bash`). Swift accettava col prefisso
   tutto ciò che non era vietato: alias (`cargo t:*`, `npm rum:*`), toolchain (`cargo +nightly:*`),
   sottocomandi non elencati (`git rebase:*` con `--exec`, `npm init:*`, `brew ruby:*`, `gh ext:*`,
   `docker container:*`), e proponeva `Bash(cargo test:*)`, `Bash(npm test:*)`, `Bash(swift build:*)`
   (eseguono codice del progetto). Tauri, per i programmi con sottocomandi (`git`, `gh`, `npm`,
   `pnpm`, `yarn`, `cargo`, `docker`, `docker-compose`, `brew`, `go`, `uv`, `pip`, `poetry`, `swift`,
   `bun`, `deno`, `gem`, `bundle`, …), ammette `:*` **solo** per `git status` e `git blame`; tutto il
   resto solo come comando esatto, con un messaggio che dice perché
   (`prefissi_che_valgono_bash_completo_non_sono_regole_valide`,
   `build_e_test_del_progetto_solo_come_comando_esatto`,
   `le_proposte_per_build_e_test_sono_comandi_esatti`, `restano_valide_le_regole_strette`). Un
   interprete (`python3`, `bash`, `node`, `deno`, `npx`, `pnpx`, …) con `:*` solo se dopo c'è il
   percorso di uno script (`Bash(python3 scripts/x.py:*)`): `bash +x:*`, `deno eval:*`, `bun x:*`
   no. Programmi di build (`make`, `gnumake`, `cmake`, `just`, `gradle`, `xcodebuild`, …) e programmi
   che eseguono comandi con le loro opzioni (`rg --pre`, `fd -x`, `vim -c`, `sqlite3 .shell`, `lldb`,
   `gdb`, `man -P`, `zip -TT`, `busybox`, `gsed`, `less`) solo come comando esatto; `corepack` come
   `env`/`xargs` (mai). `sed`, `tee`, `ln`, `truncate`, `install` si aggiungono a quelli che modificano
   (solo esatti).
3. **Interpreti e lanciatori riconosciuti anche con la versione**: `python3.12`, `node20`, `pip3.11`
   sono `python`, `node`, `pip` (Swift: solo per nome esatto, e `Bash(python3.12:*)` passava). Elenco
   degli interpreti allargato (`pypy`, `julia`, `Rscript`, `irb`, `ts-node`, `tsx`, `powershell`, `mawk`…)
   (`interpreti_e_lanciatori_riconosciuti_anche_con_la_versione`,
   `programmi_che_modificano_con_la_versione`). Una regola che contiene un'opzione pericolosa non è
   valida.
4. **MCP confrontato esattamente server + strumento** (`mcp_rule_covers`). `mcp__srv__tool` copre solo
   quello strumento; `mcp__srv` (o `mcp__srv__*`) copre gli strumenti `mcp__srv__x`, mai
   `mcp__srv_bis__x` né `mcp__srv__altro__x`. Un nome con più di un `__` dopo il server è **ambiguo** e
   non è una regola valida (né un server di cui proporre le impostazioni); con «tutti i server» i
   server noti con nome ambiguo non si aggiungono a `--allowedTools` (`mcp_strumento_esatto`,
   `mcp_server_copre_solo_i_suoi_strumenti`, `mcp_nomi_ambigui_non_sono_regole_valide`,
   `mcp_server_di_uno_strumento_solo_se_non_ambiguo`, `mcp_tutti_non_include_server_noti_ambigui`).
5. **Server di plugin**: un `mcp__plugin_*` negato propone «carica le impostazioni del progetto» solo
   se `.claude/settings.json` o `settings.local.json` **del progetto** abilitano almeno un plugin
   (Swift: sempre, caricando hook e permessi del progetto senza motivo)
   (`server_di_plugin_propone_le_impostazioni_del_progetto_solo_se_le_abilitano`,
   `plugin_disabilitati_non_contano`). Le impostazioni dell'utente (`~/.claude`) non si leggono.
6. **Regole già salvate da Swift che ora non sono valide** (es. `Bash(cargo test:*)`,
   `Bash(python3.12:*)`, `mcp__a__b__c`) si scartano alla lettura, come Swift scarta quelle che per lui
   non sono valide: alla prossima scrittura spariscono dal file
   (`regole_larghe_salvate_da_swift_si_scartano_alla_lettura`). Con l'app Swift corretta allo stesso
   modo non c'è differenza.
7. **Regole MCP ambigue per Claude Code non si passano**: `mcp__srv` (o `mcp__srv__*`) se fra i server
   noti ce n'è uno chiamato `srv__qualcosa`, e `mcp__srv__x` se `srv__x` è un server noto: Claude Code
   potrebbe leggerle come un altro server (`mcp_regole_ambigue_con_server_noti_non_vanno_a_claude`).
   Come Claude Code divida davvero i nomi con più `__` non l'ho verificato sulla CLI: la regola si
   scarta per prudenza.

## Attenzioni e «In esecuzione»

- `hub.rs` è il punto d'incontro: le sorgenti (terminale, chat, Sessioni) chiamano `hub.terminal_waiting`,
  `chat_failed`, `session_ready`, `started`/`ended`… e non sanno nulla di file o eventi. Il hub sa anche
  che cosa è **a schermo** (`set_focus` dalla UI: terminale o chat correnti, solo con la finestra in
  primo piano e visibile): un terminale che suona mentre lo guardi, o una chat che fallisce mentre è
  aperta, non creano Attenzioni; tornare a schermo le risolve.
- Terminale (testi come `TerminalStore` Swift): campanella → `terminalBell`, 8 s di silenzio di un
  agente → `terminalSilence`; tornare all'output o chiudere risolve. Chat: errore del turno
  (`chatFailed`, urgente) o permesso negato (`chatDenied`, «Claude non ha potuto usare Bash (…)»); un
  nuovo turno risolve. Sessione: agente finito → `sessionReady` (azione Apri; Approva o Scarta
  risolvono), fallito → `sessionFailed` (urgente, ultima riga d'errore).
- «In esecuzione»: `RunningItem { id: "<kind>:<sourceId>", kind, sourceId, projectId, botId, title,
  startedBy, startedAt }`, `startedBy` = `user | chat | terminal | schedule | bot | agent` (gli ultimi
  per T5/T7). Ferma chiama lo stop della sorgente (Stop del turno, chiusura del terminale, Ferma
  l'agente della Sessione); la voce sparisce quando il processo finisce davvero.
- Il badge della barra 1 conta solo ciò che **disturba**: aperte e non `info` (con T5 anche i bot in
  riepilogo o silenziati andranno fra «Non disturbano»).

## Chat

- Eseguibile: `CORTEX_CLAUDE_BIN`, altrimenti `claude` dal PATH della shell di login (`$SHELL -l -c
  'command -v claude'`, una volta, timeout 5 s, l'ambiente non si stampa). Argomenti come
  `ClaudeChatRunner` (prompt come argomento di `-p`; `--setting-sources user` o `user,project,local`
  con i server MCP del progetto; `--tools`/`--allowedTools`/`--disallowedTools` dalla modalità e dai
  permessi).
- Processo nel suo gruppo (`process_group(0)`), stdout e stderr sulla stessa pipe; Stop = SIGTERM al
  gruppo, SIGKILL dopo 1,5 s; timeout di inattività 120 s con un solo timer (`recv_timeout`) →
  «bloccato?» con Attendi (riarma) e Stop. All'uscita dell'app: Stop di tutti i turni (al massimo 3 s).
- Lock (`lock.rs`): per percorso canonico, guardia con `Drop` (rilascio su fine, Stop, crash, SIGKILL).
  In Modifica, se la cartella è occupata, il turno gira in sola lettura e la chat lo scrive.
- Riquadro: compositore che cresce fino al 40% della finestra (Invio invia, ⇧Invio a capo, IME
  rispettata), messaggio dell'utente subito visibile, eventi accodati e applicati **una volta per
  fotogramma** (`requestAnimationFrame`, con un timer di 50 ms di riserva perché a finestra nascosta
  rAF può non arrivare), blocchi chiusi del messaggio in cache (`src/chat/blocks.ts`, la coda aperta
  è testo semplice), lista virtualizzata oltre 200 elementi, strumenti consecutivi in una riga
  «▸ N strumenti usati», scroll che segue il fondo solo se eri in fondo («↓ nuovi messaggi»), piè
  «cartella: … · modalità ▾» con il proprietario del lock. A fine turno la chat si rilegge dal disco.
- Barra 2 › Chat: + Nuova chat, 5 recenti per ultima attività, Archiviate richiudibile (archiviate a
  mano, ferme da 4 giorni — regola di **vista**, nessun file cambia — e quelle oltre le prime 5),
  menu Rinomina / Archivia / Duplica, pallino se risponde. Aprire un progetto riapre la chat più
  recente.

## Terminale

- `pty/`: `portable-pty`, figlio capogruppo (`setsid`), dimensioni fissate prima dell'avvio, `TERM=
  xterm-256color`, `TERM_PROGRAM=Cortex`, `COLORTERM=truecolor`. L'uscita si legge con
  `waitid(WNOWAIT)`: il pid resta del figlio finché i segnali possono servire. Chiusura: SIGHUP →
  SIGTERM → SIGKILL ogni 2 s, al gruppo del figlio e a quello del job in primo piano; dopo la raccolta
  del figlio solo ai gruppi (un pid riusato non viene mai colpito). Claude riceve prima due Ctrl+C e
  2 s di tempo (spec bot §12.3). All'uscita dall'app: tutti chiusi entro 3 s, poi SIGKILL a chi resta.
- Comando come `TerminalCommandBuilder`: la shell di login (`$SHELL -l`, o quella delle impostazioni)
  esegue lo script di lancio; gli agenti con il PATH del rilevamento; Claude con `--session-id` la prima
  volta e `--resume` dopo il primo invio (⇧Invio non conta), renderer da `claudeRenderer`.
- Lock: un terminale con un agente prende il lock della cartella (`terminale <id>`) e lo rende
  all'uscita; cartella occupata → «avviare comunque?» prima di creare qualcosa. Un worktree sparito →
  il terminale riparte nella cartella principale con un avviso.
- Vista: un'istanza xterm per terminale, che sopravvive al cambio di scheda o progetto; aperta solo
  quando la vista conosce la sua griglia vera. WebGL se regge, DOM al primo errore (anche a contesto
  perso) e per tutti i terminali dopo; l'interruttore delle Impostazioni vale per quelli nuovi.
  ⌘C copia se c'è una selezione, ⌘V incolla, ⌘F cerca, ⌘+/⌘− dimensione del carattere.

## Sessioni

- Come `WorktreeService`/`SessionStore`: progetto git obbligatorio; branch `cortex/<slug>` (slug dal
  titolo o dalla prima riga del task; `-2`, `-3`… se occupato), worktree in
  `<repo>/../.cortex-worktrees/<progetto>/<slug>`; agente nel worktree con il lock `sessione <id>`,
  stdout e stderr nel log e sul Channel. Gli argomenti con flag che saltano i permessi si rifiutano
  (controllati sui modelli del provider, prima di sostituire prompt e worktree).
- Diff: il worktree contro il merge-base con il branch di partenza (commit, modifiche non committate
  e file nuovi non tracciati), per file e a blocchi, troncato oltre 4.000 righe per file; worktree
  sparito → `git diff <base>...<branch>`.
- Approva: worktree e repository principale puliti, poi `git merge --no-ff` nel branch di partenza;
  conflitto → `merge --abort` e nulla cambia. Dopo il merge: worktree e branch rimossi, Sessione
  `completed` con il commit di merge. Scarta: worktree e branch via anche con modifiche. Una sola
  operazione git alla volta per repository.
- Log: un solo ascoltatore per Sessione; riaprendo il riquadro si riceve la coda del log (dal file e
  dalla memoria per il turno in corso) più il seguito sul Channel, senza buchi né doppioni.

### Claude finto

`src-tauri/tests/fixtures/fake-claude` (solo `sh`): scrive righe stream-json prese dai campioni dei
test Swift. Scenari: `ok`, `tools`, `denial`, `session_missing`, `silence`, `crash`, `malformed`,
`login_expired`, `slow` (un delta ogni 50 ms, 20 KB), più `network` e `ignore_term` (ignora SIGTERM).
`FAKE_CLAUDE_SCENARIO` o `[scenario:nome]` nel prompt; argv e cwd in `FAKE_CLAUDE_LOG` (a capo
interni a un argomento scritti come `\036`). Il caso «CLI assente» usa un percorso inesistente. Né i
test né gli smoke lanciano mai il `claude` vero.

## Temi

`src/themes/themes.css` e gli asset (font Jost ed EB Garamond woff2 con licenze OFL, loghi, token
TeamSystem e SacredSpace) sono copiati da `prototype-ux/src/themes/`. Incorporati: `system` (Cortex
Chiaro/Scuro), `teamsystem`, `sacredspace`. Risoluzione come `ThemeResolver` Swift: progetto → app →
`system`, saltando gli id che non si sanno disegnare (sconosciuti, o personalizzati senza token validi). La
variante globale (Auto/Chiara/Scura; per SacredSpace Auto/Carta/Inversa) vale per tutti. Il selettore
mostra cinque schede dal vivo: «Come il sistema», Chiaro, Scuro (= `system` + variante), TeamSystem,
SacredSpace. La radice e la barra 1 seguono il tema dell'app; barra 2 e riquadro quello del progetto.
**Temi personalizzati (T3).** `themes.rs` valida i JSON di `<data>/Themes/` come `DesignTokens.decode`
+ `validate` di Swift (stesso ordine dei controlli, stessi messaggi e percorsi, es. «colors.accent.light:
«rosso» non va bene, serve un colore «#RRGGBB» o «system:nome».»), con i ripieghi di `system` per le
chiavi mancanti; i file non validi finiscono negli errori elencati in Impostazioni › Aspetto.
`import_theme` rifiuta gli id riservati (`system`, `teamsystem`, `sacredspace`) e la sola lettura.
Nel WebView un tema personalizzato si disegna sul look Cortex con `data-theme="<id>"` e un `<style>`
generato (`src/themes/custom.ts`): accento, superfici, inchiostro, righe, successo, errore, carattere,
raggi; i colori `system:` con un valore fisso su macOS (red, blue, …) prendono quel valore, i semantici
(`secondary`, `separator`, …) lasciano il colore di Cortex. Si sceglie fra le schede del selettore e, per
progetto, nella barra 2.

## Smoke

`CORTEX_SMOKE=chat` (solo build di debug: `smoke_chat_report` non esiste in release): il frontend
crea una chat nel primo progetto, invia «ciao» dall'interfaccia, aspetta `finished`; Rust rilegge la
chat **dal disco** e stampa `{"smoke":"ok","chatFile":true,"messages":2,"tools":2,"resumeNext":true}`
(`messages` = utente + Claude), uscita 0; timeout 30 s. `scripts/smoke-t1.sh` controlla anche il log
del finto (una chiamata, `--session-id`, Lettura, cwd = cartella del progetto) e i file scritti.

`CORTEX_SMOKE=1`: finestra nascosta (`visible(false)`, il JS di WKWebView parte lo stesso: verificato),
il frontend conta nel DOM i quadrati dei progetti e i segni «mancante» e chiama `smoke_report`; Rust
stampa una riga JSON ed esce con 0. Campo in più rispetto alla spec: `lock` (il lock esisteva al
momento del rapporto). Se il frontend non risponde in 15 s: `{"smoke":"timeout",…}` e uscita 1
(verificato con un binario senza frontend incorporato).

`CORTEX_SMOKE=terminal` (T2, solo debug): il frontend apre un terminale `/bin/sh` nel primo progetto
dall'interfaccia, scrive `echo cortex-ok` e aspetta l'output dal Channel, poi lo chiude; Rust stampa
`{"smoke":"ok","received":true,"closed":true,"terminalsFile":true}`. `CORTEX_SMOKE=session`: con un
agente finto (provider personalizzato in `agents.json`) crea una Sessione, aspetta la fine, chiede il
diff, approva; Rust rilegge `sessions.json` dal disco e stampa
`{"smoke":"ok","status":"completed","diffFiles":1,"mergeParents":2,"worktreeRemoved":true,"branchRemoved":true}`.
`scripts/smoke-t2.sh` controlla anche il file dei terminali, i processi rimasti, il merge (primo
genitore = base), il log della Sessione e il repo pulito. HOME finto, git senza configurazione
globale, PATH degli agenti fisso a `/usr/bin:/bin`.

`CORTEX_SMOKE=attention` (T3, solo debug): il frontend apre nel primo progetto un terminale `gemini`,
che in `agents.json` punta a un agente finto in `/tmp` (stampa, BEL, `sleep`); aspetta l'Attenzione di
quel terminale, la fa rileggere dal disco a Rust (`smoke_attention_file`: deve essere aperta), la
risolve con «Ho visto»; Rust rilegge `attentions.json`, chiude il terminale e stampa
`{"smoke":"ok","created":true,"persistedOpen":true,"resolved":true,"kind":"terminalBell"}`.
`scripts/smoke-t3.sh` ricontrolla il file da fuori (una sola Attenzione, del terminale, del progetto,
risolta, formato Swift) e che non restino agenti finti vivi.

`CORTEX_SMOKE=files` (T4, solo debug): `scripts/smoke-t4.sh` prepara in `/tmp` un progetto con 2.000
note in 20 cartelle, `big/200k.md`, `big/2m.md` e `watch.md`; il WebView (finestra nascosta, codice in
`src/files/smoke.ts`) seleziona il progetto, apre la scheda File e misura: task più lungo sul thread
della UI durante scansione e disegno dell'albero (`scanMaxTaskMs`, battito su MessageChannel, con il
numero di battiti), primo fotogramma da `openFile` al testo nel DOM di CodeMirror a 200 KB e 2 MB,
40 tasti nella nota da 2 MB (transazione + layout forzato, mediana e massimo), autosalvataggio su
disco, un file scritto da fuori (senza rename) → nota aperta aggiornata e file nuovo nell'albero.
Rust controlla le soglie dei criteri (50, 100, 100, 16, 300, 300 ms, ≥ 2.000 note, salvato) e stampa
`{"smoke":"ok",…}` con le misure; lo script ricontrolla da fuori la nota grande (40 caratteri in
testa, nient'altro di cambiato, niente CR), il file nuovo e l'assenza di temporanei. In modalità smoke
la finestra ha `background_throttling` disattivato; i `setTimeout` restano comunque allineati a ~1 s a
finestra nascosta (WebKit), per questo le misure non usano timer.

## Dipendenze oltre lo stack fisso

| Pacchetto | Versione | Perché |
|---|---|---|
| `chrono` (Rust) | 0.4, solo `std`+`clock` | date ISO 8601: validare `dateAdded` come Swift, scrivere `startedAt` |
| `libc` (Rust) | 0.2 | `kill(pid, 0)` per sapere se il pid del lock è vivo (nessun segnale) |
| `tempfile` (Rust, dev) | 3 | cartelle di test, create solo sotto `/tmp` |
| `@tauri-apps/api` | ^2.13 | `invoke` |
| `@tauri-apps/cli` (dev) | ^2.13 | build locale, niente installazioni globali |
| `@testing-library/react`, `/dom`, `/jest-dom` (dev) | 16 / 10 / 6 | test dei componenti |
| `jsdom` (dev) | ^29 | DOM per vitest |
| `@types/node` (dev) | ^20 | i test leggono `ipc-samples/` con `node:fs` |
| `notify` (Rust, T1) | 8 | watcher di `projects.json` e `sessions.json` (FSEvents), con debounce nostro |
| `uuid` (Rust, T1) | 1, `v4` | id di chat e messaggi, id di sessione di Claude |
| `tauri-plugin-dialog` (Rust, T1) | 2 | finestra di sistema per scegliere la cartella del progetto (porta con sé `tauri-plugin-fs`); permesso `dialog:allow-open` |
| `@tauri-apps/plugin-dialog` (T1) | ^2.9 | lato JS del plugin |
| `@tanstack/react-virtual` (T1) | ^3.14 | lista dei messaggi virtualizzata oltre 200 elementi (prevista dalla spec) |
| `portable-pty` (Rust, T2) | 0.9, MIT | PTY (prevista dalla spec); transitive tutte MIT, Apache-2.0 o BSD-2-Clause (`nix`, `filedescriptor`, `serial2`, `shell-words`, `downcast-rs`, `shared_library`, `lazy_static`, `bitflags`, `cfg_aliases`, `winreg` solo Windows) |
| `@xterm/xterm` (T2) | 6.0.0, MIT | terminale nel WebView (previsto dalla spec) |
| `@xterm/addon-webgl` (T2) | 0.19.0, MIT | renderer WebGL, con ripiego al DOM |
| `@xterm/addon-fit` (T2) | 0.11.0, MIT | griglia dalla dimensione della vista |
| `@xterm/addon-search` (T2) | 0.16.0, MIT | ricerca nel terminale (⌘F) |
| `@codemirror/state`, `view`, `commands`, `language` (T4) | 6.7 / 6.44 / 6.11 / 6.13, MIT | editor delle note (previsto dalla spec) |
| `@codemirror/lang-markdown` (T4) | 6.5.3, MIT | sintassi markdown (prevista dalla spec); porta con sé `lang-html`, `lang-css`, `lang-javascript`, `autocomplete`, `lint`, `@lezer/*`, `style-mod`, `w3c-keyname`, `crelt`, `@marijn/find-cluster-break`, tutte MIT |
| `@lezer/highlight`, `@lezer/markdown` (T4) | 1.2.5 / 1.8.3, MIT | tag dei colori e nodi del markdown per le decorazioni Live |
| `notify-debouncer-full` (Rust, T4) | 0.6, MIT o Apache-2.0 | osservatore dei file (previsto dalla spec), con `file-id` (MIT o Apache-2.0) per seguire le rinomine |
| `sha2` (Rust, T4) | 0.11, MIT o Apache-2.0 | impronta delle note per i conflitti; ottimizzato anche in debug (`[profile.dev.package.sha2]`) |

`rust-version` portata a **1.87** per `std::io::pipe` (stdout e stderr del processo sulla stessa pipe,
come Swift).

Versioni scelte per **Node 20.20** (quello installato): Vite 7, `@vitejs/plugin-react` 5, Vitest 4,
jsdom 29, TypeScript 5.9. Vitest 5 e jsdom 30+ chiedono Node 22.

## Misure

- T1, bundle JS: 345 kB, **108 kB gzip** (T0: 82 kB). CSS 8 kB gzip.
- **Bench streaming** (`src/test/bench.test.tsx`, vitest + jsdom, M-series): 20 KB in 400 delta, per
  delta evento applicato + render della coda: **media 0,3–0,5 ms, massimo 1,6–3,8 ms** su più giri (soglie 2 / 8 ms);
  206 analisi per 206 blocchi chiusi (nessuna rianalisi).
- Smoke T0 isolato < 1 s; smoke T1 (chat completa con il finto) ~0,4 s.
- `cargo test`: 85 test, di cui 22 sui turni con il Claude finto (~3,4 s).
- T2, bundle JS: principale 373 kB / **116 kB gzip**; xterm e la scheda Terminale in un pezzo
  caricato a richiesta, 484 kB / 125 kB gzip. `cargo test`: 155 test; vitest: 86.
- Smoke T2: terminale ~0,9 s, Sessione completa (crea, agente, diff, Approva) ~1,5 s.
- **T4, smoke nel WebView** (binario di debug, finestra nascosta, M-series, più giri): scansione di
  2.004 note 75 ms, task più lungo sul thread della UI **3–5 ms**; primo fotogramma **16–18 ms** a
  200 KB e **51–63 ms** a 2 MB; tasti nella nota da 2 MB **mediana 1 ms**, massimo 7–8 ms; file
  modificato da fuori → nota aperta **66–224 ms** (il margine più stretto: FSEvents + 50 ms di
  raccolta + lettura), file nuovo → albero **76–110 ms**. Smoke completo ~2 s.
- **T4, bench vitest** (`src/test/files-bench.test.ts`, jsdom, senza layout): stato iniziale di
  CodeMirror 1,4 ms (200 KB) e 2,2 ms (2 MB), montaggio 6–7 ms; tasti nella nota da 2 MB mediana
  0,33 ms.
- T4, bundle JS: principale 446 kB / **139 kB gzip**; l'editor (CodeMirror + markdown) in un pezzo a
  parte, 528 kB / 183 kB gzip, precaricato quando si apre la scheda File. `cargo test`: 253 test;
  vitest: 131.

## Noti

- WKWebView di un binario non impacchettato crea le sue cache in `~/Library/WebKit/cortex-tauri` e
  `~/Library/Caches/cortex-tauri` dell'utente vero (non segue `$HOME`). Non è la cartella dati di
  Cortex, che resta intatta; con il bundle (T8) prenderanno il nome dell'identifier.
- `version: 1.0` in `projects.json` si legge in Swift ma non qui: caso teorico.
- Il controllo «app Swift aperta» prima di ogni scrittura vale solo per la cartella reale
  (`CORTEX_WRITE_REAL_DATA=1`): sulla cartella isolata l'app Swift non usa quei file. Così test e
  smoke non dipendono da un'app Swift eventualmente aperta sulla macchina.
- Il test «app Swift che si apre a metà sessione» usa una sonda finta (`ProcessProbe`): nessun
  processo vero viene cercato o toccato nei test.
- Permessi, come Swift (`ChatPermissions.swift`, `PermissionNoticeBox.swift`): «Per il progetto»,
  «impostazioni del progetto» e Modifica sulla cartella principale chiedono una conferma nel riquadro;
  Modifica sulla cartella principale è rifiutata anche da Rust senza conferma (`allow_denied` con
  `confirmMainFolderWrite`, come `set_chat_mode`). Le regole Bash e MCP lasciate aperte in T1 sono
  chiuse in T4: vedi «Permessi».

- T4: l'editor (CodeMirror) non usa `React.lazy` + Suspense: React 19 ritarda di ~300 ms il contenuto
  che sostituisce un ripiego (misurato: primo fotogramma 333 ms invece di 17). Il pezzo si precarica e
  si monta appena c'è.
- T4: l'evidenziazione del codice e le decorazioni Live si calcolano solo sulle righe visibili; una
  riga di codice oltre 2.000 caratteri (file minificati) non si colora.
- T4, revisione automatica del diff finito (corretta prima del commit): regole `:*` aggirabili con
  alias, `+toolchain` e sottocomandi non elencati (ora elenco di cose ammesse); una rinomina o uno
  spostamento esterno durante un salvataggio lasciavano la nota bloccata («Salvataggio…» per sempre:
  ora timer, salvataggi in volo e controlli del disco vanno per identità della nota, `uid`, e una
  rinomina aspetta il salvataggio in corso); nessun salvataggio all'uscita (ora `flush-files`); una
  rinomina solo di maiuscole su un volume che le distingue poteva sostituire un altro file (ora
  controllo dell'inode, verificato solo dal codice: `/tmp` non distingue le maiuscole); un evento del
  disco durante il proprio salvataggio poteva dare un conflitto falso (ora si ricontrolla dopo).
  Resta: fra il controllo «esiste già» e la `rename` di una rinomina normale c'è una piccola finestra
  (nessun `renamex_np(RENAME_EXCL)`).

- Non fatti in T2: nessuna contropressione PTY → WebView (un programma che scrive senza sosta riempie
  la coda del Channel; xterm regge decine di MB/s, ma non c'è un tetto); il locale predefinito dei
  terminali viene da `LC_ALL`/`LANG` (lanciata dal Finder l'app non li ha → `en_US.UTF-8`, mentre
  Swift usa `Locale.current`); se il WebView si ricarica, un terminale vivo perde la vista e
  **Riapri** riavvia il processo (non si riattacca). Attenzioni persistenti da campanella e silenzio:
  T3 (qui solo l'evento `terminal-activity`).
- Diff e controlli di una Sessione eseguono `git` nel worktree, quindi con la sua configurazione
  (il file `.git` del worktree decide la cartella git: `core.fsmonitor`, filtri e `textconv` possono
  eseguire comandi). Una revisione automatica l'ha segnalato. Non è un confine che regge: l'agente
  gira senza sandbox, con i permessi dell'utente, e può già scrivere `.git/config` del repo
  principale o qualunque altro file. Come Swift. Da rivedere se in futuro gli agenti delle Sessioni
  gireranno in una sandbox (allora: `GIT_DIR`/`GIT_WORK_TREE` ricavati dal repo e
  `-c core.fsmonitor=false`).
- Claude nelle Sessioni parte, come in Swift (`AgentProvider.swift`), con `--permission-mode
  acceptEdits --allowedTools "Bash Edit Write Read Glob Grep"`: `Bash` senza restrizioni è
  pre-approvato. Segnalato dalla revisione automatica; lasciato per parità, da decidere insieme
  all'app Swift (regole `Bash(...)` circoscritte, o avviso rosso per un `Bash` nudo in
  `--allowedTools`). Gli agenti delle Sessioni, come i terminali, non ereditano le variabili di una
  sessione di Claude Code da cui Cortex è stato lanciato (`CLAUDECODE`, …): Swift sì.

## Scostamenti dalla spec T4

- Comandi in più: `file_status` (c'è? che impronta ha? per decidere fra ricarica e conflitto senza
  rileggere tutto il file), `smoke_files_*` (solo debug). `write_note` riceve anche `format` (codifica,
  BOM, a capo da conservare) e restituisce `WriteOutcome { status: saved | unchanged | conflict |
  missing, hash, mtime, encoding, bom }`. `create_note` riceve anche `title` e `body`: i template
  stanno nel WebView (`themes/templates.ts`, come chiede la spec), Rust riceve il testo; `templateId`
  resta nella firma ma non serve a Rust. `quick_open` ha un `limit` facoltativo. `rename_path` riceve il
  nuovo nome (l'estensione resta) e restituisce il nuovo percorso.
- Evento `files-changed` con `moved` (note aperte seguite fuori da Cortex) e `rescan` oltre a `paths`.
- **@file**: l'app Swift non lo ha; il file scelto entra nel messaggio come percorso relativo tra
  backtick (`` `note/idee.md` ``), come chiede il prompt. I percorsi tra backtick che sono file del
  progetto, nelle risposte, diventano pulsanti che aprono il file accanto alla chat.
- La scheda File sta sia nel riquadro (Chat · Terminale · **File**) sia nella barra 2 (albero compatto):
  un clic nella barra 2 apre il file nel riquadro.
- Codice: evidenziazione leggera a espressioni regolari (commenti, stringhe, numeri, parole chiave),
  solo sulle righe visibili, senza grammatiche per linguaggio: dipendenze in meno per una vista che
  non modifica. Immagini: nessuna anteprima in v1 («file binario»), come per gli altri binari.
- Una nota rinominata o spostata segue il nuovo percorso con il suo testo (anche non salvato), ma
  l'editor si ricrea: annulla/ripeti ricominciano da lì.
- Recenti e cartelle aperte sono in memoria (per sessione), non su disco.
- **Uscita** (⌘Q o chiusura della finestra, solo con la cartella scrivibile e fuori dagli smoke): Rust
  trattiene la chiusura, emette `flush-files`, il WebView salva le note modificate (`flushAll`) e,
  per quelle che non si possono salvare (conflitto, file sparito, errore), scrive una copia di
  recupero «Nome (copia).md» accanto alla nota o nella radice del progetto, come
  `NoteDocument.close` di Swift; poi `files_flushed` e si chiude (al massimo 2 s di attesa). Cambiando
  nota, invece, una nota non salvabile resta in memoria col suo banner (Swift scrive subito la copia);
  la copia di recupero si scrive in UTF-8 (Swift nella codifica della nota). Non verificato dal vivo
  con ⌘Q (lo smoke esce senza passare di qui): provato dai test `flushAll` e dal codice.
- Primo fotogramma misurato nel WebView di prova a finestra nascosta (`CORTEX_SMOKE=files`); il bench
  vitest misura stato e montaggio di CodeMirror in jsdom (senza layout).

## Scostamenti dalla spec T3

- Comandi in più: `set_focus` (che cosa è a schermo: senza, Rust non sa se un terminale o una chat
  sono davanti all'utente), `list_themes` (rielencare dopo un import), `smoke_attention_file` e
  `smoke_attention_report` (solo debug). Il tema di un progetto resta `set_project_theme` (T1).
- `get_app_settings`/`set_app_settings` raccolgono tutte le sezioni in un `FullSettings`; il terminale
  passa anche da lì (oltre a `set_terminal_settings` di T2). WebGL resta in `tauri-settings.json`.
- L'archiviazione automatica delle chat è solo di Tauri (`chatAutoArchiveDays`): Swift non la ha.
- Urgenti: `chatFailed` e `sessionFailed`. Campanella, silenzio, permesso negato e Sessione pronta no
  (aspettano, non sono guasti). Sessione pronta ha solo Apri: si chiude approvando o scartando.
- «Apri» porta alla sorgente senza risolvere: la risolve tornare a schermo (terminale, chat) o la
  decisione (Sessione); «Ho visto» risolve sempre.
- Il raggruppamento per bot mostra per ora solo «Senza bot» (i bot arrivano con T5); i tipi
  `botProposal`, `memoryPending`, `pipelineGate` e `Starter` `schedule`/`bot`/`agent` sono pronti ma
  nessuna sorgente li crea ancora.
- Il tema personalizzato si traduce nelle variabili CSS di Cortex: tipografia per stile (`title`, `h1`…)
  e spaziature non si applicano una per una, solo famiglia del carattere e raggi.

## Scostamenti dalla spec T2

- `open_terminal` riceve anche `cols`, `rows` (la griglia vera della vista: il programma parte già
  della dimensione giusta, come vuole il renderer di Claude) e `force` (conferma del lock); restituisce
  il `TerminalInfo` intero. `reopen_terminal` riceve gli stessi argomenti e un nuovo Channel.
- Comandi in più: `terminal_settings`/`set_terminal_settings` (Impostazioni › Terminale),
  `attach_session_log` (riaprire il riquadro di una Sessione), `stop_session` («Ferma l'agente»),
  `smoke_terminal_report`/`smoke_session_report` (solo debug). Evento in più `terminals-changed`.
- `TERM_PROGRAM=Cortex` come chiede la spec (Swift non lo imposta).
- Lo slug non traslittera le scritture non latine (Swift usa `applyingTransform(.toLatin)`): un titolo
  in cirillico o in cinese dà `sessione` (lo stesso ripiego di Swift per uno slug vuoto).
- `ByteRoundTripTests` non si porta: prova i byte di SwiftTerm, che qui non c'è; il suo equivalente
  è `pty_carattere_di_4_byte_spezzato_fra_due_letture`.
- La scheda iniziale del riquadro (Chat) non è ancora modificabile: l'impostazione arriva con le
  Impostazioni complete.
- Renderer del terminale e di Claude salvati in `tauri-settings.json` (nell'app Swift non ci sono:
  vengono dalla spec, §T2 e bot §12.5).

## Scostamenti dalla spec T1

- Comandi in più: `retry_turn` (azione «Riprova» degli errori), `continue_waiting` («Attendi»),
  `dismiss_notice` («Rimanda» persistito), `notice_suggestions` (la regola proposta, calcolata in
  Rust come Swift), `list_workspaces` (menu del piè), `smoke_chat_report` (solo debug).
- `allow_denied` riceve anche `noticeId` (quale riquadro), `confirmMainFolderWrite` e un
  `PermissionGrant` (`rule` / `projectServers` / `editMode`) al posto di `PermissionRule`;
  restituisce l'id del turno rilanciato o `null`.
- `ChatEvent`: `TurnStarted` ha anche `chatId`, `lockOwner`, `userMessageId`; `TextDelta` ha `replace`
  (il blocco completo sostituisce i delta); `ToolStarted`/`ToolFinished`/`PermissionDenied`/`Failed`
  hanno `messageId` (il messaggio a cui appartengono); `PermissionDenied` porta il riquadro intero
  (`notice`); `Stalled { seconds }`.
- Evento in più `readonly-changed`; `BootInfo.smokeMode`; `FailureKind` in più rispetto a Swift:
  `malformedOutput`, `network` (con suggerimento proprio).
- Watcher in `watcher.rs` (non dentro `projects.rs`), cancello delle scritture in `gate.rs`.
- Al primo disegno la radice non ha ancora gli attributi del tema (vale il chiaro di `:root`): un
  istante, con il tema scuro si vede un lampo.
