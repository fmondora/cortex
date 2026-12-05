# Cortex Tauri

L'app Cortex rifatta in Tauri 2 (React nel WebView, Rust per file e processi). Spec: `../docs/impl/`
(regole comuni in `00-regole-comuni.md`, un file per round). Piano: `../docs/piano-tauri.md`.

**Stato: round T0** — scaffold, cartella dati protetta, lock di istanza, lettura di `projects.json`
dell'app Swift, guscio a due barre, quattro temi con template. Niente chat, terminale, file, bot
(arrivano da T1 in poi: la UI lo dice negli stati vuoti).

## Comandi

```sh
npm ci
npm run build                                # tsc + vite → dist/
npm test                                     # vitest
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cd ..
npm run tauri build -- --debug --no-bundle   # → src-tauri/target/debug/cortex-tauri
scripts/smoke-t0.sh                          # smoke isolato e protetto (solo /tmp)
```

Per provarla a mano, **sempre** con dati isolati:

```sh
CORTEX_DATA_DIR=/tmp/cortex-prova src-tauri/target/debug/cortex-tauri
```

## Dati

- Cartella: `CORTEX_DATA_DIR` (con `~` espanso, percorso normalizzato; se manca si crea), altrimenti
  `$HOME/Library/Application Support/Cortex` (letto da `$HOME`, mai `appDataDir()`). Una
  `CORTEX_DATA_DIR` che punta alla cartella reale o dentro di essa (anche via symlink, e anche quella
  della home di sistema quando `$HOME` è finto) **non** conta come isolata: resta protetta.
