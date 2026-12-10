# Tauri round T25a: in-app updates, inert without a key (I27, app side, macOS)

You are on the `tauri` branch of the repo `~/wip/personal/cortex`. Rounds T0–T24a are done (see `tauri/README.md` and `git log`; the code is entirely in English; the user-facing name is «Area», identifiers stay `project`). T16b is on hold: do not implement it. Implement round **T25a**.

Read first, in full:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T25-updates.md` (§0, §1, §2, §4–§6 are this round; §3 is T25b: do not implement it; §0 lists defaults Francesco may still change: follow them as written).
3. `docs/improvements.md` I27 (Decisions and Blockers) and the code: `tauri/src-tauri/Cargo.toml`, `tauri/src-tauri/tauri.conf.json`, `tauri/src-tauri/src/lib.rs` (plugin registration, setup), the Settings view in `tauri/src/`, the injectable clock used by `tauri/scripts/smoke-bot-schedule.sh`, the T21a cold-open smoke. Read the installed `tauri-plugin-updater` docs and the Tauri CLI `signer` help (`npx tauri signer --help`) before using them. Read-only on `Cortex/`, `prototype-ux/`, `docs/`.

Notes for this round:
- **Inert by default.** The committed `tauri.conf.json` gets no `plugins.updater` and no `createUpdaterArtifacts`. With no pubkey or no endpoint the plugin is not registered, no timer runs, no request is made; Settings › Updates says so. A local `npm run tauri build -- --debug --no-bundle` works with no secret.
- **Smoke override**: `CORTEX_UPDATER_CONFIG` is honoured in debug builds only; a `cfg` test proves release builds ignore it.
- **Check** after the window is shown, every 6 h (injectable clock), and from Settings › Updates. Never on the cold-open path: the T21a smoke stays within its budget.
- **Never installs without a click.** Signature verification is the plugin's own, not a reimplementation. In smoke mode the install step is a recorder.
- **Data folder untouched** by the whole update path (the smoke compares file hashes before and after).
- **Network**: document in `tauri/README.md` that the update check is the only runtime network access, and only to the configured endpoints.
- **Throwaway key**: generate it in `/tmp/cortex-t25a/` with the Tauri CLI signer inside the smoke; never commit a key, a signature or a `latest.json` with a real-looking key. Grep the diff for `untrusted comment` and `BEGIN` before committing.
- Smoke: `tauri/scripts/smoke-t25a.sh` (`CORTEX_SMOKE=updates`, `/tmp`, loopback python3 server on `127.0.0.1`): found, no install without click, tampered refused, intact verified, data unchanged; report JSON as in spec §2.
- New dependency: `tauri-plugin-updater` 2.x (MIT/Apache-2.0) and its JS bindings if needed; motivate them in the README's dependency section.
- Update `tauri/README.md`: round status, «Updates» section (inert build, how CI enables it, how to try it by hand with the smoke's throwaway key and isolated data).
- Each acceptance criterion needs a test or a smoke assertion that **fails without your change**; name it in the report. If a smoke check flakes, make it robust, do not weaken it.
- If the working tree already has uncommitted changes for this round, they are your own earlier partial work: keep them, check what is missing, and continue.
- **Do not close or touch** any running Cortex instance (the Release `Cortex Tauri.app` on the REAL data, the Cortex Dev Bot). Rebuilding the debug binary is fine; do not build the Release bundle; do not install anything in `~/Applications`; never let the updater replace any app bundle.
- Do not touch the `cortex-bot` worktree, the `bot/*` branches, or `.cortex-prompts/tauri-T16b-knowledge.md`.
- **No push, no tag, no release, no change to the GitHub repo or its settings.** No `gh` command that writes.
- Run the smokes one at a time. New UI text goes through `labels.ts`; keep the «no visible Project», «no Files section» and Italian checks green.
- Commit messages: `Cortex Tauri T25a: <what>` plus a body (what and why).


Rules for this work (they apply to every round):
- Language: everything you write (UI text, strings, identifiers, comments, README, commit messages, report) is in English. Do NOT rename persisted formats.
- Code only under `tauri/`. `docs/`, `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml`, `prototype-ux/` are read-only.
- **Never launch the real `claude`** (nor codex, qwen, gemini) from the app, tests or smokes: fake CLI only.
- **Never start the app without `CORTEX_DATA_DIR` in `/tmp/...` or a fake `HOME` in `/tmp/...`.** Never read or write the real `~/Library/Application Support/Cortex`. Do not touch processes you did not start.
- Fixtures only in `/tmp` or in tests. No sudo, no global installs. **No secret anywhere** in the repo, logs or report. No network in tests other than the smoke's loopback server.
- New dependencies: only permissive licenses (MIT, Apache-2.0, BSD, ISC, Zlib); list them in the report.
- Do not use background subagents, Playwright, browsers or MCP servers. Work in the foreground.
- **Verify** with the standard verification of `00-regole-comuni.md` (at least `cargo test`, vitest, `tsc`), all existing smokes (zsh, one at a time) and `smoke-t25a.sh`; fix until everything is green.
- **One commit per logical change** on the `tauri` branch. **Do not push.** Do not commit files in `.cortex-prompts/`. Leave the working tree clean.
- Write a short report to `/tmp/cortex-T25a-report.md`: what works, smoke output, each acceptance criterion (ok / not ok, with the test that proves it), deviations, new dependencies with license.
