// Stato di terminali, agenti e Sessioni (T2). I processi vivono in Rust: qui ci sono gli elenchi,
// la scheda scelta nel riquadro (Chat · Terminale, o una Sessione aperta), log e diff delle Sessioni.

import { create } from 'zustand'
import { L } from '../ui/labels'
import { useChats } from './chats'
import type { IpcClient } from '../ipc/client'
import type {
  AgentInfo,
  AgentKind,
  ChatWorkspace,
  CortexError,
  FolderCheck,
  PausedNotice,
  SessionDiff,
  SessionLogEvent,
  SessionsLoad,
  SessionView,
  TerminalActivityKind,
  TerminalInfo,
  TerminalProgram,
  TerminalSettings,
} from '../ipc/types'

/** `settings` solo per i bot (Impostazioni bot); `agents`: la mappa del sistema agentico (T6). */
export type Pane = 'chat' | 'terminal' | 'session' | 'files' | 'settings' | 'agents'

/** Un terminale da aprire appena la vista conosce la sua griglia. `chatId` (T10a): «Continua nel
 *  terminale» di quella chat. */
export type PendingOpen = { program: TerminalProgram; workspace: ChatWorkspace; force: boolean; chatId?: string }

/** Un agente in una cartella già in scrittura: serve una conferma. `check` (T10a): repository e file
 *  modificati, per proporre prima una nuova Sessione. */
export type OpenConflict = { program: TerminalProgram; workspace: ChatWorkspace; message: string; chatId?: string; check?: FolderCheck | null }

/** T10a: com'è un terminale fermo, se è in pausa. */
export function pausedLabel(t: TerminalInfo): string | null {
  const live = t.status.kind === 'running' || t.status.kind === 'waiting'
  if (live) return null
  if (t.terminal.stopReason === 'idle') return L.pausedIdle
  if (t.terminal.stopReason === 'limit') return L.pausedLimit
  // T11: era vivo quando Cortex si è chiuso; non riparte da solo.
  if (t.terminal.stopReason === 'restart') return L.pausedRestart
  return null
}

/** T10a: l'etichetta di stato di un terminale (in pausa, o quella di Rust). */
export const terminalLabel = (t: TerminalInfo) => pausedLabel(t) ?? t.label

/** T10a: l'avviso breve di una pausa. */
export const pausedText = (n: PausedNotice) => `Messo in pausa «${n.title}» (fermo da ${n.idleMinutes} min)`

export const LOG_LIMIT = 256 * 1024

export const DEFAULT_TERMINAL_SETTINGS: TerminalSettings = { fontName: 'SF Mono', fontSize: 13, scrollback: 10_000, optionAsMeta: false, shellPath: '', defaultProgram: 'shell' }

export type WorkState = {
  api: IpcClient | null
  agents: AgentInfo[] | null
  detecting: boolean
  terminalSettings: TerminalSettings
  terminals: Record<string, TerminalInfo[]>
  terminalWarnings: Record<string, string | null>
  sessions: Record<string, SessionsLoad>
  pane: Record<string, Pane>
  currentTerminal: Record<string, string | null>
  currentSession: Record<string, string | null>
  pending: Record<string, PendingOpen | null>
  conflict: Record<string, OpenConflict | null>
  /** Ultimo evento d'attività per terminale (campanella, silenzio, uscita). */
  activity: Record<string, TerminalActivityKind>
  /** T10a: l'ultimo terminale messo in pausa, per progetto (avviso breve con Riapri). */
  paused: Record<string, PausedNotice | null>
  logs: Record<string, string>
  diffs: Record<string, SessionDiff>
  errors: Record<string, string | null>
  busy: Record<string, boolean>

  setApi(api: IpcClient): void
  loadAgents(detect?: boolean, force?: boolean): Promise<void>
  loadTerminalSettings(): Promise<void>
  saveTerminalSettings(s: TerminalSettings): Promise<void>
  loadTerminals(projectId: string): Promise<void>
  loadSessions(projectId: string): Promise<void>
  setPane(projectId: string, pane: Pane): void
  /** Chiede un terminale nuovo: lo apre la vista, con la griglia vera. */
  newTerminal(projectId: string, program: TerminalProgram, workspace?: ChatWorkspace, force?: boolean, chatId?: string): void
  /** T10a: «Continua nel terminale» di una chat (la vista apre il terminale legato). */
  continueInTerminal(projectId: string, chatId: string, workspace: ChatWorkspace, force?: boolean): void
  /** T10a: «Torna alla chat»: chiude il terminale legato e riapre la chat. */
  returnToChat(projectId: string, chatId: string): Promise<void>
  /** T10a: «Apri in una nuova sessione» dalla conferma della cartella occupata. */
  openInNewSession(projectId: string): Promise<void>
  /** T10a: un agente è andato in pausa. */
  agentPaused(n: PausedNotice): void
  dismissPaused(projectId: string): void
  pendingDone(projectId: string, info: TerminalInfo | null, error?: CortexError): void
  dismissConflict(projectId: string): void
  selectTerminal(projectId: string, id: string): void
  closeTerminal(projectId: string, id: string): Promise<void>
  setActivity(id: string, kind: TerminalActivityKind): void
  openSession(projectId: string, id: string): void
  startSession(projectId: string, prompt: string, agent: AgentKind, title: string | null): Promise<string | null>
  loadDiff(sessionId: string): Promise<void>
  approve(projectId: string, sessionId: string): Promise<boolean>
  discard(projectId: string, sessionId: string): Promise<boolean>
  stop(sessionId: string): Promise<void>
  appendLog(sessionId: string, text: string): void
}

