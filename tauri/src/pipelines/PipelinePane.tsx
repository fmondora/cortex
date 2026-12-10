// A pipeline's page (T7, plan §5.5): the board (steps, handoffs, challenges, gates) with the layout
// computed from the graph, the notary on the side with «Where we are now», the selected node, the
// run's timeline, the living spec and questions.md, the latest runs. All from the Rust engine.

import { useCallback, useEffect, useId, useMemo, useRef, useState, type ReactNode } from 'react'
import { Ban, Bot as BotIcon, Check, DoorOpen, FileText, Link2, MessageCircleQuestion, Play, ShieldAlert, Square, Stamp, Swords, WandSparkles, Workflow, X } from 'lucide-react'
import type { BoardMode, GateNode, GateOwner, GateSchema, NodeRun, NodeState, NotaryEntry, Pipeline, PipelineNode, PipelineRunStatus, PipelineView, RunView, StepNode } from '../ipc/types'
import { pipelineKey, usePipelines } from '../state/pipelines'
import { useAgentic } from '../state/agentic'
import { useBotList } from '../state/bots'
import { useApp } from '../state/store'
import { ConfirmButton } from '../shell/ConfirmButton'
import { starterLabel } from '../attention/model'
import { Block, Header, pill, Scroll } from '../agentic/AgenticPane'
import { layout, nodeName, orderOf, progressOf, stateOf } from './layout'
import { route, type Box } from './geometry'
import { marketOf, originTag } from '../agentic/origin'
import { L, P, T } from '../ui/labels'
import { ZoomBoard } from './ZoomBoard'
import { StatesLayer, statesSize } from './StatesBoard'
import { AgentPopover } from './AgentPopover'
import { currentState, stateHistory, stateLabel, stateModel, type HistoryItem, type StateModel } from './states'
import { anyModKey, splitPath } from '../ui/platform'

const pillSolid = 'inline-flex items-center gap-1.5 rounded-full bg-fg px-3 py-1 text-[12.5px] text-bg transition-opacity duration-150 hover:opacity-85 disabled:opacity-40'
const mono = 'font-mono text-[11.5px] text-muted'

/* ---------- States and tones ---------- */

export const STATE_LABEL: Record<NodeState, string> = {
  done: 'done',
  running: 'running',
  gate: 'waiting at the gate',
  blocked: 'blocked',
  pending: 'da fare',
  rejected: 'rejected',
  failed: 'failed',
}

const STATE_TONE: Record<NodeState, string> = {
  done: 'bg-[var(--add-bg)] text-[var(--add-fg)]',
  running: 'bg-[color-mix(in_oklab,var(--run)_14%,transparent)] text-[var(--run)]',
  gate: 'bg-[color-mix(in_oklab,var(--bot-amber)_16%,transparent)] text-[var(--bot-amber)]',
  blocked: 'bg-[var(--del-bg)] text-[var(--del-fg)]',
  rejected: 'bg-[var(--del-bg)] text-[var(--del-fg)]',
  failed: 'bg-[var(--del-bg)] text-[var(--del-fg)]',
  pending: 'bg-hover text-muted',
}

const NODE_BORDER: Record<NodeState, string> = {
  done: 'border-[color-mix(in_oklab,var(--run)_45%,transparent)]',
  running: 'border-[var(--run)] shadow-sm',
  gate: 'border-[var(--bot-amber)] shadow-[0_0_0_4px_color-mix(in_oklab,var(--bot-amber)_18%,transparent)]',
  blocked: 'border-dashed border-[var(--del-fg)]',
  rejected: 'border-[var(--del-fg)]',
  failed: 'border-[var(--del-fg)]',
  pending: 'border-line',
}

const SCHEMA_TONE: Record<GateSchema, string> = { HITL: 'var(--bot-amber)', HOTL: 'var(--bot-teal)', COMMAND: 'var(--bot-slate)' }
export const SCHEMA_HINT: Record<GateSchema, string> = {
  HITL: 'a person decides: without their yes it does not pass',
  HOTL: 'a person watches and can step in; otherwise it passes',
  COMMAND: 'a command decides: it passes if it exits 0',
}

const RUN_LABEL: Record<PipelineRunStatus, string> = { running: 'running', done: 'done', failed: 'failed', stopped: 'stopped', interrupted: 'interrupted' }
const RUN_TONE: Record<PipelineRunStatus, string> = {
  running: STATE_TONE.running,
  done: STATE_TONE.done,
  failed: STATE_TONE.failed,
  stopped: 'bg-hover text-muted',
  interrupted: 'bg-hover text-muted',
}

const ownerName = (o?: GateOwner) => (!o ? '—' : o.type === 'user' ? 'you' : o.agentId)
const waitFor = (o?: GateOwner) => (!o || o.type === 'user' ? 'you' : o.agentId)

export function clock(iso?: string | null) {
  if (!iso) return ''
  const d = new Date(iso)
  return Number.isNaN(d.getTime()) ? '' : d.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' })
}

function when(iso: string) {
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return ''
  return `${d.toLocaleDateString('en-GB', { day: 'numeric', month: 'short' })}, ${clock(iso)}`
}

function StateChip({ st }: { st: NodeState }) {
  return (
    <span data-testid="state-chip" className={`inline-flex shrink-0 items-center gap-1 rounded-full px-2 py-px text-[11.5px] font-medium ${STATE_TONE[st]}`}>
      {st === 'running' && <span className="pulse-soft size-1.5 rounded-full bg-current" aria-hidden />}
      {STATE_LABEL[st]}
    </span>
  )
}

function RunChip({ status }: { status: PipelineRunStatus }) {
  return <span className={`inline-flex shrink-0 items-center rounded-full px-2 py-px text-[11.5px] font-medium ${RUN_TONE[status]}`}>{RUN_LABEL[status]}</span>
}

function SchemaChip({ schema }: { schema: GateSchema }) {
  const c = SCHEMA_TONE[schema]
  return (
    <span className="rounded-full px-1.5 py-px font-mono text-[10.5px] font-semibold" style={{ color: c, background: `color-mix(in oklab, ${c} 14%, transparent)` }} title={SCHEMA_HINT[schema]}>
      {schema}
    </span>
  )
}

function NodeMark({ st }: { st: NodeState }) {
  if (st === 'done') return <Check className="size-3.5 shrink-0 text-[var(--run)]" aria-label={STATE_LABEL.done} />
  if (st === 'running') return <span className="pulse-soft size-2 shrink-0 rounded-full bg-[var(--run)]" aria-label={STATE_LABEL.running} />
  if (st === 'blocked') return <Ban className="size-3.5 shrink-0 text-[var(--del-fg)]" aria-label={STATE_LABEL.blocked} />
  if (st === 'rejected' || st === 'failed') return <X className="size-3.5 shrink-0 text-[var(--del-fg)]" aria-label={STATE_LABEL[st]} />
  return null
}

