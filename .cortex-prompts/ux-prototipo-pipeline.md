Sei nel repo Cortex (~/wip/personal/cortex), branch `ux-prototipo`, HEAD attuale (dopo `987785f` e il commit del prompt Agenti). Follow-up del prototipo in `prototype-ux/`. Non ricominciare da zero.

Francesco ha corretto le **pipeline**: non sono CI né GitHub Actions. Sono **astrazioni della cooperazione agentica**, come in AIPlanner del Foundry agentico (plugin ai-native / marketplace agentic-foundry). Nel giro Agenti hai modellato le pipeline come workflow `.github/workflows`: **va sostituito**.

Testi dell'interfaccia **in italiano**. Dati **solo finti**. **Non leggere, non elencare e non copiare nulla sotto `~/wip/teamsystem`** (nemmeno il design system: per questo giro non ti serve). Non inventare dettagli «visti» in un repo reale; usa i nomi e il modello descritti sotto.

Regole:
- NON toccare `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml`, `~/Applications`, `~/Library/Application Support/Cortex`.
- NON aprire, elencare, leggere né copiare ~/wip/teamsystem/second-me, né qualsiasi altra cartella sotto ~/wip/teamsystem, né ~/.claude/projects.
- Niente sudo. **Niente subagent, task, review o Playwright/MCP in background.** Tutto inline e sincrono. Non lanciare `playwright`, `npx playwright`, né server MCP.
- Nessuna chiave o token. Un commit sul branch `ux-prototipo`, messaggio in italiano. Non fare push. Non committare `node_modules` né `dist`.
- `npm run build` in `prototype-ux/` deve uscire 0. **Non accendere Vite e non uccidere nulla sulla porta 5173**.

Tieni in vita il resto della mappa Agenti (istruzioni, agenti, comandi, skill, hook, MCP, marketplace, «In esecuzione ora» con chi ha avviato cosa, Ferma, dettaglio agente, coda, Lavori). Togli le GitHub Actions dalla sezione Pipeline. Al massimo, se già c'è un file CI nel mock, un piccolo badge **CI** da qualche parte (opzionale), ma non è una pipeline.

## Che cos'è una pipeline

Una pipeline è un **grafo di passi**. Ogni passo è di un **agente** (agente del progetto, bot, o sotto-agente). Tra i passi:

- frecce di **consegna** (chi legge l'output di chi);
- frecce di **sfida / avversario** (es. AICyberSec o AIGreenOps che mettono in discussione AIPlanner o AIEngineer), visivamente distinte dalle consegne;
- **cancelli (gate)** con un **proprietario** e un **schema**: **HITL**, **HOTL**, **COMMAND**, più controlli **IN** / **ON**;
- una **specifica viva** e un **questions.md**: domande bloccanti, ciascuna con un default;
- un **registro del notaio** (AINotary): voci **incatenate con hash** per ogni passo, «dove siamo», richieste accettate o respinte.

## Come si vede

- Una **lavagna tipo Miro**: nodi e frecce (consegna vs sfida), cancelli visibili, il notaio a lato.
- Sotto (o a fianco), la **linea del tempo del giro in corso**: ogni passo con stato **fatto** / **in corso** / **in attesa del gate** / **bloccato**, e **chi lo sta eseguendo** (bot, chat, utente, orario, altro agente). Clic sul passo o sul «chi» porta alla fonte, come in «In esecuzione ora».
- I cancelli in attesa di Francesco si vedono chiaro (e possono comparire anche in Attenzioni e nella striscia «In esecuzione ora»).

## Esempio da mettere in scena (cortex, ricco)

Pipeline **«Fonderia: portare un progetto su Cloudflare multiutente»**, con un giro in corso:

AIPlanner → cancello validatore → AIEngineer → AIInformationArchitect → AIUxer → AICyberSec → AIAgentOps → AIFinOps, con **AINotary** sempre a lato. Alcuni cancelli **aspettano Francesco**. Almeno una freccia di sfida (es. AICyberSec verso AIEngineer o AIPlanner). Qualche voce già nel registro del notaio (hash finti, «dove siamo», una richiesta accettata e una respinta). questions.md con 2–3 domande bloccanti e i loro default.

Su **gittana**, una pipeline più piccola (pochi passi, un cancello). Su **finance**, nessuna (resta lo stato vuoto già fatto).

I nomi degli agenti del Foundry (AIPlanner, AIEngineer, …) possono comparire come agenti del progetto o come plugin del marketplace «agentic-foundry» / plugin «ai-native»: allinea la mappa e «Usato da», senza stravolgere gli id già esistenti dove possibile.

## Funzione chiave: «Leggi con l'AI»

Un pulsante **«Leggi con l'AI»** (nella mappa Agenti o in cima alle Pipeline). Al clic, un'AI **finta** (nessun backend, nessun scan del disco) «legge» agenti, plugin e script già presenti nel mock di quella cartella, fa l'**inventario** di ciascun agente (ruolo, dati, strumenti, trigger, output) e **deduce** la pipeline di cooperazione tra loro, **senza cambiare gli id esistenti**.

Mostra il risultato come **pipeline proposta**, con **Accetta / Modifica / Scarta**, e un elenco **«Debolezze trovate»**. Accetta la inserisce tra le pipeline del progetto; Scarta la chiude; Modifica può essere un aggiustamento semplice in memoria (nome, un passo in più o in meno) prima di accettare. Su cortex la proposta può assomigliare alla Fonderia (se non è già accettata) o a una variante; su gittana qualcosa di piccolo; su finance, se non c'è niente, un inventario vuoto e un suggerimento, senza inventare una pipeline da zero se non ci sono agenti.

## Look e stato

Tutto in memoria. Aggiorna il README: le pipeline sono cooperazione agentica, non CI; lavagna, cancelli, notaio, questions.md, «Leggi con l'AI», esempio Fonderia. Togli o correggi i riferimenti a `.github/workflows` come pipeline.

## Verifica

`cd prototype-ux && npm run build` esce 0. Committa. Non fare push. Non accendere Vite.

Alla fine riportami: hash del commit; dove si clicca per la lavagna, i cancelli, il notaio, questions.md, «Leggi con l'AI» e Accetta/Modifica/Scarta; come resta «In esecuzione ora»; esito della build; limiti e spigoli.
