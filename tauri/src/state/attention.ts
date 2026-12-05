// Attenzioni e «In esecuzione ora» (T3): gli elenchi vivono in Rust (`attentions.json`, registro
// in memoria); qui la copia per la UI, riletta a ogni `attentions-changed` / `running-changed`.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { Attention, AttentionAction, CortexError, RunningItem } from '../ipc/types'

export type AttentionState = {
  api: IpcClient | null
  attentions: Attention[]
  warning: string | null
  running: RunningItem[]
  error: string | null

  setApi(api: IpcClient): void
  load(): Promise<void>
  loadRunning(): Promise<void>
  resolve(id: string, action: AttentionAction): Promise<Attention | null>
  stop(id: string): Promise<void>
}

const msg = (e: unknown) => (e as CortexError)?.message ?? String(e)

export const useAttention = create<AttentionState>()((set, get) => {
  let seq = 0
  let runSeq = 0
  return {
    api: null,
    attentions: [],
    warning: null,
    running: [],
    error: null,

    setApi(api) {
      if (get().api === api) return
      set({ api })
      void get().load()
      void get().loadRunning()
    },

    async load() {
      const api = get().api
      if (!api) return
      const n = ++seq
      try {
        const r = await api.listAttentions()
        if (n === seq) set({ attentions: r.attentions, warning: r.warning })
      } catch (e) {
        set({ error: msg(e) })
      }
    },

    async loadRunning() {
      const api = get().api
      if (!api) return
      const n = ++runSeq
      try {
        const r = await api.listRunning()
        if (n === runSeq) set({ running: r })
      } catch (e) {
        set({ error: msg(e) })
      }
    },

    async resolve(id, action) {
      const api = get().api
      if (!api) return null
      // Subito fuori dalla lista: l'evento da Rust conferma (o la rimette).
      set({ attentions: get().attentions.filter((a) => a.id !== id) })
      try {
        const a = await api.resolveAttention(id, action)
        set({ error: null })
        return a
      } catch (e) {
        set({ error: msg(e) })
        void get().load()
        return null
      }
    },

    async stop(id) {
      const api = get().api
      if (!api) return
      try {
        await api.stopRunning(id)
        set({ error: null })
      } catch (e) {
        set({ error: msg(e) })
        void get().loadRunning()
      }
    },
  }
})
