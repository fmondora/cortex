// T17: the user-facing name of a project is «Area». This finds the old name in rendered text: the
// word «project» / «projects» in any case, in text nodes and in the labelling attributes
// (`visibleTexts`, the same walk as the Italian check). The vitest suite runs it on every rendered
// screen (`test/setup.ts`), the `areas` smoke in the real window. Data (area names, paths, chat
// messages, file contents) may say «project»: callers pass it as `allowed`. The allowlist below is
// documented in tauri/README.md «Names kept for compatibility».

import { visibleTexts } from './italian'

const WORD = /\bprojects?\b/i

/** Regions that show a file's contents as they are (an agent's frontmatter and raw file): user data,
 *  left out. The Italian check reads them (its allowlist is the data). */
export const VERBATIM = '[data-verbatim]'

/** Fragments that may stay because they are names on disk, not the concept: `projects.json` (the
 *  Swift file the app reads, shown as a path) and `project-settings.json`. */
export const AREA_ALLOWLIST: readonly RegExp[] = [/\bprojects\.json\b/gi, /\bproject-settings\.json\b/gi]

/** Why `text` still says «project», or null. */
export function saysProject(text: string): string | null {
  let rest = text
  for (const r of AREA_ALLOWLIST) rest = rest.replace(r, ' ')
  const m = WORD.exec(rest)
  return m ? `word «${m[0]}»` : null
}

const wholeWord = (d: string) => new RegExp(`(?<![\\p{L}\\p{N}])${d.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}(?![\\p{L}\\p{N}])`, 'gu')

/** The strings under `root` that still say «project», minus the data in `allowed` (as in
 *  `italianStrings`, a string is allowed if it is part of a piece of data, or if it no longer says
 *  «project» once the data inside it, as whole words, is taken out). */
export function projectStrings(root: ParentNode, allowed: Iterable<string> = []): { text: string; why: string }[] {
  const data = [...new Set([...allowed].map((d) => d.replace(/\s+/g, ' ').trim()).filter((d) => d.length >= 2))].sort((a, b) => b.length - a.length)
  const found = new Map<string, string>()
  for (const t of visibleTexts(root, VERBATIM)) {
    if (found.has(t) || !saysProject(t)) continue
    const inData = wholeWord(t)
    if (data.some((d) => d.includes(t) && (inData.lastIndex = 0, inData.test(d)))) continue
    // Data is taken out only as whole words: a short piece of data («ect») must not break the word.
    let rest = t
    for (const d of data) if (rest.includes(d)) rest = rest.replace(wholeWord(d), ' ')
    const why = saysProject(rest)
    if (why) found.set(t, why)
  }
  return [...found].map(([text, why]) => ({ text, why }))
}

/* ---------- T18d: «Files» is never a section name ---------- */

// Owner request (7 Dec 2026): the section is «Knowledge» (the persisted pane id stays `files`). A tab, a
// tablist item, a rail item, a heading or the page title named exactly «Files», or starting with
// «Files », is reported. Run with the «Project» check after every vitest test and in the `areas` walk
// of smoke-t17. User data (a note's own heading, a chat message) is left out.

const SECTION = '[role=tab], [role=tablist] > *, aside[aria-label="Navigation"] button, h1, h2, h3, h4, h5, h6, [role=heading]'
const DATA = `${VERBATIM}, [data-testid=message-scroller]`
const FILES = /^Files(\s|$)/

/** A name that makes «Files» a section, or null. */
export function filesSectionName(name: string | null | undefined): string | null {
  const n = (name ?? '').replace(/\s+/g, ' ').trim()
  return FILES.test(n) ? n : null
}

/** The section names under `root` (and the page title) that say «Files». */
export function filesSections(root: ParentNode, title: string = typeof document === 'undefined' ? '' : document.title): { text: string; why: string }[] {
  const found = new Map<string, string>()
  const t = filesSectionName(title)
  if (t) found.set(t, 'page title «Files»')
  for (const el of root.querySelectorAll<HTMLElement>(SECTION)) {
    if (el.closest(DATA)) continue
    for (const name of [el.getAttribute('aria-label'), el.dataset.label, el.textContent]) {
      const hit = filesSectionName(name)
      if (hit && !found.has(hit)) found.set(hit, 'section «Files» (it is «Knowledge»)')
    }
  }
  return [...found].map(([text, why]) => ({ text, why }))
}
