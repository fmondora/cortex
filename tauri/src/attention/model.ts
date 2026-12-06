// Attenzioni e «In esecuzione ora»: funzioni pure (raggruppamento, conteggi, etichette), testate.
// Il badge conta solo quelle che **disturbano**: aperte, non informative e non `quiet` (T5: i bot
// su «solo urgenti» o «riepilogo» le mettono fra quelle che non disturbano).

import type { Attention, AttentionAction, AttentionKind, RunningItem, Starter } from '../ipc/types'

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
