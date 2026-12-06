// T7: pipeline di cooperazione agentica nella UI. Lavagna con layout dal grafo, cancello che
// aspetta (Approva / Respingi), Avvia con conferma se ci sono comandi, questions.md (Tieni il
// default / Rispondi), notaio, «Leggi con l'AI» (proposta validata prima di Accetta, Modifica che
// rivalida, Scarta), «Apri» da Attenzioni e «In esecuzione». Backend finto in memoria con gli
// stessi campioni JSON di Rust (`ipc-samples/`).
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import type { AgenticMap, Pipeline, PipelineProposal, PipelineView, RunView } from '../ipc/types'
import { useAgentic } from '../state/agentic'
import { usePipelines } from '../state/pipelines'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { openSource } from '../attention/navigate'
import { layout, orderOf, withoutNode, withStep } from '../pipelines/layout'
import { fakeBackend, makeBoot, resetStore, THREE } from './helpers'

const P = THREE[0].id
const sample = <T,>(name: string): T => JSON.parse(readFileSync(join(process.cwd(), 'ipc-samples', name), 'utf8')) as T
const fonderia = (): Pipeline => JSON.parse(readFileSync(join(process.cwd(), 'src-tauri/tests/fixtures/pipelines/fonderia/.cortex/pipelines/fonderia-cloudflare/pipeline.json'), 'utf8')) as Pipeline

function start(opts: { page?: 'map' | 'pipeline' | 'read'; withRun?: boolean } = {}) {
  const be = fakeBackend(makeBoot())
  const map = sample<AgenticMap>('agentic-map.json')
  be.agentic.maps.set(P, { ...map, placeId: P, pipelines: [{ id: 'consegna', name: 'Prova consegna', path: '.cortex/pipelines/consegna/pipeline.json', steps: 3, gates: 2 }] })
  const view = sample<PipelineView>('pipeline-view.json')
  const run = sample<RunView>('run-view.json')
  if (opts.withRun === false) {
    view.current = null
    view.runs = []
  } else {
    // Come in Rust: la vista della pipeline e il giro sono la stessa cosa.
    view.current = run
    be.pipes.runs.set(run.record.id, run)
  }
  be.pipes.views.set(`${P}|consegna`, view)
  be.pipes.starts.set('consegna', structuredClone(run))
  be.pipes.proposals.set(P, sample<PipelineProposal>('proposal.json'))
  act(() => useApp.getState().init(makeBoot(), be.api))
  act(() => useAgentic.getState().setApi(be.api))
  act(() => usePipelines.getState().setApi(be.api))
  act(() => useWork.getState().setPane(P, 'agents'))
  if (opts.page === 'pipeline') act(() => useAgentic.getState().go(P, { type: 'pipeline', id: 'consegna' }))
  if (opts.page === 'read') act(() => useAgentic.getState().go(P, { type: 'read' }))
  render(<Shell />)
  return { be, run }
}

beforeEach(() => resetStore())

describe('geometria', () => {
  it('Fonderia: ordine lungo le consegne e colonne dal grafo, sfide escluse', () => {
    const p = fonderia()
    expect(orderOf(p).map((n) => n.id).slice(0, 3)).toEqual(['plan', 'g-valida', 'eng'])
    const at = Object.fromEntries(layout(p).map((x) => [x.node.id, x]))
    expect(at.plan.col).toBe(0)
    expect(at.eng.col).toBe(2)
    // ia e sec ricevono entrambi da eng: stessa colonna, righe diverse.
    expect(at.ia.col).toBe(at.sec.col)
    expect(at.ia.row).not.toBe(at.sec.row)
    // ops aspetta g-ux e g-sec: viene dopo entrambi.
    expect(at.ops.col).toBeGreaterThan(Math.max(at['g-ux'].col, at['g-sec'].col))
    expect(at['g-costi'].col).toBe(Math.max(...layout(p).map((x) => x.col)))
  })

  it('togliere un passo ricuce le consegne; aggiungere un passo lo mette in coda', () => {
    const p = fonderia()
    const q = withoutNode(p, 'g-valida')
    expect(q.nodes.some((n) => n.id === 'g-valida')).toBe(false)
    expect(q.edges).toContainEqual({ from: 'plan', to: 'eng', kind: 'handoff' })
    const r = withStep(p, 'AIPlanner', 'rilegge')
    const added = r.nodes[r.nodes.length - 1]
    expect(added.id).toBe('aiplanner')
    expect(r.edges).toContainEqual({ from: 'g-costi', to: 'aiplanner', kind: 'handoff' })
  })
})

