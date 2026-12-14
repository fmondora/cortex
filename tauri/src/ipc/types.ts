// IPC types, written by hand to mirror the Rust structs (`serde(rename_all = "camelCase")`).
// The samples in `tauri/ipc-samples/` are read both by `cargo test` and by `src/test/ipc.test.ts`,
// which passes them to the validators below: if Rust changes shape, the TS test says so.

export type ReadonlyReason =
  | { kind: 'realDataProtected' }
  | { kind: 'otherInstance'; app: string; pid: number }
  | { kind: 'swiftAppRunning' }
  | { kind: 'notWritable' }

export type DataDirInfo = {
  path: string
  isolated: boolean
  writable: boolean
  readonlyReason: ReadonlyReason | null
}

export type Project = {
  id: string
  name: string
  rootPath: string
  dateAdded: string
  themeId: string | null
  missing: boolean
}

export type ProjectsLoad = { projects: Project[]; warning: string | null }

export type Variant = 'auto' | 'light' | 'dark'

export type Location = { kind: string; id: string }

/** Terminal rendering (Settings › Terminal): WebGL with automatic fallback, or DOM. */
export type TerminalRenderer = 'webgl' | 'dom'
/** Claude Code renderer in the terminal (bot spec §12.5). */
export type ClaudeRenderer = 'auto' | 'fullscreen' | 'classic'

export type AppSettings = {
  version: number
  themeId: string
  variant: Variant
  sidebar2Collapsed: boolean
  lastLocation: Location | null
  terminalRenderer: TerminalRenderer
  claudeRenderer: ClaudeRenderer
  /** Days without activity before Archived (0 = never). T3. */
  chatAutoArchiveDays: number
  /** T16: the Notes pane's left column (the toggle arrives in T16b). */
  notesView: NotesView
  /** T19b: the note editor's font family (`ui-monospace` by default; Settings › Appearance). */
  editorFont: string
  /** T19b: the note editor's font size in px (11–24, default 14). */
  editorFontSize: number
  /** T21c: sidebar 2's width in px (240–480); absent = the default (300). */
  sidebar2Width?: number
  /** T31b: Settings › Bots «No output limit» in minutes (0 = never); absent = 5. */
  botNoOutputMinutes?: number
}
export type NotesView = 'knowledge' | 'folders'
const isNotesView = (v: unknown): v is NotesView => v === 'knowledge' || v === 'folders'

/** `sidebar2Width: null` removes the key (back to the default width). */
export type AppSettingsPatch = Partial<Omit<AppSettings, 'version' | 'sidebar2Width'>> & { sidebar2Width?: number | null }

/** Tokens of a custom theme, validated in Rust like Swift's `DesignTokens.decode`. */
export type ColorToken = { light: string; dark: string | null; opacity: number | null }
export type FontToken = { textStyle: string | null; size: number | null; weight: string | null; uppercase: boolean | null; tracking: number | null }
export type DesignTokens = {
  id: string
  name: string
  colors: Record<string, ColorToken>
  typography: {
    family: string | null
    fallbackFamilies: string[] | null
    title: FontToken
    h1: FontToken
    h2: FontToken
    h3: FontToken
    body: FontToken
    small: FontToken
    caption: FontToken
    eyebrow: FontToken | null
  }
  spacing: number[]
  radii: { xs: number; sm: number; md: number; lg: number; pill: number }
  /** T10b: the terminal's ANSI colors (xterm keys: black … brightWhite), if the theme declares them. */
  terminal?: Record<string, ColorToken>
}

export type ThemeMeta = { id: string; name: string; custom: boolean; tokens?: DesignTokens }
export type ThemesLoad = { themes: ThemeMeta[]; errors: string[] }

export type BootInfo = {
  appVersion: string
  dataDir: DataDirInfo
  projects: ProjectsLoad
  settings: AppSettings
  settingsWarning: string | null
  themes: ThemeMeta[]
  smoke: boolean
  /** `chat`, `terminal` or `session` with `CORTEX_SMOKE=<mode>` (debug builds only). */
  smokeMode: string | null
  /** T11: dove eri rimasto (`tauri-state.json`, o la migrazione da `lastLocation`). */
  state: AppStateFile
  stateWarning: string | null
  /** T11: the data folder is under `/tmp`, `/private/tmp` or `$TMPDIR`. */
  tempDataDir: boolean
  /** T27d: the system (`windows`, `linux`); absent on macOS. Read once by `ui/platform.ts`. */
  platform?: string
}

/* ---------- T11: riparti da dove eri ---------- */

/** The same cases as `Selection`. */
export type LocationKind = 'project' | 'bot' | 'bots' | 'attention' | 'running' | 'none'
export type StateLocation = { kind: LocationKind; id?: string }
/** In points; outer position, inner size. Saved by Rust. */
export type WindowGeometry = { x: number; y: number; width: number; height: number; maximized: boolean; fullscreen: boolean }
/** The state of a project or a bot; `file` and `sideFile` relative to its folder. */
export type PlaceState = {
  pane?: string
  sidebarTab?: string
  chatID?: string
  terminalID?: string
  sessionID?: string
  file?: string
  sideFile?: string
  /** T16a: the Notes pane's tabs (paths relative to the folder, at most 30); `file` stays the active one. */
  tabs?: PlaceTabs
  /** T19a: the Knowledge pane's split layout and typed tabs (`tabs` stays the first pane's notes). */
  knowledgeLayout?: SavedLayout
  /** Terminals alive at close (written only by Rust). */
  liveTerminals?: string[]
  /** T22d: the Agents pane's page (`read`, «Read with AI», is never saved: it would start a turn). */
  agentsPage?: SavedAgentsPage
  /** T22d: the Knowledge tree's open folders (tree keys `smart:note`, `d:<folder>`); `[]` = all folded. */
  treeExpanded?: string[]
  /** T22d: the Knowledge source groups folded. */
  collapsedGroups?: string[]
  /** T22d: quick open's recent files, newest first. */
  recents?: string[]
  /** T22e: each pipeline board's zoom (percent, 25–400) and «Agents · States» view, by pipeline id. */
  pipelineViews?: Record<string, PipelineViewPrefs>
  /** T22d: a newer build's keys, kept by Rust and sent back as they are. */
  [future: string]: unknown
}
/** T22e: how a pipeline's board was left. */
export type BoardMode = 'agents' | 'states'
export type PipelineViewPrefs = { zoom?: number; mode?: BoardMode }
/** T22d: the Agents pane's page as saved. */
export type SavedAgentsPage = { type: 'map' | 'agent' | 'market' | 'pipeline'; id?: string; run?: string; node?: string; path?: string; market?: string; plugin?: string }
/** T22d: the Cortex chat was the last place (`location` keeps the last one an older build reads). */
export type CortexChatState = { open: boolean; chatID?: string }
/** T22d: Settings open at close, and its section. */
export type SettingsPaneState = { open: boolean; section?: string }
export type PlaceTabs = { items: { path: string; pinned: boolean }[]; active: number }
/** T19a: one typed tab; `ref` is the path of a note or file, an item's reference otherwise. */
export type SavedLayoutTab = { kind: string; ref: string; pinned: boolean; title?: string }
export type SavedLayoutPane = { tabs: SavedLayoutTab[]; active: number }
/** A leaf is a pane's index; a split's `ratio` is its first part's share in thousandths (100–900). */
export type SavedLayoutNode = number | { dir: 'row' | 'column'; ratio: number; a: SavedLayoutNode; b: SavedLayoutNode }
export type SavedLayout = { panes: SavedLayoutPane[]; split: SavedLayoutNode; active: number }
export type AppStateFile = {
  version: number
  window: WindowGeometry | null
  location: StateLocation | null
  projects: Record<string, PlaceState>
  bots: Record<string, PlaceState>
  cortexChat?: CortexChatState
  settingsPane?: SettingsPaneState
  /** T22d: a newer build's keys (kept by Rust). */
  [future: string]: unknown
}
/** The place and, per place (project id or `bot:<UUID>`), its whole state. */
export type AppStatePatch = { location?: StateLocation; places?: Record<string, PlaceState>; cortexChat?: CortexChatState; settingsPane?: SettingsPaneState }

export type SmokeReport = { rendered: boolean; theme: string; projects: number; missing: number }

export type CortexErrorKind = 'readOnly' | 'io' | 'invalidData' | 'notAvailable' | 'notFound' | 'conflict' | 'sessionBusy' | 'agentLimit'
const ERROR_KINDS: CortexErrorKind[] = ['readOnly', 'io', 'invalidData', 'notAvailable', 'notFound', 'conflict', 'sessionBusy', 'agentLimit']
export type CortexError = { kind: CortexErrorKind; message: string }

/* ---------- Chat (chiavi come i file Swift: projectID, claudeSessionID, …) ---------- */

/** T33: `full` = the same tools as a terminal claude (set only in the chat's mode menu, never a default). */
export type ChatMode = 'readOnly' | 'plan' | 'edit' | 'full'
export type ChatWorkspace = { sessionID?: string; path?: string; title?: string }
export type Role = 'user' | 'assistant' | 'system' | 'tool'
export type MessageStatus = 'streaming' | 'complete' | 'interrupted' | 'error'
export type DenialKind = 'denied' | 'unavailable'
export type Tool = { id: string; name: string; summary: string; isError?: boolean; resultPreview?: string; denial?: DenialKind }
export type FailureKind =
  | 'generic'
  | 'claudeNotFound'
  | 'notAuthenticated'
  | 'rateLimited'
  | 'sessionNotFound'
  | 'launch'
  | 'exitCode'
  | 'signal'
  | 'stderrOnly'
  | 'workspaceMissing'
  | 'sessionInUse'
  | 'malformedOutput'
  | 'network'
export type Failure = { lines: string[]; hint?: string; kind: FailureKind }
export type ChatPermissionDenial = { toolName: string; toolUseID: string; detail: string; kind: DenialKind }
export type NoticeState = 'pending' | 'allowed' | 'dismissed' | 'resent'
export type PermissionNotice = { denials: ChatPermissionDenial[]; state: NoticeState; added: string[] }
export type Message = {
  id: string
  role: Role
  text: string
  date: string
  status: MessageStatus
  tool?: Tool
  failure?: Failure
  permissionNotice?: PermissionNotice
  /** T10a: turn captured in the terminal by the hooks. T23b: `cortex`, a message to or from Cortex in an area or bot chat. */
  via?: 'terminal' | 'cortex'
  /** T22f: files attached to a user message (copies in the chat's attachments folder). Optional: Swift ignores it. */
  attachments?: Attachment[]
  /** T31c: who answered when the chat's agent is not Claude Code (`codex`, `qwen`, `grok`). */
  agent?: string
}
/** T22f: an attached file. Rust: `chat::attachments::Attachment`. `path` is relative to the data folder. */
export type Attachment = { name: string; path: string; size: number; mime: string }
/** T22f: what `attach_files` did. Rust: `chat::attachments::AttachOutcome`. */
export type AttachOutcome = { added: Attachment[]; refused: { name: string; reason: string }[] }
/** T10a: a stretch of the conversation spent in the terminal. */
export type TerminalSpan = { terminalID: string; startedAt: string; endedAt?: string }
export type ChatPermissions = { bash: 'off' | 'rules' | 'full'; bashRules: string[]; projectServers: boolean; mcp: 'none' | 'all' | 'allowlist'; mcpRules: string[] }
export type Conversation = {
  id: string
  projectID: string
  title: string
  claudeSessionID?: string
  sessionStarted: boolean
  createdAt: string
  updatedAt?: string
  mode: ChatMode
  workspace: ChatWorkspace
  permissions: ChatPermissions
  knownMCPServers: string[]
  model?: string
  lastTurnDirectory?: string
  archived: boolean
  resumeSummaryPending?: boolean
  workspaceLost?: boolean
  turnActive?: boolean
  lastRun?: Record<string, unknown>
  terminalSpans?: TerminalSpan[]
  /** T18d: a Knowledge › Ask chat (absent: an ordinary chat). */
  kind?: ChatKind
  /** T33b: the bot that set Full (absent: the user's choice, or not Full). */
  modeSetBy?: ModeSetBy
  /** T31c: the chat's agent for life (absent: Claude Code). */
  agent?: string
  messages: Message[]
}
/** T33b: who set a chat's Full, when it was a bot. */
export type ModeSetBy = { botID: string; name: string }
/** T18d: what kind of chat (absent on disk for ordinary chats). */
export type ChatKind = 'ask'
export type ChatTurnState = 'none' | 'running' | 'complete' | 'interrupted' | 'error'
export type ChatSummary = {
  id: string
  title: string
  workspace: ChatWorkspace
  mode: ChatMode
  createdAt: string
  updatedAt: string
  archived: boolean
  lastTurn: ChatTurnState
  preview?: string
  permissions: ChatPermissions
  knownMCPServers: string[]
  /** T10a: the chat is open in this terminal (in memory only). */
  liveTerminalId?: string
  /** T18d: a Knowledge › Ask chat. */
  kind?: ChatKind
  /** T31c: the chat's agent (absent: Claude Code). */
  agent?: string
}
export type ChatIndex = { chats: ChatSummary[]; warnings: string[] }
export type LockOwner = { kind: string; id: string; title: string }
export type TurnStatus = 'complete' | 'stopped' | 'failed' | 'interrupted'
export type ChatEvent =
  | { type: 'turnStarted'; turnId: string; chatId: string; readOnlyBecauseLocked: boolean; lockOwner: LockOwner | null; userMessageId: string | null }
  | { type: 'textDelta'; messageId: string; text: string; replace: boolean }
  | { type: 'toolStarted'; messageId: string; tool: Tool }
  | { type: 'toolFinished'; messageId: string; tool: Tool; status: MessageStatus }
  | { type: 'permissionDenied'; messageId: string; notice: PermissionNotice }
  | { type: 'stalled'; seconds: number }
  | { type: 'failed'; messageId: string; failure: Failure }
  | { type: 'finished'; status: TurnStatus }
/** T31c: `agent` = `codex`, `qwen` or `grok` (absent or `claude`: Claude Code). */
export type CreateChatOpts = { mode?: ChatMode; workspace?: ChatWorkspace; kind?: ChatKind; agent?: string }
export type PermissionGrant = { kind: 'rule'; rule: string } | { kind: 'projectServers' } | { kind: 'editMode' }
export type GrantScope = 'chat' | 'project'
export type Suggestion =
  | { kind: 'rule'; rule: string; alternative: string | null; note: string | null }
  | { kind: 'enableProjectServers'; server: string }
  | { kind: 'switchToEdit' }
  | { kind: 'alreadyAllowed'; text: string }
  | { kind: 'explain'; text: string }

/* ---------- Terminals, agents, Sessions (T2; Swift keys: projectID, claudeSessionID, …) ---------- */

export type TerminalProgram = 'shell' | 'claude' | 'codex' | 'grok' | 'qwen' | 'gemini'
export const TERMINAL_PROGRAMS: TerminalProgram[] = ['shell', 'claude', 'codex', 'grok', 'qwen', 'gemini']

/** T36: a brain of the terminal picker. `disabled`: the bundled engine probe refused it (with the reason). */
export type BrainState = 'ready' | 'needsSignIn' | 'notInstalled' | 'disabled'
/** T36: the inline fix: what to run or do (`signIn`, `install`, `why`). */
export type BrainFix = { kind: 'signIn' | 'install' | 'why'; text: string }
/** T36: a profile: `readOnly` / `plan` / `edit` / `full`, `default`, or the user's own `user:<name>`. */
export type ProfileInfo = { id: string; label: string; user: boolean }
export type BrainInfo = {
  program: TerminalProgram
  label: string
  state: BrainState
  reason: string | null
  fix: BrainFix | null
  models: string[]
  profiles: ProfileInfo[]
  defaultProfile: string
}
export type AreaDefault = { program: TerminalProgram; profile: string | null; model: string | null }
export type TerminalBrains = { brains: BrainInfo[]; areaDefault: AreaDefault | null }
/** T36: what the user picked (`null`: the area's remembered one, else the brain's default). `confirm`: the
 *  main-folder confirmation (Full: once for the area; Edit: this tab). */
