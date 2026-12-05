import { useEffect, useId, useMemo, useState, type ReactNode } from 'react'
import {
  Ban,
  Bot as BotIcon,
  Check,
  CircleAlert,
  DoorOpen,
  FileText,
  Link2,
  MessageCircleQuestion,
  Pencil,
  Plus,
  ScrollText,
  Square,
  Stamp,
  Store,
  Swords,
  Trash2,
  WandSparkles,
  Workflow,
  X,
} from 'lucide-react'
import * as D from '../data'
import * as A from '../agentic'
import { useStore } from '../store'
import { BotGlyph } from './Bots'
import { RunningDot } from './ui'
import { AgentsHeader, Bar, Block, mono, nodeName, pill, pillSolid, Scroll, short, StarterChip, StatusChip, useNow, usePipelineState, useSystem } from './Agentic'

/*
 * Le pipeline come cooperazione agentica: la lavagna (nodi, consegne, sfide, cancelli), il notaio a lato,
 * la linea del tempo del giro in corso, la specifica viva e questions.md. E «Leggi con l'AI», che deduce
 * una pipeline dagli agenti già presenti nel mock. Tutto finto e in memoria.
 */

/* ---------- Stati e toni ---------- */

const STATE_LABEL: Record<A.NodeState, string> = {
  done: 'fatto',
  running: 'in corso',
  gate: 'in attesa del cancello',
  blocked: 'bloccato',
  pending: 'da fare',
  rejected: 'respinto',
}

const STATE_TONE: Record<A.NodeState, string> = {
  done: 'bg-[var(--add-bg)] text-[var(--add-fg)]',
  running: 'bg-[color-mix(in_oklab,var(--run)_14%,transparent)] text-[var(--run)]',
  gate: 'bg-[color-mix(in_oklab,var(--bot-amber)_16%,transparent)] text-[var(--bot-amber)]',
  blocked: 'bg-[var(--del-bg)] text-[var(--del-fg)]',
  rejected: 'bg-[var(--del-bg)] text-[var(--del-fg)]',
  pending: 'bg-hover text-muted',
}

const NODE_BORDER: Record<A.NodeState, string> = {
  done: 'border-[color-mix(in_oklab,var(--run)_45%,transparent)]',
  running: 'border-[var(--run)] shadow-sm',
  gate: 'border-[var(--bot-amber)] shadow-[0_0_0_4px_color-mix(in_oklab,var(--bot-amber)_18%,transparent)]',
  blocked: 'border-dashed border-[var(--del-fg)]',
  rejected: 'border-[var(--del-fg)]',
  pending: 'border-line',
}

const SCHEMA_TONE: Record<A.GateSchema, string> = { HITL: 'var(--bot-amber)', HOTL: 'var(--bot-teal)', COMMAND: 'var(--bot-slate)' }
const SCHEMA_HINT: Record<A.GateSchema, string> = {
  HITL: 'decide una persona: senza il suo sì non si passa',
  HOTL: 'una persona guarda e può intervenire; altrimenti passa',
  COMMAND: 'decide un comando: passa se esce 0',
}

function StateChip({ st }: { st: A.NodeState }) {
  return (
    <span className={`inline-flex shrink-0 items-center gap-1 rounded-full px-2 py-px text-[11.5px] font-medium ${STATE_TONE[st]}`}>
      {st === 'running' && <span className="pulse-soft size-1.5 rounded-full bg-current" aria-hidden />}
      {STATE_LABEL[st]}
    </span>
  )
}

function SchemaChip({ schema }: { schema: A.GateSchema }) {
  const c = SCHEMA_TONE[schema]
  return (
    <span className="rounded-full px-1.5 py-px font-mono text-[10.5px] font-semibold" style={{ color: c, background: `color-mix(in oklab, ${c} 14%, transparent)` }} title={SCHEMA_HINT[schema]}>
      {schema}
    </span>
  )
}

const ownerName = (o: A.GateOwner) => (o.type === 'user' ? 'tu' : o.agentId)
/** «aspetta te», non «aspetta tu». */
const waitFor = (o: A.GateOwner) => (o.type === 'user' ? 'te' : o.agentId)

/** Dove porta un nodo: l'agente, il bot. Un cancello non ha una fonte: si apre nel riquadro. */
function useNodeSource(project: string) {
  const s = useStore()
  const sys = useSystem(project)
  return (n: A.PipeNode): (() => void) | undefined => {
    if (n.kind === 'gate') return undefined
    const a = n.actor
    if (a.type === 'bot') return s.bots.some((b) => b.id === a.botId) ? () => s.openBot(a.botId) : undefined
    return sys.agents.some((x) => x.id === a.agentId) ? () => s.go({ kind: 'agents', project, page: { type: 'agent', id: a.agentId } }) : undefined
  }
}

/* ---------- La lavagna ---------- */

const COLW = 158
const ROWH = 116
const NW = 136
const NH = 62
const GH = 52
const PAD = 20

type Box = { x: number; y: number; w: number; h: number }
type Pt = [number, number]

function boxOf(n: A.PipeNode): Box {
  const h = n.kind === 'gate' ? GH : NH
  return { x: PAD + n.col * COLW, y: PAD + n.row * ROWH + (NH - h) / 2, w: NW, h }
}

function cubic(p0: Pt, c1: Pt, c2: Pt, p3: Pt, t: number): Pt {
  const u = 1 - t
  const f = (i: 0 | 1) => u * u * u * p0[i] + 3 * u * u * t * c1[i] + 3 * u * t * t * c2[i] + t * t * t * p3[i]
  return [f(0), f(1)]
}

