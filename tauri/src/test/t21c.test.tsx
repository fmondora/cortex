// T21c (I15 B1, B2, B7, B8): shell usability. One switcher (the pane's; sidebar 2 follows it), an editor
// header that fits a 360 px split pane (file name first, the mode switch collapsed to a menu), sidebar 2
// resizable and remembered with its texts truncated behind tooltips, ⌘, for Settings.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Shell } from '../App'
import { middleFolders } from '../files/FileTree'
import { HEADER_COMPACT_PX, HEADER_NARROW_PX } from '../files/FilesPane'
import type { AppStateFile } from '../ipc/types'
import { SIDEBAR2_DEFAULT_WIDTH, SIDEBAR2_MAX_WIDTH, SIDEBAR2_MIN_WIDTH, SIDEBAR2_STEP } from '../shell/Sidebar2Frame'
import { sidebarSection } from '../shell/Sidebar2'
import { useFiles } from '../state/files'
import { sidebarTabFor } from '../state/resume'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L, P as PHRASES, T } from '../ui/labels'
import { conversation, emptyState, fakeBackend, makeBot, makeBoot, resetStore, sessionView, THREE } from './helpers'

const P = THREE[0].id
const LONG = 'A very long note title that will never fit in the narrow column of the sidebar'
const FILES: Record<string, string> = {
  'notes/deep/inner/alpha.md': `# ${LONG}\n\nText.\n`,
  'notes/beta.md': '# Beta\n\nText.\n',
  'README.md': '# Readme\n',
}

type Opts = { pane?: 'files' | 'chat'; sidebarTab?: 'chat' | 'files'; width?: number; folders?: boolean }

function start(opts: Opts = {}) {
  const state: AppStateFile = { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: opts.pane ?? 'files', ...(opts.sidebarTab ? { sidebarTab: opts.sidebarTab } : {}) } } }
  const boot = makeBoot({ state })
  if (opts.width !== undefined) boot.settings = { ...boot.settings, sidebar2Width: opts.width }
  const chats = [conversation('C1', P, [], { title: `Chat about ${LONG}` })]
  const sessions = [sessionView('S1', P, { title: `Session on ${LONG}`, branch: 'cortex/a-very-long-branch-name-for-the-session' })]
  const bots = [makeBot(1, { name: 'Reviewer with a long bot name for the column', enabledProjects: [P] })]
  const be = fakeBackend(boot, chats, sessions, [], [], FILES, bots)
  act(() => useApp.getState().init(boot, be.api))
  if (opts.folders) act(() => useApp.setState({ settings: { ...useApp.getState().settings, notesView: 'folders' } }))
  act(() => useFiles.getState().setApi(be.api))
  render(<Shell />)
  return be
}

const side = () => screen.getByTestId('sidebar2')
const section = () => screen.getByTestId('sidebar2-content').getAttribute('data-section')
const paneTabs = () => within(screen.getByRole('tablist', { name: L.projectPane }))
/** Every tablist that offers the area's sections (Chat · … · Knowledge …). */
const switchers = () => screen.queryAllByRole('tablist').filter((t) => within(t).queryAllByRole('tab').some((x) => x.textContent === L.knowledge))
const rect = (width: number) => ({ x: 0, y: 0, top: 0, left: 0, right: width, bottom: 40, width, height: 40, toJSON: () => ({}) }) as DOMRect

beforeEach(() => resetStore())
afterEach(() => vi.restoreAllMocks())

