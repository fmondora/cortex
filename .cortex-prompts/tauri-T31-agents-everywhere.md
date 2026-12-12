# Tauri rounds T31a → T31b → T31c: Qwen and Grok bots, bot watchdog, area chats with any agent (I31)

You are on the `tauri` branch of the repo `~/wip/personal/cortex`. Rounds up to T30 are done (see `tauri/README.md`
and `git log`; everything is in English). Implement **T31a, then T31b, then T31c**, in this order, **one commit per
round**. Do not start a round before the previous one is committed and green.

Read first, in full:
1. `docs/impl/00-regole-comuni.md`.
2. `docs/impl/T31-agents-everywhere.md` (all of it is this work; §0 lists defaults Francesco may still change:
   follow them as written).
3. `docs/improvements.md` I31 (incl. «Bots»), `docs/impl/T22-engines-icons-resume-pipelines.md` §0–§2 and §6.
4. The code: `tauri/scripts/probe-engines.sh`, `tauri/scripts/probe_eval.py`, `tauri/engines-probe.json`,
   `src-tauri/src/bots/{engine,model,runner}.rs`, `src-tauri/src/chat/{store,runner}.rs` (the other-engine path,
   `bin_resolver`, `attachments_target`), `src-tauri/src/agents/{detect,provider}.rs`, the fakes in
   `src-tauri/tests/fixtures/fake-{claude,codex,qwen}`, `t22a_codex.rs`, `t22b_qwen.rs`, `src/chat/ChatList.tsx`,
   `src/chat/Composer.tsx`, `src/sessions/NewSession.tsx` (its agent picker), the area settings UI,
   `tauri/README.md` «Engines (T22a)» and «Attachments in area and bot chats (T22f)».

Notes for these rounds:
- **T31a — the only exception to "fake CLIs only".** You may run the real `qwen` (local Ollama, free) and the real
  `grok` (Francesco's xAI account: **at most two Grok turns per probe run**, at most two runs, and the second only
  after a fix) **only through `tauri/scripts/probe-engines.sh`**, with `HOME`, the engine's own home and the
  working folder under `/tmp/cortex-probe-*`, nothing of Francesco's real data reachable (no real area, no
  `~/.grok`, `~/.qwen`, `~/.codex` read or copied, no key in env, argv or file). `grok --help` and
  `qwen --help` (and subcommand help) may be read. If Grok needs a sign-in in the fake home, record
  `needs-sign-in` with the command for Francesco and stop probing Grok: do not work around it. Never run the real
  `claude` or `codex`, not even `--help` beyond what README already records.
- **T31a — probe only what exists (spec §0.7), Grok and Qwen alike.** CLI not found (`agents/detect.rs`) → no
  probe, zero real turns, `status: "not-installed"` + date, caps unchanged, round not failed. Found but no
  non-interactive structured mode in its help → zero real turns, `status: "no-headless-mode"` + the help lines.
  Real turns only when both hold. Report, per engine: status recorded and real turns spent.
- **T31a**: capabilities flip to `Yes` only from what the probe recorded; commit the updated
  `engines-probe.json`. Grok adapter only if the help shows a non-interactive structured mode; otherwise document
  Grok as terminal-only with the help lines that prove it.
- **T31b**: injectable monotonic clock; no test sleeps over 1 s. Claude and Codex argv unchanged.
- **T31c**: Claude chats take exactly today's path (no `agent` key written, argv byte-identical). Non-Claude
  chats are read-only (spec §0.4); read-only proven with fake binaries by a refused write **and** a control run
  where the same fake writes under write-allowing flags.
- **Smokes use fixed `/tmp` paths** (`/tmp/cortex-tauri-t31a`, `/tmp/cortex-tauri-t31c`, and those of the other
  smokes): run them **one at a time**, never in parallel.
- Each acceptance criterion needs a test or a smoke assertion that **fails without your change**; name it in the
  report. If a smoke check flakes, make it robust, do not weaken it.
- If the working tree already has uncommitted changes for these rounds, they are your own earlier partial work:
  keep them, check what is missing, and continue.
- **Do not close or touch** any running Cortex instance (Francesco has the Release open on the REAL data; the Cortex
  Dev Bot may be running). Do not build the Release bundle; do not install anything in `~/Applications`.
- Commit messages: `Cortex Tauri T31a: <what>` (then T31b, T31c) plus a body (what and why).

Rules for this work:
- Language: everything you write is in English. Do NOT rename persisted formats (new keys optional, unknown keys
  kept).
- Files you may change: `tauri/`. `docs/`, `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml`,
  `prototype-ux/` are read-only.
- **No secret anywhere**: fake values only (`local`, `SENTINEL-…`), throwaway tokens only in `/tmp`.
- **No push, no tag, no release, no `gh` call that writes.**
- Fake CLIs only in tests and smokes (`CORTEX_CLAUDE_BIN`, `CORTEX_CODEX_BIN`, `CORTEX_QWEN_BIN`,
  `CORTEX_GROK_BIN`), except the T31a probe as above. Never start the app without `CORTEX_DATA_DIR` in `/tmp/...`
  or a fake `HOME` in `/tmp/...`. No sudo, no global installs, no network in tests.
- New dependencies: only permissive licenses (MIT, Apache-2.0, BSD, ISC, Zlib), listed in `tauri/README.md` and the
  report.
- Do not use background subagents, Playwright, browsers or MCP servers. Work in the foreground.
- **Verify** after each round with the standard verification of `00-regole-comuni.md` (`cargo fmt --check`,
  `cargo clippy --all-targets -- -D warnings`, `cargo test`, vitest, `tsc`, debug build), the T26a portability
  check and all existing smokes (zsh, one at a time). Fix until everything is green.
- Do not commit files in `.cortex-prompts/`. Leave the working tree clean.
- Report: write the details to `/tmp/cortex-T31-report.md` (per round: what changed, each acceptance criterion
  ok / not ok with the test that proves it, smoke output, the probe's capability table per engine with evidence,
  Grok turns spent, deviations, new dependencies with license, what Francesco must do by hand). Your final answer
  is short: three commits, green or not, and the path of the report.
