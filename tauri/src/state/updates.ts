// T25a: the in-app updater's state; T35 (I34): shown in About, with the dot on the rail. Rust owns it
// (`updates.rs`) and sends `update-changed`; this store asks and shows. Nothing downloads except
// `download()`, which only the Download button calls; nothing installs except Restart now or a quit.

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
  /** T35: downloads and verifies; the update is then kept on disk («Restart now» / «Later»). */
  download(api: IpcClient): Promise<void>
  cancel(api: IpcClient): Promise<void>
  later(api: IpcClient): Promise<void>
  restartNow(api: IpcClient): Promise<void>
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
    download: (api) => run(() => api.updaterDownload()),
    cancel: (api) => run(() => api.updaterCancel()),
    later: (api) => run(() => api.updaterLater()),
    restartNow: (api) => run(() => api.updaterRestartNow()),
  }
})

/**
 * The dot on the rail (T35: it opens About): an update was found and still asks for something: to be
 * downloaded, or (downloaded) a Restart now / Later answer. Not after «Later», nor while installing.
 */
export const updateFound = (v: UpdateView | null) =>
  !!v?.update && !['later', 'installing', 'recorded'].includes(v.state.kind)
