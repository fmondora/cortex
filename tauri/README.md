# Cortex Tauri

L'app Cortex rifatta in Tauri 2 (React nel WebView, Rust per file e processi). Spec: `../docs/impl/`
(regole comuni in `00-regole-comuni.md`, un file per round). Piano: `../docs/piano-tauri.md`.

**Stato: round T1** — progetti (aggiungi, rinomina, rimuovi, tema per progetto) e **chat di progetto**
con Claude Code: tante chat per progetto, streaming, strumenti, permessi negati con Consenti/Rimanda,
errori leggibili, Stop, ripresa della sessione, lock della cartella in Modifica, file nel formato
dell'app Swift (verificato byte per byte contro `JSONEncoder`). T0: scaffold, cartella dati protetta,
lock di istanza, guscio a due barre, temi. Niente terminale, file, Agenti, bot (da T2 in poi: la UI lo
dice negli stati vuoti).

## Comandi

```sh
npm ci
npm run build                                # tsc + vite → dist/
npm test                                     # vitest
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cd ..
npm run tauri build -- --debug --no-bundle   # → src-tauri/target/debug/cortex-tauri
scripts/smoke-t0.sh                          # smoke isolato e protetto (solo /tmp)
scripts/smoke-t1.sh                          # la chat dal vivo con il Claude finto (solo /tmp)
```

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
- `sessions.json`: solo letto (spazio di lavoro delle chat; watcher con debounce 250 ms).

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
Errori: `{ kind, message }` in italiano; `kind` in più da T1: `notFound`, `conflict`.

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
`system`, saltando gli id che non si sanno disegnare (sconosciuti, o personalizzati prima di T3). La
variante globale (Auto/Chiara/Scura; per SacredSpace Auto/Carta/Inversa) vale per tutti. Il selettore
mostra cinque schede dal vivo: «Come il sistema», Chiaro, Scuro (= `system` + variante), TeamSystem,
SacredSpace. La radice e la barra 1 seguono il tema dell'app; barra 2 e riquadro quello del progetto.
I JSON in `<data>/Themes/` sono solo elencati («personalizzato, arriva in T3»).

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
  `confirmMainFolderWrite`, come `set_chat_mode`). Una revisione di sicurezza automatica ha segnalato
  due regole **ereditate tali e quali da Swift**, lasciate così per parità e da decidere insieme
  all'app Swift: (1) `cargo test:*` e `npm test:*` si propongono con il prefisso ma eseguono codice del
  progetto, e `npm run`, `cargo run`, `make` non sono nell'elenco dei sottocomandi «che eseguono
  qualunque cosa» (si propongono però solo come comando esatto); (2) un server `mcp__plugin_*` negato
  propone di caricare le impostazioni del progetto anche se non è dichiarato in `.mcp.json` (la
  conferma ora dice che si caricano anche hook e permessi del progetto); (3) gli interpreti si
  riconoscono per nome esatto (`python3`, non `python3.12`): una regola scritta a mano come
  `Bash(python3.12:*)` passerebbe il controllo. In T1 non si scrivono regole a mano (le proposte sono
  comandi esatti o prefissi sicuri), ma va chiuso insieme a Swift prima dell'editor dei permessi.
- Non fatti in T1 (nella spec del piano §5.2 ma non in quella del round): `@file` dal compositore e
  file affiancato (T4, con l'albero dei file).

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
