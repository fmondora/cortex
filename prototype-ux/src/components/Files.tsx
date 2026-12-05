import { Fragment, useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore, type KeyboardEvent, type ReactNode } from 'react'
import {
  ChevronRight,
  Clock,
  Columns2,
  Folder,
  FolderOpen,
  Image as ImageIcon,
  Maximize2,
  NotebookText,
  Search,
  X,
} from 'lucide-react'
import {
  ancestors,
  BIG_HEAD_LINES,
  buildTree,
  fmtBytes,
  fmtInt,
  projectFiles,
  rank,
  type Dir,
  type FileEntry,
  type Ranked,
} from '../files'
import { highlightLines } from '../highlight'
import { lastChatOf, projectOf, useStore } from '../store'
import { BOTS_ROOT, botIdOf } from '../data'
import { Collapse, FileIcon, PageHeader } from './ui'
import { NoteView } from './Views'
import { ConfigView, FreshFolder, LogFileView, MemoryFileView, SoulFileView, useBot } from './BotSpace'
import { NewNoteFromTemplate, ThemeOverrideCompact } from '../themes/ThemeUI'

export const QUICK_OPEN_EVENT = 'cortex:quick-open'
export const openQuickOpen = () => window.dispatchEvent(new Event(QUICK_OPEN_EVENT))

export function useProjectFiles(project: string) {
  const { notes, bots, projects } = useStore()
  const isBot = !!botIdOf(project)
  // Per un bot i file si rigenerano dal suo stato (SOUL, memoria, registro, bot.json).
  const bot = isBot ? bots.find((b) => `bot:${b.id}` === project) : undefined
  return useMemo(() => projectFiles(project, notes, bot ? [bot] : [], projects), [project, notes, bot, projects])
}

/** Il nome da mostrare per un progetto o per la cartella di un bot. */
export function useSpaceName(project: string) {
  const bot = useBot(project)
  return bot ? bot.name : project
}

const dirOf = (p: string) => (p.includes('/') ? p.slice(0, p.lastIndexOf('/')) : '')

/* ---------- Breadcrumb ---------- */

export function Breadcrumb({ project, path }: { project: string; path?: string }) {
  const s = useStore()
  const name = useSpaceName(project)
  const bot = botIdOf(project)
  const parts = path ? path.split('/') : []
  const crumb = 'shrink-0 rounded-md px-1 transition-colors duration-150 hover:bg-hover hover:text-fg'
  return (
    <nav aria-label="Percorso" className="flex min-w-0 items-center text-[13.5px]">
      {bot && (
        <button type="button" className={crumb} onClick={() => s.go({ kind: 'bots' })} title="Tutti i bot">
          bot
        </button>
      )}
      {bot && <span className="px-0.5 opacity-60">/</span>}
      <button type="button" className={crumb} onClick={() => s.go({ kind: 'files', project })}>
        {name}
      </button>
      {parts.length === 0 && (
        <>
          <span className="px-0.5 opacity-60">/</span>
          <span aria-current="page" className="px-1">
            file
          </span>
        </>
      )}
      {parts.map((p, i) => {
        const sub = parts.slice(0, i + 1).join('/')
        const last = i === parts.length - 1
        return (
          <Fragment key={sub}>
            <span className="px-0.5 opacity-60">/</span>
            {last ? (
              <span aria-current="page" className="min-w-0 truncate px-1 text-fg">
                {p}
              </span>
            ) : (
              <button type="button" className={crumb} onClick={() => s.go({ kind: 'files', project, dir: sub })}>
                {p}
              </button>
            )}
          </Fragment>
        )
      })}
    </nav>
  )
}

/* ---------- Browser ---------- */

