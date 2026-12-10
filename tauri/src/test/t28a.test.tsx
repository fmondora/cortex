// T28a (I29): the area activity dot in bar 1. The pure state function per state and precedence, the
// rendered tile (tone, tooltip, only its area), the click to «Running» filtered on the area with
// «Show all», reduced motion for areas and bots, the dot following the events, and no extra IPC
// while idle. Fake backend only.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import App from '../App'
import { StatusDot } from '../bots/BotIcon'
import type { Attention, ProjectQueue, RunningItem, SessionView } from '../ipc/types'
import { areaActivity, areaActivitySummary, type AreaSources } from '../shell/areaActivity'
import { useAttention } from '../state/attention'
import { useBots } from '../state/bots'
import { L } from '../ui/labels'
import { attention, fakeBackend, makeBoot, makeBot, resetStore, runningItem, sessionView, THREE } from './helpers'

const [ALFA, BETA] = THREE

beforeEach(resetStore)
afterEach(() => vi.useRealTimers())

const src = (over: Partial<AreaSources> = {}): AreaSources => ({ running: [], attentions: [], sessions: {}, queues: {}, ...over })
const tone = (over: Partial<AreaSources> = {}, id = ALFA.id) => areaActivity(id, src(over)).tone
const sessionRun = (id: string, area = ALFA.id, title = 'Fix round · Agente finto') => runningItem('session', id, { projectId: area, title })
const ask = (id: string, area = ALFA.id, extra: Partial<Attention> = {}) => attention(id, { projectId: area, title: `Claude Code ${id} asks you`, ...extra })
const queue = (queued: number, running = 0): ProjectQueue => ({ running, max: 2, queued })
const sessions = (...v: SessionView[]) => ({ [ALFA.id]: { sessions: v } })

describe('areaActivity: one state per area', () => {
  it('idle: no tone, empty tooltip', () => {
    const a = areaActivity(ALFA.id, src())
    expect(a.tone).toBeNull()
    expect(areaActivitySummary(a)).toBe('')
  })

  it('a Session agent running: green (from Running, or from the Session before the event)', () => {
    expect(tone({ running: [sessionRun('S1')] })).toBe('running')
    expect(tone({ sessions: sessions(sessionView('S1', ALFA.id, { status: 'running' }, { agentRunning: true })) })).toBe('running')
  })

  it('every running kind lights the area, a check too', () => {
    for (const k of ['chatTurn', 'terminal', 'session', 'bot', 'pipeline', 'check'] as RunningItem['kind'][]) {
      expect(tone({ running: [runningItem(k, 'X', { projectId: ALFA.id })] })).toBe('running')
    }
  })

  it('only waiting for you: red (an open Attention: a Session ready for review raises one)', () => {
    expect(tone({ attentions: [ask('A1')] })).toBe('wants')
    const ready = ask('A2', ALFA.id, { kind: 'sessionReady', title: 'Docs is ready for review', source: { type: 'session', id: 'S1' } })
    expect(tone({ attentions: [ready], sessions: sessions(sessionView('S1', ALFA.id, { status: 'waiting' })) })).toBe('wants')
  })

  it('a waiting Session whose Attention you have seen does not keep the area red', () => {
    // Same answer whether or not the area's Sessions are loaded.
    expect(tone({ sessions: sessions(sessionView('S1', ALFA.id, { status: 'waiting' })) })).toBeNull()
    expect(tone({})).toBeNull()
  })

  it('info, resolved and quiet Attentions do not ask', () => {
    expect(tone({ attentions: [ask('A1', ALFA.id, { kind: 'info' })] })).toBeNull()
    expect(tone({ attentions: [ask('A1', ALFA.id, { resolvedAt: '2026-12-05T11:00:00Z' })] })).toBeNull()
    expect(tone({ attentions: [ask('A1', ALFA.id, { quiet: true })] })).toBeNull()
  })

  it('only queued: amber', () => {
    expect(tone({ queues: { [ALFA.id]: queue(2) } })).toBe('queued')
    expect(tone({ queues: { [ALFA.id]: queue(0, 1) } })).toBeNull()
  })

  it('precedence: red > green > amber', () => {
    const red = { attentions: [ask('A1')] }
    const green = { running: [sessionRun('S1')] }
    const amber = { queues: { [ALFA.id]: queue(1) } }
    expect(tone({ ...red, ...green })).toBe('wants')
    expect(tone({ ...green, ...amber })).toBe('running')
    expect(tone({ ...red, ...amber })).toBe('wants')
    expect(tone({ ...red, ...green, ...amber })).toBe('wants')
  })

  it("another area's items do not light this area; ids match in any case", () => {
    const other = {
      running: [sessionRun('S1', BETA.id)],
      attentions: [ask('A1', BETA.id)],
      sessions: { [BETA.id]: { sessions: [sessionView('S2', BETA.id, { status: 'running' }, { agentRunning: true })] } },
      queues: { [BETA.id]: queue(3) },
    }
    expect(tone(other)).toBeNull()
    expect(tone(other, BETA.id)).toBe('wants')
    expect(tone({ running: [sessionRun('S1', ALFA.id.toLowerCase())] })).toBe('running')
  })

  it('the tooltip lists what runs, waits and is queued, with counts', () => {
    const a = areaActivity(
      ALFA.id,
      src({
        running: [sessionRun('S1'), runningItem('terminal', 'T1', { projectId: ALFA.id, title: 'Claude Code' }), runningItem('check', 'C1', { projectId: ALFA.id, title: 'Check lint' })],
        attentions: [ask('A2', ALFA.id, { kind: 'sessionReady', title: 'Docs is ready for review' })],
        queues: { [ALFA.id]: queue(1) },
      }),
    )
    expect(areaActivitySummary(a)).toBe('3 running: Session “Fix round · Agente finto”, terminal Claude Code, check “lint” · 1 waiting for you: Docs is ready for review · 1 queued')
  })
})

