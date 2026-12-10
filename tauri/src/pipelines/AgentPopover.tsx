// T22e (I20): the popover of an agent node on the pipeline board. Anchored to the node (or to the
// transition in the States view); Esc and a click outside close it; focus is trapped inside and goes
// back to the node. Content from the agent's file (frontmatter: description, model, tools, MCP) via the
// folder's map, or from the bot (`bot.json`: platform, model, permission mode); the node's role in this
// pipeline (input and output states, gates it feeds) and, for the selected run, its state, times and
// last notary entries. «More details» opens the side Inspector.

import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { Bot as BotIcon, X } from 'lucide-react'
import type { BotConfig, NodeState, Pipeline, Provider, RunView, StepNode } from '../ipc/types'
import { detailKey, useAgentic } from '../state/agentic'
import { useBotList } from '../state/bots'
import { useApp } from '../state/store'
import { MODE_LABEL } from '../bots/model'
import { PLATFORM_LABEL } from '../agentic/AgenticPane'
import { L, P } from '../ui/labels'
import { nodeName } from './layout'
import { nodeStates, stateLabel, type StateModel } from './states'
import { splitPath } from '../ui/platform'

const PROVIDER_LABEL: Record<Provider, string> = { claude: 'Claude Code', codex: 'Codex', qwen: 'Qwen Code', grok: 'Grok' }
const NODE_STATE: Record<NodeState, string> = { pending: 'to do', running: 'running', gate: 'waiting at the gate', blocked: 'blocked', done: 'done', rejected: 'rejected', failed: 'failed' }

