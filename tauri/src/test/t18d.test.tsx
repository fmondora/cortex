// T18d: Knowledge › Ask, with the fake in-memory backend. Criterion 1 (UI part): an Ask answer shows
// numbered citations; a click opens the cited item in a new tab at the cited lines (a note in the
// editor with the lines selected, a read-only item with the cited lines shown). Ask chats stay out of
// the Chat list. Owner request: «Files» never names a section (the guard in `areaWords.ts` bites).
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import type { EditorView } from '@codemirror/view'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import { citeNumbers, inline } from '../chat/blocks'
import { parseCite } from '../files/cite'
import { docKey, editorOf, useFiles } from '../state/files'
import { flushChatEvents, useChats } from '../state/chats'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import type { ChatEvent } from '../ipc/types'
import { filesSections } from '../ui/areaWords'
import { L, T } from '../ui/labels'
import { conversation, emptyState, fakeBackend, makeBoot, makeBot, msg, resetStore, THREE } from './helpers'

const P = THREE[0].id
const FILES: Record<string, string> = {
  'roadmap.md': '# Roadmap\n\nfirst line\nThe quasar parser comes next.\nThen the lexer.\n',
  'notes/plain.md': '# Plain\n\nNothing here.\n',
}
const BOT = makeBot(1, { name: 'Reviewer', enabledProjects: [P] })
const MEMORY_REF = `memory:${BOT.config.id.toUpperCase()}:MEMORY.md`
const CITE_FILE = `cortex:${P}/file:roadmap.md#L4-5`
const CITE_MEMORY = `cortex:${P}/${encodeURIComponent(MEMORY_REF).replace(/%3A/g, ':')}#L3-3`
const ANSWER = `From this area's knowledge: the parser comes next [1](${CITE_FILE}). It builds with npm [2](${CITE_MEMORY}). Again [1](${CITE_FILE}).`

function start(chats = [conversation('C0000000-0000-4000-8000-000000000001', P, [msg('M1', 'user', 'hello')])]) {
  const boot = makeBoot({ state: { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: 'files', sidebarTab: 'chat' } } } })
  const be = fakeBackend(boot, chats, [], [], [], FILES, [BOT])
  be.knowledge.files.set(`${BOT.config.id.toUpperCase()}:MEMORY.md`, '# Memory of Reviewer\n\n- The quasar build uses npm.\n')
  act(() => useApp.getState().init(boot, be.api))
  act(() => useFiles.getState().setApi(be.api))
  act(() => useWork.getState().setPane(P, 'files'))
  render(<Shell />)
  return be
}

function emit(be: ReturnType<typeof fakeBackend>, chatId: string, ...events: ChatEvent[]) {
  const ch = be.channels.get(chatId)!
  act(() => {
    for (const e of events) ch(e)
    flushChatEvents()
  })
}

async function openAsk() {
  fireEvent.click(await screen.findByTestId('ask-open'))
  return screen.findByTestId('ask-view')
}

async function ask(be: ReturnType<typeof fakeBackend>, question: string) {
  const view = await openAsk()
  const box = within(view).getByRole('textbox', { name: 'Message' })
  fireEvent.change(box, { target: { value: question } })
  fireEvent.keyDown(box, { key: 'Enter' })
  await waitFor(() => expect(be.api.sendMessage).toHaveBeenCalled())
  const chatId = (be.api.sendMessage as unknown as { mock: { calls: [string, string][] } }).mock.calls[0][1]
  // The store reloads the chat when the turn ends: the backend has the answer by then.
  be.db.get(chatId)!.messages.push(msg('A1', 'assistant', ANSWER))
  emit(
    be,
    chatId,
    { type: 'turnStarted', turnId: 'T1', chatId, readOnlyBecauseLocked: false, lockOwner: null, userMessageId: null },
    { type: 'textDelta', messageId: 'A1', text: ANSWER, replace: true },
    { type: 'finished', status: 'complete' },
  )
  return chatId
}

beforeEach(() => resetStore())

describe('citations: parsing and numbering', () => {
  it('parses the reference the Rust tools return', () => {
    expect(parseCite(CITE_FILE)).toEqual({ area: P, ref: 'file:roadmap.md', lines: [4, 5] })
    expect(parseCite(CITE_MEMORY)).toEqual({ area: P, ref: MEMORY_REF, lines: [3, 3] })
    expect(parseCite(`cortex:${P}/file:a%20b.md`)).toEqual({ area: P, ref: 'file:a b.md', lines: null })
    expect(parseCite('cortex:not-an-area/file:x.md#L1-2')).toBeNull()
    expect(parseCite(`cortex:${P}/mcp:x#L1-2`)).toBeNull()
    expect(parseCite('https://example.com')).toBeNull()
  })

  it('a message numbers its citations by first appearance; other links stay text', () => {
    expect([...citeNumbers(ANSWER).entries()]).toEqual([
      [CITE_FILE, 1],
      [CITE_MEMORY, 2],
    ])
    expect(inline('see [x](https://example.com)').map((p) => p.kind)).toEqual(['text'])
    expect(inline(`a [1](${CITE_FILE}) b`).map((p) => p.kind)).toEqual(['text', 'cite', 'text'])
  })
})

