// T10b §2: finding in the terminal what you wrote.
//
// - Shell: the OSC 133 sequences of the integration (Rust, `terminal/shell_integration.rs`). `A`/`B`
//   mark the prompt line, `C` says the command started (the mark becomes real), `D;<code>` that it
//   ended: with a code other than 0 the mark is an error. An empty Enter (A without C) leaves nothing.
// - Claude, fallback (T10a step zero, point 6 not confirmed): the lines the TUI prints as a user
//   message (`❯ ` at the start of the line, outside the input box between two `─` lines). Heuristic:
//   if after a `UserPromptSubmit` (T10a hook, `promptSubmitted` activity) no new line showed up, it
//   turns off in that terminal.
// - Each mark is a bar on the left in the accent color (error: `danger`), with xterm decorations,
//   plus a tick in the ruler next to the scrollbar.
// - ⌘↑/⌘↓ jump to the previous or next mark; «only mine» searches only the lines with a mark.
// - Links: the text of OSC 8 links and of recognized URLs takes the accent color.

import type { IDecoration, IDisposable, IMarker, Terminal } from '@xterm/xterm'

export type MarkKind = 'shell' | 'claude'
export type Mark = { marker: IMarker; kind: MarkKind; error: boolean; deco: IDecoration | undefined }
export type MarkColors = { accent: string; danger: string }
/** Claude fallback: off (not Claude), on, turned off by itself (no line found). */
export type ClaudeEcho = 'off' | 'on' | 'disabled'

export const USER_PREFIX = '❯ '
/** After `promptSubmitted`, how long to wait before checking whether the `❯ ` line showed up. */
export const ECHO_GRACE_MS = 600
const SCAN_DELAY_MS = 80
const MAX_LINK_DECORATIONS = 300

const RULE = /^[\s─━╌╍┄┅╭╮╰╯│┃|]*$/
const isRule = (t: string) => RULE.test(t) && /[─━╌╍┄┅]/.test(t)

/** Is a line of Claude's TUI one of your messages? (prefix `❯ `, not in the input box). */
export function isUserLine(text: string, prev: string, next: string): boolean {
  if (!text.startsWith(USER_PREFIX) || text.slice(USER_PREFIX.length).trim() === '') return false
  return !isRule(prev) && !isRule(next)
}

/** The mark to jump to: the nearest before (`-1`) or after (`1`) `ref`. */
export function navTarget(lines: number[], ref: number, dir: -1 | 1): number | null {
  let best: number | null = null
  for (const l of lines) {
    if (dir < 0 && l < ref && (best === null || l > best)) best = l
    if (dir > 0 && l > ref && (best === null || l < best)) best = l
  }
  return best
}

/** «Only mine»: the next marked line containing `q` (case-insensitive), after or before `from`. */
export function findInLines(rows: { line: number; text: string }[], q: string, from: number | null, dir: -1 | 1): { line: number; col: number } | null {
  const needle = q.toLowerCase()
  if (!needle) return null
  const hits = rows
    .map((r) => ({ line: r.line, col: r.text.toLowerCase().indexOf(needle) }))
    .filter((h) => h.col >= 0)
    .sort((a, b) => a.line - b.line)
  if (hits.length === 0) return null
  if (from === null) return dir > 0 ? hits[0] : hits[hits.length - 1]
  const next = dir > 0 ? hits.find((h) => h.line > from) : [...hits].reverse().find((h) => h.line < from)
  return next ?? (dir > 0 ? hits[0] : hits[hits.length - 1])
}

