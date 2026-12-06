// Button with inline confirmation (no system dialogs): the first click asks, the second one acts.

import { useState, type ReactNode } from 'react'
import { L } from '../ui/labels'

export function ConfirmButton({
  label,
  question,
  confirmLabel,
  onConfirm,
  disabled,
  className,
  danger,
  needsConfirm = true,
}: {
  label: ReactNode
  question: string
  confirmLabel: string
  onConfirm(): void
  disabled?: boolean
  className?: string
  danger?: boolean
  needsConfirm?: boolean
}) {
  const [asking, setAsking] = useState(false)
  if (asking) {
    return (
      <span role="group" aria-label={question} className="inline-flex items-center gap-2 text-[12.5px]">
        <span className="text-muted">{question}</span>
        <button
          type="button"
          onClick={() => {
            setAsking(false)
            onConfirm()
          }}
          className={`rounded-full px-3 py-1 ${danger ? 'bg-[var(--del-fg)] text-bg' : 'bg-fg text-bg'} hover:opacity-85`}
        >
          {confirmLabel}
        </button>
        <button type="button" onClick={() => setAsking(false)} className="rounded-full border border-line px-3 py-1 hover:bg-hover">
          {L.cancel}
        </button>
      </span>
    )
  }
  return (
    <button type="button" disabled={disabled} onClick={() => (needsConfirm ? setAsking(true) : onConfirm())} className={className}>
      {label}
    </button>
  )
}
