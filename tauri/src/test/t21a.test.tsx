// T21a (I15 A): the cold open of a large area. Windowed rows in the Knowledge tree and the notes list
// (every note reachable, a few rows in the DOM, the keyboard as before), one tree per area, one
// `scan_files` in flight per area, the debounced and memoised filter, the first-screen signal.
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Shell } from '../App'
import { FILTER_DEBOUNCE_MS, TREE_ROW_PX } from '../files/FileTree'
import { collectNotes, SMART, treeWork } from '../files/tree'
import { DEFAULT_VIEWPORT, OVERSCAN, scrollFor, windowRange } from '../files/windowed'
import type { FileTree } from '../ipc/types'
import { useFiles } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L } from '../ui/labels'
import { emptyState, fakeBackend, makeBoot, resetStore, THREE } from './helpers'

const P = THREE[0].id
const N = 2000

/** 2,000 notes in 4 levels of folders, a few other files. */
function bigArea(): Record<string, string> {
  const out: Record<string, string> = {}
  for (let i = 0; i < N; i++) out[`area-${i % 14}/sub-${i % 7}/topic-${i % 4}/note-${String(i).padStart(4, '0')}.md`] = `# Note ${String(i).padStart(4, '0')}\n\nText.\n`
  out['README.md'] = '# Zulu readme\n'
  out['src/main.rs'] = 'fn main() {}\n'
  return out
}

function start(opts: { files?: Record<string, string>; folders?: boolean; sidebarTab?: 'chat' | 'files' } = {}) {
  const boot = makeBoot({ state: { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: 'files', sidebarTab: opts.sidebarTab ?? 'chat' } } } })
  const be = fakeBackend(boot, [], [], [], [], opts.files ?? bigArea())
  act(() => useApp.getState().init(boot, be.api))
  if (opts.folders) act(() => useApp.setState({ settings: { ...useApp.getState().settings, notesView: 'folders' } }))
  act(() => useFiles.getState().setApi(be.api))
  act(() => useWork.getState().setPane(P, 'files'))
  render(<Shell />)
  return be
}

const tree = () => screen.findByRole('tree', { name: /Notes and files of/ })
const items = (root: HTMLElement) => within(root).queryAllByRole('treeitem')
const key = (el: Element | null) => (el as HTMLElement | null)?.dataset.key

beforeEach(() => resetStore())
afterEach(() => vi.restoreAllMocks())

describe('criterion 1/3: windowing maths', () => {
  it('renders the rows in the viewport plus the overscan, never past the ends', () => {
    expect(windowRange(0, 600, 2000, 28, 8)).toEqual([0, 22 + 8])
    expect(windowRange(2800, 600, 2000, 28, 8)).toEqual([100 - 8, Math.ceil(3400 / 28) + 8])
    expect(windowRange(2000 * 28, 600, 2000, 28, 8)).toEqual([1992, 2000])
    // The list starts below the viewport's top: its first rows only.
    expect(windowRange(-300, 600, 2000, 28, 8)).toEqual([0, Math.ceil(300 / 28) + 8])
    // The list is below the viewport entirely: only the overscan.
    expect(windowRange(-900, 600, 2000, 28, 8)).toEqual([0, 8])
    expect(windowRange(0, 600, 0, 28)).toEqual([0, 0])
  })
  it('scrolls just enough to show a row, up or down', () => {
    // List at 100 px in the scroller, viewport 600 px.
    expect(scrollFor(0, 28, 100, 0, 600)).toBe(0)
    expect(scrollFor(50, 28, 100, 0, 600)).toBe(100 + 51 * 28 - 600)
    expect(scrollFor(10, 28, 100, 2000, 600)).toBe(100 + 280)
    expect(scrollFor(70, 28, 100, 1500, 600)).toBe(1500)
  })
})

