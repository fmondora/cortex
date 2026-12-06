// Un elemento della chat: messaggio dell'utente, risposta di Claude, gruppo di strumenti,
// avviso di sistema, errore con la sua azione, riquadro dei permessi negati.

import { memo, useEffect, useState } from 'react'
import { AlertTriangle, ChevronRight, ShieldAlert, SquareTerminal, Wrench } from 'lucide-react'
import type { FailureKind, Message, Suggestion, TerminalSpan } from '../ipc/types'
import { FinishedText, StreamingText } from './Markdown'

export type Item =
  | { kind: 'msg'; message: Message }
  | { kind: 'tools'; id: string; tools: Message[] }
  /** T10a: un tratto nel terminale; `turns` se gli hook ne hanno catturato il testo. */
  | { kind: 'span'; id: string; span: TerminalSpan; turns: boolean }

const time = (iso: string) => Date.parse(iso)
/** I turni del terminale hanno l'ora degli hook: un secondo di tolleranza ai bordi del tratto. */
const SPAN_SLACK_MS = 1000

function inSpan(m: Message, s: TerminalSpan): boolean {
  if (m.via !== 'terminal') return false
  const t = time(m.date)
  return t >= time(s.startedAt) - SPAN_SLACK_MS && (!s.endedAt || t <= time(s.endedAt) + SPAN_SLACK_MS)
}

/** Gli strumenti consecutivi di un turno diventano una riga sola; ogni tratto nel terminale
 *  diventa un segnaposto prima del primo messaggio venuto dopo il suo inizio. */
export function toItems(messages: Message[], spans: TerminalSpan[] = []): Item[] {
  const out: Item[] = []
  const queue = [...spans].sort((a, b) => time(a.startedAt) - time(b.startedAt))
  const pushSpan = (s: TerminalSpan) => out.push({ kind: 'span', id: `span-${s.terminalID}-${s.startedAt}`, span: s, turns: messages.some((m) => inSpan(m, s)) })
  for (const m of messages) {
    while (queue.length && time(queue[0].startedAt) - SPAN_SLACK_MS <= time(m.date)) pushSpan(queue.shift()!)
    const last = out[out.length - 1]
    if (m.role === 'tool') {
      if (last?.kind === 'tools') last.tools.push(m)
      else out.push({ kind: 'tools', id: `tools-${m.id}`, tools: [m] })
    } else out.push({ kind: 'msg', message: m })
  }
  for (const s of queue) pushSpan(s)
  return out
}

const hhmm = (iso: string) => new Date(iso).toLocaleTimeString('it-IT', { hour: '2-digit', minute: '2-digit' })

/** «Nel terminale · 11:25–11:52», o «Nel terminale da 11:25» se il tratto è aperto. */
export function spanLabel(s: TerminalSpan): string {
  return s.endedAt ? `Nel terminale · ${hhmm(s.startedAt)}–${hhmm(s.endedAt)}` : `Nel terminale da ${hhmm(s.startedAt)}`
}

export const SPAN_NOTE = 'I turni di questo tratto stanno nella sessione di Claude: li vedi riaprendo il terminale.'
export const SPAN_NOTE_TURNS = 'Qui c’è il testo dei turni, non i passaggi: strumenti e permessi stanno nella sessione di Claude, li vedi riaprendo il terminale.'

export function SpanRow({ span, turns }: { span: TerminalSpan; turns: boolean }) {
  return (
    <div className="my-3 text-center" data-testid="terminal-span" data-open={span.endedAt ? undefined : 'true'}>
      <p className="inline-flex items-center gap-1.5 text-[12.5px] text-muted">
        <SquareTerminal className="size-3.5" aria-hidden />
        {spanLabel(span)}
      </p>
      <p className="text-[11.5px] text-muted/80">{turns ? SPAN_NOTE_TURNS : SPAN_NOTE}</p>
    </div>
  )
}

