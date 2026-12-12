# T33: Chat mode Full, terminal-equivalent tools (I33)

*Implementation spec, rev. 1, 12 Dec 2026. Common rules: `00-regole-comuni.md`. Source: `docs/improvements.md` I33.
One round: **T33a**.*

## Goal

An area chat can run with the same tools as a `claude` typed in a terminal, when the user chooses it, and the agent
always knows which mode it is in, so it can explain a missing tool.

## 0. Decisions

1. **`ChatMode::Full`** («Full», on disk `"full"`). Argv: no `--tools`, `--allowedTools`, `--disallowedTools`,
   no `--permission-mode` and no `--setting-sources`: Claude Code loads the user, project and local settings and
   the user's MCP servers exactly as in a terminal. The chat's extra permissions (Bash, MCP rules) are not passed.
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
- No `cortex_*` tool, bot, proposal, handoff, pipeline or Session prompt can set or request Full: none of them
  calls `set_mode`; `create` refuses Full; a bot store refuses Full in `set_mode` and downgrades a Full read from
  disk at the next turn. A bot drives a Full chat (`cortex_send_to_chat`) only with a proposal unless it has
  «Full access» (`chat_writes_main`). Ask chats and the Cortex chat keep their fixed tools.
- Full never adds `--permission-mode auto` or `bypassPermissions`: it only stops forcing a mode.

## 2. Acceptance

- Rust, argv per mode (Read, Plan, Edit, Full) × (worktree, main): Full has none of the three tool flags, no
  `--permission-mode`, no `--setting-sources`; Read/Plan/Edit equal to the T32 argv (literal expectations).
- Rust: Full on main → `Conflict` without confirmation; with it → Full, the area remembered (new store reads the
  file); a second chat of the area goes Full with no confirmation; revoke → asks again, and every Full chat on
  main turns Read at once with its line (a file saying Full without confirmation: at its next turn).
- Rust: each downgrade path writes exactly one `Mode … → …:` line.
- Rust: the mode line is in every area turn's argv for each mode, absent from bot, Ask and Cortex turns.
- Rust: `set_mode(Full)` in a bot store fails; a bot chat file with `"full"` runs as Read with its line;
  `"auto"`, `"bypassPermissions"`, `42` read as Read; `defaultMode: "full"` reads as Read; `create` with Full fails.
- Rust: a Full denial's suggestion is an explanation, never a rule; `allow_denied` with a rule in Full is refused.
- Vitest: the mode menu lists Full; picking it on main shows the confirmation; the footer and the chat list show
  «Full»; Settings › Chat does not list Full; the area row revokes.
- Hand check (Francesco, his window): a Full chat on his repo runs a project CLI and `gws auth status`.
