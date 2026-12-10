// T22e (I20): the States view of the pipeline board. States are the boxes; agents and gates are the
// labelled transitions between them (a gate's rejection dashed, back to its `onReject`). The current
// state of the selected run is highlighted, the states already passed through are marked. Same family
// as the agents' board: HTML over an SVG layer, scaled by `ZoomBoard`.

import { useId } from 'react'
import { CornerDownLeft, DoorOpen, Bot as BotIcon } from 'lucide-react'
import type { Pipeline } from '../ipc/types'
import { useBotList } from '../state/bots'
import { P, T } from '../ui/labels'
import { route, type Box } from './geometry'
import { nodeName } from './layout'
import { stateLayout, type StateModel } from './states'
import { anyModKey } from '../ui/platform'

const SCOLW = 200
const SROWH = 104
const SW = 156
const SH = 54
const PAD = 24

/** A transition that starts and ends on the same state: a loop under its box. */
function selfLoop(a: Box): { d: string; mid: [number, number] } {
  const y = a.y + a.h
  const x1 = a.x + a.w * 0.3
  const x2 = a.x + a.w * 0.7
  return { d: `M${x1},${y} C${x1},${y + 38} ${x2},${y + 38} ${x2},${y + 2}`, mid: [a.x + a.w / 2, y + 30] }
}

export function statesSize(model: StateModel) {
  const placed = stateLayout(model)
  const maxCol = Math.max(0, ...placed.map((x) => x.col))
  const maxRow = Math.max(0, ...placed.map((x) => x.row))
  return { width: PAD * 2 + maxCol * SCOLW + SW + 30, height: PAD + maxRow * SROWH + SH + 90 }
}

