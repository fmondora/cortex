// T21d (I15 B3–B6, B9): MCP, Ask and search usability, with the fake in-memory backend. Each test fails
// without the round's change:
// 1. saving an MCP keeps the note being read (clean or dirty) and opens the entry in a new tab; «Test
//    connection» in the sheet runs on the unsaved values, never shows the secret, Save works after a
//    failed test;
// 2. Ask chats are titled from the first question (header, «Earlier questions», history), the field
//    says «Ask about this area…», older «New chat» Ask chats show their first question;
// 3. a search hit reads title first, the path as secondary text, a plain-text snippet cut on words with
//    the match highlighted;
// 4. user words instead of file and store names (the sweep);
// 5. a missing area is disabled with «Folder not found» (Add MCP, the entry's areas, an agent's scope).
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import type { EditorView } from '@codemirror/view'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import type { ChatEvent, McpScopeView, SearchHit } from '../ipc/types'
import { McpScope } from '../mcp/McpScope'
import { hitLines, plainSnippet, plainSnippetText } from '../files/snippet'
import { DEFAULT_TITLE, flushChatEvents, useChats } from '../state/chats'
import { docKey, editorOf, useFiles } from '../state/files'
import { useMcp } from '../state/mcp'
import { useSearch } from '../state/search'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L, P as PHRASES } from '../ui/labels'
import { conversation, emptyState, fakeBackend, makeBoot, makeBot, msg, resetStore, THREE } from './helpers'

const P = THREE[0].id
const GONE = THREE[2] // the third area: its folder is missing
const SECRET = 'sk-local-T21D-0123456789'
const FILES: Record<string, string> = { 'a.md': '# Alpha\n\nRead me.\n', 'b.md': '# Beta\n\nSecond.\n' }
const BOT = makeBot(1, { name: 'Reviewer', enabledProjects: [P] })

function start(chats = [conversation('C0000000-0000-4000-8000-000000000001', P, [msg('M1', 'user', 'hello')])]) {
  const boot = makeBoot({ state: { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: 'files' } } } })
  const be = fakeBackend(boot, chats, [], [], [], FILES, [BOT])
  be.knowledge.status = { state: 'ready', done: 3, total: 3, items: 3, inMemory: false }
  act(() => useApp.getState().init(boot, be.api))
  act(() => useFiles.getState().setApi(be.api))
  act(() => useMcp.getState().setApi(be.api))
  act(() => useWork.getState().setPane(P, 'files'))
  render(<Shell />)
  return be
}

const f = () => useFiles.getState()
const strip = () => f().tabs[P]
const viewOf = (path: string) => editorOf(docKey(P, path))?.view as EditorView
async function open(path: string, newTab = false) {
  act(() => f().openFile(P, path, false, { newTab }))
  await waitFor(() => expect(viewOf(path)).toBeTruthy())
}
const mcpGroup = () => screen.getByTestId('knowledge-sources').querySelector('[data-testid="source-group"][data-group="mcp"]') as HTMLElement

async function openSheet() {
  await waitFor(() => expect(mcpGroup()).toBeTruthy())
  fireEvent.click(within(mcpGroup()).getByRole('button', { name: L.addMcp }))
  return screen.findByRole('dialog', { name: L.addMcp })
}

function fill(sheet: HTMLElement, command = '/usr/bin/python3') {
  fireEvent.change(within(sheet).getByLabelText(L.name), { target: { value: 'fake-docs' } })
  fireEvent.change(within(sheet).getByLabelText(L.command), { target: { value: command } })
  fireEvent.click(within(sheet).getByRole('button', { name: L.addRow }))
  fireEvent.change(within(sheet).getByLabelText('Variable 1'), { target: { value: 'API_KEY' } })
  fireEvent.click(within(sheet).getByLabelText('Secret 1'))
  fireEvent.change(within(sheet).getByLabelText('Value 1'), { target: { value: SECRET } })
}

