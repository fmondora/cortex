// T18c: unified local search, with the fake in-memory backend. Criterion 5: ⇧⌘F and the search field
// in Knowledge open the search; results are grouped by source group with their snippet and the match
// highlighted; filters by source group and area; Return opens the item in a tab at the match (notes in
// the editor, read-only items read-only), ⌘Return in a new tab; the index's progress with Stop/Resume.
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import type { EditorView } from '@codemirror/view'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import { jumpRange, useJump } from '../files/jump'
import { docKey, editorOf, useFiles } from '../state/files'
import { useSearch } from '../state/search'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L, P as PHRASES, T } from '../ui/labels'
import { conversation, emptyState, fakeBackend, makeBoot, makeBot, msg, resetStore, sessionView, THREE } from './helpers'

const P = THREE[0].id
const OTHER = THREE[1].id
const FILES: Record<string, string> = {
  'roadmap.md': '# Roadmap\n\nfirst line\nThe quasar parser comes next.\n',
  'src/main.rs': 'fn main() { /* quasar */ }\n',
  'notes/plain.md': '# Plain\n\nNothing here.\n',
}
const CHAT = conversation('C0000000-0000-4000-8000-000000000001', P, [msg('M1', 'user', 'How is the quasar parser built?'), msg('M2', 'assistant', 'With a small lexer.')])
const CHAT_OTHER = conversation('C0000000-0000-4000-8000-000000000002', OTHER, [msg('M3', 'user', 'quasar elsewhere')])
const SESSION = sessionView('S0000000-0000-4000-8000-000000000001', P, { title: 'Refactor', agent: { provider: 'claude', providerName: 'Claude Code', prompt: 'Refactor the quasar parser', logPath: '/tmp/l.log', turns: [{ prompt: 'Refactor the quasar parser', isFollowUp: false, exitCode: 0 }], exitCode: 0 } })
const BOT_ON = makeBot(1, { name: 'Reviewer', enabledProjects: [P] })
const BOT_OFF = makeBot(2, { name: 'Elsewhere', enabledProjects: [OTHER] })

function start() {
  const boot = makeBoot({ state: { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: 'files', sidebarTab: 'chat' } } } })
  const be = fakeBackend(boot, [CHAT, CHAT_OTHER], [SESSION], [], [], FILES, [BOT_ON, BOT_OFF])
  be.knowledge.files.set(`${BOT_ON.config.id.toUpperCase()}:MEMORY.md`, '# Memory of Reviewer\n\n- The quasar build uses npm.\n')
  be.knowledge.files.set(`${BOT_OFF.config.id.toUpperCase()}:MEMORY.md`, '# Memory\n\n- quasar in the other area.\n')
  be.knowledge.status = { state: 'ready', done: 9, total: 9, items: 9, inMemory: false }
  act(() => useApp.getState().init(boot, be.api))
  act(() => useFiles.getState().setApi(be.api))
  act(() => useWork.getState().setPane(P, 'files'))
  render(<Shell />)
  return be
}

const shortcut = () => fireEvent.keyDown(window, { key: 'f', code: 'KeyF', metaKey: true, shiftKey: true })
const panel = () => screen.getByTestId('knowledge-search')
const input = () => within(panel()).getByRole('combobox', { name: L.searchKnowledge })
const hits = () => within(panel()).queryAllByTestId('search-hit')
const groups = () => within(panel()).queryAllByTestId('search-group').map((g) => g.getAttribute('data-group'))

async function search(text: string) {
  fireEvent.change(input(), { target: { value: text } })
  await waitFor(() => expect(useSearch.getState().pending).toBe(false))
}

beforeEach(() => resetStore())

