# T10a: la chat che diventa terminale, un limite ai processi agente, la cartella occupata

*Spec di implementazione, rev. 1, 6/12/2026. Regole comuni: `00-regole-comuni.md`. Seguito: `T10b-terminale-tema.md` (colori e messaggi tuoi), che usa il file `--settings` e il passo zero di questa spec. Richiesta di Francesco: «perché una chat non può essere anche terminale?», «per non avere 1000 processi claude attivi», «se ci sono due processi nello stesso repo sono su worktree diversi?».*

## Obiettivo

1. **Una chat è una sessione di Claude, con due viste.** La stessa conversazione si apre come Chat (resa da Cortex) o come Terminale (la TUI di Claude Code nel PTY). Si passa da una vista all'altra senza perdere il filo, perché sotto c'è lo stesso session-id.
2. **Un limite ai processi agente vivi.** Un agente fermo da troppo tempo va in pausa da solo, e oltre una soglia non se ne aprono altri senza mettere in pausa il più fermo. In pausa vuol dire che il processo è chiuso e il record resta: «Riapri» riprende con `--resume`.
3. **Due agenti nello stesso repo lavorano su worktree diversi, salvo scelta esplicita.** Se la cartella è occupata, la prima proposta è una nuova Sessione.

## Stato di partenza (accertato sul codice di T9)

- Chat: `Conversation.claude_session_id` + `session_started` (`chat/model.rs`). Ogni turno è un `claude -p` che **esce alla fine del turno** (`chat/runner.rs`): una chat ferma non tiene processi vivi.
- Terminale: `TerminalRecord.claude_session_id` + `claude_session_used`, `ClaudeLaunch::{New, Resume, ContinueLatest}` (`terminal/model.rs`). `interactive_arguments` passa `--session-id` / `--resume` / `--continue` (`terminal/command.rs`). I terminali Claude nuovi nascono già con un uuid minuscolo (`terminal/store.rs`).
- Un terminale agente **resta vivo finché non lo si chiude** o finché l'agente non esce. Non c'è nessuna chiusura per inattività: il silenzio di 8 s (`PtyEvent::Silence`) serve solo alle Attenzioni.
- Quindi i processi da limitare sono i **terminali agente**, non le chat.

## Fuori scope

- Leggere i transcript di Claude Code (`~/.claude/projects/…/<id>.jsonl`). Il divieto di `00-regole-comuni.md` e di T9 resta valido, e il formato è dichiarato interno (vedi «Testo dei turni nel terminale»).
- Codex, Qwen, Grok e Gemini come chat: il runner della chat è solo Claude. I loro terminali rientrano però nel limite della parte 2.
- Chat dei bot (i bot hanno già «Bot contemporanei» con la coda).
- Chat e terminale vivi **insieme** sulla stessa sessione.
- Shell semplici come chat.
- Colori del terminale, tema di Claude, segni sui messaggi tuoi: sono in T10b.

## 0. Passo zero (prima del resto, risultato nel README di `tauri/`)

Si verifica con la documentazione e con un giro a mano del CLI vero, fatto da Francesco o col Mac libero, con `HOME` e `CLAUDE_CONFIG_DIR` di prova in `/tmp`. Vale anche per T10b.

1. `--settings` con un blocco `hooks`, in modalità interattiva.
2. Gli hook dell'utente restano attivi: si sommano a quelli di `--settings` invece di essere sostituiti.
3. `--resume <id>` interattivo riprende una sessione nata con `-p`.
4. `--resume <id>` funziona lanciato da un'altra cartella (worktree) rispetto a quella in cui la sessione è nata.
5. (per T10b) `--settings` con `"theme": "light-ansi"` / `"dark-ansi"`.
6. (per T10b) Un tema personalizzato di Claude può ridefinire lo sfondo o il colore del messaggio utente, e si può caricare senza scrivere in `~/.claude` (plugin con `--plugin-dir` o altro).

Ogni punto che non regge ha un ripiego scritto: segnaposto senza testo (1, 2), pausa a silenzio (1, 2), «Riparti con un riassunto» (4), palette senza tema di Claude (5), decorazioni di xterm (6).

