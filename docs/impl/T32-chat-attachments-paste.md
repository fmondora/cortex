# T32: Chat attachments: paste files, several at once, every engine (I32)

*Implementation spec, rev. 1, 12 Dec 2026. Common rules: `00-regole-comuni.md`. Source: `docs/improvements.md` I32.
Builds on T22f (`T22-engines-icons-resume-pipelines.md` §6, `tauri/README.md` «Attachments in area and bot chats
(T22f)») and on T31a's `fileRead` capability (`T31-agents-everywhere.md`). One round: **T32a**, after T31.*

## 0. Decisions (defaults, changeable by Francesco)

1. **Rust reads the pasteboard.** The webview only says «paste happened» (`paste_attachments { chatId }`); Rust
   reads `public.file-url` items from `NSPasteboard` itself. No path from the page is ever trusted.
2. **File URLs win.** A Finder copy also carries the file icon as an image and the names as text: when Rust finds
   ≥ 1 file URL, only the files are attached (no icon chip, no text inserted).
3. **Smokes never touch Francesco's clipboard.** The pasteboard is a trait; the app uses the general pasteboard;
   debug smoke builds may name a private one (`CORTEX_PASTEBOARD_NAME`, ignored in release builds).
4. **Non-Claude engines** get 📎/drop/paste iff `capability(engine).file_read == Yes` (T31a evidence); the
   reason otherwise stays «This engine has no verified file read».

## 1. T32a · Paste files

1. **Pasteboard** (`chat/pasteboard.rs`): `trait Pasteboard { fn file_urls(&self) -> Vec<PathBuf> }`, a macOS
   implementation (`objc2-app-kit` or the smallest permissive crate that reads `NSPasteboard`; motivated in
   `tauri/README.md`), a fake for tests. Non-macOS: empty list (Windows out of scope, I28).
2. **Command** `paste_attachments(chat_id)`: reads the file URLs (file scheme only, decoded, absolute), hands them
   to the **same** T22f copy code as drop (copied byte-for-byte, symlinks and folders refused with the reason,
   ≤ 20 MB each, sanitised names, collisions suffixed) and returns the T22f `attachOutcome` (`added`, `refused`).
   The 10-per-message limit counts chips already pending: past it, the rest is refused **by name**.
3. **Composer** (`chat/Composer.tsx`): on ⌘V, decided synchronously from `clipboardData.types`: text only → the
   default paste (unchanged); otherwise `preventDefault` and call `paste_attachments`. Files → one chip each, no
   «Drag the file instead». No file URL → today's image-bytes path (`onPasteImage`) for each `image/*` item;
   neither → `P.dragInstead` as today. Disabled composer → its reason, as today.
4. **Per engine.** `attachDisabledReason` and Rust `attachments_target` use `file_read` (§0.4) for bot chats and
   for T31c area chats; reaching the copies per engine: Claude as T22f (byte-identical argv), others through the
   flag their README «Engines» row documents (Qwen `--include-directories`, Grok `--add-dir` if read in its help;
   Codex: not enabled, its `fileRead` is not probed). The prompt block stays T22f's for Claude; other engines
   get «Attached files (read them with your file tool):» and the same lines.
5. **To verify, by hand (Francesco).** What Preview, Safari and the screenshot tool put on the pasteboard when
   several images are copied; the round adds a debug-only `CORTEX_SMOKE=pasteboard-dump` that prints the item
   types of the general pasteboard (types and counts only, never contents) for him to run.
6. **README** «Attachments (T22f)»: paste of files, the File-URLs-win rule, the per-engine table with `fileRead`.

## 2. Acceptance criteria

- Rust, fake pasteboard: 3 file URLs → 3 copies, byte-identical, sources untouched; a symlink and a folder
  refused with their reasons; 12 files → 10 added, 2 refused by name; 8 pending chips + 3 pasted → 1 refused;
  a non-`file:` URL ignored; a percent-encoded name decoded and sanitised.
- Rust: `attachments_target` allows a bot or area chat iff its engine's `file_read` is `Yes` (table test over
  every `Provider`, reading `capability()`); Claude argv with attachments byte-identical to T22f's.
- Vitest: a paste with file URLs (mocked invoke) shows N chips, no icon chip, no «Drag the file instead», no text
  inserted; a pasted image with no file URL works as today; a text-only paste inserts the text and calls no
  invoke; disabled reason per engine.
- Smoke `scripts/smoke-t32a.sh` (`CORTEX_SMOKE=chat-paste-files`, `/tmp/cortex-tauri-t32a`, a private pasteboard
  per §0.3): two files put on it, pasted in a bot chat and an area chat, the fake Claude reports both paths and
  SHA-256 equal to the sources; the general pasteboard's `changeCount` is the same before and after →
  `{"smoke":"ok","pasted":4,"identical":4,"generalPasteboardTouched":false}`.
- The T22f smoke and every existing chat test stay green.

## 3. Out of scope

Windows and Linux paste of files; sending images as anything other than a path; Ask and the Cortex chat.
