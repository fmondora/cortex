Sei nel repo Cortex (~/wip/personal/cortex, app macOS SwiftUI, Swift 6, macOS 15+). Round 6. HEAD di partenza: 1fa25fe. Un commit separato per ciascun blocco A, B, C, D (messaggi in italiano), ognuno con unit test (Swift Testing). Se aggiungi file o cambi project.yml rilancia `xcodegen generate` e committa anche Cortex.xcodeproj.

REGOLA ASSOLUTA: non aprire, leggere, elencare, copiare né usare come fixture o test il percorso ~/wip/teamsystem/second-me (né alcuna sua copia). Per test manuali e automatici usa SOLO cartelle temporanee create da te sotto /tmp o in NSTemporaryDirectory. Non toccare ~/Library/Application Support/Cortex/projects.json reale e non lasciare l'app aperta. Non usare sudo.

VINCOLO: restare leggeri. Solo SwiftUI/AppKit nativi, nessuna dipendenza esterna, nessuna WebView, nessun polling/Timer ricorrente. File su disco sempre Markdown puro.

IMPORTANTE (modalità -p): NON usare subagent in background, task in background, review in background né Task/agent paralleli. Fai tutto inline e in modo sincrono nella tua sessione, e termina solo quando hai finito tutto. Non lanciare processi che restano vivi dopo la tua uscita.

A) Salvataggio che preserva i byte non modificati (commit A)
Osservato: dopo autosave/salvataggio il newline finale del file cambia (viene aggiunto o tolto). Autosave e salvataggio manuale devono preservare esattamente i byte non modificati dall'utente. In particolare il newline finale resta com'era: se il file finiva con \n continua a finire con \n, se finiva con \r\n continua con \r\n, se non aveva newline finale continua a non averlo. Le terminazioni di riga CRLF/LF esistenti non vengono normalizzate; BOM UTF-8 eventuale conservato. Trova la causa radice (es. trimming/aggiunta di "\n" nel binding, NSTextView, serializzazione o confronto con lastLoaded) e correggila lì.
Test: round-trip apri→modifica una parola in mezzo→salva su file con \n finale, con \r\n finale, senza newline finale, con CRLF ovunque, con BOM: confronto byte per byte che solo il tratto modificato cambia. Apri senza modificare → nessuna scrittura (mtime invariato).

B) Cartelle vuote nella Knowledge che non spariscono (commit B)
Osservato: una cartella vuota sparisce dall'albero Knowledge dopo uno spostamento (mv esterno da Terminale o spostamento dentro l'app). Una cartella vuota deve restare visibile nell'albero dopo mv esterno e dopo spostamento in-app. Le cartelle create nell'app devono essere vere directory su disco, così sopravvivono al riavvio (nessuno stato solo in memoria). Correggi la scansione/aggiornamento FSEvents in modo che le directory vuote siano nodi dell'albero.
Test: in /tmp crea progetto con cartella vuota → scansione la include; mv esterno della cartella vuota (e di una cartella che contiene solo una sottocartella vuota) → dopo il refresh appare al nuovo percorso e non a quello vecchio; spostamento in-app → idem; cartella creata dall'app esiste su disco e una nuova scansione "a freddo" (simula riavvio) la ritrova.

C) Review avversariale delle modifiche del round 5 (commit C, solo se trovi bug)
Fai TU, inline nella tua sessione (nessun subagent, nessuna review in background), una review avversariale dei commit 15bd72b, 0d7c1e8, 7977bb6 (gestione conflitto, rinomina esterna, editor live preview). Cerca attivamente: race tra autosave/debounce e FSEvents, scritture su disco senza modifica reale, testo esterno che entra nel buffer sporco, rinomina confusa con salvataggio atomico, textStorage.string diverso dal contenuto del file, restyling non incrementale, crash su range fuori limite (emoji, CRLF, documento vuoto, ultima riga senza newline), click checkbox su range errato, undo che rompe lo stato sporco. Per ogni bug REALE: test di regressione che fallisce prima, poi la correzione. Non correggere cose ipotetiche né fare refactor estetici. Nel messaggio finale elenca i punti verificati e i bug trovati/corretti (anche se nessuno).

D) «Avvia sessione» nella vista Sessioni/Agenti, stile Orca (commit D, eventualmente più commit)
Ciclo di vita worktree per task, SENZA lanciare ancora Claude o alcun agente.
- Se il progetto è un repo git: pulsante «Avvia sessione» → l'utente inserisce un titolo del task → Cortex crea il branch cortex/<slug> (slug ASCII minuscolo dal titolo, univoco: aggiungi -2, -3… se esiste) dal branch corrente come base, e un git worktree in <repo>/../.cortex-worktrees/<nome-progetto>/<slug>.
- git va eseguito con Process (/usr/bin/git, argomenti come array), MAI tramite shell; cattura stdout/stderr e mostra errori leggibili. Nessuna operazione git sul thread principale.
- Riga sessione: titolo, branch, stato («in corso», «ti aspetta» = pronta per la review, «completata»), con azione per segnarla «ti aspetta». Mostra il riepilogo diff rispetto al branch base (file cambiati, +/− righe, da `git diff --numstat <base>...<branch>` o equivalente, inclusi i cambi non committati nel worktree).
- «Approva e unisci»: solo dopo conferma dell'utente (alert), fa merge nel branch base con --no-ff; se il merge fallisce o ci sono conflitti, annulla (merge --abort), lascia tutto intatto e mostra l'errore. Se va a buon fine rimuove il worktree e il branch e segna la sessione «completata». Rifiuta se il repo principale ha modifiche non committate.
- «Scarta»: dopo conferma rimuove worktree e branch (anche se ha modifiche, dopo avviso esplicito).
- Persistenza sessioni in ~/Library/Application Support/Cortex (file sessions.json separato, versionato); nei test usa una directory temporanea iniettata. Al caricamento, riconcilia con `git worktree list --porcelain` (worktree sparito → segnala).
- Nessun polling: aggiorna stato/diff all'attivazione della finestra/app e su eventi FSEvents del worktree (con debounce).
- Progetto non git: pulsante disabilitato con spiegazione (tooltip/testo «Il progetto non è un repository git»).
- Accessibilità: label VoiceOver per pulsanti e stati.
Test con repo git temporanei veri (git init in NSTemporaryDirectory, commit iniziale): slug e unicità; creazione branch+worktree nel percorso atteso; diff summary dopo modifica in worktree; approva → merge commit --no-ff presente sulla base, worktree e branch rimossi; merge con conflitto → abort e stato invariato; scarta → rimossi; persistenza round-trip sessions.json; progetto non git → avvio non disponibile.

Requisiti finali:
- DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -project Cortex.xcodeproj -scheme Cortex -destination 'platform=macOS' -derivedDataPath /tmp/cortex-dd build test deve passare (oggi 154 test) dopo OGNI blocco.
- Aggiorna README (sessioni/worktree, limiti noti).
- Committa ogni blocco. Non fare push.
- Alla fine riportami: causa radice di A e B, esito della review C (punti verificati, bug trovati e corretti), cosa hai fatto in D, hash dei commit, esito build/test con numero di test, limiti e dubbi.
