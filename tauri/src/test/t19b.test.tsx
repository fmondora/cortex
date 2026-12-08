// T19b: the monospaced live-preview Markdown editor. Criteria 1 (the listed constructs rendered, the raw
// syntax back on the edited line), 2 (a task checkbox toggles the text; wikilinks open the resolved note,
// ⌘-click in a new tab, unresolved ones dimmed), 3 (WebView side of the round trip: the editor keeps every
// byte of the text, an unedited note is never written, a one-line edit sends only that line changed, with
// the format read), 4 (monospaced editor; family and size from Settings › Appearance apply at once).
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { forceParsing } from '@codemirror/language'
import { Compartment } from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import App, { Shell } from '../App'
import { applyEditorFont, clampEditorFontSize, editorFontStack } from '../files/editorFont'
import { buildIndex, resolveHref, resolveWikilink, wikiParts } from '../files/links'
import { linkContext, toggleTaskAt, type LinkContext } from '../files/live'
import { modeExtensions, noteState } from '../files/NoteEditor'
import { orderedPanes } from '../files/layout'
import { docKey, editorOf, useFiles } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { isAppSettings, type TextFormat } from '../ipc/types'
import { emptyState, fakeBackend, makeBoot, resetStore, THREE } from './helpers'

beforeEach(() => {
  cleanup()
  resetStore()
  document.documentElement.style.removeProperty('--editor-font')
  document.documentElement.style.removeProperty('--editor-size')
})

const NOTE = [
  '---', // 1
  'title: Front',
  'tags: [a, b]',
  '---',
  '# Heading one', // 5
  '',
  'Some **bold** and *italic* and `code` text.',
  '',
  '- bullet item',
  '1. ordered item', // 10
  '- [ ] open task',
  '- [x] done task',
  '',
  'See [the other](b.md) and [[Beta]] and [[Beta|the beta]] and [[Missing]].',
  '', // 15
  '`[[NotALink]]` stays code.',
  '',
  '```ts',
  'const answer = 42 // the answer',
  '```', // 20
  '',
  '| a | b |',
  '| --- | --- |',
  '| 1 | 2 |',
  '',
  'Last line.',
].join('\n')

const lineStart = (text: string, n: number) => text.split('\n').slice(0, n - 1).join('\n').length + (n > 1 ? 1 : 0)

function mount(text: string, mode: 'live' | 'read' | 'source', anchor: number, ctx?: LinkContext) {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const view = new EditorView({ parent: host, state: noteState(text, mode, false, new Compartment(), ctx ? linkContext.of(ctx) : []) })
  act(() => {
    forceParsing(view, text.length, 10_000)
    view.dispatch({ selection: { anchor } })
  })
  return { view, host, content: () => host.querySelector('.cm-content')?.textContent ?? '', line: (n: number) => host.querySelectorAll('.cm-line')[n - 1] as HTMLElement | undefined }
}

const ctxFor = (paths: Record<string, string>, open = vi.fn()): LinkContext => {
  const idx = buildIndex(Object.entries(paths).map(([path, title]) => ({ path, title })))
  return { wikilink: (t) => resolveWikilink(t, idx), href: (h) => resolveHref(h, 'a.md', idx), open }
}

