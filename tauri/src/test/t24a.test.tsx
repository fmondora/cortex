// T24a (I25): a Claude Code terminal shows its permission mode on its tab and in the Terminal list,
// with the chat's labels; the menu changes it; the confirmation appears only when the process is
// running. Fake in-memory backend, no PTY.
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'

// The real xterm does not run in jsdom: a mute Terminal is enough (there is no PTY here).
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
import type { ChatMode, TerminalInfo } from '../ipc/types'
import { TerminalModeMenu } from '../terminal/TerminalPane'
import { useApp } from '../state/store'
import { terminalMode, useWork } from '../state/work'
import { L, MODE_LABEL, restartInModeQuestion } from '../ui/labels'
import { MODE_LABEL as FOOTER_MODE_LABEL } from '../chat/ChatFooter'
import { fakeBackend, makeBoot, resetStore, THREE } from './helpers'

const P = THREE[0].id

beforeEach(() => resetStore())

function term(id: string, program: TerminalInfo['terminal']['program'], mode: ChatMode | undefined, status: TerminalInfo['status'] = { kind: 'running' }, title = id): TerminalInfo {
  return {
    terminal: {
      id,
      projectID: P,
      title,
      program,
      workspace: {},
      claudeSessionUsed: false,
      createdAt: '2026-12-10T09:00:00Z',
      lastActivity: '2026-12-10T09:05:00Z',
      ...(mode ? { permissionMode: mode } : {}),
    },
    status,
    label: status.kind === 'running' ? 'running' : 'ended',
    workingPath: '/tmp/cortex-test/alfa',
  }
}

describe('labels', () => {
  it('the terminal uses the chat footer’s mode labels, from labels.ts', () => {
    expect(MODE_LABEL).toEqual({ readOnly: 'Read', plan: 'Plan', edit: 'Edit' })
    expect(FOOTER_MODE_LABEL).toBe(MODE_LABEL)
    expect(restartInModeQuestion('plan')).toBe('Restart Claude in Plan mode? A turn in progress is interrupted.')
    expect(terminalMode(term('a', 'claude', 'edit'))).toBe('edit')
    expect(terminalMode(term('b', 'shell', undefined))).toBeNull()
    expect(terminalMode(term('c', 'codex', undefined))).toBeNull()
  })
})

describe('the mode menu', () => {
  it.each(['readOnly', 'plan', 'edit'] as ChatMode[])('shows %s with its label and the three modes', (mode) => {
    render(<TerminalModeMenu mode={mode} live={false} onPick={() => undefined} />)
    const button = screen.getByTestId('terminal-mode')
    expect(button).toHaveTextContent(MODE_LABEL[mode])
    expect(button).toHaveAttribute('aria-label', `${L.permissionMode}: ${MODE_LABEL[mode]}`)
    fireEvent.click(button)
    const menu = screen.getByRole('menu', { name: L.permissionMode })
    const items = within(menu).getAllByRole('menuitemradio')
    expect(items.map((i) => i.textContent)).toEqual(['Read', 'Plan', 'Edit'])
    expect(items.filter((i) => i.getAttribute('aria-checked') === 'true').map((i) => i.textContent)).toEqual([MODE_LABEL[mode]])
  })

  it('a stopped process changes mode at once, without a confirmation', () => {
    const onPick = vi.fn()
    render(<TerminalModeMenu mode="readOnly" live={false} onPick={onPick} />)
    fireEvent.click(screen.getByTestId('terminal-mode'))
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Plan' }))
    expect(screen.queryByTestId('terminal-mode-confirm')).toBeNull()
    expect(onPick).toHaveBeenCalledWith('plan')
  })

  it('a running process asks first; Cancel changes nothing, Restart changes it', () => {
    const onPick = vi.fn()
    render(<TerminalModeMenu mode="readOnly" live onPick={onPick} />)
    fireEvent.click(screen.getByTestId('terminal-mode'))
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Plan' }))
    const confirm = screen.getByTestId('terminal-mode-confirm')
    expect(confirm).toHaveTextContent(restartInModeQuestion('plan'))
    expect(onPick).not.toHaveBeenCalled()
    fireEvent.click(within(confirm).getByRole('button', { name: L.cancel }))
    expect(screen.queryByTestId('terminal-mode-confirm')).toBeNull()
    expect(onPick).not.toHaveBeenCalled()
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Edit' }))
    fireEvent.click(within(screen.getByTestId('terminal-mode-confirm')).getByRole('button', { name: L.restart }))
    expect(onPick).toHaveBeenCalledWith('edit')
  })

  it('the current mode closes the menu and restarts nothing', () => {
    const onPick = vi.fn()
    render(<TerminalModeMenu mode="plan" live onPick={onPick} />)
    fireEvent.click(screen.getByTestId('terminal-mode'))
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Plan' }))
    expect(screen.queryByRole('menu')).toBeNull()
    expect(onPick).not.toHaveBeenCalled()
  })
})

