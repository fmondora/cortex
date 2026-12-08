// T5: bots as folders, UI side. Bar 1 (only pinned, working or wanting you), «All bots» (search and
// filter 50 bots in under 50 ms), «New bot» sheet (no project checked, unverified platforms
// disabled), checkboxes in sync with the project's bar and the queue row, silent Attention outside
// the badge.

import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import { badgeCount } from '../attention/model'
import { EMPTY_FILTER, filterBots, inRail, isStale, railBots } from '../bots/model'
import type { Attention, BootInfo, BotView } from '../ipc/types'
import { useBots } from '../state/bots'
import { useApp } from '../state/store'
import { fakeBackend, fiftyBots as fifty, makeBoot, makeBot, resetStore, THREE } from './helpers'

async function start(bots: BotView[] = [], boot: BootInfo = makeBoot(), attentions: Attention[] = []) {
  const back = fakeBackend(boot, [], [], attentions, [], {}, bots)
  act(() => useApp.getState().init(boot, back.api))
  render(<Shell />)
  await waitFor(() => expect(useBots.getState().load).not.toBeNull())
  return back
}

beforeEach(() => resetStore())

describe('bot: funzioni pure', () => {
  // Threshold unchanged (about 2 ms when run alone); an isolated spike (GC, a machine busy with the
  // parallel suite) repeats the measurement up to twice, as in bench.test.tsx.
  it('50 bots: filters and search in under 50 ms', { retry: 2 }, () => {
    const bots = fifty()
    const now = Date.parse('2026-12-07T10:00:00Z')
    const t0 = performance.now()
    const all = filterBots(bots, EMPTY_FILTER, now)
    const quality = filterBots(bots, { ...EMPTY_FILTER, group: 'Qualità' }, now)
    const onAlfa = filterBots(bots, { ...EMPTY_FILTER, project: THREE[0].id.toLowerCase() }, now)
    const found = filterBots(bots, { ...EMPTY_FILTER, query: 'rilegge DIFF' }, now)
    const active = filterBots(bots, { ...EMPTY_FILTER, state: 'active' }, now)
    const archived = filterBots(bots, { ...EMPTY_FILTER, state: 'archived' }, now)
    const stale = filterBots(bots, { ...EMPTY_FILTER, state: 'stale' }, now)
    for (let i = 0; i < 100; i++) filterBots(bots, { ...EMPTY_FILTER, query: `bot ${i % 50}` }, now)
    const ms = performance.now() - t0
    expect(ms).toBeLessThan(50)
    expect(all).toHaveLength(49)
    expect(all[0].config.pinned).toBe(true)
    expect(quality.every((b) => b.config.group === 'Qualità')).toBe(true)
    expect(onAlfa).toHaveLength(13)
    expect(found.map((b) => b.config.name)).toEqual(['Bot 07'])
    expect(active.map((b) => b.config.name)).toEqual(['Bot 03', 'Bot 05', 'Bot 09'])
    expect(archived.map((b) => b.config.name)).toEqual(['Bot 49'])
    expect(stale.map((b) => b.config.name)).toEqual(['Bot 13'])
  })

  it('bar 1 shows only pinned, working or wanting you', () => {
    const bots = fifty()
    const shown = railBots(bots).map((b) => b.config.name)
    // Pinned 0,10,20,30,40 (not 49: archived); working 3, queued 5, wants you 9, memory 11.
    expect(shown).toEqual(['Bot 00', 'Bot 10', 'Bot 20', 'Bot 30', 'Bot 40', 'Bot 03', 'Bot 05', 'Bot 09', 'Bot 11'])
    expect(inRail(makeBot(1, { pinned: true, archived: true }))).toBe(false)
  })

  it('idle for 3 weeks: only if not pinned and stopped', () => {
    const now = Date.parse('2026-12-07T10:00:00Z')
    expect(isStale(makeBot(1, {}, { lastActiveAt: '2026-11-15T10:00:00Z' }), now)).toBe(true)
    expect(isStale(makeBot(1, {}, { lastActiveAt: '2026-11-17T10:00:00Z' }), now)).toBe(false)
    expect(isStale(makeBot(1, { pinned: true }, { lastActiveAt: '2026-01-01T10:00:00Z' }), now)).toBe(false)
  })

  it('silent Attention does not count in the badge', () => {
    const base: Attention = { id: 'A', kind: 'memoryPending', title: 't', detail: '', urgent: false, createdAt: '2026-12-05T10:00:00Z', source: { type: 'memory', id: 'B' }, actions: ['approve', 'reject', 'open'] }
    expect(badgeCount([base, { ...base, id: 'B', quiet: true }, { ...base, id: 'C', kind: 'botFailed', urgent: true }])).toBe(2)
  })
})

