// T22e (I20): the pipeline board's States view, zoom and pan, the agent popover. Implicit state
// derivation and the declared states' history, validation warnings (shown, never blocking), the
// «Agents · States» toggle (remembered), zoom limits, shortcuts only with the board focused, Fit, the
// wheel around the pointer, the popover (open, close, focus, content from an agent file and a bot).
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import type { AgentDetail, AgenticMap, AppStateFile, NotaryEntry, Pipeline, PipelineProposal, PipelineView, RunView } from '../ipc/types'
import { useAgentic } from '../state/agentic'
import { usePipelines } from '../state/pipelines'
import { placeStateNow } from '../state/resume'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { afterId, currentState, DONE, nodeStates, START, stateHistory, stateModel } from '../pipelines/states'
import { clampZoom, fitView, percent, zoomAround, zoomIn, zoomOut } from '../pipelines/ZoomBoard'
import { mcpOf } from '../pipelines/AgentPopover'
import { emptyState, fakeBackend, makeBoot, makeBot, resetStore, THREE } from './helpers'

const A = THREE[0].id
const sample = <T,>(name: string): T => JSON.parse(readFileSync(join(process.cwd(), 'ipc-samples', name), 'utf8')) as T
const fixture = (rel: string): Pipeline => JSON.parse(readFileSync(join(process.cwd(), 'src-tauri/tests/fixtures/pipelines', rel), 'utf8')) as Pipeline
const fonderia = () => fixture('fonderia/.cortex/pipelines/fonderia-cloudflare/pipeline.json')
const fonderiaStates = () => fixture('fonderia-states/pipeline.json')
const BOT = makeBot(0, { name: 'Builder', role: 'Builds the worker.', agent: { provider: 'codex', model: 'qwen3-coder:30b' }, permissionMode: 'acceptEdits', enabledProjects: [A] })

type Opts = { state?: AppStateFile; view?: (v: PipelineView) => void; map?: (m: AgenticMap) => void }

function start(opts: Opts = {}) {
  const boot = makeBoot({ state: opts.state ?? { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'agents' } } } })
  const be = fakeBackend(boot, [], [], [], [], {}, [BOT])
  const map = sample<AgenticMap>('agentic-map.json')
  const m: AgenticMap = { ...map, placeId: A, pipelines: [{ id: 'consegna', name: 'Prova consegna', path: '.cortex/pipelines/consegna/pipeline.json', steps: 3, gates: 2 }] }
  opts.map?.(m)
  be.agentic.maps.set(A, m)
  const view = sample<PipelineView>('pipeline-view.json')
  view.warnings = []
  const run = sample<RunView>('run-view.json')
  view.current = run
  opts.view?.(view)
  be.pipes.runs.set(run.record.id, view.current ?? run)
  be.pipes.views.set(`${A}|consegna`, view)
  act(() => useApp.getState().init(boot, be.api))
  act(() => useAgentic.getState().setApi(be.api))
  act(() => usePipelines.getState().setApi(be.api))
  act(() => useWork.getState().setPane(A, 'agents'))
  act(() => useAgentic.getState().go(A, { type: 'pipeline', id: 'consegna' }))
  render(<Shell />)
  return { be, run }
}

beforeEach(() => resetStore())
afterEach(() => cleanup())

/* ---------- States: derivation and history ---------- */

