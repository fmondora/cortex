// T16a: the tab strip above the Notes pane. Click activates, middle-click closes, drag reorders
// (pointer events, no library), right-click opens Pin / Unpin and Close. Pinned tabs sit first, are
// narrower and show a pin (click to unpin). A dot marks unsaved changes; the tooltip has the path and
// the shortcuts. The shortcuts (⌘T, ⌘1–⌘9, ⌃Tab, ⌃⇧Tab) live while the Knowledge pane is visible
// (`useTabShortcuts`, mounted once by the pane); ⌘W comes from the app menu (`closeTabFromMenu`).
// T19a: one strip per pane. The shortcuts act on the active pane; ⌘\ / ⌥⌘\ split it, ⌘⌥←/→ move the
// focus. A tab dragged onto another pane's strip moves there; onto a pane's body, to its center (moves)
// or an edge (splits there).

import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { create } from 'zustand'
import { Pin, Plus, X } from 'lucide-react'
import type { IpcClient } from '../ipc/client'
import { docKey, useFiles } from '../state/files'
import { useApp } from '../state/store'
import { L, P, T } from '../ui/labels'
import { dropZone, paneOf, type Edge } from './layout'
import { pinnable, PinMenuItem } from './PinMenu'
import { EMPTY_STRIP, isEmptyTab, paneShortcut, tabKind, tabLabel, tabShortcut, tabTitle, type NoteTab, type TabStrip } from './tabs'
import { shortcutText } from '../ui/platform'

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

/** T19a: where a dragged tab would land (the pane bodies show it). */
export type DropHint = { paneId: number; zone: Edge | 'center' } | null
export const useDropHint = create<{ hint: DropHint; set(h: DropHint): void }>((set) => ({ hint: null, set: (hint) => set({ hint }) }))

/** The drop target under the pointer: a pane's tab bar (with the index), or a pane's body (zone). */
export function dropTargetAt(x: number, y: number, fromPane: number, fromIndex: number): { paneId: number; where: { index: number } | Edge | 'center' } | null {
  const el = typeof document.elementFromPoint === 'function' ? document.elementFromPoint(x, y) : null
  if (!el) return null
  const bar = el.closest<HTMLElement>('[data-pane-tabs]')
  if (bar) {
    const paneId = Number(bar.dataset.paneTabs)
    const rects = [...bar.querySelectorAll<HTMLElement>('[data-tab-index]')].map((t) => t.getBoundingClientRect())
    // Within its own strip a tab is not counted twice; in another strip it is inserted before `i`.
    const index = paneId === fromPane ? dropIndex(x, rects, fromIndex) : rects.findIndex((r) => x < r.left + r.width / 2)
    return { paneId, where: { index: index < 0 ? rects.length : index } }
  }
  const body = el.closest<HTMLElement>('[data-pane-body]')
  if (!body) return null
  return { paneId: Number(body.dataset.paneBody), where: dropZone(body.getBoundingClientRect(), x, y) }
}

function useUnsaved(projectId: string, path: string | null) {
  return useFiles((s) => {
    if (!path) return false
    const d = s.docs[docKey(projectId, path)]
    // Drafts are kept with `\n`, like `base`.
    return !!d && (d.dirty || d.conflict || (d.draft !== null && d.draft !== d.base))
  })
}

function TabItem({ projectId, paneId, tab, index, active, dragged, onMenu, onDragStart }: { projectId: string; paneId: number | undefined; tab: NoteTab; index: number; active: boolean; dragged: boolean; onMenu(i: number, x: number, y: number): void; onDragStart(e: React.PointerEvent, i: number): void }) {
  const files = useFiles.getState()
  const unsaved = useUnsaved(projectId, tab.path)
  const title = tabLabel(tab, L.newTab)
  const kind = tabKind(tab)
  const tip = `${tab.path ?? (tab.item ? `${tab.item.title} · ${L.readOnly}` : L.newTab)}${tab.pinned ? ` · ${L.unpin} to close` : ''}\n${P.tabShortcuts}\n${P.splitShortcuts}`
  return (
    <div
      role="tab"
      aria-selected={active}
      tabIndex={active ? 0 : -1}
      title={tip}
      data-tab-index={index}
      data-tab-id={tab.id}
      data-path={tab.path ?? ''}
      data-kind={kind ?? ''}
      data-ref={tab.item?.ref}
      data-pinned={tab.pinned}
      onPointerDown={(e) => e.button === 0 && onDragStart(e, index)}
      onClick={() => {
        if (dragEnded) dragEnded = false
        else files.activateTab(projectId, index, paneId)
      }}
      onMouseDown={(e) => e.button === 1 && e.preventDefault()}
      onAuxClick={(e) => {
        if (e.button !== 1) return
        e.preventDefault()
        void files.closeTab(projectId, index, paneId)
      }}
      onContextMenu={(e) => {
        e.preventDefault()
        onMenu(index, e.clientX, e.clientY)
      }}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') files.activateTab(projectId, index, paneId)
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
            files.setPinned(projectId, index, false, paneId)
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
            void files.closeTab(projectId, index, paneId)
          }}
          className={`grid size-4 shrink-0 place-items-center rounded text-muted hover:bg-hover hover:text-fg ${active ? '' : 'opacity-0 group-hover:opacity-100 focus:opacity-100'}`}
        >
          <X className="size-3" aria-hidden />
        </button>
      )}
    </div>
  )
}

