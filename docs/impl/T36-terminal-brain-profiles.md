# T36: Terminal brain picker, Full by default, profiles (I35)

*Implementation spec, rev. 1, 14 Dec 2026. Common rules: `00-regole-comuni.md`. Source: `docs/improvements.md` I35
(Francesco agreed, 14 Dec 2026). One round, terminal first. Chats, Sessions and bots keep their pickers for now.*

## 0. Decisions

1. **One picker, `BrainPicker`** (`src/terminal/BrainPicker.tsx`), used by «+ New terminal», the empty terminal
   state (every brain, not only Shell and Claude Code) and the terminal header. One row per brain: a monogram
   badge (no vendor logo: third-party marks are not used), the name, the model from a list, the profile, and the
   state. The word in the terminal UI is **brain**.
2. **States** (`terminal_brains`, Rust):
   - *ready*;
   - *needs sign-in*: Codex without `<codex home>/auth.json` or `OPENAI_API_KEY`, Grok without
     `~/.grok/<auth file>` or `XAI_API_KEY` (presence only; Claude's login lives in the Keychain and is never read);
   - *not installed*: detection did not find it;
   - *disabled by the probe*: `tauri/engines-probe.json` records a status other than `probed`, `needs-sign-in`,
     `not-installed`, `no-headless-mode` (none today).
   Each state but *ready* has a reason and an inline fix: «Sign in» shows the exact command, «Install» says where
   Cortex looks and offers «Detect again», «Why disabled» shows the probe's note.
3. **Claude terminals start in Full** when the user opens them: no `--permission-mode`, no `--tools`,
   `--disallowedTools` or `--allowedTools`, as a `claude` typed in Terminal.app; Cortex keeps its session flag and
   its `--settings` file (hooks, theme). The T33 rule holds: in the area's main folder Full needs the area's
   confirmation once (`chat-full-mode.json`, the same one chats use, revocable in the sidebar); without it the
   opening asks, and a start without it (a background reopen, after a revoke) runs in Read with one line. A
   worktree needs nothing. Bot terminals never get this default (they start in Settings › Chat's default, never
   Full). I25 holds: no path passes `auto` or `bypassPermissions`.
4. **Profiles.** Claude Code: Read, Plan, Edit, Full, plus the user's own settings files
   `<claude config dir>/settings.<name>.json` (not `settings.json`, not `settings.local.json`), passed as exactly
   `--settings <file>`; a user profile is Full-class (no forced mode, the area confirmation on the main folder) and
   replaces Cortex's own `--settings` file for that start (one `--settings` only; hooks and theme are off, the
   terminal says so). Codex: «Default» (its own `~/.codex` defaults, no flag, as today) plus the
   `[profiles.<name>]` of `<codex home>/config.toml`, passed as `--profile <name>` (only the names are read).
   Grok, Qwen Code, Gemini: «Default» only. Read, Plan and Edit are Claude-only (no verified equivalent here). A
   missing user profile starts Claude in Read and Codex in its default, with one line.
5. **Models.** Claude Code: Default, `fable`, `opus`, `sonnet` (the aliases `claude --help` names), passed as
   `--model`. Other brains: Default only (their configured model, as today).
6. **Per-area default**, remembered in `<data>/terminal-defaults.json`
   (`{ "version": 1, "areas": { "<AREA-UUID>": { "program", "profile", "model" } } }`, Tauri-only): the last
   brain, profile and model the user opened or switched to. Bots and «Continue in terminal» do not change it.
7. **Switching** brain, profile or model restarts the terminal in the same tab with a one-line notice. Claude to
   Claude resumes (`--resume`); any other switch starts a new conversation and says so. A terminal bound to a chat
   («Continue in terminal») keeps Claude Code; its profile is the chat's mode (as T24a), user profiles are not
   offered there.
   *Changed in implementation:* a used plain Claude terminal becomes a chat at its first prompt (T10a), so
   «keeps Claude Code» would lock the bar's picker after one line. A built-in mode still goes through the chat;
   another brain, a user profile or a model makes the terminal leave the chat (the chat keeps its conversation,
   the terminal gets a new session id), with one line.
8. *Added in implementation:* a Full terminal that becomes a chat makes a Full chat
   (`create_linked_in_mode(.., full_chosen)`), under T33's rule (the area's confirmation in the main folder,
   never in bot mode); otherwise the chat, and the next restart, would drop to Read.

## 1. Acceptance

- Rust: argv of a new user Claude terminal (no area default) has no `--permission-mode`, `--tools`,
  `--disallowedTools`, `--allowedTools`; main folder without the area confirmation → `Conflict`, with it → Full and
  the area confirmed; a bot terminal starts in the Settings default; a Full record on main without the
  confirmation starts in Read with its line.
- Rust: a Claude user profile passes exactly `--settings <file>` and no Cortex settings file; a Codex profile passes
  exactly `--profile <name>`; missing ones fall back with one line; profile names from a fixture HOME only.
- Rust: no profile or default yields `auto` or `bypassPermissions`.
- Rust: the per-area default round-trips; the switch rewrites program, profile, model and restarts with a notice.
- Vitest: the picker in each state with its fix; the model from a list; «+ New terminal», the empty state and the
  header use it; switching calls the backend and the restart notice shows.

## 2. Hard rules

No real `~/.claude`, `~/.codex`, Keychain or running Cortex in tests (fixture HOME in `/tmp`); no real agent turn.