describe('criterion 1: Ask answers with clickable citations', () => {
  it('Ask creates an Ask chat, kept out of the Chat list; the answer shows numbered citations', async () => {
    const be = start()
    const chatId = await ask(be, 'How is the quasar parser built?')
    expect(be.api.createChat).toHaveBeenCalledWith(P, { kind: 'ask' })
    const view = screen.getByTestId('ask-view')
    await waitFor(() => expect(within(view).getAllByTestId('citation')).toHaveLength(3))
    expect(within(view).getAllByTestId('citation').map((c) => c.textContent)).toEqual(['[1]', '[2]', '[1]'])
    expect(within(view).getAllByTestId('citation')[0]).toHaveAccessibleName(T.openCitation(1, 'roadmap.md, lines 4–5'))
    // Not among the area's chats: only in Ask.
    expect(useChats.getState().indexes[P]?.chats.some((c) => c.id === chatId)).toBe(false)
    expect(useChats.getState().asks[P]?.map((c) => c.id)).toEqual([chatId])
    expect(useChats.getState().current[P]).not.toBe(chatId)
  })

  it('a citation to a note opens it in a new tab with the cited lines selected; Ask stays', async () => {
    const be = start()
    await ask(be, 'How is the quasar parser built?')
    await waitFor(() => expect(screen.getAllByTestId('citation')).toHaveLength(3))
    fireEvent.click(screen.getAllByTestId('citation')[0])
    await waitFor(() => expect(screen.getByTestId('note-editor')).toHaveAttribute('data-path', 'roadmap.md'))
    expect(useFiles.getState().tabs[P].items.map((t) => t.item?.kind ?? t.path)).toEqual(['ask', 'roadmap.md'])
    const view = editorOf(docKey(P, 'roadmap.md'))?.view as EditorView
    await waitFor(() => expect(view.state.sliceDoc(view.state.selection.main.from, view.state.selection.main.to)).toBe('The quasar parser comes next.\nThen the lexer.'))
    expect(view.state.doc.lineAt(view.state.selection.main.from).number).toBe(4)
  })

  it('a citation to a bot memory opens it read-only with the cited lines shown', async () => {
    const be = start()
    await ask(be, 'How does it build?')
    await waitFor(() => expect(screen.getAllByTestId('citation')).toHaveLength(3))
    fireEvent.click(screen.getAllByTestId('citation')[1])
    const item = await screen.findByTestId('item-view')
    expect(item).toHaveAttribute('data-ref', MEMORY_REF)
    expect(within(item).getByTestId('read-only-badge')).toBeInTheDocument()
    const cited = await within(item).findByTestId('cited-lines')
    expect(cited).toHaveTextContent(T.citedLines(3, 3))
    expect(cited).toHaveTextContent('- The quasar build uses npm.')
    await waitFor(() => expect(within(item).getByTestId('item-text')).toHaveAttribute('data-jumped', 'true'))
    expect(window.getSelection()?.toString()).toBe('The quasar build uses npm.')
    expect(be.api.writeNote).not.toHaveBeenCalled()
  })

  it('earlier questions reopen an Ask chat; the Chat list never shows it', async () => {
    const askChat = { ...conversation('A0000000-0000-4000-8000-000000000001', P, [msg('Q1', 'user', 'What next?'), msg('A1', 'assistant', ANSWER)]), kind: 'ask' as const, title: 'What next?' }
    start([conversation('C0000000-0000-4000-8000-000000000001', P, [msg('M1', 'user', 'hello')]), askChat])
    const view = await openAsk()
    const select = await within(view).findByRole('combobox', { name: L.earlierQuestions })
    fireEvent.change(select, { target: { value: askChat.id } })
    await waitFor(() => expect(within(view).getAllByTestId('citation')).toHaveLength(3))
    expect(useChats.getState().indexes[P]?.chats.map((c) => c.id)).toEqual(['C0000000-0000-4000-8000-000000000001'])
    fireEvent.click(within(view).getByRole('button', { name: new RegExp(L.newQuestion) }))
    await waitFor(() => expect(within(view).queryAllByTestId('citation')).toHaveLength(0))
  })
})

describe('owner request: «Files» never names a section', () => {
  const plant = (html: string) => {
    const el = document.createElement('div')
    el.innerHTML = html
    document.body.appendChild(el)
    return el
  }

  it('the guard bites on a tab, a tablist item, a rail item, a heading and the page title', () => {
    const bites = [
      '<div role="tab">Files</div>',
      '<div role="tablist"><span>Files of alfa</span></div>',
      '<aside aria-label="Navigation"><button aria-label="Files">x</button></aside>',
      '<h2>Files</h2>',
      '<p role="heading" aria-level="1">Files of alfa</p>',
    ]
    for (const html of bites) {
      const el = plant(html)
      try {
        expect(filesSections(el, ''), html).not.toEqual([])
      } finally {
        el.remove()
      }
    }
    expect(filesSections(document.body, 'Files of alfa')).toEqual([{ text: 'Files of alfa', why: 'page title «Files»' }])
  })

  it('it does not bite on «Notes and files of …», on other words or on user data', () => {
    const el = plant('<h3>Notes and files of alfa</h3><div role="tab">Filesystem</div><div data-verbatim><h1>Files</h1></div><p>Files</p>')
    try {
      expect(filesSections(el, 'Cortex')).toEqual([])
    } finally {
      el.remove()
    }
  })
})
