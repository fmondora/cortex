# Cortex

App nativa macOS (SwiftUI, Swift 6, macOS 15+, nessuna dipendenza esterna) per tenere insieme più progetti: note Markdown, server MCP, sessioni Claude Code, conversazioni e segnalazioni.

Stato: **scaffolding**. Struttura, navigazione, lettura e modifica delle note sono reali; il resto è stub.

## Struttura

```
project.yml              specifica XcodeGen (il .xcodeproj è generato ma versionato)
Cortex/
  App/                   entry point, menu e scorciatoie, azioni su progetti e note
  Models/                Project, KnowledgeNote (solo metadati), NoteDocument (nota aperta), ProjectStatus,
                         MCPServer, AgentSession, Conversation, Attention, navigazione
  Stores/                ProjectStore (JSON), KnowledgeStore (metadati note), NoteEditorModel (nota aperta,
                         Lettura/Modifica), ProjectFileMonitor (watcher del progetto selezionato),
                         ActivityStore (stub in memoria)
  Services/              KnowledgeScanner, NoteParser (wikilink/tag), NoteFileService (lettura/scrittura atomica,
                         conflitti, nomi univoci), Debouncer, ProjectWatcher (FSEvents + filtro eventi puro),
                         MarkdownHighlighter,
                         KnowledgeTree (albero cartelle, funzione pura), MarkdownBlockParser, MarkdownInline,
                         DateText (date in it_IT), FolderPicker, StubData
  Theme/                 DesignTokens (token Codable, colori hex/system, tipografia, spaziature, raggi),
                         ThemeStore (temi inclusi + personalizzati, scelta app/progetto)
  Resources/Themes/      theme-system.json, theme-teamsystem.json: solo token, nessun asset
  Views/
    Root/                NavigationSplitView a tre colonne, colonna centrale e dettaglio
    Sidebar/             elenco progetti con badge delle attenzioni aperte
    Knowledge/           elenco note + MCP, dettaglio nota (Lettura) ed editor NSTextView (Modifica)
    Sessions/            sessioni/agenti
    Conversations/       conversazioni
    Attentions/          segnalazioni
    Settings/            Impostazioni (⌘,): tema dell'app, import di token da JSON
    Common/              componenti condivisi a token (pill, chip tag, badge, pallini, intestazioni)
CortexTests/             Swift Testing: ProjectStore, KnowledgeScanner (anche lettura lazy), NoteParser,
                         MarkdownBlockParser, NoteFileService, NoteDocument (autosave, conflitti), Debouncer
                         (clock manuale), MarkdownHighlighter, ProjectStatus, DateText, navigazione, nessuna
                         scrittura spuria (anche con NSTextView vero), filtro eventi FSEvents, decisioni sulla
                         nota aperta, monitor con watcher finto e con FSEventStream vero
```

## Build e test

```sh
brew install xcodegen          # solo se manca
xcodegen generate              # dopo aver modificato project.yml o aggiunto file
DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer \
  xcodebuild -project Cortex.xcodeproj -scheme Cortex -destination 'platform=macOS' build test
```

L'app non è sandboxed (deve leggere cartelle arbitrarie) ed è firmata ad hoc per l'uso locale.

## Scorciatoie

| Tasto | Azione |
|---|---|
| ⌘N | Nuova nota (nella cartella selezionata o in quella della nota selezionata, altrimenti nella root) |
| ⇧⌘N | Nuova cartella (stessa regola) |
| ⌘O | Aggiungi progetto |
| ⌘S | Salva la nota aperta (c'è comunque l'autosalvataggio) |
| ⌘E | Lettura / Modifica della nota aperta |
| ⌘F | Filtra note (passa a Knowledge e mette il focus sul campo) |
| ⌘1…⌘4 | Sezioni del progetto |
| ⌘, | Impostazioni (tema) |
| ⌘R | Rileggi la Knowledge dal disco |

## Cosa è reale

