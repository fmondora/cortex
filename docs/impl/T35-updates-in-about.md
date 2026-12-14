# T35: Updates in About, and opt-in updates for ad-hoc macOS builds (I34)

*Implementation spec, rev. 1, 14 Dec 2026. Common rules: `00-regole-comuni.md`. Source: `docs/improvements.md` I34,
`T25-updates.md`, `T30-windows-release-updates.md`. Two rounds: **T35a** release side, **T35b** app side.*

## 0. Why

Francesco's decision (14 Dec 2026, chat): he has **no Apple Developer certificate and no Apple secrets**. He wants
in-app updates for himself now, from GitHub Releases, with builds that are **not Apple-signed** (ad-hoc), protected
only by the free Tauri updater key (minisign). Apple signing and notarization come later, only to distribute to
colleagues. This reverses, **for macOS only and only as an explicit opt-in**, the T25 rule «never the updater for an
unsigned build» (`release-preflight.sh`, review fix S3). Windows is unchanged: its updater still needs Authenticode.

## 1. Decisions

1. **Opt-in.** Repository variable `RELEASE_UNSIGNED_MAC_UPDATES=true`. It takes effect only when the macOS build is
   **not Developer ID signed** (no complete `APPLE_CERTIFICATE*` / `APPLE_SIGNING_IDENTITY`) and the updater key secret
   `TAURI_SIGNING_PRIVATE_KEY` and the variable `TAURI_UPDATER_PUBKEY` exist. Then the macOS build gets the updater
   config, `Cortex-X.Y.Z-universal.app.tar.gz` + `.sig` and the four macOS keys of `latest.json`. A Developer ID
   build that is not notarized keeps today's rule (no updater); a fully signed one is not affected by the variable.
   Without the variable every output is byte-identical to today's (golden digests of `smoke-t25b.sh`).
2. **Reachability.** The endpoint is `releases/latest/download/latest.json`, and GitHub's `latest` ignores drafts and
   prereleases. With the opt-in on, the draft is **not** marked prerelease (it stays a draft: Francesco publishes it
   by hand, and only then installed apps see it). Its notes start with «Not Apple-signed (ad-hoc build): …». The
   asset keeps its honest name `…-universal-UNSIGNED.zip`. If an unsigned Windows installer is built in the same run
   (`RELEASE_WINDOWS=true`), the draft is a prerelease again (T30 §0.5) and the preflight warns that installed apps
   will not see it.
3. **Version from the tag.** `vMAJOR.MINOR.PATCH` (digits, no leading zeros, no suffix) or the preflight fails. The
   committed versions are no longer compared with the tag: `overlay-version.json` (`{"version": "X.Y.Z"}`) is passed
   to `tauri build` with the other overlay, the Windows overlay carries the same `version`, and
   `scripts/stamp-version.py` writes X.Y.Z into `Cargo.toml`, `Cargo.lock`, `package.json` and `package-lock.json`
   of the CI checkout before the tests (so `CARGO_PKG_VERSION` agrees with the app).
4. **Build identity.** `CFBundleVersion` (macOS «Version X (Y)») is the short commit hash, for local builds too:
   `npm run tauri` goes through `scripts/tauri.mjs`, which merges every `--config` given and adds
   `bundle.macOS.bundleVersion` for `build` and `bundle`. `build.rs` embeds the same hash and the UTC build date
   (`CORTEX_COMMIT`, `CORTEX_BUILD_DATE`, both overridable by env). A hex hash is not a numeric `CFBundleVersion`:
   fine outside the App Store, to revisit if Cortex ever ships there.
5. **Quarantine.** Verified in `tauri-plugin-updater` 2.14.1: the macOS install unpacks the `.tar.gz` with the `tar`
   crate (`unpack_xattrs` off by default) into a temp dir and swaps it with the bundle (`renamex_np`); CI tars with
   `COPYFILE_DISABLE=1`; Cortex is not sandboxed and has no `LSFileQuarantineEnabled`. So no `com.apple.quarantine`
   is written. Belt and braces: after every install Cortex removes `com.apple.quarantine` from the installed bundle
   (`platform`), tested on a `/tmp` fixture. A Cortex started from a translocated path (run from Downloads without
   moving it) cannot be replaced: About says so and offers no Download. Same for a bundle in a folder the user
   cannot write (e.g. `/Applications` owned by another admin): the plugin would ask for an administrator through
   `run_on_main_thread`. *Corrected in T35c (review L6):* that call does run from the main thread (synchronously;
   `EventLoopClosed` once the loop is gone), so it would not hang; Cortex refuses because the password prompt would
   appear unannounced during a quit or before the window. `replaceable` checks write access only: an ACL deny,
   `uchg` or App Management can still reach the prompt. The install path checks again and deletes the kept update.
6. **About (I34).** An in-app About view replaces the native panel on both systems (custom menu item: app submenu
   on macOS, Help on Windows). It shows `0.2.0 · <commit> · <build date>`, the update state, the available version
   with its notes, **Download** (progress, **Cancel**), then **Restart now** / **Later**. The rail dot opens About.
   `Settings › Updates` becomes the version line and a link to About.
