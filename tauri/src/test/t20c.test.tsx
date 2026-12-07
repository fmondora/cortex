// T20c: the bar-1 «Running» summary by starter (tooltip and accessible description), the no-repeat
// title rule on the Running page, and the bot's «Reply language» (an optional bot.json key).
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { beforeEach, describe, expect, it } from 'vitest'
import App, { Shell } from '../App'
import { runningSummary, runningTitle } from '../attention/model'
import { isBotConfig, type RunningItem } from '../ipc/types'
import { useApp } from '../state/store'
import { useBots } from '../state/bots'
import { L, REPLY_LANGUAGES } from '../ui/labels'
import { fakeBackend, makeBoot, makeBot, resetStore, runningItem, THREE } from './helpers'

beforeEach(resetStore)

const [ALFA] = THREE
const BOT = makeBot(1, { name: 'Reviewer' })

const terminal = (id: string, extra: Partial<RunningItem> = {}) => runningItem('terminal', id, { projectId: ALFA.id, title: 'Claude Code', ...extra })

describe('the Running summary by starter', () => {
  it('sums up per starter, kinds inside, in glossary words', () => {
    expect(runningSummary([terminal('A'), terminal('B')])).toBe('2 running: 2 terminals started by you')
    const mine = [runningItem('bot', BOT.config.id, { title: 'Reviewer · manual run' }), terminal('A'), terminal('B')]
    expect(runningSummary(mine)).toBe('3 running: 1 bot turn, 2 terminals started by you')
    const mixed = [
      ...mine,
      runningItem('bot', 'B2', { startedBy: { type: 'schedule' }, startedByName: '9:00' }),
      runningItem('session', 'S1', { startedBy: { type: 'bot', id: BOT.config.id }, startedByName: 'Reviewer' }),
      runningItem('session', 'S2', { startedBy: { type: 'bot', id: BOT.config.id }, startedByName: 'Reviewer' }),
    ]
    expect(runningSummary(mixed)).toBe('6 running: 1 bot turn, 2 terminals started by you; 2 Sessions started by bot Reviewer; 1 bot turn started by the 9:00 schedule')
    expect(runningSummary([])).toBe('Nothing running')
  })

  it('is the tooltip and the accessible description of the bar-1 button', async () => {
    const items = [runningItem('bot', BOT.config.id, { title: 'Reviewer · manual run' }), terminal('A'), terminal('B')]
    const be = fakeBackend(makeBoot(), [], [], [], items, {}, [BOT])
    render(<App api={be.api} />)
    const button = await screen.findByRole('button', { name: 'Running: 3' })
    await waitFor(() => expect(button).toHaveAttribute('title', '3 running: 1 bot turn, 2 terminals started by you'))
    expect(button).toHaveAccessibleDescription('3 running: 1 bot turn, 2 terminals started by you')
  })
})

describe('a Running title never repeats its program', () => {
  it('the rule', () => {
    expect(runningTitle('Claude Code · Claude Code')).toBe('Claude Code')
    expect(runningTitle('claude code · Claude Code')).toBe('claude code')
    expect(runningTitle('T10 review · Claude Code')).toBe('T10 review · Claude Code')
  })

  it('no row of the Running page says «X · X»', async () => {
    const items = [terminal('A', { title: 'Claude Code · Claude Code' }), terminal('B', { title: 'T10 review · Claude Code' })]
    const be = fakeBackend(makeBoot(), [], [], [], items, {}, [BOT])
    render(<App api={be.api} />)
    fireEvent.click(await screen.findByRole('button', { name: 'Running: 2' }))
    const rows = await screen.findAllByTestId('running-row')
    expect(rows).toHaveLength(2)
    for (const r of rows) {
      const parts = (r.textContent ?? '').split(' · ').map((p) => p.trim().toLowerCase())
      expect(parts.some((p, i) => i > 0 && p === parts[i - 1])).toBe(false)
    }
    expect(rows.some((r) => r.textContent?.includes('T10 review · Claude Code'))).toBe(true)
  })
})

describe('the bot’s Reply language', () => {
  it('a select in Settings writes replyLanguage only when set', async () => {
    const boot = makeBoot()
    const back = fakeBackend(boot, [], [], [], [], {}, [makeBot(1, { name: 'Speaker', pinned: true })])
    act(() => useApp.getState().init(boot, back.api))
    render(<Shell />)
    await waitFor(() => expect(useBots.getState().load).not.toBeNull())
    fireEvent.click(await screen.findByTestId('bot-tile'))
    fireEvent.click(await within(screen.getByTestId('sidebar2')).findByRole('button', { name: 'Settings' }))
    const form = await screen.findByRole('form', { name: 'Bot settings' })
    const select = within(form).getByRole('combobox', { name: L.replyLanguage }) as HTMLSelectElement
    expect(select.value).toBe('')
    expect(within(select).getAllByRole('option').map((o) => o.textContent)).toEqual([L.replyLanguageAuto, ...REPLY_LANGUAGES.map((l) => l.label)])
    expect(form).toHaveTextContent('Reply in Italian.')
    fireEvent.change(select, { target: { value: 'it' } })
    fireEvent.click(within(form).getByRole('button', { name: 'Save' }))
    await waitFor(() => expect(back.api.updateBot).toHaveBeenCalledTimes(1))
    expect(back.api.updateBot.mock.calls[0][1].replyLanguage).toBe('it')
    await waitFor(() => expect((within(form).getByRole('combobox', { name: L.replyLanguage }) as HTMLSelectElement).value).toBe('it'))
    fireEvent.change(within(form).getByRole('combobox', { name: L.replyLanguage }), { target: { value: '' } })
    fireEvent.click(within(form).getByRole('button', { name: 'Save' }))
    await waitFor(() => expect(back.api.updateBot).toHaveBeenCalledTimes(2))
    expect('replyLanguage' in back.api.updateBot.mock.calls[1][1]).toBe(false)
  })

  it('the IPC sample has a bot with replyLanguage, and the type checks it', () => {
    const bots = JSON.parse(readFileSync(join(__dirname, '../../ipc-samples', 'bots-load.json'), 'utf8'))
    expect(bots.bots[1].config.replyLanguage).toBe('it')
    expect(isBotConfig(bots.bots[1].config)).toBe(true)
    expect(isBotConfig({ ...bots.bots[1].config, replyLanguage: 7 })).toBe(false)
    // The codes are the ones Rust knows (bots/model.rs REPLY_LANGUAGES).
    expect(REPLY_LANGUAGES.map((l) => l.code)).toEqual(['en', 'it', 'fr', 'de', 'es', 'pt'])
  })
})
