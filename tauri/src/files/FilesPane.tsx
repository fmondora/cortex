// The pane's Knowledge tab (T18a; the pane id stays `files`): the source groups in a left column, the
// tab strip, and below it the open note, a read-only item (`ItemView`), or the tree (with breadcrumbs,
// ⌘P and «New note») for a new tab. T19a: the area split into up to four panes (2×2), each with its
// own tab strip; dividers drag; the active pane (outlined) gets the shortcuts. A file also opens beside the chat (`FileView embedded`). The editor
// (CodeMirror) is a separate chunk, preloaded as soon as a tree is visible: opening a note does not
// wait for the bundle.

import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from 'react'
import { AlertTriangle, Check, ChevronDown, Columns2, FilePlus2, Maximize2, Pencil, X } from 'lucide-react'
import type { Project } from '../ipc/types'
import { docKey, useFiles, type NoteMode } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { templatesFor, todayLabel, type NoteTemplate } from '../themes/templates'
import { useThemeFor } from '../themes/ThemeProvider'
import { Breadcrumb, Recents } from './FileTree'
import { NoteTabs, useDropHint, usePaneStrip, useTabShortcuts } from './NoteTabs'
import { ItemView } from './ItemView'
import { KnowledgeSources } from './KnowledgeSources'
import { menuItemCls, NoteHeaderMenu, pinnable } from './PinMenu'
import { isSplit, leaves, type LayoutNode, type NodePath, type SplitNode } from './layout'
import { activeTab, type TabItem } from './tabs'
import { baseName, dirName, fmtBytes, langOf } from './tree'
import { L, P, T } from '../ui/labels'
import { shortcutText } from '../ui/platform'

type EditorModule = typeof import('./NoteEditor')
let editorModule: EditorModule | null = null
let editorLoading: Promise<EditorModule> | null = null
const loadEditor = () =>
  (editorLoading ??= import('./NoteEditor').then(
    (m) => (editorModule = m),
    (e) => {
      editorLoading = null
      throw e
    },
  ))
/** Downloads the editor chunk ahead of time (idempotent). */
export const preloadEditor = () => void loadEditor().catch(() => undefined)

/**
 * The editor module, as soon as it is there. No `lazy` + Suspense: React 19 delays by ~300 ms the
 * content that replaces a fallback, and a note's first frame must stay under 100.
 */
function useEditorModule(): EditorModule | null {
  const [m, setM] = useState(editorModule)
  useEffect(() => {
    if (m) return
    let live = true
    loadEditor().then(
      (x) => live && setM(x),
      () => undefined,
    )
    return () => {
      live = false
    }
  }, [m])
  return m
}

export const QUICK_OPEN_EVENT = 'cortex:quick-open'
export const openQuickOpen = () => window.dispatchEvent(new Event(QUICK_OPEN_EVENT))

/** Opens a file in the project's Files pane (T16a: in the active tab, or a new one; `newTab`: always a new one). */
export function openInPane(projectId: string, path: string, newTab = false) {
  useFiles.getState().openFile(projectId, path, false, { newTab })
  useWork.getState().setPane(projectId, 'files')
}

/** T18a: opens a read-only knowledge item in the Knowledge pane's tab strip. */
export function openItemInPane(projectId: string, item: TabItem, newTab = false) {
  useFiles.getState().openItem(projectId, item, { newTab })
  useWork.getState().setPane(projectId, 'files')
}

/** Opens a file next to the project's chat. */
export function openBeside(projectId: string, path: string) {
  useFiles.getState().openFile(projectId, path, true)
  useWork.getState().setPane(projectId, 'chat')
}

const btn = 'flex items-center gap-1.5 rounded-full px-3 py-1.5 text-[13px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg disabled:opacity-40'

/* ---------- New note from template ---------- */

