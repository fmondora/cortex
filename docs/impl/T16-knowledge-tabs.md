# T16: Knowledge view with Obsidian-style tabs

*Implementation spec, rev. 1, 7 Dec 2026. Common rules: `00-regole-comuni.md` (everything is in English).
Source: `docs/improvements.md` I12, «vai» from Francesco on 7 Dec 2026. Owner decision on the open question:
**keep the folder tree as an optional secondary view** (a toggle); the knowledge view is the default.*

> **Status, 7 Dec 2026:** T16a (tabs) is done (`64cd738`). **T16b is ON HOLD** pending Francesco's brainstorm on a
> broader Knowledge section (files, MCP, memories, Sessions as knowledge, queryable by chats and agents). §3 is
> kept as a draft input for that brainstorm; do not implement it.

Two rounds, each with its own commit, verification and smoke:
- **T16a · Tabs** in the project's Files pane (renamed «Notes» in the UI only, see §3).
- **T16b · Knowledge**: notes by title, wikilinks, backlinks, quick switcher, full-text search, folder tree as a
  toggle.

## 0. Starting state (checked on the code at 309b0ac; verify, do not re-investigate from scratch)

- UI: `tauri/src/files/` (`FilesPane.tsx` tree or one open file, `FileTree.tsx`, `NoteEditor.tsx` CodeMirror,
  `QuickOpen.tsx` ⌘P fuzzy via Rust `quick_open`, `live.ts` Live/Reading decorations, `tree.ts`),
  `tauri/src/state/files.ts` (per-project trees, recents, the file in the pane and the one beside the chat,
  `DocState` per open note with autosave 1 s, conflict, missing, `draft`).
- Rust: `src-tauri/src/files/` (`scanner.rs` already reads `title` (front-matter `title:`, then first H1, then
  file name) and tags for up to 5,000 notes from the first 16 KB; `parser.rs`; `fuzzy.rs`; `watch.rs`
  watcher; `doc.rs` read/write with hash and `WriteGate`), commands `scan_files`, `read_file`, `file_status`,
  `write_note`, `create_note` in `lib.rs`.
- Restore (T11): `src-tauri/src/app_state.rs` writes `<data>/tauri-state.json` (debounced, Tauri-only,
  unknown keys ignored, wrong values dropped one by one), per project: pane, sidebar tab, chat, terminal,
  Session, `file` and side file. `tauri/src/state/restoreSeed.ts`, `shell/smokeRestore.ts`, smoke-t11.
- Swift reference for links: `Cortex/Services/NoteParser.swift` (`wikilinkMatches`: code and front-matter
  excluded; `[[target|alias]]`, `[[target#heading]]`), `Cortex/Stores/KnowledgeStore.swift`
  (`resolve(wikilink:)`), `Cortex/App/KnowledgeActions.swift` (`createNote`). Read-only.
- Shortcuts in use: ⌘P quick open (`QuickOpen.tsx`). Check the app menu (`lib.rs`) for ⌘W/⌘T/⌘O/⌘1–⌘9
  bindings before adding yours: ⌘W must close the tab, not the window, while the Notes pane has tabs.

## 1. Persisted formats

- Notes stay plain `.md` files in the project folder; the folder is the source of truth. No index file, no
  sidecar, nothing written in the project except what the user edits or creates.
- Tabs are UI state: add an optional per-project key `tabs` to `tauri-state.json`
  (`{ "items": [{ "path": "<relative>", "pinned": bool }], "active": <index> }`), validated like the other keys
  (relative path inside the project, at most 30 tabs, unknown or wrong entries dropped). Keep the existing
  `file` key working (read it as a single tab when `tabs` is absent; keep writing it as the active tab path so
  older builds still restore something).
- The folder-tree toggle is a setting: optional key in `tauri-settings.json` (e.g. `notesView: "knowledge" |
  "folders"`, default knowledge), same validation rules.
- No on-disk key or file renamed.

## 2. T16a · Tabs

Behavior:
1. The Notes pane shows a tab strip above the editor. Opening a note (tree, list, quick switcher, link) opens
   it in the **active tab** if that tab is not pinned and has no unsaved changes, otherwise in a new tab; if
   the note is already open in a tab, that tab is activated (one tab per note).