describe('criterion 1 (B1): one switcher, sidebar 2 follows the pane', () => {
  it('a Knowledge pane with sidebar 2: exactly one Chat/Terminal/Knowledge/Agents switcher and one Knowledge tree', async () => {
    start({ folders: true })
    await screen.findByRole('tree', { name: /Notes and files of/ })
    expect(switchers()).toHaveLength(1)
    expect(within(switchers()[0]).getAllByRole('tab').map((t) => t.textContent)).toEqual([L.chat, L.terminal, L.knowledge, L.agents])
    expect(within(side()).queryAllByRole('tab')).toHaveLength(0)
    expect(screen.getAllByRole('tree')).toHaveLength(1)
    expect(screen.getAllByTestId('knowledge-sources')).toHaveLength(1)
    expect(within(side()).getByTestId('knowledge-sources')).toBeInTheDocument()
  })

  it('switching the pane switches the sidebar', async () => {
    start({ pane: 'chat' })
    expect(section()).toBe('chat')
    expect(await within(side()).findByText(`Chat about ${LONG}`)).toBeInTheDocument()
    fireEvent.click(paneTabs().getByRole('tab', { name: L.terminal }))
    expect(section()).toBe('work')
    expect(await within(side()).findByRole('list', { name: L.sessions })).toBeInTheDocument()
    fireEvent.click(paneTabs().getByRole('tab', { name: L.knowledge }))
    expect(section()).toBe('files')
    expect(within(side()).getByTestId('knowledge-sources')).toBeInTheDocument()
    fireEvent.click(paneTabs().getByRole('tab', { name: L.agents }))
    expect(section()).toBe('agents')
    expect(within(side()).getByTestId('open-agentic-map')).toBeInTheDocument()
    fireEvent.click(paneTabs().getByRole('tab', { name: L.chat }))
    expect(section()).toBe('chat')
    expect(switchers()).toHaveLength(1)
  })

  it('an old state with sidebarTab "chat" and pane Knowledge renders the same as "files"', async () => {
    const shape = async () => {
      await waitFor(() => expect(screen.getAllByTestId('knowledge-sources')).toHaveLength(1))
      const where = within(side()).queryByTestId('knowledge-sources') ? 'sidebar' : 'pane'
      return { section: section(), where, switchers: switchers().length, trees: screen.queryAllByRole('tree').length, sidebarTabs: within(side()).queryAllByRole('tab').length }
    }
    start({ sidebarTab: 'chat' })
    const old = await shape()
    cleanup()
    resetStore()
    start({ sidebarTab: 'files' })
    expect(await shape()).toEqual(old)
    expect(old).toEqual({ section: 'files', where: 'sidebar', switchers: 1, trees: 0, sidebarTabs: 0 })
  })

  it('the pane → sidebar mapping, and the saved key it still writes', () => {
    expect(sidebarSection('chat')).toBe('chat')
    expect(sidebarSection('terminal')).toBe('work')
    expect(sidebarSection('session')).toBe('work')
    expect(sidebarSection('files')).toBe('files')
    expect(sidebarSection('agents')).toBe('agents')
    expect(sidebarSection(undefined)).toBe('chat')
    expect(sidebarTabFor('terminal')).toBe('agents')
    expect(sidebarTabFor('files')).toBe('files')
    expect(sidebarTabFor('settings')).toBeNull()
  })

  it('the bot sidebar follows the bot pane too', async () => {
    start({ pane: 'chat' })
    const { useBots } = await import('../state/bots')
    await waitFor(() => expect(useBots.getState().load?.bots.length).toBe(1))
    act(() => useApp.getState().select({ kind: 'bot', id: useBots.getState().load!.bots[0].config.id }))
    const pane = () => within(screen.getByRole('tablist', { name: L.botPane }))
    expect(within(side()).queryAllByRole('tab')).toHaveLength(0)
    fireEvent.click(pane().getByRole('tab', { name: L.knowledge }))
    expect(section()).toBe('files')
    fireEvent.click(pane().getByRole('tab', { name: L.agents }))
    expect(section()).toBe('agents')
    expect(switchers()).toHaveLength(1)
  })
})

