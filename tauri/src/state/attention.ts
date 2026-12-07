// Attention and «Running now» (T3): the lists live in Rust (`attentions.json`, in-memory registry);
// here the copy for the UI, reread at every `attentions-changed` / `running-changed`.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { Attention, AttentionAction, CortexError, RunningItem, TriageItem } from '../ipc/types'

export type AttentionState = {
  api: IpcClient | null
  attentions: Attention[]
  warning: string | null
  running: RunningItem[]
  error: string | null
  /** T20b: «To triage» (notes tagged #triage), loaded when the Attention page shows. */
  triage: TriageItem[]

  setApi(api: IpcClient): void
  loadTriage(): Promise<void>
  markHandled(key: string): Promise<void>
  load(): Promise<void>
  loadRunning(): Promise<void>
  resolve(id: string, action: AttentionAction): Promise<Attention | null>
  stop(id: string): Promise<void>
}

const msg = (e: unknown) => (e as CortexError)?.message ?? String(e)

export const useAttention = create<AttentionState>()((set, get) => {
  let seq = 0
  let runSeq = 0
  let triageSeq = 0
  return {
    api: null,
    attentions: [],
    warning: null,
    running: [],
    error: null,
    triage: [],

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

    async loadTriage() {
      const api = get().api
      if (!api) return
      const n = ++triageSeq
      try {
        const r = await api.listTriage()
        if (n === triageSeq) set({ triage: r })
      } catch (e) {
        set({ error: msg(e) })
      }
    },

    async markHandled(key) {
      const api = get().api
      if (!api) return
      try {
        await api.markTriageHandled(key)
        set({ error: null })
      } catch (e) {
        set({ error: msg(e) })
      }
      await get().loadTriage()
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
      // Out of the list right away: the event from Rust confirms (or puts it back).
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
