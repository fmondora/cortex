// T4: Files tab, ⌘P, @file in the composer, file next to the chat, notes (autosave, conflicts,
// watcher) with the fake in-memory backend.
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import { fileReference, mentionAt } from '../chat/Composer'
import { collectNotes, filterTree, visibleRows, SMART } from '../files/tree'
import type { Conversation } from '../ipc/types'
import { diskReaction, docKey, editorOf, useFiles } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { NOTE_TEMPLATES, templatesFor } from '../themes/templates'
import { conversation, fakeBackend, fakeTree, makeBoot, msg, resetStore, THREE } from './helpers'

const P = THREE[0].id

const FILES: Record<string, string> = {
  'README.md': '# Leggimi\n\nCiao.\n',
  'note/idee.md': '---\ntags: [lavoro]\n---\n# Idee per il trimestre\n\nUna.\n',
  'note/diario.md': '# Diario\n',
  'src/main.ts': 'const x = 1 // uno\n',
  'img/logo.png': 'PNG',
}

async function start(opts: { chats?: Conversation[]; files?: Record<string, string>; pane?: 'files' | 'chat'; folders?: boolean } = {}) {
  const chats = opts.chats ?? [conversation('C1', P)]
  const be = fakeBackend(makeBoot(), chats, [], [], [], opts.files ?? FILES)
  act(() => useApp.getState().init(makeBoot(), be.api))
  // T21a: the tree is the Knowledge column's Folders view (the pane's new-tab view has none).
  if (opts.folders) act(() => useApp.setState({ settings: { ...useApp.getState().settings, notesView: 'folders' } }))
  act(() => useFiles.getState().setApi(be.api))
  if (opts.pane === 'files') act(() => useWork.getState().setPane(P, 'files'))
  render(<Shell />)
  return be
}

const editorText = (path: string) => document.querySelector(`[data-testid="note-editor"][data-path="${path}"] .cm-content`)?.textContent ?? ''

/** Types into the editor as the user would (an input transaction). */
function type(path: string, text: string) {
  const view = editorOf(docKey(P, path))?.view as import('@codemirror/view').EditorView
  act(() => view.dispatch({ changes: { from: 0, insert: text }, userEvent: 'input.type' }))
}

beforeEach(() => resetStore())

describe('albero (funzioni pure, come KnowledgeTree.filter)', () => {
  const tree = fakeTree(P, new Map(Object.entries(FILES)))
  it('the filter keeps the matching files (path, title, tag) and the folders containing them', () => {
    const byTitle = filterTree(tree.nodes, 'trimestre')
    expect(byTitle.map((n) => n.path)).toEqual(['note'])
    expect(byTitle[0].children?.map((n) => n.path)).toEqual(['note/idee.md'])
    expect(byTitle[0].count).toBe(1)
    expect(filterTree(tree.nodes, '').length).toBe(tree.nodes.length)
    expect(filterTree(tree.nodes, 'nessuno')).toEqual([])
  })
  it('visible rows in keyboard order, «Notes» folder on top', () => {
    const notes = collectNotes(tree.nodes)
    expect(notes.map((n) => n.title)).toEqual(['Diario', 'Idee per il trimestre', 'Leggimi'])
    const closed = visibleRows(tree.nodes, notes, () => false).map((r) => r.key)
    expect(closed[0]).toBe(SMART)
    expect(closed).toEqual([SMART, 'd:img', 'd:note', 'd:src', 'f:README.md'])
    const open = visibleRows(tree.nodes, notes, (k) => k === 'd:note').map((r) => r.key)
    expect(open).toContain('f:note/diario.md')
  })
  it('reaction to the disk like NoteDocument (vanished, same, changed with or without edits)', () => {
    expect(diskReaction('changed', false, false)).toBe('reload')
    expect(diskReaction('changed', true, false)).toBe('conflict')
    expect(diskReaction('missing', false, false)).toBe('markMissing')
    expect(diskReaction('missing', true, true)).toBe('none')
    expect(diskReaction('unchanged', false, true)).toBe('restored')
    expect(diskReaction('unchanged', true, false)).toBe('none')
  })
})

