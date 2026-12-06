// T11: riparti da dove eri. Criteri 3 (due progetti, ognuno col suo posto, anche dopo un riavvio),
// 4 (le ricadute), 5 lato vista (l'interruttore riapre solo ciò che Rust indica, solo per il
// progetto aperto), 7 (cartella temporanea: banner e riga in Impostazioni, mai negli smoke).
// Backend finto in memoria: il «riavvio» è un nuovo avvio con lo stato che il backend ha salvato.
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
    label: 'in esecuzione',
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

/** Il «riavvio»: si spegne tutto e si riparte con lo stato salvato dal backend. */
function restart(prev: ReturnType<typeof start>, opts: Omit<Opts, 'state'> = {}) {
  const state = structuredClone(prev.appState)
  cleanup()
  resetStore()
  return start({ ...opts, state })
}

const savedState = async (be: ReturnType<typeof start>, pred: (s: AppStateFile) => boolean) => waitFor(() => expect(pred(be.appState)).toBe(true))

describe('campioni IPC', () => {
  it('app-state.json, app-state-patch.json e boot-info.json passano i validatori', () => {
    expect(isAppStateFile(sample('app-state.json'))).toBe(true)
    expect(isAppStatePatch(sample('app-state-patch.json'))).toBe(true)
    expect(isBootInfo(sample('boot-info.json'))).toBe(true)
    // Una chiave in più nel file non lo rende illeggibile per la vista (Rust la scarta prima).
    expect(isAppStateFile({ ...emptyState(), location: { kind: 'project', id: A } })).toBe(true)
  })
})

