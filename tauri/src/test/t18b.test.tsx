// T18b: the MCP registry in the UI, with the fake in-memory backend. «Add MCP» in Knowledge with a
// secret (sent once, then only masked), the entry's view (edit, test, calls), an agent's scope (one
// agent's switch, read-only box), the default policy in Settings, the Session's MCP choices.
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import type { AgenticMap, McpServer } from '../ipc/types'
import { McpScope } from '../mcp/McpScope'
import { NewSession } from '../sessions/NewSession'
import { Settings } from '../shell/Settings'
import { useFiles } from '../state/files'
import { useMcp } from '../state/mcp'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L, P as PHRASES } from '../ui/labels'
import { emptyMap, emptyState, fakeBackend, makeBoot, makeBot, resetStore, THREE } from './helpers'

const P = THREE[0].id
const SECRET = 'sk-local-0123456789'
const REPO: McpServer = { id: '.mcp.json#wiki', name: 'wiki', path: '.mcp.json', platforms: ['claude'], transport: 'stdio', command: 'npx wiki-mcp', envKeys: ['TOKEN'], plugin: null }
const BOT_A = makeBot(1, { name: 'Alpha', enabledProjects: [P] })
const BOT_B = makeBot(2, { name: 'Beta', enabledProjects: [P] })

function start() {
  const boot = makeBoot({ state: { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: 'files', sidebarTab: 'chat' } } } })
  const be = fakeBackend(boot, [], [], [], [], { 'a.md': '# A\n' }, [BOT_A, BOT_B])
  const map: AgenticMap = { ...emptyMap(P), mcp: [REPO] }
  be.agentic.maps.set(P, map)
  act(() => useApp.getState().init(boot, be.api))
  act(() => useFiles.getState().setApi(be.api))
  act(() => useMcp.getState().setApi(be.api))
  act(() => useWork.getState().setPane(P, 'files'))
  return be
}

const group = () => screen.getByTestId('knowledge-sources').querySelector('[data-testid="source-group"][data-group="mcp"]') as HTMLElement

async function addViaSheet() {
  fireEvent.click(within(group()).getByRole('button', { name: L.addMcp }))
  const sheet = await screen.findByRole('dialog', { name: L.addMcp })
  fireEvent.change(within(sheet).getByLabelText(L.name), { target: { value: 'fake-docs' } })
  fireEvent.change(within(sheet).getByLabelText(L.command), { target: { value: '/usr/bin/python3' } })
  fireEvent.change(within(sheet).getByLabelText(L.arguments), { target: { value: '-I\n/tmp/fake-mcp.py\n' } })
  fireEvent.click(within(sheet).getByRole('button', { name: L.addRow }))
  fireEvent.change(within(sheet).getByLabelText('Variable 1'), { target: { value: 'API_KEY' } })
  fireEvent.click(within(sheet).getByLabelText('Secret 1'))
  fireEvent.change(within(sheet).getByLabelText('Value 1'), { target: { value: SECRET } })
  expect(within(sheet).getByLabelText('Value 1')).toHaveAttribute('type', 'password')
  fireEvent.click(within(sheet).getByRole('button', { name: L.save }))
  await waitFor(() => expect(screen.queryByRole('dialog', { name: L.addMcp })).toBeNull())
}

beforeEach(() => resetStore())