const msgOf = (e: unknown) => (e as CortexError)?.message ?? String(e)

/** Il titolo della Sessione nata da un terminale: il nome del programma. */
const PROGRAM_TITLE: Record<TerminalProgram, string> = { shell: 'Shell', claude: 'Claude Code', codex: 'Codex', grok: 'Grok', qwen: 'Qwen Code', gemini: 'Gemini' }

function trimLog(text: string) {
  return text.length > LOG_LIMIT ? text.slice(text.length - LOG_LIMIT) : text
}

export const useWork = create<WorkState>()((set, get) => {
  /** Fine dell'agente: la Sessione aggiornata e il diff. */
  const finished = (projectId: string, e: SessionLogEvent) => {
    if (e.kind !== 'finished') return
    upsertSession(projectId, e.session)
    void get().loadDiff(e.session.session.id)
  }

  /** Ultimo aggancio al log per Sessione: i Channel precedenti non scrivono più nel log. */
  const attachToken: Record<string, number> = {}
  /** Richieste di elenco dei terminali per progetto: una risposta superata si scarta. */
  const terminalsSeq: Record<string, number> = {}

  const upsertSession = (projectId: string, v: SessionView) => {
    const cur = get().sessions[projectId] ?? { sessions: [], repository: true, warning: null }
    const others = cur.sessions.filter((s) => s.session.id !== v.session.id)
    set({ sessions: { ...get().sessions, [projectId]: { ...cur, sessions: [v, ...others].sort((a, b) => b.session.createdAt.localeCompare(a.session.createdAt)) } } })
  }

  const setError = (key: string, message: string | null) => set({ errors: { ...get().errors, [key]: message } })

  return {
    api: null,
    agents: null,
    detecting: false,
    terminalSettings: DEFAULT_TERMINAL_SETTINGS,
    terminals: {},
    terminalWarnings: {},
    sessions: {},
    pane: {},
    currentTerminal: {},
    currentSession: {},
    pending: {},
    conflict: {},
    activity: {},
    paused: {},
    logs: {},
    diffs: {},
    errors: {},
    busy: {},

    setApi(api) {
      if (get().api === api) return
      set({ api })
      void get().loadTerminalSettings()
    },

    async loadAgents(detect = false, force = false) {
      const api = get().api
      if (!api) return
      try {
        if (!detect) {
          set({ agents: await api.listAgents() })
          return
        }
        set({ detecting: true })
        set({ agents: await api.detectAgents(force), detecting: false })
      } catch (e) {
        set({ detecting: false })
        setError('agents', msgOf(e))
      }
    },

    async loadTerminalSettings() {
      const api = get().api
      if (!api) return
      try {
        set({ terminalSettings: await api.terminalSettings() })
      } catch {
        /* restano i predefiniti */
      }
    },

    async saveTerminalSettings(s) {
      const api = get().api
      set({ terminalSettings: s })
      if (!api) return
      try {
        set({ terminalSettings: await api.setTerminalSettings(s) })
      } catch (e) {
        setError('terminal-settings', msgOf(e))
      }
    },

    async loadTerminals(projectId) {
      const api = get().api
      if (!api) return
      const seq = (terminalsSeq[projectId] = (terminalsSeq[projectId] ?? 0) + 1)
      try {
        const r = await api.listTerminals(projectId)
        if (terminalsSeq[projectId] !== seq) return
        const current = get().currentTerminal[projectId]
        const keep = current && r.terminals.some((t) => t.terminal.id === current)
        // L'elenco arriva dal più recente: senza scelta, si apre l'ultimo creato.
        set({
          terminals: { ...get().terminals, [projectId]: r.terminals },
          terminalWarnings: { ...get().terminalWarnings, [projectId]: r.warning },
          currentTerminal: { ...get().currentTerminal, [projectId]: keep ? current : (r.terminals[0]?.terminal.id ?? null) },
        })
      } catch (e) {
        setError(`terminals:${projectId}`, msgOf(e))
      }
    },

    async loadSessions(projectId) {
      const api = get().api
      if (!api) return
      try {
        const r = await api.listSessions(projectId)
        set({ sessions: { ...get().sessions, [projectId]: r } })
      } catch (e) {
        setError(`sessions:${projectId}`, msgOf(e))
      }
    },

    setPane(projectId, pane) {
      set({ pane: { ...get().pane, [projectId]: pane } })
    },

    newTerminal(projectId, program, workspace = {}, force = false, chatId) {
      set({
        pending: { ...get().pending, [projectId]: { program, workspace, force, ...(chatId ? { chatId } : {}) } },
        conflict: { ...get().conflict, [projectId]: null },
        pane: { ...get().pane, [projectId]: 'terminal' },
      })
      setError(`terminals:${projectId}`, null)
    },

    continueInTerminal(projectId, chatId, workspace, force = false) {
      // Già aperta in un terminale vivo: si va lì.
      const live = (get().terminals[projectId] ?? []).find((t) => t.terminal.chatID === chatId && (t.status.kind === 'running' || t.status.kind === 'waiting'))
      if (live) return get().selectTerminal(projectId, live.terminal.id)
      get().newTerminal(projectId, 'claude', workspace, force, chatId)
    },

    async returnToChat(projectId, chatId) {
      const api = get().api
      if (!api) return
      try {
        await api.returnToChat(chatId)
      } catch (e) {
        setError(`terminals:${projectId}`, msgOf(e))
        return
      }
      const chats = useChats.getState()
      await chats.loadIndex(projectId)
      await chats.openChat(projectId, chatId)
      get().setPane(projectId, 'chat')
      void get().loadTerminals(projectId)
    },

    async openInNewSession(projectId) {
      const api = get().api
      const c = get().conflict[projectId]
      if (!api || !c) return
      set({ conflict: { ...get().conflict, [projectId]: null } })
      try {
        if (c.chatId) {
          // La chat passa alla Sessione (o ne nasce una copia col riassunto): il terminale segue.
          const summary = await api.chatToNewSession(projectId, c.chatId)
          get().continueInTerminal(projectId, summary.id, summary.workspace)
          return
        }
        const v = await api.createWorkspaceSession(projectId, PROGRAM_TITLE[c.program])
        upsertSession(projectId, v)
        get().newTerminal(projectId, c.program, { sessionID: v.session.id, path: v.session.worktreePath, title: v.session.title })
      } catch (e) {
        setError(`terminals:${projectId}`, msgOf(e))
      }
    },

    agentPaused(n) {
      set({ paused: { ...get().paused, [n.projectId]: n } })
      void get().loadTerminals(n.projectId)
    },

    dismissPaused(projectId) {
      set({ paused: { ...get().paused, [projectId]: null } })
    },

    pendingDone(projectId, info, error) {
      const pending = get().pending[projectId]
      const patch: Partial<WorkState> = { pending: { ...get().pending, [projectId]: null } }
      if (info) {
        const list = (get().terminals[projectId] ?? []).filter((t) => t.terminal.id !== info.terminal.id)
        patch.terminals = { ...get().terminals, [projectId]: [info, ...list] }
        patch.currentTerminal = { ...get().currentTerminal, [projectId]: info.terminal.id }
        // Un elenco chiesto prima dell'apertura non lo conosce: si scarta e si richiede.
        terminalsSeq[projectId] = (terminalsSeq[projectId] ?? 0) + 1
        queueMicrotask(() => void get().loadTerminals(projectId))
      } else if (error?.kind === 'conflict' && pending && !pending.force) {
        patch.conflict = { ...get().conflict, [projectId]: { program: pending.program, workspace: pending.workspace, message: error.message, chatId: pending.chatId, check: null } }
        // Repository e file modificati: per proporre (o no) la nuova Sessione.
        void get()
          .api?.folderCheck(projectId, pending.workspace)
          .then(
            (check) => {
              const c = get().conflict[projectId]
              if (c && c.message === error.message) set({ conflict: { ...get().conflict, [projectId]: { ...c, check } } })
            },
            () => undefined,
          )
      } else if (error?.kind === 'agentLimit') {
        // Tetto raggiunto e tutti al lavoro: l'elenco con Ferma accanto a ciascuno (da «In corso»).
        patch.errors = { ...get().errors, [`agentLimit:${projectId}`]: error.message }
      } else if (error) {
        patch.errors = { ...get().errors, [`terminals:${projectId}`]: error.message }
      }
      set(patch)
    },

    dismissConflict(projectId) {
      set({ conflict: { ...get().conflict, [projectId]: null } })
    },

    selectTerminal(projectId, id) {
      set({ currentTerminal: { ...get().currentTerminal, [projectId]: id }, pane: { ...get().pane, [projectId]: 'terminal' } })
    },

    async closeTerminal(projectId, id) {
      const api = get().api
      if (!api) return
      try {
        await api.closeTerminal(id)
        if (get().currentTerminal[projectId] === id) {
          const rest = (get().terminals[projectId] ?? []).filter((t) => t.terminal.id !== id)
          set({ currentTerminal: { ...get().currentTerminal, [projectId]: rest[0]?.terminal.id ?? null } })
        }
      } catch (e) {
        setError(`terminals:${projectId}`, msgOf(e))
      }
    },

    setActivity(id, kind) {
      set({ activity: { ...get().activity, [id]: kind } })
    },

    openSession(projectId, id) {
      const api = get().api
      set({ currentSession: { ...get().currentSession, [projectId]: id }, pane: { ...get().pane, [projectId]: 'session' } })
      if (!api) return
      // Coda del log finora e, se l'agente lavora, il seguito sul Channel. Il backend consegna in
      // modo esatto (tutto ciò che precede l'aggancio sta nel testo, il resto sul Channel); qui gli
      // eventi arrivati prima della risposta si accodano al testo, quelli dei Channel vecchi no.
      const token = (attachToken[id] = (attachToken[id] ?? 0) + 1)
      let queue: string[] | null = []
      const onLog = (e: SessionLogEvent) => {
        if (e.kind === 'finished') return finished(projectId, e)
        if (attachToken[id] !== token) return
        if (queue) queue.push(e.text)
        else get().appendLog(id, e.text)
      }
      api.attachSessionLog(id, onLog).then(
        (text) => {
          if (attachToken[id] !== token) return
          set({ logs: { ...get().logs, [id]: trimLog(text + (queue ?? []).join('')) } })
          queue = null
        },
        (e) => setError(id, msgOf(e)),
      )
      void get().loadDiff(id)
    },

    async startSession(projectId, prompt, agent, title) {
      const api = get().api
      if (!api) return null
      try {
        setError(`new-session:${projectId}`, null)
        // Il Channel dell'avvio serve solo per la fine (se arriva prima dell'aggancio): il log lo
        // dà `openSession`, che si aggancia e riceve tutto quello scritto finora.
        const v = await api.startSession(projectId, prompt, agent, title, (e) => finished(projectId, e))
        const id = v.session.id
        upsertSession(projectId, v)
        set({ logs: { ...get().logs, [id]: get().logs[id] ?? '' } })
        get().openSession(projectId, id)
        return id
      } catch (e) {
        setError(`new-session:${projectId}`, msgOf(e))
        return null
      }
    },

    async loadDiff(sessionId) {
      const api = get().api
      if (!api) return
      try {
        set({ diffs: { ...get().diffs, [sessionId]: await api.sessionDiff(sessionId) } })
      } catch (e) {
        setError(sessionId, msgOf(e))
      }
    },

    async approve(projectId, sessionId) {
      const api = get().api
      if (!api) return false
      set({ busy: { ...get().busy, [sessionId]: true } })
      try {
        const r = await api.approveSession(sessionId)
        upsertSession(projectId, r.session)
        setError(sessionId, r.warning)
        return true
      } catch (e) {
        setError(sessionId, msgOf(e))
        return false
      } finally {
        set({ busy: { ...get().busy, [sessionId]: false } })
      }
    },

    async discard(projectId, sessionId) {
      const api = get().api
      if (!api) return false
      set({ busy: { ...get().busy, [sessionId]: true } })
      try {
        await api.discardSession(sessionId)
        const cur = get().sessions[projectId]
        if (cur) set({ sessions: { ...get().sessions, [projectId]: { ...cur, sessions: cur.sessions.filter((s) => s.session.id !== sessionId) } } })
        set({ currentSession: { ...get().currentSession, [projectId]: null }, pane: { ...get().pane, [projectId]: 'chat' } })
        setError(sessionId, null)
        return true
      } catch (e) {
        setError(sessionId, msgOf(e))
        return false
      } finally {
        set({ busy: { ...get().busy, [sessionId]: false } })
      }
    },

    async stop(sessionId) {
      await get().api?.stopSession(sessionId)
    },

    appendLog(sessionId, text) {
      set({ logs: { ...get().logs, [sessionId]: trimLog((get().logs[sessionId] ?? '') + text) } })
    },
  }
})
