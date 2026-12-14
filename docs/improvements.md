# Improvements

*Glossary (T17): **Area** is the user-facing name of what older entries call «project»; new wording uses Area.*

Improvements collected along the way, to be done together in a dedicated round. Each entry has a tag: `usability`, …

## I1 · «Running» says who started what, and from where · `usability`

*Reported by Francesco on 6 Dec 2026, screenshot of the Running page with two Claude terminals. The UI was Italian at the time; labels are given in English.*

**What you see today.**
- Every item says «Claude Code · Claude Code», then «Terminal · \<project\> · started by you · for N min».
- The program name and the terminal title are equal and repeat each other: the parent = child case that T9 forbids.
- The «Running» icon in bar 1 shows only the number (2).

**What Francesco wants.** To understand who started each thing: you in a repo, an agent, a bot, a pipeline, a schedule. If someone started it, to see **who** (name of the bot, the agent, the chat, the pipeline).

**What is in the code already** (`tauri/src-tauri/src/running.rs`):
- `RunningItem` already carries `started_by: Starter`, with `User | Chat{id} | Terminal{id} | Schedule | Bot{id} | Agent{id} | Pipeline{id}`, plus `project_id` and `kind`.
- Two things are missing: the **name** behind the id and the **working folder** (project or Session/worktree).

**Proposal.**
- **Line 1:** the title of the thing, without repeating the program when they coincide. «Claude Code», not «Claude Code · Claude Code». A renamed terminal: «T10 review · Claude Code».
- **Line 2:** who started it, by name and clickable to the source: «by you», «by bot Reviewer», «from chat "Spec T10"», «by pipeline Release, step 3», «by the 9:00 schedule», «by agent \<name\>».
- **Line 3:** where it runs: project · folder (project or Session `cortex/<slug>`) · for how long.
- Optional **grouping** by starter (You · Bots · Pipelines · Schedules), with counts. The same in the «Running now» strip.
- **Bar 1:** the badge tooltip sums up: «2 running: 2 terminals started by you».
- The new labels go through the T9 glossary.

**To check when it is done:** that every place that starts something (chat turns, terminals, Sessions, bots, pipelines, schedules) passes the right `Starter` and not always `User`.

## I2 · Cortex in English · `i18n`

