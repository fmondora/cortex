// T23b: talking to Cortex, with the fake in-memory backend (Rust's side is tested in
// `src-tauri/tests/t23b_cortex.rs`): `@cortex` routing (first word only), the composer's chip, the Cortex
// chat in sidebar 1 and its restore, the «Cortex» marks in the transcript, the action line and the toast
// with Undo, the create confirmation, `cortex-open` and its Undo, «Cortex may act here», and the templates
// moved to one source (the UI's notes stay byte-identical).
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Shell } from '../App'
import type { AppEvents } from '../ipc/client'
import type { ChatEvent, Conversation, CortexAction, Message } from '../ipc/types'
import { CORTEX_OWNER, CORTEX_PLACE, actionIdOf, isCortexMessage, withoutMention } from '../chat/cortexRoute'
import { cortexChip } from '../chat/Composer'
import { flushChatEvents, useChats } from '../state/chats'
import { TOAST_MS, useCortex } from '../state/cortex'
import { useFiles } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { NOTE_TEMPLATES } from '../themes/templates'
import { toastText } from '../shell/Toast'
import { L, P as PHRASES } from '../ui/labels'
import { conversation, emptyState, fakeBackend, makeBoot, resetStore, THREE } from './helpers'

const P = THREE[0].id
const AREA = THREE[0].name
const FILES: Record<string, string> = { 'kpi-acqua.md': '# KPI acqua\n\nWater.\n', 'c.md': '# Gamma\n' }

const msg = (id: string, role: Message['role'], text: string, extra: Partial<Message> = {}): Message => ({ id, role, text, date: '2026-12-08T10:00:00Z', status: 'complete', ...extra })
const pinTool = (id: string, actionId: string, text = `Pinned kpi-acqua in ${AREA}.`): Message =>
  msg(id, 'tool', '', { tool: { id: `t-${id}`, name: 'mcp__cortex__cortex_pin_note', summary: 'cortex_pin_note', resultPreview: JSON.stringify({ actionId, done: text }) }, via: 'cortex' })
const action = (id: string, chatId: string, extra: Partial<CortexAction> = {}): CortexAction => ({
  id,
  chatId,
  tool: 'cortex_pin_note',
  at: '2026-12-08T10:00:00.000Z',
  state: 'done',
  text: `Pinned kpi-acqua in ${AREA}.`,
  undoable: true,
  projectId: P,
  path: 'kpi-acqua.md',
  ...extra,
})

function start(chats: Conversation[], location: { kind: string; id?: string } = { kind: 'project', id: P }, opts: { pane?: string } = {}) {
  const boot = makeBoot({ state: { ...emptyState(), location: location as never, projects: { [P]: { pane: opts.pane ?? 'chat', sidebarTab: 'chat' } } } })
  const be = fakeBackend(boot, chats, [], [], [], FILES)
  let events: AppEvents | null = null
  be.api.subscribe.mockImplementation((async (h: AppEvents) => {
    events = h
    return () => undefined
  }) as unknown as () => Promise<() => undefined>)
  act(() => useApp.getState().init(boot, be.api))
  act(() => useFiles.getState().setApi(be.api))
  render(<Shell />)
  return { be, events: () => events! }
}

const box = () => screen.getByRole('textbox', { name: 'Message' }) as HTMLTextAreaElement

function emit(be: ReturnType<typeof fakeBackend>, chatId: string, ...events: ChatEvent[]) {
  const ch = be.channels.get(chatId)!
  act(() => {
    for (const e of events) ch(e)
    flushChatEvents()
  })
}

beforeEach(() => resetStore())
afterEach(() => {
  vi.useRealTimers()
  vi.restoreAllMocks()
})

