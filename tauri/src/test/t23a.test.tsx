// T23a: pinned notes in Knowledge, with the fake in-memory backend (Rust's PinStore is tested in
// `src-tauri/tests/t23a_pins.rs`). Pin and unpin from each menu (the Knowledge column's row, the tree
// row, the editor header, the tab), the group hidden when empty, its order, drag and ⌥↑/⌥↓ reorder,
// open on click, the deleted line, `pins-changed`, and everything disabled on a read-only folder.
// Pinned tabs (T16a) are a separate thing: their tests are untouched.
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Shell } from '../App'
import type { AppEvents } from '../ipc/client'
import { useFiles } from '../state/files'
import { usePins } from '../state/pins'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L, P as PHRASES, T } from '../ui/labels'
import { emptyState, fakeBackend, makeBoot, makeBot, resetStore, THREE } from './helpers'

const P = THREE[0].id
const FILES: Record<string, string> = {
  'kpi-acqua.md': '# KPI acqua\n\nWater.\n',
  'notes/b.md': '# Beta note\n\nSecond.\n',
  'c.md': '# Gamma\n',
  'report.pdf': '%PDF fake',
}

function start(opts: { writable?: boolean; pins?: string[]; dropped?: string[] } = {}) {
  const base = makeBoot()
  const boot = makeBoot({
    dataDir: { ...base.dataDir, writable: opts.writable ?? true, readonlyReason: opts.writable === false ? { kind: 'notWritable' } : null },
    state: { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: 'files', sidebarTab: 'chat' } } },
  })
  const be = fakeBackend(boot, [], [], [], [], FILES, [makeBot(1, { name: 'Reviewer', enabledProjects: [P] })])
  if (opts.pins) be.pins.lists.set(P, [...opts.pins])
  if (opts.dropped) be.pins.dropped.set(P, [...opts.dropped])
  let events: AppEvents | null = null
  const capture = async (h: AppEvents) => {
    events = h
    return () => undefined
  }
  be.api.subscribe.mockImplementation(capture as unknown as () => Promise<() => undefined>)
  act(() => useApp.getState().init(boot, be.api))
  act(() => useFiles.getState().setApi(be.api))
  act(() => useWork.getState().setPane(P, 'files'))
  render(<Shell />)
  return { be, emit: () => events }
}

const sources = () => screen.getByTestId('knowledge-sources')
const pinnedGroup = () => sources().querySelector('[data-testid="source-group"][data-group="pinned"]') as HTMLElement | null
const pinned = () => [...(pinnedGroup()?.querySelectorAll<HTMLElement>('[data-testid="pinned-note"]') ?? [])].map((r) => r.dataset.path)
const notesRow = (path: string) => sources().querySelector(`[data-testid="knowledge-note"][data-path="${path}"]`) as HTMLElement
const menuItem = () => screen.getByTestId('pin-note')

async function openNote(path: string) {
  await waitFor(() => expect(notesRow(path)).toBeTruthy())
  fireEvent.click(notesRow(path))
  await waitFor(() => expect(useFiles.getState().open[P]).toBe(path))
  await screen.findByTestId('file-header')
}

beforeEach(() => resetStore())
afterEach(() => vi.restoreAllMocks())

