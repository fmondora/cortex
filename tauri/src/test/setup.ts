import '@testing-library/jest-dom/vitest'
import { cleanup, configure } from '@testing-library/react'
import { afterEach, expect } from 'vitest'
import { filesSections, projectStrings } from '../ui/areaWords'
import { italianStrings } from '../ui/italian'
import { areaFixtureData, fixtureData } from './fixtureData'

// The fixtures carry fixed dates (chats `updatedAt` 2026-12-05…12-08, see `helpers.ts`) while the app
// compares them with the wall clock: a chat idle for more than AUTO_ARCHIVE_DAYS (4) goes to Archived
// and is no longer the open one. On the real clock the suite therefore broke by itself on
// 2026-12-09 10:00 UTC. The tests run on a clock that starts at TEST_NOW, just after the latest
// fixture date, and then advances in real time (durations, throttles and waits are unchanged).
// `new Date(x)`, `Date.parse` and `Date.UTC` are untouched; only "now" is shifted. A test that wants
// another instant still uses `vi.useFakeTimers()` / `vi.setSystemTime()`.
export const TEST_NOW = Date.parse('2026-12-08T12:00:00Z')
{
  const RealDate = Date
  const offset = RealDate.now() - TEST_NOW
  const now = () => RealDate.now() - offset
  class TestDate extends RealDate {
    constructor(...args: unknown[]) {
      if (args.length === 0) super(now())
      else super(...(args as [string | number | Date]))
    }
    static now() {
      return now()
    }
  }
  globalThis.Date = TestDate as DateConstructor
}

// T13a: no Italian on any screen a test renders. The data the tests use may be Italian (the allowlist
// in `fixtureData.ts`); the interface may not. The check runs on what is on screen at the end of each
// test, before the cleanup.
// T17: and no «Project» on screen either (the user-facing name is «Area»), with the stricter
// allowlist `areaFixtureData` (test data that itself says «project» does not count).
// T18d: and no section named «Files» (tab, rail item, heading, page title): it is «Knowledge».
afterEach(() => {
  const found = italianStrings(document.body, fixtureData())
  const project = projectStrings(document.body, areaFixtureData())
  const files = filesSections(document.body)
  cleanup()
  expect(found, 'Italian text on screen').toEqual([])
  expect(project, '«Project» on screen (the name is «Area»)').toEqual([])
  expect(files, '«Files» as a section name (it is «Knowledge»)').toEqual([])
})

// `waitFor`/`findBy` wait only as long as needed: the default limit (1 s) was not enough under load
// (e.g. Spotlight reindexing node_modules after `npm ci`) to load lazy chunks such as the note
// editor. The timings to meet live in the benches, not here.
configure({ asyncUtilTimeout: 10_000 })

// CodeMirror measures text with Range: jsdom has no rectangles.
const noRects = () => ({ length: 0, item: () => null, [Symbol.iterator]: [][Symbol.iterator] }) as unknown as DOMRectList
const zeroRect = () => ({ x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0, toJSON: () => ({}) }) as DOMRect
if (typeof Range !== 'undefined') {
  Range.prototype.getClientRects ??= noRects
  Range.prototype.getBoundingClientRect ??= zeroRect
}
