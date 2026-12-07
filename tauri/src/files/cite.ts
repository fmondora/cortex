// T18d: citations. `cortex_search` / `cortex_read` return a stable reference per item and line range,
// `cortex:<AREA-ID>/<item ref, percent-encoded>#L<from>-<to>` (Rust: `search/tools.rs`). An Ask answer
// links to them; a click opens the item in its area's Knowledge pane, in a new tab, at the cited lines
// (notes and files in the editor with the lines selected, read-only items with the lines shown).

import type { TabItem } from './tabs'
import { useJump } from './jump'
import { docKey, useFiles } from '../state/files'
import { docId, useKnowledge } from '../state/knowledge'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L } from '../ui/labels'

export type Cite = { area: string; ref: string; lines: [number, number] | null }

const UUID = /^[0-9A-F]{8}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{12}$/i

/** A `cortex:` reference, or null. */
export function parseCite(href: string): Cite | null {
  const rest = href.trim().startsWith('cortex:') ? href.trim().slice('cortex:'.length) : null
  if (rest === null) return null
  const hash = rest.indexOf('#')
  const main = hash < 0 ? rest : rest.slice(0, hash)
  const frag = hash < 0 ? '' : rest.slice(hash + 1)
  const slash = main.indexOf('/')
  if (slash < 0) return null
  const area = main.slice(0, slash)
  if (!UUID.test(area)) return null
  let ref: string
  try {
    ref = decodeURIComponent(main.slice(slash + 1))
  } catch {
    return null
  }
  if (!/^(file|memory|chat|session):./.test(ref)) return null
  const m = /^L(\d+)(?:-L?(\d+))?$/.exec(frag)
  const from = m ? Number(m[1]) : 0
  const lines: [number, number] | null = m && from >= 1 ? [from, Math.max(from, Number(m[2] ?? m[1]))] : null
  return { area: area.toUpperCase(), ref, lines }
}

/** What a citation points at, in words: the file, the memory, «Chat», «Session», with the lines. */
export function citeLabel(c: Cite): string {
  const what = c.ref.startsWith('file:')
    ? c.ref.slice(5)
    : c.ref.startsWith('memory:')
      ? c.ref.split(':').slice(2).join(':')
      : c.ref.startsWith('chat:')
        ? L.chat
        : L.session
  if (!c.lines) return what
  const [a, b] = c.lines
  return a === b ? `${what}, line ${a}` : `${what}, lines ${a}–${b}`
}

/** The tab of a read-only item: its title from the area's Knowledge lists, if known. */
function itemOf(place: string, c: Cite): TabItem {
  const kind = c.ref.split(':')[0] as 'memory' | 'chat' | 'session'
  const s = useKnowledge.getState().sources[place]
  const known = s?.history.find((h) => h.ref === c.ref) ?? s?.memories.flatMap((m) => m.items.map((i) => ({ ...i, title: `${i.title} · ${m.botName}` }))).find((i) => i.ref === c.ref)
  const title = known?.title ?? (kind === 'memory' ? c.ref.split(':').slice(2).join(':') : kind === 'chat' ? L.chat : L.session)
  return { kind, ref: c.ref, title }
}

/** Opens a citation (in a new tab: the Ask tab stays). `false` if it is not a citation or its area is gone. */
export function openCitation(href: string, newTab = true): boolean {
  const c = parseCite(href)
  if (!c) return false
  const app = useApp.getState()
  const area = app.boot?.projects.projects.find((p) => p.id.toUpperCase() === c.area)
  if (!area) return false
  const pid = area.id
  if (!(app.selection.kind === 'project' && app.selection.id === pid)) app.select({ kind: 'project', id: pid })
  const at = c.lines ? { line: c.lines[0], toLine: c.lines[1] } : {}
  if (c.ref.startsWith('file:')) {
    const path = c.ref.slice(5)
    useJump.getState().request(docKey(pid, path), at)
    useFiles.getState().openFile(pid, path, false, { newTab })
  } else {
    useJump.getState().request(docId(pid, c.ref), at)
    useFiles.getState().openItem(pid, itemOf(pid, c), { newTab })
  }
  useWork.getState().setPane(pid, 'files')
  return true
}
