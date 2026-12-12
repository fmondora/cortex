// T22b (I19): Qwen Code can be picked for a bot once the capability table says it runs. «+ New bot» names
// every platform that runs on the local model (from the table: those with a default model), and the model
// follows the platform. Review M3: Qwen's Cortex tools per turn and read-only turn are back to «to be
// verified», so the table says so and Qwen cannot be picked (no silent claim of support).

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
const CODEX_NOTE = 'Codex: structured permission denials and the read-only turn still to verify, so “Approve for me” stays off.'
const QWEN_NOTE = 'Qwen Code: the Cortex tools in each turn and the read-only turn are still to verify, so its bots do not run.'
const CAPS: Capability[] = [
  { provider: 'claude', label: 'Claude Code', model: 'yes', headless: 'yes', streamJson: 'yes', resume: 'yes', mcpPerTurn: 'yes', readOnlyTurn: 'yes', structuredDenials: 'yes', fileRead: 'yes', runs: true, note: null },
  { provider: 'codex', label: 'Codex', model: 'yes', headless: 'yes', streamJson: 'yes', resume: 'yes', mcpPerTurn: 'yes', readOnlyTurn: 'toVerify', structuredDenials: 'toVerify', fileRead: 'toVerify', runs: true, note: CODEX_NOTE },
  { provider: 'qwen', label: 'Qwen Code', model: 'yes', headless: 'yes', streamJson: 'yes', resume: 'yes', mcpPerTurn: 'toVerify', readOnlyTurn: 'toVerify', structuredDenials: 'toVerify', fileRead: 'toVerify', runs: false, note: QWEN_NOTE, defaultModel: LOCAL },
  { provider: 'grok', label: 'Grok Build', model: 'toVerify', headless: 'yes', streamJson: 'toVerify', resume: 'toVerify', mcpPerTurn: 'toVerify', readOnlyTurn: 'toVerify', structuredDenials: 'toVerify', fileRead: 'toVerify', runs: false, note: 'to be verified' },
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

  it('«New bot»: Qwen Code shows what is to be verified and cannot be picked; Codex says read-only is to be verified', async () => {
    await start()
    fireEvent.click(screen.getByRole('button', { name: 'New bot' }))
    const dialog = await screen.findByRole('dialog', { name: 'New bot' })
    fireEvent.click(await within(dialog).findByTestId('bot-template'))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Next' }))
    // Only the platforms that run are named as running on the local model: none now (I25: Codex uses
    // OpenAI through your account and says so; Qwen Code does not run).
    expect(dialog).toHaveTextContent(`A platform can be chosen once its capabilities are verified. ${P.codexAccount}`)
    expect(dialog).not.toHaveTextContent('on the local Ollama model')
    const qwenLabel = within(dialog).getByText('Qwen Code').closest('label')!
    expect(within(qwenLabel).getByRole('radio')).toBeDisabled()
    expect(qwenLabel).toHaveTextContent('(to be verified)')
    // Cells by `HTMLTableRowElement.cells` (no short tag literals: the test literals are the
    // allowlist of the «no Italian on screen» check).
    const row = (text: string) => within(dialog).getByText(text).closest('tr') as HTMLTableRowElement
    const cells = (name: string) => Array.from(row(name).cells).map((c) => c.textContent)
    const header = Array.from(row('Cortex tools per turn').cells).map((c) => c.textContent)
    const col = (key: string) => header.indexOf(key)
    expect(cells('Qwen Code')[col('Cortex tools per turn')]).toBe('to be verified')
    expect(cells('Qwen Code')[col('Read-only turn')]).toBe('to be verified')
    expect(cells('Codex')[col('Read-only turn')]).toBe('to be verified')
    expect(cells('Codex')[col('Cortex tools per turn')]).toBe('yes')
    expect(within(within(dialog).getByText('Codex').closest('label')!).getByRole('radio')).toBeEnabled()
  })

  it('bot Settings: Qwen Code is offered as to be verified and cannot be chosen', async () => {
    await start([makeBot(1, { name: 'Switcher', pinned: true })])
    fireEvent.click(screen.getByTestId('bot-tile'))
    fireEvent.click(await within(screen.getByTestId('sidebar2')).findByRole('button', { name: 'Settings' }))
    const form = await screen.findByRole('form', { name: 'Bot settings' })
    const platform = within(form).getByLabelText('Platform')
    const qwen = within(platform).getByRole('option', { name: 'Qwen Code (to be verified)' })
    expect(qwen).toBeDisabled()
    expect(within(platform).getByRole('option', { name: 'Codex' })).toBeEnabled()
  })

  it('the capability list with Qwen to be verified validates', () => {
    expect(isBotCapabilityList(CAPS)).toBe(true)
  })
})
