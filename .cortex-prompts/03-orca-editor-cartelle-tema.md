Sei nel repo Cortex (~/wip/personal/cortex, app macOS SwiftUI, Swift 6, macOS 15+). Implementa il round 3. Un commit separato per ciascuno dei 5 blocchi qui sotto (messaggi di commit in italiano), con unit test (Swift Testing) dove ha senso. Rilancia `xcodegen generate` quando aggiungi file e committa anche Cortex.xcodeproj.

VINCOLO PRIMARIO: LEGGEREZZA. Cortex deve restare il più leggero possibile.
- Nessuna dipendenza esterna (niente SPM/pod), nessuna WebView o editor web: solo SwiftUI/AppKit nativi (NSTextView via NSViewRepresentable per l'editor va bene).
- Lazy loading: lo scan della Knowledge legge solo i metadati necessari alla lista/albero (percorso, nome, data, titolo/tag se servono da una lettura limitata o cache); il corpo completo della nota si carica solo quando la nota viene aperta. Niente contenuti di tutte le note tenuti in memoria. Se oggi KnowledgeNote tiene `content` per tutte le note, rifattorizza (es. contenuto caricato on demand + cache piccola/LRU) mantenendo funzionanti wikilink resolution e filtro (il filtro può lavorare su titolo/percorso/tag).
- Nessun polling in background, nessun Timer ricorrente per il filesystem. Se serve osservare file/cartelle usa FSEvents (FSEventStream) o DispatchSource (file system object source), attivi solo per il progetto selezionato / la nota aperta, e fermali quando non servono.
- Le date relative che si aggiornano: usa TimelineView con schedule a granularità di minuto (o .periodic 60s) solo sulle righe visibili, non timer globali.
- Il design system è un piccolo layer di token (JSON + struct Swift): NESSUN asset pesante (immagini, font, jpg, logo) nel bundle.
- Alla fine riporta: dimensione del bundle .app Debug (du -sh) prima e dopo.

1) Sidebar stile Orca (commit 1)
- Ogni riga progetto ha, sotto nome e percorso, una riga di stato sintetica tipo «1 ti aspetta · 2 in corso» calcolata da: attenzioni non risolte di gravità avviso/critica o sessioni in pausa in attesa (= «ti aspetta») e sessioni attive (= «in corso»). Se non c'è nulla: stato vuoto discreto (es. «Tutto tranquillo» in secondario, o nessuna riga), senza rumore visivo.
- Nella lista Sessioni/Agenti ogni sessione mostra una riga di stato: cosa sta facendo · modello · tempo trascorso, es. «Sistema le date · Opus · 12m». Aggiungi al modello AgentSession i campi `currentActivity` (breve) e `model` (es. "Opus", "Sonnet", "Haiku") e aggiorna gli stub. Formattazione compatta del tempo (12m, 1h 5m, 2g) in italiano, testata.
- Look nativo macOS, calmo, chiaro (non IDE scuro): usa i colori di sistema e la gerarchia tipografica standard; pallini di stato piccoli e sobri.
- Aggiorna la label di accessibilità della riga progetto includendo la riga di stato.

