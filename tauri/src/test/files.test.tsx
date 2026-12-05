// T4: scheda File, ⌘P, @file nel compositore, file accanto alla chat, note (autosalvataggio,
// conflitti, osservatore) con il backend finto in memoria.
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

async function start(opts: { chats?: Conversation[]; files?: Record<string, string>; pane?: 'files' | 'chat' } = {}) {
  const chats = opts.chats ?? [conversation('C1', P)]
  const be = fakeBackend(makeBoot(), chats, [], [], [], opts.files ?? FILES)
  act(() => useApp.getState().init(makeBoot(), be.api))
  act(() => useFiles.getState().setApi(be.api))
  if (opts.pane === 'files') act(() => useWork.getState().setPane(P, 'files'))
  render(<Shell />)
  return be
}

const editorText = (path: string) => document.querySelector(`[data-testid="note-editor"][data-path="${path}"] .cm-content`)?.textContent ?? ''

/** Scrive nell'editor come farebbe l'utente (una transazione d'input). */
function type(path: string, text: string) {
  const view = editorOf(docKey(P, path))?.view as import('@codemirror/view').EditorView
  act(() => view.dispatch({ changes: { from: 0, insert: text }, userEvent: 'input.type' }))
}

beforeEach(() => resetStore())

describe('albero (funzioni pure, come KnowledgeTree.filter)', () => {
  const tree = fakeTree(P, new Map(Object.entries(FILES)))
  it('il filtro tiene i file che combaciano (percorso, titolo, tag) e le cartelle che li contengono', () => {
    const byTitle = filterTree(tree.nodes, 'trimestre')
    expect(byTitle.map((n) => n.path)).toEqual(['note'])
    expect(byTitle[0].children?.map((n) => n.path)).toEqual(['note/idee.md'])
    expect(byTitle[0].count).toBe(1)
    expect(filterTree(tree.nodes, '').length).toBe(tree.nodes.length)
    expect(filterTree(tree.nodes, 'nessuno')).toEqual([])
  })
  it('righe visibili nell’ordine della tastiera, cartella «Note» in cima', () => {
    const notes = collectNotes(tree.nodes)
    expect(notes.map((n) => n.title)).toEqual(['Diario', 'Idee per il trimestre', 'Leggimi'])
    const closed = visibleRows(tree.nodes, notes, () => false).map((r) => r.key)
    expect(closed[0]).toBe(SMART)
    expect(closed).toEqual([SMART, 'd:img', 'd:note', 'd:src', 'f:README.md'])
    const open = visibleRows(tree.nodes, notes, (k) => k === 'd:note').map((r) => r.key)
    expect(open).toContain('f:note/diario.md')
  })
  it('reazione al disco come NoteDocument (sparito, uguale, cambiato con o senza modifiche)', () => {
    expect(diskReaction('changed', false, false)).toBe('reload')
    expect(diskReaction('changed', true, false)).toBe('conflict')
    expect(diskReaction('missing', false, false)).toBe('markMissing')
    expect(diskReaction('missing', true, true)).toBe('none')
    expect(diskReaction('unchanged', false, true)).toBe('restored')
    expect(diskReaction('unchanged', true, false)).toBe('none')
  })
})

