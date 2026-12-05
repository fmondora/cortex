# T0: scaffold Tauri 2, cartella dati, temi, guscio a due barre

*Spec di implementazione, rev. 1, 5/12/2026. Regole comuni: `00-regole-comuni.md`.*

## Obiettivo

Un'app Tauri 2 che parte, trova la cartella dati giusta senza mai rovinare quella reale, legge `projects.json` dell'app Swift, mostra il **guscio a due barre** (piano §5.1) con i progetti veri della cartella scelta, e applica i **quattro temi** (Chiaro, Scuro, TeamSystem, SacredSpace) con i loro template. È la base su cui T1 mette le chat.

## Fuori scope

Chat (T1), terminale e Sessioni (T2), Attenzioni vere (T3), albero dei file ed editor (T4), bot (T5), mappa agenti (T6), pipeline (T7). Aggiungere o modificare progetti (T1). Spike PTY: spostato in T2. Firma e installazione (T8).

## Struttura dei file

```
tauri/
  package.json  vite.config.ts  tsconfig.json  index.html  README.md
  ipc-samples/            # esempi JSON dei tipi IPC, letti dai test Rust e TS
  src/
    main.tsx  App.tsx
    ipc/{types.ts, client.ts}        # wrapper tipizzati di invoke
    state/store.ts                   # Zustand: boot info, selezione, barra 2, tema
    shell/{Rail.tsx, Sidebar2.tsx, MainPane.tsx, ReadOnlyBanner.tsx, Settings.tsx, ThemePicker.tsx}
    themes/{theme.ts, themes.css, ThemeProvider.tsx, assets…}   # dal prototipo
    test/…                           # vitest
  src-tauri/
    Cargo.toml  tauri.conf.json  build.rs  capabilities/default.json
    src/{main.rs, lib.rs, error.rs, data_dir.rs, instance.rs, projects.rs, settings.rs, themes.rs, smoke.rs}
    tests/{data_dir.rs, projects.rs, instance.rs, settings.rs}
    tests/fixtures/…
```

- `tauri.conf.json`: `productName` **«Cortex Tauri»**, `identifier` **`dev.mondora.cortex.tauri`** (default, modificabile), finestra 1280×820 min 900×600, titolo «Cortex», CSP stretta (niente sorgenti remote), nessun plugin oltre a quelli usati.
- Asset dei temi copiati da `prototype-ux/src/themes/` (token, font woff2 con le licenze OFL, loghi, favicon). Nessun file preso fuori dal repo.

## Rust: moduli e comandi

**`data_dir.rs`**

```rust
pub struct DataDirInfo { path: PathBuf, isolated: bool, writable: bool, readonly_reason: Option<ReadonlyReason> }
pub enum ReadonlyReason { RealDataProtected, OtherInstance { app: String, pid: u32 }, SwiftAppRunning, NotWritable }
```

- `isolated` = `CORTEX_DATA_DIR` impostata (con `~` espanso, percorso normalizzato).
- Senza `CORTEX_DATA_DIR`: `$HOME/Library/Application Support/Cortex`, `writable = false` con `RealDataProtected`, salvo `CORTEX_WRITE_REAL_DATA=1`.
- In ogni caso `writable = false` se l'app Swift è in esecuzione (osservando i processi: eseguibile che termina in `Cortex.app/Contents/MacOS/Cortex`, sola lettura, nessun segnale) **e** la cartella è quella reale, o se un'altra istanza Tauri tiene il lock.
- Se la cartella isolata non esiste, si crea (solo se isolata).

**`instance.rs`**: file `<data>/.instance.lock` `{ "app": "tauri", "pid": 123, "startedAt": "…" }`. Si crea solo se `writable`. Se c'è e il pid è vivo (`kill(pid, 0)`), la nuova istanza va in sola lettura con `OtherInstance`. Se il pid è morto, il file si sostituisce. Si rimuove all'uscita (anche su chiusura finestra).

**`projects.rs`**: porta `Cortex/Models/Project.swift` e `Cortex/Stores/ProjectStore.swift` (leggere la forma esatta della radice del JSON). `Project { id, name, root_path, date_added, theme_id: Option<String> }` + `missing: bool` calcolato (cartella che non esiste). File illeggibile: avviso nel risultato; lo sposta in backup **solo se** `writable` (come Swift), altrimenti lo lascia dov'è.

**`settings.rs`**: file nuovo, solo Tauri, `<data>/tauri-settings.json`:

```json
{ "version": 1, "themeId": "system", "variant": "auto", "sidebar2Collapsed": false, "lastLocation": null }
```

Se non `writable`, le modifiche restano in memoria per la sessione e la UI lo dice una volta.

**`themes.rs`**: temi incorporati `system` (Chiaro/Scuro/come il sistema), `teamsystem`, `sacredspace`, più l'elenco dei JSON in `<data>/Themes/` (solo id e nome in T0, mostrati come «personalizzato, arriva in T3»).

