// Modalità Live e Lettura delle note: i marcatori markdown (`#`, `**`, `` ` ``, `[](…)`, `>`)
// spariscono e resta il testo formattato; nella riga del cursore (solo Live) tornano visibili per
// modificarli. Le decorazioni si calcolano **solo sulle righe visibili** (`view.visibleRanges`) e
// si rifanno quando cambia il testo, il viewport, la selezione o l'albero sintattico: una nota da
// 2 MB costa come una da 2 kB.
//
// Tabelle GFM (T9): diventano una tabella vera (widget a blocco), con le celle analizzate dallo
// stesso parser della chat (`chat/blocks.ts`) e scritte come testo, mai come HTML. Un widget che
// prende più righe non può venire da un ViewPlugin: le posizioni delle tabelle stanno in un campo
// di stato (si cercano solo fra i blocchi di primo livello, citazioni ed elenchi compresi) e le
// decorazioni si ricavano da lì e dalla selezione. In Live la tabella con il cursore torna testo.
// Questo è l'unico pezzo che guarda tutto il documento (i blocchi di primo livello, non il testo):
// sulla nota da 2 MB del bench, 0,35 ms di mediana per tasto.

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

/** Testo con la formattazione in linea della chat (`codice`, grassetto, corsivo), senza HTML. */
function inlineDom(parent: HTMLElement, text: string) {
  for (const p of inline(text)) {
    const el = p.kind === 'code' ? document.createElement('code') : p.kind === 'bold' ? document.createElement('strong') : p.kind === 'em' ? document.createElement('em') : null
    if (el) {
      el.textContent = p.text
      parent.appendChild(el)
    } else parent.appendChild(document.createTextNode(p.text))
  }
}

/** Una tabella GFM disegnata come `<table>`. */
export class TableWidget extends WidgetType {
  constructor(readonly src: string) {
    super()
  }
  eq(other: TableWidget) {
    return other.src === this.src
  }
  /** Righe × altezza di riga (più l'intestazione): lo scorrimento non salta quando entra nel viewport. */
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
  /** Un clic arriva all'editor: in Live porta il cursore nella tabella, che torna testo. */
  ignoreEvent() {
    return false
  }
}

type Span = { from: number; to: number }

/** Le tabelle del documento: solo fra i blocchi (non si scende in paragrafi e testo in linea). */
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

/** Le decorazioni delle tabelle: tutte in Lettura; in Live non quella in cui sta il cursore. */
function tableDecorations(state: EditorState, reveal: boolean): DecorationSet {
  const spans = state.field(tableSpans)
  if (spans.length === 0) return Decoration.none
  const doc = state.doc
  const out: Range<Decoration>[] = []
  for (const s of spans) {
    const from = doc.lineAt(s.from).from
    const to = doc.lineAt(s.to).to
    if (reveal && state.selection.ranges.some((r) => r.to >= from && r.from <= to)) continue
    // Dentro una citazione o un elenco le righe hanno un prefisso: si lascia il testo.
    if (from !== s.from) continue
    out.push(Decoration.replace({ widget: new TableWidget(doc.sliceString(from, to)), block: true }).range(from, to))
  }
  return Decoration.set(out, true)
}

function tables(reveal: boolean): Extension {
  // In Lettura la selezione non conta: le decorazioni si rifanno solo quando cambiano le tabelle.
  return [tableSpans, EditorView.decorations.compute(reveal ? [tableSpans, 'selection'] : [tableSpans], (state) => tableDecorations(state, reveal))]
}

/** La tabella è mostrata come testo (in Live, con il cursore dentro)? */
function tableRevealed(state: EditorState, reveal: boolean, from: number, to: number) {
  return reveal && state.selection.ranges.some((r) => r.to >= state.doc.lineAt(from).from && r.from <= state.doc.lineAt(to).to)
}

/** Le righe toccate dalla selezione: lì i marcatori restano (solo in Live). */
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
            // Coperta dal widget: niente decorazioni dentro, salvo quando torna testo.
            if (!tableRevealed(state, reveal, node.from, node.to) && doc.lineAt(node.from).from === node.from) return false
            return
          case 'HeaderMark': {
            if (isActive(node.from)) return
            // Il `#` e lo spazio dopo.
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
            // Solo i backtick del codice in riga: le recinzioni restano come righe attenuate.
            if (node.node.parent?.name === 'InlineCode' && !isActive(node.from)) out.push(hide.range(node.from, node.to))
            return
          case 'Link': {
            const text = node.node.getChild('LinkMark')
            if (!text) return
            out.push(link.range(node.from, node.to))
            if (isActive(node.from)) return false
            // `[testo](url)`: resta «testo». I segni e l'indirizzo spariscono.
            const marks = node.node.getChildren('LinkMark')
            // Un link che va a capo resta com'è: una sostituzione non può attraversare le righe.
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

/** Il plugin: `reveal` (Live) mostra i marcatori nella riga del cursore; in Lettura mai. */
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