- **Progetti**: aggiunta con NSOpenPanel (anche più cartelle insieme), rimozione dalla lista senza toccare il disco, persistenza in `~/Library/Application Support/Cortex/projects.json`. Un file illeggibile viene rinominato `projects.corrupt-<timestamp>.json` invece di essere sovrascritto.
- **Knowledge**: scansione ricorsiva dei `.md`/`.markdown` (ignora `.git`, `node_modules`, `.obsidian` a qualunque profondità), titolo da frontmatter → H1 → nome file, `[[wikilink]]` e `#tag` stile Obsidian (anche `tags:` nel frontmatter), rendering Markdown a blocchi con wikilink cliccabili tra note.
- **Cartelle**: la lista note è un albero espandibile che rispecchia le cartelle del progetto (stesse esclusioni). Cartelle prima, poi note, in ordine naturale; ogni cartella mostra quante note contiene, sottocartelle comprese. Le cartelle senza note non compaiono, tranne quelle appena create. Il filtro lavora sull'albero: restano solo le cartelle con risultati, aperte; svuotandolo torna l'espansione di prima. Nuova nota / nuova cartella dal menu contestuale di una cartella, dal pulsante in toolbar (menu «Nuovo») o dal menu File. La sezione MCP resta sotto l'albero.
- **Editor**: ogni nota si apre in Lettura o Modifica (toggle in toolbar, ⌘E), sempre dentro Cortex. L'editor è un `NSTextView` monospaziato con undo di sistema ed evidenziazione di heading, `[[wikilink]]`, `#tag` (stesse regole di `NoteParser`) e codice inline; a ogni tasto viene ricolorato solo il paragrafo modificato. Autosalvataggio 1 s dopo l'ultimo tasto (un'unica attesa, nessun timer ricorrente), ⌘S per salvare subito, salvataggio anche cambiando nota e uscendo dall'app; se in quel momento la nota non si può salvare (conflitto aperto, disco non scrivibile) le modifiche finiscono in una copia di recupero «Nome (copia).md» e Cortex lo segnala. Una nota che è un link simbolico (es. `CLAUDE.md → AGENTS.md`) si salva sulla destinazione: il link resta un link. Scrittura atomica nella codifica originale del file (UTF-8 per i file nuovi; se il testo non è rappresentabile, ad esempio un'emoji in un file Windows-1252, si passa a UTF-8). Indicatore «Modificata/Salvata» in toolbar. **Si scrive su disco solo se il testo, ricodificato, è diverso byte per byte dall'ultimo contenuto letto o scritto**: aprire, sfogliare, passare fra Lettura e Modifica, chiudere, o modificare e poi annullare non toccano il file (né mtime né inode); un file mai modificato non subisce normalizzazioni (fine riga CRLF/CR, BOM, codifica Latin-1, newline finale). Passando a Lettura le modifiche si salvano subito.
- **Aggiornamento automatico dal disco**: un solo `FSEventStream` (eventi per file, latenza 0,4 s per coalescere i salvataggi atomici) sulla root del **progetto selezionato**, avviato alla selezione e fermato al cambio di progetto o alla rimozione. Ignora `.git`, `node_modules`, `.obsidian` e i file temporanei (non `.md`) dei salvataggi atomici. La lista si aggiorna su creazione, modifica, cancellazione, rinomina e spostamento di file e cartelle (titoli, tag e conteggi delle cartelle compresi) rileggendo solo i file toccati e, per gli eventi di cartella, solo quel sottoalbero; le scritture di Cortex stesso non costano letture (data e dimensione coincidono già). Eventi persi dal kernel, più di 200 file in un colpo (es. `git checkout`) o eventi arrivati durante una scansione → scansione completa con cache, fuori dal main thread. Se il flusso non parte (cartella assente, volume non montato) si riprova alla scansione successiva riuscita (⌘R o riselezione).
- **Nota aperta e conflitti**: la nota è agganciata per percorso, non per descrittore: cancella+rinomina, file temporanei e file ricreati dopo secondi non la staccano. In Lettura, o in Modifica senza modifiche locali, si ricarica da sola (in Modifica restano selezione e scorrimento, per quanto possibile). Con modifiche locali non salvate Cortex non sovrascrive e chiede: «Ricarica da disco», «Mantieni la mia versione (sovrascrivi)» o «Salva come copia» («Nome (copia).md»). L'impronta SHA-256 del contenuto viene confrontata anche a ogni salvataggio; un evento causato da una scrittura di Cortex (stessi byte) viene scartato. Se il file aperto viene cancellato compare un avviso discreto «Il file non esiste più su disco» con «Ricrea il file»: il testo resta nell'editor e nessun salvataggio lo ricrea da solo (nemmeno se l'autosalvataggio scatta prima che arrivi l'evento). Chiudendo la nota con modifiche non salvate le modifiche vanno in una copia di recupero «Nome (copia).md» accanto alla nota o, se anche la cartella è sparita, nella root del progetto; Cortex lo segnala. Una rinomina che cambia solo maiuscole/minuscole (APFS non le distingue) non duplica la nota nella lista.
- **Nuova nota / Rinomina**: ⌘N chiede il titolo e crea «Titolo.md» con il titolo come H1 (nomi univoci: «Senza titolo.md», «Senza titolo 2.md»…). «Rinomina nota…» (menu File o toolbar della nota) cambia il nome del file e aggiorna la selezione. **I wikilink delle altre note che puntavano al vecchio nome non vengono riscritti.**

- **Sidebar**: la riga di stato del progetto non si tronca mai: in una sidebar stretta passa alla forma breve («3 attese · 1 in corso») e poi su due righe; VoiceOver legge sempre la forma completa («3 ti aspettano · 1 in corso»). Le date relative non sono mai nel futuro: piccoli sfasamenti di orologio o di mtime diventano «adesso».

## Cosa è stub

- **MCP**: tre server di esempio per progetto, nessun processo avviato.
- **Sessioni/Agenti, Conversazioni, Attenzioni**: dati generati da `StubData`, solo in memoria. La quantità varia per progetto (ricavata dall'id) così si vedono anche gli stati vuoti. Segnare un'attenzione come risolta aggiorna il badge ma non sopravvive al riavvio.
- Pulsanti «Avvia sessione» (Sessioni/Agenti) e «Nuova conversazione» (Conversazioni), in toolbar e negli stati vuoti, sono disabilitati (tooltip «In arrivo»), come il campo di invio messaggi.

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

- Nessuna dipendenza esterna, nessuna WebView: solo SwiftUI e AppKit. Nessun asset nel bundle (i temi sono due JSON di ~2 KB).
- La scansione della Knowledge legge per ogni file solo i primi 16 KB (titolo e tag) e riusa i metadati dei file con stessa data e dimensione: il corpo completo si legge solo quando si apre la nota, e in memoria c'è il contenuto di una sola nota alla volta.
- Nessun polling né timer ricorrenti: l'unico osservatore del filesystem è l'`FSEventStream` del progetto selezionato (uno solo, fermato al cambio di progetto). Gli altri progetti si rileggono quando li si seleziona. Le date relative si aggiornano con `TimelineView` una volta al minuto, solo per le righe a schermo.

## Limiti noti

- Il filtro e i chip dei tag nella lista usano i tag dei primi 16 KB del file; il dettaglio della nota mostra tutti i tag (calcolati sul contenuto completo all'apertura).
- Il watcher è attivo solo sul progetto selezionato: gli altri progetti mostrano lo stato dell'ultima scansione finché non li si seleziona.
- Una nota aperta rinominata o spostata fuori da Cortex risulta «non più su disco» (gli eventi di rinomina di FSEvents non dicono in modo affidabile dove è finita): la nuova posizione compare comunque nella lista. Per una nota link simbolico (es. `CLAUDE.md → AGENTS.md`) la lista aggiorna titolo e tag del link solo alla scansione successiva quando cambia la destinazione; la nota aperta invece si aggiorna subito.
- Il salvataggio atomico non conserva i tag del Finder né gli hard link.
- L'evidenziazione dell'editor lavora riga per riga: le righe dentro un blocco di codice recintato non vengono distinte.
- Il tema si applica ai componenti elencati sopra, non a ogni testo: liste e controlli nativi restano nello stile di sistema. Nel corpo della nota in Lettura i link usano `accent`, i chip dei wikilink e l'editor `wikilinkForeground`.
- Rinominare una nota non aggiorna i wikilink delle altre note. Cartelle e note non si possono ancora spostare né cancellare da Cortex.
- Le cartelle vuote create da Cortex restano visibili solo fino al riavvio (poi compaiono quando contengono una nota).

- Renderer Markdown minimale: tabelle mostrate monospaziate; niente immagini, HTML o codice indentato di 4 spazi; gli a capo singoli restano a capo (come Obsidian di default). Gli embed `![[…]]` diventano link.
- La scansione si ferma a 5.000 note: in quel caso la lista Knowledge mostra in cima l'avviso «Mostrate le prime 5.000 note: la cartella ne contiene altre». I file oltre 2 MB vengono saltati.
- Lo stato «cartella mancante» nella sidebar legge il disco a ogni render: su share di rete scollegate può rallentare.
- Le note vengono rilette per intero (con cache) quando si seleziona il progetto o con ⌘R; mentre il progetto è selezionato si aggiornano da sole.
