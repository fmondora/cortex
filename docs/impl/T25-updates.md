# T25: Updates, code part (I27, macOS only)

*Implementation spec, rev. 1, 10 Dec 2026. Common rules: `00-regole-comuni.md`. Source: `docs/improvements.md` I27
(read it first, including «Decisions» and «Blockers»). Windows (I28 round 5) is parked. Two rounds, in order:
**T25a** app side, **T25b** CI. This spec covers only the code that can be written and tested tonight; everything
that needs an account, a secret, a push or an approval is Francesco's.*

## 0. Decisions (defaults, changeable by Francesco)

1. **Updater config is not committed.** The committed `tauri.conf.json` has no `plugins.updater` and no
   `createUpdaterArtifacts`: a local build is the inert build. CI adds them with a config overlay
   (`tauri build --config <generated.json>`) only when the matching secret or variable exists.
2. **Endpoint** (in the overlay only): `https://github.com/fmondora/cortex/releases/latest/download/latest.json`.
   Channel `stable` only.
3. **Every release is created as a draft.** Publishing it is a manual step by Francesco on GitHub.
4. **No `latest.json` without updater signing**: an unsigned build can never be offered to an installed app.

## 1. Goal

Francesco tags `vX.Y.Z`; CI builds a universal macOS app, signs and notarizes it when the secrets exist, and drafts a
GitHub Release with `latest.json`. An installed Cortex sees «Update available · X.Y.Z» with the notes, installs on a
click, and refuses an artifact whose signature does not verify.

## 2. T25a · App side

1. **Plugin.** `tauri-plugin-updater` (2.x, MIT/Apache-2.0), registered **only** when the config has a non-empty
   `plugins.updater.pubkey` and at least one endpoint. Otherwise nothing is registered, no timer runs, no request is
   made, and Settings › Updates says «Updates are not configured in this build». Debug builds also accept
   `CORTEX_UPDATER_CONFIG=<path to JSON with pubkey and endpoints>` (for the smoke); release builds ignore it.
2. **When.** A check after the window is shown (never on the cold-open path), then every 6 h while the app runs
   (injectable clock, like `smoke-bot-schedule.sh`), plus «Check for updates» in Settings › Updates. One check at a
   time; offline or HTTP error → a quiet line in Settings («Could not check for updates: <reason>»), no Attention.
3. **What the user sees.** Update found → a dot on the Settings entry and, in Settings › Updates, «Update available
   · X.Y.Z», the release notes (plain text or Markdown rendered with the existing renderer), and an **Install**
   button. Settings › Updates always shows the current version (from `tauri.conf.json`).
4. **Install.** Only from the Install click: download with progress, signature verified by the plugin, install,
   then «Restart to finish» (restart only on that click). A verification failure shows «The update was refused: its
   signature does not verify» and leaves the installed app untouched. In smoke mode the install step is replaced by
   a recorder: nothing is installed.
5. **Data.** The update path never reads or writes the data folder (`CORTEX_DATA_DIR` or the real one).
6. **Network.** The update check is the only runtime network access in Cortex, and only to the configured
   endpoints. `00-regole-comuni.md` «No network at runtime» gets this one exception in `tauri/README.md`.

**Acceptance (T25a).** Rust: plugin not registered with no config, with an empty pubkey, with no endpoint; the
`CORTEX_UPDATER_CONFIG` override is compiled out of release builds (`cfg` test); interval logic with the injectable
clock (launch + 6 h, no overlap). Vitest: Settings › Updates in each state (not configured, up to date, checking,
available with notes, downloading, refused, restart to finish), no install without a click. Smoke
`tauri/scripts/smoke-t25a.sh` (`CORTEX_SMOKE=updates`, `/tmp`): a throwaway key pair generated in `/tmp` with the
Tauri CLI signer (never committed), a loopback HTTP server (`127.0.0.1`, python3) serving `latest.json` for
`0.1.1` and a signed artifact; the app finds the update; 3 s with no click → nothing downloaded; Install → the
tampered artifact is refused; then the intact one verifies and reaches the recorder; the data folder's file hashes
are equal before and after. Report `{"smoke":"ok","found":"0.1.1","installedWithoutClick":false,
"tamperedRefused":true,"validVerified":true,"dataChanged":false}`.