export function NewNoteMenu({ project, compact }: { project: Project; compact?: boolean }) {
  const [open, setOpen] = useState(false)
  const ref = useRef<HTMLDivElement>(null)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const r = useThemeFor(project.themeId)
  const { mine, rest } = templatesFor(r.look)

  useEffect(() => {
    if (!open) return
    const onDown = (e: MouseEvent) => !ref.current?.contains(e.target as Node) && setOpen(false)
    const onKey = (e: globalThis.KeyboardEvent) => e.key === 'Escape' && setOpen(false)
    document.addEventListener('mousedown', onDown)
    document.addEventListener('keydown', onKey)
    return () => {
      document.removeEventListener('mousedown', onDown)
      document.removeEventListener('keydown', onKey)
    }
  }, [open])

  const create = async (t: NoteTemplate) => {
    setOpen(false)
    const files = useFiles.getState()
    const openPath = files.open[project.id]
    const dir = openPath ? dirName(openPath) : (files.browseDir[project.id] ?? '')
    const path = await files.createNote(project.id, t.id, t.title, t.body(project.name, todayLabel()), dir)
    if (path) useWork.getState().setPane(project.id, 'files')
  }

  const item = (t: NoteTemplate) => (
    <button key={t.id} type="button" role="menuitem" onClick={() => void create(t)} className="flex w-full flex-col items-start rounded-xl px-3 py-2 text-left hover:bg-hover">
      <span className="text-[13.5px]">{t.name}</span>
      <span className="text-[12px] text-muted">{t.hint}</span>
    </button>
  )

  return (
    <div ref={ref} className="relative">
      <button
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        disabled={!writable || project.missing}
        title={writable ? 'New note from a template' : 'Read-only: no new notes'}
        onClick={() => setOpen((o) => !o)}
        className={compact ? 'grid size-7 place-items-center rounded-full text-muted hover:bg-hover hover:text-fg disabled:opacity-40' : btn}
      >
        <FilePlus2 className="size-3.5" aria-hidden />
        {compact ? <span className="sr-only">New note</span> : 'New note'}
      </button>
      {open && (
        <div role="menu" aria-label="Template" className="palette-enter absolute top-full right-0 z-30 mt-1.5 w-72 rounded-2xl border border-line bg-panel p-1.5 shadow-lg">
          {mine.map(item)}
          {rest.length > 0 && <p className="px-3 pt-2 pb-1 text-[12.5px] text-muted">Other themes</p>}
          {rest.map(item)}
        </div>
      )}
    </div>
  )
}

/* ---------- An open file ---------- */

const MODES: { value: NoteMode; label: string }[] = [
  { value: 'live', label: 'Live' },
  { value: 'source', label: 'Source' },
  { value: 'read', label: 'Read' },
]

function ModeSwitch() {
  const mode = useFiles((s) => s.mode)
  const setMode = useFiles((s) => s.setMode)
  return (
    <div role="radiogroup" aria-label={L.noteView} data-testid="note-view" className="flex shrink-0 rounded-full bg-hover p-0.5">
      {MODES.map((m) => (
        <button
          key={m.value}
          type="button"
          role="radio"
          aria-checked={mode === m.value}
          onClick={() => setMode(m.value)}
          className={`shrink-0 rounded-full px-2.5 py-0.5 text-[12px] whitespace-nowrap transition-colors duration-150 ${mode === m.value ? 'bg-panel text-fg shadow-sm' : 'text-muted hover:text-fg'}`}
        >
          {m.label}
        </button>
      ))}
    </div>
  )
}

/** T21c (I15 B2): the mode switch in a narrow header: one button, the three modes in its menu. */
function ModeMenu() {
  const mode = useFiles((s) => s.mode)
  const setMode = useFiles((s) => s.setMode)
  const [open, setOpen] = useState(false)
  const ref = useRef<HTMLDivElement>(null)
  const button = useRef<HTMLButtonElement>(null)
  const label = MODES.find((m) => m.value === mode)?.label ?? MODES[0].label
  useEffect(() => {
    if (!open) return
    const onDown = (e: MouseEvent) => !ref.current?.contains(e.target as Node) && setOpen(false)
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (e.key !== 'Escape') return
      setOpen(false)
      button.current?.focus()
    }
    document.addEventListener('mousedown', onDown)
    document.addEventListener('keydown', onKey)
    return () => {
      document.removeEventListener('mousedown', onDown)
      document.removeEventListener('keydown', onKey)
    }
  }, [open])
  return (
    <div ref={ref} className="relative shrink-0" data-testid="note-view-menu">
      <button
        ref={button}
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={T.noteViewIs(label)}
        title={T.noteViewIs(label)}
        onClick={() => setOpen((o) => !o)}
        className="flex items-center gap-1 rounded-full bg-hover px-2.5 py-0.5 text-[12px] whitespace-nowrap text-fg transition-colors duration-150 hover:bg-active"
      >
        {label}
        <ChevronDown className="size-3 text-muted" aria-hidden />
      </button>
      {open && (
        <div role="menu" aria-label={L.noteView} className="palette-enter absolute top-full right-0 z-30 mt-1.5 w-36 rounded-2xl border border-line bg-panel p-1.5 shadow-lg">
          {MODES.map((m) => (
            <button
              key={m.value}
              type="button"
              role="menuitemradio"
              aria-checked={mode === m.value}
              onClick={() => {
                setMode(m.value)
                setOpen(false)
                button.current?.focus()
              }}
              className="flex w-full items-center gap-2 rounded-xl px-3 py-1.5 text-left text-[13px] hover:bg-hover"
            >
              <span className="flex-1">{m.label}</span>
              {mode === m.value && <Check className="size-3.5 text-muted" aria-hidden />}
            </button>
          ))}
        </div>
      )}
    </div>
  )
}