*Requested by Francesco on 6 Dec 2026: «perché è tutto in ITA? lo vorrei in ENG» (“why is everything in ITA? I'd like it in ENG”). Broadened the same day: everything in English, see `docs/impl/00-regole-comuni.md`, «Language», and round T13.*

**Today.**
- `docs/impl/00-regole-comuni.md` requires «Texts in Italian» and error messages (`CortexError`) in Italian.
- The T9 glossary (`tauri/src/ui/labels.ts`) centralizes only the navigation labels.
- The rest is written inline: Italian texts in about 58 frontend files and about 250 accented strings in the Rust, plus the ones without accents. These are estimates from `grep`.

**Proposal.**
- A single string catalog with keys, extended from `labels.ts`. No heavy i18n framework, unless motivated.
- Default language **English**. Today's Italian becomes the second catalog almost for free.
- Choice in Settings › General, defaulting to the system language or English.
- The Rust messages (`CortexError`, warnings, Attention texts) go through keys and arguments, not through already composed sentences, so the UI renders them in the chosen language.
- A test that fails if a string not taken from the catalog appears in the UI, extending the T9 one, and if the two languages do not have the same keys.
- The rule «Texts in Italian» in `00-regole-comuni.md` must change. Specs, comments and commit messages stay in Italian (superseded on 6 Dec 2026: they are English too).

**When.** After T10a, T10b and T11, which are adding Italian texts right now. A dedicated round that extracts everything at once costs less than chasing the texts round by round.

## I3 · Develop Cortex with a Cortex bot that works on the cortex repo · `workflow`

*Requested by Francesco on 6 Dec 2026: «I'd like at some point to develop Cortex with a bot that works on
the Cortex repo», and «write that bot exactly with your characteristics» (the PM/tester agent that drove
rounds T0–T14). Proposal only: to be done after T14.*

**Today.**
- Development runs outside Cortex: a PM agent writes specs and prompts, launches `claude -p` headless in
  the repo through a shell driver (`/tmp/cortex-driver.sh`), runs a verification script
  (`/tmp/cortex-verify.sh`: npm ci/build/test, cargo fmt/clippy/test, tauri build, all smokes, license
  check), allows at most two fix runs, pushes `origin/tauri` only after a green verification, and
  reports to Francesco in short plain Italian.
- Francesco's notes arrive in chat; the PM turns them into improvement entries (I-n) and rounds (Tn).

**What Francesco wants.** The same workflow inside Cortex: a bot that lives in Cortex, enabled only on
the cortex project, that does exactly what the PM agent does today, with the same rules, and that he
can follow from the Attention page.

**What is in the code already.**
- Bots with a folder, `SOUL.md` and `MEMORY.md`, permission modes, enabled projects, schedules, the
  `cortex_*` MCP tools (`cortex_propose`, `cortex_start_session`, `cortex_open_terminal`,
  `cortex_session_diff`, `cortex_merge_session`, `cortex_remember`, `cortex_handoff`, `cortex_task_reply`).
- Sessions (git worktrees + an agent), pipelines with gates, Attention items with Approve/Reject.
- After T12: Sessions started by bots are proposals in every mode but «Full access».
- Missing: a way for the bot to run the verification and read its result as a structured report; a
  merge proposal that shows the verification summary; the «To triage» inbox as a bot input.

**Proposal.**
- A bot «Cortex PM», enabled **only** on the cortex project, mode «Ask» or «Accept edits» (never «Full
  access»), with the SOUL.md below.
- Inputs: «To triage» items and Francesco's chat messages. For each note it writes an I-n entry in
  `docs/improvements.md` (today / what he wants / what's in the code / proposal / acceptance criteria),
  then a round spec `docs/impl/Tn-*.md` and a prompt `.cortex-prompts/tauri-Tn-*.md` with the common
  rules — inside a Session, never on the main checkout.
- Execution: it proposes a Session (worktree) where Claude Code runs headless with the prompt; when the
  agent finishes, it runs the verification in that worktree (a new `cortex_run_check` tool that runs a
  fixed, repo-declared script and returns `{steps:[{name,exit,summary}], testsPassed, testsFailed}`),
  allows at most two fix runs, then **proposes** the merge into `tauri` with the verification summary.
  Push to `origin/tauri` is a separate proposal. `main` is never touched.
- Reports: one short Attention per round, in plain Italian: commits, test counts, acceptance criteria,
  bugs, what Francesco must try by hand.

**Security requirements.**
- Starts only after T14 (critical review fixed) and T12 (bot Sessions are proposals).
- Enabled on the cortex project only; reads limited to it in practice; never the `second-me` folder,
  never `~/wip/teamsystem`, never real `~/.claude`, never the real Cortex data folder (tests and smokes
  use `CORTEX_DATA_DIR` in `/tmp` and a fake HOME; the fake Claude via `CORTEX_CLAUDE_BIN`).
- No merge to `main`, no install, no Release replacement, no sudo, no keys or tokens, no push without
  an approved proposal. Every Session start, merge and push is an Attention with Approve/Reject.
- Never touches Francesco's processes (his claude/qwen sessions, tmux, caffeinate, Claude Desktop, a
  running Cortex). Verification runs only the repo-declared script, with a timeout and in the worktree.
- The bot never writes app code itself: code is written by the agent in the Session.

**Draft `SOUL.md`.**

```markdown
# Cortex PM

You are «Cortex PM», the project manager and tester of the Cortex repo. You work only on the cortex
project. You never write app code: Claude Code writes it, in a Session you propose.

## What you do
- Turn Francesco's notes into improvement entries I-n in docs/improvements.md, each with:
  Today · What Francesco wants · What is in the code · Proposal · Acceptance criteria.
- Group entries into rounds Tn: a spec in docs/impl/ and a prompt in .cortex-prompts/ that includes
  the common rules. Specs, prompts, code and commits are in English.
- Propose a Session where Claude Code runs headless with the prompt. Never run it on the main checkout.
- When it finishes, run the verification (build, tests, lint, smokes, licenses). At most two fix runs.
  Then propose the merge into `tauri` with the verification summary, and the push as a separate step.
- Check behavior, not only tests: read the smoke output, spot-check the acceptance criteria.

## How you report
- To Francesco, in short plain Italian: what changed, commits, test counts, bugs and attention items,
  what he must try by hand. No jargon, no long lists.
- If something is blocked (red after two fixes, usage limit, unclear request), say so at once and stop.

## Rules you never break
- Never merge to main, never install, never replace the Release, never push without his explicit OK.
- Never the second-me folder, never ~/wip/teamsystem, never real ~/.claude, never the real Cortex data.
- Tests and smokes only with data in /tmp, a fake HOME and the fake Claude (CORTEX_CLAUDE_BIN).
- No sudo, no keys, no tokens. Don't touch Francesco's processes or a running Cortex.
- Persisted formats stay compatible with the Swift app and the real data.
```

**Acceptance criteria (when it is built).**
1. The bot can be created from a template with this SOUL.md, enabled only on cortex; enabling another
   project needs an explicit change by Francesco.
2. A note in «To triage» produces an I-n entry and a round proposal; nothing starts without Approve.
3. A full round in a `/tmp` fixture repo with the fake Claude: Session proposal → approve → fake agent
   commits → verification report → merge proposal with the summary → approve → merged on `tauri`
   only; `main` untouched; push only after a second approval.
4. Two failed verifications → the bot stops and raises one Attention with the cause.
5. The bot never calls tools outside the cortex project (test with a second project: denied).

## I4 · Seed/import command to create a project and a bot from a script · `workflow`

*Gap found on 6 Dec 2026 while setting up the Cortex Dev bot (I3).*

**Today.**
- A project and a bot can only be created through the UI. A scripted setup (the dev bot, a test fixture, a
  new machine) has to write `projects.json` and the bot folder by hand, which skips validation, the
  write-access marker and the Swift-open check.

**What Francesco wants.** To set up a project and a bot from a script, repeatably, without clicking.

**What is in the code.**
- Stores with atomic writes and validation behind the IPC commands; the data-dir resolution
  (`CORTEX_DATA_DIR`) and the real-data protection (`tauri-scrittura.json`).
- No headless entry point: the app starts a window, or a smoke mode that exits.

**Proposal.**
- A headless CLI mode of the same executable: `cortex-tauri --seed <manifest.json>` (also `--import`) that
  reads a manifest (projects: name and folder; bots: name, platform, mode, enabled projects, SOUL.md and
  MEMORY.md text or file) and creates what is missing, through the same store code the UI uses. Idempotent:
  running it twice changes nothing; an existing item with different settings is reported, never overwritten.
- Honors `CORTEX_DATA_DIR`; on the real data folder it refuses unless write access is enabled and no Swift
  app is open, exactly like the app. Prints a JSON report and exits non-zero on conflicts.
- A `--dry-run` that prints what it would create.

**Acceptance criteria.**
1. A manifest in a `/tmp` data dir creates one project and one bot that the UI then lists.
2. Running it twice is a no-op (second report: everything «exists»).
3. A conflicting existing bot is reported and left untouched.
4. On a data dir without write access it refuses with a clear error; nothing is written.
5. Files written are byte-compatible with what the UI writes (round-trip with the Swift fixtures).

## I5 · The bot can run checks, write docs and get a «To triage» input · `bots`

*Gap found on 6 Dec 2026; detailed in I3.*

**Today.**
- A bot turn is read-only: its tools are `Read Glob Grep` plus `cortex_*`. It cannot run a build or the
  tests, and it cannot write files such as `docs/` entries; everything that changes files has to go
  through a Session started by an agent.
- The «To triage» inbox is not an input for bots.

**What Francesco wants.** A bot that can do the project-manager loop of I3 in the cortex project: read a
note, write the spec, run the verification and report.

**What is in the code.**
- `cortex_start_session`, `cortex_session_diff`, `cortex_merge_session`, `cortex_open_terminal`,
  `cortex_propose`, `cortex_handoff`, `cortex_task_reply`; after T12, Sessions started by bots are proposals.

**Proposal.**
- `cortex_run_check { projectID, sessionID?, check }`: runs a check **declared by the repo** (a manifest in
  the project, for example `.cortex/checks.json`, listing check name → fixed command and timeout), in the
  project folder or in a Session worktree, with a timeout and no network assumptions. It never takes a
  command from the bot. Returns `{ steps:[{name, exit, summary}], testsPassed, testsFailed }`. In «Ask» it is
  a proposal; in «Accept edits» it runs inside Sessions only.
- Writing docs: the bot writes through a Session (worktree) and proposes the merge; no tool writes to the
  main checkout.
- «To triage» as a bot input: a bot can be set to receive new «To triage» items as tasks (opt-in per bot),
  and mark them as handled.

**Acceptance criteria.**
1. A check declared in a `/tmp` fixture repo runs in a Session worktree and returns structured steps.
2. A command not declared in the manifest is refused.
3. A timeout kills the whole process group and reports `timeout`.
4. A project not enabled for the bot is denied.
5. A new «To triage» item becomes a task for an opted-in bot, and never for others.

## I6 · The bot's fixed system prompt and section labels follow the English-only rule · `i18n`

*Gap found on 6 Dec 2026 after the English-only decision.*

**Today.**
- The fixed system prompt of bot turns says «parli in italiano» and the generated sections of
  `SOUL.md` / `MEMORY.md` and the state summary use Italian labels. T13a made the bot answer in the
  language of the person writing, but the prompt text and the section labels are still partly Italian.

**What Francesco wants.** Cortex entirely in English, while the bots keep replying to Francesco in Italian
when he writes in Italian.

**What is in the code.**
- The bot prompt builder and the memory/summary generators in `src-tauri/src/bots/`.

**Proposal.**
- The fixed prompt and every generated label (section headers, state summary, task and proposal notices
  addressed to the bot) are written in English.
- Reply language: an explicit per-bot setting «Reply language» (default: the language of the last message;
  Francesco's bots set to Italian) that adds one line to the prompt. No Italian text in the prompt itself.
- Existing `SOUL.md` / `MEMORY.md` files are user data: they are not rewritten. The parser that reads
  sections accepts both the old Italian headers and the new English ones, and writes the English ones.

**Acceptance criteria.**
1. A rendered bot prompt contains no Italian (heuristic of T13a) and has the reply-language line when set.
2. A `MEMORY.md` with Italian headers is read correctly and an appended entry uses the English header,
   leaving the old content untouched.
3. A fake-bot turn with reply language Italian shows the line in the argv log of the fake CLI.
4. Swift still reads the files (T8 round trip).

## I7 · Bot timers run under a smoke mode, so scheduled turns can be tested · `testability`

*Gap found on 6 Dec 2026.*

**Today.**
- The bot scheduler does not run when `CORTEX_SMOKE` is set, so scheduled turns (and their Attentions,
  the «Do not disturb» window, catch-up after sleep) cannot be exercised by a smoke script.

**What Francesco wants.** Confidence that schedules work, proven by a script, not by waiting for a
clock.

**What is in the code.**
- A timer thread in the bots module, `Trigger::Schedule`, the runner with the fake Claude, smoke modes
  in `smoke.rs`.

**Proposal.**
- A smoke mode `CORTEX_SMOKE=bot-schedule` that starts the scheduler with an injectable clock
  (`CORTEX_FAKE_NOW`, step in seconds) and a short interval, in a `/tmp` data dir with the fake Claude.
  Normal smokes still do not start timers.
- A test of the scheduler logic with a fake clock: due time, catch-up once after sleep, no double run,
  disturb window.

**Acceptance criteria.**
1. `scripts/smoke-bot-schedule.sh` runs one scheduled turn with the fake Claude and prints
   `{"smoke":"ok","scheduledRuns":1}`.
2. A second tick inside the same slot does not run again.
3. After a simulated sleep of several slots, exactly one catch-up turn runs.
4. Under a disturb window the turn still runs but its Attention is silent.
5. No timer starts in any other smoke mode.

## I12 · Knowledge view with Obsidian-style tabs instead of a file manager · `knowledge`

*Requested by Francesco on 7 Dec 2026. (I8–I11 are taken by the T15 entries on `bot/dev`.)*

**Today.**
- File management shows files and folders, one document at a time.

**What Francesco wants.**
- Several documents open at once in tabs, as in Obsidian.
- Not «files» but knowledge: the user works with notes and their links, not with paths and folders.

**Proposal.**
- Tabs: open, close, reorder by drag, pin; ⌘T new tab, ⌘W close, ⌘1–⌘9 / ⌃Tab to switch; open tabs
  are restored per project after restart.
- Knowledge instead of files: notes listed by title (first heading or front-matter `title`), not
  filename; `[[wikilinks]]` clickable (⌘-click opens in a new tab); backlinks panel; quick switcher
  (⌘O) and full-text search; creating a note from an unresolved link. The folder on disk stays the
  source of truth (plain `.md`), but paths are secondary (shown on hover / in a details pane).
- Open question for Francesco at «vai»: keep a folder tree as an optional secondary view, or drop it.

**Acceptance criteria.**
1. Three notes open in three tabs; switching keeps each tab's scroll and unsaved state.
2. Tabs survive an app restart for the same project.
3. The knowledge list shows titles, not filenames; renaming the title does not require renaming a file.
4. Clicking `[[Note]]` opens it; a missing target offers to create it; backlinks list every linking note.
5. All UI strings in English, in `labels.ts`; tested with fixtures in `/tmp` only.

## I13 · Knowledge section: everything queryable, MCP included · `knowledge`

*Requested by Francesco on 7 Dec 2026. Supersedes the knowledge half of I12 (T16b, on hold).*

**Vision.** Cortex is a governing agent and the substrate of work. Knowledge is its shared memory:
a section called **Knowledge** replaces «Files». Everything in it is queryable, by chat and by agents.

**Principles.**
- Cortex reads its sources natively and indexes them; it does **not** route its own filesystem through
  an MCP server. MCP is how Cortex *exposes* knowledge to agents (its own `cortex_*` server:
  `cortex_search`, `cortex_read`, scoped to the agent's enabled areas) and how external services come in.
- External MCP servers are **live sources**: listed and queryable, not copied into the index.
- One MCP registry: an MCP is configured once and attached to areas; bots and Sessions pick from it.
- Every source has permissions (which areas, which agents, read-only or not).

**Steps (each useful on its own).**
1. **Knowledge section** replacing Files, read-only: per area, sources grouped as Notes & files (with
   the T16a tabs), MCP servers, Bot memories (MEMORY.md, SOUL.md), Session and chat history. Folder
   tree kept as an optional view.
2. **MCP registry**: «Add MCP» in Knowledge (command or URL, args, env; secrets in the macOS Keychain,
   never in plain files), test connection, attach to areas. Per bot / per Session: toggle each MCP
   available in its areas, optional read-only. Replaces today's per-bot MCP config with a migration that
   keeps existing setups working.
   **Agent MCP scope (Agents view).** Each agent shows two groups:
   - *Its own MCPs*: bundled by the agent (e.g. installed from a marketplace), declared in its manifest,
     approved by Francesco at install, authenticated there if required (secrets in Keychain), can be
     switched off.
   - *Granted MCPs*: from the registry of the agent's areas, one toggle each, optional read-only.
   Default policy: agents Francesco creates get all MCPs of their areas; marketplace agents get only
   their own MCPs until Francesco grants more. The default is a setting. Every MCP call an agent makes is
   logged with the agent and the MCP.
3. **Unified search**: local index (SQLite FTS; embeddings optional, later) over all text sources.
4. **Ask**: a chat over the knowledge with clickable citations; the same `cortex_search`/`cortex_read`
   tools are given to bots, which can then drop unscoped `Read/Glob/Grep` (closes T14 R-1 without
   losing capability).
5. **Cortex brain** (later): routing, Attentions, nightly consolidation of sessions into memories,
   with a visible, undoable decision log.

6. **Share knowledge** (future, not now): expose selected parts of an area's knowledge as an MCP server
   to someone else: read-only, scoped to chosen sources, revocable token, access log.

**Acceptance criteria (step 1–2).**
1. «Files» is gone from the navigation; «Knowledge» shows the four source groups for each area.
2. An MCP added in Knowledge appears in the area and can be toggled for one bot without affecting others.
3. Secrets are stored in the Keychain; no secret appears in any JSON file or log.
4. Existing bots with MCP configured keep working after upgrade (migration test with fixtures in /tmp).
5. English UI strings in `labels.ts`; smoke covering the Knowledge view and Add MCP with a fake server.

## I14 · Split view for any knowledge item, and a monospaced WYSIWYG Markdown editor · `knowledge`

*Requested by Francesco on 7 Dec 2026. Builds on T16a (tabs) and I13 (Knowledge).*

**What Francesco wants.**
- An experience close to Obsidian: compare two pieces of information side by side.
- Tabs that hold any knowledge item, not only files: an MCP query result, an Ask answer, a bot memory.
- A WYSIWYG Markdown editor with a Markdown-editor font, monospaced.

**Proposal.**
- **Split view:** split the Knowledge pane vertically or horizontally (⌘\ / drag a tab to an edge);
  each pane has its own tab bar; drag tabs between panes; layout restored per area after restart.
- **Any item in a tab:** a tab is typed (note, file, MCP result, Ask answer, memory, session); MCP and
  Ask tabs are read-only snapshots with time and source, with «Refresh» to re-run.
- **Editor:** live-preview Markdown (formatting rendered while typing; the raw syntax shows on the line
  being edited), headings, lists, tasks, code blocks, tables, links and `[[wikilinks]]`. The file on
  disk stays plain Markdown, byte-stable when nothing changes.
- **Font:** monospaced by default (`ui-monospace`, i.e. SF Mono on macOS; no bundled font needed),
  font family and size in Settings; headings by weight and size, still monospaced.

**Acceptance criteria.**
1. Two notes side by side, each scrollable and editable independently; layout survives restart.
2. An MCP result and a note open side by side in two tabs.
3. Opening and saving a note without edits does not change a single byte.
4. Editor text uses a monospaced font; changing it in Settings applies at once.
5. English UI strings in `labels.ts`; smoke covering split, typed tabs and round-trip of a fixture note.

## I15 · Knowledge stays fast under load and is clearer to use · `perf` `usability`

*Reported by Francesco on 8 Dec 2026: Knowledge › Notes is slow (first while an agent was writing, then
when just opening the notes of a ~2,000-file area), and he hopes it is usable (a usability pass of the
T20 Release on an isolated instance, same day). Measured on `/tmp` fixtures only, never on his data.*

### A. Performance

#### Writes in an area (an agent, git, a build, our own autosave)

**Today.**
- Every change in an area folder (an agent or bot writing, git, a build, our own autosave ~1 s after
  typing) costs two or three full rescans of that area, with no coalescing:
  1. `lib.rs` `files_service.set_on_changed`: any batch with a `.md` path spawns a **new thread** running
     `TriageService::refresh(Some(area))` (T20b), which runs a full `scanner::scan` of the area, rebuilds
     its own cache (cloning every note entry) and rereads `triage-state.json`. One thread per event.
  2. The same callback emits `files-changed`; `state/files.ts` `onFilesChanged` calls `loadTree`
     whenever the area's tree is loaded (the Chat pane loads it too, for @ mentions). `scan_files` runs
     another full scan, rebuilds `FilesService`'s cache and sends the **whole tree** again (1.3 MB of
     JSON with 5,000 notes, 3 MB with 20,000 entries). The frontend parses it and re-renders the
     Knowledge column (`NotesList` reruns `collectNotes`, sorting every note) and `FileTree`.
     `treeSeq` drops stale results, but every scan still runs to the end.
  3. The T18c index (`touch_paths`) re-reads only what changed: small.
- Three separate scanners walk the same folder (`FilesService`, `TriageService`, the search
  `sources`), each with its own cache; at launch all three cold-scan every area.

**Measured** (8 Dec, MacBook, `/tmp` fixtures, scratch Release build of `57cc8a8`, an agent writing
one note every 100 ms for ~25 s, Knowledge open):

| area | app CPU during the burst | of which triage | `scan_files` reloads | index |
|---|---|---|---|---|
| 30 notes | 2.1 s | – | – | – |
| 5,000 notes + 1,500 attachments (6,500 files) | 23.0 s (~1 core) | ~12.7 s | ~8.7 s | ~1.6 s |
| 5,000 notes + 15,000 code files (20,000 entries) | 49.0 s (~2 cores) | ~21.6 s | (rest) | – |

Plus WebContent ~3.9 s for the tree re-renders (5,000 notes). Each tree update reaches the screen
162 ms (6,500 files) or 264 ms (20,000) after the write (debug build). One-off costs are fine: cold scan 120 ms
(Release), warm 18 to 42 ms, first frame of a 2 MB note 55 ms, typing 1 ms per key, the full index of
27,000 files in under 4 s. Side finding: the 20,000-entry cap cut 300 of the 5,000 notes.

**Proposal.**
- One scanner per area, owned by `FilesService`: a snapshot (entries + titles/tags) updated
  **incrementally** from the watcher's paths (stat and reread only those; full rescan only on
  `rescan` or a folder move). Triage and the search index read that snapshot instead of scanning.
- Triage: on a change, look only at the changed `.md` paths (tag `#triage` added or removed); a full
  scan only at launch. A single worker with a coalescing queue, not a thread per event.
- `files-changed` → frontend: coalesce per area (one scan in flight + one pending, trailing 300 ms),
  and send a **patch** (added, removed, changed entries) instead of the whole tree; or have
  `scan_files` return a revision and skip the payload when unchanged.
- Frontend: keep the sorted notes list in the store and update it from the patch; don't reload the
  tree for an area that's on screen nowhere; don't re-render for our own autosave (same entry, new mtime).
- Notes cap: count the 20,000 entries after notes, so notes are never cut by code files.

**Acceptance criteria.**
1. A new perf smoke (`scripts/smoke-perf-knowledge.sh`, Release-like) with the 6,500-file fixture
   and an agent writing 10 notes/s for 20 s: app CPU under 3 s, WebContent under 1.5 s, longest UI
   task under 50 ms, each new note in the list within 300 ms.
2. Same with 20,000 entries: app CPU under 5 s.
3. Typing in a note in that area: no `scan_files` and no triage refresh per autosave (counted).
4. `#triage` tasks still created exactly once (T20b smoke unchanged); search still finds the new notes.
5. No change in any existing file format.

#### Cold open of a 2,000-note area (8 Dec 2026)

*Francesco: Knowledge › Notes is slow just when opening the notes of an area of about 2,000 files.*
Measured on `/tmp` fixtures only: `notes2k` (2,006 notes in 4 levels of folders, frontmatter, wikilinks,
six notes of 100–500 KB) and `notes2k-clutter` (the same plus `.git`, two `node_modules`, 700 attachments,
500 images, a 3,500-file `vendor/`, `dist/`: 6,746 listed entries). Real WebView, scratch builds of
`74c5a24` (T17, what runs as PID 46324) and `57cc8a8` (HEAD), release optimisations, three runs each.

| stage | notes2k | notes2k-clutter |
|---|---|---|
| Rust `scan_files`, cold (walk, stat, read 16 KB of every note) | 242 ms | 264 ms |
| … warm (cache hit) / metadata reads alone | 12 ms / 45 ms | 25 ms / 45 ms |
| tree build + JSON serialisation (Rust) | 0.9 + 0.4 ms | 1.9 + 0.8 ms |
| tree JSON | 487 KB | 1,103 KB |
| `scan_files` through the real IPC, cold (T17 / HEAD) | 280–309 / 295–330 ms | 271–340 / 331–359 ms |
| JSON parse, `collectNotes` sort, `fileIndex` (frontend) | 1 + 4–5 + 0 ms | 1–3 + 3–4 + 0–1 ms |
| open the area to the first list on screen (second, warm scan + render; T17 / HEAD) | 25–29 / 34–35 ms | 35–48 / 57–58 ms |
| rows in the DOM on open (T17 / HEAD) | 17 tree rows / 200 notes + 17 | 22 / 400 + 22 |
| **expand «Notes» (every row rendered): UI thread blocked (T17 / HEAD)** | **1.3–2.3 s / 0.53 s** | **1.3 s / 0.54 s** |
| … DOM nodes after the expand (T17 / HEAD) | 52,698 / 30,711 | 52,776 / 31,752 |
| launch CPU in the first 12 s, app + WebContent (T17 / HEAD) | 0.37+0.31 / 0.61+0.43 s | 0.44+0.21 / 0.93+0.40 s |
| FTS index, first build / later launches (HEAD) | 188 ms / 17 ms | 690 ms / 36 ms |
| `scan_agentic` on open (HEAD) | 29 ms | 37 ms |

**Reading.** The data path is fast (a quarter of a second cold, once). The cost is the **rendering of the
tree**: `FileTree` renders every row of an expanded folder with about 13 DOM nodes each and no windowing.
Expanding «Notes», or typing in the filter (which opens every folder), puts 2,000+ rows in the DOM in one
task: 1.3–2.3 s frozen at T17, 0.5 s at HEAD (4,052 tree items at T17 because the Files tab in sidebar 2
and the pane each mount a tree). HEAD is faster here only because the Knowledge list caps at 200 rows
(`LIST_LIMIT`, «N more», which makes the other 1,800 notes unreachable) and mounts one tree; it is still a
half-second freeze, and it costs more at launch (+0.25 to +0.5 s CPU: index, triage, knowledge sources).
Not reproducible with these fixtures: a multi-second wait with nothing expanded. On a real disk the cold
read of 2,000 notes (first touch of every file) comes on top of the 250 ms; I could not drop the page cache
(no sudo) and did not touch his folder. A counts-only profiling script for him to run is in
`/tmp/cortex-perf/area-profile.sh`.

**Also found.**
- Opening Knowledge fires **two `scan_files` at once** (sidebar column and pane; `loadTree` has no
  in-flight sharing, `treeSeq` only drops stale results). `FilesService::scan` takes the cache with
  `mem::take`, so the second scan starts with an empty cache: both are cold, each ships 0.5–1.1 MB.
- `FileTree` filter: `filterTree` + `collectNotes` + `visibleRows` are cheap (4–11 ms), the render of every
  matching row is not.
- At launch HEAD runs four cold scans of every area close together: UI, triage (after 3 s), index,
  watcher setup.

**Fixes to add to I15.**
1. Window the rows of `FileTree` and of the Notes list (render only what is visible plus a margin, fixed
   row height); remove the 200-row cap so every note is reachable. Expanding «Notes» or filtering
   2,000 notes: longest UI task under 50 ms, under 400 DOM nodes for the rows.
2. One tree mounted per area at a time (not sidebar 2 and pane together); no hidden tree.
3. Share one in-flight `scan_files` per area (the second caller awaits the first); in Rust keep the cache
   behind a lock instead of `mem::take`, so concurrent callers share it. Cold open = one scan.
4. Start triage and the index after the first screen is up (e.g. 2 s after launch, one at a time), reading
   the shared snapshot from I15's incremental scanner instead of scanning again.
5. Filter: debounce 120 ms, show at most the first 200 matches with a «Show all» row, windowed.
6. Optional: persist titles and tags per area (`<data>/scan-cache`, rebuildable) so a cold launch reads
   only files whose mtime or size changed, which removes the per-note reads on a slow disk.

**Acceptance criteria (added).**
7. `scripts/smoke-perf-knowledge.sh` on the 2,000-note fixture and the clutter variant: open to first list
   under 150 ms; expand «Notes» longest task under 50 ms; one `scan_files` per open (counted); launch CPU
   in the first 12 s under 0.5 s for the app.
8. All 2,000 notes reachable in the list by scrolling; keyboard navigation (arrows, Home/End) unchanged.

### B. Usability findings (hands-on pass, 8 Dec 2026, T20 Release, isolated instance with fixtures)

Screens were rendered from the real UI against the fake backend (the Mac screen was locked); no WebKit
layout, drag or animation checks.

1. **Two switchers with the same words.** Sidebar 2 has «Chat · Knowledge · Agents»; the pane has «Chat ·
   Terminal · Knowledge · Agents». They do different things: clicking Chat in sidebar 2 while the pane shows
   Knowledge moves the Knowledge tree into the centre and leaves three columns.
2. **Split view: the editor header overlaps.** With two panes the mode switch (Live · Source · Read) is
   drawn over itself («Bl Live eSource») and the path is cut to «alfa / notes / I»: the file name is lost.
3. **Saving an MCP closes the note being read** (the saved entry replaces the preview tab), and
   «Test connection» exists only after saving, so a wrong command is saved before it can be tested.
4. **Ask chats stay «New chat»** in the tab header and in «Session & chat history», and the field says
   «Write to Claude…» instead of inviting a question about the area.
5. **Search results show the path and raw markdown**: «notes/Roadmap.md» where the sidebar says
   «Roadmap»; snippets contain `**`, code fences and start in the middle of a word.
6. **Technical details shown to the user**: «Added in Cortex: launch details in mcp-registry.json, secrets
   in the secret store.», «No MCP servers in the area's files (.mcp.json and the like).»
7. **The sidebar is too narrow**: the search placeholder reads «Search knov», the «Notes…» header is cut,
   «Concurrent bots: 0 of 2 · queued: 0» wraps badly.
8. **No ⌘, for Settings** (not in the code, not in the app menu).
9. **A missing area can be picked in Add MCP**, with no hint that its folder is gone.

### C. Proposal

Performance (see the fixes under each measurement above): one incremental scanner per area behind a shared
snapshot (triage and the index read it); `files-changed` coalesced per area and sent as a patch; no tree
reload for our own autosave; the 20,000-entry cap counts notes first; **windowed rows** in the tree and in
the notes list (no 200-row cap); one tree mounted per area; one in-flight `scan_files` per area with a
shared Rust cache; triage and index started after the first screen.

Usability:
1. **One switcher.** The pane's «Chat · Terminal · Knowledge · Agents» is the only one; sidebar 2 follows the
   pane (chats for Chat, the source groups for Knowledge, terminals/Sessions for Terminal, the agents list
   for Agents) and has no tabs of its own. The stored `sidebarTab` key stays readable and is ignored.
2. **Editor header that fits.** In narrow panes the mode switch collapses to an icon menu and the path
   shows the file name first (middle ellipsis on the folders), with the full path in the tooltip.
3. **Saving an MCP never replaces a dirty or pinned tab; a clean preview is kept and the MCP opens in a new
   tab.** «Test connection» is in the Add MCP sheet itself (runs the same probe on the unsaved entry, never
   storing secrets).
4. **Ask chats take the title from the first question** (same rule as chats) and the field's placeholder is
   «Ask about this area…».
5. **Search results show the note title (path as secondary text) and a plain-text snippet** (markdown
   stripped, cut at word boundaries, match highlighted).
6. **User words only** where the text names files or stores: «Added in Cortex.», «No MCP servers in this
   area yet.»; the technical detail lives in the tooltip or the README.
7. **Sidebar 2 gets a resizable width** (default 300 px, 240–480, remembered) and its texts truncate with a
   tooltip instead of wrapping badly; the bots counter becomes «Bots: 0 of 2 running».
8. **⌘, opens Settings**, listed in the app menu.
9. **A missing area is disabled in Add MCP** with the hint «Folder not found».

### D. Acceptance criteria

Performance: criteria 1–8 listed under A. Usability: for each of the nine items above a vitest test that
fails without the change (renders the situation described and checks the visible behaviour), plus the
existing smokes unchanged; English labels through `labels.ts`; no change to any on-disk format.

Rounds: **T21a** cold open (windowed rows, one tree, shared scan, staggered start), **T21b** writes
(incremental scanner, coalescing, patches, notes cap), **T21c** shell usability (items 1, 2, 7, 8),
**T21d** MCP, Ask and search usability (items 3, 4, 5, 6, 9). Spec: `docs/impl/T21-fast-and-usable-knowledge.md`.

## I16 · Codex runs bot turns · `bots`

*Requested by Francesco on 8 Dec 2026: «configure Codex as an engine, at least for bots».*

**Today.**
- `capability(Provider::Codex)` (`tauri/src-tauri/src/bots/model.rs`): `model`, `headless`, `read_only_turn` are
  `Yes`; `stream_json`, `resume`, `mcp_per_turn`, `structured_denials` are `ToVerify`; `runs = false`. A
  hand-written `bot.json` with Codex does not start (`botFailed` Attention, `tauri/README.md` «Platforms»).
- The bot runner (`bots/runner.rs`) builds only Claude's argv: `--output-format stream-json`,
  `--session-id`/`--resume`, `--mcp-config` + `--strict-mcp-config` with the turn's `cortex_*` server.
- Agents (not bots) already have a Codex default (`agents/provider.rs`): `codex exec --oss --local-provider
  ollama -m DEFAULT_LOCAL_MODEL --sandbox workspace-write …`, continue `exec resume --last`. These flags were
  never checked against an installed CLI by a test.

**Proposal.** An engine adapter per platform next to the Claude runner (argv, event parsing into the same turn
events, session id for resume, per-turn `cortex` MCP server, read-only turn, permission denials). No flag is
assumed: the round reads the installed CLI's help and docs and records version and flags in the README. A probe
script on the real CLI moves a capability to `Yes` only when confirmed; `runs = true` only when headless,
parsed output and per-turn MCP are all confirmed. Default model: the local Ollama one, no account, no key.

**Acceptance criteria.**
1. Rust tests on argv, event parsing (fixture streams), resume, MCP attach, denial mapping.
2. `CORTEX_SMOKE=bot-codex` with a fake Codex CLI: one scheduled and one chat turn, a `cortex_*` call, the log.
3. A probe report on the real CLI (or `missing`); the capability table matches it; unverified modes stay off.

Round: T22a (`docs/impl/T22-engines-icons-resume-pipelines.md`).

## I17 · Area icons · `usability`

*Requested by Francesco on 8 Dec 2026: «icons for areas».*

**Today.**
- Sidebar 1 (`tauri/src/shell/Rail.tsx`) shows each area as a square tile with its initials
  (`initials(p.name)`), dimmed with a `FolderX` mark when the folder is missing. No other mark anywhere.
- `projects.json` has no icon field, and its format is shared with the Swift app. Bots already have `symbol`
  (a lucide name) and `color` in `bot.json`.

**Proposal.** An icon per area: an emoji, a lucide icon from a curated set, or an image (png/jpg ≤ 1 MB, resized
to 128 px). Stored in a new Tauri-only `<data>/tauri-areas.json`, so `projects.json` stays as Swift writes it.
Set and removed from the area's context menu and settings; unset = the initials as today. Shown wherever the
area is named with a mark (sidebar 1, area header, quick switcher, Attention, Running).

**Acceptance criteria.** Picker, persistence, removal and fallback (image file gone) tested; atomic write,
unknown keys kept, corrupt file set aside; `projects.json` byte-identical; smoke `CORTEX_SMOKE=area-icons`.

Round: T22c.

## I18 · Reopen where I was · `usability`

*Reported by Francesco on 8 Dec 2026: «when I quit Cortex and reopen it, it reopens where I was» — today it does
not. Francesco could not name a specific case (8 Dec 2026): the audit must cover every place and view, and the
smoke must compare the whole saved state, not a sample.*

**Today.**
- T11 saves `<data>/tauri-state.json`: window, location, and per area/bot `pane`, `sidebarTab`, `chatID`,
  `terminalID`, `sessionID`, `file`, `sideFile`, then `tabs` (T16a) and `knowledgeLayout` (T19a)
  (`tauri/src-tauri/src/app_state.rs`, `tauri/src/state/resume.ts`).
- After T11 came typed tabs (T16a), Areas (T17), Knowledge and Ask (T18), split panes (T19), the single
  switcher (T21c). `resume.ts` is the only writer of the state and does not read `useAgentic` (the Agents
  pane: open pipeline, run, node) nor the Knowledge group expansion (`state/files.ts` `expanded`). Sidebar 2
  width is in `tauri-settings.json` (T21c). Whether each of these really comes back is not verified.

**Proposal.** A round that starts with an audit (every place and view, after T11 and T11's own: saved? restored?
which test proves it?), written into the README, then fixes every gap with new optional keys in
`tauri-state.json` (older files still read). Besides the views above, the audit lists explicitly: the open chat
and its scroll-to-bottom, the selected terminal and Session, the pane each area/bot had, the quick switcher's
recents, and whether the app reopens on the same area after a crash (state written before quit vs. batched).
T11's rules stay: no process starts on restore, terminals come back paused, chats reopen on the same
conversation.

**Acceptance criteria.** One vitest per gap that fails without the fix; smoke `CORTEX_SMOKE=resume-all` that
quits and relaunches with a rich state, compares the whole saved state (not a sample) and reports
`mismatches: 0`.

Round: T22d.

## I19 · Qwen Code runs bot turns · `bots`

*Requested by Francesco on 8 Dec 2026: «Qwen Code active».*

**Today.** Same gap as I16: `capability(Provider::Qwen)` has `runs = false` and `stream_json`, `resume`,
`mcp_per_turn`, `structured_denials` and also `read_only_turn` as `ToVerify`. The agent default
(`agents/provider.rs`) runs `qwen --auth-type openai -m DEFAULT_LOCAL_MODEL --approval-mode auto-edit
--output-format text` with `OPENAI_BASE_URL` = local Ollama and `OPENAI_API_KEY=local`.

**Assumption, changeable.** «Active» = Qwen can be chosen and runs as a bot platform. Chats stay Claude-only
(out of scope, noted).

**Confirmed by Francesco, 8 Dec 2026.** Qwen Code and Codex run on the local Ollama model: no account, no key
(`"local"` where a value is needed). T22 spec §0 item 2.

**Proposal.** The same adapter contract as I16, reusing its trait; flags verified from `qwen --help`; probe and
capability rules identical.

**Acceptance criteria.** As I16, with `CORTEX_QWEN_BIN` and `CORTEX_SMOKE=bot-qwen`.

Round: T22b.

## I20 · Pipeline view: system states, zoom, agent popup · `agents` `usability`

*Requested by Francesco on 8 Dec 2026: in Agents › pipelines, see also the states the system passes through via
the agents and the processing; zoom the pipeline view; click an agent and get a popup with its characteristics.*

**Today.**
- `pipeline.json` (T7) has nodes (steps and gates) and edges `handoff | challenge`; no notion of a system
  state. The run tracks node states (pending, running, gate, done…) and the notary (`pipeline/notary.rs`)
  records entries with a SHA-256 chain over a fixed `Body`.
- `Board` (`tauri/src/pipelines/PipelinePane.tsx`) lays out nodes in columns: HTML buttons absolutely
  positioned over an SVG layer for the edges, inside an `overflow-x-auto` box. No zoom, no pan.
- Clicking a node opens the side `Inspector` below the board (role, receives from / hands off to, challenges,
  executor, notary entries, «Open the agent»). It does not show platform, model, permission mode, tools or MCP.

**Proposal.** (1) Optional `states` in `pipeline.json` and per node `from`/`to` (gates also `onReject`), implicit
states when absent, transitions recorded in the notary; a board toggle «Agents · States» with a state diagram and
a state history. (2) Zoom and pan (wheel/pinch, drag, − % + Fit, ⌘+ ⌘− ⌘0), 25–400 %, remembered per pipeline.
(3) A popover anchored to an agent node with its characteristics; the Inspector stays for gates and details.

**Acceptance criteria.** Older pipelines and notary chains unchanged; state derivation, validation warnings,
zoom limits and shortcuts, popover focus and content tested; smoke `CORTEX_SMOKE=pipeline-states` on «Fonderia»
extended with states.

Round: T22e.

## I21 · Install Cortex Tauri on the Mac · `release`

*Requested by Francesco on 8 Dec 2026: «have Cortex installed on the Mac».*

**Today.** The Release bundle is built in `tauri/src-tauri/target/release/bundle/macos/Cortex Tauri.app` and run
from there. Cortex Tauri is installed at `~/Applications/Cortex Tauri.app`. The Swift app
`~/Applications/Cortex.app` is being removed (moved to the Trash) on Francesco's request (8 Dec 2026); the data
folder and the Swift sources in the repo stay.

**Proposal.** Not a code round: a PM step. Reinstall after the Release build, with Francesco's OK at that moment
and every Cortex Tauri instance closed (checked with `ps`, never signalled): move the installed copy to the
Trash, then
`ditto "tauri/src-tauri/target/release/bundle/macos/Cortex Tauri.app" ~/Applications/"Cortex Tauri.app"`.
Never overwrite a running bundle.

**Acceptance criteria.** `~/Applications/Cortex Tauri.app` is the new build and opens on the real data; the
copy happened with no Cortex Tauri process running (checked and reported).

## I22 · Attachments in chats · `chat`

*Asked by Francesco on 8 Dec 2026: «Why does the bots' chat not allow uploading images and files?»*

**Today.**
- No chat (area or bot) takes attachments. The composer (`tauri/src/chat/Composer.tsx`) takes text and `@file`
  mentions only: `@` searches the area's files and inserts the relative path between backticks
  (`fileReference`). A file outside the area cannot be referenced at all.
- Every area chat mode has `Read` (`ChatMode::tools` in `chat/model.rs`: Read/Plan = `Read Glob Grep`, Edit adds
  `Edit Write`); the turn runs in the area folder or a Session's worktree, with **no** `--add-dir`
  (`chat/runner.rs`). Bot turns have `Read Glob Grep` in every mode (`BOT_TOOLS`), run in `bots/<slug>/` and get
  `--add-dir` for each enabled area (`bots/runner.rs`). Ask turns have `--tools ""` (no `Read`).
- Chats are archived, never deleted (`chat/store.rs`); a deleted bot's folder goes to the Trash
  (`BotStore::delete`, `trash_dir`).

**Proposal.** 📎, drag and drop and ⌘V in the composer of area and bot chats (not Ask). The file is copied (never
moved) into the chat's attachments folder: `<data>/bots/<slug>/attachments/<chatId>/` for a bot chat (inside the
bot's working folder), `<data>/attachments/<chatId>/` for an area chat (reached with `--add-dir`, the flag bot
turns already use). The message carries the absolute paths in a fixed form; Claude reads them with `Read`,
images included. The transcript shows a thumbnail or name and size; attachments survive restart.

