# Cortex

App nativa macOS (SwiftUI, Swift 6, macOS 15+, una sola dipendenza esterna: SwiftTerm per il terminale) per tenere insieme più progetti: note Markdown, server MCP, sessioni Claude Code, conversazioni e segnalazioni.

Stato: **scaffolding**. Struttura, navigazione, lettura e modifica delle note, sessioni su worktree git e agenti da riga di comando dentro le sessioni sono reali; il resto è stub.

## Struttura

```
project.yml              specifica XcodeGen (il .xcodeproj è generato ma versionato)
Cortex/
  App/                   entry point, menu e scorciatoie, azioni su progetti e note
  Models/                Project, KnowledgeNote (solo metadati), NoteDocument (nota aperta), ProjectStatus,
                         WorktreeSession (+ AgentRun), AgentProvider (registro agenti, argomenti, flag pericolosi),
                         MCPServer, AgentSession (stub), Conversation (+ ChatMode, ChatWorkspace), ChatPermissions
                         (permessi, regole, proposte dai rifiuti, marcatore ◇), TerminalSession (TerminalProgram,
                         TerminalRecord, TerminalSettings), Attention, navigazione
  Stores/                ProjectStore (JSON), KnowledgeStore (metadati note), NoteEditorModel (nota aperta,
                         modalità Live/Sorgente/Lettura), ProjectFileMonitor (watcher del progetto selezionato), SessionStore (sessions.json, worktree,
                         agenti in esecuzione), AgentStore (agents.json, rilevamento), LogFollower (log in append),
                         ConversationStore (chat per progetto, turni), ConversationArchive (conversations/<progetto>/<chat>.json + index.json), WorkspaceEditLock
                         (blocco di scrittura per cartella), ChatPermissionDefaults (chat-permissions.json), TerminalStore (terminali per
                         progetto, processi vivi in background, terminals/<id>.json, terminal-settings.json), ActivityStore
                         (MCP e attenzioni stub in memoria; reali le attenzioni dei terminali)
  Services/              KnowledgeScanner, NoteParser (wikilink/tag), NoteFileService (lettura/scrittura atomica,
                         conflitti, nomi univoci), Debouncer, ProjectWatcher (FSEvents + filtro eventi puro),
                         MarkdownHighlighter (Sorgente), LiveMarkdownParser (Live: blocchi e intervalli, puro),
                         KnowledgeTree (albero cartelle, funzione pura), MarkdownBlockParser, MarkdownInline,
                         DateText (date in it_IT), FolderPicker, StubData, Git (Process verso /usr/bin/git),
                         WorktreeService (slug, branch + worktree, diff, merge --no-ff, scarto), AgentDetector (PATH della
                         login shell, eseguibili, --version con timeout), AgentProcess (Process, log, SIGTERM/SIGKILL al gruppo),
                         ClaudeStreamParser (righe stream-json → eventi, puro), ClaudeChatRunner (turno della chat),
                         ProcessGroup (segnali e terminazione a gradini dei gruppi di processi, agenti e terminali),
                         TerminalCommandBuilder (comando del terminale e quoting da shell, puro), TerminalActivity
                         (euristica «ti aspetta», pura)
  Theme/                 DesignTokens (token Codable, colori hex/system, tipografia, spaziature, raggi),
                         ThemeStore (temi inclusi + personalizzati, scelta app/progetto), TerminalPalette (colori del
                         terminale dai token, palette ANSI a 16 colori)
  Resources/Themes/      theme-system.json, theme-teamsystem.json: solo token, nessun asset
  Views/
    Root/                NavigationSplitView a tre colonne, colonna centrale e dettaglio
    Sidebar/             elenco progetti con badge delle attenzioni aperte
    Knowledge/           elenco note + MCP, dettaglio nota (Lettura), editor NSTextView TextKit 1 (Live e
                         Sorgente), LiveMarkdownStyler (attributi incrementali), LiveTextView (decorazioni, clic)
    Sessions/            sessioni su worktree git (elenco, foglio «Avvia sessione», dettaglio con agente, log, diff, unisci/scarta)
    Conversations/       terminali e chat con Claude Code (elenco, «Nuova conversazione», dettaglio del terminale,
                         SwiftTermHost: l'unico file che importa SwiftTerm; chat in streaming, spazio di lavoro,
                         modalità, blocco, Permessi, riquadro dei rifiuti)
    Attentions/          segnalazioni
    Settings/            Impostazioni (⌘,): Aspetto (tema, import di token da JSON), Agenti, Chat e Terminale
    Common/              componenti condivisi a token (pill, chip tag, badge, pallini, intestazioni), barra d'azioni adattiva
CortexTests/             Swift Testing: ProjectStore, KnowledgeScanner (anche lettura lazy), NoteParser,
                         MarkdownBlockParser, NoteFileService, NoteDocument (autosave, conflitti), Debouncer
                         (clock manuale), MarkdownHighlighter, ProjectStatus, DateText, navigazione, nessuna
                         scrittura spuria (anche con NSTextView vero), filtro eventi FSEvents, decisioni sulla
                         nota aperta, monitor con watcher finto e con FSEventStream vero, conflitti con buffer
                         sporco, rinomina esterna (decisione pura + `mv` in /tmp), parser/styler Live,
                         round-trip del testo, caselle, restyling incrementale, benchmark su 2 MB, fedeltà ai
                         byte (newline finale, CRLF, BOM, anche con tasti veri e il percorso completo dell'app),
                         cartelle vuote (scansione, mv esterno con FSEvents vero, spostamento in-app, riavvio),
                         sessioni worktree con repository git veri in cartelle temporanee, barra d'azioni (scelta della
                         forma, layout SwiftUI vero e app intera a 980 pt), agenti (argomenti, flag pericolosi, rilevamento
                         con PATH finto, esecuzione con uno script agente finto: exit 0/1, log, SIGTERM/SIGKILL, riavvio,
                         migrazione di sessions.json), messaggi di seguito (argomenti per continuare, turni, «Riprova» di un seguito,
                         worktree sparito, merge durante l'uscita), log in append, chat (parser stream-json su una fixture
                         ridotta, righe spezzate e UTF-8 tagliato, riconciliazione delta/blocco, Claude finto: argomenti,
                         --session-id/--resume, errori, Ferma senza orfani, persistenza, blocco di scrittura), terminali
                         (argomenti esatti per programma, ambiente, quoting anche con un vero /bin/sh, euristica d'attesa,
                         palette e contrasto, persistenza e .bak, pty SwiftTerm senza finestra con script finti: buffer,
                         uscita, ESC+CR con cat -v, stessa vista al cambio di schermata, SIGHUP/SIGTERM/SIGKILL senza orfani,
                         blocco di scrittura, «Riapri» con --resume/--session-id/--continue, Attenzioni con clock manuale,
                         nessun timer ripetuto nei sorgenti). Mai il vero claude, codex, qwen o grok.
```

## Build e test

```sh
brew install xcodegen          # solo se manca
xcodegen generate              # dopo aver modificato project.yml o aggiunto file
DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer \
  xcodebuild -project Cortex.xcodeproj -scheme Cortex -destination 'platform=macOS' build test
```

L'app non è sandboxed (deve leggere cartelle arbitrarie) ed è firmata ad hoc per l'uso locale.

### Prove isolate

Con la variabile d'ambiente `CORTEX_DATA_DIR` **tutti** gli store (progetti, sessioni e log, agenti, conversazioni, terminali, permessi predefiniti delle chat, temi) usano quella cartella al posto di `~/Library/Application Support/Cortex`, e le preferenze (`UserDefaults`, anche `@AppStorage`) stanno nella suite `cortex-data-dir` al posto di quella standard. Senza la variabile non cambia nulla. Serve a provare dal vivo senza toccare i dati veri:

```sh
mkdir -p /tmp/cortex-prova
CORTEX_DATA_DIR=/tmp/cortex-prova /tmp/cortex-dd/Build/Products/Debug/Cortex.app/Contents/MacOS/Cortex
```

