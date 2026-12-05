Sei nel repo Cortex (~/wip/personal/cortex), sul branch `ux-prototipo` (partire da HEAD `c01e6a5` o successivo su quel branch). L'utente ha detto «proviamo» a una proposta di interfaccia: vuole un **prototipo cliccabile con dati finti**, da aprire nel browser, per ragionare insieme sul look.

NON è il round di implementazione dell'app. NON toccare `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml`, l'app in `~/Applications`, né `~/Library/Application Support/Cortex`. Crea solo la cartella **`prototype-ux/`** (e questo lavoro). Niente backend, niente Tauri, niente chiamate a `claude` o altri agenti.

Regole:
- NON aprire, elencare, leggere né copiare ~/wip/teamsystem/second-me né ~/.claude/projects.
- Niente sudo. Nessun subagent, task o review in background: in modalità -p tutto va fatto inline e in modo sincrono.
- Nessuna chiave o token reale in file o log.
- I nomi dei progetti mock sono solo etichette: `cortex`, `gittana`, `finance`. Il contenuto delle note, chat e diff è **interamente di fantasia** (lorem / testi inventati). Non copiare note, chat o diff da dischi reali, vault o dal repo Cortex oltre a quello che serve per capire i nomi delle sezioni.
- Un commit sul branch `ux-prototipo`, messaggio in italiano. Non fare push. Non committare `node_modules` né `dist`.
- Alla fine: `npm install` e `npm run build` devono riuscire in `prototype-ux/`. Non lasciare un server di sviluppo acceso (lo avvia il tester).

## Cosa costruire

App Vite + **React 19** + **TypeScript** + **Tailwind CSS 4**, icone **lucide-react**. Stesso stack previsto per la futura UI Tauri, così si potrà riusare. Un'app a pagina singola, stato in memoria (useState/context va bene; niente persistenza).

### Struttura (proposta già concordata, da rispettare)