const SMART = 'smart:note'
// Le cartelle aperte, per progetto: condivise tra la vista File e l'albero della seconda barra,
// e sopravvivono all'apertura di un file e al ritorno. Il fuoco invece è di ciascun albero.
const DEFAULT_OPEN: Record<string, string[]> = { cortex: [SMART, 'd:src', 'd:src/web'] }
const openDirs = new Map<string, Set<string>>()
const openListeners = new Set<() => void>()
const subscribeOpen = (fn: () => void) => {
  openListeners.add(fn)
  return () => openListeners.delete(fn)
}
function openSnapshot(project: string) {
  let set = openDirs.get(project)
  // La cartella di un bot parte con istruzioni/ e registro/ aperte: è piccola.
  if (!set) openDirs.set(project, (set = new Set(DEFAULT_OPEN[project] ?? (botIdOf(project) ? ['d:istruzioni', 'd:registro'] : [SMART]))))
  return set
}
function useOpenDirs(project: string) {
  const snap = () => openSnapshot(project)
  const expanded = useSyncExternalStore(subscribeOpen, snap, snap)
  const setExpanded = useCallback(
    (fn: (cur: Set<string>) => Set<string>) => {
      openDirs.set(project, fn(openSnapshot(project)))
      openListeners.forEach((l) => l())
    },
    [project],
  )
  return [expanded, setExpanded] as const
}
const focusCache = new Map<string, string>()

type Row = { key: string; dir: boolean; depth: number; parent?: string; entry?: FileEntry }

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

export function FilesBrowser({ project, dir }: { project: string; dir?: string }) {
  const entries = useProjectFiles(project)
  const bot = useBot(project)
  return (
    <div className="flex h-full flex-col">
      <PageHeader
        left={<Breadcrumb project={project} path={dir} />}
        right={
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={openQuickOpen}
              className="flex items-center gap-2 rounded-full px-3 py-1.5 text-[13px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
            >
              Apri veloce <kbd className="rounded-md bg-hover px-1.5 py-px font-sans text-[11.5px]">⌘P</kbd>
            </button>
            <NewNoteFromTemplate project={project} />
          </div>
        }
      />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[760px] px-8 pt-8 pb-24">
          <div className="flex items-baseline justify-between gap-4">
            <h1 className="text-[28px] font-semibold tracking-tight">File</h1>
            <span className="text-[13px] text-muted tabular-nums">
              {entries.length} file · {entries.filter((e) => e.kind === 'md').length} {bot ? '.md' : 'note'}
            </span>
          </div>
          {bot && (
            <p className="mt-1 font-mono text-[13px] text-muted">
              {BOTS_ROOT}/{bot.slug}/
            </p>
          )}
          {bot && <FreshFolder bot={bot} />}
          {/* Il tema di questo progetto (o di questa cartella bot), a portata di mano: vale per tutto ciò che si apre qui. */}
          <div className="mt-4 max-w-[420px] rounded-xl border border-line">
            <ThemeOverrideCompact target={project} what={bot ? bot.name : project} />
          </div>
          <FileTree project={project} dir={dir} />
          <p className="mt-8 text-[12.5px] leading-6 text-muted/80">
            ↑↓ per muoversi · → apre la cartella · ← la chiude · Invio apre il file · ⌘P apre veloce
          </p>
        </div>
      </div>
    </div>
  )
}

/**
 * Filtro + recenti + albero. Lo usa la vista File (a tutta larghezza) e, `compact`, la seconda barra.
 * Stessa tastiera e stesso stato dell'albero (cartelle aperte, fuoco) in entrambi i posti.
 */