describe('criterion 2: expanding «Notes» with 2,000 notes', () => {
  it('only the visible rows are in the DOM, with their level, set size and position', async () => {
    start({ folders: true })
    const t = await tree()
    fireEvent.click(within(t).getByText('Notes'))
    await waitFor(() => expect(within(t).getAllByRole('treeitem').some((r) => key(r)?.startsWith('n:'))).toBe(true))
    const rows = items(t)
    // Without layout: a 600 px viewport.
    expect(rows.length).toBeLessThanOrEqual(Math.ceil(DEFAULT_VIEWPORT / TREE_ROW_PX.compact) + OVERSCAN + 1)
    expect(rows.length).toBeLessThan(150)
    const smart = rows.find((r) => key(r) === SMART)!
    expect(smart).toHaveAttribute('aria-level', '1')
    expect(smart).toHaveAttribute('aria-posinset', '1')
    // «Notes», 14 area folders, README.md, src.
    expect(smart).toHaveAttribute('aria-setsize', '17')
    const note = rows.find((r) => key(r)?.startsWith('n:'))!
    expect(note).toHaveAttribute('aria-level', '2')
    expect(note).toHaveAttribute('aria-setsize', String(N + 1))
    expect(note).toHaveAttribute('aria-posinset', '1')
    expect(within(t).queryByText(/more: use ⌘P/)).toBeNull()
  })

  it('the keyboard as before: End and Home, arrows past the window, left to the parent, type-ahead', async () => {
    start({ folders: true })
    const t = await tree()
    const smart = within(t).getAllByRole('treeitem').find((r) => key(r) === SMART)!
    act(() => smart.focus())
    fireEvent.keyDown(t, { key: 'ArrowRight' })
    await waitFor(() => expect(smart).toHaveAttribute('aria-expanded', 'true'))
    // End: the tree's last row (folders first, then files), rendered though far outside the window.
    fireEvent.keyDown(t, { key: 'End' })
    await waitFor(() => expect(key(document.activeElement)).toBe('f:README.md'))
    fireEvent.keyDown(t, { key: 'Home' })
    await waitFor(() => expect(key(document.activeElement)).toBe(SMART))
    // 40 rows down: past the rendered window, one row at a time.
    for (let i = 0; i < 40; i++) fireEvent.keyDown(t, { key: 'ArrowDown' })
    await waitFor(() => expect(document.activeElement).toHaveAttribute('aria-posinset', '40'))
    expect(key(document.activeElement)).toMatch(/^n:/)
    expect(items(t).length).toBeLessThan(150)
    // Left: to the parent folder.
    fireEvent.keyDown(t, { key: 'ArrowLeft' })
    await waitFor(() => expect(key(document.activeElement)).toBe(SMART))
    // Type-ahead: «z» finds the next row whose label starts with it (README's title in Notes).
    fireEvent.keyDown(t, { key: 'z' })
    await waitFor(() => expect(document.activeElement).toHaveTextContent('Zulu readme'))
    expect(key(document.activeElement)).toBe('n:README.md')
  })

  it('scrolling the column to the end shows the last note (all 2,000 are reachable)', async () => {
    start({ folders: true })
    const t = await tree()
    const box = t.closest('aside') as HTMLElement
    // The column scrolls: a 500 px viewport, the rows 120 px below its top.
    box.style.overflowY = 'auto'
    let top = 0
    Object.defineProperty(box, 'clientHeight', { configurable: true, value: 500 })
    Object.defineProperty(box, 'scrollTop', { configurable: true, get: () => top, set: (v: number) => void (top = v) })
    const real = Element.prototype.getBoundingClientRect
    vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(function (this: Element) {
      if (this === box) return new DOMRect(0, 0, 260, 500)
      if ((this as HTMLElement).dataset?.testid === 'tree-rows') return new DOMRect(0, 120 - top, 260, 1000)
      return real.call(this)
    })
    fireEvent.click(within(t).getByText('Notes'))
    await waitFor(() => expect(items(t).some((r) => key(r)?.startsWith('n:'))).toBe(true))
    const lastNote = collectNotes(useFiles.getState().trees[P]!.nodes).at(-1)!
    const lastIndex = N + 1 // «Notes» is row 0, then the notes (README's title sorts last)
    act(() => {
      box.scrollTop = 120 + lastIndex * TREE_ROW_PX.compact - 400
      box.dispatchEvent(new Event('scroll'))
    })
    await waitFor(() => expect(items(t).some((r) => key(r) === `n:${lastNote.path}`)).toBe(true))
    expect(items(t).length).toBeLessThan(150)
    // The first note is gone from the DOM (only the window is there).
    expect(items(t).some((r) => key(r) === 'n:area-0/sub-0/topic-0/note-0000.md')).toBe(false)
  })
})