describe('criterion 5: the search UI groups and opens results', () => {
  it('⇧⌘F opens the search on the selected area; results are grouped by source with highlighted matches', async () => {
    const be = start()
    shortcut()
    expect(panel()).toBeInTheDocument()
    expect(within(panel()).getByRole('combobox', { name: L.searchArea })).toHaveValue(P)
    expect(within(panel()).getByText(PHRASES.searchTypeToStart)).toBeInTheDocument()
    await search('quasar')
    await waitFor(() => expect(hits().length).toBe(5))
    // Debounced: one query for the whole word, scoped to the area.
    expect(be.api.searchKnowledge).toHaveBeenCalledTimes(1)
    expect(be.knowledge.searches[0]).toEqual({ query: 'quasar', areas: [P] })
    expect(groups()).toEqual(['notes', 'memories', 'history'])
    const counts = within(panel()).getAllByTestId('search-group-count').map((c) => c.textContent)
    expect(counts).toEqual(['2', '1', '2'])
    expect(hits().map((h) => h.getAttribute('data-kind'))).toEqual(['note', 'file', 'memory', 'chat', 'session'])
    // Nothing from the other area, every row with its highlighted match.
    expect(hits().every((h) => h.getAttribute('data-area') === P)).toBe(true)
    for (const h of hits()) expect(within(h).getByTestId('search-snippet').querySelector('mark')?.textContent?.toLowerCase()).toBe('quasar')
    expect(within(panel()).getByTestId('index-status')).toHaveTextContent(T.indexReady(9))
  })

  it('filters by source group and by area', async () => {
    const be = start()
    shortcut()
    await search('quasar')
    await waitFor(() => expect(hits().length).toBe(5))
    fireEvent.click(within(panel()).getByRole('radio', { name: L.botMemories }))
    await waitFor(() => expect(hits().map((h) => h.getAttribute('data-kind'))).toEqual(['memory']))
    expect(be.knowledge.searches.at(-1)).toEqual({ query: 'quasar', areas: [P], groups: ['memories'] })
    fireEvent.change(within(panel()).getByRole('combobox', { name: L.searchArea }), { target: { value: 'all' } })
    await waitFor(() => expect(hits().length).toBe(2))
    expect(be.knowledge.searches.at(-1)).toEqual({ query: 'quasar', groups: ['memories'] })
    expect(new Set(hits().map((h) => h.getAttribute('data-area')))).toEqual(new Set([P, OTHER]))
    // With every area, each row says which one.
    const otherRow = hits().find((h) => h.getAttribute('data-area') === OTHER)!
    expect(within(otherRow).getByText(THREE[1].name)).toBeInTheDocument()
    fireEvent.click(within(panel()).getByRole('radio', { name: L.allSources }))
    await waitFor(() => expect(hits().length).toBe(7))
  })

  it('Return opens a note in a tab with the cursor on the match', async () => {
    start()
    shortcut()
    await search('quasar')
    await waitFor(() => expect(hits().length).toBe(5))
    fireEvent.keyDown(input(), { key: 'Enter' })
    expect(screen.queryByTestId('knowledge-search')).toBeNull()
    await waitFor(() => expect(screen.getByTestId('note-editor')).toHaveAttribute('data-path', 'roadmap.md'))
    expect(useFiles.getState().tabs[P].items.map((t) => t.path)).toEqual(['roadmap.md'])
    const view = editorOf(docKey(P, 'roadmap.md'))?.view as EditorView
    await waitFor(() => expect(view.state.sliceDoc(view.state.selection.main.from, view.state.selection.main.to)).toBe('quasar'))
    expect(view.state.doc.lineAt(view.state.selection.main.from).number).toBe(4)
    expect(useJump.getState().targets).toEqual({})
  })

  it('a chat opens read-only in a tab, at its match; ⌘Return opens in a new tab', async () => {
    const be = start()
    shortcut()
    await search('quasar')
    await waitFor(() => expect(hits().length).toBe(5))
    // ↓ to the chat (the fourth result).
    for (let i = 0; i < 3; i++) fireEvent.keyDown(input(), { key: 'ArrowDown' })
    expect(hits()[3]).toHaveAttribute('aria-selected', 'true')
    fireEvent.keyDown(input(), { key: 'Enter' })
    const view = await screen.findByTestId('item-view')
    expect(view).toHaveAttribute('data-ref', `chat:${CHAT.id}`)
    expect(within(view).getByTestId('read-only-badge')).toBeInTheDocument()
    await waitFor(() => expect(within(view).getByTestId('item-text')).toHaveAttribute('data-jumped', 'true'))
    expect(window.getSelection()?.toString()).toBe('quasar')
    // The session in a new tab: the chat's tab stays.
    shortcut()
    await waitFor(() => expect(hits().length).toBe(5))
    fireEvent.click(hits()[4], { metaKey: true })
    await waitFor(() => expect(screen.getByTestId('item-view')).toHaveAttribute('data-ref', `session:${SESSION.session.id}`))
    expect(useFiles.getState().tabs[P].items.map((t) => t.item?.kind)).toEqual(['chat', 'session'])
    // Nothing was written.
    expect(be.api.writeNote).not.toHaveBeenCalled()
  })

  it('the search field in Knowledge opens the search with what was typed', async () => {
    const be = start()
    const field = await screen.findByTestId('knowledge-search-field')
    fireEvent.change(field, { target: { value: 'q' } })
    expect(panel()).toBeInTheDocument()
    expect(input()).toHaveValue('q')
    expect(field).toHaveValue('')
    await waitFor(() => expect(be.api.searchKnowledge).toHaveBeenCalled())
    // Escape closes; nothing found says so.
    await search('zzzz-nothing')
    await waitFor(() => expect(within(panel()).getByText(T.noSearchHits('zzzz-nothing'))).toBeInTheDocument())
    fireEvent.keyDown(input(), { key: 'Escape' })
    expect(screen.queryByTestId('knowledge-search')).toBeNull()
  })

  it('shows the index progress, with Stop and Resume, and the in-memory notice', async () => {
    const be = start()
    be.knowledge.status = { state: 'indexing', done: 3, total: 9, items: 3, inMemory: false }
    shortcut()
    await waitFor(() => expect(within(panel()).getByTestId('index-status')).toHaveTextContent(T.indexing(3, 9)))
    fireEvent.click(within(panel()).getByRole('button', { name: L.stopIndexing }))
    await waitFor(() => expect(within(panel()).getByTestId('index-status')).toHaveTextContent(PHRASES.indexCancelled))
    expect(be.api.cancelKnowledgeIndex).toHaveBeenCalledTimes(1)
    fireEvent.click(within(panel()).getByRole('button', { name: L.resumeIndexing }))
    await waitFor(() => expect(be.api.resumeKnowledgeIndex).toHaveBeenCalledTimes(1))
    // The progress event from Rust.
    act(() => useSearch.getState().setStatus({ state: 'ready', done: 9, total: 9, items: 9, inMemory: true, message: 'The data folder is read-only: the search index is kept in memory and nothing is written.' }))
    expect(within(panel()).getByTestId('index-status')).toHaveTextContent(T.indexReady(9))
    expect(within(panel()).getByTestId('index-in-memory')).toHaveTextContent(/kept in memory/)
  })
})

describe('the jump to the match', () => {
  it('finds the term on its line, else the first one, else the line start', () => {
    const text = 'a\nquasar one\nthe Quasar two\n'
    expect(jumpRange(text, { line: 3, term: 'quasar' })).toEqual({ from: 17, to: 23 })
    expect(jumpRange(text, { term: 'QUASAR' })).toEqual({ from: 2, to: 8 })
    expect(jumpRange(text, { line: 2 })).toEqual({ from: 2, to: 2 })
    expect(jumpRange(text, { line: 99, term: 'two' })).toEqual({ from: 24, to: 27 })
    expect(jumpRange(text, { term: 'none' })).toBeNull()
  })
})
