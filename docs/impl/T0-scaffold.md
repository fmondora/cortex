# T0: Tauri 2 scaffold, data folder, themes, two-bar shell

*Implementation spec, rev. 1, 5 Dec 2026. Common rules: `00-regole-comuni.md`.*

## Goal

A Tauri 2 app that starts, finds the right data folder without ever damaging the real one, reads the Swift app's `projects.json`, shows the **two-bar shell** (plan §5.1) with the real projects of the chosen folder, and applies the **four themes** (Light, Dark, TeamSystem, SacredSpace) with their templates. It is the base on which T1 puts the chats.

## Out of scope

Chat (T1), terminal and Sessions (T2), real Attention (T3), file tree and editor (T4), bots (T5), agent map (T6), pipelines (T7). Adding or changing projects (T1). PTY spike: moved to T2. Signing and installation (T8).

## File layout

```
tauri/
  package.json  vite.config.ts  tsconfig.json  index.html  README.md
  ipc-samples/            # JSON examples of the IPC types, read by the Rust and TS tests
  src/
    main.tsx  App.tsx
    ipc/{types.ts, client.ts}        # typed invoke wrappers
    state/store.ts                   # Zustand: boot info, selection, bar 2, theme
    shell/{Rail.tsx, Sidebar2.tsx, MainPane.tsx, ReadOnlyBanner.tsx, Settings.tsx, ThemePicker.tsx}
    themes/{theme.ts, themes.css, ThemeProvider.tsx, assets…}   # from the prototype
    test/…                           # vitest
  src-tauri/
    Cargo.toml  tauri.conf.json  build.rs  capabilities/default.json
    src/{main.rs, lib.rs, error.rs, data_dir.rs, instance.rs, projects.rs, settings.rs, themes.rs, smoke.rs}
    tests/{data_dir.rs, projects.rs, instance.rs, settings.rs}
    tests/fixtures/…
```

- `tauri.conf.json`: `productName` **«Cortex Tauri»**, `identifier` **`dev.mondora.cortex.tauri`** (default, changeable), window 1280×820 min 900×600, title «Cortex», strict CSP (no remote sources), no plugin beyond the ones used.
- Theme assets copied from `prototype-ux/src/themes/` (tokens, woff2 fonts with their OFL licenses, logos, favicon). No file taken from outside the repo.

## Rust: modules and commands

**`data_dir.rs`**

```rust
pub struct DataDirInfo { path: PathBuf, isolated: bool, writable: bool, readonly_reason: Option<ReadonlyReason> }
pub enum ReadonlyReason { RealDataProtected, OtherInstance { app: String, pid: u32 }, SwiftAppRunning, NotWritable }
```

- `isolated` = `CORTEX_DATA_DIR` set (with `~` expanded, path normalized).
- Without `CORTEX_DATA_DIR`: `$HOME/Library/Application Support/Cortex`, `writable = false` with `RealDataProtected`, unless `CORTEX_WRITE_REAL_DATA=1`.
- In any case `writable = false` if the Swift app is running (by observing the processes: an executable ending in `Cortex.app/Contents/MacOS/Cortex`, read-only, no signal) **and** the folder is the real one, or if another Tauri instance holds the lock.
- If the isolated folder does not exist, it is created (only if isolated).

**`instance.rs`**: file `<data>/.instance.lock` `{ "app": "tauri", "pid": 123, "startedAt": "…" }`. Created only if `writable`. If it exists and the pid is alive (`kill(pid, 0)`), the new instance goes read-only with `OtherInstance`. If the pid is dead, the file is replaced. Removed on exit (window close included).

**`projects.rs`**: ports `Cortex/Models/Project.swift` and `Cortex/Stores/ProjectStore.swift` (read the exact shape of the JSON root). `Project { id, name, root_path, date_added, theme_id: Option<String> }` + computed `missing: bool` (folder that does not exist). Unreadable file: a warning in the result; moved to a backup **only if** `writable` (as Swift does), otherwise left where it is.

**`settings.rs`**: new file, Tauri only, `<data>/tauri-settings.json`:

```json
{ "version": 1, "themeId": "system", "variant": "auto", "sidebar2Collapsed": false, "lastLocation": null }
```

If not `writable`, changes stay in memory for the session and the UI says so once.

**`themes.rs`**: built-in themes `system` (Light/Dark/as the system), `teamsystem`, `sacredspace`, plus the list of JSON files in `<data>/Themes/` (only id and name in T0, shown as «custom, coming in T3»).

