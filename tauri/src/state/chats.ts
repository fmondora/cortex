// Chat state (Zustand): index per project, open chats, running turns, drafts.
// A turn's events arrive on a Channel and are queued; they are applied all together once per frame
// (requestAnimationFrame, with a backup timer if the window is hidden).
// At the end of the turn the chat is reread from disk: the truth is the file written by Rust.

import { create } from 'zustand'
import { useApp } from './store'
import { takeRestoredChat } from './restoreSeed'
import { CORTEX_PLACE, isCortexMessage, placeOf, withoutMention } from '../chat/cortexRoute'
import type { IpcClient, OnChatEvent } from '../ipc/client'
import type { Attachment, ChatEvent, ChatMode, ChatSummary, ChatWorkspace, Conversation, CortexError, GrantScope, LockOwner, Message, PermissionGrant } from '../ipc/types'
import { MAX_ATTACHMENT_BYTES, MAX_ATTACHMENTS, toBase64 } from '../chat/attachments'
import { P as PHRASES } from '../ui/labels'

export const DEFAULT_TITLE = 'Nuova conversazione'
/** Automatic archiving (view only, no file changes): days of inactivity. *Default, editable.* */
export const AUTO_ARCHIVE_DAYS = 4
/** Chat recenti in barra 2. */
export const RECENT_COUNT = 5

export type Turn = {
  turnId: string | null
  /** Seconds without output: «stuck?». */
  stalled: number | null
  /** The folder was busy: the turn runs read-only. */
  lockedBy: LockOwner | null
  /** T23b: an `@cortex` turn in an area or bot chat: its messages are marked «Cortex». */
  cortex?: boolean
}

type ProjectIndex = { chats: ChatSummary[]; warnings: string[]; loaded: boolean }

export type ChatsState = {
  api: IpcClient | null
  indexes: Record<string, ProjectIndex>
  convs: Record<string, Conversation>
  /** Open chat per project. */
  current: Record<string, string | null>
  turns: Record<string, Turn>
  /** Error of the last action on a chat (read-only, conflict, …). */
  errors: Record<string, string | null>
  drafts: Record<string, string>
  /** Lock owners per folder (`lock-changed` event). */
  locks: Record<string, LockOwner | null>
  /** Grows at every `lock-changed`: whoever shows a lock asks Rust again (canonical paths). */
  lockVersion: number
  /** T18d: the area's Knowledge › Ask chats (kept out of `indexes`: the chat lists never show them). */
  asks: Record<string, ChatSummary[]>
  /** T18d: the Ask chat open in the area's Ask tab. */
  askCurrent: Record<string, string | null>
  /** T22f: the attachments waiting for Send, per chat (already copied by Rust into the chat's folder). */
  pending: Record<string, Attachment[]>
  /** T22f: the last attach problem per chat (a limit, a refused file, «Drag the file instead»). */
  attachErrors: Record<string, string | null>

  setApi(api: IpcClient): void
  loadIndex(projectId: string): Promise<void>
  openChat(projectId: string, chatId: string): Promise<void>
  /** Opens the project's last active chat, if any. */
  openLatest(projectId: string): Promise<void>
  /** T31c: `agent` = the chat's agent (`codex`, `qwen`, `grok`; absent or `claude`: Claude Code). */
  newChat(projectId: string, agent?: string): Promise<string | null>
  /** T31c: «Continue with another agent»: a new chat on `agent` seeded with the summary. */
  continueWithAgent(projectId: string, chatId: string, agent: string): Promise<string | null>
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
  /** T18d: a new Ask chat in the area, opened in its Ask tab. */
  newAsk(projectId: string): Promise<string | null>
  /** T18d: opens an Ask chat in the area's Ask tab (never in the chat pane). */
  openAsk(projectId: string, chatId: string | null): Promise<void>
  /** T22f: files chosen, dropped or pasted as paths: copied into the chat's folder, shown as chips. */
  attachPaths(projectId: string, chatId: string, paths: string[]): Promise<void>
  /** T22f: a pasted image (bytes). */
  attachPasted(projectId: string, chatId: string, blob: Blob): Promise<void>
  /** T32a: ⌘V: Rust reads the files on the pasteboard and copies them (one chip each; past 10 with the chips
   *  already pending, the rest refused by name). `false`: no file on the pasteboard (the caller pastes the image
   *  bytes, as before). T32b: `names`, the file names the paste event shows (Rust takes only those). */
  attachClipboard(projectId: string, chatId: string, names: string[]): Promise<boolean>
  removePending(projectId: string, chatId: string, path: string): void
  /** The copies cut past the limit (discarded), to be named in the message. */
  addPending(projectId: string, chatId: string, added: Attachment[]): Attachment[]
  setAttachError(chatId: string, message: string | null): void
}

