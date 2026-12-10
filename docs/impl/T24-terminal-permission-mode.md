# T24: Every terminal Claude starts in an explicit permission mode (I25)

*Implementation spec, rev. 1, 10 Dec 2026. Common rules: `00-regole-comuni.md`. Source: `docs/improvements.md` I25
(read it first: its «Today» was verified on the code). Related, not in this round: I26 (one model for terminal and
chat, no spec yet). One round: **T24a**.*

## 0. Decisions (defaults, changeable by Francesco)

1. **Modes offered on a terminal = the chat modes**: Read (`default`), Plan (`plan`), Edit (`acceptEdits`). `auto` and
   `bypassPermissions` are not offered at all in T24a; the per-terminal opt-in I25 allows for them is later, if asked.
2. **Default for a terminal with no chat** = Settings › Chat default mode (`agents.json` `chat.defaultMode`). There is
   no per-area default today and T24a adds none. Missing or unreadable → Read.
3. **The mode is stored** on the terminal record (`terminals/<projectID>.json`), new optional key `permissionMode`
   (absent = rule 2). With a bound chat, the chat's mode is the source of truth and the record follows it.

## 1. Goal

No `claude` that Cortex launches in a terminal falls back to the user's own `permissions.defaultMode`: its argv always
carries `--permission-mode`, the user sees the mode on the terminal tab and can change it there.

## 2. Scope

1. **Argv.** Every Claude terminal launch gets `--permission-mode <mode>`: new terminal with no chat
   (`terminal/command.rs` `build`, today it adds none), reopen of a paused terminal (`--resume`), «Continue in
   terminal» from a chat (`chat_terminal.rs` `claude_args`, unchanged behaviour), restart after a mode change. Flag
   order: after the session flag, before `claude_extra` (`--settings`, `--plugin-dir`).
2. **Link.** `first_submit` (`chat_terminal.rs`) creates the linked chat with the mode the process was started with,
   not the Settings default; chat and process never disagree.
3. **Tab.** The terminal tab (and its row in the Terminal list) shows the mode as a small label (Read / Plan / Edit,
   same labels and colours as the chat composer). Clicking it opens a menu with the three modes. Choosing another
   mode: if the process is running, confirm «Restart Claude in Plan mode? A turn in progress is interrupted.»; then
   stop the process and start it again with `--resume <session>` (or `--session-id` if the session was never used)
   and the new mode, in the same tab. A bound chat's mode changes with it.
4. **Guard.** `dangerous_arguments` (`chat/permissions.rs`) also rejects `--permission-mode auto` (it already rejects
   `bypassPermissions`). A refused argv does not start, and shows the reason in the tab.
5. **README** (`tauri/README.md`, «Chat and terminal»): the rule above, and that a `claude` typed by hand in a Shell
   terminal is outside Cortex's control and uses the user's own settings.

## 3. Out of scope

- I26 (titles, icons, one list per kind). Any change to Shell, Codex, Qwen, Grok or Gemini terminals.
- A hint inside Shell terminals. Per-area default mode. `auto`/`bypassPermissions` as a choice.
- Chat turns, bot turns, Ask and Cortex turns (their argv is already explicit and stays byte-identical).

## 4. Acceptance criteria

- Rust, on the built argv: a terminal with no chat for each value of `chat.defaultMode` (`readOnly`, `plan`, `edit`)
  and with the key absent or the file corrupt (→ `default`); a bound chat in each mode; a reopened terminal; the
  restart after a mode change. Each contains exactly one `--permission-mode` with the expected value.
- Rust: no default path yields `auto` or `bypassPermissions` (table test over every default above); the guard refuses
  `--permission-mode auto` and `--permission-mode bypassPermissions`.
- Rust: after `first_submit`, the linked chat's mode equals the mode in the process argv, also when the tab mode was
  changed before the first Enter.
- Rust: golden argv for Shell and every other agent terminal unchanged; existing chat/bot/Ask argv tests untouched.
- Rust: a `terminals/<projectID>.json` without `permissionMode` reads; one with it round-trips; unknown keys kept.
- Vitest: the tab label for each mode, the menu, the confirmation only when the process is running.
- Smoke `tauri/scripts/smoke-t24a.sh` (`CORTEX_SMOKE=terminal-mode`, fake Claude, `/tmp`): new Claude Code terminal
  with no chat → argv has `--permission-mode default`; Enter → linked chat in Read; switch to Plan on the tab → a
  new process with `--resume <id> --permission-mode plan`, chat in Plan; a Shell terminal's argv unchanged.
  Report `{"smoke":"ok","noChatMode":"default","linkedChatMode":"readOnly","restartMode":"plan","restartMs":N}`.
- Hand check (Francesco, real window): a Claude Code terminal in an area starts in the shown mode, not in auto.

## 5. Measurable targets

- 5 of 5 Claude terminal launch paths in §2.1–2.3 carry `--permission-mode` (one test each).
- Mode change to new process spawned: `restartMs` ≤ 1,000 with the fake Claude.
- 0 changed bytes in the argv of non-Claude terminals and of chat/bot/Ask/Cortex turns.

## 6. Hard rules

- macOS argv for every other launch is byte-identical; existing tests pass without edits.
- Zero migration: `permissionMode` is additive and optional; real data works on first start.
- Never launch the real `claude`; fake CLI only (`CORTEX_CLAUDE_BIN`, `FAKE_CLAUDE_SCENARIO`, `FAKE_CLAUDE_LOG`).
- Never read `~/.claude/` (the user's `permissions.defaultMode` is not inspected, only overridden).
