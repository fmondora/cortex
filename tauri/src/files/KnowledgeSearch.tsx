// T18c: unified local search. ⇧⌘F (or the search field at the top of Knowledge) opens a panel over the
// areas' knowledge: results come from Rust's index (`search_knowledge`, at most 200, debounced), grouped
// by source group, each with its snippet and the words found highlighted; filters by source group and
// by area. Return opens the item in a Knowledge tab at the match (notes in the editor, read-only items
// read-only); ⌘Return in a new tab. The footer shows the index's progress, with Stop / Resume.
// T21d (I15 B5): each hit reads as the Knowledge column does: the title first (a note's title, never
// its path), where it is as muted secondary text (the path, the bot, «Chat», «Session»), and a
// plain-text snippet cut on whole words with the match highlighted (`snippet.ts`).

import { useEffect, useMemo, useRef, useState } from 'react'
import { GitBranch, MessageSquare, ScrollText, Search } from 'lucide-react'
import type { Project, SearchGroup, SearchHit } from '../ipc/types'
import { docKey } from '../state/files'
import { docId } from '../state/knowledge'
import { useSearch, type AreaFilter } from '../state/search'
import { useApp } from '../state/store'
import { L, P, T } from '../ui/labels'
import { FileIcon } from './FileTree'
import { openInPane, openItemInPane } from './FilesPane'
import { useJump } from './jump'
import { hitLines, plainSnippet } from './snippet'
import { anyModKey, modKey, otherModKey, shortcutText } from '../ui/platform'

export const SEARCH_GROUPS: SearchGroup[] = ['notes', 'memories', 'history']
const GROUP_LABEL: Record<SearchGroup, string> = { notes: L.notesAndFiles, memories: L.botMemories, history: L.history }

/** A result's title as the Knowledge column shows it (a memory's tab keeps its bot: «MEMORY.md · Reviewer»). */
export const hitTitle = (h: SearchHit) => (h.kind === 'memory' ? h.title : hitLines(h).title)

/** Opens a result in its area's Knowledge pane, at the match. */
export function openHit(hit: SearchHit, newTab = false) {
  const app = useApp.getState()
  const area = app.boot?.projects.projects.find((p) => p.id.toUpperCase() === hit.areaId.toUpperCase())
  const pid = area?.id ?? hit.areaId
  if (!(app.selection.kind === 'project' && app.selection.id === pid)) app.select({ kind: 'project', id: pid })
  const at = { ...(hit.line ? { line: hit.line } : {}), ...(hit.term ? { term: hit.term } : {}) }
  if (hit.kind === 'note' || hit.kind === 'file') {
    const path = hit.ref.replace(/^file:/, '')
    useJump.getState().request(docKey(pid, path), at)
    openInPane(pid, path, newTab)
  } else {
    useJump.getState().request(docId(pid, hit.ref), at)
    openItemInPane(pid, { kind: hit.kind, ref: hit.ref, title: hitTitle(hit) }, newTab)
  }
}

/** Opens the search (from the field, a button or a test). */
export function openKnowledgeSearch(area: AreaFilter, query?: string) {
  useSearch.getState().show(area, query)
}

function HitIcon({ hit }: { hit: SearchHit }) {
  const cls = 'size-4 shrink-0 text-muted'
  if (hit.kind === 'memory') return <ScrollText className={cls} aria-hidden />
  if (hit.kind === 'chat') return <MessageSquare className={cls} aria-hidden />
  if (hit.kind === 'session') return <GitBranch className={cls} aria-hidden />
  return <FileIcon node={{ kind: hit.kind === 'note' ? 'note' : 'file', path: hit.ref }} />
}

function Snippet({ hit }: { hit: SearchHit }) {
  return (
    <span className="line-clamp-2 text-[12.5px] leading-5 text-muted" data-verbatim data-testid="search-snippet">
      {plainSnippet(hit.snippet, hit.plain).map((p, i) =>
        p.match ? (
          <mark key={i} className="rounded-sm bg-[color-mix(in_oklab,var(--accent)_22%,transparent)] px-0.5 text-fg">
            {p.text}
          </mark>
        ) : (
          <span key={i}>{p.text}</span>
        ),
      )}
    </span>
  )
}

function IndexFooter() {
  const status = useSearch((s) => s.status)
  const truncated = useSearch((s) => !!s.results?.truncated)
  let text: string
  let action: React.ReactNode = null
  const btn = 'shrink-0 rounded-full border border-line bg-panel px-2.5 py-0.5 text-[12px] hover:bg-hover'
  if (!status || status.state === 'waiting') text = P.indexWaiting
  else if (status.state === 'indexing') {
    text = T.indexing(status.done, status.total)
    action = (
      <button type="button" className={btn} onClick={() => void useSearch.getState().cancelIndex()}>
        {L.stopIndexing}
      </button>
    )
  } else if (status.state === 'cancelled') {
    text = P.indexCancelled
    action = (
      <button type="button" className={btn} onClick={() => void useSearch.getState().resumeIndex()}>
        {L.resumeIndexing}
      </button>
    )
  } else if (status.state === 'failed') text = status.message ?? P.indexCancelled
  else text = T.indexReady(status.items)
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-line px-5 py-2.5 text-[12px] text-muted">
      <span data-testid="index-status" data-state={status?.state ?? 'waiting'} aria-live="polite">
        {text}
      </span>
      {status?.inMemory && status.message && status.state !== 'failed' && <span data-testid="index-in-memory">{status.message}</span>}
      {action}
      {truncated && <span>{P.searchTruncated}</span>}
      <span className="ml-auto">{P.searchHint}</span>
    </div>
  )
}

