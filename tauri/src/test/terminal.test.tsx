// T2 criterion 4: simulated WebGL → DOM fallback, ⇧Enter = ESC+CR, Sessions list and Approve/Discard
// buttons, with the fake in-memory backend (no PTY, no git).
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'

// The real xterm does not run in jsdom (canvas): a fake Terminal that records what the test needs.
const xterm = vi.hoisted(() => ({
  keyHandler: null as ((e: KeyboardEvent) => boolean) | null,
  onData: null as ((d: string) => void) | null,
  loaded: [] as unknown[],
  selection: false,
  webglThrows: false,
  contextLoss: null as (() => void) | null,
  disposedWebgl: 0,
}))

vi.mock('@xterm/xterm', () => ({
  Terminal: class {
    options: Record<string, unknown> = {}
    cols = 80
    rows = 24
    // T10b: the marks (marks.ts) listen to the parser and the writes.
    parser = { registerOscHandler: () => ({ dispose() {} }) }
    onLineFeed() {
      return { dispose() {} }
    }
    onWriteParsed() {
      return { dispose() {} }
    }
    attachCustomKeyEventHandler(h: (e: KeyboardEvent) => boolean) {
      xterm.keyHandler = h
    }
    onData(f: (d: string) => void) {
      xterm.onData = f
      return { dispose() {} }
    }
    onResize() {
      return { dispose() {} }
    }
    loadAddon(a: unknown) {
      xterm.loaded.push(a)
    }
    open() {}
    write() {}
    focus() {}
    hasSelection() {
      return xterm.selection
    }
    getSelection() {
      return 'sel'
    }
    dispose() {}
  },
}))
vi.mock('@xterm/addon-webgl', () => ({
  WebglAddon: class {
    constructor() {
      if (xterm.webglThrows) throw new Error('WebGL2 non supportato')
    }
    onContextLoss(f: () => void) {
      xterm.contextLoss = f
      return { dispose() {} }
    }
    dispose() {
      xterm.disposedWebgl++
    }
  },
}))
vi.mock('@xterm/addon-fit', () => ({ FitAddon: class { fit() {} } }))
vi.mock('@xterm/addon-search', () => ({ SearchAddon: class { findNext() {} findPrevious() {} } }))

import { Shell } from '../App'
import type { TerminalInfo } from '../ipc/types'
import { DEFAULT_TERMINAL_SETTINGS, useWork } from '../state/work'
import { useApp } from '../state/store'
import { keyAction, SHIFT_ENTER, swallowed } from '../terminal/keys'
import { createEntry, type EntryHooks } from '../terminal/registry'
import { attachRenderer, resetWebglState, webglBrokenReason, type WebglLike } from '../terminal/renderer'
import { fakeBackend, makeBoot, resetStore, sessionView, THREE } from './helpers'

const P = THREE[0].id

beforeEach(() => {
  resetStore()
  resetWebglState()
  Object.assign(xterm, { keyHandler: null, onData: null, loaded: [], selection: false, webglThrows: false, contextLoss: null, disposedWebgl: 0 })
})

const key = (over: Partial<KeyboardEvent> & { key: string }) =>
  ({ type: 'keydown', shiftKey: false, metaKey: false, ctrlKey: false, altKey: false, preventDefault() {}, ...over }) as KeyboardEvent

function hooks(): EntryHooks & { inputs: [string, string][] } {
  const inputs: [string, string][] = []
  return { inputs, input: (id, d) => inputs.push([id, d]), resize: () => undefined, search: () => undefined, zoom: () => undefined, rendererChanged: vi.fn() }
}

