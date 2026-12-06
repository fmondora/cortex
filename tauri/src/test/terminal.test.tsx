// Criterio 4 di T2: ripiego WebGL → DOM simulato, ⇧Invio = ESC+CR, elenco delle Sessioni e pulsanti
// Approva/Scarta, con il backend finto in memoria (nessun PTY, nessun git).
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'

// xterm vero non gira in jsdom (canvas): un Terminal finto che registra ciò che serve al test.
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
    // T10b: i segni (marks.ts) ascoltano il parser e la scrittura.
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

describe('renderer: WebGL con ripiego automatico al DOM', () => {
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

  it('WebGL se regge', () => {
    const term = { loadAddon: vi.fn() }
    const r = attachRenderer(term, 'webgl', fakeAddon)
    expect(r.state).toEqual({ kind: 'webgl', reason: null })
    expect(term.loadAddon).toHaveBeenCalledTimes(1)
  })

  it('primo errore: DOM, e DOM per tutti i terminali dopo', () => {
    const term = { loadAddon: vi.fn() }
    const r = attachRenderer(term, 'webgl', () => {
      throw new Error('WebGL2 non supportato')
    })
    expect(r.state.kind).toBe('dom')
    expect(r.state.reason).toContain('WebGL2 non supportato')
    expect(webglBrokenReason()).toContain('disegno DOM')
    const create = vi.fn(fakeAddon)
    expect(attachRenderer(term, 'webgl', create).state.kind).toBe('dom')
    expect(create).not.toHaveBeenCalled()
  })

  it('anche se è loadAddon a fallire, l’addon viene chiuso', () => {
    const addon = fakeAddon()
    const term = {
      loadAddon: () => {
        throw new Error('contesto non creato')
      },
    }
    expect(attachRenderer(term, 'webgl', () => addon).state.kind).toBe('dom')
    expect(addon.disposed).toBe(1)
  })

  it('contesto perso dopo: ripiego notificato e addon chiuso', () => {
    const addon = fakeAddon()
    const onFallback = vi.fn()
    const r = attachRenderer({ loadAddon: vi.fn() }, 'webgl', () => addon, onFallback)
    expect(r.state.kind).toBe('webgl')
    addon.listener?.()
    expect(onFallback).toHaveBeenCalledWith({ kind: 'dom', reason: expect.stringContaining('Contesto WebGL perso') })
    expect(addon.disposed).toBe(1)
    expect(attachRenderer({ loadAddon: vi.fn() }, 'webgl', fakeAddon).state.kind).toBe('dom')
  })

  it('l’interruttore in Impostazioni forza il DOM', () => {
    const create = vi.fn(fakeAddon)
    expect(attachRenderer({ loadAddon: vi.fn() }, 'dom', create).state).toEqual({ kind: 'dom', reason: null })
    expect(create).not.toHaveBeenCalled()
  })

  it('nell’istanza xterm: addon WebGL che non parte → DOM', () => {
    xterm.webglThrows = true
    const h = hooks()
    const e = createEntry(P, DEFAULT_TERMINAL_SETTINGS, 'webgl', document.body, h)
    e.mount(document.body)
    expect(e.renderer.kind).toBe('dom')
    // Contesto perso su un'istanza che era partita in WebGL.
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

describe('⇧Invio = ESC+CR', () => {
  it('funzione pura dei tasti', () => {
    expect(SHIFT_ENTER).toBe('\x1b\r')
    expect(keyAction(key({ key: 'Enter', shiftKey: true }), false)).toEqual({ kind: 'send', data: '\x1b\r' })
    expect(keyAction(key({ key: 'Enter' }), false)).toBeNull()
    expect(keyAction(key({ key: 'Enter', shiftKey: true, metaKey: true }), false)).toBeNull()
    // keypress della stessa combinazione: xterm non deve vederlo.
    expect(swallowed(key({ key: 'Enter', shiftKey: true, type: 'keypress' }), false)).toBe(true)
    expect(keyAction(key({ key: 'c', metaKey: true }), true)).toEqual({ kind: 'copy' })
    expect(keyAction(key({ key: 'c', metaKey: true }), false)).toBeNull()
    expect(keyAction(key({ key: 'f', metaKey: true }), false)).toEqual({ kind: 'search' })
    expect(keyAction(key({ key: '=', metaKey: true }), false)).toEqual({ kind: 'zoom', delta: 1 })
  })

  it('nel terminale: ESC+CR va al processo, xterm non manda il CR', () => {
    const h = hooks()
    const e = createEntry(P, DEFAULT_TERMINAL_SETTINGS, 'dom', document.body, h)
    e.target = 'T1'
    const handler = xterm.keyHandler!
    expect(handler(key({ key: 'Enter', shiftKey: true }))).toBe(false)
    expect(handler(key({ key: 'Enter', shiftKey: true, type: 'keypress' }))).toBe(false)
    expect(handler(key({ key: 'Enter', shiftKey: true, type: 'keyup' }))).toBe(false)
    expect(h.inputs).toEqual([['T1', '\x1b\r']])
    // Invio normale e il resto: a xterm, che li manda con onData.
    expect(handler(key({ key: 'Enter' }))).toBe(true)
    xterm.onData?.('\r')
    expect(h.inputs).toEqual([
      ['T1', '\x1b\r'],
      ['T1', '\r'],
    ])
  })
})

async function shellWithSessions(views = [sessionView('S1', P), sessionView('S2', P, { title: 'Al lavoro', status: 'running' }, { agentRunning: true, diffText: null })]) {
  const boot = makeBoot()
  const be = fakeBackend(boot, [], views)
  act(() => useApp.getState().init(boot, be.api))
  render(<Shell />)
  fireEvent.click(within(screen.getByTestId('sidebar2')).getByRole('tab', { name: 'Agenti' }))
  await screen.findByRole('list', { name: 'Sessioni' })
  return be
}

describe('Sessioni: elenco e pulsanti', () => {
  it('barra 2 › Agenti: in esecuzione, sessioni con stato e branch, terminali', async () => {
    await shellWithSessions()
    const list = screen.getByRole('list', { name: 'Sessioni' })
    const rows = within(list).getAllByTestId('session-row')
    expect(rows).toHaveLength(2)
    expect(within(list).getByText('Sessione S1')).toBeInTheDocument()
    expect(within(list).getByText('cortex/sessione-s1')).toBeInTheDocument()
    expect(within(list).getByText('Ti aspetta')).toBeInTheDocument()
    expect(within(list).getByText('In corso')).toBeInTheDocument()
    // «Al lavoro» compare anche fra ciò che è in esecuzione.
    expect(screen.getAllByText('Al lavoro')).toHaveLength(2)
    expect(screen.getByText('Nessun terminale.')).toBeInTheDocument()
  })

  it('aprire una Sessione: log, diff a blocchi, Approva unisce', async () => {
    const be = await shellWithSessions()
    fireEvent.click(within(screen.getByRole('list', { name: 'Sessioni' })).getByText('Sessione S1'))
    expect(await screen.findByTestId('session-title')).toHaveTextContent('Sessione S1')
    expect(screen.getByRole('tab', { name: 'Sessione' })).toHaveAttribute('aria-selected', 'true')
    await waitFor(() => expect(screen.getByTestId('session-log')).toHaveTextContent('fatto'))
    const card = await screen.findByTestId('diff-card')
    expect(within(card).getByText('pagina.md')).toBeInTheDocument()
    expect(within(card).getByText('mondo')).toBeInTheDocument()
    expect(screen.getByTestId('diff-summary')).toHaveTextContent('1 file · +2 −0')
    fireEvent.click(screen.getByRole('button', { name: 'Approva e unisci' }))
    await waitFor(() => expect(be.api.approveSession).toHaveBeenCalledWith('S1'))
    await waitFor(() => expect(within(screen.getByRole('main')).getByTestId('session-status')).toHaveTextContent('Completata'))
    expect(screen.getByText(/Unita in main \(0123456\)/)).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Approva e unisci' })).toBeNull()
  })

  it('Scarta chiede conferma, poi toglie la Sessione', async () => {
    const be = await shellWithSessions()
    fireEvent.click(within(screen.getByRole('list', { name: 'Sessioni' })).getByText('Sessione S1'))
    await screen.findByTestId('session-title')
    fireEvent.click(screen.getByRole('button', { name: 'Scarta' }))
    expect(be.api.discardSession).not.toHaveBeenCalled()
    const ask = screen.getByRole('group', { name: /Scartare la sessione/ })
    fireEvent.click(within(ask).getByRole('button', { name: 'Annulla' }))
    expect(be.api.discardSession).not.toHaveBeenCalled()
    fireEvent.click(screen.getByRole('button', { name: 'Scarta' }))
    fireEvent.click(within(screen.getByRole('group', { name: /Scartare la sessione/ })).getByRole('button', { name: 'Scarta' }))
    await waitFor(() => expect(be.api.discardSession).toHaveBeenCalledWith('S1'))
    await waitFor(() => expect(within(screen.getByRole('list', { name: 'Sessioni' })).queryByText('Sessione S1')).toBeNull())
    expect(useWork.getState().pane[P]).toBe('chat')
  })

  it('agente al lavoro: Approva e Scarta spenti, Ferma disponibile', async () => {
    const be = await shellWithSessions()
    fireEvent.click(within(screen.getByRole('list', { name: 'Sessioni' })).getByText('Al lavoro'))
    await screen.findByTestId('session-title')
    expect(screen.getByRole('button', { name: 'Approva e unisci' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Scarta' })).toBeDisabled()
    fireEvent.click(screen.getByRole('button', { name: "Ferma l'agente" }))
    await waitFor(() => expect(be.api.stopSession).toHaveBeenCalledWith('S2'))
  })

  it('errore di Approva (repo sporco) mostrato, Sessione invariata', async () => {
    const be = await shellWithSessions()
    be.api.approveSession.mockRejectedValueOnce({ kind: 'conflict', message: 'Il repository principale ha modifiche non committate: committale o mettile da parte prima di unire.' })
    fireEvent.click(within(screen.getByRole('list', { name: 'Sessioni' })).getByText('Sessione S1'))
    await screen.findByTestId('session-title')
    fireEvent.click(screen.getByRole('button', { name: 'Approva e unisci' }))
    expect(await screen.findByText(/modifiche non committate/)).toBeInTheDocument()
    expect(within(screen.getByRole('main')).getByTestId('session-status')).toHaveTextContent('Ti aspetta')
    expect(screen.getByRole('button', { name: 'Approva e unisci' })).toBeEnabled()
  })

  it('nuova Sessione: prompt, agente rilevato, avvio', async () => {
    const be = await shellWithSessions([])
    fireEvent.click(screen.getByRole('button', { name: 'Nuova sessione' }))
    const start = await screen.findByRole('button', { name: 'Avvia la sessione' })
    expect(start).toBeDisabled()
    await waitFor(() => expect(screen.getByRole('combobox', { name: 'Agente' })).toHaveValue('custom'))
    fireEvent.change(screen.getByLabelText('Il task'), { target: { value: 'crea la pagina' } })
    fireEvent.click(start)
    await waitFor(() => expect(be.api.startSession).toHaveBeenCalledWith(P, 'crea la pagina', 'custom', null, expect.any(Function)))
    expect(await screen.findByTestId('session-title')).toHaveTextContent('crea la pagina')
    // Il log arriva sul Channel della Sessione.
    act(() => be.logs.get('S1')?.({ kind: 'log', text: 'riga dal vivo\n' }))
    await waitFor(() => expect(screen.getByTestId('session-log')).toHaveTextContent('riga dal vivo'))
  })
})

describe('scheda Terminale', () => {
  it('Chat · Terminale nel riquadro, terminale vuoto con i pulsanti', async () => {
    const boot = makeBoot()
    const be = fakeBackend(boot)
    act(() => useApp.getState().init(boot, be.api))
    render(<Shell />)
    const tabs = screen.getByRole('tablist', { name: 'Riquadro del progetto' })
    expect(within(tabs).getByRole('tab', { name: 'Chat' })).toHaveAttribute('aria-selected', 'true')
    fireEvent.click(within(tabs).getByRole('tab', { name: 'Terminale' }))
    expect(await screen.findByText('Nessun terminale aperto')).toBeInTheDocument()
    await waitFor(() => expect(be.api.listTerminals).toHaveBeenCalledWith(P))
  })
})

describe('stato: log e elenchi senza corse', () => {
  it('log riagganciato: eventi prima della risposta accodati, Channel vecchi ignorati', async () => {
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

  it('un elenco dei terminali chiesto prima dell’apertura non cancella il terminale nuovo', async () => {
    const be = fakeBackend()
    useWork.getState().setApi(be.api)
    let resolve!: (r: { terminals: TerminalInfo[]; warning: string | null }) => void
    be.api.listTerminals.mockImplementationOnce(() => new Promise((r) => (resolve = r)))
    const stale = useWork.getState().loadTerminals(P)
    const t = (id: string, createdAt: string): TerminalInfo => ({
      terminal: { id, projectID: P, title: 'Terminale', program: 'shell', workspace: {}, claudeSessionUsed: false, createdAt, lastActivity: createdAt },
      status: { kind: 'running' },
      label: 'in esecuzione',
      workingPath: '/tmp',
    })
    const info = t('T-NUOVO', '2026-12-05T10:00:00Z')
    be.api.listTerminals.mockResolvedValue({ terminals: [info, t('T-VECCHIO', '2026-12-04T10:00:00Z')], warning: null })
    useWork.getState().pendingDone(P, info)
    resolve({ terminals: [], warning: null })
    await stale
    expect(useWork.getState().terminals[P]?.map((x) => x.terminal.id)).toContain('T-NUOVO')
    await waitFor(() => expect(useWork.getState().terminals[P]).toHaveLength(2))
    // Senza scelta si apre il più recente.
    useWork.setState({ currentTerminal: {} })
    await useWork.getState().loadTerminals(P)
    expect(useWork.getState().currentTerminal[P]).toBe('T-NUOVO')
  })
})
