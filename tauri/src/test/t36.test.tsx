// T36 (I35): the one brain picker of the terminals (logo as a monogram, name, state with its reason and fix, profile
// and model from Rust's lists), in «+ New terminal», the empty state and the header; the header's switch calls the
// backend; the main-folder refusal of Full asks the area's confirmation and repeats. Fake backend, no PTY.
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
import type { TerminalInfo } from '../ipc/types'
import { BrainPicker, initialPick } from '../terminal/BrainPicker'
import { TerminalModeMenu } from '../terminal/TerminalPane'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { BRAIN, FULL_MAIN_FOLDER_CONFLICT, L, P as PHRASE } from '../ui/labels'
import { BRAINS, fakeBackend, makeBoot, resetStore, THREE } from './helpers'

const P = THREE[0].id

beforeEach(() => resetStore())

function term(id: string, program: TerminalInfo['terminal']['program'], extra: Partial<TerminalInfo['terminal']> = {}): TerminalInfo {
  return {
    terminal: { id, projectID: P, title: id, program, workspace: {}, claudeSessionUsed: false, createdAt: '2026-12-14T09:00:00Z', lastActivity: '2026-12-14T09:05:00Z', ...extra },
    status: { kind: 'running' },
    label: 'running',
    workingPath: '/tmp/cortex-test/alfa',
  }
}

function start(terminals: TerminalInfo[] = []) {
  const boot = makeBoot()
  const be = fakeBackend(boot)
  be.api.listTerminals.mockImplementation(async () => ({ terminals, warning: null }))
  act(() => useApp.getState().init(boot, be.api))
  render(<Shell />)
  act(() => useWork.getState().setPane(P, 'terminal'))
  return be
}

describe('the picker', () => {
  it('each brain: monogram, name, state; a ready one has no reason', () => {
    render(<BrainPicker brains={BRAINS} initial={initialPick(BRAINS, 'claude')} actionLabel={BRAIN.open} onPick={() => undefined} />)
    for (const b of BRAINS.brains) {
      const row = screen.getByTestId(`brain-${b.program}`)
      expect(row).toHaveTextContent(b.label)
      expect(within(row).getByTestId(`monogram-${b.program}`)).toBeInTheDocument()
      expect(within(row).getByTestId(`brain-state-${b.program}`)).toHaveTextContent(BRAIN.state[b.state])
    }
    expect(screen.getByTestId('brain-claude')).toHaveAttribute('aria-checked', 'true')
    expect(screen.queryByTestId('brain-reason-claude')).toBeNull()
    expect(document.querySelector('img')).toBeNull()
  })

  it.each([
    ['codex', 'Not signed in.', BRAIN.fix.signIn, 'codex login', true],
    ['grok', 'not found in PATH', BRAIN.fix.install, 'CORTEX_GROK_PATH', false],
    ['qwen', 'The engine probe failed', BRAIN.fix.why, 'probe-engines.sh', false],
  ] as const)('%s: its reason, its fix inline, «Detect again»; opens only if it can', (program, reason, fixLabel, fixText, opens) => {
    const onDetect = vi.fn()
    const onPick = vi.fn()
    render(<BrainPicker brains={BRAINS} initial={initialPick(BRAINS, 'claude')} actionLabel={BRAIN.open} onPick={onPick} onDetect={onDetect} />)
    fireEvent.click(screen.getByTestId(`brain-${program}`))
    expect(screen.getByTestId(`brain-reason-${program}`)).toHaveTextContent(reason)
    expect(screen.queryByTestId(`brain-fix-text-${program}`)).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: fixLabel }))
    expect(screen.getByTestId(`brain-fix-text-${program}`)).toHaveTextContent(fixText)
    fireEvent.click(screen.getByTestId('brain-detect'))
    expect(onDetect).toHaveBeenCalled()
    const go = screen.getByTestId('brain-go')
    if (opens) expect(go).toBeEnabled()
    else expect(go).toBeDisabled()
  })

  it('Claude Code: Full by default, the four modes and the user’s profile, the models from the list', () => {
    const onPick = vi.fn()
    render(<BrainPicker brains={BRAINS} initial={initialPick(BRAINS, 'claude')} actionLabel={BRAIN.open} onPick={onPick} />)
    const profile = screen.getByTestId('brain-profile') as HTMLSelectElement
    expect(profile.value).toBe('full')
    expect([...profile.options].map((o) => o.textContent)).toEqual(['Read', 'Plan', 'Edit', 'Full', `work · ${BRAIN.yours}`])
    const model = screen.getByTestId('brain-model') as HTMLSelectElement
    expect([...model.options].map((o) => o.textContent)).toEqual([BRAIN.defaultModel, 'fable', 'opus', 'sonnet'])
    fireEvent.change(model, { target: { value: 'opus' } })
    fireEvent.change(profile, { target: { value: 'user:work' } })
    fireEvent.click(screen.getByTestId('brain-go'))
    expect(onPick).toHaveBeenCalledWith({ program: 'claude', profile: 'user:work', model: 'opus' })
    // Codex: its default and its profiles, no model list.
    fireEvent.click(screen.getByTestId('brain-codex'))
    expect([...(screen.getByTestId('brain-profile') as HTMLSelectElement).options].map((o) => o.value)).toEqual(['default', 'user:fast'])
    expect(screen.queryByTestId('brain-model')).toBeNull()
  })

  it('the area’s remembered choice comes first, if it still fits', () => {
    const remembered = { ...BRAINS, areaDefault: { program: 'claude' as const, profile: 'plan', model: 'sonnet' } }
    expect(initialPick(remembered, 'claude')).toEqual({ program: 'claude', profile: 'plan', model: 'sonnet' })
    expect(initialPick(remembered, 'codex')).toEqual({ program: 'codex', profile: 'default', model: null })
    const gone = { ...BRAINS, areaDefault: { program: 'claude' as const, profile: 'user:gone', model: 'gpt' } }
    expect(initialPick(gone, 'claude')).toEqual({ program: 'claude', profile: 'full', model: null })
  })
})

