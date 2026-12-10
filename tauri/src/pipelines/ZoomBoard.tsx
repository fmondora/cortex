// T22e (I20): zoom and pan for the pipeline board (both views). The board stays HTML buttons over an
// SVG layer; this scales and moves that layer with a CSS transform (vector, re-rasterised: text stays
// crisp), never a bitmap or a canvas. Wheel or pinch zooms around the pointer, dragging the background
// pans, − / % / + / Fit buttons, ⌘+ ⌘− ⌘0 only while the board (or a node in it) has focus, 25–400 %.

import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { Maximize2, Minus, Plus } from 'lucide-react'
import { L, P, T } from '../ui/labels'
import { anyModKey, shortcutText } from '../ui/platform'

export const ZOOM_MIN = 0.25
export const ZOOM_MAX = 4
/** The steps of − and +, ⌘− and ⌘+. */
const SETTLE_MS = 200

export const ZOOM_STEPS = [0.25, 0.33, 0.5, 0.67, 0.75, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4]

export const clampZoom = (z: number) => Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, Number.isFinite(z) ? z : 1))
export const zoomIn = (z: number) => ZOOM_STEPS.find((s) => s > z + 1e-6) ?? ZOOM_MAX
export const zoomOut = (z: number) => [...ZOOM_STEPS].reverse().find((s) => s < z - 1e-6) ?? ZOOM_MIN
export const percent = (z: number) => Math.round(z * 100)

export type View = { z: number; x: number; y: number }

/** Zooms to `z` keeping the point `(px, py)` of the viewport still. */
export function zoomAround(v: View, z: number, px: number, py: number): View {
  const nz = clampZoom(z)
  const k = nz / v.z
  return { z: nz, x: px - (px - v.x) * k, y: py - (py - v.y) * k }
}

/** The whole content inside the viewport (at most 100 %), centred. */
export function fitView(cw: number, ch: number, vw: number, vh: number, pad = 16): View {
  if (vw <= 0 || vh <= 0 || cw <= 0 || ch <= 0) return { z: 1, x: 0, y: 0 }
  const z = clampZoom(Math.min(1, (vw - pad * 2) / cw, (vh - pad * 2) / ch))
  return { z, x: (vw - cw * z) / 2, y: (vh - ch * z) / 2 }
}

const btn = 'grid h-7 min-w-7 place-items-center rounded-full px-1.5 text-[12px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg disabled:opacity-40'