export function ToolGroup({ tools }: { tools: Message[] }) {
  const [open, setOpen] = useState(false)
  const running = tools.some((t) => t.status === 'streaming')
  const n = tools.length
  return (
    <div className="my-1 text-[13px]" data-testid="tool-group">
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex items-center gap-1.5 rounded-md px-1 py-0.5 text-muted hover:text-fg">
        <ChevronRight className={`size-3.5 transition-transform duration-150 ${open ? 'rotate-90' : ''}`} aria-hidden />
        <Wrench className="size-3" aria-hidden />
        <span>
          {n} {n === 1 ? 'strumento usato' : 'strumenti usati'}
          {running && ' · in corso'}
        </span>
      </button>
      {open && (
        <ul className="mt-1 ml-6 space-y-1 border-l border-line pl-3">
          {tools.map((t) => (
            <li key={t.id} className="text-[12.5px] leading-5">
              <span className="font-medium">{t.tool?.name ?? 'Strumento'}</span>
              {t.tool?.summary && <span className="ml-1.5 font-mono text-muted">{t.tool.summary}</span>}
              {t.tool?.denial && <span className="ml-1.5 text-muted">({t.tool.denial === 'denied' ? 'negato' : 'non disponibile'})</span>}
              {t.tool?.isError && !t.tool.denial && <span className="ml-1.5 text-muted">(errore)</span>}
              {t.tool?.resultPreview && <pre className="mt-0.5 max-h-24 overflow-hidden font-mono text-[11.5px] whitespace-pre-wrap text-muted">{t.tool.resultPreview}</pre>}
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

/** L'azione che risolve un errore. */
export function failureAction(kind: FailureKind): 'restart' | 'retry' {
  return kind === 'sessionNotFound' ? 'restart' : 'retry'
}

export type MessageActions = {
  retry(): void
  restart(): void
  allow(noticeId: string, suggestion: Suggestion, scope: 'chat' | 'project'): void
  dismiss(noticeId: string): void
  suggestions(noticeId: string): Promise<Suggestion[]>
  /** La chat lavora nella cartella principale (non in un worktree). */
  mainFolder: boolean
}

function FailureBox({ message, last, busy, actions }: { message: Message; last: boolean; busy: boolean; actions: MessageActions }) {
  const f = message.failure!
  const action = failureAction(f.kind)
  return (
    <div role="alert" className="my-2 rounded-xl border border-line bg-bubble px-4 py-3 text-[13.5px] leading-6" data-failure={f.kind}>
      <p className="flex items-start gap-2 font-medium">
        <AlertTriangle className="mt-1 size-3.5 shrink-0" aria-hidden />
        <span className="whitespace-pre-wrap">{f.lines.join('\n')}</span>
      </p>
      {f.hint && <p className="mt-1 text-muted">{f.hint}</p>}
      {last && !busy && (
        <div className="mt-2">
          <button type="button" onClick={action === 'restart' ? actions.restart : actions.retry} className="rounded-full border border-line bg-panel px-3 py-1 text-[12.5px] hover:bg-hover">
            {action === 'restart' ? 'Riparti con un riassunto' : 'Riprova'}
          </button>
        </div>
      )}
    </div>
  )
}

function suggestionText(s: Suggestion): string {
  switch (s.kind) {
    case 'rule':
      return s.rule
    case 'enableProjectServers':
      return `impostazioni del progetto (${s.server})`
    case 'switchToEdit':
      return 'modalità Modifica'
    case 'alreadyAllowed':
    case 'explain':
      return s.text
  }
}

/** Il testo della conferma, o `null` se il consenso non ne chiede (come Swift). */
export function confirmText(s: Suggestion, scope: 'chat' | 'project', mainFolder: boolean): string | null {
  if (s.kind === 'rule' && scope === 'project') return `Aggiunge ${s.rule} ai predefiniti del progetto: varrà per le chat nuove, non per quelle che esistono.`
  if (s.kind === 'enableProjectServers') return `Carica le impostazioni del progetto in questa chat: server MCP (${s.server}), ma anche hook e permessi del progetto.`
  if (s.kind === 'switchToEdit' && mainFolder) return 'Passa a Modifica: Claude potrà scrivere nella cartella principale del progetto, non in un worktree.'
  return null
}

export function NoticeBox({ message, busy, actions }: { message: Message; busy: boolean; actions: MessageActions }) {
  const n = message.permissionNotice!
  const [sugg, setSugg] = useState<Suggestion[] | null>(null)
  /** Conferma in attesa, come nella PermissionNoticeBox Swift. */
  const [confirm, setConfirm] = useState<{ scope: 'chat' | 'project'; text: string } | null>(null)
  const pending = n.state === 'pending'
  useEffect(() => {
    if (!pending) return
    let live = true
    actions.suggestions(message.id).then(
      (s) => live && setSugg(s),
      () => live && setSugg([]),
    )
    return () => {
      live = false
    }
  }, [pending, message.id, actions])
  const grantable = sugg?.find((s) => s.kind === 'rule' || s.kind === 'enableProjectServers' || s.kind === 'switchToEdit') ?? null
  const notes = sugg?.filter((s) => s.kind === 'alreadyAllowed' || s.kind === 'explain') ?? []
  return (
    <div className="my-2 rounded-xl border border-line bg-bubble px-4 py-3 text-[13.5px] leading-6" data-testid="permission-notice" data-state={n.state}>
      <p className="flex items-center gap-2 font-medium">
        <ShieldAlert className="size-3.5 shrink-0" aria-hidden />
        Claude non ha potuto usare:
      </p>
      <ul className="mt-1 ml-5 list-disc">
        {n.denials.map((d) => (
          <li key={d.toolUseID || d.toolName + d.detail}>
            <span className="font-medium">{d.toolName}</span>
            {d.detail && <span className="ml-1.5 font-mono text-[12.5px] text-muted">{d.detail}</span>}
            {d.kind === 'unavailable' && <span className="ml-1.5 text-muted">(non disponibile in questa modalità)</span>}
          </li>
        ))}
      </ul>
      {pending ? (
        <>
          {grantable && grantable.kind === 'rule' && grantable.note && <p className="mt-1 text-muted">{grantable.note}</p>}
          {notes.map((s, i) => (
            <p key={i} className="mt-1 text-muted">
              {suggestionText(s)}
            </p>
          ))}
          <div className="mt-2 flex flex-wrap items-center gap-2">
            {grantable && !confirm && (
              <>
                <span className="text-muted">
                  Consenti <span className="font-mono text-[12.5px] text-fg">{suggestionText(grantable)}</span>
                </span>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    const c = confirmText(grantable, 'chat', actions.mainFolder)
                    if (c) setConfirm({ scope: 'chat', text: c })
                    else actions.allow(message.id, grantable, 'chat')
                  }}
                  className="rounded-full bg-accent px-3 py-1 text-[12.5px] text-on-accent hover:opacity-90 disabled:opacity-40"
                >
                  Per questa chat
                </button>
                {grantable.kind === 'rule' && (
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => setConfirm({ scope: 'project', text: confirmText(grantable, 'project', actions.mainFolder)! })}
                    className="rounded-full border border-line bg-panel px-3 py-1 text-[12.5px] hover:bg-hover disabled:opacity-40"
                  >
                    Per il progetto
                  </button>
                )}
              </>
            )}
            {grantable && confirm && (
              <span className="flex flex-wrap items-center gap-2" data-testid="notice-confirm">
                <span>{confirm.text}</span>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    setConfirm(null)
                    actions.allow(message.id, grantable, confirm.scope)
                  }}
                  className="rounded-full bg-accent px-3 py-1 text-[12.5px] text-on-accent hover:opacity-90 disabled:opacity-40"
                >
                  Conferma
                </button>
                <button type="button" onClick={() => setConfirm(null)} className="rounded-full px-3 py-1 text-[12.5px] text-muted hover:bg-hover hover:text-fg">
                  Annulla
                </button>
              </span>
            )}
            <button type="button" onClick={() => actions.dismiss(message.id)} className="rounded-full px-3 py-1 text-[12.5px] text-muted hover:bg-hover hover:text-fg">
              Rimanda
            </button>
          </div>
        </>
      ) : (
        <p className="mt-1 text-[12.5px] text-muted">
          {n.state === 'dismissed' ? 'Rimandato.' : n.state === 'resent' ? `Consentito (${n.added.join(', ') || 'modalità'}): turno rilanciato.` : `Consentito: ${n.added.join(', ')}.`}
        </p>
      )}
    </div>
  )
}

type RowProps = { item: Item; last: boolean; busy: boolean; actions: MessageActions }

/** Gli elementi si ricostruiscono a ogni aggiornamento: conta l'identità dei messaggi, non dell'elemento. */
export function sameItem(a: Item, b: Item): boolean {
  if (a.kind === 'msg' && b.kind === 'msg') return a.message === b.message
  if (a.kind === 'tools' && b.kind === 'tools') return a.tools.length === b.tools.length && a.tools.every((t, i) => t === b.tools[i])
  if (a.kind === 'span' && b.kind === 'span') return a.id === b.id && a.span.endedAt === b.span.endedAt && a.turns === b.turns
  return false
}

const sameRow = (a: RowProps, b: RowProps) => a.last === b.last && a.busy === b.busy && a.actions === b.actions && sameItem(a.item, b.item)

export const MessageRow = memo(function MessageRow({ item, last, busy, actions }: RowProps) {
  if (item.kind === 'tools') return <ToolGroup tools={item.tools} />
  if (item.kind === 'span') return <SpanRow span={item.span} turns={item.turns} />
  const m = item.message
  if (m.role === 'user')
    return (
      <div className="my-3 flex justify-end" data-role="user">
        <div className="max-w-[85%] rounded-2xl bg-bubble px-4 py-2 text-[14.5px] leading-6 whitespace-pre-wrap">{m.text}</div>
      </div>
    )
  if (m.permissionNotice) return <NoticeBox message={m} busy={busy} actions={actions} />
  if (m.failure) return <FailureBox message={m} last={last} busy={busy} actions={actions} />
  if (m.role === 'system')
    return (
      <p className="my-2 text-center text-[12.5px] leading-5 whitespace-pre-wrap text-muted" data-role="system">
        {m.text}
      </p>
    )
  return (
    <div className="my-2 text-[14.5px] leading-[1.65]" data-role="assistant" data-status={m.status}>
      {m.status === 'streaming' ? <StreamingText text={m.text} /> : <FinishedText text={m.text} />}
      {m.status === 'interrupted' && <p className="text-[12px] text-muted">(interrotto)</p>}
    </div>
  )
}, sameRow)