/** A pane's strip (the only one when there is no layout yet). */
export function usePaneStrip(projectId: string, paneId: number | undefined): TabStrip | undefined {
  return useFiles((s) => {
    const l = s.layouts[projectId]
    return (l && paneId !== undefined ? paneOf(l, paneId)?.strip : undefined) ?? s.tabs[projectId]
  })
}

function TabMenu({ projectId, paneId, tabId, x, y, onClose }: { projectId: string; paneId: number | undefined; tabId: number; x: number; y: number; onClose(): void }) {
  // By id: the strip may change while the menu is open.
  const strip = usePaneStrip(projectId, paneId) ?? EMPTY_STRIP
  const index = strip.items.findIndex((t) => t.id === tabId)
  const tab = strip.items[index]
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
    <div ref={ref} role="menu" aria-label={tabLabel(tab, L.newTab)} style={{ left: x, top: y }} className="palette-enter fixed z-40 w-52 rounded-xl border border-line bg-panel p-1 shadow-lg">
      <button
        type="button"
        role="menuitem"
        className={item}
        disabled={isEmptyTab(tab)}
        onClick={() => {
          files.setPinned(projectId, index, !tab.pinned, paneId)
          onClose()
        }}
      >
        {tab.pinned ? L.unpin : L.pin}
      </button>
      {pinnable(projectId, tab.path) && <PinMenuItem projectId={projectId} path={tab.path} onDone={onClose} className={`${item} items-center gap-2`} />}
      {(['row', 'column'] as const).map((dir) => (
        <button
          key={dir}
          type="button"
          role="menuitem"
          className={item}
          onClick={() => {
            files.activateTab(projectId, index, paneId)
            files.splitPane(projectId, dir, paneId)
            onClose()
          }}
        >
          {dir === 'row' ? L.splitRight : L.splitDown}
        </button>
      ))}
      <button
        type="button"
        role="menuitem"
        className={item}
        disabled={tab.pinned}
        onClick={() => {
          void files.closeTab(projectId, index, paneId)
          onClose()
        }}
      >
        {L.closeTab}
      </button>
    </div>
  )
}

/** Closing a tab whose changes could not be saved: Save (write over the disk) / Discard / Cancel. */
function CloseQuestion({ projectId, paneId }: { projectId: string; paneId: number | undefined }) {
  const id = useFiles((s) => s.closeAsk[projectId] ?? null)
  const tab = usePaneStrip(projectId, paneId)?.items.find((t) => t.id === id)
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

/** Shortcuts and the menu's ⌘W, while the Knowledge pane of `projectId` is visible (mounted once). */
export function useTabShortcuts(projectId: string) {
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
    // T19a: split and focus, before the editor sees them (CodeMirror binds ⌥⌘\ to «indent»).
    const onPaneKey = (e: KeyboardEvent) => {
      if (e.isComposing) return
      const a = paneShortcut(e)
      if (!a) return
      e.preventDefault()
      e.stopPropagation()
      const f = useFiles.getState()
      if (a.kind === 'split') f.splitPane(projectId, a.dir)
      else f.focusNeighbour(projectId, a.dir)
    }
    window.addEventListener('keydown', onKey)
    window.addEventListener('keydown', onPaneKey, true)
    return () => {
      window.removeEventListener('keydown', onKey)
      window.removeEventListener('keydown', onPaneKey, true)
      if (notesTarget === projectId) setNotesTarget(null, api)
    }
  }, [projectId, api])
}

