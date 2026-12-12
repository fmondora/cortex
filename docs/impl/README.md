# Cortex Tauri implementation specs

| File | Round |
|---|---|
| `00-regole-comuni.md` | common rules for every round |
| `T0-scaffold.md` | Tauri 2 scaffold, protected data folder, themes, two-bar shell |
| `T1-progetti-chat.md` | projects and stable project chats (priority) |
| `T2-terminale-sessioni.md` | terminal (tab next to the chat) and worktree/diff Sessions |
| `T3-attenzioni-impostazioni.md` | unified Attention, Running now, Settings |
| `T4-file-note.md` | file tree, CodeMirror 6, notes from templates |
| `T5-bot-cartella.md` | bot as a folder, creation, memory, triggers, scale to 50 |
| `T6-mappa-agenti.md` | agentic system map, Marketplace |
| `T7-pipeline.md` | cooperation pipelines (gates, notary, «Read with AI») |
| `T8-parita-release.md` | parity, measurements, release, installation |
| `T9-correzioni.md` | GFM Markdown tables; marketplace origin distinct from where it runs |
| `T10a-chat-terminale.md` | one chat = one Claude session with two views (Chat · Terminal); step zero; pause and limit of agent terminals; busy folder → new Session |
| `T10b-terminale-tema.md` | theme colors in the terminal (ANSI palette, Claude's ANSI theme); your messages recognizable, ⌘↑/⌘↓ |
| `T11-ripresa.md` | pick up where you left off: window, place, tab/chat/file/terminal per project and bot; no process at startup; notice for a data folder in `/tmp` |
| `T12-running-and-bot-sessions.md` | «Running» says who started what; bot Sessions are proposals |
| `T13-english.md` | Cortex in English (T13a UI and strings, T13b comments and identifiers, T13c docs) |
| `T14-critical-review.md` | critical review of the whole app |
| `T15-bots-in-chat.md` (only on `bot/dev`) | bots in chat: one chat per bot, animated face, choices, visible handoffs |
| `T16-knowledge-tabs.md` | Obsidian-style tabs for notes (T16a done; T16b knowledge view on hold) |
| `T17-areas.md` | the user-facing «Projects» become «Areas» (identifiers stay `project`) |
| `T18-knowledge.md` | Knowledge section, MCP registry, unified search, Ask (T18a–T18d) |
| `T19-split-editor.md` | split view, typed tabs, monospaced live-preview Markdown editor (T19a–T19b) |
| `T20-open-improvements.md` | open improvements I1, I4–I7: Running starters, seed, checks, triage, reply language, schedule smoke (T20a–T20c) |
| `T21-fast-and-usable-knowledge.md` | Knowledge fast under load and clearer to use (I15; T21a–T21d) |
| `T22-engines-icons-resume-pipelines.md` | Codex and Qwen bots, area icons, reopen where I was, pipeline states/zoom/popover, attachments in chats (I16–I20, I22; T22a–T22f) |
| `T23-talk-to-cortex.md` | talk to Cortex: pinned notes in Knowledge, `@cortex` and the Cortex chat with app-action tools (I23; T23a–T23b) |
| `T24-terminal-permission-mode.md` | every terminal Claude starts with an explicit `--permission-mode`, shown and changeable on the tab (I25; T24a) |
| `T25-updates.md` | updates, code only, macOS: in-app updater inert without a key, release CI on `v*` tags, CI on every push (I27; T25a–T25b) |
| `T26-portability-ratchet.md` | `portability` check: Windows compile errors ≤ baseline 126, Unix-API allowlist that only shrinks (I28 round 0; T26a) |
| `T31-agents-everywhere.md` | Qwen and Grok bots from a real probe, bot no-output watchdog, area chats with any detected agent (I31; T31a–T31c) |
| `T32-chat-attachments-paste.md` | paste Finder files from the native pasteboard, several per paste, per-engine attachments from `fileRead` (I32; T32a) |

I26 (terminal, Claude and chat: one clear model) has no spec yet: it needs a hands-on pass with Francesco first.

Plan: `../piano-tauri.md` rev. 3. Bot: `../spec-bot-v1.md` rev. 2.

**Defaults, changeable** (to be confirmed with Francesco): MEMORY.md «proposes and I approve»; the name «Sessions»; the terminal as a tab next to the chat; no single sidebar; bots in `<data>/bots/<slug>/`; pipelines in `.cortex/pipelines/` in the repo; chats archived automatically after 4 days; no reading of the user's global files (`~/.claude/…`) in the agent map; the Tauri app read-only on the real data until T8; bundle id `dev.mondora.cortex.tauri`; an agent terminal paused after 30 min of inactivity, at most 6 live; at startup terminals come back paused, «Reopen the terminals that were live» off.
