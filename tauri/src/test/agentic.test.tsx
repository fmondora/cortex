// T6: map of the agentic system in the pane and in sidebar 2, an agent's detail (Used by, Memories,
// Recent runs, conflict), Marketplace and MCP probe only after confirmation. Fake in-memory backend,
// test data from the same JSON samples as Rust (`ipc-samples/`).
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import type { AgentDetail, AgenticMap, MarketplacesView, RunningItem } from '../ipc/types'
import { useAgentic } from '../state/agentic'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { emptyMap, fakeBackend, fakeHash, makeBoot, resetStore, runningItem, THREE } from './helpers'

const P = THREE[0].id
const sample = <T,>(name: string): T => JSON.parse(readFileSync(join(process.cwd(), 'ipc-samples', name), 'utf8')) as T
const REV = '.claude/agents/revisore.md'

function start(opts: { map?: AgenticMap | null; pane?: boolean; running?: RunningItem[] } = {}) {
  const be = fakeBackend(makeBoot(), [], [], [], opts.running ?? [])
  const map = opts.map === undefined ? { ...sample<AgenticMap>('agentic-map.json'), placeId: P } : opts.map
  if (map) be.agentic.maps.set(P, map)
  be.agentic.details.set(`${P}|${REV}`, sample<AgentDetail>('agent-detail.json'))
  be.agentic.markets.set(P, sample<MarketplacesView>('marketplaces.json'))
  act(() => useApp.getState().init(makeBoot(), be.api))
  act(() => useAgentic.getState().setApi(be.api))
  if (opts.pane !== false) act(() => useWork.getState().setPane(P, 'agents'))
  render(<Shell />)
  return be
}

beforeEach(() => resetStore())

describe('mappa', () => {
  it('cards with counts, paths and platform badges', async () => {
    const be = start()
    const map = await screen.findByTestId('agentic-map')
    expect(be.api.scanAgentic).toHaveBeenCalledWith(P)
    const card = (id: string) => within(map).getByTestId(`card-${id}`)
    expect(card('agents')).toHaveAttribute('data-count', '5')
    expect(card('instructions')).toHaveAttribute('data-count', '3')
    expect(card('mcp')).toHaveAttribute('data-count', '3')
    expect(card('plugins')).toHaveAttribute('data-count', '3')
    expect(card('pipelines')).toHaveAttribute('data-count', '1')
    expect(within(card('agents')).getByText('.claude/agents/revisore.md')).toBeInTheDocument()
    expect(within(card('agents')).getByText('plugin lint@casa')).toBeInTheDocument()
    expect(within(card('agents')).getByText('to be verified')).toBeInTheDocument()
    expect(within(card('agents')).getAllByText('warning').length).toBeGreaterThan(0)
    // T9: origin and location are distinct. The agent of the plugin installed from the marketplace is
    // local; the plugin enabled but absent is not «remote»; no «remote» badge in the map.
    const rev = within(card('agents')).getByText('revisore-sicurezza').closest('li')!
    expect(within(rev).getByTestId('origin-badge')).toHaveTextContent('from marketplace bottega · local')
    const plugins = within(card('plugins'))
    const badges = plugins.getAllByTestId('origin-badge').map((b) => b.textContent)
    expect(badges).toEqual(['in the repo', 'from marketplace altrove · not on this Mac', 'from marketplace bottega · local'])
    expect(within(map).getAllByTestId('origin-badge').every((b) => !/remote/.test(b.textContent ?? ''))).toBe(true)
    expect(within(map).queryByText(/not read/)).toBeNull()
    expect(plugins.getByText('~/.claude/plugins/cache/bottega/revisori/2.1.0 · v2.1.0')).toBeInTheDocument()
    // Badge with the name (not only the color).
    expect(within(map).getAllByText('Codex').length).toBeGreaterThan(0)
    // MCP: «not probed» until you ask.
    expect(within(card('mcp')).getAllByTestId('mcp-state').map((e) => e.textContent)).toEqual(['not tested', 'not tested', 'not tested'])
    expect(be.api.probeMcp).not.toHaveBeenCalled()
  })

  it('«Running now» of this project only at the top', async () => {
    start({ running: [runningItem('chatTurn', 'C1', { projectId: P, title: 'Turno qui' }), runningItem('chatTurn', 'C2', { projectId: THREE[1].id, title: 'Turno altrove' })] })
    const strip = await screen.findByTestId('running-strip')
    expect(await within(strip).findByText('Turno qui')).toBeInTheDocument()
    expect(within(strip).queryByText('Turno altrove')).toBeNull()
  })

  it('empty folder: «No agentic system found» with a hint', async () => {
    start({ map: emptyMap(P) })
    const empty = await screen.findByTestId('agentic-empty')
    expect(empty).toHaveTextContent('No agentic system found')
    expect(empty).toHaveTextContent('CLAUDE.md')
  })

  it('sidebar 2 beside Agents: entry to the map with counts and the first agents', async () => {
    start({ pane: false })
    // T21c: the pane's tab is the only switcher; sidebar 2 follows it.
    expect(screen.queryByTestId('open-agentic-map')).toBeNull()
    fireEvent.click(within(screen.getByRole('tablist', { name: 'Area pane' })).getByRole('tab', { name: 'Agents' }))
    const open = await within(screen.getByTestId('sidebar2')).findByTestId('open-agentic-map')
    await waitFor(() => expect(open).toHaveTextContent('5 agents · 3 MCP · 3 instruction files'))
    fireEvent.click(open)
    expect(useWork.getState().pane[P]).toBe('agents')
    expect(await screen.findByTestId('agentic-map')).toBeInTheDocument()
    fireEvent.click(within(screen.getByRole('list', { name: 'Area agents' })).getByText('revisore'))
    expect(await screen.findByTestId('agent-detail')).toBeInTheDocument()
  })

  it('agentic-changed rereads the open map', async () => {
    const be = start()
    await screen.findByTestId('agentic-map')
    const map = { ...sample<AgenticMap>('agentic-map.json'), placeId: P }
    be.agentic.maps.set(P, { ...map, agents: map.agents.slice(0, 1) })
    await act(async () => useAgentic.getState().onChanged(P.toLowerCase()))
    await waitFor(() => expect(screen.getByTestId('card-agents')).toHaveAttribute('data-count', '1'))
  })
})

