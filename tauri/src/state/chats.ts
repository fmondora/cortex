// Stato delle chat (Zustand): indice per progetto, chat aperte, turni in corso, bozze.
// Gli eventi di un turno arrivano su un Channel e si accodano; si applicano tutti insieme una volta
// per fotogramma (requestAnimationFrame, con un timer di riserva se la finestra è nascosta).
// A fine turno la chat si rilegge dal disco: la verità è il file scritto da Rust.

import { create } from 'zustand'
import { useApp } from './store'
import { takeRestoredChat } from './restoreSeed'
import type { IpcClient, OnChatEvent } from '../ipc/client'
import type { ChatEvent, ChatMode, ChatSummary, ChatWorkspace, Conversation, CortexError, GrantScope, LockOwner, Message, PermissionGrant } from '../ipc/types'

export const DEFAULT_TITLE = 'Nuova conversazione'
/** Archiviazione automatica (solo vista, nessun file cambia): giorni di inattività. *Default, modificabile.* */
export const AUTO_ARCHIVE_DAYS = 4
/** Chat recenti in barra 2. */
export const RECENT_COUNT = 5

export type Turn = {
  turnId: string | null
  /** Secondi senza output: «bloccato?». */
  stalled: number | null
  /** La cartella era occupata: il turno gira in sola lettura. */
  lockedBy: LockOwner | null
}

type ProjectIndex = { chats: ChatSummary[]; warnings: string[]; loaded: boolean }

export type ChatsState = {
  api: IpcClient | null
  indexes: Record<string, ProjectIndex>
  convs: Record<string, Conversation>
  /** Chat aperta per progetto. */
  current: Record<string, string | null>
  turns: Record<string, Turn>
  /** Errore dell'ultima azione su una chat (sola lettura, conflitto, …). */
  errors: Record<string, string | null>
  drafts: Record<string, string>
  /** Proprietari dei lock per cartella (evento `lock-changed`). */
  locks: Record<string, LockOwner | null>
  /** Cresce a ogni `lock-changed`: chi mostra un lock lo richiede a Rust (percorsi canonici). */
  lockVersion: number

  setApi(api: IpcClient): void
  loadIndex(projectId: string): Promise<void>
  openChat(projectId: string, chatId: string): Promise<void>
  /** Apre l'ultima chat attiva del progetto, se c'è. */
  openLatest(projectId: string): Promise<void>
  newChat(projectId: string): Promise<string | null>
  rename(projectId: string, chatId: string, title: string): Promise<void>
  archive(projectId: string, chatId: string, archived: boolean): Promise<void>
  duplicate(projectId: string, chatId: string): Promise<void>
  setMode(projectId: string, chatId: string, mode: ChatMode, confirm?: boolean): Promise<CortexError | null>
  setWorkspace(projectId: string, chatId: string, ws: ChatWorkspace): Promise<void>
  setDraft(chatId: string, text: string): void
  send(projectId: string, chatId: string, text: string, onFinished?: () => void): Promise<boolean>
  retry(projectId: string, chatId: string): Promise<void>
  restartWithSummary(projectId: string, chatId: string): Promise<void>
  allow(projectId: string, chatId: string, noticeId: string, grant: PermissionGrant, scope: GrantScope, confirmMainFolderWrite?: boolean): Promise<void>
  dismiss(projectId: string, chatId: string, noticeId: string): Promise<void>
  stop(chatId: string): void
  continueWaiting(chatId: string): void
  setLock(path: string, owner: LockOwner | null): void
  clearError(chatId: string): void
}

/* ---------- Funzioni pure (testate) ---------- */

/** Il titolo dal primo messaggio, come Swift: prima riga, 50 caratteri. */
export function titleFrom(text: string): string {
  const line = text.trim().split('\n')[0]?.trim() ?? ''
  if (!line) return DEFAULT_TITLE
  return [...line].length > 50 ? [...line].slice(0, 50).join('') + '…' : line
}