/** T18d: Ask chats are listed apart from the area's chats. */
export const isAskSummary = (c: Pick<ChatSummary, 'kind'>) => c.kind === 'ask'

/* ---------- Funzioni pure (testate) ---------- */

/** T21d (I15 B4): an Ask chat's shown title: older ones still titled `DEFAULT_TITLE` on disk
 *  take the title of their first question (the files are not rewritten). */
export function askTitle(title: string, messages?: Pick<Message, 'role' | 'text'>[]): string {
  if (title !== DEFAULT_TITLE) return title
  const q = messages?.find((m) => m.role === 'user' && m.text.trim())
  return q ? titleFrom(q.text) : title
}

/** The title from the first message, like Swift: first line, 50 characters. */
export function titleFrom(text: string): string {
  const line = text.trim().split('\n')[0]?.trim() ?? ''
  if (!line) return DEFAULT_TITLE
  return [...line].length > 50 ? [...line].slice(0, 50).join('') + '…' : line
}

/**
 * Recent and Archived: the ones archived by hand, those idle for `days` days (Settings › Chat, 4 by
 * default, 0 = never) and those beyond the first 5.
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

/** Applies a turn event to the in-memory chat. Pure. */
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
          () => ({ id: e.messageId, role: 'system', text: 'Permissions denied.', date: nowIso(), status: 'complete', permissionNotice: e.notice }),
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

/** T23b: during an `@cortex` turn the messages it adds are Cortex's (Rust marks them in the file too). */
export function markCortex(before: Conversation, after: Conversation): Conversation {
  const known = new Set(before.messages.map((m) => m.id))
  if (after.messages.every((m) => known.has(m.id) || m.via === 'cortex')) return after
  return { ...after, messages: after.messages.map((m) => (known.has(m.id) || m.via ? m : { ...m, via: 'cortex' as const })) }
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
  // Backup: with the window hidden (smoke) rAF may not fire.
  setTimeout(run, 50)
}

const errMessage = (e: unknown) => (e as CortexError)?.message ?? String(e)
/** T32b (L2): a file past the 10-file limit, by name. */
const tooMany = (name: string) => `${name}: ${PHRASES.tooManyFiles}`

