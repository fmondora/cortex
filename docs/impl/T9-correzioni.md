# T9: Markdown tables and the origin of agents

*Fix spec, rev. 1, 6 Dec 2026. Common rules: `00-regole-comuni.md`. Reports by Francesco (t88u).*

*The UI was Italian at the time; the labels below are given in English (the Italian originals are in `tauri/UI.md`, glossary).*

## Goal

Two fixes, no new feature:

1. GitHub Flavored Markdown tables are shown as tables, everywhere Markdown is rendered.
2. The origin of an agent and where it runs are two different things: an agent «from a marketplace» installed on disk is **local**, not «remote». Regenerating the pipeline includes them and uses them without spurious warnings.

## 1. Markdown tables

### Cause (established on the T8 code)

There is no sanitizer removing them. The renderer **does not recognize them**:

- Chat (and every other text that goes through it): our own parser in `tauri/src/chat/blocks.ts`. The block kinds are paragraph, heading, code, list, quote, rule. A GFM table becomes a paragraph with the `|`. `Markdown.tsx` has no `table` case. No CSS style for `table`/`th`/`td`.
- Notes in Live and Read (`tauri/src/files/live.ts`, same editor for the file next to the chat): CodeMirror decorations for headings, bold, italic, links, quotes, fences, rules. Nothing for GFM tables (the Table extension of `@lezer/markdown` / `@codemirror/lang-markdown` must be enabled too, missing today). In Source the `|` stay visible, as they should.
- Attention, SOUL/MEMORY preview, pipeline spec: today they are raw text (`<pre>` or `whitespace-pre-wrap`), not a Markdown renderer. If they stay raw, document it in the README; if one of them is to render Markdown, it uses the **same** parser/component as the chat, with tables.

### To do

- Extend the chat parser with the GFM table block (header row, `:---` alignment row, cell rows; left/center/right alignment). `BlockView` draws it as a `<table>`. Styles in the theme sheet: borders, cells, header, horizontal scrolling, no overflow of the pane.
- Live/Read notes: GFM tables as a real table (widget or equivalent), not as rows of `|`. Source unchanged. File next to the chat = same editor.
- Chat streaming: a closed table (empty line after it) becomes a block; the open tail stays text, like the other blocks.
- No raw user HTML in the cells: only the inline formatting already supported (`code`, bold, italic, and the `@file` buttons where they already exist).

## 2. Origin and where it runs

### Cause (established on the T8 code)

`local` today means «the plugin folder is **in the repo**», not «runs on this Mac»:

- `plugins.rs`: `local` / `local_dir` only if `source` is a path inside the project. A marketplace plugin with a remote source (git/url) has `local: false` even if its files are already on disk.
- `AgenticPane.tsx`: the badge is `p.local ? 'in the repo' : 'remote'`. So «installed from a marketplace, on disk» is labeled **remote**.
- `scan.rs` reads the content only of `enabled && local`: the agents of marketplace plugins **do not enter** the map.
- `pipeline/run.rs` `agent_definitions` keeps only `a.plugin.is_none()`: even a plugin agent already in the map has no definition for the runs.
- T6 had the default of not reading `~/.claude/…`. Reading `~/.claude/projects` and any user memory/chat stays forbidden. For **installed plugins**, Francesco now asks to consider them local if they are on disk.

### Model

Two separate fields, visible in the map, the detail, the inventory and the pipeline:

- **Origin:** `repo` (project files) or `marketplace` (name of the marketplace, and plugin). It is not where it runs.
- **Location:** `local` if the agent/plugin files are on this Mac and the process starts here; `remote` **only** if it really runs elsewhere (`http`/`sse` MCP server, cloud agent). A plugin «from marketplace X» installed on disk is `origin: marketplace X` and `location: local`.

### To do