describe('renderer: WebGL with automatic fallback to DOM', () => {
  const fakeAddon = (): WebglLike & { listener: (() => void) | null; disposed: number } => {
    const a = {
      listener: null as (() => void) | null,
      disposed: 0,
      onContextLoss(f: () => void) {
        a.listener = f
        return { dispose() {} }
      },
      dispose() {
        a.disposed++
      },
    }
    return a
  }

  it('WebGL if it holds up', () => {
    const term = { loadAddon: vi.fn() }
    const r = attachRenderer(term, 'webgl', fakeAddon)
    expect(r.state).toEqual({ kind: 'webgl', reason: null })
    expect(term.loadAddon).toHaveBeenCalledTimes(1)
  })

  it('first error: DOM, and DOM for all terminals after', () => {
    const term = { loadAddon: vi.fn() }
    const r = attachRenderer(term, 'webgl', () => {
      throw new Error('WebGL2 non supportato')
    })
    expect(r.state.kind).toBe('dom')
    expect(r.state.reason).toContain('WebGL2 non supportato')
    expect(webglBrokenReason()).toContain('DOM drawing')
    const create = vi.fn(fakeAddon)
    expect(attachRenderer(term, 'webgl', create).state.kind).toBe('dom')
    expect(create).not.toHaveBeenCalled()
  })

  it('even if loadAddon is what fails, the addon is disposed', () => {
    const addon = fakeAddon()
    const term = {
      loadAddon: () => {
        throw new Error('contesto non creato')
      },
    }
    expect(attachRenderer(term, 'webgl', () => addon).state.kind).toBe('dom')
    expect(addon.disposed).toBe(1)
  })

  it('context lost later: fallback notified and addon disposed', () => {
    const addon = fakeAddon()
    const onFallback = vi.fn()
    const r = attachRenderer({ loadAddon: vi.fn() }, 'webgl', () => addon, onFallback)
    expect(r.state.kind).toBe('webgl')
    addon.listener?.()
    expect(onFallback).toHaveBeenCalledWith({ kind: 'dom', reason: expect.stringContaining('WebGL context lost') })
    expect(addon.disposed).toBe(1)
    expect(attachRenderer({ loadAddon: vi.fn() }, 'webgl', fakeAddon).state.kind).toBe('dom')
  })

  it('the switch in Settings forces DOM', () => {
    const create = vi.fn(fakeAddon)
    expect(attachRenderer({ loadAddon: vi.fn() }, 'dom', create).state).toEqual({ kind: 'dom', reason: null })
    expect(create).not.toHaveBeenCalled()
  })

  it('in the xterm instance: WebGL addon that does not start → DOM', () => {
    xterm.webglThrows = true
    const h = hooks()
    const e = createEntry(P, DEFAULT_TERMINAL_SETTINGS, 'webgl', document.body, h)
    e.mount(document.body)
    expect(e.renderer.kind).toBe('dom')
    // Context lost on an instance that had started in WebGL.
    resetWebglState()
    xterm.webglThrows = false
    const h2 = hooks()
    const e2 = createEntry(P, DEFAULT_TERMINAL_SETTINGS, 'webgl', document.body, h2)
    e2.mount(document.body)
    expect(e2.renderer.kind).toBe('webgl')
    xterm.contextLoss?.()
    expect(e2.renderer.kind).toBe('dom')
    expect(h2.rendererChanged).toHaveBeenCalled()
    expect(xterm.disposedWebgl).toBe(1)
  })
})