const tile = (name: string) => screen.getAllByTestId('project-tile').find((t) => t.getAttribute('data-label') === name)!.parentElement!
const dotOf = (name: string) => within(tile(name)).queryByTestId('area-dot')

async function boot(running: RunningItem[] = [], attentions: Attention[] = [], sessionsInit: SessionView[] = []) {
  const be = fakeBackend(makeBoot(), [], sessionsInit, attentions, running)
  render(<App api={be.api} />)
  await screen.findAllByTestId('project-tile')
  return be
}

describe('the dot on the area tile', () => {
  it('idle: no dot on any area', async () => {
    await boot()
    await waitFor(() => expect(useAttention.getState().api).not.toBeNull())
    expect(screen.queryAllByTestId('area-dot')).toHaveLength(0)
  })

  it('running: green, pulsing only with motion allowed, on its area only, with the tooltip', async () => {
    await boot([sessionRun('S1')])
    await waitFor(() => expect(dotOf('alfa')).not.toBeNull())
    const dot = dotOf('alfa')!
    expect(dot).toHaveAttribute('data-tone', 'running')
    expect(dot).toHaveClass('motion-safe:animate-pulse')
    expect(dot).not.toHaveClass('animate-pulse')
    expect(dotOf('beta')).toBeNull()
    const button = within(tile('alfa')).getByTestId('area-dot-button')
    expect(button).toHaveAttribute('title', 'alfa: 1 running: Session “Fix round · Agente finto”')
    expect(button).toHaveAccessibleName('alfa: 1 running: Session “Fix round · Agente finto”. Open Running for alfa')
    expect(within(tile('alfa')).getByTestId('project-tile')).toHaveAttribute('title', 'alfa · 1 running: Session “Fix round · Agente finto”')
  })

  it('waiting for you: red and steady; queued: amber and steady', async () => {
    await boot([], [ask('A1', BETA.id)])
    await waitFor(() => expect(dotOf('beta')).not.toBeNull())
    expect(dotOf('beta')).toHaveAttribute('data-tone', 'wants')
    expect(dotOf('beta')!.className).not.toContain('animate-pulse')
    act(() => useBots.setState({ queues: { [ALFA.id]: queue(2) } }))
    expect(dotOf('alfa')).toHaveAttribute('data-tone', 'queued')
    expect(dotOf('alfa')!.className).not.toContain('animate-pulse')
  })

  it("every area's bot queue is read at start, not only the areas opened", async () => {
    const be = await boot()
    // beta is never opened; the missing folder is not asked.
    await waitFor(() => expect(be.api.projectBotQueue).toHaveBeenCalledWith(BETA.id))
    expect(new Set(be.api.projectBotQueue.mock.calls.map((c) => c[0]))).toEqual(new Set([ALFA.id, BETA.id]))
  })

  it('a missing folder keeps its mark, no dot', async () => {
    await boot([runningItem('terminal', 'T1', { projectId: THREE[2].id })])
    await waitFor(() => expect(useAttention.getState().running).toHaveLength(1))
    expect(within(tile('gamma mancante')).getByTestId('missing-mark')).toBeInTheDocument()
    expect(dotOf('gamma mancante')).toBeNull()
  })

  it('follows the events: on when a Session starts, off when it ends (no polling)', async () => {
    const be = await boot()
    await waitFor(() => expect(useAttention.getState().api).not.toBeNull())
    be.running.push(sessionRun('S1'))
    await act(() => useAttention.getState().loadRunning()) // what `running-changed` does
    expect(dotOf('alfa')).toHaveAttribute('data-tone', 'running')
    be.running.splice(0)
    await act(() => useAttention.getState().loadRunning())
    expect(dotOf('alfa')).toBeNull()
  })
})