describe('bot: interfaccia', () => {
  it('bar 1 with 50 bots shows only the right ones and «All (49)»', async () => {
    await start(fifty())
    await waitFor(() => expect(screen.getAllByTestId('bot-tile')).toHaveLength(9))
    expect(screen.getByTestId('all-bots')).toHaveTextContent('All (49)')
    // The dot: working, queued, wants you, pending memory; none for stopped pinned ones.
    expect(screen.getAllByTestId('bot-dot')).toHaveLength(4)
  })

  it('«All bots»: search, filter by group, pin and offer to archive', async () => {
    const back = await start(fifty())
    fireEvent.click(screen.getByTestId('all-bots'))
    expect(screen.getByRole('heading', { name: 'All bots (49)' })).toBeInTheDocument()
    expect(screen.getAllByTestId('bot-row')).toHaveLength(49)
    // The page's search time is measured in bots-bench.test.tsx (serially, with the benches).
    fireEvent.change(screen.getByLabelText('Search bots'), { target: { value: 'rilegge' } })
    await waitFor(() => expect(screen.getAllByTestId('bot-row')).toHaveLength(1))
    fireEvent.change(screen.getByLabelText('Search bots'), { target: { value: '' } })
    fireEvent.change(screen.getByLabelText('Group'), { target: { value: 'Ricerca' } })
    await waitFor(() => expect(screen.getAllByTestId('bot-row')).toHaveLength(16))
    fireEvent.change(screen.getByLabelText('Group'), { target: { value: '' } })
    fireEvent.change(screen.getByLabelText('State'), { target: { value: 'stale' } })
    await waitFor(() => expect(screen.getAllByTestId('bot-row')).toHaveLength(1))
    expect(screen.getByTestId('stale-hint')).toHaveTextContent('idle for 3 weeks: archive?')
    fireEvent.click(within(screen.getByTestId('stale-hint')).getByRole('button', { name: 'Archive' }))
    await waitFor(() => expect(back.api.setBotFlags).toHaveBeenCalledWith('B0000000-0000-4000-8000-000000000013', { archived: true }))
    fireEvent.change(screen.getByLabelText('State'), { target: { value: 'all' } })
    fireEvent.click(screen.getByRole('button', { name: 'Pin Bot 01 to the bar' }))
    await waitFor(() => expect(back.api.setBotFlags).toHaveBeenCalledWith('B0000000-0000-4000-8000-000000000001', { pinned: true }))
    await waitFor(() => expect(screen.getAllByTestId('bot-tile')).toHaveLength(10))
  })

  it('«New bot»: from the template, no project checked, Codex «to verify», then the bot opens', async () => {
    const back = await start()
    fireEvent.click(screen.getByRole('button', { name: 'New bot' }))
    const dialog = await screen.findByRole('dialog', { name: 'New bot' })
    fireEvent.click(await within(dialog).findByTestId('bot-template'))
    expect(within(dialog).getByLabelText('Name')).toHaveValue('Tester')
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    const codex = within(dialog).getByText('Codex').closest('label')!
    expect(within(codex).getByRole('radio')).toBeDisabled()
    expect(codex).toHaveTextContent('to be verified')
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    // Projects: none checked.
    const boxes = within(dialog).getAllByRole('checkbox')
    expect(boxes).toHaveLength(3)
    boxes.forEach((b) => expect(b).not.toBeChecked())
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    expect(within(dialog).getByLabelText('SOUL')).toHaveValue('# Tester\n\nSono pignolo.\n')
    fireEvent.click(within(dialog).getByRole('button', { name: 'Create the bot' }))
    await waitFor(() => expect(back.api.createBot).toHaveBeenCalledTimes(1))
    expect(back.api.createBot.mock.calls[0][0].enabledProjects).toEqual([])
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    expect(useApp.getState().selection.kind).toBe('bot')
    expect(await screen.findByRole('complementary', { name: 'Bot bar' })).toHaveTextContent('Tester')
  })

  it('«Describe it in words» prepares a draft', async () => {
    const back = await start()
    fireEvent.click(screen.getByRole('button', { name: 'New bot' }))
    const dialog = await screen.findByRole('dialog', { name: 'New bot' })
    fireEvent.change(within(dialog).getByLabelText('Describe it in words'), { target: { value: 'rilegge i diff' } })
    fireEvent.click(within(dialog).getByRole('button', { name: 'Prepare the draft' }))
    await waitFor(() => expect(within(dialog).getByLabelText('Name')).toHaveValue('Aiutante'))
    expect(back.api.botDraftFromWords).toHaveBeenCalledWith('rilegge i diff')
  })

  it('the bot and the project bar checkboxes are the same; queue row with – M +', async () => {
    const back = await start([makeBot(1, { name: 'Revisore', pinned: true })])
    // Project bar (alfa is selected at startup).
    const section = await screen.findByRole('region', { name: 'Area bots' })
    const box = within(section).getByRole('checkbox', { name: 'Revisore on this area' })
    expect(box).not.toBeChecked()
    fireEvent.click(box)
    await waitFor(() => expect(back.api.setBotEnabled).toHaveBeenCalledWith('B0000000-0000-4000-8000-000000000001', THREE[0].id, true))
    await waitFor(() => expect(within(section).getByRole('checkbox', { name: 'Revisore on this area' })).toBeChecked())
    // T21c: «Bots: N of M running», the queued count in the tooltip.
    await waitFor(() => expect(within(section).getByTestId('bot-queue')).toHaveTextContent(/^Bots: 0 of\s+2\s+running$/))
    expect(within(section).getByTestId('bot-queue')).toHaveAttribute('title', '0 of at most 2 bots running in this area · 0 queued')
    fireEvent.click(within(section).getByRole('button', { name: 'One more' }))
    await waitFor(() => expect(within(section).getByTestId('bot-queue')).toHaveTextContent('of 3'))
    expect(back.api.setProjectMaxBots).toHaveBeenCalledWith(THREE[0].id, 3)
    // From the bot: the same checkbox.
    fireEvent.click(screen.getByTestId('bot-tile'))
    const side = await screen.findByRole('complementary', { name: 'Bot bar' })
    expect(within(side).getByRole('checkbox', { name: 'Enable on alfa' })).toBeChecked()
    fireEvent.click(within(side).getByRole('checkbox', { name: 'Enable on alfa' }))
    await waitFor(() => expect(back.api.setBotEnabled).toHaveBeenLastCalledWith('B0000000-0000-4000-8000-000000000001', THREE[0].id, false))
  })

  it('the bot opens like a project: chat of its folder, rule proposal with Apply', async () => {
    const back = await start([makeBot(1, { name: 'Anima', pinned: true }, { soulProposal: true })])
    fireEvent.click(screen.getByTestId('bot-tile'))
    const card = await screen.findByTestId('soul-proposal')
    expect(card).toHaveTextContent('New rule for Anima: “Scrivi più corto.”')
    expect(card).toHaveTextContent('+ - Scrivi più corto.')
    expect(back.api.listChats).toHaveBeenCalledWith('bot:B0000000-0000-4000-8000-000000000001')
    fireEvent.click(within(card).getByRole('button', { name: 'Apply' }))
    await waitFor(() => expect(back.api.applySoulProposal).toHaveBeenCalledWith('B0000000-0000-4000-8000-000000000001'))
    await waitFor(() => expect(screen.queryByTestId('soul-proposal')).toBeNull())
  })

  it('bot Settings: form on bot.json, SOUL History with Restore, Delete to the Trash', async () => {
    const back = await start([makeBot(1, { name: 'Formale', pinned: true })])
    fireEvent.click(screen.getByTestId('bot-tile'))
    // In the bot's bar the item is called «Settings», not «Bot settings»: the context is enough.
    expect(screen.queryByRole('button', { name: 'Bot settings' })).toBeNull()
    fireEvent.click(await within(screen.getByTestId('sidebar2')).findByRole('button', { name: 'Settings' }))
    expect(within(screen.getByRole('tablist', { name: 'Bot pane' })).getByRole('tab', { name: 'Settings' })).toHaveAttribute('aria-selected', 'true')
    expect(screen.getByRole('heading', { level: 1, name: 'Formale' })).toBeInTheDocument()
    const form = await screen.findByRole('form', { name: 'Bot settings' })
    fireEvent.change(within(form).getByLabelText('Permission mode'), { target: { value: 'acceptEdits' } })
    fireEvent.click(within(form).getByRole('button', { name: 'Save' }))
    await waitFor(() => expect(back.api.updateBot).toHaveBeenCalledTimes(1))
    expect(back.api.updateBot.mock.calls[0][1].permissionMode).toBe('acceptEdits')
    const hist = await screen.findByTestId('soul-history')
    fireEvent.click(within(hist).getByRole('button', { name: 'Restore' }))
    fireEvent.click(within(hist).getByRole('button', { name: 'Restore' }))
    await waitFor(() => expect(back.api.restoreSoul).toHaveBeenCalledWith('B0000000-0000-4000-8000-000000000001', 1))
    fireEvent.click(screen.getByRole('button', { name: 'Delete' }))
    fireEvent.click(screen.getByRole('button', { name: 'Move to Trash' }))
    await waitFor(() => expect(back.api.deleteBot).toHaveBeenCalledWith('B0000000-0000-4000-8000-000000000001'))
    await waitFor(() => expect(useApp.getState().selection.kind).toBe('bots'))
  })

  it("a bot's Attention: grouped under its name, «Open» goes to the bot", async () => {
    const bot = makeBot(1, { name: 'Tester' })
    const a: Attention = { id: 'A1', kind: 'botFailed', botId: bot.config.id, title: 'Tester: giro non riuscito', detail: 'boh', urgent: true, createdAt: '2026-12-05T10:00:00Z', source: { type: 'bot', id: `${bot.config.id}:giro` }, actions: ['open', 'ack'] }
    const quiet: Attention = { ...a, id: 'A2', kind: 'memoryPending', quiet: true, urgent: false, title: 'Tester vuole ricordare', source: { type: 'memory', id: bot.config.id }, actions: ['approve', 'reject', 'open'] }
    await start([bot], makeBoot(), [a, quiet])
    await waitFor(() => expect(screen.getByTestId('attention-badge')).toHaveTextContent('1'))
    fireEvent.click(screen.getByRole('button', { name: /^Attention/ }))
    expect(await screen.findByRole('region', { name: 'Not disturbing' })).toHaveTextContent('Tester vuole ricordare')
    fireEvent.click(screen.getByRole('radio', { name: 'By bot' }))
    expect(screen.getByText(/^Tester: 1, 1 urgent/)).toBeInTheDocument()
    fireEvent.click(screen.getAllByRole('button', { name: 'Open' })[0])
    await waitFor(() => expect(useApp.getState().selection).toEqual({ kind: 'bot', id: bot.config.id }))
  })
})
