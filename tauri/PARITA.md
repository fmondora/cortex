# Cortex Tauri: parity checklist with the Swift app (T8)

*6 Dec 2026, round T8. Source of the rows: `../docs/piano-tauri.md` §4. Parity = same observable
behavior, same files, same shortcuts where it makes sense. To be signed: Francesco, after the checks by
hand (all with isolated data in `/tmp`; with his real data only when he decides so, after the switch).*

State: **done** (it is there, with an automatic test) · **partial** (it is there, but a piece is missing
or it is checked only by hand) · **missing**. The Rust tests are in `src-tauri/tests/<file>.rs` (function
name), the interface ones in `src/test/<file>` (title of the case; names as of T13b, when the tests were
renamed to English). «By hand» = a check to do, not done by me yet unless said so.

## Projects

| What | State | Proof | Gap |
|---|---|---|---|
| List from `projects.json` identical to Swift | done | `chat_format.rs` `projects_json_identico_a_swift`, `projects_json_written_by_tauri_has_the_swift_format`; `projects.rs` `reads_the_file_written_by_swift`; `t8_andata_ritorno.rs` (Swift → Tauri → Swift, the real `ProjectStore`) | — |
| Add a folder | done | `chat.test.tsx` «+ adds a project chosen with the system dialog»; `t8_andata_ritorno.rs` (`projects::add`, then read by Swift's `ProjectStore`) | — |
| Theme per project | done | `chat.test.tsx` «the project's theme is changed from sidebar 2»; `projects.rs` `ipc_uses_camel_case_themeid` | `sacredspace` is Tauri only: Swift falls back to `system` (plan §5.8) |
| Missing folder | done | `shell.test.tsx` «shows 3 projects with initials in a square and marks the missing one»; `smoke-t0.sh` (`missing:1`) | — |
| Broken file → backup, never overwritten | done | `projects.rs` `corrupt_writable_goes_to_backup`, `corrupt_read_only_stays_where_it_is` | — |

## Knowledge (Files tab)

| What | State | Proof | Gap |
|---|---|---|---|
| Tree, filter, empty folders | done | `files.rs` `empty_folders_yes_but_not_hidden_or_excluded`; `files.test.tsx` «tree, filter, keyboard: Enter opens the note in CodeMirror», «the filter keeps the matching files (path, title, tag) and the folders containing them»; `smoke-t4.sh` | — |
| Scanner in Rust off the UI thread, 5,000 notes at most | done | `files.rs` `reports_truncation_beyond_the_note_limit`; `smoke-t4.sh` (2,004 notes, longest task on the UI thread 4 ms) | — |
| Metadata from the first 16 KB, files > 2 MB skipped | done | `files.rs` `metadata_only_from_the_prefix_and_nothing_beyond_2_mb`, `binary_and_too_big_carry_no_text` | — |
| **Wikilinks** (`[[Note]]`: list under the note, resolved, clickable) | **missing** | — | Swift (`NoteParser.wikilinks`, `NoteDetailView`) shows and opens them; Tauri ignores them (T4: «no graph»). To do: parser + resolution by title/name + list and click in Read/Live |
| MCP servers «in the list» | partial | `agentic.rs` `rich_project_counts_and_paths`, `mcp_probe_with_fake_server`, `scan_does_not_start_mcp_servers` | In Tauri they live in the Agents map (T6), not in the Knowledge list as in Swift; their state shows only after «Test the connection» |

## Editor

| What | State | Proof | Gap |
|---|---|---|---|
| Live / Source / Read | done | `files.test.tsx` «Live, Source and Reading switch the editor without recreating it» | Live is «Obsidian enough», not identical to the Swift styler: **by hand** |
| Autosave, reload from disk, conflicts | done | `files.rs` `an_external_change_between_read_and_save_is_a_conflict`, `a_touch_is_not_a_conflict`, `edit_writes_once_and_then_nothing_more`; `files.test.tsx` «changed outside with local edits: conflict banner, Reload / Keep mine / copy» | — |
| Rename that follows the file | done | `files.rs` `follows_the_same_file_by_identity`, `an_open_note_follows_a_folder_move`; `files.test.tsx` «a note renamed outside follows the new path, with the unsaved edits» | — |
| Newline / BOM / encoding | done | `files.rs` `bom_and_line_endings_are_kept`, `reads_non_utf8_files`, `unrepresentable_text_switches_to_utf8` | — |
| First frame < 100 ms even at 2 MB | done | `smoke-t4.sh` (WebView, debug): 17–18 ms at 200 KB, 49–52 ms at 2 MB; bench `files-bench.test.ts`: mount 7–9 ms | measured on the **debug** binary (the files smoke does not exist in Release); Release will be the same or better: **estimate** |

## Chat

| What | State | Proof | Gap |
|---|---|---|---|
| Many chats per project, one file + index | done | `chat_turns.rs` `three_chats_with_alternating_turns_stay_separate`; `chat_format.rs` `swift_chats_are_read_and_rewritten_identical`, `swift_index_is_read_and_rewritten_identical`; `t8_andata_ritorno.rs` | — |
| Migration from the single file (pre-v11) | done | `chat_format.rs` `migration_from_the_single_file_lossless_and_idempotent`; `t8_andata_ritorno.rs` (pre-v11 written by Swift, migrated by Tauri, read back by Swift's `ConversationArchive`) | — |
| Resume `--session-id` / `--resume` | done | `chat_turns.rs` `session_id_then_resume_even_after_restart`; `smoke-t1.sh` | with the real CLI: **by hand** |
| Local «Restart with a summary» | done | `chat_turns.rs` `gone_session_then_restart_with_a_summary`; `chat.test.tsx` «session gone → Restart with a summary» | — |
| Workspace, lock | done | `chat_turns.rs` `process_runs_in_the_shown_folder`, `second_edit_chat_runs_read_only_and_says_so`, `lock_is_released_on_end_stop_crash_and_sigkill` | — |
| Bash/MCP permissions, Allow/Later box | done (stricter than Swift) | `permissions.rs` (25 tests); `chat_turns.rs` `one_denial_one_event_then_allow_relaunches_with_the_rule`, `later_closes_the_pane_without_relaunching`; `chat.test.tsx` «a single box under the right message, with Allow and Not now» | broad rules saved by Swift are dropped on read (`broad_rules_saved_by_swift_are_dropped_on_read`): intended, but it is a difference |
| 120 s timeout, Stop | done | `chat_turns.rs` `silence_produces_stalled_then_wait_and_stop`, `stop_within_2_seconds_and_keeps_the_text`; `chat.test.tsx` ««stuck?» with Wait and Stop» | — |
| Diagnostics without secrets | done | `chat_turns.rs` `every_error_has_kind_and_hint`; arguments and stderr passed through `summary::redacted_*` | — |
| `CORTEX_DATA_DIR` | done | `data_dir.rs` (21 tests); every smoke | — |
| Real Claude Code | **by hand** | — | never started in the rounds (rule): arguments checked only with the fake. First real check with a project in `/tmp` |

## Terminal

| What | State | Proof | Gap |
|---|---|---|---|
| Login shell and agents | done | `terminal_command.rs` `login_shell_in_the_folder`, `claude_new_resume_and_continue`, `codex_and_qwen_keep_only_the_local_model`, `grok_and_gemini_start_bare`; `terminal_pty.rs` `pty_echo_and_exit`; `smoke-t2.sh` | real agents: **by hand** |
| ⇧Enter = ESC+CR | done | `terminal_pty.rs` `shift_enter_arrives_as_esc_cr` | — |
| session-id / Reopen with `--resume` | done | `terminal_pty.rs` `reopen_after_restart_resumes_claude` | — |
| Persistence without scrollback | done | `t2_format.rs` `terminal_store_rewrites_the_swift_file_identical`; `t8_andata_ritorno.rs` (terminal opened by Tauri read by Swift) | — |
| Bell / 8 s of silence → Attention | done | `terminal_pty.rs` `agent_bell_creates_an_attention_and_coming_back_resolves_it`; unit `silence_after_output_means_waiting`; `smoke-t3.sh` | — |
| Lock if it is an agent | done | `terminal_pty.rs` `agent_takes_the_lock_and_releases_it_on_exit` | — |
| WebGL or DOM without ghosting | partial | `terminal.test.tsx` (fallback to the DOM) | ghosting with the output of a real agent: **by hand** (T2 criterion 6, never done) |

## Sessions

| What | State | Proof | Gap |
|---|---|---|---|
| `cortex/<slug>`, worktree, agent, log, diff | done | `sessions_git.rs` `create_diff_and_approve_with_merge_no_ff`, `log_reattached_midway_without_gaps_or_duplicates`; `smoke-t2.sh` | — |
| Approve (`merge --no-ff`) / Discard | done | `sessions_git.rs` `create_diff_and_approve_with_merge_no_ff`, `discard_removes_worktree_and_branch_even_with_changes`, `conflict_aborted_and_nothing_changes` | — |
| Same `sessions.json` | done | `t2_format.rs` `swift_sessions_read_and_rewritten_identical`, `v1_sessions_without_turns_and_agents_interrupted_on_restart`; `t8_andata_ritorno.rs` (running → interrupted, read back by Swift) | — |
| Codex / Qwen / Grok / Gemini | partial | `terminal_command.rs` (commands); `sessions_git.rs` with a fake agent | with the real agents: **by hand** |

## Attention

| What | State | Proof | Gap |
|---|---|---|---|
| List (terminals, chats, Sessions) | done (more than Swift: an `attentions.json` file) | `attentions.rs` (10 tests); `attention.test.tsx`; `smoke-t3.sh` | Swift does not read `attentions.json`: the Attention items created in Tauri do not show in Swift (and Swift's stay in memory) |

## Settings

| What | State | Proof | Gap |
|---|---|---|---|
| Theme | done | `shell.test.tsx` «Settings change the theme at once»; `themes.rs` | — |
| Agents (`agents.json`) | done | `t2_format.rs` `swift_agents_read_and_rewritten_identical`, `legacy_agents_migrated_and_broken_file_set_aside`; `t8_andata_ritorno.rs` | — |
| Chat (default mode, timeout) in `agents.json` | done | `attentions.rs` `chat_settings_in_agents_json_without_touching_the_rest` | automatic archiving (days) is Tauri only (`tauri-settings.json`) |
| Terminal (`terminal-settings.json`) | done | `t2_format.rs` `terminal_settings_like_swift`; `t8_andata_ritorno.rs` (changed by Tauri, read by Swift) | — |
| Default permissions (`chat-permissions.json`) | done | `chat_format.rs` `chat_permissions_identico_a_swift`; `t8_andata_ritorno.rs` (the real Swift `ChatPermissionDefaults` both ways) | — |
| **Data › Write to the real data** (T8) | done | `passaggio.rs` (7 tests on the marker, 3 on the check); `passaggio.test.tsx` (6 cases); `smoke-t8.sh` | off; it turns on only with `scripts/passaggio-dati.sh --esegui --abilita` |

## Agents

| What | State | Proof | Gap |
|---|---|---|---|
| Detection from the login shell's PATH | partial | used by every test with `fixed_search_path` | the real login shell (`login_shell_path`) has no automatic test: **by hand** (Settings › Agents › Detect again, with a fake HOME) |
| Local models (Codex, Qwen) | done | `terminal_command.rs` `codex_and_qwen_keep_only_the_local_model` | — |
| Dangerous flags refused | done | `terminal_command.rs` `no_program_skips_permissions`; unit `no_default_skips_permissions`; `sessions_git.rs` `a_flag_in_the_prompt_is_not_a_dangerous_argument` | — |

## Themes

| What | State | Proof | Gap |
|---|---|---|---|
| JSON tokens, system + TeamSystem, light/dark, `Themes/` | done | `themes.rs` `valid_theme_with_system_fallbacks`, `invalid_themes_with_swift_messages`, `valid_import_is_installed_and_listed_invalid_not`; `theme.test.ts` | look side by side with Swift: **by hand** |

## Stubs that stay stubs

| What | State | Notes |
|---|---|---|
| «Real» MCP servers inside Cortex | as in Swift | Tauri has the bots' `cortex_*` server (T5), only for their turns |
| Attention owner beyond terminals | surpassed | Tauri has them for chats, Sessions, bots, pipelines (T3–T7) |

## Data and switch (T8)

| What | State | Proof |
|---|---|---|
| Round trip Swift ↔ Tauri (chats, index, pre-v11, projects, terminals, Sessions, permissions, agents, settings) | done | `t8_andata_ritorno.rs`; `smoke-t8.sh` point 8: `genera-t8.swift` (real Swift stores) writes, Tauri reads (same summary) and works, Swift reads back **and rewrites every file identical byte for byte** |
| Read-only check of a data folder | done | `passaggio.rs` `check_finds_broken_newer_legacy_and_links_without_touching_anything`, `check_permissions_and_bot_chats_with_the_app_rules`, `check_of_the_clean_swift_folder_and_the_cli` |
| Backup, check, marker, switching off, restore (also failed halfway) | done | `smoke-t8.sh` points 1–7 (`/tmp` only) |
| Two apps on the same data | done (Tauri side) | `instance.rs`, `data_dir.rs`, `chat_turns.rs` `swift_app_open_before_a_write_blocks_and_says_so`. Swift does not write `.instance.lock`: Tauri sees it only through `ps` |

## Checks by hand to do (Francesco)

1. Chat with the **real Claude** on a project in `/tmp` (README › Try the chat by hand, without
   `CORTEX_CLAUDE_BIN`): resume, a denied permission, Stop.
2. Terminal with the real Claude/Codex: WebGL ghosting, ⇧Enter, Reopen.
3. Session with a real agent, Approve and Discard.
4. Settings › Agents › Detect again (login shell's PATH).
5. Live view of a real note (copied to `/tmp`) next to Swift.
6. The switch (`README` › Switching to the real data) first as a dry run, then only if everything adds up.

Signature: ______________________ date: __________
