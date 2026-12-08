// T16a: Obsidian-style tabs in the Notes pane, with the fake in-memory backend. Criteria 1 (three
// tabs keep scroll, selection and unsaved text), 2 (one tab per note, the active clean tab is
// replaced), 3 (shortcuts, middle-click, the menu's ⌘W never closes the window from the Notes pane),
// 4 (drag, pin), 5 (closing a dirty tab saves; a failed save asks), 6 view side (restore, `file`).
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import type { EditorView } from '@codemirror/view'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import { closeTabFromMenu, dropIndex } from '../files/NoteTabs'
import * as tabs from '../files/tabs'
import { tabShortcut, type TabStrip } from '../files/tabs'
import type { AppStateFile } from '../ipc/types'
import { isAppStatePatch } from '../ipc/types'
import { docKey, editorOf, useFiles } from '../state/files'
import { placeStateNow } from '../state/resume'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L, P as PHRASES } from '../ui/labels'
import { emptyState, fakeBackend, makeBoot, resetStore, THREE } from './helpers'

const P = THREE[0].id
const LONG = Array.from({ length: 200 }, (_, i) => `Line ${i} of the long note.`).join('\n')
const FILES: Record<string, string> = {
  'a.md': `# Alpha\n\n${LONG}\n`,
  'b.md': '# Beta\n\nSecond.\n',
  'notes/c.md': '# Gamma\n\nThird.\n',
  'd.md': '# Delta\n',
}

function start(opts: { state?: AppStateFile; files?: Record<string, string> } = {}) {
  const boot = makeBoot({ state: opts.state ?? { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: 'files' } } } })
  const be = fakeBackend(boot, [], [], [], [], opts.files ?? FILES)
  act(() => useApp.getState().init(boot, be.api))
  act(() => useFiles.getState().setApi(be.api))
  act(() => useWork.getState().setPane(P, 'files'))
  render(<Shell />)
  return be
}

const f = () => useFiles.getState()
const strip = () => f().tabs[P]
const paths = () => strip()?.items.map((t) => t.path)
const editorText = (path: string) => document.querySelector(`[data-testid="note-editor"][data-path="${path}"] .cm-content`)?.textContent ?? ''
const viewOf = (path: string) => editorOf(docKey(P, path))?.view as EditorView
const tabList = () => screen.getByRole('tablist', { name: L.openNotes })
const tabEl = (title: string) => within(tabList()).getAllByRole('tab').find((t) => t.querySelector('span')?.textContent === title)!

async function open(path: string, newTab = false) {
  act(() => f().openFile(P, path, false, { newTab }))
  await waitFor(() => expect(viewOf(path)).toBeTruthy())
}
function type(path: string, text: string, at = 0) {
  act(() => viewOf(path).dispatch({ changes: { from: at, insert: text }, userEvent: 'input.type' }))
}

beforeEach(() => resetStore())

