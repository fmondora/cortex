// CORTEX_SMOKE=knowledge-perf (T21a, debug only): the cold open of a large area, in the hidden test
// window, on the two areas prepared by `scripts/smoke-t21a.sh` in /tmp (notes2k, notes2k-clutter).
// Two launches on the same data folder:
// - phase 1 (no `scan-cache.json` yet): for each area, open it on Knowledge; the notes list scrolled
//   to its end and End; Folders, expand «Notes» (longest UI task, note rows and DOM nodes), every note
//   reached by scrolling the tree, End in the tree; a filter matching 2,000 notes. At most one tree.
// - phase 2 (the cache written by phase 1): open each area to its first list, timed.
// Both phases wait for the launch work (index, triage) to have started, then report to Rust
// (`smoke_perf_report`), which adds the scan counters and the launch stamps and checks every threshold.

import type { IpcClient } from '../ipc/client'
import type { BootInfo, Project } from '../ipc/types'
import { useFiles } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L } from '../ui/labels'
import { heartbeat, yieldTask } from './smoke'
import { collectNotes, fileIndex, SMART, visibleRows } from './tree'

const q = <T extends Element = HTMLElement>(sel: string, root: ParentNode = document) => root.querySelector<T>(sel)
const qa = (sel: string, root: ParentNode = document) => [...root.querySelectorAll<HTMLElement>(sel)]
const round = (n: number) => Math.round(n * 10) / 10
let place = ''
/** The Knowledge column of the area being measured (not the one of the area before). */
const column = () => q(`[data-testid="knowledge-sources"][data-place="${CSS.escape(place)}"]`)

/** Waits for `cond`, rechecking on every DOM or store change. */
function until(what: string, cond: () => boolean, ms = 20_000): Promise<void> {
  if (cond()) return Promise.resolve()
  return new Promise((resolve, reject) => {
    const done = (err?: Error) => {
      obs.disconnect()
      off()
      clearInterval(iv)
      clearTimeout(to)
      if (err) reject(err)
      else resolve()
    }
    const check = () => cond() && done()
    const obs = new MutationObserver(check)
    obs.observe(document.body, { childList: true, subtree: true, characterData: true, attributes: true })
    const off = useFiles.subscribe(check)
    const iv = setInterval(check, 5)
    const to = setTimeout(() => done(new Error(`waiting for ${what}`)), ms)
  })
}

const turns = async (n: number) => {
  for (let i = 0; i < n; i++) await yieldTask()
}

function scrollerOf(el: HTMLElement | null): HTMLElement | null {
  for (let p = el?.parentElement ?? null; p; p = p.parentElement) {
    const o = getComputedStyle(p).overflowY
    if (o === 'auto' || o === 'scroll') return p
  }
  return null
}

/** Scrolls `scroller` (fires the scroll event at once: with the window hidden it may wait) and lets
 *  React draw. */
async function scrollTo(scroller: HTMLElement, top: number) {
  scroller.scrollTop = top
  scroller.dispatchEvent(new Event('scroll'))
  await turns(3)
}

/** Scrolls from top to bottom, collecting what `keys` returns at each stop. */
async function sweep(scroller: HTMLElement, keys: () => string[]): Promise<Set<string>> {
  const seen = new Set<string>()
  await scrollTo(scroller, 0)
  for (let guard = 0; guard < 2000; guard++) {
    for (const k of keys()) seen.add(k)
    const before = scroller.scrollTop
    if (before + scroller.clientHeight >= scroller.scrollHeight - 1) break
    await scrollTo(scroller, before + Math.max(40, scroller.clientHeight * 0.8))
    if (scroller.scrollTop === before) break
  }
  for (const k of keys()) seen.add(k)
  return seen
}

const visibleIn = (el: HTMLElement | null, box: HTMLElement) => {
  if (!el) return false
  const r = el.getBoundingClientRect()
  const b = box.getBoundingClientRect()
  return r.height > 0 && r.top >= b.top - 1 && r.bottom <= b.bottom + 1
}

function key(target: HTMLElement, k: string) {
  target.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }))
}

/** Opens the area on Knowledge and times it to its first list on screen. */
async function openArea(p: Project): Promise<number> {
  const t0 = performance.now()
  place = p.id
  useApp.getState().select({ kind: 'project', id: p.id })
  useWork.getState().setPane(p.id, 'files')
  await until(`${p.name}: the first list`, () => !!column()?.querySelector('[data-testid="knowledge-note"], [role="treeitem"]'))
  return round(performance.now() - t0)
}

const trees = () => qa('[role="tree"]').length

