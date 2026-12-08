// T18a: the Knowledge section replacing Files, with the fake in-memory backend. Criteria 1 («Files»
// gone, four source groups per area), 2 (Notes & files as before, the Notes | Folders toggle
// remembered), 3 (memories, chats and Sessions open read-only in tabs, no write call possible),
// 4 (MCP servers listed from the area's files, Test connection only on request), plus a bot's own
// Knowledge tab (its folder and its memories) and the tab model (kinds, item tabs not saved).
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import * as tabs from '../files/tabs'
import type { AgenticMap, McpServer } from '../ipc/types'
import { useFiles } from '../state/files'
import { useResume } from '../state/resume'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L, P as PHRASES } from '../ui/labels'
import { conversation, emptyMap, emptyState, fakeBackend, makeBoot, makeBot, msg, resetStore, sessionView, THREE } from './helpers'

const P = THREE[0].id
const OTHER = THREE[1].id
const FILES: Record<string, string> = {
  'a.md': '# Alpha note\n\nFirst.\n',
  'notes/b.md': '# Beta note\n\nSecond.\n',
  'src/main.rs': 'fn main() {}\n',
}
const MCP: McpServer = { id: '.mcp.json#fake', name: 'fake', path: '.mcp.json', platforms: ['claude'], transport: 'stdio', command: '/usr/bin/python3 -I /tmp/fake-mcp.py', envKeys: ['TOKEN'], plugin: null }
const CHAT = conversation('C0000000-0000-4000-8000-000000000001', P, [msg('M1', 'user', 'How is the parser built?'), msg('M2', 'assistant', 'With a small lexer.')])
const SESSION = sessionView('S0000000-0000-4000-8000-000000000001', P, { title: 'Refactor the parser', agent: { provider: 'claude', providerName: 'Claude Code', prompt: 'Refactor the parser', logPath: '/tmp/l.log', turns: [{ prompt: 'Refactor the parser', isFollowUp: false, exitCode: 0 }], exitCode: 0 } })
const BOT_ON = makeBot(1, { name: 'Reviewer', enabledProjects: [P] })
const BOT_OFF = makeBot(2, { name: 'Elsewhere', enabledProjects: [OTHER] })

function start(opts: { files?: Record<string, string>; sidebarTab?: 'chat' | 'files' } = {}) {
  const boot = makeBoot({ state: { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: 'files', sidebarTab: opts.sidebarTab ?? 'chat' } } } })
  const be = fakeBackend(boot, [CHAT], [SESSION], [], [], opts.files ?? FILES, [BOT_ON, BOT_OFF])
  const map: AgenticMap = { ...emptyMap(P), mcp: [MCP] }
  be.agentic.maps.set(P, map)
  be.knowledge.files.set(`${BOT_ON.config.id}:istruzioni/checklist.md`, '# Checklist\n\n1. Read the diff.\n')
  act(() => useApp.getState().init(boot, be.api))
  act(() => useFiles.getState().setApi(be.api))
  act(() => useWork.getState().setPane(P, 'files'))
  render(<Shell />)
  return be
}

const group = (id: string) => screen.getByTestId('knowledge-sources').querySelector(`[data-testid="source-group"][data-group="${id}"]`) as HTMLElement
const count = (id: string) => within(group(id)).getByTestId('group-count').textContent
const activeTab = () => within(screen.getByRole('tablist', { name: L.openNotes })).getAllByRole('tab').find((t) => t.getAttribute('aria-selected') === 'true')!
const writes = (be: ReturnType<typeof fakeBackend>) => [be.api.writeNote, be.api.createNote, be.api.renamePath, be.api.writeBotMemory, be.api.writeBotRaw, be.api.writeAgent].reduce((n, f) => n + f.mock.calls.length, 0)

beforeEach(() => resetStore())