describe('scheda File', () => {
  it('tree, filter, keyboard: Enter opens the note in CodeMirror', async () => {
    const be = await start({ pane: 'files', folders: true })
    const tree = await screen.findByRole('tree', { name: /Notes and files of/ })
    expect(be.api.scanFiles).toHaveBeenCalledWith(P)
    expect(await screen.findByTestId('files-count')).toHaveTextContent('5 files · 3 notes')
    // Few notes: the «Notes» folder starts open.
    expect(within(tree).getByText('Idee per il trimestre')).toBeInTheDocument()
    fireEvent.change(screen.getByRole('textbox', { name: 'Filter files by name' }), { target: { value: 'main' } })
    // T21a: the filter reruns after a short pause.
    expect(await within(tree).findByText('main')).toBeInTheDocument()
    expect(within(tree).queryByText('Diario')).toBeNull()
    fireEvent.change(screen.getByRole('textbox', { name: 'Filter files by name' }), { target: { value: '' } })
    // Arrows and Enter.
    const first = within(tree).getAllByRole('treeitem')[0]
    act(() => first.focus())
    fireEvent.keyDown(tree, { key: 'ArrowDown' })
    fireEvent.keyDown(tree, { key: 'Enter' })
    await waitFor(() => expect(editorText('note/diario.md')).toContain('Diario'))
    expect(screen.getByRole('navigation', { name: 'Path' })).toHaveTextContent('note')
    expect(be.api.readFile).toHaveBeenCalledWith(P, 'note/diario.md')
  })

  it('right arrow opens a folder, left closes it', async () => {
    await start({ pane: 'files', folders: true })
    const tree = await screen.findByRole('tree')
    const src = await within(tree).findByText('src')
    const row = src.closest('[role="treeitem"]') as HTMLElement
    act(() => row.focus())
    expect(row).toHaveAttribute('aria-expanded', 'false')
    fireEvent.keyDown(tree, { key: 'ArrowRight' })
    // Same row (not remounted): keyboard focus stays there.
    expect(row).toHaveAttribute('aria-expanded', 'true')
    expect(row.isConnected).toBe(true)
    expect(within(tree).getByText('main.ts')).toBeInTheDocument()
    fireEvent.keyDown(tree, { key: 'ArrowLeft' })
    expect(row).toHaveAttribute('aria-expanded', 'false')
  })

  it('breadcrumbs and recents: from the note back to the folder; the open note stays in recents', async () => {
    await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'note/idee.md'))
    await waitFor(() => expect(editorText('note/idee.md')).toContain('Idee'))
    const crumbs = screen.getByRole('navigation', { name: 'Path' })
    fireEvent.click(within(crumbs).getByRole('button', { name: 'note' }))
    expect(await screen.findByTestId('files-browser')).toBeInTheDocument()
    expect(screen.getByTestId('recents')).toHaveTextContent('idee.md')
  })

  it('read-only code with highlighting; binaries without preview', async () => {
    await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'src/main.ts'))
    const code = await screen.findByTestId('code-view')
    await waitFor(() => expect(code.querySelector('.tok-keyword')).toHaveTextContent('const'))
    expect(code.querySelector('.tok-comment')).toHaveTextContent('// uno')
    expect(code.querySelector('[contenteditable="true"]')).toBeNull()
    act(() => useFiles.getState().openFile(P, 'img/logo.png'))
    expect(await screen.findByText(/Binary file/)).toBeInTheDocument()
  })

  it('Live, Source and Reading switch the editor without recreating it', async () => {
    await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'README.md'))
    await waitFor(() => expect(editorText('README.md')).toContain('Leggimi'))
    const before = editorOf(docKey(P, 'README.md'))
    // In Live the heading's «# » disappears (the cursor is not on that line after moving it).
    const view = before!.view as import('@codemirror/view').EditorView
    act(() => view.dispatch({ selection: { anchor: view.state.doc.length } }))
    expect(editorText('README.md').startsWith('Leggimi')).toBe(true)
    fireEvent.click(screen.getByRole('radio', { name: 'Source' }))
    await waitFor(() => expect(editorText('README.md').startsWith('# Leggimi')).toBe(true))
    fireEvent.click(screen.getByRole('radio', { name: 'Read' }))
    await waitFor(() => expect(document.querySelector('.cm-content')).toHaveAttribute('contenteditable', 'false'))
    expect(editorOf(docKey(P, 'README.md'))).toBe(before)
  })
})