export type BrainChoice = { profile?: string | null; model?: string | null; confirm?: boolean }
export type TerminalRecord = {
  id: string
  projectID: string
  title: string
  program: TerminalProgram
  workspace: ChatWorkspace
  claudeSessionID?: string
  claudeSessionUsed: boolean
  /** T10a: the bound chat (same Claude session). */
  chatID?: string
  /** T10a: why the process is gone. */
  stopReason?: StopReason
  /** T24a: Claude terminals: the mode Claude was (or will be) started in. */
  permissionMode?: ChatMode
  /** Review fix (T24a S1): Edit in the area's main folder was confirmed on this terminal's tab. */
  mainFolderWriteConfirmed?: boolean
  /** T29a: earlier Claude session ids (`/clear`, `/resume`), newest first, at most 5. Diagnosis only. */
  claudeSessionHistory?: string[]
  /** T36: the user's own profile (`user:<name>`: a Claude settings file or a Codex profile). */
  brainProfile?: string
  /** T36: the model picked for a plain Claude terminal. */
  brainModel?: string
  createdAt: string
  lastActivity: string
}
/** `restart` (T11): it was alive when Cortex closed. `resumeFailed` (T29a): neither the latest
 *  conversation nor the previous one could be resumed. */
export type StopReason = 'idle' | 'limit' | 'user' | 'exited' | 'restart' | 'resumeFailed'
export type TerminalStatus =
  | { kind: 'notStarted' }
  | { kind: 'running' }
  | { kind: 'waiting' }
  | { kind: 'exited'; code: number | null }
  | { kind: 'failed'; message: string }
export type TerminalInfo = { terminal: TerminalRecord; status: TerminalStatus; label: string; workingPath: string }
/* ---------- T25a: in-app updates ---------- */

export type UpdateState =
  | { kind: 'notConfigured' }
  | { kind: 'idle' }
  | { kind: 'checking' }
  | { kind: 'upToDate' }
  | { kind: 'available' }
  | { kind: 'downloading'; received: number; total: number | null }
  | { kind: 'refused'; message: string }
  | { kind: 'failed'; message: string }
  /** T35: downloaded, verified and kept on disk: «Restart now» / «Later». */
  | { kind: 'ready' }
  /** T35: «Later»: it installs at the next quit or launch. */
  | { kind: 'later' }
  /** T35: «Restart now»: Cortex is quitting to install it. */
  | { kind: 'installing' }
  /** T35, development builds: Restart now gave the update to the recorder; nothing installed. */
  | { kind: 'recorded' }
export type UpdateInfo = { version: string; notes: string | null }
export type UpdateView = {
  configured: boolean
  currentVersion: string
  /** T35: the short commit hash and the UTC build date of this build. */
  commit: string
  buildDate: string
  /** T35: an ad-hoc macOS build with the opt-in («Updates from GitHub (not Apple-signed)»). */
  unsignedUpdates: boolean
  /** T35: why Download is not possible here (a translocated app). */
  blocked: string | null
  state: UpdateState
  /** The update found, while there is one to install. */
  update: UpdateInfo | null
  /** Debug builds record the verified update instead of installing it. */
  recordsOnly: boolean
  /** T35c (review L1): why the last install failed (shown after the relaunch). */
  lastInstallError?: string | null
}
/** T25a smoke (debug only). */
export type UpdatesSmoke = {
  phase: 'start' | 'waited' | 'end'
  found: string | null
  tamperedRefused: boolean
  secondRefused?: boolean
  /** T35 (`cancel`): Cancel brought «Update available» back. */
  cancelled?: boolean
  /** T35: the state after the last click. */
  lastState?: string
  error: string | null
}

/** T24a smoke (debug only): what the UI saw while driving the terminal-mode smoke. */
export type TerminalModeSmoke = {
  projectId: string
  claudeId: string
  shellId: string
  chatId: string | null
  linkedChatMode: ChatMode | null
  restartMs: number
  error: string | null
}
export type TerminalsLoad = { terminals: TerminalInfo[]; warning: string | null }
export type TerminalSettings = {
  fontName: string
  fontSize: number
  scrollback: number
  optionAsMeta: boolean
  shellPath: string
  defaultProgram: TerminalProgram
  /** T10a: minutes before the pause (0 = never); absent = default (30). */
  agentIdleMinutes?: number
  /** T10a: cap on live agent terminals; absent = default (6). */
  maxLiveAgents?: number
  /** T10b: terminal colors; absent = «theme» (from the theme). */
  colors?: TerminalColorsSetting
  /** T10b: Claude uses the theme's colors (`light-ansi`/`dark-ansi`); absent = yes. */
  claudeThemeColors?: boolean
  /** T10b: marks on your lines (shell integration); absent = yes. */
  shellMarks?: boolean
  /** T11: when the project opens, what was alive at close restarts; absent = no. */
  reopenLiveTerminals?: boolean
}
export type TerminalColorsSetting = 'theme' | 'classic'
/** T10b: what the frontend tells Rust about the appearance (for Claude's theme). */
export type TerminalAppearance = { dark: boolean; accent?: string; background?: string }
export const DEFAULT_AGENT_IDLE_MINUTES = 30
export const AGENT_IDLE_RANGE: [number, number] = [5, 240]
export const DEFAULT_MAX_LIVE_AGENTS = 6
export const MAX_LIVE_AGENTS_RANGE: [number, number] = [1, 20]
export type TerminalActivityKind = 'bell' | 'silence8s' | 'exited' | 'permission' | 'promptSubmitted'
/** T10a: who keeps a Claude session alive. */
export type SessionOwner = { kind: 'chat' | 'terminal'; id: string; title: string; chatId?: string }
export type OwnerChanged = { claudeSessionId: string; owner: SessionOwner | null }
/** T10a: the state of the working folder before starting. */
export type FolderCheck = { path: string; owner: LockOwner | null; repository: boolean; dirtyFiles: number }
/** T10a: evento `agent-paused`. */
export type PausedNotice = { terminalId: string; projectId: string; title: string; reason: StopReason; idleMinutes: number }

export type AgentKind = 'claude' | 'codex' | 'qwen' | 'gemini' | 'grok' | 'custom'
export type Detection = { state: 'available'; path: string; version: string | null; timedOut: boolean } | { state: 'unavailable'; reason: string }
export type AgentInfo = { kind: AgentKind; name: string; executable: string; canContinue: boolean; dangerous: string[]; detection: Detection | null }

export type SessionStatus = 'running' | 'waiting' | 'completed' | 'failed' | 'interrupted'
export type Turn = { prompt: string; isFollowUp: boolean; startedAt?: string; endedAt?: string; exitCode?: number; signal?: number }
export type AgentRun = {
  provider: AgentKind
  providerName: string
  prompt: string
  logPath: string
  turns: Turn[]
  exitCode?: number
  signal?: number
  startedAt?: string
  endedAt?: string
}
export type WorktreeSession = {
  id: string
  projectID: string
  title: string
  slug: string
  branch: string
  baseBranch: string
  repositoryPath: string
  worktreePath: string
  createdAt: string
  status: SessionStatus
  completedAt?: string
  mergeCommit?: string
  agent?: AgentRun
}
export type SessionView = {
  session: WorktreeSession
  agentRunning: boolean
  busy: boolean
  missingWorktree: boolean
  failureLines: string[]
  diffText: string | null
}
export type SessionsLoad = { sessions: SessionView[]; repository: boolean; warning: string | null }
export type DiffLineKind = 'ctx' | 'add' | 'del'
export type DiffLine = { kind: DiffLineKind; text: string }
export type Hunk = { header: string; oldStart: number; newStart: number; lines: DiffLine[] }
export type FileChange = 'modified' | 'added' | 'deleted'
export type DiffFile = { path: string; change: FileChange; added: number | null; removed: number | null; binary: boolean; hunks: Hunk[]; truncated: boolean }
export type SessionDiff = { files: DiffFile[]; added: number; removed: number; text: string }
export type SessionLogEvent = { kind: 'log'; text: string } | { kind: 'finished'; session: SessionView }
export type ApproveResult = { session: SessionView; mergeCommit: string; warning: string | null }

/* ---------- Validators (small, no dependencies) ---------- */

type Obj = Record<string, unknown>
const isObj = (v: unknown): v is Obj => typeof v === 'object' && v !== null && !Array.isArray(v)
const isStr = (v: unknown): v is string => typeof v === 'string'
const isBool = (v: unknown): v is boolean => typeof v === 'boolean'
const isNum = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v)
const orNull = <T>(f: (v: unknown) => v is T) => (v: unknown): v is T | null => v === null || f(v)
/** The keys must be exactly these: no extra or missing fields. */
const keys = (v: Obj, ks: string[]) => Object.keys(v).length === ks.length && ks.every((k) => k in v)
/** Only allowed keys, the required ones present. */
const only = (v: Obj, required: string[], optional: string[] = []) => required.every((k) => k in v) && Object.keys(v).every((k) => required.includes(k) || optional.includes(k))

export function isReadonlyReason(v: unknown): v is ReadonlyReason {
  if (!isObj(v)) return false
  switch (v.kind) {
    case 'realDataProtected':
    case 'swiftAppRunning':
    case 'notWritable':
      return keys(v, ['kind'])
    case 'otherInstance':
      return keys(v, ['kind', 'app', 'pid']) && isStr(v.app) && isNum(v.pid)
    default:
      return false
  }
}

/* ---------- T8: handover to the real data ---------- */

export type WriteMarker = { version: number; enabled: boolean; enabledAt: string; backup: string; verifiedFiles: number }
export type WriteSource = 'env' | 'passaggio'
/** State of the «Write to real data» switch (Settings › Data). */
export type RealDataStatus = {
  isolated: boolean
  source: WriteSource | null
  marker: WriteMarker | null
  backupExists: boolean
  enableCommand: string
}

export function isWriteMarker(v: unknown): v is WriteMarker {
  return isObj(v) && keys(v, ['version', 'enabled', 'enabledAt', 'backup', 'verifiedFiles']) && isNum(v.version) && isBool(v.enabled) && isStr(v.enabledAt) && isStr(v.backup) && isNum(v.verifiedFiles)
}

export function isRealDataStatus(v: unknown): v is RealDataStatus {
  return (
    isObj(v) &&
    keys(v, ['isolated', 'source', 'marker', 'backupExists', 'enableCommand']) &&
    isBool(v.isolated) &&
    (v.source === null || v.source === 'env' || v.source === 'passaggio') &&
    orNull(isWriteMarker)(v.marker) &&
    isBool(v.backupExists) &&
    isStr(v.enableCommand)
  )
}

export function isDataDirInfo(v: unknown): v is DataDirInfo {
  return (
    isObj(v) &&
    keys(v, ['path', 'isolated', 'writable', 'readonlyReason']) &&
    isStr(v.path) &&
    isBool(v.isolated) &&
    isBool(v.writable) &&
    orNull(isReadonlyReason)(v.readonlyReason)
  )
}

export function isProject(v: unknown): v is Project {
  return (
    isObj(v) &&
    keys(v, ['id', 'name', 'rootPath', 'dateAdded', 'themeId', 'missing']) &&
    isStr(v.id) &&
    isStr(v.name) &&
    isStr(v.rootPath) &&
    isStr(v.dateAdded) &&
    orNull(isStr)(v.themeId) &&
    isBool(v.missing)
  )
}

export function isProjectsLoad(v: unknown): v is ProjectsLoad {
  return isObj(v) && keys(v, ['projects', 'warning']) && Array.isArray(v.projects) && v.projects.every(isProject) && orNull(isStr)(v.warning)
}

const isVariant = (v: unknown): v is Variant => v === 'auto' || v === 'light' || v === 'dark'
const isTerminalRenderer = (v: unknown): v is TerminalRenderer => v === 'webgl' || v === 'dom'
const isClaudeRenderer = (v: unknown): v is ClaudeRenderer => v === 'auto' || v === 'fullscreen' || v === 'classic'
const isLocation = (v: unknown): v is Location => isObj(v) && keys(v, ['kind', 'id']) && isStr(v.kind) && isStr(v.id)

export function isAppSettings(v: unknown): v is AppSettings {
  return (
    isObj(v) &&
    only(v, ['version', 'themeId', 'variant', 'sidebar2Collapsed', 'lastLocation', 'terminalRenderer', 'claudeRenderer', 'chatAutoArchiveDays', 'notesView', 'editorFont', 'editorFontSize'], ['sidebar2Width', 'botNoOutputMinutes']) &&
    (!('sidebar2Width' in v) || isNum(v.sidebar2Width)) &&
    (!('botNoOutputMinutes' in v) || isNum(v.botNoOutputMinutes)) &&
    isNum(v.version) &&
    isStr(v.editorFont) &&
    isNum(v.editorFontSize) &&
    isNotesView(v.notesView) &&
    isNum(v.chatAutoArchiveDays) &&
    isStr(v.themeId) &&
    isVariant(v.variant) &&
    isBool(v.sidebar2Collapsed) &&
    orNull(isLocation)(v.lastLocation) &&
    isTerminalRenderer(v.terminalRenderer) &&
    isClaudeRenderer(v.claudeRenderer)
  )
}

export function isAppSettingsPatch(v: unknown): v is AppSettingsPatch {
  if (!isObj(v)) return false
  const allowed = ['themeId', 'variant', 'sidebar2Collapsed', 'lastLocation', 'terminalRenderer', 'claudeRenderer', 'chatAutoArchiveDays', 'notesView', 'editorFont', 'editorFontSize', 'sidebar2Width', 'botNoOutputMinutes']
  return (
    (!('botNoOutputMinutes' in v) || isNum(v.botNoOutputMinutes)) &&
    Object.keys(v).every((k) => allowed.includes(k)) &&
    (!('sidebar2Width' in v) || orNull(isNum)(v.sidebar2Width)) &&
    (!('editorFont' in v) || isStr(v.editorFont)) &&
    (!('editorFontSize' in v) || isNum(v.editorFontSize)) &&
    (!('notesView' in v) || isNotesView(v.notesView)) &&
    (!('terminalRenderer' in v) || isTerminalRenderer(v.terminalRenderer)) &&
    (!('claudeRenderer' in v) || isClaudeRenderer(v.claudeRenderer)) &&
    (!('themeId' in v) || isStr(v.themeId)) &&
    (!('variant' in v) || isVariant(v.variant)) &&
    (!('sidebar2Collapsed' in v) || isBool(v.sidebar2Collapsed)) &&
    (!('lastLocation' in v) || orNull(isLocation)(v.lastLocation))
  )
}

const isColorToken = (v: unknown): v is ColorToken => isObj(v) && keys(v, ['light', 'dark', 'opacity']) && isStr(v.light) && orNull(isStr)(v.dark) && orNull(isNum)(v.opacity)
const isFontToken = (v: unknown): v is FontToken =>
  isObj(v) && keys(v, ['textStyle', 'size', 'weight', 'uppercase', 'tracking']) && orNull(isStr)(v.textStyle) && orNull(isNum)(v.size) && orNull(isStr)(v.weight) && orNull(isBool)(v.uppercase) && orNull(isNum)(v.tracking)
const ROLES = ['title', 'h1', 'h2', 'h3', 'body', 'small', 'caption'] as const
export function isDesignTokens(v: unknown): v is DesignTokens {
  if (!isObj(v) || !only(v, ['id', 'name', 'colors', 'typography', 'spacing', 'radii'], ['terminal']) || !isStr(v.id) || !isStr(v.name)) return false
  if (v.terminal !== undefined && !(isObj(v.terminal) && Object.values(v.terminal).every(isColorToken))) return false
  const t = v.typography
  const r = v.radii
  return (
    isObj(v.colors) &&
    Object.values(v.colors).every(isColorToken) &&
    isObj(t) &&
    keys(t, ['family', 'fallbackFamilies', ...ROLES, 'eyebrow']) &&
    orNull(isStr)(t.family) &&
    (t.fallbackFamilies === null || (Array.isArray(t.fallbackFamilies) && t.fallbackFamilies.every(isStr))) &&
    ROLES.every((k) => isFontToken(t[k])) &&
    orNull(isFontToken)(t.eyebrow) &&
    Array.isArray(v.spacing) &&
    v.spacing.every(isNum) &&
    isObj(r) &&
    keys(r, ['xs', 'sm', 'md', 'lg', 'pill']) &&
    Object.values(r).every(isNum)
  )
}
const isThemeMeta = (v: unknown): v is ThemeMeta =>
  isObj(v) && only(v, ['id', 'name', 'custom'], ['tokens']) && isStr(v.id) && isStr(v.name) && isBool(v.custom) && (v.tokens === undefined || isDesignTokens(v.tokens))
export const isThemesLoad = (v: unknown): v is ThemesLoad => isObj(v) && keys(v, ['themes', 'errors']) && Array.isArray(v.themes) && v.themes.every(isThemeMeta) && Array.isArray(v.errors) && v.errors.every(isStr)