describe('criteria 1 and 2: an MCP added in Knowledge, its secret only masked', () => {
  it('appears in the area next to the repo server; the secret is sent once and never shown', async () => {
    const be = start()
    render(<Shell />)
    await waitFor(() => expect(within(group()).getByText('wiki')).toBeInTheDocument())
    expect(within(group()).getByText(/repo · stdio · not probed/)).toBeInTheDocument()
    await addViaSheet()
    expect(be.api.mcpSaveEntry).toHaveBeenCalledWith({
      id: null,
      name: 'fake-docs',
      transport: 'stdio',
      command: '/usr/bin/python3',
      args: ['-I', '/tmp/fake-mcp.py'],
      url: '',
      env: [{ key: 'API_KEY', value: SECRET, secret: true }],
      headers: [],
      areas: [P],
    })
    expect(be.mcp.secrets.get('E1E1E1E1-0000-4000-8000-000000000001/API_KEY')).toBe(SECRET)
    await waitFor(() => expect(within(group()).getByText('fake-docs')).toBeInTheDocument())
    // The new entry opens in a tab: masked, editable, no read-only badge.
    const view = await screen.findByTestId('item-view')
    expect(view).toHaveAttribute('data-kind', 'mcp')
    expect(within(view).getByTestId('secret-masked')).toBeInTheDocument()
    expect(within(view).queryByTestId('read-only-badge')).toBeNull()
    expect(document.body.innerHTML).not.toContain(SECRET)
    // Edit keeps the stored secret unless «Replace».
    fireEvent.click(within(view).getByRole('button', { name: L.editMcp }))
    const sheet = await screen.findByRole('dialog', { name: L.editMcp })
    expect(within(sheet).getByTestId('stored-secret')).toHaveTextContent(PHRASES.secretStored)
    expect(document.body.innerHTML).not.toContain(SECRET)
    fireEvent.click(within(sheet).getByRole('button', { name: L.save }))
    await waitFor(() => expect(be.api.mcpSaveEntry).toHaveBeenCalledTimes(2))
    expect(be.api.mcpSaveEntry.mock.calls[1][0].env).toEqual([{ key: 'API_KEY', value: null, secret: true }])
  })

  it('Test connection only after the confirmation; tools and calls show, never arguments', async () => {
    const be = start()
    render(<Shell />)
    await waitFor(() => expect(within(group()).getByText('wiki')).toBeInTheDocument())
    await addViaSheet()
    const id = 'E1E1E1E1-0000-4000-8000-000000000001'
    be.mcp.calls.push({ time: '2026-12-07T10:05:00Z', agentKind: 'bot', agentId: BOT_A.config.id, area: P, server: 'fake-docs', tool: 'search', entryId: id, ok: true, durationMs: 42 })
    const view = await screen.findByTestId('item-view')
    fireEvent.click(within(view).getByRole('button', { name: new RegExp(L.testConnection) }))
    expect(be.api.mcpTest).not.toHaveBeenCalled()
    fireEvent.click(await within(view).findByRole('button', { name: 'Start and test' }))
    await waitFor(() => expect(be.api.mcpTest).toHaveBeenCalledWith(P, id))
    await waitFor(() => expect(within(view).getByTestId('mcp-status')).toHaveTextContent('connected'))
    await waitFor(() => expect(within(view).getByTestId('mcp-tools')).toHaveTextContent('search (read-only), write'))
    fireEvent.click(within(within(view).getByTestId('mcp-calls')).getByRole('button', { name: L.refresh }))
    await waitFor(() => expect(within(view).getAllByTestId('mcp-call')).toHaveLength(1))
    expect(within(view).getByTestId('mcp-call')).toHaveTextContent('fake-docs · search')
  })

  it('a repo server keeps the read-only badge and the agentic probe', async () => {
    const be = start()
    render(<Shell />)
    await waitFor(() => expect(within(group()).getByText('wiki')).toBeInTheDocument())
    fireEvent.click(within(group()).getByText('wiki'))
    const view = await screen.findByTestId('item-view')
    expect(within(view).getByTestId('read-only-badge')).toBeInTheDocument()
    expect(within(view).queryByRole('button', { name: L.editMcp })).toBeNull()
    expect(within(view).getByTestId('mcp-env-row')).toHaveAttribute('data-kind', 'file')
    fireEvent.click(within(view).getByRole('button', { name: new RegExp(L.testConnection) }))
    fireEvent.click(await within(view).findByRole('button', { name: 'Start and test' }))
    await waitFor(() => expect(be.api.probeMcp).toHaveBeenCalledWith(P, REPO.id))
    expect(be.api.mcpTest).not.toHaveBeenCalled()
  })
})