const URL = /https?:\/\/[^\s<>"'`│┃]+[^\s<>"'`│┃.,;:!?)\]]/g

/** A terminal's marks (one per xterm instance). */
export class Marks {
  private marks: Mark[] = []
  private pending: IMarker | null = null
  private current: Mark | null = null
  private nav: number | null = null
  private found: number | null = null
  private links: { marker: IMarker; x: number; deco: IDecoration | undefined }[] = []
  private osc8: { line: number; x: number } | null = null
  private disposables: IDisposable[] = []
  private scanTimer: ReturnType<typeof setTimeout> | null = null
  private linesSinceScan = 0
  private scannedTo = 0
  private atLastSubmit = 0
  claude: ClaudeEcho = 'off'
  /** Shell marks on (Settings › Terminal). */
  shellMarks = true
  /** Called when the Claude fallback turns itself off (for the notice in the view). */
  onClaudeDisabled: (() => void) | null = null
  /** Marks changed (for the view: counts, search bar). */
  onChange: (() => void) | null = null

  constructor(
    private term: Terminal,
    private colors: () => MarkColors,
  ) {
    const parser = term.parser
    this.disposables.push(
      parser.registerOscHandler(133, (data) => {
        this.osc133(data)
        return true
      }),
      parser.registerOscHandler(8, (data) => {
        this.oscLink(data)
        return false // xterm keeps handling the link
      }),
      term.onLineFeed(() => this.linesSinceScan++),
      term.onWriteParsed(() => this.scheduleScan()),
      term.onData(() => {
        this.nav = null
      }),
    )
  }

  setProgram(program: string | null) {
    if (program === 'claude') {
      if (this.claude === 'off') this.claude = 'on'
    } else this.claude = 'off'
  }

  /* ---------- Shell (OSC 133) ---------- */

  private line(): number {
    const b = this.term.buffer.active
    return b.baseY + b.cursorY
  }

  private osc133(data: string) {
    if (!this.shellMarks) return
    const [cmd, code] = data.split(';')
    switch (cmd) {
      case 'A':
      case 'B': {
        // B (end of the prompt) is the line where you type: it replaces A (multi-line prompt).
        this.pending?.dispose()
        this.pending = this.term.registerMarker(0) ?? null
        break
      }
      case 'C': {
        const m = this.pending
        this.pending = null
        if (m && !m.isDisposed) this.current = this.add(m, 'shell')
        break
      }
      case 'D': {
        const c = this.current
        this.current = null
        if (c && code !== undefined && code !== '' && code !== '0') this.setError(c, true)
        break
      }
    }
  }

  /* ---------- Segni ---------- */

  private add(marker: IMarker, kind: MarkKind): Mark {
    const mark: Mark = { marker, kind, error: false, deco: undefined }
    const { accent } = this.colors()
    mark.deco = this.term.registerDecoration({ marker, x: 0, width: 1, overviewRulerOptions: { color: accent, position: 'left' } })
    mark.deco?.onRender((el) => {
      el.classList.add('cortex-mark')
      el.classList.toggle('is-error', mark.error)
      el.dataset.kind = kind
      // Claude redraws: if the line is no longer one of your messages, the bar is not shown.
      if (kind === 'claude') el.classList.toggle('is-stale', !this.text(marker.line).startsWith(USER_PREFIX))
    })
    marker.onDispose(() => {
      this.marks = this.marks.filter((m) => m !== mark)
      this.onChange?.()
    })
    this.marks.push(mark)
    this.onChange?.()
    return mark
  }

  private setError(mark: Mark, error: boolean) {
    mark.error = error
    mark.deco?.element?.classList.toggle('is-error', error)
    if (mark.deco) mark.deco.options.overviewRulerOptions = { color: error ? this.colors().danger : this.colors().accent, position: 'left' }
    this.onChange?.()
  }

  /** The live marks, from the top. */
  list(kind?: MarkKind): Mark[] {
    return this.marks.filter((m) => !m.marker.isDisposed && m.marker.line >= 0 && (!kind || m.kind === kind)).sort((a, b) => a.marker.line - b.marker.line)
  }

  /** New colors (theme change): the ruler ticks. The bars follow the CSS. */
  recolor() {
    const { accent, danger } = this.colors()
    for (const m of this.marks) if (m.deco) m.deco.options.overviewRulerOptions = { color: m.error ? danger : accent, position: 'left' }
  }

  /* ---------- Claude (fallback) and links: scanning the new lines ---------- */

  private text(line: number): string {
    return this.term.buffer.active.getLine(line)?.translateToString(true) ?? ''
  }

  private scheduleScan() {
    if (this.scanTimer) return
    this.scanTimer = setTimeout(() => {
      this.scanTimer = null
      this.scan()
    }, SCAN_DELAY_MS)
  }

  /** Looks at the lines arrived since last time (plus the screen, which the TUI redraws). */
  scan() {
    const b = this.term.buffer.active
    const end = b.length
    const back = Math.max(this.linesSinceScan, end - this.scannedTo) + this.term.rows
    const from = Math.max(0, end - back)
    this.linesSinceScan = 0
    this.scannedTo = end
    const claude = this.claude === 'on' && b.type === 'normal'
    const known = new Set(this.list('claude').map((m) => m.marker.line))
    for (let i = from; i < end; i++) {
      const line = b.getLine(i)
      if (!line) continue
      const text = line.translateToString(true)
      if (claude && !known.has(i) && isUserLine(text, this.text(i - 1), this.text(i + 1))) {
        const m = this.term.registerMarker(i - (b.baseY + b.cursorY))
        if (m) this.add(m, 'claude')
      }
      if (text.includes('://')) this.colorUrls(i, line)
    }
  }

  private colorUrls(i: number, line: NonNullable<ReturnType<Terminal['buffer']['active']['getLine']>>) {
    // Text indexes → columns (wide characters take two cells).
    let text = ''
    const col: number[] = []
    for (let x = 0; x < line.length; x++) {
      const cell = line.getCell(x)
      if (!cell || cell.getWidth() === 0) continue
      const ch = cell.getChars() || ' '
      for (let k = 0; k < ch.length; k++) col.push(x)
      text += ch
    }
    const b = this.term.buffer.active
    for (const m of text.matchAll(URL)) {
      const x = col[m.index ?? 0]
      const last = col[(m.index ?? 0) + m[0].length - 1]
      if (x === undefined || last === undefined) continue
      if (this.links.some((l) => l.marker.line === i && l.x === x)) continue
      const marker = this.term.registerMarker(i - (b.baseY + b.cursorY))
      if (marker) this.link(marker, x, last - x + 1)
    }
  }

  private link(marker: IMarker, x: number, width: number) {
    const deco = this.term.registerDecoration({ marker, x, width, foregroundColor: this.colors().accent })
    this.links.push({ marker, x, deco })
    while (this.links.length > MAX_LINK_DECORATIONS) this.links.shift()?.marker.dispose()
  }

  /** OSC 8: `params;uri` opens the link, `params;` closes it. Only single-line links. */
  private oscLink(data: string) {
    const uri = data.slice(data.indexOf(';') + 1)
    const b = this.term.buffer.active
    if (uri) {
      this.osc8 = { line: this.line(), x: b.cursorX }
      return
    }
    const start = this.osc8
    this.osc8 = null
    if (!start || start.line !== this.line() || b.cursorX <= start.x) return
    const marker = this.term.registerMarker(0)
    if (marker) this.link(marker, start.x, b.cursorX - start.x)
  }

  /** Claude's `UserPromptSubmit` (from the hooks): if the `❯ ` line does not arrive, the fallback turns off. */
  promptSubmitted(delay = ECHO_GRACE_MS) {
    if (this.claude !== 'on') return
    setTimeout(() => {
      if (this.claude !== 'on') return
      this.scan()
      const n = this.list('claude').length
      if (n === this.atLastSubmit) {
        this.claude = 'disabled'
        for (const m of this.list('claude')) m.marker.dispose()
        this.onClaudeDisabled?.()
      }
      this.atLastSubmit = n
    }, delay)
  }

  /* ---------- ⌘↑ / ⌘↓ and «only mine» ---------- */

  /** Scrolls to the previous (`-1`) or next (`1`) mark, with the line at the top. False if none. */
  navigate(dir: -1 | 1): boolean {
    const b = this.term.buffer.active
    const lines = this.list().map((m) => m.marker.line)
    const following = this.nav !== null && b.viewportY === Math.min(this.nav, b.baseY)
    const atBottom = b.viewportY >= b.baseY
    const ref = following ? (this.nav as number) : dir < 0 && atBottom ? b.baseY + b.cursorY : b.viewportY
    const target = navTarget(lines, ref, dir)
    if (target === null) {
      if (dir > 0) {
        this.term.scrollToBottom()
        this.nav = null
      }
      return false
    }
    this.nav = target
    this.term.scrollToLine(target)
    return true
  }

  /** Searches `q` only in marked lines; selects the word and brings the line to the top. */
  find(q: string, dir: -1 | 1 = 1, incremental = false): boolean {
    const rows = this.list().map((m) => ({ line: m.marker.line, text: this.text(m.marker.line) }))
    const from = incremental && this.found !== null ? this.found - dir : this.found
    const hit = findInLines(rows, q, from, dir)
    if (!hit) {
      try {
        this.term.clearSelection()
      } catch {
        /* no view */
      }
      return false
    }
    this.found = hit.line
    try {
      this.term.select(hit.col, hit.line, q.length)
    } catch {
      /* no view (before open) there is no selection */
    }
    this.term.scrollToLine(hit.line)
    return true
  }

  /** The line found by «only mine» (null if none). */
  get foundLine(): number | null {
    return this.found
  }

  resetFind() {
    this.found = null
  }

  dispose() {
    if (this.scanTimer) clearTimeout(this.scanTimer)
    for (const d of this.disposables) d.dispose()
    for (const m of this.marks) m.marker.dispose()
    for (const l of this.links) l.marker.dispose()
    this.pending?.dispose()
    this.marks = []
    this.links = []
  }
}
