// T23b: the small toast, bottom right, one at a time, gone after `TOAST_MS`. Its buttons are in the
// tab order (keyboard reachable); Escape on it closes it. Today only Cortex's actions use it.

import { X } from 'lucide-react'
import type { KeyboardEvent, ReactNode } from 'react'
import { useApp } from '../state/store'
import { canUndo, useCortex } from '../state/cortex'
import type { CortexAction } from '../ipc/types'
import { L } from '../ui/labels'

/** «Pinned kpi-acqua in Water.» → «Pinned kpi-acqua» (the area is where you are, or in the transcript). */
export function toastText(a: CortexAction, areaName?: string): string {
  let t = a.text.replace(/\.$/, '')
  if (areaName && t.endsWith(` in ${areaName}`)) t = t.slice(0, -` in ${areaName}`.length)
  return t
}

export function Toast({ children, action, onAction, onClose }: { children: ReactNode; action?: string; onAction?(): void; onClose(): void }) {
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.stopPropagation()
      onClose()
    }
  }
  return (
    <div
      role="status"
      aria-live="polite"
      aria-label={L.notification}
      data-testid="toast"
      onKeyDown={onKeyDown}
      className="fixed right-4 bottom-4 z-50 flex max-w-[min(420px,calc(100vw-2rem))] items-center gap-2 rounded-xl border border-line bg-panel py-1.5 pr-1.5 pl-3.5 text-[13px] shadow-lg"
    >
      <span className="min-w-0 flex-1">{children}</span>
      {action && onAction && (
        <button type="button" onClick={onAction} className="rounded-full px-2.5 py-0.5 font-medium text-accent hover:bg-hover focus-visible:outline-2">
          {action}
        </button>
      )}
      <button type="button" onClick={onClose} aria-label={L.dismiss} className="grid size-6 place-items-center rounded-full text-muted hover:bg-hover hover:text-fg">
        <X className="size-3.5" aria-hidden />
      </button>
    </div>
  )
}

/** Cortex's last action, with Undo. */
export function CortexToast() {
  const id = useCortex((s) => s.toast)
  const a = useCortex((s) => (id ? s.actions[id] : undefined))
  const undoable = useCortex((s) => !!a && canUndo(a, s.previous))
  const area = useApp((s) => (a?.projectId ? s.boot?.projects.projects.find((p) => p.id === a.projectId)?.name : undefined))
  if (!a) return null
  const close = () => useCortex.getState().dismissToast()
  return (
    <Toast
      action={undoable ? L.undo : undefined}
      onAction={() => {
        close()
        void useCortex.getState().undo(a.id)
      }}
      onClose={close}
    >
      {toastText(a, area)}
    </Toast>
  )
}
