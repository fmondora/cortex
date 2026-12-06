# Improvements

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