## 1. Chat ⇄ Terminale

### Modello

- Una **sessione di Claude** (session-id, confrontato senza distinguere maiuscole e minuscole) ha al massimo **un proprietario vivo** alla volta: un turno di chat in corso oppure un terminale vivo. Il registro dei proprietari vive in memoria, in Rust (`claude_session/owner.rs` o simile), con rilascio garantito (`Drop`) quando il processo finisce, viene fermato, va in crash o riceve SIGKILL. Motivo, dalla documentazione: due processi sulla stessa sessione scrivono nello stesso transcript, e alla ripresa «messages from one of them can be missing» (code.claude.com/docs/en/sessions). `--fork-session` non serve qui, perché la conversazione deve restare una.
- Le sessioni create con `-p` non compaiono nel selettore `/resume` né in `--continue`, ma si riprendono per id (stessa pagina). Cortex riprende sempre per id. Il passo zero verifica che un `claude --resume <id>` interattivo riprenda una sessione nata con `-p`.
- **Legame chat ↔ terminale**: nuova chiave opzionale `chatID` in `TerminalRecord`. Se manca, il comportamento è quello di oggi. Swift ignora le chiavi che non conosce: verificalo con una fixture.
- **Tratti nel terminale**: nuova chiave opzionale `terminalSpans` in `Conversation`, elenco di `{ terminalID, startedAt, endedAt? }` in ISO 8601. Serve a disegnare il segnaposto nella chat (sotto). Il formato di `Message` non cambia.

### Comportamento

- **«Continua nel terminale»** (azione della chat, nel menu della chat e nel piè):
  - apre un terminale Claude legato alla chat, nella **stessa cartella di lavoro** (progetto o Sessione);
  - lancia `Resume(id)` se `session_started`, altrimenti `New(id)` con l'id della chat;
  - usa la stessa modalità: `--permission-mode` (Lettura `default`, Plan `plan`, Modifica `acceptEdits`) e `--model` se impostato. Allowed/disallowed tools non si passano, perché nel terminale chiede Claude;
  - in Modifica prende il `WorkspaceEditLock` come in T2 (proprietario `terminale <id>`);
  - porta il riquadro sul tab Terminale e apre un tratto in `terminalSpans`.
  - Se c'è un turno in corso: rifiuto chiaro, «Turno in corso: aspetta che finisca o Ferma». Nessuna attesa automatica.
- **Mentre il terminale è vivo**, la chat mostra in fondo un riquadro «Aperta nel terminale · Vai al terminale · Torna alla chat», con il compositore disattivato. `send_chat` su quella sessione risponde `CortexError { kind: "sessionBusy" }`, con il proprietario.
- **«Torna alla chat»** (dal riquadro nella chat o dalla testata del terminale): chiusura gentile del PTY (SIGHUP → SIGTERM → SIGKILL, come T2), poi rilascio del proprietario e del lock, chiusura del tratto, compositore attivo. Il turno dopo parte con `-p --resume <id>`. Se l'agente esce da solo (`/exit`, crash), succede la stessa cosa senza clic.
- **Terminale Claude aperto da zero** (+ Nuovo terminale › Claude Code): alla prima riga inviata (`claude_session_used = true`) Cortex crea una `Conversation` con lo stesso `claudeSessionID` e `session_started = true`. Il titolo è quello del terminale, rinominabile, e il tratto è aperto. Da lì è una chat come le altre. I record vecchi con `ContinueLatest` (senza id) non si legano.
- **Elenco delle chat** (barra 2 › Chat): una chat con un terminale vivo ha l'icona `SquareTerminal` al posto di quella della chat. Il clic apre il tab Terminale su quel terminale. Le altre si aprono come oggi.
- **Segnaposto nella chat** per ogni tratto: una riga discreta fra i messaggi, «Nel terminale · 11:25–11:52». Sotto, in piccolo: «I turni di questo tratto stanno nella sessione di Claude: li vedi riaprendo il terminale.» Un tratto ancora aperto dice «Nel terminale da 11:25». Il riassunto locale di «Riparti con un riassunto» segnala che ci sono tratti senza testo.
- **Piè della chat**: se l'ultimo turno è stato nel terminale, «ultimo turno: terminale». I permessi del terminale erano quelli interattivi di Claude, non le regole di Cortex.

