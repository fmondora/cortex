# T33: Chat mode Full, terminal-equivalent tools (I33)

*Implementation spec, rev. 1, 12 Dec 2026. Common rules: `00-regole-comuni.md`. Source: `docs/improvements.md` I33.
One round: **T33a**.*

## Goal

An area chat can run with the same tools as a `claude` typed in a terminal, when the user chooses it, and the agent
always knows which mode it is in, so it can explain a missing tool.

## 0. Decisions

1. **`ChatMode::Full`** («Full», on disk `"full"`). Argv: no `--tools`, `--allowedTools`, `--disallowedTools`,
   no `--permission-mode`: every built-in tool (Bash included), the user's settings and MCP servers, as in a
   terminal. `--setting-sources user` always (even with «Area: settings loaded»): a headless turn has no
   workspace-trust prompt and no mode is forced, so a repo's own hooks, allow rules, `defaultMode` and
   `.mcp.json` must never govern it. The chat's Bash, MCP and area-settings choices are not passed.
2. **Terminal-equivalent, headless.** A chat turn is `claude -p`: a tool that needs permission and is not allowed
   by the user's settings (`permissions.allow`, `defaultMode`) is refused, never asked. Full denials get one
   explanation (no «Allow» button: chat rules do not apply in Full) naming the tool and the two ways out: allow it
   in the Claude Code settings, or «Continue in terminal». Attachments: `--add-dir` only.
3. **Never the default.** Settings › Chat cannot pick Full; `defaultMode: "full"` in `agents.json` reads as Read.
   A new chat is never Full (`create_chat` refuses it): Full is picked in an open chat's mode menu.
4. **Main folder: one confirmation per area**, kept in `<data>/chat-full-mode.json` (new Tauri-only file,
   `{ "version": 1, "areas": { "<AREA-UUID>": "<ISO date>" } }`; Swift does not know it). Revocable from the
   area's sidebar («Full in main folder · Revoke»). A worktree needs no confirmation (as Edit).
