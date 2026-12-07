# T20: The open improvements I1, I4, I5, I6, I7

*Implementation spec, rev. 1, 7 Dec 2026. Common rules: `00-regole-comuni.md` (English; user-facing name
«Area», identifiers stay `project`). Source: `docs/improvements.md` I1, I4–I7; Francesco's go-ahead of 7 Dec
2026 («Implementa tutto» (“Implement everything”)). Excluded: T16b (on hold, superseded by T18/T19) and I8–I11
(they live on the `bot/dev` branch only).*

## 0. Status of each entry on the code at 130c707 (checked by the PM)

| Entry | Status | What is left |
|---|---|---|
| I1 «Running» says who started what | **Mostly done in T12** (`running.rs` `Workdir`, `starter_names.rs`, labels `byBot`/`fromChat`/`byPipeline`/`bySchedule`/`byAgent`, «Group by who started it», smoke-t12) | The bar-1 badge tooltip still says only «Running: N»; audit that no title repeats the program; audit of `Starter::User` call sites (the ones left are user actions from the UI: pipelines started by hand, Sessions started by hand). |
| I4 Seed/import command | **Not done** | Everything. |
| I5 Checks, docs, «To triage» | **Not done** (no `cortex_run_check`, no «To triage» anywhere in the code) | Everything. |
| I6 English bot prompt | **Mostly done** (prompt English since T13a: «answer in the language the user writes in»; `## Rules from the chat` with the legacy Italian heading still read) | The per-bot «Reply language» setting; a test that the rendered prompt has no Italian; the reader for other legacy Italian headers in generated sections, if any are left. |
| I7 Bot timers under smoke | **Not done** (the timer thread `orari-bot` in `bots/mod.rs` never runs in smoke modes) | Everything. |

Three rounds, in order: **T20a** (I4), **T20b** (I5), **T20c** (I7, plus the I6 and I1 leftovers).

## 1. T20a · Seed/import command (I4)

1. Headless mode of the same executable: `cortex-tauri --seed <manifest.json>` (alias `--import`), plus
   `--dry-run`. No window, no WebView, no timers; exits when done. Prints one JSON report on stdout:
   `{"ok":bool,"dryRun":bool,"areas":[{"name","folder","status":"created"|"exists"|"conflict","id"}],
   "bots":[{"name","status",...,"conflicts":[field…]}],"errors":[…]}`; exit code 0 when no conflict and no
   error, 2 on conflicts, 1 on errors.
2. Manifest (JSON, documented in the README with an example): `areas: [{name, folder}]`, `bots: [{name,
   platform, mode, enabledAreas: [area name or folder], role?, color?, symbol?, soul? | soulFile?, memory? |
   memoryFile?, schedules?: [{cron, prompt}]}]`. Persisted keys stay as on disk (`enabledProjects` etc.); the
   manifest is a new input format and may use «area» words. Relative paths resolve against the manifest's
   folder.
3. Creation goes through **the same store code the UI uses** (projects store, bots store, validation,
   atomic writes, slug rules); no hand-written JSON. Idempotent: an area is matched by folder (canonical
   path), a bot by name; an existing item with different settings is reported as `conflict` (with the field
   names) and **never overwritten**; running twice gives all `exists`.
4. Data dir: honors `CORTEX_DATA_DIR`; on the real data folder it behaves exactly like the app: refuses unless
   write access is enabled (`tauri-scrittura.json`) and no Swift Cortex is open; read-only → clear English
   error, nothing written. The instance lock is respected (refuse if a Cortex instance holds the data dir).
5. `--dry-run` prints the same report with what would be created, writes nothing (not even a lock file
   left behind).

Acceptance (T20a):
1. A manifest in a `/tmp` data dir creates one area and one bot; the UI then lists them (Rust test + smoke
   that starts the app on the seeded dir in a list-only smoke mode or reads them through the stores).
2. Running it twice is a no-op (second report: all `exists`).
3. A conflicting existing bot is reported and left byte-identical.
4. A data dir without write access: clear error, nothing written; a held instance lock: refused.
5. Files written are byte-compatible with what the UI writes (same store code; round-trip test with the
   Swift fixtures of T8).
6. `--dry-run` writes nothing (directory snapshot before/after).
7. Smoke `tauri/scripts/smoke-t20a.sh` (`/tmp` only, fake HOME): seed, seed again, conflict, dry-run;
   prints `{"smoke":"ok","created":2,"secondRun":"exists","conflict":true,"dryRunWrites":0}`; exit 0 < 60 s.

## 2. T20b · Checks, docs through Sessions, «To triage» input (I5)

1. **`cortex_run_check { projectID, sessionID?, check }`** on Cortex's MCP server:
   - Runs only a check **declared by the repo** in `.cortex/checks.json` (`{"checks":{"<name>":{"command":
     ["prog","arg"…],"timeout":<seconds ≤ 3600>,"summary"?:"tests"}}}`): argv array, no shell string, run in
     the area folder or in the given Session's worktree (the Session must belong to the area). Never takes a
     command or arguments from the bot. Unknown check → refused.
   - Own process group, timeout kills the whole group (SIGTERM then SIGKILL) and reports `timeout`; output
     captured with a size cap; no stdin.
   - Returns `{check, status: "ok"|"failed"|"timeout", steps:[{name, exit, summary}], testsPassed?,
     testsFailed?, durationMs}`; `summary` is a short tail of the output; test counts parsed for known
     formats (cargo test, vitest) when `summary: "tests"`.
   - Permissions: area must be enabled for the bot. «Ask»: a proposal (Attention with Approve/Reject, like
     Sessions); «Accept edits» and «Approve for me»: runs **inside Sessions only** (no `sessionID` → proposal);
     «Full access»: runs. Logged in the MCP call log (T18b) without output.
   - Running lock: a check in a worktree holds the worktree like a Session agent (T14 R-4/R-5 rules).
