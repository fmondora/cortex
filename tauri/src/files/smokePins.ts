// CORTEX_SMOKE=pinned-notes (T23a, debug only): two launches with the same data folder in /tmp, prepared
// by `scripts/smoke-t23a.sh` (one area with `kpi-acqua.md`, `report.md`, `c.md`).
// Phase 1: three notes pinned through the three menus (the Knowledge column's row, the editor header,
// the tab), `report.md` moved up with ⌥↑, then on disk (outside Cortex, `smoke_pins_disk`) `kpi-acqua.md`
// renamed — never opened, so Rust follows it from the watcher alone — and `report.md` deleted: the group
// follows the rename and drops the deleted note with its line. Rust checks `tauri-areas.json` and exits.
// Phase 2 (the script deleted `c.md` while Cortex was closed): the group is back with the renamed note,
// `c.md` was dropped at startup with its line.

import type { IpcClient } from '../ipc/client'
import type { BootInfo } from '../ipc/types'
import { useFiles } from '../state/files'
import { usePins } from '../state/pins'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { T } from '../ui/labels'
import { openInPane } from './FilesPane'

const sources = () => document.querySelector('[data-testid="knowledge-sources"]')
const shown = () => [...(sources()?.querySelectorAll<HTMLElement>('[data-group="pinned"] [data-testid="pinned-note"]') ?? [])].map((r) => r.dataset.path ?? '')
const lines = () => [...document.querySelectorAll<HTMLElement>('[data-testid="pin-dropped"]')].map((p) => p.textContent ?? '')
const same = (a: string[], b: string[]) => a.length === b.length && a.every((x, i) => x === b[i])

/** Waits for `cond`, rechecking on every DOM or store change (timers are slow with the window hidden). */
function until(what: string, cond: () => boolean, ms = 15_000): Promise<void> {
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
    const off = usePins.subscribe(check)
    const iv = setInterval(check, 10)
    const to = setTimeout(() => done(new Error(`waiting for ${what}`)), ms)
  })
}

const contextMenu = (el: Element) => el.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 40, clientY: 40, button: 2 }))

/** Clicks the menu's Pin to knowledge item and waits for the pin to land. */
async function pinFromMenu(pid: string, path: string) {
  await until(`the pin item for ${path}`, () => !!document.querySelector('[data-testid="pin-note"]'))
  const item = document.querySelector<HTMLButtonElement>('[data-testid="pin-note"]')!
  if (item.dataset.pinned === 'true') throw new Error(`${path} already pinned`)
  item.click()
  await until(`${path} pinned`, () => shown().includes(path) && !!usePins.getState().views[pid]?.paths.includes(path))
}

export async function runPinsSmoke(api: IpcClient, boot: BootInfo) {
  const project = boot.projects.projects.find((p) => !p.missing)
  const report: Record<string, unknown> = {}
  try {
    if (!project) throw new Error('no area')
    const pid = project.id
    report.projectId = pid
    usePins.getState().setApi(api)
    useFiles.getState().setApi(api)
    const first = await api.pinsGet(pid)
    const phase = first.paths.length === 0 && first.dropped.length === 0 ? 1 : 2
    report.phase = phase
    useApp.getState().select({ kind: 'project', id: pid })
    useWork.getState().setPane(pid, 'files')
    await until('the Knowledge column', () => !!sources()?.querySelector('[data-testid="knowledge-note"]'))
    if (phase === 1) {
      if (shown().length) throw new Error('the Pinned group shows with no pins')
      let n = 0
      // 1. The Knowledge column's row (kpi-acqua.md is never opened in this run).
      const row = sources()!.querySelector('[data-testid="knowledge-note"][data-path="kpi-acqua.md"]')
      if (!row) throw new Error('no kpi-acqua.md row')
      contextMenu(row)
      await pinFromMenu(pid, 'kpi-acqua.md')
      n++
      // 2. The editor header's menu.
      openInPane(pid, 'report.md')
      await until('the report.md header', () => !!document.querySelector('[data-testid="file-header"] [data-testid="note-actions"]'))
      document.querySelector<HTMLButtonElement>('[data-testid="file-header"] [data-testid="note-actions"]')!.click()
      await pinFromMenu(pid, 'report.md')
      n++
      // 3. The tab menu.
      openInPane(pid, 'c.md', true)
      await until('the c.md tab', () => !!document.querySelector('[role="tab"][data-path="c.md"]'))
      contextMenu(document.querySelector('[role="tab"][data-path="c.md"]')!)
      await pinFromMenu(pid, 'c.md')
      n++
      report.pinnedViaMenus = n
      if (!same(shown(), ['kpi-acqua.md', 'report.md', 'c.md'])) throw new Error(`order after pinning: ${shown().join(', ')}`)
      // ⌥↑ on report.md: it goes first, Rust agrees.
      const r = sources()!.querySelector<HTMLElement>('[data-testid="pinned-note"][data-path="report.md"]')!
      r.focus()
      r.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', altKey: true, bubbles: true, cancelable: true }))
      await until('the reorder', () => same(shown(), ['report.md', 'kpi-acqua.md', 'c.md']))
      report.reordered = same((await api.pinsGet(pid)).paths, ['report.md', 'kpi-acqua.md', 'c.md'])
      // On disk, outside Cortex: a rename (followed by the watcher, the note not open)…
      const t0 = performance.now()
      await api.smokePinsDisk(pid, 'rename', 'kpi-acqua.md', 'kpi-water.md')
      await until('the rename followed', () => same(shown(), ['report.md', 'kpi-water.md', 'c.md']))
      report.followMs = Math.round(performance.now() - t0)
      report.followed = true
      // …and a delete: dropped, with the quiet line.
      await api.smokePinsDisk(pid, 'delete', 'report.md', null)
      await until('the delete dropped', () => same(shown(), ['kpi-water.md', 'c.md']) && lines().includes(T.unpinnedDeleted('report')))
      report.droppedLine = true
    } else {
      await until('the group after the relaunch', () => same(shown(), ['kpi-water.md']) && lines().includes(T.unpinnedDeleted('c')))
      report.startupDropLine = true
    }
    report.shown = shown()
  } catch (e) {
    report.error = String((e as Error)?.message ?? e)
    report.shown = shown()
    report.lines = lines()
  }
  await api.smokePinsReport(report)
}
