# T30: Windows installer and updates (I28 round 5)

*Implementation spec, rev. 1, 11 Dec 2026. Common rules: `00-regole-comuni.md`. Source: `docs/improvements.md` I27
(«Decisions», «Blockers») and I28. Builds on T25 (macOS release + updater) and T27a–d (Windows port: compiled, run
only by the CI `windows` job). Three rounds, in order: **T30a** Windows build in `release.yml`, **T30b** one
`latest.json` for all platforms, **T30c** Settings › Updates on Windows.*

## 0. Decisions (defaults, changeable by Francesco)

1. **Installer: NSIS, per-user** (`bundle.windows.nsis.installMode: "currentUser"`): no admin, no UAC, so the
   updater can replace the app on managed PCs. No MSI (WiX needs per-machine for most setups; one format is enough).
2. **Windows bundle settings live in a Windows overlay** written by `release-preflight.sh`
   (`overlay-windows.json`: NSIS target and install mode, `icons/icon.ico`, and, when signed, the updater plugin
   config with `windows.installMode: "passive"`). The committed `tauri.conf.json` and the macOS overlay stay as
   they are, so the macOS build is untouched and a local Windows build is the inert build (T25 §0.1).
3. **Authenticode default: Azure Trusted Signing.** Why: since June 2023 publicly trusted code-signing keys must
   sit in an HSM (CA/Browser Forum baseline), so a new OV/EV certificate is no longer a `.pfx` file that can be a
   GitHub secret; Trusted Signing keeps the key in Microsoft's HSM, the job logs in with OIDC (federated
   credential bound to the `release` Environment: no long-lived secret) and the cost is low. Eligibility (company
   identity validation) and the current product name must be checked by Francesco. **Pluggable alternative: a
   `.pfx`** (`WINDOWS_PFX` base64 + `WINDOWS_PFX_PASSWORD`, used with `signtool`), for a legacy certificate or a
   TeamSystem internal CA pushed to managed PCs by IT. Mode decided by the preflight from presence booleans:
   `trusted` (all of `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_SUBSCRIPTION_ID` secrets and the variables
   `TRUSTED_SIGNING_ENDPOINT`, `TRUSTED_SIGNING_ACCOUNT`, `TRUSTED_SIGNING_PROFILE`), `pfx`, or `none`; both
   complete → the preflight fails («two Authenticode modes configured»). Every signature is timestamped (RFC 3161).
4. **No unsigned build is ever offered to an installed app** (T25 §0.4), per platform: a platform enters
   `latest.json` only if it is fully signed (macOS: Developer ID + notarized; Windows: Authenticode) **and**
   updater-signed.
5. **Prerelease rule.** The draft is prerelease if **any** platform is unsigned. Consequence, stated so nobody is
   surprised: GitHub's `releases/latest` skips prereleases, so while Windows has no Authenticode the endpoint does
   not move and signed macOS builds stop reaching installed apps too. A repo variable `RELEASE_WINDOWS=false`
   skips every Windows job (macOS flow exactly as today). Default (T34, L14): Windows is built only when an
   Authenticode mode is configured; `RELEASE_WINDOWS=true` builds the unsigned installer on purpose (prerelease).

## 1. T30a · Windows build in `release.yml`

Same split as macOS (review fix H1: code of the repo and of the build never runs next to a secret):

| Job | Runner | Secrets | Does |
|---|---|---|---|
| `build-windows` | `windows-latest` | none, `contents: read` | vitest, `cargo test --locked`, then: without Authenticode `tauri build --bundles nsis` (UNSIGNED installer); with it `tauri build --no-bundle` (the `.exe` only) |
| `sign-windows-exe` | `windows-latest` | Authenticode only, no token permission (except `id-token: write` for `trusted`) | Authenticode on `cortex-tauri.exe` only; no checkout, no npm, no cargo |
| `bundle-windows` | `windows-latest` | none | puts the signed `.exe` in `target/release`, `tauri bundle --bundles nsis` (no rebuild: the `.exe` hash before and after must be equal) |
| `sign-windows` | `windows-latest` | Authenticode + updater key | Authenticode on the installer, `signtool verify /pa`, then the updater `.sig` with `--app-version` (signer installed from the lockfile with `--ignore-scripts`, `cli-win32-x64-msvc` only), refuse a `.sig` without `version:X.Y.Z` |

- The preflight runs once, in `build` (macOS), and emits the Windows decision as outputs; each Windows sign job
  re-checks it from its own presence booleans and fails on a mismatch (as `sign` does today).
- `sign-windows-exe` and `bundle-windows` run only with Authenticode; `sign-windows` only with Authenticode **and**
  the updater key + `TAURI_UPDATER_PUBKEY` (with Authenticode but no updater key, the Authenticode step runs alone).
- Asset names: signed `Cortex-X.Y.Z-x64-setup.exe` (+ `.exe.sig` when updater-signed); unsigned
  `Cortex-X.Y.Z-x64-setup-UNSIGNED.exe`, no `.sig`, and the notes gain «Windows installer unsigned: not for
  distribution».
- `build-windows` also installs the built installer silently (`/S`) and checks: files only under `%LOCALAPPDATA%`,
  nothing under `Program Files` or `HKLM`, uninstall (`/S`) leaves `%APPDATA%\Cortex` untouched (empty fixture).
- Known gap, listed in `tauri/README.md` «Windows»: the NSIS uninstaller is generated inside the installer and is
  not Authenticode-signed (signing it would need the secret in the bundle job).
- Actions pinned by full SHA; secret values only in the step that uses them; `.pfx` written to `$RUNNER_TEMP` and
  removed in an `always()` step; no `set -x`, no env dump.