### IPC

Comandi:
- `continue_in_terminal(chatId, onData: Channel<Bytes>) -> TerminalId`
- `return_to_chat(chatId)`
- `claude_session_owner(claudeSessionId) -> Option<SessionOwner>`

Evento raro: `session-owner-changed { claudeSessionId, owner }`. `ChatSummary` porta `liveTerminalId?` e `TerminalRecord` porta `chatId?`. I tipi e gli esempi vanno in `ipc-samples/`, come da regole.

### Testo dei turni nel terminale: con gli hook, non col transcript

Cosa dice la documentazione di Claude Code (verificato il 6/12/2026):
- Il formato dei transcript `~/.claude/projects/…/<id>.jsonl` è **interno** e cambia tra versioni: «scripts that parse these files directly can break on any release» (code.claude.com/docs/en/sessions). Il file quindi non si legge, nemmeno con un'eccezione al divieto.
- La via ufficiale per leggere i messaggi è l'Agent SDK (`getSessionMessages()`), ma richiede Node o Python accanto all'app. Non si adotta in T10a.
- Gli hook ricevono `session_id` in input. `UserPromptSubmit` riceve il prompt, `Stop` riceve `last_assistant_message` (code.claude.com/docs/en/hooks). `--settings <file-o-json>` aggiunge chiavi per una sola esecuzione (code.claude.com/docs/en/cli-reference).

Da fare (*default, modificabile*):
- Il terminale Claude legato a una chat parte con `--settings <file in <data>/hooks/<terminalID>.json>`. Il file dichiara due hook, `UserPromptSubmit` e `Stop`, che lanciano `cortex-hook`, un piccolo eseguibile nel bundle senza rete. `cortex-hook` aggiunge una riga JSON (`kind`, `sessionId`, testo, ora) a `<data>/terminal-turns/<terminalID>.jsonl`. Cortex legge quel file, che è **suo**, quando il tratto si chiude, e mette i turni nella chat come messaggi con la chiave opzionale `via: "terminal"`. Gli strumenti usati e i permessi non vengono catturati: il segnaposto del tratto resta e dice «testo dei turni, non i passaggi».
- **Passo zero, prima di scrivere il resto:** prova col CLI finto e con la documentazione che (a) `--settings` accetta un blocco `hooks` in modalità interattiva e (b) gli hook dell'utente restano attivi, cioè si sommano invece di essere sostituiti. Il punto (a) non è dichiarato in modo esplicito: lo si deduce da una frase su `--bare` in code.claude.com/docs/en/headless. Se uno dei due non regge, niente cattura: resta il segnaposto e il README spiega perché.
- Se `cortex-hook` fallisce o il file manca, la chat mostra il segnaposto. Gli hook non bloccano mai Claude: escono con 0 anche se la scrittura fallisce.

## 2. Limite ai processi agente

### Regole

- **Si contano solo i terminali agente vivi** (Claude, Codex, Qwen, Grok, Gemini). Le shell no: possono girare un build lungo senza scrivere niente. I turni di chat nemmeno: sono brevi, finiscono da soli, hanno già lo Stop e il timeout. Si vedono però nel conteggio di «In corso».
- **Pausa per inattività.** Un terminale agente va in pausa quando aspetta te da N minuti (default **30**, Impostazioni › Terminale, da 5 a 240 oppure «mai») e intanto **non** è il tab visibile in una finestra a fuoco. La pausa è una chiusura gentile, come «Torna alla chat», e il record ha `stopReason: "idle"`.
  - **Claude:** «aspetta te» si ricava dagli hook ufficiali, iniettati con lo stesso `--settings` della parte 1. Il conto parte da `Stop` (fine della risposta) o da `Notification` con matcher `idle_prompt`, che scatta circa 60 s dopo la risposta se non hai scritto niente. Si azzera con qualunque input o con `UserPromptSubmit`. Con `Notification` / `permission_prompt` il terminale aspetta un permesso: si crea un'Attenzione e il conto parte da lì. Mentre Claude lavora (`UserPromptSubmit` arrivato e nessuno `Stop`) il terminale **non va mai in pausa**, nemmeno se tace.
  - **Senza hook** (gli altri agenti, oppure un passo zero fallito): N minuti senza byte in uscita e senza input. Mentre lavora, la TUI aggiorna lo spinner, quindi il silenzio dovrebbe voler dire che aspetta te. È un'ipotesi, da verificare.
