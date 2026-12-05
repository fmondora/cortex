// Tipi IPC, scritti a mano come specchio delle struct Rust (`serde(rename_all = "camelCase")`).
// Gli esempi in `tauri/ipc-samples/` sono letti sia da `cargo test` sia da `src/test/ipc.test.ts`,
// che li passa ai validatori qui sotto: se Rust cambia forma, il test TS lo dice.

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

export type AppSettings = {
  version: number
  themeId: string
  variant: Variant
  sidebar2Collapsed: boolean
  lastLocation: Location | null
}

export type AppSettingsPatch = Partial<Omit<AppSettings, 'version'>>

export type ThemeMeta = { id: string; name: string; custom: boolean }

export type BootInfo = {
  appVersion: string
  dataDir: DataDirInfo
  projects: ProjectsLoad
  settings: AppSettings
  settingsWarning: string | null
  themes: ThemeMeta[]
  smoke: boolean
  /** `"chat"` con `CORTEX_SMOKE=chat` (solo build di debug). */
  smokeMode: string | null
}

export type SmokeReport = { rendered: boolean; theme: string; projects: number; missing: number }

export type CortexErrorKind = 'readOnly' | 'io' | 'invalidData' | 'notAvailable' | 'notFound' | 'conflict'
const ERROR_KINDS: CortexErrorKind[] = ['readOnly', 'io', 'invalidData', 'notAvailable', 'notFound', 'conflict']
export type CortexError = { kind: CortexErrorKind; message: string }

/* ---------- Chat (chiavi come i file Swift: projectID, claudeSessionID, …) ---------- */

export type ChatMode = 'readOnly' | 'plan' | 'edit'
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
}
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
  messages: Message[]
}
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
export type CreateChatOpts = { mode?: ChatMode; workspace?: ChatWorkspace }
export type PermissionGrant = { kind: 'rule'; rule: string } | { kind: 'projectServers' } | { kind: 'editMode' }
export type GrantScope = 'chat' | 'project'
export type Suggestion =
  | { kind: 'rule'; rule: string; alternative: string | null; note: string | null }
  | { kind: 'enableProjectServers'; server: string }
  | { kind: 'switchToEdit' }
  | { kind: 'alreadyAllowed'; text: string }
  | { kind: 'explain'; text: string }

/* ---------- Validatori (piccoli, senza dipendenze) ---------- */

type Obj = Record<string, unknown>
const isObj = (v: unknown): v is Obj => typeof v === 'object' && v !== null && !Array.isArray(v)
const isStr = (v: unknown): v is string => typeof v === 'string'
const isBool = (v: unknown): v is boolean => typeof v === 'boolean'
const isNum = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v)
const orNull = <T>(f: (v: unknown) => v is T) => (v: unknown): v is T | null => v === null || f(v)
/** Le chiavi devono essere esattamente queste: niente campi in più o in meno. */
const keys = (v: Obj, ks: string[]) => Object.keys(v).length === ks.length && ks.every((k) => k in v)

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
const isLocation = (v: unknown): v is Location => isObj(v) && keys(v, ['kind', 'id']) && isStr(v.kind) && isStr(v.id)

export function isAppSettings(v: unknown): v is AppSettings {
  return (
    isObj(v) &&
    keys(v, ['version', 'themeId', 'variant', 'sidebar2Collapsed', 'lastLocation']) &&
    isNum(v.version) &&
    isStr(v.themeId) &&
    isVariant(v.variant) &&
    isBool(v.sidebar2Collapsed) &&
    orNull(isLocation)(v.lastLocation)
  )
}

export function isAppSettingsPatch(v: unknown): v is AppSettingsPatch {
  if (!isObj(v)) return false
  const allowed = ['themeId', 'variant', 'sidebar2Collapsed', 'lastLocation']
  return (
    Object.keys(v).every((k) => allowed.includes(k)) &&
    (!('themeId' in v) || isStr(v.themeId)) &&
    (!('variant' in v) || isVariant(v.variant)) &&
    (!('sidebar2Collapsed' in v) || isBool(v.sidebar2Collapsed)) &&
    (!('lastLocation' in v) || orNull(isLocation)(v.lastLocation))
  )
}

const isThemeMeta = (v: unknown): v is ThemeMeta => isObj(v) && keys(v, ['id', 'name', 'custom']) && isStr(v.id) && isStr(v.name) && isBool(v.custom)

export function isBootInfo(v: unknown): v is BootInfo {
  return (
    isObj(v) &&
    keys(v, ['appVersion', 'dataDir', 'projects', 'settings', 'settingsWarning', 'themes', 'smoke', 'smokeMode']) &&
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

/* ---------- Chat: validatori di forma per gli esempi condivisi ---------- */

const oneOf = <T extends string>(...xs: T[]) => (v: unknown): v is T => typeof v === 'string' && (xs as string[]).includes(v)
const isRole = oneOf<Role>('user', 'assistant', 'system', 'tool')
const isStatus = oneOf<MessageStatus>('streaming', 'complete', 'interrupted', 'error')
const isMode = oneOf<ChatMode>('readOnly', 'plan', 'edit')
const isFailureKind = oneOf<FailureKind>('generic', 'claudeNotFound', 'notAuthenticated', 'rateLimited', 'sessionNotFound', 'launch', 'exitCode', 'signal', 'stderrOnly', 'workspaceMissing', 'sessionInUse', 'malformedOutput', 'network')
const isStrArray = (v: unknown): v is string[] => Array.isArray(v) && v.every(isStr)
/** Solo chiavi permesse, quelle richieste presenti. */
const only = (v: Obj, required: string[], optional: string[] = []) => required.every((k) => k in v) && Object.keys(v).every((k) => required.includes(k) || optional.includes(k))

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
const isPermissions = (v: unknown): v is ChatPermissions => isObj(v) && keys(v, ['bash', 'bashRules', 'projectServers', 'mcp', 'mcpRules'])

export const isMessage = (v: unknown): v is Message =>
  isObj(v) &&
  only(v, ['id', 'role', 'text', 'date', 'status'], ['tool', 'failure', 'permissionNotice']) &&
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
    ['claudeSessionID', 'updatedAt', 'model', 'lastTurnDirectory', 'archived', 'resumeSummaryPending', 'workspaceLost', 'turnActive', 'lastRun'],
  ) &&
  isMode(v.mode) &&
  isWorkspace(v.workspace) &&
  isPermissions(v.permissions) &&
  Array.isArray(v.messages) &&
  v.messages.every(isMessage)

export const isChatSummary = (v: unknown): v is ChatSummary =>
  isObj(v) &&
  only(v, ['id', 'title', 'workspace', 'mode', 'createdAt', 'updatedAt', 'archived', 'lastTurn', 'permissions', 'knownMCPServers'], ['preview']) &&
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
