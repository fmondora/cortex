// Attenzioni e «In esecuzione ora»: funzioni pure (raggruppamento, conteggi, etichette), testate.
// Il badge conta solo quelle che **disturbano**: aperte, non informative e non `quiet` (T5: i bot
// su «solo urgenti» o «riepilogo» le mettono fra quelle che non disturbano).

import type { Attention, AttentionAction, AttentionKind, RunningItem, Starter } from '../ipc/types'
import { L, P, T } from '../ui/labels'

export type GroupBy = 'project' | 'bot'
export type AttentionGroup = { key: string; label: string; items: Attention[]; urgent: number }
export type Named = { id: string; name: string }

/** Aperta e non informativa: conta nel badge e sta nella lista principale. */
export const disturbs = (a: Attention) => !a.resolvedAt && a.kind !== 'info' && !a.quiet
/** Aperta ma silenziosa: in fondo, «Non disturbano». */
export const isQuiet = (a: Attention) => !a.resolvedAt && !disturbs(a)

export const badgeCount = (list: Attention[]) => list.filter(disturbs).length

/** «4, 1 urgente» / «3, 2 urgenti» / «2». */
export function countText(n: number, urgent: number): string {
  return `${n}${urgent ? `, ${urgent} urgent${urgent === 1 ? 'e' : 'i'}` : ''}`
}

/** La riga di riepilogo di un gruppo: «cortex: 4, 1 urgente». */
export const summaryLine = (g: AttentionGroup) => `${g.label}: ${countText(g.items.length, g.urgent)}`

const byUrgencyThenRecent = (a: Attention, b: Attention) => Number(b.urgent) - Number(a.urgent) || b.createdAt.localeCompare(a.createdAt) || a.id.localeCompare(b.id)

/** Raggruppa per progetto o per bot: dentro, urgenti prima e poi le più recenti; i gruppi con più urgenti in cima. */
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
      label: key === '_' ? (by === 'bot' ? 'Senza bot' : 'Nessun progetto') : ((by === 'bot' ? named(bots, key) : named(projects, key)) ?? key.toLowerCase()),
      items: [...list].sort(byUrgencyThenRecent),
      urgent: list.filter((a) => a.urgent).length,
    }))
    .sort((a, b) => b.urgent - a.urgent || b.items.length - a.items.length || a.label.localeCompare(b.label))
}

const KIND_WORD: Record<AttentionKind, [string, string]> = {
  terminalBell: ['terminale che ti aspetta', 'terminali che ti aspettano'],
  terminalSilence: ['terminale fermo', 'terminali fermi'],
  chatFailed: ['chat con un errore', 'chat con un errore'],
  chatDenied: ['permesso da decidere', 'permessi da decidere'],
  sessionReady: ['Sessione da rivedere', 'Sessioni da rivedere'],
  sessionFailed: ['Sessione fallita', 'Sessioni fallite'],
  botProposal: ['proposta da approvare', 'proposte da approvare'],
  memoryPending: ['ricordo da approvare', 'ricordi da approvare'],
  pipelineGate: ['cancello da decidere', 'cancelli da decidere'],
  botFailed: ['giro di bot non riuscito', 'giri di bot non riusciti'],
  info: ['informativa', 'informative'],
}

/** «2 terminali che ti aspettano · 1 Sessione da rivedere». */
export function kindsLine(items: Attention[]): string {
  const n = new Map<AttentionKind, number>()
  for (const a of items) n.set(a.kind, (n.get(a.kind) ?? 0) + 1)
  return [...n.entries()].map(([k, c]) => `${c} ${KIND_WORD[k][c === 1 ? 0 : 1]}`).join(' · ')
}

export const ACTION_LABEL: Record<AttentionAction, string> = { open: 'Apri', ack: 'Ho visto', approve: 'Approva', reject: 'Rifiuta' }

/** La frase in testa alla pagina. */
export function headline(loud: Attention[]): string {
  if (loud.length === 0) return 'Le cose che aspettano te. Il resto può aspettare.'
  const urgent = loud.filter((a) => a.urgent).length
  const what = loud.length === 1 ? 'Una cosa aspetta te' : `${loud.length} cose aspettano te`
  return `${what}${urgent ? `, ${urgent} urgent${urgent === 1 ? 'e' : 'i'}` : ''}.`
}

/* ---------- In esecuzione ora ---------- */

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
export function whereText(item: Pick<RunningItem, 'kind' | 'workdir'>, project?: string): string {
  const folder = item.workdir ? (item.workdir.kind === 'session' && item.workdir.sessionSlug ? `cortex/${item.workdir.sessionSlug}` : P.projectFolder) : item.kind === 'bot' ? P.botFolder : null
  return [project, folder].filter(Boolean).join(' · ')
}

export type StarterGroup = 'you' | 'bots' | 'pipelines' | 'schedules' | 'other'
export const STARTER_GROUPS: StarterGroup[] = ['you', 'bots', 'pipelines', 'schedules', 'other']
export const STARTER_GROUP_LABEL: Record<StarterGroup, string> = { you: L.starterYou, bots: L.starterBots, pipelines: L.starterPipelines, schedules: L.starterSchedules, other: L.starterOther }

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

const KIND_NOUN: Record<RunningItem['kind'], [string, string]> = {
  chatTurn: ['chat turn', 'chat turns'],
  terminal: ['terminal', 'terminals'],
  session: ['Session', 'Sessions'],
  bot: ['bot turn', 'bot turns'],
  pipeline: ['pipeline run', 'pipeline runs'],
}

/** T12, the bar-1 badge tooltip: «2 running: 2 terminals started by you». */
export function runningSummary(items: RunningItem[]): string {
  const m = new Map<string, { kind: RunningItem['kind']; who: string; n: number }>()
  for (const i of items) {
    const who = startedByText(i)
    const k = `${i.kind}\u0000${who}`
    const e = m.get(k) ?? { kind: i.kind, who, n: 0 }
    e.n += 1
    m.set(k, e)
  }
  const parts = [...m.values()].sort((a, b) => b.n - a.n).map((e) => `${e.n} ${KIND_NOUN[e.kind][e.n === 1 ? 0 : 1]} started ${e.who}`)
  return T.runningSummary(items.length, parts)
}

/** Chi l'ha avviata, a parole. */
export function starterLabel(s: Starter, names: { bots?: Named[] } = {}): string {
  switch (s.type) {
    case 'user':
      return 'avviato da te'
    case 'schedule':
      return 'da un orario'
    case 'chat':
      return 'da una chat'
    case 'terminal':
      return 'da un terminale'
    case 'bot':
      return `dal bot ${names.bots?.find((b) => b.id === s.id)?.name ?? s.id}`
    case 'agent':
      return `da un altro agente (${s.id})`
    case 'pipeline':
      return `da una pipeline (${s.id})`
  }
}

export const RUNNING_KIND_LABEL: Record<RunningItem['kind'], string> = {
  chatTurn: 'Chat',
  terminal: 'Terminale',
  session: 'Sessione',
  bot: 'Bot',
  pipeline: 'Pipeline',
}

/** Da quanto gira: «12 s», «3 min», «1 h 05 min». */
export function elapsed(startedAt: string, now: number): string {
  const s = Math.max(0, Math.floor((now - Date.parse(startedAt)) / 1000))
  if (s < 60) return `${s} s`
  const m = Math.floor(s / 60)
  if (m < 60) return `${m} min`
  return `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')} min`
}