function SearchPanel({ projects, onClose }: { projects: Project[]; onClose(): void }) {
  const query = useSearch((s) => s.query)
  const area = useSearch((s) => s.area)
  const group = useSearch((s) => s.group)
  const results = useSearch((s) => s.results)
  const pending = useSearch((s) => s.pending)
  const error = useSearch((s) => s.error)
  const [sel, setSel] = useState(0)
  const back = useRef<Element | null>(document.activeElement)
  const navigated = useRef(false)
  const names = useMemo(() => new Map(projects.map((p) => [p.id.toUpperCase(), p.name])), [projects])

  // The results in display order: by source group, Rust's ranking inside each.
  const grouped = useMemo(() => {
    const hits = query.trim() ? (results?.hits ?? []) : []
    return SEARCH_GROUPS.map((g) => ({ group: g, hits: hits.filter((h) => h.group === g) })).filter((x) => x.hits.length)
  }, [results, query])
  const flat = useMemo(() => grouped.flatMap((g) => g.hits), [grouped])

  useEffect(
    () => () => {
      if (!navigated.current && back.current instanceof HTMLElement && back.current.isConnected) back.current.focus()
    },
    [],
  )
  useEffect(() => setSel(0), [results])
  useEffect(() => {
    document.getElementById(`ks-${sel}`)?.scrollIntoView?.({ block: 'nearest' })
  }, [sel])

  const pick = (h: SearchHit | undefined, newTab: boolean) => {
    if (!h) return
    navigated.current = true
    onClose()
    openHit(h, newTab)
  }
  const q = query.trim()
  const chip = (value: SearchGroup | null, label: string) => (
    <button
      key={value ?? 'all'}
      type="button"
      role="radio"
      aria-checked={group === value}
      onClick={() => useSearch.getState().setGroup(value)}
      className={`rounded-full px-2.5 py-0.5 text-[12px] transition-colors duration-150 ${group === value ? 'bg-panel text-fg shadow-sm' : 'text-muted hover:text-fg'}`}
    >
      {label}
    </button>
  )
  let i = -1
  return (
    <div className="fixed inset-0 z-50" role="presentation">
      <div className="absolute inset-0 bg-black/15" onMouseDown={onClose} aria-hidden />
      <div
        role="dialog"
        aria-modal="true"
        aria-label={L.searchKnowledge}
        data-testid="knowledge-search"
        className="palette-enter absolute top-[10vh] left-1/2 flex max-h-[80vh] w-[min(720px,94vw)] -translate-x-1/2 flex-col overflow-hidden rounded-2xl border border-line bg-panel shadow-[0_24px_60px_-20px_rgb(0_0_0/0.35)]"
      >
        <div className="flex items-center gap-3 px-5">
          <Search className="size-4 shrink-0 text-muted" aria-hidden />
          <input
            autoFocus
            value={query}
            onChange={(e) => useSearch.getState().setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
                e.preventDefault()
                const d = e.key === 'ArrowDown' ? 1 : -1
                setSel((x) => (flat.length ? (x + d + flat.length) % flat.length : 0))
              } else if (e.key === 'Enter') {
                e.preventDefault()
                pick(flat[sel], anyModKey(e))
              } else if (e.key === 'Escape') {
                e.preventDefault()
                onClose()
              }
            }}
            role="combobox"
            aria-expanded
            aria-controls="ks-list"
            aria-activedescendant={flat[sel] ? `ks-${sel}` : undefined}
            aria-label={L.searchKnowledge}
            placeholder={P.searchPlaceholder}
            className="min-w-0 flex-1 bg-transparent py-4 text-[16px] placeholder:text-muted/70 focus:outline-none"
          />
          <kbd className="shrink-0 rounded-md bg-hover px-1.5 py-px text-[11.5px] text-muted">esc</kbd>
        </div>
        <div className="flex flex-wrap items-center gap-2 border-t border-line px-5 py-2">
          <div role="radiogroup" aria-label={L.searchSources} className="flex rounded-full bg-hover p-0.5">
            {chip(null, L.allSources)}
            {SEARCH_GROUPS.map((g) => chip(g, GROUP_LABEL[g]))}
          </div>
          <select
            aria-label={L.searchArea}
            value={area}
            onChange={(e) => useSearch.getState().setArea(e.target.value)}
            className="ml-auto max-w-[220px] rounded-full border border-line bg-panel px-2.5 py-0.5 text-[12.5px]"
          >
            <option value="all">{L.allAreas}</option>
            {projects.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
        </div>
        <ul id="ks-list" role="listbox" aria-label={L.searchResults} aria-busy={pending} className="min-h-0 flex-1 overflow-y-auto border-t border-line p-1.5">
          {error && (
            <li role="alert" className="px-3 py-4 text-[13.5px] text-muted">
              {error}
            </li>
          )}
          {!q && <li className="px-3 py-6 text-center text-[13.5px] leading-6 text-muted">{P.searchTypeToStart}</li>}
          {q && !pending && !error && results && flat.length === 0 && <li className="px-3 py-6 text-center text-[14px] text-muted">{T.noSearchHits(q)}</li>}
          {grouped.map((g) => (
            <li key={g.group} role="presentation" data-testid="search-group" data-group={g.group}>
              <p className="flex items-center gap-2 px-3 pt-2 pb-1 text-[12px] font-medium text-muted">
                <span>{GROUP_LABEL[g.group]}</span>
                <span className="tabular-nums" data-testid="search-group-count">
                  {g.hits.length}
                </span>
              </p>
              <ul role="group" aria-label={GROUP_LABEL[g.group]}>
                {g.hits.map((h) => {
                  i++
                  const me = i
                  const lines = hitLines(h)
                  return (
                    <li
                      key={`${h.areaId}|${h.ref}`}
                      id={`ks-${me}`}
                      role="option"
                      aria-selected={me === sel}
                      data-testid="search-hit"
                      data-kind={h.kind}
                      data-area={h.areaId}
                      data-ref={h.ref}
                      onMouseMove={() => me !== sel && setSel(me)}
                      onClick={(e) => pick(h, anyModKey(e))}
                      className={`flex cursor-default gap-3 rounded-xl px-3 py-2 transition-colors duration-100 ${me === sel ? 'bg-active' : ''}`}
                    >
                      <span className="pt-0.5">
                        <HitIcon hit={h} />
                      </span>
                      <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                        <span className="flex min-w-0 items-baseline gap-2">
                          <span className="min-w-0 shrink-0 truncate text-[14px] max-w-[60%]" data-verbatim data-testid="search-hit-title" title={lines.title}>
                            {lines.title}
                          </span>
                          {lines.where !== lines.title && (
                            <span className="min-w-0 truncate text-[12px] text-muted" data-verbatim data-testid="search-hit-where" title={lines.where}>
                              {lines.where}
                            </span>
                          )}
                          {area === 'all' && (
                            <span className="ml-auto shrink-0 text-[12px] text-muted" data-verbatim>
                              {names.get(h.areaId.toUpperCase()) ?? ''}
                            </span>
                          )}
                        </span>
                        <Snippet hit={h} />
                      </span>
                    </li>
                  )
                })}
              </ul>
            </li>
          ))}
        </ul>
        <IndexFooter />
      </div>
    </div>
  )
}

