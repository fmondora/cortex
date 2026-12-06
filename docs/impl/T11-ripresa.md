# T11: riparti da dove eri

*Spec di implementazione, rev. 1, 6/12/2026. Regole comuni: `00-regole-comuni.md`. Dipende da T10a (pausa e tetto dei terminali). Richiesta di Francesco: «una configurazione dei repo aperti etc., così quando riparte si riparte da lì».*

## Obiettivo

Riaprendo Cortex ritrovi tutto com'era: la finestra, il posto in cui eri (progetto, bot o pagina) e, per ogni progetto e bot, il tab, la chat, il file, il terminale e la Sessione che avevi davanti. Riprendere uno stato non avvia nessun processo da solo.

## Stato di partenza (accertato sul codice di T9)

- Si ricorda:
  - l'elenco dei progetti (`projects.json`);
  - `tauri-settings.json` con tema, variante, barra 2 chiusa o aperta e `lastLocation`, che però conosce **solo** `{ kind: "project", id }` (`settings.rs`, `state/store.ts` `initialSelection`);
  - aprendo un progetto, l'ultima chat attiva (`state/chats.ts`);
  - i record dei terminali, senza scrollback: il processo riparte solo aprendo il tab.
- Non si ricorda:
  - bot, Tutti i bot, Attenzioni e In corso come ultimo posto: `Selection` ne ha cinque tipi (`state/store.ts`), `lastLocation` uno solo;
  - per progetto: il tab del riquadro (Chat · Terminale · File · Agenti · Sessione), il tab della barra 2, il file aperto, il file accanto alla chat, il terminale selezionato, la Sessione aperta;
  - dimensione e posizione della finestra, sempre 1280×820 (`lib.rs`, `WebviewWindowBuilder`).
- Se Cortex gira con `CORTEX_DATA_DIR` sotto `/tmp`, tutto si perde al riavvio del Mac. Nessun avviso lo dice.

## Fuori scope

- Scrollback dei terminali: resta senza, come Swift e T2.
- Posizione di scorrimento e cursore dentro chat e file. La chat riapre in fondo, il file in cima. Si può fare dopo.
- Più finestre e spazi di lavoro con nome («profili»).
- Sincronizzare fra Mac diversi.

## Dati

