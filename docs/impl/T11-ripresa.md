# T11: pick up where you left off

*Implementation spec, rev. 1, 6 Dec 2026. Common rules: `00-regole-comuni.md`. Depends on T10a (pause and limit of the terminals). Francesco's request: «una configurazione dei repo aperti etc., così quando riparte si riparte da lì» (“a configuration of the open repos etc., so that when it restarts it restarts from there”).*

*The UI was Italian at the time; the labels below are given in English (see `tauri/UI.md`, glossary).*

## Goal

Reopening Cortex you find everything as it was: the window, the place you were in (project, bot or page) and, for every project and bot, the tab, the chat, the file, the terminal and the Session you had in front of you. Restoring a state starts no process by itself.

## Starting state (established on the T9 code)

- Remembered:
  - the list of projects (`projects.json`);
  - `tauri-settings.json` with theme, variant, bar 2 closed or open and `lastLocation`, which however knows **only** `{ kind: "project", id }` (`settings.rs`, `state/store.ts` `initialSelection`);
  - opening a project, the last active chat (`state/chats.ts`);
  - the terminal records, without scrollback: the process restarts only when the tab is opened.
- Not remembered:
  - bot, All bots, Attention and Running as the last place: `Selection` has five kinds of them (`state/store.ts`), `lastLocation` only one;
  - per project: the pane tab (Chat · Terminal · Files · Agents · Session), the bar 2 tab, the open file, the file next to the chat, the selected terminal, the open Session;
  - size and position of the window, always 1280×820 (`lib.rs`, `WebviewWindowBuilder`).
- If Cortex runs with `CORTEX_DATA_DIR` under `/tmp`, everything is lost when the Mac restarts. No notice says so.

## Out of scope

- Terminal scrollback: stays without, as in Swift and T2.
- Scroll position and cursor inside chats and files. The chat reopens at the bottom, the file at the top. It can be done later.
- Several windows and named workspaces («profiles»).
- Syncing between different Macs.

## Data

New file `<data>/tauri-state.json`, separate from `tauri-settings.json`: settings are choices, state changes all the time. Atomic write, batched (500 ms after the last change and on close), format as in the common rules:

```json
{
  "version": 1,
  "window": { "x": 120, "y": 80, "width": 1440, "height": 900, "maximized": false, "fullscreen": false },
  "location": { "kind": "project", "id": "<UUID>" },
  "projects": {
    "<projectID>": {
      "pane": "terminal",
      "sidebarTab": "chat",
      "chatID": "<UUID>",
      "terminalID": "<UUID>",
      "sessionID": "<UUID>",
      "file": "docs/impl/T10a-chat-terminale.md",
      "sideFile": "README.md",
      "liveTerminals": ["<UUID>"]
    }
  },
  "bots": { "<botID>": { "pane": "chat", "sidebarTab": "chat", "chatID": "<UUID>", "file": "SOUL.md" } }
}
```

- `location.kind`: `project | bot | bots | attention | running | none`, that is the same cases as `Selection`.
- `file` and `sideFile` are **relative** to the folder of the project or bot. Never absolute, never outside the folder (same boundary checks as the T4 files).
- `liveTerminals`: the agent terminals that were alive at close (used by «Reopen the terminals», below).
- **Migration:** if `tauri-state.json` is missing, `location` comes from `lastLocation` of `tauri-settings.json`. From there on the state wins. `lastLocation` is still read but no longer updated (a comment in the code says so). This way an earlier version of Tauri does not break.
- Unreadable file: backup next to it, and start again from the defaults (common rule). Unknown keys ignored, entries of projects or bots that no longer exist removed at the next write.
- Read-only (protected or non-writable data folder): the state stays in memory, as the settings already do (`sessionOnly`).

## Restore at startup

Every reference is checked before use. If it does not hold, fall back to the level above **without error dialogs**, with at most a discreet line in the pane.

| Saved | If it is gone | Opens |
|---|---|---|
| project or bot in `location` | removed | the first project, then nothing (as today) |
| `chatID` | deleted or archived | the project's last active chat; an archived one opens anyway if it exists |
| `file` | moved or deleted | Files tab with the tree and the line «`<file>` is gone» |
| `terminalID` | record closed | Terminal tab with the list |
| `sessionID` | merged or discarded | Chat tab; the Session stays in the list with its state |
| `pane: "session"` without a Session | — | Chat tab |
| `window` | outside every screen (monitor unplugged) | centered on the main screen, with the same size reduced to the screen |

