// T22e (I20): the system states of a pipeline. Declared in `pipeline.json` (`states`, per node `from`
// / `to`, a gate's `onReject`) or, when absent, derived: «Start», «after <node>» for each node, «Done».
// The run records declared transitions in the notary (`state: { from, to }`); for implicit states the
// history is read from the passing step and gate entries. Pure functions: the board and the tests use them.

import type { NotaryEntry, Pipeline, PipelineNode, RunView } from '../ipc/types'
import { L, T } from '../ui/labels'
import { nodeName, orderOf } from './layout'

export const START = 'start'
export const DONE = 'done'
export const afterId = (nodeId: string) => `after:${nodeId}`

export type SysState = { id: string; label: string; description?: string }
/** A transition: the node that moves the system from one of `from` to `to` (`reject`: a gate's no). */
export type Transition = { node: string; from: string[]; to: string; kind: 'pass' | 'reject' | 'end' }
export type StateModel = { implicit: boolean; states: SysState[]; transitions: Transition[]; initial: string }
export type HistoryItem = { seq: number; at: string; node: string | null; by: string | null; outcome: string | null; from: string | null; to: string }

type Bots = { id: string; name: string }[]

/** The pipeline's states: the declared ones, or the implicit ones derived from the handoffs. */
export function stateModel(p: Pipeline, bots: Bots = []): StateModel {
  if (p.states?.length) {
    const transitions: Transition[] = []
    for (const n of p.nodes) {
      if (n.to) transitions.push({ node: n.id, from: n.from ? [n.from] : [], to: n.to, kind: 'pass' })
      if (n.kind === 'gate' && n.onReject) transitions.push({ node: n.id, from: n.from ? [n.from] : [], to: n.onReject, kind: 'reject' })
    }
    return { implicit: false, states: p.states.map((s) => ({ ...s, label: s.label || s.id })), transitions, initial: p.states[0].id }
  }
  const order = orderOf(p)
  const states: SysState[] = [{ id: START, label: L.stateStart }, ...order.map((n) => ({ id: afterId(n.id), label: T.afterNode(nodeName(n, bots)) })), { id: DONE, label: L.stateDone }]
  const handoffs = p.edges.filter((e) => e.kind === 'handoff')
  const transitions: Transition[] = order.map((n) => {
    const preds = handoffs.filter((e) => e.to === n.id && p.nodes.some((m) => m.id === e.from)).map((e) => afterId(e.from))
    return { node: n.id, from: preds.length ? preds : [START], to: afterId(n.id), kind: 'pass' }
  })
  for (const n of order) if (!handoffs.some((e) => e.from === n.id)) transitions.push({ node: n.id, from: [afterId(n.id)], to: DONE, kind: 'end' })
  return { implicit: true, states, transitions, initial: START }
}

/** A notary entry that closes a node positively (a step handing off, a gate that passes). A correction
 *  after a challenge re-reaches a state already reached, so it is not a new transition. */
function passes(e: NotaryEntry): boolean {
  if (!e.nodeId) return false
  if (e.kind === 'passo') return e.outcome === 'done' || e.outcome === 'fatto'
  return e.kind === 'cancello' && e.verdict === 'accettata' && e.outcome !== 'command approved'
}

/** The state history of a run: the declared transitions it recorded, or the implicit ones it implies. */
export function stateHistory(p: Pipeline, run: RunView | null, model: StateModel = stateModel(p)): HistoryItem[] {
  if (!run) return []
  const item = (e: NotaryEntry, from: string | null, to: string): HistoryItem => ({ seq: e.seq, at: e.at, node: e.nodeId ?? null, by: e.by ?? null, outcome: e.outcome ?? null, from, to })
  if (!model.implicit) return run.notary.filter((e) => e.state).map((e) => item(e, e.state!.from ?? null, e.state!.to))
  const out: HistoryItem[] = []
  for (const e of run.notary) {
    if (!passes(e)) continue
    const t = model.transitions.find((x) => x.node === e.nodeId && x.kind === 'pass')
    if (t) out.push(item(e, t.from[0] ?? null, t.to))
  }
  if (run.record.status === 'done') {
    const last = run.notary[run.notary.length - 1]
    if (last) out.push({ seq: last.seq, at: run.record.endedAt ?? last.at, node: null, by: null, outcome: 'done', from: out[out.length - 1]?.to ?? START, to: DONE })
  }
  return out
}

/** Where the selected run is now: the last state reached, or the initial state. `null` without a run,
 *  and `null` for a run that moved on before the pipeline declared states (it recorded none). */
export function currentState(p: Pipeline, run: RunView | null, model: StateModel = stateModel(p)): string | null {
  if (!run) return null
  const h = stateHistory(p, run, model)
  if (h.length) return h[h.length - 1].to
  // A node that leads to a declared state passed, yet nothing was recorded: the run predates the states.
  if (!model.implicit && run.notary.some((e) => passes(e) && p.nodes.some((n) => n.id === e.nodeId && n.to))) return null
  return model.initial
}

/** The states a node starts from and leads to (for the popover). */
export function nodeStates(model: StateModel, n: PipelineNode): { input: string[]; output: string[]; reject: string[] } {
  const mine = model.transitions.filter((t) => t.node === n.id)
  const uniq = (xs: string[]) => [...new Set(xs)]
  return {
    input: uniq(mine.filter((t) => t.kind !== 'end').flatMap((t) => t.from)),
    output: uniq(mine.filter((t) => t.kind === 'pass').map((t) => t.to)),
    reject: uniq(mine.filter((t) => t.kind === 'reject').map((t) => t.to)),
  }
}

export const stateLabel = (model: StateModel, id: string) => model.states.find((s) => s.id === id)?.label ?? id

/** Columns of the state diagram: the longest path from the initial state over passing transitions. */
export function stateLayout(model: StateModel): { id: string; col: number; row: number }[] {
  const col = new Map<string, number>([[model.initial, 0]])
  const pass = model.transitions.filter((t) => t.kind !== 'reject')
  for (let i = 0; i < model.states.length; i++) {
    let changed = false
    for (const t of pass) {
      const froms = t.from.length ? t.from : [model.initial]
      const c = Math.max(...froms.map((f) => col.get(f) ?? -1))
      if (c < 0 || t.to === model.initial) continue
      if ((col.get(t.to) ?? -1) < c + 1) {
        col.set(t.to, c + 1)
        changed = true
      }
    }
    if (!changed) break
  }
  // Unreached states go after the others, one column each.
  let next = Math.max(0, ...col.values()) + 1
  for (const s of model.states) if (!col.has(s.id)) col.set(s.id, next++)
  const rows = new Map<number, number>()
  return model.states.map((s) => {
    const c = col.get(s.id)!
    const r = rows.get(c) ?? 0
    rows.set(c, r + 1)
    return { id: s.id, col: c, row: r }
  })
}
