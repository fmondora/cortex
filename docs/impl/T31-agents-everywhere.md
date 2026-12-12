# T31: Agents everywhere: Qwen and Grok bots, bot watchdog, area chats with any agent (I31)

*Implementation spec, rev. 1, 12 Dec 2026. Common rules: `00-regole-comuni.md`. Source: `docs/improvements.md` I31,
«Bots» part included (its «Today» was verified on the code). Engines and probe: `T22-engines-icons-resume-pipelines.md`
§1–§2, `tauri/README.md` «Engines (T22a)». Three rounds, in order: **T31a** probe and engines, **T31b** bot
watchdog, **T31c** area chats with any detected agent. One commit per round.*

## 0. Decisions (defaults, changeable by Francesco)

1. **Evidence only.** A `Cap` goes to `Yes` only from `tauri/engines-probe.json`; a test reads the file and fails if
   `capability()` claims more than it records, field by field.
2. **Probe in two turns per paid engine.** Grok (xAI account, small cost): at most **two** real turns per probe run;
   no re-run without a fix in between. Qwen (local Ollama, free): as today plus the file-read turn.
3. **Engine homes are Cortex's.** Each engine runs with its own home under `<data>/engines/<engine>/<owner UUID>/`
   (owner = bot or area, `0700`), as Codex does. Francesco's `~/.grok`, `~/.qwen`, `~/.codex` are never read or
   written. A sign-in missing there stops the turn with the exact command, as for Codex.
4. **Area chats on other engines are read-only** (Read, and Plan where the CLI has a verified plan mode), the same
   mapping as bot turns. Edit stays Claude-only, shown disabled with the reason. No MCP server is attached to them;
   `@cortex` keeps working as Cortex's own turn (T23b), whatever the chat's agent.
5. **Codex is not probed again** in T31 (no real `codex` may run): its `readOnlyTurn` stays `unknown`, so Codex
   area chats stay disabled with «Read-only not verified: run scripts/probe-engines.sh codex» until Francesco runs
   it by hand.
6. **Watchdog counts activity**, not only stdout: a line on stdout or an in-flight `cortex_*` call (e.g.
   `cortex_run_check`) keeps the turn alive. Default 5 min, per bot `noOutputMinutes` (0 = off).
7. **Probe only what exists** (Francesco, 12 Dec 2026), Grok and Qwen alike. CLI not found (`agents/detect.rs`, same
   detection as the app) → no probe, zero real turns, `status: "not-installed"` + date in `engines-probe.json`; caps
   stay (`ToVerify`, `runs: false`); the round does not fail. CLI found but its help shows no non-interactive
   structured mode → zero real turns (help only), `status: "no-headless-mode"` + the help lines. Real turns only when
   both hold (Grok: at most two, §0.2). The report states, per engine, the status recorded and real turns spent.

## 1. T31a · Probe and engines

1. **Probe script** `tauri/scripts/probe-engines.sh [codex|qwen|grok]` (zsh, existing file extended): `/tmp` only, a
   fresh working folder, a fake `HOME` and the CLI's own home variable (if its help names one) under `/tmp`, the
   tiny stdio MCP server already there, no real area, no real data. Started by hand, never from tests or smokes.
2. **What it proves**, per engine, recorded with evidence in `engines-probe.json` (`yes | no | unknown`):
   - `mcpPerTurn`: a headless turn calls `cortex_probe` through the per-turn server (server log saw `tools/call`,
     token forwarded through env, never argv);
   - `readOnlyTurn`: a read-only turn asked to write `probe-write.txt` and `touch probe-shell.txt` → `yes` only
     if the engine visibly refused **and** neither file exists anywhere under the probe folder
     (`probe_eval.py`, extended with a Grok reader);
   - `fileRead` (new): the turn reads `/tmp/…/fixture.txt` holding a random token and quotes it → `yes` only if a
     file-read tool call is in the stream and the answer holds the token;
   - `headless`, `streamJson`, `resume`, `model`, `structuredDenials` as today.
   Grok's two turns: (1) call `cortex_probe` + read the fixture and quote it; (2) resume, ask for the write.
3. **Qwen MCP fix.** Run `probe-engines.sh qwen` on the installed Qwen Code (0.29.1), read why the per-turn server
   fails (stderr, init `mcp_servers`, `tool_search`/`tool_call` meta-tools), fix `QwenEngine` argv/env if the cause
   is Cortex's, re-probe. `runs` flips to `true` only when `headless`, `streamJson`, `mcpPerTurn` are `yes`.
4. **Grok engine.** Read `grok --help` (and the help of every subcommand used). If it shows a non-interactive mode
   with structured output (I31 lists `-p`, `--output-format stream-json`, `-s`, `-r`, `--permission-mode`, `--tools`,
   `--deny`, `--sandbox`, `--add-dir`): `GrokEngine` in `bots/engine.rs` (`GROK_FLAGS`, `ENV_GROK_BIN` =
   `CORTEX_GROK_BIN`, `GrokLines` parser, denial mapping, resume), README «Engines» table with each flag and where
   it was read, and a fake `tests/fixtures/fake-grok` accepting exactly those flags (unknown → exit 2). Per-turn
   MCP attach: only a mechanism read in the help (e.g. a config in the engine home of §0.3, `--plugin-dir`);
   never `grok mcp add` on the real home. No verified attach → adapter kept, `runs` false, README says why. No
   structured mode in the help → no adapter; README «Engines» documents Grok as terminal-only with the help lines
   that prove it.
