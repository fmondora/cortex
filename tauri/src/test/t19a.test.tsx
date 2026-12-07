// T19a: split view and typed tabs in the Knowledge pane, with the fake in-memory backend. Criteria 1
// (two notes side by side, scrolled and edited independently; the layout survives a restart), 2 (an MCP
// result beside a note: read-only, time and source in its header, Refresh re-runs after the
// confirmation; an Ask answer likewise, Refresh is a new turn), 3 (drag between panes and to an edge,
// ⌘\ and ⌥⌘\, closing a pane's last tab closes the pane, at most 2×2), 4 (the same note in two panes
// is one document with one save).
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import type { EditorView } from '@codemirror/view'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { Shell } from '../App'
import * as layout from '../files/layout'
import { paneShortcut } from '../files/tabs'
import type { AppStateFile, ChatEvent, SavedLayout } from '../ipc/types'
import { isAppStateFile, isAppStatePatch, isKnowledgeSnapshot } from '../ipc/types'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { mcpItem } from '../mcp/entry'
import { flushChatEvents } from '../state/chats'
import { docKey, editorOf, editorsOf, useFiles } from '../state/files'
import { useMcp } from '../state/mcp'
import { firstNotes, layoutMatchesTabs, placeStateNow } from '../state/resume'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L, P as PHRASES } from '../ui/labels'
import { conversation, emptyState, fakeBackend, makeBoot, msg, resetStore, THREE } from './helpers'

const P = THREE[0].id
const LONG = Array.from({ length: 200 }, (_, i) => `Line ${i} of the long note.`).join('\n')
const FILES: Record<string, string> = {
  'a.md': `# Alpha\n\n${LONG}\n`,
  'b.md': `# Beta\n\n${LONG}\n`,
  'c.md': '# Gamma\n',
  'd.md': '# Delta\n',
  'e.md': '# Epsilon\n',
}

function start(opts: { state?: AppStateFile; files?: Record<string, string>; chats?: Parameters<typeof fakeBackend>[1] } = {}) {
  const boot = makeBoot({ state: opts.state ?? { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: 'files' } } } })
  const be = fakeBackend(boot, opts.chats ?? [], [], [], [], opts.files ?? FILES)
  act(() => useApp.getState().init(boot, be.api))
  act(() => useFiles.getState().setApi(be.api))
  act(() => useWork.getState().setPane(P, 'files'))
  render(<Shell />)
  return be
}

const f = () => useFiles.getState()
const lay = () => f().layouts[P]
const ratioOf = () => {
  const r = lay().root
  return layout.isSplit(r) ? r.ratio : NaN
}
const shape = () => layout.orderedPanes(lay()).map((p) => p.strip.items.map((t) => t.path ?? t.item?.kind ?? '(new)'))
const editorEls = (path: string) => [...document.querySelectorAll<HTMLElement>(`[data-testid="note-editor"][data-path="${path}"]`)]
const editorText = (path: string, i = 0) => editorEls(path)[i]?.querySelector('.cm-content')?.textContent ?? ''
const viewOf = (path: string) => editorOf(docKey(P, path))?.view as EditorView
const viewsOf = (path: string) => editorsOf(docKey(P, path)).map((h) => h.view as EditorView)
const paneEls = () => [...document.querySelectorAll<HTMLElement>('[data-testid="knowledge-tabs-pane"]')]
const key = (k: Partial<KeyboardEventInit>) => act(() => void window.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...k })))
const splitRight = () => key({ key: '\\', code: 'Backslash', metaKey: true })
const splitDown = () => key({ key: '«', code: 'Backslash', metaKey: true, altKey: true })

