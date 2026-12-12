// T31c: the agents an area chat can have. Claude Code takes today's path; Codex, Qwen Code and Grok
// Build answer read-only through the bots' engine adapters; Gemini has no headless engine in Cortex.
// Enabled = detected (`detect_agents`) and, for another agent, an engine whose headless stream-JSON
// turn and read-only turn the probe verified (`bot_capabilities`, from `tauri/engines-probe.json`).

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { AgentInfo, Capability } from '../ipc/types'

export type ChatAgentId = 'claude' | 'codex' | 'qwen' | 'grok' | 'gemini'
export type ChatAgentChoice = { id: ChatAgentId; label: string; enabled: boolean; reason: string | null }

export const CHAT_AGENTS: { id: ChatAgentId; label: string }[] = [
  { id: 'claude', label: 'Claude Code' },
  { id: 'codex', label: 'Codex' },
  { id: 'qwen', label: 'Qwen Code' },
  { id: 'grok', label: 'Grok' },
  { id: 'gemini', label: 'Gemini' },
]

export const NOT_IN_PATH = 'Not found in PATH'
export const NO_ENGINE = 'No headless engine in Cortex'
export const EDIT_CLAUDE_ONLY = 'Edit is Claude Code only for now'

/** The label of a chat's agent (absent: Claude Code). */
export const agentLabel = (id?: string | null) => CHAT_AGENTS.find((a) => a.id === (id || 'claude'))?.label ?? id ?? 'Claude Code'

/** Why an engine cannot answer area chats (`null`: it can), as Rust's `area_agents::usable`. */
export function engineReason(id: ChatAgentId, caps: Capability[]): string | null {
  if (id === 'claude') return null
  if (id === 'gemini') return NO_ENGINE
  const c = caps.find((x) => x.provider === id)
  if (!c) return NO_ENGINE
  if (c.headless !== 'yes' || c.streamJson !== 'yes') return c.note ?? `${c.label}: not verified yet.`
  if (c.readOnlyTurn !== 'yes') return `Read-only not verified: run scripts/probe-engines.sh ${id}`
  return null
}

/** The picker's rows. `agents` null: not detected yet (Claude Code stays enabled, today's path). */
export function chatAgentChoices(agents: AgentInfo[] | null, caps: Capability[]): ChatAgentChoice[] {
  return CHAT_AGENTS.map(({ id, label }) => {
    const found = agents?.find((a) => a.kind === id)
    const state = found?.detection?.state
    const missing = id === 'claude' ? state === 'unavailable' : state !== 'available'
    const reason = missing ? NOT_IN_PATH : engineReason(id, caps)
    return { id, label, enabled: reason === null, reason }
  })
}

/** What a plain «New chat» click uses: the area default when it is usable, else Claude Code (with a
 *  one-line note when a default is set but no longer usable). */
export function plainChoice(defaultAgent: string | undefined, choices: ChatAgentChoice[]): { agent: ChatAgentId; note: string | null } {
  if (!defaultAgent || defaultAgent === 'claude') return { agent: 'claude', note: null }
  const c = choices.find((x) => x.id === defaultAgent)
  if (c?.enabled) return { agent: c.id, note: null }
  return { agent: 'claude', note: `Default agent ${agentLabel(defaultAgent)} not usable (${c?.reason ?? 'unknown agent'}): new chats use Claude Code.` }
}

type ChatAgentsState = {
  api: IpcClient | null
  /** Area UUID (uppercase) → the agent of its new chats. */
  defaults: Record<string, string>
  error: string | null
  setApi(api: IpcClient): void
  load(): Promise<void>
  setDefault(projectId: string, agent: string | null): Promise<void>
}

const errMessage = (e: unknown) => (e as { message?: string })?.message ?? String(e)

export const useChatAgents = create<ChatAgentsState>()((set, get) => ({
  api: null,
  defaults: {},
  error: null,
  setApi: (api) => set({ api }),
  async load() {
    const api = get().api
    if (!api) return
    try {
      set({ defaults: await api.areaDefaultAgents(), error: null })
    } catch (e) {
      set({ error: errMessage(e) })
    }
  },
  async setDefault(projectId, agent) {
    const api = get().api
    if (!api) return
    try {
      set({ defaults: await api.setAreaDefaultAgent(projectId, agent === 'claude' ? null : agent), error: null })
    } catch (e) {
      set({ error: errMessage(e) })
    }
  },
}))

/** The area's default agent id (absent: Claude Code). */
export const defaultAgentOf = (defaults: Record<string, string>, projectId: string) => defaults[projectId.toUpperCase()]