/** T21c: below this width (px) the editor header collapses (mode menu, icon buttons, short path). */
export const HEADER_NARROW_PX = 520
/** …and below this one «Beside the chat» is already its icon, so the three-way switch never takes the
 *  file name's room (measured: at 540 px the label left the name 110 of its 121 px). */
export const HEADER_COMPACT_PX = 720
/** An icon-only header button in a narrow header. */
const iconBtn = 'grid size-7 shrink-0 place-items-center rounded-full text-muted transition-colors duration-150 hover:bg-hover hover:text-fg disabled:opacity-40'

/** The element's width, followed as it changes; `null` without a layout (then the header is wide). */
export function useWidth(ref: RefObject<HTMLElement | null>): number | null {
  const [w, setW] = useState<number | null>(null)
  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    const read = () => {
      const x = el.getBoundingClientRect().width
      setW(x > 0 ? Math.round(x) : null)
    }
    read()
    if (typeof ResizeObserver === 'undefined') return
    const ro = new ResizeObserver(read)
    ro.observe(el)
    return () => ro.disconnect()
  }, [ref])
  return w
}

function SaveState({ k }: { k: string }) {
  const d = useFiles((s) => s.docs[k])
  if (!d?.content?.note) return null
  const label = d.saving ? 'Saving…' : d.dirty ? 'Edited' : 'Saved'
  return (
    <span className="shrink-0 text-[12px] text-muted" data-testid="save-state" aria-live="polite">
      {label}
    </span>
  )
}

function RenameField({ path, onDone }: { path: string; onDone(name: string | null): void }) {
  const [v, setV] = useState(baseName(path))
  return (
    <input
      autoFocus
      aria-label="New name"
      value={v}
      onChange={(e) => setV(e.target.value)}
      onFocus={(e) => e.currentTarget.setSelectionRange(0, v.replace(/\.[^.]+$/, '').length)}
      onKeyDown={(e) => {
        if (e.key === 'Enter') onDone(v.trim() || null)
        else if (e.key === 'Escape') onDone(null)
      }}
      onBlur={() => onDone(null)}
      className="min-w-0 flex-1 rounded-md border border-line bg-panel px-2 py-0.5 text-[13.5px] outline-none focus:border-[color-mix(in_oklab,var(--accent)_45%,var(--line))]"
    />
  )
}

function Banner({ children, actions }: { children: React.ReactNode; actions: React.ReactNode }) {
  return (
    <div role="alert" className="mx-4 mt-2 flex flex-wrap items-center gap-2 rounded-xl border border-line bg-bubble px-3 py-2 text-[13px] leading-5">
      <AlertTriangle className="size-3.5 shrink-0 text-muted" aria-hidden />
      <span className="min-w-0 flex-1">{children}</span>
      <span className="flex shrink-0 flex-wrap gap-1.5">{actions}</span>
    </div>
  )
}

const smallBtn = 'rounded-full border border-line bg-panel px-3 py-0.5 text-[12.5px] hover:bg-hover'

