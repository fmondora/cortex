Sei nel repo Cortex (app macOS SwiftUI, ~/wip/personal/cortex). Un test dell'interfaccia ha trovato problemi di usabilità. Correggili, aggiungi unit test dove ha senso (Swift Testing, come quelli esistenti), e fai un commit finale (anche più commit logici se preferisci). Non cambiare nulla di non richiesto; resta minimale.

1. Date localizzate in italiano. Tutte le date e le date relative mostrate nell'interfaccia devono usare la locale it_IT in modo coerente (non la locale di sistema). Esempi: «Avviata 49 minuti fa», «modificata 1 ora fa», «ieri», «28 nov 2026 alle 9:28». Oggi compaiono miste ("Avviata 49 minutes ago", "28 Nov 2026 at 9:28"). Centralizza la formattazione in un unico helper (es. in Services/) con locale fissata a it_IT, e usalo ovunque (liste, dettagli, conversazioni, note). Test sull'helper con una data/now iniettabili.

2. Titolo della nota da H1: togli dal titolo i #tag inline (anche in coda), es. «# Spazi #ok» -> titolo «Spazi», ma il tag «ok» deve essere ancora estratto in tags. Attenzione a non rompere titoli con "#" legittimi (es. «C# guide» o «Issue #12» NON sono tag Obsidian se seguono le stesse regole già in NoteParser: riusa le stesse regole dei tag). Test.

3. Il campo di ricerca «Filtra note» oggi è nella toolbar della colonna destra. Spostalo nella colonna centrale (lista), ad esempio con .searchable sulla colonna di mezzo o un campo in cima alla lista, e fai in modo che il filtro si azzeri quando cambia il progetto selezionato (e verifica che si azzeri davvero: oggi la @State resta). Test dove possibile (es. spostando la logica di filtro in una funzione pura testabile).

4. Accessibilità riga progetto nella sidebar: VoiceOver deve leggere nome progetto, percorso e numero di attenzioni non risolte come UN solo elemento con accessibilityLabel in italiano (es. «cortex-fixture, /tmp/cortex-fixture, 3 attenzioni da risolvere»; singolare/plurale corretti; «nessuna attenzione» quando 0; segnala anche se la cartella non esiste più). Usa .accessibilityElement(children: .ignore) + label, o .combine con label esplicita. Funzione che costruisce la label testabile con unit test.

5. Aggiungi un pulsante «Avvia sessione» nella vista Sessioni/Agenti (toolbar o in cima alla lista) e «Nuova conversazione» in Conversazioni, entrambi disabilitati, con .help("In arrivo"). Il README parla già di pulsanti disabilitati: allinea il README se serve.

6. Rinomina l'etichetta di sezione «Agenti» in «Sessioni/Agenti» in modo coerente ovunque: segmented control/picker delle sezioni, titolo/sottotitolo della finestra, menu «Progetto» con ⌘2, stati vuoti, accessibilità. Se il testo lungo non entra nel segmented control, usa icona + tooltip/accessibilityLabel «Sessioni/Agenti», ma il titolo finestra e il menu devono dire «Sessioni/Agenti».

7. Verifica che «Segna come risolta» aggiorni il badge nella sidebar (contatore attenzioni non risolte del progetto). Se c'è un bug correggilo. Aggiungi un unit test su ActivityStore: conteggio non risolte prima e dopo la risoluzione di un'attenzione, e che il badge del progetto ne risente.

8. Il tetto di 5.000 note (KnowledgeScanner.maxNotes) oggi tronca la scansione senza avvisare. Fai in modo che il risultato dello scan includa un flag/valore «troncato» e che la UI di Knowledge mostri un avviso visibile (es. banner/riga in cima alla lista: «Mostrate le prime 5.000 note: la cartella ne contiene altre») quando il tetto è raggiunto. Test con un maxNotes basso iniettato. Aggiorna la sezione «Limiti noti» del README.

Requisiti finali:
- Build e test devono passare con: DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -project Cortex.xcodeproj -scheme Cortex -destination 'platform=macOS' build test
- Se aggiungi file, rilancia `xcodegen generate` e committa anche Cortex.xcodeproj.
- Non toccare ~/Library/Application Support/Cortex/projects.json e non lanciare l'app a lungo.
- Alla fine riportami: cosa hai cambiato per ciascun punto (1-8), esito build/test con numero di test, hash dei commit, e eventuali punti non risolti o dubbi.
