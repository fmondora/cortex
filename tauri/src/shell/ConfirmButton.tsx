// Pulsante con conferma in linea (niente finestre di sistema): il primo clic chiede, il secondo fa.

import { useState, type ReactNode } from 'react'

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
          Annulla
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
