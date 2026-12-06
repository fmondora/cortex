// T6: mappa del sistema agentico nel riquadro e nella barra 2, dettaglio di un agente (Usato da,
// Memorie, Giri recenti, conflitto), Marketplace e prova MCP solo con conferma. Backend finto in
// memoria, dati di prova dagli stessi campioni JSON di Rust (`ipc-samples/`).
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
  it('schede con conteggi, percorsi e badge di piattaforma', async () => {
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
    expect(within(card('agents')).getByText('da verificare')).toBeInTheDocument()
    expect(within(card('agents')).getAllByText('avviso').length).toBeGreaterThan(0)
    // T9: origine e luogo distinti. L'agente del plugin installato dal marketplace è locale; il
    // plugin abilitato ma assente non è «remoto»; nessun badge «remoto» nella mappa.
    const rev = within(card('agents')).getByText('revisore-sicurezza').closest('li')!
    expect(within(rev).getByTestId('origin-badge')).toHaveTextContent('da marketplace bottega · locale')
    const plugins = within(card('plugins'))
    const badges = plugins.getAllByTestId('origin-badge').map((b) => b.textContent)
    expect(badges).toEqual(['nel repo', 'da marketplace altrove · non su questo Mac', 'da marketplace bottega · locale'])
    expect(within(map).getAllByTestId('origin-badge').every((b) => !/remoto/.test(b.textContent ?? ''))).toBe(true)
    expect(within(map).queryByText(/non letto/)).toBeNull()
    expect(plugins.getByText('~/.claude/plugins/cache/bottega/revisori/2.1.0 · v2.1.0')).toBeInTheDocument()
    // Badge con il nome (non solo il colore).
    expect(within(map).getAllByText('Codex').length).toBeGreaterThan(0)
    // MCP: «non provato» finché non lo chiedi.
    expect(within(card('mcp')).getAllByTestId('mcp-state').map((e) => e.textContent)).toEqual(['non provato', 'non provato', 'non provato'])
    expect(be.api.probeMcp).not.toHaveBeenCalled()
  })

  it('in cima «In esecuzione ora» del solo progetto', async () => {
    start({ running: [runningItem('chatTurn', 'C1', { projectId: P, title: 'Turno qui' }), runningItem('chatTurn', 'C2', { projectId: THREE[1].id, title: 'Turno altrove' })] })
    const strip = await screen.findByTestId('running-strip')
    expect(await within(strip).findByText('Turno qui')).toBeInTheDocument()
    expect(within(strip).queryByText('Turno altrove')).toBeNull()
  })

  it('cartella vuota: «Nessun sistema agentico trovato» con suggerimento', async () => {
    start({ map: emptyMap(P) })
    const empty = await screen.findByTestId('agentic-empty')
    expect(empty).toHaveTextContent('Nessun sistema agentico trovato')
    expect(empty).toHaveTextContent('CLAUDE.md')
  })

  it('barra 2 › Agenti: ingresso alla mappa con i conteggi e i primi agenti', async () => {
    start({ pane: false })
    fireEvent.click(within(screen.getByTestId('sidebar2')).getByRole('tab', { name: 'Agenti' }))
    const open = await screen.findByTestId('open-agentic-map')
    await waitFor(() => expect(open).toHaveTextContent('5 agenti · 3 MCP · 3 istruzioni'))
    fireEvent.click(open)
    expect(useWork.getState().pane[P]).toBe('agents')
    expect(await screen.findByTestId('agentic-map')).toBeInTheDocument()
    fireEvent.click(within(screen.getByRole('list', { name: 'Agenti del progetto' })).getByText('revisore'))
    expect(await screen.findByTestId('agent-detail')).toBeInTheDocument()
  })

  it('agentic-changed rilegge la mappa aperta', async () => {
    const be = start()
    await screen.findByTestId('agentic-map')
    const map = { ...sample<AgenticMap>('agentic-map.json'), placeId: P }
    be.agentic.maps.set(P, { ...map, agents: map.agents.slice(0, 1) })
    await act(async () => useAgentic.getState().onChanged(P.toLowerCase()))
    await waitFor(() => expect(screen.getByTestId('card-agents')).toHaveAttribute('data-count', '1'))
  })
})

