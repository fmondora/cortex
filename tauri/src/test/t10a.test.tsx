// T10a criterion 12: «Open in the terminal» box with the composer disabled, icon in the list, stretch
// placeholders (closed and open), «paused» in sidebar 2, busy folder with the Session first, items in
// Settings, «Live agents». Fake in-memory backend, no PTY.
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { beforeEach, describe, expect, it, vi } from 'vitest'

// The real xterm does not run in jsdom: a mute Terminal is enough (there is no PTY here).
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
// The terminal pane observes its size: jsdom has none.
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

describe('chat open in the terminal', () => {
  it('box «Open in the terminal · Go to terminal · Back to chat» and composer disabled', async () => {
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

  it('without a live terminal: no box, «Continue in terminal» in the footer opens the bound terminal', async () => {
    await startChat([conversation('C1', P, [msg('m1', 'user', 'hello')])])
    expect(screen.queryByTestId('open-in-terminal')).toBeNull()
    expect(screen.getByRole('textbox', { name: 'Message' })).toBeEnabled()
    fireEvent.click(screen.getByTestId('continue-in-terminal'))
    expect(useWork.getState().pending[P]).toMatchObject({ program: 'claude', chatId: 'C1' })
    expect(useWork.getState().pane[P]).toBe('terminal')
  })

  it('chat list: terminal icon; the click opens the Terminal tab on that terminal', async () => {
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

  it('footer: «last turn: terminal» only if the last turn went through the terminal', async () => {
    const viaTerm = conversation('C1', P, [msg('m1', 'user', 'hello'), msg('m2', 'user', 'riga', { via: 'terminal' }), msg('m3', 'assistant', 'eco: riga', { via: 'terminal' })])
    expect(lastTurnInTerminal(viaTerm)).toBe(true)
    expect(lastTurnInTerminal(conversation('C2', P, [msg('m1', 'user', 'hello'), msg('m2', 'assistant', 'ok')]))).toBe(false)
    await startChat([viaTerm])
    expect(await screen.findByTestId('last-turn-terminal')).toHaveTextContent('last turn: terminal')
    expect(screen.getByTestId('last-turn-terminal')).toHaveAttribute('title', expect.stringContaining("Claude's interactive ones"))
  })
})

describe('terminal stretch placeholders', () => {
  const closed = { terminalID: 'T1', startedAt: '2026-12-05T10:25:00Z', endedAt: '2026-12-05T10:52:00Z' }
  const open = { terminalID: 'T2', startedAt: '2026-12-05T11:00:00Z' }

  it('closed «In the terminal · 11:25–11:52», open «In the terminal since 11:25», with the small note', () => {
    expect(spanLabel(closed)).toBe(`In the terminal · ${hhmm(closed.startedAt)}–${hhmm(closed.endedAt)}`)
    expect(spanLabel(open)).toBe(`In the terminal since ${hhmm(open.startedAt)}`)
    const { unmount } = render(<SpanRow span={closed} turns={false} />)
    expect(screen.getByTestId('terminal-span')).toHaveTextContent(SPAN_NOTE)
    expect(screen.getByTestId('terminal-span')).not.toHaveAttribute('data-open')
    unmount()
    render(<SpanRow span={open} turns={false} />)
    expect(screen.getByTestId('terminal-span')).toHaveAttribute('data-open', 'true')
  })

  it('the placeholder sits among the messages in its place; with captured turns it says «turn text, not the steps»', () => {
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

  it('in the real chat: one closed stretch and one open', async () => {
    await startChat([conversation('C1', P, [msg('a', 'user', 'prima')], { terminalSpans: [closed, open] })])
    await waitFor(() => expect(screen.getAllByTestId('terminal-span')).toHaveLength(2))
    const [c, o] = screen.getAllByTestId('terminal-span')
    expect(c).toHaveTextContent(spanLabel(closed))
    expect(o).toHaveTextContent(spanLabel(open))
  })
})

describe('paused', () => {
  it('sidebar 2 beside Terminal: «Paused · idle/limit» with Reopen', async () => {
    const boot = makeBoot()
    const be = fakeBackend(boot)
    const load = sample<TerminalsLoad>('terminals-load.json')
    const terminals: TerminalInfo[] = load.terminals.map((t) => ({ ...t, terminal: { ...t.terminal, projectID: P } }))
    be.api.listTerminals.mockImplementation(async () => ({ terminals, warning: null }))
    act(() => useApp.getState().init(boot, be.api))
    render(<Shell />)
    // T21c: the terminals are listed beside the Terminal pane (sidebar 2 has no tabs of its own).
    act(() => useWork.getState().setPane(P, 'session'))
    expect(await screen.findByText(L.pausedIdle)).toBeInTheDocument()
    expect(screen.getByText(L.pausedLimit)).toBeInTheDocument()
    const idle = screen.getByText(L.pausedIdle).closest('li')!
    fireEvent.click(within(idle).getByRole('button', { name: 'Reopen' }))
    expect(useWork.getState().pane[P]).toBe('terminal')
    expect(useWork.getState().currentTerminal[P]).toBe(terminals[1].terminal.id)
  })

  it('«Running»: «Live agents: 3 of 6» plus the chat turns', () => {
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

describe('Settings › Terminal', () => {
  it('pause (5–240 or never) and cap (1–20), with the line saying the conversation stays', async () => {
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

describe('busy folder', () => {
  const owner = { kind: 'chat', id: 'C9', title: 'Altra' }

  it('terminal: the new Session first (default), then «Start anyway», then Cancel', () => {
    const conflict = { program: 'claude' as const, workspace: {}, message: 'La cartella è occupata dalla chat «Altra».', check: { path: '/tmp/x', owner, repository: true, dirtyFiles: 2 } }
    render(<FolderBusy projectId={P} conflict={conflict} />)
    const box = screen.getByTestId('folder-busy')
    const buttons = within(box).getAllByRole('button').map((b) => b.textContent)
    expect(buttons).toEqual([L.openInNewSession, L.startAnyway, L.cancel])
    expect(within(box).getByRole('button', { name: L.openInNewSession })).toHaveFocus()
    expect(box).toHaveTextContent('Two agents will be able to edit the same files')
    expect(screen.getByTestId('dirty-files')).toHaveTextContent('2 modified files are not in the new Session')
  })

  it('project without git: no Session, and why', () => {
    const conflict = { program: 'shell' as const, workspace: {}, message: 'Occupata.', check: { path: '/tmp/x', owner, repository: false, dirtyFiles: 0 } }
    render(<FolderBusy projectId={P} conflict={conflict} />)
    expect(screen.queryByRole('button', { name: L.openInNewSession })).toBeNull()
    expect(screen.getByRole('button', { name: L.startAnyway })).toHaveFocus()
    expect(screen.getByTestId('folder-busy')).toHaveTextContent('is not a git repository')
  })

  it('chat in Edit: «Use a new Session» (default) or «This turn read-only», no write without a lock', () => {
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

  it('chat in Edit in the Shell: the line shows if someone else holds the folder; read-only closes it', async () => {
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

describe('cap with everyone working', () => {
  it('agentLimit: the message and the list of live agents, each with Stop', async () => {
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
