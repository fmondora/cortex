Sei nel repo Cortex (~/wip/personal/cortex, app macOS SwiftUI, Swift 6, macOS 15+). Round 7. HEAD di partenza: 77e68db. Un commit separato per ciascun blocco A e B (B può essere diviso in più commit coerenti), messaggi in italiano, ognuno con unit test (Swift Testing). Se aggiungi file o cambi project.yml rilancia `xcodegen generate` e committa anche Cortex.xcodeproj.

REGOLA ASSOLUTA: non aprire, leggere, elencare, copiare né usare come fixture o test il percorso ~/wip/teamsystem/second-me (né alcuna sua copia). Per test manuali e automatici usa SOLO cartelle temporanee create da te sotto /tmp o in NSTemporaryDirectory. Non toccare ~/Library/Application Support/Cortex/projects.json né sessions.json reali e non lasciare l'app aperta. Non usare sudo.

VINCOLO: restare leggeri. Solo SwiftUI/AppKit/Foundation nativi, nessuna dipendenza esterna, nessuna WebView, nessun polling/Timer ricorrente.

IMPORTANTE (modalità -p): NON usare subagent in background, task in background, review in background né Task/agent paralleli. Fai tutto inline e in modo sincrono nella tua sessione, e termina solo quando hai finito tutto. Non lanciare processi che restano vivi dopo la tua uscita. Nei test NON lanciare mai i veri claude/codex/qwen/gemini: usa solo script finti.

A) Etichette dei pulsanti della sessione che non si troncano mai (commit A)
Osservato nel test UI del round 6 (finestra 1090×720): nel dettaglio sessione i pulsanti mostrano «Segna «ti aspett…» e «Approva e unis…». Nessuna etichetta deve essere troncata, alla larghezza minima della finestra e a quelle tipiche. Usa un layout adattivo: ViewThatFits (riga intera → due righe/griglia → icona + etichetta breve → solo icona), oppure un layout che va a capo; l'azione primaria («Approva e unisci») resta riconoscibile e prominente. Ogni pulsante ha un tooltip (.help) col testo completo e una label VoiceOver completa anche quando mostra solo l'icona. Applica lo stesso criterio alle altre barre di pulsanti del dettaglio che rischiano il troncamento. Test: dove possibile funzioni pure per la scelta della variante in base alla larghezza disponibile; più un test che verifica che ogni azione abbia help e accessibilityLabel non vuoti. Nel messaggio finale indica la larghezza minima della finestra e come l'hai verificato.

B) Agenti dentro le sessioni (commit B, eventualmente più commit)
All'avvio di una sessione l'utente sceglie l'agente che lavorerà nel worktree e scrive il prompt del task.

