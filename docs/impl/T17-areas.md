# T17: Rename the user-facing concept «Projects» to «Areas»

*Implementation spec, rev. 1, 7 Dec 2026. Common rules: `00-regole-comuni.md`. Source: Francesco's
go-ahead of 7 Dec 2026 («Areas iniziamo con areas» (“Areas, let's start with areas”)). Rationale: Cortex is the substrate; areas are
ongoing (brain cortical areas, and the PARA method).*

## Goal

Everywhere a person (or a bot, when it reads a concept name) sees the word **Project / Projects**, it
becomes **Area / Areas**. The data model, on-disk formats, Tauri commands, tool names and internal
identifiers stay as they are: **zero migration** of Francesco's real data.

## Starting state (checked on the code at 69e16eb; verify, do not re-investigate from scratch)

- Glossary: `tauri/src/ui/labels.ts` (`L.projects` = «Projects», `L.addProject`, `L.projectBar`,
  `L.projectSections`, `L.projectPane`, `L.projectBots`, `L.projectAgents`, `L.enabledProjects`,
  `L.noProjects`, `L.pickProject`, `L.startAnyway`, `P.projectFolder`).
- Hardcoded UI strings (not in the glossary, must move there as they change):
  `tauri/src/shell/Rail.tsx` (`Project ${name}`, `Project name`), `Sidebar2.tsx` (`Project theme`),
  `tauri/src/bots/AllBots.tsx` (`aria-label="Project"`), `tauri/src/chat/Messages.tsx` and
  `ChatList.tsx` («Project MCP servers», «For the project», «No chats in this project.», confirm
  texts), `tauri/src/sessions/AgentsList.tsx` / `NewSession.tsx` («The project is not a git
  repository»), `tauri/src/shell/TempDataBanner.tsx` («projects, chats and state»),
  `tauri/src/pipelines/PipelinePane.tsx` («in the project»). Grep for `\b[Pp]rojects?\b` in
  `tauri/src/**/*.{ts,tsx}` and `tauri/src-tauri` user-facing strings; do not stop at the list above.
- Bot-facing: `tauri/src-tauri/src/bots/runner.rs` system prompt («Projects:», «enabled projects»,
  «You can read the files of the enabled projects»), `bots/mcp.rs` tool **descriptions** and error
  strings («Unknown project», «The project is not enabled…», «List of all Cortex projects…»),
  `bots/store.rs` starter SOUL / default run texts, `bots/mod.rs` default run prompt.
- Checks today: `tauri/src/ui/italian.ts` + `scripts/smoke-t13a.sh` walk screens for Italian;
  `scripts/check-english.sh` does not look for «Project».
- `data-testid` values such as `project-tile`, `project-theme`, `project-title` are used by smokes:
  they are **not** user-visible and must stay.

## What changes (user-facing only)

1. **Glossary and UI.** Every visible string, menu, tooltip, empty state, setting, dialog, Attention
   text, onboarding, `aria-label` / `title` / `placeholder` / `confirm` / banner:
   `Project(s)` → `Area(s)`. Grammar is fixed: «a project» → «an area», «the project's» → «the
   area's», «this project» → «this area», «Enabled projects» → «Enabled areas», «project folder» →
   «area folder», «Start anyway in the project folder» → «Start anyway in the area folder»,
   «Project bar/pane/sections/bots/agents» → «Area …», «No projects yet» → «No areas yet»,
   «Pick a project» → «Pick an area», «Add project» → «Add area», «Project name/theme» →
   «Area name/theme». Sentence case as in the glossary. New or moved strings go through `labels.ts`
   (`L` / `P` / `T`); hardcoded leftovers are not allowed for these phrases.
   Glossary **keys** may stay (`L.projects`, `L.addProject`, …) so call sites and nav checks do not
   churn; only the **values** must change. Renaming a key is allowed only if every call site and test
   is updated in the same commit and navCheck stays green.
2. **Bot-facing concept names.** System-prompt section titles and sentences, `cortex_*` tool
   **descriptions** and parameter *descriptions*, tool error strings the bot reads, default / starter
   bot SOUL and run prompts: «project» as a concept becomes «area». Examples:
   heading `Projects:` → `Areas:`; «enabled projects» → «enabled areas»;
   `cortex_list_projects` description «List of all Cortex projects…» → «List of all Cortex areas…»;
   «Unknown project: {id}.» → «Unknown area: {id}.».
   **Tool names and parameter names stay:** `cortex_list_projects`, `cortex_project_status`,
   `projectID` / `projectId` / `project_id`. Do not add a second tool name unless a trivial alias is
   needed for a description that must mention the name (`cortex_list_projects` still lists areas).
   Parameter descriptions may say «area id» (the parameter is still `projectID`).
3. **User-visible docs.** `tauri/README.md`: add a short glossary note near the top,
   «**Area** (formerly **Project**)», and describe this round. `docs/improvements.md`: a one-line
   glossary note at the top; new wording uses Area; **do not rewrite** the historical I1–I12 entries
   in any heavy way (a mention of «project» in an old report may stay). `docs/impl/` specs already
   shipped stay as history; this spec and future ones use Area. A one-line note may be added to
   `docs/impl/00-regole-comuni.md` (Language): the user-facing name is Area; identifiers stay
   `project`. «Try it by hand» fixture paths (`/tmp/cortex-prova/progetti/…`) stay exactly as they
   run.
4. **Check: no visible «Project» in UI screens.** Extend the T13a screen walk (or add
   `scripts/smoke-t17.sh` plus a helper next to `italian.ts`) so a rendered tree fails if it contains
   a visible word matching `\bProjects?\b` (and the same for `aria-label` / `title` / `placeholder` /
   button names). Also a vitest over the glossary values and the well-known hardcoded sites.
   **Allowlist** only what must remain, each entry documented in `tauri/README.md` «Names kept for
   compatibility» (or a T17 subsection): on-disk / path fragments shown as paths
   (`progetti`, `project-settings.json`, `enabledProjects` in a technical error about `bot.json`),
   `data-testid` values, tool *names* if a developer pane ever shows them. An empty allowlist is
   best. The check must be proven to bite (plant a «Project» and see it fail, as smoke-t13a/b do).

## What stays unchanged (no data migration)

- Rust and TS **type and variable** names (`Project`, `project_id`, `projectId`, `useSelectedProject`,
  `list_projects`, `LocationKind::Project`, `selection.kind === 'project'`, store fields, …), where
  renaming would touch IPC, commands or persistence.
- **Tauri command names**, IPC method names, event names.
- **On-disk files, folders, JSON keys and serde renames**: `progetti/`, `projects.json` if any,
  `enabledProjects`, `projectID`, `project-settings.json`, `tauri-state.json` fields, Attention /
  bot / settings formats, Swift-shared values. Unknown keys stay ignored as today.
- **Tool names and parameter names** (`cortex_list_projects`, `cortex_project_status`, `projectID`).
- `data-testid` values used by smokes (`project-tile`, …).
- The Swift app (`Cortex/`) is read-only.
- Comments, Rust test names and vitest titles may still say «project» (internal name). No mass
  comment rewrite. New user-facing comments may say «area».

Existing smokes and tests that **assert on visible English** («Projects», «Add project», …) must be
updated to the new words. Smokes that assert on ids, paths, JSON keys or `data-testid` stay as they
are. All smokes T0–T16a stay green.

## Out of scope

Renaming identifiers or persisted keys, a compatibility alias layer for tools, rewriting old specs,
the T16b knowledge view (still on hold), limiting bot reads (R-1).

## Acceptance criteria

1. No visible «Project» / «Projects» / «project» as the *concept name* in the UI: rail, menus,
   tooltips, empty states, settings, dialogs, Attentions, onboarding, bot settings «Enabled areas»
   (vitest on the glossary + the screen-walk check / smoke-t17 or extended smoke-t13a). Allowlisted
   leftovers, if any, are documented.
2. Grammar is correct: «an area», «the area's», «Enabled areas», «Add area», «No areas yet»,
   «Pick an area» (vitest / snapshot or explicit string tests).
3. Bot system prompt and `cortex_*` descriptions / bot-readable errors say «area»; tool names and
   `projectID` are unchanged (Rust tests on the prompt and `tools/list`).
4. A fixture data dir from before this round (keys `enabledProjects`, `projectID`, existing
   `tauri-state.json`) loads without migration (Rust round-trip or smoke on a copied fixture in
   `/tmp`). Francesco's real data is never read or written by tests.
5. README has the glossary note «Area (formerly Project)»; `check-english.sh` stays green; docs are
   not mass-rewritten.
6. `scripts/smoke-t17.sh` (or the extended t13a) prints a line such as
   `{"smoke":"ok","projectStrings":0,"screens":<n>}` (plus a bite test) and exits 0 under 60 s,
   `/tmp` data and fake HOME only.
7. All smokes T0–T16a, standard verification, and the Italian detector stay green.

## Processes

Never touch running Cortex instances (Francesco's Release, the Dev Bot) or Francesco's processes;
never the real data folder; no real `claude`.