describe('in the Terminal pane', () => {
  function start(terminals: TerminalInfo[]) {
    const boot = makeBoot()
    const be = fakeBackend(boot)
    be.api.listTerminals.mockImplementation(async () => ({ terminals, warning: null }))
    act(() => useApp.getState().init(boot, be.api))
    render(<Shell />)
    act(() => useWork.getState().setPane(P, 'terminal'))
    return be
  }

  it('each Claude tab shows its mode; the Shell and the other agents show none', async () => {
    start([term('T-READ', 'claude', 'readOnly'), term('T-PLAN', 'claude', 'plan'), term('T-EDIT', 'claude', 'edit'), term('T-SHELL', 'shell', undefined), term('T-CODEX', 'codex', undefined)])
    const tabs = await screen.findByRole('tablist', { name: L.terminals })
    await waitFor(() => expect(within(tabs).getAllByRole('tab')).toHaveLength(5))
    const modeOf = (title: string) => within(within(tabs).getByRole('tab', { name: new RegExp(`^${title}`) })).queryByTestId('tab-mode')?.textContent ?? null
    expect(modeOf('T-READ')).toBe('Read')
    expect(modeOf('T-PLAN')).toBe('Plan')
    expect(modeOf('T-EDIT')).toBe('Edit')
    expect(modeOf('T-SHELL')).toBeNull()
    expect(modeOf('T-CODEX')).toBeNull()
  })

  it('the terminal bar: running → confirmation, then the restart call with the new mode', async () => {
    const be = start([term('T-RUN', 'claude', 'readOnly')])
    act(() => useWork.getState().selectTerminal(P, 'T-RUN'))
    const bar = await screen.findByTestId('terminal-bar')
    fireEvent.click(within(bar).getByTestId('terminal-mode'))
    fireEvent.click(within(bar).getByRole('menuitemradio', { name: 'Plan' }))
    expect(be.api.setTerminalMode).not.toHaveBeenCalled()
    fireEvent.click(within(within(bar).getByTestId('terminal-mode-confirm')).getByRole('button', { name: L.restart }))
    await waitFor(() => expect(be.api.setTerminalMode).toHaveBeenCalledTimes(1))
    expect(be.api.setTerminalMode.mock.calls[0].slice(0, 3)).toEqual([P, 'T-RUN', 'plan'])
  })

  it('the terminal bar: a stopped Claude changes mode without a confirmation', async () => {
    const be = start([term('T-OFF', 'claude', 'plan', { kind: 'exited', code: 0 })])
    act(() => useWork.getState().selectTerminal(P, 'T-OFF'))
    const bar = await screen.findByTestId('terminal-bar')
    fireEvent.click(within(bar).getByTestId('terminal-mode'))
    fireEvent.click(within(bar).getByRole('menuitemradio', { name: 'Edit' }))
    expect(within(bar).queryByTestId('terminal-mode-confirm')).toBeNull()
    await waitFor(() => expect(be.api.setTerminalMode).toHaveBeenCalledTimes(1))
    expect(be.api.setTerminalMode.mock.calls[0].slice(0, 3)).toEqual([P, 'T-OFF', 'edit'])
  })

  it('the Terminal list (sidebar 2) shows the mode on a Claude row only', async () => {
    start([term('T-PLAN', 'claude', 'plan'), term('T-SHELL', 'shell', undefined)])
    const list = await screen.findByRole('list', { name: L.openTerminals })
    await waitFor(() => expect(within(list).getAllByRole('listitem')).toHaveLength(2))
    expect(within(list).getAllByTestId('row-mode').map((r) => r.textContent)).toEqual(['Plan'])
  })
})
