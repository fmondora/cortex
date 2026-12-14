// Fake data only for the tests: no fake data lives in the app's code.
import { vi } from 'vitest'
import type { FileDropEvent, IpcClient, OnChatEvent, OnSessionLog } from '../ipc/client'
import type { Attachment, AttachOutcome, TerminalBrains, UpdateView } from '../ipc/types'
import type { BotConfig, CreateChatOpts, BotDraft, BotView, Capability, ProjectQueue, RealDataStatus } from '../ipc/types'
import { useBots } from '../state/bots'
import { CORTEX_PLACE, isCortexMessage, placeOf } from '../chat/cortexRoute'
import { useChatAgents } from '../chat/agents'
import { useCortex } from '../state/cortex'
import { useAgentic } from '../state/agentic'
import type { AgentDetail, AgenticMap, MarketplacesView, McpProbe, PluginActionResult } from '../ipc/types'
import type { FolderCheck, KnowledgeDoc, KnowledgeEntry, KnowledgeSnapshot, KnowledgeSources, SnapshotInput } from '../ipc/types'
import { initialSnapshots, useSnapshots } from '../state/snapshots'
import type { IndexStatus, SearchHit, SearchQuery, SearchResults } from '../ipc/types'
import type { InferProgress, NotaryCheck, Pipeline, PipelineIssue, PipelineProposal, PipelineQuestion, PipelineView, RunView, SaveOutcome } from '../ipc/types'
import { usePipelines } from '../state/pipelines'
import { useKnowledge } from '../state/knowledge'
import { useSearch } from '../state/search'
import { useJump } from '../files/jump'
import { initialMcp, useMcp } from '../state/mcp'
import type { EnvInput, EnvRowView, McpCall, McpCallFilter, McpEntry, McpEntryInput, McpPolicy, McpScopeRow, McpScopeView } from '../ipc/types'
import type { AppStateFile, AppStatePatch, AreaIconView, CortexAction, FilesPatch, PinsView, TriageItem } from '../ipc/types'
import { usePins } from '../state/pins'
import { useUpdates } from '../state/updates'
import { useAreaIcons } from '../state/areaIcons'
import { resetResume } from '../state/resume'
import type { AgentInfo, Attention, AttentionAction, BootInfo, ChatSummary, Conversation, FileContent, FileTree, FullSettings, FullSettingsPatch, Hit, Message, Project, RunningItem, SessionDiff, SessionView, TerminalInfo, TerminalSettings, ThemeMeta, TreeNode, WriteOutcome } from '../ipc/types'
import { useAttention } from '../state/attention'
import { askTitle, DEFAULT_TITLE, titleFrom, useChats } from '../state/chats'
import { clearViews, useFiles } from '../state/files'
import { DEFAULT_SETTINGS, useApp } from '../state/store'
import { DEFAULT_TERMINAL_SETTINGS, useWork } from '../state/work'

const initial = useApp.getState()
const initialChats = useChats.getState()
const initialWork = useWork.getState()
const initialAttention = useAttention.getState()
const initialFiles = useFiles.getState()
const initialBots = useBots.getState()
const initialAgentic = useAgentic.getState()
const initialPipelines = usePipelines.getState()

export function resetStore() {
  resetResume()
  useUpdates.setState({ view: null, error: null })
  useApp.setState({ ...initial, settings: DEFAULT_SETTINGS, selection: { kind: 'none' }, sessionOnly: false, settingsOpen: false, aboutOpen: false, settingsSection: 'appearance', boot: null, api: null, prefersDark: false, projectError: null })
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
  useAttention.setState({ ...initialAttention, api: null, attentions: [], running: [], warning: null, error: null, triage: [] })
  useBots.setState({ ...initialBots, api: null, load: null, error: null, notice: null, caps: [], templates: [], queues: {}, newOpen: false })
  useAgentic.setState({ ...initialAgentic, api: null, maps: {}, loading: {}, errors: {}, page: {}, details: {}, detailErrors: {}, drafts: {}, base: {}, conflicts: {}, saving: {}, notices: {}, markets: {}, marketErrors: {}, busyPlugin: {}, probes: {} })
  usePipelines.setState({ ...initialPipelines, api: null, lists: {}, listErrors: {}, views: {}, viewErrors: {}, runs: {}, checks: {}, busy: {}, notices: {}, reads: {}, boards: {} })
  useFiles.setState({ ...initialFiles, api: null, trees: {}, treeErrors: {}, expanded: {}, recents: {}, open: {}, tabs: {}, layouts: {}, closeAsk: {}, tabHint: {}, side: {}, sideWidth: 0.45, docs: {}, mode: 'live', quickOpen: false, browseDir: {}, browseSeq: {}, actionError: null })
  useKnowledge.setState({ api: null, sources: {}, errors: {}, docs: {}, docErrors: {}, collapsed: {} })
  useSearch.setState({ api: null, open: false, query: '', area: 'all', group: null, results: null, pending: false, error: null, status: null })
  useJump.setState({ targets: {} })
  useMcp.setState({ ...initialMcp, registries: {}, errors: {}, tests: {}, scopes: {}, scopeErrors: {}, calls: {}, policy: null })
  useSnapshots.setState({ ...initialSnapshots, items: {}, errors: {}, busy: {} })
  usePins.setState({ api: null, views: {}, errors: {}, dismissed: {} })
  useAreaIcons.setState({ api: null, icons: {}, error: null, loaded: false })
  useCortex.getState().dismissToast()
  useCortex.setState({ api: null, actions: {}, toast: null, off: [], previous: {}, errors: {}, error: null })
  useChatAgents.setState({ api: null, defaults: {}, error: null })
  clearViews()
}

/** Fake hash (not cryptographic): it just has to change with the content. */
export function fakeHash(text: string) {
  let h = 2166136261
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619)
  return `h${(h >>> 0).toString(16)}:${text.length}`
}

const noteTitle = (path: string, text: string) => text.match(/^#\s+(.+)$/m)?.[1]?.trim() ?? path.slice(path.lastIndexOf('/') + 1).replace(/\.md$/i, '')
const kindOf = (path: string) => (/\.(md|markdown)$/i.test(path) ? 'note' : /\.(png|jpe?g|gif|webp|svg)$/i.test(path) ? 'image' : 'file') as TreeNode['kind']

/** Tree as Rust builds it (folders first, then files in natural order). */
export function fakeTree(projectId: string, fs: Map<string, string>, folders: Set<string> = new Set()): FileTree {
  type F = { folders: Map<string, F>; files: string[] }
  const root: F = { folders: new Map(), files: [] }
  const at = (comps: string[]) => comps.reduce((cur, c) => {
    if (!cur.folders.has(c)) cur.folders.set(c, { folders: new Map(), files: [] })
    return cur.folders.get(c)!
  }, root)
  for (const p of fs.keys()) {
    const comps = p.split('/')
    at(comps.slice(0, -1)).files.push(p)
  }
  for (const f of folders) at(f.split('/'))
  const cmp = new Intl.Collator('en', { numeric: true, sensitivity: 'base' }).compare
  const nodes = (f: F, prefix: string): TreeNode[] => {
    const dirs = [...f.folders.entries()].sort((a, b) => cmp(a[0], b[0])).map(([name, sub]) => {
      const path = prefix ? `${prefix}/${name}` : name
      const children = nodes(sub, path)
      return { path, name, dir: true, count: children.reduce((a, c) => a + c.count, 0), ...(children.length ? { children } : {}) } as TreeNode
    })
    const files = [...f.files].sort((a, b) => cmp(a, b)).map((path) => {
      const text = fs.get(path)!
      const kind = kindOf(path)
      return { path, name: path.slice(path.lastIndexOf('/') + 1), dir: false, count: 1, kind, size: text.length, mtime: 0, ...(kind === 'note' ? { title: noteTitle(path, text) } : {}) } as TreeNode
    })
    return [...dirs, ...files]
  }
  const all = [...fs.keys()]
  return { projectId, nodes: nodes(root, ''), files: all.length, notes: all.filter((p) => kindOf(p) === 'note').length, truncated: false, notesTruncated: false }
}

export function fakeContent(path: string, text: string): FileContent {
  const kind = kindOf(path)
  return { path, kind: kind === 'image' ? 'binary' : 'text', ...(kind === 'image' ? {} : { text }), encoding: 'utf8', newline: text.includes('\r\n') ? 'crlf' : 'lf', bom: false, size: text.length, mtime: 0, hash: fakeHash(text), note: kind === 'note' }
}

/** Fake fuzzy search: subsequence in the path, by length. */
export function fakeQuickOpen(fs: Map<string, string>, query: string, limit = 30): Hit[] {
  const q = query.toLowerCase()
  const hits: Hit[] = []
  for (const [path, text] of fs) {
    const indices: number[] = []
    let i = 0
    const lower = path.toLowerCase()
    for (const ch of q) {
      i = lower.indexOf(ch, i)
      if (i < 0) break
      indices.push(i++)
    }
    if (indices.length < q.length) continue
    const kind = kindOf(path)!
    hits.push({ path, name: path.slice(path.lastIndexOf('/') + 1), kind, ...(kind === 'note' ? { title: noteTitle(path, text) } : {}), score: 100 - path.length, indices })
  }
  return hits.sort((a, b) => b.score - a.score).slice(0, limit)
}

/** A fake Attention (shape of `Attention`). */
export function attention(id: string, extra: Partial<Attention> = {}): Attention {
  return {
    id,
    kind: 'terminalBell',
    title: `Attenzione ${id}`,
    detail: 'aspetta te',
    urgent: false,
    createdAt: '2026-12-05T10:00:00Z',
    source: { type: 'terminal', id: `T-${id}` },
    actions: ['open', 'ack'],
    ...extra,
  }
}

/** A fake «Running now» item. */
export function runningItem(kind: RunningItem['kind'], sourceId: string, extra: Partial<RunningItem> = {}): RunningItem {
  return { id: `${kind}:${sourceId}`, kind, sourceId, projectId: null, botId: null, title: `${kind} ${sourceId}`, startedBy: { type: 'user' }, startedByName: null, workdir: null, startedAt: '2026-12-05T10:00:00.000Z', ...extra }
}

/** A fake Session (shape of `SessionView`). */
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
      hunks: [{ header: '@@ -0,0 +1,2 @@', oldStart: 0, newStart: 1, lines: [{ kind: 'add', text: 'hello' }, { kind: 'add', text: 'mondo' }] }],
    },
  ],
  added: 2,
  removed: 0,
  text: '1 file · +2 −0',
}

