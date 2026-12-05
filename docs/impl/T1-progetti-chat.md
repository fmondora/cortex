# T1: progetti e chat di progetto stabili

*Spec di implementazione, rev. 1, 5/12/2026. Regole comuni: `00-regole-comuni.md`. Priorità: **le chat vengono prima dei bot** (spec bot rev. 2, §5).*

## Obiettivo

Portare in Tauri le chat di progetto del round 11 Swift, **affidabili in ogni caso** e con l'interazione di Claude Desktop (piano §5.2). Stessi file su disco dell'app Swift, così si passa dall'una all'altra.

## Fuori scope

Terminale e Sessioni (T2: in T1 lo spazio di lavoro può essere una Sessione **già esistente** in `sessions.json`, solo letta). Attenzioni persistenti (T3). Albero dei file, @file, apertura affiancata (T4). Bot (T5). Altri CLI oltre Claude per le chat (restano come oggi: solo Claude).

## Fonti da portare (leggere, non modificare)

`Cortex/Models/Conversation.swift`, `Cortex/Stores/ConversationArchive.swift`, `Cortex/Stores/ConversationStore.swift`, `Cortex/Services/ClaudeChatRunner.swift`, `Cortex/Services/ClaudeStreamParser.swift`, `Cortex/Services/ChatContextSummary.swift`, `Cortex/Models/ChatPermissions.swift`, `Cortex/Stores/ChatPermissionStore.swift` (se c'è), `WorkspaceEditLock` (cercarlo), `Cortex/Services/ProcessGroup.swift`, `Cortex/Models/WorktreeSession.swift`, `Cortex/Stores/ProjectStore.swift`. Test come specifica del comportamento: `CortexTests/ChatStabilityTests.swift`, `ConversationStoreTests.swift`, `ClaudeStreamParserTests.swift`, `ClaudeStreamFixture.swift`, `ClaudeFailureSamples.swift`, `ChatPermissions*Tests.swift`, `WorkspaceEditLockTests.swift`, `ProjectStoreTests.swift`.

## Dati (identici a Swift)

```
<data>/projects.json
<data>/chat-permissions.json
<data>/conversations/<projectID>/index.json      {version, projectID, chats: [ChatSummary]}
<data>/conversations/<projectID>/<chatID>.json   {version, conversation}
<data>/conversations/<projectID>.json            # formato vecchio: migrazione una volta, backup <projectID>.pre-v11-<stamp>.bak.json
<data>/sessions.json                             # solo lettura in T1
```

Stesse versioni (`chatVersion`, `indexVersion`), stesse date (la chat con `.iso8601`, l'indice con frazioni di secondo come `indexEncoder`), stesso ordine delle chiavi, stessi backup per file corrotti o di versione più recente, ricostruzione dell'indice dai file se manca o è rotto. Se il testo in streaming è parziale, si salva al massimo ogni 2 s; all'avvio un messaggio `streaming` diventa `interrupted`.

## Rust: moduli

```
src-tauri/src/
  projects.rs           # + add/remove/rename/set_theme, watcher su projects.json (notify, con debounce)
  chat/archive.rs       # file per chat, indice, migrazione, backup
  chat/model.rs         # Conversation, Message, Tool, Failure, ChatMode, ChatWorkspace, ChatPermissions
  chat/runner.rs        # costruzione argomenti, spawn in gruppo di processi, cwd, timeout, stop
  chat/stream.rs        # parser stream-json (porta di ClaudeStreamParser), eventi di dominio
  chat/summary.rs       # riassunto locale per «Riparti con un riassunto» e «Duplica»
  chat/permissions.rs   # chat-permissions.json, regole Bash e mcp__server(__tool)
  lock.rs               # WorkspaceEditLock per percorso canonico, proprietario visibile, rilascio garantito (Drop)
  sessions.rs           # lettura di sessions.json (per lo spazio di lavoro)
```

- Eseguibile: `CORTEX_CLAUDE_BIN` se impostata, altrimenti `claude` cercato nel PATH della shell di login (come `AgentDetector`, senza stampare l'ambiente).
- Argomenti **come `ClaudeChatRunner`**: `-p`, `--output-format stream-json --verbose --include-partial-messages`, `--session-id <uuid>` al primo turno e `--resume <uuid>` dopo, `--permission-mode` dalla modalità (Lettura `default`, Plan `plan`, Modifica `acceptEdits`), `--tools`/`--allowedTools`/`--disallowedTools` come Swift, `--setting-sources`, `--model` se impostato, regole MCP come round 9. Prompt via stdin o argomento come Swift.
- Processo nel **suo gruppo**; Stop = SIGTERM al gruppo, SIGKILL dopo 1,5 s; il testo arrivato resta.
- **Timeout di inattività** 120 s (un solo timer riarmato a ogni evento): il turno passa a «bloccato?» con Stop o Attendi.
- Lock: in Modifica la chat prende il lock della cartella di lavoro; se è occupato, il turno gira in **sola lettura** e lo dice. Rilascio garantito su fine, Stop, crash, SIGKILL. Proprietario: `chat <id>` (in futuro `terminale`, `sessione`, `bot`).

## Comandi `invoke`

| Comando | Firma |
|---|---|
| `add_project` | `(path: String) -> Project` (finestra di scelta cartella: `tauri-plugin-dialog`) |
| `remove_project` / `rename_project` / `set_project_theme` | `(id, …) -> Project` / `()` |
| `list_chats` | `(projectId) -> ChatIndex { chats: Vec<ChatSummary>, warnings: Vec<String> }` |
| `load_chat` | `(projectId, chatId) -> Conversation` |
| `create_chat` | `(projectId, opts: { mode?, workspace? }) -> ChatSummary` |
| `rename_chat` / `archive_chat` / `unarchive_chat` | `(projectId, chatId, …) -> ChatSummary` |
| `duplicate_chat` | `(projectId, chatId) -> ChatSummary` (nuovo id di sessione + riassunto) |
| `set_chat_mode` / `set_chat_workspace` | `(projectId, chatId, …) -> ChatSummary` (cambio di workspace solo su conferma, nessun cambio automatico) |
| `send_message` | `(projectId, chatId, text, onEvent: Channel<ChatEvent>) -> TurnId` |
| `stop_turn` | `(chatId)` |
| `allow_denied` | `(projectId, chatId, rule: PermissionRule, scope: Chat \| Project)` → aggiunge la regola e rilancia il turno |
| `restart_with_summary` | `(projectId, chatId)` → nuova sessione Claude con il riassunto locale |
| `lock_status` | `(path) -> Option<LockOwner>` |

`ChatEvent` (sul Channel, in ordine): `TurnStarted { turnId, readOnlyBecauseLocked }`, `TextDelta { messageId, text }`, `ToolStarted { tool }`, `ToolFinished { tool }`, `PermissionDenied { denial }`, `Stalled`, `Failed { failure }`, `Finished { status }`.

Eventi: `projects-changed`, `chats-changed { projectId }`, `lock-changed { path, owner }`.

## Frontend

- **Barra 2 › Chat**: **+ Nuova chat** (un clic), 3–5 chat recenti per ultima attività, **Archiviate** richiudibile (archiviazione automatica dopo 4 giorni di inattività, *default, modificabile*), menu Rinomina / Archivia / Duplica, pallino se sta rispondendo. Aprire un progetto riapre la sua ultima chat. Titolo dal primo messaggio.
- **Riquadro chat** (piano §5.2): compositore che cresce (fino a ~40% dell'altezza), **Invio invia, ⇧Invio va a capo**, composizione IME rispettata (niente invio durante la composizione), messaggio dell'utente **subito** visibile, Stop sempre attivo durante un turno.
- **Streaming senza salti**: i blocchi già chiusi di un messaggio sono in cache e non si rianalizzano; si aggiorna solo la coda; aggiornamenti accorpati per fotogramma (`requestAnimationFrame`). Lista lunga virtualizzata (`@tanstack/react-virtual`) se oltre ~200 messaggi.
- **Strumenti** del turno in una riga chiusa «▸ N strumenti usati», apribile.
- **Scroll ancorato in alto**: segue il fondo solo se eri già in fondo; altrimenti compare «↓ nuovi messaggi».
- **Rifiuti**: riquadro una sola volta sotto il messaggio giusto, **Consenti** (per questa chat / per il progetto) e **Rimanda**.
- **Errori leggibili** con azione: CLI assente, login scaduto, rete giù, processo morto, JSON malformato, sessione Claude sparita («Riparti con un riassunto»), «bloccato?» dopo 120 s.
- **Piè discreto**: «cartella: <progetto o Sessione> · <modalità> ▾», con il proprietario del lock se la chat è in sola lettura per lock. Avviso (senza cambio automatico) se la Sessione dello spazio di lavoro è stata unita o scartata.
- **Barra 1 / progetti**: aggiungi progetto (+ in fondo alla sezione Progetti), rimuovi, rinomina, tema per progetto (riga Tema in barra 2 ora modificabile).
- Tutto ciò che scrive rispetta `writable` di T0: in sola lettura la chat si può **leggere** ma non inviare, e lo dice.

## CLI finto per i test

`tauri/src-tauri/tests/fixtures/fake-claude` (script eseguibile, solo `sh`): legge `FAKE_CLAUDE_SCENARIO` e scrive su stdout righe stream-json prese dai campioni dei test Swift. Scenari minimi: `ok`, `tools`, `denial`, `session_missing`, `silence` (non scrive niente), `crash` (esce 1 a metà), `malformed`, `login_expired`, `slow` (un delta ogni 50 ms per 20 KB). Registra argv e cwd in `FAKE_CLAUDE_LOG` per verificare `--session-id`/`--resume`, modalità, strumenti e cartella. Il caso «CLI assente» usa un percorso inesistente.

## Criteri di accettazione (= spec bot §5, come test)

Rust (`cargo test`, CLI finto, fixture in una tempdir sotto `/tmp`):

1. **Chat multiple**: 3 chat nello stesso progetto, turni alternati: storie e id di sessione separati, nessuna risposta nella chat sbagliata.
2. **Persistenza**: chiusura durante uno streaming (processo finto ucciso) e riapertura: chat, titoli e storie intatte, messaggio `interrupted`; file corrotto → backup e le altre chat restano; indice mancante o rotto → ricostruito; migrazione dal file unico con backup `pre-v11`, nessun messaggio perso, idempotente.
3. **Compatibilità con Swift**: fixture scritte nel formato Swift (anche prese dai test Swift) si leggono; i file scritti da Tauri hanno le stesse chiavi, lo stesso ordine e lo stesso formato delle date (confronto con un file atteso).
4. **Ripresa**: primo turno `--session-id`, turni dopo `--resume` con lo stesso id, anche dopo un «riavvio» (nuova istanza dello store); `session_missing` → errore con «Riparti con un riassunto», che parte con una nuova sessione e il riassunto.
5. **Spazio di lavoro**: il processo gira nella cartella mostrata (cwd registrata dal finto); una Sessione unita/scartata produce l'avviso e nessun cambio senza conferma.
6. **Permessi e rifiuti**: un rifiuto produce un solo evento sotto il messaggio giusto; `allow_denied` aggiunge la regola e il turno rilanciato la contiene negli argomenti; le regole di progetto valgono per le chat nuove, non cambiano quelle esistenti.
7. **Lock**: due chat in Modifica sulla stessa cartella: la seconda è in sola lettura e lo dice; il lock si libera su fine, Stop, `crash` e SIGKILL del finto.
8. **Errori**: ogni scenario d'errore produce un `Failed` con tipo e suggerimento; `silence` produce `Stalled` dopo il timeout (nei test un timeout ridotto via configurazione); Stop termina entro 2 s e conserva il testo.
9. **Concorrenza**: 3 chat in streaming insieme (`slow`) finiscono tutte, eventi ordinati per chat.

Frontend (vitest):

10. Invio / ⇧Invio / composizione IME; compositore che cresce; messaggio utente subito visibile.
11. Scroll: segue il fondo solo se in fondo; «↓ nuovi messaggi» altrimenti.
12. Strumenti raggruppati; riquadro rifiuto unico con Consenti/Rimanda.
13. **Bench streaming**: messaggio da 20 KB in 400 delta: lavoro medio per aggiornamento **< 2 ms** e massimo < 8 ms nel render della coda (misurato con `performance.now` in vitest), nessuna rianalisi dei blocchi già chiusi (contatore di chiamate al parser).

Smoke dal vivo:

14. `CORTEX_DATA_DIR=/tmp/cortex-tauri-t1 CORTEX_CLAUDE_BIN=<fake> FAKE_CLAUDE_SCENARIO=tools CORTEX_SMOKE=chat src-tauri/target/debug/cortex-tauri`: il frontend crea una chat nel progetto fixture, invia «ciao», aspetta `Finished`, ricarica la chat dal disco e stampa `{"smoke":"ok","chatFile":true,"messages":2,"tools":N,"resumeNext":true}`; uscita 0 entro 30 s. Il codice smoke esiste solo in build di debug.

## Rischi

- Differenze sottili nel formato delle date o dei UUID tra Swift e serde: coperte dal criterio 3.
- `--include-partial-messages` e formati stream-json cambiano tra versioni del CLI: il parser ignora i tipi sconosciuti, come Swift.
- Shell di login per trovare `claude`: lenta o rumorosa; va fatta una volta, in background, con timeout.
- Più chat in streaming: un Channel per turno, nessun lock globale tenuto durante l'I/O.