/**
 * Recenti e Archiviate: le archiviate a mano, quelle ferme da `days` giorni (Impostazioni › Chat,
 * 4 di default, 0 = mai) e quelle oltre le prime 5.
 */
export function splitChats(
  chats: ChatSummary[],
  now: number,
  active: (id: string) => boolean = () => false,
  days: number = AUTO_ARCHIVE_DAYS,
): { recent: ChatSummary[]; archived: ChatSummary[] } {
  const byActivity = [...chats].sort((a, b) => b.updatedAt.localeCompare(a.updatedAt) || b.id.localeCompare(a.id))
  const limit = days > 0 ? days * 24 * 3600 * 1000 : Infinity
  const recent: ChatSummary[] = []
  const archived: ChatSummary[] = []
  for (const c of byActivity) {
    const stale = now - Date.parse(c.updatedAt) > limit
    if (active(c.id) || (!c.archived && !stale && recent.length < RECENT_COUNT)) recent.push(c)
    else archived.push(c)
  }
  return { recent, archived }
}

const upsert = (messages: Message[], id: string, make: () => Message, change: (m: Message) => Message): Message[] => {
  const i = messages.findIndex((m) => m.id === id)
  if (i === -1) return [...messages, make()]
  const next = messages.slice()
  next[i] = change(messages[i])
  return next
}

const nowIso = () => new Date().toISOString()

/** Applica un evento del turno alla chat in memoria. Pura. */
export function applyEvent(conv: Conversation, e: ChatEvent): Conversation {
  switch (e.type) {
    case 'turnStarted': {
      if (!e.userMessageId) return conv
      let i = conv.messages.length - 1
      while (i >= 0 && !(conv.messages[i].role === 'user' && conv.messages[i].id.startsWith('local-'))) i--
      if (i < 0) return conv
      const messages = conv.messages.slice()
      messages[i] = { ...messages[i], id: e.userMessageId }
      return { ...conv, messages }
    }
    case 'textDelta':
      return {
        ...conv,
        messages: upsert(
          conv.messages,
          e.messageId,
          () => ({ id: e.messageId, role: 'assistant', text: e.text, date: nowIso(), status: 'streaming' }),
          (m) => ({ ...m, text: e.replace ? e.text : m.text + e.text }),
        ),
      }
    case 'toolStarted':
    case 'toolFinished': {
      const status = e.type === 'toolFinished' ? e.status : 'streaming'
      return {
        ...conv,
        messages: upsert(
          conv.messages,
          e.messageId,
          () => ({ id: e.messageId, role: 'tool', text: '', date: nowIso(), status, tool: e.tool }),
          (m) => ({ ...m, tool: e.tool, status }),
        ),
      }
    }
    case 'permissionDenied':
      return {
        ...conv,
        messages: upsert(
          conv.messages,
          e.messageId,
          () => ({ id: e.messageId, role: 'system', text: 'Permessi negati.', date: nowIso(), status: 'complete', permissionNotice: e.notice }),
          (m) => ({ ...m, permissionNotice: e.notice }),
        ),
      }
    case 'failed':
      return {
        ...conv,
        messages: upsert(
          conv.messages,
          e.messageId,
          () => ({ id: e.messageId, role: 'system', text: e.failure.lines.join('\n'), date: nowIso(), status: 'error', failure: e.failure }),
          (m) => ({ ...m, failure: e.failure, status: 'error' }),
        ),
      }
    case 'finished': {
      const end = e.status === 'complete' ? 'complete' : 'interrupted'
      return { ...conv, turnActive: false, messages: conv.messages.map((m) => (m.status === 'streaming' ? { ...m, status: end } : m)) }
    }
    case 'stalled':
      return conv
  }
}

/* ---------- Coda per fotogramma ---------- */

