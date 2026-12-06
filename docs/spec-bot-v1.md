# Cortex: implementation spec "Bot v1"

*Draft to review with Francesco. 30 Nov 2026, rev. 2. Starting point: HEAD `11cf941` (round 10, SwiftTerm terminal).*

*Written for the Swift app, when its UI was Italian; the labels below are given in English.*

> **Rev. 2.** First the project chats are stabilized (together with the navigation and the renderer fix), then the bots are built (§5, §13). The bot's platform is chosen per bot (§6.3). The questions already decided were removed from §14.

---

## 1. Goal

Cortex goes from "one app per project" to **two levels**:

1. **Project.** The place where you work live. It holds the Knowledge, **many chats** (each with its history), the terminals and the Sessions (worktree, diff, then Approve or Discard).
2. **Bots.** They live at app level, like Orca's bots. Each bot has its soul (`SOUL.md`) and its memory (`MEMORY.md`) and sees every project with its agents. It acts, though, only on the projects you enabled for it: there it starts work by itself or proposes it to you. A bot starts when you write to it or at scheduled times, and hands tasks to the other bots.

**Attention** becomes the single place where you find everything waiting for you, from projects and bots. In the same round we fix the navigation, which is confusing today (Sessions and Conversations icons too similar), and the message of Claude's renderer in the terminal.

**Priority.** Today the agentic project chats are not stable yet. We start there: reliable multiple chats, clear navigation and the renderer fix. Bots come only when the criteria of §5 are all met.

The constraints stay the same: native SwiftUI, light, no WebView, no polling, zero dependencies beyond SwiftTerm.

---

## 2. Conceptual model

```mermaid
flowchart TB
  subgraph APP["Cortex (app level)"]
    direction TB
    B1["Bot A<br/>SOUL.md · MEMORY.md<br/>permission: Ask"]
    B2["Bot B<br/>SOUL.md · MEMORY.md<br/>permission: Accept edits"]
    SCH["Schedules (cron)"]
    ATT["Unified Attention"]
    B1 -- "hands a task" --> B2
    B2 -- "outcome" --> B1
    SCH -- "trigger" --> B1
    SCH -- "trigger" --> B2
  end

  subgraph P1["Project: cortex"]
    K1[Knowledge]
    C1["Chat ×N"]
    T1["Terminals ×N"]
    S1["Sessions<br/>worktree + diff"]
  end

  subgraph P2["Project: other"]
    C2["Chat ×N"]
    T2["Terminals ×N"]
    S2[Sessions]
  end

  B1 -. "sees everything" .-> P1
  B1 -. "sees everything" .-> P2
  B1 == "acts (enabled)" ==> S1
  B2 == "acts (enabled)" ==> T2
  P1 -- "waiting for you" --> ATT
  P2 -- "waiting for you" --> ATT
  B1 -- "proposal / question" --> ATT
```

| Entity | Where it lives | What it holds |
|---|---|---|
| Project | `projects.json` (already exists) | folder, Knowledge, chat settings |
| Project chat | `conversations/<projectID>/<chatID>.json` | history, workspace, mode, permissions, Claude session id |
| Terminal | `terminals/<projectID>.json` (already exists) | program, workspace, Claude session id |
| Session | `sessions.json` (already exists) | worktree `cortex/<slug>`, the agent's run, diff |
| Bot | `bots/<botID>/` | SOUL, MEMORY, config, the bot's chats, logs |
| Task between bots | `tasks/<taskID>.json` | sender, recipient, text, state, outcome |
| Attention | `attentions.json` (unified) | origin, kind, action requested |

**"Sees" and "acts" are two different things.** A bot can *read* the state of every project: list of chats, terminals and Sessions, with state and titles. It can *start or change* something only in the enabled projects, and always within the limits of its permission mode.

---

## 3. Navigation and sections

Today the middle column has four sections per project: Knowledge, Sessions/Agents, Conversations and Attention (`ProjectSection`). The `terminal` and `bubble.left.and.bubble.right` icons do not say what is inside. Besides, "Agents" appears both in Sessions and in the terminals of Conversations.

**Proposed sidebar (first column):**

```
CORTEX
  ⚑  Attention (3)           ← one, at the top, for the whole app
  ✦  Bots
       Tester      ●          ← dot = it is working
       Notary
PROJECTS
  ▸ cortex  (2)
  ▸ second-project
```

