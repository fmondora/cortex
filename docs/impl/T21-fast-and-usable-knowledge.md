# T21: Knowledge stays fast and clear to use (I15)

*Implementation spec, rev. 1, 8 Dec 2026. Common rules: `00-regole-comuni.md` (English; user-facing name
«Area», identifiers stay `project`). Source: `docs/improvements.md` I15 (read it first: it holds the
measurements and the nine usability findings); Francesco's go-ahead of 8 Dec 2026 (fix the usability
findings too) on top of his two reports that Knowledge › Notes is slow. Excluded: T16b (on hold).*

Four rounds, in order: **T21a** cold open, **T21b** writes, **T21c** shell usability, **T21d** MCP, Ask and
search usability. Each round: one commit, the standard verification, all existing smokes green, its own
smoke (`/tmp` only).

## 0. Baselines (measured by the PM on 8 Dec, release optimisations, real WebView, `/tmp` fixtures)

Fixtures (the PM's generator is not in the repo; write your own with the same shape in the round's smoke
script, with `python3`, under `/tmp`):
- **notes2k**: 2,006 `.md` notes in `area/sub/topic` folders (14 × 7 × 4), YAML frontmatter (`title`, `tags`,
  `date`, `aliases`), 1–5 wikilinks each, 0.8–6 KB, plus six notes of 100–500 KB.
- **notes2k-clutter**: notes2k plus `.git` (3,000 small objects), two `node_modules` trees (9,600 files),
  700 attachments (pdf/docx/xlsx, 40 KB), 500 images, `vendor/` (3,500 code files), `dist/` (40 files):
  6,746 listed entries, 19,000 files on disk.
- **vault5k / repo20k** for T21b: 5,000 notes in 12 × 9 × 5 folders, plus 1,500 attachments, or plus 15,000
  code files (20,000 entries, so the 20,000 cap bites).

| measure (notes2k / notes2k-clutter) | baseline at `57cc8a8` |
|---|---|
| `scan_files` cold, through IPC | 295–330 / 331–359 ms |
| tree JSON | 487 KB / 1,103 KB |
| `scan_files` calls when an area opens on Knowledge | 2 (sidebar column and pane), both cold |
| rows in the DOM after open | 200 notes + 17 (capped, 1,800 notes unreachable) / 400 + 22 |
| **UI thread blocked when expanding «Notes»** | **533 ms** (T17: 1.3–2.3 s) / 541 ms |
| DOM nodes after that expand | 30,711 / 31,752 (T17: 52,698) |
| app CPU in the first 12 s after launch | 0.61 s / 0.93 s |
| app CPU, one agent writing 10 notes/s for 20 s (vault5k / repo20k) | 23 s / 49 s |

## 1. T21a · Cold open (perf)

1. **Windowed rows.** `src/files/FileTree.tsx` (`renderLevel`, `visibleRows` in `tree.ts`) and `NotesList` in
   `src/files/KnowledgeSources.tsx` render only the rows in the scroll viewport plus an overscan, with a fixed
   row height and a spacer for the rest. Remove the 200-row cap of the notes list (`LIST_LIMIT` stays only
   where a «N more» line is still the right answer, e.g. the history list may be windowed too). Keep the
   accessibility: `role="tree"`/`treeitem` with `aria-level`, `aria-setsize`, `aria-posinset`; arrow keys,
   Home/End, type-ahead and «focus this row» (from breadcrumbs or search) scroll the row into view even when
   it is not rendered. With no layout (jsdom) use a default viewport of 600 px so existing tests still see
   their rows.
2. **One tree per area in the DOM.** The Knowledge column (sidebar 2) and the pane's new-tab view must not
   both mount a full tree: the pane shows its recents and the quick-open prompt, the column holds the tree.
   Test: at most one `role="tree"` per area at any time.
3. **One scan per open.** `loadTree` (`src/state/files.ts`) shares one in-flight `scan_files` per area (a
   second caller awaits the first; `treeSeq` keeps dropping stale results). In Rust, `FilesService::scan`
   (`files/mod.rs`) must not `mem::take` the cache: a concurrent caller shares it (read the cache under the
   lock, scan outside it, write back), and two scans of the same area never walk the disk at once (a per-area
   lock; the second takes the warm result).
4. **Staggered launch work.** The first triage refresh (`lib.rs`, thread sleeping 3 s) and the index start
   (`search_commands::ensure_started`, `KnowledgeIndex::start(delay)`) run **after the first screen** (not
   before 2 s after the window shows), one after the other (index pass first; triage when the index has had its
   first pass, at most 8 s after launch). No change to what they do.
5. **Filter.** The tree filter is debounced (120 ms); with windowing a filter that matches 2,000 notes
   renders only the visible rows. `filterTree`, `collectNotes` and `visibleRows` are memoised on their inputs
   (not recomputed on a keystroke in another component).
6. Optional, only if the rest is green and time allows: the title/tags cache per area on disk
   (`<data>/scan-cache.json`, a new rebuildable file, never read as truth when mtime or size differ) so a cold
   launch reads only changed files. Document it if done.

