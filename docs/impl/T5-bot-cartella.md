# T5: bot come cartella

*Spec di implementazione, rev. 1, 5/12/2026. Regole comuni: `00-regole-comuni.md`. Contenuto: `../spec-bot-v1.md` rev. 2 (§6–§10) + prototipo (piano §5.6). Parte solo con l'ok di Francesco dopo T1–T4.*

## Obiettivo

Bot che vedono tutti i progetti e agiscono solo su quelli abilitati, ognuno **una cartella che si apre come un progetto** (stessa barra 2: File, Agenti, Chat + Progetti abilitati + Impostazioni bot), creazione guidata, manutenzione, memoria con interruttore, trigger a tempo, compiti tra bot, scala a 50.

## Fuori scope

Pipeline (T7). Piattaforme diverse da Claude per l'**esecuzione** dei turni del bot: si scelgono e si salvano, ma girano solo se l'adattatore è verificato (tabella §6.3 della spec bot); le altre restano «da verificare» e disattivate nella UI.

## Dati

Cartella: **`<data>/bots/<slug>/`** (*default, modificabile*: nel prototipo era `~/Cortex/bots/`; tenerla nella cartella dati la rende isolabile con `CORTEX_DATA_DIR`). Dentro: `SOUL.md`, `MEMORY.md`, `bot.json` (schema spec bot §6.1 esteso con `group`, `pinned`, `paused`, `archived`, `memoryMode: "propose" | "auto"`, `disturb: "all" | "urgent" | "digest"`, `dailyBudget: { runs }`, `themeId?`, `triggers: { chat: bool, schedules: [...] }`), `istruzioni/*.md`, `registro/<data>-<runId>.md`, `chats/<chatID>.json` (formato chat di T1), `.history/SOUL/<n>.md` (cronologia locale di SOUL.md). Per progetto: `maxConcurrentBots` in un file Tauri nuovo `project-settings.json` (non in `projects.json`, che è di Swift).

## Rust

- `bots/store.rs`: elenco, crea (da modello o da descrizione → bozza SOUL), duplica (`<slug>-copia`, senza memoria né registro), archivia/ripristina, elimina (cartella nel Cestino di macOS, non `rm`), pausa.
- `bots/runner.rs`: un turno = processo non interattivo con cwd `bots/<slug>/`, SOUL + MEMORY + riassunto di stato, `--mcp-config` con il server **`cortex_*`** interno (stdio, avviato per il solo turno), strumenti di sola lettura sui progetti. Budget e coda per progetto applicati prima di partire.
- `bots/mcp.rs`: `cortex_list_projects`, `cortex_project_status`, `cortex_read_chat`, `cortex_read_session_diff`, `cortex_start_session`, `cortex_open_terminal`, `cortex_send_to_chat`, `cortex_propose`, `cortex_handoff`, `cortex_task_reply`, `cortex_remember`. Ogni chiamata controlla progetto abilitato e modalità (tabella §6.2).
- `bots/schedule.rs`: trigger a tempo con timer (nessun polling), recupero dei trigger persi al risveglio secondo la spec §8.
- `bots/memory.rs`: `cortex_remember` → in «propone» voce in attesa + Attenzione `memoryPending`; in «auto» voce scritta con Annulla. **Default «propone e approvo io»** (*modificabile*). Compattazione proposta oltre 20 KB.
- `bots/soul.rs`: proposta di modifica da chat («d'ora in poi…») come diff; Applica crea una versione in `.history`.
- `tasks/`: compiti tra bot (spec §7), `tasks/<taskID>.json`.

## Frontend

Barra 1: sezione Bot con icone rotonde (fissati, al lavoro, che ti cercano), «Tutti i bot (N)» (ricerca, filtri gruppo/progetto/stato, spillo, «inattivo da 3 settimane: archiviare?»), «+ Nuovo bot» (foglio a passi del prototipo). Barra 2 del bot = componenti di progetto riusati. Impostazioni bot = modulo su `bot.json` + file grezzo. Progetti abilitati: caselle sincronizzate con la sezione Bot della barra 2 del progetto. Coda «Bot contemporanei: N di [– M +] · in coda: K». Tema per cartella bot.

## Criteri di accettazione

1. Matrice modalità × azione (spec §6.2) come test del server `cortex_*` con CLI finto: ogni azione fuori progetto abilitato o oltre la modalità è rifiutata o diventa Attenzione.
2. Turno del bot: argomenti, cwd, MCP config, strumenti in sola lettura (log del finto).
3. Memoria nelle due modalità; SOUL con cronologia e Ripristina; duplica/archivia/elimina (Cestino).
4. Trigger a tempo con orologio finto; budget e coda per progetto.
5. 50 bot fixture: «Tutti i bot» filtra e cerca in < 50 ms; barra 1 mostra solo fissati/attivi/che cercano.
6. Smoke `CORTEX_SMOKE=bot`: crea un bot da modello, lo abilita su un progetto fixture, lancia un giro con il finto, verifica registro e Attenzione.

## Rischi

Sicurezza del server MCP interno (solo stdio, solo per il turno). Bot rumorosi: «quanto può disturbarti», deduplica Attenzioni. Piattaforme non verificate.
