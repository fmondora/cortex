# Cortex: piano di migrazione a Tauri 2

*Bozza da rivedere con Francesco. 5/12/2026, rev. 3. Decisione: t64u, «Tauri». Rev. 3: §5 UX definita sul prototipo `ux-prototipo`; §6 round riordinati (chat prima di tutto, poi terminale e Sessioni, bot dopo la parità); una spec di implementazione per round in `impl/` (copiata nel repo in `docs/impl/`, branch `tauri`).*

Base di partenza: repo Swift `~/wip/personal/cortex` su `c01e6a5` (round 11, nel repo, **non ancora installato** in `~/Applications`). Specifica bot: `spec-bot-v1.md` rev. 2. Diagnosi del 5/12: l’apertura delle note è lenta perché `styleAll` gira sul main prima del primo fotogramma (200 KB: 53 ms in Release, 2 MB: 595 ms Release / 1,24 s Debug); la chat rianalizza tutto il messaggio a ogni delta (~3,7 ms su 20 KB, 30 volte al secondo).

Questa scelta **sostituisce** il vincolo «solo SwiftUI, niente WebView». L’app resta nativa nel guscio (finestra, processi, file, PTY), con l’interfaccia in WebKit di sistema. I bot della specifica arrivano **dopo** la parità delle funzioni di oggi.

---

## 1. Obiettivi e target misurabili

Ricostruire Cortex in Tauri 2 (backend Rust + UI web in WKWebView su macOS) perché sia **liscio, leggero, arioso**, fluida come Claude Desktop e Orca, senza perdere i dati né la possibilità di tornare all’app Swift finché la parità non c’è.

| Target (Release, Mac Apple Silicon, fixture `/tmp`) | Valore | Come si misura |
|---|---|---|
| Primo fotogramma dopo l’avvio a freddo | **< 1 s** | dal click all’albero dei progetti visibile |
| RAM a riposo (un progetto, nessuna chat aperta) | **< 200 MB** | Activity Monitor, da verificare sul binario reale |
| Apertura nota, primo fotogramma (anche 2 MB) | **< 100 ms** | testo visibile e scorrevole; lo stile completo può arrivare dopo, senza bloccare la digitazione |
| Streaming della chat | **60 fps**, **< 8 ms** di lavoro JS a fotogramma su un messaggio da 20 KB | test di layout + `performance.now` |
| Dimensione dell’`.app` | **< 20 MB** | `du` sul bundle Release |
| Nessun polling | watcher e stream solo a eventi / canali | revisione del codice e test |

I numeri della diagnosi restano il metro: una nota da 200 KB deve comparire prima dei 53–130 ms di freeze di oggi; una da 2 MB non deve più fermare l’interfaccia per 0,6–1,3 s.

---

## 2. Architettura

```mermaid
flowchart LR
  subgraph UI["WKWebView (React)"]
    R[Knowledge / Chat / Terminale / Sessioni]
    S[Zustand]
  end
  subgraph RUST["Processo Rust"]
    CMD[comandi invoke]
    CH[Channel Tauri]
    EV[eventi]
    FS[file + notify]
    PTY[PTY portable-pty]
    PR[processi claude/codex/…]
    GIT[git CLI]
    LOCK[WorkspaceEditLock]
  end
  R -- "invoke (comandi tipizzati)" --> CMD
  CH -- "stream ordinato: chat, PTY, log" --> R
  EV -- "fs-changed, lock, attenzioni" --> S
  CMD --> FS
  CMD --> PR
  CMD --> GIT
  CMD --> LOCK
  PTY --> CH
  PR --> CH
  FS --> EV
```

**Un processo, una finestra** in v1 (come oggi). Il Rust possiede i file, i processi, il PTY, il lock e i watcher. Il WebView non legge i dischi dei progetti in autonomia, a parte ciò che Rust gli passa.

