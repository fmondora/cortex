// Wrapper tipizzati di `invoke`. Il resto dell'app parla con Rust solo da qui.

import { Channel, invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { open } from '@tauri-apps/plugin-dialog'
import {
  isBootInfo,
  isCortexError,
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
  type SmokeReport,
  type Suggestion,
} from './types'

export type OnChatEvent = (e: ChatEvent) => void

/** Eventi globali da Rust (watcher, lock, cancello delle scritture). */
export type AppEvents = {
  projectsChanged(): void
  chatsChanged(projectId: string): void
  lockChanged(path: string, owner: LockOwner | null): void
  readonlyChanged(info: DataDirInfo): void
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

  async subscribe(h) {
    const offs = await Promise.all([
      listen('projects-changed', () => h.projectsChanged()),
      listen<{ projectId: string }>('chats-changed', (e) => h.chatsChanged(e.payload.projectId)),
      listen<{ path: string; owner: LockOwner | null }>('lock-changed', (e) => h.lockChanged(e.payload.path, e.payload.owner)),
      listen<DataDirInfo>('readonly-changed', (e) => h.readonlyChanged(e.payload)),
    ])
    return () => offs.forEach((off) => off())
  },
}
