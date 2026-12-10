// T12: «Running» says who started what (lines 1–3, clickable starter, grouping, badge tooltip),
// and a bot-started Session is a proposal with Approve and Reject.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import App from '../App'
import { groupByStarter, runningSummary, runningTitle, startedByText, whereText } from '../attention/model'
import type { RunningItem } from '../ipc/types'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { P } from '../ui/labels'
import { placeId } from '../bots/model'
import { attention, fakeBackend, makeBoot, makeBot, resetStore, runningItem, THREE } from './helpers'

beforeEach(resetStore)

const [ALFA] = THREE
const BOT = makeBot(1, { name: 'Reviewer' })
const BOT_ID = BOT.config.id

/** One item per start path, as Rust sends them (names resolved, workdir set). */
const ITEMS: RunningItem[] = [
  runningItem('terminal', 'T1', {
    projectId: ALFA.id,
    title: 'Claude Code',
    workdir: { kind: 'project', path: '/tmp/alfa', sessionSlug: null },
  }),
  runningItem('session', 'S1', {
    projectId: ALFA.id,
    title: '✦ Reviewer · fix the tests · Claude Code',
    startedBy: { type: 'bot', id: BOT_ID },
    startedByName: 'Reviewer',
    workdir: { kind: 'session', path: '/tmp/.cortex-worktrees/alfa/fix-the-tests', sessionSlug: 'fix-the-tests' },
  }),
  runningItem('terminal', 'T2', {
    projectId: ALFA.id,
    title: 'Spec T10 · Claude Code',
    startedBy: { type: 'chat', id: 'C1' },
    startedByName: 'Spec T10',
    workdir: { kind: 'project', path: '/tmp/alfa', sessionSlug: null },
  }),
  runningItem('bot', BOT_ID, {
    botId: BOT_ID,
    title: 'Reviewer · passo di una pipeline',
    startedBy: { type: 'pipeline', id: 'RUN1' },
    startedByName: 'Release, step 3',
  }),
  runningItem('bot', 'B2', {
    botId: BOT_ID,
    title: 'Reviewer · giro pianificato',
    startedBy: { type: 'schedule' },
    startedByName: '9:00',
  }),
  runningItem('pipeline', 'RUN1', {
    projectId: ALFA.id,
    title: 'Pipeline «Release»',
    workdir: { kind: 'project', path: '/tmp/alfa', sessionSlug: null },
  }),
]

describe('T12 model: who, what, where', () => {
  it('line 2 by starter, with generic names and never an id', () => {
    expect(ITEMS.map(startedByText)).toEqual([P.byYou, 'by bot Reviewer', 'from chat "Spec T10"', 'by pipeline Release, step 3', 'by the 9:00 schedule', P.byYou])
    expect(startedByText({ startedBy: { type: 'agent', id: 'x' }, startedByName: 'planner' })).toBe('by agent planner')
    expect(startedByText({ startedBy: { type: 'bot', id: 'B9' }, startedByName: 'a bot' })).toBe('by a bot')
    expect(startedByText({ startedBy: { type: 'bot', id: 'B9' }, startedByName: null })).not.toContain('B9')
  })

  it('line 1 never repeats «X · X»; line 3 says project and folder', () => {
    expect(runningTitle('Claude Code · Claude Code')).toBe('Claude Code')
    expect(runningTitle('T10 review · Claude Code')).toBe('T10 review · Claude Code')
    expect(whereText(ITEMS[0], 'alfa')).toBe(`alfa · ${P.projectFolder}`)
    expect(whereText(ITEMS[1], 'alfa')).toBe('alfa · cortex/fix-the-tests')
    expect(whereText(ITEMS[3])).toBe(P.botFolder)
  })

  it('grouping by starter with counts, and the badge summary', () => {
    expect(groupByStarter(ITEMS).map((g) => [g.label, g.items.length])).toEqual([
      ['You', 2],
      ['Bots', 1],
      ['Pipelines', 1],
      ['Schedules', 1],
      ['Other', 1],
    ])
    const two = [runningItem('terminal', 'A'), runningItem('terminal', 'B')]
    expect(runningSummary(two)).toBe('2 running: 2 terminals started by you')
    expect(runningSummary([...two, ITEMS[1]])).toBe('3 running: 2 terminals started by you; 1 Session started by bot Reviewer')
    expect(runningSummary([])).toBe('Nothing running')
  })
})

