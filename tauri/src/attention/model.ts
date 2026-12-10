// Attention and «Running now»: pure functions (grouping, counts, labels), tested.
// The badge counts only the ones that **disturb**: open, not informational and not `quiet` (T5: bots
// on «urgent only» or «digest» put them among the ones that do not disturb).

import type { Attention, AttentionAction, AttentionKind, RunningItem, Starter } from '../ipc/types'
import { L, P, RUNNING_KIND_ORDER, T } from '../ui/labels'

export type GroupBy = 'project' | 'bot'
export type AttentionGroup = { key: string; label: string; items: Attention[]; urgent: number }
export type Named = { id: string; name: string }

/** Open and not informational: counts in the badge and sits in the main list. */
export const disturbs = (a: Attention) => !a.resolvedAt && a.kind !== 'info' && !a.quiet
/** Open but quiet: at the bottom, «Not disturbing». */
export const isQuiet = (a: Attention) => !a.resolvedAt && !disturbs(a)

export const badgeCount = (list: Attention[]) => list.filter(disturbs).length

/** «4, 1 urgent» / «3, 2 urgent» / «2». */
export function countText(n: number, urgent: number): string {
  return `${n}${urgent ? `, ${urgent} urgent` : ''}`
}

/** A group's summary line: «cortex: 4, 1 urgent». */
export const summaryLine = (g: AttentionGroup) => `${g.label}: ${countText(g.items.length, g.urgent)}`

const byUrgencyThenRecent = (a: Attention, b: Attention) => Number(b.urgent) - Number(a.urgent) || b.createdAt.localeCompare(a.createdAt) || a.id.localeCompare(b.id)

/** Groups by project or by bot: inside, urgent first and then the most recent; groups with more urgent ones on top. */
export function groupAttentions(items: Attention[], by: GroupBy, projects: Named[] = [], bots: Named[] = []): AttentionGroup[] {
  const m = new Map<string, Attention[]>()
  for (const a of items) {
    const raw = by === 'bot' ? a.botId : a.projectId
    const k = raw ? raw.toUpperCase() : '_'
    m.set(k, [...(m.get(k) ?? []), a])
  }
  const named = (list: Named[], k: string) => list.find((x) => x.id.toUpperCase() === k)?.name
  return [...m.entries()]
    .map(([key, list]) => ({
      key,
      label: key === '_' ? (by === 'bot' ? 'No bot' : L.noArea) : ((by === 'bot' ? named(bots, key) : named(projects, key)) ?? key.toLowerCase()),
      items: [...list].sort(byUrgencyThenRecent),
      urgent: list.filter((a) => a.urgent).length,
    }))
    .sort((a, b) => b.urgent - a.urgent || b.items.length - a.items.length || a.label.localeCompare(b.label))
}

const KIND_WORD: Record<AttentionKind, [string, string]> = {
  terminalBell: ['terminal waiting for you', 'terminals waiting for you'],
  terminalSilence: ['idle terminal', 'idle terminals'],
  chatFailed: ['chat with an error', 'chats with an error'],
  chatDenied: ['permission to decide', 'permissions to decide'],
  sessionReady: ['Session to review', 'Sessions to review'],
  sessionFailed: ['failed Session', 'failed Sessions'],
  botProposal: ['proposal to approve', 'proposals to approve'],
  memoryPending: ['memory to approve', 'memories to approve'],
  pipelineGate: ['gate to decide', 'gates to decide'],
  botFailed: ['failed bot run', 'failed bot runs'],
  info: ['notice', 'notices'],
}

/** «2 terminals waiting for you · 1 Session to review». */
export function kindsLine(items: Attention[]): string {
  const n = new Map<AttentionKind, number>()
  for (const a of items) n.set(a.kind, (n.get(a.kind) ?? 0) + 1)
  return [...n.entries()].map(([k, c]) => `${c} ${KIND_WORD[k][c === 1 ? 0 : 1]}`).join(' · ')
}

export const ACTION_LABEL: Record<AttentionAction, string> = { open: L.open, ack: 'Seen', approve: L.approve, reject: L.reject }

/** The sentence at the top of the page. */
export function headline(loud: Attention[]): string {
  if (loud.length === 0) return 'The things waiting for you. The rest can wait.'
  const urgent = loud.filter((a) => a.urgent).length
  const what = loud.length === 1 ? 'One thing is waiting for you' : `${loud.length} things are waiting for you`
  return `${what}${urgent ? `, ${urgent} urgent` : ''}.`
}

/* ---------- Running now ---------- */

/** Names Rust sends when the source is gone (`Starter::generic_name`): never an id. */
const GENERIC_NAMES = new Set(['a chat', 'a terminal', 'a schedule', 'a bot', 'an agent', 'a pipeline'])

/** T12, line 2: who started it, by name («by you», «by bot Reviewer», «from chat "Spec T10"»,
 *  «by pipeline Release, step 3», «by the 9:00 schedule», «by agent x»). */