7. **One flow on both systems.** Download → the plugin verifies → the bytes and the manifest are written to
   `<app cache dir>/updates` (outside the data folder; debug builds may override it with `CORTEX_UPDATE_DIR`) →
   **Restart now** (the normal quit path, then install and relaunch) or **Later** (installs at the end of the next
   quit, or at the next launch before the window opens). Before installing, the plugin rebuilds the update from the
   stored manifest (`restore_update`) and verifies the bytes again (`install` verifies); a stored update that is not
   newer, or does not verify, is deleted, not installed. Debug builds give it to the recorder instead.
8. **Cancel.** The download runs in its own task; Cancel aborts it. The plugin keeps the download in memory, so
   nothing is left on disk; the state goes back to «Update available».
9. **Inert build.** No updater config: About says «Updates are not enabled in this build.» (T35c, review L2), no
   Download, no timer, no request. A build with the opt-in says «Updates from GitHub (not Apple-signed)».
10. **Unchanged.** Check at launch + every 6 h + «Check for updates»; signature check by the plugin with
    `requireSignedVersion`; the data folder is never touched by the update path; Restart now asks no confirmation
    (terminals go back to «Paused · restart», as on any quit).
11. **Code identity (T35c, review M3).** An ad-hoc build's designated requirement is its cdhash, so every in-app
    update changes Cortex's code identity: Keychain items (the MCP secrets) and privacy grants (Files & Folders,
    Automation) may prompt again. README, this spec and the opt-in release notes line say so. In a build an
    update installed, `errSecAuthFailed` / `errSecInteractionNotAllowed` read «Keychain access was reset by the
    update: allow it again.». Developer ID is the real fix (deferred).

## 2. Acceptance

**T35a.** `smoke-t25b.sh`: every existing case green (the tag/version mismatch cases now pass with the version from
the tag; malformed tags fail); opt-in {on, off} × updater key {present, absent} × Apple {none, sign only, all} →
expected decision, overlays, notes, prerelease, `latest.json` keys and exact asset set; Windows never gets an
unsigned updater whatever the variable; `stamp-version.py` on fixtures; `scripts/tauri.mjs` merges configs and adds
the bundle version; the workflow wiring (sign job runs for the opt-in, codesign gated on `sign`, the variable
re-checked in `sign`).

**T35b.** Rust: the staged update (write, restore, delete when not newer or not verifying), the state machine on both
flows (Download → ready → Restart now / Later, Cancel → available, quit installs once), quarantine removal, the menu
item. Vitest: About in every state (inert, opt-in line, available with notes, downloading with Cancel, ready with
Restart now / Later, later, installing, refused, translocated), the rail dot opens About, Settings › Updates links to
it, nothing downloads without the click. `smoke-t25a.sh` adapted (Download, tampered refused, verified and staged
outside the data folder, Later, Restart now → recorder).

## 3. Hard rules

- No push, no tag, no release, no secret, no change to repository settings. Throwaway keys and fixtures in `/tmp`.
- Never `~/wip/teamsystem/second-me`, the real `~/.claude`, the Keychain or a running Cortex.
- Windows never gets the updater without Authenticode. Local builds stay inert.
- Not tested here: a real release, a real download from GitHub, a real install and relaunch (say so in the report).

## 4. T35c: review fixes (`/tmp/cortex-T35-review.md`)

- **H1** `stamp-version.py` matches on LF and writes each file back with its own line ending; `.gitattributes`
  keeps `*.toml *.lock *.json` LF; smoke-t25b stamps CRLF copies too.
- **M1** Only the instance holding the data folder's lock downloads or installs (a read-only one says «Another
  Cortex is open on this data folder: update from that one.»); at quit the install runs before the lock is
  released. `update.json` records the bundle the Download was made from; another bundle leaves it alone.
- **M2** README «First real update of an ad-hoc build, by hand» (S7b): the opt-in path on a throwaway fork.
- **M3** §1.11.
- **L1** A failed install writes `last-install-error` in the stage folder; About shows it once after the relaunch.
- **L3** The opt-in with an unsigned Windows installer fails the preflight unless `RELEASE_OPT_IN_PRERELEASE=true`.
- **L4** A kept update not newer than the bundle on disk (`CFBundleShortVersionString`) is deleted.
- **L5** Debug builds without `CORTEX_UPDATE_DIR` use `<app cache dir>/updates-dev`.
- **L6** §1.5 corrected (docs only, the refusal stays).
- **L7** The notes are plain text under «Release notes · from GitHub, not verified».
- **N1** The `.sig` version check is anchored. **N2** The dead `disabled` is gone; `checking` and `failed` are tested.
  **N3** The stamp step runs after the caches. **N4** `sign` compares the variable byte for byte.
  **N6** smoke-t25a `launch-older` (0.0.9) and `launch-other-bundle`. Not done: N5, N7.
