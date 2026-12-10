# Tauri round T25b: CI: release workflow on `v*` tags and checks on every push (I27, CI side, macOS)

You are on the `tauri` branch of the repo `~/wip/personal/cortex`. Rounds T0–T25a are done (see `tauri/README.md` and `git log`; the code is entirely in English). T16b is on hold: do not implement it. Implement round **T25b**.

Read first, in full:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T25-updates.md` (§0, §3–§6 are this round; §2 is T25a, already done: build on it; §0 lists defaults Francesco may still change: follow them as written).
3. `docs/improvements.md` I27 (Decisions and Blockers), `tauri/src-tauri/tauri.conf.json`, `tauri/src-tauri/Cargo.toml`, `tauri/package.json`, `.cortex/checks.json`, T25a's «Updates» section in `tauri/README.md`, the Tauri docs on macOS signing/notarization environment variables and on `--config` overlays (read the installed CLI's help; verify every flag and variable you use, do not assume). Read-only on `Cortex/`, `prototype-ux/`, `docs/`.

Notes for this round:
- **This round may write** `.github/workflows/release.yml`, `.github/workflows/ci.yml` and `tauri/scripts/release-preflight.sh` (plus `tauri/scripts/smoke-t25b.sh` and README). Nothing else outside `tauri/`.
- **Thin workflow, testable script.** `release-preflight.sh` does the tag/version check and writes the overlay and the «what is signed» decision as JSON from the environment. Secret presence reaches it as booleans (`HAS_X: ${{ secrets.X != '' }}`), never the values.
- **Each signing step runs only when its secrets exist**: Developer ID (temporary keychain, deleted in `always()`), notarization + staple after signing, updater signing + `latest.json` only with `TAURI_SIGNING_PRIVATE_KEY` and the `TAURI_UPDATER_PUBKEY` variable. Otherwise the job still succeeds and uploads a clearly labelled `…-UNSIGNED.zip` in a draft prerelease, with no `latest.json`.
- **Releases are always drafts.** Publishing is Francesco's.
- **`ci.yml`** on every push and pull request: `npm ci`, `tsc --noEmit`, vitest, `cargo test`, with caches; `permissions: contents: read`; no secrets.
- Actions pinned to a full commit SHA with the version in a comment. No `set -x`, no env dump, no `echo` of a secret.
- You cannot run the workflows (no push): prove them with `smoke-t25b.sh` (`/tmp`, no network) as in spec §3 acceptance, YAML parse with python3, and `actionlint` only if it is already installed (do not install it). Use fake `SENTINEL-…` secret values and assert they appear in no output and no written file.
- A local `npm run tauri build -- --debug --no-bundle` with no secret and no overlay still works.
- Update `tauri/README.md` «Releases»: the secrets and variable names Francesco must set (names only, never values), what each enables, what an unsigned draft looks like, and the I27 blockers that remain his.
- Each acceptance criterion needs a test or a smoke assertion that **fails without your change**; name it in the report.
- If the working tree already has uncommitted changes for this round, they are your own earlier partial work: keep them and continue.
- **Do not close or touch** any running Cortex instance. Do not build the Release bundle locally; do not install anything in `~/Applications`.
- Do not touch the `cortex-bot` worktree, the `bot/*` branches, or `.cortex-prompts/tauri-T16b-knowledge.md`.
- **No push, no tag, no release, no `gh` command that writes, no change to repo settings, secrets or visibility.**
- Commit messages: `Cortex Tauri T25b: <what>` plus a body (what and why).


Rules for this work (they apply to every round):
- Language: everything you write (workflows, scripts, comments, README, commit messages, report) is in English.
- Files only under `tauri/` and the `.github/workflows/` files above. `docs/`, `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml`, `prototype-ux/` are read-only. No app code change in this round.
- **Never launch the real `claude`** (nor codex, qwen, gemini). Never start the app without `CORTEX_DATA_DIR` in `/tmp/...`. Never read or write the real `~/Library/Application Support/Cortex`. Do not touch processes you did not start.
- Fixtures only in `/tmp`. No sudo, no global installs. **No secret anywhere** in the repo, logs or report. No network in tests.
- New dependencies: only permissive licenses; list them in the report.
- Do not use background subagents, Playwright, browsers or MCP servers. Work in the foreground.
- **Verify** with `cargo test`, vitest, `tsc` (unchanged, green), all existing smokes (zsh, one at a time) and `smoke-t25b.sh`; fix until everything is green.
- **One commit per logical change** on the `tauri` branch. **Do not push.** Do not commit files in `.cortex-prompts/`. Leave the working tree clean.
- Write a short report to `/tmp/cortex-T25b-report.md`: what works, smoke output, each acceptance criterion (ok / not ok, with the check that proves it), what only a real tag run can prove, deviations.