export function FileView({ project, path, embedded }: { project: Project; path: string; embedded?: boolean }) {
  const pid = project.id
  const k = docKey(pid, path)
  const d = useFiles((s) => s.docs[k])
  const mode = useFiles((s) => s.mode)
  const actionError = useFiles((s) => s.actionError)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const [renaming, setRenaming] = useState(false)
  const editor = useEditorModule()

  useEffect(() => {
    if (!useFiles.getState().docs[k]) void useFiles.getState().loadDoc(pid, path)
  }, [k, pid, path])

  const c = d?.content ?? null
  const files = useFiles.getState()
  const note = !!c?.note
  // T21c (I15 B2): measured, so a split pane of 360 px still shows the name and an uncut mode control.
  const headerRef = useRef<HTMLElement>(null)
  const width = useWidth(headerRef)
  const narrow = width !== null && width < HEADER_NARROW_PX
  const compact = width !== null && width < HEADER_COMPACT_PX
  // T23a: a narrow header has the «Note actions» menu: Rename goes in it, the file name keeps its room.
  const renameInMenu = narrow && !embedded && pinnable(pid, path)

  const header = (
    <header ref={headerRef} data-testid="file-header" data-narrow={narrow} className={`flex min-h-[46px] min-w-0 items-center gap-2 border-b border-line py-1.5 ${narrow ? 'px-3' : 'px-4'}`}>
      <div className="flex min-w-0 flex-1 items-center gap-2" data-testid="file-header-path">
        {renaming ? (
          <RenameField
            path={path}
            onDone={(name) => {
              setRenaming(false)
              if (name && name !== baseName(path)) void files.rename(pid, path, name)
            }}
          />
        ) : embedded ? (
          <span className="flex min-w-0 items-baseline gap-2 text-[13.5px]" title={path}>
            <span className="min-w-0 shrink truncate" data-testid="path-file">
              {baseName(path)}
            </span>
            {dirName(path) && <span className="min-w-0 flex-[1_1_0] truncate text-[12.5px] text-muted">{dirName(path)}</span>}
          </span>
        ) : (
          <Breadcrumb projectId={pid} projectName={project.name} path={path} isFile compact={narrow} />
        )}
        <SaveState k={k} />
      </div>
      {note && (narrow ? <ModeMenu /> : <ModeSwitch />)}
      <div className="flex shrink-0 items-center gap-0.5">
        {pinnable(pid, path) && (
          <NoteHeaderMenu
            projectId={pid}
            path={path}
            className={narrow || embedded ? iconBtn : btn}
            extra={
              renameInMenu
                ? (close) => (
                    <button
                      type="button"
                      role="menuitem"
                      disabled={!writable || renaming}
                      className={menuItemCls}
                      onClick={() => {
                        close()
                        setRenaming(true)
                      }}
                    >
                      <Pencil className="size-3.5 shrink-0 text-muted" aria-hidden /> {L.rename}
                    </button>
                  )
                : undefined
            }
          />
        )}
        {!embedded && !renameInMenu && (
          <button type="button" className={narrow ? iconBtn : btn} disabled={!writable || renaming} title={L.rename} onClick={() => setRenaming(true)}>
            <Pencil className="size-3.5" aria-hidden />
            <span className="sr-only">{L.rename}</span>
          </button>
        )}
        {embedded ? (
          <>
            <button
              type="button"
              className={btn}
              title="Open full width"
              onClick={() => {
                files.closeSide(pid)
                openInPane(pid, path, true)
              }}
            >
              <Maximize2 className="size-3.5" aria-hidden />
              <span className="sr-only">Open full width</span>
            </button>
            <button type="button" className={btn} onClick={() => files.closeSide(pid)} aria-label="Close the file beside the chat">
              <X className="size-3.5" aria-hidden /> {L.close}
            </button>
          </>
        ) : (
          <button type="button" className={narrow ? iconBtn : `${btn} whitespace-nowrap`} title={L.openBesideTheChat} onClick={() => openBeside(pid, path)} data-testid="beside-the-chat">
            <Columns2 className="size-3.5" aria-hidden /> <span className={compact ? 'sr-only' : ''}>{L.besideTheChat}</span>
          </button>
        )}
      </div>
    </header>
  )

  let body: React.ReactNode
  if (!d || (d.loading && !c)) body = <div className="h-full" aria-busy="true" />
  else if (d.error && !c) body = <p className="fade-in mt-16 text-center text-[14px] text-muted">{d.error}</p>
  else if (!c) body = null
  else if (c.kind === 'tooLarge')
    body = (
      <p className="fade-in mx-auto mt-16 max-w-[460px] text-center text-[14px] leading-6 text-muted">
        File too large for the preview ({fmtBytes(c.size)}). Open it with another app.
      </p>
    )
  else if (c.kind === 'binary')
    body = (
      <p className="fade-in mx-auto mt-16 max-w-[460px] text-center text-[14px] leading-6 text-muted">
        Binary file ({fmtBytes(c.size)}): no preview in this version.
      </p>
    )
  else if (!editor) body = <div className="h-full" aria-busy="true" />
  else if (note) body = <editor.NoteEditor key={k} projectId={pid} path={path} text={c.text ?? ''} mode={mode} readOnly={!writable} />
  else
    body = (
      <div className="flex h-full min-h-0 flex-col">
        <p className="flex flex-wrap items-center gap-x-2 px-5 pt-3 pb-1 text-[12.5px] text-muted">
          <span className="rounded-full bg-hover px-2.5 py-0.5 text-[12px]">read-only</span>
          {langOf(path) && <span>{langOf(path)}</span>}
          <span>· {fmtBytes(c.size)}</span>
        </p>
        <div className="min-h-0 flex-1">
          <editor.CodeView path={path} text={c.text ?? ''} jumpKey={embedded ? undefined : k} />
        </div>
      </div>
    )

  return (
    <div className="flex h-full min-h-0 flex-col" data-testid={embedded ? 'side-file' : 'file-view'}>
      {header}
      {d?.conflict && (
        <Banner
          actions={
            <>
              <button type="button" className={smallBtn} onClick={() => void files.reload(k)}>
                Reload
              </button>
              <button type="button" className={smallBtn} onClick={() => void files.keepMine(k)}>
                Keep mine
              </button>
              <button type="button" className={smallBtn} onClick={() => void files.saveAsCopy(k)}>
                Save as a copy
              </button>
            </>
          }
        >
          The file changed on disk while you were editing it.
        </Banner>
      )}
      {d?.missing && !d.conflict && (
        <Banner
          actions={
            <button type="button" className={smallBtn} disabled={!writable} onClick={() => void files.recreate(k)}>
              Recreate the file
            </button>
          }
        >
          The file is no longer on disk. The text stays here until you close it.
        </Banner>
      )}
      {(d?.saveError || actionError) && (
        <p role="alert" className="mx-4 mt-2 text-[12.5px] text-fg">
          {d?.saveError ?? actionError}
        </p>
      )}
      {note && !writable && <p className="mx-4 mt-2 text-[12.5px] text-muted">Read-only: you can read the note, not edit it.</p>}
      <div className="min-h-0 flex-1">{body}</div>
    </div>
  )
}

