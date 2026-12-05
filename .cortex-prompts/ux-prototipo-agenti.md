Sei nel repo Cortex (~/wip/personal/cortex), branch `ux-prototipo`, HEAD attuale (sopra `d1e25d5` / `de8befb`). Follow-up del prototipo in `prototype-ux/`. Non ricominciare da zero.

Francesco ha detto: «mi manca ancora la parte di agenti. Vorrei che il sistema fosse in grado di vedere il sistema agentico in quella folder o repository, e anche le pipeline. Mi piacerebbe vedere se ce ne sono in esecuzione, anche chi le sta eseguendo (bot/chat/altro). Degli agenti mi piacerebbe esplorare la loro configurazione, le loro memorie, i loro marketplace.»

Rifai la sezione **Agenti** di un **progetto** (e, in modo coerente, della cartella di un **bot**) perché diventi una **mappa del sistema agentico trovato in quella cartella/repo**. Tutto è **dati finti**: non scansionare, non aprire e non elencare cartelle vere dell'utente (niente `~/wip`, niente `second-me`, niente `.claude` o `.cursor` reali sul disco). I percorsi mostrati sono mock, tipo `~/wip/personal/cortex/.claude/agents/reviewer.md`.

Testi dell'interfaccia **in italiano**. Stesso look puffoso.

Regole:
- NON toccare `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml`, `~/Applications`, `~/Library/Application Support/Cortex`.
- NON aprire, elencare, leggere né copiare ~/wip/teamsystem/second-me né ~/.claude/projects né altre cartelle utente «vere» da cui prendere dati.
- Niente sudo. **Niente subagent, task, review o Playwright/MCP in background.** Tutto inline e sincrono. Non lanciare `playwright`, `npx playwright`, né server MCP.
- Nessuna chiave o token.
- Un commit sul branch `ux-prototipo`, messaggio in italiano. Non fare push. Non committare `node_modules` né `dist`.
- `npm run build` in `prototype-ux/` deve uscire 0. **Non accendere Vite e non uccidere nulla sulla porta 5173**.

Tieni in vita tutto il resto: file, chat, bot-come-cartelle, «Tutti i bot», creazione, «d'ora in poi», memoria, caselle, coda «Bot contemporanei», budget, sveglia del Tester, Attenzioni raggruppate. I Lavori e la coda restano, integrati in «In esecuzione ora» (non farli sparire).

## 1. Panoramica: il sistema scoperto

La vista principale di **Agenti** (pannello pieno a destra, non solo la lista stretta della barra 2) è una panoramica a **schede raggruppate**, ciascuna con un **conteggio** e i **percorsi di origine**:

- **Istruzioni**: CLAUDE.md, AGENTS.md, `.cursor/rules`, CLAUDE.md annidati
- **Agenti**: `.claude/agents/*.md`, e equivalenti Codex/Qwen se ci sono
- **Comandi**: `.claude/commands`
- **Skill**: `.claude/skills`, skill dei plugin
- **Hook**: hook in settings.json
- **Server MCP**: da `.mcp.json` (o equivalente), con elenco strumenti e stato **connesso** / **errore**
- **Plugin e Marketplace**: `.claude-plugin/marketplace.json`, plugin installati con origine del marketplace, versione, eventuale aggiornamento disponibile
- **Pipeline**

Mostra **badge per piattaforma** (Claude, Codex, Qwen, Cursor) dove ha senso.

I dati finti **variano per progetto**:
- **cortex**: ricco (un po' di tutto: più agenti, skill, hook, 2–3 server MCP di cui uno in errore, marketplace, pipeline).
- **gittana**: minimale (poche istruzioni, un agente o due, forse una pipeline).
- **finance** (o un terzo): **niente** → stato vuoto arioso: **«Nessun sistema agentico trovato»** e un suggerimento breve (es. «Aggiungi un CLAUDE.md o un agente in `.claude/agents`»).

Nella **barra 2**, la scheda Agenti può restare una lista breve (in esecuzione, voci principali) che apre il dettaglio a destra. Non affollarla con tutte le schede.

Per la **cartella di un bot**: mostra ciò che «si trova» lì (istruzioni del bot, eventuali skill in `istruzioni/`, ecc.) più, se utile, un richiamo a ciò che il bot sta usando sui progetti abilitati. Non inventare un secondo sistema identico a cortex per ogni bot.

## 2. Dettaglio di un agente

Clic su un **agente** → una pagina con:

- **Configurazione**: frontmatter (nome, descrizione, modello, strumenti consentiti, permessi); il **file grezzo** a fianco, **modificabile** (in memoria va bene).
- **Memorie**: i suoi file di memoria / voci di memoria di progetto, con date, **ricercabili**.
- **Provenienza**: file nel repo, oppure plugin X dal marketplace Y, con collegamento alla vista marketplace.
- **Usato da**: quali bot, chat o pipeline lo invocano.
- **Giri recenti**.

## 3. Esploratore Marketplace

Una vista **Marketplace**:

- elenco dei marketplace configurati (finti: **ufficiale**, **team**, **locale**);
- si sfogliano i **plugin** (dentro: agenti, skill, comandi, MCP);
- distinti **installati** e **disponibili**;
- pulsanti **Installa**, **Aggiorna**, **Rimuovi** (finti, aggiornano lo stato in memoria).

Raggiungibile dalla scheda «Plugin e Marketplace» e da Provenienza di un agente.

## 4. Pipeline

Elenco delle pipeline del repo, fittizie:

- alcune **GitHub Actions** (percorsi tipo `.github/workflows/*.yml`);
- alcune **pipeline Cortex** (es. «review notturna»).

Per ciascuna: elenco o piccolo grafo degli **passi**, **ultimi giri**, stato (**in esecuzione** con avanzamento visibile, **riuscita**, **fallita**). Clic apre il dettaglio del giro o della pipeline.

## 5. In esecuzione ora

In **cima** alla vista Agenti, una striscia evidente **«In esecuzione ora»**: ogni cosa in corso (giro di un agente, pipeline, sessione/Lavoro) con **chi l'ha avviata**:

- un **bot** (icona + nome),
- una **chat** (quale chat),
- **utente da terminale**,
- **orario / trigger**,
- **push / CI**,
- **un altro agente**.

Tempo trascorso. Il clic porta alla fonte (bot, chat, terminale, giro di pipeline). Pulsante **Ferma** (finto).

Un indicatore **globale** anche in **Attenzioni** e/o un pallino/conteggio nella **sidebar 1**, che porta alla stessa idea: c'è qualcosa in corso, e si vede chi.

Metti **qualche elemento in esecuzione** che **avanza e termina in circa 30–60 secondi** (almeno uno avviato da un bot, uno da una chat, uno da CI o trigger, se possibile). Dopo il termine, lo stato diventa riuscita/fallita e sparisce dalla striscia (può restare nei giri recenti). Tieni anche i Lavori e la coda già presenti («Bot contemporanei», «in coda: 2» su gittana), integrati in questa striscia o subito sotto, non cancellati.

## Look e stato

Tutto in memoria. Aggiorna il README del prototipo (scoperta, dettaglio agente, marketplace, pipeline, «In esecuzione ora», dati finti per progetto, stato vuoto).

## Verifica

`cd prototype-ux && npm run build` esce 0. Committa. Non fare push. Non accendere Vite.

Alla fine riportami: hash del commit; dove si clicca per la mappa, un agente, il marketplace, una pipeline, «In esecuzione ora» e Ferma; come restano coda e il resto; esito della build; limiti e spigoli.
