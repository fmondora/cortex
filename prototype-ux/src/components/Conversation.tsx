import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { ArrowDown, ArrowUp, AtSign, ChevronRight, FileText, FolderSearch, PencilLine, Square, Wrench } from 'lucide-react'
import type { Message, Reply, SoulCard, ToolCall } from '../data'
import { rank, type FileEntry, type Ranked } from '../files'
import { uid, useStore } from '../store'
import { FileIcon } from './ui'
import { Markdown } from './Markdown'

const THINK_MS = 450
const CHARS_PER_MS = 0.11 // ~110 caratteri al secondo
const FOLLOW_THRESHOLD = 4

type Stream = { id: string; full: string; shown: number; tools?: ToolCall[]; card?: SoulCard }

interface Props {
  convKey: string
  replies: Reply[]
  intro?: ReactNode
  footer?: ReactNode
  emptyTitle?: string
  emptyHint?: string
  placeholder?: string
  onUserMessage?(text: string, isFirst: boolean): void
  /** File menzionabili con «@» nel compositore (finto: nessun backend). */
  mentions?: FileEntry[]
  /** Clic su un chip @file in un messaggio. */
  onOpenMention?(path: string): void
  /** Una risposta su misura per questo messaggio (es. «d'ora in poi …»); null: quella di repertorio. */
  respond?(text: string): Reply | null
  /** La scheda allegata a una risposta, mostrata quando la risposta è completa. */
  renderCard?(m: Message): ReactNode
}

