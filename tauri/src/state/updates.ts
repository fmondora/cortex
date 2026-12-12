// T25a: the in-app updater's state for Settings › Updates and the dot on the Settings entry. Rust owns
// it (`updates.rs`) and sends `update-changed`; this store asks and shows. Nothing downloads or installs
// except `install()`, which only the Install button calls.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { CortexError, UpdateView } from '../ipc/types'

const msg = (e: unknown) => (e as CortexError)?.message ?? String(e)

type UpdatesState = {
  view: UpdateView | null
  /** A command that failed (not a check: that one is in `view.state`). */
  error: string | null
  set(view: UpdateView): void
  load(api: IpcClient): Promise<void>
  /** After the first paint: the first check may start (nothing in an inert build). */
  windowShown(api: IpcClient): Promise<void>
  check(api: IpcClient): Promise<void>
  install(api: IpcClient): Promise<void>
  restart(api: IpcClient): Promise<void>
  /** T30c (Windows): «Install and restart», only from «Ready to install». */
  installAndRestart(api: IpcClient): Promise<void>
}

export const useUpdates = create<UpdatesState>()((set) => {
  const run = async (f: () => Promise<UpdateView | void>) => {
    try {
      const v = await f()
      set(v ? { view: v, error: null } : { error: null })
    } catch (e) {
      set({ error: msg(e) })
    }
  }
  return {
    view: null,
    error: null,
    set: (view) => set({ view }),
    load: (api) => run(() => api.updaterStatus()),
    windowShown: (api) => run(() => api.updaterWindowShown()),
    check: (api) => run(() => api.updaterCheck()),
    install: (api) => run(() => api.updaterInstall()),
    restart: (api) => run(() => api.updaterRestart()),
    installAndRestart: (api) => run(() => api.updaterInstallAndRestart()),
  }
})

/** The dot on the Settings entry: an update was found and is not installed yet (T30c: nor installing). */
export const updateFound = (v: UpdateView | null) => !!v?.update && v.state.kind !== 'restartToFinish' && v.state.kind !== 'installing'
