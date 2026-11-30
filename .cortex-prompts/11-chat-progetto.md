Sei nel repo Cortex (~/wip/personal/cortex). Round 11: stabilizzazione delle chat di progetto (Conversazioni › chat stream-json con Claude Code). L'utente usa già le chat per lavorare, ma dice che non sono ancora stabili. Prima dei bot (round futuri) le chat devono funzionare SEMPRE, non solo nel caso facile. HEAD di partenza: 11cf941 (o successivo).

Regole:
- NON aprire, elencare, leggere né copiare ~/wip/teamsystem/second-me (è il progetto reale dell'utente) né la sua memoria ~/.claude/projects.
- Prove a mano e test SOLO su fixture sotto /tmp (es. /tmp/cortex-v11-fx, già creata: repo git di prova con README.md, a.txt, docs/nota.md) o NSTemporaryDirectory.
- NON avviare l'app Cortex. NON toccare ~/Library/Application Support/Cortex né le preferenze reali di Cortex: l'utente la sta usando, e i test devono usare cartelle temporanee. Verifica che nessun test scriva lì.
- NON toccare né terminare i processi `claude`, `qwen`, `codex` dell'utente.
- Niente sudo. Nessun subagent, task o review in background: in modalità -p tutto va fatto inline e in modo sincrono.
- Solo SwiftUI/AppKit/Foundation nativi. Nessuna dipendenza nuova (resta solo SwiftTerm). Nessuna WebView, nessun polling: si usano eventi, osservazione e un timer singolo riarmato.
- Etichette in italiano, design system esistente.
- Nessuna chiave o token reale in file o log.
- Nei test non lanciare mai il vero `claude`: solo uno script finto che emette JSONL. Per le verifiche a mano descritte sotto puoi usare il vero `claude -p` SOLO dentro /tmp/cortex-v11-fx, con prompt banali.
- Al massimo DUE commit, messaggi in italiano. Non fare push.
- NON rompere nulla di ciò che c'è: workspace (cartella principale o worktree), modalità Lettura/Plan/Modifica, `WorkspaceEditLock`, permessi del round 9 (Bash, MCP, server di progetto, riquadro dei rifiuti con Consenti/Rimanda, predefiniti per progetto), terminale SwiftTerm del round 10, Sessioni. I test esistenti devono restare verdi.

CONTESTO:
- Il tester non ha potuto fare la prova dal vivo dell'app installata stasera: lo schermo del Mac era bloccato. Questo round si basa su una lettura del codice attuale e sui criteri di accettazione della specifica (sezione «Stabilizzazione chat di progetto»).
- Cosa c'è oggi (Cortex/Stores/ConversationStore.swift, Cortex/Services/ClaudeChatRunner.swift, Cortex/Services/ClaudeStreamParser.swift, Cortex/Models/Conversation.swift, Cortex/Views/Conversations/*):
  - più chat per progetto, ma TUTTE in un solo file `conversations/<projectID>.json`, riscritto per intero a ogni evento completato;
  - testo in streaming non salvato (save: false) fino al blocco completato;
  - `--session-id` al primo messaggio e `--resume` quando `sessionStarted`;
  - `sessionNotFound` con il suggerimento «Nuova sessione», che riparte SENZA contesto;
  - `validateWorkspace` solo all'invio: se il worktree non c'è più, la chat torna DA SOLA alla cartella principale in sola lettura;
  - lock rilasciato in `finish` e `fail`;
  - rifiuti accodati a fine turno;
  - nessun timeout di inattività: se `claude` resta appeso, lo spinner gira all'infinito;
  - lista delle chat con Rinomina ed Elimina, senza Archivia né Duplica;
  - tipi di errore `generic`, `claudeNotFound`, `notAuthenticated`, `rateLimited`, `sessionNotFound`, `launch`.
- Prima di cambiare comportamento, LEGGI questi file e conferma o correggi queste osservazioni nel resoconto finale.

0) Isolamento dei dati (per le prove dal vivo del tester)
- Variabile d'ambiente `CORTEX_DATA_DIR`: se presente, TUTTI gli store (progetti, sessioni, agenti, conversazioni, terminali, permessi predefiniti, temi) usano quella cartella al posto di ~/Library/Application Support/Cortex, e `UserDefaults(suiteName: "cortex-data-dir")` al posto di `.standard`.
- Senza la variabile non cambia nulla.
- Test: con la variabile impostata, nessun percorso risolto punta ad Application Support.
- Documentalo nel README («Prove isolate»).

