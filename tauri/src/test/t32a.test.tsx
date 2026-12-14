// T32a (I32): ⌘V of files in area and bot chats, with the fake in-memory backend (Rust's side, the fake
// pasteboard and the copies, is tested in `src-tauri/tests/t32a_paste.rs`). A Finder paste asks Rust
// (`pasteAttachments`) and shows one chip per file, without the icon image, «Drag the file instead» or text;
// a pasted image with no file URL goes through the T22f bytes path; a text-only paste is the default one and
// asks nothing; the 10-file limit counts the chips already pending; per engine, 📎/drop/paste follow the
// probe's `fileRead`.
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Shell } from '../App'
import type { BootInfo, BotView, Capability, Conversation } from '../ipc/types'
import { attachDisabledReason, engineReadsFiles } from '../chat/attachments'
import { forgetThumbnails } from '../chat/AttachmentList'
import { useBots } from '../state/bots'
import { useChats } from '../state/chats'
import { useFiles } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { P as PHRASES } from '../ui/labels'
import { conversation, emptyState, FAKE_CAPS, fakeBackend, makeBoot, makeBot, msg, resetStore, THREE } from './helpers'

const P = THREE[0].id
const CHAT = 'C3200000-0000-4000-8000-000000000001'

const QWEN: Capability = { provider: 'qwen', label: 'Qwen Code', model: 'yes', headless: 'yes', streamJson: 'yes', resume: 'yes', mcpPerTurn: 'yes', readOnlyTurn: 'yes', structuredDenials: 'toVerify', fileRead: 'yes', runs: true, note: null }
const GROK: Capability = { provider: 'grok', label: 'Grok Build', model: 'toVerify', headless: 'toVerify', streamJson: 'toVerify', resume: 'toVerify', mcpPerTurn: 'toVerify', readOnlyTurn: 'toVerify', structuredDenials: 'toVerify', fileRead: 'toVerify', runs: false, note: 'to be verified' }
const CAPS = [...FAKE_CAPS, QWEN, GROK]

function start(chats: Conversation[] = [conversation(CHAT, P, [msg('M1', 'user', 'hello')])], opts: { boot?: Partial<BootInfo>; bots?: BotView[]; location?: { kind: string; id?: string } } = {}) {
  const location = opts.location ?? { kind: 'project', id: P }
  const boot = makeBoot({ state: { ...emptyState(), location: location as never, projects: { [P]: { pane: 'chat', chatID: CHAT } } }, ...opts.boot })
  const be = fakeBackend(boot, chats, [], [], [], {}, opts.bots ?? [])
  be.api.botCapabilities.mockImplementation(async () => structuredClone(CAPS))
  act(() => useApp.getState().init(boot, be.api))
  act(() => useFiles.getState().setApi(be.api))
  render(<Shell />)
  return be
}

const box = () => screen.getByRole('textbox', { name: 'Message' }) as HTMLTextAreaElement
const chips = () => screen.queryAllByTestId('attachment-chip')
const chipNames = () => chips().map((c) => c.querySelector('span.truncate')?.textContent)
/** What WebKit gives the page for a Finder copy of files: «Files», the icon as an image, the names as text. */
const finderCopy = () => ({ files: [new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47, 9])], 'image.png', { type: 'image/png' })], types: ['Files', 'image/png', 'text/plain'], getData: () => 'a.png\rb.pdf\rc.md' })

async function ready() {
  await waitFor(() => expect(useChats.getState().convs[CHAT]).toBeTruthy())
  return screen.findByTestId('attach-button')
}

beforeEach(() => {
  resetStore()
  forgetThumbnails()
})
afterEach(() => vi.restoreAllMocks())