2. ⌘T opens a new empty tab showing the note list / quick switcher prompt («New tab»); ⌘W closes the active
   tab (on the last tab, it shows the empty state; it never closes the window while the Notes pane is
   focused or visible); ⌘1–⌘8 activate tab n, ⌘9 the last one; ⌃Tab / ⌃⇧Tab next / previous. Shortcuts are
   active only when the Notes pane is the visible pane, and are listed in the tab tooltips.
3. Reorder by drag (pointer events, no new dependency needed; a small permissive one is acceptable if
   justified); pin / unpin from a context menu and a pin icon; pinned tabs sit first, are narrower (title
   truncated), are not replaced by «open in active tab» and need an explicit unpin before ⌘W closes them
   (⌘W on a pinned tab does nothing visible except a short hint).
4. Middle-click closes a tab. A tab shows the note title (T16b; in T16a the file name without extension), a
   dot when it has unsaved changes, and the path in its tooltip.
5. **Per-tab state**: each tab keeps its scroll position, selection and unsaved text when you switch away and
   back. Unsaved text is never lost by switching or closing: closing a tab with unsaved changes saves first
   (same autosave/flush path as today); if the save fails or there is a conflict, ask (Save / Discard /
   Cancel). Editors of inactive tabs may be unmounted as long as their state (text if dirty, scroll, selection)
   is kept in the store and restored on activation; the existing `draft` mechanism is the natural place.
6. Conflict, missing-file and read-only states keep working per tab (the banner belongs to the tab).
7. **Restore**: the open tabs (order, pinned, active) of every project are written to `tauri-state.json` and
   reopened at the next start for the same project; a tab whose file no longer exists is dropped silently.
   Unsaved text is not persisted (autosave already wrote it).
8. The note «beside the chat» stays a single document as today (no tabs there); «Open in Notes» from it opens
   a tab.
9. Performance: switching tabs shows the note in under 100 ms for a 2 MB note (reuse the T4 first-frame
   measure).

Acceptance criteria (T16a):
1. Three notes open in three tabs; switching keeps each tab's scroll and unsaved text (vitest).
2. Opening an already open note activates its tab; opening from the list replaces the active unpinned clean
   tab, otherwise adds a tab (vitest).
3. ⌘T, ⌘W, ⌘1–⌘9, ⌃Tab, ⌃⇧Tab, middle-click work; ⌘W never closes the window from the Notes pane (vitest for
   the handler; Rust/menu check documented).
4. Drag reorders; pin keeps a tab first and out of replacement; ⌘W does not close a pinned tab (vitest).
5. Closing a dirty tab saves; a failed save asks (vitest with the fake IPC).
6. Tabs survive a restart for the same project; missing files dropped; `file` key still read (Rust test on
   `app_state.rs` round trip, plus the smoke).
7. All new strings in English in `labels.ts`; Italian detector and `check-english.sh` green.
8. Smoke `tauri/scripts/smoke-t16a.sh`, `CORTEX_SMOKE=tabs` (two phases like smoke-t11, data and a project
   folder in `/tmp`, fake HOME): phase 1 opens three notes in tabs, pins one, reorders, types unsaved text in
   one, switches away and back, checks the text is still there; flushes and exits. Phase 2 restarts and checks
   the tabs. Output lines `{"smoke":"ok","phase":1,"tabs":3,"pinned":1,"unsavedKept":true}` and
   `{"smoke":"ok","phase":2,"tabsRestored":3,"order":true,"active":true}`; exit 0 under 60 s each.

## 3. T16b · Knowledge

Behavior:
0. The pane tab «Files» is labeled «Notes» (glossary `labels.ts` only; the persisted pane id stays `files`).
1. **Knowledge view (default)**: the Notes pane's left column lists notes by **title** (front-matter `title`,
   else first H1, else file name: the scanner's existing rule), with a filter field, sorted by recently
   modified (toggle: by title). Non-note files (code, images) are not in this list; they stay reachable via
   the folder tree and ⌘P. The path is secondary: tooltip and a «Details» section in the note (path, size,
   modified, tags, incoming/outgoing link counts).
2. **Folder tree toggle**: a segmented control «Notes | Folders» (labels from `labels.ts`) switches the left
   column to the existing `FileTree`; the choice is remembered (`notesView` setting). Sidebar 2 follows the
   same choice. Everything the tree does today keeps working.
3. **Rename by title**: changing the title (H1 or front-matter) changes what the list, tabs and links show;
   no file rename is needed or performed.
