Sei nel repo Cortex (~/wip/personal/cortex), branch `ux-prototipo`, HEAD `107baad` (o successivo su quel branch). Follow-up del prototipo in `prototype-ux/`. Francesco ha detto: «molto bello. Mi manca ancora un pezzo sui bot. Come si creano e come si mantengono da quel prototipo. Non è ancora chiaro.»

Non ricominciare da zero. Non toccare le schermate che già funzionano (file, chat di progetto, lavori, layout a due barre, caselle bot↔progetto, sveglia), se non per agganciarci creazione e manutenzione dei bot. Testi dell'interfaccia **in italiano**.

Regole:
- NON toccare `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml`, `~/Applications`, `~/Library/Application Support/Cortex`.
- NON aprire, elencare, leggere né copiare ~/wip/teamsystem/second-me né ~/.claude/projects.
- Niente sudo. **Niente subagent, task, review o Playwright/MCP in background.** Tutto inline e sincrono. Non lanciare `playwright`, `npx playwright`, né server MCP.
- Contenuti solo di fantasia. Nessuna chiave o token.
- Un commit sul branch `ux-prototipo`, messaggio in italiano. Non fare push. Non committare `node_modules` né `dist`.
- `npm run build` in `prototype-ux/` deve uscire 0. **Non accendere Vite e non uccidere nulla sulla porta 5173** (c'è già il server del tester).

## 1. Creare un bot

Nella sezione Bot della **sidebar 1**, un pulsante **+** (etichetta chiara, es. «Nuovo bot») apre un flusso di creazione **leggero e arioso** (foglio laterale o procedura a passi, non un modulo denso).

Si parte in uno di questi modi:
- scegliere un **modello**: Tester, Revisore, Documentarista, oppure **Vuoto**;
- oppure **«Descrivilo a parole»**: un'area di testo; all'invio si **genera in finto** una bozza di SOUL.md (testo già pronto, simulato, nessun backend).

Poi i passi:
1. **Nome** e **icona/colore** (scelta semplice).
2. **Piattaforma**: Claude, Codex, Qwen, Grok, con una **piccola tabella di capacità** (cosa è supportato / da verificare), nello spirito della specifica bot: non inventare certezze; le caselle incerte restano «da verificare».
3. **Modalità di permesso**, le quattro di Orca, etichette in italiano: **Chiedi**, **Accetta modifiche**, **Approva per me**, **Accesso completo**. (Oggi il prototipo ha solo Chiedi / Accetta modifiche: va esteso.) Una riga di aiuto per ciascuna.
4. **Progetti abilitati**: checklist di tutti i progetti, **nessuno spuntato** di default, stesso stato già usato dalle caselle bot↔progetto (restano allineate dopo la creazione).
5. **Trigger**: può partire dai **messaggi in chat** e/o da **orari** (es. «ogni giorno alle 9:00»). Si possono aggiungere e togliere più orari.
6. Passo finale: **anteprima di SOUL.md modificabile** e pulsante **«Crea bot»**.

Il bot nuovo compare subito nella sidebar 1 e si apre la sua pagina (Profilo).

## 2. Mantenere un bot (pagina Profilo e oltre)

Nel **Profilo** tutto deve essere **modificabile**, non solo consultabile:
- editor di **SOUL.md** (markdown, interruttore Modifica/Anteprima, arioso, ~720px);
- vista di **MEMORY.md**, con voci (alcune già presenti nel mock);
- elenco **trigger** modificabile (stesso modello della creazione);
- cambio di **piattaforma** e di **modalità di permesso**;
- **caselle dei progetti**, come già ci sono, allineate con il lato progetto.

Azioni, visibili e chiare:
- **Metti in pausa** / **Riprendi**: lo stato «in pausa» si vede nella sidebar (etichetta o icona). Un bot in pausa non fa la sveglia né «Fai un giro adesso» (o lo dice e non parte).
- **Duplica**: crea una copia (nome «… (copia)»), con gli stessi permessi e la stessa anima, e la apre.
- **Archivia**: scompare dalla lista principale, finisce in una sezione «Bot archiviati» (richiudibile, in fondo alla sezione bot o in Impostazioni). Si può ripristinare.
- **Elimina**: conferma di pericolo (dialogo breve, niente nascosto), poi sparisce.

Scheda **Attività**: un **log dei giri** fittizi (all'inizio qualche riga già presente, più quelle di «Fai un giro» e della sveglia): trigger, progetto, esito, durata, eventuale collegamento a un Lavoro o a un'Attenzione.

## 3. Correggere l'anima dalla chat

Nella **chat del bot**, se l'utente scrive qualcosa che inizia o suona come **«d'ora in poi …»**, il bot risponde con una **scheda**: proposta di modifica a SOUL.md, come un **diff** piccolo (prima / dopo, o righe aggiunte/tolte). Pulsanti **Applica** e **Scarta**. Applica aggiorna il SOUL visibile nel Profilo; Scarta chiude la scheda. Tutto finto, in memoria.

## 4. Interruttore sulla memoria (domanda aperta, da far provare)

Per ogni bot, un'impostazione:
- **«Memoria: scrive da sola»**
- **«Memoria: propone e approvo io»** (predefinito più cauto, o comunque visibile e cambiabile).

In modalità **propone**: una nuova voce di memoria compare come **in attesa**, con Approva/Scarta, e nasce anche un'**Attenzione**. In modalità **scrive da sola**: la voce si aggiunge subito, con la possibilità di **Annulla**.

Per poterlo provare: un'azione in Profilo o in Attività, tipo **«Simula un ricordo»**, oppure una riga dopo «Fai un giro adesso», che fa nascere una voce secondo la modalità scelta.

## Look e stato

Stesso look puffoso, chiaro/scuro, transizioni brevi. Tutto in memoria va bene (si azzera al ricaricamento). Aggiorna il README del prototipo (creazione, manutenzione, chat «d'ora in poi», interruttore memoria).

## Verifica

`cd prototype-ux && npm run build` esce 0. Committa. Non fare push. Non accendere Vite.

Alla fine riportami: hash del commit, dove si clicca per creare e per mantenere un bot, come si prova la scheda sul SOUL e l'interruttore della memoria, esito della build, limiti e spigoli.
