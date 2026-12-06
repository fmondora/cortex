// Criterio 12 di T10a: riquadro «Aperta nel terminale» col compositore spento, icona nell'elenco,
// segnaposto dei tratti (chiuso e aperto), «in pausa» in barra 2, cartella occupata con la Sessione
// per prima, voci in Impostazioni, «Agenti vivi». Backend finto in memoria, nessun PTY.
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { beforeEach, describe, expect, it, vi } from 'vitest'

// xterm vero non gira in jsdom: basta un Terminal muto (il PTY qui non c'è).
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
// Il riquadro del terminale osserva la sua misura: in jsdom non c'è.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver
vi.mock('@xterm/addon-search', () => ({ SearchAddon: class { findNext() {} findPrevious() {} } }))
import { Shell } from '../App'
import { FolderBusyRow } from '../chat/ChatPane'
import { lastTurnInTerminal } from '../chat/ChatFooter'
import { SPAN_NOTE, SPAN_NOTE_TURNS, SpanRow, spanLabel, toItems } from '../chat/Messages'
import { LiveAgents } from '../attention/RunningList'
import type { Conversation, TerminalInfo, TerminalsLoad } from '../ipc/types'
import { AgentLimits } from '../shell/Settings'
import { AgentLimitBox, FolderBusy } from '../terminal/TerminalPane'
import { useApp } from '../state/store'
import { useAttention } from '../state/attention'
import { DEFAULT_TERMINAL_SETTINGS, useWork } from '../state/work'
import { L } from '../ui/labels'
import { conversation, fakeBackend, makeBoot, msg, resetStore, runningItem, summaryOf, THREE } from './helpers'

const P = THREE[0].id
const sample = <T,>(name: string): T => JSON.parse(readFileSync(join(process.cwd(), 'ipc-samples', name), 'utf8')) as T
const hhmm = (iso: string) => new Date(iso).toLocaleTimeString('it-IT', { hour: '2-digit', minute: '2-digit' })

beforeEach(() => resetStore())

async function startChat(chats: Conversation[], live: Record<string, string> = {}) {
  const boot = makeBoot()
  const be = fakeBackend(boot, chats)
  be.api.listChats.mockImplementation(async (projectId: string) => ({
    chats: chats.filter((c) => c.projectID === projectId).map((c) => ({ ...summaryOf(c), ...(live[c.id] ? { liveTerminalId: live[c.id] } : {}) })),
    warnings: [],
  }))
  act(() => useApp.getState().init(boot, be.api))
  render(<Shell />)
  await screen.findByRole('textbox', { name: 'Message' })
  return be
}

