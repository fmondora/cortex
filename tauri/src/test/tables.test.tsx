// T9: tabelle GFM in ogni punto in cui si rende Markdown. Chat (messaggio finito e in streaming),
// note in Live e Lettura, file accanto alla chat; in Sorgente restano i `|`. Le celle sono testo
// con la formattazione in linea: un `<script>` o un tag HTML resta testo, non entra nel DOM.
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { forceParsing } from '@codemirror/language'
import { Compartment } from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import { beforeEach, describe, expect, it } from 'vitest'
import { Shell } from '../App'
import { parseAll, parseBlock, BlockCache } from '../chat/blocks'
import { FinishedText, StreamingText } from '../chat/Markdown'
import { noteState } from '../files/NoteEditor'
import type { Conversation } from '../ipc/types'
import { docKey, editorOf, useFiles } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { conversation, fakeBackend, makeBoot, msg, resetStore, THREE } from './helpers'

const P = THREE[0].id

/** La fixture del criterio 1: tre righe, due colonne (più una), `codice`, allineamento a destra. */
const TABLE = ['| Nome | Ruolo | Costo |', '| :--- | :---: | ---: |', '| alfa | `build` | 10 |', '| beta | **revisione** | 200 |', '| gamma | *prova* | 3.000 |'].join('\n')
const NOTE = `# Nota con tabella\n\nPrima della tabella.\n\n${TABLE}\n\nDopo la tabella.\n`
const EVIL = ['| Cella | Altro |', '|---|---|', '| <script>window.__x = 1</script> | <b>grassetto</b> <img src=x onerror=alert(1)> |'].join('\n')

/** Controlla la tabella della fixture dentro `root`. */
function expectFixtureTable(root: HTMLElement) {
  const table = root.querySelector('table')
  expect(table).not.toBeNull()
  const head = [...table!.querySelectorAll('thead th')].map((th) => th.textContent)
  expect(head).toEqual(['Nome', 'Ruolo', 'Costo'])
  const rows = [...table!.querySelectorAll('tbody tr')].map((tr) => [...tr.querySelectorAll('td')].map((td) => td.textContent))
  expect(rows).toEqual([
    ['alfa', 'build', '10'],
    ['beta', 'revisione', '200'],
    ['gamma', 'prova', '3.000'],
  ])
  const cells = table!.querySelectorAll('tbody tr')
  expect(cells[0].querySelector('td:nth-child(2) code')?.textContent).toBe('build')
  expect(cells[1].querySelector('td:nth-child(2) strong')?.textContent).toBe('revisione')
  expect((cells[0].querySelector('td:nth-child(3)') as HTMLElement).style.textAlign).toBe('right')
  expect((cells[0].querySelector('td:nth-child(2)') as HTMLElement).style.textAlign).toBe('center')
  expect((table!.querySelector('thead th') as HTMLElement).style.textAlign).toBe('left')
}

beforeEach(() => resetStore())

describe('parser della chat', () => {
  it('tabella canonica: intestazione, allineamenti, celle', () => {
    const b = parseBlock(TABLE)
    expect(b).toEqual({
      kind: 'table',
      align: ['left', 'center', 'right'],
      head: ['Nome', 'Ruolo', 'Costo'],
      rows: [
        ['alfa', '`build`', '10'],
        ['beta', '**revisione**', '200'],
        ['gamma', '*prova*', '3.000'],
      ],
    })
  })

  it('tabella un po’ storta: riga di allineamento minima, senza bordi, righe corte o lunghe', () => {
    const b = parseBlock('a | b\n-|-\n1 | 2 | 3\nsolo\n| x \\| y | z |')
    expect(b).toEqual({ kind: 'table', align: [null, null], head: ['a', 'b'], rows: [['1', '2'], ['solo', ''], ['x | y', 'z']] })
  })

  it('una riga di trattini dentro la tabella (prima del totale) non la spezza', () => {
    const b = parseAll('| Voce | Costo |\n|---|---:|\n| a | 1 |\n|---|---|\n| Totale | 1 |')
    expect(b).toEqual([{ kind: 'table', align: [null, 'right'], head: ['Voce', 'Costo'], rows: [['a', '1'], ['---', '---'], ['Totale', '1']] }])
  })

  it('niente falsi positivi: elenco con `|`, paragrafo con `|`, riga orizzontale', () => {
    expect(parseBlock('- a | b\n- c | d').kind).toBe('list')
    expect(parseBlock('scegli a | b').kind).toBe('p')
    expect(parseBlock('---').kind).toBe('hr')
    expect(parseBlock('titolo | x\n---').kind).toBe('p')
  })

  it('un paragrafo attaccato alla tabella resta paragrafo, la tabella diventa tabella', () => {
    const b = parseAll(`Ecco i costi:\n${TABLE}\n\nFine.`)
    expect(b.map((x) => x.kind)).toEqual(['p', 'table', 'p'])
  })
})

