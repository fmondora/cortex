# T34 — review fixes report (T30, T33/T33b)

Branch `tauri`, worktree `cortex/cortex-manager-fix-round-t34-on-branch-tauri-cur`. Starting HEAD: `9914068`.
No push, no merge, no release. No real agent CLI turns: everything ran on the fake agents and /tmp fixtures.

## Commits

1. `c3661c9` **T34: release pipeline hardening**: H1, M7, L14.
2. the commit after `c3661c9`, which contains this report: **T34: Full mode cannot be forged from inside a Full turn**: H2 (a, b, c), M1–M6, M8, plus this
   report.

## Findings

Every finding was checked against the code as it was at `9914068` (after T31 and I36) before fixing.

| # | Status | What changed | Test(s) |
|---|---|---|---|
| H1 | Fixed | Build jobs upload exact files per platform (`built-app`, `signed-assets`, Windows installer/exe), not folders. `publish` downloads each artifact into its own folder and copies only the expected names. Before `gh release`, a new `release-preflight.sh assets` asserts the exact asset set (names + count, regular files, no symlinks) against `decision.json` and the build outputs. | `scripts/smoke-t25b.sh` §3e (10 decisions: planted, hidden, folder, missing, symlink, mismatch, missing env) + the workflow checks (exact upload paths per job, downloads into `in/<name>`, assets check right before `gh`) |
| M7 | Fixed | `sign`: `permissions: contents: read`. `sign-windows`: `id-token: write` + `contents: read`. | smoke-t25b workflow checks (permissions per job) |
| L14 | Fixed | `RELEASE_WINDOWS` unset means off unless Authenticode secrets exist (`trusted` or `pfx`). `true`/`false` still force. | smoke-t25b §3d (`l14-unset`, `l14-unset-pfx`, `l14-unset-trusted`, `l14-true`) |
| H2a | Fixed | Every Full turn gets a private `--settings` file with Claude Code's sandbox on: `enabled`, `allowUnsandboxedCommands:false`, `failIfUnavailable:true`, and `filesystem.denyWrite`. For an area chat that means `<data>`, `<data>/**`, the cwd's `.claude`, `.claude/**`, `.mcp.json`, the git metadata that names commands (`.git/hooks`, `config`, `modules`, `worktrees`, or a worktree's `.git` file) and the turn folder when it is outside `<data>`, plus the same paths as `Edit`/`Write` deny rules. For a bot's own chat, the T33b paths go into `denyWrite` too. New module `chat::full_sandbox`. | `t34_full_guard::an_area_full_turn_runs_in_the_sandbox_with_cortex_data_out_of_its_writes`, `t33b_bot_full::t34_the_bots_full_turn_runs_in_the_sandbox_with_cortex_and_every_area_out_of_its_writes`, `the_bots_own_full_chat_runs_without_tool_flags` |
| H2b | Fixed | New `crate::owned` guards these files during any Full turn: `chat-full-mode.json`, every `bots/*/bot.json`, `hooks/`, `claude-theme/`, `shell-integration/`, and every chat's mode, «set by» and folder. It snapshots at the first Full turn. It checks before anything trusts them (`set_mode`, `set_full_by_bot`, every launch, a chat loaded from disk, `cortex_*` calls, a bot turn's plan, `BotStore::modify`/`update`) and at the turn's end. A change is put back, a new file becomes `.refused`, and a raised chat is lowered. One Attention names the files, for an area turn and for a bot turn. Cortex records its own writes with their bytes. | `t34_full_guard::a_full_turn_cannot_forge_full_and_cortex_puts_its_files_back_with_one_attention`, `while_a_full_turn_runs_nothing_trusts_a_forged_file`, `cortex_own_writes_during_a_full_turn_stay`, `a_full_turn_cannot_move_a_full_chat_onto_the_main_folder_through_a_forged_session`, `t33b_bot_full::t34_what_the_bots_full_turn_writes_into_cortex_files_is_put_back_with_one_attention` |
| H2c | Fixed (docs) | The remaining Bash caveat is documented in `docs/impl/T33-chat-mode-full.md` §«T34» and `tauri/README.md` «Sandbox and Cortex's own files (T34)»: excluded commands, hooks, MCP servers, other files, terminals, Windows. | — |
| M1 | Fixed | The bot.json guard fails closed. `modify()`/`update()` verify first, so a forged file is put back before Cortex builds on it. Cortex's writes record the bytes written, not "the file changed". A rename, replace, symlink or moved folder is put back, and a new `bot.json` is set aside as `.refused`. | `t34_full_guard::a_cortex_write_during_a_full_turn_never_launders_a_forged_bot_json`, `t33b_bot_full::a_full_bot_never_keeps_a_change_to_its_own_settings_nor_writes_cortex_data` |
| M2 | Fixed | The bot's Full deny list covers every top-level entry of `<data>` and the known Cortex entries even before they exist (`hooks`, `claude-theme`, `shell-integration`, `attachments`, `.run`, …), as `X` and `X/**`. It also covers every bots-root entry but the bot's own folder, and every area, enabled or not. | `t33b_bot_full::t34_the_bots_full_turn_runs_in_the_sandbox_with_cortex_and_every_area_out_of_its_writes` |
| M3 | Fixed | `McpServer.planned`: the bot as the turn was planned. Each `cortex_*` call merges it with the file, and the file can only lower it: min mode, ∩ areas, ∩ handoffs, OR paused/archived. | `t33b_bot_full::t34_cortex_tools_use_the_bot_as_planned_never_raised_by_its_file_during_the_turn` |
| M4 | Fixed | The main-folder Full confirmation says «Bots in “Full access” enabled on this area can then also use Full there (they set it on its chats themselves).» The area hint mentions it too. | `src/test/t33.test.tsx` «Full on the main folder asks once per area; …» |
| M5 | Not applicable (already enforced) | Since T33, `bot_host::chat_writes_main` counts a Full chat as main wherever it is, so `decide(SendToChat{writes_main:true})` proposes for every mode but «Full access». T34 adds a regression test with the app's real `chat_writes_main`. | `t33b_bot_full::t34_a_bot_writing_in_a_full_chat_is_a_proposal_unless_in_full_access` |
| M6 | Fixed | An area chat's Full turn uses `--setting-sources user,project,local`, as a terminal `claude` in that folder. The turn cannot write the cwd's `.claude/` or `.mcp.json`. A bot's own Full turn keeps `user`: its cwd is its own folder, not a project, and it could write its own `.claude` there. | `t33_chat_mode_full::argv_of_every_mode_in_a_worktree_and_in_the_main_folder`, `t34_full_guard::an_area_full_turn_runs_…`, `t33b_bot_full::a_full_access_bot_sets_full_on_an_enabled_areas_worktree_chat` |
| M8 | Fixed | The fake agent copies the `--settings` file it received (`FAKE_CLAUDE_SETTINGS_COPY`). Tests parse that real file, not a string built in the test. | both sandbox tests above |

