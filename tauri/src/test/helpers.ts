// Dati finti solo per i test: nessun dato finto vive nel codice dell'app.
import { vi } from 'vitest'
import type { IpcClient, OnChatEvent, OnSessionLog } from '../ipc/client'
import type { AgentInfo, BootInfo, ChatSummary, Conversation, Message, Project, SessionDiff, SessionView, TerminalInfo, TerminalSettings } from '../ipc/types'
import { useChats } from '../state/chats'
import { DEFAULT_SETTINGS, useApp } from '../state/store'
import { DEFAULT_TERMINAL_SETTINGS, useWork } from '../state/work'

const initial = useApp.getState()
const initialChats = useChats.getState()
const initialWork = useWork.getState()

export function resetStore() {
  useApp.setState({ ...initial, settings: DEFAULT_SETTINGS, selection: { kind: 'none' }, sessionOnly: false, settingsOpen: false, boot: null, api: null, prefersDark: false, projectError: null })
  useChats.setState({ ...initialChats, api: null, indexes: {}, convs: {}, current: {}, turns: {}, errors: {}, drafts: {}, locks: {}, lockVersion: 0 })
  useWork.setState({
    ...initialWork,
    api: null,
    agents: null,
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
    logs: {},
    diffs: {},
    errors: {},
    busy: {},
  })
}

/** Una Sessione finta (forma di `SessionView`). */
export function sessionView(id: string, projectID: string, extra: Partial<SessionView['session']> = {}, view: Partial<SessionView> = {}): SessionView {
  return {
    session: {
      id,
      projectID,
      title: `Sessione ${id}`,
      slug: `sessione-${id.toLowerCase()}`,
      branch: `cortex/sessione-${id.toLowerCase()}`,
      baseBranch: 'main',
      repositoryPath: '/tmp/cortex-test/alfa',
      worktreePath: `/tmp/cortex-test/.cortex-worktrees/alfa/sessione-${id.toLowerCase()}`,
      createdAt: '2026-12-05T10:00:00Z',
      status: 'waiting',
      agent: { provider: 'custom', providerName: 'Agente finto', prompt: 'crea la pagina', logPath: '/tmp/l.log', turns: [{ prompt: 'crea la pagina', isFollowUp: false, exitCode: 0 }], exitCode: 0 },
      ...extra,
    },
    agentRunning: false,
    busy: false,
    missingWorktree: false,
    failureLines: [],
    diffText: '1 file · +2 −0',
    ...view,
  }
}

export const DIFF: SessionDiff = {
  files: [
    {
      path: 'pagina.md',
      change: 'added',
      added: 2,
      removed: 0,
      binary: false,
      truncated: false,
      hunks: [{ header: '@@ -0,0 +1,2 @@', oldStart: 0, newStart: 1, lines: [{ kind: 'add', text: 'ciao' }, { kind: 'add', text: 'mondo' }] }],
    },
  ],
  added: 2,
  removed: 0,
  text: '1 file · +2 −0',
}

export const AGENTS: AgentInfo[] = [
  { kind: 'claude', name: 'Claude Code', executable: 'claude', canContinue: true, dangerous: [], detection: { state: 'unavailable', reason: 'non trovato nel PATH' } },
  { kind: 'custom', name: 'Agente finto', executable: '/tmp/agente', canContinue: false, dangerous: [], detection: { state: 'available', path: '/tmp/agente', version: null, timedOut: false } },
]

export const project = (id: string, name: string, extra: Partial<Project> = {}): Project => ({
  id,
  name,
  rootPath: `/tmp/cortex-test/${name}`,
  dateAdded: '2026-12-01T08:00:00Z',
  themeId: null,
  missing: false,
  ...extra,
})

export const THREE = [
  project('3F2504E0-4F89-11D3-9A0C-0305E82C3301', 'alfa'),
  project('9B1DEB4D-3B7D-4BAD-9BDD-2B0D7B3DCB6D', 'beta', { themeId: 'teamsystem' }),
  project('1B4E28BA-2FA1-11D2-883F-0016D3CCA427', 'gamma mancante', { missing: true }),
]