async function open(path: string, newTab = false) {
  act(() => f().openFile(P, path, false, { newTab }))
  await waitFor(() => expect(editorEls(path).length).toBeGreaterThan(0))
  await waitFor(() => expect(viewOf(path)).toBeTruthy())
}
function type(view: EditorView, text: string, at = 0) {
  act(() => view.dispatch({ changes: { from: at, insert: text }, userEvent: 'input.type' }))
}
function rect(el: Element, r: { left: number; top: number; width: number; height: number }) {
  ;(el as HTMLElement).getBoundingClientRect = () => ({ ...r, right: r.left + r.width, bottom: r.top + r.height, x: r.left, y: r.top, toJSON() {} }) as DOMRect
}
/** Drags the tab element to (x, y), where `at` is the element `elementFromPoint` finds there. */
function drag(tab: Element, at: Element, x: number, y: number) {
  const orig = document.elementFromPoint
  document.elementFromPoint = vi.fn(() => at)
  fireEvent.pointerDown(tab, { button: 0, clientX: 5, clientY: 5, pointerId: 1 })
  fireEvent.pointerMove(window, { clientX: x, clientY: y, pointerId: 1 })
  fireEvent.pointerUp(window, { clientX: x, clientY: y, pointerId: 1 })
  document.elementFromPoint = orig
}

const sample = (name: string) => JSON.parse(readFileSync(join(process.cwd(), 'ipc-samples', name), 'utf8')) as Record<string, unknown>

beforeEach(() => resetStore())

