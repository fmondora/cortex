// UI state (Zustand): what arrives at startup, the selection, sidebar 2, the theme.
// Settings are saved in `tauri-settings.json` only if the folder is writable; otherwise they stay in
// memory for the session and the UI says so once.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { AppSettings, AppSettingsPatch, AppStateFile, BootInfo, CortexError, DataDirInfo, Project, ThemeMeta } from '../ipc/types'

export type Selection = { kind: 'project'; id: string } | { kind: 'bot'; id: string } | { kind: 'bots' } | { kind: 'attention' } | { kind: 'running'; /** T28a: only this area's items (the area dot). */ projectId?: string } | { kind: 'cortex' } | { kind: 'none' }

export type AppState = {
  boot: BootInfo | null
  bootError: CortexError | null
  api: IpcClient | null
  settings: AppSettings
  selection: Selection
  prefersDark: boolean
  /** True after the first change while read-only: the banner says so. */
  sessionOnly: boolean
  /** Last save error (not read-only). */
  saveError: string | null
  settingsOpen: boolean
  /** T35: the in-app About view (menu «About …», the rail's update dot, Settings › Updates). */
  aboutOpen: boolean
  /** T22d: the Settings section shown (kept while Settings is closed, saved in `tauri-state.json`). */
  settingsSection: string
  /** Last error of an action on projects. */
  projectError: string | null

  init(boot: BootInfo, api: IpcClient): void
  failBoot(err: CortexError): void
  select(sel: Selection): void
  toggleSidebar2(): void
  updateSettings(patch: AppSettingsPatch): void
  setPrefersDark(dark: boolean): void
  setSettingsOpen(open: boolean): void
  setAboutOpen(open: boolean): void
  setSettingsSection(section: string): void
  /** Rereads `projects.json` (after a change or if it changed on disk). */
  refreshProjects(): Promise<void>
  /** Picks a folder and adds it; returns the new project. */
  addProject(): Promise<Project | null>
  removeProject(id: string): Promise<void>
  renameProject(id: string, name: string): Promise<void>
  setProjectTheme(id: string, themeId: string | null): Promise<void>
  /** The folder became read-only during the session (e.g. Swift app open). */
  setDataDir(info: DataDirInfo): void
  /** Themes listed again (after an import): replaces `boot.themes`. */
  setThemes(themes: ThemeMeta[]): void
  /** Settings already saved by Rust (e.g. from Settings › Chat): only the local copy. */
  applySettings(settings: AppSettings): void
}

export const DEFAULT_SETTINGS: AppSettings = {
  version: 1,
  themeId: 'system',
  variant: 'auto',
  sidebar2Collapsed: false,
  lastLocation: null,
  terminalRenderer: 'webgl',
  claudeRenderer: 'auto',
  chatAutoArchiveDays: 4,
  notesView: 'knowledge',
  editorFont: 'ui-monospace',
  editorFontSize: 14,
}

/** T22d: Settings' sections (`shell/Settings.tsx` shows them in this order); the first is the fallback. */
export const SETTINGS_SECTIONS = ['appearance', 'chat', 'terminal', 'agents', 'data'] as const
export const SETTINGS_FIRST = SETTINGS_SECTIONS[0]

/** The first project, otherwise nothing. */
export const fallbackSelection = (projects: Project[]): Selection => (projects[0] ? { kind: 'project', id: projects[0].id } : { kind: 'none' })

/**
 * Where to reopen (T11): the last place in `tauri-state.json` (project, bot, All bots, Attention,
 * Running) if it holds, otherwise the first project, otherwise nothing. Without state (previous
 * version) the settings' `lastLocation` applies, which since T11 is only read. A bot is checked when
 * the bot list arrives (`resume.ts`).
 */
export function initialSelection(projects: Project[], settings: AppSettings, state?: AppStateFile | null): Selection {
  const fallback = fallbackSelection(projects)
  // T22d: the Cortex chat was the last place (`location` keeps the one before, for older builds).
  if (state?.cortexChat?.open) return { kind: 'cortex' }
  const loc = state ? state.location : settings.lastLocation
  if (!loc) return fallback
  switch (loc.kind) {
    case 'project':
      return loc.id && projects.some((p) => p.id === loc.id) ? { kind: 'project', id: loc.id } : fallback
    case 'bot':
      return loc.id ? { kind: 'bot', id: loc.id } : fallback
    case 'bots':
    case 'attention':
    case 'running':
      return { kind: loc.kind }
    default:
      return fallback
  }
}

