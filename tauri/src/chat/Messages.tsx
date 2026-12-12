// A chat item: user message, Claude's answer, tool group, system notice, error with its action,
// denied-permissions box.

import { memo, useEffect, useState } from 'react'
import { AlertTriangle, ChevronRight, ShieldAlert, SquareTerminal, Wrench } from 'lucide-react'
import type { FailureKind, Message, Suggestion, TerminalSpan } from '../ipc/types'
import { FinishedText, StreamingText } from './Markdown'
import { L, P, T } from '../ui/labels'
import { canUndo, useCortex } from '../state/cortex'
import { actionIdOf } from './cortexRoute'
import { AttachmentList } from './AttachmentList'
import { agentLabel } from './agents'

export type Item =
  | { kind: 'msg'; message: Message }
  | { kind: 'tools'; id: string; tools: Message[] }
  /** T10a: a stretch in the terminal; `turns` if the hooks captured its text. */
  | { kind: 'span'; id: string; span: TerminalSpan; turns: boolean }
  /** T23b: a Cortex action (pin, unpin, open, create): its line with Undo, or Create · Cancel. */
  | { kind: 'cortex'; id: string; actionId: string; message: Message }

const time = (iso: string) => Date.parse(iso)
/** Terminal turns carry the hooks' time: one second of tolerance at the edges of the stretch. */
const SPAN_SLACK_MS = 1000

/** Fixed grant labels are stored in Italian in the chat files (shared with Swift): English rendering. */
const GRANT_LABEL: Record<string, string> = { 'Server MCP del progetto': L.areaMcpServers, Modifica: 'Edit' }
const grantLabel = (item: string) => GRANT_LABEL[item] ?? item

function inSpan(m: Message, s: TerminalSpan): boolean {
  if (m.via !== 'terminal') return false
  const t = time(m.date)
  return t >= time(s.startedAt) - SPAN_SLACK_MS && (!s.endedAt || t <= time(s.endedAt) + SPAN_SLACK_MS)
}

/** Consecutive tools of a turn become a single row; each stretch in the terminal becomes a
 *  placeholder before the first message that came after its start. */
export function toItems(messages: Message[], spans: TerminalSpan[] = []): Item[] {
  const out: Item[] = []
  const queue = [...spans].sort((a, b) => time(a.startedAt) - time(b.startedAt))
  const pushSpan = (s: TerminalSpan) => out.push({ kind: 'span', id: `span-${s.terminalID}-${s.startedAt}`, span: s, turns: messages.some((m) => inSpan(m, s)) })
  for (const m of messages) {
    while (queue.length && time(queue[0].startedAt) - SPAN_SLACK_MS <= time(m.date)) pushSpan(queue.shift()!)
    const last = out[out.length - 1]
    const actionId = m.role === 'tool' ? actionIdOf(m.tool) : null
    if (actionId) out.push({ kind: 'cortex', id: `cortex-${m.id}`, actionId, message: m })
    else if (m.role === 'tool') {
      if (last?.kind === 'tools') last.tools.push(m)
      else out.push({ kind: 'tools', id: `tools-${m.id}`, tools: [m] })
    } else out.push({ kind: 'msg', message: m })
  }
  for (const s of queue) pushSpan(s)
  return out
}

const hhmm = (iso: string) => new Date(iso).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' })

/** «In the terminal · 11:25–11:52», or «In the terminal since 11:25» if the span is open. */
export function spanLabel(s: TerminalSpan): string {
  return s.endedAt ? `In the terminal · ${hhmm(s.startedAt)}–${hhmm(s.endedAt)}` : `In the terminal since ${hhmm(s.startedAt)}`
}

