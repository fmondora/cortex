import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import * as D from './data'
import * as A from './agentic'
import { memoryPool, ruleDiff, timeLabel, withName, type BotDraft } from './bots'
import { recentSeed } from './files'
import { botNotes, DEFAULT_LIMIT, fleet, GROUP_LOOK, limitsSeed, logPath, queueSeed, seedAttentions, slugify } from './fleet'
import { resolveTheme, type ThemeId, type Variant } from './themes/theme'
import { templateById } from './themes/templates'
import ssFavicon from './themes/sacredspace/favicon.svg'

export type Theme = ThemeId
export type TerminalMode = 'tab' | 'sidebar'
/** «Una colonna»: la sidebar unica di prima. «Due colonne»: barra stretta + barra contestuale. */
export type Layout = 'one' | 'two'
export type Project = { id: string; name: string }

export type AttentionKind = 'job' | 'bot' | 'proposal' | 'signal' | 'result' | 'memory' | 'gate'

export type Attention = {
  id: string
  title: string
  detail: string
  project?: string
  kind: AttentionKind
  target: D.View
  botId?: string
  at?: number
  urgent?: boolean
}

type BotAttention = D.BotAttention

/**
 * «Quanto può disturbarti» applicato a un'Attenzione: `loud` sta in cima e conta nel badge;
 * `quiet` è non urgente di un bot «solo urgenti»; `digest` finisce nel riepilogo giornaliero.
 */
export function loudness(a: Attention, bots: D.Bot[]): 'loud' | 'quiet' | 'digest' {
  const b = a.botId ? bots.find((x) => x.id === a.botId) : undefined
  if (!b || b.notify === 'all') return 'loud'
  if (b.notify === 'digest') return 'digest'
  return a.urgent ? 'loud' : 'quiet'
}

/** I bot con un Lavoro in corso adesso. */
export const activeBotIds = (jobs: D.Job[]) => new Set(jobs.filter((j) => j.status === 'running' && j.botId).map((j) => j.botId!))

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
  /** Le Attenzioni che disturbano davvero: quelle che fanno il badge. */
  loudCount: number
  projects: Project[]
  /** Per progetto, quanti bot possono lavorare insieme. */
  limits: Record<string, number>
  /** Per progetto, i bot in attesa di un posto. */
  queue: Record<string, D.QueueEntry[]>
  setLimit(project: string, n: number): void
  unqueue(project: string, entryId: string): void
  /** Un bot si apre come un progetto: riprende la sua ultima chat. */
  openBot(id: string): void
  togglePin(id: string): void
  /** «Inattivo da 3 settimane: archiviare?» → Ignora. */
  dismissIdle(id: string): void
  /** Una versione nuova di SOUL.md, se è cambiato dall'ultima. */
  snapshotSoul(botId: string, msg: string): void
  restoreSoul(botId: string, versionId: string): void
  /** Il bot appena creato: la sua cartella mostra «Cartella creata». */
  fresh: string | null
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
  /** La variante chiara/scura di TeamSystem e SacredSpace. */
  themeVariant: Variant
  setThemeVariant(v: Variant): void
  /** Il tema per progetto o per cartella bot (`bot:<id>`). Assente: come l'app. */
  themeOf: Record<string, Theme>
  setThemeOf(key: string, t: Theme | undefined): void
  prefersDark: boolean
  /** «Nuova nota da template»: crea la nota e la apre nell'editor. */
  newNoteFromTemplate(project: string, templateId: string): void
  /** La nota appena creata da template: si apre in Modifica. */
  freshNote: string | null
  setLayout(l: Layout): void
  toggleSide2(open?: boolean): void
  /** Un progetto nuovo: nessun bot può agire su di lui finché non lo spunti. */
  addProject(): void
  appendMessage(key: string, m: D.Message): void
  newChat(project: string): void
  touchChat(id: string, text: string): void
  updateNote(id: string, body: string): void
  setJobStatus(id: string, s: D.JobStatus): void
  updateBot(id: string, patch: BotPatch): void
  /** Il foglio «Nuovo bot». */
  newBotOpen: boolean
  openNewBot(open: boolean): void
  createBot(d: BotDraft): void
  duplicateBot(id: string): void
  setPaused(id: string, paused: boolean): void
  setArchived(id: string, archived: boolean): void
  deleteBot(id: string): void
  /** «Simula un ricordo»: una voce nuova in MEMORY.md, secondo la modalità della memoria. */
  simulateMemory(id: string): void
  resolveMemory(botId: string, memId: string, action: 'approve' | 'discard' | 'undo' | 'remove'): void
  /** Aggiunge a SOUL.md la regola di un «d'ora in poi …». */
  applySoulRule(botId: string, rule: string): void
  setCard(convKey: string, msgId: string, status: D.SoulCard['status']): void
  /** Lo stato unico delle caselle bot ↔ progetto. `on` assente: inverte. */
  toggleBotProject(id: string, project: string, on?: boolean): void
  runBot(id: string): void
  resolveAttention(id: string, action: 'approve' | 'discard'): void
  /** I giri in corso (e quelli finiti in questa sessione) di agenti, pipeline e sessioni. */
  runs: A.LiveRun[]
  /** «Ferma»: un giro dal vivo, o un Lavoro in corso (`job:<id>`). */
  stopRun(id: string): void
  /** Un fallimento visto: non è più un'Attenzione. */
  ackRun(id: string): void
  /** Per progetto, i plugin installati e la loro versione. */
  installed: Record<string, Record<string, string>>
  setPlugin(project: string, pluginId: string, action: 'install' | 'update' | 'remove'): void
  /** Il file grezzo di un agente, modificato a mano (`<progetto>:<agente>`). Solo in memoria. */
  agentRaw: Record<string, string>
  setAgentRaw(key: string, raw?: string): void
  /** Per pipeline (`<progetto>:<pipeline>`): cancelli decisi, risposte a questions.md, voci nuove del notaio. */
  pipeDecisions: Record<string, A.PipeDecisions>
  decideGate(project: string, pipelineId: string, nodeId: string, verdict: 'approved' | 'rejected'): void
  answerQuestion(project: string, pipelineId: string, qId: string, text: string): void
  /** Le pipeline accettate da «Leggi con l'AI», per progetto. */
  extraPipelines: Record<string, A.Pipeline[]>
  acceptPipeline(project: string, p: A.Pipeline): void
}

