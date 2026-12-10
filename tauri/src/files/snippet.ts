// T21d (I15 B5): a search hit as the user reads it. Rust (`search/snippet.rs`) already sends a plain-text
// snippet; the same rules run here on what arrives, so a snippet from an older build (or the fake
// backend) never shows `**`, code fences, link syntax or frontmatter, and starts and ends on whole
// words with «…». Idempotent on a snippet that is already plain. The match stays highlighted.

import type { SearchHit, SnippetPart } from '../ipc/types'
import { chatTitle, L, T } from '../ui/labels'
import { splitPath } from '../ui/platform'

const OPEN = '\u0001'
const CLOSE = '\u0002'
const ELLIPSIS = '…'

const unmarked = (s: string) => s.replace(/[\u0001\u0002]/g, '')

function yamlish(line: string): boolean {
  const t = unmarked(line).trim()
  if (!t || t === '-' || t.startsWith('- ')) return true
  const i = t.indexOf(':')
  return i > 0 && /^[\p{L}\p{N}_\- ]+$/u.test(t.slice(0, i))
}

function isRule(t: string): boolean {
  t = t.trim()
  if (t.length < 3) return false
  return /^[- ]+$/.test(t) || /^[* ]+$/.test(t) || /^[_ ]+$/.test(t) || (t.includes('-') && /^[|\-: ]+$/.test(t))
}

function block(line: string): string {
  let s = line.trimStart()
  for (;;) {
    const before = s
    s = s.replace(/^#{1,6} +/, '').replace(/^> ?/, '').replace(/^[-*+] +/, '').replace(/^\d{1,9}[.)] +/, '').replace(/^\[[ xX]\] +/, '')
    if (s === before) return s
  }
}

/** Inline markdown to plain text (links keep their text, wikilinks their alias, markers go). */
function inline(s: string): string {
  return (
    s
      // [[target|alias]] → alias (or target)
      .replace(/\[\[([^\]]*)\]\]/g, (_, inner: string) => inner.split('|').pop() ?? inner)
      // ![alt](url), [text](url), [text][ref] → the text
      .replace(/!?\[([^\]]*)\](?:\([^)]*\)|\[[^\]]*\])/g, '$1')
      // <tag …>, </tag>
      .replace(/<\/?[A-Za-z][A-Za-z0-9]*(?:\s[^>]*)?>/g, ' ')
      .replace(/~~|==/g, '')
      .replace(/[`*]/g, '')
      // `_` around words, never inside one (snake_case)
      .replace(/(^|[^\p{L}\p{N}])_+|_+(?=[^\p{L}\p{N}]|$)/gu, '$1')
  )
}

const collapse = (s: string) => s.split(/\s+/).filter(Boolean).join(' ')

function strip(body: string, cutStart: boolean, dropFrontmatter: boolean): [string, boolean] {
  const lines = body.split('\n')
  const fence = (l: string) => unmarked(l).trim() === '---'
  let from = 0
  if (dropFrontmatter && lines.length) {
    if (!cutStart && fence(lines[0])) {
      const p = lines.slice(1).findIndex((l) => fence(l) || unmarked(l).trim() === '...')
      from = p >= 0 ? p + 2 : lines.length
    } else if (cutStart) {
      const c = lines.findIndex(fence)
      if (c >= 0) {
        const yaml = lines.slice(1, c).every(yamlish)
        if ((c >= 2 && yaml) || (c === 1 && yamlish(lines[0]) && unmarked(lines[0]).includes(':'))) from = c + 1
      }
    }
  }
  let out = ''
  for (const l of lines.slice(from)) {
    const t = unmarked(l).trim()
    if (t.startsWith('```') || t.startsWith('~~~') || isRule(t)) continue
    const row = t.startsWith('|') ? l.replace(/\|/g, ' ') : l
    out += inline(block(row)) + ' '
  }
  return [collapse(out), from > 0]
}

const LEAD = /^[,;:.)\]\-–—|/ ]+/
const TRAIL = /[,;:(\[\-–—|/ ]+$/

function wordCut(text: string, cutStart: boolean, wholeStart: boolean, cutEnd: boolean): string {
  let s = text.trim()
  if (cutStart && !wholeStart) {
    const sp = s.indexOf(' ')
    if (sp >= 0 && !/[\u0001\u0002]/.test(s.slice(0, sp))) s = s.slice(sp).trimStart()
    s = s.replace(LEAD, '')
  }
  if (cutEnd) {
    const sp = s.lastIndexOf(' ')
    if (sp >= 0 && !/[\u0001\u0002]/.test(s.slice(sp))) s = s.slice(0, sp).trimEnd()
    s = s.replace(TRAIL, '')
  }
  if (!s) return ''
  return `${cutStart ? ELLIPSIS : ''}${s}${cutEnd ? ELLIPSIS : ''}`
}

/** A raw snippet (marks between \u0001 and \u0002, `…` where it was cut) as plain text, marks kept. */
export function plainSnippetText(raw: string): string {
  const cutStart = raw.startsWith(ELLIPSIS)
  const cutEnd = raw.length > 1 && raw.endsWith(ELLIPSIS)
  let body = cutStart ? raw.slice(1) : raw
  if (cutEnd) body = body.slice(0, -1)
  body = body.replace(/\r\n/g, '\n').replace(/[\r\t]/g, ' ')
  const hadMark = body.includes(OPEN)
  const keeps = ([s]: [string, boolean]) => s !== '' && (!hadMark || s.includes(OPEN))
  let pick = strip(body, cutStart, true)
  if (!keeps(pick)) {
    const light = strip(body, cutStart, false)
    pick = keeps(light) ? light : [collapse(body.replace(/[*`]/g, '')), false]
  }
  return wordCut(pick[0], cutStart, pick[1], cutEnd)
}

/** The snippet's parts as plain text (the matches still marked). `plain`: Rust already made it so. */
export function plainSnippet(parts: SnippetPart[], plain = false): SnippetPart[] {
  if (plain) return parts
  const raw = parts.map((p) => (p.match ? `${OPEN}${p.text}${CLOSE}` : p.text)).join('')
  const out: SnippetPart[] = []
  let cur = ''
  let inside = false
  for (const ch of plainSnippetText(raw)) {
    if (ch === OPEN || ch === CLOSE) {
      if (cur) out.push({ text: cur, match: inside })
      cur = ''
      inside = ch === OPEN
    } else cur += ch
  }
  if (cur) out.push({ text: cur, match: inside })
  return out
}

/** A note's name without its extension. */
const noteName = (path: string) => {
  const name = splitPath(path).pop() ?? path
  return name.replace(/\.(md|markdown)$/i, '') || name
}

/** A hit's main line (the title, as the Knowledge column shows it) and its secondary text (where it
 *  is: the path of a note or file, the bot of a memory, «Chat», «Session»). */
export function hitLines(h: Pick<SearchHit, 'kind' | 'ref' | 'title'>): { title: string; where: string } {
  if (h.kind === 'note' || h.kind === 'file') {
    const path = h.ref.replace(/^file:/, '')
    const title = !h.title.trim() || h.title === path ? (h.kind === 'note' ? noteName(path) : (splitPath(path).pop() ?? path)) : h.title
    return { title, where: path }
  }
  if (h.kind === 'memory') {
    const at = h.title.lastIndexOf(' · ')
    return at > 0 ? { title: h.title.slice(0, at), where: T.memoriesOf(h.title.slice(at + 3)) } : { title: h.title, where: L.botMemories }
  }
  if (h.kind === 'chat') return { title: chatTitle(h.title), where: L.chat }
  return { title: h.title, where: L.session }
}
