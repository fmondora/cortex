# Cortex: migration plan to Tauri 2

*Draft to review with Francesco. 5 Dec 2026, rev. 3. Decision: t64u, «Tauri». Rev. 3: §5 UX defined on the `ux-prototipo` prototype; §6 rounds reordered (chat before everything, then terminal and Sessions, bots after parity); one implementation spec per round in `impl/` (copied into the repo in `docs/impl/`, branch `tauri`).*

*The UI was Italian at the time; the labels below are given in English (see `tauri/UI.md`, glossary).*

Starting point: Swift repo `~/wip/personal/cortex` at `c01e6a5` (round 11, in the repo, **not yet installed** in `~/Applications`). Bot spec: `spec-bot-v1.md` rev. 2. Diagnosis of 5 Dec: opening notes is slow because `styleAll` runs on the main thread before the first frame (200 KB: 53 ms in Release, 2 MB: 595 ms Release / 1.24 s Debug); the chat re-parses the whole message at every delta (~3.7 ms on 20 KB, 30 times a second).

This choice **replaces** the «SwiftUI only, no WebView» constraint. The app stays native in its shell (window, processes, files, PTY), with the interface in the system WebKit. The spec's bots come **after** parity with today's features.

---

## 1. Goals and measurable targets

Rebuild Cortex in Tauri 2 (Rust backend + web UI in WKWebView on macOS) so that it is **smooth, light, airy**, fluid like Claude Desktop and Orca, without losing data or the possibility of going back to the Swift app until parity is there.

| Target (Release, Apple Silicon Mac, `/tmp` fixture) | Value | How it is measured |
|---|---|---|
| First frame after a cold start | **< 1 s** | from the click to the project tree visible |
| Idle RAM (one project, no chat open) | **< 200 MB** | Activity Monitor, to be checked on the real binary |
| Opening a note, first frame (2 MB too) | **< 100 ms** | text visible and scrollable; full styling may come later, without blocking typing |
| Chat streaming | **60 fps**, **< 8 ms** of JS work per frame on a 20 KB message | layout test + `performance.now` |
| Size of the `.app` | **< 20 MB** | `du` on the Release bundle |
| No polling | watchers and streams only by events / channels | code review and tests |

The diagnosis numbers stay the yardstick: a 200 KB note must appear before today's 53–130 ms freeze; a 2 MB one must no longer stop the interface for 0.6–1.3 s.

---

## 2. Architecture

```mermaid
flowchart LR
  subgraph UI["WKWebView (React)"]
    R[Knowledge / Chat / Terminal / Sessions]
    S[Zustand]
  end
  subgraph RUST["Rust process"]
    CMD[invoke commands]
    CH[Tauri Channel]
    EV[events]
    FS[files + notify]
    PTY[PTY portable-pty]
    PR[claude/codex/… processes]
    GIT[git CLI]
    LOCK[WorkspaceEditLock]
  end
  R -- "invoke (typed commands)" --> CMD
  CH -- "ordered stream: chat, PTY, logs" --> R
  EV -- "fs-changed, lock, attention" --> S
  CMD --> FS
  CMD --> PR
  CMD --> GIT
  CMD --> LOCK
  PTY --> CH
  PR --> CH
  FS --> EV
```

**One process, one window** in v1 (as today). Rust owns the files, the processes, the PTY, the lock and the watchers. The WebView does not read the project disks on its own, apart from what Rust passes it.

**IPC, without polling** (Tauri 2 documentation, `v2.tauri.app/develop/calling-frontend`, updated September 2026):

- **`invoke`**: synchronous or asynchronous commands (`open_note`, `send_chat`, `start_session`, …).
- **`Channel`**: ordered, high-volume streams (chat deltas, PTY bytes, Session logs, progress). The documentation says explicitly that **events are not suited** to low latency or high volume (payload always JSON, no capabilities). For the chat and the terminal Channels are used, not `emit` at every chunk.
- **Events**: rare changes and fan-out (file changed, lock taken or released, new Attention, project selected).

**State.** Zustand holds what is shown: current project, Knowledge tree (metadata only), open chat, list of sessions. The text of a note lives in the editor (CodeMirror). A chat's history is loaded on demand, as in round 11. No global store with every note body.

**Data: the same folder as the Swift app**, so one can switch from one to the other.