describe('criterio 3: ogni progetto ha il suo posto', () => {
  it('A su Terminale con T, B su File con F: A→B→A, poi un riavvio, ritrovi tutto', async () => {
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

  it('un luogo mai aperto in questa apertura resta com’era su disco', async () => {
    const state: AppStateFile = { ...emptyState(), location: { kind: 'project', id: A }, projects: { [B]: { pane: 'files', file: 'README.md', sidebarTab: 'files' } } }
    const be = start({ state })
    act(() => useWork.getState().setPane(A, 'terminal'))
    await savedState(be, (s) => s.projects[A]?.pane === 'terminal')
    expect(be.appState.projects[B]).toEqual({ pane: 'files', file: 'README.md', sidebarTab: 'files' })
    expect(placeStateNow(B)).toEqual({ pane: 'files', file: 'README.md', sidebarTab: 'files' })
  })

  it('il tab della barra 2 si ricorda per luogo', async () => {
    const state: AppStateFile = { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { sidebarTab: 'files' } } }
    const be = start({ state })
    expect(useResume.getState().sidebarTab[A]).toBe('files')
    expect(screen.getByTestId('sidebar2').querySelector('[role="tab"][aria-selected="true"]')).toHaveTextContent('File')
    fireEvent.click(within(screen.getByTestId('sidebar2')).getByRole('tab', { name: 'Agenti' }))
    await savedState(be, (s) => s.projects[A]?.sidebarTab === 'agents')
  })
})

describe('criterio 4: le ricadute', () => {
  it('la chat salvata è stata eliminata → l’ultima attiva', async () => {
    const chats = [conversation('C1', A, [], { updatedAt: '2026-12-05T08:00:00Z' }), conversation('C2', A, [], { updatedAt: '2026-12-05T11:00:00Z' })]
    start({ chats, state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'chat', chatID: 'C-ELIMINATA' } } } })
    await waitFor(() => expect(useChats.getState().current[A]).toBe('C2'))
  })

  it('la chat salvata esiste: si riapre quella, anche se archiviata', async () => {
    const chats = [conversation('C1', A, [], { archived: true, updatedAt: '2026-12-05T08:00:00Z' }), conversation('C2', A, [], { updatedAt: '2026-12-05T11:00:00Z' })]
    start({ chats, state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'chat', chatID: 'C1' } } } })
    await waitFor(() => expect(useChats.getState().current[A]).toBe('C1'))
  })

  it('il file salvato non c’è più → tab File con l’albero e la riga «… non c’è più»', async () => {
    start({ state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'files', file: 'sparito.md' } } } })
    expect(await screen.findByTestId('restore-notice')).toHaveTextContent(missingFileNotice('sparito.md'))
    expect(useWork.getState().pane[A]).toBe('files')
    expect(useFiles.getState().open[A]).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: "Chiudi l'avviso" }))
    expect(screen.queryByTestId('restore-notice')).toBeNull()
  })

  it('il file accanto alla chat non c’è più → la chat senza file, con la riga', async () => {
    start({ state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'chat', sideFile: 'via.md' } } } })
    expect(await screen.findByTestId('restore-notice')).toHaveTextContent(missingFileNotice('via.md'))
    expect(useFiles.getState().side[A]).toBeNull()
  })

  it('il terminale salvato è stato chiuso → tab Terminale con l’elenco', async () => {
    start({ terminals: [term(T1, A)], state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'terminal', terminalID: 'CHIUSO' } } } })
    expect(useWork.getState().pane[A]).toBe('terminal')
    await waitFor(() => expect(useWork.getState().terminals[A]?.map((t) => t.terminal.id)).toEqual([T1]))
    expect(useWork.getState().pane[A]).toBe('terminal')
  })

  it('la Sessione salvata è stata unita (o scartata) → tab Chat', async () => {
    start({ sessions: [sessionView('S1', A, { status: 'completed' })], state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'session', sessionID: 'S1' } } } })
    await waitFor(() => expect(useWork.getState().pane[A]).toBe('chat'))
    expect(useWork.getState().currentSession[A]).toBeNull()
  })

  it('la Sessione salvata non esiste più → tab Chat', async () => {
    start({ state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'session', sessionID: 'S-VIA' } } } })
    await waitFor(() => expect(useWork.getState().pane[A]).toBe('chat'))
  })

  it('la Sessione salvata è ancora aperta → si riapre', async () => {
    start({ sessions: [sessionView('S1', A, { status: 'waiting' })], state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'session', sessionID: 'S1' } } } })
    await waitFor(() => expect(useWork.getState().currentSession[A]).toBe('S1'))
    expect(useWork.getState().pane[A]).toBe('session')
  })

  it('pane «session» senza sessionID → tab Chat', () => {
    expect(seedPane({ pane: 'session' })).toBe('chat')
    expect(seedPane({ pane: 'qualcosa' })).toBeNull()
    start({ state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { pane: 'session' } } } })
    expect(useWork.getState().pane[A]).toBe('chat')
  })

  it('il progetto salvato non c’è più → il primo progetto, poi niente', () => {
    const settings = useApp.getState().settings
    expect(initialSelection(THREE, settings, { ...emptyState(), location: { kind: 'project', id: '00000000-0000-0000-0000-000000000000' } })).toEqual({ kind: 'project', id: A })
    expect(initialSelection([], settings, { ...emptyState(), location: { kind: 'project', id: A } })).toEqual({ kind: 'none' })
  })

  it('il bot salvato non c’è più → il primo progetto', async () => {
    start({ state: { ...emptyState(), location: { kind: 'bot', id: BOT } } })
    await waitFor(() => expect(useApp.getState().selection).toEqual({ kind: 'project', id: A }))
  })

  it('migrazione: senza stato il luogo viene da lastLocation', () => {
    const settings = { ...useApp.getState().settings, lastLocation: { kind: 'project' as const, id: B } }
    expect(initialSelection(THREE, settings)).toEqual({ kind: 'project', id: B })
  })
})