async function save(sheet: HTMLElement) {
  fireEvent.click(within(sheet).getByRole('button', { name: L.save }))
  await waitFor(() => expect(screen.queryByRole('dialog', { name: L.addMcp })).toBeNull())
}

/** The DOM without the password field's own value (React mirrors it as an attribute while typing). */
const domOutsideField = () => {
  const c = document.body.cloneNode(true) as HTMLElement
  c.querySelectorAll('input[type="password"]').forEach((i) => i.removeAttribute('value'))
  return c.innerHTML
}

/** Visible text only (tooltips are attributes, not text). */
const visible = () => document.body.textContent ?? ''

beforeEach(() => resetStore())

describe('criterion 1: saving an MCP keeps the note; Test connection before saving', () => {
  it('a clean note being read stays, the entry opens in a new tab next to it', async () => {
    start()
    await open('a.md')
    expect(strip().items.map((t) => t.path)).toEqual(['a.md'])
    const sheet = await openSheet()
    fill(sheet)
    await save(sheet)
    await waitFor(() => expect(strip().items.some((t) => t.item?.kind === 'mcp')).toBe(true))
    const items = strip().items
    expect(items.map((t) => t.path ?? t.item?.kind)).toEqual(['a.md', 'mcp'])
    expect(strip().active).toBe(1)
  })

  it('a dirty note stays too, its text untouched', async () => {
    start()
    await open('a.md')
    await open('b.md', true)
    act(() => viewOf('b.md').dispatch({ changes: { from: 0, insert: 'Mine. ' }, userEvent: 'input.type' }))
    const sheet = await openSheet()
    fill(sheet)
    await save(sheet)
    await waitFor(() => expect(strip().items.some((t) => t.item?.kind === 'mcp')).toBe(true))
    expect(strip().items.map((t) => t.path ?? t.item?.kind)).toEqual(['a.md', 'b.md', 'mcp'])
  })

  it('an empty «New tab» is used for the entry (no extra tab)', async () => {
    start()
    act(() => f().newTab(P))
    const sheet = await openSheet()
    fill(sheet)
    await save(sheet)
    await waitFor(() => expect(strip().items.some((t) => t.item?.kind === 'mcp')).toBe(true))
    expect(strip().items).toHaveLength(1)
  })

  it('Test connection runs on the unsaved values, never shows the secret; Save works after a failure', async () => {
    const be = start()
    const sheet = await openSheet()
    fill(sheet, '/tmp/will-fail-mcp')
    fireEvent.click(within(sheet).getByRole('button', { name: new RegExp(L.testConnection) }))
    await waitFor(() => expect(be.api.mcpTestDraft).toHaveBeenCalledTimes(1))
    // The probe got the form's values (the secret only in that call), nothing was saved.
    expect(be.api.mcpTestDraft).toHaveBeenCalledWith(P, {
      id: null,
      name: 'fake-docs',
      transport: 'stdio',
      command: '/tmp/will-fail-mcp',
      args: [],
      url: '',
      env: [{ key: 'API_KEY', value: SECRET, secret: true }],
      headers: [],
      areas: [P],
    })
    expect(be.api.mcpSaveEntry).not.toHaveBeenCalled()
    expect(be.api.mcpTest).not.toHaveBeenCalled()
    const result = await within(sheet).findByTestId('mcp-draft-result')
    expect(result).toHaveAttribute('data-ok', 'false')
    expect(result).toHaveTextContent('The server does not start')
    // The secret is only in the password field, nowhere else in the DOM.
    expect(domOutsideField()).not.toContain(SECRET)
    expect(visible()).not.toContain(SECRET)
    expect(within(sheet).getByLabelText('Value 1')).toHaveAttribute('type', 'password')
    // Fixed and tested again: connected; then saved.
    fireEvent.change(within(sheet).getByLabelText(L.command), { target: { value: '/usr/bin/python3' } })
    fireEvent.click(within(sheet).getByRole('button', { name: new RegExp(L.testConnection) }))
    await waitFor(() => expect(within(sheet).getByTestId('mcp-draft-result')).toHaveAttribute('data-ok', 'true'))
    expect(within(sheet).getByTestId('mcp-draft-result')).toHaveTextContent('Connected: 2 tools.')
    expect(domOutsideField()).not.toContain(SECRET)
    fireEvent.change(within(sheet).getByLabelText(L.command), { target: { value: '/tmp/fail-again' } })
    fireEvent.click(within(sheet).getByRole('button', { name: new RegExp(L.testConnection) }))
    await waitFor(() => expect(within(sheet).getByTestId('mcp-draft-result')).toHaveAttribute('data-ok', 'false'))
    expect(within(sheet).getByRole('button', { name: L.save })).toBeEnabled()
    await save(sheet)
    expect(be.api.mcpSaveEntry).toHaveBeenCalledTimes(1)
    expect(be.api.mcpSaveEntry.mock.calls[0][0].command).toBe('/tmp/fail-again')
  })
})