const LOCATION_KINDS: LocationKind[] = ['project', 'bot', 'bots', 'attention', 'running', 'none']
export const isStateLocation = (v: unknown): v is StateLocation =>
  isObj(v) && only(v, ['kind'], ['id']) && LOCATION_KINDS.includes(v.kind as LocationKind) && (v.id === undefined || isStr(v.id))
export const isWindowGeometry = (v: unknown): v is WindowGeometry =>
  isObj(v) && keys(v, ['x', 'y', 'width', 'height', 'maximized', 'fullscreen']) && isNum(v.x) && isNum(v.y) && isNum(v.width) && isNum(v.height) && isBool(v.maximized) && isBool(v.fullscreen)
const PLACE_STR_KEYS = ['pane', 'sidebarTab', 'chatID', 'terminalID', 'sessionID', 'file', 'sideFile']
const isPlaceTabs = (v: unknown): v is PlaceTabs =>
  isObj(v) &&
  keys(v, ['items', 'active']) &&
  isNum(v.active) &&
  Array.isArray(v.items) &&
  v.items.every((t) => isObj(t) && keys(t, ['path', 'pinned']) && isStr(t.path) && isBool(t.pinned))
const isLayoutTab = (t: unknown): t is SavedLayoutTab => isObj(t) && only(t, ['kind', 'ref', 'pinned'], ['title']) && isStr(t.kind) && isStr(t.ref) && isBool(t.pinned) && (t.title === undefined || isStr(t.title))
const isLayoutNode = (n: unknown, depth = 0): n is SavedLayoutNode =>
  isNum(n) || (depth < 4 && isObj(n) && keys(n, ['dir', 'ratio', 'a', 'b']) && (n.dir === 'row' || n.dir === 'column') && isNum(n.ratio) && isLayoutNode(n.a, depth + 1) && isLayoutNode(n.b, depth + 1))
export const isSavedLayout = (v: unknown): v is SavedLayout =>
  isObj(v) &&
  keys(v, ['panes', 'split', 'active']) &&
  isNum(v.active) &&
  isLayoutNode(v.split) &&
  Array.isArray(v.panes) &&
  v.panes.every((p) => isObj(p) && keys(p, ['tabs', 'active']) && isNum(p.active) && Array.isArray(p.tabs) && p.tabs.every(isLayoutTab))
const isStrList = (v: unknown) => Array.isArray(v) && v.every(isStr)
const AGENTS_PAGES = ['map', 'agent', 'market', 'pipeline']
export const isSavedAgentsPage = (v: unknown): v is SavedAgentsPage =>
  isObj(v) && only(v, ['type'], ['id', 'run', 'node', 'path', 'market', 'plugin']) && AGENTS_PAGES.includes(v.type as string) && ['id', 'run', 'node', 'path', 'market', 'plugin'].every((k) => v[k] === undefined || isStr(v[k]))
export const isCortexChatState = (v: unknown): v is CortexChatState => isObj(v) && only(v, ['open'], ['chatID']) && isBool(v.open) && (v.chatID === undefined || isStr(v.chatID))
export const isSettingsPaneState = (v: unknown): v is SettingsPaneState => isObj(v) && only(v, ['open'], ['section']) && isBool(v.open) && (v.section === undefined || isStr(v.section))
/** T22d: the known keys are checked; a newer build's keys (kept by Rust) are allowed. */
export const isPlaceState = (v: unknown): v is PlaceState =>
  isObj(v) &&
  PLACE_STR_KEYS.every((k) => v[k] === undefined || isStr(v[k])) &&
  (v.tabs === undefined || isPlaceTabs(v.tabs)) &&
  (v.knowledgeLayout === undefined || isSavedLayout(v.knowledgeLayout)) &&
  (v.liveTerminals === undefined || isStrList(v.liveTerminals)) &&
  (v.agentsPage === undefined || isSavedAgentsPage(v.agentsPage)) &&
  (v.treeExpanded === undefined || isStrList(v.treeExpanded)) &&
  (v.collapsedGroups === undefined || isStrList(v.collapsedGroups)) &&
  (v.recents === undefined || isStrList(v.recents)) &&
  (v.pipelineViews === undefined || (isObj(v.pipelineViews) && Object.values(v.pipelineViews).every(isPipelineViewPrefs)))
export const isPipelineViewPrefs = (v: unknown): v is PipelineViewPrefs =>
  isObj(v) && only(v, [], ['zoom', 'mode']) && (v.zoom === undefined || isNum(v.zoom)) && (v.mode === undefined || v.mode === 'agents' || v.mode === 'states')
const isPlaces = (v: unknown): v is Record<string, PlaceState> => isObj(v) && Object.values(v).every(isPlaceState)
export const isAppStateFile = (v: unknown): v is AppStateFile =>
  isObj(v) &&
  only(v, ['version', 'window', 'location', 'projects', 'bots'], Object.keys(v)) &&
  isNum(v.version) &&
  orNull(isWindowGeometry)(v.window) &&
  orNull(isStateLocation)(v.location) &&
  isPlaces(v.projects) &&
  isPlaces(v.bots) &&
  (v.cortexChat === undefined || isCortexChatState(v.cortexChat)) &&
  (v.settingsPane === undefined || isSettingsPaneState(v.settingsPane))
export const isAppStatePatch = (v: unknown): v is AppStatePatch =>
  isObj(v) &&
  only(v, [], ['location', 'places', 'cortexChat', 'settingsPane']) &&
  (v.location === undefined || isStateLocation(v.location)) &&
  (v.places === undefined || isPlaces(v.places)) &&
  (v.cortexChat === undefined || isCortexChatState(v.cortexChat)) &&
  (v.settingsPane === undefined || isSettingsPaneState(v.settingsPane))

export function isBootInfo(v: unknown): v is BootInfo {
  return (
    isObj(v) &&
    only(v, ['appVersion', 'dataDir', 'projects', 'settings', 'settingsWarning', 'themes', 'smoke', 'smokeMode', 'state', 'stateWarning', 'tempDataDir'], ['platform']) &&
    (v.platform === undefined || isStr(v.platform)) &&
    isAppStateFile(v.state) &&
    orNull(isStr)(v.stateWarning) &&
    isBool(v.tempDataDir) &&
    isStr(v.appVersion) &&
    isDataDirInfo(v.dataDir) &&
    isProjectsLoad(v.projects) &&
    isAppSettings(v.settings) &&
    orNull(isStr)(v.settingsWarning) &&
    Array.isArray(v.themes) &&
    v.themes.every(isThemeMeta) &&
    isBool(v.smoke) &&
    orNull(isStr)(v.smokeMode)
  )
}

export function isSmokeReport(v: unknown): v is SmokeReport {
  return isObj(v) && keys(v, ['rendered', 'theme', 'projects', 'missing']) && isBool(v.rendered) && isStr(v.theme) && isNum(v.projects) && isNum(v.missing)
}

export function isCortexError(v: unknown): v is CortexError {
  return isObj(v) && keys(v, ['kind', 'message']) && ERROR_KINDS.includes(v.kind as CortexErrorKind) && isStr(v.message)
}

/* ---------- Chat: shape validators for the shared samples ---------- */

const oneOf = <T extends string>(...xs: T[]) => (v: unknown): v is T => typeof v === 'string' && (xs as string[]).includes(v)
const isRole = oneOf<Role>('user', 'assistant', 'system', 'tool')
const isStatus = oneOf<MessageStatus>('streaming', 'complete', 'interrupted', 'error')
const isMode = oneOf<ChatMode>('readOnly', 'plan', 'edit', 'full')
const isFailureKind = oneOf<FailureKind>('generic', 'claudeNotFound', 'notAuthenticated', 'rateLimited', 'sessionNotFound', 'launch', 'exitCode', 'signal', 'stderrOnly', 'workspaceMissing', 'sessionInUse', 'malformedOutput', 'network')
const isStrArray = (v: unknown): v is string[] => Array.isArray(v) && v.every(isStr)
const isTool = (v: unknown): v is Tool => isObj(v) && only(v, ['id', 'name', 'summary'], ['isError', 'resultPreview', 'denial']) && isStr(v.id) && isStr(v.name) && isStr(v.summary)
const isFailure = (v: unknown): v is Failure => isObj(v) && only(v, ['lines', 'kind'], ['hint']) && isStrArray(v.lines) && isFailureKind(v.kind)
const isNotice = (v: unknown): v is PermissionNotice =>
  isObj(v) &&
  keys(v, ['denials', 'state', 'added']) &&
  Array.isArray(v.denials) &&
  v.denials.every((d) => isObj(d) && keys(d, ['toolName', 'toolUseID', 'detail', 'kind'])) &&
  oneOf<NoticeState>('pending', 'allowed', 'dismissed', 'resent')(v.state) &&
  isStrArray(v.added)
const isWorkspace = (v: unknown): v is ChatWorkspace => isObj(v) && only(v, [], ['sessionID', 'path', 'title'])
const isTerminalSpan = (v: unknown): v is TerminalSpan =>
  isObj(v) && only(v, ['terminalID', 'startedAt'], ['endedAt']) && isStr(v.terminalID) && isStr(v.startedAt) && (v.endedAt === undefined || isStr(v.endedAt))
const isPermissions = (v: unknown): v is ChatPermissions => isObj(v) && keys(v, ['bash', 'bashRules', 'projectServers', 'mcp', 'mcpRules'])

export const isAttachment = (v: unknown): v is Attachment =>
  isObj(v) && keys(v, ['name', 'path', 'size', 'mime']) && isStr(v.name) && isStr(v.path) && isNum(v.size) && isStr(v.mime)
export const isAttachOutcome = (v: unknown): v is AttachOutcome =>
  isObj(v) &&
  keys(v, ['added', 'refused']) &&
  Array.isArray(v.added) &&
  v.added.every(isAttachment) &&
  Array.isArray(v.refused) &&
  v.refused.every((r) => isObj(r) && keys(r, ['name', 'reason']) && isStr(r.name) && isStr(r.reason))

export const isMessage = (v: unknown): v is Message =>
  isObj(v) &&
  only(v, ['id', 'role', 'text', 'date', 'status'], ['tool', 'failure', 'permissionNotice', 'via', 'attachments', 'agent']) &&
  (v.agent === undefined || isStr(v.agent)) &&
  (v.attachments === undefined || (Array.isArray(v.attachments) && v.attachments.every(isAttachment))) &&
  (v.via === undefined || v.via === 'terminal' || v.via === 'cortex') &&
  isStr(v.id) &&
  isRole(v.role) &&
  isStr(v.text) &&
  isStatus(v.status) &&
  (v.tool === undefined || isTool(v.tool)) &&
  (v.failure === undefined || isFailure(v.failure)) &&
  (v.permissionNotice === undefined || isNotice(v.permissionNotice))

export const isConversation = (v: unknown): v is Conversation =>
  isObj(v) &&
  only(
    v,
    ['id', 'projectID', 'title', 'sessionStarted', 'createdAt', 'mode', 'workspace', 'permissions', 'knownMCPServers', 'messages'],
    ['claudeSessionID', 'updatedAt', 'model', 'lastTurnDirectory', 'archived', 'resumeSummaryPending', 'workspaceLost', 'turnActive', 'lastRun', 'terminalSpans', 'kind', 'modeSetBy', 'agent'],
  ) &&
  (v.agent === undefined || isStr(v.agent)) &&
  (v.kind === undefined || v.kind === 'ask') &&
  (v.modeSetBy === undefined || (isObj(v.modeSetBy) && isStr(v.modeSetBy.botID) && isStr(v.modeSetBy.name))) &&
  (v.terminalSpans === undefined || (Array.isArray(v.terminalSpans) && v.terminalSpans.every(isTerminalSpan))) &&
  isMode(v.mode) &&
  isWorkspace(v.workspace) &&
  isPermissions(v.permissions) &&
  Array.isArray(v.messages) &&
  v.messages.every(isMessage)

export const isChatSummary = (v: unknown): v is ChatSummary =>
  isObj(v) &&
  only(v, ['id', 'title', 'workspace', 'mode', 'createdAt', 'updatedAt', 'archived', 'lastTurn', 'permissions', 'knownMCPServers'], ['preview', 'liveTerminalId', 'kind', 'agent']) &&
  (v.agent === undefined || isStr(v.agent)) &&
  (v.kind === undefined || v.kind === 'ask') &&
  (v.liveTerminalId === undefined || isStr(v.liveTerminalId)) &&
  isStr(v.id) &&
  isMode(v.mode) &&
  isWorkspace(v.workspace) &&
  isBool(v.archived) &&
  oneOf<ChatTurnState>('none', 'running', 'complete', 'interrupted', 'error')(v.lastTurn)

export const isChatIndex = (v: unknown): v is ChatIndex => isObj(v) && keys(v, ['chats', 'warnings']) && Array.isArray(v.chats) && v.chats.every(isChatSummary) && isStrArray(v.warnings)

export function isChatEvent(v: unknown): v is ChatEvent {
  if (!isObj(v)) return false
  switch (v.type) {
    case 'turnStarted':
      return keys(v, ['type', 'turnId', 'chatId', 'readOnlyBecauseLocked', 'lockOwner', 'userMessageId']) && isBool(v.readOnlyBecauseLocked) && orNull(isStr)(v.userMessageId)
    case 'textDelta':
      return keys(v, ['type', 'messageId', 'text', 'replace']) && isStr(v.text) && isBool(v.replace)
    case 'toolStarted':
      return keys(v, ['type', 'messageId', 'tool']) && isTool(v.tool)
    case 'toolFinished':
      return keys(v, ['type', 'messageId', 'tool', 'status']) && isTool(v.tool) && isStatus(v.status)
    case 'permissionDenied':
      return keys(v, ['type', 'messageId', 'notice']) && isNotice(v.notice)
    case 'stalled':
      return keys(v, ['type', 'seconds']) && isNum(v.seconds)
    case 'failed':
      return keys(v, ['type', 'messageId', 'failure']) && isFailure(v.failure)
    case 'finished':
      return keys(v, ['type', 'status']) && oneOf<TurnStatus>('complete', 'stopped', 'failed', 'interrupted')(v.status)
    default:
      return false
  }
}

/* ---------- T2: shape validators for the shared samples ---------- */

const isProgram = oneOf<TerminalProgram>(...TERMINAL_PROGRAMS)
const isStopReason = oneOf<StopReason>('idle', 'limit', 'user', 'exited', 'restart', 'resumeFailed')
const isAgentKind = oneOf<AgentKind>('claude', 'codex', 'qwen', 'gemini', 'grok', 'custom')

export const isTerminalRecord = (v: unknown): v is TerminalRecord =>
  isObj(v) &&
  only(v, ['id', 'projectID', 'title', 'program', 'workspace', 'claudeSessionUsed', 'createdAt', 'lastActivity'], ['claudeSessionID', 'chatID', 'stopReason', 'permissionMode', 'mainFolderWriteConfirmed', 'claudeSessionHistory', 'brainProfile', 'brainModel']) &&
  (v.brainProfile === undefined || isStr(v.brainProfile)) &&
  (v.brainModel === undefined || isStr(v.brainModel)) &&
  (v.claudeSessionHistory === undefined || (Array.isArray(v.claudeSessionHistory) && v.claudeSessionHistory.every(isStr))) &&
  (v.chatID === undefined || isStr(v.chatID)) &&
  (v.mainFolderWriteConfirmed === undefined || typeof v.mainFolderWriteConfirmed === 'boolean') &&
  (v.permissionMode === undefined || v.permissionMode === 'readOnly' || v.permissionMode === 'plan' || v.permissionMode === 'edit' || v.permissionMode === 'full') &&
  (v.stopReason === undefined || isStopReason(v.stopReason)) &&
  isStr(v.id) &&
  isStr(v.projectID) &&
  isStr(v.title) &&
  isProgram(v.program) &&
  isWorkspace(v.workspace) &&
  isBool(v.claudeSessionUsed)

export function isTerminalStatus(v: unknown): v is TerminalStatus {
  if (!isObj(v)) return false
  switch (v.kind) {
    case 'notStarted':
    case 'running':
    case 'waiting':
      return keys(v, ['kind'])
    case 'exited':
      return keys(v, ['kind', 'code']) && orNull(isNum)(v.code)
    case 'failed':
      return keys(v, ['kind', 'message']) && isStr(v.message)
    default:
      return false
  }
}

export const isTerminalInfo = (v: unknown): v is TerminalInfo =>
  isObj(v) && keys(v, ['terminal', 'status', 'label', 'workingPath']) && isTerminalRecord(v.terminal) && isTerminalStatus(v.status) && isStr(v.label) && isStr(v.workingPath)