- **No process restarts by itself.** The terminals that were alive come back as «paused · restart» (T10a's `stopReason` becomes `restart`), each with Reopen. Claude resumes with `--resume`, shells open a new shell.
- **«Reopen the terminals that were live»**: Settings › Terminal, off by default. On, at startup the `liveTerminals` list restarts, up to T10a's limit and in order of last activity, only when that project is opened and not at app startup. Those beyond the limit stay paused.
- No chat restarts by itself: a turn interrupted by the close stays interrupted, as today.
- The window opens **already** in the saved position and size, without jumping: they are read from Rust before `WebviewWindowBuilder`, not afterwards from the UI. Maximized and full screen are restored.

## Notice about the data folder

- Settings › General shows the path of the data folder, with «Show in Finder».
- If the path is under `/tmp`, `/private/tmp` or `$TMPDIR`, a yellow line in Settings and a closable banner at the first start of every launch: «Cortex is using a temporary folder (`<path>`): projects, chats and state are lost when the Mac restarts.» The banner does not appear in the smokes (`CORTEX_SMOKE`).

## IPC

- `load_state() -> AppStateFile`, inside `BootInfo` for the first draw, in a single round trip.
- `update_state(patch: AppStatePatch)`: batched on the Rust side. The UI calls it at every change of selection, tab, chat, file or terminal. No polling.
- Rust saves the window geometry with the window events (`Moved`, `Resized`, batched) and on close. The UI does not touch it.
- Types in `ipc/types.ts` and examples in `ipc-samples/`, as the rules say.

## Interface

- No new element, except the «Reopen the terminals that were live» switch, the line about the data folder and the `/tmp` banner.
- Switching project brings the pane back where you left it **in that project**, not on the other's tab. This also holds without a restart, and it is the most visible change.
- Labels from the T9 glossary.

## Acceptance criteria

1. **Full round trip, Rust test.** The state with every key is written and read back identical. Unknown keys ignored. Unreadable file → backup and defaults. Absolute paths or paths with `..` in `file` refused.
2. **Migration.** Without `tauri-state.json` and with `lastLocation` set, the initial `location` is that project. After the first write the state exists, and `tauri-settings.json` was not rewritten because of it.
3. **Restore per project, vitest.** Project A on Terminal with terminal T, project B on Files with file F. Going from A to B and back brings back T and F. The same after a «restart» (new store with the saved state).
4. **Fallbacks.** For every row of the «if it is gone» table, a test: no error dialog, the right level opens, at most one line.
5. **No process at startup.** With two terminals in `liveTerminals` and the switch off: zero PTY processes after startup and after opening the project, and the two terminals are «paused · restart». With the switch on and limit = 1: on opening the project a single process starts, the one with the most recent activity, and Claude with `--resume <id>` (argv of the fake).
6. **Window.** The saved geometry is applied before showing the window (test of the function that chooses the geometry). A screen that is gone → window centered on the main one, size reduced to the screen. Maximized → maximized.
7. **Temporary folder.** With `CORTEX_DATA_DIR=/tmp/...` the line in Settings is always there. The banner is there outside the smokes and missing with `CORTEX_SMOKE`.
8. **Smoke `CORTEX_SMOKE=restore`**, two starts with the same `CORTEX_DATA_DIR` in `/tmp`.
   - The first selects a fixture project, opens Files on a file, opens a `/bin/sh` terminal and leaves it alive, moves and resizes the window, then exits.
   - The second prints `{"smoke":"ok","location":"project","pane":"files","file":true,"terminalsLive":0,"terminalsPaused":1,"windowRestored":true}` and exits with 0.
9. The T0–T10b smokes stay green. Standard verification of `00-regole-comuni.md`.

## Risks

- **Too many writes**: every click changes the state. Writes are batched in Rust, and a test counts at most one write per burst of 50 changes in 200 ms.
- **Stale references** that open the wrong things. Every reference is checked, and the fallback table is the contract.
- **Window off screen** with several monitors: compared with the current screens from Rust before showing it.
- **Reopening processes by mistake**: this is the non-negotiable point. The tests measure it by counting processes, not by reading the code.

## Release and processes

As in T9 and T10a: do not close Francesco's Release instance and do not touch its processes. If the bundle is in use, build in `src-tauri/target/release-t11/`.
