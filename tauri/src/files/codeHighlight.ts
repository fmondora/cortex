// Evidenziazione leggera del codice in sola lettura: commenti, stringhe, numeri e parole chiave
// riconosciuti a espressione regolare **solo sulle righe visibili**. Niente grammatiche per
// linguaggio (sarebbero dipendenze in più per una vista che non modifica): il colore aiuta a
// leggere, non deve essere perfetto.

import { type Range } from '@codemirror/state'
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate } from '@codemirror/view'

const KEYWORDS = new Set(
  (
    'abstract as async await break case catch class const continue crate def default defer del do elif else enum export extends extern false fn for from func ' +
    'function go guard if impl import in interface is let loop match mod module mut new nil none null package private protected pub public return self ' +
    'static struct super switch this throw throws trait true try type typeof undefined use var void where while with yield'
  ).split(' '),
)

const comment = Decoration.mark({ class: 'tok-comment' })
const string = Decoration.mark({ class: 'tok-string' })
const number = Decoration.mark({ class: 'tok-number' })
const keyword = Decoration.mark({ class: 'tok-keyword' })

/** Commento di riga per estensione (`#` o `//`; `--` per SQL). */
export function lineComment(path: string): string[] {
  const ext = path.slice(path.lastIndexOf('.') + 1).toLowerCase()
  if (['py', 'rb', 'sh', 'zsh', 'bash', 'toml', 'yaml', 'yml', 'r', 'pl', 'conf', 'ini', 'mk', 'make'].includes(ext) || path.endsWith('Makefile')) return ['#']
  if (ext === 'sql' || ext === 'lua') return ['--']
  if (['json', 'md', 'markdown', 'txt', 'csv', 'xml', 'html', 'svg'].includes(ext)) return []
  return ['//']
}

const TOKEN = /("(?:[^"\\]|\\.)*"?|'(?:[^'\\\n]|\\.)*'?|`(?:[^`\\]|\\.)*`?)|(\b\d[\d_]*(?:\.\d+)?(?:e[+-]?\d+)?\b|\b0x[\da-f]+\b)|([A-Za-z_]\w*)/gi

/** Token di una riga (posizioni relative alla riga). Esportata per i test. */
export function tokenize(line: string, comments: string[]): { from: number; to: number; kind: 'comment' | 'string' | 'number' | 'keyword' }[] {
  const out: { from: number; to: number; kind: 'comment' | 'string' | 'number' | 'keyword' }[] = []
  let cut = line.length
  // Il commento comincia al primo marcatore fuori da una stringa.
  for (const c of comments) {
    let quote: string | null = null
    for (let i = 0; i < line.length; i++) {
      const ch = line[i]
      if (quote) {
        if (ch === '\\') i++
        else if (ch === quote) quote = null
      } else if (ch === '"' || ch === "'" || ch === '`') quote = ch
      else if (line.startsWith(c, i) && i < cut) {
        cut = i
        break
      }
    }
  }
  const body = line.slice(0, cut)
  TOKEN.lastIndex = 0
  for (let m = TOKEN.exec(body); m; m = TOKEN.exec(body)) {
    const kind = m[1] ? 'string' : m[2] ? 'number' : KEYWORDS.has(m[3]) ? 'keyword' : null
    if (kind) out.push({ from: m.index, to: m.index + m[0].length, kind })
  }
  if (cut < line.length) out.push({ from: cut, to: line.length, kind: 'comment' })
  return out
}

const DECO = { comment, string, number, keyword }

function decorate(view: EditorView, comments: string[]): DecorationSet {
  const out: Range<Decoration>[] = []
  const doc = view.state.doc
  for (const { from, to } of view.visibleRanges) {
    for (let n = doc.lineAt(from).number, last = doc.lineAt(to).number; n <= last; n++) {
      const line = doc.line(n)
      // Righe lunghissime (minificati): si lasciano in pace.
      if (line.length > 2000) continue
      for (const t of tokenize(line.text, comments)) out.push(DECO[t.kind].range(line.from + t.from, line.from + t.to))
    }
  }
  return Decoration.set(out, true)
}

export function codeHighlight(path: string) {
  const comments = lineComment(path)
  return ViewPlugin.fromClass(
    class {
      decorations: DecorationSet
      constructor(view: EditorView) {
        this.decorations = decorate(view, comments)
      }
      update(u: ViewUpdate) {
        if (u.docChanged || u.viewportChanged) this.decorations = decorate(u.view, comments)
      }
    },
    { decorations: (v) => v.decorations },
  )
}
