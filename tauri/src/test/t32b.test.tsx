// T32b: the T32a review fixes on the page's side, with the fake in-memory backend (Rust's side is
// `src-tauri/tests/t32b_paste.rs`). L1: the paste event's file names go to Rust. M1: a paste whose file URLs Rust
// refuses never falls back to the icon image; a denied read says «Cortex may not read the clipboard». L5: image
// bytes without «Files» (a screenshot) skip the native read. L2: files cut past the limit are named. N3: an
// engine's name is read as Rust reads it (trimmed, lower case).
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Shell } from '../App'
import type { Capability, Conversation } from '../ipc/types'
import { attachDisabledReason, pastedNames } from '../chat/attachments'
import { forgetThumbnails } from '../chat/AttachmentList'
import { useChats } from '../state/chats'
import { useFiles } from '../state/files'
import { useApp } from '../state/store'
import { P as PHRASES } from '../ui/labels'
import { conversation, emptyState, FAKE_CAPS, fakeBackend, makeBoot, msg, resetStore, THREE } from './helpers'

const P = THREE[0].id
const CHAT = 'C32B0000-0000-4000-8000-000000000001'
const QWEN: Capability = { provider: 'qwen', label: 'Qwen Code', model: 'yes', headless: 'yes', streamJson: 'yes', resume: 'yes', mcpPerTurn: 'yes', readOnlyTurn: 'yes', structuredDenials: 'toVerify', fileRead: 'yes', runs: true, note: null }

function start(chats: Conversation[] = [conversation(CHAT, P, [msg('M1', 'user', 'hello')])]) {
  const boot = makeBoot({ state: { ...emptyState(), location: { kind: 'project', id: P } as never, projects: { [P]: { pane: 'chat', chatID: CHAT } } } })
  const be = fakeBackend(boot, chats, [], [], [], {}, [])
  be.api.botCapabilities.mockImplementation(async () => structuredClone([...FAKE_CAPS, QWEN]))
  act(() => useApp.getState().init(boot, be.api))
  act(() => useFiles.getState().setApi(be.api))
  render(<Shell />)
  return be
}

const box = () => screen.getByRole('textbox', { name: 'Message' }) as HTMLTextAreaElement
const chips = () => screen.queryAllByTestId('attachment-chip')
const icon = () => new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47, 9])], 'image.png', { type: 'image/png' })
const finderCopy = (text: string) => ({ files: [icon()], types: ['Files', 'text/plain'], getData: (t: string) => (t === 'text/plain' ? text : '') })

async function ready() {
  await waitFor(() => expect(useChats.getState().convs[CHAT]).toBeTruthy())
  return screen.findByTestId('attach-button')
}

beforeEach(() => {
  resetStore()
  forgetThumbnails()
})
afterEach(() => vi.restoreAllMocks())

describe('T32b: the names a paste event shows (L1)', () => {
  it('its files, the text lines, the file URLs’ last segments; both Unicode forms; «/» also as «:»', () => {
    const nfd = 'café.txt'
    const out = pastedNames([new File([''], 'shot.png')], `a.txt\r${nfd}\r\n\rQ3/Q4.pdf\n`, 'file:///tmp/My%20Report.pdf\nhttps://x/y.png\nfile:///tmp/dir/\nfile:///tmp/bad%E0')
    expect(out).toEqual(expect.arrayContaining(['shot.png', 'a.txt', 'café.txt', nfd, 'Q3/Q4.pdf', 'Q3:Q4.pdf', 'My Report.pdf', 'dir']))
    expect(out).not.toContain('y.png')
    expect(out).not.toContain('')
    expect(new Set(out).size).toBe(out.length)
  })
})

describe('T32b: ⌘V', () => {
  it('a Finder paste sends the event’s names to Rust', async () => {
    const be = start()
    be.attach.pasteboard = ['/tmp/u/a.png', '/tmp/u/b.pdf']
    await ready()
    fireEvent.paste(box(), { clipboardData: finderCopy('a.png\rb.pdf') })
    await waitFor(() => expect(chips()).toHaveLength(2))
    const names = be.api.pasteAttachments.mock.calls[0][3] as string[]
    expect(names).toEqual(expect.arrayContaining(['image.png', 'a.png', 'b.pdf']))
  })

  it('M1: file URLs Rust refuses are named, and the icon image is never pasted instead', async () => {
    const be = start()
    await ready()
    be.api.pasteAttachments.mockImplementationOnce(async () => ({ added: [], refused: [{ name: 'report.pdf', reason: 'The file is no longer available.' }] }))
    fireEvent.paste(box(), { clipboardData: finderCopy('report.pdf') })
    expect(await screen.findByTestId('attach-error')).toHaveTextContent('report.pdf: The file is no longer available.')
    expect(be.api.attachPasted).not.toHaveBeenCalled()
    expect(chips()).toHaveLength(0)
  })

  it('a denied read says «Cortex may not read the clipboard», no fallback', async () => {
    const be = start()
    await ready()
    be.api.pasteAttachments.mockImplementationOnce(async () => {
      throw { kind: 'notAvailable', message: 'Cortex may not read the clipboard.' }
    })
    fireEvent.paste(box(), { clipboardData: finderCopy('report.pdf') })
    expect(await screen.findByTestId('attach-error')).toHaveTextContent('Cortex may not read the clipboard.')
    expect(be.api.attachPasted).not.toHaveBeenCalled()
  })

  it('L5: image bytes without «Files» (a screenshot) go the T22f way, with no native read', async () => {
    const be = start()
    await ready()
    fireEvent.paste(box(), { clipboardData: { files: [icon()], types: ['image/png'] } })
    await waitFor(() => expect(chips()).toHaveLength(1))
    expect(be.api.pasteAttachments).not.toHaveBeenCalled()
    expect(be.api.attachPasted).toHaveBeenCalledTimes(1)
  })

  it('L2: two pastes in flight: each file cut past 10 is named', async () => {
    const be = start()
    await ready()
    be.attach.pasteboard = Array.from({ length: 6 }, (_, i) => `/tmp/u/f${i}.txt`)
    await act(async () => {
      await Promise.all([useChats.getState().attachClipboard(P, CHAT, []), useChats.getState().attachClipboard(P, CHAT, [])])
    })
    expect(chips()).toHaveLength(10)
    expect(be.api.discardAttachment).toHaveBeenCalledTimes(2)
    const err = screen.getByTestId('attach-error').textContent ?? ''
    expect(err.split(PHRASES.tooManyFiles).length - 1).toBe(2)
    expect(err).toContain(`f4 2.txt: ${PHRASES.tooManyFiles}`)
    expect(err).toContain(`f5 2.txt: ${PHRASES.tooManyFiles}`)
  })
})

describe('T32b: an engine’s name as Rust reads it (N3)', () => {
  it('trimmed and lower case', () => {
    const caps = [...FAKE_CAPS, QWEN]
    expect(attachDisabledReason({ kind: 'area', agent: ' Qwen ' }, true, caps)).toBeNull()
    expect(attachDisabledReason({ kind: 'area', agent: 'Claude' }, true, caps)).toBeNull()
    expect(attachDisabledReason({ kind: 'bot', provider: 'CLAUDE' }, true, caps)).toBeNull()
    expect(attachDisabledReason({ kind: 'area', agent: ' Codex' }, true, caps)).toBe(PHRASES.attachEngine)
  })
})