Path: `CORTEX_DATA_DIR` if set, otherwise **`~/Library/Application Support/Cortex`**. Tauri's default `appDataDir()` (`~/Library/Application Support/<bundleIdentifier>`) is not used: it would be a different folder.

Layout to keep (round 11 formats):

```
~/Library/Application Support/Cortex/
  projects.json
  sessions.json
  agents.json
  chat-permissions.json
  terminal-settings.json
  conversations/<projectID>/index.json
  conversations/<projectID>/<chatID>.json
  terminals/<projectID>.json
  terminals/…                  # settings already planned
  logs/<sessionID>.log
  Themes/
```

Rules:

- Same JSON versions, same ISO 8601 dates, same migration from the single chat file (already in the Swift code: if missing, Tauri does it again, idempotently).
- Atomic writes, as today.
- An advisory lock file `Cortex/.instance.lock` (pid + app: `swift` or `tauri`): if the other instance is alive, it warns and opens read-only on the shared data. Today the `WorkspaceEditLock` lives only in memory: **two apps open together can overwrite each other**. A risk to close in the first useful round.
- Isolated preferences: with `CORTEX_DATA_DIR` the defaults live there too, like round 11's `cortex-data-dir` suite.
- Tests and live checks use **only** `CORTEX_DATA_DIR=/tmp/...` and `/tmp` fixtures. No real Application Support, no vault, no `~/wip/teamsystem/second-me`.

---

## 3. Stack choices

