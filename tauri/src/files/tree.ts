// Pure functions of the file tree (the filter of Swift's `KnowledgeTree.filter`, the visible rows in
// keyboard order, the «Notes» folder). Tested in `src/test/files.test.tsx`. T21a: `filterTree` and
// `collectNotes` are memoised on their inputs (the same nodes array, the same query): the tree, the
// notes list and Quick open share one result, and a render elsewhere recomputes nothing.

import type { FileEntry, FilesPatch, TreeNode } from '../ipc/types'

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

/** The notes list's order: by title, then file name (natural order), then path. */
export function noteOrder(a: TreeNode, b: TreeNode): number {
  collator ??= new Intl.Collator('en', { numeric: true, sensitivity: 'base' })
  const cmp = collator.compare
  return cmp(a.title ?? a.name, b.title ?? b.name) || cmp(a.name, b.name) || cmp(a.path, b.path)
}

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
  out.sort(noteOrder)
  collected.set(nodes, out)
  return out
}

/* ---------- T21b: the tree and the notes list updated from a patch ---------- */

/** Rust's `tree::natural_cmp` (`localizedStandardCompare`): case ignored, digits as numbers. */
export function naturalCmp(a: string, b: string): number {
  const x = [...a]
  const y = [...b]
  let i = 0
  let j = 0
  const digit = (c: string | undefined) => c !== undefined && c >= '0' && c <= '9'
  while (i < x.length || j < y.length) {
    if (i >= x.length) return -1
    if (j >= y.length) return 1
    if (digit(x[i]) && digit(y[j])) {
      let n = ''
      while (digit(x[i])) n += x[i++]
      let m = ''
      while (digit(y[j])) m += y[j++]
      const nt = n.replace(/^0+/, '')
      const mt = m.replace(/^0+/, '')
      if (nt.length !== mt.length) return nt.length < mt.length ? -1 : 1
      if (nt !== mt) return nt < mt ? -1 : 1
      continue
    }
    const c = x[i].toLowerCase()
    const d = y[j].toLowerCase()
    if (c !== d) return c < d ? -1 : 1
    i++
    j++
  }
  return a < b ? -1 : a > b ? 1 : 0
}

/** Folders first, then files, each in natural order (as Rust builds the tree). */
const siblingOrder = (a: TreeNode, b: TreeNode) => (a.dir !== b.dir ? (a.dir ? -1 : 1) : naturalCmp(a.name, b.name))
const countOf = (ns: TreeNode[]) => ns.reduce((n, c) => n + c.count, 0)
/** A path inside a hidden folder: its folders exist only while they hold notes (Rust lists no hidden folders). */
const hiddenPath = (p: string) => p.split('/').some((c) => c.startsWith('.'))

function withChildren(n: TreeNode, kids: TreeNode[]): TreeNode {
  const { children: _drop, ...rest } = n
  return kids.length ? { ...rest, children: kids, count: countOf(kids) } : { ...rest, count: 0 }
}

function insertSorted(list: TreeNode[], node: TreeNode): TreeNode[] {
  let lo = 0
  let hi = list.length
  while (lo < hi) {
    const mid = (lo + hi) >> 1
    if (siblingOrder(list[mid], node) < 0) lo = mid + 1
    else hi = mid
  }
  const out = list.slice()
  out.splice(lo, 0, node)
  return out
}

/** The node at `comps` (and what is under it) removed; `null`: there was none. */
function removeAt(nodes: TreeNode[], comps: string[], i: number): TreeNode[] | null {
  const idx = nodes.findIndex((n) => n.name === comps[i])
  if (idx < 0) return null
  const out = nodes.slice()
  if (i === comps.length - 1) {
    out.splice(idx, 1)
    return out
  }
  const n = nodes[idx]
  if (!n.dir) return null
  const kids = removeAt(n.children ?? [], comps, i + 1)
  if (!kids) return null
  if (!kids.length && hiddenPath(n.path)) out.splice(idx, 1)
  else out[idx] = withChildren(n, kids)
  return out
}

/** A file node (`file`) or a folder (`null`) put at `comps`, with the folders on the way. */
function upsertAt(nodes: TreeNode[], comps: string[], i: number, prefix: string, file: TreeNode | null): TreeNode[] {
  const name = comps[i]
  const path = prefix ? `${prefix}/${name}` : name
  const idx = nodes.findIndex((n) => n.name === name)
  const here = idx >= 0 ? nodes[idx] : undefined
  if (i === comps.length - 1) {
    const node = file ?? (here?.dir ? here : { path, name, dir: true, count: 0 })
    if (here === node) return nodes
    if (here && here.dir === node.dir) {
      const out = nodes.slice()
      out[idx] = node
      return out
    }
    const rest = here ? nodes.filter((_, k) => k !== idx) : nodes
    return insertSorted(rest, node)
  }
  const folder = here?.dir ? here : undefined
  const base: TreeNode = folder ?? { path, name, dir: true, count: 0 }
  const before = base.children ?? []
  const kids = upsertAt(before, comps, i + 1, path, file)
  if (folder && kids === before) return nodes
  const next = withChildren(base, kids)
  if (folder) {
    const out = nodes.slice()
    out[idx] = next
    return out
  }
  return insertSorted(here ? nodes.filter((_, k) => k !== idx) : nodes, next)
}

