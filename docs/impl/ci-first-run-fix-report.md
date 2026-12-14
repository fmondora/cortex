# CI and Release, first run on GitHub: failures and fixes (14 Dec 2026)

The first push since 48ef1fb (`tauri` e0e8346 + tag v0.2.0) ran the `windows` CI job and the T25/T30/T35 Release
workflow on GitHub for the first time. All the evidence below comes from the run logs (`gh run view --log-failed`,
read-only) unless marked **inferred**. By the time this session started, the tag had already been re-pushed twice
(e9a28c0, cf8df87) and `tauri` was at bff9e01. During the session, a1e40d0 (the signer fix) was pushed and the tag
moved to it. This report covers all of those runs.

## Runs and causes

| Run | Commit | Failed job / step | First real error | Cause | Status |
|---|---|---|---|---|---|
| CI #1 (tauri) | e0e8346 | `check` (macOS) cargo test | `chat_turns.rs:853/908` panics: `three_chats_streaming_together_all_finish_in_order`, `partial_text_is_saved_at_most_every_interval` | Wall-clock thresholds too tight for a hosted runner (verified) | Fixed in e9a28c0 |
| CI #1, #2 | e0e8346 | `windows` vitest | `bench streaming … expected 18.06 to be less than 8` (max per delta) | Bench thresholds measured the VM (verified) | e9a28c0 (3× slack), then this commit |
| Release #1 | e0e8346 | `build` cargo test | Same two `chat_turns` panics | Same as CI #1 (verified) | Fixed in e9a28c0 |
| CI #2, #4, #6, #7 | various | `check` **cancelled** | Annotation: «The job was not acquired by Runner of type hosted even after multiple attempts … capacity constraints, macOS arm64» | GitHub capacity, **outside the repo** (verified) | Re-run (see below) |
| Release #2 | e9a28c0 | `build` **cancelled** | Same annotation | Same, outside the repo (verified) | — |
| CI #3 | e9a28c0 | `check` cargo test | `t11_ripresa.rs:274` `a_burst_of_50_changes_in_200_ms_makes_one_write` | Burst premise measured by total time on a slow runner (verified) | Fixed in cf8df87 |
| CI #5, #6 | cf8df87 | `portability` | `FAIL: lint: Unix-only API outside the allowlist` (`src/lib.rs`, the new `test_tmp` cfg) | Platform `cfg` outside `src/platform/` (verified) | Fixed in bff9e01 |
| CI #6 | cf8df87 | `windows` vitest | `expected 122.14 to be less than 24` (max; mean 1.9–4.1 ms) | One stall in 400 samples on a shared VM (verified) | **This commit** |
| CI #3, #5, #7 | e9a28c0 → bff9e01 | `windows` cargo test (lib) | `test result: FAILED. 196 passed; 8 failed` (20 at e9a28c0, 8 left after cf8df87/bff9e01) | Eight tests with Unix or ConPTY assumptions, see below | **This commit** |
| Release #3 | cf8df87 | `sign` «Updater signer from the lockfile» | `npm error code EUSAGE … Missing: @tauri-apps/cli-linux-arm-gnueabihf@2.13.0 from lock file` (+8 more) | The signer's sliced lock kept only `cli-darwin-*`, while the `cli` entry still lists every platform as an optional dependency. npm 11/12 refuse that lock (verified: reproduced locally with npm 11.21.3; npm 10.8.2 accepts it) | Fixed in a1e40d0 (Francesco, pushed during this session) |

The root causes differ from run to run. Only the macOS capacity cancellation shows up in several runs.

### The eight Windows lib tests (CI #7, bff9e01)

