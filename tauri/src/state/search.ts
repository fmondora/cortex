// T18c: the knowledge search (⇧⌘F, the search field in Knowledge): the query, its filters (source group
// and area), the results from Rust's index (debounced, the stale answers dropped) and the index's
// progress. Nothing here writes.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { CortexError, IndexStatus, SearchGroup, SearchResults } from '../ipc/types'

/** Quiet time after the last key before asking Rust. */
export const SEARCH_DEBOUNCE_MS = 150
/** `all`: every area. */
export type AreaFilter = string | 'all'

const msg = (e: unknown) => (e as CortexError)?.message ?? String(e)

type SearchState = {
  api: IpcClient | null
  open: boolean
  query: string
  area: AreaFilter
  /** `null`: every source group. */
  group: SearchGroup | null
  results: SearchResults | null
  pending: boolean
  error: string | null
  status: IndexStatus | null

  setApi(api: IpcClient): void
  /** Opens the search on an area (or every area), optionally with a first query. */
  show(area: AreaFilter, query?: string): void
  hide(): void
  setQuery(q: string): void
  setArea(a: AreaFilter): void
  setGroup(g: SearchGroup | null): void
  /** Asks Rust now (the debounce calls it). */
  run(): Promise<void>
  loadStatus(): Promise<void>
  setStatus(s: IndexStatus): void
  cancelIndex(): Promise<void>
  resumeIndex(): Promise<void>
}

export const useSearch = create<SearchState>()((set, get) => {
  let seq = 0
  let timer: ReturnType<typeof setTimeout> | null = null
  const schedule = () => {
    if (timer) clearTimeout(timer)
    timer = setTimeout(() => {
      timer = null
      void get().run()
    }, SEARCH_DEBOUNCE_MS)
  }
  return {
    api: null,
    open: false,
    query: '',
    area: 'all',
    group: null,
    results: null,
    pending: false,
    error: null,
    status: null,

    setApi(api) {
      if (get().api !== api) set({ api })
    },

    show(area, query) {
      set({ open: true, area, ...(query !== undefined ? { query } : {}) })
      void get().loadStatus()
      if (get().query.trim()) schedule()
    },

    hide() {
      if (timer) clearTimeout(timer)
      timer = null
      seq++
      set({ open: false, pending: false })
    },

    setQuery(q) {
      set({ query: q })
      if (!q.trim()) {
        if (timer) clearTimeout(timer)
        seq++
        set({ results: null, pending: false, error: null })
        return
      }
      set({ pending: true })
      schedule()
    },

    setArea(a) {
      set({ area: a })
      if (get().query.trim()) schedule()
    },

    setGroup(g) {
      set({ group: g })
      if (get().query.trim()) schedule()
    },

    async run() {
      const { api, query, area, group } = get()
      if (!api || !query.trim()) return
      const n = ++seq
      set({ pending: true })
      try {
        const r = await api.searchKnowledge({ query, ...(area === 'all' ? {} : { areas: [area] }), ...(group ? { groups: [group] } : {}) })
        if (n !== seq) return
        set({ results: r, status: r.status, pending: false, error: null })
      } catch (e) {
        if (n === seq) set({ pending: false, error: msg(e) })
      }
    },

    async loadStatus() {
      const api = get().api
      if (!api) return
      try {
        get().setStatus(await api.knowledgeIndexStatus())
      } catch {
        // The status is a hint: the search itself reports its errors.
      }
    },

    setStatus(s) {
      const prev = get().status
      set({ status: s })
      // The index finished (or moved on): the open results catch up.
      if (get().open && get().query.trim() && prev && (prev.state !== s.state || (s.state === 'indexing' && s.items !== prev.items && s.done === s.total))) schedule()
    },

    async cancelIndex() {
      const api = get().api
      if (api) get().setStatus(await api.cancelKnowledgeIndex())
    },

    async resumeIndex() {
      const api = get().api
      if (api) get().setStatus(await api.resumeKnowledgeIndex())
    },
  }
})