export type BotPatch = Partial<Omit<D.Bot, 'id' | 'feed' | 'memory' | 'history'>>

const Ctx = createContext<Store | null>(null)

let seq = 0
export const uid = (p: string) => `${p}-${Date.now().toString(36)}-${seq++}`

const WAKE_MS = 4000
const JOB_MS = 6000
const RECENT_FILES = 6
const NEW_NAMES = ['orto', 'cantina', 'soffitta', 'biblioteca', 'serra']
const RUN_MS = [34_000, 52_000, 18_000, 71_000]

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
    case 'agents':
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

/** Ogni Attenzione di partenza ha la sua riga nel registro del bot: così il registro di oggi esiste. */
function seedState() {
  const atts = seedAttentions(fleet)
  const bots = fleet.map((b) => {
    const mine = atts.filter((a) => a.botId === b.id)
    if (!mine.length) return b
    const feed: D.FeedItem[] = mine.map((a) => ({
      id: `feed-${a.id}`,
      at: a.at,
      text: `${a.kind === 'proposal' ? `Su **${a.project}** ti propone un Lavoro` : `Su **${a.project}** ha visto una cosa`}: ${a.detail}`,
      run: { trigger: 'sveglia', project: a.project, outcome: a.kind === 'proposal' ? 'proposta' : 'segnalazione', ms: 22_000, attId: a.id },
    }))
    return { ...b, feed: [...feed, ...b.feed].sort((x, y) => y.at - x.at) }
  })
  return { atts, bots }
}

