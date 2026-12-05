import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from 'react'
import * as D from './data'

export type Theme = 'system' | 'light' | 'dark'
export type TerminalMode = 'tab' | 'sidebar'

export type Attention = {
  id: string
  title: string
  detail: string
  project?: string
  kind: 'job' | 'bot'
  target: D.View
}

interface Store {
  chats: D.ChatMeta[]
  notes: D.Note[]
  jobs: D.Job[]
  messages: Record<string, D.Message[]>
  view: D.View
  expanded: Record<string, boolean>
  terminalMode: TerminalMode
  theme: Theme
  attentions: Attention[]
  go(v: D.View): void
  toggleProject(id: string): void
  setTerminalMode(m: TerminalMode): void
  setTheme(t: Theme): void
  appendMessage(key: string, m: D.Message): void
  newChat(project: string): void
  renameChat(id: string, title: string): void
  updateNote(id: string, body: string): void
  setJobStatus(id: string, s: D.JobStatus): void
}

const Ctx = createContext<Store | null>(null)

let seq = 0
export const uid = (p: string) => `${p}-${Date.now().toString(36)}-${seq++}`

export function projectOf(v: D.View, chats: D.ChatMeta[], notes: D.Note[], jobs: D.Job[]): string | undefined {
  switch (v.kind) {
    case 'chat':
      return chats.find((c) => c.id === v.chatId)?.project
    case 'note':
      return notes.find((n) => n.id === v.noteId)?.project
    case 'job':
      return jobs.find((j) => j.id === v.jobId)?.project
    case 'terminal':
      return v.project
    default:
      return undefined
  }
}

export function StoreProvider({ children }: { children: ReactNode }) {
  const [chats, setChats] = useState(D.chats)
  const [notes, setNotes] = useState(D.notes)
  const [jobs, setJobs] = useState(D.jobs)
  const [messages, setMessages] = useState(D.messages)
  // «L'ultimo posto»: una chat di cortex.
  const [view, setView] = useState<D.View>({ kind: 'chat', chatId: 'cortex-c1' })
  const [expanded, setExpanded] = useState<Record<string, boolean>>({ cortex: true, gittana: false, finance: false })
  const [terminalMode, setTerminalModeRaw] = useState<TerminalMode>('tab')
  const [theme, setTheme] = useState<Theme>('system')

  useEffect(() => {
    const el = document.documentElement
    if (theme === 'system') delete el.dataset.theme
    else el.dataset.theme = theme
  }, [theme])

  const go = useCallback(
    (v: D.View) => {
      setView(v)
      const p = projectOf(v, chats, notes, jobs)
      if (p) setExpanded((e) => (e[p] ? e : { ...e, [p]: true }))
    },
    [chats, notes, jobs],
  )

  const toggleProject = useCallback((id: string) => setExpanded((e) => ({ ...e, [id]: !e[id] })), [])

  // Cambiare modalità del terminale porta con sé la vista corrente.
  const setTerminalMode = useCallback(
    (m: TerminalMode) => {
      setTerminalModeRaw(m)
      setView((v) => {
        if (m === 'tab' && v.kind === 'terminal') {
          const c = chats.find((c) => c.project === v.project)
          return c ? { kind: 'chat', chatId: c.id, tab: 'terminal' } : v
        }
        if (m === 'sidebar' && v.kind === 'chat' && v.tab === 'terminal') {
          const p = chats.find((c) => c.id === v.chatId)?.project
          return p ? { kind: 'terminal', project: p } : v
        }
        return v
      })
    },
    [chats],
  )

  const appendMessage = useCallback((key: string, m: D.Message) => {
    setMessages((all) => ({ ...all, [key]: [...(all[key] ?? []), m] }))
  }, [])

  const newChat = useCallback((project: string) => {
    const id = uid(project)
    setChats((cs) => {
      const i = cs.findIndex((c) => c.project === project)
      const next = [...cs]
      next.splice(i < 0 ? next.length : i, 0, { id, project, title: 'Nuova chat' })
      return next
    })
    setMessages((all) => ({ ...all, [id]: [] }))
    setExpanded((e) => ({ ...e, [project]: true }))
    setView({ kind: 'chat', chatId: id })
  }, [])

  const renameChat = useCallback((id: string, title: string) => {
    setChats((cs) => cs.map((c) => (c.id === id ? { ...c, title } : c)))
  }, [])

  const updateNote = useCallback((id: string, body: string) => {
    setNotes((ns) =>
      ns.map((n) => {
        if (n.id !== id) return n
        const h = /^#\s+(.+)$/m.exec(body)
        return { ...n, body, title: h ? h[1].trim() : n.title }
      }),
    )
  }, [])

  const setJobStatus = useCallback((id: string, s: D.JobStatus) => {
    setJobs((js) => js.map((j) => (j.id === id ? { ...j, status: s } : j)))
  }, [])

  const attentions = useMemo(() => {
    const out: Attention[] = []
    const j = jobs.find((j) => j.id === 'gittana-j1')
    if (j?.status === 'ready')
      out.push({
        id: 'a1',
        kind: 'job',
        title: 'Un lavoro è pronto da rivedere',
        detail: j.title,
        project: j.project,
        target: { kind: 'job', jobId: j.id },
      })
    const rev = messages['bot:revisore'] ?? []
    if (rev.at(-1)?.role === 'assistant' && rev.length === 1)
      out.push({
        id: 'a2',
        kind: 'bot',
        title: 'Il Revisore aspetta una risposta',
        detail: '«Teniamo l\'ordine alfabetico o per peso?»',
        target: { kind: 'bot', botId: 'revisore' },
      })
    return out
  }, [jobs, messages])

  const value = useMemo<Store>(
    () => ({
      chats,
      notes,
      jobs,
      messages,
      view,
      expanded,
      terminalMode,
      theme,
      attentions,
      go,
      toggleProject,
      setTerminalMode,
      setTheme,
      appendMessage,
      newChat,
      renameChat,
      updateNote,
      setJobStatus,
    }),
    [chats, notes, jobs, messages, view, expanded, terminalMode, theme, attentions, go, toggleProject, setTerminalMode, appendMessage, newChat, renameChat, updateNote, setJobStatus],
  )

  return <Ctx.Provider value={value}>{children}</Ctx.Provider>
}

export function useStore() {
  const s = useContext(Ctx)
  if (!s) throw new Error('StoreProvider mancante')
  return s
}
