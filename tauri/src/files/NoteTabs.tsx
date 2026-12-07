// T16a: the tab strip above the Notes pane. Click activates, middle-click closes, drag reorders
// (pointer events, no library), right-click opens Pin / Unpin and Close. Pinned tabs sit first, are
// narrower and show a pin (click to unpin). A dot marks unsaved changes; the tooltip has the path and
// the shortcuts. The shortcuts (⌘T, ⌘1–⌘9, ⌃Tab, ⌃⇧Tab) live while this strip is mounted, that is
// while the Notes pane is the visible pane; ⌘W comes from the app menu (`closeTabFromMenu`).

import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { Pin, Plus, X } from 'lucide-react'
import type { IpcClient } from '../ipc/client'
import { docKey, useFiles } from '../state/files'
import { useApp } from '../state/store'
import { L, P, T } from '../ui/labels'
import { isEmptyTab, tabKind, tabLabel, tabShortcut, tabTitle, type NoteTab } from './tabs'

/* ---------- Who gets ⌘W (the app menu asks) ---------- */

/** The project whose Notes pane is visible: the menu's ⌘W closes its active tab. */
let notesTarget: string | null = null
let notesApi: IpcClient | null = null

/** Tells Rust whether ⌘W closes a tab (and the menu item says «Close Tab») or the window. */
function setNotesTarget(projectId: string | null, api: IpcClient | null) {
  notesTarget = projectId
  if (api) notesApi = api
  void notesApi?.setNotesTabs?.(projectId !== null).catch(() => undefined)
}

/** ⌘W from the app menu while the Notes pane is visible: the active tab closes (never the window). */
export function closeTabFromMenu(): boolean {
  if (!notesTarget) return false
  void useFiles.getState().closeTab(notesTarget)
  return true
}

/** Where a dragged tab lands: the first tab whose middle is right of the pointer (else the end). */
export function dropIndex(x: number, rects: { left: number; width: number }[], from: number): number {
  for (let i = 0; i < rects.length; i++) {
    const mid = rects[i].left + rects[i].width / 2
    if (x < mid) return i > from ? i - 1 : i
  }
  return rects.length - 1
}

const DRAG_PX = 4
/** A drag just ended: the click that follows it does not activate a tab. */
let dragEnded = false

function useUnsaved(projectId: string, path: string | null) {
  return useFiles((s) => {
    if (!path) return false
    const d = s.docs[docKey(projectId, path)]
    // Drafts are kept with `\n`, like `base`.
    return !!d && (d.dirty || d.conflict || (d.draft !== null && d.draft !== d.base))
  })
}

function TabItem({ projectId, tab, index, active, dragged, onMenu, onDragStart }: { projectId: string; tab: NoteTab; index: number; active: boolean; dragged: boolean; onMenu(i: number, x: number, y: number): void; onDragStart(e: React.PointerEvent, i: number): void }) {
  const files = useFiles.getState()
  const unsaved = useUnsaved(projectId, tab.path)
  const title = tabLabel(tab, L.newTab)
  const kind = tabKind(tab)
  const tip = `${tab.path ?? (tab.item ? `${tab.item.title} · ${L.readOnly}` : L.newTab)}${tab.pinned ? ` · ${L.unpin} to close` : ''}\n${P.tabShortcuts}`
  return (
    <div
      role="tab"
      aria-selected={active}
      tabIndex={active ? 0 : -1}
      title={tip}
      data-tab-index={index}
      data-path={tab.path ?? ''}
      data-kind={kind ?? ''}
      data-ref={tab.item?.ref}
      data-pinned={tab.pinned}
      onPointerDown={(e) => e.button === 0 && onDragStart(e, index)}
      onClick={() => {
        if (dragEnded) dragEnded = false
        else files.activateTab(projectId, index)
      }}
      onMouseDown={(e) => e.button === 1 && e.preventDefault()}
      onAuxClick={(e) => {
        if (e.button !== 1) return
        e.preventDefault()
        void files.closeTab(projectId, index)
      }}
      onContextMenu={(e) => {
        e.preventDefault()
        onMenu(index, e.clientX, e.clientY)
      }}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') files.activateTab(projectId, index)
      }}
      className={`group flex h-7 shrink-0 cursor-default items-center gap-1 rounded-lg px-2 text-[12.5px] select-none ${tab.pinned ? 'max-w-[110px]' : 'max-w-[200px] min-w-[90px]'} ${active ? 'bg-panel text-fg shadow-sm' : 'text-muted hover:bg-hover hover:text-fg'} ${dragged ? 'opacity-60' : ''}`}
    >
      {tab.pinned && (
        <button
          type="button"
          aria-label={`${L.unpin} ${title}`}
          onPointerDown={(e) => e.stopPropagation()}
          onClick={(e) => {
            e.stopPropagation()
            files.setPinned(projectId, index, false)
          }}
          className="grid size-4 shrink-0 place-items-center rounded text-muted hover:text-fg"
        >
          <Pin className="size-3" aria-hidden />
        </button>
      )}
      <span className="min-w-0 flex-1 truncate">{title}</span>
      {unsaved && (
        <span data-testid="tab-unsaved" aria-label={L.unsavedChanges} className="size-1.5 shrink-0 rounded-full bg-[var(--accent)]" />
      )}
      {!tab.pinned && (
        <button
          type="button"
          aria-label={`${L.closeTab} ${title}`}
          onPointerDown={(e) => e.stopPropagation()}
          onClick={(e) => {
            e.stopPropagation()
            void files.closeTab(projectId, index)
          }}
          className={`grid size-4 shrink-0 place-items-center rounded text-muted hover:bg-hover hover:text-fg ${active ? '' : 'opacity-0 group-hover:opacity-100 focus:opacity-100'}`}
        >
          <X className="size-3" aria-hidden />
        </button>
      )}
    </div>
  )
}

