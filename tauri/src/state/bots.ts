// Bot (T5): l'elenco vive in Rust (`<data>/bots/<slug>/bot.json`); qui la copia per la UI, riletta a
// ogni `bots-changed`. Le azioni chiamano Rust e rileggono; gli errori restano in `error`.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { BotConfig, BotDraft, BotsLoad, BotTemplate, BotView, Capability, CortexError, ProjectQueue } from '../ipc/types'

export type BotsState = {
  api: IpcClient | null
  load: BotsLoad | null
  error: string | null
  /** Avviso di un salvataggio (es. modalità abbassata perché la piattaforma non la regge). */
  notice: string | null
  caps: Capability[]
  templates: BotTemplate[]
  queues: Record<string, ProjectQueue>
  newOpen: boolean

  setApi(api: IpcClient): void
  refresh(): Promise<void>
  loadCatalog(): Promise<void>
  setNewOpen(open: boolean): void
  create(draft: BotDraft): Promise<BotView | null>
  update(id: string, config: BotConfig): Promise<BotView | null>
  setFlags(id: string, flags: { pinned?: boolean; paused?: boolean; archived?: boolean }): Promise<void>
  duplicate(id: string): Promise<BotView | null>
  remove(id: string): Promise<string | null>
  setEnabled(botId: string, projectId: string, enabled: boolean): Promise<void>
  setPausedAll(paused: boolean): Promise<void>
  runNow(id: string): Promise<string | null>
  stop(id: string): Promise<void>
  loadQueue(projectId: string): Promise<void>
  setMaxBots(projectId: string, max: number): Promise<void>
  clearMessages(): void
}

const msg = (e: unknown) => (e as CortexError)?.message ?? String(e)

export const useBots = create<BotsState>()((set, get) => {
  let seq = 0
  const run = async <T>(f: (api: IpcClient) => Promise<T>): Promise<T | null> => {
    const api = get().api
    if (!api) return null
    try {
      const r = await f(api)
      set({ error: null })
      return r
    } catch (e) {
      set({ error: msg(e) })
      return null
    } finally {
      void get().refresh()
    }
  }
  return {
    api: null,
    load: null,
    error: null,
    notice: null,
    caps: [],
    templates: [],
    queues: {},
    newOpen: false,

    setApi(api) {
      if (get().api === api) return
      set({ api })
      void get().refresh()
    },

    async refresh() {
      const api = get().api
      if (!api) return
      const n = ++seq
      try {
        const r = await api.listBots()
        if (n === seq) set({ load: r })
      } catch (e) {
        set({ error: msg(e) })
      }
      for (const pid of Object.keys(get().queues)) void get().loadQueue(pid)
    },

    async loadCatalog() {
      const api = get().api
      if (!api || get().caps.length > 0) return
      try {
        const [caps, templates] = await Promise.all([api.botCapabilities(), api.botTemplates()])
        set({ caps, templates })
      } catch (e) {
        set({ error: msg(e) })
      }
    },

    setNewOpen(open) {
      set({ newOpen: open })
      if (open) void get().loadCatalog()
    },

    create: (draft) => run((api) => api.createBot(draft)),

    async update(id, config) {
      const r = await run((api) => api.updateBot(id, config))
      if (r) set({ notice: r.notice })
      return r?.bot ?? null
    },

    async setFlags(id, flags) {
      await run((api) => api.setBotFlags(id, flags))
    },

    duplicate: (id) => run((api) => api.duplicateBot(id)),

    remove: (id) => run((api) => api.deleteBot(id)),

    async setEnabled(botId, projectId, enabled) {
      await run((api) => api.setBotEnabled(botId, projectId, enabled))
    },

    async setPausedAll(paused) {
      await run((api) => api.setBotsPaused(paused))
    },

    async runNow(id) {
      const r = await run((api) => api.runBotNow(id))
      if (!r) return null
      const text = r.status === 'started' ? 'Giro avviato.' : r.status === 'queued' ? `In coda (posizione ${r.position}).` : 'Già in coda.'
      set({ notice: text })
      return text
    },

    async stop(id) {
      await run((api) => api.stopBot(id))
    },

    async loadQueue(projectId) {
      const api = get().api
      if (!api) return
      try {
        const q = await api.projectBotQueue(projectId)
        set({ queues: { ...get().queues, [projectId]: q } })
      } catch (e) {
        set({ error: msg(e) })
      }
    },

    async setMaxBots(projectId, max) {
      const q = await run((api) => api.setProjectMaxBots(projectId, max))
      if (q) set({ queues: { ...get().queues, [projectId]: q } })
    },

    clearMessages() {
      set({ error: null, notice: null })
    },
  }
})

const NONE: BotView[] = []
export const useBotList = () => useBots((s) => s.load?.bots ?? NONE)

/** Il bot selezionato, se c'è. */
export function useBot(id: string | null): BotView | null {
  return useBots((s) => (id ? (s.load?.bots.find((b) => b.config.id === id) ?? null) : null))
}