2. **Docs through Sessions**: no new write tool. The bot writes docs by starting a Session (already a
   proposal after T12) and proposing the merge; document this in the bot system prompt line about tools.
3. **«To triage» input** (PM design decision, since no inbox exists yet):
   - «To triage» items are **notes of an area tagged `triage`** (front-matter `tags` or an inline `#triage`;
     the scanner already reads tags). No new note format, Cortex never edits the note.
   - Attention page gets a «To triage» section listing them per area (title, area, date) with «Open» and
     «Mark handled». Handled state lives in `<data>/triage-state.json` (new, additive: item key = area id +
     note path + content hash of the first read), never in the note.
   - A bot opts in with an optional `bot.json` key `triageInput: true` (Tauri-only; Swift ignores unknown
     keys — verify, else keep it in the Tauri settings) and a toggle in the bot's Settings («Receives To
     triage items»). Each new, not-handled item in an area enabled for the bot becomes **one task** for that
     bot (existing task mechanism, `Trigger::Task`), once; never for bots without the opt-in or without the
     area. The bot closes it with `cortex_task_reply`; Cortex then marks the item handled «by <bot>».
4. All strings English in `labels.ts`; the bot system prompt mentions `cortex_run_check` and the triage tasks.

Acceptance (T20b):
1. A check declared in a `/tmp` fixture repo runs in a Session worktree and returns structured steps with
   test counts (Rust test with a fake test command printing cargo/vitest-like summaries).
2. An undeclared check, or any attempt to pass a command, is refused.
3. A timeout kills the whole process group (child of child included) and reports `timeout`.
4. An area not enabled for the bot is denied; mode rules (proposal in «Ask», Sessions only in «Accept
   edits»/«Approve for me») hold (Rust test matrix).
5. A new `#triage` note becomes a task for an opted-in bot exactly once, never for others; replying marks it
   handled; the note file is never modified (Rust + vitest).
6. Smoke `smoke-t20b.sh` (fake Claude, `/tmp`): a bot turn calls `cortex_run_check` in a Session worktree
   (ok), an undeclared check (refused), a slow check (timeout); a triage note produces one task for bot A
   only. Prints `{"smoke":"ok","check":"ok","refused":true,"timeout":true,"triageTasks":{"A":1,"B":0},
   "noteUntouched":true}`; exit 0 < 60 s.

## 3. T20c · Scheduler under smoke (I7), reply language (I6), Running tooltip (I1)

1. **I7**: smoke mode `CORTEX_SMOKE=bot-schedule` starts the scheduler with an injectable clock
   (`CORTEX_FAKE_NOW=<RFC 3339>` start, `CORTEX_FAKE_STEP=<seconds per real tick>`) and a short real
   interval, in a `/tmp` data dir with the fake Claude. The fake clock is honored **only** in that smoke mode
   (ignored otherwise, including the real app). No other smoke mode starts timers. Unit tests of the
   scheduler logic with a fake clock: due time, no double run in the same slot, exactly one catch-up after a
   simulated sleep of several slots, disturb window (the turn runs, its Attention is silent).
   Script name: `tauri/scripts/smoke-bot-schedule.sh` (also run by the PM verification, which runs every
   `smoke-*.sh`).
2. **I6**: optional per-bot «Reply language» (`bot.json` optional key, e.g. `replyLanguage: "it"`; absent =
   the language of the last message, as today) in the bot's Settings; it adds one English line to the prompt
   («Reply in Italian.»). A test renders the full prompt for a fixture bot and runs the T13a Italian heuristic
   on it (zero findings); generated section headers are English; legacy Italian headers in existing
   `SOUL.md`/`MEMORY.md` keep being read; appended entries use English headers; old content untouched.
   Swift round trip (T8) stays green.
3. **I1 leftovers**: the bar-1 Running badge tooltip/aria sums up by starter, e.g. «2 running: 2 terminals
   started by you», «3 running: 1 bot turn, 2 terminals started by you» (glossary-driven, `T.*`); verify no
   Running item title repeats its program («Claude Code · Claude Code»), add a test if missing.

Acceptance (T20c):
1. `smoke-bot-schedule.sh` runs one scheduled turn and prints `{"smoke":"ok","scheduledRuns":1,
   "secondTickRuns":0,"catchUpRuns":1,"silentInDisturb":true}`; exit 0 < 60 s.
2. Scheduler unit tests for the four cases above.
3. No timer starts in any other smoke mode (test on the startup path).
4. Prompt with reply language Italian shows the line in the fake CLI argv log; rendered prompt has no
   Italian; legacy headers read; Swift round trip green.
5. Running tooltip summary (vitest) and the no-repeat title rule (vitest/Rust).
6. All smokes T0–T20b and all checks stay green.

## Out of scope

T16b, I8–I11, I13 steps 5–6, any change to bots' `Read Glob Grep` (R-1).