**Colonna sinistra**, aria, etichette sempre visibili (mai solo l'icona):

- In cima: **Attenzioni**, con badge numerico. Se è la vista attiva, è evidenziata.
- Poi la sezione **PROGETTI**. Tre progetti: `cortex`, `gittana`, `finance`. Ciascuno è **espandibile** e sotto mostra:
  - **Chat** (elenco di alcune chat fittizie)
  - **Note** (elenco di alcune note fittizie)
  - **Lavori** (le ex Sessioni: elenco di 1–2 lavori, uno può essere «in corso» con un **pallino** colorato accanto al progetto e/o al lavoro)
- Poi la sezione **BOT**, con due bot (nomi a piacere, es. Tester e Revisore), ciascuno cliccabile (anche solo uno stato vuoto o una mini-chat finta va bene).
- Interruttore (in fondo alla sidebar o in un angolo discreto) per una domanda ancora aperta: il **terminale** si vede **come scheda dentro la chat** oppure **come voce propria nella sidebar** del progetto (accanto a Chat / Note / Lavori). Il default è «scheda nella chat». Cambiare l'interruttore aggiorna subito la navigazione, con una transizione CSS leggera.

**Riquadro destro:** in ogni momento mostra **UNA sola cosa**, a tutta larghezza, con molta aria intorno. Non una seconda colonna di elenco + dettaglio.

All'avvio apri **l'ultimo posto** (fittizio): una chat del progetto `cortex`.

### Schermate da avere, tutte cliccabili dalla sidebar

1. **Chat** (come Claude Desktop, non come l'app Swift attuale):
   - Compositore che **cresce** con il testo, aria intorno (non un campo di ricerca stretto). **Invio invia**, **⇧Invio va a capo**.
   - All'invio il messaggio dell'utente compare **subito**. Poi parte una **simulazione di streaming a token**, fluida, **senza salti di layout** (l'altezza cresce in modo stabile; si aggiorna solo l'ultimo blocco). Nessun backend: un testo finto già pronto, emesso a pezzi con `requestAnimationFrame` o un timer leggero, circa 60 fps percepiti.
   - In almeno una chat già «svolta» (caricata all'avvio o raggiungibile) ci sono chiamate a strumenti in **una sola riga chiusa**: `▸ 3 strumenti usati` (o simile). Si apre e mostra tre righe fittizie (es. Read, Glob, Edit), senza rumore.
   - Elenco messaggi **ancorato in alto**. Si segue il fondo solo se l'utente era già in fondo; se è salito a leggere, un pulsante discreto «Vai in fondo» e lo streaming non lo riporta giù da solo.
   - Piè di pagina **discreto**, una riga: `cartella: cortex · sola lettura ▾` (il menu può essere solo visivo o cambiare l'etichetta tra «sola lettura» e «modifica» / un worktree finto).
   - Larghezza di lettura circa **720px**, centrata, interlinea generosa.
   - Stato **chat vuota**: titolo accogliente, una riga di aiuto, compositore pronto. Raggiungibile con «Nuova chat» o da una chat senza messaggi.
   - Se l'interruttore terminale è su «scheda nella chat»: nella stessa vista, schede Chat / Terminale. Il terminale è un mock (griglia monospazio, poche righe fittizie, non un PTY vero).

2. **Nota** (lettura/modifica markdown, ariosa): una nota aperta, tipografia di sistema, interlinea comoda, larghezza ~720px. Basta un'area editabile o un toggle Lettura/Modifica con testo markdown finto (titoli, lista, un po' di codice). Niente libreria editor pesante (niente Monaco). Opzionale: un highlight minimale in CSS.

3. **Lavoro**: un lavoro finto con un **diff** piccolo (qualche riga aggiunta/tolta, colori verdi/rossi tenui) e i pulsanti **Approva** e **Scarta**. Cliccare può mostrare uno stato «approvato» / «scartato» locale, senza dialoghi invasivi.

4. **Attenzioni**: elenco di **2** attenzioni fittizie (es. un lavoro pronto da rivedere, un bot che aspetta una risposta). Cliccando si va alla vista collegata (Lavoro o Bot). La voce Attenzioni in sidebar è evidenziata quando la lista è aperta, con badge.

5. **Bot**: almeno una vista semplice (nome, una riga di ruolo, una mini conversazione finta o uno stato vuoto).

### Look

- **Chiaro e scuro** secondo `prefers-color-scheme` (e, se vuoi, un interruttore che lo forza).
- Font di **sistema**, interlinea generosa, tanto spazio bianco (o nero, in scuro). «Puffoso»: niente barre dense, niente badge tecnici tipo `--permission-mode`, transizioni CSS brevi (150–200 ms) su hover, apertura sezioni, cambio vista. Niente jank, niente animazioni invadenti.
- Accessibile: le voci hanno un nome, il contrasto regge in entrambi i temi, il focus da tastiera si vede.

### Dati mock (tutto inventato)

- 3 progetti: cortex, gittana, finance.
- 2 bot.
- 2 attenzioni.
- Qualche chat, nota e lavoro per progetto, abbastanza da rendere la sidebar viva. Un lavoro «in corso» con il pallino.

### Verifica che devi fare tu

- In `prototype-ux/`: `npm install` e `npm run build` escono con codice 0.
- `package.json` ha `dev` e `build`. `README.md` in `prototype-ux/` spiega come avviare (`npm install`, `npm run dev`), l'URL tipico (Vite, porta 5173 o quella che imposti), e che è un prototipo a dati finti.
- Aggiungi `prototype-ux/node_modules/` e `prototype-ux/dist/` al `.gitignore` del repo (se non ci sono già regole equivalenti), senza ignorare il resto di `prototype-ux/`.
- Committa sul branch `ux-prototipo`. Non fare push.

Alla fine riportami: comandi per avviare, porta, cosa è cliccabile, hash del commit, esito di `npm run build`, limiti e scorciatoie di tastiera del compositore.

## Aggiunte (dopo «proviamo», da includere nel prototipo)

1. **Chat leggere, tante per progetto, come Claude Desktop.** Aprire un progetto riprende l'ultima chat. Pulsante **+ Nuova chat** in un clic (va alla chat vuota). Il titolo si genera da solo dal primo messaggio. Nella sidebar, per progetto, si vedono solo le **3–5 chat recenti**. Quelle ferme da alcuni giorni finiscono da sole sotto **Archiviate** (sezione richiudibile). Nel mock: almeno un progetto con 6+ chat, di cui alcune già in Archiviate.

2. **Bot proattivi su TUTTI i progetti.** La pagina di un bot mostra: **SOUL** (personalità e obiettivo, testo breve modificabile in loco o solo lettura), **pianificazione** (es. «ogni mattina alle 8»), **modalità di permesso**, **progetti su cui può agire** (predefinito: tutti e tre). Un **feed di attività** («ha controllato 3 progetti, ha aperto un Lavoro su cortex, ti propone…»). Le sue proposte e i risultati arrivano in **Attenzioni**, con **Approva** e **Scarta**. In demo, almeno un bot **«si sveglia»** dopo pochi secondi e fa comparire una nuova Attenzione (simulato: timer, transizione, il badge si aggiorna). Parti da 2 attenzioni iniziali; la terza arriva dal bot.

## Correzione bot (importante)

Un bot **vede tutti** i progetti, ma **agisce solo** su quelli che Francesco gli ha abilitato. Nella pagina del bot: elenco dei progetti con un **interruttore per ciascuno** (un progetto nuovo è **spento** di default). Nella demo il bot propone o apre Lavori solo sui progetti abilitati; su un progetto non abilitato (es. finance) può scrivere nel feed e in Attenzioni qualcosa come: «ho visto qualcosa su finance ma non ho il permesso: te lo segnalo» — senza aprire un Lavoro lì.