export function FileTree({ project, dir, compact }: { project: string; dir?: string; compact?: boolean }) {
  const s = useStore()
  const entries = useProjectFiles(project)
  const current = s.view.kind === 'file' && s.view.project === project ? s.view.path : undefined
  const [expanded, setExpanded] = useOpenDirs(project)
  const cacheKey = `${project}:${compact ? 'c' : 'f'}`
  const [focusKey, setFocusKey] = useState<string | undefined>(focusCache.get(cacheKey))
  const [filter, setFilter] = useState('')
  const q = filter.trim().toLowerCase()
  const inputRef = useRef<HTMLInputElement>(null)
  const rowRefs = useRef(new Map<string, HTMLDivElement>())

  useEffect(() => {
    if (focusKey) focusCache.set(cacheKey, focusKey)
  }, [cacheKey, focusKey])

  // Dal breadcrumb: apre la strada fino alla cartella e ci porta il fuoco.
  useEffect(() => {
    if (!dir) {
      if (!compact) inputRef.current?.focus()
      return
    }
    const key = `d:${dir}`
    setFilter('')
    setExpanded((e) => new Set([...e, ...ancestors(dir).map((a) => `d:${a}`), key]))
    setFocusKey(key)
    requestAnimationFrame(() => rowRefs.current.get(key)?.focus())
  }, [dir, compact, setExpanded])

  const shown = useMemo(
    () => (q ? entries.filter((e) => e.path.toLowerCase().includes(q) || e.title?.toLowerCase().includes(q)) : entries),
    [entries, q],
  )
  const tree = useMemo(() => buildTree(shown), [shown])
  // Nella cartella di un bot niente cartella «Note»: è tutto .md, sarebbe un doppione.
  const notes = useMemo(() => (botIdOf(project) ? [] : shown.filter((e) => e.kind === 'md')), [shown, project])
  // Filtrando, tutto è aperto: si vede subito dove sta ciò che combacia.
  const isOpen = (key: string) => !!q || expanded.has(key)

  // Le righe visibili, nell'ordine in cui le percorre la tastiera.
  const rows = useMemo(() => {
    const out: Row[] = []
    const open = (k: string) => !!q || expanded.has(k)
    if (notes.length) {
      out.push({ key: SMART, dir: true, depth: 0 })
      if (open(SMART)) for (const n of notes) out.push({ key: `n:${n.path}`, dir: false, depth: 1, parent: SMART, entry: n })
    }
    const walk = (d: Dir, depth: number, parent?: string) => {
      for (const sub of d.dirs) {
        const key = `d:${sub.path}`
        out.push({ key, dir: true, depth, parent })
        if (open(key)) walk(sub, depth + 1, key)
      }
      for (const f of d.files) out.push({ key: `f:${f.path}`, dir: false, depth, parent, entry: f })
    }
    walk(tree, 0)
    return out
  }, [tree, notes, expanded, q])

  const tabbable = rows.some((r) => r.key === focusKey) ? focusKey : rows[0]?.key

  const toggle = (key: string, to?: boolean) =>
    setExpanded((e) => {
      const n = new Set(e)
      if (to ?? !n.has(key)) n.add(key)
      else n.delete(key)
      return n
    })

  const openFile = (row: Row) => {
    if (!row.entry) return
    setFocusKey(row.key)
    focusCache.set(cacheKey, row.key)
    s.go({ kind: 'file', project, path: row.entry.path })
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
        } else openFile(r)
        break
      case 'Home':
        focusRow(rows[0].key)
        break
      case 'End':
        focusRow(rows.at(-1)!.key)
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

  const rowProps = (row: Row) => ({
    rowKey: row.key,
    tabbable: row.key === tabbable,
    setRef: (el: HTMLDivElement | null) => {
      if (el) rowRefs.current.set(row.key, el)
      else rowRefs.current.delete(row.key)
    },
    onFocus: () => setFocusKey(row.key),
  })

  const fileRow = (f: FileEntry, key: string, depth: number, smart = false) => (
    <TreeRow
      key={key}
      {...rowProps({ key, dir: false, depth, entry: f })}
      depth={depth}
      compact={compact}
      current={f.path === current}
      icon={<FileIcon entry={f} className={compact ? 'size-3.5' : 'size-4'} />}
      onClick={() => openFile({ key, dir: false, depth, entry: f })}
      label={
        smart && compact ? (
          <Mark text={f.title ?? f.name} q={q} />
        ) : smart ? (
          <>
            <Mark text={f.title ?? f.name} q={q} />
            <span className="ml-2 text-[12.5px] text-muted">
              <Mark text={f.path} q={q} />
            </span>
          </>
        ) : (
          <Mark text={f.name} q={q} />
        )
      }
      trailing={
        compact ? (
          f.big && <span className="shrink-0 text-[11px] text-muted tabular-nums">{fmtBytes(f.bytes)}</span>
        ) : f.big ? (
          <span className="shrink-0 rounded-full bg-hover px-2 py-px text-[11.5px] text-muted tabular-nums">grande · {fmtBytes(f.bytes)}</span>
        ) : (
          <span className="shrink-0 text-[12px] text-muted/80 tabular-nums">{fmtBytes(f.bytes)}</span>
        )
      }
    />
  )

  const renderDir = (d: Dir, depth: number): ReactNode => (
    <>
      {d.dirs.map((sub) => {
        const key = `d:${sub.path}`
        const open = isOpen(key)
        return (
          <div key={key} role="none">
            <TreeRow
              {...rowProps({ key, dir: true, depth })}
              depth={depth}
              compact={compact}
              open={open}
              icon={
                open ? (
                  <FolderOpen className={`${compact ? 'size-3.5' : 'size-4'} shrink-0 text-muted`} aria-hidden />
                ) : (
                  <Folder className={`${compact ? 'size-3.5' : 'size-4'} shrink-0 text-muted`} aria-hidden />
                )
              }
              label={<Mark text={sub.name} q={q} />}
              onClick={() => !q && toggle(key)}
            />
            <Collapse open={open}>
              <div role="group">{renderDir(sub, depth + 1)}</div>
            </Collapse>
          </div>
        )
      })}
      {d.files.map((f) => fileRow(f, `f:${f.path}`, depth))}
    </>
  )

  const isBot = !!botIdOf(project)
  const recents = (s.recentFiles[project] ?? [])
    .map((p) => entries.find((e) => e.path === p))
    .filter((e): e is FileEntry => !!e)
    .slice(0, 5)
  const smartOpen = isOpen(SMART)

  return (
    <div>
      <label
        className={`flex items-center gap-2.5 rounded-full border border-line bg-panel transition-[border-color] duration-150 focus-within:border-[color-mix(in_oklab,var(--accent)_45%,var(--line))] ${
          compact ? 'px-3 py-1.5' : 'mt-6 px-4 py-2.5'
        }`}
      >
        <Search className={`${compact ? 'size-3.5' : 'size-4'} shrink-0 text-muted`} aria-hidden />
        <input
          ref={inputRef}
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'ArrowDown' && rows[0]) {
              e.preventDefault()
              focusRow(rows[0].key)
            } else if (e.key === 'Enter') {
              const first = rows.find((r) => !r.dir)
              if (q && first) openFile(first)
            } else if (e.key === 'Escape' && filter) setFilter('')
          }}
          aria-label="Filtra i file per nome"
          placeholder={compact ? 'Filtra…' : 'Filtra per nome…'}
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
        <div className="mt-4 flex flex-wrap items-center gap-1.5">
          <span className="mr-1 flex items-center gap-1 text-[12.5px] text-muted">
            <Clock className="size-3.5" aria-hidden /> Recenti
          </span>
          {recents.map((e) => (
            <button
              key={e.path}
              type="button"
              title={e.path}
              onClick={() => s.go({ kind: 'file', project, path: e.path })}
              className="flex items-center gap-1.5 rounded-full bg-hover px-2.5 py-1 text-[13px] transition-colors duration-150 hover:bg-active"
            >
              <FileIcon entry={e} className="size-3.5" />
              {e.name}
            </button>
          ))}
        </div>
      )}

      <div role="tree" aria-label={`File di ${isBot ? 'questo bot' : project}`} onKeyDown={onTreeKey} className={compact ? 'mt-3' : 'mt-6 -mx-2'}>
        {entries.length === 0 ? (
          <p className="view-enter px-3 py-8 text-center text-[14px] text-muted">Ancora nessun file in {project}.</p>
        ) : (
          rows.length === 0 && <p className="view-enter px-3 py-8 text-center text-[14px] text-muted">Nessun file contiene «{filter.trim()}».</p>
        )}
        {notes.length > 0 && (
          <div role="none" className={compact ? 'mb-2' : 'mb-3'}>
            <TreeRow
              {...rowProps({ key: SMART, dir: true, depth: 0 })}
              depth={0}
              compact={compact}
              open={smartOpen}
              icon={<NotebookText className={`${compact ? 'size-3.5' : 'size-4'} shrink-0 text-accent`} aria-hidden />}
              label={<span className="font-medium">Note</span>}
              trailing={
                <span className="shrink-0 text-[12px] text-muted tabular-nums">{compact ? notes.length : `tutti i .md · ${notes.length}`}</span>
              }
              onClick={() => !q && toggle(SMART)}
            />
            <Collapse open={smartOpen}>
              <div role="group">{notes.map((n) => fileRow(n, `n:${n.path}`, 1, true))}</div>
            </Collapse>
          </div>
        )}
        {renderDir(tree, 0)}
      </div>
    </div>
  )
}

