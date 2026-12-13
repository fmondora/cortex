// T33 (I33): chat mode Full. The mode menu lists Full, the main folder asks once per area, the footer
// and the chat list show «Full», Settings › Chat never offers it, and the area's sidebar revokes it.
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import App, { Shell } from '../App'
import type { Conversation } from '../ipc/types'
import { useApp } from '../state/store'
import { DEFAULT_MODES, MODE_LABEL, P as PH } from '../ui/labels'
import { conversation, fakeBackend, makeBoot, resetStore, THREE } from './helpers'

const P = THREE[0].id

async function start(chats: Conversation[]) {
  const boot = makeBoot()
  const be = fakeBackend(boot, chats)
  act(() => useApp.getState().init(boot, be.api))
  render(<Shell />)
  await screen.findByRole('textbox', { name: 'Message' })
  return be
}

const footer = () => screen.getByTestId('chat-footer')
const openMenu = () => fireEvent.click(within(footer()).getByRole('button', { name: /folder:/ }))
const fullItem = () => within(footer()).getByRole('menuitemradio', { name: /^Full/ })

beforeEach(() => resetStore())

describe('T33 · the mode menu', () => {
  it('lists Full last, with its hint', async () => {
    await start([conversation('C1', P)])
    openMenu()
    const items = within(footer()).getAllByRole('menuitemradio').slice(0, 4)
    expect(items.map((i) => i.querySelector('span')?.textContent)).toEqual(['Read', 'Plan', 'Edit', 'Full'])
    expect(items[3]).toHaveTextContent('Full')
    expect(items[3]).toHaveTextContent('Same tools as a terminal claude')
  })

  it('Full on the main folder asks once per area; the footer and the chat list then say Full', async () => {
    const be = await start([conversation('C1', P)])
    openMenu()
    fireEvent.click(fullItem())
    const dialog = await within(footer()).findByTestId('mode-confirm')
    expect(dialog).toHaveTextContent(PH.fullMainFolderWarning)
    // T34 (M4): the confirmation says what else it allows: bots in «Full access» can then use Full there.
    expect(dialog).toHaveTextContent('Bots in “Full access” enabled on this area can then also use Full there')
    expect(be.api.setChatMode).toHaveBeenLastCalledWith(P, 'C1', 'full', false)
    await act(async () => fireEvent.click(within(dialog).getByRole('button', { name: 'Confirm' })))
    expect(be.api.setChatMode).toHaveBeenLastCalledWith(P, 'C1', 'full', true)
    await waitFor(() => expect(screen.getByTestId('chat-mode')).toHaveTextContent('Full'))
    expect(footer()).toHaveTextContent(`folder: alfa · ${MODE_LABEL.full}`)
    await waitFor(() => expect(screen.getAllByTestId('chat-mode-full')).toHaveLength(1))

    // The area's sidebar shows the confirmation, with «Revoke».
    const row = await screen.findByTestId('full-mode-area')
    expect(row).toHaveTextContent(PH.fullModeArea)
    expect(be.api.chatFullModeConfirmed).toHaveBeenCalledWith(P)
  })

  it('Edit on the main folder still shows the Edit warning', async () => {
    const be = await start([conversation('C1', P)])
    be.api.setChatMode.mockImplementationOnce(async () => {
      throw { kind: 'conflict', message: 'Writing in the main area folder needs a confirmation.' }
    })
    openMenu()
    fireEvent.click(within(footer()).getByRole('menuitemradio', { name: /^Edit/ }))
    const dialog = await within(footer()).findByTestId('mode-confirm')
    expect(dialog).toHaveTextContent(PH.editMainFolderWarning)
    expect(dialog).not.toHaveTextContent('Full gives')
  })

  it('a second Full in a confirmed area does not ask, and Revoke makes it ask again', async () => {
    const be = await start([conversation('C1', P)])
    openMenu()
    fireEvent.click(fullItem())
    const dialog = await within(footer()).findByTestId('mode-confirm')
    await act(async () => fireEvent.click(within(dialog).getByRole('button', { name: 'Confirm' })))
    await waitFor(() => expect(screen.getByTestId('chat-mode')).toHaveTextContent('Full'))
    // Back to Read, then Full again: no confirmation now.
    openMenu()
    await act(async () => fireEvent.click(within(footer()).getByRole('menuitemradio', { name: /^Read/ })))
    await waitFor(() => expect(screen.getByTestId('chat-mode')).toHaveTextContent('Read'))
    openMenu()
    await act(async () => fireEvent.click(fullItem()))
    expect(within(footer()).queryByTestId('mode-confirm')).toBeNull()
    await waitFor(() => expect(screen.getByTestId('chat-mode')).toHaveTextContent('Full'))

    // Revoke from the area's sidebar: the row goes, and the next Full asks again.
    const row = await screen.findByTestId('full-mode-area')
    await act(async () => fireEvent.click(within(row).getByRole('button', { name: 'Revoke' })))
    expect(be.api.revokeChatFullMode).toHaveBeenCalledWith(P)
    await waitFor(() => expect(screen.queryByTestId('full-mode-area')).toBeNull())
    openMenu()
    await act(async () => fireEvent.click(within(footer()).getByRole('menuitemradio', { name: /^Read/ })))
    openMenu()
    await act(async () => fireEvent.click(fullItem()))
    expect(await within(footer()).findByTestId('mode-confirm')).toHaveTextContent(PH.fullMainFolderWarning)
  })

  it('a chat in a Session worktree goes Full without asking', async () => {
    const be = await start([conversation('C1', P, [], { workspace: { sessionID: 'S1', title: 'One' } })])
    openMenu()
    await act(async () => fireEvent.click(fullItem()))
    expect(within(footer()).queryByTestId('mode-confirm')).toBeNull()
    expect(be.api.setChatMode).toHaveBeenLastCalledWith(P, 'C1', 'full', false)
    await waitFor(() => expect(screen.getByTestId('chat-mode')).toHaveTextContent('Full'))
  })
})

describe('T33 · never a default', () => {
  it('Settings › Chat does not offer Full', async () => {
    const be = fakeBackend()
    render(<App api={be.api} />)
    await screen.findAllByTestId('project-tile')
    fireEvent.click(screen.getByTitle('Settings'))
    const dialog = screen.getByRole('dialog', { name: 'Settings' })
    fireEvent.click(within(dialog).getByRole('tab', { name: 'Chat' }))
    const mode = await within(dialog).findByRole('combobox', { name: 'Mode of new chats' })
    const options = within(mode).getAllByRole('option').map((o) => (o as HTMLOptionElement).value)
    expect(options).toEqual(['readOnly', 'plan', 'edit'])
    expect(DEFAULT_MODES).not.toContain('full')
    expect(MODE_LABEL.full).toBe('Full')
  })
})
