# T4: File e note

*Spec di implementazione, rev. 1, 5/12/2026. Regole comuni: `00-regole-comuni.md`.*

## Obiettivo

La scheda **File** di un progetto (e poi di un bot): albero, filtro, tastiera, ⌘P, briciole, recenti; apertura istantanea; note in **CodeMirror 6** (Live/Sorgente/Lettura), codice in sola lettura con evidenziazione; **nota da template** per tema. Risolve la lentezza misurata il 5/12 (styling sul thread principale).

## Fuori scope

Grafo dei wikilink, ricerca full-text, editing del codice (solo lettura in v1).

## Fonti da portare

`KnowledgeScanner.swift`, `KnowledgeTree.swift`, `NoteDocument.swift`, `NoteFileService.swift`, `NoteParser.swift`, `ProjectWatcher.swift`; test `KnowledgeScanner*`, `KnowledgeTree*`, `NoteDocument*`, `NoteFileService*`, `ConflictGuard*`, `RenameFollow*`, `NoSpuriousWrite*`, `EmptyFolder*`.

## Rust

`files/scanner.rs` (fuori dal thread UI, limiti come Swift: 5.000 note, file > 2 MB saltati per i metadati, primi 16 KB), `files/tree.rs`, `files/watch.rs` (`notify` + `notify-debouncer-full`, eventi `files-changed { projectId, paths }`), `files/doc.rs` (lettura con newline/BOM/encoding preservati, scrittura atomica, controllo di conflitto su mtime+hash, rinomina che segue il file). Comandi: `scan_files(projectId) -> Tree`, `read_file(projectId, path) -> FileContent { text | binary | tooLarge, encoding, newline, bom, mtime, hash }`, `write_note(projectId, path, text, expectedHash)`, `rename_path`, `create_note(projectId, dir, templateId)`, `quick_open(projectId, query) -> Vec<Hit>`.

## Frontend

Albero con espansione animata, filtro, frecce/Invio, ⌘P fuzzy, briciole, recenti. CodeMirror 6 + `@codemirror/lang-markdown`: Live (marcatori nascosti, titoli stilizzati, decorazioni **incrementali** solo sul viewport), Sorgente, Lettura. Autosave con debounce, banner di conflitto («il file è cambiato su disco»). Codice: evidenziazione leggera in sola lettura. **Nuova nota da template** (template per tema dal prototipo, `themes/templates.ts`). **@file** nel compositore della chat e apertura affiancata alla chat.

## Criteri di accettazione

1. **Primo fotogramma < 100 ms** per una nota da 200 KB e da 2 MB (bench automatico: dal comando di apertura al testo nel DOM, finestra di prova; più un bench vitest dello stato iniziale di CodeMirror).
2. Modifica in una nota da 2 MB: mediana per tasto < 16 ms (misurata).
3. Scansione di 2.000 note fixture fuori dal thread UI; l'interfaccia resta reattiva (nessun task > 50 ms sul main durante la scansione).
4. `cargo test` con i casi Swift portati: conflitti, rinomina che segue, nessuna scrittura spuria, cartelle vuote, encoding/BOM/newline.
5. Watcher: un file modificato fuori da Cortex aggiorna albero e nota aperta (se non sporca) entro 300 ms.

## Rischi

Decorazioni Live costose: solo viewport e incrementali. File enormi non di testo: anteprima «troppo grande».
