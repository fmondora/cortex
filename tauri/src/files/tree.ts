// Pure functions of the file tree (the filter of Swift's `KnowledgeTree.filter`, the visible rows in
// keyboard order, the «Notes» folder). Tested in `src/test/files.test.tsx`. T21a: `filterTree` and
// `collectNotes` are memoised on their inputs (the same nodes array, the same query): the tree, the
// notes list and Quick open share one result, and a render elsewhere recomputes nothing.

import type { TreeNode } from '../ipc/types'

/** The special folder with all the project's notes (`.md`), at the top of the tree. */
export const SMART = 'smart:note'
/** Open by itself only if there are few notes: with hundreds it would be a wall. */
export const SMART_OPEN_LIMIT = 30

export type Row = {
  key: string
  dir: boolean
  depth: number
  parent?: string
  node?: TreeNode
  /** Row of the «Notes» folder (or a note inside it). */
  smart?: boolean
}

export const dirKey = (path: string) => `d:${path}`

const matches = (n: TreeNode, q: string) =>
  n.path.toLowerCase().includes(q) || (n.title?.toLowerCase().includes(q) ?? false) || (n.tags?.some((t) => t.toLowerCase().includes(q)) ?? false)

/** T21a: how many times the uncached paths ran (for the tests). */
export const treeWork = { filter: 0, collect: 0 }

const filtered = new WeakMap<TreeNode[], { q: string; out: TreeNode[] }>()

/** Only the matching files (path, title, tags) and the folders containing them, with recomputed counts. */
export function filterTree(nodes: TreeNode[], query: string): TreeNode[] {
  const q = query.trim().toLowerCase()
  if (!q) return nodes
  const hit = filtered.get(nodes)
  if (hit?.q === q) return hit.out
  treeWork.filter++
  const out = filterNodes(nodes, q)
  filtered.set(nodes, { q, out })
  return out
}

function filterNodes(nodes: TreeNode[], q: string): TreeNode[] {
  const out: TreeNode[] = []
  for (const n of nodes) {
    if (!n.dir) {
      if (matches(n, q)) out.push(n)
      continue
    }
    const children = filterNodes(n.children ?? [], q)
    if (children.length) out.push({ ...n, children, count: children.reduce((a, c) => a + c.count, 0) })
  }
  return out
}

const collected = new WeakMap<TreeNode[], TreeNode[]>()
let collator: Intl.Collator | null = null

/** All notes, by title and then by file name (natural order). The result is shared: do not mutate it. */
export function collectNotes(nodes: TreeNode[]): TreeNode[] {
  const hit = collected.get(nodes)
  if (hit) return hit
  treeWork.collect++
  const out: TreeNode[] = []
  const walk = (ns: TreeNode[]) => {
    for (const n of ns) {
      if (n.dir) walk(n.children ?? [])
      else if (n.kind === 'note') out.push(n)
    }
  }
  walk(nodes)
  collator ??= new Intl.Collator('en', { numeric: true, sensitivity: 'base' })
  const cmp = collator.compare
  out.sort((a, b) => cmp(a.title ?? a.name, b.title ?? b.name) || cmp(a.name, b.name) || cmp(a.path, b.path))
  collected.set(nodes, out)
  return out
}

/** All files (path → node). */
export function fileIndex(nodes: TreeNode[]): Map<string, TreeNode> {
  const out = new Map<string, TreeNode>()
  const walk = (ns: TreeNode[]) => {
    for (const n of ns) {
      if (n.dir) walk(n.children ?? [])
      else out.set(n.path, n)
    }
  }
  walk(nodes)
  return out
}

/** The visible rows, in keyboard order. When filtering, everything is open. */
export function visibleRows(nodes: TreeNode[], notes: TreeNode[], isOpen: (key: string) => boolean): Row[] {
  const out: Row[] = []
  if (notes.length) {
    out.push({ key: SMART, dir: true, depth: 0, smart: true })
    if (isOpen(SMART)) for (const n of notes) out.push({ key: `n:${n.path}`, dir: false, depth: 1, parent: SMART, node: n, smart: true })
  }
  const walk = (ns: TreeNode[], depth: number, parent?: string) => {
    for (const n of ns) {
      if (n.dir) {
        const key = dirKey(n.path)
        out.push({ key, dir: true, depth, parent, node: n })
        if (isOpen(key)) walk(n.children ?? [], depth + 1, key)
      } else out.push({ key: `f:${n.path}`, dir: false, depth, parent, node: n })
    }
  }
  walk(nodes, 0)
  return out
}

/** T21a: each row's place among its siblings (`aria-posinset`, 1-based) and their number (`aria-setsize`). */
export function rowPositions(rows: Row[]): { pos: number[]; size: number[] } {
  const pos = new Array<number>(rows.length)
  const size = new Array<number>(rows.length)
  const counts = new Map<string | undefined, number>()
  rows.forEach((r, i) => {
    const n = (counts.get(r.parent) ?? 0) + 1
    counts.set(r.parent, n)
    pos[i] = n
  })
  rows.forEach((r, i) => (size[i] = counts.get(r.parent) ?? 1))
  return { pos, size }
}

/** The folders containing `path` (root excluded): «a/b/c.md» → ["a", "a/b"]. */
export function ancestors(path: string): string[] {
  const parts = path.split('/')
  return parts.slice(0, -1).map((_, i) => parts.slice(0, i + 1).join('/'))
}

export const baseName = (p: string) => p.slice(p.lastIndexOf('/') + 1)
export const dirName = (p: string) => (p.includes('/') ? p.slice(0, p.lastIndexOf('/')) : '')

const nf1 = new Intl.NumberFormat('en-GB', { maximumFractionDigits: 1 })
export function fmtBytes(b: number) {
  if (b < 1024) return `${b} B`
  if (b < 1024 * 1024) return `${nf1.format(b / 1024)} kB`
  return `${nf1.format(b / (1024 * 1024))} MB`
}

/** A language name to show (only for the most common ones). */
export function langOf(path: string): string | null {
  const ext = path.includes('.') ? path.slice(path.lastIndexOf('.') + 1).toLowerCase() : ''
  const names: Record<string, string> = {
    ts: 'TypeScript', tsx: 'TypeScript', js: 'JavaScript', jsx: 'JavaScript', mjs: 'JavaScript', rs: 'Rust', swift: 'Swift', py: 'Python', go: 'Go',
    json: 'JSON', toml: 'TOML', yaml: 'YAML', yml: 'YAML', sh: 'Shell', zsh: 'Shell', css: 'CSS', html: 'HTML', md: 'Markdown', markdown: 'Markdown',
    java: 'Java', kt: 'Kotlin', rb: 'Ruby', c: 'C', h: 'C', cpp: 'C++', sql: 'SQL', xml: 'XML',
  }
  return names[ext] ?? null
}