export function Conversation({
  convKey,
  replies,
  intro,
  footer,
  emptyTitle,
  emptyHint,
  placeholder,
  onUserMessage,
  mentions,
  onOpenMention,
  respond,
  renderCard,
}: Props) {
  const { messages, appendMessage } = useStore()
  const list = messages[convKey] ?? []
  const known = useMemo(() => new Set(mentions?.map((m) => m.path)), [mentions])

  const [stream, setStream] = useState<Stream | null>(null)
  const streamRef = useRef(stream)
  streamRef.current = stream
  const keyRef = useRef(convKey)
  keyRef.current = convKey

  const scrollRef = useRef<HTMLDivElement>(null)
  const atBottomRef = useRef(true)
  const [showJump, setShowJump] = useState(false)

  const commit = useCallback(
    (text?: string) => {
      const s = streamRef.current
      if (!s) return
      streamRef.current = null
      // Fermata a metà, la risposta perde la scheda: la proposta non era finita.
      appendMessage(keyRef.current, { id: s.id, role: 'assistant', text: text ?? s.full, tools: s.tools, card: text === undefined ? s.card : undefined })
      setStream(null)
    },
    [appendMessage],
  )

  // Simulazione dello streaming: un frame alla volta, si aggiorna solo l'ultimo blocco.
  useEffect(() => {
    if (!stream) return
    const start = performance.now() + THINK_MS
    let raf = 0
    const tick = (now: number) => {
      const s = streamRef.current
      if (!s) return
      const elapsed = now - start
      if (elapsed > 0) {
        let n = Math.min(s.full.length, Math.floor(elapsed * CHARS_PER_MS))
        while (n < s.full.length && !/\s/.test(s.full[n])) n++ // a fine token
        if (n >= s.full.length) return commit()
        if (n !== s.shown) setStream((p) => (p ? { ...p, shown: n } : p))
      }
      raf = requestAnimationFrame(tick)
    }
    raf = requestAnimationFrame(tick)
    return () => cancelAnimationFrame(raf)
  }, [stream?.id, commit])

  // Se si lascia la vista a metà risposta, la risposta si completa da sola.
  useEffect(() => () => commit(), [commit])

  const onScroll = () => {
    const el = scrollRef.current
    if (!el) return
    const atB = el.scrollHeight - el.scrollTop - el.clientHeight < FOLLOW_THRESHOLD
    atBottomRef.current = atB
    setShowJump(!atB)
  }

  // Segue il fondo solo se l'utente era già in fondo.
  useLayoutEffect(() => {
    const el = scrollRef.current
    if (el && atBottomRef.current) el.scrollTop = el.scrollHeight
  }, [list.length, stream?.shown, stream?.id])

  const toBottom = () => {
    const el = scrollRef.current
    if (!el) return
    atBottomRef.current = true
    setShowJump(false)
    el.scrollTo({ top: el.scrollHeight, behavior: stream ? 'auto' : 'smooth' })
  }

  const send = (text: string) => {
    const isFirst = list.length === 0
    appendMessage(convKey, { id: uid('u'), role: 'user', text })
    onUserMessage?.(text, isFirst)
    atBottomRef.current = true
    const userCount = list.filter((m) => m.role === 'user').length
    const r = respond?.(text) ?? replies[userCount % replies.length]
    setStream({ id: uid('a'), full: r.text, shown: 0, tools: r.tools, card: r.card })
  }

  const stop = () => {
    const s = streamRef.current
    if (s) commit(s.full.slice(0, s.shown).trimEnd() || '…')
  }

  const composer = (
    <Composer onSend={send} onStop={stop} busy={!!stream} placeholder={placeholder ?? 'Scrivi un messaggio…'} mentions={mentions} />
  )

  if (list.length === 0 && !stream) {
    return (
      <div className="flex h-full flex-col items-center justify-center overflow-y-auto px-8 pb-[12vh]">
        <div className="w-full max-w-[var(--read)]">
          {intro}
          <h2 className="text-center text-[28px] font-semibold tracking-tight">{emptyTitle ?? 'Di cosa parliamo?'}</h2>
          <p className="mt-3 text-center leading-7 text-muted">
            {emptyHint ?? 'Scrivi qui sotto. Invio invia, ⇧Invio va a capo. Le risposte sono finte.'}
          </p>
          <div className="mt-10">{composer}</div>
          {footer && <div className="mt-3">{footer}</div>}
        </div>
      </div>
    )
  }

  const items: { m: Message; streaming?: boolean; thinking?: boolean }[] = list.map((m) => ({ m }))
  if (stream)
    items.push({
      m: { id: stream.id, role: 'assistant', text: stream.full.slice(0, stream.shown), tools: stream.tools },
      streaming: true,
      thinking: stream.shown === 0,
    })

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div
        ref={scrollRef}
        onScroll={onScroll}
        onWheel={(e) => {
          // Salire con la rotella smette subito di seguire lo streaming.
          const el = e.currentTarget
          if (e.deltaY < 0 && el.scrollHeight > el.clientHeight) {
            atBottomRef.current = false
            setShowJump(true)
          }
        }}
        className="min-h-0 flex-1 overflow-y-auto [overflow-anchor:none]">
        <div className="mx-auto w-full max-w-[var(--read)] px-8 pt-8 pb-12">
          {intro}
          <ol className="space-y-9" aria-label="Messaggi">
            {items.map(({ m, streaming, thinking }) => (
              <MessageItem
                key={m.id}
                m={m}
                streaming={streaming}
                thinking={thinking}
                known={known}
                onMention={onOpenMention}
                card={!streaming && m.card ? renderCard?.(m) : null}
              />
            ))}
          </ol>
          <div role="status" className="sr-only">
            {stream ? 'Risposta in arrivo' : ''}
          </div>
        </div>
      </div>
      <div className="relative shrink-0 px-8 pb-4">
        <button
          type="button"
          onClick={toBottom}
          tabIndex={showJump ? 0 : -1}
          aria-hidden={!showJump}
          className={`absolute -top-12 left-1/2 flex -translate-x-1/2 items-center gap-1.5 rounded-full border border-line bg-panel px-3.5 py-1.5 text-[13px] text-muted shadow-sm transition-[opacity,transform] duration-200 hover:text-fg ${
            showJump ? 'opacity-100' : 'pointer-events-none translate-y-1 opacity-0'
          }`}
        >
          <ArrowDown className="size-3.5" aria-hidden /> Vai in fondo
        </button>
        <div className="mx-auto max-w-[var(--read)]">
          {composer}
          {footer && <div className="mt-2.5">{footer}</div>}
        </div>
      </div>
    </div>
  )
}

const MessageItem = memo(function MessageItem({
  m,
  streaming,
  thinking,
  known,
  onMention,
  card,
}: {
  m: Message
  streaming?: boolean
  thinking?: boolean
  known?: Set<string>
  onMention?(path: string): void
  card?: ReactNode
}) {
  if (m.role === 'user')
    return (
      <li className="flex justify-end">
        <div className="max-w-[85%] whitespace-pre-wrap rounded-[22px] bg-bubble px-5 py-3 text-[16px] leading-7">
          <WithMentions text={m.text} known={known} onMention={onMention} />
        </div>
      </li>
    )
  return (
    <li className="min-h-7">
      {m.tools && m.tools.length > 0 && <ToolsRow tools={m.tools} />}
      {thinking ? (
        <div className="thinking flex h-7 items-center gap-1.5" aria-label="Sta pensando">
          <span className="size-1.5 rounded-full bg-muted" />
          <span className="size-1.5 rounded-full bg-muted" />
          <span className="size-1.5 rounded-full bg-muted" />
        </div>
      ) : (
        <div className="md">
          <Markdown text={m.text} tail={streaming ? <span className="caret" aria-hidden /> : null} />
        </div>
      )}
      {card}
    </li>
  )
})

