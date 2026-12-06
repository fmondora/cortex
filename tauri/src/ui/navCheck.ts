// Il controllo «un livello non ripete il padre» sul DOM vero: lo usano i test (vitest) e lo smoke T9
// nella finestra di prova. I livelli:
//   1. la cosa scelta: la voce attiva della barra 1 e il titolo della barra 2 (stesso livello, due viste);
//   2. la sezione: il tab scelto della barra 2 e quello del riquadro (stesso livello);
//   3. le briciole del riquadro, che partono dal livello sotto il tab;
//   4. il titolo (`h1`) del riquadro.
// Due livelli consecutivi non hanno lo stesso nome, e nessun tab visibile ha il nome del titolo.

import { L } from './labels'

export type NavLevels = { thing: string[]; section: string[]; tabs: string[]; crumbs: string[]; title: string | null }

const norm = (s: string | null | undefined) => (s ?? '').replace(/\s+/g, ' ').trim()
const same = (a: string, b: string) => !!a && a.toLocaleLowerCase('en') === b.toLocaleLowerCase('en')
/** Il testo proprio di un elemento, senza i badge annidati (es. «Codex» dentro il titolo di un agente). */
export function ownText(el: Element | null | undefined): string {
  if (!el) return ''
  const own = norm([...el.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent).join(' '))
  return own || norm(el.textContent)
}
const texts = (els: Iterable<Element>) => [...els].map(ownText).filter(Boolean)

/** I tablist del riquadro (progetto o bot). */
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

/** I problemi trovati: vuoto se nessun livello ripete il padre. */
export function repeatedLabels(root: ParentNode = document): string[] {
  const n = navLevels(root)
  const out: string[] = []
  for (const t of n.thing) for (const s of n.section) if (same(t, s)) out.push(`«${s}» repeats «${t}»`)
  const below = [...n.crumbs, ...(n.title ? [n.title] : [])]
  // La sezione del riquadro è l'ultima della lista (barra 2 prima, riquadro dopo).
  const paneSection = n.section[n.section.length - 1]
  if (paneSection && below[0] && same(paneSection, below[0])) out.push(`«${below[0]}» repeats the tab «${paneSection}»`)
  for (let i = 1; i < below.length; i++) if (same(below[i - 1], below[i])) out.push(`«${below[i]}» repeats «${below[i - 1]}»`)
  if (n.title) for (const t of n.tabs) if (same(t, n.title)) out.push(`tab and title are the same: «${t}»`)
  return [...new Set(out)]
}