- **Tetto.** Al massimo **6** terminali agente vivi in tutta l'app (Impostazioni › Terminale, da 1 a 20). La documentazione non fissa nessun limite di processi o sessioni per macchina: il tetto è una scelta di Cortex. Per il lavoro in parallelo la documentazione consiglia worktree separati, e questo in Cortex sono le Sessioni. Se se ne apre uno oltre il tetto:
  - va in pausa il più fermo fra quelli in silenzio da almeno 60 s e non visibili (`stopReason: "limit"`). Avviso breve: «Messo in pausa «Claude Code 2» (fermo da 14 min) · Riapri»;
  - se sono tutti attivi (output negli ultimi 60 s), **non si chiude niente**. Errore `agentLimit` con l'elenco e «Ferma» accanto a ciascuno. Mai uccidere un agente che sta lavorando.
- **Attenzione aperta** su un terminale che va in pausa (campanella, attesa di te): l'Attenzione resta e il testo diventa «Messo in pausa mentre aspettava te · Riapri». Riprendere ricostruisce il contesto, ma una richiesta di permesso in sospeso può essersi persa: lo dice il testo.
- **Riapri** usa `Resume(id)` per Claude e il comando di oggi per gli altri. Se il terminale è legato a una chat, riaprirlo apre un nuovo tratto.
- `stopReason` (`idle | limit | user | exited`) è una chiave opzionale in `TerminalRecord`. Le impostazioni nuove (`agentIdleMinutes`, `maxLiveAgents`) vanno in `terminal-settings.json`: se l'app Swift riscrive quel file, le perde e tornano i predefiniti. Documentalo.

### Interfaccia

- Barra 2 › Agenti › Terminali: stato «in pausa · inattivo» o «in pausa · tetto», con Riapri.
- «In corso»: «Agenti vivi: 3 di 6», più i turni di chat in corso.
- Impostazioni › Terminale: le due voci, con una riga che spiega che in pausa non si perde la conversazione.
- Le etichette nuove passano dal glossario di T9 (`tauri/src/ui/labels.ts`): «In pausa», «Continua nel terminale», «Torna alla chat».

## 3. Cartella occupata: prima una nuova Sessione

### Stato di partenza

- Chat in Modifica con la cartella occupata: il turno gira in **sola lettura** e lo dice (T1).
- Terminale agente con la cartella occupata: conferma, e con `force` parte **senza lock** (`terminal/store.rs`, `open`). Da lì Cortex non può impedirgli di scrivere.
- Le Sessioni nascono solo con un prompt e un agente (`start_session`) o da una pipeline (`create_for_pipeline`). Non esiste una Sessione «vuota» da usare come cartella di lavoro.

### Da fare

- **`create_workspace_session(projectId, title) -> Session`**: worktree `cortex/<slug>` dal branch corrente, senza agente, con gli stessi controlli di `create_session` (repo git, nomi unici). Il titolo viene dalla chat o dal terminale. Approva e Scarta funzionano come per le altre Sessioni.
- **Conferma del terminale agente** con la cartella occupata da `<proprietario>`. Tre pulsanti, in quest'ordine:
  1. **«Apri in una nuova Sessione»** (predefinito, Invio): crea la Sessione e apre lì il terminale, con il lock della worktree;
  2. «Parti comunque nella cartella del progetto» (il `force` di oggi), con il testo «Due agenti potranno modificare gli stessi file»;
  3. «Annulla».
