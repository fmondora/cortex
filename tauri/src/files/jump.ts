// T18c: «open at the match». A search result asks the note editor, the code view or a read-only item's
// view to put the reader on a line and a word; the view applies it once it has its text, then clears it.

import { create } from 'zustand'

export type JumpTarget = { line?: number; term?: string; seq: number }

type JumpState = {
  /** By `docKey(place, path)` for notes and files, `docId(place, ref)` for read-only items. */
  targets: Record<string, JumpTarget>
  request(key: string, t: { line?: number; term?: string }): void
  /** Applied: removed (only if it is still the same request). */
  done(key: string, seq: number): void
}

let n = 0
export const useJump = create<JumpState>()((set, get) => ({
  targets: {},
  request(key, t) {
    set({ targets: { ...get().targets, [key]: { ...t, seq: ++n } } })
  },
  done(key, seq) {
    const cur = get().targets[key]
    if (!cur || cur.seq !== seq) return
    const rest = { ...get().targets }
    delete rest[key]
    set({ targets: rest })
  },
}))

/** Where to put the cursor in `text`: the term on that line, else the first term, else the line's start. */
export function jumpRange(text: string, t: Pick<JumpTarget, 'line' | 'term'>): { from: number; to: number } | null {
  const term = t.term?.toLowerCase() ?? ''
  if (t.line && t.line >= 1) {
    let start = 0
    for (let i = 1; i < t.line; i++) {
      const nl = text.indexOf('\n', start)
      if (nl < 0) {
        start = -1
        break
      }
      start = nl + 1
    }
    if (start >= 0) {
      const end = text.indexOf('\n', start)
      const line = text.slice(start, end < 0 ? text.length : end).toLowerCase()
      const at = term ? line.indexOf(term) : -1
      return at >= 0 ? { from: start + at, to: start + at + term.length } : { from: start, to: start }
    }
  }
  if (!term) return null
  const at = text.toLowerCase().indexOf(term)
  return at >= 0 ? { from: at, to: at + term.length } : null
}

/** In a rendered item: selects the first occurrence of `term` and scrolls to it. `true` if found. */
export function selectInElement(root: HTMLElement, term: string): boolean {
  const want = term.toLowerCase()
  if (!want) return false
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT)
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const at = (node.nodeValue ?? '').toLowerCase().indexOf(want)
    if (at < 0) continue
    const range = document.createRange()
    range.setStart(node, at)
    range.setEnd(node, at + want.length)
    const sel = window.getSelection()
    sel?.removeAllRanges()
    sel?.addRange(range)
    node.parentElement?.scrollIntoView?.({ block: 'center' })
    return true
  }
  return false
}
