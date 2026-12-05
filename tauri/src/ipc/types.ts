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
}

export type SmokeReport = { rendered: boolean; theme: string; projects: number; missing: number }

export type CortexErrorKind = 'readOnly' | 'io' | 'invalidData' | 'notAvailable'
export type CortexError = { kind: CortexErrorKind; message: string }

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
    keys(v, ['appVersion', 'dataDir', 'projects', 'settings', 'settingsWarning', 'themes', 'smoke']) &&
    isStr(v.appVersion) &&
    isDataDirInfo(v.dataDir) &&
    isProjectsLoad(v.projects) &&
    isAppSettings(v.settings) &&
    orNull(isStr)(v.settingsWarning) &&
    Array.isArray(v.themes) &&
    v.themes.every(isThemeMeta) &&
    isBool(v.smoke)
  )
}

export function isSmokeReport(v: unknown): v is SmokeReport {
  return isObj(v) && keys(v, ['rendered', 'theme', 'projects', 'missing']) && isBool(v.rendered) && isStr(v.theme) && isNum(v.projects) && isNum(v.missing)
}

export function isCortexError(v: unknown): v is CortexError {
  return isObj(v) && keys(v, ['kind', 'message']) && ['readOnly', 'io', 'invalidData', 'notAvailable'].includes(v.kind as string) && isStr(v.message)
}
