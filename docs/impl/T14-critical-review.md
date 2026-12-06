# T14: critical review of the Tauri code, then fixes

*Spec, rev. 1, 6 Dec 2026. Common rules: `00-regole-comuni.md`.*

## Part 1: the review (separate, read-only)

A separate `claude -p` reviewer with tools `Read Glob Grep` and Bash limited to `git diff` and `git log`
reviews the diff `ux-prototipo..HEAD` restricted to `tauri/` (app code, tests, scripts). It does not edit
anything. The PM saves its output as `docs/impl/T14-review.md`.

Focus, in this order:
1. Security: command injection (shell strings, `sh -c`, AppleScript, `open`), argument injection into
   agents, the `cortex-hook` script, the MCP relay socket (permissions, token, lifetime), IPC commands
   reachable from the webview (path arguments, file reads/writes), CSP and Tauri capabilities.
2. Path confinement: every file read/write/delete that takes a path from the UI, a bot, a pipeline or a
   data file (`..`, symlinks, absolute paths, worktree paths, `file`/`sideFile` in `tauri-state.json`).
3. Permissions: bot modes (`decide`), proposals and their execution, «Full access», enabled projects,
   pipeline gates, real-data write marker and the Swift-open check.
4. Races: locks per folder, session owner registry (chat ↔ terminal), proposals approve twice, debounced
   state writes vs exit, file watchers, PTY lifecycle, process groups and kill paths.
5. Data loss: atomic writes, backups of unreadable files, migrations (pre-v11 chats), restore script,
   deletes, worktree removal with uncommitted changes, merge of Sessions.
6. Swift compatibility: fields written that Swift drops or misreads, enum values Swift does not know,
   files Swift rewrites (losing Tauri keys), concurrent use.

Each finding: id (R-1…), severity **high / medium / low**, file:line, what can go wrong (concrete
scenario), suggested fix, and the test that would prove it. Plus a short list of things checked and
found fine. No speculative style remarks.

## Part 2: the fix round (normal round through the driver)

Fix every **high** and **medium** finding, each with a regression test that fails before the fix.
Low findings: fix when trivial, otherwise list them in `tauri/README.md` «Known» with the reason.
Write the outcome per finding (fixed / not fixed and why, test name) in `tauri/README.md` section
«T14 review outcome». `docs/impl/T14-review.md` is read-only for the fix round.

Acceptance: every high/medium finding has a test that fails on the old code and passes now; standard
verification and all smokes green; no persisted format change.