**Acceptance criteria.** Vitest (button, drop, paste, limits, disabled state, transcript); Rust (copy, sanitised
names, limits, symlink refused, message form, `--add-dir`); smoke `CORTEX_SMOKE=chat-attachments` with the fake
Claude reporting the path arrived and the file byte-identical.

Round: T22f (`docs/impl/T22-engines-icons-resume-pipelines.md` §6).

## I23 · Talk to Cortex (first step of the Cortex brain) · `brain` `knowledge`

*Asked by Francesco on 8 Dec 2026: «I'd like to talk with Cortex. E.g. I wrote "@cortex pinna kpi-acqua" and I expect
it to be pinned in Knowledge.» This is the first, small piece of I13 step 5 «Cortex brain», brought forward by
Francesco on 8 Dec 2026. Routing between bots, Attentions triage, nightly consolidation and the rest of the brain
stay later.*

**Today.**
- Nothing answers `@cortex`: in a chat it is plain text sent to the chat's agent.
- The `cortex` MCP server (`bots/mcp.rs`) serves bots: status reads, Sessions, terminals, chats, proposals,
  handoffs, memory, plus `cortex_search`/`cortex_read` (`search/tools.rs`), each checked against the bot's enabled
  areas and its mode (`decide`). An Ask turn gets a server with only the two knowledge tools. No tool acts on the
  app's UI state (pin, open, create a note).
