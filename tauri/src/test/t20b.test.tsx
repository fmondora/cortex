// T20b: «To triage» on the Attention page (per area, Open, Mark handled), the bot's «Receives To
// triage items» switch (an optional bot.json key), and the IPC sample of the items.
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { beforeEach, describe, expect, it } from 'vitest'
import App, { Shell } from '../App'
import { isBotConfig, isTriageItem, type TriageItem } from '../ipc/types'
import { useApp } from '../state/store'
import { useBots } from '../state/bots'
import { useFiles } from '../state/files'
import { useWork } from '../state/work'
import { fakeBackend, makeBoot, makeBot, resetStore, THREE } from './helpers'

beforeEach(resetStore)

const [ALFA, BETA] = THREE

const item = (key: string, over: Partial<TriageItem> = {}): TriageItem => ({
  key,
  projectId: ALFA.id,
  areaName: ALFA.name,
  path: `inbox/${key}.md`,
  title: `Note ${key}`,
  date: '2026-12-07T09:00:00Z',
  handled: false,
  handledBy: null,
  handledAt: null,
  tasks: 0,
  ...over,
})

describe('«To triage» on the Attention page', () => {
  async function open(items: TriageItem[]) {
    const be = fakeBackend(makeBoot())
    be.triage.push(...items)
    render(<App api={be.api} />)
    await screen.findAllByTestId('project-tile')
    fireEvent.click(screen.getByRole('button', { name: /^Attention/ }))
    return be
  }

  it('lists the tagged notes per area with Open and Mark handled; handling is recorded, not in the note', async () => {
    const be = await open([
      item('idea', { tasks: 1 }),
      item('bug', { projectId: BETA.id, areaName: BETA.name, path: 'bug.md', title: 'A bug report' }),
      item('old', { title: 'Old one', handled: true, handledBy: 'Triager', handledAt: '2026-12-06T10:00:00Z' }),
    ])
    const section = await screen.findByRole('region', { name: 'To triage' })
    expect(be.api.listTriage).toHaveBeenCalled()
    expect(within(section).getByRole('heading', { name: 'To triage · 2' })).toBeInTheDocument()
    expect(within(section).getByRole('heading', { level: 3, name: ALFA.name })).toBeInTheDocument()
    expect(within(section).getByRole('heading', { level: 3, name: BETA.name })).toBeInTheDocument()
    const rows = within(section).getAllByTestId('triage-item')
    expect(rows).toHaveLength(3)
    const old = rows.find((r) => r.textContent?.includes('Old one'))!
    expect(old).toHaveTextContent('Handled by Triager')
    expect(within(old).queryByRole('button', { name: 'Mark handled' })).toBeNull()

    const idea = rows.find((r) => r.textContent?.includes('Note idea'))!
    expect(idea).toHaveTextContent(`${ALFA.name} · inbox/idea.md`)
    fireEvent.click(within(idea).getByRole('button', { name: 'Mark handled' }))
    await waitFor(() => expect(be.api.markTriageHandled).toHaveBeenCalledWith('idea'))
    await waitFor(() => expect(within(section).getByRole('heading', { name: 'To triage · 1' })).toBeInTheDocument())
    const after = within(section).getAllByTestId('triage-item').find((r) => r.textContent?.includes('Note idea'))!
    expect(after).toHaveTextContent('Handled by you')
    // No file is written for the note: only the triage state changed (the fake has no write).
    expect(be.api.writeNote).not.toHaveBeenCalled()

    // «Open» goes to the note, in its area's Knowledge pane.
    const bug = within(section).getAllByTestId('triage-item').find((r) => r.textContent?.includes('A bug report'))!
    fireEvent.click(within(bug).getByRole('button', { name: 'Open' }))
    await waitFor(() => expect(useApp.getState().selection).toEqual({ kind: 'project', id: BETA.id }))
    expect(useWork.getState().pane[BETA.id]).toBe('files')
    expect(useFiles.getState().open[BETA.id]).toBe('bug.md')
  })

  it('no tagged notes: no section', async () => {
    await open([])
    await screen.findByRole('heading', { level: 1, name: 'Attention' })
    expect(screen.queryByTestId('triage-section')).toBeNull()
  })
})

describe('the bot opts in to «To triage»', () => {
  it('a switch in Settings writes triageInput only when on', async () => {
    const boot = makeBoot()
    const back = fakeBackend(boot, [], [], [], [], {}, [makeBot(1, { name: 'Triager', pinned: true })])
    act(() => useApp.getState().init(boot, back.api))
    render(<Shell />)
    await waitFor(() => expect(useBots.getState().load).not.toBeNull())
    fireEvent.click(await screen.findByTestId('bot-tile'))
    fireEvent.click(await within(screen.getByTestId('sidebar2')).findByRole('button', { name: 'Settings' }))
    const form = await screen.findByRole('form', { name: 'Bot settings' })
    const sw = within(form).getByRole('switch', { name: 'Receives notes to triage' })
    expect(sw).not.toBeChecked()
    expect(form).toHaveTextContent('The note itself is never edited.')
    fireEvent.click(sw)
    fireEvent.click(within(form).getByRole('button', { name: 'Save' }))
    await waitFor(() => expect(back.api.updateBot).toHaveBeenCalledTimes(1))
    expect(back.api.updateBot.mock.calls[0][1].triageInput).toBe(true)
    await waitFor(() => expect(within(form).getByRole('switch', { name: 'Receives notes to triage' })).toBeChecked())
    fireEvent.click(within(form).getByRole('switch', { name: 'Receives notes to triage' }))
    fireEvent.click(within(form).getByRole('button', { name: 'Save' }))
    await waitFor(() => expect(back.api.updateBot).toHaveBeenCalledTimes(2))
    expect('triageInput' in back.api.updateBot.mock.calls[1][1]).toBe(false)
  })
})

describe('IPC samples (T20b)', () => {
  const sample = (name: string) => JSON.parse(readFileSync(join(__dirname, '../../ipc-samples', name), 'utf8'))
  it('triage items and a bot with triageInput', () => {
    const items = sample('triage-items.json') as unknown[]
    expect(items.every(isTriageItem)).toBe(true)
    expect(isTriageItem({ ...(items[0] as object), extra: 1 })).toBe(false)
    const bots = sample('bots-load.json')
    expect(bots.bots[1].config.triageInput).toBe(true)
    expect(isBotConfig(bots.bots[1].config)).toBe(true)
    expect(isBotConfig({ ...bots.bots[1].config, triageInput: 'yes' })).toBe(false)
  })
})
