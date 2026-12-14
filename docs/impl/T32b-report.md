# T32b report: T32a review fixes (paste files)

*14 Dec 2026, branch `tauri`, on top of dd81b00 (T32a). Input: `/tmp/cortex-T32a-review.md` (adversarial review of
T32a, file:line at dd81b00). Spec: `T32-chat-attachments-paste.md`. One commit; no push, no merge, no install.*

## Counts

| Suite | Before (dd81b00) | After |
|---|---|---|
| `cargo test` (whole suite) | 894 passed, 0 failed (63 binaries) | **900 passed, 0 failed** (64 binaries; +6 `t32b_paste`) |
| vitest | 644 passed (53 files) | **651 passed** (54 files; +7 `t32b.test.tsx`) |

New tests: `tests/t32b_paste.rs` (6), unit `chat::pasteboard` (cases added to the 3 existing tests), `src/test/t32b.test.tsx`
(7). `tests/t32a_paste.rs` and `src/test/t32a.test.tsx` adapted to the new signatures (one assertion changed on
purpose, see M1).

## Findings

Each finding was first re-checked on dd81b00; all ten hold as described.

| # | Status | What |
|---|---|---|
| M1 | fixed | `platform::pasteboard::file_url_items` counts file URL items from item **types** (`public.file-url`), and returns `PasteRead { items: Vec<Option<String>>, denied }`: `None` when the item's data is missing or its file reference cannot be resolved. `chat::pasteboard::pasted` turns each `None`, and each `file:` URL the parser refuses (host, bad escape, `%2F`, unresolved `file:///.file/id=…`), into `Pasted::Gone(name)` → `Refused { name, "The file is no longer available." }` (name: the URL's last segment, decoded; `file` for a reference or no segment). So `added == [] && refused == []` now means «no file URL item at all» and the page cannot fall back to the Finder icon. URLs of another scheme stay ignored (spec §1.2). The T32a test that expected `file://server/share/x.txt` to be ignored now expects it refused by name. Tests: `m1_a_file_url_that_cannot_be_resolved_or_parsed_is_refused_by_name` (`file:///.file/id=0.0`, `file://host/x`), `m1_three_files_one_gone_two_added_one_refused_by_name` (path URL deleted → named `c.pdf`; and the Finder form: an unresolved reference among two files → refused as `file`), `m1_unreadable_items_are_refused_and_a_denied_read_says_so`; vitest «M1: file URLs Rust refuses are named…» (no `attachPasted`). |
| L1 | fixed | `paste_attachments(…, names)`: the page sends the file names its paste event shows (`pastedNames`: the event's `File` names, the lines of `text/plain`, the decoded last segment of `file:` lines in `text/uri-list`; each in NFC and NFD; a name with `/` also with `:`, as the Finder shows a `:` as `/`). Rust keeps a pasteboard path only if its `file_name()` is in that list; the others are refused «Not in the paste.». No path comes from the page. Tests: `l1_only_the_files_the_paste_event_named_are_attached` (a `.ssh/id_rsa` next to `a.txt` is refused and not copied; no names → nothing copied, both refused), vitest «a Finder paste sends the event's names to Rust», «the names a paste event shows». |
| L2 | fixed | `addPending` returns the cut attachments; `attachClipboard`, `attachPaths`, `attachPasted` add «<name>: At most 10 files in a message.» for each (and `attachPaths` names the paths it never sent too). Test: vitest «L2: two pastes in flight: each file cut past 10 is named». |
| L3 | fixed | `copy_sources` (drop, 📎 and paste) skips a source whose `FileId` (from `symlink_metadata`, the link itself not followed) was already seen. Test: `l3_the_same_file_through_two_paths_is_copied_once` (a path through a folder link, as `/tmp` vs `/private/tmp`), for paste and for drop. |
| L4 | fixed | `plain_relative` also checks the `/` segments (no empty, `.`, `..`), since `components()` drops them; `area_dirs` requires the chat segment to be a UUID (`chat::model::is_uuid`). Test: `l4_dot_and_empty_segments_and_a_non_chat_folder_are_not_attachments` (`resolve` refuses `attachments/./x.png`, `attachments//x.png`, `attachments/../attachments/x.png`; `area_dirs` gives nothing for those and for `attachments/not-a-chat/…`, one folder for a UUID chat). |
| L5 | fixed (partly by hand) | The command wraps the app pasteboard in `MainThreadPasteboard`: the read runs through `AppHandle::run_on_main_thread`, the blocking worker waits on a channel (10 s, then «The clipboard could not be read.»). Only items whose types include `public.file-url` have their data read, so a screenshot or an image is never read natively (types only). The composer sends a paste with image bytes and **no** `Files` type straight to the T22f bytes path, no Rust call (vitest «L5: image bytes without Files…»). Denied read: `PasteRead.denied` = `NSPasteboard.accessBehavior == AlwaysDeny` (asked only if the system answers the selector, macOS 15.4+) **or** every file URL item has the type but no data; then, if no file URL item could be read, the command fails with «Cortex may not read the clipboard.», which the composer shows (no fallback). Tested with the fake (`m1_unreadable_items_…`, vitest «a denied read says…»); the real system's behaviour is not testable here (see below). |
| L6 | fixed | `CORTEX_PASTEBOARD_NAME` is honoured only for a name starting with `cortex-smoke-` (and something after it); `put_file_urls` and `release` refuse any other name (so «Apple CFPasteboard find/drag/font/ruler» too). The smoke's name is now `cortex-smoke-t32a`. Unit test `the_general_pasteboard_is_never_a_private_one` extended. |
| N1 | fixed | `percent_decode` requires two ASCII hex digits (`%+1`, `%-f` refused). Unit test. |
| N2 | fixed | Every `file:` URL is resolved with `NSURL::URLWithString(..).filePathURL()` (any spelling of a file reference, e.g. `file://localhost/.file/id=…`); a string `NSURL` cannot parse goes to the Rust parser unchanged (which refuses an unresolved reference). Another scheme is left as is and ignored. |
| N3 | fixed | `attachDisabledReason` compares `agent.trim().toLowerCase()` (and the bot's provider), as Rust's `parse_agent`. Test: vitest «trimmed and lower case». |

## Verification

- `cargo +stable fmt`, `cargo +stable clippy --all-targets -- -D warnings`: clean.
- `cargo test`: **900 passed, 0 failed** (64 binaries; +6 `t32b_paste`).
- vitest: **651 passed** (54 files; +7 `t32b.test.tsx`). `npm run build` (tsc + vite): ok.
- T26a portability (`scripts/portability.sh`): `{"windowsErrors": 0, "lintNew": [], "ok": true}`.
- `scripts/check-english.sh`: ok once this report exists (before it, only the README's two links to it were flagged).
- Debug build `npm run tauri build -- --debug --no-bundle`: ok.
- Smokes: `scripts/smoke-t32a.sh` exit 0 (`{"smoke":"ok","pasted":4,"identical":4,"generalPasteboardTouched":false}`, disk
  ok; it now goes through the main-thread read, the names of the event and the `cortex-smoke-t32a` name);
  `scripts/smoke-t22f.sh` exit 0 (`attachments 1` and `2` ok, `pathsArrived 4`, `identical 4`, `afterRestart`).
- Note: one full vitest run right after the cargo suite failed the existing timing test `bench.test.tsx` («max < 8
  ms», as already seen in T32a); alone and in the next full run it passed.

## Self-review of the diff (done before committing)

Read the whole diff looking for regressions of T22f/T32a and for ways around the fixes:

- **Fixed:** N2 as first written resolved every `file:` URL through `NSURL` and dropped one `NSURL` could not
  parse (`URLWithString` → nil): a valid but oddly escaped URL would have become «no longer available». Now such a
  string goes to the Rust parser unchanged (which still refuses an unresolved reference or a host).
- **Fixed:** `tsc` caught the fake backend's `pasteAttachments` still typed with three parameters.
- **Considered, kept:** a «screenshot-only» rule wider than the asked one (all files images and no text) was
  rejected: WebKit hides `text/plain` when the pasteboard may hold file paths, so a Finder copy could look like a
  screenshot and paste its icon. Only «image bytes, no `Files`» skips Rust, as asked; in WKWebView a screenshot
  probably carries `Files`, so it still goes to Rust, which reads only item types for it (no file URL item → no
  data read) and falls back to the bytes as in T22f.
- **Considered, kept:** «denied» is not raised when the pasteboard shows no file URL item at all, so an image
  paste under «always deny» keeps the bytes path; the message appears only when file URL items exist and none
  could be read.
- **Considered, kept:** the main-thread read cannot deadlock: the worker holds no store lock while it waits, the
  main thread never waits on the worker, and the wait is bounded (10 s → an error, not an empty outcome).
- **Considered, kept:** the stricter `plain_relative` applies to every stored attachment path; real ones are
  `attachments/<UUID>/<sanitised name>` or `bots/<slug>/attachments/<chat>/<name>` (sanitised names never are
  empty, `.` or `..`), so no sent attachment stops resolving.
- **Known limit, not fixable without the real Finder:** L1 depends on what the paste event shows (see «by hand» 1).

## Not tested here

- The real general pasteboard: no test or smoke reads or writes it (only `FakePasteboard` and the private
  `cortex-smoke-t32a` pasteboard). So: what WKWebView really puts in a Finder paste event (real `File` names, or only
  the icon as `image.png` with `text/plain` hidden — WebKit hides plain text when the pasteboard may hold file
  paths), whether a real file reference that no longer resolves gives `nil`, and what `stringForType` returns when
  macOS denies the read, are not observed.
- `accessBehavior` on a real system and the «Allow paste» alert: not triggered here.
- The main-thread hop is exercised only by the T32a smoke (the real command on the private pasteboard), not by cargo
  tests.
- Windows: compiled only (portability check); paste of files there stays empty, as in T32a.

## For Francesco, by hand (debug app)

1. **The L1 binding with the real Finder** (most important): ⌘C of 2–3 files in the Finder, ⌘V in an area chat and
   in a Claude Code bot chat: one chip each. If instead every file comes back «Not in the paste.», WKWebView's event
   carries neither the real file names nor the names as text, and L1 must take the names another way: tell me.
   Try once with a name with an accent and one with «:» shown as «/».
2. ⌘C of a file in the Finder, empty the Trash after deleting it (or eject its volume), ⌘V: «file: The file is no
   longer available.», no `pasted-….png` chip.
3. A screenshot to the clipboard (⌃⌘⇧4), ⌘V: one `pasted-….png` chip, no prompt from macOS.
4. System Settings → Privacy → Paste from other apps (if Cortex is listed): set «Deny», ⌘V of Finder files: either
   the files attach (macOS counts the read as user-initiated paste) or «Cortex may not read the clipboard». A silent
   icon chip would be a bug.
