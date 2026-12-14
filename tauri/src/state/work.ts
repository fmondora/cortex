// Terminals, agents and Sessions state (T2). The processes live in Rust: here are the lists, the tab
// chosen in the pane (Chat · Terminal, or an open Session), Session logs and diffs.

import { create } from 'zustand'
import { FULL_MAIN_FOLDER_CONFLICT, L, MAIN_FOLDER_WRITE_CONFLICT } from '../ui/labels'
import { useChats } from './chats'
import type { IpcClient, OnSessionLog } from '../ipc/client'
import type {
  AgentInfo,
  AgentKind,
  BrainChoice,
  ChatMode,
  ChatWorkspace,
  CortexError,
  McpChoice,
  FolderCheck,
  PausedNotice,
  SessionDiff,
  SessionLogEvent,
  SessionsLoad,
  SessionView,
  TerminalActivityKind,
  TerminalBrains,
  TerminalInfo,
  TerminalProgram,
  TerminalSettings,
} from '../ipc/types'

/** `settings` only for bots (bot Settings); `agents`: the map of the agentic system (T6). */
export type Pane = 'chat' | 'terminal' | 'session' | 'files' | 'settings' | 'agents'

/** A terminal to open as soon as the view knows its grid. `chatId` (T10a): «Continue in terminal» of
 *  that chat. */
export type PendingOpen = { program: TerminalProgram; workspace: ChatWorkspace; force: boolean; chatId?: string; choice?: BrainChoice }

/** An agent in a folder already being written: confirmation needed. `check` (T10a): repository and
 *  modified files, to offer a new Session first. */
export type OpenConflict = {
  program: TerminalProgram
  workspace: ChatWorkspace
  message: string
  chatId?: string
  check?: FolderCheck | null
  choice?: BrainChoice
  /** T36: not a busy folder but the main-folder confirmation (Full: once for the area; Edit: this tab). */
  mainFolder?: 'full' | 'edit'
}

/** T36: Rust's main-folder refusals of a brain choice (nothing was created). */
export const mainFolderConflict = (e: CortexError | undefined): 'full' | 'edit' | null =>
  e?.kind !== 'conflict' ? null : e.message === FULL_MAIN_FOLDER_CONFLICT ? 'full' : e.message === MAIN_FOLDER_WRITE_CONFLICT ? 'edit' : null

/** T10a: the state of a stopped terminal, if paused. */
export function pausedLabel(t: TerminalInfo): string | null {
  const live = t.status.kind === 'running' || t.status.kind === 'waiting'
  if (live) return null
  if (t.terminal.stopReason === 'idle') return L.pausedIdle
  if (t.terminal.stopReason === 'limit') return L.pausedLimit
  // T11: it was alive when Cortex closed; it does not restart by itself.
  if (t.terminal.stopReason === 'restart') return L.pausedRestart
  // T29a: the resume fallback failed too: the tab says why («Reopen» tries the latest again).
  if (t.terminal.stopReason === 'resumeFailed') return L.resumeFailed
  return null
}

/** T10a: a terminal's status label (paused, or Rust's one). */
export const terminalLabel = (t: TerminalInfo) => pausedLabel(t) ?? t.label

/** T24a: the permission mode of a Claude terminal (`null` for the Shell and the other agents). */
export const terminalMode = (t: TerminalInfo): ChatMode | null => (t.terminal.program === 'claude' ? (t.terminal.permissionMode ?? null) : null)

/** T10a: the short notice of a pause. */
export const pausedText = (n: PausedNotice) => `Paused “${n.title}” (idle for ${n.idleMinutes} min)`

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
  /** T36: the picker's brains per area (`undefined`: not loaded yet). */
  brains: Record<string, TerminalBrains | undefined>
  loadBrains(projectId: string, detect?: boolean): Promise<void>
  /** Last activity event per terminal (bell, silence, exit). */
  activity: Record<string, TerminalActivityKind>
  /** T10a: the last terminal paused, per project (short notice with Reopen). */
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
  /** Asks for a new terminal: the view opens it, with the real grid. */
  newTerminal(projectId: string, program: TerminalProgram, workspace?: ChatWorkspace, force?: boolean, chatId?: string, choice?: BrainChoice): void
  /** T10a: «Continue in terminal» of a chat (the view opens the bound terminal). */
  continueInTerminal(projectId: string, chatId: string, workspace: ChatWorkspace, force?: boolean): void
  /** T10a: «Back to chat»: closes the bound terminal and reopens the chat. */
  returnToChat(projectId: string, chatId: string): Promise<void>
  /** T10a: «Open in a new Session» from the busy-folder confirmation. */
  openInNewSession(projectId: string): Promise<void>
  /** T10a: an agent was paused. */
  agentPaused(n: PausedNotice): void
  dismissPaused(projectId: string): void
  pendingDone(projectId: string, info: TerminalInfo | null, error?: CortexError): void
  dismissConflict(projectId: string): void
  selectTerminal(projectId: string, id: string): void
  closeTerminal(projectId: string, id: string): Promise<void>
  setActivity(id: string, kind: TerminalActivityKind): void
  openSession(projectId: string, id: string): void
  startSession(projectId: string, prompt: string, agent: AgentKind, title: string | null, mcp?: McpChoice[]): Promise<string | null>
  loadDiff(sessionId: string): Promise<void>
  approve(projectId: string, sessionId: string): Promise<boolean>
  discard(projectId: string, sessionId: string): Promise<boolean>
  stop(sessionId: string): Promise<void>
  appendLog(sessionId: string, text: string): void
}

