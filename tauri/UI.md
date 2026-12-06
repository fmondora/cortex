# Uniformità dell'interfaccia (T9 §3)

Il glossario vive in [`src/ui/labels.ts`](src/ui/labels.ts): costanti (`L`), etichette composte con un
dato (`T`, con i loro modelli `TEMPLATES`), l'ordine unico dei tab (`PROJECT_PANE_TABS`,
`BOT_PANE_TABS`, `SIDEBAR_TABS`) e `chatTitle()`. Il controllo «un livello non ripete il padre» è in
[`src/ui/navCheck.ts`](src/ui/navCheck.ts) e lo usano sia `src/test/labels.test.tsx` sia lo smoke T9
nella finestra di prova (`noRepeats`).

Livelli, dall'alto: **cosa** (voce attiva della barra 1 = titolo della barra 2) › **sezione** (tab
della barra 2 = tab del riquadro) › **briciole** (dal livello sotto il tab) › **titolo** (`h1`).

## Glossario

| Concetto | Etichetta | Non più in UI |
|---|---|---|
| Conversazione con Claude o con un bot | Chat | «Conversazione», «Riprende la conversazione» |
| Titolo predefinito di una chat (su disco resta «Nuova conversazione», come Swift) | Nuova chat | «Nuova conversazione» |
| Worktree + agente di Cortex | Sessione / Nuova sessione | «Nuova sessione» come nome del tab |
| Processo Claude sotto una chat (messaggi) | sessione di Claude | «la stessa conversazione» |
| Avvio corrente dell'app | questa apertura | «questa sessione» |
| Voce di barra 1 e pagina di ciò che gira | In corso (`aria-label` «In corso: N» / «In corso: niente») | «In esecuzione: N», «Niente in esecuzione» |
| Striscia e sezione di ciò che gira adesso | In esecuzione ora | «In esecuzione» da sola |
| Mappa del sistema agentico (tab) | Agenti | — |
| Voce che apre la mappa (barra 2), ritorno nelle briciole | Mappa | «Mappa del sistema», «Mappa della cartella», «Agenti» come briciola |
| Impostazioni (app o bot) | Impostazioni | «Impostazioni bot», «Impostazioni di X» |
| Elenco dei bot | Tutti i bot (N) (visibile in barra 1: «Tutti (N)», `aria-label` intero) | — |
| Marketplace | Marketplace | — (nessun «Plugin e Marketplace» nel codice di T9) |

## Inventario: prima e dopo