/* ---------- The board ---------- */

const COLW = 158
const ROWH = 116
const NW = 136
const NH = 62
const GH = 52
const PAD = 20

type BoardProps = {
  p: Pipeline
  states: Record<string, NodeRun>
  agents: string[] | null
  /** Origin and location of the agents not in the repo (T9): `agentId → «from marketplace X · local»`. */
  origins?: Record<string, string>
  selected?: string
  /** T22e: the node's element too, to anchor the agent popover. */
  onSelect?: (id: string, el: HTMLElement) => void
  /** T22e: the step whose popover is open. */
  popover?: string
}

/** The board's size at 100 % (T22e: the zoom scales this layer). */
export function boardSize(p: Pipeline) {
  const placed = layout(p)
  const colOf = new Map(placed.map((x) => [x.node.id, x.col]))
  const maxCol = Math.max(0, ...placed.map((x) => x.col))
  const maxRow = Math.max(0, ...placed.map((x) => x.row))
  const bottom = PAD + maxRow * ROWH + NH
  const longDare = p.edges.some((e) => e.kind === 'challenge' && colOf.has(e.from) && colOf.has(e.to) && Math.abs(colOf.get(e.from)! - colOf.get(e.to)!) > 1)
  return { width: PAD * 2 + maxCol * COLW + NW + 30, height: bottom + (longDare ? 60 : 28) }
}

/** The framed board without zoom («Read with AI» proposal). */
export function Board(props: BoardProps) {
  return (
    <div
      data-testid="pipeline-board"
      className="overflow-x-auto rounded-3xl border border-line bg-panel"
      style={{ backgroundImage: 'radial-gradient(color-mix(in oklab, var(--muted) 30%, transparent) 1px, transparent 1px)', backgroundSize: '16px 16px' }}
    >
      <BoardLayer {...props} />
    </div>
  )
}

/** The agents' board: HTML buttons over an SVG layer for the arrows. */
export function BoardLayer({ p, states, agents, origins, selected, onSelect, popover }: BoardProps) {
  const bots = useBotList().map((b) => ({ id: b.config.id, name: b.config.name }))
  const uid = useId().replace(/[^a-zA-Z0-9_-]/g, '')
  const placed = layout(p)
  const box = new Map<string, Box>(
    placed.map(({ node, col, row }) => {
      const h = node.kind === 'gate' ? GH : NH
      return [node.id, { x: PAD + col * COLW, y: PAD + row * ROWH + (NH - h) / 2, w: NW, h }]
    }),
  )
  const maxRow = Math.max(0, ...placed.map((x) => x.row))
  const bottom = PAD + maxRow * ROWH + NH
  const { width, height } = boardSize(p)
  const edges = p.edges.filter((e) => e.kind === 'handoff' || e.kind === 'challenge').filter((e) => box.has(e.from) && box.has(e.to)).map((e) => ({ e, ...route(e.kind, box.get(e.from)!, box.get(e.to)!, bottom, COLW) }))
  const lit = (from: string, kind: string) => kind === 'handoff' && states[from]?.state === 'done'

  return (
      <div className="relative" style={{ width, height }}>
        <svg className="pointer-events-none absolute inset-0" width={width} height={height} aria-hidden>
          <defs>
            <marker id={`h-${uid}`} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto">
              <path d="M0,0 L10,5 L0,10 z" fill="var(--muted)" />
            </marker>
            <marker id={`hl-${uid}`} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto">
              <path d="M0,0 L10,5 L0,10 z" fill="var(--run)" />
            </marker>
            <marker id={`c-${uid}`} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" orient="auto">
              <path d="M0,0 L10,5 L0,10 L3,5 z" fill="var(--del-fg)" />
            </marker>
          </defs>
          {edges.map(({ e, d }, i) =>
            e.kind === 'handoff' ? (
              <path
                key={i}
                d={d}
                fill="none"
                stroke={lit(e.from, e.kind) ? 'var(--run)' : 'color-mix(in oklab, var(--muted) 55%, transparent)'}
                strokeWidth={lit(e.from, e.kind) ? 2 : 1.5}
                markerEnd={`url(#${lit(e.from, e.kind) ? 'hl' : 'h'}-${uid})`}
              />
            ) : (
              <path key={i} d={d} fill="none" stroke="var(--del-fg)" strokeWidth={1.5} strokeDasharray="6 5" markerEnd={`url(#c-${uid})`} opacity={0.85} />
            ),
          )}
        </svg>
        {edges
          .filter(({ e }) => e.kind === 'challenge')
          .map(({ e, mid }, i) => (
            <span
              key={i}
              className="absolute z-10 inline-flex max-w-[180px] -translate-x-1/2 -translate-y-1/2 items-center gap-1 truncate rounded-full border border-[color-mix(in_oklab,var(--del-fg)_35%,transparent)] bg-panel px-2 py-px text-[11px] text-[var(--del-fg)]"
              style={{ left: mid[0], top: mid[1] }}
              title={`Challenge: ${e.from} → ${e.to}${e.label ? ` · ${e.label}` : ''}`}
            >
              <Swords className="size-3 shrink-0" aria-hidden /> <span className="truncate">{e.label ?? 'challenge'}</span>
            </span>
          ))}
        {p.nodes.map((n) => {
          const b = box.get(n.id)!
          const st = stateOf(states, n.id)
          const sel = selected === n.id
          const missing = n.kind === 'step' && n.actor.type !== 'bot' && agents !== null && !agents.includes(n.actor.agentId)
          const origin = n.kind === 'step' && n.actor.type !== 'bot' && !missing ? origins?.[n.actor.agentId] : undefined
          return (
            <button
              key={n.id}
              type="button"
              data-testid={`node-${n.id}`}
              data-state={st}
              data-origin={origin}
              onClick={(ev) => onSelect?.(n.id, ev.currentTarget)}
              onKeyDown={(ev) => {
                // T22e: Enter opens the node (the popover or the Inspector) without the native click after it.
                if (ev.key !== 'Enter' || !onSelect || anyModKey(ev)) return
                ev.preventDefault()
                onSelect(n.id, ev.currentTarget)
              }}
              disabled={!onSelect}
              // A step opens the agent popover; a gate selects itself for the Inspector.
              aria-pressed={n.kind === 'gate' || !onSelect ? sel : undefined}
              aria-haspopup={n.kind === 'step' && onSelect ? 'dialog' : undefined}
              aria-expanded={n.kind === 'step' && onSelect ? popover === n.id : undefined}
              aria-label={`${nodeName(n, bots)} · ${STATE_LABEL[st]}`}
              title={missing ? 'Agent not found in this folder' : n.kind === 'gate' ? `${n.schema} · ${SCHEMA_HINT[n.schema]}` : origin ? `${n.role} · ${origin}` : n.role}
              className={`absolute z-20 flex flex-col justify-center border bg-panel px-2.5 text-left transition-[box-shadow,transform] duration-150 disabled:cursor-default ${
                n.kind === 'gate' ? 'rounded-xl border-2' : 'rounded-2xl'
              } ${NODE_BORDER[st]} ${missing ? '!border-dashed opacity-60' : ''} ${sel ? 'ring-2 ring-[var(--ring)] ring-offset-2 ring-offset-[var(--panel)]' : ''} ${onSelect ? 'hover:-translate-y-px hover:shadow-md' : ''}`}
              style={{ left: b.x, top: b.y, width: b.w, height: b.h }}
            >
              {st === 'gate' && n.kind === 'gate' && (
                <span className="absolute -top-2.5 left-2 rounded-full bg-[var(--bot-amber)] px-1.5 py-px text-[10.5px] font-semibold text-white">{n.schema === 'COMMAND' ? 'waits for you before the command' : `waits for ${waitFor(n.owner)}`}</span>
              )}
              {n.kind === 'step' && n.checks && n.checks.length > 0 && (
                <span className="absolute -top-2 right-2 flex gap-0.5" title={n.checks.map((c) => `${c.kind}: ${c.label}`).join('\n')}>
                  {n.checks.map((c, i) => (
                    <span key={i} className="rounded-md border border-line bg-panel px-1 font-mono text-[9.5px] font-semibold text-muted">
                      {c.kind}
                    </span>
                  ))}
                </span>
              )}
              {n.kind === 'gate' ? (
                <>
                  <span className="flex items-center gap-1.5">
                    <DoorOpen className="size-3.5 shrink-0" style={{ color: SCHEMA_TONE[n.schema] }} aria-hidden />
                    <span className="min-w-0 truncate text-[12.5px] font-medium">{n.label}</span>
                  </span>
                  <span className="mt-0.5 flex items-center gap-1 text-[11px] text-muted">
                    <SchemaChip schema={n.schema} /> <span className="truncate">{ownerName(n.owner)}</span>
                    {n.control === 'ON' && <span className="rounded-md border border-line px-1 font-mono text-[9.5px] font-semibold">ON</span>}
                    <span className="flex-1" />
                    <NodeMark st={st} />
                  </span>
                </>
              ) : (
                <>
                  <span className="flex items-center gap-1.5">
                    <BotIcon className={`size-3.5 shrink-0 ${n.actor.type === 'bot' ? 'text-[var(--bot-teal)]' : n.actor.type === 'sub' ? 'text-muted' : 'text-accent'}`} aria-hidden />
                    <span className="min-w-0 flex-1 truncate font-mono text-[12px] font-medium">{nodeName(n, bots)}</span>
                    <NodeMark st={st} />
                  </span>
                  <span className="mt-0.5 line-clamp-2 text-[11px] leading-[14px] text-muted">
                    {origin && <span className="text-accent">{origin} · </span>}
                    {missing ? 'missing agent' : n.actor.type === 'sub' ? `sub-agent of ${n.actor.agentId}` : n.access === 'edit' ? `✎ ${n.role}` : n.role}
                  </span>
                </>
              )}
            </button>
          )
        })}
      </div>
  )
}