export const isTerminalsLoad = (v: unknown): v is TerminalsLoad =>
  isObj(v) && keys(v, ['terminals', 'warning']) && Array.isArray(v.terminals) && v.terminals.every(isTerminalInfo) && orNull(isStr)(v.warning)

export const isTerminalSettings = (v: unknown): v is TerminalSettings =>
  isObj(v) &&
  only(v, ['fontName', 'fontSize', 'scrollback', 'optionAsMeta', 'shellPath', 'defaultProgram'], ['agentIdleMinutes', 'maxLiveAgents', 'colors', 'claudeThemeColors', 'shellMarks', 'reopenLiveTerminals']) &&
  (v.reopenLiveTerminals === undefined || isBool(v.reopenLiveTerminals)) &&
  (v.agentIdleMinutes === undefined || isNum(v.agentIdleMinutes)) &&
  (v.colors === undefined || v.colors === 'theme' || v.colors === 'classic') &&
  (v.claudeThemeColors === undefined || isBool(v.claudeThemeColors)) &&
  (v.shellMarks === undefined || isBool(v.shellMarks)) &&
  (v.maxLiveAgents === undefined || isNum(v.maxLiveAgents)) &&
  isStr(v.fontName) &&
  isNum(v.fontSize) &&
  isNum(v.scrollback) &&
  isBool(v.optionAsMeta) &&
  isStr(v.shellPath) &&
  isProgram(v.defaultProgram)

const isDetection = (v: unknown): v is Detection =>
  isObj(v) &&
  ((v.state === 'available' && keys(v, ['state', 'path', 'version', 'timedOut']) && isStr(v.path) && orNull(isStr)(v.version) && isBool(v.timedOut)) ||
    (v.state === 'unavailable' && keys(v, ['state', 'reason']) && isStr(v.reason)))

export const isAgentInfo = (v: unknown): v is AgentInfo =>
  isObj(v) &&
  keys(v, ['kind', 'name', 'executable', 'canContinue', 'dangerous', 'detection']) &&
  isAgentKind(v.kind) &&
  isStr(v.name) &&
  isStr(v.executable) &&
  isBool(v.canContinue) &&
  isStrArray(v.dangerous) &&
  orNull(isDetection)(v.detection)

const isSessionStatus = oneOf<SessionStatus>('running', 'waiting', 'completed', 'failed', 'interrupted')
const isTurn = (v: unknown): v is Turn => isObj(v) && only(v, ['prompt', 'isFollowUp'], ['startedAt', 'endedAt', 'exitCode', 'signal']) && isStr(v.prompt) && isBool(v.isFollowUp)
const isAgentRun = (v: unknown): v is AgentRun =>
  isObj(v) &&
  only(v, ['provider', 'providerName', 'prompt', 'logPath', 'turns'], ['exitCode', 'signal', 'startedAt', 'endedAt']) &&
  isAgentKind(v.provider) &&
  isStr(v.providerName) &&
  Array.isArray(v.turns) &&
  v.turns.length > 0 &&
  v.turns.every(isTurn)

export const isWorktreeSession = (v: unknown): v is WorktreeSession =>
  isObj(v) &&
  only(v, ['id', 'projectID', 'title', 'slug', 'branch', 'baseBranch', 'repositoryPath', 'worktreePath', 'createdAt', 'status'], ['completedAt', 'mergeCommit', 'agent']) &&
  isStr(v.id) &&
  isStr(v.branch) &&
  isSessionStatus(v.status) &&
  (v.agent === undefined || isAgentRun(v.agent))

export const isSessionView = (v: unknown): v is SessionView =>
  isObj(v) &&
  keys(v, ['session', 'agentRunning', 'busy', 'missingWorktree', 'failureLines', 'diffText']) &&
  isWorktreeSession(v.session) &&
  isBool(v.agentRunning) &&
  isBool(v.busy) &&
  isBool(v.missingWorktree) &&
  isStrArray(v.failureLines) &&
  orNull(isStr)(v.diffText)

export const isSessionsLoad = (v: unknown): v is SessionsLoad =>
  isObj(v) && keys(v, ['sessions', 'repository', 'warning']) && Array.isArray(v.sessions) && v.sessions.every(isSessionView) && isBool(v.repository) && orNull(isStr)(v.warning)

const isDiffLine = (v: unknown): v is DiffLine => isObj(v) && keys(v, ['kind', 'text']) && oneOf<DiffLineKind>('ctx', 'add', 'del')(v.kind) && isStr(v.text)
const isHunk = (v: unknown): v is Hunk => isObj(v) && keys(v, ['header', 'oldStart', 'newStart', 'lines']) && isStr(v.header) && isNum(v.oldStart) && isNum(v.newStart) && Array.isArray(v.lines) && v.lines.every(isDiffLine)
const isDiffFile = (v: unknown): v is DiffFile =>
  isObj(v) &&
  keys(v, ['path', 'change', 'added', 'removed', 'binary', 'hunks', 'truncated']) &&
  isStr(v.path) &&
  oneOf<FileChange>('modified', 'added', 'deleted')(v.change) &&
  orNull(isNum)(v.added) &&
  orNull(isNum)(v.removed) &&
  isBool(v.binary) &&
  Array.isArray(v.hunks) &&
  v.hunks.every(isHunk) &&
  isBool(v.truncated)

export const isSessionDiff = (v: unknown): v is SessionDiff =>
  isObj(v) && keys(v, ['files', 'added', 'removed', 'text']) && Array.isArray(v.files) && v.files.every(isDiffFile) && isNum(v.added) && isNum(v.removed) && isStr(v.text)

export function isSessionLogEvent(v: unknown): v is SessionLogEvent {
  if (!isObj(v)) return false
  if (v.kind === 'log') return keys(v, ['kind', 'text']) && isStr(v.text)
  if (v.kind === 'finished') return keys(v, ['kind', 'session']) && isSessionView(v.session)
  return false
}

export const isApproveResult = (v: unknown): v is ApproveResult =>
  isObj(v) && keys(v, ['session', 'mergeCommit', 'warning']) && isSessionView(v.session) && isStr(v.mergeCommit) && orNull(isStr)(v.warning)

/* ---------- T3: Attention, «Running», full Settings ---------- */

export type AttentionKind =
  | 'terminalBell'
  | 'terminalSilence'
  | 'chatFailed'
  | 'chatDenied'
  | 'sessionReady'
  | 'sessionFailed'
  | 'botProposal'
  | 'memoryPending'
  | 'pipelineGate'
  | 'botFailed'
  | 'info'
export type AttentionAction = 'approve' | 'reject' | 'open' | 'ack'
export type SourceType = 'terminal' | 'chat' | 'session' | 'bot' | 'memory' | 'pipeline' | 'app'
export type AttentionSource = { type: SourceType; id: string }
export type Attention = {
  id: string
  kind: AttentionKind
  projectId?: string
  botId?: string
  title: string
  detail: string
  urgent: boolean
  /** The bot has «Disturb: urgent only» or «digest»: in the list, but no badge (T5). */
  quiet?: boolean
  createdAt: string
  source: AttentionSource
  actions: AttentionAction[]
  resolvedAt?: string
}
export type AttentionsLoad = { attentions: Attention[]; warning: string | null }

export type RunningKind = 'chatTurn' | 'terminal' | 'session' | 'bot' | 'pipeline' | 'check'
export type Starter =
  | { type: 'user' }
  | { type: 'schedule' }
  | { type: 'chat'; id: string }
  | { type: 'terminal'; id: string }
  | { type: 'bot'; id: string }
  | { type: 'agent'; id: string }
  | { type: 'pipeline'; id: string }
/** T12: where a running item works: the project folder or a Session worktree `cortex/<slug>`. */
export type Workdir = { kind: 'project' | 'session'; path: string; sessionSlug: string | null }
export type RunningItem = {
  id: string
  kind: RunningKind
  sourceId: string
  projectId: string | null
  botId: string | null
  title: string
  startedBy: Starter
  /** T12: who, by name (null only for `user`); resolved in Rust, never an id. */
  startedByName: string | null
  workdir: Workdir | null
  startedAt: string
}

/** What is on screen, with the window in front (`set_focus`). */
export type Focus = { terminalId: string | null; chatId: string | null }

export type ChatSettingsView = { defaultMode: ChatMode; inactivityTimeout: number; autoArchiveDays: number }
export type AgentEntry = {
  kind: AgentKind
  name: string
  executable: string
  arguments: string[]
  continueArguments: string[]
  environmentNames: string[]
  dangerous: string[]
  issues: string[]
  isDefault: boolean
  detection: Detection | null
}
export type AgentEdit = { kind: AgentKind; name: string; executable: string; arguments: string[]; continueArguments: string[] }
export type FullSettings = {
  app: AppSettings
  chat: ChatSettingsView
  terminal: TerminalSettings
  agents: AgentEntry[]
  searchPath: string | null
  agentsWarning: string | null
  data: DataDirInfo
  themes: ThemesLoad
}
export type FullSettingsPatch = {
  app?: AppSettingsPatch
  chat?: ChatSettingsView
  terminal?: TerminalSettings
  agent?: AgentEdit
  resetAgent?: AgentKind
}

const ATTENTION_KINDS: AttentionKind[] = ['terminalBell', 'terminalSilence', 'chatFailed', 'chatDenied', 'sessionReady', 'sessionFailed', 'botProposal', 'memoryPending', 'pipelineGate', 'botFailed', 'info']
const isAttentionKind = oneOf<AttentionKind>(...ATTENTION_KINDS)
const isAction = oneOf<AttentionAction>('approve', 'reject', 'open', 'ack')
const isSourceType = oneOf<SourceType>('terminal', 'chat', 'session', 'bot', 'memory', 'pipeline', 'app')

export const isAttention = (v: unknown): v is Attention =>
  isObj(v) &&
  only(v, ['id', 'kind', 'title', 'detail', 'urgent', 'createdAt', 'source', 'actions'], ['projectId', 'botId', 'resolvedAt', 'quiet']) &&
  isStr(v.id) &&
  isAttentionKind(v.kind) &&
  isStr(v.title) &&
  isStr(v.detail) &&
  isBool(v.urgent) &&
  isStr(v.createdAt) &&
  isObj(v.source) &&
  keys(v.source, ['type', 'id']) &&
  isSourceType(v.source.type) &&
  isStr(v.source.id) &&
  Array.isArray(v.actions) &&
  v.actions.every(isAction) &&
  (v.projectId === undefined || isStr(v.projectId)) &&
  (v.botId === undefined || isStr(v.botId)) &&
  (v.resolvedAt === undefined || isStr(v.resolvedAt)) &&
  (v.quiet === undefined || v.quiet === true)

export const isAttentionsLoad = (v: unknown): v is AttentionsLoad =>
  isObj(v) && keys(v, ['attentions', 'warning']) && Array.isArray(v.attentions) && v.attentions.every(isAttention) && orNull(isStr)(v.warning)

const isStarter = (v: unknown): v is Starter => {
  if (!isObj(v)) return false
  if (v.type === 'user' || v.type === 'schedule') return keys(v, ['type'])
  return oneOf('chat', 'terminal', 'bot', 'agent', 'pipeline')(v.type) && keys(v, ['type', 'id']) && isStr(v.id)
}

const isWorkdir = (v: unknown): v is Workdir =>
  isObj(v) && keys(v, ['kind', 'path', 'sessionSlug']) && oneOf('project', 'session')(v.kind) && isStr(v.path) && orNull(isStr)(v.sessionSlug)

export const isRunningItem = (v: unknown): v is RunningItem =>
  isObj(v) &&
  keys(v, ['id', 'kind', 'sourceId', 'projectId', 'botId', 'title', 'startedBy', 'startedByName', 'workdir', 'startedAt']) &&
  orNull(isStr)(v.startedByName) &&
  orNull(isWorkdir)(v.workdir) &&
  isStr(v.id) &&
  oneOf<RunningKind>('chatTurn', 'terminal', 'session', 'bot', 'pipeline', 'check')(v.kind) &&
  isStr(v.sourceId) &&
  orNull(isStr)(v.projectId) &&
  orNull(isStr)(v.botId) &&
  isStr(v.title) &&
  isStarter(v.startedBy) &&
  isStr(v.startedAt)

const isAgentEntry = (v: unknown): v is AgentEntry =>
  isObj(v) &&
  keys(v, ['kind', 'name', 'executable', 'arguments', 'continueArguments', 'environmentNames', 'dangerous', 'issues', 'isDefault', 'detection']) &&
  isAgentKind(v.kind) &&
  isStr(v.name) &&
  isStr(v.executable) &&
  isStrArray(v.arguments) &&
  isStrArray(v.continueArguments) &&
  isStrArray(v.environmentNames) &&
  isStrArray(v.dangerous) &&
  isStrArray(v.issues) &&
  isBool(v.isDefault) &&
  orNull(isDetection)(v.detection)

const isChatSettingsView = (v: unknown): v is ChatSettingsView =>
  isObj(v) && keys(v, ['defaultMode', 'inactivityTimeout', 'autoArchiveDays']) && isMode(v.defaultMode) && isNum(v.inactivityTimeout) && isNum(v.autoArchiveDays)

export const isFullSettings = (v: unknown): v is FullSettings =>
  isObj(v) &&
  keys(v, ['app', 'chat', 'terminal', 'agents', 'searchPath', 'agentsWarning', 'data', 'themes']) &&
  isAppSettings(v.app) &&
  isChatSettingsView(v.chat) &&
  isTerminalSettings(v.terminal) &&
  Array.isArray(v.agents) &&
  v.agents.every(isAgentEntry) &&
  orNull(isStr)(v.searchPath) &&
  orNull(isStr)(v.agentsWarning) &&
  isDataDirInfo(v.data) &&
  isThemesLoad(v.themes)

export const isFullSettingsPatch = (v: unknown): v is FullSettingsPatch =>
  isObj(v) &&
  only(v, [], ['app', 'chat', 'terminal', 'agent', 'resetAgent']) &&
  (v.app === undefined || isAppSettingsPatch(v.app)) &&
  (v.chat === undefined || isChatSettingsView(v.chat)) &&
  (v.terminal === undefined || isTerminalSettings(v.terminal)) &&
  (v.resetAgent === undefined || isAgentKind(v.resetAgent)) &&
  (v.agent === undefined ||
    (isObj(v.agent) &&
      keys(v.agent, ['kind', 'name', 'executable', 'arguments', 'continueArguments']) &&
      isAgentKind(v.agent.kind) &&
      isStr(v.agent.name) &&
      isStr(v.agent.executable) &&
      isStrArray(v.agent.arguments) &&
      isStrArray(v.agent.continueArguments)))

/* ---------- T4: files and notes ---------- */

export type FileKind = 'note' | 'image' | 'file'
export type Encoding = 'utf8' | 'windows1252' | 'latin1'
export type Newline = 'lf' | 'crlf' | 'cr' | 'mixed'

/** Tree node: folder (`dir`, with children and recursive count) or file. */
export type TreeNode = {
  path: string
  name: string
  dir: boolean
  count: number
  children?: TreeNode[]
  kind?: FileKind
  size?: number
  mtime?: number
  title?: string
  tags?: string[]
}

/** `revision` (T21b): the Rust snapshot's revision (`files_changes` answers what changed after it). */
export type FileTree = { projectId: string; nodes: TreeNode[]; files: number; notes: number; truncated: boolean; notesTruncated: boolean; revision?: number }

/** T21b: a listed file as Rust's snapshot holds it (`scanner::FileEntry`). */
export type FileEntry = { path: string; name: string; kind: FileKind; size: number; mtime: number; title?: string; tags?: string[] }

/**
 * T21b: what changed in an area's files since a revision (`files_changes`). `full`: reload the tree.
 * Otherwise, in this order: `removed` paths (files or folders, with whatever is under them), `folders`
 * that exist now, `entries` added or changed. The totals are the snapshot's.
 */
export type FilesPatch = {
  projectId: string
  revision: number
  full: boolean
  entries: FileEntry[]
  folders: string[]
  removed: string[]
  files: number
  notes: number
  truncated: boolean
  notesTruncated: boolean
}

export type ContentKind = 'text' | 'binary' | 'tooLarge'

export type FileContent = {
  path: string
  kind: ContentKind
  text?: string
  encoding: Encoding
  newline: Newline
  bom: boolean
  size: number
  mtime: number
  hash: string
  /** A note (`.md`): editable. The rest is read-only. */
  note: boolean
}