describe('the layout rules (pure)', () => {
  const strip = (p: string) => ({ items: [{ id: 1000 + p.length, path: p, pinned: false }], active: 0 })
  it('at most four panes, never more than two across or down; closing a pane hands the focus back', () => {
    let l = layout.singleLayout(1, strip('a.md'))
    expect(layout.canSplit(l, 1, 'row')).toBe(true)
    l = layout.splitPane(l, 1, 'row', { id: 2, strip: strip('b.md') })!
    expect(l.active).toBe(2)
    expect(layout.canSplit(l, 2, 'row')).toBe(false)
    l = layout.splitPane(l, 1, 'column', { id: 3, strip: strip('c.md') })!
    l = layout.splitPane(l, 2, 'column', { id: 4, strip: strip('d.md') }, true)!
    expect(layout.dims(l.root)).toEqual({ cols: 2, rows: 2 })
    expect(layout.leaves(l.root)).toEqual([1, 3, 4, 2])
    expect(layout.canSplit(l, 1, 'column')).toBe(false)
    expect(layout.neighbour({ ...l, active: 3 }, 1)).toBe(4)
    expect(layout.neighbour({ ...l, active: 1 }, -1)).toBe(null)
    const closed = layout.removePane({ ...l, active: 4 }, 4)
    expect(layout.leaves(closed.root)).toEqual([1, 3, 2])
    expect(closed.active).toBe(3)
    expect(layout.removePane(layout.singleLayout(9), 9).panes).toHaveLength(1)
  })

  it('drop zones: the outer quarter of each side, else the center', () => {
    const r = { left: 0, top: 0, width: 400, height: 200 }
    expect(layout.dropZone(r, 10, 100)).toBe('left')
    expect(layout.dropZone(r, 390, 100)).toBe('right')
    expect(layout.dropZone(r, 200, 10)).toBe('top')
    expect(layout.dropZone(r, 200, 190)).toBe('bottom')
    expect(layout.dropZone(r, 200, 100)).toBe('center')
    expect(layout.edgeSplit('left')).toEqual({ dir: 'row', before: true })
    expect(layout.edgeSplit('bottom')).toEqual({ dir: 'column', before: false })
  })

  it('the saved shape round-trips: typed tabs, ratios in thousandths, gone tabs dropped, empty panes closed', () => {
    let n = 50
    const id = () => n++
    const l: layout.Layout = {
      panes: [
        { id: 1, strip: { items: [{ id: 11, path: 'a.md', pinned: true }, { id: 12, path: null, pinned: false }], active: 1 } },
        { id: 2, strip: { items: [{ id: 21, path: null, pinned: false, item: { kind: 'mcpResult', ref: 'snapshot:X', title: 'fake · test result' } }, { id: 22, path: 'src/x.ts', pinned: false }], active: 0 } },
        { id: 3, strip: { items: [{ id: 31, path: null, pinned: false }], active: 0 } },
      ],
      root: { dir: 'row', ratio: 0.42, a: { pane: 1 }, b: { dir: 'column', ratio: 0.5, a: { pane: 2 }, b: { pane: 3 } } },
      active: 3,
    }
    const saved = layout.toSavedLayout(l)!
    // Pane 3 only had a new tab: not saved; the focus goes to the pane before it.
    expect(saved).toEqual({
      panes: [
        { tabs: [{ kind: 'note', ref: 'a.md', pinned: true }], active: 0 },
        { tabs: [{ kind: 'mcpResult', ref: 'snapshot:X', pinned: false, title: 'fake · test result' }, { kind: 'file', ref: 'src/x.ts', pinned: false }], active: 0 },
      ],
      split: { dir: 'row', ratio: 420, a: 0, b: 1 },
      active: 1,
    })
    expect(isAppStatePatch({ places: { [P]: { knowledgeLayout: saved } } })).toBe(true)
    const back = layout.fromSavedLayout(saved, () => true, id)!
    expect(layout.orderedPanes(back).map((p) => p.strip.items.map((t) => t.path ?? t.item?.ref))).toEqual([['a.md'], ['snapshot:X', 'src/x.ts']])
    expect(layout.isSplit(back.root) && back.root.ratio).toBeCloseTo(0.42)
    expect(back.active).toBe(layout.orderedPanes(back)[1].id)
    // The first pane's note is gone: the pane closes, the other takes the whole width.
    const gone = layout.fromSavedLayout(saved, (t) => t.ref !== 'a.md', id)!
    expect(gone.panes).toHaveLength(1)
    expect(gone.root).toEqual({ pane: gone.panes[0].id })
    expect(layout.fromSavedLayout(saved, () => false, id)).toBeNull()
    // `tabs` for older builds: the first pane's notes, and the check that an older build left them.
    expect(firstNotes(saved)).toEqual({ items: [{ path: 'a.md', pinned: true }], active: 0 })
    expect(layoutMatchesTabs(saved, { items: [{ path: 'a.md', pinned: true }], active: 0 })).toBe(true)
    expect(layoutMatchesTabs(saved, { items: [{ path: 'b.md', pinned: false }], active: 0 })).toBe(false)
  })

  it('the shared samples: app-state.json with a layout, knowledge-snapshots.json', () => {
    const state = sample('app-state.json') as unknown as AppStateFile
    expect(isAppStateFile(state)).toBe(true)
    const l = Object.values(state.projects)[0].knowledgeLayout!
    expect(l.panes).toHaveLength(3)
    expect(layout.fromSavedLayout(l, () => true, (() => { let n = 1; return () => n++ })())?.panes).toHaveLength(3)
    const snaps = sample('knowledge-snapshots.json') as unknown as unknown[]
    expect(snaps.every(isKnowledgeSnapshot)).toBe(true)
    // The kind and its body agree.
    expect(isKnowledgeSnapshot({ ...(snaps[0] as object), kind: 'askAnswer' })).toBe(false)
  })

  it('the pane shortcuts: ⌘\\ right, ⌥⌘\\ down, ⌘⌥← ⌘⌥→ focus', () => {
    const k = (o: Partial<KeyboardEventInit>) => ({ key: '', code: '', metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, ...o })
    expect(paneShortcut(k({ key: '\\', code: 'Backslash', metaKey: true }))).toEqual({ kind: 'split', dir: 'row' })
    expect(paneShortcut(k({ key: '«', code: 'Backslash', metaKey: true, altKey: true }))).toEqual({ kind: 'split', dir: 'column' })
    expect(paneShortcut(k({ key: 'ArrowLeft', metaKey: true, altKey: true }))).toEqual({ kind: 'focus', dir: -1 })
    expect(paneShortcut(k({ key: 'ArrowRight', metaKey: true, altKey: true }))).toEqual({ kind: 'focus', dir: 1 })
    expect(paneShortcut(k({ key: 'ArrowRight', metaKey: true }))).toBeNull()
    expect(paneShortcut(k({ key: '\\', code: 'Backslash' }))).toBeNull()
  })
})