export function Legend() {
  return (
    <span className="flex flex-wrap items-center gap-x-4 gap-y-1 text-[12px] text-muted">
      <span className="inline-flex items-center gap-1.5">
        <span className="h-0.5 w-5 rounded bg-[color-mix(in_oklab,var(--muted)_60%,transparent)]" aria-hidden /> handoff
      </span>
      <span className="inline-flex items-center gap-1.5">
        <span className="w-5 border-t-2 border-dashed border-[var(--del-fg)]" aria-hidden /> challenge
      </span>
      <span className="inline-flex items-center gap-1">
        <DoorOpen className="size-3.5" aria-hidden /> gate <SchemaChip schema="HITL" /> <SchemaChip schema="HOTL" /> <SchemaChip schema="COMMAND" />
      </span>
      <span>✎ edits files</span>
    </span>
  )
}

/* ---------- The notary ---------- */

/** Notary kinds and verdicts are persisted codes (hash-chained in notary.jsonl): only the rendering is English. */
export const NOTARY_KIND_LABEL: Record<NotaryEntry['kind'], string> = { giro: 'run', passo: 'step', cancello: 'gate', sfida: 'challenge', domanda: 'question', dove: 'where' }
export const VERDICT_LABEL: Record<NonNullable<NotaryEntry['verdict']>, string> = { accettata: 'accepted', respinta: 'rejected' }

const NOTARY_TONE: Record<NotaryEntry['kind'], string> = {
  giro: 'bg-hover text-muted',
  passo: 'bg-hover text-muted',
  cancello: 'bg-[color-mix(in_oklab,var(--bot-amber)_16%,transparent)] text-[var(--bot-amber)]',
  sfida: 'bg-[var(--del-bg)] text-[var(--del-fg)]',
  domanda: 'bg-[color-mix(in_oklab,var(--accent)_14%,transparent)] text-accent',
  dove: 'bg-[color-mix(in_oklab,var(--run)_14%,transparent)] text-[var(--run)]',
}