export const SPAN_NOTE = 'The turns of this span live in the Claude session: you see them by reopening the terminal.'
export const SPAN_NOTE_TURNS = 'Here is the text of the turns, not the steps: tools and permissions live in the Claude session, you see them by reopening the terminal.'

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
          {n} {n === 1 ? 'tool used' : 'tools used'}
          {running && ' · in progress'}
        </span>
      </button>
      {open && (
        <ul className="mt-1 ml-6 space-y-1 border-l border-line pl-3">
          {tools.map((t) => (
            <li key={t.id} className="text-[12.5px] leading-5">
              <span className="font-medium">{t.tool?.name ?? 'Tool'}</span>
              {t.tool?.summary && <span className="ml-1.5 font-mono text-muted">{t.tool.summary}</span>}
              {t.tool?.denial && <span className="ml-1.5 text-muted">({t.tool.denial === 'denied' ? 'denied' : 'not available'})</span>}
              {t.tool?.isError && !t.tool.denial && <span className="ml-1.5 text-muted">(error)</span>}
              {t.tool?.resultPreview && <pre className="mt-0.5 max-h-24 overflow-hidden font-mono text-[11.5px] whitespace-pre-wrap text-muted">{t.tool.resultPreview}</pre>}
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

/** The action that resolves a failure. */
export function failureAction(kind: FailureKind): 'restart' | 'retry' {
  return kind === 'sessionNotFound' ? 'restart' : 'retry'
}

export type MessageActions = {
  retry(): void
  restart(): void
  allow(noticeId: string, suggestion: Suggestion, scope: 'chat' | 'project'): void
  dismiss(noticeId: string): void
  suggestions(noticeId: string): Promise<Suggestion[]>
  /** The chat works in the main folder (not in a worktree). */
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
            {action === 'restart' ? 'Start over with a summary' : L.retry}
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
      return T.areaSettings(s.server)
    case 'switchToEdit':
      return 'Edit mode'
    case 'alreadyAllowed':
    case 'explain':
      return s.text
  }
}

/** The confirmation text, or `null` if the grant does not ask for one (like Swift). */
export function confirmText(s: Suggestion, scope: 'chat' | 'project', mainFolder: boolean): string | null {
  if (s.kind === 'rule' && scope === 'project') return T.confirmAreaDefault(s.rule)
  if (s.kind === 'enableProjectServers') return T.confirmAreaServers(s.server)
  if (s.kind === 'switchToEdit' && mainFolder) return P.confirmEditMainFolder
  return null
}

export function NoticeBox({ message, busy, actions }: { message: Message; busy: boolean; actions: MessageActions }) {
  const n = message.permissionNotice!
  const [sugg, setSugg] = useState<Suggestion[] | null>(null)
  /** Pending confirmation, like in Swift's PermissionNoticeBox. */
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
        Claude could not use:
      </p>
      <ul className="mt-1 ml-5 list-disc">
        {n.denials.map((d) => (
          <li key={d.toolUseID || d.toolName + d.detail}>
            <span className="font-medium">{d.toolName}</span>
            {d.detail && <span className="ml-1.5 font-mono text-[12.5px] text-muted">{d.detail}</span>}
            {d.kind === 'unavailable' && <span className="ml-1.5 text-muted">(not available in this mode)</span>}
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
                  Allow <span className="font-mono text-[12.5px] text-fg">{suggestionText(grantable)}</span>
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
                  For this chat
                </button>
                {grantable.kind === 'rule' && (
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => setConfirm({ scope: 'project', text: confirmText(grantable, 'project', actions.mainFolder)! })}
                    className="rounded-full border border-line bg-panel px-3 py-1 text-[12.5px] hover:bg-hover disabled:opacity-40"
                  >
                    {L.forTheArea}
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
                  Confirm
                </button>
                <button type="button" onClick={() => setConfirm(null)} className="rounded-full px-3 py-1 text-[12.5px] text-muted hover:bg-hover hover:text-fg">
                  {L.cancel}
                </button>
              </span>
            )}
            <button type="button" onClick={() => actions.dismiss(message.id)} className="rounded-full px-3 py-1 text-[12.5px] text-muted hover:bg-hover hover:text-fg">
              Later
            </button>
          </div>
        </>
      ) : (
        <p className="mt-1 text-[12.5px] text-muted">
          {n.state === 'dismissed' ? 'Postponed.' : n.state === 'resent' ? `Allowed (${n.added.map(grantLabel).join(', ') || 'mode'}): turn sent again.` : `Allowed: ${n.added.map(grantLabel).join(', ')}.`}
        </p>
      )}
    </div>
  )
}

type RowProps = { item: Item; last: boolean; busy: boolean; actions: MessageActions }

/** Items are rebuilt on every update: what counts is the identity of the messages, not of the item. */
export function sameItem(a: Item, b: Item): boolean {
  if (a.kind === 'msg' && b.kind === 'msg') return a.message === b.message
  if (a.kind === 'tools' && b.kind === 'tools') return a.tools.length === b.tools.length && a.tools.every((t, i) => t === b.tools[i])
  if (a.kind === 'span' && b.kind === 'span') return a.id === b.id && a.span.endedAt === b.span.endedAt && a.turns === b.turns
  if (a.kind === 'cortex' && b.kind === 'cortex') return a.message === b.message
  return false
}

/** The text a Cortex action's result carries, before its line is loaded from the action log. */
function resultText(m: Message): string {
  try {
    const v = JSON.parse(m.tool?.resultPreview ?? '') as { done?: string; pending?: string }
    return v.done ?? v.pending ?? ''
  } catch {
    return ''
  }
}

const linkBtn = 'rounded-full px-2 py-0.5 text-[12.5px] font-medium text-accent hover:bg-hover focus-visible:outline-2 disabled:opacity-40'

/** T23b: «Pinned kpi-acqua in Water · Undo»; a note waiting: «Create “T” in folder/ from X? · Create · Cancel». */
export function CortexActionRow({ actionId, message }: { actionId: string; message: Message }) {
  const a = useCortex((s) => s.actions[actionId])
  const error = useCortex((s) => s.errors[actionId])
  const undoable = useCortex((s) => !!a && canUndo(a, s.previous))
  const [busy, setBusy] = useState(false)
  const text = a?.text ?? resultText(message)
  const run = (f: () => Promise<void>) => {
    setBusy(true)
    void f().finally(() => setBusy(false))
  }
  const state = a?.state ?? (message.tool?.isError ? 'cancelled' : 'done')
  return (
    <div className="my-1.5 text-[13px]" data-testid="cortex-action" data-action={actionId} data-state={state}>
      <p className="flex flex-wrap items-center gap-x-2 gap-y-1">
        <span className="rounded-full bg-bubble px-2 py-0.5 text-[11.5px] font-medium" data-testid="cortex-mark">
          {L.cortex}
        </span>
        <span>{text}</span>
        {undoable && (
          <button type="button" disabled={busy} className={linkBtn} onClick={() => run(() => useCortex.getState().undo(actionId))}>
            {L.undo}
          </button>
        )}
        {a?.state === 'undone' && <span className="text-muted">{L.undone}</span>}
        {a?.state === 'cancelled' && <span className="text-muted">{L.cancelled}</span>}
        {a?.state === 'pending' && (
          <>
            <button type="button" disabled={busy} className={linkBtn} onClick={() => run(() => useCortex.getState().confirm(actionId, true))}>
              {L.create}
            </button>
            <button type="button" disabled={busy} className={linkBtn} onClick={() => run(() => useCortex.getState().confirm(actionId, false))}>
              {L.cancel}
            </button>
          </>
        )}
      </p>
      {error && (
        <p role="alert" className="mt-0.5 text-[12.5px] text-muted">
          {error}
        </p>
      )}
    </div>
  )
}

/** T23b: «Cortex» over a message of an `@cortex` exchange (its own mark, not the chat agent's). */
function CortexMark({ right }: { right?: boolean }) {
  return (
    <p className={`mb-0.5 text-[11.5px] font-medium text-muted ${right ? 'text-right' : ''}`} data-testid="cortex-mark">
      {L.cortex}
    </p>
  )
}

const sameRow = (a: RowProps, b: RowProps) => a.last === b.last && a.busy === b.busy && a.actions === b.actions && sameItem(a.item, b.item)

export const MessageRow = memo(function MessageRow({ item, last, busy, actions }: RowProps) {
  if (item.kind === 'tools') return <ToolGroup tools={item.tools} />
  if (item.kind === 'span') return <SpanRow span={item.span} turns={item.turns} />
  if (item.kind === 'cortex') return <CortexActionRow actionId={item.actionId} message={item.message} />
  const m = item.message
  const cortex = m.via === 'cortex'
  if (m.role === 'user')
    return (
      <div className="my-3 flex justify-end" data-role="user" data-via={m.via}>
        <div className="max-w-[85%]">
          {cortex && <CortexMark right />}
          {(m.text.trim() || !m.attachments?.length) && <div className="rounded-2xl bg-bubble px-4 py-2 text-[14.5px] leading-6 whitespace-pre-wrap">{m.text}</div>}
          {m.attachments && m.attachments.length > 0 && <AttachmentList attachments={m.attachments} />}
        </div>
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
    <div className="my-2 text-[14.5px] leading-[1.65]" data-role="assistant" data-status={m.status} data-via={m.via}>
      {cortex && <CortexMark />}
      {/* T31c: who answered, when it is not Claude Code. */}
      {m.agent && (
        <p className="text-[11.5px] text-muted" data-testid="message-agent">
          {agentLabel(m.agent)}
        </p>
      )}
      {m.status === 'streaming' ? <StreamingText text={m.text} /> : <FinishedText text={m.text} />}
      {m.status === 'interrupted' && <p className="text-[12px] text-muted">(interrupted)</p>}
    </div>
  )
}, sameRow)