describe('scheda File', () => {
  it('albero, filtro, tastiera: Invio apre la nota in CodeMirror', async () => {
    const be = await start({ pane: 'files' })
    const tree = await screen.findByRole('tree', { name: /File di/ })
    expect(be.api.scanFiles).toHaveBeenCalledWith(P)
    expect(await screen.findByTestId('files-count')).toHaveTextContent('5 file · 3 note')
    // Le note sono poche: la cartella «Note» parte aperta.
    expect(within(tree).getByText('Idee per il trimestre')).toBeInTheDocument()
    fireEvent.change(screen.getByRole('textbox', { name: 'Filtra i file per nome' }), { target: { value: 'main' } })
    expect(within(tree).getByText('main')).toBeInTheDocument()
    expect(within(tree).queryByText('Diario')).toBeNull()
    fireEvent.change(screen.getByRole('textbox', { name: 'Filtra i file per nome' }), { target: { value: '' } })
    // Frecce e Invio.
    const first = within(tree).getAllByRole('treeitem')[0]
    act(() => first.focus())
    fireEvent.keyDown(tree, { key: 'ArrowDown' })
    fireEvent.keyDown(tree, { key: 'Enter' })
    await waitFor(() => expect(editorText('note/diario.md')).toContain('Diario'))
    expect(screen.getByRole('navigation', { name: 'Percorso' })).toHaveTextContent('note')
    expect(be.api.readFile).toHaveBeenCalledWith(P, 'note/diario.md')
  })

  it('freccia a destra apre una cartella, a sinistra la chiude', async () => {
    await start({ pane: 'files' })
    const tree = await screen.findByRole('tree')
    const src = await within(tree).findByText('src')
    const row = src.closest('[role="treeitem"]') as HTMLElement
    act(() => row.focus())
    expect(row).toHaveAttribute('aria-expanded', 'false')
    fireEvent.keyDown(tree, { key: 'ArrowRight' })
    // Stessa riga (non rimontata): il fuoco della tastiera resta lì.
    expect(row).toHaveAttribute('aria-expanded', 'true')
    expect(row.isConnected).toBe(true)
    expect(within(tree).getByText('main.ts')).toBeInTheDocument()
    fireEvent.keyDown(tree, { key: 'ArrowLeft' })
    expect(row).toHaveAttribute('aria-expanded', 'false')
  })

  it('briciole e recenti: dalla nota si torna alla cartella; la nota aperta resta fra i recenti', async () => {
    await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'note/idee.md'))
    await waitFor(() => expect(editorText('note/idee.md')).toContain('Idee'))
    const crumbs = screen.getByRole('navigation', { name: 'Percorso' })
    fireEvent.click(within(crumbs).getByRole('button', { name: 'note' }))
    expect(await screen.findByTestId('files-browser')).toBeInTheDocument()
    expect(screen.getByTestId('recents')).toHaveTextContent('idee.md')
  })

  it('codice in sola lettura con evidenziazione; binari senza anteprima', async () => {
    await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'src/main.ts'))
    const code = await screen.findByTestId('code-view')
    await waitFor(() => expect(code.querySelector('.tok-keyword')).toHaveTextContent('const'))
    expect(code.querySelector('.tok-comment')).toHaveTextContent('// uno')
    expect(code.querySelector('[contenteditable="true"]')).toBeNull()
    act(() => useFiles.getState().openFile(P, 'img/logo.png'))
    expect(await screen.findByText(/File binario/)).toBeInTheDocument()
  })

  it('Live, Sorgente e Lettura cambiano l’editor senza ricrearlo', async () => {
    await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'README.md'))
    await waitFor(() => expect(editorText('README.md')).toContain('Leggimi'))
    const before = editorOf(docKey(P, 'README.md'))
    // In Live il «# » del titolo sparisce (il cursore non è su quella riga dopo averlo spostato).
    const view = before!.view as import('@codemirror/view').EditorView
    act(() => view.dispatch({ selection: { anchor: view.state.doc.length } }))
    expect(editorText('README.md').startsWith('Leggimi')).toBe(true)
    fireEvent.click(screen.getByRole('radio', { name: 'Sorgente' }))
    await waitFor(() => expect(editorText('README.md').startsWith('# Leggimi')).toBe(true))
    fireEvent.click(screen.getByRole('radio', { name: 'Lettura' }))
    await waitFor(() => expect(document.querySelector('.cm-content')).toHaveAttribute('contenteditable', 'false'))
    expect(editorOf(docKey(P, 'README.md'))).toBe(before)
  })
})

