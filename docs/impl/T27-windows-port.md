# T27: Cortex on Windows, a port by refactoring (I28 rounds 1–4)

*Implementation spec, rev. 1, 10 Dec 2026. Common rules: `00-regole-comuni.md`. Source: `docs/improvements.md` I28
(read it first: the inventory of 126 Windows compile errors in 19 files, 26 affected files, ~200 platform-specific
lines, and the proposal). Reopened by Francesco on 10 Dec 2026 for the evening batch. Prerequisites: T26a (I28
round 0: the `portability` check, its baseline and allowlist) and T25b (the CI push workflow) are committed.*

Four rounds, in order: **T27a** compiles on Windows, **T27b** processes and terminals, **T27c** filesystem safety
and secrets, **T27d** paths, data, instance, trash, menu and shortcuts. Each round leaves macOS exactly as it was.

## 0. Goal and limits

**Goal.** One codebase that compiles for `x86_64-pc-windows-msvc` and, where verified, behaves on Windows, with
every platform-specific line behind `src/platform/`. The port is a refactor first: the macOS code moves, it is
not rewritten.

**What the Mac can prove (stated plainly).** From the Mac we can only prove Windows **compilation**: `cargo check
--target x86_64-pc-windows-msvc` and `cargo check --tests` for that target, measured the way T26a's `portability`
check measures it (it handles the SQLite C cross-compiling limit noted in I28). Windows unit tests and runtime
need the `windows-latest` job in the T25b push workflow (`cargo test` + vitest), which runs only once Francesco
pushes. Until that job is green, every Windows behaviour in this spec is **"compiled, not run"**, and each round's
report and `tauri/README.md` say so.

## 1. Scope

- `tauri/src-tauri/src/platform/{mod,process,fs_safety,paths}.rs` and every caller of Unix/macOS-only APIs listed
  in I28's inventory.
- `Cargo.toml` target gating, `icons/icon.ico`, `tauri.conf.json` only as far as the Windows build needs.
- Frontend: shortcuts (`metaKey`, `⌘`) and path splitting on `/` made platform-aware.
- Tests: Unix-only tests gated `cfg(unix)`, Windows twins where behaviour matters.
- CI: a `windows-latest` job in the T25b push workflow.
- `tauri/README.md`: a «Windows» section with status per guarantee and the known gaps.

**Out of scope.** Installer (NSIS/MSI), Authenticode signing, the updater on Windows, publishing (I28 round 5
stays parked). The macOS scripts and smokes in `tauri/scripts/` stay macOS-only. Shell integration (marks,
palette) for PowerShell/cmd. Data compatibility with the Swift app on Windows.

## 2. Refactoring rules

1. **One module per concern**, small public API: `platform::process` (spawn in a group, soft stop, hard stop,
   observe exit without reaping, liveness), `platform::fs_safety` (no-follow open, file identity, private folder
   and file, executable flag), `platform::paths` (home, data dir, trash, single-instance lock). `mod.rs` only
   re-exports and holds `PlatformError::NotSupported`.
2. **No `cfg` outside `platform/`**, except `Cargo.toml` and tests. Callers never see `libc`, `std::os::unix`,
   `windows-sys` or a `cfg`.
3. **Move, do not rewrite.** The macOS side is today's code moved in unchanged: same syscalls, same order, same
   error text, byte-identical argv for every spawned process. `process_group.rs` folds into `platform::process`.
4. **No behaviour change on macOS in any round.** All `cargo test`, vitest, `tsc` and the existing smokes stay
   green **and unchanged** (a test may only move to another file or gain a `cfg(unix)`; its assertions do not change).
5. **Every Windows guarantee is met or listed** as a known gap in `tauri/README.md` «Windows», with the round
   that will close it or «parked».
6. The T26a ratchet only goes down: the Windows error baseline and the allowlist shrink, never grow.
7. Dependencies: `libc` → `[target.'cfg(unix)'.dependencies]`, `windows-sys` (MIT/Apache-2.0) →
   `[target.'cfg(windows)'.dependencies]` with only the features used. Any other new crate needs a permissive
   license and a README line.

## 3. Rounds and acceptance

### T27a · Compiles on Windows (I28 round 1)

Introduce `src/platform/`; move the existing macOS code in unchanged; every caller goes through the module. The
Windows side may return `NotSupported` («not supported yet on Windows»). Gate `libc`, add `windows-sys`, add
`icons/icon.ico` (generated from the existing icon set). Add the `windows-latest` job to the T25b push workflow:
`cargo check --all-targets` and vitest required; `cargo test` runs but is allowed to fail until T27d.

