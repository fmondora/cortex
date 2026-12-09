// Criteria 10–12 of the T1 spec and the rest of the chat pane, with the fake in-memory backend.
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import { MAX_HEIGHT_RATIO } from '../chat/Composer'
import { isAtBottom } from '../chat/MessageList'
import { confirmText, toItems } from '../chat/Messages'
import type { ChatEvent, Conversation } from '../ipc/types'
import { applyEvent, AUTO_ARCHIVE_DAYS, flushChatEvents, splitChats, titleFrom, useChats } from '../state/chats'
import { useApp } from '../state/store'
import { conversation, fakeBackend, makeBoot, msg, resetStore, summaryOf, THREE } from './helpers'

const P = THREE[0].id

async function start(chats: Conversation[] = [conversation('C1', P)], boot = makeBoot(), before?: (be: ReturnType<typeof fakeBackend>) => void) {
  const be = fakeBackend(boot, chats)
  before?.(be)
  act(() => useApp.getState().init(boot, be.api))
  render(<Shell />)
  if (chats.length) await screen.findByRole('textbox', { name: 'Message' })
  return be
}

function emit(be: ReturnType<typeof fakeBackend>, chatId: string, ...events: ChatEvent[]) {
  const ch = be.channels.get(chatId)!
  act(() => {
    for (const e of events) ch(e)
    flushChatEvents()
  })
}

const box = () => screen.getByRole('textbox', { name: 'Message' }) as HTMLTextAreaElement

beforeEach(() => resetStore())

describe('10. compositore', () => {
  it('Enter sends and the message shows at once; ⇧Enter adds a newline', async () => {
    const be = await start()
    fireEvent.change(box(), { target: { value: 'prima riga' } })
    fireEvent.keyDown(box(), { key: 'Enter', shiftKey: true })
    expect(be.api.sendMessage).not.toHaveBeenCalled()
    fireEvent.keyDown(box(), { key: 'Enter' })
    // At once: before any event from the process.
    expect(screen.getByText('prima riga', { selector: '[data-role="user"] *' })).toBeInTheDocument()
    expect(box().value).toBe('')
    await waitFor(() => expect(be.api.sendMessage).toHaveBeenCalledWith(P, 'C1', 'prima riga', expect.any(Function)))
    expect(screen.getByRole('button', { name: 'Stop' })).toBeEnabled()
  })

  it('during IME composition Enter does not send', async () => {
    const be = await start()
    fireEvent.change(box(), { target: { value: 'にほ' } })
    fireEvent.compositionStart(box())
    fireEvent.keyDown(box(), { key: 'Enter' })
    fireEvent.keyDown(box(), { key: 'Enter', keyCode: 229 })
    expect(be.api.sendMessage).not.toHaveBeenCalled()
    fireEvent.compositionEnd(box())
    fireEvent.keyDown(box(), { key: 'Enter', keyCode: 229 })
    expect(be.api.sendMessage).not.toHaveBeenCalled()
    fireEvent.keyDown(box(), { key: 'Enter' })
    await waitFor(() => expect(be.api.sendMessage).toHaveBeenCalledTimes(1))
  })

  it('grows with the text up to 40% of the window', async () => {
    await start()
    let h = 60
    Object.defineProperty(box(), 'scrollHeight', { configurable: true, get: () => h })
    fireEvent.change(box(), { target: { value: 'a\nb\nc' } })
    expect(box().style.height).toBe('60px')
    h = 5000
    fireEvent.change(box(), { target: { value: 'a\nb\nc\nd' } })
    expect(box().style.height).toBe(`${Math.round(window.innerHeight * MAX_HEIGHT_RATIO)}px`)
    expect(box().style.overflowY).toBe('auto')
  })

  it('no empty send; Stop stops the turn', async () => {
    const be = await start()
    fireEvent.keyDown(box(), { key: 'Enter' })
    expect(be.api.sendMessage).not.toHaveBeenCalled()
    fireEvent.change(box(), { target: { value: 'vai' } })
    fireEvent.keyDown(box(), { key: 'Enter' })
    await waitFor(() => expect(be.api.sendMessage).toHaveBeenCalled())
    fireEvent.click(screen.getByRole('button', { name: 'Stop' }))
    expect(be.api.stopTurn).toHaveBeenCalledWith('C1')
  })

  it('if Rust refuses the send the text goes back to the composer and the error is readable', async () => {
    const be = await start()
    be.api.sendMessage.mockRejectedValueOnce({ kind: 'readOnly', message: "Sola lettura: l'app Cortex Swift è aperta su questi dati." })
    fireEvent.change(box(), { target: { value: 'posso?' } })
    fireEvent.keyDown(box(), { key: 'Enter' })
    expect(await screen.findByRole('alert')).toHaveTextContent('app Cortex Swift')
    expect(box().value).toBe('posso?')
    expect(screen.queryByText('posso?', { selector: '[data-role="user"] *' })).toBeNull()
  })

  it('read-only: you can read but not send, and it says so', async () => {
    await start([conversation('C1', P, [msg('U1', 'user', 'vecchia domanda'), msg('A1', 'assistant', 'vecchia risposta')])], makeBoot({ dataDir: { path: '/tmp/x', isolated: false, writable: false, readonlyReason: { kind: 'swiftAppRunning' } } }))
    expect(screen.getByText('vecchia risposta')).toBeInTheDocument()
    expect(box()).toBeDisabled()
    expect(box().placeholder).toMatch(/Read-only/)
    expect(screen.getByRole('button', { name: 'New chat' })).toBeDisabled()
  })
})

