# Tauri round T13b: English code comments and identifiers

You are on the `tauri` branch of the repo `~/wip/personal/cortex`. Rounds T0–T11 are done (see `tauri/README.md` and `git log`). Implement round **T13b**.

Read first, in full:
1. `docs/impl/00-regole-comuni.md` (note the new «Language» section: everything you write is in English).
2. `docs/impl/T13-english.md` (this round).
3. the code under `tauri/src`, `tauri/src-tauri/src`, `tauri/src-tauri/tests`, `tauri/scripts`. Read-only on `Cortex/`, `prototype-ux/`, `docs/`.

Notes for this round:
- The starting state in the spec has been checked on the code: verify it and proceed, do not re-investigate from scratch.
- If the working tree already has uncommitted changes for this round, they are your own earlier partial work (interrupted by a usage limit): keep them, check what is missing, and continue.
- **Do not close or touch** any running Cortex instance: Francesco may have the Release open on the REAL data (write access is enabled). Never kill a `cortex-tauri` or `Cortex Tauri.app` process you did not start. Rebuilding the debug binary is fine. To try things: a new instance with a new `CORTEX_DATA_DIR` in `/tmp` and a fake `HOME`.
- This round is **T13b only** (section «T13b» of the spec): comments, doc comments, identifiers, test names, script messages. No behavior change: test counts must stay equal or grow.
- Persisted and shared names stay (serde rename where you rename a Rust identifier); list them in `tauri/README.md` «Names kept for compatibility».
- Add `tauri/scripts/check-english.sh` and also wrap it as `tauri/scripts/smoke-t13b.sh` so the PM verification runs it.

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
