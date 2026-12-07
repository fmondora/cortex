# Tauri round T17: rename «Projects» to «Areas» in the UI (and bot-facing concept names)

You are on the `tauri` branch of the repo `~/wip/personal/cortex`. Rounds T0–T16a are done (see `tauri/README.md` and `git log`; the code is entirely in English). T16b is on hold: do not implement it. Implement round **T17**.

Read first, in full:
1. `docs/impl/00-regole-comuni.md` (the «Language» section: everything you write is in English). You may add one line there: the user-facing name is Area; identifiers stay `project`.
2. `docs/impl/T17-areas.md` (this round).
3. `tauri/src/ui/labels.ts`, `tauri/src/ui/italian.ts`, `tauri/src/ui/navCheck.ts`, the files the spec lists (`shell/Rail.tsx`, `Sidebar2.tsx`, `MainPane.tsx`, `bots/AllBots.tsx`, `BotSidebar.tsx`, `chat/Messages.tsx`, `ChatList.tsx`, `sessions/`, `pipelines/PipelinePane.tsx`, `shell/TempDataBanner.tsx`, `src-tauri/src/bots/{runner,mcp,store,mod}.rs`), `tauri/README.md`, `scripts/smoke-t13a.sh`, `scripts/check-english.sh`. Grep for `\b[Pp]rojects?\b` rather than trusting the list. Read-only on `Cortex/`, `prototype-ux/`, `docs/` except the paths the spec allows (`docs/impl/00-regole-comuni.md` one-line note, `docs/improvements.md` one-line glossary note only — do not rewrite I1–I12).

Notes for this round:
- The starting state in the spec has been checked on the code: verify it and proceed, do not re-investigate from scratch.
- If the working tree already has uncommitted changes for this round, they are your own earlier partial work (interrupted by a usage limit): keep them, check what is missing, and continue.
- **Do not close or touch** any running Cortex instance (Francesco's Release on real data, the Cortex Dev Bot from `~/wip/personal/cortex-bot`). Never signal or kill a `cortex-tauri`, `Cortex Tauri.app` or `Cortex Dev Bot.app` process you did not start. Rebuilding the debug binary is fine. To try things: a new instance with `CORTEX_DATA_DIR` in `/tmp` and a fake `HOME`.
- Do not touch the `cortex-bot` worktree or the `bot/*` branches.
- **Zero migration.** Do not rename persisted keys, files, folders, Tauri commands, tool names, parameter names, or `data-testid` values. Francesco's real data must keep working unchanged; tests never read it.
- Commit message: `Cortex Tauri T17: rename Projects to Areas in the UI` plus a body (what changed, and what intentionally stayed `project`).
- Run the smokes one at a time (they share fixed `/tmp` paths).

Rules for this work (they apply to every round):
- Language: Cortex is entirely in English. Everything you write (UI text, user-facing and error strings, identifiers, comments, README, commit message, final summary) is in English. Do NOT rename persisted formats (on-disk keys, file names, JSON fields): compatibility with real data and the Swift app comes first.
- Code only under `tauri/`. Do not modify `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml`, `prototype-ux/`, `docs/` (read-only), unless the round's prompt explicitly allows a `docs/` path.
- **Never launch the real `claude`** (nor any other real agent: codex, qwen, gemini) from the app, tests or smokes: always use the fake CLI (`CORTEX_CLAUDE_BIN` + `FAKE_CLAUDE_SCENARIO` + `FAKE_CLAUDE_LOG`) or fake agents in `/tmp`.
- **Never start the app without `CORTEX_DATA_DIR` in `/tmp/...` or a fake `HOME` in `/tmp/...`.** Never read or write the real `~/Library/Application Support/Cortex` (it is now LIVE with write access enabled), nor `~/.claude/` (projects, settings, plugins), nor global user config files. Do not touch processes you did not start (the user's claude/qwen sessions, the Swift Cortex app, any running Cortex Tauri or Release instance): never signal or kill them.
- Fixtures only in `/tmp` or in tests. Test git repos only in `/tmp`. No sudo, no global installs (project npm/cargo dependencies are fine). Do not read anything under `~/wip/teamsystem` or `second-me`, no vault notes, no keys or tokens (if a value is needed, use `local`). No network in tests.
- New dependencies: only MIT, Apache-2.0, BSD, ISC, Zlib or similar permissive licenses; list them in the summary with their license.
- Do not use background subagents, Playwright, browsers or MCP servers. Work in the foreground.
- Run the **standard verification** of `docs/impl/00-regole-comuni.md`, all existing smokes (`tauri/scripts/smoke-*.sh`, they must stay green, run them with zsh) and the round's new ones (add `tauri/scripts/smoke-tN.sh`, `/tmp` only), and fix until everything is green. Do not edit files under `/tmp/cortex-*.sh` (they belong to the PM). If a criterion cannot be met, explain it in `tauri/README.md`.
- Update `tauri/README.md` (round status, how to try it by hand with isolated data).
- At the end make **one commit** on the `tauri` branch (message in English: what and why). Do not push. Do not commit files in `.cortex-prompts/`. Leave the working tree clean (no stray build artifacts).
- Close with a summary: what works, smoke output, acceptance criteria one by one (ok / not ok and why, with the name of the test proving it), deviations from the spec, new dependencies with license.