/** Le consegne vanno da lato a lato; le sfide escono dall'alto o dal basso, e quelle lunghe passano sotto. */
function route(e: A.PipeEdge, a: Box, b: Box, bottom: number) {
  const ac: Pt = [a.x + a.w / 2, a.y + a.h / 2]
  const bc: Pt = [b.x + b.w / 2, b.y + b.h / 2]
  let p0: Pt, p3: Pt, c1: Pt, c2: Pt
  if (e.kind === 'handoff') {
    const dx = bc[0] - ac[0]
    const dy = bc[1] - ac[1]
    if (Math.abs(dx) >= Math.abs(dy)) {
      const sx = Math.sign(dx) || 1
      p0 = [ac[0] + (sx * a.w) / 2, ac[1]]
      p3 = [bc[0] - (sx * b.w) / 2, bc[1]]
      const k = Math.max(24, Math.abs(p3[0] - p0[0]) / 2)
      c1 = [p0[0] + sx * k, p0[1]]
      c2 = [p3[0] - sx * k, p3[1]]
    } else {
      const sy = Math.sign(dy) || 1
      p0 = [ac[0], ac[1] + (sy * a.h) / 2]
      p3 = [bc[0], bc[1] - (sy * b.h) / 2]
      const k = Math.max(20, Math.abs(p3[1] - p0[1]) / 2)
      c1 = [p0[0], p0[1] + sy * k]
      c2 = [p3[0], p3[1] - sy * k]
    }
  } else if (Math.abs(bc[0] - ac[0]) <= COLW + 1) {
    const up = bc[1] <= ac[1]
    p0 = [ac[0] + 26, up ? a.y : a.y + a.h]
    p3 = [bc[0] + 26, up ? b.y + b.h : b.y]
    c1 = [p0[0] + 30, p0[1] + (up ? -22 : 22)]
    c2 = [p3[0] + 30, p3[1] + (up ? 22 : -22)]
  } else {
    p0 = [ac[0], a.y + a.h]
    p3 = [bc[0] + 24, b.y + b.h]
    c1 = [p0[0], bottom + 70]
    c2 = [p3[0], bottom]
  }
  return { d: `M${p0[0]},${p0[1]} C${c1[0]},${c1[1]} ${c2[0]},${c2[1]} ${p3[0]},${p3[1]}`, mid: cubic(p0, c1, c2, p3, 0.5) }
}

function Board({
  project,
  p,
  states,
  selected,
  onSelect,
}: {
  project: string
  p: A.Pipeline
  states: Record<string, A.NodeRun>
  selected?: string
  onSelect?: (id: string) => void
}) {
  const s = useStore()
  const sys = useSystem(project)
  const uid = useId().replace(/[^a-zA-Z0-9_-]/g, '')
  const byId = new Map(p.nodes.map((n) => [n.id, n]))
  const maxCol = Math.max(0, ...p.nodes.map((n) => n.col))
  const maxRow = Math.max(0, ...p.nodes.map((n) => n.row))
  const bottom = PAD + maxRow * ROWH + NH
  const longDare = p.edges.some((e) => e.kind === 'challenge' && byId.has(e.from) && byId.has(e.to) && Math.abs(byId.get(e.from)!.col - byId.get(e.to)!.col) > 1)
  const width = PAD * 2 + maxCol * COLW + NW + 30
  const height = bottom + (longDare ? 60 : 28)
  const edges = p.edges
    .filter((e) => byId.has(e.from) && byId.has(e.to))
    .map((e) => ({ e, ...route(e, boxOf(byId.get(e.from)!), boxOf(byId.get(e.to)!), bottom) }))
  const lit = (e: A.PipeEdge) => e.kind === 'handoff' && states[e.from]?.state === 'done'

  return (
    <div
      className="overflow-x-auto rounded-3xl border border-line bg-panel"
      style={{ backgroundImage: 'radial-gradient(color-mix(in oklab, var(--muted) 30%, transparent) 1px, transparent 1px)', backgroundSize: '16px 16px' }}
    >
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
              <path key={i} d={d} fill="none" stroke={lit(e) ? 'var(--run)' : 'color-mix(in oklab, var(--muted) 55%, transparent)'} strokeWidth={lit(e) ? 2 : 1.5} markerEnd={`url(#${lit(e) ? 'hl' : 'h'}-${uid})`} />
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
              title={`Sfida: ${e.from} → ${e.to} · ${e.label ?? ''}`}
            >
              <Swords className="size-3 shrink-0" aria-hidden /> <span className="truncate">{e.label ?? 'sfida'}</span>
            </span>
          ))}
        {p.nodes.map((n) => {
          const b = boxOf(n)
          const st = states[n.id]?.state ?? 'pending'
          const sel = selected === n.id
          const missing = n.kind === 'step' && n.actor.type !== 'bot' && !sys.agents.some((a) => a.id === (n.actor as { agentId: string }).agentId)
          const bot = n.kind === 'step' && n.actor.type === 'bot' ? s.bots.find((x) => x.id === (n.actor as { botId: string }).botId) : undefined
          return (
            <button
              key={n.id}
              type="button"
              onClick={() => onSelect?.(n.id)}
              disabled={!onSelect}
              aria-pressed={sel}
              title={missing ? 'Agente non trovato: forse il plugin è stato rimosso' : n.kind === 'gate' ? `${n.schema} · ${SCHEMA_HINT[n.schema]}` : n.role}
              className={`absolute z-20 flex flex-col justify-center border bg-panel px-2.5 text-left transition-[box-shadow,transform] duration-150 disabled:cursor-default ${
                n.kind === 'gate' ? 'rounded-xl border-2' : 'rounded-2xl'
              } ${NODE_BORDER[st]} ${missing ? '!border-dashed opacity-60' : ''} ${sel ? 'ring-2 ring-[var(--ring)] ring-offset-2 ring-offset-[var(--panel)]' : ''} ${onSelect ? 'hover:-translate-y-px hover:shadow-md' : ''}`}
              style={{ left: b.x, top: b.y, width: b.w, height: b.h }}
            >
              {st === 'gate' && (
                <span className="absolute -top-2.5 left-2 rounded-full bg-[var(--bot-amber)] px-1.5 py-px text-[10.5px] font-semibold text-white">aspetta {n.kind === 'gate' ? waitFor(n.owner) : ''}</span>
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
                    <span className="flex-1" />
                    <NodeMark st={st} />
                  </span>
                </>
              ) : (
                <>
                  <span className="flex items-center gap-1.5">
                    {bot ? <BotGlyph bare icon={bot.icon} color={bot.color} className="!size-3.5" /> : <BotIcon className={`size-3.5 shrink-0 ${n.actor.type === 'sub' ? 'text-muted' : 'text-accent'}`} aria-hidden />}
                    <span className="min-w-0 flex-1 truncate font-mono text-[12px] font-medium">{nodeName(n, s.bots)}</span>
                    <NodeMark st={st} />
                  </span>
                  <span className="mt-0.5 line-clamp-2 text-[11px] leading-[14px] text-muted">
                    {missing ? 'agente mancante' : n.actor.type === 'sub' ? `sotto-agente di ${n.actor.agentId}` : n.role}
                  </span>
                </>
              )}
            </button>
          )
        })}
      </div>
    </div>
  )
}

function NodeMark({ st }: { st: A.NodeState }) {
  if (st === 'done') return <Check className="size-3.5 shrink-0 text-[var(--run)]" aria-label="fatto" />
  if (st === 'running') return <RunningDot label="in corso" />
  if (st === 'blocked') return <Ban className="size-3.5 shrink-0 text-[var(--del-fg)]" aria-label="bloccato" />
  if (st === 'rejected') return <X className="size-3.5 shrink-0 text-[var(--del-fg)]" aria-label="respinto" />
  return null
}