describe('the rules (pure)', () => {
  const ids = () => {
    let n = 100
    return () => n++
  }
  const clean = { unsaved: () => false }
  it('one tab per note, the active clean unpinned tab is replaced, otherwise a new tab after the active', () => {
    const next = ids()
    let s: TabStrip = tabs.EMPTY_STRIP
    s = tabs.placePath(s, 'a.md', { ...clean, nextId: next })
    expect(s.items.map((t) => t.path)).toEqual(['a.md'])
    s = tabs.placePath(s, 'b.md', { ...clean, nextId: next })
    expect(s.items.map((t) => t.path)).toEqual(['b.md'])
    s = tabs.placePath(s, 'c.md', { unsaved: (p) => p === 'b.md', nextId: next })
    expect(s.items.map((t) => t.path)).toEqual(['b.md', 'c.md'])
    expect(s.active).toBe(1)
    s = tabs.placePath(s, 'b.md', { ...clean, nextId: next })
    expect(s.active).toBe(0)
    s = tabs.setPinned(s, 1, true)
    expect(s.items.map((t) => `${t.pinned ? '*' : ''}${t.path}`)).toEqual(['*c.md', 'b.md'])
    expect(s.active).toBe(1)
    // Pinned active: never replaced.
    s = { ...s, active: 0 }
    s = tabs.placePath(s, 'd.md', { ...clean, nextId: next })
    expect(s.items.map((t) => t.path)).toEqual(['c.md', 'd.md', 'b.md'])
  })
  it('moves stay on their side of the pinned border; removing activates the right neighbour', () => {
    const s: TabStrip = { items: [{ id: 1, path: 'p.md', pinned: true }, { id: 2, path: 'a.md', pinned: false }, { id: 3, path: 'b.md', pinned: false }], active: 2 }
    expect(tabs.moveTab(s, 2, 0).items.map((t) => t.id)).toEqual([1, 3, 2])
    expect(tabs.moveTab(s, 2, 0).active).toBe(1)
    expect(tabs.moveTab(s, 0, 2).items.map((t) => t.id)).toEqual([1, 2, 3])
    expect(tabs.removeTab({ ...s, active: 1 }, 2)).toEqual({ items: [s.items[0], s.items[2]], active: 1 })
    expect(tabs.removeTab(s, 3).active).toBe(1)
    expect(tabs.nth(s, 9).active).toBe(2)
    expect(tabs.nth(s, 1).active).toBe(0)
    expect(tabs.nth(s, 7).active).toBe(2)
    expect(tabs.cycled(s, 1).active).toBe(0)
    expect(tabs.cycled(s, -1).active).toBe(1)
  })
  it('at most 30 tabs: the oldest clean unpinned one makes room', () => {
    const next = ids()
    let s: TabStrip = tabs.EMPTY_STRIP
    for (let i = 0; i < 30; i++) s = tabs.placePath(s, `n${i}.md`, { ...clean, newTab: true, nextId: next })
    s = tabs.placePath(s, 'one-more.md', { ...clean, newTab: true, nextId: next })
    expect(s.items.length).toBe(30)
    expect(s.items[0].path).toBe('n1.md')
    expect(s.items[s.active].path).toBe('one-more.md')
  })
  it('the saved shape: no empty tabs, the active one by position; missing files dropped on the way back', () => {
    const s: TabStrip = { items: [{ id: 1, path: 'p.md', pinned: true }, { id: 2, path: null, pinned: false }, { id: 3, path: 'b.md', pinned: false }], active: 2 }
    expect(tabs.toSaved(s)).toEqual({ items: [{ path: 'p.md', pinned: true }, { path: 'b.md', pinned: false }], active: 1 })
    expect(tabs.toSaved({ items: [{ id: 2, path: null, pinned: false }], active: 0 })).toBeNull()
    let n = 1
    const back = tabs.fromSaved({ items: [{ path: 'gone.md', pinned: true }, { path: 'b.md', pinned: false }, { path: 'p.md', pinned: true }], active: 1 }, (p) => p !== 'gone.md', () => n++)!
    expect(back.items.map((t) => `${t.pinned ? '*' : ''}${t.path}`)).toEqual(['*p.md', 'b.md'])
    expect(back.items[back.active].path).toBe('b.md')
  })
  it('the shortcuts: ⌘T, ⌘1–⌘9, ⌃Tab, ⌃⇧Tab; ⌘W belongs to the menu', () => {
    const k = (key: string, m: Partial<{ metaKey: boolean; ctrlKey: boolean; shiftKey: boolean; altKey: boolean; code: string }> = {}) => ({ key, metaKey: false, ctrlKey: false, shiftKey: false, altKey: false, ...m })
    expect(tabShortcut(k('t', { metaKey: true }))).toEqual({ kind: 'new' })
    expect(tabShortcut(k('3', { metaKey: true }))).toEqual({ kind: 'nth', n: 3 })
    expect(tabShortcut(k('9', { metaKey: true }))).toEqual({ kind: 'nth', n: 9 })
    expect(tabShortcut(k('Tab', { ctrlKey: true }))).toEqual({ kind: 'cycle', dir: 1 })
    expect(tabShortcut(k('Tab', { ctrlKey: true, shiftKey: true }))).toEqual({ kind: 'cycle', dir: -1 })
    expect(tabShortcut(k('w', { metaKey: true }))).toBeNull()
    expect(tabShortcut(k('t'))).toBeNull()
    expect(tabShortcut(k('t', { metaKey: true, shiftKey: true }))).toBeNull()
    expect(tabShortcut(k('Tab'))).toBeNull()
  })
  it('where a dragged tab lands', () => {
    const rects = [0, 100, 200, 300].map((left) => ({ left, width: 100 }))
    expect(dropIndex(10, rects, 3)).toBe(0)
    expect(dropIndex(260, rects, 0)).toBe(2)
    expect(dropIndex(390, rects, 0)).toBe(3)
    expect(dropIndex(140, rects, 1)).toBe(1)
  })
})

