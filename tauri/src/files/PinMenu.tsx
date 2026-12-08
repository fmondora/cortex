// T23a: «Pin to knowledge» / «Unpin from knowledge» for a note or file of an area, in its menus: the
// context menu of the Knowledge column's rows and of the tree, the editor header's menu, the tab menu.
// Not for a bot's folder, memories, chats or MCP servers. Read-only data folder: shown, disabled, with
// the reason as tooltip. Rust writes the pin; the group follows on `pins-changed` and on the answer.

import { useCallback, useEffect, useRef, useState } from 'react'
import { MoreHorizontal, Pin, PinOff } from 'lucide-react'
import { isBotPlace } from '../bots/model'
import { isPinned, usePins } from '../state/pins'
import { useApp } from '../state/store'
import { L, P } from '../ui/labels'

/** Notes and files of an area can be pinned (a bot's own folder cannot). */
export const pinnable = (projectId: string, path: string | null | undefined): path is string => !!path && !isBotPlace(projectId)

/** Whether `path` is pinned, loading the area's pins the first time it is asked. */
export function usePinned(projectId: string, path: string | null): boolean {
  const api = usePins((s) => s.api)
  const loaded = usePins((s) => !!s.views[projectId])
  const pinned = usePins((s) => (path ? isPinned(s, projectId, path) : false))
  useEffect(() => {
    if (api && !loaded && !isBotPlace(projectId)) void usePins.getState().load(projectId)
  }, [api, loaded, projectId])
  return pinned
}

const itemCls = 'flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-[13px] hover:bg-hover disabled:opacity-40'

/** The menu item; `onDone` closes the menu around it. */
export function PinMenuItem({ projectId, path, onDone, className = itemCls }: { projectId: string; path: string; onDone?(): void; className?: string }) {
  const pinned = usePinned(projectId, path)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const label = pinned ? L.unpinFromKnowledge : L.pinToKnowledge
  return (
    <button
      type="button"
      role="menuitem"
      data-testid="pin-note"
      data-pinned={pinned}
      disabled={!writable}
      title={writable ? label : P.pinsReadOnly}
      className={className}
      onClick={() => {
        const pins = usePins.getState()
        void (pinned ? pins.unpin(projectId, path) : pins.pin(projectId, path))
        onDone?.()
      }}
    >
      {pinned ? <PinOff className="size-3.5 shrink-0 text-muted" aria-hidden /> : <Pin className="size-3.5 shrink-0 text-muted" aria-hidden />}
      {label}
    </button>
  )
}

/** Closes on a click outside or Escape. */
function useDismiss(open: boolean, ref: React.RefObject<HTMLElement | null>, onClose: () => void) {
  useEffect(() => {
    if (!open) return
    const onDown = (e: MouseEvent) => !ref.current?.contains(e.target as Node) && onClose()
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onClose()
    document.addEventListener('mousedown', onDown)
    document.addEventListener('keydown', onKey)
    return () => {
      document.removeEventListener('mousedown', onDown)
      document.removeEventListener('keydown', onKey)
    }
  }, [open, ref, onClose])
}

/** A row's context menu at the pointer (the Knowledge column, the tree, the Pinned group). */
export function NoteMenu({ projectId, path, x, y, onClose }: { projectId: string; path: string; x: number; y: number; onClose(): void }) {
  const ref = useRef<HTMLDivElement>(null)
  useDismiss(true, ref, onClose)
  useEffect(() => ref.current?.querySelector<HTMLButtonElement>('[role="menuitem"]:not(:disabled)')?.focus(), [])
  return (
    <div ref={ref} role="menu" aria-label={L.noteActions} data-testid="note-menu" style={{ left: x, top: y }} className="palette-enter fixed z-40 w-52 rounded-xl border border-line bg-panel p-1 shadow-lg">
      <PinMenuItem projectId={projectId} path={path} onDone={onClose} />
    </div>
  )
}

/** A context-menu target for a row: `open(e, path)` from `onContextMenu`, `menu` to render. */
export function useNoteMenu(projectId: string) {
  const [at, setAt] = useState<{ path: string; x: number; y: number } | null>(null)
  /** Stable (the tree's rows are memoized). */
  const openAt = useCallback((path: string, x: number, y: number) => setAt({ path, x, y }), [])
  const open = (e: React.MouseEvent, path: string) => {
    if (!pinnable(projectId, path)) return
    e.preventDefault()
    openAt(path, e.clientX, e.clientY)
  }
  const menu = at ? <NoteMenu projectId={projectId} path={at.path} x={at.x} y={at.y} onClose={() => setAt(null)} /> : null
  return { open, openAt, menu, canPin: pinnable(projectId, 'x') }
}

/** The editor header's «Note actions» menu (a button with the menu below it). `extra`: items before Pin
 *  (a narrow header moves Rename here, so the file name keeps its room). */
export function NoteHeaderMenu({ projectId, path, className, extra }: { projectId: string; path: string; className: string; extra?: (close: () => void) => React.ReactNode }) {
  const [open, setOpen] = useState(false)
  const ref = useRef<HTMLDivElement>(null)
  useDismiss(open, ref, () => setOpen(false))
  return (
    <div ref={ref} className="relative shrink-0">
      <button type="button" aria-haspopup="menu" aria-expanded={open} aria-label={L.noteActions} title={L.noteActions} data-testid="note-actions" className={className} onClick={() => setOpen((o) => !o)}>
        <MoreHorizontal className="size-3.5" aria-hidden />
      </button>
      {open && (
        <div role="menu" aria-label={L.noteActions} className="palette-enter absolute top-full right-0 z-30 mt-1.5 w-52 rounded-2xl border border-line bg-panel p-1.5 shadow-lg">
          {extra?.(() => setOpen(false))}
          <PinMenuItem projectId={projectId} path={path} onDone={() => setOpen(false)} />
        </div>
      )}
    </div>
  )
}

export const menuItemCls = itemCls