describe('criterion 1: «Files» is gone, Knowledge shows four source groups', () => {
  it('pane and sidebar say Knowledge, never Files', async () => {
    start()
    const pane = within(screen.getByRole('tablist', { name: L.projectPane }))
    expect(pane.getByRole('tab', { name: 'Knowledge' })).toHaveAttribute('aria-selected', 'true')
    // T21c: sidebar 2 has no tabs; beside the Knowledge pane it shows the source groups.
    expect(screen.getByTestId('sidebar2-content')).toHaveAttribute('data-section', 'files')
    expect(screen.queryByRole('tab', { name: 'Files' })).toBeNull()
    await waitFor(() => expect(screen.getByTestId('knowledge-sources')).toBeInTheDocument())
  })

  it('the four groups with their counts, for the area', async () => {
    start()
    await waitFor(() => expect(count('history')).toBe('2'))
    const groups = [...screen.getByTestId('knowledge-sources').querySelectorAll('[data-testid="source-group"]')].map((g) => g.getAttribute('aria-label'))
    expect(groups).toEqual([L.notesAndFiles, L.mcpServers, L.botMemories, L.history])
    await waitFor(() => expect(count('notes')).toBe('3'))
    expect(count('mcp')).toBe('1')
    // Only the bot enabled in this area: SOUL, MEMORY and its instruction file.
    expect(count('memories')).toBe('3')
    expect(within(group('memories')).queryByText(/Elsewhere/)).toBeNull()
    // The history: the chat and the Session.
    expect(within(group('history')).getByText('How is the parser built?')).toBeInTheDocument()
    expect(within(group('history')).getByText('Refactor the parser')).toBeInTheDocument()
  })

  it('each group folds and unfolds', async () => {
    start()
    await waitFor(() => expect(count('mcp')).toBe('1'))
    const header = within(group('mcp')).getByRole('button', { expanded: true })
    fireEvent.click(header)
    expect(within(group('mcp')).queryByText('fake')).toBeNull()
    expect(count('mcp')).toBe('1')
    fireEvent.click(within(group('mcp')).getByRole('button', { expanded: false }))
    expect(within(group('mcp')).getByText('fake')).toBeInTheDocument()
  })

  it('another area has its own sources', async () => {
    const be = start()
    act(() => useApp.getState().select({ kind: 'project', id: OTHER }))
    act(() => useWork.getState().setPane(OTHER, 'files'))
    await waitFor(() => expect(be.api.knowledgeSources).toHaveBeenCalledWith(OTHER))
    await waitFor(() => expect(within(group('memories')).getByText('Elsewhere')).toBeInTheDocument())
    expect(count('history')).toBe('0')
    expect(screen.getByText(PHRASES.noHistory)).toBeInTheDocument()
  })

  it('with sidebar 2 on Knowledge the groups show there, once', async () => {
    start({ sidebarTab: 'files' })
    await waitFor(() => expect(screen.getAllByTestId('knowledge-sources')).toHaveLength(1))
    expect(within(screen.getByTestId('sidebar2')).getByTestId('knowledge-sources')).toBeInTheDocument()
    // The sidebar keeps Quick open and New note.
    expect(within(screen.getByTestId('sidebar2')).getByRole('button', { name: /New note/ })).toBeInTheDocument()
    // T21c: the saved tab no longer moves them; closing sidebar 2 (⌘B) does: the pane shows them.
    act(() => useResume.getState().setSidebarTab(P, 'chat'))
    expect(within(screen.getByTestId('sidebar2')).getByTestId('knowledge-sources')).toBeInTheDocument()
    act(() => useApp.getState().toggleSidebar2())
    await waitFor(() => expect(within(screen.getByRole('main')).getByTestId('knowledge-sources')).toBeInTheDocument())
    expect(screen.getAllByTestId('knowledge-sources')).toHaveLength(1)
  })
})

describe('criterion 2: Notes & files as before, folder tree as an option', () => {
  it('notes by title, then the other files; a click opens the note in a tab', async () => {
    start()
    await waitFor(() => expect(within(group('notes')).getAllByTestId('knowledge-note')).toHaveLength(3))
    const rows = within(group('notes')).getAllByTestId('knowledge-note').map((r) => r.textContent)
    expect(rows).toEqual(['Alpha note', 'Beta note', 'src/main.rs'])
    expect(within(group('notes')).getByText(L.otherFiles)).toBeInTheDocument()
    fireEvent.click(within(group('notes')).getByText('Beta note'))
    await waitFor(() => expect(useFiles.getState().open[P]).toBe('notes/b.md'))
    expect(await screen.findByTestId('note-editor')).toBeInTheDocument()
    expect(tabs.tabKind(useFiles.getState().tabs[P].items[0])).toBe('note')
  })

  it('Notes | Folders is stored in the notesView setting and remembered', async () => {
    const be = start()
    await waitFor(() => expect(within(group('notes')).getAllByTestId('knowledge-note').length).toBeGreaterThan(0))
    expect(within(group('notes')).queryByRole('tree')).toBeNull()
    const toggle = within(group('notes')).getByRole('radiogroup', { name: L.notesLayout })
    expect(within(toggle).getByRole('radio', { name: /Notes/ })).toHaveAttribute('aria-checked', 'true')
    fireEvent.click(within(toggle).getByRole('radio', { name: /Folders/ }))
    expect(useApp.getState().settings.notesView).toBe('folders')
    expect(be.api.setSettings).toHaveBeenCalledWith({ notesView: 'folders' })
    expect(within(group('notes')).getByRole('tree', { name: /Notes and files of/ })).toBeInTheDocument()
    // Another area, and back: the choice stays (it is the app setting).
    act(() => useApp.getState().select({ kind: 'project', id: OTHER }))
    act(() => useApp.getState().select({ kind: 'project', id: P }))
    await waitFor(() => expect(within(group('notes')).getByRole('tree', { name: /Notes and files of/ })).toBeInTheDocument())
    expect(within(within(group('notes')).getByRole('radiogroup')).getByRole('radio', { name: /Folders/ })).toHaveAttribute('aria-checked', 'true')
  })
})