describe('criterion 2 (B2): an editor header that fits', () => {
  /** Header widths as a 360 px split pane would give them (jsdom has no layout). */
  const paneWidth = (w: number) =>
    vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(function (this: Element) {
      return (this as HTMLElement).dataset?.testid === 'file-header' ? rect(w) : rect(0)
    })

  it('in a 360 px split pane: the file name first, the mode switch collapsed to one menu, the folders shortened', async () => {
    paneWidth(360)
    start()
    await act(async () => void (await import('../files/NoteEditor')))
    act(() => useFiles.getState().openFile(P, 'notes/deep/inner/alpha.md'))
    await waitFor(() => expect(screen.getAllByTestId('file-header')).toHaveLength(1))
    act(() => void useFiles.getState().splitPane(P, 'row'))
    act(() => useFiles.getState().openFile(P, 'notes/beta.md'))
    await waitFor(() => expect(screen.getAllByTestId('file-header')).toHaveLength(2))
    const headers = screen.getAllByTestId('file-header')
    await waitFor(() => expect(headers.every((h) => within(h).queryByTestId('note-view-menu'))).toBe(true))
    for (const h of headers) {
      expect(h).toHaveAttribute('data-narrow', 'true')
      // One control for the mode: no three-way switch to squeeze.
      expect(within(h).queryByRole('radiogroup', { name: L.noteView })).toBeNull()
      expect(within(h).getAllByRole('button', { name: /^Note view: / })).toHaveLength(1)
      // The name is the first thing in the path, never cut in favour of the folders.
      const nav = within(h).getByRole('navigation', { name: L.path })
      expect(nav.firstElementChild).toBe(within(h).getByTestId('path-file'))
      // «Beside the chat» is its icon (the text stays for screen readers).
      expect(within(within(h).getByTestId('beside-the-chat')).getByText(L.besideTheChat)).toHaveClass('sr-only')
    }
    expect(headers.map((h) => within(h).getByTestId('path-file').textContent)).toEqual(['alpha.md', 'beta.md'])
    // Folders: the first and the last, the middle as «…» (its folders in the tooltip), the full path on the nav.
    const first = within(headers[0])
    expect(first.getByTestId('path-ellipsis')).toHaveAttribute('title', 'notes / deep')
    expect([...first.getByTestId('path-folders').querySelectorAll('[data-crumb]')].map((b) => b.textContent)).toEqual(['alfa', 'inner'])
    expect(first.getByRole('navigation', { name: L.path })).toHaveAttribute('title', 'alfa / notes / deep / inner / alpha.md')
    // The menu changes the mode.
    fireEvent.click(first.getByRole('button', { name: T.noteViewIs('Live') }))
    fireEvent.click(within(screen.getByRole('menu', { name: L.noteView })).getByRole('menuitemradio', { name: 'Read' }))
    expect(useFiles.getState().mode).toBe('read')
    expect(screen.queryByRole('menu', { name: L.noteView })).toBeNull()
    expect(first.getByRole('button', { name: T.noteViewIs('Read') })).toBeInTheDocument()
  })

  it('a wide header keeps the three-way switch and every folder', async () => {
    paneWidth(HEADER_COMPACT_PX + 100)
    start()
    act(() => useFiles.getState().openFile(P, 'notes/deep/inner/alpha.md'))
    const h = await screen.findByTestId('file-header')
    await waitFor(() => expect(within(h).getByRole('radiogroup', { name: L.noteView })).toBeInTheDocument())
    expect(h).toHaveAttribute('data-narrow', 'false')
    expect(within(h).queryByTestId('note-view-menu')).toBeNull()
    expect([...within(h).getByTestId('path-folders').querySelectorAll('[data-crumb]')].map((b) => b.textContent)).toEqual(['alfa', 'notes', 'deep', 'inner'])
    expect(within(within(h).getByTestId('beside-the-chat')).getByText(L.besideTheChat)).not.toHaveClass('sr-only')
  })

  it('between the two widths: the three-way switch, «Beside the chat» as its icon (the name keeps its room)', async () => {
    paneWidth(HEADER_NARROW_PX + 20)
    start()
    act(() => useFiles.getState().openFile(P, 'notes/beta.md'))
    const h = await screen.findByTestId('file-header')
    await waitFor(() => expect(within(h).getByRole('radiogroup', { name: L.noteView })).toBeInTheDocument())
    expect(h).toHaveAttribute('data-narrow', 'false')
    expect(within(within(h).getByTestId('beside-the-chat')).getByText(L.besideTheChat)).toHaveClass('sr-only')
  })

  it('middle folders: first and last, nothing in between when narrow', () => {
    expect(middleFolders(['a', 'b', 'c', 'd'], true)).toEqual(['a', null, 'd'])
    expect(middleFolders(['a', 'b'], true)).toEqual(['a', 'b'])
    expect(middleFolders(['a', 'b', 'c'], false)).toEqual(['a', 'b', 'c'])
  })
})

