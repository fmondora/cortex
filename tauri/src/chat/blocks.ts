// Testo di un messaggio diviso in blocchi (paragrafi, codice, titoli, elenchi, citazioni).
// Durante lo streaming i blocchi già chiusi stanno in cache e non si rianalizzano: a ogni delta si
// guarda solo il testo dopo l'ultimo blocco chiuso, e la coda aperta si mostra così com'è.

export type Block =
  | { kind: 'p'; text: string }
  | { kind: 'h'; level: number; text: string }
  | { kind: 'code'; lang: string; text: string }
  | { kind: 'list'; ordered: boolean; items: string[] }
  | { kind: 'quote'; text: string }
  | { kind: 'hr' }

/** Contatore delle analisi: il bench verifica che i blocchi chiusi si analizzino una volta sola. */
export const parserStats = { calls: 0 }

const FENCE = /^ {0,3}(```|~~~)\s*([\w+#.-]*)\s*$/

export function parseBlock(raw: string): Block {
  parserStats.calls++
  const lines = raw.split('\n')
  const fence = FENCE.exec(lines[0])
  if (fence) {
    const body = lines.slice(1)
    if (body.length > 0 && FENCE.exec(body[body.length - 1])?.[1] === fence[1]) body.pop()
    return { kind: 'code', lang: fence[2], text: body.join('\n') }
  }
  const h = /^(#{1,6})\s+(.*)$/.exec(raw)
  if (h && lines.length === 1) return { kind: 'h', level: h[1].length, text: h[2] }
  if (/^ {0,3}([-*_])( *\1){2,} *$/.test(raw)) return { kind: 'hr' }
  if (lines.every((l) => /^\s*>/.test(l))) return { kind: 'quote', text: lines.map((l) => l.replace(/^\s*> ?/, '')).join('\n') }
  const bullet = /^\s*[-*+]\s+/
  const number = /^\s*\d+[.)]\s+/
  for (const [re, ordered] of [
    [bullet, false],
    [number, true],
  ] as const) {
    if (re.test(lines[0])) {
      const items: string[] = []
      let ok = true
      for (const l of lines) {
        if (re.test(l)) items.push(l.replace(re, ''))
        else if (/^\s+\S/.test(l) && items.length) items[items.length - 1] += '\n' + l.trim()
        else {
          ok = false
          break
        }
      }
      if (ok) return { kind: 'list', ordered, items }
    }
  }
  return { kind: 'p', text: raw }
}

/** Dove finisce il prossimo blocco chiuso a partire da `pos`: `[inizio, fine, ripresa]` o `null`. */
function nextClosed(text: string, pos: number): [number, number, number] | null {
  let start = pos
  while (text[start] === '\n') start++
  if (start >= text.length) return null
  const lineEnd = text.indexOf('\n', start)
  const first = lineEnd === -1 ? text.slice(start) : text.slice(start, lineEnd)
  const fence = FENCE.exec(first)
  if (fence) {
    if (lineEnd === -1) return null
    // Chiuso solo quando la riga di chiusura è completa (seguita da a capo).
    let from = lineEnd + 1
    for (;;) {
      const nl = text.indexOf('\n', from)
      if (nl === -1) return null
      const line = text.slice(from, nl)
      if (FENCE.exec(line)?.[1] === fence[1]) return [start, nl, nl + 1]
      from = nl + 1
    }
  }
  const blank = text.indexOf('\n\n', start)
  // Un blocco di codice che comincia a metà paragrafo chiude il paragrafo.
  const fenceInside = /\n {0,3}(```|~~~)/g
  fenceInside.lastIndex = start
  const f = fenceInside.exec(text)
  const fenceAt = f && (blank === -1 || f.index < blank) ? f.index : -1
  if (fenceAt !== -1) return [start, fenceAt, fenceAt + 1]
  if (blank === -1) return null
  return [start, blank, blank + 2]
}

/** Cache dei blocchi di un messaggio che cresce. Un'istanza per messaggio. */
export class BlockCache {
  private text = ''
  private end = 0
  private blocks: Block[] = []

  /** Blocchi chiusi (stesso array se non è cambiato niente) e coda aperta. */
  update(text: string): { closed: Block[]; tail: string } {
    if (!text.startsWith(this.text.slice(0, this.end))) {
      // Il testo è stato sostituito (blocco completo al posto dei delta): si riparte.
      this.end = 0
      this.blocks = []
    }
    this.text = text
    let added: Block[] | null = null
    for (;;) {
      const next = nextClosed(text, this.end)
      if (!next) break
      const [s, e, resume] = next
      const raw = text.slice(s, e)
      if (raw.trim()) (added ??= []).push(parseBlock(raw))
      this.end = resume
    }
    if (added) this.blocks = [...this.blocks, ...added]
    return { closed: this.blocks, tail: text.slice(this.end).replace(/^\n+/, '') }
  }
}

/** Tutti i blocchi di un testo finito. */
export function parseAll(text: string): Block[] {
  const c = new BlockCache()
  const { closed, tail } = c.update(text)
  return tail.trim() ? [...closed, parseBlock(tail)] : closed
}

export type Inline = { kind: 'text' | 'code' | 'bold' | 'em'; text: string }

/** Formattazione in linea minima: `codice`, **grassetto**, *corsivo*. Niente HTML. */
export function inline(text: string): Inline[] {
  const out: Inline[] = []
  const re = /`([^`\n]+)`|\*\*([^*\n]+)\*\*|(?<![*\w])\*([^*\n]+)\*(?!\*)/g
  let last = 0
  for (let m = re.exec(text); m; m = re.exec(text)) {
    if (m.index > last) out.push({ kind: 'text', text: text.slice(last, m.index) })
    if (m[1] !== undefined) out.push({ kind: 'code', text: m[1] })
    else if (m[2] !== undefined) out.push({ kind: 'bold', text: m[2] })
    else out.push({ kind: 'em', text: m[3] })
    last = m.index + m[0].length
  }
  if (last < text.length) out.push({ kind: 'text', text: text.slice(last) })
  return out
}
