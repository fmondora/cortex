// T7: agentic cooperation pipelines in the UI. Board with layout from the graph, a gate that waits
// (Approve / Reject), Start with confirmation if there are commands, questions.md (Keep the default /
// Answer), notary, «Read with AI» (proposal validated before Accept, Edit that revalidates, Discard),
// «Open» from Attention and «Running». Fake in-memory backend with the same JSON samples as Rust
// (`ipc-samples/`).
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
    // As in Rust: the pipeline's view and the run are the same thing.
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
  it('Fonderia: order along the handoffs and columns from the graph, challenges excluded', () => {
    const p = fonderia()
    expect(orderOf(p).map((n) => n.id).slice(0, 3)).toEqual(['plan', 'g-valida', 'eng'])
    const at = Object.fromEntries(layout(p).map((x) => [x.node.id, x]))
    expect(at.plan.col).toBe(0)
    expect(at.eng.col).toBe(2)
    // ia and sec both receive from eng: same column, different rows.
    expect(at.ia.col).toBe(at.sec.col)
    expect(at.ia.row).not.toBe(at.sec.row)
    // ops waits for g-ux and g-sec: it comes after both.
    expect(at.ops.col).toBeGreaterThan(Math.max(at['g-ux'].col, at['g-sec'].col))
    expect(at['g-costi'].col).toBe(Math.max(...layout(p).map((x) => x.col)))
  })

  it('removing a step stitches the handoffs; adding a step appends it', () => {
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

describe('pipeline page', () => {
  it('from the map: the Pipeline card opens the board with the running run and the waiting gate', async () => {
    const { be } = start()
    const card = await screen.findByTestId('card-pipelines')
    fireEvent.click(within(card).getByText('Prova consegna'))
    const board = await screen.findByTestId('pipeline-board')
    expect(be.api.loadPipeline).toHaveBeenCalledWith(P, 'consegna')
    expect(within(board).getByTestId('node-plan')).toHaveAttribute('data-state', 'done')
    expect(within(board).getByTestId('node-g-piano')).toHaveAttribute('data-state', 'gate')
    expect(within(board).getByTestId('node-g-piano')).toHaveTextContent('waits for you')
    expect(within(board).getByText('sicurezza')).toBeInTheDocument()
    expect(screen.getByTestId('where-now')).toHaveTextContent('“Cancello g-piano” waits for you')
    expect(screen.getByTestId('notary-check')).toHaveAttribute('data-ok', 'true')
    expect(screen.getByTestId('step-g-piano')).toHaveAttribute('data-state', 'gate')
  })

  it('Approve on the HITL gate goes through the engine', async () => {
    const { be, run } = start({ page: 'pipeline' })
    const actions = await screen.findByTestId('gate-actions-g-piano')
    fireEvent.click(within(actions).getByRole('button', { name: /Approve/ }))
    await waitFor(() => expect(be.api.gateDecision).toHaveBeenCalledWith(run.record.id, 'g-piano', 'approve', null))
    await waitFor(() => expect(screen.getByTestId('step-g-piano')).toHaveAttribute('data-state', 'done'))
  })

  it('Reject stops the run', async () => {
    const { be, run } = start({ page: 'pipeline' })
    const actions = await screen.findByTestId('gate-actions-g-piano')
    fireEvent.click(within(actions).getByRole('button', { name: /Reject/ }))
    await waitFor(() => expect(be.api.gateDecision).toHaveBeenCalledWith(run.record.id, 'g-piano', 'reject', null))
    await waitFor(() => expect(screen.getByTestId('step-g-piano')).toHaveAttribute('data-state', 'rejected'))
    expect(screen.queryByTestId('gate-actions-g-piano')).toBeNull()
  })

  it('Start asks for confirmation if the pipeline runs commands', async () => {
    const { be } = start({ page: 'pipeline', withRun: false })
    await screen.findByTestId('pipeline-board')
    fireEvent.click(screen.getByRole('button', { name: /Start/ }))
    const ask = screen.getByRole('group', { name: /Runs a command in the worktree: true/ })
    expect(be.api.startRun).not.toHaveBeenCalled()
    fireEvent.click(within(ask).getByRole('button', { name: 'Start' }))
    await waitFor(() => expect(be.api.startRun).toHaveBeenCalledWith(P, 'consegna', sample<PipelineView>('pipeline-view.json').hash, expect.any(Function)))
    await waitFor(() => expect(screen.getByTestId('node-g-piano')).toHaveAttribute('data-state', 'gate'))
  })

  it('questions.md: Keep the default and Answer', async () => {
    const { be } = start({ page: 'pipeline' })
    const qs = await screen.findByTestId('questions')
    expect(qs).toHaveTextContent('1 blocking')
    fireEvent.click(within(qs).getByRole('button', { name: 'Keep the default' }))
    await waitFor(() => expect(be.api.answerQuestion).toHaveBeenCalledWith(P, 'consegna', 'q1', null))
    await waitFor(() => expect(qs).toHaveTextContent('Kept the default'))
    expect(qs).toHaveTextContent('none open')
  })

  it('the chosen node shows who it is, what it receives and who challenges it', async () => {
    start({ page: 'pipeline' })
    // T22e: an agent's node opens its popover; the Inspector is behind «More details».
    fireEvent.click(await screen.findByTestId('node-eng'))
    fireEvent.click(within(await screen.findByTestId('agent-popover')).getByRole('button', { name: 'More details' }))
    const insp = await screen.findByTestId('inspector')
    expect(insp).toHaveTextContent('edits files in the worktree')
    expect(insp).toHaveTextContent('receives from')
    expect(insp).toHaveTextContent('challenged by')
    expect(insp).toHaveTextContent('check ON')
  })

  it('notary with a broken chain: it says so', async () => {
    const { be, run } = start({ page: 'pipeline' })
    run.check = { ok: false, entries: 2, brokenAt: 3, problem: 'Entry 3 was altered: its hash does not add up.' }
    be.pipes.runs.set(run.record.id, run)
    await screen.findByTestId('notary')
    fireEvent.click(screen.getByRole('button', { name: 'Verify' }))
    await waitFor(() => expect(screen.getByTestId('notary-check')).toHaveAttribute('data-ok', 'false'))
    expect(screen.getByTestId('notary-check')).toHaveTextContent('altered')
  })
})

describe("Read with AI", () => {
  it('from the map: files read, inventory, valid proposal, weaknesses; Accept saves and opens the pipeline', async () => {
    const { be } = start()
    const card = await screen.findByTestId('card-pipelines')
    fireEvent.click(within(card).getByRole('button', { name: /Read with AI/ }))
    const page = await screen.findByTestId('read-with-ai')
    await waitFor(() => expect(be.api.inferPipeline).toHaveBeenCalledWith(P, expect.any(Function)))
    const files = await within(page).findByTestId('read-files')
    expect(files).toHaveTextContent('CLAUDE.md')
    expect(within(page).getByTestId('inventory')).toHaveTextContent('AICyberSec')
    expect(within(page).getByTestId('weaknesses')).toHaveTextContent('AIUxer non riceve consegne')
    const prop = within(page).getByTestId('proposal')
    expect(prop).toHaveAttribute('data-valid', 'true')
    expect(prop).toHaveTextContent('ids kept')
    // Updating an existing pipeline: confirmation before writing.
    fireEvent.click(within(page).getByRole('button', { name: /Accept/ }))
    fireEvent.click(within(screen.getByRole('group', { name: /Replaces the pipeline/ })).getByRole('button', { name: 'Accept' }))
    await waitFor(() => expect(be.api.savePipeline).toHaveBeenCalled())
    expect(be.pipes.saved[0].pipeline.id).toBe('fonderia-cloudflare')
    await waitFor(() => expect(useAgentic.getState().page[P]).toEqual({ type: 'pipeline', id: 'fonderia-cloudflare' }))
  })

  it('T9: an installed marketplace agent is local in the inventory and on the board, never «remote» or «missing»', async () => {
    const { be } = start()
    const prop = sample<PipelineProposal>('proposal.json')
    prop.inventory = prop.inventory.map((x) => (x.id === 'AIFinOps' ? { ...x, path: '~/.claude/plugins/cache/bottega/finops/1.0.0/agents/AIFinOps.md', plugin: 'finops@bottega', origin: 'marketplace', location: 'local' } : x))
    be.pipes.proposals.set(P, prop)
    const card = await screen.findByTestId('card-pipelines')
    fireEvent.click(within(card).getByRole('button', { name: /Read with AI/ }))
    const page = await screen.findByTestId('read-with-ai')
    const inv = await within(page).findByTestId('inventory')
    const fin = within(inv).getByText('AIFinOps').closest('li')!
    expect(within(fin).getByTestId('origin-badge')).toHaveTextContent('from marketplace bottega · local')
    expect(within(page).getByTestId('proposal')).toHaveAttribute('data-valid', 'true')
    const node = within(page).getByTestId('node-fin')
    expect(node).toHaveAttribute('data-origin', 'from marketplace bottega · local')
    expect(node).not.toHaveTextContent('missing agent')
    expect(page.textContent).not.toMatch(/remote|not found/)
  })

  it('Edit revalidates; with problems Accept stays disabled', async () => {
    const { be } = start({ page: 'read' })
    const page = await screen.findByTestId('read-with-ai')
    await within(page).findByTestId('proposal')
    be.pipes.issues.set('fonderia-cloudflare', [{ node: 'sec', message: 'Le consegne fanno un giro: sec → plan → sec.' }])
    fireEvent.click(within(page).getByRole('button', { name: /Edit/ }))
    fireEvent.click(within(page).getByRole('button', { name: 'Remove Validatore del piano' }))
    await waitFor(() => expect(be.api.validatePipeline).toHaveBeenCalled())
    const issues = await within(page).findByTestId('proposal-issues')
    expect(issues).toHaveTextContent('fanno un giro')
    expect(within(page).getByTestId('proposal')).toHaveAttribute('data-valid', 'false')
    expect(within(page).getByRole('button', { name: /Accept/ })).toBeDisabled()
    expect(be.api.savePipeline).not.toHaveBeenCalled()
  })

  it('Discard writes nothing', async () => {
    const { be } = start({ page: 'read' })
    const page = await screen.findByTestId('read-with-ai')
    await within(page).findByTestId('proposal')
    fireEvent.click(within(page).getByRole('button', { name: /Discard/ }))
    expect(await within(page).findByText('Proposal discarded')).toBeInTheDocument()
    expect(be.api.savePipeline).not.toHaveBeenCalled()
  })

  it('a failed reading says so', async () => {
    const { be } = start({ page: 'read' })
    be.pipes.proposals.clear()
    act(() => void usePipelines.getState().read(P))
    expect(await screen.findByText('The reading failed.')).toBeInTheDocument()
  })
})

describe('Open from Attention and «Running»', () => {
  it("a waiting gate leads to the run's pipeline, with the gate chosen", async () => {
    const { run } = start()
    await screen.findByTestId('agentic-map')
    act(() => openSource(P, { type: 'pipeline', id: `${run.record.id}:g-piano` }))
    await waitFor(() => expect(useAgentic.getState().page[P]).toEqual({ type: 'pipeline', id: 'consegna', run: run.record.id, node: 'g-piano' }))
    expect(useWork.getState().pane[P]).toBe('agents')
    expect(await screen.findByTestId('inspector')).toHaveTextContent('Cancello g-piano')
  })
})
