// The composer: grows with the text up to ~40% of the height, Return sends, ⇧Return adds a line,
// during IME composition Return confirms the word and does not send. Stop always active in a turn.
// «@» at the start of a word opens the project files (⌘P fuzzy search): the chosen file enters the
// message as a relative path between backticks (the Swift app has no @file).
// T23b: with `cortex`, a leading «@cortex » becomes a «Cortex» chip at the left of the field (the
// draft keeps the text as typed); Backspace at the start of the field, or a click on the chip, removes it.

import { useLayoutEffect, useRef, useState, type KeyboardEvent, type MutableRefObject } from 'react'
import { ArrowUp, AtSign, Square } from 'lucide-react'
import type { Hit } from '../ipc/types'
import { L, P } from '../ui/labels'
import { FileIcon } from '../files/FileTree'
import { HitLabel, useFileSearch } from '../files/QuickOpen'

/** Maximum height: 40% of the window. */
export const MAX_HEIGHT_RATIO = 0.4
const MENTION_LIMIT = 8

/** T23b: the leading `@cortex` and the blanks after it, once a blank follows (then the chip shows). */
export function cortexChip(text: string): string | null {
  const m = /^\s*@cortex[,:;]*\s+/i.exec(text)
  return m ? m[0] : null
}

/** A file reference as it goes into the message. */
export const fileReference = (path: string) => `\`${path}\``

