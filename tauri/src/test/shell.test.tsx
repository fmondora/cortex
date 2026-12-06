import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import App, { Shell } from '../App'
import { initials } from '../shell/Rail'
import { readonlyMessage } from '../shell/ReadOnlyBanner'
import { DEFAULT_SETTINGS, initialSelection, useApp } from '../state/store'
import type { BootInfo, ReadonlyReason } from '../ipc/types'
import { fakeApi, makeBoot, resetStore, THREE } from './helpers'

function start(boot: BootInfo = makeBoot()) {
  const api = fakeApi(boot)
  act(() => useApp.getState().init(boot, api))
  render(<Shell />)
  return api
}

beforeEach(() => resetStore())

describe('barra 1', () => {
  it('shows 3 projects with initials in a square and marks the missing one', () => {
    start()
    const tiles = screen.getAllByTestId('project-tile')
    expect(tiles).toHaveLength(3)
    expect(tiles.map((t) => t.querySelector('[data-initials]')?.textContent)).toEqual(['Al', 'Be', 'GM'])
    // Squares, not circles.
    tiles.forEach((t) => expect(t.querySelector('.rounded-full.size-10')).toBeNull())
    const missing = screen.getAllByTestId('missing-mark')
    expect(missing).toHaveLength(1)
    expect(tiles[2]).toContainElement(missing[0])
    expect(tiles[2]).toHaveAccessibleName('gamma mancante · missing folder')
  })

  it('le iniziali', () => {
    expect(initials('alfa')).toBe('Al')
    expect(initials('gamma mancante')).toBe('GM')
    expect(initials('second-me')).toBe('SM')
    expect(initials('  ')).toBe('?')
  })

  it('the Bots section without bots: «All (0)» and «New bot»', () => {
    start()
    expect(screen.getByTestId('all-bots')).toHaveTextContent('All (0)')
    expect(screen.getByRole('button', { name: 'New bot' })).toBeInTheDocument()
    expect(screen.queryAllByTestId('bot-tile')).toHaveLength(0)
  })

  it('clicking a project opens it and remembers it', async () => {
    const api = start()
    fireEvent.click(screen.getAllByTestId('project-tile')[1])
    expect(screen.getByTestId('project-title')).toHaveTextContent('beta')
    // T11: the place goes into `tauri-state.json`, no longer into `lastLocation`.
    await waitFor(() => expect(api.updateState).toHaveBeenCalledWith(expect.objectContaining({ location: { kind: 'project', id: THREE[1].id } })))
    expect(api.setSettings).not.toHaveBeenCalledWith(expect.objectContaining({ lastLocation: expect.anything() }))
  })
})

describe('⌘B', () => {
  it('closes and reopens sidebar 2 and saves if writable', () => {
    const api = start()
    const side = screen.getByTestId('sidebar2')
    expect(side).toHaveAttribute('data-open', 'true')
    fireEvent.keyDown(window, { key: 'b', metaKey: true })
    expect(side).toHaveAttribute('data-open', 'false')
    expect(api.setSettings).toHaveBeenLastCalledWith({ sidebar2Collapsed: true })
    fireEvent.keyDown(window, { key: 'B', metaKey: true })
    expect(side).toHaveAttribute('data-open', 'true')
    expect(api.setSettings).toHaveBeenLastCalledWith({ sidebar2Collapsed: false })
  })

  it('read-only: stays in memory and the banner says so once', () => {
    const api = start(makeBoot({ dataDir: { path: '/tmp/h', isolated: false, writable: false, readonlyReason: { kind: 'realDataProtected' } } }))
    fireEvent.keyDown(window, { key: 'b', metaKey: true })
    fireEvent.keyDown(window, { key: 'b', metaKey: true })
    fireEvent.keyDown(window, { key: 'b', metaKey: true })
    expect(screen.getByTestId('sidebar2')).toHaveAttribute('data-open', 'false')
    expect(api.setSettings).not.toHaveBeenCalled()
    expect(screen.getAllByText(/last only for this launch/)).toHaveLength(1)
  })

  it('ignores B without ⌘', () => {
    start()
    fireEvent.keyDown(window, { key: 'b' })
    expect(screen.getByTestId('sidebar2')).toHaveAttribute('data-open', 'true')
  })
})