Nuovo file `<data>/tauri-state.json`, separato da `tauri-settings.json`: le impostazioni sono scelte, lo stato cambia di continuo. Scrittura atomica, accorpata (500 ms dall'ultima modifica e alla chiusura), formato come le regole comuni:

```json
{
  "version": 1,
  "window": { "x": 120, "y": 80, "width": 1440, "height": 900, "maximized": false, "fullscreen": false },
  "location": { "kind": "project", "id": "<UUID>" },
  "projects": {
    "<projectID>": {
      "pane": "terminal",
      "sidebarTab": "chat",
      "chatID": "<UUID>",
      "terminalID": "<UUID>",
      "sessionID": "<UUID>",
      "file": "docs/impl/T10a-chat-terminale.md",
      "sideFile": "README.md",
      "liveTerminals": ["<UUID>"]
    }
  },
  "bots": { "<botID>": { "pane": "chat", "sidebarTab": "chat", "chatID": "<UUID>", "file": "SOUL.md" } }
}
```

- `location.kind`: `project | bot | bots | attention | running | none`, cioè gli stessi casi di `Selection`.
- `file` e `sideFile` sono **relativi** alla cartella del progetto o del bot. Mai assoluti, mai fuori dalla cartella (stessi controlli di confine dei file di T4).
- `liveTerminals`: i terminali agente che erano vivi alla chiusura (serve a «Riapri i terminali», sotto).
- **Migrazione:** se `tauri-state.json` manca, `location` viene da `lastLocation` di `tauri-settings.json`. Da lì in poi vince lo stato. `lastLocation` resta letto ma non si aggiorna più (lo dice un commento nel codice). Così una versione precedente di Tauri non si rompe.
- File illeggibile: backup accanto, e si riparte dai predefiniti (regola comune). Chiavi sconosciute ignorate, voci di progetti o bot che non esistono più tolte alla scrittura successiva.
- In sola lettura (cartella dati protetta o non scrivibile) lo stato resta in memoria, come fanno già le impostazioni (`sessionOnly`).

## Ripresa all'avvio

Ogni riferimento si verifica prima di usarlo. Se non regge, si scende al livello sopra **senza finestre d'errore**, con al massimo una riga discreta nel riquadro.

| Salvato | Se non c'è più | Si apre |
|---|---|---|
| progetto o bot in `location` | rimosso | il primo progetto, poi niente (come oggi) |
| `chatID` | cancellata o archiviata | l'ultima chat attiva del progetto; un'archiviata si apre lo stesso se esiste |
| `file` | spostato o cancellato | tab File con l'albero e la riga «`<file>` non c'è più» |
| `terminalID` | record chiuso | tab Terminale con l'elenco |
| `sessionID` | unita o scartata | tab Chat; la Sessione resta nell'elenco con il suo stato |
| `pane: "session"` senza Sessione | — | tab Chat |
| `window` | fuori da ogni schermo (monitor staccato) | centrata sullo schermo principale, con la stessa dimensione ridotta allo schermo |

- **Nessun processo riparte da solo.** I terminali che erano vivi tornano come «in pausa · riavvio» (lo `stopReason` di T10a diventa `restart`), ciascuno con Riapri. Claude riprende con `--resume`, le shell aprono una shell nuova.
- **«Riapri i terminali che erano vivi»**: Impostazioni › Terminale, spento per default. Acceso, all'avvio riparte la lista `liveTerminals`, fino al tetto di T10a e nell'ordine di ultima attività, solo quando si apre quel progetto e non all'avvio dell'app. Quelli oltre il tetto restano in pausa.
- Nessuna chat riparte da sola: un turno interrotto dalla chiusura resta interrotto, come oggi.
- La finestra si apre **già** nella posizione e dimensione salvate, senza saltare: si leggono da Rust prima di `WebviewWindowBuilder`, non dopo dalla UI. Massimizzata e schermo intero si ripristinano.

## Avviso sulla cartella dati

- Impostazioni › Generali mostra il percorso della cartella dati, con «Mostra nel Finder».
- Se il percorso sta sotto `/tmp`, `/private/tmp` o `$TMPDIR`, una riga gialla in Impostazioni e un banner richiudibile al primo avvio di ogni apertura: «Cortex sta usando una cartella temporanea (`<percorso>`): progetti, chat e stato si perdono al riavvio del Mac.» Il banner non compare negli smoke (`CORTEX_SMOKE`).

## IPC

- `load_state() -> AppStateFile`, dentro `BootInfo` per il primo disegno, in un solo giro.
- `update_state(patch: AppStatePatch)`: accorpata lato Rust. La UI la chiama a ogni cambio di selezione, tab, chat, file o terminale. Niente polling.
- La geometria della finestra la salva Rust con gli eventi della finestra (`Moved`, `Resized`, accorpati) e alla chiusura. La UI non la tocca.
- Tipi in `ipc/types.ts` ed esempi in `ipc-samples/`, come da regole.

## Interfaccia

- Nessun elemento nuovo, tranne l'interruttore «Riapri i terminali che erano vivi», la riga sulla cartella dati e il banner `/tmp`.
- Cambiare progetto riporta il riquadro dove l'avevi lasciato **in quel progetto**, non sul tab dell'altro. Questo vale anche senza riavvio, ed è il cambiamento più visibile.
- Etichette dal glossario di T9.

## Criteri di accettazione

1. **Giro completo, test Rust.** Lo stato con tutte le chiavi si scrive e si rilegge identico. Chiavi sconosciute ignorate. File illeggibile → backup e predefiniti. Percorsi assoluti o con `..` in `file` rifiutati.
2. **Migrazione.** Senza `tauri-state.json` e con `lastLocation` impostato, la `location` iniziale è quel progetto. Dopo la prima scrittura c'è lo stato, e `tauri-settings.json` non è stato riscritto per questo.
3. **Ripresa per progetto, vitest.** Progetto A su Terminale con il terminale T, progetto B su File con il file F. Passare da A a B e tornare riporta T e F. Lo stesso dopo un «riavvio» (nuovo store con lo stato salvato).
4. **Ricadute.** Per ogni riga della tabella «se non c'è più», un test: nessuna finestra d'errore, si apre il livello giusto, al massimo una riga.
5. **Nessun processo all'avvio.** Con due terminali in `liveTerminals` e l'interruttore spento: zero processi PTY dopo l'avvio e dopo l'apertura del progetto, e i due terminali sono «in pausa · riavvio». Con l'interruttore acceso e il tetto = 1: all'apertura del progetto parte un solo processo, quello con l'ultima attività più recente, e Claude con `--resume <id>` (argv del finto).
6. **Finestra.** La geometria salvata si applica prima di mostrare la finestra (test della funzione che sceglie la geometria). Uno schermo che non c'è più → finestra centrata sul principale, dimensione ridotta allo schermo. Massimizzata → massimizzata.
7. **Cartella temporanea.** Con `CORTEX_DATA_DIR=/tmp/...` la riga in Impostazioni c'è sempre. Il banner c'è fuori dagli smoke e manca con `CORTEX_SMOKE`.
8. **Smoke `CORTEX_SMOKE=restore`**, due avvii con lo stesso `CORTEX_DATA_DIR` in `/tmp`.
   - Il primo seleziona un progetto fixture, apre File su un file, apre un terminale `/bin/sh` e lo lascia vivo, sposta e ridimensiona la finestra, poi esce.
   - Il secondo stampa `{"smoke":"ok","location":"project","pane":"files","file":true,"terminalsLive":0,"terminalsPaused":1,"windowRestored":true}` ed esce con 0.
9. Gli smoke T0–T10b restano verdi. Verifica standard di `00-regole-comuni.md`.

## Rischi

- **Troppe scritture**: ogni clic cambia lo stato. Le scritture si accorpano in Rust, e un test conta al massimo una scrittura per raffica di 50 cambi in 200 ms.
- **Riferimenti scaduti** che aprono cose sbagliate. Ogni riferimento si verifica, e la tabella delle ricadute è il contratto.
- **Finestra fuori schermo** con più monitor: si confronta con gli schermi attuali da Rust prima di mostrarla.
- **Riaprire processi per sbaglio**: è il punto che non si negozia. I test lo misurano contando i processi, non leggendo il codice.

## Release e processi

Come T9 e T10a: non chiudere l'istanza Release di Francesco e non toccarne i processi. Se il bundle è in uso, costruisci in `src-tauri/target/release-t11/`.
