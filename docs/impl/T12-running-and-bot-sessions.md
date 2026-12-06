# T12: «Running» says who started what, and bot-started Sessions become proposals

*Implementation spec, rev. 1, 6 Dec 2026. Common rules: `00-regole-comuni.md` (note the new Language
rule: everything new is in English). Source requests: `docs/improvements.md` I1 (usability) and
Francesco's decision of 6 Dec 2026: «Sessions started by bots become proposals».*

## Goal

1. **I1.** The «Running» page (and the «Running now» strip, and the bar-1 badge tooltip) tells, for every
   item, *what* it is, *who* started it (by name, clickable to the source) and *where* it runs.
2. **Bot Sessions are proposals.** When a bot calls `cortex_start_session`, no worktree and no agent
   start by themselves: an Attention item of kind `botProposal` appears with **Approve** and **Reject**.
   This holds in «Ask» (as today) **and in «Accept edits» and «Approve for me»**. Only «Full access» keeps
   starting a Session directly (the user explicitly gave the bot full access).

## Starting state (checked on the code at e7a3729; verify, do not re-investigate from scratch)

- `src-tauri/src/running.rs`: `RunningItem` already carries `started_by: Starter` with
  `User | Chat{id} | Terminal{id} | Schedule | Bot{id} | Agent{id} | Pipeline{id}`, plus `project_id`
  and `kind`. Missing: the **display name** behind the id and the **working folder** (project folder or
  Session worktree `cortex/<slug>`).
- Many call sites pass `Starter::User` (`chat/store.rs`, `terminal/store.rs`, `sessions/store.rs`,
  `pipeline_commands.rs`, `agentic_commands.rs`). `bots/runner.rs` maps triggers to `Schedule`, `Bot`,
  `Pipeline`, but falls back to `User`. A Session started by a bot through `cortex_start_session`
  (`bots/mcp.rs::do_start_session` → host `start_session`) must carry `Starter::Bot{id}`.
- `src/attention/RunningList.tsx` renders «Claude Code · Claude Code» then «Terminal · <project> ·
  started by you · N min» (parent = child repetition that T9 forbids).
- `bots/mcp.rs::decide(mode, action, enabled)`: today `StartSession => Decision::Allow` for every mode
  except `Ask`. Proposals already exist (`Proposal`, `ProposalsFile`, Attention `botProposal`,
  `decide_proposal` executes the action on Approve).

## Model

### Part 1: who started what (I1)

- Backend: extend the running item with `startedByName: Option<String>` (bot name, chat title,
  pipeline name + step, agent name, schedule time) and `workdir: { kind: "project" | "session", path,
  sessionSlug? }`. Names are resolved in Rust at the time the item is created or listed (not by the UI
  guessing from ids). If a name cannot be resolved (deleted source), fall back to a generic label
  («a bot», «a chat»…), never an id.
- Every place that starts something passes the right `Starter`. Audit every `Starter::User` call site and
  justify the ones that stay `User` (only truly user-initiated actions). A test enumerates the start
  paths (chat turn, terminal, Session, bot turn, bot-started Session, pipeline step, schedule) and checks
  the `Starter` of each.
- UI (English, via the T9 glossary `src/ui/labels.ts`):
  - Line 1: the title, without repeating the program when it equals the title («Claude Code», not
    «Claude Code · Claude Code»; a renamed terminal: «T10 review · Claude Code»).
  - Line 2: who started it, clickable to the source: «by you», «by bot Reviewer», «from chat "Spec T10"»,
    «by pipeline Release, step 3», «by the 9:00 schedule», «by agent <name>».
  - Line 3: where: project · folder (project or Session `cortex/<slug>`) · for how long.
  - Optional grouping by starter (You · Bots · Pipelines · Schedules) with counts; same in the «Running
    now» strip.
  - Bar-1 badge tooltip summarizes: «2 running: 2 terminals started by you».
  - The glossary test of T9 stays green (no label repeating its parent).

### Part 2: bot-started Sessions are proposals

- `decide`: `StartSession` → `Decision::Propose(...)` for `Ask`, `AcceptEdits`, `ApproveForMe`;
  `Decision::Allow` only for `FullAccess`. Project not enabled → still `Deny` (unchanged).
- The bot receives a structured tool result saying the Session is waiting for approval, with the
  proposal id (so it can tell the user and stop, without retrying in a loop). Repeated identical calls
  while a proposal is pending do not create duplicates (same project + same prompt + same agent →
  return the existing pending proposal).
- Attention item: kind `botProposal` (existing kind: **no new persisted kind**, Swift compatibility),
  text «<bot> wants to start a Session in <project>: <one-line prompt>», with the agent, and buttons
  **Approve** / **Reject**. Approve → the Session starts exactly as `do_start_session` would have, with
  `Starter::Bot{id}`, and the bot gets a task/notice that it started. Reject → nothing starts, the bot
  is notified, the proposal is marked rejected. Approve and Reject are idempotent (double click, two
  windows): the decision is recorded under the lock before acting, as `decide_proposal` already does.
- The bot settings card explains in one line that Sessions always wait for approval except in «Full
  access».
- Persisted formats: proposals keep the current file and fields; a new field is optional and ignored
  by Swift.

## Out of scope

- Limiting bot reads to enabled projects (Francesco chose to leave it as it is).
- Changing the broad Bash rules inherited from Swift (left as they are).
- I2/English translation of existing screens (T13a). New strings of this round are English.

## Acceptance criteria

1. `decide` table test: `StartSession` is `Propose` in Ask, Accept edits, Approve for me; `Allow` in Full
   access; `Deny` when the project is not enabled.
2. Integration test with the fake bot (fake Claude calling `cortex_start_session` through the MCP relay)
   in «Accept edits»: no worktree is created and no agent process is spawned (count processes and
   `git worktree list` of the `/tmp` repo); one `botProposal` Attention appears with Approve/Reject.
3. Approve → exactly one Session and one worktree, `RunningItem.started_by = Bot{id}` with the bot name
   in `startedByName`. Reject → nothing created, proposal `rejected`, bot notified. Double Approve →
   still one Session (concurrency test with two threads).
4. Duplicate pending proposals are not created for identical calls.
5. Starter audit test: every start path yields the expected `Starter` and a resolved name.
6. UI tests (vitest): Running list lines 1–3 for user / bot / chat / pipeline / schedule items; no
   «X · X» repetition; clicking line 2 navigates to the source; badge tooltip text; grouping counts.
7. Attention UI test: the bot Session proposal shows Approve and Reject, and each calls the right IPC.
8. Smoke `CORTEX_SMOKE=bot-session-proposal` (`scripts/smoke-t12.sh`, data in `/tmp`, fake Claude):
   prints `{"smoke":"ok","proposal":true,"worktreesBefore":0,"approved":true,"worktreesAfter":1,"startedBy":"bot","startedByName":"<name>"}`
   and exits 0.
9. All smokes T0–T11 stay green; standard verification green.

## Release and processes

Do not close or touch Francesco's processes or any running Cortex/Cortex Tauri/Release instance (he may
have the Release open on real data). Never use the real data folder. No real `claude`.