function Legend() {
  return (
    <span className="flex flex-wrap items-center gap-x-4 gap-y-1 text-[12px] text-muted">
      <span className="inline-flex items-center gap-1.5">
        <span className="h-0.5 w-5 rounded bg-[color-mix(in_oklab,var(--muted)_60%,transparent)]" aria-hidden /> consegna
      </span>
      <span className="inline-flex items-center gap-1.5">
        <span className="w-5 border-t-2 border-dashed border-[var(--del-fg)]" aria-hidden /> sfida
      </span>
      <span className="inline-flex items-center gap-1">
        <DoorOpen className="size-3.5" aria-hidden /> cancello <SchemaChip schema="HITL" /> <SchemaChip schema="HOTL" /> <SchemaChip schema="COMMAND" />
      </span>
      <span className="inline-flex items-center gap-1">
        <span className="rounded-md border border-line px-1 font-mono text-[9.5px] font-semibold">IN</span>
        <span className="rounded-md border border-line px-1 font-mono text-[9.5px] font-semibold">ON</span> controlli sul passo
      </span>
    </span>
  )
}

/* ---------- Il notaio ---------- */

const NOTARY_TONE: Record<A.NotaryKind, string> = {
  passo: 'bg-hover text-muted',
  cancello: 'bg-[color-mix(in_oklab,var(--bot-amber)_16%,transparent)] text-[var(--bot-amber)]',
  sfida: 'bg-[var(--del-bg)] text-[var(--del-fg)]',
  richiesta: 'bg-[color-mix(in_oklab,var(--accent)_14%,transparent)] text-accent',
  dove: 'bg-[color-mix(in_oklab,var(--run)_14%,transparent)] text-[var(--run)]',
}

function whereNow(p: A.Pipeline, nodes: Record<string, A.NodeRun>, bots: D.Bot[]) {
  const pick = (st: A.NodeState) => p.nodes.filter((n) => nodes[n.id]?.state === st)
  const parts: string[] = []
  const run = pick('running')
  if (run.length) parts.push(`${run.map((n) => nodeName(n, bots)).join(', ')} in corso`)
  for (const g of pick('gate')) parts.push(`«${nodeName(g, bots)}» aspetta ${g.kind === 'gate' ? waitFor(g.owner) : ''}`)
  for (const b of pick('blocked')) parts.push(`${nodeName(b, bots)} bloccato${nodes[b.id]?.note ? ` (${nodes[b.id].note})` : ''}`)
  for (const r of pick('rejected')) parts.push(`«${nodeName(r, bots)}» respinto`)
  if (!parts.length) return p.nodes.every((n) => nodes[n.id]?.state === 'done') ? 'Fatto: tutti i passi sono chiusi.' : 'Nessun giro in corso.'
  return parts.join(' · ')
}

function NotaryPanel({
  project,
  p,
  log,
  nodes,
  live,
  onSelect,
}: {
  project: string
  p: A.Pipeline
  log: A.NotaryEntry[]
  nodes: Record<string, A.NodeRun>
  live: boolean
  onSelect(id: string): void
}) {
  const s = useStore()
  const sys = useSystem(project)
  if (!p.notary) {
    const installed = sys.agents.some((a) => a.id === 'AINotary')
    return (
      <aside className="rounded-3xl border border-dashed border-line p-4">
        <h3 className="flex items-center gap-2 text-[14px] font-semibold">
          <Stamp className="size-4 text-muted" aria-hidden /> Nessun notaio
        </h3>
        <p className="mt-1.5 text-[13px] leading-6 text-muted">
          Questa pipeline non tiene un registro: i passi non lasciano una traccia incatenata e nessuno dice «dove siamo».
          {installed ? ' AINotary è installato: aggiungilo alla pipeline.' : ' AINotary sta nel plugin ai-native.'}
        </p>
        {!installed && (
          <button type="button" onClick={() => s.go({ kind: 'agents', project, page: { type: 'market', market: 'foundry', plugin: 'ai-native' } })} className={`${pill} mt-2 -ml-2`}>
            <Store className="size-3.5" aria-hidden /> ai-native nel Marketplace
          </button>
        )}
      </aside>
    )
  }
  const sealed = A.seal([...p.notary.entries, ...log])
  return (
    <aside className="flex max-h-[640px] flex-col rounded-3xl border border-line bg-panel p-4">
      <div className="flex items-start gap-2">
        <Stamp className="mt-0.5 size-4 text-accent" aria-hidden />
        <div className="min-w-0 flex-1">
          <h3 className="text-[14px] font-semibold">
            {p.notary.agentId} <span className="font-normal text-muted">· il notaio, a lato</span>
          </h3>
          <p className={`truncate ${mono} text-[11px]`}>{short(p.notary.path, sys.root)}</p>
        </div>
      </div>
      <p className="mt-2 inline-flex items-center gap-1.5 text-[12px] text-[var(--add-fg)]">
        <Link2 className="size-3.5" aria-hidden /> catena integra · {sealed.length} voci
      </p>
      <div className="mt-3 rounded-2xl bg-[color-mix(in_oklab,var(--run)_7%,transparent)] px-3 py-2">
        <p className="text-[11px] font-semibold tracking-[0.08em] text-[var(--run)] uppercase">Dove siamo, adesso</p>
        <p className="mt-0.5 text-[13px] leading-5">{live ? whereNow(p, nodes, s.bots) : 'Nessun giro in corso.'}</p>
      </div>
      <ol className="-mx-1 mt-3 min-h-0 flex-1 space-y-1 overflow-y-auto px-1">
        {[...sealed].reverse().map((e) => (
          <li key={e.id}>
            <button
              type="button"
              disabled={!e.nodeId}
              onClick={() => e.nodeId && onSelect(e.nodeId)}
              className="block w-full rounded-xl px-2 py-1.5 text-left transition-colors duration-150 hover:bg-hover disabled:pointer-events-none"
            >
              <span className="flex items-center gap-1.5">
                <span className={`rounded-full px-1.5 py-px text-[10.5px] font-medium ${NOTARY_TONE[e.kind]}`}>{e.kind}</span>
                {e.verdict && (
                  <span className={`rounded-full px-1.5 py-px text-[10.5px] font-medium ${e.verdict === 'accettata' ? 'bg-[var(--add-bg)] text-[var(--add-fg)]' : 'bg-[var(--del-bg)] text-[var(--del-fg)]'}`}>{e.verdict}</span>
                )}
                <span className="flex-1" />
                <span className="text-[11px] text-muted tabular-nums">{D.clock(e.at)}</span>
              </span>
              <span className="mt-0.5 block text-[12.5px] leading-5">{e.text}</span>
              <span className="mt-0.5 block truncate font-mono text-[10.5px] text-muted" title={`hash ${e.hash} · precedente ${e.prev}`}>
                #{e.hash} ← {e.prev.slice(0, 6)}…
              </span>
            </button>
          </li>
        ))}
      </ol>
    </aside>
  )
}

