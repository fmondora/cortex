# Cortex Tauri implementation specs: common rules

*5 Dec 2026, rev. 1. They apply to every round T0–T8 (and the later ones). Plan: `../piano-tauri.md` rev. 3. Bot: `../spec-bot-v1.md` rev. 2. Visual reference: `prototype-ux/` on the `ux-prototipo` branch.*

## Language (decision of 6 Dec 2026, supersedes every older rule on language)

Cortex is entirely in English: UI text, user-facing and error strings, code identifiers, code comments,
docs, specs, prompts and commit messages. Every new or changed text is written in English. Older Italian
text is translated in round T13 (T13a: UI and strings; T13b: code comments and identifiers; T13c: docs and specs). Persisted formats
are NOT renamed: on-disk keys, file names and JSON fields stay as they are, for compatibility with the
real data and the Swift app. Script flags keep working (English aliases may be added, old flags stay).
Since T17 the user-facing name of a project is **Area** (UI, bot prompts and tool descriptions); identifiers, commands, tool names and on-disk keys stay `project`.

## Roles

- **Francesco** decides. The **PM/tester** (Grok Bot) writes specs and prompts, checks, reports.
- **Claude Code** writes **all** of the app's code, one round per prompt (`.cortex-prompts/tauri-Tn-*.md`), headless, without background subagents.

## Where the code lives

- Repo `fmondora/cortex`, branch **`tauri`**, born from `ux-prototipo` (= `main` `c01e6a5` + the prototype). This way the prototype stays as a reference and the theme assets already copied are at hand. `main` is not touched until Francesco decides to merge.
- Code in **`tauri/`**: `tauri/src/` (React), `tauri/src-tauri/` (Rust). Specs copied into `docs/impl/`.
- **Do not touch** `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml` (they may be **read** to port formats and behavior) nor `prototype-ux/` (read and copy pieces only).

## Fixed stack

Tauri 2, stable Rust, React 19, Vite, strict TypeScript, Tailwind 4, lucide-react, Zustand. Tests: `cargo test`, vitest + Testing Library. No extra dependency without motivating it in the README of `tauri/` (name, version, why). No network at runtime (local fonts, no CDN).

## Data

- Data folder: `CORTEX_DATA_DIR` if set, otherwise `$HOME/Library/Application Support/Cortex` (**`$HOME`** is read from the environment, so tests can redirect it). Never Tauri's `appDataDir()`.
- **Until T8 the real folder is protected**: without `CORTEX_DATA_DIR` the app opens **read-only** (clear banner) and creates or changes no file. It writes only with `CORTEX_DATA_DIR` or with `CORTEX_WRITE_REAL_DATA=1`, and never if the Swift app or another instance is alive.
- Formats identical to the Swift app (same names, keys, versions, ISO 8601 dates, uppercase UUIDs as Swift writes them, `sortedKeys` + pretty print). Atomic writes (temporary file + rename). An unreadable file goes to a backup next to it, never deleted.

## Security (unchanged constraints)

- Never open, read, list, copy or test `~/wip/teamsystem/second-me`, nor `~/.claude/projects`. Never read vault notes or the real Application Support. Tests and live checks **only** with fixtures in `/tmp` and `CORTEX_DATA_DIR=/tmp/...`.
- No `sudo`. No keys or tokens: where a value is needed, `"local"`.
- Do not touch the user's processes (their `claude`/`qwen` sessions, Swift Cortex). They may **only be observed** (e.g. «is the Swift app open?»), never signaled or killed.
- No full-screen screenshots; at most the test window alone, only if the Mac is free.
- No real `claude` in the tests: fake CLI (`CORTEX_CLAUDE_BIN`).

## IPC

- `invoke` for commands, **`Channel`** for streams (chat, PTY, logs), **events** only for rare changes (`projects-changed`, `chats-changed`, `lock-changed`, `attentions-changed`). No polling.
- Shared types: Rust structs with `serde(rename_all = "camelCase")` and the matching TS types in `tauri/src/ipc/types.ts`, written by hand and checked by a test that deserializes the same JSON examples in Rust and in TS (folder `tauri/ipc-samples/`).
- Errors: `enum CortexError` serialized as `{ kind, message }`, messages in English, never secrets.

## Standard verification of every round

```sh
cd tauri
npm ci
npm run build            # tsc + vite, exits 0
npm test                 # vitest, exits 0
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cd ..
npm run tauri build -- --debug --no-bundle   # binary in src-tauri/target/debug/
```

Then the round's **smoke** test (`CORTEX_SMOKE=…`, hidden window, JSON report on stdout, exits by itself) with `CORTEX_DATA_DIR=/tmp/cortex-tauri-Tn`. Every round ends with: a commit on the `tauri` branch (message in English), `tauri/README.md` updated, a summary with numbers.

## Interface

All UI text in English (see «Language» above). Look and behavior as in `../piano-tauri.md` §5 and the prototype. Prototype components may be reused, but cleaned up: no fake data in the app's code (only in tests and fixtures).