**Project sections (middle column), always with an icon and a text label:**

| # | Label | SF Symbol icon | What is there | Before it was |
|---|---|---|---|---|
| ⌘1 | **Knowledge** | `books.vertical` | .md notes, MCP servers | the same |
| ⌘2 | **Chat** | `text.bubble` | many chats with Claude, one per topic | part of Conversations |
| ⌘3 | **Terminals** | `apple.terminal` | shells and interactive agents (SwiftTerm) | part of Conversations |
| ⌘4 | **Sessions** | `arrow.triangle.branch` | a task in a worktree, then diff and Approve/Discard | Sessions/Agents |

- Project Attention is no longer a section of its own. It stays visible as a "this project only" filter inside the unified Attention and as a badge on the project's name.
- "Agents" is no longer the name of a section. It names the *program* (Claude Code, Codex, Grok Build, Qwen, Gemini) running in a terminal or a Session.
- Labels are always visible, never only the icon. The tooltip explains the section in one line (e.g. Sessions: "An agent works by itself on a copy of the project; at the end you review the changes").
- Under every section there is the same bar: **＋ New chat / New terminal / New session**.

---

## 4. Multiple project chats

The base is already there: `ConversationStore`, `ClaudeChatRunner`, stream-json, `--session-id` at the first message and `--resume` after, workspace, `WorkspaceEditLock`, round 9 permissions. What changes:

