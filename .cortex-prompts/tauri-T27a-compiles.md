# Tauri round T27a: Compiles on Windows: `platform/` modules, macOS code moved in unchanged (I28 round 1)

You are on the `tauri` branch of the repo `~/wip/personal/cortex`. Rounds up to T26a are done (see `tauri/README.md` and `git log`). Implement round **T27a** of the Windows port.

Read first, in full:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T27-windows-port.md` (§0–§2 apply to every round; §3 «T27a» is this round; build on the earlier rounds, do not implement the later ones).
3. `docs/improvements.md` I28 (the inventory: files, error counts, APIs), and the code it names. The inventory was measured by the PM on 10 Dec 2026: verify what you rely on quickly, do not re-investigate from scratch.

Notes for this round:
- **Prerequisites.** `git log` must show T26a (the `portability` check in `.cortex/checks.json`, its committed baseline and allowlist) and T25b (the CI push workflow). If either is missing, stop and write that in the report; do not recreate them.
- **Pure refactor.** Create `tauri/src-tauri/src/platform/{mod,process,fs_safety,paths}.rs`. MOVE today's Unix/macOS code into them unchanged: same syscalls in the same order, same error text, same timeouts, byte-identical argv for every spawned process. `process_group.rs` folds into `platform::process`. Every file in I28's inventory (the 19 with compile errors and the 7 that compile but are macOS-only) calls the module instead of `libc`, `std::os::unix`, `PermissionsExt`, `OpenOptionsExt`, `process_group`, `waitid`, `flock`, `getpwuid_r`.
- **Small public API** per spec §2.1; `mod.rs` re-exports and defines `PlatformError::NotSupported`. The Windows side may return `NotSupported` («not supported yet on Windows»): no Windows behaviour in this round.
- **No `cfg` outside `platform/`**, except `Cargo.toml` and tests. Grep for it before committing.
- `Cargo.toml`: `libc` → `[target.'cfg(unix)'.dependencies]`; `windows-sys` → `[target.'cfg(windows)'.dependencies]` with only the features used. `tauri/src-tauri/icons/icon.ico` generated from the existing icons (`npx tauri icon` or equivalent, no new runtime dependency); `tauri.conf.json` touched only if the Windows build needs it, macOS bundle unchanged.
- **Tests**: existing tests keep their assertions; a test that cannot compile on Windows gets `#[cfg(unix)]`, nothing else. Unit tests of the moved code move with it.
- **CI**: add a `windows-latest` job to the T25b push workflow: `cargo check --all-targets` and vitest required; `cargo test` runs with `continue-on-error: true` (made required in T27d). The job runs only when Francesco pushes.
- **Ratchet**: lower T26a's Windows error baseline to 0 and shrink its allowlist to `platform/` (plus tests).
- `tauri/README.md`: a «Windows» section: what compiles, every Windows function that returns `NotSupported`, the verification limit (compiled, not run).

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

Commits: **one commit per logical change** on the current branch (message in English: what and why, prefix `Cortex Tauri T27a:`). Do not push. Do not commit files in `.cortex-prompts/`. Leave the working tree clean.

Report: write a short report to `/tmp/cortex-T27a-report.md` (≤ 60 lines): commits (hash + subject), Windows error count before/after (`check` and `check --tests`), the six verification results, each acceptance criterion of spec §3 ok / not ok (with the test name) and whether it is «compiled, not run», new dependencies with license, known gaps added to the README. Reply in chat with the report path and the before/after error counts only.
