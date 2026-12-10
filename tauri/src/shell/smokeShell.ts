// CORTEX_SMOKE=shell-usability (T21c, debug only): in the hidden test window (1280 × 820), with the data
// prepared by `scripts/smoke-t21c.sh` in /tmp (one area with a long name and deep notes with long
// titles, one bot enabled on it), it walks the three states of I15 B1, B2, B7 and the shortcut of B8:
//   1. one switcher: for each pane (Chat, Terminal, Knowledge, Agents) clicked on the pane's own tabs,
//      exactly one Chat/…/Knowledge tablist, sidebar 2 showing that pane's section, at most one tree;
//   2. sidebar 2 at its minimum width (Home on its edge): no element whose text is cut (scrollWidth over
//      clientWidth, overflow hidden) without a tooltip, on every pane; then a drag to 360 px (saved) and
//      a double-click back to the default (the key removed);
//   3. the editor header in a split pane of 360 px: no two header controls overlap (bounding boxes),
//      the file name is not cut, the mode switch is the one-button menu;
//   4. ⌘, from the focused search field opens Settings, twice still one dialog.
// Then it reports to Rust (`smoke_shell_report`), which checks the settings file and prints the line.

import type { IpcClient } from '../ipc/client'
import type { BootInfo } from '../ipc/types'
import { useChats } from '../state/chats'
import { useFiles } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L } from '../ui/labels'
import { SIDEBAR2_DEFAULT_WIDTH, SIDEBAR2_MIN_WIDTH } from './Sidebar2Frame'
import { modKeyInit } from '../ui/platform'

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))
const q = <E extends Element = HTMLElement>(sel: string, root: ParentNode = document) => root.querySelector<E>(sel)
const qa = <E extends Element = HTMLElement>(sel: string, root: ParentNode = document) => [...root.querySelectorAll<E>(sel)]

/** Waits for `cond`, rechecking on every DOM change and every 20 ms. */
function until(what: string, cond: () => boolean, ms = 10_000): Promise<void> {
  if (cond()) return Promise.resolve()
  return new Promise((resolve, reject) => {
    const done = (err?: Error) => {
      obs.disconnect()
      clearInterval(iv)
      clearTimeout(to)
      if (err) reject(err)
      else resolve()
    }
    const check = () => cond() && done()
    const obs = new MutationObserver(check)
    obs.observe(document.body, { childList: true, subtree: true, characterData: true, attributes: true })
    const iv = setInterval(check, 20)
    const to = setTimeout(() => done(new Error(`waiting for ${what}`)), ms)
  })
}

/** Two frames' worth of settling (rAF may not run with the window hidden). */
const settle = () => sleep(120)

const sidebar = () => q('[data-testid="sidebar2"][data-open="true"]')
const section = () => q('[data-testid="sidebar2-content"]')?.dataset.section ?? null
/** Tablists offering the area's sections (a tab named Knowledge). */
const switchers = () => qa('[role=tablist]').filter((t) => qa('[role=tab]', t).some((x) => x.textContent === L.knowledge)).length
const trees = () => qa('[role=tree]').length

/** Text cut by its box: overflow hidden or clipped, wider content than the box. */
function clipped(root: Element): { withTip: string[]; without: string[] } {
  const withTip: string[] = []
  const without: string[] = []
  for (const el of qa<HTMLElement>('*', root)) {
    if (!el.textContent?.trim() || el.clientWidth === 0) continue
    const cs = getComputedStyle(el)
    if (cs.overflowX !== 'hidden' && cs.overflowX !== 'clip') continue
    if (el.scrollWidth <= el.clientWidth + 1) continue
    // Only the element that holds the text, not a container whose child is the one cut.
    if ([...el.children].some((c) => (c as HTMLElement).scrollWidth > (c as HTMLElement).clientWidth + 1 && getComputedStyle(c).overflowX !== 'visible')) continue
    const text = el.textContent.trim().slice(0, 60)
    if (el.closest('[title]')) withTip.push(text)
    else without.push(text)
  }
  return { withTip, without }
}