export const useChats = create<ChatsState>()((set, get) => {
  const finishedCallbacks = new Map<string, () => void>()
  /** The place (`bot:<id>`, an area, `cortex`) each running turn was started from. */
  const turnPlaces = new Map<string, string>()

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
        const t = turns[chatId]
        if (conv) convs[chatId] = t?.cortex ? markCortex(conv, applyEvent(conv, event)) : applyEvent(conv, event)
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
        // The place the turn started from: a bot chat's file carries the bare bot id, not `bot:<id>`.
        // The Cortex chat's files carry Cortex's own id: its place in the UI is `cortex`.
        const place = turnPlaces.get(chatId) ?? placeOf(conv.projectID)
        turnPlaces.delete(chatId)
        void get().openChat(place, chatId).then(() => {
          const cb = finishedCallbacks.get(chatId)
          finishedCallbacks.delete(chatId)
          cb?.()
        })
        void get().loadIndex(place)
      }
    }
  }

  queueFlush = flush

  const sink =
    (projectId: string, chatId: string): OnChatEvent => {
      turnPlaces.set(chatId, projectId)
      return (event) => {
        queue.push({ chatId, event })
        schedule(flush)
      }
    }

  const beginTurn = (chatId: string, cortex = false) =>
    set((s) => ({ turns: { ...s.turns, [chatId]: { turnId: null, stalled: null, lockedBy: null, ...(cortex ? { cortex } : {}) } }, errors: { ...s.errors, [chatId]: null } }))

  const failStart = (chatId: string, e: unknown) =>
    set((s) => {
      const turns = { ...s.turns }
      delete turns[chatId]
      return { turns, errors: { ...s.errors, [chatId]: errMessage(e) } }
    })

  /** T18d: an Ask chat (it never becomes the chat pane's current chat). */
  const isAsk = (projectId: string, chatId: string) => get().convs[chatId]?.kind === 'ask' || !!get().asks[projectId]?.some((c) => c.id === chatId)

  /** Updates the summary in the index without reloading it. */
  const putSummary = (projectId: string, summary: ChatSummary) =>
    set((s) => {
      if (isAskSummary(summary)) {
        const list = s.asks[projectId] ?? []
        const asks = list.some((c) => c.id === summary.id) ? list.map((c) => (c.id === summary.id ? summary : c)) : [summary, ...list]
        return { asks: { ...s.asks, [projectId]: asks } }
      }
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
    asks: {},
    askCurrent: {},
    pending: {},
    attachErrors: {},

    setApi(api) {
      set({ api })
    },

    async loadIndex(projectId) {
      const api = get().api
      if (!api) return
      try {
        const idx = await api.listChats(projectId)
        const chats = idx.chats.filter((c) => !isAskSummary(c))
        const asks = idx.chats.filter(isAskSummary).sort((a, b) => b.updatedAt.localeCompare(a.updatedAt))
        set((s) => ({ indexes: { ...s.indexes, [projectId]: { ...idx, chats, loaded: true } }, asks: { ...s.asks, [projectId]: asks } }))
      } catch (e) {
        set((s) => ({ indexes: { ...s.indexes, [projectId]: { chats: [], warnings: [errMessage(e)], loaded: true } } }))
      }
    },

    async openChat(projectId, chatId) {
      const api = get().api
      if (!api) return
      if (!isAsk(projectId, chatId)) set((s) => ({ current: { ...s.current, [projectId]: chatId } }))
      try {
        const conv = await api.loadChat(projectId, chatId)
        // During a turn the in-memory copy is ahead of the file: do not overwrite it.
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
      // T11: the chat you had in front of you, if it still exists (even archived); deleted, the last active one.
      const wanted = takeRestoredChat(projectId)
      if (wanted && get().indexes[projectId]?.chats.some((c) => c.id === wanted)) return get().openChat(projectId, wanted)
      const { recent } = splitChats(get().indexes[projectId]?.chats ?? [], Date.now(), undefined, useApp.getState().settings.chatAutoArchiveDays)
      if (recent[0]) await get().openChat(projectId, recent[0].id)
      else set((s) => ({ current: { ...s.current, [projectId]: null } }))
    },

    async continueWithAgent(projectId, chatId, agent) {
      const api = get().api
      if (!api) return null
      try {
        const summary = await api.continueWithAgent(projectId, chatId, agent)
        putSummary(projectId, summary)
        await get().openChat(projectId, summary.id)
        return summary.id
      } catch (e) {
        set((s) => ({ errors: { ...s.errors, [`project:${projectId}`]: errMessage(e) } }))
        return null
      }
    },

    async newChat(projectId, agent) {
      const api = get().api
      if (!api) return null
      try {
        // Claude Code: today's call, no `agent` sent.
        const summary = agent && agent !== 'claude' ? await api.createChat(projectId, { agent }) : await api.createChat(projectId)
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
      const files = get().pending[chatId] ?? []
      if (!api || !conv || get().turns[chatId] || (!text.trim() && files.length === 0)) return false
      // T23b: `@cortex` as the first word (not in Ask chats, not in the Cortex chat itself) goes to Cortex.
      const cortex = projectId !== CORTEX_PLACE && !isAsk(projectId, chatId) && isCortexMessage(text)
      if (cortex && !withoutMention(text)) return false
      // The user's message shows at once; the real id arrives with `turnStarted`.
      const local: Message = {
        id: `local-${Date.now()}`,
        role: 'user',
        text: files.length ? text.trim() : text,
        date: nowIso(),
        status: 'complete',
        ...(cortex ? { via: 'cortex' as const } : {}),
        ...(files.length ? { attachments: files } : {}),
      }
      const first = !conv.messages.some((m) => m.role === 'user')
      const title = first && !cortex && conv.title === DEFAULT_TITLE ? titleFrom(text.trim() ? text : (files[0]?.name ?? text)) : conv.title
      set((s) => ({
        convs: { ...s.convs, [chatId]: { ...conv, title, turnActive: true, messages: [...conv.messages, local] } },
        drafts: { ...s.drafts, [chatId]: '' },
        pending: { ...s.pending, [chatId]: [] },
        attachErrors: { ...s.attachErrors, [chatId]: null },
        // T21d (I15 B4): an Ask chat's title shows in the Ask history menu at once, as Rust writes it.
        ...(s.asks[projectId]?.some((c) => c.id === chatId && c.title !== title)
          ? { asks: { ...s.asks, [projectId]: s.asks[projectId].map((c) => (c.id === chatId ? { ...c, title } : c)) } }
          : {}),
      }))
      beginTurn(chatId, cortex)
      if (onFinished) finishedCallbacks.set(chatId, onFinished)
      try {
        if (files.length) await api.sendMessage(projectId, chatId, text, sink(projectId, chatId), files.map((f) => f.path))
        else await api.sendMessage(projectId, chatId, text, sink(projectId, chatId))
        return true
      } catch (e) {
        finishedCallbacks.delete(chatId)
        failStart(chatId, e)
        // Refused before starting: the text goes back to the composer.
        set((s) => {
          const c = s.convs[chatId]
          return {
            convs: c ? { ...s.convs, [chatId]: { ...c, turnActive: false, title: conv.title, messages: c.messages.filter((m) => m.id !== local.id) } } : s.convs,
            drafts: { ...s.drafts, [chatId]: text },
            // The files go back in front of any chip added while the send was in flight.
            pending: { ...s.pending, [chatId]: [...files, ...(s.pending[chatId] ?? []).filter((a) => !files.some((f) => f.path === a.path))] },
            ...(s.asks[projectId]?.some((x) => x.id === chatId) ? { asks: { ...s.asks, [projectId]: s.asks[projectId].map((x) => (x.id === chatId ? { ...x, title: conv.title } : x)) } } : {}),
          }
        })
        return false
      }
    },

    /** New copies join the chips, never past the limit: two attaches at once could each see room for
     *  the same slots, so the overflow is cut here and its copies discarded. Returns the cut ones (T32b: each
     *  is named in the message). */
    addPending(projectId: string, chatId: string, added: Attachment[]): Attachment[] {
      let over: Attachment[] = []
      set((s) => {
        const all = [...(s.pending[chatId] ?? []), ...added]
        over = all.slice(MAX_ATTACHMENTS)
        return { pending: { ...s.pending, [chatId]: all.slice(0, MAX_ATTACHMENTS) } }
      })
      for (const a of over) void get().api?.discardAttachment(projectId, chatId, a.path).catch(() => undefined)
      return over
    },

    async attachPaths(projectId, chatId, paths) {
      const api = get().api
      if (!api || paths.length === 0) return
      const have = get().pending[chatId] ?? []
      const room = MAX_ATTACHMENTS - have.length
      const take = paths.slice(0, Math.max(0, room))
      const problems: string[] = paths.slice(take.length).map((p) => tooMany(p.split(/[\\/]/).pop() || p))
      if (take.length) {
        try {
          const out = await api.attachFiles(projectId, chatId, take)
          problems.push(...get().addPending(projectId, chatId, out.added).map((a) => tooMany(a.name)))
          for (const r of out.refused) problems.unshift(`${r.name}: ${r.reason}`)
        } catch (e) {
          problems.unshift(errMessage(e))
        }
      }
      set((s) => ({ attachErrors: { ...s.attachErrors, [chatId]: problems.length ? problems.join(' ') : null } }))
    },

    async attachPasted(projectId, chatId, blob) {
      const api = get().api
      if (!api) return
      const fail = (m: string) => set((s) => ({ attachErrors: { ...s.attachErrors, [chatId]: m } }))
      if ((get().pending[chatId] ?? []).length >= MAX_ATTACHMENTS) return fail(PHRASES.tooManyFiles)
      if (blob.size > MAX_ATTACHMENT_BYTES) return fail(PHRASES.tooLarge)
      try {
        const a = await api.attachPasted(projectId, chatId, await toBase64(blob))
        const cut = get().addPending(projectId, chatId, [a])
        if (cut.length) return fail(cut.map((c) => tooMany(c.name)).join(' '))
        set((s) => ({ attachErrors: { ...s.attachErrors, [chatId]: null } }))
      } catch (e) {
        fail(errMessage(e))
      }
    },

    async attachClipboard(projectId, chatId, names) {
      const api = get().api
      if (!api) return false
      const pending = (get().pending[chatId] ?? []).length
      try {
        const out = await api.pasteAttachments(projectId, chatId, pending, names)
        if (out.added.length === 0 && out.refused.length === 0) return false
        const problems = out.refused.map((r) => `${r.name}: ${r.reason}`)
        problems.push(...get().addPending(projectId, chatId, out.added).map((a) => tooMany(a.name)))
        set((s) => ({ attachErrors: { ...s.attachErrors, [chatId]: problems.length ? problems.join(' ') : null } }))
      } catch (e) {
        set((s) => ({ attachErrors: { ...s.attachErrors, [chatId]: errMessage(e) } }))
      }
      return true
    },

    removePending(projectId, chatId, path) {
      set((s) => ({ pending: { ...s.pending, [chatId]: (s.pending[chatId] ?? []).filter((a) => a.path !== path) }, attachErrors: { ...s.attachErrors, [chatId]: null } }))
      void get().api?.discardAttachment(projectId, chatId, path).catch(() => undefined)
    },

    setAttachError(chatId, message) {
      set((s) => ({ attachErrors: { ...s.attachErrors, [chatId]: message } }))
    },

    async retry(projectId, chatId) {
      const api = get().api
      if (!api || get().turns[chatId]) return
      // T23b: retrying an `@cortex` message asks Cortex again (Rust decides the same way).
      const lastUser = [...(get().convs[chatId]?.messages ?? [])].reverse().find((m) => m.role === 'user')
      beginTurn(chatId, lastUser?.via === 'cortex' && projectId !== CORTEX_PLACE)
      try {
        await api.retryTurn(projectId, chatId, sink(projectId, chatId))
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
        const turn = await api.restartWithSummary(projectId, chatId, sink(projectId, chatId))
        if (!turn) failStart(chatId, { message: 'Nothing to retry.' })
      } catch (e) {
        failStart(chatId, e)
      }
    },

    async allow(projectId, chatId, noticeId, grant, scope, confirmMainFolderWrite = false) {
      const api = get().api
      if (!api || get().turns[chatId]) return
      beginTurn(chatId)
      try {
        const turn = await api.allowDenied(projectId, chatId, noticeId, grant, scope, confirmMainFolderWrite, sink(projectId, chatId))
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

    async newAsk(projectId) {
      const api = get().api
      if (!api) return null
      try {
        const summary = await api.createChat(projectId, { kind: 'ask' })
        putSummary(projectId, summary)
        await get().openAsk(projectId, summary.id)
        return summary.id
      } catch (e) {
        set((s) => ({ errors: { ...s.errors, [`ask:${projectId}`]: errMessage(e) } }))
        return null
      }
    },

    async openAsk(projectId, chatId) {
      set((s) => ({ askCurrent: { ...s.askCurrent, [projectId]: chatId } }))
      if (chatId && !get().convs[chatId]) await get().openChat(projectId, chatId)
    },
  }
})

/** Applies the queued events at once (tests and smokes do not wait for the frame). */
export function flushChatEvents() {
  queueFlush()
}