- **Chat in Modifica con la cartella occupata**: prima del turno, una riga con «Usa una nuova Sessione» (predefinito) e «Questo turno in sola lettura». Non c'è un'opzione per scrivere senza lock: la chat passa dal runner di Cortex, quindi il lock vale davvero.
- **Modifiche non salvate in git**: la worktree nasce da `HEAD`, quindi le modifiche non committate nella cartella del progetto non ci sono. Se la cartella è sporca, la conferma lo dice in una riga («3 file modificati non sono nella nuova Sessione»). Non si fanno stash o copie automatiche.
- **Progetto senza git**: niente Sessione. Restano «Parti comunque» o la sola lettura, come oggi, e un testo che spiega perché manca la Sessione.
- **Una chat già iniziata non cambia cartella in silenzio.** Claude salva le sessioni per cartella di lavoro, e il passo zero verifica se `--resume <id>` funziona da un'altra cartella. Se funziona, la chat passa alla Sessione e riprende. Se non funziona, passa alla Sessione con «Riparti con un riassunto»: nuova sessione di Claude nella worktree, e la vecchia chat resta com'era. Una chat non ancora iniziata cambia cartella e basta.
- Lo stesso vale per «Continua nel terminale» (parte 1): il terminale eredita la cartella della chat. Se quella cartella è occupata da un altro, vale la conferma qui sopra.

## CLI finto

