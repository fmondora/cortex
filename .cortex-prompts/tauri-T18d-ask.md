# Tauri round T18d: Ask over knowledge, cortex_search and cortex_read

You are on the `tauri` branch of the repo `~/wip/personal/cortex`. Rounds T0–T17, T18a, T18b, T18c are done (see `tauri/README.md` and `git log`; the code is entirely in English; the user-facing name is «Area», identifiers stay `project`). T16b is on hold: do not implement it. Implement round **T18d**.

Read first, in full:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T18-knowledge.md` (§0, §1 and §5 are this round; the other sections are earlier or later rounds: build on the earlier ones, design so the later ones fit, do not implement them).
3. `docs/improvements.md` (I13) and the code the spec cites, at least `tauri/src-tauri/src/bots/{mcp,runner}.rs`, `tauri/src-tauri/src/chat/`, the T18c index, `tauri/src/chat/`, the Knowledge UI, `tauri/src-tauri/tests/fixtures/fake-claude`. Read-only on `Cortex/`, `prototype-ux/`, `docs/`.

Notes for this round:
- The starting state in the spec was checked on the code: verify it and proceed, do not re-investigate from scratch.
- If the working tree already has uncommitted changes for this round, they are your own earlier partial work (interrupted by a usage limit): keep them, check what is missing, and continue.
- **Do not close or touch** any running Cortex instance: Francesco may have the Release (`Cortex Tauri.app`) open on the REAL data, and the Cortex Dev Bot (`~/wip/personal/cortex-bot`) may be running. Never signal or kill a `cortex-tauri`, `Cortex Tauri.app` or `Cortex Dev Bot.app` process you did not start. Rebuilding the debug binary is fine; do not build the Release bundle. To try things: a new instance with `CORTEX_DATA_DIR` in `/tmp` and a fake `HOME`.
- Do not touch the `cortex-bot` worktree or the `bot/*` branches.
- **Zero migration of existing formats**: only additive files/keys as the spec says; Francesco's real data must work on first start without manual steps. Tests never read it.
- **Never touch the user's macOS Keychain** in tests or smokes (no `security` calls on the login keychain, no reading existing items): use the test secret backend.
- R-1 is an owner decision: bots keep `Read Glob Grep`.
- Keep the «no visible Project» check (`src/ui/areaWords.ts`, `smoke-t17.sh`) and the Italian checks green.
- **Extra small task (owner request, 7 Dec):** «Files» must never appear as a section name again. T18a already maps the `files` pane to «Knowledge» in `PROJECT_PANE_TABS`, `BOT_PANE_TABS` and `SIDEBAR_TABS` (`labels.ts`); keep it that way and add a guard: extend the visible-word check (next to `src/ui/areaWords.ts`, run after every vitest test, and the screen walk of `smoke-t17.sh`) so that a tab, tablist item, rail item, heading or page title whose name is exactly «Files» (or starts with «Files ») fails, with a bite test (plant it and see it fail). Rename the file tree's `aria-label` `T.filesOf` («Files of X») to «Notes and files of X» so nothing visible or announced says «Files» as a section. Mention it in the commit body and README.
- Commit message: `Cortex Tauri T18d: Ask with citations, cortex_search and cortex_read` plus a body (what and why).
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
