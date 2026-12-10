# T28: the area activity dot (I29)

*Round T28a, 10 Dec 2026. The spec is item I29 in `docs/improvements.md`; this file holds only the acceptance
criteria as implemented and the precedence decision.*

## Precedence

**Red > green > amber.** Red (the area waits for you) is the only state in which the work stops until you act,
so it never hides behind a pulse. Green over amber: queued work in an area that is already working adds nothing
to know at a glance. This differs on purpose from the bot dot (paused > running > queued > seeking), which is
unchanged.

What counts:
- red: an unresolved Attention of the area that is not `info` and not quiet (a bot set to «urgent only» or
  «digest»: it has no badge either). A Session ready for review is red through its `sessionReady` Attention
  (`hub.rs`), not through `SessionView.status`. **Deviation from I29**, which also lists «a Session in
  `waiting`»: the UI holds Sessions only for the areas loaded since launch, so that rule gave the same Session a
  red dot in one area and none in another, and kept a visited area red for days after you had seen it;
- green: any «Running» item of the area (chat turn, agent terminal, Session agent, bot turn, pipeline run,
  check), or a Session with `agentRunning` not yet in «Running»;
- amber: the area's bot queue has `queued > 0`. Every area's queue is read once at start (in memory in Rust,
  one call per area), then refreshed on `bots-changed`.

Area ids match in any case. An area whose folder is missing shows its mark and no dot.

## Acceptance criteria

1. Vitest for the state function: idle → no dot; Session agent running → green; only waiting (an open
   Attention, `sessionReady` included) → red, a seen Session `waiting` alone → no dot; only queued → amber; red + green → red, green + amber → green, red + amber → red;
   another area's items do not light this area. (`src/test/t28a.test.tsx`)
2. Vitest for the rendered tile: tone per state, only on its area, tooltip on the dot and the tile.
3. The tooltip lists what runs, waits and is queued, with counts («2 running: … · 1 waiting for you: … ·
   1 queued»).
4. Clicking the dot opens «Running» with only that area's items; «Show all» clears the filter; clicking the tile
   still opens the area.
5. The dot follows the events (on with a Session, off when it ends), no polling: over 10 s of fake time the IPC
   count is the same with and without the dot (fake backend; a polling mutation makes the test fail).
6. Reduced motion: the pulse is `motion-safe:animate-pulse` for areas and bots; red, amber and paused are steady.
7. Checks are a «Running» kind (`check`): registered with the area's id and folder (project or Session worktree)
   while they run, gone after; Stop ends the check's whole process group (grandchild included), also when asked
   before the spawn, and the bot reads «stopped by the user … do not run it again in this turn», not a code
   failure. (`tests/t20b_checks_triage.rs`)
8. Hand check in a real window: the dot appears within 1 s of a Session starting and disappears within 1 s of it
   finishing.
