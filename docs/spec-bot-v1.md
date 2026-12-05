# Cortex: specifica di implementazione "Bot v1"

*Bozza da rivedere con Francesco. 30/11/2026, rev. 2. Base di partenza: HEAD `11cf941` (round 10, terminale SwiftTerm).*

> **Rev. 2.** Prima si stabilizzano le chat di progetto (insieme alla navigazione e al fix del renderer), poi si fanno i bot (§5, §13). La piattaforma del bot si sceglie per ogni bot (§6.3). Le domande già decise sono state tolte da §14.

---

## 1. Obiettivo

Cortex passa da "un'app per progetto" a **due livelli**:

1. **Progetto.** È il posto dove lavori dal vivo. Contiene la Knowledge, **tante chat** (ognuna con la sua storia), i terminali e le Sessioni (worktree, diff, poi Approva o Scarta).
2. **Bot.** Vivono a livello di app, come i bot di Orca. Ogni bot ha la sua anima (`SOUL.md`) e la sua memoria (`MEMORY.md`) e vede tutti i progetti con i loro agenti. Agisce però solo sui progetti che gli hai abilitato: lì lancia lavoro da solo oppure te lo propone. Un bot parte quando gli scrivi o a orari pianificati, e passa compiti agli altri bot.

**Attenzioni** diventa il posto unico dove trovi tutto quello che aspetta te, da progetti e bot. Nello stesso giro sistemiamo la navigazione, che oggi confonde (icone di Sessioni e Conversazioni troppo simili), e il messaggio del renderer di Claude nel terminale.

**Priorità.** Le chat agentiche di progetto oggi non sono ancora stabili. Si parte da lì: chat multiple affidabili, navigazione chiara e fix del renderer. I bot arrivano solo quando i criteri di §5 sono tutti soddisfatti.

I vincoli restano gli stessi: SwiftUI nativa, leggera, niente WebView, niente polling, zero dipendenze oltre a SwiftTerm.

---

## 2. Modello concettuale

```mermaid
flowchart TB
  subgraph APP["Cortex (livello app)"]
    direction TB
    B1["Bot A<br/>SOUL.md · MEMORY.md<br/>permesso: Chiedi"]
    B2["Bot B<br/>SOUL.md · MEMORY.md<br/>permesso: Accetta modifiche"]
    SCH["Pianificazioni (cron)"]
    ATT["Attenzioni unificate"]
    B1 -- "passa compito" --> B2
    B2 -- "esito" --> B1
    SCH -- "trigger" --> B1
    SCH -- "trigger" --> B2
  end

  subgraph P1["Progetto: cortex"]
    K1[Knowledge]
    C1["Chat ×N"]
    T1["Terminali ×N"]
    S1["Sessioni<br/>worktree + diff"]
  end

  subgraph P2["Progetto: altro"]
    C2["Chat ×N"]
    T2["Terminali ×N"]
    S2[Sessioni]
  end

  B1 -. "vede tutto" .-> P1
  B1 -. "vede tutto" .-> P2
  B1 == "agisce (abilitato)" ==> S1
  B2 == "agisce (abilitato)" ==> T2
  P1 -- "ti aspetta" --> ATT
  P2 -- "ti aspetta" --> ATT
  B1 -- "proposta / domanda" --> ATT
```

