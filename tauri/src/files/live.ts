// Live and Reading modes of notes: the markdown markers (`#`, `**`, `` ` ``, `[](…)`, `[[…]]`, `>`, `- `,
// `[ ]`, fences) disappear and the formatted text stays; on the cursor's line (Live only) they come back
// to be edited. Decorations are computed **only on the visible lines** (`view.visibleRanges`) and redone
// when the text, the viewport, the selection, the syntax tree or the area's notes change: a 2 MB note
// costs like a 2 kB one. Nothing here changes the text, except a click on a task's checkbox (one
// character, `[ ]` ↔ `[x]`, an edit like a key).
//
// T19b: bullets, task checkboxes, code blocks highlighted with their fences hidden unless the cursor is
// inside, `[[wikilinks]]` (resolved like Swift; unresolved ones dimmed) and classic links that open
// their note on click (⌘-click: a new tab; on the line being edited a plain click edits), front-matter
// as a quiet block.
//
// GFM tables (T9): they become a real table (block widget), with the cells parsed by the chat's
// parser (`chat/blocks.ts`) and written as text, never as HTML. A widget spanning several lines
// cannot come from a ViewPlugin: table positions live in a state field (searched only among the
// top-level blocks, quotes and lists included) and the decorations are derived from it and from the
// selection. In Live the table with the cursor becomes text again.
// This is the only piece that looks at the whole document (the top-level blocks, not the text): on
// the bench's 2 MB note, 0.35 ms median per key.

import { syntaxTree } from '@codemirror/language'
import { type EditorState, type Extension, Facet, type Range, StateEffect, StateField } from '@codemirror/state'
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate, WidgetType } from '@codemirror/view'
import { inline, parseBlock } from '../chat/blocks'
import { lineComment, tokenize } from './codeHighlight'
import { wikiParts } from './links'
import { modKey } from '../ui/platform'

const hide = Decoration.replace({})
const strong = Decoration.mark({ class: 'cm-strong' })
const em = Decoration.mark({ class: 'cm-em' })
const strike = Decoration.mark({ class: 'cm-strike' })
const icode = Decoration.mark({ class: 'cm-icode' })
const heading = [1, 2, 3, 4, 5, 6].map((n) => Decoration.line({ class: `cm-h cm-h${n}` }))
const quote = Decoration.line({ class: 'cm-quote' })
const fence = Decoration.line({ class: 'cm-fence' })
const fenceEdge = Decoration.line({ class: 'cm-fence cm-fence-edge' })
/** A fence line whose markers are hidden (the cursor is outside the block). */
const fenceEdgeHidden = Decoration.line({ class: 'cm-fence cm-fence-edge cm-fence-hidden' })
const frontLine = Decoration.line({ class: 'cm-frontmatter' })
const taskDone = Decoration.line({ class: 'cm-task-done' })
const TOK = {
  comment: Decoration.mark({ class: 'tok-comment' }),
  string: Decoration.mark({ class: 'tok-string' }),
  number: Decoration.mark({ class: 'tok-number' }),
  keyword: Decoration.mark({ class: 'tok-keyword' }),
}

class RuleWidget extends WidgetType {
  eq() {
    return true
  }
  toDOM() {
    const el = document.createElement('span')
    el.className = 'cm-hr'
    return el
  }
}
const rule = Decoration.replace({ widget: new RuleWidget() })

/** Text with the chat's inline formatting (`code`, bold, italic), no HTML. */
function inlineDom(parent: HTMLElement, text: string) {
  for (const p of inline(text)) {
    const el = p.kind === 'code' ? document.createElement('code') : p.kind === 'bold' ? document.createElement('strong') : p.kind === 'em' ? document.createElement('em') : null
    if (el) {
      el.textContent = p.text
      parent.appendChild(el)
    } else parent.appendChild(document.createTextNode(p.kind === 'cite' ? `[${p.text}](${p.href})` : p.text))
  }
}