describe('criteria 1 and 3: one agent’s scope', () => {
  it('a switch grants to one bot only; read-only is a separate box', async () => {
    const be = start()
    await be.api.mcpSaveEntry({ id: null, name: 'fake-docs', transport: 'stdio', command: '/usr/bin/python3', args: [], url: '', env: [], headers: [], areas: [P] })
    const keyA = `bot:${BOT_A.config.id.toUpperCase()}`
    const keyB = `bot:${BOT_B.config.id.toUpperCase()}`
    render(
      <>
        <McpScope agentKey={keyA} />
        <McpScope agentKey={keyB} />
      </>,
    )
    const [a, b] = await screen.findAllByTestId('mcp-scope')
    await waitFor(() => expect(within(a).getAllByTestId('mcp-grant-row').length).toBeGreaterThan(0))
    expect(within(a).getByText(PHRASES.scopeNotRecorded)).toBeInTheDocument()
    const readOnly = within(a).getByLabelText('Read-only fake-docs')
    expect(readOnly).toBeDisabled()
    fireEvent.click(within(a).getByRole('switch', { name: 'Grant fake-docs' }))
    await waitFor(() => expect(be.api.mcpSetGrant).toHaveBeenCalledWith(keyA, 'E1E1E1E1-0000-4000-8000-000000000001', true, false))
    await waitFor(() => expect(within(a).getByRole('switch', { name: 'Grant fake-docs' })).toBeChecked())
    expect(within(b).getByRole('switch', { name: 'Grant fake-docs' })).not.toBeChecked()
    fireEvent.click(within(a).getByLabelText('Read-only fake-docs'))
    await waitFor(() => expect(be.api.mcpSetGrant).toHaveBeenLastCalledWith(keyA, 'E1E1E1E1-0000-4000-8000-000000000001', true, true))
    expect(be.api.mcpSetGrant).not.toHaveBeenCalledWith(keyB, expect.anything(), expect.anything(), expect.anything())
  })
})

describe('criterion 4: the default policy in Settings', () => {
  it('two switches, saved as they are', async () => {
    const be = start()
    render(<Settings />)
    fireEvent.click(screen.getByRole('tab', { name: L.agents }))
    const own = await screen.findByRole('switch', { name: PHRASES.mcpPolicyOwn })
    const market = screen.getByRole('switch', { name: PHRASES.mcpPolicyMarket })
    expect(own).toBeChecked()
    expect(market).not.toBeChecked()
    expect(screen.getByText(PHRASES.mcpPolicyNote)).toBeInTheDocument()
    fireEvent.click(own)
    await waitFor(() => expect(be.api.mcpSetPolicy).toHaveBeenCalledWith({ ownAgentsGetAreaMcps: false, marketplaceAgentsGetAreaMcps: false }))
  })
})

describe('Sessions: the MCP servers chosen at start', () => {
  it('follow the policy by default and reach startSession', async () => {
    const be = start()
    await be.api.mcpSaveEntry({ id: null, name: 'fake-docs', transport: 'stdio', command: '/usr/bin/python3', args: [], url: '', env: [], headers: [], areas: [P] })
    render(<NewSession project={THREE[0]} />)
    const box = await screen.findByTestId('session-mcp')
    expect(within(box).getByRole('switch', { name: 'Use fake-docs' })).toBeChecked()
    expect(within(box).getByText(PHRASES.mcpSessionClaudeOnly)).toBeInTheDocument()
    fireEvent.click(within(box).getByLabelText('Read-only fake-docs'))
    await waitFor(() => expect(screen.getByRole('combobox', { name: 'Agent' })).not.toHaveValue(''))
    fireEvent.change(screen.getByLabelText('The task'), { target: { value: 'write the docs' } })
    fireEvent.click(screen.getByRole('button', { name: 'Start the session' }))
    await waitFor(() => expect(be.api.startSession).toHaveBeenCalledTimes(1))
    expect((be.api.startSession.mock.calls[0] as unknown[])[5]).toEqual([{ entryId: 'E1E1E1E1-0000-4000-8000-000000000001', enabled: true, readOnly: true }])
  })
})
