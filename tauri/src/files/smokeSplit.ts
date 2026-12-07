// CORTEX_SMOKE=split (T19a, debug only): two launches with the same data folder in /tmp, prepared by
// `scripts/smoke-t19a.sh` (one area with `a.md` and `b.md`, a fake MCP server script in /tmp, the file
// secret backend, no agent).
// Phase 1: `a.md` open, ⌘\ splits right, `b.md` in the new pane, the divider moved to 40 %, the fake
// MCP server added to the area and tested into a snapshot tab beside `b.md` (read-only, time and
// source in its header); `a.md` edited in the first pane, notes flushed, state sent; Rust checks the
// layout and the snapshot on disk, and exits.
// Phase 2: the restore brings back two panes, three tabs (`a.md` | `b.md`, MCP result), the active
// pane, the divider; the edited text is in `a.md`'s editor; the MCP tab shows its snapshot.

import type { IpcClient } from '../ipc/client'
import type { BootInfo } from '../ipc/types'
import { docKey, editorOf, useFiles } from '../state/files'
import { useMcp } from '../state/mcp'
import { flushStateSync } from '../state/resume'
import { snapshotItem, useSnapshots } from '../state/snapshots'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { allTabs, isSplit, orderedPanes } from './layout'

export const SPLIT_SMOKE_MARK = 'T19A-EDITED-IN-THE-LEFT-PANE'
/** The fake MCP server the script writes. */
const SERVER = '/tmp/cortex-tauri-t19a-mcp.py'

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))
const editorText = (path: string) => [...document.querySelectorAll(`[data-testid="note-editor"][data-path="${CSS.escape(path)}"] .cm-content`)].map((e) => e.textContent ?? '').join('\n')

/** Waits for `cond`, rechecking on every DOM or store change (timers are slow with the window hidden). */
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
    const iv = setInterval(check, 10)
    const to = setTimeout(() => done(new Error(`waiting for ${what}`)), ms)
  })
}

/** The MCP tab on screen: read-only, its time and source in the header, the tools it found. */
function mcpTabShown(): boolean {
  const v = document.querySelector<HTMLElement>('[data-testid="item-view"][data-kind="mcpResult"]')
  const meta = v?.querySelector<HTMLElement>('[data-testid="snapshot-meta"]')
  return !!v && !!v.querySelector('[data-testid="read-only-badge"]') && !!meta?.dataset.taken && meta.dataset.source === 'fake-docs' && (v.querySelector('[data-testid="snapshot-tools"]')?.textContent ?? '').includes('search')
}

const seen = (pid: string) =>
  orderedPanes(useFiles.getState().layouts[pid] ?? { panes: [], root: { pane: -1 }, active: -1 }).map((p) => p.strip.items.map((t) => `${p.id === useFiles.getState().layouts[pid]?.active ? '>' : ''}${t.path ?? t.item?.kind}`).join('+'))

export async function runSplitSmoke(api: IpcClient, boot: BootInfo) {
  const project = boot.projects.projects.find((p) => !p.missing)
  const first = Object.keys(boot.state.projects).length === 0
  const report: Record<string, unknown> = { phase: first ? 1 : 2 }
  try {
    if (!project) throw new Error('no area')
    const pid = project.id
    const f = () => useFiles.getState()
    f().setApi(api)
    useSnapshots.getState().setApi(api)
    useMcp.getState().setApi(api)
    if (first) {
      useApp.getState().select({ kind: 'project', id: pid })
      useWork.getState().setPane(pid, 'files')
      await import('./NoteEditor')
      f().openFile(pid, 'a.md')
      await until('a.md', () => editorText('a.md').includes('Alpha'))
      // ⌘\: the new pane shows the same note; b.md takes its place there.
      if (!f().splitPane(pid, 'row')) throw new Error('split refused')
      f().openFile(pid, 'b.md')
      await until('b.md beside a.md', () => editorText('b.md').includes('Beta') && editorText('a.md').includes('Alpha'))
      f().setRatio(pid, [], 0.4)
      // The fake MCP server, tested (the smoke is the explicit request) into a snapshot tab.
      const entry = await useMcp.getState().save({ id: null, name: 'fake-docs', transport: 'stdio', command: '/usr/bin/python3', args: ['-I', SERVER], url: '', env: [], headers: [], areas: [pid] }, [pid])
      const snap = await api.knowledgeSnapshotMcp(pid, entry.id, null)
      report.snapshotId = snap.id
      useSnapshots.setState((s) => ({ items: { ...s.items, [snap.id]: snap } }))
      f().openItem(pid, snapshotItem(snap), { newTab: true })
      await until('the MCP result tab', mcpTabShown)
      report.mcpTab = mcpTabShown()
      // Edit a.md in the left pane.
      const left = orderedPanes(f().layouts[pid])[0]
      f().focusPane(pid, left.id)
      await until('a.md editor', () => !!editorOf(docKey(pid, 'a.md')))
      const view = editorOf(docKey(pid, 'a.md'))?.view as import('@codemirror/view').EditorView
      view.dispatch({ changes: { from: view.state.doc.length, insert: `\n${SPLIT_SMOKE_MARK}\n` }, userEvent: 'input.type' })
      // The right pane active again (restored as active).
      f().focusPane(pid, orderedPanes(f().layouts[pid])[1].id)
      const l = f().layouts[pid]
      report.panes = l.panes.length
      report.tabs = allTabs(l).length
      report.seen = seen(pid)
      await f().flushAll()
      await sleep(50)
      await flushStateSync()
    } else {
      await until('the layout to be restored', () => (f().layouts[pid]?.panes.length ?? 0) === 2 && allTabs(f().layouts[pid]).length >= 3)
      const l = f().layouts[pid]
      const panes = orderedPanes(l)
      report.panes = l.panes.length
      report.tabs = allTabs(l).length
      report.seen = seen(pid)
      const shape = JSON.stringify(panes.map((p) => p.strip.items.map((t) => t.path ?? t.item?.kind)))
      const ratio = isSplit(l.root) ? l.root.ratio : 0
      await until('a.md with the edit and the MCP tab', () => editorText('a.md').includes(SPLIT_SMOKE_MARK) && mcpTabShown())
      report.layoutRestored =
        shape === JSON.stringify([['a.md'], ['b.md', 'mcpResult']]) && l.active === panes[1].id && Math.abs(ratio - 0.4) < 0.01 && panes[1].strip.active === 1 && useWork.getState().pane[pid] === 'files'
      if (!report.layoutRestored) report.seen = [...(report.seen as string[]), `ratio ${ratio}`]
    }
  } catch (e) {
    report.error = String((e as Error)?.message ?? e)
  }
  await api.smokeSplitReport(report).catch(() => undefined)
}
