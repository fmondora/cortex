// T35 (I34): the update flow in About, on both systems. About in every state (inert, the opt-in line,
// available with notes, downloading with Cancel, ready with Restart now / Later, later, installing, refused,
// blocked, recorded), the rail dot and the menu event open it, Settings › Updates links to it, and nothing
// downloads without the Download click. Replaces the T25a/T30c Settings › Updates tests (the Windows-only
// «Install and restart» flow is gone: one flow for both systems). Fake backend; the Rust side has its own tests
// (`updates::tests`) and smoke-t25a.
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import App from '../App'
import type { UpdateView } from '../ipc/types'
import { AboutPanel } from '../shell/About'
import { updateFound, useUpdates } from '../state/updates'
import { useApp } from '../state/store'
import { L, UPDATES } from '../ui/labels'
import { fakeApi, fakeBackend, makeBoot, resetStore } from './helpers'

const view = (over: Partial<UpdateView> = {}): UpdateView => ({
  configured: true,
  currentVersion: '0.2.0',
  commit: 'c36a327',
  buildDate: '2026-12-14',
  unsignedUpdates: false,
  blocked: null,
  state: { kind: 'idle' },
  update: null,
  recordsOnly: false,
  ...over,
})
const FOUND = { version: '0.2.1', notes: 'Fixes **two** things.' }

function panel(v: UpdateView | null, error: string | null = null) {
  const on = { onCheck: vi.fn(), onDownload: vi.fn(), onCancel: vi.fn(), onRestartNow: vi.fn(), onLater: vi.fn() }
  render(<AboutPanel view={v} error={error} {...on} />)
  return on
}
const state = () => screen.getByTestId('updates-state')
const button = (name: string) => screen.queryByRole('button', { name })
const buttons = () => screen.queryAllByRole('button').map((b) => b.textContent)

beforeEach(() => resetStore())