function TreeRow({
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
  /** Il file aperto adesso nel riquadro principale. */
  current?: boolean
  open?: boolean
  icon: ReactNode
  label: ReactNode
  trailing?: ReactNode
  tabbable: boolean
  setRef(el: HTMLDivElement | null): void
  onFocus(): void
  onClick(): void
}) {
  const dir = open !== undefined
  return (
    <div
      ref={setRef}
      data-key={rowKey}
      role="treeitem"
      aria-level={depth + 1}
      aria-expanded={dir ? open : undefined}
      aria-selected={dir ? undefined : !!current}
      tabIndex={tabbable ? 0 : -1}
      onFocus={onFocus}
      onClick={onClick}
      style={{ paddingLeft: (compact ? 6 : 10) + depth * (compact ? 14 : 18) }}
      className={`tree-row flex cursor-default items-center rounded-lg transition-colors duration-150 select-none ${
        compact ? 'h-7 gap-1.5 pr-2 text-[13.5px]' : 'h-8 gap-2 pr-3 text-[14px]'
      } ${current ? 'bg-active font-medium' : 'hover:bg-hover'}`}
    >
      {dir ? (
        <ChevronRight className={`size-3.5 shrink-0 text-muted transition-transform duration-200 ${open ? 'rotate-90' : ''}`} aria-hidden />
      ) : (
        <span className="w-3.5 shrink-0" />
      )}
      {icon}
      <span className="min-w-0 flex-1 truncate">{label}</span>
      {trailing}
    </div>
  )
}

