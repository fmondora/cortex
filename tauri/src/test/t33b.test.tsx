// T33b: a bot in «Full access» may set Full. The chat shows who did: «Full · set by <bot>»; the
// user's own Full stays «Full»; the optional `modeSetBy` key is accepted by the IPC check.
import { act, render, screen, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import { isConversation, type Conversation } from '../ipc/types'
import { useApp } from '../state/store'
import { chatModeLabel } from '../ui/labels'
import { conversation, fakeBackend, makeBoot, resetStore, THREE } from './helpers'

const P = THREE[0].id
const BOT = { botID: '9D1E2F30-0000-4000-8000-00000000B0B1', name: 'Ops Bot' }

async function start(chats: Conversation[]) {
  const boot = makeBoot()
  const be = fakeBackend(boot, chats)
  act(() => useApp.getState().init(boot, be.api))
  render(<Shell />)
  await screen.findByRole('textbox', { name: 'Message' })
  return be
}

beforeEach(() => resetStore())

describe('T33b · Full set by a bot', () => {
  it('the footer says «Full · set by <bot>»', async () => {
    await start([conversation('C1', P, [], { mode: 'full', modeSetBy: BOT })])
    const footer = screen.getByTestId('chat-footer')
    expect(within(footer).getByTestId('chat-mode')).toHaveTextContent('Full · set by Ops Bot')
  })

  it('the user’s own Full stays «Full»; another mode never shows a bot', () => {
    expect(chatModeLabel({ mode: 'full' })).toBe('Full')
    expect(chatModeLabel({ mode: 'full', modeSetBy: BOT })).toBe('Full · set by Ops Bot')
    expect(chatModeLabel({ mode: 'readOnly', modeSetBy: BOT })).toBe('Read')
  })

  it('the IPC check accepts `modeSetBy` and refuses a malformed one', () => {
    const ok = conversation('C1', P, [], { mode: 'full', modeSetBy: BOT })
    expect(isConversation(ok)).toBe(true)
    expect(isConversation({ ...ok, modeSetBy: { name: 'x' } })).toBe(false)
  })
})