function NotaryPanel({ place, pipelineId, run, onSelect }: { place: string; pipelineId: string; run: RunView | null; onSelect(id: string): void }) {
  const check = usePipelines((s) => (run ? s.checks[run.record.id] : undefined)) ?? run?.check
  if (!run) {
    return (
      <aside className="rounded-3xl border border-dashed border-line p-4">
        <h3 className="flex items-center gap-2 text-[14px] font-semibold">
          <Stamp className="size-4 text-muted" aria-hidden /> The notary
        </h3>
        <p className="mt-1.5 text-[13px] leading-6 text-muted">Cortex keeps the record of every run: steps, gates, challenges and questions, in a hash chain that can be verified. No runs yet.</p>
      </aside>
    )
  }
  return (
    <aside data-testid="notary" className="flex max-h-[640px] flex-col rounded-3xl border border-line bg-panel p-4">
      <div className="flex items-start gap-2">
        <Stamp className="mt-0.5 size-4 text-accent" aria-hidden />
        <div className="min-w-0 flex-1">
          <h3 className="text-[14px] font-semibold">
            Cortex <span className="font-normal text-muted">· the notary, on the side</span>
          </h3>
          <p className={`truncate ${mono} text-[11px]`}>.cortex/pipelines/{pipelineId}/runs/{run.record.id}/notary.jsonl</p>
        </div>
      </div>
      <div className="mt-2 flex flex-wrap items-center gap-2">
        {check?.ok ? (
          <span data-testid="notary-check" data-ok="true" className="inline-flex items-center gap-1.5 text-[12px] text-[var(--add-fg)]">
            <Link2 className="size-3.5" aria-hidden /> chain intact · {check.entries} {check.entries === 1 ? 'entry' : 'entries'}
            {check.problem && <span className="text-muted"> · not yet anchored in Cortex</span>}
          </span>
        ) : (
          <span data-testid="notary-check" data-ok="false" role="alert" className="inline-flex items-center gap-1.5 text-[12px] text-[var(--del-fg)]">
            <ShieldAlert className="size-3.5" aria-hidden /> {check?.problem ?? 'broken chain'}
          </span>
        )}
        <button type="button" onClick={() => void usePipelines.getState().verify(place, pipelineId, run.record.id)} className={`${pill} !px-2 !py-0.5 !text-[11.5px]`}>
          Verify
        </button>
      </div>
      <div className="mt-3 rounded-2xl bg-[color-mix(in_oklab,var(--run)_7%,transparent)] px-3 py-2">
        <p className="text-[12.5px] font-semibold text-[var(--run)]">Where we are now</p>
        <p data-testid="where-now" className="mt-0.5 text-[13px] leading-5">
          {run.whereNow}
        </p>
      </div>
      <ol className="-mx-1 mt-3 min-h-0 flex-1 space-y-1 overflow-y-auto px-1">
        {[...run.notary].reverse().map((e) => (
          <li key={e.seq}>
            <button
              type="button"
              disabled={!e.nodeId}
              onClick={() => e.nodeId && onSelect(e.nodeId)}
              className={`block w-full rounded-xl px-2 py-1.5 text-left transition-colors duration-150 hover:bg-hover disabled:pointer-events-none ${check?.brokenAt === e.seq ? 'bg-[var(--del-bg)]' : ''}`}
            >
              <span className="flex items-center gap-1.5">
                <span className={`rounded-full px-1.5 py-px text-[10.5px] font-medium ${NOTARY_TONE[e.kind]}`}>{NOTARY_KIND_LABEL[e.kind] ?? e.kind}</span>
                {e.verdict && (
                  <span className={`rounded-full px-1.5 py-px text-[10.5px] font-medium ${e.verdict === 'accettata' ? 'bg-[var(--add-bg)] text-[var(--add-fg)]' : 'bg-[var(--del-bg)] text-[var(--del-fg)]'}`}>{VERDICT_LABEL[e.verdict] ?? e.verdict}</span>
                )}
                <span className="flex-1" />
                <span className="text-[11px] text-muted tabular-nums">{clock(e.at)}</span>
              </span>
              <span className="mt-0.5 block text-[12.5px] leading-5 break-words">{e.text}</span>
              <span className="mt-0.5 block truncate font-mono text-[10.5px] text-muted" title={`hash ${e.hash} · previous ${e.prevHash}`}>
                #{e.seq} {e.hash.slice(0, 10)} ← {e.prevHash.slice(0, 6)}…
              </span>
            </button>
          </li>
        ))}
      </ol>
    </aside>
  )
}

/* ---------- The selected node ---------- */

function InfoRow({ k, v }: { k: string; v: ReactNode }) {
  return (
    <div className="grid grid-cols-[110px_1fr] gap-2">
      <dt className="text-[12.5px] text-muted">{k}</dt>
      <dd className="min-w-0 break-words">{v}</dd>
    </div>
  )
}

function GateActions({ place, pipelineId, run, gate, className = '' }: { place: string; pipelineId: string; run: RunView; gate: GateNode; className?: string }) {
  const busy = usePipelines((s) => s.busy[`${run.record.id}:${gate.id}`] ?? false)
  const decide = (d: 'approve' | 'reject') => void usePipelines.getState().decide(place, pipelineId, run.record.id, gate.id, d)
  return (
    <span className={`inline-flex items-center gap-1.5 ${className}`} data-testid={`gate-actions-${gate.id}`}>
      <button type="button" disabled={busy} onClick={() => decide('reject')} className={`${pill} hover:!bg-[var(--del-bg)] hover:!text-[var(--del-fg)]`}>
        <X className="size-3.5" aria-hidden /> {L.reject}
      </button>
      <button type="button" disabled={busy} onClick={() => decide('approve')} className={pillSolid}>
        <Check className="size-3.5" aria-hidden /> {gate.schema === 'COMMAND' ? 'Approve and run' : L.approve}
      </button>
    </span>
  )
}

/** Origin and location of the agents not in the repo, from the map (T9). With the same name the first
 *  one wins (the repo before plugins), as for runs in Rust (`agent_definitions`). */
export function useAgentOrigins(place: string): Record<string, string> {
  const map = useAgentic((s) => s.maps[place])
  return useMemo(() => {
    const out: Record<string, string> = {}
    const seen = new Set<string>()
    for (const a of map?.agents ?? []) {
      if (seen.has(a.name)) continue
      seen.add(a.name)
      if (a.origin !== 'repo' || a.location !== 'local') out[a.name] = originTag(a.origin, a.location, marketOf(a.plugin))
    }
    return out
  }, [map])
}

function useAgentPath(place: string) {
  const map = useAgentic((s) => s.maps[place])
  return (agentId: string) => map?.agents.find((a) => a.name === agentId || splitPath(a.path).pop()?.replace(/\.md$/, '') === agentId)?.path ?? null
}

/** Where a node leads: the agent or the bot. */
function useNodeSource(place: string) {
  const pathOf = useAgentPath(place)
  return (n: PipelineNode): (() => void) | undefined => {
    if (n.kind === 'gate') return undefined
    const a = n.actor
    if (a.type === 'bot') return () => useApp.getState().select({ kind: 'bot', id: a.botId })
    const path = pathOf(a.agentId)
    return path ? () => useAgentic.getState().go(place, { type: 'agent', path }) : undefined
  }
}

