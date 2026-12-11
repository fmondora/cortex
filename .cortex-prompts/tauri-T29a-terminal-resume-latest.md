# Tauri round T29a: a Claude terminal follows its live session and reopens on the latest conversation (I30)

You are on the `tauri` branch of the repo `~/wip/personal/cortex`. Rounds T0–T28a are done (see `tauri/README.md` and `git log`; the code is entirely in English; the user-facing name is «Area», identifiers stay `project`). T16b is on hold: do not implement it. Implement round **T29a**.

Read first, in full:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T29-terminal-resume-latest-session.md` (all of it is this round; §0 lists defaults Francesco may still change: follow them as written).
3. `docs/improvements.md` I30 (its «Today» was verified on the code; the points marked *inference* were not) and the code: `tauri/src-tauri/src/claude_session/{hooks,owner}.rs` (`settings_value`, `parse_line`, `of_session`, `turn_messages`), `tauri/src-tauri/src/terminal/{model,command,store}.rs` (`TerminalRecord`, `claude_launch`, `interactive_arguments`, `check_hooks`, `relink`, the launch path around the owner claim and the `--settings` file), `tauri/src-tauri/src/chat_terminal.rs` (`continue_in_terminal`, `exited`, `first_submit`), `tauri/src-tauri/src/chat/store.rs` (`close_span`, `ensure_session_id`, the turn's `session_id`/`resume`), the fake Claude and `tauri/scripts/smoke-t10a.sh` (how a fake writes hook lines). Read-only on `Cortex/`, `prototype-ux/`, `docs/`.

Notes for this round:
- **Start by confirming the cause** with a failing test: a terminal record, fake hook lines with a new id after a `clear`, reopen → today the argv still has the old id. That test must pass at the end.
- **The id follows live, not at exit only**: the turns file is deleted at every launch and on exit, so the record must be updated while the process runs (`check_hooks`) and once more on exit before the file is removed.
- **Promotion on content** (spec §0.1): the runtime's id moves at once, the record's resume target only when the new conversation has a prompt or a reply. Never read `~/.claude/` to check for session files.
- **Fallback** (spec §0.2): one retry with the previous id; never `--continue`. Test it with a fake Claude that fails the first `--resume`.
- **A bound chat follows** in the same step (id and `session_started`); the span's turns cover every id the terminal had.
- **Persistence**: optional `claudeSessionHistory` on the terminal record, additive; a file without it reads unchanged; unknown keys kept.
- **macOS argv of every other launch is byte-identical** (Shell, Codex, Qwen, Grok, Gemini terminals; chat, bot, Ask and Cortex turns). The only existing test you may update is the «four hooks» settings test (now five).
- Smoke: `tauri/scripts/smoke-t29a.sh` (`CORTEX_SMOKE=terminal-resume-latest`, `/tmp`, fake Claude, short idle limit in the fixture settings), report as in spec §4.
- Update `tauri/README.md` «Chat and terminal»: the terminal follows `/clear` and `/resume`.
- The current state in the spec and in `docs/improvements.md` was read by the PM on the code: verify what you rely on quickly and proceed, do not re-investigate from scratch.
- Each acceptance criterion needs a test or a smoke assertion that **fails without your change**; name it in the report. If a smoke check flakes, make it robust (counts, retries on a condition), do not weaken it.
- If the working tree already has uncommitted changes for this round, they are your own earlier partial work (interrupted by a usage limit): keep them, check what is missing, and continue.
- **Do not close or touch** any running Cortex instance: Francesco has the Release (`Cortex Tauri.app`) open on the REAL data, and the Cortex Dev Bot (`~/wip/personal/cortex-bot`) may be running. Never signal or kill a `cortex-tauri`, `Cortex Tauri.app` or `Cortex Dev Bot.app` process you did not start. Rebuilding the debug binary is fine; do not build the Release bundle; do not install anything in `~/Applications`. To try things: a new instance with `CORTEX_DATA_DIR` in `/tmp` and a fake `HOME`.
- Do not touch the `cortex-bot` worktree, the `bot/*` branches, or `.cortex-prompts/tauri-T16b-knowledge.md`.
- **Zero migration of existing formats**; Francesco's real data must work on first start without manual steps. Tests never read it. Never read `~/.claude/`.
- Keep the «no visible Project» and «no Files section» checks and the Italian checks green. New UI text (the fallback reason in the tab) goes through `labels.ts`.
- Run the smokes one at a time (they share fixed `/tmp` paths).
- Commit messages: `Cortex Tauri T29a: <what>` plus a body (what and why).


Rules for this work (they apply to every round):
- Language: everything you write (UI text, strings, identifiers, comments, README, commit messages, report) is in English. Do NOT rename persisted formats.
- Code only under `tauri/`. `docs/`, `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml`, `prototype-ux/` are read-only.
- **Never launch the real `claude`** (nor codex, qwen, gemini) from the app, tests or smokes: fake CLI only (`CORTEX_CLAUDE_BIN` + `FAKE_CLAUDE_SCENARIO` + `FAKE_CLAUDE_LOG`).
- **Never start the app without `CORTEX_DATA_DIR` in `/tmp/...` or a fake `HOME` in `/tmp/...`.** Never read or write the real `~/Library/Application Support/Cortex`. Do not touch processes you did not start.
- Fixtures only in `/tmp` or in tests. No sudo, no global installs. No keys or tokens. No network in tests.
- New dependencies: only permissive licenses (MIT, Apache-2.0, BSD, ISC, Zlib); list them in the report.
- Do not use background subagents, Playwright, browsers or MCP servers. Work in the foreground.
- **Verify** with the standard verification of `00-regole-comuni.md` (at least `cargo test`, vitest, `tsc`), all existing smokes (zsh, one at a time) and `smoke-t29a.sh`; fix until everything is green.
- **One commit per logical change** on the `tauri` branch. **Do not push.** Do not commit files in `.cortex-prompts/`. Leave the working tree clean.
- Write a short report to `/tmp/cortex-T29a-report.md`: what works, smoke output, each acceptance criterion (ok / not ok, with the test that proves it), deviations, new dependencies with license.
