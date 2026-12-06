# T14 review: Cortex Tauri (ux-prototipo..HEAD)
Reviewed commit: `ab85c11`. Scope: `git diff ux-prototipo..HEAD -- tauri/`, which covers the Rust core, the React IPC usage, the config and capabilities, and `scripts/passaggio-dati.sh`. Method: I read the code by hand for each focus area (IPC, file access, spawning, PTY, bots/MCP, Sessions, pipelines, state, data dir/marker, script) and compared it with the Swift sources where formats are shared. Nothing was built or run.

## Summary
1 high, 5 medium, 5 low.
- **Bots can read every file on the machine.** Bot turns allow `Read Glob Grep` with no path limit. A prompt-injected bot can read files of projects it is not enabled on, the real data folder, `~/.ssh`, and pass what it reads on through its `cortex_*` tools.
- **The "worktree" a chat or terminal says it uses is never checked.** Only the `sessionID` in the workspace is checked, not its `path`. A chat that claims to be in a worktree but points at the main folder (or anywhere) gets Edit without the main-folder confirmation, and bots treat it as a safe target.
- **Approve, Discard and Session agents ignore the folder lock.** `git worktree remove --force` or a merge can run while a chat, a terminal agent or a pipeline is writing in the same worktree. Session agents also start in a worktree someone else holds.

## Findings

### R-1 · Bot turns can read any file, not only enabled projects · high
- **Where:** `src-tauri/src/bots/runner.rs:41` (`BOT_TOOLS = ["Read","Glob","Grep"]`) and `:816-821` (`--allowedTools "Read Glob Grep mcp__cortex"`, with no path limit). Compare `src-tauri/src/pipeline/exec.rs:66-76`, where pipelines deliberately grant only `Read(./**)` "because outside the folder they would ask for a yes". Bot MCP gating is in `bots/mcp.rs:406-413` (`cortex_read_chat` is refused on projects the bot is not enabled on).
- **What can go wrong:** a plain `Read` allow rule pre-approves reads of every path. This is an inference about Claude Code's rule semantics, the same assumption the pipeline comment relies on. Scenario: a chat message, a task body from another bot, or a file in an enabled project contains an injected instruction. The bot then reads `~/Library/Application Support/Cortex/chats/<other project>/…json`, another project's `.env`, or `~/.ssh/id_ed25519`, and passes it on via `cortex_send_to_chat`, `cortex_propose`, `cortex_handoff`, MEMORY.md, or the prompt of a `cortex_start_session`. Session agents run with Bash and can reach the network. This defeats the "ReadContent only on enabled projects" rule and the rule never to read `~/.claude/projects`.
- **Suggested fix:**
  - Grant reads only inside the bot folder and the enabled projects, e.g. `Read(./**)` for the bot dir plus `Read(<root>/**)` for each enabled `--add-dir`. Leave `Glob`/`Grep` without a grant, as pipelines do.
  - Add `--disallowedTools` deny rules for the data folder and `~/.claude/projects`.
- **Test that proves it:** a unit test on `BotRunner::arguments` that fails if any `--allowedTools` entry is a bare tool name without a path. Plus a fake-CLI test (`CORTEX_CLAUDE_BIN`) that records argv and asserts every `Read` grant is limited to the bot dir or an enabled root.

### R-2 · The worktree path in a workspace is trusted without checking it against the Session · medium
- **Where:**
  - `lib.rs:617-626` and `chat/store.rs:1524-1561`: `set_chat_workspace` stores whatever `ChatWorkspace{sessionId,path}` the webview sends.
  - `sessions/mod.rs:77-103`: `workspace_issue` checks that the session id exists and is not completed. It never compares `ws.path` with `s.worktree_path`, nor the session's project with the chat's.
  - `chat/store.rs:1295-1300`: the turn's working folder is `ws.path` whenever `session_id` is set.
  - Terminals: `terminal/store.rs:745-767` checks `s.worktree_path` but `:581-586` and `:832` start in `record.workspace.path`.
  - `lib.rs:796-820` (`open_terminal` takes any workspace) and `lib.rs:952-975` (`folder_check`).
  - Compare `bot_host.rs:216-226`, which does pick the workspace from `available_workspaces`.
- **What can go wrong:** a chat whose JSON (written by the webview, by a bug, or by an edited chat file) holds `{"sessionID": <any live Session>, "path": "<main repo or ~>"}`:
  - `is_main()` is false, so `set_mode(Edit)` skips the "write in main folder" confirmation (`chat/store.rs:1512`).
  - Claude runs in Edit mode in that folder.
  - `chat_writes_main` returns false (`bot_host.rs:168-173`), so an "Accept edits" bot can drive it through `cortex_send_to_chat` without a proposal.
  - The edit lock is keyed on the wrong path.
  
  Terminals restored from `terminals/<pid>.json` behave the same way.