**`smoke.rs`**: with `CORTEX_SMOKE=1` the window starts hidden (`visible: false`), the frontend calls `smoke_report` after the first render, Rust prints **one JSON line** on stdout and exits with code 0 (or 1 if the frontend does not answer within 15 s).

**`invoke` commands**

| Command | Signature | Notes |
|---|---|---|
| `boot_info` | `() -> BootInfo { appVersion, dataDir: DataDirInfo, projects: ProjectsLoad, settings: AppSettings, themes: Vec<ThemeMeta> }` | a single round trip at startup |
| `list_projects` | `() -> ProjectsLoad { projects: Vec<Project>, warning: Option<String> }` | |
| `set_settings` | `(patch: AppSettingsPatch) -> AppSettings` | `CortexError::ReadOnly` if not writable (the UI keeps the value in memory) |
| `smoke_report` | `(report: SmokeReport)` | only with `CORTEX_SMOKE` |

No events in T0 (the watcher on `projects.json` comes in T1).

## Frontend

- **Bar 1** (≈76 px): Attention (0, empty), Running (0), **Projects** (initials in a square, name on hover, «missing folder» mark), **Bots** (round icons; in T0 an empty section with a discreet line «Bots come later»), Settings at the bottom.
- **Bar 2**, contextual to the project: tabs **Files · Agents · Chat** with honest empty states («coming in T1/T2/T4»), a **Theme** row at the bottom (read-only in T0, shows the project's theme or «Same as the app»). **⌘B** closes and reopens it (state saved in `tauri-settings.json` if writable).
- **Pane**: name and path of the project, «missing folder» state when needed. Without projects: an airy empty state.
- **Read-only banner** at the top when `writable = false`, with the reason in Italian (English since T13a), e.g. «Real data protected: this is a preview of Cortex Tauri. To try it, use CORTEX_DATA_DIR.»; «Cortex (Swift) is open: read-only».
- **Settings**: theme picker with **live preview cards** for the four themes and the variant (Auto/Light/Dark; for SacredSpace Paper/Inverse). Applied immediately to the whole interface.
- **Themes**: CSS variables per theme (colors, fonts, radii, spacing, reading measure, logo in bar 1, accent), resolution project → app → `system`; unknown id → `system`. Take `prototype-ux/src/themes/` (themes.css, theme.ts, ThemeUI), cleaned up.
- Reopens the last selected project (`lastLocation`).

## Acceptance criteria

1. Standard verification (00) all green, `npm run tauri build -- --debug --no-bundle` included.
2. `cargo test` covers: folder resolution (with and without `CORTEX_DATA_DIR`, `~`, fake `$HOME`), the `writable` matrix (isolated; real protected; real with `CORTEX_WRITE_REAL_DATA=1`; other instance alive; dead pid), the instance lock (create, refuse, replace, remove), `projects.json` (fixture written as Swift does with and without `themeID`, missing folder, corrupt file: warning, and moved to a backup only if writable), settings (round trip; refusal when read-only).
3. vitest covers: theme resolution (project > app > system, unknown id), ⌘B, bar 1 with 3 projects (square initials, missing one marked), banner with the various reasons.
4. **Isolated smoke**: fixture `/tmp/cortex-tauri-t0/projects.json` with 3 projects (folders in `/tmp/cortex-tauri-t0/progetti/…`, one missing):

   ```sh
   CORTEX_DATA_DIR=/tmp/cortex-tauri-t0 CORTEX_SMOKE=1 src-tauri/target/debug/cortex-tauri
   ```

   prints a line like `{"smoke":"ok","isolated":true,"writable":true,"projects":3,"missing":1,"theme":"system","rendered":true}` and exits 0 in less than 15 s; `.instance.lock` was created and removed.
5. **Protected smoke** (fake Application Support, never the real one): `HOME=/tmp/cortex-tauri-t0-home`, no `CORTEX_DATA_DIR`, fixture in `/tmp/cortex-tauri-t0-home/Library/Application Support/Cortex/projects.json`: the report says `"writable":false,"readonlyReason":"realDataProtected"` and **no file** changes or appears in that folder (comparison of the listing and the mtimes before and after).
6. The T0 JS bundle stays under 300 kB gzip (indicative value; if it goes over, the report explains why).

## Risks

- WKWebView with a hidden window might not start the JS: in that case a tiny off-screen window, documented.
- Detecting the Swift app through processes is a heuristic: it only errs on the side of caution (more read-only, never less).
- Crates and npm packages are downloaded at the first build (network needed on the Mac, no `sudo`).