- Classify plugins and agents this way. Badges and texts: «in the repo», «from marketplace \<name\>», and «remote» only for the remote location. No «Content outside the project: not read» warning on a plugin whose files are on disk and were read.
- Scan: the plugins **enabled in the project** whose files are on disk are read, even if the marketplace source is not a repo path. Allowed paths, in this order: folder declared in the project; known Claude Code cache/installation under `$HOME/.claude/plugins` (or the equivalent documented path). **Only that plugin cache**, never `~/.claude/projects`, never other user files. In tests and smokes: only a fake `HOME` in `/tmp`. No network, no download.
- Inventory and «Read with AI»: the agents of installed plugins are there, with marketplace origin and local location. The proposal may use them. No weakness or «remote» / «not found in this folder» badge for them.
- Running: `agent_definitions` (and any other similar filter) includes the agents of local plugins. A pipeline run can start them with the fake CLI in the tests.

## Out of scope

Wikilinks (T8 gap). Graphical pipeline editor. Downloading or updating plugins from the network. Reading memories and projects in `~/.claude/projects`. Installation, real data, merge into `main`.

## Acceptance criteria

1. **Tables in every Markdown renderer.** A fixture with a GFM table of at least three rows and two columns, plus a cell with `code` and right alignment, is rendered as a `<table>` (right header and cells) in: finished chat message, streaming message after the block closes, note in Live, note in Read, file opened next to the chat. A vitest test for each. In Source the `|` stay.
2. **No injected HTML.** A cell containing `<script>` or HTML tags shows as text, not as DOM.
3. **Local marketplace plugin.** Fixture in a fake `HOME` (`/tmp`): project with a marketplace, enabled plugin, agent file in the fake cache/installation (not in the repo). The map lists it; origin = marketplace (right name); location = local; no «remote» badge. A Rust test that fails if the scan opens anything outside the project and the plugin cache (symlinks and `..` included), and that does not read a `projects` placed on purpose under the fake HOME.
4. **Pipeline.** «Read with AI» (fake agent) includes that agent in the inventory and, if the proposal uses it, the pipeline is valid, without weaknesses or «not found» / «remote» nodes. A run with the fake CLI runs that agent's step.
5. **Smoke `CORTEX_SMOKE` (or script `smoke-t9.sh`).** HOME and data only in `/tmp`: chat or note with a table visible in the DOM; map with the plugin agent `local` + marketplace origin; pipeline proposal containing it, without «remote». Exit 0.
6. The T0–T8 smokes stay green. Standard verification of `00-regole-comuni.md`.

## Risks

- Confusing origin and location again: the tests must assert both fields, not a single boolean.
- Widening the reading to the whole `~/.claude`: only the plugin cache, confined paths, tests that prove it.
- Ambiguous GFM tables (a list containing `|`): the parser is tolerant, the tests cover the canonical case and a slightly crooked one (minimal alignment row).

## Release and processes

A Release instance opened by Francesco is already running (`Cortex Tauri.app`, data in `/tmp/cortex-prova`). **Do not close it and do not touch its processes.** If `npm run tauri build` cannot overwrite that bundle because it is in use, build in another folder (e.g. `src-tauri/target/release-t9/`) and document the path. To try it: a new instance, a new `CORTEX_DATA_DIR` in `/tmp`.

## 3. Interface uniformity (added t89u)

Francesco often sees labels repeated in cascade, in particular **Chat › Chat**. Before touching the texts, make a complete inventory (and put it in the README or in a committed working file, «before» and «after»).

### Starting inventory (read on the T8 code, to be checked and completed)

**Bar 1** (`Rail.tsx`): Attention, Running, Projects, Bots, All (N) / title «All bots (N)», + New bot, Settings.

**Project bar 2** (`Sidebar2.tsx`): title = project name; tabs **Files · Agents · Chat**; under Chat: «New chat», «Recent chats», «Archived»; under Agents: «Running», «Sessions», «Terminals», map entry, Marketplace; Theme row; Bots section.

**Bot bar 2** (`BotSidebar.tsx`): the same tabs **Files · Agents · Chat**; in addition «Bot settings», Enabled projects, Theme. Tab order the same as the project's bar 2, **different** from the pane.

**Pane tabs, project** (`MainPane.tsx`): **Chat · Terminal · Files · Agents**, plus «Session» / «New session» if open.

**Pane tabs, bot** (`BotPane.tsx`): **Chat · Files · Agents · Settings**.

