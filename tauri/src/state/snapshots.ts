// T19a: read-only snapshots in Knowledge tabs: an MCP server's test result and an Ask answer. Rust keeps
// them in `<data>/knowledge-snapshots/` so the tabs survive a restart; here the copies on screen, and
// Refresh: an MCP result re-runs «Test connection» (the view asks first, like the test itself); an Ask
// answer asks the same question again as a new turn of its Ask chat.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { CortexError, KnowledgeSnapshot, McpProbe } from '../ipc/types'
import type { TabItem } from '../files/tabs'
import { useChats } from './chats'

const msg = (e: unknown) => (e as CortexError)?.message ?? String(e)

export const SNAPSHOT_PREFIX = 'snapshot:'
export const snapshotRef = (id: string) => `${SNAPSHOT_PREFIX}${id}`
export const snapshotIdOf = (ref: string) => (ref.startsWith(SNAPSHOT_PREFIX) ? ref.slice(SNAPSHOT_PREFIX.length) : null)
export const snapshotItem = (s: KnowledgeSnapshot): TabItem => ({ kind: s.kind, ref: snapshotRef(s.id), title: s.title })

/** An Ask question as a short title. */
export const askTitle = (question: string) => {
  const one = question.split(/\s+/).filter(Boolean).join(' ')
  return one.length > 80 ? `${one.slice(0, 79)}…` : one
}

type SnapshotsState = {
  api: IpcClient | null
  items: Record<string, KnowledgeSnapshot>
  errors: Record<string, string | null>
  /** A refresh in flight. */
  busy: Record<string, boolean>
  setApi(api: IpcClient): void
  load(projectId: string, id: string, force?: boolean): Promise<KnowledgeSnapshot | null>
  /** The MCP result on screen, kept as a snapshot. */
  takeMcp(projectId: string, entry: { id: string; name: string }, probe: McpProbe): Promise<KnowledgeSnapshot>
  /** An Ask answer, kept as a snapshot. */
  takeAsk(projectId: string, chatId: string, question: string, answer: string): Promise<KnowledgeSnapshot>
  /** MCP: the test again (the caller confirmed). Ask: the question again, as a new turn. */
  refresh(projectId: string, id: string): Promise<void>
}

export const initialSnapshots = { api: null, items: {}, errors: {}, busy: {} }

/** The last answer of an Ask chat, after its last question. */
function lastAnswer(chatId: string): { question: string; answer: string } | null {
  const conv = useChats.getState().convs[chatId]
  if (!conv) return null
  const msgs = conv.messages
  const a = msgs.length - 1
  if (a < 1 || msgs[a].role !== 'assistant' || msgs[a].status !== 'complete') return null
  const q = msgs.slice(0, a).reverse().find((m) => m.role === 'user')
  return q ? { question: q.text, answer: msgs[a].text } : null
}
export const askAnswerOf = lastAnswer

export const useSnapshots = create<SnapshotsState>((set, get) => {
  const put = (s: KnowledgeSnapshot) => set((st) => ({ items: { ...st.items, [s.id]: s }, errors: { ...st.errors, [s.id]: null } }))
  const flag = (k: 'busy', id: string, v: boolean) => set((st) => ({ [k]: { ...st[k], [id]: v } }))
  const fail = (id: string, e: unknown) => set((st) => ({ errors: { ...st.errors, [id]: msg(e) } }))
  return {
    ...initialSnapshots,
    setApi(api) {
      if (get().api !== api) set({ api })
    },
    async load(projectId, id, force = false) {
      const api = get().api
      if (!api) return null
      if (!force && get().items[id]) return get().items[id]
      try {
        const s = await api.knowledgeSnapshotRead(projectId, id)
        put(s)
        return s
      } catch (e) {
        fail(id, e)
        return null
      }
    },
    async takeMcp(projectId, entry, probe) {
      const api = get().api
      if (!api) throw new Error('Not ready')
      const s = await api.knowledgeSnapshotSave({
        kind: 'mcpResult',
        projectId,
        title: `${entry.name} · test result`,
        source: entry.name,
        mcp: { entryId: entry.id, ok: probe.ok, serverName: probe.serverName, tools: probe.tools, readOnlyTools: probe.readOnlyTools ?? [], message: probe.message, elapsedMs: probe.elapsedMs },
      })
      put(s)
      return s
    },
    async takeAsk(projectId, chatId, question, answer) {
      const api = get().api
      if (!api) throw new Error('Not ready')
      const s = await api.knowledgeSnapshotSave({ kind: 'askAnswer', projectId, title: askTitle(question), source: 'Ask', ask: { chatId, question, answer } })
      put(s)
      return s
    },
    async refresh(projectId, id) {
      const api = get().api
      const s = get().items[id]
      if (!api || !s || get().busy[id]) return
      flag('busy', id, true)
      try {
        if (s.kind === 'mcpResult' && s.mcp) {
          put(await api.knowledgeSnapshotMcp(projectId, s.mcp.entryId, s.id))
          return
        }
        if (s.kind === 'askAnswer' && s.ask) {
          const { chatId, question } = s.ask
          const chats = useChats.getState()
          if (!chats.api) chats.setApi(api)
          if (!chats.indexes[projectId]?.loaded) await useChats.getState().loadIndex(projectId)
          if (!useChats.getState().convs[chatId]) await useChats.getState().openChat(projectId, chatId)
          const answered = new Promise<void>((resolve) => {
            void useChats
              .getState()
              .send(projectId, chatId, question, resolve)
              .then((started) => {
                if (!started) resolve()
              })
          })
          await answered
          const got = lastAnswer(chatId)
          if (!got) throw new Error(useChats.getState().errors[chatId] ?? 'The question got no answer.')
          put(await api.knowledgeSnapshotSave({ id: s.id, kind: 'askAnswer', projectId, title: s.title, source: s.source, ask: { chatId, question, answer: got.answer } }))
        }
      } catch (e) {
        fail(id, e)
      } finally {
        flag('busy', id, false)
      }
    },
  }
})
