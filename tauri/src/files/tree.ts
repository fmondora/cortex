// Funzioni pure dell'albero dei file (il filtro di `KnowledgeTree.filter` di Swift, le righe
// visibili nell'ordine della tastiera, la cartella «Note»). Testate in `src/test/files.test.tsx`.

import type { TreeNode } from '../ipc/types'

/** La cartella speciale con tutte le note (`.md`) del progetto, in cima all'albero. */
export const SMART = 'smart:note'
/** Aperta da sola solo se le note sono poche: con centinaia sarebbe un muro. */
export const SMART_OPEN_LIMIT = 30

export type Row = {
  key: string
  dir: boolean
  depth: number
  parent?: string
  node?: TreeNode
  /** Riga della cartella «Note» (o una nota dentro di essa). */
  smart?: boolean
}

export const dirKey = (path: string) => `d:${path}`

const matches = (n: TreeNode, q: string) =>
  n.path.toLowerCase().includes(q) || (n.title?.toLowerCase().includes(q) ?? false) || (n.tags?.some((t) => t.toLowerCase().includes(q)) ?? false)

/** Solo i file che corrispondono (percorso, titolo, tag) e le cartelle che li contengono, con i conteggi ricalcolati. */
export function filterTree(nodes: TreeNode[], query: string): TreeNode[] {
  const q = query.trim().toLowerCase()
  if (!q) return nodes
  const out: TreeNode[] = []
  for (const n of nodes) {
    if (!n.dir) {
      if (matches(n, q)) out.push(n)
      continue
    }
    const children = filterTree(n.children ?? [], q)
    if (children.length) out.push({ ...n, children, count: children.reduce((a, c) => a + c.count, 0) })
  }
  return out
}

/** Tutte le note, per titolo e poi per nome del file (ordine naturale). */
export function collectNotes(nodes: TreeNode[]): TreeNode[] {
  const out: TreeNode[] = []
  const walk = (ns: TreeNode[]) => {
    for (const n of ns) {
      if (n.dir) walk(n.children ?? [])
      else if (n.kind === 'note') out.push(n)
    }
  }
  walk(nodes)
  const cmp = new Intl.Collator('en', { numeric: true, sensitivity: 'base' }).compare
  return out.sort((a, b) => cmp(a.title ?? a.name, b.title ?? b.name) || cmp(a.name, b.name) || cmp(a.path, b.path))
}

/** Tutti i file (percorso → nodo). */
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

/** Le righe visibili, nell'ordine in cui le percorre la tastiera. Filtrando, tutto è aperto. */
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

/** Le cartelle che contengono `path` (esclusa la radice): «a/b/c.md» → ["a", "a/b"]. */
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

/** Il nome di un linguaggio da mostrare (solo per i più comuni). */
export function langOf(path: string): string | null {
  const ext = path.includes('.') ? path.slice(path.lastIndexOf('.') + 1).toLowerCase() : ''
  const names: Record<string, string> = {
    ts: 'TypeScript', tsx: 'TypeScript', js: 'JavaScript', jsx: 'JavaScript', mjs: 'JavaScript', rs: 'Rust', swift: 'Swift', py: 'Python', go: 'Go',
    json: 'JSON', toml: 'TOML', yaml: 'YAML', yml: 'YAML', sh: 'Shell', zsh: 'Shell', css: 'CSS', html: 'HTML', md: 'Markdown', markdown: 'Markdown',
    java: 'Java', kt: 'Kotlin', rb: 'Ruby', c: 'C', h: 'C', cpp: 'C++', sql: 'SQL', xml: 'XML',
  }
  return names[ext] ?? null
}