/* ---------- The Knowledge tab ---------- */

/**
 * The source groups on the left, the tabs on the right. When sidebar 2 already shows the groups (open,
 * on this area) the pane does not repeat them.
 */
export function KnowledgePane({ project, bot = false }: { project: Project; bot?: boolean }) {
  const sidebarHasThem = useSidebarSources(project.id)
  return (
    <div className="flex h-full min-h-0" data-testid="knowledge-pane">
      {!sidebarHasThem && (
        <aside aria-label={L.knowledgeSources} className="w-[260px] shrink-0 overflow-y-auto border-r border-line px-3 pt-3 pb-6">
          <KnowledgeSources project={project} bot={bot} />
        </aside>
      )}
      <div className="min-w-0 flex-1">
        <FilesPane project={project} />
      </div>
    </div>
  )
}

/** Sidebar 2 is open on this place (area or bot). T21c: it follows the pane, so beside the Knowledge
 *  pane it shows the source groups (whatever an older state saved as its tab). */
function useSidebarSources(projectId: string) {
  const collapsed = useApp((s) => s.settings.sidebar2Collapsed)
  const selected = useApp((s) => (s.selection.kind === 'project' && s.selection.id === projectId) || (s.selection.kind === 'bot' && `bot:${s.selection.id}`.toUpperCase() === projectId.toUpperCase()))
  return !collapsed && selected
}

