# T4: Files and notes

*Implementation spec, rev. 1, 5 Dec 2026. Common rules: `00-regole-comuni.md`.*

## Goal

The **Files** tab of a project (and later of a bot): tree, filter, keyboard, ⌘P, breadcrumbs, recents; instant opening; notes in **CodeMirror 6** (Live/Source/Read), code read-only with highlighting; **note from a template** per theme. Fixes the slowness measured on 5 Dec (styling on the main thread).

## Out of scope

Wikilink graph, full-text search, code editing (read-only in v1).

## Sources to port

`KnowledgeScanner.swift`, `KnowledgeTree.swift`, `NoteDocument.swift`, `NoteFileService.swift`, `NoteParser.swift`, `ProjectWatcher.swift`; tests `KnowledgeScanner*`, `KnowledgeTree*`, `NoteDocument*`, `NoteFileService*`, `ConflictGuard*`, `RenameFollow*`, `NoSpuriousWrite*`, `EmptyFolder*`.

## Rust

`files/scanner.rs` (off the UI thread, limits as in Swift: 5,000 notes, files > 2 MB skipped for metadata, first 16 KB), `files/tree.rs`, `files/watch.rs` (`notify` + `notify-debouncer-full`, events `files-changed { projectId, paths }`), `files/doc.rs` (reading with newline/BOM/encoding preserved, atomic writes, conflict check on mtime+hash, rename that follows the file). Commands: `scan_files(projectId) -> Tree`, `read_file(projectId, path) -> FileContent { text | binary | tooLarge, encoding, newline, bom, mtime, hash }`, `write_note(projectId, path, text, expectedHash)`, `rename_path`, `create_note(projectId, dir, templateId)`, `quick_open(projectId, query) -> Vec<Hit>`.

## Frontend

Tree with animated expansion, filter, arrows/Enter, fuzzy ⌘P, breadcrumbs, recents. CodeMirror 6 + `@codemirror/lang-markdown`: Live (hidden markers, styled headings, **incremental** decorations on the viewport only), Source, Read. Debounced autosave, conflict banner («the file changed on disk»). Code: light read-only highlighting. **New note from a template** (templates per theme from the prototype, `themes/templates.ts`). **@file** in the chat composer and side-by-side opening next to the chat.

## Acceptance criteria

1. **First frame < 100 ms** for a 200 KB and a 2 MB note (automatic bench: from the open command to the text in the DOM, test window; plus a vitest bench of CodeMirror's initial state).
2. Editing in a 2 MB note: median per keystroke < 16 ms (measured).
3. Scan of 2,000 fixture notes off the UI thread; the interface stays responsive (no task > 50 ms on the main thread during the scan).
4. `cargo test` with the ported Swift cases: conflicts, rename that follows, no spurious writes, empty folders, encoding/BOM/newline.
5. Watcher: a file changed outside Cortex updates the tree and the open note (if not dirty) within 300 ms.

## Risks

Costly Live decorations: viewport only and incremental. Huge non-text files: «too large» preview.