describe('the mode menu of a plain terminal', () => {
  it('offers Full; a profile of the user’s is its label', () => {
    const onPick = vi.fn()
    render(<TerminalModeMenu mode="full" live={false} mainFolder withFull label="work" onPick={onPick} />)
    expect(screen.getByTestId('terminal-mode')).toHaveTextContent('work')
    fireEvent.click(screen.getByTestId('terminal-mode'))
    const items = within(screen.getByRole('menu', { name: L.permissionMode })).getAllByRole('menuitemradio')
    expect(items.map((i) => i.textContent)).toEqual(['Read', 'Plan', 'Edit', 'Full'])
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Full' }))
    expect(onPick).toHaveBeenCalledWith('full', false)
  })
})

describe('in the Terminal pane', () => {
  it('the empty state lists every brain and opens the pick, Full by default; Full in the main folder asks once', async () => {
    const be = start()
    const empty = await screen.findByTestId('empty-brains')
    await waitFor(() => expect(within(empty).getAllByRole('radio')).toHaveLength(6))
    be.api.openTerminal.mockRejectedValueOnce({ kind: 'conflict', message: FULL_MAIN_FOLDER_CONFLICT })
    fireEvent.click(within(empty).getByTestId('brain-claude'))
    fireEvent.click(within(empty).getByTestId('brain-go'))
    const ask = await screen.findByTestId('new-terminal-main-folder')
    expect(ask).toHaveTextContent(PHRASE.fullMainFolderWarning)
    expect(be.api.openTerminal).toHaveBeenLastCalledWith(P, 'claude', {}, expect.any(Number), expect.any(Number), false, expect.any(Function), { profile: 'full', model: '' })
    fireEvent.click(within(ask).getByTestId('new-terminal-confirm'))
    await waitFor(() => expect(be.api.openTerminal).toHaveBeenLastCalledWith(P, 'claude', {}, expect.any(Number), expect.any(Number), false, expect.any(Function), { profile: 'full', model: '', confirm: true }))
  })

  it('«+ New terminal» holds the same picker', async () => {
    const be = start([term('T-SHELL', 'shell')])
    fireEvent.click(await screen.findByTestId('new-terminal'))
    const dialog = await screen.findByRole('dialog', { name: BRAIN.brain })
    await waitFor(() => expect(within(dialog).getByTestId('brain-picker')).toBeInTheDocument())
    fireEvent.click(within(dialog).getByTestId('brain-gemini'))
    fireEvent.click(within(dialog).getByTestId('brain-go'))
    await waitFor(() => expect(be.api.openTerminal).toHaveBeenLastCalledWith(P, 'gemini', {}, expect.any(Number), expect.any(Number), false, expect.any(Function), { profile: 'default', model: '' }))
  })

  it('the header’s brain button switches brain, profile or model through the backend', async () => {
    const be = start([term('T-CL', 'claude', { permissionMode: 'full', brainModel: 'opus' })])
    const button = await screen.findByTestId('terminal-brain')
    expect(button).toHaveTextContent('Claude Code · opus')
    fireEvent.click(button)
    const dialog = screen.getByRole('dialog', { name: BRAIN.brain })
    expect((within(dialog).getByTestId('brain-profile') as HTMLSelectElement).value).toBe('full')
    expect((within(dialog).getByTestId('brain-model') as HTMLSelectElement).value).toBe('opus')
    expect(within(dialog).getByTestId('terminal-brain-note')).toHaveTextContent(BRAIN.restartNotice)
    fireEvent.click(within(dialog).getByTestId('brain-codex'))
    fireEvent.change(within(dialog).getByTestId('brain-profile'), { target: { value: 'user:fast' } })
    fireEvent.click(within(dialog).getByTestId('brain-go'))
    await waitFor(() => expect(be.api.switchTerminal).toHaveBeenCalledWith(P, 'T-CL', 'codex', { profile: 'user:fast', model: '', confirm: false }, expect.any(Number), expect.any(Number), expect.any(Function)))
  })

  it('a switch to Full refused in the main folder asks the area’s confirmation and repeats it', async () => {
    const be = start([term('T-SH', 'shell')])
    be.api.switchTerminal.mockRejectedValueOnce({ kind: 'conflict', message: FULL_MAIN_FOLDER_CONFLICT })
    fireEvent.click(await screen.findByTestId('terminal-brain'))
    const dialog = screen.getByRole('dialog', { name: BRAIN.brain })
    fireEvent.click(within(dialog).getByTestId('brain-claude'))
    fireEvent.click(within(dialog).getByTestId('brain-go'))
    const bar = await screen.findByTestId('terminal-mode-main-confirm')
    expect(bar).toHaveTextContent(PHRASE.fullMainFolderWarning)
    fireEvent.click(within(bar).getByRole('button', { name: L.confirm }))
    await waitFor(() => expect(be.api.switchTerminal).toHaveBeenLastCalledWith(P, 'T-SH', 'claude', { profile: 'full', model: '', confirm: true }, expect.any(Number), expect.any(Number), expect.any(Function)))
  })

  it('a chat’s terminal says the switch makes it leave the chat', async () => {
    start([term('T-CHAT', 'claude', { permissionMode: 'plan', chatID: 'C1', claudeSessionID: 'abc' })])
    fireEvent.click(await screen.findByTestId('terminal-brain'))
    expect(screen.getByTestId('terminal-brain-note')).toHaveTextContent(BRAIN.leavesChat)
  })
})
