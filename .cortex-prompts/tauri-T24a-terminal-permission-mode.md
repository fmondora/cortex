# Tauri round T24a: every terminal Claude starts in an explicit permission mode, shown and changeable on the tab (I25)

You are on the `tauri` branch of the repo `~/wip/personal/cortex`. Rounds T0–T23b are done (see `tauri/README.md` and `git log`; the code is entirely in English; the user-facing name is «Area», identifiers stay `project`). T16b is on hold: do not implement it. Implement round **T24a**.

Read first, in full:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T24-terminal-permission-mode.md` (all of it is this round; §0 lists defaults Francesco may still change: follow them as written).
3. `docs/improvements.md` I25 (its «Today» was verified on the code) and the code: `tauri/src-tauri/src/chat_terminal.rs` (`claude_args`, `first_submit`), `tauri/src-tauri/src/terminal/{command,store}.rs` (`build`, `interactive_arguments`, `claude_extra`, `TerminalRecord`), `tauri/src-tauri/src/chat/{model,permissions,store}.rs` (`ChatMode::permission_mode`, `dangerous_arguments`, `create_linked`), `tauri/src-tauri/src/app_settings.rs` (`chat_prefs_from`), `tauri/src/terminal/TerminalPane.tsx`, the Terminal list (`AgentsList.tsx`), the chat composer's mode control, the fake Claude in `tauri/src-tauri/tests/`. Read-only on `Cortex/`, `prototype-ux/`, `docs/`.

Notes for this round:
- **Every Claude terminal launch path** gets exactly one `--permission-mode`: new terminal with no chat, reopen (`--resume`), «Continue in terminal», restart after a mode change. One test per path on the built argv.
- **Default with no chat** = Settings › Chat `defaultMode`; absent or unreadable → Read (`default`). Never `auto` or `bypassPermissions` by default: a table test over every default proves it. `dangerous_arguments` also refuses `--permission-mode auto`.
- **`first_submit`** creates the linked chat in the mode the process was started with.
- **Tab**: label Read / Plan / Edit (same labels as the chat composer, through `labels.ts`), a menu to change it, a confirmation only when the process is running, restart in the same tab with `--resume` (or `--session-id` if unused) and the new mode; a bound chat follows.
- **Persistence**: optional `permissionMode` on the terminal record, additive; a file without it reads unchanged.
- **macOS argv of every other launch is byte-identical**: Shell, Codex, Qwen, Grok, Gemini terminals; chat, bot, Ask and Cortex turns. Existing tests pass without edits; add golden tests for the non-Claude terminals if missing.
- Smoke: `tauri/scripts/smoke-t24a.sh` (`CORTEX_SMOKE=terminal-mode`, `/tmp`, fake Claude), report as in spec §4, `restartMs` ≤ 1,000.
- Update `tauri/README.md` «Chat and terminal»: the rule, and that a `claude` typed in a Shell terminal uses the user's own settings.
- The current state in the spec and in `docs/improvements.md` was read by the PM on the code: verify what you rely on quickly and proceed, do not re-investigate from scratch.
- Each acceptance criterion needs a test or a smoke assertion that **fails without your change**; name it in the report. If a smoke check flakes, make it robust (counts, retries on a condition), do not weaken it.
- If the working tree already has uncommitted changes for this round, they are your own earlier partial work (interrupted by a usage limit): keep them, check what is missing, and continue.
- **Do not close or touch** any running Cortex instance: Francesco has the Release (`Cortex Tauri.app`) open on the REAL data, and the Cortex Dev Bot (`~/wip/personal/cortex-bot`) may be running. Never signal or kill a `cortex-tauri`, `Cortex Tauri.app` or `Cortex Dev Bot.app` process you did not start. Rebuilding the debug binary is fine; do not build the Release bundle; do not install anything in `~/Applications`. To try things: a new instance with `CORTEX_DATA_DIR` in `/tmp` and a fake `HOME`.
- Do not touch the `cortex-bot` worktree, the `bot/*` branches, or `.cortex-prompts/tauri-T16b-knowledge.md`.
- **Zero migration of existing formats**; Francesco's real data must work on first start without manual steps. Tests never read it. Never read `~/.claude/`.
- Keep the «no visible Project» and «no Files section» checks and the Italian checks green. New UI text goes through `labels.ts`.
- Run the smokes one at a time (they share fixed `/tmp` paths).
- Commit messages: `Cortex Tauri T24a: <what>` plus a body (what and why).


Rules for this work (they apply to every round):
- Language: everything you write (UI text, strings, identifiers, comments, README, commit messages, report) is in English. Do NOT rename persisted formats.
- Code only under `tauri/`. `docs/`, `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml`, `prototype-ux/` are read-only.
- **Never launch the real `claude`** (nor codex, qwen, gemini) from the app, tests or smokes: fake CLI only (`CORTEX_CLAUDE_BIN` + `FAKE_CLAUDE_SCENARIO` + `FAKE_CLAUDE_LOG`).
- **Never start the app without `CORTEX_DATA_DIR` in `/tmp/...` or a fake `HOME` in `/tmp/...`.** Never read or write the real `~/Library/Application Support/Cortex`. Do not touch processes you did not start.
- Fixtures only in `/tmp` or in tests. No sudo, no global installs. No keys or tokens. No network in tests.
- New dependencies: only permissive licenses (MIT, Apache-2.0, BSD, ISC, Zlib); list them in the report.
- Do not use background subagents, Playwright, browsers or MCP servers. Work in the foreground.
- **Verify** with the standard verification of `00-regole-comuni.md` (at least `cargo test`, vitest, `tsc`), all existing smokes (zsh, one at a time) and `smoke-t24a.sh`; fix until everything is green.
- **One commit per logical change** on the `tauri` branch. **Do not push.** Do not commit files in `.cortex-prompts/`. Leave the working tree clean.
- Write a short report to `/tmp/cortex-T24a-report.md`: what works, smoke output, each acceptance criterion (ok / not ok, with the test that proves it), deviations, new dependencies with license.