export function makeBoot(over: Partial<BootInfo> = {}): BootInfo {
  return {
    appVersion: '0.1.0',
    dataDir: { path: '/tmp/cortex-test', isolated: true, writable: true, readonlyReason: null },
    projects: { projects: THREE, warning: null },
    settings: DEFAULT_SETTINGS,
    settingsWarning: null,
    themes: [
      { id: 'system', name: 'Chiaro e Scuro', custom: false },
      { id: 'teamsystem', name: 'TeamSystem', custom: false },
      { id: 'sacredspace', name: 'SacredSpace', custom: false },
    ],
    smoke: false,
    smokeMode: null,
    ...over,
  }
}

const PERMS = { bash: 'off', bashRules: [], projectServers: false, mcp: 'none', mcpRules: [] } as const

export function conversation(id: string, projectID: string, messages: Message[] = [], extra: Partial<Conversation> = {}): Conversation {
  return {
    id,
    projectID,
    title: messages.find((m) => m.role === 'user')?.text ?? 'Nuova conversazione',
    sessionStarted: messages.length > 0,
    createdAt: '2026-12-05T10:00:00Z',
    updatedAt: '2026-12-05T10:00:00Z',
    mode: 'readOnly',
    workspace: {},
    permissions: { ...PERMS, bashRules: [], mcpRules: [] },
    knownMCPServers: [],
    archived: false,
    messages,
    ...extra,
  }
}

export const msg = (id: string, role: Message['role'], text: string, extra: Partial<Message> = {}): Message => ({ id, role, text, date: '2026-12-05T10:00:00Z', status: 'complete', ...extra })

export function summaryOf(c: Conversation): ChatSummary {
  return {
    id: c.id,
    title: c.title,
    workspace: c.workspace,
    mode: c.mode,
    createdAt: '2026-12-05T10:00:00.000Z',
    updatedAt: c.updatedAt ? c.updatedAt.replace('Z', '.000Z') : '2026-12-05T10:00:00.000Z',
    archived: c.archived,
    lastTurn: 'complete',
    permissions: c.permissions,
    knownMCPServers: [],
  }
}

