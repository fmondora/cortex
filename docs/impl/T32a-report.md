# T32a report: paste files in chats, several at once, per engine (I32)

*13 Dec 2026, branch `tauri`, on top of 9089e70 (T30, T31, T33, T33b, T34, I36). Spec:
`T32-chat-attachments-paste.md` (§0 defaults followed as written). One commit; no push, no tag, no release.*

## What changed

**Rust**
- `src/chat/pasteboard.rs` (new): `trait Pasteboard { fn file_url_strings(); fn file_urls() -> Vec<PathBuf> }`,
  `path_of_file_url` (`file:` scheme only, host empty or `localhost`, percent-decoded, UTF-8, absolute, no NUL, no
  escaped `/`, a folder's trailing `/` dropped so a link to a folder stays the link), `file_paths` (each once, in
  order), `SystemPasteboard` (general pasteboard; a private named one only in debug builds via
  `CORTEX_PASTEBOARD_NAME`, never the general pasteboard's own name), `FakePasteboard` for tests, `file_url_of`.
- `src/platform/pasteboard.rs` (new): `NSPasteboard` through `objc2-app-kit` (macOS): the `public.file-url` of each
  item (a Finder file reference `file:///.file/id=…` resolved to its path URL), `change_count`, `item_types`
  (types only), `put_file_urls` (named pasteboards only, the general one refused), `release`. Elsewhere: empty.
- `ChatStore::paste_files(project, chat, &dyn Pasteboard, pending)`: the chat's checks first (the pasteboard is not
  read when the chat cannot take attachments), then the **same** copy code as drop and 📎 (`copy_sources`, extracted
  from `attach_files` unchanged), with room = 10 − pending; the rest refused by name. Returns T22f's `AttachOutcome`.
- Command `paste_attachments(projectId, chatId, pending)`; `AppState.pasteboard`.
- Per engine: `attachments::engine_reads_files(p)` = `capability(p).file_read == Yes` (the bots' runner now uses it
  too); `attachments_target` refuses an **area** chat whose T31c `agent` has no verified file read (before T32a a
  Codex or Grok area chat could attach). Reason, Rust and UI: «This engine has no verified file read».
- Prompt block per engine: Claude keeps T22f's header; other engines «Attached files (read them with your file
  tool):» (`prompt_with`, `block_header`, used by send, Retry, Restart with summary, Allow and retry).
- `TurnPlanRequest.attach_dirs`: an area chat's attachments folders reach a non-Claude agent's plan;
  `EngineAreaAgents` passes them as `add_dirs` → Qwen Code `--include-directories` (its README «Engines» flag).
  Qwen's note for folders it cannot take is worded for attachments in area chats.
- Debug smokes: `chat-paste-files` (`smoke_paste_prepare`, `smoke_paste_report`) and `pasteboard-dump` (prints item
  types and counts, exits before any data folder, lock or window).

**Frontend**
- `Composer.tsx`: ⌘V decided synchronously from `clipboardData.types`: text only → default paste; `Files` or
  `image/*` → `preventDefault` → `attach.onPasteFiles()` (Rust); no file URL → the T22f image-bytes path for the
  image files taken at event time; neither → «Drag the file instead». Disabled → its reason, as before.
- `state/chats.ts` `attachClipboard` (passes the pending chip count; refused files listed by name).
- `chat/attachments.ts`: `engineReadsFiles(provider, caps)`; `attachDisabledReason(place, writable, caps)` with the
  area chat's `agent`; `ChatPane` loads the capabilities when the chat's engine is not Claude.
- IPC client `pasteAttachments`, smoke calls; `chat/smokePaste.ts`; `App.tsx` hook; labels.

**Scripts, README**: `scripts/smoke-t32a.sh`; README: round summary, status line, «Paste of files (T32a)» with the
per-engine table, acceptance table, smoke section, dependency row.

## Acceptance criteria

| Criterion | OK | Proof (fails without the change) |
|---|---|---|
| Fake pasteboard: 3 file URLs → 3 copies, byte-identical, sources untouched | ok | `tests/t32a_paste.rs` `three_file_urls_three_identical_copies_sources_untouched` |
| A symlink and a folder refused with their reasons | ok | `a_symlink_and_a_folder_are_refused_with_their_reasons` (also a link to a folder written with a trailing `/`) |
| 12 files → 10 added, 2 refused by name | ok | `twelve_files_ten_added_two_refused_by_name` |
| 8 pending chips + 3 pasted → 1 refused | ok | `eight_pending_chips_and_three_pasted_one_refused`; vitest `t32a` «8 chips pending…» |
| A URL other than `file:` ignored | ok | `non_file_urls_ignored_and_a_percent_encoded_name_decoded_and_sanitised`; unit `chat::pasteboard::tests::file_urls_decoded_others_ignored` |
| A percent-encoded name decoded and sanitised | ok | same test (`Q4%3A%20plan%20%28v2%29%20%C3%A9.pdf` → `Q4 plan (v2) é.pdf`) |
| `attachments_target` iff `file_read` = Yes, every `Provider`, bot and area chats | ok | `attachments_follow_each_engines_file_read` (area: through `agent`; bots: through `BotRunner::reads_files` wired as in the app) |
| Claude argv with attachments byte-identical to T22f's | ok | `t22f_attachments.rs` unchanged and green (`area_argv_gains_add_dir_only_with_attachments`, `message_form_and_the_turn_reads_every_path`); `a_claude_area_chat_keeps_the_t22f_prompt_block`; smoke-t22f green |
| Other engines: generic block + their flag | ok | `a_qwen_area_chat_reaches_its_attachments_with_include_directories` |
| Vitest: file URLs → N chips, no icon chip, no «Drag the file instead», no text | ok | `src/test/t32a.test.tsx` «a Finder paste asks Rust…» |
| Vitest: pasted image without file URL works as today | ok | t32a «a pasted image with no file URL…»; `t22f.test.tsx` unchanged and green |
| Vitest: text-only paste inserts the text, no invoke | ok | t32a «a text-only paste is the default one…» (the event is not prevented, so the browser inserts the text; jsdom cannot show the insertion itself) |
| Vitest: disabled reason per engine | ok | t32a «the reason follows each engine’s fileRead…», Qwen bot on, Codex area chat off (paste asks nothing), Qwen area chat on |
| Smoke `chat-paste-files` | ok | `scripts/smoke-t32a.sh` (below); without the change the composer pastes the icon image as `pasted-….png` and the line fails |
| T22f smoke and every chat test green | ok | smoke-t22f exit 0; cargo 894/894; vitest 644/644 |