export function FilesPane({ project }: { project: Project }) {
  const pid = project.id
  useTabShortcuts(pid)
  const root = useFiles((s) => s.layouts[pid]?.root)
  const panes = useFiles((s) => s.layouts[pid]?.panes.length ?? 1)

  useEffect(() => preloadEditor(), [])

  // T16a: the tab strip on top; below it the active note, or the tree for a «New tab» (and when no
  // tab is open). Only the active tab's editor is mounted: the others keep their state in the store.
  // T18a: an item tab shows the item, read-only. T19a: one such column per pane.
  return (
    <div className="flex h-full min-h-0 flex-col" data-testid="notes-pane" data-panes={panes}>
      {root ? <LayoutView project={project} node={root} path={[]} multi={panes > 1} /> : <PaneView project={project} paneId={undefined} multi={false} />}
    </div>
  )
}

function LayoutView({ project, node, path, multi }: { project: Project; node: LayoutNode; path: NodePath; multi: boolean }) {
  if (!isSplit(node)) return <PaneView project={project} paneId={node.pane} multi={multi} />
  return <SplitView project={project} node={node} path={path} multi={multi} />
}

const STEP = 0.05

/** Two parts and the divider between them (drag it, or ←/→ ↑/↓ on it). */
function SplitView({ project, node, path, multi }: { project: Project; node: SplitNode; path: NodePath; multi: boolean }) {
  const ref = useRef<HTMLDivElement>(null)
  const row = node.dir === 'row'
  const set = (r: number) => useFiles.getState().setRatio(project.id, path, r)
  const onDown = (e: React.PointerEvent) => {
    if (e.button !== 0) return
    e.preventDefault()
    const box = ref.current?.getBoundingClientRect()
    if (!box) return
    const move = (ev: PointerEvent) => set(row ? (ev.clientX - box.left) / box.width : (ev.clientY - box.top) / box.height)
    const up = () => {
      window.removeEventListener('pointermove', move)
      window.removeEventListener('pointerup', up)
      window.removeEventListener('pointercancel', up)
    }
    window.addEventListener('pointermove', move)
    window.addEventListener('pointerup', up)
    window.addEventListener('pointercancel', up)
  }
  const onKey = (e: React.KeyboardEvent) => {
    const less = row ? 'ArrowLeft' : 'ArrowUp'
    const more = row ? 'ArrowRight' : 'ArrowDown'
    if (e.key !== less && e.key !== more) return
    e.preventDefault()
    set(node.ratio + (e.key === more ? STEP : -STEP))
  }
  return (
    <div ref={ref} className={`flex min-h-0 min-w-0 flex-1 ${row ? 'flex-row' : 'flex-col'}`} data-split={node.dir}>
      <div className="flex min-h-0 min-w-0 flex-col" style={{ flex: `${node.ratio} 1 0px` }}>
        <LayoutView project={project} node={node.a} path={[...path, 'a']} multi={multi} />
      </div>
      <div
        role="separator"
        tabIndex={0}
        aria-label={L.resizePanes}
        aria-orientation={row ? 'vertical' : 'horizontal'}
        aria-valuemin={10}
        aria-valuemax={90}
        aria-valuenow={Math.round(node.ratio * 100)}
        data-testid="pane-divider"
        onPointerDown={onDown}
        onKeyDown={onKey}
        className={`shrink-0 bg-line transition-colors duration-150 hover:bg-[color-mix(in_oklab,var(--accent)_45%,var(--line))] focus-visible:bg-[color-mix(in_oklab,var(--accent)_45%,var(--line))] focus-visible:outline-none ${row ? 'w-px cursor-col-resize px-[2px] bg-clip-content' : 'h-px cursor-row-resize py-[2px] bg-clip-content'}`}
      />
      <div className="flex min-h-0 min-w-0 flex-col" style={{ flex: `${1 - node.ratio} 1 0px` }}>
        <LayoutView project={project} node={node.b} path={[...path, 'b']} multi={multi} />
      </div>
    </div>
  )
}

const ZONE_CLASS: Record<string, string> = {
  left: 'inset-y-0 left-0 w-1/2',
  right: 'inset-y-0 right-0 w-1/2',
  top: 'inset-x-0 top-0 h-1/2',
  bottom: 'inset-x-0 bottom-0 h-1/2',
  center: 'inset-0',
}