/* ---------- Un file aperto ---------- */

const LANG_NAME = { ts: 'TypeScript', swift: 'Swift', json: 'JSON' } as const

export function FileView({ project, path, embedded }: { project: string; path: string; embedded?: boolean }) {
  const entries = useProjectFiles(project)
  const bot = useBot(project)
  const e = entries.find((x) => x.path === path)
  const crumbs = <Breadcrumb project={project} path={path} />
  const actions = <FileActions project={project} path={path} embedded={embedded} />
  if (e?.kind === 'md' && e.noteId) return <NoteView noteId={e.noteId} left={crumbs} actions={actions} />
  // I file speciali della cartella di un bot: stessa cornice (breadcrumb, split), vista propria.
  if (bot && e?.special === 'soul') return <SoulFileView bot={bot} left={crumbs} actions={actions} />
  if (bot && e?.special === 'memory') return <MemoryFileView bot={bot} left={crumbs} actions={actions} />
  if (bot && e?.special === 'log') return <LogFileView bot={bot} body={e.content ?? ''} path={e.path} left={crumbs} />
  if (bot && e?.special === 'config') return <ConfigView bot={bot} left={crumbs} raw={<CodeView e={e} />} />
  return (
    <div className="flex h-full flex-col">
      <PageHeader left={crumbs} right={actions} />
      <div className="min-h-0 flex-1 overflow-y-auto">
        {!e ? (
          <p className="view-enter mt-16 text-center text-muted">Questo file non c'è più.</p>
        ) : e.kind === 'image' ? (
          <ImagePreview e={e} />
        ) : (
          <CodeView e={e} />
        )}
      </div>
    </div>
  )
}

function FileActions({ project, path, embedded }: { project: string; path: string; embedded?: boolean }) {
  const s = useStore()
  const btn =
    'flex items-center gap-1.5 rounded-full px-3 py-1.5 text-[13px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg'
  if (embedded)
    return (
      <div className="flex items-center gap-0.5">
        <button type="button" className={btn} title="Apri a tutta larghezza" onClick={() => s.go({ kind: 'file', project, path })}>
          <Maximize2 className="size-3.5" aria-hidden />
          <span className="sr-only">Apri a tutta larghezza</span>
        </button>
        <button
          type="button"
          className={btn}
          onClick={() => s.view.kind === 'chat' && s.go({ ...s.view, side: undefined })}
          aria-label="Chiudi lo split e torna alla sola chat"
        >
          <X className="size-3.5" aria-hidden /> Chiudi
        </button>
      </div>
    )
  const chat = lastChatOf(s.chats, project)
  if (!chat) return null
  return (
    <button type="button" className={btn} title={`Apri accanto a «${chat.title}»`} onClick={() => s.go({ kind: 'chat', chatId: chat.id, side: path })}>
      <Columns2 className="size-3.5" aria-hidden /> Accanto alla chat
    </button>
  )
}