/** MCP servers named by an agent: the `mcp__<server>__<tool>` tools and the `mcpServers` frontmatter key. */
export function mcpOf(tools: string[], field?: string): string[] {
  const out = tools.flatMap((t) => (t.startsWith('mcp__') ? [t.slice(5).split('__')[0]] : []))
  if (field)
    out.push(
      ...field
        .replace(/[[\]{}"']/g, ' ')
        .split(/[,\s]+/)
        .map((s) => s.replace(/:$/, ''))
        .filter(Boolean),
    )
  return [...new Set(out.filter(Boolean))]
}

export type PopoverFacts = {
  kind: 'agent' | 'bot'
  description: string
  platform: string
  model: string
  permission: string
  tools: string[]
  mcp: string[]
  source: string | null
  open?: () => void
}

/** What the popover says about the node's executor (pure on the inputs, for the tests too). */
export function popoverFacts(
  place: string,
  n: StepNode,
  agents: { name: string; path: string; description: string; model: string | null; tools: string[]; permission: string | null; platforms: string[] }[] | undefined,
  bots: BotConfig[],
  mcpField?: string,
): PopoverFacts {
  const a = n.actor
  if (a.type === 'bot') {
    const b = bots.find((x) => x.id.toUpperCase() === a.botId.toUpperCase())
    return {
      kind: 'bot',
      description: b?.role ?? '',
      platform: b ? PROVIDER_LABEL[b.agent.provider] ?? b.agent.provider : '',
      model: b?.agent.model ?? P.defaultModel,
      permission: b ? MODE_LABEL[b.permissionMode] : '',
      tools: [],
      mcp: [],
      source: b ? `bot.json · ${b.name}` : null,
      open: b ? () => useApp.getState().select({ kind: 'bot', id: b.id }) : undefined,
    }
  }
  const def = findAgent(agents, a.agentId)
  return {
    kind: 'agent',
    description: def?.description ?? '',
    platform: def ? def.platforms.map((p) => PLATFORM_LABEL[p as keyof typeof PLATFORM_LABEL] ?? p).join(', ') : '',
    // Unknown when the agent file was not found: a dash, not a default that may not be true.
    model: def ? def.model ?? P.defaultModel : '—',
    permission: def ? def.permission ?? P.none : '—',
    tools: def?.tools.filter((t) => !t.startsWith('mcp__')) ?? [],
    mcp: mcpOf(def?.tools ?? [], mcpField),
    source: def?.path ?? null,
    open: def ? () => useAgentic.getState().go(place, { type: 'agent', path: def.path }) : undefined,
  }
}

/** The agent file a step names: by its frontmatter `name` or by its file stem. */
function findAgent<A extends { name: string; path: string }>(agents: A[] | undefined, id: string): A | undefined {
  return agents?.find((x) => x.name === id) ?? agents?.find((x) => splitPath(x.path).pop()?.replace(/\.md$/, '') === id)
}

function Row({ k, children }: { k: string; children: ReactNode }) {
  return (
    <div className="grid grid-cols-[104px_1fr] gap-2">
      <dt className="text-muted">{k}</dt>
      <dd className="min-w-0 break-words">{children}</dd>
    </div>
  )
}

const chip = 'inline-block rounded-md bg-hover px-1.5 py-px font-mono text-[11px]'
const clockOf = (iso?: string) => {
  if (!iso) return ''
  const d = new Date(iso)
  return Number.isNaN(d.getTime()) ? '' : d.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit', second: '2-digit' })
}

export function AgentPopover({
  place,
  p,
  n,
  anchor,
  frame,
  run,
  model,
  reposition,
  onClose,
  onMore,
}: {
  place: string
  p: Pipeline
  n: StepNode
  anchor: HTMLElement
  /** The positioned element the popover is placed in. */
  frame: HTMLElement
  run: RunView | null
  model: StateModel
  /** Changes when the board zooms or pans: the popover follows the node. */
  reposition: number
  onClose(): void
  onMore(): void
}) {
  const ref = useRef<HTMLDivElement>(null)
  const [pos, setPos] = useState({ left: 0, top: 0 })
  const map = useAgentic((s) => s.maps[place])
  const botList = useBotList()
  const bots = botList.map((b) => b.config)
  const def = n.actor.type === 'bot' ? undefined : findAgent(map?.agents, n.actor.agentId)
  const detail = useAgentic((s) => (def ? s.details[detailKey(place, def.path)] : undefined))
  const mcpField = detail?.fields.find((f) => f.key === 'mcpServers' || f.key === 'mcp')?.value
  const facts = popoverFacts(place, n, map?.agents, bots, mcpField)

  // The map and the agent's detail (for its MCP servers), if not read yet.
  useEffect(() => {
    if (n.actor.type === 'bot') return
    const st = useAgentic.getState()
    if (!st.maps[place]) void st.load(place)
    else if (def && !st.details[detailKey(place, def.path)]) void st.loadDetail(place, def.path)
  }, [place, n, def])

  useLayoutEffect(() => {
    const a = anchor.getBoundingClientRect()
    const f = frame.getBoundingClientRect()
    const w = ref.current?.offsetWidth ?? 340
    const maxLeft = Math.max(8, f.width - w - 8)
    setPos({ left: Math.min(maxLeft, Math.max(8, a.left - f.left)), top: a.bottom - f.top + 8 })
  }, [anchor, frame, reposition])

  // Focus in on open, back to the node on close.
  useEffect(() => {
    const first = ref.current?.querySelector<HTMLElement>('button, [href], [tabindex]:not([tabindex="-1"])')
    ;(first ?? ref.current)?.focus({ preventScroll: true })
    return () => {
      if (anchor.isConnected) anchor.focus({ preventScroll: true })
    }
  }, [anchor])

  // A click outside closes (the node itself toggles it from its own click).
  useEffect(() => {
    const down = (e: MouseEvent) => {
      const t = e.target as Node
      if (ref.current?.contains(t) || anchor.contains(t)) return
      onClose()
    }
    document.addEventListener('mousedown', down, true)
    return () => document.removeEventListener('mousedown', down, true)
  }, [anchor, onClose])

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.preventDefault()
      e.stopPropagation()
      onClose()
      return
    }
    if (e.key !== 'Tab') return
    const items = [...(ref.current?.querySelectorAll<HTMLElement>('button:not([disabled]), [href], [tabindex]:not([tabindex="-1"])') ?? [])]
    if (!items.length) return
    const i = items.indexOf(document.activeElement as HTMLElement)
    const next = e.shiftKey ? (i <= 0 ? items.length - 1 : i - 1) : i === items.length - 1 ? 0 : i + 1
    e.preventDefault()
    items[next].focus()
  }

  const io = nodeStates(model, n)
  const label = (id: string) => stateLabel(model, id)
  const gates = p.edges.filter((e) => e.kind === 'handoff' && e.from === n.id).flatMap((e) => p.nodes.filter((m) => m.id === e.to && m.kind === 'gate'))
  const nr = run?.record.nodes[n.id]
  const entries = (run?.notary ?? []).filter((e) => e.nodeId === n.id).slice(-3)
  const name = nodeName(
    n,
    bots.map((b) => ({ id: b.id, name: b.name })),
  )
  const titleId = `pop-${n.id}`

  return (
    <div
      ref={ref}
      role="dialog"
      aria-modal="true"
      aria-labelledby={titleId}
      data-testid="agent-popover"
      data-node={n.id}
      onKeyDown={onKeyDown}
      tabIndex={-1}
      className="fade-in absolute z-40 w-[340px] max-w-[calc(100%-16px)] rounded-2xl border border-line bg-panel p-4 text-[12.5px] shadow-lg outline-none"
      style={pos}
    >
      <div className="flex items-start gap-2">
        <BotIcon className={`mt-0.5 size-4 shrink-0 ${facts.kind === 'bot' ? 'text-[var(--bot-teal)]' : 'text-accent'}`} aria-hidden />
        <div className="min-w-0 flex-1">
          <h3 id={titleId} className="truncate font-mono text-[13.5px] font-semibold">
            {name}
          </h3>
          <p className="text-muted">{n.role}</p>
        </div>
        <button type="button" onClick={onClose} aria-label={L.close} className="grid size-7 shrink-0 place-items-center rounded-full text-muted hover:bg-hover hover:text-fg">
          <X className="size-3.5" aria-hidden />
        </button>
      </div>
      <dl className="mt-3 space-y-1" data-testid="popover-facts">
        <Row k={L.description}>{facts.description || '—'}</Row>
        <Row k={L.platform}>{facts.platform || '—'}</Row>
        <Row k={L.model}>
          <span className="font-mono text-[11.5px]">{facts.model}</span>
        </Row>
        <Row k={L.permissionMode}>{facts.permission || '—'}</Row>
        {facts.kind === 'agent' && (
          <Row k={L.tools}>
            {facts.tools.length ? (
              <span className="flex flex-wrap gap-1">
                {facts.tools.map((t) => (
                  <span key={t} className={chip}>
                    {t}
                  </span>
                ))}
              </span>
            ) : (
              P.none
            )}
          </Row>
        )}
        {facts.kind === 'agent' && (
          <Row k={L.mcpServers}>
            {facts.mcp.length ? (
              <span className="flex flex-wrap gap-1">
                {facts.mcp.map((t) => (
                  <span key={t} className={chip}>
                    {t}
                  </span>
                ))}
              </span>
            ) : (
              P.none
            )}
          </Row>
        )}
        <Row k={L.source}>
          {facts.source ? <span className="font-mono text-[11.5px] break-all">{facts.source}</span> : <span className="text-muted">{P.notInMap}</span>}
          {facts.open && (
            <button type="button" onClick={facts.open} className="ml-2 text-accent hover:underline">
              {L.open}
            </button>
          )}
        </Row>
      </dl>
      <dl className="mt-3 space-y-1 border-t border-line pt-2" data-testid="popover-role">
        <Row k={L.inputStates}>{io.input.map(label).join(', ') || '—'}</Row>
        <Row k={L.outputStates}>
          {io.output.map(label).join(', ') || '—'}
          {io.reject.length > 0 && <span className="text-muted"> · {P.rejectedTo}: {io.reject.map(label).join(', ')}</span>}
        </Row>
        <Row k={L.feedsGates}>{gates.map((g) => nodeName(g)).join(', ') || '—'}</Row>
      </dl>
      <div className="mt-3 border-t border-line pt-2" data-testid="popover-run">
        <p className="font-medium">{L.inThisRun}</p>
        {run ? (
          <>
            <p className="mt-0.5 text-muted">
              {NODE_STATE[nr?.state ?? 'pending']}
              {nr?.executor ? ` · ${nr.executor}` : ''}
              {nr?.startedAt ? ` · ${L.started} ${clockOf(nr.startedAt)}` : ''}
              {nr?.endedAt ? ` · ${L.ended} ${clockOf(nr.endedAt)}` : ''}
            </p>
            {entries.length > 0 && (
              <ul className="mt-1 space-y-0.5">
                {entries.map((e) => (
                  <li key={e.seq} className="truncate text-muted" title={e.text}>
                    <span className="tabular-nums">{clockOf(e.at)}</span> · {e.text}
                  </li>
                ))}
              </ul>
            )}
          </>
        ) : (
          <p className="mt-0.5 text-muted">{P.noRunSelected}</p>
        )}
      </div>
      <div className="mt-3 flex justify-end">
        <button type="button" onClick={onMore} className="rounded-full border border-line px-3 py-1 text-[12px] hover:bg-hover">
          {L.moreDetails}
        </button>
      </div>
    </div>
  )
}
