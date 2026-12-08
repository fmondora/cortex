// The «a level does not repeat its parent» check on the real DOM: used by the tests (vitest) and by the
// T9 smoke in the test window. The levels:
//   1. the chosen thing: the active item of bar 1 and the title of sidebar 2 (same level, two views);
//   2. the section: the pane's chosen tab (T21c: sidebar 2 has no tabs of its own; a tab there would
//      still count, same level);
//   3. the pane's breadcrumbs, which start from the level below the tab;
//   4. the pane's title (`h1`).
// Two consecutive levels do not have the same name, and no visible tab has the title's name.

import { L } from './labels'

export type NavLevels = { thing: string[]; section: string[]; tabs: string[]; crumbs: string[]; title: string | null }

const norm = (s: string | null | undefined) => (s ?? '').replace(/\s+/g, ' ').trim()
const same = (a: string, b: string) => !!a && a.toLocaleLowerCase('en') === b.toLocaleLowerCase('en')
/** An element's own text, without nested badges (e.g. «Codex» inside an agent's title). */
export function ownText(el: Element | null | undefined): string {
  if (!el) return ''
  const own = norm([...el.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent).join(' '))
  return own || norm(el.textContent)
}
const texts = (els: Iterable<Element>) => [...els].map(ownText).filter(Boolean)

/** The pane's tablists (project or bot). */
export const PANE_TABLISTS = `[role=tablist][aria-label="${L.projectPane}"], [role=tablist][aria-label="${L.botPane}"]`

export function navLevels(root: ParentNode = document): NavLevels {
  const rail = root.querySelector(`aside[aria-label="${L.navigation}"] [aria-current="page"][data-label]`)
  const side = root.querySelector('[data-testid="sidebar2"][data-open="true"]')
  const main = root.querySelector('main')
  const pane = main?.querySelector(PANE_TABLISTS) ?? null
  const sideTabs = side ? [...side.querySelectorAll('[role=tablist] [role=tab]')] : []
  const paneTabs = pane ? [...pane.querySelectorAll('[role=tab]')] : []
  const selected = (tabs: Element[]) => tabs.filter((t) => t.getAttribute('aria-selected') === 'true')
  return {
    thing: [norm(rail?.getAttribute('data-label')), ownText(side?.querySelector('h2'))].filter(Boolean),
    section: texts([...selected(sideTabs), ...selected(paneTabs)]),
    tabs: texts([...sideTabs, ...paneTabs]),
    crumbs: main ? texts(main.querySelectorAll(`nav[aria-label="${L.path}"] [data-crumb]`)) : [],
    title: ownText(main?.querySelector('h1')) || null,
  }
}

/** The problems found: empty if no level repeats its parent. */
export function repeatedLabels(root: ParentNode = document): string[] {
  const n = navLevels(root)
  const out: string[] = []
  for (const t of n.thing) for (const s of n.section) if (same(t, s)) out.push(`«${s}» repeats «${t}»`)
  const below = [...n.crumbs, ...(n.title ? [n.title] : [])]
  // The pane's section is the last of the list (sidebar 2 first, pane after).
  const paneSection = n.section[n.section.length - 1]
  if (paneSection && below[0] && same(paneSection, below[0])) out.push(`«${below[0]}» repeats the tab «${paneSection}»`)
  for (let i = 1; i < below.length; i++) if (same(below[i - 1], below[i])) out.push(`«${below[i]}» repeats «${below[i - 1]}»`)
  if (n.title) for (const t of n.tabs) if (same(t, n.title)) out.push(`tab and title are the same: «${t}»`)
  return [...new Set(out)]
}
