// T23a: the pinned notes of each area (the «Pinned» group at the top of its Knowledge column). Rust
// holds them (`tauri-areas.json`) and is their only writer: this store asks, shows the answer, and
// reloads on `pins-changed` (a change from here, a move or delete on disk, later Cortex's tools).
// Not the pinned *tabs* of T16a (`state/files.ts` `setPinned`): unrelated.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { CortexError, PinsView } from '../ipc/types'

const msg = (e: unknown) => (e as CortexError)?.message ?? String(e)
const same = (a: string, b: string) => a.toUpperCase() === b.toUpperCase()

type PinsState = {
  api: IpcClient | null
  views: Record<string, PinsView>
  errors: Record<string, string | null>
  /** «… was deleted and unpinned» lines the user closed, per area. */
  dismissed: Record<string, string[]>

  setApi(api: IpcClient): void
  load(projectId: string): Promise<void>
  pin(projectId: string, path: string, index?: number): Promise<void>
  unpin(projectId: string, path: string): Promise<void>
  /** Moves a pinned note from `from` to `to` (indices of the current list). */
  move(projectId: string, from: number, to: number): Promise<void>
  onChanged(projectId: string): void
  dismiss(projectId: string, path: string): void
}

export const usePins = create<PinsState>()((set, get) => {
  const seq: Record<string, number> = {}
  const show = (projectId: string, v: PinsView) => set({ views: { ...get().views, [projectId]: { ...v, projectId } }, errors: { ...get().errors, [projectId]: null } })
  const fail = (projectId: string, e: unknown) => set({ errors: { ...get().errors, [projectId]: msg(e) } })
  /** A change asked here: the answer is the new list (newer loads still win). */
  const ask = async (projectId: string, run: (api: IpcClient) => Promise<PinsView>) => {
    const api = get().api
    if (!api) return
    const n = (seq[projectId] = (seq[projectId] ?? 0) + 1)
    try {
      const v = await run(api)
      if (seq[projectId] === n) show(projectId, v)
    } catch (e) {
      if (seq[projectId] !== n) return
      fail(projectId, e)
      void get().load(projectId)
    }
  }
  return {
    api: null,
    views: {},
    errors: {},
    dismissed: {},

    setApi(api) {
      if (get().api !== api) set({ api })
    },

    async load(projectId) {
      const api = get().api
      if (!api) return
      const n = (seq[projectId] = (seq[projectId] ?? 0) + 1)
      try {
        const v = await api.pinsGet(projectId)
        if (seq[projectId] === n) set({ views: { ...get().views, [projectId]: { ...v, projectId } } })
      } catch (e) {
        if (seq[projectId] === n) fail(projectId, e)
      }
    },

    pin: (projectId, path, index) => ask(projectId, (api) => api.pinNote(projectId, path, index ?? null)),
    unpin: (projectId, path) => ask(projectId, (api) => api.unpinNote(projectId, path)),

    async move(projectId, from, to) {
      const v = get().views[projectId]
      if (!v || from === to || from < 0 || to < 0 || from >= v.paths.length || to >= v.paths.length) return
      const paths = [...v.paths]
      const [p] = paths.splice(from, 1)
      paths.splice(to, 0, p)
      // At once on screen; Rust's answer (or a reload on refusal) settles it.
      show(projectId, { ...v, paths })
      await ask(projectId, (api) => api.pinsReorder(projectId, paths))
    },

    onChanged(projectId) {
      for (const id of Object.keys(get().views)) if (same(id, projectId)) void get().load(id)
    },

    dismiss(projectId, path) {
      const cur = get().dismissed[projectId] ?? []
      if (!cur.includes(path)) set({ dismissed: { ...get().dismissed, [projectId]: [...cur, path] } })
    },
  }
})

/** Is `path` pinned in the area? (false while the list is not loaded) */
export const isPinned = (s: Pick<PinsState, 'views'>, projectId: string, path: string) => !!s.views[projectId]?.paths.includes(path)