function CodeView({ e }: { e: FileEntry }) {
  // Il file grande mostra subito l'inizio: niente caricamento simulato.
  const text = e.big ? e.big.head() : (e.content ?? '')
  const lines = useMemo(() => highlightLines(text, e.lang ?? 'ts'), [text, e.lang])
  const total = e.big?.lines ?? lines.length
  return (
    <div className="view-enter mx-auto w-full max-w-[920px] px-8 pt-6 pb-24">
      <p className="mb-4 flex flex-wrap items-center gap-x-2 text-[13px] text-muted">
        <span className="rounded-full bg-hover px-2.5 py-0.5 text-[12px]">sola lettura</span>
        {e.lang && LANG_NAME[e.lang]} · {fmtBytes(e.bytes)} · {fmtInt(total)} righe
      </p>
      {e.big && (
        <p className="mb-4 text-[14px] leading-6 text-muted">
          File grande: qui ci sono le prime {fmtInt(BIG_HEAD_LINES)} righe su {fmtInt(e.big.lines)}. Il resto, nell'app vera, arriva scorrendo.
        </p>
      )}
      <div className="overflow-x-auto rounded-2xl border border-line bg-panel py-3 font-mono text-[13px] leading-[1.75]">
        <div className="w-max min-w-full">
          {lines.map((l, i) => (
            <div key={i} className="flex">
              <span className="w-14 shrink-0 pr-4 text-right text-muted/55 select-none">{i + 1}</span>
              <span className="pr-6 whitespace-pre">
                {l.length === 0
                  ? ' '
                  : l.map(([cls, t], j) =>
                      cls ? (
                        <span key={j} className={cls}>
                          {t}
                        </span>
                      ) : (
                        t
                      ),
                    )}
              </span>
            </div>
          ))}
        </div>
      </div>
    </div>
  )
}

function ImagePreview({ e }: { e: FileEntry }) {
  const { w, h } = e.image!
  return (
    <div className="view-enter mx-auto w-full max-w-[760px] px-8 pt-10 pb-24">
      <div
        role="img"
        aria-label={`Anteprima finta di ${e.name}`}
        style={{ aspectRatio: `${w} / ${h}`, maxHeight: '62vh' }}
        className="mx-auto grid max-w-full place-items-center rounded-2xl border border-line bg-bubble"
      >
        <div className="text-center text-muted">
          <ImageIcon className="mx-auto size-8 opacity-60" aria-hidden />
          <p className="mt-3 text-[15px] text-fg">{e.name}</p>
          <p className="mt-0.5 text-[13px]">
            {w} × {h} · {fmtBytes(e.bytes)} · anteprima finta
          </p>
        </div>
      </div>
    </div>
  )
}

/* ---------- ⌘P: apri veloce ---------- */

export function QuickOpen() {
  const s = useStore()
  const [open, setOpen] = useState(false)
  const current = projectOf(s.view, s.chats, s.jobs)
  const [lastProject, setLastProject] = useState('cortex')
  useEffect(() => {
    if (current) setLastProject(current)
  }, [current])

  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'p') {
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
  }, [])

  if (!open) return null
  return <QuickOpenPanel project={current ?? lastProject} onClose={() => setOpen(false)} />
}