describe('T23a: the Pinned group', () => {
  it('is hidden when empty, appears with the first pin, newest last, with its count', async () => {
    const { be } = start()
    await waitFor(() => expect(be.api.pinsGet).toHaveBeenCalledWith(P))
    await waitFor(() => expect(notesRow('kpi-acqua.md')).toBeTruthy())
    expect(pinnedGroup()).toBeNull()
    // From the Knowledge column's row: its context menu.
    fireEvent.contextMenu(notesRow('kpi-acqua.md'))
    expect(menuItem()).toHaveTextContent(L.pinToKnowledge)
    fireEvent.click(menuItem())
    await waitFor(() => expect(pinned()).toEqual(['kpi-acqua.md']))
    expect(be.api.pinNote).toHaveBeenCalledWith(P, 'kpi-acqua.md', null)
    fireEvent.contextMenu(notesRow('c.md'))
    fireEvent.click(menuItem())
    await waitFor(() => expect(pinned()).toEqual(['kpi-acqua.md', 'c.md']))
    // Above Notes & files, same group look (label, count, collapsible).
    const groups = [...sources().querySelectorAll<HTMLElement>('[data-testid="source-group"]')].map((g) => g.dataset.group)
    expect(groups[0]).toBe('pinned')
    expect(groups[1]).toBe('notes')
    const g = pinnedGroup()!
    expect(within(g).getByTestId('group-count')).toHaveTextContent('2')
    expect(within(g).getByText('KPI acqua')).toBeInTheDocument()
    fireEvent.click(within(g).getByRole('button', { name: new RegExp(L.pinned) }))
    expect(pinned()).toEqual([])
    fireEvent.click(within(g).getByRole('button', { name: new RegExp(L.pinned) }))
    expect(pinned()).toEqual(['kpi-acqua.md', 'c.md'])
    // Unpin from the pinned row's own menu: the group goes when empty.
    fireEvent.contextMenu(g.querySelector('[data-path="c.md"]')!)
    expect(menuItem()).toHaveTextContent(L.unpinFromKnowledge)
    fireEvent.click(menuItem())
    await waitFor(() => expect(pinned()).toEqual(['kpi-acqua.md']))
    fireEvent.contextMenu(notesRow('kpi-acqua.md'))
    fireEvent.click(menuItem())
    await waitFor(() => expect(pinnedGroup()).toBeNull())
    expect(be.api.unpinNote).toHaveBeenCalledTimes(2)
    // The note itself is never written.
    expect(be.api.writeNote).not.toHaveBeenCalled()
  })

  it('a click opens the note like a row of Notes & files', async () => {
    start({ pins: ['notes/b.md', 'kpi-acqua.md'] })
    await waitFor(() => expect(pinned()).toEqual(['notes/b.md', 'kpi-acqua.md']))
    fireEvent.click(pinnedGroup()!.querySelector('[data-path="notes/b.md"]')!)
    await waitFor(() => expect(useFiles.getState().open[P]).toBe('notes/b.md'))
    expect(await screen.findByTestId('file-header')).toBeInTheDocument()
    expect(pinnedGroup()!.querySelector('[data-path="notes/b.md"]')).toHaveAttribute('aria-current', 'true')
  })

  it('drag reorders', async () => {
    const { be } = start({ pins: ['kpi-acqua.md', 'notes/b.md', 'c.md'] })
    await waitFor(() => expect(pinned()).toEqual(['kpi-acqua.md', 'notes/b.md', 'c.md']))
    const rows = [...pinnedGroup()!.querySelectorAll<HTMLElement>('[data-testid="pinned-note"]')]
    rows.forEach((el, i) => {
      el.getBoundingClientRect = () => ({ top: i * 28, height: 28, bottom: i * 28 + 28, left: 0, width: 200, right: 200, x: 0, y: i * 28, toJSON() {} }) as DOMRect
    })
    // c.md (third row) dropped above the first.
    fireEvent.pointerDown(rows[2], { button: 0, clientY: 70, pointerId: 1 })
    fireEvent.pointerMove(window, { clientY: 40, pointerId: 1 })
    fireEvent.pointerUp(window, { clientY: 5, pointerId: 1 })
    await waitFor(() => expect(pinned()).toEqual(['c.md', 'kpi-acqua.md', 'notes/b.md']))
    expect(be.api.pinsReorder).toHaveBeenCalledWith(P, ['c.md', 'kpi-acqua.md', 'notes/b.md'])
    expect(be.pins.lists.get(P)).toEqual(['c.md', 'kpi-acqua.md', 'notes/b.md'])
    // The click that ends a drag does not open the note.
    expect(useFiles.getState().open[P] ?? null).toBeNull()
  })

  it('⌥↓ and ⌥↑ move the focused row and keep the focus on it; ↑↓ move the focus', async () => {
    const { be } = start({ pins: ['kpi-acqua.md', 'notes/b.md', 'c.md'] })
    await waitFor(() => expect(pinned()).toEqual(['kpi-acqua.md', 'notes/b.md', 'c.md']))
    const row = (p: string) => pinnedGroup()!.querySelector<HTMLElement>(`[data-path="${p}"]`)!
    row('kpi-acqua.md').focus()
    fireEvent.keyDown(row('kpi-acqua.md'), { key: 'ArrowDown', altKey: true })
    await waitFor(() => expect(pinned()).toEqual(['notes/b.md', 'kpi-acqua.md', 'c.md']))
    expect(document.activeElement).toBe(row('kpi-acqua.md'))
    fireEvent.keyDown(row('kpi-acqua.md'), { key: 'ArrowDown', altKey: true })
    await waitFor(() => expect(pinned()).toEqual(['notes/b.md', 'c.md', 'kpi-acqua.md']))
    // Already last: nothing moves.
    fireEvent.keyDown(row('kpi-acqua.md'), { key: 'ArrowDown', altKey: true })
    fireEvent.keyDown(row('kpi-acqua.md'), { key: 'ArrowUp', altKey: true })
    await waitFor(() => expect(pinned()).toEqual(['notes/b.md', 'kpi-acqua.md', 'c.md']))
    expect(be.pins.lists.get(P)).toEqual(['notes/b.md', 'kpi-acqua.md', 'c.md'])
    // Plain arrows: the focus, not the order.
    fireEvent.keyDown(row('kpi-acqua.md'), { key: 'ArrowUp' })
    expect(document.activeElement).toBe(row('notes/b.md'))
    expect(pinned()).toEqual(['notes/b.md', 'kpi-acqua.md', 'c.md'])
  })

  it('a deleted pinned note leaves a quiet line, which can be dismissed', async () => {
    start({ pins: ['c.md'], dropped: ['old/kpi-2025.md'] })
    await waitFor(() => expect(screen.getByTestId('pin-dropped')).toHaveTextContent(T.unpinnedDeleted('kpi-2025')))
    expect(screen.getByTestId('pin-dropped')).toHaveAttribute('role', 'status')
    // No dialog, no alert.
    expect(screen.queryByRole('alertdialog')).toBeNull()
    fireEvent.click(within(screen.getByTestId('pin-dropped')).getByRole('button', { name: L.dismiss }))
    expect(screen.queryByTestId('pin-dropped')).toBeNull()
    expect(pinned()).toEqual(['c.md'])
  })

  it('`pins-changed` from Rust (a move on disk, Cortex) reloads the group', async () => {
    const { be, emit } = start({ pins: ['kpi-acqua.md'] })
    await waitFor(() => expect(pinned()).toEqual(['kpi-acqua.md']))
    be.pins.lists.set(P, ['archive/kpi-water.md'])
    be.pins.dropped.set(P, [])
    await waitFor(() => expect(emit()).not.toBeNull())
    act(() => emit()!.pinsChanged!(P.toLowerCase()))
    await waitFor(() => expect(pinned()).toEqual(['archive/kpi-water.md']))
  })
})

