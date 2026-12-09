// T22c (I17): the areas' icons. Rust holds them (`tauri-areas.json` `icons`, images in
// `<data>/area-icons/`) and is their only writer: this store asks, and shows the list Rust answers.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { AreaIconView, CortexError } from '../ipc/types'

const msg = (e: unknown) => (e as CortexError)?.message ?? String(e)

type AreaIconsState = {
  api: IpcClient | null
  /** Area UUID (uppercase) → its icon. */
  icons: Record<string, AreaIconView>
  error: string | null
  loaded: boolean

  setApi(api: IpcClient): void
  load(): Promise<void>
  setEmoji(projectId: string, emoji: string): Promise<boolean>
  setLucide(projectId: string, name: string): Promise<boolean>
  setImage(projectId: string, path: string): Promise<boolean>
  remove(projectId: string): Promise<boolean>
  clearError(): void
}

const byId = (list: AreaIconView[]) => Object.fromEntries(list.map((v) => [v.projectId.toUpperCase(), v]))

export const useAreaIcons = create<AreaIconsState>()((set, get) => {
  /** A change: the answer is the whole list; a refusal keeps the list and says why. */
  const ask = async (run: (api: IpcClient) => Promise<AreaIconView[]>) => {
    const api = get().api
    if (!api) return false
    try {
      set({ icons: byId(await run(api)), error: null, loaded: true })
      return true
    } catch (e) {
      set({ error: msg(e) })
      return false
    }
  }
  return {
    api: null,
    icons: {},
    error: null,
    loaded: false,

    setApi(api) {
      if (get().api !== api) set({ api })
    },

    async load() {
      const api = get().api
      if (!api) return
      try {
        set({ icons: byId(await api.areaIcons()), loaded: true })
      } catch (e) {
        set({ error: msg(e) })
      }
    },

    setEmoji: (projectId, emoji) => ask((api) => api.setAreaIcon(projectId, 'emoji', emoji)),
    setLucide: (projectId, name) => ask((api) => api.setAreaIcon(projectId, 'lucide', name)),
    setImage: (projectId, path) => ask((api) => api.setAreaIconImage(projectId, path)),
    remove: (projectId) => ask((api) => api.removeAreaIcon(projectId)),
    clearError: () => set({ error: null }),
  }
})

/** The area's icon, if it has one. */
export const useAreaIcon = (projectId: string | undefined | null) => useAreaIcons((s) => (projectId ? s.icons[projectId.toUpperCase()] : undefined))
