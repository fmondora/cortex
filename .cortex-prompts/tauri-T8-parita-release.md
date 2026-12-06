# Round T8 Tauri

Sei sul branch `tauri` del repo `~/wip/personal/cortex`. I round precedenti sono fatti (vedi `tauri/README.md` e `git log`). Implementa il round **T8**.

Leggi prima, per intero:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T8-parita-release.md` (questo round).
3. Contesto: `docs/piano-tauri.md` per intero (§1 target, §4 parità). Riferimento visivo: `prototype-ux/` (sola lettura). Formati e logica Swift: `Cortex/` e `CortexTests/` (sola lettura).

Note per questo round:
**Vincoli assoluti di questo round (decisione di Francesco):**
- **NON** migrare, scrivere o modificare i dati veri dell'utente (`~/Library/Application Support/Cortex`). Non leggerli nemmeno.
- **NON** installare l'app, **NON** sostituire né disinstallare l'app Swift, **NON** toccarla se è aperta.
- **NON** fare merge su `main` né cambiare branch diversi da `tauri`.
- L'interruttore «scrivi sui dati reali» (Impostazioni › Dati) si implementa ma resta **spento** e protetto come oggi; nessun test lo accende sulla cartella reale.

Da fare:
- **Checklist di parità** `tauri/PARITA.md`: ogni riga del piano §4 con stato (fatto / parziale / mancante), il test che lo prova o la prova a mano da fare, e i gap.
- **Script di migrazione/passaggio** `tauri/scripts/passaggio-dati.sh` (o comando Rust): controlla che l'app Swift sia chiusa, fa un **backup** completo e datato della cartella dati, verifica l'integrità (lettura di tutti i file con i decoder Tauri), e solo con un flag esplicito abilita la scrittura per l'app Tauri. Testalo **solo su copie fixture in `/tmp`** (cartella dati di prova costruita dai test con chat, progetti, terminali, Sessioni, permessi, anche un file corrotto e un formato legacy pre-v11), incluso il ripristino dal backup. Di default è dry-run.
- **Andata e ritorno con Swift** su fixture `/tmp`: Tauri scrive, i decoder portati da Swift leggono e viceversa; se possibile un piccolo programma Swift in `/tmp` (`swift file.swift`) che decodifica i file scritti da Tauri con le stesse strutture dell'app.
- **Build Release** `npm run tauri build` con firma ad hoc (`signingIdentity: "-"`), bundle `.app` in `src-tauri/target/release/bundle/` (non installarlo). Misura e riporta: dimensione `.app` (< 20 MB), avvio a freddo (< 1 s) e RAM a riposo (< 200 MB) del binario Release con `CORTEX_DATA_DIR` in `/tmp`, streaming e nota 2 MB (dai bench). Numeri veri, stime segnate come tali.
- `tauri/README.md`: sezione «Passaggio ai dati veri» con i passi esatti che Francesco dovrà approvare e lanciare.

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
