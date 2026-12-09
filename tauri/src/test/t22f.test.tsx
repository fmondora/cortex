// T22f (I22): attachments in area and bot chats, with the fake in-memory backend (Rust's side is
// tested in `src-tauri/tests/t22f_attachments.rs`): 📎 picks files, drop and paste add chips, limits
// (an 11th file, 21 MB) refused with a message, × removes a chip, Send carries the paths, the disabled
// state and its tooltip (Ask, a read-only folder, a Codex bot), and the transcript (thumbnail from the
// local copy, name and size, a missing file, the image viewer, a text file opened read-only, Show in Finder).
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Shell } from '../App'
import type { Attachment, BootInfo, BotView, Conversation } from '../ipc/types'
import { attachDisabledReason, MAX_ATTACHMENTS, sizeLabel } from '../chat/attachments'
import { forgetThumbnails } from '../chat/AttachmentList'
import { useBots } from '../state/bots'
import { useChats } from '../state/chats'
import { useFiles } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L, P as PHRASES } from '../ui/labels'
import { conversation, emptyState, fakeBackend, makeBoot, makeBot, msg, resetStore, THREE } from './helpers'

const P = THREE[0].id
const CHAT = 'C2200000-0000-4000-8000-000000000001'

function start(chats: Conversation[] = [conversation(CHAT, P, [msg('M1', 'user', 'hello')])], opts: { boot?: Partial<BootInfo>; bots?: BotView[]; location?: { kind: string; id?: string }; pane?: string } = {}) {
  const location = opts.location ?? { kind: 'project', id: P }
  const boot = makeBoot({ state: { ...emptyState(), location: location as never, projects: { [P]: { pane: opts.pane ?? 'chat', chatID: CHAT } } }, ...opts.boot })
  const be = fakeBackend(boot, chats, [], [], [], {}, opts.bots ?? [])
  act(() => useApp.getState().init(boot, be.api))
  act(() => useFiles.getState().setApi(be.api))
  render(<Shell />)
  return be
}

const box = () => screen.getByRole('textbox', { name: 'Message' }) as HTMLTextAreaElement
const chips = () => screen.queryAllByTestId('attachment-chip')
const chipNames = () => chips().map((c) => c.querySelector('span.truncate')?.textContent)

async function ready() {
  await waitFor(() => expect(useChats.getState().convs[CHAT]).toBeTruthy())
  return screen.findByTestId('attach-button')
}

beforeEach(() => {
  resetStore()
  forgetThumbnails()
})
afterEach(() => vi.restoreAllMocks())

