# Tauri round T27c: Filesystem safety and secrets on Windows: reparse points, file identity, ACLs, Credential Manager (I28 round 3)

You are on the `tauri` branch of the repo `~/wip/personal/cortex`. Rounds up to T26a are done (see `tauri/README.md` and `git log`). Implement round **T27c** of the Windows port.

Read first, in full:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T27-windows-port.md` (§0–§2 apply to every round; §3 «T27c» is this round; build on the earlier rounds, do not implement the later ones).
3. `docs/improvements.md` I28 (the inventory: files, error counts, APIs), and the code it names. The inventory was measured by the PM on 10 Dec 2026: verify what you rely on quickly, do not re-investigate from scratch.

Notes for this round:
- Builds on T27a/T27b: all platform code is in `tauri/src-tauri/src/platform/`. Keep it there; no `cfg` outside it (except `Cargo.toml` and tests).
- **No-follow open**: `CreateFileW` with `FILE_FLAG_OPEN_REPARSE_POINT` (+ `FILE_FLAG_BACKUP_SEMANTICS` for folders), then reject **any** reparse point (`FILE_ATTRIBUTE_REPARSE_POINT`): symlinks and junctions alike. `attachments::is_symlink` and its callers (`chat/attachments.rs`, `files/doc.rs`, `files/mod.rs`, `cortex_agent.rs`, `pins.rs`) go through `platform::fs_safety`.
- **File identity**: volume serial number + file index from `GetFileInformationByHandle` (the Windows twin of `dev`/`ino`).
- **Private folder/file** (today `0700`/`0600`: `bots/mcp.rs`, `mcp_registry/secrets.rs`, `bots/engine.rs`, `claude_session/hooks.rs`, `cortex_agent.rs`): a DACL with one ACE granting the current user full control, inheritance disabled, set at creation (no window where the default ACL applies).
- **Executable flag**: no-op on Windows; hook scripts are run through their interpreter. Check that the Windows hook command names the interpreter.
- **Secrets**: a `CredentialManagerStore` (Windows Credential Manager, `CredWriteW`/`CredReadW`/`CredDeleteW`) behind the existing `SecretStore` trait, selected on Windows the way `KeychainStore` is on macOS. Tests keep using the test backend; one `#[cfg(windows)]` CI test uses a throw-away target name and deletes it.
- **Windows tests** (`#[cfg(windows)]`, CI only): a symlink and a junction refused (if creating a symlink needs a privilege the runner lacks, test the junction and record the symlink case as untested); two paths to one file → same identity; a private folder whose DACL has exactly one ACE for the current user.
- macOS: every fs-safety and permissions test unchanged and green.
- README «Windows»: each guarantee met («compiled, not run» until CI) or listed as a gap.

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

Commits: **one commit per logical change** on the current branch (message in English: what and why, prefix `Cortex Tauri T27c:`). Do not push. Do not commit files in `.cortex-prompts/`. Leave the working tree clean.

Report: write a short report to `/tmp/cortex-T27c-report.md` (≤ 60 lines): commits (hash + subject), Windows error count before/after (`check` and `check --tests`), the six verification results, each acceptance criterion of spec §3 ok / not ok (with the test name) and whether it is «compiled, not run», new dependencies with license, known gaps added to the README. Reply in chat with the report path and the before/after error counts only.
