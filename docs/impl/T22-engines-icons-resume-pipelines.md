# T22: Codex and Qwen bots, area icons, reopen where I was, pipeline states (I16–I21)

*Implementation spec, rev. 1, 8 Dec 2026. Common rules: `00-regole-comuni.md` (English; user-facing name «Area»,
identifiers stay `project`). Source: `docs/improvements.md` I16–I21 (read them first: they hold the current
state found in the code); Francesco's six requests of 8 Dec 2026, plus I22 (attachments, same day). Excluded: T16b (on hold).*

Six rounds, in order: **T22a** Codex bot adapter, **T22b** Qwen Code bot adapter, **T22c** area icons, **T22d**
reopen where I was, **T22e** pipeline states, zoom and agent popup, **T22f** attachments in chats. Each round: one
commit, the standard verification, all existing smokes green, its own smoke (`/tmp` only). I21 (install) is a PM
step, §7.

## 0. Decisions

Item numbers are stable (other docs cite «§0.1», «§0 item 2»).

**Confirmed**

- **2. Model: the local Ollama one** (`DEFAULT_LOCAL_MODEL`, `OLLAMA_BASE_URL` in `agents/provider.rs`), no cloud
  account, no API key (`"local"` where a value is needed), for both Qwen Code and Codex. *Confirmed by Francesco,
  8 Dec 2026.*

**To confirm with Francesco (defaults, changeable)**

- **1. Codex and Qwen run bots only, not chats.** Chats stay Claude-only (I19 «active» = choosable and running
  as a bot platform).
- **3. Area icons in a Tauri-only file** `<data>/tauri-areas.json`, images in `<data>/area-icons/`;
  `projects.json` unchanged (Swift format). Unset = the initials tile of today.
- **4. States model:** states are optional and declared in `pipeline.json`; without them the view derives
  implicit ones; transitions are recorded in the notary as a new optional field. Validation only warns.
- **5. Reopen where I was:** the round starts with an audit of every place and view (§4) and the smoke compares
  the whole saved state; there is no single case to reproduce (Francesco, 8 Dec 2026).
- **6. Attachments (T22f) live with the chat:** copied, never moved, into the chat's folder; area chats reach
  them with `--add-dir`; a path in the message, no image flag unless verified.

## 1. T22a · Codex bot adapter (I16)

1. **Engine adapter.** A small trait next to the Claude runner (`bots/runner.rs`, e.g. `bots/engine.rs`) with
   one implementation per platform: build the argv (prompt, model, working folder, read-only turn), parse the
   CLI's output stream into the **same turn events** the Claude path emits today (text, tool call, tool
   result, final, error), extract the session id for resume, attach the per-turn `cortex` MCP server (only that
   server, like `--strict-mcp-config`), map permission denials to the existing structured denials. Claude
   becomes the first implementation with byte-identical argv (its tests unchanged).
2. **No CLI flag is assumed.** Read `codex --help`, `codex exec --help` (and `codex exec resume --help`, `codex
   mcp --help` if they exist) and the config docs shipped with the installed CLI. Write into `tauri/README.md`
   (new subsection «Engines» under «Platforms»): the CLI version, every flag and config key the adapter uses,
   where each was read. The flags already in `AgentProvider::defaults(Codex)` are not trusted until read there.
3. **Fake CLI.** `CORTEX_CODEX_BIN` points at a fake Codex in the tests and smokes; it accepts **exactly** the
   flags documented in the README (an unknown flag exits 2 with a message), emits fixture event streams
   (`FAKE_CODEX_SCENARIO`), logs argv and the MCP config it received (`FAKE_CODEX_LOG`), and can call a
   `cortex_*` tool through the attached server.
4. **Probe.** `tauri/scripts/probe-engines.sh [codex|qwen]`: the **only** place a real engine CLI runs, started
   by hand, never from tests or smokes. If the CLI is not on PATH, report `missing` and change nothing.
   Otherwise: a fresh `/tmp` working folder, a fake `HOME` (and the CLI's own home variable, if its docs name
   one) under `/tmp`, so no user config is read or written; a **read-only** turn with the local model, whose
   prompt only asks to call one `cortex_*` probe tool and answer one word. It records in
   `tauri/engines-probe.json`: CLI version, date, and per capability `yes | no | unknown` with the evidence
   (exit code, a parsed event). A check that fails because of the fake setup is `unknown`, not `no`. Never a
   cloud model, never a key, never a real area.
5. **Capability table.** `capability(Provider::Codex)` moves a field to `Yes` only when the probe confirmed it;
   unconfirmed fields stay `ToVerify`, and the modes that depend on them stay disabled (`Capability::supports`
   and `clamp` unchanged). `runs = true` only when `headless`, `stream_json` (parsed output) and `mcp_per_turn`
   are all confirmed. `note` says what is still missing. If the CLI is missing, the table does not change and the
   README says so.