describe('T22f: adding attachments', () => {
  it('📎 picks files: they are copied by Rust and shown as chips with name and size', async () => {
    const be = start()
    be.attach.pick = ['/tmp/u/photo.png', '/tmp/u/spec.pdf']
    be.attach.sizes.set('/tmp/u/spec.pdf', 1_572_864)
    const btn = await ready()
    expect(btn).toBeEnabled()
    expect(screen.getByTestId('attach-control')).toHaveAttribute('title', PHRASES.attachHint)
    fireEvent.click(btn)
    await waitFor(() => expect(chips()).toHaveLength(2))
    expect(be.api.attachFiles).toHaveBeenCalledWith(P, CHAT, ['/tmp/u/photo.png', '/tmp/u/spec.pdf'])
    expect(chipNames()).toEqual(['photo.png', 'spec.pdf'])
    expect(chips()[1]).toHaveTextContent('1.5 MB')
    expect(useChats.getState().pending[CHAT].map((a) => a.path)).toEqual([`attachments/${CHAT}/photo.png`, `attachments/${CHAT}/spec.pdf`])
  })

  it('a drop on the chat pane adds chips (Tauri gives the paths); a drop elsewhere does not', async () => {
    const be = start()
    await ready()
    await waitFor(() => expect(be.attach.drop).not.toBeNull())
    act(() => be.attach.drop!({ type: 'over', x: 0, y: 0 }))
    expect(screen.getByTestId('drop-overlay')).toHaveTextContent(PHRASES.dropToAttach)
    act(() => be.attach.drop!({ type: 'drop', paths: ['/tmp/u/notes.md'], x: 0, y: 0 }))
    await waitFor(() => expect(chipNames()).toEqual(['notes.md']))
    expect(screen.queryByTestId('drop-overlay')).toBeNull()
    act(() => be.attach.drop!({ type: 'drop', paths: ['/tmp/u/other.md'], x: 5000, y: 5000 }))
    await new Promise((r) => setTimeout(r, 20))
    expect(chipNames()).toEqual(['notes.md'])
  })

  it('⌘V with a screenshot saves its bytes as pasted-….png; a copied file without bytes says «Drag the file instead»', async () => {
    const be = start()
    await ready()
    const png = new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47, 1, 2, 3])], 'image.png', { type: 'image/png' })
    fireEvent.paste(box(), { clipboardData: { files: [png], types: ['Files'] } })
    await waitFor(() => expect(chipNames()).toEqual(['pasted-20261209-101500.png']))
    const [, , b64] = be.api.attachPasted.mock.calls[0]
    expect(Array.from(Uint8Array.from(atob(b64), (c) => c.charCodeAt(0)))).toEqual([0x89, 0x50, 0x4e, 0x47, 1, 2, 3])
    fireEvent.paste(box(), { clipboardData: { files: [], types: ['Files'] } })
    expect(await screen.findByTestId('attach-error')).toHaveTextContent(PHRASES.dragInstead)
    // Plain text pastes as text (not intercepted).
    const text = fireEvent.paste(box(), { clipboardData: { files: [], types: ['text/plain'], getData: () => 'hi' } })
    expect(text).toBe(true)
    expect(chips()).toHaveLength(1)
  })

  it('limits: an 11th file and a 21 MB one are refused with a message', async () => {
    const be = start()
    be.attach.pick = Array.from({ length: 11 }, (_, i) => `/tmp/u/f${i}.txt`)
    fireEvent.click(await ready())
    await waitFor(() => expect(chips()).toHaveLength(MAX_ATTACHMENTS))
    expect(screen.getByTestId('attach-error')).toHaveTextContent(PHRASES.tooManyFiles)
    expect(be.api.attachFiles.mock.calls[0][2]).toHaveLength(10)
    // Full: 📎 is off, and a drop asks for nothing more.
    expect(screen.getByTestId('attach-button')).toBeDisabled()

    act(() => useChats.setState({ pending: {}, attachErrors: {} }))
    be.attach.pick = ['/tmp/u/big.mov']
    be.attach.sizes.set('/tmp/u/big.mov', 21 * 1024 * 1024)
    fireEvent.click(screen.getByTestId('attach-button'))
    expect(await screen.findByTestId('attach-error')).toHaveTextContent('big.mov: Larger than 20 MB: attach a smaller file.')
    expect(chips()).toHaveLength(0)
    // A pasted image over 20 MB never leaves the web view.
    const big = new File([new Uint8Array(20 * 1024 * 1024 + 1)], 'big.png', { type: 'image/png' })
    fireEvent.paste(box(), { clipboardData: { files: [big], types: ['Files'] } })
    await waitFor(() => expect(screen.getByTestId('attach-error')).toHaveTextContent(PHRASES.tooLarge))
    expect(be.api.attachPasted).not.toHaveBeenCalled()
  })

  it('× removes a chip (its unsent copy goes); Send carries the paths and clears the chips', async () => {
    const be = start()
    be.attach.pick = ['/tmp/u/a.png', '/tmp/u/b.pdf']
    fireEvent.click(await ready())
    await waitFor(() => expect(chips()).toHaveLength(2))
    fireEvent.click(within(chips()[0]).getByRole('button', { name: L.removeAttachment }))
    expect(chipNames()).toEqual(['b.pdf'])
    expect(be.api.discardAttachment).toHaveBeenCalledWith(P, CHAT, `attachments/${CHAT}/a.png`)
    // Attachments alone can be sent.
    expect(screen.getByRole('button', { name: 'Send' })).toBeEnabled()
    fireEvent.change(box(), { target: { value: 'What is in it?' } })
    fireEvent.click(screen.getByRole('button', { name: 'Send' }))
    await waitFor(() => expect(be.api.sendMessage).toHaveBeenCalled())
    const call = be.api.sendMessage.mock.calls[0]
    expect(call[2]).toBe('What is in it?')
    expect(call[4]).toEqual([`attachments/${CHAT}/b.pdf`])
    expect(chips()).toHaveLength(0)
    // The message shows its attachment at once.
    const sent = await screen.findAllByTestId('message-attachments')
    expect(within(sent[sent.length - 1]).getByText('b.pdf')).toBeInTheDocument()
  })

  it('two attaches at once never pass 10 chips: the overflow copies are discarded', async () => {
    const be = start()
    await ready()
    be.attach.pick = []
    const six = (k: string) => Array.from({ length: 6 }, (_, i) => `/tmp/u/${k}${i}.txt`)
    await act(async () => {
      await Promise.all([useChats.getState().attachPaths(P, CHAT, six('a')), useChats.getState().attachPaths(P, CHAT, six('b'))])
    })
    expect(chips()).toHaveLength(MAX_ATTACHMENTS)
    expect(be.api.discardAttachment).toHaveBeenCalledTimes(2)
    expect(screen.getByTestId('attach-error')).toHaveTextContent(PHRASES.tooManyFiles)
  })

  it('a refused send gives the chips back, keeping one added meanwhile', async () => {
    const be = start()
    be.attach.pick = ['/tmp/u/a.png']
    fireEvent.click(await ready())
    await waitFor(() => expect(chips()).toHaveLength(1))
    let release: () => void = () => undefined
    be.api.sendMessage.mockImplementationOnce(
      () =>
        new Promise((_, reject) => {
          release = () => reject({ kind: 'conflict', message: 'Busy.' })
        }),
    )
    fireEvent.change(box(), { target: { value: 'look' } })
    fireEvent.click(screen.getByRole('button', { name: 'Send' }))
    await waitFor(() => expect(be.api.sendMessage).toHaveBeenCalled())
    expect(chips()).toHaveLength(0)
    be.attach.pick = ['/tmp/u/b.pdf']
    fireEvent.click(screen.getByTestId('attach-button'))
    await waitFor(() => expect(chipNames()).toEqual(['b.pdf']))
    await act(async () => release())
    await waitFor(() => expect(chipNames()).toEqual(['a.png', 'b.pdf']))
  })

  it('a message without attachments is sent exactly as before (no fifth argument)', async () => {
    const be = start()
    await ready()
    fireEvent.change(box(), { target: { value: 'plain' } })
    fireEvent.click(screen.getByRole('button', { name: 'Send' }))
    await waitFor(() => expect(be.api.sendMessage).toHaveBeenCalled())
    expect(be.api.sendMessage.mock.calls[0]).toHaveLength(4)
  })
})