/** I `@percorso` noti diventano chip; un clic apre il file accanto alla chat. */
function WithMentions({ text, known, onMention }: { text: string; known?: Set<string>; onMention?(path: string): void }) {
  if (!known?.size) return <>{text}</>
  return (
    <>
      {text.split(/((?<![\w@])@[\w./-]*\w)/g).map((part, i) => {
        const path = part.slice(1)
        if (!part.startsWith('@') || !known.has(path)) return part
        return (
          <button
            key={i}
            type="button"
            title={`Apri ${path} accanto alla chat`}
            onClick={() => onMention?.(path)}
            className="mx-px inline-flex items-baseline rounded-md bg-[color-mix(in_oklab,var(--accent)_14%,transparent)] px-1.5 font-mono text-[14px] text-accent transition-colors duration-150 hover:bg-[color-mix(in_oklab,var(--accent)_24%,transparent)]"
          >
            @{path}
          </button>
        )
      })}
    </>
  )
}

const TOOL_ICON: Record<string, typeof FileText> = { Read: FileText, Glob: FolderSearch, Edit: PencilLine }

function ToolsRow({ tools }: { tools: ToolCall[] }) {
  const [open, setOpen] = useState(false)
  return (
    <div className="mb-3">
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        className="-ml-2 flex items-center gap-1.5 rounded-lg px-2 py-1 text-[13.5px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
      >
        <ChevronRight className={`size-3.5 transition-transform duration-200 ${open ? 'rotate-90' : ''}`} aria-hidden />
        {tools.length} {tools.length === 1 ? 'strumento usato' : 'strumenti usati'}
      </button>
      <div
        inert={!open}
        className={`grid transition-[grid-template-rows,opacity] duration-200 ease-out ${
          open ? 'grid-rows-[1fr] opacity-100' : 'grid-rows-[0fr] opacity-0'
        }`}
      >
        <ul className="min-h-0 overflow-hidden">
          {tools.map((t, i) => {
            const Icon = TOOL_ICON[t.name] ?? Wrench
            return (
              <li key={i} className="flex items-center gap-2.5 py-1 pl-6 text-[13.5px]">
                <Icon className="size-3.5 text-muted" aria-hidden />
                <span className="font-medium">{t.name}</span>
                <span className="truncate font-mono text-[12.5px] text-muted">{t.target}</span>
              </li>
            )
          })}
        </ul>
      </div>
    </div>
  )
}

