// Modalità Live e Lettura delle note: i marcatori markdown (`#`, `**`, `` ` ``, `[](…)`, `>`)
// spariscono e resta il testo formattato; nella riga del cursore (solo Live) tornano visibili per
// modificarli. Le decorazioni si calcolano **solo sulle righe visibili** (`view.visibleRanges`) e
// si rifanno quando cambia il testo, il viewport, la selezione o l'albero sintattico: una nota da
// 2 MB costa come una da 2 kB.

import { syntaxTree } from '@codemirror/language'
import { type EditorState, type Range } from '@codemirror/state'
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate, WidgetType } from '@codemirror/view'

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
export function livePreview(reveal: boolean) {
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
