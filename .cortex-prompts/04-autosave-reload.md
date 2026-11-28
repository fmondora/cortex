Sei nel repo Cortex (~/wip/personal/cortex, app macOS SwiftUI, Swift 6, macOS 15+). Round 4. Un commit separato per ciascun blocco (messaggi in italiano), con unit test (Swift Testing). Rilancia `xcodegen generate` se aggiungi file e committa anche Cortex.xcodeproj.

REGOLA ASSOLUTA: non aprire, leggere, elencare, copiare né usare come fixture o test il percorso ~/wip/teamsystem/second-me (né alcuna sua copia). Per test manuali e automatici usa SOLO cartelle temporanee create da te sotto /tmp o in NSTemporaryDirectory. Non toccare ~/Library/Application Support/Cortex/projects.json reale e non lasciare l'app aperta.

VINCOLO: restare leggeri. Nessuna dipendenza esterna, nessun polling/Timer ricorrente per il filesystem, nessuna WebView. Solo FSEvents/DispatchSource.

1) Bug: il salvataggio automatico scrive su disco senza modifiche (commit 1)
Osservato: aprire una nota (Idee.md) ha riscritto il file (mtime cambiato) senza che l'utente avesse digitato nulla. Trova la CAUSA RADICE (es. dirty flag impostato al caricamento, normalizzazione del testo, NSTextView delegate/textDidChange scatenato dall'impostazione iniziale del testo, ri-render SwiftUI che rinvia lo stesso testo, cambio di nota che fa flush del vecchio testo, ecc.) e correggila alla radice, non con un cerotto. Regola: si scrive su disco SOLO se il testo dell'utente è diverso, byte per byte (dati codificati), dall'ultimo contenuto caricato/salvato da disco. Aprire, selezionare, cambiare nota, passare tra Lettura e Modifica, chiudere nota/progetto/app NON deve mai scrivere. Nessuna normalizzazione (fine riga, Unicode, spazi finali, newline finale) su file non modificati.
Test: aprire/selezionare/passare tra note/toggle lettura-modifica/chiudere lascia mtime e byte invariati (usa file con CRLF, senza newline finale, Latin-1, frontmatter, caratteri speciali); modifica + autosave scrive una sola volta; testo identico dopo modifica e annullamento (undo) non scrive; nessuna scrittura per contenuto invariato. Nel messaggio finale descrivi la causa radice trovata.

2) Aggiornamento automatico da filesystem (commit 2)
Quando un .md cambia su disco (modificato da Claude, Obsidian, git, ecc.):
- nota aperta in Lettura: si aggiorna da sola;
- nota aperta in Modifica senza modifiche locali non salvate: si aggiorna in silenzio (mantieni selezione/scroll per quanto possibile);
- nota in Modifica con modifiche locali non salvate: mostra il foglio di conflitto già esistente (Ricarica / Mantieni la mia / Salva come copia);
- l'elenco/albero delle note si aggiorna su creazione, cancellazione, rinomina e spostamento di file e cartelle (conteggi cartelle inclusi, titoli e tag aggiornati per i file cambiati; rileggi solo i file cambiati, non tutta la cartella).
Implementazione: FSEventStream (kFSEventStreamCreateFlagFileEvents, con latency ~0.3-0.5 s per la coalescenza) sulla root del progetto SELEZIONATO, avviato alla selezione e fermato al cambio progetto/chiusura; ignora .git, node_modules, .obsidian (filtra i path); ignora le scritture dell'app stessa (es. registra l'ultimo contenuto/mtime/hash scritto per ogni path e scarta l'evento corrispondente). Gestisci in modo robusto i salvataggi atomici (cancella+rinomina, file temporanei, rename in place) e il caso noto «file ricreato dopo più di 0,3 s» che oggi fa smettere di osservare la nota aperta: con FSEvents sulla root il problema deve sparire (la nota aperta viene riagganciata per percorso, non per file descriptor). Se un file aperto viene cancellato: mostra un avviso discreto («Il file non esiste più su disco») e offri di ricrearlo con il testo corrente, senza perdere il testo in editor. Nessun polling.
Test dove fattibile: separa la logica di coalescenza/filtro dei path e la decisione «cosa fare con la nota aperta» (lettura / modifica pulita / modifica sporca / file cancellato / evento causato dalla propria scrittura) in funzioni pure testabili; test di integrazione con cartella in /tmp e FSEventStream reale se stabile (con timeout), altrimenti con un watcher iniettato.

3) Minori (commit 3)
- La riga di stato della sidebar («3 ti aspettano · 1 in corso») non deve troncarsi in una sidebar stretta (240 pt): vai a capo su due righe o usa una forma breve («3 attese · 1 in corso»), mantenendo la label VoiceOver completa.
- Mai date nel futuro: dove oggi compare «tra 5 secondi» (per piccoli sfasamenti di orologio/mtime), schiaccia a «adesso». Test su DateText.

Requisiti finali:
- DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -project Cortex.xcodeproj -scheme Cortex -destination 'platform=macOS' build test deve passare.
- Aggiorna README (funzioni, limiti noti, nota che il watcher è attivo solo sul progetto selezionato).
- Non fare push.
- Alla fine riportami: causa radice del bug di autosave, cosa hai fatto per blocco, hash dei commit, esito build/test con numero di test, eventuali dubbi.