describe('states model', () => {
  it('without states: Start, «after <node>» for each node, Done; parallel handoffs give several sources', () => {
    const p = fonderia()
    const m = stateModel(p)
    expect(m.implicit).toBe(true)
    expect(m.initial).toBe(START)
    expect(m.states.map((s) => s.label)).toEqual(['Start', 'after AIPlanner', 'after Validatore del piano', 'after AIEngineer', 'after AIInformationArchitect', 'after AIUxer', 'after Revisione dei flussi', 'after AICyberSec', 'after Sicurezza multiutente', 'after AIAgentOps', 'after Deploy di prova', 'after AIFinOps', 'after Budget mensile', 'Done'])
    const ops = m.transitions.find((t) => t.node === 'ops' && t.kind === 'pass')!
    expect(ops.from.sort()).toEqual([afterId('g-sec'), afterId('g-ux')])
    expect(m.transitions.find((t) => t.node === 'plan')).toEqual({ node: 'plan', from: [START], to: afterId('plan'), kind: 'pass' })
    expect(m.transitions.filter((t) => t.kind === 'end')).toEqual([{ node: 'g-costi', from: [afterId('g-costi')], to: DONE, kind: 'end' }])
  })

  it('implicit history and current state come from the passing entries of the run', () => {
    const v = sample<PipelineView>('pipeline-view.json')
    const run = sample<RunView>('run-view.json')
    const p = v.pipeline!
    expect(stateHistory(p, run).map((h) => h.to)).toEqual([afterId('plan')])
    expect(currentState(p, run)).toBe(afterId('plan'))
    expect(currentState(p, null)).toBeNull()
    const done: RunView = { ...run, record: { ...run.record, status: 'done', endedAt: '2026-12-07T11:00:00.000Z' } }
    expect(currentState(p, done)).toBe(DONE)
  })

  it('declared states: transitions from from/to/onReject, the history from the notary’s state field', () => {
    const p = fonderiaStates()
    const m = stateModel(p)
    expect(m.implicit).toBe(false)
    expect(m.initial).toBe('idea')
    expect(m.transitions.find((t) => t.node === 'g-valida' && t.kind === 'reject')).toEqual({ node: 'g-valida', from: ['planned'], to: 'idea', kind: 'reject' })
    expect(nodeStates(m, p.nodes.find((n) => n.id === 'g-valida')!)).toEqual({ input: ['planned'], output: ['validated'], reject: ['idea'] })
    const run = sample<RunView>('run-view.json')
    // «plan» (to: planned) passed but recorded no state: the run predates the states, nothing is current.
    expect(currentState(p, run)).toBeNull()
    expect(currentState(p, { ...run, notary: [run.notary[0], run.notary[2]] })).toBe('idea')
    const entry: NotaryEntry = { ...run.notary[1], nodeId: 'plan', state: { from: 'idea', to: 'planned' } }
    const moved: RunView = { ...run, notary: [run.notary[0], entry, run.notary[2]] }
    expect(stateHistory(p, moved).map((h) => [h.node, h.from, h.to, h.by])).toEqual([['plan', 'idea', 'planned', 'agente a1']])
    expect(currentState(p, moved)).toBe('planned')
  })
})

/* ---------- The view ---------- */

