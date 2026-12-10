// T28a (I29): an area's activity in bar 1, derived in one pure function from the state the UI already
// holds, reloaded by Rust's events (`running-changed`, `attentions-changed`, `sessions-changed`, the
// bot queues): no IPC of its own, no timer.
//
// Red comes from the area's open Attentions only. A Session ready for review raises one (`sessionReady`,
// `hub.rs`); once you have seen it the area stops asking. (Reading `SessionView.status` too would make the
// same Session red in the areas whose Sessions happen to be loaded and not in the others.)
//
// Precedence red > green > amber: «wants you» is the only state where the work stops until you act,
// so it never hides behind a pulse; queued work in an area already working adds nothing at a glance.
// (The bot dot keeps its own order, running > seeking.)

import type { Attention, ProjectQueue, RunningItem, SessionView } from '../ipc/types'
import { RUNNING_KIND_NOUN, T } from '../ui/labels'
import { runningTitle } from '../attention/model'
import type { DotTone } from '../ui/ActivityDot'

export type AreaTone = Extract<DotTone, 'wants' | 'running' | 'queued'>

export type AreaActivity = {
  tone: AreaTone | null
  /** What runs, in words («Session “Fix round”», «terminal Claude Code»). */
  running: string[]
  /** What waits for you, in words (the Attentions' titles). */
  waiting: string[]
  queued: number
}

export type AreaSources = {
  running: RunningItem[]
  attentions: Attention[]
  /** `useWork.sessions` (keyed by area id; only the areas loaded so far). */
  sessions: Record<string, { sessions: SessionView[] } | undefined>
  /** `useBots.queues` (keyed by area id). */
  queues: Record<string, ProjectQueue | undefined>
}

const same = (a: string | null | undefined, b: string) => !!a && a.toUpperCase() === b.toUpperCase()

function byArea<V>(rec: Record<string, V | undefined>, projectId: string): V | undefined {
  const k = Object.keys(rec).find((x) => same(x, projectId))
  return k === undefined ? undefined : rec[k]
}

/** «Session “Fix round”», «terminal Claude Code» (a terminal's title is its program), «check “lint”». */
function runningWords(kind: RunningItem['kind'], title: string): string {
  const noun = RUNNING_KIND_NOUN[kind][0]
  if (kind === 'terminal') return `${noun} ${title}`
  const name = kind === 'check' ? title.replace(/^Check /, '') : title
  return `${noun} “${name}”`
}

export function areaActivity(projectId: string, src: AreaSources): AreaActivity {
  const items = src.running.filter((r) => same(r.projectId, projectId))
  const sessions = byArea(src.sessions, projectId)?.sessions ?? []
  // A Session agent is in Running already; `agentRunning` covers the moment before the event.
  const extraRunning = sessions.filter((s) => s.agentRunning && !items.some((r) => r.kind === 'session' && same(r.sourceId, s.session.id)))
  const running = [...items.map((r) => runningWords(r.kind, runningTitle(r.title))), ...extraRunning.map((s) => runningWords('session', s.session.title))]

  const waiting = src.attentions.filter((a) => !a.resolvedAt && a.kind !== 'info' && !a.quiet && same(a.projectId, projectId)).map((a) => a.title)

  const queued = byArea(src.queues, projectId)?.queued ?? 0
  const tone: AreaTone | null = waiting.length > 0 ? 'wants' : running.length > 0 ? 'running' : queued > 0 ? 'queued' : null
  return { tone, running, waiting, queued }
}

/** The dot's tooltip: «2 running: … · 1 waiting for you: … · 1 queued»; empty when idle. */
export function areaActivitySummary(a: AreaActivity): string {
  return [
    a.running.length > 0 && T.areaRunning(a.running.length, a.running),
    a.waiting.length > 0 && T.areaWaiting(a.waiting.length, a.waiting),
    a.queued > 0 && T.areaQueued(a.queued),
  ]
    .filter(Boolean)
    .join(' · ')
}
