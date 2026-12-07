// CORTEX_SMOKE=tabs (T16a, debug only): two launches with the same data folder in /tmp, prepared by
// `scripts/smoke-t16a.sh` (one project with `one.md`, `two.md` and a 2 MB `big.md` whose first line
// holds a marker).
// Phase 1: the three notes in three tabs, `two.md` pinned (it moves first), `big.md` dragged before
// `one.md`, unsaved text typed in `one.md`, a switch to `big.md` (timed: first frame of a 2 MB note
// coming back to its tab) and back, the text still there; `big.md` left active, notes flushed, state
// sent; Rust writes it and exits.
// Phase 2: the restore brings back the three tabs in the same order, the pin and the active one.

import type { IpcClient } from '../ipc/client'
import type { BootInfo } from '../ipc/types'
import { docKey, editorOf, useFiles } from '../state/files'
import { flushStateSync } from '../state/resume'
import { useApp } from '../state/store'
import { useWork } from '../state/work'

export const TABS_SMOKE_MARK = 'CORTEX-MARK-TABS-2M'
const ORDER = ['two.md', 'big.md', 'one.md']

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))
const editorText = (path: string) => document.querySelector(`[data-testid="note-editor"][data-path="${CSS.escape(path)}"] .cm-content`)?.textContent ?? ''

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
    obs.observe(document.body, { childList: true, subtree: true, characterData: true })
    const off = useFiles.subscribe(check)
    const iv = setInterval(check, 10)
    const to = setTimeout(() => done(new Error(`waiting for ${what}`)), ms)
  })
}

const round = (n: number) => Math.round(n * 10) / 10

export async function runTabsSmoke(api: IpcClient, boot: BootInfo) {
  const project = boot.projects.projects.find((p) => !p.missing)
  const first = Object.keys(boot.state.projects).length === 0
  const report: Record<string, unknown> = { phase: first ? 1 : 2 }
  try {
    if (!project) throw new Error('no project')
    const pid = project.id
    const files = useFiles.getState()
    files.setApi(api)
    if (first) {
      useApp.getState().select({ kind: 'project', id: pid })
      useWork.getState().setPane(pid, 'files')
      await import('./NoteEditor')
      const f = () => useFiles.getState()
      const index = (path: string) => f().tabs[pid]?.items.findIndex((t) => t.path === path) ?? -1
      f().openFile(pid, 'one.md')
      await until('one.md', () => editorText('one.md').includes('One'))
      f().openFile(pid, 'two.md', false, { newTab: true })
      await until('two.md', () => editorText('two.md').includes('Two'))
      f().openFile(pid, 'big.md', false, { newTab: true })
      await until('big.md', () => editorText('big.md').includes(TABS_SMOKE_MARK))
      // Pin two.md: it moves first. Drag big.md before one.md.
      f().setPinned(pid, index('two.md'), true)
      f().moveTab(pid, index('big.md'), index('one.md'))
      // Unsaved text in one.md, then away to big.md and back.
      f().activateTab(pid, index('one.md'))
      await until('one.md again', () => !!editorOf(docKey(pid, 'one.md')))
      const stamp = `typed-before-switching-${Date.now()}`
      const view = editorOf(docKey(pid, 'one.md'))?.view as import('@codemirror/view').EditorView
      view.dispatch({ changes: { from: view.state.doc.length, insert: `\n${stamp}\n` }, userEvent: 'input.type' })
      const dirtyBefore = !!f().docs[docKey(pid, 'one.md')]?.dirty
      const t = performance.now()
      f().activateTab(pid, index('big.md'))
      await until('big.md first frame', () => editorText('big.md').includes(TABS_SMOKE_MARK))
      report.switch2mMs = round(performance.now() - t)
      f().activateTab(pid, index('one.md'))
      await until('one.md with the text', () => editorText('one.md').includes(stamp))
      report.unsavedKept = dirtyBefore && editorText('one.md').includes(stamp)
      f().activateTab(pid, index('big.md'))
      await until('big.md active', () => f().open[pid] === 'big.md')
      const strip = f().tabs[pid]
      report.tabs = strip?.items.length ?? 0
      report.pinned = strip?.items.filter((x) => x.pinned).length ?? 0
      report.seen = strip?.items.map((x) => `${x.pinned ? '*' : ''}${x.path}`)
      if (JSON.stringify(strip?.items.map((x) => x.path)) !== JSON.stringify(ORDER)) throw new Error(`order ${String(report.seen)}`)
      await f().flushAll()
      await sleep(50)
      await flushStateSync()
    } else {
      await until('the tabs to be restored', () => (useFiles.getState().tabs[pid]?.items.length ?? 0) > 0)
      const strip = useFiles.getState().tabs[pid]
      const items = strip?.items ?? []
      report.tabsRestored = items.length
      report.seen = items.map((x) => `${x.pinned ? '*' : ''}${x.path}`)
      report.order = JSON.stringify(items.map((x) => x.path)) === JSON.stringify(ORDER) && items.map((x) => x.pinned).join() === 'true,false,false'
      await until('the active note', () => editorText('big.md').includes(TABS_SMOKE_MARK))
      report.active = strip?.active === 1 && useFiles.getState().open[pid] === 'big.md' && useWork.getState().pane[pid] === 'files'
    }
  } catch (e) {
    report.error = String((e as Error)?.message ?? e)
  }
  await api.smokeTabsReport(report).catch(() => undefined)
}