| Test | Error (log) | Cause | Fix |
|---|---|---|---|
| `chat::pasteboard::file_urls_decoded_others_ignored`, `each_path_once_in_order_and_round_trip` | `left: None, right: Some("/tmp/a b/…")` | `PathBuf::from("/tmp/x").is_absolute()` is false on Windows (verified by the output) | `has_root()`, which is the same as `is_absolute()` on Unix. Windows file paste is out of scope (T32) and the platform pasteboard returns nothing there |
| `platform::process::…a_batch_file_runs_through_cmd_with_its_arguments` | `"[a b][x"` vs `"[a b][x&y]"` | The test's `.cmd` ran `echo [%~2]`, which hands `x&y` back to cmd.exe's parser. The argument itself arrived intact (verified by the output) | The batch file echoes through `setlocal EnableDelayedExpansion` |
| `platform::process::…the_exit_is_seen_without_reaping_and_the_code_is_kept` | `assertion failed: !is_alive(pid)` | **Inferred**: `is_alive` counts the whole job, and the console host of a `CREATE_NO_WINDOW` child stays in it briefly after cmd.exe exits | Poll `is_alive` for up to 10 s |
| `checks::tests::stop_all_ends_a_running_check` | `The check did not start: … (os error 3)` | `/bin/sh` does not exist on Windows (verified) | New `platform::process::test_long_tree_command()` (`ping` via cmd.exe on Windows). The "signal" assertion now accepts a non-zero exit (there are no signals on Windows). Two entries leave the portability allowlist |
| `search::sources::tests::excluded_prefixes` | `assertion failed: under("cortex-x/a.md", …)` | `canonicalize("/tmp")` fails on Windows, so the list comes back empty (verified by the code path) | The root is `platform::paths::test_tmp()` |
| `terminal::shell_integration::…zsh_bash_fish_and_the_others` | `ZDOTDIR … ends_with("shell-integration/zsh")` | String `ends_with` with `/` against a `\` path (verified) | `Path::ends_with` |
| `pty::windows_tests::a_conpty_terminal_runs_echo_and_reads_its_output` | `assertion failed: p.wait_exit(20 s)` | **Inferred** (from the portable-pty 0.9 source): `CreatePseudoConsole(… PSEUDOCONSOLE_INHERIT_CURSOR …)` makes ConPTY send `ESC[6n` and wait for the reply before running anything. In the app, xterm.js answers it. In the test, nobody did | The test answers `ESC[1;1R` |

Also in this commit:
- **Bench**: on CI the 95th percentile stands in for the maximum, and the mean check (≤ 6 ms on CI) and the reparse check are unchanged. Local runs still check the maximum.
- **ci.yml**: the `windows` job runs `cargo test --locked --no-fail-fast`. The integration tests in `tests/` have **never run on Windows** (cargo stopped at the lib failures every time), so the next run should list all their failures at once. The job still fails if any test fails.

No product behavior changes on macOS: the only non-test change is `has_root` in the pasteboard, which is identical to `is_absolute` on Unix.

## Local checks (macOS, this commit)

- `cargo test`: 930 passed, 0 failed (65 test binaries)
- `npm test`: 657 + 8 (benches) passed. The bench also passes with `CI=true`
- `npx tsc --noEmit`: OK
- `portability.sh`: OK, 0 Windows errors (`cargo check --all-targets --target x86_64-pc-windows-msvc`), allowlist shrunk by 2. `test-portability-lint.sh`: OK (19 bypasses caught, 18 ratchet cases)
- `smoke-t25b.sh` (parses and checks both workflows): OK. actionlint is not installed, so it was not run
- Signer lock (a1e40d0's variant): the workflow's slicing plus `npm ci --ignore-scripts` installs only `cli` + `cli-darwin-arm64` with npm 10.8.2, 11.21.3 and 12.2.3, and only `cli` + `cli-win32-x64-msvc` with `--os=win32 --cpu=x64`

## Only a new push can verify

- The eight Windows fixes (no Windows machine here). The two **inferred** ones are ConPTY DSR and the console host lingering in the job.
- The Windows integration tests (`tests/*.rs`), which run for the first time.
- Release `sign` → `publish` past the signer step: Release #4 (a1e40d0) was still queued when this report was written.

## Commands for Francesco

Merge this session's branch into `tauri`, then:

```sh
git push origin tauri                 # CI on the new HEAD; wait for check + windows + portability
```

Release, recommended: **re-create v0.2.0 on the new HEAD.** Nothing was ever published under v0.2.0 (no release, no
draft), the tag has already moved three times, and this commit changes no macOS product code. If Release #4 (a1e40d0)
has already left a draft, delete it first, or `gh release create` fails on the existing release:

```sh
gh release delete v0.2.0 -R fmondora/cortex -y   # only if a draft v0.2.0 exists
git push origin :refs/tags/v0.2.0
git tag -f v0.2.0 tauri && git push origin v0.2.0
```

(Use v0.2.1 instead only if a v0.2.0 build was ever handed to anyone.)

## Outside the repo (actions for Francesco)

- **macOS runner capacity**: several `check`/`build` jobs were cancelled with «not acquired by Runner of type hosted».
  Re-run the cancelled jobs (`gh run rerun <id> --failed`) or wait. Nothing in the repo can change that.
- Seen while reading the code, **not fixed**: on Windows `search::sources::excluded_inside` builds nested
  prefixes with `\` while `under` compares with `/`, so an excluded folder two levels deep would not be excluded.
