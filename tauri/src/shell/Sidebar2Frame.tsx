// T21c (I15 B7): sidebar 2's frame, shared by the area and the bot sidebar. Its width is the user's:
// drag the right edge (or ←/→ on it), double-click for the default. Saved in `tauri-settings.json` as
// the optional `sidebar2Width` (absent = the default); while dragging only the screen changes, the
// value is saved once on release.

import { useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from 'react'
import { useApp } from '../state/store'
import { themeAttrs } from '../themes/theme'
import { L, P } from '../ui/labels'

export const SIDEBAR2_DEFAULT_WIDTH = 300
export const SIDEBAR2_MIN_WIDTH = 240
export const SIDEBAR2_MAX_WIDTH = 480
/** One arrow key press on the edge. */
export const SIDEBAR2_STEP = 16

export const clampSidebar2 = (w: number) => Math.round(Math.min(SIDEBAR2_MAX_WIDTH, Math.max(SIDEBAR2_MIN_WIDTH, w)))

/** The saved width (clamped), or the default. */
export function useSidebar2Width(): number {
  const saved = useApp((s) => s.settings.sidebar2Width)
  return typeof saved === 'number' && Number.isFinite(saved) ? clampSidebar2(saved) : SIDEBAR2_DEFAULT_WIDTH
}

type ThemeAttrs = ReturnType<typeof themeAttrs>

/** `children` gets the width to draw at (the inner column keeps it while the frame animates). */
export function Sidebar2Frame({ open, theme, children }: { open: boolean; theme: ThemeAttrs; children: (width: number) => ReactNode }) {
  const saved = useSidebar2Width()
  const [drag, setDrag] = useState<number | null>(null)
  const width = drag ?? saved
  const start = useRef<{ x: number; w: number } | null>(null)
  const save = (w: number | null) => useApp.getState().updateSettings({ sidebar2Width: w === null ? null : clampSidebar2(w) })

  const onPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return
    e.preventDefault()
    start.current = { x: e.clientX, w: saved }
    setDrag(saved)
    const move = (ev: globalThis.PointerEvent) => {
      if (start.current) setDrag(clampSidebar2(start.current.w + ev.clientX - start.current.x))
    }
    const up = (ev: globalThis.PointerEvent) => {
      window.removeEventListener('pointermove', move)
      window.removeEventListener('pointerup', up)
      window.removeEventListener('pointercancel', up)
      const s = start.current
      start.current = null
      setDrag(null)
      // A cancelled drag (the system took the pointer) changes nothing.
      if (!s || ev.type === 'pointercancel') return
      const w = clampSidebar2(s.w + ev.clientX - s.x)
      if (w !== saved) save(w)
    }
    window.addEventListener('pointermove', move)
    window.addEventListener('pointerup', up)
    window.addEventListener('pointercancel', up)
  }
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const next =
      e.key === 'ArrowLeft' ? saved - SIDEBAR2_STEP : e.key === 'ArrowRight' ? saved + SIDEBAR2_STEP : e.key === 'Home' ? SIDEBAR2_MIN_WIDTH : e.key === 'End' ? SIDEBAR2_MAX_WIDTH : null
    if (next === null) return
    e.preventDefault()
    if (clampSidebar2(next) !== saved) save(next)
  }

  return (
    <div
      inert={!open}
      data-testid="sidebar2"
      data-open={open}
      data-width={width}
      {...theme}
      style={{ width: open ? width : 0 }}
      className={`relative shrink-0 overflow-hidden border-line bg-side ${drag === null ? 'transition-[width] duration-200 ease-out' : ''} ${open ? 'border-r' : ''}`}
    >
      {/* Closed, it holds nothing: never a second Knowledge tree hidden in the DOM (T21a). */}
      {open && children(width)}
      {open && (
        <div
          role="separator"
          tabIndex={0}
          aria-label={L.resizeSidebar}
          aria-orientation="vertical"
          aria-valuemin={SIDEBAR2_MIN_WIDTH}
          aria-valuemax={SIDEBAR2_MAX_WIDTH}
          aria-valuenow={width}
          title={P.resizeSidebarHint}
          data-testid="sidebar2-resize"
          onPointerDown={onPointerDown}
          onDoubleClick={() => save(null)}
          onKeyDown={onKeyDown}
          className="absolute inset-y-0 right-0 z-10 w-1.5 cursor-col-resize transition-colors duration-150 hover:bg-[color-mix(in_oklab,var(--accent)_35%,transparent)] focus-visible:bg-[color-mix(in_oklab,var(--accent)_45%,transparent)] focus-visible:outline-none"
        />
      )}
    </div>
  )
}