describe('criterion 1: three tabs keep scroll, selection and unsaved text', () => {
  it('switching away and back restores each tab', async () => {
    start()
    await open('a.md')
    await open('b.md', true)
    await open('notes/c.md', true)
    expect(paths()).toEqual(['a.md', 'b.md', 'notes/c.md'])
    expect(within(tabList()).getAllByRole('tab').map((t) => t.querySelector('span')?.textContent)).toEqual(['a', 'b', 'c'])
    // a.md: scrolled and a selection; b.md: unsaved text.
    act(() => f().activateTab(P, 0))
    await waitFor(() => expect(viewOf('a.md')).toBeTruthy())
    act(() => {
      viewOf('a.md').scrollDOM.scrollTop = 420
      viewOf('a.md').dispatch({ selection: { anchor: 30, head: 42 } })
    })
    act(() => f().activateTab(P, 1))
    await waitFor(() => expect(viewOf('b.md')).toBeTruthy())
    expect(viewOf('a.md')).toBeUndefined() // only the active tab's editor is mounted
    const be = useFiles.getState().api!
    ;(be.writeNote as unknown as { mockImplementationOnce(f: () => Promise<never>): void }).mockImplementationOnce(() => new Promise<never>(() => undefined))
    type('b.md', 'Not yet on disk. ')
    act(() => f().activateTab(P, 2))
    await waitFor(() => expect(editorText('notes/c.md')).toContain('Gamma'))
    // b.md is not on disk yet (its save hangs): its tab shows the dot, the text is kept.
    expect(within(tabEl('b')).getByTestId('tab-unsaved')).toBeInTheDocument()
    act(() => f().activateTab(P, 1))
    await waitFor(() => expect(editorText('b.md')).toContain('Not yet on disk. # Beta'))
    act(() => f().activateTab(P, 0))
    await waitFor(() => expect(viewOf('a.md')).toBeTruthy())
    expect(viewOf('a.md').scrollDOM.scrollTop).toBe(420)
    expect(viewOf('a.md').state.selection.main).toMatchObject({ anchor: 30, head: 42 })
  })

  it('a note saved while its tab was away comes back with the saved text, not the text read at opening', async () => {
    const be = start()
    await open('a.md')
    await open('b.md', true)
    type('b.md', 'Saved. ')
    act(() => f().activateTab(P, 0))
    await waitFor(() => expect(be.fs.get('b.md')).toBe('Saved. # Beta\n\nSecond.\n'))
    act(() => f().activateTab(P, 1))
    await waitFor(() => expect(editorText('b.md')).toContain('Saved. # Beta'))
  })
})