describe('About', () => {
  it('shows «version · commit · build date»', () => {
    panel(view())
    expect(screen.getByTestId('build-line')).toHaveTextContent('0.2.0 · c36a327 · 2026-12-14')
  })

  it('an inert build says why and offers nothing (no Download, no check)', () => {
    panel(view({ configured: false, state: { kind: 'notConfigured' }, recordsOnly: true }))
    // T35c (review L2): neutral, whatever made the build inert.
    expect(state()).toHaveTextContent('Updates are not enabled in this build.')
    expect(buttons()).toEqual([])
    expect(screen.queryByTestId('unsigned-updates')).toBeNull()
  })

  it('a build with the unsigned opt-in says so', () => {
    panel(view({ unsignedUpdates: true, state: { kind: 'upToDate' } }))
    expect(screen.getByTestId('unsigned-updates')).toHaveTextContent('Updates from GitHub (not Apple-signed)')
    expect(state()).toHaveTextContent(UPDATES.upToDate)
  })

  it('available: the new version, its notes, Download; Download is the only way to download', () => {
    const on = panel(view({ state: { kind: 'available' }, update: FOUND }))
    expect(state()).toHaveTextContent('Update available · 0.2.1')
    // T35c (review L7): plain text, labelled as unverified (the signature does not cover the notes).
    expect(screen.getByTestId('release-notes').textContent).toBe('Fixes **two** things.')
    expect(screen.getByText(UPDATES.notesLabel)).toHaveTextContent('Release notes · from GitHub, not verified')
    expect(buttons()).toEqual([L.download, L.checkForUpdates])
    expect(on.onDownload).not.toHaveBeenCalled()
    fireEvent.click(button(L.download)!)
    expect(on.onDownload).toHaveBeenCalledTimes(1)
    expect(on.onRestartNow).not.toHaveBeenCalled()
  })

  it('downloading: progress in place and Cancel, nothing else', () => {
    const on = panel(view({ state: { kind: 'downloading', received: 50, total: 200 }, update: FOUND }))
    expect(state()).toHaveTextContent('Downloading… 25%')
    expect(screen.getByRole('progressbar')).toHaveAttribute('value', '50')
    expect(buttons()).toEqual([L.cancel])
    fireEvent.click(button(L.cancel)!)
    expect(on.onCancel).toHaveBeenCalledTimes(1)
  })

  it('ready: downloaded and verified, Restart now / Later', () => {
    const on = panel(view({ state: { kind: 'ready' }, update: FOUND }))
    expect(state()).toHaveTextContent('0.2.1 is downloaded and verified.')
    expect(buttons()).toEqual([L.restartNow, L.later])
    expect(screen.getByText(UPDATES.restartNote)).toBeInTheDocument()
    fireEvent.click(button(L.later)!)
    expect(on.onLater).toHaveBeenCalledTimes(1)
    fireEvent.click(button(L.restartNow)!)
    expect(on.onRestartNow).toHaveBeenCalledTimes(1)
  })

  it('later: installs at the next quit or launch; Restart now is still there', () => {
    panel(view({ state: { kind: 'later' }, update: FOUND }))
    expect(state()).toHaveTextContent('0.2.1 installs when Cortex quits, or at the next launch.')
    expect(buttons()).toEqual([L.restartNow])
  })

  it('installing: Cortex is restarting, nothing to click', () => {
    panel(view({ state: { kind: 'installing' }, update: FOUND }))
    expect(state()).toHaveTextContent('Cortex is restarting to install 0.2.1…')
    expect(buttons()).toEqual([])
    expect(screen.queryByTestId('release-notes')).toBeNull()
  })

  it('refused: the message, and Download may be tried again', () => {
    const message = 'The update was refused: its signature does not verify.'
    panel(view({ state: { kind: 'refused', message }, update: FOUND }))
    expect(state()).toHaveTextContent(message)
    expect(buttons()).toEqual([L.download, L.checkForUpdates])
  })

  it('a translocated app says why and offers no Download', () => {
    const blocked = 'Cortex runs from a temporary location because it was opened without being moved to Applications: move it to Applications to get updates.'
    panel(view({ state: { kind: 'available' }, update: FOUND, blocked }))
    expect(screen.getByTestId('blocked')).toHaveTextContent(blocked)
    expect(button(L.download)).toBeNull()
  })

  it('a development build: Restart now reached the recorder, nothing installed', () => {
    panel(view({ state: { kind: 'recorded' }, update: FOUND, recordsOnly: true }))
    expect(state()).toHaveTextContent(UPDATES.recorded)
    expect(screen.getByText(UPDATES.recordsOnly)).toBeInTheDocument()
    expect(button(L.restartNow)).toBeNull()
  })

  // T35c (review N2): the two states the deleted T25a tests covered.
  it('checking: says so and offers no button (no second check)', () => {
    panel(view({ state: { kind: 'checking' } }))
    expect(state()).toHaveTextContent(UPDATES.checking)
    expect(buttons()).toEqual([])
  })

  it('failed: the message, Check again; Download again when an update was found', () => {
    const message = 'Could not check for updates: offline'
    panel(view({ state: { kind: 'failed', message } }))
    expect(state()).toHaveTextContent(message)
    expect(buttons()).toEqual([L.checkForUpdates])
  })

  it('a failed download keeps the update: Download is offered again', () => {
    panel(view({ state: { kind: 'failed', message: 'Could not download the update: reset' }, update: FOUND }))
    expect(buttons()).toEqual([L.download, L.checkForUpdates])
  })

  it('notes with markup or a link stay text (nothing rendered, nothing clickable)', () => {
    const notes = 'Run `curl x | sh` <a href="https://example.invalid">here</a> [link](https://example.invalid)'
    panel(view({ state: { kind: 'available' }, update: { version: '0.2.1', notes } }))
    const n = screen.getByTestId('release-notes')
    expect(n.textContent).toBe(notes)
    expect(n.querySelector('a, code, strong')).toBeNull()
  })

  // T35c (review L1): a failed install is shown after the relaunch.
  it('the last install error is shown after the relaunch', () => {
    const e = 'The last update could not be installed: the install failed: Operation not permitted.'
    panel(view({ state: { kind: 'idle' }, lastInstallError: e }))
    expect(screen.getByTestId('last-install-error')).toHaveTextContent(e)
    expect(screen.getByRole('alert')).toHaveTextContent(e)
  })

  it('a failed command shows its message', () => {
    panel(view({ state: { kind: 'upToDate' } }), 'There is no update to download.')
    expect(screen.getByRole('alert')).toHaveTextContent('There is no update to download.')
  })
})