describe('criterion 3: memories, chats and Sessions open read-only', () => {
  it('a memory, a chat and a Session in three tabs, each read-only, no write call', async () => {
    const be = start()
    await waitFor(() => expect(count('memories')).toBe('3'))
    const before = writes(be)

    fireEvent.click(within(group('memories')).getByText(/^SOUL\.md/))
    const soul = await screen.findByTestId('item-view')
    expect(soul).toHaveAttribute('data-kind', 'memory')
    expect(within(soul).getByTestId('read-only-badge')).toHaveTextContent(L.readOnly)
    await waitFor(() => expect(within(soul).getByTestId('item-text')).toHaveTextContent("The bot's soul."))
    expect(activeTab()).toHaveAttribute('data-kind', 'memory')

    fireEvent.click(within(group('history')).getByText('How is the parser built?'), { metaKey: true })
    await waitFor(() => expect(screen.getByTestId('item-view')).toHaveAttribute('data-kind', 'chat'))
    await waitFor(() => expect(screen.getByTestId('item-text')).toHaveTextContent('With a small lexer.'))
    expect(screen.getByRole('button', { name: L.openTheChat })).toBeInTheDocument()

    fireEvent.click(within(group('history')).getByText('Refactor the parser'), { metaKey: true })
    await waitFor(() => expect(screen.getByTestId('item-view')).toHaveAttribute('data-kind', 'session'))
    await waitFor(() => expect(screen.getByTestId('item-text')).toHaveTextContent('Status: waiting'))

    // Three tabs, each with its kind; nothing to edit anywhere.
    const strip = useFiles.getState().tabs[P]
    expect(strip.items.map((t) => tabs.tabKind(t))).toEqual(['memory', 'chat', 'session'])
    expect(screen.queryByTestId('note-editor')).toBeNull()
    expect(screen.getByTestId('item-view').querySelector('[contenteditable="true"], textarea, input')).toBeNull()
    expect(writes(be)).toBe(before)
    expect(be.knowledge.reads).toEqual([`memory:${BOT_ON.config.id}:SOUL.md`, `chat:${CHAT.id}`, `session:${SESSION.session.id}`])

    // Switching back to the memory tab: still read-only, read once.
    fireEvent.click(within(screen.getByRole('tablist', { name: L.openNotes })).getAllByRole('tab')[0])
    expect(await screen.findByTestId('read-only-badge')).toBeInTheDocument()
    expect(be.knowledge.reads).toHaveLength(3)
    expect(writes(be)).toBe(before)
  })

  it('«Open the chat» and «Open the session» lead to the live chat and Session', async () => {
    start()
    await waitFor(() => expect(count('history')).toBe('2'))
    fireEvent.click(within(group('history')).getByText('Refactor the parser'))
    fireEvent.click(await screen.findByRole('button', { name: L.openTheSession }))
    expect(useWork.getState().pane[P]).toBe('session')
    expect(useWork.getState().currentSession[P]).toBe(SESSION.session.id)
    act(() => useWork.getState().setPane(P, 'files'))
    fireEvent.click(within(group('history')).getByText('How is the parser built?'))
    fireEvent.click(await screen.findByRole('button', { name: L.openTheChat }))
    expect(useWork.getState().pane[P]).toBe('chat')
  })

  it('item tabs are not saved in the window state (dropped on restore); notes are', async () => {
    start()
    await waitFor(() => expect(count('memories')).toBe('3'))
    act(() => useFiles.getState().openFile(P, 'a.md'))
    fireEvent.click(within(group('memories')).getByText(/^MEMORY\.md/), { metaKey: true })
    await screen.findByTestId('item-view')
    const saved = tabs.toSaved(useFiles.getState().tabs[P])
    expect(saved).toEqual({ items: [{ path: 'a.md', pinned: false }], active: 0 })
  })
})