describe('criterion 2: where a note opens', () => {
  it('an open note activates its tab; from the tree it replaces the active clean tab, otherwise adds one', async () => {
    start()
    // T21a: from the Knowledge column's notes (the pane's new-tab view has no tree of its own).
    const list = await screen.findByRole('list', { name: L.notesAndFiles })
    fireEvent.click(await within(list).findByText('Alpha'))
    await waitFor(() => expect(viewOf('a.md')).toBeTruthy())
    expect(paths()).toEqual(['a.md'])
    // The breadcrumbs go back to the tree inside the same tab.
    fireEvent.click(within(screen.getByRole('navigation', { name: L.path })).getAllByRole('button')[0])
    expect(paths()).toEqual([null])
    expect(screen.getByTestId('new-tab-prompt')).toHaveTextContent(PHRASES.newTabPrompt)
    fireEvent.click(within(screen.getByRole('list', { name: L.notesAndFiles })).getByText('Beta'))
    await waitFor(() => expect(viewOf('b.md')).toBeTruthy())
    expect(paths()).toEqual(['b.md'])
    // Unsaved changes: a new tab.
    type('b.md', 'Edit. ')
    await open('d.md')
    expect(paths()).toEqual(['b.md', 'd.md'])
    // Already open: its tab, no duplicate.
    act(() => f().openFile(P, 'b.md'))
    expect(paths()).toEqual(['b.md', 'd.md'])
    expect(strip().active).toBe(0)
  })
})

describe('criterion 3: shortcuts, middle-click, the menu ⌘W', () => {
  it('⌘T, ⌘1–⌘9, ⌃Tab, ⌃⇧Tab, middle-click; ⌘W closes a tab, never the window, while Notes is visible', async () => {
    const be = start()
    await open('a.md')
    await open('b.md', true)
    await open('d.md', true)
    await waitFor(() => expect(be.api.setNotesTabs).toHaveBeenLastCalledWith(true))
    fireEvent.keyDown(window, { key: '1', code: 'Digit1', metaKey: true })
    expect(strip().active).toBe(0)
    fireEvent.keyDown(window, { key: '9', code: 'Digit9', metaKey: true })
    expect(strip().active).toBe(2)
    fireEvent.keyDown(window, { key: 'Tab', ctrlKey: true })
    expect(strip().active).toBe(0)
    fireEvent.keyDown(window, { key: 'Tab', ctrlKey: true, shiftKey: true })
    expect(strip().active).toBe(2)
    fireEvent.keyDown(window, { key: 't', metaKey: true })
    expect(paths()).toEqual(['a.md', 'b.md', 'd.md', null])
    expect(within(tabList()).getAllByRole('tab')[3]).toHaveTextContent(L.newTab)
    expect(tabEl('a')).toHaveAttribute('title', expect.stringContaining('⌘W close'))
    expect(tabEl('a')).toHaveAttribute('title', expect.stringContaining('a.md'))
    // The menu's ⌘W: the active tab (the empty one) closes.
    let handled = false
    await act(async () => void (handled = closeTabFromMenu()))
    expect(handled).toBe(true)
    await waitFor(() => expect(paths()).toEqual(['a.md', 'b.md', 'd.md']))
    // Middle-click closes that tab.
    fireEvent(tabEl('b'), new MouseEvent('auxclick', { bubbles: true, button: 1 }))
    await waitFor(() => expect(paths()).toEqual(['a.md', 'd.md']))
    // The last tabs: ⌘W leaves the empty state, never the window.
    await act(async () => void closeTabFromMenu())
    await act(async () => void closeTabFromMenu())
    await waitFor(() => expect(paths()).toEqual([]))
    expect(screen.getByTestId('files-browser')).toBeInTheDocument()
    await act(async () => void (handled = closeTabFromMenu()))
    expect(handled).toBe(true)
    // Another pane: the shortcuts are off and ⌘W goes back to the window (Rust decides).
    act(() => useWork.getState().setPane(P, 'chat'))
    await waitFor(() => expect(be.api.setNotesTabs).toHaveBeenLastCalledWith(false))
    expect(closeTabFromMenu()).toBe(false)
    fireEvent.keyDown(window, { key: 't', metaKey: true })
    expect(paths()).toEqual([])
  })
})

