# T13: Cortex in English (T13a UI and strings, T13b code comments and identifiers, T13c docs)

*Implementation spec, rev. 1, 6 Dec 2026. Common rules: `00-regole-comuni.md`, section «Language».
Source: `docs/improvements.md` I2, broadened by Francesco's decision of 6 Dec 2026 16:05: «Cortex is
now entirely in English: UI, code identifiers, code comments, docs, specs, prompts, commit messages».*

The work is split in three rounds so that each one stays verifiable:

- **T13a**: everything the user sees (UI text, user-facing and error strings from Rust and TS, Attention
  texts, notices, settings, tooltips, aria-labels), the glossary, the tests that assert texts, `tauri/UI.md`.
- **T13b**: code comments and doc comments in `tauri/src` and `tauri/src-tauri`, Italian identifiers
  (functions, variables, types, test names, smoke script messages) when renaming is cheap and safe.
- **T13c**: documentation: `tauri/README.md`, `tauri/PARITA.md`, `tauri/UI.md` (if not done in T13a),
  `docs/impl/*.md` (all specs, including this one only if needed), `docs/improvements.md`,
  `docs/piano-tauri.md`, `docs/spec-bot-v1.md`.

## Hard constraint: persisted formats do not change

Real data are live (write access enabled on 6 Dec 2026, backup `Cortex-20261206-160436`) and the Swift
app must keep reading what Tauri writes. Therefore:

- Do **not** rename on-disk JSON keys, enum serde values, file names, folder names, marker files
  (`tauri-scrittura.json`, `tauri-state.json`, `tauri-settings.json`, `.illeggibile-<date>` backups…),
  IPC event names or command names that are persisted or shared with Swift. Where a Rust/TS identifier
  is renamed, keep the serialized name with `#[serde(rename = "...")]` / explicit mapping.
- Existing data written in Italian (for example a stored Attention text, a chat title, a bot's
  SOUL.md, a notice already saved) stays as it is: translation applies to code, not to user data.
- Stored values that are *codes* rendered by the UI (for example a stop reason `restart`) keep their
  value; only their rendering changes.
- Script flags keep working: `scripts/passaggio-dati.sh --esegui --abilita --disabilita --ripristina
  --dati --backup-in --accetta-avvisi` stay; English aliases (`--run --enable --disable --restore
  --data --backup-dir --accept-warnings`) may be added, with a test that both forms behave the same.
  `PASSAGGIO_SOLO_TMP` and `PASSAGGIO_PS_FILE` stay (English aliases optional).
- `ipc-samples/` keep the same field names; only human-readable sample texts may change.
- Round-trip compatibility is proven by the existing T8 smoke (Swift reads what Tauri writes) staying
  green, plus the fixture tests.

## T13a: UI and strings

- One string catalog extended from `src/ui/labels.ts` (no heavy i18n framework; motivate in README if
  you add one). English is the only UI language now; no language switch is required. Keep the catalog
  shape so a second language could be added later (keys, not composed sentences).
- Rust messages (`CortexError` messages, warnings, Attention texts, notices, bot tool results meant for
  the user or the bot) become English. Where the UI composes a message, prefer key + arguments.
- Product vocabulary (glossary, sentence case, no label repeating its parent — T9 rules stay):
  Chat, Terminal, Files, Agents (tab order Chat · Terminal · Files · Agents), Session(s), Attention,
  Running, Bots, All bots, Settings, Appearance, Data, «Ask», «Accept edits», «Approve for me», «Full
  access», «Paused · idle», «Paused · restart», «Continue in terminal», «Back to chat», «Reopen»,
  «Approve», «Reject», «Show in Finder». Write the full glossary in `tauri/UI.md`.
- Dates and numbers: English formatting (`en` locale), 24-hour time is fine.
- Tests: update every assertion on Italian text; extend the T9 glossary test so that it fails when a
  visible string is not taken from the catalog **or contains Italian** (a small heuristic: accented
  Italian letters or a list of common Italian words in rendered text), with an allowlist for user data in
  fixtures.
- Acceptance:
  1. No Italian visible text in any screen rendered by the vitest suite (test above, with the list of
     screens it covers: projects, chat, terminal, files, agents, sessions, attention, running, bots,
     pipelines, settings tabs, onboarding/empty states, error states).
  2. `CortexError` messages in English (Rust test over all variants).
  3. Persisted-format tests: fixtures written before T13a load and re-save byte-identical where they did
     before; T8 smoke green (Swift round trip).
  4. `passaggio-dati.sh` old flags still work (existing tests) and English aliases if added.
  5. Smoke `scripts/smoke-t13a.sh` (`CORTEX_SMOKE=english`, data in `/tmp`): renders main screens and
     prints `{"smoke":"ok","italianStrings":0,"screens":N}`.
  6. All smokes green, standard verification green.

## T13b: comments and identifiers

- Translate every code comment and doc comment to English in `tauri/src`, `tauri/src-tauri/src`,
  `tauri/src-tauri/tests`, `tauri/scripts`. Keep the meaning; shorten when the Italian was verbose.
- Rename Italian identifiers (functions, locals, test names, smoke modes, script messages) when the
  rename is local and safe; keep serialized names (serde rename) and smoke mode strings used by scripts
  in sync. Leave a list of identifiers deliberately kept in Italian (persisted or shared names) in
  `tauri/README.md`, section «Names kept for compatibility».
- Acceptance: `rg` for common Italian words in comments returns only the allowlisted compatibility
  names (test or script `scripts/check-english.sh` that fails otherwise, run in verification as a smoke);
  all tests and smokes green; no behavior change (test counts equal or higher).

## T13c: docs

- Translate `tauri/README.md`, `tauri/PARITA.md`, `tauri/UI.md`, all `docs/impl/*.md`,
  `docs/improvements.md`, `docs/piano-tauri.md`, `docs/spec-bot-v1.md` to English. File names may stay
  (links from commits and prompts); if you rename, keep a short stub with a link at the old path.
- Keep commands, flags, paths and code identifiers exactly as they are in the code.
- Do not touch the Swift app's files (`Cortex/`, root `README.md`, `CortexTests/`).
- Acceptance: `scripts/check-english.sh` extended to docs passes; links between docs still resolve
  (small link check); all smokes green.
