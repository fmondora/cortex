# T18: Knowledge section, MCP registry, search and Ask

*Implementation spec, rev. 1, 7 Dec 2026. Common rules: `00-regole-comuni.md` (English; the user-facing
name is «Area», identifiers stay `project`). Source: `docs/improvements.md` I13 steps 1–4, go-ahead from
Francesco on 7 Dec 2026. Steps 5 (Cortex brain) and 6 (share knowledge) are **not** part of T18.*

Four rounds, in order, each with its own commit, verification and smoke: **T18a** Knowledge section,
**T18b** MCP registry and agent MCP scope, **T18c** unified local search, **T18d** Ask and `cortex_search` /
`cortex_read`. Each round builds on the previous one; design so the next ones fit, do not implement them early.

## 0. Principles (from I13, binding for all four rounds)

- Cortex reads its sources **natively** and indexes them; it does not route its own filesystem through an
  MCP server. MCP is how Cortex *exposes* knowledge to agents (its own `cortex_*` server) and how external
  services come in.
- External MCP servers are **live sources**: listed and queryable on request, never copied into the index.
- One MCP registry: an MCP is configured once and attached to areas; bots and Sessions pick from it.
- Every source has permissions (which areas, which agents, read-only or not).
- **Zero migration of existing data formats**: new files are additive and rebuildable where possible; on-disk
  keys and files are not renamed. Francesco's real data (LIVE, write access on) must keep working on the
  first start of the new build with no manual step. Tests and smokes use `/tmp` data and fake HOME only.
- **R-1 stays an owner decision**: bots keep their `Read Glob Grep` tools. T18d *adds* `cortex_search` /
  `cortex_read`; it does not remove anything.

## 1. Starting state (checked at 7ae587d; verify, do not re-investigate from scratch)

- Pane tabs: `tauri/src/state/work.ts` (`Pane` includes `files`), `tauri/src/ui/labels.ts`
  (`TAB_ORDER`, `PROJECT_PANE_TABS`, `BOT_PANE_TABS`, `SIDEBAR_TABS`), `tauri/src/shell/MainPane.tsx`,
  `Sidebar2.tsx`. Files pane with T16a tabs: `tauri/src/files/` (`FilesPane.tsx`, `NoteTabs.tsx`,
  `FileTree.tsx`, `NoteEditor.tsx`, `QuickOpen.tsx`), `tauri/src/state/files.ts`; restore in
  `src-tauri/src/app_state.rs` (`tabs`, `file`), setting `notesView` (saved, unused since T16a).
- Rust files service: `src-tauri/src/files/` (scanner reads titles and tags; watcher; `doc.rs`).
- MCP today:
  - Area MCP servers are **read from repo files** by the agentic map (`src-tauri/src/agentic/scan.rs`:
    `.mcp.json`, `.cursor/mcp.json`, `.qwen/settings.json`, `.gemini/settings.json`, `.codex/config.toml`;
    status «not probed») and probed only on explicit request (`agentic/mcp_probe.rs`, stdio only, no
    network, process group, stderr hidden). Plugins can bundle MCP servers (`agentic/plugins.rs`).
  - Chats can load the area's MCP servers on request (`chat/permissions.rs`, `chat/runner.rs` `known_mcp`,
    the «Area MCP servers» grant in `tauri/src/chat/Messages.tsx`); T14 R-6: MCP access counts as writing
    for bots (proposal in «Accept edits» / «Approve for me»).
  - Bots run with **only** Cortex's own server: `--mcp-config <turn server> --strict-mcp-config`, tools
    `Read Glob Grep` + `mcp__cortex` (`src-tauri/src/bots/runner.rs`, `bots/mcp.rs`). There is **no
    per-bot external MCP config today**: «existing setups keep working» means bots keep exactly their current
    tool set unless Francesco grants more, and chats that load the area's `.mcp.json` keep doing so.
- Bot memories: `<data>/bots/<slug>/SOUL.md`, `MEMORY.md`, `istruzioni/*.md`, `registro/*.md`
  (`bots/store.rs`). Chat history: area chats (`chat/store.rs`) and bot chats (`bots/<slug>/chats/`).
  Sessions: `sessions/store.rs` (`sessions.json` v2, logs, diff).