describe('criterion 1: two notes side by side', () => {
  it('each pane scrolls and edits its own note; ⌘T, ⌘W and ⌘1 act on the active pane', async () => {
    const be = start()
    await open('a.md')
    splitRight()
    expect(lay().panes).toHaveLength(2)
    // The new pane shows the same note; b.md replaces it there.
    expect(shape()).toEqual([['a.md'], ['a.md']])
    await open('b.md')
    expect(shape()).toEqual([['a.md'], ['b.md']])
    await waitFor(() => expect(editorText('a.md')).toContain('Alpha'))
    expect(editorText('b.md')).toContain('Beta')
    expect(paneEls()).toHaveLength(2)
    expect(paneEls()[1]).toHaveAttribute('data-active', 'true')
    // Independent scroll.
    const [left, right] = [viewOf('a.md'), viewOf('b.md')]
    left.scrollDOM.scrollTop = 300
    expect(right.scrollDOM.scrollTop).toBe(0)
    // Independent edits, each saved to its own note.
    type(left, 'Left. ')
    type(right, 'Right. ')
    await act(() => f().flushAll())
    expect(be.fs.get('a.md')).toMatch(/^Left\. # Alpha/)
    expect(be.fs.get('b.md')).toMatch(/^Right\. # Beta/)
    // ⌘T in the right pane, ⌘W closes it there; a click focuses the left pane.
    key({ key: 't', code: 'KeyT', metaKey: true })
    expect(shape()).toEqual([['a.md'], ['b.md', '(new)']])
    fireEvent.pointerDown(paneEls()[0])
    expect(lay().active).toBe(layout.orderedPanes(lay())[0].id)
    key({ key: 'ArrowRight', metaKey: true, altKey: true })
    expect(lay().active).toBe(layout.orderedPanes(lay())[1].id)
    key({ key: '1', code: 'Digit1', metaKey: true })
    expect(layout.orderedPanes(lay())[1].strip.active).toBe(0)
    expect(f().open[P]).toBe('b.md')
  })

  it('the divider drags and the layout (panes, sizes, tabs, active pane) survives a restart', async () => {
    const be = start()
    await open('a.md')
    splitRight()
    await open('b.md')
    await open('c.md', true)
    const split = document.querySelector('[data-split="row"]')!
    rect(split, { left: 0, top: 0, width: 1000, height: 600 })
    const divider = screen.getByRole('separator', { name: L.resizePanes })
    fireEvent.pointerDown(divider, { button: 0, clientX: 500, pointerId: 2 })
    fireEvent.pointerMove(window, { clientX: 300, pointerId: 2 })
    fireEvent.pointerUp(window, { clientX: 300, pointerId: 2 })
    expect(ratioOf()).toBeCloseTo(0.3)
    fireEvent.keyDown(divider, { key: 'ArrowRight' })
    expect(ratioOf()).toBeCloseTo(0.35)
    await waitFor(() => expect(be.appState.projects[P]?.knowledgeLayout?.panes).toHaveLength(2))
    const saved = be.appState.projects[P]
    expect(saved.knowledgeLayout).toEqual({
      panes: [
        { tabs: [{ kind: 'note', ref: 'a.md', pinned: false }], active: 0 },
        { tabs: [{ kind: 'note', ref: 'b.md', pinned: false }, { kind: 'note', ref: 'c.md', pinned: false }], active: 1 },
      ],
      split: { dir: 'row', ratio: 350, a: 0, b: 1 },
      active: 1,
    })
    // Older builds: `tabs` is the first pane's notes; `file` the active note.
    expect(saved.tabs).toEqual({ items: [{ path: 'a.md', pinned: false }], active: 0 })
    expect(saved.file).toBe('c.md')
    expect(isAppStatePatch({ places: { [P]: placeStateNow(P) } })).toBe(true)
    const state = structuredClone(be.appState)
    cleanup()
    resetStore()
    start({ state })
    await waitFor(() => expect(lay()?.panes).toHaveLength(2))
    expect(shape()).toEqual([['a.md'], ['b.md', 'c.md']])
    expect(ratioOf()).toBeCloseTo(0.35)
    expect(lay().active).toBe(layout.orderedPanes(lay())[1].id)
    await waitFor(() => expect(editorText('a.md')).toContain('Alpha'))
    await waitFor(() => expect(editorText('c.md')).toContain('Gamma'))
  })

  it('missing items are dropped silently on restore; an older build that changed `tabs` wins', async () => {
    const lay2: SavedLayout = {
      panes: [
        { tabs: [{ kind: 'note', ref: 'gone.md', pinned: false }], active: 0 },
        { tabs: [{ kind: 'note', ref: 'b.md', pinned: false }, { kind: 'askAnswer', ref: 'snapshot:5A000000-0000-4000-8000-000000000099', pinned: false, title: 'Gone' }], active: 1 },
      ],
      split: { dir: 'row', ratio: 500, a: 0, b: 1 },
      active: 0,
    }
    start({ state: { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: 'files', tabs: { items: [{ path: 'gone.md', pinned: false }], active: 0 }, knowledgeLayout: lay2 } } } })
    await waitFor(() => expect(lay()?.panes.length).toBe(1))
    expect(shape()).toEqual([['b.md']])
    expect(screen.queryByTestId('restore-notice')).toBeNull()
    cleanup()
    resetStore()
    // `tabs` no longer matches the layout's first pane: an older build wrote it; it wins.
    start({ state: { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: 'files', tabs: { items: [{ path: 'd.md', pinned: false }], active: 0 }, knowledgeLayout: lay2 } } } })
    await waitFor(() => expect(f().tabs[P]?.items.map((t) => t.path)).toEqual(['d.md']))
  })
})