describe('streaming', () => {
  it('deltas are queued and applied per frame, in the right answer', async () => {
    const be = await start()
    fireEvent.change(box(), { target: { value: 'hello' } })
    fireEvent.keyDown(box(), { key: 'Enter' })
    await waitFor(() => expect(be.channels.get('C1')).toBeDefined())
    const ch = be.channels.get('C1')!
    act(() => {
      ch({ type: 'turnStarted', turnId: 'T', chatId: 'C1', readOnlyBecauseLocked: false, lockOwner: null, userMessageId: 'U-real' })
      ch({ type: 'textDelta', messageId: 'A', text: 'Ciao ', replace: false })
      ch({ type: 'textDelta', messageId: 'A', text: 'a te', replace: false })
    })
    // Not applied yet: waiting for the frame.
    expect(screen.queryByText(/Ciao a te/)).toBeNull()
    act(() => flushChatEvents())
    expect(screen.getByText(/Ciao a te/)).toBeInTheDocument()
    expect(useChats.getState().convs.C1.messages.map((m) => m.id)).toEqual(['U-real', 'A'])
  })

  it('«stuck?» with Wait and Stop', async () => {
    const be = await start()
    fireEvent.change(box(), { target: { value: 'ci sei?' } })
    fireEvent.keyDown(box(), { key: 'Enter' })
    await waitFor(() => expect(be.channels.get('C1')).toBeDefined())
    emit(be, 'C1', { type: 'stalled', seconds: 120 })
    const bar = screen.getByTestId('stalled')
    expect(bar).toHaveTextContent('No answer for 120 s. Stuck?')
    fireEvent.click(within(bar).getByRole('button', { name: 'Wait' }))
    expect(be.api.continueWaiting).toHaveBeenCalledWith('C1')
    expect(screen.queryByTestId('stalled')).toBeNull()
  })

  it('at the end of the turn the chat is reread from disk', async () => {
    const be = await start()
    fireEvent.change(box(), { target: { value: 'hello' } })
    fireEvent.keyDown(box(), { key: 'Enter' })
    await waitFor(() => expect(be.channels.get('C1')).toBeDefined())
    be.db.get('C1')!.messages.push(msg('A', 'assistant', 'risposta salvata'))
    emit(be, 'C1', { type: 'textDelta', messageId: 'A', text: 'risposta', replace: false }, { type: 'finished', status: 'complete' })
    expect(await screen.findByText('risposta salvata')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Send' })).toBeInTheDocument()
  })

  it('lock: the second chat in Edit says who holds the folder', async () => {
    const be = await start([conversation('C1', P, [], { mode: 'edit' })])
    fireEvent.change(box(), { target: { value: 'scrivi' } })
    fireEvent.keyDown(box(), { key: 'Enter' })
    await waitFor(() => expect(be.channels.get('C1')).toBeDefined())
    emit(be, 'C1', { type: 'turnStarted', turnId: 'T', chatId: 'C1', readOnlyBecauseLocked: true, lockOwner: { kind: 'chat', id: 'C0', title: 'Refactoring' }, userMessageId: null })
    expect(screen.getByTestId('lock-owner')).toHaveTextContent('read-only: the folder is busy with the chat “Refactoring”')
    expect(screen.getByTestId('chat-footer')).toHaveTextContent('folder: alfa · Edit')
  })
})

describe('11. scroll', () => {
  function dims(el: HTMLElement, d: { scrollHeight: number; clientHeight: number }) {
    Object.defineProperty(el, 'scrollHeight', { configurable: true, get: () => d.scrollHeight })
    Object.defineProperty(el, 'clientHeight', { configurable: true, get: () => d.clientHeight })
  }

  it('follows the bottom only if you were at the bottom; otherwise «↓ new messages»', async () => {
    const many = Array.from({ length: 30 }, (_, i) => msg(`M${i}`, i % 2 ? 'assistant' : 'user', `messaggio ${i}`))
    const be = await start([conversation('C1', P, many)])
    const sc = screen.getByTestId('message-scroller')
    const d = { scrollHeight: 3000, clientHeight: 500 }
    dims(sc, d)
    // In fondo: segue.
    sc.scrollTop = 2500
    fireEvent.scroll(sc)
    fireEvent.change(box(), { target: { value: 'domanda' } })
    fireEvent.keyDown(box(), { key: 'Enter' })
    await waitFor(() => expect(be.channels.get('C1')).toBeDefined())
    d.scrollHeight = 3200
    emit(be, 'C1', { type: 'textDelta', messageId: 'A', text: 'prima parte', replace: false })
    expect(sc.scrollTop).toBe(3200)
    expect(screen.queryByText('new messages')).toBeNull()
    // Scrolled up to read: it does not move, the button shows.
    sc.scrollTop = 1000
    fireEvent.scroll(sc)
    d.scrollHeight = 3400
    emit(be, 'C1', { type: 'textDelta', messageId: 'A', text: ' seconda parte', replace: false })
    expect(sc.scrollTop).toBe(1000)
    fireEvent.click(screen.getByRole('button', { name: 'new messages' }))
    expect(sc.scrollTop).toBe(3400)
    expect(screen.queryByText('new messages')).toBeNull()
  })

  it('at the bottom with a margin', () => {
    expect(isAtBottom({ scrollHeight: 1000, scrollTop: 460, clientHeight: 500 })).toBe(true)
    expect(isAtBottom({ scrollHeight: 1000, scrollTop: 300, clientHeight: 500 })).toBe(false)
  })

  it('above 200 messages the list is virtualized', async () => {
    const many = Array.from({ length: 400 }, (_, i) => msg(`M${i}`, i % 2 ? 'assistant' : 'user', `messaggio ${i}`))
    await start([conversation('C1', P, many)])
    const sc = screen.getByTestId('message-scroller')
    expect(sc.querySelector('[data-virtual]')).not.toBeNull()
    expect(sc.querySelectorAll('[data-index]').length).toBeLessThan(100)
  })
})

describe('12. tools and denials', () => {
  const tool = (id: string, name: string, summary: string) => msg(id, 'tool', '', { tool: { id, name, summary } })

  it("a turn's tools sit in a closed row that opens", async () => {
    await start([conversation('C1', P, [msg('U', 'user', 'leggi'), tool('T1', 'Read', 'README.md'), tool('T2', 'Glob', '**/*.md'), msg('A', 'assistant', 'Fatto.')])])
    const groups = screen.getAllByTestId('tool-group')
    expect(groups).toHaveLength(1)
    const toggle = within(groups[0]).getByRole('button', { name: /2 tools used/ })
    expect(toggle).toHaveAttribute('aria-expanded', 'false')
    expect(screen.queryByText('README.md')).toBeNull()
    fireEvent.click(toggle)
    expect(screen.getByText('README.md')).toBeInTheDocument()
    expect(screen.getByText('Glob')).toBeInTheDocument()
  })

  it('groups only consecutive tools', () => {
    const items = toItems([tool('a', 'Read', ''), msg('x', 'assistant', 'testo'), tool('b', 'Read', ''), tool('c', 'Grep', '')])
    expect(items.map((i) => (i.kind === 'tools' ? i.tools.length : 'msg'))).toEqual([1, 'msg', 2])
  })

  const denial = (state: 'pending' | 'dismissed' = 'pending') =>
    conversation('C1', P, [
      msg('U', 'user', 'esegui echo ciao'),
      msg('A', 'assistant', 'Non ho potuto.'),
      msg('N', 'system', 'Permessi negati', { permissionNotice: { denials: [{ toolName: 'Bash', toolUseID: 'toolu_9', detail: 'echo ciao', kind: 'denied' }], state, added: [] } }),
    ])

  it('a single box under the right message, with Allow and Not now', async () => {
    const be = await start([denial()])
    const notices = screen.getAllByTestId('permission-notice')
    expect(notices).toHaveLength(1)
    const n = notices[0]
    // Right after that turn's answer.
    expect(n.previousElementSibling).toHaveTextContent('Non ho potuto.')
    expect(n).toHaveTextContent('echo ciao')
    expect(await within(n).findByText('Bash(echo ciao)')).toBeInTheDocument()
    fireEvent.click(within(n).getByRole('button', { name: 'For the area' }))
    // For the project it asks for confirmation, like Swift.
    expect(within(n).getByTestId('notice-confirm')).toHaveTextContent('it will apply to new chats')
    expect(be.api.allowDenied).not.toHaveBeenCalled()
    fireEvent.click(within(n).getByRole('button', { name: 'Confirm' }))
    await waitFor(() => expect(be.api.allowDenied).toHaveBeenCalledWith(P, 'C1', 'N', { kind: 'rule', rule: 'Bash(echo ciao)' }, 'project', false, expect.any(Function)))
  })

  it('Allow for this chat', async () => {
    const be = await start([denial()])
    const n = screen.getByTestId('permission-notice')
    fireEvent.click(await within(n).findByRole('button', { name: 'For this chat' }))
    await waitFor(() => expect(be.api.allowDenied).toHaveBeenCalledWith(P, 'C1', 'N', { kind: 'rule', rule: 'Bash(echo ciao)' }, 'chat', false, expect.any(Function)))
  })

  it("Edit on the main folder asks for confirmation; the project settings say what they load", async () => {
    const be = await start([denial()], makeBoot(), (b) => b.api.noticeSuggestions.mockResolvedValue([{ kind: 'switchToEdit' }] as never))
    const n = screen.getByTestId('permission-notice')
    fireEvent.click(await within(n).findByRole('button', { name: 'For this chat' }))
    expect(within(n).getByTestId('notice-confirm')).toHaveTextContent('main folder')
    fireEvent.click(within(n).getByRole('button', { name: 'Confirm' }))
    await waitFor(() => expect(be.api.allowDenied).toHaveBeenCalledWith(P, 'C1', 'N', { kind: 'editMode' }, 'chat', true, expect.any(Function)))
    expect(confirmText({ kind: 'enableProjectServers', server: 'github' }, 'chat', true)).toMatch(/hooks and permissions/)
    expect(confirmText({ kind: 'enableProjectServers', server: 'github' }, 'chat', true)).toMatch(/environment variables/)
    expect(confirmText({ kind: 'switchToEdit' }, 'chat', false)).toBeNull()
  })

  it('Not now closes the box without relaunching', async () => {
    const be = await start([denial()])
    be.db.get('C1')!.messages[2].permissionNotice!.state = 'dismissed'
    fireEvent.click(within(screen.getByTestId('permission-notice')).getByRole('button', { name: 'Later' }))
    await waitFor(() => expect(be.api.dismissNotice).toHaveBeenCalledWith(P, 'C1', 'N'))
    await waitFor(() => expect(screen.getByTestId('permission-notice')).toHaveAttribute('data-state', 'dismissed'))
    expect(screen.queryByRole('button', { name: 'For this chat' })).toBeNull()
    expect(be.api.allowDenied).not.toHaveBeenCalled()
  })
})

describe('readable errors with an action', () => {
  const failed = (kind: 'sessionNotFound' | 'notAuthenticated', hint: string) =>
    conversation('C1', P, [msg('U', 'user', 'hello'), msg('F', 'system', 'errore', { status: 'error', failure: { lines: ['Claude Code non trova la sessione.'], hint, kind } })])

  it('session gone → Restart with a summary', async () => {
    const be = await start([failed('sessionNotFound', 'Usa «Riparti con un riassunto».')])
    const alert = screen.getByRole('alert')
    expect(alert).toHaveTextContent('Usa «Riparti con un riassunto».')
    fireEvent.click(within(alert).getByRole('button', { name: 'Start over with a summary' }))
    await waitFor(() => expect(be.api.restartWithSummary).toHaveBeenCalledWith(P, 'C1', expect.any(Function)))
  })

  it('login scaduto → Riprova', async () => {
    const be = await start([failed('notAuthenticated', 'Esegui claude /login nel terminale.')])
    fireEvent.click(within(screen.getByRole('alert')).getByRole('button', { name: 'Retry' }))
    await waitFor(() => expect(be.api.retryTurn).toHaveBeenCalled())
  })
})

describe('barra 2 › Chat', () => {
  const day = 24 * 3600 * 1000
  const now = Date.parse('2026-12-05T12:00:00Z')
  const at = (id: string, ago: number, archived = false) => ({ ...summaryOf(conversation(id, P)), updatedAt: new Date(now - ago).toISOString(), archived })

  it('5 recent, the others in Archived (also those idle for 4 days)', () => {
    const list = [at('a', 1000), at('b', 2000), at('c', 3000), at('d', 4000), at('e', 5000), at('f', 6000), at('g', 0, true), at('h', (AUTO_ARCHIVE_DAYS + 1) * day)]
    const { recent, archived } = splitChats(list, now)
    expect(recent.map((c) => c.id)).toEqual(['a', 'b', 'c', 'd', 'e'])
    expect(archived.map((c) => c.id).sort()).toEqual(['f', 'g', 'h'])
    // A chat that is answering stays among the recent ones.
    expect(splitChats(list, now, (id) => id === 'h').recent.map((c) => c.id)).toContain('h')
  })

  it('+ New chat opens an empty chat; the title comes from the first message', async () => {
    const be = await start([])
    fireEvent.click(screen.getAllByRole('button', { name: 'New chat' })[0])
    await screen.findByRole('textbox', { name: 'Message' })
    expect(be.api.createChat).toHaveBeenCalledWith(P)
    fireEvent.change(box(), { target: { value: 'Come funziona il parser?\naltro' } })
    fireEvent.keyDown(box(), { key: 'Enter' })
    expect(screen.getByTestId('chat-title')).toHaveTextContent('Come funziona il parser?')
    expect(titleFrom('x'.repeat(60))).toBe('x'.repeat(50) + '…')
  })

  it("reopens the project's last chat, dot while answering, Rename/Archive/Duplicate menu", async () => {
    // Relative to the real clock: both must stay younger than AUTO_ARCHIVE_DAYS whatever day the suite runs.
    const ago = (ms: number) => new Date(Date.now() - ms).toISOString()
    const older = conversation('OLD', P, [msg('u1', 'user', 'vecchia')], { updatedAt: ago(day) })
    const newer = conversation('NEW', P, [msg('u2', 'user', 'recent')], { updatedAt: ago(3600 * 1000) })
    const be = await start([older, newer])
    expect(screen.getByTestId('chat-title')).toHaveTextContent('recent')
    const rows = await screen.findAllByTestId('chat-row')
    expect(rows).toHaveLength(2)
    fireEvent.change(box(), { target: { value: 'altro' } })
    fireEvent.keyDown(box(), { key: 'Enter' })
    await waitFor(() => expect(screen.getAllByTestId('answering')).toHaveLength(1))
    fireEvent.click(screen.getByRole('button', { name: 'Actions for vecchia' }))
    fireEvent.click(screen.getByRole('menuitem', { name: 'Duplicate' }))
    await waitFor(() => expect(be.api.duplicateChat).toHaveBeenCalledWith(P, 'OLD'))
    fireEvent.click(screen.getByRole('button', { name: 'Actions for vecchia' }))
    fireEvent.click(screen.getByRole('menuitem', { name: 'Archive' }))
    await waitFor(() => expect(be.api.archiveChat).toHaveBeenCalledWith(P, 'OLD'))
    expect(await screen.findByRole('button', { name: /Archived \(1\)/ })).toHaveAttribute('aria-expanded', 'false')
    fireEvent.click(screen.getByRole('button', { name: 'Actions for recent' }))
    fireEvent.click(screen.getByRole('menuitem', { name: 'Rename' }))
    const input = screen.getByRole('textbox', { name: 'Chat title' })
    fireEvent.change(input, { target: { value: 'Titolo nuovo' } })
    fireEvent.keyDown(input, { key: 'Enter' })
    await waitFor(() => expect(be.api.renameChat).toHaveBeenCalledWith(P, 'NEW', 'Titolo nuovo'))
  })
})

describe('projects', () => {
  it('+ adds a project chosen with the system dialog', async () => {
    const be = await start([])
    be.api.pickFolder.mockResolvedValueOnce('/tmp/cortex-test/delta')
    fireEvent.click(screen.getByRole('button', { name: 'Add area' }))
    await waitFor(() => expect(be.api.addProject).toHaveBeenCalledWith('/tmp/cortex-test/delta'))
    expect(be.api.listProjects).toHaveBeenCalled()
  })

  it('right click: rename and remove', async () => {
    const be = await start([])
    fireEvent.contextMenu(screen.getAllByTestId('project-tile')[1])
    fireEvent.click(screen.getByRole('menuitem', { name: 'Rename' }))
    const input = screen.getByRole('textbox', { name: 'Area name' })
    fireEvent.change(input, { target: { value: 'beta due' } })
    fireEvent.submit(input)
    await waitFor(() => expect(be.api.renameProject).toHaveBeenCalledWith(THREE[1].id, 'beta due'))
    fireEvent.contextMenu(screen.getAllByTestId('project-tile')[2])
    fireEvent.click(screen.getByRole('menuitem', { name: 'Remove from the list' }))
    expect(screen.getByRole('menu')).toHaveTextContent('The folder and its chats stay on disk.')
    fireEvent.click(screen.getByRole('button', { name: 'Remove' }))
    await waitFor(() => expect(be.api.removeProject).toHaveBeenCalledWith(THREE[2].id))
  })

  it("the project's theme is changed from sidebar 2", async () => {
    const be = await start([])
    fireEvent.change(screen.getByRole('combobox', { name: 'Area theme' }), { target: { value: 'sacredspace' } })
    await waitFor(() => expect(be.api.setProjectTheme).toHaveBeenCalledWith(P, 'sacredspace'))
  })
})

describe('applyEvent', () => {
  it('replace replaces, finished ends the streaming', () => {
    let c = conversation('C', P)
    c = applyEvent(c, { type: 'textDelta', messageId: 'A', text: 'bozza', replace: false })
    c = applyEvent(c, { type: 'textDelta', messageId: 'A', text: 'testo completo', replace: true })
    expect(c.messages[0]).toMatchObject({ text: 'testo completo', status: 'streaming' })
    c = applyEvent(c, { type: 'finished', status: 'stopped' })
    expect(c.messages[0].status).toBe('interrupted')
  })
})

describe('bot chat: end of turn', () => {
  it('rereads the chat from its place (bot:<id>), not from the bare bot id in the file', async () => {
    const BOT = 'B0B0B0B0-0000-4000-8000-000000000001'
    const conv = conversation('C9', BOT)
    const be = fakeBackend(makeBoot(), [conv])
    useChats.setState({ api: be.api, convs: { C9: conv } })
    await useChats.getState().send(`bot:${BOT}`, 'C9', 'ciao')
    await waitFor(() => expect(be.channels.get('C9')).toBeDefined())
    emit(be, 'C9', { type: 'finished', status: 'complete' })
    await waitFor(() => expect(be.api.loadChat).toHaveBeenCalled())
    expect(be.api.loadChat).toHaveBeenCalledWith(`bot:${BOT}`, 'C9')
    expect(be.api.loadChat).not.toHaveBeenCalledWith(BOT, 'C9')
  })
})