**Tests failing without their fix** (mutation run: each fix reverted alone, then `t34_full_guard` +
`t33b_bot_full` + `t33_chat_mode_full`):

| Fix reverted | Tests that fail |
|---|---|
| put-back off | 5 tests (both forging tests, the mid-turn test, M1, T33b bot.json) |
| sandbox off | 3 tests (both sandbox tests and T33b's own-chat test) |
| M3 planned off | the M3 test |
| M2, every area off | the bot sandbox test |
| M2, Cortex entries off | the bot sandbox test and T33b `cortex_paths` |
| M1, `modify` verify off | the M1 test |
| M6 off | 3 argv tests |
| `loaded_chat` off | the mid-turn test |
| chat folder in the mark off | the forged-Session test |

M5's test passes without T34 by design: it guards T33's rule. For H1/L14, the new smoke run against the
old preflight and workflow (a copy in /tmp) failed on every new check.

## Adversarial self-review (focus: can a Full turn still change who may use Full?)

- **Found and fixed:** a Full chat in a worktree could be moved onto the main folder without the confirmation.
  The route was a forged `sessions.json` entry whose worktree is the main folder, plus the chat's `workspace`
  pointing at it: `workspace_issue` accepts it, and the mode/«set by» guard did not look at the folder. The chat
  guard now includes `workspace` (Session id + path). A Full chat whose folder changed without Cortex is lowered
  to Read. Test: `a_full_turn_cannot_move_a_full_chat_onto_the_main_folder_through_a_forged_session`.
- **Fixed, from an automated security review of the commit:**
  - In the chat guard, a write landing between reading a chat file and saving its stamp could be taken as
    checked. The stamp is now taken before the read and saved as is. After a put-back no stamp is kept, so the
    next check reads the file again. No test: the race cannot be reproduced reliably; it is checked by reading the code.
  - An area Full turn could write the cwd's `.claude/` hook scripts or `.mcp.json`. With M6, those choose the
    next turn's hooks and MCP servers, which run outside the sandbox. Both are now in `denyWrite` and in the
    Edit/Write deny rules.
  - The cwd's `.git/hooks` and `.git/config` (`core.hooksPath`, `core.fsmonitor`) could be written by the turn.
    Cortex's own `git` calls and the user's terminal run them unsandboxed, which would be a way to forge
    Cortex's files at any time. They are now denied, and so are `.git/modules` and `.git/worktrees` (their own
    config) and, in a worktree, the `.git` pointer file. Objects and refs stay writable, so commits work, but
    `git config` and `git worktree add` inside the turn do not. When a long data path moves the turn folder to
    a temp folder, that folder is denied too, for area and bot turns. Test:
    `t34_full_guard::a_full_turn_cannot_write_git_metadata_that_runs_outside_the_sandbox`.
  - A bot's control folders (`.claude/`, `registro/`, …) were denied only as `X/**`. Moving the folder away,
    editing it and moving it back wrote only the bare path. The bare path is now denied too
    (`engine::claude_full_paths`). Test: `t34_the_bots_full_turn_…` asserts `<own>/.claude` and `<own>/registro`.
  - A repo whose `core.hooksPath` points into the working tree (husky's `.husky/`) had its hooks writable. At
    plan time `git config --get core.hooksPath` is resolved in the cwd, and that folder is denied. Also denied:
    `.git/config.worktree` and `.git/info`. Test: the same git test, on a real `git init` with
    `core.hooksPath=.husky`.
  - The bot's deny list now also names `engines`, `terminals`, `Themes`, `logs`, `mcp-log.jsonl` and
    `.instance.lock` before they exist. Existing entries were already denied whatever their name. Denying everything
    and carving out the bot's own folder would need an allow that overrides a deny, which Claude Code's
    sandbox settings do not document.
  - A Full written into a legacy single-file `conversations/<area>.json` would have been migrated as Full
    after the guard ended. Swift never writes Full, so the migration now lowers it to Read. Test:
    `t34_full_guard::a_full_written_into_the_legacy_single_file_is_never_migrated_as_full`.
  - Still open: other repo files that a later terminal runs (`Makefile`, `package.json` scripts). Writing the
    repo is what Full is for.
  - The same review flagged M6 (see residual 3) and the unguarded `projects.json`/`sessions.json` (see residual
    2; the one route from `sessions.json` to Full, the chat's folder, is closed above).
- **Fixed:** a stale doc comment in `bots/engine.rs` still said area Full keeps `--setting-sources user`.
- **Checked, holds:**
  - `PermissionMode`'s `Ord` is Ask < AcceptEdits < ApproveForMe < FullAccess, so `min` in M3 is a real lowering.
  - Every Tauri writer of `bot.json` (create, modify, update, duplicate, delete) and of `chat-full-mode.json`,
    hooks, theme and shell integration reports its write.
  - Chat files are written only through `write_chat`. The v11 migration writes legacy Swift chats, which cannot
    be Full.
  - Sandbox path syntax was re-checked against Claude Code's sandbox reference: plain `/abs` is absolute and a
    trailing `/**` works.
- **Residual, documented, not fixed:**
  1. The guard lasts while a Full turn runs. A process started outside the sandbox (an excluded command, a hook,
     an MCP server) that outlives the turn and writes later is not caught.
  2. Files that do not decide who may use Full are not guarded: `projects.json`, `agents.json`, `sessions.json`
     alone, and `~/.claude`. Rewriting an area's root in `projects.json` would move where a confirmed area's
     Full applies. It still needs a way out of the sandbox, and `projects.json` is shared with the Swift app, so
     guarding it would need its writers' cooperation.
  3. M6 is a deliberate trade-off, made because the finding asks for it. T33 had kept `user` only for this
     reason. With project and local sources loaded, the repo's settings now govern a Full turn, as in a
     terminal: its hooks (unsandboxed), allow rules, `defaultMode` and `sandbox.excludedCommands` (lists merge,
     and `--settings` cannot remove entries). Hook scripts under `.claude/` and `.mcp.json` are now out of the turn's writes,
     but a hook script elsewhere in the repo is writable by the turn, which is an exit from the sandbox. The put-back covers Cortex's guarded files, not the rest. An automated security review
     flagged this as HIGH. To go back to `user` only, revert the one condition in `chat/runner.rs`; the test
     `argv_of_every_mode_…` pins it. Francesco decides.
  4. If two Full turns overlap, the first to end drains the shared «put back» list, so the second turn's
     Attention may miss an item. The files are still put back.

## Counts

| Suite | Before (`9914068`) | After |
|---|---|---|
| `cargo test --no-fail-fast` | 871 passed, 0 failed, 0 ignored (61 binaries) | 883 passed, 0 failed, 0 ignored (62 binaries: +8 `t34_full_guard`, +4 `t33b_bot_full`) |
| `npm --prefix tauri run test` | 628 passed (49 files) + bench 8 passed (3 files) | 628 passed (49 files) + bench 8 passed (3 files); `t33.test.tsx` asserts the new M4 text |
| `tsc --noEmit` | exit 0 | exit 0 |
| `smoke-t25b.sh` | ok | ok (`windowsCombinations: 16`; actionlint not installed, not run) |
| `check-english.sh` | 1 finding, pre-existing (`T32-chat-attachments-paste.md:45`, a hyphenated English prefix) | the same single pre-existing finding |

## Compiled, not run

- The release workflow YAML on real GitHub runners: uploads and downloads with exact paths, `permissions`, and
  the `assets` step inside a real run. The smoke parses the YAML and runs the preflight locally.
- Windows code paths: no sandbox on native Windows (`failIfUnavailable` makes a Full chat turn fail there), and
  non-Unix chat stamps (always re-read).
- The real Claude Code sandbox: the tests check the `--settings` file Claude would receive, not what Claude
  Code does with it.

## What Francesco should try by hand

1. **macOS, a real Full chat in an area worktree.** `--settings` should be accepted, with no sandbox error. Bash
   should be able to run `git status`, edit a file, and commit in the worktree. `touch ~/Library/Application\
   Support/<Cortex data>/x` should be refused by the sandbox. `echo > <cwd>/.claude/settings.local.json` should
   be refused too, and so should, in a main-folder Full chat, `touch .git/hooks/x` and `git config x.y z`.
2. **The same chat, Bash `gws auth status`** (or another tool that writes into `~/.config`). It may now fail
   under the sandbox. If it does, the user can add it to `sandbox.excludedCommands` in their own settings, and
   the guard covers what such a command could do to Cortex's files.
3. **A bot in «Full access» with Full on its own chat.** Its notes in its folder should work, while an Edit on an
   area or on another bot should be refused. Then on purpose, from a terminal during a long turn, change
   `chat-full-mode.json`: at the end it should be back, with the Attention.
4. **The main-folder Full confirmation text**, which now mentions bots.
5. **Release dry run:** `release-preflight.sh` with `RELEASE_WINDOWS` unset should not build Windows unless
   Authenticode secrets exist. A test tag on a fork should give a draft with exactly the expected assets.
6. **On Linux, if relevant:** without bubblewrap/socat a Full chat turn fails, by design.
