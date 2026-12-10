// ⌘P: quick open a file of the selected project. Rust does the fuzzy search (`quick_open`, off the UI
// thread); with an empty query recents first, then the tree's files. Enter opens in the Files pane,
// ⌘Enter next to the chat.

import { useEffect, useMemo, useRef, useState } from 'react'
import { Clock, Search } from 'lucide-react'
import type { Hit, TreeNode } from '../ipc/types'
import { useFiles } from '../state/files'
import { useApp, useSelectedProject } from '../state/store'
import { FileIcon } from './FileTree'
import { openBeside, openInPane, QUICK_OPEN_EVENT } from './FilesPane'
import { dirName, fileIndex } from './tree'
import { L } from '../ui/labels'
import { AreaMark } from '../shell/AreaMark'
import { anyModKey, shortcutText } from '../ui/platform'

const LIMIT = 12
const NO_RECENTS: string[] = []

const asHit = (n: TreeNode): Hit => ({ path: n.path, name: n.name, kind: n.kind ?? 'file', ...(n.title ? { title: n.title } : {}), score: 0, indices: [] })

/** File search in a project: Rust for a full query, recents + tree for an empty one. */
export function useFileSearch(projectId: string, query: string, limit = LIMIT) {
  const api = useFiles((s) => s.api)
  const tree = useFiles((s) => s.trees[projectId])
  const recents = useFiles((s) => s.recents[projectId] ?? NO_RECENTS)
  const [hits, setHits] = useState<Hit[] | null>(null)
  const seq = useRef(0)
  const q = query.trim()

  useEffect(() => {
    if (!tree) void useFiles.getState().loadTree(projectId)
  }, [projectId, tree])

  useEffect(() => {
    const my = ++seq.current
    if (!q || !api) {
      setHits(null)
      return
    }
    api.quickOpen(projectId, q, limit).then(
      (h) => my === seq.current && setHits(h),
      () => my === seq.current && setHits([]),
    )
  }, [api, projectId, q, limit])

  const fallback = useMemo(() => {
    const idx = tree ? fileIndex(tree.nodes) : new Map<string, TreeNode>()
    const rec = recents.map((p) => idx.get(p)).filter((n): n is TreeNode => !!n)
    const seen = new Set(rec.map((n) => n.path))
    const rest: TreeNode[] = []
    for (const n of idx.values()) {
      if (rest.length + rec.length >= limit) break
      if (!seen.has(n.path)) rest.push(n)
    }
    return [...rec, ...rest].slice(0, limit).map(asHit)
  }, [tree, recents, limit])

  return { results: q ? (hits ?? []) : fallback, recents: new Set(recents), pending: !!q && hits === null }
}

/** Highlights the matching characters (indexes on the whole path, in characters). */
export function Hl({ text, idx, from }: { text: string; idx: Set<number>; from: number }) {
  return (
    <>
      {[...text].map((ch, i) =>
        idx.has(from + i) ? (
          <span key={i} className="font-semibold text-accent">
            {ch}
          </span>
        ) : (
          ch
        ),
      )}
    </>
  )
}

export function HitLabel({ hit }: { hit: Hit }) {
  const dir = dirName(hit.path)
  const idx = new Set(hit.indices)
  const from = dir ? [...dir].length + 1 : 0
  return (
    <span className="min-w-0 flex-1 truncate text-[14px]">
      <Hl text={hit.name} idx={idx} from={from} />
      {dir && (
        <span className="ml-2 text-[12.5px] text-muted">
          <Hl text={dir} idx={idx} from={0} />
        </span>
      )}
      {hit.title && hit.title !== hit.name.replace(/\.(md|markdown)$/i, '') && <span className="ml-2 text-[12.5px] text-muted">· {hit.title}</span>}
    </span>
  )
}