/** A GFM table drawn as a `<table>`. */
export class TableWidget extends WidgetType {
  constructor(readonly src: string) {
    super()
  }
  eq(other: TableWidget) {
    return other.src === this.src
  }
  /** Rows × line height (plus the header): scrolling does not jump when it enters the viewport. */
  get estimatedHeight() {
    return (this.src.split('\n').length - 1) * 28 + 8
  }
  toDOM() {
    const wrap = document.createElement('div')
    wrap.className = 'md-table cm-table'
    wrap.dataset.testid = 'md-table'
    const b = parseBlock(this.src)
    if (b.kind !== 'table') {
      wrap.textContent = this.src
      return wrap
    }
    const table = document.createElement('table')
    const cell = (tag: 'th' | 'td', text: string, i: number) => {
      const el = document.createElement(tag)
      const a = b.align[i]
      if (a) el.style.textAlign = a
      inlineDom(el, text)
      return el
    }
    const thead = document.createElement('thead')
    const hr = document.createElement('tr')
    b.head.forEach((c, i) => hr.appendChild(cell('th', c, i)))
    thead.appendChild(hr)
    const tbody = document.createElement('tbody')
    for (const r of b.rows) {
      const tr = document.createElement('tr')
      r.forEach((c, i) => tr.appendChild(cell('td', c, i)))
      tbody.appendChild(tr)
    }
    table.append(thead, tbody)
    wrap.appendChild(table)
    return wrap
  }
  /** A click reaches the editor: in Live it moves the cursor into the table, which becomes text. */
  ignoreEvent() {
    return false
  }
}

type Span = { from: number; to: number }

/** The document's tables: only among blocks (no descent into paragraphs and inline text). */
function findTables(state: EditorState): Span[] {
  const out: Span[] = []
  syntaxTree(state).iterate({
    enter: (node) => {
      const n = node.name
      if (n === 'Table') {
        out.push({ from: node.from, to: node.to })
        return false
      }
      return n === 'Document' || n === 'Blockquote' || n === 'BulletList' || n === 'OrderedList' || n === 'ListItem'
    },
  })
  return out
}

const tableSpans = StateField.define<Span[]>({
  create: (state) => findTables(state),
  update(spans, tr) {
    if (tr.docChanged || syntaxTree(tr.state) !== syntaxTree(tr.startState)) return findTables(tr.state)
    return spans
  },
})

/** Table decorations: all of them in Reading; in Live not the one holding the cursor. */
function tableDecorations(state: EditorState, reveal: boolean): DecorationSet {
  const spans = state.field(tableSpans)
  if (spans.length === 0) return Decoration.none
  const doc = state.doc
  const out: Range<Decoration>[] = []
  for (const s of spans) {
    const from = doc.lineAt(s.from).from
    const to = doc.lineAt(s.to).to
    if (reveal && state.selection.ranges.some((r) => r.to >= from && r.from <= to)) continue
    // Inside a quote or a list the lines have a prefix: leave the text.
    if (from !== s.from) continue
    out.push(Decoration.replace({ widget: new TableWidget(doc.sliceString(from, to)), block: true }).range(from, to))
  }
  return Decoration.set(out, true)
}

function tables(reveal: boolean): Extension {
  // In Reading the selection does not matter: decorations are redone only when the tables change.
  return [tableSpans, EditorView.decorations.compute(reveal ? [tableSpans, 'selection'] : [tableSpans], (state) => tableDecorations(state, reveal))]
}

/** Is the table shown as text (in Live, with the cursor inside)? */
function tableRevealed(state: EditorState, reveal: boolean, from: number, to: number) {
  return reveal && state.selection.ranges.some((r) => r.to >= state.doc.lineAt(from).from && r.from <= state.doc.lineAt(to).to)
}

/* ---------- T19b: links, tasks, bullets, code fences ---------- */

/** What links need from the note's place: resolution against the area's notes, and opening. */
export type LinkContext = {
  /** The note a `[[target]]` leads to (`null`: unresolved). */
  wikilink(target: string): string | null
  /** The note a classic link's address leads to (`null`: external or unresolved). */
  href(href: string): string | null
  open(path: string, newTab: boolean): void
}
/** Given by the note editor (none in the benches: links are drawn, not resolved). */
export const linkContext = Facet.define<LinkContext, LinkContext | null>({ combine: (v) => v[0] ?? null })
/** The area's notes changed: resolved and unresolved links are redrawn. */
export const linksChanged = StateEffect.define<null>()