describe('⇧Enter = ESC+CR', () => {
  it('pure key function', () => {
    expect(SHIFT_ENTER).toBe('\x1b\r')
    expect(keyAction(key({ key: 'Enter', shiftKey: true }), false)).toEqual({ kind: 'send', data: '\x1b\r' })
    expect(keyAction(key({ key: 'Enter' }), false)).toBeNull()
    expect(keyAction(key({ key: 'Enter', shiftKey: true, metaKey: true }), false)).toBeNull()
    // keypress of the same combination: xterm must not see it.
    expect(swallowed(key({ key: 'Enter', shiftKey: true, type: 'keypress' }), false)).toBe(true)
    expect(keyAction(key({ key: 'c', metaKey: true }), true)).toEqual({ kind: 'copy' })
    expect(keyAction(key({ key: 'c', metaKey: true }), false)).toBeNull()
    expect(keyAction(key({ key: 'f', metaKey: true }), false)).toEqual({ kind: 'search' })
    expect(keyAction(key({ key: '=', metaKey: true }), false)).toEqual({ kind: 'zoom', delta: 1 })
  })

  it('in the terminal: ESC+CR goes to the process, xterm does not send the CR', () => {
    const h = hooks()
    const e = createEntry(P, DEFAULT_TERMINAL_SETTINGS, 'dom', document.body, h)
    e.target = 'T1'
    const handler = xterm.keyHandler!
    expect(handler(key({ key: 'Enter', shiftKey: true }))).toBe(false)
    expect(handler(key({ key: 'Enter', shiftKey: true, type: 'keypress' }))).toBe(false)
    expect(handler(key({ key: 'Enter', shiftKey: true, type: 'keyup' }))).toBe(false)
    expect(h.inputs).toEqual([['T1', '\x1b\r']])
    // Plain Enter and the rest: to xterm, which sends them with onData.
    expect(handler(key({ key: 'Enter' }))).toBe(true)
    xterm.onData?.('\r')
    expect(h.inputs).toEqual([
      ['T1', '\x1b\r'],
      ['T1', '\r'],
    ])
  })
})

async function shellWithSessions(views = [sessionView('S1', P), sessionView('S2', P, { title: 'Working', status: 'running' }, { agentRunning: true, diffText: null })]) {
  const boot = makeBoot()
  const be = fakeBackend(boot, [], views)
  act(() => useApp.getState().init(boot, be.api))
  render(<Shell />)
  // T21c: sidebar 2 follows the pane: beside Terminal it lists what runs, the Sessions and the terminals.
  fireEvent.click(within(screen.getByRole('tablist', { name: 'Area pane' })).getByRole('tab', { name: 'Terminal' }))
  await screen.findByRole('list', { name: 'Sessions' })
  return be
}

