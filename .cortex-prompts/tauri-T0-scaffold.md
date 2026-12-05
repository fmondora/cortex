# Round T0 Tauri: scaffold

Sei sul branch `tauri` del repo `~/wip/personal/cortex`. Implementa il round **T0** dell'app Cortex Tauri.

Leggi prima, per intero:
1. `docs/impl/00-regole-comuni.md` (regole valide per ogni round: struttura, stack, dati, sicurezza, IPC, verifica).
2. `docs/impl/T0-scaffold.md` (questo round: obiettivo, fuori scope, comandi, struttura, criteri di accettazione).
3. Come contesto: `docs/piano-tauri.md` §2, §3, §5. Riferimento visivo e temi: `prototype-ux/` (sola lettura; copia i file dei temi/font/loghi da `prototype-ux/src/themes` dove la spec lo chiede). Formati dati Swift: `Cortex/` (sola lettura).

Regole di questo lavoro:
- Scrivi tutto il codice sotto `tauri/`. Non modificare `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml`, `prototype-ux/`, `docs/`.
- Strumenti: `@tauri-apps/cli` come devDependency npm (non installare nulla globalmente, niente sudo, niente `cargo install`). Le dipendenze Rust si scaricano con cargo normalmente.
- **Non avviare mai l'app senza `CORTEX_DATA_DIR` puntato in `/tmp/...` o senza `HOME` finto in `/tmp/...`.** Non leggere né scrivere `~/Library/Application Support/Cortex` reale; i test usano HOME finto. Non toccare processi che non hai avviato tu (in particolare un'app Cortex Swift eventualmente aperta).
- Fixture solo in `/tmp`. Non leggere nulla sotto `~/wip/teamsystem`, nessuna nota di vault, nessuna chiave o token.
- Non usare subagenti in background, Playwright, browser o server MCP. Lavora in primo piano.
- Esegui la **verifica standard** di `00-regole-comuni.md` e gli smoke di T0 (isolato e protetto con HOME finto) e correggi finché sono verdi. Se un criterio non si può soddisfare, spiegalo nel README di `tauri/`.
- Alla fine fai **un commit** sul branch `tauri` (messaggio in italiano, che cosa e perché). Non fare push.
- Chiudi con un riassunto: cosa funziona, output degli smoke, eventuali criteri non soddisfatti.