describe('T32a: ⌘V of files', () => {
  it('a Finder paste asks Rust and shows one chip per file: no icon chip, no «Drag the file instead», no text', async () => {
    const be = start()
    be.attach.pasteboard = ['/tmp/u/a.png', '/tmp/u/b.pdf', '/tmp/u/c.md']
    await ready()
    const notPrevented = fireEvent.paste(box(), { clipboardData: finderCopy() })
    expect(notPrevented).toBe(false)
    await waitFor(() => expect(chipNames()).toEqual(['a.png', 'b.pdf', 'c.md']))
    expect(be.api.pasteAttachments).toHaveBeenCalledTimes(1)
    expect(be.api.pasteAttachments).toHaveBeenCalledWith(P, CHAT, 0, expect.arrayContaining(['a.png', 'b.pdf', 'c.md']))
    // File URLs win: the icon image is not pasted as bytes.
    expect(be.api.attachPasted).not.toHaveBeenCalled()
    expect(chipNames().some((n) => n?.startsWith('pasted-'))).toBe(false)
    expect(screen.queryByTestId('attach-error')).toBeNull()
    expect(box().value).toBe('')
    // Pasted again: the chips already pending are counted by Rust.
    fireEvent.paste(box(), { clipboardData: finderCopy() })
    await waitFor(() => expect(chips()).toHaveLength(6))
    expect(be.api.pasteAttachments).toHaveBeenLastCalledWith(P, CHAT, 3, expect.any(Array))
    // Send carries every pasted file.
    fireEvent.change(box(), { target: { value: 'Look' } })
    fireEvent.click(screen.getByRole('button', { name: 'Send' }))
    await waitFor(() => expect(be.api.sendMessage).toHaveBeenCalled())
    expect(be.api.sendMessage.mock.calls[0][4]).toHaveLength(6)
  })

  it('8 chips pending and 3 files pasted: 2 chips added, the third refused by name', async () => {
    const be = start()
    be.attach.pick = Array.from({ length: 8 }, (_, i) => `/tmp/u/p${i}.txt`)
    fireEvent.click(await ready())
    await waitFor(() => expect(chips()).toHaveLength(8))
    be.attach.pasteboard = ['/tmp/u/x.png', '/tmp/u/y.png', '/tmp/u/z.png']
    fireEvent.paste(box(), { clipboardData: finderCopy() })
    await waitFor(() => expect(chips()).toHaveLength(10))
    expect(be.api.pasteAttachments).toHaveBeenCalledWith(P, CHAT, 8, expect.any(Array))
    expect(screen.getByTestId('attach-error')).toHaveTextContent('z.png: At most 10 files in a message.')
  })

  it('a pasted image with no file URL on the pasteboard is pasted as bytes, as in T22f', async () => {
    const be = start()
    await ready()
    const png = new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47, 1, 2])], 'image.png', { type: 'image/png' })
    fireEvent.paste(box(), { clipboardData: { files: [png], types: ['Files'] } })
    await waitFor(() => expect(chipNames()).toEqual(['pasted-20261209-101500.png']))
    expect(be.api.pasteAttachments).toHaveBeenCalledTimes(1)
    expect(be.api.attachPasted).toHaveBeenCalledTimes(1)
    // Neither files nor an image: «Drag the file instead», as today.
    fireEvent.paste(box(), { clipboardData: { files: [], types: ['Files'] } })
    expect(await screen.findByTestId('attach-error')).toHaveTextContent(PHRASES.dragInstead)
  })

  it('a text-only paste is the default one (the text goes in) and asks Rust nothing', async () => {
    const be = start()
    await ready()
    const notPrevented = fireEvent.paste(box(), { clipboardData: { files: [], types: ['text/plain', 'text/html'], getData: () => 'hello' } })
    expect(notPrevented).toBe(true)
    await new Promise((r) => setTimeout(r, 20))
    expect(be.api.pasteAttachments).not.toHaveBeenCalled()
    expect(be.api.attachPasted).not.toHaveBeenCalled()
    expect(chips()).toHaveLength(0)
  })
})