| Dove (file) | Prima (T8 / T9 primo passaggio) | Dopo |
|---|---|---|
| Barra 1 (`shell/Rail.tsx`) | Attenzioni, In corso (`aria-label` «In esecuzione: N»), PROGETTI, BOT (maiuscoletto), Tutti (N) senza `aria-label` (titolo «Tutti i bot (N)»), Nuovo bot, Aggiungi progetto, Impostazioni | Attenzioni, In corso («In corso: N»), Progetti, Bot (sentence case), «Tutti (N)» visibile con `aria-label` «Tutti i bot (N)», Nuovo bot, Aggiungi progetto, Impostazioni; tutte da `L`/`T` |
| Barra 2 progetto, tab (`shell/Sidebar2.tsx`) | File · Agenti · Chat (`aria-label` «Sezione del progetto») | **Chat · File · Agenti** («Sezioni del progetto»), da `SIDEBAR_TABS` |
| Barra 2 › Chat (`chat/ChatList.tsx`) | Nuova chat, Chat recenti, ARCHIVIATE (N), titoli «Nuova conversazione» | Nuova chat, Chat recenti, Archiviate (N), titolo predefinito mostrato «Nuova chat» |
| Barra 2 › Agenti (`agentic/AgenticSide.tsx`, `sessions/AgentsList.tsx`) | Mappa del sistema / Mappa della cartella, Marketplace, IN ESECUZIONE, SESSIONI, TERMINALI | Mappa (progetto e bot), Marketplace, In esecuzione ora, Sessioni, Terminali (sentence case) |
| Barra 2 › File (`shell/Sidebar2.tsx`, `bots/BotSidebar.tsx`) | Apri veloce | Apri veloce (da `L`) |
| Barra 2, coda (`shell/Sidebar2.tsx`, `bots/BotSidebar.tsx`) | BOT (maiuscoletto), Tema | Bot, Tema |
| Barra 2 bot, tab (`bots/BotSidebar.tsx`) | File · Agenti · Chat («Sezione del bot») | **Chat · File · Agenti** («Sezioni del bot») |
| Barra 2 bot, sezioni in più (`bots/BotSidebar.tsx`) | ORA, PROPOSTE IN ATTESA · N, COMPITI, REGISTRO, PROGETTI ABILITATI, «Impostazioni bot», Tema | Ora, Proposte in attesa · N, Compiti, Registro, Progetti abilitati, **Impostazioni**, Tema |
| Riquadro progetto, tab (`shell/MainPane.tsx`) | Chat · Terminale · File · Agenti, più «Sessione» o «**Nuova sessione**» | Chat · Terminale · File · Agenti, più «**Sessione**» (sempre), da `PROJECT_PANE_TABS` |
| Riquadro bot, tab (`bots/BotPane.tsx`) | Chat · File · Agenti · Impostazioni | uguale, da `BOT_PANE_TABS` |
| Chat, titolo (`chat/ChatPane.tsx`) | `h1` = titolo o «**Chat**» (Chat › Chat); stato vuoto `h2` «Nessuna chat, ancora» | `h1` = titolo della chat («Nuova chat» se predefinito); senza chat l'`h1` è «Nessuna chat, ancora» |
| File, titolo e briciole (`files/FilesPane.tsx`, `files/FileTree.tsx`) | `h1` «**File**» sotto il tab File; briciole «progetto / **file**» | niente `h1` che ripeta il tab; briciole dalla cartella del progetto («bottega / note / …») |
| Agenti, briciole (`agentic/AgenticPane.tsx`) | «Progetto › **Agenti** › pagina», l'ultima uguale all'`h1` («Marketplace › Marketplace») | sulla Mappa nessuna briciola; sotto, solo «‹ Mappa»; il nome della pagina sta solo nell'`h1` |
| Agenti, titoli (`agentic/AgenticPane.tsx`, `pipelines/*.tsx`) | «Il sistema agentico di X» / «Cosa c'è nella cartella di X», nome dell'agente, Marketplace, nome della pipeline, «Leggi con l'AI · X» | uguali, da `T` (e `L.marketplace`) |
| Nuova sessione (`sessions/NewSession.tsx`) | `h1` «Nuova sessione» = tab «Nuova sessione» | tab «Sessione», `h1` «Nuova sessione»; aperta, `h1` = titolo della Sessione |
| Impostazioni del bot (`bots/BotPane.tsx`) | tab «Impostazioni», `h1` «Impostazioni di X» | tab «Impostazioni», `h1` = nome del bot |
| Pagine della barra 1 (`attention/*.tsx`, `bots/AllBots.tsx`) | `h1` Attenzioni, In corso, Tutti i bot (N); sezioni in maiuscoletto (ASPETTANO TE, NON DISTURBANO, IN ESECUZIONE ORA) | stessi `h1` da `L`/`T`; sezioni in sentence case |
| Pannello Impostazioni (`shell/Settings.tsx`) | IMPOSTAZIONI (maiuscoletto) | Impostazioni |
| Stati vuoti (`shell/MainPane.tsx`, `App.tsx`) | Bot non trovato, Nessun progetto ancora, Scegli un progetto, Cortex non è partito | uguali, da `L` |
| Altri titoletti in maiuscoletto (`sessions/SessionPane.tsx`, `pipelines/PipelinePane.tsx`, `chat/ChatFooter.tsx`, `bots/NewBotSheet.tsx`, `files/FilesPane.tsx`) | PASSI, MODIFICHE, DOVE SIAMO ADESSO, MODALITÀ, CARTELLA, passi del foglio, ALTRI TEMI | sentence case (resta in maiuscolo solo il badge «Urgente») |
| Testi con «sessione»/«conversazione» (`shell/ReadOnlyBanner.tsx`, `shell/Settings.tsx`, `agentic/AgenticPane.tsx`, `src-tauri/src/settings.rs`, `chat/store.rs`, `agents/store.rs`, `bots/NewBotSheet.tsx`) | «valgono solo per questa sessione», «Claude continua la stessa conversazione», «argomenti per continuare la conversazione», «Riprende la conversazione» | «questa apertura», «Si continua la stessa sessione di Claude», «argomenti per continuare la Sessione», «Riprende la chat» |

Il «dopo» non ha ripetizioni padre/figlio (verificato da `labels.test.tsx` e dallo smoke T9 in cinque
viste: Chat, File, Mappa, «Leggi con l'AI», Nuova sessione) né sinonimi fuori glossario fra le voci di
navigazione.

## Icone

Lasciate come sono: `Sparkles` (skill) e `WandSparkles` («Leggi con l'AI») sono concetti diversi;
`MessageSquare` resta solo in «Usato da» (le righe delle chat in barra 2 non hanno icone, come le altre
righe della barra). Nessuna icona rappresentava lo stesso concetto in due modi.

## Fuori dal controllo automatico

- Le schede della mappa («Istruzioni», «Agenti», «Comandi», …) sono `h2` di contenuto: la scheda
  «Agenti» (i subagent) sta sotto il tab «Agenti» ma non è un livello di navigazione, e il controllo
  guarda solo l'`h1`.
- I testi di contenuto (righe delle Attenzioni, messaggi, nomi di file, titoli scelti dall'utente) sono
  dati: il test li accetta se coincidono con i dati della fixture. Una chat che l'utente chiama
  «Chat» resta «Chat».
