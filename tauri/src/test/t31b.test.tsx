// T31b: the bot watchdog's settings: «No output limit» in a bot's settings (optional bot.json key
// `noOutputMinutes`, empty = absent) and its default in Settings › Bots (`botNoOutputMinutes`).
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import App, { Shell } from '../App'
import { isAppSettings, isAppSettingsPatch, isBotConfig } from '../ipc/types'
import { useApp } from '../state/store'
import { useBots } from '../state/bots'
import { fakeBackend, makeBoot, makeBot, resetStore } from './helpers'

beforeEach(resetStore)

describe('T31b: No output limit', () => {
  it('a bot writes noOutputMinutes only when set (0 = never)', async () => {
    const boot = makeBoot()
    const back = fakeBackend(boot, [], [], [], [], {}, [makeBot(1, { name: 'Watcher', pinned: true })])
    act(() => useApp.getState().init(boot, back.api))
    render(<Shell />)
    await waitFor(() => expect(useBots.getState().load).not.toBeNull())
    fireEvent.click(await screen.findByTestId('bot-tile'))
    fireEvent.click(await within(screen.getByTestId('sidebar2')).findByRole('button', { name: 'Settings' }))
    const form = await screen.findByRole('form', { name: 'Bot settings' })
    const field = within(form).getByRole('spinbutton', { name: 'No output limit' }) as HTMLInputElement
    expect(field.value).toBe('')
    fireEvent.change(field, { target: { value: '0' } })
    fireEvent.click(within(form).getByRole('button', { name: 'Save' }))
    await waitFor(() => expect(back.api.updateBot).toHaveBeenCalledTimes(1))
    expect(back.api.updateBot.mock.calls[0][1].noOutputMinutes).toBe(0)
    fireEvent.change(within(form).getByRole('spinbutton', { name: 'No output limit' }), { target: { value: '' } })
    fireEvent.click(within(form).getByRole('button', { name: 'Save' }))
    await waitFor(() => expect(back.api.updateBot).toHaveBeenCalledTimes(2))
    expect('noOutputMinutes' in back.api.updateBot.mock.calls[1][1]).toBe(false)
  })

  it('Settings › Bots saves the default', async () => {
    const be = fakeBackend()
    render(<App api={be.api} />)
    await screen.findAllByTestId('project-tile')
    fireEvent.click(screen.getByTitle('Settings'))
    const dialog = screen.getByRole('dialog', { name: 'Settings' })
    fireEvent.click(within(dialog).getByRole('tab', { name: 'Bots' }))
    const field = (await within(dialog).findByRole('spinbutton', { name: 'No output limit' })) as HTMLInputElement
    expect(field.value).toBe('5')
    fireEvent.change(field, { target: { value: '12' } })
    await act(async () => fireEvent.blur(field))
    expect(be.api.setAppSettings).toHaveBeenLastCalledWith({ app: { botNoOutputMinutes: 12 } })
  })

  it('the types accept the optional keys and nothing else', () => {
    const bot = makeBot(1).config
    expect(isBotConfig({ ...bot, noOutputMinutes: 3 })).toBe(true)
    expect(isBotConfig({ ...bot, noOutputMinutes: '3' })).toBe(false)
    const s = useApp.getState().settings
    expect(isAppSettings({ ...s, botNoOutputMinutes: 0 })).toBe(true)
    expect(isAppSettings({ ...s, botNoOutputMinutes: 'x' })).toBe(false)
    expect(isAppSettingsPatch({ botNoOutputMinutes: 9 })).toBe(true)
  })
})