describe('pagina della pipeline', () => {
  it('dalla mappa: la scheda Pipeline apre la lavagna con il giro in corso e il cancello che aspetta', async () => {
    const { be } = start()
    const card = await screen.findByTestId('card-pipelines')
    fireEvent.click(within(card).getByText('Prova consegna'))
    const board = await screen.findByTestId('pipeline-board')
    expect(be.api.loadPipeline).toHaveBeenCalledWith(P, 'consegna')
    expect(within(board).getByTestId('node-plan')).toHaveAttribute('data-state', 'done')
    expect(within(board).getByTestId('node-g-piano')).toHaveAttribute('data-state', 'gate')
    expect(within(board).getByTestId('node-g-piano')).toHaveTextContent('aspetta te')
    expect(within(board).getByText('sicurezza')).toBeInTheDocument()
    expect(screen.getByTestId('where-now')).toHaveTextContent('«Cancello g-piano» aspetta te')
    expect(screen.getByTestId('notary-check')).toHaveAttribute('data-ok', 'true')
    expect(screen.getByTestId('step-g-piano')).toHaveAttribute('data-state', 'gate')
  })

  it('Approva sul cancello HITL passa dal motore', async () => {
    const { be, run } = start({ page: 'pipeline' })
    const actions = await screen.findByTestId('gate-actions-g-piano')
    fireEvent.click(within(actions).getByRole('button', { name: /Approva/ }))
    await waitFor(() => expect(be.api.gateDecision).toHaveBeenCalledWith(run.record.id, 'g-piano', 'approve', null))
    await waitFor(() => expect(screen.getByTestId('step-g-piano')).toHaveAttribute('data-state', 'done'))
  })

  it('Respingi ferma il giro', async () => {
    const { be, run } = start({ page: 'pipeline' })
    const actions = await screen.findByTestId('gate-actions-g-piano')
    fireEvent.click(within(actions).getByRole('button', { name: /Respingi/ }))
    await waitFor(() => expect(be.api.gateDecision).toHaveBeenCalledWith(run.record.id, 'g-piano', 'reject', null))
    await waitFor(() => expect(screen.getByTestId('step-g-piano')).toHaveAttribute('data-state', 'rejected'))
    expect(screen.queryByTestId('gate-actions-g-piano')).toBeNull()
  })

  it('Avvia chiede conferma se la pipeline esegue comandi', async () => {
    const { be } = start({ page: 'pipeline', withRun: false })
    await screen.findByTestId('pipeline-board')
    fireEvent.click(screen.getByRole('button', { name: /Avvia/ }))
    const ask = screen.getByRole('group', { name: /Esegue un comando nel worktree: true/ })
    expect(be.api.startRun).not.toHaveBeenCalled()
    fireEvent.click(within(ask).getByRole('button', { name: 'Avvia' }))
    await waitFor(() => expect(be.api.startRun).toHaveBeenCalledWith(P, 'consegna', sample<PipelineView>('pipeline-view.json').hash, expect.any(Function)))
    await waitFor(() => expect(screen.getByTestId('node-g-piano')).toHaveAttribute('data-state', 'gate'))
  })

  it('questions.md: Tieni il default e Rispondi', async () => {
    const { be } = start({ page: 'pipeline' })
    const qs = await screen.findByTestId('questions')
    expect(qs).toHaveTextContent('1 bloccante')
    fireEvent.click(within(qs).getByRole('button', { name: 'Tieni il default' }))
    await waitFor(() => expect(be.api.answerQuestion).toHaveBeenCalledWith(P, 'consegna', 'q1', null))
    await waitFor(() => expect(qs).toHaveTextContent('Tenuto il default'))
    expect(qs).toHaveTextContent('nessuna aperta')
  })

  it('il nodo scelto mostra chi è, cosa riceve e chi lo sfida', async () => {
    start({ page: 'pipeline' })
    fireEvent.click(await screen.findByTestId('node-eng'))
    const insp = await screen.findByTestId('inspector')
    expect(insp).toHaveTextContent('modifica file nel worktree')
    expect(insp).toHaveTextContent('riceve da')
    expect(insp).toHaveTextContent('è sfidato da')
    expect(insp).toHaveTextContent('controllo ON')
  })

  it('notaio con la catena rotta: lo dice', async () => {
    const { be, run } = start({ page: 'pipeline' })
    run.check = { ok: false, entries: 2, brokenAt: 3, problem: 'La voce 3 è stata alterata: il suo hash non torna.' }
    be.pipes.runs.set(run.record.id, run)
    await screen.findByTestId('notary')
    fireEvent.click(screen.getByRole('button', { name: 'Verifica' }))
    await waitFor(() => expect(screen.getByTestId('notary-check')).toHaveAttribute('data-ok', 'false'))
    expect(screen.getByTestId('notary-check')).toHaveTextContent('alterata')
  })
})

