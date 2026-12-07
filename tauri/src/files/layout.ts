// T19a: the Knowledge pane split into panes, the pure part (tree, bounds, focus, saved shape). The store
// (`state/files.ts`) owns the layout; nothing here touches the disk or the DOM.
//
// - A layout is a binary split tree whose leaves are panes; each pane has its own tab strip (T16a).
// - At most 4 panes, and never more than 2 across or 2 down (2×2).
// - A split's `ratio` is its first part's share (0.1–0.9); saved in thousandths.
// - The active pane is the one the T16a shortcuts act on; ⌘⌥←/→ walk the panes in reading order.

import type { SavedLayout, SavedLayoutNode, SavedLayoutTab } from '../ipc/types'
import { EMPTY_STRIP, ITEM_KINDS, MAX_TABS, normalized, tabKind, type ItemKind, type NoteTab, type TabStrip } from './tabs'

export const MAX_PANES = 4
export const MIN_RATIO = 0.1
export const MAX_RATIO = 0.9

export type SplitDir = 'row' | 'column'
export type LayoutNode = { pane: number } | { dir: SplitDir; ratio: number; a: LayoutNode; b: LayoutNode }
export type SplitNode = Extract<LayoutNode, { dir: SplitDir }>
export type Pane = { id: number; strip: TabStrip }
/** `active` is a pane id. */
export type Layout = { panes: Pane[]; root: LayoutNode; active: number }
export type Edge = 'left' | 'right' | 'top' | 'bottom'
/** Where a split node sits: the branches from the root. */
export type NodePath = ('a' | 'b')[]

export const isSplit = (n: LayoutNode): n is SplitNode => 'dir' in n
const clampRatio = (r: number) => Math.min(MAX_RATIO, Math.max(MIN_RATIO, Number.isFinite(r) ? r : 0.5))

export const singleLayout = (id: number, strip: TabStrip = EMPTY_STRIP): Layout => ({ panes: [{ id, strip }], root: { pane: id }, active: id })

/** The pane ids in reading order (left to right, top to bottom). */
export function leaves(n: LayoutNode): number[] {
  return isSplit(n) ? [...leaves(n.a), ...leaves(n.b)] : [n.pane]
}

/** Columns and rows the tree needs. */
export function dims(n: LayoutNode): { cols: number; rows: number } {
  if (!isSplit(n)) return { cols: 1, rows: 1 }
  const a = dims(n.a)
  const b = dims(n.b)
  return n.dir === 'row' ? { cols: a.cols + b.cols, rows: Math.max(a.rows, b.rows) } : { cols: Math.max(a.cols, b.cols), rows: a.rows + b.rows }
}

export const paneOf = (l: Layout, id: number) => l.panes.find((p) => p.id === id)
export const activePane = (l: Layout): Pane => paneOf(l, l.active) ?? l.panes[0]
/** The panes in reading order. */
export const orderedPanes = (l: Layout): Pane[] => leaves(l.root).flatMap((id) => paneOf(l, id) ?? [])
export const firstPane = (l: Layout): Pane => orderedPanes(l)[0] ?? l.panes[0]
export const allTabs = (l: Layout): NoteTab[] => l.panes.flatMap((p) => p.strip.items)
/** The pane that holds the tab `tabId`. */
export const paneWithTab = (l: Layout, tabId: number) => l.panes.find((p) => p.strip.items.some((t) => t.id === tabId))

export function withStrip(l: Layout, paneId: number, strip: TabStrip): Layout {
  return { ...l, panes: l.panes.map((p) => (p.id === paneId ? { ...p, strip } : p)) }
}

export const focused = (l: Layout, paneId: number): Layout => (paneOf(l, paneId) && l.active !== paneId ? { ...l, active: paneId } : l)

function replaceLeaf(n: LayoutNode, id: number, f: (leaf: LayoutNode) => LayoutNode): LayoutNode {
  if (!isSplit(n)) return n.pane === id ? f(n) : n
  return { ...n, a: replaceLeaf(n.a, id, f), b: replaceLeaf(n.b, id, f) }
}

/** The tree after splitting `paneId` in `dir` (with a placeholder for the new pane). */
const splitTree = (root: LayoutNode, paneId: number, dir: SplitDir, newId: number, before: boolean): LayoutNode =>
  replaceLeaf(root, paneId, (leaf) => ({ dir, ratio: 0.5, a: before ? { pane: newId } : leaf, b: before ? leaf : { pane: newId } }))

