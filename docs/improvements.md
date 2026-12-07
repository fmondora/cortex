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
