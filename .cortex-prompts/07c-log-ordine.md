Sei nel repo Cortex (~/wip/personal/cortex). Round 7c, follow-up del blocco agenti (commit 917f96e e successivi). HEAD di partenza: 727795c. Stesse regole: niente second-me, solo cartelle temporanee sotto /tmp o NSTemporaryDirectory per i test, niente sudo, nessun subagent/task/review in background (modalità -p: fai tutto inline e sincrono), solo SwiftUI/AppKit/Foundation nativi, un commit (eventualmente due se la correzione e i test lo richiedono), messaggi in italiano, non fare push. Nei test non lanciare mai i veri claude/codex/qwen/gemini/grok: usa solo lo script finto.

Problema osservato: nella suite completa, `exitOneIsAnErrorWithTheLastLinesAndRetryRunsTheSamePromptAgain` (AgentSessionTests.swift:117) è fallito una volta: `lines.last` era «riga 1» invece di «qualcosa è andato storto». Tre riesecuzioni isolate e una suite completa successiva sono passate. Ipotesi: stdout e stderr arrivano da due handler e le scritture sul log non sono serializzate, quindi l'ordine delle righe (e il momento in cui `failureLines` viene letto) non è deterministico. Non mascherare il problema allungando i timeout o rendendo l'asserzione più permissiva senza correggere la causa.

1) Serializza le scritture del log dell'agente
- Tutte le append su disco (stdout, stderr, intestazione, piè) passano da UNA sola coda/serial queue. L'ordine di arrivo dentro ciascun flusso è conservato; tra i due flussi l'ordine è quello in cui i chunk sono arrivati agli handler, mai un incrocio di byte a metà riga.
- Se è economico, marca ogni riga per flusso (es. prefisso o metadata), così il visualizzatore e i test possono distinguerle. Non cambiare il contenuto visibile all'utente se non è necessario: un prefisso discreto tipo «stderr: » va bene solo se lo documentato e i test lo prevedono; in alternativa tieni il testo identico e registra il flusso a parte.
- Trova la causa radice (due FileHandle readabilityHandler che scrivono in parallelo? il piè scritto prima che i pipe arrivino a EOF? failureLines letto prima che entrambi i flussi siano scaricati?) e correggila lì.

2) Lo stato «errore» mostra le ultime righe solo dopo che entrambi i pipe sono arrivati a EOF
- Prima di chiudere il log, scrivere il piè e passare a «errore» (o «ti aspetta» / «interrotta»), attendi che stdout e stderr siano stati letti fino a EOF e che le scritture in coda siano flushate su disco. Solo allora aggiorna `failureLines` / lo stato. Lo stesso vale per exit 0: il log è completo prima del cambio di stato.

3) Rendi deterministico `exitOneIsAnErrorWithTheLastLinesAndRetryRunsTheSamePromptAgain`
- Lo script finto, in questo test, deve scrivere su UN solo flusso (stdout o stderr), OPPURE l'asserzione deve aspettare che entrambi i pipe siano a EOF prima di leggere le ultime righe — e a quel punto l'ordine atteso è stabile perché le scritture sono serializzate.
- Non «aggiusta» il test accettando un ordine qualunque delle due righe: dopo la correzione l'ordine deve essere riproducibile.
- Aggiungi un test che lo script finto scrive in sequenza su stdout e su stderr e verifica l'ordine (e, se hai aggiunto la marca di flusso, che le marche coincidano).

Requisiti finali:
- DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -project Cortex.xcodeproj -scheme Cortex -destination 'platform=macOS' -derivedDataPath /tmp/cortex-dd build test deve passare (oggi 218 test).
- Committa. Non fare push.
- Alla fine riportami: causa radice, cosa hai cambiato, hash del commit, esito build/test con numero di test, limiti e dubbi.
