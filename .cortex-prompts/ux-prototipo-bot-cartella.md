Sei nel repo Cortex (~/wip/personal/cortex), branch `ux-prototipo`, HEAD attuale (sopra `a500963` / `6ea517d`). Follow-up del prototipo in `prototype-ux/`. Non ricominciare da zero.

Francesco ha deciso: **«i bot sono in una cartella come un progetto. non trovi?»** Un bot si apre come un progetto. In più va mostrato cosa succede con 15, 20 o 50 bot: la barra 1 non può elencarli tutti.

Testi dell'interfaccia **in italiano**. Contenuti solo di fantasia.

Regole:
- NON toccare `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml`, `~/Applications`, `~/Library/Application Support/Cortex`.
- NON aprire, elencare, leggere né copiare ~/wip/teamsystem/second-me né ~/.claude/projects.
- Niente sudo. **Niente subagent, task, review o Playwright/MCP in background.** Tutto inline e sincrono. Non lanciare `playwright`, `npx playwright`, né server MCP.
- Nessuna chiave o token.
- Un commit sul branch `ux-prototipo`, messaggio in italiano. Non fare push. Non committare `node_modules` né `dist`.
- `npm run build` in `prototype-ux/` deve uscire 0. **Non accendere Vite e non uccidere nulla sulla porta 5173** (c'è già il server del tester).

Tieni in vita, adattandoli al nuovo modello: il foglio **«+ Nuovo bot»** (ora, dopo «Crea bot», deve **creare la cartella** del bot e aprirlo come un progetto); la correzione dell'anima dalla chat («d'ora in poi …» → scheda diff Applica/Scarta); l'interruttore della memoria e «Simula un ricordo»; le caselle bot↔progetto allineate; pausa, duplica, archivia, elimina; la sveglia demo del Tester.

## 1. Un bot è una cartella, e si apre come un progetto

Ogni bot ha una **cartella finta**, es. `~/Cortex/bots/<nome>/`, con almeno:
- `SOUL.md`
- `MEMORY.md`
- `istruzioni/` con qualche `.md` (skill / istruzioni)
- `registro/` con i giri come file `.md` (il registro Attività di oggi diventa file in questa cartella)
- un **file di config** leggibile (piattaforma, permessi, trigger, memoria, budget giornaliero, «quanto può disturbarti») **e** un modulo carino per modificarlo

Aprendo un bot, la **sidebar 2 è la stessa di un progetto**:
- **File**: lo stesso albero, filtro, tastiera, Cmd+P, breadcrumb, recenti; clic su un file apre l'editor/lettore già usato per i progetti (SOUL.md e MEMORY.md nell'editor arioso; i `.md` del registro in lettura; il config sia come file sia dal modulo).
- **Agenti**: i giri del bot e le Sessioni/Lavori che ha aperto sui progetti.
- **Chat**: le sue conversazioni, lo stesso modello leggero già usato (riprende l'ultima, «+ Nuova chat», auto-titolo, recenti, Archiviate).
- In più, una sezione **«Progetti abilitati»** con le caselle, sempre allineate al lato progetto.

**Riusa i componenti dei progetti** (albero, editor, chat, lavori). Togli la pagina speciale del bot dove duplica tutto questo (l'attuale Profilo/Attività come destinazione principale). Il modulo di impostazioni resta raggiungibile: clic sul file di config, oppure una voce **«Impostazioni bot»** (in File o in fondo alla sidebar 2). Lì stanno permesso, piattaforma, trigger, memoria, budget, «quanto può disturbarti», e le azioni Metti in pausa / Riprendi, Duplica, Archivia, Elimina.

Su **SOUL.md**, una **Cronologia** finta (come un piccolo git): 2–3 versioni, con data e una riga di messaggio, e **Ripristina**. Se hai già applicato una regola dalla chat, può comparire come ultima versione.

## 2. Scala a ~50 bot

Metti **circa 50 bot finti**, raggruppati (es. **Qualità**, **Documentazione**, **Casa**, **Ricerca**, **Ops**). I due bot già noti (Tester, Revisore) restano, con anima, memoria, caselle e sveglia come ora, nel gruppo che ha più senso (es. Qualità). Gli altri possono avere testi brevi e ripetibili per gruppo: non serve una biografia unica per ciascuno. Alcuni in pausa, alcuni archiviati, alcuni con Attenzioni in sospeso, alcuni «attivi» (un giro in corso o recente).

**Sidebar 1**, due sezioni visivamente distinte:
- **Progetti**: iniziali **quadrate** (come ora).
- **Bot**: icone **rotonde**. Qui **non** elenchi tutti e 50: solo i bot **fissati** (spillo) e quelli **attivi in questo momento** o **con Attenzioni in attesa**. Poi una voce **«Tutti i bot (50)»** (il numero vero) che apre una **pagina elenco**: ricerca, filtro per gruppo, filtro per progetto, stato (attivo / in pausa / archiviato), interruttore per fissare. Da lì si apre il bot come un progetto.

Nella sidebar 2 di un **progetto**, la sezione Bot mostra **solo i bot abilitati su quel progetto** (non tutti e 50).

## 3. Attenzioni raggruppate, e «quanto può disturbarti»

Nella pagina Attenzioni, un **interruttore**: raggruppa **per bot** oppure **per progetto**. Righe di riepilogo richiudibili, tipo **«Revisore: 6, 1 urgente»**. Aprendo la riga si vedono le Attenzioni di quel gruppo.

Per ogni bot, un'impostazione **«Quanto può disturbarti»**:
- **tutto**
- **solo urgenti**
- **riepilogo giornaliero**

Si vede in Impostazioni bot / config, e ha un effetto visibile nel prototipo (es. un bot in «solo urgenti» non fa comparire in cima le Attenzioni non urgenti, o le mette sotto un riepilogo; uno in «riepilogo giornaliero» mostra una riga unica «N novità oggi»). Pochi esempi bastano, purché si capisca cliccando.

## 4. Coda, budget, suggerimento di archivio

- Per ogni **progetto**, un'impostazione **massimo bot contemporanei** (visibile nelle impostazioni del progetto, o in Agenti). Mostra una **coda visibile** su almeno un progetto, es. **«in coda: 2»**, con i bot in attesa.
- Per ogni **bot**, un **budget giornaliero** (giri oppure un costo finto) nel config / Impostazioni. Su qualcuno il budget è quasi esaurito, e si vede.
- Su qualche bot finto, un suggerimento **«inattivo da 3 settimane: archiviare?»** (nella pagina «Tutti i bot» e/o nel suo Profilo/Impostazioni), con azione Archivia o Ignora.

## Look e stato

Stesso look puffoso, chiaro/scuro, transizioni brevi. Tutto in memoria va bene. Aggiorna il README del prototipo (cartella del bot, sidebar 2 uguale al progetto, «Tutti i bot», raggruppamento Attenzioni, coda, budget, cronologia SOUL, cosa è rimasto del foglio di creazione).

## Verifica

`cd prototype-ux && npm run build` esce 0. Committa. Non fare push. Non accendere Vite.

Alla fine riportami: hash del commit; dove si clicca per aprire un bot come un progetto, per vedere i 50, per la cronologia di SOUL, per le Attenzioni raggruppate, per coda e budget; come restano creazione / «d'ora in poi» / memoria; esito della build; limiti e spigoli.