2) Residui (commit 2)
- VoiceOver non deve leggere due volte il numero attenzioni: oggi la riga combinata espone anche AXValueDescription «3» del .badge nativo. Togli il .badge dall'albero di accessibilità (o disegna il contatore dentro la riga e nascondilo con accessibilityHidden), mantenendo un solo elemento con label completa.
- ⌘F porta il focus al campo «Filtra note» (anche se si è in un'altra sezione: passa a Knowledge e metti il focus). Usa @FocusState + comando menu.
- Date relative che si aggiornano da sole (vedi vincolo TimelineView).
- Testi lunghi nelle liste (es. «Dati di esempio: …», anteprime conversazioni, titoli) su massimo 2 righe invece di troncati a 1.

3) Editor Markdown inline (commit 3)
- Sulla nota aperta: modalità Lettura / Modifica con toggle in toolbar e ⌘E. Mai aprire Xcode o app esterne.
- Editor: NSTextView (NSViewRepresentable), font monospace, undo nativo, evidenziazione di base con NSTextStorage/attributi: heading (#…), [[wikilink]], #tag (stesse regole di NoteParser), codice inline. Evidenziazione incrementale sul paragrafo modificato, non ri-colorare tutto il file a ogni tasto.
- Salvataggio su disco: ⌘S e autosave con debounce (~1 s dall'ultimo tasto, non timer ricorrente), scrittura atomica, preservando la codifica (UTF-8 per i nuovi file). Indicatore discreto «Modificata/Salvata».
- Nuova nota (⌘N, nella cartella selezionata o root; nome file da titolo, evita collisioni «Senza titolo 2.md») e Rinomina nota (cambia il nome file; aggiorna la selezione). Non riscrivere i wikilink delle altre note (fuori scope), ma dillo nel README.
- Conflitto: se il file cambia su disco mentre lo stai modificando (osservazione con DispatchSource sulla sola nota aperta, o confronto data/hash al salvataggio), non sovrascrivere in silenzio: mostra un avviso con «Ricarica da disco» / «Mantieni la mia versione (sovrascrivi)» / «Salva come copia». Se non ci sono modifiche locali, ricarica automaticamente.
- Separa la logica in un servizio testabile (es. NoteDocument/NoteFileService) e scrivi test per: salvataggio atomico, debounce (con clock iniettabile), rilevamento conflitto (file modificato esternamente tra load e save), nuova nota con nome univoco, rinomina.

4) Cartelle nella Knowledge (commit 4)
- La lista note diventa un albero di cartelle espandibili (List con children/OutlineGroup o DisclosureGroup) che rispecchia le cartelle del progetto (cartelle escluse come prima: .git, node_modules, .obsidian). Cartelle prima, poi note, ordinamento naturale. Ogni cartella mostra il conteggio delle note contenute (ricorsivo). Le cartelle senza note non compaiono (salvo quelle appena create dall'utente).
- Il filtro funziona sull'albero: mostra solo le cartelle che contengono risultati, espanse automaticamente; svuotando il filtro torna lo stato di espansione precedente.
- Nuova cartella (dentro la cartella selezionata o root) e Nuova nota dentro una cartella (menu contestuale sulla cartella e pulsanti in toolbar/menù).
- Costruzione dell'albero in una funzione pura testata (da elenco percorsi relativi -> albero con conteggi; filtro sull'albero).
- La sezione MCP resta sotto l'albero.

5) Design System TeamSystem configurabile (commit 5)
- Layer di tema: struct `DesignTokens` (colori semantici: accent, surface, surfaceMuted, ink, ink2, ink3, rule, success, warning, danger, info, tagBackground/tagForeground, wikilinkForeground, badgeBackground/badgeForeground; tipografia: famiglia, scala titolo/h1/h2/h3/body/small/caption con size e weight; spaziature; raggi), decodificabile da JSON (Codable, colori in hex "#RRGGBB", con varianti light/dark opzionali), iniettato via Environment.
- Temi inclusi (piccoli file JSON nel bundle, niente asset):
  a) «Sistema macOS» (default): mappa ai colori di sistema (Color.accentColor, .primary, .secondary, NSColor semantic) e font di sistema. È il default e deve dare esattamente il look attuale.
  b) «TeamSystem»: costruiscilo dai token REALI in /Users/fmondora/wip/teamsystem/designsystem/teamsystem-tokens.css (fonte primaria, identità di brand 2025). Leggilo tu (sola lettura, non copiare altri file di quella cartella e assolutamente non gli asset jpg/png/svg/zip). Valori chiave da usare:
     brand-900 #0d2b6b, brand-800 #12448b, brand-600 #3065ab, accent-cyan #0a9cd8, accent-cyan-light #63bbe8, accent-magenta #bc0d6d, accent-pink #e63076, accent-coral #ee7054, accent-amber #f8ad3e, text-accent #1462ad (dark #7ec4ee), tint-blue #cfe8fa, tint-blue-soft #e8f4fc, tint-magenta #fbe9f2, tint-amber #fef3de, surface #ffffff (dark #14161e), surface-muted #f1f5f9 (dark #1c1f29), ink #282a36 (dark #edeff3), ink-2 #454545 (dark #c4c9d4), ink-3 #6b6f76 (dark #98a1b0), rule #d9dce1 (dark #2e3340), status-good #00b050, status-watch = amber, status-progress = pink, status-done = cyan.
     Spaziature 4/8/12/16/20/24/32/48/64; raggi xs 3, sm 6, md 10, lg 16, pill 999.
     Font: Roboto (fallback Helvetica Neue / sistema) — NON includere il font nel bundle: usalo se installato, altrimenti fallback di sistema. Scala "screen": h1 32/700, h2 24/700, h3 18/700, body 16/400, small 14/400, caption 12/400, eyebrow 12/700 maiuscolo tracking 0.08em (per un'app desktop puoi scalare in proporzione, es. body 13–14, ma mantieni i rapporti e documentalo).
     Mappatura suggerita: accent = brand-600 (light) / accent-cyan-light (dark); tag chip = tint-blue + text-accent; wikilink = text-accent; badge = accent-pink su bianco; avviso = amber, critica = accent-magenta, info = accent-cyan, successo = status-good.
     Riferimento secondario (stile dashboard prodotto, NON obbligatorio): /Users/fmondora/wip/teamsystem/teamsystem-impact/.claude/design-system.md (sezioni Badges/Tags, Buttons, Spacing, Border Radius). Se aggiungi un terzo tema «TeamSystem Impact» da lì, va bene ma è opzionale.
     Nel README cita le due fonti (percorsi) e spiega che i JSON contengono solo token.
- Impostazioni (scena Settings, ⌘,): picker del tema a livello app (persistito in UserDefaults/@AppStorage), pulsante «Carica token da file JSON…» (NSOpenPanel) che aggiunge un tema personalizzato (copia il JSON in ~/Library/Application Support/Cortex/Themes/), validazione con messaggio d'errore chiaro se il JSON non è valido. Override per progetto: nel menu contestuale/inspector del progetto «Tema del progetto: Usa tema app / <tema>» persistito nel Project (campo opzionale `themeID`, retrocompatibile con i projects.json esistenti senza quel campo: test di decodifica).
- Applica i token a: sidebar (riga stato, pallini), badge, chip tag e wikilink, pulsanti principali, stati vuoti, intestazioni di sezione, avvisi.
- Test: decodifica JSON tema valido/non valido, risoluzione tema progetto > app > default, retrocompatibilità Project.

Requisiti finali:
- Build e test devono passare con: DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcodebuild -project Cortex.xcodeproj -scheme Cortex -destination 'platform=macOS' build test
- Non toccare ~/Library/Application Support/Cortex/projects.json reale e non lasciare l'app aperta.
- Aggiorna il README (funzioni, limiti, temi, leggerezza).
- Non fare push (lo faccio io).
- Alla fine riportami: per ciascun blocco 1-5 cosa hai fatto, hash dei commit, esito build/test con numero di test, dimensione bundle prima/dopo, e punti aperti/dubbi.