describe('criterion 4: drag and pin', () => {
  it('drag reorders; a pinned tab stays first, is not replaced and ⌘W leaves it open with a hint', async () => {
    start()
    await open('a.md')
    await open('b.md', true)
    await open('d.md', true)
    // Tabs 100 px wide from x = 0.
    for (const el of within(tabList()).getAllByRole('tab')) {
      const i = Number(el.getAttribute('data-tab-index'))
      el.getBoundingClientRect = () => ({ left: i * 100, width: 100, right: i * 100 + 100, top: 0, bottom: 28, height: 28, x: i * 100, y: 0, toJSON() {} }) as DOMRect
    }
    const d = tabEl('d')
    fireEvent.pointerDown(d, { button: 0, clientX: 250, pointerId: 1 })
    fireEvent.pointerMove(window, { clientX: 120, pointerId: 1 })
    fireEvent.pointerUp(window, { clientX: 20, pointerId: 1 })
    expect(paths()).toEqual(['d.md', 'a.md', 'b.md'])
    // Pin b.md from the context menu: it goes first.
    fireEvent.contextMenu(tabEl('b'))
    fireEvent.click(screen.getByRole('menuitem', { name: L.pin }))
    expect(strip().items.map((t) => `${t.pinned ? '*' : ''}${t.path}`)).toEqual(['*b.md', 'd.md', 'a.md'])
    expect(tabEl('b')).toHaveAttribute('data-pinned', 'true')
    // An unpinned tab cannot be dragged before it.
    act(() => f().moveTab(P, 2, 0))
    expect(paths()).toEqual(['b.md', 'a.md', 'd.md'])
    // Pinned and active: a note opened from the list goes into a new tab.
    act(() => f().activateTab(P, 0))
    await open('notes/c.md')
    expect(paths()).toEqual(['b.md', 'notes/c.md', 'a.md', 'd.md'])
    // ⌘W on the pinned tab: nothing closes, a short hint.
    act(() => f().activateTab(P, 0))
    await act(async () => void closeTabFromMenu())
    expect(paths()).toEqual(['b.md', 'notes/c.md', 'a.md', 'd.md'])
    expect(screen.getByRole('status')).toHaveTextContent(PHRASES.pinnedTabHint)
    // The pin icon unpins; then ⌘W closes it.
    fireEvent.click(screen.getByRole('button', { name: `${L.unpin} b` }))
    expect(strip().items.some((t) => t.pinned)).toBe(false)
    await act(async () => void closeTabFromMenu())
    await waitFor(() => expect(paths()).not.toContain('b.md'))
  })
})

