// T19b: `[[wikilinks]]` and front-matter in the note editor, and where a link leads.
//
// Two small Lezer Markdown extensions, so the syntax tree knows them (code spans and blocks stay code,
// a wikilink is not also a `[link]`, a front-matter is not a rule plus a setext heading):
// - `WikiLink`: `[[Note]]`, `[[Note|alias]]`, `[[Note#Heading]]`, `![[embed]]`, the syntax of Swift's
//   `NoteParser` (target without `[`, `]`, `|`, `#`, newline; at least one character).
// - `FrontMatter`: a YAML block at the very top (`---` … `---` or `...`), like `splitFrontmatter`.
//
// Resolution as Swift's `KnowledgeStore.resolve(wikilink:)` (Obsidian's order): file stem, then path
// without extension, then title, case-insensitive, among the notes in path order; a classic
// `[text](other.md)` link is a path relative to the note.

import type { BlockContext, InlineContext, Line, MarkdownConfig } from '@lezer/markdown'
// (types only: the parser itself comes with `@codemirror/lang-markdown`)
import { tags } from '@lezer/highlight'
import type { FileTree, TreeNode } from '../ipc/types'

const MARKDOWN_EXT = ['md', 'markdown', 'mdown', 'mkd']
const extOf = (p: string) => {
  const name = p.slice(p.lastIndexOf('/') + 1)
  const dot = name.lastIndexOf('.')
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : ''
}
const stripMd = (p: string) => (MARKDOWN_EXT.includes(extOf(p)) ? p.slice(0, p.lastIndexOf('.')) : p)

/* ---------- Parsing ---------- */

/** The parts of a wikilink's text (`[[`…`]]` included), positions relative to its start. */
export type WikiParts = {
  target: string
  heading: string | null
  alias: string | null
  open: number
  textFrom: number
  textTo: number
}

/** `null` if `src` (from `[[` or `![[` to `]]`) is not a wikilink by Swift's rules. */
export function wikiParts(src: string): WikiParts | null {
  const open = src.startsWith('![[') ? 3 : src.startsWith('[[') ? 2 : 0
  if (!open || !src.endsWith(']]') || src.length < open + 3) return null
  const inner = src.slice(open, -2)
  if (/[[\]\n]/.test(inner)) return null
  const pipe = inner.indexOf('|')
  const head = pipe >= 0 ? inner.slice(0, pipe) : inner
  const hash = head.indexOf('#')
  const target = hash >= 0 ? head.slice(0, hash) : head
  if (!target || target.includes('|')) return null
  return {
    target,
    heading: hash >= 0 ? head.slice(hash + 1) : null,
    alias: pipe >= 0 ? inner.slice(pipe + 1) : null,
    open,
    textFrom: pipe >= 0 ? open + pipe + 1 : open,
    textTo: src.length - 2,
  }
}

const BRACKET = 91 // [
const BANG = 33 // !

function parseWikiLink(cx: InlineContext, next: number, pos: number): number {
  const start = next === BANG ? pos + 1 : pos
  if ((next !== BRACKET && next !== BANG) || cx.char(start) !== BRACKET || cx.char(start + 1) !== BRACKET) return -1
  // The closing `]]` on the same line (an inline context is one paragraph; no `[`, `]` or newline inside).
  for (let i = start + 2; i < cx.end - 1; i++) {
    const c = cx.char(i)
    if (c === 10 || c === BRACKET) return -1
    if (c === 93) {
      if (cx.char(i + 1) !== 93) return -1
      const end = i + 2
      if (!wikiParts(cx.slice(pos, end))) return -1
      return cx.addElement(cx.elt('WikiLink', pos, end, [cx.elt('WikiMark', pos, start + 2), cx.elt('WikiMark', i, end)]))
    }
  }
  return -1
}

export const wikiLinks: MarkdownConfig = {
  defineNodes: [
    { name: 'WikiLink', style: tags.link },
    { name: 'WikiMark', style: tags.processingInstruction },
  ],
  parseInline: [{ name: 'WikiLink', parse: parseWikiLink, before: 'Link' }],
}

/** How far a front-matter block is looked for (a note's header, not its body). */
const FRONT_MATTER_SCAN = 64 * 1024