/** Who must know about startup (T11: state restore), right after `init`, before the paint. */
type BootListener = (boot: BootInfo, api: IpcClient) => void
const bootListeners = new Set<BootListener>()
export function onBoot(f: BootListener): () => void {
  bootListeners.add(f)
  return () => bootListeners.delete(f)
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
  aboutOpen: false,
  settingsSection: SETTINGS_FIRST,
  projectError: null,

  init(boot, api) {
    set({ boot, api, settings: boot.settings, selection: initialSelection(boot.projects.projects, boot.settings, boot.state), bootError: null })
    for (const f of bootListeners) f(boot, api)
  },

  failBoot(err) {
    set({ bootError: err })
  },

  select(sel) {
    // T11: the place is saved by `resume.ts` in `tauri-state.json`; `lastLocation` is no longer updated.
    set({ selection: sel })
  },

  toggleSidebar2() {
    get().updateSettings({ sidebar2Collapsed: !get().settings.sidebar2Collapsed })
  },

  updateSettings(patch) {
    const { boot, api, settings } = get()
    // T21c: `sidebar2Width: null` removes the key (the default width).
    const { sidebar2Width, ...rest } = patch
    const next: AppSettings = { ...settings, ...rest }
    if (sidebar2Width === null) delete next.sidebar2Width
    else if (sidebar2Width !== undefined) next.sidebar2Width = sidebar2Width
    set({ settings: next })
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

  setThemes(themes) {
    const b = get().boot
    if (b) set({ boot: { ...b, themes } })
  },

  applySettings(settings) {
    set({ settings })
  },

  setPrefersDark(dark) {
    set({ prefersDark: dark })
  },

  setSettingsOpen(open) {
    set({ settingsOpen: open })
  },

  setAboutOpen(open) {
    // About opens over everything; Settings (its link) closes behind it.
    set(open ? { aboutOpen: true, settingsOpen: false } : { aboutOpen: false })
  },

  setSettingsSection(section) {
    set({ settingsSection: section })
  },

  async refreshProjects() {
    const { api, boot } = get()
    if (!api || !boot) return
    try {
      const projects = await api.listProjects()
      const b = get().boot
      if (!b) return
      const sel = get().selection
      const gone = sel.kind === 'project' && !projects.projects.some((p) => p.id === sel.id)
      set({ boot: { ...b, projects }, ...(gone ? { selection: fallbackSelection(projects.projects) } : {}) })
    } catch (e) {
      set({ projectError: (e as CortexError).message })
    }
  },

  async addProject() {
    const api = get().api
    if (!api) return null
    try {
      const path = await api.pickFolder()
      if (!path) return null
      const p = await api.addProject(path)
      await get().refreshProjects()
      set({ projectError: null })
      get().select({ kind: 'project', id: p.id })
      return p
    } catch (e) {
      set({ projectError: (e as CortexError).message })
      return null
    }
  },

  async removeProject(id) {
    const api = get().api
    if (!api) return
    try {
      await api.removeProject(id)
      set({ projectError: null })
      await get().refreshProjects()
    } catch (e) {
      set({ projectError: (e as CortexError).message })
    }
  },

  async renameProject(id, name) {
    const api = get().api
    if (!api) return
    try {
      await api.renameProject(id, name)
      set({ projectError: null })
      await get().refreshProjects()
    } catch (e) {
      set({ projectError: (e as CortexError).message })
    }
  },

  async setProjectTheme(id, themeId) {
    const api = get().api
    if (!api) return
    try {
      await api.setProjectTheme(id, themeId)
      set({ projectError: null })
      await get().refreshProjects()
    } catch (e) {
      set({ projectError: (e as CortexError).message })
    }
  },

  setDataDir(info) {
    const b = get().boot
    if (b) set({ boot: { ...b, dataDir: info } })
  },
}))

/** The selected project, if any. */
export function useSelectedProject(): Project | null {
  return useApp((s) => (s.selection.kind === 'project' ? (s.boot?.projects.projects.find((p) => p.id === (s.selection as { id: string }).id) ?? null) : null))
}
