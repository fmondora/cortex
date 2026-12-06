# T1: projects and stable project chats

*Implementation spec, rev. 1, 5 Dec 2026. Common rules: `00-regole-comuni.md`. Priority: **chats come before bots** (bot spec rev. 2, §5).*

## Goal

Bring the project chats of Swift round 11 to Tauri, **reliable in every case** and with the interaction of Claude Desktop (plan §5.2). Same files on disk as the Swift app, so one can switch between the two.

## Out of scope

Terminal and Sessions (T2: in T1 the workspace can be an **already existing** Session in `sessions.json`, only read). Persistent Attention (T3). File tree, @file, side-by-side opening (T4). Bots (T5). CLIs other than Claude for chats (they stay as today: Claude only).

## Sources to port (read, do not modify)

`Cortex/Models/Conversation.swift`, `Cortex/Stores/ConversationArchive.swift`, `Cortex/Stores/ConversationStore.swift`, `Cortex/Services/ClaudeChatRunner.swift`, `Cortex/Services/ClaudeStreamParser.swift`, `Cortex/Services/ChatContextSummary.swift`, `Cortex/Models/ChatPermissions.swift`, `Cortex/Stores/ChatPermissionStore.swift` (if it exists), `WorkspaceEditLock` (look for it), `Cortex/Services/ProcessGroup.swift`, `Cortex/Models/WorktreeSession.swift`, `Cortex/Stores/ProjectStore.swift`. Tests as the specification of the behavior: `CortexTests/ChatStabilityTests.swift`, `ConversationStoreTests.swift`, `ClaudeStreamParserTests.swift`, `ClaudeStreamFixture.swift`, `ClaudeFailureSamples.swift`, `ChatPermissions*Tests.swift`, `WorkspaceEditLockTests.swift`, `ProjectStoreTests.swift`.

## Data (identical to Swift)

```
<data>/projects.json
<data>/chat-permissions.json
<data>/conversations/<projectID>/index.json      {version, projectID, chats: [ChatSummary]}
<data>/conversations/<projectID>/<chatID>.json   {version, conversation}
<data>/conversations/<projectID>.json            # old format: migrated once, backup <projectID>.pre-v11-<stamp>.bak.json
<data>/sessions.json                             # read-only in T1
```

Same versions (`chatVersion`, `indexVersion`), same dates (the chat with `.iso8601`, the index with fractional seconds like `indexEncoder`), same key order, same backups for corrupt files or files of a newer version, the index rebuilt from the files if missing or broken. While text is streaming, it is saved at most every 2 s; at startup a `streaming` message becomes `interrupted`.

## Rust: modules

```
src-tauri/src/
  projects.rs           # + add/remove/rename/set_theme, watcher on projects.json (notify, debounced)
  chat/archive.rs       # file per chat, index, migration, backups
  chat/model.rs         # Conversation, Message, Tool, Failure, ChatMode, ChatWorkspace, ChatPermissions
  chat/runner.rs        # argument building, spawn in a process group, cwd, timeout, stop
  chat/stream.rs        # stream-json parser (port of ClaudeStreamParser), domain events
  chat/summary.rs       # local summary for «Restart with a summary» and «Duplicate»
  chat/permissions.rs   # chat-permissions.json, Bash and mcp__server(__tool) rules
  lock.rs               # WorkspaceEditLock per canonical path, visible owner, guaranteed release (Drop)
  sessions.rs           # reading sessions.json (for the workspace)
```