describe('T12 «Running» page', () => {
  async function openRunning(items: RunningItem[] = ITEMS) {
    const be = fakeBackend(makeBoot(), [], [], [], items, {}, [BOT])
    render(<App api={be.api} />)
    await screen.findAllByTestId('project-tile')
    const button = await screen.findByRole('button', { name: `Running: ${items.length}` })
    await waitFor(() => expect(button).toHaveAttribute('title', runningSummary(items)))
    fireEvent.click(button)
    await screen.findAllByTestId('running-row')
    return be
  }

  it('three lines per item, no «X · X», the badge tooltip', async () => {
    await openRunning()
    const rows = screen.getAllByTestId('running-row')
    expect(rows).toHaveLength(ITEMS.length)
    const line = (r: HTMLElement, id: string) => within(r).getByTestId(id).textContent ?? ''
    expect(line(rows[0], 'running-title')).toBe('Claude Code')
    expect(line(rows[0], 'running-starter')).toBe('by you')
    expect(line(rows[0], 'running-where')).toMatch(/^alfa · area folder · for .+/)
    expect(line(rows[1], 'running-starter')).toBe('by bot Reviewer')
    expect(line(rows[1], 'running-where')).toMatch(/^alfa · cortex\/fix-the-tests · for /)
    expect(line(rows[2], 'running-starter')).toBe('from chat "Spec T10"')
    expect(line(rows[3], 'running-starter')).toBe('by pipeline Release, step 3')
    expect(line(rows[3], 'running-where')).toMatch(/^bot folder · for /)
    expect(line(rows[4], 'running-starter')).toBe('by the 9:00 schedule')
    for (const r of rows) {
      const t = line(r, 'running-title')
      const parts = t.split(' · ')
      expect(new Set(parts).size, t).toBe(parts.length)
    }
    // The user starter is not a link; the others are.
    expect(within(rows[0]).getByTestId('running-starter').tagName).toBe('SPAN')
    expect(within(rows[1]).getByTestId('running-starter').tagName).toBe('BUTTON')
  })

  it('line 2 leads to the source: the bot, the chat, the pipeline run, the bot of a schedule', async () => {
    const be = await openRunning()
    const starter = (i: number) => within(screen.getAllByTestId('running-row')[i]).getByTestId('running-starter')
    fireEvent.click(starter(1))
    expect(useApp.getState().selection).toEqual({ kind: 'bot', id: BOT_ID })

    fireEvent.click(screen.getByRole('button', { name: /^Running/ }))
    fireEvent.click(starter(2))
    expect(useApp.getState().selection).toEqual({ kind: 'project', id: ALFA.id })
    expect(be.api.loadChat).toHaveBeenCalledWith(ALFA.id, 'C1')

    fireEvent.click(screen.getByRole('button', { name: /^Running/ }))
    fireEvent.click(starter(3))
    // The bot step has no project: the run's project comes from the pipeline item.
    expect(useApp.getState().selection).toEqual({ kind: 'project', id: ALFA.id })

    fireEvent.click(screen.getByRole('button', { name: /^Running/ }))
    fireEvent.click(starter(4))
    expect(useApp.getState().selection).toEqual({ kind: 'bot', id: BOT_ID })
  })

  it('grouping by starter, with counts', async () => {
    await openRunning()
    fireEvent.click(screen.getByRole('button', { name: 'Group by who started it' }))
    const groups = screen.getAllByTestId('running-group')
    expect(groups.map((g) => within(g).getByRole('heading').textContent)).toEqual(['You · 2', 'Bots · 1', 'Pipelines · 1', 'Schedules · 1', 'Other · 1'])
    expect(within(groups[1]).getByText('by bot Reviewer')).toBeInTheDocument()
  })
})