**Titles in the pane:**
- Chat: `<h1>{chat title ?? 'Chat'}</h1>`: without a title, the tab and the title both say «Chat». Bar 2 is already on the Chat section. This is the Chat › Chat case (and sometimes Chat › Chat › Chat).
- Files: `<h1>Files</h1>` with the tab already «Files».
- Agents: breadcrumbs `[project name, 'Agents', …]` with the tab already «Agents» → Project › Agents › Agents, or anyway one «Agents» too many.
- Attention / Running pages: a single `h1`, fine.
- «New session»: `h1` equal to the tab.

**Synonyms and capitals:**
- «Chat» everywhere in the interface, but «Resumes the conversation» in the bot sheet; in Rust/TS the type is called `Conversation` (fine in the code, not in the UI).
- «Session» (Cortex worktree, to keep) vs Claude's «session» («cannot find the session») vs «this session» of the open app. Three meanings, not always distinguishable.
- «Running» (bar 1 and page) vs «Running» as a different word in bar 2 vs «Running now» (strip and Attention, in small caps).
- «Settings» vs «Bot settings».
- «Marketplace» vs «Plugins and Marketplace».
- «All bots (N)» in the title, «All (N)» visible.
- Sections in small caps (`uppercase tracking`) mixed with sentence case («New chat», «Archived»).

**Icons:** `MessageSquare` for a chat in «Used by»; elsewhere the chats in a list do not have the same icon. `Sparkles` and `WandSparkles` next to each other (skill vs «Read with AI»). Unify only where they stand for the same concept.

### Rules (to apply everywhere)

1. **One name per concept**, in a central glossary (e.g. `tauri/src/ui/labels.ts`, TypeScript constants, not a full i18n system). The interface imports from there, it does not write navigation labels inline. A test fails if a navigation string (tabs, bar 1 and 2 items, breadcrumbs, page `h1`, `aria-label` of those same regions) does not come from the glossary, and if a child label equals its parent's (tab + title, breadcrumb + tab, two consecutive levels).
2. **A level does not repeat its parent's name.** If the tab is «Chat», the title is the chat's, or «New chat» / the empty state, never «Chat» again. If the tab is «Files» or «Agents», no `h1` or breadcrumb with the same name. Breadcrumbs start from the level below the tab.
3. **Same bar 2 structure** for project and bot: same tabs, same order, same base sections; the bot's extra sections (enabled projects, settings) come after, without renaming «Settings» to «Bot settings» when you are already in the bot (the context is enough).
4. **Same tab order** in the pane and in bar 2, skipping the ones the bar does not have (Terminal lives in the pane). One order: **Chat · Terminal · Files · Agents** (the bot skips Terminal and, in the pane, adds Settings at the end).
5. **Sentence case** for menu items, tabs and page titles: «New chat», «Running», not «NEW CHAT» nor small caps on navigation items. Proper names stay (SOUL, MEMORY, TeamSystem).
6. **Minimum glossary to respect** (unless a better, documented proposal):

| Concept | Single label | Do not use in the UI |
|---|---|---|
| Conversation with Claude or a bot | Chat | Conversation (in the UI) |
| Worktree + Cortex agent | Session | lowercase «session» for this thing |
| Claude process under a chat | (in error messages:) Claude session | Session, alone |
| Current launch of the app | this launch | «this session» if it creates ambiguity |
| Page / bar 1 item for what runs | Running | the bar-2 synonym (as a menu item) |
| Strip of what runs right now | Running now | — |
| Agentic system map | Agents | — |
| Cooperation between agents | Pipeline | — |
| Cortex bot | Bot | — |
| Settings (app or bot) | Settings | Bot settings |
| List of all bots | All bots | All (alone; it may be shortened in bar 1 if space is short, but the `aria-label` stays «All bots») |

### Extra criteria

7. «Before» and «after» inventory in the README (or `tauri/UI.md`): every navigation item, with its file. The after has no parent/child repetitions nor synonyms outside the glossary.
8. Automatic test of the glossary and of «child ≠ parent» (criterion 1). The existing tests on labels (tabs, «New session», etc.) are updated to the new strings, without weakening them.
9. The T9 smoke, if it opens the interface, must not show an identical tab and title visible together.
