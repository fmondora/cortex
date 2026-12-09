// T11: pick up where you left off. Criteria 3 (two projects, each with its own place, also after a
// restart), 4 (the fallbacks), 5 view side (the switch reopens only what Rust says, only for the open
// project), 7 (temporary folder: banner and line in Settings, never in the smokes).
// Fake in-memory backend: the «restart» is a new launch with the state the backend saved.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { beforeEach, describe, expect, it, vi } from 'vitest'

vi.mock('@xterm/xterm', () => ({
  Terminal: class {
    options: Record<string, unknown> = {}
    cols = 80
    rows = 24
    parser = { registerOscHandler: () => ({ dispose() {} }) }
    onLineFeed() {
      return { dispose() {} }
    }
    onWriteParsed() {
      return { dispose() {} }
    }
    attachCustomKeyEventHandler() {}
    onData() {
      return { dispose() {} }
    }
    onResize() {
      return { dispose() {} }
    }
    loadAddon() {}
    open() {}
    write() {}
    focus() {}
    hasSelection() {
      return false
    }
    getSelection() {
      return ''
    }
    dispose() {}
  },
}))
vi.mock('@xterm/addon-webgl', () => ({ WebglAddon: class { onContextLoss() { return { dispose() {} } } dispose() {} } }))
vi.mock('@xterm/addon-fit', () => ({ FitAddon: class { fit() {} } }))
vi.mock('@xterm/addon-search', () => ({ SearchAddon: class { findNext() {} findPrevious() {} } }))
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver

import { Shell } from '../App'
import type { AppStateFile, BootInfo, Conversation, SessionView, TerminalInfo } from '../ipc/types'
import { isAppStateFile, isAppStatePatch, isBootInfo } from '../ipc/types'
import { AgentLimits, Settings } from '../shell/Settings'
import { useChats } from '../state/chats'
import { useFiles } from '../state/files'
import { missingFileNotice, placeStateNow, seedPane, useResume } from '../state/resume'
import { initialSelection, useApp } from '../state/store'
import { DEFAULT_TERMINAL_SETTINGS, pausedLabel, useWork } from '../state/work'
import { L } from '../ui/labels'
import { conversation, emptyState, fakeBackend, makeBoot, resetStore, sessionView, THREE } from './helpers'

const A = THREE[0].id
const B = THREE[1].id
const BOT = '7C9E6679-7425-40DE-944B-E07FC1F90AE7'
const T1 = '10000000-0000-0000-0000-000000000001'
const T2 = '10000000-0000-0000-0000-000000000002'
const FILES = { 'README.md': '# Leggimi\n', 'note/idea.md': '# Idea\n' }
const sample = <T,>(name: string): T => JSON.parse(readFileSync(join(process.cwd(), 'ipc-samples', name), 'utf8')) as T

beforeEach(() => resetStore())

function term(id: string, projectID: string, extra: Partial<TerminalInfo['terminal']> = {}, status: TerminalInfo['status'] = { kind: 'running' }): TerminalInfo {
  return {
    terminal: { id, projectID, title: 'Shell', program: 'shell', workspace: {}, claudeSessionUsed: false, createdAt: '2026-12-05T09:00:00Z', lastActivity: '2026-12-05T09:05:00Z', ...extra },
    status,
    label: 'running',
    workingPath: '/tmp/cortex-test/alfa',
  }
}

type Opts = { state?: AppStateFile; chats?: Conversation[]; sessions?: SessionView[]; terminals?: TerminalInfo[]; boot?: Partial<BootInfo> }

function start(opts: Opts = {}) {
  const boot = makeBoot({ state: opts.state ?? emptyState(), ...opts.boot })
  const be = fakeBackend(boot, opts.chats ?? [], opts.sessions ?? [], [], [], FILES)
  const terminals = opts.terminals ?? []
  be.api.listTerminals.mockImplementation(async () => ({ terminals, warning: null }))
  act(() => useApp.getState().init(boot, be.api))
  render(<Shell />)
  return be
}

/** The «restart»: everything shuts down and starts again with the state saved by the backend. */
function restart(prev: ReturnType<typeof start>, opts: Omit<Opts, 'state'> = {}) {
  const state = structuredClone(prev.appState)
  cleanup()
  resetStore()
  return start({ ...opts, state })
}

const savedState = async (be: ReturnType<typeof start>, pred: (s: AppStateFile) => boolean) => waitFor(() => expect(pred(be.appState)).toBe(true))