describe('criterion 3: the notes list has no cap', () => {
  it('2,000 notes, a few rows in the DOM, no «N more»; End focuses the last row', async () => {
    start()
    const list = await screen.findByRole('list', { name: L.notesAndFiles })
    await waitFor(() => expect(within(list).getAllByTestId('knowledge-note').length).toBeGreaterThan(0))
    expect(within(list).getAllByTestId('knowledge-note').length).toBeLessThan(150)
    expect(screen.queryByText(/more: use ⌘P/)).toBeNull()
    const first = within(list).getAllByTestId('knowledge-note')[0]
    expect(first).toHaveAttribute('aria-posinset', '1')
    act(() => first.focus())
    fireEvent.keyDown(list, { key: 'End' })
    // The other files come after the notes: the last one is src/main.rs.
    await waitFor(() => expect((document.activeElement as HTMLElement).dataset.path).toBe('src/main.rs'))
    expect(document.activeElement).toHaveAttribute('aria-posinset', String(N + 2))
    fireEvent.keyDown(list, { key: 'ArrowUp' })
    await waitFor(() => expect((document.activeElement as HTMLElement).dataset.path).toBe('README.md'))
    fireEvent.keyDown(list, { key: 'Home' })
    await waitFor(() => expect(document.activeElement).toBe(within(list).getAllByTestId('knowledge-note')[0]))
    // One tab stop.
    expect(within(list).getAllByTestId('knowledge-note').filter((b) => b.tabIndex === 0)).toHaveLength(1)
  })
})

describe('criterion 2 (§1.2): one tree per area', () => {
  it('Folders in the column, the pane on a new tab: one tree, the pane shows recents and the prompt', async () => {
    const be = start({ folders: true, files: { 'a.md': '# Alpha\n', 'notes/b.md': '# Beta\n' } })
    await tree()
    expect(screen.getAllByRole('tree')).toHaveLength(1)
    expect(within(screen.getByTestId('files-browser')).queryByRole('tree')).toBeNull()
    act(() => useFiles.getState().openFile(P, 'a.md'))
    act(() => useFiles.getState().newTab(P))
    await waitFor(() => expect(screen.getByTestId('new-tab-prompt')).toBeInTheDocument())
    expect(screen.getByTestId('recents')).toHaveTextContent('a.md')
    expect(screen.getAllByRole('tree')).toHaveLength(1)
    // Sidebar 2 on Knowledge: the column moves there, still one tree.
    act(() => useApp.setState({ settings: { ...useApp.getState().settings, sidebar2Collapsed: false } }))
    expect(screen.getAllByRole('tree').length).toBeLessThanOrEqual(1)
    expect(be.api.scanFiles).toHaveBeenCalledTimes(1)
  })

  it('a folder crumb shows that folder in the column tree', async () => {
    start({ files: { 'a.md': '# Alpha\n', 'notes/deep/b.md': '# Beta\n' } })
    await screen.findByRole('list', { name: L.notesAndFiles })
    act(() => useFiles.getState().openFile(P, 'notes/deep/b.md'))
    const crumbs = await screen.findByRole('navigation', { name: L.path })
    fireEvent.click(within(crumbs).getByRole('button', { name: 'deep' }))
    expect(useApp.getState().settings.notesView).toBe('folders')
    const t = await tree()
    await waitFor(() => expect(key(document.activeElement)).toBe('d:notes/deep'))
    expect(within(t).getByText('b.md')).toBeInTheDocument()
    // Once per request: the tree mounting again (Notes, then Folders) does not take the focus.
    act(() => (document.activeElement as HTMLElement).blur())
    fireEvent.click(screen.getByRole('radio', { name: /Notes/ }))
    fireEvent.click(screen.getByRole('radio', { name: /Folders/ }))
    await tree()
    await new Promise((r) => setTimeout(r, 20))
    expect(key(document.activeElement)).toBeUndefined()
  })
})

