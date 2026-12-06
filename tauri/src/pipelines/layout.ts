// La geometria delle pipeline (T7): ordine dei passi lungo le consegne, colonne e righe della
// lavagna calcolate dal grafo (nel file non c'è nessuna posizione), «dove siamo» e le modifiche
// in memoria della proposta di «Leggi con l'AI» (togli un passo ricucendo le consegne, aggiungi in coda).

import type { NodeRun, NodeState, Pipeline, PipelineActor, PipelineNode, StepNode } from '../ipc/types'

/** Ordine lungo le consegne (le sfide non contano); a parità, l'ordine del file. */
export function orderOf(p: Pipeline): PipelineNode[] {
  const ids = new Set(p.nodes.map((n) => n.id))
  const indeg = new Map(p.nodes.map((n) => [n.id, 0]))
  const next = new Map<string, string[]>()
  for (const e of p.edges) {
    if (e.kind !== 'handoff' || !ids.has(e.from) || !ids.has(e.to)) continue
    indeg.set(e.to, (indeg.get(e.to) ?? 0) + 1)
    next.set(e.from, [...(next.get(e.from) ?? []), e.to])
  }
  const out: PipelineNode[] = []
  const done = new Set<string>()
  while (out.length < p.nodes.length) {
    const n = p.nodes.find((x) => !done.has(x.id) && (indeg.get(x.id) ?? 0) === 0) ?? p.nodes.find((x) => !done.has(x.id))!
    done.add(n.id)
    out.push(n)
    for (const t of next.get(n.id) ?? []) indeg.set(t, (indeg.get(t) ?? 1) - 1)
  }
  return out
}

export type Placed = { node: PipelineNode; col: number; row: number }

/** Colonna = il cammino di consegne più lungo fino al nodo; riga = posto nella colonna, vicino a chi gli consegna. */
export function layout(p: Pipeline): Placed[] {
  const order = orderOf(p)
  const col = new Map<string, number>()
  for (const n of order) {
    const preds = p.edges.filter((e) => e.kind === 'handoff' && e.to === n.id && col.has(e.from))
    col.set(n.id, preds.length ? Math.max(...preds.map((e) => col.get(e.from)! + 1)) : 0)
  }
  const row = new Map<string, number>()
  const cols = Math.max(0, ...col.values())
  for (let c = 0; c <= cols; c++) {
    const here = order.filter((n) => col.get(n.id) === c)
    const wish = (n: PipelineNode) => {
      const rs = p.edges.filter((e) => e.kind === 'handoff' && e.to === n.id && row.has(e.from)).map((e) => row.get(e.from)!)
      return rs.length ? rs.reduce((a, b) => a + b, 0) / rs.length : 0
    }
    const sorted = here.map((n, i) => ({ n, w: wish(n), i })).sort((a, b) => a.w - b.w || a.i - b.i)
    let next = 0
    for (const { n, w } of sorted) {
      const r = Math.max(next, Math.round(w))
      row.set(n.id, r)
      next = r + 1
    }
  }
  return p.nodes.map((n) => ({ node: n, col: col.get(n.id) ?? 0, row: row.get(n.id) ?? 0 }))
}

export function actorName(a: PipelineActor, bots: { id: string; name: string }[] = []): string {
  if (a.type === 'bot') return bots.find((b) => b.id === a.botId)?.name ?? a.botId
  if (a.type === 'sub') return a.name
  return a.agentId
}

export function nodeName(n: PipelineNode, bots: { id: string; name: string }[] = []): string {
  return n.kind === 'gate' ? n.label : actorName(n.actor, bots)
}

export const stateOf = (nodes: Record<string, NodeRun> | undefined, id: string): NodeState => nodes?.[id]?.state ?? 'pending'

/** Quanto del giro è chiuso (0–1). */
export function progressOf(p: Pipeline, nodes: Record<string, NodeRun>): number {
  if (p.nodes.length === 0) return 0
  return p.nodes.filter((n) => stateOf(nodes, n.id) === 'done').length / p.nodes.length
}

/** Toglie un nodo e ricuce le consegne: chi gli consegnava consegna a chi riceveva da lui. */
export function withoutNode(p: Pipeline, id: string): Pipeline {
  const ins = p.edges.filter((e) => e.kind === 'handoff' && e.to === id).map((e) => e.from)
  const outs = p.edges.filter((e) => e.kind === 'handoff' && e.from === id).map((e) => e.to)
  const kept = p.edges.filter((e) => e.from !== id && e.to !== id)
  for (const a of ins)
    for (const b of outs) if (!kept.some((e) => e.kind === 'handoff' && e.from === a && e.to === b)) kept.push({ from: a, to: b, kind: 'handoff' })
  return { ...p, nodes: p.nodes.filter((n) => n.id !== id), edges: kept }
}

/** Aggiunge in coda un passo dell'agente: riceve da chi oggi non consegna a nessuno. */
export function withStep(p: Pipeline, agentId: string, role: string): Pipeline {
  const base = agentId.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'passo'
  let id = base
  for (let i = 2; p.nodes.some((n) => n.id === id); i++) id = `${base}-${i}`
  const last = orderOf(p).filter((n) => !p.edges.some((e) => e.kind === 'handoff' && e.from === n.id)).pop()
  const step: StepNode = { kind: 'step', id, actor: { type: 'agent', agentId }, role }
  return { ...p, nodes: [...p.nodes, step], edges: last ? [...p.edges, { from: last.id, to: id, kind: 'handoff' }] : p.edges }
}

export function agentsIn(p: Pipeline): string[] {
  return p.nodes.flatMap((n) => (n.kind === 'step' && n.actor.type !== 'bot' ? [n.actor.agentId] : []))
}