6. **Bot creation.** The «+ New bot» sheet and the bot settings let you pick Codex when `runs`; model field
   prefilled with the local model; Seed (`seed.rs`) accepts it as today.

**Acceptance (T22a).** Rust tests: argv building (new turn, resume, read-only, MCP attach) against the flags in
the README; event parsing from fixture streams (text, tool call, final, error, truncated line); session id and
resume; denial mapping; Claude argv unchanged. Smoke `scripts/smoke-t22a.sh` (`CORTEX_SMOKE=bot-codex`, fake
Codex): one scheduled turn and one chat turn of a Codex bot, a `cortex_*` tool called, the log recorded, report
`{"smoke":"ok","turns":2,"cortexCalls":N}` with N ≥ 1. The probe report from the real CLI if installed (or `missing`),
committed with the round.

## 2. T22b · Qwen Code bot adapter (I19)

Same contract and rules as T22a, reusing the trait: the Qwen CLI (`qwen --help` and the docs shipped with it),
`CORTEX_QWEN_BIN` / `FAKE_QWEN_*`, the local model through `OPENAI_BASE_URL` = Ollama and `OPENAI_API_KEY=local`
(as the agent default). `read_only_turn` is also `ToVerify` for Qwen: confirm it with the probe or leave it, and
the modes depending on it disabled. README «Engines» gets the Qwen version and flags.

**Acceptance (T22b).** As T22a with Qwen; smoke `scripts/smoke-t22b.sh` (`CORTEX_SMOKE=bot-qwen`); the T22a
smoke stays green.

## 3. T22c · Area icons (I17)

1. **Kinds.** `emoji` (one grapheme), `lucide` (a name from a curated set of ~60 icons listed in one module,
   not the whole library), `image` (png or jpg ≤ 1 MB, resized to 128 px in Rust, stored as
   `<data>/area-icons/<UUID>.png`; no SVG, no remote URL).
2. **Storage.** New Tauri-only file `<data>/tauri-areas.json`:
   `{ "version": 1, "icons": { "<UUID>": { "kind": "emoji" | "lucide" | "image", "value": "…" } } }`
   (`value`: the emoji, the lucide name, or the file name). Atomic write, sorted keys, unknown keys kept on
   rewrite, a corrupt file set aside with a backup (common rules). `projects.json` stays byte-identical. Removing an
   area removes its entry and image at the next write. Read-only data folder: icons shown, not editable.
3. **Default.** Unset = today's look: the square tile with the initials (`Rail.tsx`), the missing-folder mark
   unchanged on top of any icon.
4. **Setting it.** Area context menu «Change icon…» and the area settings open a picker (tabs Emoji · Icons ·
   Image, search, keyboard reachable); «Remove icon» goes back to the default.
5. **Where it shows.** Every place that names an area with a mark: sidebar 1, the area header, the quick
   switcher, Attention, Running. One component (`AreaMark`) used everywhere.

**Acceptance (T22c).** Vitest: picker (each kind, search, keyboard), persistence through the IPC, removal,
fallback to the initials when the image file is gone, `AreaMark` used in the five places. Rust: atomic write,
unknown keys kept, corrupt file → backup and defaults, image too large or not png/jpg refused, resize to 128 px,
`projects.json` untouched. Smoke `scripts/smoke-t22c.sh` (`CORTEX_SMOKE=area-icons`): sets one icon of each kind,
relaunches, checks them in the five places, removes one.

## 4. T22d · Reopen where I was (I18)

Francesco could not name a specific case (8 Dec 2026): the audit must cover every place and view, and the smoke
must compare the whole saved state, not a sample.

1. **Audit first**, written into `tauri/README.md` (a table): for every place and view (those added after T11
   and the T11 ones), saved? restored? which test proves it? At least: typed tabs including Ask, MCP, memory and
   history tabs; the split layout and the focused pane; Knowledge sidebar group expansion and
   scroll-to-selection; the Agents pane location including the open pipeline, run and node (`useAgentic`); the
   Settings pane and its section; sidebar 2 width; the last area, bot or page (`location`); the open chat and
   its scroll-to-bottom; the selected terminal and Session; the pane each area/bot had; the quick switcher's
   recents; whether the app reopens on the same area after a crash (is the state written before quit or only
   batched, and what a crash between two batched writes loses).
2. **Fix every gap** inside `tauri-state.json` (`app_state.rs`, `state/resume.ts`): new **optional** keys only,
   older files still read, a newer build's unknown keys kept. Each restored reference is checked and falls back
   one level as in T11's table.