/* ---------- Il riquadro del nodo scelto ---------- */

function Inspector({
  project,
  p,
  n,
  run,
  log,
  canDecide,
  onClose,
}: {
  project: string
  p: A.Pipeline
  n: A.PipeNode
  run?: A.NodeRun
  log: A.NotaryEntry[]
  canDecide: boolean
  onClose(): void
}) {
  const s = useStore()
  const sys = useSystem(project)
  const source = useNodeSource(project)(n)
  const st = run?.state ?? 'pending'
  const name = (id: string) => {
    const x = p.nodes.find((m) => m.id === id)
    return x ? nodeName(x, s.bots) : id
  }
  const from = p.edges.filter((e) => e.kind === 'handoff' && e.to === n.id).map((e) => name(e.from))
  const to = p.edges.filter((e) => e.kind === 'handoff' && e.from === n.id).map((e) => name(e.to))
  const dares = p.edges.filter((e) => e.kind === 'challenge' && (e.from === n.id || e.to === n.id))
  const entries = [...(p.notary?.entries ?? []), ...log].filter((e) => e.nodeId === n.id)
  const agent = n.kind === 'step' && n.actor.type !== 'bot' ? sys.agents.find((a) => a.id === (n.actor as { agentId: string }).agentId) : undefined
  const origin =
    n.kind === 'gate'
      ? `cancello ${n.schema} · ${SCHEMA_HINT[n.schema]}`
      : n.actor.type === 'bot'
        ? 'un bot di Cortex'
        : n.actor.type === 'sub'
          ? `sotto-agente di ${n.actor.agentId}`
          : agent?.plugin
            ? `plugin ${agent.plugin}`
            : agent
              ? short(agent.path, sys.root)
              : 'agente non trovato'
  return (
    <section className="fade-in mt-3 rounded-3xl border border-line bg-panel p-5">
      <div className="flex flex-wrap items-start gap-3">
        <span className="grid size-10 shrink-0 place-items-center rounded-2xl bg-hover">
          {n.kind === 'gate' ? <DoorOpen className="size-4" style={{ color: SCHEMA_TONE[n.schema] }} aria-hidden /> : <BotIcon className="size-4 text-accent" aria-hidden />}
        </span>
        <div className="min-w-0 flex-1">
          <h3 className="flex flex-wrap items-center gap-2 text-[17px] font-semibold tracking-tight">
            <span className={n.kind === 'step' ? 'font-mono text-[15px]' : ''}>{nodeName(n, s.bots)}</span>
            <StateChip st={st} />
            {n.kind === 'gate' && <SchemaChip schema={n.schema} />}
          </h3>
          <p className={`${mono} mt-0.5`}>{origin}</p>
        </div>
        {source && (
          <button type="button" onClick={source} className={pill}>
            {n.kind === 'step' && n.actor.type === 'bot' ? 'Apri il bot' : 'Apri l\'agente'}
          </button>
        )}
        <button type="button" onClick={onClose} aria-label="Chiudi il riquadro" className="grid size-8 place-items-center rounded-full text-muted transition-colors duration-150 hover:bg-hover hover:text-fg">
          <X className="size-4" aria-hidden />
        </button>
      </div>

      <div className="mt-4 grid gap-4 md:grid-cols-2">
        <dl className="space-y-1.5 text-[13.5px]">
          {n.kind === 'gate' ? (
            <>
              <InfoRow k="proprietario" v={ownerName(n.owner)} />
              <InfoRow k="regola" v={n.rule} />
              {n.command && <InfoRow k="comando" v={<span className="font-mono text-[12.5px]">$ {n.command}</span>} />}
            </>
          ) : (
            <>
              <InfoRow k="ruolo" v={n.role} />
              {n.checks?.map((c, i) => <InfoRow key={i} k={c.kind === 'IN' ? 'controllo IN' : 'controllo ON'} v={c.label} />)}
            </>
          )}
          <InfoRow k="riceve da" v={from.length ? from.join(', ') : '— parte da qui'} />
          <InfoRow k="consegna a" v={to.length ? to.join(', ') : '— finisce qui'} />
          {dares.map((e, i) => (
            <InfoRow key={i} k={e.from === n.id ? 'sfida' : 'è sfidato da'} v={<span className="text-[var(--del-fg)]">{e.from === n.id ? name(e.to) : name(e.from)} · {e.label}</span>} />
          ))}
        </dl>
        <div>
          <div className="flex flex-wrap items-center gap-2 text-[13px]">
            {run?.by ? <StarterChip by={run.by} project={project} /> : <span className="text-muted">nessuno ancora</span>}
            {run?.at && <span className="text-muted tabular-nums">· {D.clock(run.at)}</span>}
          </div>
          {run?.note && <p className="mt-1.5 text-[13px] text-muted">{run.note}</p>}
          {n.kind === 'gate' && st === 'gate' && (
            <GateActions project={project} p={p} n={n} disabled={!canDecide} className="mt-3" />
          )}
          {entries.length > 0 && (
            <ul className="mt-3 space-y-1 border-t border-line pt-2">
              {entries.map((e) => (
                <li key={e.id} className="text-[12.5px] leading-5 text-muted">
                  <span className="tabular-nums">{D.clock(e.at)}</span> · {e.text}
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </section>
  )
}

function InfoRow({ k, v }: { k: string; v: ReactNode }) {
  return (
    <div className="grid grid-cols-[110px_1fr] gap-2">
      <dt className="text-[12.5px] text-muted">{k}</dt>
      <dd className="min-w-0">{v}</dd>
    </div>
  )
}

function GateActions({ project, p, n, disabled, className = '' }: { project: string; p: A.Pipeline; n: A.PipeNode; disabled?: boolean; className?: string }) {
  const s = useStore()
  return (
    <span className={`inline-flex items-center gap-1.5 ${className}`}>
      <button
        type="button"
        disabled={disabled}
        onClick={(e) => {
          e.stopPropagation()
          s.decideGate(project, p.id, n.id, 'rejected')
        }}
        className={`${pill} hover:!bg-[var(--del-bg)] hover:!text-[var(--del-fg)]`}
      >
        <X className="size-3.5" aria-hidden /> Respingi
      </button>
      <button
        type="button"
        disabled={disabled}
        onClick={(e) => {
          e.stopPropagation()
          s.decideGate(project, p.id, n.id, 'approved')
        }}
        className={`${pillSolid} disabled:pointer-events-none disabled:opacity-40`}
      >
        <Check className="size-3.5" aria-hidden /> Approva
      </button>
    </span>
  )
}

/* ---------- Specifica viva e questions.md ---------- */

function SpecCard({ p, root }: { p: A.Pipeline; root: string }) {
  if (!p.spec)
    return (
      <div className="rounded-3xl border border-dashed border-line p-4 text-[13.5px] text-muted">
        <p className="flex items-center gap-2 font-medium text-fg">
          <FileText className="size-4 text-muted" aria-hidden /> Nessuna specifica viva
        </p>
        <p className="mt-1">Nessun agente tiene una spec.md per questa pipeline: chi lavora si basa sulla consegna di chi viene prima.</p>
      </div>
    )
  return (
    <div className="rounded-3xl border border-line bg-panel p-4">
      <p className="flex items-center gap-2 text-[14px] font-semibold">
        <FileText className="size-4 text-accent" aria-hidden /> Specifica viva
      </p>
      <p className={`${mono} text-[11px]`}>
        {short(p.spec.path, root)} · aggiornata da {p.spec.by} alle {D.clock(p.spec.updated)}
      </p>
      <ul className="mt-2.5 space-y-1.5 text-[13.5px] leading-6">
        {p.spec.lines.map((l, i) => (
          <li key={i} className="flex gap-2">
            <span className="mt-2.5 size-1 shrink-0 rounded-full bg-muted" aria-hidden />
            {l}
          </li>
        ))}
      </ul>
    </div>
  )
}

function QuestionsCard({ project, p, questions, root }: { project: string; p: A.Pipeline; questions: A.Question[]; root: string }) {
  const s = useStore()
  const [draft, setDraft] = useState<Record<string, string>>({})
  const open = questions.filter((q) => !q.answer).length
  const name = (id: string) => {
    const n = p.nodes.find((x) => x.id === id)
    return n ? nodeName(n, s.bots) : id
  }
  return (
    <div className="rounded-3xl border border-line bg-panel p-4">
      <p className="flex items-center gap-2 text-[14px] font-semibold">
        <MessageCircleQuestion className="size-4 text-accent" aria-hidden /> questions.md
        <span className={`rounded-full px-2 py-px text-[11.5px] font-medium ${open ? 'bg-[var(--del-bg)] text-[var(--del-fg)]' : 'bg-hover text-muted'}`}>{open ? `${open} bloccanti` : 'nessuna aperta'}</span>
      </p>
      {p.questionsPath && <p className={`${mono} text-[11px]`}>{short(p.questionsPath, root)} · ogni domanda ha un default</p>}
      {questions.length === 0 && <p className="mt-2 text-[13.5px] text-muted">Nessuna domanda: nessun passo aspetta una risposta.</p>}
      <ul className="mt-2.5 space-y-2.5">
        {questions.map((q) => (
          <li key={q.id} className="rounded-2xl border border-line px-3 py-2.5">
            <p className="flex items-start gap-2 text-[13.5px] font-medium">
              <span className="font-mono text-[12px] text-muted">{q.id}</span>
              <span className="flex-1">{q.text}</span>
            </p>
            <p className="mt-1 text-[12.5px] text-muted">
              default: <span className="text-fg">{q.default}</span>
            </p>
            <p className="mt-0.5 text-[12px] text-muted">
              {q.answer ? 'bloccava' : 'blocca'}: <span className="font-mono">{name(q.blocks)}</span>
            </p>
            {q.answer ? (
              <p className="mt-1.5 flex items-center gap-1.5 text-[12.5px] text-[var(--add-fg)]">
                <Check className="size-3.5" aria-hidden /> {q.answer === q.default ? 'Tenuto il default' : `Risposta: ${q.answer}`}
                {q.answeredAt && <span className="text-muted tabular-nums">· {D.clock(q.answeredAt)}</span>}
              </p>
            ) : (
              <form
                className="mt-2 flex flex-wrap items-center gap-1.5"
                onSubmit={(e) => {
                  e.preventDefault()
                  if (draft[q.id]?.trim()) s.answerQuestion(project, p.id, q.id, draft[q.id])
                }}
              >
                <input
                  value={draft[q.id] ?? ''}
                  onChange={(e) => setDraft((d) => ({ ...d, [q.id]: e.target.value }))}
                  placeholder="La tua risposta…"
                  aria-label={`Risposta a ${q.id}`}
                  className="min-w-0 flex-1 rounded-full border border-line bg-bg px-3 py-1 text-[13px] outline-none focus-visible:border-[var(--ring)]"
                />
                <button type="submit" disabled={!draft[q.id]?.trim()} className={pill}>
                  Rispondi
                </button>
                <button type="button" onClick={() => s.answerQuestion(project, p.id, q.id, q.default)} className={pillSolid}>
                  Tieni il default
                </button>
              </form>
            )}
          </li>
        ))}
      </ul>
    </div>
  )
}

/* ---------- La pagina di una pipeline ---------- */

export function PipelineView({ project, id, run, node }: { project: string; id: string; run?: string; node?: string }) {
  const sys = useSystem(project)
  const p = sys.pipelines.find((x) => x.id === id)
  if (!p)
    return (
      <div className="flex h-full flex-col">
        <AgentsHeader project={project} crumbs={[{ label: id }]} />
        <Scroll>
          <p className="mt-10 text-center text-muted">Questa pipeline non c'è.</p>
        </Scroll>
      </div>
    )
  return <PipelinePage project={project} p={p} run={run} node={node} root={sys.root} />
}

function PipelinePage({ project, p, run, node, root }: { project: string; p: A.Pipeline; run?: string; node?: string; root: string }) {
  const s = useStore()
  const now = useNow()
  const source = useNodeSource(project)
  const { running, past, live, derived } = usePipelineState(project, p)
  const dec = s.pipeDecisions[`${project}:${p.id}`]
  const curLive = p.current ? live.find((r) => r.id === p.current!.runId) : undefined
  const selId = run ?? running?.id ?? past[0]?.id
  const isCurrent = !!curLive && selId === curLive.id
  const selPast = isCurrent ? undefined : past.find((r) => r.id === selId)
  const nodes: Record<string, A.NodeRun> = isCurrent ? derived.nodes : selPast ? A.pastStates(p, selPast) : {}
  const canDecide = isCurrent && curLive?.status === 'running'
  const order = A.timelineOf(p, nodes)
  const selected = node ? p.nodes.find((n) => n.id === node) : undefined
  const go = (patch: { run?: string; node?: string }) => s.go({ kind: 'agents', project, page: { type: 'pipeline', id: p.id, run: selId, node, ...patch } })
  const select = (nid: string) => go({ node: nid === node ? undefined : nid })
  const runs = [...live.filter((r) => r.status === 'running').map((r) => ({ ...A.asPast(r), status: 'running' as A.RunStatus })), ...past]
  const gates = p.nodes.filter((n) => n.kind === 'gate').length
  const dares = p.edges.filter((e) => e.kind === 'challenge').length
  const status: A.RunStatus | undefined = isCurrent ? curLive!.status : selPast?.status
  const by = isCurrent ? curLive!.by : selPast?.by

  return (
    <div className="flex h-full flex-col">
      <AgentsHeader project={project} crumbs={[{ label: p.name }]} />
      <Scroll wider>
        <div className="flex flex-wrap items-start gap-4">
          <span className="grid size-12 shrink-0 place-items-center rounded-2xl bg-hover">
            <Workflow className="size-5 text-accent" aria-hidden />
          </span>
          <div className="min-w-0 flex-1">
            <h1 className="flex flex-wrap items-center gap-2 text-[26px] font-semibold tracking-tight">
              {p.name}
              <span className="rounded-full bg-hover px-2 py-0.5 text-[12px] font-medium text-muted">cooperazione agentica</span>
              {p.proposed && <span className="rounded-full bg-[color-mix(in_oklab,var(--accent)_14%,transparent)] px-2 py-0.5 text-[12px] font-medium text-accent">da «Leggi con l'AI»</span>}
            </h1>
            <p className="mt-1 text-[15px] leading-7 text-muted">{p.goal}</p>
            <p className="text-[13.5px] text-muted">
              Parte con: {p.trigger} · {p.nodes.length - gates} passi · {gates} cancelli · {dares} sfide{p.notary ? ` · notaio ${p.notary.agentId}` : ''}
            </p>
            <p className={`${mono} mt-0.5`}>{p.path}</p>
          </div>
          <button type="button" onClick={() => s.go({ kind: 'agents', project, page: { type: 'read' } })} className={pill}>
            <WandSparkles className="size-3.5" aria-hidden /> Leggi con l'AI
          </button>
        </div>

        <Block title="Lavagna" action={<Legend />}>
          <div className="grid gap-3 xl:grid-cols-[minmax(0,1fr)_320px]">
            <div className="min-w-0">
              <Board project={project} p={p} states={nodes} selected={node} onSelect={select} />
              <p className="mt-1.5 px-1 text-[12px] text-muted">Clic su un nodo: chi è, cosa riceve e consegna, chi lo sfida. Le frecce verdi sono consegne già fatte.</p>
              {selected && <Inspector project={project} p={p} n={selected} run={nodes[selected.id]} log={isCurrent ? (dec?.log ?? []) : []} canDecide={canDecide} onClose={() => go({ node: undefined })} />}
            </div>
            <NotaryPanel project={project} p={p} log={dec?.log ?? []} nodes={derived.nodes} live={!!curLive && curLive.status === 'running'} onSelect={select} />
          </div>
        </Block>

        <Block
          title={isCurrent && status === 'running' ? 'Giro in corso · linea del tempo' : selPast ? 'Giro scelto · linea del tempo' : 'Linea del tempo'}
          action={
            isCurrent &&
            status === 'running' && (
              <button type="button" onClick={() => s.stopRun(curLive!.id)} className={`${pill} hover:!bg-[var(--del-bg)] hover:!text-[var(--del-fg)]`}>
                <Square className="size-3 fill-current" aria-hidden /> Ferma
              </button>
            )
          }
        >
          <div className="rounded-3xl border border-line bg-panel p-4">
            <div className="mb-3 flex flex-wrap items-center gap-2.5 px-1">
              {status ? <StatusChip status={status} /> : <span className="text-[13px] text-muted">Nessun giro ancora: la pipeline non è mai partita.</span>}
              {by && (
                <>
                  <span className="text-[12.5px] text-muted">avviato da</span>
                  <StarterChip by={by} project={project} />
                </>
              )}
              <span className="flex-1" />
              {isCurrent && curLive && <span className="text-[12.5px] text-muted tabular-nums">{A.elapsed((curLive.status === 'running' ? now : (curLive.endedAt ?? now)) - curLive.startedAt)}</span>}
              {selPast && <span className="text-[12.5px] text-muted tabular-nums">{A.elapsed(selPast.ms)}</span>}
            </div>
            {(isCurrent || selPast) && (
              <div className="mb-3 px-1">
                <Bar value={A.progressOf(p, nodes)} />
              </div>
            )}
            <ol className="relative space-y-0.5">
              {order.map((n, i) => {
                const r = nodes[n.id]
                const st = r?.state ?? 'pending'
                const src = source(n)
                return (
                  <li key={n.id} className={`flex flex-wrap items-center gap-x-3 gap-y-1 rounded-2xl px-2 py-2 ${node === n.id ? 'bg-active' : st === 'gate' ? 'bg-[color-mix(in_oklab,var(--bot-amber)_8%,transparent)]' : ''}`}>
                    <span className="w-5 shrink-0 text-right font-mono text-[11.5px] text-muted tabular-nums">{i + 1}</span>
                    <span className="w-[150px] shrink-0">
                      <StateChip st={st} />
                    </span>
                    <button
                      type="button"
                      onClick={src ?? (() => select(n.id))}
                      title={src ? 'Vai alla fonte' : 'Mostra sulla lavagna'}
                      className="min-w-0 flex-1 text-left hover:underline"
                    >
                      <span className={`block truncate text-[14px] ${n.kind === 'step' ? 'font-mono text-[13px] font-medium' : 'font-medium'}`}>
                        {n.kind === 'gate' && <DoorOpen className="mr-1 inline size-3.5 align-[-2px]" style={{ color: SCHEMA_TONE[n.schema] }} aria-hidden />}
                        {nodeName(n, s.bots)}
                        {n.kind === 'gate' && <span className="ml-1.5 font-sans text-[11.5px] font-normal text-muted">{n.schema} · {ownerName(n.owner)}</span>}
                      </span>
                      <span className="block truncate text-[12px] text-muted">{r?.note ?? (n.kind === 'gate' ? n.rule : n.role)}</span>
                    </button>
                    {r?.by ? <StarterChip by={r.by} project={project} /> : <span className="text-[12px] text-muted">—</span>}
                    <span className="w-12 shrink-0 text-right text-[12px] text-muted tabular-nums">{r?.at ? D.clock(r.at) : ''}</span>
                    {n.kind === 'gate' && st === 'gate' && <GateActions project={project} p={p} n={n} disabled={!canDecide} />}
                  </li>
                )
              })}
            </ol>
          </div>
        </Block>

        <div className="mt-8 grid gap-3 lg:grid-cols-2">
          <SpecCard p={p} root={root} />
          <QuestionsCard project={project} p={p} questions={derived.questions} root={root} />
        </div>

        <Block title={`Ultimi giri · ${runs.length}`}>
          {runs.length === 0 ? (
            <p className="rounded-2xl border border-dashed border-line px-4 py-3 text-[13.5px] text-muted">Ancora nessun giro.</p>
          ) : (
            <ul className="divide-y divide-line rounded-2xl border border-line bg-panel">
              {runs.map((r) => (
                <li key={r.id}>
                  <div
                    role="button"
                    tabIndex={0}
                    aria-current={r.id === selId ? 'true' : undefined}
                    onClick={() => go({ run: r.id, node: undefined })}
                    onKeyDown={(e) => e.key === 'Enter' && go({ run: r.id, node: undefined })}
                    className={`flex cursor-pointer items-center gap-3 px-4 py-2.5 text-[13.5px] transition-colors duration-150 ${r.id === selId ? 'bg-active' : 'hover:bg-hover'}`}
                  >
                    <StatusChip status={r.status} />
                    <span className="min-w-0 flex-1 truncate">{r.title ?? p.name}</span>
                    <StarterChip by={r.by} project={project} />
                    <span className="w-24 shrink-0 text-right text-[12.5px] text-muted tabular-nums">{r.status === 'running' ? A.elapsed(now - r.at) : A.elapsed(r.ms)}</span>
                    <span className="w-28 shrink-0 text-right text-[12.5px] text-muted">{now - r.at < 90_000 ? 'adesso' : `${D.relDay(r.at)}, ${D.clock(r.at)}`}</span>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </Block>
      </Scroll>
    </div>
  )
}

/* ---------- «Leggi con l'AI» ---------- */

export function ReadView({ project }: { project: string }) {
  const s = useStore()
  const sys = useSystem(project)
  const reading = useMemo(() => A.readWithAI(sys), [sys])
  const [shown, setShown] = useState(0)
  const [draft, setDraft] = useState<A.Pipeline | undefined>(reading.proposal)
  const [editing, setEditing] = useState(false)
  const [allInv, setAllInv] = useState(false)
  const [add, setAdd] = useState('')

  // La lettura «scorre» un file alla volta; poi compare il risultato.
  useEffect(() => {
    setShown(0)
    setDraft(reading.proposal)
    setEditing(false)
    if (!reading.read.length) return
    const t = setInterval(() => setShown((n) => Math.min(reading.read.length, n + 1)), 120)
    return () => clearInterval(t)
  }, [reading])

  const done = shown >= reading.read.length
  const accepted = draft ? sys.pipelines.some((x) => x.id === draft.id) : false
  const inv = allInv ? reading.inventory : reading.inventory.slice(0, 6)
  const inDraft = draft ? A.agentsIn(draft) : []
  const addable = sys.agents.filter((a) => !inDraft.includes(a.id))
  const toAgent = (id: string) => s.go({ kind: 'agents', project, page: { type: 'agent', id } })

  return (
    <div className="flex h-full flex-col">
      <AgentsHeader project={project} crumbs={[{ label: 'Leggi con l\'AI' }]} />
      <Scroll wider>
        <div className="flex flex-wrap items-start gap-4">
          <span className="grid size-12 shrink-0 place-items-center rounded-2xl bg-[color-mix(in_oklab,var(--accent)_12%,transparent)]">
            <WandSparkles className="size-5 text-accent" aria-hidden />
          </span>
          <div className="min-w-0 flex-1">
            <h1 className="text-[26px] font-semibold tracking-tight">Leggi con l'AI · {project}</h1>
            <p className="mt-1 max-w-[760px] text-[15px] leading-7 text-muted">
              Un'AI finta legge agenti, plugin e script già presenti in questa cartella, fa l'inventario di ogni agente e deduce come potrebbero cooperare. Nessun disco, nessuna rete; gli id restano
              quelli che ci sono.
            </p>
          </div>
        </div>

        <Block title={done ? `Letti ${reading.read.length} file` : `Sto leggendo… ${shown}/${reading.read.length}`}>
          {reading.read.length === 0 ? (
            <p className="rounded-2xl border border-dashed border-line px-4 py-3 text-[13.5px] text-muted">Niente da leggere: in questa cartella non ci sono istruzioni, agenti, plugin né script.</p>
          ) : (
            <pre className="max-h-[180px] overflow-y-auto rounded-2xl bg-term px-4 py-3 font-mono text-[12px] leading-6 text-muted">
              {reading.read.slice(0, shown).map((f, i) => (
                <span key={i} className="fade-in block">
                  <span className="text-[var(--run)]">✓</span> {f}
                </span>
              ))}
              {!done && <span className="pulse-soft block">… {reading.read[shown]}</span>}
            </pre>
          )}
        </Block>

        {done && (
          <div className="view-enter">
            <Block title={`Inventario · ${reading.inventory.length} agenti`} hint="Ruolo, dati che legge, strumenti, chi lo avvia, cosa consegna.">
              {reading.inventory.length === 0 ? (
                <p className="rounded-2xl border border-dashed border-line px-4 py-3 text-[13.5px] text-muted">Inventario vuoto.</p>
              ) : (
                <>
                  <ul className="grid gap-2.5 md:grid-cols-2 xl:grid-cols-3">
                    {inv.map((x) => (
                      <li key={x.id} className="item-enter rounded-2xl border border-line bg-panel px-4 py-3">
                        <button type="button" onClick={() => toAgent(x.id)} className="font-mono text-[13.5px] font-medium hover:underline">
                          {x.name}
                        </button>
                        <p className={`truncate ${mono} text-[11px]`}>{x.origin}</p>
                        <dl className="mt-2 space-y-1 text-[12.5px]">
                          <InfoRow k="ruolo" v={x.role} />
                          <InfoRow k="dati" v={x.data} />
                          <InfoRow k="strumenti" v={<span className="font-mono text-[11.5px]">{x.tools}</span>} />
                          <InfoRow k="chi lo avvia" v={x.trigger} />
                          <InfoRow k="consegna" v={x.output} />
                        </dl>
                      </li>
                    ))}
                  </ul>
                  {reading.inventory.length > 6 && (
                    <button type="button" onClick={() => setAllInv((v) => !v)} className={`${pill} mt-2`}>
                      {allInv ? 'Meno' : `Tutti e ${reading.inventory.length}`}
                    </button>
                  )}
                </>
              )}
            </Block>

            {!draft ? (
              <Block title="Pipeline proposta">
                <div className="rounded-3xl border border-dashed border-line p-5">
                  <p className="text-[15px] font-medium">Nessuna proposta</p>
                  <p className="mt-1 max-w-[640px] text-[14px] leading-6 text-muted">{reading.note || 'Ho chiuso la proposta.'}</p>
                  <div className="mt-3 flex flex-wrap gap-2">
                    <button type="button" onClick={() => s.go({ kind: 'agents', project, page: { type: 'market', market: 'foundry', plugin: 'ai-native' } })} className={pill}>
                      <Store className="size-3.5" aria-hidden /> ai-native nel Marketplace
                    </button>
                    <button type="button" onClick={() => s.go({ kind: 'agents', project })} className={pill}>
                      Torna alla mappa
                    </button>
                  </div>
                </div>
              </Block>
            ) : (
              <Block
                title="Pipeline proposta"
                action={
                  accepted ? (
                    <button type="button" onClick={() => s.go({ kind: 'agents', project, page: { type: 'pipeline', id: draft.id } })} className={pillSolid}>
                      Già accettata · Apri
                    </button>
                  ) : (
                    <span className="flex items-center gap-1.5">
                      <button type="button" onClick={() => setDraft(undefined)} className={`${pill} hover:!bg-[var(--del-bg)] hover:!text-[var(--del-fg)]`}>
                        <X className="size-3.5" aria-hidden /> Scarta
                      </button>
                      <button type="button" onClick={() => setEditing((v) => !v)} aria-pressed={editing} className={`${pill} ${editing ? '!bg-active !text-fg' : ''}`}>
                        <Pencil className="size-3.5" aria-hidden /> {editing ? 'Fatto' : 'Modifica'}
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          s.acceptPipeline(project, draft)
                          s.go({ kind: 'agents', project, page: { type: 'pipeline', id: draft.id } })
                        }}
                        className={pillSolid}
                      >
                        <Check className="size-3.5" aria-hidden /> Accetta
                      </button>
                    </span>
                  )
                }
              >
                <div className="rounded-3xl border border-[color-mix(in_oklab,var(--accent)_30%,transparent)] bg-[color-mix(in_oklab,var(--accent)_4%,var(--bg))] p-4">
                  {reading.note && <p className="mb-2 text-[13.5px] text-muted">{reading.note}</p>}
                  {editing ? (
                    <input
                      value={draft.name}
                      onChange={(e) => setDraft({ ...draft, name: e.target.value })}
                      aria-label="Nome della pipeline"
                      className="w-full max-w-[560px] rounded-xl border border-line bg-panel px-3 py-1.5 text-[18px] font-semibold tracking-tight outline-none focus-visible:border-[var(--ring)]"
                    />
                  ) : (
                    <h2 className="text-[18px] font-semibold tracking-tight">{draft.name}</h2>
                  )}
                  <p className="mt-0.5 text-[14px] text-muted">{draft.goal}</p>
                  <p className={`${mono} mt-0.5 text-[11px]`}>
                    {short(draft.path, sys.root)} · {draft.nodes.filter((n) => n.kind === 'step').length} passi · {draft.nodes.filter((n) => n.kind === 'gate').length} cancelli ·{' '}
                    {draft.edges.filter((e) => e.kind === 'challenge').length} sfide{draft.notary ? ` · notaio ${draft.notary.agentId}` : ' · senza notaio'}
                  </p>
                  <div className="mt-3">
                    <Board project={project} p={draft} states={{}} />
                  </div>
                  {editing && (
                    <div className="fade-in mt-3 rounded-2xl border border-line bg-panel p-3">
                      <p className="text-[12.5px] text-muted">Togli un passo (le consegne si ricuciono) o aggiungine uno in coda. Solo in memoria, prima di accettare.</p>
                      <ul className="mt-2 flex flex-wrap gap-1.5">
                        {A.orderOf(draft).map((n) => (
                          <li key={n.id} className="inline-flex items-center gap-1 rounded-full border border-line py-0.5 pr-1 pl-2.5 text-[12.5px]">
                            <span className={n.kind === 'step' ? 'font-mono' : ''}>{nodeName(n, s.bots)}</span>
                            <button
                              type="button"
                              disabled={draft.nodes.length <= 1}
                              onClick={() => setDraft(A.withoutNode(draft, n.id))}
                              aria-label={`Togli ${nodeName(n, s.bots)}`}
                              className="grid size-5 place-items-center rounded-full text-muted transition-colors duration-150 hover:bg-[var(--del-bg)] hover:text-[var(--del-fg)] disabled:opacity-30"
                            >
                              <Trash2 className="size-3" aria-hidden />
                            </button>
                          </li>
                        ))}
                      </ul>
                      <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
                        <select value={add} onChange={(e) => setAdd(e.target.value)} aria-label="Agente da aggiungere" className="rounded-full border border-line bg-bg px-3 py-1 text-[13px]">
                          <option value="">Aggiungi un passo…</option>
                          {addable.map((a) => (
                            <option key={a.id} value={a.id}>
                              {a.name}
                            </option>
                          ))}
                        </select>
                        <button
                          type="button"
                          disabled={!add}
                          onClick={() => {
                            const a = sys.agents.find((x) => x.id === add)
                            if (a) setDraft(A.withStep(draft, a.id, a.description))
                            setAdd('')
                          }}
                          className={pill}
                        >
                          <Plus className="size-3.5" aria-hidden /> Aggiungi in coda
                        </button>
                        <span className="flex-1" />
                        <button type="button" onClick={() => setDraft(reading.proposal)} className={pill}>
                          Ripristina la proposta
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              </Block>
            )}

            {reading.weaknesses.length > 0 && (
              <Block title={`Debolezze trovate · ${reading.weaknesses.length}`}>
                <ul className="space-y-1.5 rounded-3xl border border-line bg-panel p-4">
                  {reading.weaknesses.map((w, i) => (
                    <li key={i} className="flex items-start gap-2 text-[13.5px] leading-6">
                      <CircleAlert className="mt-1 size-3.5 shrink-0 text-[var(--del-fg)]" aria-hidden />
                      {w}
                    </li>
                  ))}
                </ul>
              </Block>
            )}

            <p className="mt-6 flex items-center gap-1.5 text-[12.5px] text-muted">
              <ScrollText className="size-3.5" aria-hidden /> Lettura simulata: niente è stato letto dal disco. Rileggere dà lo stesso risultato finché non cambi agenti o plugin.
            </p>
          </div>
        )}
      </Scroll>
    </div>
  )
}