describe('chat', () => {
  it('messaggio finito: la tabella è un <table>', async () => {
    const chats: Conversation[] = [conversation('C1', P, [msg('M1', 'assistant', `I costi:\n\n${TABLE}\n\nTutto qui.`)])]
    const be = fakeBackend(makeBoot(), chats)
    act(() => useApp.getState().init(makeBoot(), be.api))
    render(<Shell />)
    const table = await screen.findByTestId('md-table')
    expectFixtureTable(table)
    expect(screen.getByText('Tutto qui.')).toBeInTheDocument()
  })

  it('streaming: la tabella aperta resta testo, chiusa (riga vuota) diventa tabella', () => {
    const { container, rerender } = render(<StreamingText text={`Ecco:\n\n${TABLE.split('\n').slice(0, 3).join('\n')}`} />)
    expect(container.querySelector('table')).toBeNull()
    expect(container.querySelector('[data-tail]')?.textContent).toContain('| alfa |')
    rerender(<StreamingText text={`Ecco:\n\n${TABLE}`} />)
    expect(container.querySelector('table')).toBeNull()
    rerender(<StreamingText text={`Ecco:\n\n${TABLE}\n\nE adesso`} />)
    expectFixtureTable(container as HTMLElement)
    expect(container.querySelector('[data-tail]')?.textContent).toContain('E adesso')
  })

  it('la cache dei blocchi conta la tabella una volta sola', () => {
    const c = new BlockCache()
    const first = c.update(`a\n\n${TABLE}\n\n`).closed
    expect(first.map((b) => b.kind)).toEqual(['p', 'table'])
    expect(c.update(`a\n\n${TABLE}\n\nb`).closed).toBe(first)
  })

  it('niente HTML iniettato: <script> e tag nelle celle restano testo', () => {
    const before = document.querySelectorAll('script').length
    const { container } = render(<FinishedText text={EVIL} />)
    const table = container.querySelector('table')!
    expect(table.querySelector('script, b, img')).toBeNull()
    expect(document.querySelectorAll('script').length).toBe(before)
    expect(table.querySelector('tbody td')?.textContent).toBe('<script>window.__x = 1</script>')
    expect(table.querySelectorAll('tbody td')[1].textContent).toBe('<b>grassetto</b> <img src=x onerror=alert(1)>')
    expect((window as unknown as { __x?: number }).__x).toBeUndefined()
  })
})