describe('T19b live preview (criterion 1)', () => {
  it('renders headings, emphasis, lists, tasks, code, tables, links, wikilinks and front-matter off the edited line', () => {
    const { view, host, content } = mount(NOTE, 'live', NOTE.length, ctxFor({ 'b.md': 'Beta' }))
    const text = content()
    // Headings and emphasis: formatted, markers hidden.
    expect(host.querySelector('.cm-h1')?.textContent).toBe('Heading one')
    expect(host.querySelector('.cm-strong')?.textContent).toBe('bold')
    expect(host.querySelector('.cm-em')?.textContent).toBe('italic')
    expect(host.querySelector('.cm-icode')?.textContent).toBe('code')
    expect(text).not.toContain('**')
    expect(text).not.toContain('# Heading')
    // Lists: a bullet for `-`, the number stays; tasks as checkboxes, the done one quiet.
    expect(host.querySelectorAll('.cm-bullet')).toHaveLength(1)
    expect(text).toContain('1. ordered item')
    const boxes = host.querySelectorAll<HTMLInputElement>('[data-testid="task-box"]')
    expect([...boxes].map((b) => b.checked)).toEqual([false, true])
    expect(host.querySelectorAll('.cm-task-done')).toHaveLength(1)
    expect(text).not.toContain('[ ]')
    // Code block: highlighted, fences hidden (only the language shows).
    expect(host.querySelectorAll('.cm-fence-hidden')).toHaveLength(2)
    expect(host.querySelector('.cm-fence-lang')?.textContent).toBe('ts')
    expect(text).not.toContain('```')
    expect(host.querySelector('.tok-keyword')?.textContent).toBe('const')
    expect(host.querySelector('.tok-number')?.textContent).toBe('42')
    expect(host.querySelector('.tok-comment')?.textContent).toBe('// the answer')
    // Table (T9 widget).
    expect(host.querySelector('[data-testid="md-table"] table')).not.toBeNull()
    // Links: the text only; wikilinks resolved, the alias shown, the unresolved one dimmed.
    expect(host.querySelector('[data-href="b.md"]')?.textContent).toBe('the other')
    const wl = [...host.querySelectorAll<HTMLElement>('.cm-wikilink')]
    expect(wl.map((e) => [e.textContent, e.classList.contains('cm-wikilink-missing')])).toEqual([
      ['Beta', false],
      ['the beta', false],
      ['Missing', true],
    ])
    expect(text).not.toContain('[[Beta')
    // Code stays code, even with brackets.
    expect(text).toContain('[[NotALink]]')
    // Front-matter: a quiet block, not a rule and a setext heading.
    expect(host.querySelectorAll('.cm-frontmatter')).toHaveLength(4)
    expect(host.querySelector('.cm-h2')).toBeNull()
    expect(text).toContain('title: Front')
    view.destroy()
    host.remove()
  })

  it('shows the raw syntax on the line (or block) being edited', () => {
    const { view, host, line, content } = mount(NOTE, 'live', lineStart(NOTE, 5) + 3, ctxFor({ 'b.md': 'Beta' }))
    expect(line(5)?.textContent).toBe('# Heading one')
    expect(content()).not.toContain('**')
    act(() => view.dispatch({ selection: { anchor: lineStart(NOTE, 7) + 2 } }))
    expect(line(7)?.textContent).toBe('Some **bold** and *italic* and `code` text.')
    expect(line(5)?.textContent).toBe('Heading one')
    act(() => view.dispatch({ selection: { anchor: lineStart(NOTE, 11) + 2 } }))
    expect(line(11)?.textContent).toBe('- [ ] open task')
    expect(host.querySelectorAll('[data-testid="task-box"]')).toHaveLength(1)
    act(() => view.dispatch({ selection: { anchor: lineStart(NOTE, 14) + 2 } }))
    expect(line(14)?.textContent).toBe('See [the other](b.md) and [[Beta]] and [[Beta|the beta]] and [[Missing]].')
    // The cursor inside the code block: both fences come back.
    act(() => view.dispatch({ selection: { anchor: lineStart(NOTE, 19) + 2 } }))
    expect(host.querySelectorAll('.cm-fence-hidden')).toHaveLength(0)
    expect(line(18)?.textContent).toBe('```ts')
    expect(line(20)?.textContent).toBe('```')
    expect(host.querySelector('.tok-keyword')?.textContent).toBe('const')
    view.destroy()
    host.remove()
  })

  it('Reading renders everything, even on the cursor line; Source shows the text as it is', () => {
    const r = mount(NOTE, 'read', lineStart(NOTE, 11) + 2, ctxFor({ 'b.md': 'Beta' }))
    expect(r.host.querySelectorAll<HTMLInputElement>('[data-testid="task-box"]')).toHaveLength(2)
    // Read-only: the boxes are shown, not toggled.
    expect([...r.host.querySelectorAll<HTMLInputElement>('[data-testid="task-box"]')].every((b) => b.disabled)).toBe(true)
    r.view.destroy()
    r.host.remove()
    // Reading → Live in the same editor (the mode compartment): the boxes are drawn again, enabled.
    const slot = new Compartment()
    const host = document.createElement('div')
    document.body.appendChild(host)
    const view = new EditorView({ parent: host, state: noteState(NOTE, 'read', false, slot) })
    act(() => forceParsing(view, NOTE.length, 10_000))
    const boxes = () => [...host.querySelectorAll<HTMLInputElement>('[data-testid="task-box"]')]
    expect(boxes().map((b) => b.disabled)).toEqual([true, true])
    act(() => view.dispatch({ effects: slot.reconfigure(modeExtensions('live', false)), selection: { anchor: NOTE.length } }))
    expect(boxes().map((b) => b.disabled)).toEqual([false, false])
    view.destroy()
    host.remove()
    const s = mount(NOTE, 'source', 0)
    expect(s.content()).toContain('- [ ] open task')
    expect(s.content()).toContain('```ts')
    expect(s.host.querySelector('[data-testid="task-box"]')).toBeNull()
    s.view.destroy()
    s.host.remove()
  })

  it('wikilink syntax as Swift parses it', () => {
    expect(wikiParts('[[Note]]')).toMatchObject({ target: 'Note', heading: null, alias: null })
    expect(wikiParts('[[Note#Part|shown]]')).toMatchObject({ target: 'Note', heading: 'Part', alias: 'shown', textFrom: 12, textTo: 17 })
    expect(wikiParts('![[embed.png]]')).toMatchObject({ target: 'embed.png', open: 3 })
    expect(wikiParts('[[#only heading]]')).toBeNull()
    expect(wikiParts('[[a[b]]')).toBeNull()
  })
})

