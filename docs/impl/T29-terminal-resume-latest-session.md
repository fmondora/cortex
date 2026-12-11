# T29: A Claude terminal resumes the latest conversation (I30)

*Implementation spec, rev. 1, 11 Dec 2026. Common rules: `00-regole-comuni.md`. Source: `docs/improvements.md` I30
(read it first: its «Today» was verified on the code; the points marked *inference* were not). One round:
**T29a**.*

## 0. Decisions (defaults, changeable by Francesco)

1. **Promotion on content.** A new live id becomes the resume target only once that conversation has a
   `UserPromptSubmit` or `Stop` event. A `/clear` followed by nothing keeps the previous target (an empty session
   may have no transcript to resume). Cortex does not check Claude's session files: `~/.claude/` is never read.
2. **Fallback.** `--resume <latest>` that fails at start (exit within 5 s with a non-zero code) is retried once with
   the previous id from the history. Never `--continue`.
3. **History.** New optional key `claudeSessionHistory` on the terminal record: previous ids, newest first, at most
   5. Diagnosis only; nothing in the UI.
4. **Owner conflict.** If the new id is already owned by another live chat or terminal, the terminal still follows
   it (it is what the user did), the claim is skipped and the conflict logged. No new UI in T29a.

## 1. Goal

After `/clear`, `/resume` to another conversation (or any other change of Claude's live session id), «Reopen» and
the idle pause bring back the conversation the user was last working in, in a terminal and in a chat's live
terminal.

## 2. Scope

1. **Hook.** `SessionStart` added to the `--settings` file (`claude_session/hooks.rs` `settings_value`): kind
   `session-start`, text = `source`. `waits_for_user` is false for it; the pause logic is otherwise unchanged.
2. **Follow.** In `check_hooks` (`terminal/store.rs`), and once more on exit before the turns file is removed: the
   last event whose `session_id` is a valid UUID and differs (case-insensitively) from the current id moves the
   runtime's id; the record's `claude_session_id` moves too when rule 0.1 allows, lowercased, saved atomically,
   the old id pushed on the history; `claude_session_used` = true; the owner claim moves (rule 0.4).
3. **Chat.** A bound chat gets the new id and `session_started` = true in the same step. On exit, the turns copied
   to the chat (`chat_terminal.rs` `exited`) are those of every id the terminal had in the stretch, in order.
4. **Reopen.** `claude_launch` unchanged in shape (`--resume <record id>`); the fallback of rule 0.2 in the launch
   path, with the reason in the tab if both fail.
5. **README** (`tauri/README.md`, «Chat and terminal»): the terminal follows `/clear` and `/resume`.

## 3. Out of scope

- Old records without an id (`--continue`): unchanged.
- Codex, Qwen, Grok, Gemini, Shell terminals. Chat `-p` turns (they already follow the id from the stream).
- Reading Claude's transcripts or session files. Any UI for the history.

## 4. Acceptance criteria

- Rust, fake hook lines in the turns file, on the built argv:
  - `session-start` `clear` with a new id, then a prompt with that id → record id = new, history = [old], reopen
    argv `--resume <new>`;
  - `clear` with no event after it → reopen `--resume <old>`;
  - `session-start` `resume` with another conversation's id + a `Stop` → that id;
  - malformed id (`"abc"`, empty, missing) → ignored; uppercase UUID → stored lowercased; case-only difference →
    no change;
  - lines in another terminal's turns file → this terminal unchanged;
  - bound chat: new id and `session_started`; its next turn's argv has `--resume <new>`; the span's turns include
    both ids';
  - fallback: a fake Claude that fails `--resume <new>` → second launch `--resume <old>`, never `--continue`.
- Rust: `--settings` declares five hooks with `SessionStart`; a record without `claudeSessionHistory` reads, one with
  it round-trips, unknown keys kept; the history never exceeds 5.
- Smoke `tauri/scripts/smoke-t29a.sh` (`CORTEX_SMOKE=terminal-resume-latest`, fake Claude, `/tmp`): a Claude
  terminal, a line, the fake emits `SessionStart` `clear` + a prompt with a new id, the terminal is paused by the
  idle policy (short limit in the fixture settings), reopened → argv `--resume <new>`. Then the same through
  «Continue in terminal» from a chat, «Back to chat», a chat turn → `--resume <new>`. Report
  `{"smoke":"ok","terminalResume":"new","chatResume":"new","fallbackToContinue":0}`.
- Hand check (Francesco, real window, real `claude`): `/clear`, write a line, let it idle out, reopen → the latest
  conversation.

## 5. Hard rules

- Zero migration: `claudeSessionHistory` is additive and optional; real data works on first start.
- Argv of every other launch byte-identical; existing tests pass (the four-hooks settings test is updated to five,
  nothing else).
- Never launch the real `claude`; fake CLI only. Never read `~/.claude/`.