4. **Wikilinks**: in Live and Reading modes `[[Target]]`, `[[Target|alias]]` (shows alias),
   `[[Target#Heading]]` (opens the note, scrolls to the heading when found) render as links in the
   `wikilinkForeground` theme color; in Source mode they stay text but ⌘-click still follows. Click opens the
   target in the current tab (T16a rule), ⌘-click in a new tab. Links inside code and front-matter are
   ignored (Swift rule).
5. **Resolution** (as Swift / Obsidian): case-insensitive, `.md` suffix ignored; first by file stem, then by
   relative path without extension, then by title; on ties prefer the same folder as the linking note, then
   the shortest path, then alphabetical (deterministic).
6. **Unresolved link**: rendered dimmed/dashed; clicking offers «Create note “<Target>”» (popover with Create
   / Cancel). Create writes `<Target>.md` (file-name-safe: `/ \ : * ? " < > |` replaced, trimmed, no leading
   dot) in the **same folder as the linking note**, with `# <Target>` as content, through `WriteGate` and the
   existing `create_note` path (no overwrite: if the file exists, open it). Read-only data: the option is
   disabled with the usual read-only reason. Then opens it in a new tab.
7. **Backlinks panel**: a collapsible panel under (or beside) the editor lists every note linking to the
   active note (resolved with rule 5), with the line of context, click to open (⌘-click new tab). «Unlinked
   mentions» are out of scope.
8. **Link index in Rust**: built from the scan (same limits: 5,000 notes, 2 MB), kept up to date by the
   watcher and by Cortex's own writes, off the UI thread. Commands like `note_index(project)` (titles, paths,
   outgoing links) and `backlinks(project, path)`; resolution in Rust so UI and tests share it. Reads the
   whole note for links (not only the first 16 KB) but only for notes ≤ 2 MB.
9. **Quick switcher ⌘O**: searches notes by title (fuzzy, Rust `fuzzy.rs`), path shown dimmed; Enter opens in
   the current tab, ⌘Enter in a new tab; if no match, «Create note “<query>”» (project notes folder: the
   project's notes root used by «New note» today). ⌘P keeps working (files, as today).
10. **Full-text search**: ⇧⌘F (and a search field in the knowledge column) searches note bodies, Rust side,
    case-insensitive, results grouped by note with line snippets and the match highlighted, at most 200 hits,
    cancellable/debounced; Enter opens the note at the line.
11. All of this per project; nothing outside the project folder is read; hidden-folder and symlink rules of
    `scanner.rs` apply.

Acceptance criteria (T16b):
1. The knowledge list shows titles, not filenames; changing the H1/front-matter title updates list, tab and
   link targets without renaming the file (vitest + Rust test).
2. Clicking `[[Note]]` opens it; ⌘-click opens a new tab; alias and heading forms work (vitest).
3. Resolution order and tie-breaking as in rule 5 (Rust unit tests with a fixture matrix).
4. A missing target offers to create it; Create writes the file in the linking note's folder, refuses to
   overwrite, is disabled when read-only (Rust + vitest).
5. Backlinks list every linking note, and update after an edit or an external change (Rust test with the
   watcher, vitest).
6. ⌘O finds by title and creates on no match; ⇧⌘F finds body text with snippets (vitest + Rust test).
7. Folder tree toggle works and is remembered; the tree's existing tests stay green.
8. Links in code blocks, inline code and front-matter are ignored (Rust test).
9. All UI strings in English, in `labels.ts`; fixtures in `/tmp` only.
10. Smoke `tauri/scripts/smoke-t16b.sh`, `CORTEX_SMOKE=knowledge` (data and a vault fixture in `/tmp`, fake
    HOME, ~20 notes with titles different from file names, links, an unresolved link, a link inside code):
    lists titles, opens a note via `[[link]]` in a new tab, follows a second link in the same tab, checks
    backlinks, creates a note from the unresolved link, runs ⌘O and a full-text query. Output
    `{"smoke":"ok","notes":20,"titlesShown":true,"tabs":2,"linkOpened":true,"backlinks":<n>,"created":true,
    "switcher":true,"search":<n>,"codeLinksIgnored":true}`; exit 0 under 60 s. Outside checks: only the
    created file is new in the vault, no other file modified.
11. All smokes T0–T16a stay green; standard verification green; `check-english.sh` green.

## Out of scope

Graph view, unlinked mentions, renaming files when titles change, rewriting links on rename, tabs beside the
chat, split panes, tabs for chats/terminals, sync with Obsidian's `.obsidian` workspace.