**Acceptance (T21a).** Smoke `scripts/smoke-t21a.sh` (`CORTEX_SMOKE=knowledge-perf`, debug build, `/tmp`, fake
Claude), on notes2k and notes2k-clutter:
1. From opening the area on Knowledge to the first list on screen: under 300 ms.
2. Expanding «Notes» (2,000+ rows): longest UI task under 100 ms; fewer than 150 note rows and fewer than
   6,000 DOM nodes in the document.
3. Scrolling to the end shows the last note; the keyboard End key focuses it. All 2,000 are reachable.
4. `scan_files` is called once per area open (counted in Rust and reported by the smoke), and the report
   gives the cold scan time.
5. Triage and the index do not run before the first screen is up (timestamps in the report).
6. Unit/vitest tests for 1, 2, 3 and 5 (windowing maths, one tree, shared in-flight load, the Rust cache not
   taken by two scanners), plus tests that the existing keyboard behaviour of the tree is unchanged.

## 2. T21b · Writes in an area (perf)

1. **One incremental snapshot per area**, owned by `FilesService` (`files/mod.rs`): entries with title and
   tags, kept in memory. The watcher's changed paths update it (stat; reread the first 16 KB of a changed
   note); a full walk only for the first scan, `rescan` events and folder moves. `scan_files` answers from the
   snapshot when the watcher is running. `TriageService` (`triage.rs`) and the search sources
   (`search/sources.rs`) read the snapshot through a small trait instead of calling `scanner::scan`.
2. **Coalescing.** The `files_service.set_on_changed` callback in `lib.rs` no longer spawns a thread per
   event. Triage runs through one worker with a coalescing queue and looks only at the changed `.md` paths
   (a `#triage` tag added or removed); a full triage pass only at launch and on `rescan`. `files-changed` is
   emitted at most every 250 ms per area (trailing edge), with the union of the paths.
3. **Patch instead of the whole tree.** The frontend (`onFilesChanged` in `state/files.ts`) asks for what
   changed since its revision (a new command, e.g. `files_changes(projectId, sinceRevision)` returning added,
   changed and removed entries, or `full: true` when it must reload). The tree and the sorted notes list are
   updated from the patch. Payload per update is proportional to the changed paths.
4. **Our own autosave** does not trigger a tree reload: a content-only change of a note already in the tree
   updates one entry (mtime, size, title) and nothing else.
5. **The notes cap counts notes first.** In `scanner::scan`, the 5,000-note cap and the 20,000-entry cap are
   independent: notes are always listed up to 5,000; other files fill what is left of the 20,000 (today the
   code files cut 300 of 5,000 notes in the repo20k fixture).
6. Keep every existing guarantee: moves followed, symlink containment, hidden folders, the T20b «once per
   note» triage rule, index freshness.

**Acceptance (T21b).** Smoke `scripts/smoke-t21b.sh` (`CORTEX_SMOKE=knowledge-writes`, `/tmp`) on vault5k and
repo20k with a writer creating 10 notes/s for 15 s:
1. Full directory walks of the area during the burst: at most 1 (counted in Rust); `scan_files` bytes sent
   during the burst under 200 KB.
2. Each new note is in the notes list within 500 ms; the longest UI task during the burst is under 100 ms.
3. Typing in a note (autosave) causes no `scan_files` and no triage pass (counted).
4. The T20b smoke is unchanged and green (`#triage` task created exactly once); search finds the new notes;
   repo20k lists all 5,000 notes.
5. Rust and vitest tests for: snapshot update from paths (create, modify, delete, rename, folder move,
   rescan), the coalescing worker, the patch contract (including `full: true`), the independent caps.

## 3. T21c · Shell usability (I15 B1, B2, B7, B8)

1. **One switcher (B1).** The pane's «Chat · Terminal · Knowledge · Agents» (`MainPane.tsx`) is the only
   switcher. Sidebar 2 (`shell/Sidebar2.tsx`) has no tab strip: it shows what belongs to the active pane
   (chat list for Chat, the source groups for Knowledge, the terminals and Sessions list for Terminal, the
   agents list for Agents), plus the Bots section and the Theme row as today. The persisted `sidebarTab` key
   (`app_state.rs`, `state/resume.ts`) is still accepted when reading and still written as before (no format
   change), but no longer drives the layout; restoring an older state never shows two Knowledge trees or an
   empty column. `SIDEBAR_TABS` in `labels.ts` goes away if nothing uses it.
2. **Editor header that fits (B2).** `NoteEditor.tsx`/`FilesPane.tsx` header: the path (`aria-label` path
   nav) shows the **file name first**, with the folders ellipsised in the middle and the full path in a
   tooltip; the mode switch (Live · Source · Read) never overlaps the path or itself: below a width
   threshold (container query or measured width, 520 px) it collapses to one button with a menu, and
   «Beside the chat» collapses to its icon. Works in a split pane of 360 px.
