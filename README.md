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
                         Lettura/Modifica), ActivityStore (stub in memoria)
  Services/              KnowledgeScanner, NoteParser (wikilink/tag), NoteFileService (lettura/scrittura atomica,
                         conflitti, nomi univoci), Debouncer, FileWatcher (DispatchSource), MarkdownHighlighter,
                         KnowledgeTree (albero cartelle, funzione pura), MarkdownBlockParser, MarkdownInline,
                         DateText (date in it_IT), FolderPicker, StubData
  Views/
    Root/                NavigationSplitView a tre colonne, colonna centrale e dettaglio
    Sidebar/             elenco progetti con badge delle attenzioni aperte
    Knowledge/           elenco note + MCP, dettaglio nota (Lettura) ed editor NSTextView (Modifica)
    Sessions/            sessioni/agenti
    Conversations/       conversazioni
    Attentions/          segnalazioni
    Common/              stili condivisi
CortexTests/             Swift Testing: ProjectStore, KnowledgeScanner (anche lettura lazy), NoteParser,
                         MarkdownBlockParser, NoteFileService, NoteDocument (autosave, conflitti), Debouncer
                         (clock manuale), MarkdownHighlighter, ProjectStatus, DateText, navigazione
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
| ⌘R | Rileggi la Knowledge dal disco |

## Cosa è reale

- **Progetti**: aggiunta con NSOpenPanel (anche più cartelle insieme), rimozione dalla lista senza toccare il disco, persistenza in `~/Library/Application Support/Cortex/projects.json`. Un file illeggibile viene rinominato `projects.corrupt-<timestamp>.json` invece di essere sovrascritto.
- **Knowledge**: scansione ricorsiva dei `.md`/`.markdown` (ignora `.git`, `node_modules`, `.obsidian` a qualunque profondità), titolo da frontmatter → H1 → nome file, `[[wikilink]]` e `#tag` stile Obsidian (anche `tags:` nel frontmatter), rendering Markdown a blocchi con wikilink cliccabili tra note.
- **Cartelle**: la lista note è un albero espandibile che rispecchia le cartelle del progetto (stesse esclusioni). Cartelle prima, poi note, in ordine naturale; ogni cartella mostra quante note contiene, sottocartelle comprese. Le cartelle senza note non compaiono, tranne quelle appena create. Il filtro lavora sull'albero: restano solo le cartelle con risultati, aperte; svuotandolo torna l'espansione di prima. Nuova nota / nuova cartella dal menu contestuale di una cartella, dal pulsante in toolbar (menu «Nuovo») o dal menu File. La sezione MCP resta sotto l'albero.
- **Editor**: ogni nota si apre in Lettura o Modifica (toggle in toolbar, ⌘E), sempre dentro Cortex. L'editor è un `NSTextView` monospaziato con undo di sistema ed evidenziazione di heading, `[[wikilink]]`, `#tag` (stesse regole di `NoteParser`) e codice inline; a ogni tasto viene ricolorato solo il paragrafo modificato. Autosalvataggio 1 s dopo l'ultimo tasto (un'unica attesa, nessun timer ricorrente), ⌘S per salvare subito, salvataggio anche cambiando nota e uscendo dall'app. Scrittura atomica nella codifica originale del file (UTF-8 per i file nuovi; se il testo non è rappresentabile, ad esempio un'emoji in un file Windows-1252, si passa a UTF-8). Indicatore «Modificata/Salvata» in toolbar.
- **Conflitti**: la nota aperta (solo quella) è osservata con un `DispatchSource` sul file; in più l'impronta SHA-256 del contenuto viene confrontata a ogni salvataggio. Se il file cambia fuori da Cortex e non ci sono modifiche locali la nota si ricarica da sola; se ci sono, Cortex non sovrascrive e chiede: «Ricarica da disco», «Mantieni la mia versione (sovrascrivi)» o «Salva come copia» («Nome (copia).md»).
- **Nuova nota / Rinomina**: ⌘N chiede il titolo e crea «Titolo.md» con il titolo come H1 (nomi univoci: «Senza titolo.md», «Senza titolo 2.md»…). «Rinomina nota…» (menu File o toolbar della nota) cambia il nome del file e aggiorna la selezione. **I wikilink delle altre note che puntavano al vecchio nome non vengono riscritti.**

## Cosa è stub

- **MCP**: tre server di esempio per progetto, nessun processo avviato.
- **Sessioni/Agenti, Conversazioni, Attenzioni**: dati generati da `StubData`, solo in memoria. La quantità varia per progetto (ricavata dall'id) così si vedono anche gli stati vuoti. Segnare un'attenzione come risolta aggiorna il badge ma non sopravvive al riavvio.
- Pulsanti «Avvia sessione» (Sessioni/Agenti) e «Nuova conversazione» (Conversazioni), in toolbar e negli stati vuoti, sono disabilitati (tooltip «In arrivo»), come il campo di invio messaggi.

## Leggerezza

- Nessuna dipendenza esterna, nessuna WebView: solo SwiftUI e AppKit.
- La scansione della Knowledge legge per ogni file solo i primi 16 KB (titolo e tag) e riusa i metadati dei file con stessa data e dimensione: il corpo completo si legge solo quando si apre la nota, e in memoria c'è il contenuto di una sola nota alla volta.
- Nessun polling: l'unico osservatore del filesystem è il `DispatchSource` sulla nota aperta, fermato quando la si chiude. Le date relative si aggiornano con `TimelineView` una volta al minuto, solo per le righe a schermo.

## Limiti noti

- Il filtro e i chip dei tag nella lista usano i tag dei primi 16 KB del file; il dettaglio della nota mostra tutti i tag (calcolati sul contenuto completo all'apertura).
- L'evidenziazione dell'editor lavora riga per riga: le righe dentro un blocco di codice recintato non vengono distinte.
- Rinominare una nota non aggiorna i wikilink delle altre note. Cartelle e note non si possono ancora spostare né cancellare da Cortex.
- Le cartelle vuote create da Cortex restano visibili solo fino al riavvio (poi compaiono quando contengono una nota).

- Renderer Markdown minimale: tabelle mostrate monospaziate; niente immagini, HTML o codice indentato di 4 spazi; gli a capo singoli restano a capo (come Obsidian di default). Gli embed `![[…]]` diventano link.
- La scansione si ferma a 5.000 note: in quel caso la lista Knowledge mostra in cima l'avviso «Mostrate le prime 5.000 note: la cartella ne contiene altre». I file oltre 2 MB vengono saltati.
- Lo stato «cartella mancante» nella sidebar legge il disco a ogni render: su share di rete scollegate può rallentare.
- Le note vengono rilette quando si seleziona il progetto o con ⌘R, non in automatico quando i file cambiano.
