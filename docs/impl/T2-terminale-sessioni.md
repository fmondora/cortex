# T2: terminal and Sessions

*Implementation spec, rev. 1, 5 Dec 2026. Common rules: `00-regole-comuni.md`.*

## Goal

A real terminal (login shell and agents) as a **tab next to the chat** (Chat · Terminal, *default, changeable*) and **Sessions** (worktree + agent + log + diff + Approve/Discard), with the same files as the Swift app.

## Out of scope

Persistent Attention from bell/silence (here only the event is emitted; the list comes in T3). Bots that start Sessions (T5). Libgit2.

## Sources to port

`TerminalSession.swift`, `TerminalStore.swift`, `TerminalCommandBuilder.swift`, `TerminalActivity.swift`, `AgentProvider.swift`, `AgentDetector.swift`, `AgentProcess.swift`, `ProcessGroup.swift`, `WorktreeSession.swift`, `WorktreeService.swift`, `Git.swift`, `SessionStore.swift`; tests `TerminalCommandBuilderTests`, `TerminalStoreTests`, `WorktreeSessionTests`, `AgentProviderTests`, `AgentSessionTests`, `ByteRoundTripTests`. Claude's full-screen renderer: bot spec §12.

## Data

`terminals/<projectID>.json` (without scrollback), `terminal-settings.json`, `agents.json`, `sessions.json`, `logs/<sessionID>.log`: Swift formats.

## Rust

- `pty/`: our own module on `portable-pty` (not a plugin as the only dependency). Spawn in a process group, `TERM=xterm-256color`, `TERM_PROGRAM=Cortex`, initial size **before** the program starts, resize, UTF-8 never cut in the middle of a character, gentle close (SIGHUP → SIGTERM → SIGKILL).
- PTY bytes to the UI on a **Channel** (batched ~8 ms), input from the UI via `invoke`.
- `agents/`: registry (`agents.json`), PATH detection through the login shell, dangerous flags refused as Swift does.
- `sessions/`: `git worktree add` on branch `cortex/<slug>`, agent in the worktree, log on a Channel and to a file, structured `git diff`, Approve = `merge --no-ff` into the starting branch, Discard = removal of worktree and branch, with the same checks as Swift (dirty repo, conflicts).
- Lock: a terminal with an editing agent and a Session take the `WorkspaceEditLock` (owners `terminale <id>`, `sessione <id>`).

Commands: `open_terminal(projectId, program, workspace, onData: Channel<Bytes>) -> TerminalId`, `write_terminal(id, data)`, `resize_terminal(id, cols, rows)`, `close_terminal(id)`, `reopen_terminal(id)` (agent with `--resume`), `list_terminals(projectId)`, `start_session(projectId, prompt, agentId, onLog: Channel) -> Session`, `list_sessions(projectId)`, `session_diff(sessionId) -> Diff`, `approve_session`, `discard_session`, `list_agents`, `detect_agents`. Events: `terminal-activity { id, kind: bell | silence8s | exited }`, `sessions-changed`, `lock-changed`.

## Frontend

- **Terminal** tab next to Chat in the pane; several terminals per project (list in bar 2 › Agents). xterm.js 6, WebGL addon if it holds up, **automatic fallback to the DOM** at the first error or with the switch in Settings › Terminal. No transparency.
- **⇧Enter = ESC+CR**. Reopen with `--resume`. Copy/paste, search, font size from the theme.
- Bar 2 › **Agents**: Running, **Sessions** (state, branch), open terminals.
- **Session** pane: steps/log, **diff** in blocks per file, clear **Approve** and **Discard** (confirmation on Discard).
- Chat (T1): the workspace can now be a Session created here; the «merged/discarded» notice becomes real.

## Acceptance criteria

1. `cargo test`: command building like `TerminalCommandBuilder` (cases from the Swift tests), PTY with `/bin/sh` in `/tmp` (echo, resize, a 4-byte UTF-8 character split across two reads, a close that leaves no children), life cycle, ⇧Enter → `\x1b\r`.
2. `cargo test` on git in a fixture repo in `/tmp`: create a Session, the fake agent changes a file, expected diff, Approve merges with `--no-ff`, Discard removes worktree and branch; a dirty repo and a conflict produce readable errors.
3. `terminals/`, `sessions.json`, `agents.json` files written by Tauri are read by the decoders ported from Swift and vice versa (fixtures).
4. vitest: simulated WebGL → DOM fallback; ⇧Enter; Session list and buttons.
5. Smoke `CORTEX_SMOKE=terminal`: opens `/bin/sh` in the fixture project, writes `echo cortex-ok`, reads the output from the Channel, closes; `CORTEX_SMOKE=session` with a fake agent: creates, diffs, approves in a fixture repo.
6. Check by hand (if the Mac is free, only the window): WebGL or DOM, no visible ghosting with the output of a fake agent.

## Risks

WebGL in WKWebView (xterm #5847); PTY and process groups; Claude's full-screen renderer (size at startup); merge with the repo's hooks.
