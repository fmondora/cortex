import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import * as D from './data'
import { recentSeed } from './files'

export type Theme = 'system' | 'light' | 'dark'
export type TerminalMode = 'tab' | 'sidebar'
/** «Una colonna»: la sidebar unica di prima. «Due colonne»: barra stretta + barra contestuale. */
export type Layout = 'one' | 'two'
export type Project = { id: string; name: string }

export type AttentionKind = 'job' | 'bot' | 'proposal' | 'signal' | 'result'

export type Attention = {
  id: string
  title: string
  detail: string
  project?: string
  kind: AttentionKind
  target: D.View
  botId?: string
  at?: number
}

/** Proposte, segnalazioni e risultati che arrivano dai bot. */
type BotAttention = {
  id: string
  botId: string
  project: string
  kind: 'proposal' | 'signal' | 'result'
  title: string
  detail: string
  at: number
  draft?: D.JobDraft
  jobId?: string
  status: 'open' | 'approved' | 'discarded'
}

interface Store {
  chats: D.ChatMeta[]
  notes: D.Note[]
  jobs: D.Job[]
  bots: D.Bot[]
  messages: Record<string, D.Message[]>
  view: D.View
  expanded: Record<string, boolean>
  terminalMode: TerminalMode
  theme: Theme
  attentions: Attention[]
  projects: Project[]
  layout: Layout
  /** La seconda barra (solo con «due colonne»): ⌘B la apre e la chiude. */
  side2Open: boolean
  /** Per progetto, i file aperti di recente (il più recente prima). */
  recentFiles: Record<string, string[]>
  go(v: D.View): void
  toggleProject(id: string): void
  openProject(id: string): void
  setTerminalMode(m: TerminalMode): void
  setTheme(t: Theme): void
  setLayout(l: Layout): void
  toggleSide2(open?: boolean): void
  /** Un progetto nuovo: nessun bot può agire su di lui finché non lo spunti. */
  addProject(): void
  appendMessage(key: string, m: D.Message): void
  newChat(project: string): void
  touchChat(id: string, text: string): void
  updateNote(id: string, body: string): void
  setJobStatus(id: string, s: D.JobStatus): void
  updateBot(id: string, patch: Partial<Pick<D.Bot, 'soul' | 'schedule' | 'mode'>>): void
  /** Lo stato unico delle caselle bot ↔ progetto. `on` assente: inverte. */
  toggleBotProject(id: string, project: string, on?: boolean): void
  runBot(id: string): void
  resolveAttention(id: string, action: 'approve' | 'discard'): void
}

const Ctx = createContext<Store | null>(null)

let seq = 0
export const uid = (p: string) => `${p}-${Date.now().toString(36)}-${seq++}`

const WAKE_MS = 4000
const JOB_MS = 6000
const RECENT_FILES = 6
const NEW_NAMES = ['orto', 'cantina', 'soffitta', 'biblioteca', 'serra']

export function projectOf(v: D.View, chats: D.ChatMeta[], jobs: D.Job[]): string | undefined {
  switch (v.kind) {
    case 'chat':
      return chats.find((c) => c.id === v.chatId)?.project
    case 'files':
    case 'file':
      return v.project
    case 'job':
      return jobs.find((j) => j.id === v.jobId)?.project
    case 'terminal':
      return v.project
    default:
      return undefined
  }
}

const byRecent = (a: D.ChatMeta, b: D.ChatMeta) => Date.parse(b.lastActive) - Date.parse(a.lastActive)

/** Recenti (al massimo RECENT_MAX, non scadute) e archiviate di un progetto. */
export function splitChats(chats: D.ChatMeta[], project: string, now = Date.now()) {
  const all = chats.filter((c) => c.project === project).sort(byRecent)
  const fresh = all.filter((c) => !D.isStale(c.lastActive, now))
  const recent = fresh.slice(0, D.RECENT_MAX)
  const archived = all.filter((c) => !recent.includes(c))
  return { recent, archived }
}

export const lastChatOf = (chats: D.ChatMeta[], project: string) =>
  chats.filter((c) => c.project === project).sort(byRecent)[0]