describe('criterio 5 (vista): nessun processo riparte da solo', () => {
  it('interruttore spento: Rust non indica nulla e la vista non avvia nulla', async () => {
    const be = start({ state: { ...emptyState(), location: { kind: 'project', id: A }, projects: { [A]: { liveTerminals: [T1] } } } })
    await waitFor(() => expect(be.api.takeLiveTerminals).toHaveBeenCalledWith(A))
    await new Promise((r) => setTimeout(r, 20))
    expect(be.api.reopenTerminal).not.toHaveBeenCalled()
    expect(be.api.openTerminal).not.toHaveBeenCalled()
  })

  it('interruttore acceso: si riaprono quelli indicati, solo del progetto aperto, e solo quando lo apri', async () => {
    const boot = makeBoot({ state: { ...emptyState(), location: { kind: 'project', id: A } } })
    const be = fakeBackend(boot, [], [], [], [], FILES)
    const plan: Record<string, string[]> = { [A]: [T1], [B]: [T2] }
    be.api.takeLiveTerminals.mockImplementation(async (p: string) => plan[p] ?? [])
    be.api.reopenTerminal.mockImplementation((async (p: string, id: string) => term(id, p)) as unknown as () => Promise<TerminalInfo>)
    act(() => useApp.getState().init(boot, be.api))
    render(<Shell />)
    await waitFor(() => expect(be.api.reopenTerminal).toHaveBeenCalledTimes(1))
    expect(be.api.reopenTerminal.mock.calls[0].slice(0, 2)).toEqual([A, T1])
    // B non è stato aperto: niente per B.
    expect(be.api.takeLiveTerminals).not.toHaveBeenCalledWith(B)
    act(() => useApp.getState().select({ kind: 'project', id: B }))
    await waitFor(() => expect(be.api.reopenTerminal).toHaveBeenCalledTimes(2))
    expect(be.api.reopenTerminal.mock.calls[1].slice(0, 2)).toEqual([B, T2])
    // Tornare su A non riapre di nuovo.
    act(() => useApp.getState().select({ kind: 'project', id: A }))
    await new Promise((r) => setTimeout(r, 20))
    expect(be.api.reopenTerminal).toHaveBeenCalledTimes(2)
  })

  it('«in pausa · riavvio» in barra 2', () => {
    expect(pausedLabel(term(T1, A, { stopReason: 'restart' }, { kind: 'exited', code: null } as TerminalInfo['status']))).toBe(L.pausedRestart)
  })

  it('Impostazioni › Terminale: «Riapri i terminali che erano vivi», spento di serie', async () => {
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

describe('criterio 7: cartella dati temporanea', () => {
  const tmp = { path: '/tmp/cortex-prova', isolated: true, writable: true, readonlyReason: null }

  it('banner chiudibile fuori dagli smoke', () => {
    start({ boot: { tempDataDir: true, dataDir: tmp } })
    const banner = screen.getByTestId('temp-data-banner')
    expect(banner).toHaveTextContent('/tmp/cortex-prova')
    fireEvent.click(banner.querySelector('button')!)
    expect(screen.queryByTestId('temp-data-banner')).toBeNull()
  })

  it('mai negli smoke, e niente con una cartella normale', () => {
    start({ boot: { tempDataDir: true, dataDir: tmp, smoke: true } })
    expect(screen.queryByTestId('temp-data-banner')).toBeNull()
    cleanup()
    resetStore()
    start({ boot: { tempDataDir: false } })
    expect(screen.queryByTestId('temp-data-banner')).toBeNull()
  })

  it('Impostazioni › Dati: percorso, «Mostra nel Finder» e riga gialla', async () => {
    const be = start({ boot: { tempDataDir: true, dataDir: tmp } })
    render(<Settings />)
    fireEvent.click(await screen.findByRole('tab', { name: 'Dati' }))
    expect(await screen.findByTestId('temp-data-row')).toHaveTextContent('/tmp/cortex-prova')
    fireEvent.click(screen.getByRole('button', { name: L.showInFinder }))
    await waitFor(() => expect(be.api.revealDataDir).toHaveBeenCalled())
  })
})