describe('clicking the dot', () => {
  it('opens Running with only that area; «Show all» clears the filter; the tile still opens the area', async () => {
    await boot([sessionRun('S1'), runningItem('terminal', 'T9', { projectId: BETA.id, title: 'Codex' })])
    await waitFor(() => expect(dotOf('alfa')).not.toBeNull())
    fireEvent.click(within(tile('alfa')).getByTestId('area-dot-button'))
    expect(await screen.findByRole('heading', { name: 'Running in alfa' })).toBeInTheDocument()
    expect(screen.getAllByTestId('running-row')).toHaveLength(1)
    expect(screen.getByTestId('running-title')).toHaveTextContent('Fix round')
    fireEvent.click(screen.getByRole('button', { name: L.showAll }))
    expect(await screen.findByRole('heading', { name: L.running })).toBeInTheDocument()
    expect(screen.getAllByTestId('running-row')).toHaveLength(2)
    expect(screen.queryByTestId('running-show-all')).toBeNull()
    fireEvent.click(within(tile('alfa')).getByTestId('project-tile'))
    await waitFor(() => expect(screen.queryByRole('heading', { name: L.running })).toBeNull())
  })
})

describe('reduced motion', () => {
  it('the bot dot pulses only with motion allowed; its other tones are steady', () => {
    const { container, rerender } = render(<StatusDot v={makeBot(1, {}, { activity: 'running' })} />)
    const dot = () => container.querySelector('[data-testid="bot-dot"]')!
    expect(dot()).toHaveClass('motion-safe:animate-pulse')
    expect(dot()).not.toHaveClass('animate-pulse')
    rerender(<StatusDot v={makeBot(1, {}, { activity: 'queued' })} />)
    expect(dot().className).not.toContain('animate-pulse')
    rerender(<StatusDot v={makeBot(1, { paused: true }, { activity: 'running' })} />)
    expect(dot()).toHaveAttribute('data-tone', 'paused')
  })
})

describe('no extra IPC', () => {
  /** IPC calls made by the app over 10 s of fake time once it has settled. */
  async function idleCalls(running: RunningItem[]) {
    // Fake timers from the start (so every timer the app sets is under them), real time still flowing
    // for the boot's promises and `waitFor`.
    vi.useFakeTimers({ shouldAdvanceTime: true })
    const be = await boot(running)
    await waitFor(() => expect(useAttention.getState().running).toHaveLength(running.length))
    await act(async () => {
      await new Promise((r) => setTimeout(r, 50))
    })
    const total = () => Object.values(be.api).reduce((n, f) => n + (vi.isMockFunction(f) ? f.mock.calls.length : 0), 0)
    const before = total()
    await act(async () => {
      vi.advanceTimersByTime(10_000)
    })
    const after = total()
    vi.useRealTimers()
    return { calls: after - before, dots: screen.queryAllByTestId('area-dot').length }
  }

  it('over 10 s idle the IPC count is the same with and without the dot', async () => {
    const without = await idleCalls([])
    resetStore()
    cleanup()
    const withDot = await idleCalls([runningItem('terminal', 'T1', { projectId: ALFA.id, title: 'Claude Code' })])
    expect(without.dots).toBe(0)
    expect(withDot.dots).toBe(1)
    expect(withDot.calls).toBe(without.calls)
  })
})