export type TextFormat = { encoding: Encoding; bom: boolean; newline: Newline }
export type WriteStatus = 'saved' | 'unchanged' | 'conflict' | 'missing'
export type WriteOutcome = { status: WriteStatus; hash: string | null; mtime: number; encoding: Encoding; bom: boolean }
export type FileStatus = { exists: boolean; hash: string | null }
export type Moved = { from: string; to: string }
export type FilesChanged = { projectId: string; paths: string[]; moved: Moved[]; rescan: boolean }
export type Hit = { path: string; name: string; kind: FileKind; title?: string; score: number; indices: number[] }

const isFileKind = oneOf<FileKind>('note', 'image', 'file')
const isEncoding = oneOf<Encoding>('utf8', 'windows1252', 'latin1')
const isNewline = oneOf<Newline>('lf', 'crlf', 'cr', 'mixed')
const isNumArray = (v: unknown): v is number[] => Array.isArray(v) && v.every(isNum)

export function isTreeNode(v: unknown): v is TreeNode {
  if (!isObj(v) || !only(v, ['path', 'name', 'dir', 'count'], ['children', 'kind', 'size', 'mtime', 'title', 'tags'])) return false
  if (!isStr(v.path) || !isStr(v.name) || !isBool(v.dir) || !isNum(v.count)) return false
  if (v.children !== undefined && !(Array.isArray(v.children) && v.children.every(isTreeNode))) return false
  if (v.kind !== undefined && !isFileKind(v.kind)) return false
  if (v.title !== undefined && !isStr(v.title)) return false
  if (v.tags !== undefined && !isStrArray(v.tags)) return false
  return (v.size === undefined || isNum(v.size)) && (v.mtime === undefined || isNum(v.mtime))
}

export const isFileTree = (v: unknown): v is FileTree =>
  isObj(v) &&
  only(v, ['projectId', 'nodes', 'files', 'notes', 'truncated', 'notesTruncated'], ['revision']) &&
  (v.revision === undefined || isNum(v.revision)) &&
  isStr(v.projectId) &&
  Array.isArray(v.nodes) &&
  v.nodes.every(isTreeNode) &&
  isNum(v.files) &&
  isNum(v.notes) &&
  isBool(v.truncated) &&
  isBool(v.notesTruncated)

export const isFileEntry = (v: unknown): v is FileEntry =>
  isObj(v) &&
  only(v, ['path', 'name', 'kind', 'size', 'mtime'], ['title', 'tags']) &&
  isStr(v.path) &&
  isStr(v.name) &&
  isFileKind(v.kind) &&
  isNum(v.size) &&
  isNum(v.mtime) &&
  (v.title === undefined || isStr(v.title)) &&
  (v.tags === undefined || isStrArray(v.tags))

export const isFilesPatch = (v: unknown): v is FilesPatch =>
  isObj(v) &&
  keys(v, ['projectId', 'revision', 'full', 'entries', 'folders', 'removed', 'files', 'notes', 'truncated', 'notesTruncated']) &&
  isStr(v.projectId) &&
  isNum(v.revision) &&
  isBool(v.full) &&
  Array.isArray(v.entries) &&
  v.entries.every(isFileEntry) &&
  isStrArray(v.folders) &&
  isStrArray(v.removed) &&
  isNum(v.files) &&
  isNum(v.notes) &&
  isBool(v.truncated) &&
  isBool(v.notesTruncated)

export const isFileContent = (v: unknown): v is FileContent =>
  isObj(v) &&
  only(v, ['path', 'kind', 'encoding', 'newline', 'bom', 'size', 'mtime', 'hash', 'note'], ['text']) &&
  isStr(v.path) &&
  oneOf<ContentKind>('text', 'binary', 'tooLarge')(v.kind) &&
  (v.text === undefined || isStr(v.text)) &&
  (v.kind === 'text') === (v.text !== undefined) &&
  isEncoding(v.encoding) &&
  isNewline(v.newline) &&
  isBool(v.bom) &&
  isNum(v.size) &&
  isNum(v.mtime) &&
  isStr(v.hash) &&
  isBool(v.note)

export const isWriteOutcome = (v: unknown): v is WriteOutcome =>
  isObj(v) &&
  keys(v, ['status', 'hash', 'mtime', 'encoding', 'bom']) &&
  oneOf<WriteStatus>('saved', 'unchanged', 'conflict', 'missing')(v.status) &&
  orNull(isStr)(v.hash) &&
  isNum(v.mtime) &&
  isEncoding(v.encoding) &&
  isBool(v.bom)

export const isFilesChanged = (v: unknown): v is FilesChanged =>
  isObj(v) &&
  keys(v, ['projectId', 'paths', 'moved', 'rescan']) &&
  isStr(v.projectId) &&
  isStrArray(v.paths) &&
  Array.isArray(v.moved) &&
  v.moved.every((m) => isObj(m) && keys(m, ['from', 'to']) && isStr(m.from) && isStr(m.to)) &&
  isBool(v.rescan)

export const isHit = (v: unknown): v is Hit =>
  isObj(v) &&
  only(v, ['path', 'name', 'kind', 'score', 'indices'], ['title']) &&
  isStr(v.path) &&
  isStr(v.name) &&
  isFileKind(v.kind) &&
  (v.title === undefined || isStr(v.title)) &&
  isNum(v.score) &&
  isNumArray(v.indices)

export const isFileStatus = (v: unknown): v is FileStatus => isObj(v) && keys(v, ['exists', 'hash']) && isBool(v.exists) && orNull(isStr)(v.hash)

/* ---------- T5: bots as folders ---------- */

export type PermissionMode = 'ask' | 'acceptEdits' | 'approveForMe' | 'fullAccess'
export type Provider = 'claude' | 'codex' | 'qwen' | 'grok'
export type MemoryMode = 'propose' | 'auto'
export type Disturb = 'all' | 'urgent' | 'digest'
export type Schedule = { id: string; cron: string; prompt: string; enabled: boolean }
export type Triggers = { chat: boolean; schedules: Schedule[] }
export type BotAgent = { provider: Provider; model: string | null }
export type BotConfig = {
  version: number
  id: string
  name: string
  role: string
  symbol: string
  color: string
  group: string
  agent: BotAgent
  permissionMode: PermissionMode
  enabledProjects: string[]
  triggers: Triggers
  allowedHandoffTo: string[]
  createdAt: string
  pinned: boolean
  paused: boolean
  archived: boolean
  memoryMode: MemoryMode
  disturb: Disturb
  dailyBudget: { runs: number }
  themeId?: string
  /** T20b: receives «To triage» items as tasks (absent = off). */
  triageInput?: boolean
  /** T20c: the language the bot replies in, a code of `REPLY_LANGUAGES` (absent = the language of the last message). */
  replyLanguage?: string
  /** T31b: stop a turn with no output for that many minutes (0 = never; absent = Settings › Bots). */
  noOutputMinutes?: number
}
export type BotActivity = 'idle' | 'running' | 'queued' | 'seeking'
export type BotView = {
  config: BotConfig
  slug: string
  path: string
  activity: BotActivity
  pendingMemory: number
  lastActiveAt: string
  soulProposal: boolean
}
export type BotsLoad = { bots: BotView[]; warnings: string[]; paused: boolean }
export type BotDraft = {
  name: string
  role: string
  group: string
  symbol: string
  color: string
  agent: BotAgent
  permissionMode: PermissionMode
  memoryMode: MemoryMode
  enabledProjects: string[]
  triggers: Triggers
  soul: string
}
export type BotTemplate = { key: string; label: string; blurb: string; draft: BotDraft }
export type Cap = 'yes' | 'toVerify' | 'no'
export type Capability = {
  provider: Provider
  label: string
  model: Cap
  headless: Cap
  streamJson: Cap
  resume: Cap
  mcpPerTurn: Cap
  readOnlyTurn: Cap
  structuredDenials: Cap
  /** T31a: a turn reads a file with a file-read tool (the probe's `fileRead`). */
  fileRead: Cap
  runs: boolean
  note: string | null
  /** T22a: the model a new bot on this platform starts with (Codex: the local Ollama one). */
  defaultModel?: string
}
export type BotUpdate = { bot: BotView; notice: string | null }
export type MemoryEntry = { id: string; text: string; createdAt: string; line?: string }
export type MemoryView = { text: string; bytes: number; pending: MemoryEntry[]; recent: MemoryEntry[]; tooBig: boolean }
export type SoulVersion = { n: number; savedAt: string; bytes: number }
export type SoulProposal = { rule: string; base: string; next: string; diff: DiffLine[]; createdAt: string }
export type Party = { kind: 'bot' | 'user'; id?: string }
export type TaskStatus = 'queued' | 'running' | 'waitingUser' | 'done' | 'failed' | 'cancelled'
export type Task = {
  version: number
  id: string
  from: Party
  to: Party
  title: string
  body: string
  projectID?: string
  parentTaskID?: string
  depth: number
  status: TaskStatus
  createdAt: string
  updatedAt: string
  result: string | null
  links: { kind: string; id: string }[]
}
export type BotTasks = { received: Task[]; sent: Task[] }
export type RequestOutcome = { status: 'started'; runId: string } | { status: 'queued'; position: number } | { status: 'alreadyQueued' }
export type ProjectQueue = { running: number; max: number; queued: number }
export type ProposalStatus = 'pending' | 'approved' | 'rejected' | 'failed'
export type Proposal = {
  id: string
  projectID: string
  tool: string | null
  arguments: unknown
  action: string
  reason: string
  status: ProposalStatus
  createdAt: string
  outcome?: string
}

export const PERMISSION_MODES: PermissionMode[] = ['ask', 'acceptEdits', 'approveForMe', 'fullAccess']
const isPermissionMode = oneOf<PermissionMode>(...PERMISSION_MODES)
const isProvider = oneOf<Provider>('claude', 'codex', 'qwen', 'grok')
const isCap = oneOf<Cap>('yes', 'toVerify', 'no')
const isSchedule = (v: unknown): v is Schedule =>
  isObj(v) && keys(v, ['id', 'cron', 'prompt', 'enabled']) && isStr(v.id) && isStr(v.cron) && isStr(v.prompt) && isBool(v.enabled)
const isTriggers = (v: unknown): v is Triggers =>
  isObj(v) && keys(v, ['chat', 'schedules']) && isBool(v.chat) && Array.isArray(v.schedules) && v.schedules.every(isSchedule)
const isBotAgent = (v: unknown): v is BotAgent => isObj(v) && keys(v, ['provider', 'model']) && isProvider(v.provider) && orNull(isStr)(v.model)

const BOT_KEYS = ['version', 'id', 'name', 'role', 'symbol', 'color', 'group', 'agent', 'permissionMode', 'enabledProjects', 'triggers', 'allowedHandoffTo', 'createdAt', 'pinned', 'paused', 'archived', 'memoryMode', 'disturb', 'dailyBudget']
export const isBotConfig = (v: unknown): v is BotConfig =>
  isObj(v) &&
  only(v, BOT_KEYS, ['themeId', 'triageInput', 'replyLanguage', 'noOutputMinutes']) &&
  (v.triageInput === undefined || isBool(v.triageInput)) &&
  (v.noOutputMinutes === undefined || isNum(v.noOutputMinutes)) &&
  (v.replyLanguage === undefined || isStr(v.replyLanguage)) &&
  isNum(v.version) &&
  isStr(v.id) &&
  isStr(v.name) &&
  isStr(v.role) &&
  isStr(v.symbol) &&
  isStr(v.color) &&
  isStr(v.group) &&
  isBotAgent(v.agent) &&
  isPermissionMode(v.permissionMode) &&
  isStrArray(v.enabledProjects) &&
  isTriggers(v.triggers) &&
  isStrArray(v.allowedHandoffTo) &&
  isStr(v.createdAt) &&
  isBool(v.pinned) &&
  isBool(v.paused) &&
  isBool(v.archived) &&
  oneOf<MemoryMode>('propose', 'auto')(v.memoryMode) &&
  oneOf<Disturb>('all', 'urgent', 'digest')(v.disturb) &&
  isObj(v.dailyBudget) &&
  keys(v.dailyBudget, ['runs']) &&
  isNum(v.dailyBudget.runs) &&
  (v.themeId === undefined || isStr(v.themeId))

export const isBotView = (v: unknown): v is BotView =>
  isObj(v) &&
  keys(v, ['config', 'slug', 'path', 'activity', 'pendingMemory', 'lastActiveAt', 'soulProposal']) &&
  isBotConfig(v.config) &&
  isStr(v.slug) &&
  isStr(v.path) &&
  oneOf<BotActivity>('idle', 'running', 'queued', 'seeking')(v.activity) &&
  isNum(v.pendingMemory) &&
  isStr(v.lastActiveAt) &&
  isBool(v.soulProposal)

export const isBotsLoad = (v: unknown): v is BotsLoad =>
  isObj(v) && keys(v, ['bots', 'warnings', 'paused']) && Array.isArray(v.bots) && v.bots.every(isBotView) && isStrArray(v.warnings) && isBool(v.paused)

export const isBotDraft = (v: unknown): v is BotDraft =>
  isObj(v) &&
  keys(v, ['name', 'role', 'group', 'symbol', 'color', 'agent', 'permissionMode', 'memoryMode', 'enabledProjects', 'triggers', 'soul']) &&
  isStr(v.name) &&
  isStr(v.role) &&
  isStr(v.group) &&
  isStr(v.symbol) &&
  isStr(v.color) &&
  isBotAgent(v.agent) &&
  isPermissionMode(v.permissionMode) &&
  oneOf<MemoryMode>('propose', 'auto')(v.memoryMode) &&
  isStrArray(v.enabledProjects) &&
  isTriggers(v.triggers) &&
  isStr(v.soul)

export const isBotTemplate = (v: unknown): v is BotTemplate =>
  isObj(v) && keys(v, ['key', 'label', 'blurb', 'draft']) && isStr(v.key) && isStr(v.label) && isStr(v.blurb) && isBotDraft(v.draft)

const CAP_KEYS = ['model', 'headless', 'streamJson', 'resume', 'mcpPerTurn', 'readOnlyTurn', 'structuredDenials', 'fileRead'] as const
export const isCapability = (v: unknown): v is Capability =>
  isObj(v) &&
  only(v, ['provider', 'label', ...CAP_KEYS, 'runs', 'note'], ['defaultModel']) &&
  isProvider(v.provider) &&
  isStr(v.label) &&
  CAP_KEYS.every((k) => isCap(v[k])) &&
  isBool(v.runs) &&
  orNull(isStr)(v.note) &&
  (v.defaultModel === undefined || isStr(v.defaultModel))

const isMemoryEntry = (v: unknown): v is MemoryEntry =>
  isObj(v) && only(v, ['id', 'text', 'createdAt'], ['line']) && isStr(v.id) && isStr(v.text) && isStr(v.createdAt) && (v.line === undefined || isStr(v.line))
export const isMemoryView = (v: unknown): v is MemoryView =>
  isObj(v) &&
  keys(v, ['text', 'bytes', 'pending', 'recent', 'tooBig']) &&
  isStr(v.text) &&
  isNum(v.bytes) &&
  Array.isArray(v.pending) &&
  v.pending.every(isMemoryEntry) &&
  Array.isArray(v.recent) &&
  v.recent.every(isMemoryEntry) &&
  isBool(v.tooBig)

export const isSoulVersion = (v: unknown): v is SoulVersion => isObj(v) && keys(v, ['n', 'savedAt', 'bytes']) && isNum(v.n) && isStr(v.savedAt) && isNum(v.bytes)
export const isSoulProposal = (v: unknown): v is SoulProposal =>
  isObj(v) &&
  keys(v, ['rule', 'base', 'next', 'diff', 'createdAt']) &&
  isStr(v.rule) &&
  isStr(v.base) &&
  isStr(v.next) &&
  isStr(v.createdAt) &&
  Array.isArray(v.diff) &&
  v.diff.every((d) => isObj(d) && keys(d, ['kind', 'text']) && oneOf('ctx', 'add', 'del')(d.kind) && isStr(d.text))