describe('T23b: routing of @cortex', () => {
  it('only the first word routes: email@cortex.it and a mid-text @cortex do not', () => {
    for (const t of ['@cortex pin kpi-acqua', '  @Cortex pin it', '@CORTEX: open Water', '@cortex, pin it', '@cortex\npin it']) expect(isCortexMessage(t), t).toBe(true)
    for (const t of ['email@cortex.it pin', 'pin it @cortex', 'ask @cortex later', '@cortexx pin', '@cortex.pin', 'cortex pin', '']) expect(isCortexMessage(t), t).toBe(false)
    expect(withoutMention('@cortex:  pinna kpi-acqua ')).toBe('pinna kpi-acqua')
    expect(withoutMention('ciao @cortex')).toBe('ciao @cortex')
  })

  it('an @cortex message in an area chat is marked Cortex and does not title the chat; others go to the agent', async () => {
    const { be } = start([conversation('C1', P)])
    await screen.findByRole('textbox', { name: 'Message' })
    await act(() => useChats.getState().send(P, 'C1', '@cortex pinna kpi-acqua'))
    const sent = useChats.getState().convs.C1.messages.at(-1)!
    expect(sent.via).toBe('cortex')
    expect(useChats.getState().convs.C1.title).toBe('Nuova conversazione')
    expect(useChats.getState().turns.C1?.cortex).toBe(true)
    // The reply of the turn is Cortex's too, already while it streams.
    emit(be, 'C1', { type: 'turnStarted', turnId: 'T1', userMessageId: 'U-1', readOnlyBecauseLocked: false, lockOwner: null } as ChatEvent, { type: 'textDelta', messageId: 'A1', text: 'Fatto.', replace: false } as ChatEvent)
    expect(useChats.getState().convs.C1.messages.find((m) => m.id === 'A1')?.via).toBe('cortex')
    emit(be, 'C1', { type: 'finished', status: 'complete' } as ChatEvent)
    await waitFor(() => expect(useChats.getState().turns.C1).toBeUndefined())
    for (const t of ['email@cortex.it scrivi', 'scrivi a @cortex']) {
      await act(() => useChats.getState().send(P, 'C1', t))
      const m = useChats.getState().convs.C1.messages.find((x) => x.text === t)!
      expect(m.via, t).toBeUndefined()
      expect(useChats.getState().turns.C1?.cortex).toBeUndefined()
      emit(be, 'C1', { type: 'finished', status: 'complete' } as ChatEvent)
      await waitFor(() => expect(useChats.getState().turns.C1).toBeUndefined())
    }
  })

  it('an Ask chat and the Cortex chat do not route (and a bare @cortex sends nothing)', async () => {
    const ask = conversation('K1', P, [], { kind: 'ask' })
    const home = conversation('H1', CORTEX_OWNER)
    const { be } = start([conversation('C1', P), ask, home])
    await screen.findByRole('textbox', { name: 'Message' })
    await act(() => useChats.getState().openChat(P, 'K1'))
    await act(() => useChats.getState().send(P, 'K1', '@cortex pin it'))
    expect(useChats.getState().convs.K1.messages.at(-1)!.via).toBeUndefined()
    await act(() => useChats.getState().openChat(CORTEX_PLACE, 'H1'))
    await act(() => useChats.getState().send(CORTEX_PLACE, 'H1', '@cortex pin it'))
    expect(useChats.getState().convs.H1.messages.at(-1)!.via).toBeUndefined()
    expect(await act(() => useChats.getState().send(P, 'C1', '@cortex   '))).toBe(false)
    expect(be.api.sendMessage).not.toHaveBeenCalledWith(P, 'C1', expect.anything(), expect.anything())
  })
})

describe('T23b: the composer chip', () => {
  it('shows «Cortex» as soon as the text starts with @cortex; Backspace at the start removes it', async () => {
    const { be } = start([conversation('C1', P)])
    await screen.findByRole('textbox', { name: 'Message' })
    expect(cortexChip('@cortex pin')).toBe('@cortex ')
    expect(cortexChip('@cortex')).toBeNull()
    fireEvent.change(box(), { target: { value: '@cortex ' } })
    const chip = await screen.findByTestId('cortex-chip')
    expect(chip).toHaveTextContent(L.cortex)
    expect(box().value).toBe('')
    fireEvent.change(box(), { target: { value: 'pinna kpi-acqua' } })
    expect(useChats.getState().drafts.C1).toBe('@cortex pinna kpi-acqua')
    expect(box().value).toBe('pinna kpi-acqua')
    // Backspace with the caret after the chip: the chip goes, the text stays.
    box().setSelectionRange(0, 0)
    fireEvent.keyDown(box(), { key: 'Backspace' })
    expect(screen.queryByTestId('cortex-chip')).toBeNull()
    expect(box().value).toBe('pinna kpi-acqua')
    expect(useChats.getState().drafts.C1).toBe('pinna kpi-acqua')
    // Back with the chip: Return sends the whole text, to Cortex.
    fireEvent.change(box(), { target: { value: '@cortex pinna kpi-acqua' } })
    expect(screen.getByTestId('cortex-chip')).toBeInTheDocument()
    fireEvent.keyDown(box(), { key: 'Enter' })
    await waitFor(() => expect(be.api.sendMessage).toHaveBeenCalledWith(P, 'C1', '@cortex pinna kpi-acqua', expect.any(Function)))
  })

  it('no chip for email@cortex.it, nor a click-free mid-text mention; the chip button removes it too', async () => {
    start([conversation('C1', P)])
    await screen.findByRole('textbox', { name: 'Message' })
    fireEvent.change(box(), { target: { value: 'email@cortex.it ' } })
    expect(screen.queryByTestId('cortex-chip')).toBeNull()
    fireEvent.change(box(), { target: { value: 'ask @cortex ' } })
    expect(screen.queryByTestId('cortex-chip')).toBeNull()
    fireEvent.change(box(), { target: { value: '@Cortex: open Water' } })
    fireEvent.click(screen.getByRole('button', { name: L.removeCortex }))
    expect(screen.queryByTestId('cortex-chip')).toBeNull()
    expect(box().value).toBe('open Water')
  })
})