/** T36: the picker's brains in the tests: one per state, with the fixes Rust writes. */
export const BRAINS: TerminalBrains = {
  brains: [
    { program: 'shell', label: 'Shell', state: 'ready', reason: null, fix: null, models: [], profiles: [{ id: 'default', label: 'Default', user: false }], defaultProfile: 'default' },
    {
      program: 'claude',
      label: 'Claude Code',
      state: 'ready',
      reason: null,
      fix: null,
      models: ['fable', 'opus', 'sonnet'],
      profiles: [
        { id: 'readOnly', label: 'Read', user: false },
        { id: 'plan', label: 'Plan', user: false },
        { id: 'edit', label: 'Edit', user: false },
        { id: 'full', label: 'Full', user: false },
        { id: 'user:work', label: 'work', user: true },
      ],
      defaultProfile: 'full',
    },
    {
      program: 'codex',
      label: 'Codex',
      state: 'needsSignIn',
      reason: 'Not signed in.',
      fix: { kind: 'signIn', text: 'Once, in a Shell terminal: codex login' },
      models: [],
      profiles: [
        { id: 'default', label: 'Default', user: false },
        { id: 'user:fast', label: 'fast', user: true },
      ],
      defaultProfile: 'default',
    },
    { program: 'grok', label: 'Grok', state: 'notInstalled', reason: 'not found in PATH', fix: { kind: 'install', text: 'Install grok, or set CORTEX_GROK_PATH.' }, models: [], profiles: [{ id: 'default', label: 'Default', user: false }], defaultProfile: 'default' },
    { program: 'qwen', label: 'Qwen Code', state: 'disabled', reason: 'The engine probe failed: no tool calls.', fix: { kind: 'why', text: 'Run scripts/probe-engines.sh again after fixing it.' }, models: [], profiles: [{ id: 'default', label: 'Default', user: false }], defaultProfile: 'default' },
    { program: 'gemini', label: 'Gemini', state: 'ready', reason: null, fix: null, models: [], profiles: [{ id: 'default', label: 'Default', user: false }], defaultProfile: 'default' },
  ],
  areaDefault: null,
}

export const AGENTS: AgentInfo[] = [
  { kind: 'claude', name: 'Claude Code', executable: 'claude', canContinue: true, dangerous: [], detection: { state: 'unavailable', reason: 'not found in PATH' } },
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
  // Like Rust's migration: without `tauri-state.json` the place comes from `lastLocation`.
  const migrated = over.settings?.lastLocation ? { ...emptyState(), location: over.settings.lastLocation as AppStateFile['location'] } : emptyState()
  return {
    appVersion: '0.1.0',
    dataDir: { path: '/tmp/cortex-test', isolated: true, writable: true, readonlyReason: null },
    projects: { projects: THREE, warning: null },
    settings: DEFAULT_SETTINGS,
    settingsWarning: null,
    themes: [
      { id: 'system', name: 'Light and Dark', custom: false },
      { id: 'teamsystem', name: 'TeamSystem', custom: false },
      { id: 'sacredspace', name: 'SacredSpace', custom: false },
    ],
    smoke: false,
    smokeMode: null,
    state: migrated,
    stateWarning: null,
    tempDataDir: false,
    ...over,
  }
}

export const emptyState = (): AppStateFile => ({ version: 1, window: null, location: null, projects: {}, bots: {} })

/** Like Rust's `app_state::apply_patch` (without the checks): the fake backend's state «on disk». */
export function applyStatePatch(state: AppStateFile, patch: AppStatePatch) {
  if (patch.location) state.location = patch.location
  if (patch.cortexChat) state.cortexChat = patch.cortexChat
  if (patch.settingsPane) state.settingsPane = patch.settingsPane
  for (const [key, place] of Object.entries(patch.places ?? {})) {
    const bot = key.startsWith('bot:')
    const map = bot ? state.bots : state.projects
    const id = bot ? key.slice(4) : key
    const live = map[id]?.liveTerminals
    const next = { ...place, ...(live?.length ? { liveTerminals: live } : {}) }
    if (Object.keys(next).length) map[id] = next
    else delete map[id]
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
    // As Rust (T21d): an older Ask chat still titled by default shows its first question.
    title: c.kind === 'ask' ? askTitle(c.title, c.messages) : c.title,
    workspace: c.workspace,
    mode: c.mode,
    createdAt: '2026-12-05T10:00:00.000Z',
    updatedAt: c.updatedAt ? c.updatedAt.replace('Z', '.000Z') : '2026-12-05T10:00:00.000Z',
    archived: c.archived,
    lastTurn: 'complete',
    permissions: c.permissions,
    knownMCPServers: [],
    ...(c.kind ? { kind: c.kind } : {}),
    ...(c.agent ? { agent: c.agent } : {}),
  }
}

export const BOT_GROUPS = ['Qualità', 'Documentazione', 'Ricerca']

/** 50 bots (T5): 3 groups, 5 pinned, one archived, one idle, one that «rereads the diffs». */
export function fiftyBots(): BotView[] {
  return Array.from({ length: 50 }, (_, i) =>
    makeBot(
      i,
      { group: BOT_GROUPS[i % 3], pinned: i % 10 === 0, enabledProjects: i % 4 === 0 ? [THREE[0].id] : [], archived: i === 49, role: i === 7 ? 'Rilegge i diff con calma' : 'Fa cose utili.' },
      { activity: i === 3 ? 'running' : i === 5 ? 'queued' : i === 9 ? 'seeking' : 'idle', pendingMemory: i === 11 ? 2 : 0, lastActiveAt: i === 13 ? '2026-10-01T09:00:00Z' : '2026-12-05T09:00:00Z' },
    ),
  )
}

/** Fake backend: chats in memory; turns stay open until the test sends the events. */
/** A fake bot as Rust sends it (`BotView`). */
export function makeBot(i: number, over: Partial<BotConfig> = {}, view: Partial<Omit<BotView, 'config'>> = {}): BotView {
  const id = `B0000000-0000-4000-8000-${String(i).padStart(12, '0')}`
  const config: BotConfig = {
    version: 1,
    id,
    name: `Bot ${String(i).padStart(2, '0')}`,
    role: 'Fa cose utili.',
    symbol: 'bot',
    color: 'slate',
    group: '',
    agent: { provider: 'claude', model: null },
    permissionMode: 'ask',
    enabledProjects: [],
    triggers: { chat: true, schedules: [] },
    allowedHandoffTo: ['*'],
    createdAt: '2026-12-01T09:00:00Z',
    pinned: false,
    paused: false,
    archived: false,
    memoryMode: 'propose',
    disturb: 'all',
    dailyBudget: { runs: 20 },
    ...over,
  }
  return { config, slug: config.name.toLowerCase().replace(/\s+/g, '-'), path: `/tmp/cortex-dati/bots/${id}`, activity: 'idle', pendingMemory: 0, lastActiveAt: '2026-12-05T09:00:00Z', soulProposal: false, ...view }
}

export const FAKE_CAPS: Capability[] = [
  { provider: 'claude', label: 'Claude Code', model: 'yes', headless: 'yes', streamJson: 'yes', resume: 'yes', mcpPerTurn: 'yes', readOnlyTurn: 'yes', structuredDenials: 'yes', fileRead: 'yes', runs: true, note: null },
  { provider: 'codex', label: 'Codex', model: 'yes', headless: 'yes', streamJson: 'toVerify', resume: 'toVerify', mcpPerTurn: 'toVerify', readOnlyTurn: 'yes', structuredDenials: 'toVerify', fileRead: 'toVerify', runs: false, note: 'to be verified' },
]

export const FAKE_DRAFT: BotDraft = {
  name: 'Tester',
  role: 'Prova le Sessioni pronte.',
  group: 'Qualità',
  symbol: 'flask',
  color: 'indigo',
  agent: { provider: 'claude', model: null },
  permissionMode: 'ask',
  memoryMode: 'propose',
  enabledProjects: [],
  triggers: { chat: true, schedules: [] },
  soul: '# Tester\n\nSono pignolo.\n',
}