const isParty = (v: unknown): v is Party => isObj(v) && only(v, ['kind'], ['id']) && oneOf('bot', 'user')(v.kind) && (v.id === undefined || isStr(v.id))
export const isTask = (v: unknown): v is Task =>
  isObj(v) &&
  only(v, ['version', 'id', 'from', 'to', 'title', 'body', 'depth', 'status', 'createdAt', 'updatedAt', 'result', 'links'], ['projectID', 'parentTaskID']) &&
  isNum(v.version) &&
  isStr(v.id) &&
  isParty(v.from) &&
  isParty(v.to) &&
  isStr(v.title) &&
  isStr(v.body) &&
  isNum(v.depth) &&
  oneOf<TaskStatus>('queued', 'running', 'waitingUser', 'done', 'failed', 'cancelled')(v.status) &&
  isStr(v.createdAt) &&
  isStr(v.updatedAt) &&
  orNull(isStr)(v.result) &&
  Array.isArray(v.links) &&
  (v.projectID === undefined || isStr(v.projectID)) &&
  (v.parentTaskID === undefined || isStr(v.parentTaskID))
export const isBotTasks = (v: unknown): v is BotTasks =>
  isObj(v) && keys(v, ['received', 'sent']) && Array.isArray(v.received) && v.received.every(isTask) && Array.isArray(v.sent) && v.sent.every(isTask)

export const isRequestOutcome = (v: unknown): v is RequestOutcome => {
  if (!isObj(v)) return false
  if (v.status === 'started') return keys(v, ['status', 'runId']) && isStr(v.runId)
  if (v.status === 'queued') return keys(v, ['status', 'position']) && isNum(v.position)
  return v.status === 'alreadyQueued' && keys(v, ['status'])
}
export const isProjectQueue = (v: unknown): v is ProjectQueue =>
  isObj(v) && keys(v, ['running', 'max', 'queued']) && isNum(v.running) && isNum(v.max) && isNum(v.queued)
export const isBotCapabilityList = (v: unknown): v is Capability[] => Array.isArray(v) && v.every(isCapability)

/* ---------- T6: map of the agentic system ---------- */

export type Platform = 'claude' | 'codex' | 'qwen' | 'gemini' | 'cursor'
/** Where it comes from (T9): a project file or a plugin installed from a marketplace. Not where it runs. */
export type Origin = 'repo' | 'marketplace'
/** Where it runs (T9): `local` = files on this Mac; `remote` only if it really runs elsewhere; `missing` = not there. */
export type AgentLocation = 'local' | 'remote' | 'missing'
export type Instruction = { path: string; name: string; platforms: Platform[]; lines: number; summary: string; nested: boolean }
export type AgentDef = {
  path: string
  name: string
  platforms: Platform[]
  description: string
  model: string | null
  tools: string[]
  permission: string | null
  memory: string | null
  plugin: string | null
  origin: Origin
  location: AgentLocation
  toVerify: boolean
  warnings: string[]
}
export type CommandDef = { path: string; name: string; platforms: Platform[]; description: string; plugin: string | null }
export type SkillDef = CommandDef
export type HookDef = { id: string; event: string; matcher: string | null; command: string; path: string; plugin: string | null }
export type McpTransport = 'stdio' | 'http' | 'sse'
export type McpServer = { id: string; name: string; path: string; platforms: Platform[]; transport: McpTransport; command: string; envKeys: string[]; plugin: string | null }
export type PluginRef = {
  id: string
  name: string
  marketplace: string
  enabled: boolean
  origin: Origin
  location: AgentLocation
  /** Where the files were read (`plugins/x` or `~/.claude/plugins/cache/…`). */
  dir: string | null
  version: string | null
  description: string
}
export type PipelineRef = { id: string; name: string; path: string; steps: number; gates: number }
export type ScanWarning = { path: string; message: string }
export type AgenticMap = {
  placeId: string
  root: string
  bot: boolean
  instructions: Instruction[]
  agents: AgentDef[]
  commands: CommandDef[]
  skills: SkillDef[]
  hooks: HookDef[]
  mcp: McpServer[]
  plugins: PluginRef[]
  marketplaceFile: string | null
  pipelines: PipelineRef[]
  platforms: Platform[]
  warnings: ScanWarning[]
  truncated: boolean
  elapsedMs: number
}
export type FmField = { key: string; value: string }
export type AgentMemory = { path: string; line: number; text: string }
export type Provenance = { kind: 'repo' | 'plugin'; path: string; plugin: string | null; marketplace: string | null; origin: Origin; location: AgentLocation }
export type UsedByKind = 'chat' | 'bot' | 'session' | 'pipeline' | 'agent'
export type UsedBy = { kind: UsedByKind; id: string; title: string; where: string | null }
export type RunStatus = 'running' | 'done' | 'failed' | 'stopped' | 'ended'
export type RecentRun = {
  id: string
  kind: UsedByKind
  sourceId: string
  title: string
  status: RunStatus
  startedBy: Starter | null
  startedAt: string | null
  endedAt: string | null
}
export type AgentDetail = {
  agent: AgentDef
  raw: string
  hash: string
  fields: FmField[]
  memories: AgentMemory[]
  memoryNote: string | null
  provenance: Provenance
  usedBy: UsedBy[]
  runs: RecentRun[]
  editable: boolean
}
export type PluginContents = { agents: string[]; skills: string[]; commands: string[]; mcp: string[] }
export type PluginInfo = {
  id: string
  name: string
  version: string | null
  description: string
  author: string | null
  installed: boolean
  origin: Origin
  location: AgentLocation
  dir: string | null
  source: string
  contents: PluginContents | null
}
export type MarketplaceInfo = { id: string; name: string; source: string; file: string | null; inRepo: boolean; plugins: PluginInfo[]; note: string | null }
export type MarketplacesView = { marketplaces: MarketplaceInfo[]; settingsFile: string; settingsHash: string | null; warnings: ScanWarning[] }
export type PluginAction = 'install' | 'update' | 'remove'
export type PluginActionResult = { status: 'done' | 'conflict'; message: string; settingsHash: string | null }
export type McpProbe = { serverId: string; ok: boolean; serverName: string | null; tools: string[]; readOnlyTools?: string[]; message: string; elapsedMs: number }

const isPlatform = oneOf<Platform>('claude', 'codex', 'qwen', 'gemini', 'cursor')
const isOrigin = oneOf<Origin>('repo', 'marketplace')
const isAgentLocation = oneOf<AgentLocation>('local', 'remote', 'missing')
const isPlatforms = (v: unknown): v is Platform[] => Array.isArray(v) && v.every(isPlatform)
const strOrNull = orNull(isStr)
const listOf =
  <T>(f: (v: unknown) => v is T) =>
  (v: unknown): v is T[] =>
    Array.isArray(v) && v.every(f)

const isInstruction = (v: unknown): v is Instruction =>
  isObj(v) && keys(v, ['path', 'name', 'platforms', 'lines', 'summary', 'nested']) && isStr(v.path) && isStr(v.name) && isPlatforms(v.platforms) && isNum(v.lines) && isStr(v.summary) && isBool(v.nested)
export const isAgentDef = (v: unknown): v is AgentDef =>
  isObj(v) &&
  keys(v, ['path', 'name', 'platforms', 'description', 'model', 'tools', 'permission', 'memory', 'plugin', 'origin', 'location', 'toVerify', 'warnings']) &&
  isStr(v.path) &&
  isStr(v.name) &&
  isPlatforms(v.platforms) &&
  isStr(v.description) &&
  strOrNull(v.model) &&
  isStrArray(v.tools) &&
  strOrNull(v.permission) &&
  strOrNull(v.memory) &&
  strOrNull(v.plugin) &&
  isOrigin(v.origin) &&
  isAgentLocation(v.location) &&
  isBool(v.toVerify) &&
  isStrArray(v.warnings)
const isCommandDef = (v: unknown): v is CommandDef =>
  isObj(v) && keys(v, ['path', 'name', 'platforms', 'description', 'plugin']) && isStr(v.path) && isStr(v.name) && isPlatforms(v.platforms) && isStr(v.description) && strOrNull(v.plugin)
const isHookDef = (v: unknown): v is HookDef =>
  isObj(v) && keys(v, ['id', 'event', 'matcher', 'command', 'path', 'plugin']) && isStr(v.id) && isStr(v.event) && strOrNull(v.matcher) && isStr(v.command) && isStr(v.path) && strOrNull(v.plugin)
const isMcpServer = (v: unknown): v is McpServer =>
  isObj(v) &&
  keys(v, ['id', 'name', 'path', 'platforms', 'transport', 'command', 'envKeys', 'plugin']) &&
  isStr(v.id) &&
  isStr(v.name) &&
  isStr(v.path) &&
  isPlatforms(v.platforms) &&
  oneOf<McpTransport>('stdio', 'http', 'sse')(v.transport) &&
  isStr(v.command) &&
  isStrArray(v.envKeys) &&
  strOrNull(v.plugin)
const isPluginRef = (v: unknown): v is PluginRef =>
  isObj(v) &&
  keys(v, ['id', 'name', 'marketplace', 'enabled', 'origin', 'location', 'dir', 'version', 'description']) &&
  isStr(v.id) &&
  isStr(v.name) &&
  isStr(v.marketplace) &&
  isBool(v.enabled) &&
  isOrigin(v.origin) &&
  isAgentLocation(v.location) &&
  strOrNull(v.dir) &&
  strOrNull(v.version) &&
  isStr(v.description)
const isPipelineRef = (v: unknown): v is PipelineRef => isObj(v) && keys(v, ['id', 'name', 'path', 'steps', 'gates']) && isStr(v.id) && isStr(v.name) && isStr(v.path) && isNum(v.steps) && isNum(v.gates)
const isScanWarning = (v: unknown): v is ScanWarning => isObj(v) && keys(v, ['path', 'message']) && isStr(v.path) && isStr(v.message)

export const isAgenticMap = (v: unknown): v is AgenticMap =>
  isObj(v) &&
  keys(v, ['placeId', 'root', 'bot', 'instructions', 'agents', 'commands', 'skills', 'hooks', 'mcp', 'plugins', 'marketplaceFile', 'pipelines', 'platforms', 'warnings', 'truncated', 'elapsedMs']) &&
  isStr(v.placeId) &&
  isStr(v.root) &&
  isBool(v.bot) &&
  listOf(isInstruction)(v.instructions) &&
  listOf(isAgentDef)(v.agents) &&
  listOf(isCommandDef)(v.commands) &&
  listOf(isCommandDef)(v.skills) &&
  listOf(isHookDef)(v.hooks) &&
  listOf(isMcpServer)(v.mcp) &&
  listOf(isPluginRef)(v.plugins) &&
  strOrNull(v.marketplaceFile) &&
  listOf(isPipelineRef)(v.pipelines) &&
  isPlatforms(v.platforms) &&
  listOf(isScanWarning)(v.warnings) &&
  isBool(v.truncated) &&
  isNum(v.elapsedMs)

const isUsedByKind = oneOf<UsedByKind>('chat', 'bot', 'session', 'pipeline', 'agent')
const isUsedBy = (v: unknown): v is UsedBy => isObj(v) && keys(v, ['kind', 'id', 'title', 'where']) && isUsedByKind(v.kind) && isStr(v.id) && isStr(v.title) && strOrNull(v.where)
const isRecentRun = (v: unknown): v is RecentRun =>
  isObj(v) &&
  keys(v, ['id', 'kind', 'sourceId', 'title', 'status', 'startedBy', 'startedAt', 'endedAt']) &&
  isStr(v.id) &&
  isUsedByKind(v.kind) &&
  isStr(v.sourceId) &&
  isStr(v.title) &&
  oneOf<RunStatus>('running', 'done', 'failed', 'stopped', 'ended')(v.status) &&
  (v.startedBy === null || isStarter(v.startedBy)) &&
  strOrNull(v.startedAt) &&
  strOrNull(v.endedAt)

export const isAgentDetail = (v: unknown): v is AgentDetail =>
  isObj(v) &&
  keys(v, ['agent', 'raw', 'hash', 'fields', 'memories', 'memoryNote', 'provenance', 'usedBy', 'runs', 'editable']) &&
  isAgentDef(v.agent) &&
  isStr(v.raw) &&
  isStr(v.hash) &&
  listOf((f: unknown): f is FmField => isObj(f) && keys(f, ['key', 'value']) && isStr(f.key) && isStr(f.value))(v.fields) &&
  listOf((m: unknown): m is AgentMemory => isObj(m) && keys(m, ['path', 'line', 'text']) && isStr(m.path) && isNum(m.line) && isStr(m.text))(v.memories) &&
  strOrNull(v.memoryNote) &&
  isObj(v.provenance) &&
  keys(v.provenance, ['kind', 'path', 'plugin', 'marketplace', 'origin', 'location']) &&
  oneOf('repo', 'plugin')(v.provenance.kind) &&
  isOrigin(v.provenance.origin) &&
  isAgentLocation(v.provenance.location) &&
  listOf(isUsedBy)(v.usedBy) &&
  listOf(isRecentRun)(v.runs) &&
  isBool(v.editable)

const isPluginInfo = (v: unknown): v is PluginInfo =>
  isObj(v) &&
  keys(v, ['id', 'name', 'version', 'description', 'author', 'installed', 'origin', 'location', 'dir', 'source', 'contents']) &&
  isStr(v.id) &&
  isStr(v.name) &&
  strOrNull(v.version) &&
  isStr(v.description) &&
  strOrNull(v.author) &&
  isBool(v.installed) &&
  isOrigin(v.origin) &&
  isAgentLocation(v.location) &&
  strOrNull(v.dir) &&
  isStr(v.source) &&
  (v.contents === null || (isObj(v.contents) && keys(v.contents, ['agents', 'skills', 'commands', 'mcp']) && ['agents', 'skills', 'commands', 'mcp'].every((k) => isStrArray((v.contents as Obj)[k]))))
export const isMarketplacesView = (v: unknown): v is MarketplacesView =>
  isObj(v) &&
  keys(v, ['marketplaces', 'settingsFile', 'settingsHash', 'warnings']) &&
  listOf(
    (m: unknown): m is MarketplaceInfo =>
      isObj(m) && keys(m, ['id', 'name', 'source', 'file', 'inRepo', 'plugins', 'note']) && isStr(m.id) && isStr(m.name) && isStr(m.source) && strOrNull(m.file) && isBool(m.inRepo) && listOf(isPluginInfo)(m.plugins) && strOrNull(m.note),
  )(v.marketplaces) &&
  isStr(v.settingsFile) &&
  strOrNull(v.settingsHash) &&
  listOf(isScanWarning)(v.warnings)
export const isPluginActionResult = (v: unknown): v is PluginActionResult =>
  isObj(v) && keys(v, ['status', 'message', 'settingsHash']) && oneOf('done', 'conflict')(v.status) && isStr(v.message) && strOrNull(v.settingsHash)
/* ---------- T19a: read-only snapshots in Knowledge tabs ---------- */

export type SnapshotKind = 'mcpResult' | 'askAnswer'
export type McpResultBody = { entryId: string; ok: boolean; serverName: string | null; tools: string[]; readOnlyTools: string[]; message: string; elapsedMs: number }
export type AskAnswerBody = { chatId: string; question: string; answer: string }
/** `<data>/knowledge-snapshots/<id>.json`: what was seen, when (`takenAt`) and from where (`source`). */
export type KnowledgeSnapshot = { version: number; id: string; kind: SnapshotKind; projectId: string; title: string; source: string; takenAt: string; mcp?: McpResultBody; ask?: AskAnswerBody }
/** No id: a new snapshot; an id: rewrite it (Refresh). */
export type SnapshotInput = { id?: string | null; kind: SnapshotKind; projectId: string; title: string; source: string; mcp?: McpResultBody | null; ask?: AskAnswerBody | null }

const isMcpResultBody = (v: unknown): v is McpResultBody =>
  isObj(v) && keys(v, ['entryId', 'ok', 'serverName', 'tools', 'readOnlyTools', 'message', 'elapsedMs']) && isStr(v.entryId) && isBool(v.ok) && orNull(isStr)(v.serverName) && isStrArray(v.tools) && isStrArray(v.readOnlyTools) && isStr(v.message) && isNum(v.elapsedMs)
const isAskAnswerBody = (v: unknown): v is AskAnswerBody => isObj(v) && keys(v, ['chatId', 'question', 'answer']) && isStr(v.chatId) && isStr(v.question) && isStr(v.answer)
export const isKnowledgeSnapshot = (v: unknown): v is KnowledgeSnapshot =>
  isObj(v) &&
  only(v, ['version', 'id', 'kind', 'projectId', 'title', 'source', 'takenAt'], ['mcp', 'ask']) &&
  isNum(v.version) &&
  isStr(v.id) &&
  (v.kind === 'mcpResult' || v.kind === 'askAnswer') &&
  isStr(v.projectId) &&
  isStr(v.title) &&
  isStr(v.source) &&
  isStr(v.takenAt) &&
  (v.kind === 'mcpResult' ? isMcpResultBody(v.mcp) && v.ask === undefined : isAskAnswerBody(v.ask) && v.mcp === undefined)