describe('campioni IPC', () => {
  it('app-state.json, app-state-patch.json and boot-info.json pass the validators', () => {
    expect(isAppStateFile(sample('app-state.json'))).toBe(true)
    expect(isAppStatePatch(sample('app-state-patch.json'))).toBe(true)
    expect(isBootInfo(sample('boot-info.json'))).toBe(true)
    // An extra key in the file does not make it unreadable for the view (T22d: Rust keeps it, the view allows it).
    expect(isAppStateFile({ ...emptyState(), location: { kind: 'project', id: A } })).toBe(true)
  })
})

describe('criterion 3: every project has its own place', () => {
  it('A on Terminal with T, B on Files with F: A→B→A, then a restart, everything is there', async () => {
    const terminals = [term(T1, A), term(T2, A, { lastActivity: '2026-12-05T09:01:00Z' })]
    const be = start({ terminals })
    act(() => {
      useWork.getState().setPane(A, 'terminal')
      useWork.getState().selectTerminal(A, T2)
    })
    act(() => useApp.getState().select({ kind: 'project', id: B }))
    act(() => {
      useWork.getState().setPane(B, 'files')
      useFiles.getState().openFile(B, 'note/idea.md')
    })
    act(() => useApp.getState().select({ kind: 'project', id: A }))
    expect(useWork.getState().pane[A]).toBe('terminal')
    expect(useWork.getState().currentTerminal[A]).toBe(T2)
    act(() => useApp.getState().select({ kind: 'project', id: B }))
    expect(useWork.getState().pane[B]).toBe('files')
    expect(useFiles.getState().open[B]).toBe('note/idea.md')

    await savedState(be, (s) => s.projects[B]?.file === 'note/idea.md' && s.projects[A]?.terminalID === T2 && s.location?.id === B)
    expect(be.appState.projects[A]).toMatchObject({ pane: 'terminal', terminalID: T2 })
    expect(be.appState.projects[B]).toMatchObject({ pane: 'files', file: 'note/idea.md' })

    const be2 = restart(be, { terminals })
    expect(useApp.getState().selection).toEqual({ kind: 'project', id: B })
    expect(useWork.getState().pane[B]).toBe('files')
    await waitFor(() => expect(useFiles.getState().open[B]).toBe('note/idea.md'))
    expect(be2.api.fileStatus).toHaveBeenCalledWith(B, 'note/idea.md')
    act(() => useApp.getState().select({ kind: 'project', id: A }))
    expect(useWork.getState().pane[A]).toBe('terminal')
    expect(useWork.getState().currentTerminal[A]).toBe(T2)
  })

  it('a place never opened in this launch stays as it was on disk', async () => {
    const state: AppStateFile = { ...emptyState(), location: { kind: 'project', id: A }, projects: { [B]: { pane: 'files', file: 'README.md', sidebarTab: 'files' } } }
    const be = start({ state })
    act(() => useWork.getState().setPane(A, 'terminal'))
    await savedState(be, (s) => s.projects[A]?.pane === 'terminal')
    expect(be.appState.projects[B]).toEqual({ pane: 'files', file: 'README.md', sidebarTab: 'files' })
    expect(placeStateNow(B)).toEqual({ pane: 'files', file: 'README.md', sidebarTab: 'files' })
  })

  it('the saved sidebar 2 tab is still read and written, from the pane (T21c)', async () => {
    const state: AppStateFile = { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { sidebarTab: 'files' } } }
    const be = start({ state })
    expect(useResume.getState().sidebarTab[A]).toBe('files')
    // It no longer drives the layout: sidebar 2 follows the pane (Chat here).
    expect(screen.getByTestId('sidebar2').querySelector('[role="tab"]')).toBeNull()
    expect(screen.getByTestId('sidebar2-content')).toHaveAttribute('data-section', 'chat')
    // Launching writes nothing for it; picking a pane writes the matching value, as older builds expect.
    expect(placeStateNow(A).sidebarTab).toBe('files')
    fireEvent.click(within(screen.getByRole('tablist', { name: 'Area pane' })).getByRole('tab', { name: 'Agents' }))
    await savedState(be, (s) => s.projects[A]?.sidebarTab === 'agents' && s.projects[A]?.pane === 'agents')
    act(() => useWork.getState().setPane(A, 'files'))
    await savedState(be, (s) => s.projects[A]?.sidebarTab === 'files')
    act(() => useWork.getState().setPane(A, 'session'))
    await savedState(be, (s) => s.projects[A]?.sidebarTab === 'agents')
  })
})

