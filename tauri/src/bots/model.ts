// Bot (T5): funzioni pure, testate. Il bot si apre come un progetto: un «posto» `bot:<UUID>` con la
// sua cartella, così File e Chat sono gli stessi componenti dei progetti.

import type { BotActivity, BotView, Capability, PermissionMode, Project } from '../ipc/types'

export const BOT_PREFIX = 'bot:'
export const placeId = (botId: string) => `${BOT_PREFIX}${botId}`
export const isBotPlace = (id: string) => id.startsWith(BOT_PREFIX)
export const botIdOf = (place: string) => (isBotPlace(place) ? place.slice(BOT_PREFIX.length) : null)

/** Il bot visto come progetto dai componenti di File e Chat. */
export function botPlace(v: BotView): Project {
  return { id: placeId(v.config.id), name: v.config.name, rootPath: v.path, dateAdded: v.config.createdAt, themeId: v.config.themeId ?? null, missing: false }
}

/** In barra 1 solo i bot fissati, al lavoro o che cercano te (memoria o proposta in attesa). */
export const inRail = (v: BotView) => !v.config.archived && (v.config.pinned || v.activity !== 'idle' || v.pendingMemory > 0 || v.soulProposal)

/** Ordine della barra 1: fissati prima (per nome), poi gli altri attivi. */
export function railBots(bots: BotView[]): BotView[] {
  return bots.filter(inRail).sort((a, b) => Number(b.config.pinned) - Number(a.config.pinned) || a.config.name.localeCompare(b.config.name, 'en'))
}

export type BotStateFilter = 'all' | 'active' | 'paused' | 'stale' | 'archived'
export type BotFilter = { query: string; group: string; project: string; state: BotStateFilter }
export const EMPTY_FILTER: BotFilter = { query: '', group: '', project: '', state: 'all' }

export const STALE_DAYS = 21
const DAY = 86_400_000

/** «Inattivo da 3 settimane: archiviare?»: niente giri né modifiche da 21 giorni, non fissato. */
export function isStale(v: BotView, now: number): boolean {
  if (v.config.archived || v.config.pinned || v.activity !== 'idle') return false
  const t = Date.parse(v.lastActiveAt || v.config.createdAt)
  return Number.isFinite(t) && now - t >= STALE_DAYS * DAY
}

const fold = (s: string) => s.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase()

/** «Tutti i bot»: cerca in nome, ruolo e gruppo; filtri per gruppo, progetto abilitato, stato. */
export function filterBots(bots: BotView[], f: BotFilter, now: number): BotView[] {
  const words = fold(f.query).split(/\s+/).filter(Boolean)
  const project = f.project.toUpperCase()
  return bots
    .filter((v) => {
      const c = v.config
      if (f.state === 'archived' ? !c.archived : c.archived) return false
      if (f.state === 'active' && v.activity === 'idle') return false
      if (f.state === 'paused' && !c.paused) return false
      if (f.state === 'stale' && !isStale(v, now)) return false
      if (f.group && c.group !== f.group) return false
      if (project && !c.enabledProjects.some((p) => p.toUpperCase() === project)) return false
      if (words.length === 0) return true
      const hay = fold(`${c.name} ${c.role} ${c.group}`)
      return words.every((w) => hay.includes(w))
    })
    .sort((a, b) => Number(b.config.pinned) - Number(a.config.pinned) || a.config.name.localeCompare(b.config.name, 'en'))
}

export const groupsOf = (bots: BotView[]) => [...new Set(bots.map((b) => b.config.group).filter(Boolean))].sort((a, b) => a.localeCompare(b, 'en'))

export const ACTIVITY_LABEL: Record<BotActivity, string> = { idle: 'idle', running: 'working', queued: 'queued', seeking: 'looking for you' }

/** The state in words, for the rail and the list. */
export function stateLabel(v: BotView): string {
  if (v.config.archived) return 'archived'
  if (v.config.paused) return 'paused'
  if (v.activity !== 'idle') return ACTIVITY_LABEL[v.activity]
  if (v.pendingMemory > 0) return v.pendingMemory === 1 ? 'a memory to approve' : `${v.pendingMemory} memories to approve`
  if (v.soulProposal) return 'a rule to approve'
  return 'idle'
}

/** Like `Capability::supports` in Rust: the modes the platform really supports (§6.3). */
export function supportsMode(cap: Capability | undefined, mode: PermissionMode): boolean {
  if (!cap || mode === 'ask') return true
  if (mode === 'approveForMe') return cap.mcpPerTurn === 'yes' && cap.structuredDenials === 'yes'
  return cap.mcpPerTurn === 'yes'
}

export const MODE_LABEL: Record<PermissionMode, string> = {
  ask: 'Ask',
  acceptEdits: 'Accept edits',
  approveForMe: 'Approve for me',
  fullAccess: 'Full access',
}

export const MODE_HELP: Record<PermissionMode, string> = {
  ask: 'Reads everything in the enabled projects; every action becomes a proposal to approve.',
  acceptEdits: 'Works in Session worktrees; proposes new Sessions, terminals and chats in the main folder, and merges.',
  approveForMe: 'Like “Accept edits”, and it also merges the Sessions it started itself.',
  fullAccess: 'Does everything in the enabled projects, the main folder included. Never outside them.',
}

/** Bot colors (names, as in bot.json) → theme CSS variable or fixed color readable on light and dark. */
export const BOT_COLORS: Record<string, string> = {
  indigo: '#5b6ee1',
  teal: '#2a9d8f',
  amber: '#c98a1b',
  rose: '#d0546f',
  violet: '#8b5cf6',
  slate: '#64748b',
  green: '#3f9b4f',
  blue: '#3b82c4',
  pink: '#d65db1',
}
export const colorOf = (name: string) => BOT_COLORS[name] ?? BOT_COLORS.slate