describe('T32a: attachments per engine (fileRead)', () => {
  it('the reason follows each engine’s fileRead, for bots and area chats', () => {
    expect(engineReadsFiles('claude', [])).toBe(true)
    expect(engineReadsFiles('qwen', CAPS)).toBe(true)
    expect(engineReadsFiles('codex', CAPS)).toBe(false)
    expect(engineReadsFiles('grok', CAPS)).toBe(false)
    expect(engineReadsFiles('gemini', CAPS)).toBe(false)
    for (const kind of ['bot', 'area'] as const) {
      const place = (p: string) => (kind === 'bot' ? { kind, provider: p } : { kind, agent: p })
      expect(attachDisabledReason(place('claude'), true, CAPS)).toBeNull()
      expect(attachDisabledReason(place('qwen'), true, CAPS)).toBeNull()
      expect(attachDisabledReason(place('codex'), true, CAPS)).toBe(PHRASES.attachEngine)
      expect(attachDisabledReason(place('grok'), true, CAPS)).toBe(PHRASES.attachEngine)
      // Capabilities not loaded yet: only Claude Code.
      expect(attachDisabledReason(place('qwen'), true, [])).toBe(PHRASES.attachEngine)
    }
    expect(attachDisabledReason({ kind: 'area', agent: null }, true, [])).toBeNull()
    expect(PHRASES.attachEngine).toBe('This engine has no verified file read')
  })

  it('a Qwen Code bot (fileRead verified): 📎 on, and a Finder paste adds the files', async () => {
    const qwen = makeBot(1, { agent: { provider: 'qwen', model: null } })
    const place = `bot:${qwen.config.id}`
    const be = start([conversation(CHAT, place, [msg('M1', 'user', 'hello')])], { bots: [qwen], location: { kind: 'bot', id: qwen.config.id } })
    be.attach.pasteboard = ['/tmp/u/a.png', '/tmp/u/b.pdf']
    await waitFor(() => expect(useBots.getState().load).not.toBeNull())
    act(() => useWork.getState().setPane(place, 'chat'))
    await waitFor(() => expect(useChats.getState().current[place]).toBe(CHAT))
    await waitFor(() => expect(screen.getByTestId('attach-button')).toBeEnabled())
    expect(be.api.botCapabilities).toHaveBeenCalled()
    fireEvent.paste(box(), { clipboardData: finderCopy() })
    await waitFor(() => expect(chipNames()).toEqual(['a.png', 'b.pdf']))
    expect(be.api.pasteAttachments).toHaveBeenCalledWith(place, CHAT, 0, expect.any(Array))
  })

  it('a Codex area chat (fileRead not verified): 📎 off with why, and a paste asks Rust nothing', async () => {
    const be = start([conversation(CHAT, P, [msg('M1', 'user', 'hello')], { agent: 'codex' })])
    be.attach.pasteboard = ['/tmp/u/a.png']
    const btn = await ready()
    await waitFor(() => expect(be.api.botCapabilities).toHaveBeenCalled())
    expect(btn).toBeDisabled()
    expect(screen.getByTestId('attach-control')).toHaveAttribute('title', PHRASES.attachEngine)
    fireEvent.paste(box(), { clipboardData: finderCopy() })
    expect(await screen.findByTestId('attach-error')).toHaveTextContent(PHRASES.attachEngine)
    expect(be.api.pasteAttachments).not.toHaveBeenCalled()
    expect(chips()).toHaveLength(0)
  })

  it('a Qwen Code area chat: 📎 on once the capabilities are loaded', async () => {
    const be = start([conversation(CHAT, P, [msg('M1', 'user', 'hello')], { agent: 'qwen' })])
    be.attach.pasteboard = ['/tmp/u/a.png']
    await ready()
    await waitFor(() => expect(screen.getByTestId('attach-button')).toBeEnabled())
    fireEvent.paste(box(), { clipboardData: finderCopy() })
    await waitFor(() => expect(chipNames()).toEqual(['a.png']))
  })
})
