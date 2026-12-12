// T31c: area chats with any detected agent: the picker (fake detection result and capabilities), the
// area default, the header's agent, Edit disabled on another agent, who answered.
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import { chatAgentChoices, plainChoice, useChatAgents } from '../chat/agents'
import type { AgentInfo, Capability, Conversation } from '../ipc/types'
import { useApp } from '../state/store'
import { conversation, fakeBackend, FAKE_CAPS, makeBoot, msg, resetStore, THREE } from './helpers'

const P = THREE[0].id

const found = (kind: AgentInfo['kind'], name: string): AgentInfo => ({ kind, name, executable: kind, canContinue: true, dangerous: [], detection: { state: 'available', path: `/tmp/bin/${kind}`, version: '1.0', timedOut: false } })
const missing = (kind: AgentInfo['kind'], name: string): AgentInfo => ({ kind, name, executable: kind, canContinue: false, dangerous: [], detection: { state: 'unavailable', reason: 'not found in PATH' } })

/** Claude, Codex, Qwen and Gemini found; Grok not. */
const DETECTED: AgentInfo[] = [found('claude', 'Claude Code'), found('codex', 'Codex'), found('qwen', 'Qwen Code'), missing('grok', 'Grok'), found('gemini', 'Gemini')]

/** Codex: read-only turn not verified; Qwen: verified; Grok: signed out. */
const CAPS: Capability[] = [
  FAKE_CAPS[0],
  { ...FAKE_CAPS[1], streamJson: 'yes', readOnlyTurn: 'toVerify' },
  { ...FAKE_CAPS[0], provider: 'qwen', label: 'Qwen Code', runs: true },
  { ...FAKE_CAPS[0], provider: 'grok', label: 'Grok', headless: 'toVerify', streamJson: 'toVerify', readOnlyTurn: 'toVerify', runs: false, note: 'Grok Build: needs a sign-in.' },
]

async function start(chats: Conversation[], before?: (be: ReturnType<typeof fakeBackend>) => void) {
  const boot = makeBoot()
  const be = fakeBackend(boot, chats)
  be.api.detectAgents.mockImplementation(async () => structuredClone(DETECTED))
  be.api.botCapabilities.mockImplementation(async () => structuredClone(CAPS))
  before?.(be)
  act(() => useApp.getState().init(boot, be.api))
  render(<Shell />)
  return be
}

beforeEach(() => resetStore())

describe('T31c picker', () => {
  it('lists exactly the detected, usable agents enabled and the rest disabled with their reason', async () => {
    const be = await start([])
    fireEvent.click(screen.getByTestId('new-chat-agent'))
    const menu = await screen.findByRole('menu', { name: 'New chat with' })
    await waitFor(() => expect(within(menu).getByTestId('agent-codex')).toHaveTextContent('Read-only not verified: run scripts/probe-engines.sh codex'))
    const rows = within(menu).getAllByRole('menuitem')
    expect(rows.map((r) => r.querySelector('span > span')?.textContent)).toEqual(['Claude Code', 'Codex', 'Qwen Code', 'Grok', 'Gemini'])
    expect(rows.filter((r) => !(r as HTMLButtonElement).disabled).map((r) => r.dataset.testid)).toEqual(['agent-claude', 'agent-qwen'])
    expect(within(menu).getByTestId('agent-grok')).toHaveTextContent('Not found in PATH')
    expect(within(menu).getByTestId('agent-gemini')).toHaveTextContent('No headless engine in Cortex')
    fireEvent.click(within(menu).getByTestId('agent-qwen'))
    await waitFor(() => expect(be.api.createChat).toHaveBeenCalledWith(P, { agent: 'qwen' }))
    // The header shows the agent; Edit is disabled with the reason.
    expect(await screen.findByTestId('chat-agent')).toHaveTextContent('Qwen Code')
    fireEvent.click(screen.getByTestId('chat-mode'))
    const edit = await screen.findByRole('menuitemradio', { name: /^Edit/ })
    expect(edit).toBeDisabled()
    expect(edit).toHaveTextContent('Edit is Claude Code only for now')
    expect(screen.getByRole('menuitemradio', { name: /^Read/ })).toBeEnabled()
  })

  it('the plain click uses the area default; an unusable default falls back to Claude Code with a note', async () => {
    const be = await start([], (b) => (b.cortex.defaultAgents[P] = 'qwen'))
    await waitFor(() => expect(screen.getByTestId('new-chat')).toHaveTextContent('Qwen Code'))
    fireEvent.click(screen.getByTestId('new-chat'))
    await waitFor(() => expect(be.api.createChat).toHaveBeenCalledWith(P, { agent: 'qwen' }))
    await act(() => useChatAgents.getState().setDefault(P, 'codex'))
    expect(await screen.findByTestId('default-agent-note')).toHaveTextContent('Default agent Codex not usable')
    expect(screen.getByTestId('new-chat')).not.toHaveTextContent('Codex')
    const choices = chatAgentChoices(DETECTED, CAPS)
    expect(plainChoice('codex', choices)).toEqual({ agent: 'claude', note: 'Default agent Codex not usable (Read-only not verified: run scripts/probe-engines.sh codex): new chats use Claude Code.' })
    expect(plainChoice(undefined, choices)).toEqual({ agent: 'claude', note: null })
  })

  it('a Claude chat shows Claude Code, its modes unchanged, and no agent is sent for it', async () => {
    const be = await start([conversation('C1', P)])
    expect(await screen.findByTestId('chat-agent')).toHaveTextContent('Claude Code')
    fireEvent.click(screen.getByTestId('chat-mode'))
    expect(await screen.findByRole('menuitemradio', { name: /^Edit/ })).toBeEnabled()
    fireEvent.click(screen.getAllByRole('button', { name: 'New chat' })[0])
    await waitFor(() => expect(be.api.createChat).toHaveBeenCalledWith(P))
  })

  it('assistant messages show who answered; «Continue with another agent» opens a new chat on it', async () => {
    const c = conversation('C1', P, [msg('u1', 'user', 'hi'), { ...msg('a1', 'assistant', 'Hello from Qwen'), agent: 'qwen' }], { agent: 'qwen', mode: 'readOnly' })
    const be = await start([c])
    expect(await screen.findByTestId('message-agent')).toHaveTextContent('Qwen Code')
    fireEvent.click(screen.getByTestId('continue-with-agent'))
    const menu = await screen.findByRole('menu', { name: 'Continue with' })
    // The chat's own agent is not offered.
    expect(within(menu).queryByTestId('agent-qwen')).toBeNull()
    await waitFor(() => expect(within(menu).getByTestId('agent-claude')).toBeEnabled())
    fireEvent.click(within(menu).getByTestId('agent-claude'))
    await waitFor(() => expect(be.api.continueWithAgent).toHaveBeenCalledWith(P, 'C1', 'claude'))
  })
})