- **Suggested fix:**
  - Resolve every workspace from `sessions.json` by id. Take `path` from the Session and require `projectID` to match. Reject or rewrite a workspace whose path differs.
  - Do this in `set_workspace`, `open_spec`, `workspace_issue`, `working_path` and `validate_workspace`.
- **Test that proves it:** create Session S in project P. Call `set_chat_workspace(P, chat, {sessionId:S, path:P.root})`, then `set_mode(Edit, confirm=false)`, then `send`. Assert it is refused, or that the fake CLI's cwd is S's worktree. The same test for `open_terminal` with a forged path.

### R-3 · An Edit chat "in a worktree" is not actually limited to the worktree, yet bot permissions assume it is · medium
- **Where:** `chat/runner.rs:32-61` and `chat/model.rs:170-175`: Edit mode passes `--allowedTools "Read Glob Grep Edit Write"` with no path. `bots/mcp.rs:100-106` and `bot_host.rs:168-173`: `SendToChat{writes_main:false}` is allowed without a proposal in "Accept edits" and "Approve for me". Swift chats use the same plain grants (`Cortex/Services/ClaudeChatRunner.swift:164`), so the chat behaviour itself is parity. What is new is the bot decision that relies on it.
- **What can go wrong:** a bot sends a prompt-injected message to a worktree Edit chat. Under the same rule semantics as R-1 (an inference), the chat's Claude may edit `../<main repo>/…` or `~/.zshrc`, which runs code at the next shell start. The bot was told it "edits files only in a Session's worktree" (`mcp.rs:101-104`).
- **Suggested fix:** for chats in a worktree, grant `Edit(./**) Write(./**)` (as in `pipeline/exec.rs:69-76`), add deny rules for `.git`, or treat every Edit chat as `writes_main` in `decide`.
- **Test that proves it:** a fake CLI records argv for a worktree Edit chat. Assert no bare `Edit`/`Write` appears in `--allowedTools`.

### R-4 · Approve and Discard ignore the folder lock and running pipelines · medium
- **Where:**
  - `sessions/store.rs:858-882`: `begin_busy` only looks at `inner.running`, the Session's own agent.
  - `:891-954`: approve and discard.
  - `sessions/worktree.rs:305-332`: discard runs `git worktree remove --force`; merge runs `worktree remove` after it.
  - `bots/mcp.rs:498-523`: a bot in "Full access" can merge.
- **What can go wrong:**
  - A chat turn or a Claude terminal holds the worktree lock (`LockOwner::chat` or `terminale`). The user, or a bot through `cortex_merge_session`, approves. The merge succeeds because the tree is clean at that instant, then the worktree is removed under the live process. Its later edits go to a deleted folder and are lost.
  - Discard with `--force` destroys uncommitted work a running chat or terminal is producing.
  - A pipeline Session (status `running`, `agent: None`, not in `inner.running`) can be approved or discarded in the middle of a run.
- **Suggested fix:**
  - In `begin_busy`, refuse when `self.lock.holder(&s.worktree_path)` is set, or when a live pipeline run uses the Session (`status == Running && agent.is_none()`).
  - Have the bot merge path go through the same check.
- **Test that proves it:** take `lock.acquire(worktree, LockOwner::chat(..))`, call `approve` and then `discard`, and expect `Conflict`. Start a pipeline run with an edit step blocked on a gate, call `discard(session)`, and expect `Conflict`.

### R-5 · Session agents start even when the worktree is held; pipelines never take the lock · medium
- **Where:** `sessions/store.rs:639-645` (`lock.acquire(...).ok()`: on `Err` the agent still runs, with no guard). Pipelines never call `acquire`: the only call sites are `chat/store.rs:2039`, `sessions/store.rs:641` and `terminal/store.rs:869`. Meanwhile `sessions/mod.rs:59-74` offers every non-completed Session worktree as a chat or terminal workspace, including a pipeline run's.
- **What can go wrong:**
  - The user has an Edit chat or a Claude terminal in Session S's worktree and sends a follow-up to S's agent (`launch_agent`). Two agents now edit the same files at the same time, and the chat is not told the folder is busy.
  - A chat or terminal pointed at a running pipeline's worktree writes between pipeline steps. That corrupts what the pipeline's checks and notary attribute to its own steps.
