// T30c: Settings › Updates on Windows (docs/impl/T30-windows-release-updates.md §3), with the platform mocked
// through `setPlatform` (T27d). Install downloads and verifies; «Install and restart», a second click, is the only
// way to the installer. macOS keeps its T25a states and strings (t25a.test.tsx, unchanged) and never shows the
// Windows ones. Fake backend; the Rust side has its own tests (`updates::tests::windows_*`).
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import App from '../App'
import type { UpdateView } from '../ipc/types'
import { UpdatesPanel } from '../shell/Settings'
import { updateFound } from '../state/updates'
import { L, UPDATES } from '../ui/labels'
import { setPlatform } from '../ui/platform'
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
const REFUSED = 'The update was refused: its signature does not verify.'

function panel(v: UpdateView) {
  const on = { onCheck: vi.fn(), onInstall: vi.fn(), onRestart: vi.fn(), onInstallAndRestart: vi.fn() }
  render(<UpdatesPanel view={v} error={null} {...on} />)
  return on
}
const state = () => screen.getByTestId('updates-state')
const button = (name: string) => screen.queryByRole('button', { name })

beforeEach(() => resetStore())
afterEach(() => setPlatform(undefined))

describe('Settings › Updates on Windows', () => {
  beforeEach(() => setPlatform('windows'))

  it('available: Install, and a note that the install closes and reopens Cortex', () => {
    const on = panel(view({ state: { kind: 'available' }, update: FOUND }))
    expect(state()).toHaveTextContent('Update available · 0.1.1')
    expect(screen.getByText(UPDATES.windowsInstall)).toBeInTheDocument()
    expect(button(L.installAndRestart)).toBeNull()
    fireEvent.click(button(L.install)!)
    expect(on.onInstall).toHaveBeenCalledTimes(1)
    expect(on.onInstallAndRestart).not.toHaveBeenCalled()
  })

  it('ready to install: «Cortex will close and reopen», Install and restart is the only action', () => {
    const on = panel(view({ state: { kind: 'readyToInstall' }, update: FOUND }))
    expect(state()).toHaveTextContent('Ready to install 0.1.1 · Cortex will close and reopen')
    expect(screen.getByTestId('release-notes')).toHaveTextContent('Fixes two things.')
    expect(button(L.install)).toBeNull()
    expect(button(L.checkForUpdates)).toBeNull()
    expect(button(L.restartToFinish)).toBeNull()
    expect(screen.queryByText(UPDATES.available('0.1.1'))).toBeNull()
    expect(on.onInstallAndRestart).not.toHaveBeenCalled()
    fireEvent.click(button(L.installAndRestart)!)
    expect(on.onInstallAndRestart).toHaveBeenCalledTimes(1)
    expect(on.onInstall).not.toHaveBeenCalled()
    // Not installed yet: the dot stays.
    expect(updateFound(view({ state: { kind: 'readyToInstall' }, update: FOUND }))).toBe(true)
  })

  it('installing: Cortex is closing, nothing to click, no dot', () => {
    panel(view({ state: { kind: 'installing' }, update: FOUND }))
    expect(state()).toHaveTextContent(UPDATES.installing)
    expect(screen.queryAllByRole('button')).toHaveLength(0)
    expect(updateFound(view({ state: { kind: 'installing' }, update: FOUND }))).toBe(false)
  })

  it('refused: the message, nothing installed, Install may be tried again (no Install and restart)', () => {
    panel(view({ state: { kind: 'refused', message: REFUSED }, update: FOUND }))
    expect(state()).toHaveTextContent(REFUSED)
    expect(button(L.install)).not.toBeNull()
    expect(button(L.installAndRestart)).toBeNull()
  })

  it('a development build: the second click reaches the recorder, nothing to restart', () => {
    panel(view({ state: { kind: 'restartToFinish' }, update: FOUND, recordsOnly: true }))
    expect(state()).toHaveTextContent(UPDATES.recorded)
    expect(button(L.restartToFinish)).toBeNull()
    expect(button(L.installAndRestart)).toBeNull()
  })

  it('the installer only from the second click (App, fake backend)', async () => {
    const api = fakeApi()
    const found = view({ state: { kind: 'available' }, update: FOUND })
    api.updaterWindowShown = vi.fn(async () => found)
    api.updaterStatus = vi.fn(async () => found)
    api.updaterInstall = vi.fn(async () => view({ state: { kind: 'readyToInstall' }, update: FOUND }))
    api.updaterInstallAndRestart = vi.fn(async () => view({ state: { kind: 'installing' }, update: FOUND }))
    render(<App api={api} />)
    await screen.findAllByTestId('project-tile')
    await screen.findByTestId('update-dot')
    fireEvent.click(screen.getByTitle('Settings'))
    const dialog = screen.getByRole('dialog', { name: 'Settings' })
    fireEvent.click(within(dialog).getByRole('tab', { name: L.updates }))
    fireEvent.click(await within(dialog).findByRole('button', { name: L.install }))
    await waitFor(() => expect(api.updaterInstall).toHaveBeenCalledTimes(1))
    expect(await within(dialog).findByTestId('updates-state')).toHaveTextContent('Ready to install 0.1.1')
    expect(api.updaterInstallAndRestart).not.toHaveBeenCalled()
    fireEvent.click(within(dialog).getByRole('button', { name: L.installAndRestart }))
    await waitFor(() => expect(api.updaterInstallAndRestart).toHaveBeenCalledTimes(1))
    expect(await within(dialog).findByTestId('updates-state')).toHaveTextContent(UPDATES.installing)
  })
})

describe('Settings › Updates on macOS: unchanged', () => {
  beforeEach(() => setPlatform(undefined))

  it('available: Install, no Windows note, no Install and restart', () => {
    panel(view({ state: { kind: 'available' }, update: FOUND }))
    expect(state()).toHaveTextContent('Update available · 0.1.1')
    expect(screen.queryByText(UPDATES.windowsInstall)).toBeNull()
    expect(button(L.install)).not.toBeNull()
    expect(button(L.installAndRestart)).toBeNull()
  })

  it('after Install: Restart to finish, as in T25a', () => {
    const on = panel(view({ state: { kind: 'restartToFinish' }, update: FOUND }))
    expect(state()).toHaveTextContent(UPDATES.installed)
    expect(button(L.installAndRestart)).toBeNull()
    fireEvent.click(button(L.restartToFinish)!)
    expect(on.onRestart).toHaveBeenCalledTimes(1)
  })
})