function Composer({
  onSend,
  onStop,
  busy,
  placeholder,
  mentions,
}: {
  onSend(t: string): void
  onStop(): void
  busy: boolean
  placeholder: string
  mentions?: FileEntry[]
}) {
  const [v, setV] = useState('')
  const ref = useRef<HTMLTextAreaElement>(null)
  const MAX = 280

  // «@» a inizio parola apre il piccolo elenco dei file del progetto.
  const [mention, setMention] = useState<{ start: number; q: string } | null>(null)
  const [msel, setMsel] = useState(0)
  const detect = (t: HTMLTextAreaElement) => {
    if (!mentions?.length) return
    const m = /(^|\s)@([^\s@]*)$/.exec(t.value.slice(0, t.selectionStart))
    const next = m ? { start: t.selectionStart - m[2].length - 1, q: m[2] } : null
    setMention((cur) => (cur?.start === next?.start && cur?.q === next?.q ? cur : next))
    if (next?.q !== mention?.q) setMsel(0)
  }
  const found: Ranked[] = !mention || !mentions
    ? []
    : mention.q
      ? rank(mention.q, mentions, 6)
      : mentions.slice(0, 6).map((entry) => ({ entry, idx: [], score: 0 }))
  const pickMention = (e: FileEntry) => {
    const t = ref.current
    if (!t || !mention) return
    const ins = `@${e.path} `
    const pos = mention.start + ins.length
    setV(v.slice(0, mention.start) + ins + v.slice(t.selectionStart))
    setMention(null)
    requestAnimationFrame(() => {
      t.focus()
      t.setSelectionRange(pos, pos)
    })
  }

  useLayoutEffect(() => {
    const t = ref.current
    if (!t) return
    t.style.height = '0px'
    const h = t.scrollHeight
    t.style.height = `${Math.min(h, MAX)}px`
    t.style.overflowY = h > MAX ? 'auto' : 'hidden'
  }, [v])

  useEffect(() => {
    ref.current?.focus()
  }, [])

  const submit = () => {
    const t = v.trim()
    if (!t || busy) return
    onSend(t)
    setV('')
  }

  return (
    <form
      onSubmit={(e) => {
        e.preventDefault()
        submit()
      }}
      className="relative rounded-[26px] border border-line bg-panel px-5 pt-4 pb-3 shadow-[0_1px_2px_rgb(0_0_0/0.04),0_8px_24px_-12px_rgb(0_0_0/0.12)] transition-[border-color,box-shadow] duration-150 focus-within:border-[color-mix(in_oklab,var(--accent)_45%,var(--line))]"
    >
      {found.length > 0 && (
        <div className="palette-enter absolute bottom-full left-3 mb-2 w-[min(440px,calc(100%-1.5rem))] rounded-2xl border border-line bg-panel p-1.5 shadow-lg">
          <p className="flex items-center gap-1.5 px-3 pt-1 pb-1.5 text-[12px] text-muted">
            <AtSign className="size-3" aria-hidden /> Menziona un file · Invio o Tab sceglie, Esc chiude
          </p>
          <ul id="mention-list" role="listbox" aria-label="File da menzionare">
            {found.map((r, i) => (
              <li
                key={r.entry.path}
                id={`mention-${i}`}
                role="option"
                aria-selected={i === msel}
                onMouseDown={(e) => {
                  e.preventDefault()
                  pickMention(r.entry)
                }}
                onMouseMove={() => i !== msel && setMsel(i)}
                className={`flex cursor-default items-center gap-2.5 rounded-xl px-3 py-1.5 text-[14px] ${i === msel ? 'bg-active' : ''}`}
              >
                <FileIcon entry={r.entry} className="size-3.5" />
                <span className="truncate">{r.entry.name}</span>
                <span className="min-w-0 truncate text-[12.5px] text-muted">{r.entry.path}</span>
              </li>
            ))}
          </ul>
        </div>
      )}
      <textarea
        ref={ref}
        rows={1}
        value={v}
        aria-label="Messaggio"
        placeholder={placeholder}
        role={mentions?.length ? 'combobox' : undefined}
        aria-expanded={mentions?.length ? found.length > 0 : undefined}
        aria-controls={found.length > 0 ? 'mention-list' : undefined}
        aria-activedescendant={found.length > 0 ? `mention-${msel}` : undefined}
        onChange={(e) => {
          setV(e.target.value)
          detect(e.target)
        }}
        onSelect={(e) => detect(e.currentTarget)}
        onBlur={() => setMention(null)}
        onKeyDown={(e) => {
          if (found.length > 0) {
            if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
              e.preventDefault()
              const d = e.key === 'ArrowDown' ? 1 : -1
              setMsel((i) => (i + d + found.length) % found.length)
              return
            }
            if ((e.key === 'Enter' || e.key === 'Tab') && !e.nativeEvent.isComposing) {
              e.preventDefault()
              pickMention(found[Math.min(msel, found.length - 1)].entry)
              return
            }
            if (e.key === 'Escape') {
              e.preventDefault()
              setMention(null)
              return
            }
          }
          if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault()
            submit()
          }
        }}
        className="block w-full resize-none bg-transparent text-[16px] leading-7 placeholder:text-muted/70 focus:outline-none"
      />
      <div className="mt-2 flex items-center justify-between">
        <span className="text-[12.5px] text-muted/80">Invio invia · ⇧Invio va a capo{mentions?.length ? ' · @ menziona un file' : ''}</span>
        {busy ? (
          <button
            type="button"
            onClick={onStop}
            aria-label="Ferma la risposta"
            className="grid size-9 place-items-center rounded-full bg-fg text-bg transition-opacity duration-150 hover:opacity-85"
          >
            <Square className="size-3.5 fill-current" aria-hidden />
          </button>
        ) : (
          <button
            type="submit"
            aria-label="Invia"
            disabled={!v.trim()}
            className="grid size-9 place-items-center rounded-full bg-accent text-on-accent transition-[opacity,transform] duration-150 hover:opacity-90 active:scale-95 disabled:opacity-30"
          >
            <ArrowUp className="size-4.5" aria-hidden />
          </button>
        )}
      </div>
    </form>
  )
}