function QuickOpenPanel({ projectId, projectName, onClose }: { projectId: string; projectName: string; onClose(): void }) {
  const missing = useApp((s) => s.boot?.projects.projects.find((p) => p.id === projectId)?.missing)
  const [q, setQ] = useState('')
  const [sel, setSel] = useState(0)
  const { results, recents } = useFileSearch(projectId, q)
  const back = useRef<Element | null>(document.activeElement)
  const navigated = useRef(false)

  useEffect(
    () => () => {
      // Closed without opening anything: focus goes back where it was.
      if (!navigated.current && back.current instanceof HTMLElement && back.current.isConnected) back.current.focus()
    },
    [],
  )
  useEffect(() => setSel(0), [q])
  useEffect(() => {
    document.getElementById(`qo-${sel}`)?.scrollIntoView?.({ block: 'nearest' })
  }, [sel])

  const pick = (h: Hit | undefined, beside: boolean) => {
    if (!h) return
    navigated.current = true
    onClose()
    if (beside) openBeside(projectId, h.path)
    else openInPane(projectId, h.path)
  }

  return (
    <div className="fixed inset-0 z-50" role="presentation">
      <div className="absolute inset-0 bg-black/15" onMouseDown={onClose} aria-hidden />
      <div
        role="dialog"
        aria-modal="true"
        aria-label={`Quick open a file of ${projectName}`}
        className="palette-enter absolute top-[14vh] left-1/2 w-[min(580px,92vw)] -translate-x-1/2 overflow-hidden rounded-2xl border border-line bg-panel shadow-[0_24px_60px_-20px_rgb(0_0_0/0.35)]"
      >
        <div className="flex items-center gap-3 px-5">
          {/* T22c: the area's mark names where the search runs. */}
          <span data-testid="quick-open-area" className="flex shrink-0 items-center gap-1.5">
            <AreaMark area={{ id: projectId, name: projectName, missing }} size={20} />
            <Search className="size-4 shrink-0 text-muted" aria-hidden />
          </span>
          <input
            autoFocus
            value={q}
            onChange={(e) => setQ(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
                e.preventDefault()
                const d = e.key === 'ArrowDown' ? 1 : -1
                setSel((i) => (results.length ? (i + d + results.length) % results.length : 0))
              } else if (e.key === 'Enter') {
                e.preventDefault()
                pick(results[sel], anyModKey(e))
              } else if (e.key === 'Escape') {
                e.preventDefault()
                onClose()
              }
            }}
            role="combobox"
            aria-expanded
            aria-controls="qo-list"
            aria-activedescendant={results[sel] ? `qo-${sel}` : undefined}
            aria-label="File name"
            placeholder={`Open a file of ${projectName}…`}
            className="min-w-0 flex-1 bg-transparent py-4 text-[16px] placeholder:text-muted/70 focus:outline-none"
          />
          <kbd className="shrink-0 rounded-md bg-hover px-1.5 py-px text-[11.5px] text-muted">esc</kbd>
        </div>
        <ul id="qo-list" role="listbox" aria-label={L.quickOpenResults} className="max-h-[52vh] overflow-y-auto border-t border-line p-1.5">
          {results.length === 0 && (
            <li className="px-3 py-6 text-center text-[14px] text-muted">{q.trim() ? `No file looks like “${q.trim()}”.` : `No files in ${projectName} yet.`}</li>
          )}
          {results.map((h, i) => (
            <li
              key={h.path}
              id={`qo-${i}`}
              role="option"
              aria-selected={i === sel}
              onMouseMove={() => i !== sel && setSel(i)}
              onClick={(e) => pick(h, anyModKey(e))}
              className={`flex cursor-default items-center gap-3 rounded-xl px-3 py-2 transition-colors duration-100 ${i === sel ? 'bg-active' : ''}`}
            >
              <FileIcon node={h} />
              <HitLabel hit={h} />
              {!q.trim() && recents.has(h.path) && <Clock className="size-3.5 shrink-0 text-muted/70" aria-label="recent" />}
            </li>
          ))}
        </ul>
        <p className="border-t border-line px-5 py-2.5 text-[12px] text-muted">{shortcutText('↑↓ picks · Return opens · ⌘Return beside the chat · Esc closes')}</p>
      </div>
    </div>
  )
}

/** ⌘P (or the «Quick open» button): only with a project selected. */
export function QuickOpen() {
  const project = useSelectedProject()
  const selection = useApp((s) => s.selection)
  const [open, setOpen] = useState(false)
  const active = selection.kind === 'project' && !!project

  useEffect(() => {
    if (!active) {
      setOpen(false)
      return
    }
    const onKey = (e: KeyboardEvent) => {
      if (anyModKey(e) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'p') {
        e.preventDefault()
        setOpen((o) => !o)
      }
    }
    const onEvt = () => setOpen(true)
    window.addEventListener('keydown', onKey)
    window.addEventListener(QUICK_OPEN_EVENT, onEvt)
    return () => {
      window.removeEventListener('keydown', onKey)
      window.removeEventListener(QUICK_OPEN_EVENT, onEvt)
    }
  }, [active])

  if (!open || !project) return null
  return <QuickOpenPanel projectId={project.id} projectName={project.name} onClose={() => setOpen(false)} />
}