function Hl({ text, idx, from }: { text: string; idx: Set<number>; from: number }) {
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

function QuickOpenPanel({ project, onClose }: { project: string; onClose(): void }) {
  const s = useStore()
  const entries = useProjectFiles(project)
  const [q, setQ] = useState('')
  const [sel, setSel] = useState(0)
  const back = useRef<Element | null>(document.activeElement)
  const navigated = useRef(false)

  useEffect(
    () => () => {
      // Chiusa senza aprire niente: il fuoco torna dov'era.
      if (!navigated.current && back.current instanceof HTMLElement && back.current.isConnected) back.current.focus()
    },
    [],
  )

  const results: Ranked[] = useMemo(() => {
    if (q.trim()) return rank(q, entries, 12)
    const rec = (s.recentFiles[project] ?? []).map((p) => entries.find((e) => e.path === p)).filter((e): e is FileEntry => !!e)
    const rest = entries.filter((e) => !rec.includes(e))
    return [...rec, ...rest].slice(0, 12).map((entry) => ({ entry, idx: [], score: 0 }))
  }, [q, entries, s.recentFiles, project])
  const recentSet = new Set(s.recentFiles[project] ?? [])

  useEffect(() => setSel(0), [q])
  useEffect(() => {
    document.getElementById(`qo-${sel}`)?.scrollIntoView({ block: 'nearest' })
  }, [sel])

  const pick = (r: Ranked | undefined, beside: boolean) => {
    if (!r) return
    navigated.current = true
    onClose()
    const chat = lastChatOf(s.chats, project)
    if (beside && chat) s.go({ kind: 'chat', chatId: chat.id, side: r.entry.path })
    else s.go({ kind: 'file', project, path: r.entry.path })
  }

  return (
    <div className="fixed inset-0 z-50" role="presentation">
      <div className="backdrop-enter absolute inset-0 bg-black/15" onMouseDown={onClose} aria-hidden />
      <div
        role="dialog"
        aria-modal="true"
        aria-label={`Apri veloce un file di ${project}`}
        className="palette-enter absolute top-[14vh] left-1/2 w-[min(580px,92vw)] -translate-x-1/2 overflow-hidden rounded-2xl border border-line bg-panel shadow-[0_24px_60px_-20px_rgb(0_0_0/0.35)]"
      >
        <div className="flex items-center gap-3 px-5">
          <Search className="size-4 shrink-0 text-muted" aria-hidden />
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
                pick(results[sel], e.metaKey || e.ctrlKey)
              } else if (e.key === 'Escape') {
                e.preventDefault()
                onClose()
              }
            }}
            role="combobox"
            aria-expanded
            aria-controls="qo-list"
            aria-activedescendant={results[sel] ? `qo-${sel}` : undefined}
            aria-label="Nome del file"
            placeholder={`Apri un file di ${project}…`}
            className="min-w-0 flex-1 bg-transparent py-4 text-[16px] placeholder:text-muted/70 focus:outline-none"
          />
          <kbd className="shrink-0 rounded-md bg-hover px-1.5 py-px text-[11.5px] text-muted">esc</kbd>
        </div>
        <ul id="qo-list" role="listbox" aria-label="File" className="max-h-[52vh] overflow-y-auto border-t border-line p-1.5">
          {results.length === 0 && (
            <li className="px-3 py-6 text-center text-[14px] text-muted">
              {q.trim() ? `Nessun file somiglia a «${q.trim()}».` : `Ancora nessun file in ${project}.`}
            </li>
          )}
          {results.map((r, i) => {
            const dir = dirOf(r.entry.path)
            const idx = new Set(r.idx)
            const from = dir ? dir.length + 1 : 0
            return (
              <li
                key={r.entry.path}
                id={`qo-${i}`}
                role="option"
                aria-selected={i === sel}
                onMouseMove={() => i !== sel && setSel(i)}
                onClick={(e) => pick(r, e.metaKey || e.ctrlKey)}
                className={`flex cursor-default items-center gap-3 rounded-xl px-3 py-2 transition-colors duration-100 ${i === sel ? 'bg-active' : ''}`}
              >
                <FileIcon entry={r.entry} />
                <span className="min-w-0 flex-1 truncate text-[14.5px]">
                  <Hl text={r.entry.name} idx={idx} from={from} />
                  {dir && (
                    <span className="ml-2 text-[12.5px] text-muted">
                      <Hl text={dir} idx={idx} from={0} />
                    </span>
                  )}
                  {r.entry.title && <span className="ml-2 text-[12.5px] text-muted">· {r.entry.title}</span>}
                </span>
                {!q.trim() && recentSet.has(r.entry.path) && <Clock className="size-3.5 shrink-0 text-muted/70" aria-label="recente" />}
              </li>
            )
          })}
        </ul>
        <p className="border-t border-line px-5 py-2.5 text-[12px] text-muted">
          ↑↓ sceglie · Invio apre · ⌘Invio accanto alla chat · Esc chiude
        </p>
      </div>
    </div>
  )
}
