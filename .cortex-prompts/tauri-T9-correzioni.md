# Round T9 Tauri: tabelle Markdown e origine degli agenti

Sei sul branch `tauri` del repo `~/wip/personal/cortex`. I round T0–T8 sono fatti (vedi `tauri/README.md` e `git log`). Implementa il round **T9**: due correzioni, nessuna funzione nuova.

Leggi prima, per intero:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T9-correzioni.md` (questo round: cause già accertate, modello, criteri).
3. Il codice citato nella spec (`tauri/src/chat/blocks.ts`, `Markdown.tsx`, `tauri/src/files/live.ts`, `tauri/src/agentic/AgenticPane.tsx`, `tauri/src-tauri/src/agentic/scan.rs`, `plugins.rs`, `tauri/src-tauri/src/pipeline/run.rs` `agent_definitions`, `infer.rs`). Sola lettura su `Cortex/`, `prototype-ux/`, `docs/`.

Note per questo round:
- La causa è già nel testo della spec: non reindagare da zero, verifica e corri. Se trovi un terzo punto dello stesso tipo (un altro renderer senza tabelle, un altro filtro `plugin.is_none()` / `p.local` usato come «remoto»), correggilo e documentalo.
- Per la cache dei plugin di Claude Code: scopri il percorso documentato o usato dagli installati (tipicamente sotto `$HOME/.claude/plugins`). Leggi **solo** quella cache, mai `~/.claude/projects` né altri file utente. Nei test e negli smoke usa esclusivamente un `HOME` finto in `/tmp`, con la fixture della spec. Nessuna rete.
- **Non chiudere e non toccare** l'istanza Release già aperta di Francesco (`Cortex Tauri.app`, PID che trovi con `ps`, dati in `/tmp/cortex-prova`) né altri processi che non hai avviato tu (sessioni claude/qwen, tmux hridaya, caffeinate suoi, app Swift). Se `npm run tauri build` non può sovrascrivere il bundle in uso, costruisci in un'altra cartella (es. `src-tauri/target/release-t9/`) e indica il percorso nel README. Per provarla: nuova istanza, `CORTEX_DATA_DIR` nuovo in `/tmp`.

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

## Aggiunta (t89u), secondo passaggio se il primo è già partito

Leggi anche la sezione «3. Uniformità dell'interfaccia» di `docs/impl/T9-correzioni.md` (inventario di partenza già fatto sul codice di T8: completalo, non buttarlo). Applicane le regole e i criteri 7–9. Se stai ancora sul primo passaggio (tabelle + origine), finisci quello, verifica, committa come richiesto, e lascia il secondo passaggio a un run successivo sul working tree pulito. Se invece stai già leggendo questo testo all'inizio, fai tutto T9 in un solo commit.