export function StoreProvider({ children }: { children: ReactNode }) {
  const [chats, setChats] = useState(D.chats)
  const [notes, setNotes] = useState(D.notes)
  const [jobs, setJobs] = useState(D.jobs)
  const [bots, setBots] = useState(D.bots)
  const [botAtt, setBotAtt] = useState<BotAttention[]>([])
  const [messages, setMessages] = useState(D.messages)
  // «L'ultimo posto»: l'ultima chat di cortex.
  const [view, setView] = useState<D.View>(() => ({ kind: 'chat', chatId: lastChatOf(D.chats, 'cortex').id }))
  const [expanded, setExpanded] = useState<Record<string, boolean>>({ cortex: true, gittana: false, finance: false })
  const [terminalMode, setTerminalModeRaw] = useState<TerminalMode>('tab')
  const [theme, setTheme] = useState<Theme>('system')
  const [recentFiles, setRecentFiles] = useState<Record<string, string[]>>(recentSeed)
  const [projects, setProjects] = useState<Project[]>(D.projects)
  const [layout, setLayout] = useState<Layout>('two')
  const [side2Open, setSide2Open] = useState(true)

  // Letture fresche per le azioni simulate, senza rifare le callback a ogni cambio.
  const botsRef = useRef(bots)
  botsRef.current = bots
  const botAttRef = useRef(botAtt)
  botAttRef.current = botAtt
  const chatsRef = useRef(chats)
  chatsRef.current = chats
  const messagesRef = useRef(messages)
  messagesRef.current = messages
  const roundRef = useRef(0)
  const projectsRef = useRef(projects)
  projectsRef.current = projects

  useEffect(() => {
    const el = document.documentElement
    if (theme === 'system') delete el.dataset.theme
    else el.dataset.theme = theme
  }, [theme])

  const go = useCallback(
    (v: D.View) => {
      setView(v)
      const p = projectOf(v, chats, jobs)
      if (p) setExpanded((e) => (e[p] ? e : { ...e, [p]: true }))
      // Aprire un file (a tutta larghezza o in split) lo mette in cima ai recenti.
      const path = v.kind === 'file' ? v.path : v.kind === 'chat' ? v.side : undefined
      if (p && path)
        setRecentFiles((r) => ({ ...r, [p]: [path, ...(r[p] ?? []).filter((x) => x !== path)].slice(0, RECENT_FILES) }))
    },
    [chats, jobs],
  )

  const toggleProject = useCallback((id: string) => setExpanded((e) => ({ ...e, [id]: !e[id] })), [])

  // Cambiare modalità del terminale porta con sé la vista corrente.
  const setTerminalMode = useCallback(
    (m: TerminalMode) => {
      setTerminalModeRaw(m)
      setView((v) => {
        if (m === 'tab' && v.kind === 'terminal') {
          const c = lastChatOf(chats, v.project)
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

  // Una chat vuota già aperta si riusa: «+ Nuova chat» non accumula chat vuote.
  const newChat = useCallback((project: string) => {
    const now = new Date().toISOString()
    const empty = chatsRef.current.find(
      (c) => c.project === project && c.title === 'Nuova chat' && (messagesRef.current[c.id]?.length ?? 0) === 0,
    )
    const id = empty?.id ?? uid(project)
    if (empty) setChats((cs) => cs.map((c) => (c.id === id ? { ...c, lastActive: now } : c)))
    else {
      setChats((cs) => [...cs, { id, project, title: 'Nuova chat', lastActive: now }])
      setMessages((all) => ({ ...all, [id]: [] }))
    }
    setExpanded((e) => ({ ...e, [project]: true }))
    setView({ kind: 'chat', chatId: id })
  }, [])

  const openProject = useCallback(
    (id: string) => {
      const c = lastChatOf(chatsRef.current, id)
      if (!c) return newChat(id)
      setExpanded((e) => ({ ...e, [id]: true }))
      setView({ kind: 'chat', chatId: c.id })
    },
    [newChat],
  )

  // Ogni messaggio inviato rinfresca la chat; il primo le dà anche il titolo.
  const touchChat = useCallback((id: string, text: string) => {
    const now = new Date().toISOString()
    setChats((cs) =>
      cs.map((c) => (c.id === id ? { ...c, lastActive: now, title: c.title === 'Nuova chat' ? D.titleFrom(text) : c.title } : c)),
    )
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

  /* ---------- Bot ---------- */

  const addFeed = useCallback((botId: string, text: string) => {
    setBots((bs) => bs.map((b) => (b.id === botId ? { ...b, feed: [{ id: uid('feed'), at: Date.now(), text }, ...b.feed] } : b)))
  }, [])

  const updateBot = useCallback((id: string, patch: Partial<Pick<D.Bot, 'soul' | 'schedule' | 'mode'>>) => {
    setBots((bs) => bs.map((b) => (b.id === id ? { ...b, ...patch } : b)))
  }, [])

  const toggleBotProject = useCallback((id: string, project: string, on?: boolean) => {
    setBots((bs) => bs.map((b) => (b.id === id ? { ...b, enabled: { ...b.enabled, [project]: on ?? !b.enabled[project] } } : b)))
  }, [])

  const toggleSide2 = useCallback((open?: boolean) => setSide2Open((o) => open ?? !o), [])

  // Il lavoro di un bot gira qualche secondo, poi diventa «da rivedere» con un diff finto.
  const startJob = useCallback((project: string, draft: D.JobDraft, by: string) => {
    const id = uid(`${project}-j`)
    setJobs((js) => [
      ...js,
      {
        id,
        project,
        title: draft.title,
        summary: draft.summary,
        status: 'running',
        when: 'iniziato adesso',
        by,
        steps: draft.steps.map((label, i) => ({ label, done: i === 0 })),
      },
    ])
    setTimeout(() => {
      setJobs((js) =>
        js.map((j) =>
          j.id === id && j.status === 'running'
            ? { ...j, status: 'ready', when: 'finito adesso', steps: j.steps?.map((st) => ({ ...st, done: true })), diff: D.botDiff(draft) }
            : j,
        ),
      )
    }, JOB_MS)
    return id
  }, [])

  // Un giro fatto a mano: legge gli interruttori così come sono adesso.
  const runBot = useCallback(
    (botId: string) => {
      const bot = botsRef.current.find((b) => b.id === botId)
      if (!bot) return
      const all = projectsRef.current
      const on = all.filter((p) => bot.enabled[p.id]).map((p) => p.id)
      const off = all.filter((p) => !bot.enabled[p.id]).map((p) => p.id)
      const seen = `Ha controllato ${all.length} progetti.`
      const offList = off.length > 1 ? `${off.slice(0, -1).join(', ')} e ${off.at(-1)}` : off[0]
      const offNote = off.length ? ` Ha visto anche ${offList}, ma lì non ha il permesso: non ha toccato niente.` : ''
      if (on.length === 0) return addFeed(botId, `${seen} Nessun progetto abilitato: ha solo guardato.`)
      const project = on[roundRef.current % on.length]
      const draft = D.roundDrafts[roundRef.current % D.roundDrafts.length]
      roundRef.current++
      const base = { id: uid('att'), botId, project, at: Date.now(), status: 'open' as const }
      if (bot.mode === 'accept') {
        const jobId = startJob(project, draft, bot.name)
        setBotAtt((as) => [
          { ...base, kind: 'result', title: `${bot.name} ha aperto un Lavoro`, detail: `«${draft.title}»: rivedilo quando è pronto.`, jobId },
          ...as,
        ])
        addFeed(botId, `${seen} Ha aperto un Lavoro su **${project}**: «${draft.title}».${offNote}`)
      } else {
        setBotAtt((as) => [{ ...base, kind: 'proposal', title: `${bot.name} propone un Lavoro`, detail: `«${draft.title}»`, draft }, ...as])
        addFeed(botId, `${seen} Su **${project}** ti propone «${draft.title}».${offNote}`)
      }
    },
    [addFeed, startJob],
  )

  // La sveglia della demo: una volta sola. Rilegge le caselle al momento del risveglio:
  // dove il Tester è spuntato propone un Lavoro, dove non lo è si limita a segnalare.
  useEffect(() => {
    const t = setTimeout(() => {
      const w = D.wakeDemo
      const bot = botsRef.current.find((b) => b.id === w.botId)
      const name = bot?.name ?? 'Il bot'
      const now = Date.now()
      const items: BotAttention[] = []
      const parts: string[] = []
      for (const [id, x] of [['wake-proposal', w.proposal], ['wake-signal', w.signal]] as const) {
        const can = !!bot?.enabled[x.project]
        const base = { id, botId: w.botId, project: x.project, at: now, status: 'open' as const }
        if (can) {
          const detail = x === w.proposal ? w.proposal.detail : `«${x.draft.title}»`
          items.push({ ...base, kind: 'proposal', title: `${name} propone un Lavoro`, detail, draft: x.draft })
          parts.push(`su **${x.project}** propone «${x.draft.title}»`)
        } else {
          const detail = x === w.signal ? w.signal.detail : `${x.detail.replace(/»$/, '')} Non ho il permesso su ${x.project}: te lo segnalo e basta.»`
          items.push({ ...base, kind: 'signal', title: `${name} ha visto qualcosa, ma non può agire`, detail })
          parts.push(`su **${x.project}** ha visto qualcosa, ma lì non ha il permesso: te l'ha solo segnalato`)
        }
      }
      setBotAtt((as) => [...items.reverse(), ...as])
      addFeed(w.botId, `Si è svegliato e ha controllato ${projectsRef.current.length} progetti: ${parts.join('; ')}.`)
    }, WAKE_MS)
    return () => clearTimeout(t)
  }, [addFeed])

  // Nessun bot ha la casella spuntata sul progetto nuovo: `enabled` non ha la chiave, cioè «spento».
  const addProject = useCallback(() => {
    const taken = new Set(projectsRef.current.map((p) => p.id))
    const base = NEW_NAMES.find((n) => !taken.has(n)) ?? 'progetto'
    let id = base
    for (let i = 2; taken.has(id); i++) id = `${base}-${i}`
    setProjects((ps) => [...ps, { id, name: id }])
    newChat(id)
    setSide2Open(true)
  }, [newChat])

  const resolveAttention = useCallback(
    (id: string, action: 'approve' | 'discard') => {
      const a = botAttRef.current.find((x) => x.id === id)
      if (!a || a.status !== 'open') return
      const bot = botsRef.current.find((b) => b.id === a.botId)
      const name = bot?.name ?? 'Il bot'
      setBotAtt((as) => as.map((x) => (x.id === id ? { ...x, status: action === 'approve' ? 'approved' : 'discarded' } : x)))

      if (a.kind === 'proposal' && a.draft) {
        // Il permesso si ricontrolla al momento del sì: un progetto spento nel frattempo non si tocca.
        if (action === 'approve' && !bot?.enabled[a.project]) {
          addFeed(a.botId, `Non ha più il permesso su **${a.project}**: la proposta «${a.draft.title}» è caduta.`)
        } else if (action === 'approve') {
          const jobId = startJob(a.project, a.draft, name)
          addFeed(a.botId, `Hai approvato: ha avviato «${a.draft.title}» su **${a.project}**.`)
          setExpanded((e) => ({ ...e, [a.project]: true }))
          setView({ kind: 'job', jobId })
        } else addFeed(a.botId, `Hai scartato la proposta «${a.draft.title}». Non ha toccato niente.`)
      } else if (a.kind === 'result' && a.jobId) {
        if (action === 'approve') {
          setExpanded((e) => ({ ...e, [a.project]: true }))
          setView({ kind: 'job', jobId: a.jobId })
        } else {
          setJobStatus(a.jobId, 'discarded')
          addFeed(a.botId, `Hai scartato il lavoro su **${a.project}**.`)
        }
      }
    },
    [addFeed, startJob, setJobStatus],
  )

  const attentions = useMemo(() => {
    const out: Attention[] = []
    for (const a of botAtt) {
      if (a.status !== 'open') continue
      out.push({
        id: a.id,
        kind: a.kind,
        title: a.title,
        detail: a.detail,
        project: a.project,
        botId: a.botId,
        at: a.at,
        target: a.kind === 'result' && a.jobId ? { kind: 'job', jobId: a.jobId } : { kind: 'bot', botId: a.botId },
      })
    }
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
        botId: 'revisore',
        target: { kind: 'bot', botId: 'revisore', tab: 'chat' },
      })
    return out
  }, [botAtt, jobs, messages])

  const value = useMemo<Store>(
    () => ({
      chats,
      notes,
      jobs,
      bots,
      messages,
      view,
      expanded,
      terminalMode,
      theme,
      attentions,
      recentFiles,
      projects,
      layout,
      side2Open,
      setLayout,
      toggleSide2,
      addProject,
      go,
      toggleProject,
      openProject,
      setTerminalMode,
      setTheme,
      appendMessage,
      newChat,
      touchChat,
      updateNote,
      setJobStatus,
      updateBot,
      toggleBotProject,
      runBot,
      resolveAttention,
    }),
    [
      chats, notes, jobs, bots, messages, view, expanded, terminalMode, theme, attentions, recentFiles,
      projects, layout, side2Open, toggleSide2, addProject, go, toggleProject, openProject, setTerminalMode, appendMessage, newChat, touchChat,
      updateNote, setJobStatus, updateBot, toggleBotProject, runBot, resolveAttention,
    ],
  )

  return <Ctx.Provider value={value}>{children}</Ctx.Provider>
}

export function useStore() {
  const s = useContext(Ctx)
  if (!s) throw new Error('StoreProvider mancante')
  return s
}