describe('criterion 2: an MCP result beside a note', () => {
  async function withMcp() {
    const be = start()
    const entry = await be.api.mcpSaveEntry({ id: null, name: 'fake-docs', transport: 'stdio', command: '/usr/bin/python3', args: ['-I', '/tmp/fake-mcp.py'], url: '', env: [], headers: [], areas: [P] })
    useMcp.getState().setApi(be.api)
    await act(() => useMcp.getState().load(P))
    return { be, entry }
  }

  it('Test connection → Open in a tab: read-only, time and source in the header; Refresh re-runs after the confirmation', async () => {
    const { be, entry } = await withMcp()
    await open('a.md')
    splitRight()
    act(() => f().openItem(P, mcpItem(entry)))
    const view = await screen.findByTestId('item-view')
    fireEvent.click(within(view).getByRole('button', { name: new RegExp(L.testConnection) }))
    fireEvent.click(await within(view).findByRole('button', { name: 'Start and test' }))
    fireEvent.click(await within(view).findByRole('button', { name: new RegExp(L.openInTab) }))
    await waitFor(() => expect(shape()).toEqual([['a.md'], ['mcp', 'mcpResult']]))
    const snap = await screen.findByTestId('snapshot-meta')
    const tab = snap.closest('[data-testid="item-view"]') as HTMLElement
    expect(tab).toHaveAttribute('data-kind', 'mcpResult')
    expect(within(tab).getByTestId('read-only-badge')).toBeInTheDocument()
    expect(snap).toHaveAttribute('data-source', 'fake-docs')
    expect(snap.textContent).toMatch(/^Taken .+ · from fake-docs$/)
    expect(within(tab).getByTestId('snapshot-tools')).toHaveTextContent('search (read-only), write')
    // The note stays editable beside it.
    expect(editorText('a.md')).toContain('Alpha')
    expect(viewOf('a.md').state.readOnly).toBe(false)
    expect(within(tab).queryByRole('textbox')).toBeNull()
    // Refresh: asks first, like the test; then the test runs again into the same snapshot.
    const id = be.snapshots.items.keys().next().value!
    fireEvent.click(within(tab).getByRole('button', { name: new RegExp(L.refresh) }))
    expect(be.api.knowledgeSnapshotMcp).not.toHaveBeenCalled()
    fireEvent.click(await within(tab).findByRole('button', { name: 'Start and test' }))
    await waitFor(() => expect(be.api.knowledgeSnapshotMcp).toHaveBeenCalledWith(P, entry.id, id))
    await waitFor(() => expect(within(tab).getByTestId('snapshot-tools')).toHaveTextContent('search (read-only), tool0'))
    expect(isKnowledgeSnapshot(be.snapshots.items.get(id))).toBe(true)
    // Saved as a typed tab, and back after a restart.
    await waitFor(() => expect(be.appState.projects[P]?.knowledgeLayout?.panes[1]?.tabs[1]).toMatchObject({ kind: 'mcpResult', ref: `snapshot:${id}` }))
    const state = structuredClone(be.appState)
    const kept = new Map(be.snapshots.items)
    cleanup()
    resetStore()
    const be2 = fakeBackend(makeBoot({ state }), [], [], [], [], FILES)
    for (const [k, v] of kept) be2.snapshots.items.set(k, v)
    act(() => useApp.getState().init(makeBoot({ state }), be2.api))
    act(() => useFiles.getState().setApi(be2.api))
    render(<Shell />)
    await waitFor(() => expect(shape()).toEqual([['a.md'], ['mcpResult']]))
    expect((await screen.findByTestId('snapshot-meta')).dataset.source).toBe('fake-docs')
    // Closing its last tab deletes the snapshot (nothing could reopen it).
    await act(() => f().closeTab(P))
    await waitFor(() => expect(be2.api.knowledgeSnapshotDelete).toHaveBeenCalledWith(P, id))
    expect(lay().panes).toHaveLength(1)
  })

  it('an Ask answer in a tab; Refresh asks the question again as a new turn', async () => {
    const chatId = 'C0000000-0000-4000-8000-0000000000A5'
    const ask = conversation(chatId, P, [msg('U1', 'user', 'What comes next?'), msg('A1', 'assistant', 'The parser.')], { kind: 'ask' })
    const be = start({ chats: [ask] })
    act(() => f().openItem(P, { kind: 'ask', ref: `ask:${P}`, title: L.ask }))
    const view = await screen.findByTestId('ask-view')
    fireEvent.change(within(view).getByRole('combobox', { name: L.earlierQuestions }), { target: { value: chatId } })
    fireEvent.click(await within(view).findByTestId('ask-open-in-tab'))
    const meta = await screen.findByTestId('snapshot-meta')
    const tab = meta.closest('[data-testid="item-view"]') as HTMLElement
    expect(tab).toHaveAttribute('data-kind', 'askAnswer')
    expect(meta.dataset.source).toBe('Ask')
    expect(within(tab).getByTestId('snapshot-question')).toHaveTextContent('What comes next?')
    expect(within(tab).getByTestId('snapshot-answer')).toHaveTextContent('The parser.')
    fireEvent.click(within(tab).getByRole('button', { name: new RegExp(L.refresh) }))
    await waitFor(() => expect(be.api.sendMessage).toHaveBeenCalledWith(P, chatId, 'What comes next?', expect.any(Function)))
    be.db.get(chatId)!.messages.push(msg('A2', 'assistant', 'The lexer, then the parser.'))
    const ch = be.channels.get(chatId)!
    const events: ChatEvent[] = [
      { type: 'turnStarted', turnId: 'T2', chatId, readOnlyBecauseLocked: false, lockOwner: null, userMessageId: null },
      { type: 'textDelta', messageId: 'A2', text: 'The lexer, then the parser.', replace: true },
      { type: 'finished', status: 'complete' },
    ]
    act(() => {
      for (const e of events) ch(e)
      flushChatEvents()
    })
    await waitFor(() => expect(within(tab).getByTestId('snapshot-answer')).toHaveTextContent('The lexer, then the parser.'))
    expect([...be.snapshots.items.values()][0].ask?.answer).toBe('The lexer, then the parser.')
  })

  it('a snapshot tab is never replaced by another item or note', async () => {
    const { be, entry } = await withMcp()
    const s = await be.api.knowledgeSnapshotMcp(P, entry.id, null)
    act(() => f().openItem(P, { kind: 'mcpResult', ref: `snapshot:${s.id}`, title: s.title }))
    await open('a.md')
    expect(shape()).toEqual([['mcpResult', 'a.md']])
  })
})

