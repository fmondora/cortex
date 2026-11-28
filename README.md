# Cortex

App nativa macOS (SwiftUI, Swift 6, macOS 15+, nessuna dipendenza esterna) per tenere insieme più progetti: note Markdown, server MCP, sessioni Claude Code, conversazioni e segnalazioni.

Stato: **scaffolding**. Struttura, navigazione e lettura delle note sono reali; il resto è stub.

## Struttura

```
project.yml              specifica XcodeGen (il .xcodeproj è generato ma versionato)
Cortex/
  App/                   entry point, menu e scorciatoie (⌘O, ⌘1…⌘4, ⌘R)
  Models/                Project, KnowledgeNote, MCPServer, AgentSession, Conversation, Attention, navigazione
  Stores/                ProjectStore (JSON), KnowledgeStore (note da disco), ActivityStore (stub in memoria)
  Services/              KnowledgeScanner, NoteParser (wikilink/tag), MarkdownBlockParser, MarkdownInline,
                         DateText (date in it_IT), FolderPicker (NSOpenPanel), StubData
  Views/
    Root/                NavigationSplitView a tre colonne, colonna centrale e dettaglio
    Sidebar/             elenco progetti con badge delle attenzioni aperte
    Knowledge/           elenco note + MCP, dettaglio nota con rendering Markdown
    Sessions/            sessioni/agenti
    Conversations/       conversazioni
    Attentions/          segnalazioni
    Common/              stili condivisi
CortexTests/             Swift Testing: ProjectStore, KnowledgeScanner, NoteParser, MarkdownBlockParser,
                         DateText, ActivityStore, navigazione/filtro/accessibilità
```

## Build e test

```sh
brew install xcodegen          # solo se manca
xcodegen generate              # dopo aver modificato project.yml o aggiunto file
DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer \
  xcodebuild -project Cortex.xcodeproj -scheme Cortex -destination 'platform=macOS' build test
```

L'app non è sandboxed (deve leggere cartelle arbitrarie) ed è firmata ad hoc per l'uso locale.

## Cosa è reale

- **Progetti**: aggiunta con NSOpenPanel (anche più cartelle insieme), rimozione dalla lista senza toccare il disco, persistenza in `~/Library/Application Support/Cortex/projects.json`. Un file illeggibile viene rinominato `projects.corrupt-<timestamp>.json` invece di essere sovrascritto.
- **Knowledge**: scansione ricorsiva dei `.md`/`.markdown` (ignora `.git`, `node_modules`, `.obsidian` a qualunque profondità), titolo da frontmatter → H1 → nome file, `[[wikilink]]` e `#tag` stile Obsidian (anche `tags:` nel frontmatter), rendering Markdown a blocchi con wikilink cliccabili tra note.

## Cosa è stub

- **MCP**: tre server di esempio per progetto, nessun processo avviato.
- **Sessioni/Agenti, Conversazioni, Attenzioni**: dati generati da `StubData`, solo in memoria. La quantità varia per progetto (ricavata dall'id) così si vedono anche gli stati vuoti. Segnare un'attenzione come risolta aggiorna il badge ma non sopravvive al riavvio.
- Pulsanti «Avvia sessione» (Sessioni/Agenti) e «Nuova conversazione» (Conversazioni), in toolbar e negli stati vuoti, sono disabilitati (tooltip «In arrivo»), come il campo di invio messaggi.

## Limiti noti

- Renderer Markdown minimale: tabelle mostrate monospaziate; niente immagini, HTML o codice indentato di 4 spazi; gli a capo singoli restano a capo (come Obsidian di default). Gli embed `![[…]]` diventano link.
- La scansione si ferma a 5.000 note: in quel caso la lista Knowledge mostra in cima l'avviso «Mostrate le prime 5.000 note: la cartella ne contiene altre». I file oltre 2 MB vengono saltati.
- Lo stato «cartella mancante» nella sidebar legge il disco a ogni render: su share di rete scollegate può rallentare.
- Le note vengono rilette quando si seleziona il progetto o con ⌘R, non in automatico quando i file cambiano.
