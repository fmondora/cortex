# Round T1 Tauri: progetti e chat di progetto

Sei sul branch `tauri` del repo `~/wip/personal/cortex`. T0 è fatto (commit `25b9fd7`, vedi `tauri/README.md`). Implementa il round **T1**: la chat di progetto stabile è la priorità di tutta la migrazione.

Leggi prima, per intero:
1. `docs/impl/00-regole-comuni.md` (regole valide per ogni round).
2. `docs/impl/T1-progetti-chat.md` (questo round: sorgenti Swift da portare, comandi, eventi, UI, CLI finto, criteri di accettazione).
3. Come contesto: `docs/spec-bot-v1.md` §5 (stabilità della chat, diventa test), `docs/piano-tauri.md` §5.2 (UX della chat). Riferimento visivo: `prototype-ux/` (sola lettura). Logica da portare: i file Swift in `Cortex/` e i test in `CortexTests/` elencati nella spec (sola lettura).

Punti lasciati aperti da T0, da chiudere qui:
- Prima di scrivere `projects.json` o i file delle chat, verifica il formato contro Swift vero: scrivi in `/tmp` un piccolo script Swift (`swift /tmp/...swift`, solo con `JSONEncoder` `.prettyPrinted` + `.sortedKeys` + `.iso8601` come fa l'app) che codifica le stesse strutture, e confronta byte per byte (array vuoti, ordine delle chiavi, spazi, date, frazioni di secondo nell'indice). Metti le uscite di riferimento come fixture nei test Rust.
- L'app Swift aperta va ricontrollata **prima di ogni scrittura** (non solo all'avvio): se è aperta, la scrittura non avviene e la UI passa in sola lettura con il banner.

Regole di questo lavoro:
- Codice solo sotto `tauri/`. Non modificare `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml`, `prototype-ux/`, `docs/`.
- **Mai lanciare il `claude` vero** dall'app, dai test o dagli smoke: usa sempre il CLI finto (`CORTEX_CLAUDE_BIN` + `FAKE_CLAUDE_SCENARIO` + `FAKE_CLAUDE_LOG`) come dice la spec. Il binario reale si usa solo quando l'utente apre l'app a mano.
- **Non avviare mai l'app senza `CORTEX_DATA_DIR` in `/tmp/...` o `HOME` finto in `/tmp/...`.** Non leggere né scrivere `~/Library/Application Support/Cortex` reale, né `~/.claude/projects`. Non toccare processi che non hai avviato tu (in particolare le sessioni claude/qwen dell'utente e un'app Cortex Swift eventualmente aperta).
- Fixture solo in `/tmp` o nei test. Niente sudo, niente installazioni globali. Non leggere nulla sotto `~/wip/teamsystem`, nessuna nota di vault, nessuna chiave o token (se serve un valore, usa `local`).
- Non usare subagenti in background, Playwright, browser o server MCP. Lavora in primo piano.
- Esegui la **verifica standard** di `00-regole-comuni.md`, lo smoke T0 (`tauri/scripts/smoke-t0.sh`, deve restare verde) e lo smoke `CORTEX_SMOKE=chat` di T1 (aggiungi `tauri/scripts/smoke-t1.sh`, solo `/tmp`), il benchmark dello streaming della spec, e correggi finché tutto è verde. Se un criterio non si può soddisfare, spiegalo nel README di `tauri/`.
- Aggiorna `tauri/README.md` (stato: round T1, come provare la chat a mano con dati isolati).
- Alla fine fai **un commit** sul branch `tauri` (messaggio in italiano, che cosa e perché). Non fare push. Non committare i file in `.cortex-prompts/`.
- Chiudi con un riassunto: cosa funziona, output degli smoke e del benchmark, criteri di accettazione uno per uno (ok / non ok e perché), scostamenti dalla spec.