Si aggiunge come progetto una cartella di prova (es. `/tmp/cortex-v11-fx`). Per ripartire da zero basta cancellare `/tmp/cortex-prova` e `defaults delete cortex-data-dir`. I test non usano mai la cartella reale (cartelle temporanee; l'app che li ospita parte con store temporanei).

**Plugin di SwiftTerm.** SwiftTerm (dalla 1.19) compila con un plugin di build, `SwiftTermBuildInfoPlugin`, che legge i metadati git del proprio checkout e genera due sorgenti (versione e tabella terminfo per XTGETTCAP); gira nella sandbox dei plugin, in sola lettura sul pacchetto, senza rete. Xcode chiede una volta di approvarlo («Trust & Enable»); da riga di comando, senza approvazione, `xcodebuild` si ferma su «Validate plug-in». L'approvazione è legata al commit fissato (`b30669619244453a66b14a6b10ec859e3016d6fd`, tag v1.99.4) e sta in `~/Library/org.swift.swiftpm/security/plugins.json` (aggiornando SwiftTerm va ridata). In alternativa: `xcodebuild … -skipPackagePluginValidation`.

## Dipendenze

Una sola, approvata per il terminale: **[SwiftTerm](https://github.com/migueldeicaza/SwiftTerm) 1.99.4** (licenza MIT, © Miguel de Icaza e autori di xterm.js), via Swift Package Manager con versione esatta (`exactVersion` in `project.yml`), prodotto `SwiftTerm`, vista AppKit nativa `LocalProcessTerminalView` (nessuna WebView). Il pacchetto è già in modalità Swift 6: compila con la concorrenza stretta del progetto senza `@preconcurrency` né impostazioni speciali. La risoluzione elenca anche `swift-argument-parser`, `swift-png` e `h`: servono solo a eseguibili del pacchetto (Termcast) o alle piattaforme non Apple e non vengono collegati all'app. L'uso è isolato in `Cortex/Views/Conversations/SwiftTermHost.swift`; il resto dell'app parla col protocollo `TerminalHosting`.

## Scorciatoie

| Tasto | Azione |
|---|---|
| ⌘N | Nuova nota (nella cartella selezionata o in quella della nota selezionata, altrimenti nella root) |
| ⇧⌘N | Nuova cartella (stessa regola) |
| ⌘O | Aggiungi progetto |
| ⌘S | Salva la nota aperta (c'è comunque l'autosalvataggio) |
| ⌘E | Modalità successiva della nota aperta: Live → Sorgente → Lettura → Live |
| ⌘-clic | (Live) apre il `[[wikilink]]` nella nota collegata o il link esterno nel browser |
| clic su una casella | (Live) spunta / toglie la spunta di `- [ ]` |
| ⌘F | Filtra note (passa a Knowledge e mette il focus sul campo); dentro un terminale: cerca nel terminale |
| ⌘1…⌘4 | Sezioni del progetto |
| ⌘, | Impostazioni (tema, agenti, chat, terminale) |
| ⌘R | Rileggi la Knowledge dal disco |

## Cosa è reale

- **Progetti**: aggiunta con NSOpenPanel (anche più cartelle insieme), rimozione dalla lista senza toccare il disco, persistenza in `~/Library/Application Support/Cortex/projects.json`. Un file illeggibile viene rinominato `projects.corrupt-<timestamp>.json` invece di essere sovrascritto.
- **Knowledge**: scansione ricorsiva dei `.md`/`.markdown` (ignora `.git`, `node_modules`, `.obsidian` a qualunque profondità), titolo da frontmatter → H1 → nome file, `[[wikilink]]` e `#tag` stile Obsidian (anche `tags:` nel frontmatter), rendering Markdown a blocchi con wikilink cliccabili tra note.
- **Cartelle**: la lista note è un albero espandibile che rispecchia le cartelle del progetto (stesse esclusioni). Cartelle prima, poi note, in ordine naturale; ogni cartella mostra quante note contiene, sottocartelle comprese. Le cartelle vuote compaiono (anche annidate, anche dopo un `mv` da Terminale o un riavvio): la scansione legge le directory, non solo i percorsi delle note. Non compaiono le cartelle nascoste e quelle che contengono direttamente file diversi dalle note (codice, immagini), a meno che contengano note. «Sposta in ▸» nel menu contestuale di una cartella la sposta (anche vuota) nella root o in un'altra cartella: su disco è un `mv` della directory, l'albero si aggiorna subito e la nota aperta al suo interno viene salvata prima e segue il nuovo percorso. Il filtro lavora sull'albero: restano solo le cartelle con risultati, aperte; svuotandolo torna l'espansione di prima. Nuova nota / nuova cartella dal menu contestuale di una cartella, dal pulsante in toolbar (menu «Nuovo») o dal menu File. La sezione MCP resta sotto l'albero.
- **Editor, tre modalità** (controllo segmentato in toolbar con etichette VoiceOver, ⌘E per passare alla successiva; la scelta si ricorda fra un avvio e l'altro):
  - **Live** (predefinita): live preview stile Obsidian su `NSTextView` nativo. Titoli `#`…`######` con dimensione e peso, **grassetto**, *corsivo*, ~~barrato~~, `codice inline` monospaziato su sfondo, blocchi ``` monospaziati su fondo pieno, elenchi puntati (pallino) e numerati con rientro delle righe a capo, citazioni `>` con barra laterale, `[testo](url)` come link, `[[wikilink]]` e `#tag` come chip con i colori del tema, `---` come separatore, frontmatter YAML attenuato. I marcatori (`#`, `**`, `*`, `` ` ``, `[[ ]]`, `>`, `- [ ]`, `](url)`) sono nascosti (font minuscolo e colore trasparente) tranne nei paragrafi della selezione, dove la sintassi grezza compare attenuata; spostando il cursore si ristilizzano solo i paragrafi che entrano o escono. Le caselle `- [ ]`/`- [x]` sono cliccabili: il clic cambia solo quel carattere (modifica vera: undo e autosalvataggio). ⌘-clic su un wikilink apre la nota (stessa risoluzione della Lettura), su un link `http`/`https`/`mailto` lo apre nel browser; gli altri schemi sono ignorati.
  - **Sorgente**: il testo grezzo monospaziato con l'evidenziazione leggera di prima (titoli, wikilink, tag, codice inline).
  - **Lettura**: il render puro di sempre.
  - **Gli stili sono solo attributi**: la stringa nell'editor è sempre identica al contenuto del file (nessun carattere sostituito, nessun attachment). Live e Sorgente sono lo stesso editor: cambiare modalità cambia solo gli attributi, non il testo, e non scrive. Gli attributi si ricalcolano solo per i paragrafi modificati, più i blocchi multi-riga che cambiano contesto (aprire o chiudere un ``` ristilizza il blocco interessato).
  - Undo di sistema, autosalvataggio 1 s dopo l'ultimo tasto (un'unica attesa, nessun timer ricorrente), ⌘S per salvare subito, salvataggio anche cambiando nota e uscendo dall'app; se in quel momento la nota non si può salvare (conflitto aperto, disco non scrivibile) le modifiche finiscono in una copia di recupero «Nome (copia).md» e Cortex lo segnala. Una nota che è un link simbolico (es. `CLAUDE.md → AGENTS.md`) si salva sulla destinazione: il link resta un link. Scrittura atomica nella codifica originale del file (UTF-8 per i file nuovi; se il testo non è rappresentabile, ad esempio un'emoji in un file Windows-1252, si passa a UTF-8). Indicatore «Modificata/Salvata» in toolbar. **Si scrive su disco solo se il testo, ricodificato, è diverso byte per byte dall'ultimo contenuto letto o scritto**: aprire, sfogliare, cambiare modalità, chiudere, o modificare e poi annullare non toccano il file (né mtime né inode); un file mai modificato non subisce normalizzazioni (fine riga CRLF/CR, BOM, codifica Latin-1, newline finale). Un file modificato cambia solo nel tratto toccato: newline finale (`\n`, `\r\n` o assente), fine riga esistenti e BOM restano com'erano, anche nelle copie («Salva come copia», copia di recupero). Il confronto fra editor e documento è per byte, non per equivalenza Unicode: riscrivere «é» precomposta al posto di «e + ◌́» è una modifica vera e si salva. Passando a Lettura le modifiche si salvano subito. La predizione in linea di macOS è disattivata nell'editor (il suo testo provvisorio vivrebbe nel buffer).
- **Aggiornamento automatico dal disco**: un solo `FSEventStream` (eventi per file, latenza 0,4 s per coalescere i salvataggi atomici) sulla root del **progetto selezionato**, avviato alla selezione e fermato al cambio di progetto o alla rimozione. Ignora `.git`, `node_modules`, `.obsidian` e i file temporanei (non `.md`) dei salvataggi atomici. La lista si aggiorna su creazione, modifica, cancellazione, rinomina e spostamento di file e cartelle (titoli, tag e conteggi delle cartelle compresi) rileggendo solo i file toccati e, per gli eventi di cartella, solo quel sottoalbero; le scritture di Cortex stesso non costano letture (data e dimensione coincidono già). Eventi persi dal kernel, più di 200 file in un colpo (es. `git checkout`) o eventi arrivati durante una scansione → scansione completa con cache, fuori dal main thread. Se il flusso non parte (cartella assente, volume non montato) si riprova alla scansione successiva riuscita (⌘R o riselezione).
- **Nota aperta e conflitti**: la nota è agganciata per percorso, non per descrittore: cancella+rinomina, file temporanei e file ricreati dopo secondi non la staccano. In Lettura, o in Modifica senza modifiche locali, si ricarica da sola (in Modifica restano selezione e scorrimento, per quanto possibile). Con modifiche locali non salvate Cortex non sovrascrive e chiede: «Ricarica da disco», «Mantieni la mia versione (sovrascrivi)» o «Salva come copia». **Finché il conflitto è aperto il contenuto esterno non entra mai nell'editor e nulla viene scritto** (autosalvataggio compreso): solo «Ricarica» porta il testo esterno nell'editor; «Mantieni» lascia l'editor com'è e scrive il testo locale; «Salva come copia» scrive il testo locale in «Nome (copia).md» e la nota aperta diventa la copia, con l'editor intatto (l'originale resta come l'ha lasciato l'altro programma). Se nel frattempo il file torna identico a prima, il conflitto si chiude da solo. La ricarica silenziosa controlla il testo dell'editor nell'istante in cui lo sostituirebbe: se nel frattempo è stato modificato diventa un conflitto. L'editor è uno solo per documento: se SwiftUI ricrea la vista, quella nuova eredita il testo vivo e quella vecchia non può più staccarla dal documento. L'impronta SHA-256 del contenuto viene confrontata anche a ogni salvataggio; un evento causato da una scrittura di Cortex (stessi byte) viene scartato. Se il file aperto viene cancellato compare un avviso discreto «Il file non esiste più su disco» con «Ricrea il file»: il testo resta nell'editor e nessun salvataggio lo ricrea da solo (nemmeno se l'autosalvataggio scatta prima che arrivi l'evento). Chiudendo la nota con modifiche non salvate le modifiche vanno in una copia di recupero «Nome (copia).md» accanto alla nota o, se anche la cartella è sparita, nella root del progetto; Cortex lo segnala. Una rinomina che cambia solo maiuscole/minuscole (APFS non le distingue) non duplica la nota nella lista.
- **Rinomina o spostamento fuori da Cortex**: la nota aperta segue il file. Cortex registra l'identità del file (dispositivo + inode) all'apertura, a ogni ricarica e dopo ogni salvataggio; quando il percorso sparisce la cerca fra i file comparsi nello stesso gruppo di eventi (e, per le cartelle rinominate, fra i percorsi corrispondenti dentro la cartella nuova). In mancanza di identità, ripiega sull'impronta del contenuto fra i file rinominati nello stesso gruppo, solo se il candidato è unico. Percorso, titolo, metadati e selezione nell'albero si aggiornano; testo, undo e stato «modificata» restano. Un file ricreato allo stesso percorso (salvataggio atomico) non è una rinomina. Solo se non c'è nessun candidato compare «Il file non esiste più su disco».
- **Nuova nota / Rinomina**: ⌘N chiede il titolo e crea «Titolo.md» con il titolo come H1 (nomi univoci: «Senza titolo.md», «Senza titolo 2.md»…). «Rinomina nota…» (menu File o toolbar della nota) cambia il nome del file e aggiorna la selezione. **I wikilink delle altre note che puntavano al vecchio nome non vengono riscritti.**