describe('chat aperta nel terminale', () => {
  it('riquadro «Aperta nel terminale · Vai al terminale · Torna alla chat» e compositore spento', async () => {
    const be = await startChat([conversation('C1', P, [msg('m1', 'user', 'hello'), msg('m2', 'assistant', 'eco')], { title: 'Lavoro' })], { C1: 'T1' })
    const bar = await screen.findByTestId('open-in-terminal')
    expect(bar).toHaveTextContent(L.openInTerminal)
    expect(within(bar).getByRole('button', { name: L.goToTerminal })).toBeInTheDocument()
    expect(screen.getByRole('textbox', { name: 'Message' })).toBeDisabled()
    expect(screen.getByTestId('continue-in-terminal')).toBeDisabled()

    fireEvent.click(within(bar).getByRole('button', { name: L.goToTerminal }))
    expect(useWork.getState().currentTerminal[P]).toBe('T1')
    expect(useWork.getState().pane[P]).toBe('terminal')

    act(() => useWork.getState().setPane(P, 'chat'))
    fireEvent.click(within(await screen.findByTestId('open-in-terminal')).getByRole('button', { name: L.returnToChat }))
    await waitFor(() => expect(be.api.returnToChat).toHaveBeenCalledWith('C1'))
  })

  it('senza terminale vivo: niente riquadro, «Continua nel terminale» nel piè apre il terminale legato', async () => {
    await startChat([conversation('C1', P, [msg('m1', 'user', 'hello')])])
    expect(screen.queryByTestId('open-in-terminal')).toBeNull()
    expect(screen.getByRole('textbox', { name: 'Message' })).toBeEnabled()
    fireEvent.click(screen.getByTestId('continue-in-terminal'))
    expect(useWork.getState().pending[P]).toMatchObject({ program: 'claude', chatId: 'C1' })
    expect(useWork.getState().pane[P]).toBe('terminal')
  })

  it('elenco delle chat: icona del terminale; il clic apre il tab Terminale su quel terminale', async () => {
    await startChat([conversation('C1', P, [], { title: 'Nel terminale' }), conversation('C2', P, [], { title: 'Normale' })], { C1: 'T9' })
    const list = await screen.findByRole('list', { name: L.recentChats })
    await waitFor(() => expect(within(list).getAllByTestId('chat-terminal-icon')).toHaveLength(1))
    const row = within(list).getByText('Nel terminale').closest('button')!
    expect(row).toHaveAttribute('data-live-terminal', 'true')
    expect(within(list).getByText('Normale').closest('button')).not.toHaveAttribute('data-live-terminal')
    fireEvent.click(row)
    expect(useWork.getState().currentTerminal[P]).toBe('T9')
    expect(useWork.getState().pane[P]).toBe('terminal')
  })

  it('piè: «ultimo turno: terminale» solo se l’ultimo turno è passato dal terminale', async () => {
    const viaTerm = conversation('C1', P, [msg('m1', 'user', 'hello'), msg('m2', 'user', 'riga', { via: 'terminal' }), msg('m3', 'assistant', 'eco: riga', { via: 'terminal' })])
    expect(lastTurnInTerminal(viaTerm)).toBe(true)
    expect(lastTurnInTerminal(conversation('C2', P, [msg('m1', 'user', 'hello'), msg('m2', 'assistant', 'ok')]))).toBe(false)
    await startChat([viaTerm])
    expect(await screen.findByTestId('last-turn-terminal')).toHaveTextContent('last turn: terminal')
    expect(screen.getByTestId('last-turn-terminal')).toHaveAttribute('title', expect.stringContaining("Claude's interactive ones"))
  })
})

describe('segnaposto dei tratti nel terminale', () => {
  const closed = { terminalID: 'T1', startedAt: '2026-12-05T10:25:00Z', endedAt: '2026-12-05T10:52:00Z' }
  const open = { terminalID: 'T2', startedAt: '2026-12-05T11:00:00Z' }

  it('chiuso «Nel terminale · 11:25–11:52», aperto «Nel terminale da 11:25», con la nota piccola', () => {
    expect(spanLabel(closed)).toBe(`In the terminal · ${hhmm(closed.startedAt)}–${hhmm(closed.endedAt)}`)
    expect(spanLabel(open)).toBe(`In the terminal since ${hhmm(open.startedAt)}`)
    const { unmount } = render(<SpanRow span={closed} turns={false} />)
    expect(screen.getByTestId('terminal-span')).toHaveTextContent(SPAN_NOTE)
    expect(screen.getByTestId('terminal-span')).not.toHaveAttribute('data-open')
    unmount()
    render(<SpanRow span={open} turns={false} />)
    expect(screen.getByTestId('terminal-span')).toHaveAttribute('data-open', 'true')
  })

  it('il segnaposto sta fra i messaggi al suo posto; coi turni catturati dice «testo dei turni, non i passaggi»', () => {
    const messages = [
      msg('a', 'user', 'prima', { date: '2026-12-05T10:00:00Z' }),
      msg('b', 'user', 'riga', { date: '2026-12-05T10:30:00Z', via: 'terminal' }),
      msg('c', 'assistant', 'eco: riga', { date: '2026-12-05T10:30:01Z', via: 'terminal' }),
      msg('d', 'user', 'dopo', { date: '2026-12-05T10:55:00Z' }),
    ]
    const items = toItems(messages, [closed, open])
    expect(items.map((i) => (i.kind === 'msg' ? i.message.id : i.kind))).toEqual(['a', 'span', 'b', 'c', 'd', 'span'])
    const first = items[1]
    expect(first.kind === 'span' && first.turns).toBe(true)
    render(<SpanRow span={closed} turns />)
    expect(screen.getByTestId('terminal-span')).toHaveTextContent(SPAN_NOTE_TURNS)
    expect(SPAN_NOTE_TURNS).toContain('text of the turns, not the steps')
  })

  it('nella chat vera: un tratto chiuso e uno aperto', async () => {
    await startChat([conversation('C1', P, [msg('a', 'user', 'prima')], { terminalSpans: [closed, open] })])
    await waitFor(() => expect(screen.getAllByTestId('terminal-span')).toHaveLength(2))
    const [c, o] = screen.getAllByTestId('terminal-span')
    expect(c).toHaveTextContent(spanLabel(closed))
    expect(o).toHaveTextContent(spanLabel(open))
  })
})

