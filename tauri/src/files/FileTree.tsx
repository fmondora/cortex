// L'albero dei file: filtro, recenti, cartella «Note», tastiera (↑↓ → ← Invio Home Fine Esc).
// Lo usa la scheda File (a tutta larghezza) e, `compact`, la barra 2. Le cartelle aperte stanno
// nello store (le stesse nei due posti); il fuoco è di ciascun albero. I figli di una cartella
// chiusa non sono nel DOM: con migliaia di file l'albero resta leggero.

import { Fragment, memo, useEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from 'react'
import { ChevronRight, Clock, File, FileCode, Folder, FolderOpen, Image as ImageIcon, NotebookText, Search, X } from 'lucide-react'
import type { TreeNode } from '../ipc/types'
import { useFiles } from '../state/files'
import { L, T } from '../ui/labels'
import { ancestors, collectNotes, dirKey, fileIndex, filterTree, fmtBytes, SMART, SMART_OPEN_LIMIT, visibleRows, type Row } from './tree'

const EMPTY: TreeNode[] = []
const NO_RECENTS: string[] = []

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

/** Briciole: progetto / cartella / … / file. Le cartelle riportano all'albero aperto lì. Partono dal
 *  livello sotto il tab File: la cartella del progetto, senza un «file» che ripeta il tab. */
export function Breadcrumb({ projectId, projectName, path, isFile }: { projectId: string; projectName: string; path: string | null; isFile: boolean }) {
  const browse = useFiles((s) => s.browse)
  const parts = path ? path.split('/') : []
  const crumb = 'shrink-0 rounded-md px-1 transition-colors duration-150 hover:bg-hover hover:text-fg'
  return (
    <nav aria-label={L.path} className="flex min-w-0 items-center text-[13.5px] text-muted">
      <button type="button" data-crumb aria-current={parts.length === 0 ? 'page' : undefined} className={`${crumb} ${parts.length === 0 ? 'text-fg' : ''}`} onClick={() => browse(projectId, null)}>
        {projectName}
      </button>
      {parts.map((p, i) => {
        const sub = parts.slice(0, i + 1).join('/')
        const last = i === parts.length - 1
        return (
          <Fragment key={sub}>
            <span className="px-0.5 opacity-60">/</span>
            {last && isFile ? (
              <span data-crumb aria-current="page" className="min-w-0 truncate px-1 text-fg">
                {p}
              </span>
            ) : (
              <button type="button" data-crumb className={crumb} onClick={() => browse(projectId, sub)}>
                {p}
              </button>
            )}
          </Fragment>
        )
      })}
    </nav>
  )
}

const TreeRow = memo(function TreeRow({
  rowKey,
  depth,
  compact,
  current,
  open,
  icon,
  label,
  trailing,
  tabbable,
  setRef,
  onFocus,
  onClick,
}: {
  rowKey: string
  depth: number
  compact?: boolean
  current?: boolean
  open?: boolean
  icon: ReactNode
  label: ReactNode
  trailing?: ReactNode
  tabbable: boolean
  setRef(key: string, el: HTMLDivElement | null): void
  onFocus(key: string): void
  onClick(key: string): void
}) {
  const dir = open !== undefined
  return (
    <div
      ref={(el) => setRef(rowKey, el)}
      data-key={rowKey}
      role="treeitem"
      aria-level={depth + 1}
      aria-expanded={dir ? open : undefined}
      aria-selected={dir ? undefined : !!current}
      tabIndex={tabbable ? 0 : -1}
      onFocus={() => onFocus(rowKey)}
      onClick={() => onClick(rowKey)}
      style={{ paddingLeft: (compact ? 6 : 10) + depth * (compact ? 14 : 18) }}
      className={`flex cursor-default items-center rounded-lg transition-colors duration-150 outline-none select-none focus-visible:ring-2 focus-visible:ring-[color-mix(in_oklab,var(--accent)_45%,transparent)] ${
        compact ? 'h-7 gap-1.5 pr-2 text-[13.5px]' : 'h-8 gap-2 pr-3 text-[14px]'
      } ${current ? 'bg-active font-medium' : 'hover:bg-hover'}`}
    >
      {dir ? <ChevronRight className={`size-3.5 shrink-0 text-muted transition-transform duration-200 ${open ? 'rotate-90' : ''}`} aria-hidden /> : <span className="w-3.5 shrink-0" />}
      {icon}
      <span className="min-w-0 flex-1 truncate">{label}</span>
      {trailing}
    </div>
  )
})

/** Filtro + recenti + albero. `onOpen` apre il file (nel riquadro, di solito). */
export function FileTree({ projectId, projectName, compact, onOpen }: { projectId: string; projectName: string; compact?: boolean; onOpen(path: string): void }) {
  const tree = useFiles((s) => s.trees[projectId])
  const error = useFiles((s) => s.treeErrors[projectId] ?? null)
  const expandedRaw = useFiles((s) => s.expanded[projectId])
  const recentsRaw = useFiles((s) => s.recents[projectId] ?? NO_RECENTS)
  const current = useFiles((s) => s.open[projectId] ?? null)
  const browseDir = useFiles((s) => s.browseDir[projectId] ?? null)
  const setExpanded = useFiles((s) => s.setExpanded)
  const [focusKey, setFocusKey] = useState<string | undefined>()
  const [filter, setFilter] = useState('')
  const q = filter.trim().toLowerCase()
  const inputRef = useRef<HTMLInputElement>(null)
  const rowRefs = useRef(new Map<string, HTMLDivElement>())

  useEffect(() => {
    if (!tree) void useFiles.getState().loadTree(projectId)
  }, [projectId, tree])

  const nodes = tree?.nodes ?? EMPTY
  const shown = useMemo(() => filterTree(nodes, q), [nodes, q])
  const notes = useMemo(() => collectNotes(shown), [shown])
  const index = useMemo(() => fileIndex(nodes), [nodes])
  // La cartella «Note» parte aperta solo se le note sono poche.
  const expanded = useMemo(() => expandedRaw ?? new Set(notes.length && notes.length <= SMART_OPEN_LIMIT ? [SMART] : []), [expandedRaw, notes.length])
  const isOpen = (key: string) => !!q || expanded.has(key)
  const rows = useMemo(() => visibleRows(shown, notes, (k) => !!q || expanded.has(k)), [shown, notes, expanded, q])
  const byKey = useMemo(() => new Map(rows.map((r) => [r.key, r])), [rows])

  // Dalle briciole: apre la strada fino alla cartella e ci porta il fuoco.
  useEffect(() => {
    if (!browseDir || compact) return
    const key = dirKey(browseDir)
    setFilter('')
    setExpanded(projectId, (e) => new Set([...e, ...ancestors(browseDir).map(dirKey), key]))
    setFocusKey(key)
    requestAnimationFrame(() => rowRefs.current.get(key)?.focus())
  }, [browseDir, compact, projectId, setExpanded])

  const tabbable = focusKey && byKey.has(focusKey) ? focusKey : rows[0]?.key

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
  const focusRow = (key?: string) => {
    if (!key) return
    setFocusKey(key)
    rowRefs.current.get(key)?.focus()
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
        handled = false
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
    const r = byKey.get(key)
    if (!r) return
    setFocusKey(key)
    if (r.dir) {
      if (!q) toggle(key)
    } else openRow(r)
  }
  const onClickRow = useRef((key: string) => clickRef.current(key)).current

  const size = compact ? 'size-3.5' : 'size-4'
  const renderRow = (r: Row) => {
    const common = { rowKey: r.key, depth: r.depth, compact, tabbable: r.key === tabbable, setRef, onFocus: onFocusRow, onClick: onClickRow }
    if (r.key === SMART) {
      return (
        <TreeRow
          {...common}
          open={isOpen(SMART)}
          icon={<NotebookText className={`${size} shrink-0 text-accent`} aria-hidden />}
          label={<span className="font-medium">Note</span>}
          trailing={<span className="shrink-0 text-[12px] text-muted tabular-nums">{compact ? notes.length : `tutti i .md · ${notes.length}`}</span>}
        />
      )
    }
    const n = r.node!
    if (r.dir) {
      const open = isOpen(r.key)
      return (
        <TreeRow
          {...common}
          open={open}
          icon={open ? <FolderOpen className={`${size} shrink-0 text-muted`} aria-hidden /> : <Folder className={`${size} shrink-0 text-muted`} aria-hidden />}
          label={<Mark text={n.name} q={q} />}
          trailing={n.count > 0 ? <span className="shrink-0 text-[12px] text-muted/80 tabular-nums">{n.count}</span> : undefined}
        />
      )
    }
    const big = (n.size ?? 0) > 2 * 1024 * 1024
    return (
      <TreeRow
        {...common}
        current={n.path === current}
        icon={<FileIcon node={n} className={size} />}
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
            <span className="shrink-0 rounded-full bg-hover px-2 py-px text-[11.5px] text-muted tabular-nums">grande · {fmtBytes(n.size ?? 0)}</span>
          ) : (
            <span className="shrink-0 text-[12px] text-muted/80 tabular-nums">{fmtBytes(n.size ?? 0)}</span>
          )
        }
      />
    )
  }

  // Le righe in gruppi annidati: un gruppo appena aperto entra con una breve animazione.
  const renderLevel = (parent: string | undefined, from: number): [ReactNode[], number] => {
    const out: ReactNode[] = []
    let i = from
    while (i < rows.length) {
      const r = rows[i]
      if (r.parent !== parent) break
      if (r.dir) {
        // Una cartella ha sempre lo stesso contenitore, aperta o chiusa: aprirla non rimonta la
        // riga (il fuoco della tastiera resta dov'è).
        let children: ReactNode[] = []
        let next = i + 1
        if (isOpen(r.key) && rows[i + 1]?.parent === r.key) [children, next] = renderLevel(r.key, i + 1)
        out.push(
          <div key={r.key} role="none">
            {renderRow(r)}
            {children.length > 0 && (
              <div role="group" className="tree-open">
                {children}
              </div>
            )}
          </div>,
        )
        i = next
      } else {
        out.push(<Fragment key={r.key}>{renderRow(r)}</Fragment>)
        i++
      }
    }
    return [out, i]
  }

  const recents = recentsRaw
    .map((p) => index.get(p))
    .filter((n): n is TreeNode => !!n)
    .slice(0, 5)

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
              if (q) openRow(rows.find((r) => !r.dir))
            } else if (e.key === 'Escape' && filter) setFilter('')
          }}
          aria-label="Filtra i file per nome"
          placeholder={compact ? 'Filtra…' : 'Filtra per nome, titolo o tag…'}
          className={`min-w-0 flex-1 bg-transparent placeholder:text-muted/70 focus:outline-none ${compact ? 'text-[13.5px]' : 'text-[15px]'}`}
        />
        {filter && (
          <button
            type="button"
            onClick={() => {
              setFilter('')
              inputRef.current?.focus()
            }}
            aria-label="Cancella il filtro"
            className="grid size-6 place-items-center rounded-full text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
          >
            <X className="size-3.5" aria-hidden />
          </button>
        )}
      </label>

      {recents.length > 0 && !q && !compact && (
        <div className="mt-4 flex flex-wrap items-center gap-1.5" data-testid="recents">
          <span className="mr-1 flex items-center gap-1 text-[12.5px] text-muted">
            <Clock className="size-3.5" aria-hidden /> Recenti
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
      )}

      {tree && (tree.truncated || tree.notesTruncated) && (
        <p className="mt-3 text-[12.5px] leading-5 text-muted">
          {tree.truncated ? 'Troppi file: ne mostro solo una parte.' : 'Oltre 5.000 note: le altre non compaiono nell’albero.'}
        </p>
      )}

      <div role="tree" aria-label={T.filesOf(projectName)} onKeyDown={onTreeKey} className={compact ? 'mt-3' : 'mt-6 -mx-2'}>
        {error ? (
          <p role="alert" className="px-3 py-6 text-[13.5px] text-muted">
            {error}
          </p>
        ) : !tree ? (
          <p className="px-3 py-6 text-[13.5px] text-muted" aria-busy="true">
            Leggo i file…
          </p>
        ) : nodes.length === 0 ? (
          <p className="fade-in px-3 py-8 text-center text-[14px] text-muted">Ancora nessun file in {projectName}.</p>
        ) : (
          rows.length === 0 && <p className="fade-in px-3 py-8 text-center text-[14px] text-muted">Nessun file contiene «{filter.trim()}».</p>
        )}
        {renderLevel(undefined, 0)[0]}
      </div>
    </div>
  )
}
