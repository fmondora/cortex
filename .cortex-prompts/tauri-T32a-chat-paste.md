# Tauri round T32a: paste files in chats, several at once, per engine (I32)

You are on the `tauri` branch of the repo `~/wip/personal/cortex`. Rounds up to T31c are done (see `tauri/README.md`
and `git log`; everything is in English). Implement **T32a** in **one commit**.

Read first, in full:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T32-chat-attachments-paste.md` (all of it is this work; §0 lists defaults Francesco may still
   change: follow them as written).
3. `docs/improvements.md` I32, `docs/impl/T22-engines-icons-resume-pipelines.md` §6 (T22f),
   `docs/impl/T31-agents-everywhere.md` §1.6 (`fileRead`).
4. The code: `src/chat/Composer.tsx`, `src/chat/attachments.ts`, `src-tauri/src/chat/attachments.rs` and the copy
   code used by drop, `src-tauri/src/chat/store.rs` (`attachments_target`), `src-tauri/src/bots/model.rs`
   (`capability`, `file_read`), `tauri/engines-probe.json`, `tauri/scripts/smoke-t22f.sh`, the T22f tests, and
   `tauri/README.md` «Attachments in area and bot chats (T22f)».

Notes for this round:
- Rust reads the pasteboard itself; the page never sends a path. File URLs win over the icon image a Finder copy
  also carries.
- **Never touch Francesco's clipboard**: tests use the fake pasteboard; the smoke uses a private named pasteboard
  (`CORTEX_PASTEBOARD_NAME`, debug builds only) and asserts the general pasteboard's `changeCount` is unchanged.
  Do not write to the general pasteboard, not even to try it.
- `CORTEX_SMOKE=pasteboard-dump` prints item types and counts only, never contents; do not run it on the general
  pasteboard yourself: it is for Francesco.
- Per-engine enablement reads `capability().file_read`; do not flip any capability (that is T31a's evidence).
- Claude argv with and without attachments byte-identical to T22f's; the T22f smoke stays green.
- **Smokes use fixed `/tmp` paths** (`/tmp/cortex-tauri-t32a` and those of the other smokes): run them **one at a
  time**, never in parallel.
- Each acceptance criterion needs a test or a smoke assertion that **fails without your change**; name it in the
  report. If a smoke check flakes, make it robust, do not weaken it.
- If the working tree already has uncommitted changes for this round, they are your own earlier partial work:
  keep them, check what is missing, and continue.
- **Do not close or touch** any running Cortex instance (Francesco has the Release open on the REAL data; the Cortex
  Dev Bot may be running). Do not build the Release bundle; do not install anything in `~/Applications`.
- Commit message: `Cortex Tauri T32a: <what>` plus a body (what and why).

Rules for this work:
- Language: everything you write is in English. Do NOT rename persisted formats.
- Files you may change: `tauri/`. `docs/`, `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml`,
  `prototype-ux/` are read-only.
- **No secret anywhere**: fake values only.
- **No push, no tag, no release, no `gh` call that writes.**
- Never launch the real `claude` (nor codex, qwen, grok, gemini): fake CLI only. Never start the app without
  `CORTEX_DATA_DIR` in `/tmp/...` or a fake `HOME` in `/tmp/...`. No sudo, no global installs, no network in tests.
- New dependencies: only permissive licenses (MIT, Apache-2.0, BSD, ISC, Zlib), listed in `tauri/README.md` and the
  report.
- Do not use background subagents, Playwright, browsers or MCP servers. Work in the foreground.
- **Verify** with the standard verification of `00-regole-comuni.md` (`cargo fmt --check`,
  `cargo clippy --all-targets -- -D warnings`, `cargo test`, vitest, `tsc`, debug build), the T26a portability
  check and all existing smokes (zsh, one at a time). Fix until everything is green.
- Do not commit files in `.cortex-prompts/`. Leave the working tree clean.
- Report: write the details to `/tmp/cortex-T32a-report.md` (what changed, each acceptance criterion ok / not ok
  with the test that proves it, smoke output, deviations, new dependencies with license, the hand checks left to
  Francesco). Your final answer is short: one commit, green or not, and the path of the report.