export const isMcpProbe = (v: unknown): v is McpProbe =>
  isObj(v) && only(v, ['serverId', 'ok', 'serverName', 'tools', 'message', 'elapsedMs'], ['readOnlyTools']) && isStr(v.serverId) && isBool(v.ok) && strOrNull(v.serverName) && isStrArray(v.tools) && (v.readOnlyTools === undefined || isStrArray(v.readOnlyTools)) && isStr(v.message) && isNum(v.elapsedMs)

/* ---------- T7: agentic cooperation pipelines ---------- */

export type PipelineActor = { type: 'agent'; agentId: string } | { type: 'bot'; botId: string } | { type: 'sub'; agentId: string; name: string }
export type GateSchema = 'HITL' | 'HOTL' | 'COMMAND'
export type GateControl = 'IN' | 'ON'
export type GateOwner = { type: 'user' } | { type: 'agent'; agentId: string }
export type StepAccess = 'read' | 'edit'
export type StepCheck = { kind: GateControl; label: string }
/** T22e: the system states a node moves between (state ids of `Pipeline.states`, all optional). */
export type NodeStates = { from?: string; to?: string }
export type StepNode = { kind: 'step'; id: string; actor: PipelineActor; role: string; access?: StepAccess; checks?: StepCheck[] } & NodeStates
export type GateNode = { kind: 'gate'; id: string; label: string; owner?: GateOwner; schema: GateSchema; control: GateControl; rule?: string; command?: string; timeout?: number; onReject?: string } & NodeStates
export type PipelineNode = StepNode | GateNode
export type EdgeKind = 'handoff' | 'challenge'
export type PipelineEdge = { from: string; to: string; kind: EdgeKind; label?: string }
export type PipelineBudget = { maxSteps?: number; maxMinutes?: number }
/** T22e: a system state the pipeline passes through (optional in `pipeline.json`). */
export type PipelineState = { id: string; label: string; description?: string }
export type Pipeline = { version: number; id: string; name: string; goal: string; trigger: string; nodes: PipelineNode[]; edges: PipelineEdge[]; budget?: PipelineBudget; states?: PipelineState[] }
export type PipelineIssue = { node: string | null; message: string }
export type PipelineQuestion = { id: string; text: string; default: string; blocks: string; answer?: string; answeredAt?: string }

export type PipelineRunStatus = 'running' | 'done' | 'failed' | 'stopped' | 'interrupted'
export type NodeState = 'pending' | 'running' | 'gate' | 'blocked' | 'done' | 'rejected' | 'failed'
export type NodeRun = { state: NodeState; executor?: string; startedAt?: string; endedAt?: string; note?: string; deadline?: string; attempts: number }
export type RunRecord = {
  version: number
  id: string
  pipelineId: string
  pipelineName: string
  projectId: string
  status: PipelineRunStatus
  startedBy: Starter
  startedAt: string
  endedAt?: string
  workdir: string
  sessionId?: string
  nodes: Record<string, NodeRun>
  turnsUsed: number
  maxTurns: number
  note?: string
}
export type NotaryKind = 'giro' | 'passo' | 'cancello' | 'sfida' | 'domanda' | 'dove'
/** T22e: a system state transition recorded in a notary entry. */
export type StateMove = { from?: string; to: string }
export type NotaryEntry = { seq: number; at: string; kind: NotaryKind; nodeId?: string; outcome?: string; verdict?: 'accettata' | 'respinta'; by?: string; text: string; prevHash: string; hash: string; state?: StateMove }
export type NotaryCheck = { ok: boolean; entries: number; brokenAt: number | null; problem: string | null }
export type RunView = { record: RunRecord; notary: NotaryEntry[]; check: NotaryCheck; whereNow: string; live: boolean }
export type RunBrief = { id: string; status: PipelineRunStatus; startedAt: string }
export type PipelineSummary = { id: string; name: string; goal: string; path: string; steps: number; gates: number; challenges: number; lastRun: RunBrief | null; waiting: number; error: string | null }
export type PipelineView = {
  id: string
  path: string
  pipeline: Pipeline | null
  hash: string | null
  error: string | null
  issues: PipelineIssue[]
  /** T22e: problems of the declared states (warnings only: they never block). */
  warnings: PipelineIssue[]
  spec: string | null
  specPath: string
  questions: PipelineQuestion[]
  questionsPath: string
  runs: RunRecord[]
  current: RunView | null
  agents: string[]
}
export type SaveOutcome = { status: 'saved'; hash: string } | { status: 'conflict'; hash: string | null } | { status: 'invalid'; issues: PipelineIssue[] }
export type InventoryItem = { id: string; kind: string; name: string; path: string; description: string; model: string | null; tools: string[]; plugin: string | null; origin: Origin; location: AgentLocation }
export type InferProgress = { stage: 'reading'; path: string; done: number; total: number } | { stage: 'asking' } | { stage: 'done' }
export type PipelineProposal = {
  read: string[]
  inventory: InventoryItem[]
  pipeline: Pipeline | null
  spec: string | null
  questions: PipelineQuestion[]
  weaknesses: string[]
  note: string
  issues: PipelineIssue[]
  valid: boolean
  updates: string | null
  renamed: [string, string][]
}
export type GateDecision = 'approve' | 'reject'

const optStr = (v: unknown) => v === undefined || isStr(v)
const optNum = (v: unknown) => v === undefined || isNum(v)
const isControl = oneOf<GateControl>('IN', 'ON')
const isActor = (v: unknown): v is PipelineActor => {
  if (!isObj(v)) return false
  if (v.type === 'agent') return keys(v, ['type', 'agentId']) && isStr(v.agentId)
  if (v.type === 'bot') return keys(v, ['type', 'botId']) && isStr(v.botId)
  return v.type === 'sub' && keys(v, ['type', 'agentId', 'name']) && isStr(v.agentId) && isStr(v.name)
}
const isOwner = (v: unknown): v is GateOwner => isObj(v) && (v.type === 'user' ? keys(v, ['type']) : v.type === 'agent' && keys(v, ['type', 'agentId']) && isStr(v.agentId))
const isPipelineNode = (v: unknown): v is PipelineNode => {
  if (!isObj(v) || !isStr(v.id)) return false
  if (v.kind === 'step')
    return (
      only(v, ['kind', 'id', 'actor', 'role'], ['access', 'checks', 'from', 'to']) &&
      optStr(v.from) &&
      optStr(v.to) &&
      isActor(v.actor) &&
      isStr(v.role) &&
      (v.access === undefined || oneOf<StepAccess>('read', 'edit')(v.access)) &&
      (v.checks === undefined || listOf((c: unknown): c is StepCheck => isObj(c) && keys(c, ['kind', 'label']) && isControl(c.kind) && isStr(c.label))(v.checks))
    )
  return (
    v.kind === 'gate' &&
    only(v, ['kind', 'id', 'label', 'schema', 'control'], ['owner', 'rule', 'command', 'timeout', 'from', 'to', 'onReject']) &&
    optStr(v.from) &&
    optStr(v.to) &&
    optStr(v.onReject) &&
    isStr(v.label) &&
    (v.owner === undefined || isOwner(v.owner)) &&
    oneOf<GateSchema>('HITL', 'HOTL', 'COMMAND')(v.schema) &&
    isControl(v.control) &&
    optStr(v.rule) &&
    optStr(v.command) &&
    optNum(v.timeout)
  )
}
const isEdge = (v: unknown): v is PipelineEdge =>
  isObj(v) && only(v, ['from', 'to', 'kind'], ['label']) && isStr(v.from) && isStr(v.to) && oneOf<EdgeKind>('handoff', 'challenge')(v.kind) && optStr(v.label)
export const isPipeline = (v: unknown): v is Pipeline =>
  isObj(v) &&
  only(v, ['version', 'id', 'name', 'goal', 'trigger', 'nodes', 'edges'], ['budget', 'states']) &&
  (v.states === undefined || listOf((x: unknown): x is PipelineState => isObj(x) && only(x, ['id', 'label'], ['description']) && isStr(x.id) && isStr(x.label) && optStr(x.description))(v.states)) &&
  isNum(v.version) &&
  isStr(v.id) &&
  isStr(v.name) &&
  isStr(v.goal) &&
  isStr(v.trigger) &&
  listOf(isPipelineNode)(v.nodes) &&
  listOf(isEdge)(v.edges) &&
  (v.budget === undefined || (isObj(v.budget) && only(v.budget, [], ['maxSteps', 'maxMinutes']) && optNum(v.budget.maxSteps) && optNum(v.budget.maxMinutes)))
const isIssue = (v: unknown): v is PipelineIssue => isObj(v) && keys(v, ['node', 'message']) && strOrNull(v.node) && isStr(v.message)
const isQuestion = (v: unknown): v is PipelineQuestion =>
  isObj(v) && only(v, ['id', 'text', 'default', 'blocks'], ['answer', 'answeredAt']) && isStr(v.id) && isStr(v.text) && isStr(v.default) && isStr(v.blocks) && optStr(v.answer) && optStr(v.answeredAt)
const isRunStatus = oneOf<PipelineRunStatus>('running', 'done', 'failed', 'stopped', 'interrupted')
const isNodeRun = (v: unknown): v is NodeRun =>
  isObj(v) &&
  only(v, ['state', 'attempts'], ['executor', 'startedAt', 'endedAt', 'note', 'deadline']) &&
  oneOf<NodeState>('pending', 'running', 'gate', 'blocked', 'done', 'rejected', 'failed')(v.state) &&
  isNum(v.attempts) &&
  ['executor', 'startedAt', 'endedAt', 'note', 'deadline'].every((k) => optStr(v[k]))
const isRunRecord = (v: unknown): v is RunRecord =>
  isObj(v) &&
  only(v, ['version', 'id', 'pipelineId', 'pipelineName', 'projectId', 'status', 'startedBy', 'startedAt', 'workdir', 'nodes', 'turnsUsed', 'maxTurns'], ['endedAt', 'sessionId', 'note']) &&
  ['id', 'pipelineId', 'pipelineName', 'projectId', 'startedAt', 'workdir'].every((k) => isStr(v[k])) &&
  isRunStatus(v.status) &&
  isStarter(v.startedBy) &&
  isObj(v.nodes) &&
  Object.values(v.nodes).every(isNodeRun) &&
  isNum(v.turnsUsed) &&
  isNum(v.maxTurns) &&
  optStr(v.endedAt) &&
  optStr(v.sessionId) &&
  optStr(v.note)
const isNotaryEntry = (v: unknown): v is NotaryEntry =>
  isObj(v) &&
  only(v, ['seq', 'at', 'kind', 'text', 'prevHash', 'hash'], ['nodeId', 'outcome', 'verdict', 'by', 'state']) &&
  (v.state === undefined || (isObj(v.state) && only(v.state, ['to'], ['from']) && isStr(v.state.to) && optStr(v.state.from))) &&
  isNum(v.seq) &&
  isStr(v.at) &&
  oneOf<NotaryKind>('giro', 'passo', 'cancello', 'sfida', 'domanda', 'dove')(v.kind) &&
  isStr(v.text) &&
  isStr(v.prevHash) &&
  isStr(v.hash) &&
  optStr(v.nodeId) &&
  optStr(v.outcome) &&
  optStr(v.by) &&
  (v.verdict === undefined || oneOf('accettata', 'respinta')(v.verdict))
export const isNotaryCheck = (v: unknown): v is NotaryCheck =>
  isObj(v) && keys(v, ['ok', 'entries', 'brokenAt', 'problem']) && isBool(v.ok) && isNum(v.entries) && orNull(isNum)(v.brokenAt) && strOrNull(v.problem)
export const isRunView = (v: unknown): v is RunView =>
  isObj(v) && keys(v, ['record', 'notary', 'check', 'whereNow', 'live']) && isRunRecord(v.record) && listOf(isNotaryEntry)(v.notary) && isNotaryCheck(v.check) && isStr(v.whereNow) && isBool(v.live)
export const isPipelineSummary = (v: unknown): v is PipelineSummary =>
  isObj(v) &&
  keys(v, ['id', 'name', 'goal', 'path', 'steps', 'gates', 'challenges', 'lastRun', 'waiting', 'error']) &&
  isStr(v.id) &&
  isStr(v.name) &&
  isStr(v.goal) &&
  isStr(v.path) &&
  isNum(v.steps) &&
  isNum(v.gates) &&
  isNum(v.challenges) &&
  (v.lastRun === null || (isObj(v.lastRun) && keys(v.lastRun, ['id', 'status', 'startedAt']) && isStr(v.lastRun.id) && isRunStatus(v.lastRun.status) && isStr(v.lastRun.startedAt))) &&
  isNum(v.waiting) &&
  strOrNull(v.error)
export const isPipelineView = (v: unknown): v is PipelineView =>
  isObj(v) &&
  keys(v, ['id', 'path', 'pipeline', 'hash', 'error', 'issues', 'warnings', 'spec', 'specPath', 'questions', 'questionsPath', 'runs', 'current', 'agents']) &&
  listOf(isIssue)(v.warnings) &&
  isStr(v.id) &&
  isStr(v.path) &&
  orNull(isPipeline)(v.pipeline) &&
  strOrNull(v.hash) &&
  strOrNull(v.error) &&
  listOf(isIssue)(v.issues) &&
  strOrNull(v.spec) &&
  isStr(v.specPath) &&
  listOf(isQuestion)(v.questions) &&
  isStr(v.questionsPath) &&
  listOf(isRunRecord)(v.runs) &&
  orNull(isRunView)(v.current) &&
  isStrArray(v.agents)
export const isSaveOutcome = (v: unknown): v is SaveOutcome =>
  isObj(v) &&
  ((v.status === 'saved' && keys(v, ['status', 'hash']) && isStr(v.hash)) ||
    (v.status === 'conflict' && keys(v, ['status', 'hash']) && strOrNull(v.hash)) ||
    (v.status === 'invalid' && keys(v, ['status', 'issues']) && listOf(isIssue)(v.issues)))
export const isInferProgress = (v: unknown): v is InferProgress =>
  isObj(v) &&
  ((v.stage === 'reading' && keys(v, ['stage', 'path', 'done', 'total']) && isStr(v.path) && isNum(v.done) && isNum(v.total)) ||
    ((v.stage === 'asking' || v.stage === 'done') && keys(v, ['stage'])))
const isInventoryItem = (v: unknown): v is InventoryItem =>
  isObj(v) &&
  keys(v, ['id', 'kind', 'name', 'path', 'description', 'model', 'tools', 'plugin', 'origin', 'location']) &&
  ['id', 'kind', 'name', 'path', 'description'].every((k) => isStr(v[k])) &&
  strOrNull(v.model) &&
  isStrArray(v.tools) &&
  strOrNull(v.plugin) &&
  isOrigin(v.origin) &&
  isAgentLocation(v.location)
export const isPipelineProposal = (v: unknown): v is PipelineProposal =>
  isObj(v) &&
  keys(v, ['read', 'inventory', 'pipeline', 'spec', 'questions', 'weaknesses', 'note', 'issues', 'valid', 'updates', 'renamed']) &&
  isStrArray(v.read) &&
  listOf(isInventoryItem)(v.inventory) &&
  orNull(isPipeline)(v.pipeline) &&
  strOrNull(v.spec) &&
  listOf(isQuestion)(v.questions) &&
  isStrArray(v.weaknesses) &&
  isStr(v.note) &&
  listOf(isIssue)(v.issues) &&
  isBool(v.valid) &&
  strOrNull(v.updates) &&
  Array.isArray(v.renamed) &&
  v.renamed.every((r) => Array.isArray(r) && r.length === 2 && r.every(isStr))

/* ---------- T10a: shape validators for the shared samples ---------- */

export const isSessionOwner = (v: unknown): v is SessionOwner =>
  isObj(v) && only(v, ['kind', 'id', 'title'], ['chatId']) && (v.kind === 'chat' || v.kind === 'terminal') && isStr(v.id) && isStr(v.title) && (v.chatId === undefined || isStr(v.chatId))
export const isOwnerChanged = (v: unknown): v is OwnerChanged =>
  isObj(v) && keys(v, ['claudeSessionId', 'owner']) && isStr(v.claudeSessionId) && orNull(isSessionOwner)(v.owner)