- Checks: Italian detector (`src/ui/italian.ts`), «no visible Project» (`src/ui/areaWords.ts`,
  `smoke-t17.sh`), `scripts/check-english.sh`, licenses (`scripts/bot/licenses.js` on bot branches; the PM
  verification runs a license check too).
- `scripts/check-english.mjs` has a temporary allowlist entry for «Areas iniziamo con areas» (T17): the spec
  now carries the translation, so T18a removes that entry.

## 2. T18a · Knowledge section (read-only sources)

1. The pane/sidebar tab «Files» becomes **«Knowledge»** (label only; the persisted pane id stays `files`, so
   `tauri-state.json` keeps working). Navigation never shows «Files» as a section name again.
2. Per area, the Knowledge view shows four **source groups** in its left column, each collapsible, with counts:
   - **Notes & files**: today's Files content with the T16a tabs. Default view: notes by title (scanner
     titles) plus other files; the **folder tree is an optional view** (toggle «Notes | Folders», stored in the
     existing `notesView` setting). Notes stay editable exactly as today.
   - **MCP servers**: the area's servers as the agentic map reads them (name, transport, source file), status
     «not probed», «Test connection» on explicit request (reuse `mcp_probe.rs` and its confirmation). In T18a
     this group is a read-only list; T18b adds the registry.
   - **Bot memories**: for each bot enabled in this area, `SOUL.md`, `MEMORY.md` and instructions, opened
     **read-only** in a tab (editing stays in the bot's own pages and proposals).
   - **Session & chat history**: the area's chats and Sessions (title, date, status), opened **read-only**
     in a tab as a transcript / Session summary (prompt, status, diff stat), with a link to the live chat or
     Session.
3. Non-note sources are **read-only**: no editor, no save path, no write through `WriteGate` for them. A clear
   read-only badge per tab.
4. Tabs: T16a tabs keep working for notes; read-only items open in the same tab strip (the tab knows its
   kind: `note | file | memory | chat | session | mcp`; full typed tabs and split are T19a, keep the model
   ready for it). Restore keeps notes as today; read-only tabs may be restored or dropped (document which).
5. Bots: a bot's Knowledge tab shows its own folder (as Files did) plus its memories group.
6. Performance stays as T4/T16a (first frame of a 2 MB note < 100 ms, tab switch < 100 ms).
7. Remove the T17 allowlist entry «Areas iniziamo con areas» from `scripts/check-english.mjs`.

Acceptance (T18a):
1. «Files» is gone from the navigation; «Knowledge» shows the four source groups for each area (vitest).
2. Notes & files works as before (all T4/T16a tests green), folder tree toggle remembered (vitest).
3. Memories, chats and Sessions open read-only in tabs; no write call is possible for them (vitest + Rust).
4. MCP group lists the area's servers from the fixture `.mcp.json`; Test connection only on request, with the
   fake server (Rust + vitest).
5. English strings in `labels.ts`; Italian detector, «no visible Project» check and `check-english.sh` green.
6. Smoke `tauri/scripts/smoke-t18a.sh`, `CORTEX_SMOKE=knowledge-sources` (`/tmp` data, fake HOME, an area
   with notes, a `.mcp.json` pointing at a fake MCP server script in `/tmp`, a bot with SOUL/MEMORY, a chat
   and a Session): prints `{"smoke":"ok","groups":4,"notes":<n>,"mcp":<n>,"memories":<n>,"history":<n>,
   "readOnlyTabs":true}` and exits 0 under 60 s; outside check: no file in the fixture changed.

## 3. T18b · MCP registry and agent MCP scope

1. **Registry** (`<data>/mcp-registry.json`, new, additive): entries `{id, name, transport: "stdio"|"http",
   command, args[], url, env: {KEY: value | {secretRef}}, areas: [projectId], source: "added"|"repo"|"plugin",
   readOnlyTools?: [...] }`. «Add MCP» sheet in Knowledge › MCP servers: command or URL, args, env rows (each
   value can be marked **secret**), areas to attach. Edit, remove, attach/detach areas.
2. **Secrets in the macOS Keychain** (generic password, service `dev.mondora.cortex.mcp`, account
   `<entryId>/<KEY>`), never in JSON, never in logs, never in UI after saving (masked, «Replace» only), never
   passed on a command line (only via the child's environment). A `SecretStore` trait with:
   - `KeychainStore` (production; a permissive crate such as `security-framework` or `keyring`, or the system
     `security` tool, justified in the README);
   - `MemoryStore` / `FileStore` for tests and smokes, selected by an env variable that only test builds and
     smokes set (e.g. `CORTEX_SECRET_BACKEND=file:/tmp/...`, refused outside `/tmp`).
   **Tests and smokes never touch the user's keychain** (no `security add-generic-password` on the login
   keychain, no reading existing items). A grep-style test asserts no secret value appears in any file under
   the data dir or in logs after a smoke.
3. **Test connection** (explicit, confirmed): stdio as in `mcp_probe.rs` with the entry's env (secrets from
   the store); HTTP only if Francesco presses it and only to the configured URL (tests use a local fake HTTP
   MCP on 127.0.0.1 or skip HTTP probing; no external network in tests). Shows tools and their
   `readOnlyHint`.