describe('paused', () => {
  it('barra 2 › Agenti › Terminali: «In pausa · inattivo/tetto» con Riapri', async () => {
    const boot = makeBoot()
    const be = fakeBackend(boot)
    const load = sample<TerminalsLoad>('terminals-load.json')
    const terminals: TerminalInfo[] = load.terminals.map((t) => ({ ...t, terminal: { ...t.terminal, projectID: P } }))
    be.api.listTerminals.mockImplementation(async () => ({ terminals, warning: null }))
    act(() => useApp.getState().init(boot, be.api))
    render(<Shell />)
    fireEvent.click(within(screen.getByTestId('sidebar2')).getByRole('tab', { name: 'Agents' }))
    expect(await screen.findByText(L.pausedIdle)).toBeInTheDocument()
    expect(screen.getByText(L.pausedLimit)).toBeInTheDocument()
    const idle = screen.getByText(L.pausedIdle).closest('li')!
    fireEvent.click(within(idle).getByRole('button', { name: 'Reopen' }))
    expect(useWork.getState().pane[P]).toBe('terminal')
    expect(useWork.getState().currentTerminal[P]).toBe(terminals[1].terminal.id)
  })

  it('«In corso»: «Agenti vivi: 3 di 6» più i turni di chat', () => {
    act(() => {
      useWork.setState({ terminalSettings: { ...DEFAULT_TERMINAL_SETTINGS } })
      useAttention.setState({ running: [runningItem('terminal', 'T1'), runningItem('terminal', 'T2'), runningItem('terminal', 'T3'), runningItem('chatTurn', 'C1')] })
    })
    render(<LiveAgents />)
    expect(screen.getByTestId('live-agents')).toHaveTextContent('Live agents: 3 of 6 · 1 chat turn in progress')
    act(() => useWork.setState({ terminalSettings: { ...DEFAULT_TERMINAL_SETTINGS, maxLiveAgents: 4 } }))
    expect(screen.getByTestId('live-agents')).toHaveTextContent('Live agents: 3 of 4')
  })
})

describe('Impostazioni › Terminale', () => {
  it('pausa (5–240 o mai) e tetto (1–20), con la riga che dice che la conversazione resta', async () => {
    const boot = makeBoot()
    const be = fakeBackend(boot)
    act(() => {
      useWork.getState().setApi(be.api)
      useWork.setState({ terminalSettings: { ...DEFAULT_TERMINAL_SETTINGS } })
    })
    render(<AgentLimits />)
    const box = screen.getByTestId('agent-limits')
    expect(box).toHaveTextContent(L.agentIdle)
    expect(box).toHaveTextContent(L.maxLiveAgents)
    expect(box).toHaveTextContent('the chat does not')
    const minutes = screen.getByRole('spinbutton', { name: 'Minutes before the pause' })
    expect(minutes).toHaveValue(30)
    expect(minutes).toHaveAttribute('min', '5')
    expect(minutes).toHaveAttribute('max', '240')
    const cap = screen.getByRole('spinbutton', { name: 'Limit of live agents' })
    expect(cap).toHaveValue(6)
    expect(cap).toHaveAttribute('min', '1')
    expect(cap).toHaveAttribute('max', '20')
    fireEvent.change(cap, { target: { value: '3' } })
    await waitFor(() => expect(be.api.setTerminalSettings).toHaveBeenCalledWith(expect.objectContaining({ maxLiveAgents: 3 })))
    fireEvent.click(screen.getByRole('checkbox', { name: 'Never pause' }))
    await waitFor(() => expect(be.api.setTerminalSettings).toHaveBeenCalledWith(expect.objectContaining({ agentIdleMinutes: 0 })))
  })
})