describe('criterion 5: closing a tab with unsaved changes', () => {
  it('closing a dirty tab saves it first', async () => {
    const be = start()
    await open('a.md')
    await open('b.md', true)
    type('b.md', 'Keep me. ')
    fireEvent.click(screen.getByRole('button', { name: `${L.closeTab} b` }))
    await waitFor(() => expect(paths()).toEqual(['a.md']))
    expect(be.fs.get('b.md')).toBe('Keep me. # Beta\n\nSecond.\n')
    expect(screen.queryByRole('alertdialog')).toBeNull()
  })

  it('a failed save asks: Cancel keeps the tab, Save writes, Discard drops the text', async () => {
    const be = start()
    await open('a.md')
    await open('b.md', true)
    type('b.md', 'Mine. ')
    be.api.writeNote.mockRejectedValueOnce({ kind: 'io', message: 'Disk full.' })
    await act(async () => void (await f().closeTab(P)))
    const ask = await screen.findByRole('alertdialog', { name: L.unsavedChanges })
    expect(ask).toHaveTextContent('“b” has changes that could not be saved.')
    expect(ask).toHaveTextContent('Disk full.')
    fireEvent.click(within(ask).getByRole('button', { name: L.cancel }))
    expect(screen.queryByRole('alertdialog')).toBeNull()
    expect(paths()).toEqual(['a.md', 'b.md'])
    expect(editorText('b.md')).toContain('Mine. # Beta')
    // Again, and Save: written.
    be.api.writeNote.mockRejectedValueOnce({ kind: 'io', message: 'Disk full.' })
    await act(async () => void (await f().closeTab(P)))
    fireEvent.click(within(await screen.findByRole('alertdialog')).getByRole('button', { name: L.save }))
    await waitFor(() => expect(paths()).toEqual(['a.md']))
    expect(be.fs.get('b.md')).toBe('Mine. # Beta\n\nSecond.\n')
  })

  it('a conflict asks too; Discard closes without writing', async () => {
    const be = start()
    await open('a.md')
    await open('d.md', true)
    type('d.md', 'Mine. ')
    be.fs.set('d.md', '# Delta changed outside\n')
    await act(async () => void (await f().closeTab(P)))
    const ask = await screen.findByRole('alertdialog')
    fireEvent.click(within(ask).getByRole('button', { name: L.discard }))
    await waitFor(() => expect(paths()).toEqual(['a.md']))
    expect(be.fs.get('d.md')).toBe('# Delta changed outside\n')
    // Opened again: the disk's text, no leftover draft.
    await open('d.md', true)
    await waitFor(() => expect(editorText('d.md')).toContain('Delta changed outside'))
  })

  it('a conflict banner belongs to its tab', async () => {
    const be = start()
    await open('a.md')
    await open('d.md', true)
    type('d.md', 'Mine. ')
    be.fs.set('d.md', '# Delta changed outside\n')
    await act(async () => void (await f().save(docKey(P, 'd.md'))))
    expect(await screen.findByText('The file changed on disk while you were editing it.')).toBeInTheDocument()
    act(() => f().activateTab(P, 0))
    await waitFor(() => expect(screen.queryByText('The file changed on disk while you were editing it.')).toBeNull())
    act(() => f().activateTab(P, 1))
    expect(await screen.findByText('The file changed on disk while you were editing it.')).toBeInTheDocument()
    expect(editorText('d.md')).toContain('Mine. # Delta')
  })
})

describe('criterion 6, view side: tabs survive a restart', () => {
  it('order, pinned and active are saved with `file`; at the next start they come back, a gone file is dropped', async () => {
    const be = start()
    await open('a.md')
    await open('b.md', true)
    await open('notes/c.md', true)
    act(() => f().setPinned(P, 2, true))
    act(() => f().activateTab(P, 2))
    await waitFor(() => expect(be.appState.projects[P]?.tabs?.items.length).toBe(3))
    expect(be.appState.projects[P]).toMatchObject({
      file: 'b.md',
      tabs: { items: [{ path: 'notes/c.md', pinned: true }, { path: 'a.md', pinned: false }, { path: 'b.md', pinned: false }], active: 2 },
    })
    expect(isAppStatePatch({ places: { [P]: placeStateNow(P) } })).toBe(true)
    // Restart, with a.md deleted meanwhile.
    const state = structuredClone(be.appState)
    cleanup()
    resetStore()
    const files = { ...FILES }
    delete files['a.md']
    start({ state, files })
    await waitFor(() => expect(paths()).toEqual(['notes/c.md', 'b.md']))
    expect(strip().items[0].pinned).toBe(true)
    expect(f().open[P]).toBe('b.md')
    await waitFor(() => expect(editorText('b.md')).toContain('Beta'))
    expect(screen.queryByTestId('restore-notice')).toBeNull()
  })

  it('a state written by an older build (only `file`) opens that note as one tab', async () => {
    start({ state: { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: 'files', file: 'b.md' } } } })
    await waitFor(() => expect(paths()).toEqual(['b.md']))
    await waitFor(() => expect(editorText('b.md')).toContain('Beta'))
  })

  it('«Open full width» from beside the chat opens a tab and keeps the others', async () => {
    start()
    await open('a.md')
    act(() => {
      f().openFile(P, 'b.md', true)
      useWork.getState().setPane(P, 'chat')
    })
    fireEvent.click(await screen.findByRole('button', { name: 'Open full width' }))
    await waitFor(() => expect(paths()).toEqual(['a.md', 'b.md']))
    expect(useWork.getState().pane[P]).toBe('files')
    expect(f().side[P]).toBeNull()
  })
})