describe('criterion 2: Ask chats are titled from the question', () => {
  function emit(be: ReturnType<typeof fakeBackend>, chatId: string, ...events: ChatEvent[]) {
    const ch = be.channels.get(chatId)!
    act(() => {
      for (const e of events) ch(e)
      flushChatEvents()
    })
  }

  it('a new Ask chat: the header, «Earlier questions» during the turn, and the history after it; the placeholder', async () => {
    const be = start()
    fireEvent.click(await screen.findByTestId('ask-open'))
    const view = await screen.findByTestId('ask-view')
    const box = within(view).getByRole('textbox', { name: 'Message' })
    expect(box).toHaveAttribute('placeholder', PHRASES.askPlaceholder)
    expect(box.getAttribute('placeholder')).not.toMatch(/Write to Claude/)
    fireEvent.change(box, { target: { value: 'Where is the quasar plan?' } })
    fireEvent.keyDown(box, { key: 'Enter' })
    await waitFor(() => expect(be.api.sendMessage).toHaveBeenCalled())
    const chatId = (be.api.sendMessage as unknown as { mock: { calls: [string, string][] } }).mock.calls[0][1]
    // While the turn runs.
    await waitFor(() => expect(within(view).getByRole('banner')).toHaveTextContent('Where is the quasar plan?'))
    const menu = within(view).getByRole('combobox', { name: L.earlierQuestions })
    expect(within(menu).getByRole('option', { name: 'Where is the quasar plan?' })).toBeInTheDocument()
    expect(within(menu).queryByRole('option', { name: L.newChat })).toBeNull()
    be.db.get(chatId)!.messages.push(msg('A1', 'assistant', 'It is in the roadmap.'))
    emit(be, chatId, { type: 'turnStarted', turnId: 'T1', chatId, readOnlyBecauseLocked: false, lockOwner: null, userMessageId: null }, { type: 'textDelta', messageId: 'A1', text: 'It is in the roadmap.', replace: true }, { type: 'finished', status: 'complete' })
    // «Session & chat history» in the Knowledge column.
    const history = () => screen.getByTestId('knowledge-sources').querySelector('[data-testid="source-group"][data-group="history"]') as HTMLElement
    await waitFor(() => expect(within(history()).getByText('Where is the quasar plan?')).toBeInTheDocument())
    expect(within(history()).queryByText(L.newChat)).toBeNull()
  })

  it('an older Ask chat still titled by default on disk shows its first question everywhere', async () => {
    const old = { ...conversation('A0000000-0000-4000-8000-000000000001', P, [msg('Q1', 'user', 'What did we decide about the lexer?'), msg('A1', 'assistant', 'Keep it.')]), kind: 'ask' as const, title: DEFAULT_TITLE }
    start([conversation('C0000000-0000-4000-8000-000000000001', P, [msg('M1', 'user', 'hello')]), old])
    fireEvent.click(await screen.findByTestId('ask-open'))
    const view = await screen.findByTestId('ask-view')
    const menu = await within(view).findByRole('combobox', { name: L.earlierQuestions })
    expect(within(menu).getByRole('option', { name: 'What did we decide about the lexer?' })).toBeInTheDocument()
    fireEvent.change(menu, { target: { value: old.id } })
    await waitFor(() => expect(within(view).getByRole('banner')).toHaveTextContent('What did we decide about the lexer?'))
    expect(within(view).getByRole('banner')).not.toHaveTextContent(L.newChat)
    const history = screen.getByTestId('knowledge-sources').querySelector('[data-testid="source-group"][data-group="history"]') as HTMLElement
    await waitFor(() => expect(within(history).getByText('What did we decide about the lexer?')).toBeInTheDocument())
    // The chat itself was not renamed.
    expect(useChats.getState().convs[old.id]?.title).toBe(DEFAULT_TITLE)
  })

  it('a regular chat keeps «Write to Claude…»', async () => {
    start()
    act(() => useWork.getState().setPane(P, 'chat'))
    const box = await screen.findByRole('textbox', { name: 'Message' })
    expect(box.getAttribute('placeholder')).toMatch(/^Write to Claude…/)
  })
})