describe('T23b: the Cortex chat in sidebar 1', () => {
  it('a «Cortex» entry above the areas opens the Cortex chat: no mode, no folder, its own intro', async () => {
    const { be } = start([conversation('C1', P)])
    await screen.findByRole('textbox', { name: 'Message' })
    const rail = screen.getByRole('complementary', { name: L.navigation })
    const entry = within(rail).getByTestId('cortex-entry')
    const firstArea = within(rail).getAllByTestId('project-tile')[0]
    expect(entry.compareDocumentPosition(firstArea) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
    fireEvent.click(entry)
    const region = await screen.findByRole('region', { name: L.cortexChat })
    expect(within(region).getByText(PHRASES.cortexIntro)).toBeInTheDocument()
    await waitFor(() => expect(be.api.listChats).toHaveBeenCalledWith(CORTEX_PLACE))
    fireEvent.click(within(region).getByRole('button', { name: L.newChat }))
    await waitFor(() => expect(be.api.createChat).toHaveBeenCalledWith(CORTEX_PLACE))
    await within(region).findByRole('textbox', { name: 'Message' })
    expect(within(region).getByTestId('cortex-chat-footer')).toHaveTextContent(PHRASES.cortexFooter)
    expect(within(region).queryByTestId('cortex-chip')).toBeNull()
    expect(within(region).getByRole('textbox', { name: 'Message' })).toHaveAttribute('placeholder', PHRASES.cortexPlaceholder)
    // Sidebar 2 lists the Cortex chat's conversations.
    expect(screen.getByTestId('cortex-chats')).toBeInTheDocument()
  })

  it('restore: the last Cortex conversation opens again (its files carry Cortex’s id); the selection is not saved', async () => {
    const home = conversation('H1', CORTEX_OWNER, [msg('u1', 'user', 'pin kpi-acqua'), msg('a1', 'assistant', 'Pinned it.')], { updatedAt: '2026-12-08T09:00:00Z' })
    const { be } = start([conversation('C1', P), home])
    await screen.findByRole('textbox', { name: 'Message' })
    fireEvent.click(screen.getByTestId('cortex-entry'))
    const region = await screen.findByRole('region', { name: L.cortexChat })
    expect(await within(region).findByText('Pinned it.')).toBeInTheDocument()
    expect(useChats.getState().current[CORTEX_PLACE]).toBe('H1')
    // A turn's end rereads the chat under its place, not under Cortex's id.
    await act(() => useChats.getState().send(CORTEX_PLACE, 'H1', 'and c.md'))
    emit(be, 'H1', { type: 'finished', status: 'complete' } as ChatEvent)
    await waitFor(() => expect(be.api.loadChat).toHaveBeenLastCalledWith(CORTEX_PLACE, 'H1'))
    await new Promise((r) => setTimeout(r, 30))
    const locations = be.api.updateState.mock.calls.map((c) => (c[0] as { location?: { kind: string } }).location?.kind).filter(Boolean)
    expect(locations).not.toContain('cortex')
  })
})

describe('T23b: the transcript', () => {
  it('marks the @cortex exchange «Cortex»; the action line has Undo, then Undone', async () => {
    const conv = conversation('C1', P, [
      msg('u0', 'user', 'normal question'),
      msg('a0', 'assistant', 'normal answer'),
      msg('u1', 'user', '@cortex pinna kpi-acqua', { via: 'cortex' }),
      pinTool('t1', 'ACT-1'),
      msg('a1', 'assistant', 'Fatto: ho fissato kpi-acqua.', { via: 'cortex' }),
    ])
    const { be } = start([conv])
    be.cortex.actions.set('ACT-1', action('ACT-1', 'C1'))
    await screen.findByText('Fatto: ho fissato kpi-acqua.')
    const user = screen.getByText('@cortex pinna kpi-acqua').closest('[data-role="user"]') as HTMLElement
    expect(within(user).getByTestId('cortex-mark')).toHaveTextContent(L.cortex)
    const reply = screen.getByText('Fatto: ho fissato kpi-acqua.').closest('[data-role="assistant"]') as HTMLElement
    expect(within(reply).getByTestId('cortex-mark')).toBeInTheDocument()
    for (const t of ['normal question', 'normal answer']) {
      const row = screen.getByText(t, { selector: '[data-role] *' }).closest('[data-role]') as HTMLElement
      expect(within(row).queryByTestId('cortex-mark'), t).toBeNull()
    }
    const line = screen.getByTestId('cortex-action')
    expect(line).toHaveTextContent(`Pinned kpi-acqua in ${AREA}.`)
    await waitFor(() => expect(be.api.cortexActions).toHaveBeenCalledWith('C1'))
    fireEvent.click(await within(line).findByRole('button', { name: L.undo }))
    await waitFor(() => expect(be.api.cortexUndo).toHaveBeenCalledWith('ACT-1'))
    await waitFor(() => expect(screen.getByTestId('cortex-action')).toHaveAttribute('data-state', 'undone'))
    expect(within(screen.getByTestId('cortex-action')).getByText(L.undone)).toBeInTheDocument()
    expect(within(screen.getByTestId('cortex-action')).queryByRole('button', { name: L.undo })).toBeNull()
  })

  it('an Undo refused shows its reason on the line', async () => {
    const { be } = start([conversation('C1', P, [pinTool('t1', 'ACT-9')])])
    be.cortex.actions.set('ACT-9', action('ACT-9', 'C1', { tool: 'cortex_create_note', text: 'Created Plan.md in alfa.' }))
    be.api.cortexUndo.mockRejectedValueOnce({ kind: 'conflict', message: 'Plan.md changed since Cortex created it: Undo would lose those edits, so the note stays.' })
    const line = await screen.findByTestId('cortex-action')
    fireEvent.click(await within(line).findByRole('button', { name: L.undo }))
    expect(await within(line).findByRole('alert')).toHaveTextContent('Undo would lose those edits')
  })

  it('only action tools with an action id become lines (search and read stay tool rows)', () => {
    expect(actionIdOf({ name: 'mcp__cortex__cortex_pin_note', resultPreview: '{"actionId":"X","done":"Pinned."}' })).toBe('X')
    expect(actionIdOf({ name: 'mcp__cortex__cortex_pin_note', resultPreview: '{"ambiguous":[{"path":"a/budget.md"}]}' })).toBeNull()
    expect(actionIdOf({ name: 'mcp__cortex__cortex_search', resultPreview: '{"actionId":"X"}' })).toBeNull()
  })
})

describe('T23b: toast + Undo', () => {
  it('a new action shows «Pinned kpi-acqua · Undo» bottom right; Undo undoes it and the toast goes', async () => {
    const { be, events } = start([conversation('C1', P)])
    await screen.findByRole('textbox', { name: 'Message' })
    be.cortex.actions.set('ACT-1', action('ACT-1', 'C1'))
    act(() => events().cortexAction!(action('ACT-1', 'C1')))
    const toast = await screen.findByTestId('toast')
    expect(toast).toHaveAttribute('role', 'status')
    expect(within(toast).getByText('Pinned kpi-acqua')).toBeInTheDocument()
    const undo = within(toast).getByRole('button', { name: L.undo })
    // Keyboard reachable: a real button in the tab order.
    undo.focus()
    expect(document.activeElement).toBe(undo)
    fireEvent.click(undo)
    await waitFor(() => expect(be.api.cortexUndo).toHaveBeenCalledWith('ACT-1'))
    expect(screen.queryByTestId('toast')).toBeNull()
    // Its undo event does not bring a toast back.
    act(() => events().cortexAction!({ ...action('ACT-1', 'C1'), state: 'undone', undoable: false }))
    expect(screen.queryByTestId('toast')).toBeNull()
  })

  it('one at a time, Escape closes it, and it goes by itself after 6 s', async () => {
    const { events } = start([conversation('C1', P)])
    await screen.findByRole('textbox', { name: 'Message' })
    act(() => events().cortexAction!(action('A1', 'C1')))
    act(() => events().cortexAction!(action('A2', 'C1', { text: 'Unpinned c.md in alfa.', path: 'c.md' })))
    expect(screen.getAllByTestId('toast')).toHaveLength(1)
    expect(screen.getByTestId('toast')).toHaveTextContent('Unpinned c.md')
    fireEvent.keyDown(within(screen.getByTestId('toast')).getByRole('button', { name: L.undo }), { key: 'Escape' })
    expect(screen.queryByTestId('toast')).toBeNull()
    vi.useFakeTimers()
    act(() => useCortex.getState().onAction(action('A3', 'C1')))
    expect(useCortex.getState().toast).toBe('A3')
    act(() => vi.advanceTimersByTime(TOAST_MS - 1))
    expect(useCortex.getState().toast).toBe('A3')
    act(() => vi.advanceTimersByTime(1))
    expect(useCortex.getState().toast).toBeNull()
  })

  it('toast text drops the area only when it is the action’s own area', () => {
    expect(toastText(action('A', 'C'), AREA)).toBe('Pinned kpi-acqua')
    expect(toastText(action('A', 'C'), 'other')).toBe(`Pinned kpi-acqua in ${AREA}`)
  })
})

describe('T23b: the create confirmation', () => {
  it('«Create “Title” in folder/ from <template>?» · Create writes, Cancel writes nothing', async () => {
    const created = msg('t2', 'tool', '', { tool: { id: 'tt2', name: 'mcp__cortex__cortex_create_note', summary: 'cortex_create_note', resultPreview: '{"actionId":"ACT-2","pending":"Create “Plan” in notes/ from Airy note?"}' }, via: 'cortex' })
    const other = msg('t3', 'tool', '', { tool: { id: 'tt3', name: 'mcp__cortex__cortex_create_note', summary: 'cortex_create_note', resultPreview: '{"actionId":"ACT-3","pending":"Create “Draft” in alfa from no template?"}' }, via: 'cortex' })
    const { be, events } = start([conversation('C1', P, [created, msg('a', 'assistant', 'Confirm?', { via: 'cortex' }), other])])
    const pending = (id: string, text: string) => action(id, 'C1', { tool: 'cortex_create_note', state: 'pending', undoable: false, text })
    be.cortex.actions.set('ACT-2', pending('ACT-2', 'Create “Plan” in notes/ from Airy note?'))
    be.cortex.actions.set('ACT-3', pending('ACT-3', 'Create “Draft” in alfa from no template?'))
    await waitFor(() => expect(screen.getAllByTestId('cortex-action')).toHaveLength(2))
    const [first, second] = screen.getAllByTestId('cortex-action')
    expect(first).toHaveTextContent('Create “Plan” in notes/ from Airy note?')
    // Pending: no toast, no Undo, only Create · Cancel.
    expect(screen.queryByTestId('toast')).toBeNull()
    await within(first).findByRole('button', { name: L.create })
    expect(within(first).queryByRole('button', { name: L.undo })).toBeNull()
    fireEvent.click(within(first).getByRole('button', { name: L.create }))
    await waitFor(() => expect(be.api.cortexConfirm).toHaveBeenCalledWith('ACT-2', true))
    await waitFor(() => expect(first).toHaveAttribute('data-state', 'done'))
    expect(within(first).getByRole('button', { name: L.undo })).toBeInTheDocument()
    expect(await screen.findByTestId('toast')).toHaveTextContent('Created “Plan”')
    fireEvent.click(within(second).getByRole('button', { name: L.cancel }))
    await waitFor(() => expect(be.api.cortexConfirm).toHaveBeenCalledWith('ACT-3', false))
    await waitFor(() => expect(second).toHaveAttribute('data-state', 'cancelled'))
    expect(within(second).getByText(L.cancelled)).toBeInTheDocument()
    expect(within(second).queryByRole('button')).toBeNull()
    void events
  })
})

describe('T23b: cortex-open and «Cortex may act here»', () => {
  it('opens a note with the quick switcher’s code; Undo goes back to where you were', async () => {
    const { be, events } = start([conversation('C1', P)], { kind: 'running' })
    await screen.findByRole('heading', { name: L.running })
    const open = { actionId: 'ACT-5', target: 'note' as const, projectId: P, path: 'kpi-acqua.md' }
    act(() => events().cortexOpen!(open))
    expect(useApp.getState().selection).toEqual({ kind: 'project', id: P })
    expect(useWork.getState().pane[P]).toBe('files')
    await waitFor(() => expect(useFiles.getState().open[P]).toBe('kpi-acqua.md'))
    be.cortex.actions.set('ACT-5', action('ACT-5', 'C1', { tool: 'cortex_open', text: 'Opened kpi-acqua.md in alfa.', open }))
    await act(() => useCortex.getState().undo('ACT-5'))
    expect(be.api.cortexUndo).toHaveBeenCalledWith('ACT-5')
    expect(useApp.getState().selection).toEqual({ kind: 'running' })
  })

  it('an open from an earlier launch offers no Undo (where you were is not saved)', async () => {
    const tool = msg('t9', 'tool', '', { tool: { id: 'tt9', name: 'mcp__cortex__cortex_open', summary: 'cortex_open', resultPreview: '{"actionId":"ACT-9","done":"Opened kpi-acqua in alfa."}' }, via: 'cortex' })
    const { be } = start([conversation('C1', P, [tool])])
    const open = { actionId: 'ACT-9', target: 'note' as const, projectId: P, path: 'kpi-acqua.md' }
    be.cortex.actions.set('ACT-9', action('ACT-9', 'C1', { tool: 'cortex_open', text: 'Opened kpi-acqua in alfa', open }))
    const line = await screen.findByTestId('cortex-action')
    await waitFor(() => expect(be.api.cortexActions).toHaveBeenCalledWith('C1'))
    await waitFor(() => expect(useCortex.getState().actions['ACT-9']).toBeDefined())
    expect(within(line).queryByRole('button', { name: L.undo })).toBeNull()
    await act(() => useCortex.getState().undo('ACT-9'))
    expect(be.api.cortexUndo).not.toHaveBeenCalled()
  })

  it('the area menu toggles «Cortex may act here» (on by default)', async () => {
    const { be } = start([conversation('C1', P)])
    await screen.findByRole('textbox', { name: 'Message' })
    const tile = screen.getAllByTestId('project-tile')[0]
    fireEvent.contextMenu(tile.parentElement!)
    const item = screen.getByTestId('cortex-may-act')
    expect(item).toHaveAttribute('aria-checked', 'true')
    expect(item).toHaveTextContent(L.cortexMayAct)
    fireEvent.click(item)
    await waitFor(() => expect(be.api.setCortexAllowed).toHaveBeenCalledWith(P, false))
    await waitFor(() => expect(useCortex.getState().off).toEqual([P]))
    fireEvent.contextMenu(tile.parentElement!)
    expect(screen.getByTestId('cortex-may-act')).toHaveAttribute('aria-checked', 'false')
  })
})

describe('T23b: templates from one source', () => {
  // The bodies as `themes/templates.ts` wrote them before T23b (template literals).
  const OLD: Record<string, (space: string, today: string) => string> = {
    ariosa: (space, today) => `# Title\n\nOne line to say what it is about, then the rest.\n\n## Notes\n\n- \n\n> ${space} · ${today}\n`,
    'ts-copertina': (space, today) =>
      `# The title states the conclusion\n\n**In one sentence**: the point goes at the top, the title says what was found.\n\n## What we know\n\n- **The first point in bold**: why it matters.\n- **A limit stated in the same sentence**: where it does not hold.\n\n## Next steps\n\n1. \n\nSource: ${space}, ${today}.\n`,
    'ss-carta': (space, today) =>
      `# A page\n\nThe text starts here, left-aligned and never justified. One column only, no more than sixty-two characters per line.\n\n## Section\n\n> A quotation, if needed.\n\n${space}, ${today}\n`,
  }

  it('the UI’s notes from templates are byte-identical to before', () => {
    expect(NOTE_TEMPLATES.map((t) => t.id)).toEqual(['ariosa', 'ts-copertina', 'ss-carta'])
    expect(NOTE_TEMPLATES.map((t) => [t.name, t.title, t.look])).toEqual([
      ['Airy note', 'Note', 'cortex'],
      [`${PHRASES.areaNote} · cover`, PHRASES.areaNote, 'teamsystem'],
      ['Page on letterhead', 'Page', 'sacredspace'],
    ])
    for (const t of NOTE_TEMPLATES)
      for (const [space, today] of [
        ['alfa', '8 December 2026'],
        ['Acqua & Co. $1 {{today}}', '1 January 2027'],
        ['', ''],
      ])
        expect(t.body(space, today), `${t.id} / ${space}`).toBe(OLD[t.id](space, today))
  })
})