describe('note: autosalvataggio, conflitti, osservatore', () => {
  it('una modifica si salva con l’impronta letta; il testo identico non si riscrive', async () => {
    const be = await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'note/diario.md'))
    await waitFor(() => expect(editorText('note/diario.md')).toContain('Diario'))
    const k = docKey(P, 'note/diario.md')
    const readHash = useFiles.getState().docs[k].hash
    type('note/diario.md', 'Oggi. ')
    expect(useFiles.getState().docs[k].dirty).toBe(true)
    expect(screen.getByTestId('save-state')).toHaveTextContent('Modificata')
    await act(() => useFiles.getState().save(k))
    expect(be.api.writeNote).toHaveBeenCalledWith(P, 'note/diario.md', 'Oggi. # Diario\n', readHash, { encoding: 'utf8', bom: false, newline: 'lf' })
    expect(be.fs.get('note/diario.md')).toBe('Oggi. # Diario\n')
    expect(useFiles.getState().docs[k].dirty).toBe(false)
    expect(screen.getByTestId('save-state')).toHaveTextContent('Salvata')
  })

  it('cambiato fuori senza modifiche locali: si ricarica in silenzio', async () => {
    const be = await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'README.md'))
    await waitFor(() => expect(editorText('README.md')).toContain('Ciao'))
    be.fs.set('README.md', '# Leggimi\n\nCambiato da fuori.\n')
    act(() => useFiles.getState().onFilesChanged({ projectId: P, paths: ['README.md'], moved: [], rescan: false }))
    await waitFor(() => expect(editorText('README.md')).toContain('Cambiato da fuori'))
    expect(screen.queryByRole('alert')).toBeNull()
  })

  it('cambiato fuori con modifiche locali: banner di conflitto, Ricarica / Mantieni la mia / copia', async () => {
    const be = await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'README.md'))
    await waitFor(() => expect(editorText('README.md')).toContain('Ciao'))
    type('README.md', 'Mio. ')
    be.fs.set('README.md', '# Leggimi\n\nLoro.\n')
    act(() => useFiles.getState().onFilesChanged({ projectId: P, paths: ['README.md'], moved: [], rescan: false }))
    expect(await screen.findByText('Il file è cambiato su disco mentre lo modificavi.')).toBeInTheDocument()
    // Nessun salvataggio sopra il file degli altri finché non si sceglie.
    await act(() => useFiles.getState().save(docKey(P, 'README.md')))
    expect(be.fs.get('README.md')).toBe('# Leggimi\n\nLoro.\n')
    fireEvent.click(screen.getByRole('button', { name: 'Mantieni la mia' }))
    await waitFor(() => expect(be.fs.get('README.md')).toBe('Mio. # Leggimi\n\nCiao.\n'))
    expect(screen.queryByText('Il file è cambiato su disco mentre lo modificavi.')).toBeNull()
  })

  it('un salvataggio che trova il file cambiato diventa un conflitto (controllo sull’impronta in Rust)', async () => {
    const be = await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'README.md'))
    await waitFor(() => expect(editorText('README.md')).toContain('Ciao'))
    type('README.md', 'Mio. ')
    be.fs.set('README.md', 'altro')
    await act(() => useFiles.getState().save(docKey(P, 'README.md')))
    expect(be.fs.get('README.md')).toBe('altro')
    expect(await screen.findByText('Il file è cambiato su disco mentre lo modificavi.')).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Ricarica' }))
    await waitFor(() => expect(editorText('README.md')).toBe('altro'))
  })

  it('una nota rinominata fuori segue il nuovo percorso, con le modifiche non salvate', async () => {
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
    // Il salvataggio va al percorso nuovo.
    await act(() => useFiles.getState().save(docKey(P, 'note/giornale.md')))
    expect(be.fs.get('note/giornale.md')).toBe('Non salvato. # Diario\n')
    expect(be.fs.has('note/diario.md')).toBe(false)
  })

  it('nuova nota da template del tema, nella cartella che si sta guardando', async () => {
    const be = await start({ pane: 'files' })
    await screen.findByTestId('files-count')
    fireEvent.click(screen.getByRole('button', { name: /Nuova nota/ }))
    const menu = screen.getByRole('menu', { name: 'Template' })
    // Tema Cortex: la nota ariosa per prima.
    expect(within(menu).getAllByRole('menuitem')[0]).toHaveTextContent('Nota ariosa')
    fireEvent.click(within(menu).getByText('Nota ariosa'))
    await waitFor(() => expect(be.api.createNote).toHaveBeenCalled())
    const [, dir, tid, title, body] = be.api.createNote.mock.calls[0]
    expect([dir, tid, title]).toEqual(['', 'ariosa', 'Nota'])
    expect(body).toContain(`> ${THREE[0].name} · `)
    await waitFor(() => expect(editorText('Nota.md')).toContain('Titolo'))
    expect(templatesFor('teamsystem').mine.map((t) => t.id)).toEqual(['ts-copertina'])
    expect(NOTE_TEMPLATES).toHaveLength(3)
  })
})

