# T8: parity, performance, release

*Implementation spec, rev. 1, 5 Dec 2026. Common rules: `00-regole-comuni.md`.*

## Goal

Close parity with the Swift app (plan §4), measure the targets (plan §1), make the ad hoc signed Release build and decide with Francesco on the side-by-side installation. Remove the «read-only on the real data» protection only with his ok.

## Content

- **Parity checklist** row by row (plan §4), each with a test or a documented check by hand.
- **Measurements** on the Release binary: cold start < 1 s, idle RAM < 200 MB, 2 MB note < 100 ms, streaming 60 fps / < 8 ms, `.app` < 20 MB. Real numbers in the report, estimates marked as such.
- **Round trip with Swift** on a `/tmp` copy of the test data: Tauri writes, Swift reads, and vice versa (chats, projects, terminals, Sessions).
- **Release build** `npm run tauri build` with `signingIdentity: "-"`; no notarization unless asked.
- **Installation** in `~/Applications/Cortex Tauri.app` only with Francesco's ok, only if the Swift app is not open, with a backup; the Swift app stays.
- A «write to the real data» switch in Settings › Data, active only after this phase.

## Acceptance criteria

Checklist signed by Francesco; measurements within the targets or explained; round trip without losses; app installed and started without touching the Swift app.

## Risks

Hidden differences in behavior: the checklist is done with his real chats and projects **only** when he decides so.