/** A snapshot entry as a tree node (the shape Rust's tree gives it). */
export function nodeOfEntry(e: FileEntry): TreeNode {
  return {
    path: e.path,
    name: e.name,
    dir: false,
    count: 1,
    kind: e.kind,
    size: e.size,
    mtime: e.mtime,
    ...(e.title !== undefined ? { title: e.title } : {}),
    ...(e.tags?.length ? { tags: e.tags } : {}),
  }
}

/** T21b: how many patches went the incremental way (for the tests). */
export const patchWork = { applied: 0, notesSeeded: 0 }

/**
 * The tree after a patch: only the nodes on the changed paths are new; every other node (folders and
 * files) stays the same object. The sorted notes list of the old nodes, if it was computed, is updated
 * in place of a new sort (binary insertion) and becomes `collectNotes` of the new nodes.
 */
export function applyPatch(nodes: TreeNode[], patch: Pick<FilesPatch, 'removed' | 'folders' | 'entries'>): TreeNode[] {
  patchWork.applied++
  let out = nodes
  for (const r of patch.removed) out = removeAt(out, r.split('/'), 0) ?? out
  for (const f of patch.folders) out = upsertAt(out, f.split('/'), 0, '', null)
  const fresh: TreeNode[] = []
  for (const e of patch.entries) {
    const node = nodeOfEntry(e)
    if (node.kind === 'note') fresh.push(node)
    out = upsertAt(out, e.path.split('/'), 0, '', node)
  }
  if (out === nodes) return out
  // What left (or changed) at a path: an exact path, or a removed folder's contents.
  const gone = new Set(patch.removed)
  for (const e of patch.entries) gone.add(e.path)
  const goneDirs = patch.removed.some((r) => nodeAt(nodes, r)?.dir !== false)
  const touched = (p: string) => {
    if (gone.has(p)) return true
    if (goneDirs) for (let k = p.indexOf('/'); k >= 0; k = p.indexOf('/', k + 1)) if (gone.has(p.slice(0, k))) return true
    return false
  }
  // Whether the patch only adds paths that were not in the tree (an agent writing new notes): then
  // nothing of the old lists leaves and they are carried over without a pass over every entry.
  const onlyNew = !patch.removed.length && patch.entries.every((e) => !nodeAt(nodes, e.path))
  // The other files keep their tree order: removals and changes in place; a new one means a walk later.
  // A patch arrives a few times a second while an agent writes: with 15,000 other files, rebuilding
  // their list for a patch that adds notes took most of the patch's time (2–5 ms down to ~1 ms).
  const prevOthers = othersCache.get(nodes)
  if (prevOthers) {
    const others = patch.entries.filter((e) => e.kind !== 'note')
    const changed = new Map<string, TreeNode>()
    let placeable = !patch.folders.length || !others.length
    for (const e of others) {
      const before = nodeAt(nodes, e.path)
      if (!before || before.dir || before.kind === 'note') placeable = false
      else changed.set(e.path, nodeAt(out, e.path)!)
    }
    if (placeable && onlyNew) othersCache.set(out, prevOthers)
    else if (placeable) {
      const next: TreeNode[] = []
      for (const n of prevOthers) {
        const c = changed.get(n.path)
        if (c) next.push(c)
        else if (!touched(n.path)) next.push(n)
      }
      othersCache.set(out, next)
    }
  }
  const prev = collected.get(nodes)
  if (prev) {
    const list = onlyNew ? prev.slice() : prev.filter((n) => !touched(n.path))
    for (const n of fresh) {
      let lo = 0
      let hi = list.length
      while (lo < hi) {
        const mid = (lo + hi) >> 1
        if (noteOrder(list[mid], n) < 0) lo = mid + 1
        else hi = mid
      }
      list.splice(lo, 0, n)
    }
    collected.set(out, list)
    patchWork.notesSeeded++
  }
  return out
}

const othersCache = new WeakMap<TreeNode[], TreeNode[]>()

/** T21b: the files that are not notes, in tree order. Shared like `collectNotes`: do not mutate it. */
export function collectOthers(nodes: TreeNode[]): TreeNode[] {
  const hit = othersCache.get(nodes)
  if (hit) return hit
  treeWork.collect++
  const out: TreeNode[] = []
  const walk = (ns: TreeNode[]) => {
    for (const n of ns) {
      if (n.dir) walk(n.children ?? [])
      else if (n.kind !== 'note') out.push(n)
    }
  }
  walk(nodes)
  othersCache.set(nodes, out)
  return out
}

/** T21b: the node at `path` (walking its folders), without indexing the whole tree. */
export function nodeAt(nodes: TreeNode[], path: string): TreeNode | undefined {
  let level = nodes
  let found: TreeNode | undefined
  for (const name of path.split('/')) {
    found = level.find((n) => n.name === name)
    if (!found) return undefined
    level = found.children ?? []
  }
  return found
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