describe('T22f: where attachments are off', () => {
  it('the reasons, in order', () => {
    expect(attachDisabledReason({ kind: 'area' }, true)).toBeNull()
    expect(attachDisabledReason({ kind: 'bot', provider: 'claude' }, true)).toBeNull()
    expect(attachDisabledReason({ kind: 'ask' }, true)).toBe(PHRASES.attachAsk)
    expect(attachDisabledReason({ kind: 'bot', provider: 'codex' }, true)).toBe(PHRASES.attachEngine)
    expect(attachDisabledReason({ kind: 'bot', provider: 'qwen' }, true)).toBe(PHRASES.attachEngine)
    expect(attachDisabledReason({ kind: 'cortex' }, true)).toBe(PHRASES.attachCortex)
    expect(attachDisabledReason({ kind: 'area' }, false)).toBe(PHRASES.attachReadOnly)
  })

  it('a read-only data folder: 📎 off with «The data folder is read-only», a drop copies nothing', async () => {
    const be = start(undefined, { boot: { dataDir: { ...makeBoot().dataDir, writable: false } } })
    const btn = await ready()
    expect(btn).toBeDisabled()
    expect(screen.getByTestId('attach-control')).toHaveAttribute('title', PHRASES.attachReadOnly)
    await waitFor(() => expect(be.attach.drop).not.toBeNull())
    act(() => be.attach.drop!({ type: 'drop', paths: ['/tmp/u/a.png'], x: 0, y: 0 }))
    await new Promise((r) => setTimeout(r, 20))
    expect(be.api.attachFiles).not.toHaveBeenCalled()
  })

  it('Ask: 📎 off with «Ask reads only the area’s knowledge»', async () => {
    start(undefined, { pane: 'files' })
    act(() => useWork.getState().setPane(P, 'files'))
    act(() => useFiles.getState().openItem(P, { kind: 'ask', ref: `ask:${P}`, title: L.ask }, { newTab: true }))
    const btn = await screen.findByTestId('attach-button')
    expect(btn).toBeDisabled()
    expect(screen.getByTestId('attach-control')).toHaveAttribute('title', PHRASES.attachAsk)
  })

  it('a Codex bot: 📎 off with why; a Claude Code bot: on', async () => {
    const codex = makeBot(1, { agent: { provider: 'codex', model: null } })
    const place = `bot:${codex.config.id}`
    const chat = conversation(CHAT, place, [msg('M1', 'user', 'hello')])
    start([chat], { bots: [codex], location: { kind: 'bot', id: codex.config.id } })
    await waitFor(() => expect(useBots.getState().load).not.toBeNull())
    act(() => useWork.getState().setPane(place, 'chat'))
    await waitFor(() => expect(useChats.getState().current[place]).toBe(CHAT))
    const btn = await screen.findByTestId('attach-button')
    expect(btn).toBeDisabled()
    expect(screen.getByTestId('attach-control')).toHaveAttribute('title', PHRASES.attachEngine)
  })

  it('a Claude Code bot: 📎 on', async () => {
    const bot = makeBot(1, { agent: { provider: 'claude', model: null } })
    const place = `bot:${bot.config.id}`
    start([conversation(CHAT, place, [msg('M1', 'user', 'hello')])], { bots: [bot], location: { kind: 'bot', id: bot.config.id } })
    await waitFor(() => expect(useBots.getState().load).not.toBeNull())
    act(() => useWork.getState().setPane(place, 'chat'))
    await waitFor(() => expect(useChats.getState().current[place]).toBe(CHAT))
    await waitFor(() => expect(screen.getByTestId('attach-button')).toBeEnabled())
    expect(screen.getByTestId('attach-control')).not.toHaveAttribute('title', PHRASES.attachEngine)
  })

  it('the Cortex chat: 📎 off with why', () => {
    expect(attachDisabledReason({ kind: 'cortex' }, true)).toBe(PHRASES.attachCortex)
    // A bot not loaded yet is not taken for a Claude Code one.
    expect(attachDisabledReason({ kind: 'bot', provider: 'unknown' }, true)).toBe(PHRASES.attachEngine)
  })
})

