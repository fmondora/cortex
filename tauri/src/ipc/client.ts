// Wrapper tipizzati di `invoke`. Il resto dell'app parla con Rust solo da qui.

import { Channel, invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { open } from '@tauri-apps/plugin-dialog'
import {
  isBootInfo,
  isCortexError,
  type AgentInfo,
  type AgentKind,
  type Attention,
  type AttentionAction,
  type AttentionsLoad,
  type Focus,
  type FullSettings,
  type FullSettingsPatch,
  type RunningItem,
  type ThemeMeta,
  type ThemesLoad,
  type ApproveResult,
  type AppSettings,
  type AppSettingsPatch,
  type BootInfo,
  type ChatEvent,
  type ChatIndex,
  type ChatMode,
  type ChatSummary,
  type ChatWorkspace,
  type Conversation,
  type CortexError,
  type CreateChatOpts,
  type DataDirInfo,
  type GrantScope,
  type LockOwner,
  type PermissionGrant,
  type Project,
  type ProjectsLoad,
  type SessionDiff,
  type SessionLogEvent,
  type SessionsLoad,
  type SessionView,
  type SmokeReport,
  type Suggestion,
  type TerminalActivityKind,
  type TerminalInfo,
  type TerminalProgram,
  type TerminalSettings,
  type TerminalsLoad,
  type FileContent,
  type FilesChanged,
  type FileStatus,
  type FileTree,
  type Hit,
  type TextFormat,
  type WriteOutcome,
} from './types'

export type OnChatEvent = (e: ChatEvent) => void
/** Byte del PTY (UTF-8 mai spezzato a metà carattere da Rust). */
export type OnTerminalData = (bytes: Uint8Array) => void
export type OnSessionLog = (e: SessionLogEvent) => void

/** Eventi globali da Rust (watcher, lock, cancello delle scritture). */
export type AppEvents = {
  projectsChanged(): void
  chatsChanged(projectId: string): void
  lockChanged(path: string, owner: LockOwner | null): void
  readonlyChanged(info: DataDirInfo): void
  terminalsChanged(projectId: string): void
  terminalActivity(id: string, kind: TerminalActivityKind): void
  sessionsChanged(projectId: string): void
  attentionsChanged(): void
  runningChanged(): void
  filesChanged(e: FilesChanged): void
  /** Rust sta per chiudere: salvare le note e rispondere con `filesFlushed`. */
  flushFiles(): void
}

export type IpcClient = {
  bootInfo(): Promise<BootInfo>
  listProjects(): Promise<ProjectsLoad>
  setSettings(patch: AppSettingsPatch): Promise<AppSettings>
  smokeReport(report: SmokeReport): Promise<void>

  /** Cartella scelta dall'utente (finestra di sistema), `null` se annulla. */
  pickFolder(): Promise<string | null>
  addProject(path: string): Promise<Project>
  removeProject(id: string): Promise<void>
  renameProject(id: string, name: string): Promise<Project>
  setProjectTheme(id: string, themeId: string | null): Promise<Project>

  listChats(projectId: string): Promise<ChatIndex>
  loadChat(projectId: string, chatId: string): Promise<Conversation>
  createChat(projectId: string, opts?: CreateChatOpts): Promise<ChatSummary>
  renameChat(projectId: string, chatId: string, title: string): Promise<ChatSummary>
  archiveChat(projectId: string, chatId: string): Promise<ChatSummary>
  unarchiveChat(projectId: string, chatId: string): Promise<ChatSummary>
  duplicateChat(projectId: string, chatId: string): Promise<ChatSummary>
  setChatMode(projectId: string, chatId: string, mode: ChatMode, confirmMainFolderWrite?: boolean): Promise<ChatSummary>
  setChatWorkspace(projectId: string, chatId: string, workspace: ChatWorkspace): Promise<ChatSummary>
  listWorkspaces(projectId: string): Promise<ChatWorkspace[]>
  sendMessage(projectId: string, chatId: string, text: string, onEvent: OnChatEvent): Promise<string>
  retryTurn(projectId: string, chatId: string, onEvent: OnChatEvent): Promise<string>
  stopTurn(chatId: string): Promise<void>
  continueWaiting(chatId: string): Promise<void>
  allowDenied(projectId: string, chatId: string, noticeId: string, rule: PermissionGrant, scope: GrantScope, confirmMainFolderWrite: boolean, onEvent: OnChatEvent): Promise<string | null>
  dismissNotice(projectId: string, chatId: string, noticeId: string): Promise<void>
  noticeSuggestions(projectId: string, chatId: string, noticeId: string): Promise<Suggestion[]>
  restartWithSummary(projectId: string, chatId: string, onEvent: OnChatEvent): Promise<string | null>
  lockStatus(path: string): Promise<LockOwner | null>
  smokeChatReport(projectId: string, chatId: string): Promise<void>

  listAgents(): Promise<AgentInfo[]>
  detectAgents(force?: boolean): Promise<AgentInfo[]>

  listTerminals(projectId: string): Promise<TerminalsLoad>
  /** Nuovo terminale nella griglia vera della vista; `force` = conferma su una cartella già in scrittura. */
  openTerminal(projectId: string, program: TerminalProgram, workspace: ChatWorkspace, cols: number, rows: number, force: boolean, onData: OnTerminalData): Promise<TerminalInfo>
  reopenTerminal(projectId: string, id: string, cols: number, rows: number, force: boolean, onData: OnTerminalData): Promise<TerminalInfo>
  writeTerminal(id: string, data: string): Promise<void>
  resizeTerminal(id: string, cols: number, rows: number): Promise<void>
  closeTerminal(id: string): Promise<void>
  terminalSettings(): Promise<TerminalSettings>
  setTerminalSettings(settings: TerminalSettings): Promise<TerminalSettings>

  listSessions(projectId: string): Promise<SessionsLoad>
  startSession(projectId: string, prompt: string, agentId: AgentKind, title: string | null, onLog: OnSessionLog): Promise<SessionView>
  attachSessionLog(sessionId: string, onLog: OnSessionLog): Promise<string>
  sessionDiff(sessionId: string): Promise<SessionDiff>
  approveSession(sessionId: string): Promise<ApproveResult>
  discardSession(sessionId: string): Promise<void>
  stopSession(sessionId: string): Promise<void>

  smokeTerminalReport(projectId: string, terminalId: string, received: boolean): Promise<void>
  smokeSessionReport(sessionId: string, diffFiles: number): Promise<void>

  listAttentions(): Promise<AttentionsLoad>
  resolveAttention(id: string, action: AttentionAction): Promise<Attention>
  listRunning(): Promise<RunningItem[]>
  stopRunning(id: string): Promise<void>
  /** Ciò che è a schermo con la finestra in primo piano: niente Attenzioni per quello. */
  setFocus(focus: Focus): Promise<void>
  getAppSettings(): Promise<FullSettings>
  setAppSettings(patch: FullSettingsPatch): Promise<FullSettings>
  listThemes(): Promise<ThemesLoad>
  /** File JSON scelto dall'utente (finestra di sistema), `null` se annulla. */
  pickThemeFile(): Promise<string | null>
  importTheme(path: string): Promise<ThemeMeta>
  smokeAttentionFile(id: string): Promise<Attention | null>
  smokeAttentionReport(attentionId: string | null, terminalId: string, persistedOpen: boolean): Promise<void>

  scanFiles(projectId: string): Promise<FileTree>
  readFile(projectId: string, path: string): Promise<FileContent>
  fileStatus(projectId: string, path: string): Promise<FileStatus>
  /** `expectedHash` = impronta dell'ultima lettura o scrittura; `null` = scrivi comunque. */
  writeNote(projectId: string, path: string, text: string, expectedHash: string | null, format: TextFormat): Promise<WriteOutcome>
  renamePath(projectId: string, path: string, newName: string): Promise<string>
  createNote(projectId: string, dir: string, templateId: string, title: string, body: string): Promise<string>
  quickOpen(projectId: string, query: string, limit?: number): Promise<Hit[]>
  smokeFilesWrite(projectId: string, path: string, text: string): Promise<void>
  smokeFilesContains(projectId: string, path: string, needle: string): Promise<boolean>
  smokeFilesReport(report: Record<string, unknown>): Promise<void>
  /** Le note sono salvate (o messe in copia): Rust può chiudere. */
  filesFlushed(): Promise<void>

  /** Si iscrive agli eventi globali; restituisce la funzione per disiscriversi. */
  subscribe(handlers: AppEvents): Promise<() => void>
}

/** Ogni errore diventa un `CortexError` (`{ kind, message }`), anche quelli che non vengono da Rust. */
export function toCortexError(e: unknown): CortexError {
  if (isCortexError(e)) return e
  return { kind: 'io', message: e instanceof Error ? e.message : String(e) }
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args)
  } catch (e) {
    throw toCortexError(e)
  }
}