1) Persistenza: un file per chat
- Nuovo layout:
  - `conversations/<projectID>/<chatID>.json`, un file per chat, versionato, con scrittura atomica;
  - `conversations/<projectID>/index.json` con id, titolo, workspace, modalità, `updatedAt`, `archived` e stato dell'ultimo turno.
- Lista: la lista legge solo l'indice. La storia si carica quando apri la chat, o quando serve per un turno.
- Migrazione dal file unico attuale:
  - una volta, all'apertura del progetto;
  - backup `<projectID>.pre-v11-<stamp>.bak.json`;
  - nessun messaggio perso;
  - idempotente: se si interrompe a metà, alla riapertura riprende senza duplicare.
  - Test con fixture vera: copia un file nel formato attuale, generato dai test esistenti, NON preso dall'Application Support reale.
- File corrotto: un singolo file di chat corrotto viene messo da parte (`.corrotto-<stamp>.json`) con un avviso nella lista, e le ALTRE chat si aprono normalmente. Se l'indice è corrotto o assente, si ricostruisce dai file delle chat.
- Salvataggio: si salva solo la chat che cambia. Durante lo streaming il testo parziale si salva al massimo ogni 2 s, con una scrittura differita riarmata e NON un timer periodico. Così, dopo un crash o un SIGKILL dell'app, resta quasi tutto il testo già arrivato, marcato «interrotto» alla riapertura.
- Test: roundtrip, migrazione, corruzione isolata, indice ricostruito, parziale salvato.

2) Chat multiple
- Lista ordinata per ultima attività. Ogni riga mostra titolo, workspace (icona del ramo se è un worktree), modalità e indicatore «sta rispondendo». Le archiviate stanno in una sezione richiudibile «Archiviate».
- Azioni: Rinomina, Archivia/Ripristina, «Duplica come nuova chat» (copia la storia visibile, nuovo id di sessione, primo turno con il riassunto del punto 3) ed Elimina (con conferma, come oggi).
- Isolamento: 3 chat dello stesso progetto con turni alternati e concorrenti non si scambiano mai testo, eventi, rifiuti o id di sessione. Test con lo script finto, che emette un marcatore diverso per ogni processo e ritardi casuali, ripetuto più volte.

3) Ripresa
- Dopo il riavvio dell'app, il messaggio successivo usa `--resume` con lo stesso id (test sugli argomenti esatti).
- Se Claude risponde che la sessione non esiste (`sessionNotFound`), oltre a «Nuova sessione» c'è «Riparti con un riassunto».
  - Fa partire una nuova sessione e antepone al messaggio un riassunto costruito LOCALMENTE e in modo deterministico, senza chiamare un modello: ultimi N scambi utente/assistente, testo troncato, al massimo ~4.000 caratteri, con l'intestazione «[Contesto ripreso da Cortex]».
  - Test sul riassunto.
- VERIFICA A MANO in /tmp/cortex-v11-fx (Claude Code installato, versione da annotare):
  - il testo esatto dell'errore di `--resume <uuid inesistente>`;
  - cosa succede con `--session-id` di una sessione già esistente;
  - se `--resume` funziona da un'altra cartella.
  - Aggiorna l'euristica di `claudeFailureKind` con i testi veri e usa campioni salvati in /tmp come fixture dei test. Non indovinare.

4) Spazio di lavoro
- L'intestazione mostra sempre il percorso effettivo del turno.
- Se la Sessione del worktree viene unita, scartata o eliminata MENTRE la chat è aperta, la chat lo scrive subito con un messaggio di sistema. Si usa l'osservazione di SessionStore, non il polling.
- La chat NON cambia cartella da sola: l'invio resta bloccato con un avviso e due pulsanti, «Passa alla cartella principale (sola lettura)» e «Scegli un altro worktree». Questo sostituisce lo spostamento automatico di oggi.
- Un turno già in corso su un worktree che sparisce finisce come «interrotto», con una spiegazione.
- Test: verifica con un file creato nella fixture che la cartella in cui lavora Claude (cwd del processo finto) sia quella mostrata.