5. **No silent downgrade.** Every place where Cortex lowers a chat's mode writes one system line in the chat:
   `Mode <from> → <to>: <reason>.` (new chat in the main folder, terminal-linked chat, folder change, Full on the
   main folder without the area's confirmation, a bot chat read as Full). The busy-folder line stays as it is.
6. **Mode line.** Every area chat turn appends `--append-system-prompt "Cortex chat, mode …"` (one line, see
   `runner::mode_line`). `runner::arguments` stays byte-identical for Read, Plan, Edit; the line is added after.
7. **Terminal.** A terminal bound to a Full chat starts like a plain terminal `claude` (no mode, no tool flags).
   Full is not offered by the terminal's own mode menu; an unbound terminal record read as Full starts in Read.
8. **Persistence.** Swift's `ChatMode` decoding is `try?` → `.readOnly`; Rust's `lenient` reads an unknown value
   as Read. So older readers see a Full chat as Read (safe).

## 1. Hard rules

- Full is set only by `set_chat_mode` (the chat's mode menu), or by `set_terminal_mode` for a bound chat (a UI
  command; the terminal menu does not list Full, the backend accepts it only through the chat's `set_mode`).
- No `cortex_*` tool, bot, proposal, handoff, pipeline or Session prompt can set or request Full (T33b: except
  `cortex_set_chat_full` for a bot in «Full access», below): none of them calls `set_mode`; `create` refuses Full;
  a bot store refuses Full in `set_mode` and downgrades a Full read from disk at the next turn (T33b: unless its
  own bot set it and still holds it). A bot drives a Full chat (`cortex_send_to_chat`) only with a proposal unless it has
  «Full access» (`chat_writes_main`). Ask chats and the Cortex chat keep their fixed tools.
- Full never adds `--permission-mode auto` or `bypassPermissions`: it only stops forcing a mode.

## 2. Acceptance

- Rust, argv per mode (Read, Plan, Edit, Full) × (worktree, main): Full has none of the three tool flags, no
  `--permission-mode`, `--setting-sources user` always; Read/Plan/Edit equal to the T32 argv (literal tests).
- Rust: Full on main → `Conflict` without confirmation; with it → Full, the area remembered (new store reads the
  file); a second chat of the area goes Full with no confirmation; revoke → asks again, and every Full chat on
  main turns Read at once with its line and its running terminal stops (a file saying Full without
  confirmation: at its next turn).
- Rust: each downgrade path writes exactly one `Mode … → …:` line.
- Rust: the mode line is in every area turn's argv for each mode, absent from bot, Ask and Cortex turns.
- Rust: `set_mode(Full)` in a bot store fails; a bot chat file with `"full"` runs as Read with its line;
  `"auto"`, `"bypassPermissions"`, `42` read as Read; `defaultMode: "full"` reads as Read; `create` with Full fails.
- Rust: a Full denial's suggestion is an explanation, never a rule; `allow_denied` with a rule in Full is refused.
- Vitest: the mode menu lists Full; picking it on main shows the confirmation; the footer and the chat list show
  «Full»; Settings › Chat does not list Full; the area row revokes.
- Hand check (Francesco, his window): a Full chat on his repo runs a project CLI and `gws auth status`.

## T33b: bots in «Full access» can set Full (12 Dec 2026, supersedes §1's «no bot» for these two cases)

1. **Tool `cortex_set_chat_full { projectID?, chatID? }`** (new, not an extension of `cortex_send_to_chat`: a mode
   change has its own checks and must not ride on a message). Only «Full access»; any other mode is refused naming
   it. With `projectID`: an area chat of an enabled area. Without: the bot's own chat (the turn's, or `chatID`).
2. **Never** an Ask chat, the Cortex chat, another bot's chat. On a main folder the bot never confirms: Full only if
   the user already confirmed the area (`chat-full-mode.json`); otherwise the chat keeps its mode, shows one line
   («“<bot>” asked for Full: …»), and the tool returns that reason. A worktree needs no confirmation (as T33).
   The user's Revoke lowers a bot's Full on the main folder like the user's own (at once, with its line, its
   running terminal stopped, «set by» cleared), and the bot is refused again until the user confirms again.
   A bot's Full on an area chat is a T33 Full turn: `--setting-sources user` too.
3. **Visible.** The chat file gets `modeSetBy: { botID, name }` (optional; older readers ignore it; unreadable →
   an unknown bot, never the user's); footer «Full · set by <bot>»; per change one line «Mode X → Full: set by
   “<bot>” (Full access).» and an entry in the bot's log. Copies keep it; the user's own mode choice clears it.
4. **Rechecked before every turn** (`bots::mcp::full_by_bot`): lowered from «Full access», paused, archived,
   deleted, area disabled → «Mode Full → Read: set by “<bot>”, but …». A terminal bound to it starts in Read.
5. **The bot's own Full turn** (Claude Code bots): no `--tools`, `--allowedTools`, `--disallowedTools`,
   `--permission-mode`; kept: `--setting-sources user` (never settings from the bot's folder), system prompt (+ a
   Full note), cwd = its folder, `--add-dir` = its areas, its MCP servers only (`--strict-mcp-config`) and
   `--settings <turn file>`: allow `mcp__cortex` + granted tools; deny Edit/Write on its control files (`bot.json`,
   `SOUL.md`, `MEMORY.md`, `istruzioni/`, `registro/`, `chats/`, `.claude/`, …), every area folder and Cortex's data
   (`<data>/*.json`, `conversations/`, `.run/`, other bots); a `bot.json` changed outside Cortex is put back.
6. **Reach gained:** the built-in tools the user's settings allow (Bash, Edit, Write, web) and their `defaultMode`;
   writes in its own folder, except its control files. Areas stay read-only for Edit/Write. **Caveat:** Bash, if
   the user's settings allow it, is not confined by path (as in T33): it can write areas and control files, read
   the turn's environment (granted MCP secrets) and `<data>/.run/`. Give «Full access» only to a bot you would
   trust with your terminal. Tests: `src-tauri/tests/t33b_bot_full.rs`, `src/test/t33b.test.tsx`.