describe('T23a: Pin / Unpin in the other menus', () => {
  it('the tree row (Folders view)', async () => {
    const { be } = start()
    act(() => useApp.getState().updateSettings({ notesView: 'folders' }))
    const tree = await screen.findByRole('tree', { name: /Notes and files of/ })
    const row = await waitFor(() => {
      const r = within(tree).getByText('c.md').closest('[role="treeitem"]')
      expect(r).toBeTruthy()
      return r as HTMLElement
    })
    fireEvent.contextMenu(row)
    fireEvent.click(menuItem())
    await waitFor(() => expect(pinned()).toEqual(['c.md']))
    expect(be.api.pinNote).toHaveBeenCalledWith(P, 'c.md', null)
    fireEvent.contextMenu(row)
    expect(menuItem()).toHaveTextContent(L.unpinFromKnowledge)
    fireEvent.click(menuItem())
    await waitFor(() => expect(pinnedGroup()).toBeNull())
    // A folder row has no pin menu.
    fireEvent.contextMenu(within(tree).getByText('notes').closest('[role="treeitem"]')!)
    expect(screen.queryByTestId('note-menu')).toBeNull()
  })

  it('the editor header menu', async () => {
    const { be } = start()
    await openNote('kpi-acqua.md')
    fireEvent.click(screen.getByTestId('note-actions'))
    expect(menuItem()).toHaveTextContent(L.pinToKnowledge)
    fireEvent.click(menuItem())
    await waitFor(() => expect(pinned()).toEqual(['kpi-acqua.md']))
    // The menu closed; open again: now Unpin.
    expect(screen.queryByTestId('pin-note')).toBeNull()
    fireEvent.click(screen.getByTestId('note-actions'))
    expect(menuItem()).toHaveTextContent(L.unpinFromKnowledge)
    fireEvent.click(menuItem())
    await waitFor(() => expect(pinnedGroup()).toBeNull())
    expect(be.api.unpinNote).toHaveBeenCalledWith(P, 'kpi-acqua.md')
  })

  it('the tab menu, beside the tab pin (which stays a tab pin)', async () => {
    start()
    await openNote('notes/b.md')
    const tab = screen.getByRole('tablist', { name: L.openNotes }).querySelector('[data-path="notes/b.md"]') as HTMLElement
    fireEvent.contextMenu(tab)
    // Both: the T16a tab pin and the Knowledge pin.
    expect(screen.getByRole('menuitem', { name: L.pin })).toBeInTheDocument()
    fireEvent.click(screen.getByRole('menuitem', { name: L.pinToKnowledge }))
    await waitFor(() => expect(pinned()).toEqual(['notes/b.md']))
    // The tab itself is not pinned.
    expect(tab).toHaveAttribute('data-pinned', 'false')
    fireEvent.contextMenu(tab)
    fireEvent.click(screen.getByRole('menuitem', { name: L.unpinFromKnowledge }))
    await waitFor(() => expect(pinnedGroup()).toBeNull())
  })

  it('a narrow header keeps its buttons: Rename moves into «Note actions» (the name keeps its room, T21c)', async () => {
    const rect = (w: number) => ({ left: 0, top: 0, width: w, height: 40, right: w, bottom: 40, x: 0, y: 0, toJSON() {} }) as DOMRect
    vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(function (this: Element) {
      return (this as HTMLElement).dataset?.testid === 'file-header' ? rect(360) : rect(0)
    })
    const { be } = start()
    await openNote('c.md')
    const h = screen.getByTestId('file-header')
    await waitFor(() => expect(h).toHaveAttribute('data-narrow', 'true'))
    expect(within(h).queryByTitle(L.rename)).toBeNull()
    fireEvent.click(within(h).getByTestId('note-actions'))
    fireEvent.click(screen.getByRole('menuitem', { name: L.rename }))
    const field = await screen.findByRole('textbox', { name: 'New name' })
    fireEvent.change(field, { target: { value: 'gamma.md' } })
    fireEvent.keyDown(field, { key: 'Enter' })
    await waitFor(() => expect(be.api.renamePath).toHaveBeenCalledWith(P, 'c.md', 'gamma.md'))
  })

  it('not for a bot place, a memory or an empty tab', async () => {
    const { be } = start()
    await openNote('c.md')
    useFiles.getState().newTab(P)
    await waitFor(() => expect(screen.getByRole('tablist', { name: L.openNotes }).querySelectorAll('[role="tab"]').length).toBe(2))
    const empty = [...screen.getByRole('tablist', { name: L.openNotes }).querySelectorAll<HTMLElement>('[role="tab"]')].find((t) => !t.dataset.path)!
    fireEvent.contextMenu(empty)
    expect(screen.queryByRole('menuitem', { name: L.pinToKnowledge })).toBeNull()
    expect(be.api.pinsGet).not.toHaveBeenCalledWith(expect.stringMatching(/^bot:/))
  })
})

