# Cortex · prototipo UX

Prototipo cliccabile **a dati finti** per ragionare sul look della futura interfaccia.
Niente backend, niente agenti, niente persistenza: lo stato vive in memoria e si azzera ricaricando la pagina.
Note, file, chat e diff sono inventati (nessun file binario: le immagini sono riquadri grigi); `cortex`, `gittana` e `finance` sono solo etichette.

Stack: Vite, React 19, TypeScript, Tailwind CSS 4, lucide-react (lo stesso previsto per la UI Tauri).

## Avvio

```sh
cd prototype-ux
npm install
npm run dev
```

Poi apri <http://localhost:5173> (se la porta è occupata Vite propone la successiva e la stampa nel terminale).

`npm run build` controlla i tipi e produce `dist/`. `npm run preview` serve la build.

## Layout: una colonna o due colonne

Impostazioni → **Layout**. Predefinito **due colonne**; «una colonna» è la sidebar unica di prima, per
confrontare. Lo stato resta solo in memoria. In entrambi il riquadro principale è una cosa sola a tutta
larghezza (salvo lo split file + chat).

**Due colonne**

- **Barra 1, stretta** (stile Slack/Discord): in cima **Attenzioni** con il badge e, sotto, **In corso** con un
  conteggio verde (quante cose girano adesso, in tutti i progetti: apre «In esecuzione ora»); poi due sezioni distinte,
  ciascuna con la sua etichetta piccola:
  - **Progetti**, con le iniziali in un **quadrato** (pallino verde che pulsa se un agente è al lavoro, pallino
    d'accento se c'è un'attenzione); **+** crea un progetto nuovo;
  - **Bot**, con le icone **rotonde**. Non ci sono tutti e 50: solo i **fissati** (spillo), quelli **al lavoro
    adesso** (pallino verde), quelli **con Attenzioni che disturbano** (pallino d'accento) e quello che hai aperto.
    Sotto, **«Tutti (50)»** apre la pagina «Tutti i bot» (il numero è quello vero) e **+ Nuovo bot**.

  In fondo il pulsante della seconda barra e **Impostazioni** (Tema con le schede dal vivo, Layout, Terminale), in un pannellino che si
  chiude con Esc. Clic su un progetto o su un bot: riprende la sua ultima chat; se ci sei già, riapre la seconda barra.
- **Barra 2, contestuale**, si apre e chiude con **⌘B** (o **Ctrl+B**, anche mentre scrivi) o con il pulsante
  in fondo alla barra 1:
  - **progetto**: tre schede **File** (l'albero compatto: stesso filtro, stessa tastiera e stesse cartelle aperte
    della vista File, «Note» in cima; sotto, il collegamento alla vista File a tutta larghezza), **Agenti** (una
    lista breve: **Mappa del sistema**, il riquadro **Bot contemporanei** con la coda, **In esecuzione ora**, gli
    agenti principali, le pipeline con il loro stato (un'icona a porta se un cancello aspetta te), il terminale `zsh` e i Lavori, «Leggi con l'AI», il Marketplace; vedi «Agenti:
    la mappa del sistema agentico»), **Chat** (+ Nuova chat, recenti, Archiviate). La scheda segue ciò che apri: un file
    porta su File, un Lavoro o una pagina di Agenti su Agenti. In fondo, richiudibile, **Bot abilitati** con le caselle (vedi sotto);
  - **bot**: **la stessa barra di un progetto** (vedi «Un bot è una cartella»);
  - **Attenzioni**, **In esecuzione ora** e **Tutti i bot**: niente seconda barra. La lista resta nel riquadro principale, a tutta larghezza.

**Una colonna**: la sidebar di prima, con «In esecuzione ora» sotto Attenzioni (progetti espandibili con Chat, File,
Agenti, Lavori; Impostazioni in fondo, con
l'interruttore Layout). I bot sono gli stessi della barra stretta (fissati, al lavoro, che ti cercano), ciascuno
espandibile come un progetto: Chat, File, Impostazioni bot. Sotto, «Tutti i bot · 50» e «Nuovo bot».

## Un bot è una cartella

Ogni bot ha una cartella finta, `~/Cortex/bots/<nome>/`, e **si apre come un progetto**:

```
~/Cortex/bots/tester/
├── SOUL.md            l'anima, con la Cronologia
├── MEMORY.md          i ricordi, con l'interruttore e «Simula un ricordo»
├── bot.json           la config leggibile (e il Modulo per modificarla)
├── istruzioni/        skill e istruzioni, .md modificabili come le note
└── registro/          un .md per giorno: i giri (era la scheda Attività)
```

La **barra 2 di un bot è la stessa di un progetto**, con gli stessi componenti:

- **File**: lo stesso albero (filtro, tastiera, ⌘P, breadcrumb `bot / Tester / …`, recenti). Clic su un file:
  - `SOUL.md` nell'editor arioso (Lettura / Modifica) con **Cronologia** (sotto);
  - `MEMORY.md`: le voci, l'interruttore «propone / scrive da sola», «Simula un ricordo», Approva / Scarta / Annulla;
  - `istruzioni/*.md`: l'editor delle note, modificabili;
  - `registro/AAAA-MM-GG.md`: in sola lettura, con «Fai un giro adesso» e i collegamenti del giorno (Apri il Lavoro,
    Vedi in Attenzioni);
  - `bot.json`: **Modulo** (predefinito) o **File** (il JSON, che si riscrive da solo quando cambi il modulo).
  Anche lo split «Accanto alla chat» funziona: SOUL.md a destra, la chat del bot a sinistra.
- **Agenti**: in cima **«Cosa c'è nella cartella»** (vedi sotto); poi «Fai un giro adesso», «Simula un ricordo», il
  budget di oggi; poi i giri in corso (anche quelli dal vivo che ha avviato lui) e quelli **in coda**
  (su quale progetto, in che posizione), i **giri recenti** (clic: il file del registro di quel giorno) e i **Lavori
  aperti sui progetti** (clic: il Lavoro, nel suo progetto).
- **Chat**: lo stesso modello leggero dei progetti: riprende l'ultima, «+ Nuova chat» (si riusa se è vuota),
  auto-titolo, al massimo 5 recenti, Archiviate. Il Tester ne ha due, il Revisore una (quella della domanda).
- In fondo: **Progetti abilitati** (le caselle) e la voce **Impostazioni bot**, che apre `bot.json` nel Modulo.

La vecchia pagina del bot (Profilo / Attività / Chat) non c'è più: il Profilo è diventato `SOUL.md` + `MEMORY.md` +
il Modulo, l'Attività è il registro.

### Impostazioni bot (il Modulo di `bot.json`)

Azioni in cima: **Metti in pausa / Riprendi**, **Duplica**, **Archivia / Ripristina**, **Elimina** (conferma rossa:
dice che sparisce la cartella intera). Poi:

- **Quanto può disturbarti**: *tutto*, *solo urgenti*, *riepilogo giornaliero*. Sotto, cosa succede adesso
  («6 Attenzioni aperte, 1 in cima, 5 silenziate») e «Vedi in Attenzioni». Vedi «Attenzioni raggruppate».
- **Budget giornaliero**, in giri, con un costo finto (0,06 € a giro): barra verde, ambra da 80%, rossa a 100%.
  Finito il budget, «Fai un giro adesso» si spegne fino a domani.
  − / + cambia i giri al giorno. **Prove lente** è a 9/10 («quasi finito»), **Sorvegliante delle code** a 10/10
  («budget finito»), **Contatore dei costi** a 18/20.
- **Permesso** (le quattro modalità), **Memoria**, **Trigger**, **Progetti abilitati**, **Piattaforma**.
- **Nome, aspetto e gruppo**, e **Fissato nella barra** (lo stesso spillo di «Tutti i bot»).
- Sui bot fermi da più di 21 giorni, in cima: **«inattivo da 23 giorni (più di 3 settimane): archiviare?»** con
  **Archivia** e **Ignora**. Succede a Inventario della cantina, Scout delle librerie, Rotatore dei log e Curioso del venerdì.

### Cronologia di SOUL.md

**Cronologia · N** nell'intestazione di `SOUL.md` apre un piccolo git: ogni versione ha data, una riga di messaggio e
quante righe cambierebbe. **Guarda** mostra una versione vecchia senza toccare niente; **Ripristina** la rimette
**come versione nuova** («Ripristinata la versione del …»): niente si perde. Il Tester ne ha 3, il Revisore 2, gli
altri 1. Nascono versioni nuove quando:

- applichi una regola dalla chat («Regola dalla chat: «…»»);
- modifichi a mano e torni a «Lettura» (o esci dal file): «Modifica a mano»;
- ripristini.

## Tutti i bot (50)

«Tutti (50)» nella barra 1 (con una colonna, «Tutti i bot») apre l'elenco: **50 bot finti** in cinque gruppi,
**Qualità** (12, con Tester e Revisore), **Documentazione** (10), **Casa** (9), **Ricerca** (10), **Ops** (9).
I testi sono brevi e si ripetono per gruppo: anima, istruzioni e registro vengono da un modello per gruppo.
5 sono in pausa, 5 archiviati, 3 al lavoro (Indicizzatore su cortex, Guardiano dei tipi e Prove lente su gittana).

- **Ricerca** per nome o per cosa fa; filtri per **stato** (Tutti, Attivi, In pausa, Archiviati), **gruppo** e
  **progetto** («può agire su gittana · 7»).
- Ogni riga: icona rotonda, nome, stato («al lavoro», «in pausa», «archiviato»), Attenzioni aperte, «quanto può
  disturbarti» se non è «tutto», cosa fa, dove agisce, il budget di oggi. **Spillo** a destra: fissa o toglie dalla barra 1.
- In cima, **«Fermi da tre settimane · 4»**: il suggerimento di archivio, con Archivia o Ignora.
- Clic su una riga: il bot si apre come un progetto (riprende la sua ultima chat, o ne apre una vuota).

## Bot e progetti: le caselle

Un bot **vede tutti** i progetti e **agisce solo** su quelli spuntati. Un progetto nuovo (il **+** nella barra 1)
parte senza spunte per tutti i bot.

C'è **uno stato solo** (`bot.enabled` nello store) e tre viste della stessa casella, che si aggiornano insieme:

- barra 2 del **bot** → **Progetti abilitati**: una casella per ogni progetto;
- barra 2 del **progetto** → **Bot abilitati**, in fondo e richiudibile: **solo i bot abilitati lì** (cortex 9,
  gittana 7, finance 4), non tutti e 50. Un bot che spegni resta in lista finché non cambi progetto, così lo
  rispunti. **«+ Abilita un altro bot»** cerca tra gli altri e lo spunta;
- il **Modulo** di `bot.json`.

«Fai un giro adesso» e la sveglia leggono le caselle nel momento in cui girano.

## Coda: massimo bot contemporanei

Ogni progetto ha un **massimo di bot contemporanei**, in cima alla scheda **Agenti** della barra 2:
«Bot contemporanei: 2 di [− 2 +]». cortex 3, **gittana 2**, finance 1. Oltre il massimo un bot non parte: va
**in coda**. Su gittana ci sono già due Lavori in corso e **«in coda: 2»** (Cacciatore di flaky, Controllore dei
link), ciascuno con il Lavoro che aspetta e una × per toglierlo.

- **Alza il massimo a 3**: il primo esce subito dalla coda e apre il suo Lavoro (riga «dalla coda» nel registro);
  quando finisce (6 secondi) parte il secondo.
- Un giro o un'approvazione su un progetto pieno finisce in coda («aspetta in coda (3º)» nel registro).
- La coda del bot si vede anche nella sua scheda Agenti («in coda su gittana · 1º»).

## Agenti: la mappa del sistema agentico

Tutto **finto**: nessuna cartella vera viene letta. I percorsi (`~/wip/personal/cortex/.claude/agents/reviewer.md`,
`.mcp.json`, `.cortex/pipelines/fonderia-cloudflare.yml`…) sono scritti nei dati, in `src/agentic.ts`.

**Dove**: barra 2 di un progetto → scheda **Agenti** → **Mappa del sistema** (con una colonna: la voce «Agenti»
del progetto). Si apre a tutta larghezza, con le briciole `cortex › Agenti › …` e **Marketplace** in alto a destra.

### Panoramica: il sistema scoperto

In cima la striscia **In esecuzione ora** (sotto). Poi le schede, ciascuna con il conteggio, i percorsi di origine e
i badge di piattaforma (**Claude**, **Codex**, **Qwen**, **Cursor**). Su cortex c'è anche un piccolo badge **CI**: il
file `.github/workflows/ci.yml` esiste, ma la CI non è una pipeline e non compare tra le pipeline. In alto a destra,
**Leggi con l'AI** (sotto).

- **Istruzioni**: `CLAUDE.md`, `AGENTS.md`, `.cursor/rules/`, e i `CLAUDE.md` annidati;
- **Agenti**: `.claude/agents/*.md`, `.codex/agents/*.toml`, `.qwen/agents/*.md`, più quelli dei plugin installati.
  Clic: il dettaglio. Un pallino verde se sta girando adesso;
- **Comandi** (`.claude/commands/` e plugin), **Skill** (`.claude/skills/` e skill dei plugin), **Hook** (evento,
  matcher, comando, da `.claude/settings.json`);
- **Server MCP** da `.mcp.json`: stato **connesso** / **errore** (`xcode-build`, con il messaggio), clic per gli
  strumenti;
- **Plugin e Marketplace**: i plugin installati, con marketplace di origine, versione e «aggiornamento 1.5.0»;
- **Pipeline · cooperazione agentica**: passi, cancelli, sfide, se c'è il notaio; barra di avanzamento e «aspetta
  te» se un cancello è tuo. In fondo alla scheda, **Leggi con l'AI**.

Le schede con più di 5 voci hanno «Altri N». I dati cambiano per progetto:

- **cortex**: ricco. 5 istruzioni (2 annidate), 6 agenti nel repo (Claude, Codex, Qwen) + `security-auditor` dal
  plugin del team + i 9 agenti del Foundry (`AIPlanner`, `AIEngineer`, `AIInformationArchitect`, `AIUxer`,
  `AICyberSec`, `AIAgentOps`, `AIFinOps`, `AIGreenOps`, `AINotary`) dal plugin **ai-native** del marketplace
  **agentic-foundry**, 4 comandi, 3 skill (+ quelle dei plugin), 4 hook, 3 server MCP (uno in errore), 4 plugin
  installati (uno da aggiornare), 2 pipeline (**Fonderia** e **Review notturna**);
- **gittana**: minimale. Un `CLAUDE.md`, l'agente `ordinatore`, una pipeline piccola (**Lista del rifugio in
  ordine**: tre nodi, un cancello); sotto, «Non trovati in questo repo: Comandi, Skill, Hook, Server MCP»;
- **finance** (e ogni progetto nuovo): **«Nessun sistema agentico trovato»**, con il suggerimento di aggiungere un
  `CLAUDE.md` o un agente in `.claude/agents/`, **Leggi con l'AI** e un collegamento al Marketplace. Nessuna
  pipeline.

### Dettaglio di un agente

Clic su un agente (dalla mappa, dalla barra 2, da «Usato da», da un passo di pipeline, da una chip «avviato da»):

- **Configurazione**: a sinistra i campi del frontmatter (nome, descrizione, modello, strumenti consentiti,
  permessi, memoria); a destra il **file grezzo**, modificabile. I campi si rileggono dal testo mentre scrivi
  (prova a cambiare `model:`). «Modificato a mano · solo in memoria», e **Ripristina**;
- **Provenienza**: file nel repo, oppure «Dal plugin X del marketplace Y» con **Vedi nel Marketplace**;
- **Usato da**: bot, chat, pipeline e altri agenti che lo invocano; ognuno porta lì. Le pipeline si aggiungono da
  sole: un agente che ha un passo (o un cancello, o fa da notaio) in una pipeline la vede in «Usato da», anche se
  la pipeline l'hai appena accettata da «Leggi con l'AI»;
- **Memorie**: le voci con la data e il file da cui vengono, con **ricerca** (evidenzia la parola);
- **Giri recenti**: stato, chi l'ha avviato, durata, quando. I giri dal vivo finiti in questa sessione si aggiungono.

### Marketplace

Dalla scheda «Plugin e Marketplace», da Provenienza o dalla barra 2. A sinistra i marketplace configurati:
**ufficiale**, **team**, **agentic-foundry** (il plugin **ai-native**) e, solo dove il repo ha `.claude-plugin/marketplace.json` (cortex), **locale**. A destra i
plugin, filtrabili **Tutti / Installati / Disponibili**; clic su un plugin per vedere dentro (agenti, skill,
comandi, MCP). **Installa**, **Aggiorna**, **Rimuovi** mostrano un attimo «Installo…» e poi cambiano lo stato in
memoria: un plugin installato compare nella mappa (i suoi agenti tra gli Agenti, le skill tra le Skill). Prova
`browser-finto` su cortex: arriva un quarto server MCP.

### Pipeline: cooperazione agentica, non CI

Una pipeline non è una GitHub Action: è un **grafo di passi**, ognuno di un agente (del progetto, di un plugin, un
bot o un sotto-agente), come in AIPlanner del Foundry agentico. Tra i passi ci sono frecce di **consegna** (chi
legge l'output di chi, linea piena; verde quando è già avvenuta) e di **sfida** (chi mette in discussione chi,
tratteggio rosso con l'etichetta). In mezzo, **cancelli** con un **proprietario** e uno **schema**: **HITL**
(decide una persona), **HOTL** (una persona guarda e può intervenire), **COMMAND** (decide un comando, per esempio
`wrangler deploy --dry-run`). Sui passi, i controlli **IN** (prima di partire) e **ON** (mentre lavora).

**Dove**: scheda «Pipeline» della mappa, o barra 2 → Agenti → Pipeline. La pagina ha:

- **Lavagna**, tipo Miro: nodi e frecce su fondo a puntini, la legenda in alto a destra. Clic su un nodo: il
  riquadro sotto dice chi è, da dove viene (repo, plugin, bot, sotto-agente), cosa riceve e consegna, chi lo
  sfida, chi lo sta eseguendo e, per un cancello, la regola e i pulsanti **Approva** / **Respingi**;
- **il notaio a lato** (AINotary): «**Dove siamo, adesso**» calcolato dallo stato del giro, e il registro con le
  voci **incatenate con hash** (passo, cancello, sfida, richiesta **accettata** o **respinta**, «dove siamo»).
  Ogni voce mostra il suo hash e quello della precedente; le tue decisioni aggiungono voci nuove alla catena.
  Clic su una voce: il nodo sulla lavagna. Senza notaio, un riquadro tratteggiato lo dice;
- **Linea del tempo** del giro in corso: ogni passo con **fatto** / **in corso** / **in attesa del cancello** /
  **bloccato** / **da fare**, **chi lo esegue** (chip: bot, chat, tu da terminale, tu da un cancello, orario, un
  altro agente) e l'orario. Clic sul passo: l'agente o il bot; clic sulla chip: la fonte. I cancelli in attesa
  hanno Approva / Respingi lì. **Ferma** in alto;
- **Specifica viva** (spec.md, chi l'ha aggiornata e quando) e **questions.md**: domande bloccanti, ciascuna col
  suo default e il passo che blocca. **Tieni il default** o scrivi una risposta: il passo si sblocca e il notaio
  lo registra;
- **Ultimi giri**: clic su un giro passato lo ricostruisce sulla lavagna (riuscito, fermato al nodo X, fermato).

Un passo parte quando tutti quelli che gli consegnano sono fatti e nessuna domanda di questions.md lo blocca.
Approvare un cancello lo chiude; respingerlo blocca i passi dopo.

**Esempio, su cortex: «Fonderia: portare un progetto su Cloudflare multiutente»**. AIPlanner → cancello
**Validatore del piano** (HITL, tu, già approvato) → AIEngineer → AIInformationArchitect → AIUxer (**in corso**,
dalla chat «Bozze del manifesto lorem») → **Revisione dei flussi** (HOTL); in parallelo AIEngineer → AICyberSec →
**Sicurezza multiutente** (HITL, **aspetta te**); poi AIAgentOps → **Deploy di prova** (COMMAND) → AIFinOps →
**Budget mensile** (HITL). Due sfide: AICyberSec → AIEngineer («chiave KV condivisa tra utenti») e AIFinOps →
AIPlanner («costo per utente non stimato»). Il notaio ha 10 voci, con una richiesta accettata (un Worker solo) e
una respinta (AIUxer che voleva scrivere `wrangler.toml`). questions.md ha 3 domande: D1 per utente o condiviso
(blocca AIAgentOps), accesso con link o fornitore d'identità (blocca la revisione dei flussi), sottodominio o
percorso. Accanto, la **Review notturna** (un sotto-agente `diff-del-giorno` di orchestrator, test-runner, reviewer,
security-auditor che sfida il reviewer, un cancello HOTL), senza notaio e con tre giri passati.

Su **gittana**: **Lista del rifugio in ordine**: `ordinatore` → **Va bene così?** (HITL, aspetta te) → il bot
**Revisore**, che sfida l'ordinatore («la giacca sparita da «Se piove»»); una domanda in questions.md (peso o
alfabetico). Su **finance**: niente.

**I cancelli che aspettano te** si vedono anche nelle **Attenzioni** («Un cancello aspetta te: …», con **Approva** /
**Respingi**), nella striscia **In esecuzione ora** (una chip ambra «… · aspetta te» che porta al cancello) e nella
barra 2 (l'icona a porta accanto alla pipeline).

### Leggi con l'AI

Il pulsante è in alto nella mappa, nella scheda Pipeline, in cima a ogni pipeline, nella barra 2 (Altro) e nello
stato vuoto. Un'AI **finta** (nessun backend, nessuna lettura del disco) «legge» uno per uno i file del mock di
quella cartella (istruzioni, agenti, plugin, comandi, script degli hook, pipeline), poi mostra:

- l'**inventario** di ogni agente: ruolo, dati che legge, strumenti, chi lo avvia, cosa consegna; clic sul nome:
  il dettaglio;
- la **pipeline proposta**, sulla stessa lavagna, dedotta dagli agenti che ci sono **senza cambiare gli id**;
- le **Debolezze trovate** (per esempio: l'MCP `xcode-build` in errore, doc-writer e traduttore che non ricevono
  consegne, AIGreenOps installato ma mai usato, la Review notturna senza notaio, CLAUDE.md e la memoria
  dell'ordinatore che si contraddicono su gittana).

**Accetta** la mette tra le pipeline del progetto (con l'etichetta «dall'AI») e la apre; **Scarta** la chiude;
**Modifica** permette, in memoria, di cambiare il nome, togliere un passo (le consegne si ricuciono) o
aggiungerne uno in coda, prima di accettare. Su cortex, dato che la Fonderia c'è già, la proposta è **«Dal piano
alla build verde»** (planner → cancello HITL → orchestrator → test-runner → reviewer → cancello COMMAND
`npm run build` → doc-writer → traduttore, con security-auditor che sfida il reviewer e il reviewer che sfida il
planner, e AINotary come notaio). Su gittana, **«Lista in ordine, verificata»** (tre nodi). Su finance, inventario
vuoto e un suggerimento: nessuna pipeline inventata dal nulla.

### In esecuzione ora

In cima alla mappa, e per tutti i progetti nella vista **In esecuzione ora** (barra 1 → **In corso**, o il riquadro
verde in cima alle **Attenzioni**). Ogni cosa in corso ha: cosa è (agente, pipeline, sessione, Lavoro), il passo,
**chi l'ha avviata** (chip: bot, chat, «tu, da terminale», «tu, da un cancello», orario, un altro agente), il
tempo trascorso e la barra. Per una pipeline, il passo è quello in corso, la barra conta i nodi fatti e una chip
ambra dice quale cancello **aspetta te** (clic: il cancello sulla lavagna). Clic sulla riga: il giro (pagina dell'agente o giro della pipeline; la sessione da terminale apre il
terminale; un Lavoro apre il Lavoro). Clic sulla chip: la fonte (il bot, la chat, l'agente). **Ferma**: il giro si
ferma («fermata» nei giri recenti); su un Lavoro lo chiude come scartato.

All'avvio girano (gli agenti **finiscono da soli in 30–60 secondi**; le pipeline restano aperte, perché aspettano i
cancelli):

- cortex: `test-runner` avviato dal bot **Tester** (40 s), `reviewer` dalla chat **«Bozze del manifesto lorem»**
  (50 s), `planner` avviato dall'agente **orchestrator** (34 s), la **Fonderia** avviata da te da terminale (il
  cancello «Sicurezza multiutente» aspetta te); più una **sessione da terminale** (7 minuti) e il Lavoro
  dell'Indicizzatore;
- gittana: **Lista del rifugio in ordine** dalla chat «Lista per il rifugio» (il cancello «Va bene così?» aspetta
  te), più i due Lavori di sempre e **«in coda: 2»**.

Finito, un giro sparisce dalla striscia e resta tra i giri recenti. La CI fallita diventa un'**Attenzione** («CI ·
push su ux-prototipo: fallita», gruppo «Senza bot»): si spegne con **Ricevuto**/**Scarta** o aprendo il giro.
I **Lavori** e la **coda** restano: i Lavori in corso stanno nella striscia, il riquadro **Bot contemporanei**
subito sotto (e nella barra 2).

### Cartella di un bot

Barra 2 di un bot → Agenti → **Cosa c'è nella cartella**: le sue istruzioni (`SOUL.md`, `istruzioni/*.md` come
skill), `MEMORY.md` e `bot.json`, ciò che lui ha in corso adesso, e **cosa usa sui progetti abilitati**: per ogni
progetto spuntato, gli agenti che lo citano (il Tester usa `test-runner` su cortex) e il collegamento alla mappa.
Un bot non ha un sistema suo, identico a quello di cortex.

## Attenzioni raggruppate, e «quanto può disturbarti»

In alto, l'interruttore **Per bot / Per progetto**. Ogni gruppo è una riga richiudibile con il riepilogo:
**«Revisore: 6, 1 urgente»**, «3 da approvare · 2 segnalazioni · 1 domanda in chat». Le righe con qualcosa di
urgente sono già aperte; aprendo una riga si vedono le card di sempre (Approva, Scarta, Ricevuto, «urgente» in rosso).
Per bot, la riga ha anche «disturbo: tutto», che porta al Modulo.

«Quanto può disturbarti» ha un effetto visibile:

- **tutto**: le Attenzioni del bot stanno nei gruppi in cima e contano nel badge (Revisore, Sentinella dei backup,
  Lettore di articoli, Tester);
- **solo urgenti**: in cima solo le urgenti; le altre vanno in fondo, in **«Non disturbano»**, come
  «Controllore dei certificati: 2 non urgenti, silenziate». Il Giardiniere non ha niente di urgente: è tutto lì;
- **riepilogo giornaliero**: niente in cima, una riga sola **«Bibliotecario: 5 novità oggi»** (e Spazzino dei TODO),
  da aprire quando vuoi.

Il badge conta solo quelle in cima: all'avvio 12 (poi 14 con la sveglia del Tester). Prova a mettere il Revisore
su «riepilogo giornaliero»: le sue 6 escono dai gruppi, il badge scende di 6 e il suo pallino sparisce dalla barra.

## Temi

Quattro aspetti più «Come il sistema»: **Chiaro** e **Scuro** (Cortex, quelli di prima), **TeamSystem** e
**SacredSpace**. Un tema non è solo una palette: porta con sé un *template* (caratteri, raggi, spazi, misura di
lettura, maiuscole, logo, movimento) che vale per tutta l'interfaccia, chat e anteprima markdown comprese.

### Come si distinguono

| | Chiaro / Scuro | TeamSystem | SacredSpace |
|---|---|---|---|
| Caratteri | di sistema | Roboto (se installato), altrimenti Helvetica Neue | Jost per interfaccia e titoli, EB Garamond per chat e note (in locale) |
| Colore | carta calda, accento indaco | bianco/ink, accento brand-600 `#3065ab` (scuro: `#63bbe8`), selezione tint-blue | solo inchiostro e carta più tre grigi; l'inchiostro è l'accento |
| Angoli | morbidi | xs 3 · sm 6 · md 10 · lg 16 | vivi, raggio 0 ovunque; tondo resta solo il punto |
| Barra 1 | come il fondo | **blu brand-900** con testo on-brand, simbolo «ts» in cima | carta, simbolo piccolo in cima |
| Firma | — | striscia di marca a otto bande (8 px) in fondo alla finestra | il punto accanto alla voce scelta; maiuscolo abolito |
| Lettura | 720 px | 760 px, corpo 16/24, titoli 700 (32/24/18) | 62 battute, Garamond 1,2 rem / 1,6, titoli Jost 300 |
| Movimento | 180 ms | sotto i 150 ms | 200 ms, solo dissolvenza |

TeamSystem segue anche le regole di contenuto della guida: eyebrow in maiuscolo con 0,08em solo sulle etichette,
niente ombre se non `shadow-card`, testo blu a misura di corpo in `text-accent` e mai in ciano. SacredSpace: niente
colore acceso nemmeno per i bot (gradi d'inchiostro, li distinguono le icone), interruttori con tratto da 2 px e
posizione, campi e pulsanti pieni con tratto da 2 px, fuoco da 3 px d'inchiostro, contrasto del testo ≥ 4,5:1
(pietra su carta 5,3:1, pietra chiara su nero 8,8:1). Con SacredSpace come tema dell'app cambia anche la favicon.

**Variante chiara/scura.** Chiaro e Scuro sono il tema stesso; «Come il sistema» segue macOS. TeamSystem e
SacredSpace hanno una variante: in Impostazioni, sotto le schede, compare **Variante**: Auto (segue il sistema) ·
Chiara · Scura (per SacredSpace: Carta · Inversa, cioè il `[data-theme="inverse"]` del design system). La
variante è una sola, globale, e vale anche dove TeamSystem o SacredSpace sono il tema di un progetto: è lo stesso
modello dell'app Swift, dove `theme-teamsystem.json` ha i colori `light`/`dark` e l'aspetto è uno solo.

### Dove si sceglie

- **Tema dell'app**: **Impostazioni** (barra 1 → ingranaggio in fondo; con una colonna: in fondo alla sidebar).
  Cinque schede che *sono* già il tema: una finestra in miniatura disegnata con le stesse variabili, il simbolo del
  tema e un pulsante d'accento. Clic per scegliere; la scelta ha la spunta, non solo il bordo.
- **Tema di un progetto**: barra 2 del progetto → in fondo, sopra «Bot abilitati», la riga **Tema** (si apre sulle
  schede); oppure vista **File** del progetto, il riquadro **Tema** sotto il titolo. «Come l'app» oppure uno dei
  quattro temi.
- **Tema di una cartella bot**: **Impostazioni bot** (il Modulo di `bot.json`) → sezione **Tema della cartella**,
  subito sotto le azioni; anche dalla barra 2 del bot (riga **Tema**, sopra «Impostazioni bot») e dalla sua vista File.

Come nell'app Swift (`ThemeResolver`): prima il tema del progetto, poi quello dell'app.

**Chi segue cosa.** Il **riquadro principale** e la **barra 2** prendono il tema della cosa aperta (progetto o
cartella bot). La **barra 1** resta sul tema dell'app: elenca tutti i progetti e tutti i bot, non appartiene a
nessuno di loro, e cambiarle colore a ogni clic sarebbe rumore. Lo stesso per la sidebar unica (una colonna), per il
pannello Impostazioni, per ⌘P e per il foglio «Nuovo bot». Attenzioni, «Tutti i bot» e «In esecuzione ora» non
sono di un progetto: usano il tema dell'app. La striscia TeamSystem corre a tutta finestra se TeamSystem è il tema
dell'app, solo sotto il riquadro se è il tema del progetto aperto.

### Nuova nota da template

Vista **File** di un progetto o di una cartella bot → in alto a destra **Nuova nota da template**; nella barra 2,
scheda File, la stessa voce sotto l'albero. Il menu propone prima i template del tema attivo («Per TeamSystem»),
poi gli altri. La nota nasce in `note/…md` e si apre **già in Modifica**, dentro la sua cornice.

- **Nota ariosa** (Chiaro e Scuro): titolo e corpo, niente altro.
- **Nota di progetto · copertina** (TeamSystem): lastra `orb-blue` con il lockup bianco e il titolo che dice la
  conclusione, la linguetta con il nome del progetto in alto a destra (eyebrow su brand-900), corpo con le
  affermazioni in grassetto, «Fonte:» in fondo, striscia di marca.
- **Pagina su carta intestata** (SacredSpace): logo orizzontale in alto a sinistra (ingresso animato una volta,
  statico con «riduci movimento»), testo in Garamond a 62 battute sotto il logo, piede in Jost pietra.

Sono **letture dei design system, non file ufficiali**: SacredSpace descrive carta intestata, biglietto e busta ma
non un template markdown; TeamSystem ha lastre di copertina e stile da board deck ma nessun template di nota. La
cornice resta della sua famiglia (una pagina SacredSpace è SacredSpace anche in un progetto TeamSystem); chiaro o
scuro segue il tema di chi la guarda.

### Da dove arrivano gli asset

Copiati dentro `src/themes/` (a runtime nessun percorso in `~/wip`):

- `src/themes/teamsystem/`, da `~/wip/teamsystem/designsystem/`: `teamsystem-tokens.css` (fonte dei valori, non
  importato: chiede Google Fonts e scrive su `:root`), `assets/teamsystem-logo.svg` (lockup senza `fill`, usato con
  `currentColor`; il simbolo è lo stesso file ritagliato), `assets/orb-blue.jpg` (la lastra di copertina di
  default, solo nella copertina della nota e nel suo francobollo).
- `src/themes/sacredspace/`, da `~/wip/personal/designsystem/`: `tokens/sacredspace-tokens.css` (fonte, non
  importato), `favicon/favicon.svg`, `fonts/web/*.woff2` (Jost 300/400/500/700, EB Garamond 400/500/400 corsivo)
  con `OFL-Jost.txt` e `OFL-EBGaramond.txt`, e da `logo/svg/`: simbolo piccolo, logo orizzontale, le loro versioni
  inverse e l'orizzontale animato (normale e inverso).

I valori stanno in `src/themes/themes.css`; la logica (risoluzione, variante) in `src/themes/theme.ts`; loghi,
schede, selettori e cornici in `src/themes/ThemeUI.tsx`; i template in `src/themes/templates.ts`. Le regole di
template usano `@scope (…) to ([data-look])`: si fermano al primo contenitore con un tema suo, così un progetto
SacredSpace dentro un'app TeamSystem non eredita le maiuscole TeamSystem. Il marchio SacredSpace e i loghi non sono
coperti dalla OFL; il marchio TeamSystem è di TeamSystem.

## Cosa provare

- **Impostazioni**: il tema dell'app (cinque schede dal vivo, vedi «Temi»), dove sta il terminale (nella chat o nella barra).
- **Chat**: Invio invia, ⇧Invio va a capo. La risposta arriva a pezzi, simulata.
  Sali a leggere durante lo streaming: non ti riporta giù, compare «Vai in fondo».
  La prima risposta della chat «Bozze del manifesto lorem» ha la riga «3 strumenti usati».
  Il piè di pagina «cartella: … · sola lettura» apre un piccolo menu.
- **Progetti**: clic sul nome (o sulla freccia, se il progetto è chiuso) riprende l'ultima chat del progetto.
- **Chat recenti e archiviate**: per progetto si vedono al massimo 5 chat recenti; quelle ferme da più di
  4 giorni finiscono in «Archiviate», richiudibile. Cortex ne ha 7, di cui 3 archiviate; finance 1.
  Scrivere in una chat archiviata la riporta tra le recenti.
- **Nuova chat**: «+ Nuova chat» in cima alle chat di ogni progetto, un clic. Il titolo «Nuova chat» si
  sostituisce da solo con le prime parole del primo messaggio. «Domande sul glossario» è già vuota.
- **Lavoro**: diff con Approva e Scarta (e Annulla). Approvare il lavoro di gittana toglie un'attenzione.
- **Bot**: si aprono come i progetti (sopra). Il Tester agisce su cortex e gittana, non su finance.
  Rispondere al Revisore nella sua chat «Ordine della lista attrezzi» toglie la sua attenzione.
- **Sveglia del Tester**: 4 secondi dopo l'avvio (una volta per caricamento) il Tester si sveglia: una riga
  nel registro di oggi (`registro/…md`), il badge sale di due, in Attenzioni arriva il gruppo «Tester: 2, 1 urgente»
  con una proposta su cortex (Approva avvia il Lavoro e ci porta lì, Scarta la chiude) e una segnalazione urgente
  su finance, dove non ha il permesso (Ricevuto o Scarta, nessun Lavoro aperto). Le caselle si rileggono al risveglio: togli cortex o spunta
  finance nei primi 4 secondi e la proposta diventa segnalazione, o viceversa. Ricarica per rivederla.
  Se spegni cortex prima di approvare, Approva si disattiva: la proposta si può solo scartare.
  I Lavori aperti dai bot girano 6 secondi, poi diventano «da rivedere» con un diff finto.
- **Terminale**: finto, accetta `echo …`, `pwd`, `clear`.

## Bot: creare e mantenere

### Creare: il foglio «Nuovo bot» crea la cartella

**+ Nuovo bot**: in fondo ai bot della barra 1, in «Tutti i bot», o con una colonna sotto l'elenco dei bot. Si apre un
foglio da destra, a passi, che si chiude con Esc o con la ×. È rimasto com'era, con due differenze:

- **1 · Nome e aspetto** ha anche il **Gruppo** (Qualità, Documentazione, Casa, Ricerca, Ops): decide le istruzioni
  di partenza in `istruzioni/`;
- **6 · SOUL.md** mostra in fondo l'albero della cartella che verrà creata (`~/Cortex/bots/<nome>/` con SOUL.md,
  MEMORY.md, bot.json, istruzioni/, registro/).

Il resto è uguale: da un modello (**Tester**, **Revisore**, **Documentarista**, **Vuoto**) o **«Descrivilo a
parole»** (una bozza finta, nessun modello chiamato); poi Piattaforma (con la tabella delle capacità: «sì» e «no»
dal README di Cortex, il resto «da verificare»), Permesso e memoria, Progetti abilitati (nessuno spuntato),
Trigger, SOUL.md.

**Crea bot** crea la cartella e **apre il bot come un progetto**, sulla vista File: un riquadro «Cartella creata»
dice cosa c'è dentro, con «Apri SOUL.md», «Impostazioni bot» e «Scrivigli». Il bot nuovo è **fissato** nella barra
1, così lo ritrovi; ha già una versione in Cronologia («Creata con «Nuovo bot»») e una riga nel registro.

### Mantenere

Tutto sta nella cartella: l'anima in `SOUL.md`, la memoria in `MEMORY.md`, il resto nel Modulo di `bot.json`
(vedi sopra). Pausa, duplica, archivia ed elimina sono in cima al Modulo:

- **Metti in pausa**: l'icona si sbiadisce con un piccolo ⏸ nella barra; niente sveglia e «Fai un giro adesso» spento.
  La chat risponde lo stesso.
- **Duplica**: una cartella nuova `<nome>-copia/`, stessa anima, istruzioni, permessi, caselle e trigger; memoria,
  chat e registro ripartono vuoti, la Cronologia parte da «Copiata da …». Si apre subito.
- **Archivia**: esce dalla barra e non gira; lo ritrovi in «Tutti i bot» con il filtro «Archiviati», e lì o nel
  Modulo c'è «Ripristina».
- **Elimina**: sparisce la cartella intera, le sue chat, le Attenzioni aperte e i posti in coda. I Lavori restano.

### Correggere l'anima dalla chat

Nella **Chat** di un bot scrivi qualcosa con **«d'ora in poi …»** (anche «da adesso in poi», «d'ora in avanti»,
«in futuro», all'inizio o in fondo alla frase), es. «d'ora in poi rispondi con tre righe al massimo».
Il bot risponde con una **scheda «Proposta per SOUL.md»**: un diff piccolo nella sezione «Regole dalla chat»
(la prima volta toglie la riga segnaposto e aggiunge la regola, poi aggiunge e basta). **Applica** aggiorna
`SOUL.md` e ne fa **l'ultima versione della Cronologia** («Apri SOUL.md» per vederla); **Scarta** la chiude senza
toccare niente. Se fermi la risposta a metà, la scheda non arriva.

### Memoria: scrive da sola o propone? (da provare)

Domanda aperta, quindi è un interruttore per bot: in `MEMORY.md`, nel Modulo e al passo 3 della creazione:

- **«Memoria: propone e approvo io»** (predefinito): una voce nuova entra **in attesa**, evidenziata, con Approva
  e Scarta; nasce anche un'**Attenzione** («Tester vuole ricordare una cosa») con gli stessi due pulsanti.
- **«Memoria: scrive da sola»**: la voce entra subito, «scritta da sola», con **Annulla**.

Per provarlo: **«Simula un ricordo»** nell'intestazione di `MEMORY.md` o nella scheda Agenti del bot. L'Attenzione
«vuole ricordare una cosa» porta a `MEMORY.md`. Le voci approvate si tolgono con la × al passaggio.

## File (e dove sono finite le Note)

**Scelta: le Note stanno dentro File.** Una nota è un file `.md` del progetto: ha un percorso
(`notes/glossario-lorem.md`, `docs/architettura.md`, `README.md`…) e si apre nello stesso editor arioso di
prima (Lettura / Modifica, 720px). Un solo posto per i contenuti del progetto invece di due elenchi che si
sovrappongono. Perché restino facili da trovare:

- in cima all'albero c'è la cartella intelligente **«Note»**, aperta di default: raccoglie *tutti* i `.md` del
  progetto, ovunque siano, con il titolo della nota e il percorso accanto;
- la voce **File** nella sidebar (una colonna) dice quante note ha il progetto («File · 5 note»); con due
  colonne la cartella «Note» è anche in cima all'albero della scheda File;
- **⌘P** trova una nota anche per titolo, non solo per nome del file.

**Vista File** (voce «File» di ogni progetto):

- albero stile editor: cartelle annidate, `.md`, `.swift`, `.ts`, `.json`, due immagini finte e un file
  grande (`data/registro-semi.json`, «grande · 2,1 MB»). Cortex ha l'albero più ricco; gittana e finance pochi file;
- le cartelle si aprono e chiudono con un'animazione breve; lo stato dell'albero resta quando apri un file e torni;
- **filtro** per nome in cima: restringe l'albero mentre scrivi (cerca anche nei percorsi e nei titoli delle
  note), apre tutte le cartelle che contengono qualcosa e sottolinea dove combacia. Esc lo cancella;
- **Recenti**: i file aperti di recente, come pastiglie sotto il filtro;
- **breadcrumb** in alto a sinistra: ogni cartella è cliccabile e riporta all'albero con il fuoco su di lei.

**Aprire un file** lo mostra a tutta larghezza:

- `.md`: l'editor delle note;
- codice e JSON: sola lettura, numeri di riga, evidenziazione fatta in casa (`src/highlight.ts`, poche
  decine di righe, nessuna libreria);
- immagini: un riquadro grigio con nome e dimensioni, niente download;
- file grande: compare subito, con le prime 300 righe e la lunghezza totale. Nessun caricamento simulato.

**Split accanto alla chat**: «Accanto alla chat» nell'intestazione di un file lo apre a destra dell'ultima
chat del progetto. Nello split: ⤢ lo riapre a tutta larghezza, «Chiudi» torna alla sola chat. La chat resta
montata: aprire o chiudere lo split non interrompe una risposta in arrivo.

**@file nella chat**: nel compositore di una chat di progetto, `@` apre un piccolo elenco dei file (prima i
recenti), filtrato da quello che scrivi. ↑↓ sceglie, Invio o Tab inserisce `@percorso`, Esc chiude. Nel
messaggio inviato `@percorso` diventa un chip: un clic apre il file nello split. Tutto finto, nessun backend.

### Scorciatoie

| Dove | Tasto | Cosa fa |
| --- | --- | --- |
| ovunque | **⌘P** / **Ctrl+P** | apri veloce: ricerca fuzzy sui file del progetto corrente (o dell'ultimo visitato) |
| due colonne | **⌘B** / **Ctrl+B** | apre e chiude la seconda barra |
| apri veloce | ↑ ↓ · Invio · ⌘Invio · Esc | sceglie · apre · apre accanto alla chat · chiude |
| filtro | ↓ · Invio · Esc | entra nell'albero · apre il primo file · cancella |
| albero | ↑ ↓ · Home / Fine | si muove (↑ sulla prima riga torna al filtro) |
| albero | → / ← | apre / chiude la cartella (→ su una cartella aperta entra, ← su un file sale alla cartella) |
| albero | Invio / Spazio | apre il file, o apre/chiude la cartella |

L'albero della scheda File (barra 2) ha la stessa tastiera; le cartelle aperte sono le stesse della vista File.

## Limiti

- Tutto finto e in memoria: layout, caselle, progetti nuovi, bot nuovi, anime, cronologie, memorie, code, budget e
  cartelle aperte si azzerano ricaricando. Le cartelle `~/Cortex/bots/…` non esistono su disco.
- Bot: la piattaforma e la modalità «Approva per me» non cambiano niente nella simulazione (Approva per me si
  comporta come Accetta modifiche, con una riga in più nel registro). Il significato preciso delle quattro modalità
  di Orca è una mia lettura, da verificare. Gli orari dei trigger non fanno partire niente: l'unica sveglia è
  quella della demo, 4 secondi dopo l'avvio. Clic fuori dal foglio «Nuovo bot» lo chiude e perde la bozza.
  I bot nuovi rispondono in chat con due frasi di repertorio.
- 50 bot: anime, istruzioni e registri sono uguali per gruppo; solo Tester e Revisore hanno testi propri. Il
  budget non si azzera a mezzanotte e i 6 secondi dei Lavori valgono anche per quelli usciti dalla coda. I Lavori
  già in corso all'avvio (Indicizzatore, Guardiano dei tipi, Prove lente) non finiscono mai: per vedere la coda
  scorrere bisogna alzare il massimo di gittana.
- `bot.json` si legge, non si scrive a mano: si modifica dal Modulo. `registro/` è in sola lettura.
- «Riepilogo giornaliero» non ha un orario: la riga «N novità oggi» c'è sempre.
- Il suggerimento «archiviare?» usa giorni di inattività scritti nei dati, non calcolati dai giri.
- Un progetto nuovo non ha file né lavori; si può solo chattarci e spuntarlo per i bot.
- Agenti: la mappa è scritta nei dati, non scoperta; i plugin installati non portano hook né istruzioni, e un
  agente modificato a mano non cambia i giri. I giri dal vivo partono solo all'avvio (ricarica per rivederli) e
  «Fai un giro adesso» apre Lavori, non giri di agenti. Lo stato MCP non si ricontrolla.
- Pipeline: i passi «in corso» non finiscono mai da soli (AIUxer resta in corso, quindi il cancello HOTL non
  arriva); un HOTL non passa da solo dopo 30 minuti; un COMMAND non gira davvero. Approvare tutto quello che si può
  sblocca solo i nodi i cui predecessori sono già fatti. Non si avvia un giro nuovo, né di una pipeline accettata
  da «Leggi con l'AI». La lavagna non si trascina: le posizioni sono scritte nei dati, e un passo aggiunto con
  Modifica può finire sotto una freccia di sfida. Gli hash del notaio sono FNV finti, ricalcolati a ogni
  caricamento. «Leggi con l'AI» è una tabella scritta a mano per cortex e gittana; per altri progetti con agenti
  li mette in fila.
- La barra 1 non si riordina e i progetti non si rinominano. Il terminale è uno solo per progetto.
- Con la seconda barra chiusa, le schede di progetti e bot non sono raggiungibili (File con ⌘P o dalla vista File,
  Chat e Lavori dalle Attenzioni o riaprendo con ⌘B).
- Temi: Roboto non è incluso (il design system TeamSystem non distribuisce file e la guida lo carica da Google
  Fonts, che qui non si usa): senza Roboto installato si vede Helvetica Neue, come prevede la guida. Il template
  arriva fin dove arrivano le variabili e alcune regole mirate: dimensioni in px scritte nei componenti restano
  quelle, e qualche raggio arbitrario (`rounded-[…]`) in TeamSystem resta Cortex. Il tema del progetto non si
  applica a ⌘P, al foglio «Nuovo bot» né ai popover che si aprono dalla barra 1. Le schede di anteprima dei temi
  sono disegni semplificati, non schermate. La variante chiara/scura è globale: un progetto non può essere
  «TeamSystem scuro» con l'app «TeamSystem chiaro». Il tema per progetto e la nota da template si perdono
  ricaricando, come tutto il resto. Supporto `@scope`: browser recenti (Safari 17.4, Chrome 118, Firefox 146).
