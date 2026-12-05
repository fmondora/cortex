// Il compositore: cresce col testo fino a ~40% dell'altezza, Invio invia, ⇧Invio va a capo,
// durante la composizione IME Invio conferma la parola e non invia. Stop sempre attivo nel turno.

import { useLayoutEffect, useRef, type KeyboardEvent } from 'react'
import { ArrowUp, Square } from 'lucide-react'

/** Altezza massima: 40% della finestra. */
export const MAX_HEIGHT_RATIO = 0.4

export function Composer({
  value,
  onChange,
  onSend,
  onStop,
  running,
  disabled,
  disabledReason,
}: {
  value: string
  onChange(text: string): void
  onSend(text: string): void
  onStop(): void
  running: boolean
  disabled: boolean
  disabledReason?: string
}) {
  const ref = useRef<HTMLTextAreaElement>(null)
  const composing = useRef(false)

  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    el.style.height = 'auto'
    const max = Math.round(window.innerHeight * MAX_HEIGHT_RATIO)
    const h = Math.min(el.scrollHeight, max)
    el.style.height = `${h}px`
    el.style.overflowY = el.scrollHeight > max ? 'auto' : 'hidden'
  }, [value])

  const canSend = !disabled && !running && value.trim().length > 0

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key !== 'Enter' || e.shiftKey || e.altKey) return
    // IME: Invio chiude la composizione (keyCode 229 su WebKit), non invia.
    if (composing.current || e.nativeEvent.isComposing || e.keyCode === 229) return
    e.preventDefault()
    if (canSend) onSend(value)
  }

  return (
    <div className="mx-auto w-full max-w-[var(--read)] px-6 pb-3">
      <div className="flex items-end gap-2 rounded-2xl border border-line bg-panel px-3 py-2 shadow-sm focus-within:border-fg/30">
        <textarea
          ref={ref}
          rows={1}
          value={value}
          aria-label="Messaggio"
          placeholder={disabled ? (disabledReason ?? 'Invio non disponibile') : 'Scrivi a Claude…'}
          disabled={disabled}
          onChange={(e) => onChange(e.target.value)}
          onKeyDown={onKeyDown}
          onCompositionStart={() => (composing.current = true)}
          onCompositionEnd={() => (composing.current = false)}
          className="max-h-[40vh] min-h-[24px] flex-1 resize-none bg-transparent py-1 text-[14.5px] leading-6 outline-none placeholder:text-muted disabled:cursor-not-allowed"
        />
        {running ? (
          <button type="button" onClick={onStop} title="Stop" aria-label="Stop" className="grid size-8 shrink-0 place-items-center rounded-full bg-fg text-bg transition-opacity hover:opacity-85">
            <Square className="size-3.5" fill="currentColor" aria-hidden />
          </button>
        ) : (
          <button
            type="button"
            onClick={() => canSend && onSend(value)}
            disabled={!canSend}
            title="Invia (Invio)"
            aria-label="Invia"
            className="grid size-8 shrink-0 place-items-center rounded-full bg-accent text-on-accent transition-opacity hover:opacity-90 disabled:opacity-35"
          >
            <ArrowUp className="size-4" aria-hidden />
          </button>
        )}
      </div>
    </div>
  )
}
