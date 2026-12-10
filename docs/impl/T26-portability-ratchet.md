# T26: Portability ratchet (I28 round 0)

*Implementation spec, rev. 1, 10 Dec 2026. Common rules: `00-regole-comuni.md`. Source: `docs/improvements.md` I28
(read «Today»: the measurement and its three throw-away changes). Builds on T25b (`ci.yml`). One round: **T26a**.
No Windows code is written: this round only stops macOS-only code from growing.*

## 1. Goal

A `portability` check that fails when a change makes Cortex less portable to Windows: more Windows compile errors
than the committed baseline (126), or Unix-only APIs in a file outside an allowlist. Baseline and allowlist can
only shrink.

## 2. Scope

1. **Script** `tauri/scripts/portability.sh` (zsh + python3), two parts, both always run:
   - **compile count**: copy `tauri/src-tauri` (without `target/`) to `/tmp/cortex-portability/crate`, apply the
     three I28 changes to the copy only (rusqlite without `bundled`, placeholder `icons/icon.ico`, a stub `llvm-rc`
     on `PATH`), run `cargo check --target x86_64-pc-windows-msvc --message-format=json` with a persistent
     `CARGO_TARGET_DIR=/tmp/cortex-portability/target`, count **distinct** errors (code + file + line + message)
     in `src/`. Missing target → fail with «rustup target add x86_64-pc-windows-msvc» (never installs it);
   - **lint**: scan `tauri/src-tauri/src/**/*.rs` (comment lines excluded) for Unix-only APIs: `std::os::unix`,
     `libc::`, `PermissionsExt`, `OpenOptionsExt`, `MetadataExt`, `CommandExt`, `ExitStatusExt`,
     `process_group`, `/bin/sh`, `/bin/zsh`, `"$SHELL"`/`SHELL` env lookups, `Library/Application Support`,
     `.Trash`, `getpwuid`, `flock`, `O_NOFOLLOW`. Counts per file and pattern.
2. **Committed state**: `tauri/portability-baseline.json` `{ "windowsErrors": 126, "measured": "2026-12-10" }` and
   `tauri/portability-allowlist.json` `{ "<path>": { "<pattern>": count } }`, generated once from today's tree.
   Files under `tauri/src-tauri/src/platform/` (I28 round 1) are always allowed.
3. **Rules**: fail if the error count > baseline; fail if a file not in the allowlist has a hit, or a count exceeds
   its entry; fail if the baseline number or any allowlist entry is higher than in `git show HEAD:` (raising them
   in the working tree fails; a commit that raises them is a review matter). Count below baseline → pass with
   «ratchet: lower windowsErrors to N». Output: one JSON line `{"check":"portability","windowsErrors":N,
   "baseline":126,"lintNew":[…],"ok":true}`, exit 0/1.
4. **Declared** in `.cortex/checks.json` as `portability` (`["zsh", "tauri/scripts/portability.sh"]`, timeout 600).
5. **CI**: a `portability` job in `.github/workflows/ci.yml` (T25b) on `macos-latest`, adds the Windows target,
   caches `/tmp/cortex-portability/target`.
6. **README** (`tauri/README.md`, new «Portability» section): what the check counts, how to lower the baseline.

## 3. Out of scope

Any change to app code; fixing any of the 126 errors; `platform::*` modules; a `windows-latest` runner; Windows
tests, installer, signing (I28 rounds 1–5).

## 4. Acceptance criteria

- On the unchanged tree the script measures exactly **126**. If it does not, fix the copy (layout, the three
  changes), never the baseline or the counting rule; the extra layout error I28 mentions must not be counted.
- Lint on the unchanged tree: 0 new hits.
- **Fails on a throwaway change** (made, run, reverted, never committed; output pasted in the report):
  (a) `use std::os::unix::fs::PermissionsExt;` in a file outside the allowlist → lint fails;
  (b) one extra Unix-only call in a portable file (e.g. `libc::getuid()`) → windowsErrors 127 > 126, fails;
  (c) `windowsErrors` raised to 127 in the working tree → fails.
- `.cortex/checks.json` stays valid JSON and the existing four checks are byte-identical.
- `ci.yml` parses (python3 YAML; `actionlint` if already installed).

## 5. Measurable targets

- Warm run (target dir already built) ≤ 120 s on Francesco's Mac; lint alone ≤ 5 s. Cold run time reported.
- Baseline 126, allowlist size (files, total hits) reported; both only go down.

## 6. Hard rules

- The repo crate is never modified by the check; the three changes live only in the `/tmp` copy.
- No global installs (no rustup target, no Windows SDK, no mingw); a missing prerequisite fails with the fix.
- No app code, no argv, no test changes. No push.