describe('⌘P, @file, file accanto alla chat', () => {
  it('⌘P cerca con Rust; Invio apre nel riquadro File, ⌘Invio accanto alla chat', async () => {
    const be = await start()
    await screen.findByRole('textbox', { name: 'Messaggio' })
    fireEvent.keyDown(window, { key: 'p', metaKey: true })
    const dialog = await screen.findByRole('dialog', { name: /Apri veloce/ })
    const input = within(dialog).getByRole('combobox', { name: 'Nome del file' })
    fireEvent.change(input, { target: { value: 'idee' } })
    await waitFor(() => expect(be.api.quickOpen).toHaveBeenCalledWith(P, 'idee', 12))
    await waitFor(() => expect(within(dialog).getAllByRole('option')[0]).toHaveTextContent('idee.md'))
    fireEvent.keyDown(input, { key: 'Enter' })
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(useWork.getState().pane[P]).toBe('files')
    await waitFor(() => expect(editorText('note/idee.md')).toContain('Idee'))

    fireEvent.keyDown(window, { key: 'p', metaKey: true })
    const dialog2 = await screen.findByRole('dialog', { name: /Apri veloce/ })
    const again = within(dialog2).getByRole('combobox', { name: 'Nome del file' })
    fireEvent.change(again, { target: { value: 'main' } })
    await waitFor(() => expect(within(dialog2).getAllByRole('option')[0]).toHaveTextContent('main.ts'))
    fireEvent.keyDown(again, { key: 'Enter', metaKey: true })
    expect(useWork.getState().pane[P]).toBe('chat')
    expect(await screen.findByTestId('side-split')).toBeInTheDocument()
    expect(within(screen.getByTestId('side-file')).getByText('src/main.ts')).toBeInTheDocument()
  })

  it('«@» nel compositore apre i file del progetto; il file scelto entra tra backtick', async () => {
    const be = await start()
    const box = (await screen.findByRole('textbox', { name: 'Messaggio' })) as HTMLTextAreaElement
    fireEvent.change(box, { target: { value: 'guarda @ide', selectionStart: 11, selectionEnd: 11 } })
    const menu = await screen.findByTestId('mention-menu')
    await waitFor(() => expect(be.api.quickOpen).toHaveBeenCalledWith(P, 'ide', 8))
    await waitFor(() => expect(within(menu).getAllByRole('option')[0]).toHaveTextContent('idee.md'))
    fireEvent.keyDown(box, { key: 'Enter' })
    expect(box.value).toBe('guarda `note/idee.md` ')
    expect(be.api.sendMessage).not.toHaveBeenCalled()
    expect(screen.queryByTestId('mention-menu')).toBeNull()
    // Esc chiude il menu senza toccare il testo; una «@» dentro una parola non lo apre.
    expect(mentionAt('mail@esempio', 12)).toBeNull()
    expect(mentionAt('@', 1)).toEqual({ start: 0, q: '' })
    expect(fileReference('a b.md')).toBe('`a b.md`')
  })

  it('un percorso tra backtick in un messaggio si apre accanto; Chiudi lo toglie; il separatore si sposta', async () => {
    await start({ chats: [conversation('C1', P, [msg('M1', 'assistant', 'Ho letto `README.md` e `inesistente.md`.')])] })
    const link = await screen.findByRole('button', { name: 'README.md' })
    expect(screen.queryByRole('button', { name: 'inesistente.md' })).toBeNull()
    fireEvent.click(link)
    expect(await screen.findByTestId('side-split')).toBeInTheDocument()
    await waitFor(() => expect(editorText('README.md')).toContain('Leggimi'))
    const sep = screen.getByRole('separator', { name: /Larghezza/ })
    expect(sep).toHaveAttribute('aria-valuenow', '45')
    fireEvent.keyDown(sep, { key: 'ArrowLeft' })
    expect(sep).toHaveAttribute('aria-valuenow', '48')
    fireEvent.keyDown(sep, { key: 'Home' })
    expect(sep).toHaveAttribute('aria-valuenow', '70')
    fireEvent.click(screen.getByRole('button', { name: 'Chiudi il file accanto alla chat' }))
    await waitFor(() => expect(screen.queryByTestId('side-split')).toBeNull())
    expect(screen.getByRole('textbox', { name: 'Messaggio' })).toBeInTheDocument()
  })
})

