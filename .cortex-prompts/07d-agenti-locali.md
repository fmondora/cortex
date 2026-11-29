Sei nel repo Cortex (~/wip/personal/cortex). Round 7d: Codex e Qwen devono usare MODELLI LOCALI (Ollama), non servizi cloud. HEAD di partenza: 6469052 (o successivo). Stesse regole: niente second-me, solo cartelle temporanee sotto /tmp o NSTemporaryDirectory per i test, niente sudo, nessun subagent/task/review in background (modalità -p: tutto inline e sincrono), solo SwiftUI/AppKit/Foundation nativi, messaggi in italiano, UN commit (due al massimo), non fare push. Nei test non lanciare mai i veri claude/codex/qwen/gemini/grok: usa solo lo script finto. Non stampare e non scrivere nei file del repo chiavi o token reali.

Contesto verificato a mano sulla macchina (Ollama su http://127.0.0.1:11434, modelli locali già scaricati, tra cui `gemma4:26b-a4b-it-q8_0` (veloce, MoE) e `qwen3.8:27b` (più lento, ragiona molto)):
- Codex oggi fallisce con «The 'gpt-5-codex' model is not supported when using Codex with a ChatGPT account», perché ~/.codex/config.toml imposta un modello cloud. Invocazione locale: `codex exec --oss --local-provider ollama -m gemma4:26b-a4b-it-q8_0 --sandbox workspace-write --color never -C {worktree} {prompt}` (si collega a Ollama, il flag -m sostituisce il modello del config.toml). Non usare modelli cloud (nomi con «-cloud» o simili) e non toccare ~/.codex/config.toml.
- Qwen oggi fallisce con «Missing API key for OpenAI-compatible auth». Invocazione locale: variabili d'ambiente `OPENAI_BASE_URL=http://127.0.0.1:11434/v1` e `OPENAI_API_KEY=local` (valore fittizio, Ollama non lo controlla) + `qwen --auth-type openai -m gemma4:26b-a4b-it-q8_0 --approval-mode auto-edit --output-format text {prompt}`. Verificato: crea il file richiesto.
- Ollama serializza le richieste: se l'utente ha un'altra sessione pesante aperta, l'agente può restare in attesa a lungo. Non è un bug dell'app.

1) Template di default
- Aggiorna nel registro i default di Codex e Qwen come sopra (modello di default `gemma4:26b-a4b-it-q8_0`, modificabile dall'utente in Impostazioni → Agenti come argomento). Qwen porta con sé le variabili d'ambiente di default indicate. I flag restano non-yolo (niente --yolo / bypass / danger-full-access).
- Migrazione: se `agents.json` esistente contiene ancora i vecchi default non modificati di Codex/Qwen, sostituiscili con i nuovi; se l'utente li aveva personalizzati, non toccarli. Test per entrambi i casi.

2) Variabili d'ambiente per provider
- Ogni provider può avere un dizionario di variabili d'ambiente (nome → valore), salvato in `agents.json` (retrocompatibile: file senza il campo = vuoto; aumenta la versione solo se serve e gestisci i vecchi file).
- Il processo dell'agente parte con l'ambiente ereditato + queste variabili (le variabili del provider hanno la precedenza). Resta: processo con array di argomenti, nessuna shell.
- In Impostazioni → Agenti, sotto gli argomenti, un editor semplice nome/valore con aggiungi/rimuovi; «Annulla modifiche» e «Ripristina default» devono coprire anche le variabili. Valida i nomi (solo [A-Za-z_][A-Za-z0-9_]*, niente duplicati).
- Maschera nella UI i valori dei nomi che contengono KEY, TOKEN, SECRET, PASSWORD (case-insensitive): campo protetto/puntini, con un pulsante per mostrare. NON scrivere mai questi valori nei log di sessione, nell'intestazione del log, nei messaggi di errore né negli screenshot di debug: nell'intestazione del log mostra i nomi delle variabili ma i valori mascherati per quelle sensibili. Nota che `OPENAI_API_KEY=local` è un valore fittizio ma va trattato come segreto comunque.
- Test: variabili passate al processo finto (lo script finto stampa un nome non sensibile e verifica che la sensibile non compaia nel log), mascheramento, validazione nomi, persistenza, retrocompatibilità.

3) Suggerimento nello stato «errore»
- Se le ultime righe del log (o il log completo) contengono segnali di autenticazione o modello, mostra nel pannello di errore un suggerimento breve e non invasivo sotto le righe d'errore, in italiano. Casi minimi: «model … not supported» / «not supported when using» → «Il modello configurato non è disponibile con questo account: in Impostazioni → Agenti usa un modello locale (es. gemma4:26b-a4b-it-q8_0)»; «Missing API key» / «API key» / «not logged in» / «401» / «unauthorized» → «Autenticazione mancante: per un modello locale imposta OPENAI_BASE_URL e una OPENAI_API_KEY fittizia in Impostazioni → Agenti»; «connection refused» / «ECONNREFUSED» / «Failed to connect» → «Ollama non risponde su 127.0.0.1:11434: avvialo e riprova».
- Funzione pura e testabile (log → suggerimento opzionale), con test per ciascun caso e per «nessun suggerimento» su un log neutro.

Requisiti finali:
- DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -project Cortex.xcodeproj -scheme Cortex -destination 'platform=macOS' -derivedDataPath /tmp/cortex-dd build test deve passare (oggi 219 test). Se aggiungi file, rigenera con XcodeGen.
- Committa. Non fare push.
- Alla fine riportami: cosa hai cambiato, hash del commit, esito build/test con numero di test, limiti e dubbi.