Acceptance: `cargo check --target x86_64-pc-windows-msvc` and `cargo check --tests --target
x86_64-pc-windows-msvc` with **0 errors**; T26a baseline lowered to 0; T26a allowlist reduced to `platform/`
(plus tests); macOS suite and smokes unchanged and green; a grep shows no `cfg(` on platform APIs outside
`platform/`.

### T27b · Processes and terminals (I28 round 2)

`platform::process` on Windows: one Job Object per spawned tree with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`; soft
stop (Ctrl+Break to a new process group, or a close request), then `TerminateJobObject` after the same grace
period macOS uses; exit observed with `WaitForSingleObject` on the process handle (no reaping, the handle is
kept); liveness via `GetExitCodeProcess`/`STILL_ACTIVE`. Terminals: ConPTY through `portable-pty`; default shell
`%COMSPEC%` or PowerShell (choice documented), no shell integration. Agent CLI discovery: `PATH` + `PATHEXT`, no
login shell; `.cmd`/`.bat` shims launched through `cmd.exe /d /s /c` with arguments quoted for `cmd.exe`
(a quoting function with unit tests for spaces, quotes, `^ & | < > %`).

Acceptance: Windows tests (`cfg(windows)`, run by CI) start a tree of processes, stop it and find no survivor;
a ConPTY terminal runs a command and reads its output; discovery finds a `.cmd` on a fake `PATH`; quoting tests
pass on every target. macOS argv byte-identical (existing tests unchanged).

### T27c · Filesystem safety and secrets (I28 round 3)

`platform::fs_safety` on Windows: open with `FILE_FLAG_OPEN_REPARSE_POINT` and reject any reparse point
(symlinks **and** junctions); file identity by volume serial number + file index
(`GetFileInformationByHandle`); private folders and files get an ACL granting only the current user (inheritance
off); no executable bit (hook scripts are run through their interpreter). Secrets: a Windows Credential Manager
store behind the existing `SecretStore` trait; tests keep using the test backend.

Acceptance: Windows tests show a symlink and a junction refused, two paths to the same file seen as the same
identity, a private folder whose DACL has exactly one ACE for the current user; Credential Manager store
compiled, tested only on CI with a throw-away target name; macOS tests unchanged.

### T27d · Paths, data, instance, trash, menu, shortcuts (I28 round 4)

`platform::paths` on Windows: home from `USERPROFILE`/known folder, data dir `%APPDATA%\Cortex` (no Swift
compatibility; `CORTEX_DATA_DIR` still wins), single instance by a named mutex or `LockFileEx`, deleted bots to
the Recycle Bin. Menu: the Windows window menu with **Ctrl** accelerators. Frontend: one helper for the
modifier (`metaKey` on macOS, `ctrlKey` on Windows) and the label (`⌘` / `Ctrl+`), one helper for path
splitting (`/` and `\`); every grep hit from I28 goes through them. Tests gated `cfg(unix)` get Windows twins
where behaviour matters (process cleanup, no-follow, private folders, data dir, single instance). The CI
`cargo test` step becomes required.

Acceptance: vitest for the helpers on both platforms (mocked platform); Windows tests for data dir, instance
lock and trash; the `windows-latest` job green **once pushed** (until then: "compiled, not run").

## 4. Measurable targets

| Round | Windows errors (`check` / `check --tests`) | Allowlist | Windows tests | macOS |
|---|---|---|---|---|
| before | 126 / ≥127 (T26a baseline) | 26 files | none | green |
| T27a | 0 / 0 | `platform/` only | job added, `check` required | unchanged, green |
| T27b | 0 / 0 | `platform/` only | process + PTY + discovery | unchanged, green |
| T27c | 0 / 0 | `platform/` only | reparse, identity, ACL | unchanged, green |
| T27d | 0 / 0 | `platform/` only | `cargo test` + vitest required | unchanged, green |

## 5. Hard rules

- No push: Francesco pushes, and only then does the Windows job run.
- No claim that something works on Windows unless the Windows job ran it; otherwise "compiled, not run".
- macOS: no behaviour change, no weakened guarantee, byte-identical argv, smokes unchanged.
- Never touch running Cortex instances, the real data folder or the user's Keychain (common rules).
- One commit per logical change; report to `/tmp/cortex-<round>-report.md` with the Windows error count before
  and after.
