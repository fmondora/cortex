// A message's text split into blocks (paragraphs, code, headings, lists, quotes, tables).
// While streaming, closed blocks are cached and not parsed again: each delta only looks at the text
// after the last closed block, and the open tail is shown as it is.

export type Block =
  | { kind: 'p'; text: string }
  | { kind: 'h'; level: number; text: string }
  | { kind: 'code'; lang: string; text: string }
  | { kind: 'list'; ordered: boolean; items: string[] }
  | { kind: 'quote'; text: string }
  | { kind: 'hr' }
  | { kind: 'table'; align: Align[]; head: string[]; rows: string[][] }

/** A column's alignment (row `:---`, `:---:`, `---:`); `null` = the default one. */
export type Align = 'left' | 'center' | 'right' | null

/** The cells of a GFM table row: leading and trailing `|` optional, `\|` stays a `|`. */
export function tableCells(line: string): string[] {
  let t = line.trim()
  if (t.startsWith('|')) t = t.slice(1)
  if (t.endsWith('|') && !t.endsWith('\\|')) t = t.slice(0, -1)
  const out: string[] = []
  let cur = ''
  for (let i = 0; i < t.length; i++) {
    const c = t[i]
    if (c === '\\' && t[i + 1] === '|') {
      cur += '|'
      i++
    } else if (c === '|') {
      out.push(cur.trim())
      cur = ''
    } else cur += c
  }
  out.push(cur.trim())
  return out
}

const DELIM_CELL = /^:?-+:?$/

/** The alignment row (`|---|:--:|`): the alignments, or `null` if it is not one. */
function delimiterRow(line: string): Align[] | null {
  if (!line.includes('-') || !/^[\s|:-]+$/.test(line)) return null
  const cells = tableCells(line)
  if (!cells.every((c) => DELIM_CELL.test(c))) return null
  // Without `|` at least a second column is needed (`--- | ---` yes, `---` no: that is a rule).
  if (!line.includes('|')) return null
  return cells.map((c) => (c.startsWith(':') && c.endsWith(':') ? 'center' : c.endsWith(':') ? 'right' : c.startsWith(':') ? 'left' : null))
}

/** A GFM table starting at `lines[0]` (header, alignment, rows), or `null`. */
function table(lines: string[]): Extract<Block, { kind: 'table' }> | null {
  if (lines.length < 2 || !lines[0].includes('|')) return null
  const align = delimiterRow(lines[1])
  if (!align) return null
  const head = tableCells(lines[0])
  // Tolerant: the columns are the header's; short rows are padded, long ones cut.
  const n = head.length
  const fit = (cells: string[]) => Array.from({ length: n }, (_, i) => cells[i] ?? '')
  return {
    kind: 'table',
    align: Array.from({ length: n }, (_, i) => align[i] ?? null),
    head,
    rows: lines.slice(2).filter((l) => l.trim()).map((l) => fit(tableCells(l))),
  }
}

/** Parse counter: the bench checks that closed blocks are parsed only once. */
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
  const t = table(lines)
  if (t) return t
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

/**
 * Like `parseBlock`, but a paragraph followed by a table with no blank line («Here:\n| a | b |\n|---|---|»)
 * becomes two blocks: the paragraph and the table. One parse per text block.
 */
export function parseBlocks(raw: string): Block[] {
  const lines = raw.split('\n')
  // A block that already starts with a table is a single table (even with `|---|` rows in the middle).
  if (!FENCE.test(lines[0]) && lines.length > 2 && !table(lines)) {
    for (let i = 1; i < lines.length - 1; i++) {
      if (lines[i].includes('|') && delimiterRow(lines[i + 1])) {
        const t = table(lines.slice(i))
        if (!t) break
        const before = parseBlock(lines.slice(0, i).join('\n'))
        return [before, t]
      }
    }
  }
  return [parseBlock(raw)]
}

/** Where the next closed block from `pos` ends: `[start, end, resume]` or `null`. */
function nextClosed(text: string, pos: number): [number, number, number] | null {
  let start = pos
  while (text[start] === '\n') start++
  if (start >= text.length) return null
  const lineEnd = text.indexOf('\n', start)
  const first = lineEnd === -1 ? text.slice(start) : text.slice(start, lineEnd)
  const fence = FENCE.exec(first)
  if (fence) {
    if (lineEnd === -1) return null
    // Closed only when the closing line is complete (followed by a newline).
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
  // A code block starting mid-paragraph closes the paragraph.
  const fenceInside = /\n {0,3}(```|~~~)/g
  fenceInside.lastIndex = start
  const f = fenceInside.exec(text)
  const fenceAt = f && (blank === -1 || f.index < blank) ? f.index : -1
  if (fenceAt !== -1) return [start, fenceAt, fenceAt + 1]
  if (blank === -1) return null
  return [start, blank, blank + 2]
}

/** Block cache of a growing message. One instance per message. */
export class BlockCache {
  private text = ''
  private end = 0
  private blocks: Block[] = []

  /** Closed blocks (same array if nothing changed) and the open tail. */
  update(text: string): { closed: Block[]; tail: string } {
    if (!text.startsWith(this.text.slice(0, this.end))) {
      // The text was replaced (a full block instead of deltas): start over.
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
      if (raw.trim()) (added ??= []).push(...parseBlocks(raw))
      this.end = resume
    }
    if (added) this.blocks = [...this.blocks, ...added]
    return { closed: this.blocks, tail: text.slice(this.end).replace(/^\n+/, '') }
  }
}

/** All blocks of a finished text. */
export function parseAll(text: string): Block[] {
  const c = new BlockCache()
  const { closed, tail } = c.update(text)
  return tail.trim() ? [...closed, ...parseBlocks(tail)] : closed
}

export type Inline = { kind: 'text' | 'code' | 'bold' | 'em'; text: string } | { kind: 'cite'; text: string; href: string }

/** T18d: the citation targets of a message, numbered by first appearance. */
export function citeNumbers(text: string): Map<string, number> {
  const out = new Map<string, number>()
  for (const m of text.matchAll(/\]\((cortex:[^)\s]+)\)/g)) if (!out.has(m[1])) out.set(m[1], out.size + 1)
  return out
}

/** Minimal inline formatting: `code`, **bold**, *italic*, T18d citations. No HTML. */
export function inline(text: string): Inline[] {
  const out: Inline[] = []
  // T18d: `[label](cortex:…)` is a citation (Cortex's knowledge references); other links stay text.
  const re = /`([^`\n]+)`|\[([^\]\n]{0,80})\]\((cortex:[^)\s]+)\)|\*\*([^*\n]+)\*\*|(?<![*\w])\*([^*\n]+)\*(?!\*)/g
  let last = 0
  for (let m = re.exec(text); m; m = re.exec(text)) {
    if (m.index > last) out.push({ kind: 'text', text: text.slice(last, m.index) })
    if (m[1] !== undefined) out.push({ kind: 'code', text: m[1] })
    else if (m[3] !== undefined) out.push({ kind: 'cite', text: m[2], href: m[3] })
    else if (m[4] !== undefined) out.push({ kind: 'bold', text: m[4] })
    else out.push({ kind: 'em', text: m[5] })
    last = m.index + m[0].length
  }
  if (last < text.length) out.push({ kind: 'text', text: text.slice(last) })
  return out
}
