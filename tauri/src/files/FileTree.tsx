// The file tree: filter, «Notes» folder, keyboard (↑↓ → ← Enter Home End Esc, type-ahead). T21a:
// one tree per area, in the Knowledge column (`compact`); the pane's new-tab view shows the recents
// (`Recents`) instead. Open folders live in the store; focus belongs to the tree. The rows are flat
// (`aria-level`, `aria-setsize`, `aria-posinset`) and windowed (`useWindow`): only those in the
// column's viewport are in the DOM, however many notes the area has.

import { Fragment, memo, useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from 'react'
import { ChevronRight, Clock, File, FileCode, Folder, FolderOpen, Image as ImageIcon, NotebookText, Search, X } from 'lucide-react'
import type { TreeNode } from '../ipc/types'
import { useFiles } from '../state/files'
import { useKnowledge } from '../state/knowledge'
import { useApp } from '../state/store'
import { L, P, T } from '../ui/labels'
import { ancestors, collectNotes, dirKey, filterTree, fmtBytes, nodeAt, rowPositions, SMART, SMART_OPEN_LIMIT, visibleRows, type Row } from './tree'
import { useWindow } from './windowed'
import { useNoteMenu } from './PinMenu'
import { anyModKey, splitPath } from '../ui/platform'

const EMPTY: TreeNode[] = []
const NO_RECENTS: string[] = []
/** T21a: the filter waits this long after the last key before it reruns. */
export const FILTER_DEBOUNCE_MS = 120
/** The last breadcrumb request each area's tree has revealed. */
const revealed = new Map<string, number>()
/** Type-ahead: letters typed within this window make one prefix. */
const TYPEAHEAD_MS = 700

/** The row heights (fixed: the rows are windowed). */
export const TREE_ROW_PX = { compact: 28, full: 32 }

export function FileIcon({ node, className = 'size-4' }: { node: Pick<TreeNode, 'kind' | 'path'>; className?: string }) {
  const cls = `${className} shrink-0 text-muted`
  if (node.kind === 'note') return <NotebookText className={cls} aria-hidden />
  if (node.kind === 'image') return <ImageIcon className={cls} aria-hidden />
  if (/\.(ts|tsx|js|jsx|rs|swift|py|go|rb|java|kt|c|h|cpp|sh|json|toml|ya?ml|css|html)$/i.test(node.path)) return <FileCode className={cls} aria-hidden />
  return <File className={cls} aria-hidden />
}

function Mark({ text, q }: { text: string; q: string }) {
  const at = q ? text.toLowerCase().indexOf(q) : -1
  if (at < 0) return <>{text}</>
  return (
    <>
      {text.slice(0, at)}
      <mark className="rounded-sm bg-[color-mix(in_oklab,var(--accent)_20%,transparent)] text-fg">{text.slice(at, at + q.length)}</mark>
      {text.slice(at + q.length)}
    </>
  )
}

/** Breadcrumbs: project / folder / … / file. Folders lead back to the tree open there. They start
 *  below the Files tab: the project folder, with no «file» repeating the tab. */
/** T21c: a file's folders, shortened in the middle when narrow: the first and the last stay. */
export function middleFolders<T>(crumbs: T[], compact: boolean): (T | null)[] {
  return compact && crumbs.length > 2 ? [crumbs[0], null, crumbs[crumbs.length - 1]] : crumbs
}

export function Breadcrumb({ projectId, projectName, path, isFile, compact = false }: { projectId: string; projectName: string; path: string | null; isFile: boolean; compact?: boolean }) {
  const browseTo = useFiles((s) => s.browse)
  // T21a: the tree lives in the Knowledge column: a folder crumb shows it there (Folders, group open).
  const browse = (pid: string, dir: string | null) => {
    if (dir !== null) {
      if (useApp.getState().settings.notesView !== 'folders') useApp.getState().updateSettings({ notesView: 'folders' })
      if ((useKnowledge.getState().collapsed[pid] ?? []).includes('notes')) useKnowledge.getState().toggle(pid, 'notes')
    }
    browseTo(pid, dir)
  }
  const parts = path ? splitPath(path) : []
  const crumb = 'shrink-0 rounded-md px-1 transition-colors duration-150 hover:bg-hover hover:text-fg'
  if (isFile && parts.length > 0) {
    // T21c (I15 B2): the file name first, then its folders (shortened in the middle when narrow), the
    // full path in the tooltip: in a narrow pane the name is never the part that gets cut.
    const name = parts[parts.length - 1]
    const dirs = parts.slice(0, -1)
    const folders: { label: string; dir: string | null }[] = [{ label: projectName, dir: null }, ...dirs.map((d, i) => ({ label: d, dir: dirs.slice(0, i + 1).join('/') }))]
    const hidden = compact && folders.length > 2 ? folders.slice(1, -1).map((f) => f.label).join(' / ') : ''
    return (
      <nav aria-label={L.path} title={`${projectName} / ${parts.join(' / ')}`} data-testid="path-nav" className="flex min-w-0 flex-1 items-center gap-2 text-[13.5px] text-muted">
        <span data-crumb aria-current="page" data-testid="path-file" className="min-w-0 shrink truncate px-1 text-fg">
          {name}
        </span>
        <span data-testid="path-folders" className="flex min-w-0 flex-[1_1_0] items-center overflow-hidden text-[12.5px] whitespace-nowrap">
          {middleFolders(folders, compact).map((f, i) => (
            <Fragment key={f ? (f.dir ?? '') : '…'}>
              {i > 0 && <span className="shrink-0 px-0.5 opacity-60">/</span>}
              {f ? (
                <button type="button" data-crumb className={crumb} onClick={() => browse(projectId, f.dir)}>
                  {f.label}
                </button>
              ) : (
                <span className="shrink-0 px-0.5" title={hidden} data-testid="path-ellipsis">
                  …
                </span>
              )}
            </Fragment>
          ))}
        </span>
      </nav>
    )
  }
  return (
    <nav aria-label={L.path} className="flex min-w-0 items-center text-[13.5px] text-muted">
      <button type="button" data-crumb aria-current={parts.length === 0 ? 'page' : undefined} className={`${crumb} ${parts.length === 0 ? 'text-fg' : ''}`} onClick={() => browse(projectId, null)}>
        {projectName}
      </button>
      {parts.map((p, i) => {
        const sub = parts.slice(0, i + 1).join('/')
        return (
          <Fragment key={sub}>
            <span className="px-0.5 opacity-60">/</span>
            <button type="button" data-crumb className={crumb} onClick={() => browse(projectId, sub)}>
              {p}
            </button>
          </Fragment>
        )
      })}
    </nav>
  )
}

const TreeRow = memo(function TreeRow({
  rowKey,
  depth,
  top,
  pos,
  size: setSize,
  compact,
  current,
  open,
  icon,
  label,
  hint,
  trailing,
  tabbable,
  setRef,
  onFocus,
  onClick,
  menuPath,
  onMenu,
}: {
  rowKey: string
  depth: number
  top: number
  pos: number
  size: number
  compact?: boolean
  current?: boolean
  open?: boolean
  icon: ReactNode
  label: ReactNode
  /** T21c: the full text, as a tooltip (the label truncates). */
  hint: string
  trailing?: ReactNode
  tabbable: boolean
  setRef(key: string, el: HTMLDivElement | null): void
  onFocus(key: string): void
  onClick(key: string): void
  /** T23a: a file row's context menu (Pin to Knowledge). */
  menuPath?: string
  onMenu?(path: string, x: number, y: number): void
}) {
  const dir = open !== undefined
  return (
    <div
      ref={(el) => setRef(rowKey, el)}
      data-key={rowKey}
      role="treeitem"
      aria-level={depth + 1}
      aria-setsize={setSize}
      aria-posinset={pos}
      aria-expanded={dir ? open : undefined}
      aria-selected={dir ? undefined : !!current}
      tabIndex={tabbable ? 0 : -1}
      onFocus={() => onFocus(rowKey)}
      onClick={() => onClick(rowKey)}
      onContextMenu={
        menuPath && onMenu
          ? (e) => {
              e.preventDefault()
              onMenu(menuPath, e.clientX, e.clientY)
            }
          : undefined
      }
      style={{ top, paddingLeft: (compact ? 6 : 10) + depth * (compact ? 14 : 18) }}
      className={`absolute inset-x-0 flex cursor-default items-center rounded-lg transition-colors duration-150 outline-none select-none focus-visible:ring-2 focus-visible:ring-[color-mix(in_oklab,var(--accent)_45%,transparent)] ${
        compact ? 'h-7 gap-1.5 pr-2 text-[13.5px]' : 'h-8 gap-2 pr-3 text-[14px]'
      } ${current ? 'bg-active font-medium' : 'hover:bg-hover'}`}
    >
      {dir ? <ChevronRight className={`size-3.5 shrink-0 text-muted transition-transform duration-200 ${open ? 'rotate-90' : ''}`} aria-hidden /> : <span className="w-3.5 shrink-0" />}
      {icon}
      <span className="min-w-0 flex-1 truncate" title={hint}>
        {label}
      </span>
      {trailing}
    </div>
  )
})

/** T21a: the pane's new-tab view: the last files opened in the area (the tree is in the column). */
export function Recents({ projectId, onOpen }: { projectId: string; onOpen(path: string): void }) {
  const tree = useFiles((s) => s.trees[projectId])
  const recentsRaw = useFiles((s) => s.recents[projectId] ?? NO_RECENTS)
  // T21b: only the recents are looked up (the tree changes a few times a second while an agent writes).
  const nodes = tree?.nodes ?? EMPTY
  const recents = recentsRaw
    .map((p) => nodeAt(nodes, p))
    .filter((n): n is TreeNode => !!n && !n.dir)
    .slice(0, 5)
  if (!recents.length) return null
  return (
    <div className="mt-4 flex flex-wrap items-center gap-1.5" data-testid="recents">
      <span className="mr-1 flex items-center gap-1 text-[12.5px] text-muted">
        <Clock className="size-3.5" aria-hidden /> {L.recent}
      </span>
      {recents.map((n) => (
        <button
          key={n.path}
          type="button"
          title={n.path}
          onClick={() => onOpen(n.path)}
          className="flex items-center gap-1.5 rounded-full bg-hover px-2.5 py-1 text-[13px] transition-colors duration-150 hover:bg-active"
        >
          <FileIcon node={n} className="size-3.5" />
          {n.name}
        </button>
      ))}
    </div>
  )
}

/** The label a row is found by when typing ahead. */
const rowLabel = (r: Row) => (r.key === SMART ? 'Notes' : r.smart ? (r.node?.title ?? r.node?.name ?? '') : (r.node?.name ?? ''))

/** Filter + tree. `onOpen` opens the file (in the pane, usually). */
export function FileTree({ projectId, projectName, compact, onOpen }: { projectId: string; projectName: string; compact?: boolean; onOpen(path: string): void }) {
  const tree = useFiles((s) => s.trees[projectId])
  const error = useFiles((s) => s.treeErrors[projectId] ?? null)
  const expandedRaw = useFiles((s) => s.expanded[projectId])
  const current = useFiles((s) => s.open[projectId] ?? null)
  const browseDir = useFiles((s) => s.browseDir[projectId] ?? null)
  const browseSeq = useFiles((s) => s.browseSeq[projectId] ?? 0)
  const setExpanded = useFiles((s) => s.setExpanded)
  const [focusKey, setFocusKey] = useState<string | undefined>()
  const [filter, setFilter] = useState('')
  // T21a: the filter reruns 120 ms after the last key (the field itself follows every key).
  const [query, setQuery] = useState('')
  const q = query.trim().toLowerCase()
  const inputRef = useRef<HTMLInputElement>(null)
  const rowRefs = useRef(new Map<string, HTMLDivElement>())
  const pendingFocus = useRef<string | null>(null)
  const typed = useRef({ text: '', at: 0 })
  const noteMenu = useNoteMenu(projectId)

  useEffect(() => {
    if (!tree) void useFiles.getState().loadTree(projectId)
  }, [projectId, tree])

  useEffect(() => {
    if (filter === query) return
    // Cleared: at once (Escape, the × button); otherwise after the pause.
    if (!filter.trim()) {
      setQuery(filter)
      return
    }
    const t = setTimeout(() => setQuery(filter), FILTER_DEBOUNCE_MS)
    return () => clearTimeout(t)
  }, [filter, query])

  const nodes = tree?.nodes ?? EMPTY
  const shown = useMemo(() => filterTree(nodes, q), [nodes, q])
  const notes = useMemo(() => collectNotes(shown), [shown])
  // The «Notes» folder starts open only if there are few notes.
  const expanded = useMemo(() => expandedRaw ?? new Set(notes.length && notes.length <= SMART_OPEN_LIMIT ? [SMART] : []), [expandedRaw, notes.length])
  const isOpen = (key: string) => !!q || expanded.has(key)
  const rows = useMemo(() => visibleRows(shown, notes, (k) => !!q || expanded.has(k)), [shown, notes, expanded, q])
  const indexOf = useMemo(() => new Map(rows.map((r, i) => [r.key, i])), [rows])
  const positions = useMemo(() => rowPositions(rows), [rows])
  const rowPx = compact ? TREE_ROW_PX.compact : TREE_ROW_PX.full
  const win = useWindow(rows.length, rowPx)

  const tabbable = focusKey && indexOf.has(focusKey) ? focusKey : rows[0]?.key

  // T22d: the open file is scrolled into view once, when the tree first shows it (a restored place
  // reopens with its file visible; folders stay as they were saved, none is opened for it).
  const shownOnce = useRef(false)
  useLayoutEffect(() => {
    if (shownOnce.current || !current || q) return
    const i = indexOf.get(`f:${current}`) ?? indexOf.get(`n:${current}`)
    if (i === undefined) return
    shownOnce.current = true
    win.reveal(i)
  })

  /** Moves the focus to a row, scrolling it into view (and rendering it) if it is not on screen. */
  const focusRow = (key?: string) => {
    if (!key) return
    setFocusKey(key)
    const i = indexOf.get(key)
    if (i !== undefined) win.reveal(i)
    const el = rowRefs.current.get(key)
    if (el) {
      el.focus({ preventScroll: true })
      pendingFocus.current = null
    } else pendingFocus.current = key
  }
  // A row asked for focus before it was rendered (or before it existed: breadcrumbs): scrolled into
  // view and focused as soon as it is there.
  useLayoutEffect(() => {
    const key = pendingFocus.current
    if (!key) return
    const el = rowRefs.current.get(key)
    if (el) {
      pendingFocus.current = null
      const i = indexOf.get(key)
      if (i !== undefined) win.reveal(i)
      el.focus({ preventScroll: true })
    }
  })

  // From the breadcrumbs: opens the path down to the folder and moves the focus there, once per
  // request (a tree mounting later, e.g. Notes → Folders, does not take the focus again).
  useEffect(() => {
    if (!browseDir || !browseSeq || revealed.get(projectId) === browseSeq) return
    revealed.set(projectId, browseSeq)
    const key = dirKey(browseDir)
    setFilter('')
    setQuery('')
    setExpanded(projectId, (e) => new Set([...e, ...ancestors(browseDir).map(dirKey), key]))
    setFocusKey(key)
    pendingFocus.current = key
  }, [browseDir, browseSeq, projectId, setExpanded])

  const toggle = (key: string, to?: boolean) =>
    setExpanded(projectId, (cur) => {
      const n = new Set(expandedRaw ? cur : expanded)
      if (to ?? !n.has(key)) n.add(key)
      else n.delete(key)
      return n
    })

  const openRow = (r: Row | undefined) => {
    if (!r?.node || r.dir) return
    setFocusKey(r.key)
    onOpen(r.node.path)
  }

  /** Type-ahead: the next row (after the focused one, wrapping) whose label starts with the letters typed. */
  const typeAhead = (ch: string, from: number) => {
    const now = Date.now()
    const t = typed.current
    t.text = now - t.at < TYPEAHEAD_MS ? t.text + ch.toLowerCase() : ch.toLowerCase()
    t.at = now
    const n = rows.length
    // A repeated single letter cycles; a longer prefix may stay on the current row.
    const startAt = t.text.length === 1 ? from + 1 : from
    for (let k = 0; k < n; k++) {
      const r = rows[(startAt + k) % n]
      if (rowLabel(r).toLowerCase().startsWith(t.text)) return focusRow(r.key)
    }
  }

  const onTreeKey = (e: KeyboardEvent) => {
    const i = rows.findIndex((r) => r.key === tabbable)
    const r = rows[i]
    if (!r) return
    const open = r.dir && isOpen(r.key)
    let handled = true
    switch (e.key) {
      case 'ArrowDown':
        focusRow(rows[Math.min(i + 1, rows.length - 1)].key)
        break
      case 'ArrowUp':
        if (i === 0) inputRef.current?.focus()
        else focusRow(rows[i - 1].key)
        break
      case 'ArrowRight':
        if (r.dir && !open) toggle(r.key, true)
        else if (r.dir && rows[i + 1]?.parent === r.key) focusRow(rows[i + 1].key)
        break
      case 'ArrowLeft':
        if (open && !q) toggle(r.key, false)
        else focusRow(r.parent)
        break
      case 'Enter':
      case ' ':
        if (r.dir) {
          if (!q) toggle(r.key)
        } else openRow(r)
        break
      case 'Home':
        focusRow(rows[0].key)
        break
      case 'End':
        focusRow(rows[rows.length - 1].key)
        break
      case 'Escape':
        if (filter) {
          setFilter('')
          inputRef.current?.focus()
        } else handled = false
        break
      default:
        if (e.key.length === 1 && e.key !== ' ' && !anyModKey(e) && !e.altKey) typeAhead(e.key, i)
        else handled = false
    }
    if (handled) e.preventDefault()
  }

  const setRef = useRef((key: string, el: HTMLDivElement | null) => {
    if (el) rowRefs.current.set(key, el)
    else rowRefs.current.delete(key)
  }).current
  const onFocusRow = useRef((key: string) => setFocusKey(key)).current
  const clickRef = useRef<(key: string) => void>(() => undefined)
  clickRef.current = (key) => {
    const i = indexOf.get(key)
    const r = i === undefined ? undefined : rows[i]
    if (!r) return
    setFocusKey(key)
    if (r.dir) {
      if (!q) toggle(key)
    } else openRow(r)
  }
  const onClickRow = useRef((key: string) => clickRef.current(key)).current

  const size = compact ? 'size-3.5' : 'size-4'
  const renderRow = (r: Row, i: number) => {
    const common = { rowKey: r.key, depth: r.depth, top: i * rowPx, pos: positions.pos[i], size: positions.size[i], compact, tabbable: r.key === tabbable, setRef, onFocus: onFocusRow, onClick: onClickRow }
    if (r.key === SMART) {
      return (
        <TreeRow
          key={r.key}
          {...common}
          open={isOpen(SMART)}
          icon={<NotebookText className={`${size} shrink-0 text-accent`} aria-hidden />}
          label={<span className="font-medium">Notes</span>}
          hint="Notes"
          trailing={<span className="shrink-0 text-[12px] text-muted tabular-nums">{compact ? notes.length : `all .md · ${notes.length}`}</span>}
        />
      )
    }
    const n = r.node!
    if (r.dir) {
      const open = isOpen(r.key)
      return (
        <TreeRow
          key={r.key}
          {...common}
          open={open}
          icon={open ? <FolderOpen className={`${size} shrink-0 text-muted`} aria-hidden /> : <Folder className={`${size} shrink-0 text-muted`} aria-hidden />}
          label={<Mark text={n.name} q={q} />}
          hint={n.path}
          trailing={n.count > 0 ? <span className="shrink-0 text-[12px] text-muted/80 tabular-nums">{n.count}</span> : undefined}
        />
      )
    }
    const big = (n.size ?? 0) > 2 * 1024 * 1024
    return (
      <TreeRow
        key={r.key}
        {...common}
        current={n.path === current}
        menuPath={noteMenu.canPin ? n.path : undefined}
        onMenu={noteMenu.openAt}
        icon={<FileIcon node={n} className={size} />}
        hint={r.smart && n.title ? `${n.title} · ${n.path}` : n.path}
        label={
          r.smart && !compact ? (
            <>
              <Mark text={n.title ?? n.name} q={q} />
              <span className="ml-2 text-[12.5px] text-muted">
                <Mark text={n.path} q={q} />
              </span>
            </>
          ) : r.smart ? (
            <Mark text={n.title ?? n.name} q={q} />
          ) : (
            <Mark text={n.name} q={q} />
          )
        }
        trailing={
          compact ? (
            big && <span className="shrink-0 text-[11px] text-muted tabular-nums">{fmtBytes(n.size ?? 0)}</span>
          ) : big ? (
            <span className="shrink-0 rounded-full bg-hover px-2 py-px text-[11.5px] text-muted tabular-nums">large · {fmtBytes(n.size ?? 0)}</span>
          ) : (
            <span className="shrink-0 text-[12px] text-muted/80 tabular-nums">{fmtBytes(n.size ?? 0)}</span>
          )
        }
      />
    )
  }

  // The window, plus the tabbable row wherever it is (Tab must find it; focus must not be lost when
  // it scrolls away).
  const rendered: ReactNode[] = []
  for (let i = win.start; i < win.end; i++) rendered.push(renderRow(rows[i], i))
  const ti = tabbable === undefined ? undefined : indexOf.get(tabbable)
  if (ti !== undefined && (ti < win.start || ti >= win.end)) rendered.push(renderRow(rows[ti], ti))

  return (
    <div>
      <label
        className={`flex items-center gap-2.5 rounded-full border border-line bg-panel transition-[border-color] duration-150 focus-within:border-[color-mix(in_oklab,var(--accent)_45%,var(--line))] ${
          compact ? 'px-3 py-1.5' : 'mt-6 px-4 py-2.5'
        }`}
      >
        <Search className={`${size} shrink-0 text-muted`} aria-hidden />
        <input
          ref={inputRef}
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'ArrowDown' && rows[0]) {
              e.preventDefault()
              focusRow(rows[0].key)
            } else if (e.key === 'Enter') {
              // The filter may still be waiting: Enter uses what is typed now.
              const now = filter.trim().toLowerCase()
              if (!now) return
              if (now !== q) {
                setQuery(filter)
                const s = filterTree(nodes, now)
                openRow(visibleRows(s, collectNotes(s), () => true).find((r) => !r.dir))
              } else openRow(rows.find((r) => !r.dir))
            } else if (e.key === 'Escape' && filter) setFilter('')
          }}
          aria-label="Filter files by name"
          placeholder={compact ? 'Filter…' : 'Filter by name, title or tag…'}
          className={`min-w-0 flex-1 bg-transparent placeholder:text-muted/70 focus:outline-none ${compact ? 'text-[13.5px]' : 'text-[15px]'}`}
        />
        {filter && (
          <button
            type="button"
            onClick={() => {
              setFilter('')
              inputRef.current?.focus()
            }}
            aria-label="Clear the filter"
            className="grid size-6 place-items-center rounded-full text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
          >
            <X className="size-3.5" aria-hidden />
          </button>
        )}
      </label>

      {tree && (tree.truncated || tree.notesTruncated) && (
        <p className="mt-3 text-[12.5px] leading-5 text-muted">
          {tree.truncated ? 'Too many files: only some are shown.' : 'Over 5,000 notes: the others do not appear in the tree.'}
        </p>
      )}

      <div role="tree" aria-label={T.filesOf(projectName)} onKeyDown={onTreeKey} className={compact ? 'mt-3' : 'mt-6 -mx-2'}>
        {error ? (
          <p role="alert" className="px-3 py-6 text-[13.5px] text-muted">
            {error}
          </p>
        ) : !tree ? (
          <p className="px-3 py-6 text-[13.5px] text-muted" aria-busy="true">
            {P.readingFiles}
          </p>
        ) : nodes.length === 0 ? (
          <p className="fade-in px-3 py-8 text-center text-[14px] text-muted">No files in {projectName} yet.</p>
        ) : (
          rows.length === 0 && <p className="fade-in px-3 py-8 text-center text-[14px] text-muted">No file contains “{filter.trim()}”.</p>
        )}
        <div ref={win.ref} role="none" data-testid="tree-rows" className="relative" style={{ height: win.total }}>
          {rendered}
        </div>
      </div>
      {noteMenu.menu}
    </div>
  )
}
