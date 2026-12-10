// T25a: Settings › Updates in every state, the dot on the Settings entry, and the rule that nothing
// downloads or installs without the Install click. Fake backend; the Rust side has its own tests and
// the `updates` smoke (loopback server, throwaway key).
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import App from '../App'
import type { UpdateView } from '../ipc/types'
import { UpdatesPanel } from '../shell/Settings'
import { updateFound, useUpdates } from '../state/updates'
import { L, UPDATES } from '../ui/labels'
import { fakeApi, resetStore } from './helpers'

const view = (over: Partial<UpdateView> = {}): UpdateView => ({
  configured: true,
  currentVersion: '0.1.0',
  state: { kind: 'idle' },
  update: null,
  recordsOnly: false,
  ...over,
})
const FOUND = { version: '0.1.1', notes: 'Fixes **two** things.', date: null }

function panel(v: UpdateView | null, error: string | null = null) {
  const on = { onCheck: vi.fn(), onInstall: vi.fn(), onRestart: vi.fn() }
  render(<UpdatesPanel view={v} error={error} {...on} />)
  return on
}
const state = () => screen.getByTestId('updates-state')
const button = (name: string) => screen.queryByRole('button', { name })

beforeEach(() => resetStore())

describe('Settings › Updates', () => {
  it('an inert build says so and offers no check', () => {
    panel(view({ configured: false, state: { kind: 'notConfigured' } }))
    expect(state()).toHaveTextContent(UPDATES.notConfigured)
    expect(screen.getByTestId('current-version')).toHaveTextContent('0.1.0')
    expect(button(L.checkForUpdates)).toBeNull()
    expect(button(L.install)).toBeNull()
  })

  it('up to date: a check button, no Install', () => {
    const on = panel(view({ state: { kind: 'upToDate' } }))
    expect(state()).toHaveTextContent(UPDATES.upToDate)
    expect(button(L.install)).toBeNull()
    fireEvent.click(button(L.checkForUpdates)!)
    expect(on.onCheck).toHaveBeenCalledTimes(1)
  })

  it('checking: the check button is disabled', () => {
    panel(view({ state: { kind: 'checking' } }))
    expect(state()).toHaveTextContent(UPDATES.checking)
    expect(button(L.checkForUpdates)).toBeDisabled()
  })

  it('available: version, release notes and Install; Install is the only way to install', () => {
    const on = panel(view({ state: { kind: 'available' }, update: FOUND }))
    expect(state()).toHaveTextContent('Update available · 0.1.1')
    expect(screen.getByTestId('release-notes')).toHaveTextContent('Fixes two things.')
    expect(on.onInstall).not.toHaveBeenCalled()
    fireEvent.click(button(L.install)!)
    expect(on.onInstall).toHaveBeenCalledTimes(1)
  })

  it('downloading: progress, no Install, check disabled', () => {
    panel(view({ state: { kind: 'downloading', received: 50, total: 200 }, update: FOUND }))
    expect(state()).toHaveTextContent('Downloading… 25%')
    expect(button(L.install)).toBeNull()
    expect(button(L.checkForUpdates)).toBeDisabled()
  })

  it('refused: the message, and Install may be tried again', () => {
    const message = 'The update was refused: its signature does not verify.'
    panel(view({ state: { kind: 'refused', message }, update: FOUND }))
    expect(state()).toHaveTextContent(message)
    expect(button(L.install)).not.toBeNull()
  })

  it('restart to finish: a release build offers the restart', () => {
    const on = panel(view({ state: { kind: 'restartToFinish' }, update: FOUND }))
    expect(state()).toHaveTextContent(UPDATES.installed)
    expect(button(L.install)).toBeNull()
    fireEvent.click(button(L.restartToFinish)!)
    expect(on.onRestart).toHaveBeenCalledTimes(1)
  })

  it('a development build verifies but never offers the restart', () => {
    panel(view({ state: { kind: 'restartToFinish' }, update: FOUND, recordsOnly: true }))
    expect(state()).toHaveTextContent(UPDATES.recorded)
    expect(button(L.restartToFinish)).toBeNull()
    expect(screen.getByText(UPDATES.recordsOnly)).toBeInTheDocument()
  })

  it('a failed command shows its message', () => {
    panel(view({ state: { kind: 'upToDate' } }), 'There is no update to install.')
    expect(screen.getByRole('alert')).toHaveTextContent('There is no update to install.')
  })
})

describe('the dot and the first check', () => {
  it('the dot means: found and not installed yet', () => {
    expect(updateFound(null)).toBe(false)
    expect(updateFound(view({ state: { kind: 'upToDate' } }))).toBe(false)
    expect(updateFound(view({ state: { kind: 'available' }, update: FOUND }))).toBe(true)
    expect(updateFound(view({ state: { kind: 'refused', message: 'x' }, update: FOUND }))).toBe(true)
    expect(updateFound(view({ state: { kind: 'restartToFinish' }, update: FOUND }))).toBe(false)
  })

  it('an inert build: one window-shown call, no check, no install, no dot', async () => {
    const api = fakeApi()
    render(<App api={api} />)
    await screen.findAllByTestId('project-tile')
    await waitFor(() => expect(api.updaterWindowShown).toHaveBeenCalledTimes(1))
    await new Promise((r) => setTimeout(r, 20))
    expect(api.updaterCheck).not.toHaveBeenCalled()
    expect(api.updaterInstall).not.toHaveBeenCalled()
    expect(screen.queryByTestId('update-dot')).toBeNull()
  })

  it('a found update puts the dot on Settings and installs only on the click', async () => {
    const api = fakeApi()
    const found = view({ state: { kind: 'available' }, update: FOUND })
    api.updaterWindowShown = vi.fn(async () => found)
    api.updaterStatus = vi.fn(async () => found)
    api.updaterInstall = vi.fn(async () => view({ state: { kind: 'restartToFinish' }, update: FOUND }))
    render(<App api={api} />)
    await screen.findAllByTestId('project-tile')
    await screen.findByTestId('update-dot')
    await new Promise((r) => setTimeout(r, 20))
    expect(api.updaterInstall).not.toHaveBeenCalled()

    fireEvent.click(screen.getByTitle('Settings'))
    const dialog = screen.getByRole('dialog', { name: 'Settings' })
    fireEvent.click(within(dialog).getByRole('tab', { name: L.updates }))
    expect(await within(dialog).findByTestId('updates-state')).toHaveTextContent('Update available · 0.1.1')
    expect(api.updaterInstall).not.toHaveBeenCalled()
    fireEvent.click(within(dialog).getByRole('button', { name: L.install }))
    await waitFor(() => expect(api.updaterInstall).toHaveBeenCalledTimes(1))
    await waitFor(() => expect(screen.queryByTestId('update-dot')).toBeNull())
  })

  it('a state set in the store (as update-changed does) reaches the dot', async () => {
    const api = fakeApi()
    render(<App api={api} />)
    await screen.findAllByTestId('project-tile')
    expect(screen.queryByTestId('update-dot')).toBeNull()
    act(() => useUpdates.getState().set(view({ state: { kind: 'available' }, update: FOUND })))
    expect(await screen.findByTestId('update-dot')).toHaveAttribute('title', L.updateFoundDot)
  })
})