describe('T22f: the transcript', () => {
  const att = (name: string, size: number, mime: string): Attachment => ({ name, path: `attachments/${CHAT}/${name}`, size, mime })
  const withFiles = () =>
    conversation(CHAT, P, [{ ...msg('M1', 'user', 'Look'), attachments: [att('shot.png', 2048, 'image/png'), att('spec.pdf', 1_572_864, 'application/pdf'), att('gone.md', 30, 'text/markdown'), att('notes.md', 40, 'text/markdown')] }])
  function seed(be: ReturnType<typeof fakeBackend>) {
    be.attach.copies.set(`attachments/${CHAT}/shot.png`, { ...att('shot.png', 2048, 'image/png'), bytes: new Uint8Array([0x89, 0x50, 0x4e, 0x47]) })
    be.attach.copies.set(`attachments/${CHAT}/spec.pdf`, { ...att('spec.pdf', 1_572_864, 'application/pdf'), bytes: new Uint8Array([0x25, 0x50]) })
    be.attach.copies.set(`attachments/${CHAT}/notes.md`, { ...att('notes.md', 40, 'text/markdown'), bytes: new TextEncoder().encode('# Notes\n\nfrom the copy') })
  }

  it('a thumbnail from the local copy, name and size for other files, «File no longer available» for a missing one', async () => {
    const boot = makeBoot({ state: { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: 'chat', chatID: CHAT } } } })
    const be = fakeBackend(boot, [withFiles()])
    seed(be)
    act(() => useApp.getState().init(boot, be.api))
    render(<Shell />)
    const thumb = (await screen.findByTestId('attachment-thumb')) as HTMLImageElement
    expect(thumb.src).toBe('data:image/png;base64,iVBORw==')
    expect(be.api.readAttachment).toHaveBeenCalledWith(`attachments/${CHAT}/shot.png`)
    const pdf = screen.getAllByTestId('attachment').find((e) => e.dataset.path?.endsWith('spec.pdf'))!
    expect(pdf).toHaveTextContent('spec.pdf')
    expect(pdf).toHaveTextContent(sizeLabel(1_572_864))
    expect(sizeLabel(1_572_864)).toBe('1.5 MB')
    const gone = await screen.findByTestId('attachment-missing')
    expect(gone).toHaveTextContent('gone.md')
    expect(gone).toHaveTextContent(PHRASES.fileGone)
    expect(be.api.readAttachment).not.toHaveBeenCalledWith(`attachments/${CHAT}/spec.pdf`)
  })

  it('click: the image in a read-only viewer (Esc closes), a Markdown file as a read-only item; Show in Finder', async () => {
    const boot = makeBoot({ state: { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: 'chat', chatID: CHAT } } } })
    const be = fakeBackend(boot, [withFiles()])
    seed(be)
    act(() => useApp.getState().init(boot, be.api))
    act(() => useFiles.getState().setApi(be.api))
    render(<Shell />)
    fireEvent.click(await screen.findByTestId('attachment-thumb'))
    const viewer = await screen.findByTestId('image-viewer')
    expect(viewer).toHaveAttribute('aria-label', 'shot.png')
    // On document.body, not inside the message row (rows of a long chat are transformed).
    expect(viewer.closest('[data-testid="message-attachments"]')).toBeNull()
    fireEvent.keyDown(document, { key: 'Escape' })
    await waitFor(() => expect(screen.queryByTestId('image-viewer')).toBeNull())
    // Context menu: Show in Finder.
    const pdf = screen.getAllByTestId('attachment').find((e) => e.dataset.path?.endsWith('spec.pdf'))!
    fireEvent.contextMenu(within(pdf).getByRole('button'))
    fireEvent.click(await screen.findByRole('menuitem', { name: L.showInFinder }))
    expect(be.attach.revealed).toEqual([`attachments/${CHAT}/spec.pdf`])
    // The Markdown one opens read-only in Knowledge.
    await waitFor(() => expect(screen.getAllByTestId('attachment').some((e) => e.dataset.path?.endsWith('notes.md'))).toBe(true))
    const notes = screen.getAllByTestId('attachment').find((e) => e.dataset.path?.endsWith('notes.md'))!
    fireEvent.click(within(notes).getByRole('button'))
    await waitFor(() => expect(useWork.getState().pane[P]).toBe('files'))
    const view = await screen.findByTestId('item-view')
    expect(view).toHaveAttribute('data-kind', 'attachment')
    expect(await within(view).findByTestId('attachment-text')).toHaveTextContent('from the copy')
    expect(within(view).getByTestId('read-only-badge')).toBeInTheDocument()
  })
})
