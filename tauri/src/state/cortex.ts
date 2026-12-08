// T23b: Cortex's actions as the UI shows them (transcript lines, the toast, Undo), the areas where
// Cortex may not act, and the navigation of `cortex_open`. Rust is the only writer of the action log
// (`<data>/cortex/actions.jsonl`): this store keeps its last view of each action.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { CortexAction, CortexError, CortexOpen } from '../ipc/types'
import { useApp, type Selection } from './store'
import { useWork, type Pane } from './work'
import { useAgentic } from './agentic'
import { openInPane } from '../files/FilesPane'

/** How long the toast stays (ms). */
export const TOAST_MS = 6_000

/** Where the user was before a `cortex_open`: Undo goes back there. */
type Location = { selection: Selection; pane: Pane | null }

export type CortexState = {
  api: IpcClient | null
  actions: Record<string, CortexAction>
  /** The action the toast shows (one at a time). */
  toast: string | null
  /** Areas where «Cortex may act here» is off. */
  off: string[]
  previous: Record<string, Location>
  /** The last refusal per action (an Undo refused, a Create that failed), shown on its line. */
  errors: Record<string, string>
  error: string | null

  setApi(api: IpcClient): void
  load(chatId: string): Promise<void>
  loadOff(): Promise<void>
  onAction(a: CortexAction): void
  onOpen(e: CortexOpen): void
  undo(actionId: string): Promise<void>
  confirm(actionId: string, create: boolean): Promise<void>
  setAllowed(projectId: string, allowed: boolean): Promise<void>
  dismissToast(): void
}

const errMessage = (e: unknown) => (e as CortexError)?.message ?? String(e)
const without = (r: Record<string, string>, k: string) => {
  const next = { ...r }
  delete next[k]
  return next
}

let toastTimer: ReturnType<typeof setTimeout> | null = null

function here(): Location {
  const selection = useApp.getState().selection
  return { selection, pane: selection.kind === 'project' ? (useWork.getState().pane[selection.id] ?? null) : null }
}

/** Undo is offered when the action can still be undone: an open only in the launch that made it
 *  (where you were before it is not saved). */
export const canUndo = (a: CortexAction, previous: Record<string, unknown>) => a.state === 'done' && a.undoable && (a.tool !== 'cortex_open' || a.id in previous)

/** The quick switcher's navigation, driven by Cortex. */
export function navigate(e: CortexOpen) {
  const select = useApp.getState().select
  const pid = e.projectId
  switch (e.target) {
    case 'bot':
      if (e.botId) select({ kind: 'bot', id: e.botId })
      return
    case 'area':
      if (pid) select({ kind: 'project', id: pid })
      return
    case 'note':
      if (pid && e.path) {
        select({ kind: 'project', id: pid })
        openInPane(pid, e.path)
      }
      return
    case 'pane':
      if (pid && e.pane) {
        select({ kind: 'project', id: pid })
        useWork.getState().setPane(pid, e.pane as Pane)
      }
      return
    case 'pipeline':
      if (pid && e.pipelineId) {
        select({ kind: 'project', id: pid })
        useAgentic.getState().go(pid, { type: 'pipeline', id: e.pipelineId })
        useWork.getState().setPane(pid, 'agents')
      }
      return
  }
}

function goBack(at: Location) {
  useApp.getState().select(at.selection)
  if (at.selection.kind === 'project' && at.pane) useWork.getState().setPane(at.selection.id, at.pane)
}

export const useCortex = create<CortexState>()((set, get) => {
  const showToast = (id: string) => {
    if (toastTimer) clearTimeout(toastTimer)
    set({ toast: id })
    toastTimer = setTimeout(() => {
      toastTimer = null
      if (get().toast === id) set({ toast: null })
    }, TOAST_MS)
  }

  return {
    api: null,
    actions: {},
    toast: null,
    off: [],
    previous: {},
    errors: {},
    error: null,

    setApi(api) {
      set({ api })
    },

    async load(chatId) {
      const api = get().api
      if (!api) return
      try {
        const list = await api.cortexActions(chatId)
        set((s) => ({ actions: { ...s.actions, ...Object.fromEntries(list.map((a) => [a.id, a])) } }))
      } catch (e) {
        set({ error: errMessage(e) })
      }
    },

    async loadOff() {
      const api = get().api
      if (!api) return
      try {
        set({ off: await api.cortexOffAreas() })
      } catch (e) {
        set({ error: errMessage(e) })
      }
    },

    onAction(a) {
      const before = get().actions[a.id]
      set((s) => ({ actions: { ...s.actions, [a.id]: a } }))
      // A new action, or a pending note just created: the toast offers Undo.
      if (a.state === 'done' && before?.state !== 'done') showToast(a.id)
      else if (a.state !== 'done' && get().toast === a.id) get().dismissToast()
    },

    onOpen(e) {
      set((s) => ({ previous: { ...s.previous, [e.actionId]: here() } }))
      navigate(e)
    },

    async undo(actionId) {
      const api = get().api
      if (!api) return
      const known = get().actions[actionId]
      if (known?.tool === 'cortex_open' && !(actionId in get().previous)) {
        set((s) => ({ errors: { ...s.errors, [actionId]: 'Cortex no longer knows where you were before this: nothing to undo.' } }))
        return
      }
      try {
        const a = await api.cortexUndo(actionId)
        get().onAction(a)
        const back = get().previous[actionId]
        if (a.tool === 'cortex_open' && back) goBack(back)
        set((s) => ({ errors: without(s.errors, actionId) }))
      } catch (e) {
        set((s) => ({ errors: { ...s.errors, [actionId]: errMessage(e) } }))
      }
    },

    async confirm(actionId, create) {
      const api = get().api
      if (!api) return
      try {
        get().onAction(await api.cortexConfirm(actionId, create))
        set((s) => ({ errors: without(s.errors, actionId) }))
      } catch (e) {
        set((s) => ({ errors: { ...s.errors, [actionId]: errMessage(e) } }))
      }
    },

    async setAllowed(projectId, allowed) {
      const api = get().api
      if (!api) return
      try {
        set({ off: await api.setCortexAllowed(projectId, allowed), error: null })
      } catch (e) {
        set({ error: errMessage(e) })
      }
    },

    dismissToast() {
      if (toastTimer) clearTimeout(toastTimer)
      toastTimer = null
      set({ toast: null })
    },
  }
})