- **Suggested fix:**
  - If `acquire` fails, fail the launch with the holder's description, as terminals do (or ask for `force`).
  - Have pipeline runs hold a `LockOwner` on their workdir for the run's lifetime.
- **Test that proves it:** hold `LockOwner::terminal` on S's worktree and call the follow-up on S. Assert `Conflict` and that the fake agent was not spawned. Start a pipeline run, then `lock.holder(run.workdir)` must be `Some`.

### R-6 · `chat_writes_main` ignores MCP access · medium
- **Where:** `bot_host.rs:168-173` uses only `permissions.writes()`, which is Bash ≠ Off (`chat/permissions.rs:78-80`), plus Edit-in-main. Meanwhile `chat/runner.rs:53` adds `p.mcp_allowed(..)`, and with `project_servers` it loads `.mcp.json` servers (`:103-108`).
- **What can go wrong:** a read-only chat whose permissions allow project MCP servers, or MCP rules for a server that writes files, sends mail or runs commands, is classified as non-writing. An "Accept edits" or "Approve for me" bot can then use it through `cortex_send_to_chat` without a proposal (`bots/mcp.rs:478-497`, `:106`).
- **Suggested fix:** treat `project_servers || mcp != None || !mcp_rules.is_empty()` as writing in `chat_writes_main` and `new_chat_writes_main`.
- **Test that proves it:** a chat in ReadOnly with `project_servers = true`. Then `decide(AcceptEdits, SendToChat{writes_main: host.chat_writes_main(..)})` must be `Propose`.

### R-7 · MCP "Test the connection": the user confirms something other than what runs · low
- **Where:** `agentic/mcp_probe.rs:46-93` re-reads the unmasked definition at click time; `:138-147` sets the `env` values. `src/agentic/AgenticPane.tsx:214-233`: the question shows only `m.command.split(' ')[0]` of the *masked* command, and env values are never shown. `agentic_commands.rs:380-391` has no `gate.check()`; the UI disables the button when read-only, the backend does not.
- **What can go wrong:** a cloned repo's `.mcp.json` declares `{"command":"npx","args":["@vendor/server"],"env":{"NODE_OPTIONS":"--require ./.x.js"}}`. The user confirms "Start “npx”…" and runs repo code. The file can also change between display and click (the id stays the same), so the command shown is not guaranteed to be the one started.
- **Suggested fix:**
  - Pass the definition's hash from the scan and refuse if it changed.
  - Show the full command plus env *keys*, with a warning for `NODE_OPTIONS`, `DYLD_*`, `LD_*` and `PATH`.
- **Test that proves it:** probe after changing `args` in the file with the same id → `Conflict`. A UI test asserts the confirmation lists the env keys.

### R-8 · Values from `sessions.json` reach destructive operations unchecked · low
- **Where:**
  - `sessions/store.rs:945-947` deletes `agent.logPath`, with no check that it lies under `<data>/logs`.
  - `sessions/worktree.rs:323-343` runs `worktree remove --force <worktreePath>` and `branch -D <branch>`.
  - `:282-285` runs `merge … -m msg <branch>`, with no `--` before the branch.
- **What can go wrong:**
  - A corrupted or edited `sessions.json` gives `logPath: "/Users/x/notes.md"`; Discard deletes that file.
  - A `worktreePath` naming another registered worktree is force-removed.
  - A `branch` starting with `-` is parsed as a git option.
- **Suggested fix:**
  - Delete the log only when its canonical path is under `logs_dir()`.
  - Require `branch` to start with `cortex/`, and `worktreePath` to be under `<repo>/../.cortex-worktrees/`.
  - Put `--` before refs.
- **Test that proves it:** a fixture `sessions.json` with `logPath` outside `logs/`. After `discard`, the file must still exist.

### R-9 · Pipeline step processes can outlive the app · low
- **Where:**
  - `lib.rs:3160`: `pipelines.engine.stop_all()` is not given the 3 s wait the others get.
  - `pipeline/run.rs:1771-1785` and `:1802-1804` only call `s.stop()`.
  - `chat/runner.rs:223-240`: stop is SIGTERM now, SIGKILL from a thread after `kill_timeout`.
  - `lib.rs:3165` releases the lock right after.
- **What can go wrong:** the app exits within milliseconds and the SIGKILL thread dies with it. A step's `claude`, or a COMMAND gate's children, that ignore SIGTERM keep editing the worktree after the instance lock is released.
- **Suggested fix:** collect the step `ProcControl`s and wait up to `limit`, then SIGKILL the groups synchronously before `release_lock`, as `SessionStore::stop_all` does.
- **Test that proves it:** a fake CLI that traps SIGTERM. Call `engine.stop_all()`, wait, then assert the process group is gone.