class BulletWidget extends WidgetType {
  eq() {
    return true
  }
  toDOM() {
    const el = document.createElement('span')
    el.className = 'cm-bullet'
    el.textContent = '•'
    return el
  }
}
const bullet = Decoration.replace({ widget: new BulletWidget() })

/** `[ ]` ↔ `[x]` at `pos` (the marker's start): one character, as an edit. False if not a task marker. */
export function toggleTaskAt(view: EditorView, pos: number): boolean {
  if (view.state.readOnly) return false
  const m = /^\[([ xX])\]$/.exec(view.state.sliceDoc(pos, pos + 3))
  if (!m) return false
  view.dispatch({
    changes: { from: pos + 1, to: pos + 2, insert: m[1] === ' ' ? 'x' : ' ' },
    userEvent: 'input.toggle',
  })
  return true
}

class TaskWidget extends WidgetType {
  constructor(
    readonly checked: boolean,
    readonly readOnly: boolean,
  ) {
    super()
  }
  /** Read-only is part of the identity: a box drawn in Reading is not reused, disabled, in Live. */
  eq(other: TaskWidget) {
    return other.checked === this.checked && other.readOnly === this.readOnly
  }
  toDOM(view: EditorView) {
    const box = document.createElement('input')
    box.type = 'checkbox'
    box.className = 'cm-task'
    box.checked = this.checked
    box.dataset.testid = 'task-box'
    box.setAttribute('aria-label', this.checked ? 'Done task' : 'Open task')
    if (this.readOnly) box.disabled = true
    // The editor does not move the cursor there; the text decides the box, not the click.
    box.addEventListener('mousedown', (e) => e.preventDefault())
    box.addEventListener('click', (e) => {
      e.preventDefault()
      toggleTaskAt(view, view.posAtDOM(box))
    })
    return box
  }
  ignoreEvent() {
    return true
  }
}
/** By read-only, then by checked. */
const TASK = [false, true].map((readOnly) => [false, true].map((checked) => Decoration.replace({ widget: new TaskWidget(checked, readOnly) })))

/** The opening fence when hidden: only the language, small. */
class FenceLabel extends WidgetType {
  constructor(readonly lang: string) {
    super()
  }
  eq(other: FenceLabel) {
    return other.lang === this.lang
  }
  toDOM() {
    const el = document.createElement('span')
    el.className = 'cm-fence-lang'
    el.textContent = this.lang
    return el
  }
  ignoreEvent() {
    return false
  }
}

/** Language names written after a fence → the comment markers of `codeHighlight` (by extension). */
const LANG_EXT: Record<string, string> = {
  python: 'py',
  ruby: 'rb',
  shell: 'sh',
  console: 'sh',
  yml: 'yaml',
  makefile: 'mk',
  text: 'txt',
  plaintext: 'txt',
}
const commentsOf = (lang: string) => (lang ? lineComment(`x.${LANG_EXT[lang.toLowerCase()] ?? lang.toLowerCase()}`) : [])

/** Lines touched by the selection: markers stay there (Live only). */
function activeLines(state: EditorState): Set<number> {
  const out = new Set<number>()
  for (const r of state.selection.ranges) {
    const a = state.doc.lineAt(r.from).number
    const b = state.doc.lineAt(r.to).number
    for (let n = a; n <= b; n++) out.add(n)
  }
  return out
}

