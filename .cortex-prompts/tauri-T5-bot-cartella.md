# Round T5 Tauri

Sei sul branch `tauri` del repo `~/wip/personal/cortex`. I round precedenti sono fatti (vedi `tauri/README.md` e `git log`). Implementa il round **T5**.

Leggi prima, per intero:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T5-bot-cartella.md` (questo round).
3. Contesto: `docs/spec-bot-v1.md` per intero (soprattutto §6–§10), `docs/piano-tauri.md` §5.6. Riferimento visivo: `prototype-ux/` (sola lettura). Formati e logica Swift: `Cortex/` e `CortexTests/` (sola lettura).

Note per questo round:
- Default confermati da Francesco: memoria «propone e approvo io», bot in `<data>/bots/<slug>/`.
- I turni dei bot nei test usano solo il CLI finto; il server MCP interno `cortex_*` è stdio, avviato solo per il turno, e i test lo esercitano direttamente (richieste JSON-RPC) oltre che tramite il CLI finto.
- Le piattaforme diverse da Claude restano selezionabili ma disattivate («da verificare»), salvo adattatori già verificati in T2.
- Eliminare un bot sposta la cartella nel Cestino (in test: una cartella cestino finta in `/tmp`, non il Cestino vero).
- Collega Attenzioni (T3) e registro «in esecuzione» (T3) per proposte, memorie in attesa, giri dei bot.

Regole di questo lavoro (valgono per ogni round):
- Codice solo sotto `tauri/`. Non modificare `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml`, `prototype-ux/`, `docs/` (sola lettura).
- **Mai lanciare il `claude` vero** (né altri agenti reali: codex, qwen, gemini) dall'app, dai test o dagli smoke: usa sempre il CLI finto (`CORTEX_CLAUDE_BIN` + `FAKE_CLAUDE_SCENARIO` + `FAKE_CLAUDE_LOG`) o agenti finti in `/tmp`.
- **Non avviare mai l'app senza `CORTEX_DATA_DIR` in `/tmp/...` o `HOME` finto in `/tmp/...`.** Non leggere né scrivere `~/Library/Application Support/Cortex` reale, né `~/.claude/` (projects, settings, plugins), né file di configurazione utente globali. Non toccare processi che non hai avviato tu (sessioni claude/qwen dell'utente, app Cortex Swift eventualmente aperta).
- Fixture solo in `/tmp` o nei test. Repo git di prova solo in `/tmp`. Niente sudo, niente installazioni globali (dipendenze npm/cargo del progetto vanno bene). Non leggere nulla sotto `~/wip/teamsystem`, nessuna nota di vault, nessuna chiave o token (se serve un valore, usa `local`). Nessuna rete nei test.
- Nuove dipendenze: solo con licenza MIT, Apache-2.0, BSD, ISC, Zlib o simili permissive; elencale nel riassunto con la licenza.
- Non usare subagenti in background, Playwright, browser o server MCP. Lavora in primo piano.
- Esegui la **verifica standard** di `docs/impl/00-regole-comuni.md`, tutti gli smoke esistenti (`tauri/scripts/smoke-*.sh`, devono restare verdi) e quelli nuovi del round (aggiungi `tauri/scripts/smoke-tN.sh`, solo `/tmp`), e correggi finché tutto è verde. Se un criterio non si può soddisfare, spiegalo nel README di `tauri/`.
- Aggiorna `tauri/README.md` (stato del round, come provare a mano con dati isolati).
- Alla fine fai **un commit** sul branch `tauri` (messaggio in italiano, che cosa e perché). Non fare push. Non committare i file in `.cortex-prompts/`.
- Chiudi con un riassunto: cosa funziona, output degli smoke, criteri di accettazione uno per uno (ok / non ok e perché, con il nome del test che lo prova), scostamenti dalla spec, nuove dipendenze con licenza.