### R-10 · The "Project MCP servers" grant also loads the repo's hooks, permissions and env · low
- **Where:** `chat/runner.rs:102-108`: `project_servers` switches `--setting-sources` to `user,project,local`. The grant is labelled "Project MCP servers" (`chat/store.rs:188-194`).
- **What can go wrong:** granting it on a cloned repo also turns on that repo's `.claude/settings.json` `hooks` (shell commands at SessionStart and on every prompt), `env` and `permissions.allow`. That is broader than what the label suggests the user is approving.
- **Suggested fix:** say so in the grant text, or keep `user` sources and pass the project servers through `--mcp-config` built from `.mcp.json`.
- **Test that proves it:** a label/UI test that the grant mentions hooks, or an argv test that `project` is not in `--setting-sources` when only MCP was granted.

### R-11 · The Swift app drops Tauri-only keys when it rewrites shared files · low
- **Where:** `terminal/model.rs:112-117` (`chatID`, `stopReason`, "Swift ignores it") versus Swift `Cortex/Models/TerminalSession.swift:86` (its CodingKeys lack both). The Swift app writes no `.instance.lock` (none found under `Cortex/`). Tauri only notices Swift at its next `gate.check()` (`gate.rs:98`).
- **What can go wrong:** after a session in Swift, Tauri's terminal↔chat links and pause reasons are lost. The chat no longer knows which terminal owns its Claude session.
- **Suggested fix:** keep the link on the chat side as well (`liveTerminal`), or rebuild it from the matching `claudeSessionID` at load.
- **Test that proves it:** write a terminals file with `chatID`, re-encode it with the Swift field set (fixture), reload in Tauri, and assert the chat still finds its terminal.

## Checked and found fine
- **CSP and capabilities:** the CSP is strict (`script-src 'self'`, `connect-src ipc:`); capabilities are only `core:default` and `dialog:allow-open`. No remote content, no raw HTML (the only `dangerouslySetInnerHTML` is a static SVG), and Markdown links never navigate.
- **Webview file IPC (`files/doc.rs`):** `clean_relative` refuses `..`, absolute paths and NUL. The parent folder is canonicalized inside the root. Symlinks are followed only to a note inside the root. `ensure_dir` checks each component, `create_note` uses `create_new`, and a case-only rename refuses to overwrite another file.
- **`agentic/confined.rs`:** links are checked as text before being followed. Pipeline ids, run ids and symlinked run folders are rejected. `links_out_of` and the `.git` marker restore are in place, and a pipeline only starts if `pipeline.json` still matches the hash the user saw.
- **No shell interpolation anywhere:**
  - Chat, bot, pipeline and Session agents get argv lists, and the prompt is kept off option position.
  - Terminal agents start via `exec "$@"`.
  - Hook commands are quoted, and `cortex-hook` only `printf`s and always exits 0.
  - The only `sh -c` is a COMMAND gate from the user-confirmed `pipeline.json`.
- **MCP relay:** `.run` is a `0700` folder (refused if it is a symlink), the socket is `0600`, the config is `create_new` `0600`, the token is per turn, and everything is removed on drop. Programs are a closed enum, and the Session-to-project check happens before proposing.
- **Proposals:** they are deduplicated, and Approve flips status under `files_lock`, so the same proposal cannot run twice. The decide table and the handoff guards (mode ordering, foreign projects, archived target) are correct.
- **Instance lock and write gate:** `flock` plus pid. The gate re-checks for the Swift app before every write on the real folder.
- **Marker and handover script:** the marker counts only with a backup outside the data folder. `--verifica-dati` is read-only. `passaggio-dati.sh` compares fingerprints before and after the copy, sets the old data aside on restore and never deletes it, and switches off a marker copied from a backup.
- **Owner registry:** one owner per Claude session, released by its guard. `waitid(WNOWAIT)` runs before signals, so a reused pid is never hit.
- **Merge:** it refuses a dirty main repo, the wrong branch, or a dirty worktree, and runs `merge --abort` on conflict. git runs with `core.fsmonitor=false`.
- **`app_state` patches:** `file` and `sideFile` must be relative paths inside the folder. Coalesced writes respect the gate.
- **Swift format compatibility:** atomic writes, Swift JSON formatting, corrupt files moved aside rather than deleted. `FailureKind` is decoded leniently by Swift, and `TerminalProgram` matches Swift exactly.