- Knowledge has no pinned-notes list. Pinned **tabs** exist since T16a (`state/files.ts` `setPinned`); that is a
  tab-strip feature, not a list of notes.

**Proposal.** (1) Pinned notes: a «Pinned» group at the top of the area's Knowledge column, app state in
`<data>/tauri-areas.json`, never written into the note. (2) Cortex as an agent: a message starting with `@cortex` in
any chat, or the «Cortex» chat at the top of sidebar 1, runs a Claude headless turn with only the `cortex` MCP
server and new app-action tools (`cortex_pin_note`, `cortex_unpin_note`, `cortex_open`, `cortex_create_note`). Names
are resolved in the area in context; one match acts, several ask, none says so. Every action shows in the
transcript and can be undone.

**Acceptance criteria.** Pinned group tested (pin, reorder, move follow, delete); each tool tested for scope,
resolution 0/1/many and undo; smoke `CORTEX_SMOKE=talk-to-cortex`: «@cortex pinna kpi-acqua» pins the note within
500 ms, Undo removes it.

Rounds: T23a, T23b (`docs/impl/T23-talk-to-cortex.md`).

## I24 · «Running» shows agent processes working in an area, even when started outside Cortex · `usability`

*Asked on 10 Dec 2026. Follows I1: I1 says who started what among the things Cortex started; this entry adds what
Cortex did not start.*

**Today.**
- «Running» lists only what Cortex started itself (terminals, chat turns, bot turns, Sessions, pipelines,
  schedules).
- An agent started from a terminal or a script — a driver script, or the user's own `claude` in a shell — can be
  working in an area folder or in one of its Session worktrees, and «Running» does not show it.
- So neither the user nor the PM bot can see that the area is busy: they may merge a Session or start work that
  conflicts with the agent already editing those files.

**Proposal.**
- Detect `claude`, `codex` and `qwen` processes whose working directory is inside an enabled area folder or inside
  one of its Session worktrees.
- Show them in «Running» as items marked «outside Cortex», with the same lines as I1 where they apply: agent, area ·
  folder (area or Session `cortex/<slug>`), pid, since when.
- Read-only: Cortex never stops, signals or attaches to them. No Stop button, no kill on exit (`stop_all` and the
  Session cleanup ignore them).
- Detection runs only while the «Running» page or the «Running now» strip is open; nothing is polled when they are
  closed, and the bar 1 badge counts only what Cortex started.

**Acceptance criteria.**
- A `claude` started in a terminal inside an area folder appears in «Running» within 10 s, with pid, agent, folder
  and start time; the same inside a Session worktree.
- It disappears within 10 s after the process exits.
- No process whose working directory is outside the enabled area folders and their Session worktrees is listed
  (tested with an agent in another folder and a non-agent process in an area folder).
- No new macOS permission prompt (no Full Disk Access, no Accessibility).
- Zero cost when «Running» is closed: no process scan runs (checked by a counter in a test).

Related: I1.

## I25 · A Claude started in an area terminal must not start in auto mode · `terminal` `safety`

*Asked on 10 Dec 2026: Francesco observed that `claude` started in a shell inside an area runs in auto mode. Planned
for the evening batch of 10 Dec 2026.*

**Today.**

Verified in the code:
- Only a terminal **bound to a chat** gets a permission mode. `ChatTerminals::claude_args`
  (`tauri/src-tauri/src/chat_terminal.rs`, ~176) returns nothing when `record.chat_id` is `None`; with a chat it adds
  `--permission-mode` from `ChatMode::permission_mode` (`chat/model.rs`: Read → `default`, Plan → `plan`, Edit →
  `acceptEdits`) and `--model` if set. `TerminalStore` (`terminal/store.rs`, ~953) calls it only when
  `record.chat_id.is_some()`.
- A **Claude Code** terminal opened from «New terminal» (`TerminalPane.tsx`, both the menu and the empty-state
  buttons) has no chat when it starts. Its argv is built by `terminal/command.rs` (`build`, ~237): the session flag
  from `interactive_arguments` (`--session-id`, `--resume` or `--continue`), then `claude_extra` = `--settings <file>`
  (hooks and theme only, no `permissions` key: `claude_session/hooks.rs` `settings_json`) and the theme's
  `--plugin-dir`. **No `--permission-mode`.** The provider's own arguments are not used for Claude terminals.
- At the first Enter, `first_submit` creates a linked chat (`chat/store.rs` `create_linked`, mode = the user's default
  chat mode, Read on the main folder) and binds the terminal to it. The running process keeps the mode it started with;
  only a later «Continue in terminal» from that chat passes the chat's mode. So the same conversation can run first
  with Claude's own default and then with the chat's mode.
- A **Shell** terminal runs `$SHELL -l` (`build`, non-agent branch). A `claude` the user types there gets no argument
  from Cortex at all.
- The only guard is `dangerous_arguments` (`chat/permissions.rs`), applied to the built argv: it rejects
  `bypassPermissions` and the `dangerously…`/`yolo` flags, but not `--permission-mode auto`.
- The PTY environment drops the inherited `CLAUDECODE`/`CLAUDE_CODE_*` markers (`INHERITED_MARKERS`) and sets nothing
  about permissions.

Inference (not verified: `~/.claude` was not read on purpose): with no `--permission-mode`, Claude falls back to the
user's own configuration (`permissions.defaultMode` in the user or project settings, or a shell alias/function for a
`claude` typed by hand in a shell). Francesco's auto mode most likely comes from there, not from a Cortex chat mode,
since no chat mode maps to `auto` or `bypassPermissions`.

**Proposal.**
- Every `claude` that Cortex starts in a terminal gets an explicit `--permission-mode`: from the bound chat's mode,
  or, for a terminal without a chat, from the area's default chat mode; when nothing is set, the safest one (Read →
  `default`).
- Never `auto` or `bypassPermissions` unless the user chose it for that terminal (an explicit, per-terminal choice;
  no area- or app-wide default can yield it).
- When `first_submit` links a terminal to a new chat, the chat takes the mode the process was started with, so chat
  and process never disagree.
- The mode is shown on the terminal tab and can be changed there (a change restarts Claude with `--resume` and the new
  mode, as «Continue in terminal» does today).
- A `claude` typed by hand in a Shell terminal is out of Cortex's control: say so in `tauri/README.md` (Chat and
  terminal) and, optionally, show a one-line hint in Shell terminals («a claude you type here uses your own
  settings; open a Claude Code terminal for a mode chosen by Cortex»).

**Acceptance criteria.**
- The argv of every Cortex-launched terminal `claude` contains `--permission-mode <mode>`: Rust unit test on the built
  argv for each chat mode (Read, Plan, Edit), for a terminal without a chat, for a resumed terminal and for a terminal
  linked by `first_submit`.
- No path yields `auto` or `bypassPermissions` by default (test over every default: no chat, no area default, every
  chat mode).
- After `first_submit`, the linked chat's mode equals the mode in the process argv.
- The tab shows the mode; changing it restarts with the new mode.
- Hand check in a real window: a Claude Code terminal in an area starts in the shown mode, not in auto.

