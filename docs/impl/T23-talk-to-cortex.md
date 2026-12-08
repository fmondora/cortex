# T23: Talk to Cortex: pinned notes and the Cortex agent (I23)

*Implementation spec, rev. 1, 8 Dec 2026. Common rules: `00-regole-comuni.md` (English; user-facing name «Area»,
identifiers stay `project`). Source: `docs/improvements.md` I23 and I13 step 5 (read them first); Francesco's
request of 8 Dec 2026: «@cortex pinna kpi-acqua» should pin the note in Knowledge. Excluded: T16b (on hold).*

Two rounds, in order: **T23a** pinned notes (manual), **T23b** talk to Cortex. Each round: one commit, the standard
verification, all existing smokes green, its own smoke (`/tmp` only). T23 is the first, small piece of the Cortex
brain (I13 step 5), brought forward by Francesco on 8 Dec 2026; the rest of the brain stays later.

## 0. Decisions to confirm with Francesco (defaults, changeable)

Item numbers are stable.

1. **«Pinned in Knowledge»** = a **Pinned** group at the top of the area's Knowledge column, not a pinned tab
   (pinned tabs, T16a, stay as they are and are unrelated).
2. **Pins are app state**, in `<data>/tauri-areas.json`; never written into the note (no front matter, no tag).
3. **Cortex answers with Claude headless**; local engines (Codex/Qwen on Ollama) later, after T22a/b.
4. **Every Cortex action can be undone** (toast and transcript line), and is recorded in a small action log.
5. **Cortex acts only in enabled areas.** Per area, «Cortex may act here» in the area settings, **on** by default
   for every area; stored in `tauri-areas.json` as `cortexOff: ["<UUID>", …]` (absent = on).