describe('tabs follow renames', () => {
  it('a rename moves the tab, also the tab of a note not loaded yet', async () => {
    const state: AppStateFile = { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: 'files', file: 'a.md', tabs: { items: [{ path: 'notes/c.md', pinned: false }, { path: 'a.md', pinned: false }], active: 1 } } } }
    start({ state })
    await waitFor(() => expect(paths()).toEqual(['notes/c.md', 'a.md']))
    expect(f().docs[docKey(P, 'notes/c.md')]).toBeUndefined()
    await act(async () => void (await f().rename(P, 'notes/c.md', 'gamma')))
    expect(paths()).toEqual(['notes/gamma.md', 'a.md'])
    act(() => f().activateTab(P, 0))
    await waitFor(() => expect(editorText('notes/gamma.md')).toContain('Gamma'))
  })
})

describe('review findings (regressions)', () => {
  /** The next `writeNote` waits until the test lets it go. */
  function holdNextWrite(be: ReturnType<typeof fakeBackend>) {
    const real = be.api.writeNote.getMockImplementation()!
    let release: () => void = () => undefined
    const gate = new Promise<void>((r) => (release = r))
    be.api.writeNote.mockImplementationOnce(async (...args: Parameters<typeof real>) => {
      await gate
      return real(...args)
    })
    return () => release()
  }

  it('text typed during a save, then a switch whose save fails, is still unsaved after coming back and leaving again', async () => {
    const be = start()
    await open('a.md')
    await open('b.md', true)
    type('b.md', 'X ')
    const release = holdNextWrite(be)
    let first!: Promise<void>
    act(() => void (first = f().save(docKey(P, 'b.md'))))
    type('b.md', 'Y ')
    be.api.writeNote.mockRejectedValueOnce({ kind: 'io', message: 'Disk full.' })
    act(() => f().activateTab(P, 0))
    release()
    await act(async () => void (await first))
    await waitFor(() => expect(f().docs[docKey(P, 'b.md')]?.saving).toBe(false))
    expect(be.fs.get('b.md')).toBe('X # Beta\n\nSecond.\n')
    // Back to b.md, no typing, away again: the text is still there and still counts as unsaved.
    act(() => f().activateTab(P, 1))
    await waitFor(() => expect(editorText('b.md')).toContain('Y X # Beta'))
    // Leaving saves twice (the flush, then the editor closing): both fail.
    be.api.writeNote.mockRejectedValueOnce({ kind: 'io', message: 'Disk full.' }).mockRejectedValueOnce({ kind: 'io', message: 'Disk full.' })
    act(() => f().activateTab(P, 0))
    await waitFor(() => expect(f().docs[docKey(P, 'b.md')]?.saving).toBe(false))
    expect(f().docs[docKey(P, 'b.md')]?.draft).toBe('Y X # Beta\n\nSecond.\n')
    expect(within(tabEl('b')).getByTestId('tab-unsaved')).toBeInTheDocument()
    // Nothing failing any more: the next save writes it.
    await act(async () => void (await f().save(docKey(P, 'b.md'))))
    expect(be.fs.get('b.md')).toBe('Y X # Beta\n\nSecond.\n')
  })

  it('after a plain switch the saved tab loses its dot', async () => {
    const be = start()
    await open('a.md')
    await open('b.md', true)
    type('b.md', 'Quick. ')
    act(() => f().activateTab(P, 0))
    await waitFor(() => expect(be.fs.get('b.md')).toBe('Quick. # Beta\n\nSecond.\n'))
    await waitFor(() => expect(within(tabEl('b')).queryByTestId('tab-unsaved')).toBeNull())
    expect(f().docs[docKey(P, 'b.md')]?.draft).toBeNull()
  })

  it('breadcrumbs on a tab with unsaved changes open a new tab instead of hiding them', async () => {
    const be = start()
    await open('b.md')
    type('b.md', 'Mine ')
    be.api.writeNote.mockRejectedValueOnce({ kind: 'io', message: 'Disk full.' })
    await act(async () => void (await f().save(docKey(P, 'b.md'))))
    fireEvent.click(within(screen.getByRole('navigation', { name: L.path })).getAllByRole('button')[0])
    expect(paths()).toEqual(['b.md', null])
    expect(within(tabEl('b')).getByTestId('tab-unsaved')).toBeInTheDocument()
  })

  it('a closed note opens again at the top, not where it was', async () => {
    start()
    await open('a.md')
    await open('b.md', true)
    act(() => f().activateTab(P, 0))
    await waitFor(() => expect(viewOf('a.md')).toBeTruthy())
    act(() => viewOf('a.md').dispatch({ selection: { anchor: 50 } }))
    await act(async () => void (await f().closeTab(P, 0)))
    await open('a.md', true)
    expect(viewOf('a.md').state.selection.main.head).toBe(0)
  })

  it('the close question says when the file changed on disk', async () => {
    const be = start()
    await open('a.md')
    await open('d.md', true)
    type('d.md', 'Mine. ')
    be.fs.set('d.md', '# Delta changed outside\n')
    await act(async () => void (await f().closeTab(P)))
    expect(await screen.findByRole('alertdialog')).toHaveTextContent('“d” changed on disk while you were editing it. Save writes yours over it.')
  })

  it('a rename onto a note open in the active tab leaves one tab', () => {
    const s: TabStrip = { items: [{ id: 1, path: 'a.md', pinned: true }, { id: 2, path: 'b.md', pinned: false }], active: 1 }
    const r = tabs.renamed(s, 'a.md', 'b.md')
    expect(r.items).toEqual([{ id: 1, path: 'b.md', pinned: true }])
    expect(r.active).toBe(0)
  })

  it('at 30 tabs that are all pinned or unsaved, a new note does not replace one', () => {
    let n = 1
    let s: TabStrip = tabs.EMPTY_STRIP
    for (let i = 0; i < 30; i++) s = tabs.placePath(s, `n${i}.md`, { unsaved: () => true, newTab: true, nextId: () => n++ })
    expect(tabs.placePath(s, 'more.md', { unsaved: () => true, nextId: () => n++ })).toBe(s)
  })

  it('tabs opened before the restore finishes are merged with the restored ones', async () => {
    const state: AppStateFile = { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: 'files', file: 'b.md', tabs: { items: [{ path: 'a.md', pinned: true }, { path: 'b.md', pinned: false }], active: 1 } } } }
    const boot = makeBoot({ state })
    const be = fakeBackend(boot, [], [], [], [], FILES)
    let letGo: () => void = () => undefined
    const gate = new Promise<void>((r) => (letGo = r))
    const real = be.api.fileStatus.getMockImplementation()!
    be.api.fileStatus.mockImplementation(async (...args: Parameters<typeof real>) => {
      await gate
      return real(...args)
    })
    act(() => useApp.getState().init(boot, be.api))
    render(<Shell />)
    act(() => f().openFile(P, 'd.md'))
    expect(paths()).toEqual(['d.md'])
    letGo()
    await waitFor(() => expect(paths()).toEqual(['a.md', 'b.md', 'd.md']))
    expect(f().open[P]).toBe('d.md')
    expect(strip().items[0].pinned).toBe(true)
  })
})