/** Whether `paneId` may split in `dir` (at most 4 panes, within 2×2). */
export function canSplit(l: Layout, paneId: number, dir: SplitDir): boolean {
  if (l.panes.length >= MAX_PANES || !paneOf(l, paneId)) return false
  const d = dims(splitTree(l.root, paneId, dir, -1, false))
  return d.cols <= 2 && d.rows <= 2
}

/** Splits `paneId`: `pane` goes after it (right or below) or `before` it, and becomes active. Null if
 *  the bounds do not allow it. */
export function splitPane(l: Layout, paneId: number, dir: SplitDir, pane: Pane, before = false): Layout | null {
  if (!canSplit(l, paneId, dir)) return null
  return { panes: [...l.panes, pane], root: splitTree(l.root, paneId, dir, pane.id, before), active: pane.id }
}

/** Dropping on an edge of a pane: the split it makes. */
export const edgeSplit = (e: Edge): { dir: SplitDir; before: boolean } => ({ dir: e === 'left' || e === 'right' ? 'row' : 'column', before: e === 'left' || e === 'top' })

/** Which part of a pane's body the pointer is on: an edge (the outer quarter) or the center. */
export function dropZone(r: { left: number; top: number; width: number; height: number }, x: number, y: number, edge = 0.25): Edge | 'center' {
  if (r.width <= 0 || r.height <= 0) return 'center'
  const fx = (x - r.left) / r.width
  const fy = (y - r.top) / r.height
  const d = [
    ['left', fx],
    ['right', 1 - fx],
    ['top', fy],
    ['bottom', 1 - fy],
  ] as const
  const [side, dist] = d.reduce((m, c) => (c[1] < m[1] ? c : m))
  return dist < edge ? side : 'center'
}

/** Closes a pane: its sibling takes its place. The only pane is never closed. */
export function removePane(l: Layout, paneId: number): Layout {
  if (l.panes.length <= 1 || !paneOf(l, paneId)) return l
  const drop = (n: LayoutNode): LayoutNode | null => {
    if (!isSplit(n)) return n.pane === paneId ? null : n
    const a = drop(n.a)
    const b = drop(n.b)
    if (!a) return b
    if (!b) return a
    return { ...n, a, b }
  }
  const root = drop(l.root) ?? { pane: l.panes.find((p) => p.id !== paneId)!.id }
  const order = leaves(l.root)
  const at = order.indexOf(paneId)
  const rest = order.filter((id) => id !== paneId)
  // The focus goes to the pane that was before it in reading order (else the next one).
  const active = l.active === paneId ? (rest[Math.max(0, at - 1)] ?? rest[0]) : l.active
  return { panes: l.panes.filter((p) => p.id !== paneId), root, active }
}

export function nodeAt(n: LayoutNode, path: NodePath): LayoutNode | null {
  let cur: LayoutNode = n
  for (const step of path) {
    if (!isSplit(cur)) return null
    cur = cur[step]
  }
  return cur
}

/** The divider of the split at `path` moved. */
export function setRatio(l: Layout, path: NodePath, ratio: number): Layout {
  const go = (n: LayoutNode, i: number): LayoutNode => {
    if (!isSplit(n)) return n
    if (i === path.length) return { ...n, ratio: clampRatio(ratio) }
    return path[i] === 'a' ? { ...n, a: go(n.a, i + 1) } : { ...n, b: go(n.b, i + 1) }
  }
  return isSplit(nodeAt(l.root, path) ?? { pane: 0 }) ? { ...l, root: go(l.root, 0) } : l
}

/** ⌘⌥←/→: the pane before or after the active one, in reading order (no wrap). */
export function neighbour(l: Layout, dir: 1 | -1): number | null {
  const order = leaves(l.root)
  const i = order.indexOf(l.active)
  const j = i + dir
  return i >= 0 && j >= 0 && j < order.length ? order[j] : null
}

/* ---------- The saved shape (`knowledgeLayout` in `tauri-state.json`) ---------- */

/** A tab as saved: `ref` is the path of a note or file; empty tabs are not saved. */
export function toSavedTab(t: NoteTab): SavedLayoutTab | null {
  const kind = tabKind(t)
  if (!kind) return null
  if (t.item) return { kind, ref: t.item.ref, pinned: t.pinned, title: t.item.title }
  return t.path === null ? null : { kind, ref: t.path, pinned: t.pinned }
}