/** Header controls whose boxes intersect (more than half a pixel both ways). */
function overlaps(header: HTMLElement): string[] {
  const parts = [
    q('[data-testid="path-file"]', header),
    q('[data-testid="path-folders"]', header),
    q('[data-testid="save-state"]', header),
    q('[data-testid="note-view-menu"]', header) ?? q('[data-testid="note-view"]', header),
    ...qa('[data-testid="note-view"] [role=radio]', header),
    ...qa(':scope > div:last-child > button', header),
  ].filter((e): e is HTMLElement => !!e && e.getBoundingClientRect().width > 0)
  const out: string[] = []
  const name = (e: HTMLElement) => e.dataset.testid ?? e.getAttribute('title') ?? e.textContent?.trim() ?? e.tagName
  for (let i = 0; i < parts.length; i++)
    for (let j = i + 1; j < parts.length; j++) {
      if (parts[i].contains(parts[j]) || parts[j].contains(parts[i])) continue
      const a = parts[i].getBoundingClientRect()
      const b = parts[j].getBoundingClientRect()
      const x = Math.min(a.right, b.right) - Math.max(a.left, b.left)
      const y = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top)
      if (x > 0.5 && y > 0.5) out.push(`${name(parts[i])} × ${name(parts[j])}`)
    }
  // Outside the header: a control drawn past its right edge.
  const box = header.getBoundingClientRect()
  for (const p of parts) if (p.getBoundingClientRect().right > box.right + 0.5) out.push(`${name(p)} past the edge`)
  return out
}

function pointer(type: string, target: EventTarget, clientX: number) {
  target.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, button: 0, buttons: type === 'pointerup' ? 0 : 1, clientX, clientY: 100, pointerId: 1, isPrimary: true }))
}