- **Many chats per project, each independent.** Every chat has a title (generated from the first message, renamable), its own Claude session id, a workspace (main folder or a Session's worktree), a mode (Read / Plan / Edit) and permissions.
- **Persistence, one file per chat:** `conversations/<projectID>/<chatID>.json`, plus a light index `conversations/<projectID>/index.json` (title, last activity, state). This way opening the list does not load every history. The migration from today's single file `<projectID>.json` is done with a `.bak` backup, as is already done for versions.
- **Chat list:** sorted by last activity. Every row shows title, workspace (branch icon if it is a worktree), mode and a dot if it is answering. The actions are Rename, Archive and Duplicate ("start again from here" with a new session id and a summary).
- **Chats opened by a bot:** if a bot opens a chat in an enabled project, the row has the label "✦ Tester" and the chat shows like all the others. You can step in, and then the chat becomes yours, while the bot gets the outcome.
- Chats and terminals do **not** merge: the chat is for questions and guided work with explicit permissions, the terminal for the "like in Obsidian" experience.

---

## 5. Stabilizing project chats

Project chats are the base the bots will rest on too: a bot opens chats, reads them, writes in them. That is why bots do not start until the chats are reliable. Every point below must work **always**, not only in the easy case.

| Area | What must work | Acceptance criterion |
|---|---|---|
| **Multiple chats** | many chats per project, independent | 3 chats open in the same project, with alternating messages: each keeps its history and its Claude session id, and no answer ends up in the wrong chat |
| **Persistence** | one file per chat plus the index, migration from the single file | if you close Cortex during an answer and reopen it, you find every chat with title and history, and the interrupted message is marked «interrupted». A corrupt file goes to a backup and does not lose the other chats. The migration from the current format loses no message (test with fixtures) |
| **Resume** | `--session-id` at the first message, `--resume` after | after a restart of Cortex, the next message continues the same session: Claude remembers the context and there is no new id. If the Claude session no longer exists, a clear message appears with «Restart with a summary» and no silent error |
| **Workspace** | main folder or a Session's worktree | the chat works in the folder shown in the header (checked with a file created in a `/tmp` fixture). If the Session is merged or discarded, the chat says so and goes back to the main folder only if you confirm |
| **Permissions and denials** | Bash/MCP popover, box with Allow and Later | a denial appears only once, under the right message. «Allow» reruns the turn with the rule added and works at the first try. Project rules apply to new chats and do not change existing ones unless you ask |
| **Lock** | `WorkspaceEditLock` per path | two chats in Edit on the same folder: the second runs read-only and says so. At the end of the turn, on stop, crash or kill, the lock is always released (test with a fake process killed with SIGKILL). The header shows who owns the lock |
| **Error states** | CLI missing, login expired, network down, process dying, malformed JSON | every case produces a readable error message in the chat with a suggested action, and the Stop button is always active. No endless spinner: if no event arrives within a configurable timeout, the turn is marked «stuck?» with Stop or Wait |
| **Stop and concurrency** | Stop during streaming, several chats in parallel | Stop ends the process within 2 s and keeps the text already arrived. 3 chats streaming together do not block the interface |

**Passing rule.** Every row has at least one automatic test (Swift Testing, with fake processes and `/tmp` fixtures). There must also be **one live check** on a fixture project, with screenshots of the window only. The bot rounds (§13) start only after this check and after your ok.

---

## 6. Bots

### 6.1 Layout on disk

```
~/Library/Application Support/Cortex/bots/<botID>/
  SOUL.md          # who the bot is: role, tone, rules (written by you, the bot does not change it)
  MEMORY.md        # what it learned; the bot updates it, you can correct it
  bot.json         # configuration (below)
  chats/<chatID>.json   # your chats with the bot (same format as project chats)
  runs/<runID>.log      # log of every run (message, trigger, task)
```

`bot.json` (version 1):

```json
{
  "version": 1,
  "id": "UUID",
  "name": "Tester",
  "symbol": "checkmark.seal",
  "agent": { "provider": "claude", "model": "claude-sonnet-…" },   // claude | codex | qwen | grok, changeable later
  "permissionMode": "ask",
  "enabledProjects": ["<projectID>", "..."],
  "schedules": [ { "id": "UUID", "cron": "0 9 * * 1-5", "prompt": "Check the projects and tell me what is stuck", "enabled": true } ],
  "allowedHandoffTo": ["*"],
  "createdAt": "…"
}
```

- **Platform:** chosen **per bot** among Claude Code, Codex, Qwen Code and Grok Build, plus the model, and it can be changed at any time (§6.3). The existing agent registry is used (`AgentStore`, Settings › Agents), with executable, variables and local providers.
- **SOUL.md and MEMORY.md do not depend on the platform:** they are plain Markdown, without the syntax of a specific CLI. If you change platform the bot stays the same: same soul, same memory, same tasks. Only the "engine" changes. The history of the bot's chats stays readable, but the previous CLI's session is not resumed: the first turn on the new engine starts again with SOUL, MEMORY and a summary of the latest chats.
- **How a bot turn runs:** a non-interactive process of the chosen platform, with working folder `bots/<botID>/`. Cortex passes it SOUL.md, MEMORY.md and a **state summary** of the projects (projects, chats, terminals and Sessions with state, open tasks). For Claude Code it is `claude -p --output-format stream-json --append-system-prompt …`, with `--setting-sources user` and a closed list of tools, like the chats. The other platforms each need an *adapter* (§6.3).
- **How a bot acts on Cortex:** with **Cortex tools** exposed through a small MCP server *local and internal to Cortex*, on stdio, without dependencies, started by Cortex for the bot's turn only. The tools are:
  - `cortex_list_projects`, `cortex_project_status(id)`: read, on every project;
  - `cortex_read_chat(projectID, chatID)`, `cortex_read_session_diff(sessionID)`: read;
  - `cortex_start_session(projectID, prompt, agent)`, `cortex_open_terminal(projectID, program, workspace)`, `cortex_send_to_chat(projectID, chatID?, text)`: action, only on the enabled projects;
  - `cortex_propose(projectID, action, reason)`: creates an Attention with Approve/Reject;
  - `cortex_handoff(toBot, text)`, `cortex_task_reply(taskID, outcome)`: tasks between bots (§7);
  - `cortex_remember(text)`: appends to MEMORY.md, at the end and dated.

  Cortex checks every call (project enabled? mode?). The bot never has direct write access to the files of the other projects.
- **Memory:** every bot has its own. MEMORY.md is not shared between bots: information passes only through tasks. If it grows beyond a threshold (e.g. 20 KB), Cortex proposes a compaction with an Attention and never truncates it by itself.

### 6.2 Permission modes (per bot)

| Mode | Read everything | Chats, terminals, Sessions in the enabled projects | File changes | Approve/Merge a Session |
|---|---|---|---|---|
| **Ask** | yes | **proposal** only (Attention) | no | no |
| **Accept edits** | yes | starts by itself | yes, only in a Session worktree | no, waits for you |
| **Approve for me** | yes | starts by itself | yes, only in a Session worktree | it answers the permission requests of the agents it started (Bash, MCP) according to the project's rules, and **can merge by itself** a Session it started. Every merge creates an informational Attention with the diff, undoable until you have pushed |
| **Full access** | yes | starts by itself | yes, also in the main folder (with the lock) | can merge |

The default for a new bot is **Ask**. The limits that hold in every mode:
- no work outside the enabled projects;
- no `sudo`;
- no push;
- no secrets in the logs.

### 6.3 Platform per bot: what is supported

The permission modes are enforced by **Cortex**, because every action goes through the `cortex_*` tools. So the platform mostly needs three things: (1) being able to use an MCP server passed by Cortex for the turn only, (2) being able to limit the bot's turn to read-only, (3) output that Cortex can read. «Approve for me» also needs (4): the agent started in a Session must report permission requests or denials in a structured way, so that the bot can answer.

Legend: **yes** = already used in Cortex or documented and verified; **to be verified** = likely but not checked; **no** = not available.

| Capability | Claude Code | Codex | Qwen Code | Grok Build |
|---|---|---|---|---|
| Selectable model | yes (`--model`) | yes (`-m`, already used) | yes (`-m`, already used) | to be verified |
| Non-interactive run | yes (`-p`) | yes (`exec`) | yes (positional prompt) | yes (`-p`) |
| Structured streaming output | yes (`stream-json`, already used in chats) | to be verified (`exec --json`) | to be verified (today we use `--output-format text`) | to be verified (today we use `plain`) |
| Resuming the bot's session | yes (`--session-id` / `--resume`) | partial (`exec resume --last`, without an explicit id: to be verified with several bots in parallel) | partial (`--continue`, tied to the folder) | partial (`--continue`) |
| MCP server passed for the turn only (`cortex_*`) | yes (`--mcp-config`) | to be verified (`-c mcp_servers…`) | to be verified (via project settings in `bots/<id>/`) | to be verified |
| Read-only bot turn | yes (`--allowedTools` / `--disallowedTools`) | yes (`--sandbox read-only`) | to be verified (`--approval-mode default` headless) | to be verified (`--permission-mode`) |
| Structured permission requests or denials (for «Approve for me») | yes (`permission_denials` in stream-json) | to be verified | to be verified | to be verified |

**`cortex_*` tools and supported modes per platform (current state):**

| | Claude Code | Codex | Qwen Code | Grok Build |
|---|---|---|---|---|
| `cortex_*` read (`list_projects`, `project_status`, `read_chat`, `read_session_diff`) | yes | to be verified (needs MCP) | to be verified (needs MCP) | to be verified (needs MCP) |
| `cortex_propose`, `cortex_remember` | yes | to be verified | to be verified | to be verified |
| `cortex_*` action (`start_session`, `open_terminal`, `send_to_chat`) | yes | to be verified | to be verified | to be verified |
| `cortex_handoff`, `cortex_task_reply` | yes | to be verified | to be verified | to be verified |
| **Ask** | yes | if MCP works | if MCP works | if MCP works |
| **Accept edits** | yes | if MCP works | if MCP works | if MCP works |
| **Approve for me** | yes | if MCP works **and** structured denials | likewise | likewise |
| **Full access** | yes | if MCP works | if MCP works | if MCP works |

**Rules in the interface:**
- For every platform Cortex keeps a **capability table** in the code, updated only after a real check. In the bot's card the unsupported modes are **disabled**, with a tooltip explaining why (e.g. «Codex: per-turn MCP server to be verified»).
- Without verified MCP a bot on that platform can only **answer in chat**, using the state summary. It does not propose, does not act, does not hand tasks. The card says so clearly.
- If you change platform and the current mode is not supported, Cortex steps down to the nearest supported mode (e.g. Approve for me → Accept edits) and tells you. It never steps up by itself.
- Round 15 verifies every «to be verified» cell on `/tmp` fixtures, with the CLIs installed on the Mac and without touching their global configurations, and updates this table.
- The *bot's* platform is separate from the one of the *Sessions* the bot starts: `cortex_start_session(…, agent)` can use any agent of the registry, with the rules that already hold for Sessions.


---

## 7. Handing tasks between bots

It works like Grok Bot's bots: a bot sends a task to another, which takes it on, follows it and reports the outcome. There is no shared chat.

**Model (`tasks/<taskID>.json`):**

```json
{
  "version": 1, "id": "UUID",
  "from": { "kind": "bot", "id": "<botA>" },
  "to":   { "kind": "bot", "id": "<botB>" },
  "title": "Review the diff of the icons Session",
  "body": "…text of the task…",
  "projectID": "<optional>",
  "status": "queued",
  "createdAt": "…", "updatedAt": "…",
  "result": null,
  "links": [ { "kind": "session", "id": "…" } ]
}
```

**Life cycle:**

```mermaid
stateDiagram-v2
  [*] --> queued: cortex_handoff
  queued --> running: the recipient takes it
  running --> waitingUser: needs a decision from you (Attention)
  waitingUser --> running: you answer
  running --> done: cortex_task_reply(outcome)
  running --> failed: error / timeout
  queued --> cancelled: you or the sender cancel
  done --> [*]
  failed --> [*]
```

- When the task arrives, Cortex starts a turn of the recipient bot with the task as the message. The task's chat is saved among the bot's chats, with the label "from Bot A".
- When the task ends, Cortex starts a turn of the **sender** with the outcome ("task X is done: …"). This way the sender "gets notified" without checking all the time.
- **Limits against cycles:** at most 3 chained handoffs from the same original task (`parentTaskID`), no task to oneself and at most 1 active turn per bot. The other tasks stay queued.
- You can also send a task to a bot yourself (from the UI "Assign to…"). The `from` field becomes `{ "kind": "user" }`.
- The bot's page has **Tasks received** and **Tasks sent**, with state and links to the Sessions or chats created.

---

## 8. Timed triggers

In v1 a bot starts in two cases: **when you write to it** and **at scheduled times**, with a 5-field cron expression and a text to run.

**How to schedule without polling:**

| Option | How | Pros | Cons |
|---|---|---|---|
| **A. Only with the app open** | Cortex computes the next deadline of all the schedules and arms **a single** timer (`DispatchSourceTimer`/`Task.sleep(until:)`). When it fires it runs and re-arms. When the Mac wakes (`NSWorkspace.didWakeNotification`) it recomputes | zero external components, simple, testable | if Cortex is closed nothing starts |
| **B. launchd with the app closed** | Cortex writes a per-user `LaunchAgent` (`~/Library/LaunchAgents/dev.cortex.bot.<id>.plist` with `StartCalendarInterval`) that launches `Cortex.app --run-schedule <id>` in windowless mode | starts even with the app closed, launchd does the waking, no polling | files outside the app to create and clean up, `StartCalendarInterval` does not cover all of cron (it must be translated into several entries), more delicate to test; the app needs a headless mode |
| **C. `SMAppService` login item helper** | a small helper registered as an agent | modern integration | bundle and signing complexity, too much for v1 |

**Proposal:** **A in v1**, with recovery of missed deadlines. At startup or on wake, if a schedule should have started while the app was closed or the Mac was asleep, Cortex runs it **once** (not once for every missed deadline) and writes it in the log. **B in a later round**, if you really need the bots to run with the app closed. Note that the app open in the background with its Dock icon can already be left always on.

Other rules:
- If the bot is already working, the schedule queues once and does not pile up.
- Every scheduled run creates an entry in the bot's logs. If it produces something that concerns you, it creates an Attention.
- All schedules can be paused with a global switch ("Pause bots") in the sidebar.

---

## 9. Unified Attention

A single list for the whole app, under **Attention** at the top of the sidebar. Today `ActivityStore` keeps them per project (terminals that ring or go silent, etc.). They become a single store `attentions.json` with:

```swift
struct Attention {
  let id: UUID
  var source: Source        // .project(id) | .bot(id) | .task(id)
  var kind: Kind            // .terminalWaiting, .sessionReady (diff to review),
                            // .permissionDenied (Allow/Later), .botProposal (Approve/Reject),
                            // .botQuestion (answer), .taskWaitingUser, .scheduleFailed
  var title: String; var detail: String
  var actions: [Action]     // buttons shown
  var link: DetailItem?     // where the click takes you
  var createdAt: Date; var resolvedAt: Date?
}
```

- There are filters by project, by bot and "to do only". The badge with the number appears on the sidebar and on the Dock icon (`NSApp.dockTile.badgeLabel`).
- A **bot's proposals** are approved directly from the Attention: Approve starts the proposed action with the bot's permissions.
- An Attention resolves itself when its cause goes away (terminal that resumes, Session merged or discarded, task closed), as the terminal ones already do.
- System notifications (`UserNotifications`) only for the kinds you choose in Settings, and only with the app not in the foreground.

---

## 10. Permissions and locks

The basics stay:
- a single `WorkspaceEditLock` per canonical path;
- a chat in Edit or an agent terminal take the lock;
- if the lock is taken, the chat runs read-only;
- for Bash and MCP the round 9 rules hold (`mcp__<server>` or `mcp__<server>__<tool>`; `mcp__*` is not a wildcard).

What is added for the bots:
- **Every action of a bot goes through Cortex.** The internal MCP tool decides, checking in order (1) whether the project is enabled and (2) the bot's mode.
- **The bot preferably works in a worktree.** In *Ask*, *Accept edits* and *Approve for me* a bot that must change files **always opens a Session** (worktree `cortex/<slug>`), never the main folder. Merging a Session is allowed in *Approve for me* (only for the Sessions the bot started) and in *Full access*. Only *Full access* takes the main folder's lock, and in that case a lock held by you takes precedence: the bot waits or creates an Attention.
- **Who owns the lock is visible:** the owner is `utente`, `chat <id>`, `terminale <id>` or `bot <name>`, and it shows in the header where today "busy" appears.
- **Permissions of the agents a bot starts:** they inherit the project's default Bash and MCP rules (the project's Settings › Chat), never wider. In *Approve for me* the bot answers "Allow" only if the request falls within those rules; otherwise it creates an Attention.
- **The bot's own turn:** runs with working folder `bots/<id>/`, the `Read Glob Grep` tools on the projects (read), plus the `cortex_*` tools. It has no `Bash`, `Edit` or `Write` on the projects: to change something it must start a Session.