/** `@word` right before the cursor: where it starts and what is searched. */
export function mentionAt(text: string, caret: number): { start: number; q: string } | null {
  const m = /(^|\s)@([^\s@`]*)$/.exec(text.slice(0, caret))
  return m ? { start: caret - m[2].length - 1, q: m[2] } : null
}

function MentionMenu({ projectId, q, sel, setSel, resultsRef, onPick }: { projectId: string; q: string; sel: number; setSel(i: number): void; resultsRef: MutableRefObject<Hit[]>; onPick(h: Hit): void }) {
  const { results } = useFileSearch(projectId, q, MENTION_LIMIT)
  resultsRef.current = results
  if (results.length === 0) return null
  return (
    <div className="palette-enter absolute bottom-full left-3 mb-2 w-[min(460px,calc(100%-1.5rem))] rounded-2xl border border-line bg-panel p-1.5 shadow-lg" data-testid="mention-menu">
      <p className="flex items-center gap-1.5 px-3 pt-1 pb-1.5 text-[12px] text-muted">
        <AtSign className="size-3" aria-hidden /> Mention a file · Return or Tab picks, Esc closes
      </p>
      <ul id="mention-list" role="listbox" aria-label="Files to mention">
        {results.map((h, i) => (
          <li
            key={h.path}
            id={`mention-${i}`}
            role="option"
            aria-selected={i === sel}
            onMouseDown={(e) => {
              e.preventDefault()
              onPick(h)
            }}
            onMouseMove={() => i !== sel && setSel(i)}
            className={`flex cursor-default items-center gap-2.5 rounded-xl px-3 py-1.5 ${i === sel ? 'bg-active' : ''}`}
          >
            <FileIcon node={h} className="size-3.5" />
            <HitLabel hit={h} />
          </li>
        ))}
      </ul>
    </div>
  )
}

export function Composer({
  value,
  onChange,
  onSend,
  onStop,
  running,
  disabled,
  disabledReason,
  projectId,
  placeholder,
  cortex,
}: {
  value: string
  onChange(text: string): void
  onSend(text: string): void
  onStop(): void
  running: boolean
  disabled: boolean
  disabledReason?: string
  /** The project whose files can be mentioned with «@» (without it, no menu). */
  projectId?: string
  /** T21d: the field's invitation (Ask: «Ask about this area…»); default «Write to Claude…». */
  placeholder?: string
  /** T23b: `@cortex` routes the message to Cortex here (area and bot chats, not Ask). */
  cortex?: boolean
}) {
  const ref = useRef<HTMLTextAreaElement>(null)
  const composing = useRef(false)
  const [mention, setMention] = useState<{ start: number; q: string } | null>(null)
  const [sel, setSel] = useState(0)
  const results = useRef<Hit[]>([])

  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    el.style.height = 'auto'
    const max = Math.round(window.innerHeight * MAX_HEIGHT_RATIO)
    const h = Math.min(el.scrollHeight, max)
    el.style.height = `${h}px`
    el.style.overflowY = el.scrollHeight > max ? 'auto' : 'hidden'
  }, [value])

  // The chip stands for the prefix: the field shows and edits only what follows it.
  const chip = cortex ? cortexChip(value) : null
  const shown = chip ? value.slice(chip.length) : value
  const change = (t: string) => onChange(chip ? chip + t : t)
  const dropChip = () => {
    onChange(shown)
    requestAnimationFrame(() => ref.current?.focus())
  }

  const canSend = !disabled && !running && shown.trim().length > 0

  const detect = (el: HTMLTextAreaElement) => {
    if (!projectId) return
    const next = el.selectionStart === el.selectionEnd ? mentionAt(el.value, el.selectionStart) : null
    setMention((cur) => (cur?.start === next?.start && cur?.q === next?.q ? cur : next))
    if (next?.q !== mention?.q) setSel(0)
  }

  const pick = (h: Hit) => {
    const el = ref.current
    if (!el || !mention) return
    const ins = `${fileReference(h.path)} `
    const caret = el.selectionStart
    const next = shown.slice(0, mention.start) + ins + shown.slice(caret)
    const pos = mention.start + ins.length
    setMention(null)
    results.current = []
    change(next)
    requestAnimationFrame(() => {
      el.focus()
      el.setSelectionRange(pos, pos)
    })
  }

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    const list = mention ? results.current : []
    if (list.length > 0) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault()
        const d = e.key === 'ArrowDown' ? 1 : -1
        setSel((i) => (i + d + list.length) % list.length)
        return
      }
      if ((e.key === 'Enter' && !e.shiftKey) || e.key === 'Tab') {
        if (!(composing.current || e.nativeEvent.isComposing || e.keyCode === 229)) {
          e.preventDefault()
          pick(list[Math.min(sel, list.length - 1)])
          return
        }
      }
      if (e.key === 'Escape') {
        e.preventDefault()
        setMention(null)
        return
      }
    }
    if (chip && e.key === 'Backspace' && e.currentTarget.selectionStart === 0 && e.currentTarget.selectionEnd === 0) {
      e.preventDefault()
      dropChip()
      return
    }
    if (e.key !== 'Enter' || e.shiftKey || e.altKey) return
    // IME: Enter ends the composition (keyCode 229 on WebKit), it does not send.
    if (composing.current || e.nativeEvent.isComposing || e.keyCode === 229) return
    e.preventDefault()
    if (canSend) onSend(value)
  }

  return (
    <div className="mx-auto w-full max-w-[var(--read)] px-6 pb-3">
      <div className="relative flex items-end gap-2 rounded-2xl border border-line bg-panel px-3 py-2 shadow-sm focus-within:border-fg/30">
        {mention && projectId && <MentionMenu projectId={projectId} q={mention.q} sel={sel} setSel={setSel} resultsRef={results} onPick={pick} />}
        {chip && (
          <button
            type="button"
            data-testid="cortex-chip"
            onClick={dropChip}
            title={P.cortexMention}
            aria-label={L.removeCortex}
            className="mb-1 shrink-0 rounded-full bg-accent px-2 py-0.5 text-[12px] font-medium text-on-accent hover:opacity-85"
          >
            {L.cortex}
          </button>
        )}
        <textarea
          ref={ref}
          rows={1}
          value={shown}
          aria-label="Message"
          aria-autocomplete={projectId ? 'list' : undefined}
          aria-controls={mention ? 'mention-list' : undefined}
          aria-activedescendant={mention && results.current[sel] ? `mention-${sel}` : undefined}
          placeholder={disabled ? (disabledReason ?? 'Sending not available') : (placeholder ?? (projectId ? 'Write to Claude… (@ mentions a file)' : 'Write to Claude…'))}
          disabled={disabled}
          onChange={(e) => {
            change(e.target.value)
            detect(e.target)
          }}
          onSelect={(e) => detect(e.currentTarget)}
          onBlur={() => setMention(null)}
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
            title="Send (Return)"
            aria-label="Send"
            className="grid size-8 shrink-0 place-items-center rounded-full bg-accent text-on-accent transition-opacity hover:opacity-90 disabled:opacity-35"
          >
            <ArrowUp className="size-4" aria-hidden />
          </button>
        )}
      </div>
    </div>
  )
}