**Acceptance (T30a).** Both workflows parse (python3 YAML) and pass `actionlint` if installed; a grep shows no
`secrets.` in `build-windows`/`bundle-windows`, and no checkout of the app, `npm ci` or `cargo` in a sign job;
the macOS jobs' steps are unchanged (diff limited to `needs:`/outputs wiring and the Windows presence booleans
in the preflight step); the local macOS
`npm run tauri build -- --debug --no-bundle` works with no secret.

## 2. T30b · One `latest.json`, per-platform decision

1. `release-preflight.sh check` keeps every existing key of `decision.json`, `overlay.json` and `notes.md` (macOS)
   **byte-identical** for every existing combination with no Windows secret, and adds a `windows` object
   (`build`, `authenticode`: `none|pfx|trusted`, `updater`, `unsigned`, `artifact`, `updaterArtifact`),
   `releasePrerelease` (§0.5, used by `publish`) and `overlay-windows.json`.
2. `release-preflight.sh latest <out> [--darwin <sig>] [--windows <sig>]` writes one `latest.json` in `publish`:
   macOS keys exactly as today (`darwin-aarch64`, `darwin-x86_64`, `darwin-aarch64-app`, `darwin-x86_64-app`) only
   if macOS is eligible; `windows-x86_64` and `windows-x86_64-nsis` (URL of the `.exe`, its `.sig`) only if
   Windows is eligible; no eligible platform → no `latest.json`. The old single-signature call keeps working.
3. `publish` needs all jobs, accepts `skipped` for the optional ones, re-checks `version:X.Y.Z` in every `.sig`
   before `gh release create --draft`, and uses `releasePrerelease`.

**Acceptance (T30b).** `smoke-t25b.sh` extended (fixed path `/tmp/cortex-t25b`): macOS {none, all} × Windows
{none, pfx, trusted, both → exit ≠ 0} × updater key {absent, present} → expected decision, overlays, asset names,
`latest.json` platform keys (Windows present only with Authenticode + key; macOS only when signed + notarized + key);
every T25b golden output unchanged; `SENTINEL-…` values for every new secret appear in no output or written file.

## 3. T30c · Settings › Updates on Windows

1. **Flow.** On Windows the plugin's install launches the NSIS installer and exits the app (inference from the
   plugin's documented behaviour: verify on CI/PC). So: Install click → download + verify (as macOS) → «Ready to
   install X.Y.Z · Cortex will close and reopen» with **Install and restart**; that second click stops agent
   sessions, terminals and the instance lock through the normal quit path, then installs (`passive`: progress only,
   no questions) and the installer relaunches Cortex. Refused signature: as macOS, nothing installed.
2. **No update for this platform.** A `latest.json` without the running platform's key reads as «Up to date», not
   as an error (needed by §0.4 on both OSes).
3. **Data.** `%APPDATA%\Cortex` is never read or written by the update path; it is not the identifier folder the
   NSIS uninstaller may offer to delete (verify on a PC).
4. macOS flow and strings unchanged; new strings through `labels.ts`; platform from the existing helper (T27d).

**Acceptance (T30c).** Rust: platform-key-missing → up to date; the Windows install path is reached only from the
second click (test with the recorder). Vitest (mocked platform): Windows states (ready to install, install and
restart, refused), macOS states unchanged. `cargo test` + vitest green on the CI `windows` job **once pushed**.
`smoke-t25a.sh` stays macOS-only and unchanged.

| Verified by | What |
|---|---|
| Mac, locally | macOS suite + smokes, `smoke-t25b.sh`, Windows `cargo check` (T26a ratchet at 0) |
| CI only (after Francesco pushes) | Windows `cargo test` + vitest; NSIS build; silent per-user install/uninstall; `signtool verify`; `.sig` version |
| Real Windows PC only | no UAC prompt; SmartScreen; update in place from an older install; passive UI and relaunch; agents and terminals closed before replacement; data untouched; managed-PC policies (AppLocker/WDAC/Defender) |

## 4. Measurable targets

- 0 `SENTINEL-…` in any output; 0 `secrets.` in secret-less jobs; `smoke-t25b.sh` ≤ 60 s.
- macOS: 0 changed bytes in T25b golden outputs, asset names and the T25a smoke line.
- Windows: installer per-user (0 files outside `%LOCALAPPDATA%`), `.exe` hash equal before/after bundling.
- Release run with Windows ≤ 1.5× today's wall time (the Windows jobs run in parallel with macOS).

## 5. Hard rules

- **No secret anywhere** (repo, fixtures, logs, reports); throwaway keys only in `/tmp`.
- **No push, no tag, no release, no `gh` call that writes**, no repo setting or visibility change.
- macOS behaviour, artifacts, naming and flow unchanged; local builds work with no secrets and no network.
- Never claim Windows behaviour the CI job or a real PC did not run: say «compiled, not run».

## 6. Francesco's (no bot can do it)

- Apple Developer ID certificate + App Store Connect API key (I27).
- Authenticode: an Azure Trusted Signing account and identity validation (default), or a `.pfx` certificate.
- The Tauri updater key pair: generated once by him, **never lost** (installed apps trust only its public key);
  private key as secret `TAURI_SIGNING_PRIVATE_KEY` (+ `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`), public key as
  variable `TAURI_UPDATER_PUBKEY`.
- The GitHub Environment `release` (required reviewer, `v*` tags only) holding all signing secrets; the Azure
  federated credential bound to it; a ruleset on who creates `v*` tags.
- Making the repo public, after the I27 blockers (history scan, license, Legal on ownership).
- TeamSystem IT/Security (managed Macs and PCs, self-updating apps, allow-listing) and Compliance (AI policy).
- Push, tag, publishing the draft; the real-PC checks of §3.
