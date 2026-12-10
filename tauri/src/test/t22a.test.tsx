// T22a (I16): Codex can be picked for a bot once the capability table says it runs. In «+ New bot» and
// in the bot's Settings the model field is prefilled with the platform's default (the local Ollama
// model) and cleared again when you go back to Claude; a model you typed stays; «Approve for me» is
// off where the platform does not support it. The sample capability table keeps validating.

import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import { modelForPlatform } from '../bots/model'
import type { BotView, Capability } from '../ipc/types'
import { isBotCapabilityList } from '../ipc/types'
import { useBots } from '../state/bots'
import { useApp } from '../state/store'
import { fakeBackend, makeBoot, makeBot, resetStore } from './helpers'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

const LOCAL = 'gemma4:26b-a4b-it-q8_0'
const CAPS: Capability[] = [
  { provider: 'claude', label: 'Claude Code', model: 'yes', headless: 'yes', streamJson: 'yes', resume: 'yes', mcpPerTurn: 'yes', readOnlyTurn: 'yes', structuredDenials: 'yes', runs: true, note: null },
  { provider: 'codex', label: 'Codex', model: 'yes', headless: 'yes', streamJson: 'yes', resume: 'yes', mcpPerTurn: 'yes', readOnlyTurn: 'toVerify', structuredDenials: 'toVerify', runs: true, note: 'Codex: structured permission denials and the read-only turn still to verify.', defaultModel: LOCAL },
  { provider: 'qwen', label: 'Qwen Code', model: 'yes', headless: 'yes', streamJson: 'toVerify', resume: 'toVerify', mcpPerTurn: 'toVerify', readOnlyTurn: 'toVerify', structuredDenials: 'toVerify', runs: false, note: 'to be verified' },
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

describe('T22a: Codex as a bot platform', () => {
  it('the model follows the platform unless you typed one', () => {
    expect(modelForPlatform(CAPS, null, 'codex')).toBe(LOCAL)
    expect(modelForPlatform(CAPS, '', 'codex')).toBe(LOCAL)
    expect(modelForPlatform(CAPS, LOCAL, 'claude')).toBeNull()
    expect(modelForPlatform(CAPS, 'qwen3.8:27b', 'claude')).toBe('qwen3.8:27b')
    expect(modelForPlatform(CAPS, 'sonnet', 'codex')).toBe('sonnet')
  })

  it('«New bot»: Codex is choosable, the local model is prefilled, «Approve for me» is off', async () => {
    const back = await start()
    fireEvent.click(screen.getByRole('button', { name: 'New bot' }))
    const dialog = await screen.findByRole('dialog', { name: 'New bot' })
    fireEvent.click(await within(dialog).findByTestId('bot-template'))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    expect(dialog).toHaveTextContent('Codex runs on the local Ollama model: no account, no key.')
    expect(dialog).not.toHaveTextContent('For now bots run only with Claude Code')
    const codex = within(within(dialog).getByText('Codex').closest('label')!).getByRole('radio')
    expect(codex).toBeEnabled()
    expect(within(within(dialog).getByText('Qwen Code').closest('label')!).getByRole('radio')).toBeDisabled()
    fireEvent.click(codex)
    expect(within(dialog).getByLabelText('Model')).toHaveValue(LOCAL)
    // Back to Claude: the default goes away; Codex again: it comes back.
    fireEvent.click(within(within(dialog).getByText('Claude Code').closest('label')!).getByRole('radio'))
    expect(within(dialog).getByLabelText('Model')).toHaveValue('')
    fireEvent.click(codex)
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    const approve = within(dialog).getByText('Approve for me').closest('label')!
    expect(within(approve).getByRole('radio')).toBeDisabled()
    expect(within(within(dialog).getByText('Accept edits').closest('label')!).getByRole('radio')).toBeEnabled()
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Create the bot' }))
    await waitFor(() => expect(back.api.createBot).toHaveBeenCalledTimes(1))
    expect(back.api.createBot.mock.calls[0][0].agent).toEqual({ provider: 'codex', model: LOCAL })
  })

  it('bot Settings: switching to Codex prefills the local model', async () => {
    const back = await start([makeBot(1, { name: 'Switcher', pinned: true })])
    fireEvent.click(screen.getByTestId('bot-tile'))
    fireEvent.click(await within(screen.getByTestId('sidebar2')).findByRole('button', { name: 'Settings' }))
    const form = await screen.findByRole('form', { name: 'Bot settings' })
    fireEvent.change(within(form).getByLabelText('Platform'), { target: { value: 'codex' } })
    expect(within(form).getByLabelText('Bot model')).toHaveValue(LOCAL)
    fireEvent.click(within(form).getByRole('button', { name: 'Save' }))
    await waitFor(() => expect(back.api.updateBot).toHaveBeenCalledTimes(1))
    expect(back.api.updateBot.mock.calls[0][1].agent).toEqual({ provider: 'codex', model: LOCAL })
  })

  it('the capability list with a default model validates; an unknown key does not', () => {
    const sample = JSON.parse(readFileSync(join(__dirname, '../../ipc-samples/bot-capabilities.json'), 'utf8'))
    expect(sample.find((c: Capability) => c.provider === 'codex').defaultModel).toBe(LOCAL)
    expect(isBotCapabilityList(sample)).toBe(true)
    expect(isBotCapabilityList(CAPS)).toBe(true)
    expect(isBotCapabilityList([{ ...CAPS[1], extra: 1 }])).toBe(false)
    expect(isBotCapabilityList([{ ...CAPS[1], defaultModel: 3 }])).toBe(false)
  })
})