export function liveDecorations(view: EditorView, reveal: boolean): DecorationSet {
  const { state } = view
  const doc = state.doc
  const ctx = state.facet(linkContext)
  const active = reveal ? activeLines(state) : new Set<number>()
  const isActive = (pos: number) => reveal && active.has(doc.lineAt(pos).number)
  const touched = (from: number, to: number) => reveal && state.selection.ranges.some((r) => r.to >= from && r.from <= to)
  const out: Range<Decoration>[] = []
  const tree = syntaxTree(state)
  for (const { from, to } of view.visibleRanges) {
    const firstVisible = doc.lineAt(from).number
    const lastVisible = doc.lineAt(to).number
    tree.iterate({
      from,
      to,
      enter: (node) => {
        const name = node.name
        if (name.startsWith('ATXHeading') || name.startsWith('SetextHeading')) {
          const level = Number(name.slice(name.startsWith('ATX') ? 10 : 13)) || 1
          out.push(heading[Math.min(level, 6) - 1].range(doc.lineAt(node.from).from))
          return
        }
        switch (name) {
          case 'Table':
            // Covered by the widget: no decorations inside, except when it becomes text.
            if (!tableRevealed(state, reveal, node.from, node.to) && doc.lineAt(node.from).from === node.from) return false
            return
          case 'FrontMatter': {
            const lo = Math.max(doc.lineAt(node.from).number, firstVisible)
            const hi = Math.min(doc.lineAt(node.to).number, lastVisible)
            for (let n = lo; n <= hi; n++) out.push(frontLine.range(doc.line(n).from))
            return false
          }
          case 'HeaderMark': {
            if (isActive(node.from)) return
            // The `#` and the space after it.
            const end = Math.min(node.to + (doc.sliceString(node.to, node.to + 1) === ' ' ? 1 : 0), doc.lineAt(node.from).to)
            if (end > node.from) out.push(hide.range(node.from, end))
            return
          }
          case 'StrongEmphasis':
            out.push(strong.range(node.from, node.to))
            return
          case 'Emphasis':
            out.push(em.range(node.from, node.to))
            return
          case 'Strikethrough':
            out.push(strike.range(node.from, node.to))
            return
          case 'InlineCode':
            out.push(icode.range(node.from, node.to))
            return
          case 'EmphasisMark':
          case 'StrikethroughMark':
            if (!isActive(node.from)) out.push(hide.range(node.from, node.to))
            return
          case 'CodeMark':
            // Only inline code backticks: fences are handled with their block.
            if (node.node.parent?.name === 'InlineCode' && !isActive(node.from)) out.push(hide.range(node.from, node.to))
            return
          case 'WikiLink': {
            const w = wikiParts(doc.sliceString(node.from, node.to))
            if (!w) return false
            const rendered = !isActive(node.from)
            const resolved = ctx ? ctx.wikilink(w.target) !== null : true
            const attributes: Record<string, string> = { 'data-wikilink': w.target }
            if (rendered) attributes['data-rendered'] = 'true'
            const mark = Decoration.mark({
              class: resolved ? 'cm-link cm-wikilink' : 'cm-link cm-wikilink cm-wikilink-missing',
              attributes,
            })
            if (!rendered) {
              out.push(mark.range(node.from, node.to))
              return false
            }
            out.push(hide.range(node.from, node.from + w.textFrom))
            if (w.textTo > w.textFrom) out.push(mark.range(node.from + w.textFrom, node.from + w.textTo))
            out.push(hide.range(node.from + w.textTo, node.to))
            return false
          }
          case 'Link': {
            const text = node.node.getChild('LinkMark')
            if (!text) return
            const url = node.node.getChild('URL')
            const attributes: Record<string, string> = {}
            if (url) attributes['data-href'] = doc.sliceString(url.from, url.to)
            const rendered = !isActive(node.from)
            if (rendered) attributes['data-rendered'] = 'true'
            out.push(Decoration.mark({ class: 'cm-link', attributes }).range(node.from, node.to))
            if (!rendered) return false
            // `[text](url)`: «text» stays. The marks and the address disappear.
            const marks = node.node.getChildren('LinkMark')
            // A link wrapping to the next line stays as it is: a replacement cannot span lines.
            if (marks.length >= 2 && doc.lineAt(node.from).number === doc.lineAt(node.to).number) {
              out.push(hide.range(marks[0].from, marks[0].to))
              out.push(hide.range(marks[1].from, node.to))
            }
            return false
          }
          case 'QuoteMark': {
            out.push(quote.range(doc.lineAt(node.from).from))
            if (isActive(node.from)) return
            const end = Math.min(node.to + (doc.sliceString(node.to, node.to + 1) === ' ' ? 1 : 0), doc.lineAt(node.from).to)
            out.push(hide.range(node.from, end))
            return
          }
          case 'ListMark': {
            if (isActive(node.from)) return
            const item = node.node.parent
            if (item?.parent?.name !== 'BulletList') return
            // A task's checkbox takes the bullet's place.
            if (item.getChild('Task')) {
              const end = Math.min(node.to + (doc.sliceString(node.to, node.to + 1) === ' ' ? 1 : 0), doc.lineAt(node.from).to)
              out.push(hide.range(node.from, end))
            } else out.push(bullet.range(node.from, node.to))
            return
          }
          case 'TaskMarker': {
            const checked = /x/i.test(doc.sliceString(node.from + 1, node.to - 1))
            if (checked) out.push(taskDone.range(doc.lineAt(node.from).from))
            if (!isActive(node.from)) out.push(TASK[state.readOnly ? 1 : 0][checked ? 1 : 0].range(node.from, node.to))
            return
          }
          case 'FencedCode': {
            const first = doc.lineAt(node.from)
            const last = doc.lineAt(node.to)
            const marks = node.node.getChildren('CodeMark')
            const closed = marks.length >= 2 && doc.lineAt(marks[marks.length - 1].from).number > first.number
            const editing = touched(first.from, last.to)
            const info = node.node.getChild('CodeInfo')
            const lang = info ? doc.sliceString(info.from, info.to) : ''
            const lo = Math.max(first.number, firstVisible)
            const hi = Math.min(last.number, lastVisible)
            const edge = editing ? fenceEdge : fenceEdgeHidden
            const comments = commentsOf(lang)
            for (let n = lo; n <= hi; n++) {
              const line = doc.line(n)
              const isEdge = n === first.number || (closed && n === last.number)
              out.push((isEdge ? edge : fence).range(line.from))
              if (isEdge) {
                if (!editing && line.length) out.push((n === first.number ? Decoration.replace({ widget: new FenceLabel(lang) }) : hide).range(line.from, line.to))
                continue
              }
              // Very long lines (minified): left alone.
              if (line.length > 2000) continue
              for (const t of tokenize(line.text, comments)) out.push(TOK[t.kind].range(line.from + t.from, line.from + t.to))
            }
            return false
          }
          case 'HorizontalRule':
            if (!isActive(node.from)) out.push(rule.range(node.from, node.to))
            return
        }
      },
    })
  }
  return Decoration.set(out, true)
}