- Executable: `CORTEX_CLAUDE_BIN` if set, otherwise `claude` looked up in the login shell's PATH (like `AgentDetector`, without printing the environment).
- Arguments **like `ClaudeChatRunner`**: `-p`, `--output-format stream-json --verbose --include-partial-messages`, `--session-id <uuid>` on the first turn and `--resume <uuid>` after, `--permission-mode` from the mode (Read `default`, Plan `plan`, Edit `acceptEdits`), `--tools`/`--allowedTools`/`--disallowedTools` as Swift does, `--setting-sources`, `--model` if set, MCP rules as in round 9. Prompt via stdin or argument as Swift does.
- Process in **its own group**; Stop = SIGTERM to the group, SIGKILL after 1.5 s; the text that arrived stays.
- **Inactivity timeout** 120 s (a single timer re-armed at every event): the turn goes to «stuck?» with Stop or Wait.
- Lock: in Edit the chat takes the lock of the working folder; if it is taken, the turn runs **read-only** and says so. Release guaranteed on end, Stop, crash, SIGKILL. Owner: `chat <id>` (in the future `terminale`, `sessione`, `bot`).

## `invoke` commands

| Command | Signature |
|---|---|
| `add_project` | `(path: String) -> Project` (folder picker: `tauri-plugin-dialog`) |
| `remove_project` / `rename_project` / `set_project_theme` | `(id, …) -> Project` / `()` |
| `list_chats` | `(projectId) -> ChatIndex { chats: Vec<ChatSummary>, warnings: Vec<String> }` |
| `load_chat` | `(projectId, chatId) -> Conversation` |
| `create_chat` | `(projectId, opts: { mode?, workspace? }) -> ChatSummary` |
| `rename_chat` / `archive_chat` / `unarchive_chat` | `(projectId, chatId, …) -> ChatSummary` |
| `duplicate_chat` | `(projectId, chatId) -> ChatSummary` (new session id + summary) |
| `set_chat_mode` / `set_chat_workspace` | `(projectId, chatId, …) -> ChatSummary` (workspace change only on confirmation, no automatic change) |
| `send_message` | `(projectId, chatId, text, onEvent: Channel<ChatEvent>) -> TurnId` |
| `stop_turn` | `(chatId)` |
| `allow_denied` | `(projectId, chatId, rule: PermissionRule, scope: Chat \| Project)` → adds the rule and reruns the turn |
| `restart_with_summary` | `(projectId, chatId)` → new Claude session with the local summary |
| `lock_status` | `(path) -> Option<LockOwner>` |

`ChatEvent` (on the Channel, in order): `TurnStarted { turnId, readOnlyBecauseLocked }`, `TextDelta { messageId, text }`, `ToolStarted { tool }`, `ToolFinished { tool }`, `PermissionDenied { denial }`, `Stalled`, `Failed { failure }`, `Finished { status }`.

Events: `projects-changed`, `chats-changed { projectId }`, `lock-changed { path, owner }`.

## Frontend

- **Bar 2 › Chat**: **+ New chat** (one click), 3–5 recent chats by last activity, a collapsible **Archived** (automatic archiving after 4 days of inactivity, *default, changeable*), menu Rename / Archive / Duplicate, a dot while it is answering. Opening a project reopens its last chat. Title from the first message.
- **Chat pane** (plan §5.2): a composer that grows (up to ~40% of the height), **Enter sends, ⇧Enter starts a new line**, IME composition respected (no sending during composition), the user's message visible **immediately**, Stop always active during a turn.
- **Streaming without jumps**: the already closed blocks of a message are cached and not parsed again; only the tail updates; updates batched per frame (`requestAnimationFrame`). Long list virtualized (`@tanstack/react-virtual`) beyond ~200 messages.
- **Tools** of the turn in one closed row «▸ N tools used», expandable.
- **Scroll anchored at the top**: follows the bottom only if you were already at the bottom; otherwise «↓ new messages» appears.
- **Denials**: one box, once, under the right message, **Allow** (for this chat / for the project) and **Later**.
- **Readable errors** with an action: CLI missing, login expired, network down, process dead, malformed JSON, Claude session gone («Restart with a summary»), «stuck?» after 120 s.
- **Discreet footer**: «folder: <project or Session> · <mode> ▾», with the lock owner if the chat is read-only because of a lock. A notice (without automatic change) if the workspace's Session was merged or discarded.
- **Bar 1 / projects**: add project (+ at the bottom of the Projects section), remove, rename, theme per project (Theme row in bar 2 now editable).
- Everything that writes respects T0's `writable`: when read-only the chat can be **read** but not sent, and it says so.

