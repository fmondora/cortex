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
  it('mostra 3 progetti con le iniziali in un quadrato e segna quello mancante', () => {
    start()
    const tiles = screen.getAllByTestId('project-tile')
    expect(tiles).toHaveLength(3)
    expect(tiles.map((t) => t.querySelector('[data-initials]')?.textContent)).toEqual(['Al', 'Be', 'GM'])
    // Quadrati, non cerchi.
    tiles.forEach((t) => expect(t.querySelector('.rounded-full.size-10')).toBeNull())
    const missing = screen.getAllByTestId('missing-mark')
    expect(missing).toHaveLength(1)
    expect(tiles[2]).toContainElement(missing[0])
    expect(tiles[2]).toHaveAccessibleName('gamma mancante · cartella mancante')
  })

  it('le iniziali', () => {
    expect(initials('alfa')).toBe('Al')
    expect(initials('gamma mancante')).toBe('GM')
    expect(initials('second-me')).toBe('SM')
    expect(initials('  ')).toBe('?')
  })

  it('la sezione Bot senza bot: «Tutti (0)» e «Nuovo bot»', () => {
    start()
    expect(screen.getByTestId('all-bots')).toHaveTextContent('Tutti (0)')
    expect(screen.getByRole('button', { name: 'Nuovo bot' })).toBeInTheDocument()
    expect(screen.queryAllByTestId('bot-tile')).toHaveLength(0)
  })

  it('clic su un progetto lo apre e lo ricorda', async () => {
    const api = start()
    fireEvent.click(screen.getAllByTestId('project-tile')[1])
    expect(screen.getByTestId('project-title')).toHaveTextContent('beta')
    // T11: il luogo va in `tauri-state.json`, non più in `lastLocation`.
    await waitFor(() => expect(api.updateState).toHaveBeenCalledWith(expect.objectContaining({ location: { kind: 'project', id: THREE[1].id } })))
    expect(api.setSettings).not.toHaveBeenCalledWith(expect.objectContaining({ lastLocation: expect.anything() }))
  })
})

describe('⌘B', () => {
  it('chiude e riapre la barra 2 e salva se scrivibile', () => {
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

  it('in sola lettura resta in memoria e il banner lo dice una volta', () => {
    const api = start(makeBoot({ dataDir: { path: '/tmp/h', isolated: false, writable: false, readonlyReason: { kind: 'realDataProtected' } } }))
    fireEvent.keyDown(window, { key: 'b', metaKey: true })
    fireEvent.keyDown(window, { key: 'b', metaKey: true })
    fireEvent.keyDown(window, { key: 'b', metaKey: true })
    expect(screen.getByTestId('sidebar2')).toHaveAttribute('data-open', 'false')
    expect(api.setSettings).not.toHaveBeenCalled()
    expect(screen.getAllByText(/valgono solo per questa apertura/)).toHaveLength(1)
  })

  it('ignora B senza ⌘', () => {
    start()
    fireEvent.keyDown(window, { key: 'b' })
    expect(screen.getByTestId('sidebar2')).toHaveAttribute('data-open', 'true')
  })
})

describe('banner di sola lettura', () => {
  const cases: [ReadonlyReason, RegExp][] = [
    [{ kind: 'realDataProtected' }, /Dati reali protetti: Cortex Tauri li legge ma non li cambia finché non fai il passaggio \(Impostazioni › Dati\)\. Per provare usa CORTEX_DATA_DIR\./],
    [{ kind: 'swiftAppRunning' }, /Cortex \(Swift\) è aperto: sola lettura\./],
    [{ kind: 'otherInstance', app: 'tauri', pid: 4242 }, /Un'altra istanza di Cortex Tauri .*pid 4242.*sola lettura/],
    [{ kind: 'otherInstance', app: 'swift', pid: 77 }, /Cortex \(Swift\) .*pid 77/],
    [{ kind: 'notWritable' }, /non è scrivibile/],
  ]
  it.each(cases)('%o', (reason, text) => {
    expect(readonlyMessage(reason)).toMatch(text)
    start(makeBoot({ dataDir: { path: '/tmp/h', isolated: false, writable: false, readonlyReason: reason } }))
    expect(screen.getByRole('status')).toHaveTextContent(text)
  })

  it('nessun banner se scrivibile', () => {
    start()
    expect(screen.queryByText(/sola lettura/)).toBeNull()
  })
})

describe('riapertura e temi', () => {
  it('riapre l’ultimo progetto, o il primo se non c’è più', () => {
    expect(initialSelection(THREE, { ...DEFAULT_SETTINGS, lastLocation: { kind: 'project', id: THREE[2].id } })).toEqual({ kind: 'project', id: THREE[2].id })
    expect(initialSelection(THREE, { ...DEFAULT_SETTINGS, lastLocation: { kind: 'project', id: 'sparito' } })).toEqual({ kind: 'project', id: THREE[0].id })
    expect(initialSelection([], DEFAULT_SETTINGS)).toEqual({ kind: 'none' })
  })

  it('il riquadro prende il tema del progetto, la radice e la barra 1 quello dell’app', async () => {
    render(<App api={fakeApi(makeBoot({ settings: { ...DEFAULT_SETTINGS, themeId: 'sacredspace', lastLocation: { kind: 'project', id: THREE[1].id } } }))} />)
    await screen.findAllByTestId('project-tile')
    expect(screen.getByRole('main')).toHaveAttribute('data-look', 'teamsystem')
    expect(screen.getByTestId('sidebar2')).toHaveAttribute('data-look', 'teamsystem')
    expect(document.documentElement.dataset.look).toBe('sacredspace')
    // La barra 1 non ha un tema suo: eredita dalla radice.
    expect(screen.getByRole('complementary', { name: 'Navigazione' })).not.toHaveAttribute('data-look')
    fireEvent.click(screen.getAllByTestId('project-tile')[0])
    expect(screen.getByRole('main')).toHaveAttribute('data-look', 'sacredspace')
    expect(screen.getByTestId('project-theme')).toHaveTextContent("Come l'app")
  })

  it('le Impostazioni cambiano il tema subito', async () => {
    const api = fakeApi()
    render(<App api={api} />)
    await screen.findAllByTestId('project-tile')
    fireEvent.click(screen.getByTitle('Impostazioni'))
    const dialog = screen.getByRole('dialog', { name: 'Impostazioni' })
    fireEvent.click(within(dialog).getByRole('radio', { name: /^SacredSpace/ }))
    expect(useApp.getState().settings.themeId).toBe('sacredspace')
    expect(document.documentElement.dataset.look).toBe('sacredspace')
    fireEvent.click(within(dialog).getByRole('radio', { name: 'Inversa' }))
    expect(document.documentElement.dataset.mode).toBe('dark')
    expect(api.setSettings).toHaveBeenLastCalledWith({ variant: 'dark' })
  })
})

describe('smoke', () => {
  it('riporta ciò che è nel DOM', async () => {
    const boot = makeBoot({ smoke: true })
    const api = fakeApi(boot)
    render(<App api={api} />)
    await screen.findAllByTestId('project-tile')
    await new Promise((r) => setTimeout(r, 10))
    expect(api.smokeReport).toHaveBeenCalledTimes(1)
    expect(api.smokeReport).toHaveBeenCalledWith({ rendered: true, theme: 'system', projects: 3, missing: 1 })
  })

  it('senza smoke non riporta nulla', async () => {
    const api = fakeApi()
    render(<App api={api} />)
    await screen.findAllByTestId('project-tile')
    await new Promise((r) => setTimeout(r, 10))
    expect(api.smokeReport).not.toHaveBeenCalled()
  })
})
