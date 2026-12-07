// Live and Reading modes of notes: the markdown markers (`#`, `**`, `` ` ``, `[](…)`, `>`) disappear
// and the formatted text stays; on the cursor's line (Live only) they come back to be edited.
// Decorations are computed **only on the visible lines** (`view.visibleRanges`) and redone when the
// text, the viewport, the selection or the syntax tree changes: a 2 MB note costs like a 2 kB one.
//
// GFM tables (T9): they become a real table (block widget), with the cells parsed by the chat's
// parser (`chat/blocks.ts`) and written as text, never as HTML. A widget spanning several lines
// cannot come from a ViewPlugin: table positions live in a state field (searched only among the
// top-level blocks, quotes and lists included) and the decorations are derived from it and from the
// selection. In Live the table with the cursor becomes text again.
// This is the only piece that looks at the whole document (the top-level blocks, not the text): on
// the bench's 2 MB note, 0.35 ms median per key.

import { syntaxTree } from '@codemirror/language'
import { type EditorState, type Extension, type Range, StateField } from '@codemirror/state'
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate, WidgetType } from '@codemirror/view'
import { inline, parseBlock } from '../chat/blocks'

const hide = Decoration.replace({})
const strong = Decoration.mark({ class: 'cm-strong' })
const em = Decoration.mark({ class: 'cm-em' })
const strike = Decoration.mark({ class: 'cm-strike' })
const icode = Decoration.mark({ class: 'cm-icode' })
const link = Decoration.mark({ class: 'cm-link' })
const heading = [1, 2, 3, 4, 5, 6].map((n) => Decoration.line({ class: `cm-h cm-h${n}` }))
const quote = Decoration.line({ class: 'cm-quote' })
const fence = Decoration.line({ class: 'cm-fence' })
const fenceEdge = Decoration.line({ class: 'cm-fence cm-fence-edge' })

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
  const active = reveal ? activeLines(state) : new Set<number>()
  const isActive = (pos: number) => reveal && active.has(doc.lineAt(pos).number)
  const out: Range<Decoration>[] = []
  const tree = syntaxTree(state)
  for (const { from, to } of view.visibleRanges) {
    tree.iterate({
      from,
      to,
      enter: (node) => {
        const name = node.name
        if (name.startsWith('ATXHeading')) {
          const level = Number(name.slice(10)) || 1
          out.push(heading[Math.min(level, 6) - 1].range(doc.lineAt(node.from).from))
          return
        }
        switch (name) {
          case 'Table':
            // Covered by the widget: no decorations inside, except when it becomes text.
            if (!tableRevealed(state, reveal, node.from, node.to) && doc.lineAt(node.from).from === node.from) return false
            return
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
            // Only inline code backticks: fences stay as dimmed lines.
            if (node.node.parent?.name === 'InlineCode' && !isActive(node.from)) out.push(hide.range(node.from, node.to))
            return
          case 'Link': {
            const text = node.node.getChild('LinkMark')
            if (!text) return
            out.push(link.range(node.from, node.to))
            if (isActive(node.from)) return false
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
          case 'FencedCode': {
            const first = doc.lineAt(node.from).number
            const last = doc.lineAt(node.to).number
            const lo = Math.max(first, doc.lineAt(from).number)
            const hi = Math.min(last, doc.lineAt(to).number)
            for (let n = lo; n <= hi; n++) out.push((n === first || n === last ? fenceEdge : fence).range(doc.line(n).from))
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

/** The plugin: `reveal` (Live) shows the markers on the cursor's line; never in Reading. */
export function livePreview(reveal: boolean): Extension {
  return [tables(reveal), marks(reveal)]
}

function marks(reveal: boolean) {
  return ViewPlugin.fromClass(
    class {
      decorations: DecorationSet
      constructor(view: EditorView) {
        this.decorations = liveDecorations(view, reveal)
      }
      update(u: ViewUpdate) {
        if (u.docChanged || u.viewportChanged || (reveal && u.selectionSet) || syntaxTree(u.state) !== syntaxTree(u.startState)) {
          this.decorations = liveDecorations(u.view, reveal)
        }
      }
    },
    { decorations: (v) => v.decorations },
  )
}
