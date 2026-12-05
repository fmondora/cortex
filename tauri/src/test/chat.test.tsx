// Criteri 10–12 della spec T1 e il resto del riquadro chat, con il backend finto in memoria.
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
  if (chats.length) await screen.findByRole('textbox', { name: 'Messaggio' })
  return be
}

function emit(be: ReturnType<typeof fakeBackend>, chatId: string, ...events: ChatEvent[]) {
  const ch = be.channels.get(chatId)!
  act(() => {
    for (const e of events) ch(e)
    flushChatEvents()
  })
}

const box = () => screen.getByRole('textbox', { name: 'Messaggio' }) as HTMLTextAreaElement

beforeEach(() => resetStore())

describe('10. compositore', () => {
  it('Invio invia e il messaggio compare subito; ⇧Invio va a capo', async () => {
    const be = await start()
    fireEvent.change(box(), { target: { value: 'prima riga' } })
    fireEvent.keyDown(box(), { key: 'Enter', shiftKey: true })
    expect(be.api.sendMessage).not.toHaveBeenCalled()
    fireEvent.keyDown(box(), { key: 'Enter' })
    // Subito: prima di qualunque evento dal processo.
    expect(screen.getByText('prima riga', { selector: '[data-role="user"] *' })).toBeInTheDocument()
    expect(box().value).toBe('')
    await waitFor(() => expect(be.api.sendMessage).toHaveBeenCalledWith(P, 'C1', 'prima riga', expect.any(Function)))
    expect(screen.getByRole('button', { name: 'Stop' })).toBeEnabled()
  })

  it('durante la composizione IME Invio non invia', async () => {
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

  it('cresce col testo fino al 40% della finestra', async () => {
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

  it('niente invio a vuoto; Stop ferma il turno', async () => {
    const be = await start()
    fireEvent.keyDown(box(), { key: 'Enter' })
    expect(be.api.sendMessage).not.toHaveBeenCalled()
    fireEvent.change(box(), { target: { value: 'vai' } })
    fireEvent.keyDown(box(), { key: 'Enter' })
    await waitFor(() => expect(be.api.sendMessage).toHaveBeenCalled())
    fireEvent.click(screen.getByRole('button', { name: 'Stop' }))
    expect(be.api.stopTurn).toHaveBeenCalledWith('C1')
  })

  it('se Rust rifiuta l’invio il testo torna nel compositore e l’errore si legge', async () => {
    const be = await start()
    be.api.sendMessage.mockRejectedValueOnce({ kind: 'readOnly', message: "Sola lettura: l'app Cortex Swift è aperta su questi dati." })
    fireEvent.change(box(), { target: { value: 'posso?' } })
    fireEvent.keyDown(box(), { key: 'Enter' })
    expect(await screen.findByRole('alert')).toHaveTextContent('app Cortex Swift')
    expect(box().value).toBe('posso?')
    expect(screen.queryByText('posso?', { selector: '[data-role="user"] *' })).toBeNull()
  })

  it('in sola lettura si legge ma non si invia, e lo dice', async () => {
    await start([conversation('C1', P, [msg('U1', 'user', 'vecchia domanda'), msg('A1', 'assistant', 'vecchia risposta')])], makeBoot({ dataDir: { path: '/tmp/x', isolated: false, writable: false, readonlyReason: { kind: 'swiftAppRunning' } } }))
    expect(screen.getByText('vecchia risposta')).toBeInTheDocument()
    expect(box()).toBeDisabled()
    expect(box().placeholder).toMatch(/Sola lettura/)
    expect(screen.getByRole('button', { name: 'Nuova chat' })).toBeDisabled()
  })
})

describe('streaming', () => {
  it('i delta si accodano e si applicano per fotogramma, nella risposta giusta', async () => {
    const be = await start()
    fireEvent.change(box(), { target: { value: 'ciao' } })
    fireEvent.keyDown(box(), { key: 'Enter' })
    await waitFor(() => expect(be.channels.get('C1')).toBeDefined())
    const ch = be.channels.get('C1')!
    act(() => {
      ch({ type: 'turnStarted', turnId: 'T', chatId: 'C1', readOnlyBecauseLocked: false, lockOwner: null, userMessageId: 'U-real' })
      ch({ type: 'textDelta', messageId: 'A', text: 'Ciao ', replace: false })
      ch({ type: 'textDelta', messageId: 'A', text: 'a te', replace: false })
    })
    // Non ancora applicati: si aspetta il fotogramma.
    expect(screen.queryByText(/Ciao a te/)).toBeNull()
    act(() => flushChatEvents())
    expect(screen.getByText(/Ciao a te/)).toBeInTheDocument()
    expect(useChats.getState().convs.C1.messages.map((m) => m.id)).toEqual(['U-real', 'A'])
  })

  it('«bloccato?» con Attendi e Stop', async () => {
    const be = await start()
    fireEvent.change(box(), { target: { value: 'ci sei?' } })
    fireEvent.keyDown(box(), { key: 'Enter' })
    await waitFor(() => expect(be.channels.get('C1')).toBeDefined())
    emit(be, 'C1', { type: 'stalled', seconds: 120 })
    const bar = screen.getByTestId('stalled')
    expect(bar).toHaveTextContent('Nessuna risposta da 120 s. Bloccato?')
    fireEvent.click(within(bar).getByRole('button', { name: 'Attendi' }))
    expect(be.api.continueWaiting).toHaveBeenCalledWith('C1')
    expect(screen.queryByTestId('stalled')).toBeNull()
  })

  it('a fine turno la chat si rilegge dal disco', async () => {
    const be = await start()
    fireEvent.change(box(), { target: { value: 'ciao' } })
    fireEvent.keyDown(box(), { key: 'Enter' })
    await waitFor(() => expect(be.channels.get('C1')).toBeDefined())
    be.db.get('C1')!.messages.push(msg('A', 'assistant', 'risposta salvata'))
    emit(be, 'C1', { type: 'textDelta', messageId: 'A', text: 'risposta', replace: false }, { type: 'finished', status: 'complete' })
    expect(await screen.findByText('risposta salvata')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Invia' })).toBeInTheDocument()
  })

  it('lock: la seconda chat in Modifica dice chi tiene la cartella', async () => {
    const be = await start([conversation('C1', P, [], { mode: 'edit' })])
    fireEvent.change(box(), { target: { value: 'scrivi' } })
    fireEvent.keyDown(box(), { key: 'Enter' })
    await waitFor(() => expect(be.channels.get('C1')).toBeDefined())
    emit(be, 'C1', { type: 'turnStarted', turnId: 'T', chatId: 'C1', readOnlyBecauseLocked: true, lockOwner: { kind: 'chat', id: 'C0', title: 'Refactoring' }, userMessageId: null })
    expect(screen.getByTestId('lock-owner')).toHaveTextContent('sola lettura: la cartella è occupata dalla chat «Refactoring»')
    expect(screen.getByTestId('chat-footer')).toHaveTextContent('cartella: alfa · Modifica')
  })
})

describe('11. scroll', () => {
  function dims(el: HTMLElement, d: { scrollHeight: number; clientHeight: number }) {
    Object.defineProperty(el, 'scrollHeight', { configurable: true, get: () => d.scrollHeight })
    Object.defineProperty(el, 'clientHeight', { configurable: true, get: () => d.clientHeight })
  }

  it('segue il fondo solo se eri in fondo; altrimenti «↓ nuovi messaggi»', async () => {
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
    expect(screen.queryByText('nuovi messaggi')).toBeNull()
    // Risalito a leggere: non si muove, compare il pulsante.
    sc.scrollTop = 1000
    fireEvent.scroll(sc)
    d.scrollHeight = 3400
    emit(be, 'C1', { type: 'textDelta', messageId: 'A', text: ' seconda parte', replace: false })
    expect(sc.scrollTop).toBe(1000)
    fireEvent.click(screen.getByRole('button', { name: 'nuovi messaggi' }))
    expect(sc.scrollTop).toBe(3400)
    expect(screen.queryByText('nuovi messaggi')).toBeNull()
  })

  it('in fondo con un margine', () => {
    expect(isAtBottom({ scrollHeight: 1000, scrollTop: 460, clientHeight: 500 })).toBe(true)
    expect(isAtBottom({ scrollHeight: 1000, scrollTop: 300, clientHeight: 500 })).toBe(false)
  })

  it('oltre 200 messaggi la lista è virtualizzata', async () => {
    const many = Array.from({ length: 400 }, (_, i) => msg(`M${i}`, i % 2 ? 'assistant' : 'user', `messaggio ${i}`))
    await start([conversation('C1', P, many)])
    const sc = screen.getByTestId('message-scroller')
    expect(sc.querySelector('[data-virtual]')).not.toBeNull()
    expect(sc.querySelectorAll('[data-index]').length).toBeLessThan(100)
  })
})

describe('12. strumenti e rifiuti', () => {
  const tool = (id: string, name: string, summary: string) => msg(id, 'tool', '', { tool: { id, name, summary } })

  it('gli strumenti di un turno stanno in una riga chiusa che si apre', async () => {
    await start([conversation('C1', P, [msg('U', 'user', 'leggi'), tool('T1', 'Read', 'README.md'), tool('T2', 'Glob', '**/*.md'), msg('A', 'assistant', 'Fatto.')])])
    const groups = screen.getAllByTestId('tool-group')
    expect(groups).toHaveLength(1)
    const toggle = within(groups[0]).getByRole('button', { name: /2 strumenti usati/ })
    expect(toggle).toHaveAttribute('aria-expanded', 'false')
    expect(screen.queryByText('README.md')).toBeNull()
    fireEvent.click(toggle)
    expect(screen.getByText('README.md')).toBeInTheDocument()
    expect(screen.getByText('Glob')).toBeInTheDocument()
  })

  it('raggruppa solo gli strumenti consecutivi', () => {
    const items = toItems([tool('a', 'Read', ''), msg('x', 'assistant', 'testo'), tool('b', 'Read', ''), tool('c', 'Grep', '')])
    expect(items.map((i) => (i.kind === 'tools' ? i.tools.length : 'msg'))).toEqual([1, 'msg', 2])
  })

  const denial = (state: 'pending' | 'dismissed' = 'pending') =>
    conversation('C1', P, [
      msg('U', 'user', 'esegui echo ciao'),
      msg('A', 'assistant', 'Non ho potuto.'),
      msg('N', 'system', 'Permessi negati', { permissionNotice: { denials: [{ toolName: 'Bash', toolUseID: 'toolu_9', detail: 'echo ciao', kind: 'denied' }], state, added: [] } }),
    ])

  it('un solo riquadro sotto il messaggio giusto, con Consenti e Rimanda', async () => {
    const be = await start([denial()])
    const notices = screen.getAllByTestId('permission-notice')
    expect(notices).toHaveLength(1)
    const n = notices[0]
    // Subito dopo la risposta di quel turno.
    expect(n.previousElementSibling).toHaveTextContent('Non ho potuto.')
    expect(n).toHaveTextContent('echo ciao')
    expect(await within(n).findByText('Bash(echo ciao)')).toBeInTheDocument()
    fireEvent.click(within(n).getByRole('button', { name: 'Per il progetto' }))
    // Per il progetto chiede conferma, come Swift.
    expect(within(n).getByTestId('notice-confirm')).toHaveTextContent('varrà per le chat nuove')
    expect(be.api.allowDenied).not.toHaveBeenCalled()
    fireEvent.click(within(n).getByRole('button', { name: 'Conferma' }))
    await waitFor(() => expect(be.api.allowDenied).toHaveBeenCalledWith(P, 'C1', 'N', { kind: 'rule', rule: 'Bash(echo ciao)' }, 'project', false, expect.any(Function)))
  })

  it('Consenti per questa chat', async () => {
    const be = await start([denial()])
    const n = screen.getByTestId('permission-notice')
    fireEvent.click(await within(n).findByRole('button', { name: 'Per questa chat' }))
    await waitFor(() => expect(be.api.allowDenied).toHaveBeenCalledWith(P, 'C1', 'N', { kind: 'rule', rule: 'Bash(echo ciao)' }, 'chat', false, expect.any(Function)))
  })

  it('Modifica sulla cartella principale chiede conferma; le impostazioni del progetto dicono cosa caricano', async () => {
    const be = await start([denial()], makeBoot(), (b) => b.api.noticeSuggestions.mockResolvedValue([{ kind: 'switchToEdit' }] as never))
    const n = screen.getByTestId('permission-notice')
    fireEvent.click(await within(n).findByRole('button', { name: 'Per questa chat' }))
    expect(within(n).getByTestId('notice-confirm')).toHaveTextContent('cartella principale')
    fireEvent.click(within(n).getByRole('button', { name: 'Conferma' }))
    await waitFor(() => expect(be.api.allowDenied).toHaveBeenCalledWith(P, 'C1', 'N', { kind: 'editMode' }, 'chat', true, expect.any(Function)))
    expect(confirmText({ kind: 'enableProjectServers', server: 'github' }, 'chat', true)).toMatch(/hook e permessi del progetto/)
    expect(confirmText({ kind: 'switchToEdit' }, 'chat', false)).toBeNull()
  })

  it('Rimanda chiude il riquadro senza rilanciare', async () => {
    const be = await start([denial()])
    be.db.get('C1')!.messages[2].permissionNotice!.state = 'dismissed'
    fireEvent.click(within(screen.getByTestId('permission-notice')).getByRole('button', { name: 'Rimanda' }))
    await waitFor(() => expect(be.api.dismissNotice).toHaveBeenCalledWith(P, 'C1', 'N'))
    await waitFor(() => expect(screen.getByTestId('permission-notice')).toHaveAttribute('data-state', 'dismissed'))
    expect(screen.queryByRole('button', { name: 'Per questa chat' })).toBeNull()
    expect(be.api.allowDenied).not.toHaveBeenCalled()
  })
})

describe('errori leggibili con azione', () => {
  const failed = (kind: 'sessionNotFound' | 'notAuthenticated', hint: string) =>
    conversation('C1', P, [msg('U', 'user', 'ciao'), msg('F', 'system', 'errore', { status: 'error', failure: { lines: ['Claude Code non trova la sessione.'], hint, kind } })])

  it('sessione sparita → Riparti con un riassunto', async () => {
    const be = await start([failed('sessionNotFound', 'Usa «Riparti con un riassunto».')])
    const alert = screen.getByRole('alert')
    expect(alert).toHaveTextContent('Usa «Riparti con un riassunto».')
    fireEvent.click(within(alert).getByRole('button', { name: 'Riparti con un riassunto' }))
    await waitFor(() => expect(be.api.restartWithSummary).toHaveBeenCalledWith(P, 'C1', expect.any(Function)))
  })

  it('login scaduto → Riprova', async () => {
    const be = await start([failed('notAuthenticated', 'Esegui claude /login nel terminale.')])
    fireEvent.click(within(screen.getByRole('alert')).getByRole('button', { name: 'Riprova' }))
    await waitFor(() => expect(be.api.retryTurn).toHaveBeenCalled())
  })
})

describe('barra 2 › Chat', () => {
  const day = 24 * 3600 * 1000
  const now = Date.parse('2026-12-05T12:00:00Z')
  const at = (id: string, ago: number, archived = false) => ({ ...summaryOf(conversation(id, P)), updatedAt: new Date(now - ago).toISOString(), archived })

  it('5 recenti, le altre in Archiviate (anche quelle ferme da 4 giorni)', () => {
    const list = [at('a', 1000), at('b', 2000), at('c', 3000), at('d', 4000), at('e', 5000), at('f', 6000), at('g', 0, true), at('h', (AUTO_ARCHIVE_DAYS + 1) * day)]
    const { recent, archived } = splitChats(list, now)
    expect(recent.map((c) => c.id)).toEqual(['a', 'b', 'c', 'd', 'e'])
    expect(archived.map((c) => c.id).sort()).toEqual(['f', 'g', 'h'])
    // Una chat che sta rispondendo resta tra le recenti.
    expect(splitChats(list, now, (id) => id === 'h').recent.map((c) => c.id)).toContain('h')
  })

  it('+ Nuova chat apre una chat vuota; il titolo nasce dal primo messaggio', async () => {
    const be = await start([])
    fireEvent.click(screen.getAllByRole('button', { name: 'Nuova chat' })[0])
    await screen.findByRole('textbox', { name: 'Messaggio' })
    expect(be.api.createChat).toHaveBeenCalledWith(P)
    fireEvent.change(box(), { target: { value: 'Come funziona il parser?\naltro' } })
    fireEvent.keyDown(box(), { key: 'Enter' })
    expect(screen.getByTestId('chat-title')).toHaveTextContent('Come funziona il parser?')
    expect(titleFrom('x'.repeat(60))).toBe('x'.repeat(50) + '…')
  })

  it('riapre l’ultima chat del progetto, pallino se risponde, menu Rinomina/Archivia/Duplica', async () => {
    const older = conversation('OLD', P, [msg('u1', 'user', 'vecchia')], { updatedAt: '2026-12-04T10:00:00Z' })
    const newer = conversation('NEW', P, [msg('u2', 'user', 'recente')], { updatedAt: '2026-12-05T11:00:00Z' })
    const be = await start([older, newer])
    expect(screen.getByTestId('chat-title')).toHaveTextContent('recente')
    const rows = await screen.findAllByTestId('chat-row')
    expect(rows).toHaveLength(2)
    fireEvent.change(box(), { target: { value: 'altro' } })
    fireEvent.keyDown(box(), { key: 'Enter' })
    await waitFor(() => expect(screen.getAllByTestId('answering')).toHaveLength(1))
    fireEvent.click(screen.getByRole('button', { name: 'Azioni per vecchia' }))
    fireEvent.click(screen.getByRole('menuitem', { name: 'Duplica' }))
    await waitFor(() => expect(be.api.duplicateChat).toHaveBeenCalledWith(P, 'OLD'))
    fireEvent.click(screen.getByRole('button', { name: 'Azioni per vecchia' }))
    fireEvent.click(screen.getByRole('menuitem', { name: 'Archivia' }))
    await waitFor(() => expect(be.api.archiveChat).toHaveBeenCalledWith(P, 'OLD'))
    expect(await screen.findByRole('button', { name: /Archiviate \(1\)/ })).toHaveAttribute('aria-expanded', 'false')
    fireEvent.click(screen.getByRole('button', { name: 'Azioni per recente' }))
    fireEvent.click(screen.getByRole('menuitem', { name: 'Rinomina' }))
    const input = screen.getByRole('textbox', { name: 'Titolo della chat' })
    fireEvent.change(input, { target: { value: 'Titolo nuovo' } })
    fireEvent.keyDown(input, { key: 'Enter' })
    await waitFor(() => expect(be.api.renameChat).toHaveBeenCalledWith(P, 'NEW', 'Titolo nuovo'))
  })
})

describe('progetti', () => {
  it('+ aggiunge un progetto scelto con la finestra di sistema', async () => {
    const be = await start([])
    be.api.pickFolder.mockResolvedValueOnce('/tmp/cortex-test/delta')
    fireEvent.click(screen.getByRole('button', { name: 'Aggiungi progetto' }))
    await waitFor(() => expect(be.api.addProject).toHaveBeenCalledWith('/tmp/cortex-test/delta'))
    expect(be.api.listProjects).toHaveBeenCalled()
  })

  it('clic destro: rinomina e rimuovi', async () => {
    const be = await start([])
    fireEvent.contextMenu(screen.getAllByTestId('project-tile')[1])
    fireEvent.click(screen.getByRole('menuitem', { name: 'Rinomina' }))
    const input = screen.getByRole('textbox', { name: 'Nome del progetto' })
    fireEvent.change(input, { target: { value: 'beta due' } })
    fireEvent.submit(input)
    await waitFor(() => expect(be.api.renameProject).toHaveBeenCalledWith(THREE[1].id, 'beta due'))
    fireEvent.contextMenu(screen.getAllByTestId('project-tile')[2])
    fireEvent.click(screen.getByRole('menuitem', { name: "Rimuovi dall'elenco" }))
    expect(screen.getByRole('menu')).toHaveTextContent('La cartella e le sue chat restano su disco.')
    fireEvent.click(screen.getByRole('button', { name: 'Rimuovi' }))
    await waitFor(() => expect(be.api.removeProject).toHaveBeenCalledWith(THREE[2].id))
  })

  it('il tema del progetto si cambia dalla barra 2', async () => {
    const be = await start([])
    fireEvent.change(screen.getByRole('combobox', { name: 'Tema del progetto' }), { target: { value: 'sacredspace' } })
    await waitFor(() => expect(be.api.setProjectTheme).toHaveBeenCalledWith(P, 'sacredspace'))
  })
})

describe('applyEvent', () => {
  it('replace sostituisce, finished chiude lo streaming', () => {
    let c = conversation('C', P)
    c = applyEvent(c, { type: 'textDelta', messageId: 'A', text: 'bozza', replace: false })
    c = applyEvent(c, { type: 'textDelta', messageId: 'A', text: 'testo completo', replace: true })
    expect(c.messages[0]).toMatchObject({ text: 'testo completo', status: 'streaming' })
    c = applyEvent(c, { type: 'finished', status: 'stopped' })
    expect(c.messages[0].status).toBe('interrupted')
  })
})