Registro provider (modello dati Codable, modificabile in Impostazioni → Agenti; i default sotto sono quelli verificati sul Mac dello sviluppatore il 28/11/2026):
- Claude Code — `claude` (trovato 2.1.332). Default: `claude -p <prompt> --permission-mode acceptEdits --allowedTools "Bash Edit Write Read Glob Grep"` (allowedTools è UN argomento con gli spazi), env `CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS=60000`.
- Codex — `codex` (trovato codex-cli 0.140.0-alpha.2). Default: `codex exec --sandbox workspace-write --color never -C <worktree> <prompt>`.
- Qwen Code — `qwen` (trovato 0.15.10, installato via nvm). Default: `qwen --approval-mode auto-edit --output-format text <prompt>` (prompt posizionale one-shot; -p è deprecato).
- Gemini CLI — `gemini` (NON installato sul Mac: deve risultare disabilitato con spiegazione). Default documentato: `gemini -p <prompt> --approval-mode auto_edit`.
- Grok Build (xAI) — `grok` (trovato grok 1.0.92 in ~/.grok/bin, che potrebbe non essere nel PATH dell'app: il rilevamento via login shell deve trovarlo). Default: `grok -p <prompt> --permission-mode acceptEdits --cwd <worktree> --output-format plain --no-alt-screen`. Vietati di default `--always-approve` e `--permission-mode bypassPermissions`.
- Personalizzato — template di comando definito dall'utente: eseguibile + array di argomenti con segnaposto {prompt} e {worktree}; MAI interpretato da una shell.
VIETATO di default qualunque flag «salta tutti i permessi»/yolo (es. --dangerously-skip-permissions, --dangerously-bypass-approvals-and-sandbox, --yolo, --approval-mode yolo, -s danger-full-access, --always-approve, --permission-mode bypassPermissions). Se l'utente li aggiunge in Impostazioni, mostra un avviso rosso esplicito. Test che verifica che nessun default li contenga.

Rilevamento (lazy, una sola volta per avvio app, mai sul main thread): risolvi il PATH reale dell'utente eseguendo una volta la login shell ($SHELL -l -c 'echo $PATH' o equivalente, con timeout di qualche secondo), poi cerca gli eseguibili in quel PATH e leggi `--version` (con timeout). Cache in memoria; pulsante «Rileva di nuovo» in Impostazioni. Solo i provider installati sono selezionabili; gli altri disabilitati con il motivo («non trovato nel PATH»). Mostra la versione trovata.

Esecuzione:
- Process con executableURL = percorso assoluto risolto e arguments = array (nessuna interpolazione in stringhe shell, nessun /bin/sh -c). currentDirectoryURL = worktree della sessione. Ambiente = ambiente dell'app + PATH risolto + env del provider. stdin chiuso (/dev/null) per non restare in attesa di input.
- stdout e stderr scritti in streaming su un file di log per sessione in ~/Library/Application Support/Cortex/logs/<session-id>.log (nei test directory iniettata), con intestazione (comando mostrato con argomenti quotati per lettura, orario di avvio) e piè (exit code, durata).
- Visualizzatore log nel dettaglio sessione leggero: append-only, nessun polling, letture tramite FileHandle.readabilityHandler (o DispatchSource sul file), autoscroll che si ferma se l'utente scorre in su, limite di righe in memoria (es. ultime 5.000) per restare leggeri.
- Stati: «in corso» mentre il processo gira; exit 0 → automaticamente «ti aspetta» e aggiornamento del riepilogo diff; exit ≠ 0 → nuovo stato «errore» con le ultime righe del log ben visibili; pulsante «Riprova» che rilancia con lo stesso prompt.
- «Ferma»: SIGTERM, poi SIGKILL dopo 5 s se ancora vivo; stato risultante «interrotta». Termina l'intero gruppo di processi figli se possibile (es. processo in un proprio process group) così non restano orfani.
- Gli agenti in esecuzione sopravvivono al cambio di vista/progetto ma non all'uscita dell'app: all'uscita chiedi conferma se ci sono agenti attivi e fermali; al riavvio le sessioni che risultavano «in corso» con agente diventano «interrotta».
- Persistenza in sessions.json (versione incrementata, migrazione dalla v1): provider, prompt, stato, percorso log, exit code.
- Approva e unisci / Scarta disabilitati mentre l'agente gira.
- UI: il foglio «Avvia sessione» ha titolo, scelta agente (con versione o motivo di disabilitazione), area di testo per il prompt, e un'opzione «Solo worktree (nessun agente)» che mantiene il comportamento del round 6.

Test (con repo git temporanei veri e uno script agente FINTO scritto dal test in NSTemporaryDirectory, chmod +x, che stampa righe su stdout/stderr, scrive un file nel cwd ed esce 0 o 1, o dorme a lungo per il test di stop):
- costruzione degli argomenti per ogni provider (array esatto, prompt con spazi/virgolette/newline passato come singolo argomento, nessuna shell), segnaposto del Personalizzato;
- nessun default con flag pericolosi;
- rilevamento con PATH finto (provider presente/assente, versione letta, timeout);
- exit 0 → «ti aspetta», file creato nel worktree e diff aggiornato; exit 1 → «errore» con ultime righe;
- log: contiene stdout e stderr, intestazione e piè con exit code;
- Ferma: SIGTERM → interrotta; script che ignora SIGTERM → SIGKILL dopo il timeout (rendi il timeout iniettabile per non far durare il test 5 s);
- riavvio: sessione «in corso» persistita → «interrotta»;
- migrazione sessions.json v1 → nuova versione.

Requisiti finali:
- DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -project Cortex.xcodeproj -scheme Cortex -destination 'platform=macOS' -derivedDataPath /tmp/cortex-dd build test deve passare (oggi 180 test) dopo OGNI blocco.
- Aggiorna README (agenti supportati, flag di default, sicurezza, limiti noti).
- Committa ogni blocco. Non fare push.
- Alla fine riportami: cosa hai fatto per blocco, larghezza minima verificata per A, argomenti esatti di default per ogni provider, hash dei commit, esito build/test con numero di test, limiti e dubbi.
