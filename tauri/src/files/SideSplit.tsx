// La chat con un file affiancato (o da sola, `right` nullo: stesso contenitore): due colonne e un
// separatore che si trascina (o si sposta con ← →, Home/Fine). La larghezza del file è una frazione
// condivisa fra i progetti (25–70%).

import { useRef, type ReactNode } from 'react'
import { useFiles } from '../state/files'

export function SideSplit({ left, right }: { left: ReactNode; right: ReactNode | null }) {
  const width = useFiles((s) => s.sideWidth)
  const setWidth = useFiles((s) => s.setSideWidth)
  const box = useRef<HTMLDivElement>(null)

  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    const el = box.current
    if (!el) return
    e.preventDefault()
    const target = e.currentTarget
    target.setPointerCapture?.(e.pointerId)
    const rect = el.getBoundingClientRect()
    const move = (ev: PointerEvent) => {
      if (rect.width > 0) setWidth((rect.right - ev.clientX) / rect.width)
    }
    const up = () => {
      target.removeEventListener('pointermove', move)
      target.removeEventListener('pointerup', up)
      target.removeEventListener('pointercancel', up)
      document.body.style.cursor = ''
    }
    document.body.style.cursor = 'col-resize'
    target.addEventListener('pointermove', move)
    target.addEventListener('pointerup', up)
    target.addEventListener('pointercancel', up)
  }

  const onKeyDown = (e: React.KeyboardEvent) => {
    const step = e.shiftKey ? 0.1 : 0.03
    if (e.key === 'ArrowLeft') setWidth(width + step)
    else if (e.key === 'ArrowRight') setWidth(width - step)
    else if (e.key === 'Home') setWidth(0.7)
    else if (e.key === 'End') setWidth(0.25)
    else return
    e.preventDefault()
  }

  const pct = Math.round(width * 100)
  return (
    <div ref={box} className="flex h-full min-h-0" data-testid={right ? 'side-split' : undefined}>
      <div className="min-w-0 flex-1">{left}</div>
      {right && (
        <>
          <div
            role="separator"
            aria-orientation="vertical"
            aria-label="Larghezza del file accanto alla chat"
            aria-valuemin={25}
            aria-valuemax={70}
            aria-valuenow={pct}
            tabIndex={0}
            onPointerDown={onPointerDown}
            onKeyDown={onKeyDown}
            className="group relative w-px shrink-0 cursor-col-resize bg-line outline-none"
          >
            <span className="absolute inset-y-0 -left-1.5 -right-1.5 transition-colors duration-150 group-hover:bg-[color-mix(in_oklab,var(--accent)_18%,transparent)] group-focus-visible:bg-[color-mix(in_oklab,var(--accent)_30%,transparent)]" />
          </div>
          <div className="side-enter min-w-0 shrink-0 bg-bg" style={{ width: `${pct}%` }}>
            {right}
          </div>
        </>
      )}
    </div>
  )
}