describe('the board', () => {
  it('validation warnings are shown and do not block Start', async () => {
    start({
      view: (v) => {
        v.warnings = [{ node: 'plan', message: '“plan”: to “nowhere” is not a declared state.' }]
        v.current = null
        v.runs = []
      },
    })
    const w = await screen.findByTestId('state-warnings')
    expect(w).toHaveTextContent('do not block a run')
    expect(w).toHaveTextContent('“nowhere” is not a declared state')
    const page = screen.getByTestId('pipeline-page')
    expect(within(page).getAllByRole('button', { name: /Start/ })[0]).not.toBeDisabled()
  })

  it('the «Agents · States» toggle shows the state diagram with the current state and the history, and is remembered', async () => {
    const fresh = (v: PipelineView) => {
      v.pipeline = { ...fonderiaStates(), id: 'consegna' }
      v.current!.notary = v.current!.notary.filter((e) => e.kind !== 'passo')
    }
    const { be } = start({ view: fresh })
    await screen.findByTestId('pipeline-board')
    expect(screen.getByTestId('board-mode-agents')).toHaveAttribute('aria-pressed', 'true')
    fireEvent.click(screen.getByTestId('board-mode-states'))
    const diagram = await screen.findByTestId('states-diagram')
    expect(screen.queryByTestId('pipeline-board')).toBeNull()
    expect(within(diagram).getByTestId('state-idea')).toHaveAttribute('data-current', 'true')
    expect(within(diagram).getByTestId('state-idea')).toHaveAccessibleName('Current state: Goal and constraints')
    expect(within(diagram).getByTestId('transition-plan')).toHaveTextContent('AIPlanner')
    expect(within(diagram).getByTestId('transition-g-valida-reject')).toBeInTheDocument()
    expect(screen.getByTestId('state-history')).toHaveTextContent('No state change yet')
    expect(usePipelines.getState().boards[`${A}|consegna`]).toEqual({ mode: 'states' })
    expect(placeStateNow(A).pipelineViews).toEqual({ consegna: { mode: 'states' } })
    await waitFor(() => expect(be.appState.projects[A]?.pipelineViews).toEqual({ consegna: { mode: 'states' } }))
    // A new launch with that state opens the States view.
    const state = structuredClone(be.appState)
    cleanup()
    resetStore()
    start({ state, view: fresh })
    expect(await screen.findByTestId('states-diagram')).toBeInTheDocument()
    expect(screen.getByTestId('board-mode-states')).toHaveAttribute('aria-pressed', 'true')
  })

  it('the history lists each transition with when, which agent and the outcome', async () => {
    start({
      view: (v) => {
        v.pipeline = { ...fonderiaStates(), id: 'consegna' }
        const r = v.current!
        r.notary[1] = { ...r.notary[1], nodeId: 'plan', outcome: 'done', by: 'agent AIPlanner', state: { from: 'idea', to: 'planned' } }
      },
    })
    fireEvent.click(await screen.findByTestId('board-mode-states'))
    const rows = await screen.findAllByTestId('state-history-row')
    expect(rows).toHaveLength(1)
    expect(rows[0]).toHaveTextContent('AIPlanner')
    expect(rows[0]).toHaveTextContent('done')
    expect(rows[0]).toHaveTextContent('Goal and constraints → Plan written')
    expect(screen.getByTestId('state-planned')).toHaveAttribute('data-current', 'true')
    expect(screen.getByTestId('state-idea')).toHaveAttribute('data-visited', 'true')
  })
})

/* ---------- Zoom and pan ---------- */