describe('T23a: read-only data folder', () => {
  it('the group shows; Pin, Unpin and reorder are disabled with the reason', async () => {
    const { be } = start({ writable: false, pins: ['kpi-acqua.md', 'c.md'] })
    await waitFor(() => expect(pinned()).toEqual(['kpi-acqua.md', 'c.md']))
    const row = (p: string) => pinnedGroup()!.querySelector<HTMLElement>(`[data-path="${p}"]`)!
    expect(row('c.md').title).toContain(PHRASES.pinsReadOnly)
    // Menus: disabled, the tooltip says why.
    fireEvent.contextMenu(row('c.md'))
    expect(menuItem()).toBeDisabled()
    expect(menuItem()).toHaveAttribute('title', PHRASES.pinsReadOnly)
    fireEvent.keyDown(document, { key: 'Escape' })
    fireEvent.contextMenu(notesRow('notes/b.md'))
    expect(menuItem()).toBeDisabled()
    fireEvent.keyDown(document, { key: 'Escape' })
    // Keyboard and drag do nothing.
    row('kpi-acqua.md').focus()
    fireEvent.keyDown(row('kpi-acqua.md'), { key: 'ArrowDown', altKey: true })
    const rows = [...pinnedGroup()!.querySelectorAll<HTMLElement>('[data-testid="pinned-note"]')]
    rows.forEach((el, i) => {
      el.getBoundingClientRect = () => ({ top: i * 28, height: 28, bottom: i * 28 + 28, left: 0, width: 200, right: 200, x: 0, y: i * 28, toJSON() {} }) as DOMRect
    })
    fireEvent.pointerDown(rows[1], { button: 0, clientY: 40, pointerId: 1 })
    fireEvent.pointerMove(window, { clientY: 10, pointerId: 1 })
    fireEvent.pointerUp(window, { clientY: 2, pointerId: 1 })
    expect(pinned()).toEqual(['kpi-acqua.md', 'c.md'])
    expect(be.api.pinNote).not.toHaveBeenCalled()
    expect(be.api.unpinNote).not.toHaveBeenCalled()
    expect(be.api.pinsReorder).not.toHaveBeenCalled()
    // The editor header menu too.
    await openNote('kpi-acqua.md')
    fireEvent.click(screen.getByTestId('note-actions'))
    expect(menuItem()).toBeDisabled()
    expect(usePins.getState().views[P].paths).toEqual(['kpi-acqua.md', 'c.md'])
  })
})