describe('criterion 4: MCP servers from the area files, tested only on request', () => {
  it('listed «not probed»; Test connection asks first, then probes once', async () => {
    const be = start()
    await waitFor(() => expect(within(group('mcp')).getByText('fake')).toBeInTheDocument())
    expect(within(group('mcp')).getByText(/stdio · not probed/)).toBeInTheDocument()
    fireEvent.click(within(group('mcp')).getByText('fake'))
    const view = await screen.findByTestId('item-view')
    expect(view).toHaveAttribute('data-kind', 'mcp')
    expect(within(view).getByText('.mcp.json')).toBeInTheDocument()
    expect(within(view).getByTestId('mcp-status')).toHaveTextContent(PHRASES.notProbed)
    expect(within(view).getByTestId('read-only-badge')).toBeInTheDocument()
    expect(be.api.probeMcp).not.toHaveBeenCalled()
    fireEvent.click(within(view).getByRole('button', { name: new RegExp(L.testConnection) }))
    // The confirmation: nothing started yet.
    expect(be.api.probeMcp).not.toHaveBeenCalled()
    fireEvent.click(within(view).getByRole('button', { name: 'Start and test' }))
    await waitFor(() => expect(be.api.probeMcp).toHaveBeenCalledTimes(1))
    expect(be.api.probeMcp).toHaveBeenCalledWith(P, MCP.id)
    await waitFor(() => expect(within(view).getByTestId('mcp-status')).toHaveTextContent('connected'))
    expect(within(group('mcp')).getByText(/stdio · connected/)).toBeInTheDocument()
  })
})

describe('a bot’s Knowledge tab: its folder and its memories', () => {
  it('two groups, the bot’s own memories, read-only', async () => {
    const be = start()
    act(() => useApp.getState().select({ kind: 'bot', id: BOT_OFF.config.id }))
    const place = `bot:${BOT_OFF.config.id}`
    act(() => useWork.getState().setPane(place, 'files'))
    await waitFor(() => expect(be.api.knowledgeSources).toHaveBeenCalledWith(place))
    await waitFor(() => expect(count('memories')).toBe('2'))
    const groups = [...screen.getByTestId('knowledge-sources').querySelectorAll('[data-testid="source-group"]')].map((g) => g.getAttribute('data-group'))
    expect(groups).toEqual(['notes', 'memories'])
    fireEvent.click(within(group('memories')).getByText(/^MEMORY\.md/))
    expect(await screen.findByTestId('read-only-badge')).toBeInTheDocument()
    await waitFor(() => expect(screen.getByTestId('item-text')).toHaveTextContent('Memory of Elsewhere'))
  })
})

describe('the tab model (pure)', () => {
  const ids = () => {
    let n = 1
    return () => n++
  }
  const o = (next = ids()) => ({ unsaved: () => false, nextId: next })
  const item: tabs.TabItem = { kind: 'chat', ref: 'chat:C1', title: 'A chat' }

  it('one tab per item; an item replaces a clean note and back', () => {
    const next = ids()
    let s = tabs.placePath(tabs.EMPTY_STRIP, 'a.md', o(next))
    s = tabs.placeItem(s, item, o(next))
    expect(s.items).toEqual([{ id: 1, path: null, pinned: false, item }])
    expect(tabs.placeItem(s, item, { ...o(next), newTab: true })).toEqual(s)
    s = tabs.placePath(s, 'b.md', o(next))
    expect(s.items).toEqual([{ id: 1, path: 'b.md', pinned: false }])
    expect(tabs.tabKind(s.items[0])).toBe('note')
    expect(tabs.tabKind({ path: 'x.rs', item: null })).toBe('file')
    expect(tabs.tabKind({ path: null, item: { kind: 'mcp', ref: 'mcp:x', title: 'x' } })).toBe('mcp')
    expect(tabs.isEmptyTab({ id: 9, path: null, pinned: false, item })).toBe(false)
  })

  it('a note with unsaved changes is not replaced by an item', () => {
    const s = tabs.placePath(tabs.EMPTY_STRIP, 'a.md', o())
    const t = tabs.placeItem(s, item, { unsaved: (p) => p === 'a.md', nextId: () => 7 })
    expect(t.items.map((x) => tabs.tabKind(x))).toEqual(['note', 'chat'])
    expect(t.active).toBe(1)
  })
})
