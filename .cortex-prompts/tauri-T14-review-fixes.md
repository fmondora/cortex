# Tauri round T14: fixes from the critical review

You are on the `tauri` branch of the repo `~/wip/personal/cortex`. Rounds T0–T11 are done (see `tauri/README.md` and `git log`). Implement round **T14**.

Read first, in full:
1. `docs/impl/00-regole-comuni.md` (note the new «Language» section: everything you write is in English).
2. `docs/impl/T14-critical-review.md` (this round).
3. `docs/impl/T14-review.md` (the reviewer's findings: read-only) and the code each finding cites.

Notes for this round:
- The starting state in the spec has been checked on the code: verify it and proceed, do not re-investigate from scratch.
- If the working tree already has uncommitted changes for this round, they are your own earlier partial work (interrupted by a usage limit): keep them, check what is missing, and continue.
- **Do not close or touch** any running Cortex instance: Francesco may have the Release open on the REAL data (write access is enabled). Never kill a `cortex-tauri` or `Cortex Tauri.app` process you did not start. Rebuilding the debug binary is fine. To try things: a new instance with a new `CORTEX_DATA_DIR` in `/tmp` and a fake `HOME`.
- Fix every **high** and **medium** finding, each with a regression test that fails before the fix. Low ones: fix if trivial, else list them in `tauri/README.md` «Known».
- Write the outcome per finding in `tauri/README.md` section «T14 review outcome».
- No persisted format change.
- **Owner decisions that override the review (6 Dec 2026, Francesco):** (1) finding **R-1** (bot turns can read any file) is **NOT to be fixed**: he chose to leave bot reads as they are. Do not add path-limited `Read` grants, deny rules or any change to `BOT_TOOLS` / `--allowedTools` / `--disallowedTools` of bot turns. If your working tree already contains R-1 changes (for example `bot_allowed_tools`, `bot_disallowed_tools` and their tests in `bots/runner.rs`, `bot_host.rs`, `tests/bots.rs`), **revert exactly those**, keep every other fix. (2) Do not tighten the broad Bash rules inherited from Swift. In `tauri/README.md` «T14 review outcome» list R-1 as «not fixed: owner decision of 6 Dec 2026, bot reads stay as they are» and mention the risk as a known item. All other high and medium findings (R-2…R-6) are fixed with tests as described above.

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