- **Sessioni (worktree git)**: nella vista Sessioni/Agenti, se il progetto è dentro un repository git, «Avvia sessione» apre un foglio con titolo del task, scelta dell'agente (vedi «Agenti nelle sessioni») e prompt, e crea il branch `cortex/<slug>` (slug ASCII minuscolo dal titolo, univoco con `-2`, `-3`… rispetto a sessioni, branch e cartelle esistenti) dal branch corrente, con un `git worktree` in `<repo>/../.cortex-worktrees/<progetto>/<slug>`. Con «Solo worktree (nessun agente)» resta il comportamento di prima: lo spazio di lavoro del task, il lavoro lo fai tu. Ogni riga mostra titolo, branch, agente, stato («In corso», «Ti aspetta» = pronta per la review, «Errore», «Interrotta», «Completata») e il riepilogo del diff rispetto al punto in cui la sessione si è staccata dalla base (`git diff --numstat` dal merge-base al worktree, quindi commit del branch più modifiche non committate, più i file nuovi non tracciati). Menu contestuale e dettaglio: «Segna "ti aspetta"» / «Rimetti "in corso"», «Mostra nel Finder». Nel dettaglio, l'elenco dei file con +/− e:
  - **Approva e unisci…** (dopo conferma): `git merge --no-ff` del branch nel branch base, nel repository principale. Rifiuta se il repository principale ha modifiche non committate (file tracciati), se non è sul branch base, o se il worktree della sessione ha modifiche non committate. Se il merge fallisce o ha conflitti viene annullato (`merge --abort`): branch base, branch e worktree restano com'erano e Cortex mostra il messaggio di git. Se riesce rimuove worktree e branch, segna la sessione «Completata» e ne ricorda il commit di merge.
  - **Scarta…** (dopo conferma, con avviso esplicito se ci sono modifiche): rimuove worktree (anche con modifiche) e branch, e toglie la sessione dall'elenco.
  - git gira sempre con `Process` (`/usr/bin/git`, argomenti in array, mai una shell, nessun prompt), fuori dal main thread; stdout e stderr finiscono negli errori mostrati.
  - Persistenza in `~/Library/Application Support/Cortex/sessions.json` (separato da `projects.json`, versionato; un file illeggibile viene messo da parte come `sessions.corrupt-<timestamp>.json`, uno di una versione più nuova non viene toccato). Alla comparsa della vista e all'attivazione dell'app le sessioni si riconciliano con `git worktree list --porcelain`: un worktree sparito viene segnalato («Worktree non trovato»).
  - Aggiornamento senza polling: un `FSEventStream` per worktree delle sessioni aperte del progetto mostrato, solo mentre la vista è visibile, con 1 s di debounce; più l'attivazione dell'app.
  - **Pulsanti che non si troncano mai**: la barra del dettaglio misura la larghezza ideale di ogni forma e mostra la più ricca che sta: riga intera → due righe (gestione sopra, «Scarta…» e «Approva e unisci…» sotto a destra) → icona + etichetta breve → solo icona (l'azione principale tiene sempre icona + «Unisci» ed è prominente, con Invio). Ogni pulsante ha tooltip e label VoiceOver completi anche quando mostra solo l'icona. La colonna di dettaglio non scende sotto 360 pt: con la finestra alla larghezza minima (980 pt) la barra sta su due righe con le etichette complete; sotto ~337 pt di colonna passerebbe alle icone.
  - Progetto non git: «Avvia sessione» disattivato, con il testo «Il progetto non è un repository git» (tooltip, stato vuoto e VoiceOver). Pulsanti e stati hanno etichette VoiceOver complete («Stato: ti aspetta, pronta per la review», diff letto per esteso).
  - La sidebar conta le sessioni reali: «ti aspetta» (comprese «errore» e «interrotta», che richiedono l'utente) e «in corso».
- **Sidebar**: la riga di stato del progetto non si tronca mai: in una sidebar stretta passa alla forma breve («3 attese · 1 in corso») e poi su due righe; VoiceOver legge sempre la forma completa («3 ti aspettano · 1 in corso»). Le date relative non sono mai nel futuro: piccoli sfasamenti di orologio o di mtime diventano «adesso».

## Agenti nelle sessioni

All'avvio di una sessione si sceglie l'agente che lavorerà nel worktree e si scrive il prompt del task. Quando l'agente ha finito si può continuare a scrivergli dal dettaglio della sessione: ogni messaggio di seguito riprende la sua conversazione nel worktree. Il registro dei provider è modificabile in **Impostazioni › Agenti** (persistito in `~/Library/Application Support/Cortex/agents.json`).

| Provider | Eseguibile | Argomenti di default (un elemento = un argomento) | Ambiente |
|---|---|---|---|
| Claude Code | `claude` | `-p` `{prompt}` `--permission-mode` `acceptEdits` `--allowedTools` `Bash Edit Write Read Glob Grep` | `CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS=60000` |
| Codex | `codex` | `exec` `--sandbox` `workspace-write` `--color` `never` `-C` `{worktree}` `{prompt}` | — |
| Qwen Code | `qwen` | `--approval-mode` `auto-edit` `--output-format` `text` `{prompt}` | — |
| Gemini CLI | `gemini` | `-p` `{prompt}` `--approval-mode` `auto_edit` (dalla documentazione, non provato) | — |
| Grok Build (xAI) | `grok` | `-p` `{prompt}` `--permission-mode` `acceptEdits` `--cwd` `{worktree}` `--output-format` `plain` `--no-alt-screen` | — |
| Personalizzato | da impostare | `{prompt}` | — |

Argomenti per continuare (messaggi di seguito):

| Provider | Argomenti per continuare |
|---|---|
| Claude Code | `-p` `{prompt}` `--continue` `--permission-mode` `acceptEdits` `--allowedTools` `Bash Edit Write Read Glob Grep` |
| Codex | `exec` `resume` `--last` `-c` `sandbox_mode=workspace-write` `{prompt}` |
| Qwen Code | `--continue` `--auth-type` `openai` `-m` `gemma4:26b-a4b-it-q8_0` `--approval-mode` `auto-edit` `--output-format` `text` `{prompt}` |
| Gemini CLI | `--resume` `latest` `-p` `{prompt}` `--approval-mode` `auto_edit` (dalla documentazione, non provato) |
| Grok Build (xAI) | `-p` `{prompt}` `--continue` `--permission-mode` `acceptEdits` `--cwd` `{worktree}` `--output-format` `plain` `--no-alt-screen` |
| Personalizzato | nessuno (messaggi di seguito disattivati finché non li imposti) |

Verificati a mano il 29/11/2026 con un secondo turno che ricorda una parola del primo: Claude Code, Codex, Qwen Code (con Ollama) e Grok Build. Codex usa l'account e il modello di `~/.codex/config.toml` (niente `--oss`). Per Codex anche con due cartelle: `resume --last` nella prima riprende la conversazione della prima, non quella più recente della seconda (filtra per cartella; `--all` toglierebbe il filtro). Per Grok Build l'help di `--continue` dice «for the current working directory». `codex exec resume` non accetta `--oss`, `--sandbox`, `-C` e `--color`: provider e sandbox passano da `-c`, la cartella è quella di lavoro del processo.

I default di Claude Code, Codex, Qwen Code e Grok Build sono quelli verificati sul Mac di sviluppo il 28/11/2026 (claude 2.1.332, codex-cli 0.140.0-alpha.2, qwen 0.15.10 via nvm, grok 1.0.92 in `~/.grok/bin`; Gemini non installato).

- **Segnaposto**: `{prompt}` e `{worktree}`, sostituiti in un solo passaggio dentro ogni argomento (anche `--cwd={worktree}`); un `{worktree}` scritto nel prompt resta testo. Il prompt è sempre un solo argomento, con spazi, virgolette e a capo. Se comincia con «-» gli si antepone uno spazio, così la CLI non lo prende per un'opzione.
- **Rilevamento**: lazy (alla prima apertura del foglio o delle Impostazioni), una volta per avvio, fuori dal main thread. Il PATH reale si legge una volta dalla login shell (`$SHELL -l -i -c`, poi `-l -c`, 4 s di timeout ciascuno: serve per i PATH impostati in `.zshrc`, es. nvm); se non risponde si usa il PATH dell'app più `/opt/homebrew/bin`, `/usr/local/bin`, `~/.local/bin`. Poi si cercano gli eseguibili e si legge `--version` (4 s di timeout). Per Grok Build, se `grok` non è nel PATH, si guarda anche `~/.grok/bin` (dove lo installa xAI); trovato lì, la cartella si aggiunge in coda al PATH dell'agente. Cache in memoria, «Rileva di nuovo» in Impostazioni. Solo i provider trovati sono selezionabili; gli altri sono disattivati con il motivo («non trovato nel PATH»); accanto a ognuno la versione.
- **Esecuzione**: `Process` con il percorso assoluto risolto e gli argomenti in array (nessuna shell, nessun `sh -c`), cartella di lavoro = worktree, ambiente = quello dell'app + PATH risolto + variabili del provider, stdin `/dev/null`.
- **Log**: stdout e stderr in streaming in `~/Library/Application Support/Cortex/logs/<id-sessione>.log`, con intestazione (comando con gli argomenti quotati, cartella, orario di avvio) e piè (exit code o segnale, durata). «Riprova» aggiunge una nuova esecuzione in coda allo stesso file. Il log si cancella con «Scarta».
- **Visualizzatore**: nel dettaglio della sessione, append-only: legge la coda del file (256 KB) e poi solo i byte nuovi quando il kernel segnala che il file è cresciuto (`DispatchSource`, nessun polling), al massimo 5.000 righe in memoria; scorre da solo in fondo finché non scorri in su («Vai in fondo» per riprendere). «Apri il log» lo apre con l'app predefinita.
- **Messaggi di seguito**: nel dettaglio della sessione, sotto i pulsanti, un campo «Scrivi all'agente per continuare…» (⌘↩ per inviare), attivo quando l'agente non gira e la sessione non è unita, anche dopo un errore o «Ferma». Il messaggio diventa un nuovo turno lanciato con gli argomenti per continuare, nello stesso worktree e in coda allo stesso log. Tutte le CLI riprendono *l'ultima* conversazione della cartella di lavoro: siccome ogni sessione ha il suo worktree, è quella della sessione (niente id di sessione da conservare, e «Riprova» non urta un id già usato). Con più di un turno la sezione Agente mostra la conversazione: «Task», «Seguito 1», … con prompt ed esito. «Riprova» rilancia l'ultimo turno così com'è (un seguito resta un seguito: se era stato fermato a metà, l'agente riceve il messaggio una seconda volta nella stessa conversazione). Un `agents.json` scritto prima di questa funzione prende gli argomenti per continuare predefiniti solo per i provider con gli argomenti predefiniti; con argomenti personalizzati (permessi, sandbox, modello) restano vuoti, perché i default potrebbero allargare i permessi, e i seguiti sono disattivati finché non li imposti. Il Personalizzato non ne ha. Nel campo ↩ invia e ⌥↩ va a capo; nelle sessioni con agente Invio non apre «Approva e unisci». Se il seguito non parte (es. worktree sparito) il turno non resta e il testo rimane nel campo.
- **Stati**: «in corso» mentre il processo gira; exit 0 → «ti aspetta» e diff ricalcolato; exit ≠ 0 → «errore» con le ultime righe del log in evidenza e «Riprova» (stesso prompt, stesso worktree). «Ferma» manda SIGTERM all'intero gruppo di processi dell'agente (Process mette il figlio in un gruppo suo) e SIGKILL dopo 5 s se qualcuno è ancora vivo: la sessione diventa «interrotta». Mentre l'agente gira «Approva e unisci», «Scarta» e il cambio di stato a mano sono disattivati.
- **Ciclo di vita**: gli agenti sopravvivono al cambio di vista e di progetto, non all'uscita dall'app: con agenti attivi Cortex chiede conferma, li ferma e poi esce. Al riavvio una sessione con agente rimasta «in corso» diventa «interrotta».
- **Persistenza**: `sessions.json` versione 2 (provider, task, stato, percorso del log, exit code o segnale e orari dell'ultima esecuzione, e i turni, ognuno con prompt, tipo, esito, orari). I turni sono un'aggiunta compatibile: un agente scritto senza turni ha l'esito come primo turno, e una build precedente di Cortex legge ancora il file (riscrivendolo perde solo i turni). Un file della versione 1 si legge così com'è e viene riscritto in versione 2 al primo caricamento.

### Sicurezza

- Nessun default usa flag che saltano tutte le conferme o la sandbox (`--dangerously-skip-permissions`, `--dangerously-bypass-approvals-and-sandbox`, `--yolo`, `--approval-mode yolo`, `-y`, `-s danger-full-access`, `--permission-mode bypassPermissions`, `--always-approve`): un test lo verifica. Se li aggiungi in Impostazioni compare un avviso rosso (anche nel foglio di avvio); Cortex non li blocca.
- I comandi non passano mai da una shell: niente espansioni, `;`, `$()` o glob nel prompt.
- **Cosa resta possibile con i default**: Claude Code ha `Bash` fra gli strumenti consentiti senza conferma (come richiesto), quindi può eseguire comandi arbitrari con i permessi dell'utente, anche fuori dal worktree. Codex lavora nella sua sandbox `workspace-write`; Qwen e Gemini con `auto-edit` e Grok Build con `acceptEdits` modificano file senza chiedere. Il contenuto del repository (CLAUDE.md, AGENTS.md, impostazioni e hook di progetto) può orientare l'agente: avvia agenti solo su repository di cui ti fidi. L'agente eredita l'ambiente dell'app (comprese eventuali variabili con segreti).
- Il rilevamento esegue `<eseguibile> --version` per ogni provider configurato, Personalizzato compreso.

## Conversazioni › Terminale

La stessa esperienza del plugin «Terminal» di Obsidian, dentro Cortex: un terminale vero (pty, SwiftTerm) nella cartella del progetto, dove lanciare la shell o un agente interattivo. Le chat a stream-json restano accanto, invariate.

**Nuova conversazione** (toolbar e stato vuoto) è un menu: il clic apre un **Nuovo terminale** col programma predefinito (Impostazioni › Terminale, di serie «Shell»); la freccia offre «Nuovo terminale ›» Shell, Claude Code, Codex, Grok Build, Qwen Code, Gemini, e «Nuova chat (stream-json)». L'elenco delle Conversazioni ha una sezione «Terminali» (icona da terminale, titolo, programma, spazio di lavoro, stato col puntino: in esecuzione verde, in attesa di te arancione, terminato grigio; rotellina mentre produce output) sopra le «Chat». Menu contestuale: «Rinomina…», «Chiudi…».

### Programmi e comando

Tutto parte dalla **login shell dell'utente** (`$SHELL`, ripiego /bin/zsh, o quella scelta in Impostazioni › Terminale), con `TERM=xterm-256color`, `COLORTERM=truecolor`, `LANG` UTF-8 se manca (dal locale dell'utente, se installato, altrimenti `en_US.UTF-8`), il PATH della login shell risolto dal registro agenti. Dall'ambiente dell'app si tolgono solo i marcatori di sessione che Claude Code mette ai suoi figli (`CLAUDECODE`, `CLAUDE_CODE_SESSION_ID`…, utili se Cortex è stato lanciato da dentro Claude Code) e l'identità del terminale di provenienza (`TERM_PROGRAM`…).

| Programma | Lancio (dentro il pty) |
|---|---|
| Shell | `$SHELL -l` (interattiva perché ha un tty: legge `.zprofile` e `.zshrc` come Terminal.app) |
| Claude Code | `$SHELL -l -i -c 'exec "$@"' cortex-terminal <claude> --session-id <uuid di Cortex>`; «Riapri» `--resume <uuid>` (sessione usata) o `--continue` (id ignoto) |
| Codex | `… <codex>` senza argomenti, anche se il registro ne ha: è la TUI di Codex, account e modello da `~/.codex` |
| Qwen Code | `… <qwen> --auth-type openai -m <modello>` + `OPENAI_BASE_URL`/`OPENAI_API_KEY` del registro |
| Grok Build, Gemini | `… <eseguibile>` senza argomenti |

Eseguibili e variabili d'ambiente vengono dal registro agenti (Impostazioni › Agenti), ma **in forma interattiva**: mai `-p` né prompt. Codex non prende nessun argomento del registro. Da Qwen si tengono solo quelli del modello locale, da un elenco chiuso, e mai flag che saltano permessi o sandbox (controllati comunque: un flag pericoloso blocca il lancio). La funzione pura `TerminalCommandBuilder` ha test sull'elenco esatto degli argomenti per ogni programma.

**Perché `-l -i -c 'exec "$@"'`.** Verificato a mano con un ambiente vuoto (come un'app aperta dal Finder): `zsh -l -c 'command -v node claude'` non trova né `node` né `claude` (nvm e `~/.local/bin` stanno in `.zshrc`), `zsh -l -i -c …` sì; in un pty, `zsh -l` stampa gli stessi percorsi di Terminal.app (`~/.nvm/…/node`, `~/.local/bin/claude`). `exec` sostituisce la shell con l'agente: quando l'agente esce, il processo del pty finisce e il terminale mostra «Processo terminato (codice N)» con «Riapri». Eseguibile e argomenti arrivano come parametri posizionali: nessuna stringa viene interpolata nella riga di shell (con fish lo script è `exec $argv`; una shell che non conosce `-l -i -c` lascia gli agenti a /bin/zsh). Il quoting da shell (`ShellQuoting`, testato anche con un vero `/bin/sh`) serve per i percorsi trascinati e per la riga mostrata.

**Verificato a mano** (30/11/2026, in `/tmp/cortex-term-fx`, solo `--help`/`--version` e un avvio senza prompt): Claude Code 2.1.332 accetta `--session-id <uuid>` in modalità interattiva (la TUI parte; un id non valido dà «Invalid session ID. Must be a valid UUID.») e `--resume <uuid>` di una sessione inesistente esce subito con «No conversation found with session ID»; `-c/--continue`. Codex 0.140.0-alpha.2: `resume` (sottocomando, `--last`), `--oss`, `--local-provider`, `-m`. Grok Build 1.0.92: `-c/--continue`, `-r/--resume`. Qwen Code 0.29.0: `-c/--continue`, `--auth-type`, `-m`. «Riapri» riprende la sessione solo per Claude; gli altri ripartono puliti.

### Spazio di lavoro

Come la chat: la cartella principale o il worktree di una Sessione aperta, stesse regole di validità (un worktree sparito riporta il terminale alla cartella principale, con una riga nel terminale). È **fissato all'avvio**: un processo vivo non cambia cartella, quindi sceglierne un altro dal selettore offre «Riavvia qui» con conferma.

### Esperienza

| Tasto | Azione (con il focus nel terminale) |
|---|---|
| ⌘C / ⌘V | Copia la selezione / incolla (bracketed paste se il programma lo chiede). ⌘C senza selezione non fa nulla: mai un ^C |
| ⌘A | Seleziona tutto il buffer |
| ⌘K | Pulisce schermo e scrollback, poi manda ^L perché il programma ridisegni il prompt |
| ⌘F, ⌘G, ⇧⌘G | Cerca nel terminale (barra di ricerca di SwiftTerm), successivo, precedente |
| ⌘+ ⌘− ⌘0 | Dimensione del font (salvata in Impostazioni › Terminale; vale per tutti i terminali) |
| ⇧↩ | A capo senza inviare: ESC + CR (come ⌥↩ con ⌥ come Meta), che Claude Code, Qwen e Codex leggono come nuova riga. Se il programma attiva il protocollo tastiera kitty, decide SwiftTerm (`CSI 13;2u`). Verificato nel test con `cat -v`: compare `^[` |
| ⌘-clic su un link | Apre solo http/https/mailto (stessa politica dei link nelle chat) |

- Trascinare file o cartelle sul terminale inserisce i percorsi quotati da shell (regole di fish se il pty esegue fish), separati da spazio; un nome con caratteri di controllo (a capo, ESC) viene scartato, perché arriverebbe al programma come Invio.
- ⌥ come Meta (prefisso ESC) è spento di serie: sulla tastiera italiana ⌥ serve per @ # [ ]. Si accende in Impostazioni › Terminale.
- Mouse reporting e bracketed paste come da SwiftTerm; scrollback di 10.000 righe (regolabile, 1.000–100.000); cursore a blocco fisso.
- Colori dai token del tema (sfondo `surface`, testo `ink`, cursore `accent`, selezione `accent` al 30%) e palette ANSI a 16 colori scelta per il chiaro e per lo scuro (contrasto ≥ 3:1 verificato da un test); cambiare tema o chiaro/scuro aggiorna il terminale dal vivo. Font SF Mono (il monospaziato di sistema), poi la famiglia scelta, poi Menlo.
- Barra sottile sopra il terminale: titolo modificabile (Invio), programma (e titolo impostato dal programma), spazio di lavoro, «Scrittura» se tiene il blocco, stato, «Riavvia»/«Riapri», «Chiudi». Focus automatico sul terminale all'apertura e al ritorno sulla conversazione.

### Processi vivi in background

Le viste dei terminali (NSView) sono possedute da `TerminalStore`: la vista SwiftUI riattacca la stessa NSView a ogni apparizione e non la distrugge mai, quindi cambiare conversazione, sezione o progetto non tocca il processo. «Chiudi» con un processo vivo chiede «Il programma è ancora in esecuzione: chiuderlo?», poi SIGHUP al gruppo della shell e a quello del job in primo piano, SIGTERM e SIGKILL a 2 s di distanza se resiste (`ProcessGroup.escalate`, la stessa logica che usano gli agenti delle Sessioni). All'uscita dall'app la conferma conta anche i terminali aperti e li chiude allo stesso modo; un test con un processo finto che ignora SIGHUP e SIGTERM verifica che non resti nessun orfano.

### Persistenza

`~/Library/Application Support/Cortex/terminals/<id-progetto>.json`: `version: 1`, date ISO 8601, scrittura atomica. Per terminale: id, titolo, programma, spazio di lavoro (cartella principale o id della sessione), id della sessione Claude (generato da Cortex e passato con `--session-id`: noto fin dall'inizio, nessuna lettura di `~/.claude`) e se è già stata usata (primo Invio), data di creazione, ultima attività. Un file illeggibile o di una versione più recente viene messo da parte come `.bak` e si riparte vuoti con un avviso. Lo **scrollback non si salva**: dopo il riavvio dell'app i terminali compaiono «terminati» con «Riapri» (nuovo processo; Claude con `--resume <id>` se la sessione era stata usata, con lo stesso `--session-id` se non lo era, `--continue` se l'id manca). Le impostazioni del terminale stanno in `terminal-settings.json`.

### Attenzioni

Un terminale con un **agente** (non la Shell) che suona il campanello (BEL) o che resta in silenzio per 8 secondi dopo aver prodotto output passa a «in attesa di te» e apre un'Attenzione nel progetto (««Titolo» ti aspetta», con badge in sidebar e «Vai al terminale» nel dettaglio), una al massimo per terminale e solo se quel terminale non è quello a schermo con il focus (app attiva). Si risolve da sola quando digiti nel terminale o torni sulla sua conversazione; chiudere il terminale la toglie. Nessuna notifica di sistema. La decisione è una funzione pura (`TerminalActivity`) con i suoi test; il silenzio lo misura un solo timer one-shot per terminale (`Debouncer`), riarmato dall'output e cancellato alla chiusura. L'output arriva dal thread del pty con al più un avviso al main thread in volo alla volta.

### Blocco di scrittura

Un terminale con un agente vivo (Claude, Codex, Grok, Qwen, Gemini) conta come detentore del `WorkspaceEditLock` della sua cartella, come una Sessione agente in corso: una chat in Modifica (o con Bash) lì parte in sola lettura e l'intestazione dice «In uso dal terminale «Titolo»» (menu: «Vai al terminale»); un messaggio di seguito di una Sessione in quel worktree non parte. Viceversa, avviare un agente in una cartella in cui scrive già una chat (o una Sessione, o un altro terminale agente) mostra «Un'altra chat sta scrivendo in questa cartella: avviare comunque?». Il detentore è calcolato dallo stato del processo, quindi il blocco si libera da solo all'uscita, alla chiusura, al riavvio e all'uscita dall'app. **La Shell semplice non prende il blocco**: non si può sapere cosa farà l'utente.

### Limiti

- Il blocco vede solo i programmi lanciati come agenti: un `claude` avviato a mano dentro un terminale «Shell» non lo prende (come uno lanciato nel Terminale di macOS).
- L'euristica «ti aspetta» è volutamente semplice: un agente che pensa a lungo senza scrivere nulla per 8 s risulta «in attesa»; una TUI che ridisegna di continuo non va mai in attesa (solo il campanello).
- «Riapri» per Codex, Grok, Qwen e Gemini avvia una conversazione nuova (si può riprendere dal programma stesso, es. `/resume`).
- Se dentro Claude si cambia sessione (`/resume`, `/clear`), Cortex continua a ricordare l'id con cui l'ha avviato.
- ⌘F/⌘K/⌘+ e simili sono intercettati da un monitor locale della tastiera solo quando il primo responder è un terminale (la `keyDown` di SwiftTerm non si può sovrascrivere da fuori del pacchetto).
- L'interfaccia del terminale (focus, ridimensionamento, trascinamento, tema dal vivo) è verificata dai test solo per la logica e senza finestra: il pty, il buffer, l'uscita, ESC+CR e la terminazione girano davvero nei test; il disegno no.

## Conversazioni (chat con Claude Code)

Nella sezione Conversazioni ogni progetto ha le sue chat con Claude Code. «Nuova conversazione» (toolbar e stato vuoto) crea e apre una chat; il titolo viene dalle prime parole del primo messaggio. L'elenco è ordinato per ultima attività e mostra titolo, anteprima dell'ultimo messaggio, data relativa o «sta rispondendo», spazio di lavoro (icona del ramo se è un worktree), modalità, «interrotto»/«errore» se l'ultimo turno è finito così, e un badge «Scrittura» quando la chat sta modificando file. Menu contestuale: «Rinomina…», «Archivia»/«Ripristina» (le archiviate stanno nella sezione richiudibile «Archiviate (n)»; archiviare durante un turno lo ferma e rilascia il blocco), «Duplica come nuova chat» (copia la storia visibile, sessione di Claude nuova, il primo messaggio riceve il riassunto degli ultimi scambi) ed «Elimina…» con conferma. Senza cartella del progetto la chat è disattivata, con il motivo. Le chat sono isolate: più chat dello stesso progetto con turni concorrenti non si scambiano testo, eventi, rifiuti né id di sessione (testato con il finto che scrive un marcatore per processo, con ritardi casuali, cinque volte).

- **Un turno = un processo**: `claude -p "<messaggio>" --output-format stream-json --verbose --include-partial-messages --session-id <uuid> --permission-mode <modalità> --allowedTools … --disallowedTools …` (più `--model` ed eventuali argomenti extra da Impostazioni › Chat), con `--resume <session_id>` al posto di `--session-id` dal secondo messaggio. Eseguibile e variabili d'ambiente sono quelli di Claude Code in Impostazioni › Agenti; nessuna shell (il messaggio è un argomento), stdin `/dev/null`, cartella di lavoro = spazio di lavoro della chat. Il runner riusa `AgentProcess` (gruppo di processi, una sola pipe, SIGTERM e SIGKILL dopo 1,5 s) senza log su disco, e legge l'uscita a righe (righe spezzate fra blocchi, anche a metà di un carattere UTF-8, e righe lunghissime). Righe JSON malformate o di tipo sconosciuto si saltano senza crash e si contano (da 3 in su, a fine turno una nota con il conteggio); le righe non JSON sono lo stderr di Claude Code (stessa pipe) e finiscono nell'errore se il turno fallisce.
- **Streaming**: il testo compare man mano (`text_delta`, al massimo ~30 aggiornamenti al secondo, con un'attesa una tantum solo quando c'è testo in sospeso); il blocco `assistant` completo riconcilia e sostituisce il testo accumulato, senza duplicarlo. Più messaggi nello stesso turno (testo → strumento → testo) sono righe distinte in ordine. Le risposte usano il renderer Markdown delle note (link solo http/https/mailto). Gli strumenti sono righe compatte («Read · Package.swift», «Bash · git status») con stato e risultato espandibile (prime 12 righe, monospazio). Il pensiero non si mostra.
- **Campo**: ↩ o ⌘↩ invia, ⌥↩ va a capo (come i messaggi di seguito delle Sessioni). Durante la risposta (dal primo istante, anche prima che il processo sia partito) l'invio è disattivato e il pulsante diventa «Ferma» (Esc): SIGTERM al gruppo, SIGKILL dopo 1,5 s, quindi il turno finisce entro 2 s; la risposta parziale resta, marcata «interrotto», viene salvata e la chat resta utilizzabile. Più chat (anche di progetti diversi) girano in parallelo; uscendo dall'app i processi vengono fermati, con conferma.
- **Errori**: ogni turno fallito finisce con un messaggio rosso (ultime righe utili), un suggerimento e il pulsante che ha senso. Tipi e testi veri (Claude Code 2.1.332, verificati a mano in `/tmp/cortex-v11-fx` il 30/11/2026):

  | Caso | Come si riconosce | Azioni |
  |---|---|---|
  | CLI assente | il registro non trova `claude` | «Impostazioni › Agenti», «Riprova» |
  | Login scaduto | `assistant` con `error: authentication_failed` e `is_api_error_message` («Not logged in · Please run /login»), `result` con `is_error`, exit 1; anche «invalid api key», 401 | «Impostazioni › Agenti», «Riprova» (il messaggio dell'API non diventa una risposta di Claude) |
  | Limite d'uso | `rate_limit_event` non `allowed` o `error: rate_limit` (non riprodotto a mano) | orario di ripristino nel suggerimento, «Riprova» |
  | Sessione inesistente | `--resume`: exit 1, stderr «No conversation found with session ID: <uuid>» e `result` `error_during_execution` con lo stesso testo | «Riparti con un riassunto», «Nuova sessione» |
  | Sessione già esistente | `--session-id`: exit 1, solo stderr «Error: Session ID <uuid> is already in use.» | «Riprova» (riprende con `--resume`) |
  | Uscita ≠ 0 senza `result` | | «Claude Code è uscito con codice N…», «Riprova» |
  | Ucciso da un segnale | non per «Ferma» | «…terminato dal segnale 9 (SIGKILL)…», «Riprova» |
  | Solo stderr | nessun evento, solo righe non JSON | «Impostazioni › Chat», «Riprova» |
  | Cartella di lavoro sparita | prima o durante il turno | avviso sopra il campo (vedi «Spazio di lavoro») |

  «Riprova» rilancia l'ultimo messaggio senza ripeterlo nella cronologia. Un `rate_limit_event` con stato `allowed` non è un errore. Le azioni negate (`permission_denials`) diventano un riquadro sotto la risposta (vedi «Permessi»).
- **Timeout di inattività**: un solo timer per turno, riarmato a ogni riga dello stream (anche hook e pensiero), 120 s di default (Impostazioni › Chat › «Avviso di inattività», 30 s–60 min). Quando scatta, sopra il campo compare «Nessuna risposta da 2 min» con «Ferma» e «Continua ad aspettare» (riarma il timer). Non uccide nulla da solo.
- **Copia diagnostica** (menu «…» nell'intestazione della chat): negli appunti versione di Cortex e di Claude Code, id di chat e sessione, modalità, spazio di lavoro e percorso, chi tiene il blocco ora e chi lo teneva all'avvio del turno, argomenti dell'ultimo turno (in chiaro solo i flag che decide Cortex e i numeri; i valori degli argomenti extra, le stringhe che sembrano chiavi — `sk-…`, `NOME_KEY=…`, `"token": "…"`, `Bearer`/`Basic` — sono nascosti; prompt ripulito e troncato a 200 caratteri; su disco si salvano già ripuliti), esito (exit code, segnale, fermato/SIGKILL), righe JSON saltate, ultime 20 righe di stderr. Mai variabili d'ambiente.

### Ripresa e riassunto

Il session id di Claude è nel file della chat: dopo il riavvio dell'app il messaggio successivo usa `--resume <stesso id>` (testato sugli argomenti esatti). Verificato a mano che `--resume` funziona da un'altra cartella, anche fuori dal repository. Se Claude risponde che la sessione non esiste, oltre a «Nuova sessione» (nessun contesto) c'è **«Riparti con un riassunto»**: sessione nuova e, davanti all'ultimo messaggio, un riassunto costruito localmente e in modo deterministico (`ChatContextSummary`, nessun modello): intestazione «[Contesto ripreso da Cortex]», gli ultimi 6 scambi utente/Claude (righe strumento e di sistema escluse, spazi compressi, ogni testo troncato a 600 caratteri, risposte interrotte marcate), al massimo 4.000 caratteri (gli scambi più vecchi escono per primi), chiusura «[Fine del contesto ripreso]». Lo stesso riassunto apre il primo turno di una chat duplicata. Nella cronologia resta il messaggio scritto, non il riassunto.

### Modalità e spazio di lavoro

| Modalità | Argomenti | Cosa può fare |
|---|---|---|
| Sola lettura (predefinita) | `--permission-mode default` `--tools Read,Glob,Grep` `--allowedTools "Read Glob Grep"` `--disallowedTools "Edit Write MultiEdit NotebookEdit Bash"` | legge i file |
| Proponi (plan) | `--permission-mode plan`, stessi strumenti | propone un piano, non modifica nulla |
| Modifica | `--permission-mode acceptEdits` `--tools Read,Glob,Grep,Edit,Write` `--allowedTools "Read Glob Grep Edit Write"` `--disallowedTools "MultiEdit NotebookEdit Bash"` | modifica i file dello spazio di lavoro |

In tutte le modalità `--setting-sources user`: le impostazioni del repository (`.claude/settings.json` e `settings.local.json`, con permessi e hook) non vengono caricate. Verificato a mano: senza il flag un hook `SessionStart` scritto nel `.claude/settings.json` del progetto viene eseguito anche in una cartella mai accettata come fidata; con il flag no, e con `--tools` Claude vede solo gli strumenti dell'elenco (Glob, Grep, Read, più gli eventuali MCP delle impostazioni utente).

Mai `bypassPermissions` né `--dangerously-skip-permissions`: in Impostazioni › Chat (modalità delle nuove chat, modello, argomenti extra) i flag che saltano i permessi e quelli che decide Cortex (sessione, formato, modalità, strumenti, `--add-dir`, `--settings`) vengono rifiutati (anche `--setting-sources`), e il registro li rifiuta anche al lancio. Prova a mano con Claude Code 2.1.332 in `/tmp` (30/11/2026): in `-p` la modalità `default` nega una `Write` («you haven't granted it yet», `permission_denials` nel `result`, exit 0) e non crea il file; `plan` non tocca la cartella ma scrive il piano in `~/.claude/plans`, per questo anche in plan gli strumenti di modifica sono esclusi; con `--disallowedTools` gli strumenti spariscono dall'elenco di Claude; `acceptEdits` scrive nella cartella di lavoro.

Ogni chat ha uno **spazio di lavoro**, cambiabile in ogni momento dal selettore nell'intestazione: la cartella principale del progetto o il worktree di una Sessione aperta (per titolo e ramo). Verificato a mano: `--resume` funziona anche da un'altra cartella (stesso session id, contesto mantenuto), quindi cambiando spazio la conversazione continua e il messaggio successivo comincia con una nota «[Nota di Cortex: la cartella di lavoro ora è …]» (nella cronologia resta il testo scritto). Cambiando spazio la scrittura non passa: si torna in sola lettura. Sotto i controlli l'intestazione mostra sempre il percorso effettivo del turno (lo stesso passato al processo come cartella di lavoro). Se la Sessione del worktree viene unita, scartata o eliminata mentre la chat è aperta, la chat lo scrive subito con un messaggio di sistema (osservazione di `SessionStore`, nessun polling) e **non cambia cartella da sola**: l'invio resta bloccato, con un avviso sopra il campo e due pulsanti, «Passa alla cartella principale (sola lettura)» e «Scegli un altro worktree». Un turno in corso su quel worktree viene fermato (blocco rilasciato subito) e finisce «interrotto» con la spiegazione; una cartella sparita a metà turno senza passare dalle Sessioni dà l'errore «cartella di lavoro sparita». Sulla cartella principale «Modifica» chiede conferma («modifica direttamente i file del progetto»); su un worktree si attiva senza conferma, ma il default resta la sola lettura.

**Blocco di scrittura** (`WorkspaceEditLock`, uno per l'app): per ogni cartella (percorso canonico, `realpath`: symlink e `/private/tmp` risolti) una sola chat alla volta scrive. Il blocco si prende solo all'avvio di un turno in Modifica e si rilascia all'uscita del processo, qualunque sia l'esito (fine, Ferma, errore, crash, SIGKILL), oltre che su eliminazione o archiviazione della chat, worktree sparito e all'uscita dall'app; cambiare modalità o spazio durante un turno lo ferma. Se il blocco è occupato la chat **non aspetta**: quel turno parte in sola lettura e lo dice indicando chi lo tiene; quando il blocco si libera, il turno successivo torna in Modifica senza azioni manuali (scelta più semplice di una coda, niente stato in sospeso che possa restare appeso). Una Sessione con l'agente in corso nello stesso worktree conta come detentore («In uso dalla sessione «…»»); al contrario, mentre una chat scrive in un worktree, «Riprova» e i messaggi di seguito dell'agente di quella sessione sono bloccati con un messaggio. L'intestazione mostra il detentore: «Scrittura: questa chat», «Scrittura: chat «…»» (clic per aprirla), «Scrittura: terminale «…»» o «Scrittura: Sessione «…»» (menu per andarci o passare alla sola lettura), «Libero». Le chat in sola lettura non prendono mai il blocco e non ne sono bloccate.

### Permessi (Bash, server MCP del progetto, strumenti MCP)

Pulsante **«Permessi»** nell'intestazione della chat (accanto a spazio, modalità e blocco): una bozza applicata con «Applica» (cambiarli durante un turno lo ferma, come per modalità e spazio; resta una nota «Permessi della chat: …» nella cronologia), con «Usa i predefiniti del progetto». Le abilitazioni extra sono chip sempre visibili nell'intestazione («Bash: regole (2)», «Bash: completo» in rosso, «MCP: tutti», «MCP: regole (n)», «Progetto: impostazioni caricate»); nell'elenco delle chat una chiave (rossa con Bash completo) segnala i permessi extra. Default delle nuove chat: tutto spento (round 8).

| Permesso | Argomenti | Note |
|---|---|---|
| Bash spento (predefinito) | `Bash` in `--disallowedTools` | Claude non ha Bash e non lo prova nemmeno: nessun rifiuto, si abilita dal menu |
| Bash «Solo regole…» | `Bash` in `--tools`; in `--allowedTools` solo le regole `Bash(prefisso:*)`/`Bash(comando)` | ogni altro comando viene negato e finisce nel riquadro; Claude Code approva da sé i comandi di sola lettura (`ls`) |
| Bash «Completo» | `Bash` in `--tools` e in `--allowedTools` | avviso rosso (stesso testo/grafica di Impostazioni › Agenti) e conferma esplicita |
| Server MCP del progetto | `--setting-sources user,project,local` al posto di `user` | carica `.mcp.json`, plugin, hook e permessi del progetto: eseguono codice del progetto; conferma con l'avviso sugli hook |
| MCP «Tutti» | in `--allowedTools` un prefisso `mcp__<server>` per ogni server noto | server noti = visti da Claude (`system/init`) in questa chat o nelle altre del progetto, più quelli del `.mcp.json` dello spazio se le impostazioni del progetto sono caricate |
| MCP «Solo questi…» | le regole `mcp__server`, `mcp__server__*`, `mcp__server__strumento` | i server dei plugin si chiamano `mcp__plugin_<plugin>_<server>` |

Edit/Write restano governati da modalità e spazio di lavoro come prima. **Bash equivale a scrivere**: una chat con Bash (regole o completo) prende il blocco di scrittura come la modalità Modifica, con gli stessi rilasci; se è occupato il turno parte in sola lettura e senza Bash, e lo dice. Cambiando spazio di lavoro Bash si spegne (le regole restano, inattive). Le regole sono validate (in chat, nei predefiniti e al caricamento dei file): non vuote, senza a capo, nessun metacarattere di shell fuori dalla sintassi `Bash(prefisso:*)`, niente `Bash(*)`/`Bash(:*)`, nessuna regola che comincia con un programma che lancia altri comandi (`sudo`, `env`, `xargs`, `find`, `nohup`…), nessun interprete senza script (`Bash(python3:*)`, `Bash(bash -c:*)`, `Bash(node -e:*)`, `npx`…), nessun prefisso su programmi distruttivi (`Bash(rm:*)`, `Bash(curl:*)`: solo il comando esatto) né su git verso i remoti (`git push/pull/fetch/clone/ls-remote`: opzioni come `--upload-pack` eseguono comandi), niente programma con sottocomandi da solo o seguito da un'opzione (`Bash(git:*)`, `Bash(git -c:*)`: con `git -c alias…` esegue qualunque cosa) né sottocomandi che eseguono comandi o pacchetti qualunque (`npm exec`, `uv run`, `docker run`, `git config`…); né assegnazioni di variabile in testa (`Bash(PATH=… git:*)`); i nomi si confrontano in minuscolo (APFS non distingue maiuscole): equivalgono a Bash completo, che va dichiarato come tale, niente `mcp__*`, nessun frammento che salti i permessi (`dangerously`, `bypassPermissions`…). Il registro continua a rifiutare i flag pericolosi su tutti gli argomenti al lancio.

**Predefiniti per progetto**: Impostazioni › Chat › «Permessi predefiniti del progetto» (selettore del progetto, stesse opzioni e stessi avvisi, «Salva» disattivato con il motivo se una regola non è valida). Salvati in `~/Library/Application Support/Cortex/chat-permissions.json` (`version: 1`, per id del progetto, scrittura atomica; mancante = sicuri; illeggibile = messo da parte come `chat-permissions.corrotto-<timestamp>.json`, sicuri). Una chat nuova copia i predefiniti del suo progetto alla creazione; poi è indipendente.

**Rifiuti → azione inline.** Il parser estrae i `permission_denials` del `result` (strumento, tool_use_id, input: per Bash il comando, per MCP il nome completo, per Write/Edit il percorso) e riconosce i `tool_result` di rifiuto («… you haven't granted it yet», «This command requires approval», «… needs approval») e di strumento inesistente («No such tool available: …»): la riga dello strumento diventa «negato» (mano, colore di avviso), non «errore». A fine turno, sotto la risposta, il riquadro «Claude non ha potuto usare: …» propone per ciascun rifiuto:

- **Bash**: la regola più stretta ragionevole, modificabile prima di confermare, da un elenco di ammessi: il prefisso solo per uno script relativo allo spazio di lavoro (`./bin/gws-sacred.sh gmail +triage` → `Bash(./bin/gws-sacred.sh:*)`) o per pochi sottocomandi sicuri (`git status/blame`, `swift build/test`, `cargo build/test`, `npm test` → `Bash(git status:*)`); tutto il resto come comando esatto (`git push origin main` → `Bash(git push origin main)`, `rm -rf build` → `Bash(rm -rf build)`); con `|`, `&&`, `;` solo il primo comando semplice (saltando `cd …`) e una nota; nessuna proposta (solo spiegazione) per interpreti, `sudo`, variabili d'ambiente, `$(…)`/backtick, virgolette non chiuse. Mai `Bash(*)` con un click.
- **MCP**: «Consenti … in questa chat» (`mcp__server__strumento`) o «Consenti tutto il server» (`mcp__server`); se lo strumento non esiste perché le impostazioni del progetto non sono caricate (server del `.mcp.json` o plugin), «Abilita server MCP del progetto in questa chat…» con la conferma; se non esiste proprio, solo una spiegazione.
- **Write/Edit**: «Passa a Modifica» (sulla cartella principale con la conferma solita); se la chat è già in Modifica, la spiegazione (fuori dallo spazio o scrittura occupata).
- «Consenti nel progetto…» (stessa regola anche nei predefiniti, con conferma), «Ignora», e con più rifiuti «Consenti tutti (n)» che mostra cosa aggiunge.

«Consenti» aggiunge la regola e, se ora ogni rifiuto del riquadro è coperto, rilancia subito lo stesso messaggio nella stessa conversazione (`--resume`, la regola negli argomenti: testato sugli argomenti esatti), senza ripeterlo nella cronologia, con la nota di sistema «Permesso aggiunto: …» (a Claude arriva preceduto da «[Nota di Cortex: permessi aggiunti in questa chat: …]»); se resta qualcosa di negato, «Rimanda l'ultimo messaggio» lo fa a mano. **Un solo riquadro per turno**: se il nuovo tentativo viene negato di nuovo, il riquadro nuovo sta sotto la nuova risposta e quello precedente resta nella storia come una riga compatta. I predefiniti del progetto valgono solo per le chat nuove: una chat esistente cambia solo con «Usa i predefiniti del progetto» (menu «…» o editor dei permessi). Le regole aggiunte compaiono nell'editor dei permessi e si possono togliere. Il riquadro e il suo stato sono salvati nella conversazione.

**Verificato a mano** (Claude Code 2.1.332, 30/11/2026, fixture in `/tmp` con un `.mcp.json` che dichiara un server MCP stdio in python3 con un solo strumento `ping`, un `.claude/settings.json` con regole e un hook `SessionStart`):

- `--tools` limita solo gli strumenti incorporati: con `--tools Read` gli strumenti MCP dei plugin dell'utente (e di `.mcp.json`, se caricato) restano disponibili; senza regola la chiamata è negata (`permission_denials`, «Claude requested permissions to use mcp__fx__ping, but you haven't granted it yet.»). È il caso «strumenti MCP non permessi» della chat sulla cartella principale.
- `--setting-sources user`: `.mcp.json` non caricato (lo strumento non esiste), hook del progetto non eseguito. `--setting-sources user,project,local`: `.mcp.json` caricato anche senza approvazione esplicita e in una cartella non fidata, hook del progetto eseguito; i `permissions.allow` del progetto vengono **ignorati** finché la cartella non è fidata («Ignoring N permissions.allow entries … this workspace has not been trusted»). `--mcp-config <file>` carica i server senza impostazioni né hook del progetto (non usato: «Server MCP del progetto» deve caricare anche plugin e permessi).
- `--allowedTools`: `mcp__fx`, `mcp__fx__*` e `mcp__fx__ping` pre-approvano; `mcp__*` no (nessun jolly globale) e un nome diverso (`mcp__fx__pong`) no. Per i server dei plugin il prefisso `mcp__plugin_<plugin>_<server>` è riconosciuto (verificato con `--disallowedTools`, che usa lo stesso confronto: tutti gli strumenti del server spariscono dall'`init`, senza chiamarne nessuno). `Bash(./bin/hello.sh:*)` e `Bash(./bin/hello.sh *)` pre-approvano `./bin/hello.sh mondo`; `./bin/other.sh x` e `touch nuovo.txt` vengono negati; `ls` passa comunque (sola lettura). Una regola con spazi (`Bash(./bin/hello.sh mondo:*)`) funziona dentro l'unico argomento separato da spazi. In un comando composto Claude Code controlla ogni parte («The following part requires approval: …»). In `acceptEdits` Claude Code approva da sé i comandi Bash che creano file nella cartella (`touch`).
- `--allowedTools Bash` senza `Bash` in `--tools` non lo rende disponibile; `--disallowedTools Bash` vince anche su `--tools …,Bash` e su una regola `Bash(…)`; `--disallowedTools mcp__fx__ping` toglie lo strumento.

**Limiti.** Con Bash spento Claude dice di non avere Bash senza provarci: non c'è un rifiuto da trasformare in azione, si abilita dal menu Permessi. «MCP: tutti» non ha un jolly: al primo turno in un progetto i server mai visti vengono negati (il riquadro propone la regola o dice che basta rimandare, perché nel frattempo il server è diventato noto). I permessi del progetto valgono solo se la cartella è fidata in Claude Code. Le esclusioni sulle regole Bash sono un elenco, quindi non complete per costruzione: una regola a prefisso accetta qualunque argomento, e con la modalità Modifica Claude può cambiare lo script che una regola consente (`Bash(./bin/x.sh:*)`); le regole vanno lette prima di confermarle. La regola proposta per Bash emula il confronto a prefisso di Claude Code, non lo riproduce: se Claude Code chiede conferma anche con la regola (controlli propri), Cortex lo spiega e non può approvare. Lo strumento inesistente («No such tool available») è riconosciuto dal formato noto ma non riprodotto a mano: con lo strumento assente Claude di solito non lo chiama.

### Marcatore «◇» di fine risposta

Il «◇» in fondo alle risposte non è un difetto del renderer né dello stream: lo scrive Claude stesso, nell'ultimo `text_delta` (verificato: `["Ciao,", " buona giornata!", "\n◇"]`), perché `~/.claude/CLAUDE.md` dell'utente chiede di chiudere ogni risposta in chat con «◇» da solo sull'ultima riga (un «canarino»: se manca, Claude ha perso il contesto delle istruzioni). Con `--setting-sources user` quel file viene caricato; con `--setting-sources project` il «◇» non compare. Quindi non viene tolto dal testo salvato né soppresso alla fonte: una funzione pura (`ChatEndMarker.split`) riconosce una riga finale composta solo da «◇» (spazi e a capo attorno ammessi; non dentro un blocco di codice aperto, non sulla stessa riga del testo; con due «◇» solo l'ultimo) e la separa dal corpo. La bolla mostra il corpo senza la riga e il «◇» discreto accanto all'orario («Claude · 9:33 ◇», help «Marcatore di fine risposta inserito da Claude (da ~/.claude/CLAUDE.md)»), solo a turno concluso; durante lo streaming la riga isolata resta già fuori dal corpo, quindi niente salti. Il JSON salvato resta identico e la selezione del corpo non include il marcatore. Impostazioni › Chat › «Nascondi il marcatore «◇» di fine risposta» (predefinito: mostrato nel piede).

### Persistenza

Un file per chat (`ConversationArchive`), sotto la cartella dei dati (`~/Library/Application Support/Cortex` o `CORTEX_DATA_DIR`):

- `conversations/<id-progetto>/<id-chat>.json`: `{version: 1, conversation}`, date ISO 8601, scrittura atomica. Titolo, session id di Claude, modalità, spazio di lavoro (e se è sparito), permessi e server MCP noti, modello, archiviata, riassunto in attesa, diagnostica dell'ultimo turno (già ripulita), «turno in corso» e messaggi (ruolo, testo, data, stato; strumenti; errori con tipo e suggerimento; riquadri dei rifiuti con stato).
- `conversations/<id-progetto>/index.json`: `{version: 1, projectID, chats}` con id, titolo, spazio, modalità, date (al millisecondo), archiviata, stato dell'ultimo turno, anteprima, permessi e server noti. **La lista legge solo l'indice**; la storia si legge quando si apre la chat o quando serve per un turno.
- **Salvataggio**: si scrive solo la chat che cambia (più l'indice se la sua riga cambia). Messaggio dell'utente, avvio e fine del turno, azioni (rinomina, archivia, permessi…) si salvano subito; durante lo streaming testo e blocchi completati vanno su disco con una scrittura differita, al massimo una ogni 2 s per chat (un'attesa una tantum riarmata alla prima modifica dopo la scrittura, nessun timer periodico; mai una scrittura per delta). Uscendo dall'app ciò che aspetta si scrive. Dopo un crash o un SIGKILL dell'app resta tutto il testo fino a 2 s prima, e alla riapertura il turno risulta «interrotto» con una nota.
- **Migrazione** dal file unico dei round precedenti (`conversations/<id-progetto>.json`): una volta, all'apertura del progetto. Prima un backup `<id-progetto>.pre-v11-<timestamp>.bak.json` (una volta sola), poi i file delle chat che mancano (uno già scritto non si riscrive), poi l'indice, infine si cancella il file unico: se si interrompe a metà, alla riapertura riprende senza duplicare né sovrascrivere. Un file unico illeggibile diventa `<id>.corrotto-<timestamp>.json`, uno di una versione più nuova `<id>.v<N>-<timestamp>.bak.json`, con un avviso.
- **Corruzione**: un file di chat illeggibile si mette da parte (`<id-chat>.corrotto-<timestamp>.json`, mai sovrascritto) con un avviso nella lista, ed esce dall'indice; le altre chat si aprono normalmente. Un indice mancante o illeggibile si ricostruisce dai file delle chat (e una chat con il file ma senza voce si aggiunge).

Rimuovere un progetto da Cortex non cancella le sue chat; «Elimina…» cancella la chat da Cortex (la sessione di Claude Code resta sul Mac).

### Limiti

- Il blocco di scrittura vale fra chat, Sessioni e terminali agente di Cortex: non vede un `claude` lanciato a mano nel Terminale (o in un terminale «Shell» di Cortex) né un agente che scrive in quella cartella da fuori.
- Bash e le impostazioni del progetto sono spenti di default e si abilitano per chat (o come predefiniti del progetto) dal menu «Permessi»: le modifiche al codice restano di preferenza compito delle Sessioni/worktree.
- Le impostazioni utente di Claude Code restano in vigore (i tuoi hook, i server MCP e i loro permessi); quelle del repository solo con «Server MCP del progetto». Il CLAUDE.md del progetto viene comunque letto e può orientare Claude: usa la chat su progetti di cui ti fidi.
- Il turno parziale fermato resta nella sessione di Claude come Claude l'ha salvato; «Riprova» rimanda lo stesso messaggio nella stessa sessione.
- stdout e stderr di Claude Code sono la stessa pipe (ordine garantito dal kernel): «stderr» nella diagnostica sono le righe non JSON.
- Il limite d'uso e lo strumento inesistente non si sono potuti riprodurre a mano: si riconoscono dai formati noti.
- La storia di una chat aperta resta in memoria fino all'uscita dall'app.
- La chat non mostra le richieste di permesso interattive (in `-p` non esistono): un'azione non consentita viene negata e segnalata.

## Cosa è stub

- **MCP**: tre server di esempio per progetto, nessun processo avviato.
- **Attenzioni**: a parte quelle dei terminali (reali, solo in memoria), dati generati da `StubData`, solo in memoria. La quantità varia per progetto (ricavata dall'id) così si vedono anche gli stati vuoti. Segnare un'attenzione come risolta aggiorna il badge ma non sopravvive al riavvio.

## Temi (design system a token)

Il tema è un piccolo layer di token (`DesignTokens`): colori semantici (`accent`, `surface`, `surfaceMuted`, `ink`, `ink2`, `ink3`, `rule`, `success`, `warning`, `danger`, `info`, `tagBackground`/`tagForeground`, `wikilinkForeground`, `badgeBackground`/`badgeForeground`), scala tipografica (`title`, `h1`–`h3`, `body`, `small`, `caption`, `eyebrow` opzionale), spaziature e raggi. Si inietta via Environment e viene applicato a sidebar (riga di stato, pallini), badge, chip dei tag, wikilink (anche nell'editor), tinta dei pulsanti, stati vuoti, intestazioni di sezione e avvisi.

- **Sistema macOS** (default): solo colori semantici e stili di testo di sistema (`system:accent`, `system:secondary`, `textStyle: body`…): è il look nativo, identico a prima dei temi. Un test verifica che il JSON incluso coincida con il fallback in codice.
- **TeamSystem**: costruito dai token reali dell'identità di brand 2025 in `/Users/fmondora/wip/teamsystem/designsystem/teamsystem-tokens.css` (fonte primaria). Accent brand-600 `#3065ab` (scuro: accent-cyan-light `#63bbe8`), chip tag tint-blue + text-accent, wikilink text-accent, badge accent-pink su bianco, avviso amber, critica accent-magenta, info accent-cyan, successo status-good; superfici, ink e rule con varianti chiare/scure del CSS; spaziature 4…64, raggi 3/6/10/16/999. Riferimento secondario (non usato per i valori): `/Users/fmondora/wip/teamsystem/teamsystem-impact/.claude/design-system.md`.
  - Font Roboto (poi Helvetica Neue, poi sistema) **solo se installato**: nessun font nel bundle.
  - Scala tipografica: quella «screen» del CSS (h1 32, h2 24, h3 18, body 16, small 14, caption 12, eyebrow 12/700 maiuscolo +0,08 em) ridotta per il desktop con un fattore unico 13/16 = 0,8125, così i rapporti restano quelli del brand: h1 26, h2 19,5, h3 14,5, body 13, small 11,5, caption 10, eyebrow 10. Il titolo della nota usa la stessa dimensione di h1 (nel CSS è il titolo di pagina).
- **Personalizzati**: Impostazioni › «Carica token da file JSON…» valida il file (errori in italiano con il percorso della chiave, es. «Valore non valido per «colors.accent»: «blu»…») e lo copia in `~/Library/Application Support/Cortex/Themes/<id>.json`. I colori sono `"#RRGGBB"` (anche `#RRGGBBAA`) o `"system:nome"`, oppure `{ "light": …, "dark": …, "opacity": … }`. Le chiavi assenti prendono i valori di «Sistema macOS»; le chiavi di colore sconosciute sono un errore (probabile refuso). Gli id dei temi inclusi sono riservati.
- **Per progetto**: menu contestuale del progetto › «Tema del progetto» (Usa tema app / un tema). Si salva in `projects.json` nel campo opzionale `themeID`; i file scritti prima si leggono senza migrazione. Precedenza: progetto > app > Sistema macOS (un tema non più disponibile ricade su quello successivo).

I file JSON contengono solo token: nessuna immagine, font, logo o altro asset.

## Leggerezza

- Una sola dipendenza esterna (SwiftTerm, AppKit nativo) e nessuna WebView: per il resto solo SwiftUI e AppKit. Nessun asset nel bundle (i temi sono due JSON di ~2 KB).
- Terminali: nessun timer ripetuto né polling nel codice di Cortex (un test scansiona i sorgenti); un timer one-shot per terminale per il silenzio, l'output notificato al main thread al più una volta in volo. In SwiftTerm restano timer ripetuti solo durante il trascinamento di una selezione e mentre è a schermo testo con l'attributo «lampeggiante»; il cursore è fisso.
- La scansione della Knowledge legge per ogni file solo i primi 16 KB (titolo e tag) e riusa i metadati dei file con stessa data e dimensione: il corpo completo si legge solo quando si apre la nota, e in memoria c'è il contenuto di una sola nota alla volta.
- Editor su TextKit 1 con layout non contiguo e **impaginazione in background disattivata**: si impagina solo ciò che si vede. Restyling incrementale per paragrafo. Benchmark (test `LiveMarkdownBenchmarkTests`, nota sintetica da 2 MB densa di sintassi, Mac di sviluppo): styling iniziale ~0,65–0,7 s, apertura dell'editor ~0,75 s, singola battuta ~7,5 ms (peggiore ~11 ms), apertura di un nuovo ``` ~24 ms, salto del cursore all'inizio ~60 ms.
- Agenti: un `Process` per agente attivo, il log si legge con un `DispatchSource` solo mentre il dettaglio è a schermo, al massimo 5.000 righe in memoria; «Ferma» usa un'unica attesa una tantum per il SIGKILL.
- Nessun polling né timer ricorrenti: l'unico osservatore del filesystem è l'`FSEventStream` del progetto selezionato (uno solo, fermato al cambio di progetto). Gli altri progetti si rileggono quando li si seleziona. Le date relative si aggiornano con `TimelineView` una volta al minuto, solo per le righe a schermo.

## Limiti noti

- Il filtro e i chip dei tag nella lista usano i tag dei primi 16 KB del file; il dettaglio della nota mostra tutti i tag (calcolati sul contenuto completo all'apertura).
- Il watcher è attivo solo sul progetto selezionato: gli altri progetti mostrano lo stato dell'ultima scansione finché non li si seleziona.
- Una nota aperta che è un link simbolico non segue le rinomine esterne (vale solo per i file normali); né le segue se FSEvents perde gli eventi (scansione completa). Un `mv` che sostituisce un'altra nota con quella aperta resta al percorso vecchio (lo si tratta come salvataggio atomico). Per una nota link simbolico (es. `CLAUDE.md → AGENTS.md`) la lista aggiorna titolo e tag del link solo alla scansione successiva quando cambia la destinazione; la nota aperta invece si aggiorna subito.
- Il salvataggio atomico non conserva i tag del Finder né gli hard link.
- **Live**: la sintassi riconosciuta è quella di uso quotidiano (vedi sopra), non tutto CommonMark: niente tabelle formattate, immagini (restano link), HTML, titoli setext, codice indentato di 4 spazi, enfasi annidata complessa o link di riferimento. I marcatori nascosti restano nel testo: VoiceOver, copia e ricerca li vedono (il testo è il Markdown vero). Aprire o chiudere un ``` in una nota grande ristilizza tutto ciò che cambia contesto, fino alla fine se il blocco resta aperto. Le larghezze di rientro delle righe a capo sono calcolate sul prefisso (approssimate per i prefissi misti). Il tema cambia colori e font del testo Live; Sorgente resta monospaziato.
- **Sorgente**: l'evidenziazione lavora riga per riga: le righe dentro un blocco di codice recintato non vengono distinte.
- Il tema si applica ai componenti elencati sopra, non a ogni testo: liste e controlli nativi restano nello stile di sistema. Nel corpo della nota in Lettura i link usano `accent`, i chip dei wikilink e l'editor `wikilinkForeground`.
- Rinominare una nota non aggiorna i wikilink delle altre note. Le note non si possono ancora spostare da Cortex, e nulla si cancella da Cortex. Spostare una cartella non aggiorna i wikilink con percorso.
- Una cartella che diventa vuota perché fuori da Cortex se ne cancellano gli ultimi file non-nota (es. immagini) compare solo alla scansione successiva (⌘R o riselezione): gli eventi dei file non Markdown non vengono seguiti.

- **Agenti**: il dialogo è a turni, non interattivo: ogni messaggio di seguito è una nuova esecuzione che riprende la conversazione, e non si può scrivere all'agente mentre lavora. Se nel worktree si apre a mano un'altra conversazione con la stessa CLI, il seguito riprende quella (la più recente della cartella). Se il primo turno è fallito prima che l'agente salvasse la conversazione, il seguito non trova nulla da riprendere (Claude Code esce con errore). Gli argomenti per continuare non seguono le personalizzazioni degli argomenti normali (es. un altro modello): vanno cambiati anche lì. Gli agenti che chiedono una conferma interattiva non la ricevono (stdin chiuso): con i default escono o saltano l'azione. Un processo che si stacca dal gruppo (`setsid`, demoni) non viene fermato da «Ferma». Se l'app termina in modo anomalo (crash, kill) gli agenti in corso restano vivi orfani; al riavvio la sessione risulta comunque «interrotta». L'output con colori ANSI compare grezzo nel visualizzatore. Le righe oltre 4.000 caratteri sono tagliate nella vista (non nel file). Il rilevamento dipende dalla login shell: una `.zshrc` che chiede input o impiega più di 4 s fa ripiegare sul PATH di riserva. Il comando di Gemini non è stato provato.
- **Sessioni**: il worktree di una sessione senza agente si usa a mano (Finder, Terminale, editor). «Approva e unisci» richiede che il repository principale sia già sul branch base (Cortex non cambia branch al posto tuo) e che il worktree non abbia modifiche non committate. Il merge esegue gli hook git del repository. Il diff conta come aggiunte le righe dei file nuovi non tracciati e ignora quelli in `.gitignore`; i file binari compaiono senza conteggio. Le sessioni di progetti non selezionati non si aggiornano finché non si apre la loro vista Sessioni. Un repository con HEAD staccato non può avviare sessioni. Se il progetto è una sottocartella di un repository, il worktree replica l'intero repository e il branch base è quello del repository.
- Renderer Markdown minimale: tabelle mostrate monospaziate; niente immagini, HTML o codice indentato di 4 spazi; gli a capo singoli restano a capo (come Obsidian di default). Gli embed `![[…]]` diventano link.
- La scansione si ferma a 5.000 note: in quel caso la lista Knowledge mostra in cima l'avviso «Mostrate le prime 5.000 note: la cartella ne contiene altre». I file oltre 2 MB vengono saltati.
- Lo stato «cartella mancante» nella sidebar legge il disco a ogni render: su share di rete scollegate può rallentare.
- Le note vengono rilette per intero (con cache) quando si seleziona il progetto o con ⌘R; mentre il progetto è selezionato si aggiornano da sole.