describe('zoom', () => {
  it('pure limits, steps, zoom around a point and Fit', () => {
    expect(clampZoom(9)).toBe(4)
    expect(clampZoom(0.01)).toBe(0.25)
    expect(zoomIn(1)).toBe(1.1)
    expect(zoomIn(4)).toBe(4)
    expect(zoomOut(0.25)).toBe(0.25)
    // The point under the pointer stays still.
    const v = zoomAround({ z: 1, x: 10, y: 20 }, 2, 110, 120)
    expect(v).toEqual({ z: 2, x: -90, y: -80 })
    expect(110 - (110 - v.x) / 1 / 2).toBe(10)
    expect(fitView(1000, 400, 532, 432)).toEqual({ z: 0.5, x: 16, y: 116 })
    expect(fitView(100, 100, 800, 600).z).toBe(1)
  })

  const layer = () => screen.getByTestId('pipeline-board-layer')
  const pct = () => Number(screen.getByTestId('pipeline-board').dataset.zoom)

  it('buttons stop at 25 % and 400 %; the percent button goes back to 100 %', async () => {
    start()
    await screen.findByTestId('pipeline-board')
    const plus = screen.getByRole('button', { name: 'Zoom in' })
    for (let i = 0; i < 20; i++) fireEvent.click(plus)
    expect(pct()).toBe(400)
    expect(plus).toBeDisabled()
    expect(layer().style.transform).toContain('scale(4)')
    const minus = screen.getByRole('button', { name: 'Zoom out' })
    for (let i = 0; i < 30; i++) fireEvent.click(minus)
    expect(pct()).toBe(25)
    expect(minus).toBeDisabled()
    fireEvent.click(screen.getByRole('button', { name: 'Back to 100 %' }))
    expect(pct()).toBe(100)
  })

  it('⌘+ ⌘− ⌘0 work only while the board has focus, and nothing else sees them', async () => {
    start()
    const board = await screen.findByTestId('pipeline-board')
    // Focus elsewhere: the board does not react and the event is left alone.
    const outside = fireEvent.keyDown(document.body, { key: '=', metaKey: true })
    expect(outside).toBe(true)
    expect(pct()).toBe(100)
    board.focus()
    let seen = 0
    const spy = () => seen++
    window.addEventListener('keydown', spy)
    expect(fireEvent.keyDown(board, { key: '=', metaKey: true })).toBe(false)
    expect(pct()).toBe(110)
    fireEvent.keyDown(board, { key: '+', metaKey: true })
    expect(pct()).toBe(125)
    fireEvent.keyDown(board, { key: '-', metaKey: true })
    expect(pct()).toBe(110)
    // From a focused node too.
    fireEvent.keyDown(screen.getByTestId('node-plan'), { key: '0', metaKey: true })
    expect(pct()).toBe(100)
    window.removeEventListener('keydown', spy)
    expect(seen).toBe(0)
  })

  it('Fit fits the board in the viewport; the wheel zooms around the pointer; the zoom is remembered', async () => {
    const { be } = start()
    const board = await screen.findByTestId('pipeline-board')
    Object.defineProperty(board, 'clientWidth', { configurable: true, value: 300 })
    Object.defineProperty(board, 'clientHeight', { configurable: true, value: 260 })
    fireEvent.click(screen.getByRole('button', { name: 'Fit' }))
    const fit = pct()
    expect(fit).toBeLessThan(100)
    expect(fit).toBeGreaterThanOrEqual(25)
    expect(layer().style.transform).toMatch(/scale\(0\.\d+\)/)
    fireEvent.wheel(board, { deltaY: -400, clientX: 50, clientY: 40 })
    expect(pct()).toBeGreaterThan(fit)
    const z = pct()
    await waitFor(() => expect(be.appState.projects[A]?.pipelineViews?.consegna?.zoom).toBe(z))
  })

  it('dragging the background pans; dragging from a node does not', async () => {
    start()
    const board = await screen.findByTestId('pipeline-board')
    fireEvent.mouseDown(screen.getByTestId('node-plan'), { button: 0, clientX: 10, clientY: 10 })
    fireEvent.mouseMove(window, { clientX: 60, clientY: 30 })
    fireEvent.mouseUp(window)
    expect(layer().style.transform).toContain('translate(0px, 0px)')
    fireEvent.mouseDown(board, { button: 0, clientX: 10, clientY: 10 })
    fireEvent.mouseMove(window, { clientX: 60, clientY: 30 })
    fireEvent.mouseUp(window)
    expect(layer().style.transform).toContain('translate(50px, 20px)')
  })
})

/* ---------- The agent popover ---------- */