## 3. T25b · CI

1. **`.github/workflows/release.yml`**, on push of tags `v*`, `macos-latest`, `permissions: contents: write` only
   on this job:
   - preflight: tag `vX.Y.Z` must equal the version in `tauri/src-tauri/tauri.conf.json` and
     `tauri/src-tauri/Cargo.toml`, else fail with the three values;
   - build `--target universal-apple-darwin --bundles app` (both Rust targets added in the job);
   - **Developer ID signing** only if `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`
     exist: certificate in a temporary keychain, deleted in an `always()` step;
   - **notarization + staple** only if `APPLE_API_ISSUER`, `APPLE_API_KEY`, `APPLE_API_KEY_P8` exist (App Store
     Connect API key; the `.p8` written to `$RUNNER_TEMP`, removed in `always()`), and only after signing;
   - **updater signing** only if `TAURI_SIGNING_PRIVATE_KEY` exists (password optional) and the variable
     `TAURI_UPDATER_PUBKEY` exists: overlay with pubkey, endpoint and `createUpdaterArtifacts`, then `latest.json`;
   - without signing or notarization the artifact is named `Cortex-X.Y.Z-universal-UNSIGNED.zip`, the draft is
     marked prerelease, its notes start with «Unsigned build: not for distribution», and no `latest.json` is
     attached;
   - drafts the GitHub Release (`gh release create --draft`) with the artifacts and, when signed, `latest.json`.
2. **The logic is a script, the workflow is thin.** `tauri/scripts/release-preflight.sh` does the version check and
   writes the overlay and the «what is signed» decision as JSON from the environment; the workflow calls it. Secret
   presence is passed as booleans (`HAS_X: ${{ secrets.X != '' }}`), never the values.
3. **`.github/workflows/ci.yml`**, on every push and pull request, `macos-latest`, `permissions: contents: read`:
   `npm ci`, `tsc --noEmit`, vitest, `cargo test` (cargo and npm caches). No secrets used.
4. **Actions** pinned to a full commit SHA (version in a comment). No `set -x`, no `env` dump, no secret echoed.

**Acceptance (T25b).** Smoke `tauri/scripts/smoke-t25b.sh` (`/tmp`, no network) runs `release-preflight.sh` on
fixtures: matching tag → ok; tag ≠ `tauri.conf.json` or ≠ `Cargo.toml` → exit ≠ 0 naming the mismatch; each secret
combination (none, signing only, signing + notarization, all) → the expected overlay and labels (no secrets → no
`plugins.updater`, `UNSIGNED` name, no `latest.json`); fake secret values (`SENTINEL-…`) never appear in stdout,
stderr or written files. Both workflows parse (python3 YAML) and, if `actionlint` is already installed, pass it.
A local `npm run tauri build -- --debug --no-bundle` with no secret and no overlay still works.

## 4. Out of scope

Pushing, tagging, creating or publishing a release, setting secrets, changing repo visibility (all Francesco's);
the Apple Developer account; IT, Compliance and Legal approvals; the I27 blockers; the MDM notify-only mode; a
`beta` channel; Windows.

## 5. Measurable targets

- Inert build: 0 network requests, 0 timers, cold-open smoke (T21a) unchanged.
- First check starts after the window is shown; interval 6 h ± 1 min (injectable clock).
- 100% of tampered artifacts refused in the smoke; 0 bytes of the data folder changed.
- `release-preflight.sh` on a fixture ≤ 5 s; `smoke-t25b.sh` ≤ 30 s.
- 0 occurrences of any `SENTINEL-…` value in any output.

## 6. Hard rules

- **No secret anywhere** in the repo, tests, fixtures, logs or reports. The throwaway key lives only in `/tmp`.
- **No push, no tag, no release, no `gh` call that writes, no change to repo settings or visibility.**
- Local builds keep working with no secrets and no network.
- Never install anything in `~/Applications`, never replace a running app, never build the Release bundle locally.
- macOS behaviour and argv of every existing process unchanged.