**IPC, senza polling** (documentazione Tauri 2, `v2.tauri.app/develop/calling-frontend`, aggiornata a settembre 2026):

- **`invoke`**: comandi sincroni o asincroni (`open_note`, `send_chat`, `start_session`, …).
- **`Channel`**: stream ordinati e ad alto volume (delta della chat, byte del PTY, log delle Sessioni, progresso). La documentazione dice esplicitamente che gli **eventi non sono adatti** a bassa latenza o ad alto volume (payload sempre JSON, niente capabilities). Per la chat e il terminale si usano i Channel, non `emit` a ogni chunk.
- **Eventi**: cambiamenti rari e fan-out (file cambiato, lock preso o lasciato, nuova Attenzione, progetto selezionato).

**Stato.** Zustand tiene ciò che si vede: progetto corrente, albero Knowledge (solo metadati), chat aperta, elenco sessioni. Il testo di una nota vive nell’editor (CodeMirror). La storia di una chat si carica al momento, come nel round 11. Niente store globale con tutti i corpi delle note.

**Dati: stessa cartella dell’app Swift**, così si può passare dall’una all’altra.

Percorso: `CORTEX_DATA_DIR` se è impostata, altrimenti **`~/Library/Application Support/Cortex`**. Non si usa il default di Tauri `appDataDir()` (`~/Library/Application Support/<bundleIdentifier>`), che sarebbe una cartella diversa.

Layout da conservare (formati del round 11):

```
~/Library/Application Support/Cortex/
  projects.json
  sessions.json
  agents.json
  chat-permissions.json
  terminal-settings.json
  conversations/<projectID>/index.json
  conversations/<projectID>/<chatID>.json
  terminals/<projectID>.json
  terminals/…                  # impostazioni già previste
  logs/<sessionID>.log
  Themes/
```

Regole:

- Stesse versioni dei JSON, stesse date ISO 8601, stessa migrazione dal file unico delle chat (già nel codice Swift: se manca, Tauri la rifà in modo idempotente).
- Scritture atomiche, come oggi.
- Un file di lock avviso `Cortex/.instance.lock` (pid + app: `swift` o `tauri`): se l’altra istanza è viva, si avvisa e si apre in sola lettura sui dati condivisi. Oggi il `WorkspaceEditLock` è solo in memoria: **due app aperte insieme possono sovrascriversi**. È un rischio da chiudere nel primo round utile.
- Preferenze isolate: con `CORTEX_DATA_DIR` anche i default stanno lì, come la suite `cortex-data-dir` del round 11.
- I test e le prove dal vivo usano **solo** `CORTEX_DATA_DIR=/tmp/...` e fixture `/tmp`. Niente Application Support reale, niente vault, niente `~/wip/teamsystem/second-me`.

---

## 3. Scelte di stack