/** ⇧⌘F: the search over the selected area (every area when a bot or nothing is selected). */
export function KnowledgeSearch() {
  const open = useSearch((s) => s.open)
  const api = useApp((s) => s.api)
  const projects = useApp((s) => s.boot?.projects.projects ?? [])

  useEffect(() => {
    if (api) useSearch.getState().setApi(api)
  }, [api])

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (modKey(e) && e.shiftKey && !e.altKey && !otherModKey(e) && e.key.toLowerCase() === 'f') {
        e.preventDefault()
        const s = useSearch.getState()
        if (s.open) {
          s.hide()
          return
        }
        const sel = useApp.getState().selection
        s.show(sel.kind === 'project' ? sel.id : 'all')
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  if (!open) return null
  return <SearchPanel projects={projects} onClose={() => useSearch.getState().hide()} />
}

/** The search field at the top of the Knowledge column: typing in it opens the search with the text. */
export function SearchField({ place }: { place: string }) {
  const [v, setV] = useState('')
  const area: AreaFilter = place.toLowerCase().startsWith('bot:') ? 'all' : place
  const go = (text: string) => {
    setV('')
    openKnowledgeSearch(area, text)
  }
  return (
    <label title={`${L.searchKnowledge} (${shortcutText('⇧⌘F')})`} className="mb-3 flex min-w-0 items-center gap-2 rounded-xl border border-line bg-panel px-2.5 py-1.5 text-[13px] focus-within:border-[color-mix(in_oklab,var(--accent)_45%,var(--line))]">
      <Search className="size-3.5 shrink-0 text-muted" aria-hidden />
      <input
        type="search"
        aria-label={L.searchKnowledge}
        data-testid="knowledge-search-field"
        value={v}
        placeholder={P.searchFieldPlaceholder}
        onChange={(e) => go(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault()
            go(v)
          }
        }}
        className="min-w-0 flex-1 truncate bg-transparent placeholder:text-muted/70 focus:outline-none"
      />
      <kbd className="shrink-0 rounded bg-hover px-1 font-sans text-[11px] text-muted">{shortcutText('⇧⌘F')}</kbd>
    </label>
  )
}