export function StatesLayer({
  p,
  model,
  current,
  visited,
  onTransition,
}: {
  p: Pipeline
  model: StateModel
  /** The selected run's current state (`null` without a run). */
  current: string | null
  visited: Set<string>
  /** A transition's label was clicked: its node and the label's element (to anchor the popover). */
  onTransition?: (nodeId: string, el: HTMLElement) => void
}) {
  const bots = useBotList().map((b) => ({ id: b.config.id, name: b.config.name }))
  const uid = useId().replace(/[^a-zA-Z0-9_-]/g, '')
  const placed = stateLayout(model)
  const box = new Map<string, Box & { col: number }>(placed.map(({ id, col, row }) => [id, { x: PAD + col * SCOLW, y: PAD + row * SROWH, w: SW, h: SH, col }]))
  const maxRow = Math.max(0, ...placed.map((x) => x.row))
  const bottom = PAD + maxRow * SROWH + SH
  const { width, height } = statesSize(model)
  const labelled = new Set<string>()
  const arrows = model.transitions.flatMap((t) =>
    (t.from.length ? t.from : [model.initial]).flatMap((f) => {
      const a = box.get(f)
      const b = box.get(t.to)
      if (!a || !b) return []
      // A node that leaves the state as it is (a reviewer, say) gets a small loop under its state.
      const loop = f === t.to
      const back = t.kind === 'reject' || b.col <= a.col
      const r = loop ? selfLoop(a) : route(back ? 'challenge' : 'handoff', a, b, bottom, SCOLW)
      const key = `${t.node}:${t.kind}`
      const label = t.kind !== 'end' && !labelled.has(key)
      if (label) labelled.add(key)
      return [{ t, d: r.d, mid: r.mid, label, back, key: `${key}:${f}` }]
    }),
  )
  const nodeOf = (id: string) => p.nodes.find((n) => n.id === id)

  return (
    <div className="relative" data-testid="states-diagram" style={{ width, height }}>
      <svg className="pointer-events-none absolute inset-0" width={width} height={height} aria-hidden>
        <defs>
          <marker id={`s-${uid}`} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto">
            <path d="M0,0 L10,5 L0,10 z" fill="var(--muted)" />
          </marker>
          <marker id={`sr-${uid}`} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" orient="auto">
            <path d="M0,0 L10,5 L0,10 L3,5 z" fill="var(--del-fg)" />
          </marker>
        </defs>
        {arrows.map(({ t, d, key }) =>
          t.kind === 'reject' ? (
            <path key={key} d={d} fill="none" stroke="var(--del-fg)" strokeWidth={1.5} strokeDasharray="6 5" markerEnd={`url(#sr-${uid})`} opacity={0.85} />
          ) : (
            <path key={key} d={d} fill="none" stroke="color-mix(in oklab, var(--muted) 55%, transparent)" strokeWidth={t.kind === 'end' ? 1 : 1.5} markerEnd={`url(#s-${uid})`} />
          ),
        )}
      </svg>
      {arrows
        .filter((x) => x.label)
        .map(({ t, mid, key }) => {
          const n = nodeOf(t.node)
          if (!n) return null
          const gate = n.kind === 'gate'
          return (
            <button
              key={key}
              type="button"
              data-testid={`transition-${t.node}${t.kind === 'reject' ? '-reject' : ''}`}
              onClick={(ev) => onTransition?.(t.node, ev.currentTarget)}
              onKeyDown={(ev) => {
                if (ev.key !== 'Enter' || !onTransition || anyModKey(ev)) return
                ev.preventDefault()
                onTransition(t.node, ev.currentTarget)
              }}
              className={`absolute z-10 inline-flex max-w-[170px] -translate-x-1/2 -translate-y-1/2 items-center gap-1 truncate rounded-full border bg-panel px-2 py-px text-[11px] transition-shadow duration-150 hover:shadow-md ${
                t.kind === 'reject' ? 'border-[color-mix(in_oklab,var(--del-fg)_35%,transparent)] text-[var(--del-fg)]' : 'border-line text-fg'
              }`}
              style={{ left: mid[0], top: mid[1] }}
              title={n.kind === 'gate' ? `${n.schema} · ${nodeName(n, bots)}` : n.role}
            >
              {t.kind === 'reject' ? <CornerDownLeft className="size-3 shrink-0" aria-hidden /> : gate ? <DoorOpen className="size-3 shrink-0" aria-hidden /> : <BotIcon className="size-3 shrink-0 text-accent" aria-hidden />}
              <span className={`truncate ${gate ? '' : 'font-mono'}`}>{nodeName(n, bots)}</span>
            </button>
          )
        })}
      {model.states.map((s) => {
        const b = box.get(s.id)!
        const now = current === s.id
        const seen = visited.has(s.id)
        return (
          <div
            key={s.id}
            role="group"
            data-testid={`state-${s.id}`}
            data-current={now ? 'true' : undefined}
            data-visited={seen ? 'true' : undefined}
            aria-current={now ? 'step' : undefined}
            aria-label={now ? T.currentState(s.label) : T.stateOf(s.label)}
            title={s.description ?? s.label}
            className={`absolute z-20 flex flex-col justify-center rounded-2xl border bg-panel px-3 text-left ${
              now ? 'border-2 border-[var(--run)] shadow-[0_0_0_4px_color-mix(in_oklab,var(--run)_18%,transparent)]' : seen ? 'border-[color-mix(in_oklab,var(--run)_45%,transparent)]' : 'border-line'
            }`}
            style={{ left: b.x, top: b.y, width: b.w, height: b.h }}
          >
            {now && <span className="absolute -top-2.5 left-2 rounded-full bg-[var(--run)] px-1.5 py-px text-[10.5px] font-semibold text-white">{P.stateNow}</span>}
            <span className="truncate text-[12.5px] font-medium">{s.label}</span>
            {s.description && <span className="truncate text-[11px] text-muted">{s.description}</span>}
          </div>
        )
      })}
      {model.implicit && <p className="absolute bottom-2 left-6 text-[11.5px] text-muted">{P.implicitStatesHint}</p>}
    </div>
  )
}
