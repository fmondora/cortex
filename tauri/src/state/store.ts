// Stato dell'interfaccia (Zustand): ciò che arriva all'avvio, la selezione, la barra 2, il tema.
// Le impostazioni si salvano in `tauri-settings.json` solo se la cartella è scrivibile; altrimenti
// restano in memoria per la sessione e la UI lo dice una volta.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { AppSettings, AppSettingsPatch, BootInfo, CortexError, Project } from '../ipc/types'

export type Selection = { kind: 'project'; id: string } | { kind: 'attention' } | { kind: 'running' } | { kind: 'none' }

export type AppState = {
  boot: BootInfo | null
  bootError: CortexError | null
  api: IpcClient | null
  settings: AppSettings
  selection: Selection
  prefersDark: boolean
  /** Vero dopo la prima modifica in sola lettura: il banner lo dice. */
  sessionOnly: boolean
  /** Ultimo errore di salvataggio (non in sola lettura). */
  saveError: string | null
  settingsOpen: boolean

  init(boot: BootInfo, api: IpcClient): void
  failBoot(err: CortexError): void
  select(sel: Selection): void
  toggleSidebar2(): void
  updateSettings(patch: AppSettingsPatch): void
  setPrefersDark(dark: boolean): void
  setSettingsOpen(open: boolean): void
}

export const DEFAULT_SETTINGS: AppSettings = { version: 1, themeId: 'system', variant: 'auto', sidebar2Collapsed: false, lastLocation: null }

/** Dove riaprire: l'ultimo progetto se esiste ancora, altrimenti il primo, altrimenti niente. */
export function initialSelection(projects: Project[], settings: AppSettings): Selection {
  const last = settings.lastLocation
  if (last?.kind === 'project' && projects.some((p) => p.id === last.id)) return { kind: 'project', id: last.id }
  return projects[0] ? { kind: 'project', id: projects[0].id } : { kind: 'none' }
}

const prefersDarkNow = () => typeof window !== 'undefined' && typeof window.matchMedia === 'function' && window.matchMedia('(prefers-color-scheme: dark)').matches

export const useApp = create<AppState>()((set, get) => ({
  boot: null,
  bootError: null,
  api: null,
  settings: DEFAULT_SETTINGS,
  selection: { kind: 'none' },
  prefersDark: prefersDarkNow(),
  sessionOnly: false,
  saveError: null,
  settingsOpen: false,

  init(boot, api) {
    set({ boot, api, settings: boot.settings, selection: initialSelection(boot.projects.projects, boot.settings), bootError: null })
  },

  failBoot(err) {
    set({ bootError: err })
  },

  select(sel) {
    set({ selection: sel })
    if (sel.kind === 'project') {
      const last = get().settings.lastLocation
      if (last?.kind !== 'project' || last.id !== sel.id) get().updateSettings({ lastLocation: { kind: 'project', id: sel.id } })
    }
  },

  toggleSidebar2() {
    get().updateSettings({ sidebar2Collapsed: !get().settings.sidebar2Collapsed })
  },

  updateSettings(patch) {
    const { boot, api, settings } = get()
    set({ settings: { ...settings, ...patch } })
    if (!boot || !api) return
    if (!boot.dataDir.writable) {
      if (!get().sessionOnly) set({ sessionOnly: true })
      return
    }
    api.setSettings(patch).then(
      () => set({ saveError: null }),
      (e: CortexError) => (e.kind === 'readOnly' ? set({ sessionOnly: true }) : set({ saveError: e.message })),
    )
  },

  setPrefersDark(dark) {
    set({ prefersDark: dark })
  },

  setSettingsOpen(open) {
    set({ settingsOpen: open })
  },
}))

/** Il progetto selezionato, se c'è. */
export function useSelectedProject(): Project | null {
  return useApp((s) => (s.selection.kind === 'project' ? (s.boot?.projects.projects.find((p) => p.id === (s.selection as { id: string }).id) ?? null) : null))
}