5) Permessi e riquadro dei rifiuti
- Per ogni turno al massimo UN riquadro dei rifiuti, sotto la risposta di quel turno. Niente duplicati dopo Riprova, «Rimanda» o «Consenti».
- «Consenti» aggiunge la regola e rilancia con `--resume`. Il secondo turno ha la regola negli argomenti: test sugli argomenti esatti.
- Cambiare i predefiniti del progetto vale solo per le chat NUOVE. Le esistenti cambiano solo con «Usa i predefiniti del progetto».
- Test di regressione per ognuno dei punti sopra.

6) Lock di scrittura
- Il lock si rilascia SEMPRE: fine normale, Stop, crash del processo, SIGKILL del processo finto, chat eliminata o archiviata durante il turno, cambio di workspace durante il turno, uscita dall'app (`stopAll`).
- Due chat in Modifica sulla stessa cartella: la seconda gira in sola lettura e lo dice indicando chi tiene il lock. Quando il lock si libera, il turno successivo della seconda torna in Modifica senza azioni manuali.
- L'intestazione mostra chi possiede il lock: questa chat, un'altra chat (con titolo e clic per aprirla), un terminale o una Sessione.
- Test per ogni caso.

7) Stati d'errore e turno bloccato
- Ogni caso finisce con un messaggio d'errore leggibile nella chat, con un'azione suggerita e un pulsante quando ha senso (Riprova, Nuova sessione, Riparti con un riassunto, Impostazioni › Agenti):
  - CLI assente;
  - login scaduto;
  - limite d'uso (con orario di ripristino);
  - sessione inesistente;
  - processo che esce con codice diverso da zero senza `result`;
  - processo ucciso da un segnale;
  - righe JSON malformate o sconosciute (si saltano senza crash; se sono tante, compare un avviso con il conteggio);
  - solo stderr;
  - cartella di lavoro sparita.
- Timeout di inattività: un SOLO timer per turno, riarmato a ogni evento dello stream, con valore predefinito 120 s modificabile in Impostazioni › Chat. Quando scatta, il turno mostra «Nessuna risposta da 2 min» con «Ferma» e «Continua ad aspettare». Non uccide nulla da solo.
- Il pulsante Stop è attivo per tutta la durata di qualsiasi turno.
- «Copia diagnostica» nel menu della chat copia negli appunti:
  - versione di Cortex e di Claude Code;
  - argomenti dell'ultimo turno (senza variabili d'ambiente);
  - codice d'uscita o segnale;
  - ultime 20 righe di stderr;
  - workspace;
  - chi teneva il lock.
  - NIENTE token né contenuti dell'ambiente.
- Test con lo script finto per ogni caso.

8) Stop e concorrenza
- Stop termina il gruppo di processi entro 2 s (SIGTERM, poi SIGKILL). Il testo arrivato resta visibile, marcato «interrotto», e viene salvato.
- 3 chat in streaming insieme: la coalescenza dei delta è per chat e il main thread non si blocca. Test di logica: nessuna scrittura su disco per ogni delta e al massimo una scrittura ogni 2 s per chat.

9) Test, README e resoconto
- Swift Testing per tutta la logica, con script finto e fixture /tmp. Esegui più volte i test nuovi di concorrenza e tempi, senza sleep fissi: usa orologi o attese su eventi.
- Il comando seguente deve passare, con il numero di test riportato:
  `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -project Cortex.xcodeproj -scheme Cortex -destination 'platform=macOS' -derivedDataPath /tmp/cortex-dd build test`
- Ricorda `xcodegen` dopo aver aggiunto file.
- Aggiorna il README: Conversazioni › Chat (file per chat, migrazione, archivio, ripresa e riassunto, errori, timeout, diagnostica, «Prove isolate» con `CORTEX_DATA_DIR`).
- Committa. Non fare push.
- Alla fine riportami:
  - quali osservazioni del CONTESTO erano corrette e quali sbagliate;
  - testi d'errore veri verificati a mano e versione di Claude Code;
  - design scelto per file e indice e per la migrazione;
  - cosa cambia nell'interfaccia;
  - hash del commit;
  - esito di build e test con il numero di test;
  - limiti e dubbi;
  - una CHECKLIST per la prova dal vivo del tester (passi concreti, da fare con `CORTEX_DATA_DIR=/tmp/...` su /tmp/cortex-v11-fx), uno per ogni criterio dei punti 1–8;
  - cosa NON hai potuto vedere girare (l'interfaccia dal vivo).