3. **T11's rules stay.** Restoring starts no process; terminals come back paused (the «Reopen the terminals that
   were live» setting unchanged); chats reopen on the same conversation; writes stay batched.

**Acceptance (T22d).** One vitest per gap that fails without the fix; Rust round trip of the new keys and of a
T11-era file. Smoke `scripts/smoke-t22d.sh` (`CORTEX_SMOKE=resume-all`): sets a rich state (split layout with
an Ask and an MCP tab, focused right pane, expanded groups, a pipeline run and node open in Agents, Settings
section, sidebar width, an open chat scrolled to the bottom, a selected terminal and Session, a different pane
per area/bot, quick switcher recents, a bot as last place), quits, relaunches with the same `/tmp` data and
compares the **whole** saved state (every key of `tauri-state.json` and of the restored UI, not a sample) field
by field; a second pass kills its own instance (never another) after the last batched write lands and checks it reopens on
the same area. Report `{"smoke":"ok","mismatches":0,"processesStarted":0}`. The T11 smoke stays green.

## 5. T22e · Pipeline view: states, zoom, agent popup (I20)

1. **States in the model.** `pipeline.json` gets optional `states: [{ id, label, description? }]` and, per node,
   optional `from` / `to` (state ids); a gate may also have `onReject`. Validation (`pipeline/model.rs`): unknown
   ids and unreachable states are **warnings**, never blocking; older pipelines load and save byte-identical.
   Without `states` the view derives implicit states: «Start», «after <node>» for each node, «Done».
2. **States in the run.** The run records state transitions in the notary entries as a new optional field
   (`state: { from, to }`), added to the hashed `Body` with `skip_serializing_if`, so the hashes of old entries
   are unchanged (test: an old notary verifies; a new entry with a state verifies; tampering the state breaks it).
3. **The view.** The board gets a toggle «Agents · States» (remembered per pipeline). The States view is a state
   diagram: states as nodes, agents and gates as labelled transitions, the current state of the selected run
   highlighted, and a state history (when, which agent, outcome) next to the timeline. «Read with AI»
   (`pipeline/infer.rs`) also proposes states: still a proposal, existing ids unchanged.
4. **Zoom and pan.** On both views: wheel/pinch to zoom around the pointer, drag on the background to pan,
   buttons − / % / + / «Fit», ⌘+ ⌘− ⌘0 when the board has focus, limits 25 %–400 %. Zoom level remembered per
   pipeline in `tauri-state.json` (optional key). Text stays crisp: today the board is HTML buttons over an
   SVG edge layer (`Board` in `PipelinePane.tsx`); scale that DOM/SVG layer with a transform (vector,
   re-rasterised), never a bitmap or canvas snapshot.
5. **Agent popup.** Clicking an agent node (or Enter on it) opens a popover anchored to the node: Esc and click
   outside close it, focus is trapped and returns to the node. Content: name, description, platform and model,
   permission mode, tools, MCP servers, source file or bot (with «Open»), role in this pipeline (input and output
   states, gates it feeds) and, for the selected run, its state, timings and last notary entries. The side
   `Inspector` stays for gates and behind «More details».

**Acceptance (T22e).** Vitest: implicit state derivation, validation warnings, the toggle, zoom limits,
shortcuts and Fit, popover open/close/focus, its content from a fixture agent and from a bot. Rust: model with
and without states (old pipelines unchanged on save), notary with states (old chains verify). Smoke
`scripts/smoke-t22e.sh` (`CORTEX_SMOKE=pipeline-states`) on the «Fonderia» fixture
(`src-tauri/tests/fixtures/pipelines/fonderia/`) extended with states: runs to the first HITL gate with fake
agents, checks the highlighted state and the history, zooms to 200 % and Fit, opens and closes the popover.

## 6. T22f · Attachments in chats (I22)

**Today** (read in the code): the composer takes text and `@file` mentions only. Area chat turns
(`chat/runner.rs` `arguments`) have `Read` in every mode (`ChatMode::tools`), run in the area folder or a Session's
worktree, and get **no** `--add-dir`. Bot turns (`bots/runner.rs`) have `Read Glob Grep` (`BOT_TOOLS`) in every
mode, run in `bots/<slug>/` and already pass `--add-dir` for each enabled area. Ask turns have `--tools ""`.
Chats are archived, never deleted; a deleted bot's folder goes to the Trash (`BotStore::delete`, `trash_dir`).