describe('note: autosalvataggio, conflitti, osservatore', () => {
  it('an edit is saved with the hash that was read; identical text is not rewritten', async () => {
    const be = await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'note/diario.md'))
    await waitFor(() => expect(editorText('note/diario.md')).toContain('Diario'))
    const k = docKey(P, 'note/diario.md')
    const readHash = useFiles.getState().docs[k].hash
    type('note/diario.md', 'Oggi. ')
    expect(useFiles.getState().docs[k].dirty).toBe(true)
    expect(screen.getByTestId('save-state')).toHaveTextContent('Edited')
    await act(() => useFiles.getState().save(k))
    expect(be.api.writeNote).toHaveBeenCalledWith(P, 'note/diario.md', 'Oggi. # Diario\n', readHash, { encoding: 'utf8', bom: false, newline: 'lf' })
    expect(be.fs.get('note/diario.md')).toBe('Oggi. # Diario\n')
    expect(useFiles.getState().docs[k].dirty).toBe(false)
    expect(screen.getByTestId('save-state')).toHaveTextContent('Saved')
  })

  it('changed outside without local edits: reloaded silently', async () => {
    const be = await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'README.md'))
    await waitFor(() => expect(editorText('README.md')).toContain('Ciao'))
    be.fs.set('README.md', '# Leggimi\n\nCambiato da fuori.\n')
    act(() => useFiles.getState().onFilesChanged({ projectId: P, paths: ['README.md'], moved: [], rescan: false }))
    await waitFor(() => expect(editorText('README.md')).toContain('Cambiato da fuori'))
    expect(screen.queryByRole('alert')).toBeNull()
  })

  it('changed outside with local edits: conflict banner, Reload / Keep mine / copy', async () => {
    const be = await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'README.md'))
    await waitFor(() => expect(editorText('README.md')).toContain('Ciao'))
    type('README.md', 'Mio. ')
    be.fs.set('README.md', '# Leggimi\n\nLoro.\n')
    act(() => useFiles.getState().onFilesChanged({ projectId: P, paths: ['README.md'], moved: [], rescan: false }))
    expect(await screen.findByText('The file changed on disk while you were editing it.')).toBeInTheDocument()
    // No save over someone else's file until a choice is made.
    await act(() => useFiles.getState().save(docKey(P, 'README.md')))
    expect(be.fs.get('README.md')).toBe('# Leggimi\n\nLoro.\n')
    fireEvent.click(screen.getByRole('button', { name: 'Keep mine' }))
    await waitFor(() => expect(be.fs.get('README.md')).toBe('Mio. # Leggimi\n\nCiao.\n'))
    expect(screen.queryByText('The file changed on disk while you were editing it.')).toBeNull()
  })

  it('a save that finds the file changed becomes a conflict (hash check in Rust)', async () => {
    const be = await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'README.md'))
    await waitFor(() => expect(editorText('README.md')).toContain('Ciao'))
    type('README.md', 'Mio. ')
    be.fs.set('README.md', 'altro')
    await act(() => useFiles.getState().save(docKey(P, 'README.md')))
    expect(be.fs.get('README.md')).toBe('altro')
    expect(await screen.findByText('The file changed on disk while you were editing it.')).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Reload' }))
    await waitFor(() => expect(editorText('README.md')).toBe('altro'))
  })

  it('a note renamed outside follows the new path, with the unsaved edits', async () => {
    const be = await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'note/diario.md'))
    await waitFor(() => expect(editorText('note/diario.md')).toContain('Diario'))
    type('note/diario.md', 'Non salvato. ')
    be.fs.set('note/giornale.md', be.fs.get('note/diario.md')!)
    be.fs.delete('note/diario.md')
    act(() => useFiles.getState().onFilesChanged({ projectId: P, paths: ['note/diario.md', 'note/giornale.md'], moved: [{ from: 'note/diario.md', to: 'note/giornale.md' }], rescan: false }))
    expect(useFiles.getState().open[P]).toBe('note/giornale.md')
    await waitFor(() => expect(editorText('note/giornale.md')).toBe('Non salvato. # Diario'))
    expect(useFiles.getState().docs[docKey(P, 'note/giornale.md')].dirty).toBe(true)
    expect(useFiles.getState().docs[docKey(P, 'note/diario.md')]).toBeUndefined()
    // The save goes to the new path.
    await act(() => useFiles.getState().save(docKey(P, 'note/giornale.md')))
    expect(be.fs.get('note/giornale.md')).toBe('Non salvato. # Diario\n')
    expect(be.fs.has('note/diario.md')).toBe(false)
  })

  it("new note from the theme's template, in the folder being viewed", async () => {
    const be = await start({ pane: 'files' })
    await screen.findByTestId('files-count')
    // T21c: sidebar 2 follows the pane and has its own (compact) «New note» too: the pane's one here.
    fireEvent.click(within(screen.getByTestId('files-browser')).getByRole('button', { name: /New note/ }))
    const menu = screen.getByRole('menu', { name: 'Template' })
    // Cortex theme: the airy note first.
    expect(within(menu).getAllByRole('menuitem')[0]).toHaveTextContent('Airy note')
    fireEvent.click(within(menu).getByText('Airy note'))
    await waitFor(() => expect(be.api.createNote).toHaveBeenCalled())
    const [, dir, tid, title, body] = be.api.createNote.mock.calls[0]
    expect([dir, tid, title]).toEqual(['', 'ariosa', 'Note'])
    expect(body).toContain(`> ${THREE[0].name} · `)
    await waitFor(() => expect(editorText('Note.md')).toContain('Title'))
    expect(templatesFor('teamsystem').mine.map((t) => t.id)).toEqual(['ts-copertina'])
    expect(NOTE_TEMPLATES).toHaveLength(3)
  })
})