describe('agent popover', () => {
  const withAgent = (m: AgenticMap) => {
    m.agents = [{ ...m.agents[0], name: 'a1', path: '.claude/agents/a1.md', description: 'Writes the plan and keeps spec.md alive.', model: 'sonnet', tools: ['Read', 'Grep', 'mcp__cloudflare-docs__search'], permission: 'plan', platforms: ['claude'] }, ...m.agents]
  }

  it('opens on click, traps focus, closes with Esc and gives focus back to the node', async () => {
    start({ map: withAgent })
    const node = await screen.findByTestId('node-plan')
    fireEvent.click(node)
    const pop = await screen.findByTestId('agent-popover')
    expect(pop).toHaveAttribute('role', 'dialog')
    await waitFor(() => expect(pop.contains(document.activeElement)).toBe(true))
    // Tab from the last focusable goes back to the first: the focus stays inside.
    const items = within(pop).getAllByRole('button')
    items[items.length - 1].focus()
    fireEvent.keyDown(pop, { key: 'Tab' })
    expect(document.activeElement).toBe(items[0])
    fireEvent.keyDown(pop, { key: 'Tab', shiftKey: true })
    expect(document.activeElement).toBe(items[items.length - 1])
    fireEvent.keyDown(pop, { key: 'Escape' })
    expect(screen.queryByTestId('agent-popover')).toBeNull()
    expect(document.activeElement).toBe(node)
    // A gate opens the Inspector, not the popover.
    fireEvent.click(screen.getByTestId('node-g-piano'))
    expect(screen.queryByTestId('agent-popover')).toBeNull()
    expect(await screen.findByTestId('inspector')).toHaveTextContent('Cancello g-piano')
  })

  it('Enter on a focused node opens it; a click outside closes it; a second click on the node toggles it', async () => {
    start({ map: withAgent })
    const node = await screen.findByTestId('node-plan')
    node.focus()
    fireEvent.keyDown(node, { key: 'Enter' })
    expect(await screen.findByTestId('agent-popover')).toBeInTheDocument()
    fireEvent.mouseDown(screen.getByTestId('timeline'))
    expect(screen.queryByTestId('agent-popover')).toBeNull()
    expect(document.activeElement).toBe(node)
    fireEvent.click(node)
    expect(await screen.findByTestId('agent-popover')).toBeInTheDocument()
    fireEvent.mouseDown(node)
    fireEvent.click(node)
    expect(screen.queryByTestId('agent-popover')).toBeNull()
  })

  it('content from the agent file: description, platform and model, permission, tools, MCP, source, role and run', async () => {
    const detail = sample<AgentDetail>('agent-detail.json')
    const { be } = start({ map: withAgent })
    be.agentic.details.set(`${A}|.claude/agents/a1.md`, { ...detail, agent: { ...detail.agent, name: 'a1', path: '.claude/agents/a1.md' }, fields: [{ key: 'mcpServers', value: 'cloudflare-docs, github' }] })
    fireEvent.click(await screen.findByTestId('node-plan'))
    const pop = await screen.findByTestId('agent-popover')
    const facts = within(pop).getByTestId('popover-facts')
    expect(facts).toHaveTextContent('Writes the plan and keeps spec.md alive.')
    expect(facts).toHaveTextContent('Platform' + 'Claude')
    expect(facts).toHaveTextContent('sonnet')
    expect(facts).toHaveTextContent('Permission mode' + 'plan')
    expect(facts).toHaveTextContent('ReadGrep')
    await waitFor(() => expect(facts).toHaveTextContent('MCP servers' + 'cloudflare-docsgithub'))
    expect(facts).toHaveTextContent('.claude/agents/a1.md')
    const role = within(pop).getByTestId('popover-role')
    expect(role).toHaveTextContent('Input states' + 'Start')
    expect(role).toHaveTextContent('Output states' + 'after a1')
    expect(role).toHaveTextContent('Feeds gates' + 'Cancello g-piano')
    expect(within(pop).getByTestId('popover-run')).toHaveTextContent('done')
    // «Open» leads to the agent's page; «More details» to the Inspector.
    fireEvent.click(within(pop).getByRole('button', { name: 'More details' }))
    expect(await screen.findByTestId('inspector')).toBeInTheDocument()
    expect(screen.queryByTestId('agent-popover')).toBeNull()
  })

  it('content from a bot: platform, model and permission mode from bot.json, Open selects the bot', async () => {
    start({
      view: (v) => {
        const p = v.pipeline!
        p.nodes[0] = { kind: 'step', id: 'plan', actor: { type: 'bot', botId: BOT.config.id }, role: 'Builds' }
      },
    })
    const node = await screen.findByTestId('node-plan')
    await waitFor(() => expect(node).toHaveTextContent('Builder'))
    fireEvent.click(node)
    const facts = within(await screen.findByTestId('agent-popover')).getByTestId('popover-facts')
    expect(facts).toHaveTextContent('Builds the worker.')
    expect(facts).toHaveTextContent('Platform' + 'Codex')
    expect(facts).toHaveTextContent('qwen3-coder:30b')
    expect(facts).toHaveTextContent('Permission mode' + 'Accept edits')
    expect(facts).toHaveTextContent('bot.json · Builder')
    fireEvent.click(within(facts).getByRole('button', { name: 'Open' }))
    expect(useApp.getState().selection).toEqual({ kind: 'bot', id: BOT.config.id })
  })

  it('MCP servers from mcp__ tools and the mcpServers key', () => {
    expect(mcpOf(['Read', 'mcp__docs__search', 'mcp__docs__read', 'mcp__gh__pr'])).toEqual(['docs', 'gh'])
    expect(mcpOf([], '["one", "two"]')).toEqual(['one', 'two'])
  })
})

