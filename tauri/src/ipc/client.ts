// Wrapper tipizzati di `invoke`. Il resto dell'app parla con Rust solo da qui.

import { invoke } from '@tauri-apps/api/core'
import { isBootInfo, isCortexError, type AppSettings, type AppSettingsPatch, type BootInfo, type CortexError, type ProjectsLoad, type SmokeReport } from './types'

export type IpcClient = {
  bootInfo(): Promise<BootInfo>
  listProjects(): Promise<ProjectsLoad>
  setSettings(patch: AppSettingsPatch): Promise<AppSettings>
  smokeReport(report: SmokeReport): Promise<void>
}

/** Ogni errore diventa un `CortexError` (`{ kind, message }`), anche quelli che non vengono da Rust. */
export function toCortexError(e: unknown): CortexError {
  if (isCortexError(e)) return e
  return { kind: 'io', message: e instanceof Error ? e.message : String(e) }
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args)
  } catch (e) {
    throw toCortexError(e)
  }
}

export const tauriClient: IpcClient = {
  async bootInfo() {
    const b = await call<unknown>('boot_info')
    if (!isBootInfo(b)) throw { kind: 'invalidData', message: 'Risposta di avvio inattesa dal processo Rust.' } satisfies CortexError
    return b
  },
  listProjects: () => call<ProjectsLoad>('list_projects'),
  setSettings: (patch) => call<AppSettings>('set_settings', { patch }),
  smokeReport: (report) => call<void>('smoke_report', { report }),
}