describe('dettaglio agente', () => {
  async function openRev() {
    const be = start()
    fireEvent.click(await within(await screen.findByTestId('card-agents')).findByText('revisore'))
    await screen.findByTestId('agent-detail')
    return be
  }

  it('configurazione, provenienza, usato da, memorie con ricerca, giri recenti', async () => {
    await openRev()
    const detail = screen.getByTestId('agent-detail')
    expect(within(detail).getByText('sonnet')).toBeInTheDocument()
    expect(within(detail).getByText('File nel repo')).toBeInTheDocument()
    const used = screen.getByTestId('used-by')
    expect(within(used).getByText('Giro col revisore')).toBeInTheDocument()
    expect(within(used).getByText('SOUL.md')).toBeInTheDocument()
    expect([...used.querySelectorAll('li[data-kind]')].map((e) => e.getAttribute('data-kind'))).toEqual(['chat', 'bot', 'session'])
    expect(within(screen.getByTestId('memories')).getAllByRole('listitem')).toHaveLength(2)
    fireEvent.change(screen.getByRole('textbox', { name: 'Cerca nelle memorie' }), { target: { value: 'pagamenti' } })
    expect(within(screen.getByTestId('memories')).getAllByRole('listitem')).toHaveLength(1)
    const runs = screen.getByTestId('runs')
    expect(within(runs).getByText('in esecuzione')).toBeInTheDocument()
    expect(within(runs).getByText('fallito')).toBeInTheDocument()
    // Usato da → la chat si apre nel riquadro Chat.
    fireEvent.click(within(used).getByText('Giro col revisore'))
    expect(useWork.getState().pane[P]).toBe('chat')
  })

  it('salvataggio con conferma; conflitto → banner, niente sovrascritto', async () => {
    const be = await openRev()
    const box = screen.getByRole('textbox', { name: 'File grezzo di revisore' })
    fireEvent.change(box, { target: { value: 'la mia versione\n' } })
    // Qualcuno cambia il file su disco.
    be.agentic.disk.set(`${P}|${REV}`, 'cambiato da fuori\n')
    fireEvent.click(screen.getByRole('button', { name: 'Salva' }))
    expect(be.api.writeAgent).not.toHaveBeenCalled()
    fireEvent.click(within(screen.getByRole('group', { name: /Salvo revisore\.md/ })).getByRole('button', { name: 'Salva' }))
    const banner = await screen.findByTestId('agent-conflict')
    expect(banner).toHaveTextContent('non ho sovrascritto niente')
    expect(be.agentic.disk.get(`${P}|${REV}`)).toBe('cambiato da fuori\n')
    // La bozza resta.
    expect(screen.getByRole('textbox', { name: 'File grezzo di revisore' })).toHaveValue('la mia versione\n')
    // «Mantieni la mia» chiede conferma, poi scrive sull'impronta attuale.
    fireEvent.click(within(banner).getByRole('button', { name: 'Mantieni la mia' }))
    fireEvent.click(within(banner).getByRole('button', { name: 'Sovrascrivi' }))
    await waitFor(() => expect(be.agentic.disk.get(`${P}|${REV}`)).toBe('la mia versione\n'))
    expect(be.api.writeAgent).toHaveBeenLastCalledWith(P, REV, 'la mia versione\n', fakeHash('cambiato da fuori\n'))
  })

  it('«Ricarica dal disco» butta la bozza', async () => {
    const be = await openRev()
    fireEvent.change(screen.getByRole('textbox', { name: 'File grezzo di revisore' }), { target: { value: 'bozza' } })
    be.agentic.disk.set(`${P}|${REV}`, 'nuovo su disco\n')
    await act(async () => useAgentic.getState().onChanged(P))
    const banner = await screen.findByTestId('agent-conflict')
    fireEvent.click(within(banner).getByRole('button', { name: 'Ricarica dal disco' }))
    await waitFor(() => expect(screen.getByRole('textbox', { name: 'File grezzo di revisore' })).toHaveValue('nuovo su disco\n'))
    expect(screen.queryByTestId('agent-conflict')).toBeNull()
  })
})

describe('MCP e Marketplace', () => {
  it('la prova di connessione parte solo dopo la conferma', async () => {
    const be = start()
    const card = await screen.findByTestId('card-mcp')
    fireEvent.click(within(card).getByText('docs'))
    fireEvent.click(within(card).getByRole('button', { name: /Prova la connessione/ }))
    expect(be.api.probeMcp).not.toHaveBeenCalled()
    fireEvent.click(within(card).getByRole('button', { name: 'Avvia e prova' }))
    await waitFor(() => expect(be.api.probeMcp).toHaveBeenCalledWith(P, '.mcp.json#docs'))
    expect(await within(card).findByText('connesso')).toBeInTheDocument()
    // I server remoti non si provano (nessuna rete).
    fireEvent.click(within(card).getByText('web'))
    expect(within(card).getByText(/Server remoto: niente prova/)).toBeInTheDocument()
  })

  it('installati/disponibili, Installa e Rimuovi con conferma', async () => {
    const be = start()
    fireEvent.click(await within(await screen.findByTestId('agentic-map')).findByRole('button', { name: /Apri il Marketplace/ }))
    const market = await screen.findByTestId('marketplace')
    await within(market).findAllByTestId('plugin-card')
    const card = (id: string) => market.querySelector(`[data-plugin="${id}"]`) as HTMLElement
    expect(within(card('lint@casa')).getByText(/^installato/)).toBeInTheDocument()
    expect(within(card('altro@casa')).getByText(/disponibile$/)).toBeInTheDocument()
    fireEvent.click(within(card('altro@casa')).getByRole('button', { name: /Installa/ }))
    expect(be.api.pluginAction).not.toHaveBeenCalled()
    fireEvent.click(within(card('altro@casa')).getByRole('button', { name: 'Installa' }))
    await waitFor(() => expect(be.api.pluginAction).toHaveBeenCalledWith(P, 'altro@casa', 'install', expect.anything()))
    await waitFor(() => expect(within(card('altro@casa')).getByText(/^installato/)).toBeInTheDocument())
    // Filtro «Disponibili».
    fireEvent.click(within(market).getByRole('radio', { name: /Disponibili/ }))
    expect(market.querySelector('[data-plugin="lint@casa"]')).toBeNull()
    // Aggiorna non c'è senza rete: disattivato, con il motivo.
    fireEvent.click(within(market).getByRole('radio', { name: /Installati/ }))
    expect(within(card('lint@casa')).getByRole('button', { name: /Aggiorna/ })).toBeDisabled()
  })
})