/** Clicks on links: a rendered link opens its note (⌘: in a new tab); on the edited line only ⌘-click does. */
const linkClicks = EditorView.domEventHandlers({
  mousedown(e, view) {
    if (e.button !== 0) return false
    const el = (e.target as Element | null)?.closest?.('[data-wikilink],[data-href]') as HTMLElement | null
    if (!el || !view.contentDOM.contains(el)) return false
    if (!el.dataset.rendered && !modKey(e)) return false
    const ctx = view.state.facet(linkContext)
    if (!ctx) return false
    const path = el.dataset.wikilink !== undefined ? ctx.wikilink(el.dataset.wikilink) : ctx.href(el.dataset.href ?? '')
    // Unresolved (no create flow in v1) or external: the click just places the cursor.
    if (!path) return false
    e.preventDefault()
    const newTab = modKey(e)
    // After the event: opening may replace this very editor.
    queueMicrotask(() => ctx.open(path, newTab))
    return true
  },
})

/** The plugin: `reveal` (Live) shows the markers on the cursor's line; never in Reading. */
export function livePreview(reveal: boolean): Extension {
  return [tables(reveal), marks(reveal), linkClicks]
}

function marks(reveal: boolean) {
  return ViewPlugin.fromClass(
    class {
      decorations: DecorationSet
      constructor(view: EditorView) {
        this.decorations = liveDecorations(view, reveal)
      }
      update(u: ViewUpdate) {
        if (
          u.docChanged ||
          u.viewportChanged ||
          (reveal && u.selectionSet) ||
          syntaxTree(u.state) !== syntaxTree(u.startState) ||
          u.transactions.some((tr) => tr.effects.some((e) => e.is(linksChanged)))
        ) {
          this.decorations = liveDecorations(u.view, reveal)
        }
      }
    },
    { decorations: (v) => v.decorations },
  )
}