describe('T19b tasks and links (criterion 2)', () => {
  it('a click on the checkbox toggles `[ ]` ↔ `[x]` in the text, one character', () => {
    const text = '# T\n- [ ] one\n- [X] two\n'
    const { view, host } = mount(text, 'live', text.length)
    const box = () => host.querySelectorAll<HTMLInputElement>('[data-testid="task-box"]')
    act(() => void fireEvent.click(box()[0]))
    expect(view.state.doc.toString()).toBe('# T\n- [x] one\n- [X] two\n')
    act(() => void fireEvent.click(box()[1]))
    expect(view.state.doc.toString()).toBe('# T\n- [x] one\n- [ ] two\n')
    expect(box()[0].checked).toBe(true)
    expect(box()[1].checked).toBe(false)
    // Undo is one step per toggle.
    expect(toggleTaskAt(view, 0)).toBe(false)
    view.destroy()
    host.remove()
  })

  it('resolution as Swift: file stem, then path, then title, case-insensitive, in path order', () => {
    const idx = buildIndex([
      { path: 'z/Plan.md', title: 'Roadmap' },
      { path: 'a/plan.md', title: 'Plan A' },
      { path: 'docs/guide.md', title: 'The Guide' },
      { path: 'notes/readme.markdown', title: 'Readme' },
    ])
    expect(resolveWikilink('PLAN', idx)).toBe('a/plan.md')
    expect(resolveWikilink('plan.md', idx)).toBe('a/plan.md')
    expect(resolveWikilink('docs/guide', idx)).toBe('docs/guide.md')
    expect(resolveWikilink('z/plan', idx)).toBe('z/Plan.md')
    expect(resolveWikilink('roadmap', idx)).toBe('z/Plan.md')
    expect(resolveWikilink('the guide', idx)).toBe('docs/guide.md')
    expect(resolveWikilink('readme', idx)).toBe('notes/readme.markdown')
    expect(resolveWikilink('nowhere', idx)).toBeNull()
    // Classic links: relative to the note, with or without the extension; external ones are not notes.
    expect(resolveHref('guide.md', 'docs/a.md', idx)).toBe('docs/guide.md')
    expect(resolveHref('../a/plan.md#part', 'docs/a.md', idx)).toBe('a/plan.md')
    expect(resolveHref('../docs/guide', 'z/x.md', idx)).toBe('docs/guide.md')
    expect(resolveHref('<docs/guide.md> "Title"', 'top.md', idx)).toBe('docs/guide.md')
    expect(resolveHref('https://example.com/a.md', 'a.md', idx)).toBeNull()
    expect(resolveHref('../../outside.md', 'a.md', idx)).toBeNull()
  })

  const P = THREE[0].id
  const FILES = {
    'a.md': '# Alpha\n\nGo to [[Beta]], [[gamma note|third]], [the beta](b.md) or [[Nowhere]].\n\nEnd.\n',
    'b.md': '# Beta\n',
    'notes/c.md': '# Gamma note\n',
  }
  async function start() {
    const boot = makeBoot({ state: { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: 'files' } } } })
    const be = fakeBackend(boot, [], [], [], [], FILES)
    act(() => useApp.getState().init(boot, be.api))
    act(() => useFiles.getState().setApi(be.api))
    act(() => useWork.getState().setPane(P, 'files'))
    render(<Shell />)
    await act(() => useFiles.getState().loadTree(P))
    act(() => useFiles.getState().openFile(P, 'a.md'))
    await waitFor(() => expect(editorOf(docKey(P, 'a.md'))).toBeTruthy())
    const view = editorOf(docKey(P, 'a.md'))!.view as EditorView
    act(() => {
      forceParsing(view, view.state.doc.length, 10_000)
      view.dispatch({ selection: { anchor: view.state.doc.length } })
    })
    return { be, view }
  }
  const tabsShown = () => orderedPanes(useFiles.getState().layouts[P]).flatMap((p) => p.strip.items.map((t) => t.path))
  const activePath = () => {
    const l = useFiles.getState().layouts[P]
    const pane = l.panes.find((p) => p.id === l.active)!
    return pane.strip.items[pane.strip.active]?.path
  }
  const link = (text: string) => [...document.querySelectorAll<HTMLElement>('[data-testid="note-editor"] .cm-link')].find((e) => e.textContent === text)!

  it('a click on a wikilink opens the resolved note in the tab; ⌘-click in a new tab; unresolved does nothing', async () => {
    await start()
    expect(link('Nowhere').classList.contains('cm-wikilink-missing')).toBe(true)
    expect(link('Beta').classList.contains('cm-wikilink-missing')).toBe(false)
    // ⌘-click: a new tab, the note in it.
    await act(async () => {
      fireEvent.mouseDown(link('third'), { button: 0, metaKey: true })
      await Promise.resolve()
    })
    await waitFor(() => expect(tabsShown()).toEqual(['a.md', 'notes/c.md']))
    expect(activePath()).toBe('notes/c.md')
    // Back to a.md, an unresolved link: nothing opens.
    act(() => useFiles.getState().openFile(P, 'a.md'))
    await waitFor(() => expect(link('Nowhere')).toBeTruthy())
    await act(async () => {
      fireEvent.mouseDown(link('Nowhere'), { button: 0 })
      await Promise.resolve()
    })
    expect(activePath()).toBe('a.md')
    // A plain click: the note replaces a.md in its tab.
    const before = tabsShown().length
    await act(async () => {
      fireEvent.mouseDown(link('Beta'), { button: 0 })
      await Promise.resolve()
    })
    await waitFor(() => expect(activePath()).toBe('b.md'))
    expect(tabsShown().length).toBe(before)
  })

  it('a classic link to a note opens it too; links resolve again when the area changes', async () => {
    const { be } = await start()
    await act(async () => {
      fireEvent.mouseDown(link('the beta'), { button: 0, metaKey: true })
      await Promise.resolve()
    })
    await waitFor(() => expect(activePath()).toBe('b.md'))
    act(() => useFiles.getState().openFile(P, 'a.md'))
    await waitFor(() => expect(link('Nowhere')).toBeTruthy())
    expect(link('Nowhere').classList.contains('cm-wikilink-missing')).toBe(true)
    // A note «Nowhere» appears: the link is no longer dimmed.
    await act(() => be.api.createNote(P, '', 'blank', 'Nowhere', '# Nowhere\n').then(() => useFiles.getState().loadTree(P, true)))
    await waitFor(() => expect(link('Nowhere').classList.contains('cm-wikilink-missing')).toBe(false))
  })
})

