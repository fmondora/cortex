# Tauri rounds T30a → T30b → T30c: Windows installer and in-app updates (I28 round 5)

You are on the `tauri` branch of the repo `~/wip/personal/cortex`. Rounds up to T29b are done (see `tauri/README.md`
and `git log`; everything is in English). Implement **T30a, then T30b, then T30c**, in this order, **one commit per
round**. Do not start a round before the previous one is committed and green.

Read first, in full:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T30-windows-release-updates.md` (all of it is this work; §0 lists defaults Francesco may still
   change: follow them as written).
3. `docs/impl/T25-updates.md`, `docs/impl/T27-windows-port.md`, `docs/improvements.md` I27 (incl. «Decisions» and
   «Blockers») and I28.
4. The code: `.github/workflows/release.yml` (header comment: the build/sign/publish split, review fix H1),
   `.github/workflows/ci.yml` (the `windows` job), `tauri/scripts/release-preflight.sh`,
   `tauri/scripts/smoke-t25b.sh`, `tauri/scripts/smoke-t25a.sh`, `tauri/src-tauri/tauri.conf.json`,
   `tauri/src-tauri/src/updates.rs`, `tauri/src/state/updates.ts`, the Settings › Updates UI and
   `tauri/src/test/t25a.test.tsx`, the platform helper of T27d.

Notes for these rounds:
- **T30a** (`release.yml`): the four Windows jobs of spec §1, each with the permissions and secrets in its row and
  nothing more. The macOS jobs keep their steps; only `needs:`, outputs and the preflight's presence booleans
  change. Authenticode: Azure Trusted Signing by default, `.pfx` as the alternative, both driven by the
  preflight's `windows.authenticode`. Pin every new action to a full commit SHA (version in a comment). Update the
  workflow header comment.
- **T30b** (`release-preflight.sh`, `publish`, `smoke-t25b.sh`): keep every existing output byte-identical for the
  existing combinations (compare with the current smoke's expected files before you change anything); add the
  `windows` object, `releasePrerelease`, `overlay-windows.json`, and the merged `latest.json` (spec §2). The old
  `latest <out> <sig>` call must keep working.
- **T30c** (app): Settings › Updates on Windows per spec §3. «No entry for this platform» reads as up to date on
  both OSes. The Windows install path is reachable only from the second click; in debug builds it reaches the
  recorder, never the real installer. macOS strings and flow unchanged; new strings through `labels.ts`.
- **Smokes use fixed `/tmp` paths** (`/tmp/cortex-t25b`, `/tmp/cortex-t25a`, `/tmp/cortex-tauri-t25a`, and those
  of the other smokes): run them **one at a time**, never in parallel.
- From the Mac you can prove only Windows compilation (T26a ratchet) and the release logic (smoke). Anything that
  needs `windows-latest` is **"compiled, not run"** until Francesco pushes: say so in the report and in
  `tauri/README.md` «Windows», with the CI-only and real-PC-only lists of spec §3.
- Each acceptance criterion needs a test or a smoke assertion that **fails without your change**; name it in the
  report. If a smoke check flakes, make it robust, do not weaken it.
- If the working tree already has uncommitted changes for these rounds, they are your own earlier partial work:
  keep them, check what is missing, and continue.
- **Do not close or touch** any running Cortex instance (Francesco has the Release open on the REAL data; the Cortex
  Dev Bot may be running). Do not build the Release bundle; do not install anything in `~/Applications`.
- Commit messages: `Cortex Tauri T30a: <what>` (then T30b, T30c) plus a body (what and why).

Rules for this work:
- Language: everything you write is in English. Do NOT rename persisted formats.
- Files you may change: `tauri/` and `.github/workflows/{release,ci}.yml`. `docs/`, `Cortex/`, `CortexTests/`,
  `Cortex.xcodeproj`, `project.yml`, `prototype-ux/` are read-only.
- **No secret anywhere**: fake values only (`SENTINEL-…` in the smoke), throwaway keys only in `/tmp`.
- **No push, no tag, no release, no `gh` call that writes, no change to repo settings, secrets, variables,
  Environments or visibility.** Everything in spec §6 is Francesco's.
- Never launch the real `claude` (nor codex, qwen, gemini): fake CLI only. Never start the app without
  `CORTEX_DATA_DIR` in `/tmp/...` or a fake `HOME` in `/tmp/...`. No sudo, no global installs, no network in tests.
- New dependencies: only permissive licenses (MIT, Apache-2.0, BSD, ISC, Zlib), listed in `tauri/README.md` and the
  report.
- Do not use background subagents, Playwright, browsers or MCP servers. Work in the foreground.
- **Verify** after each round with the standard verification of `00-regole-comuni.md` (`cargo fmt --check`,
  `cargo clippy --all-targets -- -D warnings`, `cargo test`, vitest, `tsc`), the T26a portability check, all
  existing smokes (zsh, one at a time), YAML parse of both workflows and `actionlint` if already installed. Fix
  until everything is green.
- Do not commit files in `.cortex-prompts/`. Leave the working tree clean.
- Report: write the details to `/tmp/cortex-T30-report.md` (per round: what changed, each acceptance criterion
  ok / not ok with the test that proves it, smoke output, "compiled, not run" items, deviations, new dependencies
  with license). Your final answer is short: three commits, green or not, and the path of the report.
