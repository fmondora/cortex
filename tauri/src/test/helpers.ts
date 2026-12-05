// Dati finti solo per i test: nessun dato finto vive nel codice dell'app.
import { vi } from 'vitest'
import type { IpcClient } from '../ipc/client'
import type { BootInfo, Project } from '../ipc/types'
import { DEFAULT_SETTINGS, useApp } from '../state/store'

const initial = useApp.getState()

export function resetStore() {
  useApp.setState({ ...initial, settings: DEFAULT_SETTINGS, selection: { kind: 'none' }, sessionOnly: false, settingsOpen: false, boot: null, api: null, prefersDark: false })
}

export const project = (id: string, name: string, extra: Partial<Project> = {}): Project => ({
  id,
  name,
  rootPath: `/tmp/cortex-test/${name}`,
  dateAdded: '2026-12-01T08:00:00Z',
  themeId: null,
  missing: false,
  ...extra,
})

export const THREE = [
  project('3F2504E0-4F89-11D3-9A0C-0305E82C3301', 'alfa'),
  project('9B1DEB4D-3B7D-4BAD-9BDD-2B0D7B3DCB6D', 'beta', { themeId: 'teamsystem' }),
  project('1B4E28BA-2FA1-11D2-883F-0016D3CCA427', 'gamma mancante', { missing: true }),
]

export function makeBoot(over: Partial<BootInfo> = {}): BootInfo {
  return {
    appVersion: '0.1.0',
    dataDir: { path: '/tmp/cortex-test', isolated: true, writable: true, readonlyReason: null },
    projects: { projects: THREE, warning: null },
    settings: DEFAULT_SETTINGS,
    settingsWarning: null,
    themes: [
      { id: 'system', name: 'Chiaro e Scuro', custom: false },
      { id: 'teamsystem', name: 'TeamSystem', custom: false },
      { id: 'sacredspace', name: 'SacredSpace', custom: false },
    ],
    smoke: false,
    ...over,
  }
}

export function fakeApi(boot: BootInfo = makeBoot()) {
  const api = {
    bootInfo: vi.fn(async () => boot),
    listProjects: vi.fn(async () => boot.projects),
    setSettings: vi.fn(async (patch) => ({ ...boot.settings, ...patch })),
    smokeReport: vi.fn(async () => undefined),
  } satisfies IpcClient
  return api
}
