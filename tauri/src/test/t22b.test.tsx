// T22b (I19): Qwen Code can be picked for a bot once the capability table says it runs. «+ New bot» names
// every platform that runs on the local model (from the table: those with a default model), Qwen's model
// field is prefilled with the local Ollama model, «Approve for me» is off where structured denials are not
// verified, and the bot's Settings switch to Qwen keeps the local model.

import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import { modelForPlatform } from '../bots/model'
import type { BotView, Capability } from '../ipc/types'
import { isBotCapabilityList } from '../ipc/types'
import { useBots } from '../state/bots'
import { useApp } from '../state/store'
import { P, T } from '../ui/labels'
import { fakeBackend, makeBoot, makeBot, resetStore } from './helpers'

const LOCAL = 'gemma4:26b-a4b-it-q8_0'
const NOTE = 'structured permission denials still to verify, so “Approve for me” stays off.'
const CAPS: Capability[] = [
  { provider: 'claude', label: 'Claude Code', model: 'yes', headless: 'yes', streamJson: 'yes', resume: 'yes', mcpPerTurn: 'yes', readOnlyTurn: 'yes', structuredDenials: 'yes', runs: true, note: null },
  { provider: 'codex', label: 'Codex', model: 'yes', headless: 'yes', streamJson: 'yes', resume: 'yes', mcpPerTurn: 'yes', readOnlyTurn: 'yes', structuredDenials: 'toVerify', runs: true, note: `Codex: ${NOTE}` },
  { provider: 'qwen', label: 'Qwen Code', model: 'yes', headless: 'yes', streamJson: 'yes', resume: 'yes', mcpPerTurn: 'yes', readOnlyTurn: 'yes', structuredDenials: 'toVerify', runs: true, note: `Qwen Code: ${NOTE}`, defaultModel: LOCAL },
  { provider: 'grok', label: 'Grok Build', model: 'toVerify', headless: 'yes', streamJson: 'toVerify', resume: 'toVerify', mcpPerTurn: 'toVerify', readOnlyTurn: 'toVerify', structuredDenials: 'toVerify', runs: false, note: 'to be verified' },
]

async function start(bots: BotView[] = []) {
  const boot = makeBoot()
  const back = fakeBackend(boot, [], [], [], [], {}, bots)
  back.api.botCapabilities.mockImplementation(async () => structuredClone(CAPS))
  act(() => useApp.getState().init(boot, back.api))
  render(<Shell />)
  await waitFor(() => expect(useBots.getState().load).not.toBeNull())
  return back
}

beforeEach(() => resetStore())

describe('T22b: Qwen Code as a bot platform', () => {
  it('the note under the platforms names those on the local model', () => {
    expect(T.localPlatforms([])).toBe('')
    expect(T.localPlatforms(['Codex'])).toBe('Codex runs on the local Ollama model: no account, no key.')
    expect(T.localPlatforms(['Codex', 'Qwen Code'])).toBe('Codex and Qwen Code run on the local Ollama model: no account, no key.')
    expect(P.platformsVerified).not.toMatch(/Codex/)
  })

  it('the model follows the platform: Codex to Qwen keeps the local model', () => {
    expect(modelForPlatform(CAPS, null, 'qwen')).toBe(LOCAL)
    expect(modelForPlatform(CAPS, LOCAL, 'qwen')).toBe(LOCAL)
    expect(modelForPlatform(CAPS, LOCAL, 'claude')).toBeNull()
    expect(modelForPlatform(CAPS, 'qwen3.8:27b', 'qwen')).toBe('qwen3.8:27b')
  })

  it('«New bot»: Qwen Code is choosable, the local model is prefilled, «Approve for me» is off', async () => {
    const back = await start()
    fireEvent.click(screen.getByRole('button', { name: 'New bot' }))
    const dialog = await screen.findByRole('dialog', { name: 'New bot' })
    fireEvent.click(await within(dialog).findByTestId('bot-template'))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    // I25: Codex uses OpenAI through your account; only Qwen Code stays on the local model.
    expect(dialog).toHaveTextContent(`A platform can be chosen once its capabilities are verified. Qwen Code runs on the local Ollama model: no account, no key. ${P.codexAccount}`)
    const qwen = within(within(dialog).getByText('Qwen Code').closest('label')!).getByRole('radio')
    expect(qwen).toBeEnabled()
    expect(within(within(dialog).getByText('Grok Build').closest('label')!).getByRole('radio')).toBeDisabled()
    fireEvent.click(qwen)
    expect(within(dialog).getByLabelText('Model')).toHaveValue(LOCAL)
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    const approve = within(dialog).getByText('Approve for me').closest('label')!
    expect(within(approve).getByRole('radio')).toBeDisabled()
    expect(within(approve).getByText('Approve for me').closest('span[title]')).toHaveAttribute('title', `Qwen Code: ${NOTE}`)
    expect(within(within(dialog).getByText('Accept edits').closest('label')!).getByRole('radio')).toBeEnabled()
    expect(within(within(dialog).getByText('Full access').closest('label')!).getByRole('radio')).toBeEnabled()
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Create the bot' }))
    await waitFor(() => expect(back.api.createBot).toHaveBeenCalledTimes(1))
    expect(back.api.createBot.mock.calls[0][0].agent).toEqual({ provider: 'qwen', model: LOCAL })
  })

  it('bot Settings: switching to Qwen Code prefills the local model and saves it', async () => {
    const back = await start([makeBot(1, { name: 'Switcher', pinned: true })])
    fireEvent.click(screen.getByTestId('bot-tile'))
    fireEvent.click(await within(screen.getByTestId('sidebar2')).findByRole('button', { name: 'Settings' }))
    const form = await screen.findByRole('form', { name: 'Bot settings' })
    const platform = within(form).getByLabelText('Platform')
    expect(within(platform).getByRole('option', { name: 'Qwen Code' })).toBeEnabled()
    fireEvent.change(platform, { target: { value: 'qwen' } })
    expect(within(form).getByLabelText('Bot model')).toHaveValue(LOCAL)
    fireEvent.click(within(form).getByRole('button', { name: 'Save' }))
    await waitFor(() => expect(back.api.updateBot).toHaveBeenCalledTimes(1))
    expect(back.api.updateBot.mock.calls[0][1].agent).toEqual({ provider: 'qwen', model: LOCAL })
  })

  it('the capability list with Qwen running validates', () => {
    expect(isBotCapabilityList(CAPS)).toBe(true)
  })
})