Estendere `tests/fixtures/fake-claude` con una modalità interattiva (senza `-p`), che:
- registra argv e cwd in `FAKE_CLAUDE_LOG`;
- stampa un prompt e fa l'eco delle righe;
- esce su `/exit`;
- con `FAKE_CLAUDE_SPINNER=1` scrive un carattere ogni 200 ms;
- altrimenti tace quando è fermo;
- se riceve `--settings <file>`, lo registra nel log e lancia i comandi degli hook dichiarati (`UserPromptSubmit` a ogni riga, `Stop` dopo l'eco, `Notification` con `idle_prompt` dopo `FAKE_CLAUDE_IDLE_MS`), con un JSON su stdin come quello documentato (`session_id`, `prompt`, `last_assistant_message`).

Durate corte nei test con un orologio iniettabile o con impostazioni in secondi solo nelle build di test.

## Criteri di accettazione

1. **Passo zero** scritto nel README, punto per punto, con l'esito e il ripiego scelto.
2. **Continua nel terminale.** Chat con `session_started`: l'argv del finto contiene `--resume <id>` e `--permission-mode` secondo la modalità, il cwd è la cartella di lavoro della chat, il record ha `chatID`, c'è un tratto aperto. `send_chat` risponde `sessionBusy`. Chat nuova: `--session-id <id>`.
3. **Torna alla chat.** Il PTY si chiude senza lasciare figli, il proprietario e il lock si liberano, il tratto si chiude. Il turno dopo ha `-p --resume <stesso id>`. Stesso risultato quando il finto esce da solo con `/exit`, va in crash o riceve SIGKILL.
4. **Mai due processi sulla stessa sessione.** Turno in corso → `continue_in_terminal` rifiuta. Terminale vivo → `send_chat` rifiuta. Test Rust con processi finti concorrenti.
5. **Terminale da zero.** Alla prima riga nasce una chat con lo stesso id, visibile in `list_chats` con `liveTerminalId`. Un record `ContinueLatest` non crea chat.
6. **Turni catturati.** Col finto, due righe nel terminale legato producono due coppie di messaggi nella chat con `via: "terminal"` alla chiusura del tratto. Il file degli hook sta solo in `<data>/hooks/`, i turni solo in `<data>/terminal-turns/`. Se `cortex-hook` esce con errore, Claude va avanti e la chat mostra il segnaposto.
7. **Formati.** `Conversation` e `TerminalRecord` senza le chiavi nuove si leggono come prima. Con le chiavi nuove fanno il giro completo in Rust, e una fixture in stile Swift (chiavi sconosciute) si decodifica.
8. **Nessuna lettura di `~/.claude/projects`.** Come in T9: HOME finto in `/tmp` con un `projects/` piantato apposta, test che fallisce se viene aperto.
9. **Pausa per inattività** (N = 1 s nei test).
   - Claude con hook: dopo `Stop` più N senza input, il terminale va in pausa con `stopReason: idle`, poi Riapri → `--resume`. Tra `UserPromptSubmit` e `Stop`, se tace, non va in pausa.
   - Senza hook: un agente silenzioso, senza input e non visibile va in pausa.
   - Non vanno mai in pausa: una shell silenziosa, un agente con `FAKE_CLAUDE_SPINNER=1`, un agente visibile in una finestra a fuoco. Con «mai» non va in pausa niente.
   - `permission_prompt` crea un'Attenzione.
10. **Tetto** (tetto = 2). Due agenti silenziosi: aprire il terzo mette in pausa il più fermo (`stopReason: limit`). Due agenti con lo spinner: il terzo riceve `agentLimit` e nessun processo viene chiuso.
11. **Cartella occupata.** In un repo fixture `/tmp` con la cartella presa da `chat <id>`:
    - un terminale agente propone la nuova Sessione per prima; sceglierla crea `cortex/<slug>`, apre il PTY con cwd nella worktree e prende il lock della worktree;
    - «Parti comunque» si comporta come il `force` di oggi;
    - una chat in Modifica propone la Sessione o la sola lettura, e non ha un'opzione per scrivere senza lock;
    - repo sporco: la conferma conta i file modificati; progetto senza git: nessuna opzione Sessione;
    - chat già iniziata: secondo l'esito del passo zero, ripresa con `--resume` nella worktree oppure «Riparti con un riassunto» con un nuovo id; la vecchia chat resta intatta.
12. **vitest.** Riquadro «Aperta nel terminale» con il compositore disattivato; icona nell'elenco; segnaposto del tratto (chiuso e aperto); stati «in pausa» in barra 2; conferma della cartella occupata con la Sessione per prima; voci in Impostazioni. Le etichette vengono dal glossario (il test di T9 resta verde).
13. **Smoke `CORTEX_SMOKE=chat-terminal`** (dati in `/tmp`, CLI finto): chat, «ciao», Continua nel terminale, riga nel PTY, Torna alla chat, secondo turno. Stampa `{"smoke":"ok","resumeInTerminal":true,"resumeInChat":true,"spans":1,"turnsCaptured":1,"leftoverProcesses":0}` ed esce con 0.
14. Gli smoke T0–T9 restano verdi. Verifica standard di `00-regole-comuni.md`.

## Rischi

- **Due processi sulla stessa sessione** = transcript corrotto o biforcato. L'unica difesa è il registro dei proprietari. Va testato con concorrenza vera, non solo con una sequenza.
- **Hook via `--settings`** sono dedotti dalla documentazione, non esempi espliciti. Il passo zero li verifica, e ognuno ha un ripiego.
- **Gli hook di Cortex accanto a quelli dell'utente**: se `--settings` li sostituisse invece di sommarli, Cortex spegnerebbe gli hook dell'utente. In quel caso niente hook, e si torna al silenzio.
- **Lo spinner come segnale di lavoro** resta un'ipotesi solo per i terminali senza hook. Mitigazioni: soglia alta di default (30 min) e «mai» disponibile.
- **`idle_prompt` scatta dopo circa 60 s e non è configurabile** (code.claude.com/docs/en/hooks): per la pausa basta, perché N si misura in minuti.
- **Una richiesta di permesso in sospeso** persa alla pausa: Claude riprende il contesto ma non il prompt interattivo. Lo dice l'Attenzione.
- **Worktree da `HEAD`** senza le modifiche non committate: è il comportamento giusto per isolare, ma sorprende. La conferma lo dice, e non si copia niente in automatico.
- **Chiavi nuove riscritte dall'app Swift**: si perdono senza errore. Accettato e documentato.

## Release e processi

Come T9: non chiudere l'istanza Release di Francesco né toccare i suoi processi. Nessun `claude` vero nei test. Se il bundle Release è in uso, costruisci in `src-tauri/target/release-t10a/`.
