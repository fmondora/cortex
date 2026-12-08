// T18a: the Knowledge section's read-only sources (bot memories, chat and Session history) per place,
// the items read for their tabs, and which source groups are collapsed. Notes & files stay in
// `state/files.ts`, MCP servers in `state/agentic.ts` (the agentic map). Nothing here writes.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { CortexError, KnowledgeDoc, KnowledgeSources } from '../ipc/types'

export type SourceGroup = 'notes' | 'mcp' | 'memories' | 'history' | 'pinned'
/** The groups of an area, in order; a bot's own place has its folder and its memories. T23a: an area's
 *  «Pinned» group sits above them (`files/KnowledgeSources.tsx`), hidden when empty. */
export const AREA_GROUPS: SourceGroup[] = ['notes', 'mcp', 'memories', 'history']
export const BOT_GROUPS: SourceGroup[] = ['notes', 'memories']

const msg = (e: unknown) => (e as CortexError)?.message ?? String(e)
export const docId = (placeId: string, ref: string) => `${placeId}|${ref}`

type KnowledgeState = {
  api: IpcClient | null
  sources: Record<string, KnowledgeSources>
  errors: Record<string, string | null>
  docs: Record<string, KnowledgeDoc>
  docErrors: Record<string, string | null>
  /** Collapsed groups, per place (all open at first). */
  collapsed: Record<string, SourceGroup[]>

  setApi(api: IpcClient): void
  load(placeId: string): Promise<void>
  /** Reads an item for its tab (again if `fresh`). */
  loadDoc(placeId: string, ref: string, fresh?: boolean): Promise<void>
  toggle(placeId: string, group: SourceGroup): void
}

export const useKnowledge = create<KnowledgeState>()((set, get) => {
  const seq: Record<string, number> = {}
  return {
    api: null,
    sources: {},
    errors: {},
    docs: {},
    docErrors: {},
    collapsed: {},

    setApi(api) {
      if (get().api !== api) set({ api })
    },

    async load(placeId) {
      const api = get().api
      if (!api) return
      const n = (seq[placeId] = (seq[placeId] ?? 0) + 1)
      try {
        const s = await api.knowledgeSources(placeId)
        if (seq[placeId] !== n) return
        set({ sources: { ...get().sources, [placeId]: s }, errors: { ...get().errors, [placeId]: null } })
      } catch (e) {
        if (seq[placeId] === n) set({ errors: { ...get().errors, [placeId]: msg(e) } })
      }
    },

    async loadDoc(placeId, ref, fresh = false) {
      const api = get().api
      const k = docId(placeId, ref)
      if (!api || (get().docs[k] && !fresh)) return
      try {
        const d = await api.readKnowledge(placeId, ref)
        set({ docs: { ...get().docs, [k]: d }, docErrors: { ...get().docErrors, [k]: null } })
      } catch (e) {
        set({ docErrors: { ...get().docErrors, [k]: msg(e) } })
      }
    },

    toggle(placeId, group) {
      const cur = get().collapsed[placeId] ?? []
      set({ collapsed: { ...get().collapsed, [placeId]: cur.includes(group) ? cur.filter((g) => g !== group) : [...cur, group] } })
    },
  }
})