describe('criterion 3: search hits read title first, plain-text snippets', () => {
  const O = '\u0001'
  const C = '\u0002'
  // What FTS5 gives for a markdown note: raw markdown, frontmatter, a fence, links, cut mid-word.
  const RAW = `…2026-12-01\ntags: [plan]\n---\n# Roadmap\nThe **${O}quasar${C}** parser: see [the plan](https://example.dev/plan) and [[notes/lexer|the lexer]]\n\`\`\`rust\nlet a = 1;\n\`\`\`\nthen the lexi…`
  const toParts = (raw: string) => {
    const [a, rest] = raw.split(O)
    const [m, b] = rest.split(C)
    return [{ text: a, match: false }, { text: m, match: true }, { text: b, match: false }]
  }

  it('the snippet builder: markdown, fences, links and frontmatter stripped, words whole, match kept', () => {
    expect(plainSnippetText(RAW)).toBe(`…Roadmap The ${O}quasar${C} parser: see the plan and the lexer let a = 1; then the…`)
    expect(plainSnippetText(`…l'area **notes** about the ${O}quasar${C} parser goes on and o…`)).toBe(`…notes about the ${O}quasar${C} parser goes on and…`)
    // Rust's plain snippets are shown as they are.
    expect(plainSnippet([{ text: '…notes: the ', match: false }, { text: 'quasar', match: true }], true)).toEqual([{ text: '…notes: the ', match: false }, { text: 'quasar', match: true }])
  })

  it('renders the title, the path in muted text and the plain snippet with the match highlighted', async () => {
    const be = start()
    const note: SearchHit = { areaId: P, group: 'notes', kind: 'note', ref: 'file:notes/Roadmap.md', title: 'notes/Roadmap.md', snippet: toParts(RAW), line: 6, term: 'quasar' }
    const memory: SearchHit = { areaId: P, group: 'memories', kind: 'memory', ref: `memory:${BOT.config.id.toUpperCase()}:MEMORY.md`, title: 'MEMORY.md · Reviewer', snippet: [{ text: '- The ', match: false }, { text: 'quasar', match: true }, { text: ' build.', match: false }] }
    be.api.searchKnowledge.mockResolvedValue({ hits: [note, memory], truncated: false, status: be.knowledge.status })
    fireEvent.keyDown(window, { key: 'f', code: 'KeyF', metaKey: true, shiftKey: true })
    const panel = screen.getByTestId('knowledge-search')
    fireEvent.change(within(panel).getByRole('combobox', { name: L.searchKnowledge }), { target: { value: 'quasar' } })
    await waitFor(() => expect(useSearch.getState().pending).toBe(false))
    await waitFor(() => expect(within(panel).getAllByTestId('search-hit')).toHaveLength(2))
    const [n, m] = within(panel).getAllByTestId('search-hit')
    expect(within(n).getByTestId('search-hit-title')).toHaveTextContent(/^Roadmap$/)
    const where = within(n).getByTestId('search-hit-where')
    expect(where).toHaveTextContent('notes/Roadmap.md')
    expect(where.className).toMatch(/text-muted/)
    const snip = within(n).getByTestId('search-snippet')
    expect(snip.textContent).toBe('…Roadmap The quasar parser: see the plan and the lexer let a = 1; then the…')
    expect(snip.textContent).not.toMatch(/\*\*|```|\]\(|\[\[|tags:|---/)
    expect(snip.querySelector('mark')?.textContent).toBe('quasar')
    expect(within(m).getByTestId('search-hit-title')).toHaveTextContent(/^MEMORY\.md$/)
    expect(within(m).getByTestId('search-hit-where')).toHaveTextContent('Memories of Reviewer')
    expect(within(m).getByTestId('search-snippet').textContent).toBe('The quasar build.')
  })

  it('hitLines: chats and Sessions say where they are', () => {
    expect(hitLines({ kind: 'chat', ref: 'chat:X', title: DEFAULT_TITLE })).toEqual({ title: L.newChat, where: L.chat })
    expect(hitLines({ kind: 'session', ref: 'session:X', title: 'Refactor' })).toEqual({ title: 'Refactor', where: L.session })
    expect(hitLines({ kind: 'file', ref: 'file:src/main.rs', title: 'src/main.rs' })).toEqual({ title: 'main.rs', where: 'src/main.rs' })
  })
})

describe('criterion 4: user words, the technical detail in tooltips', () => {
  const TECH = /\.json|Keychain|secret store|registry|\.mcp\b/i

  it('the new strings', () => {
    expect(PHRASES.mcpAddedSource).toBe('Added in Cortex.')
    expect(PHRASES.noMcpServers).toBe('No MCP servers in this area yet.')
    // The detail moved to tooltips, not lost.
    expect(PHRASES.mcpAddedDetail).toMatch(/mcp-registry\.json/)
    expect(PHRASES.noMcpServersDetail).toMatch(/\.mcp\.json/)
  })

  it('the Knowledge column, Add MCP, an added entry and Ask name no file or store', async () => {
    start()
    await waitFor(() => expect(within(mcpGroup()).getByText(PHRASES.noMcpServers)).toBeInTheDocument())
    expect(within(mcpGroup()).getByText(PHRASES.noMcpServers)).toHaveAttribute('title', PHRASES.noMcpServersDetail)
    expect(visible()).not.toMatch(TECH)
    const sheet = await openSheet()
    fill(sheet)
    expect(visible()).not.toMatch(TECH)
    await save(sheet)
    const view = await screen.findByTestId('item-view')
    const note = within(view).getByTestId('mcp-source-note')
    expect(note).toHaveTextContent(/^Added in Cortex\.$/)
    expect(note).toHaveAttribute('title', PHRASES.mcpAddedDetail)
    expect(within(view).getByTestId('secret-masked')).toHaveTextContent('(secret)')
    expect(visible()).not.toMatch(TECH)
    fireEvent.click(within(view).getByRole('button', { name: L.editMcp }))
    const edit = await screen.findByRole('dialog', { name: L.editMcp })
    expect(within(edit).getByTestId('stored-secret')).toHaveTextContent(PHRASES.secretStored)
    expect(within(edit).getByTestId('stored-secret')).toHaveAttribute('title', PHRASES.secretStoredDetail)
    expect(visible()).not.toMatch(TECH)
    fireEvent.click(within(edit).getByRole('button', { name: L.cancel }))
    fireEvent.click(await screen.findByTestId('ask-open'))
    await screen.findByTestId('ask-view')
    expect(visible()).not.toMatch(TECH)
  })
})

describe('criterion 5: a missing area in Add MCP and the scope boxes', () => {
  it('Add MCP: disabled, unchecked, «Folder not found»; never sent', async () => {
    const be = start()
    const sheet = await openSheet()
    const box = within(sheet).getByRole('checkbox', { name: GONE.name })
    expect(box).toBeDisabled()
    expect(box).not.toBeChecked()
    const row = box.closest('[data-testid="mcp-area"]') as HTMLElement
    expect(within(row).getByTestId('folder-not-found')).toHaveTextContent(PHRASES.folderNotFound)
    expect(within(sheet).getByRole('checkbox', { name: THREE[1].name })).toBeEnabled()
    fill(sheet)
    fireEvent.click(box)
    await save(sheet)
    expect(be.api.mcpSaveEntry.mock.calls[0][0].areas).toEqual([P])
  })

  it('an edited entry keeps a missing area it already had (not shown checked)', async () => {
    const be = start()
    be.mcp.added.set('E1E1E1E1-0000-4000-8000-000000000009', { id: 'E1E1E1E1-0000-4000-8000-000000000009', name: 'kept', source: 'added', transport: 'stdio', command: '/bin/x', args: [], url: '', env: [], headers: [], areas: [P, GONE.id], editable: true })
    act(() => void useMcp.getState().load(P))
    fireEvent.click(await within(mcpGroup()).findByText('kept'))
    const view = await screen.findByTestId('item-view')
    // The entry's areas: the missing one says so.
    expect(within(view).getByRole('checkbox', { name: `Show in ${GONE.name}` }).closest('label')).toHaveTextContent(PHRASES.folderNotFound)
    fireEvent.click(within(view).getByRole('button', { name: L.editMcp }))
    const sheet = await screen.findByRole('dialog', { name: L.editMcp })
    expect(within(sheet).getByRole('checkbox', { name: GONE.name })).not.toBeChecked()
    fireEvent.click(within(sheet).getByRole('button', { name: L.save }))
    await waitFor(() => expect(be.api.mcpSaveEntry).toHaveBeenCalled())
    expect(be.api.mcpSaveEntry.mock.calls[0][0].areas).toEqual([P, GONE.id])
  })

  it('an agent scope: a server whose only area is missing cannot be switched on', async () => {
    const be = start()
    const entry = { id: 'E1E1E1E1-0000-4000-8000-000000000007', name: 'gone-docs', source: 'added' as const, transport: 'stdio' as const, command: '/bin/x', args: [], url: '', env: [], headers: [], areas: [GONE.id.toUpperCase()], editable: true }
    const ok = { ...entry, id: 'E1E1E1E1-0000-4000-8000-000000000008', name: 'docs', areas: [P.toUpperCase()] }
    const view: McpScopeView = { agentKey: 'bot:X', origin: 'own', recorded: true, allAreaMcps: false, own: [], granted: [{ entry, enabled: false, readOnly: false, explicit: false }, { entry: ok, enabled: false, readOnly: false, explicit: false }], areas: [P.toUpperCase(), GONE.id.toUpperCase()], policy: { ownAgentsGetAreaMcps: true, marketplaceAgentsGetAreaMcps: false }, applies: '', writable: true }
    be.api.mcpScope.mockResolvedValue(view)
    render(<McpScope agentKey="bot:X" />)
    const sw = await screen.findByRole('switch', { name: 'Grant gone-docs' })
    expect(sw).toBeDisabled()
    expect(sw.closest('[data-testid="mcp-grant-row"]')).toHaveTextContent(PHRASES.folderNotFound)
    expect(screen.getByRole('switch', { name: 'Grant docs' })).toBeEnabled()
  })
})