describe('note (CodeMirror)', () => {
  function mount(text: string, mode: 'live' | 'source' | 'read', anchor = 0) {
    const host = document.createElement('div')
    document.body.appendChild(host)
    const view = new EditorView({ parent: host, state: noteState(text, mode, false, new Compartment()) })
    // CodeMirror analizza a fette di tempo e finisce in background: sotto carico, al montaggio
    // l'albero può essere a metà (niente tabella ancora). Qui si vuole il risultato a parse finito.
    act(() => {
      forceParsing(view, text.length, 10_000)
      view.dispatch({ selection: { anchor } })
    })
    return { view, host }
  }

  it('Live: tabella vera; con il cursore dentro torna testo', () => {
    const { view, host } = mount(NOTE, 'live')
    expectFixtureTable(host.querySelector('[data-testid="md-table"]') as HTMLElement)
    expect(host.querySelector('.cm-content')?.textContent).not.toContain('| alfa |')
    const at = NOTE.indexOf('| beta')
    act(() => view.dispatch({ selection: { anchor: at + 3 } }))
    expect(host.querySelector('table')).toBeNull()
    expect(host.querySelector('.cm-content')?.textContent).toContain('| beta |')
    act(() => view.dispatch({ selection: { anchor: NOTE.length } }))
    expect(host.querySelector('table')).not.toBeNull()
    view.destroy()
    host.remove()
  })

  it('Lettura: tabella vera, anche col cursore sopra', () => {
    const { view, host } = mount(NOTE, 'read', NOTE.indexOf('| beta') + 3)
    expectFixtureTable(host.querySelector('[data-testid="md-table"]') as HTMLElement)
    view.destroy()
    host.remove()
  })

  it('Sorgente: restano i `|`', () => {
    const { view, host } = mount(NOTE, 'source', NOTE.length)
    expect(host.querySelector('table')).toBeNull()
    expect(host.querySelector('.cm-content')?.textContent).toContain('| alfa | `build` | 10 |')
    view.destroy()
    host.remove()
  })

  it('niente HTML iniettato nella tabella di una nota', () => {
    const { view, host } = mount(`# T\n\n${EVIL}\n`, 'read')
    const table = host.querySelector('table')!
    expect(table).not.toBeNull()
    expect(table.querySelector('script, b, img')).toBeNull()
    expect(table.querySelector('tbody td')?.textContent).toBe('<script>window.__x = 1</script>')
    view.destroy()
    host.remove()
  })

  it('nota in Live e in Lettura dal riquadro File, e lo stesso editor per il file accanto alla chat', async () => {
    const files = { 'note/costi.md': NOTE }
    const chats = [conversation('C1', P, [msg('M1', 'assistant', 'Guarda `note/costi.md`.')])]
    const be = fakeBackend(makeBoot(), chats, [], [], [], files)
    act(() => useApp.getState().init(makeBoot(), be.api))
    act(() => useFiles.getState().setApi(be.api))
    act(() => useWork.getState().setPane(P, 'files'))
    const { unmount } = render(<Shell />)
    act(() => useFiles.getState().openFile(P, 'note/costi.md'))
    const editor = () => document.querySelector('[data-testid="note-editor"][data-path="note/costi.md"]') as HTMLElement | null
    await waitFor(() => expect(editor()?.querySelector('[data-testid="md-table"]')).not.toBeNull())
    await waitFor(() => expect(editorOf(docKey(P, 'note/costi.md'))).toBeTruthy())
    const view = editorOf(docKey(P, 'note/costi.md'))!.view as EditorView
    act(() => view.dispatch({ selection: { anchor: 0 } }))
    expectFixtureTable(editor()!.querySelector('[data-testid="md-table"]') as HTMLElement)
    fireEvent.click(screen.getByRole('radio', { name: 'Lettura' }))
    await waitFor(() => expect(editor()?.querySelector('.cm-content')).toHaveAttribute('contenteditable', 'false'))
    expectFixtureTable(editor()!.querySelector('[data-testid="md-table"]') as HTMLElement)
    fireEvent.click(screen.getByRole('radio', { name: 'Sorgente' }))
    await waitFor(() => expect(editor()?.querySelector('table')).toBeNull())
    expect(editor()?.textContent).toContain('| gamma |')
    unmount()

    // Accanto alla chat: il link `note/costi.md` del messaggio apre lo stesso editor.
    resetStore()
    const be2 = fakeBackend(makeBoot(), chats, [], [], [], files)
    act(() => useApp.getState().init(makeBoot(), be2.api))
    act(() => useFiles.getState().setApi(be2.api))
    render(<Shell />)
    fireEvent.click(await screen.findByRole('button', { name: 'note/costi.md' }))
    const side = await screen.findByTestId('side-split')
    await waitFor(() => expect(within(side).getByTestId('note-editor').querySelector('[data-testid="md-table"]')).not.toBeNull())
    expectFixtureTable(within(side).getByTestId('note-editor').querySelector('[data-testid="md-table"]') as HTMLElement)
  })
})