describe('revisione di T4: salvataggi in volo, uscita, split', () => {
  /** `writeNote` trattenuto finché il test non lo lascia andare. */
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

  it('rinomina mentre un salvataggio è in volo: la nota non resta bloccata e i salvataggi dopo vanno al percorso nuovo', async () => {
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

  it('spostata fuori prima che la scrittura arrivi: niente «file sparito», si riprova al percorso nuovo', async () => {
    const be = await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'README.md'))
    await waitFor(() => expect(editorText('README.md')).toContain('Ciao'))
    type('README.md', 'Mio. ')
    const release = holdWrites(be)
    let saving!: Promise<void>
    act(() => void (saving = useFiles.getState().save(docKey(P, 'README.md'))))
    // Il file si sposta sul disco e l'osservatore lo dice, mentre la scrittura è ancora in volo.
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

  it('in uscita: le note modificate si salvano, quelle in conflitto vanno in una copia di recupero', async () => {
    const be = await start({ pane: 'files' })
    act(() => useFiles.getState().openFile(P, 'README.md'))
    await waitFor(() => expect(editorText('README.md')).toContain('Ciao'))
    type('README.md', 'Salvami. ')
    act(() => useFiles.getState().openFile(P, 'note/idee.md'))
    await waitFor(() => expect(editorText('note/idee.md')).toContain('Idee'))
    type('note/idee.md', 'Mia. ')
    be.fs.set('note/idee.md', 'loro')
    act(() => useFiles.getState().onFilesChanged({ projectId: P, paths: ['note/idee.md'], moved: [], rescan: false }))
    await screen.findByText('Il file è cambiato su disco mentre lo modificavi.')
    await act(() => useFiles.getState().flushAll())
    expect(be.fs.get('README.md')).toBe('Salvami. # Leggimi\n\nCiao.\n')
    expect(be.fs.get('note/idee.md')).toBe('loro')
    expect(be.fs.get('note/idee (copia).md')).toContain('Mia. ')
  })

  it('aprire e chiudere il file accanto non rimonta la chat', async () => {
    await start()
    const box = await screen.findByRole('textbox', { name: 'Messaggio' })
    act(() => useFiles.getState().openFile(P, 'README.md', true))
    expect(await screen.findByTestId('side-split')).toBeInTheDocument()
    expect(screen.getByRole('textbox', { name: 'Messaggio' })).toBe(box)
    act(() => useFiles.getState().closeSide(P))
    await waitFor(() => expect(screen.queryByTestId('side-split')).toBeNull())
    expect(screen.getByRole('textbox', { name: 'Messaggio' })).toBe(box)
  })
})
