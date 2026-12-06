# Spec di implementazione Cortex Tauri: regole comuni

*5/12/2026, rev. 1. Valgono per tutti i round T0–T8. Piano: `../piano-tauri.md` rev. 3. Bot: `../spec-bot-v1.md` rev. 2. Riferimento visivo: `prototype-ux/` sul branch `ux-prototipo`.*

## Language (decision of 6 Dec 2026, supersedes every older rule on language)

Cortex is entirely in English: UI text, user-facing and error strings, code identifiers, code comments,
docs, specs, prompts and commit messages. Every new or changed text is written in English. Older Italian
text is translated in round T13 (T13a: UI, strings, comments; T13b: docs and specs). Persisted formats
are NOT renamed: on-disk keys, file names and JSON fields stay as they are, for compatibility with the
real data and the Swift app. Script flags keep working (English aliases may be added, old flags stay).

## Ruoli

- **Francesco** decide. **PM/tester** (Grok Bot) scrive spec e prompt, verifica, riporta.
- **Claude Code** scrive **tutto** il codice dell'app, un round per prompt (`.cortex-prompts/tauri-Tn-*.md`), headless, senza subagent in background.

## Dove vive il codice

- Repo `fmondora/cortex`, branch **`tauri`**, nato da `ux-prototipo` (= `main` `c01e6a5` + il prototipo). Così il prototipo resta come riferimento e gli asset dei temi già copiati sono a portata di mano. `main` non si tocca finché Francesco non decide di unire.
- Codice in **`tauri/`**: `tauri/src/` (React), `tauri/src-tauri/` (Rust). Spec copiate in `docs/impl/`.
- **Non si toccano** `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml` (si possono **leggere** per portare formati e comportamento) né `prototype-ux/` (solo lettura e copia di pezzi).

## Stack fisso

Tauri 2, Rust stabile, React 19, Vite, TypeScript strict, Tailwind 4, lucide-react, Zustand. Test: `cargo test`, vitest + Testing Library. Nessuna dipendenza in più senza motivarla nel README di `tauri/` (nome, versione, perché). Niente rete a runtime (font locali, niente CDN).

## Dati

- Cartella dati: `CORTEX_DATA_DIR` se impostata, altrimenti `$HOME/Library/Application Support/Cortex` (si legge **`$HOME`** dall'ambiente, così i test possono reindirizzarla). Mai `appDataDir()` di Tauri.
- **Fino a T8 la cartella reale è protetta**: senza `CORTEX_DATA_DIR` l'app apre in **sola lettura** (banner chiaro) e non crea né modifica alcun file. Si scrive solo con `CORTEX_DATA_DIR` oppure con `CORTEX_WRITE_REAL_DATA=1`, e comunque mai se l'app Swift o un'altra istanza è viva.
- Formati identici all'app Swift (stessi nomi, chiavi, versioni, date ISO 8601, UUID maiuscoli come li scrive Swift, `sortedKeys` + pretty print). Scritture atomiche (file temporaneo + rename). Un file illeggibile va in backup accanto, mai cancellato.

## Sicurezza (vincoli invariati)

- Mai aprire, leggere, elencare, copiare o testare `~/wip/teamsystem/second-me`, né `~/.claude/projects`. Mai leggere note dei vault o la vera Application Support. Test e prove dal vivo **solo** con fixture in `/tmp` e `CORTEX_DATA_DIR=/tmp/...`.
- Niente `sudo`. Niente chiavi o token: dove serve un valore, `"local"`.
- Non toccare i processi dell'utente (sue sessioni `claude`/`qwen`, Cortex Swift). Si possono **solo osservare** (es. «l'app Swift è aperta?»), mai segnalare o uccidere.
- Niente screenshot a schermo intero; al massimo la sola finestra di prova, solo se il Mac è libero.
- Nei test nessun `claude` vero: CLI finto (`CORTEX_CLAUDE_BIN`).

## IPC

- `invoke` per i comandi, **`Channel`** per stream (chat, PTY, log), **eventi** solo per cambi rari (`projects-changed`, `chats-changed`, `lock-changed`, `attentions-changed`). Niente polling.
- Tipi condivisi: struct Rust con `serde(rename_all = "camelCase")` e i corrispondenti tipi TS in `tauri/src/ipc/types.ts`, scritti a mano e verificati da un test che deserializza gli stessi esempi JSON in Rust e in TS (cartella `tauri/ipc-samples/`).
- Errors: `enum CortexError` serialized as `{ kind, message }`, messages in English, never secrets.

## Verifica standard di ogni round

```sh
cd tauri
npm ci
npm run build            # tsc + vite, esce 0
npm test                 # vitest, esce 0
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cd ..
npm run tauri build -- --debug --no-bundle   # binario in src-tauri/target/debug/
```

Poi la prova **smoke** del round (`CORTEX_SMOKE=…`, finestra nascosta, rapporto JSON su stdout, uscita da sola) con `CORTEX_DATA_DIR=/tmp/cortex-tauri-Tn`. Every round ends with: a commit on the `tauri` branch (message in English), `tauri/README.md` updated, a summary with numbers.

## Interfaccia

All UI text in English (see «Language» above). Aspetto e comportamento come `../piano-tauri.md` §5 e il prototipo. Si possono riprendere componenti del prototipo, ma ripuliti: niente dati finti nel codice dell'app (solo nei test e nelle fixture).