6. **The Cortex chat is one continuing conversation** (like a bot's chat), with «New conversation».

## 1. Current state (read in the code by the PM)

- `tauri/src/chat/Composer.tsx`: text and `@file` mentions (`mentionAt`, `fileReference`); `@cortex` is plain text
  sent to the chat's agent.
- `tauri/src-tauri/src/bots/mcp.rs`: the `cortex` MCP server, one per turn on a private socket (`TurnServer`).
  `McpServer::call` checks (1) the area is enabled for the bot, (2) the bot's mode (`decide`); beyond the mode an
  action becomes a proposal. `McpHandler` is what a turn's socket serves: an Ask turn gets a handler with only
  `cortex_search`/`cortex_read`. Status tools: `cortex_list_projects`, `cortex_project_status`.
- `tauri/src-tauri/src/search/tools.rs`: `cortex_search`/`cortex_read` take a `Scope { known, enabled }`; an area
  outside `enabled` is refused, an item outside it is not found.
- `tauri/src/files/KnowledgeSources.tsx`: groups Notes & files, MCP servers, Bot memories, History
  (`AREA_GROUPS`, collapsible per place in `state/knowledge.ts`). No pinned list.
- `tauri/src/state/files.ts`: pinned **tabs** (`setPinned`, T16a); `relocate(projectId, from, to)` follows a note
  the watcher saw move (`files/watch.rs` `Changes.renamed`/`arrived`).
- `create_note(project, dir, title, body)` (`lib.rs`, `files/doc.rs`); templates live in TS only
  (`themes/templates.ts`, used by `NewNoteMenu` in `FilesPane.tsx`).
- No toast component exists. `tauri-areas.json` is introduced by T22c.

## 2. T23a · Pinned notes (manual)

1. **Pin / Unpin** in three menus: the note's context menu in the Knowledge column and the tree, the editor
   header menu, the tab menu (`NoteTabs.tsx`). Only for notes and files of an area, not for memories, chats, MCP.
2. **The group.** «Pinned» at the top of the Knowledge column (above Notes & files), hidden when empty, same
   `Group` look (collapsible, count). Order = pin time (newest last); drag to reorder, and ⌥↑/⌥↓ on a focused row.
   Click opens the note like a row of Notes & files.
3. **Storage.** `<data>/tauri-areas.json`, new key `pinned: { "<UUID>": ["rel/path.md", …] }` (relative to the
   area root, `/` separators, the array order is the display order). Same rules as T22c: atomic write, sorted
   keys, unknown keys kept, corrupt file set aside with a backup. If T22c is not merged yet, create the file and
   its module (`version: 1`) with those rules, so T22c only adds `icons`. Removing an area drops its entry at the
   next write. Read-only data folder: the group shows, Pin/Unpin and drag disabled with a tooltip.
4. **IPC.** `pins_get(projectId)`, `pin_note(projectId, path, index?)`, `unpin_note(projectId, path)`,
   `pins_reorder(projectId, paths)`; event `pins-changed { projectId }` (rare change, allowed by the IPC rules).
   These are the only writers: T23b's tools call the same functions.
5. **Moves and deletes.** A pinned note the watcher sees moved is followed (same path as `relocate`: Rust updates
   the entry on the rename pair, emits `pins-changed`). A pinned note deleted disappears from the group, with a quiet
   line «kpi-acqua was deleted and unpinned» in the column (no Attention, no dialog). A note missing at startup is
   dropped the same way.

**Acceptance (T23a).** Vitest: pin and unpin from each of the three menus, group hidden when empty, order, drag
and keyboard reorder, open on click, disabled on a read-only folder. Rust: round trip of `pinned`, unknown keys
kept, corrupt file → backup, move followed, delete dropped, `projects.json` untouched, a T22c-only file (icons, no
pins) reads. Smoke `scripts/smoke-t23a.sh` (`CORTEX_SMOKE=pinned-notes`): a `/tmp` area, pins two notes, reorders,
renames one on disk (followed), deletes the other (dropped with the line), relaunches, checks the group.

## 3. T23b · Talk to Cortex

1. **Where.**
   - **`@cortex` in any chat** (area or bot, not Ask): a message whose first word is `@cortex` (case-insensitive) is
     routed to Cortex instead of the chat's agent. The composer shows a «Cortex» chip at the left of the field as
     soon as the text starts with it (Backspace on the chip removes it). The message and Cortex's reply appear in
     the same transcript, marked «Cortex» (its own mark and name, not the chat agent's). The chat agent's session
     is not touched (its next turn does not see the Cortex exchange; say so in the README).
   - **The Cortex chat**: a «Cortex» entry at the top of sidebar 1, above the areas, opening a chat with Cortex
     (no `@cortex` needed). Stored like a bot chat, in `<data>/cortex/chats/` (T1 chat format), resumed across
     restarts (T11 rules: no process at startup).
2. **Who.** A Cortex turn = Claude headless, the same stream path as chat turns:
   `--tools ""` (no built-in tools, like Ask), `--mcp-config` with only the `cortex` server,
   `--strict-mcp-config`, `--allowedTools mcp__cortex`, working folder `<data>/cortex/` (created `0700`). A fixed
   system prompt in English (in `cortex_agent.rs`, tested by the English check): who Cortex is, its tools, «answer
   in the user's language», «never guess a note: resolve it with the tools; with several matches ask, with none
   say so», «one action at a time, then say what you did». Context line in the prompt: the chat's area (or bot),
   the user's current area and open note. `@cortex` turns are one-shot (new session each); the Cortex chat resumes
   its session.
3. **Scope.** A new `McpHandler` for Cortex turns (like Ask's), with `Scope.enabled` = areas where «Cortex may
   act here» is on and the folder is not missing. The area in context: the chat's area; for a bot chat, the bot's
   only enabled area if it has one; for the Cortex chat, the area the user has open. Otherwise Cortex asks which.
4. **Tools** (on the existing `cortex` server; the handler serves only these):
   - `cortex_pin_note { projectID?, note }`, `cortex_unpin_note { projectID?, note }`;
   - `cortex_open { target: "area" | "note" | "pane" | "pipeline" | "bot", projectID?, name }` (pane: one of the
     area panes the UI has: Chat, Knowledge, Agents, Settings…; listed in the tool's schema);
   - `cortex_create_note { projectID?, title, template?, folder? }`;
   - existing, for resolving names: `cortex_list_projects`, `cortex_project_status`, `cortex_search`,
     `cortex_read`. No Session, terminal, chat-writing, merge, handoff or memory tool.
5. **Name resolution (in Rust, not left to the model).** `note`: exact relative path; else case- and
   accent-insensitive match on file name without extension and on title; else the search index's title hits. One
   match → act. Several → the tool returns `{ "ambiguous": [{ "path", "title" } … ≤ 8] }` and acts on nothing;
   Cortex asks with the choices (numbered; the user answers «2» or the name). None → the tool returns «No note
   matches “kpi-acqua” in <Area>», Cortex says so. Same rule for area, bot and pipeline names in `cortex_open`.
6. **Actions use the UI's backend.** Pin/unpin call T23a's functions (so `pins-changed` updates the group at
   once); `cortex_open` emits `cortex-open { target, projectId, path? }` and the UI navigates with the quick
   switcher's code; `cortex_create_note` calls `create_note`. Templates: move their definitions out of
   `themes/templates.ts` into one source both sides read (e.g. a JSON imported by TS and embedded in Rust); the
   UI's notes from templates stay byte-identical (test).
7. **Feedback and undo.** Each action shows a line in the transcript («Pinned kpi-acqua in Water» with an Undo link)
   and a toast «Pinned kpi-acqua · Undo» (new small toast component, bottom right, 6 s, one at a time, keyboard
   reachable). Undo: pin ↔ unpin (restoring the old position); open → back to the previous location; create →
   the note moves to the Trash (`trash_dir`) only if unchanged since creation, else Undo is refused with the reason.
   Every action and undo is appended to `<data>/cortex/actions.jsonl` (`{ at, chatId, tool, args, result,
   undoneAt? }`): the first page of the brain's decision log (I13 step 5).
8. **Permission.** Pin, unpin and open are UI state: they run directly in any enabled area. Creating a note follows
   the area chat's write rule: from an area chat in Edit mode it runs directly; from a Read or Plan chat, a bot
   chat or the Cortex chat, Cortex shows «Create “Title” in folder/ from <template>? · Create · Cancel» in the
   transcript and writes nothing until Create. A read-only data folder: pins and create refused with the reason.
9. **Stop and errors.** Stop works as in chats. A turn error shows in the transcript like a chat error; a tool
   refusal is shown to the model as text (the existing `ToolError`).

**Acceptance (T23b).** Rust: each tool against a `/tmp` fixture: scope (enabled, `cortexOff`, missing folder,
unknown area), resolution with 0 / 1 / many matches (accents and case), undo of each action (create refused after
an edit), `actions.jsonl` lines, Cortex turn argv (only the `cortex` server, no built-in tools), handler lists only
the T23b tools, system prompt in English. Vitest: routing of `@cortex` (first word only; `email@cortex.it` and a
mid-text `@cortex` are not routed), the chip, the Cortex chat in sidebar 1 and its restore, transcript marks,
toast + Undo, the create confirmation. Smoke `scripts/smoke-t23b.sh` (`CORTEX_SMOKE=talk-to-cortex`): a `/tmp`
area with `kpi-acqua.md`, «@cortex pinna kpi-acqua» in an area chat, a fake Claude scenario that calls
`cortex_pin_note { note: "kpi-acqua" }`; the note appears in the Pinned group within 500 ms of the tool result;
Undo removes it; a second note name with two matches returns `ambiguous` and pins nothing. Report
`{"smoke":"ok","pinnedMs":N,"undone":true,"ambiguousActed":0}` with N ≤ 500.

## 4. Out of scope

- The rest of the brain: routing between bots, Attentions triage by Cortex, nightly consolidation of sessions
  into memories.
- Voice.
- Cortex acting outside enabled areas, or with tools beyond §3.4 (Sessions, terminals, merges, handoffs).
- Local engines for Cortex (after T22a/b).