describe('cartella occupata', () => {
  const owner = { kind: 'chat', id: 'C9', title: 'Altra' }

  it('terminale: la nuova Sessione per prima (predefinita), poi «Parti comunque», poi Annulla', () => {
    const conflict = { program: 'claude' as const, workspace: {}, message: 'La cartella è occupata dalla chat «Altra».', check: { path: '/tmp/x', owner, repository: true, dirtyFiles: 2 } }
    render(<FolderBusy projectId={P} conflict={conflict} />)
    const box = screen.getByTestId('folder-busy')
    const buttons = within(box).getAllByRole('button').map((b) => b.textContent)
    expect(buttons).toEqual([L.openInNewSession, L.startAnyway, L.cancel])
    expect(within(box).getByRole('button', { name: L.openInNewSession })).toHaveFocus()
    expect(box).toHaveTextContent('Two agents will be able to edit the same files')
    expect(screen.getByTestId('dirty-files')).toHaveTextContent('2 modified files are not in the new Session')
  })

  it('progetto senza git: niente Sessione, e il perché', () => {
    const conflict = { program: 'shell' as const, workspace: {}, message: 'Occupata.', check: { path: '/tmp/x', owner, repository: false, dirtyFiles: 0 } }
    render(<FolderBusy projectId={P} conflict={conflict} />)
    expect(screen.queryByRole('button', { name: L.openInNewSession })).toBeNull()
    expect(screen.getByRole('button', { name: L.startAnyway })).toHaveFocus()
    expect(screen.getByTestId('folder-busy')).toHaveTextContent('is not a git repository')
  })

  it('chat in Modifica: «Usa una nuova sessione» (predefinita) o «Questo turno in sola lettura», niente scrittura senza lock', () => {
    const calls: string[] = []
    render(<FolderBusyRow owner={owner} check={{ path: '/tmp/x', owner, repository: true, dirtyFiles: 1 }} onNewSession={() => calls.push('new')} onReadOnly={() => calls.push('ro')} />)
    const row = screen.getByTestId('chat-folder-busy')
    expect(within(row).getAllByRole('button').map((b) => b.textContent)).toEqual([L.useNewSession, L.readOnlyTurn])
    expect(within(row).getByRole('button', { name: L.useNewSession })).toHaveFocus()
    expect(screen.getByTestId('dirty-files')).toHaveTextContent('1 modified file')
    fireEvent.click(within(row).getByRole('button', { name: L.readOnlyTurn }))
    fireEvent.click(within(row).getByRole('button', { name: L.useNewSession }))
    expect(calls).toEqual(['ro', 'new'])
  })

  it('chat in Modifica nella Shell: la riga compare se un altro tiene la cartella; la sola lettura la chiude', async () => {
    const boot = makeBoot()
    const chats = [conversation('C1', P, [], { mode: 'edit' })]
    const be = fakeBackend(boot, chats)
    be.api.lockStatus.mockImplementation((async () => owner) as never)
    act(() => useApp.getState().init(boot, be.api))
    render(<Shell />)
    const row = await screen.findByTestId('chat-folder-busy')
    await waitFor(() => expect(be.api.folderCheck).toHaveBeenCalled())
    fireEvent.click(within(row).getByRole('button', { name: L.readOnlyTurn }))
    expect(screen.queryByTestId('chat-folder-busy')).toBeNull()
    expect(screen.getByRole('textbox', { name: 'Message' })).toBeEnabled()
  })
})

describe('tetto con tutti al lavoro', () => {
  it('agentLimit: il messaggio e l’elenco degli agenti vivi, ciascuno con Ferma', async () => {
    const boot = makeBoot()
    const be = fakeBackend(boot, [], [], [], [runningItem('terminal', 'T1', { title: 'Claude Code 1' }), runningItem('terminal', 'T2', { title: 'Codex 2' }), runningItem('chatTurn', 'C1', { title: 'Una chat' })])
    act(() => {
      useAttention.getState().setApi(be.api)
      useWork.getState().setApi(be.api)
      useWork.setState({ pending: { [P]: { program: 'claude', workspace: {}, force: false } } })
      useWork.getState().pendingDone(P, null, { kind: 'agentLimit', message: 'There are already 2 live agents out of 2, and all are working: “Claude Code 1”, “Codex 2”. Stop one of them, then try again.' })
    })
    render(<AgentLimitBox projectId={P} message={useWork.getState().errors[`agentLimit:${P}`]!} />)
    const box = screen.getByTestId('agent-limit')
    expect(box).toHaveTextContent('all are working')
    await waitFor(() => expect(within(box).getAllByRole('button', { name: /^Stop / })).toHaveLength(2))
    fireEvent.click(within(box).getByRole('button', { name: 'Stop Codex 2' }))
    await waitFor(() => expect(be.api.stopRunning).toHaveBeenCalled())
    expect(useWork.getState().errors[`terminals:${P}`] ?? null).toBeNull()
  })
})