describe('criterio 4: le ricadute', () => {
  it('the saved chat was deleted → the last active one', async () => {
    const chats = [conversation('C1', A, [], { updatedAt: '2026-12-05T08:00:00Z' }), conversation('C2', A, [], { updatedAt: '2026-12-05T11:00:00Z' })]
    start({ chats, state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'chat', chatID: 'C-ELIMINATA' } } } })
    await waitFor(() => expect(useChats.getState().current[A]).toBe('C2'))
  })

  it('the saved chat exists: that one reopens, even if archived', async () => {
    const chats = [conversation('C1', A, [], { archived: true, updatedAt: '2026-12-05T08:00:00Z' }), conversation('C2', A, [], { updatedAt: '2026-12-05T11:00:00Z' })]
    start({ chats, state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'chat', chatID: 'C1' } } } })
    await waitFor(() => expect(useChats.getState().current[A]).toBe('C1'))
  })

  it('the saved file is gone → Files tab with the tree and the line «… is gone»', async () => {
    start({ state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'files', file: 'sparito.md' } } } })
    expect(await screen.findByTestId('restore-notice')).toHaveTextContent(missingFileNotice('sparito.md'))
    expect(useWork.getState().pane[A]).toBe('files')
    expect(useFiles.getState().open[A]).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: L.closeNotice }))
    expect(screen.queryByTestId('restore-notice')).toBeNull()
  })

  it('the file next to the chat is gone → the chat without the file, with the line', async () => {
    start({ state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'chat', sideFile: 'via.md' } } } })
    expect(await screen.findByTestId('restore-notice')).toHaveTextContent(missingFileNotice('via.md'))
    expect(useFiles.getState().side[A]).toBeNull()
  })

  it('the saved terminal was closed → Terminal tab with the list', async () => {
    start({ terminals: [term(T1, A)], state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'terminal', terminalID: 'CHIUSO' } } } })
    expect(useWork.getState().pane[A]).toBe('terminal')
    await waitFor(() => expect(useWork.getState().terminals[A]?.map((t) => t.terminal.id)).toEqual([T1]))
    expect(useWork.getState().pane[A]).toBe('terminal')
  })

  it('the saved Session was merged (or discarded) → Chat tab', async () => {
    start({ sessions: [sessionView('S1', A, { status: 'completed' })], state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'session', sessionID: 'S1' } } } })
    await waitFor(() => expect(useWork.getState().pane[A]).toBe('chat'))
    expect(useWork.getState().currentSession[A]).toBeNull()
  })

  it('the saved Session no longer exists → Chat tab', async () => {
    start({ state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'session', sessionID: 'S-VIA' } } } })
    await waitFor(() => expect(useWork.getState().pane[A]).toBe('chat'))
  })

  it('the saved Session is still open → it reopens', async () => {
    start({ sessions: [sessionView('S1', A, { status: 'waiting' })], state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'session', sessionID: 'S1' } } } })
    await waitFor(() => expect(useWork.getState().currentSession[A]).toBe('S1'))
    expect(useWork.getState().pane[A]).toBe('session')
  })

  it('pane «session» without sessionID → Chat tab', () => {
    expect(seedPane({ pane: 'session' })).toBe('chat')
    expect(seedPane({ pane: 'qualcosa' })).toBeNull()
    start({ state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'session' } } } })
    expect(useWork.getState().pane[A]).toBe('chat')
  })

  it('the saved project is gone → the first project, then nothing', () => {
    const settings = useApp.getState().settings
    expect(initialSelection(THREE, settings, { ...emptyState(), location: { kind: 'project', id: '00000000-0000-0000-0000-000000000000' } })).toEqual({ kind: 'project', id: A })
    expect(initialSelection([], settings, { ...emptyState(), location: { kind: 'project', id: A } })).toEqual({ kind: 'none' })
  })

  it('the saved bot is gone → the first project', async () => {
    start({ state: { ...emptyState(), location: { kind: 'bot', id: BOT } } })
    await waitFor(() => expect(useApp.getState().selection).toEqual({ kind: 'project', id: A }))
  })

  it('migration: without state the place comes from lastLocation', () => {
    const settings = { ...useApp.getState().settings, lastLocation: { kind: 'project' as const, id: B } }
    expect(initialSelection(THREE, settings)).toEqual({ kind: 'project', id: B })
  })
})