describe("Leggi con l'AI", () => {
  it('dalla mappa: file letti, inventario, proposta valida, debolezze; Accetta salva e apre la pipeline', async () => {
    const { be } = start()
    const card = await screen.findByTestId('card-pipelines')
    fireEvent.click(within(card).getByRole('button', { name: /Leggi con l'AI/ }))
    const page = await screen.findByTestId('read-with-ai')
    await waitFor(() => expect(be.api.inferPipeline).toHaveBeenCalledWith(P, expect.any(Function)))
    const files = await within(page).findByTestId('read-files')
    expect(files).toHaveTextContent('CLAUDE.md')
    expect(within(page).getByTestId('inventory')).toHaveTextContent('AICyberSec')
    expect(within(page).getByTestId('weaknesses')).toHaveTextContent('AIUxer non riceve consegne')
    const prop = within(page).getByTestId('proposal')
    expect(prop).toHaveAttribute('data-valid', 'true')
    expect(prop).toHaveTextContent('id tenuti')
    // Aggiorna una pipeline che c'è: conferma prima di scrivere.
    fireEvent.click(within(page).getByRole('button', { name: /Accetta/ }))
    fireEvent.click(within(screen.getByRole('group', { name: /Sostituisce la pipeline/ })).getByRole('button', { name: 'Accetta' }))
    await waitFor(() => expect(be.api.savePipeline).toHaveBeenCalled())
    expect(be.pipes.saved[0].pipeline.id).toBe('fonderia-cloudflare')
    await waitFor(() => expect(useAgentic.getState().page[P]).toEqual({ type: 'pipeline', id: 'fonderia-cloudflare' }))
  })

  it('T9: un agente da marketplace installato è locale nell’inventario e nella lavagna, mai «remoto» o «mancante»', async () => {
    const { be } = start()
    const prop = sample<PipelineProposal>('proposal.json')
    prop.inventory = prop.inventory.map((x) => (x.id === 'AIFinOps' ? { ...x, path: '~/.claude/plugins/cache/bottega/finops/1.0.0/agents/AIFinOps.md', plugin: 'finops@bottega', origin: 'marketplace', location: 'local' } : x))
    be.pipes.proposals.set(P, prop)
    const card = await screen.findByTestId('card-pipelines')
    fireEvent.click(within(card).getByRole('button', { name: /Leggi con l'AI/ }))
    const page = await screen.findByTestId('read-with-ai')
    const inv = await within(page).findByTestId('inventory')
    const fin = within(inv).getByText('AIFinOps').closest('li')!
    expect(within(fin).getByTestId('origin-badge')).toHaveTextContent('da marketplace bottega · locale')
    expect(within(page).getByTestId('proposal')).toHaveAttribute('data-valid', 'true')
    const node = within(page).getByTestId('node-fin')
    expect(node).toHaveAttribute('data-origin', 'da marketplace bottega · locale')
    expect(node).not.toHaveTextContent('agente mancante')
    expect(page.textContent).not.toMatch(/remoto|non trovato/)
  })

  it('Modifica rivalida; con problemi Accetta resta spento', async () => {
    const { be } = start({ page: 'read' })
    const page = await screen.findByTestId('read-with-ai')
    await within(page).findByTestId('proposal')
    be.pipes.issues.set('fonderia-cloudflare', [{ node: 'sec', message: 'Le consegne fanno un giro: sec → plan → sec.' }])
    fireEvent.click(within(page).getByRole('button', { name: /Modifica/ }))
    fireEvent.click(within(page).getByRole('button', { name: 'Togli Validatore del piano' }))
    await waitFor(() => expect(be.api.validatePipeline).toHaveBeenCalled())
    const issues = await within(page).findByTestId('proposal-issues')
    expect(issues).toHaveTextContent('fanno un giro')
    expect(within(page).getByTestId('proposal')).toHaveAttribute('data-valid', 'false')
    expect(within(page).getByRole('button', { name: /Accetta/ })).toBeDisabled()
    expect(be.api.savePipeline).not.toHaveBeenCalled()
  })

  it('Scarta non scrive niente', async () => {
    const { be } = start({ page: 'read' })
    const page = await screen.findByTestId('read-with-ai')
    await within(page).findByTestId('proposal')
    fireEvent.click(within(page).getByRole('button', { name: /Scarta/ }))
    expect(await within(page).findByText('Proposta scartata')).toBeInTheDocument()
    expect(be.api.savePipeline).not.toHaveBeenCalled()
  })

  it('una lettura non riuscita lo dice', async () => {
    const { be } = start({ page: 'read' })
    be.pipes.proposals.clear()
    act(() => void usePipelines.getState().read(P))
    expect(await screen.findByText('La lettura non è riuscita.')).toBeInTheDocument()
  })
})

describe('Apri da Attenzioni e «In esecuzione»', () => {
  it('un cancello in attesa porta alla pipeline del giro, con il cancello scelto', async () => {
    const { run } = start()
    await screen.findByTestId('agentic-map')
    act(() => openSource(P, { type: 'pipeline', id: `${run.record.id}:g-piano` }))
    await waitFor(() => expect(useAgentic.getState().page[P]).toEqual({ type: 'pipeline', id: 'consegna', run: run.record.id, node: 'g-piano' }))
    expect(useWork.getState().pane[P]).toBe('agents')
    expect(await screen.findByTestId('inspector')).toHaveTextContent('Cancello g-piano')
  })
})
