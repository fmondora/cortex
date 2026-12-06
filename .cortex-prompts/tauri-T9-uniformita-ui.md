# Round T9, secondo passaggio: uniformità dell'interfaccia

Sei sul branch `tauri` del repo `~/wip/personal/cortex`. Il primo passaggio di T9 è già committato (`97881a1`: tabelle GFM e origine/luogo degli agenti, verificato, non toccarlo se non serve per compilare). Ora applica **solo** la sezione «3. Uniformità dell'interfaccia» di `docs/impl/T9-correzioni.md`.

Leggi prima, per intero:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T9-correzioni.md` §3 (inventario di partenza, regole, glossario, criteri 7–9). Completa l'inventario sul codice attuale, non buttarlo.
3. I file citati nell'inventario (barra 1, barra 2, riquadro, chat, file, agenti, bot).

Cosa fare:
- Glossario centrale (es. `tauri/src/ui/labels.ts`) e applicazione delle etichette di navigazione da lì.
- Un livello non ripete il padre (in particolare Chat › Chat, File › File, briciole Agenti › Agenti, titolo «Nuova sessione» uguale al tab).
- Stesso ordine dei tab in riquadro e barra 2: Chat · Terminale · File · Agenti (il bot salta Terminale; Impostazioni in coda nel riquadro del bot, senza rinominarla «Impostazioni bot»).
- Sentence case. Nomi unici del glossario.
- Test che fallisce se un'etichetta figlia è uguale al padre o se una voce di navigazione è una stringa fuori dal glossario. Aggiorna i test esistenti che cercano le vecchie etichette, senza indebolirli.
- Inventario «prima» e «dopo» nel README o in `tauri/UI.md`.
- Non rompere tabelle, origine/luogo, smoke T0–T9. Verifica standard + smoke esistenti (aggiungi un controllo allo smoke T9 o a un vitest se il DOM mostra tab e titolo identici).

**Non chiudere e non toccare** l'istanza Release già aperta di Francesco (`Cortex Tauri.app` su `/tmp/cortex-prova`) né processi che non hai avviato tu. Non serve una nuova build Release in questo passaggio, a meno che tu cambi solo il frontend e voglia aggiornare il bundle in `src-tauri/target/release-t9/` (mai quello in uso in `target/release/bundle/`).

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