describe('criterion 3 (B7): sidebar 2 width and text', () => {
  const sep = () => screen.getByRole('separator', { name: L.resizeSidebar })
  const width = () => Number(side().getAttribute('data-width'))

  it('default 300 px; dragging the edge resizes it, saved once on release as sidebar2Width', () => {
    const be = start({ pane: 'chat' })
    expect(width()).toBe(SIDEBAR2_DEFAULT_WIDTH)
    expect(side().style.width).toBe('300px')
    expect(sep()).toHaveAttribute('title', PHRASES.resizeSidebarHint)
    fireEvent.pointerDown(sep(), { button: 0, clientX: 300, pointerId: 1 })
    fireEvent.pointerMove(window, { clientX: 350, pointerId: 1 })
    expect(width()).toBe(350)
    expect(be.api.setSettings).not.toHaveBeenCalled()
    fireEvent.pointerMove(window, { clientX: 2000, pointerId: 1 })
    expect(width()).toBe(SIDEBAR2_MAX_WIDTH)
    fireEvent.pointerUp(window, { clientX: 380, pointerId: 1 })
    expect(width()).toBe(380)
    expect(be.api.setSettings).toHaveBeenCalledTimes(1)
    expect(be.api.setSettings).toHaveBeenCalledWith({ sidebar2Width: 380 })
    expect(useApp.getState().settings.sidebar2Width).toBe(380)
    expect(screen.getByLabelText(L.projectBar)).toHaveStyle({ width: '380px' })
  })

  it('a cancelled drag changes nothing', () => {
    const be = start({ pane: 'chat' })
    fireEvent.pointerDown(sep(), { button: 0, clientX: 300, pointerId: 1 })
    fireEvent.pointerMove(window, { clientX: 400, pointerId: 1 })
    expect(width()).toBe(400)
    fireEvent.pointerCancel(window, { clientX: 0, pointerId: 1 })
    expect(width()).toBe(SIDEBAR2_DEFAULT_WIDTH)
    expect(be.api.setSettings).not.toHaveBeenCalled()
  })

  it('keyboard resize on the edge, clamped to 240–480; double-click resets to the default (key removed)', () => {
    const be = start({ pane: 'chat', width: 300 })
    fireEvent.keyDown(sep(), { key: 'ArrowRight' })
    expect(width()).toBe(300 + SIDEBAR2_STEP)
    fireEvent.keyDown(sep(), { key: 'ArrowLeft' })
    fireEvent.keyDown(sep(), { key: 'ArrowLeft' })
    expect(width()).toBe(300 - SIDEBAR2_STEP)
    fireEvent.keyDown(sep(), { key: 'Home' })
    expect(width()).toBe(SIDEBAR2_MIN_WIDTH)
    fireEvent.keyDown(sep(), { key: 'ArrowLeft' })
    expect(width()).toBe(SIDEBAR2_MIN_WIDTH)
    fireEvent.keyDown(sep(), { key: 'End' })
    expect(width()).toBe(SIDEBAR2_MAX_WIDTH)
    expect(sep()).toHaveAttribute('aria-valuenow', String(SIDEBAR2_MAX_WIDTH))
    fireEvent.doubleClick(sep())
    expect(width()).toBe(SIDEBAR2_DEFAULT_WIDTH)
    expect(be.api.setSettings).toHaveBeenLastCalledWith({ sidebar2Width: null })
    expect('sidebar2Width' in useApp.getState().settings).toBe(false)
  })

  it('the saved width comes back at launch (clamped); the bot sidebar uses it too', async () => {
    start({ pane: 'chat', width: 9999 })
    expect(width()).toBe(SIDEBAR2_MAX_WIDTH)
    cleanup()
    resetStore()
    start({ pane: 'chat', width: 360 })
    expect(width()).toBe(360)
    const { useBots } = await import('../state/bots')
    await waitFor(() => expect(useBots.getState().load?.bots.length).toBe(1))
    act(() => useApp.getState().select({ kind: 'bot', id: useBots.getState().load!.bots[0].config.id }))
    expect(screen.getByLabelText(L.botBar)).toHaveStyle({ width: '360px' })
  })

  it('every truncated text in sidebar 2 has a tooltip, on every pane; short search placeholder; the bots counter', async () => {
    start({ pane: 'chat' })
    const check = (where: string) => {
      const naked = [...side().querySelectorAll('.truncate')].filter((el) => !el.closest('[title]'))
      expect(
        naked.map((el) => `${where}: ${el.textContent}`),
        'text cut without a tooltip',
      ).toEqual([])
    }
    await within(side()).findByText(`Chat about ${LONG}`)
    await waitFor(() => expect(within(side()).getByTestId('bot-queue')).toHaveTextContent(T.botsRunning(0, 2)))
    expect(T.botsRunning(0, 2)).toBe('Bots: 0 of 2 running')
    expect(within(side()).getByTestId('bot-queue')).toHaveAttribute('title', T.botsQueueHint(0, 2, 0))
    expect(within(side()).getByTestId('bot-queue')).toHaveClass('whitespace-nowrap')
    check('chat')
    act(() => useWork.getState().setPane(P, 'session'))
    await within(side()).findByText(`Session on ${LONG}`)
    check('work')
    act(() => useWork.getState().setPane(P, 'files'))
    await within(side()).findByText(LONG)
    const field = within(side()).getByRole('searchbox', { name: L.searchKnowledge })
    expect(field).toHaveAttribute('placeholder', 'Search')
    expect(field.closest('label')).toHaveAttribute('title', `${L.searchKnowledge} (⇧⌘F)`)
    // The group headers: the name truncates (with its tooltip), the count never shrinks.
    for (const c of within(side()).getAllByTestId('group-count')) expect(c).toHaveClass('shrink-0')
    check('files')
    act(() => useApp.setState({ settings: { ...useApp.getState().settings, notesView: 'folders' } }))
    await within(side()).findByRole('tree')
    check('files › folders')
    act(() => useWork.getState().setPane(P, 'agents'))
    await within(side()).findByTestId('open-agentic-map')
    check('agents')
  })
})