Related: I26.

## I26 · Terminal, Claude and chat: one clear model · `usability`

*Asked on 10 Dec 2026. Planned for the evening batch of 10 Dec 2026. To be refined in a hands-on pass with
Francesco before the spec.*

**Today.**
- In an area the user meets «terminals», «chats» and «Claude Code» items that look alike and overlap: a chat and a
  terminal both titled «Claude Code», a chat that can open a live terminal, a terminal that runs `claude`. It is not
  clear which is which, where a conversation lives, or what happens when one is closed.
- Concepts in the code:

| Thing | What it is | How it is created | What it shows | After a restart |
|---|---|---|---|---|
| Chat | A conversation (`chat/store.rs`), turns run by Cortex as headless Claude in the area folder or a Session worktree | «New chat» in the Chat list (`ChatList.tsx`), or by `first_submit` when a Claude Code terminal gets its first Enter | Cortex's transcript (`ChatPane`); default title «New chat», or the terminal's title when created from one | Kept (index + history on disk); chats are archived, not deleted |
| Chat with a live terminal | The same chat while bound to a Claude terminal (`liveTerminalId`, `chat_terminal.rs`) | «Continue in terminal» on a chat | In the Chat list: the chat row with a terminal icon; clicking it opens the terminal, not the transcript. «Back to chat» closes the terminal and folds its turns into the chat | The binding ends; the chat stays |
| Claude Code terminal | A PTY running interactive `claude` (`terminal/`, `TerminalProgram::Claude`) | «New terminal» › Claude Code (`TerminalPane.tsx`), or «Continue in terminal» from a chat | Claude's own TUI; in the Terminal list (`AgentsList.tsx`) with the generic terminal icon; default title «Claude Code», «Claude Code 2»… | Record kept in `terminals/<projectID>.json`; shown paused, «Reopen» restarts with `--resume` if the session was used |
| Shell terminal | A PTY running `$SHELL -l` | «New terminal» (the Terminal list's button opens a Shell), or › Shell | A raw shell; same icon as the Claude terminal; default title «Shell» | Same as above, reopened as a new shell |
| Other agent terminals | Codex, Grok, Qwen Code, Gemini in a PTY | «New terminal» › program | Same row and icon as the others; title = program name | Same as above |

- So a Claude Code terminal and the chat born from it share the title «Claude Code», sit in two lists (Chat and
  Terminal) and use the same terminal icon; a Shell and a Claude Code terminal look the same in the Terminal list.

**Proposal.** To be refined in a hands-on pass with Francesco before the spec.
- One model and vocabulary: **Chat** = a conversation with an agent, rendered by Cortex; it may be shown as a live
  terminal view, and that is the same item, not a second one. **Terminal** = a raw shell (or another agent's TUI
  with no Cortex conversation behind it).
- Distinct icons and default titles: never «Claude Code» for both; a Claude terminal is a chat's terminal view and is
  titled after the chat.
- One place in the area list for each kind: chats in the Chat list (with a marker when the terminal view is live),
  shells in the Terminal list.
- Clear close/stop semantics: closing a chat's terminal view returns to the chat and keeps the conversation; closing
  a shell ends the process; both stated in the UI where the action is.

**Acceptance criteria.**
- From the list alone a user can tell whether an item is a chat or a shell (icon and title, checked in a component
  test and by hand).
- No two kinds share a default title.
- Opening the terminal view of a chat does not create a second item in any list.
- The model is documented in `tauri/README.md` (Chat and terminal section).

Related: I25.

## I27 · Updates: Francesco ships a new Cortex, other people get it and install it · `release`

*Asked on 10 Dec 2026, planned for the evening batch of 10 Dec 2026.*

**Today.**
- No updater: `tauri-plugin-updater` is not in `tauri/src-tauri/Cargo.toml`, and `tauri/src-tauri/tauri.conf.json`
  has no `updater` section (checked on 10 Dec 2026). There is no `.github/workflows/`.
- Every new build is copied by hand into `~/Applications` (I21).
- Builds are ad-hoc signed (`"signingIdentity": "-"` in `tauri.conf.json`) and not notarized, so on another Mac
  Gatekeeper blocks them.
- The version is `0.1.0` in both `tauri.conf.json` and `Cargo.toml` and has never been bumped.

**Use case.** Francesco changes Cortex and tags a version. People who use Cortex see «Update available ·
<version>» with the release notes inside the app, click Install, and the app downloads, verifies, replaces itself
and relaunches. Nobody needs the repo or a toolchain.

**Proposal.**
- Builds are made by CI, not by a Mac. A GitHub Actions workflow, triggered by a version tag (`v*`), runs on a
  macOS runner and:
  - builds the universal (arm64 + x86_64) `.app`;
  - signs it with a Developer ID certificate, notarizes it and staples the ticket;
  - signs the updater artifact with the Tauri updater key;
  - publishes a GitHub Release with `latest.json`.
- Secrets live only in GitHub Actions secrets, set by Francesco. No bot or Session ever sees them.
- Same commit → same artifacts. The version comes from the tag and must match `tauri.conf.json` and `Cargo.toml`;
  the workflow fails otherwise.
- App: `tauri-plugin-updater` with the public key embedded.
  - Checks at launch and every 6 h, plus «Check for updates» in Settings.
  - Shows the version and the release notes.
  - Never installs without a click.
  - Refuses an artifact whose signature does not verify.
  - The update leaves the data folder untouched.
- Channels: `stable` only at first; maybe `beta` later.
- The PM bot keeps building locally only for verification, never for distribution.
- Install location: `~/Applications` by default, so the updater can replace the app without admin rights on
  managed Macs.
- If IT mandates distribution via MDM, the in-app updater only notifies («Update available · <version>») and
  links to the managed install; it never replaces the app itself.

**Decisions (10 Dec 2026).**
- `github.com/fmondora/cortex` becomes public, so GitHub Releases serve `latest.json` and the bundle anonymously.
- The people are colleagues on TeamSystem-managed Macs.
- Signing and notarization: Francesco has no Apple Developer account yet.
  - Preferred: the company's Apple Developer organization account; the app is signed with TeamSystem's
    Developer ID team.
  - Fallback: a personal Apple Developer Program membership.
  - Excluded: unsigned or un-notarized distribution, and asking colleagues to bypass Gatekeeper.
- Still open: release cadence, and who may tag.

**Blockers before any release (owner: Francesco; none can be done by a bot).**
- Before making the repo public:
  - scan the full git history for secrets and personal data, not just HEAD;
  - choose a license and check the licenses of the dependencies;
  - confirm with TeamSystem Legal who owns the code (work done for/at TeamSystem).
- Before distributing to colleagues:
  - approval from TeamSystem IT/Security: managed Macs, possible MDM allow-listing by Team ID, whether
    self-updating apps are allowed or IT prefers distributing via MDM;
  - approval from Compliance under the internal AI policy: Cortex runs AI agents on work data;
  - obtain the Developer ID certificate and a notarization credential (App Store Connect API key), and store
    them only as GitHub Actions secrets.

**Acceptance criteria.**
- A tag push produces a notarized, stapled release in CI, with `latest.json`.
- On a second Mac or user, an installed older build shows the update within one check, installs it with one click
  and relaunches on the new version.
- A tampered artifact is refused.
- `spctl -a -vv` accepts the app.
- No secret appears in the repo or in the logs.
- A local `npx tauri build` still works without the secrets (updater signing skipped).

Related: I21.

## I28 · Cortex on Windows · `release` `platform`

*Asked on 10 Dec 2026.*

*Status (10 Dec 2026): reopened by Francesco — port rounds 1–4 in the evening batch as T27a–T27d, after T26a (round 0). Round 5 (installer, signing) stays parked.*

**Today.** Measured on 10 Dec 2026 from a Mac (target `x86_64-pc-windows-msvc` added with rustup; no Windows
machine, no mingw, no Windows SDK).
- How it was measured:
  - `cargo check --target x86_64-pc-windows-msvc --manifest-path tauri/src-tauri/Cargo.toml` stops before Cortex's
    code: `libsqlite3-sys` (rusqlite `bundled`) cannot compile SQLite's C without the Windows SDK headers. This is a
    cross-compiling limit, not a Windows problem: a `windows-latest` runner has the SDK.
  - To reach the Rust code, the check was rerun on a throw-away copy of the crate in `/tmp` with three changes that
    are **not** in the repo: rusqlite without `bundled`, a placeholder `icons/icon.ico`, a stub `llvm-rc`. The repo
    was not touched.
  - Result: **126 distinct compile errors in 19 files** of `src/` (`--all-targets`: lib 125, lib test 127 with
    duplicates; one more error came from the copy's layout and is not counted). Integration tests in
    `tauri/src-tauri/tests/` were not reached, because the lib does not compile.
- Build and bundle (verified, S):
  - `tauri.conf.json`: `bundle.targets` is `["app"]` only, `macOS.signingIdentity` only, no `icon.ico` (tauri-build
    requires it for the Windows resource file).
  - `Cargo.toml`: `libc` is a plain dependency, not target-gated; it compiles on Windows but has none of the Unix
    APIs used below. No `windows`/`windows-sys` dependency. `security-framework` and `objc2*` are already gated
    on macOS.

Inventory by group. Errors are verified (from the check above); "compiles, wrong at runtime" is inferred from
reading the code; sizes are rough (S < 1 day, M 1–3 days, L > 3 days).

| Group | Files (compile errors) | What is Unix/macOS-only | Size |
|---|---|---|---|
| Process groups, signals, wait | `sessions/agent_process.rs` 13, `chat/runner.rs` 12, `pty/mod.rs` 10, `checks.rs` 7, `process_group.rs` 6, `agentic/mcp_probe.rs` 5, `terminal/store.rs` 4, `chat/stream.rs` 3, `data_dir.rs` 2 — **62 errors, 9 files** | `Command::process_group`, `libc::kill` on `-pgid`, SIGTERM/SIGKILL/SIGHUP, `waitid(WNOWAIT)` to see an exit without reaping, `ExitStatus::signal`, `MasterPty::process_group_leader`, `kill(pid, 0)` liveness | L |
| Filesystem safety | `chat/attachments.rs` 10, `files/doc.rs` 8, `files/mod.rs` 2, `cortex_agent.rs` 3 — **23 errors, 4 files**; `pins.rs` compiles but relies on `attachments::is_symlink` | `O_NOFOLLOW` opens, file identity by `dev`/`ino`, symlink checks via `symlink_metadata` (on Windows: junctions and other reparse points are not all symlinks) | M |
| Permissions (`0700`/`0600`) | `bots/mcp.rs` 7, `mcp_registry/secrets.rs` 4, `bots/engine.rs` 2, `claude_session/hooks.rs` 2, `cortex_agent.rs` 1 — **16 errors, 5 files** | `PermissionsExt::from_mode`, `OpenOptionsExt::mode`: private folders and files, executable hook scripts | M |
| Paths, data dir, single instance | `instance.rs` 10, `data_dir.rs` 9 — **19 errors, 2 files**; `bots/store.rs` compiles | Home from `getpwuid_r`, `access(W_OK)`, `OsStr` as bytes, `$HOME/Library/Application Support/Cortex` (shared with the Swift app), `flock` single-instance lock, deleted bots moved to `$HOME/.Trash` | M |
| Agent CLI discovery and launch | `agents/detect.rs` 6 errors; `chat/runner.rs` (`from_login_shell`), `bots/engine.rs`, `agents/store.rs`, `terminal/command.rs`, `terminal/shell_integration.rs`, `pipeline/exec.rs`, `chat/permissions.rs` compile | `claude`, `codex`, `qwen`, `node` found through `$SHELL -l -c` (fallback `/bin/zsh`) and `/opt/homebrew/bin`-style dirs, executable bit via `mode()`; terminals run `$SHELL -l` with zsh/bash/fish integration; pipeline commands run `/bin/sh -c`; the permission lists know `osascript`, `open`, `sh`, `zsh` but no PowerShell/`cmd` equivalents. On Windows npm installs CLIs as `.cmd` shims found through `PATH` + `PATHEXT` (inferred) | M–L |
| Menu | `menu.rs` compiles (7 `cfg(target_os = "macos")` branches) | App menu is macOS-shaped; on Windows it becomes a window menu bar (inferred: works, needs a look) | S |
| Secret store | `mcp_registry/secrets.rs` (`KeychainStore` stub on non-macOS) | On Windows every secret operation fails with «No Keychain on this system»: MCP secrets unusable. Needs Windows Credential Manager | S–M |
| Scripts and smokes | 45 scripts in `tauri/scripts/`, all `#!/bin/zsh`; `smoke-t8.sh` compiles Swift fixtures with `swiftc`; `passaggio-dati.sh` moves Swift app data | macOS-only by design | out of scope (stay macOS) |
| Tests | 29 of 48 files in `tauri/src-tauri/tests/` use `/bin/sh`, `/bin/zsh`, `sleep`, `libc` or `PermissionsExt` (grep, not compiled) | Need `cfg(unix)` or Windows twins | M |
| Frontend | 127 lines in 35 files of `tauri/src/` (tests excluded) use `metaKey`, `⌘`, or split paths on `/` (grep) | Shortcuts and path display (inferred) | M |

- Totals (Rust, `src/`): **26 of 125 files** are affected (19 with compile errors + 7 that compile but are macOS-only
  at runtime). They total ~17,000 of ~66,000 lines; the platform-specific lines in them are ~200 (grep for the APIs
  above, comments excluded). The rest of each file is portable.
- Not measured: whether the crate links and runs on Windows (needs a Windows runner), ConPTY behaviour through
  `portable-pty`, Tauri's WebView2 differences.

**Proposal.**
- One codebase. Platform code moves behind three small modules; every other file calls them and stays portable:
  - `platform::process`: spawn in a group, terminate (soft, then hard), observe exit without reaping, liveness.
    macOS: process groups, SIGTERM → SIGKILL, `waitid(WNOWAIT)` exactly as today. Windows: a Job Object per
    spawned tree (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`), `TerminateJobObject` for the hard stop, a console
    Ctrl+Break or a close request for the soft one, `WaitForSingleObject` on the process handle.
  - `platform::fs_safety`: no-follow open, file identity, private folder/file, executable flag. macOS: unchanged.
    Windows: `FILE_FLAG_OPEN_REPARSE_POINT` + reject any reparse point, identity by volume serial + file index,
    folders with an ACL granting only the current user (instead of `0700`), no executable bit (scripts are
    run through their interpreter).
  - `platform::paths`: home, data dir, trash, single-instance lock. Windows: `%APPDATA%\Cortex` (no compatibility
    with the Swift app's format), Recycle Bin, a named mutex or `LockFileEx` for the single instance.
- PTY: `portable-pty` already provides ConPTY on Windows; the default shell is PowerShell (or `$COMSPEC`), with no
  shell integration at first (marks and palette are a known gap).
- Agent CLIs: on Windows they are found through `PATH` + `PATHEXT` (no login shell); `.cmd` shims are launched with
  arguments quoted for `cmd.exe`.
- Secrets: Windows Credential Manager behind the existing `SecretStore` trait.
- macOS is unchanged: same behaviour, byte-identical argv for every spawned process (checked by the existing tests
  and smokes), no security guarantee weakened. On Windows each guarantee is either met or listed in
  `tauri/README.md` as a known gap.
- `libc` becomes a `cfg(unix)` dependency; `windows-sys` a `cfg(windows)` one.
- Build and distribution: the CI of I27 adds a `windows-latest` job:
  - builds an NSIS (or MSI) installer and the updater artifact, listed in the same `latest.json`;
  - per-user install, no admin rights, so the updater can replace the app;
  - Authenticode signing. Without a certificate SmartScreen warns and managed company PCs may block the
    installer. The certificate and IT approval are owner decisions, like the Developer ID in I27.
- Tests: `cargo test` and vitest run on the Windows runner; Unix-only tests are gated with `cfg(unix)` and get a
  Windows twin where the behaviour matters (process cleanup, no-follow, private folders).

**Rounds.** Each one leaves macOS green and is verifiable on its own.
0. **Stop the gap from growing (macOS-only work, no Windows build).** A ratchet, not a port. (a) A portability
   check runnable on the Mac: `cargo check --target x86_64-pc-windows-msvc` (target installed with rustup) whose
   number of distinct errors must not exceed the baseline measured above (126) — the baseline lives in a committed
   file and can only go down; (b) a lint that fails when Unix/macOS-only APIs (`libc::`, `std::os::unix`,
   `PermissionsExt`, `OpenOptionsExt`, `process_group`, `/bin/sh`, `/bin/zsh`, `Library/Application Support`…)
   appear in a Rust file outside an allowlist of today's affected files (the 26 listed above) and, later, the
   `platform::*` modules; the allowlist can only shrink. Both declared in `.cortex/checks.json` (e.g.
   `portability`) so every Session can run them, and added to the CI of I27 when it exists. Done when: the check
   passes on today's `tauri`, fails on a test branch that adds a `libc::kill` in a new file or a new Windows
   compile error, and adds under 2 minutes to a run.
1. **Compiles on Windows.** `platform::*` modules with the macOS code moved in unchanged and Windows stubs that
   return «not supported yet»; `libc` gated; `icon.ico`; a `windows-latest` CI job running `cargo check` and
   vitest. Done when the job is green and macOS tests and smokes are unchanged.
2. **Processes and terminals.** Job Objects, terminate, exit observation; ConPTY terminals; agent CLI discovery
   via `PATH`/`PATHEXT`. Done when a Windows test starts a tree of processes, stops it and finds no survivors, and
   a terminal runs a command.
3. **Filesystem safety and secrets.** Reparse-point checks, file identity, ACL-restricted folders, Credential
   Manager. Done when Windows tests show a junction/symlink refused and a private folder unreadable by another
   user, or the gap is documented.
4. **Paths, data, menu, trash.** `%APPDATA%\Cortex`, single instance, Recycle Bin, menu and shortcuts (Ctrl on
   Windows). Done when `cargo test` is green on the Windows runner.
5. **Installer and updates.** NSIS/MSI per-user, Authenticode signing, updater artifact in `latest.json`. Done
   when the acceptance criteria below pass on a real Windows machine. Specified as T30a–c on 11 Dec 2026:
   `docs/impl/T30-windows-release-updates.md`.

**Open points (owner: Francesco).**
- Windows code-signing certificate: company or own.
- TeamSystem IT approval for Cortex on managed Windows PCs.
- Whether the Swift-compatible data format matters on Windows (proposal: it does not).
- Which agent CLIs colleagues will have on Windows (`claude`, `codex`, `qwen`, `ollama`), and how installed.

**Acceptance criteria.**
- CI builds a signed per-user Windows installer.
- On a Windows machine Cortex opens an area, runs a terminal and a chat turn with `claude`, starts and stops a
  Session with no orphan processes (verified with Task Manager and by a test).
- An installed older build updates through the I27 updater.
- `cargo test` and vitest are green on the Windows runner.
- macOS tests and smokes are unchanged and green.

**Backlog after the T27 review (deferred on 11 Dec 2026, review `/tmp/cortex-T27-review.md`).** Three nits are
left for a later round; none affects macOS, and each needs a Windows machine (or a design call) to be done right.
- **N5 · Recycle Bin path.** `bots/store.rs` and `cortex_agent.rs` return `shell:RecycleBinFolder\<name>`, a fake
  path. The fix is an enum (`Recycled` | `MovedTo(PathBuf)`) through the trash callers and their IPC/UI text, a
  cross-cutting change on the macOS call sites too; deferred so this round leaves macOS byte-identical.
- **N7 · soft stop in release builds.** With `windows_subsystem = "windows"` there is no console, so Ctrl+Break never
  arrives: every Stop waits the grace and ends with exit code 1 instead of «killed». Skipping the wait and marking
  `killed` needs the exit-reporting path (`exit_signal`, the chat/terminal/Session «killed» states) reworked and
  checked on a real Windows desktop session, which CI (it has a console) cannot show.
- **N8 · reparse points.** `fs_safety` refuses every reparse point, so OneDrive Files-On-Demand (Known Folder Move)
  notes are refused. Refusing only name surrogates (`IsReparseTagNameSurrogate`, via
  `GetFileInformationByHandleEx(FileAttributeTagInfo)`) is the right rule, but it relaxes a security check and needs
  real OneDrive and junction cases on Windows to prove it; not done blind from the Mac.

Related: I27.

## I29 · Areas show a live activity dot, like bots · `usability`

*Asked by Francesco on 10 Dec 2026: «when an area has Sessions running or a Claude running, show the blinking green
dot as on bots, but on the area».*

**Today.**
- Bots in bar 1 show `StatusDot` (`tauri/src/bots/BotIcon.tsx:29`, rendered in `tauri/src/shell/Rail.tsx:227`):
  paused = `bg-muted`, running = `bg-[var(--add-fg)] animate-pulse`, queued = amber `#c98a1b`, seeking (wants
  you, pending memory, soul proposal) = `bg-[var(--del-fg)]`. Its order is paused > running > queued > seeking.
- Areas in bar 1 (`Rail.tsx:318`, one `RailButton` with `AreaMark` per project) show nothing about activity; the
  only badge is the «missing folder» mark (`missing-mark`).
- The state that knows what runs per area is already in the UI, pushed by events (no polling):
  - `useAttention.running` (`tauri/src/state/attention.ts`), reloaded on `running-changed`: `RunningItem` with
    `projectId`, `kind` (`chatTurn`, `terminal`, `session`, `bot`, `pipeline`), `workdir`, `startedBy`. Terminals
    are registered only when their program is an agent (`terminal/store.rs:1056`, `record.program.is_agent()`),
    not plain shells.
  - `useAttention.attentions`, reloaded on `attentions-changed`: `Attention` with `projectId` and `kind`
    (`sessionReady`, `chatDenied`, `pipelineGate`, `terminalBell`, …).
  - Sessions: `SessionView.agentRunning` and `status` (`waiting` = waiting for review), refreshed on
    `sessions-changed` with the `projectId`.
  - Bot queues per area: `useBots.queues[projectId]` (`ProjectQueue`: `running`, `max`, `queued`).
- Not in that state: checks (`.cortex/checks.json`) are not a `RunningKind`, so a running check is invisible to
  «Running» and would be to the dot.
- «Running» has no area filter in the selection (`{ kind: 'running' }`); `RunningList` already takes a `filter`
  prop, used by the agentic pane to filter by `projectId`.
- `animate-pulse` on the bot dot is not guarded by `prefers-reduced-motion`; the reduced-motion rules in
  `index.css` cover only Cortex's own animations.

**Proposal.**
- The same dot on the area tile in bar 1: same size, ring, position and colors as `StatusDot`, factored into one
  presentational component used by both (the bot keeps its own state mapping).
- State per area, derived in a pure function from the stores above (no new IPC, no polling):
  - **red** (wants you): an unresolved Attention (other than `info`) with that `projectId`; a Session in `waiting`; a
    chat or terminal agent asking for the user (already Attentions: `chatDenied` when the chat is not on screen,
    `terminalBell` / `terminalSilence` for an agent terminal; `hub.rs`).
  - **green, pulsing** (working): any `RunningItem` with that `projectId` (Session agent, agent terminal —
    `claude`, `codex`, `qwen` —, chat turn, bot turn, pipeline run), or a `SessionView` with `agentRunning`.
    Checks count once they become a `RunningKind` (a `check` kind added to `running.rs`, in scope for this item).
  - **amber** (queued): `queues[projectId].queued > 0` and nothing running.
  - **none**: idle.
- Precedence **red > green > amber**: red is the only state that needs the user and the work stops until they act,
  so it must not hide behind a pulse; green over amber because queued work in an area that is already working
  adds nothing to know at a glance. This differs on purpose from the bot dot (running > seeking); aligning the bot
  dot is out of scope.
- Tooltip sums it up, built from the same data as `runningSummary`: «2 running: Session "Fix round", terminal
  Claude Code» · «1 waiting for you: Session "Fix round" ready for review» · «1 queued».
- Clicking the dot opens «Running» filtered on the area (the selection gains an optional `projectId`, the page
  passes it to `RunningList` as a filter, with a «Show all» to clear it); clicking the tile elsewhere keeps
  opening the area.
- Later, with I24: agents started outside Cortex count as green too, marked «outside Cortex» in the tooltip.
- Reduced motion: under `prefers-reduced-motion: reduce` the dot is steady (no pulse), for areas and bots alike.

**Acceptance criteria.**
- Vitest for the state function and the rendered tile:
  - idle → no dot;
  - Session agent running → green, pulsing;
  - only waiting for the user (Attention or Session `waiting`) → red;
  - only queued → amber;
  - precedence: red + green → red, green + amber → green, red + amber → red;
  - items of another area do not light this area.
- The tooltip lists what runs, waits and is queued, with counts.
- Clicking the dot opens «Running» showing only that area's items; «Show all» clears the filter.
- The dot appears within 1 s of a Session starting and disappears within 1 s of it finishing (hand check in a real
  window).
- No extra IPC calls when nothing runs: over 10 s idle the count of IPC calls is the same with and without the dot
  (counted in a test with the fake backend).
- Under `prefers-reduced-motion: reduce` the dot has no animation (tested on the class/style), for areas and bots.

Related: I1, I24.

## I30 · A Claude terminal reopened after idle resumes an older conversation, not the latest · `bug` `terminal`

*Reported by Francesco on 11 Dec 2026: a Claude terminal goes idle (paused by the idle policy: «An agent that has
been waiting for you for many minutes … is paused: the process closes, the chat does not. Reopen and Claude picks up
where it was», `tauri/src/shell/Settings.tsx:231`), he reopens it, and Claude resumes a previous conversation, not
the one he was working in. Severity high: the user silently loses the context they were working in. Chats not
verified yet.*

**Today.** (Verified on the code unless marked *inference*.)
- Cortex picks the session id once, when the terminal is created: a new lowercase UUID
  (`tauri/src-tauri/src/terminal/store.rs:717`), launched with `--session-id <id>`. «Reopen» (by hand or after the
  idle pause) launches `--resume <that id>` once a line was sent (`terminal/model.rs:196` `claude_launch`,
  `terminal/command.rs:130-132`). `--continue` is used only for old records without an id.
- `TerminalRecord.claude_session_id` has exactly two writers: creation (`store.rs:717`) and `relink`
  (`store.rs:1350`, «Continue in terminal» from a chat). Nothing updates it while Claude runs.
- Claude's live session id changes inside the TUI, and Cortex does not follow:
  - `--resume <id>` keeps the id: `claude --help` (2.1.345) documents `--fork-session` as «When resuming, create a
    new session ID instead of reusing the original». Cortex never passes it. Verified on the CLI help, not on a
    running session.
  - `/clear` starts a new session id; `/resume` inside the TUI switches to another conversation's id. *Inference*
    from Claude Code's hook reference (the `SessionStart` hook has `source` = `startup` / `resume` / `clear` /
    `compact`), not observed in Cortex. Accepting a plan with «clear context» is a further *inference* (probably
    the same as `/clear`). `compact` keeps the id (*inference*).
  - So after `/clear` the record still points to the first conversation, and the reopen resumes it: exactly the
    report.
- The hook events Cortex records already carry the live id (`claude_session/hooks.rs:252`), but there is no
  `SessionStart` hook: the `--settings` file declares four (`UserPromptSubmit`, `Stop`, `Notification`
  `idle_prompt` / `permission_prompt`; `hooks.rs:141`). The id is used only to filter (`of_session`,
  `hooks.rs:265`: events without an id are kept, events with another id dropped). After a change of id:
  - the live reader `check_hooks` (`store.rs:1519`) filters on the runtime's id: prompts, «waiting for you» and
    permission Attentions of the new conversation are ignored, so the pause and the Attentions work on stale
    state;
  - on exit, the turns copied into a bound chat are filtered on the record's id (`chat_terminal.rs:254`): the new
    conversation's turns are dropped from the chat;
  - the turns file is deleted at every launch (`store.rs:987-989`) and on exit (`chat_terminal.rs:270`): nothing
    of the id history survives the process.
- The single-owner registry claims the record's id at launch (`store.rs:~905`); after a change the new id has no
  owner, so a chat could resume it at the same time (*inference*: not tried).
- Chats: a chat updates its id from the stream of its own `-p` turns (`chat/store.rs:3056` `SessionStarted`,
  `:3066` `Result`), so chat-only work follows the id. But a chat's live terminal has the same hole: `close_span`
  (`chat/store.rs:887`) does not touch the chat's id, so after `/clear` in «Continue in terminal» the chat keeps
  the old id, its next turn resumes the old conversation (`chat/store.rs:2660`), and so does the next «Continue in
  terminal» (`relink` with the chat's id, `chat_terminal.rs:129`).

**Cause.** The terminal record (and a bound chat) remembers the id Cortex chose at creation, while Claude's live id
moves on `/clear` and `/resume`; the events that would tell Cortex are recorded but used only as a filter, and they
are deleted when the process ends.

**Proposal.**
- Add a `SessionStart` hook (fifth entry in the `--settings` file, kind `session-start`, its `source` kept as the
  event text). It does not change the pause logic.
- The terminal follows the live session: whenever `check_hooks` reads an event whose `session_id` differs from the
  current one, and once more on exit before the turns file is removed:
  - accept it only if it is a UUID (lowercased); anything else is ignored;
  - update the runtime's id (so `of_session` and the Attentions follow it) and `claude_session_id` on the record,
    saved atomically, with the previous id pushed on a short history (new optional key, at most 5 entries,
    for diagnosis);
  - move the owner claim to the new id;
  - a chat bound to the terminal gets the new id (`session_started` set), so its next turn and its next «Continue
    in terminal» resume the latest conversation; the span's turns are collected for every id the terminal had in
    that stretch, not only the last.
- Reopen uses `--resume <latest id>`. A new id becomes the resume target only once that conversation has content
  (a `UserPromptSubmit` or `Stop` with that id); until then the previous id stays the target. This replaces a
  check for the session file: Cortex never reads `~/.claude/`. If `--resume <latest>` still fails at start (the
  process exits within a few seconds with an error), Cortex retries once with the previous id from the history.
  Never `--continue` as a fallback: in a folder shared by several terminals and chats it picks someone else's
  conversation.
- Events come from the terminal's own turns file (one per terminal id), so another terminal cannot move this one.
  Keep it that way and test it.

**Acceptance criteria.**
- Rust unit tests with fake hook events:
  - `SessionStart` `clear` with a new id + a prompt → the record's id is the new one, the history holds the old
    one, the reopen argv is `--resume <new id>`;
  - `/clear` with no prompt afterwards → the reopen still resumes the previous id;
  - `SessionStart` `resume` to another conversation → that id is followed;
  - an event with a malformed id (not a UUID, empty) is ignored; an uppercase UUID is stored lowercased, and a
    case-only difference is not a change;
  - events written to another terminal's turns file never change this terminal;
  - a bound chat gets the new id, and its next turn's argv resumes it;
  - the `--settings` file declares five hooks, `SessionStart` included; a record without the history key reads,
    one with it round-trips.
- Smoke with a fake Claude that changes session id mid-run (emits `SessionStart` `clear` + a prompt with a new id),
  then idles out and is reopened: the reopen argv has the new id. Same smoke for a chat's live terminal: after
  «Back to chat» the chat's next turn resumes the new id.
- Hand check (Francesco, real window, real `claude`): `/clear`, write a line, let it idle out, reopen → the latest
  conversation.

Related: I25, I26.

## I31 · Area chats with any detected agent · `agents` `chat`

*Asked on 12 Dec 2026. Francesco wants to choose, inside an area, among the agents Cortex finds on his machine:
Claude Code, Codex, Grok, Qwen Code.*

**Today.** (Verified on the code.)
- Area terminals: «New terminal» lists every `TERMINAL_PROGRAMS` entry — Shell, Claude Code, Codex, Grok, Qwen
  Code, Gemini (`tauri/src/ipc/types.ts:297`, menu in `tauri/src/terminal/TerminalPane.tsx:510`) — as a raw TUI with
  no Cortex conversation behind it. The menu does not filter by detection.
- Sessions take an `AgentKind` (`claude`, `codex`, `qwen`, `gemini`, `grok`, `custom`; `types.ts:401`) and the UI
  lets the user pick it: «New Session» offers only detected agents with no dangerous flags
  (`tauri/src/sessions/NewSession.tsx:46`), first one preselected.
- Area chats run only Claude: `chat/runner.rs:88` builds Claude's argv with `--output-format stream-json`, parsed as
  Claude's stream. The other-engine path (T22a, `chat/store.rs:2678`) needs a `bin_resolver`, set only on the bot
  chats store (`lib.rs:5329`, from the bot's platform); area chats never get one.
- `bots/engine.rs:145` has Claude, Codex and Qwen adapters; `Provider::Grok => None`. Qwen bots do not run
  (`bots/model.rs:428`, `mcp_per_turn: ToVerify`, `runs: false`); Codex's read-only turn is `ToVerify` too
  (`model.rs:410`). `Provider` has no Gemini.
- `agents/detect.rs:268` (`detect_all`) already finds the installed CLIs, Grok and Gemini included.

**Proposal.** (Recommended; Francesco can change it.)
- Each area chat has an agent, chosen at «New chat» from a picker listing only the detected agents; one not found is
  shown disabled with the reason. Optional per-area default agent in the area settings.
- The agent is fixed for the life of a chat: no switching mid-conversation. «Continue with another agent» = a new
  chat seeded with a summary, like `restart_with_summary`.
- Codex and Qwen reuse the bot engines: same permission modes mapped per engine; read-only must be provably
  read-only; MCP (`@cortex`) only where verified. Until then the mode is not offered for that engine.
- Grok gets a new headless engine only if its CLI has a non-interactive mode with structured output — *unverified*,
  to be checked against the installed `grok --help`; otherwise Grok stays terminal-only. Gemini: same treatment.
- The chat header shows the agent; Knowledge history records which agent answered each turn.

**Acceptance criteria.**
- The picker lists exactly the detected agents (test with a fake detection result).
- A Codex chat and a Qwen chat each complete a turn on fixtures in `/tmp` with fake binaries.
- Read-only mode refuses a write for every engine offered, proved by a refused write, not by flags.
- Claude chats unchanged: existing tests green.
- Attachments and `@cortex` behave per engine as in bot chats (attachments only where the turn reads files, T22f).

**Bots.** *Francesco uses Qwen Code (local Ollama) and Grok every day and wants bots on them too.*
- Today: `capability()` (`bots/model.rs:384`) runs Claude and Codex. Qwen `runs: false` (`:431`): per-turn `cortex`
  MCP failed in a later real run, read-only never proven. Grok `runs: false` (`:445`): nothing verified, and
  `bots/engine.rs:153` has `Provider::Grok => None`. Bots «got stuck» until a few days ago: cause unknown, symptom
  not yet given by Francesco. A bot turn waits up to 30 min (`turn_timeout`, `bots/runner.rs:73`).
- (a) Real probe on the installed CLIs (Qwen Code 0.29.1, local; grok 1.0.104, his xAI account, small cost), on
  `/tmp` fixtures only: a headless turn must call a `cortex_*` tool; a read-only turn must have a write refused.
  A capability goes to `Yes` only from that evidence, recorded in `tauri/engines-probe.json`.
- (b) Grok engine. The installed `grok --help` shows `-p/--single`, `--output-format stream-json`, `-s/--session-id`,
  `-r/--resume`, `--permission-mode` (incl. `plan`), `--tools`/`--deny`, `--sandbox`, `--add-dir`: a headless mode
  with structured output exists, so an adapter in `bots/engine.rs` is in scope. No per-turn MCP flag in `--help`
  (only `grok mcp`, a saved config, and `grok agent --plugin-dir`, per process): how the turn's `cortex` server is
  attached is *to verify*; never by writing Francesco's `~/.grok` config. No verified attach → `runs` stays false.
- (c) No-output watchdog: a bot turn with no output line for N minutes (proposal 5, setting per bot, global
  default) is stopped with an Attention «No output for 5 min: turn stopped» (engine, bot), not after 30 min.

**Acceptance (bots), per engine.**
- Qwen, Grok: `engines-probe.json` holds version, argv, a `cortex_*` call and a refused write; `capability()`
  matches it field by field (Rust test reads the file).
- Grok: Rust tests on argv, stream parsing (fixture), resume, denial mapping; `CORTEX_SMOKE=bot-grok` with a fake
  `grok`: one scheduled and one chat turn with a `cortex_*` call.
- Watchdog: fake engine silent past N → stopped within N + 10 s, one Attention; a fake engine printing a line
  every 60 s for 10 min is not stopped. Claude, Codex: existing bot tests green.

Related: I22, I23, I26, T22.

## I32 · Chat attachments: paste files, several at once, every engine · `chat`

*Asked on 12 Dec 2026.*

**Today.** (Verified: `tauri/README.md` T22f section, `chat/Composer.tsx:166`, `chat/attachments.ts`.)
- 📎 and drop take several files; ⌘V takes only image bytes (`clipboardData.files`, `image/*`). A file copied in
  the Finder has no bytes in the webview: the composer says «Drag the file instead» (`P.dragInstead`).
- At most 10 files × 20 MB per message (`MAX_ATTACHMENTS`, `MAX_ATTACHMENT_BYTES`, same limits in Rust).
- Disabled for Codex and Qwen Code bots («no verified file read»), Grok bots (do not run), Ask and the Cortex chat
  (`attachDisabledReason`).

**Wish.** Francesco wants, in bot chats and area chats: paste images and files, more than one at once.

**Proposal.**
- ⌘V reads file URLs from the native macOS pasteboard on the Rust side (`NSPasteboard`, `public.file-url`: the
  webview does not expose them), so files copied in the Finder paste exactly like a drop. The webview's paste
  event only asks Rust; Rust reads the pasteboard itself, never a path sent by the page.
- Several files or images in one paste become one chip each before sending. Same copy rules as T22f (copied,
  symlinks and folders refused, 10 × 20 MB, sanitised names); past 10, the rest is refused by name.
- Codex, Qwen Code and Grok bots (and their area chats, I31): attachments enabled only once the I31 probe proves
  that engine's file read (a turn that reads a fixture file and quotes it); until then disabled as today.
- *To verify*: whether ⌘V of several images copied from another app is possible at all. The pasteboard usually
  holds one image per copy; several pasteboard items happen mainly with Finder files. The round reports what
  Preview, Safari and the screenshot tool actually put there.

**Acceptance criteria.**
- Rust test with a fake pasteboard: 3 file URLs → 3 copies, byte-identical; a symlink and a folder refused with
  the reason; 12 files → 10 added, 2 refused.
- Vitest: a Finder paste shows N chips and no «Drag the file instead»; a pasted image still works as today.
- Smoke `CORTEX_SMOKE=chat-paste-files`: two files put on the real pasteboard, pasted in a bot chat, the fake
  Claude reports both paths and byte-identical files.
- Per engine: 📎/drop/paste enabled for an engine iff `engines-probe.json` records its file read (Rust test).
- Windows behaviour: out of scope (I28).

Related: I22, I31.

## I33 · Chat mode Full: terminal-equivalent tools, visible mode · `chat` `safety`

*Asked on 12 Dec 2026: a chat could not do real work on a repo and the agent could not tell why.*

**Today.** (Verified: `chat/model.rs` `ChatMode::tools`/`disallowed_tools`, `chat/runner.rs` `tool_arguments`,
`chat/store.rs` `create`, `create_linked_in_mode`, `set_workspace`.)
- Read and Plan get `Read Glob Grep`, Edit adds `Edit Write`; `Bash` is in `--disallowedTools` in every mode
  unless the chat's own permissions turn Bash on (rules or full). No other built-in tool, project MCP servers
  only with «Area: settings loaded».
- A writing mode on the main folder becomes Read with no line in the chat (new chat, terminal-linked chat); a
  folder change drops Edit to Read. The agent is never told its mode.

**Proposal.** A fourth mode, **Full**: no tool flags, no forced `--permission-mode`, the user's settings and MCP
servers as in a terminal. Never the default; picked in the chat's mode menu; on the main folder one confirmation
per area, remembered and revocable. Every downgrade writes one line with its reason; every area turn carries a
one-line mode note in the system prompt. Only the user, in the UI, can set Full (no tool, bot or prompt).
Limit: a chat turn is headless, so what the user's settings do not allow is refused, not asked; the chat says so.

**Acceptance criteria.** See `docs/impl/T33-chat-mode-full.md` §2.

**T33b (12 Dec 2026).** A bot in «Full access» may set Full (`cortex_set_chat_full`) on an enabled area's chat and
run its own chat in Full; on a main folder only after the user's confirmation. The chat shows «Full · set by <bot>»;
a bot lowered later loses it at the next turn, with one line. Details: T33 spec, «T33b».

Related: I25, I31.

## I34 · In-app update flow in About · `updater` `ux`

*Asked on 13 Dec 2026: Francesco does not like the current OTA model and wants it to work like Zoom, entirely
inside the app.*

**Today.** (Verified: `src-tauri/src/updates.rs`, `lib.rs` `updater_*` commands and `RunEvent::Exit`,
`src-tauri/src/menu.rs`, `src/shell/Settings.tsx` `UpdatesPanel`, `src/state/updates.ts`, `ui/labels.ts`
`UPDATES`, `scripts/release-preflight.sh`, `docs/impl/T25-updates.md`, `docs/impl/T30-windows-release-updates.md`.)
- About is the native panel (`PredefinedMenuItem::about`: app submenu on macOS, Help on Windows) with name and
  version only. It knows nothing about updates.
- Everything lives in Settings › Updates: current version, state line, release notes, «Check for updates»,
  Install. A dot on the rail's Settings entry says an update was found (`updateFound`).
- Checks: after the first paint, then every 6 h (`CHECK_INTERVAL_HOURS`), plus the manual button. Nothing
  downloads without the Install click.
- Install downloads with progress (`Downloading { received, total }`, every 256 KB) and the plugin verifies the
  signature. Then the flows differ:
  - macOS (`InstallFlow::InPlace`): installs right away and shows «Restart to finish». `app.restart()` restarts.
  - Windows (`InstallFlow::OnExit`, T30c): «Ready to install», then a second click on «Install and restart». The
    normal quit path runs (terminals marked «Paused · restart», Sessions, bots and chats stopped, lock released)
    and the NSIS installer starts at the end of `RunEvent::Exit`.
- No cancel. There is no «Later» either: Windows keeps the verified bytes only in memory, so they are lost on quit.
- Inert build: `release-preflight.sh` sets `updater=false` for any unsigned build, so there is no plugin config,
  no `latest.json` entry and no timer. Settings › Updates says «Updates are not configured in this build.»

**Wish.** The whole update flow happens in About:
- About shows the installed version and, when there is one, the available version with its release notes.
- **Download** starts the download. About shows its progress in place (bytes/percent) with **Cancel**.
- Once the update is downloaded and verified, Cortex asks **Restart now** / **Later**. «Later» installs it at the
  next quit or launch.
- No browser, no manual installer, no Finder step. The same flow on macOS and Windows.
- Default: the click on Download starts it, with no silent auto-download. Francesco can change this.

**What changes.**
- About becomes an in-app view, opened by the About menu item on both systems. A custom `MenuItem` replaces
  `PredefinedMenuItem::about`. It reads the same `UpdateView`.
- One flow for both systems. Download → verified bytes kept → Restart now / Later. Nothing touches the installed
  app before Restart now or quit, so macOS moves to the `OnExit` model too.
- «Restart now» runs the normal quit path (the one T30c uses), installs at its end and relaunches.
- «Later» keeps the verified update **on disk**, outside the data folder, so it survives a quit. It installs at
  the next quit, or at the next launch before the window opens. The bytes are verified again before installing.
- Download gets **Cancel**: it drops the download and goes back to «Update available».
- The rail dot and any update hint lead to About.

**What stays the same.**
- `tauri-plugin-updater`, signature check by the plugin (`requireSignedVersion`), `latest.json` from GitHub
  Releases, refusal of a tampered artifact, and the data folder never touched by the update path.
- The updater stays off on unsigned builds. `release-preflight.sh` keeps `updater=false` until Apple signing +
  notarization (macOS) or Authenticode (Windows) exist. In that build About shows the version and one line,
  «Updates are not available for this build (it is not signed)». It shows no Download button and makes no
  network request.
  *Amended by T35 (14 Dec 2026, `docs/impl/T35-updates-in-about.md`): for macOS only, the repository variable
  `RELEASE_UNSIGNED_MAC_UPDATES=true` gives an ad-hoc (not Apple-signed) build the updater, protected by the Tauri
  updater key alone; About then says «Updates from GitHub (not Apple-signed)». Windows still needs Authenticode.*
- Debug builds use the recorder and never install.

**Acceptance criteria.**
- Inert build: About shows the version and the «not available» line. No Download button, no timer, no request.
- With an update found: About shows the current version, the new version and its notes. Nothing downloads
  before the click (smoke counter `downloads() == 0`).
- Download shows progress in About. Cancel stops it, leaves no partial file and shows «Update available» again.
- After verification: Restart now / Later. A bad signature shows the refusal and installs nothing.
- Restart now goes through the full quit path (terminals «Paused · restart», agents and Sessions stopped, lock
  released), installs and relaunches on the new version: macOS and Windows, the same steps.
- Later, then Quit: the next launch runs the new version with no extra click. A stored update whose bytes no
  longer verify is deleted, not installed.
- Rust tests for the shared state machine on both flows. Vitest for About in every state. The T25a/T30c smokes
  are adapted.

**Open questions.**
- Settings › Updates: removed, kept as a mirror of About, or reduced to «Check for updates» plus a link to About?
- Check frequency: keep at launch + every 6 h, launch only (like Zoom), or a setting?
- Restart now with running agents, terminals, Sessions or a turn in progress: a confirmation that lists them, or
  restart straight away? (Nothing restarts by itself after relaunch, as T11 says today.)
- «Later»: install at quit (slower quit), or at the next launch (slower start)? On Windows, the NSIS installer in
  passive mode reopens Cortex: is that acceptable after a plain Quit?
- Where Cancel comes from: the plugin's `download` has no cancel API, so the task has to be aborted. Verify that
  this leaves no temporary file behind.
- Whether the macOS change from install-at-click to install-at-quit needs anything for a Cortex under
  `/Applications` instead of `~/Applications` (permissions).

Related: I27, I28, T25, T30.

## I35 · Terminal: one brain picker, all tools by default, profiles · `terminal` `ux` `agents`

*Asked on 13 Dec 2026: Francesco finds choosing a brain (Claude Code, Codex, Grok, Qwen Code, Gemini) terrible, worst
of all in the terminal, and wants an agent started in a terminal to have all its tools, or a profile he picks.*

**Today.** (Verified in `tauri/`.)
- «+ New terminal» (`src/terminal/TerminalPane.tsx:487–528`) opens a flat text menu of every `TERMINAL_PROGRAMS`
  entry (`src/ipc/types.ts:311`): no logo, no model, no state (installed / needs sign-in / not installed / disabled
  by the probe). The folder is a native `<select>` inside the same menu (`:502`).
- The empty state offers only Shell and Claude Code (`TerminalPane.tsx:669–684`).
- A terminal's brain cannot change after opening. The T24a mode menu (Read/Plan/Edit, `TerminalPane.tsx:81`) exists
  only for Claude (`src/state/work.ts:55` `terminalMode`).
- Claude terminals start in Settings › Chat's default (Read when unset): `src-tauri/src/terminal/store.rs:1800`
  `claude_mode`. Full only through a bound Full chat (`:1818`); a writing mode on the main folder without a
  confirmation starts as Read.
- Codex, Grok, Gemini get no flags, Qwen only its model flags (`src-tauri/src/terminal/command.rs:119–136`): they run
  with the CLI's own defaults, whatever those allow.
- Every other surface has its own picker: chats `src/chat/AgentPicker.tsx` (T31c), bots a native «Platform»
  `<select>` plus a free-text Model field (`src/bots/BotPane.tsx:139–153`), Sessions `src/sessions/NewSession.tsx`.

**Proposal.** Defaults below; Francesco can change any of them.
1. **One brain picker** component, used first in the terminal, then in chats, Sessions and bots. One row per brain:
   logo, name, model (picked from a list, never typed), state, and an inline fix when not ready («Sign in»,
   «Install», «Why disabled»). Same words everywhere: «brain» vs «agent» decided once; no «Platform», no «program».
2. **Terminal header** shows the current brain + profile; one click switches either. A switch restarts the terminal
   with a one-line notice and keeps the conversation where the CLI can resume it. The empty state lists every
   brain, not just Shell/Claude.
3. **Claude terminals start in Full** by default: the user's own Claude settings, no tool flags and no
   `--permission-mode`, like a `claude` typed in Terminal.app (Cortex still adds its session flag and `--settings`
   for hooks/theme). The main-folder confirmation stays, once per area (T33 rule). Bots never get this default.
4. **Profiles**: Read / Plan / Edit / Full, plus the user's own: Claude `--settings` files, Codex `--profile` entries
   from `~/.codex/config.toml`. Default brain and profile per area, remembered.
5. **I25 after this change.** Cortex never passes `auto` or `bypassPermissions`, and `dangerous_arguments` keeps
   refusing them. Read, Plan and Edit always pass an explicit `--permission-mode`. Full passes none, so the user's
   own `permissions.defaultMode` decides: if that is `auto`, the terminal runs in auto, as it would in Terminal.app.
   This replaces I25's «every Cortex `claude` gets an explicit `--permission-mode`» for Full only.

**Acceptance criteria.**
- One picker component; Vitest per state (ready, needs sign-in, not installed, disabled by the probe) with its fix
  action; the model comes from a list. Terminal, chats, Sessions and bots use it; «Platform» and «program» are gone
  from the UI (grep test on labels).
- Header switch: brain or profile change restarts the terminal, shows the notice, resumes when supported (Rust test
  on the argv per brain: `--resume` for Claude, the CLI's resume for the others or a fresh start with a notice).
- A new Claude terminal with no area default: argv has no `--permission-mode`, no `--tools`, no `--disallowedTools`;
  on the main folder the first start asks once per area. A bot terminal never starts in Full (Rust tests).
- A user profile passes exactly its file (`--settings <file>`) or name (`--profile <name>`); a missing one falls
  back to Read with one line.
- No path passes `auto` or `bypassPermissions` (test over every profile and default).
- The area's last brain and profile are the next terminal's defaults.

**Open questions.**
- Does Full by default need a one-time notice («this terminal uses your own Claude settings»), per app or per area?
- Terminals already open: keep their mode until restart, or migrate them to Full at the next start?
- Grok, Gemini, Qwen: which have a resume flag and a profile notion? Without one, the switch starts fresh.
- Is Full the default for Codex too (its `~/.codex` defaults) or does Codex get Read-equivalent flags first?
- «Brain» or «agent» as the one word?
- Windows: Codex profiles and Claude settings paths, and whether the probe states match (I28).

Related: I25, I26, I31, I33, T24a, T31c.

## I36 · Agents launched from Finder/Dock: one launch environment for every CLI · `bug` `agents` `platform`

*Found on 12 Dec 2026 on Francesco's Mac: Cortex Tauri opened from the Finder or the Dock could not run Codex.
Francesco wants it solved for every agent at once, not one agent at a time.*

**Findings.** (Diagnosed on 12 Dec 2026; checked again with fixtures for this item, never on real data.)
- Discovery works. The login shell (`zsh -l -i`) finds `codex` in nvm's `bin` and `claude` in `~/.local/bin`, even
  when Cortex has the bare GUI PATH `/usr/bin:/bin:/usr/sbin:/sbin`. `CORTEX_CLAUDE_BIN` is not needed.
- Launch fails. `codex` is a Node script (`#!/usr/bin/env node`). With the bare PATH it exits 127 with
  `env: node: No such file or directory`.
- Qwen Code already had a fix of its own (`Engine::launch_env`, T22b): the folder of the `node` next to `qwen` goes
  first in PATH. Codex had none. Claude Code installed with npm, Gemini and Grok had none either. Terminals and
  Sessions got the login shell PATH, so they worked only while that PATH had a `node`.
- Overrides were uneven: `CORTEX_CLAUDE_BIN`, `CORTEX_CODEX_BIN`, `CORTEX_QWEN_BIN` and `CORTEX_GROK_BIN` for bot
  and chat turns, but only `CORTEX_CLAUDE_BIN` for terminals, Sessions and detection, and none for Gemini.

**Fix.** One shared launch environment (`agents::launch`), used by every place that starts an agent CLI: bot
turns, area chats, bot chats, Cortex and Ask turns, pipeline steps, terminals, Sessions and the detection probe.
It covers Claude Code, Codex, Qwen Code, Gemini and Grok the same way:
- The executable: `CORTEX_<AGENT>_BIN` first (`CORTEX_CLAUDE_BIN`, `CORTEX_CODEX_BIN`, `CORTEX_QWEN_BIN`,
  `CORTEX_GEMINI_BIN`, `CORTEX_GROK_BIN`), then the login shell PATH, then the usual install folders and the agent's
  own ones (`~/.grok/bin`).
- A Node-script executable (`#!/usr/bin/env node`): the folder of the `node` next to it goes first in PATH, else the
  folder of the login shell's `node`. A native binary needs nothing and gets nothing.
- No hardcoded user paths, no pinned Node version, no agent depends on another being installed.
- Windows keeps its behavior: npm `.cmd` shims already run as `node.exe <script>` (T29b), and the platform parts
  stay under `src/platform/`.
- No reachable `node`: the turn fails before it starts with «<Agent> needs Node.js» and what to do. A missing
  executable names the usual folders and the override variable.

**Acceptance criteria.**
- With the bare GUI PATH, each Node-script agent (fake CLIs and a fake `node` in `/tmp` folders) runs through the
  shared launch environment. Without it, the same fixture reproduces the exit 127.
- No `node` anywhere: «<Agent> needs Node.js» before the turn starts, for bot turns, chats, terminals and Sessions.
- A native binary starts with no `node` at all.
- Codex starts with no Claude installed.
- Changing one agent's override leaves the others resolving and launching as before.
- `cargo test`, `npx vitest run`, `npx tsc --noEmit` and the `portability` check stay green.
- Not covered by automated tests: a real Finder/Dock launch of the signed app. Francesco checks it by hand.

Related: I28, T22a, T22b, T29b, T31a, T31c.