- **La cartella reale è protetta fino a T8**: senza `CORTEX_DATA_DIR` l'app è in sola lettura (banner),
  non crea né modifica alcun file. Si scrive solo con `CORTEX_DATA_DIR` o con
  `CORTEX_WRITE_REAL_DATA=1`, e mai se l'app Swift è aperta (`ps`, sola osservazione) o se un'altra
  istanza viva tiene `.instance.lock`. Con `CORTEX_WRITE_REAL_DATA=1` la cartella reale **non** si crea
  se manca (la crea l'app Swift): in quel caso sola lettura con motivo `notWritable`.
- `.instance.lock`: `{ "app": "tauri", "pid", "startedAt" }`, solo se scrivibile. L'istanza Tauri
  tiene un `flock` esclusivo sul file per tutta la vita: un'altra istanza Tauri viva → sola lettura
  (`otherInstance`), anche se partono insieme; un lock Tauri senza flock è di un'istanza morta e si
  sostituisce (anche se il suo pid è stato riusato). Per un lock di chi non usa `flock` (`app` diverso
  da `tauri`, cioè Swift quando lo scriverà) conta il pid (`kill(pid, 0)`): vivo → sola lettura, morto
  → si sostituisce. Si toglie all'uscita (`RunEvent::Exit`, quindi anche chiudendo la finestra), solo se
  è ancora nostro.
- `projects.json`: formato Swift (`{ projects: [{ dateAdded, id, name, rootPath, themeID? }], version }`).
  UUID e date ISO 8601 (senza frazioni di secondo) validati come farebbe `JSONDecoder`. File illeggibile
  → avviso (che resta per la sessione); spostato in `projects.corrupt-<unix>.json` (`-1`, `-2`… se il
  nome c'è già) **solo se** scrivibile, altrimenti lasciato dov'è.
- `tauri-settings.json` (solo Tauri): `{ version: 1, themeId, variant, sidebar2Collapsed, lastLocation }`,
  con `lastLocation = { kind: "project", id }` o `null`. In sola lettura le modifiche restano in memoria
  e il banner lo dice una volta.
- Scritture: JSON come `JSONEncoder` Swift (`.prettyPrinted` + `.sortedKeys`: chiavi ordinate, `" : "`,
  `/` scritto `\/`), file temporaneo + `rename` (`src-tauri/src/json_io.rs`, modulo in più rispetto
  all'elenco della spec, condiviso dai round successivi).

## IPC

Comandi `boot_info`, `list_projects`, `set_settings`, `smoke_report`. Nessun evento in T0. Tipi Rust con
`serde(rename_all = "camelCase")`, specchio TS in `src/ipc/types.ts` con validatori; gli esempi in
`ipc-samples/` sono letti da `src-tauri/tests/ipc_samples.rs` (andata e ritorno identica) e da
`src/test/ipc.test.ts` (validatori, chiavi esatte). Errori: `{ kind, message }` in italiano.
`BootInfo` ha due campi oltre alla spec: `settingsWarning` e `smoke`.

## Temi

`src/themes/themes.css` e gli asset (font Jost ed EB Garamond woff2 con licenze OFL, loghi, token
TeamSystem e SacredSpace) sono copiati da `prototype-ux/src/themes/`. Incorporati: `system` (Cortex
Chiaro/Scuro), `teamsystem`, `sacredspace`. Risoluzione come `ThemeResolver` Swift: progetto → app →
`system`, saltando gli id che non si sanno disegnare (sconosciuti, o personalizzati prima di T3). La
variante globale (Auto/Chiara/Scura; per SacredSpace Auto/Carta/Inversa) vale per tutti. Il selettore
mostra cinque schede dal vivo: «Come il sistema», Chiaro, Scuro (= `system` + variante), TeamSystem,
SacredSpace. La radice e la barra 1 seguono il tema dell'app; barra 2 e riquadro quello del progetto.
I JSON in `<data>/Themes/` sono solo elencati («personalizzato, arriva in T3»).

## Smoke

`CORTEX_SMOKE=1`: finestra nascosta (`visible(false)`, il JS di WKWebView parte lo stesso: verificato),
il frontend conta nel DOM i quadrati dei progetti e i segni «mancante» e chiama `smoke_report`; Rust
stampa una riga JSON ed esce con 0. Campo in più rispetto alla spec: `lock` (il lock esisteva al
momento del rapporto). Se il frontend non risponde in 15 s: `{"smoke":"timeout",…}` e uscita 1
(verificato con un binario senza frontend incorporato).

## Dipendenze oltre lo stack fisso

| Pacchetto | Versione | Perché |
|---|---|---|
| `chrono` (Rust) | 0.4, solo `std`+`clock` | date ISO 8601: validare `dateAdded` come Swift, scrivere `startedAt` |
| `libc` (Rust) | 0.2 | `kill(pid, 0)` per sapere se il pid del lock è vivo (nessun segnale) |
| `tempfile` (Rust, dev) | 3 | cartelle di test, create solo sotto `/tmp` |
| `@tauri-apps/api` | ^2.13 | `invoke` |
| `@tauri-apps/cli` (dev) | ^2.13 | build locale, niente installazioni globali |
| `@testing-library/react`, `/dom`, `/jest-dom` (dev) | 16 / 10 / 6 | test dei componenti |
| `jsdom` (dev) | ^29 | DOM per vitest |
| `@types/node` (dev) | ^20 | i test leggono `ipc-samples/` con `node:fs` |

Versioni scelte per **Node 20.20** (quello installato): Vite 7, `@vitejs/plugin-react` 5, Vitest 4,
jsdom 29, TypeScript 5.9. Vitest 5 e jsdom 30+ chiedono Node 22.

## Misure T0

- Bundle JS: 259 kB, **82 kB gzip** (soglia 300 kB). CSS 7 kB gzip. Font a parte (~230 kB, locali).
- Smoke isolato: < 1 s.

## Noti

- WKWebView di un binario non impacchettato crea le sue cache in `~/Library/WebKit/cortex-tauri` e
  `~/Library/Caches/cortex-tauri` dell'utente vero (non segue `$HOME`). Non è la cartella dati di
  Cortex, che resta intatta; con il bundle (T8) prenderanno il nome dell'identifier.
- Il tema per progetto si mostra in barra 2 ma non si cambia (da T1, quando si scrive `projects.json`).
- L'app Swift si cerca solo all'avvio (rilevante solo con `CORTEX_WRITE_REAL_DATA=1`); da T1, quando
  si scriverà davvero, va ricontrollata prima di ogni scrittura.
- Da verificare in T1 contro un `JSONEncoder` vero prima di scrivere `projects.json`: come Swift
  scrive gli array vuoti in pretty print e il criterio esatto di `.sortedKeys` (le chiavi di oggi sono
  ASCII e l'ordine coincide). `version: 1.0` si legge in Swift ma non qui: caso teorico.
- Al primo disegno la radice non ha ancora gli attributi del tema (vale il chiaro di `:root`): un
  istante, con il tema scuro si vede un lampo.