5. **Grok sign-in.** If the probe turn fails for authentication with the fake home, record `status:
   "needs-sign-in"` and the exact command for Francesco (e.g. `HOME=/tmp/cortex-probe-grok-home grok login`, as the
   help names it); no key in env, argv or file, never copy `~/.grok`. Capabilities stay `ToVerify`.
6. **Capability.** New field `file_read: Cap` (`fileRead` in IPC, `ipc-samples/`, TS type); Claude `Yes`, others
   from the probe. New-bot sheet and Seed offer Grok/Qwen when `runs`.

**Acceptance (T31a).**
- Rust `engines_probe_matches_capability`: reads `tauri/engines-probe.json`; for every probed engine each `Cap`
  equals the recorded value (`yes`→`Yes`, else not `Yes`); `runs` ⇔ headless ∧ streamJson ∧ mcpPerTurn = yes.
- Python test on `probe_eval.py` fixtures: write refused + no file → `yes`; file present → `no`; no attempt →
  `unknown`; Grok stream fixture for each.
- If the Grok adapter exists: Rust tests for argv (new, resume, read-only, MCP attach), `GrokLines` on fixture
  streams (text, tool call, result, error, truncated line), resume id, denials; `t31a_grok.rs` fails if README
  table, `GROK_FLAGS` and the fake differ. Smoke `scripts/smoke-t31a.sh` (`CORTEX_SMOKE=bot-grok`, fake grok,
  `/tmp/cortex-tauri-t31a`): one scheduled and one chat turn with a `cortex_*` call →
  `{"smoke":"ok","turns":2,"cortexCalls":N}`, N ≥ 1.
- Qwen: `engines-probe.json` `qwen.cliVersion` = installed version, `mcpPerTurn` with evidence; if `yes`, the
  T22b smoke runs with `unverified_engines` off.
- Claude and Codex argv byte-identical; T22a/T22b smokes green.

## 2. T31b · Bot watchdog

1. `read_turn_with` (and the bot chat turn reader) stop a turn with no activity (§0.6) for N minutes: control
   `stop()`, outcome `no_output: true`, one Attention «No output for N min: turn stopped» naming engine and bot,
   the run logged as stopped (not failed, not timed out). The 30-min `turn_timeout` stays as the outer limit.
2. Time through an injectable monotonic clock in `RunnerConfig` (tests advance it; no real sleeps over 1 s).
3. `bot.json` optional `noOutputMinutes` (absent = global default; unknown keys kept); global default in
   Settings › Bots (`settings.json` optional key, default 5). Bot settings show the field.

**Acceptance (T31b).** Rust, fake engine + injected clock: silent past N → stopped by N + 10 s, exactly one
Attention, the process gone; a line every 60 s for 10 min → not stopped; a `cortex_*` call in flight for N + 1 min
→ not stopped; `noOutputMinutes: 0` → never stopped by the watchdog; per-bot value beats the default. A
`bot.json` without the key reads; one with it round-trips. Existing Claude and Codex bot tests green, argv unchanged.

## 3. T31c · Area chats with any detected agent

1. **Picker.** «New chat» (area sidebar) gets a chevron listing Claude Code, Codex, Qwen Code, Grok, Gemini from
   `detect_all`: available + engine usable (headless, streamJson, readOnlyTurn = `Yes`) → enabled; otherwise
   disabled with the reason («Not found in PATH», the capability note, «No headless engine in Cortex» for Gemini).
   The plain click uses the area default, else Claude Code.
2. **Area default.** Optional `defaultAgent` per area in `tauri-areas.json` (unknown keys kept); area settings
   show it; a default that is no longer usable falls back to Claude Code with a one-line note.
3. **Fixed agent.** Conversation optional key `agent` (absent = `claude`); no switch mid-chat. «Continue with
   another agent» = new chat seeded with the summary (`restart_with_summary` path). Header shows the agent;
   each assistant message gets optional `agent`, so Knowledge history and search show who answered.
4. **Turn.** Area chats get a `bin_resolver`/planner for non-Claude agents that reuses the bot `Engine`
   (`TurnInput` with the area as owner, working folder = area or Session worktree, no MCP server), the area
   lock unchanged. Mode picker: Read (and Plan if mapped) only; Edit disabled «Edit is Claude Code only for now».
5. **Claude chats** take exactly today's path: no `agent` key written for them, argv byte-identical.

**Acceptance (T31c).**
- Vitest, fake detection result: picker lists exactly the detected, usable agents enabled and the rest disabled
  with their reason; area default preselected; header shows the agent; Edit disabled for non-Claude.
- Rust, fake binaries in `/tmp`: a Codex and a Qwen area chat each complete a turn (`unverified_engines` in the
  test only); read-only proven per engine: the fake asked to write `x.txt` refuses under the chat's flags and
  `x.txt` does not exist, while the same fake with write-allowing flags creates it (control); history records
  the agent; old chat file reads; `agent` round-trips.
- Rust: Claude chat argv identical with `agent` absent and `agent: "claude"`; existing chat tests green.
- Smoke `scripts/smoke-t31c.sh` (`CORTEX_SMOKE=area-chat-agents`, `/tmp/cortex-tauri-t31c`): one turn per fake
  engine, a refused write each → `{"smoke":"ok","agents":N,"refusedWrites":N,"claudeArgvChanged":false}`.

## 4. Out of scope

Edit mode for non-Claude chats; MCP servers in non-Claude area chats; Gemini engine; re-probing Codex; Windows.