| Entità | Dove vive | Cosa contiene |
|---|---|---|
| Progetto | `projects.json` (già c'è) | cartella, Knowledge, impostazioni chat |
| Chat di progetto | `conversations/<projectID>/<chatID>.json` | storia, workspace, modalità, permessi, id sessione Claude |
| Terminale | `terminals/<projectID>.json` (già c'è) | programma, workspace, id sessione Claude |
| Sessione | `sessions.json` (già c'è) | worktree `cortex/<slug>`, run dell'agente, diff |
| Bot | `bots/<botID>/` | SOUL, MEMORY, config, chat del bot, log |
| Compito tra bot | `tasks/<taskID>.json` | mittente, destinatario, testo, stato, esito |
| Attenzione | `attentions.json` (unificato) | origine, tipo, azione richiesta |

**"Vede" e "agisce" sono due cose diverse.** Un bot può *leggere* lo stato di tutti i progetti: elenco di chat, terminali e Sessioni, con stato e titoli. Può *lanciare o modificare* qualcosa solo nei progetti abilitati, e sempre nei limiti della sua modalità di permesso.

---

## 3. Navigazione e sezioni

Oggi la colonna centrale ha quattro sezioni per progetto: Knowledge, Sessioni/Agenti, Conversazioni e Attenzioni (`ProjectSection`). Le icone `terminal` e `bubble.left.and.bubble.right` non dicono cosa c'è dentro. Inoltre "Agenti" compare sia nelle Sessioni sia nei terminali delle Conversazioni.

**Proposta di sidebar (prima colonna):**

```
CORTEX
  ⚑  Attenzioni (3)          ← unica, in cima, di tutta l'app
  ✦  Bot
       Tester      ●          ← pallino = sta lavorando
       Notaio
PROGETTI
  ▸ cortex  (2)
  ▸ second-progetto
```

**Sezioni del progetto (colonna centrale), sempre con icona ed etichetta testuale:**

| # | Etichetta | Icona SF Symbol | Cosa c'è | Prima era |
|---|---|---|---|---|
| ⌘1 | **Knowledge** | `books.vertical` | note .md, server MCP | uguale |
| ⌘2 | **Chat** | `text.bubble` | tante chat con Claude, una per argomento | parte di Conversazioni |
| ⌘3 | **Terminali** | `apple.terminal` | shell e agenti interattivi (SwiftTerm) | parte di Conversazioni |
| ⌘4 | **Sessioni** | `arrow.triangle.branch` | compito in un worktree, poi diff e Approva/Scarta | Sessioni/Agenti |

- Le Attenzioni di progetto non sono più una sezione a sé. Restano visibili come filtro "solo questo progetto" dentro le Attenzioni unificate e come badge sul nome del progetto.
- "Agenti" non è più il nome di una sezione. Indica il *programma* (Claude Code, Codex, Grok Build, Qwen, Gemini) che gira in un terminale o in una Sessione.
- Le etichette sono sempre visibili, mai solo l'icona. Il tooltip spiega la sezione in una riga (es. Sessioni: "Un agente lavora da solo su una copia del progetto; alla fine rivedi le modifiche").
- Sotto ogni sezione c'è la stessa barra: **＋ Nuova chat / Nuovo terminale / Nuova sessione**.

---

## 4. Chat di progetto multiple

La base c'è già: `ConversationStore`, `ClaudeChatRunner`, stream-json, `--session-id` al primo messaggio e `--resume` dopo, workspace, `WorkspaceEditLock`, permessi del round 9. Cosa cambia:

- **Tante chat per progetto, ognuna indipendente.** Ogni chat ha titolo (generato dal primo messaggio, rinominabile), id di sessione Claude proprio, workspace (cartella principale o worktree di una Sessione), modalità (Lettura / Plan / Modifica) e permessi.
- **Persistenza un file per chat:** `conversations/<projectID>/<chatID>.json`, più un indice leggero `conversations/<projectID>/index.json` (titolo, ultima attività, stato). Così aprire la lista non carica tutte le storie. La migrazione dal file unico attuale `<projectID>.json` va fatta con backup `.bak`, come già si fa per le versioni.
- **Lista delle chat:** ordinata per ultima attività. Ogni riga mostra titolo, workspace (icona ramo se è un worktree), modalità e un pallino se sta rispondendo. Le azioni sono Rinomina, Archivia e Duplica ("riparti da qui" con nuovo id sessione e un riassunto).
- **Chat aperte da un bot:** se un bot apre una chat in un progetto abilitato, la riga ha l'etichetta "✦ Tester" e la chat si vede come tutte le altre. Puoi intervenire, e in quel caso la chat diventa tua, mentre il bot riceve l'esito.
- Chat e terminali **non** si fondono: la chat serve per domande e lavoro guidato con permessi espliciti, il terminale per l'esperienza "come in Obsidian".

---

## 5. Stabilizzazione chat di progetto

Le chat di progetto sono la base su cui si appoggeranno anche i bot: un bot apre chat, le legge, ci scrive. Per questo i bot non partono finché le chat non sono affidabili. Ogni punto qui sotto deve funzionare **sempre**, non solo nel caso facile.

| Area | Cosa deve funzionare | Criterio di accettazione |
|---|---|---|
| **Chat multiple** | tante chat per progetto, indipendenti | 3 chat aperte nello stesso progetto, con messaggi alternati: ognuna mantiene la sua storia e il suo id di sessione Claude, e nessuna risposta finisce nella chat sbagliata |
| **Persistenza** | un file per chat più l'indice, migrazione dal file unico | se chiudi Cortex durante una risposta e lo riapri, ritrovi tutte le chat con titolo e storia, e il messaggio interrotto è marcato «interrotto». Un file corrotto finisce in backup e non fa perdere le altre chat. La migrazione dal formato attuale non perde messaggi (test con fixture) |
| **Ripresa** | `--session-id` al primo messaggio, `--resume` dopo | dopo un riavvio di Cortex, il messaggio successivo continua la stessa sessione: Claude ricorda il contesto e non c'è un nuovo id. Se la sessione di Claude non esiste più, compare un messaggio chiaro con «Riparti con un riassunto» e niente errore muto |
| **Spazio di lavoro** | cartella principale o worktree di una Sessione | la chat lavora nella cartella mostrata nell'header (verificato con un file creato in una fixture `/tmp`). Se la Sessione viene unita o scartata, la chat lo segnala e torna alla cartella principale solo se lo confermi |
| **Permessi e rifiuti** | popover Bash/MCP, riquadro con Consenti e Rimanda | un rifiuto compare una sola volta, sotto il messaggio giusto. «Consenti» rilancia il turno con la regola aggiunta e funziona al primo colpo. Le regole per progetto si applicano alle chat nuove e non cambiano quelle esistenti senza che tu lo chieda |
| **Lock** | `WorkspaceEditLock` per percorso | due chat in Modifica sulla stessa cartella: la seconda gira in sola lettura e lo dice. A fine turno, per stop, crash o kill, il lock si libera sempre (test con processo finto ucciso con SIGKILL). L'header mostra chi possiede il lock |
| **Stati d'errore** | CLI assente, login scaduto, rete giù, processo che muore, JSON malformato | ogni caso produce un messaggio d'errore leggibile nella chat con un'azione suggerita, e il pulsante Stop è sempre attivo. Niente spinner infinito: se non arriva nessun evento entro un timeout configurabile, il turno viene marcato «bloccato?» con Stop o Attendi |
| **Stop e concorrenza** | Stop durante lo streaming, più chat in parallelo | Stop termina il processo entro 2 s e conserva il testo già arrivato. 3 chat in streaming insieme non bloccano l'interfaccia |

**Regola di passaggio.** Ogni riga ha almeno un test automatico (Swift Testing, con processi finti e fixture `/tmp`). Va anche fatta **una verifica dal vivo** su un progetto fixture, con le schermate della sola finestra. I round dei bot (§13) partono solo dopo questa verifica e dopo il tuo ok.

---

## 6. Bot

### 6.1 Layout su disco

```
~/Library/Application Support/Cortex/bots/<botID>/
  SOUL.md          # chi è il bot: ruolo, tono, regole (scritto da te, il bot non lo modifica)
  MEMORY.md        # cosa ha imparato; il bot lo aggiorna, tu puoi correggerlo
  bot.json         # configurazione (sotto)
  chats/<chatID>.json   # le tue chat col bot (stesso formato delle chat di progetto)
  runs/<runID>.log      # log di ogni esecuzione (messaggio, trigger, compito)
```

`bot.json` (versione 1):

```json
{
  "version": 1,
  "id": "UUID",
  "name": "Tester",
  "symbol": "checkmark.seal",
  "agent": { "provider": "claude", "model": "claude-sonnet-…" },   // claude | codex | qwen | grok, modificabile in seguito
  "permissionMode": "ask",
  "enabledProjects": ["<projectID>", "..."],
  "schedules": [ { "id": "UUID", "cron": "0 9 * * 1-5", "prompt": "Controlla i progetti e dimmi cosa è fermo", "enabled": true } ],
  "allowedHandoffTo": ["*"],
  "createdAt": "…"
}
```

- **Piattaforma:** si sceglie **per bot** tra Claude Code, Codex, Qwen Code e Grok Build, più il modello, e si può cambiare in qualsiasi momento (§6.3). Si usa il registro agenti che esiste già (`AgentStore`, Impostazioni › Agenti), con eseguibile, variabili e provider locali.
- **SOUL.md e MEMORY.md non dipendono dalla piattaforma:** sono Markdown semplice, senza sintassi specifica di un CLI. Se cambi piattaforma il bot resta lo stesso: stessa anima, stessa memoria, stessi compiti. Cambia solo il "motore". La storia delle chat del bot resta leggibile, ma la sessione del CLI precedente non si riprende: il primo turno sul nuovo motore riparte con SOUL, MEMORY e un riassunto delle ultime chat.
- **Come gira un turno del bot:** un processo non interattivo della piattaforma scelta, con cartella di lavoro `bots/<botID>/`. Cortex gli passa SOUL.md, MEMORY.md e un **riassunto dello stato** dei progetti (progetti, chat, terminali e Sessioni con stato, compiti aperti). Per Claude Code è `claude -p --output-format stream-json --append-system-prompt …`, con `--setting-sources user` e una lista chiusa di strumenti, come le chat. Per le altre piattaforme serve un *adattatore* per ognuna (§6.3).
- **Come agisce un bot su Cortex:** con **strumenti di Cortex** esposti tramite un piccolo server MCP *locale e interno a Cortex*, su stdio, senza dipendenze, avviato da Cortex per il solo turno del bot. Gli strumenti sono:
  - `cortex_list_projects`, `cortex_project_status(id)`: lettura, su tutti i progetti;
  - `cortex_read_chat(projectID, chatID)`, `cortex_read_session_diff(sessionID)`: lettura;
  - `cortex_start_session(projectID, prompt, agent)`, `cortex_open_terminal(projectID, program, workspace)`, `cortex_send_to_chat(projectID, chatID?, text)`: azione, solo sui progetti abilitati;
  - `cortex_propose(projectID, action, motivo)`: crea un'Attenzione con Approva/Rifiuta;
  - `cortex_handoff(toBot, testo)`, `cortex_task_reply(taskID, esito)`: compiti tra bot (§7);
  - `cortex_remember(testo)`: aggiunge a MEMORY.md, in coda e con data.

  Cortex controlla ogni chiamata (progetto abilitato? modalità?). Il bot non ha mai accesso diretto ai file degli altri progetti per scrivere.
- **Memoria:** ogni bot ha la sua. MEMORY.md non è condiviso tra bot: le informazioni passano solo con i compiti. Se cresce oltre una soglia (es. 20 KB), Cortex propone una compattazione con un'Attenzione e non lo tronca mai da solo.

### 6.2 Modalità di permesso (per bot)

| Modalità | Leggere tutto | Chat, terminali, Sessioni nei progetti abilitati | Modifiche ai file | Approva/Unisci una Sessione |
|---|---|---|---|---|
| **Chiedi** | sì | solo **proposta** (Attenzione) | no | no |
| **Accetta modifiche** | sì | lancia da solo | sì, solo in un worktree di Sessione | no, ti aspetta |
| **Approva per me** | sì | lancia da solo | sì, solo in un worktree di Sessione | risponde lui alle richieste di permesso degli agenti che ha lanciato (Bash, MCP) secondo le regole del progetto, e **può unire da solo** una Sessione che ha lanciato. Ogni unione genera un'Attenzione informativa con il diff, annullabile finché non hai fatto push |
| **Accesso completo** | sì | lancia da solo | sì, anche nella cartella principale (col lock) | può unire |

Il default per un bot nuovo è **Chiedi**. I limiti che valgono in tutte le modalità:
- niente lavoro fuori dai progetti abilitati;
- niente `sudo`;
- niente push;
- niente segreti nei log.

### 6.3 Piattaforma per bot: cosa è supportato

Le modalità di permesso le fa rispettare **Cortex**, perché ogni azione passa dagli strumenti `cortex_*`. Quindi dalla piattaforma servono soprattutto tre cose: (1) poter usare un server MCP passato da Cortex per il solo turno, (2) poter limitare il turno del bot alla sola lettura, (3) un output leggibile da Cortex. Per «Approva per me» serve anche (4): l'agente lanciato in una Sessione deve segnalare in modo strutturato le richieste di permesso o i rifiuti, così il bot può rispondere.

Legenda: **sì** = già usato in Cortex o documentato e verificato; **da verificare** = probabile ma non controllato; **no** = non disponibile.

| Capacità | Claude Code | Codex | Qwen Code | Grok Build |
|---|---|---|---|---|
| Modello selezionabile | sì (`--model`) | sì (`-m`, già usato) | sì (`-m`, già usato) | da verificare |
| Esecuzione non interattiva | sì (`-p`) | sì (`exec`) | sì (prompt posizionale) | sì (`-p`) |
| Output strutturato in streaming | sì (`stream-json`, già usato nelle chat) | da verificare (`exec --json`) | da verificare (oggi usiamo `--output-format text`) | da verificare (oggi usiamo `plain`) |
| Ripresa della sessione del bot | sì (`--session-id` / `--resume`) | parziale (`exec resume --last`, senza un id esplicito: da verificare con più bot in parallelo) | parziale (`--continue`, legato alla cartella) | parziale (`--continue`) |
| Server MCP passato per il solo turno (`cortex_*`) | sì (`--mcp-config`) | da verificare (`-c mcp_servers…`) | da verificare (via settings di progetto in `bots/<id>/`) | da verificare |
| Turno del bot in sola lettura | sì (`--allowedTools` / `--disallowedTools`) | sì (`--sandbox read-only`) | da verificare (`--approval-mode default` in headless) | da verificare (`--permission-mode`) |
| Richieste di permesso o rifiuti strutturati (per «Approva per me») | sì (`permission_denials` in stream-json) | da verificare | da verificare | da verificare |

**Strumenti `cortex_*` e modalità supportate per piattaforma (stato attuale):**

| | Claude Code | Codex | Qwen Code | Grok Build |
|---|---|---|---|---|
| `cortex_*` lettura (`list_projects`, `project_status`, `read_chat`, `read_session_diff`) | sì | da verificare (serve MCP) | da verificare (serve MCP) | da verificare (serve MCP) |
| `cortex_propose`, `cortex_remember` | sì | da verificare | da verificare | da verificare |
| `cortex_*` azione (`start_session`, `open_terminal`, `send_to_chat`) | sì | da verificare | da verificare | da verificare |
| `cortex_handoff`, `cortex_task_reply` | sì | da verificare | da verificare | da verificare |
| **Chiedi** | sì | se c'è MCP | se c'è MCP | se c'è MCP |
| **Accetta modifiche** | sì | se c'è MCP | se c'è MCP | se c'è MCP |
| **Approva per me** | sì | se c'è MCP **e** rifiuti strutturati | idem | idem |
| **Accesso completo** | sì | se c'è MCP | se c'è MCP | se c'è MCP |

**Regole nell'interfaccia:**
- Per ogni piattaforma Cortex tiene una **tabella di capacità** nel codice, aggiornata solo dopo una verifica reale. Nella scheda del bot le modalità non supportate sono **disattivate**, con un tooltip che spiega il motivo (es. «Codex: server MCP per turno da verificare»).
- Senza MCP verificato un bot su quella piattaforma può solo **rispondere in chat**, usando il riassunto di stato. Non propone, non agisce, non passa compiti. Lo si dice chiaramente nella scheda.
- Se cambi piattaforma e la modalità attuale non è supportata, Cortex scende alla modalità supportata più vicina verso il basso (es. Approva per me → Accetta modifiche) e te lo segnala. Non si sale mai da soli.
- Il round 15 verifica ogni casella «da verificare» su fixture `/tmp`, con i CLI installati sul Mac e senza toccare le loro configurazioni globali, e aggiorna questa tabella.
- La piattaforma del *bot* è separata da quella delle *Sessioni* che il bot lancia: `cortex_start_session(…, agent)` può usare qualsiasi agente del registro, con le regole che valgono già per le Sessioni.


---

## 7. Passaggio di compiti tra bot

Funziona come i bot di Grok Bot: un bot manda un compito a un altro, che lo prende in carico, lo segue e riporta l'esito. Non c'è nessuna chat condivisa.

**Modello (`tasks/<taskID>.json`):**

```json
{
  "version": 1, "id": "UUID",
  "from": { "kind": "bot", "id": "<botA>" },
  "to":   { "kind": "bot", "id": "<botB>" },
  "title": "Rivedi il diff della Sessione icone",
  "body": "…testo del compito…",
  "projectID": "<opzionale>",
  "status": "queued",
  "createdAt": "…", "updatedAt": "…",
  "result": null,
  "links": [ { "kind": "session", "id": "…" } ]
}
```

**Ciclo di vita:**

```mermaid
stateDiagram-v2
  [*] --> queued: cortex_handoff
  queued --> running: il destinatario lo prende
  running --> waitingUser: serve una tua decisione (Attenzione)
  waitingUser --> running: rispondi
  running --> done: cortex_task_reply(esito)
  running --> failed: errore / timeout
  queued --> cancelled: annulli tu o il mittente
  done --> [*]
  failed --> [*]
```

- Quando il compito arriva, Cortex avvia un turno del bot destinatario con il compito come messaggio. La chat del compito si salva tra le chat del bot, con l'etichetta "da Bot A".
- Quando il compito finisce, Cortex avvia un turno del **mittente** con l'esito ("il compito X è finito: …"). Così il mittente "viene avvisato" senza controllare di continuo.
- **Limiti contro i cicli:** al massimo 3 passaggi a catena dallo stesso compito originale (`parentTaskID`), nessun compito verso sé stessi e al massimo 1 turno attivo per bot. Gli altri compiti restano in coda.
- Puoi anche mandare tu un compito a un bot (dalla UI "Assegna a…"). Il campo `from` diventa `{ "kind": "user" }`.
- Nella pagina del bot ci sono **Compiti ricevuti** e **Compiti inviati**, con stato e link alle Sessioni o chat create.

---

## 8. Trigger a tempo

In v1 un bot parte in due casi: **quando gli scrivi** e **a orari pianificati**, con un'espressione cron a 5 campi e un testo da eseguire.

**Come si pianifica senza polling:**

| Opzione | Come | Pro | Contro |
|---|---|---|---|
| **A. Solo con app aperta** | Cortex calcola la prossima scadenza di tutte le pianificazioni e arma **un solo** timer (`DispatchSourceTimer`/`Task.sleep(until:)`). Allo scatto esegue e riarma. Al risveglio del Mac (`NSWorkspace.didWakeNotification`) ricalcola | zero componenti esterni, semplice, testabile | se Cortex è chiusa non parte nulla |
| **B. launchd con app chiusa** | Cortex scrive un `LaunchAgent` per utente (`~/Library/LaunchAgents/dev.cortex.bot.<id>.plist` con `StartCalendarInterval`) che lancia `Cortex.app --run-schedule <id>` in modalità senza finestra | parte anche con l'app chiusa, è launchd che sveglia, nessun polling | file fuori dall'app da creare e pulire, `StartCalendarInterval` non copre tutto il cron (va tradotto in più voci), più delicato da testare; serve una modalità headless dell'app |
| **C. `SMAppService` login item helper** | un piccolo helper registrato come agente | integrazione moderna | complessità di bundle e firma, troppo per v1 |

**Proposta:** **A in v1**, con il recupero delle scadenze perse. All'avvio o al risveglio, se una pianificazione doveva partire mentre l'app era chiusa o il Mac dormiva, Cortex la esegue **una volta** (non una per ogni scadenza persa) e lo scrive nel log. **B in un round successivo**, se ti serve davvero che i bot girino con l'app chiusa. Va annotato che l'app aperta in background con l'icona nel Dock si può già lasciare sempre attiva.

Altre regole:
- Se il bot sta già lavorando, la pianificazione si accoda una volta sola e non si accumula.
- Ogni esecuzione pianificata crea una voce nei log del bot. Se produce qualcosa che ti riguarda, crea un'Attenzione.
- Tutte le pianificazioni si possono mettere in pausa con un interruttore globale ("Pausa bot") nella sidebar.

---

## 9. Attenzioni unificate

Un solo elenco per tutta l'app, alla voce **Attenzioni** in cima alla sidebar. Oggi `ActivityStore` le tiene per progetto (terminali che suonano o tacciono, ecc.). Diventano un unico store `attentions.json` con:

```swift
struct Attention {
  let id: UUID
  var source: Source        // .project(id) | .bot(id) | .task(id)
  var kind: Kind            // .terminalWaiting, .sessionReady (diff da rivedere),
                            // .permissionDenied (Consenti/Rimanda), .botProposal (Approva/Rifiuta),
                            // .botQuestion (rispondi), .taskWaitingUser, .scheduleFailed
  var title: String; var detail: String
  var actions: [Action]     // pulsanti mostrati
  var link: DetailItem?     // dove ti porta il clic
  var createdAt: Date; var resolvedAt: Date?
}
```

- Ci sono filtri per progetto, per bot e "solo da fare". Il badge con il numero compare sulla sidebar e sull'icona del Dock (`NSApp.dockTile.badgeLabel`).
- Le **proposte di un bot** si approvano direttamente dall'Attenzione: Approva lancia l'azione proposta con i permessi del bot.
- Un'Attenzione si risolve da sola quando la causa sparisce (terminale che riprende, Sessione unita o scartata, compito chiuso), come già fanno quelle dei terminali.
- Notifiche di sistema (`UserNotifications`) solo per i tipi che scegli in Impostazioni, e solo con l'app non in primo piano.

---

## 10. Permessi e lock

Le basi restano:
- un solo `WorkspaceEditLock` per percorso canonico;
- una chat in Modifica o un terminale agente prendono il lock;
- se il lock è occupato, la chat gira in sola lettura;
- per Bash e MCP valgono le regole del round 9 (`mcp__<server>` o `mcp__<server>__<tool>`; `mcp__*` non è una wildcard).

Cosa si aggiunge per i bot:
- **Ogni azione di un bot passa da Cortex.** È lo strumento MCP interno che decide, guardando nell'ordine (1) se il progetto è abilitato e (2) la modalità del bot.
- **Il bot lavora di preferenza in worktree.** In *Chiedi*, *Accetta modifiche* e *Approva per me* un bot che deve modificare file apre **sempre una Sessione** (worktree `cortex/<slug>`), mai la cartella principale. Unire una Sessione è permesso in *Approva per me* (solo per le Sessioni lanciate dal bot) e in *Accesso completo*. Il lock della cartella principale lo prende solo *Accesso completo*, e in quel caso un lock occupato da te ha la precedenza: il bot aspetta oppure crea un'Attenzione.
- **Chi possiede il lock è visibile:** il proprietario è `utente`, `chat <id>`, `terminale <id>` oppure `bot <nome>`, e si vede nell'header dove oggi compare "occupato".
- **Permessi degli agenti lanciati da un bot:** ereditano le regole Bash e MCP predefinite del progetto (Impostazioni › Chat del progetto), mai più larghe. In *Approva per me* il bot risponde "Consenti" solo se la richiesta rientra in quelle regole; altrimenti crea un'Attenzione.
- **Turno del bot stesso:** gira con cartella di lavoro `bots/<id>/`, strumenti `Read Glob Grep` sui progetti (lettura), più gli strumenti `cortex_*`. Non ha `Bash`, `Edit` o `Write` sui progetti: per modificare deve lanciare una Sessione.

---

## 11. Icone ed etichette

Oltre alla tabella in §3:
- **Bot:** `sparkles` per la sezione, poi un simbolo scelto per ogni bot. Un pallino colorato ne mostra lo stato (grigio inattivo, blu al lavoro, arancione ti aspetta).
- **Attenzioni:** `flag` con badge numerico (al posto di `exclamationmark.bubble`).
- **Programmi** nei terminali e nelle Sessioni: icona del programma più il nome sempre scritto ("Claude Code", "Shell"). Oggi tutti gli agenti hanno la stessa icona `apple.terminal.on.rectangle`.
- **Accessibilità:** ogni pulsante ha `accessibilityLabel` uguale all'etichetta. I test UI cercano le etichette e non le icone.
- **Scorciatoie:** ⌘1…⌘4 per le sezioni del progetto, ⌘0 per Attenzioni, ⌘⇧B per i Bot.

---

## 12. Fix del renderer di Claude nel terminale

**Sintomo.** Avviando `claude` in un terminale di Cortex compare *"Claude Code's fullscreen renderer didn't finish starting… using the classic renderer"*.

**Cosa significa (dalla documentazione di Claude Code, `code.claude.com/docs/en/fullscreen`).** Non è un errore di questa sessione: dice che **l'ultimo avvio fullscreen su questa macchina** non è "finito". Per Claude un avvio fullscreen riesce quando disegna il primo frame e poi resta su **10 secondi**, oppure viene chiuso con `/exit`, Ctrl+C o Ctrl+D. Dopo 1 fallimento parte la volta dopo in classico, poi riprova. Dopo 2 fallimenti resta in classico finché non aggiorni Claude o lanci `/tui fullscreen`. Il contatore vale per ogni versione di Claude, sull'intera macchina: conta quindi anche i fallimenti avvenuti fuori da Cortex.

**Cause probabili in Cortex (da verificare; l'analisi del codice è stata solo in lettura):**
1. **Processi chiusi prima dei 10 s.** Chiudere un terminale, «Riapri», uscire da Cortex o i test UI terminano il gruppo di processi con SIGTERM o SIGKILL (`TerminalStore`). Per Claude è un avvio non finito. È la causa più probabile, perché nei giri di test i terminali vengono aperti e chiusi in fretta.
2. **Dimensione iniziale del pty.** La view nasce `800×480` (`SwiftTermHost`) e il processo può partire prima che la view abbia la dimensione reale. Il primo frame fullscreen viene calcolato su una griglia sbagliata e poi arriva un resize subito. Non dovrebbe far fallire, ma va escluso.
3. **Risposte del terminale.** Il renderer fullscreen usa lo schermo alternativo, il mouse e le query del terminale (DA1, DECRQM, kitty keyboard). Se SwiftTerm non risponde a una query che Claude aspetta, il primo frame può tardare. Nota: Cortex rimuove `TERM_PROGRAM` dall'ambiente (`inheritedSessionMarkers`), quindi Claude non sa in che terminale si trova.

**Approccio proposto (round dedicato):**
1. **Diagnosi.** Lanciare `claude` dentro Cortex in una cartella fixture `/tmp` e digitare `/tui`: la riga `Current renderer:` riporta il motivo tra parentesi. Poi forzare `CLAUDE_CODE_NO_FLICKER=1` solo per quel terminale, per vedere se il fullscreen in SwiftTerm funziona davvero (primo frame, resize, mouse, scroll).
2. **Avvio dopo il layout.** `TerminalStore` deve avviare il processo solo quando la view ha la dimensione reale, dopo il primo `layout` con cols e righe stabili.
3. **Chiusura gentile.** Per un terminale con Claude, chiudere o uscire manda prima Ctrl+C due volte (oppure `/exit`), aspetta fino a 2 s e solo dopo manda SIGTERM al gruppo. Lo stesso vale all'uscita dall'app (`applicationShouldTerminate` con risposta posticipata).
4. **`TERM_PROGRAM=Cortex`** (e `TERM_PROGRAM_VERSION`), così ci si presenta in modo onesto invece di lasciare il campo vuoto.
5. **Impostazione** in Impostazioni › Terminale › "Renderer di Claude": *Automatico* (default, non tocca nulla), *Fullscreen* (`CLAUDE_CODE_NO_FLICKER=1`), *Classico* (`CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN=1`). Si passa solo come variabile d'ambiente del terminale, **mai** scrivendo nei settings dell'utente in `~/.claude`.
6. **I test UI non lanciano mai `claude` vero:** usano solo `/bin/sh`, come già oggi, così non sporcano il contatore della macchina.

---

## 13. Fasi di implementazione suggerite

Ogni fase corrisponde a un prompt per Claude Code (`.cortex-prompts/11…`). Per ognuna valgono le stesse regole: `xcodebuild … build test` verde, test Swift Testing per la logica, commit senza push, README aggiornato, e alla fine un resoconto con cosa è stato verificato.

| Round | Contenuto | Verifica |
|---|---|---|
| | **Fase A: chat di progetto stabili** | |
| **11** | **Chat multiple per progetto:** un file per chat più l'indice, migrazione con backup, lista con Rinomina/Archivia/Duplica | roundtrip, migrazione da fixture, file corrotto, 3 chat alternate |
| **12** | **Robustezza delle chat:** ripresa dopo riavvio, spazio di lavoro, permessi e riquadro dei rifiuti, lock sempre rilasciato, stati d'errore, Stop, timeout «bloccato?» (§5) | un test per ogni riga di §5, più processi finti (crash, SIGKILL, JSON malformato) |
| **13** | **Navigazione ed etichette:** sezioni Knowledge / Chat / Terminali / Sessioni, nuove icone, Attenzioni in cima alla sidebar (ancora per progetto, solo spostate), scorciatoie | test su `ProjectSection`, test UI con etichette, schermata della finestra |
| **14** | **Fix renderer** (§12, punti 2–6) | test su builder ed env, chiusura gentile con processo finto, verifica manuale di `/tui` |
| | **Cancello:** verifica dal vivo di §5 e tuo ok | |
| | **Fase B: bot** | |
| **15** | **Attenzioni unificate** (store unico, filtri, badge sul Dock) e **verifica delle piattaforme** (§6.3: ogni «da verificare» provato su fixture, tabella delle capacità nel codice) | migrazione delle attenzioni, test della tabella delle capacità |
| **16** | **Bot base:** `bots/<id>/` (SOUL, MEMORY, bot.json con piattaforma e modello), UI per creare e modificare, cambio di piattaforma, chat col bot, riassunto di stato, `cortex_*` **in sola lettura**. Prima Claude Code, poi gli adattatori verificati | roundtrip della config, cambio piattaforma senza perdere memoria, nessuna scrittura fuori da `bots/` |
| **17** | **Bot che agisce:** strumenti di azione, progetti abilitati, 4 modalità con quelle non supportate disattivate, proposte come Attenzioni, unione in «Approva per me», lock con proprietario «bot» | matrice modalità × azione × piattaforma (test puri), rifiuto su progetto non abilitato |
| **18** | **Compiti tra bot:** `tasks/`, ciclo di vita, turno del destinatario e ritorno al mittente, limiti anti-ciclo, anche tra bot su piattaforme diverse | macchina a stati, anti-ciclo, coda di un turno per bot |
| **19** | **Trigger a tempo (opzione A):** parser cron, un solo timer, risveglio, recupero delle scadenze perse, pausa globale | parser cron (DST, fine mese), recupero «una volta» con orologio finto |
| *20 (opz.)* | launchd con app chiusa (opzione B) | solo se confermata |

---

## 14. Domande aperte

*Decise e tolte: (1) il bot può usare anche Codex, Qwen o Grok, oltre a Claude Code (§6.3); (2) in «Approva per me» il bot può unire da solo una Sessione (§6.2).*

1. **Memoria:** il bot scrive in MEMORY.md da solo, o ogni aggiunta passa da un'Attenzione da approvare? *(La risposta «sì» era ambigua: quale delle due?)*
2. **Chat di oggi:** quali problemi hai visto nelle chat di progetto? Ogni caso concreto diventa un criterio di §5.
3. **Trigger con app chiusa:** ti basta che i bot girino con Cortex aperta (opzione A), o ti servono anche con l'app chiusa (launchd, opzione B)?
4. **Lettura delle chat:** un bot può leggere il *contenuto* delle chat e dei terminali di tutti i progetti, o solo titoli e stato di quelli non abilitati?
5. **Compiti dall'utente:** vuoi poter assegnare un compito a un bot da una chat di progetto («manda a Tester»), o solo dalla pagina del bot?
6. **Sezione Attenzioni per progetto:** va bene toglierla dalle sezioni del progetto, lasciando filtro e badge?
7. **Bot di partenza:** creiamo dei bot predefiniti (es. «Tester», «Revisore») con un SOUL di esempio, o si parte vuoti?