4. **Repo MCPs** (the area's `.mcp.json` etc.) appear in the registry as `source: "repo"`, read-only
   (edited in their file), attached to their area. No copy of their env values into the registry; secrets in
   repo files stay where Francesco put them.
5. **Agent MCP scope** (Agents view, bot settings, Session start):
   - *Own MCPs*: bundled by the agent (a plugin/marketplace agent's manifest MCPs, `source: "plugin"`),
     shown with «approved at install» state, authentication if required (secrets in Keychain), switch off.
   - *Granted MCPs*: registry entries of the agent's areas, one toggle each, plus «read-only» (only tools
     with `readOnlyHint: true` are allowed, via `--allowedTools mcp__<server>__<tool>`).
   - **Default policy** (Settings): agents Francesco creates get all MCPs of their areas; marketplace agents
     get only their own until granted. The setting changes the default for new grants, never silently
     widens an existing agent.
   - Bot turns: the per-turn `--mcp-config` includes the cortex server **plus** the granted/own enabled
     servers (still `--strict-mcp-config`); T14 R-6 still applies (MCP access counts as writing for
     proposals). Sessions: the agent gets the area's granted MCPs per the same toggles (for Claude via
     `--mcp-config`; other agents as their CLI allows, documented).
6. **Migration that keeps existing setups working**: on first start, nothing changes for existing bots
   (they had only `cortex_*`: their effective MCP set stays empty of external servers until Francesco grants
   one); repo MCPs become visible registry entries; chats that loaded the area's MCP servers keep doing so.
   Migration is idempotent, writes only the new registry file, and is tested with fixture data dirs in
   `/tmp` copied from pre-T18 layouts.
7. **MCP call log**: every MCP tool call an agent makes (seen in the CLI stream as `mcp__<server>__<tool>`
   tool uses) is appended to `<data>/mcp-log.jsonl` (time, agent kind/id, area, server, tool, ok/error,
   duration; **no arguments or results**, which may contain secrets). Visible in Knowledge › MCP servers ›
   an entry › «Calls», and in the agent's page.

Acceptance (T18b):
1. An MCP added in Knowledge appears in the attached area and can be toggled for one bot without affecting
   others; the bot's next turn gets it in `--mcp-config` (Rust test with fake Claude reading the args).
2. Secrets go to the secret store; no secret appears in any JSON file, log or command line (Rust test +
   smoke grep). Tests use the file/memory backend only.
3. Read-only grant passes only `readOnlyHint` tools (Rust test).
4. Default policy: own bot → all area MCPs; marketplace agent → own only; setting respected; never widens
   an existing agent (Rust tests).
5. Existing bots and chats keep working after upgrade (migration test with pre-T18 fixtures in `/tmp`).
6. MCP calls logged without arguments/results (Rust test from a fake stream).
7. Smoke `smoke-t18b.sh`, `CORTEX_SMOKE=mcp-registry`: adds a stdio fake MCP with a secret env value via the
   file backend, attaches it to an area, tests the connection, grants it to bot A only, runs one fake turn
   for A and B; prints `{"smoke":"ok","added":true,"tested":true,"tools":<n>,"grantedA":true,"grantedB":false,
   "secretLeaks":0,"logged":<n>}`; exit 0 under 60 s.

## 4. T18c · Unified local search (SQLite FTS)