describe('read-only banner', () => {
  const cases: [ReadonlyReason, RegExp][] = [
    [{ kind: 'realDataProtected' }, /Real data protected: Cortex Tauri reads it but does not change it until you do the switch-over \(Settings › Data\)\. To try things out, use CORTEX_DATA_DIR\./],
    [{ kind: 'swiftAppRunning' }, /Cortex \(Swift\) is open: read-only\./],
    [{ kind: 'otherInstance', app: 'tauri', pid: 4242 }, /Another instance of Cortex Tauri .*pid 4242.*read-only/],
    [{ kind: 'otherInstance', app: 'swift', pid: 77 }, /Cortex \(Swift\) .*pid 77/],
    [{ kind: 'notWritable' }, /is not writable/],
  ]
  it.each(cases)('%o', (reason, text) => {
    expect(readonlyMessage(reason)).toMatch(text)
    start(makeBoot({ dataDir: { path: '/tmp/h', isolated: false, writable: false, readonlyReason: reason } }))
    expect(screen.getByRole('status')).toHaveTextContent(text)
  })

  it('no banner if writable', () => {
    start()
    expect(screen.queryByText(/sola lettura/)).toBeNull()
  })
})

describe('reopening and themes', () => {
  it('reopens the last project, or the first one if it is gone', () => {
    expect(initialSelection(THREE, { ...DEFAULT_SETTINGS, lastLocation: { kind: 'project', id: THREE[2].id } })).toEqual({ kind: 'project', id: THREE[2].id })
    expect(initialSelection(THREE, { ...DEFAULT_SETTINGS, lastLocation: { kind: 'project', id: 'sparito' } })).toEqual({ kind: 'project', id: THREE[0].id })
    expect(initialSelection([], DEFAULT_SETTINGS)).toEqual({ kind: 'none' })
  })

  it("the pane takes the project's theme, the root and bar 1 the app's", async () => {
    render(<App api={fakeApi(makeBoot({ settings: { ...DEFAULT_SETTINGS, themeId: 'sacredspace', lastLocation: { kind: 'project', id: THREE[1].id } } }))} />)
    await screen.findAllByTestId('project-tile')
    expect(screen.getByRole('main')).toHaveAttribute('data-look', 'teamsystem')
    expect(screen.getByTestId('sidebar2')).toHaveAttribute('data-look', 'teamsystem')
    expect(document.documentElement.dataset.look).toBe('sacredspace')
    // Bar 1 has no theme of its own: it inherits from the root.
    expect(screen.getByRole('complementary', { name: 'Navigation' })).not.toHaveAttribute('data-look')
    fireEvent.click(screen.getAllByTestId('project-tile')[0])
    expect(screen.getByRole('main')).toHaveAttribute('data-look', 'sacredspace')
    expect(screen.getByTestId('project-theme')).toHaveTextContent("Same as the app")
  })

  it('Settings change the theme at once', async () => {
    const api = fakeApi()
    render(<App api={api} />)
    await screen.findAllByTestId('project-tile')
    fireEvent.click(screen.getByTitle('Settings'))
    const dialog = screen.getByRole('dialog', { name: 'Settings' })
    fireEvent.click(within(dialog).getByRole('radio', { name: /^SacredSpace/ }))
    expect(useApp.getState().settings.themeId).toBe('sacredspace')
    expect(document.documentElement.dataset.look).toBe('sacredspace')
    fireEvent.click(within(dialog).getByRole('radio', { name: 'Inverse' }))
    expect(document.documentElement.dataset.mode).toBe('dark')
    expect(api.setSettings).toHaveBeenLastCalledWith({ variant: 'dark' })
  })
})

describe('smoke', () => {
  it('reports what is in the DOM', async () => {
    const boot = makeBoot({ smoke: true })
    const api = fakeApi(boot)
    render(<App api={api} />)
    await screen.findAllByTestId('project-tile')
    await new Promise((r) => setTimeout(r, 10))
    expect(api.smokeReport).toHaveBeenCalledTimes(1)
    expect(api.smokeReport).toHaveBeenCalledWith({ rendered: true, theme: 'system', projects: 3, missing: 1 })
  })

  it('without smoke it reports nothing', async () => {
    const api = fakeApi()
    render(<App api={api} />)
    await screen.findAllByTestId('project-tile')
    await new Promise((r) => setTimeout(r, 10))
    expect(api.smokeReport).not.toHaveBeenCalled()
  })
})