const msgOf = (e: unknown) => (e as CortexError)?.message ?? String(e)

/** The title of a Session born from a terminal: the program's name. */
const PROGRAM_TITLE: Record<TerminalProgram, string> = { shell: 'Shell', claude: 'Claude Code', codex: 'Codex', grok: 'Grok', qwen: 'Qwen Code', gemini: 'Gemini' }

function trimLog(text: string) {
  return text.length > LOG_LIMIT ? text.slice(text.length - LOG_LIMIT) : text
}

export const useWork = create<WorkState>()((set, get) => {
  /** End of the agent: the updated Session and the diff. */
  const finished = (projectId: string, e: SessionLogEvent) => {
    if (e.kind !== 'finished') return
    upsertSession(projectId, e.session)
    void get().loadDiff(e.session.session.id)
  }

  /** Last attach to the log per Session: earlier Channels no longer write to the log. */
  const attachToken: Record<string, number> = {}
  /** Terminal list requests per project: a superseded answer is dropped. */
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
    brains: {},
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
        /* the defaults stay */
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

    async loadBrains(projectId, detect = false) {
      const api = get().api
      if (!api) return
      try {
        // «Detect again»: the agents' detection first (forced), then the brains Rust derives from it.
        if (detect) await get().loadAgents(true, true)
        const b = await api.terminalBrains(projectId)
        set({ brains: { ...get().brains, [projectId]: b } })
      } catch (e) {
        setError(`terminals:${projectId}`, msgOf(e))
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
        // The list comes newest first: with no choice, the last created opens.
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

    newTerminal(projectId, program, workspace = {}, force = false, chatId, choice) {
      set({
        pending: { ...get().pending, [projectId]: { program, workspace, force, ...(chatId ? { chatId } : {}), ...(choice ? { choice } : {}) } },
        conflict: { ...get().conflict, [projectId]: null },
        pane: { ...get().pane, [projectId]: 'terminal' },
      })
      setError(`terminals:${projectId}`, null)
    },

    continueInTerminal(projectId, chatId, workspace, force = false) {
      // Already open in a live terminal: go there.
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
          // The chat moves to the Session (or a copy with the summary is born): the terminal follows.
          const summary = await api.chatToNewSession(projectId, c.chatId)
          get().continueInTerminal(projectId, summary.id, summary.workspace)
          return
        }
        const v = await api.createWorkspaceSession(projectId, PROGRAM_TITLE[c.program])
        upsertSession(projectId, v)
        get().newTerminal(projectId, c.program, { sessionID: v.session.id, path: v.session.worktreePath, title: v.session.title }, false, undefined, c.choice)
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
        // A list requested before the opening does not know it: drop it and ask again.
        terminalsSeq[projectId] = (terminalsSeq[projectId] ?? 0) + 1
        queueMicrotask(() => void get().loadTerminals(projectId))
      } else if (pending && !pending.chatId && mainFolderConflict(error)) {
        // T36: the main-folder confirmation of the choice (Full: once for the area), not a busy folder.
        const c: OpenConflict = { program: pending.program, workspace: pending.workspace, message: error!.message, choice: pending.choice, mainFolder: mainFolderConflict(error)!, check: null }
        patch.conflict = { ...get().conflict, [projectId]: c }
      } else if (error?.kind === 'conflict' && pending && !pending.force) {
        patch.conflict = { ...get().conflict, [projectId]: { program: pending.program, workspace: pending.workspace, message: error.message, chatId: pending.chatId, check: null, choice: pending.choice } }
        // Repository and modified files: to offer (or not) the new Session.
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
        // Cap reached and all working: the list with Stop next to each one (from «Running»).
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
      // Log tail so far and, if the agent is working, the rest on the Channel. The backend delivers
      // exactly (everything before the attach is in the text, the rest on the Channel); here events
      // that arrived before the answer are appended to the text, those of old Channels are not.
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

    async startSession(projectId, prompt, agent, title, mcp) {
      const api = get().api
      if (!api) return null
      try {
        setError(`new-session:${projectId}`, null)
        // The start Channel is only for the end (if it arrives before the attach): the log comes
        // from `openSession`, which attaches and receives everything written so far.
        const onLog = (e: Parameters<OnSessionLog>[0]) => finished(projectId, e)
        const v = mcp ? await api.startSession(projectId, prompt, agent, title, onLog, mcp) : await api.startSession(projectId, prompt, agent, title, onLog)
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
