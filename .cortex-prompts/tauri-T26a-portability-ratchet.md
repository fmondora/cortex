# Tauri round T26a: the `portability` check: Windows error baseline and Unix-API allowlist that only shrink (I28 round 0)

You are on the `tauri` branch of the repo `~/wip/personal/cortex`. Rounds T0–T25b are done (see `tauri/README.md` and `git log`; the code is entirely in English). T16b is on hold: do not implement it. Implement round **T26a**.

Read first, in full:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T26-portability-ratchet.md` (all of it is this round).
3. `docs/improvements.md` I28 «Today» (how the 126 errors were measured: the three throw-away changes in a `/tmp` copy) and the inventory table, `.cortex/checks.json`, `.github/workflows/ci.yml` (T25b), `tauri/src-tauri/Cargo.toml`. Read-only on `Cortex/`, `prototype-ux/`, `docs/`.

Notes for this round:
- **This round may write** `tauri/scripts/portability.sh`, `tauri/portability-baseline.json`, `tauri/portability-allowlist.json`, the `portability` entry in `.cortex/checks.json` and a `portability` job in `.github/workflows/ci.yml`, plus `tauri/README.md`. **No app code, no test, no argv change.**
- **The repo crate is never modified**: the three I28 changes (rusqlite without `bundled`, placeholder `icon.ico`, stub `llvm-rc` on `PATH`) apply only to the copy in `/tmp/cortex-portability/crate`; `CARGO_TARGET_DIR=/tmp/cortex-portability/target` persists between runs.
- **The first run must measure exactly 126** distinct errors on the unchanged tree. If not, fix the copy (layout, the three changes), never the baseline or the counting rule.
- **Prerequisite**: the `x86_64-pc-windows-msvc` target is already installed on Francesco's Mac. If missing, the script fails with the `rustup` command; it never installs it.
- **Allowlist** generated once from today's tree (per file, per pattern counts); `src/platform/` always allowed. Raising the baseline or an allowlist entry against `git show HEAD:` fails.
- **Prove it fails** on three throwaway changes (spec §4 a–c): make each, run the check, paste the JSON line in the report, revert. Nothing of them is committed; `git status` clean afterwards.
- **Time**: report warm and cold run times; warm ≤ 120 s, lint ≤ 5 s.
- `.cortex/checks.json`: add `portability` (`["zsh", "tauri/scripts/portability.sh"]`, timeout 600); the other four entries byte-identical.
- Update `tauri/README.md`: new «Portability» section (what is counted, how to lower the baseline and shrink the allowlist after a fix).
- If the working tree already has uncommitted changes for this round, they are your own earlier partial work: keep them and continue.
- **Do not close or touch** any running Cortex instance. Do not build the Release bundle; do not install anything in `~/Applications`.
- Do not touch the `cortex-bot` worktree, the `bot/*` branches, or `.cortex-prompts/tauri-T16b-knowledge.md`.
- **No push.** No change to the GitHub repo or its settings.
- Commit messages: `Cortex Tauri T26a: <what>` plus a body (what and why).


Rules for this work (they apply to every round):
- Language: everything you write (scripts, comments, README, commit messages, report) is in English.
- Files only as listed above. `docs/`, `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml`, `prototype-ux/` are read-only.
- **Never launch the real `claude`** (nor codex, qwen, gemini). Never start the app without `CORTEX_DATA_DIR` in `/tmp/...`. Never read or write the real `~/Library/Application Support/Cortex`. Do not touch processes you did not start.
- Fixtures and copies only in `/tmp`. No sudo, no global installs (no Windows SDK, no mingw, no new rustup target). No secrets. No network in tests.
- Do not use background subagents, Playwright, browsers or MCP servers. Work in the foreground.
- **Verify** with `cargo test`, vitest, `tsc` (unchanged, green), the `portability` check itself (green on the clean tree, red on each throwaway change), and the existing smokes touched by nothing in this round (run `smoke-t25b.sh` to confirm `ci.yml` still parses).
- **One commit per logical change** on the `tauri` branch. **Do not push.** Do not commit files in `.cortex-prompts/`. Leave the working tree clean.
- Write a short report to `/tmp/cortex-T26a-report.md`: measured count, allowlist size, warm/cold times, the three failing runs with their JSON lines, deviations.