describe('T19b round trip, WebView side (criterion 3)', () => {
  const P = THREE[0].id
  const FIXTURES: Record<string, string> = {
    'crlf.md': '# CRLF\r\n\r\nLine one\r\nLine two\r\n',
    'no-newline.md': '# No trailing newline\n\nMiddle\nLast line',
    'tabs.md': '# Tabs\n\n\tindented\n- a\t\tb\n\t\n',
    'trailing-spaces.md': '# Spaces  \n\nhard break  \nend   \n \n',
    'unicode.md': '# Unicode città 🙂\n\nnaïve — “quotes” 日本語\nZWJ 👩‍💻 é\n',
    'front-matter.md': '---\ntitle: Front\ntags: [a, b]\n---\n# Body\n\nText\n',
    'table.md': '| a | b |\n| --- | :-: |\n| 1 | 2 |\n| 3 | 4 |\n',
    'fence.md': 'Before\n\n```ts\nconst a = 1   \n\tconst b = 2\n```\nAfter\n',
    'tasks.md': '# Tasks\r\n- [ ] open\r\n- [x] done\r\n',
  }
  const lf = (t: string) => t.replace(/\r\n?/g, '\n')

  it('every fixture: the editor holds exactly the text (endings as \\n), in every mode', () => {
    for (const [name, text] of Object.entries(FIXTURES))
      for (const mode of ['live', 'read', 'source'] as const) {
        const { view, host } = mount(text, mode, 0)
        expect(view.state.doc.toString(), `${name} ${mode}`).toBe(lf(text))
        view.destroy()
        host.remove()
      }
  })

  it('opened and closed without edits: never written; one line edited: only that line differs, with the format read', async () => {
    const boot = makeBoot({ state: { ...emptyState(), location: { kind: 'project', id: P }, projects: { [P]: { pane: 'files' } } } })
    const be = fakeBackend(boot, [], [], [], [], FIXTURES)
    act(() => useApp.getState().init(boot, be.api))
    act(() => useFiles.getState().setApi(be.api))
    act(() => useWork.getState().setPane(P, 'files'))
    render(<Shell />)
    for (const name of Object.keys(FIXTURES)) {
      act(() => useFiles.getState().openFile(P, name))
      await waitFor(() => expect(editorOf(docKey(P, name))).toBeTruthy())
    }
    await act(() => useFiles.getState().flushAll())
    expect(be.api.writeNote).not.toHaveBeenCalled()
    // One line in the CRLF note.
    const name = 'tasks.md'
    act(() => useFiles.getState().openFile(P, name))
    await waitFor(() => expect(editorOf(docKey(P, name))).toBeTruthy())
    const view = editorOf(docKey(P, name))!.view as EditorView
    const at = view.state.doc.line(2).to
    act(() => view.dispatch({ changes: { from: at, insert: ' now' }, userEvent: 'input.type' }))
    await act(() => useFiles.getState().flushAll())
    expect(be.api.writeNote).toHaveBeenCalledTimes(1)
    // The fake's signature drops the format: read it from the call itself.
    const [, path, sent, , format] = vi.mocked(be.api.writeNote).mock.calls[0] as unknown as [string, string, string, string | null, TextFormat]
    expect(path).toBe(name)
    const before = lf(FIXTURES[name]).split('\n')
    const after = sent.split('\n')
    expect(after.length).toBe(before.length)
    expect(after.map((l, i) => (l === before[i] ? null : i)).filter((i) => i !== null)).toEqual([1])
    expect(after[1]).toBe('- [ ] open now')
    // Rust writes it back in the style read (CRLF): `files/doc.rs`, `tests/t19b_editor.rs`.
    expect(format).toMatchObject({ newline: 'crlf' })
  })
})