/** Un Channel per turno: gli eventi arrivano in ordine, solo a chi ha avviato il turno. */
function channel(onEvent: OnChatEvent): Channel<ChatEvent> {
  const ch = new Channel<ChatEvent>()
  ch.onmessage = onEvent
  return ch
}

/** Channel grezzo del PTY: Rust manda byte (`InvokeResponseBody::Raw`), qui arriva un `ArrayBuffer`. */
function bytesChannel(onData: OnTerminalData): Channel<unknown> {
  const ch = new Channel<unknown>()
  ch.onmessage = (data) => onData(toBytes(data))
  return ch
}

export function toBytes(data: unknown): Uint8Array {
  if (data instanceof Uint8Array) return data
  if (data instanceof ArrayBuffer) return new Uint8Array(data)
  if (Array.isArray(data)) return Uint8Array.from(data as number[])
  return new Uint8Array()
}

function logChannel(onLog: OnSessionLog): Channel<SessionLogEvent> {
  const ch = new Channel<SessionLogEvent>()
  ch.onmessage = onLog
  return ch
}

export const tauriClient: IpcClient = {
  async bootInfo() {
    const b = await call<unknown>('boot_info')
    if (!isBootInfo(b)) throw { kind: 'invalidData', message: 'Risposta di avvio inattesa dal processo Rust.' } satisfies CortexError
    return b
  },
  listProjects: () => call<ProjectsLoad>('list_projects'),
  setSettings: (patch) => call<AppSettings>('set_settings', { patch }),
  smokeReport: (report) => call<void>('smoke_report', { report }),

  async pickFolder() {
    const picked = await open({ directory: true, multiple: false, title: 'Scegli la cartella del progetto' })
    return typeof picked === 'string' ? picked : null
  },
  addProject: (path) => call<Project>('add_project', { path }),
  removeProject: (id) => call<void>('remove_project', { id }),
  renameProject: (id, name) => call<Project>('rename_project', { id, name }),
  setProjectTheme: (id, themeId) => call<Project>('set_project_theme', { id, themeId }),

  listChats: (projectId) => call<ChatIndex>('list_chats', { projectId }),
  loadChat: (projectId, chatId) => call<Conversation>('load_chat', { projectId, chatId }),
  createChat: (projectId, opts) => call<ChatSummary>('create_chat', { projectId, opts: opts ?? null }),
  renameChat: (projectId, chatId, title) => call<ChatSummary>('rename_chat', { projectId, chatId, title }),
  archiveChat: (projectId, chatId) => call<ChatSummary>('archive_chat', { projectId, chatId }),
  unarchiveChat: (projectId, chatId) => call<ChatSummary>('unarchive_chat', { projectId, chatId }),
  duplicateChat: (projectId, chatId) => call<ChatSummary>('duplicate_chat', { projectId, chatId }),
  setChatMode: (projectId, chatId, mode, confirmMainFolderWrite) => call<ChatSummary>('set_chat_mode', { projectId, chatId, mode, confirmMainFolderWrite: confirmMainFolderWrite ?? null }),
  setChatWorkspace: (projectId, chatId, workspace) => call<ChatSummary>('set_chat_workspace', { projectId, chatId, workspace }),
  listWorkspaces: (projectId) => call<ChatWorkspace[]>('list_workspaces', { projectId }),
  sendMessage: (projectId, chatId, text, onEvent) => call<string>('send_message', { projectId, chatId, text, onEvent: channel(onEvent) }),
  retryTurn: (projectId, chatId, onEvent) => call<string>('retry_turn', { projectId, chatId, onEvent: channel(onEvent) }),
  stopTurn: (chatId) => call<void>('stop_turn', { chatId }),
  continueWaiting: (chatId) => call<void>('continue_waiting', { chatId }),
  allowDenied: (projectId, chatId, noticeId, rule, scope, confirmMainFolderWrite, onEvent) =>
    call<string | null>('allow_denied', { projectId, chatId, noticeId, rule, scope, confirmMainFolderWrite, onEvent: channel(onEvent) }),
  dismissNotice: (projectId, chatId, noticeId) => call<void>('dismiss_notice', { projectId, chatId, noticeId }),
  noticeSuggestions: (projectId, chatId, noticeId) => call<Suggestion[]>('notice_suggestions', { projectId, chatId, noticeId }),
  restartWithSummary: (projectId, chatId, onEvent) => call<string | null>('restart_with_summary', { projectId, chatId, onEvent: channel(onEvent) }),
  lockStatus: (path) => call<LockOwner | null>('lock_status', { path }),
  smokeChatReport: (projectId, chatId) => call<void>('smoke_chat_report', { projectId, chatId }),

  listAgents: () => call<AgentInfo[]>('list_agents'),
  detectAgents: (force) => call<AgentInfo[]>('detect_agents', { force: force ?? null }),

  listTerminals: (projectId) => call<TerminalsLoad>('list_terminals', { projectId }),
  openTerminal: (projectId, program, workspace, cols, rows, force, onData) =>
    call<TerminalInfo>('open_terminal', { projectId, program, workspace, cols, rows, force, onData: bytesChannel(onData) }),
  reopenTerminal: (projectId, id, cols, rows, force, onData) => call<TerminalInfo>('reopen_terminal', { projectId, id, cols, rows, force, onData: bytesChannel(onData) }),
  writeTerminal: (id, data) => call<void>('write_terminal', { id, data }),
  resizeTerminal: (id, cols, rows) => call<void>('resize_terminal', { id, cols, rows }),
  closeTerminal: (id) => call<void>('close_terminal', { id }),
  terminalSettings: () => call<TerminalSettings>('terminal_settings'),
  setTerminalSettings: (settings) => call<TerminalSettings>('set_terminal_settings', { settings }),

  listSessions: (projectId) => call<SessionsLoad>('list_sessions', { projectId }),
  startSession: (projectId, prompt, agentId, title, onLog) => call<SessionView>('start_session', { projectId, prompt, agentId, title, onLog: logChannel(onLog) }),
  attachSessionLog: (sessionId, onLog) => call<string>('attach_session_log', { sessionId, onLog: logChannel(onLog) }),
  sessionDiff: (sessionId) => call<SessionDiff>('session_diff', { sessionId }),
  approveSession: (sessionId) => call<ApproveResult>('approve_session', { sessionId }),
  discardSession: (sessionId) => call<void>('discard_session', { sessionId }),
  stopSession: (sessionId) => call<void>('stop_session', { sessionId }),

  smokeTerminalReport: (projectId, terminalId, received) => call<void>('smoke_terminal_report', { projectId, terminalId, received }),
  smokeSessionReport: (sessionId, diffFiles) => call<void>('smoke_session_report', { sessionId, diffFiles }),

  listAttentions: () => call<AttentionsLoad>('list_attentions'),
  resolveAttention: (id, action) => call<Attention>('resolve_attention', { id, action }),
  listRunning: () => call<RunningItem[]>('list_running'),
  stopRunning: (id) => call<void>('stop_running', { id }),
  setFocus: (focus) => call<void>('set_focus', { focus }),
  getAppSettings: () => call<FullSettings>('get_app_settings'),
  setAppSettings: (patch) => call<FullSettings>('set_app_settings', { patch }),
  listThemes: () => call<ThemesLoad>('list_themes'),
  async pickThemeFile() {
    const picked = await open({ directory: false, multiple: false, title: 'Scegli il file JSON del tema', filters: [{ name: 'Tema (JSON)', extensions: ['json'] }] })
    return typeof picked === 'string' ? picked : null
  },
  importTheme: (path) => call<ThemeMeta>('import_theme', { path }),
  smokeAttentionFile: (id) => call<Attention | null>('smoke_attention_file', { id }),
  smokeAttentionReport: (attentionId, terminalId, persistedOpen) => call<void>('smoke_attention_report', { attentionId, terminalId, persistedOpen }),

  scanFiles: (projectId) => call<FileTree>('scan_files', { projectId }),
  readFile: (projectId, path) => call<FileContent>('read_file', { projectId, path }),
  fileStatus: (projectId, path) => call<FileStatus>('file_status', { projectId, path }),
  writeNote: (projectId, path, text, expectedHash, format) => call<WriteOutcome>('write_note', { projectId, path, text, expectedHash, format }),
  renamePath: (projectId, path, newName) => call<string>('rename_path', { projectId, path, newName }),
  createNote: (projectId, dir, templateId, title, body) => call<string>('create_note', { projectId, dir, templateId, title, body }),
  quickOpen: (projectId, query, limit) => call<Hit[]>('quick_open', { projectId, query, limit: limit ?? null }),
  smokeFilesWrite: (projectId, path, text) => call<void>('smoke_files_write', { projectId, path, text }),
  smokeFilesContains: (projectId, path, needle) => call<boolean>('smoke_files_contains', { projectId, path, needle }),
  smokeFilesReport: (report) => call<void>('smoke_files_report', { report }),
  filesFlushed: () => call<void>('files_flushed'),

  async subscribe(h) {
    const offs = await Promise.all([
      listen('projects-changed', () => h.projectsChanged()),
      listen<{ projectId: string }>('chats-changed', (e) => h.chatsChanged(e.payload.projectId)),
      listen<{ path: string; owner: LockOwner | null }>('lock-changed', (e) => h.lockChanged(e.payload.path, e.payload.owner)),
      listen<DataDirInfo>('readonly-changed', (e) => h.readonlyChanged(e.payload)),
      listen<{ projectId: string }>('terminals-changed', (e) => h.terminalsChanged(e.payload.projectId)),
      listen<{ id: string; kind: TerminalActivityKind }>('terminal-activity', (e) => h.terminalActivity(e.payload.id, e.payload.kind)),
      listen<{ projectId: string }>('sessions-changed', (e) => h.sessionsChanged(e.payload.projectId)),
      listen('attentions-changed', () => h.attentionsChanged()),
      listen('running-changed', () => h.runningChanged()),
      listen<FilesChanged>('files-changed', (e) => h.filesChanged(e.payload)),
      listen('flush-files', () => h.flushFiles()),
    ])
    return () => offs.forEach((off) => off())
  },
}