---

## 11. Icons and labels

Beyond the table in §3:
- **Bots:** `sparkles` for the section, then a symbol chosen for each bot. A colored dot shows its state (gray idle, blue at work, orange waiting for you).
- **Attention:** `flag` with a numeric badge (instead of `exclamationmark.bubble`).
- **Programs** in terminals and Sessions: the program's icon plus the name always written ("Claude Code", "Shell"). Today every agent has the same icon `apple.terminal.on.rectangle`.
- **Accessibility:** every button has an `accessibilityLabel` equal to its label. UI tests look for labels, not icons.
- **Shortcuts:** ⌘1…⌘4 for the project sections, ⌘0 for Attention, ⌘⇧B for Bots.

---

## 12. Fixing Claude's renderer in the terminal

**Symptom.** Starting `claude` in a Cortex terminal shows *"Claude Code's fullscreen renderer didn't finish starting… using the classic renderer"*.

**What it means (from Claude Code's documentation, `code.claude.com/docs/en/fullscreen`).** It is not an error of this session: it says that **the last fullscreen start on this machine** did not "finish". For Claude a fullscreen start succeeds when it draws the first frame and then stays up for **10 seconds**, or is closed with `/exit`, Ctrl+C or Ctrl+D. After 1 failure it starts in classic the next time, then tries again. After 2 failures it stays in classic until you update Claude or run `/tui fullscreen`. The counter holds per Claude version, over the whole machine: so it also counts failures that happened outside Cortex.

**Likely causes in Cortex (to be verified; the code analysis was read-only):**
1. **Processes closed before 10 s.** Closing a terminal, «Reopen», quitting Cortex or the UI tests end the process group with SIGTERM or SIGKILL (`TerminalStore`). For Claude it is an unfinished start. It is the most likely cause, because in test runs terminals are opened and closed quickly.
2. **Initial pty size.** The view is born `800×480` (`SwiftTermHost`) and the process can start before the view has its real size. The first fullscreen frame is computed on a wrong grid and then a resize arrives right away. It should not make it fail, but it must be ruled out.
3. **Terminal replies.** The fullscreen renderer uses the alternate screen, the mouse and terminal queries (DA1, DECRQM, kitty keyboard). If SwiftTerm does not answer a query Claude is waiting for, the first frame can be late. Note: Cortex removes `TERM_PROGRAM` from the environment (`inheritedSessionMarkers`), so Claude does not know which terminal it is in.

**Proposed approach (dedicated round):**
1. **Diagnosis.** Start `claude` inside Cortex in a `/tmp` fixture folder and type `/tui`: the `Current renderer:` line gives the reason in parentheses. Then force `CLAUDE_CODE_NO_FLICKER=1` for that terminal only, to see whether fullscreen in SwiftTerm really works (first frame, resize, mouse, scroll).
2. **Start after layout.** `TerminalStore` must start the process only when the view has its real size, after the first `layout` with stable columns and rows.
3. **Gentle close.** For a terminal with Claude, closing or quitting first sends Ctrl+C twice (or `/exit`), waits up to 2 s and only then sends SIGTERM to the group. The same on quitting the app (`applicationShouldTerminate` with a deferred answer).
4. **`TERM_PROGRAM=Cortex`** (and `TERM_PROGRAM_VERSION`), so that it presents itself honestly instead of leaving the field empty.
5. **A setting** in Settings › Terminal › "Claude renderer": *Automatic* (default, touches nothing), *Fullscreen* (`CLAUDE_CODE_NO_FLICKER=1`), *Classic* (`CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN=1`). Passed only as an environment variable of the terminal, **never** by writing in the user's settings in `~/.claude`.
6. **UI tests never start the real `claude`:** they use only `/bin/sh`, as today, so they do not dirty the machine's counter.

---

## 13. Suggested implementation phases

Each phase matches a prompt for Claude Code (`.cortex-prompts/11…`). The same rules hold for each: `xcodebuild … build test` green, Swift Testing tests for the logic, commit without push, README updated, and at the end a report of what was verified.

| Round | Content | Verification |
|---|---|---|
| | **Phase A: stable project chats** | |
| **11** | **Multiple chats per project:** one file per chat plus the index, migration with backup, list with Rename/Archive/Duplicate | round trip, migration from fixtures, corrupt file, 3 alternating chats |
| **12** | **Chat robustness:** resume after restart, workspace, permissions and the denial box, lock always released, error states, Stop, «stuck?» timeout (§5) | one test per row of §5, plus fake processes (crash, SIGKILL, malformed JSON) |
| **13** | **Navigation and labels:** Knowledge / Chat / Terminals / Sessions sections, new icons, Attention at the top of the sidebar (still per project, only moved), shortcuts | tests on `ProjectSection`, UI tests with labels, screenshot of the window |
| **14** | **Renderer fix** (§12, points 2–6) | tests on the builder and env, gentle close with a fake process, manual check of `/tui` |
| | **Gate:** live check of §5 and your ok | |
| | **Phase B: bots** | |
| **15** | **Unified Attention** (single store, filters, Dock badge) and **platform verification** (§6.3: every «to be verified» tried on fixtures, capability table in the code) | migration of the attention items, tests of the capability table |
| **16** | **Base bot:** `bots/<id>/` (SOUL, MEMORY, bot.json with platform and model), UI to create and edit, platform change, chat with the bot, state summary, `cortex_*` **read-only**. Claude Code first, then the verified adapters | config round trip, platform change without losing memory, no write outside `bots/` |
| **17** | **Bot that acts:** action tools, enabled projects, 4 modes with the unsupported ones disabled, proposals as Attention, merge in «Approve for me», lock with owner «bot» | mode × action × platform matrix (pure tests), refusal on a project not enabled |
| **18** | **Tasks between bots:** `tasks/`, life cycle, recipient's turn and return to the sender, anti-cycle limits, also between bots on different platforms | state machine, anti-cycle, one-turn queue per bot |
| **19** | **Timed triggers (option A):** cron parser, a single timer, wake, recovery of missed deadlines, global pause | cron parser (DST, end of month), «once» recovery with a fake clock |
| *20 (opt.)* | launchd with the app closed (option B) | only if confirmed |

---

## 14. Open questions

*Decided and removed: (1) the bot can also use Codex, Qwen or Grok, besides Claude Code (§6.3); (2) in «Approve for me» the bot can merge a Session by itself (§6.2).*

1. **Memory:** does the bot write to MEMORY.md by itself, or does every addition go through an Attention to approve? *(The answer «yes» was ambiguous: which of the two?)*
2. **Today's chats:** which problems have you seen in the project chats? Every concrete case becomes a criterion of §5.
3. **Triggers with the app closed:** is it enough for you that bots run with Cortex open (option A), or do you also need them with the app closed (launchd, option B)?
4. **Reading chats:** can a bot read the *content* of the chats and terminals of every project, or only titles and state of the ones not enabled?
5. **Tasks from the user:** do you want to be able to assign a task to a bot from a project chat («send to Tester»), or only from the bot's page?
6. **Attention section per project:** is it fine to remove it from the project sections, keeping the filter and the badge?
7. **Starting bots:** do we create predefined bots (e.g. «Tester», «Reviewer») with a sample SOUL, or do we start empty?