## Fake CLI for the tests

`tauri/src-tauri/tests/fixtures/fake-claude` (executable script, `sh` only): reads `FAKE_CLAUDE_SCENARIO` and writes on stdout stream-json lines taken from the samples of the Swift tests. Minimum scenarios: `ok`, `tools`, `denial`, `session_missing`, `silence` (writes nothing), `crash` (exits 1 halfway), `malformed`, `login_expired`, `slow` (one delta every 50 ms for 20 KB). Records argv and cwd in `FAKE_CLAUDE_LOG` to check `--session-id`/`--resume`, mode, tools and folder. The «CLI missing» case uses a path that does not exist.

## Acceptance criteria (= bot spec §5, as tests)

Rust (`cargo test`, fake CLI, fixtures in a tempdir under `/tmp`):

1. **Multiple chats**: 3 chats in the same project, alternating turns: separate histories and session ids, no answer in the wrong chat.
2. **Persistence**: closing during a stream (fake process killed) and reopening: chats, titles and histories intact, message `interrupted`; corrupt file → backup and the other chats stay; missing or broken index → rebuilt; migration from the single file with a `pre-v11` backup, no message lost, idempotent.
3. **Swift compatibility**: fixtures written in the Swift format (also taken from the Swift tests) are read; the files Tauri writes have the same keys, the same order and the same date format (comparison with an expected file).
4. **Resume**: first turn `--session-id`, later turns `--resume` with the same id, also after a «restart» (new instance of the store); `session_missing` → error with «Restart with a summary», which starts a new session with the summary.
5. **Workspace**: the process runs in the folder shown (cwd recorded by the fake); a merged/discarded Session produces the notice and no change without confirmation.
6. **Permissions and denials**: a denial produces a single event under the right message; `allow_denied` adds the rule and the rerun turn has it in its arguments; project rules apply to new chats, they do not change existing ones.
7. **Lock**: two chats in Edit on the same folder: the second is read-only and says so; the lock is released on end, Stop, `crash` and SIGKILL of the fake.
8. **Errors**: every error scenario produces a `Failed` with a kind and a hint; `silence` produces `Stalled` after the timeout (in the tests a shorter timeout via configuration); Stop ends within 2 s and keeps the text.
9. **Concurrency**: 3 chats streaming together (`slow`) all finish, events ordered per chat.

Frontend (vitest):

10. Enter / ⇧Enter / IME composition; composer that grows; user message visible immediately.
11. Scroll: follows the bottom only if at the bottom; «↓ new messages» otherwise.
12. Tools grouped; a single denial box with Allow/Later.
13. **Streaming bench**: a 20 KB message in 400 deltas: average work per update **< 2 ms** and maximum < 8 ms in the render of the tail (measured with `performance.now` in vitest), no re-parsing of already closed blocks (counter of calls to the parser).

Live smoke:

14. `CORTEX_DATA_DIR=/tmp/cortex-tauri-t1 CORTEX_CLAUDE_BIN=<fake> FAKE_CLAUDE_SCENARIO=tools CORTEX_SMOKE=chat src-tauri/target/debug/cortex-tauri`: the frontend creates a chat in the fixture project, sends «ciao» (“hello”), waits for `Finished`, reloads the chat from disk and prints `{"smoke":"ok","chatFile":true,"messages":2,"tools":N,"resumeNext":true}`; exit 0 within 30 s. The smoke code exists only in debug builds.

## Risks

- Subtle differences in the format of dates or UUIDs between Swift and serde: covered by criterion 3.
- `--include-partial-messages` and stream-json formats change between CLI versions: the parser ignores unknown types, as Swift does.
- Login shell to find `claude`: slow or noisy; done once, in the background, with a timeout.
- Several chats streaming: one Channel per turn, no global lock held during I/O.