async function measureArea(p: Project): Promise<Record<string, unknown>> {
  const out: Record<string, unknown> = { id: p.id, name: p.name }
  out.openMs = await openArea(p)
  let oneTree = trees() <= 1
  const tree = useFiles.getState().trees[p.id]
  if (!tree) throw new Error(`${p.name}: no tree`)
  const notes = collectNotes(tree.nodes)
  out.notes = notes.length
  out.files = tree.files

  // The notes list: every note reachable, the last row shown at the end, End focuses it.
  const list = q<HTMLElement>(`[role="list"][aria-label="${L.notesAndFiles}"]`, column() ?? document)
  const listBox = scrollerOf(list)
  if (!list || !listBox) throw new Error(`${p.name}: no notes list or no scroller`)
  // The list's last row: the last other file in tree order (as `NotesList` walks it), else the last note.
  const others = [...fileIndex(tree.nodes).values()].filter((n) => n.kind !== 'note')
  const lastPath = others.length ? others.at(-1)!.path : notes.at(-1)!.path
  const listed = await sweep(listBox, () => qa('[data-testid="knowledge-note"]', list).map((e) => e.dataset.path ?? '').filter((x) => /\.(md|markdown)$/i.test(x)))
  out.listReachable = listed.size
  out.lastNoteShown = visibleIn(q(`[data-testid="knowledge-note"][data-path="${CSS.escape(lastPath)}"]`, list), listBox)
  await scrollTo(listBox, 0)
  q<HTMLElement>('[data-testid="knowledge-note"]', list)?.focus()
  key(list, 'End')
  await turns(3)
  const active = document.activeElement as HTMLElement | null
  out.endFocusesLast = active?.dataset.path === lastPath && visibleIn(active, listBox)

  // Folders: the tree in the column (and only there).
  q<HTMLElement>(`[role="radio"][title="${L.folders}"]`, column() ?? document)?.click()
  await until(`${p.name}: the tree`, () => !!q('[role="tree"] [role="treeitem"]', column() ?? document))
  oneTree &&= trees() === 1
  const treeEl = q<HTMLElement>('[role="tree"]', column() ?? document)!
  const treeBox = scrollerOf(treeEl)
  if (!treeBox) throw new Error(`${p.name}: the tree has no scroller`)
  const smart = q<HTMLElement>(`[data-key="${SMART}"]`, treeEl)
  if (!smart) throw new Error(`${p.name}: no Notes row`)

  // Expand «Notes»: the longest task on the UI thread, what is in the DOM after.
  const beat = heartbeat()
  await turns(10)
  beat.reset()
  smart.click()
  await until(`${p.name}: the notes in the tree`, () => !!q('[role="treeitem"][data-key^="n:"]', treeEl))
  await turns(10)
  out.expandMaxTaskMs = round(beat.stop().max)
  out.expandNoteRows = qa('[role="treeitem"][data-key^="n:"]', treeEl).length
  out.expandDomNodes = document.getElementsByTagName('*').length
  oneTree &&= trees() === 1

  // Every note reachable by scrolling the tree; End focuses the tree's last row.
  const reached = await sweep(treeBox, () => qa('[role="treeitem"][data-key^="n:"]', treeEl).map((e) => e.dataset.key ?? ''))
  out.reachable = reached.size
  const rows = visibleRows(tree.nodes, notes, (k) => k === SMART)
  const lastKey = rows.at(-1)?.key
  await scrollTo(treeBox, 0)
  q<HTMLElement>(`[data-key="${SMART}"]`, treeEl)?.focus()
  key(treeEl, 'End')
  await turns(3)
  const activeRow = document.activeElement as HTMLElement | null
  out.treeEndFocusesLast = !!lastKey && activeRow?.dataset.key === lastKey && visibleIn(activeRow, treeBox)

  // A filter matching the 2,000 notes in topic folders (not the six big ones): still only the
  // visible rows. Applied when the «Notes» row counts them.
  const input = q<HTMLInputElement>('input[aria-label="Filter files by name"]', column() ?? document)!
  const setValue = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!
  const matching = notes.filter((n) => n.path.includes('topic')).length
  const smartCount = () => q(`[data-key="${SMART}"]`, treeEl)?.textContent ?? ''
  await scrollTo(treeBox, 0)
  const fbeat = heartbeat()
  await turns(10)
  fbeat.reset()
  setValue.call(input, 'topic')
  input.dispatchEvent(new Event('input', { bubbles: true }))
  await until(`${p.name}: the filter`, () => smartCount().endsWith(String(matching)))
  await turns(10)
  out.filterMaxTaskMs = round(fbeat.stop().max)
  out.filterMatches = matching
  out.filterNoteRows = qa('[role="treeitem"]', treeEl).length
  setValue.call(input, '')
  input.dispatchEvent(new Event('input', { bubbles: true }))
  await until(`${p.name}: the filter cleared`, () => smartCount().endsWith(String(notes.length)))
  out.oneTree = oneTree && trees() === 1

  // Back to the list for the next area (the setting is the app's).
  q<HTMLElement>(`[role="radio"][title="${L.notesByTitle}"]`, column() ?? document)?.click()
  await until(`${p.name}: the list again`, () => !q('[role="tree"]', column() ?? document))
  return out
}

/** Phase 2: only the open, timed, with the cache on disk. */
async function openOnly(p: Project): Promise<Record<string, unknown>> {
  const openMs = await openArea(p)
  return { id: p.id, name: p.name, openMs, oneTree: trees() <= 1, notes: collectNotes(useFiles.getState().trees[p.id]?.nodes ?? []).length }
}

export async function runKnowledgePerfSmoke(api: IpcClient, boot: BootInfo) {
  const phase = Object.keys(boot.state.projects).length === 0 ? 1 : 2
  const report: Record<string, unknown> = { phase }
  try {
    const areas = boot.projects.projects.filter((p) => !p.missing)
    if (areas.length !== 2) throw new Error(`${areas.length} areas`)
    useFiles.getState().setApi(api)
    const measured: Record<string, unknown>[] = []
    for (const p of areas) measured.push(phase === 1 ? await measureArea(p) : await openOnly(p))
    report.areas = measured
    // The launch work: wait until triage has started (at most ~8 s after launch).
    const end = Date.now() + 20_000
    while (Date.now() < end) {
      const s = await api.smokePerfStats(areas.map((a) => a.id))
      if (s.launch.triageStartMs != null) break
      await turns(20)
    }
    // A neutral place: the next launch must not reopen an area by itself.
    useApp.getState().select({ kind: 'attention' })
    await turns(5)
  } catch (e) {
    report.error = String((e as Error)?.message ?? e)
  }
  await api.smokePerfReport(report).catch(() => undefined)
}