export async function runShellSmoke(api: IpcClient, boot: BootInfo) {
  const report: Record<string, unknown> = {}
  const steps: string[] = []
  try {
    const project = boot.projects.projects.find((p) => !p.missing)
    if (!project) throw new Error('no area')
    const pid = project.id
    useChats.getState().setApi(api)
    useFiles.getState().setApi(api)
    useApp.getState().select({ kind: 'project', id: pid })
    await until('sidebar 2', () => !!sidebar())
    await useChats.getState().newChat(pid)

    // 1. One switcher: the pane's tabs drive sidebar 2.
    const tab = (label: string) => qa<HTMLButtonElement>(`[role=tablist][aria-label="${L.projectPane}"] [role=tab]`).find((t) => t.textContent === label)
    const expected: [string, string][] = [
      [L.knowledge, 'files'],
      [L.chat, 'chat'],
      [L.terminal, 'work'],
      [L.agents, 'agents'],
      [L.knowledge, 'files'],
    ]
    let maxSwitchers = 0
    let maxTrees = 0
    const sections: string[] = []
    for (const [label, want] of expected) {
      tab(label)?.click()
      await until(`sidebar beside ${label}`, () => section() === want)
      await settle()
      sections.push(section() ?? '')
      maxSwitchers = Math.max(maxSwitchers, switchers())
      maxTrees = Math.max(maxTrees, trees())
      if (qa('[data-testid="sidebar2"] [role=tab]').length) throw new Error('sidebar 2 has tabs')
    }
    // The tree in the column (Folders), still one.
    useApp.getState().updateSettings({ notesView: 'folders' })
    await until('the tree', () => trees() > 0)
    maxTrees = Math.max(maxTrees, trees())
    report.switchers = maxSwitchers
    report.trees = maxTrees
    report.sections = sections
    steps.push('switcher')

    // 2. Sidebar 2 at its minimum width: nothing cut without a tooltip, on every pane.
    const edge = () => q(`[role=separator][aria-label="${L.resizeSidebar}"]`)
    const width = () => Number(sidebar()?.dataset.width ?? 0)
    edge()?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Home', bubbles: true }))
    await until('minimum width', () => width() === SIDEBAR2_MIN_WIDTH)
    let without: string[] = []
    let withTip = 0
    for (const [label, want] of [
      [L.chat, 'chat'],
      [L.terminal, 'work'],
      [L.knowledge, 'files'],
      [L.agents, 'agents'],
    ] as const) {
      tab(label)?.click()
      await until(`sidebar beside ${label}`, () => section() === want)
      await sleep(400)
      const c = clipped(sidebar()!)
      without = [...without, ...c.without.map((t) => `${want}: ${t}`)]
      withTip += c.withTip.length
    }
    useApp.getState().updateSettings({ notesView: 'knowledge' })
    tab(L.knowledge)?.click()
    await until('notes list', () => section() === 'files' && !!q('[data-testid="knowledge-note"]'))
    await sleep(300)
    const c = clipped(sidebar()!)
    without = [...without, ...c.without.map((t) => `files › notes: ${t}`)]
    withTip += c.withTip.length
    report.clippedWithoutTooltip = without.length
    report.clippedWithTooltip = withTip
    if (without.length) report.clipped = without.slice(0, 8)
    // Drag the edge to 360 px: saved once, on release.
    const sep = edge()!
    const x0 = sep.getBoundingClientRect().left + 2
    pointer('pointerdown', sep, x0)
    pointer('pointermove', window, x0 + 60)
    pointer('pointermove', window, x0 + 120)
    pointer('pointerup', window, x0 + 120)
    await until('dragged to 360', () => width() === 360)
    await sleep(300)
    report.savedWidth = (await api.getAppSettings()).app.sidebar2Width ?? null
    // Double-click: back to the default, the key removed.
    edge()?.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))
    await until('default width', () => width() === SIDEBAR2_DEFAULT_WIDTH)
    await sleep(300)
    report.widthAfterReset = width()
    report.resetRemovesKey = !('sidebar2Width' in (await api.getAppSettings()).app)
    steps.push('width')

    // 3. The editor header in a 360 px split pane.
    useFiles.getState().openFile(pid, 'notes/projects/2027/q1/roadmap-2027.md')
    await until('the first note', () => qa('[data-testid="file-header"]').length === 1 && !!q('[data-testid="note-view"], [data-testid="note-view-menu"]'))
    if (!useFiles.getState().splitPane(pid, 'row')) throw new Error('split refused')
    useFiles.getState().openFile(pid, 'notes/team/weekly-review.md')
    await until('two headers', () => qa('[data-testid="file-header"]').length === 2)
    const container = q('[data-testid="notes-pane"]')!
    useFiles.getState().setRatio(pid, [], 360 / container.getBoundingClientRect().width)
    await until('a 360 px pane', () => {
      const w = q('[data-testid="file-header"]')?.getBoundingClientRect().width ?? 0
      return Math.abs(w - 360) < 6
    })
    await until('the narrow header', () => q('[data-testid="file-header"]')?.dataset.narrow === 'true')
    await sleep(300)
    const headers = qa('[data-testid="file-header"]')
    report.headerWidths = headers.map((h) => Math.round(h.getBoundingClientRect().width))
    report.narrowHeaders = headers.filter((h) => h.dataset.narrow === 'true').length
    report.modeMenus = headers.filter((h) => !!q('[data-testid="note-view-menu"]', h)).length
    const bad = headers.flatMap((h) => overlaps(h))
    report.headerOverlaps = bad.length
    if (bad.length) report.overlapping = bad.slice(0, 8)
    // The file name is whole (not cut) in both panes.
    report.namesWhole = headers.filter((h) => {
      const n = q('[data-testid="path-file"]', h)
      return !!n && n.scrollWidth <= n.clientWidth + 1 && (n.textContent ?? '').length > 0
    }).length
    report.headers = headers.length
    report.names = headers.map((h) => {
      const n = q('[data-testid="path-file"]', h)
      return `${n?.textContent}:${n?.clientWidth}/${n?.scrollWidth}@${Math.round(h.getBoundingClientRect().width)}`
    })
    steps.push('header')

    // 4. ⌘, from a focused text field, twice: one Settings dialog.
    useWork.getState().setPane(pid, 'files')
    const field = await (async () => {
      await until('the search field', () => !!q<HTMLInputElement>('[data-testid="knowledge-search-field"]'))
      return q<HTMLInputElement>('[data-testid="knowledge-search-field"]')!
    })()
    field.focus()
    report.fromField = document.activeElement === field
    const press = () => (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent('keydown', { key: ',', ...modKeyInit(), bubbles: true, cancelable: true }))
    press()
    await until('Settings', () => !!q(`[role=dialog][aria-label="${L.settings}"]`))
    press()
    await sleep(200)
    report.settingsDialogs = qa(`[role=dialog][aria-label="${L.settings}"]`).length
    useApp.getState().setSettingsOpen(false)
    steps.push('settings')
  } catch (e) {
    report.error = e instanceof Error ? e.message : String(e)
  }
  report.steps = steps
  await api.smokeShellReport(report)
}