/** Backend finto: chat in memoria; i turni restano aperti finché il test non manda gli eventi. */
export function fakeBackend(boot: BootInfo = makeBoot(), chats: Conversation[] = [], sessionsInit: SessionView[] = []) {
  const db = new Map(chats.map((c) => [c.id, structuredClone(c)]))
  const channels = new Map<string, OnChatEvent>()
  const sessions = new Map(sessionsInit.map((s) => [s.session.id, structuredClone(s)]))
  const logs = new Map<string, OnSessionLog>()
  let n = 0
  const api = {
    bootInfo: vi.fn(async () => boot),
    listProjects: vi.fn(async () => boot.projects),
    setSettings: vi.fn(async (patch) => ({ ...boot.settings, ...patch })),
    smokeReport: vi.fn(async () => undefined),
    pickFolder: vi.fn(async () => null as string | null),
    addProject: vi.fn(async (path: string) => project('NEW', path)),
    removeProject: vi.fn(async () => undefined),
    renameProject: vi.fn(async (id: string, name: string) => project(id, name)),
    setProjectTheme: vi.fn(async (id: string, themeId: string | null) => project(id, 'x', { themeId })),
    listChats: vi.fn(async (projectId: string) => ({ chats: [...db.values()].filter((c) => c.projectID === projectId).map(summaryOf), warnings: [] })),
    loadChat: vi.fn(async (_p: string, chatId: string) => {
      const c = db.get(chatId)
      if (!c) throw { kind: 'notFound', message: 'Chat non trovata.' }
      return structuredClone(c)
    }),
    createChat: vi.fn(async (projectId: string) => {
      const c = conversation(`CHAT-${++n}`, projectId)
      db.set(c.id, c)
      return summaryOf(c)
    }),
    renameChat: vi.fn(async (_p: string, chatId: string, title: string) => {
      const c = db.get(chatId)!
      c.title = title
      return summaryOf(c)
    }),
    archiveChat: vi.fn(async (_p: string, chatId: string) => {
      const c = db.get(chatId)!
      c.archived = true
      return summaryOf(c)
    }),
    unarchiveChat: vi.fn(async (_p: string, chatId: string) => {
      const c = db.get(chatId)!
      c.archived = false
      return summaryOf(c)
    }),
    duplicateChat: vi.fn(async (_p: string, chatId: string) => {
      const c = { ...structuredClone(db.get(chatId)!), id: `CHAT-${++n}` }
      c.title += ' (copia)'
      db.set(c.id, c)
      return summaryOf(c)
    }),
    setChatMode: vi.fn(async (_p: string, chatId: string, mode: Conversation['mode']) => {
      const c = db.get(chatId)!
      c.mode = mode
      return summaryOf(c)
    }),
    setChatWorkspace: vi.fn(async (_p: string, chatId: string) => summaryOf(db.get(chatId)!)),
    listWorkspaces: vi.fn(async () => [{}]),
    sendMessage: vi.fn(async (_p: string, chatId: string, text: string, onEvent: OnChatEvent) => {
      const c = db.get(chatId)!
      c.messages.push(msg(`U-${++n}`, 'user', text))
      channels.set(chatId, onEvent)
      return `TURN-${n}`
    }),
    retryTurn: vi.fn(async (_p: string, chatId: string, onEvent: OnChatEvent) => {
      channels.set(chatId, onEvent)
      return 'TURN-R'
    }),
    stopTurn: vi.fn(async () => undefined),
    continueWaiting: vi.fn(async () => undefined),
    allowDenied: vi.fn(async (_p: string, chatId: string, _n: string, _r: unknown, _s: unknown, _c: boolean, onEvent: OnChatEvent) => {
      channels.set(chatId, onEvent)
      return 'TURN-A' as string | null
    }),
    dismissNotice: vi.fn(async () => undefined),
    noticeSuggestions: vi.fn(async () => [{ kind: 'rule', rule: 'Bash(echo ciao)', alternative: null, note: null }] as const as never),
    restartWithSummary: vi.fn(async (_p: string, chatId: string, onEvent: OnChatEvent) => {
      channels.set(chatId, onEvent)
      return 'TURN-S' as string | null
    }),
    lockStatus: vi.fn(async () => null),
    smokeChatReport: vi.fn(async () => undefined),
    listAgents: vi.fn(async () => AGENTS),
    detectAgents: vi.fn(async () => AGENTS),
    listTerminals: vi.fn(async () => ({ terminals: [] as TerminalInfo[], warning: null as string | null })),
    openTerminal: vi.fn(async (): Promise<TerminalInfo> => {
      throw { kind: 'notAvailable', message: 'niente PTY nei test' }
    }),
    reopenTerminal: vi.fn(async (): Promise<TerminalInfo> => {
      throw { kind: 'notAvailable', message: 'niente PTY nei test' }
    }),
    writeTerminal: vi.fn(async () => undefined),
    resizeTerminal: vi.fn(async () => undefined),
    closeTerminal: vi.fn(async () => undefined),
    terminalSettings: vi.fn(async () => DEFAULT_TERMINAL_SETTINGS),
    setTerminalSettings: vi.fn(async (s: TerminalSettings) => s),
    listSessions: vi.fn(async (projectId: string) => ({
      sessions: [...sessions.values()].filter((s) => s.session.projectID === projectId).map((s) => structuredClone(s)),
      repository: true,
      warning: null as string | null,
    })),
    startSession: vi.fn(async (projectId: string, prompt: string, _a: string, title: string | null, onLog: OnSessionLog) => {
      const v = sessionView(`S${++n}`, projectId, { title: title ?? prompt, status: 'running' }, { agentRunning: true, diffText: null })
      sessions.set(v.session.id, v)
      logs.set(v.session.id, onLog)
      return structuredClone(v)
    }),
    attachSessionLog: vi.fn(async (sessionId: string, onLog: OnSessionLog) => {
      logs.set(sessionId, onLog)
      return 'agente finto: crea la pagina\nfatto\n'
    }),
    sessionDiff: vi.fn(async () => structuredClone(DIFF)),
    approveSession: vi.fn(async (sessionId: string) => {
      const v = sessions.get(sessionId)!
      v.session.status = 'completed'
      v.session.mergeCommit = '0123456789abcdef0123456789abcdef01234567'
      return { session: structuredClone(v), mergeCommit: v.session.mergeCommit, warning: null as string | null }
    }),
    discardSession: vi.fn(async (sessionId: string) => {
      sessions.delete(sessionId)
    }),
    stopSession: vi.fn(async () => undefined),
    smokeTerminalReport: vi.fn(async () => undefined),
    smokeSessionReport: vi.fn(async () => undefined),
    subscribe: vi.fn(async () => () => undefined),
  } satisfies IpcClient
  return { api, db, channels, sessions, logs }
}
export const fakeApi = (boot: BootInfo = makeBoot()) => fakeBackend(boot).api
