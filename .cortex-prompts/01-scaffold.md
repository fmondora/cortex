Crea da zero in ~/wip/personal/cortex un'app nativa macOS chiamata "Cortex" (SwiftUI, Swift 6, target macOS 15+, nessuna dipendenza esterna).

Obiettivo: scaffolding di un'app multi-progetto. Niente logica avanzata, solo struttura solida, compilabile e navigabile.

1. Progetto Xcode
- Genera il progetto con XcodeGen (project.yml); se xcodegen manca, installalo con brew. Target app "Cortex" + target di unit test "CortexTests".
- Bundle id: it.sacredspace.cortex. App non sandboxed per ora (deve leggere cartelle arbitrarie).

2. Modello dati (cartella Models/)
- Project: id, nome, percorso della cartella root su disco, data di aggiunta.
- KnowledgeNote: file .md dentro la cartella del progetto (titolo, percorso relativo, data modifica, contenuto; riconosci [[wikilink]] e #tag stile Obsidian).
- MCPServer: nome, comando, argomenti, stato (solo modello + dati stub).
- AgentSession: sessione/agente Claude Code legata al progetto (id, titolo, stato: attiva/in pausa/finita, avvio). Solo stub.
- Conversation: elenco messaggi (ruolo, testo, data). Solo stub.
- Attention: segnalazione da mostrare all'utente (titolo, dettaglio, gravità: info/avviso/critica, progetto, data, risolta sì/no).

3. Persistenza
- ProjectStore (@Observable) che salva l'elenco progetti in JSON in ~/Library/Application Support/Cortex/projects.json.
- Aggiunta progetto tramite NSOpenPanel (scelta cartella) e rimozione dalla lista (senza toccare i file su disco).

4. Interfaccia
- NavigationSplitView a tre colonne: sidebar con elenco progetti; colonna centrale con le sezioni del progetto selezionato (Knowledge, Sessioni/Agenti, Conversazioni, Attenzioni); dettaglio a destra.
- Knowledge: elenca davvero i file .md della cartella del progetto (ricorsivo, ignora .git, node_modules, .obsidian), mostra il contenuto renderizzato in Markdown; sotto, una sezione "MCP" con i server stub.
- Sessioni/Agenti, Conversazioni, Attenzioni: viste con dati stub realistici e stato vuoto ben fatto.
- Badge nella sidebar col numero di attenzioni non risolte per progetto.

5. Qualità
- Struttura cartelle: App/, Models/, Stores/, Views/<Sezione>/, Services/ (es. KnowledgeScanner).
- Unit test per: salvataggio/caricamento ProjectStore, KnowledgeScanner (trova .md, ignora cartelle escluse, estrae wikilink e tag).
- Build e test devono passare con:
  DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -project Cortex.xcodeproj -scheme Cortex -destination 'platform=macOS' build test
- Inizializza git con un .gitignore adatto e fai un primo commit.

Alla fine scrivi un README breve con struttura, comandi di build/test e cosa è stub, e riportami l'esito di build e test.