describe('criterion 5 (view): no process restarts by itself', () => {
  it('switch off: Rust indicates nothing and the view starts nothing', async () => {
    const be = start({ state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { liveTerminals: [T1] } } } })
    await waitFor(() => expect(be.api.takeLiveTerminals).toHaveBeenCalledWith(A))
    await new Promise((r) => setTimeout(r, 20))
    expect(be.api.reopenTerminal).not.toHaveBeenCalled()
    expect(be.api.openTerminal).not.toHaveBeenCalled()
  })

  it('switch on: the indicated ones reopen, only for the open project, and only when you open it', async () => {
    const boot = makeBoot({ state: { ...emptyState(), location: { kind: 'project', id: A } } })
    const be = fakeBackend(boot, [], [], [], [], FILES)
    const plan: Record<string, string[]> = { [A]: [T1], [B]: [T2] }
    be.api.takeLiveTerminals.mockImplementation(async (p: string) => plan[p] ?? [])
    be.api.reopenTerminal.mockImplementation((async (p: string, id: string) => term(id, p)) as unknown as () => Promise<TerminalInfo>)
    act(() => useApp.getState().init(boot, be.api))
    render(<Shell />)
    await waitFor(() => expect(be.api.reopenTerminal).toHaveBeenCalledTimes(1))
    expect(be.api.reopenTerminal.mock.calls[0].slice(0, 2)).toEqual([A, T1])
    // B was not opened: nothing for B.
    expect(be.api.takeLiveTerminals).not.toHaveBeenCalledWith(B)
    act(() => useApp.getState().select({ kind: 'project', id: B }))
    await waitFor(() => expect(be.api.reopenTerminal).toHaveBeenCalledTimes(2))
    expect(be.api.reopenTerminal.mock.calls[1].slice(0, 2)).toEqual([B, T2])
    // Going back to A does not reopen again.
    act(() => useApp.getState().select({ kind: 'project', id: A }))
    await new Promise((r) => setTimeout(r, 20))
    expect(be.api.reopenTerminal).toHaveBeenCalledTimes(2)
  })

  it('«Paused · restart» in sidebar 2', () => {
    expect(pausedLabel(term(T1, A, { stopReason: 'restart' }, { kind: 'exited', code: null } as TerminalInfo['status']))).toBe(L.pausedRestart)
  })

  it('Settings › Terminal: «Reopen terminals that were alive», off by default', async () => {
    const be = fakeBackend(makeBoot())
    act(() => {
      useWork.setState({ api: be.api, terminalSettings: { ...DEFAULT_TERMINAL_SETTINGS } })
    })
    render(<AgentLimits />)
    const sw = screen.getByRole('switch', { name: L.reopenLiveTerminals })
    expect(sw).not.toBeChecked()
    fireEvent.click(sw)
    await waitFor(() => expect(be.api.setTerminalSettings).toHaveBeenCalledWith(expect.objectContaining({ reopenLiveTerminals: true })))
  })
})

describe('criterion 7: temporary data folder', () => {
  const tmp = { path: '/tmp/cortex-prova', isolated: true, writable: true, readonlyReason: null }

  it('dismissible banner outside the smokes', () => {
    start({ boot: { tempDataDir: true, dataDir: tmp } })
    const banner = screen.getByTestId('temp-data-banner')
    expect(banner).toHaveTextContent('/tmp/cortex-prova')
    fireEvent.click(banner.querySelector('button')!)
    expect(screen.queryByTestId('temp-data-banner')).toBeNull()
  })

  it('never in the smokes, and nothing with a normal folder', () => {
    start({ boot: { tempDataDir: true, dataDir: tmp, smoke: true } })
    expect(screen.queryByTestId('temp-data-banner')).toBeNull()
    cleanup()
    resetStore()
    start({ boot: { tempDataDir: false } })
    expect(screen.queryByTestId('temp-data-banner')).toBeNull()
  })

  it('Settings › Data: path, «Show in Finder» and yellow line', async () => {
    const be = start({ boot: { tempDataDir: true, dataDir: tmp } })
    render(<Settings />)
    fireEvent.click(await screen.findByRole('tab', { name: 'Data' }))
    expect(await screen.findByTestId('temp-data-row')).toHaveTextContent('/tmp/cortex-prova')
    fireEvent.click(screen.getByRole('button', { name: L.showInFinder }))
    await waitFor(() => expect(be.api.revealDataDir).toHaveBeenCalled())
  })
})