3. **Sidebar 2 width and text (B7).** Resizable by dragging its right edge (default 300 px, min 240, max
   480), remembered in `tauri-settings.json` as a new optional key (`sidebar2Width`, absent = default),
   double-click resets. Every text in the column truncates with a tooltip instead of wrapping oddly: the
   search placeholder is «Search» (full name «Search knowledge» in the label/tooltip), the group headers
   keep their counts visible, and the bots counter reads «Bots: 0 of 2 running» (queued count in the tooltip).
4. **⌘, opens Settings (B8).** A keyboard shortcut in the app's shortcut handler (next to ⌘B/⌘P) and an
   «Settings…» item with the accelerator in the app menu (`menu.rs`, first submenu, like macOS apps).
   Pressing it again does not stack; it works while a text field has focus.

**Acceptance (T21c).** Vitest tests (each fails without the change): 1. a Knowledge pane with sidebar 2:
exactly one Chat/Terminal/Knowledge/Agents switcher and one Knowledge tree; switching
the pane switches the sidebar; an old state with `sidebarTab:"chat"` and pane Knowledge renders the same as
`"files"`. 2. In a 360 px split pane the header shows the file name and the mode control without overlap
(assert collapsed menu and name text). 3. Width drag/keyboard resize, persistence key, reset; truncation
classes and tooltips; the counter text. 4. ⌘, opens Settings from a focused input; the menu item exists
(Rust test on the menu builder). Smoke `scripts/smoke-t21c.sh` (`CORTEX_SMOKE=shell-usability`) walks the
three states and reports no overlapping boxes (bounding-box intersection check on the header controls) and
no text clipped without a tooltip in sidebar 2. Update the T13a/T17 screen walks so they still cover every
screen.

## 4. T21d · MCP, Ask and search usability (I15 B3–B6, B9)

1. **Saving an MCP (B3).** `AddMcpSheet.tsx`, `KnowledgeSources.tsx` (`McpGroup` `onClose`): opening the saved
   entry never replaces a pinned or unsaved tab and, when the current tab is a clean preview, opens in a new
   tab next to it (the note stays). **Test connection** is available in the sheet before saving: the same
   probe as the saved entry's button (`mcp_commands.rs`/`agentic/mcp_probe.rs`), run on the form's values,
   secrets passed in memory only (never logged, never written, never in the result), the result shown in the
   sheet; Save stays possible when the test fails (with the result visible).
2. **Ask chats (B4).** An Ask chat takes its title from the first question (`Conversation::title_from`, the
   rule chats use) in the tab header, the Ask history menu and «Session & chat history»; the composer's
   placeholder in Ask is «Ask about this area…» (chat keeps «Write to Claude…»; the Composer takes the
   placeholder as a prop). Existing Ask chats titled «New chat» get the title from their first user message on
   display (no rewrite of the files).
3. **Search results (B5).** `KnowledgeSearch.tsx`/`search/mod.rs`: each hit shows the **title** (note title,
   memory title, chat title) as the main line and the path or source as secondary muted text; the snippet is
   plain text (markdown markers, code fences, link syntax and frontmatter stripped), starts and ends on word
   boundaries with «…», and keeps the highlighted match. The same text goes to the Ask tools' results.
4. **User words (B6).** `labels.ts`: `mcpAddedSource` becomes «Added in Cortex.» and `noMcpServers` «No MCP
   servers in this area yet.»; the file names and stores stay in the entry's tooltip/«Details» disclosure and
   in the README. Sweep the Knowledge, MCP and Ask screens for other strings that name a file, a store or a
   format and move them the same way (list them in the README).
5. **Missing area in Add MCP (B9).** An area whose folder is missing is shown disabled, unchecked, with the
   hint «Folder not found», and cannot be saved into; same in the scope boxes (`McpScope.tsx`).

**Acceptance (T21d).** Vitest tests (each fails without the change): 1. save keeps an open clean note and a
dirty one; Test connection in the sheet calls the probe with the unsaved values and never shows the secret
(DOM and calls inspected), Save still possible after a failed test. 2. A new Ask chat is titled from the
question in all three places; placeholder text; old «New chat» chats show their first question. 3. A search
hit renders title, secondary path and a plain-text snippet from a markdown fixture (`**`, fences, links,
frontmatter) with word-boundary cuts and the match highlighted; Rust test for the snippet builder. 4. The
new strings and the sweep list; the Italian and «no Files section» checks stay green. 5. The missing area is
disabled with the hint. Smoke `scripts/smoke-t21d.sh` (`CORTEX_SMOKE=mcp-ask-usability`, fake MCP server in
`/tmp`, fake Claude): adds an MCP with a secret after a successful test, keeps the open note, asks one
question, searches, and checks every point above on the live UI; `secretLeaks:0`.

## 5. After the four rounds (PM, not Claude)

Re-measure notes2k, notes2k-clutter, vault5k and repo20k against §0; report before/after; rebuild the
Release bundle (`env -u CORTEX_DATA_DIR npx tauri build --bundles app`) without opening it.