| Piece | Choice | Why |
|---|---|---|
| Shell | **Tauri 2** (WKWebView on macOS) | small process, channel IPC, official plugins `fs`, `shell`, `notification`, `path` |
| UI | **React 19**, **Vite**, **Tailwind 4**, **Radix / shadcn**, **lucide**, **Zustand** | same line as Orca, components already «light», a single design system |
| Notes (Live and Source) | **CodeMirror 6** + `@codemirror/lang-markdown` | incremental document (a tree of fragments): it is made for 2 MB files. Decorations to hide markers and style headings, like Obsidian. One editor, two modes |
| Notes (Read) | **react-markdown** + virtualization if needed | no editor, fast first screen |
| Chat | cached blocks + update of **the tail only**; list with **@tanstack/react-virtual** | avoids recomputing everything at 30 Hz as measured today. Not `AttributedString` / `react-markdown` on the whole message at every token |
| Terminal | **xterm.js 6**, **WebGL addon if it holds up**, otherwise the DOM renderer | no `node-pty` (it is Node, and the WebView has none). PTY in Rust with **`portable-pty`**. WebGL in WKWebView has open bugs (ghosting, xterm issue #5847, April–August 2026): no transparent backgrounds and automatic fallback to the DOM |
| PTY | **our own** module (`portable-pty` + Channel), not a third-party plugin as the only dependency | `tauri-plugin-pty` (crates.io 0.3.1, based on `portable-pty` 0.9, updated July 2026) exists but still declares itself «Developing!»: it can be evaluated, it is **to be verified** in a spike |
| Watcher | crate **`notify` 8/9** + **`notify-debouncer-full`** (Tauri 2.8's `fs` plugin uses it too) | FSEvents on macOS, no polling, off the UI thread |
| Git / Sessions | **`git` CLI** (`worktree`, `diff`, `merge --no-ff`), like `Git.swift` / `WorktreeService` | no libgit2 in v1, same limits and repo hooks |
| Agents | spawn from Rust (`std::process` or tokio), `stream-json` parser in Rust (port of `ClaudeStreamParser`) | one Channel per turn; SIGTERM/SIGKILL to the process group, as today |
| Tests | **vitest** (UI logic), **`cargo test`** (scanner, lock, git, parser, persistence), E2E: see below | |

**Why not Tiptap or Monaco for the notes.** Tiptap (ProseMirror), used by Orca, holds the whole document in a WYSIWYG model: on 2 MB it is a risk, and the diagnosis starts right there. Monaco is meant for code, starts slow, weighs on the bundle. CodeMirror 6 is the right compromise: Live «Obsidian enough», monospace Source, same state, first frame under 100 ms as the goal.

**E2E, verified (Tauri 2 documentation, 25 Nov 2026):** the official way is **WebdriverIO + `@wdio/tauri-service`**, with an **embedded** WebDriver server (the supported way on macOS). `tauri-driver` alone **does not drive WKWebView**. **Official Playwright does not connect** to the WebView on macOS/Linux (no CDP; CDP exists only on WebView2/Windows). Playwright can be used in **browser mode** (Chromium + fake IPC, useful and fast). A community bridge (`@srsholmes/tauri-playwright`) exists: **to be verified**, it is not the base of the plan.

---

## 4. Feature map (Swift → Tauri)

Parity = same observable behavior, same files, same shortcuts where it makes sense. The Swift app stays the usable one until the row is green in Tauri.

| Area | What must be there | Notes |
|---|---|---|
| **Projects** | list, add a folder, theme per project, missing folder | identical `projects.json` |
| **Knowledge** | tree, filter, empty folders, wikilinks, 5,000 notes max, files > 2 MB skipped, MCP in the list | scanner in Rust, off the UI thread; metadata = first 16 KB |
| **Editor** | Live / Source / Read, autosave, reload from disk, conflicts, rename that follows the file, newline/BOM/encoding | first frame < 100 ms even at 2 MB |
| **Chat** | many chats per project, one file + index, resume `--session-id` / `--resume`, local «Restart with a summary», workspace, lock, Bash/MCP permissions, Allow/Later box, 120 s timeout, Stop, diagnostics without secrets, `CORTEX_DATA_DIR` | criteria of §5 of `spec-bot-v1.md` + prompt 11 |
| **Terminal** | login shell and agents, Shift+Enter = ESC+CR, session-id / Reopen `--resume`, persistence without scrollback, bell / 8 s → Attention, lock if it is an agent | Rust PTY + xterm; no `node-pty` |
| **Sessions** | `cortex/<slug>`, worktree, agent, log, diff, Approve (merge `--no-ff`) / Discard, Codex/Qwen/Grok/Gemini | same `sessions.json`, same git CLI |
| **Attention** | list (today mostly terminals; the others in memory) | unifying them in a file will be a step toward bots, not a blocker of parity |
| **Settings** | theme, Agents, Chat (defaults, timeout), Terminal | `agents.json`, `chat-permissions.json`, `terminal-settings.json` |
| **Agents** | PATH detection through the login shell, local models, dangerous flags refused | logic in Rust, port of `AgentProvider` / `AgentDetector` |
| **Themes** | JSON tokens, system + TeamSystem, light/dark | same files in `Themes/` |
| **Stubs that stay stubs** | «real» MCP servers inside Cortex, Attention owner beyond terminals | as today; tackled with the bots |

Outside parity, **later**: app-level bots (`spec-bot-v1.md`: SOUL/MEMORY, enabled projects, modes, tasks between bots, timed triggers).

---

## 5. UX (defined with Francesco on the prototype)

*Rev. 3. Source: clickable prototype `prototype-ux/` on the `ux-prototipo` branch (5 Dec 2026, commits from `713c9a9` to `ddc281c`), tried by Francesco round by round. The prototype is the visual reference: its React components may be reused, its fake data may not. Where it says **default, changeable** below, it is our choice awaiting confirmation.*

### 5.1 Window structure: two bars and a pane

- **Bar 1, narrow** (≈76 px, Slack/Discord style), from the top: **Attention** (badge with the number), **Running** (count of what runs right now), then the **Projects** section (initials in a **square**, a dot if something runs), the **Bots** section (**round** icons; only the pinned ones, the ones at work and the ones looking for you, then **«All bots (N)»** and **+ New bot**), at the bottom **Settings**. The name appears on hover and as a short label.
- **Bar 2, contextual** (closable with **⌘B**). For a project it has three tabs: **Files**, **Agents**, **Chat**. Below, the **Theme** row and the **Bots** section (only the bots enabled on that project, with checkboxes). For a bot it is **the same bar**: Files, Agents, Chat, plus **Enabled projects** (checkboxes) and **Bot settings**.
- **Main pane**, full width: shows **one thing only** (a chat, a file, a Session, the Agents map, Attention) with plenty of air. Reading width ~720 px (depends on the theme).
- It reopens **where you left off**. Attention is highlighted if there is any.
- The old single sidebar is **not** brought to Tauri (in the prototype it was there only for comparison). *Default, changeable.*

### 5.2 Project chat (in the spirit of Claude Desktop)

- **Many light chats per project**: opening a project resumes the last chat; **+ New chat** is one click; the title comes from the first message (renamable); bar 2 shows **3–5 recent chats**, the others in **Archived** (collapsible; they archive themselves after 4 days of inactivity, or by hand). Actions: Rename, Archive, **Duplicate** («start again from here» with a summary).
- **A composer that grows**, **Enter sends, ⇧Enter starts a new line**, the user's message appears **immediately**, streaming is smooth and **without layout jumps** (only the tail of the message updates).
- The tools of a turn sit in **one closed row** («▸ 3 tools used»), which opens on request.
- **Scroll anchored at the top**: the bottom is followed only if you were already at the bottom.
- **Minimal header** (title); at the bottom a discreet footer: **«folder: project · Read ▾»** (workspace and mode), with the lock owner when needed.
- Permission denials: a box under the right message, with **Allow** and **Later**, only once.
- **@file** from the composer to cite a project file; a file can be opened **side by side** with the chat.

### 5.3 Terminal

- **A separate tab next to the chat** (Chat · Terminal), not an item of its own in the bar. *Default, changeable* (the prototype had a switch to try both solutions).
- Login shell or agent (Claude, Codex, Qwen, Grok), **⇧Enter = ESC+CR**, Reopen with `--resume`, bell or 8 s of silence → Attention.

### 5.4 Agents and Sessions

- The **Agents** tab in bar 2 is a short list: **Running** (with who started it), **Sessions** (worktrees, called this way: *default, changeable*), open terminals, «Concurrent bots» with the queue, main items of the map. Click → detail on the right.
- **Session** = worktree `cortex/<slug>` + agent + log + **diff**; **Approve** (merge `--no-ff`) / **Discard**. In the pane: steps, diff in blocks, two clear buttons.
- **Agentic system map** (pane): cards grouped with a count and the paths of origin (Instructions, Agents, Commands, Skills, Hooks, MCP servers with state, Plugins and Marketplace, Pipelines), badges per platform (Claude, Codex, Qwen, Cursor), empty state «No agentic system found». Agent detail: Configuration (frontmatter + editable raw file), Memories (search), Provenance, Used by, Recent runs. **Marketplace** explorer (installed/available, Install/Update/Remove).
- **Running now**: a strip at the top of the map, a global view from «Running» and a box at the top of Attention. For each thing: **who started it** (bot, chat, user from a terminal, schedule, another agent), elapsed time, **Stop**, click → source.

### 5.5 Pipelines = agentic cooperation

They are not CI. A pipeline is a **graph of steps**, each one by an agent (of the project, a bot, a sub-agent), with **handoff** arrows and **challenge** arrows (e.g. AICyberSec → AIEngineer), **gates** with an owner and a **HITL / HOTL / COMMAND** schema (IN/ON controls), a **living spec**, **questions.md** (blocking questions with defaults) and the **notary's log** (AINotary, entries chained with hashes, «where we are»). It shows as a **whiteboard** (nodes and arrows) plus a **timeline** of the current run (done / running / waiting for the gate / blocked, and who runs it). **«Read with AI»**: inventory of a folder's agents and a proposed pipeline, with Accept / Edit / Discard and «Weaknesses found». Reference: the Foundry's AIPlanner (ai-native plugin, agentic-foundry marketplace).

### 5.6 Bots

- **A bot is a folder** (`bots/<name>/`: SOUL.md, MEMORY.md, bot.json, `istruzioni/`, `registro/`, `chats/`) and **opens like a project** (same bar 2). Its settings are a form over `bot.json` (with the raw file next to it): platform, permission mode (Ask, Accept edits, Approve for me, Full access), triggers (chat + schedules), memory, daily budget, «how much may it disturb you» (everything / urgent only / daily digest), theme, Pause/Duplicate/Archive/Delete.
- **Creation**: «+ New bot» opens a step sheet (template or «Describe it in words» → SOUL.md draft; name and look; platform with a capability table; permissions and memory; projects, **none checked**; triggers; SOUL.md preview) that creates the folder and opens the bot.
- **SOUL.md** has a **History** (versions with Restore). From the bot's chat, «from now on…» produces a **change proposal** to SOUL.md (diff, Apply/Discard).
- **MEMORY.md**: a switch per bot, **default «proposes and I approve»** (new entries stay pending with Approve/Discard and an Attention; the other mode, «writes by itself», adds them with Undo). *Default, changeable.*
- **Scale to 50**: an «All bots» list with search, filters (group, project, state active/paused/archived), pin; per project a **maximum of concurrent bots** with a visible queue; daily budget; the hint «idle for 3 weeks: archive?».

### 5.7 Unified Attention

A single page with everything waiting for you (bot proposals, pipeline gates, pending memories, stopped terminals, errors). A **by bot / by project** switch, collapsible summary rows («Reviewer: 6, 1 urgent»), at the bottom «Not disturbing» (daily digests and silenced bots). At the top, the **Running now** box.

### 5.8 Themes with templates

- Themes: **Light**, **Dark** (also «as the system»), **TeamSystem** (tokens `teamsystem-tokens.css`, Roboto if installed, brand-blue bar 1, brand strip), **SacredSpace** (tokens `sacredspace-tokens.css`, local Jost + EB Garamond, only ink and paper, sharp corners, 62ch measure, Inverse variant, logo animated once).
- A **global** choice in Settings with **live preview cards**; **overridable per project and per bot folder** («Same as the app» or a theme). The pane and bar 2 follow the open thing; bar 1 stays on the app's theme.
- The theme brings its **template**: typography, radii, spacing, logo, accent, applied to the markdown preview and the chat too. **«New note from a template»** per theme (readings of the design systems, not official files).
- Compatibility: the ids `system` and `teamsystem` are the Swift app's; `sacredspace` is new (the Swift app, if it finds it in `projects.json`, falls back to `system`).

### 5.9 Principles that stay constraints

Airy and light; labels next to the icons; short transitions (150–200 ms), no jerks; no polling; no heavy work on the interface thread; no state depends on color alone.

---

## 6. Rounds (each one a prompt for Claude, specs in `impl/`)

Order decided on 5 Dec (t83u and bot spec rev. 2): **stable project chats first**, then terminal and Sessions, then Attention and files; bots and the agent map only after. Every round has its spec in `impl/Tn-*.md` with goal, out of scope, IPC commands and types, file layout, verifiable acceptance criteria and risks. Common rules in `impl/00-regole-comuni.md`.

| Round | Spec | Content | Acceptance in short |
|---|---|---|---|
| **T0** | `impl/T0-scaffold.md` | Tauri 2 + Vite/React/Tailwind in `tauri/`, data folder (`CORTEX_DATA_DIR`), protection of the real data, instance lock, reading `projects.json`, Light/Dark/TeamSystem/SacredSpace themes with tokens, two-bar shell, smoke mode | build and tests green; smoke on `/tmp` that prints the report; no write outside `/tmp` |
| **T1** | `impl/T1-progetti-chat.md` | Projects (add, remove, theme) and **stable project chats**: one file per chat + index, migration, stream-json via Channel, resume, summary, lock, permissions and denials, timeout, Stop, Claude Desktop-style UI | the criteria of §5 of `spec-bot-v1.md` as tests with the fake CLI; streaming bench |
| **T2** | `impl/T2-terminale-sessioni.md` | Rust PTY + xterm.js (tab next to the chat), agents, resume, ⇧Enter; worktree Sessions + log + diff + Approve/Discard | PTY and git tests on `/tmp`; same `terminals/`, `sessions.json` files |
| **T3** | `impl/T3-attenzioni-impostazioni.md` | Unified Attention (`attentions.json`), grouping, «Running now»; Settings (agents, chat, terminal, themes with preview) | persistence and grouping tests; agent registry as in Swift |
| **T4** | `impl/T4-file-note.md` | Files: tree, filter, ⌘P, CodeMirror 6 (Live/Source/Read), autosave, conflicts, watcher, notes from templates | first frame < 100 ms at 200 KB and 2 MB; 2,000 notes off the UI thread |
| **T5** | `impl/T5-bot-cartella.md` | Bot as a folder (same bar 2), creation, settings, MEMORY with a switch, SOUL with history, `cortex_*` MCP, timed triggers, modes, queue and budget, «All bots» | bot spec rev. 2 + prototype; tests on the modes with the fake CLI |
| **T6** | `impl/T6-mappa-agenti.md` | Discovery of the agentic system in the folder (instructions, agents, commands, skills, hooks, MCP, plugins/marketplaces), agent detail, Marketplace, Running now | scanner on `/tmp` fixtures; no network; no write without confirmation |
| **T7** | `impl/T7-pipeline.md` | Cooperation pipelines (graph, HITL/HOTL/COMMAND gates, questions.md, notary), whiteboard + timeline, «Read with AI» | model and notary tested in Rust; runs with the fake CLI |
| **T8** | `impl/T8-parita-release.md` | Parity checklist, measured performance, Release build, side-by-side installation | checklist signed by Francesco; `.app` < 20 MB; RAM and startup measured |

Installation of the Tauri `.app` **only after T8** and only if the Swift app is not running, with a backup. Until then it runs as a debug build with `CORTEX_DATA_DIR=/tmp/...`. Until T8 the Tauri app **does not write** to the real data folder (read-only, see T0), unless explicitly allowed.

---

## 7. Repo strategy

**Recommendation: a `tauri/` folder in the same repo** `fmondora/cortex`, without touching `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`. A single history, the same security rules, the README updated at the top («two shells, same data»). No new repo is created unless you ask for it.

The Swift app in `~/Applications/Cortex.app` **stays the everyday one** until parity (T8). Round 11, if you want, can be installed in the meantime (today it is not). The two apps must not be kept open together writing to the same data folder (see the instance lock).

**Signing (Tauri 2 documentation, `v2.tauri.app/distribute/sign/macos`):** for **local** use an *ad hoc* signature is enough (`signingIdentity: "-"`, no Apple ID). On Apple Silicon the app starts; sometimes macOS asks for an ok in Privacy & Security. To **give it to others** a Developer ID and notarization are needed (`APPLE_ID`, app-specific password, `APPLE_TEAM_ID`). In v1 we stay on the ad hoc signature, unless you want to notarize already.

---

## 8. Risks and open questions

**Technical risks**

- **WKWebView / xterm WebGL.** Open issues about ghosting with Claude Code-like output in Tauri (xterm #5847, even without transparency in some reports) and broken rendering on macOS betas in Safari (#5816; in xterm 6 the Canvas addon is gone). Mitigation: no `allowTransparency`, try WebGL, immediate fallback to the DOM renderer, spike already in T0/T6.
- **`node-pty` does not exist here.** The PTY is Rust only. It is a piece to do well (resize, signals, `TERM`, UTF-8, process group).
- **Claude's full-screen renderer** in the terminal (the «didn't finish starting» message): it stays a PTY topic (size at startup, gentle close, `TERM_PROGRAM=Cortex`, variables). It must be taken from the plan of prompt 11 / the spec, it does not go away by itself.
- **MCP.** It keeps being passed to Claude via flags and the project's `.mcp.json`, as today. No MCP host is reimplemented in the WebView.
- **Tauri events used as streams by mistake.** The documentation advises against it: chat and PTY only on Channels.
- **Two apps on the same JSON files.** Without an instance lock the files get corrupted. It must be in place before the «round trip» checks.
- **Immature `tauri-plugin-pty`.** Better our own module; the plugin is only a spike, **to be verified**.
- **Playwright on the real app, on macOS, is not official.** Real E2E = WebdriverIO. Playwright stays for the fast tests with fake IPC.

**Open questions (rev. 3: what was open now has a default, changeable)**

1. Notes: **CodeMirror 6** (default). Tiptap only if you ask for it, accepting the risk on large notes.
2. **`tauri/` in the same repo**, on a `tauri` branch born from `ux-prototipo` (= `main` + prototype) (default).
3. v1 **macOS only** (default).
4. Bundle id `dev.mondora.cortex.tauri`, name «Cortex Tauri», side by side with the Swift app until T8 (default).
5. **Ad hoc signature** locally (default); Developer ID and notarization only if it ever needs to be distributed.
6. Round 11 in the Swift app: whether to install it is still to be decided (today it is not). Tauri reads both the new and the old format anyway.
7. After T8: the two apps **side by side for a while**, then we decide (default).
8. WebGL in the terminal: **automatic fallback to the DOM**, with a switch in Settings › Terminal (default).
9. UX: defined on the prototype (§5). Still to confirm, the *defaults, changeable* marked in §5: the name «Sessions», the terminal as a tab next to the chat, MEMORY.md «proposes and I approve», no single sidebar.

---

*Verified references: Tauri 2 docs (events, Channel, `shell`/`fs`/`notification`/`path` plugins, WebDriver, macOS signing); crates `notify` / `notify-debouncer-full`; `portable-pty` via `tauri-plugin-pty` 0.3.1; xterm.js issues #5847 and #5816. Not verified on a build of ours: idle RAM, real cold start, WebGL on your Mac, everyday maturity of `tauri-plugin-pty`, community Playwright bridge.*