function Inspector({ place, p, n, run, onClose }: { place: string; p: Pipeline; n: PipelineNode; run: RunView | null; onClose(): void }) {
  const bots = useBotList().map((b) => ({ id: b.config.id, name: b.config.name }))
  const source = useNodeSource(place)(n)
  const nr = run?.record.nodes[n.id]
  const st = nr?.state ?? 'pending'
  const name = (id: string) => {
    const x = p.nodes.find((m) => m.id === id)
    return x ? nodeName(x, bots) : id
  }
  const from = p.edges.filter((e) => e.kind === 'handoff' && e.to === n.id).map((e) => name(e.from))
  const to = p.edges.filter((e) => e.kind === 'handoff' && e.from === n.id).map((e) => name(e.to))
  const dares = p.edges.filter((e) => e.kind === 'challenge' && (e.from === n.id || e.to === n.id))
  const entries = run?.notary.filter((e) => e.nodeId === n.id) ?? []
  const live = !!run?.live && run.record.status === 'running'
  return (
    <section data-testid="inspector" className="fade-in mt-3 rounded-3xl border border-line bg-panel p-5">
      <div className="flex flex-wrap items-start gap-3">
        <span className="grid size-10 shrink-0 place-items-center rounded-2xl bg-hover">
          {n.kind === 'gate' ? <DoorOpen className="size-4" style={{ color: SCHEMA_TONE[n.schema] }} aria-hidden /> : <BotIcon className="size-4 text-accent" aria-hidden />}
        </span>
        <div className="min-w-0 flex-1">
          <h3 className="flex flex-wrap items-center gap-2 text-[17px] font-semibold tracking-tight">
            <span className={n.kind === 'step' ? 'font-mono text-[15px]' : ''}>{nodeName(n, bots)}</span>
            <StateChip st={st} />
            {n.kind === 'gate' && <SchemaChip schema={n.schema} />}
          </h3>
          <p className={`${mono} mt-0.5`}>
            {n.kind === 'gate'
              ? `gate ${n.schema} · ${SCHEMA_HINT[n.schema]}${n.control === 'ON' ? ' · ON: whoever comes next does not wait' : ''}`
              : n.actor.type === 'bot'
                ? 'a Cortex bot'
                : n.actor.type === 'sub'
                  ? `sub-agent of ${n.actor.agentId}`
                  : `agent · id ${n.id}${n.access === 'edit' ? ' · edits files in the worktree' : ' · read-only'}`}
          </p>
        </div>
        {source && (
          <button type="button" onClick={source} className={pill}>
            {n.kind === 'step' && n.actor.type === 'bot' ? 'Open the bot' : 'Open the agent'}
          </button>
        )}
        <button type="button" onClick={onClose} aria-label="Close the panel" className="grid size-8 place-items-center rounded-full text-muted transition-colors duration-150 hover:bg-hover hover:text-fg">
          <X className="size-4" aria-hidden />
        </button>
      </div>
      <div className="mt-4 grid gap-4 md:grid-cols-2">
        <dl className="space-y-1.5 text-[13.5px]">
          {n.kind === 'gate' ? (
            <>
              <InfoRow k="owner" v={ownerName(n.owner)} />
              {n.rule && <InfoRow k="rule" v={n.rule} />}
              {n.command && <InfoRow k="command" v={<span className="font-mono text-[12.5px]">$ {n.command}</span>} />}
              {n.timeout !== undefined && <InfoRow k="timeout" v={`${Math.round(n.timeout / 60) || 1} min`} />}
            </>
          ) : (
            <>
              <InfoRow k="role" v={n.role || '—'} />
              {n.checks?.map((c, i) => <InfoRow key={i} k={`check ${c.kind}`} v={c.label} />)}
            </>
          )}
          <InfoRow k="receives from" v={from.length ? from.join(', ') : '— starts here'} />
          <InfoRow k="hands off to" v={to.length ? to.join(', ') : '— ends here'} />
          {dares.map((e, i) => (
            <InfoRow key={i} k={e.from === n.id ? 'challenges' : 'challenged by'} v={<span className="text-[var(--del-fg)]">{e.from === n.id ? name(e.to) : name(e.from)}{e.label ? ` · ${e.label}` : ''}</span>} />
          ))}
        </dl>
        <div>
          <div className="flex flex-wrap items-center gap-2 text-[13px]">
            {nr?.executor ? <span className="rounded-full bg-hover px-2 py-px text-[12px]">{nr.executor}</span> : <span className="text-muted">nobody yet</span>}
            {nr?.startedAt && <span className="text-muted tabular-nums">· {clock(nr.startedAt)}</span>}
            {nr && nr.attempts > 1 && <span className="text-muted">· {nr.attempts} attempts</span>}
          </div>
          {nr?.note && <p className="mt-1.5 text-[13px] whitespace-pre-wrap text-muted">{nr.note}</p>}
          {nr?.deadline && st === 'gate' && <p className="mt-1 text-[12.5px] text-muted">Passes by itself at {clock(nr.deadline)} if nobody steps in.</p>}
          {run && live && n.kind === 'gate' && st === 'gate' && <GateActions place={place} pipelineId={p.id} run={run} gate={n} className="mt-3" />}
          {entries.length > 0 && (
            <ul className="mt-3 space-y-1 border-t border-line pt-2">
              {entries.map((e) => (
                <li key={e.seq} className="text-[12.5px] leading-5 text-muted">
                  <span className="tabular-nums">{clock(e.at)}</span> · {e.text}
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </section>
  )
}

/* ---------- Living spec and questions.md ---------- */

function SpecCard({ v }: { v: PipelineView }) {
  if (!v.spec)
    return (
      <div className="rounded-3xl border border-dashed border-line p-4 text-[13.5px] text-muted">
        <p className="flex items-center gap-2 font-medium text-fg">
          <FileText className="size-4 text-muted" aria-hidden /> No living spec
        </p>
        <p className="mt-1">There is no {v.specPath}: each worker relies on the handoff of the one before.</p>
      </div>
    )
  return (
    <div className="rounded-3xl border border-line bg-panel p-4">
      <p className="flex items-center gap-2 text-[14px] font-semibold">
        <FileText className="size-4 text-accent" aria-hidden /> Living spec
      </p>
      <p className={`${mono} text-[11px]`}>{v.specPath} · goes into every step's prompt</p>
      <pre className="mt-2.5 max-h-[320px] overflow-y-auto font-sans text-[13.5px] leading-6 whitespace-pre-wrap">{v.spec}</pre>
    </div>
  )
}

function QuestionsCard({ place, v, p }: { place: string; v: PipelineView; p: Pipeline }) {
  const bots = useBotList().map((b) => ({ id: b.config.id, name: b.config.name }))
  const [draft, setDraft] = useState<Record<string, string>>({})
  const open = v.questions.filter((q) => q.answer === undefined).length
  const name = (id: string) => {
    const n = p.nodes.find((x) => x.id === id)
    return n ? nodeName(n, bots) : id
  }
  const answer = (qid: string, a: string | null) => void usePipelines.getState().answer(place, p.id, qid, a)
  return (
    <div data-testid="questions" className="rounded-3xl border border-line bg-panel p-4">
      <p className="flex items-center gap-2 text-[14px] font-semibold">
        <MessageCircleQuestion className="size-4 text-accent" aria-hidden /> questions.md
        <span className={`rounded-full px-2 py-px text-[11.5px] font-medium ${open ? 'bg-[var(--del-bg)] text-[var(--del-fg)]' : 'bg-hover text-muted'}`}>{open ? `${open} blocking` : 'none open'}</span>
      </p>
      <p className={`${mono} text-[11px]`}>{v.questionsPath} · every question has a default</p>
      {v.questions.length === 0 && <p className="mt-2 text-[13.5px] text-muted">No questions: no step is waiting for an answer.</p>}
      <ul className="mt-2.5 space-y-2.5">
        {v.questions.map((q) => (
          <li key={q.id} className="rounded-2xl border border-line px-3 py-2.5">
            <p className="flex items-start gap-2 text-[13.5px] font-medium">
              <span className="font-mono text-[12px] text-muted">{q.id}</span>
              <span className="flex-1">{q.text}</span>
            </p>
            <p className="mt-1 text-[12.5px] text-muted">
              default: <span className="text-fg">{q.default}</span>
            </p>
            <p className="mt-0.5 text-[12px] text-muted">
              {q.answer !== undefined ? 'was blocking' : 'blocks'}: <span className="font-mono">{name(q.blocks)}</span>
            </p>
            {q.answer !== undefined ? (
              <p className="mt-1.5 flex items-center gap-1.5 text-[12.5px] text-[var(--add-fg)]">
                <Check className="size-3.5" aria-hidden /> {q.answer === q.default ? 'Kept the default' : `Answer: ${q.answer}`}
                {q.answeredAt && <span className="text-muted tabular-nums">· {clock(q.answeredAt)}</span>}
              </p>
            ) : (
              <form
                className="mt-2 flex flex-wrap items-center gap-1.5"
                onSubmit={(e) => {
                  e.preventDefault()
                  const a = draft[q.id]?.trim()
                  if (a) answer(q.id, a)
                }}
              >
                <input
                  value={draft[q.id] ?? ''}
                  onChange={(e) => setDraft((d) => ({ ...d, [q.id]: e.target.value }))}
                  placeholder="Your answer…"
                  aria-label={`Answer to ${q.id}`}
                  className="min-w-0 flex-1 rounded-full border border-line bg-bg px-3 py-1 text-[13px] outline-none focus-visible:border-[var(--ring)]"
                />
                <button type="submit" disabled={!draft[q.id]?.trim()} className={pill}>
                  Answer
                </button>
                <button type="button" onClick={() => answer(q.id, null)} className={pillSolid}>
                  Keep the default
                </button>
              </form>
            )}
          </li>
        ))}
      </ul>
    </div>
  )
}

/* ---------- T22e: the board's view toggle and the state history ---------- */

function ModeToggle({ mode, onMode }: { mode: BoardMode; onMode(m: BoardMode): void }) {
  const item = (m: BoardMode, label: string) => (
    <button
      type="button"
      data-testid={`board-mode-${m}`}
      aria-pressed={mode === m}
      onClick={() => onMode(m)}
      className={`rounded-full px-2.5 py-0.5 text-[12px] transition-colors duration-150 ${mode === m ? 'bg-fg text-bg' : 'text-muted hover:text-fg'}`}
    >
      {label}
    </button>
  )
  return (
    <span role="group" aria-label={L.boardView} className="inline-flex items-center gap-0.5 rounded-full border border-line p-0.5">
      {item('agents', L.agents)}
      <span className="text-muted" aria-hidden>
        ·
      </span>
      {item('states', L.states)}
    </span>
  )
}

function StateHistory({ p, model, items, legacy, onSelect }: { p: Pipeline; model: StateModel; items: HistoryItem[]; legacy: boolean; onSelect(id: string): void }) {
  const bots = useBotList().map((b) => ({ id: b.config.id, name: b.config.name }))
  return (
    <aside data-testid="state-history" className="rounded-3xl border border-line bg-panel p-4">
      <p className="text-[14px] font-semibold">{L.stateHistory}</p>
      {items.length === 0 ? (
        <p data-testid="state-history-empty" className="mt-1.5 text-[13px] text-muted">
          {legacy ? P.noStateRecorded : P.noStateHistory}
        </p>
      ) : (
        <ol className="mt-2 space-y-1.5">
          {items.map((h) => {
            const n = h.node ? p.nodes.find((x) => x.id === h.node) : undefined
            return (
              <li key={`${h.seq}-${h.to}`} data-testid="state-history-row" data-to={h.to} className="text-[12.5px] leading-5">
                <span className="text-muted tabular-nums">{clock(h.at)}</span>
                {n && (
                  <button type="button" onClick={() => onSelect(n.id)} className="ml-1.5 font-mono text-[12px] hover:underline">
                    {nodeName(n, bots)}
                  </button>
                )}
                {h.outcome && <span className="text-muted"> · {h.outcome}</span>}
                <span className="block text-[12px]">
                  {h.from ? <span className="text-muted">{stateLabel(model, h.from)} → </span> : null}
                  <span className="font-medium">{stateLabel(model, h.to)}</span>
                </span>
              </li>
            )
          })}
        </ol>
      )}
    </aside>
  )
}

/* ---------- The page ---------- */

function Bar({ value }: { value: number }) {
  return (
    <div className="h-1.5 overflow-hidden rounded-full bg-hover" role="progressbar" aria-valuenow={Math.round(value * 100)} aria-valuemin={0} aria-valuemax={100}>
      <div className="h-full rounded-full bg-[var(--run)] transition-[width] duration-300" style={{ width: `${Math.round(value * 100)}%` }} />
    </div>
  )
}

function elapsedMs(ms: number) {
  const s = Math.max(0, Math.floor(ms / 1000))
  if (s < 60) return `${s} s`
  const m = Math.floor(s / 60)
  if (m < 60) return `${m} min`
  return `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')} min`
}

export function PipelinePage({ place, id, runId, node }: { place: string; id: string; runId?: string; node?: string }) {
  const key = pipelineKey(place, id)
  const view = usePipelines((s) => s.views[key])
  const error = usePipelines((s) => s.viewErrors[key] ?? null)
  const notice = usePipelines((s) => s.notices[key] ?? null)
  const starting = usePipelines((s) => s.busy[key] ?? false)
  const api = usePipelines((s) => s.api)
  const bots = useBotList().map((b) => ({ id: b.config.id, name: b.config.name }))
  const source = useNodeSource(place)
  const origins = useAgentOrigins(place)
  const selId = runId ?? view?.current?.record.id ?? view?.runs[0]?.id
  const run = usePipelines((s) => (selId ? s.runs[selId] : undefined)) ?? null

  useEffect(() => {
    if (api) void usePipelines.getState().load(place, id)
  }, [api, place, id])
  useEffect(() => {
    if (api && selId && !usePipelines.getState().runs[selId]) void usePipelines.getState().loadRun(place, id, selId)
  }, [api, place, id, selId])

  const go = (patch: { run?: string; node?: string }) => useAgentic.getState().go(place, { type: 'pipeline', id, run: selId, node, ...patch })
  const select = (nid: string) => go({ node: nid === node ? undefined : nid })

  // T22e: the board's view and zoom (remembered per pipeline), the agent popover.
  const prefs = usePipelines((s) => s.boards[key])
  const mode: BoardMode = prefs?.mode ?? 'agents'
  const zoom = (prefs?.zoom ?? 100) / 100
  const onZoom = useCallback((z: number) => usePipelines.getState().setBoard(key, { zoom: Math.round(z * 100) }), [key])
  const [pop, setPop] = useState<{ id: string; el: HTMLElement } | null>(null)
  const [moved, setMoved] = useState(0)
  const onView = useCallback(() => setMoved((m) => m + 1), [])
  const frame = useRef<HTMLDivElement>(null)
  const closePop = useCallback(() => setPop(null), [])
  useEffect(() => setPop(null), [key, mode])

  if (!view) {
    return (
      <div className="flex h-full flex-col">
        <Header place={place} back />
        <Scroll>
          <p className="mt-10 text-center text-muted">{error ?? 'Reading the pipeline…'}</p>
        </Scroll>
      </div>
    )
  }
  const p = view.pipeline
  if (!p) {
    return (
      <div className="flex h-full flex-col">
        <Header place={place} back />
        <Scroll>
          <p role="alert" className="mt-10 rounded-2xl border border-line bg-bubble px-4 py-3 text-[13.5px]">
            {view.error ?? 'This pipeline cannot be read.'} <span className={mono}>{view.path}</span>
          </p>
        </Scroll>
      </div>
    )
  }
  const states = run?.record.nodes ?? {}
  const live = !!run?.live && run.record.status === 'running'
  const anyLive = !!view.current?.live && view.current.record.status === 'running'
  const order = orderOf(p)
  const selected = node ? p.nodes.find((n) => n.id === node) : undefined
  const steps = p.nodes.filter((n) => n.kind === 'step').length
  const gates = p.nodes.length - steps
  const dares = p.edges.filter((e) => e.kind === 'challenge').length
  const commands = p.nodes.flatMap((n) => (n.kind === 'gate' && n.schema === 'COMMAND' && n.command ? [n.command] : []))
  const edits = p.nodes.some((n) => n.kind === 'step' && n.access === 'edit')
  // A bot works with its own permissions: it can change files too, so commands wait for you.
  const writers = edits || p.nodes.some((n) => n.kind === 'step' && n.actor.type === 'bot')
  const invalid = view.issues.length > 0
  const startedMs = run ? Date.parse(run.record.startedAt) : 0
  const endedMs = run?.record.endedAt ? Date.parse(run.record.endedAt) : Date.now()
  const model = stateModel(p, bots)
  const history = stateHistory(p, run, model)
  const now = currentState(p, run, model)
  // A run that moved on before the pipeline declared states recorded none: nothing is highlighted.
  const legacy = run !== null && now === null
  const visited = new Set<string>(run && !legacy ? [model.initial, ...history.map((h) => h.to)] : [])
  // An agent's node opens its popover (toggles on a second click); a gate opens the Inspector.
  const onNode = (nid: string, el: HTMLElement) => {
    const n = p.nodes.find((x) => x.id === nid)
    if (!n) return
    if (n.kind === 'gate') {
      setPop(null)
      select(nid)
      return
    }
    setPop((cur) => (cur?.id === nid ? null : { id: nid, el }))
  }
  const popNode = pop ? (p.nodes.find((n) => n.id === pop.id && n.kind === 'step') as StepNode | undefined) : undefined
  const size = mode === 'states' ? statesSize(model) : boardSize(p)

  return (
    <div className="flex h-full flex-col" data-testid="pipeline-page" data-pipeline={p.id}>
      <Header place={place} back />
      <Scroll>
        <div className="flex flex-wrap items-start gap-4">
          <span className="grid size-12 shrink-0 place-items-center rounded-2xl bg-hover">
            <Workflow className="size-5 text-accent" aria-hidden />
          </span>
          <div className="min-w-0 flex-1">
            <h1 className="flex flex-wrap items-center gap-2 text-[26px] font-semibold tracking-tight">
              {p.name}
              <span className="rounded-full bg-hover px-2 py-0.5 text-[12px] font-medium text-muted">agentic cooperation</span>
            </h1>
            {p.goal && <p className="mt-1 text-[15px] leading-7 text-muted">{p.goal}</p>}
            <p className="text-[13.5px] text-muted">
              {p.trigger ? `Starts on: ${p.trigger} · ` : ''}
              {steps} {steps === 1 ? 'step' : 'steps'} · {gates} {gates === 1 ? 'gate' : 'gates'} · {dares} {dares === 1 ? 'challenge' : 'challenges'} · Cortex notary
              {edits ? ' · works in a worktree' : ''}
            </p>
            <p className={`${mono} mt-0.5`}>{view.path}</p>
          </div>
          <span className="flex flex-wrap items-center gap-1.5">
            <button type="button" onClick={() => useAgentic.getState().go(place, { type: 'read' })} className={pill}>
              <WandSparkles className="size-3.5" aria-hidden /> {L.readWithAI}
            </button>
            {anyLive && view.current ? (
              <button type="button" onClick={() => void usePipelines.getState().stop(view.current!.record.id)} className={`${pill} hover:!bg-[var(--del-bg)] hover:!text-[var(--del-fg)]`}>
                <Square className="size-3 fill-current" aria-hidden /> Stop
              </button>
            ) : (
              <ConfirmButton
                label={
                  <>
                    <Play className="size-3.5" aria-hidden /> Start
                  </>
                }
                question={T.runCommandsQuestion(commands, edits, !!writers)}
                confirmLabel="Start"
                needsConfirm={commands.length > 0}
                disabled={starting || invalid}
                onConfirm={() =>
                  void usePipelines
                    .getState()
                    .start(place, id)
                    .then((v) => v && go({ run: v.record.id, node: undefined }))
                }
                className={pillSolid}
              />
            )}
          </span>
        </div>

        {(notice || invalid) && (
          <div role="alert" className="mt-4 rounded-2xl border border-line bg-bubble px-4 py-2.5 text-[13px]">
            {notice && <p>{notice}</p>}
            {invalid && (
              <>
                <p className="font-medium">The pipeline cannot start:</p>
                <ul className="mt-1 list-disc pl-5">
                  {view.issues.map((i, n) => (
                    <li key={n}>{i.message}</li>
                  ))}
                </ul>
              </>
            )}
          </div>
        )}

        <Block
          title="Board"
          action={
            <span className="flex flex-wrap items-center gap-3">
              <ModeToggle mode={mode} onMode={(m) => usePipelines.getState().setBoard(key, { mode: m })} />
              {mode === 'agents' && <Legend />}
            </span>
          }
        >
          <div className="grid gap-3 xl:grid-cols-[minmax(0,1fr)_320px]">
            <div className="min-w-0">
              <div ref={frame} className="relative" data-board-mode={mode}>
                <ZoomBoard key={mode} width={size.width} height={size.height} zoom={zoom} onZoom={onZoom} onView={pop ? onView : undefined} testId={mode === 'states' ? 'states-board' : 'pipeline-board'}>
                  {mode === 'states' ? (
                    <StatesLayer p={p} model={model} current={now} visited={visited} onTransition={onNode} />
                  ) : (
                    <BoardLayer p={p} states={states} agents={view.agents} origins={origins} selected={node} onSelect={onNode} popover={pop?.id} />
                  )}
                </ZoomBoard>
                {pop && popNode && frame.current && (
                  <AgentPopover
                    place={place}
                    p={p}
                    n={popNode}
                    anchor={pop.el}
                    frame={frame.current}
                    run={run}
                    model={model}
                    reposition={moved}
                    onClose={closePop}
                    onMore={() => {
                      setPop(null)
                      go({ node: popNode.id })
                    }}
                  />
                )}
              </div>
              <p className="mt-1.5 px-1 text-[12px] text-muted">
                {mode === 'states' ? P.statesHint : P.boardAgentsHint} {P.boardZoomHint}
              </p>
              {view.warnings.length > 0 && (
                <div data-testid="state-warnings" className="mt-2 rounded-2xl border border-dashed border-line px-3 py-2 text-[12.5px] text-muted">
                  <p className="font-medium text-fg">{P.stateWarningsTitle}</p>
                  <ul className="mt-0.5 list-disc pl-5">
                    {view.warnings.map((w, i) => (
                      <li key={i}>{w.message}</li>
                    ))}
                  </ul>
                </div>
              )}
              {selected && <Inspector place={place} p={p} n={selected} run={run} onClose={() => go({ node: undefined })} />}
            </div>
            <NotaryPanel place={place} pipelineId={p.id} run={run} onSelect={select} />
          </div>
        </Block>

        <Block
          title={live ? 'Run in progress · timeline' : run ? 'Selected run · timeline' : 'Timeline'}
          action={
            live && run ? (
              <button type="button" onClick={() => void usePipelines.getState().stop(run.record.id)} className={`${pill} hover:!bg-[var(--del-bg)] hover:!text-[var(--del-fg)]`}>
                <Square className="size-3 fill-current" aria-hidden /> Stop
              </button>
            ) : undefined
          }
        >
          <div className={mode === 'states' ? 'grid gap-3 xl:grid-cols-[minmax(0,1fr)_320px]' : ''}>
          <div data-testid="timeline" className="rounded-3xl border border-line bg-panel p-4">
            <div className="mb-3 flex flex-wrap items-center gap-2.5 px-1">
              {run ? (
                <>
                  <RunChip status={run.record.status} />
                  <span className="text-[12.5px] text-muted">{starterLabel(run.record.startedBy, { bots })}</span>
                  {run.record.note && <span className="text-[12.5px] text-muted">· {run.record.note}</span>}
                  <span className="flex-1" />
                  <span className="text-[12.5px] text-muted tabular-nums">
                    {run.record.turnsUsed}/{run.record.maxTurns} turns · {elapsedMs(endedMs - startedMs)}
                  </span>
                </>
              ) : (
                <span className="text-[13px] text-muted">No runs yet: the pipeline has never started.</span>
              )}
            </div>
            {run && (
              <div className="mb-3 px-1">
                <Bar value={progressOf(p, states)} />
              </div>
            )}
            <ol className="relative space-y-0.5">
              {order.map((n, i) => {
                const r = states[n.id]
                const st = r?.state ?? 'pending'
                const src = source(n)
                return (
                  <li key={n.id} data-testid={`step-${n.id}`} data-state={st} className={`flex flex-wrap items-center gap-x-3 gap-y-1 rounded-2xl px-2 py-2 ${node === n.id ? 'bg-active' : st === 'gate' ? 'bg-[color-mix(in_oklab,var(--bot-amber)_8%,transparent)]' : ''}`}>
                    <span className="w-5 shrink-0 text-right font-mono text-[11.5px] text-muted tabular-nums">{i + 1}</span>
                    <span className="w-[150px] shrink-0">
                      <StateChip st={st} />
                    </span>
                    <button type="button" onClick={() => select(n.id)} title="Show on the board" className="min-w-0 flex-1 text-left hover:underline">
                      <span className={`block truncate text-[14px] ${n.kind === 'step' ? 'font-mono text-[13px] font-medium' : 'font-medium'}`}>
                        {n.kind === 'gate' && <DoorOpen className="mr-1 inline size-3.5 align-[-2px]" style={{ color: SCHEMA_TONE[n.schema] }} aria-hidden />}
                        {nodeName(n, bots)}
                        {n.kind === 'gate' && (
                          <span className="ml-1.5 font-sans text-[11.5px] font-normal text-muted">
                            {n.schema} · {ownerName(n.owner)}
                          </span>
                        )}
                      </span>
                      <span className="block truncate text-[12px] text-muted">{r?.note ?? (n.kind === 'gate' ? n.rule : n.role)}</span>
                    </button>
                    {src && (
                      <button type="button" onClick={src} className="text-[12px] text-muted hover:text-fg hover:underline">
                        source
                      </button>
                    )}
                    <span className="text-[12px] text-muted">{r?.executor ?? '—'}</span>
                    <span className="w-12 shrink-0 text-right text-[12px] text-muted tabular-nums">{clock(r?.startedAt)}</span>
                    {run && live && n.kind === 'gate' && st === 'gate' && <GateActions place={place} pipelineId={p.id} run={run} gate={n} />}
                  </li>
                )
              })}
            </ol>
          </div>
          {mode === 'states' && <StateHistory p={p} model={model} items={history} legacy={legacy} onSelect={select} />}
          </div>
        </Block>

        <div className="mt-8 grid gap-3 lg:grid-cols-2">
          <SpecCard v={view} />
          <QuestionsCard place={place} v={view} p={p} />
        </div>

        <Block title={`Latest runs · ${view.runs.length}`} hint="Every run lives in .cortex/pipelines/<id>/runs/: run.json, notary.jsonl and the handoffs.">
          {view.runs.length === 0 ? (
            <p className="rounded-2xl border border-dashed border-line px-4 py-3 text-[13.5px] text-muted">No runs yet.</p>
          ) : (
            <ul className="divide-y divide-line rounded-2xl border border-line bg-panel">
              {view.runs.map((r) => (
                <li key={r.id}>
                  <button
                    type="button"
                    aria-current={r.id === selId ? 'true' : undefined}
                    onClick={() => go({ run: r.id, node: undefined })}
                    className={`flex w-full items-center gap-3 px-4 py-2.5 text-left text-[13.5px] transition-colors duration-150 ${r.id === selId ? 'bg-active' : 'hover:bg-hover'}`}
                  >
                    <RunChip status={r.status} />
                    <span className="min-w-0 flex-1 truncate font-mono text-[12.5px]">{r.id}</span>
                    <span className="text-[12.5px] text-muted">{starterLabel(r.startedBy, { bots })}</span>
                    <span className="w-28 shrink-0 text-right text-[12.5px] text-muted">{when(r.startedAt)}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </Block>
      </Scroll>
    </div>
  )
}
