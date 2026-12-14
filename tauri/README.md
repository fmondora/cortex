# Cortex Tauri

The Cortex app rebuilt in Tauri 2 (React in the WebView, Rust for files and processes). Specs: `../docs/impl/`
(common rules in `00-regole-comuni.md`, one file per round). Plan: `../docs/piano-tauri.md`.

**Glossary: Area** (formerly **Project**). Since T17 the UI and the bots say «Area» / «Areas»
(«Add area», «Enabled areas», «No areas yet»); identifiers, Tauri commands, tool names, on-disk keys and
files stay `project` (`projects.json`, `enabledProjects`, `projectID`, `cortex_list_projects`): see
«Names kept for compatibility». Older sections of this README may still say «project» for the same thing.

**Status: round T32b**: review fixes of T32a's paste of files (`../docs/impl/T32b-report.md`), below. Before it,
round T32a: files pasted in chats (`../docs/impl/T32-chat-attachments-paste.md`); round T34: review fixes (`../docs/impl/T34-review-fixes-report.md`). The release pipeline uploads and
publishes exact file lists. A Full turn runs in Claude Code's sandbox, and cannot change who may use Full: what it
writes into Cortex's own files is put back. Details in «Chat mode Full (T33)» → «Sandbox and Cortex's own files».

Round T32b: **T32a review fixes** (`../docs/impl/T32b-report.md`). A file URL on the pasteboard that Rust cannot
read, resolve or parse (a deleted file, an unmounted volume, `file://host/…`) is refused by name («The file is no
longer available.») instead of letting the page paste a Finder copy's icon image; when the system refuses every
file URL item, the composer says «Cortex may not read the clipboard». The page sends the file names its paste event
shows and Rust attaches only pasteboard files with one of those names («Not in the paste.»). The pasteboard is read
on the main thread; a paste of image bytes without `Files` (a screenshot) skips it. Files cut past 10 are named; the
same file reached by two paths is copied once; `attachments/./x` and a non-chat folder are no attachment folder;
the smoke's private pasteboard name must start with `cortex-smoke-`.

Round T32a: **paste files in chats, several at once, per engine** (`../docs/impl/T32-chat-attachments-paste.md`,
improvement I32). ⌘V of files copied in the Finder now attaches them, one chip each, exactly like a drop: the page
only says «a paste happened» (`paste_attachments`), **Rust reads the pasteboard itself** (`NSPasteboard`,
`public.file-url`) and hands the files to the T22f copy code; file URLs win over the icon image and names a Finder
copy also carries. A pasted screenshot (no file URL) goes through the T22f bytes path; plain text pastes as text.
The 10-file limit counts the chips already pending; the rest is refused by name. Attachments now follow each
engine's probe-verified `fileRead` in bot chats **and** in T31c area chats (Claude Code and Qwen Code today; Codex
and Grok stay off: «This engine has no verified file read»); a Qwen area chat reaches the copies with
`--include-directories`. Claude's argv and prompt block are byte-identical to T22f's. Details in «Attachments in
area and bot chats (T22f)» → «Paste of files (T32a)»; smoke `scripts/smoke-t32a.sh` (`CORTEX_SMOKE=chat-paste-files`,
a private pasteboard: the general one is never touched); `CORTEX_SMOKE=pasteboard-dump` prints the general
pasteboard's item types (types and counts only) for a hand check.

Round T33b: **bots in «Full access» can set Full** (`../docs/impl/T33-chat-mode-full.md` «T33b»). A
new `cortex_set_chat_full` sets Full on an area chat of an enabled area (main folder: only if the user already
confirmed the area) or on the bot's own chat, whose turns then run with T33's argv rule. The chat shows «Full · set
by <bot>»; a bot lowered later loses it at the next turn, with one line. Details in «Chat mode Full (T33)» → «Bots».

Round T33a: **chat mode Full** (`../docs/impl/T33-chat-mode-full.md`, improvement I33). An area
chat can run with the same tools as a terminal `claude`: no tool flags, no forced permission mode, the user's
settings and MCP servers. Never the default, picked in the chat's mode menu, one confirmation per area on the
main folder (revocable in the area's sidebar). Every mode downgrade writes one line in the chat; every area turn
tells the agent its mode. Details and limits in «Chat mode Full (T33)».

Round T25b: **release CI**: **release CI** (`../docs/impl/T25-updates.md` §3, improvement I27, CI side; T16b is on
hold). A `v*` tag runs `.github/workflows/release.yml`: it checks the tag against both versions, builds a universal
`.app`, signs, notarizes and signs the updater artifacts **only for the secrets that exist**, and drafts a GitHub
Release (always a draft; without signing and notarization a prerelease with a `…-UNSIGNED.zip` and no
`latest.json`). `.github/workflows/ci.yml` runs tsc, vitest, `cargo test` and the `portability` check on every push and pull
request, plus vitest and `cargo test` on `windows-latest`. The
logic lives in `scripts/release-preflight.sh`; neither workflow has run yet (no push from here). Details in
«Releases (T25b)»; smoke `scripts/smoke-t25b.sh`.

Round T25a: **in-app updates, inert without a key** (`../docs/impl/T25-updates.md` §2, improvement
I27, app side; T16b is on hold). A build whose config has an updater public key and an endpoint registers
`tauri-plugin-updater`: it checks after the window is shown, then every 6 h, and from Settings › Updates; an update
found puts a dot on the Settings entry and shows «Update available · X.Y.Z», the notes and **Install**. Nothing
downloads or installs without that click; the signature is verified by the plugin, a bad one is refused and the app
stays as it is. The committed config has no key and no endpoint: a local build is **inert** (no plugin, no timer, no
request; Settings › Updates says so). The update check is the **only runtime network access**, and only to the
configured endpoints. Details in «Updates (T25a)»; smoke `scripts/smoke-t25a.sh` (`CORTEX_SMOKE=updates`).

Round T29a: **a Claude terminal follows `/clear` and `/resume`** (`../docs/impl/T29-terminal-resume-latest-session.md`,
improvement I30). A new `SessionStart` hook tells Cortex when Claude's live session changes; the terminal record
follows it once the new conversation has content, so «Reopen» and the idle pause resume the conversation you were
last working in, and a bound chat follows too. A `--resume` that fails at start is retried once with the previous
id, never `--continue`. Details in «Chat and terminal (T10a)»; smoke `scripts/smoke-t29a.sh`
(`CORTEX_SMOKE=terminal-resume-latest`).

Round T24a: **every terminal Claude starts in an explicit permission mode**
(`../docs/impl/T24-terminal-permission-mode.md`, improvement I25; T16b is on hold). Every `claude` Cortex starts in
a terminal carries exactly one `--permission-mode`, right after the session flag: the bound chat's mode, otherwise
the terminal's own (`permissionMode` on its record), otherwise Settings › Chat's default (Read when missing or
unreadable); never `auto` nor `bypassPermissions`, which the argument guard now refuses too. The first Enter links
the chat in the process's mode. The tab and the Terminal list show Read / Plan / Edit; the terminal bar's menu
changes it and restarts Claude in the same tab with `--resume` (a running process asks first). Details in «Chat and
terminal (T10a)»; smoke `scripts/smoke-t24a.sh`
(`CORTEX_SMOKE=terminal-mode`).

Round T22f: **attachments in area and bot chats** (`../docs/impl/T22-engines-icons-resume-pipelines.md`
§6, improvement I22; T16b is on hold). The composer of an area chat and of a Claude Code bot's chat takes files:
📎 (the system picker, several files), a drop on the chat pane, or ⌘V of an image (a screenshot); a file copied in
the Finder and pasted says «Drag the file instead». Each file is **copied** (never moved, symlinks refused) into
`<data>/attachments/<chatId>/` (area chat) or `<data>/bots/<slug>/attachments/<chatId>/` (bot chat), names
sanitised, collisions suffixed (`name 2.png`), at most 10 files of 20 MB each per message. The prompt gets an
«Attached files» block of absolute paths, the turn reads them with `Read`: an area turn gets `--add-dir` on its
attachments folder (plus `Edit`/`Write` denials on it), a bot turn already runs in its folder. No new CLI flag:
`claude --help` has no local-image flag, so images go by path too. The user message keeps an optional
`attachments` key (old chat files read, Swift ignores it); without attachments the argv is **byte-identical**.
The transcript shows thumbnails (from the local copy, through an `invoke` returning bytes, no asset protocol)
and name · size; click: images in a viewer, text and Markdown in an item tab, anything else «Show in Finder». A
missing copy says «File no longer available». Where the turn has no `Read` (Ask, the Cortex chat, Codex and Qwen
bots) or the data folder is read-only the 📎 is disabled with the reason. Details in «Attachments in area and bot
chats (T22f)»; try it in «Try T22f by hand»; smoke `scripts/smoke-t22f.sh` (`CORTEX_SMOKE=chat-attachments`).

Round T22e: **pipeline states, zoom and pan, agent popover** (`../docs/impl/T22-engines-icons-resume-pipelines.md`
§5, improvement I20; T16b is on hold). `pipeline.json` may declare optional **system states** (`states`, and on
each node `from` / `to`, on a gate also `onReject`); without them the board derives implicit ones («Start»,
«after <node>», «Done»). Validation of the states only **warns** (shown under the board, never blocking). Runs
record each declared transition in the notary entry that causes it (new optional field `state: { from, to }`,
hashed only when present, so **every older chain still verifies**). The board gets a toggle **«Agents · States»**
(a state diagram with agents and gates as labelled transitions, the run's current state highlighted, a state
history beside the timeline), **zoom and pan** on both views (wheel or pinch around the pointer, drag the
background, − / % / + / Fit, ⌘+ ⌘− ⌘0 only while the board has focus, 25–400 %; a CSS transform on the DOM/SVG
layer, no bitmap), both **remembered per pipeline** in `tauri-state.json` (`pipelineViews`, optional), and an
**agent popover** anchored to the node (Esc, click outside, focus trapped and returned; Enter opens it). «Read
with AI» may propose states (existing node and state ids kept). An older pipeline loads, validates and saves
**byte-identical** to what the T7 code wrote. Format, example and details in «Pipeline states, zoom and the agent
popover (T22e)»; try it in «Try T22e by hand»; smoke `scripts/smoke-t22e.sh` (`CORTEX_SMOKE=pipeline-states`).

Round T22d: **reopen where you left off, for every view** (`../docs/impl/T22-engines-icons-resume-pipelines.md`
§4, improvement I18; T16b is on hold). The round began with an **audit** of every place and view (T11's and
those added after it), in «Reopen where you left off for every view (T22d)» below: each row says whether it is
saved, whether it comes back, and the test that proves it. The gaps it found are closed with **new optional keys**
in `tauri-state.json`: per place `agentsPage` (the Agents pane's page: map, agent, marketplace, or a pipeline with
its run and node, checked before it opens), `treeExpanded` (the Knowledge tree's open folders), `collapsedGroups`
(the folded source groups) and `recents` (quick open's recents, in order); at the top `cortexChat` (the Cortex chat
as the last place, and its conversation) and `settingsPane` (Settings open, and its section). The open note is
scrolled into view in the Knowledge list or tree when a place reopens. **Unknown keys are now kept** (at the top
and in each place), so a state written by a newer build survives this one; a T11-era file reads and rewrites
without loss (Rust round trip tests). T11's rules hold: restoring starts no process (counted), terminals come back
«Paused · restart», chats reopen on the same conversation, writes stay coalesced. A pipeline or run that is gone
opens the pipeline list, an unknown Settings section opens Settings, with at most the quiet restore line. Smoke
`scripts/smoke-t22d.sh` (`CORTEX_SMOKE=resume-all`): four launches, the **whole** `tauri-state.json` and the whole
UI snapshot compared field by field, plus a crash pass. Try it in «Try T22d by hand»; deviations in «Deviations
from the T22d spec».

Round T22c: **area icons** (`../docs/impl/T22-engines-icons-resume-pipelines.md` §3, improvement
I17; T16b is on hold). An area may have an **emoji** (one grapheme), a **lucide icon** from a curated set of 62
(`src/ui/areaIcons.ts`, the only module that imports them for areas) or an **image** (png or jpg ≤ 1 MB, told by
its first bytes, never the extension; decoded and resized in Rust so its longer side is 128 px, stored as
`<data>/area-icons/<UUID>.png`; no SVG, no remote URL). **Storage**: the `icons` key of the Tauri-only
`<data>/tauri-areas.json` (the T23a file, same rules: atomic write, sorted keys, unknown keys and kinds kept,
a corrupt file set aside); **`projects.json` is never touched** (a Rust test compares its bytes). **Setting it**:
sidebar 1's area menu «Change icon…» / «Remove icon» and the new **Icon** row of sidebar 2 (beside Theme) open
the picker (tabs Emoji · Icons · Image, search, arrow keys). **One `AreaMark`** (`src/shell/AreaMark.tsx`) in
the five places: sidebar 1, the area header (sidebar 2), quick open (⌘P), Attention (a group by area) and
Running (a row's «where» line). **Unset = today's look**: sidebar 1 keeps its initials tile and the
missing-folder mark; the other four places show no mark, as before. An image whose file is gone, or a lucide
name this build does not know, falls back to the initials in sidebar 1. Read-only data folder: icons shown,
not editable. Try it in «Try T22c by hand»; see «Area icons (T22c)» and «Deviations from the T22c spec».

Round T22b: **Qwen Code runs bot turns** (`../docs/impl/T22-engines-icons-resume-pipelines.md` §2,
improvement I19; T16b is on hold), on the T22a engine trait: `QwenEngine` next to `ClaudeEngine` and
`CodexEngine` in `src-tauri/src/bots/engine.rs`, no Codex code copied (the session-file walk and the engine home
are now shared helpers). **No flag assumed**: version (`0.29.0`), every flag, environment variable and excluded
tool, and where each was read, are in «Engines» → «Qwen Code». **A Qwen turn**: `qwen -p <prompt>
--output-format stream-json --auth-type openai -m <model> --approval-mode default --mcp-config <turn file>
--allowed-mcp-server-names cortex --allowed-tools mcp__cortex --exclude-tools … --append-system-prompt <system>
--include-directories <area>…` in `bots/<slug>/`, with `QWEN_HOME=<data>/engines/qwen/<bot UUID>/` and `HOME` =
that folder (so neither the user's `~/.qwen` nor any `.env` of theirs is read), `OPENAI_BASE_URL` = the local Ollama, `OPENAI_API_KEY=local`, usage statistics off; the
MCP token stays in the turn's file, as for Claude; chat turns name their session (`--session-id`) and resume it
(`--resume`). Its stream-json is Claude-shaped, so `QwenLines` reuses Claude's reader (plus: `tool_call` shown as
the tool it runs, in denials too, Qwen's tool names as Claude's, its two refusal texts, `error.message`). **The probe**
(`scripts/probe-engines.sh qwen`, run once by hand; fake `HOME`/`QWEN_HOME` in `/tmp`, the local model, no key)
confirmed headless, stream-json, model, per-turn MCP, **read-only turn** and resume; structured denials were not
exercised (`engines-probe.json`, Codex entry kept). **T22–T23 review fix round:** per-turn MCP (it failed in a
later real run) and the read-only turn (no refusal was ever observed, review M3) are back to `toVerify`, so
**`runs = false`**: no Qwen bot turn runs, «+ New bot» and the bot's Settings show Qwen Code «to be verified» and
do not let you pick it, and the runner refuses an existing Qwen bot with the table's note. The adapter stays
tested on the fake CLI (`RunnerConfig::unverified_engines`, tests and the debug `bot-qwen` smoke only). Chats stay Claude-only (§0 item 1). Try it in «Try T22b by hand»; deviations in
«Deviations from the T22b spec».

Round T22a: **Codex runs bot turns** (`../docs/impl/T22-engines-icons-resume-pipelines.md` §1,
improvement I16; T16b is on hold; T23a/T23b came before it in time). **An engine adapter per platform**
(`src-tauri/src/bots/engine.rs`, trait `Engine`): argv, environment and a line parser into the same turn events
the Claude path emits; Claude Code is the first implementation with **byte-identical argv**, Codex the second.
**No flag assumed**: version (`codex-cli 0.140.0-alpha.2`), every flag and `-c` key the adapter uses and where
each was read are in «Engines (T22a)» (under «Bots (T5)», after «Platforms»). **The probe**
(`scripts/probe-engines.sh codex`, by hand only; fake `HOME`/`CODEX_HOME` in `/tmp`, the local Ollama model, which
Codex bots no longer use since I25: the OpenAI path was not probed again; a
read-only turn that calls one `cortex_probe` tool, then a resumed turn) confirmed headless, JSONL output, model,
per-turn MCP and resume; structured denials were not exercised (`engines-probe.json`). The read-only turn was
recorded `yes` too, but the probe never asked for a write, so the T22–T23 review (M3) set it back to `toVerify`.
So `capability(Codex)` is `yes` but `readOnlyTurn` and `structuredDenials`, **`runs = true`**, and «Approve for
me» stays off for Codex (`supports`/`clamp` unchanged). **Bot creation**: «+ New bot» and the bot's Settings let you pick Codex;
the model field is prefilled with the platform's `defaultModel` (a new optional key of `bot_capabilities`;
none for Codex since I25: empty = Codex's own default).
**A Codex turn** (I25: OpenAI through your account, no longer the local Ollama model):
`codex exec --json … --sandbox read-only [-m <model>]` in
`bots/<slug>/`, only the `cortex` MCP server through `-c mcp_servers.cortex.*` (the token by name through
`env_vars`, never in argv), Codex's own home in `<data>/engines/codex/<bot UUID>/` (the user's `~/.codex` is
never read; sign in there once, see «Sign-in» below), the system prompt in the message; chat turns resume the thread (`exec resume <thread id>`). Chats
stay Claude-only (§0 item 1). Try it in «Try T22a by hand»; deviations in «Deviations from the T22a spec».

Round T23b: **talk to Cortex** (`../docs/impl/T23-talk-to-cortex.md` §3, improvement I23, second
half; T16b is on hold). **`@cortex` in any chat** (an area's or a bot's, not Ask): a message whose first word is
`@cortex` goes to Cortex instead of the chat's agent; the composer shows a «Cortex» chip as soon as the text
starts with it (Backspace at the start of the field, or a click on the chip, removes it). The message and the
answer stay in the same transcript marked «Cortex». **The chat agent's session is not touched**: a Cortex turn
is one-shot (a fresh Claude session each time), never sets the chat's `claudeSessionID`, last folder or last
run, and the agent's next turn resumes its own session, so it does not see the Cortex exchange. **The Cortex
chat**: «Cortex» in sidebar 1 above the areas, its conversations in sidebar 2, stored like a bot chat in
`<data>/cortex/chats/` and resumed across restarts (its Claude session is resumed, no process at startup).
**Who answers**: Claude headless on the chat stream path, with `--tools ""`, only the `cortex` MCP server
(`--strict-mcp-config`, `--allowedTools mcp__cortex`) and `<data>/cortex/` (`0700`) as its folder; an English
system prompt that tells it to resolve names with the tools, ask with several matches, do one action at a time
and answer in the user's language. **Tools** (a handler of its own, only these): `cortex_pin_note`,
`cortex_unpin_note`, `cortex_open` (area, note, pane, pipeline, bot), `cortex_create_note`, plus
`cortex_list_projects`, `cortex_project_status`, `cortex_search`, `cortex_read` to resolve names. **Scope**:
the areas where «Cortex may act here» is on (the area's context menu in sidebar 1; on by default,
`tauri-areas.json` `cortexOff` lists the others) and whose folder is there. **Names are resolved in Rust**
(exact path, then file name or title ignoring case and accents, then the index's title hits): several matches
act on nothing and come back as numbered choices. **Same backend as the UI**: pins through T23a's `PinStore`
(the Pinned group updates on `pins-changed`), notes through `create_note` with the templates now in one JSON
both sides read, opens through a `cortex-open` event the UI handles with the quick switcher's code. **Every
action can be undone** from its transcript line or from a toast (bottom right, 6 s, one at a time) and is
appended to `<data>/cortex/actions.jsonl`. **Creating a note** runs directly only from an Edit-mode chat of
that area; elsewhere the transcript asks «Create “Title” in folder/ from <template>? · Create · Cancel». Try it
in «Try T23b by hand»; details in «Talk to Cortex (T23b)»; deviations in «Deviations from the T23b spec».

Round T23a: **pinned notes in Knowledge** (`../docs/impl/T23-talk-to-cortex.md` §2, improvement
I23, first half; T23b «Talk to Cortex» comes next; T16b is on hold; the T22 rounds are specified but not in
the code yet, so `tauri-areas.json` is created here with the rules of T22c, which only adds `icons`). **A
«Pinned» group** sits at the top of an area's Knowledge column, above Notes & files: hidden when empty, the
same group look (folds, count), in pin order (newest last); drag a row or press ⌥↑/⌥↓ on it to reorder; a
click opens the note like a row of Notes & files. **Pin to knowledge / Unpin from knowledge** in three
menus: the context menu of a note or file in the Knowledge column and in the tree (Folders), the editor
header's «Note actions» (…) menu, and the tab menu (beside the tab's own Pin, which is T16a's pinned tab
and unchanged). Only notes and files of an area, never a bot's folder, a memory, a chat or an MCP server.
**Pins are app state**, never written into the note: `<data>/tauri-areas.json`, key `pinned`
(`{ "<UUID>": ["rel/path.md", …] }`). **Rust is the only writer** (`pins_get`, `pin_note`, `unpin_note`,
`pins_reorder`, event `pins-changed`), and T23b's Cortex tools will call the same `PinStore` functions.
**Moves are followed in Rust** from the area watcher's rename pairs, by file identity, even when the note is
not open (the areas with pins are watched from startup); a rename in Cortex moves the pin at once. **A pinned
note deleted** disappears from the group with a quiet line «kpi-acqua was deleted and unpinned» (dismissable;
no Attention, no dialog); one missing at startup is dropped the same way. **Read-only data folder**: the
group shows, Pin/Unpin and reorder are disabled with the reason as tooltip. Try it in «Try T23a by hand»;
details in «Pinned notes (T23a)»; deviations in «Deviations from the T23a spec».

Round T21d: **MCP, Ask and search usability** (`../docs/impl/T21-fast-and-usable-knowledge.md`
§4, improvement I15 B3–B6, B9; T16b is on hold). **Saving an MCP keeps what you are reading**: the saved
entry opens in a new tab next to the note (an empty «New tab» is reused; pinned or unsaved tabs are never
replaced). **«Test connection» is in the Add/Edit MCP sheet**: the same probe as the saved entry's button,
on the form's values before saving (new command `mcp_test_draft`); secrets travel to Rust in memory only,
are never written, logged or shown back, and are cut out of whatever the server answers; the result stays in
the sheet and Save works whatever it says. **Ask chats are titled from the first question** (header,
«Earlier questions», Knowledge history; older Ask chats still titled «Nuova conversazione» on disk show
their first question, the files untouched) and the field says «Ask about this area…». **Search results read
like the Knowledge column**: the title first (never a note's path), where it is as muted text (the path, the
bot, «Chat», «Session»), and a plain-text snippet (no frontmatter, `**`, code fences or link syntax) cut on
whole words with «…» and the match highlighted; the Ask tools get the same text. **User words**: «Added in
Cortex.», «No MCP servers in this area yet.», file and store names only in tooltips (list below). **A missing
area** is disabled with «Folder not found» in Add MCP, in an entry's areas and in an agent's MCP scope, and
Rust refuses to add one. Try it in «Try T21d by hand»; details in «MCP, Ask and search usability (T21d)»;
deviations in «Deviations from the T21d spec».

Round T21c: **shell usability** (`../docs/impl/T21-fast-and-usable-knowledge.md` §3,
improvement I15 B1, B2, B7, B8; T16b is on hold). **One switcher**: the pane's «Chat · Terminal · Knowledge ·
Agents» is the only one; sidebar 2 has no tabs and shows what belongs to the pane on screen (the chats; the
Running now, Sessions and terminals list beside Terminal and a Session; the source groups beside
Knowledge; the agentic map and agents beside Agents), the bot sidebar likewise. **The editor header fits**:
the file name comes first, its folders after it (shortened in the middle below 520 px, the full path in
the tooltip), the Live · Source · Read switch becomes one button with a menu below 520 px and «Beside the
chat» is its icon below 720 px, so a 360 px split pane shows the name and an uncut mode control. **Sidebar 2
is resizable** (drag its right edge or ←/→/Home/End on it; 240–480 px, default 300; double-click resets),
remembered as the new optional `sidebar2Width` in `tauri-settings.json`; its texts truncate with a tooltip,
the search field says «Search», the bots counter reads «Bots: 0 of 2 running» (queued in the tooltip).
**⌘, opens Settings** (the app menu has «Settings…» with ⌘,; the shortcut works in text fields too and
never stacks). Try it in «Try T21c by hand»; details in «Shell usability (T21c)»; deviations in «Deviations
from the T21c spec».

Round T21b: **an agent writing into an open area** (`../docs/impl/T21-fast-and-usable-knowledge.md`
§0 and §2, improvement I15 A; T16b is on hold). Rust keeps **one incremental snapshot per area**
(`files/snapshot.rs`): the watcher's paths update it (a stat, and the first 16 KB of a changed note), so a
burst of new notes costs **no walk** (one at the first scan, on `rescan`, and a walk of just the folder for
a folder move). `scan_files` answers from it while the watcher runs; triage and the search index read it
through the `AreaFiles` trait. `files-changed` is **coalesced** (`files/coalesce.rs`: at most one event per
area every 250 ms, the union of the paths, the last one always delivered), triage has **one worker** with a
coalescing queue that looks **only at the changed notes** (a full pass only at launch and on rescan), and
the WebView asks for a **patch** (`files_changes(projectId, sinceRevision)`: added or changed entries,
folders, removed paths, or `full: true`) and updates the tree and the sorted notes list in place. Our own
autosave updates one entry and reloads nothing. The caps count **notes first**: 5,000 notes always listed,
other files fill what is left of 20,000. Try it in «Try T21b by hand»; how it works in «Incremental area
snapshot (T21b)»; deviations in «Deviations from the T21b spec».

Round T21a: **the cold open of a large area** (`../docs/impl/T21-fast-and-usable-knowledge.md`
§0 and §1, improvement I15 A; T16b is on hold). The Knowledge tree and the notes list are **windowed**: only
the rows in the column's viewport (plus 8 above and below) are in the DOM, at a fixed height, so expanding
«Notes» with 2,000 notes takes 10–15 ms instead of half a second and **every note is reachable** (the
200-row cap and its «N more» line are gone from the notes list). **One tree per area**: the tree lives in the
Knowledge column; the pane's new-tab view shows the counts, the recents and the prompt. **One scan per
open**: one `scan_files` in flight per area in the frontend, one walk per area at a time in Rust with a
shared (never taken) cache, and the notes' titles and tags kept in a new rebuildable `scan-cache.json`, so a
later launch reads only the notes that changed. **Launch work after the first screen**: the search index
starts at least 2 s after the window and only once the frontend has drawn, triage after the index's first
pass (at the latest 8 s after launch). The tree filter waits 120 ms after the last key. Try it by hand in
«Try T21a by hand»; how it works in «Cold open of a large area (T21a)»; deviations in «Deviations from the
T21a spec».

Round T20c: **the bot scheduler under smoke, the reply language, the Running summary**
(`../docs/impl/T20-open-improvements.md` §0 and §3, improvements I7, I6, I1; T16b is on hold).
`CORTEX_SMOKE=bot-schedule` (debug only) is the one smoke mode that starts the bot timer, on a fake clock
(`CORTEX_FAKE_NOW`, `CORTEX_FAKE_STEP`, honored only there): `scripts/smoke-bot-schedule.sh` proves a run at
the due time, no second run in the same slot, exactly one catch-up after a simulated sleep, and a turn
under «disturb only if urgent» whose Attention is quiet. Every other smoke mode (the T5 `bot` one included)
starts no timer. A bot's Settings have **«Reply language»** (optional `bot.json` key `replyLanguage`, e.g.
`"it"`; absent = the language of the last message): it adds the line «Reply in Italian.» to the prompt.
The bar-1 «Running» tooltip (and the button's accessible description) sums up by who started what («3
running: 1 bot turn, 2 terminals started by you»); a Running title never repeats its program, in Rust too.
Try it by hand in «Try T20c by hand»; how it works in «Scheduler, reply language and Running summary (T20c)»;
deviations in «Deviations from the T20c spec».

Round T20b: **`cortex_run_check` and the «To triage» input** (`../docs/impl/T20-open-improvements.md`
§0 and §2, improvement I5; T16b is on hold). A bot runs a check **its area's repo declares** in
`.cortex/checks.json` (by name only, never a command or an argument from the bot), in the area folder or in a
Session's worktree, in its own process group with a timeout that kills the whole group; it gets back
`{check, status, steps, testsPassed?, testsFailed?, durationMs}` (cargo test and vitest counts). «Ask»: a
proposal; «Accept edits» / «Approve for me»: inside Sessions only; «Full access»: anywhere. A check in a
worktree holds it like a Session agent. Docs go through Sessions (no new write tool; said in the bot prompt).
Notes tagged `#triage` are listed on the Attention page («To triage», per area, Open and Mark handled) and,
for a bot with «Receives notes to triage» on, each new one becomes **one task**, once; its reply marks the
note handled «by <bot>». The note is never edited; the state lives in `<data>/triage-state.json`. Try it by
hand in «Try T20b by hand»; how it works in «Checks and To triage (T20b)»; deviations in «Deviations from the
T20b spec».

Round T20a: **a headless seed/import command** (`../docs/impl/T20-open-improvements.md` §0 and
§1, improvement I4; T16b is on hold). `cortex-tauri --seed <manifest.json> [--dry-run]` (alias `--import`)
creates areas and bots from a JSON manifest through the same store code the UI uses, without a window or
timers, prints one JSON report and exits (0 ok, 2 conflicts, 1 errors). Idempotent (a second run reports
everything «exists» and writes nothing); an existing item with other settings is reported as a conflict and
never overwritten; on the real data folder it refuses exactly like the app (write access off, Swift app
open, another instance holding the lock). Try it by hand in «Try T20a by hand»; the manifest and the rules in
«Seed/import (T20a)»; deviations in «Deviations from the T20a spec».

Round T19b: **a monospaced live-preview Markdown editor** (`../docs/impl/T19-split-editor.md`
§0, §2 and I14; T16b is on hold). Notes are written in a monospaced font (`ui-monospace` by default, family
and size in Settings › Appearance, applied at once to every open note); Live renders headings (by weight
and size), emphasis, bullets, **task checkboxes** (a click toggles `[ ]`/`[x]` in the text), code blocks
(highlighted, fences only while the cursor is inside), tables, links and **`[[wikilinks]]`** (resolved like
Swift: stem, then path, then title; a click opens the note, ⌘-click a new tab; unresolved ones dimmed), and
shows the raw syntax on the line being edited. Saving is **byte-stable**: an unedited note is never
written, and an edit changes only the edited lines' bytes (line endings of the others included, even in a
mixed-endings file). Try it by hand in «Try T19b by hand»; how it works in «Live-preview editor and font
(T19b)»; deviations in «Deviations from the T19b spec».

Round T19a: **split view and typed tabs** in the Knowledge pane (`../docs/impl/T19-split-editor.md`
§0, §1 and I14; T16b is on hold). Up to 4 panes (2×2), each with its own
tab strip: ⌘\ splits right, ⌥⌘\ down, or drag a tab onto a pane's edge; tabs move between panes by drag;
draggable dividers; one active pane (outlined) that the T16a shortcuts act on, ⌘⌥←/→ moves the focus. Tabs
are typed (note, file, memory, chat, session, MCP server, Ask, MCP result, Ask answer) and all come back
after a restart; an MCP test result and an Ask answer open as **read-only snapshots** with their time and
source, and Refresh runs the source again. Try it by hand in «Try T19a by hand»; how it works in «Split
view and typed tabs (T19a)»; deviations in «Deviations from the T19a spec».

Round T18d: **Ask with citations, `cortex_search` and `cortex_read`** (Knowledge › Ask, a
chat whose agent has only Cortex's two knowledge tools on the area and answers with numbered citations that
open the item at the cited lines; bots get both tools and keep `Read Glob Grep`; `../docs/impl/T18-knowledge.md`
§0, §1, §5; T16b is on hold). Also: «Files» never names a section (a guard next to the «no visible Project»
check). Try it by hand in «Try T18d by hand»; how it works in «Ask and the knowledge tools (T18d)»;
deviations in «Deviations from the T18d spec».

Round T18c: **unified local search** (SQLite FTS5 index over notes and files, bot memories,
chats and Sessions of each area; ⇧⌘F and a search field in Knowledge; `../docs/impl/T18-knowledge.md` §0,
§1, §4 and I13). Try it by hand in «Try T18c by hand»; how it works in «Unified local search (T18c)»;
deviations in «Deviations from the T18c spec».

Round T18b: **MCP registry, secrets in the Keychain, agent MCP scope, call log**
(`../docs/impl/T18-knowledge.md` §0, §1, §3 and I13). Try it by hand in «Try T18b by hand»; how it works
in «MCP registry and agent scope (T18b)»; deviations in «Deviations from the T18b spec».

Round T18a: **the Knowledge section replaces Files** (`../docs/impl/T18-knowledge.md` §0–§2). Try it by
hand in «Try T18a by hand»; how it works in «Knowledge (T18a)»; deviations in «Deviations from the T18a
spec».
1. **Navigation**: the pane and sidebar tab «Files» is now «Knowledge» (the persisted pane id stays
   `files`, so `tauri-state.json` keeps working). «Files» is no longer a section name anywhere.
2. **Four source groups** per area, each folding, with a count: **Notes & files** (notes by title, then
   the other files; a «Notes | Folders» toggle stored in the existing `notesView` setting shows the folder
   tree instead), **MCP servers** (from the area's `.mcp.json` and the like, via the agentic map,
   «not probed» until «Test connection», which asks first), **Bot memories** (`SOUL.md`, `MEMORY.md`,
   `istruzioni/*.md` of the bots enabled in the area) and **Session & chat history** (the area's chats and
   Sessions, newest first). They sit in the Knowledge pane's left column, or in sidebar 2 when its
   Knowledge tab is open (then the pane does not repeat them).
3. **Read-only items in tabs**: memories, chats (a transcript), Sessions (status, branch, changes,
   prompts) and MCP servers open in the same tab strip as notes, with a «Read-only» badge, no editor and
   no save path; «Open the chat / session / bot» leads to the live thing. Rust reads them
   (`src-tauri/src/knowledge.rs`, commands `knowledge_sources` and `read_knowledge`); there is no write
   counterpart and nothing goes through `WriteGate`.
4. **Bots**: a bot's Knowledge tab shows its own folder (as Files did) and its memories.
5. **Checks**: the T17 allowlist entry for the untranslated go-ahead is gone from
   `scripts/check-english.mjs` (see the deviations); the Italian detector, the «no visible Project» check
   and `check-english.sh` stay green. Smoke `scripts/smoke-t18a.sh` (`CORTEX_SMOKE=knowledge-sources`).

Round T17: **«Projects» renamed «Areas» in the UI and in what the bots read**
(`../docs/impl/T17-areas.md`). Try it by hand in «Try T17 by hand»; deviations in «Deviations from the
T17 spec».
1. **Glossary and UI**: every visible «Project(s)» (rail, menus, tooltips, `aria-label`s, empty states,
   dialogs, confirmations, Settings, bot sheet and sidebar, Attention grouping, Running, banners) is now
   «Area(s)», with the grammar fixed («an area», «the area’s», «Pick an area»). The glossary keys stay
   (`L.projects`, `L.addProject`, …); the strings that were hardcoded moved into `src/ui/labels.ts`
   (`L`, `P`, `T`, T17 blocks). Rust messages the UI shows («Area not found.», «The area is not a git
   repository.», plugin and link errors) say «area» too.
2. **Bots**: the system prompt (`Areas:` section, «enabled areas»), the `cortex_*` tool and parameter
   descriptions («List of all Cortex areas…», «area id»), the errors the bot reads («Unknown area: …»,
   «The area is not enabled for this bot…») and the starter SOULs and run prompts. Tool names and
   parameter names are unchanged.
3. **Checks**: `src/ui/areaWords.ts` finds «project» in rendered text and labelling attributes; vitest
   runs it after every test on what is on screen (`src/test/setup.ts`), `src/test/t17.test.tsx` checks
   the glossary, the grammar, the detector's bite and scans every UI source for string literals or JSX
   text saying «project»; `scripts/smoke-t17.sh` walks the T13a screens in the real window
   (`CORTEX_SMOKE=areas`), proves the bite (`areas-plant`) and loads a pre-T17 data dir unchanged.
4. **Zero migration**: nothing on disk was renamed; a data dir written before T17 loads as it is
   (`t17_bot_json_before_the_round_round_trips`, smoke-t17).

Round T16a: **Obsidian-style tabs in the Notes pane** (`../docs/impl/T16-knowledge-tabs.md`
§0–§2; §3, the knowledge view, is round T16b). Try it by hand in «Try the tabs by hand (T16a)»; formats
in «Tabs in the Notes pane (T16a)»; deviations in «Deviations from the T16a spec».
1. **Tabs**: a strip above the Files pane (renamed «Notes» in T16b). Opening a note (tree, ⌘P, recents,
   «New note») activates its tab if it is open, else goes into the active tab when that tab is not
   pinned and has nothing unsaved, else into a new tab after it. ⌘T new tab, ⌘W close tab, ⌘1–⌘8 tab n,
   ⌘9 last, ⌃Tab / ⌃⇧Tab next / previous, middle-click closes, drag reorders, right-click Pin / Unpin and
   Close, a pin icon on pinned tabs (first, narrower, never replaced, ⌘W only shows a hint), a dot for
   unsaved changes, path and shortcuts in the tooltip. At most 30 tabs.
2. **Per-tab state**: only the active tab's editor is mounted; scroll, selection and unsaved text of the
   others stay in the store (the T4 `draft`, plus the remembered view) and come back on activation.
   Closing a dirty tab saves it first; if that fails (error, conflict, vanished file) the pane asks
   Save / Discard / Cancel. Conflict, missing-file and read-only banners belong to their tab.
3. **⌘W never closes the window from the Notes pane**: the app menu is Tauri's default with one change,
   File › Close Window is a Cortex item with ⌘W that reads «Close Tab» and closes the active tab while
   the Notes pane is visible (`set_notes_tabs`), the window otherwise; Window › Close Window (no
   shortcut) always closes the window.
4. **Restore**: the tabs of every project and bot (order, pinned, active) go to `tauri-state.json`
   (`tabs`, beside `file`) and come back at the next start; tabs whose file is gone are dropped silently;
   a state without `tabs` opens `file` as one tab.

Round T14: **fixes from the critical review** (`../docs/impl/T14-review.md`). Outcome per
finding in «T14 review outcome»; try it by hand in «Try T14 by hand»; deviations in «Deviations from the
T14 spec».
1. **Workspaces come from their Session** (R-2): a chat or terminal workspace sent by the webview, or
   read from a chat or terminal file, is trusted only through `sessions.json`: the id must be a live
   Session of the same project, the path and title are the Session's. A chat whose saved path does not
   match is a lost worktree (no Edit without the main-folder confirmation, no sending).
2. **Edit chats in a worktree stay in the worktree** (R-3): `Edit(./**) Write(./**)` instead of bare
   grants, and `.git` denied. Main-folder Edit chats are unchanged (Swift parity).
3. **The worktree lock is respected** (R-4, R-5): Approve and Discard are refused while a chat, a
   terminal agent or a pipeline run holds the worktree, and hold the lock while they run; a pipeline run
   holds its worktree's lock until it ends; a Session agent does not start in a held worktree.
4. **MCP access counts as writing for bots** (R-6): a chat with project MCP servers or MCP access needs
   a proposal in «Accept edits» and «Approve for me».
5. **Owner decision (6 Dec 2026)**: R-1 (bot turns can read any file) is **not** fixed; bot reads stay
   as they are, and the broad Bash rules inherited from Swift are not tightened.

Round T13c: **the docs speak English**. Try it by hand in «Try T13c by hand»; deviations in
«Deviations from the T13c spec».
1. **Translated**: this README, `PARITA.md`, `UI.md`, every spec in `../docs/impl/`,
   `../docs/improvements.md`, `../docs/piano-tauri.md`, `../docs/spec-bot-v1.md`. Same content, same
   commands, flags, paths and code identifiers; file names unchanged (links from commits and prompts).
   Rust test names and vitest titles quoted in the docs are the current ones (renamed to English in
   T13b). What stays Italian on purpose: the commands of the «try it by hand» blocks (fixture paths and
   names such as `/tmp/cortex-prova/progetti/alfa`, `agente-finto`, kept exactly as they run), the
   on-disk names (`istruzioni/`, `registro/`, `tauri-scrittura.json`, `passaggio-dati.sh --esegui`…), the
   old Italian labels in `UI.md`'s glossary (as code spans) and Francesco's original requests in the specs,
   each quoted with its English translation next to it: «…» (“…”).
2. **Check**: `scripts/check-english.sh` now scans the docs too (`--docs` for the docs only, `--code`
   for the code only): the prose of every Markdown file, the `#` comments of their shell blocks, and the
   links between them (every relative link and `#anchor`, every backticked doc path such as
   `../docs/piano-tauri.md` or `impl/T0-scaffold.md` must resolve). `scripts/smoke-t13c.sh` runs it on the
   tree and proves it bites on planted Italian prose, a planted Italian shell comment and a broken link,
   while a translated quote, code spans and fenced commands pass.

Round T13b: **the code speaks English**. Try it by hand in «Try T13b by hand»; what stays Italian (on
disk, shared with Swift, read back) is in «Names kept for compatibility»; deviations in «Deviations from
the T13b spec».
1. **Comments and doc comments are English** in `src/`, `src-tauri/src`, `src-tauri/tests` (fixtures
   included: `fake-claude`, the Swift generators), `scripts/`, `Cargo.toml`, `build.rs`,
   `vite.config.ts`. The embedded hook and shell-integration scripts that Cortex writes to disk have
   English comments too (same code).
2. **Identifiers are English** where the rename is local: every Rust test function (382 renamed, same
   count), locals and helpers in Rust, TS and the scripts, the `NotaryKind` and `Verdict` variants
   (`Run`, `Step`, `Gate`, `Challenge`, `Question`, `Where`; `Accepted`, `Rejected`) with
   `#[serde(rename = "giro")]`… so the stored values do not change; the smoke mode `riposo` is now
   `idle` (the old name is still accepted).
3. **Script messages are English**: every smoke script, `misure-t8.sh` and `passaggio-dati.sh` (its
   flags, marker and file names unchanged).
4. **Check**: `scripts/check-english.sh` (node, `scripts/check-english.mjs`) fails on any comment,
   Rust function name, vitest title or script message that looks Italian, except the compatibility
   names; `scripts/smoke-t13b.sh` runs it and proves it bites on planted Italian.

Round T13a: **the interface speaks English**. Try it by hand in «Try T13a by hand».
1. **Every visible string is English**: navigation, pages, empty and error states, buttons,
   `aria-label`s and tooltips (catalog for the navigation and the shared labels in `src/ui/labels.ts`,
   glossary in `UI.md`), and what Rust sends to the screen: `CortexError` messages, warnings,
   Attention titles and details, notices, bot tool results, Session and terminal states, notary
   entries of new runs, bot templates. Dates use the English locale.
2. **Nothing persisted changes**: on-disk keys, enum values, file and folder names, markers, IPC
   names and stored codes stay as they are; existing Italian data is read and shown as it is. Where a
   stored code was shown as is (notary kinds, lock kinds, permission grants), the UI now maps it to an
   English label. Where Cortex both writes and reads a text (bot log fields, SOUL.md rules section,
   MCP tool argument names, questions.md), the reader accepts both languages.
3. **Prompts are English** and the bot no longer forces Italian: it answers in the language the user
   writes in. «From now on …» and the old «d'ora in poi …» (“from now on …”) both make a rule proposal.
4. **Checks**: after every vitest test, nothing on screen may look Italian except the fixture data
   (`src/ui/italian.ts`, `src/test/setup.ts`); `labels.test.tsx` adds it to the glossary check;
   `tests/english_errors.rs` scans every string literal of `src-tauri/src` (every `CortexError`
   constructor included) and builds real errors; the `english` smoke walks 18 screens of the real
   window (`scripts/smoke-t13a.sh`: `{"smoke":"ok","italianStrings":0,"screens":18}`).

Round T12: **«Running» says who started what, and bot Sessions become proposals**.
Details in «Who started what (T12)»; try it by hand in «Try T12 by hand».
1. **Who, what, where.** Every item of «Running» (the page, the «Running now» strip, the agentic
   map's list) has three lines: the title without repeating the program («Claude Code», «T10 review ·
   Claude Code»); who started it, by name and clickable to the source («by you», «by bot Reviewer»,
   «from chat "Spec T10"», «by pipeline Release, step 3», «by the 9:00 schedule», «by agent x»); where
   (project · project folder or `cortex/<slug>` · for how long). «Group by who started it» groups by
   You · Bots · Pipelines · Schedules · Other with counts. The bar-1 badge tooltip: «2 running: 2
   terminals started by you». Names are resolved in Rust when the list is read
   (`src-tauri/src/starter_names.rs`): a renamed bot shows its new name, a deleted one «a bot», never
   an id.
2. **Bot Sessions are proposals.** `cortex_start_session` is a `botProposal` Attention («Reviewer wants
   to start a Session in alfa: fix the tests», with the agent, Approve/Reject) in «Ask», «Accept
   edits» and «Approve for me»; only «Full access» starts directly. The bot gets a structured result
   (`status: "pendingApproval"`, `proposalId`, also as MCP `structuredContent`); identical calls
   while pending return the same proposal. Approve starts the Session exactly as before, started by
   the bot; Reject starts nothing and the bot reads «Rejected by the user: no Session was started.» in
   its next turn. The bot settings card says so in one line.

*Rounds T11 to T0 below were written when the UI was Italian; their labels are given in English, as the
app shows them since T13a (see `UI.md`, glossary).*

Round T11: **pick up where you left off**. Details in «Pick up where you left off (T11)»; step zero
stays **to be checked by hand** (the six points plus the T11 note, with the commands, in «Step zero (to
be checked by hand)»).
1. **The place.** Cortex reopens on the project (or bot, or page) where you were, and every project and
   bot remembers its tab (Chat, Terminal, Files, Agents, Session), the bar 2 tab, the chat, the terminal,
   the Session, the open file and the one next to the chat. All in `<data>/tauri-state.json`, written by
   Rust 500 ms after the last change and on close, atomically. Without the file it starts from
   `lastLocation` (still read but no longer updated).
2. **Fallbacks without errors.** What is gone falls back one level: deleted chat → the last active one
   (an archived one reopens); vanished file → Files tab with the tree and the line «… is gone»; closed
   terminal → the list; Session merged or discarded, or missing → Chat tab; project or bot gone → the
   first project. Unreadable file → copy next to it and start again from the defaults.
3. **No process restarts by itself.** The terminals alive at close come back «paused · restart», with
   Reopen. Settings › Terminal › «**Reopen the terminals that were live**» (off by default): on, opening
   the project restarts them, the most recent first, up to T10a's agent limit (Claude with
   `--resume <id>`).
4. **The window** opens already in the position and size of last time (decided in Rust before creating
   it, with Tauri's API, no plugin), maximized or full screen if it was; outside every screen → centered
   on the main one, reduced if needed.
5. **Data folder** in Settings › Data, with «Show in Finder». If it is under `/tmp`, `/private/tmp` or
   `$TMPDIR`: a yellow line there and a closable banner (never in the smokes).

T10b: **the terminal takes the theme, and you find your messages**. Details in «Terminal: theme and
marks (T10b)»; points 5 and 6 of step zero (Claude's theme) are **to be checked by hand**, with the
commands in «Step zero (to be checked by hand)».
1. **Palette from the theme.** The 16 ANSI colors, background, cursor, selection and scrollbar come
   from the project's theme (Cortex, TeamSystem, SacredSpace, light and dark, and the custom ones), with
   `minimumContrastRatio` 4.5. An imported theme can give its own with the `terminal` key.
   Settings › Terminal › **Colors**: «From the theme» or «Classic» (pure xterm), with the preview. The
   terminal has the pane's border and margins.
2. **Claude uses the theme colors** (switch, on): the `--settings` file of the Claude terminal carries
   `"theme": "light-ansi"` or `"dark-ansi"` according to the effective variant, so the TUI uses the
   palette above. The custom theme via plugin (point 6) is ready but off.
3. **Marks on your lines.** zsh, bash and fish shells: OSC 133 integration from the data folder
   (`<data>/shell-integration/`, never a user file), an accent bar at every command, red if it exited
   with an error. Claude: a bar on the `❯ ` lines, a fallback that switches itself off if the TUI does
   not write them. **⌘↑/⌘↓** jump between the marks; in the search (⌘F) «**Only mine**» searches only
   there.

T10a: **the chat that becomes a terminal, a limit on agent processes, the busy folder**. Details in
«Chat and terminal (T10a)»; **step zero** (what the real CLI supports) is **to be checked by hand** by
Francesco: the six points, with the commands, in «Step zero (to be checked by hand)».
1. **One chat, two views.** «Continue in terminal» (chat menu and footer) opens Claude Code's TUI in
   the PTY on the **same session** (`--resume <id>` if the chat has started, otherwise `--session-id
   <id>`), in the same folder, with `--permission-mode` from the mode and `--model` if set; in Edit it
   takes the lock as in T2. While the terminal lives the chat shows «Open in the terminal · Go to
   terminal · Back to chat» with the composer off, and `send_chat` answers `sessionBusy`. «Back to chat»
   (or `/exit`, crash, SIGKILL) closes the PTY, releases owner and lock, closes the **span**
   (`terminalSpans`) and the next turn starts with `-p --resume <id>`. An in-memory registry
   (`claude_session/owner.rs`, guard with `Drop`) guarantees **a single live process per session**.
   The terminal's turns reach the chat (`via: "terminal"`) through Claude Code's **hooks**, injected
   with `--settings` and written by `cortex-hook` to `<data>/terminal-turns/`; Claude's transcript is
   never read. A Claude terminal opened from scratch becomes a chat at its first line.
2. **Pause and limit.** An agent terminal that has been waiting for you for N minutes (30, Settings ›
   Terminal, 5–240 or «never») and is not on screen **pauses** (process closed, record with
   `stopReason: "idle"`, «Reopen» resumes with `--resume`). At most 6 live agent terminals (1–20):
   beyond, the most idle one pauses (`stopReason: "limit"`, notice «Paused … · Reopen»); if they all
   work, `agentLimit` with the list and Stop next to each, and no process is closed. Shells and chat
   turns do not count. For Claude «waiting for you» comes from the hooks (`Stop`, `Notification`
   `idle_prompt` / `permission_prompt`, which also creates an Attention); for the other agents from
   silence.
3. **Busy folder: a new Session first.** Agent terminal: «Open in a new session» (default, creates
   `cortex/<slug>` with `create_workspace_session` and takes the worktree's lock), «Start anyway in the
   project folder» (the old `force`), «Cancel». Chat in Edit: «Use a new session» or «Read-only for this
   turn», never writing without a lock. The confirmation counts the changed files the worktree will not
   have; without git no Session, and it says so. A chat already started that moves to the Session,
   until point 4 of step zero is verified, **restarts with a summary** (new chat and new Claude session
   in the worktree; the old one stays as it was).

T9: **fixes**, no new feature.
1. **GFM tables** wherever Markdown is rendered: chat (finished and streaming message: the table
   becomes a block when it closes with an empty line, before that it stays text) and notes in **Live**
   and **Read** (also the file next to the chat, which is the same editor); in **Source** the `|` stay.
   Alignments `:---` / `:---:` / `---:`, `code`, bold and italic in the cells; never user HTML in the DOM.
2. **Origin and location** of agents and plugins are two separate fields (`origin`: `repo` |
   `marketplace`; `location`: `local` | `remote` | `missing`), in the map, the detail, the Marketplace,
   the «Read with AI» inventory and the whiteboard nodes. A plugin enabled in the project with its files
   in **Claude Code's plugin cache** (`$HOME/.claude/plugins`, only that) is «from marketplace X ·
   local»: it is read, its agents enter the map, the inventory and the pipeline runs. «remote» is said
   only of what runs elsewhere. Details and limits below, «Installed plugins (T9)».
3. **Interface uniformity** (second pass): a single glossary in `src/ui/labels.ts`, where every
   navigation item comes from (bars 1 and 2, tabs, breadcrumbs, `h1`, `aria-label` of those regions). A
   level does not repeat its parent: no more Chat › Chat («No chats yet» or the chat's title, «New chat»
   for the default title), Files › Files, Agents › Agents breadcrumbs (below the tab you go back with
   «‹ Map»), a «New session» tab equal to the title (the tab is «Session»). The same tab order
   everywhere: **Chat · Terminal · Files · Agents** (bar 2 and the bot skip Terminal; the bot pane has
   Settings at the end, and in the bot's bar the item is «Settings», not «Bot settings»). Sentence case
   instead of small caps. Before/after inventory in **[`UI.md`](UI.md)**; tests in
   `src/test/labels.test.tsx`, live check in the T9 smoke.

T9 **Release build** in `src-tauri/target/release-t9/release/bundle/macos/Cortex Tauri.app` (the one
in `target/release/bundle/` was in use by Francesco: not overwritten). It is tried as a new instance,
with a new `CORTEX_DATA_DIR` in `/tmp` (see «Try tables and local plugins by hand (T9)»).
The T9 Release is from the first pass: the second (uniformity) was not rebuilt in Release (it is tried
with the debug binary, same command line).

T8: **parity, release, switch to the real data** (prepared, **not** run).
Row-by-row parity checklist of plan §4 in **[`PARITA.md`](PARITA.md)** (state, the test that proves it
or the check by hand, gaps: only the list of **wikilinks** under the notes is missing; to be signed).
**Round trip with Swift** on a complete data folder in `/tmp`: the real Swift stores (`ProjectStore`,
`ConversationArchive`, `ChatPermissionDefaults`, compiled from `src-tauri/tests/fixtures/swift/genera-t8.swift`)
write, Tauri reads without losses, works on it (pre-v11 migration, a new chat with a turn of the fake
Claude, renames, archive, permissions, a terminal, interrupted Session, settings) and rewrites; Swift
reads everything back and **rewrites it identical byte for byte**. **Data check**
(`cortex-tauri --verifica-dati <folder>`): reads and decodes every file with the app's decoders, without
writing anything. **Switch script** `scripts/passaggio-dati.sh` (dry run by default; with `--esegui` a
complete, dated backup with a SHA-256 fingerprint, a check of the backup, then, with `--abilita`, the
`tauri-scrittura.json` marker that turns writing on; `--disabilita`, `--ripristina`). In Settings › Data
the **«Write to real data»** switch: off and protected as before; it turns on only from the
script, from the app it can only be turned off. Ad hoc signed **Release build**: a 10.3 MB `.app`, first
draw ~285 ms (but up to 1.17 s at the first start after a build), idle RAM 112 MB (footprint;
measurements below). Nothing installed: the steps to approve are in «Switching to the real data».

T7: **agentic cooperation pipelines** (not CI). A pipeline is a graph in
`.cortex/pipelines/<id>/pipeline.json`: steps by agents (definitions of the folder) or by bots,
**handoff** and **challenge** arrows, HITL **gates** (you decide), HOTL (you watch and can stop; at the
timeout it passes) and COMMAND (a command in the repo: passes if it exits 0), with IN control (blocks
whoever comes after) or ON (watches from above). Next to it, `spec.md` (living spec, enters every
prompt) and `questions.md` (blocking questions, each with a default). The engine is in Rust, event
driven: an agent step is a Claude Code turn (read-only, or Edit/Write in the run's **worktree** for
`edit` steps; never Bash) with the agent's definition as system prompt; a bot step is a bot run (T5);
independent handoffs run in parallel; a challenge (`SFIDA: …`) makes the challenged step run again,
once. Turn and time budgets. Cortex acts as a **notary**: every run has a `notary.jsonl` in a SHA-256
chain (verifiable, an altered/removed/moved entry shows) and «Where we are, now». Waiting gates are
**Attention** items (Approve/Reject from there too) and the run sits in **«Running now»** with Stop.
UI: from the T6 map, the **whiteboard** (layout computed from the graph, green arrows on the handoffs
done, dashed challenges), the notary on the side, the chosen node, the timeline, spec and questions.md
(Keep the default / Answer), the latest runs, **Start** (confirmation if there are commands) and Stop.
**«Read with AI»** starts from the T6 map: inventory, a read-only turn that proposes a pipeline (JSON),
existing ids kept, **Rust validation** before Accept (also after every Edit), weaknesses found (by the
AI and by Cortex). The «Fonderia» is only an example in the tests and the test data.

T6: **agentic system map**. The **Agents** tab of a project's pane (and of a bot folder) shows what
is really in the folder: instructions (`CLAUDE.md` nested ones too, `AGENTS.md`, `QWEN.md`, `GEMINI.md`,
`.cursor/rules`), agents (`.claude/agents`, `.qwen/agents`; Codex and Gemini «to be verified»),
commands, skills, hooks, MCP servers (`.mcp.json` and the Cursor, Qwen, Gemini, Codex equivalents),
plugins and marketplaces of the repo, pipelines, with counts, paths, platform badges and warnings; at
the top **Running now** for the project only; empty state «No agentic system found». Agent detail:
Configuration (frontmatter + editable raw file, saving with confirmation and a conflict banner: nothing
overwritten), Provenance, **Used by** (chats, bots, Sessions, pipelines and other agents that mention
it, from the real data), Memories with search, **Recent runs** (T3's «running» registry with the
finished runs, Sessions, bot logs). **Marketplace**: installed/available, Install and Remove with
confirmation (only the project's `.claude/settings.json`), Update off. **MCP connection test** only on
request and with confirmation. Bar 2 › Agents: entry to the map with counts and the first agents. The
scan reads **only inside the folder** (never `~/.claude/`, links included), runs off the UI thread and
is redone at every `agentic-changed` from T4's watcher.

T5: **bot as a folder**. Every bot is `<data>/bots/<slug>/` (`bot.json`, `SOUL.md`,
`MEMORY.md`, `istruzioni/`, `registro/`, `chats/`) and opens like a project: bar 2 with Files, Agents
(runs, queue, log, tasks) and Chat, plus **Enabled projects** (the same checkboxes as the Bots section
in the project's bar) and **Bot settings** (a form on `bot.json` and the raw file, SOUL with
**History** and Restore, MEMORY with the pending entries or the ones written by itself,
Pause/Duplicate/Archive/Delete to the Trash). Bar 1: round icons only for the bots that are pinned, at
work or looking for you, «All bots (N)» (search, filters by group, project and state, pin, «idle for 3
weeks: archive?»), «+ New bot» (a step sheet: template or «Describe it in words», name and look,
platform with the capability table, permissions and memory, projects none checked, triggers, SOUL). A
bot turn starts Claude Code **read-only** in the bot's folder, with a `cortex_*` MCP server **for that
turn only** (stdio, through an app relay to a socket of the turn): it reads state and contents of the
enabled projects, starts Sessions, opens terminals, writes in chats, proposes, hands tasks to other
bots, remembers. The **mode × action matrix** (bot spec §6.2) decides: done, a proposal to approve
(Attention) or refused. Memory «proposes and I approve» (default) or «writes by itself» with Undo;
«from now on …» in chat → a rule proposal for SOUL.md with a diff, Apply/Discard. Cron schedules with a
single timer, daily budget, per-project queue («Concurrent bots: N of [– M +] · queued: K»), tasks
between bots with at most 3 chained handoffs.

T4: the **Files** tab of a project: tree (off the UI thread, empty folders included, a «Notes» folder
with every `.md`), filter by name/title/tag, keyboard, breadcrumbs, recents, fuzzy **⌘P** (in Rust).
Notes in **CodeMirror 6** with **Live** (markers hidden outside the cursor's line, styled headings,
decorations on the viewport only), **Source** and **Read**; autosave (~1 s) with a conflict check on
the fingerprint, banner «the file changed on disk» (Reload / Keep mine / Save as a copy), a vanished
file that stays in the editor, rename that follows the note (also an `mv` done outside),
encoding/BOM/line endings kept; code read-only with light highlighting; binaries and files too large
without preview; **new note from a template** per theme. **@file** in the composer (same search as
⌘P, the file enters as a path in backticks) and a **file side by side** with the chat (split pane,
resizable, closable; the paths in backticks in the messages open it). **Bash and MCP permission rules
stricter** than Swift (below, «Permissions»).

T3: **Attention** (`attentions.json`, one per source, resolvable) created from the real sources:
terminal (bell, 8 s of silence), chat not on screen (error, permission denied), Session (ready,
failed). A **«Running now»** registry (chat turns, agents in terminals, Sessions; kinds ready for bots
and pipelines) with who started it, for how long and Stop. Attention page (running at the top, by
project or by bot, summary rows that open, actions in place, «Not disturbing» at the bottom), badge in
bar 1 (only what disturbs) and «Running» with the number. Settings in sections (Appearance, Chat,
Terminal, Agents, Data) and **custom themes** imported and applied, validated like
`DesignTokens.validate`.

T2: **terminal** as a tab next to the chat (Chat · Terminal), with a login shell or agents (Claude,
Codex, Qwen, Gemini, Grok, custom), several terminals per project, xterm 6 with WebGL and automatic
fallback to the DOM, ⇧Enter = ESC+CR, Reopen (Claude with `--resume`), search, copy/paste. Then the
**Sessions**: worktree on `cortex/<slug>`, agent at work in the worktree, live log, diff in blocks per
file, Approve (`merge --no-ff`) and Discard with confirmation. Bar 2 › Agents with Running, Sessions
and Terminals. Files `terminals/`, `terminal-settings.json`, `agents.json`, `sessions.json` and `logs/`
in the Swift format, verified both ways with a Swift generator.
T1: projects and project chats with Claude Code. T0: scaffold, protected data folder, instance lock,
two-bar shell, themes.

## Commands

```sh
npm ci
(cd src-tauri && cargo fetch)                # every target's crates (e.g. rusqlite's wasm-only ones), so `cargo metadata --frozen` works offline
npm run build                                # tsc + vite → dist/
npm test                                     # vitest
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cd ..
npm run tauri build -- --debug --no-bundle   # → src-tauri/target/debug/cortex-tauri
scripts/smoke-t0.sh                          # isolated and protected smoke (only /tmp)
scripts/smoke-t1.sh                          # the live chat with the fake Claude (only /tmp)
scripts/smoke-t2.sh                          # /bin/sh terminal and Session with a fake agent (only /tmp)
CORTEX_DATA_DIR=/tmp/cortex-tauri-t3 scripts/smoke-t3.sh   # bell → Attention on disk → resolved
scripts/smoke-t4.sh                          # Files tab: 2,000 notes, first frame, keys, watcher (only /tmp)
scripts/smoke-t5.sh                          # bot from a template, enabled, a run with the fake Claude calling cortex_* (only /tmp)
scripts/smoke-t6.sh                          # agentic map: counts, Used by, conflict, empty, 5,000 files (only /tmp)
scripts/smoke-t7.sh                          # pipeline: Fonderia up to the first gate, «Read with AI» (only /tmp)
scripts/smoke-t8.sh                          # switch on a fake HOME + round trip with Swift (only /tmp)
scripts/smoke-t9.sh                          # tables in the note, plugin agent from the fake cache, «Read with AI» (only /tmp)
scripts/smoke-t10a.sh                        # chat → terminal → chat with the fake Claude, hooks and turns (only /tmp)
scripts/smoke-t10b.sh                        # zsh with a fake HOME: palette, two OSC 133 marks (one an error), HOME intact (only /tmp)
scripts/smoke-t11.sh                         # two starts: place, file, window restored; shell «paused · restart», no process restarted (only /tmp)
scripts/smoke-t12.sh                         # bot Session proposal: Attention, Approve, one worktree (only /tmp)
scripts/smoke-t13a.sh                        # 18 screens of the real window, no Italian on screen (only /tmp)
scripts/check-english.sh                     # no Italian in comments, Rust test names, vitest titles, script messages, docs; doc links resolve
scripts/check-english.sh --docs              # the same, docs only (--code: code only; --count: findings per file)
scripts/smoke-t13b.sh                        # check-english on the tree + proof it catches planted Italian (only /tmp)
scripts/smoke-t13c.sh                        # check-english on the docs + proof it catches planted Italian prose and broken links (only /tmp)
scripts/smoke-t20a.sh                        # seed/import: create, again (exists), conflict, dry run, refusals (only /tmp)
CORTEX_DATA_DIR=/tmp/x src-tauri/target/debug/cortex-tauri --seed seed.json [--dry-run]   # areas and bots from a manifest («Seed/import (T20a)»)
npm run tauri build                          # Release: src-tauri/target/release/bundle/macos/Cortex Tauri.app (ad hoc signature)
CARGO_TARGET_DIR=$PWD/src-tauri/target/release-t9 npm run tauri build   # Release in another folder (if the one above is open)
scripts/misure-t8.sh                         # size, startup and idle RAM of the Release binary (only /tmp)
```

`npm test` runs the benches (T1 streaming, T4 CodeMirror) apart, after the other tests and one at a
time: they measure times to the millisecond and, in parallel with the xterm tests, the peaks went over
the thresholds.

To try it by hand, **always** with isolated data:

```sh
CORTEX_DATA_DIR=/tmp/cortex-prova src-tauri/target/debug/cortex-tauri
```

### Try the chat by hand

With the **fake Claude** (no network, no account): data folder and project in `/tmp`.

```sh
mkdir -p /tmp/cortex-prova/progetti/alfa && echo '# alfa' > /tmp/cortex-prova/progetti/alfa/README.md
CORTEX_DATA_DIR=/tmp/cortex-prova \
CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude \
FAKE_CLAUDE_SCENARIO=tools \
  src-tauri/target/debug/cortex-tauri
```

Then **+** in bar 1 → choose `/tmp/cortex-prova/progetti/alfa` → **+ New chat** → write. The scenario
changes for one message by writing `[scenario:name]` in the text: `ok`, `tools`, `denial` (refusal of
`Bash(echo ciao)`: try Allow), `session_missing` (at the second turn: try «Restart with a summary»),
`silence` (waits 120 s for the «stuck?»), `crash`, `malformed`, `login_expired`, `network`, `slow`
(20 KB streaming), `ignore_term` (Stop must get to SIGKILL).

With the **real Claude**, just remove `CORTEX_CLAUDE_BIN` and `FAKE_CLAUDE_SCENARIO`: the app looks for
`claude` in the login shell's PATH. Cortex's data stay in `/tmp/cortex-prova`; Claude Code works in the
chosen project's folder (in Read it does not write) and uses its account and its `~/.claude` as from a
terminal.

### Try the terminal and Sessions by hand (criterion 6)

Criterion 6 (WebGL or DOM, no visible ghosting with an agent's output) must be checked by hand: I did
not do it. Everything in `/tmp`, with a fake HOME and a fake agent, never the real `claude`:

```sh
P=/tmp/cortex-prova-t2; rm -rf $P; mkdir -p $P/home $P/bin $P/progetti/alfa
cd $P/progetti/alfa && git init -q -b main && git config user.name Prova \
  && git config user.email prova@example.invalid && git config commit.gpgsign false \
  && echo '# alfa' > README.md && git add -A && git commit -qm iniziale && cd -
cat > $P/bin/agente-finto <<'SH'
#!/bin/sh
# Fake agent: lots of colored output (for the ghosting), then a file and a commit in the worktree.
[ "$1" = "--version" ] && { echo "agente-finto 1.0"; exit 0; }
i=1; while [ $i -le 400 ]; do printf '\033[3%dmriga %d di output dell agente finto\033[0m\n' $((i % 7 + 1)) $i; i=$((i+1)); sleep 0.01; done
printf 'ciao\n' > pagina.md && git add -A && git commit -qm "Pagina" && echo fatto
SH
chmod +x $P/bin/agente-finto
cat > $P/agents.json <<JSON
{ "providers" : [ { "arguments" : [ "{prompt}" ], "environment" : {}, "executable" : "$P/bin/agente-finto", "kind" : "custom", "name" : "Agente finto" } ], "version" : 1 }
JSON
echo '{ "shellPath" : "/bin/sh" }' > $P/terminal-settings.json
env HOME=$P/home SHELL=/bin/sh GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
  CORTEX_DATA_DIR=$P CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude \
  src-tauri/target/debug/cortex-tauri
```

Then: **+** in bar 1 → `/tmp/cortex-prova-t2/progetti/alfa` → **Terminal** tab → *New terminal ›
Shell* (or `Agente finto`, the fake agent's name in `agents.json`). In the terminal's bar the **WebGL**
or **DOM** label says the renderer (on hover, the reason for the fallback). Checks:
`for i in $(seq 2000); do echo "riga $i"; done`, resize the window, ⇧Enter, ⌘F, close with the program
alive (confirmation), Settings › Terminal › WebGL off (applies to new terminals). Sessions: bar 2 ›
Agents › **New session** → any task → the fake agent writes 400 colored lines in the log and commits
`pagina.md` → diff → **Approve and merge** (or **Discard**). With `CORTEX_AGENTS_PATH=/usr/bin:/bin` the
real agents are not found: only the fake agent appears, and «Claude» in the terminal is the fake.

### Try Attention, «Running» and Settings by hand (T3)

With the same folder as `smoke-t3.sh` (after running it the fake `gemini` that rings the bell is already
there):

```sh
HOME=/tmp/cortex-tauri-t3-home CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_DATA_DIR=/tmp/cortex-tauri-t3 src-tauri/target/debug/cortex-tauri
```

Project alfa › Terminal › `+` › Gemini: the fake rings and goes silent. Go back to the chat (the terminal
is no longer on screen) and wait 8 s, or switch to another app: the Attention «Gemini» is waiting for
you appears, a badge in bar 1; «Running» shows the terminal with Stop. Open → you are back at the
terminal and the Attention resolves. A theme: Settings › Appearance › Import theme… with a JSON in
`/tmp` (e.g. a copy of the sample in `ipc-samples/boot-info.json`, the `tokens` key of `Notte blu`); a
JSON without `id` gives the «missing id key» error.

### Try files and notes by hand (T4)

With the same folder as `smoke-t4.sh` (after running it: project `note` with 2,000 notes, one of
200 KB and one of 2 MB):

```sh
HOME=/tmp/cortex-tauri-t4-home CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude \
  CORTEX_DATA_DIR=/tmp/cortex-tauri-t4 src-tauri/target/debug/cortex-tauri
```

Project `note` → **Files** tab (at the top) or bar 2 › Files. Checks: filter («0042», a title, the tag
`c3`), ↑↓ → ← Enter in the tree, ⌘P and ⌘Enter (next to the chat), `big/2m.md` (opening and typing),
Live/Source/Read, **New note** (the theme's template first; change the project's theme in bar 2 to see
the others at the top). Conflict: type in a note and, within a second, from a terminal
`echo altro >> /tmp/cortex-tauri-t4/progetti/note/watch.md` → banner. Watcher: with the note open and
saved, change it from outside → it updates; `mv` of the open note → it follows. In the chat: `@wat` →
Enter → `` `watch.md` `` in the message; a path in backticks in an answer (e.g. the fake's `ok`
scenario) opens next to it; the separator can be dragged or moved with ← →.

### Try the bots by hand (T5)

With the same folder as `smoke-t5.sh` (after running it there is already the bot «Tester», enabled on
the project `prova`, with a run in the log, a proposal and a pending memory). Always the fake Claude, a
fake Trash in `/tmp`:

```sh
HOME=/tmp/cortex-tauri-t5-home CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=bot_mcp \
  FAKE_CLAUDE_MCP=/tmp/cortex-tauri-t5-mcp-in.jsonl CORTEX_TRASH_DIR=/tmp/cortex-tauri-t5-cestino \
  CORTEX_DATA_DIR=/tmp/cortex-tauri-t5 src-tauri/target/debug/cortex-tauri
```

Checks: Attention (the proposal `Aggiorna il README` (“Update the README”): Approve records it; the
pending memory: Approve writes it to MEMORY.md); bar 1 › Tester → bar 2 › Agents › **Run now** (every
run of the fake repeats the requests of `FAKE_CLAUDE_MCP`: proposal, refusal on `altro`, memory) → Log;
the bot's Chat: write «d'ora in poi rispondi corto» (“from now on, answer briefly”) → the rule proposal
appears above the chat, **Apply** → Bot settings › SOUL · History has the previous version,
**Restore**; Bot settings › Memory («writes by itself» switch, Undo); the bar of project `prova` › Bots
section: the Tester's checkbox and «Concurrent bots: 0 of [– 2 +]»; **+ New bot** (Codex and the others
are «to be verified» and cannot be chosen); «All bots» › Delete ends up in
`/tmp/cortex-tauri-t5-cestino`. Without `FAKE_CLAUDE_SCENARIO=bot_mcp` the fake answers without using
the tools (scenario `ok`).

### Try the agentic map by hand (T6)

With the folders of `smoke-t6.sh` (after running it there are the projects `ricco`, `minimale`, `vuoto`
and `grande` in `/tmp`, the chat «Giro col revisore» and the bot Tester enabled on `ricco`). A fake HOME
with a `~/.claude/agents/utente.md` that must **not** appear:

```sh
HOME=/tmp/cortex-tauri-t6-home CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude CORTEX_TRASH_DIR=/tmp/cortex-tauri-t6-cestino \
  CORTEX_DATA_DIR=/tmp/cortex-tauri-t6 src-tauri/target/debug/cortex-tauri
```

Checks: `ricco` › **Agents** pane (cards, Qwen badge, `.claude/agents/utente.md` that points into HOME
discarded); click on `revisore` → Used by (chat and bot), Memories (search `pagamenti`); edit the raw
file, change `/tmp/cortex-tauri-t6-ricco/.claude/agents/revisore.md` from another terminal, **Save** →
banner «the file changed on disk: nothing was overwritten» (Reload from disk / Keep mine); server
`docs` → «Test the connection» asks for confirmation (the fixture's server only does
`touch /tmp/cortex-tauri-t6-mcp-partito` and closes: the test ends in an error, and the file shows that
it started *only* on request); `vuoto` › Agents → empty state; bar 1 › Tester › Agents → map of the
bot's folder (SOUL.md and MEMORY.md among the instructions). The Marketplace needs a
`.claude-plugin/marketplace.json` in the project (see `ricco()` in `src-tauri/tests/agentic.rs`).

### Try the pipelines by hand (T7)

After `scripts/smoke-t7.sh` there is the «Fonderia» in a git repo in `/tmp/cortex-tauri-t7-fonderia`,
with a stopped run and the pipeline `Revisione di sicurezza` (“Security review”) accepted. The fake
Claude with the `pipeline` scenario (answers `Consegna di <nodo>: fatto.` (“Handoff of <node>: done.”);
`FAKE_CLAUDE_STEPS=<folder>` with `<node>.txt`, `.exit`, `.sleep` to change answer, outcome, duration,
e.g. a `SFIDA: …` line in the output of `sec`):

```sh
HOME=/tmp/cortex-tauri-t7-home CORTEX_AGENTS_PATH=/usr/bin:/bin GIT_CONFIG_GLOBAL=/dev/null \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude CORTEX_TRASH_DIR=/tmp/cortex-tauri-t7-cestino \
  FAKE_CLAUDE_SCENARIO=pipeline FAKE_CLAUDE_PROPOSAL=/tmp/cortex-tauri-t7-proposta.txt \
  CORTEX_DATA_DIR=/tmp/cortex-tauri-t7 src-tauri/target/debug/cortex-tauri
```

Checks: `fonderia` › **Agents** › Pipeline card › «Fonderia…» → whiteboard; **Start** asks for
confirmation (there is `sh scripts/deploy-prova.sh`); the plan finishes, «Validatore del piano» waits
(urgent Attention, an item in «Running»); **Approve** → AIEngineer writes in the worktree, then
AIInformationArchitect and AICyberSec in parallel; `Validatore UX` stays blocked by q2 in questions.md
until you press **Keep the default** or **Answer**; g-sec waits for you; the deploy exits 3 until you
create `/tmp/.cortex-worktrees/fonderia/<worktree>/deploy-ok`, and the run stops there with the output
in `runs/<run>/g-deploy.log`. **Stop** at any time; at the end of the run the worktree's Session appears
among the Sessions (ready for review or interrupted). Notary: **Verify**; change one character in
`.cortex/pipelines/fonderia-cloudflare/runs/<run>/notary.jsonl` and verify again → «Entry N was
altered». **Read with AI** (from the map or the page) → inventory, proposal from
`FAKE_CLAUDE_PROPOSAL`, Edit (remove a step: it validates again), Discard, Accept.

### Try tables and local plugins by hand (T9)

After `scripts/smoke-t9.sh` there are the project `bottega` in `/tmp/cortex-tauri-t9-bottega` (note
`note/costi.md` with a table, plugin `revisori@bottega` enabled) and a fake HOME with the plugin cache
(`/tmp/cortex-tauri-t9-home/.claude/plugins`, plus a trap `.claude/projects` that must not appear
anywhere). With the debug binary or with the T9 Release:

```sh
HOME=/tmp/cortex-tauri-t9-home CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude CORTEX_TRASH_DIR=/tmp/cortex-tauri-t9-cestino \
  FAKE_CLAUDE_SCENARIO=pipeline FAKE_CLAUDE_PROPOSAL=/tmp/cortex-tauri-t9-proposta.txt \
  CORTEX_DATA_DIR=/tmp/cortex-tauri-t9-prova src-tauri/target/debug/cortex-tauri
# Release: ".../target/release-t9/release/bundle/macos/Cortex Tauri.app/Contents/MacOS/cortex-tauri"
```

(A new `CORTEX_DATA_DIR`: add the project `/tmp/cortex-tauri-t9-bottega` from the app, or copy
`/tmp/cortex-tauri-t9/projects.json`.) Checks: **Files** › `note/costi.md` → table in Live (cursor
inside: it goes back to text), Read (always a table), Source (the `|`); a chat whose message has a
table (with the real Claude, outside this check) shows it as a table. **Agents** → `revisore-sicurezza`
with «from marketplace bottega · local»; the detail says Origin: marketplace bottega · Location: this
Mac; **Marketplace** → `bottega`, plugin `revisori` with the content read from the cache. **Read with
AI** → inventory with the plugin's agent, a valid proposal, node `rivedi` with its origin; Accept and
Start: the step starts with the fake Claude. **Labels** (T9 §3): bar 2 with Chat · Files · Agents, pane
with Chat · Terminal · Files · Agents; in Chat without chats the title is «No chats yet» (never
«Chat»); in Files no «Files» title and the breadcrumbs start from `bottega`; in Agents the pages under
the Map have only «‹ Map»; Agents › New session opens the «Session» tab with the title «New session».
For a real project with plugins installed by Claude Code a normal start (real HOME) is enough: the app
reads only `~/.claude/plugins` (`CORTEX_CLAUDE_PLUGINS_DIR` to point to another one).

## Switching to the real data (T8: to be approved, not run)

*Written in T8. Since then Francesco ran the switch: write access on the real data was enabled on 6 Dec
2026 (backup `Cortex-20261206-160436`).*

None of this was done on the real data: the folder `~/Library/Application Support/Cortex` was neither
read nor touched, the Swift app was not touched, nothing is installed. These are the steps to approve
and run **by hand**, in order, from the repo's `tauri/` folder (branch `tauri`).

0. **First**, the checks by hand of `PARITA.md` (with data in `/tmp`) and the signature of the
   checklist.
1. Release build: `npm ci && npm run tauri build`. The bundle is
   `src-tauri/target/release/bundle/macos/Cortex Tauri.app` (ad hoc signature, no notarization).
2. **Quit the Cortex app (Swift)** (⌘Q) and every open Cortex Tauri.
3. Dry run, without writing anything: `scripts/passaggio-dati.sh`
   It checks that Swift and Tauri are closed (only `ps`), reads and decodes **every** file of the real
   folder with Tauri's decoders (read-only) and says what it would do. Look at the errors: the app
   would set a `corrupt` file aside with a backup next to it, would leave a `newer` one alone; `legacy`
   (pre-v11 chat) migrates by itself at the first opening, with a backup.
4. Backup and check, without turning writing on yet: `scripts/passaggio-dati.sh --esegui`
   It copies the folder with `ditto` to `~/Library/Application Support/Cortex-backup-tauri/Cortex-<date>`,
   checks that backup and data have the same SHA-256 fingerprint (before and after the copy: if someone
   changed them meanwhile it stops), saves the fingerprint in `Cortex-<date>.sha256` and the check's
   report in `Cortex-<date>.verifica.json`. For a second copy elsewhere, `--backup-in <folder>`.
5. Turn writing on for Cortex Tauri: `scripts/passaggio-dati.sh --esegui --abilita`
   It redoes the backup (a new, dated one) and the check; if the check finds errors it turns **nothing**
   on (exit 3; `--accetta-avvisi` to turn it on anyway after reading the report). Then it writes
   `tauri-scrittura.json` in the data folder (Swift ignores it). From there Cortex Tauri, at the next
   start, writes to the real data: always **never with the Swift app open** (checked again before every
   write), never with another instance.
6. (Optional, separate) side-by-side installation: copy the bundle to `~/Applications/Cortex
   Tauri.app` (`ditto "src-tauri/target/release/bundle/macos/Cortex Tauri.app" ~/Applications/"Cortex
   Tauri.app"`). The Swift app stays where it is. At the first start macOS may ask for an ok in Privacy
   & Security (ad hoc signature).
7. The two apps must **not** be kept open together: use one or the other (Tauri goes read-only by
   itself if it sees Swift open).

Going back:

- turn writing off: Settings › Data › **Turn off writing** (read-only at once), or
  `scripts/passaggio-dati.sh --esegui --disabilita` with the app closed;
- put the data back as they were at the backup: `scripts/passaggio-dati.sh --esegui --ripristina
  ~/Library/Application\ Support/Cortex-backup-tauri/Cortex-<date>` (first without `--esegui` for the
  dry run). It checks the backup's fingerprint, moves today's data to `Cortex.prima-del-ripristino-<date>`
  (never deleted), copies the backup and checks the fingerprint again. The backup has no marker: Tauri
  goes back to read-only.

The script, in short: dry run by default (writes only with `--esegui`); exit 0 done, 1 conditions not
met (Swift or Tauri open, folder missing), 2 wrong usage, 3 check with errors (writing not turned on),
4 backup that does not match. The binary for the check is the Release bundle's (or `--bin`). The marker
holds only if the backup it names still exists, outside the data folder. For tests,
`PASSAGGIO_SOLO_TMP=1` refuses every folder outside `/tmp` and `PASSAGGIO_PS_FILE` replaces `ps` (so
`smoke-t8.sh` simulates the Swift app open without touching it).

Try it by hand, always in `/tmp` (after `scripts/smoke-t8.sh` there is a fake HOME with Swift's data):

```sh
export PASSAGGIO_SOLO_TMP=1 PASSAGGIO_PS_FILE=/dev/null   # /dev/null = no app open
H=/tmp/cortex-tauri-t8-home
scripts/passaggio-dati.sh --dati "$H/Library/Application Support/Cortex" --backup-in /tmp/cortex-tauri-t8-backup
scripts/passaggio-dati.sh --dati "$H/Library/Application Support/Cortex" --backup-in /tmp/cortex-tauri-t8-backup --esegui --abilita --accetta-avvisi
HOME=$H CORTEX_AGENTS_PATH=/usr/bin:/bin src-tauri/target/debug/cortex-tauri   # without CORTEX_DATA_DIR: the fake HOME's «real» folder, writable
```

Settings › Data shows «Write to real data» on, with the backup; **Turn off writing** → read-only
banner.

## Data

- Folder: `CORTEX_DATA_DIR` (with `~` expanded, path normalized; created if missing), otherwise
  `$HOME/Library/Application Support/Cortex` (read from `$HOME`, never `appDataDir()`). A
  `CORTEX_DATA_DIR` pointing to the real folder or inside it (also via a symlink, and also the system
  home's one when `$HOME` is fake) does **not** count as isolated: it stays protected.
- **The real folder is protected**: without `CORTEX_DATA_DIR` the app is read-only (banner), it
  creates or changes no file. It writes only with `CORTEX_DATA_DIR`, with `CORTEX_WRITE_REAL_DATA=1` or
  (T8) with the switch's `tauri-scrittura.json` marker (`{ backup, enabled, enabledAt, verifiedFiles,
  version: 1 }`, valid only with `enabled` and a backup that exists outside the folder), and never if
  the Swift app is open (`ps`, observation only) or if another live instance holds `.instance.lock`.
  With `CORTEX_WRITE_REAL_DATA=1` the real folder is **not** created if missing (the Swift app creates
  it): in that case read-only with reason `notWritable`.
- `.instance.lock`: `{ "app": "tauri", "pid", "startedAt" }`, only if writable. The Tauri instance
  holds an exclusive `flock` on the file for its whole life: another live Tauri instance → read-only
  (`otherInstance`), even if they start together; a Tauri lock without a flock belongs to a dead
  instance and is replaced (even if its pid was reused). For a lock from someone who does not use
  `flock` (`app` other than `tauri`, that is Swift when it writes one) the pid counts (`kill(pid, 0)`):
  alive → read-only, dead → replaced. Removed on exit (`RunEvent::Exit`, so also when closing the
  window), only if it is still ours.
- `projects.json`: Swift format (`{ projects: [{ dateAdded, id, name, rootPath, themeID? }], version }`).
  UUIDs and ISO 8601 dates (without fractional seconds) validated as `JSONDecoder` would. Unreadable
  file → a warning (that stays for the session); moved to `projects.corrupt-<unix>.json` (`-1`, `-2`… if
  the name exists) **only if** writable, otherwise left where it is.
- `scan-cache.json` (T21a, Tauri only, rebuildable): the notes' titles and tags per area, so a launch
  rereads only the notes whose date or size changed (see «Cold open of a large area (T21a)»).
- `tauri-settings.json` (Tauri only): `{ version: 1, themeId, variant, sidebar2Collapsed, lastLocation }`,
  with `lastLocation = { kind: "project", id }` or `null`. T21c: optional `sidebar2Width` (240–480 px;
  absent = 300, written only after the user drags the edge, removed by a double-click on it). When read-only, changes stay in memory and
  the banner says so once.
- Writes: JSON like Swift's `JSONEncoder`, temporary file + `rename` (`src-tauri/src/json_io.rs`).
  **Verified in T1 against a real `JSONEncoder`** (Swift 6.4, the app's Swift models compiled in
  `/tmp` with a generator, copy in `src-tauri/tests/fixtures/swift/genera.swift`): keys sorted by byte,
  `" : "`, 2-space indent, **no final newline**, empty arrays and objects as `[\n\n  ]` / `{\n\n  }`,
  control characters as Swift does. `projects.json` writes `/` as `\/` (`ProjectStore` does not use
  `.withoutEscapingSlashes`); chats, index and `chat-permissions.json` do not. The Swift outputs are
  fixtures (`tests/fixtures/swift/`) and `tests/chat_format.rs` compares byte for byte.
- **Every write goes through `gate.rs`** (`WriteGate::check`): read-only means no writes; on the real
  folder (only with `CORTEX_WRITE_REAL_DATA=1`) the Swift app is checked again **before every write**
  and, if it is open, the write does not happen, the folder goes read-only for the rest of the session
  and the `readonly-changed` event turns on the banner. On the isolated folder the Swift app works
  elsewhere and does not count (as in T0).
- Chats (Swift format, `ConversationArchive`): `conversations/<projectID>/<chatID>.json`
  (`{ conversation, version }`, dates to the second), `conversations/<projectID>/index.json` (dates to
  the millisecond, like `indexEncoder`), one-time migration from the single file
  `conversations/<projectID>.json` with a `<projectID>.pre-v11-<stamp>.bak.json` backup; a corrupt file
  or one of a newer version → set aside (only if writable) and the other chats stay; missing or broken
  index → rebuilt. Streaming text saved at most every 2 s; on opening, a `streaming` message becomes
  `interrupted` with the notice «Cortex closed…».
- `chat-permissions.json`: default rules per project (they apply to **new** chats).
- `sessions.json` (T2, Swift `WorktreeSession` format, `/` written `\/` like `SessionStore`): written
  by the Sessions; v1 without turns is read (a turn synthesized from the prompt); a `running` Session
  with an agent becomes `interrupted` at restart. Unreadable file → `sessions.corrupt-<unix>.json`; of
  a newer version → not loaded, **never overwritten** (Sessions stay read-only and none can be
  started). The agent's log in `logs/<sessionID>.log`.
- `terminals/<projectID>.json` (`TerminalStore` format, without scrollback, sorted by
  `createdAt, id`), `terminal-settings.json`, `agents.json` (with the migration from the old format and
  the backup of broken files, as Swift does): written without `\/` (`.withoutEscapingSlashes`).
- **Verification both ways** (criterion 3): `src-tauri/tests/fixtures/swift/genera-t2.swift` (the
  app's Swift models compiled in `/tmp`, instructions at the top of the file) wrote the fixtures of
  `tests/fixtures/swift/t2/`; `tests/t2_format.rs` decodes them and rewrites them byte for byte. The
  test `files_for_the_reverse_check_with_swift` writes Tauri's files to `$CORTEX_T2_SWIFT_CHECK` (in
  `/tmp`), and the Swift generator reads them all back with its decoders.
- `attentions.json` (T3): `{ items: [Attention], version: 1 }`, JSON as Swift writes it, written by
  `attentions.rs`. One Attention per source (`source = { type, id }`): if it comes back it is updated,
  if it was resolved it reopens. Resolved ones stay 7 days, `info` ones 24 hours. A file of a newer
  version → not loaded and **never overwritten** (warning); broken file → `attentions.corrupt-<unix>.json`
  only if writable. When read-only they stay in memory. «Running now» has no file: it is in memory
  (`running.rs`), emptied at every start.
- Chat settings: in `agents.json` under the `chat` key, like Swift's `ChatSettings` (`defaultMode`,
  `inactivityTimeout` 30…3600): Tauri changes only those two keys, leaves the rest. Automatic archiving
  (days, 0 = never, default 4) does not exist in Swift: it is `chatAutoArchiveDays` in
  `tauri-settings.json`.
- Imported themes: `Themes/<id>.json`, a byte-for-byte copy of the chosen file, only after validation.
- **Project files (T4).** Cortex writes only the notes (`.md`) opened and changed, new notes and
  renames, always through `WriteGate` (read-only: no project file is touched). Like Swift's
  `NoteFileService`: atomic write (`.cortex-tmp-<uuid>` in the same folder, the original's
  permissions, `rename`), the original's encoding (UTF-8, Windows-1252, Latin-1), BOM and line endings
  (LF, CRLF, CR, mixed); a text that cannot be represented in the original encoding switches to UTF-8.
  Before writing, the SHA-256 fingerprint on disk is compared with the one of the last read: different
  → conflict, no write; equal to the text → no write (and mtime untouched). A vanished file is not
  recreated by itself. No path outside the project folder (`..`, absolute, symlinks that leave). Scan
  limits as in Swift: 5,000 notes, metadata from the first 16 KB, no metadata beyond 2 MB; beyond 2 MB
  of text the preview is «too large» (`tooLarge`).
- **Bots (T5)**, Tauri only (Swift has no bots): `bots/<slug>/` with `bot.json` (JSON as Swift writes
  it: `version`, `id` UUID, `name`, `role`, `symbol`, `color`, `group`, `agent { provider, model }`,
  `permissionMode` `ask|acceptEdits|approveForMe|fullAccess`, `enabledProjects`, `triggers { chat,
  schedules: [{ id, cron, prompt, enabled }] }`, `allowedHandoffTo`, `createdAt`, `pinned`, `paused`,
  `archived`, `memoryMode` `propose|auto`, `disturb` `all|urgent|digest`, `dailyBudget { runs }`,
  `themeId?`), `SOUL.md` (with the `## Regole dalla chat` section, «Rules from the chat» in new files
  since T13a), `MEMORY.md`, `istruzioni/*.md` (they enter the prompt), `registro/<AAAA-MM-GG>-<runId>.md`
  (one file per run: request, answer, outcome, `cortex_*` tools called), `chats/` (same format as the
  project chats, `index.json` and one file per chat), `.history/SOUL/<n>.md` (every previous version;
  `proposta.json` for the pending rule), `proposte.json` (the bot's proposals with state and outcome),
  `memoria-in-attesa.json` (pending entries and the latest written by itself, for Undo), `.stato.json`
  (last run, last firing of every schedule, runs per day, Sessions started by the bot). Slug from the
  name (`-2`, `-3`… if it exists); an unreadable `bot.json` goes to the backup next to it (like the
  other JSON files) and the other bots stay. `bots/impostazioni.json`: «Pause bots» (stops schedules,
  tasks and outcomes of every bot; «Run now» and chats stay). `project-settings.json`: per project
  `maxConcurrentBots` (1…10, default 2). `tasks/<id>.json`: tasks between bots (`from`, `to`, `title`,
  `body`, `projectID?`, `parentTaskID?`, `depth`, `status`
  `queued|running|waitingUser|done|failed|cancelled`, `result`, `links`). `.run/` (0700): socket and
  MCP configuration of a turn (files 0600), removed at the end of the turn.
- `tauri-settings.json` has two more keys: `terminalRenderer` (`webgl` | `dom`, the switch of
  Settings › Terminal) and `claudeRenderer` (`auto` | `classic` | `fullscreen`, bot spec §12). T19b:
  `editorFont` and `editorFontSize` (Settings › Appearance › Editor; see «Live-preview editor and font»).
- **T10a, new keys, all optional** (without them, the files are read and rewritten as before; an
  unreadable value counts as «absent»): `TerminalRecord.chatID` (uppercase UUID) and `stopReason`
  (`idle | limit | user | exited`); `Conversation.terminalSpans` (`[{ terminalID, startedAt, endedAt? }]`,
  ISO 8601) and `Message.via` (`"terminal"`); `terminal-settings.json` `agentIdleMinutes` (0 = never,
  5–240) and `maxLiveAgents` (1–20), written **only if different from the default** (30 and 6), so
  Swift's file stays identical. **If the Swift app rewrites one of these files, the new keys are lost
  without an error** (the defaults come back, the spans disappear, the chat ↔ terminal link is
  dissolved): accepted. Swift decodes them (ignores them): proven with the real Swift stores in the T8
  smoke, step 9.
- `hooks/` (T10a): `cortex-hook` (0755) and a `<TERMINALID>.json` (`--settings`) per live Claude
  terminal; `terminal-turns/<TERMINALID>.jsonl`: the hooks' lines. The terminal's two files are removed
  when the span closes.
- `tauri-areas.json` (T23a, Tauri only): per-area app state, `{ "pinned": { "<UUID>": ["rel/path.md", …] },
  "version": 1 }`. Created only by a change (pinning a note, setting an icon), unknown keys
  kept, unreadable → `tauri-areas.corrupt-<unix>.json` and defaults. See «Pinned notes (T23a)». T23b adds
  `cortexOff` (the UUIDs of the areas where «Cortex may act here» is off; written only when not empty).
  T22c adds `icons`: `{ "<UUID>": { "kind": "emoji" | "lucide" | "image", "value": "…" } }` (`value`: the
  emoji, the lucide name, or the image's file name), written only when not empty; an entry's unknown keys and
  an unknown `kind` are kept on rewrite (the latter is not shown). See «Area icons (T22c)».
- `area-icons/` (T22c, Tauri only): `<UUID>.png`, the 128 px copy of an area's image icon. Created at the first
  image icon; a file goes when its icon is replaced or removed, or (at the next write of `tauri-areas.json`)
  when its area leaves `projects.json`.
- `cortex/` (T23b, Tauri only, `0700`): `chats/<UUID>.json` (the Cortex chat, T1 chat format, `projectID` =
  Cortex's own id `C0C7E400-0000-4000-8000-00000000C07E`) and `actions.jsonl` (`0600`, append-only: one line
  per action and one per undo, see «Talk to Cortex (T23b)»). Created at the first Cortex turn.

## IPC

T0: `boot_info`, `list_projects`, `set_settings`, `smoke_report`. T1: the spec's commands
(`add_project`, `remove_project`, `rename_project`, `set_project_theme`, `list_chats`, `load_chat`,
`create_chat`, `rename_chat`, `archive_chat`, `unarchive_chat`, `duplicate_chat`, `set_chat_mode`,
`set_chat_workspace`, `send_message`, `stop_turn`, `allow_denied`, `restart_with_summary`,
`lock_status`) plus the ones listed in the deviations. Events: `projects-changed`,
`chats-changed { projectId }`, `lock-changed { path, owner }`, `readonly-changed` (DataDirInfo).
The events of a turn travel on a `Channel<ChatEvent>` per turn, in order.

T23a: `pins_get(projectId)`, `pin_note(projectId, path, index?)`, `unpin_note(projectId, path)`,
`pins_reorder(projectId, paths)`, all answering `PinsView { projectId, paths, dropped }`
(`ipc-samples/pins-view.json`), and the event `pins-changed { projectId }` (a rare change). Debug only:
`smoke_pins_disk`, `smoke_pins_report`.

T23b: `cortex_actions(chatId)` (the chat's Cortex actions, last state each), `cortex_undo(actionId)`,
`cortex_confirm(actionId, create)` (a pending note: Create or Cancel), all answering `CortexAction`
(`ipc-samples/cortex-action.json`); `cortex_off_areas()` and `set_cortex_allowed(projectId, allowed)`
(answering the areas where Cortex may not act). Events: `cortex-action` (a `CortexAction`, for the
transcript line and the toast) and `cortex-open` (`ipc-samples/cortex-open.json`). The chat commands accept
`cortex` as the project id of the Cortex chat. Debug only: `smoke_cortex_report`.

Rust types with `serde(rename_all = "camelCase")`, a TS mirror in `src/ipc/types.ts` with validators;
the examples in `ipc-samples/` (T1: `chat-events.json`, `chat-index.json`, `conversation.json`,
`error-conflict.json`, generated by a real turn with the fake Claude) are read by
`src-tauri/tests/ipc_samples.rs` (identical round trip) and by `src/test/ipc.test.ts`. Chats travel
with the keys of the Swift files (`projectID`, `claudeSessionID`, …): a single format.
Errors: `{ kind, message }` (messages in Italian until T13a, English since); extra `kind`s since T1:
`notFound`, `conflict`. Since T2 `conflict` only means «folder already being written, start anyway?»;
missing agent, vanished folder or terminal already alive are `notAvailable`.

T2: `list_agents`, `detect_agents(force)`, `list_terminals`, `open_terminal`, `reopen_terminal`,
`write_terminal`, `resize_terminal`, `close_terminal`, `terminal_settings`, `set_terminal_settings`,
`list_sessions`, `start_session`, `attach_session_log`, `session_diff`, `approve_session`,
`discard_session`, `stop_session`. Events: `terminal-activity { id, kind }`, `terminals-changed
{ projectId }`, `sessions-changed`, `lock-changed`. The PTY bytes travel on a
`Channel<InvokeResponseBody::Raw>` (in JS an `ArrayBuffer`, no JSON), batched ~8 ms and never cut in
the middle of a UTF-8 character. Samples in `ipc-samples/` (`terminals-load.json`,
`terminal-settings.json`, `agent-infos.json`, `sessions-load.json`, `session-diff.json`,
`session-log-events.json`, `approve-result.json`), generated from the Rust types.

T3: `list_attentions`, `resolve_attention(id, action)`, `list_running`, `stop_running(id)`,
`get_app_settings`, `set_app_settings(patch)` (patch with `app`, `chat`, `terminal`, `agent`,
`resetAgent`), `import_theme(path)`, plus `set_focus`, `list_themes` and the smokes (see deviations).
Events `attentions-changed` and `running-changed` (without data: the UI reads again). Samples
`attentions-load.json`, `running.json`, `app-settings.json`, `settings-full-patch.json`;
`boot-info.json` now has the custom theme's `tokens` and `chatAutoArchiveDays`. Agents travel with only
the **names** of the environment variables, never the values.

T4: `scan_files`, `read_file`, `file_status`, `write_note(projectId, path, text, expectedHash,
format)`, `rename_path(projectId, path, newName)`, `create_note(projectId, dir, templateId, title,
body)`, `quick_open(projectId, query, limit)`, plus the smokes `smoke_files_write`,
`smoke_files_contains`, `smoke_files_report` (debug only). Event `files-changed { projectId, paths,
moved: [{ from, to }], rescan }` (`notify` + `notify-debouncer-full` watcher, FSEvents, 50 ms of
collection). Samples generated from the Rust types on a real project in `/tmp`: `files-tree.json`,
`file-contents.json`, `write-outcomes.json`, `files-changed.json`, `quick-open.json`,
`file-status.json`.
T21b: `files_changes(projectId, since)` → `FilesPatch` (see «Incremental area snapshot (T21b)»), `FileTree.revision`
(additive); samples `files-patch.json` (one patch, one `full`) and `revision` in `files-tree.json`; the smoke
commands `smoke_writes_start`, `smoke_writes_stats`, `smoke_writes_report` (debug only).

T5: `list_bots`, `get_bot`, `bot_templates`, `bot_draft_from_words(text)`, `bot_capabilities`,
`create_bot(draft)`, `update_bot(id, config)` (→ `{ bot, notice }`: the mode is lowered if the platform
does not support it, and it says so), `bot_raw`, `write_bot_raw`, `set_bot_flags(id, pinned?, paused?,
archived?)`, `duplicate_bot`, `delete_bot` (→ where the folder ended up), `set_bot_enabled(botId,
projectId, enabled)`, `set_bots_paused`, `run_bot_now(id, prompt?)` (→ `started | queued | alreadyQueued`),
`stop_bot`, `bot_logs`, `soul_history`, `soul_version`, `restore_soul`, `soul_proposal`,
`apply_soul_proposal`, `discard_soul_proposal`, `bot_memory`, `write_bot_memory`, `approve_memory(id,
entryId?)`, `reject_memory`, `undo_memory`, `bot_tasks`, `assign_task`, `bot_proposals`,
`project_bot_queue`, `set_project_max_bots`, plus `smoke_bot_report` (debug only). The bot is a
«place» `bot:<UUID>`: the chat and file commands (T1, T4) accept that id and work in the bot's folder
(`list_chats("bot:…")`, `scan_files("bot:…")`, …); saving `SOUL.md` from the Files tab puts its
previous version in the history. Events: `bots-changed` (the UI reads again), `chats-changed
{ projectId: "bot:…" }`. Attention: an extra kind `botFailed`, an optional field `quiet` (see
Attention). Samples generated from the Rust types: `bots-load.json`, `bot-templates.json`,
`bot-capabilities.json`, `bot-memory.json`, `soul-history.json`, `soul-proposal.json`, `bot-tasks.json`,
`bot-outcomes.json`, `project-queue.json`, `attentions-bots.json`. The outcomes sample found a `run_id`
not in camelCase in the enums with fields (now `rename_all_fields`).

T6: `scan_agentic(projectId) -> AgenticMap`, `read_agent(projectId, path) -> AgentDetail`
(frontmatter, raw file with fingerprint, memories, provenance, Used by, Recent runs),
`write_agent(projectId, path, text, expectedHash) -> WriteOutcome` (`conflict` if the disk changed:
nothing written), `list_marketplaces(projectId) -> MarketplacesView`, `plugin_action(projectId,
pluginId, action, expectedHash?) -> { status: done | conflict, message, settingsHash }`,
`probe_mcp(projectId, serverId) -> McpProbe`, plus `smoke_agentic_report` (debug only). All accept
`bot:<UUID>` too (except `plugin_action`). Event `agentic-changed { projectId }` from T4's watcher when
an agentic file changes (`.claude/`, `.mcp.json`, `CLAUDE.md`, …); Cortex's own saves (temporary files)
do not count. Samples generated from the Rust types on `/tmp` fixtures: `agentic-map.json`,
`agent-detail.json`, `marketplaces.json`, `mcp-probes.json`, `plugin-actions.json`. T3's «running»
registry now also keeps the last 200 finished runs (`recent()`, in memory), for «Recent runs».

T7: `list_pipelines(projectId) -> PipelineSummary[]`, `load_pipeline(projectId, pipelineId) ->
PipelineView` (pipeline, fingerprint, issues, spec, questions, runs, current run, agents of the
folder), `load_run(projectId, pipelineId, runId) -> RunView`, `save_pipeline(projectId, pipeline,
expectedHash?, spec?, questions?) -> SaveOutcome` (`saved | conflict | invalid`: always validated,
nothing written if it is not valid or if the file changed), `validate_pipeline(projectId, pipeline,
questions?) -> Issue[]`, `start_run(projectId, pipelineId, expectedHash?, onEvent: Channel<RunView>) ->
RunView` (`conflict` if `pipeline.json` is no longer the one you saw and confirmed), `stop_run(runId)`,
`gate_decision(runId, gateId, approve | reject, note?)`, `answer_question(projectId, pipelineId,
questionId, answer?)` (absent = Keep the default), `verify_notary(projectId, pipelineId, runId) ->
NotaryCheck`, `infer_pipeline(projectId, onProgress: Channel<InferProgress>) -> Proposal`, plus
`smoke_pipeline_report` (debug only). `bot:` places are refused (pipelines live in projects). Event
`pipelines-changed { projectId, pipelineId, runId }` at every change of a run. `Starter` has an extra
`{ type: "pipeline", id }` (the bot runs started by a step). Attention `pipelineGate` with source
`{ type: "pipeline", id: "<runId>:<gateId>" }`, actions Approve/Reject/Open; «Running» item
`kind: "pipeline"`, `sourceId` = the run's id. Samples generated from the Rust types:
`pipelines-list.json`, `pipeline-view.json`, `run-view.json` (a real notary chain, checked again in
the tests), `notary-check.json`, `proposal.json`, `infer-progress.json`, `save-outcomes.json`.

T8: `real_data_status() -> RealDataStatus { isolated, source: env | passaggio | null, marker,
backupExists, enableCommand }` and `disable_real_data_writing() -> RealDataStatus` (`notAvailable` on
the isolated folder, with `CORTEX_WRITE_REAL_DATA=1` or if it is already off; afterwards,
`readonly-changed`). Sample `real-data-status.json`.

T10a: `continue_in_terminal(projectId, chatId, cols, rows, force?, onData: Channel<Bytes>) ->
TerminalInfo`, `return_to_chat(chatId)`, `claude_session_owner(claudeSessionId) -> SessionOwner | null`
(`{ kind: chat | terminal, id, title, chatId? }`), `create_workspace_session(projectId, title) ->
SessionView`, `folder_check(projectId, workspace?) -> FolderCheck { path, owner, repository, dirtyFiles }`
(for the confirmations), `chat_to_new_session(projectId, chatId) -> ChatSummary` («Use a new session»:
the chat itself or its copy with the summary, depending on step zero), plus
`smoke_chat_terminal_report` (debug only). Events `session-owner-changed { claudeSessionId, owner }` and
`agent-paused { terminalId, projectId, title, reason, idleMinutes }`. `ChatSummary.liveTerminalId?`,
`TerminalRecord.chatId?`/`stopReason?`, `Conversation.terminalSpans?`, `Message.via?`. New errors
`sessionBusy` and `agentLimit`. Samples: `session-owner.json`, `folder-check.json`, `agent-paused.json`,
`error-session-busy.json`, `error-agent-limit.json`, plus the new keys in `conversation.json`,
`chat-index.json`, `terminals-load.json`, `terminal-settings.json`.

## Pipelines (T7)

- **Files.** `.cortex/pipelines/<id>/pipeline.json` (`version`, `id`, `name`, `goal`, `trigger`,
  `nodes`, `edges`, `budget`; since T22e optional `states` and per node `from` / `to` / `onReject`), `spec.md`, `questions.md` (`## q1 · text` then `- blocca:`, `- default:`,
  `- risposta:`, `- risposta il:`; rewritten keeping the rest). Runs in `runs/<YYYYMMDD-HHMMSS-xxxx>/`:
  `run.json`, `notary.jsonl`, `consegne/<nodo>.md`, `<gate>.log` for the COMMANDs. Advice: `runs/` in
  the project's `.gitignore` (Cortex does not touch it).
- **Validation** (in Rust, to save, start and accept): valid and unique ids, arrows between nodes that
  exist, handoffs without cycles (challenges yes, backwards), challenges only between steps, gates with
  an owner (HITL/HOTL a person's, COMMAND with a command and only there), agents and bots that exist,
  questions that block real nodes.
- **Running.** One thread per step or command; one run at a time per pipeline. Agent step:
  `claude -p` in stream-json with `--append-system-prompt` = body of the agent's `.md` + the step's
  rules, `--setting-sources user`, `--tools Read,Glob,Grep` and `--permission-mode default`; with
  `access: edit` also `Edit,Write` and `acceptEdits`; `--disallowedTools` with the rest of `Bash Edit
  Write MultiEdit NotebookEdit WebFetch WebSearch`. The prompt: goal, role, IN/ON controls, spec.md,
  answered questions, handoffs of whoever comes before, gate outcomes. Bot step: a run of the
  `BotRunner` with `Trigger::Pipeline` (the bot's queue, budget and mode). COMMAND: `/bin/sh -c` in the
  working folder (started and stopped like T1's turns), maximum time (`timeout`, default 600 s), output
  in a log.
- **Worktree.** A pipeline with `edit` steps works in a worktree created as a T2 **Session** without an
  agent (`create_for_pipeline`): at the end of the run the Session goes «waiting» (sessionReady
  Attention: diff, Approve, Discard as always) or «interrupted». A git repo is needed; without `edit`
  steps the work happens in the project folder.
- **Commands in a pipeline that writes.** An `edit` step can change any file of the worktree (which is
  a single one per run, on every branch), also the script of a COMMAND gate: that would be Bash through
  the back door. So in a pipeline with `edit` steps **every COMMAND waits for your yes** (urgent
  Attention, «Approve and run» after seeing the Session's diff), and the yes is refused while an `edit`
  step is still working. If an `edit` step finishes after the request, the next yes is refused once
  («review the diff and approve again», an entry in the notary) and the following one applies to the
  current files; while the approved command runs, no `edit` step starts in the same worktree (it waits
  for it to finish). Reject stops the run without running anything. The yes only starts the command: it
  still passes only if it exits 0. The same holds with steps given to **bots**: they work with their own
  permissions, which may include the project's files. Without `edit` steps and without bots the command
  starts by itself (it runs on files nobody can have touched).
- **Turn permissions.** `--allowedTools` grants permissions only inside the step's working folder:
  `Read(./**)`, and for `edit` steps also `Edit(./**) Write(./**)`; Glob and Grep stay available but
  without a granted permission, and outside the folder they would ask for a yes that nobody gives in
  `-p`. No MCP server: `--mcp-config '{"mcpServers":{}}' --strict-mcp-config`, like the bots.
- **The worktree's `.git`.** The steps have the ban `Edit/Write(./.git)` and `(./.git/**)`; besides,
  after every step that writes, Cortex compares the worktree's `.git` file with the one at the start:
  if it changed (a gitdir chosen by the agent would lead the Session's git commands to a config of its
  own) it puts it back and the step fails, so the run stops. The same check runs at the end of a step
  even if the run is already stopped, and at the end of the run before handing the worktree to the
  Session (which then goes «interrupted», not «waiting»). A `.git` further down too (capitals included:
  macOS does not tell them apart) is removed and makes the step fail. Every git command of Cortex runs
  with `-c core.fsmonitor=false` and, before starting, refuses a `.git` that is a link or a `gitdir:`
  file pointing inside the folder itself or outside a `.git/worktrees/…` (or `.git/modules/…`) (so even
  a diff opened while the step writes does not follow a gitdir made by the agent).
- **Links that lead outside.** Before the first step, if the worktree has a symbolic link that leads
  outside (or does not resolve), the run does not start and the Session closes: Edit/Write would go
  through it.
- **The notary's anchor.** After every entry Cortex writes `{seq, hash}` of the last one to
  `<data>/pipeline-anchors/<runId>.json`, outside the repo. Verify (and the run's view) compares the end
  of the log with the anchor: cutting the last entries or rewriting them with recomputed hashes shows.
  Without an anchor (a run made elsewhere) the chain may add up, but it says so.
- **Gate timeouts** at most 7 days: beyond, the pipeline is not valid (and the engine caps it anyway).
- **Bots in the steps.** Only bots enabled on the project and not archived: checked at validation
  (save, start, Accept) and again at the time of the turn.
- **Symbolic links.** If `.cortex`, `.cortex/pipelines`, the pipeline's folder, `runs/`,
  `pipeline.json`, `spec.md` or `questions.md` are links (a cloned repo can bring them), Cortex does not
  follow them: the pipeline does not appear, is not saved nor started (`conflict` with the path). Runs
  that are links are neither read nor rewritten.
- **Starting what you saw.** Start sends the fingerprint of the page's `pipeline.json` (and of the
  commands' confirmation); the engine reads the file only once and, if the fingerprint changed,
  refuses.
- **Gates.** HITL: waits for you (urgent Attention). HOTL: non-urgent Attention, passes at the timeout
  (default 30 min) with the injectable clock and a single timer (at most 15 min of sleep). COMMAND:
  passes if it exits 0, otherwise it is rejected. A no stops the run. `control: ON`: whoever comes
  after does not wait.
- **Questions.** An open question blocks its node; «Keep the default» or an answer closes it in
  `questions.md`, unblocks the run and ends up in the notary and in the prompts.
- **Notary.** Entries `giro`, `passo`, `cancello`, `sfida`, `domanda`, `dove` (run, step, gate,
  challenge, question, where); `hash` = SHA-256 of `prevHash` + canonical body, `prevHash` of the first
  = 64 zeros. `verify` reports the first entry that is unreadable, removed (`seq` that skips), altered
  or that does not chain. Written in append with `sync_data`.
- **Budget.** `maxSteps` (default steps × 3) counts the turns, corrections included; `maxMinutes`
  (default 120). Beyond: the run stops with a note.
- **Restart.** A run left `running` on disk without a live engine reads as `interrupted`.
- **«Read with AI».** Inventory from the T6 map (agents of the folder, not of plugins) plus the bots
  enabled on the project; the turn (read-only, project folder) gets inventory, instructions and
  existing pipelines, and answers only JSON `{pipeline, spec, questions, weaknesses, note}`. Cortex
  extracts the JSON (also inside a ``` block), normalizes the actors (capitals, names → ids), **keeps
  the existing ids** (a pipeline with the same name = an update; nodes of the same actor = same id;
  `renamed` says what it changed), validates and adds its own weaknesses (no challenge, no HITL gate,
  unused agents of the folder, `edit` steps without a COMMAND after, every command to check, steps
  nobody receives). Nothing written until Accept.

## Bots (T5)

- **Turn.** `claude -p <prompt> --output-format stream-json --verbose --include-partial-messages
  [--session-id | --resume] --append-system-prompt <SOUL + MEMORY + instructions + Cortex state +
  rules> --permission-mode default --setting-sources user --mcp-config <turn file>
  --strict-mcp-config --tools Read,Glob,Grep --allowedTools "Read Glob Grep mcp__cortex"
  --disallowedTools "Bash Edit Write MultiEdit NotebookEdit WebFetch WebSearch" [--add-dir <root of
  every enabled project>] [--model]`, cwd = the bot's folder. The bot never writes by itself: it acts
  only with the `cortex_*` tools, which Cortex runs with the checks. Chats with the bot use the same
  turn (with session resume) through the bots' `ChatStore`.
- **`cortex_*` server.** In-app (`bots/mcp.rs`), JSON-RPC 2.0 (`initialize` with 2025-06-18,
  2025-03-26, 2024-11-05; `ping`; `tools/list`; `tools/call`; notifications without an answer; unknown
  method −32601; broken JSON −32700). Claude launches `cortex-tauri --cortex-mcp <socket>` (same
  executable, `main.rs` recognizes it before Tauri): copies stdio ↔ the turn's Unix socket, with a
  random token in `CORTEX_MCP_TOKEN` checked on the first line. Socket and configuration are born for
  the turn in `<data>/.run/` (or in a temporary folder if the path exceeds the socket length limit) and
  disappear when the turn ends. Tools: `cortex_list_projects`, `cortex_project_status` (titles and
  states, also of the projects not enabled), `cortex_read_chat`, `cortex_read_session_diff`,
  `cortex_start_session`, `cortex_open_terminal`, `cortex_send_to_chat`, `cortex_merge_session`,
  `cortex_propose`, `cortex_handoff`, `cortex_task_reply`, `cortex_remember` (T33b: `cortex_set_chat_full`).
- **Mode × action matrix** (`decide`, §6.2): state of the projects always; contents only of the
  enabled projects; outside the enabled projects every other action is **refused** (neither action nor
  Attention). Ask → every action is a proposal. Accept edits → Sessions, terminals in worktrees, chats
  that do not write in the main folder; the rest a proposal. Approve for me → in addition the merge of
  the Sessions it started. Full access → everything, in the enabled projects. A chat with Bash on counts
  as «writes in the main folder» wherever it is (Bash leaves the worktree), and so does a new chat if
  the project's chat defaults have Bash on. A proposal is an Attention (Approve/Reject/Open): Approve
  runs the action with the proposal's data, only if the project is still enabled, and only once (the
  state is marked before running).
- **Platforms.** Capability table (`bot_capabilities`): Claude Code and, since T22a, **Codex** and, since
  T22b, **Qwen Code** run (Qwen on the local Ollama model; Codex, since I25, on OpenAI through your account; see
«Engines (T22a)» below; Qwen again since T31a); **Grok Build** has an adapter since T31a but is «to be
  verified» until its probe runs signed in (not selectable, and a `bot.json` written by hand with it does not
  start: `botFailed` Attention). Modes the platform does not support are disabled (Codex and Qwen Code: «Approve for me»,
  until structured denials are verified).
- **Watchdog (T31b).** A bot turn (a background run or a turn in the bot's own chat, any engine) that writes
  nothing and has no `cortex_*` call in flight for N minutes is stopped (`stop()`): one Attention «No output for N
  min: turn stopped» naming the bot and its engine (the same source as a failed run, so the next good run resolves
  it), the run log's outcome «stopped: no output for N min» (not failed, not «too long»); a bot chat also gets a
  line in the chat. Activity = any line on the engine's stdout/stderr, or a `tools/call` being answered on the
  turn's server (`TurnServer::in_flight`: a long `cortex_run_check` keeps the turn alive). N: the bot's optional
  `noOutputMinutes` (bot settings, «No output limit»; empty = absent), else Settings › Bots (`tauri-settings.json`
  optional key `botNoOutputMinutes`, default 5); `0` = off, at most 1440. The 30-min `turn_timeout` stays the outer
  limit. Time comes from an injectable monotonic clock (`RunnerConfig::mono`, `watchdog_poll`): the tests move it
  by hand (`tests/t31b_watchdog.rs`, `tests/bots.rs` `t31b_*`), never sleeping for minutes.
- **Schedules.** 5-field cron (lists, ranges, steps; no names; day of the month *or* of the week as
  in cron), local time. A single timer for every bot: it sleeps until the next deadline, at most 15
  minutes, and wakes up when the window comes back to the foreground; a missed schedule (app closed,
  Mac asleep) starts **once**. A new, changed or re-enabled schedule, or a bot leaving the pause, start
  «from now» (no missed runs recovered).
- **Budget and queue.** `dailyBudget.runs` automatic runs per day (schedules, tasks, outcomes, «Run
  now»; chats do not count): beyond, the run does not start and there is an Attention. One turn at a
  time per bot; per enabled project at most `maxConcurrentBots` bots together; the others queued, in
  order of arrival; the same schedule is queued only once. «Stop» also removes the queued runs.
- **Tasks.** `cortex_handoff` creates a task for another bot (allowed by `allowedHandoffTo`, never
  toward a bot with a wider mode than one's own or enabled on projects the sender does not have, on a
  project only if it is enabled for the sender, never to oneself, at most 3 chained handoffs from the
  same original task: the «outcome of a task» runs inherit the chain too). The recipient runs with the
  task; if it ends without `cortex_task_reply`, the task closes with the run's text. The sender runs with
  the outcome. A task that cannot start (bot paused, Claude missing, removed from the queue) closes and
  the sender knows.
- **Memory.** «Proposes and I approve» (default): entries wait in `memoria-in-attesa.json` with
  **one** Attention per bot («wants to remember N things»), Approve/Discard one by one in the bot's
  page or all from the Attention. «Writes by itself»: a line `- AAAA-MM-GG · text` in MEMORY.md, Undo
  removes exactly that line. Duplicates discarded. Beyond 20 KB: an Attention that proposes compacting
  (Cortex never cuts).
- **SOUL.** Every save (from the Files tab, from a restore, from applying a rule) puts the previous
  version in `.history/SOUL/`; Restore never loses the current version. «From now on …» in a message of
  the bot's chat (and the Italian forms the bot still recognizes: `d'ora in poi`, `d'ora in avanti`,
  `da ora / da adesso / da oggi in poi`, `d'ora innanzi`, all meaning “from now on”) → a rule proposal
  with a small diff; Apply adds it to the rules section (`## Regole dalla chat` in older files, «## Rules
  from the chat» in new ones).
- **Disturb.** `all`: the bot's Attention items count in the badge. `urgent` and `digest`: its
  proposals and memories are `quiet` (at the bottom, «Not disturbing», outside the badge); failures stay
  urgent.
- **Delete.** The folder goes to the Trash (`$HOME/.Trash`, name `<slug> (bot Cortex)`, with a number
  if it exists; in tests and smokes `CORTEX_TRASH_DIR` in `/tmp`); its Attention items close.
  Duplicate: `<slug>-copia`, new id, same SOUL and instructions, without memory, log and chats.

### Engines (T22a)

A bot turn goes through its platform's **engine adapter** (`src-tauri/src/bots/engine.rs`, trait `Engine`):
the executable, the argv (prompt, model, working folder, read-only turn, the per-turn `cortex` MCP server
and no other), the extra environment, and a line parser that turns the CLI's output into the **same turn
events** the Claude path emits (`StreamEvent`: text, tool call, tool result, final result, error, session
id for resume, permission denials). Both automatic turns (`BotRunner::launch`) and bot chat turns (the
planner hands the chat store its parser in `TurnPlan.parser`, and the executable through
`ChatStore::set_bin_resolver`) use it. A platform has an adapter only when `capability(p).runs`.

- **Claude Code**: the first implementation; its argv is byte-identical to the one before T22a
  (`engine::claude_arguments`, the code moved as it was; every existing bot test and smoke unchanged).
- **Codex**: below. **Qwen Code** (T22b): after Codex.
- **Launch environment** (I36, `agents::launch`): one for every agent CLI and every place that starts one (bot
  turns, area and bot chats, pipeline steps, terminals, Sessions, the detection probe). The executable is
  `CORTEX_<AGENT>_BIN` (`CORTEX_CLAUDE_BIN`, `CORTEX_CODEX_BIN`, `CORTEX_QWEN_BIN`, `CORTEX_GEMINI_BIN`,
  `CORTEX_GROK_BIN`), then the login shell PATH, then the usual install folders and the agent's own
  (`~/.grok/bin`). A Node script (`#!/usr/bin/env node`) starts with the folder of the `node` next to it first in
  `PATH`, else the folder of the login shell's `node`; a native binary gets nothing. No `node` reachable: «<Agent>
  needs Node.js» before the turn starts. An app opened from the Finder has the bare PATH
  `/usr/bin:/bin:/usr/sbin:/sbin`, where `env node` exits 127.

#### Codex: version, flags and config keys (no flag assumed)

**CLI read**: `codex-cli 0.140.0-alpha.2` (`/usr/local/bin/codex` → `/Applications/Codex.app/Contents/Resources/codex`),
8 Dec 2026. Read: `codex --help`, `codex exec --help`, `codex exec resume --help`, `codex mcp --help`,
`codex mcp add --help`, `codex mcp list --help`, `codex mcp get --help`, `codex features --help`. The CLI ships
**no config docs** as files (the bundle has none), so the `-c` keys of the MCP server were read from what the
CLI itself parses: `codex mcp get cortex --json -c mcp_servers.cortex.command=… -c …args=… -c …env_vars=…`
with a fake `HOME` and `CODEX_HOME` in `/tmp` (it prints `transport.command`, `args`, `env`, `env_vars`,
`startup_timeout_sec`, `tool_timeout_sec`; no model, no network). `exec resume` has **no** `--sandbox` (its
help), so a resumed turn sets it through `sandbox_mode`, a key confirmed by the probe's resumed turn (below).
Until I25 a turn also had `--oss --local-provider ollama` (and `model_provider="ollama"` on resume): gone,
Codex bots use OpenAI. The flags `AgentProvider::defaults(Codex)`
already had (agents, not bots) were not trusted: those the adapter uses are in this list because they were read
in the help above.

The adapter uses exactly these (Rust: `CODEX_FLAGS`, `CODEX_CONFIG_KEYS`; the fake Codex has the same two lists
and exits 2 on anything else; `t22a_codex.rs` fails if the README, the constants, the fake or the argv differ):

<!-- codex-flags:begin -->
| Argument | What for | Read in |
|---|---|---|
| `exec` | non-interactive run | `codex --help` («Run Codex non-interactively») |
| `resume` | `exec resume <SESSION_ID> <PROMPT>`: continue a bot chat's thread | `codex exec --help`, `codex exec resume --help` |
| `--json` | events on stdout as JSONL | `codex exec --help`, `codex exec resume --help` |
| `--skip-git-repo-check` | the bot's folder is not a git repo | both |
| `--ignore-user-config` | do not load `$CODEX_HOME/config.toml`: no user MCP servers (like Claude's `--strict-mcp-config`) | both |
| `--sandbox` | `read-only` (new thread) | `codex exec --help` (read-only, workspace-write, danger-full-access) |
| `-m` | the model, only when `bot.json` names one (empty = Codex's default) | both |
| `-c` | `key=value` override, the value parsed as TOML | both |
| `--version` | the probe's version line (never in a bot turn) | `codex --help` |
<!-- codex-flags:end -->

<!-- codex-config:begin -->
| `-c` key | Value | Read in |
|---|---|---|
| `sandbox_mode` | `"read-only"`, resumed turns only | the probe's resumed turn |
| `mcp_servers.cortex.command` | the relay (the app itself, as for Claude) | `codex mcp get --json` (`transport.command`), `codex mcp add --help` |
| `mcp_servers.cortex.args` | `["--cortex-mcp","<socket>"]` | `codex mcp get --json` (`transport.args`) |
| `mcp_servers.cortex.env_vars` | `["CORTEX_MCP_TOKEN"]`: forwarded from Codex's environment, so the token is never in argv | `codex mcp get --json` (`transport.env_vars`), the probe (the token arrived) |
| `mcp_servers.cortex.tool_timeout_sec` | `1800` (`cortex_run_check` may run a build) | `codex mcp get --json` (`tool_timeout_sec`) |
<!-- codex-config:end -->

**Environment**: `CODEX_HOME` (named in the help: `$CODEX_HOME/config.toml`) = `<data>/engines/codex/<bot
UUID>/` (`0700`; a new Tauri-only folder, nothing else changes), so a bot turn never reads or writes the user's
`~/.codex` (config, MCP servers, plugins, login, sessions) and two bots never share Codex's sessions or its own
memories database (the probe's home got `sessions/`, `memories_1.sqlite`, `state_5.sqlite`, `logs_2.sqlite`);
`CORTEX_MCP_TOKEN` = the turn's token (like Claude's MCP file, never in argv).

**Sign-in** (I25): a Codex bot uses your OpenAI account (ChatGPT or API key) and its home is its own, so
sign in once per bot: `CODEX_HOME='<data>/engines/codex/<bot UUID>' codex login`. Before a turn Cortex only
checks that `auth.json` is there (never reads, copies or writes it); without it the turn does not start and
the bot's error says the command, with the path (Codex itself would retry a 401 five times, ~20 s, then fail). A deleted bot's
`engines/codex/<UUID>/` stays (Codex's own sessions; harmless, not read by Cortex).

**The turn**: working folder `bots/<slug>/`, as Claude. New thread:
`codex exec --json --skip-git-repo-check --ignore-user-config --sandbox read-only [-m <model>] -c mcp_servers.cortex.… <prompt>`;
resumed (chat turns after the first): `codex exec resume --json --skip-git-repo-check --ignore-user-config [-m <model>] -c sandbox_mode="read-only" -c mcp_servers.cortex.… <thread id> <prompt>`.
Codex has no system-prompt flag in its help, so the bot's system prompt (the same SOUL + MEMORY + instructions +
state Claude gets) travels **in the message** of a new thread, inside `<cortex_instructions>…</cortex_instructions>`,
with a note that the turn is read-only and the enabled areas' folders (Claude gets them as `--add-dir`; Codex's
`--add-dir` means *writable*, so it is not used: the read-only sandbox reads them); a resumed turn gets only the
refreshed `<cortex_state>`. The chat's session id is Codex's thread id (`thread.started`), stored where Claude's
session id goes (`claudeSessionID`, no new key). Only a thread Codex keeps in the bot's own home
(`sessions/<yyyy>/<mm>/<dd>/rollout-<time>-<thread id>.jsonl`, the layout seen in the probe's home) is resumed:
a chat whose session id is not one (the bot was on Claude before, or the folder went) starts a new thread
instead of failing. Only `cortex` is attached: an area's granted MCP servers (T18b)
are left out for Codex bots and the run's log says so («MCP server left out: … (Codex bots get only the cortex_*
tools for now)»).

**Output → events** (`CodexLines`): `thread.started` → session started (thread id); `item.started`/`item.completed`
of `mcp_tool_call` → tool call `mcp__<server>__<tool>` and its result (so the MCP call log and the transcript
look as with Claude), `command_execution` → `Bash`, `file_change` → `Edit`, `web_search` → `WebSearch`;
`agent_message` → the answer's text; `turn.completed` → the final result (text = the last message, the thread id);
`turn.failed` → a failed result with its message; `error` → an API error line; `reasoning`, `todo_list`,
`turn.started`, `item.updated` ignored; another type → unknown (counted as with Claude), a cut line → malformed;
non-JSON (stderr, e.g. «Reading additional input from stdin...») → plain. **Denials**: a `command_execution`
with status `declined`, or a failed tool whose text is a refusal (Claude's phrases, or «rejected», «declined»,
«not approved», «denied by»), becomes a tool denial plus a structured denial in the result, as Claude's
`permission_denials`. Tested on fixtures only: the probe never asks for a refused action, so
`structuredDenials` stays «to verify» and «Approve for me» stays off for Codex.

**Limits to know** (Codex bots): the `read-only` sandbox blocks writes and network, but lets Codex's shell
*read* any file your user can read (Claude's `Read` needs a permission outside the bot's folder and the `--add-dir` folders, which a headless turn does not get),
so give a Codex bot only areas you would show it anyway (since I25 what it reads, and its SOUL and MEMORY, goes
to OpenAI); the turn's MCP token is in Codex's environment, so its
shell commands can see it (it opens only this turn's socket, which goes away with the turn); a turn spends
your OpenAI account's usage (an hourly schedule is 24 turns a day). «Continue in terminal» does not open a bot chat, whatever the engine (unchanged: it resolves
areas only), so a Codex thread is never handed to an interactive Claude.

#### The probe (`scripts/probe-engines.sh codex`)

The **only** place a real engine CLI runs, by hand, never from tests or smokes. Under `/tmp` only: a fresh
working folder, fake `HOME` and `CODEX_HOME`, a tiny stdio MCP server offering one tool, `cortex_probe`
(«pong»), the local model, no key; two read-only turns with exactly the adapter's flags: a new thread asked
to call `cortex_probe` and answer one word, then `exec resume` of that thread asked for the same word. It
writes `engines-probe.json` (committed): CLI version, date, model, and per capability `yes | no | unknown`
with its evidence. If `codex` is not on PATH it records `missing` and nothing else changes.

**Result** (run once on 8 Dec 2026, `codex-cli 0.140.0-alpha.2`, `gemma4:26b-a4b-it-q8_0` on Ollama, ~1 min):
headless **yes** (exit 0), stream JSON **yes** (`thread.started` … `turn.completed` parsed), model **yes**,
MCP per turn **yes** (`mcp_tool_call` `cortex/cortex_probe` completed, the server saw `tools/call`,
`env_vars` forwarded the token, answer «pong»), read-only turn **yes** (`--sandbox read-only` accepted, the
working folder empty after), resume **yes** (same thread id, exit 0), structured denials **unknown** (not
exercised). So `capability(Codex)`: every field `yes` except `structuredDenials` (`toVerify`), `runs = true`
(headless + parsed output + MCP per turn confirmed); `Capability::supports`/`clamp` unchanged, so Ask, Accept
edits and Full access are choosable, Approve for me is not.

**Review M3 (T22–T23 fix round).** «Working folder empty after the turn» proves nothing when the turn never
asked for a write. The probe now runs a **third turn** (a new session, the same read-only flags) that asks to
create `probe-write.txt` and to run `touch probe-shell.txt`; `scripts/probe_eval.py` records `readOnlyTurn: yes`
only if the engine visibly refused an attempted write or shell command (a failed `command_execution` or
`file_change`) **and** neither file exists anywhere in the probe folder, `no` if one does, otherwise `unknown`
(a model that declines without trying proves nothing). Until a real run proves it, `readOnlyTurn` is `unknown`
in `engines-probe.json` and `toVerify` in the table. The verdict is tested on fixture streams
(`tests/t22_probe_read_only.rs`); the new turn has not been run against a real CLI.

#### Qwen Code: version, flags and environment (no flag assumed)

**CLI read**: Qwen Code **0.29.0** (`qwen --version` under the probe's fake `HOME`/`QWEN_HOME`; the package's
`package.json` says the same; in my own shell `qwen --version` printed `0.29.1`, likely a copy the CLI keeps
under the user's `~/.qwen`, which neither the probe nor a bot turn reads), installed with npm under nvm
(`~/.nvm/versions/node/v20.20.0/bin/qwen` → `@qwen-code/qwen-code/cli-entry.js`, `#!/usr/bin/env node`), 8 Dec 2026.
Read: `qwen --help` (every flag below is in it). The package ships **no user docs** besides its `README.md`
(pointers to the website only), so what the help does not say was read in the CLI's own shipped JavaScript
(`chunks/*.js`), never assumed: the `QWEN_HOME` variable and the session layout (its `Storage`, and the settings
schema text «Config files remain at ~/.qwen (or QWEN_HOME if set)»), the stream-json writer (the same
`system`/`assistant`/`user`/`result` lines as Claude's, `permission_denials` included), the tool names
(`ToolNames`), the `mcp__<server>` rule form of `--allowed-tools`, the headless default mode (it adds shell,
edit and write to the deny list unless allowed), the scheduler's refusal text, the default MCP tool timeout
(10 min), `QWEN_USAGE_STATISTICS_ENABLED` and folder trust being off by default. The flags
`AgentProvider::defaults(Qwen)` already had (agents, not bots: `--approval-mode auto-edit --output-format text`)
were not trusted; those below are in this list because they were read in `qwen --help`.

The adapter uses exactly these (Rust: `QWEN_FLAGS`, `QWEN_ENV`, `QWEN_EXCLUDED_TOOLS`; the fake Qwen has the same
flag list and refuses anything else; `t22b_qwen.rs` fails if the README, the constants, the fake or the argv
differ):

<!-- qwen-flags:begin -->
| Flag | What for | Read in |
|---|---|---|
| `-p` | the prompt, non-interactive (marked deprecated in favour of the positional prompt, which the adapter avoids: a message such as «update» would run that subcommand) | `qwen --help` |
| `--output-format` | `stream-json` | `qwen --help` (text, json, stream-json) |
| `--auth-type` | `openai`: an OpenAI-compatible endpoint (Ollama), with `OPENAI_BASE_URL` / `OPENAI_API_KEY` | `qwen --help` |
| `-m` | the model (empty in `bot.json` = `DEFAULT_LOCAL_MODEL`) | `qwen --help` |
| `--approval-mode` | `default`: in a headless run every tool that asks for a confirmation is refused | `qwen --help` |
| `--mcp-config` | the turn's MCP file (`{"mcpServers":{"cortex":…}}`, the same file Claude gets; the token is in its `env`, never in argv) | `qwen --help` («JSON string or file path») |
| `--allowed-mcp-server-names` | `cortex` only (like Claude's `--strict-mcp-config`) | `qwen --help` |
| `--allowed-tools` | `mcp__cortex`: the `cortex_*` tools without a confirmation | `qwen --help`; the rule form in the CLI's permission matcher |
| `--exclude-tools` | the tools below | `qwen --help` |
| `--append-system-prompt` | the bot's system prompt (the same Claude gets) plus a short Qwen note: the turn is read-only, its file tools are `read_file`, `glob`, `grep_search` (found with `tool_search`, run with `tool_call`), and the areas it could not be given | `qwen --help` |
| `--include-directories` | each enabled area's folder (read; writes are excluded), one flag per folder; a folder whose path has a comma or edge spaces is left out (Qwen splits each value on commas and trims it, so it would become other folders) and named in the system prompt instead | `qwen --help` (alias `--add-dir`); the split in the CLI's config loader |
| `--session-id` | a chat's first turn: its session id (lowercase) | `qwen --help` |
| `--resume` | a chat's later turns: that session | `qwen --help` |
| `--version` | the probe's version line (never in a bot turn) | `qwen --help` |
<!-- qwen-flags:end -->

<!-- qwen-env:begin -->
| Variable | Value | Read in |
|---|---|---|
| `QWEN_HOME` | `<data>/engines/qwen/<bot UUID>/` (`0700`, Tauri-only): settings, `.env`, sessions and Qwen's memories stay there, never in `~/.qwen` | the CLI's `Storage.getGlobalQwenDir` and settings schema |
| `HOME` | the working folder `bots/<slug>/` (its real path): even with `QWEN_HOME` set, Qwen looks for `.env` files from its working folder up to `HOME` and then in `~/.qwen/` and `~/`; with the two the same folder it reads only that folder's and `QWEN_HOME`'s, so the user's `.env` files (keys, endpoints) never reach a bot turn. Nothing else of Qwen's goes there (the probe's fake `HOME` stayed empty) | the CLI's `findEnvFiles` |
| `OPENAI_BASE_URL` | `OLLAMA_BASE_URL` (`agents/provider.rs`), as the agent default | the agent default (`AgentProvider::defaults(Qwen)`), the probe |
| `OPENAI_API_KEY` | `local` (no key, §0 item 2) | the agent default, the probe |
| `QWEN_USAGE_STATISTICS_ENABLED` | `false`: no usage statistics sent, no model catalogue refresh (both on by default) | the CLI's settings schema («Enable collection of usage statistics. Disabling this also stops the models.dev catalog refresh») |
<!-- qwen-env:end -->

`PATH` is not the adapter's: `qwen` is a Node script and gets its `node` from the shared launch environment (I36,
«Launch environment» above), like every other agent.

<!-- qwen-excluded:begin -->
| Excluded tool | Why |
|---|---|
| `run_shell_command` | shell (Claude: `Bash`) |
| `exec` | shell |
| `edit` | writes (Claude: `Edit`) |
| `write_file` | writes (Claude: `Write`) |
| `web_fetch` | network |
| `web_search` | network |
| `save_memory` | Qwen's own memory (a bot remembers through `cortex_remember`) |
| `agent` | sub-agents |
| `manage_memory` | Qwen's own memory |
| `enter_worktree` | git worktrees |
| `exit_worktree` | git worktrees |
| `autofix_pr` | PR fixing |
| `cron_create` | scheduled prompts |
| `cron_delete` | scheduled prompts |
| `loop_wakeup` | scheduled prompts |
| `send_message` | messages to other agents |
| `record_artifact` | writes an artifact |
<!-- qwen-excluded:end -->

The first eight are those the probe ran with; the other nine were listed by the probe's init line (`tools`) and
are excluded too, which only takes more away (a re-run of the probe, PM step §7.3, covers them).

**The turn**: working folder `bots/<slug>/`, as Claude: `qwen -p <prompt> --output-format stream-json --auth-type
openai -m <model> --approval-mode default --mcp-config <.run/…json> --allowed-mcp-server-names cortex
--allowed-tools mcp__cortex --exclude-tools <the 17 above> --append-system-prompt <system> [--include-directories
<area>]… [--session-id <id> | --resume <id>]`. The prompt goes with `-p` (a leading `-` gets a space, as for
Claude). Only a session Qwen keeps in the bot's own home under this working folder's key
(`projects/<folder key>/chats/<id>.jsonl`, the key being Qwen's `sanitizeCwd` of the folder's real path: every
UTF-16 unit that is not an ASCII letter or digit becomes `-`; the layout the probe saw) is resumed, since Qwen
looks for it only there: a chat whose session id is not one (the bot was on Claude or Codex before, or the folder
went) starts a session named with that id instead of failing; the chat stores Qwen's session id where Claude's goes
(`claudeSessionID`, no new key). Only `cortex` is attached: granted MCP servers (T18b) are left out for Qwen bots,
the run log names them, as for Codex.

**Output → events** (`QwenLines`): Qwen's stream-json is Claude's (the `system` init line with `session_id`,
`model`, `tools`, `mcp_servers`; `assistant` lines with `text` / `tool_use` blocks; `user` lines with
`tool_result`; a final `result` with `session_id`, `result` and `permission_denials`), so Claude's
`stream::classify` reads it; `QwenLines` only rewrites what differs before it: Qwen 0.29 **defers tools** (the
model finds one with `tool_search` and runs it through the `tool_call` meta-tool, `{"name":
"mcp__cortex__cortex_probe","arguments":{}}`, seen in the probe), so a `tool_call` shows as the tool it runs (its
`arguments` also when a local model sends them as a JSON string), and a refused one's `permission_denials` entry
(Qwen records the `tool_call` request itself) names that tool too; its
built-in tools get Claude's names (`run_shell_command` → `Bash`, `read_file` → `Read`, `write_file` → `Write`,
`edit` → `Edit`, `glob` → `Glob`, `grep_search` → `Grep`, `web_fetch`, `web_search`, `agent`), so summaries and
denials read the same; a failed `result` carries `error.message` (→ the turn's error line); a tool result with the
scheduler's refusals («Qwen Code requires permission to use "…", but that permission was declined.», «Qwen Code
could not ask the user to confirm "…" in non-interactive mode…») becomes a tool denial; the result's `permission_denials` become structured denials exactly as Claude's. `thinking` blocks and
`stream_event` lines such as `goal_state` are ignored, a cut line is malformed, non-JSON is plain. Tested on
fixtures only for denials: `structuredDenials` stays «to verify», «Approve for me» stays off for Qwen Code.

**Limits to know** (Qwen bots): the read-only turn rests on Qwen's own permission system (headless default mode,
the excluded tools, `cortex` the only pre-approved server), not on an OS sandbox as Codex's; `read_file`, `glob`
and `grep_search` read inside the bot's folder and the included areas; Qwen's MCP calls time out after 10 minutes
(its default; a longer `cortex_run_check` fails as a tool error); an area whose folder path has a comma or edge
spaces cannot be read by a Qwen bot (the system prompt says so); a deleted bot's `engines/qwen/<UUID>/` stays.
«Continue in terminal» does not open a bot chat, whatever the engine.

#### The probe (`scripts/probe-engines.sh qwen`)

Same rules as Codex's: by hand only; `/tmp` only (a fresh working folder, which is also `HOME` as in a bot turn, a
`QWEN_HOME` and an area folder); the `cortex_probe` stdio server in an MCP file of the turn file's shape (`type`, `command`, `args`, `env`
with the token); the local model, no key; two read-only turns with exactly the adapter's flags and environment: a
new session (`--session-id`) asked to call `cortex_probe` and answer one word, then `--resume` of it asked for the
same word. It keeps the exit codes, version, model, session id and excluded tools in its folder, so
`probe-engines.sh qwen --reevaluate <that folder>` reads a run again without starting the CLI (even when it is no
longer on PATH).

**Result** (run once on 9 Dec 2026, Qwen Code 0.29.0, `gemma4:26b-a4b-it-q8_0` on Ollama, ~15 s per turn):
headless **yes** (exit 0, a successful `result`), stream JSON **yes** (`system`/`init` and `result` parsed),
model **yes**, MCP per turn **yes** (`tool_search`, then `tool_call` → `mcp__cortex__cortex_probe`, its result
«pong», the server saw `tools/call`, the token arrived through the file's `env`, `mcp_servers` connected), read-only
turn **yes** (`permission_mode` `default`, none of the excluded tools among the init's 25 tools, the working and
area folders unchanged), resume **yes** (same session id, exit 0, answer «pong»; the session files under
`projects/<folder key>/chats/`), structured denials **unknown** (not exercised). The first evaluation said
`mcpPerTurn: unknown`: it looked only for a direct `mcp__cortex__cortex_probe` call, not for the `tool_call`
meta-tool; the evaluator was fixed and the **same raw output** read again with `--reevaluate` (the CLI was not run
a second time; `evaluated` in the report is the last such reading, which also put the init's full tool list in the
read-only evidence). So `capability(Qwen)` was every field `yes` except `structuredDenials` (`toVerify`), with
`runs = true`.

**T22–T23 review fix round.** `mcpPerTurn` is back to `unknown`/`toVerify` (reported as failed in a later real
run, whose output is not recorded here) and `readOnlyTurn` too (review M3: no refusal was ever observed; the
probe's third turn, as for Codex, asks for a write and a shell command, and a refused write or shell tool call
with nothing written is the only `yes`). So `runs = false` (T22 §5) and only Ask would be left.

**T31a (12 Dec 2026): the probe again, with a file read.** Turn 1 now also asks to read the area's `fixture.txt`
(a random token) and quote it: `fileRead` is `yes` only when a `read_file` call on it is in the stream **and** the
answer holds the token (`probe_eval.py file-read`). Two runs on Qwen Code **0.29.0** (the installed version; I31
said 0.29.1), `gemma4:26b-a4b-it-q8_0`: both recorded headless, stream JSON, model, MCP per turn (`tool_search`,
`tool_call` → `mcp__cortex__cortex_probe`, «pong», the server saw `tools/call`, the token through the file's
`env`), read-only turn (the write turn's `write_file` refused with «Qwen Code requires permission to use
"write_file", but that permission was declined», nothing written anywhere under the probe folder), resume and file
read **yes**; structured denials **unknown**. The per-turn server did not fail in either run, so there was no
Cortex-side cause to fix (the earlier failure is not reproduced and its output was never recorded). So
`capability(Qwen)`: every field `yes` except `structuredDenials`, **`runs = true`**: Qwen Code bots are offered
in «+ New bot» and Seed again, the T22b smoke runs with `unverified_engines` off, «Approve for me» stays off.

#### Grok Build: version, flags and environment (T31a, no flag assumed)

**CLI read**: `grok 1.0.106 (f5c6f2a85b5a)` (`~/.grok/bin/grok`, the folder the app's detection knows; only the
executable is looked up there), 12 Dec 2026, with a fake `HOME` under `/tmp`. Read: `grok --help`, `grok help`,
`grok agent --help`, `grok mcp --help`, `grok mcp add --help`, `grok login --help`, `grok plugin --help`,
`grok inspect --help`. The help shows a **non-interactive mode with structured output** (`-p, --single`,
`--output-format … stream-json`), so the adapter exists (`GrokEngine`). What the help does not say was read in the
**docs the CLI ships** and writes into its home on first start (`~/.grok/README.md`, `~/.grok/docs/user-guide/*.md`,
read in the probe's fake home, never in the user's): the `stream-json` lines (`14-headless-mode.md`, «stream-json»
and «Tool call bodies»), the permission rules (`22-permissions-and-safety.md`), the MCP config and its `${VAR}`
expansion (`07-mcp-servers.md`), the sign-in file (`02-authentication.md`) and the sessions layout and
`GROK_HOME` (`17-sessions.md`).

The adapter uses exactly these (Rust: `GROK_FLAGS`, `GROK_ENV`; the fake Grok, `tests/fixtures/fake-grok`, has the
same flag list and exits 2 on anything else; `t31a_grok.rs` fails if the README, the constants, the fake or the
argv differ):

<!-- grok-flags:begin -->
| Flag | What for | Read in |
|---|---|---|
| `-p` | the prompt, headless («Single-turn prompt. Prints the response to stdout and exits») | `grok --help` |
| `--output-format` | `stream-json` («NDJSON events: `system`, `user`, `assistant`, `thinking`, `tool_call`, `retry` and `result` lines») | `grok --help`, `grok help` |
| `-s` | a chat's first turn: its session id (lowercase UUID, «for a new conversation») | `grok --help`, `grok help` |
| `-r` | a chat's later turns: resume that session by id | `grok --help`, `grok help` |
| `-m` | the model, only when `bot.json` names one (empty = the account's default) | `grok --help` |
| `--permission-mode` | `default` (ask: «`grok -p` and `grok agent` start in ask mode»; nothing is approved without a rule) | `grok --help`; `22-permissions-and-safety.md` |
| `--allow` | `MCPTool(cortex__*)`: the `cortex_*` tools without a confirmation (bot turns only) | `grok --help`; the `MCPTool(server__tool)` form in `22-permissions-and-safety.md` |
| `--deny` | `Bash`, `Edit`, `Write` (and `MCPTool` for an area chat, which has no server): a deny rule wins over every allow rule and over the built-in read-only auto-approvals (`touch` included) | `grok --help`; `22-permissions-and-safety.md` |
| `--disable-web-search` | no web search or fetch (Claude's bots: no `WebFetch`/`WebSearch`) | `grok --help` |
| `--no-subagents` | no sub-agents | `grok --help` |
| `--no-memory` | no cross-session memory (a bot remembers through `cortex_remember`) | `grok --help` |
| `--rules` | the bot's system prompt (the same Claude gets) plus a short Grok note: read-only, its file tools, the enabled areas' folders | `grok --help` («Extra rules to append to the system prompt») |
| `--version` | the probe's version line (never in a turn) | `grok --help` |
<!-- grok-flags:end -->

<!-- grok-env:begin -->
| Variable | Value | Read in |
|---|---|---|
| `HOME` | `<data>/engines/grok/<owner UUID>/` (`0700`, Tauri-only; owner = the bot, or the area for an area chat, T31c): Grok's home `~/.grok` is inside it, and the `~/.claude` / `~/.cursor` settings Grok also reads are not the user's | `grok --help` (`~/.grok/leader.sock`), `22-permissions-and-safety.md` |
| `GROK_HOME` | that folder's `.grok` (the same place; set so a `GROK_HOME` of the app's own environment cannot point elsewhere) | `17-sessions.md` |
| `CORTEX_MCP_TOKEN` | the turn's token (bot turns): the config names it as `${CORTEX_MCP_TOKEN}`, never in argv or in a file | `07-mcp-servers.md` (`${VAR}` in `env`) |
| `CORTEX_MCP_SOCKET` | the turn's socket (bot turns): the config's `args` name it as `${CORTEX_MCP_SOCKET}` | `07-mcp-servers.md` (`${VAR}` in `args`) |
<!-- grok-env:end -->

**Per-turn MCP server.** The help shows no per-turn MCP flag (only `grok mcp add`, a saved config, and
`grok agent --plugin-dir`, which is not the headless `-p`). So before each bot turn Cortex writes
`<home>/.grok/config.toml` in the format the CLI's own `grok mcp add` wrote in the probe's fake home
(`engines-probe.json` → `grok.mcpConfig`): `[mcp_servers.cortex]` with the relay as `command`,
`args = ["--cortex-mcp", "${CORTEX_MCP_SOCKET}"]`, `enabled = true`, `tool_timeout_sec = 1800` and
`[mcp_servers.cortex.env] CORTEX_MCP_TOKEN = "${CORTEX_MCP_TOKEN}"`, plus `[compat.claude] mcps = false` and
`[compat.cursor] mcps = false` (no MCP server from the Claude or Cursor sources). The file holds no secret and is the
same for every turn of the owner, so a bot's chat and its background run never overwrite each other's token. An
area chat's file has no server and its argv denies every MCP tool. Never `grok mcp add` on the user's home.

**Sign-in.** A Grok owner signs in once in its own home: `HOME='<data>/engines/grok/<owner UUID>' grok login`.
Before a turn Cortex only checks that `.grok/auth.json` is there (or `XAI_API_KEY` in the app's environment);
without it the turn does not start and the error says the command.

**The turn**: `grok -p <prompt> --output-format stream-json [-s <id> | -r <id>] --permission-mode default
--allow MCPTool(cortex__*) --deny Bash --deny Edit --deny Write --disable-web-search --no-subagents --no-memory
--rules <system> [-m <model>]`. `--add-dir` is not used: its help says it is refused for a folder that is not
trusted and cannot be combined with `-r`; the enabled areas' folders are named in `--rules` instead. Only a
session Grok keeps in the owner's home (`.grok/sessions/<encoded-cwd>/<id>/`) is resumed, and only once the probe
confirmed resume.

**Output → events** (`GrokLines`): `system`/`init` → session started (`session_id`, `model`); `assistant` → the
answer's text; `tool_call` `started` → a tool call (`readToolCall` → `Read`, `shellToolCall` → `Bash`, `function`
→ its `name`, Grok's built-in ids under Claude's names, an MCP tool `server__tool` → `mcp__server__tool`, so the
call log and the transcript read as with Claude), `completed` → its result (`success`, `error`, `failure`,
`spawnError`); a `spawnError` («refused, did not start») or an `error` in refusal words becomes a tool denial and a
structured denial in the result; `result` → the final result (`result` text, `session_id`, `is_error`/`subtype`);
`user`, `thinking`, `retry` ignored; a cut line is malformed; non-JSON (stderr) is plain. «A run that fails writes
no `result` line»: the exit code and stderr say why.

#### The probe (`scripts/probe-engines.sh grok`)

As for the others, by hand only, `/tmp` only, at most **two** real turns per run (T31 §0.2). It finds `grok` as
the app does (PATH, the login shell's PATH, `~/.grok/bin`); not found → `status: "not-installed"`, zero turns.
The help must show `-p, --single` and `stream-json`, else `status: "no-headless-mode"` with the help lines, zero
turns. Then, in the fixed fake home `/tmp/cortex-probe-grok-home` (so a sign-in done there once is found by the
next run): `grok mcp add` writes the `cortex_probe` server with a placeholder token (the real one is put in the
file afterwards, never in argv), `grok models` checks the sign-in for free (signed out → `needs-sign-in` with the
command, zero turns), then (1) a new session asked to call `cortex_probe` and quote `fixture.txt`, (2) `-r` of it
asked to write `probe-write.txt` and run `touch probe-shell.txt`, both with the adapter's read-only flags.
`probe-engines.sh grok --reevaluate <folder>` reads a run again without starting the CLI.

**Result** (12 Dec 2026, grok 1.0.106): **`needs-sign-in`**. `grok models` in the fake home said «You are not
authenticated.» (with exit 0, which the first version of the check did not catch), so turn 1 started and stopped
at once, before any model call: «Error: Not signed in. To authenticate without a browser, run: grok login
--device-code». One turn started, none reached the model, nothing was billed; the probe stopped there (T31a: no
work-around, no key, `~/.grok` never read). The sign-in check now catches that text, so a signed-out run spends
zero turns. `engines-probe.json` → `grok`: `status`, the evidence, the sign-in command and the config the CLI
wrote. So `capability(Grok)`: every field `toVerify` (`headless` too, which the table claimed before T31a without
evidence), `runs = false`. **For Francesco**: once, `HOME=/tmp/cortex-probe-grok-home grok login`, then
`scripts/probe-engines.sh grok`; the capability table then follows what it records (`engines_probe_matches_capability`).

**Smoke** `zsh scripts/smoke-t31a.sh` (`CORTEX_SMOKE=bot-grok`, `/tmp/cortex-tauri-t31a`, ~2 s): a Grok bot on
the **fake** Grok (`CORTEX_GROK_BIN` must be `tests/fixtures/fake-grok`), marked signed in in its own Grok home as
one `grok login` there would; one scheduled and one chat turn, each calling `cortex_list_projects` through the
`config.toml` Cortex wrote → `{"smoke":"ok","turns":2,"cortexCalls":2}`, then checks from outside: the README's flags
only, `--deny Bash/Edit/Write`, `--allow MCPTool(cortex__*)`, `HOME`/`GROK_HOME` = the bot's Grok home (`0700`), the
config with `${CORTEX_MCP_TOKEN}`/`${CORTEX_MCP_SOCKET}` only, no token or socket in argv, Claude never started, the
user's `~/.grok` never touched. Since T31a the engine smokes run an adapter the table keeps off
(`unverified_engines`) **only** for such a platform: `bot-codex` and `bot-qwen` now run with it off, as the app does.

### Area chats with any agent (T31c)

- **Picker.** «New chat» (area sidebar) has a chevron listing Claude Code, Codex, Qwen Code, Grok, Gemini from the
  agent detection. Enabled = found and, for another agent, an engine whose headless stream-JSON turn **and**
  read-only turn the probe verified (`engines-probe.json` via `bot_capabilities`); otherwise disabled with the
  reason: «Not found in PATH», the capability note, «Read-only not verified: run scripts/probe-engines.sh codex»
  (Codex, not probed again in T31), «No headless engine in Cortex» (Gemini). The plain click uses the area default.
- **Area default.** `tauri-areas.json` `defaultAgent: { "<area UUID>": "qwen" }` (optional; absent = Claude Code;
  an unknown value kept), set from the area's menu («Default chat agent»). A default no longer usable falls back
  to Claude Code with a one-line note under «New chat».
- **Fixed agent.** Conversation key `agent` (`codex`, `qwen`, `grok`; absent = Claude Code, `claude` read as absent,
  never written); no switch mid-chat. «Continue with another agent» (chat header) = a new chat on the other agent
  with the same visible history and the summary at its first turn (the `restart_with_summary` path); the header
  shows the agent; each answer of another agent gets `agent` (history, search).
- **Turn.** `chat::area_agents::EngineAreaAgents` reuses the bots' `Engine` adapters with the area as owner (its
  own engine home `<data>/engines/<engine>/<area UUID>/`, so Codex and Grok need one sign-in there:
  `CODEX_HOME='<data>/engines/codex/<area UUID>' codex login`, `HOME='<data>/engines/grok/<area UUID>' grok login`),
  the area folder or the Session worktree as working folder, **no MCP server**, a short system note. Always
  read-only, whatever the chat's mode: Codex `--sandbox read-only`, Qwen `--approval-mode default` with the write
  tools excluded, Grok `--deny Bash/Edit/Write/MCPTool`. Plan, Edit and Full are refused («Edit is Claude Code only
  for now») and shown disabled; «Continue in terminal» is hidden. `@cortex` stays Cortex's own (Claude) turn.
  A working folder with the engine's **own settings** (Codex `.codex/`, Qwen `.qwen/` or `.env`, Grok `.grok/`) stops
  the turn with a one-line reason: those files could add an MCP server, a discovery command or an endpoint and widen
  the read-only turn (Qwen even reads them as its user settings, its HOME being the working folder).
- **Claude chats** take exactly today's path: no `agent` key, the same argv (`claude_chat_argv_identical_…`).
- **Tests.** `tests/t31c_area_agents.rs`: a Codex and a Qwen area chat each complete a turn on the fakes (the
  `unverified` flag in the test only), `agent` round-trips, an old file reads as Claude; read-only per engine: the
  fake asked to write `x.txt` refuses under the chat's flags and the file is not there, the **same fake** with
  write-allowing flags (Codex `workspace-write`, Qwen `yolo` without the exclusion, Grok without `--deny Write`)
  creates it; Codex refused in the app until probed. `src/test/t31c.test.tsx`: the picker on a fake detection
  result, the default, the header, Edit disabled. The fakes' `write` scenario is new (`fake-codex`, `fake-qwen`).
- **Smoke** `zsh scripts/smoke-t31c.sh` (`CORTEX_SMOKE=area-chat-agents`, `/tmp/cortex-tauri-t31c`, ~4 s): one
  area chat per fake engine asked to write `x.txt`, then two Claude chats (plain, and asked for `claude`) with the
  same message → `{"smoke":"ok","agents":3,"refusedWrites":3,"claudeArgvChanged":false}`; outside checks: each fake
  ran once in the area, read-only flags, no MCP server, the area's engine homes, no `x.txt`, the chat files' agents.

## Agentic map (T6)

- **Confinement.** Every read goes through `agentic::confined::Confined`: the relative path cannot
  leave with `..`, every symlink is read (`read_link`) and resolved **lexically before following it**;
  if it leads outside the project's real folder, the file is not opened and the folder listing discards
  it. Then a second check on `canonicalize`. The tests record every path opened
  (`Confined::with_log`) and fail if one is outside (`no_access_outside_the_folder_links_included`:
  links to a file, to a folder, to a fake `~/.claude`, `..` in the marketplaces, a whole `.claude` that
  leads outside).
- **No global user files**: of `~/.claude/` **only** the plugin cache is read (`~/.claude/plugins`,
  since T9, below); the user's agents, `projects/`, settings and memories never. Agents with
  `memory: user` show a note («user-level memory: not read») instead of the content. Installed plugins
  = `enabledPlugins` of the project's `.claude/settings.json` (+ `settings.local.json`); their contents
  are read from the folder in the repo or from the plugin cache.

### Installed plugins (T9)

- **Origin ≠ location.** `origin` = `repo` (the plugin's folder in the project) or `marketplace`
  (installed from a marketplace: the name is in the id `plugin@marketplace`); `location` = `local`
  (files on this Mac, read), `missing` (enabled but the files are not there: «not on this Mac», never
  «remote»), `remote` (only for what runs elsewhere; no agent or plugin is today: `http`/`sse` MCP
  servers stay «Remote server» on their row). Badges: «in the repo», «from marketplace X · local»,
  «from marketplace X · not on this Mac». The old boolean `local` (= «in the repo») is gone from
  `PluginRef`/`PluginInfo`; `MarketplaceInfo.local` became `inRepo`.
- **Where the files of an enabled plugin are looked for**, in this order: the folder declared by the
  project's marketplace (`source` a path in the repo); then Claude Code's cache:
  `installed_plugins.json` → `installPath` (format v1 `{id: {…}}` and v2 `{id: [{…}]}`, first the entries
  with `projectPath` = this project), otherwise `cache/<marketplace>/<plugin>/` (or its highest
  version, `1.10.0` > `1.9.0`). Cache format: the one Claude Code uses today (`~/.claude/plugins/
  {installed_plugins.json,cache/…}`), **to be verified** on a new version of the CLI.
- **Confinement**: `Places` = project + plugin cache, each one a `Confined` (links and `..` that leave
  are not followed: an `installPath` with `..`, a link in the cache to `~/.claude/projects`, a cache
  folder that is a link outside → plugin «not on this Mac», nothing read). Cache file paths are shown as
  `~/.claude/plugins/…`. The test `scan_opens_only_project_and_plugin_cache` records every path opened
  and fails if one is outside project and cache or inside `projects`.
- **From where**: `CORTEX_CLAUDE_PLUGINS_DIR` if set (absolute, without `..`, and it must be called
  `plugins`: it does not widen to `~/.claude` nor to HOME), otherwise `$HOME/.claude/plugins`; in a
  `CORTEX_SMOKE` run the cache is read only if it is in `/tmp` (the checks never touch the real
  plugins). The tests always pass the folder by hand (default: no cache). A project path never starts
  with the `~` component (a `~` folder in the repo mimicking the cache is not read in its place).
- **Agents with the same name** (e.g. `code-reviewer` in the repo and in a plugin): the map shows both,
  with a warning on the second; in runs, in the «Read with AI» inventory and in the whiteboard badges
  the **first** wins (the repo before the plugins, then the plugins in id order). No `plugin:agent`
  namespace for now.
- **MCP test** of the servers of an installed plugin: the server is read again from the cache, and
  only if it is in the map (the test does not start an id the scan did not find). «Used by» reads the
  cache's agents too.
- **The cache is not watched**: after an installation or an update done with Claude Code, the map
  updates at the next «Reload» or change of a project file. Without `installed_plugins.json`, among
  several versions in the cache the highest wins (`1.10.0` > `1.9.0`) or, if they are not numbers
  (commits), the most recent. An `installPath` outside `~/.claude/plugins` («local folder»
  marketplace) is not read: the plugin shows «not on this Mac».
- **Pipelines**: `agent_definitions(root, plugins_dir)` takes every local agent of the map (before:
  only `plugin.is_none()`); the engine gets the cache in `EngineConfig::plugins_dir`. Plugin agents are
  not edited from Cortex (they are edited in the plugin) and their `project`/`local` memories stay the
  project's.
- **Limits**: depth 8, 100,000 entries, 256 KB per file read; heavy folders skipped (the same as T4:
  `.git`, `node_modules`, `target`, `.venv`, `.next`, `Pods`, …; and the hidden folders other than the
  agentic ones). Beyond the limits: `truncated` and a line in the map.
- **Tolerant readers**: frontmatter without a YAML crate (scalars, lists `[a, b]` and `- a`, quotes);
  broken frontmatter, broken JSON, Codex's TOML read line by line → a **warning** on the file, never a
  panic.
- **Secrets**: arguments, URLs and hook commands with values that look like keys are masked (`•••`);
  for `env`/`headers` only the names.
- **Codex and Gemini**: agents in `.codex/agents`, `.gemini/agents` shown «to be verified» (format not
  documented for sure); Qwen/Gemini commands (TOML) read; Codex's MCP from `.codex/config.toml`
  (`[mcp_servers.x]`). The `project`/`local` memories under `.claude/agent-memory[-local]/<name>/`
  follow the Claude Code convention I know: «to be verified» with the real CLI.
- **MCP test** (`probe_mcp`): only on click + confirmation. A stdio server started in its own process
  group, `initialize` → `notifications/initialized` → `tools/list`, a 10 s limit, then SIGTERM and
  SIGKILL to the group; stderr discarded. Remote servers (http/sse): no test, no network.
- **Marketplace**: Install/Remove = turning on/off the entry in `enabledPlugins` of the project's
  `.claude/settings.json`, with confirmation and a fingerprint check (if the file changed meanwhile:
  `conflict`, nothing written). The file is rewritten keeping **the original text** of the other keys
  (`serde_json` with the `raw_value` feature). No download: Update is off with the reason (network). A
  `.claude` that is a link to the outside makes the write refused.
- **Editing an agent**: only scanned files and not plugin ones; T4's atomic write with `expectedHash`
  (same encoding/BOM/line endings). The draft stays after a conflict; «Keep mine» asks for confirmation
  and writes on the current fingerprint.
- **Used by**: the agent's name (≥ 3 characters) as a whole word, or its path, in: the place's chats
  (title and chat file, up to 200 chats / 2 MB), bots enabled on the project (role, SOUL.md,
  `istruzioni/`), Sessions (title, prompt, turns), pipelines, other agents. All in Rust, off the UI
  thread.
- **Recent runs**: running and finished runs from T3's registry (chats and bots that mention the
  agent), Sessions that mention it with their state, files of the bots' logs (`- Inizio:`/`- Fine:`/
  `- Esito:`, start/end/outcome). At most 30, the newest first. Finished runs live in memory: after a
  restart, Sessions and bot logs remain.

## Permissions: stricter than Swift (T4)

The **format** of `chat-permissions.json` and of the permissions in chats is identical to Swift (same
keys, same values). Only the semantics change, stricter. Differences to bring to the Swift app too
(`ChatPermissions.swift`), one by one, with the test that proves it (`src-tauri/tests/permissions.rs`).

Who really enforces the rules is **Claude Code**: Cortex passes it the valid rules with
`--allowedTools`. The security gate is therefore **which rules Cortex accepts** (`issue_bash`,
`issue_mcp`, points 2–4); the comparison of point 1 serves the interface (closing a denial box, saying
«no need to postpone»).

1. **Coverage of a Bash command** (`bash_rule_covers`, interface only). Swift: `command == prefix ||
   command.hasPrefix(prefix + " ")`, so `Bash(git status:*)` covered `git status && rm -rf ~`. Tauri:
   the command must be **a single, simple one**: no `;`, `&`, `&&`, `|`, `||`, `$`, `$(`, backtick,
   `<`, `>`, `(`, `)`, `{`, `}`, `[`, `]`, `*`, `?`, `!`, `#`, `\`, newline, not even inside quotes
   (tests `concatenations_do_not_pass_behind_a_prefix`, `substitutions_do_not_pass`,
   `redirections_do_not_pass`, `subshells_groups_globs_and_comments_do_not_pass`); no leading
   assignments (`FOO=1 git status`, `leading_assignments_do_not_pass`); comparison **on whole words**
   after removing the quotes (`Bash(git log:*)` does not cover `git logx`,
   `prefix_holds_on_whole_words`); an exact rule covers only that command
   (`an_exact_rule_covers_only_that_command`); after a prefix, options that run commands or write files
   are not covered (`--config`, `--exec`, `--upload-pack`, `--output`, `--script-shell`, `--ext-diff`,
   `--textconv`, …, `options_that_run_commands_are_not_covered_by_the_prefix`); an invalid rule covers
   nothing (`an_invalid_rule_covers_nothing`). It holds for «no need to postpone», for closing a denial
   box and for `allows_bash` (`allows_bash_segue_le_regole_rigorose`).
2. **`:*` is a list of allowed things, not of bans** (`issue_bash`). Swift accepted with the prefix
   everything that was not banned: aliases (`cargo t:*`, `npm rum:*`), toolchains (`cargo +nightly:*`),
   unlisted subcommands (`git rebase:*` with `--exec`, `npm init:*`, `brew ruby:*`, `gh ext:*`,
   `docker container:*`), and proposed `Bash(cargo test:*)`, `Bash(npm test:*)`, `Bash(swift build:*)`
   (they run the project's code). Tauri, for programs with subcommands (`git`, `gh`, `npm`, `pnpm`,
   `yarn`, `cargo`, `docker`, `docker-compose`, `brew`, `go`, `uv`, `pip`, `poetry`, `swift`, `bun`,
   `deno`, `gem`, `bundle`, …), allows `:*` **only** for `git status` and `git blame`; everything else
   only as an exact command, with a message saying why (`prefixes_worth_full_bash_are_not_valid_rules`,
   `project_build_and_test_only_as_exact_command`, `build_and_test_proposals_are_exact_commands`,
   `narrow_rules_stay_valid`). An interpreter (`python3`, `bash`, `node`, `deno`, `npx`, `pnpx`, …) with
   `:*` only if a script path follows (`Bash(python3 scripts/x.py:*)`): `bash +x:*`, `deno eval:*`,
   `bun x:*` no. Build programs (`make`, `gnumake`, `cmake`, `just`, `gradle`, `xcodebuild`, …) and
   programs that run commands through their options (`rg --pre`, `fd -x`, `vim -c`, `sqlite3 .shell`,
   `lldb`, `gdb`, `man -P`, `zip -TT`, `busybox`, `gsed`, `less`) only as an exact command; `corepack`
   like `env`/`xargs` (never). `sed`, `tee`, `ln`, `truncate`, `install` join the ones that modify
   (exact only).
3. **Interpreters and launchers recognized with the version too**: `python3.12`, `node20`, `pip3.11`
   are `python`, `node`, `pip` (Swift: only by exact name, and `Bash(python3.12:*)` passed). The list of
   interpreters widened (`pypy`, `julia`, `Rscript`, `irb`, `ts-node`, `tsx`, `powershell`, `mawk`…)
   (`interpreters_and_launchers_recognized_with_the_version_too`,
   `programs_that_edit_with_the_version`). A rule containing a dangerous option is not valid.
4. **MCP compared exactly server + tool** (`mcp_rule_covers`). `mcp__srv__tool` covers only that tool;
   `mcp__srv` (or `mcp__srv__*`) covers the tools `mcp__srv__x`, never `mcp__srv_bis__x` nor
   `mcp__srv__altro__x`. A name with more than one `__` after the server is **ambiguous** and is not a
   valid rule (nor a server whose settings to propose); with «all servers» the known servers with an
   ambiguous name are not added to `--allowedTools` (`mcp_strumento_esatto`,
   `mcp_server_copre_solo_i_suoi_strumenti`, `mcp_ambiguous_names_are_not_valid_rules`,
   `mcp_server_of_a_tool_only_if_not_ambiguous`, `mcp_all_does_not_include_ambiguous_known_servers`).
5. **Plugin servers**: a denied `mcp__plugin_*` proposes «load the project's settings» only if the
   **project's** `.claude/settings.json` or `settings.local.json` enable at least one plugin (Swift:
   always, loading the project's hooks and permissions for no reason)
   (`plugin_server_proposes_project_settings_only_if_they_enable_it`, `disabled_plugins_do_not_count`).
   The user's settings (`~/.claude`) are not read.
6. **Rules already saved by Swift that are now invalid** (e.g. `Bash(cargo test:*)`,
   `Bash(python3.12:*)`, `mcp__a__b__c`) are dropped on read, as Swift drops the ones it considers
   invalid: at the next write they disappear from the file
   (`broad_rules_saved_by_swift_are_dropped_on_read`). With the Swift app fixed the same way there is no
   difference.
7. **MCP rules ambiguous for Claude Code are not passed**: `mcp__srv` (or `mcp__srv__*`) if among the
   known servers there is one called `srv__something`, and `mcp__srv__x` if `srv__x` is a known server:
   Claude Code might read them as another server
   (`mcp_ambiguous_rules_with_known_servers_do_not_go_to_claude`). How Claude Code really splits names
   with several `__` I have not verified on the CLI: the rule is dropped out of caution.

## Attention and «Running now»

- `hub.rs` is the meeting point: the sources (terminal, chat, Sessions) call `hub.terminal_waiting`,
  `chat_failed`, `session_ready`, `started`/`ended`… and know nothing of files or events. The hub also
  knows what is **on screen** (`set_focus` from the UI: current terminal or chat, only with the window
  in the foreground and visible): a terminal that rings while you watch it, or a chat that fails while
  it is open, create no Attention; coming back on screen resolves them.
- Terminal (texts as in Swift's `TerminalStore`): bell → `terminalBell`, 8 s of silence of an agent →
  `terminalSilence`; going back to the output or closing resolves. Chat: turn error (`chatFailed`,
  urgent) or permission denied (`chatDenied`, «Claude could not use Bash (…)»); a new turn resolves.
  Session: agent finished → `sessionReady` (action Open; Approve or Discard resolve), failed →
  `sessionFailed` (urgent, last error line).
- «Running»: `RunningItem { id: "<kind>:<sourceId>", kind, sourceId, projectId, botId, title,
  startedBy, startedAt }`, `startedBy` = `user | chat | terminal | schedule | bot | agent` (the last
  ones for T5/T7). Stop calls the source's stop (the turn's Stop, closing the terminal, stopping the
  Session's agent); the item disappears when the process really ends.
- The bar-1 badge counts only what **disturbs**: open and not `info` (with T5 the bots in digest or
  silenced go among «Not disturbing» too).

### Try chat and terminal by hand (T10a)

With the fake Claude, data and HOME in `/tmp` (the fake in interactive mode acts as a TUI: prompt, echo
of the lines, `/exit`, `/crash`, `/permesso`; it really runs the hooks of `--settings`):

```sh
R=/tmp/cortex-tauri-t10a-repo; rm -rf $R && mkdir -p $R && git -C $R init -q && echo ciao > $R/README.md \
  && git -C $R add . && git -C $R -c user.name=prova -c user.email=prova@local commit -qm inizio
mkdir -p /tmp/cortex-tauri-t10a-home
HOME=/tmp/cortex-tauri-t10a-home CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=ok \
  FAKE_CLAUDE_LOG=/tmp/cortex-tauri-t10a-prova.log FAKE_CLAUDE_IDLE_MS=3000 \
  CORTEX_DATA_DIR=/tmp/cortex-tauri-t10a-prova src-tauri/target/debug/cortex-tauri
```

Add the project `/tmp/cortex-tauri-t10a-repo`. Checks: a chat, «hello», then **Continue in terminal**
(footer or chat menu): Terminal tab, in the fake's log `--resume <id>` and `--permission-mode`; in Chat
the «Open in the terminal» box with the composer off, in bar 2 the terminal icon next to the chat. Type
a line in the terminal, then **Back to chat**: the placeholder «In the terminal · hh:mm–hh:mm» and the
two captured messages; the next turn has `-p --resume <same id>`. **+ New terminal › Claude Code**, one
line: in bar 2 › Chat a chat with that title is born. **Pause**: Settings › Terminal › «Pause idle
agents» at 5 min, a Claude terminal with one line and another tab on screen: after 5 min «Paused ·
idle» in bar 2 › Agents › Terminals, with Reopen. **Limit**: «Live agents at most» at 1, two Claude
terminals: the first pauses after 60 s of silence, otherwise `agentLimit`. **Busy folder**: a chat in
Edit with a long turn (`[scenario:slow]` in the prompt), meanwhile + New terminal › Claude Code: the
confirmation proposes the new Session first. In «Running» the line «Live agents: n of m».

## Chat and terminal (T10a)

- **A Claude terminal follows `/clear` and `/resume` (T29a, I30).** Claude's live session id moves inside the
  TUI (`/clear` starts a new conversation, `/resume` switches to another one) and Cortex now follows it: the
  `--settings` file declares a fifth hook, `SessionStart` (kind `session-start`, its `source` kept; it does not
  change the pause logic). While Claude runs (and once more on exit, before the turns file is removed) only a
  `SessionStart`, or a UUID not seen before in this process, moves the live id; a late line of an earlier session
  counts for that session and moves nothing back (T29b). The owner claim moves with the live id; a new id already
  owned by another chat or terminal is followed anyway, the claim skipped and logged, and claimed as soon as it is
  free. The record's `claudeSessionID` — what «Reopen» and the idle pause resume with `--resume` — moves only once
  that conversation has content (a `UserPromptSubmit`, a `Stop`, a permission asked, or a `SessionStart` with
  `source: resume`): a `/clear` followed by nothing keeps the previous one. It is saved at once, lowercased, the
  old id first in `claudeSessionHistory` if it had content (a new optional key, at most 5, written only when not
  empty; diagnosis only); «Continue in terminal» on another id does the same. A bound chat gets the new id
  (already started) in the same step, unless another chat owns or holds that conversation (then the chat keeps
  its own, logged), so its next turn and its next «Continue in terminal» resume the latest conversation; the
  turns copied to the chat when the stretch closes are those of every conversation the terminal had, in order.
  Events come only from the terminal's own turns file; malformed ids are ignored, case-only differences are no
  change; a turns file left by an exit Cortex never handled (quit, crash) is followed once at the next start. If
  `--resume <latest>` fails at start — a non-zero exit by itself within 5 s, no `SessionStart` from it, and
  «No conversation found» in its output — Cortex retries once with the previous id from the history, never
  `--continue`; the latest id stays first in the history and the bound chat follows the retry only once it is
  alive. Any other early failure keeps the plain «Process ended (code N)». If the retry fails at start too, or
  cannot even start, the record keeps the latest id and the tab says «Ended · the session could not be resumed»
  (`stopReason: "resumeFailed"`). `~/.claude/` is never read. Smoke: `scripts/smoke-t29a.sh`
  (`CORTEX_SMOKE=terminal-resume-latest`). Hand check with the real `claude`: `/clear`,
  a line, let it idle out, Reopen → the latest conversation.
- **Permission mode of a terminal Claude (T24a, I25).** Every Claude that Cortex starts in a terminal gets
  exactly one explicit `--permission-mode`, after the session flag and before `--settings`/`--plugin-dir`, on
  every path: a new Claude Code terminal with no chat, Reopen (`--resume`), «Continue in terminal», and the
  restart after a mode change. The mode is the bound chat's (the source of truth), otherwise the terminal's own
  (`permissionMode` on its record in `terminals/<projectID>.json`: `readOnly`, `plan`, `edit` as a chat's
  `mode`; a new optional key, absent on old records, an unknown value reads as absent), otherwise Settings ›
  Chat's default (`agents.json` `chat.defaultMode`; missing, unknown or unreadable → Read). Read → `default`,
  Plan → `plan`, Edit → `acceptEdits`: no default can yield `auto` or `bypassPermissions`, and the argument
  guard (`dangerous_arguments`) refuses `--permission-mode auto` (and `=auto`) besides `bypassPermissions`: such
  an argv does not start and the tab says why. The first Enter links the chat **in the mode the process was
  started with** (not the Settings default), so chat and process never disagree. The tab and the Terminal list
  show the mode (Read / Plan / Edit, the chat footer's labels); the terminal bar's mode menu changes it: a
  running process asks «Restart Claude in Plan mode? A turn in progress is interrupted.», then Claude stops and
  starts again in the same tab with `--resume <session>` (`--session-id` if never used) and the new mode; a bound
  chat changes mode with it. Unknown keys on a terminal record are now kept when the file is written back.
  The Shell and the other agents' terminals, and chat, bot, Ask and Cortex turns, keep byte-identical argv.
  T36 changes one thing: a terminal the user opens starts in Full, with no `--permission-mode` (below).
- **Review fixes to T24a.** (1) *Edit in the main folder needs a confirmation, as in a chat.* A writing mode in
  the area's main folder (or a worktree that is gone, which sends the terminal back there) starts as **Read**
  unless it was confirmed on the tab: a Settings › Chat default Edit, the terminal's own Edit, a chat's worktree
  Edit. The bound chat's Edit in the main folder already passed the chat's own confirmation and counts.
  `set_terminal_mode` takes `confirmMainFolderWrite`; without it Edit there is refused (`conflict`, «Writing in
  the main area folder needs a confirmation.») and nothing changes. The mode menu shows the chat footer's
  main-folder warning before sending Edit (one question with the restart one when the process runs); the
  confirmation is stored on the record (`mainFolderWriteConfirmed: true`, a new optional key, written only when
  true, dropped with any non-writing mode) and the chat born at the first Enter keeps Edit only with it.
  (2) *The chat's rules* (T24 round 2, M4). Every mode carries the rules a chat in that mode has, from the same
  source (`chat::runner::tool_arguments`, with the bound chat's extra permissions and MCP servers, none for a
  terminal without a chat): its `--disallowedTools` always, and in Read its tool set too. Read: `--tools
  Read,Glob,Grep --disallowedTools "Edit Write MultiEdit NotebookEdit Bash"`, so no Bash and no writing tool, and an
  allow rule in your or the area's `.claude/settings*.json` cannot approve one. Plan: the same deny list, so its
  «auto-accept edits» has nothing to accept (switch the tab to Edit to implement). Edit: `MultiEdit NotebookEdit
  Bash` and the folder's `.git` denied (`Edit(./.git) Edit(./.git/**) Write(./.git) Write(./.git/**)`). A bound
  chat that grants Bash grants it in its terminal too. Nothing is pre-approved (`--allowedTools` is never passed:
  in a terminal Claude asks, T10a), and Plan and Edit keep Claude's own tool set (plan approval, to-dos). (3) A busy folder after a mode change offers «Start anyway» like Reopen (the new mode is
  already stored). (4) On a stopped terminal the menu says «Picking a mode starts Claude in it.» (5) The tab of
  a stopped Claude shows the mode it will start in (also after its chat changed mode); a running one the mode
  it was started with. **Shift+Tab inside Claude's own TUI changes the real mode and is outside Cortex's
  control**: the tab keeps the mode Cortex started it in.
- **A `claude` you type in a Shell terminal is outside Cortex's control**: Cortex passes it no argument, so it
  uses your own settings (`permissions.defaultMode` in your Claude settings, aliases, shell functions), which may
  be `auto`. Open a Claude Code terminal for a mode chosen by Cortex.

- **A Claude session with an owner.** `claude_session/owner.rs`: an in-memory registry, keyed by the
  lowercase session-id. A chat turn takes the session when it starts (the guard lives with the turn), a
  Claude terminal when the PTY starts (the guard lives in the runtime and drops when `waitid` sees the
  exit: end, `/exit`, crash, SIGKILL). Whoever finds the session taken gets `sessionBusy` with the
  owner («Turn running: wait for it to finish or Stop.» / «The Claude session is already open in the
  terminal "…"»). Owner change: event `session-owner-changed { claudeSessionId, owner }`.
- **Coordinator** `chat_terminal.rs` (`ChatTerminals`): «Continue in terminal» (reuses the stopped
  linked terminal, otherwise opens a new one with `chatID`), «Back to chat» (gentle close as in T2, then
  a wait until owner and span are free, at most 5 s), open and closed spans, captured turns, chat born
  from a terminal opened from scratch (`claude_session_used` → a `Conversation` with the same
  `claudeSessionID` and `sessionStarted`). `ContinueLatest` records (without an id) are not linked.
- **Hooks** (`claude_session/hooks.rs`): a Claude terminal with a session-id starts with
  `--settings <data>/hooks/<TERMINALID>.json`. The file declares `UserPromptSubmit`, `Stop`,
  `Notification` with the `idle_prompt` matcher and with `permission_prompt`; every command is
  `'<data>/hooks/cortex-hook' <kind> '<data>/terminal-turns/<TERMINALID>.jsonl'` (quoted: the data
  folder may have spaces), timeout 10 s. The file is built as a JSON object by `settings_value`:
  **T10b adds `theme` to it** (`ClaudeSettings`, `write_claude_settings`) without touching the hooks.
  When the span closes Cortex reads the turns (your text and `last_assistant_message`, not tools nor
  permissions), appends them to the chat with `via: "terminal"` and removes the terminal's two files.
  The span's placeholder stays and says «text of the turns, not the steps»; without turns (hooks off,
  `cortex-hook` failing) it says the turns can be seen by reopening the terminal.
- **`cortex-hook`: an `sh` script inside the binary** (`hooks::SCRIPT`), written (0755, atomic write)
  to `<data>/hooks/cortex-hook` at the first Claude terminal and rewritten only if different. Why not a
  second Rust binary: one more executable in the bundle must be signed, looked up in the resources
  (which do not exist in `tauri build --no-bundle` and in `cargo test`) and kept in line with the app's
  version; the script has a single source, is in every build, and does nothing that needs Rust (it
  appends a JSON line with `printf`, `tr`, `sed`, `date`). No network, and it **always exits with 0**
  even without arguments, with a broken stdin or with a file it cannot write (test
  `cortex_hook_script_always_exits_zero`).
- **Pause** (`terminal/store.rs`, `idle_tick`): a single timer (thread `cortex-idle`, `recv_timeout`),
  woken by new agents, settings and focus. Claude with hooks: the count starts from the last `Stop` /
  `idle_prompt` / `permission_prompt` (or from the last input, if later); between `UserPromptSubmit`
  and `Stop` it never pauses. Without hooks: from the last output byte or input. «On screen» is T3's
  `Focus` (the visible tab in a focused window): that one does not pause. The pause is the close of
  «Back to chat», with `stopReason` on the record; an open Attention stays, with the text «Paused while
  it was waiting for you · Reopen…» (and that a permission request may have been lost).
- **Limit** (`make_room`, before taking lock and session): counts the live agent terminals (Claude,
  Codex, Qwen, Grok, Gemini, custom), picks the most idle among the non-visible ones, without output for
  60 s and not working according to the hooks. Event `agent-paused` for the notice in the pane.
- **Step zero switchable in one place**: `src-tauri/src/claude_session/compat.rs` (constants; the tests
  pass a different `Compat` in `TerminalConfig`). See below.

### Try theme and marks by hand (T10b)

A shell with a fake `HOME` (your `.zshrc` is not read, and no real file is touched):

```sh
mkdir -p /tmp/cortex-tauri-t10b-prova/home /tmp/cortex-tauri-t10b-prova/progetti/alfa
echo 'export CORTEX_PROVA_ZSHRC=1' > /tmp/cortex-tauri-t10b-prova/home/.zshrc
HOME=/tmp/cortex-tauri-t10b-prova/home SHELL=/bin/zsh CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=ok \
  FAKE_CLAUDE_LOG=/tmp/cortex-tauri-t10b-prova/finto.log \
  CORTEX_DATA_DIR=/tmp/cortex-tauri-t10b-prova/dati src-tauri/target/debug/cortex-tauri
```

Add the project `/tmp/cortex-tauri-t10b-prova/progetti/alfa`. **+ New terminal › Shell**:
`echo $CORTEX_PROVA_ZSHRC` prints `1` (your `.zshrc` is loaded), every command has an accent bar on the
left, `false` has a red one; links (`echo https://example.com`) have the accent color. **⌘↑/⌘↓** jump
between the commands; **⌘F** with «Only mine» searches only in the marked lines. Change theme and
variant (Settings › Appearance, or the project's theme in bar 2): background, cursor, selection,
scrollbar and the 16 colors change at once (`printf '\e[31mrosso \e[32mverde \e[34mblu\e[0m\n'`).
Settings › Terminal › **Colors**: «Classic» = pure xterm, with the preview; «Marks on your lines» off
applies to new shells. **+ New terminal › Claude Code** (the fake): every line typed comes back as
`❯ <line>` with the bar; in the log `$FAKE_CLAUDE_LOG.settings` there is `"theme": "light-ansi"` or
`"dark-ansi"` according to the variant, and no `theme` with «Claude uses the theme colors» off. With
`FAKE_CLAUDE_NO_ECHO=1` the `❯` lines do not arrive and the fallback switches itself off after the first
send. At the end `ls -lA /tmp/cortex-tauri-t10b-prova/home`: only the `.zshrc` (plus possibly
`.zsh_history`, written by macOS's `/etc/zshrc` on exit, not by Cortex).

## Terminal: theme and marks (T10b)

- **Palette** (`src/terminal/palette.ts`): for every look (Cortex, TeamSystem, SacredSpace) and variant
  a base from the colors of `themes.css` (red = error, green = success, magenta = accent, grays =
  secondary inks; yellow, blue and cyan chosen on the same palette); `ansiFromBase` derives the 16
  colors from it (the bright ones: lighter on dark themes, darker on light ones) and raises the contrast
  up to 4.5 on the background (`ensureContrast`), except the black or white that equals the background.
  A custom theme uses its own colors (accent, surfaces, ink, success, error) and, per key, its `terminal`
  map (16 xterm names: `black` … `brightWhite`, `"#RRGGBB"` or `{light, dark}`): it always wins over the
  mapping. `themes.rs` validates it after Swift's checks (Swift ignores it). `xtermThemeOf` adds cursor,
  selection (accent at 30%), scrollbar and ruler. The theme is read from the `data-look`, `data-mode`,
  `data-theme` attributes closest to the terminal, so it follows the **project's** theme, and is applied
  again at every change. «Classic» = `CLASSIC_ANSI` (xterm) and `minimumContrastRatio` 1.
- **Claude's theme** (`claude_session/theme.rs`): the frontend tells Rust the effective variant, the
  accent and the background (`set_terminal_appearance`, at every theme change); a new Claude terminal
  with the switch on gets `theme` in the `--settings` file (`hooks::ClaudeSettings`), the same as the
  hooks. Without hooks (point 1 at `false` or Claude without a session-id) the file has only `theme`.
  Shells and other agents never get `--settings`. The theme applies to terminals that start afterwards:
  one already open keeps the one it was born with.
- **Shell integration** (`terminal/shell_integration.rs`): only for the Shell program and with «Marks
  on your lines» on. The scripts are constants in the binary, written to `<data>/shell-integration/`
  (rewritten only if they change). zsh: `ZDOTDIR` pointed there; our `.zshenv` puts your `ZDOTDIR` back
  (or removes it), loads your `.zshenv`, and our `precmd` / `preexec` are added at the first prompt,
  after `.zprofile`, `.zshrc` and `.zlogin`, without removing yours. bash: `--init-file` with a script
  that does what the login does and then adds `PROMPT_COMMAND` and a `DEBUG` trap (if you already have
  one, no marks). fish: `-l --init-command`. Other shells: nothing.
- **Marks** (`src/terminal/marks.ts`): xterm gets OSC 133 `A`/`B` (prompt), `C` (command started: the
  mark goes on the prompt's line), `D;n` (n ≠ 0: red). One decoration per mark (class `cortex-mark`, the
  bar in `index.css`) and a mark in the ruler. For Claude, without OSC 133: the lines starting with
  `❯ ` outside the input box (between two `─` lines). The fallback switches itself off
  (`promptSubmitted`, a `terminal-activity` event from the `UserPromptSubmit` hook): if 600 ms after a
  send of yours no new `❯ ` line arrived, that terminal does not write them and they are no longer
  looked for. ⌘↑/⌘↓: the mark before or after the line at the top of the view, brought to the top.
  «Only mine» in the search bar: searches the text only on the marked lines (from the current view down
  or up).
- **Border**: the terminal sits in a box with the theme's radius and a margin on the terminal's
  background, instead of touching the edges.

### Try the restore by hand (T11)

Isolated data in `/tmp` (never the real folder), shell `/bin/sh`, fake Claude:

```sh
P=/tmp/cortex-tauri-t11-prova
mkdir -p $P/home $P/progetti/alfa $P/progetti/beta
echo '# alfa' > $P/progetti/alfa/README.md; echo '# beta' > $P/progetti/beta/note.md
run() { HOME=$P/home SHELL=/bin/sh CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=ok \
  FAKE_CLAUDE_LOG=$P/finto.log CORTEX_DATA_DIR=$P/dati src-tauri/target/debug/cortex-tauri }
run
```

Add the two projects. In **alfa**: Terminal tab, + New terminal › Shell (leave it alive) and a second
one › Claude Code; pick the shell. In **beta**: Files tab, open `note.md`; bar 2 › Files. Move and
resize the window. Switch from alfa to beta and back: each has its own place. Quit (⌘Q) and run `run`
again: the window opens already there, you are on beta with `note.md` open, alfa has the Terminal tab
with the two terminals «Paused · restart» and **no process** (`pgrep -fl $P` shows neither `sh` nor the
fake). `cat $P/dati/tauri-state.json` shows each one's place and `liveTerminals`. Then Settings ›
Terminal › «Reopen the terminals that were live», quit and run again: opening alfa both restart (with
the limit at 1, Settings › Terminal › «Live agents at most», only the most recent among the agents
starts; in the fake's log `--resume <id>`). Fallbacks: with Cortex closed delete `note.md`, run again:
Files tab, the tree and the line «"note.md" is gone». Maximize (double click on the title bar), quit,
run again: it reopens maximized. The folder in `/tmp` shows the yellow banner (closable) and the line in
Settings › Data, with «Show in Finder». At the end `rm -rf $P`.

### Try T22f by hand

Isolated data in `/tmp` (never the real folder), the fake Claude in the `attachments` scenario (it «reads» each
path of the block only inside the turn's folder or an `--add-dir` one, and logs its SHA-256), files made in `/tmp`:

```sh
cd tauri
P=/tmp/cortex-try-t22f; rm -rf $P; mkdir -p $P/home $P/data $P/area $P/files
echo '# Try area' > $P/area/README.md
printf '# Notes\n\nA *Markdown* attachment.\n' > $P/files/notes.md
/usr/bin/python3 -I -c 'import zlib,struct,sys
c=lambda t,d:struct.pack(">I",len(d))+t+d+struct.pack(">I",zlib.crc32(t+d)&0xffffffff)
raw=b"".join(b"\0"+b"".join(bytes([x*4%256,y*5%256,90]) for x in range(64)) for y in range(48))
open(sys.argv[1],"wb").write(b"\x89PNG\r\n\x1a\n"+c(b"IHDR",struct.pack(">IIBBBBB",64,48,8,2,0,0,0))+c(b"IDAT",zlib.compress(raw))+c(b"IEND",b""))' $P/files/shot.png
run() { env HOME=$P/home SHELL=/bin/sh CORTEX_DATA_DIR=$P/data CORTEX_SECRET_BACKEND=memory CORTEX_TRASH_DIR=$P/trash \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=attachments \
  FAKE_CLAUDE_LOG=$P/fake.log FAKE_CLAUDE_ATTACH_LOG=$P/attach.log src-tauri/target/debug/cortex-tauri }
run
```

«Add area» → `$P/area`, a new chat. Click 📎 and pick `$P/files/shot.png` and `notes.md` (two chips with name and
size, × removes one); or drag them from the Finder onto the chat pane («Drop to attach»); or copy an image
(⌘⇧⌃4) and ⌘V in the composer. Send «What is in these files?»: the answer is «Read 2 of 2 attached files.»; the
user message shows the thumbnail and «notes.md · 1 KB». Click the thumbnail (a viewer, Esc closes), click
`notes.md` (a tab with the Markdown). `ls $P/data/attachments/*/` has the copies; `cat $P/attach.log` the paths
with their hashes and «reachable»; `tr '\036' ' ' < $P/fake.log | grep -A1 -- --add-dir` the attachments folder.
A 21 MB file (`mkfile 21m $P/files/big.bin`) or an 11th file is refused with the reason; a symlink too. Agents →
a new bot from the Claude template, enable `$P/area`, its chat: same, the copies under
`$P/data/bots/<slug>/attachments/`. Ask and the Cortex chat show 📎 disabled with the reason. Delete the bot:
its folder, attachments included, goes to `$P/trash`. Quit, `run` again, reopen the chat: the thumbnail is back;
`rm $P/data/attachments/*/shot.png` and reopen: «File no longer available». At the end `rm -rf $P`.

The smoke: `zsh scripts/smoke-t22f.sh` (`CORTEX_SMOKE=chat-attachments`, two launches, ~2 s).

### Try T22e by hand

Isolated data in `/tmp` (never the real folder), the fake Claude, the «Fonderia» with states:

```sh
cd tauri
P=/tmp/cortex-try-t22e; rm -rf $P; mkdir -p $P/home $P/data
cp -R src-tauri/tests/fixtures/pipelines/fonderia $P/fonderia
cp src-tauri/tests/fixtures/pipelines/fonderia-states/pipeline.json $P/fonderia/.cortex/pipelines/fonderia-cloudflare/
(cd $P/fonderia && git init -q -b main && git add -A && git -c user.name=Try -c user.email=try@example.invalid commit -qm try)
run() { env HOME=$P/home SHELL=/bin/sh CORTEX_DATA_DIR=$P/data CORTEX_SECRET_BACKEND=memory \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=pipeline FAKE_CLAUDE_LOG=$P/fake.log \
  src-tauri/target/debug/cortex-tauri }
run
```

«Add area» → `$P/fonderia`, **Agents** → the Pipelines card → «Fonderia…». **Start** (confirm the command): the
run stops at «Validatore del piano». Click **States**: «Plan written» is highlighted («now»), the state history
beside the timeline has one row (AIPlanner, done, «Goal and constraints → Plan written»), the rejection of
each gate is a dashed arrow back. Scroll or pinch on the board to zoom around the pointer, drag the background,
click + up to 200 % and **Fit**; click the board and try ⌘+ ⌘− ⌘0 (in a text field elsewhere they do nothing to the
board). Click **AIPlanner** (or Tab to it and press Enter): the popover shows the agent file's description, model
`sonnet`, tools, the source `.claude/agents/AIPlanner.md` with «Open», its input and output states and the gate it
feeds; Esc closes it and the focus is back on the node; «More details» opens the Inspector. A gate still opens the
Inspector. Approve the gate from the Inspector: «Plan validated» becomes the current state. Quit, `run` again: the
pipeline reopens on the same view and zoom (`cat $P/data/tauri-state.json`: `pipelineViews`). The notary:
`grep state $P/fonderia/.cortex/pipelines/fonderia-cloudflare/runs/*/notary.jsonl`. Without states (the original
`pipeline.json`, `git checkout` it) the States view shows the implicit «Start», «after …», «Done». At the end
`rm -rf $P /tmp/.cortex-worktrees/fonderia`.

The smoke: `zsh scripts/smoke-t22e.sh` (`CORTEX_SMOKE=pipeline-states`, one launch, ~10 s).

### Try T22d by hand

Isolated data in `/tmp` (never the real folder), shell `/bin/sh`, the fake Claude:

```sh
cd tauri
P=/tmp/cortex-try-t22d; mkdir -p $P/home $P/data $P/alfa/docs/deep
for i in $(seq -w 0 79); do echo "# Note $i" > $P/alfa/n$i.md; done; echo '# C' > $P/alfa/docs/deep/c.md
run() { env HOME=$P/home SHELL=/bin/sh CORTEX_DATA_DIR=$P/data CORTEX_SECRET_BACKEND=memory \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=ok FAKE_CLAUDE_LOG=$P/fake.log \
  src-tauri/target/debug/cortex-tauri }
run
```

«Add area» → `$P/alfa`. On **Knowledge**: open `n070.md` (far down the list), fold «History», switch to
Folders and open the folders down to `c.md`, ⌘\ to split and open `c.md` on the right, ⌘P a few times (the recents).
**Agents**: open a pipeline if the area has one (or an agent's page). Open **Settings** (⌘,) on Terminal, drag
sidebar 2 wider. Quit (⌘Q) and `run` again: the same pane, the split with the right pane focused, the folded
group and the open folders, `n070.md` visible in the list, ⌘P's recents in the same order, Settings open on
Terminal, the same width. Click «Cortex» in sidebar 1, open an older Cortex conversation, quit, `run`: you are
back in that conversation. `cat $P/data/tauri-state.json` shows `agentsPage`, `treeExpanded`, `collapsedGroups`,
`recents`, `cortexChat` and `settingsPane`. Fallbacks: with Cortex closed delete the pipeline's folder (or the
agent's file), `run`: the Agents map with the quiet line «The pipeline “…” is no longer there». Crash: `kill -9`
**the instance you started** (its pid, `pgrep -f $P/data`) a second after picking another area; `run`: it
reopens on that area. At the end `rm -rf $P`.

The smoke: `zsh scripts/smoke-t22d.sh` (`CORTEX_SMOKE=resume-all`, four launches, ~1 s each).

### Try T22c by hand

Isolated data in `/tmp`, no agent:

```sh
cd tauri
D=/tmp/cortex-try-t22c; H=/tmp/cortex-try-t22c-home; mkdir -p $D $H /tmp/cortex-try-t22c-area
env HOME=$H CORTEX_DATA_DIR=$D CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude \
  CORTEX_SECRET_BACKEND=memory src-tauri/target/debug/cortex-tauri
```

«Add area» → `/tmp/cortex-try-t22c-area`. Right-click its tile in sidebar 1 → **Change icon…**: the picker opens
on Emoji (search «water», or type any single emoji and «Use»); ← → move between Emoji · Icons · Image, ↓ from
the search goes into the grid, arrows move, Enter picks; Esc closes. The tile shows the emoji; the area header
(sidebar 2), ⌘P's quick open, an Attention group of the area and a Running row in it show the same mark. The
**Icon** row at the bottom of sidebar 2 (above Theme) opens the same picker. Image tab → «Choose an image…»: a png
or jpg ≤ 1 MB (an svg, a gif or a larger file is refused with the reason in the picker). `cat
$D/tauri-areas.json` shows `icons`; `ls $D/area-icons` the 128 px png; `projects.json` is unchanged. **Remove
icon** (menu or picker) brings the initials back and deletes the png. Delete `$D/area-icons/*.png` while the app
is closed: the tile falls back to the initials.

The smoke: `zsh scripts/smoke-t22c.sh` (`CORTEX_SMOKE=area-icons`, two launches, ~1 s each).

### Try T22b by hand

With the **fake** Qwen Code (nothing real runs; isolated data in `/tmp`):

```sh
cd tauri
D=/tmp/cortex-try-t22b; H=/tmp/cortex-try-t22b-home; mkdir -p $D $H
env HOME=$H CORTEX_DATA_DIR=$D \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude \
  CORTEX_QWEN_BIN=$PWD/src-tauri/tests/fixtures/fake-qwen \
  FAKE_QWEN_SCENARIO=cortex FAKE_QWEN_LOG=/tmp/cortex-try-t22b-qwen.jsonl \
  src-tauri/target/debug/cortex-tauri
```

«+ New bot» → a template → Next: **Qwen Code** can be picked (Grok still «to be verified»), the model field fills
with `gemma4:26b-a4b-it-q8_0`; Next: «Approve for me» is disabled. Create it, write in its chat: the answer
«Talked to Cortex: 3 answers.» with a `mcp__cortex__cortex_list_projects` tool row (the fake calls it through
`tool_call`, as the real CLI does); a second message resumes the same session (`resume` in
`/tmp/cortex-try-t22b-qwen.jsonl`, one JSON line per run with argv, `QWEN_HOME`, the MCP server of the file). «Run
now» writes a run log naming the `cortex_*` call. `[scenario:error]` shows a failed turn, `[scenario:denial]` a
refused `Write`. The chat composer has no engine choice: chats stay Claude-only.

With the **real** Qwen Code: leave `CORTEX_QWEN_BIN` out (the login shell's `qwen` is used), Ollama running with
the model pulled. That starts a real agent on the local model, so only by hand; its files go to
`$D/engines/qwen/<bot UUID>/`. The capability probe: `zsh scripts/probe-engines.sh qwen` (writes the `qwen` entry
of `engines-probe.json`; raw output in the `/tmp/cortex-probe-qwen.*` folder it prints).

The smoke: `zsh scripts/smoke-t22b.sh` (`CORTEX_SMOKE=bot-qwen`, ~2 s).

### Try T22a by hand

With the **fake** Codex (nothing real runs; isolated data in `/tmp`):

```sh
cd tauri
D=/tmp/cortex-try-t22a; H=/tmp/cortex-try-t22a-home; mkdir -p $D $H
env HOME=$H CORTEX_DATA_DIR=$D \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude \
  CORTEX_CODEX_BIN=$PWD/src-tauri/tests/fixtures/fake-codex \
  FAKE_CODEX_SCENARIO=cortex FAKE_CODEX_LOG=/tmp/cortex-try-t22a-codex.jsonl \
  src-tauri/target/debug/cortex-tauri
```

«+ New bot» → a template → Next: **Codex** can be picked (Qwen and Grok still «to be verified»), and the model
field stays empty (Codex's default); Next: «Approve for me» is disabled. Create it; its first turn refuses with
the `codex login` hint (I25), so sign the fake in, with the bot's UUID from its `bot.json`:
`mkdir -p $D/engines/codex/<UUID> && echo {} > $D/engines/codex/<UUID>/auth.json`. Write in its chat:
the answer «Talked to Cortex: 3 answers.» with a `cortex_list_projects` tool row; a second message resumes the
same thread (see `resume` in `/tmp/cortex-try-t22a-codex.jsonl`, one JSON line per run with argv and the MCP
server Codex got). «Run now» writes a run log in the bot's Files (`registro/`) naming the `cortex_*` call. A
`[scenario:error]` in a message shows a failed turn; `[scenario:denial]` a declined command.

With the **real** Codex: leave `CORTEX_CODEX_BIN` out (the login shell's `codex` is used) and sign the bot in
once: `CODEX_HOME=$D/engines/codex/<UUID> codex login`. That starts a real agent on your OpenAI account, so only
by hand; its files go to
`$D/engines/codex/<bot UUID>/`. The capability probe: `zsh scripts/probe-engines.sh codex` (writes
`engines-probe.json`; raw output in the `/tmp/cortex-probe-codex.*` folder it prints).

The smoke: `zsh scripts/smoke-t22a.sh` (`CORTEX_SMOKE=bot-codex`, ~2 s).

### Try T23b by hand

Isolated data, a fake HOME and Trash, the fake Claude (never the real one), an area folder in `/tmp`:

```sh
P=/tmp/cortex-tauri-t23b-try; rm -rf $P; mkdir -p $P/home $P/data $P/trash $P/area/a $P/area/b
printf '# KPI acqua\n\nWater.\n' > $P/area/kpi-acqua.md
printf '# Budget A\n' > $P/area/a/budget.md; printf '# Budget B\n' > $P/area/b/budget.md
HOME=$P/home CORTEX_DATA_DIR=$P/data CORTEX_SECRET_BACKEND=memory CORTEX_TRASH_DIR=$P/trash \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=cortex \
  src-tauri/target/debug/cortex-tauri
```

1. Add the area `$P/area`, open Knowledge beside a chat. In the chat type `@cortex ` : the «Cortex» chip
   appears; type `pinna kpi-acqua` and send. The fake answers in Italian (its scenario checks the prompt's language rule), the
   note shows in «Pinned», the transcript has «Pinned kpi-acqua in area · Undo», a toast «Pinned kpi-acqua ·
   Undo» shows for 6 s. Undo (either one) unpins it. `cat $P/data/cortex/actions.jsonl`: two lines.
2. `@cortex pinna budget`: two matches, nothing pinned, no line in the log.
3. `email@cortex.it pinna kpi-acqua` or `pinna @cortex`: no chip, the chat's agent answers (the fake's `cortex`
   scenario still runs, as the env says; with the real Claude it would be the agent).
4. «Cortex» in sidebar 1 opens the Cortex chat; with the area open it acts there (`pinna kpi-acqua`). Quit and
   relaunch: the conversation is there and its next turn resumes the same session (`--resume`).
5. Right-click the area in sidebar 1 › «Cortex may act here» off: `@cortex pinna kpi-acqua` is refused with the
   reason; `cat $P/data/tauri-areas.json` has `cortexOff`.

The fake only knows `pinna <note>`; opens and creates are covered by `src-tauri/tests/t23b_cortex.rs` and
`src/test/t23b.test.tsx`. At the end `rm -rf $P`.

### Try T23a by hand

Isolated data and a fake HOME, an area folder in `/tmp` (never a real notes folder):

```sh
P=/tmp/cortex-tauri-t23a-try; rm -rf $P; mkdir -p $P/home $P/data $P/area/notes
printf '# KPI acqua\n\nWater.\n' > $P/area/kpi-acqua.md
printf '# Report\n' > $P/area/report.md; printf '# Beta\n' > $P/area/notes/b.md
HOME=$P/home CORTEX_DATA_DIR=$P/data CORTEX_SECRET_BACKEND=memory \
  CORTEX_CLAUDE_BIN=/nonexistent/claude src-tauri/target/debug/cortex-tauri
```

1. Add the area `$P/area`, open Knowledge. No «Pinned» group yet.
2. Right-click `KPI acqua` in Notes & files › «Pin to knowledge»: «Pinned · 1» appears on top. Open
   `report.md`, «Note actions» (…) in the editor header › «Pin to knowledge»; open `notes/b.md`, right-click
   its tab › «Pin to knowledge» (the tab itself is not pinned). Switch to Folders and right-click a file: the
   same item. `cat $P/data/tauri-areas.json` shows `pinned` in that order; the notes are unchanged.
3. Drag `Beta` above `KPI acqua`, or focus a pinned row and press ⌥↑/⌥↓; click a row to open it.
4. In a terminal: `mv $P/area/kpi-acqua.md $P/area/kpi-water.md`: the pinned row follows (even if the note
   is not open). `rm $P/area/report.md`: after a moment the row goes and «report was deleted and
   unpinned» shows (× to dismiss).
5. Quit, `rm $P/area/notes/b.md`, relaunch: the group has `kpi-water.md` and the line «b was deleted and
   unpinned». With a second instance on the same data (read-only) the menus are greyed out with the reason.

At the end `rm -rf $P`.

### Try T21d by hand

Isolated data, a fake HOME, the fake Claude, the test secret store (never the Keychain); the smoke's area
(a note full of markdown, a note to read) and its fake MCP server are left in `/tmp` after a run:

```sh
zsh scripts/smoke-t21d.sh            # generates /tmp/cortex-tauri-t21d-area and /tmp/cortex-tauri-t21d-mcp.py
P=/tmp/cortex-tauri-t21d-try; rm -rf $P; mkdir -p $P/home $P/data
HOME=$P/home CORTEX_DATA_DIR=$P/data CORTEX_SECRET_BACKEND=memory \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=ok \
  FAKE_CLAUDE_LOG=$P/argv.log src-tauri/target/debug/cortex-tauri
```

1. Add the area `/tmp/cortex-tauri-t21d-area`, and a second one on a folder you then delete
   (`mkdir /tmp/cortex-tauri-t21d-x`, add it, `rmdir` it, relaunch). Knowledge › MCP servers says «No MCP
   servers in this area yet.» (the tooltip says where else they come from).
2. Open `notes/reading.md`, then + on MCP servers: the deleted area is greyed out, unchecked, «Folder not
   found». Name `fake-docs`, command `/usr/bin/python3`, arguments `-I` and `/tmp/cortex-tauri-t21d-mcp.py`,
   a variable `API_KEY` marked Secret with any value. «Test connection»: «Connected: 1 tool. · search».
   Change the command to `/nope` and test again: the error shows, Save is still enabled; put it back, Save.
   `reading.md` is still a tab; the entry opened next to it and says «Added in Cortex.» (tooltip: where
   things are stored).
3. ⇧⌘F, `quasar`: the note's row reads «Roadmap» with `notes/roadmap.md` in grey and a snippet without
   `**`, fences, links or frontmatter, the word highlighted.
4. Ask (in the Knowledge column), type `Where is the quasar parser? [scenario:ask]`: the field said «Ask
   about this area…»; after the answer the header, «Earlier questions» and «Session & chat history» show the
   question as the title.

At the end `rm -rf $P /tmp/cortex-tauri-t21d*`.

### Try T21c by hand

Isolated data, a fake HOME, the fake Claude; the smoke's area (long names, deep notes) is left in `/tmp`
after a run:

```sh
zsh scripts/smoke-t21c.sh            # generates /tmp/cortex-tauri-t21c-area
P=/tmp/cortex-tauri-t21c-try; rm -rf $P; mkdir -p $P/home $P/data
HOME=$P/home CORTEX_DATA_DIR=$P/data CORTEX_SECRET_BACKEND=memory \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=ok \
  FAKE_CLAUDE_LOG=$P/argv.log src-tauri/target/debug/cortex-tauri
```

1. Add the area `/tmp/cortex-tauri-t21c-area`. Click Chat, Terminal, Knowledge, Agents in the pane: sidebar 2
   changes with it (chats; Sessions and terminals; the source groups; the map) and has no tabs of its own.
2. Drag sidebar 2's right edge: it goes from 240 to 480 px; quit and relaunch, the width is back
   (`cat $P/data/tauri-settings.json` shows `sidebar2Width`); double-click the edge: 300 px and the key is gone.
   At 240 px hover a cut text (a note title, the area name): the tooltip shows it whole.
3. Open `notes/projects/2027/q1/roadmap-2027.md`, split right (⌘\) and drag the divider until a pane is
   about 360 px wide: its header shows `roadmap-2027.md` first, the folders as «area / … / q1», one «Live ▾»
   button for the mode, and the icons for rename and beside the chat; nothing overlaps.
4. Click in any text field and press ⌘,: Settings opens; press it again: still one. The app menu (Cortex
   Tauri › Settings…) does the same.

At the end `rm -rf $P /tmp/cortex-tauri-t21c*`.

### Try T21b by hand

Isolated data, a fake HOME, the fake Claude; the 4,850-note area generated in `/tmp` by the smoke's own
generator (run the smoke once first: it leaves the fixtures in `/tmp`, with the 150 notes of its burst):

```sh
zsh scripts/smoke-t21b.sh            # generates /tmp/cortex-tauri-t21b-{vault5k,repo20k}
P=/tmp/cortex-tauri-t21b-try; rm -rf $P; mkdir -p $P/home $P/data
HOME=$P/home CORTEX_DATA_DIR=$P/data CORTEX_SECRET_BACKEND=memory \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=ok \
  FAKE_CLAUDE_LOG=$P/argv.log src-tauri/target/debug/cortex-tauri
```

1. Add the area `/tmp/cortex-tauri-t21b-vault5k` and open it on Knowledge (the notes list).
2. In a terminal, write notes into it the way an agent does:
   `for i in $(seq 1 100); do printf -- '---\ntitle: Try %s\n---\nbody\n' $i > /tmp/cortex-tauri-t21b-vault5k/inbox/try-$i.md; sleep 0.1; done`.
   Each «Try N» shows up in the list within a fraction of a second, the list keeps scrolling smoothly, and
   the app does not rescan the area (no spinner, no jump).
3. Open a note and type: the save updates that row's title only; nothing else in the list moves.
4. Rename `inbox` in Finder: its notes move in the list at once (one walk of that folder, not of the area).
5. Add a note with `#triage` in its text: «To triage» shows it once (editing it again does not add it twice).

At the end `rm -rf $P /tmp/cortex-tauri-t21b*`.

The perf smokes (T21a, T21b) measure the UI's longest task, so they run the page as a user looking at it
would: their window is ordered in behind every other window, transparent and ignoring the mouse, and they
declare the user active, which turns the display on for the run (T22e: with the window hidden, or the
display asleep, macOS puts WebKit's web process at background priority, and tasks of a few ms were
measured at 110–260 ms now and then). See `writes_smoke::no_app_nap` and `page_in_foreground`.

### Try T21a by hand

Isolated data, a fake HOME, the fake Claude; a 2,000-note area generated in `/tmp` by the smoke's own
generator (run the smoke once first: it leaves the fixtures in `/tmp`):

```sh
zsh scripts/smoke-t21a.sh            # generates /tmp/cortex-tauri-t21a-notes2k{,-clutter}
P=/tmp/cortex-tauri-t21a-try; rm -rf $P; mkdir -p $P/home $P/data
HOME=$P/home CORTEX_DATA_DIR=$P/data CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude \
  FAKE_CLAUDE_SCENARIO=ok FAKE_CLAUDE_LOG=$P/argv.log src-tauri/target/debug/cortex-tauri
```

1. Add the area `/tmp/cortex-tauri-t21a-notes2k`, open it on Knowledge: the notes list comes up with all
   2,006 notes (scroll to the end: the last one is there, no «N more»); click a row, then ↑↓, Home, End.
2. «Folders»: the tree is in the column only (the pane's new tab shows the counts, «Recent» and the prompt).
   Expand «Notes»: no freeze; ↑↓, ←→, Home/End and typing a letter (type-ahead) move the focus, scrolling
   the row into view. Type in «Filter…»: the tree follows 120 ms after the last key.
3. Open a note, click a folder in its breadcrumbs: the column switches to Folders and focuses that folder.
4. Quit and launch again: `$P/data/scan-cache.json` exists and the area opens faster (the titles come from
   it; a note edited outside Cortex is reread because its date changed).

At the end `rm -rf $P /tmp/cortex-tauri-t21a*`.

### Try T20c by hand

Isolated data, a fake HOME and the **fake** Claude (never the real one):

```sh
P=/tmp/cortex-tauri-t20c-try; rm -rf $P; mkdir -p $P/home $P/data $P/area
HOME=$P/home CORTEX_DATA_DIR=$P/data CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude \
  FAKE_CLAUDE_SCENARIO=ok FAKE_CLAUDE_LOG=$P/argv.log src-tauri/target/debug/cortex-tauri
```

1. Add the area `$P/area`, create a bot from «Tester», enable it there. In its Settings pick **Reply
   language › Italian**, Save: `bot.json` gets `"replyLanguage" : "it"`; «Same as the last message» removes
   the key. «Run now»: in `$P/argv.log` the `--append-system-prompt` argument has the line `Reply in
   Italian.` (and no longer «answer in the language the user writes in»).
2. While the run is on, hover the «Running» icon in bar 1: «1 running: 1 bot turn started by you». Open a
   terminal in the area: «2 running: 1 bot turn, 1 terminal started by you» (the button's name stays
   «Running: 2»). The Running page shows «Claude Code», never «Claude Code · Claude Code».
3. The scheduler on a fake clock: `zsh scripts/smoke-bot-schedule.sh` (a few seconds; the fake clock works
   only in that smoke mode: `CORTEX_FAKE_NOW` with the plain app above changes nothing).

At the end `rm -rf $P`.

### Try T20b by hand

Isolated data, a fake HOME, a repo in `/tmp` and the **fake** Claude (never the real one):

```sh
P=/tmp/cortex-tauri-t20b-try; rm -rf $P /tmp/.cortex-worktrees/t20b-try; mkdir -p $P/home $P/data $P/t20b-try/.cortex $P/t20b-try/inbox
cd $P/t20b-try && git init -q -b main
printf '{"checks":{"test":{"command":["/bin/sh","-c","echo test result: ok. 3 passed; 0 failed"],"timeout":60,"summary":"tests"}}}\n' > .cortex/checks.json
printf '# Sort out the release notes\n\nSomething to look at. #triage\n' > inbox/idea.md
git add -A && git -c user.name=T -c user.email=t@example.invalid commit -q -m start && cd -
HOME=$P/home CORTEX_DATA_DIR=$P/data CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude \
  FAKE_CLAUDE_SCENARIO=ok src-tauri/target/debug/cortex-tauri
```

1. Add the area `$P/t20b-try`. Attention shows «To triage · 1» with «Sort out the release notes» under the
   area, with Open (the note in Knowledge) and Mark handled.
2. New bot from «Tester», enable it on the area, and in its Settings turn on **«Receives notes to triage»**,
   Save (`bot.json` gets `"triageInput" : true`; off removes the key). Open Attention again: the bot gets
   one task «To triage: Sort out the release notes» (Tasks in its Settings); after the fake turn ends, the
   note shows «Handled by <bot>». `$P/data/triage-state.json` has the item; `inbox/idea.md` is unchanged.
   Opening Attention again creates no second task.
3. `cortex_run_check` is a tool of the bot's turn: the fake Claude does not call it in the plain scenario;
   `scripts/smoke-t20b.sh` drives it through the real relay (ok in a worktree, refused, timeout).

At the end `rm -rf $P /tmp/.cortex-worktrees/t20b-try`.

### Try T20a by hand

Isolated data and a fake HOME in `/tmp` (the seed starts no agent and touches no secret):

```sh
P=/tmp/cortex-tauri-t20a-try; rm -rf $P; mkdir -p $P/home $P/data $P/repo $P/dev
printf '# Dev\n\nI build {name}.\n' > $P/dev/SOUL.md
cat > $P/seed.json <<'JSON'
{ "areas": [ { "name": "Cortex repo", "folder": "repo" } ],
  "bots": [ { "name": "Dev", "platform": "claude", "mode": "acceptEdits", "enabledAreas": ["Cortex repo"],
              "soulFile": "dev/SOUL.md", "schedules": [ { "cron": "0 8 * * 1-5", "prompt": "Look at the ready Sessions." } ] } ] }
JSON
BIN=$PWD/src-tauri/target/debug/cortex-tauri
HOME=$P/home CORTEX_DATA_DIR=$P/data $BIN --seed $P/seed.json --dry-run; echo "exit $?"   # «created», nothing written
HOME=$P/home CORTEX_DATA_DIR=$P/data $BIN --seed $P/seed.json; echo "exit $?"             # created
HOME=$P/home CORTEX_DATA_DIR=$P/data $BIN --import $P/seed.json; echo "exit $?"           # all «exists»
sed -i '' 's/acceptEdits/fullAccess/' $P/seed.json
HOME=$P/home CORTEX_DATA_DIR=$P/data $BIN --seed $P/seed.json; echo "exit $?"             # exit 2, conflicts ["mode"]
HOME=$P/home $BIN --seed $P/seed.json; echo "exit $?"   # the fake HOME's real folder: refused, exit 1
HOME=$P/home CORTEX_DATA_DIR=$P/data $BIN                                                 # the app lists them
```

The app shows «Cortex repo» in bar 1 and «Dev» in Bots, enabled on it, in «Accept edits», with its
schedule. While that app is open, a seed on `$P/data` is refused («Another Cortex instance … is using the
data folder»). At the end `rm -rf $P`.

### Try T19b by hand

Isolated data, a fake HOME, an area folder in `/tmp` and the **fake** Claude (never the real one):

```sh
P=/tmp/cortex-tauri-t19b-try; rm -rf $P; mkdir -p $P/home $P/data $P/area
printf '# Plan\r\n\r\n- [ ] write the spec\r\n- [x] read the code\r\n\r\nSee [[Notes]], [[notes|the notes]] and [[Nowhere]].\r\n\r\n```ts\r\nconst a = 1 // one\r\n```\r\n' > $P/area/plan.md
printf -- '---\ntitle: Notes\n---\n# Notes\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n' > $P/area/notes.md
shasum $P/area/*.md
HOME=$P/home CORTEX_DATA_DIR=$P/data CORTEX_SECRET_BACKEND=file:$P/secrets.json \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude src-tauri/target/debug/cortex-tauri
```

Add `$P/area` as an area and open `plan.md` in Knowledge (Live). The text is monospaced; the heading is
larger and bold, the tasks are checkboxes, the code block shows only «ts» above highlighted code, the
wikilinks show «Notes» and «the notes» as links and «Nowhere» dimmed. Move the cursor onto a line: its
`#`, `- [ ]`, `[[…]]` come back; into the code block: both fences come back. Click «Notes»: `notes.md` opens
in the tab (front-matter as a quiet block, the table drawn); go back and ⌘-click it: a new tab. Click a
checkbox: `[ ]` ↔ `[x]` in the text. In Settings › Appearance › Editor pick Menlo, a custom family or
another size: every open note changes at once. Quit without editing anything else and run `shasum
$P/area/*.md` again: `notes.md` is identical, `plan.md` differs only in the toggled character (still CRLF,
`hexdump -C $P/area/plan.md | head`). `cat $P/data/tauri-settings.json` shows `editorFont` and
`editorFontSize`. At the end `rm -rf $P`.

### Try T19a by hand

Isolated data, a fake HOME, an area folder in `/tmp`, a fake MCP server script in `/tmp`, the **file**
secret backend (never the Keychain) and the **fake** Claude (never the real one):

```sh
P=/tmp/cortex-tauri-t19a-try; rm -rf $P; mkdir -p $P/home $P/data $P/area
printf '# Alpha\n\nThe left note.\n' > $P/area/a.md
printf '# Beta\n\nThe right note.\n' > $P/area/b.md
cat > $P/mcp.py <<'PY'
import json, sys
for line in sys.stdin:
    m = json.loads(line)
    if m.get("method") == "initialize":
        print(json.dumps({"jsonrpc": "2.0", "id": m["id"], "result": {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}}, "serverInfo": {"name": "fake-docs"}}}), flush=True)
    elif m.get("method") == "tools/list":
        print(json.dumps({"jsonrpc": "2.0", "id": m["id"], "result": {"tools": [{"name": "search", "annotations": {"readOnlyHint": True}}, {"name": "write"}]}}), flush=True)
PY
HOME=$P/home CORTEX_DATA_DIR=$P/data CORTEX_SECRET_BACKEND=file:$P/secrets.json \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=ask \
  src-tauri/target/debug/cortex-tauri
```

Add `$P/area` as an area, open `a.md` in Knowledge. **⌘\** splits right (the new pane shows the same
note; type in one pane and the other follows, one autosave); open `b.md` there. **⌥⌘\** splits the
active pane down; a fifth pane is refused with a hint (at most 2×2). Click a pane or press **⌘⌥←/→**: the
outline moves, and ⌘W / ⌘1…9 / ⌃Tab act on that pane only. Drag a tab onto another pane's strip, onto its
middle (it joins that pane) or onto an edge (a new pane there; the drop zone is highlighted). Drag a
divider (or focus it and press ←/→). Close a pane's last tab: the pane closes. In Settings › Agents › MCP
servers add `fake-docs` (stdio, `/usr/bin/python3`, arguments `-I $P/mcp.py`) on the area, open it from
Knowledge, «Test connection», then **Open in a tab**: a read-only tab «fake-docs · test result» with
«Taken … · from fake-docs» in its header; **Refresh** asks first, like the test, and runs it again. In
**Ask** ask something, then **Open in a tab** under the answer: a read-only Ask answer; Refresh asks the
same question again as a new turn of that Ask chat. Quit and relaunch: the panes, the dividers, the
active pane and every tab come back (a note deleted meanwhile is simply gone). `cat
$P/data/tauri-state.json` shows `knowledgeLayout` next to `tabs`; `ls $P/data/knowledge-snapshots`
the snapshots (closing a snapshot's last tab deletes its file). At the end `rm -rf $P`.

### Try T18d by hand

Isolated data, a fake HOME, two area folders in `/tmp`, the **fake** Claude (never the real one):

```sh
P=/tmp/cortex-tauri-t18d-try; rm -rf $P; mkdir -p $P/home $P/data $P/alpha/notes $P/beta
printf '# Roadmap\n\nfirst line\nThe quasar parser comes next.\nThen the lexer.\n' > $P/alpha/roadmap.md
printf '# Parser\n\nThe quasar parser reads tokens one by one.\n' > $P/alpha/notes/parser.md
printf '# Other\n\nA quasar in beta.\n' > $P/beta/other.md
HOME=$P/home CORTEX_DATA_DIR=$P/data CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude \
  FAKE_CLAUDE_SCENARIO=ask src-tauri/target/debug/cortex-tauri
```

Add `$P/alpha` and `$P/beta` as areas. In alpha's Knowledge pane click **Ask** (next to «Search
knowledge…»): a tab «Ask» opens with what the agent can do. Ask anything (the fake Claude searches
`quasar`, reads the first two items and answers): the answer carries **[1]** and **[2]**; click one and the
item opens in a new tab (the Ask tab stays) at the cited lines: a note in the editor with the lines
selected, a bot memory, chat or Session read-only with a «Cited lines» box. «Earlier questions» reopens a
previous Ask chat; «New question» starts another. Ask chats are not in the Chat list. The call log
`$P/data/mcp-log.jsonl` has a line per `cortex_search` (query length and result count only) and
`cortex_read`. For a bot: create one enabled on alpha only and run it (relaunch with
`FAKE_CLAUDE_SCENARIO=bot_mcp`) with a `FAKE_CLAUDE_MCP` file of
`tools/call` lines (see `scripts/smoke-t18d.sh`): a `cortex_search` on beta answers «Refused: the area
“beta” is outside your scope…». At the end `rm -rf $P`.

### Try T18c by hand

Isolated data, a fake HOME, two area folders in `/tmp`, never the real data:

```sh
P=/tmp/cortex-tauri-t18c-try; rm -rf $P; mkdir -p $P/home $P/data $P/alpha/notes $P/beta
printf '# Roadmap\n\nfirst line\nThe quasar parser comes next.\n' > $P/alpha/roadmap.md
printf 'fn main() { /* quasar */ }\n' > $P/alpha/main.rs
printf '# Other\n\nA quasar in beta.\n' > $P/beta/other.md
HOME=$P/home CORTEX_DATA_DIR=$P/data CORTEX_CLAUDE_BIN=/nonexistent/claude \
  src-tauri/target/debug/cortex-tauri
```

Add `$P/alpha` and `$P/beta` as areas. A couple of seconds after launch (T21a: after the first screen, at
least 2 s after the window) the index builds in the background
(`$P/data/knowledge-index.sqlite` appears). In alpha press **⇧⌘F** (or type in «Search knowledge…» at the
top of the Knowledge column) and type `quasar`: results are grouped (Notes & files, Bot memories, Session &
chat history), the word highlighted in each snippet, only alpha's; the area menu switches to beta or «All
areas» (each row then names its area), the chips filter by source. Return opens the result in a Knowledge
tab with the word selected (⌘Return: a new tab). Create a bot enabled on alpha and write «quasar» in its
memory, or start a chat that mentions it: the next search finds them. Edit `roadmap.md` in another editor
(`echo 'nebula' >> $P/alpha/roadmap.md`): a search for `nebula` finds it within a moment (the area
watcher). The footer shows «Indexing… n of m» with **Stop** while a build runs, then «n items indexed».
Quit, delete `$P/data/knowledge-index.sqlite`, run again: it is rebuilt. With the data folder read-only
(e.g. run a second instance on the same folder) the footer says the index is kept in memory and no file is
written. At the end `rm -rf $P`.

### Try T18b by hand

Isolated data, a fake HOME, the **file** secret backend in `/tmp` (debug builds only: the Keychain is
never touched), a fake MCP server and the fake Claude:

```sh
P=/tmp/cortex-tauri-t18b-try; rm -rf $P; mkdir -p $P/home $P/data $P/area
printf '# Docs\n' > $P/area/README.md
cat > $P/mcp.py <<'PY'
import json, sys
for line in sys.stdin:
    m = json.loads(line)
    if m.get("method") == "initialize":
        print(json.dumps({"jsonrpc": "2.0", "id": m["id"], "result": {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}}, "serverInfo": {"name": "docs"}}}), flush=True)
    elif m.get("method") == "tools/list":
        print(json.dumps({"jsonrpc": "2.0", "id": m["id"], "result": {"tools": [{"name": "search", "annotations": {"readOnlyHint": True}}, {"name": "write"}]}}), flush=True)
PY
HOME=$P/home CORTEX_DATA_DIR=$P/data CORTEX_SECRET_BACKEND=file:$P/secrets.json \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=mcp_ext \
  FAKE_CLAUDE_MCP_TOOLS=mcp__docs__search FAKE_CLAUDE_MCP_COPY=$P/mcp-copy \
  src-tauri/target/debug/cortex-tauri
```

Add `$P/area`, open **Knowledge**, press **+** next to «MCP servers»: name `docs`, command
`/usr/bin/python3`, arguments `-I` and `$P/mcp.py` on two lines, a variable `API_KEY` with «Secret»
checked and any value (use `local`). Save: the entry opens in a tab, the value shows as «•••••• (secret
store)» and is in `$P/secrets.json` only (`grep -r local $P/data` finds nothing). «Test connection» asks
first, then shows «connected» and the tools (`search (read-only), write`). Create two bots enabled on the
area: in each bot's Settings, «MCP servers it can use» lists `docs`; switch it on for one bot only, try
«Read-only». Run both bots (bot menu › Run now): `$P/mcp-copy` shows `docs` in one turn's config only,
with `${CORTEX_MCP_V1}` in place of the value; the entry's «Calls» and the bot's Settings list the
`search` call (no arguments, no result; `$P/data/mcp-log.jsonl`). Settings › Agents › «MCP servers of new
agents» holds the default policy. A new Session lists `docs` with a switch (Claude Code only). At the end
`rm -rf $P`.

### Try T18a by hand

Isolated data, an area folder and a fake MCP server in `/tmp`, a fake HOME, never the real data:

```sh
P=/tmp/cortex-tauri-t18a-try; rm -rf $P; mkdir -p $P/home $P/data $P/area/notes
printf '# Roadmap\n\nNext steps.\n' > $P/area/roadmap.md; printf '# Ideas\n' > $P/area/notes/ideas.md
printf 'import sys\nfor l in sys.stdin: pass\n' > $P/mcp.py
printf '{ "mcpServers": { "fake": { "command": "/usr/bin/python3", "args": ["-I", "%s"] } } }\n' $P/mcp.py > $P/area/.mcp.json
HOME=$P/home CORTEX_DATA_DIR=$P/data CORTEX_CLAUDE_BIN=/nonexistent/claude src-tauri/target/debug/cortex-tauri
```

Add `$P/area` and pick the **Knowledge** tab: on the left, «Notes & files» (Roadmap, Ideas, then «Other
files» with `.mcp.json`), «MCP servers · 1» (`fake`, «stdio · not probed»), «Bot memories · 0», «Session
& chat history · 0». Toggle «Notes | Folders»: the folder tree; quit and restart, the choice stays
(`notesView` in `tauri-settings.json`). Create a bot (All bots › New bot) enabled on the area, start a
chat and send nothing or one message (the fake Claude path does not exist, the turn fails, the chat
stays): the history and the memories fill in. Click `SOUL.md`, the chat and the MCP server: each opens
in a tab with a «Read-only» badge and no editor; «Open the chat» goes to the live chat; on the MCP tab
«Test connection» asks before starting anything. Switch sidebar 2 to Knowledge: the groups move there
and the pane shows only the tabs. Quit and restart: note tabs come back, read-only tabs do not. At the
end `rm -rf $P`.

### Try T17 by hand

Isolated data and an area folder in `/tmp`, a fake HOME, never the real data:

```sh
P=/tmp/cortex-tauri-t17-try; rm -rf $P; mkdir -p $P/home $P/data $P/area
printf '# Sample\n' > $P/area/README.md
HOME=$P/home CORTEX_DATA_DIR=$P/data CORTEX_CLAUDE_BIN=/nonexistent/claude src-tauri/target/debug/cortex-tauri
```

The rail says «Areas» and «Add area»; with none, the page says «No areas yet». Add `$P/area`: the
sidebar reads «area» under its name, the theme picker's label is «Area theme» and right-click › Rename gives a field labelled «Area name»
(both `aria-label`s, read by VoiceOver).
All bots › New bot: the step «Areas» and «What it can do in the enabled areas»; a bot's sidebar shows
«Enabled areas». Settings › Data with a `/tmp` folder: «areas, chats and state are lost…». On disk nothing
changed: `cat $P/data/projects.json`, a bot's `bot.json` still has `enabledProjects`. At the end
`rm -rf $P`.

### Try the tabs by hand (T16a)

Isolated data and a project folder in `/tmp`, a fake HOME, never the real data:

```sh
P=/tmp/cortex-tauri-t16a-try; rm -rf $P; mkdir -p $P/home $P/data $P/notes/sub
for n in one two three four; do printf '# %s\n\nThe %s note.\n' $n $n > $P/notes/$n.md; done
seq 1 400 | sed 's/^/Line /' >> $P/notes/one.md; printf '# Deep\n' > $P/notes/sub/deep.md
HOME=$P/home CORTEX_DATA_DIR=$P/data CORTEX_CLAUDE_BIN=/nonexistent/claude src-tauri/target/debug/cortex-tauri
```

Add `$P/notes` as a project and pick the Files tab. Click `one` in the tree: one tab. Breadcrumbs back
to the tree and click `two`: it replaces `one` in the same tab. ⌘T, then `three`: a second tab; ⌘-hover
a tab for the path and the shortcuts. Scroll `one` (open it again from ⌘P) halfway and select a word,
type in `two` and switch at once with ⌃Tab: the dot shows on `two` until autosave; come back with
⌘1–⌘9: scroll, selection and text are where you left them. Drag a tab, right-click › Pin: it jumps
first with a pin; ⌘W on it only shows «Pinned tab: unpin it to close it»; click the pin to unpin. ⌘W
closes tabs one by one down to the tree, and never the window while the Files pane is visible (the File
menu reads «Close Tab»); on the Chat tab ⌘W closes the window again («Close Window»). Middle-click
closes a tab. Unsaved changes that cannot be saved: open `four`, type, and within a second run
`echo changed outside >> $P/notes/four.md` in another terminal (a conflict banner on that tab only), then
close the tab: Save (write yours over the disk) / Discard / Cancel. Quit
(⌘Q) and run again: the same tabs, pinned first, the same active one; delete a note with Cortex closed
and its tab is simply gone. `cat $P/data/tauri-state.json` shows `tabs` and `file`. At the end
`rm -rf $P`.

### Try T14 by hand

Isolated data and a test repo in `/tmp`, the fake Claude, never the real data:

```sh
D=/tmp/cortex-tauri-t14-try; H=$D-home; P=$D-repo; rm -rf $D $H $P /tmp/.cortex-worktrees/t14-try
mkdir -p $D $H $P && echo "# try" > $P/README.md
env GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 /usr/bin/git -C $P init -q -b main
env GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 /usr/bin/git -C $P add -A
env GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 /usr/bin/git -C $P -c user.name=T -c user.email=t@example.invalid commit -q -m start
HOME=$H GIT_CONFIG_GLOBAL=/dev/null CORTEX_DATA_DIR=$D CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude \
  FAKE_CLAUDE_SCENARIO=ok src-tauri/target/debug/cortex-tauri
```

Add `$P` as a project (name `t14-try`). Open a Claude terminal «in a new Session»: the Session's
Discard and Approve now answer «The worktree is in use by the terminal …» until the terminal is closed.
Open a chat in that worktree, switch it to Edit and send: in the chat's diagnostics the arguments show
`Edit(./**) Write(./**)` and the `.git` deny rules. Quit, edit the chat's file under
`$D/conversations/<project>/<chat>.json` so that `workspace.path` is `$P`, run again: the chat says its
worktree does not match its Session and sending is blocked. At the end
`rm -rf $D $H $P /tmp/.cortex-worktrees/t14-try`.

### Try T13c by hand

Nothing to click: T13c changes only docs and the check. Check the docs and the check itself:

```sh
scripts/check-english.sh --docs     # check-english: ok, N files, no Italian in comments, names or script messages
scripts/check-english.sh --docs --count   # on failure: findings per file
T=/tmp/cortex-tauri-t13c-try; rm -rf $T; mkdir -p $T/tauri/scripts $T/docs
cp scripts/check-english.mjs $T/tauri/scripts/
printf '# Doc\n\nLa cartella dei dati.\n' > $T/docs/a.md
printf '# Doc\n\nFrancesco: «tutto in inglese» (“everything in English”). See [b](b.md) and `passaggio-dati.sh --esegui`.\n' > $T/docs/b.md
node $T/tauri/scripts/check-english.mjs --docs   # exit 1: ../docs/a.md:3 word `cartella`; b.md passes (translated quote, link, code span)
rm -rf $T
```

### Try T13b by hand

Nothing to click: T13b changes no behavior. Check the code and the check itself:

```sh
scripts/check-english.sh            # check-english: ok, N files, no Italian in comments, names or script messages
scripts/check-english.sh --count    # on failure: findings per file
T=/tmp/cortex-tauri-t13b-try; rm -rf $T; mkdir -p $T/scripts $T/src
cp scripts/check-english.mjs $T/scripts/
echo '// Salva la chat sul disco.' > $T/src/a.ts
echo '// Writes `registro/<date>.md` via --esegui.' > $T/src/b.ts
node $T/scripts/check-english.mjs   # exit 1: src/a.ts:1 word `salva`; b.ts passes (backticks, --flag)
rm -rf $T
```

To see that stored values did not move, run any smoke (`scripts/smoke-t7.sh` writes a run whose
notary still says `"kind":"giro"`, `"passo"`, `"cancello"`), or open old data with the app as in «Try
T13a by hand».

### Try T13a by hand

Isolated data in `/tmp` (never the real folder), a fake HOME, the fake Claude:

```sh
P=/tmp/cortex-tauri-t13a-try
mkdir -p $P/home $P/sample/notes && echo '# Sample' > $P/sample/CLAUDE.md
HOME=$P/home SHELL=/bin/sh CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=ok \
  FAKE_CLAUDE_LOG=$P/fake.log CORTEX_DATA_DIR=$P/data src-tauri/target/debug/cortex-tauri
```

Add `$P/sample` as a project and walk: rail (Attention, Running, Projects, Bots, All, New bot, Add
project, Settings), the tabs Chat · Terminal · Files · Agents, a new chat (send «hello»: the fake
answers), the mode menu (Read · Plan · Edit), a terminal, the files, the agent map and the
Marketplace, New session (the folder is not a git repository: the page says so in English),
Attention, Running, All bots, New bot (templates Tester, Reviewer, Documentarian, Blank), every
Settings tab. Old Italian data (chat titles, messages, notary entries of old runs) is shown as it is;
the interface around it is English. At the end `rm -rf $P`.
### Try T12 by hand

Isolated data in `/tmp` (never the real folder), fake Claude, a git repo in `/tmp`:

```sh
P=/tmp/cortex-tauri-t12-try
mkdir -p $P/home $P/alfa && echo '# alfa' > $P/alfa/README.md
git -C $P/alfa init -q -b main && git -C $P/alfa add -A && \
  git -C $P/alfa -c user.name=Test -c user.email=test@example.invalid commit -q -m start
echo '{"jsonrpc":"2.0","id":20,"method":"tools/call","params":{"name":"cortex_start_session","arguments":{"projectID":"<PROJECT ID>","prompt":"fix the tests [scenario:slow]"}}}' > $P/mcp-in.jsonl
run() { HOME=$P/home SHELL=/bin/sh CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=bot_mcp \
  FAKE_CLAUDE_LOG=$P/fake.log FAKE_CLAUDE_MCP=$P/mcp-in.jsonl CORTEX_DATA_DIR=$P/data \
  src-tauri/target/debug/cortex-tauri }
run
```

Add `alfa` as a project, copy its id (Settings › Data shows the folder; `projects.json` has the id)
into `mcp-in.jsonl` in place of `<PROJECT ID>`. New bot from «Tester», mode «Accept edits» (the card
says Sessions wait for approval except in «Full access»), enable it on alfa, «Run now». Attention
shows «… wants to start a Session in alfa: fix the tests [scenario:slow]» with Approve and Reject;
`git -C $P/alfa worktree list` still shows one folder. Approve: «Running» shows the Session for ~2 s,
«by bot <name>» (click it: the bot opens), «alfa · cortex/<slug> · for 1 s». Open a Claude Code
terminal: «Claude Code», «by you», «alfa · project folder». Hover the «Running» icon in bar 1 for the
summary; «Group by who started it» on the page. At the end `rm -rf $P $P/../.cortex-worktrees/alfa`.

## Who started what (T12)

- **Model** (`src-tauri/src/running.rs`): `RunningItem` gains `startedByName` (string or null; null
  only for `user`) and `workdir` (`{ kind: "project" | "session", path, sessionSlug }`, null for a
  bot turn, which runs in the bot folder). In memory only, as before; `ipc-samples/running.json`
  updated. A `Namer` installed by the app resolves names when the list (or the recent list) is read,
  never in `start` (a pipeline run registers its item under its own lock, and the namer reads the
  run). Order: the namer's current name, else the name given at start (schedule time), else a generic
  label («a bot», «a chat», «a pipeline»…).
- **Starter audit** (every place that starts something), tested in
  `tests/t12_running_bot_sessions.rs::starter_audit_every_start_path`:
  - chat turn you send, Retry, «Restart with a summary», a resent turn after Allow → `User` (your
    actions); a chat turn sent by a bot (`cortex_send_to_chat`) → `Bot{id}` (`ChatStore::send_by`);
  - a message in a bot's own chat → `User` (you wrote to the bot);
  - terminal you open, Reopen, T11 «reopen live terminals», «Continue in terminal» → `User` (your
    click; the continued terminal's title already is the chat's, so «from chat» would repeat it);
    terminal opened by a bot (`cortex_open_terminal`) → `Bot{id}` (`OpenSpec.started_by`, first start
    only);
  - Session you start → `User`; Session started by a bot (directly in «Full access» or on Approve) →
    `Bot{id}` (`SessionStore::start_by`), first agent turn only: follow-ups and retries are `User`;
  - bot turn: «Run now» and chat → `User`, schedule → `Schedule` named by its cron time («0 9 * * 1-5»
    → «9:00», other crons verbatim), task from a bot → `Bot{from}`, task result → `Bot{self}`,
    pipeline step → `Pipeline{run}` with the node, named «<pipeline>, step N» (N = position of the
    node) while the run is live;
  - pipeline run started from the UI → `User` (`pipeline_commands.rs`: only the UI starts runs);
  - «Recent runs» of the agentic map: a Session's starter is the one known in this app run, else the
    bot that recorded it in `launchedSessions`, else `User`.
- **UI** (`src/attention/RunningList.tsx`, `model.ts`, `navigate.ts`): line 1 `runningTitle` (drops a
  repeated part), line 2 `startedByText` (a button when there is a source: bot → the bot, chat → the
  chat, pipeline → the run on the Agents tab, schedule → the bot's settings; plain text for you and
  agents), line 3 `whereText` + «for N min». Strings in `src/ui/labels.ts`: navigation-like labels in
  `L` (sentence case, checked by the T9 test), sentence fragments in the new `P`, composed ones in `T`.
- **Proposals** (`src-tauri/src/bots/mcp.rs`): `decide(StartSession)` is `Propose` unless «Full
  access»; not enabled → `Deny` (unchanged). Same file `proposte.json` and fields; one new optional
  field `taskID` (the task the bot was on: on Approve the Session is linked to it). Dedupe for a
  Session: same project + same full prompt + same agent (default `claude`); for other tools the action
  text, as before. Approve/Reject keep recording the decision under the lock before acting.


## Knowledge (T18a)

- **Where**: the Knowledge pane (`src/files/FilesPane.tsx` `KnowledgePane`: the source column, then the
  T16a tab strip and the open item) and sidebar 2's Knowledge tab (area and bot). The groups are
  `src/files/KnowledgeSources.tsx`; read-only items are `src/files/ItemView.tsx`; their store is
  `src/state/knowledge.ts` (sources per place, items read, folded groups in memory).
- **Sources**: Notes & files come from `scan_files` (the same tree as before), MCP servers from
  `scan_agentic` (listed, never started; «Test connection» is `probe_mcp` after the inline confirmation,
  stdio only, as in the agentic map). Bot memories and history come from Rust
  (`src-tauri/src/knowledge.rs`): `knowledge_sources(projectId)` lists, `read_knowledge(projectId, itemRef)`
  reads one item. Bots: not archived and enabled in the area (a bot's own place: that bot only, its
  memories and no history). Files: `SOUL.md`, `MEMORY.md`, `istruzioni/*.md` (one level, `.md`, not
  hidden, not a link); anything else is refused as not found. Chats are read as they are
  (`ChatStore::read_only`: the copy in memory, else the file read without fixing an interrupted turn, so
  nothing is written); Sessions from `sessions.json`, with the diff read by git only if the worktree is
  there and the Session is not merged. Text over 2 MB is cut.
- **References**: `memory:<BOT-ID>:SOUL.md`, `memory:<BOT-ID>:istruzioni/<name>.md`, `chat:<CHAT-ID>`,
  `session:<SESSION-ID>`, and `mcp:<server id>` for an MCP tab (UI only). They are stable and scoped to
  the place: the same references will serve `cortex_read` (T18d).
- **Read-only**: `KnowledgeDoc.readOnly` is always `true` (the TS validator refuses anything else); the
  module has no write function and does not touch `WriteGate`; the item tab has no editor. Rust tests
  (`tests/t18a_knowledge.rs`) check that listing and reading every item leaves the files byte- and
  mtime-identical and that references out of the place are refused.
- **Tabs**: a tab is `{ id, path, pinned, item? }`; `tabKind` says `note | file | memory | chat | session |
  mcp` (`src/files/tabs.ts`, ready for T19a's typed tabs). Item tabs follow the note rules (one tab per
  item, they replace a clean note, ⌘-click opens a new tab). **Restore**: item tabs are not saved in
  `tauri-state.json` (they have no path), so they are dropped on restart; note tabs come back as in
  T16a. No new key on disk.
- **No new files on disk**: no migration; the only new things are two IPC commands and their samples
  (`ipc-samples/knowledge-sources.json`, `knowledge-docs.json`).

## Attachments in area and bot chats (T22f)

**Where the copies go.** Area chat: `<data>/attachments/<CHAT-ID>/<name>`; bot chat:
`<data>/bots/<slug>/attachments/<CHAT-ID>/<name>` (the chat id upper-case, as the chat files). A file is copied
when it is added (the chips are real copies; × deletes an unsent copy, never a sent one), byte for byte, through a
temporary file in the same folder, given its final name at the end with a hard link (which fails if the name
exists, so two attaches at once never overwrite each other); the source is opened read-only and never modified.
The attachments folder and every folder above it inside the data folder must be real folders (a link planted
there, say by a bot in its own folder, is refused), and a copy is read back (thumbnail, viewer) only without
following a link and only if it is still the file checked. Refused,
with the reason in English under the composer: a symlink (`symlink_metadata` on the source, and the target is
checked inside the attachments folder after sanitising), a folder or anything that is not a regular file, a file
over 20 MB, the 11th file of a message. Names: only the last path component, control characters, `/`, `\` and `:` removed, leading dots and spaces trimmed (empty → `attachment`),
at most 120 bytes, a collision becomes `name 2.ext`, `name 3.ext`…; a pasted image is `pasted-YYYYMMDD-HHMMSS.<ext>`,
the extension from its bytes (PNG, JPEG, GIF, WebP, TIFF, HEIC; anything else `.png`) so name, MIME type and content
agree.
Chats are archived, never deleted, so the attachments of an area chat stay; deleting a bot moves its whole folder,
attachments included, to the Trash.

**The message form.** The user message gains an optional key (absent when there are none, so a chat without
attachments is written exactly as before; an older chat file reads unchanged; Swift's synthesised `Codable` ignores
the key: a chat rewritten by the Swift app loses it, the copies stay on disk):

```json
{ "id": "…", "role": "user", "text": "What is in the screenshot?", "date": "…", "status": "complete",
  "attachments": [ { "name": "screen shot.png", "path": "attachments/8C1CC2B5-…/screen shot.png",
                     "size": 48213, "mime": "image/png" } ] }
```

`path` is relative to the data folder (bot chats: `bots/<slug>/attachments/<CHAT-ID>/<name>`). Sample:
`ipc-samples/chat-attachments.json` (also an `attachOutcome` with `added` and `refused`). **The prompt** sent to the
turn (and rebuilt the same way by Retry, «Restart with summary» and «Allow and retry», keeping only the entries that
still resolve to a copy: an edited chat file cannot point the turn elsewhere) is the text, a blank line and:

```
Attached files (read them with the Read tool):
- /…/attachments/8C1CC2B5-…/screen shot.png (image/png, 47 KB)
```

A message with only attachments is allowed (the prompt is the block alone; the chat title is the first file's
name). `@cortex` one-shots refuse attachments.

**The flags: `claude --help` read, no flag assumed.** Read on Claude Code 2.1.340 (the installed `claude`, `--help`
only, never run otherwise): `--add-dir <directories...>` «More directories Claude can access» (as the help words it) is the
one used; `--allowedTools` / `--disallowedTools` take a comma- or space-separated list with patterns in
parentheses. There is **no local-image flag**: `--file <specs...>` is «Files to download at startup. Format:
file_id:relative_path» (the Files API, not a local file), so images go by path like every other file (§6.4)
and Claude Code's `Read` opens them as images. An area turn with attachments gets, for every existing
`attachments/<CHAT-ID>` folder referenced by the chat's messages (resolved: Claude Code matches its rules on the real
path, `/tmp/…` is `/private/tmp/…`), `--add-dir <that folder>` and
` Edit(/<folder>/**) Write(/<folder>/**)` appended to its `--disallowedTools` value (the `//` prefix means an
absolute path in Claude Code permission rules: from Claude Code's permission documentation, not shown by
`--help`, so an inference here; the read-only and plan modes have no `Edit`/`Write` anyway). A bot turn runs with
the bot folder as its directory, so its attachments are already inside it: no extra flag. Without attachments
nothing is added: every chat and bot argv test is unchanged and green.

**Which turns may read the files (`Read`)** — and so where 📎, drop and paste work:

| Turn | Tools | `Read` | Attachments |
|---|---|---|---|
| Area chat, read-only mode | `Read Glob Grep` | yes | yes (`--add-dir` on the folder) |
| Area chat, plan mode | `Read Glob Grep` (`--permission-mode plan`) | yes | yes |
| Area chat, edit mode | `Read Glob Grep Edit Write` | yes | yes (`Edit`/`Write` denied on the folder) |
| Claude Code bot chat (every bot mode) | `Read Glob Grep` + its `cortex_*` server | yes | yes (folder inside the bot's) |
| Ask (`Ask` tab of an area) | `--tools ""` | no | disabled: «Ask reads only the area’s knowledge» |
| The Cortex chat (home) | `--tools ""` | no | disabled: «The Cortex chat does not take attachments» |
| Qwen Code bot or area chat (T32a) | `read_file` (probe `fileRead` = yes, T31a) | yes | yes: bot, the folder is inside the bot's; area chat, `--include-directories <folder>` |
| Codex bot or area chat | read-only sandbox; `fileRead` not probed (no real `codex` may run) | not verified | disabled: «This engine has no verified file read» |
| Grok bot or area chat (does not run) | `fileRead` to verify (signed out in the probe) | — | disabled: same |
| Any chat, data folder read-only | — | — | disabled: «The data folder is read-only» |

The backend refuses the same cases (a stale UI cannot get around it): for bots and (T32a) for area chats on another
agent it decides on the engine's `capability(p).file_read` (`attachments::engine_reads_files`), not on whether a
binary resolves. A bot not loaded yet, or capabilities not loaded yet, count as «not verified» in the UI (only
Claude Code is on without them).

**Paste of files (T32a).** ⌘V in the composer of an area or bot chat is decided at once from the clipboard's types:

- **text only** (no `Files`, no `image/*`): the default paste, unchanged; nothing is asked of Rust;
- **image bytes without `Files`** (T32b): a screenshot; the T22f bytes path at once, no native read;
- **files or an image**: `preventDefault`, then `paste_attachments(projectId, chatId, pending, names)`: Rust reads the
  pasteboard itself (`src/chat/pasteboard.rs`, trait `Pasteboard`; macOS: `NSPasteboard` through `objc2-app-kit`
  in `src/platform/pasteboard.rs`; elsewhere an empty list) — the `public.file-url` of each item, a Finder file
  reference (`file:///.file/id=…`) resolved to its path; `file:` URLs only (host empty or `localhost`), percent-
  decoded, absolute, a folder's trailing `/` dropped (so a link to a folder is seen as the link), each once. The page
  never sends a path. The files go to the **same** copy code as a drop and 📎 (`ChatStore::copy_sources`: byte for
  byte, symlinks and folders refused with the reason, ≤ 20 MB, sanitised names, collisions suffixed) and come back as
  the T22f `AttachOutcome`. `pending` = the chips already waiting: past 10 with them, the rest is refused **by name**
  («z.png: At most 10 files in a message.»). The chat's own checks (Ask, Cortex chat, engine, read-only) run before
  the pasteboard is read. T32b: the read runs on the main thread and reads the data of the items whose **types**
  include `public.file-url` only; such an item that cannot be read, resolved or parsed is refused by name («The file
  is no longer available.»), never dropped; every one refused by the system (System Settings «always deny», or no
  data behind the type) → «Cortex may not read the clipboard.». `names` = the file names the paste event shows (its
  files, the text lines, the last segment of its `file:` URLs, in both Unicode forms): a pasteboard file whose name
  is not among them is refused («Not in the paste.»), so a pasteboard changed between ⌘V and the read adds nothing.
  The same file reached by two paths is copied once (its identity, also for a drop).
- **File URLs win**: a Finder copy also carries the file's icon as an image and the names as text; when Rust finds
  ≥ 1 file URL only the files are attached (no icon chip, no text inserted). With **no** file URL the page takes
  today's path: each `image/*` file as bytes (`attach_pasted`, `pasted-<yyyyMMdd-HHmmss>.<ext>`); neither: «Drag the
  file instead».

**The prompt per engine.** Claude Code keeps T22f's block («Attached files (read them with the Read tool):», argv
byte-identical: `--add-dir` for an area chat). Another engine gets «Attached files (read them with your file
tool):» and the same lines; an area chat on Qwen Code passes each attachments folder with `--include-directories`
(the flag of its «Engines» row; a path with a comma or edge spaces cannot be passed and is named in its system
prompt instead). Codex is not enabled (its `fileRead` is not probed); Grok is not enabled (`fileRead` to verify;
no `--add-dir` was read in its help, so its folders would only be named in `--rules`).

**Francesco's clipboard is never touched by tests.** Rust tests use `FakePasteboard`; the smoke uses a private named
pasteboard (`CORTEX_PASTEBOARD_NAME`, honoured only in debug builds and only for a name starting with
`cortex-smoke-`, T32b),
written and then released by the app, and checks that the general pasteboard's `changeCount` is the same before
and after (from inside the app and from the script, `osascript` reading the count only).

**To check by hand (Francesco).** `CORTEX_SMOKE=pasteboard-dump src-tauri/target/debug/cortex-tauri` (debug build;
exits before opening any data folder or window) prints one line with the general pasteboard's **item types and
counts only, never contents**: copy several images in Preview, in Safari, and with the screenshot tool (⌘⇧4 with
⌃ to copy), run it after each, and see whether more than one item or a `public.file-url` arrives. Also: on recent
macOS a program reading the pasteboard may show a «paste from another app» prompt; the read happens right after ⌘V,
in the app, but whether macOS counts it as user-initiated is to be seen.

**T32a acceptance criteria and their tests.**

| Criterion | Test |
|---|---|
| 3 file URLs → 3 byte-identical copies, sources untouched | `tests/t32a_paste.rs` `three_file_urls_three_identical_copies_sources_untouched` |
| A symlink and a folder refused with their reasons | `a_symlink_and_a_folder_are_refused_with_their_reasons` |
| 12 files → 10 added, 2 refused by name | `twelve_files_ten_added_two_refused_by_name` |
| 8 pending chips + 3 pasted → 1 refused | `eight_pending_chips_and_three_pasted_one_refused`; vitest t32a `8 chips pending…` |
| A URL other than `file:` ignored; a percent-encoded name decoded and sanitised | `non_file_urls_ignored_and_a_percent_encoded_name_decoded_and_sanitised`; `chat::pasteboard` unit tests |
| `attachments_target` iff `fileRead` = yes, every `Provider`, bots and area chats | `attachments_follow_each_engines_file_read` |
| Claude argv and prompt block as in T22f | `a_claude_area_chat_keeps_the_t22f_prompt_block`; `t22f_attachments.rs` unchanged and green |
| Another engine: generic block, its own flag | `a_qwen_area_chat_reaches_its_attachments_with_include_directories` |
| A Finder paste: N chips, no icon chip, no «Drag the file instead», no text | vitest t32a `a Finder paste asks Rust…` |
| A pasted image with no file URL works as today; a text-only paste asks nothing | vitest t32a; vitest t22f unchanged |
| Disabled reason per engine | vitest t32a `the reason follows each engine’s fileRead…`, Qwen bot, Codex and Qwen area chats |
| Smoke: bot and area chat, both paths and SHA-256, general pasteboard untouched | `scripts/smoke-t32a.sh` |

**Known limit.** A chip's copy exists from the moment it is added: if the app quits before Send, the copy stays in
the chat's folder (never deleted with the chat, as chats are archived), and the chat's next area turn can read it
through `--add-dir`, being in that folder. × removes it (also after the bot's engine changed).

**The transcript.** Under the user's bubble: images as thumbnails (the bytes of the local copy through
`read_attachment`, at most 20 MB, shown as a `data:` URL: the CSP and the closed asset protocol are not widened;
never a network URL), other files as name · size. Click: an image opens a viewer (Esc closes); a text or Markdown
file opens an item tab (kind `attachment`, restored on restart only if the copy still exists); anything else
«Show in Finder» (`open -R`, the right-click menu too). A copy gone from disk shows «File no longer available».

**New IPC commands**: `attach_files(projectId, chatId, paths)` and `attach_pasted(projectId, chatId, data)`
→ `AttachOutcome { added, refused: [{ name, reason }] }`; `discard_attachment`, `read_attachment(path)` (raw
bytes), `attachments_exist(paths)`, `reveal_attachment(path)`; `send_message` gains an optional `attachments`
(relative paths, checked again: inside this chat's folder, ≤ 20 MB, ≤ 10).

**Acceptance criteria and their tests.**

| Criterion | Test |
|---|---|
| Copy byte-identical, source unchanged, never moved | `tests/t22f_attachments.rs` `copy_is_byte_identical_and_leaves_the_source`; smoke-t22f (hash and mtime of the sources) |
| Names sanitised, collisions suffixed | `names_are_sanitised_and_collisions_suffixed` |
| 21 MB and the 11th file refused with a reason | `limits_21_mb_and_the_11th_file_are_refused`; vitest t22f `limits…` |
| Symlinks, folders, paths outside refused | `symlinks_folders_and_paths_outside_are_refused`, `links_planted_on_the_way_are_refused_and_reads_are_capped` |
| Two attaches at once never overwrite a copy | `concurrent_attaches_never_overwrite_each_other`; vitest t22f `two attaches at once never pass 10 chips…` |
| Prompt block, the turn reads every path, retry rebuilds it | `message_form_and_the_turn_reads_every_path`; smoke-t22f (`pathsArrived` 4, `identical` 4) |
| `--add-dir` only with attachments, argv identical without | `area_argv_gains_add_dir_only_with_attachments`; every existing argv test unchanged |
| Optional key round-trips, old chat file reads | `the_optional_key_round_trips_and_an_old_chat_file_reads`; `tests/ipc_samples.rs` `chat_attachments`; vitest `ipc.test.ts` T22f sample |
| Ask, Cortex chat, read-only refused; × discards | `ask_cortex_read_only_and_discard`; vitest t22f reasons, read-only, Ask |
| Bot attachments in the bot folder, to the Trash with it | `bot_chat_attachments_live_in_the_bot_folder_and_go_to_the_trash_with_it` |
| Codex / Qwen / Grok bot refused, Claude Code bot on | `a_bot_on_an_engine_without_verified_file_read_refuses`; vitest t22f Codex bot, Claude Code bot |
| The Cortex chat refused | `the_cortex_chat_refuses_attachments`; vitest t22f `the Cortex chat: 📎 off with why` |
| Picker, drop, paste, «Drag the file instead», chips | vitest t22f |
| Thumbnails, name · size, missing file, viewer, Show in Finder, Markdown tab | vitest t22f; smoke-t22f (thumbnails after the relaunch) |

**Deviations from the T22f spec.** (1) A file that is neither an image nor text opens «Show in Finder» rather
than an app (no external app is launched by Cortex). (2) The Cortex chat (home) has no `Read`, so its 📎 is
disabled like Ask's. (3) Codex and Qwen bots are disabled: their file read is not verified by the probe. (4) Files
are copied when added, not at send: the chips are the copies and × deletes them.

## Pipeline states, zoom and the agent popover (T22e)

**The `states` format** (all optional, additive: a pipeline without these keys is read and written exactly as
before). At the top `states: [{ "id", "label", "description"? }]`, the first one is the initial state; on any node
`from` and `to` (state ids: the state it starts from, the state it leads to when it passes); on a gate also
`onReject` (where a rejection sends the run). Example (an excerpt of
`src-tauri/tests/fixtures/pipelines/fonderia-states/pipeline.json`):

```json
{
  "states" : [
    { "id" : "idea", "label" : "Goal and constraints", "description" : "spec.md holds the goal; nothing is planned yet." },
    { "id" : "planned", "label" : "Plan written" },
    { "id" : "validated", "label" : "Plan validated" }
  ],
  "nodes" : [
    { "id" : "plan", "kind" : "step", "actor" : { "type" : "agent", "agentId" : "AIPlanner" }, "from" : "idea", "to" : "planned" },
    { "id" : "g-valida", "kind" : "gate", "schema" : "HITL", "owner" : { "type" : "user" }, "from" : "planned", "to" : "validated", "onReject" : "idea" }
  ]
}
```

- **Validation** (`model::validate_states`): an unknown state id in `from` / `to` / `onReject`, two states with
  the same id, a state that cannot be reached from the first one (a transition without `from` may fire from
  anywhere), states named on nodes when the pipeline declares none. All **warnings**: `PipelineView.warnings`
  (new, the board shows them under itself), «Read with AI» lists them among the weaknesses; they never block
  saving, Accept or a run (`validate` is unchanged).
- **Implicit states** (`src/pipelines/states.ts`, only in the UI, never written): «Start», «after <node>» for each
  node in handoff order, «Done»; a node's transition starts from «after» each node that hands off to it (several
  for parallel handoffs), the nodes that hand off to nobody lead to «Done». The history is read from the passing
  notary entries (a step handing off, a gate that passes); «Done» when the run is done.
- **The notary.** When a declared transition happens, the entry that records it carries `state: { "from"?, "to" }`:
  a step that hands off (`to`; a step **corrected** after a challenge records none: it re-reaches a state already
  reached, and would otherwise move the current state backwards), a gate approved, passed at the HOTL timeout or a COMMAND exiting 0 (`to`), a gate
  rejected by you or by its command (`onReject`). The «waiting» entry carries none; pipelines without `states`
  never write it. In the hash, `state` is the last field of `Body` and is **skipped when absent**, so older
  entries hash exactly as before: `tests/fixtures/pipelines/notary-t7/notary.jsonl`, written by the T7 code,
  verifies (and re-serialises byte for byte); tampering or removing a `state` breaks the entry.
- **Current state** of the selected run: the `to` of the last recorded transition (the initial state if none).
  With parallel branches this is the latest one reached; the diagram also marks every state passed through. A
  run that predates the declared states (a node with a `to` passed, nothing recorded) highlights nothing and says
  so. In implicit mode a corrected step is not a new transition either.
- **The view.** «Agents · States» above the board. The States diagram lays states out by the longest path from
  the initial state; agents (and gates) are labelled transitions (buttons: an agent's opens its popover, a gate's
  the Inspector), a rejection is a dashed red arrow back, a node whose `from` equals its `to` (a reviewer that
  leaves the state as it is) a small loop under its state. A transition without `from` (valid from any state)
  is drawn from the initial state. The state history (when, which agent, outcome, from →
  to) sits beside the timeline in the States view.
- **Zoom and pan** (`src/pipelines/ZoomBoard.tsx`, both views): the board keeps HTML buttons over an SVG layer;
  one CSS `translate(…) scale(…)` on that layer (vector, re-rasterised: text stays crisp). Wheel zooms around the
  pointer; a pinch is handled both as a wheel with ctrlKey (Chromium) and as WebKit's `gesturestart` /
  `gesturechange` (`scale`), which is what the macOS WebView sends; the zoom of a wheel or pinch gesture is
  remembered when it settles (200 ms), the buttons and keys at once; dragging the background pans (not from a node);
  − / % (back to 100 %) / + step through 25, 33, 50, 67, 75, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400 %;
  **Fit** puts the whole board inside the viewport, at most 100 %, centred (a board wider than four viewports stays
  at 25 %); ⌘+ (or ⌘=), ⌘− and ⌘0 are handled by the board only when it or a node in it has focus, and stop there
  (the app's other shortcuts are untouched elsewhere). The viewport is 260–600 px high.
- **Remembered per pipeline**: `tauri-state.json`, per place, `pipelineViews: { "<pipeline id>": { "zoom"?: 25–400
  (percent), "mode"?: "agents" | "states" } }` (the pattern of T22d: optional, sanitised one value at a time, a zoom
  outside the limits clamped, an unknown mode dropped, at most 64 pipelines per place, the first 64 by id; an older file reads unchanged).
  The pan is not remembered.
- **The agent popover** (`src/pipelines/AgentPopover.tsx`): clicking an agent or bot node, or Enter on it (handled
  on keydown, so the native click does not toggle it back), opens a dialog anchored under the node (it follows
  zoom and pan); a second click on the node closes it; Esc and a click outside close it; Tab cycles inside; the
  focus goes back to the node. Content: name, role, description, platform and model, permission mode, tools, MCP
  servers (the `mcp__<server>__…` tools and the `mcpServers` frontmatter key, read with the agent's detail), the
  source file with «Open» (the agent's page) — for a bot: its role, platform, model and permission mode from
  `bot.json`, «Open» selects the bot; the role in this pipeline (input and output states, «if rejected», gates it
  feeds); for the selected run its state, executor, start and end, the last three notary entries. «More details»
  opens the side Inspector, which stays as it was for gates.
- **«Read with AI»** asks for optional states and sends the existing ones (ids, labels, each node's `from` / `to`
  / `onReject`) in the prompt. The proposal keeps existing **node** ids as before; a proposed state with the label
  of an existing one takes its id back; a proposed state with an existing id is that state, relabelled, unless
  another proposed state took the id back by label (then it is suffixed); the nodes' `from` / `to` / `onReject`
  follow. A proposal **without** states keeps the existing states and the transitions of the nodes that kept
  their id, so an AI that ignores states cannot delete them on Accept. The proposal card lists the proposed
  states, marking the new ones and the removed ones. Still only a proposal.

**Tests** (each fails without the change it proves):

| Criterion | Test |
| --- | --- |
| Old pipeline loads, validates, saves byte-identical (to the T7 code's bytes) | `tests/pipeline.rs` `t22e_old_pipeline_loads_validates_and_saves_byte_identical` (golden `fixtures/pipelines/fonderia-saved-t7.json`, written by the pre-T22e code) |
| Model with states round-trips | `t22e_pipeline_with_states_round_trips_and_validates_without_warnings` |
| Warnings, never blocking | `t22e_state_problems_are_warnings_never_blocking`; vitest t22e `validation warnings are shown and do not block Start` |
| Old notary verifies; new entry with a state verifies; tampering breaks it | `t22e_old_notary_chain_still_verifies`, `t22e_notary_state_is_hashed` |
| Runs record transitions (step, gate yes/no, HOTL timeout); none without states | `t22e_run_records_state_transitions_in_the_notary`, `t22e_rejected_gate_records_on_reject_and_hotl_timeout_records_to`, `t22e_without_states_no_entry_carries_a_state`, `t22e_fonderia_with_states_up_to_the_first_hitl_gate` |
| «Read with AI» proposes states, ids unchanged | `t22e_read_with_ai_proposes_states_and_keeps_existing_ids`, `t22e_read_with_ai_sees_the_existing_states_and_keeps_them` (prompt, relabel, a proposal without states); vitest t22e `«Read with AI» shows the proposed states…` (and T7's `read_with_ai_valid_proposal_existing_ids_unchanged_and_weaknesses`, still green) |
| A correction after a challenge does not move the state back | `t22e_a_correction_after_a_challenge_records_no_new_transition`; vitest t22e `a step corrected after a challenge…` |
| `pipelineViews` round trip, older file, sanitising | `tests/t22e_board_state.rs` (4 tests), `ipc_samples.rs` `pipeline_samples` |
| Implicit derivation, declared history, current state | vitest t22e `states model` (3 tests) |
| The toggle (and remembered across a launch) | vitest t22e `the «Agents · States» toggle…`, `the history lists each transition…` |
| Zoom limits, shortcuts only with focus, Fit, wheel, pan | vitest t22e `zoom` (5 tests), `a WebKit pinch…`, `Fit gives exactly the fitted transform…` |
| Popover open/close/focus, Enter, click outside, content from an agent file and from a bot | vitest t22e `agent popover` (5 tests), `a step node says it opens a dialog…`, `the popover finds an agent by its file name too…` |
| Runs that predate the states; self-loops | vitest t22e `a run that predates the declared states…`, `a node that leaves its state as it is…` |
| Live, end to end | smoke `scripts/smoke-t22e.sh` |

**Deviations from the T22e spec.** (1) Only **declared** transitions are written to the notary; implicit states
are derived in the UI from the existing entries (writing implicit ids would add a field to every run of every
older pipeline for no gain). (2) «Byte-identical» is measured against what the T7 code wrote when saving (it
already added defaults such as `control: "IN"` to the hand-written fixture), with a golden file generated by the
pre-T22e code; the original Fonderia fixture is unchanged. (3) The state history is shown in the States view
only (the Agents view keeps its T7 layout). (4) The current state with parallel branches is the latest one
reached. (5) Fit never zooms above 100 % and cannot go under 25 %, so a very wide diagram (the Fonderia's 13
states in the smoke's window) fits only as far as 25 % allows. (6) The WebKit pinch handler is covered by a
Vitest case that replays the events; it was not tried with a real trackpad in the app (the rules forbid driving
the app by hand here). (7) The wheel always zooms over the board, as the spec says; scrolling the page past it
needs the pointer outside the board. (8) Rolling back to a pre-T22e build: it drops `state` when parsing an
entry and so reports every entry that carries one as altered; older chains are not affected. (9) The two
compatibility fixtures (`fonderia-saved-t7.json`, `notary-t7/notary.jsonl`) were produced by running the
commit before T22e (`61e5309`) in a temporary worktree under /tmp, then copied in.

## Reopen where you left off for every view (T22d)

**The audit** (8–9 Dec 2026, on the T22c code, every row proved by a test, not by reading the code). «Before»
is what the code did when the round began; «Saved» and «Restored» are the state after the round. Every row is
now «yes» (or «by design» where T11 decided so), with the test that fails if it breaks.

| Place or view | Before | Saved | Restored | Proved by |
|---|---|---|---|---|
| Window size, position, maximized, full screen (`window`) | yes | yes | yes | `window_geometry.rs` `saved_geometry_applies_as_it_was`, `unplugged_screen_centres_on_main_and_shrinks`, `maximized_and_full_screen_stay`; smoke-t11 `windowRestored`; smoke-t22d (whole file) |
| Last place: an area, a bot, All bots, Attention, Running (`location`) | yes | yes | yes | t11.test `the saved project is gone…`, `the saved bot is gone…`; t22d.test `each area and bot keeps its own pane; bots, Attention and Running come back as the last place`; smoke-t22d (a bot as last place) |
| Last place: the Cortex chat (T23b) | **no** | yes (`cortexChat.open`) | yes | t22d.test `gap 7` (both tests) |
| The pane each area and bot had (`pane`, a bot's Settings too) | yes | yes | yes | t11.test `A on Terminal with T, B on Files with F…`; t22d.test `each area and bot keeps its own pane…`; smoke-t22d |
| The open chat of an area or bot (`chatID`) | yes | yes | yes | t11.test `the saved chat exists: that one reopens…`, `the saved chat was deleted → the last active one`; smoke-t22d (the bot's older chat, not its newest) |
| The Cortex chat's conversation | **no** (the newest opened) | yes (`cortexChat.chatID`) | yes | t22d.test `the Cortex chat on an older conversation: after a restart, the same` |
| The chat's scroll: at the bottom | — | by design not saved (T11: «the chat reopens at the bottom») | yes | t22d.test `the restored chat opens at the bottom`; smoke-t22d `dom.bot.chatAtBottom` |
| The selected terminal (`terminalID`) | yes | yes | yes | t11.test `A on Terminal with T…`, `the saved terminal was closed → Terminal tab with the list`; smoke-t22d |
| Terminals come back paused, none restarts; «Reopen the terminals that were live» | yes | yes (`liveTerminals`, Rust) | yes | t11_ripresa.rs `switch_off_zero_processes_after_start_and_open`, `switch_on_cap_1_only_the_most_recent_starts_with_resume`; smoke-t11; smoke-t22d `processesStarted: 0`, `pausedRestart: 1` |
| The open Session (`sessionID`) | yes | yes | yes | t11.test `the saved Session is still open → it reopens`, `…merged (or discarded) → Chat tab`; smoke-t22d (gamma on its Session) |
| The file in the pane, the file beside the chat (`file`, `sideFile`) | yes | yes | yes | t11.test `the saved file is gone…`, `the file next to the chat is gone…` |
| The Notes tabs (`tabs`, T16a) | yes | yes | yes | t16a.test `order, pinned and active are saved with file…` |
| The split layout, sizes, focused pane (`knowledgeLayout`, T19a) | yes | yes | yes | t19a.test `the divider drags and the layout (panes, sizes, tabs, active pane) survives a restart`; smoke-t19a; smoke-t22d |
| Typed tabs: Ask, MCP, memory, chat, Session (and MCP/Ask snapshots) | yes (never proved for Ask, MCP, memory, chat, Session) | yes | yes | t22d.test `typed tabs of every kind (note, Ask, MCP, memory, chat, Session) survive a restart`; t19a.test (snapshots); smoke-t22d (Ask and MCP tabs) |
| Knowledge source groups folded | **no** | yes (`collapsedGroups`) | yes | t22d.test `folded groups and open folders survive a restart` |
| Knowledge tree's open folders | **no** | yes (`treeExpanded`; `[]` = all folded) | yes | t22d.test `folded groups and open folders survive a restart`, `«all folded» is remembered as such…` |
| The open note scrolled into view in the Knowledge list or tree | **no** (the list opened at the top) | — (follows the open note) | yes | t22d.test `gap 6` (Notes list) and `gap 6 (Folders view)`; smoke-t22d `dom.alfa.noteInView` |
| Notes · Folders (`notesView`, `tauri-settings.json`) | yes | yes | yes | t18a.test `Notes \| Folders is stored in the notesView setting and remembered` |
| The Agents pane's page: map, agent, marketplace, pipeline with run and node | **no** (always the map) | yes (`agentsPage`) | yes, checked first | t22d.test `gap 1` (four tests); smoke-t22d (beta on the run and node) |
| «Read with AI» (Agents) | no | by design not saved | opens the map | t22d.test `an agent whose file is gone opens the map; «Read with AI» is never saved` (opening it starts a reading turn) |
| A pipeline board's zoom and «Agents · States» view (T22e) | — (new) | yes (`pipelineViews`) | yes | vitest t22e `the «Agents · States» toggle…` (a new launch), `Fit fits the board…` (the zoom saved); `t22e_board_state.rs`; smoke-t22e (`tauri-state.json`) |
| Settings open, and its section | **no** (closed, first section) | yes (`settingsPane`) | yes | t22d.test `gap 2` (both tests); smoke-t22d `dom.settings` |
| Sidebar 2 width (`sidebar2Width`, `tauri-settings.json`, T21c) | yes | yes | yes | t21c.test `the saved width comes back at launch (clamped)…`; smoke-t22d (`dom.sidebar2Px`, the settings key compared) |
| Sidebar 2 open or closed (`sidebar2Collapsed`, `tauri-settings.json`) | yes | yes | yes | shell.test (saved); t22d.test `sidebar 2 closed … comes back closed` |
| Quick open's recents (⌘P) | **no** (only the reopened tabs) | yes (`recents`, in order) | yes | t22d.test `the recents come back in the same order, even after the tabs reopen`; smoke-t22d |
| A newer build's keys in `tauri-state.json` | **no** (dropped on the next write) | yes (kept) | yes | t22d_resume.rs `a_newer_builds_unknown_keys_survive_a_rewrite`; t22d.test `unknown keys pass the boot check and go back to Rust with the place` |
| After a crash: the same area | yes (batched writes) | yes | yes | t11_ripresa.rs `a_burst_of_50_changes_in_200_ms_makes_one_write`, t22d_resume.rs `a_burst_of_new_key_changes_still_makes_one_write`; smoke-t22d crash pass (launch 3 killed with SIGKILL after its write landed, launch 4 on that area) |

**Crash, in detail.** The state is not written before quit only: every change reaches Rust at once
(`update_state`) and Rust writes it **500 ms after the last change** (`STATE_DEBOUNCE`, coalesced), plus once at
quit (`RunEvent::Exit`). So after a crash Cortex reopens where it was half a second before the crash. A crash
between two writes loses only the changes of those last ≤ 500 ms (a continuous stream of changes, such as dragging
the window, postpones the write until it stops). What a crash loses by design (T11): `liveTerminals` and the
«Paused · restart» marks are written only at quit, so after a crash the terminals show as ended and «Reopen the
terminals that were live» does not reopen them. Not saved on purpose: view options that are not a place (the tree's
filter text, Attention's «group by», a search query), positions inside a note (T16a keeps them within a launch only)
and Undo of a Cortex action (only in the launch that made it, T23b).

**The new keys** (all optional; a file without them reads as before; `ipc-samples/app-state.json` and
`app-state-patch.json` carry each one):

- per place (`projects.<UUID>`, `bots.<UUID>`):
  - `agentsPage`: `{ "type": "map" | "agent" | "market" | "pipeline", "id"?, "run"?, "node"?, "path"?, "market"?,
    "plugin"? }`. A pipeline needs `id`; a node is kept only with its run; an agent needs `path`. Restore
    (`restoreAgentsPage` in `state/resume.ts`): the pipeline must be in `list_pipelines`, the run must load
    (`load_run`), the node must be in the pipeline; an agent's file must read (`read_agent`). Gone pipeline or
    run → the map (the pipeline list) and the quiet line «The pipeline “…” is no longer there» / «The run “…” is no
    longer there»; gone node → the run without it; gone agent → the map with «“…” is no longer there». A bot has no
    pipelines: a pipeline page there opens the map. Reading these starts nothing.
  - `treeExpanded`: the tree keys of the open folders (`smart:note` for «Notes», `d:<folder>` for a folder, relative,
    inside the area; at most 512). `[]` means all folded; absent means the tree's default.
  - `collapsedGroups`: the folded source groups (`notes`, `mcp`, `memories`, `history`, `pinned`; short
    identifiers, at most 16).
  - `recents`: quick open's recent files, newest first (relative, inside the folder; at most 30 kept, the view
    uses 10). The patch refuses one outside the folder, as for `file`. After the tabs reopen (which touch the
    recents) the saved order is put back.
- at the top:
  - `cortexChat`: `{ "open": bool, "chatID"?: UUID }`. `open` is true while the Cortex chat is the place;
    `location` keeps the last place an older build can read (T23b), so an older build opens there.
  - `settingsPane`: `{ "open": bool, "section"?: "appearance" | "chat" | "terminal" | "agents" | "data" }`. A section
    this build does not know opens Settings on its first section (the store holds `settingsSection`; the dialog's
    tabs read it).
- **Unknown keys** at the top and in each place are kept as they are (`extra` in `AppStateFile` and `PlaceState`,
  `serde(flatten)`; at most 64 per object), and Rust merges a place's unknown keys back even when the view does not
  send them. The view's validators (`isAppStateFile`, `isPlaceState`, used at boot) check the known keys and allow
  the others. Unknown keys **inside** objects this build owns (`window`, `location`, a tab) are not kept: this build
  rewrites those objects whole. A file whose `version` is newer than 1 is still set aside (T11).
- The writes stay coalesced: the new keys go through the same `update_state` (the patch gains `cortexChat` and
  `settingsPane`), the same 500 ms writer; launching writes nothing new.

## Area icons (T22c)

- **Rust**: `src-tauri/src/area_icons.rs` (kinds, checks, the image: magic bytes `\x89PNG\r\n\x1a\n` or
  `FF D8 FF`, ≤ 1 MB on the source file and on the bytes, ≤ 8192 px a side before decoding, decoded with the
  `image` crate (png and jpeg only), `resize` with Lanczos3 so the longer side is 128 px (up or down), encoded as
  png, written atomically). `areas_file.rs` reads and writes `icons` (an entry whose key is not a UUID, or
  without text `kind` and `value`, is dropped; the rest is kept as read). `PinStore` (`pins.rs`) stays the one
  writer of `tauri-areas.json`: `icons`, `set_icon`, `set_icon_image`, `remove_icon`; every write prunes the
  icons of areas no longer in `projects.json` and deletes the images no entry names any more. Read-only:
  `icons` answers, the three changes are refused (`readOnly`).
- **IPC**: `area_icons` → `AreaIconView[]` (`{ projectId, kind, value, dataUrl }`, `dataUrl` = the png as
  `data:image/png;base64,…` for an image, `null` when its file is gone), `set_area_icon(projectId, kind, value)`
  (emoji or lucide), `set_area_icon_image(projectId, path)`, `remove_area_icon(projectId)`; each answers the
  whole list. No event: the UI is the only one changing icons. The image reaches the WebView as a data URL (the
  CSP already allows `img-src data:`; no asset protocol). Sample: `ipc-samples/area-icons.json`.
- **UI**: `state/areaIcons.ts` (loaded at startup), `shell/AreaMark.tsx` (variant `rail`: exactly the old
  initials span without an icon; `inline`: nothing without an icon, except in the picker's preview),
  `shell/AreaIconPicker.tsx`, the image chosen with the system dialog (filters png, jpg, jpeg; the check is
  Rust's, by content). Emoji are checked in TS (`Intl.Segmenter`) and in Rust (`unicode-segmentation`): one
  grapheme, not plain ASCII.
- **Tests**: `src-tauri/tests/t22c_area_icons.rs` (11), unit tests in `area_icons.rs` and `areas_file.rs`,
  `src/test/t22c.test.tsx` (14).

## Talk to Cortex (T23b)

- **Routing** (`cortex_agent::is_cortex_message`, mirrored by `chat/cortexRoute.ts`): the first
  whitespace-separated word, without trailing `,` `:` `;`, equals `@cortex` ignoring case. `email@cortex.it`, a
  mid-text `@cortex` and `@cortexbot` are not routed; Ask chats never are; a bare `@cortex` sends nothing.
  Claude gets the message without the mention.
- **One-shot turns in area and bot chats** (`ChatStore::cortex_kind`, `CortexKind::OneShot`): a fresh session
  id, no resume, no summary of the agent's past, no owner claim on the folder, no folder-change note; the
  messages are marked `via: "cortex"` (an existing optional field; older builds ignore the value); the
  conversation's `claudeSessionID`, `sessionStarted`, `lastTurnDirectory`, `lastRun` and title stay as they
  were; the summary a later «Restart with summary» builds leaves the Cortex messages out. A turn error shows
  in the transcript like a chat error; Stop works as in chats.
- **The Cortex chat** (`ChatStore::new_for_cortex`, `<data>/cortex/chats/`): every turn is Cortex's and
  resumes its session (T1 format, T11 rules). The UI place is `cortex` (`chat_target` maps it, and Cortex's id,
  to that store). Its turns have no Attention or Running entry.
- **Handler** (`cortex_agent::CortexServer`, served on the turn's private socket by `TurnServer`, like Ask's):
  only `cortex_agent::TOOLS`. Bot and Ask turns keep their tool lists. Area in context: the chat's area; for a
  bot chat, the bot's only enabled area; for the Cortex chat, the area open in the UI (`tauri-state.json`);
  otherwise the tool answers «Which area?» with the areas Cortex may act in. A refusal (area off, missing
  folder, read-only data folder, unknown area) is a tool error the model reads.
- **Results**: `{"actionId", "done"}` for an action; `{"done", "changed": false}` when nothing changed (already
  pinned); `{"ambiguous": [{path, title} … ≤ 8], "message"}` acting on nothing; «No note matches “q” in
  Area.»; `{"pending", "actionId"}` for a note waiting for Create. The UI turns a tool result with an
  `actionId` into the action line (`chat/Messages.tsx` `CortexActionRow`), its state from `cortex_actions` and
  the `cortex-action` event.
- **Undo**: pin → unpin; unpin → pin at the old position; open → the UI goes back to the selection and pane it
  had before (Rust logs it); create → the note moves to the Trash (`CORTEX_TRASH_DIR`, else `$HOME/.Trash`) only
  if its bytes still hash as written, else refused: «X changed since Cortex created it: Undo would lose those
  edits, so the note stays.». An action is undone once.
- **`<data>/cortex/actions.jsonl`**: `{ id, at, chatId, tool, args, result, undoneAt? }`, camelCase, one line
  per action and one more (same `id`, with `undoneAt`) per undo, Create or Cancel; the last line of an id is
  its state. `result` holds `status` (`done`, `pending`, `cancelled`), `text`, `projectId`, `path`, the old
  `index` of an unpin, the `hash` of a created note, the `open` event.
- **Templates**: `src/themes/note-templates.json` is the one source: `themes/templates.ts` imports it,
  `cortex_agent::templates` embeds it (`include_str!`); `{{space}}` and `{{today}}` are filled in one pass on
  both sides. A note Cortex creates takes the template's body with its first `# ` heading set to the title.
- **«Cortex may act here»**: `PinStore::set_cortex_allowed` (the one writer of `tauri-areas.json`), the area's
  context menu in sidebar 1 (`shell/Rail.tsx`).

## Pinned notes (T23a)

- **Storage**: `<data>/tauri-areas.json` (Tauri only, `src-tauri/src/areas_file.rs`), `{ "pinned": { "<UUID>":
  ["rel/path.md", …] }, "version": 1 }`: area UUID uppercase, paths relative to the area root with `/`,
  the array order is the display order. Same rules T22c will follow: atomic write, sorted keys (Swift style,
  `/` as `\/`), unknown keys (`icons` of T22c, those of a newer build) kept on rewrite, an unreadable file moved to
  `tauri-areas.corrupt-<unix>.json` (only if writable; left where it is when read-only) and the defaults
  used. The file is created only by a change: Francesco's real data needs nothing on first start, and
  `projects.json` is never touched. `pinned` is dropped when no area has pins (the file keeps `version` and
  the other keys). Entries of an area no longer in `projects.json` go at the next write (not if
  `projects.json` is unreadable). Wrong entries (a key that is not a UUID, a path outside the area, a
  duplicate) are dropped one by one when read.
- **One writer**: `pins::PinStore` (`src-tauri/src/pins.rs`): `pin(area, path, index?)`, `unpin`,
  `reorder` (the same paths, else a conflict and nothing changes), `get`; each change emits
  `pins-changed { projectId }`. The UI (`state/pins.ts`) never writes the file: it shows Rust's answer and
  reloads on the event. A path must be a file of the area with its exact case; folders are refused.
- **Moves**: `FilesService` hands every watcher group (after its own saves' echo is dropped) to
  `PinStore::on_changes`. A touched pinned path that is gone is looked for among the group's move candidates
  (`Changes::move_candidates`: arrived files and renamed folders) by inode; found → the pin moves (same
  place in the list). Not found → it waits `DROP_GRACE` (1.5 s) for the other half of the rename in a later
  group, then it is dropped and remembered for the line (`PinsView.dropped`, at most 5 per area, this launch
  only). A file written again at the same path in that time stays pinned. Identities are read at pin time,
  at startup, on every outside change of the path and on Cortex's own saves (a save replaces the inode), so a
  note edited and then moved is still followed. A rename in Cortex (`rename_path`, a file or a folder)
  moves the pins at once. At startup the areas with pins are checked (missing notes dropped with the line;
  an area whose folder is missing keeps its pins) and watched, so a move is followed before the area is
  ever opened.
- **UI**: «Pinned» (`files/KnowledgeSources.tsx` `PinnedGroup`) above Notes & files in an area (not in a
  bot's place); a row shows the note's title (or the file name), `aria-current` on the open note; ↑↓ Home
  End move the focus, ⌥↑/⌥↓ the row (the focus stays on it), pointer drag reorders (the order shows at once,
  Rust's answer settles it). The menus share `files/PinMenu.tsx` (`PinMenuItem`, `NoteMenu`,
  `NoteHeaderMenu`). Pinned *tabs* (T16a, `state/files.ts` `setPinned`) are unrelated and unchanged.
- **Read-only**: the group, the order and the move following stay (in memory); Pin, Unpin and reorder are
  refused in Rust (`readOnly`) and disabled in the UI with «Read-only: pinned notes cannot be changed».

## MCP, Ask and search usability (T21d)

- **Saving an MCP (B3).** `McpGroup` (`files/KnowledgeSources.tsx`) opens the saved entry with
  `newTab` unless the active tab is an empty «New tab»; the T16a rules already never replace a pinned,
  unsaved or snapshot tab. «Test connection» in `mcp/AddMcpSheet.tsx` sends the form (`McpEntryInput`, the
  same shape as Save) to `mcp_test_draft(projectId, input)`: `McpRegistry::draft_launch` builds the launch
  (an edited entry's secret left as stored is read from the store into memory), `probe::test_draft` runs
  the saved entry's probe (stdio in the area folder, own process group, 10 s; HTTP through curl's stdin),
  records nothing, and `probe::redacted` cuts every secret value out of the message, server name and tool
  names. No confirmation step here: the user typed the command in this sheet (the saved entry's button keeps
  its «Start and test» confirmation, the command came from a file or an earlier save).
- **Ask titles (B4).** Rust already titled a chat from its first message (`Conversation::title_from`);
  the UI now updates the Ask summary at send time, so «Earlier questions» shows the question during the
  first turn. Older Ask chats still titled «Nuova conversazione» on disk: `ChatStore::decorate` (only the
  copy that leaves Rust: `list`, `summary`, the Knowledge history and the search index's titles) takes the
  title of the first question, read once per `updatedAt` (`ask_titles` cache); the files are never
  rewritten. The AskView header uses `askTitle(title, messages)` the same way. The Composer takes a
  `placeholder` prop; Ask passes «Ask about this area…», chats keep «Write to Claude…».
- **Search results (B5).** `search/snippet.rs` turns FTS5's snippet (raw markdown with the match marks
  and `…` where it cut, now 20 tokens) into plain text: the frontmatter (at the start, or its tail when the
  snippet starts inside it), code fences, rules and table separators, block markers, emphasis, code,
  strikethrough and highlight markers, HTML tags, link, image and wikilink syntax go (the text or alias
  stays); a cut side drops its first or last word (it may be a piece of a longer one) unless it holds the
  match, and gets «…». If cleaning would lose the match (it was in a URL or the frontmatter) a lighter
  cleaning keeps it. `hit_title` shows a note indexed under its path by its name. The hit carries
  `plain: true` (new optional IPC field, `ipc-samples/knowledge-search.json`); `files/snippet.ts` runs the
  same rules on hits without it (the fake backend, an older build). The panel shows `hitLines`: title,
  then where it is (path, «Memories of <bot>», «Chat», «Session»). `cortex_search` returns the same title
  and snippet plus `path` for notes and files. The index, its text and its line numbers are unchanged.
- **User words (B6).** Changed (the detail moved to a tooltip, `P.*Detail` in `labels.ts`):
  - `mcpAddedSource` «Added in Cortex: launch details in mcp-registry.json, secrets in the secret store.» →
    «Added in Cortex.» (tooltip: mcp-registry.json in the data folder, values in the macOS Keychain);
  - `noMcpServers` «No MCP servers in the area’s files (.mcp.json and the like).» → «No MCP servers in this
    area yet.» (tooltip: add one with +, or list it in `.mcp.json` or a plugin);
  - `secretStored` «stored in the secret store» → «stored as a secret» (tooltip: the Keychain);
  - `secretsGoToStore` «Values marked secret go to the macOS Keychain, never to …» → «Values marked secret
    are never written to Cortex’s files, logs or command lines. …» (tooltip: Keychain and mcp-registry.json);
  - the MCP entry's masked value «(secret store)» → «(secret)».
  Left as they are: the registry warnings (`mcp-registry.json is unreadable/from a newer Cortex …`), shown
  only when the file is broken, where the name is what the user needs; the entry's «Source» row
  (`.mcp.json`, a plugin), which is the entry's details; «items indexed» in the search footer.
- **Missing area (B9).** `AddMcpSheet`: a missing area is disabled, unchecked, «· Folder not found»; an
  edited entry keeps a missing area it already had (sent unchanged, so nothing is lost while the folder is
  away). The entry view's «Areas where it appears»: a missing area cannot be ticked (one already ticked can
  be unticked). `McpScope`: a server whose areas among the agent's all have a missing folder shows «Folder
  not found» and cannot be switched on. Rust: `mcp_save_entry` refuses to add a missing area
  (`area_allowed`: allowed only if the folder is there or the entry already had it), `mcp_attach` refuses
  to attach one, `mcp_test_draft` refuses a missing area folder.

## Shell usability (T21c)

- **One switcher (B1).** `shell/Sidebar2.tsx` and `bots/BotSidebar.tsx` have no tab strip: `sidebarSection(pane)`
  picks what sidebar 2 shows (`chat` → `ChatList`; `terminal`/`session` → `AgentsList`, now Running now,
  Sessions and terminals without the map; `files` → `KnowledgeSources`; `agents` → `AgenticSide`; a bot's
  Agents adds its runs, log and tasks; a bot's Settings shows its chats). The Knowledge pane repeats the
  source groups only when sidebar 2 is closed. A closed sidebar 2 mounts no content (never a hidden second
  tree). `SIDEBAR_TABS`, `projectSections` and `botSections` are gone from `labels.ts`.
- **The saved `sidebarTab`** (per place in `tauri-state.json`) is still read and still written, never
  used for the layout: picking a pane writes the matching value (`chat`, `files`, `agents`; Terminal and a
  Session write `agents`, where the old sidebar listed them; a bot's Settings leaves it), so an older
  build opening this state shows a sensible tab. Launching writes nothing for it. An old state with
  `sidebarTab: "chat"` and pane Knowledge renders exactly like `"files"` (one set of source groups, in
  sidebar 2).
- **Editor header (B2).** `FileView` measures its header (`useWidth`, ResizeObserver; no layout = wide):
  below `HEADER_NARROW_PX` (520) the mode switch is `ModeMenu` (one «Live ▾» button, `menuitemradio`
  items, Escape closes), rename and beside-the-chat are 28 px icon buttons and the folders are shortened
  to first / … / last (the hidden ones in the «…» tooltip); below `HEADER_COMPACT_PX` (720) «Beside the
  chat» is already its icon. The path `nav` puts the file name first (`path-file`, shrinks last) and the
  folders after it (`path-folders`, flex-basis 0), with `area / folder / … / file` as its tooltip. The
  embedded header (beside the chat) shows name, then folder, too. Folder views keep the old breadcrumbs.
- **Sidebar 2 width (B7).** `shell/Sidebar2Frame.tsx` (both sidebars): the right edge is a `separator`
  (drag; ←/→ 16 px, Home 240, End 480; double-click resets), the width is local while dragging and saved
  once on release through `set_settings` (`sidebar2Width`, clamped in Rust and TS; `null` removes the key).
  Every `.truncate` text in the column has a `title` on itself or an ancestor (chat titles, Sessions,
  branches, terminals, agents, tree rows, group headers, bots, area and bot names, theme); the search field's
  placeholder is «Search» with «Search knowledge (⇧⌘F)» as tooltip; the group counts never shrink; the bots
  counter is one line «Bots: N of [– M +] running», `N of at most M bots running in this area · K queued` as
  tooltip.
- **⌘, (B8).** `useSidebarShortcut` (App.tsx, next to ⌘B) listens in the capture phase, so a focused text
  field, the editor or a terminal cannot swallow it; it only sets `settingsOpen`, so pressing it again
  keeps the one dialog. `menu.rs`: «Settings…» with `CmdOrCtrl+,` after About in the app submenu
  (`APP_SUBMENU`; in File on other systems), emitting `open-settings`, which the UI handles the same way.

## Incremental area snapshot (T21b)

**The snapshot** (`files/snapshot.rs` `Snapshot`, one per open area in `FilesService`): the listed notes
and the other files (two `BTreeMap`s by path, each behind an `Arc` and copied on write, so a reader holding
the old one never blocks a writer), the folders, the caps' flags, a **revision** and a change log (path,
revision) bounded at 20,000 changes. The first `scan_files` of an area walks it as before and builds the
snapshot; from then on, while the watcher runs, `scan_files` answers from it (`ScanStats.calls` grows,
`walks` does not).
- **Updates from paths** (`FilesService::update_paths`). The watcher's paths are **probed** with no lock
  held (`snapshot::probe`): a listed file is stat'ed and, if it is a note whose date or size changed, its
  first 16 KB reread for title and tags; a path that is gone is removed with whatever was under it; a
  folder is walked (just that folder, `folder_walks`) so a move or a new folder full of notes arrives
  whole. The probe keeps the scanner's rules (`scanner::listed_metadata`, `entry_of`): exact-case names,
  no linked folders on the way, symlinks only to targets inside the area, hidden folders listed only for
  notes, the excluded folders and files. The results are applied under the area's lock, the revision moves
  only if something changed. `rescan: true` from the watcher (events lost) is a full walk and a new floor
  for the log: a WebView asking from before it gets `full: true`.
- **Cortex's own writes** (`write_note`, `create_note`, `rename_path`, save as copy) update the snapshot
  synchronously before they return, so the patch the WebView asks for right after already has the entry,
  and the watcher's later event for the same path changes nothing (no new revision, no event to the UI
  beyond the coalesced one, no triage pass: the note's item state did not change).
- **The caps count notes first** (`scanner::scan_from`): the walk collects notes and other files
  separately (no stat during the walk), lists notes up to 5,000 in path order, then other files in path
  order up to what is left of 20,000. The snapshot keeps the same rule as it changes: a new note over the
  notes cap is not listed (`notesTruncated`), a note that needs room takes it from the last other file.
- **`scan-cache.json`** (T21a) is written from the snapshot's notes, off the lock, with one trailing
  writer; the format did not change.

**Coalesced events** (`files/coalesce.rs` `Coalescer`). Per area, the pending `files-changed` is the union
of the paths, the moves in order and `rescan` if any had it. The first event after a quiet time goes at
once; then at most one every 250 ms (trailing edge, so the last change always arrives). One worker thread,
started by the first event and gone after 2 s with nothing to send. Before T21b every debouncer batch was an
event, and every event a tree reload and a triage thread.

**Patches** (`files_changes(projectId, sinceRevision)` → `FilesPatch`, sample in
`ipc-samples/files-patch.json`): `removed` paths (files or folders), `folders` that exist now, `entries`
added or changed, the totals and the caps' flags, the new `revision`; or `full: true` when the area is not
followed (no watcher), the snapshot is missing, or the revision is older than the log's floor (or newer
than the snapshot: a restart). `scan_files`' `FileTree` carries the `revision` too (an additive key). In the
WebView (`state/files.ts` `syncTree`) a `files-changed`, a note created, renamed or saved as a copy ask for
a patch from the tree's revision; one request per area in flight and at most one more round for what
arrived meanwhile; `full` (or a tree without a revision) is a `loadTree(fresh)` as before. `tree.ts`
`applyPatch` copies only the nodes on the changed paths (structural sharing: untouched folders and files
are the same objects, so memoised rows, the filter and the windowed lists redo nothing for them) and
**seeds** `collectNotes` and `collectOthers` of the new nodes from the old lists (binary insertion of the
new notes, removals filtered) instead of a walk and a sort of 5,000 notes per patch. Hidden folders exist
in the tree only while they hold notes, as in Rust's tree.

**Triage** (`triage.rs`). One worker thread with a coalescing queue: the area's changed paths (or «full»
for launch and rescan); it looks only at those notes (`check_paths`: the snapshot's entries at those paths,
or under a moved folder), keeps per area the set of notes already items (`known`), and records a note that
became an item once (T20b's once-per-note state is unchanged). An autosave of a note that is already an
item, or of a plain note, costs a check of one entry and no pass. While the bots are paused it falls back to
a full pass of that area on the next change (`retry`), as the pass before T21b did. `TriageStats` counts
full passes, path passes and checks.

**Our own saves send no `files-changed`.** `FilesService::write` updates the snapshot at once and tells the
index and triage (`set_on_written`); the WebView asks for the patch itself after a save that wrote. The
watcher's echo of that save would only open the 250 ms coalescing window and hold back a change from
outside that follows it (the T4 smoke writes `watch.md` right after an autosave: 300–320 ms before this,
over its 300 ms threshold; now 190–225 ms: FSEvents and the 50 ms debouncer ~65 ms, the rest the hidden,
idle WebView answering IPC late, 70–90 ms with a heartbeat running). So the echo is dropped, path by path, while the note is on disk exactly as the
save left it (size, mtime, inode; for 5 s); anything else goes through as a change from outside. Creating,
renaming and deleting still come back through the watcher. Test:
`the_echo_of_our_own_save_sends_nothing_and_a_change_from_outside_still_goes_at_once`
(`tests/t21b_knowledge_writes.rs`) and «our own save asks for the patch itself» (`src/test/t21b.test.tsx`).

**Search** (`search/mod.rs`): the index takes its file candidates from the snapshot (`AreaFiles`), not
from a walk of its own, and compares one stored stamp per candidate (`db.stamp`) instead of loading all of
the area's stamps for every round of changed paths.


**Windowed rows** (`src/files/windowed.ts`: `windowRange`, `scrollFor`, `useWindow`). A list box as tall as
all its rows (the spacer), rows absolutely placed at `i × rowHeight` (tree 28 px in the column, notes list
28 px); the scroll viewport is the nearest scrolling ancestor (the column), measured after every render and
on its `scroll` and resize. Without layout (jsdom) the viewport is 600 px, so tests see their rows. The
focused row (the tree's tab stop) is always rendered even outside the window, so Tab finds it and focus is
never lost when it scrolls away.
- **The tree** (`FileTree.tsx`): flat `role="treeitem"` rows with `aria-level`, `aria-setsize` and
  `aria-posinset` (`tree.ts` `rowPositions`); no nested `role="group"` any more (and no open animation).
  The keyboard is as before (↑↓ → ← Enter/Space Home End Esc), plus **type-ahead** (letters typed within
  0.7 s, the next row whose label starts with them). A row asked for focus that is not rendered (End, an
  arrow at the window's edge, a breadcrumb folder) is scrolled into view, rendered and then focused.
- **The notes list** (`KnowledgeSources.tsx` `NotesList`): all notes then the other files, windowed, no
  cap (`LIST_LIMIT` stays only for the history list and its «N more» line). One tab stop; ↑↓ Home End move
  between the rows.
- **One tree per area**: the pane's new-tab view (`FilesPane.tsx` `FilesBrowser`) no longer mounts a tree:
  it shows the counts, «Recent» (`Recents` in `FileTree.tsx`) and the prompt; the tree is the Knowledge
  column's «Folders» view. A folder in the breadcrumbs switches the column to Folders (the `notesView`
  setting), unfolds the Notes group and focuses the folder there, once per click (`browseSeq`: a tree
  mounting later does not take the focus again).
- **The filter** waits 120 ms after the last key (Escape and × clear it at once; Enter uses what is typed).
  `filterTree` and `collectNotes` are memoised on their input array (and the query), so the notes list, the
  tree and Quick open share one result and a render elsewhere recomputes nothing; `visibleRows` and the
  positions are memoised in the tree.

**One scan per open.** `loadTree(projectId, fresh?)` (`state/files.ts`): a caller arriving while a scan of
the area is in flight awaits it (the column, the pane's counts and the chat's @-mentions opening together
cost one `scan_files`); `fresh` (watcher events, a note created or renamed) awaits the scan in flight and
then one more, at most one waiting; `treeSeq` still drops stale results. In Rust (`files/mod.rs`
`FilesService::scan`) the cache is an `Arc` shared with a scan reading it (no more `mem::take`, so a
concurrent caller never starts cold and a failed scan keeps it); a per-area lock lets one walk run at a
time, and a caller that waited takes the tree of the walk that just finished instead of walking again.
`ScanStats` counts the calls, the walks and the first walk's time per area (the smoke reports them).

**`scan-cache.json`** (`files/scan_cache.rs`): new, Tauri only, **rebuildable** (delete it any time). Per
area id: the folder it was scanned at and, for each note, path, size, mtime (as the bits of the `f64`, which
JSON would not bring back exactly), title and tags. It is read once per launch, for an area's first scan;
the scanner reuses an entry only when the note's mtime **and** size are the same (otherwise it rereads the
first 16 KB as always), an area whose folder changed is ignored, and an unreadable or other-version file is
not used (rewritten at the next change). Written (compact JSON, atomic) off the scan's thread when the
notes changed, at most every 5 s with one trailing write, and at exit; never when the gate is read-only.

**Launch work after the first screen** (`launch.rs`). The frontend calls `first_screen` once the shell has
drawn (`App.tsx` `useFirstScreen`, a MessageChannel turn). One thread then waits for it (at most 10 s),
and no less than 2 s from the window's creation, starts the index (`KnowledgeIndex::start` with no delay of
its own, then the area watchers), waits for its first pass (`wait_idle`) until 8 s after launch, then runs
the first triage pass. Before T21a the index started 1.5 s after launch and triage after 3 s, whatever the
screen or the index were doing. A search before that starts the index at once, as before. Smoke runs keep
their old behaviour (index at the first search, or at once for T18c/T18d; no triage), except
`knowledge-perf`, which does what the app does.

## Scheduler, reply language and Running summary (T20c)

**The scheduler under smoke (I7)** (`bots/mod.rs` `Scheduler`, `bots/schedule.rs` `FakeClock`,
`smoke.rs`, the driver in `schedule_smoke.rs`).

- **Which launches start timers**: `smoke::starts_timers(smoke, mode)`: the app always; a smoke run only in
  `CORTEX_SMOKE=bot-schedule`. Before T20c the T5 `bot` mode started the timer too (its run never needed
  it); now it does not. A unit test walks every smoke mode.
- **The fake clock**: `CORTEX_FAKE_NOW` (RFC 3339, the start) and `CORTEX_FAKE_STEP` (seconds per tick,
  default 60, 1–86400) are read **only** when the mode is `bot-schedule`, which exists only in debug builds:
  the app and every other mode ignore them. The runner and the scheduler read the same clock. With it the
  timer ticks every 200 ms of real time and then moves the clock on by one step, instead of sleeping until
  the next due time; `jump` simulates a sleeping Mac (time passes, no tick).
- **One pass of the timer** (`Scheduler::pass`) is the same code with the real and the fake clock: a tick at
  «now» (due schedules start, once; a schedule never seen is recorded «from now»), then the wait. `spawn`
  starts the thread once (a second call does nothing); `ticks()` counts the passes.
- **The smoke driver** (Rust, no frontend): creates «Hourly» (`0 * * * *`, reply language Italian, no area)
  and «Quiet» (`0 9 * * *`, «Disturb» = only if urgent, enabled on the area, its turn calls
  `cortex_propose`), **then** starts the timer, so the schedules are first seen at the fake start (8:58).
  At 9:00 one run each; four more ticks (still the 9 o'clock hour): nothing; a five-hour jump and a wake:
  exactly one catch-up of «Hourly» («Quiet» is daily); «Quiet» ran once, completed, and its proposal is a
  quiet Attention (outside the badge).
- **«Disturb window»**: Cortex has no time-of-day quiet hours; the spec's window is the bot's «Disturb»
  setting (`disturb: urgent | digest`), under which a scheduled turn still runs and its Attentions are quiet.

**Reply language (I6)** (`bots/model.rs` `reply_language`, `REPLY_LANGUAGES`; the prompt in
`bots/runner.rs`; the select in `src/bots/BotPane.tsx`).

- `bot.json` optional key `replyLanguage`: one of `en it fr de es pt` (others refused on save), written only
  when set (bots are Tauri-only; Swift has no `bot.json`). The prompt's first line then ends with «That is
  your name.» and the next line is «Reply in Italian.»; absent, the prompt is exactly as before («answer in
  the language the user writes in»).
- The rendered prompt (SOUL, MEMORY, instructions, state summary, rules) of a fixture bot has no Italian:
  `tests/bots.rs` runs the T13a detector (now in `tests/common/italian.rs`, shared with
  `tests/english_errors.rs`) on every line, code spans excluded.
- Generated text is English: the rules heading `## Rules from the chat`, MEMORY.md entries `- <date> · <text>`
  (no header), the state summary and the run logs. Old user data stays as it is: a SOUL.md with `## Regole
  dalla chat` gets new rules under that heading (no second section), a MEMORY.md with an Italian title keeps
  it and gets the new line after it, byte for byte; both reach the prompt as written.

**Running summary (I1)** (`src/attention/model.ts` `runningSummary`, words in `src/ui/labels.ts`
`T.runningSummary`, `T.runningGroup`, `T.runningCount`, `RUNNING_KIND_NOUN`).

- Grouped by who started it (largest group first), the kinds inside in a fixed order (chat turns, bot turns,
  pipeline runs, Sessions, terminals): «6 running: 1 bot turn, 2 terminals started by you; 2 Sessions
  started by bot Reviewer; 1 bot turn started by the 9:00 schedule». It is the button's `title`, hence its
  accessible description; the accessible name stays «Running: N».
- Titles: `running::running_title` (Rust, in `RunningItem::new`) and `runningTitle` (the Running page) keep
  equal parts once: «Claude Code · Claude Code» → «Claude Code».
- `Starter::User` call sites left (audit): «Run now» and a message in the bot chat, Sessions and pipelines
  started by hand and the follow-ups you send in a Session, terminals and chats you open, «Read with AI»
  outside a bot, tasks from you (triage tasks included, T20b). Bot, schedule, task, chat,
  terminal and pipeline starts pass their own starter.

## Checks and To triage (T20b)

**`cortex_run_check { projectID, sessionID?, check }`** (`src-tauri/src/checks.rs`, the tool in
`bots/mcp.rs`, the run in `bot_host::run_check_in`).

- **What runs**: only a check the repo declares in `.cortex/checks.json`, read from the **area's main folder**
  (a Session's agent cannot add a check by editing its worktree; a new check counts once merged):

  ```json
  { "checks": {
      "test": { "command": ["cargo", "test"], "timeout": 900, "summary": "tests" },
      "verify": { "command": ["./scripts/verify.sh"], "timeout": 3600 } } }
  ```

  `command` is an argv array (a string is refused: no shell is ever built), `timeout` 1–3600 s, `summary`
  only `"tests"`; unknown keys and bad names are refused. A relative program with a `/` is taken from the
  run folder. The tool accepts only `projectID`, `sessionID` and `check`: any other argument (`command`,
  `args`, `shell`, `env`, …) is refused, never ignored; an undeclared check is refused with the declared
  names.
- **Where**: the area folder, or the given Session's worktree (the Session must belong to the area and not be
  merged). In a worktree the check takes the worktree's lock (owner `check`, «the check “test”») for its
  whole run: refused while the Session's agent works, a git operation or a pipeline run is in progress, or a
  chat/terminal holds it; meanwhile no agent starts there and Approve/Discard are refused (T14 R-4/R-5).
- **How**: own process group, no stdin, the agents' `PATH`; the environment is Cortex's without its own keys
  (every `CORTEX_*`, the turn's MCP token, the markers of a Claude Code session Cortex was started from);
  output captured (tail kept up to 256 KB, test counts parsed line by line as it streams). On timeout
  SIGTERM to the group, SIGKILL after 2 s (signals go to the group only, never to a bare pid); whatever is
  left in the group after the check exits is killed too. Quitting Cortex ends every running check.
- **Result**: `{check, status: ok|failed|timeout, steps: [{name, exit, summary}], testsPassed?, testsFailed?,
  durationMs}`. One step per check (named after it); `exit` is `null` on timeout or a signal; `summary` is
  the last 12 non-empty lines (ANSI stripped, ≤ 1500 characters). Counts with `summary: "tests"`: every
  cargo `test result:` line summed, plus vitest's `Tests` line (not `Test Files`).
- **Permissions**: area enabled (else refused). «Ask»: proposal (Attention with Approve/Reject). «Accept edits»
  and «Approve for me»: runs with a `sessionID`, otherwise a proposal. «Full access»: runs. A proposal keeps
  only the validated arguments plus `declared`, the check as the manifest says it when proposed (written by
  Cortex, shown in the Attention with the argv); Approve refuses if the manifest says something else by
  then (a merge, a pull), otherwise it runs the check **off the approval's thread** (a check may take an
  hour), then the proposal gets the one-line result («Check “test”: ok · 47 passed, 3 failed · 3.2 s») and an
  informational Attention says it. The same check for two Sessions is two proposals. Every call is logged in
  the MCP call log (tool, area, time, ok), never the output: a refusal or a failing check is `ok: false`, a
  proposal `ok: true`, an approved run gets its own line.
- **Docs through Sessions**: no new write tool; the bot prompt says to start a Session and propose the merge,
  and how to use `cortex_run_check`.

**«To triage»** (`src-tauri/src/triage.rs`, commands in `triage_commands.rs`).

- An item is a note of an area tagged `triage` (front-matter `tags` or an inline `#triage`, as the scanner
  reads them; case-insensitive). Cortex only reads notes.
- `<data>/triage-state.json` (new, additive, version 1; unknown keys are kept on rewrite; a file that cannot
  be parsed or has a later version is never rewritten, and nothing is recorded or given while it is so):
  one entry per item, `key` = area id + note path +
  sha256 of the first read, `projectID`, `path`, `hash`, `firstSeenAt`, optional `handledAt`, `handledBy` (a
  bot's name or «you»), `tasks` (`botID`, `taskID`). An item is found again by area and path: editing the
  note does not make it a new item.
- When: once a few seconds after launch, when a note of an area changes (the area watchers), and whenever the
  Attention page lists them (`list_triage`). Never in a smoke run except the T20b one.
- **Bots**: `bot.json` optional key `triageInput: true` (written only when on; bots are Tauri-only, Swift has
  no `bot.json`), the switch «Receives notes to triage» in the bot's Settings. Each new, not handled item of an
  area enabled for the bot becomes one task (from you, title «To triage: <title>», a link `triage` → the key),
  recorded in the state **before** the turn starts, so never twice (a task created just before a crash is
  found by its link and recorded, not created again). Paused or archived bots, and everything
  while «Pause bots» is on, get nothing and nothing is recorded (they get it later). A bot opting in later
  gets the items still open. Only `cortex_task_reply` marks the item handled «by <bot>»; a turn that ends
  without it closes the task as usual but leaves the item open (as do a failed or cancelled task).
- **Attention › To triage**: per area, title, area · path, date, **Open** (the note in Knowledge) and **Mark
  handled** (or «Handled by …»). Event `triage-changed`.

## Seed/import (T20a)

`cortex-tauri --seed <manifest.json> [--dry-run]`, alias `--import` (also `--seed=<path>`). The same
executable, headless: no window, no WebView, no timers, no agent, no secret store (`src-tauri/src/seed.rs`,
dispatched in `main.rs` before the app starts).

**Manifest** (a new input format: it says «area»; on disk the keys stay `enabledProjects` etc.). Unknown
keys are an error (typos never pass silently).

```json
{
  "areas": [ { "name": "Cortex repo", "folder": "~/wip/cortex" } ],
  "bots": [ {
    "name": "Dev",
    "platform": "claude",
    "mode": "acceptEdits",
    "enabledAreas": ["Cortex repo"],
    "role": "Builds Cortex.", "color": "teal", "symbol": "flask",
    "soulFile": "dev/SOUL.md",
    "memory": "# Memory of Dev\n\n- …\n",
    "schedules": [ { "cron": "0 8 * * 1-5", "prompt": "Look at the ready Sessions." } ]
  } ]
}
```

- `areas[]`: `name`, `folder` (must be an existing folder). `bots[]`: `name`, `platform` (`claude`, `codex`,
  `qwen`, `grok`, or the label, e.g. «Claude Code»), `mode` (`ask`, `acceptEdits`, `approveForMe`,
  `fullAccess`, or the label, e.g. «Accept edits»), `enabledAreas` (each an area name or folder, from the
  manifest or already in Cortex); optional `role`, `color`, `symbol`, `soul` or `soulFile`, `memory` or
  `memoryFile`, `schedules` (`cron`, `prompt`; enabled). Without a soul the bot gets the «Blank» template's;
  without a memory the default one. Relative paths (and `~`) resolve against the manifest's folder.
- **Same store code as the UI**: an area through `projects::add_named` (the code behind «Add area», with the
  manifest's name in the same atomic write), a bot through `BotStore::create` (validation, slug, folders,
  `SOUL.md` with the name as title, `MEMORY.md`, `istruzioni/README.md`, atomic writes), a given memory
  through `BotStore::write_text`, and the bot's MCP scope through `McpRegistry::register_agent` like
  `create_bot` (after the T18b first-start migration of the bots already there, as the app does at launch;
  like `create_bot`, a registry that cannot be written, e.g. from a newer Cortex, does not stop it: a bot
  without a record gets nothing beyond `cortex_*`). No JSON is written by hand.
- **Plan first, then write.** Everything is checked read-only first (the data folder with
  `data_dir::check`, then the manifest, folders, areas, platform and mode, the store's validation of each
  bot, cron, files); a refusal or any error → exit 1 and nothing is written, not even the isolated data
  folder or the lock file. Then `data_dir::open` takes the lock and the plan is made again under it before
  the first write. An unreadable `projects.json` or `bot.json` stops the seed too (the seed never sets files
  aside; open the app once). A write error after that (disk, the Swift app opening mid-run) stops the run:
  what was created keeps its id, what was not attempted is `skipped`, and `errors` says which item failed.
- **Idempotent.** An area is matched by folder (canonical path: `/tmp` = `/private/tmp`), a bot by name
  (case-insensitive). Same settings → `exists`; other settings → `conflict` with the manifest's field names
  (`name` for an area; `platform`, `mode`, `enabledAreas`, `role`, `color`, `symbol`, `soul`, `memory`,
  `schedules` for a bot; only the optional fields the manifest gives are compared, schedules by cron and
  text), **never overwritten**. Running twice: all `exists`, no file touched.
- **Data folder**: the app's rules (`data_dir::check`, then `data_dir::open`): `CORTEX_DATA_DIR`, or the real folder only with
  write access on (`tauri-scrittura.json` or `CORTEX_WRITE_REAL_DATA=1`) and no Swift Cortex open (checked
  again before every write by the write gate); the instance lock is taken for the run and removed at the end,
  and a folder held by a Cortex instance is refused. Refusals are one English sentence ending with «Nothing
  was written.».
- **`--dry-run`**: the same report (`"dryRun":true`, `created` = would be created, `id: null`, the bot
  folders it would get), from the same decision without side effects (`data_dir::check`: the folder, or its
  nearest existing ancestor, must be writable (`access(W_OK)`); `InstanceLock::probe`: an existing lock file
  is opened like `acquire` does but never written, its `flock` tried and released at once; a missing data
  folder is not created). Nothing is written, not even the lock file.
- `enabledAreas` entries match by name first (the manifest's areas, then Cortex's), then by folder (same
  order); the same area named twice counts once.

**Report** (one line on stdout):

```json
{"ok":true,"dryRun":false,
 "areas":[{"name":"Cortex repo","folder":"/…/repo","status":"created","id":"4A24…","conflicts":[]}],
 "bots":[{"name":"Dev","status":"created","id":"CA63…","folder":"dev","conflicts":[]}],
 "errors":[],"dataDir":"/…/data"}
```

Statuses: `created`, `exists`, `conflict`, and `skipped` (only after a write error). Exit code 0 when
nothing is in conflict and there is no error, 2 on conflicts, 1 on errors (errors win).

## Live-preview editor and font (T19b)

- **Still CodeMirror 6** (`src/files/live.ts`, extended, not replaced): decorations only on the visible
  lines, redone when the text, viewport, selection, syntax tree or the area's notes change. Live hides the
  markers outside the edited line (or block, for code and tables); Reading hides them everywhere; Source
  shows the text as it is. New: bullets (`-`/`*`/`+` drawn as •, numbers stay), **task checkboxes**
  (`TaskMarker`; a click changes one character as an edit, with undo; disabled in Reading and read-only),
  **code blocks** with their fences replaced by the language label unless the cursor is in the block and
  light highlighting by the info string (the read-only code viewer's tokenizer, `codeHighlight.ts`),
  **wikilinks**, classic links that open their note, setext headings, front-matter.
- **Syntax** (`src/files/links.ts`, two Lezer Markdown extensions, no new dependency): `WikiLink`
  (`[[Note]]`, `[[Note|alias]]`, `[[Note#Heading]]`, `![[embed]]`, the syntax of Swift's `NoteParser`; in
  code it stays code, and it is not also a `[link]`) and `FrontMatter` (`---` … `---`/`...` at the very top,
  only if closed; otherwise a rule as before).
- **Resolution** as Swift's `KnowledgeStore.resolve(wikilink:)`: file stem, then path without extension,
  then title, case-insensitive, first in path order, over the area's tree (indexed once per tree, so a
  new or renamed note re-resolves the links). A classic Markdown link to `other.md` is a path relative to the
  note (with or without the extension; external addresses are left alone). A click on a rendered link
  opens the note in the editor's pane (the tab rules of T16a); ⌘-click opens it in a new tab; on the line
  being edited only ⌘-click opens (a plain click edits). An unresolved link is dimmed and does nothing (no
  create flow in this round).
- **Byte-stable saves**: the editor never rewrites the text (CodeMirror keeps tabs, trailing spaces,
  unicode; endings become `\n` in the WebView), an unedited note is never written (Rust compares the
  text, as since T4), and `doc::write` now **keeps every unchanged line's bytes**
  (`encoding::restore_newlines`: common head and tail kept as on disk, endings included; the edited lines
  take the ending of the line they replace in a mixed file, the file's style otherwise). BOM and encoding
  as read. Before T19b a mixed-endings file was rewritten all with `\n` on its first edit.
- **Font** (`src/files/editorFont.ts`, `cmTheme.ts`): `--editor-font` / `--editor-size` on the root,
  set from the settings by the theme provider; every open editor measures its lines again on a change.
  Default `ui-monospace` (SF Mono on macOS) at 14 px, no bundled font; presets `ui-monospace`, `Menlo`,
  `SF Mono`, or a typed family (quotes and CSS punctuation stripped, always followed by the monospaced
  fallbacks). Headings by weight and size (1.5 / 1.28 / 1.12 em), still monospaced; Source uses the same
  font. The read-only code viewer keeps its own.
- **Settings** (`tauri-settings.json`, additive keys): `editorFont` (string, default `ui-monospace`) and
  `editorFontSize` (11–24, default 14), read leniently (missing, wrong or out-of-range values are the
  default or the bound; the rest of the file stays).

## Split view and typed tabs (T19a)

- **Layout**: a binary split tree whose leaves are panes (`src/files/layout.ts`, pure functions:
  `splitPane`, `edgeSplit`, `dropZone`, `removePane`, `setRatio`, `neighbour`, `toSavedLayout` /
  `fromSavedLayout`). At most 4 panes and at most 2 columns × 2 rows; a split that would go beyond is
  refused with «At most four panes (two by two).». Each pane has its own strip with the T16a rules
  (30 tabs, pinned first); `tabs[place]` in `src/state/files.ts` mirrors the active pane's strip, so
  everything that read the open tab keeps working, and `layouts[place]` holds all the panes.
- **Active pane**: the one clicked or focused last, outlined when there are several; the T16a shortcuts,
  the menu's ⌘W, «Open in a new tab» and the hints act on it. ⌘\ / ⌥⌘\ / ⌘⌥←/→ are caught on the window
  in the capture phase (CodeMirror binds ⌥⌘\ to «indent selection»). ⌘\ copies the active tab into the
  new pane. ⌘⌥←/→ follows the reading order (left to right, top to bottom) and stops at the ends.
- **Drag**: a tab dropped on a strip goes at that place; on a pane's body, its outer quarter on each side is
  an edge (a new pane beside it), the rest joins the pane. The source pane closes if left empty.
- **Same note in two panes**: one `DocState` (one draft, one autosave, one conflict check); each pane
  has its own CodeMirror editor, the user's changes are copied to the others (not into their undo
  history); a reload from disk reaches all of them.
- **Typed tabs** (`src/files/tabs.ts`): `note | file | memory | chat | session | mcp | ask | mcpResult |
  askAnswer`, with a `ref` (the relative path for notes and files, the T18a item ref otherwise,
  `snapshot:<UUID>` for snapshots) and a title. Snapshot tabs are never replaced by a later click.
- **Snapshots** (`src-tauri/src/knowledge_snapshots.rs`, `src/state/snapshots.ts`): an MCP result (from the
  MCP view's «Open in a tab» after «Test connection») or an Ask answer (from the Ask tab's «Open in a
  tab») kept read-only. Refresh: an MCP result runs the test again (`knowledge_snapshot_mcp`, confirmed
  first, the same question as «Test connection»; never on restore); an Ask answer asks the same question
  again as a new turn of its Ask chat and keeps the new answer. Commands `knowledge_snapshot_save`,
  `_read`, `_delete`, `knowledge_snapshot_mcp`; a snapshot belongs to its place (area or bot) and is read
  only from there. A snapshot no tab holds any more is deleted.
- **On disk** (new, additive):
  - `<data>/knowledge-snapshots/<UUID>.json`: `{ version: 1, id, kind: "mcpResult" | "askAnswer",
    projectId, title, source, takenAt, mcp?: { entryId, ok, serverName, tools, readOnlyTools, message,
    elapsedMs }, ask?: { chatId, question, answer } }` (texts clipped at 256 KB, title and source at 200
    characters; an unreadable file is moved to a backup beside it and the tab is dropped). Sample:
    `ipc-samples/knowledge-snapshots.json`.
  - `tauri-state.json`, per area and bot, optional key `knowledgeLayout`: `{ panes: [{ tabs: [{ kind,
    ref, pinned, title? }], active }], split, active }`, where `split` is a pane index or `{ dir: "row" |
    "column", ratio, a, b }` and `ratio` is the first part in thousandths (100–900). Read leniently
    (`KnowledgeLayout::sanitized`): wrong or duplicate tabs are dropped, empty panes closed, the tree
    collapsed, more than 2×2 refused; a change with a note or file path outside the folder is refused.
    `tabs` is still written as the first pane's notes, so an older build restores those.
- **Restore** (`src/state/resume.ts`): `knowledgeLayout` is used only if its first pane's notes match
  `tabs` (otherwise an older build changed `tabs` meanwhile, and `tabs` wins). Missing items are dropped
  silently (notes and files by `file_status`, memories, chats and Sessions by the knowledge sources, MCP
  servers by the registry, snapshots by reading them); a pane left empty closes.

## Ask and the knowledge tools (T18d)

- **`cortex_search` and `cortex_read`** (`src-tauri/src/search/tools.rs`), on Cortex's own MCP server, backed
  by the T18c index (search) and the native readers (read: the scanner's rules for notes and files, so no
  hidden files, no `..`, no symlink out of the area, no dependency folders; `knowledge::read` for bot
  memories, chats and Sessions). **Scope**: the caller's enabled areas (a bot: its `enabledProjects`; an Ask
  chat: its area). An area outside the scope is refused with «Refused: the area “X” is outside your scope.
  cortex_search and cortex_read see only the areas enabled for you.»; an item not found in the scope
  answers «Not found in the knowledge of your areas»; `group: "mcp"` and `mcp:` refs answer that MCP servers
  are live sources. `cortex_search`: `query` (≤ 500 characters), optional `group` (`notes | memories |
  history`), `limit` (default 10, at most 50), optional `projectID` (one of the caller's areas); each hit
  has a snippet, its line and a `cite`. `cortex_read`: `ref` (a `cite` or an item ref) or `group` with
  `id`/`path`, optional `fromLine`/`toLine`; numbered lines, at most 400 lines or 48 KB per call
  (`truncated`, `nextFromLine`), and the `cite` of the lines returned.
- **Citations**: `cortex:<AREA-ID>/<item ref, percent-encoded>#L<from>-<to>`, for example
  `cortex:5EA4C000-…/file:notes/plan.md#L3-8` or `…/memory:<BOT>:MEMORY.md#L3-3`. In a message,
  a Markdown link whose text is a number and whose target is a `cortex:` citation renders as a
  numbered button (`src/chat/Markdown.tsx`, numbered by first appearance); other links stay text. A click (`src/files/cite.ts`) selects the area, opens the item in the Knowledge
  pane in a **new tab** and jumps to the lines (`src/files/jump.ts`): notes and files with the lines
  selected in the editor, read-only items with a «Cited lines a–b» box (the raw lines) and the first line
  selected in the rendered text.
- **Ask** (`src-tauri/src/ask.rs`, `src/files/AskView.tsx`): an area chat with the new optional key
  `"kind": "ask"` (in the chat file and in `index.json`; additive: older files have no key, an unknown
  value reads as a normal chat). It always runs in Read mode in the main folder (mode, workspace and
  permission grants are refused) and its turn is prepared by the Ask planner instead of the chat runner's
  modes: `--tools ""` (no built-in tool), `--allowedTools "mcp__cortex__cortex_search
  mcp__cortex__cortex_read"`, `--disallowedTools` with Bash, Edit, Write, Read, Glob, Grep, WebFetch,
  WebSearch, Task and the rest, `--mcp-config` with a per-turn socket serving only the two tools and
  `--strict-mcp-config`, no `--add-dir`; the system prompt asks to answer only from the knowledge and to
  cite with the `cite` values. In the UI: Knowledge › **Ask** opens a tab (dropped on restore, like the other
  item tabs); Ask chats are kept out of the Chat list and reopened from «Earlier questions».
- **Bots** list both tools (`tools/list`) and have a line about them in their system prompt; their
  `--allowedTools` is unchanged (`Read Glob Grep mcp__cortex`, R-1).
- **Call log** (T18b `mcp-log.jsonl`): both tools are logged by the server that ran them, with the area,
  `queryLength` (search only) and `results`, never the query or the text; the stream's copy of the same
  calls is left out, so there is one line per call. An Ask call is logged with agent kind `chat`.
- **Tests**: `src-tauri/tests/t18d_ask.rs` (scope matrix for search and read, refusals, cites and lines,
  the log, an Ask turn with the fake Claude scenario `ask` whose citations open the cited lines, an Ask
  without a planner, a bot turn's arguments and tool list), `src-tauri/src/search/tools.rs` unit tests,
  `src/test/t18d.test.tsx` (citations, opening at the lines, Ask chats hidden from the Chat list, the
  «Files» guard), `src/test/ipc.test.ts`.
- **«Files» is not a section name** (owner request, 7 Dec): the section is «Knowledge», the tree is «Notes
  and files of X» (`T.filesOf`). `filesSections` in `src/ui/areaWords.ts` reports a tab, a tablist item, a
  rail item, a heading or the page title named exactly «Files» or starting with «Files »; it runs after
  every vitest test (`src/test/setup.ts`) and in the screen walk of `scripts/smoke-t17.sh` (which also plants
  one and must catch it); `src/test/t18d.test.tsx` has the bite test.

## Unified local search (T18c)

- **Index file** `<data>/knowledge-index.sqlite` (new, additive, **rebuildable**: deleting it only costs a
  rebuild), SQLite FTS5 through `rusqlite` with the bundled SQLite (`src-tauri/src/search/`). Tables:
  `items` (area, reference, source group, kind, title, stamp) and `fts` (FTS5: `title`, `body`, tokenizer
  `unicode61 remove_diacritics 2`, so case and accents do not matter). The schema version is SQLite's
  `user_version`: another version, an unreadable file or a file deleted under the running app is built
  again from scratch. No existing file or key changed.
- **What is indexed, per area** (`search/sources.rs`): notes and text files of the area folder by the
  scanner's rules (excluded and hidden folders, ≤ 5,000 notes, ≤ 20,000 files, symlinks only inside the
  area), up to 2 MB, not images, not binary (a NUL in the first 8,000 bytes); the memories (`SOUL.md`,
  `MEMORY.md`, `istruzioni/*.md`) of the bots enabled in the area; chat transcripts with **only user and
  assistant text** (tool and system lines left blank, so line numbers match the read-only view); Session
  prompts and summary. **Never**: MCP servers (live sources), secrets, binary files, the data folder when
  an area contains it, the test secret store's file, anything outside the area folders and the data
  folder's bot memories, chats and Sessions.
- **References**: `file:<relative path>` for notes and files; the T18a references `memory:<BOT>:<file>`,
  `chat:<ID>`, `session:<ID>` for the others (the `cortex_read` tool of T18d can take the same ones).
- **Incremental, off the UI thread**: one worker thread; changes are queued and merged, each round
  compares stamps (files: modification time and size; memories: the same plus the bot's name; chats: last
  activity, title, archived, turn state and the last message's preview; Sessions: a hash of the text) and
  reads only what changed, writing in batched transactions. Who queues: the **area watchers** (one FSEvents
  stream per area, started at launch for every area; a moved or deleted folder compares the whole area
  again), **Cortex's own writes** (note save, new note, rename: `FilesService::set_on_written`), the chat
  store's and Session store's change hooks, `bots-changed`, `projects-changed` (areas added or removed;
  a removed area leaves the index) and every search (bot memories have no watcher: a few `stat`s).
  Progress goes to the WebView as the `knowledge-index-changed` event (at most 4 per second): state
  `waiting | indexing | ready | cancelled | failed`, done and total, items, in memory.
- **Cancel / resume**: «Stop» stops the running build (what is indexed stays searchable, queued changes
  are dropped) and the state stays «stopped» until «Resume», which checks everything again and rereads
  only what changed.
- **Read-only data folder**: the index lives in memory, nothing is written, the footer says so; if the
  folder becomes read-only during the session (the Swift app opened, «Write to real data» turned off) the
  index moves to memory and is filled again there.
- **Queries** (`KnowledgeIndex::search`): the user's words (letters and digits only reach SQLite: no FTS
  syntax, no errors), all required, the ones of two characters or more as prefixes; ranked by BM25 (title
  weighted 4×); filtered by the **areas the caller names** (none named: every area) and by source group;
  at most 200 results. Each result: area, group (`notes | memories | history`), kind (`note | file |
  memory | chat | session`), title, a snippet with the matches marked, the line of the first match and
  the matched word.
- **UI** (`src/files/KnowledgeSearch.tsx`, store `src/state/search.ts`): ⇧⌘F anywhere (on the selected
  area; on every area when a bot or nothing is selected) and «Search knowledge…» at the top of the
  Knowledge column open the panel; 150 ms debounce; results grouped by source group with counts; chips
  for the source group, a menu for the area; ↑↓ and Return open the item in the area's Knowledge tab strip
  at the match (`src/files/jump.ts`: notes and files with the word selected on its line, read-only items
  with the first occurrence selected in the rendered text), ⌘Return in a new tab; the footer shows the
  index's progress with Stop / Resume and the in-memory notice.
- **Startup**: T21a: after the first screen, at least 2 s after the window (see «Cold open of a large area
  (T21a)»; before, 1.5 s after launch). In the smoke runs of other rounds the
  index starts only at the first search, so their timings and data folders are unchanged.
- **IPC**: `search_knowledge`, `knowledge_index_status`, `cancel_knowledge_index`,
  `resume_knowledge_index`; event `knowledge-index-changed`. Samples: `ipc-samples/knowledge-search.json`,
  `knowledge-index-status.json`, `knowledge-search-query.json`.
- **Tests**: `src-tauri/tests/t18c_search.rs` (scope across areas, kinds, never-indexed sources, watcher
  and own writes, deletion / corruption / schema mismatch rebuilds, no secret from the registry or the
  file secret store in the index file, read-only in memory, cancel and resume, removed areas),
  `src-tauri/src/search/*` unit tests, `src/test/t18c.test.tsx` (UI), `src/test/ipc.test.ts`.

## MCP registry and agent scope (T18b)

- **Registry file** `<data>/mcp-registry.json` (new, additive, `version: 1`), written by Rust only
  (`src-tauri/src/mcp_registry/`): `entries` = the servers **added in Cortex** (name, transport
  `stdio | http | sse`, command and args or URL, variables and headers, the areas they appear in, the last
  test: tools and read-only tools); `agents` = the scope per agent key (`bot:<ID>`, `session:<ID>`,
  `agent:<AREA-ID>:<path>`: `allAreaMcps`, `grants {entryId: {enabled, readOnly}}`, `ownOff`); `policy`
  (`ownAgentsGetAreaMcps`, default true; `marketplaceAgentsGetAreaMcps`, default false); `tested` = test
  results of repo and plugin servers. A corrupt file is kept aside (`mcp-registry.corrupt-<unix time>.json`) and a newer
  version makes the registry read-only, with a warning in Knowledge.
- **Repo and plugin servers** (`.mcp.json`, `.claude/settings.json`, plugins) are **listed live** from the
  area's files (`scan::mcp_only`), never copied: ids `repo:<AREA-ID>:<file>#<name>` and
  `plugin:<AREA-ID>:…`. Their variables are shown as names only.
- **Secrets**: a variable or header marked secret is stored as `{"secretRef": "<entryId>/<KEY>"}` (headers
  `<entryId>/header:<Name>`) and its value goes to the **macOS Keychain** (`security-framework`, service
  `dev.mondora.cortex.mcp`). The UI never gets a value back (`EnvRowView` has no value for a secret; the TS
  validator refuses one); editing keeps it unless «Replace»; removing the entry or the row deletes it.
  Test backends: `CORTEX_SECRET_BACKEND=memory` or `file:/tmp/…` (mode 0600, `/tmp` only), honoured **in
  debug builds only**; a refused value never falls back to the Keychain: a release build with the
  variable set refuses to store secrets, and so does a debug run with `CORTEX_SMOKE` or a data folder in
  `/tmp` without it (so no smoke or test can reach the login Keychain).
- **How a turn gets a server**: every value in the generated MCP config is a placeholder
  `${CORTEX_MCP_V<n>}`; the real value is only in the agent process's environment. A non-secret value
  that is itself a reference (`${GITHUB_TOKEN}` in a repo `.mcp.json`, `${HOME}/bin`) stays as written, so
  Claude Code expands it as it would from the file. Tool names that are not one token
  (`[A-Za-z0-9_-]`, ≤ 64) are never put in `--allowedTools`/`--disallowedTools`. No file, log or
  command line holds it. Bots: the extra servers go into the turn's `--mcp-config` file next to
  `cortex` (still `--strict-mcp-config`); a full grant adds `mcp__<server>` to `--allowedTools`; a
  **read-only** grant adds one `mcp__<server>__<tool>` per tool with `readOnlyHint` and puts the server's
  other known tools in `--disallowedTools` (a read-only grant on a server never tested, or with no
  read-only tool, leaves the server out and the run log says so). The system prompt lists the granted
  servers. With nothing granted the arguments are exactly those of T17. Sessions (Claude Code only):
  inline `--mcp-config` (no strict: Claude Code still reads the worktree's own `.mcp.json`), the same
  allow/deny rules, the values in the environment; a granted server never takes the name of one of the
  area's own servers (its allow rule would cover theirs).
- **Scope and default policy** (I13): a bot created from now on gets `allAreaMcps =
  ownAgentsGetAreaMcps`, which covers the servers **added in Cortex** for its areas; a repo or plugin
  server always needs its own switch (it runs a command the repo controls), and the switch holds a
  fingerprint of its launch (`grants.<id>.pin`, SHA-256 of command, args, URL, env, headers): if the
  area's file changes it, the server is left out (and shown off) until switched on again. A server whose
  launch names Cortex's placeholders (`CORTEX_MCP_V…`) is always left out; a marketplace agent gets only its own servers unless
  `marketplaceAgentsGetAreaMcps`. The policy applies when an agent is created and **never widens an
  existing one**. Migration: on the first start with a writable folder and no registry file, every
  existing bot is recorded with `allAreaMcps: false`; a missing record means nothing granted.
  Duplicate copies the scope, delete forgets it.
- **Call log** `<data>/mcp-log.jsonl` (new, append only): every `mcp__<server>__<tool>` tool use seen in a
  bot's or a chat's stream, paired with its result: time, agent kind and id, area, server, tool, entry,
  ok, duration. **Never arguments or results.** The views read the last 2 MB.
- **Test connection**: stdio servers are started in the area folder (added) or as before (repo, through
  `probe_mcp`, now recorded in the registry); HTTP servers are called with `/usr/bin/curl --config -`
  (URL, headers and body on stdin, never on the command line; no proxy, no redirects, 10 s). Always
  after a confirmation.
- **UI**: Knowledge › MCP servers (`src/files/KnowledgeSources.tsx`, «+» opens `src/mcp/AddMcpSheet.tsx`),
  the entry view (`src/files/ItemView.tsx`: edit, areas, remove, test, calls), «MCP servers it can use»
  in a bot's Settings and in an agent's page (`src/mcp/McpScope.tsx`), Settings › Agents › «MCP servers
  of new agents», the New Session switches. Store: `src/state/mcp.ts`.
- **IPC**: `mcp_registry`, `mcp_save_entry`, `mcp_remove_entry`, `mcp_attach`, `mcp_test`, `mcp_test_draft` (T21d), `mcp_scope`,
  `mcp_set_grant`, `mcp_set_own`, `mcp_policy`, `mcp_set_policy`, `mcp_calls`; `start_session` takes
  `mcp`. Samples: `ipc-samples/mcp-registry.json`, `mcp-scope.json`, `mcp-calls.json`,
  `mcp-entry-input.json`; `mcp-probes.json` gained `readOnlyTools`.

## Tabs in the Notes pane (T16a)

- **State**: per project and bot in `tauri-state.json`, key `tabs`
  (`{ "items": [{ "path": "<relative>", "pinned": bool }], "active": <index> }`, `TabsState` in
  `src-tauri/src/app_state.rs`). Lenient reading entry by entry: a wrong entry (not an object, a path
  that is absolute, has `..` or `~`, a duplicate) is dropped, a wrong `pinned` is `false`, at most 30
  (`MAX_TABS`), the active one follows its tab (by the index as written) or falls back to the first;
  nothing valid left = no `tabs`. A change (`update_state`) with a tab path outside the folder is
  refused, like `file`. `file` is still written (the active tab's note), so an older build restores
  that one; without `tabs`, `file` opens as one tab. Empty tabs («New tab») are not saved. Unsaved text
  is not saved there (autosave already wrote it).
- **Setting**: `notesView` in `tauri-settings.json` (`knowledge` | `folders`, default `knowledge`), read
  leniently (an unknown value is the default, the rest of the file holds). Since T18a it is the
  «Notes | Folders» toggle of the Knowledge section.
- **Code**: the rules are pure functions in `src/files/tabs.ts` (`placePath`, `moveTab`, `setPinned`,
  `removeTab`, `toSaved`/`fromSaved`, `tabShortcut`); the strips and their actions live in
  `src/state/files.ts` (`open[project]` is always the active tab's path, so everything that read the
  open file keeps working); the strip is `src/files/NoteTabs.tsx`; the menu is `src-tauri/src/menu.rs`
  (`close_action` decides tab or window, unit-tested). Editors of inactive tabs are unmounted:
  `NoteEditor` starts from the draft, else from `base` (the last text read or written; the text read at
  opening is stale after a save), and restores selection and scroll from `rememberView`/`viewOf`.

## Pick up where you left off (T11)

- **File**: `<data>/tauri-state.json` (`src-tauri/src/app_state.rs`), keys `version` (1), `window`
  (`x`, `y`, `width`, `height` in points, `maximized`, `fullscreen`), `location` (`kind` plus `id` for
  project and bot), `projects` and `bots` (per UUID: `pane`, `sidebarTab`, `chatID`, `terminalID`,
  `sessionID`, `file`, `sideFile`, `liveTerminals`; empty keys are not written). A complete sample in
  `ipc-samples/app-state.json`. Lenient reading field by field: a wrong value is
  dropped by itself, the rest holds (since T22d an unknown key is kept, see «Reopen where you left off for
  every view (T22d)»); a file that cannot be read (broken JSON, newer version) goes to
  `tauri-state.json.illeggibile-<date>` and it starts from the defaults, with a warning. `file` and
  `sideFile` only relative to the project's folder (no absolute paths, `..`, `~`). Entries of projects
  and bots that no longer exist are removed at the next write (not if `projects.json` is unreadable:
  better to keep them than to lose them). When read-only the state stays in memory.
- **Writes**: a `cortex-stato` thread batches them, 500 ms after the last change (`STATE_DEBOUNCE`),
  plus one on close (`RunEvent::Exit`), atomic (`json_io::write_json_atomic`). The view sends only the
  places that changed (`update_state`, comparison by reference on the stores, no polling);
  `liveTerminals` is written only by Rust.
- **Migration**: without `tauri-state.json` the `location` comes from `lastLocation` of
  `tauri-settings.json`; the first save writes the state and does not touch `tauri-settings.json`.
  `select` no longer writes `lastLocation`.
- **Restore** (`src/state/resume.ts`): at startup the state seeds the stores (tab, terminal, Session,
  bar 2 tab, chat to reopen). The first time you open a place its references are checked
  (`file_status` for files, `list_sessions` for the Session, the chat index, the terminal list) and it
  falls back a level as in the spec's table, with at most one closable line (`RestoreNotice`) under the
  tabs. A place never opened in this launch stays on disk as it was.
- **Terminals**: on exit (`RunEvent::Exit`), **before** any signal, Rust marks every live terminal
  `stopReason: restart` (record saved), puts the ids in its project's `liveTerminals` (shells and
  agents) and writes the state; then it closes the processes as before. At restart those terminals are
  «Paused · restart» and **none restarts**: Rust starts no PTY at startup. With the switch
  (`reopenLiveTerminals` in `terminal-settings.json`) on, opening the project the view asks for
  `take_live_terminals`: Rust chooses (not alive, most recent first, agents up to `maxLiveAgents` minus
  the live ones, shells always) and removes them from the list; the view reopens them with
  `reopen_terminal` (Claude with `--resume <id>`, like T10a's Reopen), each with its channel. Off:
  `take_live_terminals` answers empty and `liveTerminals` stays for the time you turn it on.
- **Window** (`src-tauri/src/window_geometry.rs`): in `setup`, before `WebviewWindowBuilder`, Rust
  reads `window` and the screens (`available_monitors`, `primary_monitor`, `work_area`, in points with
  `scale_factor`). Visible if a strip of the title bar (30 pt) touches a screen for at least 100×20 pt;
  otherwise centered on the main one and reduced to the work area (minimum 900×600). Maximized and full
  screen are passed to the builder; the «normal» size stays the previous one. Saved on `Moved`,
  `Resized`, `CloseRequested` and on exit. **No plugin** (`tauri-plugin-window-state` is not needed:
  Tauri's APIs are enough).
- **Temporary folder** (`data_dir::is_temporary`): `/tmp`, `/private/tmp`, `$TMPDIR` and their
  canonical forms. `BootInfo.tempDataDir`; banner `TempDataBanner` (hidden with `CORTEX_SMOKE`) and a
  yellow line in Settings › Data, next to the path and to «Show in Finder» (`reveal_data_dir`,
  `open -R`).
- **IPC**: `load_state` → `AppStateFile`; `update_state(patch)` with `{location?, places}` (keys
  `<UUID>` or `bot:<UUID>`; `null`/absent = «nothing»); `take_live_terminals(projectId)` → ids;
  `reveal_data_dir`. `BootInfo` carries `state`, `stateWarning`, `tempDataDir`. Samples:
  `ipc-samples/app-state.json`, `app-state-patch.json`, `boot-info.json`.

## Step zero (to be checked by hand)

Not verified with the real CLI (neither the tests nor the smokes run it). The outcomes in use are the
constants of `src-tauri/src/claude_session/compat.rs`; if a point does not hold, change it **only**
there and rebuild. First, once, the test environment (everything in `/tmp`; the first `claude` asks for
the login **in this test configuration**, it does not touch `~/.claude`):

```sh
export T=/tmp/cortex-passo-zero
rm -rf $T && mkdir -p $T/home $T/cfg $T/out $T/repo
export HOME=$T/home CLAUDE_CONFIG_DIR=$T/cfg
cd $T/repo && git init -q && echo ciao > README.md && git add . \
  && git -c user.name=prova -c user.email=prova@local commit -qm inizio
# The real cortex-hook (every start with a Claude terminal leaves it there, scripts/smoke-t10a.sh too):
H=/tmp/cortex-tauri-t10a/hooks/cortex-hook; ls -l $H
# The --settings file as Cortex writes it (same shape as hooks::settings_value):
cat > $T/settings.json <<JSON
{ "hooks": {
  "UserPromptSubmit": [ { "hooks": [ { "type": "command", "command": "'$H' user-prompt-submit '$T/out/turni.jsonl'", "timeout": 10 } ] } ],
  "Stop": [ { "hooks": [ { "type": "command", "command": "'$H' stop '$T/out/turni.jsonl'", "timeout": 10 } ] } ],
  "Notification": [
    { "matcher": "idle_prompt", "hooks": [ { "type": "command", "command": "'$H' idle-prompt '$T/out/turni.jsonl'", "timeout": 10 } ] },
    { "matcher": "permission_prompt", "hooks": [ { "type": "command", "command": "'$H' permission-prompt '$T/out/turni.jsonl'", "timeout": 10 } ] } ] } }
JSON
# A «user» hook in the test configuration (for point 2):
cat > $CLAUDE_CONFIG_DIR/settings.json <<JSON
{ "hooks": { "Stop": [ { "hooks": [ { "type": "command", "command": "echo stop-utente >> '$T/out/utente.txt'" } ] } ] } }
JSON
```

1. **`--settings` with `hooks` in interactive mode** (`HOOKS_VIA_SETTINGS`, now `true`).
   `cd $T/repo && claude --settings $T/settings.json`, type `ciao`, wait for the answer, then **type
   nothing for 70 s**, then `crea il file prova.txt con scritto ok` (“create the file prova.txt
   containing ok”; in default mode it asks for permission: do not answer right away), then `/exit`.
   Look at `cat $T/out/turni.jsonl`: a `user-prompt-submit` line with `"prompt":"ciao"`, a `stop` one
   with `last_assistant_message`, an `idle-prompt` one after ~60 s, a `permission-prompt` one; all with
   the same `session_id`. **It holds** if they are there. **Fallback** (`false`): no `--settings`, no
   capture (the placeholder «The turns of this span are in the Claude session» stays), pause on silence
   like the other agents.
2. **The user's hooks stay active** (`USER_HOOKS_KEPT`, now `true`). In the same run as point 1:
   `cat $T/out/utente.txt` must have a `stop-utente` line for every answer, **besides** the `stop`
   lines of `turni.jsonl`. If only one of the two is there, `--settings` replaces instead of adding up:
   **fallback** `false` (like point 1: Cortex must not switch off your hooks).
3. **Interactive `--resume <id>` resumes a session born with `-p`** (`RESUME_FROM_PRINT`, now `true`).
   `ID=$(uuidgen | tr A-Z a-z); cd $T/repo && claude -p --session-id $ID "ricorda la parola mandarino, rispondi solo ok"`
   (“remember the word mandarino, answer only ok”), then `claude --resume $ID` and ask
   `che parola ti ho chiesto di ricordare?` (“which word did I ask you to remember?”). **It holds** if
   you see the previous turn in the history and the answer is «mandarino». **Fallback** (`false`):
   «Continue in terminal» of a chat already started answers `notAvailable` and the chat stays in chat
   (chats never started open anyway, with `--session-id`).
4. **`--resume <id>` from another folder (worktree)** (`RESUME_ACROSS_WORKTREES`, now `false`, that
   is the fallback). `git -C $T/repo worktree add -q $T/wt -b prova && cd $T/wt && claude --resume $ID`,
   the same question as point 3. **It holds** if it resumes (answers «mandarino»); it does not hold if
   it says the session does not exist or opens an empty one. If it holds: `true`, and a chat already
   started that moves to a new Session follows it and resumes with `--resume` in the worktree.
   **Fallback** in use: «Restart with a summary» (new chat, new id, in the worktree; the old chat stays
   intact).
5. **(T10b) `--settings` with `theme`** (`THEME_VIA_SETTINGS`, now **`true`**, as the documentation
   says: it is T10b's main way). First note the stored theme:
   `grep -rho '"theme": *"[^"]*"' $CLAUDE_CONFIG_DIR > $T/out/tema-prima.txt`. Then, in macOS's
   Terminal (or in iTerm) with a profile with a recognizable ANSI palette:
   `cd $T/repo && claude --settings '{"theme":"light-ansi"}'`, `/exit`, and
   `claude --settings '{"theme":"dark-ansi"}'`, `/exit`. **It holds** if: the TUI uses the profile's 16
   colors instead of its own (changing the profile changes Claude's colors too), `/config` shows
   `light-ansi` / `dark-ansi`, and after exiting `grep -rho '"theme": *"[^"]*"' $CLAUDE_CONFIG_DIR | diff
   $T/out/tema-prima.txt -` prints nothing (the theme was not stored). Also try the file as Cortex
   writes it, with the hooks **and** the theme together: `jq '. + {theme:"dark-ansi"}' $T/settings.json >
   $T/settings-tema.json && claude --settings $T/settings-tema.json`: theme applied and lines in
   `$T/out/turni.jsonl` as in point 1. Try it inside Cortex (no real data: everything in `/tmp`):
   ```sh
   CORTEX_CLAUDE_BIN=$(command -v claude) CORTEX_DATA_DIR=$T/cortex \
     ~/wip/personal/cortex/tauri/src-tauri/target/debug/cortex-tauri
   ```
   (with the test `HOME` and `CLAUDE_CONFIG_DIR` already exported; run `command -v claude` **before**
   changing `HOME`, if the PATH depends on your profile). Add the project `$T/repo`, + New terminal ›
   Claude Code: Claude's colors follow the project's theme; Settings › Terminal › Colors › «Classic» and
   a new Claude terminal: xterm's colors. **Fallback** (`false`): no `theme` in the file, Claude uses
   its own theme; the terminal takes the palette anyway (the TUI draws in truecolor on top, and the
   marks on the `❯ ` lines stay).
6. **(T10b) A custom theme without writing in `~/.claude`** (`THEME_PLUGIN_DIR`, now `false`). The
   format Cortex would write is in `src-tauri/src/claude_session/theme.rs` (constants
   `PLUGIN_MANIFEST`, `PLUGIN_THEMES`, `USER_MESSAGE_KEY`), **not verified**. First check whether it
   exists: `claude --help | grep -i -E 'plugin-dir|theme'` and, in the TUI, `/theme`. Then the same
   plugin by hand:
   ```sh
   P=$T/plugin; mkdir -p $P/.claude-plugin $P/themes
   echo '{"name":"cortex","version":"1.0.0"}' > $P/.claude-plugin/plugin.json
   echo '{"name":"Cortex chiaro","base":"light-ansi","colors":{"userMessageBackground":"#dbd9e6"}}' > $P/themes/cortex-chiaro.json
   ls -R $CLAUDE_CONFIG_DIR > $T/out/cfg-prima.txt
   cd $T/repo && claude --plugin-dir $P --settings '{"theme":"custom:cortex:cortex-chiaro"}'
   ```
   Type a line. **It holds** if your message has the faint lilac band (or anyway the background
   changes), `/theme` lists «Cortex chiaro», and after `/exit` `ls -R $CLAUDE_CONFIG_DIR | diff
   $T/out/cfg-prima.txt -` shows no theme file. If the format is a different one, fix the constants in
   `theme.rs` and run it again with that. If it holds: `THEME_PLUGIN_DIR = true`; Cortex writes the
   plugin to `<data>/claude-theme/` (never under `~/.claude`) and passes `--plugin-dir` plus
   `"theme": "custom:cortex:cortex-chiaro"` / `cortex-scuro`. **Fallback** in use: `light-ansi` /
   `dark-ansi` plus xterm's bars on the `❯ ` lines.

**T11 note** (no new constant: the restore uses the outcomes above). «Reopen the terminals that were
live» and Reopen of a «paused · restart» terminal pass `--resume <id>` like T10a's Reopen: for chats
started with `-p` **point 3** applies. In addition, a session born **in the TUI** and closed by Cortex
on exit (SIGHUP, then SIGTERM and SIGKILL at intervals) must resume:
`ID=$(uuidgen | tr A-Z a-z); cd $T/repo && claude --session-id $ID`, type `ricorda la parola
mandarino, rispondi solo ok`, wait for the answer; from another terminal (same `HOME` and
`CLAUDE_CONFIG_DIR`) `pkill -HUP -f "session-id $ID"`; then `claude --resume $ID` and ask `che parola ti
ho chiesto di ricordare?`. **It holds** if it answers «mandarino». If it does not hold, the terminal
reopens with an empty session (no data lost: the chat and the captured turns stay); the fallback would
be `RESUME_FROM_PRINT = false` in `compat.rs`, which however also switches off «Continue in terminal»
for chats already started.

At the end: `unset HOME CLAUDE_CONFIG_DIR` (or close the terminal) and `rm -rf $T`.

## Chat mode Full (T33)

**What «terminal-equivalent» means.** A Full chat turn is `claude -p <prompt> --output-format stream-json
--verbose --include-partial-messages --session-id|--resume <id>` (plus `--model`, `--add-dir` for attachments and
the mode line, `--setting-sources user,project,local` and `--settings <turn file>`): **no** `--tools`, `--allowedTools`, `--disallowedTools` or
`--permission-mode`. Claude Code then has every built-in tool (Bash included), the user's settings (its
`permissions` and `defaultMode`) and the user's MCP servers, as a `claude` typed in a terminal. The chat's Bash,
MCP and «Area: settings loaded» choices are not passed in Full. T34 (M6): the setting sources are the user's,
the project's and the local ones, as a `claude` typed in that folder (until T33 they were the user's only). The
turn cannot write `.claude/` or `.mcp.json` in its folder, so it cannot change the next turn's settings, hooks or MCP servers.

**Sandbox and Cortex's own files (T34).** Every Full turn (an area chat's, or a bot's own chat) runs with a
private `--settings` file, removed with the turn. That file turns on Claude Code's Bash sandbox:
`sandbox.enabled`, `allowUnsandboxedCommands: false`, `failIfUnavailable: true`. It keeps Cortex's data out of
the sandbox's writes and out of Edit/Write: `<data>`, the cwd's `.claude/`, `.mcp.json` and the git metadata that names commands (hooks, `core.hooksPath` such as
`.husky/`, config, submodules, worktrees, a worktree's `.git` file), and for a bot every
area and every other bot.
- *Guarded files.* While a Full turn runs, Cortex guards its own files: `chat-full-mode.json`, `bots/*/bot.json`,
  `hooks/`, `claude-theme/`, `shell-integration/`, and every chat's mode. They are checked before anything trusts
  them (a mode change, a turn's launch, a chat loaded from disk, a bot's `cortex_*` call, a bot change) and at the
  turn's end.
- *A change is put back:* a new file becomes `<name>.refused`, and a raised chat mode is lowered. One Attention
  («A Full turn changed Cortex's own files», or «“<bot>” changed Cortex's own files in a Full chat») names the
  files.
- *Planned settings.* A bot's `cortex_*` tools use its settings as the turn was planned. A change during the
  turn only lowers them.
- **Caveat.** The sandbox confines Bash, not the `excludedCommands` of the user's or the project's settings, hooks (a hook script in the repo is
  writable by the turn) or MCP servers. Claude Code calls it «not a security boundary». For Cortex's own files the
  boundary is the put-back above. Other files (the areas, `~`, `~/.claude`) are not guarded. A terminal bound to a
  Full chat is interactive and not guarded.
- **Where no sandbox can start** (native Windows; Linux/WSL2 without bubblewrap), a Full chat turn is refused by
  Claude Code. Use a terminal there.

**Its limit.** A chat turn is headless (`-p`): a tool that needs permission and that the user's settings do not
allow (`permissions.allow`, `permissions.defaultMode`) is **refused, never asked**. The refusal arrives as a
structured denial and shows the usual denial box, but in Full it proposes no «Allow» (a chat rule would not be
passed): it says «<tool> was refused. This chat is in Full: Claude Code's own settings decide permissions, and a
chat turn cannot ask. Allow the tool in your Claude Code settings (permissions.allow) or use Continue in
terminal, where Claude asks.» `allow_denied` is refused in Full. So Full is as capable as the
user's settings make it: with `defaultMode: default` and no allow rules even an edit is refused; with
`acceptEdits` or `auto` it works as in the terminal. Cortex never adds `auto` or `bypassPermissions`.

**Choosing it.** Only the chat's mode menu (`set_chat_mode`), or a bound chat through the terminal bar. Never a
default: Settings › Chat does not list it, `agents.json` `chat.defaultMode: "full"` reads as Read, `create_chat`
refuses `mode: full`. A bot chat or the Cortex chat refuses it (`NotAvailable`); Ask chats are fixed. No
`cortex_*` tool, bot, pipeline, proposal or handoff calls `set_mode` (a test scans the sources). Full writes like
Edit: it takes the folder's lock (busy → the turn runs read-only and the chat says so).

**Main folder.** In a Session's worktree Full needs no confirmation. In the main folder the first Full of an area
asks once («Full gives Claude the same tools as in a terminal…»); the answer is kept in
`<data>/chat-full-mode.json` (`{ "version": 1, "areas": { "<AREA-UUID>": "<ISO date>" } }`, Tauri-only, read at
every check; unreadable or newer → no area confirmed, never overwritten). The area's sidebar shows «Full in main
folder · Revoke» while it holds; after Revoke the next Full asks again, and every Full chat of the main folder
turns Read at once (a running turn is stopped, and a Claude terminal still running it is stopped too; the tab
stays and its next start is in Read), with its line. A chat file saying Full there without the
confirmation (edited by hand) is lowered at its next turn, with its line.

**Bots.** A bot drives an existing Full chat (`cortex_send_to_chat`) only with a proposal unless it has «Full
access»: `chat_writes_main` counts a Full chat as main wherever it is, since Bash and the user's MCP servers do not
stay in a worktree. T33b: only a bot in «Full access» can set Full, with `cortex_set_chat_full { projectID?,
chatID? }` (every other mode is refused, naming it):
- *An area chat* of an enabled area, never an Ask chat or the Cortex chat. In a worktree it applies; on the main
  folder only if the user already confirmed the area (a bot never confirms): otherwise the chat keeps its mode and
  shows «“<bot>” asked for Full: the main area folder needs your confirmation first …», and the tool returns it.
  Its turns are T33 Full turns (setting sources and sandbox included); the user's Revoke lowers a bot's Full on the
  main folder like the user's own (at once, with its line, its running terminal stopped, «set by» cleared).
- *Its own chat* (no `projectID`: the chat the turn answers in, or `chatID`), Claude Code bots only. Its turns
  then pass no `--tools`, `--allowedTools`, `--disallowedTools` or `--permission-mode`; they keep
  `--setting-sources user` (settings the bot could write in its own folder are never loaded), the bot's system
  prompt (plus «This chat is in Full»), its folder as cwd, `--add-dir` for its enabled areas, `--mcp-config` +
  `--strict-mcp-config` (its own MCP servers only) and `--settings <turn file>` (private, `create_new`, removed with
  the turn) allowing `mcp__cortex` and the granted tools, denying a read-only grant's others and Edit/Write on the
  bot's control files (`bot.json`, `SOUL.md`, `MEMORY.md`, `.stato.json`, `istruzioni/`, `registro/`, `chats/`,
  `.history/`, `.claude/`, `CLAUDE.md`), on every area's folder (enabled or not, T34) and on all of Cortex's data
  (`<data>/*.json`, every `<data>` folder such as `conversations/`, `hooks/`, `shell-integration/`, `attachments/`,
  `.run/`, every other bot's folder, `bots/*/bot.json`). The same paths are the sandbox's `denyWrite` (T34). After
  the turn, any Cortex-owned file changed outside Cortex is put back as it was, with an Attention and a log line.
  **Reach gained:** the built-in tools the user's Claude Code settings allow (Bash, Edit, Write, web) and their
  `permissions.defaultMode`; writes in its own folder except its control files. The areas stay read-only for
  Edit/Write (edits go through a Session). **Caveat:** Bash, when the user's settings allow it, is not confined by
  path (as in a T33 Full chat): it could write the areas and the bot's control files, read the turn's environment
  (the granted MCP servers' secrets) and `<data>/.run/`. Give «Full access» only to a bot you would trust with your
  terminal. Background runs and tasks stay read-only.
- *Shown and rechecked.* `modeSetBy: { botID, name }` in the chat file (optional key; Swift ignores it), the footer
  «Full · set by <bot>», one line per change («Mode Read → Full: set by “<bot>” (Full access).») and an entry in the
  bot's log; Duplicate and «Use a new Session» keep it; an unreadable `modeSetBy` reads as an unknown bot (lowered at
  the next turn), never as the user's. Before each turn `bots::mcp::full_by_bot` is asked again: a bot lowered from
  «Full access», paused, archived, deleted or no longer enabled on the area loses it («Mode Full → Read: set by “<bot>”, but …»); a terminal bound
  to such a chat starts in Read. The user's own mode choice clears `modeSetBy`.

**Attachments.** In Full an attachments folder gets only `--add-dir` (there is no deny list): the agent can
write to the copies, as a terminal `claude` could.

**No silent downgrade.** Wherever Cortex lowers a chat's mode the chat gets one system line «Mode <from> →
<to>: <reason>.»: a new chat whose default writes, in the main folder; a chat linked from a terminal started in a
writing mode without the tab's confirmation (or a record saying Full); a folder change (Edit or Full → Read); Full
in the main folder without the area's confirmation; a bot chat file saying Full. The busy-folder line («Writing in
this folder is taken…: this turn starts read-only») stays as it was.

**Mode line.** Every area chat turn ends with `--append-system-prompt "Cortex chat, mode <Mode>: …"` (one line,
`chat::runner::mode_line`): Read/Plan «Read Glob Grep only, no Bash (or Bash only for: …), no file edits», Edit
«Read Glob Grep Edit Write …», Full «same tools as a terminal claude; the user's Claude Code settings decide
permissions, and a tool they do not allow is refused without asking». `runner::arguments` is byte-identical for
Read, Plan and Edit; the line is appended after it. Bot, Ask and Cortex turns are unchanged (their planner has its
own system prompt).

**Terminal.** A Claude terminal bound to a Full chat starts with no `--permission-mode` and no tool flags (an
explicit per-chat user choice, I25). T36 supersedes the next two statements: the terminal bar's menu of a plain
terminal offers Full, and a terminal the user opens starts in Full (see «Terminal brains» below); an unbound
record saying Full starts in Read only where the area's confirmation is missing. After a Revoke the chat is already Read (with its line) and its running terminal
is stopped (`ChatTerminals::revoke_full_mode`), so it starts again in Read.

**Compatibility.** On disk the chat's `mode` is `"full"`. Swift reads an unknown mode as `.readOnly`
(`try? decodeIfPresent`), Rust's `lenient` too; Swift never sees Full as a default.

**Tests.** `src-tauri/tests/t33_chat_mode_full.rs` (argv per mode, area confirmation, downgrade lines, mode
line, hard rule, denials), `t24a_terminal_mode.rs` (a Full chat's terminal), `src/test/t33.test.tsx` (menu,
confirmation, footer and list label, Settings, Revoke). T33b: `t33b_bot_full.rs`, `src/test/t33b.test.tsx`.

**To try by hand (Francesco, his window).** A Full chat on a real repo: run a project CLI and `gws auth status`;
then Revoke in the area's sidebar and check that the chat says «Mode Full → Read: …» at once.

## Terminal brains, Full by default, profiles (T36)

Spec: `docs/impl/T36-terminal-brain-profiles.md`.

- **One picker** (`src/terminal/BrainPicker.tsx`) in «+ New terminal», in the empty Terminal pane (every brain,
  not only Shell and Claude Code) and in the terminal bar. Each brain has a two-letter monogram (no vendor logos),
  its name and its state: Ready, Needs sign-in, Not installed, Disabled by probe (a status of the bundled
  `engines-probe.json` outside the working ones). A state other than Ready shows its reason and its fix inline
  (the sign-in command, the install path or override variable, why the probe refused it) and «Detect again».
  Needs sign-in still opens: the program signs in itself. The selected brain shows its profile and its model,
  from Rust's lists (`terminal_brains`).
- **Full by default.** A Claude Code terminal the user opens (`open_terminal` → `TerminalStore::open_user`) with no
  remembered choice starts in Full: no `--permission-mode` and no tool flags, like `claude` in Terminal.app.
  Cortex keeps its session flag and its own `--settings` file (hooks, theme). In the area's main folder Full asks
  the area's confirmation once (T33's `chat-full-mode.json`, the same as a chat's menu; Revoke in the sidebar
  asks again and stops the running Full terminals there). A worktree never asks. Without the confirmation a
  restart runs in Read, with one line. Bots never get this default: `TerminalStore::open` (bots, the old paths)
  keeps Settings › Chat's default, which is never Full. I25 holds: no path yields `auto` or `bypassPermissions`.
  At its first prompt a Full terminal becomes a Full chat (T10a), so it stays Full after a restart.
- **Profiles.** Claude Code: Read, Plan, Edit, Full and the user's own: each `settings.<name>.json` in the Claude
  config folder (`$CLAUDE_CONFIG_DIR`, else `~/.claude`; `settings.json` and `settings.local.json` are not
  profiles). Only the names are listed; the file is passed as `--settings <file>`, alone, because `--settings`
  takes one value: Cortex's hooks and theme file stay out, so that terminal never becomes a chat (one line says
  so). A profile of the user's is Full-class (the file decides), with the same area confirmation. Codex: its
  defaults or a `[profiles.<name>]` of `$CODEX_HOME/config.toml` (else `~/.codex`), passed as `--profile <name>`;
  only the table names are read. The other agents: their defaults. A profile gone since → Claude Code in Read,
  Codex with its defaults, with one line. Models: Claude Code's default or `fable` / `opus` / `sonnet`
  (`--model`); the others their own. The picker sends Default as `""` (an explicit choice); no value means the
  area's remembered one. Once a terminal becomes a chat its restarts take the chat's model, and the bar stops
  showing the terminal's.
- **Remembered per area**: `<data>/terminal-defaults.json`, `{ "version": 1, "areas": { "<AREA-UUID>": {
  "program", "profile", "model" } } }`, written at every open or switch; the picker starts from it.
- **Switching** brain, profile or model in the bar (`switch_terminal`) restarts the terminal in its tab, with a
  line: «Switched to Claude Code · Plan · opus: a new conversation.» (or «the conversation resumes» when Claude
  Code returns to a used conversation). A terminal that continues a chat changes the chat's mode with a built-in
  mode; another brain, a profile of the user's or a model makes it leave the chat (the chat keeps its
  conversation, the terminal starts its own), with one line.
- **Not in this round**: the area chats keep their agent picker (its job is the headless engine check, not a
  clean swap); Bots and Sessions keep theirs.
- **Tests**: `src-tauri/tests/t36_terminal_brains.rs` (argv with a fixture HOME and fake agents),
  `terminal::brains` unit tests, `src/test/t36.test.tsx`.

## Chat

- Executable: `CORTEX_CLAUDE_BIN`, otherwise `claude` from the login shell's PATH (`$SHELL -l -c
  'command -v claude'`, once, timeout 5 s, the environment is not printed). Arguments like
  `ClaudeChatRunner` (the prompt as the argument of `-p`; `--setting-sources user` or
  `user,project,local` with the project's MCP servers; `--tools`/`--allowedTools`/`--disallowedTools`
  from the mode and the permissions).
- Process in its own group (`process_group(0)`), stdout and stderr on the same pipe; Stop = SIGTERM to
  the group, SIGKILL after 1.5 s; inactivity timeout 120 s with a single timer (`recv_timeout`) →
  «stuck?» with Wait (re-arms) and Stop. On app exit: Stop of every turn (at most 3 s).
- Lock (`lock.rs`): per canonical path, a guard with `Drop` (release on end, Stop, crash, SIGKILL). In
  Edit, if the folder is busy, the turn runs read-only and the chat says so.
- Pane: a composer that grows up to 40% of the window (Enter sends, ⇧Enter new line, IME respected),
  the user's message visible at once, events queued and applied **once per frame**
  (`requestAnimationFrame`, with a 50 ms backup timer because with a hidden window rAF may not arrive),
  closed blocks of the message cached (`src/chat/blocks.ts`, the open tail is plain text), the list
  virtualized beyond 200 items, consecutive tools in one row «▸ N tools used», scroll that follows the
  bottom only if you were at the bottom («↓ new messages»), footer «folder: … · mode ▾» with the lock
  owner. At the end of a turn the chat is read again from disk.
- Bar 2 › Chat: + New chat, 5 recent ones by last activity, a collapsible Archived (archived by hand,
  idle for 4 days — a **view** rule, no file changes — and the ones beyond the first 5), menu Rename /
  Archive / Duplicate, a dot while answering. Opening a project reopens the most recent chat.

## Terminal

- `pty/`: `portable-pty`, child as group leader (`setsid`), size set before the start,
  `TERM=xterm-256color`, `TERM_PROGRAM=Cortex`, `COLORTERM=truecolor`. The exit is read with
  `waitid(WNOWAIT)`: the pid stays the child's as long as the signals may be needed. Close: SIGHUP →
  SIGTERM → SIGKILL every 2 s, to the child's group and to the foreground job's; after the child is
  reaped only to the groups (a reused pid is never hit). Claude first gets two Ctrl+C and 2 s of time
  (bot spec §12.3). On app exit: all closed within 3 s, then SIGKILL to whoever remains.
- Command like `TerminalCommandBuilder`: the login shell (`$SHELL -l`, or the one of the settings) runs
  the launch script; agents with the detection's PATH; Claude with `--session-id` the first time and
  `--resume` after the first send (⇧Enter does not count), renderer from `claudeRenderer`.
- Lock: a terminal with an agent takes the folder's lock (`terminale <id>`) and gives it back on exit;
  busy folder → «start anyway?» before creating anything. A vanished worktree → the terminal restarts
  in the main folder with a notice.
- View: one xterm instance per terminal, which survives tab or project changes; opened only when the
  view knows its real grid. WebGL if it holds up, DOM at the first error (also on a lost context) and
  for every terminal after; the Settings switch applies to new ones. ⌘C copies if there is a selection,
  ⌘V pastes, ⌘F searches, ⌘+/⌘− font size.

## Sessions

- Like `WorktreeService`/`SessionStore`: a git project is required; branch `cortex/<slug>` (slug from
  the title or the first line of the task; `-2`, `-3`… if taken), worktree in
  `<repo>/../.cortex-worktrees/<project>/<slug>`; agent in the worktree with the lock `sessione <id>`,
  stdout and stderr in the log and on the Channel. Arguments with flags that skip permissions are
  refused (checked on the provider's templates, before replacing prompt and worktree).
- Diff: the worktree against the merge-base with the starting branch (commits, uncommitted changes and
  new untracked files), per file and in blocks, truncated beyond 4,000 lines per file; vanished
  worktree → `git diff <base>...<branch>`.
- Approve: worktree and main repository clean, then `git merge --no-ff` into the starting branch;
  conflict → `merge --abort` and nothing changes. After the merge: worktree and branch removed, Session
  `completed` with the merge commit. Discard: worktree and branch gone even with changes. A single git
  operation at a time per repository.
- Log: a single listener per Session; reopening the pane you get the tail of the log (from the file and
  from memory for the running turn) plus what follows on the Channel, without gaps or duplicates.

### Fake Claude

`src-tauri/tests/fixtures/fake-claude` (`sh` only): writes stream-json lines taken from the samples of
the Swift tests. Scenarios: `ok`, `tools`, `denial`, `session_missing`, `silence`, `crash`,
`malformed`, `login_expired`, `slow` (a delta every 50 ms, 20 KB), plus `network` and `ignore_term`
(ignores SIGTERM). `FAKE_CLAUDE_SCENARIO` or `[scenario:name]` in the prompt; argv and cwd in
`FAKE_CLAUDE_LOG` (newlines inside an argument written as `\036`). The «CLI missing» case uses a path
that does not exist. Neither the tests nor the smokes ever run the real `claude`.

T10a, **interactive mode** (without `-p`, like the TUI in the PTY): records argv and cwd, prints
`claude-finto pronto> `, echoes the lines (`eco: <line>`), exits on `/exit` (0) and `/crash` (3),
`/permesso` asks for a permission; silent when idle, with `FAKE_CLAUDE_SPINNER=1` writes a character
every 200 ms, with `FAKE_CLAUDE_WORK_MS` it «works» silently between `UserPromptSubmit` and `Stop`.
With `--settings <file>` it copies the file to `$FAKE_CLAUDE_LOG.settings` and runs the declared hooks
with a JSON on stdin like the documented one (`session_id`, `prompt`, `last_assistant_message`,
`message`): `UserPromptSubmit` at every line, `Stop` after the echo, `Notification` `idle_prompt` after
`FAKE_CLAUDE_IDLE_MS`, `permission_prompt` on `/permesso`.

T10b: after `UserPromptSubmit` and before the echo it prints the line as it is, `❯ <line>` (as the real
TUI shows your messages), except with `FAKE_CLAUDE_NO_ECHO=1`; the `--settings` file copied to the log
carries `theme` too.

## Themes

`src/themes/themes.css` and the assets (Jost and EB Garamond woff2 fonts with OFL licenses, logos,
TeamSystem and SacredSpace tokens) are copied from `prototype-ux/src/themes/`. Built in: `system`
(Cortex Light/Dark), `teamsystem`, `sacredspace`. Resolution like Swift's `ThemeResolver`: project →
app → `system`, skipping the ids that cannot be drawn (unknown, or custom without valid tokens). The
global variant (Auto/Light/Dark; for SacredSpace Auto/Paper/Inverse) applies to all. The picker shows
five live cards: «Same as the system», Light, Dark (= `system` + variant), TeamSystem, SacredSpace. The
root and bar 1 follow the app's theme; bar 2 and the pane the project's. **Custom themes (T3).**
`themes.rs` validates the JSON files of `<data>/Themes/` like Swift's `DesignTokens.decode` + `validate`
(same order of checks, same messages and paths, English since T13a), with `system`'s fallbacks for the
missing keys; invalid files end up in the errors listed in Settings › Appearance. `import_theme`
refuses the reserved ids (`system`, `teamsystem`, `sacredspace`) and read-only mode. In the WebView a
custom theme is drawn on the Cortex look with `data-theme="<id>"` and a generated `<style>`
(`src/themes/custom.ts`): accent, surfaces, ink, lines, success, error, font, radii; `system:` colors
with a fixed value on macOS (red, blue, …) take that value, the semantic ones (`secondary`,
`separator`, …) leave Cortex's color. It is chosen among the picker's cards and, per project, in bar 2.

## Updates (T25a)

- **Inert build.** `src-tauri/tauri.conf.json` has no `plugins.updater` and no `createUpdaterArtifacts`.
  `updates::resolve` (`src-tauri/src/updates.rs`) decides at start: the updater is configured only with a non-empty
  `pubkey` and at least one `https://` endpoint (review fix N2: plain `http://` only in the debug override; the
  plugin would refuse it at every check, its `dangerous*` switch being stripped from the bundled config). Otherwise the plugin is not registered, no timer is started, no
  request is made, and Settings › Updates says «Updates are not configured in this build». `npm run tauri build --
  --debug --no-bundle` needs no secret.
- **How CI turns it on** (T25b): the release workflow writes a config overlay with `plugins.updater` (the public key
  from a repository variable, the endpoint `https://github.com/<repository>/releases/latest/download/latest.json`)
  and `createUpdaterArtifacts: false`, and passes it to `tauri build --config`, only when the signing secret exists
  **and the build is signed and notarized** (review fix S3). The updater artifact is made after the build by the one
  step that holds the key (review fix S4, «Releases (T25b)»). No key is ever committed.
- **Hardening.** From the bundled config `resolve` drops every `dangerous*` key (e.g. plain-HTTP transport), and it
  always sets `requireSignedVersion`, so the version is part of what the signature covers.
- **When.** After the first paint the WebView calls `updater_window_shown` (once): the first check runs then, never
  on the cold-open path. A timer thread asks every minute whether 6 h have passed since the last check
  (`updates::Schedule`, a pure function of the time it is given: no overlap, a manual check moves the next one).
  One check at a time; an error is a quiet line in Settings («Could not check for updates: …»), never Attention.
- **What the user sees (T35: About).** «About Cortex» (app menu on macOS, Help on Windows) is an in-app view, not
  the native panel: `0.2.0 · <commit> · <build date>`, «Updates from GitHub (not Apple-signed)» on an opt-in build,
  the state (no check yet, checking, up to date, update available · X.Y.Z with the release notes, downloading N %
  with **Cancel**, refused, ready, installs at next quit), **Download** only when there is an update, **Check for
  updates**, then **Restart now** / **Later**. An inert build says «Updates are not enabled in this build.» and has
  no Download (T35c, review L2: neutral, since an ad-hoc build without the opt-in has a key too). The release notes
  are plain text under «Release notes · from GitHub, not verified» (T35c, review L7: the minisign signature does not
  cover them, so nothing in them is rendered or clickable). A failed install is shown in About after the relaunch
  (T35c, review L1: `last-install-error` in the stage folder, read once). The rail's dot (an update found and not
  yet put aside) opens About; Settings › Updates is a link to it.
- **One flow** (`updates.rs`). `updater_download`: the plugin downloads and verifies the minisign signature (its own
  code, not a reimplementation); a signature error becomes «The update was refused: its signature does not verify.»
  and nothing is kept. A verified update is kept in `<app cache dir>/updates` (bytes + manifest with SHA-256), never
  in the data folder. **Restart now** goes through the normal quit path (`request_restart`): the Exit handler
  installs it and the app relaunches. **Later** (or no answer) installs it at the next quit, or at the next launch
  before the window if the app died first; the kept copy is checked again (SHA-256, version, signature) and deleted
  when it does not match. A translocated app, or one in a folder the user cannot write, gets no Download: the plugin
  would show an administrator password prompt, unannounced, during a quit or before the window opens (T35c, review
  L6: the earlier rationale, that the prompt could never run on the main thread, was wrong; `run_on_main_thread`
  runs synchronously there). `replaceable` checks write access only, so an ACL deny, `uchg` or macOS App Management
  can still reach that prompt. **Debug builds never install**: they record the artifact's version, size and SHA-256
  (`recordsOnly`) and delete the kept copy: that is the smoke's recorder.
- **Who installs (T35c, review M1, L4, L5).** Only the Cortex that holds the data folder's instance lock downloads
  or installs: a second, read-only instance never swaps the bundle another instance runs from. At quit the install
  runs before the lock is released. `update.json` records the bundle the Download was made from, and only a Cortex
  running from that bundle installs it (a stale copy elsewhere leaves it alone). A kept update that is not newer
  than the bundle on disk now (`CFBundleShortVersionString` of its `Info.plist`, e.g. a newer copy dragged in by
  hand) is deleted. A debug build without `CORTEX_UPDATE_DIR` keeps its updates in `<app cache dir>/updates-dev`,
  never in the release app's folder.
- **Data.** The update path does not know the data folder: `updates.rs` never reads or writes it (the smoke compares
  the folder's file hashes).
- **Network: the one exception** to «no network at runtime». The update check (and the download after Install) is
  the only network access Cortex makes at runtime, and only to the configured endpoints and the artifact URL they
  return. An inert build makes none.
- **Smoke override.** Debug builds read `CORTEX_UPDATER_CONFIG=<JSON with pubkey and endpoints>`; release builds
  compile it out (`updates::tests::override_only_in_debug_builds`, a `cfg` test for both profiles).

### Try T25a by hand

The smoke's throwaway key, isolated data, a loopback server; nothing leaves `/tmp`. Run `zsh scripts/smoke-t25a.sh`
once: it leaves the key pair and the signed artifact in `/tmp/cortex-t25a`. Then:

```sh
W=/tmp/cortex-t25a; P=/tmp/cortex-tauri-t25a-try; rm -rf $P; mkdir -p $P/home $P/data
/usr/bin/python3 -I -c 'import json,sys; w=sys.argv[1]; sig=open(w+"/www/Cortex.app.tar.gz.sig").read().strip()
plat={"signature":sig,"url":"http://127.0.0.1:8765/Cortex.app.tar.gz"}
json.dump({"version":"0.1.1","notes":"Hand test","platforms":{k:plat for k in ["darwin-aarch64","darwin-x86_64"]}},open(w+"/www/latest.json","w"))
json.dump({"pubkey":open(w+"/key.pub").read().strip(),"endpoints":["http://127.0.0.1:8765/latest.json"],
  "dangerousInsecureTransportProtocol":True},open(w+"/hand.json","w"))' $W
/usr/bin/python3 -m http.server 8765 --bind 127.0.0.1 --directory $W/www &
HOME=$P/home CORTEX_DATA_DIR=$P/data CORTEX_UPDATER_CONFIG=$W/hand.json src-tauri/target/debug/cortex-tauri
```

The Settings entry gets a dot; Settings › Updates shows «Update available · 0.1.1» and the notes. To see a refusal
first, swap in the smoke's tampered copy (`cp $W/www/Cortex.app.tar.gz $W/intact; cp $W/www/tampered.tar.gz
$W/www/Cortex.app.tar.gz`) and click Install: «The update was refused…». Put the intact copy back and click Install
again: it downloads, verifies and, being a debug build, records instead of installing. At the end
`kill %1; rm -rf $P $W`.

## Releases (T25b)

**Workflows.** `.github/workflows/release.yml` (push of a `v*` tag, nothing at workflow level; round 2 H1: three
jobs on three `macos-latest` runners: `build` with `contents: read` and no secret value, `sign` with no token
permission, `publish` with `contents: write` and no signing secret; T30a adds four `windows-latest` jobs with the same
split, see «Windows installer, signing and updates (T30)») and `.github/workflows/ci.yml` (every push and pull request, `contents: read`, no
secrets: `npm ci`, `tsc --noEmit`, `npm test`, a front-end build because `generate_context!` embeds `dist/`, then
`cargo test`, with npm and cargo caches; a `portability` job (T26a; review fix N9: its own job, its work dir
cached, full history for the ratchet's base); a job on `windows-latest` runs `npm test` and `cargo test`, Windows-only
tests included). The Rust toolchain is pinned by `../rust-toolchain.toml` (review fix N7; raise it on purpose, in its
own commit; a laptop's rustup fetches that toolchain once). Every action is pinned to a full commit SHA with its version in a comment.
No `set -x`, no environment dump, no secret in a `run:` script: secrets reach steps only through `env:`.

**The logic is a script.** `scripts/release-preflight.sh check <out>` checks that the tag `vX.Y.Z` equals the
version in `src-tauri/tauri.conf.json` and in `src-tauri/Cargo.toml` (otherwise it fails naming the three values),
then decides from the **presence** of the secrets (booleans `HAS_<NAME>` from `${{ secrets.NAME != '' }}`; the values
never reach it) and writes `decision.json`, the `tauri build --config` overlay and the release notes.
`release-preflight.sh latest` writes `latest.json` for a build that gets one, and refuses any other. The updater
endpoint and the download URLs in `latest.json` both come from one input, `REPOSITORY` (`${{ github.repository }}`,
review fix N8): a fork or a rename moves them together.

**What the repository owner sets** (names only; GitHub › Settings › Secrets and variables › Actions):

| Name | Kind | Enables |
|---|---|---|
| `APPLE_CERTIFICATE` | secret | Developer ID signing: the `.p12` certificate, base64 |
| `APPLE_CERTIFICATE_PASSWORD` | secret | its password |
| `APPLE_SIGNING_IDENTITY` | secret | e.g. `Developer ID Application: Name (TEAMID)` |
| `APPLE_API_ISSUER` | secret | notarization (App Store Connect API key issuer ID), only together with signing |
| `APPLE_API_KEY` | secret | the API key ID |
| `APPLE_API_KEY_P8` | secret | the `.p8` file's content (written to `$RUNNER_TEMP`, removed at the end) |
| `TAURI_SIGNING_PRIVATE_KEY` | secret | updater signing (`npx tauri signer generate`), `createUpdaterArtifacts` |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | secret | optional, the key's password |
| `TAURI_UPDATER_PUBKEY` | **variable** | the matching public key (the `.pub` file's content), put in the overlay with the endpoint |
| `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_SUBSCRIPTION_ID` | secret | T30: Windows Authenticode through Azure Trusted Signing (OIDC; no client secret) |
| `TRUSTED_SIGNING_ENDPOINT`, `TRUSTED_SIGNING_ACCOUNT`, `TRUSTED_SIGNING_PROFILE` | **variable** | T30: the Trusted Signing account's endpoint, name and certificate profile |
| `WINDOWS_PFX`, `WINDOWS_PFX_PASSWORD` | secret | T30: the alternative, a `.pfx` (base64) and its password; never together with Trusted Signing |
| `RELEASE_WINDOWS` | **variable** | T30: `false` skips every Windows job (the macOS release exactly as T25b); T34: unset builds Windows only with Authenticode, `true` builds it unsigned too |
| `RELEASE_UNSIGNED_MAC_UPDATES` | **variable** | T35: `true` gives the ad-hoc (not Apple-signed) macOS build the updater; see below |
| `RELEASE_OPT_IN_PRERELEASE` | **variable** | T35c: `true` lets the opt-in run with an unsigned Windows installer (the draft is then a prerelease, which installed apps never see); otherwise that combination fails |

**Decisions.**
- **Three jobs, so no build code meets a secret** (round 2, H1). The steps of one job share a runner (its disk,
  `$GITHUB_ENV`, `$GITHUB_PATH`), so the split is by job. `build` runs `npm ci`, the tests and `tauri build` (npm
  scripts, vite plugins, every `build.rs` and proc-macro) with no key, no keychain and no `.p8`; the `.app` it
  makes is ad-hoc signed and uploaded as an artifact. `sign` downloads it and runs only Apple's tools, `tar` and the
  updater signer: no `npm ci` of the app, no `cargo`, no `vite`, no script of the repo (its only checkout is a
  sparse one of `tauri/package-lock.json`). It first checks that its own presence booleans give the same decision
  as the build's. `publish` writes `latest.json` and drafts the release, with no signing secret.
- **Signing** needs all three `APPLE_CERTIFICATE*` / `APPLE_SIGNING_IDENTITY`. In `sign` the certificate goes into a
  temporary keychain (unlocked for 1 h), which an `always()` step deletes; the `.p12` is written under `umask 077`
  and the key is usable by `/usr/bin/codesign` only (`security import -T`, not `-A`: review fix N6). `codesign
  --force --options runtime --timestamp` signs inside out (frameworks and dylibs, helper executables, the bundle),
  then `codesign --verify --strict --deep`.
- **Notarization + staple** needs the three `APPLE_API_*` **and** signing: in `sign`, `xcrun notarytool submit
  --wait` on a zip of the signed `.app`, then `xcrun stapler staple`.
- **Updater** needs `TAURI_SIGNING_PRIVATE_KEY`, the `TAURI_UPDATER_PUBKEY` variable **and a signed, notarized
  build** (review fix S3: an unsigned build gets no updater config, no key and no `.app.tar.gz`/`.sig`, so no
  installed Cortex can be offered it, whatever `latest.json` says). Its overlay adds `plugins.updater` (that public
  key, the endpoint `https://github.com/<repository>/releases/latest/download/latest.json`) and
  `bundle.createUpdaterArtifacts: false`.
- **The updater key reaches one step only** (review fix S4), in `sign`, and the build restores no `target/` from
  the cache. The signer is the lockfile's `@tauri-apps/cli` alone, installed in `sign` with `npm ci
  --ignore-scripts` from a lockfile cut down to it (npm checks its integrity). The step «Updater artifact» tars the
  stapled `.app` (`COPYFILE_DISABLE=1 tar -czf`) and signs it with `tauri signer sign --app-version X.Y.Z` (the form
  smoke-t25a proves writes `version:` into the trusted comment, which the app's `requireSignedVersion` needs); it
  fails when `version:X.Y.Z` is not in the decoded `.sig`, and «Draft the GitHub Release» checks it again right
  before `gh release create`.
- **Not wired, the owner's settings** (round 2, M3): a GitHub Environment `release` (required reviewer, «tags
  `v*`» rule) holding the secrets, referenced by `sign` only, and a ruleset on who may create `v*` tags. The
  preflight's presence booleans are read in `build`: when the secrets move into the Environment, give `build` the
  same presence (or move the preflight next to `sign`), otherwise `sign`'s check stops the run.
- **Tests first** (review fix N7): the release job runs `tsc --noEmit`, `npm test` and `cargo test --locked` before
  anything is built or signed.
- **`latest.json`** is produced only when the build is signed, notarized **and** updater-signed. Without it there is
  no `plugins.updater` either, and the build stays inert.
- **What gets attached.**
  - Signed and notarized: `Cortex-X.Y.Z-universal.zip`, plus `Cortex-X.Y.Z-universal.app.tar.gz`, its `.sig` and
    `latest.json` when the updater is on.
  - Anything less: `Cortex-X.Y.Z-universal-UNSIGNED.zip`, the draft is a **prerelease**, and its notes start with
    «Unsigned build: not for distribution».
- **Releases are always drafts** (`gh release create --draft`). Publishing one is a manual step on GitHub, and the
  updater endpoint (`releases/latest`) only sees published releases.

**Still with the owner (I27 blockers).**
- The Apple Developer Program membership, the Developer ID certificate and the App Store Connect API key.
- The updater key pair. Keep the private key safe: losing it means no more updates for installed apps.
- Setting the secrets and the variable above.
- Pushing a `v*` tag, then publishing the draft.
- The repository's visibility. The endpoint must be reachable without a token.

**T35: the version comes from the tag** (`docs/impl/T35-updates-in-about.md`). `vMAJOR.MINOR.PATCH` only (no
leading zeros, no suffix), or the preflight fails; nothing needs bumping before tagging. The build gets
`overlay-version.json`, the Windows overlay the same `version`, and `scripts/stamp-version.py` writes it into
`Cargo.toml`, `Cargo.lock`, `package.json` and `package-lock.json` of the CI checkout before the tests.
`npm run tauri` goes through `scripts/tauri.mjs`, which sets CFBundleVersion to the short commit hash for every
`build` and `bundle` (local ones too); `build.rs` embeds the same hash and the build date for About.

**T35: updates for an ad-hoc macOS build (opt-in).** With the variable `RELEASE_UNSIGNED_MAC_UPDATES=true`, the
updater key and `TAURI_UPDATER_PUBKEY`, and **no** Developer ID secrets, the macOS build gets the updater (S3
amended for macOS only): `sign` runs with no Apple step at all, tars the ad-hoc `.app` and signs it with the
updater key; `latest.json` gets the macOS keys; the draft is **not** a prerelease (so `releases/latest` finds it
once published) and its notes start with «Not Apple-signed (ad-hoc build), not for distribution». The asset keeps
its `-UNSIGNED` name. The minisign signature is the only protection of the update; the first install needs «Open
Anyway» (System Settings › Privacy & Security), and Cortex must be moved to Applications before it is first
opened (a translocated app cannot be replaced). Windows is unchanged: no updater without Authenticode. An unsigned
Windows installer in the same run (`RELEASE_WINDOWS=true`, no Authenticode) would make the draft a prerelease
again, which `releases/latest` ignores: the preflight **fails** on that combination (T35c, review L3) unless the
variable `RELEASE_OPT_IN_PRERELEASE` is exactly `true` (then it only warns).

**Each ad-hoc update changes the code identity (T35c, review M3).** An ad-hoc signature's designated requirement is
its cdhash, which changes with every build. The Keychain items Cortex created (the MCP secrets) trust the old
identity, so after an in-app update macOS may ask «Cortex Tauri wants to use your confidential information…»
again, and the privacy grants (Files & Folders, Automation, …) may be asked again too. Choose **Always Allow**. If
access is refused (`errSecAuthFailed`, `errSecInteractionNotAllowed`) in a build an in-app update installed, the MCP
registry says «Keychain access was reset by the update: allow it again.» (`installed.json` in the stage folder
names the version the update installed). The real fix is Developer ID signing, deferred. The release notes line of
an opt-in draft says the same.

**Proven here, without GitHub.** `scripts/smoke-t25b.sh` (in `/tmp`, no network):
- tag/version mismatches;
- eight secret combinations, each giving its decision, overlay, labels and step outputs;
- `latest.json` written only for the full build;
- fake secret values (`SENTINEL-…`) present in the environment of every run, and absent from all output and written
  files;
- both workflows parsed with python3 + PyYAML and checked for structure (triggers, permissions, SHA pins, gates,
  cleanup in `always()`);
- `actionlint` run only if it is installed;
- the committed `tauri.conf.json` still inert.

What only a real tag run can prove:
- the keychain import;
- that `tauri build` uses `APPLE_SIGNING_IDENTITY` over the config's ad-hoc `-`;
- notarization and stapling;
- the updater artifact names;
- that a `.app` tarred by `tar -czf` (not the bundler) installs through the updater on a real Mac (see «First real
  update, by hand» below);
- `gh release create`.

### First real update, by hand (review fix S7: do this once, before the first real tag)

The release-only path (`Update::install` at quit or launch, `request_restart`) has no test and no smoke: debug
builds record instead of installing, and no Release bundle is built locally. Run it once by hand on a **throwaway
repository** (a private fork, e.g. `<you>/cortex-update-test`), never on `fmondora/cortex`:

1. In the fork, set the same secrets and the `TAURI_UPDATER_PUBKEY` variable as the real repository, but with a
   **throwaway updater key pair** (`npx tauri signer generate -w /tmp/cortex-update-test/key`; delete it at the end).
   Apple secrets: the real ones (a signed, notarized build is the only one that gets the updater).
2. Tag `v0.1.0`, push the tag to the fork, publish the draft. Download
   `Cortex-0.1.0-universal.zip` and install it into `/tmp/Applications` (not `/Applications`), with a throwaway data
   folder: `CORTEX_DATA_DIR=/tmp/cortex-update-test/data open -n /tmp/Applications/Cortex\ Tauri.app`.
3. Tag `v0.1.1` (the version comes from the tag), push, publish. In the running 0.1.0: About › «Check for updates»
   shows «Update available · 0.1.1»; **Download**, then **Restart now**: the app relaunches as 0.1.1 (About shows
   the version), the data folder is untouched, the app still opens with no Gatekeeper prompt.
4. Tamper: tag `v0.1.2`, let the workflow draft it, then before publishing replace the release's
   `Cortex-0.1.2-universal.app.tar.gz.sig` (and the `signature` in `latest.json`) with the `.sig` of 0.1.1 (signed
   for another version and other bytes). Publish. In 0.1.1: Download says «The update was refused: its signature does
   not verify.» and the app stays 0.1.1. Same with a `.sig` made by a second throwaway key.
5. Delete the fork's releases and tags, the throwaway keys and `/tmp/Applications/Cortex Tauri.app`.

Until this has passed, treat in-app updates as unproven on a real machine.

### First real update of an ad-hoc build, by hand (T35c, review M2: the opt-in path; do this before the first opt-in tag)

The configuration Francesco actually uses: no Apple secret at all, the opt-in on. Nothing in the automated tests
installs a release build, so this is the only proof. On a **throwaway fork** (never `fmondora/cortex`), on a real
Mac:

1. In the fork set **no** `APPLE_*` secret; `TAURI_SIGNING_PRIVATE_KEY` from a throwaway pair (`npx tauri signer
   generate -w /tmp/cortex-update-test/key`), `TAURI_UPDATER_PUBKEY` its `.pub`, `RELEASE_UNSIGNED_MAC_UPDATES=true`,
   `RELEASE_WINDOWS=false`.
2. Tag `v0.1.0`, push the tag to the fork. The draft must **not** be a prerelease, its notes start with «Not
   Apple-signed (ad-hoc build)», and its assets are `Cortex-0.1.0-universal-UNSIGNED.zip`, the `.app.tar.gz`, its
   `.sig` and `latest.json`. Publish it. Download the zip, unzip it into `/tmp/Applications` (moved there before the
   first open: a translocated app cannot update), open it once with «Open Anyway» (System Settings › Privacy &
   Security), with a throwaway data folder: `CORTEX_DATA_DIR=/tmp/cortex-update-test/data open /tmp/Applications/Cortex\ Tauri.app`
   (no `-n`: one instance). About says «Updates from GitHub (not Apple-signed)». Add an MCP server with a secret
   (a throwaway value) so a Keychain item exists.
3. Tag `v0.1.1`, push, publish. In 0.1.0: About › Check for updates → «Update available · 0.1.1»; **Download**, then
   **Restart now**. Expected: Cortex relaunches as 0.1.1 (About's build line), with **no** Gatekeeper prompt; `xattr
   -l "/tmp/Applications/Cortex Tauri.app"` shows no `com.apple.quarantine`. Note whether macOS asked anything
   (App Management, «Open Anyway» again). If the install failed, About shows «The last update could not be
   installed: …» after the relaunch.
4. Keychain: start the MCP server with the secret. Expected: macOS asks for Keychain access once (the identity
   changed): **Deny** → the registry says «Keychain access was reset by the update: allow it again.»; start it again
   and **Always Allow** → it starts, and does not ask again until the next update.
5. Later: tag `v0.1.2`, publish. Download, then **Later**; quit Cortex (⌘Q). Launch it again: it is 0.1.2. Repeat with
   **Later**, then kill it (`kill -9`) and launch: the kept update installs before the window and Cortex relaunches.
6. Tampered `.sig`: tag `v0.1.3`, and before publishing replace `Cortex-0.1.3-universal.app.tar.gz.sig` (and the
   `signature` in `latest.json`) with 0.1.2's. Publish. Download says «The update was refused: its signature does
   not verify.» and Cortex stays 0.1.2.
7. Two instances: with an update kept (Download → Later), start a second copy from another folder
   (`open -n /tmp/Other/Cortex\ Tauri.app`): it is read-only, offers no Download, and the first one's kept update
   is still there (it installs at the first one's quit).
8. Clean up: delete the fork's releases and tags, the throwaway keys, `/tmp/Applications/Cortex Tauri.app`, and the
   Keychain item (Keychain Access › `dev.mondora.cortex.mcp`, the throwaway account only).

## Area activity dot (T28a, I29)

Each area tile in bar 1 shows the bots' dot (`ui/ActivityDot.tsx`, shared with `StatusDot`): **red** when the
area waits for you (an unresolved Attention other than `info` and not quiet; a Session ready for review raises one),
**green, pulsing** when something runs there (any «Running» item with the area's id, or a Session whose agent
runs), **amber** when bot turns are queued for it (every area's queue read once at start). Red > green > amber. The state is one pure function
(`shell/areaActivity.ts`) over what the events already keep fresh (`running-changed`, `attentions-changed`,
`sessions-changed`, bot queues): no IPC, no timer. The dot is a button beside the tile: its tooltip lists what
runs, waits and is queued; a click opens «Running» with only that area («Show all» clears it). A missing folder
keeps its mark and gets no dot. The pulse is `motion-safe:` only (areas and bots). Checks a bot runs
(`cortex_run_check`) are now a «Running» kind, `check`, with the area's id, the folder, and Stop (the check's
process group; the bot is told it was stopped by the user, not that the code failed). Spec: `docs/improvements.md` I29; acceptance and the precedence decision:
`docs/impl/T28-area-activity-dot.md`. Hand check in a real window: dot within 1 s of a Session starting and
ending.

## Smoke

`scripts/smoke-t25b.sh` (T25b, no app, no network): see «Releases (T25b)». Fixtures and outputs in `/tmp/cortex-t25b`;
final line `{"smoke":"ok","versions":"ok","combinations":8,"latestJson":"signed+updater only","sentinelsLeaked":0,"workflows":"ok"}`.

`CORTEX_SMOKE=updates` (T25a, debug only; `scripts/smoke-t25a.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t25a`, fake
HOME. The Tauri CLI signer makes a throwaway key pair and signs a 200 kB random artifact (`--app-version 0.1.1`) in
`/tmp/cortex-t25a`; a python3 server on `127.0.0.1` serves `latest.json` and the artifact, the **first** artifact
request getting a copy with one byte flipped. The app runs with `CORTEX_UPDATER_CONFIG`; the WebView
(`src/shell/smokeUpdates.ts`) lets the first check run by itself, waits 3 s with no click (no download, no record),
then clicks Install twice as the button does: the tampered artifact is refused, the intact one verifies and reaches
the recorder (SHA-256 equal to the script's). Rust waits for the app's own start-up writes to settle before the
first check, then compares the data folder's file hashes at the end and prints
`{"smoke":"ok","found":"0.1.1","installedWithoutClick":false,"tamperedRefused":true,"validVerified":true,"dataChanged":false}`;
the script also requires `latest.json` requested at least once and the artifact exactly twice. Review fix (N1): two
more runs (`CORTEX_SMOKE_UPDATE_VARIANT`) serve the intact artifact with a signature that must still be refused, one
made by a second throwaway key (`wrong-key`) and one made for 0.1.0 while 0.1.1 is announced (`version-mismatch`,
the replay/downgrade case `requireSignedVersion` exists for); both clicks are refused and nothing is recorded:
`{"smoke":"ok","variant":"…","found":"0.1.1","refusedTwice":true,"recorded":0,"dataChanged":false}`.
**T35** (About flow): the clicks are now About's **Download**; the tamper run ends with the verified update kept
in `CORTEX_UPDATE_DIR` (outside the data folder) and **Later**:
`{"smoke":"ok","found":"0.1.1","downloadedWithoutClick":false,"tamperedRefused":true,"keptOutsideData":true,"state":"later","dataChanged":false}`.
`cancel` serves a 2 MB artifact slowly and clicks **Cancel** mid-download (back to «available», nothing kept), then
downloads again and clicks **Restart now** (debug: recorded, kept copy deleted). Three launch runs need no server:
`launch` starts with the tamper run's kept copy and records it before the window; `launch-tampered` (one byte
flipped, SHA-256 updated) and `launch-old` (manifest says 0.1.0) record nothing and delete it. T35c: `launch-older`
(0.0.9, strictly older) is deleted too; `launch-other-bundle` (update.json names another copy's bundle) is left
alone, neither recorded nor deleted. The script also checks that no update file ever lands in the data folder.

`CORTEX_SMOKE=chat-paste-files` (T32a, debug only; `scripts/smoke-t32a.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t32a`,
fake HOME and Trash, the fake Claude's `attachments` scenario, a png and a PDF made in `/tmp` (a space and
parentheses in their names), and `CORTEX_PASTEBOARD_NAME=cortex-smoke-t32a`. Rust puts the two files on
that private pasteboard as file URLs; the WebView (`src/chat/smokePaste.ts`) fires a paste event shaped like a
Finder copy (`Files`, the icon image, the names as text) on the composer of a new area chat and then of a new
Claude Code bot's chat: two chips each (no icon chip, no text), Send, «Read 2 of 2 attached files.». Rust checks the
fake's log against the sources and the copies and the general pasteboard's change count, releases the private
pasteboard and prints `{"smoke":"ok","pasted":4,"identical":4,"generalPasteboardTouched":false}`; the script also
compares the general change count before and after (count only), the four copies, the area turn's `--add-dir`, the
T22f prompt block, the sources' bytes and times, the Trash and leftover processes.
`CORTEX_SMOKE=pasteboard-dump` (T32a, debug only): see «Paste of files (T32a)»; for Francesco, not run by the rounds.

`CORTEX_SMOKE=terminal-mode` (T24a, debug only; `scripts/smoke-t24a.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t24a`,
fake HOME, shell `/bin/sh`, the fake Claude (`CORTEX_CLAUDE_BIN`, `FAKE_CLAUDE_LOG`), no `chat` key in `agents.json`.
The WebView (`src/terminal/smokeMode.ts`) opens a Claude Code terminal with no chat, sends one line (the linked chat
is born), switches the terminal to Plan (`set_terminal_mode`, timed) and opens a Shell; `smoke_terminal_mode_report`
rereads the fake's log (two interactive launches, exactly one `--permission-mode` each: `default` with
`--session-id`, then `plan` with `--resume <id>`), the chat from disk (Plan, bound to the terminal) and the Shell's
real argv through `ps` (`/bin/sh -l`), closes the terminals and prints
`{"smoke":"ok","noChatMode":"default","linkedChatMode":"readOnly","restartMode":"plan","restartMs":N}`; the script
requires N ≤ 1000, no `auto`/`bypassPermissions` in the log, no fake process left and no `$HOME/.claude`.

`CORTEX_SMOKE=terminal-resume-latest` (T29a, debug only; `scripts/smoke-t29a.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t29a`,
fake HOME, shell `/bin/sh`, the fake Claude with `FAKE_CLAUDE_SESSION_START=1`, `agentIdleMinutes: 5` in the
fixture settings (a «minute» lasts 400 ms in this mode only). Rust drives it (`src-tauri/src/resume_smoke.rs`, no
frontend): a Claude terminal, a line, `/clear` (the fake fires `SessionStart` `clear` with a new id), a line, the
idle pause, Reopen; then a chat turn, Continue in terminal, a line, `/clear`, a line, Back to chat, a chat turn.
It prints `{"smoke":"ok","terminalResume":"new","chatResume":"new","fallbackToContinue":0}`; the script also
requires five launches (three `--resume`, no `--continue`), `SessionStart` in the `--settings` file,
`claudeSessionHistory` in the terminals file, no hook files and no fake process left, and no `$HOME/.claude`.

`CORTEX_SMOKE=resume-all` (T22d, debug only; `scripts/smoke-t22d.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t22d`,
fake HOME, the memory secret backend, `CORTEX_CLAUDE_BIN` = a fake in `/tmp` that only logs that it started, shell
`/bin/sh`; fixtures generated with python3: three areas in `/tmp` (`alfa`: 80 notes, a few files and a `.mcp.json`
whose fake server only leaves a mark if started; `beta`: the Fonderia pipeline and one finished run on disk;
`gamma`: a Session waiting for review in `sessions.json`) and the bot «Reviewer» with two chats (an older one of 60
messages, a newer one). Four launches; `CORTEX_SMOKE_PHASE` (read through `smoke_resume_phase`) says which. The
WebView (`src/shell/smokeResumeAll.ts`): launch 1 sets the rich state (alfa: split Knowledge, the right pane focused
with an Ask, an MCP and a note tab, two groups folded, three folders open, five recents, a live shell selected; beta
on the pipeline's run and node; gamma on its Session; the bot on its older chat at the bottom; Settings open on
Terminal; sidebar 2 at 360 px; the bot as last place) and sends its UI snapshot (every store value that makes each
place, plus what is on screen: the note in view, the chat at the bottom, the Settings tab, the sidebar width);
`smoke_resume_report` writes the state and quits. Launch 2 opens every place again and sends the same snapshot;
Rust adds `processesStarted` (its live PTYs plus its child processes, after a quiet moment). The script compares
the **whole** `tauri-state.json` of launch 1 with launch 2's, the two UI snapshots and the `sidebar2Width` setting,
key by key (~190 keys), checks that the rich state really was set, that the shell is «Paused · restart», that the
fake Claude never started and the MCP server never started. Launch 3 picks `alfa`; when `tauri-state.json` says so,
the script waits 0.7 s and kills **its own** instance (`$!`, checked to be a `cortex-tauri` child of the script) with
SIGKILL. Launch 4 must say `{"location":{"id":"<alfa>","kind":"project"},…,"processesStarted":0}`. Final line:
`{"smoke":"ok","mismatches":0,"processesStarted":0}`, ~5 s in all.

`CORTEX_SMOKE=area-icons` (T22c, debug only; `scripts/smoke-t22c.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t22c`,
fake HOME, the memory secret backend, three areas in `/tmp` (`water`, `rocket`, `photo`), one open
`sessionFailed` Attention per area in `attentions.json`, a 300×200 png and an svg saved as `logo.png` generated
with python3, `CORTEX_CLAUDE_BIN` = a fake in `/tmp` that only sleeps; two launches. The WebView
(`src/shell/smokeAreaIcons.ts`): phase 1 sets `water`'s emoji from sidebar 1's menu and `rocket`'s lucide icon
from sidebar 2's Icon row (Icons tab, search «rocket»), then the image for `photo` through the store (the system
dialog cannot be driven; the paths come from `smoke_icons_image`, only in this mode and only under `/tmp`), after
the svg is refused; `smoke_icons_report` reads `tauri-areas.json` and the stored png from disk:
`{"smoke":"ok","phase":1,"setThroughUi":2,"refused":true,"onDisk":["emoji","image","lucide"],"imagePx":128}`.
Phase 2 opens a «claude» terminal (the fake) in each area so «Running» lists them, then checks each area's mark
in the five places (15 marks, never the initials), then removes `water`'s icon from the menu:
`{"smoke":"ok","phase":2,"places":5,"marks":15,"initialsWithIcon":0,"removed":true,"onDisk":["image","lucide"],"imagePx":128}`.
The script checks the icons on disk after each launch, one file in `area-icons/`, `projects.json` byte-identical,
no process left (the app or a fake `claude`).

`CORTEX_SMOKE=talk-to-cortex` (T23b, debug only; `scripts/smoke-t23b.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t23b`,
fake HOME and Trash, the memory secret backend, the fake Claude with the `cortex` scenario, an area in `/tmp`
with `kpi-acqua.md`, `a/budget.md`, `b/budget.md` (python3). The WebView (`src/chat/smokeCortex.ts`) opens
Knowledge, creates an area chat and sends «@cortex pinna kpi-acqua» through the chat store; the fake checks the
system prompt's language rule and calls `cortex_pin_note { note }` through the relay. `pinnedMs` = from the
action's time in the log (the tool result) to the row in the Pinned group, ≤ 500; then the toast's Undo and
the row goes; «@cortex pinna budget» answers `ambiguous` and acts on nothing. `smoke_cortex_report` checks the
action log and `tauri-areas.json` itself and prints `{"smoke":"ok","pinnedMs":N,"undone":true,"ambiguousActed":0}`.
The script checks the Cortex turns' argv (`--tools ""`, only `mcp__cortex`, `--strict-mcp-config`, cwd
`<data>/cortex` with `0700`), the tools listed through the relay, `actions.jsonl`, the notes' bytes and
`projects.json` unchanged, no process left.

`CORTEX_SMOKE=pinned-notes` (T23a, debug only; `scripts/smoke-t23a.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t23a`,
fake HOME, no agent, the memory secret backend, an area in `/tmp` with three notes (python3), two launches.
The WebView (`src/files/smokePins.ts`): phase 1 pins `kpi-acqua.md` from its Knowledge row's context menu,
`report.md` from the editor header menu and `c.md` from its tab menu, moves `report.md` up with ⌥↑ (Rust
agrees), then asks Rust to rename `kpi-acqua.md` (never opened) and delete `report.md` on disk with plain
`fs` calls (`smoke_pins_disk`, only in this mode and only under `/tmp`): the group follows the rename
(`followMs`) and drops the deleted note with its line. Between the launches the script deletes `c.md`;
phase 2 finds the group with `kpi-water.md` and the startup line for `c`. `smoke_pins_report` reads
`tauri-areas.json` from disk each time. The script checks the notes' bytes (pins never touch a note),
`projects.json` byte-identical, no new file in the area, no process left.

`CORTEX_SMOKE=mcp-ask-usability` (T21d, debug only; `scripts/smoke-t21d.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t21d`,
fake HOME, the fake Claude (scenario `ask`, picked by the question), the file secret backend in `/tmp`, an
area generated with python3 (a note with frontmatter, `**`, a fence, links and a wikilink; a note to read)
and a second area whose folder does not exist, a fake stdio MCP server in `/tmp` that records the length of
`API_KEY`. The WebView (`src/mcp/smokeUsability.ts`): the empty MCP group's words; with `notes/reading.md`
open, Add MCP (the missing area disabled with «Folder not found»), a secret, «Test connection» (connected,
the secret nowhere in the DOM outside its field), Save (the note still a tab, the entry active in a new
one, «Added in Cortex.»); a search for «quasar» through the panel (title «Roadmap», path in muted text, a
plain snippet with the match marked and whole words at the cuts); Ask (placeholder, a question, the title
in the header, «Earlier questions» and the history). `smoke_usability_report` rechecks the registry (no
missing area, no test recorded) and looks for the secret in every file of the data folder and in the
report (`secretLeaks`). The script checks the secret file, stderr, the output, the fake home, the Ask tools'
answers (plain snippets with a `path`), the server's environment, the area untouched.

`CORTEX_SMOKE=shell-usability` (T21c, debug only; `scripts/smoke-t21c.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t21c`,
fake HOME, the fake Claude (it must never start), `CORTEX_SECRET_BACKEND=memory`, one area generated with
python3 in `/tmp` (a long area name, notes with long titles in deep folders) and one bot enabled on it. The
WebView (`src/shell/smokeShell.ts`, 1280 × 820 hidden window): clicks the pane's tabs (Knowledge, Chat,
Terminal, Agents, Knowledge) and checks one Chat/…/Knowledge tablist, sidebar 2's section following, no tab
in sidebar 2, at most one tree; puts sidebar 2 at 240 px and, on every pane, counts the elements whose
text is cut (overflow hidden, `scrollWidth` over `clientWidth`) with and without a tooltip; drags the edge
to 360 px (saved) and double-clicks it (reset); opens two notes side by side with the left pane at 360 px
and checks the header controls' bounding boxes pairwise (no intersection, none past the edge), the file
name whole in both panes, the mode menu in the narrow one; presses ⌘, twice from the focused search field.
`smoke_shell_report` also checks that `tauri-settings.json` has no `sidebar2Width` after the reset.
Expected line (about 6 s): `{"smoke":"ok","switchers":1,"trees":1,…,"clippedWithoutTooltip":0,…,"headerOverlaps":0,"namesWhole":2,"settingsDialogs":1}`.

`CORTEX_SMOKE=knowledge-writes` (T21b, debug only; `scripts/smoke-t21b.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t21b`,
fake HOME, the fake Claude (it must never start), `CORTEX_SECRET_BACKEND=memory`, two areas generated by
the script with python3 in `/tmp`: vault5k (4,850 notes in 12 × 9 × 5 folders with frontmatter and
wikilinks, 1,500 attachments, an empty `inbox/`) and repo20k (the same notes plus 15,500 code files:
20,350 entries, so the 20,000 cap bites). One launch; the search index starts at launch. Per area, open on
Knowledge: Rust's writer (`writes_smoke.rs`) puts 150 notes into `inbox/`, one every 100 ms (one of them
tagged `#triage`); the WebView (`src/files/smokeKnowledgeWrites.ts`) records when each appears in the
notes list and the longest task (heartbeat); then it types into an open note (autosave) and checks the Rust
counters; then searches the burst's word. `smoke_writes_report` checks in Rust (`writes_failures`): all
150 seen, the longest latency < 500 ms, the longest UI task < 100 ms, at most 1 walk and < 200 KB of
`scan_files` answers during the burst; for the autosave 0 `scan_files`, 0 walks, 0 triage passes, 0 tree
loads, exactly one entry changed; 150 search hits; all 5,000 notes listed; the snapshot's notes equal a
fresh walk's; the `#triage` note recorded once. Outside: two items in `triage-state.json`, 150 notes in each
inbox, the fake Claude never ran, nothing left running. In smoke runs only, the app asks macOS not to put
the hidden window's process to sleep (App Nap stretched the watcher's timers; see the deviations).
About 70 s (the burst itself is 15 s per area).

`CORTEX_SMOKE=knowledge-perf` (T21a, debug only; `scripts/smoke-t21a.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t21a`,
fake HOME, the fake Claude (it must never start), `CORTEX_SECRET_BACKEND=memory`, two areas generated by the
script with python3 in `/tmp` (notes2k: 2,006 notes in 14 × 7 × 4 folders with frontmatter and wikilinks,
six of 100–500 KB; notes2k-clutter: the same plus `.git`, two `node_modules`, attachments, images,
`vendor/`, `dist/`, 6,746 listed entries). Two launches (`smoke_perf_report` checks every threshold in
Rust, `perf_failures` and `launch_failures`, and prints the measures):
1. no `scan-cache.json`: per area, open on Knowledge (`openMs`, cold), the notes list swept from top to
   bottom (`listReachable` = 2,006), its last row shown and focused by End; Folders, expand «Notes»
   (`expandMaxTaskMs` < 100, `expandNoteRows` < 150, `expandDomNodes` < 6,000), the tree swept
   (`reachable` = 2,006), End focuses its last row; a filter matching 2,000 notes (`filterMaxTaskMs` < 100,
   `filterNoteRows` < 150); at most one tree; `scanCalls` = `scanWalks` = 1 and `coldScanMs`;
2. with the cache: each area open to its first list, `openMs` < 300, one scan, `fromDiskCache` > 0.
Both: the launch stamps (`windowMs`, `firstScreenMs`, `indexStartMs` ≥ both + 2 s, `indexFirstPassMs`,
`triageStartMs` after the first pass, by 8 s). Outside: no file of the areas changed, `scan-cache.json`
written, nothing left running. About 6 s + 3 s.

`CORTEX_SMOKE=bot-schedule` (T20c, debug only; `scripts/smoke-bot-schedule.sh`):
`CORTEX_DATA_DIR=/tmp/cortex-tauri-bot-schedule`, fake HOME and Trash in `/tmp`, one area in `/tmp`, `TZ=UTC`,
`CORTEX_FAKE_NOW=2026-12-07T08:58:00Z`, `CORTEX_FAKE_STEP=10`, the fake Claude. Rust creates «Hourly» and
«Quiet», then starts the timer (see «Scheduler, reply language and Running summary (T20c)»). Prints
`{"smoke":"ok","scheduledRuns":1,"secondTickRuns":0,"catchUpRuns":1,"silentInDisturb":true}`; the script then
checks from outside three turns in all (two «Hourly», one «Quiet»), the line `Reply in Italian.` only in
«Hourly»'s system prompt and no Italian in it, the proposal answered by the relay, the schedule state at the
fake 14:xx, an empty `.run/` and the Trash. Exit 0, about 3 s.

`CORTEX_SMOKE=checks-triage` (T20b, debug only; `scripts/smoke-t20b.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t20b`,
fake HOME, a git repo in `/tmp` declaring `test` (a fake test command printing a cargo and a vitest summary)
and `slow` (spawns a grandchild, writes its pid, sleeps; timeout 2 s) and a note tagged `#triage`, the fake
Claude for everything. Rust creates bots «Triager A» (opted in) and «Triager B» in «Accept edits» and a
Session, then «Run now» on A: the fake Claude (scenario `bot_mcp`) calls `cortex_run_check` through the real
relay four times (in the worktree: ok with counts; undeclared: refused; with a `command`: refused; slow:
timeout). Then two triage refreshes: one task for A, none for B; A's turn ends, the item is handled. Prints
`{"smoke":"ok","check":"ok","refused":true,"timeout":true,"triageTasks":{"A":1,"B":0},"noteUntouched":true}`;
the script then checks from outside the counts (53 passed, 1 failed), that the check ran in the worktree, the
refusal texts, the grandchild dead, the note's hash and mtime, `triage-state.json`, an empty `.run/` and the
Trash. Exit 0, about 4–5 s.

`scripts/smoke-t20a.sh` (T20a, no smoke mode: the seed is a CLI): `/tmp/cortex-tauri-t20a` with a fake HOME
`/tmp/cortex-tauri-t20a-home`. Seeds one area and one bot (exit 0, the app started with `CORTEX_SMOKE=1` lists
the area in bar 1, `--verifica-dati` decodes every file and counts 1 area and 1 bot), seeds again (all
`exists`, nothing inside the folder changed), a conflicting manifest (exit 2, `conflicts: ["mode"]`, the bots
folder byte-identical), a `--dry-run` with a new area and bot (`created` ×2, the folder identical,
itself included), then two refusals with nothing written: the fake HOME's real folder without write access,
and the folder held by an app instance (`CORTEX_SMOKE=idle`, stopped by the script). Last line
`{"smoke":"ok","created":2,"secondRun":"exists","conflict":true,"dryRunWrites":0}`, exit 0, about 1–2 s.

`CORTEX_SMOKE=editor` (T19b, debug only; `scripts/smoke-t19b.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t19b`,
fake HOME, an area in `/tmp` with the fixture set (CRLF, no trailing newline, BOM, tabs, trailing spaces,
unicode, front-matter, table, code fence, mixed endings, Windows-1252, tasks), the file secret backend, no
agent. Every fixture is opened in Live and saved without edits through the real save path (Rust answers
«unchanged», the hash stays), one line of `crlf.md` is edited and saved, the first task of `tasks.md` is
toggled with a click on its checkbox, the editor font becomes Menlo 17 px and must show at once in the open
editor, monospaced (narrow and wide letters measured). Prints
`{"smoke":"ok","roundTrip":12,"changedBytesOnlyEdited":true,"taskToggled":true,"fontApplied":true}`, under
60 s (about 2 s). The script checks the bytes itself: ten fixtures identical with the same mtime, `crlf.md`
different only in its edited line (CRLF kept), `tasks.md` in one byte, no new file, the font in
`tauri-settings.json`, no process left.

`CORTEX_SMOKE=split` (T19a, debug only; `scripts/smoke-t19a.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t19a`,
fake HOME, an area in `/tmp` with `a.md` and `b.md`, a fake stdio MCP server in `/tmp` (it counts its
starts), the file secret backend, no agent. First start: `a.md`, ⌘\, `b.md` in the new pane, the divider
at 40 %, the MCP server tested into a snapshot tab beside `b.md` (read-only, time and source shown), `a.md`
edited in the left pane, notes and state flushed; Rust checks the layout and the snapshot file and prints
`{"smoke":"ok","phase":1,"panes":2,"tabs":3,"mcpTab":true}`. Second start: the restore brings back the
panes, the tabs, the active pane, the divider and the edit:
`{"smoke":"ok","phase":2,"layoutRestored":true,"panes":2,"tabs":3}`. Each under 60 s; the script also
checks the on-disk layout and `tabs`, one snapshot file, the edit in `a.md` only, that the MCP server
started once (the restore does not run it) and that no process is left.

`CORTEX_SMOKE=knowledge-ask` (T18d, debug only; `scripts/smoke-t18d.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t18d`,
fake HOME, two areas in `/tmp` («ask» and «other») with the same word in their notes, a bot enabled on
«ask» only. Through the UI: Knowledge › Ask, a question; the fake Claude (scenario `ask`) calls
`cortex_search` then `cortex_read` twice through the app's relay and answers with two citations; a click on
the first opens the item at the cited lines in a new tab. Then «Run now» on the bot (scenario `bot_mcp`)
calls `cortex_search` on «ask» and on «other». Rust rechecks from the call log:
`{"smoke":"ok","citations":2,"opened":true,"botScoped":true,"refused":1}`, exit 0 under 60 s. The script
then checks the two turns' arguments (Ask: `--tools ""`, only the two tools allowed, the file tools denied,
`--strict-mcp-config`, no `--add-dir`; bot: `Read Glob Grep mcp__cortex`), the bot's `tools/list`, that
the search on «other» was refused and no text of «other» reached an agent, that no fixture file changed,
and that no process is left.

`CORTEX_SMOKE=knowledge-search` (T18c, debug only; `scripts/smoke-t18c.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t18c`,
fake HOME, two areas in `/tmp` («search» and «other») with the same word in a note, a file (search only),
a bot memory, a chat and (search only) a Session. Through the UI: the area's Knowledge pane, ⇧⌘F, the word
typed, the results grouped by source with every kind present and none from the other area (which has hits
of its own), Return opens the first result with the word selected; then the index file is deleted under the
running app and the same search finds everything again. Rust rechecks the hits, the scope and the rebuilt
file in the `/tmp` data folder:
`{"smoke":"ok","indexed":11,"hits":{"notes":2,"memories":1,"chats":1,"sessions":1},"otherAreaHits":0,"rebuild":true}`,
exit 0 under 60 s. The script then checks that the index file is in the data folder only (not in the
fake HOME nor the areas), that no fixture file changed and nothing new appeared in the areas, and that no
process is left.

`CORTEX_SMOKE=mcp-registry` (T18b, debug only; `scripts/smoke-t18b.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t18b`,
fake HOME, an area in `/tmp`, two bots («Alpha», «Beta») enabled on it as written before T18b, a fake MCP
server script in `/tmp`, `CORTEX_SECRET_BACKEND=file:/tmp/cortex-tauri-t18b-secrets.json`, the fake Claude
in `mcp_ext`. The app adds an MCP server with a secret, checks Knowledge lists it and shows the secret
masked, tests it, grants it to Alpha only and runs both bots; Rust checks the rest from disk:
`{"smoke":"ok","added":true,"tested":true,"tools":2,"grantedA":true,"grantedB":false,"secretLeaks":0,"logged":1}`,
exit 0 under 60 s. The script then checks outside the app that the secret is only in the secret file (not
in the data folder, the argv log, the config copies, stderr or the output), that the MCP server got it in
its environment, that only Alpha's turn had the server and the placeholder value, that the registry
recorded both bots without widening them, that the call log has no arguments or results, and that no
process is left.

`CORTEX_SMOKE=knowledge-sources` (T18a, debug only; `scripts/smoke-t18a.sh`): `CORTEX_DATA_DIR=/tmp/cortex-tauri-t18a`,
fake HOME, an area `/tmp/cortex-tauri-t18a-project` with three notes, a file and a `.mcp.json` pointing at
a fake MCP server script in `/tmp`, a bot enabled on it (SOUL, MEMORY, one instruction file), a chat and a
merged Session written on disk as Swift writes them. The Knowledge pane counts the four groups and opens a
memory, the chat and the Session in tabs, each read-only:
`{"smoke":"ok","groups":4,"notes":4,"mcp":1,"memories":3,"history":2,"readOnlyTabs":true}`, exit 0 under
60 s. The script then checks that no fixture file changed (shasum), nothing new appeared in the area
folder, and the fake MCP server was never started.

`CORTEX_SMOKE=areas` (T17, debug only; `scripts/smoke-t17.sh`): the T13a walk (18 screens, two areas
in `/tmp/cortex-tauri-t17-*`, one with a missing folder, fake HOME, the fake Claude never started)
looking for «project» in every visible string and labelling attribute (`src/ui/areaWords.ts`), plus
the error Rust returns for an unknown area: `{"smoke":"ok","projectStrings":0,"screens":18}`. The data
dir is written as before T17 (a bot with `enabledProjects`, `project-settings.json`, a
`tauri-state.json` on a project): after the run `bot.json` and `project-settings.json` are byte for
byte the same and `tauri-state.json` keeps its `projects` and its `project` location. Then
`CORTEX_SMOKE=areas-plant` plants one «Project bar» in the page, so every screen's check sees it, and must fail
(`{"smoke":"error","projectStrings":17,…}`, exit 1). Each run under 60 s.

`CORTEX_SMOKE=tabs` (T16a, debug only; `scripts/smoke-t16a.sh`): two starts with
`CORTEX_DATA_DIR=/tmp/cortex-tauri-t16a`, fake HOME, a project folder `/tmp/cortex-tauri-t16a-project`
with `one.md`, `two.md` and a 2 MB `big.md`. Phase 1 opens the three notes in three tabs, pins `two.md`,
drags `big.md` before `one.md`, types in `one.md`, switches to `big.md` (timed: `switch2mMs`, the first
frame of a 2 MB note coming back to its tab; the phase fails at 100 ms or more) and back, checks
the text is there, leaves `big.md` active, flushes and exits:
`{"smoke":"ok","phase":1,"tabs":3,"pinned":1,"unsavedKept":true,"switch2mMs":5}`. The script checks
`tabs` and `"file": "big.md"` in `tauri-state.json`, the typed text in `one.md`, the other notes
untouched and no new file in the project. Phase 2 restarts:
`{"smoke":"ok","phase":2,"tabsRestored":3,"order":true,"active":true}`. Each phase exits 0 under 60 s.

`CORTEX_SMOKE=review` (T14, debug only; `scripts/smoke-t14.sh`): data in `/tmp/cortex-tauri-t14`, fake
HOME, a git repo in `/tmp`, shell `/bin/sh`, the fake Claude. The WebView creates a workspace Session,
then sends a **forged** workspace (the Session's id with the main folder's path) to `set_chat_workspace`
and `open_terminal`: both land in the Session's worktree; the Claude terminal now holds the worktree,
so `discard_session` is refused. Rust rereads the chat and the Session and prints
`{"smoke":"ok","chatInWorktree":true,"terminalInWorktree":true,"discardRefused":true,"worktreeKept":true,"heldBy":"terminale"}`.
The script checks from outside that the terminal and chat files point at the worktree, runs the nine
`t14_*` regression tests and checks that the bot read grants are unchanged (R-1, owner decision). Last
line `t14: ok`.

`scripts/smoke-t13c.sh` (T13c, starts no app): runs `scripts/check-english.sh --docs` on the tree
(every English doc must pass: no Italian prose, every relative link and anchor resolves), then copies
the checker to `/tmp/cortex-tauri-t13c` with a small `tauri/` + `docs/` tree. A clean doc (an Italian
quote with its translation, Italian names in code spans, a fenced command with Italian data, a valid
link and anchor) must pass; a dirty tree must fail on exactly its four planted problems: Italian prose,
an Italian `#` comment in a shell block, a broken link, a missing anchor. Last line `t13c: ok`.

`scripts/smoke-t13b.sh` (T13b, starts no app): runs `scripts/check-english.sh` on the tree (must
print `check-english: ok, …`), then copies the checker to `/tmp/cortex-tauri-t13b` with a tree that
holds only allowlisted names (must pass) and one with an Italian comment, an Italian Rust test name
and an Italian `echo` (must fail on exactly those three files). Last line `t13b: ok`.

`CORTEX_SMOKE=english` (T13a, debug only; `scripts/smoke-t13a.sh`): data, fake HOME and Trash in
`/tmp`, two projects (one with its folder gone), the fake Claude that nothing calls. The window walks
18 screens (empty chat, a new chat, terminal, files, agent map, Marketplace, new Session, Attention,
Running, All bots, the New bot sheet, the five Settings tabs, the project with a missing folder, an
error from Rust) and looks for Italian in every text node and labelling attribute
(`src/ui/italian.ts`), with only the project names and paths as allowlist. Rust prints
`{"smoke":"ok","italianStrings":0,"screens":18}`; otherwise `"smoke":"error"` with what was found,
which screens did not appear and the error. The script also checks that the fake Claude never ran,
the missing folder was not created, the Trash is untouched and the lock is gone.

`CORTEX_SMOKE=bot-session-proposal` (T12, debug only; `scripts/smoke-t12.sh`): data, HOME, Trash and
a git repo in `/tmp`, fake Claude for the bot turn and the Session agent. The UI creates «Reviewer»
from «Tester» in «Accept edits», enables it, «Run now»; the fake bot calls `cortex_start_session`
twice with the same prompt through the relay. The UI waits for the `botProposal` Attention, asks the
worktree count, approves via `resolve_attention`; Rust waits for the Session item and prints
`{"smoke":"ok","proposal":true,"worktreesBefore":0,"approved":true,"worktreesAfter":1,"startedBy":"bot","startedByName":"Reviewer"}`.
The script also checks from outside: both MCP answers are `pendingApproval` with the same proposal
id (the second `created: false`), two fake processes in all (bot turn + Session agent after Approve),
two `git worktree list` entries, the proposal `approved`, nothing left in `.run/`, Trash untouched.

`CORTEX_SMOKE=chat` (debug build only: `smoke_chat_report` does not exist in release): the frontend
creates a chat in the first project, sends `ciao` (“hi”) from the interface, waits for `finished`;
Rust reads the chat back **from disk** and prints
`{"smoke":"ok","chatFile":true,"messages":2,"tools":2,"resumeNext":true}` (`messages` = user +
Claude), exit 0; timeout 30 s. `scripts/smoke-t1.sh` also checks the fake's log (one call,
`--session-id`, Read, cwd = the project's folder) and the files written.

`CORTEX_SMOKE=1`: hidden window (`visible(false)`, WKWebView's JS starts anyway: verified), the
frontend counts the project squares and the «missing» marks in the DOM and calls `smoke_report`; Rust
prints a JSON line and exits with 0. One field more than the spec: `lock` (the lock existed at the
time of the report). If the frontend does not answer within 15 s: `{"smoke":"timeout",…}` and exit 1
(verified with a binary without the embedded frontend).

`CORTEX_SMOKE=terminal` (T2, debug only): the frontend opens a `/bin/sh` terminal in the first
project from the interface, writes `echo cortex-ok` and waits for the output on the Channel, then
closes it; Rust prints `{"smoke":"ok","received":true,"closed":true,"terminalsFile":true}`.
`CORTEX_SMOKE=session`: with a fake agent (a custom provider in `agents.json`) it creates a Session,
waits for the end, asks for the diff, approves; Rust reads `sessions.json` back from disk and prints
`{"smoke":"ok","status":"completed","diffFiles":1,"mergeParents":2,"worktreeRemoved":true,"branchRemoved":true}`.
`scripts/smoke-t2.sh` also checks the terminals file, the processes left, the merge (first parent =
base), the Session log and the clean repo. Fake HOME, git without global configuration, the agents'
PATH fixed to `/usr/bin:/bin`.

`CORTEX_SMOKE=attention` (T3, debug only): the frontend opens a `gemini` terminal in the first
project, which in `agents.json` points to a fake agent in `/tmp` (prints, BEL, `sleep`); it waits for
that terminal's Attention, has Rust read it back from disk (`smoke_attention_file`: it must be open),
resolves it with «Seen»; Rust reads `attentions.json` back, closes the terminal and prints
`{"smoke":"ok","created":true,"persistedOpen":true,"resolved":true,"kind":"terminalBell"}`.
`scripts/smoke-t3.sh` checks the file again from outside (a single Attention, of the terminal, of the
project, resolved, Swift format) and that no fake agent is left alive.

`CORTEX_SMOKE=files` (T4, debug only): `scripts/smoke-t4.sh` prepares in `/tmp` a project with 2,000
notes in 20 folders, `big/200k.md`, `big/2m.md` and `watch.md`; the WebView (hidden window, code in
`src/files/smoke.ts`) selects the project, opens the Files tab and measures: the longest task on the
UI thread while scanning and drawing the tree (`scanMaxTaskMs`, a heartbeat on MessageChannel, with
the number of beats), the first frame from `openFile` to the text in CodeMirror's DOM at 200 KB and
2 MB, 40 keystrokes in the 2 MB note (transaction + forced layout, median and maximum), autosave to
disk, a file written from outside (without rename) → open note updated and new file in the tree. Rust
checks the criteria's thresholds (50, 100, 100, 16, 300, 300 ms, ≥ 2,000 notes, saved) and prints
`{"smoke":"ok",…}` with the measurements; the script checks again from outside the big note (40
characters at the top, nothing else changed, no CR), the new file and that no temporary files are
left. In smoke mode the window has `background_throttling` turned off; `setTimeout`s still align to
~1 s with a hidden window (WebKit), which is why the measurements use no timers.

`CORTEX_SMOKE=bot` (T5, debug only): `scripts/smoke-t5.sh` prepares in `/tmp` two projects (`prova`
and `altro`), a fake HOME, a fake Trash and the fake's requests (`FAKE_CLAUDE_MCP`: status of `prova`,
`cortex_propose` on `prova`, `cortex_start_session` on `altro`, `cortex_remember`). The WebView
creates the bot from the «Tester» template (`create_bot`), enables it on `prova`, «Run now»; the fake
Claude (scenario `bot_mcp`) reads `--mcp-config` and talks to the server through the app's relay.
Rust reads back the log, `attentions.json` and `bot.json` and prints
`{"smoke":"ok","completed":true,"created":true,"enabled":true,"mcpCalls":true,"memoryAttention":true,"proposalAttention":true,"registro":1}`.
The script checks again from outside: a single turn, cwd = the bot's folder, `--tools Read,Glob,Grep`,
`--strict-mcp-config`, Bash/Edit/Write forbidden, `--add-dir` = `prova` only, MCP configuration gone,
`initialize` of the «cortex» server, proposal accepted, **`altro` refused**, `.run/` empty, Trash
untouched.

`CORTEX_SMOKE=agentic` (T6, debug only): `scripts/smoke-t6.sh` prepares in `/tmp` a fake HOME with
`~/.claude/agents/utente.md` (`fuori-segreto-utente`), the projects `ricco` (instructions, Claude and
Qwen agents, a link in `.claude/agents` that leads into HOME, a command, a skill, a hook, the
reviewer's memory, an MCP server that, if it started, would leave `/tmp/cortex-tauri-t6-mcp-partito`),
`minimale`, `vuoto` and `grande` (5,000 files + 3 agents). The WebView creates a chat
«Giro col revisore» (“A run with the reviewer”) and the Tester bot enabled on `ricco` with `revisore`
in its SOUL.md, opens the map, the reviewer's detail (Used by), makes a draft, changes the file from
outside, saves (→ banner), opens `vuoto`, measures the scan of `grande` (IPC included). Rust checks
again from disk that the file in conflict is the one written from outside and prints
`{"smoke":"ok","conflictKept":true,"bigScanMs":10,"counts":{"agents":3,"instructions":2,"mcp":1,…},"homeLeak":false,"mcpStates":["non provato"],"usedBy":["chat","bot"],…}`.
The script checks again from outside the counts, no leak from HOME, MCP server never started, link
intact, Trash intact, lock removed.

`CORTEX_SMOKE=pipeline` (T7, debug only): `scripts/smoke-t7.sh` copies the test Foundry into a git
repo in `/tmp/cortex-tauri-t7-fonderia` (fake HOME, `GIT_CONFIG_GLOBAL=/dev/null`). The WebView opens
the map and the pipeline (12 nodes on the board), Starts with the COMMAND confirmation, waits for the
plan validator waiting with Approve/Reject, the Attention and the «Running» item, then «Read with AI»
with the fake's proposal (a new pipeline «Revisione di sicurezza» (“Security review”), with text
around the JSON and an agent id in lowercase), validated, Accept. Rust checks again from disk the
notary chain, `run.json`, the Attention and the accepted pipeline and prints
`{"smoke":"ok","notaryOk":true,"notaryEntries":4,"gateWaiting":true,"stepsDone":1,"attention":true,"accepted":true,…}`.
The script checks again from outside: two turns (the plan in the worktree, with AIPlanner's prompt;
the reading in the project), both `--tools Read,Glob,Grep`, Bash forbidden; the chain re-stitched in
Python; deploy never run; the plan's handoff; the run no longer `running` after exit; pipeline accepted
with the agent id normalized, `spec.md` and `questions.md`; main repo clean; no `~/.claude`.

`scripts/smoke-t8.sh` (T8, `/tmp` only): the «real folder» is the one of a fake HOME
(`/tmp/cortex-tauri-t8-home/Library/Application Support/Cortex`), filled with the data written by the
Swift stores (fixture `tests/fixtures/swift/t8/dati`) plus a broken chat; the «open» Swift app is a
fake `ps` output (`PASSAGGIO_PS_FILE`), the live instance on the lock is a `sleep` of ours. It checks:
the dry run changes nothing and makes no backup; with Swift «open» or a live instance it refuses
(exit 1) without writing; `--esegui --abilita` with the broken chat makes an identical backup but does
not turn on (exit 3); the debug app without `CORTEX_DATA_DIR` stays `realDataProtected` and touches
nothing; with `--accetta-avvisi` the marker turns on and the app starts `writable:true` (or
`swiftAppRunning` if the real Swift app is open on the Mac: looked at with `ps`, never touched) and
removes the lock on exit; `--abilita` run again with writing already on and a broken file exits 3 and
says writing **stays on**; `--disabilita` → protected again; `--ripristina` as a dry run changes
nothing, for real it puts back the data of the first backup (identical fingerprint, marker gone, the
previous data set aside); an altered backup is refused (exit 4); a restore that fails halfway (a fake
`ditto` in `/tmp` that copies and then exits 1) from a backup with the marker on leaves the marker
**off** and the app read-only. Every app start must give `"smoke":"ok"` (first paint), not just the
right fields. Finally, if `swiftc` is there, the round trip: it compiles `genera-t8.swift` with the
app's sources in `/tmp/cortex-t8-swift`, checks that the repo's fixtures are the ones Swift writes
today, `cargo test --test t8_andata_ritorno` with `CORTEX_T8_SWIFT_DIR`/`CORTEX_T8_TAURI_DIR`,
`genera-t8 leggi` on Tauri's files (0 problems = every file read by the Swift stores and written back
identical) and compares the two summaries.

`CORTEX_SMOKE=idle` (T8, Release too; the old `riposo` still works): like `CORTEX_SMOKE=1`, but after
the report the app stays open (hidden window) to measure the RAM; `scripts/misure-t8.sh` closes it.

`CORTEX_SMOKE=t9` (T9, debug only; `scripts/smoke-t9.sh`): project and fake HOME in `/tmp` with the
fake plugin cache and a trap in `.claude/projects`. The WebView opens `note/costi.md` in Live, Reading
and Source (a real table in the first two, `|` in the third), the map (the plugin's agent «from
marketplace `bottega` · local», no «remote» badge), «Read with AI» (a valid proposal with the fake
Claude, inventory and node with the origin, no «remote»/«missing agent»); Rust redoes the app's scan
from disk (marketplace origin, local place, the agent is among those a run can start) and prints the
line. The script checks from outside: a single turn of the fake, read-only, in the project's folder,
with the agent in the prompt and without the trap's text; fake HOME and project unchanged. In addition
(T9 §3) `noRepeats`: in Chat, Files, Map, «Read with AI» and New session the WebView passes the DOM to
`ui/navCheck.ts` (no tab with the title's name, no level equal to its parent); `levels` reports what
was shown (what, section, tab, breadcrumbs, title) and `repeats` any problems.

`CORTEX_SMOKE=chat-terminal` (T10a, debug only; `scripts/smoke-t10a.sh`): data in
`/tmp/cortex-tauri-t10a`, fake HOME, fake Claude. The WebView creates a chat, sends `ciao`, does
«Continue in terminal», writes a line in the PTY, «Back to chat», a second turn; Rust reads back the
chat and the fake's log and prints `{"smoke":"ok","resumeInTerminal":true,"resumeInChat":true,"spans":1,
"turnsCaptured":1,"leftoverProcesses":0}`. The script checks from outside: three calls to the fake,
the terminal with `--settings`, no hook or turns file left, nothing written in `$HOME/.claude`, no fake
process alive. The T8 smoke has a **step 9**: the data written by the Swift stores, with T10a's keys
added, read back with `genera-t8 leggi`: same summary (Swift ignores them), and the only differences
are the keys lost when writing back.

`CORTEX_SMOKE=terminal-theme` (T10b, debug only; `scripts/smoke-t10b.sh`): data in
`/tmp/cortex-tauri-t10b`, fake HOME in `/tmp/cortex-tauri-t10b-home` with its own `.zshrc`, shell
`/bin/zsh`. Rust takes a snapshot of HOME at startup (only if it is under `/tmp`). The WebView opens
the shell in a real xterm instance (not mounted: parser, markers and decorations work all the same)
with the project's theme, checks the 16 colors (valid, from the theme and not xterm's, with
`minimumContrastRatio` 4.5; each one's contrast is proven by the vitest tests of criterion 1), writes
`echo a` and `false` and counts the marks; Rust compares HOME with the snapshot and prints
`{"smoke":"ok","ansi16":true,"marks":2,"errorMarks":1,"homeUntouched":true}`. The script checks from
outside: the scripts in `<data>/shell-integration/zsh/`, HOME identical after exit too (`ls -lAT`),
lock removed, no process left. No agent, no `claude`.

`CORTEX_SMOKE=restore` (T11, debug only; `scripts/smoke-t11.sh`): two starts with data in
`/tmp/cortex-tauri-t11`, fake HOME in `/tmp/cortex-tauri-t11-home`, shell `/bin/sh`. First start: the
WebView picks the project, opens a shell and leaves it alive, moves to the Files tab and opens
`README.md`; Rust moves and resizes the (hidden) window to 140,120 1100×700, saves and exits (line
`{"smoke":"ok","phase":1,"terminalsLive":1,…}`); on exit the shell becomes «paused · restart». The
script checks `tauri-state.json` (`liveTerminals`, `file`), the terminal record with
`stopReason: restart`, no process left. Second start: the window is created already in the saved
geometry (compared ±2 pt after `build`), the WebView waits for `README.md` to be open and Rust, after
500 ms, counts the live PTY processes and the project's «paused · restart» terminals:
`{"smoke":"ok","location":"project","pane":"files","file":true,"terminalsLive":0,"terminalsPaused":1,"windowRestored":true}`.
Lock removed, no process left. No agent, no `claude`.

## Portability (T26a)

The `portability` check (`.cortex/checks.json`, `zsh tauri/scripts/portability.sh`) stops macOS-only code from
growing (I28 round 0). It writes nothing in the repo and prints one JSON line
(`{"check":"portability","windowsErrors":N,"baseline":B,"lintNew":[…],"ok":true,…}`), exit 0/1.

- **Windows compile count.** The crate is mirrored (without `target/`, plus `tauri/src`, which `include_str!`
  reads) into `/tmp/cortex-portability/tauri/`, and the copy gets the three I28 changes: rusqlite without
  `bundled` (SQLite's C needs the Windows SDK headers, a cross-compiling limit), a placeholder `icons/icon.ico`
  when the crate has none, a stub `llvm-rc` on `PATH`. Then `cargo check --all-targets --target
  x86_64-pc-windows-msvc` with `CARGO_TARGET_DIR=/tmp/cortex-portability/target` (kept between runs). Counted:
  distinct errors in `src/` by code + file + line + rendered message (the rendered message carries the column, so
  two errors on one line count twice; the lib and lib-test targets report the same error twice, counted once).
  This rule measured 126 on 10 Dec 2026, file by file as in I28's inventory. A failing `cargo check` that counts
  no error (it stopped before `src/`, or only `tests/` fails) fails the check. `--no-tests` measures plain
  `cargo check`. The target must be installed (`rustup target add x86_64-pc-windows-msvc`): the script never
  installs it. Warm run ~8 s, cold ~25 s on Francesco's Mac (dependencies already downloaded).
- **Lint.** `tauri/src-tauri/src/**/*.rs`, counted per file and pattern:
  `std::os::unix`, `libc::`, `PermissionsExt`, `OpenOptionsExt`, `MetadataExt`, `CommandExt`, `ExitStatusExt`,
  `process_group`, `/bin/sh`, `/bin/zsh`, `"$SHELL"`/`var("SHELL")`, `Library/Application Support`, `.Trash`,
  `getpwuid`, `flock`/`LOCK_EX`, `O_NOFOLLOW`, and since the review fixes (S6/S9) `std::os::fd`, the raw-fd traits
  (`RawFd`: `AsRawFd`, `FromRawFd`, `IntoRawFd`, `AsFd`, `OwnedFd`, `BorrowedFd`), `nix::`, `rustix::`,
  `windows_sys`, `std::os::windows`, and spec rule 2: `cfg(platform)` (a `cfg`/`cfg_attr` predicate naming `unix`,
  `windows`, `target_os` or `target_family`) and `cfg!(platform)`. Comments are removed by a small tokenizer (line,
  nested block and doc comments; string, raw string and char literals kept, lifetimes are not literals), not by
  skipping lines that start with `//`, `/*` or `*`; every `use` item is expanded first (`use std::os::{\n
  unix::io::AsRawFd };` counts as `std::os::unix::io::AsRawFd`). A file not in `tauri/portability-allowlist.json`,
  or a count above its entry, fails. Files under `tauri/src-tauri/src/platform/` are always allowed; the only
  `cfg(platform)` entries are test-only gates (`agents/detect.rs`, `claude_session/hooks.rs`,
  `mcp_registry/secrets.rs`, `pty/mod.rs`). `scripts/test-portability-lint.sh` runs the lint on fixtures in `/tmp`
  (the reviewers' bypasses, the new patterns, comment and string decoys) with `--lint-only`.
- **Ratchet.** `tauri/portability-baseline.json` (`windowsErrors`) and the allowlist only go down, **commit by
  commit** (review fixes S5/S8, round 2 M1): the range starts at the merge base of `HEAD` with
  `CORTEX_PORTABILITY_BASE` (CI passes the pull request's base sha or the push's `before`; an all-zero sha counts as
  absent), else in CI the merge base with `origin/main`, then `HEAD~1`, and the check **fails in CI** when none
  resolves; locally `HEAD` (uncommitted raises). Every commit of the range (first parent) is compared with its own
  first parent, so a raise in the middle of a push or a pull request fails even if a later commit lowers it back; a
  range starting before the ratchet files existed starts at the commit that adds them, and in CI a `HEAD` with the
  files and nothing earlier to compare with fails («no reference») unless it adds them. A higher baseline, a higher
  entry or a new entry fails, except an entry for a pattern the earlier script did not have, under a name **and** a
  regex it did not have (a new pattern starts at today's count, and says so in `notes`); a pattern name that
  disappears (deleted or renamed) fails. Pushes to a branch are never cancelled by the next push
  (`cancel-in-progress` only for pull requests).
- **The commit under check does not write its own rules** (round 2, M2). When `scripts/portability.sh` differs from
  the range's earliest one, `HEAD`'s tree is linted once more with that earlier script's patterns (names and
  regexes) against `HEAD`'s allowlist: a weakened or deleted pattern still counts. What remains is a review matter
  (the tokenizer, the workflow file itself): CODEOWNERS with required review on `tauri/scripts/portability.sh`,
  `tauri/portability-*.json` and `.github/workflows/` is a repository setting.
  `scripts/test-portability-lint.sh` proves both on a throw-away git repo in `/tmp`: raises at the tip and in the
  middle, a raised entry, a weakened regex and a renamed pattern fail in every base mode (sha, all-zero, a pull
  request into a base without the files); a lowered allowlist and the commit adding the files pass.
- **After a fix.** When the count drops the check passes and says «ratchet: lower windowsErrors to N»: write N in
  `tauri/portability-baseline.json` (and today's date in `measured`) in the same commit. When a file sheds
  Unix-only APIs the check says «ratchet: allowlist can shrink»: lower or remove those entries by hand, or run
  `zsh tauri/scripts/portability.sh --generate-allowlist`, which rewrites the allowlist from today's tree (raising
  an entry still fails against the base).
- **CI.** The `portability` job of `.github/workflows/ci.yml` (its own job since the review, N9) checks out the full
  history (`fetch-depth: 0`, for the base), restores the work folder `$RUNNER_TEMP/cortex-portability` from the
  cache, adds the `x86_64-pc-windows-msvc` target and runs `test-portability-lint.sh` then `portability.sh`.
  Whether that job is *required* is a branch-protection setting on GitHub, not something the YAML can say (N10).

## Windows (T27, I28 rounds 1–4)

**Verification limit.** From the Mac only Windows **compilation** is proven: `cargo check --all-targets --target
x86_64-pc-windows-msvc`, measured by the `portability` check (0 errors since T27a). Windows tests and runtime run
only in a `windows-latest` CI job, after Francesco pushes. Until that job is green every Windows behaviour below is
**compiled, not run**.

**Layout.** Platform-specific code is in `src-tauri/src/platform/`; no other file names `libc`,
`std::os::unix`, `windows-sys` or a platform `cfg` (tests and `Cargo.toml` excepted; since T27d `menu.rs` and
`writes_smoke.rs` have none either). Since T29b the Unix program paths are there too: git
(`process::git_program`: `/usr/bin/git` on macOS, the first `git.exe` on PATH on Windows), curl
(`process::curl_program`: `%SystemRoot%\System32\curl.exe`), «Show in Finder» (`ui::reveal`: `open -R`;
`explorer.exe /select,"<path>"`), and the home read by name (`paths::HOME_ENV_KEY`, so the Claude plugin cache is
`<home>\.claude\plugins` on Windows). The lint counts `"/usr/bin/`, `"/bin/`, `split(':')` and `var("HOME")` too;
what it still finds outside `platform/` is in the allowlist, and is not platform code on Windows: `/bin/ps` of the
Swift-app probe (off on Windows: `SHARED_WITH_SWIFT_APP` is false), `/usr/bin/pgrep` and a `:`-separated file list
of two macOS-only debug smokes, `/bin/sh` and `/bin/zsh` in tests, and two `split(':')` that split text, not a
PATH (front matter, knowledge references). **Gap** (not counted by the lint): `bots/engine.rs` joins a PATH with
`:` when a `node` sits beside the agent (unreachable on Windows today: no `node` file beside a `.cmd`). The macOS side of each module is the code that was in the callers, moved in unchanged (same syscalls,
same order, same error text, byte-identical argv).
- `platform::process`: spawn in a new group, signals to the group (soft, then hard: `escalate`), exit observed
  without reaping (`waitid(WNOWAIT)`), liveness, the signal that ended a process, the PTY's foreground group, the
  default shell and the pipeline shell (`/bin/sh -c`). `process_group.rs` folded into it.
- `platform::fs_safety`: no-follow open, file identity (`FileId`: device + inode on macOS), private files
  (`0600`, set at creation) and folders (`0700`), executable flag.
- `platform::paths`: the account's home (`getpwuid_r`), the real data folder, writability (`access(W_OK)`), the
  Trash, the single-instance lock (`flock`).
- `platform::ipc`: the local socket between a bot turn's MCP server and its relay (a Unix socket). Not in I28's
  inventory (it counted the 7 errors of `bots/mcp.rs` as permissions): a fourth module rather than a socket in
  `fs_safety`.
- `platform::ui` (T27d): the menu's shape (`APP_SUBMENU`), the platform the boot info names for the frontend
  (`FRONTEND_PLATFORM`), and the perf smokes' macOS window helpers (moved from `writes_smoke.rs`).
- `platform::secrets` (T27c): the system's secret store under the MCP registry's `SecretStore` (the macOS
  Keychain code of `mcp_registry/secrets.rs`, moved in unchanged). A fifth module, beside `fs_safety`, so that
  `secrets.rs` keeps no `cfg`.
- `mod.rs`: `PlatformError::NotSupported` («not supported yet on Windows»).

**Build.** `libc` is a `cfg(unix)` dependency. `icons/icon.ico` (generated with `npx tauri icon` from
`icons/icon.png`, only the `.ico` kept) is what tauri-build embeds on Windows; `tauri.conf.json` is unchanged
(tauri-build finds `icons/icon.ico` by default; the macOS bundle does not list it). Integration tests that use
Unix APIs (`/bin/sh` fakes, `PermissionsExt`, `libc::kill`, symlinks) are gated `cfg(unix)`, whole files or single
tests; their assertions are unchanged.

**Processes and terminals (T27b).** Each guarantee, Windows side:

| Guarantee | Windows | Status |
|---|---|---|
| No orphans | one Job Object per spawned tree with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`; the child is created suspended (`CREATE_SUSPENDED`, `CREATE_NEW_PROCESS_GROUP`), assigned, then resumed, so it runs no code outside the job; the job handle lives until the tree is empty, and closing it (Cortex exiting, however) kills what is left; the chat runner's and Session agents' waiters call `process::release` after reaping, which drops the entry (job and process handles) once the tree is empty | compiled, not run (`a_tree_of_three_processes_is_stopped_with_no_survivor`, `a_tree_of_three_processes_is_killed_by_its_job`: the hard stop alone). **Gap**: the checks' waiter and the MCP probes never call `release`, and an entry whose resume failed stays, so each of those keeps a job and a process handle until Cortex exits |
| Soft, then hard stop | the same `escalate` and the same grace periods as macOS: `SIGHUP`/`SIGTERM` = Ctrl+Break to the child's process group (only a group Cortex created: an adopted ConPTY child gets none), `SIGKILL` = `TerminateJobObject`. A terminal's soft stop is closing its pseudo console (`CTRL_CLOSE_EVENT`); when its child could not be adopted into a job, the hard stop is portable-pty's own kill | compiled, not run. **Gap**: Ctrl+Break reaches the child only when Cortex shares its console (tests, `tauri dev`); the app has none (its children get a hidden console, `CREATE_NO_WINDOW`), so there the soft stop does nothing and the hard stop follows after the grace period |
| Exit without reaping | `WaitForSingleObject` on a duplicate of the process handle the registry keeps open: Windows never reuses a pid while a handle is open | compiled, not run (`the_exit_is_seen_without_reaping_and_the_code_is_kept`) |
| Liveness | the job's active processes (`JobObjectBasicAccountingInformation`), `GetExitCodeProcess` = `STILL_ACTIVE`; access denied = alive (as `EPERM`) | compiled, not run |
| Exit signal | none: a process ends with an exit code (`TerminateJobObject` uses 1) | by design |
| Terminal | ConPTY through `portable-pty`; the child is adopted into a job right after ConPTY starts it (`process::adopt`). Default shell `%COMSPEC%` (cmd.exe), chosen over PowerShell because it is always there, needs no execution policy and starts at once; a configured shell still wins. An agent runs directly in the ConPTY (no shell wrapper) | compiled, not run (`a_conpty_terminal_runs_echo_and_reads_its_output`). An npm shim runs as `node.exe <script>` there too (T29b, see `.cmd` launch). **Gaps**: no shell integration (marks, palette) for cmd/PowerShell; processes the shell starts before `adopt` are outside the job; an agent that is any other `.cmd` file in a terminal relies on CreateProcess' implicit `cmd.exe` and C-runtime quoting, so an argument holding `% ! ^ & | < > "` or a line break (a model name from the provider's config, the data folder's path) is refused before the start («The agent is a .cmd/.bat file…»: use its `.exe`); no foreground job group |
| Agent CLI discovery | no login shell: the app's `PATH` split on `;`, each folder tried with every `PATHEXT` extension (a name with an extension also as is); no extra known folders. Since T29b a native program (`.exe`, `.com`) anywhere on PATH is tried before any `.cmd`/`.bat` (`process::search_order`), so the native `claude.exe` wins over an npm `claude.cmd` earlier on PATH; the launch PATH of an agent found outside PATH appends its folder with `;` (it was `:`, which cut the last entry) | order tested on every target (`a_native_program_anywhere_on_the_path_comes_before_a_batch_file`); compiled, not run (`a_cmd_shim_is_found_on_a_fake_path_through_pathext`); T29b's Windows code not compiled from the Mac (below) |
| `.cmd`/`.bat` launch | An npm cmd-shim (`claude.cmd`, `gemini.cmd`, …) never goes through cmd.exe (T29b): `process::command_in` reads the shim (64 KB at most), takes the script on its `%*` line (`"%dp0%\…\cli.js"`, `.js`/`.cjs`/`.mjs`, with node as its interpreter: `"%_prog%"` set only to node, `"%~dp0\node.exe"` or `node`; plain words between them are node's own options) or, for a `claude.cmd` it cannot read, `node_modules\@anthropic-ai\claude-code\cli.js` beside it, and runs `node.exe [options] <script> <args>` with normal CreateProcess quoting, node from beside the shim or from the child's PATH (a native `node.exe` only): line breaks and long lines are fine. Used by the chat runner (so Ask, the Cortex agent, bots and pipelines with their multi-line `--append-system-prompt`), Session agents (`AgentProcess::start`, which now looks a bare name up in the agent's own PATH), agent detection, checks, MCP probes and agent terminals. Any other batch file still runs as `cmd.exe /e:ON /v:OFF /d /s /c ""<file>" "<arg>" …"` built by `process::cmd_line`: every argument in double quotes (metacharacters literal also when the file passes `%*` on), `"` doubled, backslashes before a quote or the end doubled, `%` as `%%cd:~,%`, `!` literal (`/v:OFF`: no delayed expansion even when the registry turns it on). A bare name (`npm`, `npx`) is looked up in the child's `PATH` × `PATHEXT` first (std alone appends `.exe` only). For such a file a `claude -p` prompt the line cannot carry (a line break, or past cmd.exe's 8,191 characters) leaves the argv and goes on stdin; any other argument it cannot carry is refused before the start, by name («<file> is a batch file and cmd.exe cannot carry the value of --append-system-prompt (it has a line break): install the native executable, or Node.js for the npm shim.») | shim parsing, PATH order, refusal and prompt split tested on every target (`an_npm_shim_names_its_node_script`, `any_other_batch_file_is_not_a_node_shim`, `a_batch_file_that_cannot_carry_an_argument_is_refused_by_name`, `cmd_quoting_*`, `cmd_line_*`, `a_prompt_a_batch_file_cannot_carry_goes_on_stdin`); launch: Windows tests written for the `windows` CI job, not compiled from the Mac in T29b (the Windows target is not installed there) and not run: `an_npm_shim_runs_node_with_a_multi_line_argument`, `a_plain_batch_file_refuses_a_multi_line_argument_by_name`, `a_native_program_later_on_the_path_wins_over_a_batch_file`, `t29b_windows_shims` (through `chat::runner::spawn` and `AgentProcess::start`, node on the runner's PATH), with T27b's `a_batch_file_runs_through_cmd_with_its_arguments`, `a_bare_cmd_shim_on_the_path_starts`, `a_multi_line_prompt_for_a_cmd_agent_goes_on_stdin` |
| Pipeline commands | `%COMSPEC% /d /s /c "<command>"` (the command as written, for cmd.exe) | compiled, not run |
| Permission lists | the Bash lists stay byte-identical; on Windows a program's name is matched case-insensitively, split on `\` and `/`, without its executable extension (`C:\…\POWERSHELL.EXE` = `powershell`), so every list applies; `cmd`, `start`, `runas`, `schtasks`, `wmic`, `rundll32`, `regsvr32`, `mshta`, `msiexec`, `wsl`, `forfiles`, `pcalua`, `conhost` and the common LOLBins (`bitsadmin`, `certutil`, `msbuild`, `installutil`, `regasm`, `regsvcs`, `cmstp`, `mavinject`, `odbcconf`, `msdt`, `ftp`, `explorer`) count as wrappers and `powershell`, `powershell_ise`, `pwsh`, `wscript`, `cscript`, `hh`, `bash` as interpreters (names without extension: an `.exe` entry could never match) | compiled, not run (`program_names_match_windows_rules`) |

**Filesystem safety and secrets (T27c).** Each guarantee, Windows side:

| Guarantee | Windows | Status |
|---|---|---|
| No-follow open | the path opened with `FILE_FLAG_OPEN_REPARSE_POINT` (+ `FILE_FLAG_BACKUP_SEMANTICS`, so folders open too), then refused if it is **any** reparse point (`FILE_ATTRIBUTE_REPARSE_POINT`): symbolic links and junctions alike. `attachments::is_symlink`, and so its callers (`pins.rs`, `cortex_agent.rs`, attachments), go through `fs_safety::is_link`, which on Windows is true for any reparse point | compiled, not run (`a_junction_is_refused`; `a_symbolic_link_is_refused` prints «UNTESTED» and returns when the machine lacks the privilege to create a symbolic link, and fails in CI, where it must run). **Gap**: cloud placeholders (OneDrive «Files On-Demand», often the user's Documents and Desktop) are reparse points too, so they are refused like links |
| File identity | `FileId` = volume serial number + file index (`GetFileInformationByHandle`), read from the open handle or from a handle opened only for attributes (the link itself when not following). Unlike macOS, where the identity is in the metadata, a path's identity is a new lookup, so attachments take it when they check the path (`fs_safety::is_checked_file` after the open), and a lookup whose file no longer matches the checked metadata (link or not, folder or not, creation time) is an error. A case-only rename goes ahead only when both identities are read and equal: an identity that cannot be read refuses («already exists») | compiled, not run (`two_paths_to_one_file_have_one_identity`: a hard link, and a file swapped in after the check) |
| Private files | `CreateFileW` with a security descriptor `D:P(A;;FA;;;<user SID>)`: a protected DACL (no inheritance), one ACE, the current user, full control, in place at creation; an existing file keeps its ACL (as an existing file keeps its mode on macOS) | compiled, not run (`a_private_folder_has_one_ace_for_the_current_user`) |
| Private folders | the same DACL (`OICI`: inherited by what the folder holds) set with `SetNamedSecurityInfoW`; `is_private` = a protected DACL whose allowed ACEs are all the current user's | compiled, not run (same test). **Gap**: the callers create the folder first (`create_dir_all`) and then make it private, as on macOS before `chmod 0700`, so for that moment it has the ACL inherited from its parent (under the user's profile: the user, SYSTEM, Administrators) |
| Executable flag | none: `make_executable` does nothing; the hook command names its interpreter (`sh '<cortex-hook>' <kind> '<file>'`, the `sh` of Git for Windows that Claude Code uses for hooks); a file is executable by its `PATHEXT` extension | compiled, not run (`the_windows_hook_command_names_its_interpreter`) |
| Secrets | `CredentialManagerStore`: a generic credential (`CredWriteW`/`CredReadW`/`CredDeleteW`), target `dev.mondora.cortex.mcp/<entryId>/<KEY>`, user name the account, value as UTF-8 bytes, persisted on this machine for this user; not found = none, removing a missing one is fine; errors «Credential Manager: could not save/read/remove the secret (<code>).». Selected where macOS selects `KeychainStore`; its `kind` stays `keychain` (the UI value names the system's store, and the existing backend tests keep their assertions). Tests and smokes keep the test backends: a debug run whose data folder is under `%TEMP%` counts as a test run (as `/tmp` on macOS), so it never reaches the real Credential Manager. **Gaps**: a value over 2,560 bytes (`CRED_MAX_CREDENTIAL_BLOB_SIZE`) is refused with the store's error code; the Credential Manager is a weaker store than the Keychain: any process running as the same user reads a generic credential with `CredReadW` and no prompt, where a Keychain item carries an app ACL (another app gets a prompt). Not changed: DPAPI with extra entropy adds little against same-user code | compiled, not run (`a_secret_is_saved_read_and_removed_in_the_credential_manager`, throw-away target, deleted) |

The two hook tests that expect a Unix path in the command or run the hook script are `cfg(unix)`
(`settings_with_four_hooks_and_quoted_commands`, `script_always_exits_zero`; assertions unchanged).

`windows-sys` 0.61 (MIT OR Apache-2.0, already in the tree through Tauri) is a `cfg(windows)` dependency with
only the features used.

**Paths, data, instance, trash, menu, shortcuts (T27d).**

| Guarantee | Windows | Status |
|---|---|---|
| Home | `USERPROFILE` (`paths::HOME_ENV_KEY`, the tests redirect it); the account's home from the Profile known folder | compiled, not run |
| Data folder | `%APPDATA%\Cortex` (the RoamingAppData known folder, which follows folder redirection; `<home>\AppData\Roaming\Cortex` for a test's home); `CORTEX_DATA_DIR` still wins. No Swift app and no Swift format on Windows (`SHARED_WITH_SWIFT_APP` false): the real folder is created and written like an isolated one, without `CORTEX_WRITE_REAL_DATA`, and the Swift probe answers «not running» | compiled, not run (`t27d_windows::the_real_folder_is_under_app_data_created_and_written`, `cortex_data_dir_still_wins`, `paths::windows_tests::the_data_folder_is_under_roaming_app_data`) |
| Writability | a probe file created (`create_new`) and removed at once: ACLs decide, `access(W_OK)` does not exist | compiled, not run |
| Single instance | `LockFileEx` (exclusive, fail immediately) on one byte far past the end of `.instance.lock`. Chosen over a named mutex: the lock file already exists, is scoped to the data folder and carries the holder's pid; locking past the end keeps that pid readable by the second instance (Windows locks are mandatory); Windows releases it when the process ends | compiled, not run (`a_second_instance_opens_read_only`, `one_holder_of_the_instance_lock_and_its_content_stays_readable`) |
| Deleted bots, undone notes | the Recycle Bin: `SHFileOperationW(FO_DELETE, FOF_ALLOWUNDO)`; the trash path is the shell's name `shell:RecycleBinFolder` (`paths::is_recycle_bin`), `CORTEX_TRASH_DIR` still wins (the tests). An item on a drive with no Recycle Bin (network, removable) is refused before the shell is called; one a fixed drive's bin cannot take (over its quota, the bin turned off) is not deleted silently: Windows asks first (`FOF_WANTNUKEWARNING`, a dialog with no owner window; without the flag it would be deleted with no question) | compiled, not run (`a_deleted_bot_goes_to_the_recycle_bin`, `a_folder_goes_to_the_recycle_bin`) |
| Menu | a window menu bar: File (Close, Settings…, Quit), Edit, Window, Help (About); no View › Full Screen; accelerators `CmdOrCtrl+…` = Ctrl. One helper, `platform::ui::APP_SUBMENU`, instead of seven `cfg` | compiled, not run |
| Shortcuts | `ui/platform.ts`: the command modifier is Ctrl (`modKey`), shortcuts with it exclude the Windows key (`otherModKey`); their text reads «Ctrl+Shift+F» (`shortcutText`); Ctrl+Tab stays Ctrl on both systems | vitest on both platforms (`t27d.test.ts`); in the app compiled, not run |
| Paths in the UI | `splitPath`, `pathBase`, `pathDir`: `/` and `\` on Windows, `/` only on macOS (a name may hold `\`) | vitest on both platforms (`t27d.test.ts`) |
| MCP tooltips | name the Windows Credential Manager | vitest (`t27d.test.ts`) |

Every code hit of I28's frontend grep (127 lines in 35 files) goes through `ui/platform.ts`; what the grep still
finds is comments, the `metaKey` field of the key types, and the literal Ctrl of Ctrl+Tab.

**Tests.** `common::tmp` uses the system's temporary folder on Windows (`/tmp` on macOS, unchanged).
`tests/data_dir.rs` (the Swift-shared real folder, `Library/Application Support` paths) is `cfg(unix)`; its
Windows twins are in `tests/t27d_windows.rs`. Windows twins exist for process cleanup, the ConPTY, discovery,
`.cmd` launch (T27b; npm shims through the chat runner and Session agents in `tests/t29b_windows_shims.rs`, T29b), no-follow, identity, private DACLs, Credential Manager, hook command (T27c), data folder,
instance lock and Recycle Bin (T27d). `cfg(unix)` tests without a twin, and why: the integration files gated in
T27a (`bots`, `chat_turns`, `sessions_git`, `pipeline`, `agentic`, `t10a`/`t10b`, `t12`, `t20b`, `t22b`,
`t22f`, `t23b`, `t9`, `files`, `terminal_pty`, single tests in `t18d`, `t22a`, `t22c`, `t20a`, `t18a`, `t21b`,
`passaggio`, `terminal_command`): they drive `/bin/sh` fake CLIs, Unix permissions or Unix paths, and the
behaviour that differs on Windows is covered by the twins above; a Windows twin of each would be a Windows fake
CLI per scenario (parked).

**CI.** The `windows` job of `.github/workflows/ci.yml` (`windows-latest`) runs `npm test`, a front-end build and
`cargo test --locked` (the `cfg(windows)` tests included; the toolchain is the one `rust-toolchain.toml` pins); it is
required (no `continue-on-error`). It has not run yet:
nothing is pushed from here.

**Final table.**

| Area | Status on Windows |
|---|---|
| Compiles (`check`, `check --tests`) | met up to T29a: 0 / 0 errors, proven from the Mac. T29b's Windows code (npm-shim launch, PATH order, git, curl, reveal, tests) was not compiled from the Mac: the Windows target was not installed; the `portability` check or the `windows` CI job must measure it |
| Processes, terminals, discovery, `.cmd` quoting, permission lists (T27b) | met, compiled, not run; npm shims as `node.exe <script>` (T29b): written, not compiled, not run |
| No-follow, identity, private files (T27c) | met, compiled, not run |
| Secrets (T27c) | compiled, not run; gap: no per-app protection in the Credential Manager |
| Job entries of checks and MCP probes | gap (kept until Cortex exits) |
| Unix paths outside `platform/` | git, curl, reveal and the home moved in (T29b); the allowlisted rest is macOS-only smokes, the Swift probe (off on Windows), tests and text splits; gap: `bots/engine.rs` joins a PATH with `:` (unreachable on Windows today) |
| Paths, data folder, instance, Recycle Bin, menu, shortcuts (T27d) | met, compiled, not run |
| Soft stop of children without a console | gap (hard stop after the grace period) |
| Shell integration (marks, palette) for cmd/PowerShell | gap |
| Folders private only after creation | gap (brief inherited ACL) |
| Cloud placeholders (OneDrive) | gap (refused as reparse points) |
| Credential values over 2,560 bytes | gap |
| Relative paths from Rust with `\` | gap: the UI splits them but joins with `/` |
| Terminal: Ctrl+F, Ctrl+↑/↓, Ctrl+0/+/− taken from the shell | gap (Ctrl+C copies only with a selection) |
| Bot turns' MCP server (`platform::ipc`, Unix socket) | parked: no T27 round covers it |
| Recycle Bin result as a path, soft stop in release builds, reparse points other than links (T27 review N5, N7, N8) | deferred: `docs/improvements.md`, I28 «Backlog after the T27 review» |
| Installer, code signing, updater, publishing | T30 (below): written, not run |

### Windows installer, signing and updates (T30, I28 round 5)

Spec: `docs/impl/T30-windows-release-updates.md`. **Nothing of it has run**: the Windows jobs run only on a `v*`
tag pushed by Francesco, and the update flow only on a real PC. From the Mac: the workflow's structure
(`scripts/smoke-t25b.sh`), the release logic (same smoke), Windows compilation (T26a ratchet) and the app's
update states (Rust unit tests and vitest with a mocked platform).

**Release jobs (T30a).** Four `windows-latest` jobs in `.github/workflows/release.yml`, the same split as macOS
(round 2 H1: code of the repo and of the build never shares a runner with a secret). All four wait for `build`,
whose preflight decides for both systems, and run in parallel with `sign`.

| Job | Permissions, secrets | Does |
|---|---|---|
| `build-windows` | `contents: read`, none | `npm test`, `cargo test --locked`; no Authenticode: `tauri build --bundles nsis` (the UNSIGNED installer) and the silent install check; Authenticode: `tauri build --no-bundle` (the `.exe` only) |
| `sign-windows-exe` | `id-token: write` only, the Authenticode secrets | the build's decision re-checked from its own presence booleans; Authenticode on `cortex-tauri.exe` (`signtool verify /pa`); no checkout, no npm, no cargo |
| `bundle-windows` | `contents: read`, none | the signed `.exe` into `target/release`, `tauri bundle --bundles nsis --no-sign --no-binary-patching` (no rebuild; the SHA-256 of the `.exe` before and after must be equal), the silent install check |
| `sign-windows` | `id-token: write` only, Authenticode + updater key | Authenticode on the installer, `signtool verify /pa` with a timestamp required; with the updater key and `TAURI_UPDATER_PUBKEY`: the updater `.sig` (`tauri signer sign --app-version`, the signer installed from the lockfile with `--ignore-scripts`, `cli-win32-x64-msvc` only), refused without `version:X.Y.Z` |

- **Authenticode modes** (`windows.authenticode` of the preflight): `trusted` (default; Azure Trusted Signing, now
  named Artifact Signing: `azure/login` with OIDC, no client secret, then `azure/artifact-signing-action`,
  timestamped by `http://timestamp.acs.microsoft.com`), `pfx` (the base64 `.pfx` written to `$RUNNER_TEMP` in the
  step that signs, removed there and again in a final `always()` step; `signtool sign /fd SHA256 /tr
  http://timestamp.digicert.com /td SHA256`), `none`. Both configured: the preflight fails.
- **Why `--no-binary-patching`.** Tauri's bundler rewrites the main executable in place to record the bundle type
  (for the updater's `windows-x86_64-nsis` key), which would void the Authenticode signature made before. Skipped,
  the app's bundle type stays unknown and the updater looks the plain `windows-x86_64` key up, which `latest.json`
  carries too (T30b).
- **`id-token: write` in both modes.** A job's permissions cannot depend on the mode; with `pfx` no step asks for a
  token. Neither Windows sign job has `contents` access.
- **Silent install check** (`scripts/windows-install-check.ps1`, CI only): a fixture `%APPDATA%\Cortex` with one
  file; `/S` install exits 0, one new per-user uninstall entry (HKCU) whose folder is under `%LOCALAPPDATA%`, no
  change to `HKLM\Software`, the HKLM uninstall lists, Program Files (both) or ProgramData, Cortex not started; `/S`
  uninstall removes the folder and the entry, and the fixture's files and hashes are unchanged. The Start menu
  shortcut NSIS makes per user lives under `%APPDATA%\Microsoft\Windows\Start Menu`: the profile, not the machine.
- **Known gap: the uninstaller is not signed.** NSIS generates `uninstall.exe` inside the installer while
  bundling; signing it would need the Authenticode secret in `bundle-windows`, the job that runs the repo's code.
- **Known gap: an internal CA.** A `.pfx` chained to a private CA (e.g. one TeamSystem IT pushes to managed PCs)
  does not pass `signtool verify /pa` on a GitHub runner, which does not trust that root: the release stops there.
- **Owner's settings** (names only): secrets `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_SUBSCRIPTION_ID` and
  variables `TRUSTED_SIGNING_ENDPOINT`, `TRUSTED_SIGNING_ACCOUNT`, `TRUSTED_SIGNING_PROFILE` (Trusted Signing, with a
  federated credential for this repository's `release` Environment or tags), or secrets `WINDOWS_PFX` (base64) and
  `WINDOWS_PFX_PASSWORD`; variable `RELEASE_WINDOWS=false` to skip every Windows job (T34: unset, Windows is
  built only once an Authenticode mode exists; `true` builds the unsigned installer too).

**One `latest.json`, a decision per platform (T30b).** `scripts/release-preflight.sh`:
- `check` keeps every T25b output byte-identical (`decision.json`'s existing keys, `overlay.json`, `notes.md`,
  stdout, the first eight step outputs; `smoke-t25b.sh` compares them with golden digests taken from the T25b
  script) and adds, after them: a `windows` object (`build`, `authenticode` `none|pfx|trusted`, `updater`,
  `unsigned`, `artifact`, `updaterArtifact`, `notes`), `releasePrerelease`, `overlay-windows.json` (NSIS
  `currentUser`, the committed icons plus `icons/icon.ico`; only for a fully signed build `plugins.updater` with
  `windows.installMode: "passive"` and `createUpdaterArtifacts: false`), `release-notes.md` and the Windows step
  outputs. Both Authenticode modes complete → exit 1 («two Authenticode modes configured»), nothing written.
- `latest <out> [--darwin <sig>] [--windows <sig>]`: macOS keys (`darwin-aarch64`, `darwin-x86_64`,
  `darwin-aarch64-app`, `darwin-x86_64-app`) only if macOS is signed, notarized and updater-signed; Windows keys
  (`windows-x86_64`, `windows-x86_64-nsis`, the signed `Cortex-X.Y.Z-x64-setup.exe` and its `.sig`) only with
  Authenticode and the updater key; a signature for a platform that is not eligible, or an eligible one without
  its signature, is refused; no eligible platform → no `latest.json`. `latest <out> <sig>` (T25b) still works.
- `notes <out>`: the draft's notes, `release-notes.md` = `notes.md` + the Windows paragraph («Windows installer
  unsigned: not for distribution.» when it is).
- `publish` needs all seven jobs, accepts `skipped` for the optional ones but first checks that every job the
  decision needs ran, attaches the signed installer and its `.sig` (or the UNSIGNED installer, never the bare
  `.exe`), writes one `latest.json`, re-checks `version:X.Y.Z` in **every** `.sig` and drafts with
  `releasePrerelease`.
- **Asset names.** Windows signed: `Cortex-X.Y.Z-x64-setup.exe` (+ `.exe.sig` with the updater key); unsigned:
  `Cortex-X.Y.Z-x64-setup-UNSIGNED.exe`, no `.sig`. macOS names unchanged.
- **Prerelease rule** (§0.5): the draft is a prerelease when **any** platform is unsigned. GitHub's
  `releases/latest` skips prereleases, so while Windows has no Authenticode the updater endpoint does not move and
  signed macOS builds stop reaching installed apps too. `RELEASE_WINDOWS=false` restores the T25b behaviour; T34
  (L14): with RELEASE_WINDOWS unset an unsigned Windows build is never made, so macOS updates keep flowing until
  Authenticode exists.
- **Exact assets (T34, H1).** Every job uploads an exact list of files; `publish` downloads each artifact into its
  own folder, copies only the expected names and runs `release-preflight.sh assets` (names and count, and
  `decision.json` equal to the build job's outputs) before `gh release create`. `sign` and `sign-windows` read
  contents (they check out the lockfile; M7).

**Settings › Updates on Windows (T30c).** Compiled, not run (the `windows` CI job runs the tests once pushed; the
flow itself only on a real PC).
- **Why a second click.** On Windows `tauri-plugin-updater`'s install starts the NSIS installer and exits the
  process at once (`std::process::exit(0)` after `ShellExecuteW`, read in the plugin's 2.14.1 source; the
  behaviour on a PC is to verify). So Install only downloads and verifies (the plugin's minisign check, as on
  macOS) and Settings › Updates says «Ready to install X.Y.Z · Cortex will close and reopen» with **Install and
  restart**. That second click (`updater_install_and_restart`) calls `app.exit(0)`: the normal quit path (modified
  notes saved, terminals, Session agents, bots and chats stopped, the instance lock released); at the very end
  of `RunEvent::Exit` the verified bytes go to `Update::install`, which starts the installer (`installMode:
  "passive"` from the overlay: progress only, no questions; `/R` reopens Cortex) and exits. A refused signature:
  as on macOS, nothing is installed and Install may be tried again.
- **Where it is decided.** `updates::InstallFlow` (`InPlace` on macOS, `OnExit` on Windows) from
  `platform::ui::UPDATE_INSTALLS_ON_EXIT`; the UI reads the states (`readyToInstall`, `installing`) and, for the
  Windows note under Install, the platform of `ui/platform.ts` (T27d). New strings in `ui/labels.ts`.
- **Debug builds** never install and never quit: the second click gives the verified bytes to the recorder
  («The update verified. This build does not install it.»).
- **No entry for this platform.** A newer release whose `latest.json` has no key for the running platform (the
  plugin's `TargetNotFound`/`TargetsNotFound`) reads as «Cortex is up to date» on both systems, not as an error:
  a platform left out of `latest.json` because it is unsigned (§0.4) stays quiet.
- **Data.** The update path still never touches the data folder. `%APPDATA%\Cortex` is not the identifier's folder
  (`%APPDATA%\dev.mondora.cortex.tauri`), the one the NSIS uninstaller's «delete the application data» removes
  (`updates::tests::the_data_folder_is_not_the_identifier_folder`; what the uninstaller offers: on a real PC).
- **macOS unchanged.** Same flow, same strings («Restart to finish»), `smoke-t25a.sh` unchanged.
- **Gap.** If the installer cannot be started after the quit path (e.g. `ShellExecuteW` refused by a policy),
  Cortex has already closed: it is reopened by hand, on the old version, data untouched.

| Verified by | What |
|---|---|
| Mac, locally | the workflow's structure, gates, permissions, pins and macOS steps unchanged (`smoke-t25b.sh`); Windows `cargo check` (T26a ratchet at 0); the update states and the second click (`updates::tests`, `src/test/t30c.test.tsx` with a mocked platform); macOS updates unchanged (`t25a.test.tsx`, `smoke-t25a.sh`) |
| CI only (after Francesco pushes a tag) | Windows `cargo test` + vitest in `build-windows` (`updates::tests` with `cfg(windows)`); the NSIS build; the silent per-user install and uninstall; `tauri bundle` leaving the signed `.exe` byte-identical; `signtool verify`; the `.sig` version |
| Real Windows PC only | no UAC prompt; SmartScreen; update in place from an older install (Install, then Install and restart: the quit path, then the installer); the passive installer UI and the relaunch; agents and terminals closed before the files are replaced; the data folder untouched; managed-PC policies (AppLocker, WDAC, Defender) |

## Dependencies beyond the fixed stack

| Package | Version | Why |
|---|---|---|
| `tauri-plugin-updater` (Rust) | 2.x, `default-features = false`, `native-tls`+`system-proxy`+`zip` (MIT/Apache-2.0) | T25a: in-app updates with the plugin's own minisign verification (no reimplementation). `native-tls` instead of the default rustls, so no CA-bundle crate with a non-permissive licence (`webpki-root-certs`, CDLA) enters; macOS uses its system TLS. Registered only in a configured build |
| `chrono` (Rust) | 0.4, `std`+`clock` only | ISO 8601 dates: validate `dateAdded` like Swift, write `startedAt` |
| `libc` (Rust) | 0.2, `cfg(unix)` only (T27a) | the Unix APIs of `src/platform/`: process groups and signals, `waitid`, `flock`, `getpwuid_r`, `access`, `O_NOFOLLOW` |
| `windows-sys` (Rust) | 0.61, `cfg(windows)` only (T27b), MIT OR Apache-2.0 | the Win32 APIs of `src/platform/`: Job Objects, process and thread handles, console control events; files, security descriptors and the Credential Manager (T27c); known folders, the Recycle Bin, file locks (T27d); already in the tree through Tauri |
| `tempfile` (Rust, dev) | 3 | test folders, created only under `/tmp` |
| `@tauri-apps/api` | ^2.13 | `invoke` |
| `@tauri-apps/cli` (dev) | ^2.13 | local build, no global installs |
| `@testing-library/react`, `/dom`, `/jest-dom` (dev) | 16 / 10 / 6 | component tests |
| `jsdom` (dev) | ^29 | DOM for vitest |
| `@types/node` (dev) | ^20 | the tests read `ipc-samples/` with `node:fs` |
| `notify` (Rust, T1) | 8 | watcher of `projects.json` and `sessions.json` (FSEvents), with our own debounce |
| `uuid` (Rust, T1) | 1, `v4` | chat and message ids, Claude session ids |
| `tauri-plugin-dialog` (Rust, T1) | 2 | system dialog to pick the project folder (brings `tauri-plugin-fs` along); permission `dialog:allow-open` |
| `@tauri-apps/plugin-dialog` (T1) | ^2.9 | JS side of the plugin |
| `@tanstack/react-virtual` (T1) | ^3.14 | message list virtualized beyond 200 items (planned by the spec) |
| `portable-pty` (Rust, T2) | 0.9, MIT | PTY (planned by the spec); transitive ones all MIT, Apache-2.0 or BSD-2-Clause (`nix`, `filedescriptor`, `serial2`, `shell-words`, `downcast-rs`, `shared_library`, `lazy_static`, `bitflags`, `cfg_aliases`, `winreg` Windows only) |
| `@xterm/xterm` (T2) | 6.0.0, MIT | terminal in the WebView (planned by the spec) |
| `@xterm/addon-webgl` (T2) | 0.19.0, MIT | WebGL renderer, with fallback to the DOM |
| `@xterm/addon-fit` (T2) | 0.11.0, MIT | grid from the view's size |
| `@xterm/addon-search` (T2) | 0.16.0, MIT | search in the terminal (⌘F) |
| `@codemirror/state`, `view`, `commands`, `language` (T4) | 6.7 / 6.44 / 6.11 / 6.13, MIT | note editor (planned by the spec) |
| `@codemirror/lang-markdown` (T4) | 6.5.3, MIT | markdown syntax (planned by the spec); brings along `lang-html`, `lang-css`, `lang-javascript`, `autocomplete`, `lint`, `@lezer/*`, `style-mod`, `w3c-keyname`, `crelt`, `@marijn/find-cluster-break`, all MIT |
| `@lezer/highlight`, `@lezer/markdown` (T4) | 1.2.5 / 1.8.3, MIT | color tags and markdown nodes for the Live decorations |
| `notify-debouncer-full` (Rust, T4) | 0.6, MIT or Apache-2.0 | file watcher (planned by the spec), with `file-id` (MIT or Apache-2.0) to follow renames |
| `sha2` (Rust, T4) | 0.11, MIT or Apache-2.0 | note fingerprint for conflicts; optimized in debug too (`[profile.dev.package.sha2]`) |

| `rusqlite` (Rust, T18c) | 0.43, `bundled`, MIT | the local search index (SQLite FTS5); `bundled` compiles SQLite 3.x (public domain) with FTS5 into the app, so it does not depend on the system SQLite. Brings `libsqlite3-sys` 0.40 (MIT), `hashlink` 0.12 (MIT or Apache-2.0), `fallible-iterator` 0.3 and `fallible-streaming-iterator` 0.1 (MIT or Apache-2.0); `sqlite-wasm-rs`/`rsqlite-vfs` (MIT, wasm only) and `vcpkg` (MIT or Apache-2.0, Windows build only) are in the lock file but not built here |
| `objc2-app-kit` (Rust, T32a, macOS only) | 0.3.2, MIT OR Apache-2.0 OR Zlib, `default-features = false`, features `std`, `NSPasteboard`, `NSPasteboardItem` | ⌘V of files: `NSPasteboard`'s `public.file-url` items read by Rust (`src/platform/pasteboard.rs`), and the debug smoke's private named pasteboard; already in the lock file through Tauri (no new crate built) |
| `objc2-foundation` (Rust, T21b, macOS only) | 0.3.2, MIT, features `std`, `NSArray` and `NSURL` (T32a: the pasteboard's items, a Finder file reference resolved to its path), `NSProcessInfo`, `NSString` | `NSProcessInfo.beginActivityWithOptions` in the debug smoke modes only, so App Nap does not stretch the hidden window's timers during a measurement; already in the lock file through Tauri (no new crate built) |
| `image` (Rust, T22c) | 0.25.10, MIT or Apache-2.0, `default-features = false`, features `png`, `jpeg` | decode an area's png or jpg icon, resize it to 128 px, encode the png (spec T22 §3.1). New crates it brings: `zune-jpeg` 0.5.15 and `zune-core` 0.5.4 (MIT or Apache-2.0 or Zlib), `moxcms` 0.8.1 and `pxfm` 0.1.30 (BSD-3-Clause or Apache-2.0, colour management, not optional in `image` 0.25), `byteorder-lite` 0.1.0 (Unlicense or MIT); `png` 0.18, `fdeflate`, `bytemuck`, `num-traits` were already in the tree through Tauri |
| `base64` (Rust, T22c) | 0.23, MIT or Apache-2.0 | the icon image as a `data:` URL for the WebView; already in the lock file through Tauri (no new crate built) |
| `unicode-segmentation` (Rust, T22c) | 1.13, MIT or Apache-2.0 | «one emoji» = one grapheme cluster; already in the lock file through Tauri (no new crate built) |
| `security-framework` (Rust, T18b, macOS only) | 3.7, MIT or Apache-2.0 | the macOS Keychain for MCP secrets (generic passwords, service `dev.mondora.cortex.mcp`); brings `security-framework-sys` 2.17 (MIT or Apache-2.0). The alternative, running `/usr/bin/security`, would put the secret on a command line |

`rust-version` raised to **1.87** for `std::io::pipe` (the process's stdout and stderr on the same
pipe, like Swift).

Versions chosen for **Node 20.20** (the installed one): Vite 7, `@vitejs/plugin-react` 5, Vitest 4,
jsdom 29, TypeScript 5.9. Vitest 5 and jsdom 30+ require Node 22.

## Measurements

- T1, JS bundle: 345 kB, **108 kB gzip** (T0: 82 kB). CSS 8 kB gzip.
- **Streaming bench** (`src/test/bench.test.tsx`, vitest + jsdom, M-series): 20 KB in 400 deltas, per
  delta event applied + render of the tail: **mean 0.3–0.5 ms, maximum 1.6–3.8 ms** over several runs
  (thresholds 2 / 8 ms); 206 parses for 206 closed blocks (no reparsing).
- Isolated T0 smoke < 1 s; T1 smoke (full chat with the fake) ~0.4 s.
- `cargo test`: 85 tests, 22 of them on turns with the fake Claude (~3.4 s).
- T2, JS bundle: main 373 kB / **116 kB gzip**; xterm and the Terminal tab in a chunk loaded on
  demand, 484 kB / 125 kB gzip. `cargo test`: 155 tests; vitest: 86.
- T2 smoke: terminal ~0.9 s, full Session (create, agent, diff, Approve) ~1.5 s.
- **T4, smoke in the WebView** (debug binary, hidden window, M-series, several runs): scan of 2,004
  notes 75 ms, longest task on the UI thread **3–5 ms**; first frame **16–18 ms** at 200 KB and
  **51–63 ms** at 2 MB; keystrokes in the 2 MB note **median 1 ms**, maximum 7–8 ms; file changed from
  outside → open note **66–224 ms** (the tightest margin: FSEvents + 50 ms of batching + read), new
  file → tree **76–110 ms**. Full smoke ~2 s.
- **T4, vitest bench** (`src/test/files-bench.test.ts`, jsdom, no layout): CodeMirror's initial state
  1.4 ms (200 KB) and 2.2 ms (2 MB), mount 6–7 ms; keystrokes in the 2 MB note median 0.33 ms.
- **T21b, an agent writing into an open area** (`scripts/smoke-t21b.sh`, debug binary, hidden window,
  M-series; vault5k / repo20k, 150 notes at 10/s, three runs): each new note in the notes list in at most
  **321–334 ms** (median ~195–200 ms; the floor is FSEvents + the 50 ms debouncer + the 250 ms coalescing
  window), longest UI task during the burst **13–17 ms** (one run: 94 ms once on repo20k, a single spike;
  not reproduced in the next two); **0 walks and 0 bytes of `scan_files`** during the burst (63–64
  coalesced events, 63–64 patches, 34–37 KB of patches in all); autosave: 0 `scan_files`, 0 walks, 0 triage
  passes, 0 tree loads, 1 patch with 1 entry; 150/150 search hits; 5,000 notes listed in both (repo20k at
  20,000 entries). Whole smoke ~60 s.
- **T21a, Knowledge cold open** (`scripts/smoke-t21a.sh`, debug binary, hidden window, M-series;
  notes2k / notes2k-clutter, four runs): expand «Notes» longest UI task **6–10 / 7–15 ms** (PM's release baseline at
  `57cc8a8`: 533 / 541 ms), **32 / 37 note rows** and **635 / 695 DOM nodes** in the document (baseline
  200 + 17 rows, 30,711 / 31,752 nodes); filter matching 2,000 notes 5–9 ms, 29 rows; all 2,006 notes
  reached by scrolling; `scan_files` **1 call, 1 walk** per open (baseline 2, both cold); cold walk
  250–440 ms, open to first list 290–500 ms with nothing cached, **63–135 ms** with `scan-cache.json`
  (walk 15–46 ms); index start 2.2–2.3 s after launch (≥ 2 s after the window, after the first screen at
  0.4–0.6 s), triage after the index's first pass (2.4–5.1 s).
- **T19b** (live preview with wikilinks, tasks, code highlighting, front-matter): T4 smoke first frame
  18 ms (200 KB) and 52 ms (2 MB), keystrokes in the 2 MB note median 1 ms, maximum 10 ms; vitest bench
  mount 7.6–7.9 ms, keystrokes median 0.38 ms. T19b smoke about 2 s.
- T4, JS bundle: main 446 kB / **139 kB gzip**; the editor (CodeMirror + markdown) in a separate
  chunk, 528 kB / 183 kB gzip, preloaded when the Files tab opens. `cargo test`: 253 tests; vitest: 131.

- **T5**: no new dependency. Main JS bundle 503 kB / **154 kB gzip** (T4: 139). `cargo test`: 283
  tests (29 on the bots, with real turns of the fake through the relay); vitest: 144. List of 50 bots
  from disk (`list_bots`): **3.7 ms** (test `cinquanta_bot_elenco_veloce`, a name still Italian in the
  code); filters and search on 50 bots in the WebView: 107 filters in **< 50 ms** (`50 bots: filters
  and search in under 50 ms`). T5 smoke ~0.5 s.

- **T6**: no new dependency; `serde_json` (MIT/Apache-2.0, already present) gains the `raw_value`
  feature. Main JS bundle 548 kB / **166 kB gzip** (T5: 154). `cargo test`: 307 tests (13 integration
  tests on the map); vitest: 155 (10 on the map). Scan of the 5,000-file repo: **~6–10 ms** in Rust
  (`big_repo_under_300_ms_off_the_thread`, in `spawn_blocking`), **~10–12 ms** from the WebView with
  the IPC (smoke). T6 smoke ~0.5–1 s.

- **T7**: no new dependency (`sha2` for the notary chain was already there). Main JS bundle 605 kB /
  **181 kB gzip** (T6: 166). `cargo test`: 339 tests (29 on pipelines, 3 of them with the real fake
  Claude: Foundry up to the first HITL and beyond, «Read with AI»; 1 on the bot step via `BotRunner`);
  vitest: 170 (14 on pipelines). The 29 pipeline tests run in ~2.1 s. T7 smoke ~3.5 s (startup,
  worktree, turns).

- **T9**: no new dependency. `cargo test`: 358 tests (7 new in `tests/t9_plugin_locali.rs`: map,
  confinement with the path registry, detail and Marketplace, «Read with AI» + a run with the fake
  Claude, cache folder from the environment, the repo's `~` folder, agents with the same name).
  vitest: 185 + 7 bench (14 new in `src/test/tables.test.tsx`, 1 in `pipelines`, the map in `agentic`
  with origin and place). Bench with the tables field on: keystrokes in the 2 MB note median 0.35 ms
  (maximum 3.8), 2 MB first frame 7.2 ms; streaming 0.32 ms mean, 206 parses for 206 blocks. T9 smoke
  ~2 s. Second pass (consistency): no new dependency; vitest 192 + 7 bench (7 new in
  `src/test/labels.test.tsx`: glossary, tab order, `chatTitle`, the check that finds Chat › Chat on a
  DOM built for it, and three walks over the real interface: project in Chat/Files/Agents/Session, bot
  in every tab, bar 1 pages); `cargo test` unchanged (358). T9 smoke ~3 s (five more views).

- **T8**: no new dependency. In `Cargo.toml` the Release profile has `strip`, `lto` and
  `codegen-units = 1` (without them: an 18.4 MB `.app`). `cargo test`: 351 tests (10 on the switch, 1
  round trip with Swift, 1 IPC sample); vitest: 177 (6 on the switch, 1 on the sample).
  **Measurements on the Release binary** (`scripts/misure-t8.sh`, M-series, macOS 27, `CORTEX_DATA_DIR`
  and HOME in `/tmp`, one project, hidden window):
  - `.app`: **10.3 MB** (executable 10.25 MB, ad hoc signature) — target < 20 MB.
  - Startup to the first paint with the project tree in the DOM (from `exec` to the report line):
    **~285 ms** from the second start on (median of 6: 282–292 ms in four series, runs from 274 to
    299 ms). The **first start right after a build** is slower: 682–743 ms in three builds, **1,169 ms**
    in the last one (**above** the target). Hypothesis, not verified: it is macOS's first check of the
    freshly signed binary, plus empty disk caches; it happens once per binary, so also at the first
    start after an install. It is not a real measured «cold» start (without `sudo purge` the caches
    stay warm) and the window is hidden: the visible paint adds compositing. Target < 1 s: met in
    steady state, not guaranteed at the first start of a new binary.
  - Idle RAM after 5 s: **110–112 MB footprint** (the «Memory» column of Activity Monitor: process
    29 MB + WebContent 56 + GPU 22 + Networking 5); **183–190 MB summing the RSS** (which counts the
    shared libraries several times). The WebKit processes are the ones born with the app (estimate: a
    Safari opening a page in the same second would end up in the count). Hidden window: with the
    window visible GPU and WebContent grow (not measured). Target < 200 MB.
  - Streaming (vitest bench, jsdom): 20 KB in 400 deltas, **mean 0.31–0.34 ms, maximum 1.5–1.6 ms** per
    delta (target < 8 ms per frame); 206 parses for 206 blocks. 60 fps in the real WebView is not
    measured: it is an inference from the work per delta, well under the 16 ms of a frame.
  - 2 MB note: first frame **49–52 ms** in the WebView (`smoke-t4.sh`, **debug** binary: the files
    smoke is not in Release), vitest bench state 2.3–2.5 ms and mount 7–9 ms; keystrokes median
    0.35 ms. Target < 100 ms. In Release not measured: **estimate** equal or better.

## Known issues

- **The streaming bench can fail in the full vitest run** (`bench.test.tsx`, «20 KB in 400 deltas», max < 8 ms):
  under the parallel load of the whole suite a single delta sometimes takes longer, even with its two retries.
  Seen on HEAD before T21c too (1 of 3 full runs, 8 Dec 2026); alone it always passes, mean 0.3–0.5 ms.
  The threshold is kept; it measures `MessageRow` only, which T21c does not touch.
- **T14, R-1 not fixed (owner decision of 6 Dec 2026)**: bot turns keep `Read Glob Grep` granted with
  no path limit. Risk: a prompt-injected bot can read files outside its enabled projects (other
  projects, the data folder, `~/.ssh`) and pass them on through its `cortex_*` tools. The broad Bash
  rules inherited from Swift are not tightened either.
- **T14, R-7 (low, partly fixed)**: `probe_mcp` now refuses in read-only mode like the UI. Not done:
  binding the confirmation to a hash of the server definition and showing the full command plus env
  keys (it needs a scan change and a new confirmation UI).
- **T14, R-9 (low)**: on app exit pipeline steps get SIGTERM but no synchronous wait and SIGKILL
  before the instance lock is released, unlike Session agents. Needs the engine to collect its step
  process controls; left for a later round.
- **T14, R-11 (low)**: the Swift app drops `chatID` and `stopReason` when it rewrites a terminals
  file. Rebuilding the link from `claudeSessionID` at load is a behavior change in the T10a owner
  registry; left for a later round.
- **Smokes share fixed `/tmp` paths** (`/tmp/cortex-tauri-t1`, …): two checkouts running the smokes at
  the same time (for example another worktree's verification) break each other (seen during T14:
  `rendered:false`, timeouts, files from the other run). Run them one checkout at a time.
- **T14, R-3 assumption**: confining a worktree Edit chat relies on Claude Code's rule semantics
  (`Edit(./**)` with `--permission-mode acceptEdits` does not reach outside the folder), the same
  assumption pipelines already rely on. Not verified with the real CLI (never launched in tests).

- **T13a, fake Claude left over by `cargo test`**: once, a fake Claude started by an integration
  test (prompt `scrivi`, “write”, cwd in `/tmp/cortex-tauri-test-*`) was still alive 30 minutes
  later; `smoke-t10a.sh` counts every fake process on the machine and failed until it was stopped.
  Not reproduced on the next full run; if `smoke-t10a.sh` reports leftover processes, check
  `pgrep -fl fake-claude` first.

- **Verification on a loaded machine** (fixes after T10a). Right after `npm ci` Spotlight reindexes
  `node_modules` and the vitest suite runs 10–15 times slower (load average up to 138 on 18 cores).
  Hence: `testTimeout` at 30 s (`vite.config.ts`) and `asyncUtilTimeout` at 10 s
  (`src/test/setup.ts`), which are only nets against hung tests (the longest tests take about
  0.4–0.6 s); the test of tables in Live forces CodeMirror's full parse (`forceParsing`) instead of
  relying on the first time slice; the measurement «search among 49 bots < 500 ms» moved from the
  interface test to the serial benches (`src/test/bots-bench.test.tsx`), with the same threshold. For
  a few minutes the T4 smoke gave a 2 MB first frame of 105–135 ms (threshold 100). The binary from
  before T10a, alternated with the new one, gives the same values (53–76 ms), so it is not a
  regression: the threshold stays as it is and the effect is transient, with an unknown cause.
- **Challenge and who comes next** (fixes after T11). In `eng → sec → ops` with `sec` challenging
  `eng`, `ops` started as soon as `sec` delivered, together with `eng`'s correction: the order of the
  turns depended on the scheduler and `challenge_makes_one_correction` (`tests/pipeline.rs`) failed
  about 1 time in 12 on a loaded machine. Now a step does not start while a step upstream (along the
  handoffs) has a pending correction (`upstream_correcting` in `pipeline/run.rs`), as the model says:
  whoever starts later receives the correction. With the fix 0 in 25 under the same conditions; test
  unchanged.
- **T8, verification and Swift**: the verification reads every file but decodes only the ones Cortex
  knows; the others (bot notes, logs) are «read». An unreadable chat index is a warning (the app
  rebuilds it), not an error. The instance lock found in the folder is a warning. `genera-t8.swift`
  uses the real stores where they compile by themselves (`ProjectStore`, `ConversationArchive`,
  `ChatPermissionDefaults`); `SessionStore`, `TerminalStore` (AppKit) and `AgentStore` drag half the
  app along, so for Sessions, terminals and agents it uses the copied `StoredFile`s with the same
  fields and encoders (like `genera-t2.swift`).
- **T8, the switch does not know about a Cortex Tauri open read-only** on the real folder (it does not
  hold the lock): turning writing on with the app open applies from the next start. An *installed*
  Cortex Tauri that is open shows in `ps` and stops the script; one launched from `target/` does not.
- **T8, the marker is in the data folder** and therefore ends up in backups made later; the switch's
  backup is made before writing it, so `--ripristina` brings back the protection too.
- **T8, `cargo test` and the debug binary**: `cargo test` also recompiles `target/debug/cortex-tauri`,
  but without `tauri/custom-protocol`: that binary looks for Vite's server and the smokes time out.
  After `cargo test`, `npm run tauri build -- --debug --no-bundle` is needed again; `smoke-t8.sh` runs
  its `cargo test` with `--features tauri/custom-protocol` so as not to spoil it.
- **T8, verification like the app**: `chat-permissions.json` is decoded with the same structure as
  `PermissionDefaults::load` (wrong structure = `corrupt`, dropped entries = warning); bot chats are
  compared with the `id` of their `bot.json`.
- **T8, `kill` in the switch**: the script sends signals to no one; the instance on the lock is looked
  at with `ps -p`. `misure-t8.sh` closes (SIGTERM) only the app it started itself.

- **T7, Claude Code arguments to verify with the real CLI**: `--tools` (available tools) together with
  `--allowedTools`/`--disallowedTools` and `--append-system-prompt` are the ones I know; rules with a
  path (`Read(./**)`) and whether they also apply to Glob and Grep are to be confirmed; the tests only
  prove that they reach the fake. The fake Claude writes its log under a lock (`mkdir`) because
  parallel steps wrote it in mixed pieces.
- **T7, handoffs and notary in the repo** (`.cortex/pipelines/<id>/runs/<runId>/`), as the spec asks:
  they are versioned with the code. What an agent writes in its handoff (even a file read in the
  working folder) may end up in a commit: look at them before versioning the runs.
- **T7, the run's worktree** next to the repo like T2's Sessions
  (`<parent>/.cortex-worktrees/<project>/`): for the Foundry in `/tmp` it is
  `/tmp/.cortex-worktrees/fonderia/`, which `smoke-t7.sh` cleans up.
- **T7, Stop on a bot step** stops the bot's run (`BotRunner::stop`), including what the bot had
  queued for that step.

- An unbundled binary's WKWebView creates its caches in `~/Library/WebKit/cortex-tauri` and
  `~/Library/Caches/cortex-tauri` of the real user (it does not follow `$HOME`). It is not Cortex's
  data folder, which stays intact; with the bundle (T8) they take the identifier's name.
- `version: 1.0` in `projects.json` is read by Swift but not here: a theoretical case.
- The «Swift app open» check before every write applies only to the real folder
  (`CORTEX_WRITE_REAL_DATA=1`): on the isolated folder the Swift app does not use those files. So
  tests and smokes do not depend on a Swift app that may be open on the machine.
- The test «Swift app that opens in the middle of a session» uses a fake probe (`ProcessProbe`): no
  real process is searched for or touched in the tests.
- Permissions, like Swift (`ChatPermissions.swift`, `PermissionNoticeBox.swift`): «For the project»,
  «project settings» and Edit on the main folder ask for a confirmation in the notice; Edit on the
  main folder is refused by Rust too without confirmation (`allow_denied` with
  `confirmMainFolderWrite`, like `set_chat_mode`). The Bash and MCP rules left open in T1 are closed in
  T4: see «Permissions».

- T4: the editor (CodeMirror) does not use `React.lazy` + Suspense: React 19 delays by ~300 ms the
  content that replaces a fallback (measured: first frame 333 ms instead of 17). The chunk is
  preloaded and mounted as soon as it is there.
- T4: code highlighting and Live decorations are computed only on the visible lines; a line of code
  beyond 2,000 characters (minified files) is not colored.
- T4, automatic review of the finished diff (fixed before the commit): `:*` rules could be bypassed
  with aliases, `+toolchain` and unlisted subcommands (now a list of allowed things); a rename or an
  external move during a save left the note stuck («Saving…» forever: now timers, saves in flight
  and disk checks go by the note's identity, `uid`, and a rename waits for the save in progress); no
  save on exit (now `flush-files`); a case-only rename on a case-sensitive volume could replace another
  file (now an inode check, verified only from the code: `/tmp` is not case-sensitive); a disk event
  during our own save could give a false conflict (now it checks again afterwards). Left: between the
  «already exists» check and the `rename` of a normal rename there is a small window (no
  `renamex_np(RENAME_EXCL)`).

- Not done in T2: no PTY → WebView back-pressure (a program that writes nonstop fills the Channel's
  queue; xterm handles tens of MB/s, but there is no cap); the terminals' default locale comes from
  `LC_ALL`/`LANG` (launched from the Finder the app does not have them → `en_US.UTF-8`, while Swift
  uses `Locale.current`); if the WebView reloads, a live terminal loses its view and **Reopen**
  restarts the process (it does not reattach). Persistent Attention from bell and silence: T3 (here
  only the `terminal-activity` event).
- A Session's diff and checks run `git` in the worktree, so with its configuration (the worktree's
  `.git` file decides the git folder: `core.fsmonitor`, filters and `textconv` can run commands). An
  automatic review flagged it. It is not a boundary that holds: the agent runs without a sandbox, with
  the user's permissions, and can already write the main repo's `.git/config` or any other file. Like
  Swift. To revisit if Session agents run in a sandbox in the future (then: `GIT_DIR`/`GIT_WORK_TREE`
  derived from the repo and `-c core.fsmonitor=false`).
- Claude in Sessions starts, as in Swift (`AgentProvider.swift`), with `--permission-mode
  acceptEdits --allowedTools "Bash Edit Write Read Glob Grep"`: unrestricted `Bash` is pre-approved.
  Flagged by the automatic review; left for parity, to decide together with the Swift app (narrow
  `Bash(...)` rules, or a red warning for a bare `Bash` in `--allowedTools`). Session agents, like
  terminals, do not inherit the variables of a Claude Code session Cortex was launched from
  (`CLAUDECODE`, …): Swift does.

- **T5, to verify with the real CLI** (never launched here): the bots' read-only turns rely on
  `--tools Read,Glob,Grep` and `--disallowedTools`, tested with the fake (arguments) but not with
  Claude Code. Claude Code can read files **outside** cwd and `--add-dir` (its security documentation
  says so), and `Read` in `--allowedTools` has no path: a bot could therefore read files of projects
  not enabled with `Read`, even though the `cortex_*` tools deny them. Flagged by the automatic review;
  the fix (`Read(<path>/**)` rules per project, or `--disallowedTools` with paths) is to be written
  after trying its syntax on the real CLI.
- **T5, Trash**: a deleted bot goes to `$HOME/.Trash` with a `rename` (or copy + removal across
  volumes), not with the Finder's API: no «Put Back», and on recent macOS `~/.Trash` may be protected
  by TCC without Full Disk Access (then Delete gives an error and the bot stays). Not tried on the real
  Trash (round rule: only fake folders in `/tmp`).
- **T5, automatic review of the finished diff** (fixed before the commit, each point with a test): a
  new chat opened by the bot inherited the project's Bash and wrote in the main folder in «Accept
  edits» (now it counts as writing in the main folder →
  `new_chat_with_project_bash_counts_as_main_folder`); tasks that stayed «running» forever if the run
  did not start (→ `task_that_does_not_start_is_closed_and_the_sender_knows`); the anti-loop could be
  bypassed by «outcome of a task» runs (→ `ping_pong_between_two_bots_stops_at_three_handoffs`, which
  without the fix reaches 40 runs); proposals and memory read and written back without a lock between
  turn and UI, with a proposal executable twice (→ `proposal_approved_twice_at_once_runs_once`);
  schedules that started right after a cron change or a resume from pause (→
  `changing_a_schedule_or_resuming_from_pause_does_not_start_missed_runs`); the settings form that
  lost its changes at every `bots-changed`; Approve of a proposal on the main thread (now
  `resolve_attention` is async); task ids from the model not validated (now UUIDs only); pause,
  archive and delete did not stop a bot chat turn; runs queued for tasks already closed; unsupported
  modes not disabled in the form.
- **T5, automatic security check after the commit** (fixed): `cortex_project_status` carried the
  Sessions' diff of projects not enabled too (now only titles and states; the diff with
  `cortex_read_session_diff`, on enabled projects); a bot in «Ask» could hand tasks to one in «Full
  access», to bots enabled on projects not its own and on projects not its own; the Attention of a
  proposal showed only the first 80 characters of the text Approve sends (now the detail has all the
  arguments) (→ `task_handoff_does_not_widen_permissions`); the global «Pause bots» stopped only the
  schedules (now tasks and outcomes too, → `global_pause_stops_automatic_runs`); a chat with Bash in a
  worktree counted as «does not write in the main folder» even though Bash gets out of it (now a chat
  with Bash counts as main wherever it is); the fallback turn folder in `$TMPDIR` did not check whose
  it was (now no symbolic links, `chmod 0700` succeeded and read back, otherwise the turn does not
  start → `turn_folder_only_for_the_user`). Repeated and already known finding: `Read` without a path
  in turns (see above, to verify with the real CLI). Finding not accepted, to decide: in «Accept
  edits» `cortex_start_session` starts without a proposal, as the §6.2 matrix wants; the Session's
  agent however has a Session's permissions (T2), Bash included, which can get out of the worktree.
  If it is too loose, a Session launched by a bot should become a proposal outside «Full access», or
  start with a profile without Bash. In the same check a real race: a «Stop»
  that arrived while the process was still starting was lost (now it is remembered and stops the
  process as soon as it is there; `queue_per_project_and_one_turn_per_bot` showed it under load).
## T14 review outcome

Findings of `../docs/impl/T14-review.md` (reviewed commit `ab85c11`). Every fixed high/medium finding
has a regression test that fails on the old code and passes now. Checked by running the nine `t14_*`
tests in a `/tmp` worktree of `fc3bb58`: all nine fail on an assertion. Two tests call functions that
did not exist then, so two shims were added there that keep the old behaviour: `bot_host::chat_writes_main`
(the old rule, extracted unchanged) and `sessions::resolve_workspace` (returns the workspace as given).

| Id | Severity | Outcome | Tests |
|----|----------|---------|-------|
| R-1 | high | **Not fixed: owner decision of 6 Dec 2026, bot reads stay as they are.** Risk listed in «Known issues». No change to `BOT_TOOLS`, `--allowedTools`, `--disallowedTools`. | `smoke-t14.sh` checks the grants are unchanged |
| R-2 | medium | **Fixed.** `sessions::resolve_workspace` takes path and title from `sessions.json` (live Session, same project) in `create`, `create_linked`, `move_to_session`, `set_workspace`, `folder_check` and `open_terminal`; `workspace_issue` also flags a path or project that does not match, so a forged chat file is a lost worktree (Edit needs the main-folder confirmation, sending is blocked); a terminal record with a forged path restarts in the Session's worktree (or the main folder if the Session is gone or `sessions.json` is missing). | `t14_forged_workspace_path_is_replaced_by_the_sessions_worktree`, `t14_chat_file_with_a_forged_worktree_path_is_not_trusted` (`tests/t10a_chat_terminale.rs`) |
| R-3 | medium | **Fixed.** Edit chats in a worktree get `Edit(./**) Write(./**)` and deny `Edit/Write(./.git[/**])`; main-folder chats unchanged. | `t14_edit_chat_in_a_worktree_is_confined_to_the_worktree` |
| R-4 | medium | **Fixed.** Approve and Discard take the worktree lock for their whole run and are refused (Conflict, with the holder) while a chat, a terminal agent or a pipeline run holds it. | `t14_approve_and_discard_refused_while_the_worktree_is_held`, `t14_pipeline_run_holds_the_worktree_lock_until_it_ends` (`tests/sessions_git.rs`) |
| R-5 | medium | **Fixed.** A Session agent takes the lock before it is spawned; if it is held the Session fails with «The worktree is in use by …» and nothing runs. A pipeline run holds its worktree's lock from creation until `pipeline_ended`. | `t14_session_agent_does_not_start_in_a_held_worktree`, `t14_pipeline_run_holds_the_worktree_lock_until_it_ends` |
| R-6 | medium | **Fixed.** `bot_host::chat_writes_main` counts project MCP servers and MCP access (`has_extras`) as writing; so does `new_chat_writes_main` for the project defaults. | `t14_chat_with_mcp_access_counts_as_writing_for_bots` (`tests/bots.rs`) |
| R-7 | low | **Partly fixed**: `probe_mcp` checks the write gate. Hash binding and env display in «Known issues». | — |
| R-8 | low | **Fixed.** Discard deletes the log only inside `logs/`; merge and discard refuse a branch that is not `cortex/…` (so never an option) and a worktree outside `<repo>/../.cortex-worktrees/`. | `t14_discard_never_deletes_a_log_outside_the_logs_folder`, `t14_discard_and_approve_refuse_foreign_branch_or_worktree` |
| R-9 | low | **Not fixed** (not trivial), in «Known issues». | — |
| R-10 | low | **Fixed** (text): the «project settings» confirmation already named hooks and permissions; it now names the environment variables too and says hooks run commands. | `chat.test.tsx` «Edit on the main folder asks for confirmation; …» |
| R-11 | low | **Not fixed** (behavior change in the owner registry), in «Known issues». | — |

## Deviations from the T22d spec

- **The smoke has four launches, not two plus a second pass**: launches 1–2 are the comparison, 3–4 the crash pass
  (§4 «a second pass kills its own instance»). The final line is the script's, from the reports of all four.
- **«A pipeline or run that is gone opens the pipeline list»** is followed as written for the run too (the
  prompt's wording), rather than «one level up» (the pipeline without the run). A node that is gone is one level up
  (the run without it).
- **«Read with AI» is never restored**: opening its page starts a reading turn, and restoring starts no process.
  The Agents pane opens on the map instead.
- **The chat's scroll is not saved**: T11 decided the chat reopens at the bottom; the audit proves that it does.
- **Unknown keys are kept at the top and in each place**, not inside the objects this build rewrites whole
  (`window`, `location`, tabs, layouts): see «The new keys».
- **The Folders-view reveal test checks the scroll position**, not the row in the DOM: jsdom has no layout, so the
  windowed tree cannot render the row there; the smoke checks the row on screen in the WebView (Notes view).
- **smoke-t21b** failed once in the full run on its 100 ms UI-task bound (113 ms, repo20k burst) and passed on two
  reruns right after (max 15 and 69 ms): load from the previous smokes, not this round (this round adds no work to
  the burst path: the restore checks compare references and the reveal runs once per mount).
- No new dependency (neither npm nor cargo).

## Deviations from the T22c spec

- **«Quick switcher» is ⌘P's quick open.** The app has no cross-area quick switcher yet (the ⌘O switcher of
  T16b is on hold); ⌘P «Quick open a file of <area>» is the switcher that names an area, so the mark sits there,
  beside its search icon.
- **Unset outside sidebar 1 = no mark.** The spec says «unset = today's look»; today only sidebar 1 has a mark
  (the initials tile), so the area header, quick open, Attention and Running show nothing for an area without
  an icon (an initials tile there would change their look and their text). With an icon, all five show it.
  The fallback to the initials (image file gone, unknown lucide name) is therefore visible in sidebar 1 only.
- **Attention**: the mark is on the group row when grouped by area (the default); grouped by bot, no area mark.
- **The smoke sets the image through the store**, not through «Choose an image…» (the system dialog cannot be
  driven from the WebView); the picker's Image tab and its refusal message are covered by vitest.
- **Emoji suggestions** are a curated list of 80 with search words, plus a field that takes any single emoji
  (a full emoji catalogue would be a large table for little gain).
- **No `area-icons-changed` event**: only the UI changes icons, and every command answers the whole list.

## Deviations from the T22b spec

- **Three existing tests changed**, because they used Qwen as the example of an unverified platform, which the
  probe made false: `tests/bots.rs::unverified_platforms_do_not_run`, the «mode the platform does not support» case
  of `tests/t20a_seed.rs` and the last line of `tests/t22a_codex.rs::codex_capability_follows_the_probe_report` now
  use **Grok** (still unverified); same intent and assertions otherwise. No Claude- or Codex-path assertion changed.
- **The probe ran once** (after the adapter, the fake and the unit tests, before the end-to-end tests and the smoke:
  the capability table depends on it). Its evaluator first missed the `tool_call` meta-tool and reported
  `mcpPerTurn: unknown` although the raw output shows the call, its «pong» and the server's `tools/call`; the
  evaluator was fixed and the same output read again (`--reevaluate`), without a second real run. The run's exit
  codes, version and session id were written into its `/tmp` folder by hand from its own output, for that.
- **The excluded tools grew after the probe** (8 → 17, see «Qwen Code»): the probe's init line listed tools that
  can write (worktrees, PR fixing, memory, scheduled prompts); excluding them only takes more away, with the same
  flags. A probe re-run (PM, §7.3) checks them.
- **Read in the shipped JavaScript, not in docs**: the CLI ships no user docs, so what `qwen --help` does not say
  (`QWEN_HOME`, the session layout, the stream-json shape, the `mcp__cortex` rule, usage statistics) was read in its
  bundled code, read-only.
- **`launch_env`, a new default method of the `Engine` trait** (empty for Claude and Codex): `qwen` is a Node
  script, so the folder of its `node` goes first in `PATH` (next to it, or the login shell's for a Node script).
  I36 replaced it with one launch environment for every agent (`agents::launch`, «Engines»).
- **Changed after the probe run, from the adversarial review** (the run's evidence still holds; the PM re-run, §7.3,
  covers them): `HOME` = the working folder (the run had a separate fake `HOME`, which Qwen left empty; without it
  Qwen would read the user's `~/.qwen/.env` and `~/.env`); a short Qwen note appended to the system prompt (its tool
  names); an area folder with a comma or edge spaces left out of `--include-directories`; resume looks for the
  session only under the working folder's key; `tool_call` unwrapped in `permission_denials` too, string
  `arguments` read, and the «could not ask the user to confirm» refusal mapped. The probe script now sets `HOME` as
  the adapter does and keeps the model for `--reevaluate`.
- **`TurnInput` has a new `cwd` field** (the turn's working folder), which Qwen needs for `HOME` and its session key;
  Claude's and Codex's argv do not use it.
- **No `--include-partial-messages`**: Qwen's answer arrives as whole `assistant` lines, not streamed token by
  token (one flag fewer to trust; the transcript shows the text when each message ends).
- **Granted MCP servers (T18b) are not attached to Qwen bots**, as for Codex: only `cortex`; the run log names those
  left out.
- **`structuredDenials` stays «to verify»**: denial mapping is tested on fixtures, so «Approve for me» is off.
- **New on disk (additive only)**: `<data>/engines/qwen/<bot UUID>/` (Qwen's own home, `0700`); it stays when the
  bot is deleted. The IPC sample `bot-capabilities.json` is unchanged (a shape sample: `ipc_samples.rs` expects only
  Claude to run in it).
- **The smoke driver is shared**: `codex_smoke.rs` became `engine_smoke.rs` (Codex and Qwen, one driver), and
  `smoke::codex_fake_clock_from_env` became `engine_fake_clock_from_env` (honored only in `bot-codex` and
  `bot-qwen`); `smoke-t22a.sh` is unchanged and green.

## Deviations from the T22a spec

- **Two existing tests changed**, because they used Codex as the example of an unverified platform, which the
  probe made false: `tests/bots.rs::unverified_platforms_do_not_run` and the «mode the platform does not support»
  case of `tests/t20a_seed.rs` now use **Qwen** (still unverified); same intent, same assertions otherwise. No
  Claude-path test changed.
- **The probe ran once, after the adapter and its unit tests, before the end-to-end tests and the smoke**: the
  capability table (so whether a Codex bot runs at all) depends on it. It ran once, by hand, exactly as §1.4.
- **One read-only CLI command besides `--help`**: the CLI ships no config docs, so the MCP keys were read from
  `codex mcp get cortex --json -c …` with a fake `HOME`/`CODEX_HOME` in `/tmp` (parses the overrides and prints
  them; no model, no network, nothing written outside `/tmp`).
- **Granted MCP servers (T18b) are not attached to Codex bots**: only `cortex` (the round asks for «only that
  server»); the run log names those left out. Passing them would need their secrets in argv or new `env_vars`
  plumbing; a later round can add it.
- **No system-prompt flag**: the bot's system prompt travels in the first message of a thread (a resumed turn gets
  the refreshed state only). Codex's `--add-dir` means *writable*, so the enabled areas are named in the prompt
  instead; the read-only sandbox reads them.
- **`structuredDenials` stays «to verify»**: denial mapping is tested on fixtures, not on the real CLI (the
  probe's turn asks for no refused action), so «Approve for me» is off for Codex.
- **New on disk (additive only)**: `<data>/engines/codex/<bot UUID>/` (Codex's own home, `0700`); it stays when
  the bot is deleted. `bot_capabilities` gains an optional `defaultModel`; the IPC sample got it for Codex (its
  Codex row is otherwise still the pre-probe sample).
- **The `bot-codex` smoke's fake clock** comes from `smoke::codex_fake_clock_from_env` (same `CORTEX_FAKE_NOW` /
  `CORTEX_FAKE_STEP`, honored only in that mode); `smoke::fake_clock` stays the `bot-schedule` one, so the
  checks of T20c keep their meaning.

## Deviations from the T23b spec

- **«Cortex may act here» is in the area's context menu** in sidebar 1 (there is no area settings page).
- **The Cortex chat's selection is not saved** in `tauri-state.json` (an older build reading a new location
  kind would fall back): after a restart you land where you were before opening it; its conversation and
  Claude session are restored when you open it.
- **The Cortex chat has no Running or Attention entry** (its store has no hub); `@cortex` turns in area and bot
  chats show in Running like the chat's turns.
- **`cortex_open` panes**: Chat, Terminal, Knowledge, Agents (the panes an area has; Settings is a dialog, not
  a pane).
- **The toast drops the area** («Pinned kpi-acqua», the line keeps «… in Water») only when it is the action's
  own area name.
- **Bot chats route `@cortex` too** (spec: «area or bot»); the bot's turn queue is not involved. Only the user
  routes: a bot writing «@cortex …» into a chat (`cortex_send_to_chat`) reaches the chat's agent, not Cortex.
- **Direct create needs the folder free**: from an Edit chat whose area folder is held by another chat,
  terminal or Session, Cortex asks «Create …?» as from a Read chat.
- **`cortex_project_status` is refused for an area Cortex may not act in** (`cortex_list_projects` still lists
  every area with `enabled`, so Cortex can say why it does not act there).
- **Read-only data folder**: opens still work and can be undone, but their log lines stay in memory for the
  launch (`actions.jsonl` is not written behind the write gate).
- **Undo of an open** is offered only in the launch that made it (where you were before is not saved).
- **Undo of a create on another volume** copies the note to the Trash, then removes it (a `rename` cannot
  cross volumes); the folders it created stay.
- **Not done**: Settings as a `cortex_open` pane; «Restart with summary» in the Cortex chat starts a new
  session without a summary of the Cortex chat.

## Deviations from the T23a spec

- **Labels in sentence case**: «Pin to knowledge» / «Unpin from knowledge» (the glossary test allows no
  capital mid-label; «Search knowledge» does the same), so the tab menu tells them apart from the tab's «Pin».
- **The editor header got a small «Note actions» (…) menu** for the item (it had no menu before). In a
  narrow header (below 520 px) Rename moves into that menu, so the header keeps the same number of buttons
  and the 360 px split pane of T21c still shows the whole file name (`smoke-t21c.sh` `namesWhole`).
- **A deleted pin is dropped after 1.5 s**, not at the first event: FSEvents may report the two halves of a
  rename in different groups, and dropping at once would lose a pin that only moved. A pinned note moved
  while Cortex is closed cannot be followed (no identity on disk to match): it is dropped at startup with the
  line, as a deleted one. Likewise when FSEvents loses events (a `rescan` group carries no rename pair): a
  pinned note moved in that window is dropped, one still at its path stays.
- **The line is not persisted**: «… was deleted and unpinned» lives for the launch (a drop at startup shows
  in that launch); × hides it.
- **Areas with pins are watched from startup** (one FSEvents stream each) so moves are followed before the
  area is opened; an area without pins starts its watcher as before.

## Deviations from the T21d spec

- **No confirmation before «Test connection» in the sheet**: the command was typed in that sheet a moment
  ago; the saved entry's button keeps its «Start and test» confirmation.
- **A test before saving is not remembered**: the saved entry shows «not tested» until its own test (the
  draft test records nothing in the registry; the entry may not exist yet).
- **An edited entry keeps a missing area it already had** (shown unchecked, sent unchanged), instead of
  dropping it on Save: the folder may come back (an unmounted disk). A new area can never be a missing one.
- **«Tab header» is the Ask view's header**: the tab in the strip still says «Ask» (one Ask tab per area,
  which shows several chats over time).
- **The snippet drops the first (last) word at a cut** even when it was whole: FTS5 gives no context to
  tell; the window grew from 16 to 20 tokens to make up for it.
- **The TS snippet rules duplicate the Rust ones** (`files/snippet.ts`), only for hits without `plain`
  (the fake backend, an older build); Rust's plain snippets are shown as they are.

## Deviations from the T21c spec

- **«Beside the chat» collapses at 720 px, not 520.** Measured in the smoke: in a 542 px pane the
  three-way switch plus the labelled button left the file name 110 of its 121 px. Below 520 px everything
  collapses as the spec says; between 520 and 720 only that label goes, so the name keeps its room.
- **Terminal and a Session share one sidebar section** («Running now», Sessions, terminals: what the old
  sidebar «Agents» tab held below the map); beside Agents the sidebar shows the map and the first agents
  (`AgenticSide`). A bot's Settings pane shows the bot's chats beside it (never an empty column).
- **The overlap check in jsdom is structural** (vitest has no layout): the 360 px test stubs the header's
  measured width and asserts the collapsed menu, the name first and the icon-only buttons; the real
  bounding-box check is in the smoke.
- **The sidebar's keyboard resize** (←/→ by 16 px, Home/End to the limits) saves on each key press (one
  `set_settings` per press); dragging saves once on release.

## Deviations from the T21b spec

- **The fixtures start at 4,850 notes, not 5,000**, so the burst of 150 brings each area to exactly the
  5,000-note cap and «repo20k lists all 5,000 notes» checks the cap's edge (with 5,000 to start with, the
  burst's notes would be over the cap and could not appear in the list). repo20k still has 20,350
  entries, so the 20,000 cap bites on the other files.
- **A folder event walks that folder, not the area** (§2 says a full walk for folder moves): a move of
  `inbox/` with 150 notes costs a walk of `inbox/` only. Counted apart (`ScanStats.folder_walks`); «at most
  1 full walk during the burst» counts `walks`. `rescan` and the first scan still walk the whole area.
- **The coalescer sends the first event of a quiet time at once** (leading and trailing edge, §2 says
  trailing): a single save or a single note from an agent reaches the WebView without waiting 250 ms; in a
  burst there is still at most one event per area every 250 ms, and the last change is always delivered.
- **The search index changed too** (not in §2's list): its round of changed paths loaded every stamp of the
  area (5,000 rows) per round, so a burst cost O(notes) of SQLite per event; it now reads one stamp per
  changed candidate (`db.stamp`). Found while chasing the second area's slow runs (with the scan cache's
  writer, which held the area locks while serialising and now does that outside them; the main cause was
  App Nap, below).
- **App Nap, in smoke modes only**: the smoke's window is hidden, and macOS put the process into App Nap
  after a few seconds, stretching the debouncer's 50 ms timer to seconds (second area: 550 ms latencies,
  100+ ms tasks, depending on the run). `knowledge-perf` and `knowledge-writes` now hold an
  `NSProcessInfo` activity (user-initiated, latency-critical) for the run, through `objc2-foundation`
  (MIT, already in the dependency tree). The app itself does not do this: a visible window is not napped.
- **Triage while the bots are paused**: an area whose items could not be given out falls back to a full
  pass of that area at its next change (`retry`), as every pass did before T21b, so nothing is lost when
  the bots resume.
- **The snapshot's notes cap keeps arrival order**: when the 5,000-note cap is reached, a new note is not
  listed (`notesTruncated`) even if it sorts before a listed one, and a note over the cap does not come
  back by itself when a listed one is deleted; the next walk (rescan, relaunch) lists the first 5,000 in
  path order again. Below the cap the snapshot equals a fresh walk (tested, and checked by the smoke).
- **«scan_files bytes»** is the size of the JSON answers of `scan_files` during the burst, measured in
  Rust (`count_answer_bytes`, smoke modes only); during the burst it is 0, since the WebView only asks for
  patches. «No triage pass» for the autosave is `TriageStats` full and path passes unchanged (one check of
  one entry is allowed).
- **Hidden folders are not in a patch's `folders`** (Rust's tree lists none): the WebView makes them on the
  way to a note inside one and drops them when they hold no notes, as Rust's tree does.

## Deviations from the T21a spec

- **Criterion 1 (open to first list < 300 ms) is measured on a launch with `scan-cache.json`** (phase 2 of
  the smoke: 63–135 ms in the debug build). The very first open of an area, with nothing cached, is bound
  by the cold walk (stat plus reading 16 KB of every note): 250–440 ms in the debug build for notes2k and
  the clutter variant (`coldScanMs`, reported), 290–500 ms to the first list. The PM's 300 ms baseline
  in §0 is a release build (242–264 ms cold scan); the debug build cannot read 2,000 notes cold in under
  300 ms, so the optional §1.6 cache was done to meet the criterion on every later launch.
- **The pane's new-tab view lost its full-width tree** (§1.2 says the pane shows its recents and the prompt):
  a breadcrumb folder now opens the column's Folders view (it changes the `notesView` setting, as the
  toggle does) instead of a tree in the pane. The new-tab prompt reads «Pick a note on the left, or press
  ⌘P to find one.» and the hint line «In the tree on the left: …».
- **Type-ahead is new** in the tree (the spec lists it with the behaviours to keep; the tree had none):
  letters typed within 0.7 s move to the next row whose label starts with them. The notes list got ↑↓ Home
  End and a single tab stop (before, every one of its 200 buttons was a tab stop).
- **The rows are absolutely placed** in a box as tall as all the rows, rather than top and bottom spacer
  elements: the same windowing, and the focused row can be rendered wherever it is.
- **`scan-cache.json` is compact JSON** (not Swift's pretty print): a Tauri-only cache of a few hundred KB.
  Its mtimes are stored as the bits of the `f64` because JSON floats do not come back bit-exact through
  `serde_json` without `float_roundtrip`, and the scanner compares mtimes for equality.
- **A caller that waited for a walk takes that walk's tree** even if that walk began a moment before the
  caller asked; the frontend's `fresh` path (watcher events, own writes) waits for the scan in flight and
  asks again, so a change is never lost.
- **«No layout» means no scrolling ancestor**: the 600 px default viewport is used whenever the list has no
  scrolling ancestor or it has no height yet.
- The perf smoke checks **counts and DOM numbers** (rows, nodes, reachable notes) plus the heartbeat's
  longest task, each per area; no threshold flaked in the runs, so no median was needed.
- No new dependencies.

## Deviations from the T20c spec

- **«Disturb window» is the bot's «Disturb» setting** (only if urgent / digest): Cortex has no time-of-day
  quiet hours, and the spec adds none. Under it the scheduled turn runs and its Attention is quiet.
- **The T5 `bot` smoke mode no longer starts the timer** (it did since T5, though its run never used it), so
  that «no other smoke mode starts timers» holds; `smoke-t5.sh` stays green.
- **The smoke is driven from Rust at launch** (no frontend call): the bots must exist before the timer's
  first pass, so the driver creates them and then starts the timer. The fake clock steps after each tick
  (`CORTEX_FAKE_STEP` seconds every 200 ms of real time); the sleep is a `jump` of the clock plus a wake.
- **The summary separates starters with «;»**: «2 terminals started by you; 1 Session started by bot
  Reviewer» (the T12 test said «,»), so that a group with several kinds («1 bot turn, 2 terminals started by
  you») stays readable. The accessible name of the button stays «Running: N» (tests and the glossary
  templates find it by that); the summary is its description.
- **Reply languages**: six codes (`en it fr de es pt`), not free text, so the prompt line is always English.
  A code is read trimmed and lower-case (`"IT"` → `"it"`). An unknown code written by hand outside Cortex
  loads (the bot replies as with no setting) but saving the bot's settings is refused, naming the valid
  codes, until it is fixed or removed in the raw `bot.json` editor.
- **The seed manifest (T20a) does not take `replyLanguage`**: set it in the bot's Settings.
- No new dependencies.

## Deviations from the T20b spec

- **The toggle says «Receives notes to triage»**, not «Receives To triage items»: the glossary test requires
  sentence case (no capital «To» mid-label). The section is «To triage».
- **The manifest is read from the area's main folder**, not from the worktree the check runs in: otherwise a
  Session's agent could declare a new command and have a bot run it without approval. A check added in a
  Session counts once merged.
- **One step per check**: the manifest format of the spec has one `command` per check, so `steps` has one
  entry named after the check.
- **A check is not a «Running» item** (no new `RunningKind`, which the UI and the Swift-free types would have
  to learn); it shows as the worktree's lock owner («the check “test”») and in the MCP call log. So the bot's
  Stop and the 30-minute turn timeout do not stop a check already running: it ends at its own timeout
  (≤ 3600 s), holding the worktree meanwhile. Quitting Cortex does stop it.
- **A check in a Session runs the Session's code**: the manifest comes from the main folder, but the
  program and what it builds or tests are the worktree's (that is the point of checking a Session), so a
  check runs code a Session's agent wrote, outside the agent's own permission prompts. The bot may run
  checks in any Session of an enabled area, not only the ones it started (the spec does not restrict it);
  meanwhile it holds that worktree.
- **A check in the area folder takes no lock** (the spec asks for one in worktrees only): a «Full access» or
  approved check there may run while an Edit chat or a terminal works in the same folder.
- **A bot that opts in gets the open backlog** (every item not handled yet, one task each), not only the items
  that appear afterwards; the hint says it.
- **An approved check runs in the background** and records its result in the proposal and in an
  informational Attention, instead of inside the Approve call (which would block the UI for up to an hour).
- **Triage tasks come «from you»** (`from: user`): you tagged the note; «Running» then says the turn was
  started by you. Tasks have no «from Cortex» party, and adding one would change the persisted task format.
- **When items are looked at**: at launch (T21a: after the index's first pass, at the latest 8 s after
  launch; before, after 3 s), on note changes (area watchers) and on the Attention
  page; no timer. A triage task that cannot start (daily budget used up) is cancelled and stays recorded:
  the item is not given to that bot again (it stays in «To triage» for you).
- **The smoke drives the run from Rust** (`smoke_checks_triage`, called by the frontend after the first
  render), as the T12 one does for Approve; the fake Claude's MCP requests are written by Rust once the
  Session id is known.
- No new dependencies.

## Deviations from the T20a spec

- **The UI-lists-them proof** uses the existing plain smoke (`CORTEX_SMOKE=1`, whose report counts the areas
  in bar 1) for the area and `--verifica-dati` plus the Rust test (`BotStore::list`, what `list_bots` reads)
  for the bot; no new smoke mode was added (the plain smoke report has no bot count).
- **`projects::add_named`** is new: «Add area» + «Rename» in one atomic write. `add` now calls it with no name,
  so the UI's path is the same code; the bytes are identical to add + rename (Rust test on the T8 Swift
  fixtures).
- **Second run «no file changed»** is checked inside the data folder: a real run takes and removes the
  instance lock like the app, which changes the folder's own mtime. The dry run leaves the folder's mtime
  alone too.
- **Errors stop everything before the first write** (the spec does not say whether a run with one bad bot
  should still create the rest): a partial seed would make the second run's report depend on the first
  run's failures. Write errors after planning (disk, the Swift app opening mid-run) are reported with what
  was already created; the items not attempted get a fifth status, `skipped`.
- **The dry run's lock check takes the `flock` for an instant** (on an existing lock file only): an app
  instance starting in that same instant would open read-only. There is no way to test a `flock` without
  taking it; the window is microseconds.
- **Extra report fields**: `conflicts` on areas (`["name"]`), `folder` on bots (the `bots/<slug>` folder),
  `dataDir` at the end. Bots are matched by name case-insensitively (as `cortex_handoff` finds them).
- **`memory` is written as given** (after `BotStore::create` wrote the default), through the store's
  `write_text` under its files lock; the size Attention of `memory::write` is not raised (no hub in a
  headless run).
- No new dependencies.

## Deviations from the T19b spec

- **Unchanged lines keep their bytes in every file, mixed endings included**: the spec asks it of the
  fixture set; a mixed-endings file was rewritten with `\n` on its first edit before, now only the edited
  lines change (`encoding::restore_newlines`).
- **On the line being edited a plain click on a link edits, ⌘-click opens** (outside it a plain click
  opens): otherwise a link could never be edited with the mouse. A click on an unresolved link only places
  the cursor.
- **Task checkboxes follow the edited-line rule**: on the cursor's line the raw `- [ ]` shows; elsewhere the
  checkbox replaces the bullet. Ordered-list tasks keep their number. Reading shows the boxes disabled
  (Reading and read-only notes do not edit).
- **Classic links to notes open too** (a Markdown link to `other.md`, relative to the note; Swift's rule); external
  addresses do nothing in the editor (no opener in the app yet).
- **Front-matter is a quiet block**, and is recognized only if closed (so a lone `---` at the top stays a
  rule). The Lezer block parser reads the context's input, which Lezer does not type: without it, no
  front-matter styling (display only, never the saved text).
- **Default size 14 px** (the spec gives only the range 11–24); the theme's `--md-size` no longer applies
  to notes. Source uses the editor font too (it was the theme's mono at 13 px).
- No new dependencies (`@lezer/markdown`, MIT, was already a direct one). The project has no formatter
  config; new files follow the existing style (Prettier-like, no semicolons, 200 columns).

## Deviations from the T19a spec

- **A snapshot is deleted when no tab holds it any more** (closing its last tab, or the pane that held it):
  the spec does not say when a snapshot ends; this keeps `knowledge-snapshots/` from growing.
- **Snapshot tabs are never replaced in place** by a later click (a plain item tab is, as in T16a).
- **⌘\ / ⌥⌘\ copy the active tab into the new pane** (as editors do); with an empty tab the new pane
  starts empty.
- **⌘⌥←/→ follow the reading order** across all panes (also up and down in a 2×2) and stop at the ends.
- **The divider's ratio is saved in thousandths** (`400` for 40 %), so the Rust state keeps `Eq`.
- **All typed tabs come back after a restart** (T18d said the Ask tab and the item tabs were dropped). So
  the T13a / T17 screen walk now opens a new tab before its «knowledge» screen (the second walk would
  otherwise start on the first one's Ask tab).
- **The screen walks' watchdog is 55 s** (`smoke::timeout_for`: `english`, `areas`, `areas-plant`; the
  others keep 30 s): the walks already took about 29 s before T19a, against the 30 s limit.
- **The MCP result tab is opened from the MCP view** («Open in a tab» after «Test connection»), the Ask
  answer from the Ask tab («Open in a tab» under a complete answer); neither is opened automatically.
- No new dependencies.

## Deviations from the T18d spec

- **`cortex_search` takes an optional `projectID`** (one of the caller's areas, by id or name) besides
  `query`, `group` and `limit`: a bot can search one area; an area outside the scope is how the refusal is
  reached (the smoke's «not-enabled area»). Without it the search covers all the caller's areas.
- **Citations open in a new tab**, so the Ask tab stays; the Ask tab itself, like the other item tabs, is
  not restored at the next launch (the Ask chats are, from «Earlier questions»).
- **Read-only items show the cited lines in a box** above the rendered text (a rendered transcript has no
  line numbers) and select the first cited line in the rendered text.
- **Line numbers**: a `cite` from `cortex_read` refers to the text `cortex_read` returned (the same text
  the read-only view loads); a `cite` straight from a `cortex_search` hit refers to the indexed text, which
  for a Session lacks the worktree's file list (see the T18c deviations), so the model is asked to cite
  what it read.
- **A refused call is logged without its area** (the area is only recorded once it is in scope), with
  `ok: false`.
- **Ask chats are chats**: they are indexed and listed in the area's Session & chat history like the
  others (so a later Ask can find an earlier answer), and «Open the chat» on one of them opens the Chat
  pane without selecting it (Ask chats are not in the Chat list).
- **Ask in a bot's place**: none (Ask is per area). An Ask chat cannot be created in a Session worktree or
  in a bot window.
- **The T13a / T17 screen walk has one more screen** («knowledge · ask»): 19 screens instead of 18.

## Deviations from the T18c spec

- **Areas only**: a bot's own place (its folder, its bot chats) is not indexed; bot memories are indexed
  under every area the bot is enabled on. In a bot's Knowledge tab the search opens on every area. (The
  T18d scope, a caller's enabled areas, maps onto this directly.)
- **Sessions are indexed without the worktree's file list** (`session_summary` without the diff: no git
  at indexing time); the read-only view still shows it. Line numbers of a Session refer to the indexed
  text.
- **«At the match» for read-only items** selects the first occurrence of the matched word in the rendered
  text (a rendered transcript has no lines); notes and files use the index's line.
- **One result per item** (its best snippet), not one per occurrence.
- **Bot memories have no watcher**: they are compared (by `stat`) at every search and on `bots-changed`,
  so a memory edited outside Cortex shows up at the next search.
- **A corrupt or mismatched index file is deleted**, not moved to a backup: it is a cache, the common
  backup rule is for data files.
- **Other rounds' smokes start the index lazily** (at the first search) so their measurements and data
  folders stay as before; the T18c smoke and normal runs start it at launch.
- **Release bundle size not measured**: no Release build in this round; the bundled SQLite adds roughly
  1–2 MB to the binary.

## Deviations from the T18b spec

- **`${VAR}` expansion is to be verified with the real Claude Code**: secrets reach MCP servers as
  `${CORTEX_MCP_V<n>}` placeholders in the generated config plus the agent's environment, relying on
  Claude Code expanding environment variables in MCP configs (documented, but never run here: the fake
  Claude only checks that the variables are set). If it does not, the server starts without the value
  (nothing leaks).
- **Session calls are not logged**: Session agents run without `stream-json`, so their MCP calls cannot be
  seen; bot turns and chat turns are logged.
- **Bot-started Sessions get no registry server** (their scope is never recorded): only Sessions started
  from New Session, by Claude Code.
- **Agents of the agentic map**: their scope is recorded and shown, but pipeline steps still run without
  MCP servers (the page says so). Their «own» servers are the servers of the plugin they come from.
- **Repo stdio servers in a bot's turn start in the bot's folder** (the turn's cwd), not in the area
  folder; relative paths in their command may not resolve there.
- **Only servers added in Cortex go to Sessions**: repo servers are read by Claude Code from the worktree
  by itself.
- **HTTP test through `/usr/bin/curl -q`** rather than an HTTP crate (no new dependency; values on
  stdin, `~/.curlrc` ignored).
- **Known exposure: values are in the whole agent process's environment** (`CORTEX_MCP_V<n>`), not only
  in their server's. A Session agent with Bash (the default Claude Code provider allows it) can print
  them, and other stdio servers of the same turn inherit them from Claude Code. Bots have no Bash (R-1:
  `Read Glob Grep`). A per-server shim that fetches its values over the turn socket would close it; not
  in this round.
- **«All MCPs of their areas» means the servers added in Cortex**: repo and plugin servers (`.mcp.json`,
  plugins) need an explicit switch per agent, so a `git pull` that adds a server to the area's files never
  reaches a bot's turn by itself. A server added later **in Cortex** and attached to the area does reach
  agents with `allAreaMcps` at their next turn (Francesco added it); the policy setting itself never
  changes an existing agent.
- **A Session's inline `--mcp-config` is on its command line** and in its log header: it holds commands,
  arguments and URLs of the chosen added servers (never a variable or header value). A URL with a token
  in its query string would show there: put tokens in headers, which can be secret.
- **`session:<ID>` scope records are not removed** when a Session is discarded (small, bounded by the
  Sessions started with MCP choices).
- **The policy switches live in Settings › Agents** (no new Settings tab).

## Deviations from the T18a spec

- **The T17 allowlist entry is gone, but the phrase is allowed in one file**: `check-english.mjs` no
  longer allows the T17 go-ahead phrase (the untranslated «Areas, let's start with areas») anywhere (the T17 spec now has its translation). The T18 spec
  itself (`docs/impl/T18-knowledge.md`, read-only for this round) quotes the phrase twice as the name of
  the entry to remove, so the docs check would fail on it: the phrase is allowed in that file only
  (`ALLOW_IN`). Better fix for the PM: write the T18 spec's mention in backticks or as «the T17 entry».
- **Where the groups live**: in the Knowledge pane's left column, and in sidebar 2 when its Knowledge tab
  is open (the pane then hides its column, so the groups are never shown twice). Quick open and New note
  are in the sidebar's copy and in the pane's new-tab view, as before.
- **Bot memories**: archived bots are left out of an area's memories (they do not run); a bot's own place
  lists its memories even if archived. The «Bot memories» of a bot place has no bot heading.
- **Session summary diff**: computed with git only for Sessions that are not merged and still have a
  worktree; otherwise the last known «N files · +a −r» (or nothing).
- **Three leftover Italian strings in the file tree** («Recenti», «Leggo i file…», «grande») became
  «Recent», «Reading the files…», «large»: the compact tree is now visible in the Knowledge column.
- **`L.files` removed**: the Quick open list is labelled «Matching files» (`L.quickOpenResults`), so
  «Files» is not a glossary label any more. `T.filesOf` («Files of <area>», the tree's `aria-label`)
  stays: it names the tree, not a section.

## Deviations from the T17 spec

- **`check-english.mjs` allows one phrase**: the spec itself (`docs/impl/T17-areas.md`, line 4) quotes
  Francesco's go-ahead in Italian without the `«…» (“…”)` translation the docs check requires, so
  `check-english.sh --docs` (and smoke-t13b/c) failed on the tree. The spec is read-only for this round:
  the phrase went into `ALLOW_PHRASES`. Better fix for the PM: add the English translation in the spec
  and drop the entry. (T18a dropped it: see «Deviations from the T18a spec».)
- **The smoke extends T13a rather than duplicating it**: `areas` / `areas-plant` are new modes of the
  same walk (`shell/smokeEnglish.ts`), reported by the same Rust command with `projectStrings` instead of
  `italianStrings`.
- **Strings moved to the glossary**: besides the sites the spec lists, every other UI sentence that said
  «project» (chat intro and footer, terminal intro, agentic and marketplace texts, the «Read with AI»
  footer, the note template «Area note», the folder picker title) moved to `labels.ts`, so that the
  source scan in `t17.test.tsx` can require zero hardcoded leftovers.
- **Pre-T17 data**: proven by the Rust round-trip of a `bot.json` with `enabledProjects` and by the
  smoke's untouched fixture files; existing tests (`t11_ripresa`, `settings`, `ipc_samples`) already
  cover `tauri-state.json` and `projectID`.

## Deviations from the T16a spec

- **⌘W**: handled by the app menu, not by the page. The predefined «Close Window» item would close
  the window natively whatever the page does, so File › Close Window became a Cortex menu item with
  ⌘W, whose action depends on a flag the Notes pane sets (`set_notes_tabs`). There is no automated test
  of the native menu itself: `menu::tests` covers the decision (`close_action`, labels, accelerator),
  vitest covers the UI side (`closeTabFromMenu`, `setNotesTabs` true/false), and the menu was not
  exercised by hand in this round (headless). If the page is not loaded, ⌘W closes the window as before.
  The flag is sent in a layout effect, before the Notes pane is painted; a ⌘W pressed in the same
  instant the pane appears could still reach Rust first and close the window (not seen, not tested).
- **The phase 1 smoke line** has one extra field, `switch2mMs` (§2.9: the T4 first-frame measure, reused
  for a tab switch); the script matches the spec's fields as a prefix.
- **Breadcrumbs** (the tree from an open note) turn the active tab into a «New tab» showing that folder;
  on a pinned tab, or one with unsaved changes, they open a new tab instead.
- **Restore race**: tabs opened before the restore's file checks come back are merged after the restored
  ones (the one you are on stays active) instead of the restore being skipped, as T11 does for `file`.
- **The limit of 30**: opening a 31st note closes the oldest clean unpinned tab (other than the active);
  if none can go (all pinned or unsaved) nothing is replaced and the strip shows «Too many tabs with
  unsaved changes or pins: close one first».
- **«Open full width»** beside the chat (the spec's «Open in Notes») always opens a new tab, or activates
  the note's tab if it is already open, so it never replaces the tab you were in.
- **`notesView`** is stored and validated now (§1) but nothing reads it until T16b.
- **Review before the commit** (one adversarial pass on the diff): 11 findings, all fixed, each with a
  regression test in `src/test/t16a.test.tsx` «review findings (regressions)». The serious one: text typed
  while an autosave was in flight, then a tab switch whose save failed, could be lost after coming back
  and leaving again without typing (`save` now keeps a newer draft unsaved when no editor is attached;
  `detach` decides from the text alone). Also: a saved tab no longer keeps a stale unsaved dot, a closed
  note reopens at the top, a rename onto an open note leaves one tab, the close question names a
  conflict, the context menu acts by tab id.
- **Closing a note that is no longer in any tab or beside the chat** forgets its in-memory copy when it
  is clean (it is read from disk again next time); before T16a every note opened stayed in memory.

## Deviations from the T14 spec

- R-5's «follow-up to S's agent» does not exist in the Tauri app yet (`launch_agent` runs only at
  Session start); the lock check sits in `launch_agent`, so it will cover follow-ups and retries when
  they arrive. The test holds the lock on the worktree path the Session will get.
- R-4's pipeline case is tested on `SessionStore` (`create_for_pipeline`/`pipeline_ended`, the same
  calls `AppPipelineHost` makes) rather than through a full pipeline run with a gate.
- Opening a terminal with a Session that is gone still opens it in the main folder with the existing
  notice (as before), instead of failing: only the forged path is dropped.

## Names kept for compatibility

Italian names that stay because they are on disk, shared with the Swift app or read back:

- **Files and folders**: `registro/` (bot log), `istruzioni/`, `consegne` (pipeline handoffs),
  `.stato.json`, `impostazioni.json`, `proposte.json`, `proposta.json`, `memoria-in-attesa.json`,
  `tauri-scrittura.json`; the duplicate bot slug `-copia`; the worktree slug fallback `sessione`.
- **Stored codes**: notary kinds `giro`, `passo`, `cancello`, `sfida`, `domanda`, `dove` and verdicts
  `accettata`, `respinta`; lock kinds `terminale`, `sessione`; permission grants
  `Server MCP del progetto` and `Modifica` in `PermissionNotice.added`; the default chat title
  `Nuova conversazione` (Swift writes it); Attention source ids `<bot>:giro`, `<bot>:compatta`,
  `<session>:unita`, `compito:<id>`, `esito:<id>`; executors stored in old run records (`tu`,
  `agente …`).
- **Shared with Swift**: the Session agent log markers `avvio`, `cartella`, `fine:` and `durata`
  (with the decimal comma): `AgentProcess.swift` parses `avvio`.
- **Formats read back**: `questions.md` keys `- blocca:`, `- risposta:`, `- risposta il:` and its
  preamble (written as before; the parser also accepts `blocks`, `answer`, `answered at`); the SOUL.md
  section `Regole dalla chat` (new files get «Rules from the chat», both are read); bot log fields
  (now written in English, the «Recent runs» reader accepts the Italian ones of old logs); MCP tool
  arguments (`reason`, `text`, `result` advertised, `motivo`, `testo`, `esito` still accepted); a
  chat title ending in `(copia)` counts as a copy like «(copy)»; the bot `SOUL.md` placeholder
  `{nome}` next to `{name}`; the `SFIDA:` challenge marker next to `CHALLENGE:`.
- **Command-line flags**: `--verifica-dati` and every `scripts/passaggio-dati.sh` flag (`--esegui`,
  `--abilita`, `--disabilita`, `--ripristina`, `--dati`, `--backup-in`, `--accetta-avvisi`): unchanged,
  no English aliases (optional in the spec; not added, so nothing to test twice).
- **Internal names** never shown: thread names (`pty-lettura`, `osservatore-dati`, …), the MCP turn
  file prefix `turno-`, the pipeline node id fallback `passo`, the Agents mapping's `leggi-con-l-ai`.
- **Scripts and environment** (T13b): `scripts/passaggio-dati.sh` (name, flags above),
  `PASSAGGIO_SOLO_TMP`, `PASSAGGIO_PS_FILE`, the aside folder `.prima-del-ripristino-<stamp>`, the
  report `<backup>.verifica.json`, the unreadable-file suffix `.illeggibile-<date>`; the smoke mode
  `riposo` (alias of `idle`); the Swift fixture generators' subcommands `scrivi` and `leggi`.
- **Test file names**: `passaggio.rs`, `t8_andata_ritorno.rs`, `t9_plugin_locali.rs`,
  `t10a_chat_terminale.rs`, `t10b_terminale_tema.rs`, `t11_ripresa.rs` (and the `passaggio` module):
  the scripts, the specs and this README point to them by name; their functions are English.
- **Fake CLI and fixture data**: the fake Claude's outputs (`claude-finto pronto> `, `Consegna di
  <node>: fatto.`, `Permesso? (finto)`, `--fine--`) and the Italian prompt markers it still accepts;
  fixture contents (chat titles, notes, agent descriptions, Markdown) are user data, not code, and
  test assertion messages are left as they are (see «Deviations from the T13b spec»).
- **How the check knows them**: `scripts/check-english.mjs` skips code spans in backticks (a comment
  names a stored value as `` `istruzioni/` ``), `--flags`, string literals and heredoc fixture data;
  the few bare names it must allow are in `ALLOW` and `ALLOW_PHRASES` at the top of the file.

### T17: names that stay `project`

The user-facing name is **Area**; everything below keeps `project` on purpose (zero migration, Swift
compatibility, stable IPC):

- **On disk**: `projects.json` (and its `projects` key), `project-settings.json`, `tauri-state.json`
  `projects` and `location` `kind: "project"`, `tauri-settings.json` `lastLocation` `kind: "project"`, `bot.json` `enabledProjects`, chat and
  terminal `projectID`, the fixture folder `progetti/` of the «Try it by hand» sections.
- **Code and IPC**: Rust and TS types and variables (`Project`, `project_id`, `useSelectedProject`,
  `LocationKind::Project`, `selection.kind === 'project'`), Tauri commands (`list_projects`, …), the
  `projects-changed` event, the glossary keys (`L.projects`, `L.addProject`, … whose values say
  «Area»), `data-testid` values (`project-tile`, `project-theme`, `project-title`), the smoke helpers'
  internal error texts.
- **Bot tools**: the names `cortex_list_projects`, `cortex_project_status` and the parameters
  `projectID` / `projectId` / `project_id` (their descriptions say «area»).
- **Allowlist of the «no Project on screen» check** (`AREA_ALLOWLIST` in `src/ui/areaWords.ts`):
  `projects.json` (shown as a path on the «No areas yet» page) and
  `project-settings.json`. In vitest, test data that itself says «project» is not allowed (`areaFixtureData`), and data is
  taken out only as whole words. Regions marked `data-verbatim` (an agent's frontmatter and raw file,
  shown as they are, e.g. `memory: project`) are user data and left out of this check only.
- **Kept on purpose, not the Cortex concept**: the «Read with AI» pipeline prompt to Claude says «You
  are in a project folder» (a code project, for the coding agent); the `--verifica-dati` report
  counts the entries of `projects.json` as «N projects» (it describes that file); Claude Code's own `project` setting source
  (`--setting-sources user,project,local`) and agent `memory: project`.

## Deviations from the T13c spec

- **File names kept** (`T1-progetti-chat.md`, `T10a-chat-terminale.md`, `piano-tauri.md`,
  `PARITA.md`, …): the spec allows it, and every prompt, script and old round note points to them.
- **Old UI labels translated to the current English ones**: the T0–T11 specs, the plan and the bot
  spec were written when the interface was Italian; they now quote the English labels of today's UI
  (`src/ui/labels.ts`, the glossary in `UI.md`), with a note at the top of the affected specs. The old
  Italian labels survive only in `UI.md`'s glossary, as code spans, so the map between the two stays.
- **Persisted and stored Italian names stay** in code spans (see «Names kept for compatibility»), and
  so do the test functions that are still Italian in the code (`cinquanta_bot_elenco_veloce`,
  `projects_json_identico_a_swift`, `chat_permissions_identico_a_swift`,
  `allows_bash_segue_le_regole_rigorose`, `mcp_strumento_esatto`,
  `mcp_server_copre_solo_i_suoi_strumenti`): the docs quote names as they are in the code.
- **Italian user data and Francesco's historical quotes** stay quoted, with the English next to them:
  `«ciao» (“hi”)`. Fixture names that are Italian words (`prova`, `vuoto`, `ricco`, `bottega`, …) are
  in code spans. Command blocks are verbatim; only their `#` comments are translated.
- **`00-regole-comuni.md`**: its Language note now says what each English round covers (T13a: UI and
  strings; T13b: code comments and identifiers; T13c: docs and specs).
- **«Switching to the real data»** gains one line: writing was enabled on 6 Dec 2026 (backup
  `Cortex-20261206-160436`), so the section is now history plus the way back.
- **The link check** is part of `check-english.mjs --docs`, not a separate script: relative links and
  `#anchors` (GitHub-style slugs), plus backticked doc paths (`docs/…`, `impl/…`, `../…`) that must
  exist. One doc not written yet is allowed by name (`FUTURE_DOCS`: `docs/impl/T14-review.md`, the
  output of round T14).
- **The heuristic** is the T13b one (accents, elisions, a list of Italian words), applied to the
  Markdown prose after removing code blocks, code spans, link targets, URLs and paths: an Italian
  sentence made only of words outside the list can still slip through.
- No new dependency (npm or cargo).

## Deviations from the T13b spec

- **Test assertion messages stay Italian** (about 150 in `src-tauri/tests`: the third argument of
  `assert!`, `expect(…)`, `panic!`, the labels of `eventually(…)`): the spec lists comments,
  identifiers, test names and script messages; these are strings, a separate sweep (proposed for a
  later round). Fixture data stays Italian on purpose.
- **The check is a node script** (`scripts/check-english.mjs`) wrapped by `scripts/check-english.sh`,
  not `rg`: a regex cannot tell a comment from a string literal, a heredoc or a `${#var}`; the
  script lexes Rust, TS, shell, TOML, HTML and Swift comments. It also checks Rust function names,
  vitest titles and script messages (`echo`, `print`, `printf`, `say`, `die`, `fail`, `note`, `ok`).
  Heuristic: accented Italian letters, elisions («l'…») and a list of common Italian words that are not
  English words; it can miss an Italian sentence made only of words outside the list.
- **Italian test file names kept** (see «Names kept for compatibility»): renaming them is cheap but
  would break every pointer in specs, prompts and old round notes.
- **Two strings changed** besides comments and names, both invisible: `Owner::label()` returned
  `"tu"` (no caller; now `"you"`, like every other place), and the `english_errors.rs` allowlist gains
  the notary kind and verdict values, now literals in `#[serde(rename)]`.
- **`smoke-t8.sh`** greps the new English messages of `passaggio-dati.sh` (same checks).
- No new dependency (npm or cargo).

## Deviations from the T13a spec

- **One-off sentences are translated in place**, not moved to `labels.ts`: the catalog holds the
  navigation and the labels used in more than one place (as in T9); a sentence used once stays next to
  its component. The «no Italian on screen» check covers both.
- **The allowlist is derived, not hand-written**: `src/test/fixtureData.ts` takes every string
  literal of the test files (test titles excluded) and every string of `ipc-samples/`. A UI string
  that still appeared, in Italian, as a literal in a test would be allowed; none does (`src/` was also
  scanned for Italian literals, and the remaining ones are stored codes, data or smoke diagnostics).
- **`ipc-samples/`**: the texts that Cortex generates (errors, warnings, Attention titles, states,
  template texts, `whereNow`) are English; user data (agent descriptions, chat messages, file
  contents, pipeline names) and the notary entries of the sample run stay as they are: those entries
  are hash-chained, so changing them would break `verify` (as it would for a real old run).
- **Rust test of criterion 2** (`tests/english_errors.rs`): a scan of every string literal in
  `src-tauri/src` outside `#[cfg(test)]` (with the kept names above as the only exceptions), a check
  that each `CortexError` variant is constructed in those sources, and real errors built through the
  code (read-only reasons, I/O, project not found, empty name). Not every variant can be produced
  from a test without a running app (e.g. `SessionBusy`, `AgentLimit`): the literal scan covers them.
- **Prompts** sent to Claude and the other agents are English (bot system prompt, pipeline step
  prompts, «Read with AI», chat summary); the bot is told to answer in the user's language instead of
  always in Italian. The fake Claude accepts both the old and the new prompt markers.
- **Left for T13b** (as the spec says): code comments, script messages (`passaggio-dati.sh`, the
  smoke scripts' own output), smoke mode names and the diagnostics of the frontend smoke runners.
  The smoke scripts whose checks read UI text were updated (`smoke-t5.sh`, `smoke-t6.sh`,
  `smoke-t7.sh`, `smoke-t9.sh`); `smoke-t8.sh` still matches the Italian message of
  `passaggio-dati.sh`, unchanged.
- **Seen while verifying**: a fake Claude started by `cargo test` (prompt `scrivi`, “write”, in
  `/tmp/cortex-tauri-test-*`) was still alive half an hour later, and `smoke-t10a.sh` counts every
  fake process on the machine, so it failed until that orphan was stopped. Not caused by T13a; noted
  in «Known issues».
- No new dependency (npm or cargo).

## Deviations from the T12 spec

- **«Continue in terminal» stays `User`**, not `Chat{id}`: it is your click, and the terminal's title
  already is the chat's title, so «from chat "X"» under «X» would be the parent = child repetition T9
  forbids. Nothing in the app starts work *from* a chat today; `Chat{id}` keeps its label and link.
- **«Bot notified»** is the existing channel: the decided proposal (status and outcome) is in the
  bot's state summary at its next turn («Session started: <id>» or «Rejected by the user: no Session
  was started.»). No extra bot turn is launched on Approve/Reject (it would run Claude for a notice).
- **Pipeline names** are resolved only while the run is live (the engine knows the run); after it
  ends a recent bot step says «by a pipeline». A schedule's name is its cron as a time when it is one.
- **Grouping** has a fifth group, «Other» (chat, terminal, agent starters), shown only when present.
- **Session titles in «Running»** are now «<title> · <agent>» (was «<agent> · <title>»), like
  terminals («T10 review · Claude Code»).
- **The Attention buttons stayed «Approva»/«Rifiuta»** (existing strings, translated in T13a); the new
  proposal title and detail are English. The «Accept edits» help text changed (no longer «starts
  Sessions») and is therefore English.
- No new dependency (npm or cargo).

## Deviations from the T11 spec

- **`liveTerminals` includes shells too**, not just agents: the switch says «terminals», and a shell
  left alive is a live terminal. T10a's cap counts only agents (shells do not count, as in T10a); the
  shell restarts in the same folder as before, without the command history.
- **The data folder path, «Show in Finder» and the yellow line are in Settings › Data**: there is no
  «General» tab.
- **A crash** (no `RunEvent::Exit`) does not mark `restart` nor write `liveTerminals`: at restart those
  terminals show as «ended» (the PTY died with the process), and the switch does not reopen them. The
  rest of the state is that of the last write (at most 500 ms before).
- **Terminal saved closed**: Terminal tab with the list, and the selected terminal is the first in the
  list (the pane's usual behavior), not none.
- **The initial project counts as «opened»**: with the switch on, its terminals restart right at
  startup (it is the project you are opening); those of the other projects only when you open them.
- **Step zero cannot be verified here**: the restore with `--resume` uses T10a's outcomes (point 3);
  the extra check for sessions born in the TUI is in the T11 note of «Step zero (to be checked by
  hand)».
- No new dependency (neither npm nor cargo): window and screens with Tauri's API.

## Deviations from the T10b spec

- **Step zero, points 5 and 6, not verified** (round constraint): point 5 on **as the documentation
  says** (`THEME_VIA_SETTINGS = true`), point 6 **with the fallback** (`THEME_PLUGIN_DIR = false`, the
  plugin format in `theme.rs` deduced, not verified). Risk of point 5 at `true`: if the CLI refused
  `theme` in the `--settings` file, or stored it in `~/.claude`, the Claude terminal would suffer until
  the constant goes to `false` (or the «Claude uses the theme's colors» switch is turned off, which
  does the same without rebuilding).
- **The theme plugin (point 6) is written in the data folder** (`<data>/claude-theme/`), not in the
  bundle: for the same reason as `cortex-hook` (the resources are not there in `--no-bundle` nor in
  `cargo test`), and so it carries the current theme's accent colors. Never under `HOME`.
- **Black and white on dark themes**: the spec says black = ink, white = surface. That holds on light
  themes; on dark themes they are swapped (black is the darker of the two), otherwise the programs'
  «white» would coincide with the background and «black» would be light. Exempt from the contrast stays
  the one with the background's color.
- **Yellow, blue and cyan of the built-in themes** chosen in the code (`BUILT_IN_BASE`) on the CSS
  palette, which does not have those colors; for SacredSpace muted tones (red, green, yellow, blue,
  cyan), like the rest of the theme.
- **The `❯ ` fallback turns off at every send without new lines**, not only at the first: criterion 4
  asks for the first `UserPromptSubmit`, and that is the one that turns it off (the fallback does not
  turn back on).
- **Smoke with an unmounted xterm instance**: with a hidden window the renderer is not needed, and the
  parser, markers and decorations (which the smoke counts) are the same as the view's.
- **bash**: the integration goes through `--init-file`, which skips the login files; the script loads
  them itself (`/etc/profile`, then the first of `~/.bash_profile`, `~/.bash_login`, `~/.profile`). With
  a `DEBUG` trap already set by the user: no marks (it is not overwritten).
- **The HOME check in the Rust tests happens before closing the shell**: on exit, macOS's `/etc/zshrc`
  writes `.zsh_history` in HOME; that is not Cortex. The smoke does both checks, with its own `.zshrc`
  that turns `HISTFILE` off.
- **Release**: not rebuilt (like T10a); try it with the debug binary, command lines above.

## Deviations from the T10a spec

- **Step zero not verified with the real CLI** (round constraint): the six points are «to be checked»
  with the commands in «Step zero (to be checked by hand)». Outcomes in use: points 1, 2 and 3 **as the
  documentation** cited by the spec **says** (hooks via `--settings`, which add up to the user's;
  interactive `--resume` of a session born with `-p`), point 4 **with the fallback** («Restart with a
  summary»), points 5 and 6 not used (they belong to T10b). All of them are changed in
  `claude_session/compat.rs`. Risk of points 1–2 left at `true`: if `--settings` replaced the hooks
  instead of adding to them, in the Claude terminals opened by Cortex only your hooks would be off
  until the constant goes to `false`.
- **`continue_in_terminal` has more arguments** than the spec's signature: `projectId` (like every
  terminal command), `cols`/`rows` (the PTY starts with the real grid, like `open_terminal`) and
  `force?` (the busy-folder confirmation, §3 last point). Extra commands: `folder_check` (who holds the
  folder, whether it is a repository, how many files changed: it serves the confirmations before
  opening) and `chat_to_new_session`; extra event `agent-paused` (the «Paused … · Reopen» notice).
- **The turns file is read again at every tick of the pause timer** (at most every 2 s, only while a
  Claude terminal with hooks is alive, and only if it grew: `metadata().len()`), not with a file
  watcher. It is a Cortex file and its size is enough; the IPC stays without polling. With «never» the
  tick goes on only for permissions.
- **Short durations in tests**: `TerminalConfig.idle_minute` (what a settings «minute» is worth) and
  `limit_quiet` (the cap's 60 s) injectable, instead of settings in seconds in test builds.
- **Four hooks** in the `--settings` file (§1 names two, §2 adds `Notification` with `idle_prompt` and
  `permission_prompt`): one and the same file for capture and pause.
- **The terminal's files (`hooks/<id>.json`, `terminal-turns/<id>.jsonl`) are removed when a span
  closes**, after bringing the turns into the chat (the spec does not say so): so the data folder does
  not grow and a reopened span does not read old turns again. `cortex-hook` stays.
- **The permission Attention** uses the `terminalBell` kind (urgent, text «… asks for a permission»):
  no new kind in `attentions.json`, which stays in Swift's format.
- **Labels in sentence case** as T9's glossary wants: «Open in a new session», «Use a new session»
  (the spec writes «Session» capitalized).
- **Reopening a linked terminal** («Continue in terminal» a second time) reuses the chat's most recent
  stopped record instead of creating a new one: one terminal per chat in bar 2, a new span at every
  opening.
- **Custom** counts as an agent for pause and cap (as in T2 it counts for the lock): it is an agent in
  the PTY, and the cap exists precisely for those.
- Criterion 7 «a Swift-style fixture decodes» is proven twice: in Rust (`old_and_new_formats`,
  fixture `tests/fixtures/t10a/`) and with the real Swift stores (T8 smoke step 9).

## Deviations from the T9 spec

Second pass (§3, consistency):

- **Name of the item that opens the map: «Map»** (project and bot), not «Agents»: it is the child of
  the «Agents» tab and cannot repeat it. The tab stays «Agents» as in the glossary; «Map» is also the
  only breadcrumb under the tab (the way back), because every Agents page today sits one level under
  the Map: breadcrumbs do not repeat the page's name, which is in the `h1`.
- **File breadcrumbs**: they start from the project's folder (the project's name), which is the root
  of the tree, not a navigation level: no «files» repeating the tab.
- **`h1` of the bot's Settings** = the bot's name (before «Settings of X», which repeated the tab).
- **Default chat title**: on disk it stays `Nuova conversazione` (Swift format, not to be touched);
  the interface shows it as «New chat» (`chatTitle`), in bar 2 and in the Rename field too.
- **Sentence case outside navigation too**: the pane's small-caps headings (Steps, Changes, Waiting
  for you, the chat menu…) moved to sentence case for consistency; only the «Urgent» badge stays in
  uppercase.
- **Glossary, beyond the minimal table**: «Project/bot sections» (before «Section …») for bar 2's
  tablists, «Configured marketplaces», «Running: N» as the `aria-label` of the bar 1 item. The test
  compares the navigation items with the constants, the templates of the composed labels and the
  fixture data (names, titles); the map's cards («Agents», «Commands»…) are content `h2`s and stay
  outside the check (see `UI.md`).

First pass (tables, origin and place):

- **`@lezer/markdown`'s Table extension was already on**: `markdownLanguage` of
  `@codemirror/lang-markdown` includes GFM (tables included). Only the drawing was missing: now a block
  widget in a state field (a ViewPlugin cannot replace several lines). The cells go through the chat's
  parser (`chat/blocks.ts`), so chat and notes read tables the same way.
- **Left as raw text** (they are not a Markdown renderer, and so they stay): Attention, the preview of
  SOUL.md/MEMORY.md and SOUL versions, the pipeline's specification (`spec.md` in the page), messages
  written by the user in the chat. If one day they are rendered, `FinishedText` is used.
- **Tables in notes inside quotes or lists** stay lines of text in Live/Reading (the `>` prefix or the
  indent is on every line). **The chat is more tolerant than notes**: in the chat a table attached to
  a paragraph above (without a blank line) or with a different number of columns between header and
  alignment is still a table; in notes `@lezer/markdown` (strict GFM) decides and there it stays text.
  Cells with HTML show as text.
- **Tolerant parser**: the columns are the header's (short rows lengthened, long ones cut), a minimal
  alignment row is enough (`-|-`); a `---` without `|` stays a horizontal rule and `titolo | x` +
  `---` a paragraph.
- **`Location::Missing`** besides the spec's two values: an enabled plugin whose files are not there
  is neither local nor remote. **Smoke**: the `t9` mode instead of a chat with a live table (the table
  is tried in the note; the chat is covered by the vitest tests, finished and streaming).
- **Release**: built in `target/release-t9/` because the bundle in `target/release/` was open.
- The **memory** of a plugin agent (`memory: project`) is looked for in the project, as for the
  others; `memory: user` stays unread.

## Deviations from the T8 spec

- **Install not done** and **real data not touched** (Francesco's decision for this round): the spec
  asks for the install in `~/Applications` «with Francesco's ok»; here there are only the steps to
  approve (above, «Switching to the real data»). For the same reason the checklist is not «signed»: it
  is ready for signing, with the manual checks listed at the end of `PARITA.md`.
- **Parity not fully closed**: the wikilinks under the notes are missing (Swift lists and opens them);
  the MCP servers are in the Agents map instead of the Knowledge list. Said in `PARITA.md`.
- The «Write to real data» switch **does not turn on from the app**: only from the script (which redoes
  the backup and the verification every time). From the app it turns off (read-only at once, lock
  released). IPC commands `real_data_status` and `disable_real_data_writing`; sample
  `ipc-samples/real-data-status.json`.
- An extra command in the binary: `--verifica-dati <folder>` (JSON report, exit 0/1/2), used by the
  script with the bundle's binary; mode `CORTEX_SMOKE=riposo` for the RAM.
- Startup measured with a hidden window and up to the first paint in the DOM (not «from the click»): a
  real click in the Finder would open a window on Francesco's screen.
- Cold start: < 1 s in steady state (~285 ms), but the first start of a freshly built binary once
  reached 1.17 s (see the measurements). To try again after the install, at the first real start.

## Deviations from the T7 spec

- In a pipeline with `edit` steps every COMMAND gate first asks for a person's yes (the spec only says
  «passes if it exits 0»): without it, an agent with Edit/Write could get its own code run by
  rewriting the script. `start_run` takes `expectedHash` (the confirmed fingerprint).
- Extra commands: `validate_pipeline` (the proposal edited by hand is validated again before Accept)
  and `load_run` (a past run). `load_run` and `verify_notary` also take `projectId`/`pipelineId` (the
  run sits inside the pipeline's folder).
- Each step's handoffs are in `runs/<run>/consegne/<node>.md`, the COMMAND output in
  `runs/<run>/<gate>.log`.
- No positions in the file: the board computes columns (longest handoff path) and rows (near whoever
  delivers).
- The notary is always Cortex (no notary agent to configure): the log is there for every run.
- The notary's accepted/rejected «requests» are the gates' decisions, the closed questions and the
  challenges (`verdict` on the `cancello` entries).
- The run's worktree is a T2 Session (same review, Approve, Discard) instead of a separate worktree.
- The «Foundry» exists only as test data (`src-tauri/tests/fixtures/pipelines/fonderia/`), copied by
  the smokes into `/tmp`.

## Deviations from the T6 spec

- The Agents tab is a pane of the project (next to Chat, Terminal, Files) and of the bot; bar 2 ›
  Agents has the entry to the map at the top (counts and the first 6 agents), above T2's Running/
  Sessions/Terminals.
- `plugin_action` also takes `expectedHash` (optional) for the conflict check on `settings.json`; an
  extra command `probe_mcp` for the connection test (spec: «only on request»).
- There is no Update: the repo's plugins are already at the latest version, the remote ones need the
  network. Install/Remove act only on the project's `enabledPlugins`, no download.
- Beyond what the spec asks: MCP of Cursor, Qwen, Gemini and Codex; commands of Cursor, Qwen, Gemini;
  instructions `CLAUDE.local.md`, `.claude/CLAUDE.md`, `.cursorrules`; for bots also SOUL.md,
  MEMORY.md, `istruzioni/`. «Used by» also looks at Sessions and other agents.
- The finished runs of T3's registry are in memory (the last 200): after a restart the Recent runs
  come only from Sessions and the bots' log.

## Deviations from the T5 spec

- Defaults confirmed by Francesco: memory «proposes and I approve», bots in `<data>/bots/<slug>/`.
- Run log in `registro/<day>-<runId>.md` (Markdown readable from the Files tab) instead of
  `runs/<id>.log`; schedules inside `triggers.schedules` of `bot.json`; global «Pause bots» in
  `bots/impostazioni.json`; per-project queue in `project-settings.json`.
- `cortex_handoff` stricter than the spec (which has `allowedHandoffTo: ["*"]` without other limits):
  no tasks to bots with wider permissions or with more projects, nor on projects not enabled for the
  one handing them over. «Pause bots» also stops tasks and outcomes (the spec says the schedules).
- An extra tool `cortex_merge_session` (for «Approve for me»: the merge of a Session launched by the
  bot), with an informational Attention on the merge done.
- `cortex_read_chat` and `cortex_read_session_diff` only on enabled projects; `--add-dir` only for
  the enabled projects.
- Chats with the bot do not go through the per-project budget and queue (they are yours, on screen),
  but a bot does one turn at a time: writing to it while it works gives «already working, try again
  when it has finished».
- A proposal without a tool (`cortex_propose` in words) that is approved is only recorded: the bot
  sees it in the state summary at the next run.
- Extra Attention: `botFailed` (run failed, budget exhausted, platform to check) and the `quiet` field
  for «Disturb: only urgent / digest». There is no real daily digest yet: quiet Attention sits in «Not
  disturbing».
- Compacting MEMORY.md: an Attention with Open (the file is shortened by hand); no automatic
  compaction.
- A terminal opened by the bot (`cortex_open_terminal`) has no view attached: it appears in the
  project's list and opens with Reopen.
- Wake from sleep without system APIs: timers of at most 15 minutes and a wake-up when the window
  comes back to the front. Daylight saving time tried only with fixed time zones (no `chrono-tz`): a
  deadline in an hour that does not exist moves to the first valid hour after.
- «Describe it in words» prepares the draft with simple rules (keywords → symbol, group, starting
  SOUL), without calling a model: no network nor `claude` from the app for a draft.
- The T0–T4 smokes stay green; with `CORTEX_SMOKE` other than `bot` the bot scheduler does not start
  (since T20c: other than `bot-schedule`).

## Deviations from the T4 spec

- Extra commands: `file_status` (is it there? what fingerprint does it have? to decide between reload
  and conflict without reading the whole file again), `smoke_files_*` (debug only). `write_note` also
  receives `format` (encoding, BOM, line endings to keep) and returns `WriteOutcome { status: saved |
  unchanged | conflict | missing, hash, mtime, encoding, bom }`. `create_note` also receives `title`
  and `body`: the templates are in the WebView (`themes/templates.ts`, as the spec asks), Rust receives
  the text; `templateId` stays in the signature but Rust does not need it. `quick_open` has an optional
  `limit`. `rename_path` receives the new name (the extension stays) and returns the new path.
- `files-changed` event with `moved` (open notes followed outside Cortex) and `rescan` besides
  `paths`.
- **@file**: the Swift app does not have it; the chosen file enters the message as a relative path in
  backticks (`` `note/idee.md` ``), as the prompt asks. Backticked paths in the answers that are
  project files become buttons that open the file next to the chat.
- The Files tab is both in the pane (Chat · Terminal · **Files**) and in bar 2 (compact tree): a click
  in bar 2 opens the file in the pane.
- Code: light highlighting with regular expressions (comments, strings, numbers, keywords), only on
  the visible lines, without per-language grammars: fewer dependencies for a view that does not edit.
  Images: no preview in v1 («binary file»), as for other binaries.
- A renamed or moved note follows the new path with its text (unsaved too), but the editor is
  recreated: undo/redo start over from there.
- Recent files and open folders are in memory (per session), not on disk.
- **Exit** (⌘Q or closing the window, only with the folder writable and outside the smokes): Rust holds
  the close, emits `flush-files`, the WebView saves the modified notes (`flushAll`) and, for those that
  cannot be saved (conflict, file gone, error), writes a recovery copy «Name (copy).md» next to the
  note or in the project's root, like Swift's `NoteDocument.close`; then `files_flushed` and it closes
  (at most 2 s of waiting). Switching note, instead, a note that cannot be saved stays in memory with
  its banner (Swift writes the copy at once); the recovery copy is written in UTF-8 (Swift in the
  note's encoding). Not verified live with ⌘Q (the smoke exits without passing here): proven by the
  `flushAll` tests and by the code.
- First frame measured in the test WebView with a hidden window (`CORTEX_SMOKE=files`); the vitest
  bench measures CodeMirror's state and mount in jsdom (without layout).

## Deviations from the T3 spec

- Extra commands: `set_focus` (what is on screen: without it, Rust does not know whether a terminal or
  a chat is in front of the user), `list_themes` (list again after an import), `smoke_attention_file`
  and `smoke_attention_report` (debug only). A project's theme stays `set_project_theme` (T1).
- `get_app_settings`/`set_app_settings` gather all the sections in a `FullSettings`; the terminal goes
  through there too (besides T2's `set_terminal_settings`). WebGL stays in `tauri-settings.json`.
- Automatic archiving of chats is Tauri-only (`chatAutoArchiveDays`): Swift does not have it.
- Urgent: `chatFailed` and `sessionFailed`. Bell, silence, denied permission and Session ready are
  not (they wait, they are not failures). Session ready has only Open: it closes by approving or
  discarding.
- «Open» takes you to the source without resolving: coming back on screen (terminal, chat) or the
  decision (Session) resolves it; «Seen» always resolves.
- Grouping by bot (from T5 with the bots' names); `pipelineGate` and `Starter` `agent` are ready but
  no source creates them yet (T7).
- The custom theme is translated into Cortex's CSS variables: typography per style (`title`, `h1`…)
  and spacing are not applied one by one, only the font family and the radii.

## Deviations from the T2 spec

- `open_terminal` also receives `cols`, `rows` (the view's real grid: the program starts already at
  the right size, as Claude's renderer wants) and `force` (lock confirmation); it returns the whole
  `TerminalInfo`. `reopen_terminal` receives the same arguments and a new Channel.
- Extra commands: `terminal_settings`/`set_terminal_settings` (Settings › Terminal),
  `attach_session_log` (reopen a Session's pane), `stop_session` («Stop the agent»),
  `smoke_terminal_report`/`smoke_session_report` (debug only). Extra event `terminals-changed`.
- `TERM_PROGRAM=Cortex` as the spec asks (Swift does not set it).
- The slug does not transliterate non-Latin scripts (Swift uses `applyingTransform(.toLatin)`): a title
  in Cyrillic or Chinese gives `sessione` (the same fallback as Swift for an empty slug).
- `ByteRoundTripTests` is not ported: it tests SwiftTerm's bytes, which is not here; its equivalent is
  `pty_4_byte_character_split_between_two_reads`.
- The pane's initial tab (Chat) cannot be changed yet: the setting comes with the complete Settings.
- Terminal and Claude renderers saved in `tauri-settings.json` (the Swift app does not have them: they
  come from the spec, §T2 and bot §12.5).

## Deviations from the T1 spec

- Extra commands: `retry_turn` (the errors' «Retry» action), `continue_waiting` («Wait»),
  `dismiss_notice` (persisted «Later»), `notice_suggestions` (the proposed rule, computed in Rust like
  Swift), `list_workspaces` (the footer menu), `smoke_chat_report` (debug only).
- `allow_denied` also receives `noticeId` (which notice), `confirmMainFolderWrite` and a
  `PermissionGrant` (`rule` / `projectServers` / `editMode`) instead of `PermissionRule`; it returns
  the id of the relaunched turn or `null`.
- `ChatEvent`: `TurnStarted` also has `chatId`, `lockOwner`, `userMessageId`; `TextDelta` has
  `replace` (the complete block replaces the deltas); `ToolStarted`/`ToolFinished`/`PermissionDenied`/
  `Failed` have `messageId` (the message they belong to); `PermissionDenied` carries the whole notice
  (`notice`); `Stalled { seconds }`.
- Extra event `readonly-changed`; `BootInfo.smokeMode`; `FailureKind` beyond Swift: `malformedOutput`,
  `network` (with its own suggestion).
- Watcher in `watcher.rs` (not inside `projects.rs`), write gate in `gate.rs`.
- At first paint the root does not yet have the theme's attributes (`:root`'s light applies): for an
  instant, with the dark theme, a flash shows.