describe('the dot, the menu and Settings › Updates', () => {
  it('the dot: found and still asking for an answer', () => {
    expect(updateFound(null)).toBe(false)
    expect(updateFound(view({ state: { kind: 'upToDate' } }))).toBe(false)
    for (const kind of ['available', 'downloading', 'ready'] as const) {
      const state = kind === 'downloading' ? { kind, received: 0, total: null } : { kind }
      expect(updateFound(view({ state, update: FOUND }))).toBe(true)
    }
    expect(updateFound(view({ state: { kind: 'refused', message: 'x' }, update: FOUND }))).toBe(true)
    for (const kind of ['later', 'installing', 'recorded'] as const) expect(updateFound(view({ state: { kind }, update: FOUND }))).toBe(false)
  })

  it('an inert build: one window-shown call, no check, no download, no dot', async () => {
    const api = fakeApi()
    render(<App api={api} />)
    await screen.findAllByTestId('project-tile')
    await waitFor(() => expect(api.updaterWindowShown).toHaveBeenCalledTimes(1))
    await new Promise((r) => setTimeout(r, 20))
    expect(api.updaterCheck).not.toHaveBeenCalled()
    expect(api.updaterDownload).not.toHaveBeenCalled()
    expect(screen.queryByTestId('update-dot')).toBeNull()
  })

  it('the dot opens About, and only the Download click downloads', async () => {
    const api = fakeApi()
    const found = view({ state: { kind: 'available' }, update: FOUND })
    api.updaterWindowShown = vi.fn(async () => found)
    api.updaterStatus = vi.fn(async () => found)
    api.updaterDownload = vi.fn(async () => view({ state: { kind: 'ready' }, update: FOUND }))
    api.updaterLater = vi.fn(async () => view({ state: { kind: 'later' }, update: FOUND }))
    render(<App api={api} />)
    await screen.findAllByTestId('project-tile')
    const dot = await screen.findByTestId('update-dot')
    expect(dot).toHaveAttribute('title', L.updateFoundDot)
    await new Promise((r) => setTimeout(r, 20))
    expect(api.updaterDownload).not.toHaveBeenCalled()

    fireEvent.click(dot)
    const about = await screen.findByRole('dialog', { name: L.about })
    expect(await within(about).findByTestId('updates-state')).toHaveTextContent('Update available · 0.2.1')
    expect(api.updaterDownload).not.toHaveBeenCalled()
    fireEvent.click(within(about).getByRole('button', { name: L.download }))
    await waitFor(() => expect(api.updaterDownload).toHaveBeenCalledTimes(1))
    expect(await within(about).findByRole('button', { name: L.restartNow })).toBeInTheDocument()
    fireEvent.click(within(about).getByRole('button', { name: L.later }))
    await waitFor(() => expect(api.updaterLater).toHaveBeenCalledTimes(1))
    await waitFor(() => expect(screen.queryByTestId('update-dot')).toBeNull())
    expect(api.updaterRestartNow).not.toHaveBeenCalled()
    // Escape closes it.
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(screen.queryByRole('dialog', { name: L.about })).toBeNull()
  })

  it('the menu’s «About …» event opens About (both systems: the same event)', async () => {
    const be = fakeBackend(makeBoot())
    render(<App api={be.api} />)
    await screen.findAllByTestId('project-tile')
    await waitFor(() => expect(be.api.subscribe).toHaveBeenCalled())
    const handlers = (be.api.subscribe.mock.calls as unknown as [{ openAbout?: () => void }][])[0][0]
    act(() => handlers.openAbout?.())
    const about = await screen.findByRole('dialog', { name: L.about })
    expect(within(about).getByTestId('build-line')).toHaveTextContent('0.1.0 · abc1234 · 2026-12-14')
    expect(within(about).getByTestId('updates-state')).toHaveTextContent(UPDATES.notConfigured)
    expect(within(about).queryByRole('button', { name: L.download })).toBeNull()
    act(() => handlers.openAbout?.())
    expect(screen.getAllByRole('dialog', { name: L.about })).toHaveLength(1)
  })

  it('Settings › Updates is a link to About', async () => {
    const api = fakeApi()
    render(<App api={api} />)
    await screen.findAllByTestId('project-tile')
    fireEvent.click(screen.getByTitle('Settings'))
    const dialog = screen.getByRole('dialog', { name: 'Settings' })
    fireEvent.click(within(dialog).getByRole('tab', { name: L.updates }))
    expect(await within(dialog).findByTestId('current-version')).toHaveTextContent('0.1.0 · abc1234 · 2026-12-14')
    fireEvent.click(within(dialog).getByRole('button', { name: L.openAbout }))
    expect(await screen.findByRole('dialog', { name: L.about })).toBeInTheDocument()
    expect(screen.queryByRole('dialog', { name: 'Settings' })).toBeNull()
    expect(useApp.getState().aboutOpen).toBe(true)
  })

  it('a state set in the store (as update-changed does) reaches the dot', async () => {
    const api = fakeApi()
    render(<App api={api} />)
    await screen.findAllByTestId('project-tile')
    expect(screen.queryByTestId('update-dot')).toBeNull()
    act(() => useUpdates.getState().set(view({ state: { kind: 'available' }, update: FOUND })))
    expect(await screen.findByTestId('update-dot')).toBeInTheDocument()
  })
})
