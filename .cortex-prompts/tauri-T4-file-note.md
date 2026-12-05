# Round T4 Tauri

Sei sul branch `tauri` del repo `~/wip/personal/cortex`. I round precedenti sono fatti (vedi `tauri/README.md` e `git log`). Implementa il round **T4**.

Leggi prima, per intero:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T4-file-note.md` (questo round).
3. Contesto: `docs/piano-tauri.md` §5.2 (chat: @file, file affiancato) e §5.9. Riferimento visivo: `prototype-ux/` (sola lettura). Formati e logica Swift: `Cortex/` e `CortexTests/` (sola lettura).

Note per questo round:
- In questo round vanno fatti anche **@file nel compositore della chat** (menu dei file del progetto con ⌘P fuzzy, il riferimento finisce nel messaggio come fa l'app Swift o, se Swift non lo fa, come percorso relativo tra backtick) e **l'apertura del file affiancata alla chat** (riquadro diviso ridimensionabile, chiudibile).
- **Chiudi le regole Bash e MCP dei permessi** lasciate aperte in T1 (vedi la sezione del `tauri/README.md` sui punti di sicurezza ereditati da `ChatPermissions.swift`): rendi il confronto delle regole rigoroso (niente prefissi che allargano il permesso, niente metacaratteri di shell `;`, `&&`, `||`, `|`, `$(`, backtick, redirect che fanno passare comandi non consentiti; nomi MCP confrontati esattamente server+strumento), con test per ogni caso. Il **formato** di `chat-permissions.json` resta identico a Swift; cambia solo la semantica del confronto, più stretta. Documenta nel README ogni differenza dall'app Swift, così Francesco può correggere anche lei.
- I bench del primo fotogramma girano con finestra nascosta e dati in `/tmp`.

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