describe('T12 bot Session proposal in Attention', () => {
  it('shows Approve and Reject, each calling the right IPC', async () => {
    const proposal = (id: string) =>
      attention(id, {
        projectId: ALFA.id,
        botId: BOT_ID,
        kind: 'botProposal',
        source: { type: 'bot', id: `P-${id}` },
        title: 'Reviewer wants to start a Session in alfa: fix the tests',
        detail: 'Agent: claude. Sessions started by a bot wait for your approval, except in «Full access».',
        actions: ['approve', 'reject', 'open'],
      })
    const be = fakeBackend(makeBoot(), [], [], [proposal('A1'), proposal('A2')], [], {}, [BOT])
    render(<App api={be.api} />)
    await screen.findAllByTestId('project-tile')
    fireEvent.click(screen.getByRole('button', { name: /^Attention/ }))
    const cards = await screen.findAllByTestId('attention-card')
    expect(cards).toHaveLength(2)
    expect(cards[0]).toHaveTextContent('Reviewer wants to start a Session in alfa: fix the tests')
    expect(cards[0]).toHaveTextContent('Agent: claude')
    const approve = within(cards[0]).getByRole('button', { name: 'Approve' })
    expect(within(cards[0]).getByRole('button', { name: 'Reject' })).toBeInTheDocument()
    fireEvent.click(approve)
    await waitFor(() => expect(be.api.resolveAttention).toHaveBeenCalledWith(expect.stringMatching(/^A[12]$/), 'approve'))
    const approved = (be.api.resolveAttention as unknown as { mock: { calls: [string, string][] } }).mock.calls[0][0]
    const other = approved === 'A1' ? 'A2' : 'A1'
    const rest = await screen.findAllByTestId('attention-card')
    const card = rest.find((c) => within(c).queryByRole('button', { name: 'Reject' }))!
    fireEvent.click(within(card).getByRole('button', { name: 'Reject' }))
    await waitFor(() => expect(be.api.resolveAttention).toHaveBeenCalledWith(other, 'reject'))
  })
})

describe('T12 bot settings', () => {
  it('the mode card says Sessions wait for approval except in «Full access»', async () => {
    const be = fakeBackend(makeBoot(), [], [], [], [], {}, [BOT])
    render(<App api={be.api} />)
    await screen.findAllByTestId('project-tile')
    useApp.getState().select({ kind: 'bot', id: BOT_ID })
    useWork.getState().setPane(placeId(BOT_ID), 'settings')
    expect(await screen.findByTestId('sessions-wait')).toHaveTextContent(P.sessionsWaitForApproval)
  })
})

describe('I25: a bot shows its background run', () => {
  it('the bot pane lists its own background run (with Stop), not its chat turns nor other bots', async () => {
    const run = runningItem('bot', BOT_ID, { botId: BOT_ID, title: 'Reviewer · scheduled', startedBy: { type: 'schedule' } })
    const turn = runningItem('chatTurn', 'C9', { botId: BOT_ID, title: 'Chat «hello»' })
    const other = runningItem('bot', 'OTHER-BOT', { botId: 'OTHER-BOT', title: 'Other · scheduled' })
    const be = fakeBackend(makeBoot(), [], [], [], [run, turn, other], {}, [BOT])
    render(<App api={be.api} />)
    await screen.findAllByTestId('project-tile')
    useApp.getState().select({ kind: 'bot', id: BOT_ID })
    const strip = await screen.findByTestId('bot-runs')
    await waitFor(() => expect(within(strip).getAllByTestId('running-row')).toHaveLength(1))
    expect(within(strip).getByTestId('running-title')).toHaveTextContent('Reviewer · scheduled')
    expect(within(strip).getByRole('button', { name: 'Stop Reviewer · scheduled' })).toBeInTheDocument()
  })

  it('a bot chat turn works in the bot folder', () => {
    expect(whereText(runningItem('chatTurn', 'C9', { botId: BOT_ID }))).toBe(P.botFolder)
    expect(whereText(runningItem('chatTurn', 'C9'))).toBe('')
  })
})