export function fakeBackend(boot: BootInfo = makeBoot(), chats: Conversation[] = [], sessionsInit: SessionView[] = [], attentionsInit: Attention[] = [], runningInit: RunningItem[] = [], filesInit: Record<string, string> = {}, botsInit: BotView[] = []) {
  const bots = botsInit.map((b) => structuredClone(b))
  let botsPaused = false
  const queues = new Map<string, ProjectQueue>()
  const findBot = (id: string) => {
    const b = bots.find((x) => x.config.id === id)
    if (!b) throw { kind: 'notFound', message: 'Bot not found.' }
    return b
  }
  /** Files of all projects (same tree for each): path → text. */
  const fs = new Map(Object.entries(filesInit))
  const folders = new Set<string>()
  const attentions = attentionsInit.map((a) => structuredClone(a))
  /** T20b: the «To triage» items `listTriage` returns (tests push into it). */
  const triage: TriageItem[] = []
  const running = runningInit.map((r) => structuredClone(r))
  const customThemes: ThemeMeta[] = boot.themes.filter((t) => t.custom)
  let full: FullSettings = {
    app: boot.settings,
    chat: { defaultMode: 'readOnly', inactivityTimeout: 120, autoArchiveDays: boot.settings.chatAutoArchiveDays },
    terminal: DEFAULT_TERMINAL_SETTINGS,
    agents: [
      { kind: 'claude', name: 'Claude Code', executable: 'claude', arguments: ['-p', '{prompt}'], continueArguments: ['--continue', '-p', '{prompt}'], environmentNames: [], dangerous: [], issues: [], isDefault: true, detection: { state: 'unavailable', reason: 'not found in PATH' } },
      { kind: 'custom', name: 'Agente finto', executable: '/tmp/agente', arguments: ['{prompt}'], continueArguments: [], environmentNames: ['OPENAI_API_KEY'], dangerous: [], issues: [], isDefault: false, detection: null },
    ],
    searchPath: '/usr/bin:/bin',
    agentsWarning: null,
    data: boot.dataDir,
    themes: { themes: boot.themes, errors: [] },
  }
  const db = new Map(chats.map((c) => [c.id, structuredClone(c)]))
  // T33: the areas whose main folder may host Full chats.
  const fullAreas = new Set<string>()
  /** T23a: pinned notes per area (Rust is their only writer: here, the fake), and the deleted ones. */
  const pins = { lists: new Map<string, string[]>(), dropped: new Map<string, string[]>() }
  const pinsView = (projectId: string): PinsView => ({ projectId, paths: [...(pins.lists.get(projectId) ?? [])], dropped: [...(pins.dropped.get(projectId) ?? [])] })
  const pinsWritable = () => {
    if (!boot.dataDir.writable) throw { kind: 'readOnly', message: 'Read-only: the data folder is not writable.' }
  }
  /** T23b: Cortex's actions (by id), the areas where it may not act, and the calls to undo / confirm. */
  const cortex = { actions: new Map<string, CortexAction>(), off: [] as string[], undone: [] as string[], confirmed: [] as [string, boolean][], defaultAgents: {} as Record<string, string> }
  /** T22c: the areas' icons (Rust is their only writer: here, the fake); `pick` is what the image dialog returns. */
  const icons = { list: new Map<string, AreaIconView>(), pick: null as string | null }
  const iconList = () => [...icons.list.values()].map((v) => structuredClone(v))
  const channels = new Map<string, OnChatEvent>()
  /** T22f: the chats' attachment copies (path → bytes and metadata), the sources' sizes (path → bytes,
   *  default 1000), what the system dialog returns, the drop handler, the files removed and revealed.
   *  T32a: `pasteboard` = the file paths Rust would find on the pasteboard at ⌘V (default none). */
  const attach = {
    copies: new Map<string, Attachment & { bytes: Uint8Array }>(),
    sizes: new Map<string, number>(),
    pick: [] as string[],
    pasteboard: [] as string[],
    drop: null as null | ((e: FileDropEvent) => void),
    discarded: [] as string[],
    revealed: [] as string[],
  }
  const mimeOf = (name: string) => (/\.png$/i.test(name) ? 'image/png' : /\.jpe?g$/i.test(name) ? 'image/jpeg' : /\.pdf$/i.test(name) ? 'application/pdf' : /\.md$/i.test(name) ? 'text/markdown' : /\.txt$/i.test(name) ? 'text/plain' : 'application/octet-stream')
  const copyIn = (chatId: string, name: string, size: number, bytes?: Uint8Array): Attachment => {
    let n = name
    for (let i = 2; [...attach.copies.values()].some((c) => c.path === `attachments/${chatId}/${n}`); i++) n = name.replace(/(\.[^.]+)?$/, (ext) => ` ${i}${ext}`)
    const a: Attachment = { name: n, path: `attachments/${chatId}/${n}`, size, mime: mimeOf(n) }
    attach.copies.set(a.path, { ...a, bytes: bytes ?? new TextEncoder().encode(`# ${n}\n\nfixture`) })
    return a
  }
  const sessions = new Map(sessionsInit.map((s) => [s.session.id, structuredClone(s)]))
  const logs = new Map<string, OnSessionLog>()
  /** Fake agentic map (T6): maps and details per place, the agents' «disk», marketplace. */
  const agentic = { maps: new Map<string, AgenticMap>(), details: new Map<string, AgentDetail>(), disk: new Map<string, string>(), markets: new Map<string, MarketplacesView>() }
  /** Fake MCP registry (T18b): added entries, the «secret store», grants per agent, the call log. */
  const mcp = {
    added: new Map<string, McpEntry>(),
    secrets: new Map<string, string>(),
    grants: new Map<string, Record<string, { enabled: boolean; readOnly: boolean }>>(),
    own: new Map<string, string[]>(),
    calls: [] as McpCall[],
    policy: { ownAgentsGetAreaMcps: true, marketplaceAgentsGetAreaMcps: false } as McpPolicy,
  }
  const derivedOf = (pid: string): McpEntry[] =>
    (agentic.maps.get(pid)?.mcp ?? []).map((m) => ({
      id: `${m.plugin ? 'plugin' : 'repo'}:${pid.toUpperCase()}:${m.id}`,
      name: m.name,
      source: m.plugin ? 'plugin' : 'repo',
      transport: m.transport,
      command: m.command,
      args: [],
      url: '',
      env: m.envKeys.map((key) => ({ key, kind: 'file' as const })),
      headers: [],
      areas: [pid],
      path: m.path,
      ...(m.plugin ? { plugin: m.plugin } : {}),
      editable: false,
    }))
  const rowsOf = (id: string, rows: EnvInput[], old: EnvRowView[], header: boolean): EnvRowView[] =>
    rows.map((r) => {
      const account = `${id}/${header ? 'header:' : ''}${r.key}`
      if (!r.secret) return { key: r.key, kind: 'plain', value: r.value ?? '' }
      if (r.value === null) {
        if (!old.some((o) => o.key === r.key && o.kind === 'secret')) throw { kind: 'invalid', message: `No stored secret for ${r.key}.` }
      } else mcp.secrets.set(account, r.value)
      return { key: r.key, kind: 'secret' }
    })
  const scopeOf = (agentKey: string): McpScopeView => {
    const g = mcp.grants.get(agentKey)
    const areas = [...new Set([...mcp.added.values()].flatMap((e) => e.areas))]
    const entries = [...[...mcp.added.values()], ...[...agentic.maps.keys()].flatMap(derivedOf)]
    const granted: McpScopeRow[] = entries.map((entry) => ({ entry, enabled: g?.[entry.id]?.enabled ?? false, readOnly: g?.[entry.id]?.readOnly ?? false, explicit: !!g?.[entry.id] }))
    return { agentKey, origin: 'own', recorded: !!g, allAreaMcps: false, own: [], granted, areas, policy: { ...mcp.policy }, applies: '', writable: true }
  }
  /** Fake pipelines: views by `projectId|pipelineId`, runs by id, the «Read with AI» proposal. */
  const pipes = {
    views: new Map<string, PipelineView>(),
    runs: new Map<string, RunView>(),
    proposals: new Map<string, PipelineProposal>(),
    /** The problems `validatePipeline` finds (by pipeline id). */
    issues: new Map<string, PipelineIssue[]>(),
    /** The run `startRun` returns (by pipeline id). */
    starts: new Map<string, RunView>(),
    saved: [] as { projectId: string; pipeline: Pipeline; expectedHash: string | null }[],
  }
  const pipeView = (projectId: string, id: string) => {
    const v = pipes.views.get(`${projectId}|${id}`)
    if (!v) throw { kind: 'notFound', message: 'Pipeline not found.' }
    return v
  }
  /** T8: «Write to real data» (tests change it via `realData.status`). */
  const realData: { status: RealDataStatus } = {
    status: { isolated: boot.dataDir.isolated, source: null, marker: null, backupExists: false, enableCommand: 'scripts/passaggio-dati.sh --esegui --abilita' },
  }
  let n = 0
  /** T11: the state Rust would keep (the `updateState` patches applied). */
  const appState: AppStateFile = structuredClone(boot.state ?? emptyState())
  /** T18a: bot memory files by `BOTID:file` (every bot has SOUL.md and MEMORY.md unless set here;
   *  `null` hides a file). Reads are counted: nothing here can be written. */
  const knowledge = { files: new Map<string, string | null>(), reads: [] as string[], searches: [] as SearchQuery[], status: { state: 'ready', done: 0, total: 0, items: 0, inMemory: false } as IndexStatus }
  /** T19a: the snapshots (`knowledge-snapshots/`), and how many MCP tests they ran. */
  const snapshots = { items: new Map<string, KnowledgeSnapshot>(), mcpRuns: 0, seq: 0 }
  const saveSnapshot = (input: SnapshotInput): KnowledgeSnapshot => {
    const id = input.id ?? `5A000000-0000-4000-8000-${String(++snapshots.seq).padStart(12, '0')}`
    const old = snapshots.items.get(id)
    if (input.id && old && old.projectId !== input.projectId) throw { kind: 'notFound', message: 'Snapshot not found.' }
    const s: KnowledgeSnapshot = { version: 1, id, kind: input.kind, projectId: input.projectId, title: input.title, source: input.source, takenAt: new Date(Date.UTC(2026, 11, 7, 10, 0, snapshots.seq + snapshots.mcpRuns)).toISOString().replace(/\.\d+Z$/, 'Z') }
    if (input.mcp) s.mcp = structuredClone(input.mcp)
    if (input.ask) s.ask = structuredClone(input.ask)
    snapshots.items.set(id, s)
    return structuredClone(s)
  }
  /** T18c: a substring search over the fake sources (the fake files belong to the first area asked). */
  const fakeSearch = (q: SearchQuery): SearchResults => {
    const words = q.query.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean)
    const hits: SearchHit[] = []
    const areas = q.areas ?? boot.projects.projects.map((p) => p.id)
    const add = (areaId: string, group: SearchHit['group'], kind: SearchHit['kind'], ref: string, title: string, text: string) => {
      if (q.groups && !q.groups.includes(group)) return
      const low = text.toLowerCase()
      if (!words.length || !words.every((w) => low.includes(w) || title.toLowerCase().includes(w))) return
      const at = low.indexOf(words[0])
      const line = at >= 0 ? text.slice(0, at).split('\n').length : undefined
      const term = at >= 0 ? text.slice(at, at + words[0].length) : undefined
      const snippet = at >= 0 ? [{ text: text.slice(Math.max(0, at - 20), at), match: false }, { text: term!, match: true }, { text: text.slice(at + words[0].length, at + words[0].length + 30), match: false }] : [{ text: title, match: false }]
      hits.push({ areaId, group, kind, ref, title, snippet, ...(line ? { line } : {}), ...(term ? { term } : {}) })
    }
    if (areas[0]) for (const [path, text] of fs) add(areas[0], 'notes', /\.(md|markdown)$/i.test(path) ? 'note' : 'file', `file:${path}`, path, text)
    for (const a of areas) {
      for (const b of placeBots(a)) for (const [file, text] of memoryFiles(b)) add(a, 'memories', 'memory', `memory:${b.config.id.toUpperCase()}:${file}`, `${file} · ${b.config.name}`, text)
      for (const c of db.values()) if (c.projectID === a) add(a, 'history', 'chat', `chat:${c.id}`, c.title, c.messages.map((m) => m.text).join('\n\n'))
      for (const v of sessions.values()) if (v.session.projectID === a) add(a, 'history', 'session', `session:${v.session.id}`, v.session.title, v.session.agent?.prompt ?? '')
    }
    const limit = Math.min(q.limit ?? 200, 200)
    return { hits: hits.slice(0, limit), truncated: hits.length > limit, status: structuredClone(knowledge.status) }
  }
  const memoryFiles = (b: BotView): [string, string][] => {
    const id = b.config.id.toUpperCase()
    const out = new Map<string, string>([
      ['SOUL.md', `# ${b.config.name}\n\nThe bot's soul.\n`],
      ['MEMORY.md', `# Memory of ${b.config.name}\n\n- Nothing learned yet.\n`],
    ])
    for (const [k, v] of knowledge.files) {
      const [bid, file] = [k.slice(0, k.indexOf(':')), k.slice(k.indexOf(':') + 1)]
      if (bid !== id) continue
      if (v === null) out.delete(file)
      else out.set(file, v)
    }
    return [...out]
  }
  const placeBots = (place: string) =>
    place.startsWith('bot:') ? bots.filter((b) => `bot:${b.config.id}`.toUpperCase() === place.toUpperCase()) : bots.filter((b) => !b.config.archived && b.config.enabledProjects.some((p) => p.toUpperCase() === place.toUpperCase()))
  const notInPlace = () => ({ kind: 'notFound', message: 'This item is not part of this place’s knowledge.' })
  const api = {
    bootInfo: vi.fn(async () => boot),
    realDataStatus: vi.fn(async () => structuredClone(realData.status)),
    disableRealDataWriting: vi.fn(async () => {
      if (realData.status.source !== 'passaggio') throw { kind: 'notAvailable', message: 'Writing to the real data is already off.' }
      realData.status = { ...realData.status, marker: realData.status.marker && { ...realData.status.marker, enabled: false } }
      return structuredClone(realData.status)
    }),
    listProjects: vi.fn(async () => boot.projects),
    setSettings: vi.fn(async (patch) => ({ ...boot.settings, ...patch })),
    smokeReport: vi.fn(async () => undefined),
    pickFolder: vi.fn(async () => null as string | null),
    addProject: vi.fn(async (path: string) => project('NEW', path)),
    removeProject: vi.fn(async () => undefined),
    renameProject: vi.fn(async (id: string, name: string) => project(id, name)),
    setProjectTheme: vi.fn(async (id: string, themeId: string | null) => project(id, 'x', { themeId })),
    // T23b: the Cortex chat's files carry Cortex's own id, listed under the `cortex` place.
    listChats: vi.fn(async (projectId: string) => ({ chats: [...db.values()].filter((c) => placeOf(c.projectID) === projectId).map(summaryOf), warnings: [] })),
    loadChat: vi.fn(async (_p: string, chatId: string) => {
      const c = db.get(chatId)
      if (!c) throw { kind: 'notFound', message: 'Chat not found.' }
      return structuredClone(c)
    }),
    createChat: vi.fn(async (projectId: string, opts?: CreateChatOpts) => {
      const c = conversation(`CHAT-${++n}`, projectId)
      if (opts?.kind) c.kind = opts.kind
      // T31c: another agent reads only.
      if (opts?.agent && opts.agent !== 'claude') {
        c.agent = opts.agent
        c.mode = 'readOnly'
      }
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
      c.title += ' (copy)'
      db.set(c.id, c)
      return summaryOf(c)
    }),
    setChatMode: vi.fn(async (p: string, chatId: string, mode: Conversation['mode'], confirm?: boolean) => {
      const c = db.get(chatId)!
      // T33: like Rust, Full on the main folder asks once per area.
      if (mode === 'full' && !c.workspace.sessionID && !fullAreas.has(p)) {
        if (!confirm) throw { kind: 'conflict', message: 'Full in the main area folder needs a confirmation, once for this area.' }
        fullAreas.add(p)
      }
      c.mode = mode
      return summaryOf(c)
    }),
    chatFullModeConfirmed: vi.fn(async (p: string) => fullAreas.has(p)),
    revokeChatFullMode: vi.fn(async (p: string) => {
      fullAreas.delete(p)
    }),
    setChatWorkspace: vi.fn(async (_p: string, chatId: string) => summaryOf(db.get(chatId)!)),
    listWorkspaces: vi.fn(async () => [{}]),
    sendMessage: vi.fn(async (_p: string, chatId: string, text: string, onEvent: OnChatEvent, files?: string[]) => {
      const c = db.get(chatId)!
      if (files?.length) {
        const atts = files.map((p) => {
          const x = attach.copies.get(p)
          if (!x) throw { kind: 'invalidData', message: 'Not an attachment of a chat.' }
          return { name: x.name, path: x.path, size: x.size, mime: x.mime }
        })
        if (atts.length > 10) throw { kind: 'invalidData', message: 'At most 10 files in a message.' }
        if (c.title === DEFAULT_TITLE && !c.messages.some((m) => m.role === 'user')) c.title = titleFrom(text.trim() || atts[0].name)
        c.messages.push({ ...msg(`U-${++n}`, 'user', text.trim()), attachments: atts })
        channels.set(chatId, onEvent)
        return `TURN-${n}`
      }
      // T23b, as Rust: an `@cortex` message (not in the Cortex chat) is Cortex's, and does not title the chat.
      const cortex = _p !== CORTEX_PLACE && c.kind !== 'ask' && isCortexMessage(text)
      // As Rust: a chat still titled by default takes the title of its first message.
      if (!cortex && !c.messages.some((m) => m.role === 'user') && c.title === DEFAULT_TITLE) c.title = titleFrom(text)
      c.messages.push({ ...msg(`U-${++n}`, 'user', text), ...(cortex ? { via: 'cortex' as const } : {}) })
      channels.set(chatId, onEvent)
      return `TURN-${n}`
    }),
    attachFiles: vi.fn(async (_p: string, chatId: string, paths: string[]): Promise<AttachOutcome> => {
      if (!boot.dataDir.writable) throw { kind: 'readOnly', message: 'Read-only: the data folder is not writable.' }
      const out: AttachOutcome = { added: [], refused: [] }
      for (const p of paths) {
        const name = p.split('/').pop() ?? p
        const size = attach.sizes.get(p) ?? 1000
        if (size > 20 * 1024 * 1024) out.refused.push({ name, reason: 'Larger than 20 MB: attach a smaller file.' })
        else if (out.added.length >= 10) out.refused.push({ name, reason: 'At most 10 files in a message.' })
        else out.added.push(copyIn(chatId, name, size))
      }
      return out
    }),
    pasteAttachments: vi.fn(async (_p: string, chatId: string, pending: number, _names: string[]): Promise<AttachOutcome> => {
      if (!boot.dataDir.writable) throw { kind: 'readOnly', message: 'Read-only: the data folder is not writable.' }
      const out: AttachOutcome = { added: [], refused: [] }
      for (const p of attach.pasteboard) {
        const name = p.split('/').pop() ?? p
        const size = attach.sizes.get(p) ?? 1000
        if (out.added.length + pending >= 10) out.refused.push({ name, reason: 'At most 10 files in a message.' })
        else if (size > 20 * 1024 * 1024) out.refused.push({ name, reason: 'Larger than 20 MB: attach a smaller file.' })
        else out.added.push(copyIn(chatId, name, size))
      }
      return out
    }),
    attachPasted: vi.fn(async (_p: string, chatId: string, base64: string) => {
      const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0))
      return copyIn(chatId, 'pasted-20261209-101500.png', bytes.length, bytes)
    }),
    discardAttachment: vi.fn(async (_p: string, _c: string, path: string) => {
      attach.discarded.push(path)
      attach.copies.delete(path)
    }),
    readAttachment: vi.fn(async (path: string) => {
      const x = attach.copies.get(path)
      if (!x) throw { kind: 'notFound', message: 'File no longer available.' }
      return x.bytes
    }),
    attachmentsExist: vi.fn(async (paths: string[]) => paths.map((p) => attach.copies.has(p))),
    revealAttachment: vi.fn(async (path: string) => void attach.revealed.push(path)),
    pickAttachments: vi.fn(async () => [...attach.pick]),
    onFileDrop: vi.fn(async (h: (e: FileDropEvent) => void) => {
      attach.drop = h
      return () => {
        if (attach.drop === h) attach.drop = null
      }
    }),
    smokeAttachInfo: vi.fn(async () => ({ phase: 0, files: [] as string[] })),
    smokeAttachReport: vi.fn(async () => undefined),
    smokePastePrepare: vi.fn(async () => [] as string[]),
    smokePasteReport: vi.fn(async () => undefined),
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
    continueWithAgent: vi.fn(async (_p: string, chatId: string, agent: string) => {
      const c = { ...structuredClone(db.get(chatId)!), id: `CHAT-${++n}`, resumeSummaryPending: true }
      if (agent === 'claude') delete c.agent
      else {
        c.agent = agent
        c.mode = 'readOnly'
      }
      db.set(c.id, c)
      return summaryOf(c)
    }),
    areaDefaultAgents: vi.fn(async () => ({ ...cortex.defaultAgents })),
    setAreaDefaultAgent: vi.fn(async (projectId: string, agent: string | null) => {
      if (agent && agent !== 'claude') cortex.defaultAgents[projectId.toUpperCase()] = agent
      else delete cortex.defaultAgents[projectId.toUpperCase()]
      return { ...cortex.defaultAgents }
    }),
    lockStatus: vi.fn(async () => null),
    smokeChatReport: vi.fn(async () => undefined),
    listAgents: vi.fn(async () => AGENTS),
    detectAgents: vi.fn(async () => AGENTS),
    listTerminals: vi.fn(async () => ({ terminals: [] as TerminalInfo[], warning: null as string | null })),
    openTerminal: vi.fn(async (): Promise<TerminalInfo> => {
      throw { kind: 'notAvailable', message: 'no PTY in the tests' }
    }),
    reopenTerminal: vi.fn(async (): Promise<TerminalInfo> => {
      throw { kind: 'notAvailable', message: 'no PTY in the tests' }
    }),
    setTerminalMode: vi.fn(async (): Promise<TerminalInfo> => {
      throw { kind: 'notAvailable', message: 'no PTY in the tests' }
    }),
    terminalBrains: vi.fn(async () => BRAINS),
    switchTerminal: vi.fn(async (): Promise<TerminalInfo> => {
      throw { kind: 'notAvailable', message: 'no PTY in the tests' }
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
    listAttentions: vi.fn(async () => ({ attentions: attentions.filter((a) => !a.resolvedAt).map((a) => structuredClone(a)), warning: null as string | null })),
    resolveAttention: vi.fn(async (id: string, action: AttentionAction) => {
      const a = attentions.find((x) => x.id === id)
      if (!a) throw { kind: 'notFound', message: 'Attention not found.' }
      if (action !== 'ack' && !a.actions.includes(action)) throw { kind: 'conflict', message: 'Unexpected action.' }
      a.resolvedAt = '2026-12-05T11:00:00Z'
      return structuredClone(a)
    }),
    listRunning: vi.fn(async () => running.map((r) => structuredClone(r))),
    stopRunning: vi.fn(async (id: string) => {
      const i = running.findIndex((r) => r.id === id)
      if (i < 0) throw { kind: 'notFound', message: 'It is no longer running.' }
      running.splice(i, 1)
    }),
    setFocus: vi.fn(async () => undefined),
    getAppSettings: vi.fn(async () => structuredClone(full)),
    setAppSettings: vi.fn(async (patch: FullSettingsPatch) => {
      if (patch.chat && (patch.chat.inactivityTimeout < 30 || patch.chat.inactivityTimeout > 3600)) throw { kind: 'conflict', message: 'The inactivity notice goes from 30 seconds to one hour.' }
      const { sidebar2Width, ...appPatch } = patch.app ?? {}
      const app = { ...full.app, ...appPatch }
      if (sidebar2Width === null) delete app.sidebar2Width
      else if (sidebar2Width !== undefined) app.sidebar2Width = sidebar2Width
      full = {
        ...full,
        app,
        chat: patch.chat ?? full.chat,
        terminal: patch.terminal ?? full.terminal,
        agents: patch.agent ? full.agents.map((a) => (a.kind === patch.agent!.kind ? { ...a, ...patch.agent!, isDefault: false } : a)) : full.agents,
      }
      if (patch.chat) full.app = { ...full.app, chatAutoArchiveDays: patch.chat.autoArchiveDays }
      return structuredClone(full)
    }),
    listThemes: vi.fn(async () => ({ themes: [...boot.themes.filter((t) => !t.custom), ...customThemes], errors: [] as string[] })),
    pickThemeFile: vi.fn(async () => null as string | null),
    importTheme: vi.fn(async (path: string): Promise<ThemeMeta> => {
      throw { kind: 'invalidData', message: `Invalid theme (${path}): The key “id” is missing.` }
    }),
    smokeAttentionFile: vi.fn(async () => null as Attention | null),
    smokeAttentionReport: vi.fn(async () => undefined),
    knowledgeSources: vi.fn(async (projectId: string): Promise<KnowledgeSources> => {
      const memories = placeBots(projectId).map((b) => ({
        botId: b.config.id.toUpperCase(),
        botName: b.config.name,
        items: memoryFiles(b).map(([file]) => ({ ref: `memory:${b.config.id.toUpperCase()}:${file}`, kind: 'memory' as const, title: file.startsWith('istruzioni/') ? `Instructions · ${file.slice(11, -3)}` : file, detail: b.config.name })),
      }))
      const bot = projectId.startsWith('bot:')
      const history: KnowledgeEntry[] = bot
        ? []
        : [
            ...[...db.values()].filter((c) => c.projectID === projectId).map((c) => ({ ref: `chat:${c.id}`, kind: 'chat' as const, title: summaryOf(c).title, detail: 'Chat', date: c.updatedAt ?? c.createdAt })),
            ...[...sessions.values()].filter((v) => v.session.projectID === projectId).map((v) => ({ ref: `session:${v.session.id}`, kind: 'session' as const, title: v.session.title, detail: `Session · ${v.session.status}`, date: v.session.createdAt })),
          ].sort((a, b) => (b.date ?? '').localeCompare(a.date ?? ''))
      return { placeId: projectId, memories, history }
    }),
    pinsGet: vi.fn(async (projectId: string) => pinsView(projectId)),
    pinNote: vi.fn(async (projectId: string, path: string, index?: number | null) => {
      pinsWritable()
      if (projectId.startsWith('bot:')) throw { kind: 'notFound', message: 'Area not found.' }
      if (!fs.has(path)) throw { kind: 'notFound', message: `${path} is not in the area.` }
      const list = (pins.lists.get(projectId) ?? []).filter((p) => p !== path)
      list.splice(Math.min(index ?? list.length, list.length), 0, path)
      pins.lists.set(projectId, list)
      return pinsView(projectId)
    }),
    unpinNote: vi.fn(async (projectId: string, path: string) => {
      pinsWritable()
      pins.lists.set(projectId, (pins.lists.get(projectId) ?? []).filter((p) => p !== path))
      return pinsView(projectId)
    }),
    pinsReorder: vi.fn(async (projectId: string, paths: string[]) => {
      pinsWritable()
      const cur = pins.lists.get(projectId) ?? []
      if ([...cur].sort().join('\n') !== [...paths].sort().join('\n')) throw { kind: 'conflict', message: 'The pinned notes changed meanwhile: try again.' }
      pins.lists.set(projectId, [...paths])
      return pinsView(projectId)
    }),
    smokePinsDisk: vi.fn(async () => undefined),
    smokePinsReport: vi.fn(async () => undefined),
    cortexActions: vi.fn(async (chatId: string) => [...cortex.actions.values()].filter((a) => a.chatId === chatId).map((a) => structuredClone(a))),
    cortexUndo: vi.fn(async (actionId: string) => {
      const a = cortex.actions.get(actionId)
      if (!a) throw { kind: 'notFound', message: 'No such Cortex action.' }
      if (!a.undoable) throw { kind: 'conflict', message: 'This action cannot be undone.' }
      cortex.undone.push(actionId)
      const next: CortexAction = { ...a, state: 'undone', undoable: false }
      cortex.actions.set(actionId, next)
      return structuredClone(next)
    }),
    cortexConfirm: vi.fn(async (actionId: string, create: boolean) => {
      const a = cortex.actions.get(actionId)
      if (!a || a.state !== 'pending') throw { kind: 'conflict', message: 'Nothing to confirm.' }
      cortex.confirmed.push([actionId, create])
      const next: CortexAction = create ? { ...a, state: 'done', undoable: true, text: a.text.replace(/^Create/, 'Created') } : { ...a, state: 'cancelled', undoable: false }
      cortex.actions.set(actionId, next)
      return structuredClone(next)
    }),
    areaIcons: vi.fn(async () => iconList()),
    setAreaIcon: vi.fn(async (projectId: string, kind: 'emoji' | 'lucide', value: string) => {
      pinsWritable()
      icons.list.set(projectId.toUpperCase(), { projectId: projectId.toUpperCase(), kind, value, dataUrl: null })
      return iconList()
    }),
    setAreaIconImage: vi.fn(async (projectId: string, path: string) => {
      pinsWritable()
      if (!/\.(png|jpe?g)$/i.test(path)) throw { kind: 'invalidData', message: 'Only PNG and JPEG images can be used as an icon.' }
      const id = projectId.toUpperCase()
      icons.list.set(id, { projectId: id, kind: 'image', value: `${id}.png`, dataUrl: 'data:image/png;base64,iVBORw0KGgo=' })
      return iconList()
    }),
    removeAreaIcon: vi.fn(async (projectId: string) => {
      pinsWritable()
      icons.list.delete(projectId.toUpperCase())
      return iconList()
    }),
    pickIconImage: vi.fn(async () => icons.pick),
    smokeIconsImage: vi.fn(async () => [] as string[]),
    smokeIconsReport: vi.fn(async () => undefined),
    smokeResumePhase: vi.fn(async () => 0),
    smokeResumeReport: vi.fn(async () => undefined),
    cortexOffAreas: vi.fn(async () => [...cortex.off]),
    setCortexAllowed: vi.fn(async (projectId: string, allowed: boolean) => {
      cortex.off = allowed ? cortex.off.filter((id) => id !== projectId) : [...new Set([...cortex.off, projectId])].sort()
      return [...cortex.off]
    }),
    smokeCortexReport: vi.fn(async () => undefined),
    readKnowledge: vi.fn(async (projectId: string, itemRef: string): Promise<KnowledgeDoc> => {
      knowledge.reads.push(itemRef)
      const [kind, ...rest] = itemRef.split(':')
      if (kind === 'memory') {
        const [botId, file] = [rest[0], rest.slice(1).join(':')]
        const b = placeBots(projectId).find((x) => x.config.id.toUpperCase() === botId)
        const text = b && memoryFiles(b).find(([f]) => f === file)?.[1]
        if (!b || text === undefined) throw notInPlace()
        return { ref: itemRef, kind: 'memory', title: `${file} · ${b.config.name}`, text, readOnly: true, truncated: false, link: { kind: 'bot', id: b.config.id } }
      }
      if (kind === 'chat' && !projectId.startsWith('bot:')) {
        const c = db.get(rest[0])
        if (!c || c.projectID !== projectId) throw notInPlace()
        const text = c.messages.map((m) => (m.role === 'user' ? `**You** · ${m.date}\n\n${m.text}` : `**Claude** · ${m.date}\n\n${m.text}`)).join('\n\n')
        return { ref: itemRef, kind: 'chat', title: c.title, text, readOnly: true, truncated: false, link: { kind: 'chat', id: c.id } }
      }
      if (kind === 'session' && !projectId.startsWith('bot:')) {
        const v = sessions.get(rest[0])
        if (!v || v.session.projectID !== projectId) throw notInPlace()
        return { ref: itemRef, kind: 'session', title: v.session.title, text: `**Status:** ${v.session.status}\n\n## Prompt\n\n${v.session.agent?.prompt ?? ''}`, readOnly: true, truncated: false, link: { kind: 'session', id: v.session.id } }
      }
      throw { kind: 'invalidData', message: 'Invalid knowledge reference.' }
    }),
    smokeKnowledgeReport: vi.fn(async () => undefined),
    firstScreen: vi.fn(async () => undefined),
    smokePerfStats: vi.fn(async () => ({ launch: {}, areas: {} })),
    smokePerfReport: vi.fn(async () => undefined),
    searchKnowledge: vi.fn(async (q: SearchQuery) => {
      knowledge.searches.push(structuredClone(q))
      return fakeSearch(q)
    }),
    knowledgeIndexStatus: vi.fn(async () => structuredClone(knowledge.status)),
    cancelKnowledgeIndex: vi.fn(async () => {
      knowledge.status = { ...knowledge.status, state: 'cancelled' }
      return structuredClone(knowledge.status)
    }),
    resumeKnowledgeIndex: vi.fn(async () => {
      knowledge.status = { ...knowledge.status, state: 'indexing' }
      return structuredClone(knowledge.status)
    }),
    smokeSearchDropIndex: vi.fn(async () => undefined),
    smokeSearchReport: vi.fn(async () => undefined),
    smokeAskReport: vi.fn(async () => undefined),
    scanFiles: vi.fn(async (projectId: string) => fakeTree(projectId, fs, folders)),
    // T21b: the fake tree has no revision; a patch request says «reload».
    filesChanges: vi.fn(async (projectId: string): Promise<FilesPatch> => ({ projectId, revision: 0, full: true, entries: [], folders: [], removed: [], files: 0, notes: 0, truncated: false, notesTruncated: false })),
    smokeWritesStart: vi.fn(async () => undefined),
    smokeWritesStats: vi.fn(async () => ({ areas: {}, triage: { fullPasses: 0, pathPasses: 0, checks: 0 }, events: 0 })),
    smokeWritesReport: vi.fn(async () => undefined),
    readFile: vi.fn(async (_p: string, path: string) => {
      const t = fs.get(path)
      if (t === undefined) throw { kind: 'notFound', message: `“${path}” does not exist.` }
      return fakeContent(path, t)
    }),
    fileStatus: vi.fn(async (_p: string, path: string) => {
      const t = fs.get(path)
      return { exists: t !== undefined, hash: t === undefined ? null : fakeHash(t) }
    }),
    writeNote: vi.fn(async (_p: string, path: string, text: string, expected: string | null): Promise<WriteOutcome> => {
      const cur = fs.get(path)
      const base = { mtime: 0, encoding: 'utf8' as const, bom: false }
      if (expected !== null && cur === undefined) return { status: 'missing', hash: null, ...base }
      if (expected !== null && cur !== undefined && fakeHash(cur) !== expected) return { status: 'conflict', hash: fakeHash(cur), ...base }
      if (cur === text) return { status: 'unchanged', hash: fakeHash(text), ...base }
      fs.set(path, text)
      return { status: 'saved', hash: fakeHash(text), ...base }
    }),
    renamePath: vi.fn(async (_p: string, path: string, newName: string) => {
      const dir = path.includes('/') ? path.slice(0, path.lastIndexOf('/') + 1) : ''
      const ext = path.match(/\.[^./]+$/)?.[0] ?? ''
      const to = `${dir}${newName.endsWith(ext) ? newName : newName + ext}`
      if (fs.has(to)) throw { kind: 'invalidData', message: `An item called “${newName}” already exists.` }
      fs.set(to, fs.get(path) ?? '')
      fs.delete(path)
      return to
    }),
    createNote: vi.fn(async (_p: string, dir: string, _t: string, title: string, body: string) => {
      const stem = title.trim() || 'Untitled'
      let path = `${dir ? `${dir}/` : ''}${stem}.md`
      for (let n = 2; fs.has(path); n++) path = `${dir ? `${dir}/` : ''}${stem} ${n}.md`
      fs.set(path, body)
      return path
    }),
    quickOpen: vi.fn(async (_p: string, query: string, limit?: number) => fakeQuickOpen(fs, query, limit)),
    smokeFilesWrite: vi.fn(async (_p: string, path: string, text: string) => void fs.set(path, text)),
    smokeFilesContains: vi.fn(async (_p: string, path: string, needle: string) => (fs.get(path) ?? '').includes(needle)),
    smokeFilesReport: vi.fn(async () => undefined),
    filesFlushed: vi.fn(async () => undefined),
    listBots: vi.fn(async () => ({ bots: bots.map((b) => structuredClone(b)), warnings: [] as string[], paused: botsPaused })),
    getBot: vi.fn(async (id: string) => structuredClone(findBot(id))),
    botTemplates: vi.fn(async () => [{ key: 'tester', label: 'Tester', blurb: 'Prova le Sessioni.', draft: structuredClone(FAKE_DRAFT) }]),
    botDraftFromWords: vi.fn(async (text: string) => ({ ...structuredClone(FAKE_DRAFT), name: 'Aiutante', role: text })),
    botCapabilities: vi.fn(async () => structuredClone(FAKE_CAPS)),
    createBot: vi.fn(async (d: BotDraft) => {
      const v = makeBot(bots.length + 100, { name: d.name, role: d.role, group: d.group, symbol: d.symbol, color: d.color, agent: d.agent, permissionMode: d.permissionMode, memoryMode: d.memoryMode, enabledProjects: d.enabledProjects, triggers: d.triggers })
      bots.push(v)
      return structuredClone(v)
    }),
    updateBot: vi.fn(async (id: string, config: BotConfig) => {
      const b = findBot(id)
      b.config = structuredClone(config)
      return { bot: structuredClone(b), notice: null as string | null }
    }),
    botRaw: vi.fn(async (id: string) => JSON.stringify(findBot(id).config, null, 2)),
    writeBotRaw: vi.fn(async (id: string, text: string) => {
      const b = findBot(id)
      b.config = JSON.parse(text)
      return structuredClone(b)
    }),
    setBotFlags: vi.fn(async (id: string, f: { pinned?: boolean; paused?: boolean; archived?: boolean }) => {
      const b = findBot(id)
      b.config = { ...b.config, ...Object.fromEntries(Object.entries(f).filter(([, v]) => v !== undefined)) }
      if (f.archived) b.config.pinned = false
      return structuredClone(b)
    }),
    duplicateBot: vi.fn(async (id: string) => {
      const v = makeBot(bots.length + 200, { ...findBot(id).config, name: `${findBot(id).config.name} (copy)` })
      v.config.id = `D${v.config.id.slice(1)}`
      bots.push(v)
      return structuredClone(v)
    }),
    deleteBot: vi.fn(async (id: string) => {
      const b = findBot(id)
      bots.splice(bots.indexOf(b), 1)
      return `/tmp/Cestino/${b.slug} (bot Cortex)`
    }),
    setBotEnabled: vi.fn(async (botId: string, projectId: string, enabled: boolean) => {
      const b = findBot(botId)
      const rest = b.config.enabledProjects.filter((p) => p.toUpperCase() !== projectId.toUpperCase())
      b.config.enabledProjects = enabled ? [...rest, projectId] : rest
      return structuredClone(b)
    }),
    setBotsPaused: vi.fn(async (paused: boolean) => {
      botsPaused = paused
      return { bots: bots.map((b) => structuredClone(b)), warnings: [] as string[], paused }
    }),
    runBotNow: vi.fn(async () => ({ status: 'started' as const, runId: 'R1' })),
    stopBot: vi.fn(async () => undefined),
    botLogs: vi.fn(async () => [] as string[]),
    soulHistory: vi.fn(async () => [{ n: 1, savedAt: '2026-12-05T09:00:00Z', bytes: 20 }]),
    soulVersion: vi.fn(async () => '# Vecchia\n'),
    restoreSoul: vi.fn(async () => '# Vecchia\n'),
    soulProposal: vi.fn(async () => ({ rule: 'Scrivi più corto.', base: '', next: '', diff: [{ kind: 'add' as const, text: '- Scrivi più corto.' }], createdAt: '2026-12-05T09:00:00Z' })),
    applySoulProposal: vi.fn(async (id: string) => {
      findBot(id).soulProposal = false
      return '# Nuova\n'
    }),
    discardSoulProposal: vi.fn(async (id: string) => {
      findBot(id).soulProposal = false
    }),
    botMemory: vi.fn(async () => ({ text: '', bytes: 0, pending: [], recent: [], tooBig: false })),
    writeBotMemory: vi.fn(async () => ({ text: '', bytes: 0, pending: [], recent: [], tooBig: false })),
    approveMemory: vi.fn(async () => ({ text: '', bytes: 0, pending: [], recent: [], tooBig: false })),
    rejectMemory: vi.fn(async () => ({ text: '', bytes: 0, pending: [], recent: [], tooBig: false })),
    undoMemory: vi.fn(async () => ({ text: '', bytes: 0, pending: [], recent: [], tooBig: false })),
    botTasks: vi.fn(async () => ({ received: [], sent: [] })),
    assignTask: vi.fn(async (): Promise<never> => {
      throw { kind: 'notAvailable', message: 'not in the tests' }
    }),
    botProposals: vi.fn(async () => []),
    projectBotQueue: vi.fn(async (projectId: string) => queues.get(projectId) ?? { running: 0, max: 2, queued: 0 }),
    setProjectMaxBots: vi.fn(async (projectId: string, max: number) => {
      if (max < 1 || max > 10) throw { kind: 'invalidData', message: 'From 1 to 10.' }
      const q = { ...(queues.get(projectId) ?? { running: 0, max: 2, queued: 0 }), max }
      queues.set(projectId, q)
      return q
    }),
    smokeBotReport: vi.fn(async () => undefined),
    smokeWorktrees: vi.fn(async () => 0),
    smokeBotSessionReport: vi.fn(async () => undefined),
    listTriage: vi.fn(async () => triage.map((t) => structuredClone(t))),
    markTriageHandled: vi.fn(async (key: string) => {
      const t = triage.find((x) => x.key === key)
      if (!t) throw { kind: 'notFound', message: 'Triage item not found.' }
      Object.assign(t, { handled: true, handledBy: 'you', handledAt: '2026-12-07T10:00:00Z' })
    }),
    smokeChecksTriage: vi.fn(async () => undefined),
    scanAgentic: vi.fn(async (projectId: string): Promise<AgenticMap> => structuredClone(agentic.maps.get(projectId) ?? emptyMap(projectId))),
    readAgent: vi.fn(async (projectId: string, path: string): Promise<AgentDetail> => {
      const key = `${projectId}|${path}`
      const d = agentic.details.get(key)
      if (!d) throw { kind: 'notFound', message: 'This agent is no longer there.' }
      const raw = agentic.disk.get(key) ?? d.raw
      return { ...structuredClone(d), raw, hash: fakeHash(raw) }
    }),
    writeAgent: vi.fn(async (projectId: string, path: string, text: string, expectedHash: string): Promise<WriteOutcome> => {
      const key = `${projectId}|${path}`
      const cur = agentic.disk.get(key) ?? agentic.details.get(key)?.raw ?? ''
      if (fakeHash(cur) !== expectedHash) return { status: 'conflict', hash: fakeHash(cur), mtime: 0, encoding: 'utf8', bom: false }
      agentic.disk.set(key, text)
      return { status: 'saved', hash: fakeHash(text), mtime: 1, encoding: 'utf8', bom: false }
    }),
    listMarketplaces: vi.fn(async (projectId: string): Promise<MarketplacesView> => structuredClone(agentic.markets.get(projectId) ?? { marketplaces: [], settingsFile: '.claude/settings.json', settingsHash: null, warnings: [] })),
    pluginAction: vi.fn(async (projectId: string, pluginId: string, action: string): Promise<PluginActionResult> => {
      const v = agentic.markets.get(projectId)
      const p = v?.marketplaces.flatMap((m) => m.plugins).find((x) => x.id === pluginId)
      if (!v || !p) throw { kind: 'notFound', message: 'Unknown plugin.' }
      p.installed = action === 'install'
      v.settingsHash = `h${++n}`
      return { status: 'done', message: 'done', settingsHash: v.settingsHash }
    }),
    probeMcp: vi.fn(async (_p: string, serverId: string): Promise<McpProbe> => ({ serverId, ok: true, serverName: 'finto', tools: ['cerca'], message: 'Connected: 1 tool.', elapsedMs: 5 })),
    smokeAgenticReport: vi.fn(async () => undefined),
    mcpRegistry: vi.fn(async (projectId: string) =>
      structuredClone({ projectId, entries: [...[...mcp.added.values()].filter((e) => e.areas.includes(projectId)), ...derivedOf(projectId)], policy: mcp.policy, secretStore: 'memory', writable: true }),
    ),
    mcpSaveEntry: vi.fn(async (input: McpEntryInput) => {
      if (input.name.trim() === '') throw { kind: 'invalid', message: 'A name is needed.' }
      const id = input.id ?? `E1E1E1E1-0000-4000-8000-${String(mcp.added.size + 1).padStart(12, '0')}`
      const old = mcp.added.get(id)
      const entry: McpEntry = {
        id,
        name: input.name,
        source: 'added',
        transport: input.transport,
        command: input.command,
        args: input.args,
        url: input.url,
        env: rowsOf(id, input.env, old?.env ?? [], false),
        headers: rowsOf(id, input.headers, old?.headers ?? [], true),
        areas: input.areas,
        editable: true,
      }
      mcp.added.set(id, entry)
      return structuredClone(entry)
    }),
    mcpRemoveEntry: vi.fn(async (id: string) => {
      mcp.added.delete(id)
      for (const k of [...mcp.secrets.keys()]) if (k.startsWith(`${id}/`)) mcp.secrets.delete(k)
    }),
    mcpAttach: vi.fn(async (id: string, projectId: string, attached: boolean) => {
      const e = mcp.added.get(id)
      if (!e) throw { kind: 'notFound', message: 'Unknown MCP server.' }
      e.areas = attached ? [...new Set([...e.areas, projectId])] : e.areas.filter((a) => a !== projectId)
      return structuredClone(e)
    }),
    mcpTest: vi.fn(async (_p: string, id: string): Promise<McpProbe> => {
      const e = mcp.added.get(id)
      if (e) Object.assign(e, { tools: ['search', 'write'], readOnlyTools: ['search'], testedAt: '2026-12-07T10:00:00Z' })
      return { serverId: id, ok: true, serverName: 'fake', tools: ['search', 'write'], readOnlyTools: ['search'], message: 'Connected: 2 tools.', elapsedMs: 5 }
    }),
    // T21d: the test on the unsaved form; a command with «fail» in it fails (Save must stay possible).
    mcpTestDraft: vi.fn(async (_p: string, input: McpEntryInput): Promise<McpProbe> =>
      /fail/.test(input.command)
        ? { serverId: 'draft', ok: false, serverName: null, tools: [], readOnlyTools: [], message: 'The server does not start: No such file or directory (os error 2).', elapsedMs: 3 }
        : { serverId: 'draft', ok: true, serverName: 'fake', tools: ['search', 'write'], readOnlyTools: ['search'], message: 'Connected: 2 tools.', elapsedMs: 5 },
    ),
    mcpScope: vi.fn(async (agentKey: string) => scopeOf(agentKey)),
    mcpSetGrant: vi.fn(async (agentKey: string, entryId: string, enabled: boolean, readOnly: boolean) => {
      mcp.grants.set(agentKey, { ...(mcp.grants.get(agentKey) ?? {}), [entryId]: { enabled, readOnly } })
      return scopeOf(agentKey)
    }),
    mcpSetOwn: vi.fn(async (agentKey: string, entryId: string, enabled: boolean) => {
      const off = mcp.own.get(agentKey) ?? []
      mcp.own.set(agentKey, enabled ? off.filter((x) => x !== entryId) : [...off, entryId])
      return scopeOf(agentKey)
    }),
    mcpPolicy: vi.fn(async () => ({ ...mcp.policy })),
    mcpSetPolicy: vi.fn(async (policy: McpPolicy) => {
      mcp.policy = { ...policy }
      return { ...mcp.policy }
    }),
    mcpCalls: vi.fn(async (filter: McpCallFilter, limit = 100) =>
      mcp.calls
        .filter((c) => (!filter.entryId || c.entryId === filter.entryId) && (!filter.agentKind || c.agentKind === filter.agentKind) && (!filter.agentId || c.agentId === filter.agentId) && (!filter.area || c.area === filter.area))
        .slice(0, limit)
        .map((c) => ({ ...c })),
    ),
    smokeMcpReport: vi.fn(async () => undefined),
    listPipelines: vi.fn(async (projectId: string) =>
      [...pipes.views.entries()]
        .filter(([k]) => k.startsWith(`${projectId}|`))
        .map(([, v]) => ({
          id: v.id,
          name: v.pipeline?.name ?? v.id,
          goal: v.pipeline?.goal ?? '',
          path: v.path,
          steps: v.pipeline?.nodes.filter((x) => x.kind === 'step').length ?? 0,
          gates: v.pipeline?.nodes.filter((x) => x.kind === 'gate').length ?? 0,
          challenges: v.pipeline?.edges.filter((e) => e.kind === 'challenge').length ?? 0,
          lastRun: v.runs[0] ? { id: v.runs[0].id, status: v.runs[0].status, startedAt: v.runs[0].startedAt } : null,
          waiting: 0,
          error: v.error,
        })),
    ),
    loadPipeline: vi.fn(async (projectId: string, id: string): Promise<PipelineView> => structuredClone(pipeView(projectId, id))),
    loadRun: vi.fn(async (_p: string, _id: string, runId: string): Promise<RunView> => {
      const r = pipes.runs.get(runId)
      if (!r) throw { kind: 'notFound', message: 'Run not found.' }
      return structuredClone(r)
    }),
    savePipeline: vi.fn(async (projectId: string, pipeline: Pipeline, expectedHash: string | null, spec?: string | null, questions?: PipelineQuestion[] | null): Promise<SaveOutcome> => {
      const issues = pipes.issues.get(pipeline.id) ?? []
      if (issues.length) return { status: 'invalid', issues }
      const key = `${projectId}|${pipeline.id}`
      const cur = pipes.views.get(key)
      if (cur && cur.hash !== expectedHash) return { status: 'conflict', hash: cur.hash }
      const hash = fakeHash(JSON.stringify(pipeline))
      pipes.saved.push({ projectId, pipeline, expectedHash })
      pipes.views.set(key, {
        id: pipeline.id,
        path: `.cortex/pipelines/${pipeline.id}/pipeline.json`,
        pipeline,
        hash,
        error: null,
        issues: [],
        warnings: [],
        spec: cur?.spec ?? spec ?? null,
        specPath: `.cortex/pipelines/${pipeline.id}/spec.md`,
        questions: cur?.questions ?? questions ?? [],
        questionsPath: `.cortex/pipelines/${pipeline.id}/questions.md`,
        runs: cur?.runs ?? [],
        current: null,
        agents: cur?.agents ?? [],
      })
      return { status: 'saved', hash }
    }),
    validatePipeline: vi.fn(async (_p: string, pipeline: Pipeline): Promise<PipelineIssue[]> => pipes.issues.get(pipeline.id) ?? []),
    startRun: vi.fn(async (projectId: string, id: string, expectedHash: string | null, onEvent: (v: RunView) => void): Promise<RunView> => {
      const r = pipes.starts.get(id)
      if (!r) throw { kind: 'conflict', message: 'It does not start.' }
      if (expectedHash !== null && expectedHash !== pipeView(projectId, id).hash) throw { kind: 'conflict', message: 'pipeline.json changed after you opened it.' }
      pipes.runs.set(r.record.id, r)
      const v = pipeView(projectId, id)
      v.current = r
      v.runs = [r.record, ...v.runs.filter((x) => x.id !== r.record.id)]
      onEvent(structuredClone(r))
      return structuredClone(r)
    }),
    stopRun: vi.fn(async (runId: string): Promise<RunView> => {
      const r = pipes.runs.get(runId)
      if (!r) throw { kind: 'notFound', message: 'Run not found.' }
      r.record.status = 'stopped'
      r.live = false
      return structuredClone(r)
    }),
    gateDecision: vi.fn(async (runId: string, gateId: string, decision: 'approve' | 'reject'): Promise<RunView> => {
      const r = pipes.runs.get(runId)
      if (!r) throw { kind: 'notFound', message: 'Run not found.' }
      r.record.nodes[gateId] = { ...r.record.nodes[gateId], state: decision === 'approve' ? 'done' : 'rejected' }
      if (decision === 'reject') {
        r.record.status = 'failed'
        r.live = false
      }
      r.whereNow = decision === 'approve' ? 'avanti' : 'rejected'
      return structuredClone(r)
    }),
    answerQuestion: vi.fn(async (projectId: string, id: string, questionId: string, answer: string | null): Promise<PipelineQuestion[]> => {
      const v = pipeView(projectId, id)
      v.questions = v.questions.map((q) => (q.id === questionId ? { ...q, answer: answer ?? q.default, answeredAt: '2026-12-07T10:05:00.000Z' } : q))
      return structuredClone(v.questions)
    }),
    verifyNotary: vi.fn(async (_p: string, _id: string, runId: string): Promise<NotaryCheck> => structuredClone(pipes.runs.get(runId)?.check ?? { ok: true, entries: 0, brokenAt: null, problem: null })),
    inferPipeline: vi.fn(async (projectId: string, onProgress: (p: InferProgress) => void): Promise<PipelineProposal> => {
      const p = pipes.proposals.get(projectId)
      if (!p) throw { kind: 'conflict', message: 'The reading failed.' }
      p.read.forEach((path, i) => onProgress({ stage: 'reading', path, done: i + 1, total: p.read.length }))
      onProgress({ stage: 'asking' })
      onProgress({ stage: 'done' })
      return structuredClone(p)
    }),
    smokePipelineReport: vi.fn(async () => undefined),
    smokeStatesReport: vi.fn(async () => undefined),
    smokeT9Report: vi.fn(async () => undefined),
    smokeEnglishReport: vi.fn(async () => undefined),
    smokeReviewReport: vi.fn(async () => undefined),
    continueInTerminal: vi.fn(async (): Promise<TerminalInfo> => {
      throw { kind: 'notAvailable', message: 'no PTY in the tests' }
    }),
    returnToChat: vi.fn(async () => undefined),
    claudeSessionOwner: vi.fn(async () => null),
    createWorkspaceSession: vi.fn(async (projectId: string, title: string) => {
      const v = sessionView(`S${++n}`, projectId, { title, status: 'waiting' }, { agentRunning: false, diffText: null })
      sessions.set(v.session.id, v)
      return structuredClone(v)
    }),
    folderCheck: vi.fn(async (_p: string, _w: unknown): Promise<FolderCheck> => ({ path: '/tmp/x', owner: null, repository: true, dirtyFiles: 0 })),
    chatToNewSession: vi.fn(async (_p: string, chatId: string) => summaryOf(db.get(chatId)!)),
    smokeChatTerminalReport: vi.fn(async () => undefined),
    smokeTerminalModeReport: vi.fn(async () => undefined),
    updaterStatus: vi.fn(async (): Promise<UpdateView> => inertUpdateView()),
    updaterWindowShown: vi.fn(async (): Promise<UpdateView> => inertUpdateView()),
    updaterCheck: vi.fn(async (): Promise<UpdateView> => {
      throw { kind: 'notAvailable', message: 'Updates are not enabled in this build.' }
    }),
    updaterDownload: vi.fn(async (): Promise<UpdateView> => {
      throw { kind: 'notAvailable', message: 'There is no update to download.' }
    }),
    updaterCancel: vi.fn(async (): Promise<UpdateView> => inertUpdateView()),
    updaterLater: vi.fn(async (): Promise<UpdateView> => {
      throw { kind: 'notAvailable', message: 'There is no downloaded update.' }
    }),
    updaterRestartNow: vi.fn(async (): Promise<UpdateView> => {
      throw { kind: 'notAvailable', message: 'There is no downloaded update.' }
    }),
    smokeUpdatesReport: vi.fn(async () => ''),
    setTerminalAppearance: vi.fn(async () => undefined),
    smokeTerminalThemeReport: vi.fn(async () => undefined),
    loadState: vi.fn(async () => structuredClone(appState)),
    updateState: vi.fn(async (patch: AppStatePatch) => applyStatePatch(appState, patch)),
    takeLiveTerminals: vi.fn(async (_p: string) => [] as string[]),
    revealDataDir: vi.fn(async () => undefined),
    smokeRestoreFirst: vi.fn(async () => undefined),
    setNotesTabs: vi.fn(async () => undefined),
    smokeTabsReport: vi.fn(async () => undefined),
    smokeSplitReport: vi.fn(async () => undefined),
    smokeEditorReport: vi.fn(async () => undefined),
    smokeShellReport: vi.fn(async () => undefined),
    smokeUsabilityReport: vi.fn(async () => undefined),
    knowledgeSnapshotSave: vi.fn(async (input: SnapshotInput) => saveSnapshot(input)),
    knowledgeSnapshotRead: vi.fn(async (projectId: string, id: string) => {
      const s = snapshots.items.get(id)
      if (!s || s.projectId !== projectId) throw { kind: 'notFound', message: 'Snapshot not found.' }
      return structuredClone(s)
    }),
    knowledgeSnapshotDelete: vi.fn(async (_p: string, id: string) => void snapshots.items.delete(id)),
    knowledgeSnapshotMcp: vi.fn(async (projectId: string, entryId: string, snapshotId: string | null) => {
      const e = mcp.added.get(entryId)
      if (!e) throw { kind: 'notFound', message: 'This MCP server is not in the area.' }
      snapshots.mcpRuns++
      const tools = ['search', ...Array.from({ length: snapshots.mcpRuns }, (_, i) => `tool${i}`)]
      return saveSnapshot({ id: snapshotId, kind: 'mcpResult', projectId, title: `${e.name} · test result`, source: e.name, mcp: { entryId, ok: true, serverName: 'fake', tools, readOnlyTools: ['search'], message: `Connected: ${tools.length} tools.`, elapsedMs: 5 } })
    }),
    smokeRestoreReport: vi.fn(async () => undefined),
    subscribe: vi.fn(async () => () => undefined),
  } satisfies IpcClient
  return { api, db, channels, sessions, logs, attentions, running, customThemes, fs, folders, bots, agentic, pipes, realData, appState, knowledge, mcp, snapshots, triage, pins, cortex, icons, attach }
}
export function emptyMap(placeId: string): AgenticMap {
  return { placeId, root: '/tmp/x', bot: false, instructions: [], agents: [], commands: [], skills: [], hooks: [], mcp: [], plugins: [], marketplaceFile: null, pipelines: [], platforms: [], warnings: [], truncated: false, elapsedMs: 1 }
}
export const fakeApi = (boot: BootInfo = makeBoot()) => fakeBackend(boot).api

/** T35: the update view of a build without an updater key (the fake backend's default). */
export function inertUpdateView(): UpdateView {
  return {
    configured: false,
    currentVersion: '0.1.0',
    commit: 'abc1234',
    buildDate: '2026-12-14',
    unsignedUpdates: false,
    blocked: null,
    state: { kind: 'notConfigured' },
    update: null,
    recordsOnly: true,
  }
}