## Verification

- `cargo fmt --check` (rustfmt of the `stable` toolchain, same 1.99.1 build: the pinned toolchain has the
  `minimal` profile, no rustfmt/clippy, and nothing was installed), `cargo clippy --all-targets -- -D warnings`
  (same): clean.
- `cargo test`: **883 → 894** passed, 0 failed (63 binaries; +8 `t32a_paste`, +3 unit `chat::pasteboard`).
- vitest: **636 → 644** passed (53 files; +8 `t32a.test.tsx`). `npm run build` (tsc + vite): ok.
  Note: once, during a run in parallel with a cargo build, the existing `bench.test.tsx` timing assertion (max < 8
  ms) failed; it passed in every later run with the machine idle.
- Debug build `npm run tauri build -- --debug --no-bundle`: ok.
- T26a portability (`scripts/portability.sh`): `{"windowsErrors": 0, "lintNew": [], "ok": true}`.
- English check: ok, 539 files.
- Every smoke (`scripts/smoke-*.sh`, zsh, one at a time): 48 of 48 exit 0 (smoke-t8 after the fixture fix below).

Smoke T32a output (three runs, all identical):

```
paste: {"smoke":"ok","pasted":4,"identical":4,"generalPasteboardTouched":false}
paste: exit 0 in 1429 ms
paste: disk ok
```

## Deviations

1. **Pre-existing reds on HEAD, fixed** (the round's rule «fix until everything is green»), behaviour unchanged:
   - `cargo fmt --check` failed on HEAD in `bots/mcp.rs`, `owned.rs`, `tests/t33b_bot_full.rs`,
     `tests/t34_full_guard.rs` (and one block of `chat/store.rs`): formatted, whitespace only.
   - The T26a portability lint failed on HEAD: T34's `owned.rs` used `std::os::unix` (`PermissionsExt`,
     `MetadataExt`) and platform `cfg`s outside `src/platform/`, and the ratchet forbids new allowlist entries. The
     three pieces moved, unchanged, to `platform::fs_safety` (`perm_bits`, `set_perm_bits`, `change_stamp`); every
     T33/T33b/T34 test is green.
   - `check-english` (smoke-t13c) failed on HEAD on the PM's spec (`non-`file:``): the English «non-» prefix rule
     now also applies before a code span (`scripts/check-english.mjs`).
   - smoke-t8 failed on HEAD: «Swift fixtures not up to date», because commit 83c3b43 (I25) changed the Swift app's
     Codex/Qwen defaults after the fixture was written. `tests/fixtures/swift/t8/dati/agents.json` regenerated from
     what the Swift app writes today; `t8_andata_ritorno`, `t20a_seed`, `passaggio` green, smoke-t8 ok.
2. The 10-file limit's pending count comes from the page (`pending`): Rust cannot know the chips (they are in the
   page's memory; an unsent copy left on disk after a quit must not count). A wrong count can only give the page
   copies it then caps itself (`addPending`), and Send checks ≤ 10 again.
3. «Text only» = no `Files` and no `image/*` type: a paste with other non-text types keeps the default paste, so
   nothing that pastes today is intercepted unless it carries files or an image.
4. Grok: not enabled (`fileRead` to verify); no `--add-dir` was read in its help, so its folders would only be
   named in `--rules`. Codex: not enabled (its `fileRead` is not probed). No capability was flipped.
5. A `%2F` in a file URL's path is refused (it would turn a name into another path); no macOS file name has one.
6. No separate reviewer agent: the round's prompt forbids background subagents; the diff was reviewed in place
   (the `%2F` and trailing-slash cases came from that).

## New dependencies

| Crate | Version | Licence | Why |
|---|---|---|---|
| `objc2-app-kit` (macOS only) | 0.3.2, `default-features = false`, `std`, `NSPasteboard`, `NSPasteboardItem` | MIT OR Apache-2.0 OR Zlib | `NSPasteboard`; already in the lock file through Tauri (no new crate) |
| `objc2-foundation` (existing) | 0.3.2, + features `NSArray`, `NSURL` | MIT | the pasteboard's items, file reference URLs resolved |

No npm dependency.

## Left to Francesco (by hand)

1. `CORTEX_SMOKE=pasteboard-dump tauri/src-tauri/target/debug/cortex-tauri` after copying several images in
   Preview, in Safari, and with the screenshot tool (⌃⌘⇧4): it prints item types and counts only. Was not run on the
   general pasteboard here (only on private ones: `{"items":0,…}`).
2. In the debug app on real use: ⌘C of several files in the Finder, ⌘V in an area chat and in a Claude Code bot chat:
   one chip each, no icon chip. Then a screenshot copied to the clipboard: one `pasted-….png` chip.
3. Whether recent macOS shows a «paste from another app» prompt when Rust reads the pasteboard right after ⌘V.
4. A Qwen Code bot or area chat with an attachment on the real Qwen Code (`--include-directories`), never run here.
