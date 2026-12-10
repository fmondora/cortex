# Tauri round T27b: Processes and terminals on Windows: Job Objects, ConPTY, agent CLI discovery (I28 round 2)

You are on the `tauri` branch of the repo `~/wip/personal/cortex`. Rounds up to T26a are done (see `tauri/README.md` and `git log`). Implement round **T27b** of the Windows port.

Read first, in full:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T27-windows-port.md` (§0–§2 apply to every round; §3 «T27b» is this round; build on the earlier rounds, do not implement the later ones).
3. `docs/improvements.md` I28 (the inventory: files, error counts, APIs), and the code it names. The inventory was measured by the PM on 10 Dec 2026: verify what you rely on quickly, do not re-investigate from scratch.

Notes for this round:
- Builds on T27a: all platform code is in `tauri/src-tauri/src/platform/`. Keep it there; no `cfg` outside it (except `Cargo.toml` and tests).
- **`platform::process` on Windows**: one Job Object per spawned tree with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, the child assigned before it runs code (create suspended, assign, resume); soft stop = Ctrl+Break to the child's process group (`CREATE_NEW_PROCESS_GROUP`) or a close request, then `TerminateJobObject` after the **same grace period** macOS uses; exit observed with `WaitForSingleObject` on a kept process handle (no reaping, the same contract as `waitid(WNOWAIT)`); liveness via `GetExitCodeProcess` / `STILL_ACTIVE`.
- **Terminals**: ConPTY through `portable-pty` (already a dependency). Default shell from `%COMSPEC%`, or PowerShell: pick one, write the choice and why in README «Windows». No shell integration (marks, palette): a known gap. The `MasterPty::process_group_leader` path is macOS-only behind the module.
- **Agent CLI discovery** (`agents/detect.rs`, `chat/runner.rs` `from_login_shell`): on Windows `PATH` + `PATHEXT`, no login shell. `.cmd`/`.bat` shims run through `cmd.exe /d /s /c` with arguments quoted for `cmd.exe`: one quoting function in `platform::process` with unit tests (spaces, `"`, `^ & | < > %`, empty argument) that run on every target.
- Pipeline commands (`/bin/sh -c`) and the permission lists (`osascript`, `open`, `sh`, `zsh`): on Windows `cmd.exe /d /s /c` and the PowerShell/`cmd` equivalents in the lists; macOS lists and argv byte-identical.
- **Windows tests** (`#[cfg(windows)]`, run only by CI): a tree of three processes started and stopped, no survivor (checked by enumerating the job); a ConPTY terminal runs `echo` and reads the output; discovery finds a fake `.cmd` on a fake `PATH` in a temp dir.
- macOS: existing process, PTY, runner and detect tests unchanged and green; argv byte-identical.
- README «Windows»: each guarantee (no orphans, soft-then-hard stop, exit without reaping, liveness, terminal, discovery) marked «compiled, not run» until the CI job ran it, or listed as a gap.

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

Commits: **one commit per logical change** on the current branch (message in English: what and why, prefix `Cortex Tauri T27b:`). Do not push. Do not commit files in `.cortex-prompts/`. Leave the working tree clean.

Report: write a short report to `/tmp/cortex-T27b-report.md` (≤ 60 lines): commits (hash + subject), Windows error count before/after (`check` and `check --tests`), the six verification results, each acceptance criterion of spec §3 ok / not ok (with the test name) and whether it is «compiled, not run», new dependencies with license, known gaps added to the README. Reply in chat with the report path and the before/after error counts only.