| Pezzo | Scelta | Perché |
|---|---|---|
| Guscio | **Tauri 2** (WKWebView su macOS) | processo piccolo, IPC a canali, plugin ufficiali `fs`, `shell`, `notification`, `path` |
| UI | **React 19**, **Vite**, **Tailwind 4**, **Radix / shadcn**, **lucide**, **Zustand** | stesso filone di Orca, componenti già «leggeri», un solo design system |
| Note (Live e Sorgente) | **CodeMirror 6** + `@codemirror/lang-markdown` | documento incrementale (albero a frammenti): è fatto per file da 2 MB. Decorazioni per nascondere i marcatori e stilizzare titoli, come Obsidian. Un solo editor, due modalità |
| Note (Lettura) | **react-markdown** + virtualizzazione se serve | niente editor, prima schermata veloce |
| Chat | blocchi in cache + aggiornamento **solo della coda**; lista con **@tanstack/react-virtual** | evita il ricalcolo di tutto a 30 Hz misurato oggi. Non `AttributedString` / `react-markdown` sull’intero messaggio a ogni token |
| Terminale | **xterm.js 6**, addon **WebGL se regge**, altrimenti renderer DOM | niente `node-pty` (è Node, nel WebView non c’è). PTY in Rust con **`portable-pty`**. WebGL in WKWebView ha bug aperti (ghosting, issue xterm #5847, aprile–agosto 2026): niente sfondi trasparenti e fallback automatico al DOM |
| PTY | modulo **nostro** (`portable-pty` + Channel), non un plugin di terze parti come dipendenza unica | `tauri-plugin-pty` (crates.io 0.3.1, si basa su `portable-pty` 0.9, aggiornato luglio 2026) esiste ma si dichiara ancora «Developing!»: si può valutare, è **da verificare** in un spike |
| Watcher | crate **`notify` 8/9** + **`notify-debouncer-full`** (lo usa anche il plugin `fs` di Tauri 2.8) | FSEvents su macOS, senza polling, fuori dal thread dell’UI |
| Git / Sessioni | **`git` CLI** (`worktree`, `diff`, `merge --no-ff`), come `Git.swift` / `WorktreeService` | niente libgit2 in v1, stessi limiti e hook del repo |
| Agenti | spawn da Rust (`std::process` o tokio), parser `stream-json` in Rust (port del `ClaudeStreamParser`) | un Channel per turno; SIGTERM/SIGKILL al gruppo di processi, come oggi |
| Test | **vitest** (logica UI), **`cargo test`** (scanner, lock, git, parser, persistenza), E2E: vedi sotto | |

**Perché non Tiptap o Monaco per le note.** Tiptap (ProseMirror), usato da Orca, tiene il documento intero in un modello WYSIWYG: su 2 MB è un rischio, e la diagnosi parte proprio da lì. Monaco è pensato per il codice, parte lento, pesa sul bundle. CodeMirror 6 è il compromesso giusto: Live «abbastanza Obsidian», Sorgente monospazio, stesso stato, primo fotogramma sotto i 100 ms come obiettivo.

**E2E, verificato (documentazione Tauri 2, 25/11/2026):** la via ufficiale è **WebdriverIO + `@wdio/tauri-service`**, con server WebDriver **embedded** (è il modo supportato su macOS). `tauri-driver` da solo **non guida WKWebView**. **Playwright ufficiale non si collega** al WebView su macOS/Linux (niente CDP; CDP c’è solo su WebView2/Windows). Si può usare Playwright in **modalità browser** (Chromium + IPC finto, utili e veloci). Un ponte community (`@srsholmes/tauri-playwright`) esiste: **da verificare**, non è la base del piano.

---

## 4. Mappa delle funzioni (Swift → Tauri)

Parità = stesso comportamento osservabile, stessi file, stesse scorciatoie dove ha senso. L’app Swift resta quella usabile finché la riga non è verde in Tauri.

| Area | Cosa deve esserci | Note |
|---|---|---|
| **Progetti** | elenco, aggiungi cartella, tema per progetto, cartella mancante | `projects.json` identico |
| **Knowledge** | albero, filtro, cartelle vuote, wikilink, 5.000 note max, file > 2 MB saltati, MCP in lista | scanner in Rust, fuori dal thread UI; metadati = primi 16 KB |
| **Editor** | Live / Sorgente / Lettura, autosave, ricarica da disco, conflitti, rinomina che segue il file, newline/BOM/encoding | primo fotogramma < 100 ms anche a 2 MB |
| **Chat** | tante chat per progetto, un file + indice, ripresa `--session-id` / `--resume`, «Riparti con un riassunto» locale, spazio di lavoro, lock, permessi Bash/MCP, riquadro Consenti/Rimanda, timeout 120 s, Stop, diagnostica senza segreti, `CORTEX_DATA_DIR` | criteri della §5 di `spec-bot-v1.md` + prompt 11 |
| **Terminale** | shell di login e agenti, Shift+Invio = ESC+CR, session-id / Riapri `--resume`, persistenza senza scrollback, bell / 8 s → Attenzione, lock se è un agente | PTY Rust + xterm; niente `node-pty` |
| **Sessioni** | `cortex/<slug>`, worktree, agente, log, diff, Approva (merge `--no-ff`) / Scarta, Codex/Qwen/Grok/Gemini | stesso `sessions.json`, stesso git CLI |
| **Attenzioni** | elenco (oggi soprattutto terminali; le altre in memoria) | unificare in un file sarà un passo verso i bot, non un blocco della parità |
| **Impostazioni** | tema, Agenti, Chat (default, timeout), Terminale | `agents.json`, `chat-permissions.json`, `terminal-settings.json` |
| **Agenti** | rilevamento PATH della login shell, modelli locali, flag pericolosi rifiutati | logica in Rust, port di `AgentProvider` / `AgentDetector` |
| **Temi** | token JSON, system + TeamSystem, chiaro/scuro | stessi file in `Themes/` |
| **Stub che restano stub** | server MCP «veri» dentro Cortex, titolare delle Attenzioni oltre ai terminali | come oggi; si affrontano con i bot |

Fuori dalla parità, **dopo**: bot a livello di app (`spec-bot-v1.md`: SOUL/MEMORY, progetti abilitati, modalità, compiti tra bot, trigger a tempo).

---

## 5. UX (definita con Francesco sul prototipo)

*Rev. 3. Fonte: prototipo cliccabile `prototype-ux/` sul branch `ux-prototipo` (5/12/2026, commit da `713c9a9` a `ddc281c`), provato da Francesco giro per giro. Il prototipo è il riferimento visivo: i componenti React si possono riprendere, i dati finti no. Dove sotto c'è scritto **default, modificabile** è una scelta nostra in attesa di conferma.*

### 5.1 Struttura della finestra: due barre e un riquadro

- **Barra 1, stretta** (≈76 px, stile Slack/Discord), dall'alto: **Attenzioni** (badge con il numero), **In corso** (conteggio di ciò che gira adesso), poi la sezione **Progetti** (iniziali in un **quadrato**, pallino se qualcosa gira), la sezione **Bot** (icone **rotonde**; solo i fissati, quelli al lavoro e quelli che ti cercano, poi **«Tutti i bot (N)»** e **+ Nuovo bot**), in fondo **Impostazioni**. Il nome compare al passaggio e come etichetta breve.
- **Barra 2, contestuale** (richiudibile con **⌘B**). Per un progetto ha tre schede: **File**, **Agenti**, **Chat**. Sotto, la riga **Tema** e la sezione **Bot** (solo i bot abilitati su quel progetto, con le caselle). Per un bot è **la stessa barra**: File, Agenti, Chat, più **Progetti abilitati** (caselle) e **Impostazioni bot**.
- **Riquadro principale** a tutta larghezza: mostra **una cosa sola** (una chat, un file, una Sessione, la mappa Agenti, le Attenzioni) con molta aria. Larghezza di lettura ~720 px (dipende dal tema).
- Si riapre **dove eri rimasto**. Le Attenzioni sono evidenziate se ce ne sono.
- La vecchia sidebar unica **non** si porta in Tauri (nel prototipo serviva solo al confronto). *Default, modificabile.*

### 5.2 Chat di progetto (nello spirito di Claude Desktop)

- **Tante chat per progetto, leggere**: aprire un progetto riprende l'ultima chat; **+ Nuova chat** è un clic; il titolo nasce dal primo messaggio (rinominabile); in barra 2 si vedono **3–5 chat recenti**, le altre in **Archiviate** (richiudibile; si archiviano da sole dopo 4 giorni di inattività o a mano). Azioni: Rinomina, Archivia, **Duplica** («riparti da qui» con un riassunto).
- **Compositore che cresce**, **Invio invia, ⇧Invio va a capo**, il messaggio dell'utente compare **subito**, lo streaming è liscio e **senza salti di layout** (si aggiorna solo la coda del messaggio).
- Gli strumenti di un turno stanno in **una riga chiusa** («▸ 3 strumenti usati»), che si apre su richiesta.
- **Scroll ancorato in alto**: si segue il fondo solo se eri già in fondo.
- **Intestazione minima** (titolo); in basso un piè discreto: **«cartella: progetto · Lettura ▾»** (spazio di lavoro e modalità), con il proprietario del lock quando serve.
- Rifiuti di permesso: riquadro sotto il messaggio giusto, con **Consenti** e **Rimanda**, una volta sola.
- **@file** dal compositore per citare un file del progetto; un file si può aprire **affiancato** alla chat.

### 5.3 Terminale

- **Scheda separata accanto alla chat** (Chat · Terminale), non una voce a sé nella barra. *Default, modificabile* (nel prototipo c'era un interruttore per provare entrambe le soluzioni).
- Shell di login o agente (Claude, Codex, Qwen, Grok), **⇧Invio = ESC+CR**, Riapri con `--resume`, campanella o 8 s di silenzio → Attenzione.

### 5.4 Agenti e Sessioni

- La scheda **Agenti** in barra 2 è una lista breve: **In esecuzione** (con chi l'ha avviato), **Sessioni** (worktree, chiamate così: *default, modificabile*), terminali aperti, «Bot contemporanei» con coda, voci principali della mappa. Clic → dettaglio a destra.
- **Sessione** = worktree `cortex/<slug>` + agente + log + **diff**; **Approva** (merge `--no-ff`) / **Scarta**. Nel riquadro: passi, diff a blocchi, due pulsanti chiari.
- **Mappa del sistema agentico** (riquadro): schede raggruppate con conteggio e percorsi d'origine (Istruzioni, Agenti, Comandi, Skill, Hook, Server MCP con stato, Plugin e Marketplace, Pipeline), badge per piattaforma (Claude, Codex, Qwen, Cursor), stato vuoto «Nessun sistema agentico trovato». Dettaglio agente: Configurazione (frontmatter + file grezzo modificabile), Memorie (ricerca), Provenienza, Usato da, Giri recenti. Esploratore **Marketplace** (installati/disponibili, Installa/Aggiorna/Rimuovi).
- **In esecuzione ora**: striscia in cima alla mappa, vista globale da «In corso» e riquadro in cima alle Attenzioni. Per ogni cosa: **chi l'ha avviata** (bot, chat, utente da terminale, orario, altro agente), tempo trascorso, **Ferma**, clic → fonte.

### 5.5 Pipeline = cooperazione agentica

Non sono CI. Una pipeline è un **grafo di passi**, ognuno di un agente (del progetto, un bot, un sotto-agente), con frecce di **consegna** e frecce di **sfida** (es. AICyberSec → AIEngineer), **cancelli** con proprietario e schema **HITL / HOTL / COMMAND** (controlli IN/ON), **specifica viva**, **questions.md** (domande bloccanti con default) e **registro del notaio** (AINotary, voci incatenate con hash, «dove siamo»). Si vede come **lavagna** (nodi e frecce) più **linea del tempo** del giro in corso (fatto / in corso / in attesa del gate / bloccato, e chi lo esegue). **«Leggi con l'AI»**: inventario degli agenti di una cartella e pipeline proposta, con Accetta / Modifica / Scarta e «Debolezze trovate». Riferimento: AIPlanner del Foundry (plugin ai-native, marketplace agentic-foundry).

### 5.6 Bot

- **Un bot è una cartella** (`bots/<nome>/`: SOUL.md, MEMORY.md, bot.json, `istruzioni/`, `registro/`, `chats/`) e **si apre come un progetto** (stessa barra 2). Le impostazioni sono un modulo sopra `bot.json` (con il file grezzo accanto): piattaforma, modalità di permesso (Chiedi, Accetta modifiche, Approva per me, Accesso completo), trigger (chat + orari), memoria, budget giornaliero, «quanto può disturbarti» (tutto / solo urgenti / riepilogo giornaliero), tema, Pausa/Duplica/Archivia/Elimina.
- **Creazione**: «+ Nuovo bot» apre un foglio a passi (modello o «Descrivilo a parole» → bozza di SOUL.md; nome e aspetto; piattaforma con tabella delle capacità; permessi e memoria; progetti, **nessuno spuntato**; trigger; anteprima SOUL.md) che crea la cartella e apre il bot.
- **SOUL.md** ha una **Cronologia** (versioni con Ripristina). Dalla chat del bot, «d'ora in poi…» produce una **proposta di modifica** a SOUL.md (diff, Applica/Scarta).
- **MEMORY.md**: interruttore per bot, **default «propone e approvo io»** (le voci nuove restano in attesa con Approva/Scarta e un'Attenzione; l'altra modalità, «scrive da sola», le aggiunge con Annulla). *Default, modificabile.*
- **Scala a 50**: elenco «Tutti i bot» con ricerca, filtri (gruppo, progetto, stato attivo/in pausa/archiviato), spillo; per progetto un **massimo di bot contemporanei** con coda visibile; budget giornaliero; suggerimento «inattivo da 3 settimane: archiviare?».

### 5.7 Attenzioni unificate

Una sola pagina con tutto ciò che aspetta te (proposte dei bot, cancelli delle pipeline, memorie in attesa, terminali fermi, errori). Interruttore **per bot / per progetto**, righe di riepilogo richiudibili («Revisore: 6, 1 urgente»), in fondo «Non disturbano» (riepiloghi giornalieri e bot silenziati). In cima, il riquadro **In esecuzione ora**.

### 5.8 Temi con template

- Temi: **Chiaro**, **Scuro** (anche «come il sistema»), **TeamSystem** (token `teamsystem-tokens.css`, Roboto se installato, barra 1 blu brand, striscia di marca), **SacredSpace** (token `sacredspace-tokens.css`, Jost + EB Garamond locali, solo inchiostro e carta, angoli vivi, misura 62ch, variante Inversa, logo animato una volta).
- Scelta **globale** in Impostazioni con **schede di anteprima dal vivo**; **sovrascrivibile per progetto e per cartella bot** («Come l'app» o un tema). Il riquadro e la barra 2 seguono la cosa aperta; la barra 1 resta sul tema dell'app.
- Il tema porta il suo **template**: tipografia, raggi, spazi, logo, accento, applicati anche all'anteprima markdown e alla chat. **«Nuova nota da template»** per tema (letture dei design system, non file ufficiali).
- Compatibilità: gli id `system` e `teamsystem` sono quelli dell'app Swift; `sacredspace` è nuovo (l'app Swift, se lo trova in `projects.json`, ripiega su `system`).

### 5.9 Principi che restano vincoli

Arioso e leggero; etichette accanto alle icone; transizioni brevi (150–200 ms), niente scatti; nessun polling; nessun lavoro pesante sul thread dell'interfaccia; ogni stato non dipende dal solo colore.

---

## 6. Round (ognuno un prompt per Claude, spec in `impl/`)

Ordine deciso il 5/12 (t83u e spec bot rev. 2): **prima le chat di progetto stabili**, poi terminale e Sessioni, poi Attenzioni e file; i bot e la mappa agenti solo dopo. Ogni round ha la sua spec in `impl/Tn-*.md` con obiettivo, fuori scope, comandi IPC e tipi, struttura dei file, criteri di accettazione verificabili e rischi. Regole comuni in `impl/00-regole-comuni.md`.

| Round | Spec | Contenuto | Accettazione in breve |
|---|---|---|---|
| **T0** | `impl/T0-scaffold.md` | Tauri 2 + Vite/React/Tailwind in `tauri/`, cartella dati (`CORTEX_DATA_DIR`), protezione dei dati reali, lock di istanza, lettura `projects.json`, temi Chiaro/Scuro/TeamSystem/SacredSpace con token, guscio a due barre, modalità smoke | build e test verdi; smoke su `/tmp` che stampa il rapporto; nessuna scrittura fuori da `/tmp` |
| **T1** | `impl/T1-progetti-chat.md` | Progetti (aggiungi, rimuovi, tema) e **chat di progetto stabili**: un file per chat + indice, migrazione, stream-json via Channel, ripresa, riassunto, lock, permessi e rifiuti, timeout, Stop, UI stile Claude Desktop | i criteri della §5 di `spec-bot-v1.md` come test con CLI finto; bench streaming |
| **T2** | `impl/T2-terminale-sessioni.md` | PTY Rust + xterm.js (scheda accanto alla chat), agenti, resume, ⇧Invio; Sessioni worktree + log + diff + Approva/Scarta | test PTY e git su `/tmp`; stessi file `terminals/`, `sessions.json` |
| **T3** | `impl/T3-attenzioni-impostazioni.md` | Attenzioni unificate (`attentions.json`), raggruppamento, «In esecuzione ora»; Impostazioni (agenti, chat, terminale, temi con anteprima) | test di persistenza e raggruppamento; registro agenti come Swift |
| **T4** | `impl/T4-file-note.md` | File: albero, filtro, ⌘P, CodeMirror 6 (Live/Sorgente/Lettura), autosave, conflitti, watcher, note da template | primo fotogramma < 100 ms a 200 KB e 2 MB; 2000 note fuori dal thread UI |
| **T5** | `impl/T5-bot-cartella.md` | Bot come cartella (stessa barra 2), creazione, impostazioni, MEMORY con interruttore, SOUL con cronologia, MCP `cortex_*`, trigger a tempo, modalità, coda e budget, «Tutti i bot» | spec bot rev. 2 + prototipo; test sulle modalità con CLI finto |
| **T6** | `impl/T6-mappa-agenti.md` | Scoperta del sistema agentico nella cartella (istruzioni, agenti, comandi, skill, hook, MCP, plugin/marketplace), dettaglio agente, Marketplace, In esecuzione ora | scanner su fixture `/tmp`; nessuna rete; nessuna scrittura senza conferma |
| **T7** | `impl/T7-pipeline.md` | Pipeline di cooperazione (grafo, cancelli HITL/HOTL/COMMAND, questions.md, notaio), lavagna + linea del tempo, «Leggi con l'AI» | modello e notaio testati in Rust; esecuzione con CLI finto |
| **T8** | `impl/T8-parita-release.md` | Checklist di parità, prestazioni misurate, build Release, installazione affiancata | checklist firmata da Francesco; `.app` < 20 MB; RAM e avvio misurati |

Installazione dell’`.app` Tauri **solo dopo T8** e solo se l’app Swift non è in esecuzione, con backup. Fino ad allora si gira in build di debug con `CORTEX_DATA_DIR=/tmp/...`. Fino a T8 l'app Tauri **non scrive** nella cartella dati reale (sola lettura, vedi T0), salvo consenso esplicito.

---

## 7. Strategia del repo

**Raccomandazione: una cartella `tauri/` nello stesso repo** `fmondora/cortex`, senza toccare `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`. Un’unica storia, stesse regole di sicurezza, README aggiornato in testa («due gusci, stessi dati»). Non si crea un repo nuovo finché non lo chiedi.

L’app Swift in `~/Applications/Cortex.app` **resta quella quotidiana** fino alla parità (T8). Il round 11, se vorrai, si può installare nel frattempo (oggi non lo è). Le due app non vanno tenute aperte insieme in scrittura sulla stessa cartella dati (vedi lock di istanza).

**Firma (documentazione Tauri 2, `v2.tauri.app/distribute/sign/macos`):** per uso **locale** basta la firma *ad hoc* (`signingIdentity: "-"`, niente Apple ID). Su Apple Silicon l’app parte; a volte macOS chiede l’ok in Privacy e sicurezza. Per **darla ad altri** servono Developer ID e notarizzazione (`APPLE_ID`, password per app, `APPLE_TEAM_ID`). In v1 si resta sulla firma ad hoc, salvo che tu voglia già notarizzare.

---

## 8. Rischi e domande aperte

**Rischi tecnici**

- **WKWebView / xterm WebGL.** Issue aperte su ghosting con output tipo Claude Code in Tauri (xterm #5847, anche senza trasparenza in alcuni report) e rendering rotto su beta macOS in Safari (#5816; in xterm 6 l’addon Canvas non c’è più). Mitigazione: niente `allowTransparency`, prova WebGL, fallback immediato al renderer DOM, spike già in T0/T6.
- **`node-pty` non esiste qui.** Il PTY è solo in Rust. È un pezzo da fare bene (resize, segnali, `TERM`, UTF-8, gruppo di processi).
- **Renderer fullscreen di Claude** nel terminale (il messaggio «didn't finish starting»): resta un tema di PTY (dimensioni all’avvio, chiusura gentile, `TERM_PROGRAM=Cortex`, variabili). Va ripreso dal piano del prompt 11 / specifica, non sparisce da solo.
- **MCP.** Si continua a passarlo a Claude via flag e `.mcp.json` del progetto, come oggi. Non si reimplementa un host MCP nel WebView.
- **Eventi Tauri usati per sbaglio come stream.** La documentazione lo sconsiglia: chat e PTY solo su Channel.
- **Due app sui stessi JSON.** Senza lock di istanza si corrompono i file. Va messo prima delle prove «andata e ritorno».
- **`tauri-plugin-pty` immaturo.** Meglio un modulo nostro; il plugin è solo uno spike, **da verificare**.
- **Playwright sull’app vera, su macOS, non è ufficiale.** E2E reale = WebdriverIO. Playwright resta per i test veloci con IPC finto.

**Domande aperte (rev. 3: ciò che era aperto ha ora un default, modificabile)**

1. Note: **CodeMirror 6** (default). Tiptap solo se lo chiedi, accettando il rischio sulle note grandi.
2. **`tauri/` nello stesso repo**, su un branch `tauri` nato da `ux-prototipo` (= `main` + prototipo) (default).
3. v1 **solo macOS** (default).
4. Bundle id `dev.mondora.cortex.tauri`, nome «Cortex Tauri», affiancata alla Swift fino a T8 (default).
5. **Firma ad hoc** in locale (default); Developer ID e notarizzazione solo se servirà distribuirla.
6. Round 11 nell'app Swift: resta da decidere se installarlo (oggi non lo è). Tauri legge comunque sia il formato nuovo sia il vecchio.
7. Dopo T8: le due app **affiancate per un periodo**, poi si decide (default).
8. WebGL nel terminale: **fallback automatico al DOM**, con interruttore in Impostazioni › Terminale (default).
9. UX: definita sul prototipo (§5). Restano da confermare i *default, modificabili* segnati in §5: nome «Sessioni», terminale come scheda accanto alla chat, MEMORY.md «propone e approvo io», niente sidebar unica.

---

*Riferimenti verificati: Tauri 2 docs (eventi, Channel, plugin `shell`/`fs`/`notification`/`path`, WebDriver, firma macOS); crate `notify` / `notify-debouncer-full`; `portable-pty` via `tauri-plugin-pty` 0.3.1; issue xterm.js #5847 e #5816. Non verificato su una build nostra: RAM a riposo, avvio a freddo reale, WebGL sul tuo Mac, maturità quotidiana di `tauri-plugin-pty`, ponte Playwright community.*
