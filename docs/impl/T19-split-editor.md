# T19: Split view, typed tabs and a monospaced live-preview Markdown editor

*Implementation spec, rev. 1, 7 Dec 2026. Common rules: `00-regole-comuni.md`. Source: `docs/improvements.md`
I14, go-ahead from Francesco on 7 Dec 2026. Builds on T16a (tabs) and T18 (Knowledge). Two rounds: **T19a**
split view and typed tabs, **T19b** editor and font.*

## 0. Starting state (verify on the code after T18d; do not re-investigate from scratch)

- Knowledge pane with T16a tabs and T18a read-only item tabs (`tauri/src/files/`, `tauri/src/state/files.ts`,
  restore in `src-tauri/src/app_state.rs`).
- Editor: CodeMirror 6 already in use (`@codemirror/*`, `NoteEditor.tsx`, `live.ts` Live/Reading/Source
  modes with decorations on visible lines, GFM tables as widgets, `cmTheme.ts`). Autosave 1 s, conflict
  handling, «text identical to disk is not written» (Rust `write_note`).
- T18 item kinds: note, file, memory, chat, session, MCP result (T18b test/query output), Ask answer (T18d).

## 1. T19a · Split view and typed tabs

1. **Split**: the Knowledge pane splits vertically or horizontally (⌘\ splits right; ⌥⌘\ splits down; drag a
   tab to a pane edge to split there). At most 4 panes (2×2), each with its own tab bar; drag tabs between
   panes; closing a pane's last tab closes the pane; the divider is draggable, sizes remembered.
2. Focus: one active pane (outlined); T16a shortcuts (⌘T, ⌘W, ⌘1–⌘9, ⌃Tab) act on the active pane;
   ⌘⌥←/→ move focus between panes.
3. **Typed tabs**: a tab is `{kind: note | file | memory | chat | session | mcpResult | askAnswer, ref, …}`.
   MCP results and Ask answers are **read-only snapshots** with time and source shown in the tab header, and
   «Refresh» re-runs the query / question (MCP: explicit, confirmed like Test connection; Ask: a new turn).
   Snapshots are stored under `<data>/knowledge-snapshots/` (new, additive) so they survive restart.
4. The same note may be open in two panes: both editors show the same document (one `DocState`), edits in
   one appear in the other, one autosave path.
5. **Restore**: the layout (panes, orientation, sizes, tabs per pane, active pane) is saved per area in
   `tauri-state.json` (optional key, e.g. `knowledgeLayout`; the T16a `tabs` key keeps being written as the
   first pane's tabs for older builds) and restored at start; missing items dropped silently.

Acceptance (T19a):
1. Two notes side by side, each scrollable and editable independently; layout survives restart (vitest +
   Rust round trip + smoke).
2. An MCP result and a note open side by side in two tabs; the MCP tab is read-only with time and source;
   Refresh re-runs (fake MCP) (vitest + Rust).
3. Drag between panes, ⌘\ split, close last tab closes pane (vitest).
4. Same note in two panes stays consistent, one save (vitest).
5. English strings in `labels.ts`; all checks green.
6. Smoke `smoke-t19a.sh`, `CORTEX_SMOKE=split`: two phases; phase 1 splits, opens two notes and an MCP result,
   edits one note, flushes; phase 2 restarts and checks layout and content. Prints
   `{"smoke":"ok","phase":1,"panes":2,"tabs":3,"mcpTab":true}` and
   `{"smoke":"ok","phase":2,"layoutRestored":true,"panes":2,"tabs":3}`; exit 0 under 60 s each.

## 2. T19b · Monospaced live-preview Markdown editor

1. **Live preview (WYSIWYG-style)**: formatting rendered while typing; the raw syntax shows on the line (or
   block) being edited. Covers headings, emphasis, lists, **task lists** (clickable checkbox toggles `[ ]`/
   `[x]` in the text), code blocks (highlighted, fences visible only when editing), tables (T9 widget),
   links and `[[wikilinks]]` (rendered as links; click opens the target note by the Swift/Obsidian resolution:
   file stem, then path, then title; ⌘-click new tab; an unresolved target is shown dimmed, no create flow
   in this round). Extend the existing CodeMirror 6 setup (`live.ts`) rather than replacing it; a new
   dependency only if needed, permissive license, listed in the README and passing the license check.
2. **Byte-stable round trip**: the file on disk stays plain Markdown. Opening and saving a note without edits
   does not change a single byte (BOM, line endings `\r\n`/`\n`, trailing newline or not, trailing spaces,
   tabs, non-ASCII, front-matter all preserved). Editing one line changes only that line's bytes.
3. **Font**: the editor uses a monospaced font by default (`ui-monospace`, SF Mono on macOS; no bundled font).
   Settings › Appearance: editor font family (presets `ui-monospace`, `Menlo`, `SF Mono`, custom text) and size
   (11–24 px). Changes apply at once to every open editor. Headings by weight and size, still monospaced.
   Settings stored as optional keys in `tauri-settings.json`.
4. Performance: same budgets as T4 (2 MB note first frame < 100 ms; key median ≤ 1 ms on the bench note).

Acceptance (T19b):
1. Live preview renders the listed constructs and shows raw syntax on the edited line (vitest on the
   decorations).
2. Task checkbox toggles the text; wikilinks open the resolved note; ⌘-click new tab (vitest).
3. Round trip: a fixture set (CRLF, no trailing newline, BOM, tabs, trailing spaces, unicode, front-matter,
   table, code fence) opened and saved without edits → identical bytes; one-line edit → only that line differs
   (Rust + vitest).
4. Editor text is monospaced; changing family/size in Settings applies at once (vitest).
5. T4 performance measures stay within budget (`smoke-t4`).
6. Smoke `smoke-t19b.sh`, `CORTEX_SMOKE=editor`: opens the fixture set, saves without edits, edits one line in
   one file, toggles a task, changes the font; prints `{"smoke":"ok","roundTrip":<n>,"changedBytesOnlyEdited":true,
   "taskToggled":true,"fontApplied":true}`; exit 0 under 60 s.

## Out of scope for T19

Graph view, creating notes from unresolved links, link rewriting on rename, collaborative editing.