type Queued = { chatId: string; event: ChatEvent }
let queue: Queued[] = []
let scheduled = false
let queueFlush: () => void = () => undefined

function schedule(flush: () => void) {
  if (scheduled) return
  scheduled = true
  let done = false
  const run = () => {
    if (done) return
    done = true
    scheduled = false
    flush()
  }
  if (typeof requestAnimationFrame === 'function') requestAnimationFrame(run)
  // Riserva: con la finestra nascosta (smoke) rAF può non arrivare.
  setTimeout(run, 50)
}

const errMessage = (e: unknown) => (e as CortexError)?.message ?? String(e)

export const useChats = create<ChatsState>()((set, get) => {
  const finishedCallbacks = new Map<string, () => void>()

  function flush() {
    const batch = queue
    queue = []
    if (batch.length === 0) return
    const finished: string[] = []
    set((s) => {
      const convs = { ...s.convs }
      const turns = { ...s.turns }
      for (const { chatId, event } of batch) {
        const conv = convs[chatId]
        if (conv) convs[chatId] = applyEvent(conv, event)
        const t = turns[chatId]
        if (event.type === 'finished') {
          delete turns[chatId]
          finished.push(chatId)
        } else if (t) {
          if (event.type === 'stalled') turns[chatId] = { ...t, stalled: event.seconds }
          else if (event.type === 'turnStarted') turns[chatId] = { ...t, turnId: event.turnId, stalled: null, lockedBy: event.readOnlyBecauseLocked ? event.lockOwner : null }
          else if (t.stalled !== null) turns[chatId] = { ...t, stalled: null }
        }
      }
      return { convs, turns }
    })
    for (const chatId of finished) {
      const conv = get().convs[chatId]
      if (conv) {
        void get().openChat(conv.projectID, chatId).then(() => {
          const cb = finishedCallbacks.get(chatId)
          finishedCallbacks.delete(chatId)
          cb?.()
        })
        void get().loadIndex(conv.projectID)
      }
    }
  }

  queueFlush = flush

  const sink =
    (chatId: string): OnChatEvent =>
    (event) => {
      queue.push({ chatId, event })
      schedule(flush)
    }

  const beginTurn = (chatId: string) => set((s) => ({ turns: { ...s.turns, [chatId]: { turnId: null, stalled: null, lockedBy: null } }, errors: { ...s.errors, [chatId]: null } }))

  const failStart = (chatId: string, e: unknown) =>
    set((s) => {
      const turns = { ...s.turns }
      delete turns[chatId]
      return { turns, errors: { ...s.errors, [chatId]: errMessage(e) } }
    })

  /** Aggiorna il riassunto nell'indice senza ricaricarlo. */
  const putSummary = (projectId: string, summary: ChatSummary) =>
    set((s) => {
      const idx = s.indexes[projectId] ?? { chats: [], warnings: [], loaded: true }
      const chats = idx.chats.some((c) => c.id === summary.id) ? idx.chats.map((c) => (c.id === summary.id ? summary : c)) : [summary, ...idx.chats]
      const conv = s.convs[summary.id]
      const convs = conv ? { ...s.convs, [summary.id]: { ...conv, title: summary.title, archived: summary.archived, mode: summary.mode, workspace: summary.workspace } } : s.convs
      return { indexes: { ...s.indexes, [projectId]: { ...idx, chats } }, convs }
    })

  return {
    api: null,
    indexes: {},
    convs: {},
    current: {},
    turns: {},
    errors: {},
    drafts: {},
    locks: {},
    lockVersion: 0,

    setApi(api) {
      set({ api })
    },

    async loadIndex(projectId) {
      const api = get().api
      if (!api) return
      try {
        const idx = await api.listChats(projectId)
        set((s) => ({ indexes: { ...s.indexes, [projectId]: { ...idx, loaded: true } } }))
      } catch (e) {
        set((s) => ({ indexes: { ...s.indexes, [projectId]: { chats: [], warnings: [errMessage(e)], loaded: true } } }))
      }
    },

    async openChat(projectId, chatId) {
      const api = get().api
      if (!api) return
      set((s) => ({ current: { ...s.current, [projectId]: chatId } }))
      try {
        const conv = await api.loadChat(projectId, chatId)
        // Durante un turno la copia in memoria è più avanti del file: non si sovrascrive.
        if (get().turns[chatId]) return
        set((s) => ({ convs: { ...s.convs, [chatId]: conv }, errors: { ...s.errors, [chatId]: null } }))
      } catch (e) {
        set((s) => ({ errors: { ...s.errors, [chatId]: errMessage(e) } }))
      }
    },

    async openLatest(projectId) {
      if (!get().indexes[projectId]?.loaded) await get().loadIndex(projectId)
      if (get().current[projectId] !== undefined) {
        const id = get().current[projectId]
        if (id && !get().convs[id]) await get().openChat(projectId, id)
        return
      }
      // T11: la chat che avevi davanti, se esiste ancora (anche archiviata); cancellata, l'ultima attiva.
      const wanted = takeRestoredChat(projectId)
      if (wanted && get().indexes[projectId]?.chats.some((c) => c.id === wanted)) return get().openChat(projectId, wanted)
      const { recent } = splitChats(get().indexes[projectId]?.chats ?? [], Date.now(), undefined, useApp.getState().settings.chatAutoArchiveDays)
      if (recent[0]) await get().openChat(projectId, recent[0].id)
      else set((s) => ({ current: { ...s.current, [projectId]: null } }))
    },

    async newChat(projectId) {
      const api = get().api
      if (!api) return null
      try {
        const summary = await api.createChat(projectId)
        putSummary(projectId, summary)
        await get().openChat(projectId, summary.id)
        return summary.id
      } catch (e) {
        set((s) => ({ errors: { ...s.errors, [`project:${projectId}`]: errMessage(e) } }))
        return null
      }
    },

    async rename(projectId, chatId, title) {
      const api = get().api
      if (!api) return
      try {
        putSummary(projectId, await api.renameChat(projectId, chatId, title))
      } catch (e) {
        set((s) => ({ errors: { ...s.errors, [chatId]: errMessage(e) } }))
      }
    },

    async archive(projectId, chatId, archived) {
      const api = get().api
      if (!api) return
      try {
        putSummary(projectId, archived ? await api.archiveChat(projectId, chatId) : await api.unarchiveChat(projectId, chatId))
      } catch (e) {
        set((s) => ({ errors: { ...s.errors, [chatId]: errMessage(e) } }))
      }
    },

    async duplicate(projectId, chatId) {
      const api = get().api
      if (!api) return
      try {
        const summary = await api.duplicateChat(projectId, chatId)
        putSummary(projectId, summary)
        await get().openChat(projectId, summary.id)
      } catch (e) {
        set((s) => ({ errors: { ...s.errors, [chatId]: errMessage(e) } }))
      }
    },

    async setMode(projectId, chatId, mode, confirm) {
      const api = get().api
      if (!api) return null
      try {
        putSummary(projectId, await api.setChatMode(projectId, chatId, mode, confirm))
        return null
      } catch (e) {
        const err = e as CortexError
        if (err.kind !== 'conflict') set((s) => ({ errors: { ...s.errors, [chatId]: err.message } }))
        return err
      }
    },

    async setWorkspace(projectId, chatId, ws) {
      const api = get().api
      if (!api) return
      try {
        putSummary(projectId, await api.setChatWorkspace(projectId, chatId, ws))
        await get().openChat(projectId, chatId)
      } catch (e) {
        set((s) => ({ errors: { ...s.errors, [chatId]: errMessage(e) } }))
      }
    },

    setDraft(chatId, text) {
      set((s) => ({ drafts: { ...s.drafts, [chatId]: text } }))
    },

    async send(projectId, chatId, text, onFinished) {
      const api = get().api
      const conv = get().convs[chatId]
      if (!api || !conv || get().turns[chatId] || !text.trim()) return false
      // Il messaggio dell'utente compare subito; l'id vero arriva con `turnStarted`.
      const local: Message = { id: `local-${Date.now()}`, role: 'user', text, date: nowIso(), status: 'complete' }
      const first = !conv.messages.some((m) => m.role === 'user')
      set((s) => ({
        convs: { ...s.convs, [chatId]: { ...conv, title: first && conv.title === DEFAULT_TITLE ? titleFrom(text) : conv.title, turnActive: true, messages: [...conv.messages, local] } },
        drafts: { ...s.drafts, [chatId]: '' },
      }))
      beginTurn(chatId)
      if (onFinished) finishedCallbacks.set(chatId, onFinished)
      try {
        await api.sendMessage(projectId, chatId, text, sink(chatId))
        return true
      } catch (e) {
        finishedCallbacks.delete(chatId)
        failStart(chatId, e)
        // Rifiutato prima di partire: il testo torna nel compositore.
        set((s) => {
          const c = s.convs[chatId]
          return {
            convs: c ? { ...s.convs, [chatId]: { ...c, turnActive: false, title: conv.title, messages: c.messages.filter((m) => m.id !== local.id) } } : s.convs,
            drafts: { ...s.drafts, [chatId]: text },
          }
        })
        return false
      }
    },

    async retry(projectId, chatId) {
      const api = get().api
      if (!api || get().turns[chatId]) return
      beginTurn(chatId)
      try {
        await api.retryTurn(projectId, chatId, sink(chatId))
        await get().openChat(projectId, chatId).catch(() => undefined)
      } catch (e) {
        failStart(chatId, e)
      }
    },

    async restartWithSummary(projectId, chatId) {
      const api = get().api
      if (!api || get().turns[chatId]) return
      beginTurn(chatId)
      try {
        const turn = await api.restartWithSummary(projectId, chatId, sink(chatId))
        if (!turn) failStart(chatId, { message: 'Niente da rilanciare.' })
      } catch (e) {
        failStart(chatId, e)
      }
    },

    async allow(projectId, chatId, noticeId, grant, scope, confirmMainFolderWrite = false) {
      const api = get().api
      if (!api || get().turns[chatId]) return
      beginTurn(chatId)
      try {
        const turn = await api.allowDenied(projectId, chatId, noticeId, grant, scope, confirmMainFolderWrite, sink(chatId))
        if (!turn) {
          set((s) => {
            const turns = { ...s.turns }
            delete turns[chatId]
            return { turns }
          })
          await get().openChat(projectId, chatId)
        }
      } catch (e) {
        failStart(chatId, e)
      }
    },

    async dismiss(projectId, chatId, noticeId) {
      const api = get().api
      if (!api) return
      try {
        await api.dismissNotice(projectId, chatId, noticeId)
        await get().openChat(projectId, chatId)
      } catch (e) {
        set((s) => ({ errors: { ...s.errors, [chatId]: errMessage(e) } }))
      }
    },

    stop(chatId) {
      void get().api?.stopTurn(chatId)
    },

    continueWaiting(chatId) {
      void get().api?.continueWaiting(chatId)
      set((s) => (s.turns[chatId] ? { turns: { ...s.turns, [chatId]: { ...s.turns[chatId], stalled: null } } } : s))
    },

    setLock(path, owner) {
      set((s) => ({ locks: { ...s.locks, [path]: owner }, lockVersion: s.lockVersion + 1 }))
    },

    clearError(chatId) {
      set((s) => ({ errors: { ...s.errors, [chatId]: null } }))
    },
  }
})

/** Applica subito gli eventi in coda (test e smoke non aspettano il fotogramma). */
export function flushChatEvents() {
  queueFlush()
}