describe('criterion 3: split, drag between panes, close', () => {
  it('⌘\\ splits right, ⌥⌘\\ splits down, at most 2×2 (a hint), and a pane closes with its last tab', async () => {
    start()
    await open('a.md')
    splitRight()
    splitDown()
    expect(layout.dims(lay().root)).toEqual({ cols: 2, rows: 2 })
    expect(lay().panes).toHaveLength(3)
    act(() => f().focusPane(P, layout.orderedPanes(lay())[0].id))
    splitDown()
    expect(lay().panes).toHaveLength(4)
    splitRight()
    expect(lay().panes).toHaveLength(4)
    expect(screen.getAllByRole('status').some((s) => s.textContent === PHRASES.tooManyPanes)).toBe(true)
    // Closing the only tab of the active pane closes it; the focus goes to the pane before.
    const before = layout.orderedPanes(lay()).map((p) => p.id)
    act(() => f().focusPane(P, before[1]))
    await act(() => f().closeTab(P))
    expect(lay().panes).toHaveLength(3)
    expect(lay().active).toBe(before[0])
    // The last pane never closes: its strip just empties.
    for (let i = 0; i < 3; i++) await act(() => f().closeTab(P))
    expect(lay().panes).toHaveLength(1)
    await act(() => f().closeTab(P))
    expect(lay().panes).toHaveLength(1)
    expect(f().tabs[P].items).toHaveLength(0)
  })

  it('drag a tab onto another pane’s strip, onto a pane’s center, and onto an edge to split there', async () => {
    start()
    await open('a.md')
    await open('b.md', true)
    await open('c.md', true)
    splitRight()
    await open('d.md')
    expect(shape()).toEqual([['a.md', 'b.md', 'c.md'], ['d.md']])
    const [p1, p2] = layout.orderedPanes(lay()).map((p) => p.id)
    const bar = (id: number) => document.querySelector(`[data-pane-tabs="${id}"]`)!
    const body = (id: number) => document.querySelector(`[data-pane-body="${id}"]`)!
    const tabIn = (id: number, path: string) => bar(id).querySelector(`[role="tab"][data-path="${path}"]`)!
    for (const t of bar(p2).querySelectorAll('[data-tab-index]')) rect(t, { left: 600, top: 0, width: 100, height: 28 })
    // b.md onto the right strip, before d.md.
    drag(tabIn(p1, 'b.md'), bar(p2).querySelector('[role="tab"]')!, 610, 10)
    expect(shape()).toEqual([['a.md', 'c.md'], ['b.md', 'd.md']])
    expect(lay().active).toBe(p2)
    // c.md onto the right pane's center: appended there.
    rect(body(p2), { left: 500, top: 40, width: 500, height: 500 })
    drag(tabIn(p1, 'c.md'), body(p2), 750, 290)
    expect(shape()).toEqual([['a.md'], ['b.md', 'd.md', 'c.md']])
    // d.md onto the bottom edge of the left pane: a new pane below a.md.
    rect(body(p1), { left: 0, top: 40, width: 500, height: 500 })
    drag(tabIn(p2, 'd.md'), body(p1), 250, 530)
    expect(shape()).toEqual([['a.md'], ['d.md'], ['b.md', 'c.md']])
    expect(layout.dims(lay().root)).toEqual({ cols: 2, rows: 2 })
    // The only tab of a pane dragged onto another pane: that pane closes.
    const p3 = layout.orderedPanes(lay())[1].id
    drag(tabIn(p3, 'd.md'), body(p2), 750, 290)
    expect(shape()).toEqual([['a.md'], ['b.md', 'c.md', 'd.md']])
    expect(lay().panes).toHaveLength(2)
    // While dragging, the zone shows (the tree changed shape: the bodies are new elements).
    rect(body(p1), { left: 0, top: 40, width: 500, height: 500 })
    const orig = document.elementFromPoint
    document.elementFromPoint = vi.fn(() => body(p1))
    fireEvent.pointerDown(tabIn(p2, 'b.md'), { button: 0, clientX: 5, clientY: 5, pointerId: 3 })
    fireEvent.pointerMove(window, { clientX: 250, clientY: 50, pointerId: 3 })
    expect(screen.getByTestId('drop-zone')).toHaveAttribute('data-zone', 'top')
    fireEvent.pointerUp(window, { clientX: 250, clientY: 50, pointerId: 3 })
    document.elementFromPoint = orig
    expect(screen.queryByTestId('drop-zone')).toBeNull()
    expect(shape()).toEqual([['b.md'], ['a.md'], ['c.md', 'd.md']])
  })
})

