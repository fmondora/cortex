# T5: bot as a folder

*Implementation spec, rev. 1, 5 Dec 2026. Common rules: `00-regole-comuni.md`. Content: `../spec-bot-v1.md` rev. 2 (§6–§10) + prototype (plan §5.6). Starts only with Francesco's ok after T1–T4.*

## Goal

Bots that see every project and act only on the enabled ones, each **a folder that opens like a project** (same bar 2: Files, Agents, Chat + Enabled projects + Bot settings), guided creation, maintenance, memory with a switch, timed triggers, tasks between bots, scale to 50.

## Out of scope

Pipelines (T7). Platforms other than Claude for **running** the bot's turns: they can be chosen and saved, but they run only if the adapter is verified (table §6.3 of the bot spec); the others stay «to be verified» and disabled in the UI.

## Data

Folder: **`<data>/bots/<slug>/`** (*default, changeable*: in the prototype it was `~/Cortex/bots/`; keeping it in the data folder makes it isolatable with `CORTEX_DATA_DIR`). Inside: `SOUL.md`, `MEMORY.md`, `bot.json` (bot spec §6.1 schema extended with `group`, `pinned`, `paused`, `archived`, `memoryMode: "propose" | "auto"`, `disturb: "all" | "urgent" | "digest"`, `dailyBudget: { runs }`, `themeId?`, `triggers: { chat: bool, schedules: [...] }`), `istruzioni/*.md`, `registro/<data>-<runId>.md`, `chats/<chatID>.json` (T1 chat format), `.history/SOUL/<n>.md` (local history of SOUL.md). Per project: `maxConcurrentBots` in a new Tauri file `project-settings.json` (not in `projects.json`, which belongs to Swift).

## Rust

- `bots/store.rs`: list, create (from a template or from a description → SOUL draft), duplicate (`<slug>-copia`, without memory or log), archive/restore, delete (folder to the macOS Trash, not `rm`), pause.
- `bots/runner.rs`: a turn = a non-interactive process with cwd `bots/<slug>/`, SOUL + MEMORY + a state summary, `--mcp-config` with the internal **`cortex_*`** server (stdio, started for that turn only), read-only tools on the projects. Budget and per-project queue applied before starting.
- `bots/mcp.rs`: `cortex_list_projects`, `cortex_project_status`, `cortex_read_chat`, `cortex_read_session_diff`, `cortex_start_session`, `cortex_open_terminal`, `cortex_send_to_chat`, `cortex_propose`, `cortex_handoff`, `cortex_task_reply`, `cortex_remember`. Every call checks the enabled project and the mode (table §6.2).
- `bots/schedule.rs`: timed triggers with a timer (no polling), recovery of the triggers missed while asleep as in spec §8.
- `bots/memory.rs`: `cortex_remember` → in «propose» a pending entry + a `memoryPending` Attention; in «auto» the entry is written, with Undo. **Default «proposes and I approve»** (*changeable*). Compaction proposed beyond 20 KB.
- `bots/soul.rs`: change proposal from the chat («from now on…») as a diff; Apply creates a version in `.history`.
- `tasks/`: tasks between bots (spec §7), `tasks/<taskID>.json`.

## Frontend

Bar 1: Bots section with round icons (pinned, at work, looking for you), «All bots (N)» (search, group/project/state filters, pin, «idle for 3 weeks: archive?»), «+ New bot» (the prototype's step sheet). The bot's bar 2 = reused project components. Bot settings = a form on `bot.json` + the raw file. Enabled projects: checkboxes synced with the Bots section of the project's bar 2. Queue «Concurrent bots: N of [– M +] · queued: K». Theme per bot folder.

## Acceptance criteria

1. Mode × action matrix (spec §6.2) as a test of the `cortex_*` server with the fake CLI: every action outside an enabled project or beyond the mode is refused or becomes an Attention.
2. Bot turn: arguments, cwd, MCP config, read-only tools (log of the fake).
3. Memory in both modes; SOUL with history and Restore; duplicate/archive/delete (Trash).
4. Timed triggers with a fake clock; budget and per-project queue.
5. 50 fixture bots: «All bots» filters and searches in < 50 ms; bar 1 shows only pinned/active/looking for you.
6. Smoke `CORTEX_SMOKE=bot`: creates a bot from a template, enables it on a fixture project, runs a turn with the fake, checks the log and the Attention.

## Risks

Security of the internal MCP server (stdio only, for the turn only). Noisy bots: «how much may it disturb you», Attention dedupe. Unverified platforms.