/** One pane: its tab strip and its active tab. */
function PaneView({ project, paneId, multi }: { project: Project; paneId: number | undefined; multi: boolean }) {
  const pid = project.id
  const strip = usePaneStrip(pid, paneId)
  const active = useFiles((s) => paneId === undefined || s.layouts[pid]?.active === paneId)
  const number = useFiles((s) => {
    const l = s.layouts[pid]
    return l && paneId !== undefined ? leaves(l.root).indexOf(paneId) + 1 : 1
  })
  const zone = useDropHint((s) => (s.hint && s.hint.paneId === paneId ? s.hint.zone : null))
  const browseDir = useFiles((s) => s.browseDir[pid] ?? null)
  const tree = useFiles((s) => s.trees[pid])
  const tab = activeTab(strip)
  const item = tab?.item ?? null
  const open = tab?.path ?? null
  const emptyTab = (strip?.items.length ?? 0) > 0 && !open && !item
  const focus = () => paneId !== undefined && useFiles.getState().focusPane(pid, paneId)
  return (
    <section
      aria-label={multi ? T.paneLabel(number) : undefined}
      data-testid="knowledge-tabs-pane"
      data-pane={paneId ?? ''}
      data-active={active}
      onPointerDownCapture={focus}
      onFocusCapture={focus}
      className={`relative flex min-h-0 min-w-0 flex-1 flex-col ${multi && active ? 'outline outline-1 -outline-offset-1 outline-[color-mix(in_oklab,var(--accent)_55%,transparent)]' : ''}`}
    >
      <NoteTabs projectId={pid} paneId={paneId} />
      <div className="relative min-h-0 flex-1" data-pane-body={paneId}>
        {item ? (
          <ItemView key={item.ref} project={project} item={item} />
        ) : open ? (
          <FileView key={open} project={project} path={open} />
        ) : (
          <FilesBrowser project={project} browseDir={browseDir} tree={tree} emptyTab={emptyTab} />
        )}
        {zone && <div aria-hidden data-testid="drop-zone" data-zone={zone} className={`pointer-events-none absolute rounded-md bg-[color-mix(in_oklab,var(--accent)_14%,transparent)] ring-1 ring-[color-mix(in_oklab,var(--accent)_45%,transparent)] ${ZONE_CLASS[zone]}`} />}
      </div>
    </section>
  )
}

function FilesBrowser({ project, browseDir, tree, emptyTab }: { project: Project; browseDir: string | null; tree: ReturnType<typeof useFiles.getState>['trees'][string] | undefined; emptyTab: boolean }) {
  const pid = project.id
  // The counts and the recents need the tree (the column may have its notes folded): one shared scan.
  useEffect(() => {
    if (!tree) void useFiles.getState().loadTree(pid)
  }, [pid, tree])
  return (
    <div className="flex h-full min-h-0 flex-col" data-testid="files-browser">
      <header className="flex min-h-[46px] items-center gap-2 border-b border-line px-4 py-1.5">
        <div className="min-w-0 flex-1">
          <Breadcrumb projectId={pid} projectName={project.name} path={browseDir} isFile={false} />
        </div>
        <button type="button" onClick={openQuickOpen} className={btn}>
          {L.quickOpen} <kbd className="rounded-md bg-hover px-1.5 py-px font-sans text-[11.5px]">{shortcutText('⌘P')}</kbd>
        </button>
        <NewNoteMenu project={project} />
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[760px] px-8 pt-8 pb-24">
          {/* The tab is already «Knowledge»: no title repeating it, the folder is in the breadcrumbs. */}
          {emptyTab && (
            <p className="mb-4 text-[13.5px] text-muted" data-testid="new-tab-prompt">
              {P.newTabPrompt}
            </p>
          )}
          <div className="flex items-baseline justify-end gap-4">
            {tree && (
              <span className="text-[13px] text-muted tabular-nums" data-testid="files-count">
                {tree.files} {tree.files === 1 ? 'file' : 'files'} · {tree.notes} {tree.notes === 1 ? 'note' : 'notes'}
              </span>
            )}
          </div>
          {/* T21a: one tree per area, in the Knowledge column; here the recents and the prompt. */}
          <Recents projectId={pid} onOpen={(p) => openInPane(pid, p)} />
          <p className="mt-8 text-[12.5px] leading-6 text-muted/80">{P.browseHint}</p>
        </div>
      </div>
    </div>
  )
}