describe('criterion 4 (§1.3): one scan_files in flight per area', () => {
  it('callers together share one scan; a fresh one waits for it and runs once more; stale results are dropped', async () => {
    const boot = makeBoot()
    const be = fakeBackend(boot, [], [], [], [], { 'a.md': '# A\n' })
    useFiles.getState().setApi(be.api)
    let release!: (t: FileTree) => void
    const firstScan = new Promise<FileTree>((r) => (release = r))
    const real = be.api.scanFiles.getMockImplementation()!
    be.api.scanFiles.mockImplementationOnce(() => firstScan)
    const f = useFiles.getState()
    const a = f.loadTree(P)
    const b = f.loadTree(P)
    const c = f.loadTree(P)
    expect(be.api.scanFiles).toHaveBeenCalledTimes(1)
    const fresh1 = f.loadTree(P, true)
    const fresh2 = f.loadTree(P, true)
    expect(fresh1).toBe(fresh2)
    release(await real(P))
    await Promise.all([a, b, c, fresh1])
    expect(be.api.scanFiles).toHaveBeenCalledTimes(2)
    expect(useFiles.getState().trees[P]?.files).toBe(1)
    // Done: the next call scans again.
    await f.loadTree(P)
    expect(be.api.scanFiles).toHaveBeenCalledTimes(3)
  })

  it('opening an area on Knowledge costs one scan (column, pane and counts together)', async () => {
    const be = start({ folders: true })
    await tree()
    await screen.findByTestId('files-count')
    expect(be.api.scanFiles).toHaveBeenCalledTimes(1)
  })
})

describe('criterion 5 (§1.5): the filter', () => {
  it('reruns 120 ms after the last key, once for a burst of keys, and renders only the visible matches', async () => {
    start({ folders: true })
    const t = await tree()
    const input = screen.getByRole('textbox', { name: 'Filter files by name' })
    const notesCount = () => within(t).getAllByRole('treeitem').find((r) => key(r) === SMART)?.textContent ?? ''
    expect(notesCount()).toMatch(/2001$/)
    const before = treeWork.filter
    const startedAt = performance.now()
    fireEvent.change(input, { target: { value: 't' } })
    fireEvent.change(input, { target: { value: 'to' } })
    fireEvent.change(input, { target: { value: 'topic' } })
    // Not yet: the tree is as it was.
    expect(treeWork.filter).toBe(before)
    expect(notesCount()).toMatch(/2001$/)
    await waitFor(() => expect(notesCount()).toMatch(/2000$/))
    expect(performance.now() - startedAt).toBeGreaterThanOrEqual(FILTER_DEBOUNCE_MS - 5)
    expect(treeWork.filter).toBe(before + 1)
    // 2,000 matches, every folder open: still only the window.
    expect(within(t).getAllByRole('treeitem').length).toBeLessThan(150)
    // Escape (in the tree) clears it at once.
    fireEvent.keyDown(t, { key: 'Escape' })
    await waitFor(() => expect(notesCount()).toMatch(/2001$/))
  })

  it('is memoised: the notes list, the tree and a render elsewhere share one sort of the notes', async () => {
    start()
    await screen.findByRole('list', { name: L.notesAndFiles })
    await waitFor(() => expect(screen.getAllByTestId('knowledge-note').length).toBeGreaterThan(0))
    const collected = treeWork.collect
    // The tree over the same nodes, and store changes elsewhere: no new sort.
    fireEvent.click(screen.getByRole('radio', { name: /Folders/ }))
    await tree()
    act(() => useFiles.getState().setMode('source'))
    act(() => useFiles.getState().setQuickOpen(true))
    act(() => useFiles.getState().setQuickOpen(false))
    expect(treeWork.collect).toBe(collected)
  })
})

describe('criterion 5 (§1.4): the first screen', () => {
  it('Shell tells Rust once that the first screen is up', async () => {
    const be = start({ files: { 'a.md': '# A\n' } })
    await waitFor(() => expect(be.api.firstScreen).toHaveBeenCalledTimes(1))
    act(() => useWork.getState().setPane(P, 'chat'))
    await new Promise((r) => setTimeout(r, 20))
    expect(be.api.firstScreen).toHaveBeenCalledTimes(1)
  })
})