function TabMenu({ projectId, tabId, x, y, onClose }: { projectId: string; tabId: number; x: number; y: number; onClose(): void }) {
  // By id: the strip may change while the menu is open.
  const index = useFiles((s) => s.tabs[projectId]?.items.findIndex((t) => t.id === tabId) ?? -1)
  const tab = useFiles((s) => s.tabs[projectId]?.items[index])
  const ref = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const onDown = (e: MouseEvent) => !ref.current?.contains(e.target as Node) && onClose()
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onClose()
    document.addEventListener('mousedown', onDown)
    document.addEventListener('keydown', onKey)
    return () => {
      document.removeEventListener('mousedown', onDown)
      document.removeEventListener('keydown', onKey)
    }
  }, [onClose])
  if (!tab) return null
  const files = useFiles.getState()
  const item = 'flex w-full rounded-lg px-3 py-1.5 text-left text-[13px] hover:bg-hover disabled:opacity-40'
  return (
    <div ref={ref} role="menu" aria-label={tabLabel(tab, L.newTab)} style={{ left: x, top: y }} className="palette-enter fixed z-40 w-44 rounded-xl border border-line bg-panel p-1 shadow-lg">
      <button
        type="button"
        role="menuitem"
        className={item}
        disabled={isEmptyTab(tab)}
        onClick={() => {
          files.setPinned(projectId, index, !tab.pinned)
          onClose()
        }}
      >
        {tab.pinned ? L.unpin : L.pin}
      </button>
      <button
        type="button"
        role="menuitem"
        className={item}
        disabled={tab.pinned}
        onClick={() => {
          void files.closeTab(projectId, index)
          onClose()
        }}
      >
        {L.closeTab}
      </button>
    </div>
  )
}

/** Closing a tab whose changes could not be saved: Save (write over the disk) / Discard / Cancel. */
function CloseQuestion({ projectId }: { projectId: string }) {
  const id = useFiles((s) => s.closeAsk[projectId] ?? null)
  const tab = useFiles((s) => s.tabs[projectId]?.items.find((t) => t.id === id))
  const err = useFiles((s) => (tab?.path ? s.docs[docKey(projectId, tab.path)]?.saveError : null) ?? null)
  const conflict = useFiles((s) => (tab?.path ? !!s.docs[docKey(projectId, tab.path)]?.conflict : false))
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  if (!tab) return null
  const files = useFiles.getState()
  const btn = 'rounded-full border border-line bg-panel px-3 py-0.5 text-[12.5px] hover:bg-hover disabled:opacity-40'
  return (
    <div role="alertdialog" aria-label={L.unsavedChanges} className="mx-4 mt-2 flex flex-wrap items-center gap-2 rounded-xl border border-line bg-bubble px-3 py-2 text-[13px] leading-5">
      <span className="min-w-0 flex-1">
        {(conflict ? T.closeConflict : T.closeUnsaved)(tabTitle(tab.path, L.newTab))}
        {err && <span className="block text-[12.5px] text-muted">{err}</span>}
      </span>
      <span className="flex shrink-0 gap-1.5">
        <button type="button" className={btn} disabled={!writable} onClick={() => void files.resolveClose(projectId, 'save')}>
          {L.save}
        </button>
        <button type="button" className={btn} onClick={() => void files.resolveClose(projectId, 'discard')}>
          {L.discard}
        </button>
        <button type="button" className={btn} autoFocus onClick={() => void files.resolveClose(projectId, 'cancel')}>
          {L.cancel}
        </button>
      </span>
    </div>
  )
}