1. Local index in `<data>/knowledge-index.sqlite` (new, rebuildable: deleting it only costs a rebuild),
   SQLite FTS5 (e.g. `rusqlite` with the bundled feature; permissive license, in the README). Embeddings are
   **out of scope**.
2. Indexed text sources, per area: notes (`.md`, ≤ 2 MB), other text files under the same limits as the
   scanner, bot memories (SOUL, MEMORY, instructions) of bots enabled in the area, chat transcripts (user and
   assistant text, not tool payloads), Session prompts and summaries. **Not indexed**: MCP servers (live
   sources), secrets, binary files, anything outside the area folders and the data dir, hidden/ignored
   folders per scanner rules.
3. Incremental: built off the UI thread, updated by the watcher and by Cortex's own writes, progress visible,
   cancellable; a schema version in the DB, rebuild on mismatch.
4. Search UI: ⇧⌘F and a search field in Knowledge; results grouped by source group and item, with snippet and
   highlighted match, filters by source group and area; Enter opens the item in a tab at the match
   (read-only items read-only). At most 200 hits, debounced.
5. Read-only data folder: the index lives in memory (or is skipped with a clear message), nothing written.

Acceptance (T18c):
1. A query finds hits in notes, memories, chats and Sessions of the area, not in other areas (Rust tests).
2. Index updates after an edit and after an external change (Rust test with the watcher).
3. Deleting the index file triggers a clean rebuild; schema mismatch rebuilds (Rust test).
4. No secret from the registry or the secret store is ever in the index (Rust test).
5. UI search groups and opens results (vitest).
6. Smoke `smoke-t18c.sh`, `CORTEX_SMOKE=knowledge-search`: prints `{"smoke":"ok","indexed":<n>,
   "hits":{"notes":>0,"memories":>0,"chats":>0,"sessions":>0},"otherAreaHits":0,"rebuild":true}`; exit 0
   under 60 s; the index file is in the `/tmp` data dir only.

## 5. T18d · Ask and `cortex_search` / `cortex_read`

1. **Ask**: in Knowledge, an «Ask» chat over the area's knowledge. It is a chat (same runner as area chats,
   fake Claude in tests) whose agent gets **only** Cortex's own server with `cortex_search` and `cortex_read`
   (no file tools, `--strict-mcp-config`), scoped to the area. Answers carry **citations** to the items read
   (`cortex_read` returns a stable reference per item and line range); the UI renders them as numbered links
   that open the item in a tab at the cited lines. Ask chats are stored like area chats (new optional kind
   flag only if needed, additive).
2. **`cortex_search`** (`query`, optional `group`, `limit` ≤ 50) and **`cortex_read`** (`ref` or
   `{group, id/path}`, optional line range, size cap) are added to Cortex's MCP server, backed by the T18c
   index and native readers, **scoped to the caller's enabled areas** (bots: `enabledProjects`; Ask: its
   area). Out-of-scope refs are refused with an English error. MCP live sources are not reachable through
   them.
3. Bots get `cortex_search` / `cortex_read` in their tool list and a line in their system prompt; they
   **keep** `Read Glob Grep` (R-1, owner decision).
4. Calls to `cortex_search` / `cortex_read` are logged like other MCP calls (T18b log), without arguments
   beyond the query length and result count.

Acceptance (T18d):
1. Ask answers with clickable citations that open the cited item at the cited lines (vitest + Rust with fake
   Claude scenario `ask`).
2. `cortex_search` / `cortex_read` return only items of enabled areas; refusals for others (Rust test matrix).
3. Bots list both tools and still have `Read Glob Grep` (Rust test on the turn args).
4. Smoke `smoke-t18d.sh`, `CORTEX_SMOKE=knowledge-ask`: a fake Ask turn calls `cortex_search` then
   `cortex_read`, answers with 2 citations; a bot turn calls `cortex_search` on an enabled and a not-enabled
   area; prints `{"smoke":"ok","citations":2,"opened":true,"botScoped":true,"refused":1}`; exit 0 under 60 s.

## Out of scope for T18

Cortex brain (I13 step 5), sharing knowledge as an MCP (step 6), embeddings, removing bots' `Read Glob Grep`,
split view and typed-tab layout (T19a), the new editor (T19b).