export function fromSavedTab(t: SavedLayoutTab, id: number): NoteTab | null {
  if (t.kind === 'note' || t.kind === 'file') return { id, path: t.ref, pinned: !!t.pinned }
  if (!ITEM_KINDS.includes(t.kind as ItemKind)) return null
  return { id, path: null, pinned: !!t.pinned, item: { kind: t.kind as ItemKind, ref: t.ref, title: t.title ?? t.ref } }
}

const sameTab = (a: SavedLayoutTab, b: SavedLayoutTab) => a.kind === b.kind && a.ref === b.ref

/** For `tauri-state.json`: panes in reading order, those without savable tabs closed. Null if no tab
 *  is left. */
export function toSavedLayout(l: Layout): SavedLayout | null {
  const panes: SavedLayout['panes'] = []
  const index = new Map<number, number>()
  for (const p of orderedPanes(l)) {
    const tabs: SavedLayoutTab[] = []
    let active = 0
    p.strip.items.forEach((t, i) => {
      const s = toSavedTab(t)
      if (!s) {
        if (i === p.strip.active) active = Math.max(0, tabs.length - 1)
        return
      }
      if (i === p.strip.active) active = tabs.length
      tabs.push(s)
    })
    if (!tabs.length) continue
    index.set(p.id, panes.length)
    panes.push({ tabs: tabs.slice(0, MAX_TABS), active: Math.min(active, MAX_TABS - 1) })
  }
  if (!panes.length) return null
  const save = (n: LayoutNode): SavedLayoutNode | null => {
    if (!isSplit(n)) return index.get(n.pane) ?? null
    const a = save(n.a)
    const b = save(n.b)
    if (a === null) return b
    if (b === null) return a
    return { dir: n.dir, ratio: Math.round(clampRatio(n.ratio) * 1000), a, b }
  }
  const split = save(l.root)
  if (split === null) return null
  // The active pane, or the one that took its place.
  let active = index.get(l.active)
  if (active === undefined) {
    const order = leaves(l.root)
    const before = order.slice(0, Math.max(0, order.indexOf(l.active))).reverse()
    active = [...before, ...order].map((id) => index.get(id)).find((i) => i !== undefined) ?? 0
  }
  return { panes, split, active }
}

/** From the saved shape (already checked by Rust); `exists` drops tabs whose note or item is gone,
 *  and a pane left without tabs closes. Null if nothing is left. */
export function fromSavedLayout(saved: SavedLayout, exists: (t: SavedLayoutTab) => boolean, nextId: () => number, nextPaneId: () => number = nextId): Layout | null {
  const ids = new Map<number, number>()
  const panes: Pane[] = []
  saved.panes.forEach((p, i) => {
    const want = p.tabs[p.active]
    const items: NoteTab[] = []
    const seen: SavedLayoutTab[] = []
    let active = -1
    for (const t of p.tabs) {
      if (items.length >= MAX_TABS || seen.some((x) => sameTab(x, t)) || !exists(t)) continue
      const tab = fromSavedTab(t, nextId())
      if (!tab) continue
      if (want && sameTab(t, want)) active = items.length
      seen.push(t)
      items.push(tab)
    }
    if (!items.length) return
    const id = nextPaneId()
    ids.set(i, id)
    panes.push({ id, strip: normalized({ items, active: active >= 0 ? active : 0 }) })
  })
  if (!panes.length) return null
  const used = new Set<number>()
  const load = (n: SavedLayoutNode): LayoutNode | null => {
    if (typeof n === 'number') {
      const id = ids.get(n)
      if (id === undefined || used.has(id)) return null
      used.add(id)
      return { pane: id }
    }
    const a = load(n.a)
    const b = load(n.b)
    if (!a) return b
    if (!b) return a
    return { dir: n.dir, ratio: clampRatio(n.ratio / 1000), a, b }
  }
  const root = load(saved.split)
  if (!root) return null
  const kept = panes.filter((p) => used.has(p.id))
  const d = dims(root)
  if (kept.length > MAX_PANES || d.cols > 2 || d.rows > 2) return null
  const want = ids.get(saved.active)
  const active = want !== undefined && used.has(want) ? want : leaves(root)[0]
  return { panes: kept, root, active }
}
