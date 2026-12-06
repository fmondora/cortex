// T10b §2: trovare nel terminale quello che hai scritto tu.
//
// - Shell: le sequenze OSC 133 dell'integrazione (Rust, `terminal/shell_integration.rs`). `A`/`B`
//   segnano la riga del prompt, `C` dice che il comando è partito (il segno diventa vero), `D;<codice>`
//   che è finito: con un codice diverso da 0 il segno è un errore. Un Invio a vuoto (A senza C) non
//   lascia niente.
// - Claude, ripiego (passo zero di T10a, punto 6 non confermato): le righe che la TUI stampa come
//   messaggio utente (`❯ ` a inizio riga, fuori dal riquadro di input fra due righe `─`). Euristica:
//   se dopo un `UserPromptSubmit` (hook di T10a, attività `promptSubmitted`) non è comparsa nessuna
//   riga nuova, si spegne in quel terminale.
// - Ogni segno è una barretta a sinistra nel colore dell'accento (errore: `danger`), con le
//   decorazioni di xterm, più una tacca nel righello accanto alla scrollbar.
// - ⌘↑/⌘↓ saltano al segno prima o dopo; «solo i miei» cerca solo nelle righe con un segno.
// - Link: il testo dei link OSC 8 e degli URL riconosciuti prende il colore dell'accento.

import type { IDecoration, IDisposable, IMarker, Terminal } from '@xterm/xterm'

export type MarkKind = 'shell' | 'claude'
export type Mark = { marker: IMarker; kind: MarkKind; error: boolean; deco: IDecoration | undefined }
export type MarkColors = { accent: string; danger: string }
/** Ripiego di Claude: spento (non è Claude), acceso, spento da solo (nessuna riga trovata). */
export type ClaudeEcho = 'off' | 'on' | 'disabled'

export const USER_PREFIX = '❯ '
/** Dopo `promptSubmitted`, quanto aspettare prima di guardare se la riga `❯ ` è comparsa. */
export const ECHO_GRACE_MS = 600
const SCAN_DELAY_MS = 80
const MAX_LINK_DECORATIONS = 300

const RULE = /^[\s─━╌╍┄┅╭╮╰╯│┃|]*$/
const isRule = (t: string) => RULE.test(t) && /[─━╌╍┄┅]/.test(t)

/** Una riga della TUI di Claude è un tuo messaggio? (prefisso `❯ `, non nel riquadro di input). */
export function isUserLine(text: string, prev: string, next: string): boolean {
  if (!text.startsWith(USER_PREFIX) || text.slice(USER_PREFIX.length).trim() === '') return false
  return !isRule(prev) && !isRule(next)
}

/** Il segno dove saltare: il più vicino prima (`-1`) o dopo (`1`) di `ref`. */
export function navTarget(lines: number[], ref: number, dir: -1 | 1): number | null {
  let best: number | null = null
  for (const l of lines) {
    if (dir < 0 && l < ref && (best === null || l > best)) best = l
    if (dir > 0 && l > ref && (best === null || l < best)) best = l
  }
  return best
}

/** «Solo i miei»: la prossima riga con segno che contiene `q` (senza maiuscole), dopo o prima di `from`. */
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

/** I segni di un terminale (uno per istanza xterm). */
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
  /** Segni della shell accesi (Impostazioni › Terminale). */
  shellMarks = true
  /** Chiamata quando il ripiego di Claude si spegne da solo (per l'avviso nella vista). */
  onClaudeDisabled: (() => void) | null = null
  /** Cambio dei segni (per la vista: conteggi, barra di ricerca). */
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
        return false // xterm continua a gestire il link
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
        // B (fine del prompt) è la riga dove scrivi: sostituisce A (prompt su più righe).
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
      // Claude ridisegna: se la riga non è più un tuo messaggio, la barretta non si vede.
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

  /** I segni vivi, dall'alto. */
  list(kind?: MarkKind): Mark[] {
    return this.marks.filter((m) => !m.marker.isDisposed && m.marker.line >= 0 && (!kind || m.kind === kind)).sort((a, b) => a.marker.line - b.marker.line)
  }

  /** Nuovi colori (cambio di tema): le tacche del righello. Le barrette seguono il CSS. */
  recolor() {
    const { accent, danger } = this.colors()
    for (const m of this.marks) if (m.deco) m.deco.options.overviewRulerOptions = { color: m.error ? danger : accent, position: 'left' }
  }

  /* ---------- Claude (ripiego) e link: scansione delle righe nuove ---------- */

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

  /** Guarda le righe arrivate dall'ultima volta (più lo schermo, che la TUI ridisegna). */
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
    // Indici del testo → colonne (i caratteri larghi occupano due celle).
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

  /** OSC 8: `params;uri` apre il link, `params;` lo chiude. Solo i link su una riga. */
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

  /** `UserPromptSubmit` di Claude (dagli hook): se la riga `❯ ` non arriva, il ripiego si spegne. */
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

  /* ---------- ⌘↑ / ⌘↓ e «solo i miei» ---------- */

  /** Scorre al segno prima (`-1`) o dopo (`1`), con la riga in alto. Falso se non c'è. */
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

  /** Cerca `q` solo nelle righe con un segno; seleziona la parola e porta la riga in alto. */
  find(q: string, dir: -1 | 1 = 1, incremental = false): boolean {
    const rows = this.list().map((m) => ({ line: m.marker.line, text: this.text(m.marker.line) }))
    const from = incremental && this.found !== null ? this.found - dir : this.found
    const hit = findInLines(rows, q, from, dir)
    if (!hit) {
      try {
        this.term.clearSelection()
      } catch {
        /* senza vista */
      }
      return false
    }
    this.found = hit.line
    try {
      this.term.select(hit.col, hit.line, q.length)
    } catch {
      /* senza vista (prima di open) non c'è selezione */
    }
    this.term.scrollToLine(hit.line)
    return true
  }

  /** La riga trovata da «solo i miei» (null se nessuna). */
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