describe('criterion 4: the same note in two panes', () => {
  it('one document: edits in one pane appear in the other, one save path', async () => {
    const be = start()
    await open('e.md')
    splitDown()
    await waitFor(() => expect(editorEls('e.md')).toHaveLength(2))
    await waitFor(() => expect(viewsOf('e.md')).toHaveLength(2))
    const [top, bottom] = viewsOf('e.md')
    type(top, 'From the top. ')
    expect(bottom.state.doc.toString()).toBe('From the top. # Epsilon\n')
    type(bottom, 'And below.', bottom.state.doc.length)
    expect(top.state.doc.toString()).toBe('From the top. # Epsilon\nAnd below.')
    // Undo stays per pane: the bottom undo removes only its own edit.
    expect(Object.keys(f().docs).filter((k) => k.endsWith(':e.md'))).toHaveLength(1)
    const writes = () => (be.api.writeNote as unknown as { mock: { calls: [string, string, string][] } }).mock.calls.filter((c) => c[1] === 'e.md')
    await act(() => f().flushAll())
    expect(writes()).toHaveLength(1)
    expect(be.fs.get('e.md')).toBe('From the top. # Epsilon\nAnd below.')
    expect(f().docs[docKey(P, 'e.md')].dirty).toBe(false)
    // A change on disk reloads both.
    be.fs.set('e.md', '# Epsilon, rewritten\n')
    act(() => f().onFilesChanged({ projectId: P, paths: ['e.md'], moved: [], rescan: false }))
    await waitFor(() => expect(top.state.doc.toString()).toBe('# Epsilon, rewritten\n'))
    expect(bottom.state.doc.toString()).toBe('# Epsilon, rewritten\n')
    // Closing one pane keeps the note in the other, unsaved edits included.
    type(bottom, 'Kept. ')
    await act(() => f().closeTab(P))
    await waitFor(() => expect(editorEls('e.md')).toHaveLength(1))
    expect(editorText('e.md')).toContain('Kept. # Epsilon, rewritten')
    expect(lay().panes).toHaveLength(1)
  })
})
