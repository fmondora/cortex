// T22a (I16): Codex can be picked for a bot once the capability table says it runs. In «+ New bot» and
// in the bot's Settings the model field follows the platform's default (I25: none for Codex, which uses
// OpenAI through your account; Qwen's is the local Ollama model); a model you typed stays; «Approve for
// me» is off where the platform does not support it. The sample capability table keeps validating.

import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import { modelForPlatform } from '../bots/model'
import type { BotView, Capability } from '../ipc/types'
import { isBotCapabilityList } from '../ipc/types'
import { useBots } from '../state/bots'
import { useApp } from '../state/store'
import { fakeBackend, makeBoot, makeBot, resetStore } from './helpers'
import { P } from '../ui/labels'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

const LOCAL = 'gemma4:26b-a4b-it-q8_0'
const CAPS: Capability[] = [
  { provider: 'claude', label: 'Claude Code', model: 'yes', headless: 'yes', streamJson: 'yes', resume: 'yes', mcpPerTurn: 'yes', readOnlyTurn: 'yes', structuredDenials: 'yes', fileRead: 'yes', runs: true, note: null },
  // I25: Codex uses OpenAI through your account: no local default model.
  { provider: 'codex', label: 'Codex', model: 'yes', headless: 'yes', streamJson: 'yes', resume: 'yes', mcpPerTurn: 'yes', readOnlyTurn: 'toVerify', structuredDenials: 'toVerify', fileRead: 'toVerify', runs: true, note: 'Codex: structured permission denials and the read-only turn still to verify.' },
  { provider: 'qwen', label: 'Qwen Code', model: 'yes', headless: 'yes', streamJson: 'toVerify', resume: 'toVerify', mcpPerTurn: 'toVerify', readOnlyTurn: 'toVerify', structuredDenials: 'toVerify', fileRead: 'toVerify', runs: false, note: 'to be verified' },
]
const CAPS_QWEN: Capability[] = CAPS.map((c) => (c.provider === 'qwen' ? { ...c, runs: true, defaultModel: LOCAL } : c))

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
    expect(modelForPlatform(CAPS, null, 'codex')).toBeNull()
    expect(modelForPlatform(CAPS, '', 'codex')).toBeNull()
    expect(modelForPlatform(CAPS_QWEN, LOCAL, 'claude')).toBeNull()
    // A local default left in the field does not follow the bot to Codex (it would not exist on OpenAI).
    expect(modelForPlatform(CAPS_QWEN, LOCAL, 'codex')).toBeNull()
    expect(modelForPlatform(CAPS, 'qwen3.8:27b', 'claude')).toBe('qwen3.8:27b')
    expect(modelForPlatform(CAPS, 'sonnet', 'codex')).toBe('sonnet')
  })

  it('«New bot»: Codex is choosable, no model prefilled (Codex picks), «Approve for me» is off', async () => {
    const back = await start()
    fireEvent.click(screen.getByRole('button', { name: 'New bot' }))
    const dialog = await screen.findByRole('dialog', { name: 'New bot' })
    fireEvent.click(await within(dialog).findByTestId('bot-template'))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    expect(dialog).toHaveTextContent(P.codexAccount)
    expect(dialog).not.toHaveTextContent('Codex runs on the local Ollama model')
    expect(dialog).not.toHaveTextContent('For now bots run only with Claude Code')
    const codex = within(within(dialog).getByText('Codex').closest('label')!).getByRole('radio')
    expect(codex).toBeEnabled()
    expect(within(within(dialog).getByText('Qwen Code').closest('label')!).getByRole('radio')).toBeDisabled()
    fireEvent.click(codex)
    expect(within(dialog).getByLabelText('Model')).toHaveValue('')
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    const approve = within(dialog).getByText('Approve for me').closest('label')!
    expect(within(approve).getByRole('radio')).toBeDisabled()
    expect(within(within(dialog).getByText('Accept edits').closest('label')!).getByRole('radio')).toBeEnabled()
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Create the bot' }))
    await waitFor(() => expect(back.api.createBot).toHaveBeenCalledTimes(1))
    expect(back.api.createBot.mock.calls[0][0].agent).toEqual({ provider: 'codex', model: null })
  })

  it('bot Settings: switching to Codex leaves the model to Codex', async () => {
    const back = await start([makeBot(1, { name: 'Switcher', pinned: true })])
    fireEvent.click(screen.getByTestId('bot-tile'))
    fireEvent.click(await within(screen.getByTestId('sidebar2')).findByRole('button', { name: 'Settings' }))
    const form = await screen.findByRole('form', { name: 'Bot settings' })
    fireEvent.change(within(form).getByLabelText('Platform'), { target: { value: 'codex' } })
    expect(within(form).getByLabelText('Bot model')).toHaveValue('')
    fireEvent.click(within(form).getByRole('button', { name: 'Save' }))
    await waitFor(() => expect(back.api.updateBot).toHaveBeenCalledTimes(1))
    expect(back.api.updateBot.mock.calls[0][1].agent).toEqual({ provider: 'codex', model: null })
  })

  it('the capability list with a default model validates; an unknown key does not', () => {
    const sample = JSON.parse(readFileSync(join(__dirname, '../../ipc-samples/bot-capabilities.json'), 'utf8'))
    expect(sample.find((c: Capability) => c.provider === 'codex').defaultModel).toBeUndefined()
    expect(isBotCapabilityList(sample)).toBe(true)
    expect(isBotCapabilityList(CAPS)).toBe(true)
    expect(isBotCapabilityList([{ ...CAPS[1], extra: 1 }])).toBe(false)
    expect(isBotCapabilityList([{ ...CAPS[1], defaultModel: 3 }])).toBe(false)
  })
})