describe('agent detail', () => {
  async function openRev() {
    const be = start()
    fireEvent.click(await within(await screen.findByTestId('card-agents')).findByText('revisore'))
    await screen.findByTestId('agent-detail')
    return be
  }

  it('configuration, provenance, used by, memories with search, recent runs', async () => {
    await openRev()
    const detail = screen.getByTestId('agent-detail')
    expect(within(detail).getByText('sonnet')).toBeInTheDocument()
    expect(within(detail).getByText('File in the repo')).toBeInTheDocument()
    const used = screen.getByTestId('used-by')
    expect(within(used).getByText('Giro col revisore')).toBeInTheDocument()
    expect(within(used).getByText('SOUL.md')).toBeInTheDocument()
    expect([...used.querySelectorAll('li[data-kind]')].map((e) => e.getAttribute('data-kind'))).toEqual(['chat', 'bot', 'session'])
    expect(within(screen.getByTestId('memories')).getAllByRole('listitem')).toHaveLength(2)
    fireEvent.change(screen.getByRole('textbox', { name: 'Search the memories' }), { target: { value: 'pagamenti' } })
    expect(within(screen.getByTestId('memories')).getAllByRole('listitem')).toHaveLength(1)
    const runs = screen.getByTestId('runs')
    expect(within(runs).getByText('running')).toBeInTheDocument()
    expect(within(runs).getByText('failed')).toBeInTheDocument()
    // Used by → the chat opens in the Chat pane.
    fireEvent.click(within(used).getByText('Giro col revisore'))
    expect(useWork.getState().pane[P]).toBe('chat')
  })

  it('save with confirmation; conflict → banner, nothing overwritten', async () => {
    const be = await openRev()
    const box = screen.getByRole('textbox', { name: 'Raw file of revisore' })
    fireEvent.change(box, { target: { value: 'la mia versione\n' } })
    // Someone changes the file on disk.
    be.agentic.disk.set(`${P}|${REV}`, 'cambiato da fuori\n')
    fireEvent.click(screen.getByRole('button', { name: 'Save' }))
    expect(be.api.writeAgent).not.toHaveBeenCalled()
    fireEvent.click(within(screen.getByRole('group', { name: /Save revisore\.md/ })).getByRole('button', { name: 'Save' }))
    const banner = await screen.findByTestId('agent-conflict')
    expect(banner).toHaveTextContent('nothing was overwritten')
    expect(be.agentic.disk.get(`${P}|${REV}`)).toBe('cambiato da fuori\n')
    // The draft stays.
    expect(screen.getByRole('textbox', { name: 'Raw file of revisore' })).toHaveValue('la mia versione\n')
    // «Keep mine» asks for confirmation, then writes over the current hash.
    fireEvent.click(within(banner).getByRole('button', { name: 'Keep mine' }))
    fireEvent.click(within(banner).getByRole('button', { name: 'Overwrite' }))
    await waitFor(() => expect(be.agentic.disk.get(`${P}|${REV}`)).toBe('la mia versione\n'))
    expect(be.api.writeAgent).toHaveBeenLastCalledWith(P, REV, 'la mia versione\n', fakeHash('cambiato da fuori\n'))
  })

  it('«Reload from disk» drops the draft', async () => {
    const be = await openRev()
    fireEvent.change(screen.getByRole('textbox', { name: 'Raw file of revisore' }), { target: { value: 'bozza' } })
    be.agentic.disk.set(`${P}|${REV}`, 'nuovo su disco\n')
    await act(async () => useAgentic.getState().onChanged(P))
    const banner = await screen.findByTestId('agent-conflict')
    fireEvent.click(within(banner).getByRole('button', { name: 'Reload from disk' }))
    await waitFor(() => expect(screen.getByRole('textbox', { name: 'Raw file of revisore' })).toHaveValue('nuovo su disco\n'))
    expect(screen.queryByTestId('agent-conflict')).toBeNull()
  })
})