function parseFrontMatter(cx: BlockContext, line: Line): boolean {
  if (cx.lineStart !== 0 || line.text !== '---') return false
  // The closing line must exist before any line is taken: a lone `---` stays a rule. The context's
  // input is not in Lezer's typings (it is a field at run time); without it, no front-matter: it is
  // only how the block looks, never what is saved.
  const input = (cx as unknown as { input?: { length: number; read(from: number, to: number): string } }).input
  if (!input || typeof input.read !== 'function') return false
  const head = input.read(0, Math.min(input.length, FRONT_MATTER_SCAN))
  const close = /\n(?:---|\.\.\.)[ \t]*(?:\n|$)/.exec(head)
  if (!close) return false
  const end = close.index + close[0].replace(/\n$/, '').length
  while (cx.nextLine() && cx.lineStart + line.text.length < end) {
    /* the block's lines */
  }
  cx.nextLine()
  cx.addElement(cx.elt('FrontMatter', 0, end))
  return true
}

export const frontMatter: MarkdownConfig = {
  defineNodes: [{ name: 'FrontMatter', block: true, style: tags.meta }],
  parseBlock: [{ name: 'FrontMatter', parse: parseFrontMatter, before: 'HorizontalRule' }],
}

/* ---------- Resolution ---------- */

export type NoteRef = { path: string; title?: string }

/** The notes' lookup tables (first match wins, in path order like Swift's sorted scan). */
export type NoteIndex = {
  byStem: Map<string, string>
  byPath: Map<string, string>
  byTitle: Map<string, string>
  paths: Set<string>
}

const natural = new Intl.Collator('en', { numeric: true }).compare

export function buildIndex(notes: NoteRef[]): NoteIndex {
  const idx: NoteIndex = {
    byStem: new Map(),
    byPath: new Map(),
    byTitle: new Map(),
    paths: new Set(),
  }
  const put = (m: Map<string, string>, k: string, v: string) => void (k && !m.has(k) && m.set(k, v))
  for (const n of [...notes].sort((a, b) => natural(a.path, b.path))) {
    const noExt = stripMd(n.path)
    idx.paths.add(n.path)
    put(idx.byStem, noExt.slice(noExt.lastIndexOf('/') + 1).toLowerCase(), n.path)
    put(idx.byPath, noExt.toLowerCase(), n.path)
    if (n.title) put(idx.byTitle, n.title.toLowerCase(), n.path)
  }
  return idx
}

/** The note a wikilink target leads to: stem, then path, then title (`null`: unresolved). */
export function resolveWikilink(target: string, idx: NoteIndex): string | null {
  let wanted = target.trim().toLowerCase()
  if (MARKDOWN_EXT.includes(extOf(wanted))) wanted = stripMd(wanted)
  if (!wanted) return null
  return idx.byStem.get(wanted) ?? idx.byPath.get(wanted) ?? idx.byTitle.get(wanted) ?? null
}

/** `a/./b/../c` → `a/c`; `null` if it leaves the area. */
function normalizePath(p: string): string | null {
  const out: string[] = []
  for (const c of p.split('/')) {
    if (!c || c === '.') continue
    if (c === '..') {
      if (!out.length) return null
      out.pop()
    } else out.push(c)
  }
  return out.join('/')
}

/** A classic link's address: the note it leads to, relative to `fromPath` (external addresses: `null`). */
export function resolveHref(href: string, fromPath: string, idx: NoteIndex): string | null {
  let h = href.trim()
  // A title after the address (`[x](a.md "Title")`) is not part of it.
  h = h.replace(/\s+(?:"[^"]*"|'[^']*')$/, '')
  if (h.startsWith('<') && h.endsWith('>')) h = h.slice(1, -1)
  if (!h || /^[a-z][a-z0-9+.-]*:/i.test(h) || h.startsWith('#')) return null
  h = h.replace(/[#?].*$/, '')
  try {
    h = decodeURIComponent(h)
  } catch {
    /* left as written */
  }
  const dir = fromPath.includes('/') ? fromPath.slice(0, fromPath.lastIndexOf('/')) : ''
  const path = normalizePath(h.startsWith('/') ? h : dir ? `${dir}/${h}` : h)
  if (!path) return null
  if (idx.paths.has(path)) return path
  // `[x](other)` without the extension, as Obsidian writes them.
  for (const ext of MARKDOWN_EXT) if (idx.paths.has(`${path}.${ext}`)) return `${path}.${ext}`
  return null
}

const indexes = new WeakMap<FileTree, NoteIndex>()

/** The notes of a tree, indexed once per tree (a new tree arrives when the area changes on disk). */
export function treeIndex(tree: FileTree | undefined): NoteIndex {
  if (!tree) return buildIndex([])
  let idx = indexes.get(tree)
  if (!idx) {
    const notes: NoteRef[] = []
    const walk = (ns: TreeNode[]) => {
      for (const n of ns) {
        if (n.dir) walk(n.children ?? [])
        else if (n.kind === 'note') notes.push({ path: n.path, title: n.title })
      }
    }
    walk(tree.nodes)
    idx = buildIndex(notes)
    indexes.set(tree, idx)
  }
  return idx
}