export function StoreProvider({ children }: { children: ReactNode }) {
  const [seed] = useState(seedState)
  const [chats, setChats] = useState(D.chats)
  const [notes, setNotes] = useState(() => [...D.notes, ...botNotes])
  const [jobs, setJobs] = useState(D.jobs)
  const [bots, setBots] = useState(seed.bots)
  const [botAtt, setBotAtt] = useState<BotAttention[]>(seed.atts)
  const [limits, setLimits] = useState(limitsSeed)
  const [queue, setQueue] = useState(queueSeed)
  const [fresh, setFresh] = useState<string | null>(null)
  const [messages, setMessages] = useState(D.messages)
  // «L'ultimo posto»: l'ultima chat di cortex.
  const [view, setView] = useState<D.View>(() => ({ kind: 'chat', chatId: lastChatOf(D.chats, 'cortex').id }))
  const [expanded, setExpanded] = useState<Record<string, boolean>>({ cortex: true, gittana: false, finance: false })
  const [terminalMode, setTerminalModeRaw] = useState<TerminalMode>('tab')
  const [theme, setTheme] = useState<Theme>('system')
  const [themeVariant, setThemeVariant] = useState<Variant>('auto')
  const [themeOf, setThemeOfState] = useState<Record<string, Theme>>({})
  const [freshNote, setFreshNote] = useState<string | null>(null)
  const [prefersDark, setPrefersDark] = useState(() => window.matchMedia('(prefers-color-scheme: dark)').matches)
  const [recentFiles, setRecentFiles] = useState<Record<string, string[]>>(recentSeed)
  const [projects, setProjects] = useState<Project[]>(D.projects)
  const [layout, setLayout] = useState<Layout>('two')
  const [side2Open, setSide2Open] = useState(true)
  const [newBotOpen, setNewBotOpen] = useState(false)
  const [runs, setRuns] = useState<A.LiveRun[]>(() => A.liveSeed())
  const [installed, setInstalled] = useState(A.installedSeed)
  const [agentRaw, setAgentRawState] = useState<Record<string, string>>({})
  const [pipeDecisions, setPipeDecisions] = useState<Record<string, A.PipeDecisions>>({})
  const [extraPipelines, setExtraPipelines] = useState<Record<string, A.Pipeline[]>>({})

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
  const jobsRef = useRef(jobs)
  jobsRef.current = jobs
  const limitsRef = useRef(limits)
  limitsRef.current = limits
  const memSeq = useRef<Record<string, number>>({})
  const queueRef = useRef(queue)
  queueRef.current = queue
  const notesRef = useRef(notes)
  notesRef.current = notes

  useEffect(() => {
    const mq = window.matchMedia('(prefers-color-scheme: dark)')
    const on = () => setPrefersDark(mq.matches)
    mq.addEventListener('change', on)
    return () => mq.removeEventListener('change', on)
  }, [])

  // La radice prende il tema globale: barra 1, popover, ⌘P e tutto ciò che non ha un tema suo.
  useEffect(() => {
    const el = document.documentElement
    const r = resolveTheme(theme, themeVariant, prefersDark)
    el.dataset.look = r.look
    el.dataset.mode = r.mode
    // Con SacredSpace anche la favicon è la sua.
    let icon = document.querySelector<HTMLLinkElement>('link[rel="icon"]')
    if (r.look === 'sacredspace') {
      if (!icon) {
        icon = document.createElement('link')
        icon.rel = 'icon'
        icon.type = 'image/svg+xml'
        document.head.appendChild(icon)
      }
      icon.href = ssFavicon
    } else icon?.remove()
  }, [theme, themeVariant, prefersDark])

  const setThemeOf = useCallback((key: string, t: Theme | undefined) => {
    setThemeOfState((all) => {
      const next = { ...all }
      if (t) next[key] = t
      else delete next[key]
      return next
    })
  }, [])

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

  const openBot = useCallback(
    (id: string) => {
      openProject(D.botKey(id))
      setSide2Open(true)
    },
    [openProject],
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

  const newNoteFromTemplate = useCallback(
    (project: string, templateId: string) => {
      const tpl = templateById(templateId)
      if (!tpl) return
      const taken = new Set(notesRef.current.filter((n) => n.project === project).map((n) => n.path))
      let path = `note/${tpl.slug}.md`
      for (let i = 2; taken.has(path); i++) path = `note/${tpl.slug}-${i}.md`
      const bot = botsRef.current.find((b) => D.botKey(b.id) === project)
      const space = bot ? bot.name : (projectsRef.current.find((p) => p.id === project)?.name ?? project)
      const today = new Date().toLocaleDateString('it-IT', { day: 'numeric', month: 'long', year: 'numeric' })
      const body = tpl.body(space, today)
      const id = uid(`${project}-nota`)
      setNotes((ns) => [...ns, { id, project, path, title: /^#\s+(.+)$/m.exec(body)?.[1] ?? tpl.name, body, template: tpl.id }])
      setFreshNote(id)
      setExpanded((e) => ({ ...e, [project]: true }))
      setView({ kind: 'file', project, path })
      setRecentFiles((r) => ({ ...r, [project]: [path, ...(r[project] ?? []).filter((x) => x !== path)].slice(0, RECENT_FILES) }))
    },
    [],
  )

  const setJobStatus = useCallback((id: string, s: D.JobStatus) => {
    setJobs((js) => js.map((j) => (j.id === id ? { ...j, status: s } : j)))
  }, [])

  /* ---------- Bot ---------- */

  const addFeed = useCallback((botId: string, text: string, run?: D.FeedItem['run']) => {
    setBots((bs) => bs.map((b) => (b.id === botId ? { ...b, feed: [{ id: uid('feed'), at: Date.now(), text, run }, ...b.feed] } : b)))
  }, [])

  const updateBot = useCallback((id: string, patch: BotPatch) => {
    setBots((bs) => bs.map((b) => (b.id === id ? { ...b, ...patch } : b)))
  }, [])

  const openNewBot = useCallback((open: boolean) => setNewBotOpen(open), [])

  /** Uno slug libero tra le cartelle dei bot: `giardiniere`, poi `giardiniere-2`… */
  const freeSlug = (base: string) => {
    const taken = new Set(botsRef.current.map((b) => b.id))
    let id = base
    for (let i = 2; taken.has(id); i++) id = `${base}-${i}`
    return id
  }

  // «Crea bot» crea la cartella: SOUL.md, MEMORY.md vuota, bot.json, le istruzioni del gruppo e il registro.
  const createBot = useCallback((d: BotDraft) => {
    const name = d.name.trim() || 'Senza nome'
    const id = freeSlug(slugify(name))
    const soul = withName(d.soul, name)
    const now = Date.now()
    const bot: D.Bot = {
      id,
      name,
      role: d.role.trim() || 'Un bot nuovo, ancora da raccontare.',
      group: d.group,
      slug: id,
      soul,
      history: [{ id: uid('ver'), at: now, msg: 'Creata con «Nuovo bot»', soul }],
      pinned: true,
      notify: 'all',
      budget: { runs: 10, used: 0 },
      mode: d.mode,
      platform: d.platform,
      icon: d.icon,
      color: d.color,
      triggers: d.triggers,
      enabled: { ...d.enabled },
      memory: [],
      memoryMode: d.memoryMode,
      feed: [{ id: uid('feed'), at: now, text: `Cartella creata in \`${D.BOTS_ROOT}/${id}/\`. Ancora nessun giro.` }],
    }
    const key = D.botKey(id)
    setBots((bs) => [...bs, bot])
    setNotes((ns) => [
      ...ns,
      ...Object.entries(GROUP_LOOK[d.group].istruzioni).map(([file, body]) => ({
        id: `${id}:${file}`,
        project: key,
        path: `istruzioni/${file}`,
        title: /^#\s+(.+)$/m.exec(body)?.[1] ?? file,
        body,
      })),
    ])
    setNewBotOpen(false)
    setFresh(id)
    setView({ kind: 'files', project: key })
    setSide2Open(true)
  }, [])

  // Stessa anima, stessi permessi, stesse istruzioni. La memoria, le chat e il registro ripartono vuoti.
  const duplicateBot = useCallback((id: string) => {
    const src = botsRef.current.find((b) => b.id === id)
    if (!src) return
    const nid = freeSlug(`${src.id}-copia`)
    const now = Date.now()
    const copy: D.Bot = {
      ...src,
      id: nid,
      slug: nid,
      name: `${src.name} (copia)`,
      enabled: { ...src.enabled },
      triggers: { chat: src.triggers.chat, times: src.triggers.times.map((t) => ({ ...t, id: uid('tt') })) },
      history: [{ id: uid('ver'), at: now, msg: `Copiata da ${src.name}`, soul: src.soul }],
      budget: { ...src.budget, used: 0 },
      memory: [],
      paused: false,
      archived: false,
      idleDays: undefined,
      feed: [{ id: uid('feed'), at: now, text: `È nato come copia di **${src.name}**, in \`${D.BOTS_ROOT}/${nid}/\`. La memoria non si copia.` }],
    }
    setBots((bs) => [...bs, copy])
    setNotes((ns) => [
      ...ns,
      ...ns.filter((n) => n.project === D.botKey(id)).map((n) => ({ ...n, id: `${nid}:${n.path}`, project: D.botKey(nid) })),
    ])
    setFresh(nid)
    setView({ kind: 'files', project: D.botKey(nid) })
  }, [])

  const setPaused = useCallback(
    (id: string, paused: boolean) => {
      updateBot(id, { paused })
      addFeed(id, paused ? 'In pausa: niente sveglia e niente giri finché non lo riprendi.' : 'Ripreso: la sveglia e i giri ripartono.')
    },
    [updateBot, addFeed],
  )

  const setArchived = useCallback(
    (id: string, archived: boolean) => {
      updateBot(id, { archived, ...(archived ? {} : { idleDays: undefined }) })
      addFeed(id, archived ? 'Archiviato: non compare più nella barra e non gira.' : 'Ripristinato dall\'archivio.')
    },
    [updateBot, addFeed],
  )

  // Sparisce la cartella intera: anima, memoria, istruzioni, registro e chat.
  const deleteBot = useCallback((id: string) => {
    const key = D.botKey(id)
    const gone = new Set(chatsRef.current.filter((c) => c.project === key).map((c) => c.id))
    setBots((bs) => bs.filter((b) => b.id !== id))
    setBotAtt((as) => as.filter((a) => a.botId !== id))
    setNotes((ns) => ns.filter((n) => n.project !== key))
    setChats((cs) => cs.filter((c) => c.project !== key))
    setQueue((q) => Object.fromEntries(Object.entries(q).map(([p, es]) => [p, es.filter((e) => e.botId !== id)])))
    setMessages((all) => Object.fromEntries(Object.entries(all).filter(([k]) => !gone.has(k))))
    setView((v) => (projectOf(v, chatsRef.current, jobsRef.current) === key ? { kind: 'bots' } : v))
  }, [])

  const togglePin = useCallback((id: string) => setBots((bs) => bs.map((b) => (b.id === id ? { ...b, pinned: !b.pinned } : b))), [])
  const dismissIdle = useCallback((id: string) => updateBot(id, { idleDismissed: true }), [updateBot])

  const pushVersion = (b: D.Bot, msg: string, soul = b.soul): D.Bot => ({
    ...b,
    soul,
    history: [...b.history, { id: uid('ver'), at: Date.now(), msg, soul }],
  })

  const snapshotSoul = useCallback((botId: string, msg: string) => {
    setBots((bs) => bs.map((b) => (b.id === botId && b.history.at(-1)?.soul !== b.soul ? pushVersion(b, msg) : b)))
  }, [])

  // Ripristinare non cancella niente: la versione vecchia torna come versione nuova, come un revert.
  const restoreSoul = useCallback((botId: string, versionId: string) => {
    setBots((bs) =>
      bs.map((b) => {
        const v = b.history.find((x) => x.id === versionId)
        if (b.id !== botId || !v) return b
        return pushVersion(b, `Ripristinata la versione del ${D.clock(v.at)}: «${v.msg}»`, v.soul)
      }),
    )
  }, [])

  const simulateMemory = useCallback((id: string) => {
    const bot = botsRef.current.find((b) => b.id === id)
    if (!bot) return
    const pool = memoryPool[id] ?? memoryPool.default
    const n = memSeq.current[id] ?? 0
    memSeq.current[id] = n + 1
    const text = pool[n % pool.length]
    const propose = bot.memoryMode === 'propose'
    const entry: D.MemoryEntry = { id: uid('mem'), at: Date.now(), text, status: propose ? 'pending' : 'ok', undo: !propose }
    setBots((bs) => bs.map((b) => (b.id === id ? { ...b, memory: [...b.memory, entry] } : b)))
  }, [])

  const resolveMemory = useCallback((botId: string, memId: string, action: 'approve' | 'discard' | 'undo' | 'remove') => {
    setBots((bs) =>
      bs.map((b) => {
        if (b.id !== botId) return b
        const memory =
          action === 'approve'
            ? b.memory.map((m) => (m.id === memId ? { ...m, status: 'ok' as const, undo: false } : m))
            : b.memory.filter((m) => m.id !== memId)
        return { ...b, memory }
      }),
    )
  }, [])

  const applySoulRule = useCallback((botId: string, rule: string) => {
    setBots((bs) => bs.map((b) => (b.id === botId ? pushVersion(b, `Regola dalla chat: «${rule.replace(/\.$/, '')}»`, ruleDiff(b.soul, rule).next) : b)))
  }, [])

  const setCard = useCallback((convKey: string, msgId: string, status: D.SoulCard['status']) => {
    setMessages((all) => ({
      ...all,
      [convKey]: (all[convKey] ?? []).map((m) => (m.id === msgId && m.card ? { ...m, card: { ...m.card, status } } : m)),
    }))
  }, [])

  const toggleBotProject = useCallback((id: string, project: string, on?: boolean) => {
    setBots((bs) => bs.map((b) => (b.id === id ? { ...b, enabled: { ...b.enabled, [project]: on ?? !b.enabled[project] } } : b)))
  }, [])

  const toggleSide2 = useCallback((open?: boolean) => setSide2Open((o) => open ?? !o), [])

  // Il lavoro di un bot gira qualche secondo, poi diventa «da rivedere» con un diff finto.
  // `apply`: con «Accesso completo» il Lavoro si applica da solo, senza passare dalla revisione.
  const startJob = useCallback((project: string, draft: D.JobDraft, by: string, apply = false, botId?: string) => {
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
        botId,
        steps: draft.steps.map((label, i) => ({ label, done: i === 0 })),
      },
    ])
    setTimeout(() => {
      setJobs((js) =>
        js.map((j) =>
          j.id === id && j.status === 'running'
            ? { ...j, status: apply ? 'approved' : 'ready', when: apply ? 'applicato da solo' : 'finito adesso', steps: j.steps?.map((st) => ({ ...st, done: true })), diff: D.botDiff(draft) }
            : j,
        ),
      )
    }, JOB_MS)
    return id
  }, [])

  // Il progetto ha un massimo di bot contemporanei: oltre, il bot aspetta in coda. Undefined: è in coda.
  const launch = useCallback(
    (project: string, draft: D.JobDraft, bot: D.Bot, apply = false) => {
      const running = jobsRef.current.filter((j) => j.project === project && j.status === 'running').length
      if (running >= (limitsRef.current[project] ?? DEFAULT_LIMIT)) {
        setQueue((q) => ({ ...q, [project]: [...(q[project] ?? []), { id: uid('q'), botId: bot.id, draft, apply, at: Date.now() }] }))
        return undefined
      }
      return startJob(project, draft, bot.name, apply, bot.id)
    },
    [startJob],
  )

  // Si libera un posto (un Lavoro finisce, o alzi il massimo): parte il primo della coda.
  useEffect(() => {
    for (const [p, entries] of Object.entries(queue)) {
      if (!entries.length) continue
      const running = jobs.filter((j) => j.project === p && j.status === 'running').length
      const free = (limits[p] ?? DEFAULT_LIMIT) - running
      if (free <= 0) continue
      const take = entries.slice(0, free)
      setQueue((q) => ({ ...q, [p]: (q[p] ?? []).filter((e) => !take.some((t) => t.id === e.id)) }))
      for (const e of take) {
        const bot = botsRef.current.find((b) => b.id === e.botId)
        if (!bot) continue
        startJob(p, e.draft, bot.name, e.apply, bot.id)
        addFeed(bot.id, `Si è liberato un posto su **${p}**: è uscito dalla coda e ha avviato «${e.draft.title}».`, {
          trigger: 'dalla coda',
          project: p,
          outcome: 'Lavoro aperto',
          ms: Date.now() - e.at,
        })
      }
    }
  }, [queue, jobs, limits, startJob, addFeed])

  const setLimit = useCallback((project: string, n: number) => setLimits((l) => ({ ...l, [project]: Math.max(1, Math.min(9, n)) })), [])
  const unqueue = useCallback((project: string, entryId: string) => {
    const e = queueRef.current[project]?.find((x) => x.id === entryId)
    setQueue((q) => ({ ...q, [project]: (q[project] ?? []).filter((x) => x.id !== entryId) }))
    if (e) addFeed(e.botId, `L'hai tolto dalla coda di **${project}**: «${e.draft.title}» non parte.`)
  }, [addFeed])

  // Un giro fatto a mano: legge gli interruttori così come sono adesso. In pausa o senza budget non parte.
  const runBot = useCallback(
    (botId: string) => {
      const bot = botsRef.current.find((b) => b.id === botId)
      if (!bot) return
      const ms = RUN_MS[roundRef.current % RUN_MS.length]
      if (bot.paused || bot.archived)
        return addFeed(botId, `${bot.archived ? 'È archiviato' : 'È in pausa'}: il giro non è partito.`, { trigger: 'a mano', outcome: 'non partito', ms: 0 })
      if (bot.budget.used >= bot.budget.runs)
        return addFeed(botId, `Budget di oggi finito (${bot.budget.runs} giri): il giro non è partito. Riparte domani, o alza il budget.`, {
          trigger: 'a mano',
          outcome: 'non partito',
          ms: 0,
        })
      updateBot(botId, { budget: { ...bot.budget, used: bot.budget.used + 1 } })
      const all = projectsRef.current
      const on = all.filter((p) => bot.enabled[p.id]).map((p) => p.id)
      const off = all.filter((p) => !bot.enabled[p.id]).map((p) => p.id)
      const seen = `Ha controllato ${all.length} progetti.`
      const offList = off.length > 1 ? `${off.slice(0, -1).join(', ')} e ${off.at(-1)}` : off[0]
      const offNote = off.length ? ` Ha visto anche ${offList}, ma lì non ha il permesso: non ha toccato niente.` : ''
      if (on.length === 0)
        return addFeed(botId, `${seen} Nessun progetto abilitato: ha solo guardato.`, { trigger: 'a mano', outcome: 'solo guardato', ms })
      const project = on[roundRef.current % on.length]
      const draft = D.roundDrafts[roundRef.current % D.roundDrafts.length]
      roundRef.current++
      const base = { id: uid('att'), botId, project, at: Date.now(), status: 'open' as const }
      const run = { trigger: 'a mano', project, ms, attId: base.id }
      if (bot.mode === 'ask') {
        setBotAtt((as) => [{ ...base, kind: 'proposal', title: `${bot.name} propone un Lavoro`, detail: `«${draft.title}»`, draft }, ...as])
        addFeed(botId, `${seen} Su **${project}** ti propone «${draft.title}».${offNote}`, { ...run, outcome: 'proposta' })
      } else {
        const full = bot.mode === 'full'
        const jobId = launch(project, draft, bot, full)
        if (!jobId) {
          const ahead = (queueRef.current[project]?.length ?? 0) + 1
          return addFeed(botId, `${seen} Su **${project}** i posti sono pieni: «${draft.title}» aspetta in coda (${ahead}º).${offNote}`, {
            ...run,
            attId: undefined,
            outcome: 'in coda',
          })
        }
        const title = full ? `${bot.name} ha applicato un Lavoro senza chiederti` : `${bot.name} ha aperto un Lavoro`
        const detail = full ? `«${draft.title}»: già applicato, puoi solo rileggerlo.` : `«${draft.title}»: rivedilo quando è pronto.`
        setBotAtt((as) => [{ ...base, kind: 'result', title, detail, jobId }, ...as])
        const how = bot.mode === 'auto' ? ' Le richieste a basso rischio le ha approvate il controllo automatico.' : ''
        addFeed(
          botId,
          `${seen} ${full ? 'Ha applicato' : 'Ha aperto'} un Lavoro su **${project}**: «${draft.title}».${how}${offNote}`,
          { ...run, jobId, outcome: full ? 'applicato da solo' : 'Lavoro aperto' },
        )
      }
    },
    [addFeed, launch, updateBot],
  )

  // La sveglia della demo: una volta sola. Rilegge le caselle al momento del risveglio:
  // dove il Tester è spuntato propone un Lavoro, dove non lo è si limita a segnalare.
  useEffect(() => {
    const t = setTimeout(() => {
      const w = D.wakeDemo
      const bot = botsRef.current.find((b) => b.id === w.botId)
      if (!bot) return
      const name = bot.name
      const now = Date.now()
      const first = bot.triggers.times[0]
      const trigger = first ? `sveglia · ${timeLabel(first).replace(/^.* alle /, '')}` : 'sveglia della demo'
      // Un bot in pausa (o archiviato) non si sveglia: lo dice nel registro e basta.
      if (bot.paused || bot.archived)
        return addFeed(w.botId, `${bot.archived ? 'È archiviato' : 'Era in pausa'}: la sveglia non è partita.`, { trigger, outcome: 'non partito', ms: 0 })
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
          items.push({ ...base, kind: 'signal', title: `${name} ha visto qualcosa, ma non può agire`, detail, urgent: x === w.signal })
          parts.push(`su **${x.project}** ha visto qualcosa, ma lì non ha il permesso: te l'ha solo segnalato`)
        }
      }
      const ordered = [...items].reverse()
      setBotAtt((as) => [...ordered, ...as])
      const proposals = items.filter((x) => x.kind === 'proposal').length
      addFeed(w.botId, `Si è svegliato e ha controllato ${projectsRef.current.length} progetti: ${parts.join('; ')}.`, {
        trigger,
        project: `${w.proposal.project}, ${w.signal.project}`,
        outcome: proposals === 2 ? '2 proposte' : proposals === 1 ? 'proposta e segnalazione' : '2 segnalazioni',
        ms: 47_000,
        attId: items[0]?.id,
      })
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

  /* ---------- Pipeline: cancelli, domande, proposte ---------- */

  const pipeOf = useCallback(
    (project: string, id: string) => A.systemOf(project, {}, extraPipelines[project] ?? []).pipelines.find((p) => p.id === id),
    [extraPipelines],
  )

  const decideGate = useCallback(
    (project: string, pipelineId: string, nodeId: string, verdict: 'approved' | 'rejected') => {
      const p = pipeOf(project, pipelineId)
      const g = p?.nodes.find((n) => n.id === nodeId)
      if (!p || !g || g.kind !== 'gate') return
      const at = Date.now()
      const key = `${project}:${pipelineId}`
      setPipeDecisions((all) => {
        const d = all[key] ?? { gates: {}, answers: {}, log: [] }
        if (d.gates[nodeId]) return all
        const text = verdict === 'approved' ? `${g.label}: approvato da te.` : `${g.label}: respinto da te. I passi dopo restano fermi.`
        return {
          ...all,
          [key]: { ...d, gates: { ...d.gates, [nodeId]: { verdict, at } }, log: [...d.log, { id: uid('n'), at, kind: 'cancello', nodeId, text, verdict: verdict === 'approved' ? 'accettata' : 'respinta' }] },
        }
      })
    },
    [pipeOf],
  )

  const answerQuestion = useCallback(
    (project: string, pipelineId: string, qId: string, text: string) => {
      const q = pipeOf(project, pipelineId)?.questions.find((x) => x.id === qId)
      if (!q || !text.trim()) return
      const at = Date.now()
      const key = `${project}:${pipelineId}`
      setPipeDecisions((all) => {
        const d = all[key] ?? { gates: {}, answers: {}, log: [] }
        if (d.answers[qId]) return all
        const own = text.trim() !== q.default
        return {
          ...all,
          [key]: {
            ...d,
            answers: { ...d.answers, [qId]: { text: text.trim(), at } },
            log: [...d.log, { id: uid('n'), at, kind: 'richiesta', nodeId: q.blocks, verdict: 'accettata', text: `questions.md ${qId}: ${own ? `rispondi tu: «${text.trim()}»` : 'tieni il default'}. Il passo si sblocca.` }],
          },
        }
      })
    },
    [pipeOf],
  )

  const acceptPipeline = useCallback((project: string, p: A.Pipeline) => {
    setExtraPipelines((all) => {
      const mine = all[project] ?? []
      if (mine.some((x) => x.id === p.id)) return all
      return { ...all, [project]: [...mine, { ...p, proposed: true }] }
    })
  }, [])

  const ackRun = useCallback((id: string) => setRuns((rs) => (rs.some((r) => r.id === id && !r.acked) ? rs.map((r) => (r.id === id ? { ...r, acked: true } : r)) : rs)), [])

  const resolveAttention = useCallback(
    (id: string, action: 'approve' | 'discard') => {
      if (id.startsWith('run:')) return ackRun(id.slice(4))
      if (id.startsWith('gate:')) {
        const [, project, pipelineId, nodeId] = id.split(':')
        return decideGate(project, pipelineId, nodeId, action === 'approve' ? 'approved' : 'rejected')
      }
      if (id.startsWith('mem:')) {
        const [, botId, memId] = id.split(':')
        return resolveMemory(botId, memId, action)
      }
      const a = botAttRef.current.find((x) => x.id === id)
      if (!a || a.status !== 'open') return
      const bot = botsRef.current.find((b) => b.id === a.botId)
      setBotAtt((as) => as.map((x) => (x.id === id ? { ...x, status: action === 'approve' ? 'approved' : 'discarded' } : x)))

      if (a.kind === 'proposal' && a.draft) {
        // Il permesso si ricontrolla al momento del sì: un progetto spento nel frattempo non si tocca.
        if (action === 'approve' && !bot?.enabled[a.project]) {
          addFeed(a.botId, `Non ha più il permesso su **${a.project}**: la proposta «${a.draft.title}» è caduta.`)
        } else if (action === 'approve' && bot) {
          const jobId = launch(a.project, a.draft, bot)
          if (!jobId) {
            addFeed(a.botId, `Hai approvato «${a.draft.title}», ma su **${a.project}** i posti sono pieni: aspetta in coda.`)
            return
          }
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
    [addFeed, launch, setJobStatus, resolveMemory, ackRun, decideGate],
  )

  /* ---------- In esecuzione ora ---------- */

  // Un solo orologio: i giri dal vivo finiscono da soli quando è passato il loro tempo.
  useEffect(() => {
    const t = setInterval(() => {
      const now = Date.now()
      setRuns((rs) =>
        rs.some((r) => r.status === 'running' && now - r.startedAt >= r.ms)
          ? rs.map((r) => (r.status === 'running' && now - r.startedAt >= r.ms ? { ...r, status: r.outcome, endedAt: r.startedAt + r.ms } : r))
          : rs,
      )
    }, 1000)
    return () => clearInterval(t)
  }, [])

  const stopRun = useCallback((id: string) => {
    if (id.startsWith('job:')) {
      const jobId = id.slice(4)
      setJobs((js) => js.map((j) => (j.id === jobId && j.status === 'running' ? { ...j, status: 'discarded', when: 'fermato da te' } : j)))
      const j = jobsRef.current.find((x) => x.id === jobId)
      if (j?.botId) addFeed(j.botId, `Hai fermato «${j.title}» su **${j.project}**.`, { trigger: 'fermato', project: j.project, outcome: 'fermato', ms: 0, jobId })
      return
    }
    setRuns((rs) => rs.map((r) => (r.id === id && r.status === 'running' ? { ...r, status: 'stopped', endedAt: Date.now(), acked: true } : r)))
  }, [addFeed])

  const setPlugin = useCallback((project: string, pluginId: string, action: 'install' | 'update' | 'remove') => {
    const latest = A.pluginById(pluginId)?.version ?? '0.0.0'
    setInstalled((all) => {
      const mine = { ...(all[project] ?? {}) }
      if (action === 'remove') delete mine[pluginId]
      else mine[pluginId] = latest
      return { ...all, [project]: mine }
    })
  }, [])

  const setAgentRaw = useCallback((key: string, raw?: string) => {
    setAgentRawState((all) => {
      const next = { ...all }
      if (raw === undefined) delete next[key]
      else next[key] = raw
      return next
    })
  }, [])

  const attentions = useMemo(() => {
    const out: Attention[] = []
    const alive = new Set(bots.map((b) => b.id))
    for (const a of botAtt) {
      if (a.status !== 'open' || !alive.has(a.botId)) continue
      out.push({
        id: a.id,
        kind: a.kind,
        title: a.title,
        detail: a.detail,
        project: a.project,
        botId: a.botId,
        at: a.at,
        urgent: a.urgent,
        target: a.kind === 'result' && a.jobId ? { kind: 'job', jobId: a.jobId } : { kind: 'file', project: D.botKey(a.botId), path: logPath(a.at) },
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
    // Una voce di memoria proposta aspetta il tuo sì: anche questa è un'Attenzione.
    for (const b of bots)
      for (const m of b.memory)
        if (m.status === 'pending')
          out.push({
            id: `mem:${b.id}:${m.id}`,
            kind: 'memory',
            title: `${b.name} vuole ricordare una cosa`,
            detail: `«${m.text}»`,
            botId: b.id,
            at: m.at,
            target: { kind: 'file', project: D.botKey(b.id), path: 'MEMORY.md' },
          })
    // Una pipeline (o un agente) fallita mentre guardavi: un segnale, finché non dici «Ricevuto» o la apri.
    for (const r of runs)
      if (r.status === 'failed' && !r.acked)
        out.push({
          id: `run:${r.id}`,
          kind: 'signal',
          title: `${r.title}: fallita`,
          detail: `si è fermata${r.failStep !== undefined ? ` al passo ${r.failStep + 1}` : ''}. Apri il giro per vedere dove.`,
          project: r.project,
          at: r.endedAt,
          target:
            r.target.type === 'pipeline'
              ? { kind: 'agents', project: r.project, page: { type: 'pipeline', id: r.target.pipelineId, run: r.id } }
              : r.target.type === 'agent'
                ? { kind: 'agents', project: r.project, page: { type: 'agent', id: r.target.agentId } }
                : { kind: 'agents', project: r.project },
        })
    // Un cancello che aspetta te, in un giro in corso: decidi da qui o dalla lavagna.
    for (const r of runs) {
      if (r.status !== 'running' || r.target.type !== 'pipeline') continue
      const pid = r.target.pipelineId
      const p = A.systemOf(r.project).pipelines.find((x) => x.id === pid)
      if (!p?.current || p.current.runId !== r.id) continue
      const { nodes } = A.deriveRun(p, pipeDecisions[`${r.project}:${pid}`])
      for (const n of p.nodes)
        if (n.kind === 'gate' && nodes[n.id]?.state === 'gate')
          out.push({
            id: `gate:${r.project}:${pid}:${n.id}`,
            kind: 'gate',
            title: `Un cancello aspetta te: ${n.label}`,
            detail: `${p.name} · ${n.schema} · ${n.rule}`,
            project: r.project,
            at: nodes[n.id].at,
            target: { kind: 'agents', project: r.project, page: { type: 'pipeline', id: pid, run: r.id, node: n.id } },
          })
    }
    const rev = messages['bot:revisore-c1'] ?? []
    if (alive.has('revisore') && rev.at(-1)?.role === 'assistant' && rev.length === 1)
      out.push({
        id: 'a2',
        kind: 'bot',
        title: 'Il Revisore aspetta una risposta',
        detail: '«Teniamo l\'ordine alfabetico o per peso?»',
        botId: 'revisore',
        project: 'gittana',
        target: { kind: 'chat', chatId: 'bot:revisore-c1' },
      })
    return out.sort((a, b) => (b.at ?? 0) - (a.at ?? 0))
  }, [botAtt, bots, jobs, messages, runs, pipeDecisions])

  const loudCount = useMemo(() => attentions.filter((a) => loudness(a, bots) === 'loud').length, [attentions, bots])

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
      loudCount,
      limits,
      queue,
      setLimit,
      unqueue,
      openBot,
      togglePin,
      dismissIdle,
      snapshotSoul,
      restoreSoul,
      fresh,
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
      themeVariant,
      setThemeVariant,
      themeOf,
      setThemeOf,
      prefersDark,
      newNoteFromTemplate,
      freshNote,
      appendMessage,
      newChat,
      touchChat,
      updateNote,
      setJobStatus,
      updateBot,
      toggleBotProject,
      runBot,
      resolveAttention,
      newBotOpen,
      openNewBot,
      createBot,
      duplicateBot,
      setPaused,
      setArchived,
      deleteBot,
      simulateMemory,
      resolveMemory,
      applySoulRule,
      setCard,
      runs,
      stopRun,
      ackRun,
      installed,
      setPlugin,
      agentRaw,
      setAgentRaw,
      pipeDecisions,
      decideGate,
      answerQuestion,
      extraPipelines,
      acceptPipeline,
    }),
    [
      chats, notes, jobs, bots, messages, view, expanded, terminalMode, theme, attentions, loudCount, limits, queue, setLimit,
      unqueue, openBot, togglePin, dismissIdle, snapshotSoul, restoreSoul, fresh, recentFiles,
      projects, layout, side2Open, toggleSide2, addProject, go, toggleProject, openProject, setTerminalMode, appendMessage, newChat, touchChat,
      updateNote, setJobStatus, updateBot, toggleBotProject, runBot, resolveAttention, newBotOpen, openNewBot, createBot,
      duplicateBot, setPaused, setArchived, deleteBot, simulateMemory, resolveMemory, applySoulRule, setCard,
      runs, stopRun, ackRun, installed, setPlugin, agentRaw, setAgentRaw, pipeDecisions, decideGate, answerQuestion, extraPipelines, acceptPipeline,
      themeVariant, themeOf, setThemeOf, prefersDark, newNoteFromTemplate, freshNote,
    ],
  )

  return <Ctx.Provider value={value}>{children}</Ctx.Provider>
}

export type Selection = { kind: 'attention' } | { kind: 'bots' } | { kind: 'running' } | { kind: 'project'; id: string } | { kind: 'bot'; id: string }

/** Cosa è scelto nella barra stretta: si deduce dalla vista, così non c'è uno stato in più da tenere allineato. */
export function useSelection(): Selection {
  const s = useStore()
  if (s.view.kind === 'attention') return { kind: 'attention' }
  if (s.view.kind === 'bots') return { kind: 'bots' }
  if (s.view.kind === 'running') return { kind: 'running' }
  const p = projectOf(s.view, s.chats, s.jobs)
  const bot = D.botIdOf(p)
  if (bot) return { kind: 'bot', id: bot }
  return p ? { kind: 'project', id: p } : { kind: 'attention' }
}


/**
 * I bot della barra 1: non tutti e 50. Solo i fissati, quelli al lavoro adesso, quelli che ti cercano
 * (Attenzioni che disturbano davvero) e quello che hai aperto.
 */
export function useRailBots() {
  const s = useStore()
  const sel = useSelection()
  return useMemo(() => {
    const busy = activeBotIds(s.jobs)
    // Anche un giro dal vivo avviato da un bot (un agente, una pipeline) lo mette «al lavoro».
    for (const r of s.runs) if (r.status === 'running' && r.by.type === 'bot') busy.add(r.by.botId)
    const calling = new Set(s.attentions.filter((a) => a.botId && loudness(a, s.bots) === 'loud').map((a) => a.botId!))
    const here = sel.kind === 'bot' ? sel.id : undefined
    const rank = (b: D.Bot) => (b.pinned ? 0 : busy.has(b.id) ? 1 : calling.has(b.id) ? 2 : 3)
    const list = s.bots.filter((b) => b.id === here || (!b.archived && (b.pinned || busy.has(b.id) || calling.has(b.id))))
    return { list: list.sort((a, b) => rank(a) - rank(b)), busy, calling }
  }, [s.bots, s.jobs, s.runs, s.attentions, sel])
}

export function useStore() {
  const s = useContext(Ctx)
  if (!s) throw new Error('StoreProvider mancante')
  return s
}