describe('MCP and Marketplace', () => {
  it('the connection probe starts only after confirmation', async () => {
    const be = start()
    const card = await screen.findByTestId('card-mcp')
    fireEvent.click(within(card).getByText('docs'))
    fireEvent.click(within(card).getByRole('button', { name: /Test the connection/ }))
    expect(be.api.probeMcp).not.toHaveBeenCalled()
    fireEvent.click(within(card).getByRole('button', { name: 'Start and test' }))
    await waitFor(() => expect(be.api.probeMcp).toHaveBeenCalledWith(P, '.mcp.json#docs'))
    expect(await within(card).findByText('connected')).toBeInTheDocument()
    // Remote servers are not probed (no network).
    fireEvent.click(within(card).getByText('web'))
    expect(within(card).getByText(/Remote server: no test/)).toBeInTheDocument()
  })

  it('installed/available, Install and Remove with confirmation', async () => {
    const be = start()
    fireEvent.click(await within(await screen.findByTestId('agentic-map')).findByRole('button', { name: /Open the Marketplace/ }))
    const market = await screen.findByTestId('marketplace')
    await within(market).findAllByTestId('plugin-card')
    const card = (id: string) => market.querySelector(`[data-plugin="${id}"]`) as HTMLElement
    expect(within(card('lint@casa')).getByText(/^installed/)).toBeInTheDocument()
    expect(within(card('altro@casa')).getByText(/available$/)).toBeInTheDocument()
    fireEvent.click(within(card('altro@casa')).getByRole('button', { name: /Install/ }))
    expect(be.api.pluginAction).not.toHaveBeenCalled()
    fireEvent.click(within(card('altro@casa')).getByRole('button', { name: 'Install' }))
    await waitFor(() => expect(be.api.pluginAction).toHaveBeenCalledWith(P, 'altro@casa', 'install', expect.anything()))
    await waitFor(() => expect(within(card('altro@casa')).getByText(/^installed/)).toBeInTheDocument())
    // Filtro «Disponibili».
    fireEvent.click(within(market).getByRole('radio', { name: /Available/ }))
    expect(market.querySelector('[data-plugin="lint@casa"]')).toBeNull()
    // Update is not there without network: disabled, with the reason.
    fireEvent.click(within(market).getByRole('radio', { name: /Installed/ }))
    expect(within(card('lint@casa')).getByRole('button', { name: /Update/ })).toBeDisabled()
  })
})