describe('Sessions: list and buttons', () => {
  it('sidebar 2 beside Terminal: running, sessions with status and branch, terminals', async () => {
    await shellWithSessions()
    const list = screen.getByRole('list', { name: 'Sessions' })
    const rows = within(list).getAllByTestId('session-row')
    expect(rows).toHaveLength(2)
    expect(within(list).getByText('Sessione S1')).toBeInTheDocument()
    expect(within(list).getByText('cortex/sessione-s1')).toBeInTheDocument()
    expect(within(list).getByText('Waiting for you')).toBeInTheDocument()
    expect(within(list).getByText('Running')).toBeInTheDocument()
    // «Working» also shows among what is running.
    expect(screen.getAllByText('Working')).toHaveLength(2)
    expect(screen.getByText('No terminals.')).toBeInTheDocument()
  })

  it('opening a Session: log, diff in hunks, Approve merges', async () => {
    const be = await shellWithSessions()
    fireEvent.click(within(screen.getByRole('list', { name: 'Sessions' })).getByText('Sessione S1'))
    expect(await screen.findByTestId('session-title')).toHaveTextContent('Sessione S1')
    expect(screen.getByRole('tab', { name: 'Session' })).toHaveAttribute('aria-selected', 'true')
    await waitFor(() => expect(screen.getByTestId('session-log')).toHaveTextContent('fatto'))
    const card = await screen.findByTestId('diff-card')
    expect(within(card).getByText('pagina.md')).toBeInTheDocument()
    expect(within(card).getByText('mondo')).toBeInTheDocument()
    expect(screen.getByTestId('diff-summary')).toHaveTextContent('1 file · +2 −0')
    fireEvent.click(screen.getByRole('button', { name: 'Approve and merge' }))
    await waitFor(() => expect(be.api.approveSession).toHaveBeenCalledWith('S1'))
    await waitFor(() => expect(within(screen.getByRole('main')).getByTestId('session-status')).toHaveTextContent('Completed'))
    expect(screen.getByText(/Merged into main \(0123456\)/)).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Approve and merge' })).toBeNull()
  })

  it('Discard asks for confirmation, then removes the Session', async () => {
    const be = await shellWithSessions()
    fireEvent.click(within(screen.getByRole('list', { name: 'Sessions' })).getByText('Sessione S1'))
    await screen.findByTestId('session-title')
    fireEvent.click(screen.getByRole('button', { name: 'Discard' }))
    expect(be.api.discardSession).not.toHaveBeenCalled()
    const ask = screen.getByRole('group', { name: /Discard the session/ })
    fireEvent.click(within(ask).getByRole('button', { name: 'Cancel' }))
    expect(be.api.discardSession).not.toHaveBeenCalled()
    fireEvent.click(screen.getByRole('button', { name: 'Discard' }))
    fireEvent.click(within(screen.getByRole('group', { name: /Discard the session/ })).getByRole('button', { name: 'Discard' }))
    await waitFor(() => expect(be.api.discardSession).toHaveBeenCalledWith('S1'))
    await waitFor(() => expect(useWork.getState().pane[P]).toBe('chat'))
    // T21c: the Sessions list is beside the Terminal pane.
    fireEvent.click(within(screen.getByRole('tablist', { name: 'Area pane' })).getByRole('tab', { name: 'Terminal' }))
    await waitFor(() => expect(within(screen.getByRole('list', { name: 'Sessions' })).queryByText('Sessione S1')).toBeNull())
  })

  it('agent working: Approve and Discard disabled, Stop available', async () => {
    const be = await shellWithSessions()
    fireEvent.click(within(screen.getByRole('list', { name: 'Sessions' })).getByText('Working'))
    await screen.findByTestId('session-title')
    expect(screen.getByRole('button', { name: 'Approve and merge' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Discard' })).toBeDisabled()
    fireEvent.click(screen.getByRole('button', { name: 'Stop the agent' }))
    await waitFor(() => expect(be.api.stopSession).toHaveBeenCalledWith('S2'))
  })

  it('Approve error (dirty repo) shown, Session unchanged', async () => {
    const be = await shellWithSessions()
    be.api.approveSession.mockRejectedValueOnce({ kind: 'conflict', message: 'The main repository has uncommitted changes: commit or stash them before merging.' })
    fireEvent.click(within(screen.getByRole('list', { name: 'Sessions' })).getByText('Sessione S1'))
    await screen.findByTestId('session-title')
    fireEvent.click(screen.getByRole('button', { name: 'Approve and merge' }))
    const alert = await screen.findByText(/uncommitted changes/)
    // Where you clicked: right above the buttons, after the diff (a long diff hid it at the top).
    const approve = screen.getByRole('button', { name: 'Approve and merge' })
    expect(alert.compareDocumentPosition(approve) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
    expect(alert.compareDocumentPosition(screen.getByText('Changes')) & Node.DOCUMENT_POSITION_PRECEDING).toBeTruthy()
    expect(within(screen.getByRole('main')).getByTestId('session-status')).toHaveTextContent('Waiting for you')
    expect(screen.getByRole('button', { name: 'Approve and merge' })).toBeEnabled()
  })

  it('new Session: prompt, detected agent, start', async () => {
    const be = await shellWithSessions([])
    fireEvent.click(screen.getByRole('button', { name: 'New session' }))
    const start = await screen.findByRole('button', { name: 'Start the session' })
    expect(start).toBeDisabled()
    await waitFor(() => expect(screen.getByRole('combobox', { name: 'Agent' })).toHaveValue('custom'))
    fireEvent.change(screen.getByLabelText('The task'), { target: { value: 'crea la pagina' } })
    fireEvent.click(start)
    await waitFor(() => expect(be.api.startSession).toHaveBeenCalledWith(P, 'crea la pagina', 'custom', null, expect.any(Function)))
    expect(await screen.findByTestId('session-title')).toHaveTextContent('crea la pagina')
    // The log arrives on the Session's Channel.
    act(() => be.logs.get('S1')?.({ kind: 'log', text: 'riga dal vivo\n' }))
    await waitFor(() => expect(screen.getByTestId('session-log')).toHaveTextContent('riga dal vivo'))
  })
})

describe('Terminal tab', () => {
  it('Chat · Terminal in the pane, empty terminal with the buttons', async () => {
    const boot = makeBoot()
    const be = fakeBackend(boot)
    act(() => useApp.getState().init(boot, be.api))
    render(<Shell />)
    const tabs = screen.getByRole('tablist', { name: 'Area pane' })
    expect(within(tabs).getByRole('tab', { name: 'Chat' })).toHaveAttribute('aria-selected', 'true')
    fireEvent.click(within(tabs).getByRole('tab', { name: 'Terminal' }))
    expect(await screen.findByText('No terminals open')).toBeInTheDocument()
    await waitFor(() => expect(be.api.listTerminals).toHaveBeenCalledWith(P))
  })
})

describe('state: log and lists without races', () => {
  it('reattached log: events before the answer queued, old Channels ignored', async () => {
    const be = fakeBackend(makeBoot(), [], [sessionView('S1', P, { status: 'running' }, { agentRunning: true, diffText: null })])
    useWork.getState().setApi(be.api)
    useWork.getState().openSession(P, 'S1')
    await waitFor(() => expect(useWork.getState().logs.S1).toContain('fatto'))
    const old = be.logs.get('S1')!
    let resolve!: (t: string) => void
    be.api.attachSessionLog.mockImplementationOnce(async (id, onLog) => {
      be.logs.set(id, onLog)
      return new Promise<string>((r) => (resolve = r))
    })
    useWork.getState().openSession(P, 'S1')
    const fresh = be.logs.get('S1')!
    expect(fresh).not.toBe(old)
    fresh({ kind: 'log', text: 'b' })
    old({ kind: 'log', text: 'x' })
    resolve('a')
    await waitFor(() => expect(useWork.getState().logs.S1).toBe('ab'))
    fresh({ kind: 'log', text: 'c' })
    old({ kind: 'log', text: 'y' })
    expect(useWork.getState().logs.S1).toBe('abc')
  })

  it('a terminal list requested before the opening does not drop the new terminal', async () => {
    const be = fakeBackend()
    useWork.getState().setApi(be.api)
    let resolve!: (r: { terminals: TerminalInfo[]; warning: string | null }) => void
    be.api.listTerminals.mockImplementationOnce(() => new Promise((r) => (resolve = r)))
    const stale = useWork.getState().loadTerminals(P)
    const t = (id: string, createdAt: string): TerminalInfo => ({
      terminal: { id, projectID: P, title: 'Terminal', program: 'shell', workspace: {}, claudeSessionUsed: false, createdAt, lastActivity: createdAt },
      status: { kind: 'running' },
      label: 'running',
      workingPath: '/tmp',
    })
    const info = t('T-NUOVO', '2026-12-05T10:00:00Z')
    be.api.listTerminals.mockResolvedValue({ terminals: [info, t('T-VECCHIO', '2026-12-04T10:00:00Z')], warning: null })
    useWork.getState().pendingDone(P, info)
    resolve({ terminals: [], warning: null })
    await stale
    expect(useWork.getState().terminals[P]?.map((x) => x.terminal.id)).toContain('T-NUOVO')
    await waitFor(() => expect(useWork.getState().terminals[P]).toHaveLength(2))
    // With no choice the most recent opens.
    useWork.setState({ currentTerminal: {} })
    await useWork.getState().loadTerminals(P)
    expect(useWork.getState().currentTerminal[P]).toBe('T-NUOVO')
  })
})