export function NoteTabs({ projectId, paneId }: { projectId: string; paneId?: number }) {
  const strip = usePaneStrip(projectId, paneId)
  // T19a: the hint shows in the active pane only.
  const hint = useFiles((s) => (paneId === undefined || s.layouts[projectId]?.active === paneId ? (s.tabHint[projectId] ?? null) : null))
  const [menu, setMenu] = useState<{ tabId: number; x: number; y: number } | null>(null)
  const [dragging, setDragging] = useState<number | null>(null)
  const list = useRef<HTMLDivElement>(null)

  const onDragStart = (e: React.PointerEvent, from: number) => {
    const startX = e.clientX
    const el = e.currentTarget as HTMLElement
    let moved = false
    const rects = () => [...(list.current?.querySelectorAll<HTMLElement>('[data-tab-index]') ?? [])].map((t) => t.getBoundingClientRect())
    const startY = e.clientY
    const tabId = strip?.items[from]?.id
    const hints = useDropHint.getState()
    const onMove = (ev: PointerEvent) => {
      if (!moved && Math.abs(ev.clientX - startX) < DRAG_PX && Math.abs(ev.clientY - startY) < DRAG_PX) return
      moved = true
      setDragging(from)
      // T19a: over a pane's body, the zone it would land in.
      const t = paneId !== undefined ? dropTargetAt(ev.clientX, ev.clientY, paneId, from) : null
      hints.set(t && typeof t.where === 'string' ? { paneId: t.paneId, zone: t.where } : null)
    }
    const end = () => {
      window.removeEventListener('pointermove', onMove)
      window.removeEventListener('pointerup', onUp)
      window.removeEventListener('pointercancel', onCancel)
      setDragging(null)
      hints.set(null)
    }
    const onUp = (ev: PointerEvent) => {
      end()
      if (!moved) return
      dragEnded = true
      setTimeout(() => (dragEnded = false), 0)
      const t = paneId !== undefined && tabId !== undefined ? dropTargetAt(ev.clientX, ev.clientY, paneId, from) : null
      if (t && tabId !== undefined) useFiles.getState().dropTab(projectId, tabId, t.paneId, t.where)
      else if (!t) useFiles.getState().moveTab(projectId, from, dropIndex(ev.clientX, rects(), from), paneId)
    }
    const onCancel = () => end()
    try {
      el.setPointerCapture?.(e.pointerId)
    } catch {
      // Not every pointer can be captured (synthetic events): the window listeners are enough.
    }
    window.addEventListener('pointermove', onMove)
    window.addEventListener('pointerup', onUp)
    window.addEventListener('pointercancel', onCancel)
  }

  if (!strip || strip.items.length === 0) return <CloseQuestion projectId={projectId} paneId={paneId} />
  return (
    <>
      <div className="flex items-center gap-1 border-b border-line px-3 py-1" data-pane-tabs={paneId}>
        <div ref={list} role="tablist" aria-label={L.openNotes} className="flex min-w-0 flex-1 items-center gap-0.5 overflow-x-auto" data-dragging={dragging ?? undefined}>
          {strip.items.map((t, i) => (
            <TabItem key={t.id} projectId={projectId} paneId={paneId} tab={t} index={i} active={i === strip.active} dragged={dragging === i} onMenu={(index, x, y) => setMenu({ tabId: strip.items[index].id, x, y })} onDragStart={onDragStart} />
          ))}
        </div>
        {hint && (
          <span role="status" className="shrink-0 text-[12px] text-muted">
            {hint}
          </span>
        )}
        <button
          type="button"
          aria-label={L.newTab}
          title={`${L.newTab} ${shortcutText('⌘T')}`}
          onClick={() => {
            const f = useFiles.getState()
            if (paneId !== undefined) f.focusPane(projectId, paneId)
            f.newTab(projectId)
          }}
          className="grid size-7 shrink-0 place-items-center rounded-full text-muted hover:bg-hover hover:text-fg"
        >
          <Plus className="size-3.5" aria-hidden />
        </button>
      </div>
      {menu && <TabMenu projectId={projectId} paneId={paneId} tabId={menu.tabId} x={menu.x} y={menu.y} onClose={() => setMenu(null)} />}
      <CloseQuestion projectId={projectId} paneId={paneId} />
    </>
  )
}