describe('T19b font (criterion 4)', () => {
  it('monospaced by default: the editor theme reads the variables, the stack ends in monospace', () => {
    const { view, host } = mount('# Mono\n', 'live', 0)
    const css = [...document.querySelectorAll('style')].map((s) => s.textContent).join('\n')
    expect(css).toContain('var(--editor-font, var(--mono-font))')
    expect(css).toContain('var(--editor-size, 14px)')
    view.destroy()
    host.remove()
    expect(editorFontStack('ui-monospace')).toMatch(/^ui-monospace, .*monospace$/)
    expect(editorFontStack('Menlo')).toMatch(/^"Menlo", ui-monospace, .*monospace$/)
    expect(editorFontStack('Bad"; } body { x')).toBe('"Bad body x", ui-monospace, "SF Mono", SFMono-Regular, Menlo, Consolas, monospace')
    expect([clampEditorFontSize(5), clampEditorFontSize(30), clampEditorFontSize(15.4), clampEditorFontSize(NaN)]).toEqual([11, 24, 15, 14])
    expect(isAppSettings(useApp.getState().settings)).toBe(true)
  })

  it('Settings › Appearance: family and size apply at once to every open editor and are saved', async () => {
    const be = fakeBackend()
    render(<App api={be.api} />)
    await screen.findAllByTestId('project-tile')
    // Two open editors (not through the store: the measure is what matters here).
    const a = mount('# A\n', 'live', 0)
    const b = mount('# B\n', 'live', 0)
    const ua = (await import('../state/files')).registerEditor('x:a.md', { getText: () => '', replace: () => {}, seq: () => 0, view: a.view })
    const ub = (await import('../state/files')).registerEditor('x:b.md', { getText: () => '', replace: () => {}, seq: () => 0, view: b.view })
    const ma = vi.spyOn(a.view, 'requestMeasure')
    const mb = vi.spyOn(b.view, 'requestMeasure')
    const root = document.documentElement.style
    await waitFor(() => expect(root.getPropertyValue('--editor-font')).toMatch(/^ui-monospace/))
    expect(root.getPropertyValue('--editor-size')).toBe('14px')

    fireEvent.click(screen.getByTitle('Settings'))
    const dialog = screen.getByRole('dialog', { name: 'Settings' })
    const group = within(dialog).getByRole('group', { name: 'Editor' })
    fireEvent.change(within(group).getByRole('combobox', { name: 'Editor font' }), { target: { value: 'Menlo' } })
    expect(root.getPropertyValue('--editor-font')).toMatch(/^"Menlo", /)
    expect(be.api.setSettings).toHaveBeenCalledWith({ editorFont: 'Menlo' })
    expect(ma).toHaveBeenCalled()
    expect(mb).toHaveBeenCalled()

    fireEvent.change(within(group).getByRole('spinbutton', { name: 'Editor font size' }), { target: { value: '18' } })
    expect(root.getPropertyValue('--editor-size')).toBe('18px')
    expect(be.api.setSettings).toHaveBeenCalledWith({ editorFontSize: 18 })
    // Out of range: ignored.
    fireEvent.change(within(group).getByRole('spinbutton', { name: 'Editor font size' }), { target: { value: '40' } })
    expect(root.getPropertyValue('--editor-size')).toBe('18px')

    // A custom family, typed.
    fireEvent.change(within(group).getByRole('combobox', { name: 'Editor font' }), { target: { value: 'custom' } })
    const input = within(group).getByRole('textbox', { name: 'Custom font family' })
    fireEvent.change(input, { target: { value: 'JetBrains Mono' } })
    fireEvent.blur(input)
    expect(root.getPropertyValue('--editor-font')).toMatch(/^"JetBrains Mono", ui-monospace/)
    expect(useApp.getState().settings.editorFont).toBe('JetBrains Mono')
    expect(within(group).getByTestId('editor-font-preview').style.fontFamily).toContain('JetBrains Mono')

    // Same values again: nothing to measure.
    ma.mockClear()
    applyEditorFont('JetBrains Mono', 18)
    expect(ma).not.toHaveBeenCalled()
    ua()
    ub()
    a.view.destroy()
    b.view.destroy()
  })
})
