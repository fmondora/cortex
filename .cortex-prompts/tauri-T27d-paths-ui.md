# Tauri round T27d: Paths, data dir, single instance, Recycle Bin, menu and shortcuts on Windows (I28 round 4)

You are on the `tauri` branch of the repo `~/wip/personal/cortex`. Rounds up to T26a are done (see `tauri/README.md` and `git log`). Implement round **T27d** of the Windows port.

Read first, in full:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T27-windows-port.md` (§0–§2 apply to every round; §3 «T27d» is this round; build on the earlier rounds, do not implement the later ones).
3. `docs/improvements.md` I28 (the inventory: files, error counts, APIs), and the code it names. The inventory was measured by the PM on 10 Dec 2026: verify what you rely on quickly, do not re-investigate from scratch.

Notes for this round:
- Builds on T27a–T27c: all platform code is in `tauri/src-tauri/src/platform/`. Keep it there; no `cfg` outside it (except `Cargo.toml` and tests).
- **`platform::paths` on Windows**: home from `USERPROFILE` (fallback: the Profile known folder); data dir `%APPDATA%\Cortex` (`CORTEX_DATA_DIR` still wins; **no** compatibility with the Swift app's format on Windows); writability check without `access(W_OK)`; single instance with a named mutex scoped to the data dir, or `LockFileEx` on a lock file in it (pick one, say why in the README); deleted bots go to the Recycle Bin (`IFileOperation` or `SHFileOperationW` with `FOF_ALLOWUNDO`), not deleted.
- `instance.rs`, `data_dir.rs`, `bots/store.rs` (`trash_dir`) call the module only.
- **Menu**: `menu.rs` keeps its macOS branches inside `platform` or behind a single helper; on Windows a window menu bar with **Ctrl** accelerators.
- **Frontend**: one helper for the modifier (`metaKey` on macOS, `ctrlKey` on Windows) and its label (`⌘` / `Ctrl+`), one helper for path splitting and joining (`/` and `\`). The platform comes from Tauri once at start-up. Every hit of I28's grep (127 lines in 35 files of `tauri/src/`, tests excluded) goes through them. macOS UI text unchanged.
- **Tests**: vitest for both helpers with a mocked platform (both values); tests gated `#[cfg(unix)]` get a `#[cfg(windows)]` twin where behaviour matters: process cleanup, no-follow, private folders, data dir, single instance, trash. List in the report which `cfg(unix)` tests have no twin and why.
- **CI**: the `windows-latest` job's `cargo test` step becomes required (remove `continue-on-error`).
- README «Windows»: the final table of guarantees (met / gap / parked), the out-of-scope list (installer, signing, updater, publishing), and «compiled, not run» on everything until Francesco pushes and the job is green.

Verification limit (say it in the report): from the Mac only Windows **compilation** is proven. Windows tests and runtime run only in the `windows-latest` CI job, after Francesco pushes. Every Windows behaviour is «compiled, not run» until then.

Rules for this work:
- Language: everything you write is in English. Do NOT rename persisted formats (on-disk keys, file names, JSON fields).
- Code only under `tauri/` (plus the CI workflow and `.cortex/checks.json` files T25b/T26a introduced). Do not modify `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml`, `prototype-ux/`, `docs/` (read-only). Do not touch `.cortex-prompts/tauri-T16b-knowledge.md`.
- **No behaviour change on macOS.** Same syscalls, same error text, byte-identical argv. Existing tests keep their assertions: they may move to another file or gain `#[cfg(unix)]`, nothing else. If an existing test must change, stop and explain in the report.
- **Never launch the real `claude`** (nor codex, qwen, gemini): fake CLIs only (`CORTEX_CLAUDE_BIN` + `FAKE_CLAUDE_*`).
- **Never start the app without `CORTEX_DATA_DIR` in `/tmp/...`** or a fake `HOME` in `/tmp/...`. Never read or write the real `~/Library/Application Support/Cortex`, `~/.claude/`, or the user's Keychain (use the test secret backend).
- **Do not close or touch** any running Cortex instance (`cortex-tauri`, `Cortex Tauri.app`, `Cortex Dev Bot.app`) or any process you did not start. Do not build the Release bundle; do not install anything.
- New dependencies: only MIT, Apache-2.0, BSD, ISC, Zlib or similar; list them in the report with their license and add a README line. No sudo, no global installs (`rustup target add x86_64-pc-windows-msvc` is allowed if missing).
- Do not use background subagents, Playwright, browsers or MCP servers. Work in the foreground.
- If the working tree already has uncommitted changes for this round, they are your own earlier partial work: keep them, check what is missing, continue.
- Run the smokes one at a time (they share fixed `/tmp` paths). Do not edit `/tmp/cortex-*.sh`.

Before committing, verify (all green, numbers in the report):
1. `cargo test --manifest-path tauri/src-tauri/Cargo.toml`
2. `npm --prefix tauri run test` (vitest)
3. `npx --prefix tauri tsc --noEmit -p tauri`
4. every `tauri/scripts/smoke-*.sh` that exercises code you changed (with zsh), unchanged and green
5. the `portability` check of `.cortex/checks.json` (T26a)
6. `cargo check --target x86_64-pc-windows-msvc` and `cargo check --tests --target x86_64-pc-windows-msvc` for `tauri/src-tauri`, the same way the `portability` check runs them: count distinct errors **before you start** and **after**

Commits: **one commit per logical change** on the current branch (message in English: what and why, prefix `Cortex Tauri T27d:`). Do not push. Do not commit files in `.cortex-prompts/`. Leave the working tree clean.

Report: write a short report to `/tmp/cortex-T27d-report.md` (≤ 60 lines): commits (hash + subject), Windows error count before/after (`check` and `check --tests`), the six verification results, each acceptance criterion of spec §3 ok / not ok (with the test name) and whether it is «compiled, not run», new dependencies with license, known gaps added to the README. Reply in chat with the report path and the before/after error counts only.