describe('⌘P, @file, file next to the chat', () => {
  it('⌘P searches with Rust; Enter opens in the Files pane, ⌘Enter next to the chat', async () => {
    const be = await start()
    await screen.findByRole('textbox', { name: 'Message' })
    fireEvent.keyDown(window, { key: 'p', metaKey: true })
    const dialog = await screen.findByRole('dialog', { name: /Quick open/ })
    const input = within(dialog).getByRole('combobox', { name: 'File name' })
    fireEvent.change(input, { target: { value: 'idee' } })
    await waitFor(() => expect(be.api.quickOpen).toHaveBeenCalledWith(P, 'idee', 12))
    await waitFor(() => expect(within(dialog).getAllByRole('option')[0]).toHaveTextContent('idee.md'))
    fireEvent.keyDown(input, { key: 'Enter' })
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(useWork.getState().pane[P]).toBe('files')
    await waitFor(() => expect(editorText('note/idee.md')).toContain('Idee'))

    fireEvent.keyDown(window, { key: 'p', metaKey: true })
    const dialog2 = await screen.findByRole('dialog', { name: /Quick open/ })
    const again = within(dialog2).getByRole('combobox', { name: 'File name' })
    fireEvent.change(again, { target: { value: 'main' } })
    await waitFor(() => expect(within(dialog2).getAllByRole('option')[0]).toHaveTextContent('main.ts'))
    fireEvent.keyDown(again, { key: 'Enter', metaKey: true })
    expect(useWork.getState().pane[P]).toBe('chat')
    expect(await screen.findByTestId('side-split')).toBeInTheDocument()
    // T21c: the name first, the folder after it, the whole path in the tooltip.
    expect(within(screen.getByTestId('side-file')).getByTestId('path-file')).toHaveTextContent('main.ts')
    expect(within(screen.getByTestId('side-file')).getByTitle('src/main.ts')).toBeInTheDocument()
  })

  it("«@» in the composer opens the project's files; the chosen file goes in backticks", async () => {
    const be = await start()
    const box = (await screen.findByRole('textbox', { name: 'Message' })) as HTMLTextAreaElement
    fireEvent.change(box, { target: { value: 'guarda @ide', selectionStart: 11, selectionEnd: 11 } })
    const menu = await screen.findByTestId('mention-menu')
    await waitFor(() => expect(be.api.quickOpen).toHaveBeenCalledWith(P, 'ide', 8))
    await waitFor(() => expect(within(menu).getAllByRole('option')[0]).toHaveTextContent('idee.md'))
    fireEvent.keyDown(box, { key: 'Enter' })
    expect(box.value).toBe('guarda `note/idee.md` ')
    expect(be.api.sendMessage).not.toHaveBeenCalled()
    expect(screen.queryByTestId('mention-menu')).toBeNull()
    // Esc closes the menu without touching the text; an «@» inside a word does not open it.
    expect(mentionAt('mail@esempio', 12)).toBeNull()
    expect(mentionAt('@', 1)).toEqual({ start: 0, q: '' })
    expect(fileReference('a b.md')).toBe('`a b.md`')
  })

  it('a backticked path in a message opens beside; Close removes it; the divider moves', async () => {
    await start({ chats: [conversation('C1', P, [msg('M1', 'assistant', 'Ho letto `README.md` e `inesistente.md`.')])] })
    const link = await screen.findByRole('button', { name: 'README.md' })
    expect(screen.queryByRole('button', { name: 'inesistente.md' })).toBeNull()
    fireEvent.click(link)
    expect(await screen.findByTestId('side-split')).toBeInTheDocument()
    await waitFor(() => expect(editorText('README.md')).toContain('Leggimi'))
    const sep = screen.getByRole('separator', { name: /Width/ })
    expect(sep).toHaveAttribute('aria-valuenow', '45')
    fireEvent.keyDown(sep, { key: 'ArrowLeft' })
    expect(sep).toHaveAttribute('aria-valuenow', '48')
    fireEvent.keyDown(sep, { key: 'Home' })
    expect(sep).toHaveAttribute('aria-valuenow', '70')
    fireEvent.click(screen.getByRole('button', { name: 'Close the file beside the chat' }))
    await waitFor(() => expect(screen.queryByTestId('side-split')).toBeNull())
    expect(screen.getByRole('textbox', { name: 'Message' })).toBeInTheDocument()
  })
})

