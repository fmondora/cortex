# Round T11 Tauri: riparti da dove eri

Sei sul branch `tauri` del repo `~/wip/personal/cortex`. I round T0–T9 sono fatti, e anche T10a e T10b (vedi `tauri/README.md` e `git log`). Implementa il round **T11**.

Leggi prima, per intero:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T11-ripresa.md` (questo round: stato di partenza accertato, modello, criteri).
3. Il codice citato nella spec (`tauri/src-tauri/src/settings.rs`, `lib.rs` (avvio e `WebviewWindowBuilder`), `data_dir.rs`, `terminal/store.rs`, `tauri/src/state/store.ts`, `state/chats.ts`, `state/files.ts`, `tauri/src/shell/MainPane.tsx`, `Sidebar2.tsx`, `tauri/src/bots/`, `tauri/src/shell/Settings.tsx`). Sola lettura su `Cortex/`, `prototype-ux/`, `docs/`.

Note per questo round:
- Lo stato di partenza nella spec è già accertato sul codice: verificalo e procedi, non reindagare da zero.
- **Non chiudere e non toccare** l'istanza di Francesco già aperta: `src-tauri/target/debug/cortex-tauri` (trova il PID con `ps`), più eventuali `Cortex Tauri.app` e il vite del prototipo sulla porta 5173. Ricostruire il binario di debug va bene (il processo vivo tiene il suo), ma non segnalarlo e non ucciderlo. Per provare: nuova istanza, `CORTEX_DATA_DIR` nuovo in `/tmp`.
- **Passo zero** (sezione 0 di T10a): non puoi verificarlo col CLI vero. Implementa tutto con i ripieghi descritti, rendi ogni scelta commutabile in un punto solo (costanti o impostazione), e scrivi nel README di `tauri/` i sei punti come «da verificare», ciascuno con il comando esatto che Francesco lancerà a mano e cosa deve osservare. Leggi la documentazione di Claude Code solo se è già in locale; nessuna rete.
- La regola che non si negozia: **nessun processo riparte da solo** all'avvio. I test la misurano contando i processi.
- Posizione della finestra: leggila in Rust prima di `WebviewWindowBuilder`. Niente plugin se basta l'API di Tauri; se serve un plugin, motivalo nel README con la licenza.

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