**`smoke.rs`**: con `CORTEX_SMOKE=1` la finestra parte nascosta (`visible: false`), il frontend chiama `smoke_report` dopo il primo render, Rust stampa **una riga JSON** su stdout ed esce con codice 0 (o 1 se il frontend non risponde entro 15 s).

**Comandi `invoke`**

| Comando | Firma | Note |
|---|---|---|
| `boot_info` | `() -> BootInfo { appVersion, dataDir: DataDirInfo, projects: ProjectsLoad, settings: AppSettings, themes: Vec<ThemeMeta> }` | un solo giro all'avvio |
| `list_projects` | `() -> ProjectsLoad { projects: Vec<Project>, warning: Option<String> }` | |
| `set_settings` | `(patch: AppSettingsPatch) -> AppSettings` | `CortexError::ReadOnly` se non scrivibile (la UI tiene il valore in memoria) |
| `smoke_report` | `(report: SmokeReport)` | solo con `CORTEX_SMOKE` |

Nessun evento in T0 (il watcher su `projects.json` arriva in T1).

## Frontend

- **Barra 1** (≈76 px): Attenzioni (0, vuota), In corso (0), **Progetti** (iniziali in un quadrato, nome al passaggio, segno «cartella mancante»), **Bot** (icone rotonde; in T0 sezione vuota con una riga discreta «I bot arrivano più avanti»), Impostazioni in fondo.
- **Barra 2** contestuale al progetto: schede **File · Agenti · Chat** con stati vuoti onesti («arriva in T1/T2/T4»), riga **Tema** in fondo (sola lettura in T0, mostra il tema del progetto o «Come l'app»). **⌘B** la chiude e la riapre (stato salvato in `tauri-settings.json` se scrivibile).
- **Riquadro**: nome e percorso del progetto, stato «cartella mancante» se serve. Senza progetti: stato vuoto arioso.
- **Banner sola lettura** in cima quando `writable = false`, con il motivo in italiano (es. «Dati reali protetti: questa è un'anteprima di Cortex Tauri. Per provare usa CORTEX_DATA_DIR.»; «Cortex (Swift) è aperto: sola lettura»).
- **Impostazioni**: selettore di tema con **schede di anteprima dal vivo** per i quattro temi e la variante (Auto/Chiara/Scura; per SacredSpace Carta/Inversa). Si applica subito a tutta l'interfaccia.
- **Temi**: variabili CSS per tema (colori, font, raggi, spazi, misura di lettura, logo in barra 1, accento), risoluzione progetto → app → `system`; id sconosciuto → `system`. Riprendere `prototype-ux/src/themes/` (themes.css, theme.ts, ThemeUI) ripulito.
- Riapre l'ultimo progetto selezionato (`lastLocation`).

## Criteri di accettazione

1. Verifica standard (00) tutta verde, incluso `npm run tauri build -- --debug --no-bundle`.
2. `cargo test` copre: risoluzione cartella (con e senza `CORTEX_DATA_DIR`, `~`, `$HOME` finto), matrice `writable` (isolata; reale protetta; reale con `CORTEX_WRITE_REAL_DATA=1`; altra istanza viva; pid morto), lock di istanza (crea, rifiuta, sostituisce, rimuove), `projects.json` (fixture scritta come Swift con e senza `themeID`, cartella mancante, file corrotto: avviso, e spostato in backup solo se scrivibile), impostazioni (giro andata/ritorno; rifiuto in sola lettura).
3. vitest copre: risoluzione del tema (progetto > app > system, id sconosciuto), ⌘B, barra 1 con 3 progetti (iniziali quadrate, mancante segnato), banner con i vari motivi.
4. **Smoke isolato**: fixture `/tmp/cortex-tauri-t0/projects.json` con 3 progetti (cartelle in `/tmp/cortex-tauri-t0/progetti/…`, una mancante):

   ```sh
   CORTEX_DATA_DIR=/tmp/cortex-tauri-t0 CORTEX_SMOKE=1 src-tauri/target/debug/cortex-tauri
   ```

   stampa una riga come `{"smoke":"ok","isolated":true,"writable":true,"projects":3,"missing":1,"theme":"system","rendered":true}` ed esce 0 in meno di 15 s; `.instance.lock` è stato creato e rimosso.
5. **Smoke protetto** (finta Application Support, mai la vera): `HOME=/tmp/cortex-tauri-t0-home`, nessun `CORTEX_DATA_DIR`, fixture in `/tmp/cortex-tauri-t0-home/Library/Application Support/Cortex/projects.json`: il rapporto dice `"writable":false,"readonlyReason":"realDataProtected"` e **nessun file** cambia o nasce in quella cartella (confronto dell'elenco e degli mtime prima e dopo).
6. Il bundle JS di T0 sta sotto i 300 kB gzip (valore indicativo; se lo supera, il resoconto spiega perché).

## Rischi

- WKWebView con finestra nascosta potrebbe non far partire il JS: in quel caso finestra minuscola fuori schermo, documentato.
- Rilevare l'app Swift via processi è un'euristica: va solo a favore della prudenza (più sola lettura, mai meno).
- Download di crate e pacchetti npm alla prima build (rete necessaria sul Mac, nessun `sudo`).