export function startedByText(item: Pick<RunningItem, 'startedBy' | 'startedByName'>): string {
  const s = item.startedBy
  if (s.type === 'user') return P.byYou
  const name = item.startedByName?.trim()
  if (!name || GENERIC_NAMES.has(name)) return T.byGeneric(name || 'someone else')
  switch (s.type) {
    case 'bot':
      return T.byBot(name)
    case 'chat':
      return T.fromChat(name)
    case 'terminal':
      return T.fromTerminal(name)
    case 'pipeline':
      return T.byPipeline(name)
    case 'schedule':
      return T.bySchedule(name)
    case 'agent':
      return T.byAgent(name)
  }
}

/** T12, line 1: the title, never «X · X» (the program is not repeated when it is the title). */
export function runningTitle(title: string): string {
  const parts = title.split(' · ').map((p) => p.trim()).filter(Boolean)
  const out: string[] = []
  for (const p of parts) if (!out.some((o) => o.toLowerCase() === p.toLowerCase())) out.push(p)
  return out.join(' · ')
}

/** T12, line 3 without the time: project · folder (project folder or `cortex/<slug>`). */
export function whereText(item: Pick<RunningItem, 'kind' | 'workdir'> & { botId?: string | null }, project?: string): string {
  // I25: a bot's chat turn (`chatTurn` with its bot) works in the bot folder too.
  const folder = item.workdir ? (item.workdir.kind === 'session' && item.workdir.sessionSlug ? `cortex/${item.workdir.sessionSlug}` : P.projectFolder) : item.kind === 'bot' || item.botId ? P.botFolder : null
  return [project, folder].filter(Boolean).join(' · ')
}

export type StarterGroup = 'you' | 'bots' | 'pipelines' | 'schedules' | 'other'
export const STARTER_GROUPS: StarterGroup[] = ['you', 'bots', 'pipelines', 'schedules', 'other']
export const STARTER_GROUP_LABEL: Record<StarterGroup, string> = { you: L.starterYou, bots: L.bots, pipelines: L.starterPipelines, schedules: L.starterSchedules, other: L.starterOther }

export function starterGroup(s: Starter): StarterGroup {
  switch (s.type) {
    case 'user':
      return 'you'
    case 'bot':
      return 'bots'
    case 'pipeline':
      return 'pipelines'
    case 'schedule':
      return 'schedules'
    default:
      return 'other'
  }
}

/** Grouping by starter (You · Bots · Pipelines · Schedules · Other), only the groups present. */
export function groupByStarter(items: RunningItem[]): { group: StarterGroup; label: string; items: RunningItem[] }[] {
  return STARTER_GROUPS.map((g) => ({ group: g, label: STARTER_GROUP_LABEL[g], items: items.filter((i) => starterGroup(i.startedBy) === g) })).filter((g) => g.items.length > 0)
}

/** T20c, the bar-1 badge tooltip (and the accessible description of the button), grouped by who
 *  started it: «2 running: 2 terminals started by you», «3 running: 1 bot turn, 2 terminals started
 *  by you; 1 Session started by bot Reviewer». Groups by size, kinds in a fixed order; every word from
 *  the glossary (`T.running*`). */
export function runningSummary(items: RunningItem[]): string {
  const groups = new Map<string, Map<RunningItem['kind'], number>>()
  for (const i of items) {
    const who = startedByText(i)
    const kinds = groups.get(who) ?? new Map<RunningItem['kind'], number>()
    kinds.set(i.kind, (kinds.get(i.kind) ?? 0) + 1)
    groups.set(who, kinds)
  }
  const total = (k: Map<RunningItem['kind'], number>) => [...k.values()].reduce((a, b) => a + b, 0)
  const parts = [...groups.entries()]
    .sort((a, b) => total(b[1]) - total(a[1]))
    .map(([who, kinds]) =>
      T.runningGroup(
        RUNNING_KIND_ORDER.filter((k) => kinds.has(k)).map((k) => T.runningCount(kinds.get(k) ?? 0, k)),
        who,
      ),
    )
  return T.runningSummary(items.length, parts)
}

/** Who started it, in words. */
export function starterLabel(s: Starter, names: { bots?: Named[] } = {}): string {
  switch (s.type) {
    case 'user':
      return 'started by you'
    case 'schedule':
      return 'by a schedule'
    case 'chat':
      return 'from a chat'
    case 'terminal':
      return 'from a terminal'
    case 'bot':
      return `by bot ${names.bots?.find((b) => b.id === s.id)?.name ?? s.id}`
    case 'agent':
      return `by another agent (${s.id})`
    case 'pipeline':
      return `by a pipeline (${s.id})`
  }
}

export const RUNNING_KIND_LABEL: Record<RunningItem['kind'], string> = {
  chatTurn: L.chat,
  terminal: L.terminal,
  session: L.session,
  bot: 'Bot',
  pipeline: 'Pipeline',
  check: 'Check',
}

/** How long it has been running: «12 s», «3 min», «1 h 05 min». */
export function elapsed(startedAt: string, now: number): string {
  const s = Math.max(0, Math.floor((now - Date.parse(startedAt)) / 1000))
  if (s < 60) return `${s} s`
  const m = Math.floor(s / 60)
  if (m < 60) return `${m} min`
  return `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')} min`
}