1. **Where.** 📎 button, drag and drop on the chat pane, and ⌘V (a screenshot or a copied file) in the composer of
   area chats and bot chats. Not in Ask. Tauri's window drop event gives paths; a pasted image arrives as bytes
   and is saved as `pasted-<yyyyMMdd-HHmmss>.png`; a paste with neither path nor bytes shows «Drag the file
   instead». Pending attachments show as chips above the field (remove ×) until Send.
2. **Copy.** Rust copies (never moves) into the chat's folder: bot chat → `<data>/bots/<slug>/attachments/<chatId>/`
   (inside the bot's working folder, so `Read` reaches it); area chat → `<data>/attachments/<chatId>/`. Names
   sanitised (path separators, control characters and leading dots removed, ≤ 120 bytes), collisions suffixed
   `name 2.ext`; ≤ 20 MB per file, ≤ 10 files per message; a symlink, folder or unreadable source refused with an
   English reason. Atomic write (temporary file + rename). `attachments/` is not indexed by search and not listed
   as a bot memory.
3. **Reaching it.** A bot turn needs nothing more. An area chat turn adds `--add-dir <data>/attachments/<chatId>`
   only when the chat has attachments: the same flag bot turns already pass, so no new flag. Edit and Write stay
   denied there (`Edit(<that dir>/**)`, `Write(<that dir>/**)` in `--disallowedTools`).
4. **Message form** (fixed, in `tauri/README.md`): the prompt sent is the user's text, a blank line, then
   ```
   Attached files (read them with the Read tool):
   - <absolute path> (<mime>, <size in KB or MB>)
   ```
   The chat file stores the user's text unchanged plus a new optional key on the message,
   `attachments: [{ "name", "path" (relative to the data folder), "size", "mime" }]` (Swift ignores it); the block
   is rebuilt from it at send time. No image flag is assumed (same rule as T22a): if `claude --help` (or Codex/Qwen
   after T22a/b) shows a verified image flag the round may use it and document it; otherwise the path form.
5. **Where Read is not allowed** the 📎 button, drop and paste are disabled with a tooltip saying why: Ask («Ask
   reads only the area's knowledge»), a bot whose engine has no verified file read (Codex/Qwen until T22a/b
   confirm it), a read-only data folder («The data folder is read-only»).
6. **Transcript.** Images: a thumbnail from the local copy (bytes through an `invoke`, or the asset protocol if
   already enabled in `tauri.conf.json`; never network). Other files: icon, name and size. Click opens it in Cortex
   (image in a read-only viewer, text/Markdown as a read-only item via `ItemView`), context menu «Show in Finder».
   A missing file shows «File no longer available».
7. **Lifetime.** Attachments survive restart and archiving. Chats are never deleted today: the folder goes only
   with its chat, i.e. with the bot (its folder to the Trash) or with a future chat delete, which must move the
   folder to `trash_dir` the same way.

**Acceptance (T22f).** Vitest: 📎 picks files, drop and paste add chips, limits (11th file, 21 MB) refused with a
message, disabled state and tooltip in Ask and on a read-only folder, transcript renders thumbnail / name and size
/ missing file. Rust: copy is byte-identical and leaves the source, sanitising and collisions, limits, symlink and
folder refused, message form, area chat argv gains `--add-dir` only with attachments (argv byte-identical without),
the optional key round-trips and an old chat file reads. Smoke `scripts/smoke-t22f.sh`
(`CORTEX_SMOKE=chat-attachments`): a new fake Claude scenario logs the prompt and «reads» each listed path (SHA-256);
one image and one PDF in an area chat and in a bot chat; relaunch keeps the thumbnails. Report
`{"smoke":"ok","pathsArrived":4,"identical":4,"afterRestart":true}`.

## 7. After the rounds (PM, not Claude)

1. Re-run every smoke, one at a time.
2. Release build without opening it: `env -u CORTEX_DATA_DIR npx tauri build --bundles app`.
3. Re-run the engine probes if the CLIs are installed; report the capability table.
4. **I21:** reinstall after the Release build, with Francesco's OK at that moment and every Cortex Tauri
   instance closed (checked with `ps`, never signalled): move the installed `~/Applications/Cortex Tauri.app` to
   the Trash, then
   `ditto "tauri/src-tauri/target/release/bundle/macos/Cortex Tauri.app" ~/Applications/"Cortex Tauri.app"`.
   Never overwrite a running bundle. (The Swift `~/Applications/Cortex.app` was moved to the Trash on
   Francesco's request; the data folder and the Swift sources in the repo stay.)

## Out of scope

- Codex and Qwen as **chat** engines (chats stay Claude-only).
- Cloud accounts and API keys for any engine.
- A free pipeline editor (drag and drop): the board still lays nodes out automatically.
- Attachments in Ask, and attachments sent to any engine as anything other than a path (unless a verified flag).