/** Shortcuts and the menu's ⌘W, while the Notes pane of `projectId` is visible. */
function useTabShortcuts(projectId: string) {
  const api = useApp((s) => s.api)
  // Before paint: by the time the pane is on screen, Rust already knows ⌘W closes a tab.
  useLayoutEffect(() => {
    setNotesTarget(projectId, api)
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.isComposing) return
      const a = tabShortcut(e)
      if (!a) return
      e.preventDefault()
      const f = useFiles.getState()
      if (a.kind === 'new') f.newTab(projectId)
      else if (a.kind === 'nth') f.nthTab(projectId, a.n)
      else if (a.kind === 'cycle') f.cycleTab(projectId, a.dir)
      else void f.closeTab(projectId)
    }
    window.addEventListener('keydown', onKey)
    return () => {
      window.removeEventListener('keydown', onKey)
      if (notesTarget === projectId) setNotesTarget(null, api)
    }
  }, [projectId, api])
}

export function NoteTabs({ projectId }: { projectId: string }) {
  useTabShortcuts(projectId)
  const strip = useFiles((s) => s.tabs[projectId])
  const hint = useFiles((s) => s.tabHint[projectId] ?? null)
  const [menu, setMenu] = useState<{ tabId: number; x: number; y: number } | null>(null)
  const [dragging, setDragging] = useState<number | null>(null)
  const list = useRef<HTMLDivElement>(null)

  const onDragStart = (e: React.PointerEvent, from: number) => {
    const startX = e.clientX
    const el = e.currentTarget as HTMLElement
    let moved = false
    const rects = () => [...(list.current?.querySelectorAll<HTMLElement>('[data-tab-index]') ?? [])].map((t) => t.getBoundingClientRect())
    const onMove = (ev: PointerEvent) => {
      if (!moved && Math.abs(ev.clientX - startX) < DRAG_PX) return
      moved = true
      setDragging(from)
    }
    const onUp = (ev: PointerEvent) => {
      window.removeEventListener('pointermove', onMove)
      window.removeEventListener('pointerup', onUp)
      window.removeEventListener('pointercancel', onCancel)
      setDragging(null)
      if (!moved) return
      dragEnded = true
      setTimeout(() => (dragEnded = false), 0)
      useFiles.getState().moveTab(projectId, from, dropIndex(ev.clientX, rects(), from))
    }
    const onCancel = () => {
      window.removeEventListener('pointermove', onMove)
      window.removeEventListener('pointerup', onUp)
      window.removeEventListener('pointercancel', onCancel)
      setDragging(null)
    }
    try {
      el.setPointerCapture?.(e.pointerId)
    } catch {
      // Not every pointer can be captured (synthetic events): the window listeners are enough.
    }
    window.addEventListener('pointermove', onMove)
    window.addEventListener('pointerup', onUp)
    window.addEventListener('pointercancel', onCancel)
  }

  if (!strip || strip.items.length === 0) return <CloseQuestion projectId={projectId} />
  return (
    <>
      <div className="flex items-center gap-1 border-b border-line px-3 py-1">
        <div ref={list} role="tablist" aria-label={L.openNotes} className="flex min-w-0 flex-1 items-center gap-0.5 overflow-x-auto" data-dragging={dragging ?? undefined}>
          {strip.items.map((t, i) => (
            <TabItem key={t.id} projectId={projectId} tab={t} index={i} active={i === strip.active} dragged={dragging === i} onMenu={(index, x, y) => setMenu({ tabId: strip.items[index].id, x, y })} onDragStart={onDragStart} />
          ))}
        </div>
        {hint && (
          <span role="status" className="shrink-0 text-[12px] text-muted">
            {hint}
          </span>
        )}
        <button type="button" aria-label={L.newTab} title={`${L.newTab} ⌘T`} onClick={() => useFiles.getState().newTab(projectId)} className="grid size-7 shrink-0 place-items-center rounded-full text-muted hover:bg-hover hover:text-fg">
          <Plus className="size-3.5" aria-hidden />
        </button>
      </div>
      {menu && <TabMenu projectId={projectId} tabId={menu.tabId} x={menu.x} y={menu.y} onClose={() => setMenu(null)} />}
      <CloseQuestion projectId={projectId} />
    </>
  )
}