export const isFolderCheck = (v: unknown): v is FolderCheck =>
  isObj(v) &&
  keys(v, ['path', 'owner', 'repository', 'dirtyFiles']) &&
  isStr(v.path) &&
  (v.owner === null || (isObj(v.owner) && keys(v.owner, ['kind', 'id', 'title']))) &&
  isBool(v.repository) &&
  isNum(v.dirtyFiles)
export const isPausedNotice = (v: unknown): v is PausedNotice =>
  isObj(v) &&
  keys(v, ['terminalId', 'projectId', 'title', 'reason', 'idleMinutes']) &&
  isStr(v.terminalId) &&
  isStr(v.projectId) &&
  isStr(v.title) &&
  isStopReason(v.reason) &&
  isNum(v.idleMinutes)

/* ---------- T18a: Knowledge, the read-only sources ---------- */

/** The kind of a read-only item Rust reads (`knowledge.rs`). */
export type KnowledgeItemKind = 'memory' | 'chat' | 'session'
/** A row of a source group. `ref` is stable: `memory:<BOT>:SOUL.md`, `chat:<ID>`, `session:<ID>`. */
export type KnowledgeEntry = { ref: string; kind: KnowledgeItemKind; title: string; detail: string; date?: string }
export type BotMemories = { botId: string; botName: string; items: KnowledgeEntry[] }
export type KnowledgeSources = { placeId: string; memories: BotMemories[]; history: KnowledgeEntry[] }
export type KnowledgeLink = { kind: 'chat' | 'session' | 'bot'; id: string }
/** An item opened in a tab: Markdown, always read-only. */
export type KnowledgeDoc = { ref: string; kind: KnowledgeItemKind; title: string; text: string; readOnly: true; truncated: boolean; link?: KnowledgeLink }

const isItemKind = oneOf<KnowledgeItemKind>('memory', 'chat', 'session')
export const isKnowledgeEntry = (v: unknown): v is KnowledgeEntry =>
  isObj(v) && only(v, ['ref', 'kind', 'title', 'detail'], ['date']) && isStr(v.ref) && isItemKind(v.kind) && isStr(v.title) && isStr(v.detail) && (v.date === undefined || isStr(v.date))
export const isKnowledgeSources = (v: unknown): v is KnowledgeSources =>
  isObj(v) &&
  keys(v, ['placeId', 'memories', 'history']) &&
  isStr(v.placeId) &&
  Array.isArray(v.memories) &&
  v.memories.every((m) => isObj(m) && keys(m, ['botId', 'botName', 'items']) && isStr(m.botId) && isStr(m.botName) && Array.isArray(m.items) && m.items.every(isKnowledgeEntry)) &&
  Array.isArray(v.history) &&
  v.history.every(isKnowledgeEntry)
export const isKnowledgeDoc = (v: unknown): v is KnowledgeDoc =>
  isObj(v) &&
  only(v, ['ref', 'kind', 'title', 'text', 'readOnly', 'truncated'], ['link']) &&
  isStr(v.ref) &&
  isItemKind(v.kind) &&
  isStr(v.title) &&
  isStr(v.text) &&
  v.readOnly === true &&
  isBool(v.truncated) &&
  (v.link === undefined || (isObj(v.link) && keys(v.link, ['kind', 'id']) && oneOf('chat', 'session', 'bot')(v.link.kind) && isStr(v.link.id)))

/* ---------- T18b: MCP registry, agent MCP scope, call log ---------- */

export type McpSource = 'added' | 'repo' | 'plugin'
export type McpEntryTransport = 'stdio' | 'http' | 'sse'
export type EnvKind = 'plain' | 'secret' | 'file'
/** A variable or header as shown: a secret's value never comes back to the UI. */
export type EnvRowView = { key: string; kind: EnvKind; value?: string }
export type McpEntry = {
  id: string
  name: string
  source: McpSource
  transport: McpEntryTransport
  command: string
  args: string[]
  url: string
  env: EnvRowView[]
  headers: EnvRowView[]
  areas: string[]
  path?: string
  plugin?: string
  editable: boolean
  tools?: string[]
  readOnlyTools?: string[]
  testedAt?: string
}
export type McpPolicy = { ownAgentsGetAreaMcps: boolean; marketplaceAgentsGetAreaMcps: boolean }
export type McpRegistryView = { projectId: string; entries: McpEntry[]; policy: McpPolicy; secretStore: string; writable: boolean; warning?: string }
export type McpScopeRow = { entry: McpEntry; enabled: boolean; readOnly: boolean; explicit: boolean }
export type McpScopeView = {
  agentKey: string
  origin: 'own' | 'marketplace'
  recorded: boolean
  allAreaMcps: boolean
  own: McpScopeRow[]
  granted: McpScopeRow[]
  areas: string[]
  policy: McpPolicy
  applies: string
  writable: boolean
}
export type McpCall = {
  time: string
  agentKind: string
  agentId: string
  area?: string
  server: string
  tool: string
  entryId?: string
  ok: boolean
  durationMs: number
  /** T18d: `cortex_search`, the query's length (never the query). */
  queryLength?: number
  /** T18d: `cortex_search` / `cortex_read`, how many results (never the results). */
  results?: number
}
export type McpCallFilter = { entryId?: string; agentKind?: string; agentId?: string; area?: string }
/** A row of the «Add MCP» sheet. `value: null` on a secret row keeps the stored secret. */
export type EnvInput = { key: string; value: string | null; secret: boolean }
export type McpEntryInput = { id: string | null; name: string; transport: 'stdio' | 'http'; command: string; args: string[]; url: string; env: EnvInput[]; headers: EnvInput[]; areas: string[] }
export type McpChoice = { entryId: string; enabled: boolean; readOnly: boolean }

const isMcpSource = oneOf<McpSource>('added', 'repo', 'plugin')
const isMcpEntryTransport = oneOf<McpEntryTransport>('stdio', 'http', 'sse')
const isEnvRow = (v: unknown): v is EnvRowView =>
  isObj(v) && only(v, ['key', 'kind'], ['value']) && isStr(v.key) && oneOf<EnvKind>('plain', 'secret', 'file')(v.kind) && (v.kind === 'plain' ? isStr(v.value) : v.value === undefined)
const optStrArray = (v: unknown) => v === undefined || isStrArray(v)
export const isMcpEntry = (v: unknown): v is McpEntry =>
  isObj(v) &&
  only(v, ['id', 'name', 'source', 'transport', 'command', 'args', 'url', 'env', 'headers', 'areas', 'editable'], ['path', 'plugin', 'tools', 'readOnlyTools', 'testedAt']) &&
  isStr(v.id) &&
  isStr(v.name) &&
  isMcpSource(v.source) &&
  isMcpEntryTransport(v.transport) &&
  isStr(v.command) &&
  isStrArray(v.args) &&
  isStr(v.url) &&
  Array.isArray(v.env) &&
  v.env.every(isEnvRow) &&
  Array.isArray(v.headers) &&
  v.headers.every(isEnvRow) &&
  isStrArray(v.areas) &&
  isBool(v.editable) &&
  v.editable === (v.source === 'added') &&
  optStrArray(v.tools) &&
  optStrArray(v.readOnlyTools)
const isPolicy = (v: unknown): v is McpPolicy => isObj(v) && keys(v, ['ownAgentsGetAreaMcps', 'marketplaceAgentsGetAreaMcps']) && isBool(v.ownAgentsGetAreaMcps) && isBool(v.marketplaceAgentsGetAreaMcps)
export const isMcpRegistryView = (v: unknown): v is McpRegistryView =>
  isObj(v) && only(v, ['projectId', 'entries', 'policy', 'secretStore', 'writable'], ['warning']) && isStr(v.projectId) && Array.isArray(v.entries) && v.entries.every(isMcpEntry) && isPolicy(v.policy) && isStr(v.secretStore) && isBool(v.writable)
const isScopeRow = (v: unknown): v is McpScopeRow => isObj(v) && keys(v, ['entry', 'enabled', 'readOnly', 'explicit']) && isMcpEntry(v.entry) && isBool(v.enabled) && isBool(v.readOnly) && isBool(v.explicit)
export const isMcpScopeView = (v: unknown): v is McpScopeView =>
  isObj(v) &&
  keys(v, ['agentKey', 'origin', 'recorded', 'allAreaMcps', 'own', 'granted', 'areas', 'policy', 'applies', 'writable']) &&
  isStr(v.agentKey) &&
  oneOf<'own' | 'marketplace'>('own', 'marketplace')(v.origin) &&
  isBool(v.recorded) &&
  isBool(v.allAreaMcps) &&
  Array.isArray(v.own) &&
  v.own.every(isScopeRow) &&
  Array.isArray(v.granted) &&
  v.granted.every(isScopeRow) &&
  isStrArray(v.areas) &&
  isPolicy(v.policy) &&
  isStr(v.applies) &&
  isBool(v.writable)
export const isMcpCall = (v: unknown): v is McpCall =>
  isObj(v) &&
  only(v, ['time', 'agentKind', 'agentId', 'server', 'tool', 'ok', 'durationMs'], ['area', 'entryId', 'queryLength', 'results']) &&
  (v.queryLength === undefined || typeof v.queryLength === 'number') &&
  (v.results === undefined || typeof v.results === 'number') &&
  isStr(v.time) &&
  isStr(v.agentKind) &&
  isStr(v.agentId) &&
  isStr(v.server) &&
  isStr(v.tool) &&
  isBool(v.ok) &&
  isNum(v.durationMs) &&
  // Never arguments or results: the type has no place for them.
  !('arguments' in v) &&
  !('result' in v)

/* ---------- T18c: unified local search ---------- */

/** The source groups that are indexed (MCP servers are live sources, never indexed). */
export type SearchGroup = 'notes' | 'memories' | 'history'
/** What a result opens as: a note or file (path in `ref` after `file:`), or a read-only item. */
export type SearchHitKind = 'note' | 'file' | 'memory' | 'chat' | 'session'
export type SearchQuery = { query: string; areas?: string[]; groups?: SearchGroup[]; limit?: number }
export type SnippetPart = { text: string; match: boolean }
export type SearchHit = {
  areaId: string
  group: SearchGroup
  kind: SearchHitKind
  /** `file:<path>`, or the T18a reference (`memory:…`, `chat:…`, `session:…`). */
  ref: string
  title: string
  snippet: SnippetPart[]
  /** 1-based line of the first match in the item's text (absent: the match is in the title). */
  line?: number
  /** The first word found, as written in the text. */
  term?: string
  /** T21d: the snippet is already plain text cut on words (Rust); shown as is. */
  plain?: boolean
}
export type IndexState = 'waiting' | 'indexing' | 'ready' | 'cancelled' | 'failed'
export type IndexStatus = { state: IndexState; done: number; total: number; items: number; inMemory: boolean; message?: string }
export type SearchResults = { hits: SearchHit[]; truncated: boolean; status: IndexStatus }

const isSearchGroup = oneOf<SearchGroup>('notes', 'memories', 'history')
const isHitKind = oneOf<SearchHitKind>('note', 'file', 'memory', 'chat', 'session')
export const isIndexStatus = (v: unknown): v is IndexStatus =>
  isObj(v) &&
  only(v, ['state', 'done', 'total', 'items', 'inMemory'], ['message']) &&
  oneOf<IndexState>('waiting', 'indexing', 'ready', 'cancelled', 'failed')(v.state) &&
  isNum(v.done) &&
  isNum(v.total) &&
  isNum(v.items) &&
  isBool(v.inMemory) &&
  (v.message === undefined || isStr(v.message))
export const isSearchHit = (v: unknown): v is SearchHit =>
  isObj(v) &&
  only(v, ['areaId', 'group', 'kind', 'ref', 'title', 'snippet'], ['line', 'term', 'plain']) &&
  isStr(v.areaId) &&
  isSearchGroup(v.group) &&
  isHitKind(v.kind) &&
  isStr(v.ref) &&
  isStr(v.title) &&
  Array.isArray(v.snippet) &&
  v.snippet.every((p) => isObj(p) && keys(p, ['text', 'match']) && isStr(p.text) && isBool(p.match)) &&
  (v.line === undefined || isNum(v.line)) &&
  (v.term === undefined || isStr(v.term)) &&
  (v.plain === undefined || isBool(v.plain))
export const isSearchResults = (v: unknown): v is SearchResults =>
  isObj(v) && keys(v, ['hits', 'truncated', 'status']) && Array.isArray(v.hits) && v.hits.every(isSearchHit) && isBool(v.truncated) && isIndexStatus(v.status)

/* ---------- T20b: «To triage» ---------- */

/** A note of an area tagged `triage`, as the Attention page lists it (`list_triage`). */
export type TriageItem = {
  key: string
  projectId: string
  areaName: string
  path: string
  title: string
  date: string
  handled: boolean
  handledBy: string | null
  handledAt: string | null
  tasks: number
}
export const isTriageItem = (v: unknown): v is TriageItem =>
  isObj(v) &&
  keys(v, ['key', 'projectId', 'areaName', 'path', 'title', 'date', 'handled', 'handledBy', 'handledAt', 'tasks']) &&
  isStr(v.key) &&
  isStr(v.projectId) &&
  isStr(v.areaName) &&
  isStr(v.path) &&
  isStr(v.title) &&
  isStr(v.date) &&
  isBool(v.handled) &&
  (v.handledBy === null || isStr(v.handledBy)) &&
  (v.handledAt === null || isStr(v.handledAt)) &&
  isNum(v.tasks)

/* ---------- T23a: pinned notes (Rust: `pins::PinsView`, `pins::PinsChanged`) ---------- */

/** An area's pinned notes in display order, and those found deleted during this launch (newest last). */
export type PinsView = { projectId: string; paths: string[]; dropped: string[] }
/** The `pins-changed` event. */
export type PinsChanged = { projectId: string }

/** T23b: where `cortex-open` sends the UI (the quick switcher's code navigates). */
export type CortexOpenTarget = 'area' | 'note' | 'pane' | 'pipeline' | 'bot'
export type CortexOpen = { actionId: string; target: CortexOpenTarget; projectId?: string; path?: string; pane?: string; pipelineId?: string; botId?: string }
/** T23b: a Cortex action (its transcript line and the toast); also the `cortex-action` event. */
export type CortexActionState = 'done' | 'undone' | 'pending' | 'cancelled'
export type CortexAction = { id: string; chatId: string; tool: string; at: string; state: CortexActionState; text: string; undoable: boolean; projectId?: string; path?: string; open?: CortexOpen }

export const isCortexOpen = (v: unknown): v is CortexOpen =>
  isObj(v) &&
  only(v, ['actionId', 'target'], ['projectId', 'path', 'pane', 'pipelineId', 'botId']) &&
  isStr(v.actionId) &&
  ['area', 'note', 'pane', 'pipeline', 'bot'].includes(v.target as string) &&
  ['projectId', 'path', 'pane', 'pipelineId', 'botId'].every((k) => v[k] === undefined || isStr(v[k]))
export const isCortexAction = (v: unknown): v is CortexAction =>
  isObj(v) &&
  only(v, ['id', 'chatId', 'tool', 'at', 'state', 'text', 'undoable'], ['projectId', 'path', 'open']) &&
  isStr(v.id) &&
  isStr(v.chatId) &&
  isStr(v.tool) &&
  isStr(v.at) &&
  ['done', 'undone', 'pending', 'cancelled'].includes(v.state as string) &&
  isStr(v.text) &&
  typeof v.undoable === 'boolean' &&
  (v.projectId === undefined || isStr(v.projectId)) &&
  (v.path === undefined || isStr(v.path)) &&
  (v.open === undefined || isCortexOpen(v.open))

export const isPinsView = (v: unknown): v is PinsView => isObj(v) && keys(v, ['projectId', 'paths', 'dropped']) && isStr(v.projectId) && isStrArray(v.paths) && isStrArray(v.dropped)

/* ---------- T22c: area icons (Rust: `area_icons::AreaIconView`) ---------- */

export type AreaIconKind = 'emoji' | 'lucide' | 'image'
/** An area's icon. `value`: the emoji, the lucide name, or the stored file name; `dataUrl`: the image
 *  (`image` only), `null` when its file is gone (the initials show instead). */
export type AreaIconView = { projectId: string; kind: AreaIconKind; value: string; dataUrl: string | null }

export const isAreaIconView = (v: unknown): v is AreaIconView =>
  isObj(v) && keys(v, ['projectId', 'kind', 'value', 'dataUrl']) && isStr(v.projectId) && oneOf<AreaIconKind>('emoji', 'lucide', 'image')(v.kind) && isStr(v.value) && (v.dataUrl === null || isStr(v.dataUrl))