export function ZoomBoard({
  width,
  height,
  zoom,
  onZoom,
  testId,
  onView,
  children,
}: {
  /** The content's size at 100 %. */
  width: number
  height: number
  /** The remembered zoom (1 = 100 %). */
  zoom: number
  /** Called with the new zoom, rounded to the percent. */
  onZoom(z: number): void
  testId: string
  /** Called after every zoom or pan (a popover anchored inside follows). */
  onView?: () => void
  children: ReactNode
}) {
  const box = useRef<HTMLDivElement>(null)
  const [view, setView] = useState<View>(() => ({ z: clampZoom(zoom), x: 0, y: 0 }))
  const viewRef = useRef(view)
  viewRef.current = view
  const drag = useRef<{ x: number; y: number; vx: number; vy: number } | null>(null)
  const [dragging, setDragging] = useState(false)

  // The remembered zoom (store, then tauri-state.json) follows the buttons and keys at once; a wheel
  // or pinch gesture commits it when it settles, not on every tick.
  const committed = useRef(percent(view.z))
  const settle = useRef<ReturnType<typeof setTimeout> | null>(null)
  const onZoomRef = useRef(onZoom)
  onZoomRef.current = onZoom
  const commit = useCallback(() => {
    if (settle.current) clearTimeout(settle.current)
    settle.current = null
    const pct = percent(viewRef.current.z)
    if (pct !== committed.current) {
      committed.current = pct
      onZoomRef.current(pct / 100)
    }
  }, [])
  useEffect(() => () => commit(), [commit])
  const apply = useCallback(
    (v: View, gesture = false) => {
      setView(v)
      viewRef.current = v
      if (!gesture) return commit()
      if (settle.current) clearTimeout(settle.current)
      settle.current = setTimeout(commit, SETTLE_MS)
    },
    [commit],
  )

  // A zoom remembered elsewhere (another board of the same pipeline, the restore) is followed.
  useEffect(() => {
    if (settle.current) return
    committed.current = percent(clampZoom(zoom))
    if (committed.current !== percent(viewRef.current.z)) setView((v) => ({ ...v, z: clampZoom(zoom) }))
  }, [zoom])

  useEffect(() => {
    onView?.()
  }, [view, onView])

  const centre = () => {
    const r = box.current?.getBoundingClientRect()
    return { px: (r?.width ?? 0) / 2, py: (r?.height ?? 0) / 2 }
  }
  const step = useCallback(
    (to: (z: number) => number) => {
      const { px, py } = centre()
      apply(zoomAround(viewRef.current, to(viewRef.current.z), px, py))
    },
    [apply],
  )
  const fit = useCallback(() => {
    const el = box.current
    apply(fitView(width, height, el?.clientWidth ?? 0, el?.clientHeight ?? 0))
  }, [apply, width, height])

  // The wheel needs a non-passive listener to keep the page from scrolling while it zooms.
  useLayoutEffect(() => {
    const el = box.current
    if (!el) return
    const onWheel = (e: WheelEvent) => {
      e.preventDefault()
      const r = el.getBoundingClientRect()
      const v = viewRef.current
      // Pinch arrives as a wheel with ctrlKey and small deltas: the same formula, faster.
      const k = Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0015))
      apply(zoomAround(v, v.z * k, e.clientX - r.left, e.clientY - r.top), true)
    }
    // WebKit (the macOS WebView) reports a trackpad pinch as gesturestart / gesturechange with a
    // cumulative `scale`, not as a ctrl+wheel: zoom from the view the gesture started on.
    let base: View | null = null
    const onGestureStart = (e: Event) => {
      e.preventDefault()
      base = viewRef.current
    }
    const onGestureChange = (e: Event) => {
      e.preventDefault()
      const g = e as Event & { scale?: number; clientX?: number; clientY?: number }
      if (!base || !g.scale) return
      const r = el.getBoundingClientRect()
      const px = g.clientX !== undefined ? g.clientX - r.left : r.width / 2
      const py = g.clientY !== undefined ? g.clientY - r.top : r.height / 2
      apply(zoomAround(base, base.z * g.scale, px, py), true)
    }
    const onGestureEnd = (e: Event) => {
      e.preventDefault()
      base = null
    }
    el.addEventListener('wheel', onWheel, { passive: false })
    el.addEventListener('gesturestart', onGestureStart)
    el.addEventListener('gesturechange', onGestureChange)
    el.addEventListener('gestureend', onGestureEnd)
    return () => {
      el.removeEventListener('wheel', onWheel)
      el.removeEventListener('gesturestart', onGestureStart)
      el.removeEventListener('gesturechange', onGestureChange)
      el.removeEventListener('gestureend', onGestureEnd)
    }
  }, [apply])

  useEffect(() => {
    if (!dragging) return
    const move = (e: MouseEvent) => {
      const d = drag.current
      if (!d) return
      setView((v) => ({ ...v, x: d.vx + e.clientX - d.x, y: d.vy + e.clientY - d.y }))
    }
    const up = () => {
      drag.current = null
      setDragging(false)
    }
    window.addEventListener('mousemove', move)
    window.addEventListener('mouseup', up)
    return () => {
      window.removeEventListener('mousemove', move)
      window.removeEventListener('mouseup', up)
    }
  }, [dragging])

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (!anyModKey(e) || e.altKey) return
    const k = e.key
    if (k === '+' || k === '=') step(zoomIn)
    else if (k === '-' || k === '_') step(zoomOut)
    else if (k === '0') {
      const { px, py } = centre()
      apply(zoomAround(viewRef.current, 1, px, py))
    } else return
    // The board's own shortcut: nothing else in the app reacts to it.
    e.preventDefault()
    e.stopPropagation()
  }

  const pct = percent(view.z)
  const vh = Math.min(600, Math.max(260, height))
  return (
    <div className="relative">
      <div
        ref={box}
        data-testid={testId}
        data-zoom={pct}
        tabIndex={0}
        role="group"
        aria-label={L.board}
        aria-roledescription="zoomable board"
        aria-describedby={`${testId}-hint`}
        onKeyDown={onKeyDown}
        onMouseDown={(e) => {
          if (e.button !== 0 || (e.target as HTMLElement).closest('button, a, input, [role=dialog]')) return
          drag.current = { x: e.clientX, y: e.clientY, vx: viewRef.current.x, vy: viewRef.current.y }
          setDragging(true)
          e.preventDefault()
          box.current?.focus({ preventScroll: true })
        }}
        className={`relative overflow-hidden rounded-3xl border border-line bg-panel outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${dragging ? 'cursor-grabbing' : 'cursor-grab'}`}
        style={{ height: vh, backgroundImage: 'radial-gradient(color-mix(in oklab, var(--muted) 30%, transparent) 1px, transparent 1px)', backgroundSize: `${16 * view.z}px ${16 * view.z}px`, backgroundPosition: `${view.x}px ${view.y}px` }}
      >
        <div data-testid={`${testId}-layer`} className="absolute top-0 left-0 origin-top-left" style={{ width, height, transform: `translate(${view.x}px, ${view.y}px) scale(${view.z})` }}>
          {children}
        </div>
      </div>
      <div role="group" aria-label={L.boardControls} className="absolute right-2 bottom-2 z-30 flex items-center gap-0.5 rounded-full border border-line bg-panel/95 p-0.5 shadow-sm">
        <button type="button" aria-label={L.zoomOut} title={`${L.zoomOut} (${shortcutText('⌘−')})`} disabled={view.z <= ZOOM_MIN + 1e-6} onClick={() => step(zoomOut)} className={btn}>
          <Minus className="size-3.5" aria-hidden />
        </button>
        <button type="button" data-testid={`${testId}-percent`} aria-label={L.zoomReset} title={`${L.zoomReset} (${shortcutText('⌘0')})`} onClick={() => step(() => 1)} className={`${btn} w-12 tabular-nums`}>
          {T.zoomPercent(pct)}
        </button>
        <button type="button" aria-label={L.zoomIn} title={`${L.zoomIn} (${shortcutText('⌘+')})`} disabled={view.z >= ZOOM_MAX - 1e-6} onClick={() => step(zoomIn)} className={btn}>
          <Plus className="size-3.5" aria-hidden />
        </button>
        <button type="button" onClick={fit} title={L.fit} className={`${btn} gap-1 px-2`}>
          <Maximize2 className="size-3" aria-hidden /> {L.fit}
        </button>
      </div>
      <p id={`${testId}-hint`} className="sr-only">
        {P.boardZoomHint}
      </p>
    </div>
  )
}