/* ---------- After the review ---------- */

describe('after the review', () => {
  const layer = () => screen.getByTestId('pipeline-board-layer')
  const pct = () => Number(screen.getByTestId('pipeline-board').dataset.zoom)

  it('a step corrected after a challenge does not move the current state backwards', () => {
    const v = sample<PipelineView>('pipeline-view.json')
    const run = sample<RunView>('run-view.json')
    const step = (seq: number, nodeId: string, outcome: string): NotaryEntry => ({ ...run.notary[1], seq, nodeId, outcome })
    const corrected: RunView = { ...run, notary: [run.notary[0], step(2, 'plan', 'done'), step(3, 'eng', 'done'), step(4, 'sec', 'done'), step(5, 'eng', 'corrected')] }
    expect(stateHistory(v.pipeline!, corrected).map((h) => h.to)).toEqual([afterId('plan'), afterId('eng'), afterId('sec')])
    expect(currentState(v.pipeline!, corrected)).toBe(afterId('sec'))
  })

  it('a run that predates the declared states highlights nothing and says so', async () => {
    start({ view: (v) => (v.pipeline = { ...fonderiaStates(), id: 'consegna' }) })
    fireEvent.click(await screen.findByTestId('board-mode-states'))
    const diagram = await screen.findByTestId('states-diagram')
    expect(diagram.querySelector('[data-current]')).toBeNull()
    expect(diagram.querySelector('[data-visited]')).toBeNull()
    expect(screen.getByTestId('state-history-empty')).toHaveTextContent('started before the pipeline declared its states')
  })

  it('a node that leaves its state as it is still has its label in the States view', async () => {
    start({
      view: (v) => {
        const p = { ...fonderiaStates(), id: 'consegna' }
        p.nodes = p.nodes.map((n) => (n.id === 'ia' ? { ...n, to: n.from } : n))
        v.pipeline = p
      },
    })
    fireEvent.click(await screen.findByTestId('board-mode-states'))
    const diagram = await screen.findByTestId('states-diagram')
    expect(within(diagram).getByTestId('transition-ia')).toHaveTextContent('AIInformationArchitect')
  })

  it('a WebKit pinch (gesturestart / gesturechange) zooms; a gesture is remembered when it settles, not on every tick', async () => {
    const { be } = start()
    const board = await screen.findByTestId('pipeline-board')
    const gesture = (type: string, scale: number) => {
      const e = new Event(type, { bubbles: true, cancelable: true })
      Object.assign(e, { scale, clientX: 0, clientY: 0 })
      act(() => void board.dispatchEvent(e))
      return e
    }
    expect(gesture('gesturestart', 1).defaultPrevented).toBe(true)
    gesture('gesturechange', 1.5)
    expect(pct()).toBe(150)
    gesture('gesturechange', 2)
    expect(pct()).toBe(200)
    gesture('gestureend', 2)
    expect(usePipelines.getState().boards[`${A}|consegna`]?.zoom).toBeUndefined()
    await waitFor(() => expect(usePipelines.getState().boards[`${A}|consegna`]?.zoom).toBe(200))
    await waitFor(() => expect(be.appState.projects[A]?.pipelineViews?.consegna?.zoom).toBe(200))
  })

  it('Fit gives exactly the fitted transform for the board and the viewport', async () => {
    start()
    const board = await screen.findByTestId('pipeline-board')
    Object.defineProperty(board, 'clientWidth', { configurable: true, value: 300 })
    Object.defineProperty(board, 'clientHeight', { configurable: true, value: 260 })
    fireEvent.click(screen.getByRole('button', { name: 'Fit' }))
    const want = fitView(parseFloat(layer().style.width), parseFloat(layer().style.height), 300, 260)
    expect(pct()).toBe(percent(want.z))
    expect(layer().style.transform).toBe(`translate(${want.x}px, ${want.y}px) scale(${want.z})`)
  })

  it('a step node says it opens a dialog and whether it is open; a gate stays a toggle', async () => {
    start()
    const node = await screen.findByTestId('node-plan')
    expect(node).toHaveAttribute('aria-haspopup', 'dialog')
    expect(node).toHaveAttribute('aria-expanded', 'false')
    expect(node).not.toHaveAttribute('aria-pressed')
    fireEvent.click(node)
    await screen.findByTestId('agent-popover')
    expect(node).toHaveAttribute('aria-expanded', 'true')
    expect(screen.getByTestId('node-g-piano')).toHaveAttribute('aria-pressed', 'false')
    expect(screen.getByTestId('pipeline-board')).toHaveAttribute('role', 'group')
  })

  it('the popover finds an agent by its file name too, and says «—» for what it cannot know', async () => {
    const detail = sample<AgentDetail>('agent-detail.json')
    const { be } = start({
      map: (m) => {
        m.agents = [{ ...m.agents[0], name: 'Planner', path: '.claude/agents/a1.md', description: 'Plans.', model: 'opus', tools: ['Read'], permission: 'plan', platforms: ['claude'] }, ...m.agents]
      },
    })
    be.agentic.details.set(`${A}|.claude/agents/a1.md`, { ...detail, agent: { ...detail.agent, name: 'Planner', path: '.claude/agents/a1.md' }, fields: [{ key: 'mcpServers', value: 'github' }] })
    fireEvent.click(await screen.findByTestId('node-plan'))
    const facts = within(await screen.findByTestId('agent-popover')).getByTestId('popover-facts')
    await waitFor(() => expect(facts).toHaveTextContent('MCP servers' + 'github'))
    cleanup()
    resetStore()
    start()
    fireEvent.click(await screen.findByTestId('node-sec'))
    const unknown = within(await screen.findByTestId('agent-popover')).getByTestId('popover-facts')
    expect(unknown).toHaveTextContent('Model' + '—')
    expect(unknown).not.toHaveTextContent('default')
  })

  it('«Read with AI» shows the proposed states, new ones and the removed ones', async () => {
    const { be } = start()
    const existing = fonderiaStates()
    const view = sample<PipelineView>('pipeline-view.json')
    be.pipes.views.set(`${A}|fonderia-cloudflare`, { ...view, pipeline: existing, current: null, runs: [] })
    const prop = sample<PipelineProposal>('proposal.json')
    prop.pipeline = { ...prop.pipeline!, states: [existing.states![0], existing.states![1], { id: 'shipped', label: 'Shipped' }] }
    be.pipes.proposals.set(A, prop)
    act(() => useAgentic.getState().go(A, { type: 'read' }))
    const box = await screen.findByTestId('proposal-states')
    await waitFor(() => expect(box.querySelector('[data-removed]')).not.toBeNull())
    const items = within(box).getAllByTestId('proposal-state')
    expect(items.slice(0, 3).map((x) => x.dataset.id)).toEqual(['idea', 'planned', 'shipped'])
    expect(items[2]).toHaveAttribute('data-new', 'true')
    expect(items[2]).toHaveTextContent('Shippednew')
    expect(items[0]).not.toHaveAttribute('data-new')
    expect(items.filter((x) => x.dataset.removed)).toHaveLength(existing.states!.length - 2)
  })
})