describe('T4 review: saves in flight, exit, split', () => {
  /** `writeNote` held until the test lets it go. */
  function holdWrites(be: ReturnType<typeof fakeBackend>) {
    const real = be.api.writeNote.getMockImplementation()!
    let release: () => void = () => undefined
    const gate = new Promise<void>((r) => (release = r))
    be.api.writeNote.mockImplementationOnce(async (...args: Parameters<typeof real>) => {
      await gate
      return real(...args)
    })
    return () => release()
  }

  it('rename while a save is in flight: the note does not get stuck and later saves go to the new path', async () => {
    const be = await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'note/diario.md'))
    await waitFor(() => expect(editorText('note/diario.md')).toContain('Diario'))
    type('note/diario.md', 'Uno. ')
    const release = holdWrites(be)
    let saving!: Promise<void>
    act(() => void (saving = useFiles.getState().save(docKey(P, 'note/diario.md'))))
    let renamed!: Promise<string | null>
    act(() => void (renamed = useFiles.getState().rename(P, 'note/diario.md', 'giornale')))
    release()
    await act(async () => {
      await saving
      await renamed
    })
    const k2 = docKey(P, 'note/giornale.md')
    await waitFor(() => expect(useFiles.getState().docs[k2]?.saving).toBe(false))
    expect(be.fs.get('note/giornale.md')).toBe('Uno. # Diario\n')
    await waitFor(() => expect(editorText('note/giornale.md')).toContain('Uno.'))
    type('note/giornale.md', 'Due. ')
    await act(() => useFiles.getState().save(k2))
    expect(be.fs.get('note/giornale.md')).toBe('Due. Uno. # Diario\n')
    expect(useFiles.getState().docs[k2].conflict).toBe(false)
  })

  it('moved outside before the write arrives: no «file vanished», retried at the new path', async () => {
    const be = await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'README.md'))
    await waitFor(() => expect(editorText('README.md')).toContain('Ciao'))
    type('README.md', 'Mio. ')
    const release = holdWrites(be)
    let saving!: Promise<void>
    act(() => void (saving = useFiles.getState().save(docKey(P, 'README.md'))))
    // The file moves on disk and the watcher says so, while the write is still in flight.
    be.fs.set('LEGGIMI.md', be.fs.get('README.md')!)
    be.fs.delete('README.md')
    act(() => useFiles.getState().onFilesChanged({ projectId: P, paths: ['README.md', 'LEGGIMI.md'], moved: [{ from: 'README.md', to: 'LEGGIMI.md' }], rescan: false }))
    release()
    await act(() => saving)
    const k2 = docKey(P, 'LEGGIMI.md')
    expect(useFiles.getState().docs[k2].missing).toBe(false)
    expect(useFiles.getState().docs[k2].dirty).toBe(true)
    await act(() => useFiles.getState().save(k2))
    expect(be.fs.get('LEGGIMI.md')).toBe('Mio. # Leggimi\n\nCiao.\n')
    expect(be.fs.has('README.md')).toBe(false)
  })

  it('on exit: modified notes are saved, those in conflict go to a recovery copy', async () => {
    const be = await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'README.md'))
    await waitFor(() => expect(editorText('README.md')).toContain('Ciao'))
    type('README.md', 'Salvami. ')
    act(() => useFiles.getState().openFile(P, 'note/idee.md'))
    await waitFor(() => expect(editorText('note/idee.md')).toContain('Idee'))
    type('note/idee.md', 'Mia. ')
    be.fs.set('note/idee.md', 'loro')
    act(() => useFiles.getState().onFilesChanged({ projectId: P, paths: ['note/idee.md'], moved: [], rescan: false }))
    await screen.findByText('The file changed on disk while you were editing it.')
    await act(() => useFiles.getState().flushAll())
    expect(be.fs.get('README.md')).toBe('Salvami. # Leggimi\n\nCiao.\n')
    expect(be.fs.get('note/idee.md')).toBe('loro')
    expect(be.fs.get('note/idee (copy).md')).toContain('Mia. ')
  })

  it('opening and closing the side file does not remount the chat', async () => {
    await start()
    const box = await screen.findByRole('textbox', { name: 'Message' })
    act(() => useFiles.getState().openFile(P, 'README.md', true))
    expect(await screen.findByTestId('side-split')).toBeInTheDocument()
    expect(screen.getByRole('textbox', { name: 'Message' })).toBe(box)
    act(() => useFiles.getState().closeSide(P))
    await waitFor(() => expect(screen.queryByTestId('side-split')).toBeNull())
    expect(screen.getByRole('textbox', { name: 'Message' })).toBe(box)
  })
})
