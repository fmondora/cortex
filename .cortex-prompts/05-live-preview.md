Sei nel repo Cortex (~/wip/personal/cortex, app macOS SwiftUI, Swift 6, macOS 15+). Round 5. Un commit separato per ciascun blocco (messaggi in italiano), con unit test (Swift Testing). Rilancia `xcodegen generate` se aggiungi file e committa anche Cortex.xcodeproj.

REGOLA ASSOLUTA: non aprire, leggere, elencare, copiare né usare come fixture o test il percorso ~/wip/teamsystem/second-me (né alcuna sua copia). Per test manuali e automatici usa SOLO cartelle temporanee create da te sotto /tmp o in NSTemporaryDirectory. Non toccare ~/Library/Application Support/Cortex/projects.json reale e non lasciare l'app aperta. Non usare sudo.

VINCOLO: restare leggeri. Solo SwiftUI/AppKit/TextKit nativi, nessuna dipendenza esterna, nessuna WebView, nessun polling/Timer ricorrente. File su disco sempre Markdown puro.

1) Bug: testo locale mescolato con quello esterno durante un conflitto (commit 1)
Osservato nel test manuale: nota aperta in Modifica, l'utente digita «LOCALE2» (modifiche non salvate), poi un processo esterno riscrive il file in modo atomico con «modifica ESTERNA». Compare il foglio di conflitto, ma DIETRO il foglio il buffer dell'editor contiene «modifica ESTERNA zionLOCALE2»: il testo locale risulta intercalato col contenuto esterno ricaricato (screenshot ~/wip/personal/cortex-ui-shots/v4-10-conflict-sheet.png).
Trova la CAUSA RADICE (ipotesi: il contenuto esterno viene sostituito nell'NSTextView/binding mentre l'utente sta digitando, la selezione/cursore viene mantenuta e il typing successivo si inserisce nel nuovo testo; oppure il ricaricamento silenzioso viene applicato prima di valutare lo stato sporco; oppure una race tra debounce dell'autosave, aggiornamento del binding SwiftUI e updateNSView; oppure lastLoaded aggiornato prima della decisione). Correggi alla radice.
Garanzia: con modifiche locali non salvate, il contenuto esterno NON entra MAI nel buffer dell'editor finché l'utente non sceglie «Ricarica». «Mantieni la mia» lascia il buffer intatto (e il prossimo salvataggio scrive il testo locale), «Salva come copia» scrive la copia senza toccare il buffer. Anche l'autosave non deve sovrascrivere il file esterno mentre il conflitto è aperto.
Test di regressione: modello editor con modifiche locali + evento esterno → buffer identico byte per byte, conflitto pendente; digitazione durante il conflitto resta nel buffer locale; Ricarica → buffer = contenuto esterno; nessuna scrittura su disco durante il conflitto. Nel messaggio finale descrivi la causa radice.

2) Rinomina esterna della nota aperta (commit 2)
Oggi se un altro programma rinomina/sposta la nota aperta, Cortex la segna «non più su disco» anche se la nuova posizione compare nella lista. Segui la nota al nuovo percorso: abbina per identità del file (URLResourceValues.fileResourceIdentifier / inode, registrato all'apertura e aggiornato dopo ogni salvataggio) e, in fallback, per hash del contenuto tra i file creati nello stesso batch FSEvents (eventi rename con flag ItemRenamed). Aggiorna percorso, titolo e selezione nell'albero senza perdere il buffer né lo stato sporco. Distingui dai salvataggi atomici (stesso percorso ricreato) che devono continuare a funzionare. Solo se non si trova nessun candidato mostra «non più su disco». Test con funzioni pure (decisione su batch di eventi) + test di integrazione in /tmp con mv.

3) Editor live preview stile Obsidian (commit 3, eventualmente più commit)
Modalità di modifica predefinita: live preview (WYSIWYG stile Obsidian) con NSTextView nativo (TextKit 2 se possibile, altrimenti TextKit 1 stabile — scegli e motiva).
- La nota appare formattata: titoli #..###### con dimensione/peso, **grassetto**, *corsivo*, ~~barrato~~, `codice inline` monospace con sfondo, blocchi ``` monospace, elenchi puntati/numerati con rientro, > citazioni con barra/rientro, link [testo](url), [[wikilink]] e #tag come testo stilizzato tipo chip (colore/sfondo del tema), --- come separatore, frontmatter YAML attenuato.
- I marcatori di sintassi (#, **, *, `, [[ ]], >, - [ ]) sono nascosti o fortemente attenuati (es. font minuscolo + colore trasparente) TRANNE nel paragrafo/riga che contiene il cursore (o la selezione), dove la sintassi grezza è visibile. Il cambio di riga del cursore aggiorna solo i paragrafi interessati.
- Checkbox `- [ ]` / `- [x]` cliccabili: il click alterna lo stato modificando solo quel carattere nel testo (è una modifica reale → autosave).
- ⌘-click su un [[wikilink]] apre la nota (riusa la risoluzione esistente); ⌘-click su un link esterno lo apre nel browser.
- IMPORTANTE: gli stili sono SOLO attributi; la stringa del text storage deve essere sempre identica al contenuto del file (nessun carattere sostituito, nessun attachment che altera la stringa). Aprire/selezionare/cambiare modalità non scrive mai su disco; file non toccati restano byte-identici.
- Restyling incrementale: ricalcola gli attributi solo dei paragrafi modificati (più quelli dei blocchi multi-riga coinvolti, es. code fence), non dell'intero documento a ogni battuta. Deve restare fluido su file da 2 MB (misura con un test di performance o un benchmark: tempo di styling iniziale e per singola modifica).
- Mantieni anche «Lettura» (render puro, quello attuale) e «Sorgente» (testo grezzo monospace, l'editor attuale). ⌘E cicla Live → Sorgente → Lettura (o un ordine sensato), con un controllo segmentato in toolbar e label VoiceOver. Ricorda la modalità scelta (UserDefaults).
- Applica i colori/font del tema attivo (Sistema macOS / TeamSystem).
- Tutte le garanzie dei blocchi 1-2 e del round 4 (nessuna scrittura senza modifica, conflitti, ricarica da disco) valgono anche in live preview.
Test: parser/styler markdown → attributi (intervalli per titoli, grassetto, codice, wikilink, tag, marcatori nascosti vs visibili sulla riga del cursore); round-trip (textStorage.string == contenuto file, inclusi CRLF, senza newline finale, emoji, frontmatter); toggle checkbox modifica solo un carattere; restyling incrementale tocca solo il range atteso; benchmark 2 MB.

4) Leggerezza
Nessuna nuova dipendenza. Niente lavoro in background continuo. Riporta dimensione app Release.

Requisiti finali:
- DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -project Cortex.xcodeproj -scheme Cortex -destination 'platform=macOS' -derivedDataPath /tmp/cortex-dd build test deve passare (oggi 119 test).
- Aggiorna README (modalità editor, scorciatoie, limiti noti).
- Non fare push.
- Alla fine riportami: causa radice del bug di intercalazione, cosa hai fatto per blocco, hash dei commit, esito build/test con numero di test, tempi del benchmark 2 MB, limiti e dubbi.
