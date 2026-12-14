// The composer: grows with the text up to ~40% of the height, Return sends, ⇧Return adds a line,
// during IME composition Return confirms the word and does not send. Stop always active in a turn.
// «@» at the start of a word opens the project files (⌘P fuzzy search): the chosen file enters the
// message as a relative path between backticks (the Swift app has no @file).
// T23b: with `cortex`, a leading «@cortex » becomes a «Cortex» chip at the left of the field (the
// draft keeps the text as typed); Backspace at the start of the field, or a click on the chip, removes it.
// T22f: with `attach`, 📎 picks files and ⌘V pastes a screenshot; the pending files show as chips above
// the field (× removes one) until Send. Where the turn cannot read them the controls are off, with why.
// T32a: ⌘V of files (copied in the Finder) asks Rust, which reads the pasteboard's file URLs itself: one chip
// per file, the Finder's icon image and names ignored (file URLs win).

import { useLayoutEffect, useRef, useState, type ClipboardEvent, type KeyboardEvent, type MutableRefObject } from 'react'
import { ArrowUp, AtSign, File as FileGlyph, FileText, Image as ImageGlyph, Paperclip, Square, X } from 'lucide-react'
import type { Attachment, Hit } from '../ipc/types'
import { isImage, isTextLike, pastedNames, sizeLabel } from './attachments'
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

/** T22f: what the composer needs for attachments (the chat pane owns them). */
export type ComposerAttach = {
  pending: Attachment[]
  /** Why 📎, drop and paste are off here; `null` = on. */
  disabledReason: string | null
  error: string | null
  onPick(): void
  /** T32a: a paste with files or images: Rust reads the pasteboard's files and copies them. `false`: no file on
   *  the pasteboard (then the image bytes go through `onPasteImage`, as before). T32b: `names`, the file names
   *  the paste event shows; Rust takes only pasteboard files named there. */
  onPasteFiles(names: string[]): Promise<boolean>
  /** A pasted image's bytes. */
  onPasteImage(blob: Blob): void
  /** A paste that cannot become an attachment (`message`: why). */
  onPasteRefused(message: string): void
  onRemove(path: string): void
}

export function AttachmentGlyph({ a, className = 'size-3.5' }: { a: Pick<Attachment, 'mime'>; className?: string }) {
  if (isImage(a)) return <ImageGlyph className={className} aria-hidden />
  if (isTextLike(a)) return <FileText className={className} aria-hidden />
  return <FileGlyph className={className} aria-hidden />
}

function PendingChips({ attach }: { attach: ComposerAttach }) {
  if (attach.pending.length === 0) return null
  return (
    <ul className="mb-1.5 flex flex-wrap gap-1.5" aria-label={L.attachedFiles} data-testid="pending-attachments">
      {attach.pending.map((a) => (
        <li key={a.path} data-testid="attachment-chip" data-path={a.path} className="flex max-w-[260px] items-center gap-1.5 rounded-full border border-line bg-bubble py-0.5 pr-1 pl-2.5 text-[12.5px]">
          <AttachmentGlyph a={a} />
          <span className="min-w-0 truncate" title={a.name}>
            {a.name}
          </span>
          <span className="shrink-0 text-muted">{sizeLabel(a.size)}</span>
          <button type="button" onClick={() => attach.onRemove(a.path)} aria-label={L.removeAttachment} title={L.removeAttachment} className="grid size-5 shrink-0 place-items-center rounded-full text-muted hover:bg-hover hover:text-fg">
            <X className="size-3" aria-hidden />
          </button>
        </li>
      ))}
    </ul>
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
  attach,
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
  /** T22f: attachments (area and bot chats; Ask shows the control off). */
  attach?: ComposerAttach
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

  const files = attach?.pending.length ?? 0
  const canSend = !disabled && !running && (shown.trim().length > 0 || files > 0)

  // T32a: ⌘V, decided now from the clipboard's types. Text only: the default paste (unchanged). Files or an
  // image: Rust reads the pasteboard's file URLs (one chip per file); none there → the image bytes, as in T22f
  // (taken now: the event's data is gone later); neither → «Drag the file instead». T32b: image bytes without
  // «Files» (a screenshot) go straight to the T22f path, with no native read; Rust gets the names the event
  // shows and attaches only pasteboard files with one of them.
  const onPaste = (e: ClipboardEvent<HTMLTextAreaElement>) => {
    if (!attach) return
    const dt = e.clipboardData
    const types = Array.from(dt?.types ?? [])
    const list = Array.from(dt?.files ?? [])
    const images = list.filter((f) => f.type.startsWith('image/') && f.size > 0)
    const fileish = list.length > 0 || types.includes('Files') || types.some((t) => t.startsWith('image/'))
    if (!fileish) return
    e.preventDefault()
    if (attach.disabledReason) return attach.onPasteRefused(attach.disabledReason)
    if (!types.includes('Files') && images.length > 0) {
      for (const f of images) attach.onPasteImage(f)
      return
    }
    const text = (t: string) => (types.includes(t) ? (dt?.getData(t) ?? '') : '')
    const names = pastedNames(list, text('text/plain'), text('text/uri-list'))
    void attach.onPasteFiles(names).then((found) => {
      if (found) return
      if (images.length === 0) return attach.onPasteRefused(P.dragInstead)
      for (const f of images) attach.onPasteImage(f)
    })
  }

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
      {attach?.error && (
        <p role="alert" data-testid="attach-error" className="mb-1 px-1 text-[12.5px] text-fg">
          {attach.error}
        </p>
      )}
      <div className="relative rounded-2xl border border-line bg-panel px-3 py-2 shadow-sm focus-within:border-fg/30">
      {attach && <PendingChips attach={attach} />}
      <div className="relative flex items-end gap-2">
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
          onPaste={onPaste}
          onCompositionStart={() => (composing.current = true)}
          onCompositionEnd={() => (composing.current = false)}
          className="max-h-[40vh] min-h-[24px] flex-1 resize-none bg-transparent py-1 text-[14.5px] leading-6 outline-none placeholder:text-muted disabled:cursor-not-allowed"
        />
        {attach && (
          <span className="shrink-0" title={attach.disabledReason ?? (disabled ? disabledReason : P.attachHint)} data-testid="attach-control">
          <button
            type="button"
            data-testid="attach-button"
            onClick={attach.onPick}
            disabled={!!attach.disabledReason || disabled || files >= 10}
            aria-label={L.attachFiles}
            title={attach.disabledReason ?? (disabled ? disabledReason : P.attachHint)}
            className="grid size-8 shrink-0 place-items-center rounded-full text-muted transition-colors hover:bg-hover hover:text-fg disabled:opacity-35 disabled:hover:bg-transparent"
          >
            <Paperclip className="size-4" aria-hidden />
          </button>
          </span>
        )}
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
    </div>
  )
}
