# T10a: the chat that becomes a terminal, a limit on agent processes, the busy folder

*Implementation spec, rev. 1, 6 Dec 2026. Common rules: `00-regole-comuni.md`. Follow-up: `T10b-terminale-tema.md` (colors and your messages), which uses the `--settings` file and the step zero of this spec. Francesco's requests: «perché una chat non può essere anche terminale?» (“why can't a chat also be a terminal?”), «per non avere 1000 processi claude attivi» (“so as not to have 1000 claude processes running”), «se ci sono due processi nello stesso repo sono su worktree diversi?» (“if there are two processes in the same repo, are they on different worktrees?”).*

*The UI was Italian at the time; the labels below are given in English (see `tauri/UI.md`, glossary).*

## Goal

1. **A chat is a Claude session, with two views.** The same conversation opens as Chat (rendered by Cortex) or as Terminal (Claude Code's TUI in the PTY). You switch from one view to the other without losing the thread, because underneath there is the same session-id.
2. **A limit on live agent processes.** An agent idle for too long pauses by itself, and beyond a threshold no more are opened without pausing the most idle one. Paused means the process is closed and the record stays: «Reopen» resumes with `--resume`.
3. **Two agents in the same repo work on different worktrees, unless explicitly chosen.** If the folder is busy, the first proposal is a new Session.

## Starting state (established on the T9 code)

- Chat: `Conversation.claude_session_id` + `session_started` (`chat/model.rs`). Every turn is a `claude -p` that **exits at the end of the turn** (`chat/runner.rs`): an idle chat keeps no live process.
- Terminal: `TerminalRecord.claude_session_id` + `claude_session_used`, `ClaudeLaunch::{New, Resume, ContinueLatest}` (`terminal/model.rs`). `interactive_arguments` passes `--session-id` / `--resume` / `--continue` (`terminal/command.rs`). New Claude terminals are born with a lowercase uuid already (`terminal/store.rs`).
- An agent terminal **stays alive until it is closed** or until the agent exits. There is no close for inactivity: the 8 s silence (`PtyEvent::Silence`) only serves Attention.
- So the processes to limit are the **agent terminals**, not the chats.

## Out of scope

- Reading Claude Code's transcripts (`~/.claude/projects/…/<id>.jsonl`). The ban of `00-regole-comuni.md` and T9 stays, and the format is declared internal (see «Text of the turns in the terminal»).
- Codex, Qwen, Grok and Gemini as chats: the chat runner is Claude only. Their terminals do fall under the limit of part 2.
- Bot chats (bots already have «Concurrent bots» with the queue).
- Chat and terminal alive **together** on the same session.
- Plain shells as chats.
- Terminal colors, Claude's theme, marks on your messages: they are in T10b.

## 0. Step zero (before the rest, result in the README of `tauri/`)

Checked with the documentation and with a run by hand of the real CLI, done by Francesco or with the Mac free, with test `HOME` and `CLAUDE_CONFIG_DIR` in `/tmp`. It holds for T10b too.

1. `--settings` with a `hooks` block, in interactive mode.
2. The user's hooks stay active: they add up with the ones of `--settings` instead of being replaced.
3. Interactive `--resume <id>` resumes a session born with `-p`.
4. `--resume <id>` works when started from a folder (worktree) other than the one the session was born in.
5. (for T10b) `--settings` with `"theme": "light-ansi"` / `"dark-ansi"`.
6. (for T10b) A custom Claude theme can redefine the background or the color of the user message, and can be loaded without writing in `~/.claude` (plugin with `--plugin-dir` or other).

Every point that does not hold has a written fallback: placeholder without text (1, 2), pause on silence (1, 2), «Restart with a summary» (4), palette without Claude's theme (5), xterm decorations (6).

## 1. Chat ⇄ Terminal

### Model

- A **Claude session** (session-id, compared case-insensitively) has at most **one live owner** at a time: a running chat turn or a live terminal. The owner registry lives in memory, in Rust (`claude_session/owner.rs` or similar), with guaranteed release (`Drop`) when the process ends, is stopped, crashes or gets SIGKILL. Reason, from the documentation: two processes on the same session write to the same transcript, and on resume «messages from one of them can be missing» (code.claude.com/docs/en/sessions). `--fork-session` is not needed here, because the conversation must stay one.
- Sessions created with `-p` do not appear in the `/resume` picker nor in `--continue`, but they can be resumed by id (same page). Cortex always resumes by id. Step zero checks that an interactive `claude --resume <id>` resumes a session born with `-p`.
- **Chat ↔ terminal link**: new optional key `chatID` in `TerminalRecord`. If missing, the behavior is today's. Swift ignores keys it does not know: check it with a fixture.
- **Spans in the terminal**: new optional key `terminalSpans` in `Conversation`, a list of `{ terminalID, startedAt, endedAt? }` in ISO 8601. It is used to draw the placeholder in the chat (below). The `Message` format does not change.

### Behavior

- **«Continue in terminal»** (a chat action, in the chat menu and in the footer):
  - opens a Claude terminal linked to the chat, in the **same working folder** (project or Session);
  - starts `Resume(id)` if `session_started`, otherwise `New(id)` with the chat's id;
  - uses the same mode: `--permission-mode` (Read `default`, Plan `plan`, Edit `acceptEdits`) and `--model` if set. Allowed/disallowed tools are not passed, because in the terminal Claude asks;
  - in Edit it takes the `WorkspaceEditLock` as in T2 (owner `terminale <id>`);
  - brings the pane to the Terminal tab and opens a span in `terminalSpans`.
  - If a turn is running: a clear refusal, «Turn running: wait for it to finish or Stop». No automatic wait.
- **While the terminal is alive**, the chat shows at the bottom a box «Open in the terminal · Go to terminal · Back to chat», with the composer disabled. `send_chat` on that session answers `CortexError { kind: "sessionBusy" }`, with the owner.
- **«Back to chat»** (from the box in the chat or from the terminal's header): gentle close of the PTY (SIGHUP → SIGTERM → SIGKILL, as in T2), then release of the owner and of the lock, the span closed, composer active. The next turn starts with `-p --resume <id>`. If the agent exits by itself (`/exit`, crash), the same happens without a click.
- **Claude terminal opened from scratch** (+ New terminal › Claude Code): at the first line sent (`claude_session_used = true`) Cortex creates a `Conversation` with the same `claudeSessionID` and `session_started = true`. The title is the terminal's, renamable, and the span is open. From there it is a chat like the others. Old records with `ContinueLatest` (without an id) are not linked.
- **Chat list** (bar 2 › Chat): a chat with a live terminal has the `SquareTerminal` icon instead of the chat's. A click opens the Terminal tab on that terminal. The others open as today.
- **Placeholder in the chat** for every span: a discreet line between the messages, «In the terminal · 11:25–11:52». Below, small: «The turns of this span are in the Claude session: you see them by reopening the terminal.» A span still open says «In the terminal since 11:25». The local summary of «Restart with a summary» notes that there are spans without text.
- **Chat footer**: if the last turn was in the terminal, «last turn: terminal». The terminal's permissions were Claude's interactive ones, not Cortex's rules.

### IPC

Commands:
- `continue_in_terminal(chatId, onData: Channel<Bytes>) -> TerminalId`
- `return_to_chat(chatId)`
- `claude_session_owner(claudeSessionId) -> Option<SessionOwner>`

Rare event: `session-owner-changed { claudeSessionId, owner }`. `ChatSummary` carries `liveTerminalId?` and `TerminalRecord` carries `chatId?`. Types and examples go in `ipc-samples/`, as the rules say.

### Text of the turns in the terminal: with hooks, not with the transcript

What Claude Code's documentation says (checked on 6 Dec 2026):
- The format of the transcripts `~/.claude/projects/…/<id>.jsonl` is **internal** and changes between versions: «scripts that parse these files directly can break on any release» (code.claude.com/docs/en/sessions). So the file is not read, not even with an exception to the ban.
- The official way to read the messages is the Agent SDK (`getSessionMessages()`), but it needs Node or Python next to the app. Not adopted in T10a.
- Hooks get `session_id` as input. `UserPromptSubmit` gets the prompt, `Stop` gets `last_assistant_message` (code.claude.com/docs/en/hooks). `--settings <file-or-json>` adds keys for a single run (code.claude.com/docs/en/cli-reference).

To do (*default, changeable*):
- The Claude terminal linked to a chat starts with `--settings <file in <data>/hooks/<terminalID>.json>`. The file declares two hooks, `UserPromptSubmit` and `Stop`, that run `cortex-hook`, a small executable in the bundle with no network. `cortex-hook` appends a JSON line (`kind`, `sessionId`, text, time) to `<data>/terminal-turns/<terminalID>.jsonl`. Cortex reads that file, which is **its own**, when the span closes, and puts the turns in the chat as messages with the optional key `via: "terminal"`. The tools used and the permissions are not captured: the span's placeholder stays and says «text of the turns, not the steps».
- **Step zero, before writing the rest:** prove with the fake CLI and with the documentation that (a) `--settings` accepts a `hooks` block in interactive mode and (b) the user's hooks stay active, that is they add up instead of being replaced. Point (a) is not stated explicitly: it is inferred from a sentence about `--bare` in code.claude.com/docs/en/headless. If either does not hold, no capture: the placeholder stays and the README explains why.
- If `cortex-hook` fails or the file is missing, the chat shows the placeholder. Hooks never block Claude: they exit with 0 even if the write fails.

## 2. Limit on agent processes

### Rules

- **Only live agent terminals count** (Claude, Codex, Qwen, Grok, Gemini). Shells do not: they can run a long build without writing anything. Chat turns do not either: they are short, end by themselves, already have Stop and the timeout. They are visible, though, in the «Running» count.
- **Pause for inactivity.** An agent terminal pauses when it has been waiting for you for N minutes (default **30**, Settings › Terminal, from 5 to 240 or «never») and meanwhile is **not** the visible tab in a focused window. The pause is a gentle close, like «Back to chat», and the record has `stopReason: "idle"`.
  - **Claude:** «waiting for you» comes from the official hooks, injected with the same `--settings` of part 1. The count starts from `Stop` (end of the answer) or from `Notification` with the `idle_prompt` matcher, which fires about 60 s after the answer if you have not written anything. It resets with any input or with `UserPromptSubmit`. With `Notification` / `permission_prompt` the terminal is waiting for a permission: an Attention is created and the count starts from there. While Claude works (`UserPromptSubmit` arrived and no `Stop`) the terminal **never pauses**, even if it is silent.
  - **Without hooks** (the other agents, or a failed step zero): N minutes without output bytes and without input. While it works, the TUI updates the spinner, so silence should mean it is waiting for you. It is a hypothesis, to be verified.
- **Limit.** At most **6** live agent terminals in the whole app (Settings › Terminal, from 1 to 20). The documentation sets no limit on processes or sessions per machine: the limit is Cortex's choice. For parallel work the documentation recommends separate worktrees, and in Cortex these are the Sessions. If one is opened beyond the limit:
  - the most idle among those silent for at least 60 s and not visible pauses (`stopReason: "limit"`). Short notice: «Paused "Claude Code 2" (idle for 14 min) · Reopen»;
  - if they are all active (output in the last 60 s), **nothing is closed**. Error `agentLimit` with the list and «Stop» next to each. Never kill an agent that is working.
- **Open Attention** on a terminal that pauses (bell, waiting for you): the Attention stays and its text becomes «Paused while it was waiting for you · Reopen». Resuming rebuilds the context, but a pending permission request may have been lost: the text says so.
- **Reopen** uses `Resume(id)` for Claude and today's command for the others. If the terminal is linked to a chat, reopening it opens a new span.
- `stopReason` (`idle | limit | user | exited`) is an optional key in `TerminalRecord`. The new settings (`agentIdleMinutes`, `maxLiveAgents`) go in `terminal-settings.json`: if the Swift app rewrites that file, it loses them and the defaults come back. Document it.

### Interface

- Bar 2 › Agents › Terminals: state «paused · idle» or «paused · limit», with Reopen.
- «Running»: «Live agents: 3 of 6», plus the running chat turns.
- Settings › Terminal: the two items, with a line explaining that a pause does not lose the conversation.
- The new labels go through the T9 glossary (`tauri/src/ui/labels.ts`): «Paused», «Continue in terminal», «Back to chat».

## 3. Busy folder: a new Session first

### Starting state

- Chat in Edit with the folder busy: the turn runs **read-only** and says so (T1).
- Agent terminal with the folder busy: confirmation, and with `force` it starts **without a lock** (`terminal/store.rs`, `open`). From there Cortex cannot stop it from writing.
- Sessions are born only with a prompt and an agent (`start_session`) or from a pipeline (`create_for_pipeline`). There is no «empty» Session to use as a working folder.

### To do

- **`create_workspace_session(projectId, title) -> Session`**: worktree `cortex/<slug>` from the current branch, without an agent, with the same checks as `create_session` (git repo, unique names). The title comes from the chat or the terminal. Approve and Discard work as for the other Sessions.
- **Agent terminal confirmation** with the folder busy because of `<owner>`. Three buttons, in this order:
  1. **«Open in a new Session»** (default, Enter): creates the Session and opens the terminal there, with the worktree's lock;
  2. «Start anyway in the project folder» (today's `force`), with the text «Two agents will be able to change the same files»;
  3. «Cancel».
- **Chat in Edit with the folder busy**: before the turn, a line with «Use a new Session» (default) and «Read-only for this turn». There is no option to write without a lock: the chat goes through Cortex's runner, so the lock really holds.
- **Changes not saved in git**: the worktree is born from `HEAD`, so the uncommitted changes in the project folder are not there. If the folder is dirty, the confirmation says so in one line («3 changed files are not in the new Session»). No automatic stash or copy.
- **Project without git**: no Session. «Start anyway» or read-only remain, as today, and a text explains why the Session is missing.
- **A chat already started does not change folder silently.** Claude stores sessions per working folder, and step zero checks whether `--resume <id>` works from another folder. If it works, the chat moves to the Session and resumes. If it does not, it moves to the Session with «Restart with a summary»: a new Claude session in the worktree, and the old chat stays as it was. A chat not yet started just changes folder.
- The same holds for «Continue in terminal» (part 1): the terminal inherits the chat's folder. If that folder is busy because of someone else, the confirmation above applies.

## Fake CLI

Extend `tests/fixtures/fake-claude` with an interactive mode (without `-p`), which:
- records argv and cwd in `FAKE_CLAUDE_LOG`;
- prints a prompt and echoes the lines;
- exits on `/exit`;
- with `FAKE_CLAUDE_SPINNER=1` writes a character every 200 ms;
- otherwise stays silent when idle;
- if it gets `--settings <file>`, records it in the log and runs the commands of the declared hooks (`UserPromptSubmit` at every line, `Stop` after the echo, `Notification` with `idle_prompt` after `FAKE_CLAUDE_IDLE_MS`), with a JSON on stdin like the documented one (`session_id`, `prompt`, `last_assistant_message`).

Short durations in the tests with an injectable clock or with settings in seconds only in test builds.

## Acceptance criteria

1. **Step zero** written in the README, point by point, with the outcome and the chosen fallback.
2. **Continue in terminal.** Chat with `session_started`: the fake's argv contains `--resume <id>` and `--permission-mode` according to the mode, the cwd is the chat's working folder, the record has `chatID`, there is an open span. `send_chat` answers `sessionBusy`. New chat: `--session-id <id>`.
3. **Back to chat.** The PTY closes without leaving children, the owner and the lock are released, the span closes. The next turn has `-p --resume <same id>`. Same result when the fake exits by itself with `/exit`, crashes or gets SIGKILL.
4. **Never two processes on the same session.** Running turn → `continue_in_terminal` refuses. Live terminal → `send_chat` refuses. Rust test with concurrent fake processes.
5. **Terminal from scratch.** At the first line a chat with the same id is born, visible in `list_chats` with `liveTerminalId`. A `ContinueLatest` record does not create a chat.
6. **Captured turns.** With the fake, two lines in the linked terminal produce two pairs of messages in the chat with `via: "terminal"` when the span closes. The hooks file lives only in `<data>/hooks/`, the turns only in `<data>/terminal-turns/`. If `cortex-hook` exits with an error, Claude goes on and the chat shows the placeholder.
7. **Formats.** `Conversation` and `TerminalRecord` without the new keys are read as before. With the new keys they make the full round trip in Rust, and a Swift-style fixture (unknown keys) decodes.
8. **No reading of `~/.claude/projects`.** As in T9: fake HOME in `/tmp` with a `projects/` planted on purpose, a test that fails if it is opened.
9. **Pause for inactivity** (N = 1 s in the tests).
   - Claude with hooks: after `Stop` plus N without input, the terminal pauses with `stopReason: idle`, then Reopen → `--resume`. Between `UserPromptSubmit` and `Stop`, if silent, it does not pause.
   - Without hooks: a silent agent, without input and not visible, pauses.
   - Never paused: a silent shell, an agent with `FAKE_CLAUDE_SPINNER=1`, an agent visible in a focused window. With «never» nothing pauses.
   - `permission_prompt` creates an Attention.
10. **Limit** (limit = 2). Two silent agents: opening the third pauses the most idle one (`stopReason: limit`). Two agents with the spinner: the third gets `agentLimit` and no process is closed.
11. **Busy folder.** In a `/tmp` fixture repo with the folder taken by `chat <id>`:
    - an agent terminal proposes the new Session first; choosing it creates `cortex/<slug>`, opens the PTY with cwd in the worktree and takes the worktree's lock;
    - «Start anyway» behaves like today's `force`;
    - a chat in Edit proposes the Session or read-only, and has no option to write without a lock;
    - dirty repo: the confirmation counts the changed files; project without git: no Session option;
    - chat already started: depending on the outcome of step zero, resumed with `--resume` in the worktree or «Restart with a summary» with a new id; the old chat stays intact.
12. **vitest.** The «Open in the terminal» box with the composer disabled; icon in the list; span placeholder (closed and open); «paused» states in bar 2; busy-folder confirmation with the Session first; items in Settings. The labels come from the glossary (the T9 test stays green).
13. **Smoke `CORTEX_SMOKE=chat-terminal`** (data in `/tmp`, fake CLI): chat, «ciao» (“hello”), Continue in terminal, a line in the PTY, Back to chat, second turn. Prints `{"smoke":"ok","resumeInTerminal":true,"resumeInChat":true,"spans":1,"turnsCaptured":1,"leftoverProcesses":0}` and exits with 0.
14. The T0–T9 smokes stay green. Standard verification of `00-regole-comuni.md`.

## Risks

- **Two processes on the same session** = a corrupt or forked transcript. The only defense is the owner registry. It must be tested with real concurrency, not just with a sequence.
- **Hooks via `--settings`** are inferred from the documentation, not explicit examples. Step zero checks them, and each has a fallback.
- **Cortex's hooks next to the user's**: if `--settings` replaced them instead of adding up, Cortex would switch off the user's hooks. In that case no hooks, and back to silence.
- **The spinner as a sign of work** stays a hypothesis only for terminals without hooks. Mitigations: a high default threshold (30 min) and «never» available.
- **`idle_prompt` fires after about 60 s and is not configurable** (code.claude.com/docs/en/hooks): enough for the pause, because N is measured in minutes.
- **A pending permission request** lost at the pause: Claude resumes the context but not the interactive prompt. The Attention says so.
- **Worktree from `HEAD`** without the uncommitted changes: it is the right behavior for isolation, but it surprises. The confirmation says so, and nothing is copied automatically.
- **New keys rewritten by the Swift app**: lost without an error. Accepted and documented.

## Release and processes

As in T9: do not close Francesco's Release instance nor touch its processes. No real `claude` in the tests. If the Release bundle is in use, build in `src-tauri/target/release-t10a/`.