describe('criterion 4 (B8): ⌘, opens Settings', () => {
  it('from a focused text field; pressed again it does not stack', async () => {
    start({ pane: 'chat' })
    const input = await screen.findByRole('textbox', { name: 'Message' })
    act(() => input.focus())
    expect(screen.queryByRole('dialog', { name: L.settings })).toBeNull()
    fireEvent.keyDown(input, { key: ',', metaKey: true })
    expect(await screen.findByRole('dialog', { name: L.settings })).toBeInTheDocument()
    fireEvent.keyDown(document.activeElement ?? window, { key: ',', metaKey: true })
    fireEvent.keyDown(window, { key: ',', ctrlKey: true })
    expect(screen.getAllByRole('dialog', { name: L.settings })).toHaveLength(1)
    // ⌘⇧, and a plain comma are not the shortcut.
    act(() => useApp.getState().setSettingsOpen(false))
    fireEvent.keyDown(input, { key: ',' })
    fireEvent.keyDown(input, { key: ',', metaKey: true, shiftKey: true })
    expect(screen.queryByRole('dialog', { name: L.settings })).toBeNull()
  })

  it('the app menu’s «Settings…» event opens it too', async () => {
    const be = start({ pane: 'chat' })
    await waitFor(() => expect(be.api.subscribe).toHaveBeenCalled())
    const handlers = (be.api.subscribe.mock.calls as unknown as [{ openSettings?: () => void }][])[0][0]
    act(() => handlers.openSettings?.())
    expect(await screen.findByRole('dialog', { name: L.settings })).toBeInTheDocument()
    act(() => handlers.openSettings?.())
    expect(screen.getAllByRole('dialog', { name: L.settings })).toHaveLength(1)
  })
})
