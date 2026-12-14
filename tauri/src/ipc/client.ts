// Typed wrappers of `invoke`. The rest of the app talks to Rust only from here.

import { Channel, invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { open } from '@tauri-apps/plugin-dialog'
import { P } from '../ui/labels'

/** T21a smoke only (debug builds): `smoke_perf_stats`. Rust: `files::ScanStats`, `launch::LaunchStamps`. */
export type PerfStats = {
  launch: { windowMs?: number | null; firstScreenMs?: number | null; indexStartMs?: number | null; indexFirstPassMs?: number | null; triageStartMs?: number | null; triageEndMs?: number | null }
  areas: Record<string, ScanStats>
}
/** Rust: `files::ScanStats` (T21a, T21b). */
export type ScanStats = {
  calls: number
  walks: number
  firstWalkMs: number
  lastWalkMs: number
  fromDiskCache: number
  updates: number
  folderWalks: number
  patches: number
  fullPatches: number
  scanBytes: number
  patchBytes: number
}
/** T21b smoke only (debug builds): `smoke_writes_stats`. */
export type WritesStats = {
  areas: Record<string, ScanStats & { writerCount?: number; writerDone?: boolean; written?: { path: string; at: number }[] }>
  triage: { fullPasses: number; pathPasses: number; checks: number }
  events: number
}
import {
  type AreaIconView,
  type Attachment,
  type AttachOutcome,
  type RealDataStatus,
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
  type AppStateFile,
  type AppStatePatch,
  type BootInfo,
  type ChatEvent,
  type ChatIndex,
  type KnowledgeDoc,
  type TriageItem,
  type KnowledgeSnapshot,
  type SnapshotInput,
  type KnowledgeSources,
  type PinsView,
  type PinsChanged,
  type CortexAction,
  type CortexOpen,
  type IndexStatus,
  type SearchQuery,
  type SearchResults,
  type ChatMode,
  type TerminalModeSmoke,
  type UpdateView,
  type UpdatesSmoke,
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
  type TerminalAppearance,
  type TerminalInfo,
  type TerminalProgram,
  type BrainChoice,
  type TerminalBrains,
  type TerminalSettings,
  type TerminalsLoad,
  type FileContent,
  type FilesChanged,
  type FileStatus,
  type FileTree,
  type FilesPatch,
  type Hit,
  type TextFormat,
  type WriteOutcome,
  type BotConfig,
  type BotDraft,
  type BotsLoad,
  type BotTasks,
  type BotTemplate,
  type BotUpdate,
  type BotView,
  type Capability,
  type MemoryView,
  type ProjectQueue,
  type Proposal,
  type RequestOutcome,
  type SoulProposal,
  type SoulVersion,
  type Task,
  type AgentDetail,
  type AgenticMap,
  type MarketplacesView,
  type McpProbe,
  type McpCall,
  type McpCallFilter,
  type McpChoice,
  type McpEntry,
  type McpEntryInput,
  type McpPolicy,
  type McpRegistryView,
  type McpScopeView,
  type PluginAction,
  type PluginActionResult,
  type GateDecision,
  type InferProgress,
  type NotaryCheck,
  type Pipeline,
  type PipelineIssue,
  type PipelineProposal,
  type PipelineQuestion,
  type PipelineSummary,
  type PipelineView,
  type RunView,
  type SaveOutcome,
  type FolderCheck,
  type OwnerChanged,
  type PausedNotice,
  type SessionOwner,
} from './types'

export type OnChatEvent = (e: ChatEvent) => void
/** PTY bytes (UTF-8 never split mid-character by Rust). */
export type OnTerminalData = (bytes: Uint8Array) => void
/** T22f: a native file drag over the window. */
export type FileDropEvent = { type: 'over'; x: number; y: number } | { type: 'drop'; paths: string[]; x: number; y: number } | { type: 'leave' }
export type OnSessionLog = (e: SessionLogEvent) => void

/** Global events from Rust (watcher, locks, write gate). */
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
  /** Rust is about to close: save the notes and answer with `filesFlushed`. */
  flushFiles(): void
  /** A bot's list, status or files changed (T5). */
  botsChanged(): void
  /** A file of a place's agentic system changed (T6). */
  agenticChanged(projectId: string): void
  /** A pipeline run (or its status) changed (T7). */
  pipelinesChanged(projectId: string, pipelineId: string, runId: string): void
  /** T10a: a Claude session changed owner (chat or terminal). */
  sessionOwnerChanged?(e: OwnerChanged): void
  /** T10a: an agent terminal was paused. */
  agentPaused?(n: PausedNotice): void
  /** T16a: ⌘W from the app menu while the Notes pane has said it owns it: close the active tab. */
  closeTab?(): void
  /** T21c: «Settings…» (⌘,) from the app menu. */
  openSettings?(): void
  /** T35: the menu's «About …»: the in-app About view. */
  openAbout?(): void
  /** T18c: the search index's progress (throttled by Rust). */
  knowledgeIndexChanged?(s: IndexStatus): void
  /** T20b: «To triage» items or their state changed. */
  triageChanged?(): void
  /** T23a: an area's pinned notes changed. */
  pinsChanged?(projectId: string): void
  /** T23b: Cortex acted (or an action was undone, confirmed, cancelled). */
  cortexAction?(a: CortexAction): void
  /** T23b: Cortex opens something (`cortex_open`). */
  cortexOpen?(e: CortexOpen): void
  /** T25a: the updater's state changed. */
  updateChanged?(v: UpdateView): void
}

export type IpcClient = {
  bootInfo(): Promise<BootInfo>
  /** T8: the state of «Write to real data». */
  realDataStatus(): Promise<RealDataStatus>
  /** T8: turns off writing to real data (it turns back on only with the handover script). */
  disableRealDataWriting(): Promise<RealDataStatus>
  listProjects(): Promise<ProjectsLoad>
  setSettings(patch: AppSettingsPatch): Promise<AppSettings>
  smokeReport(report: SmokeReport): Promise<void>

  /** Folder chosen by the user (system dialog), `null` if cancelled. */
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
  /** T33: the area's main folder may host Full chats (confirmed once). */
  chatFullModeConfirmed(projectId: string): Promise<boolean>
  /** T33: forgets the area's Full confirmation. */
  revokeChatFullMode(projectId: string): Promise<void>
  setChatWorkspace(projectId: string, chatId: string, workspace: ChatWorkspace): Promise<ChatSummary>
  listWorkspaces(projectId: string): Promise<ChatWorkspace[]>
  /** T22f: `attachments` = the chat's copies (`attachFiles`, `attachPasted`), only when there are any. */
  sendMessage(projectId: string, chatId: string, text: string, onEvent: OnChatEvent, attachments?: string[]): Promise<string>
  /** T22f: copies (never moves) files into the chat's attachments folder; what cannot be attached comes back with its reason. */
  attachFiles(projectId: string, chatId: string, paths: string[]): Promise<AttachOutcome>
  /** T32a: ⌘V in the composer: Rust reads the files on the pasteboard itself (never a path from here) and copies
   *  them like a drop; `pending` = the chips already waiting. Both lists empty: no file on the pasteboard. T32b:
   *  `names` = the file names the paste event shows; a pasteboard file not named there is refused. */
  pasteAttachments(projectId: string, chatId: string, pending: number, names: string[]): Promise<AttachOutcome>
  /** T22f: a pasted image's bytes (base64), saved as `pasted-<yyyyMMdd-HHmmss>.png`. */
  attachPasted(projectId: string, chatId: string, base64: string): Promise<Attachment>
  /** T22f: a chip removed before Send: its copy goes (a sent one stays). */
  discardAttachment(projectId: string, chatId: string, path: string): Promise<void>
  /** T22f: a stored attachment's bytes, from the local copy (≤ 20 MB). */
  readAttachment(path: string): Promise<Uint8Array>
  attachmentsExist(paths: string[]): Promise<boolean[]>
  revealAttachment(path: string): Promise<void>
  /** T22f: files chosen in the system dialog (several), `[]` if cancelled. */
  pickAttachments(): Promise<string[]>
  /** T22f: paths dropped on the window (Tauri's drop event), with the drop point in CSS pixels; `over` while dragging. */
  onFileDrop(handler: (e: FileDropEvent) => void): Promise<() => void>
  /** T22f smoke only (debug builds): which launch (1 or 2) and the fixture files in /tmp. */
  smokeAttachInfo(): Promise<{ phase: number; files: string[] }>
  smokeAttachReport(report: Record<string, unknown>): Promise<void>
  /** T32a smoke (debug): the fixture files put on the private pasteboard; their paths. */
  smokePastePrepare(): Promise<string[]>
  smokePasteReport(report: Record<string, unknown>): Promise<void>
  retryTurn(projectId: string, chatId: string, onEvent: OnChatEvent): Promise<string>
  stopTurn(chatId: string): Promise<void>
  continueWaiting(chatId: string): Promise<void>
  allowDenied(projectId: string, chatId: string, noticeId: string, rule: PermissionGrant, scope: GrantScope, confirmMainFolderWrite: boolean, onEvent: OnChatEvent): Promise<string | null>
  dismissNotice(projectId: string, chatId: string, noticeId: string): Promise<void>
  noticeSuggestions(projectId: string, chatId: string, noticeId: string): Promise<Suggestion[]>
  restartWithSummary(projectId: string, chatId: string, onEvent: OnChatEvent): Promise<string | null>
  /** T31c: a new chat on `agent`, the same history, the summary at its first turn. */
  continueWithAgent(projectId: string, chatId: string, agent: string): Promise<ChatSummary>
  /** T31c: area UUID → the agent of its new chats (absent: Claude Code). */
  areaDefaultAgents(): Promise<Record<string, string>>
  setAreaDefaultAgent(projectId: string, agent: string | null): Promise<Record<string, string>>
  lockStatus(path: string): Promise<LockOwner | null>
  smokeChatReport(projectId: string, chatId: string): Promise<void>

  listAgents(): Promise<AgentInfo[]>
  detectAgents(force?: boolean): Promise<AgentInfo[]>

  listTerminals(projectId: string): Promise<TerminalsLoad>
  /** New terminal in the view's real grid; `force` = confirmed on a folder already being written. */
  openTerminal(projectId: string, program: TerminalProgram, workspace: ChatWorkspace, cols: number, rows: number, force: boolean, onData: OnTerminalData, choice?: BrainChoice): Promise<TerminalInfo>
  /** T36: the picker's brains (state, fix, profiles, models) and the area's remembered choice. */
  terminalBrains(projectId: string): Promise<TerminalBrains>
  /** T36: the header's switch: another brain, profile or model, restarting the terminal in its tab. */
  switchTerminal(projectId: string, id: string, program: TerminalProgram, choice: BrainChoice, cols: number, rows: number, onData: OnTerminalData): Promise<TerminalInfo>
  reopenTerminal(projectId: string, id: string, cols: number, rows: number, force: boolean, onData: OnTerminalData): Promise<TerminalInfo>
  /** T24a: a Claude terminal's permission mode; (re)starts Claude in it, in the same tab (a bound chat follows).
   *  Edit in the area's main folder needs `confirmMainFolderWrite` (otherwise `conflict`, nothing changes). */
  setTerminalMode(projectId: string, id: string, mode: ChatMode, confirmMainFolderWrite: boolean, cols: number, rows: number, onData: OnTerminalData): Promise<TerminalInfo>
  writeTerminal(id: string, data: string): Promise<void>
  resizeTerminal(id: string, cols: number, rows: number): Promise<void>
  closeTerminal(id: string): Promise<void>
  terminalSettings(): Promise<TerminalSettings>
  setTerminalSettings(settings: TerminalSettings): Promise<TerminalSettings>

  listSessions(projectId: string): Promise<SessionsLoad>
  /** T18b: `mcp` = the registry servers chosen for the Session (Claude Code only). */
  startSession(projectId: string, prompt: string, agentId: AgentKind, title: string | null, onLog: OnSessionLog, mcp?: McpChoice[]): Promise<SessionView>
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
  /** What is on screen with the window in front: no Attention for that. */
  setFocus(focus: Focus): Promise<void>
  getAppSettings(): Promise<FullSettings>
  setAppSettings(patch: FullSettingsPatch): Promise<FullSettings>
  listThemes(): Promise<ThemesLoad>
  /** JSON file chosen by the user (system dialog), `null` if cancelled. */
  pickThemeFile(): Promise<string | null>
  importTheme(path: string): Promise<ThemeMeta>
  smokeAttentionFile(id: string): Promise<Attention | null>
  smokeAttentionReport(attentionId: string | null, terminalId: string, persistedOpen: boolean): Promise<void>

  /** T18a: the place's bot memories and its chat and Session history. */
  knowledgeSources(projectId: string): Promise<KnowledgeSources>
  /** T23a: the area's pinned notes (Rust is their only writer; every change emits `pins-changed`). */
  pinsGet(projectId: string): Promise<PinsView>
  pinNote(projectId: string, path: string, index?: number | null): Promise<PinsView>
  unpinNote(projectId: string, path: string): Promise<PinsView>
  pinsReorder(projectId: string, paths: string[]): Promise<PinsView>
  /** T23a smoke only (debug builds): a rename or delete on disk in the smoke's /tmp area, outside Cortex. */
  smokePinsDisk(projectId: string, op: 'rename' | 'delete', path: string, to: string | null): Promise<void>
  smokePinsReport(report: Record<string, unknown>): Promise<void>
  /** T23b: the Cortex actions of a chat, oldest first. */
  cortexActions(chatId: string): Promise<CortexAction[]>
  cortexUndo(actionId: string): Promise<CortexAction>
  /** «Create» (`true`) or «Cancel» on a note Cortex proposed. */
  cortexConfirm(actionId: string, create: boolean): Promise<CortexAction>
  /** T22c: the areas' icons (Rust is their only writer, in `tauri-areas.json`). */
  areaIcons(): Promise<AreaIconView[]>
  setAreaIcon(projectId: string, kind: 'emoji' | 'lucide', value: string): Promise<AreaIconView[]>
  /** A png or jpg ≤ 1 MB, resized to 128 px by Rust. */
  setAreaIconImage(projectId: string, path: string): Promise<AreaIconView[]>
  removeAreaIcon(projectId: string): Promise<AreaIconView[]>
  /** An image chosen by the user (system dialog, png and jpg), `null` if cancelled. */
  pickIconImage(): Promise<string | null>
  /** T22c smoke only: the fixture images in /tmp (a png, an svg saved as .png). */
  smokeIconsImage(): Promise<string[]>
  smokeIconsReport(report: Record<string, unknown>): Promise<void>
  /** T22d smoke (`resume-all`): which launch this is (1–4; 0 outside the smoke), and its report. */
  smokeResumePhase(): Promise<number>
  smokeResumeReport(report: Record<string, unknown>): Promise<void>
  /** The areas where «Cortex may act here» is off. */
  cortexOffAreas(): Promise<string[]>
  setCortexAllowed(projectId: string, allowed: boolean): Promise<string[]>
  smokeCortexReport(report: Record<string, unknown>): Promise<void>
  /** T18a: one read-only item (there is no write counterpart). */
  readKnowledge(projectId: string, itemRef: string): Promise<KnowledgeDoc>
  /** T19a: an MCP server's «Test connection» into a read-only snapshot (with `snapshotId`: Refresh). */
  knowledgeSnapshotMcp(projectId: string, entryId: string, snapshotId: string | null): Promise<KnowledgeSnapshot>
  /** T19a: writes a snapshot (an Ask answer, a result on screen); with an id, rewrites it. */
  knowledgeSnapshotSave(input: SnapshotInput): Promise<KnowledgeSnapshot>
  knowledgeSnapshotRead(projectId: string, id: string): Promise<KnowledgeSnapshot>
  /** T19a: no tab holds the snapshot any more. */
  knowledgeSnapshotDelete(projectId: string, id: string): Promise<void>
  smokeKnowledgeReport(report: Record<string, unknown>): Promise<void>
  /** T21a: the first screen is up (the launch work may start). */
  firstScreen(): Promise<void>
  /** T21a smoke: scan counters per area and the launch stamps. */
  smokePerfStats(projectIds: string[]): Promise<PerfStats>
  smokePerfReport(report: Record<string, unknown>): Promise<void>
  /** T18c: a query over the areas' knowledge (at most 200 results; the areas it names only). */
  searchKnowledge(query: SearchQuery): Promise<SearchResults>
  knowledgeIndexStatus(): Promise<IndexStatus>
  /** Stops the running build; what is indexed stays searchable. */
  cancelKnowledgeIndex(): Promise<IndexStatus>
  /** After a cancel: checks everything again. */
  resumeKnowledgeIndex(): Promise<IndexStatus>
  /** T18c (debug only): deletes the index file of the `knowledge-search` smoke, then its report. */
  smokeSearchDropIndex(): Promise<void>
  smokeSearchReport(report: Record<string, unknown>): Promise<void>
  smokeAskReport(report: Record<string, unknown>): Promise<void>
  scanFiles(projectId: string): Promise<FileTree>
  /** T21b: what changed in the area's files after `since` (the tree's revision). */
  filesChanges(projectId: string, since: number): Promise<FilesPatch>
  /** T21b smoke (debug only): an agent writing `count` notes into the area, one every `intervalMs`. */
  smokeWritesStart(projectId: string, count: number, intervalMs: number): Promise<void>
  smokeWritesStats(projectIds: string[]): Promise<WritesStats>
  smokeWritesReport(report: Record<string, unknown>): Promise<void>
  readFile(projectId: string, path: string): Promise<FileContent>
  fileStatus(projectId: string, path: string): Promise<FileStatus>
  /** `expectedHash` = hash of the last read or write; `null` = write anyway. */
  writeNote(projectId: string, path: string, text: string, expectedHash: string | null, format: TextFormat): Promise<WriteOutcome>
  renamePath(projectId: string, path: string, newName: string): Promise<string>
  createNote(projectId: string, dir: string, templateId: string, title: string, body: string): Promise<string>
  quickOpen(projectId: string, query: string, limit?: number): Promise<Hit[]>
  smokeFilesWrite(projectId: string, path: string, text: string): Promise<void>
  smokeFilesContains(projectId: string, path: string, needle: string): Promise<boolean>
  smokeFilesReport(report: Record<string, unknown>): Promise<void>
  /** Notes are saved (or copied aside): Rust may close. */
  filesFlushed(): Promise<void>

  listBots(): Promise<BotsLoad>
  getBot(id: string): Promise<BotView>
  botTemplates(): Promise<BotTemplate[]>
  botDraftFromWords(text: string): Promise<BotDraft>
  botCapabilities(): Promise<Capability[]>
  createBot(draft: BotDraft): Promise<BotView>
  updateBot(id: string, config: BotConfig): Promise<BotUpdate>
  botRaw(id: string): Promise<string>
  writeBotRaw(id: string, text: string): Promise<BotView>
  setBotFlags(id: string, flags: { pinned?: boolean; paused?: boolean; archived?: boolean }): Promise<BotView>
  duplicateBot(id: string): Promise<BotView>
  /** Moves the folder to the Trash; returns where it went. */
  deleteBot(id: string): Promise<string>
  setBotEnabled(botId: string, projectId: string, enabled: boolean): Promise<BotView>
  setBotsPaused(paused: boolean): Promise<BotsLoad>
  runBotNow(id: string, prompt?: string): Promise<RequestOutcome>
  stopBot(id: string): Promise<void>
  botLogs(id: string): Promise<string[]>
  soulHistory(id: string): Promise<SoulVersion[]>
  soulVersion(id: string, n: number): Promise<string>
  restoreSoul(id: string, n: number): Promise<string>
  soulProposal(id: string): Promise<SoulProposal | null>
  applySoulProposal(id: string): Promise<string>
  discardSoulProposal(id: string): Promise<void>
  botMemory(id: string): Promise<MemoryView>
  writeBotMemory(id: string, text: string): Promise<MemoryView>
  approveMemory(id: string, entryId?: string): Promise<MemoryView>
  rejectMemory(id: string, entryId?: string): Promise<MemoryView>
  undoMemory(id: string, entryId: string): Promise<MemoryView>
  botTasks(id: string): Promise<BotTasks>
  assignTask(botId: string, title: string, body: string, projectId?: string): Promise<Task>
  botProposals(id: string): Promise<Proposal[]>
  projectBotQueue(projectId: string): Promise<ProjectQueue>
  setProjectMaxBots(projectId: string, max: number): Promise<ProjectQueue>
  smokeBotReport(botId: string, projectId: string): Promise<void>
  /** T12 smoke (debug): Cortex worktrees of the project's repo. */
  smokeWorktrees(projectId: string): Promise<number>
  smokeBotSessionReport(botId: string, projectId: string, proposal: boolean, worktreesBefore: number, approved: boolean): Promise<void>
  /** T20b: the «To triage» items of every area (a fresh scan). */
  listTriage(): Promise<TriageItem[]>
  /** T20b: «Mark handled» (recorded in `triage-state.json`, never in the note). */
  markTriageHandled(key: string): Promise<void>
  /** T20b smoke (debug): `cortex_run_check` from a bot turn and a `#triage` note as a task. */
  smokeChecksTriage(projectId: string): Promise<void>

  scanAgentic(projectId: string): Promise<AgenticMap>
  readAgent(projectId: string, path: string): Promise<AgentDetail>
  /** With the hash that was read: file changed on disk → `conflict`, nothing written. */
  writeAgent(projectId: string, path: string, text: string, expectedHash: string): Promise<WriteOutcome>
  listMarketplaces(projectId: string): Promise<MarketplacesView>
  pluginAction(projectId: string, pluginId: string, action: PluginAction, expectedHash: string | null): Promise<PluginActionResult>
  /** Starts the MCP server to try it: only after an explicit confirmation. */
  probeMcp(projectId: string, serverId: string): Promise<McpProbe>
  // T18b: the MCP registry and the agents' MCP scope
  mcpRegistry(projectId: string): Promise<McpRegistryView>
  mcpSaveEntry(input: McpEntryInput): Promise<McpEntry>
  mcpRemoveEntry(id: string): Promise<void>
  mcpAttach(id: string, projectId: string, attached: boolean): Promise<McpEntry>
  /** Starts the server (or calls its URL) to test it: only after an explicit confirmation. */
  mcpTest(projectId: string, id: string): Promise<McpProbe>
  /** T21d: «Test connection» in the Add/Edit MCP sheet, on the unsaved form (secrets in memory only). */
  mcpTestDraft(projectId: string, input: McpEntryInput): Promise<McpProbe>
  mcpScope(agentKey: string): Promise<McpScopeView>
  mcpSetGrant(agentKey: string, entryId: string, enabled: boolean, readOnly: boolean): Promise<McpScopeView>
  mcpSetOwn(agentKey: string, entryId: string, enabled: boolean): Promise<McpScopeView>
  mcpPolicy(): Promise<McpPolicy>
  mcpSetPolicy(policy: McpPolicy): Promise<McpPolicy>
  mcpCalls(filter: McpCallFilter, limit?: number): Promise<McpCall[]>
  smokeMcpReport(report: Record<string, unknown>): Promise<void>
  smokeAgenticReport(report: Record<string, unknown>, conflictProject: string, conflictPath: string, outsideText: string): Promise<void>

  listPipelines(projectId: string): Promise<PipelineSummary[]>
  loadPipeline(projectId: string, pipelineId: string): Promise<PipelineView>
  loadRun(projectId: string, pipelineId: string, runId: string): Promise<RunView>
  /** Always validated; with the hash that was read: file changed → `conflict`, nothing written. */
  savePipeline(projectId: string, pipeline: Pipeline, expectedHash: string | null, spec?: string | null, questions?: PipelineQuestion[] | null): Promise<SaveOutcome>
  validatePipeline(projectId: string, pipeline: Pipeline, questions?: PipelineQuestion[] | null): Promise<PipelineIssue[]>
  /** `expectedHash`: the hash of pipeline.json the user saw; if it changed, `conflict`. */
  startRun(projectId: string, pipelineId: string, expectedHash: string | null, onEvent: (v: RunView) => void): Promise<RunView>
  stopRun(runId: string): Promise<RunView>
  gateDecision(runId: string, gateId: string, decision: GateDecision, note?: string | null): Promise<RunView>
  /** `answer` absent or `null` = «Keep the default». */
  answerQuestion(projectId: string, pipelineId: string, questionId: string, answer: string | null): Promise<PipelineQuestion[]>
  verifyNotary(projectId: string, pipelineId: string, runId: string): Promise<NotaryCheck>
  /** «Read with AI»: a read-only turn; no file written. */
  inferPipeline(projectId: string, onProgress: (p: InferProgress) => void): Promise<PipelineProposal>
  smokePipelineReport(report: Record<string, unknown>, projectId: string, pipelineId: string, runId: string, gateId: string, acceptedId: string): Promise<void>
  /** T22e: the pipeline-states smoke's report (debug only). */
  smokeStatesReport(report: Record<string, unknown>, projectId: string, pipelineId: string, runId: string, gateId: string): Promise<void>
  smokeT9Report(report: Record<string, unknown>, projectId: string): Promise<void>
  /** T13a: the `english` smoke report (debug only). */
  smokeEnglishReport(report: Record<string, unknown>): Promise<void>
  smokeReviewReport(report: Record<string, unknown>): Promise<void>

  /* T10a: chat and terminal, busy folder */
  /** «Continue in terminal»: Claude terminal bound to the chat (same session). */
  continueInTerminal(projectId: string, chatId: string, cols: number, rows: number, force: boolean, onData: OnTerminalData): Promise<TerminalInfo>
  /** «Back to chat»: gracefully closes the bound terminal. */
  returnToChat(chatId: string): Promise<void>
  claudeSessionOwner(claudeSessionId: string): Promise<SessionOwner | null>
  /** A Session without an agent, as a working folder. */
  createWorkspaceSession(projectId: string, title: string): Promise<SessionView>
  /** Who holds the folder, whether it is a repository, how many files are modified. */
  folderCheck(projectId: string, workspace: ChatWorkspace | null): Promise<FolderCheck>
  /** «Use a new Session» for a chat: the chat to write in (the same one or a copy). */
  chatToNewSession(projectId: string, chatId: string): Promise<ChatSummary>
  smokeChatTerminalReport(projectId: string, chatId: string, error: string | null): Promise<void>
  /** T25a: the updater's state (`notConfigured` in a build without a key). */
  updaterStatus(): Promise<UpdateView>
  /** T25a: the window is shown: the first check (and the 6 h timer) may start; nothing in an inert build. */
  updaterWindowShown(): Promise<UpdateView>
  updaterCheck(): Promise<UpdateView>
  /** T35: Download (verified, then kept on disk), Cancel, Later, Restart now. */
  updaterDownload(): Promise<UpdateView>
  updaterCancel(): Promise<UpdateView>
  updaterLater(): Promise<UpdateView>
  updaterRestartNow(): Promise<UpdateView>
  /** T25a smoke; T35: answers the variant that drives the page. */
  smokeUpdatesReport(report: UpdatesSmoke): Promise<string>
  /** T24a smoke (debug only): what the UI saw; Rust checks the fake's log and the chat on disk. */
  smokeTerminalModeReport(report: TerminalModeSmoke): Promise<void>
  /** T10b: Cortex's effective variant (and the terminal's accent and background) for Claude's theme. */
  setTerminalAppearance(appearance: TerminalAppearance): Promise<void>
  /** T10b (debug only): palette and shell marks of the `terminal-theme` smoke. */
  smokeTerminalThemeReport(ansi16: boolean, marks: number, errorMarks: number, error: string | null): Promise<void>
  /** T11: the saved state (the same as `BootInfo.state`). */
  loadState(): Promise<AppStateFile>
  /** T11: selection, tab, chat, file, terminal or Session changed (Rust coalesces the writes). */
  updateState(patch: AppStatePatch): Promise<void>
  /** T11: the terminals to reopen when the project opens (empty if the switch is off). */
  takeLiveTerminals(projectId: string): Promise<string[]>
  /** T11: «Show in Finder» for the data folder. */
  revealDataDir(): Promise<void>
  /** T11 (debug only): first and second launch of the `restore` smoke. */
  /** T16a: the Notes pane is visible (⌘W closes a tab, the menu says «Close Tab») or not (⌘W closes the window). */
  setNotesTabs(active: boolean): Promise<void>
  smokeTabsReport(report: Record<string, unknown>): Promise<void>
  smokeSplitReport(report: Record<string, unknown>): Promise<void>
  smokeEditorReport(report: Record<string, unknown>): Promise<void>
  /** T21c: the shell usability smoke's report. */
  smokeShellReport(report: Record<string, unknown>): Promise<void>
  /** T21d smoke (debug builds only). */
  smokeUsabilityReport(report: Record<string, unknown>): Promise<void>
  smokeRestoreFirst(error: string | null): Promise<void>
  smokeRestoreReport(projectId: string, location: string, pane: string, file: boolean, error: string | null): Promise<void>

  /** Subscribes to the global events; returns the unsubscribe function. */
  subscribe(handlers: AppEvents): Promise<() => void>
}

/** Every error becomes a `CortexError` (`{ kind, message }`), even those not coming from Rust. */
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

/** One Channel per turn: events arrive in order, only to whoever started the turn. */
function channel(onEvent: OnChatEvent): Channel<ChatEvent> {
  const ch = new Channel<ChatEvent>()
  ch.onmessage = onEvent
  return ch
}

/** Raw PTY Channel: Rust sends bytes (`InvokeResponseBody::Raw`), an `ArrayBuffer` arrives here. */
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
    if (!isBootInfo(b)) throw { kind: 'invalidData', message: 'Unexpected boot answer from the Rust process.' } satisfies CortexError
    return b
  },
  realDataStatus: () => call<RealDataStatus>('real_data_status'),
  disableRealDataWriting: () => call<RealDataStatus>('disable_real_data_writing'),
  listProjects: () => call<ProjectsLoad>('list_projects'),
  setSettings: (patch) => call<AppSettings>('set_settings', { patch }),
  smokeReport: (report) => call<void>('smoke_report', { report }),

  async pickFolder() {
    const picked = await open({ directory: true, multiple: false, title: P.chooseAreaFolder })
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
  chatFullModeConfirmed: (projectId) => call<boolean>('chat_full_mode_confirmed', { projectId }),
  revokeChatFullMode: (projectId) => call<void>('revoke_chat_full_mode', { projectId }),
  setChatWorkspace: (projectId, chatId, workspace) => call<ChatSummary>('set_chat_workspace', { projectId, chatId, workspace }),
  listWorkspaces: (projectId) => call<ChatWorkspace[]>('list_workspaces', { projectId }),
  sendMessage: (projectId, chatId, text, onEvent, attachments) => call<string>('send_message', { projectId, chatId, text, attachments: attachments?.length ? attachments : null, onEvent: channel(onEvent) }),
  attachFiles: (projectId, chatId, paths) => call<AttachOutcome>('attach_files', { projectId, chatId, paths }),
  pasteAttachments: (projectId, chatId, pending, names) => call<AttachOutcome>('paste_attachments', { projectId, chatId, pending, names }),
  attachPasted: (projectId, chatId, base64) => call<Attachment>('attach_pasted', { projectId, chatId, data: base64 }),
  discardAttachment: (projectId, chatId, path) => call<void>('discard_attachment', { projectId, chatId, path }),
  readAttachment: async (path) => toBytes(await call<unknown>('read_attachment', { path })),
  attachmentsExist: (paths) => call<boolean[]>('attachments_exist', { paths }),
  revealAttachment: (path) => call<void>('reveal_attachment', { path }),
  async pickAttachments() {
    const picked = await open({ multiple: true, directory: false, title: P.chooseAttachments })
    return Array.isArray(picked) ? picked : typeof picked === 'string' ? [picked] : []
  },
  async onFileDrop(handler) {
    const { getCurrentWebview } = await import('@tauri-apps/api/webview')
    return getCurrentWebview().onDragDropEvent((e) => {
      const p = e.payload
      const scale = window.devicePixelRatio || 1
      if (p.type === 'over' || p.type === 'enter') handler({ type: 'over', x: p.position.x / scale, y: p.position.y / scale })
      else if (p.type === 'drop') handler({ type: 'drop', paths: p.paths, x: p.position.x / scale, y: p.position.y / scale })
      else if (p.type === 'leave') handler({ type: 'leave' })
    })
  },
  smokeAttachInfo: () => call<{ phase: number; files: string[] }>('smoke_attach_info'),
  smokeAttachReport: (report) => call<void>('smoke_attach_report', { report }),
  smokePastePrepare: () => call<string[]>('smoke_paste_prepare'),
  smokePasteReport: (report) => call<void>('smoke_paste_report', { report }),
  retryTurn: (projectId, chatId, onEvent) => call<string>('retry_turn', { projectId, chatId, onEvent: channel(onEvent) }),
  stopTurn: (chatId) => call<void>('stop_turn', { chatId }),
  continueWaiting: (chatId) => call<void>('continue_waiting', { chatId }),
  allowDenied: (projectId, chatId, noticeId, rule, scope, confirmMainFolderWrite, onEvent) =>
    call<string | null>('allow_denied', { projectId, chatId, noticeId, rule, scope, confirmMainFolderWrite, onEvent: channel(onEvent) }),
  dismissNotice: (projectId, chatId, noticeId) => call<void>('dismiss_notice', { projectId, chatId, noticeId }),
  noticeSuggestions: (projectId, chatId, noticeId) => call<Suggestion[]>('notice_suggestions', { projectId, chatId, noticeId }),
  restartWithSummary: (projectId, chatId, onEvent) => call<string | null>('restart_with_summary', { projectId, chatId, onEvent: channel(onEvent) }),
  continueWithAgent: (projectId, chatId, agent) => call<ChatSummary>('continue_with_agent', { projectId, chatId, agent }),
  areaDefaultAgents: () => call<Record<string, string>>('area_default_agents'),
  setAreaDefaultAgent: (projectId, agent) => call<Record<string, string>>('set_area_default_agent', { projectId, agent }),
  lockStatus: (path) => call<LockOwner | null>('lock_status', { path }),
  smokeChatReport: (projectId, chatId) => call<void>('smoke_chat_report', { projectId, chatId }),

  listAgents: () => call<AgentInfo[]>('list_agents'),
  detectAgents: (force) => call<AgentInfo[]>('detect_agents', { force: force ?? null }),

  listTerminals: (projectId) => call<TerminalsLoad>('list_terminals', { projectId }),
  openTerminal: (projectId, program, workspace, cols, rows, force, onData, choice) =>
    call<TerminalInfo>('open_terminal', {
      projectId,
      program,
      workspace,
      cols,
      rows,
      force,
      profile: choice?.profile ?? null,
      model: choice?.model ?? null,
      confirm: choice?.confirm ?? null,
      onData: bytesChannel(onData),
    }),
  terminalBrains: (projectId) => call<TerminalBrains>('terminal_brains', { projectId }),
  switchTerminal: (projectId, id, program, choice, cols, rows, onData) =>
    call<TerminalInfo>('switch_terminal', {
      projectId,
      id,
      program,
      profile: choice.profile ?? null,
      model: choice.model ?? null,
      confirm: choice.confirm ?? null,
      cols,
      rows,
      onData: bytesChannel(onData),
    }),
  reopenTerminal: (projectId, id, cols, rows, force, onData) => call<TerminalInfo>('reopen_terminal', { projectId, id, cols, rows, force, onData: bytesChannel(onData) }),
  setTerminalMode: (projectId, id, mode, confirmMainFolderWrite, cols, rows, onData) =>
    call<TerminalInfo>('set_terminal_mode', { projectId, id, mode, confirmMainFolderWrite, cols, rows, onData: bytesChannel(onData) }),
  writeTerminal: (id, data) => call<void>('write_terminal', { id, data }),
  resizeTerminal: (id, cols, rows) => call<void>('resize_terminal', { id, cols, rows }),
  closeTerminal: (id) => call<void>('close_terminal', { id }),
  terminalSettings: () => call<TerminalSettings>('terminal_settings'),
  setTerminalSettings: (settings) => call<TerminalSettings>('set_terminal_settings', { settings }),

  listSessions: (projectId) => call<SessionsLoad>('list_sessions', { projectId }),
  startSession: (projectId, prompt, agentId, title, onLog, mcp) => call<SessionView>('start_session', { projectId, prompt, agentId, title, mcp: mcp ?? null, onLog: logChannel(onLog) }),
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
    const picked = await open({ directory: false, multiple: false, title: 'Choose the theme JSON file', filters: [{ name: 'Theme (JSON)', extensions: ['json'] }] })
    return typeof picked === 'string' ? picked : null
  },
  importTheme: (path) => call<ThemeMeta>('import_theme', { path }),
  smokeAttentionFile: (id) => call<Attention | null>('smoke_attention_file', { id }),
  smokeAttentionReport: (attentionId, terminalId, persistedOpen) => call<void>('smoke_attention_report', { attentionId, terminalId, persistedOpen }),

  knowledgeSources: (projectId) => call<KnowledgeSources>('knowledge_sources', { projectId }),
  pinsGet: (projectId) => call<PinsView>('pins_get', { projectId }),
  pinNote: (projectId, path, index) => call<PinsView>('pin_note', { projectId, path, index: index ?? null }),
  unpinNote: (projectId, path) => call<PinsView>('unpin_note', { projectId, path }),
  pinsReorder: (projectId, paths) => call<PinsView>('pins_reorder', { projectId, paths }),
  smokePinsDisk: (projectId, op, path, to) => call<void>('smoke_pins_disk', { projectId, op, path, to }),
  smokePinsReport: (report) => call<void>('smoke_pins_report', { report }),
  cortexActions: (chatId) => call<CortexAction[]>('cortex_actions', { chatId }),
  cortexUndo: (actionId) => call<CortexAction>('cortex_undo', { actionId }),
  cortexConfirm: (actionId, create) => call<CortexAction>('cortex_confirm', { actionId, create }),
  areaIcons: () => call<AreaIconView[]>('area_icons'),
  setAreaIcon: (projectId, kind, value) => call<AreaIconView[]>('set_area_icon', { projectId, kind, value }),
  setAreaIconImage: (projectId, path) => call<AreaIconView[]>('set_area_icon_image', { projectId, path }),
  removeAreaIcon: (projectId) => call<AreaIconView[]>('remove_area_icon', { projectId }),
  async pickIconImage() {
    const picked = await open({ multiple: false, directory: false, title: P.chooseIconImage, filters: [{ name: P.iconImageFilter, extensions: ['png', 'jpg', 'jpeg'] }] })
    return typeof picked === 'string' ? picked : null
  },
  smokeIconsImage: () => call<string[]>('smoke_icons_image'),
  smokeIconsReport: (report) => call<void>('smoke_icons_report', { report }),
  smokeResumePhase: () => call<number>('smoke_resume_phase'),
  smokeResumeReport: (report) => call<void>('smoke_resume_report', { report }),
  cortexOffAreas: () => call<string[]>('cortex_off_areas'),
  setCortexAllowed: (projectId, allowed) => call<string[]>('set_cortex_allowed', { projectId, allowed }),
  smokeCortexReport: (report) => call<void>('smoke_cortex_report', { report }),
  readKnowledge: (projectId, itemRef) => call<KnowledgeDoc>('read_knowledge', { projectId, itemRef }),
  knowledgeSnapshotMcp: (projectId, entryId, snapshotId) => call<KnowledgeSnapshot>('knowledge_snapshot_mcp', { projectId, entryId, snapshotId }),
  knowledgeSnapshotSave: (input) => call<KnowledgeSnapshot>('knowledge_snapshot_save', { input }),
  knowledgeSnapshotRead: (projectId, id) => call<KnowledgeSnapshot>('knowledge_snapshot_read', { projectId, id }),
  knowledgeSnapshotDelete: (projectId, id) => call<void>('knowledge_snapshot_delete', { projectId, id }),
  smokeKnowledgeReport: (report) => call<void>('smoke_knowledge_report', { report }),
  firstScreen: () => call<void>('first_screen'),
  smokePerfStats: (projectIds) => call<PerfStats>('smoke_perf_stats', { projectIds }),
  smokePerfReport: (report) => call<void>('smoke_perf_report', { report }),
  searchKnowledge: (query) => call<SearchResults>('search_knowledge', { query }),
  knowledgeIndexStatus: () => call<IndexStatus>('knowledge_index_status'),
  cancelKnowledgeIndex: () => call<IndexStatus>('cancel_knowledge_index'),
  resumeKnowledgeIndex: () => call<IndexStatus>('resume_knowledge_index'),
  smokeSearchDropIndex: () => call<void>('smoke_search_drop_index'),
  smokeSearchReport: (report) => call<void>('smoke_search_report', { report }),
  smokeAskReport: (report) => call<void>('smoke_ask_report', { report }),
  scanFiles: (projectId) => call<FileTree>('scan_files', { projectId }),
  filesChanges: (projectId, since) => call<FilesPatch>('files_changes', { projectId, since }),
  smokeWritesStart: (projectId, count, intervalMs) => call<void>('smoke_writes_start', { projectId, count, intervalMs }),
  smokeWritesStats: (projectIds) => call<WritesStats>('smoke_writes_stats', { projectIds }),
  smokeWritesReport: (report) => call<void>('smoke_writes_report', { report }),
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

  listBots: () => call<BotsLoad>('list_bots'),
  getBot: (id) => call<BotView>('get_bot', { id }),
  botTemplates: () => call<BotTemplate[]>('bot_templates'),
  botDraftFromWords: (text) => call<BotDraft>('bot_draft_from_words', { text }),
  botCapabilities: () => call<Capability[]>('bot_capabilities'),
  createBot: (draft) => call<BotView>('create_bot', { draft }),
  updateBot: (id, config) => call<BotUpdate>('update_bot', { id, config }),
  botRaw: (id) => call<string>('bot_raw', { id }),
  writeBotRaw: (id, text) => call<BotView>('write_bot_raw', { id, text }),
  setBotFlags: (id, f) => call<BotView>('set_bot_flags', { id, pinned: f.pinned ?? null, paused: f.paused ?? null, archived: f.archived ?? null }),
  duplicateBot: (id) => call<BotView>('duplicate_bot', { id }),
  deleteBot: (id) => call<string>('delete_bot', { id }),
  setBotEnabled: (botId, projectId, enabled) => call<BotView>('set_bot_enabled', { botId, projectId, enabled }),
  setBotsPaused: (paused) => call<BotsLoad>('set_bots_paused', { paused }),
  runBotNow: (id, prompt) => call<RequestOutcome>('run_bot_now', { id, prompt: prompt ?? null }),
  stopBot: (id) => call<void>('stop_bot', { id }),
  botLogs: (id) => call<string[]>('bot_logs', { id }),
  soulHistory: (id) => call<SoulVersion[]>('soul_history', { id }),
  soulVersion: (id, n) => call<string>('soul_version', { id, n }),
  restoreSoul: (id, n) => call<string>('restore_soul', { id, n }),
  soulProposal: (id) => call<SoulProposal | null>('soul_proposal', { id }),
  applySoulProposal: (id) => call<string>('apply_soul_proposal', { id }),
  discardSoulProposal: (id) => call<void>('discard_soul_proposal', { id }),
  botMemory: (id) => call<MemoryView>('bot_memory', { id }),
  writeBotMemory: (id, text) => call<MemoryView>('write_bot_memory', { id, text }),
  approveMemory: (id, entryId) => call<MemoryView>('approve_memory', { id, entryId: entryId ?? null }),
  rejectMemory: (id, entryId) => call<MemoryView>('reject_memory', { id, entryId: entryId ?? null }),
  undoMemory: (id, entryId) => call<MemoryView>('undo_memory', { id, entryId }),
  botTasks: (id) => call<BotTasks>('bot_tasks', { id }),
  assignTask: (botId, title, body, projectId) => call<Task>('assign_task', { botId, title, body, projectId: projectId ?? null }),
  botProposals: (id) => call<Proposal[]>('bot_proposals', { id }),
  projectBotQueue: (projectId) => call<ProjectQueue>('project_bot_queue', { projectId }),
  setProjectMaxBots: (projectId, max) => call<ProjectQueue>('set_project_max_bots', { projectId, max }),
  smokeBotReport: (botId, projectId) => call<void>('smoke_bot_report', { botId, projectId }),
  smokeWorktrees: (projectId) => call<number>('smoke_worktrees', { projectId }),
  smokeBotSessionReport: (botId, projectId, proposal, worktreesBefore, approved) => call<void>('smoke_bot_session_report', { botId, projectId, proposal, worktreesBefore, approved }),
  listTriage: () => call<TriageItem[]>('list_triage'),
  markTriageHandled: (key) => call<void>('mark_triage_handled', { key }),
  smokeChecksTriage: (projectId) => call<void>('smoke_checks_triage', { projectId }),

  scanAgentic: (projectId) => call<AgenticMap>('scan_agentic', { projectId }),
  readAgent: (projectId, path) => call<AgentDetail>('read_agent', { projectId, path }),
  writeAgent: (projectId, path, text, expectedHash) => call<WriteOutcome>('write_agent', { projectId, path, text, expectedHash }),
  listMarketplaces: (projectId) => call<MarketplacesView>('list_marketplaces', { projectId }),
  pluginAction: (projectId, pluginId, action, expectedHash) => call<PluginActionResult>('plugin_action', { projectId, pluginId, action, expectedHash }),
  probeMcp: (projectId, serverId) => call<McpProbe>('probe_mcp', { projectId, serverId }),
  mcpRegistry: (projectId) => call<McpRegistryView>('mcp_registry', { projectId }),
  mcpSaveEntry: (input) => call<McpEntry>('mcp_save_entry', { input }),
  mcpRemoveEntry: (id) => call<void>('mcp_remove_entry', { id }),
  mcpAttach: (id, projectId, attached) => call<McpEntry>('mcp_attach', { id, projectId, attached }),
  mcpTest: (projectId, id) => call<McpProbe>('mcp_test', { projectId, id }),
  mcpTestDraft: (projectId, input) => call<McpProbe>('mcp_test_draft', { projectId, input }),
  mcpScope: (agentKey) => call<McpScopeView>('mcp_scope', { agentKey }),
  mcpSetGrant: (agentKey, entryId, enabled, readOnly) => call<McpScopeView>('mcp_set_grant', { agentKey, entryId, enabled, readOnly }),
  mcpSetOwn: (agentKey, entryId, enabled) => call<McpScopeView>('mcp_set_own', { agentKey, entryId, enabled }),
  mcpPolicy: () => call<McpPolicy>('mcp_policy'),
  mcpSetPolicy: (policy) => call<McpPolicy>('mcp_set_policy', { policy }),
  mcpCalls: (filter, limit) => call<McpCall[]>('mcp_calls', { filter, limit: limit ?? null }),
  smokeMcpReport: (report) => call<void>('smoke_mcp_report', { report }),
  smokeAgenticReport: (report, conflictProject, conflictPath, outsideText) => call<void>('smoke_agentic_report', { report, conflictProject, conflictPath, outsideText }),

  listPipelines: (projectId) => call<PipelineSummary[]>('list_pipelines', { projectId }),
  loadPipeline: (projectId, pipelineId) => call<PipelineView>('load_pipeline', { projectId, pipelineId }),
  loadRun: (projectId, pipelineId, runId) => call<RunView>('load_run', { projectId, pipelineId, runId }),
  savePipeline: (projectId, pipeline, expectedHash, spec, questions) =>
    call<SaveOutcome>('save_pipeline', { projectId, pipeline, expectedHash, spec: spec ?? null, questions: questions ?? null }),
  validatePipeline: (projectId, pipeline, questions) => call<PipelineIssue[]>('validate_pipeline', { projectId, pipeline, questions: questions ?? null }),
  startRun(projectId, pipelineId, expectedHash, onEvent) {
    const ch = new Channel<RunView>()
    ch.onmessage = onEvent
    return call<RunView>('start_run', { projectId, pipelineId, expectedHash, onEvent: ch })
  },
  stopRun: (runId) => call<RunView>('stop_run', { runId }),
  gateDecision: (runId, gateId, decision, note) => call<RunView>('gate_decision', { runId, gateId, decision, note: note ?? null }),
  answerQuestion: (projectId, pipelineId, questionId, answer) => call<PipelineQuestion[]>('answer_question', { projectId, pipelineId, questionId, answer }),
  verifyNotary: (projectId, pipelineId, runId) => call<NotaryCheck>('verify_notary', { projectId, pipelineId, runId }),
  inferPipeline(projectId, onProgress) {
    const ch = new Channel<InferProgress>()
    ch.onmessage = onProgress
    return call<PipelineProposal>('infer_pipeline', { projectId, onProgress: ch })
  },
  smokePipelineReport: (report, projectId, pipelineId, runId, gateId, acceptedId) =>
    call<void>('smoke_pipeline_report', { report, projectId, pipelineId, runId, gateId, acceptedId }),
  smokeStatesReport: (report, projectId, pipelineId, runId, gateId) => call<void>('smoke_states_report', { report, projectId, pipelineId, runId, gateId }),
  smokeT9Report: (report, projectId) => call<void>('smoke_t9_report', { report, projectId }),
  smokeEnglishReport: (report) => call<void>('smoke_english_report', { report }),
  smokeReviewReport: (report) => call<void>('smoke_review_report', { report }),

  continueInTerminal: (projectId, chatId, cols, rows, force, onData) =>
    call<TerminalInfo>('continue_in_terminal', { projectId, chatId, cols, rows, force, onData: bytesChannel(onData) }),
  returnToChat: (chatId) => call<void>('return_to_chat', { chatId }),
  claudeSessionOwner: (claudeSessionId) => call<SessionOwner | null>('claude_session_owner', { claudeSessionId }),
  createWorkspaceSession: (projectId, title) => call<SessionView>('create_workspace_session', { projectId, title }),
  folderCheck: (projectId, workspace) => call<FolderCheck>('folder_check', { projectId, workspace }),
  chatToNewSession: (projectId, chatId) => call<ChatSummary>('chat_to_new_session', { projectId, chatId }),
  smokeChatTerminalReport: (projectId, chatId, error) => call<void>('smoke_chat_terminal_report', { projectId, chatId, error }),
  smokeTerminalModeReport: (report) => call<void>('smoke_terminal_mode_report', { report }),
  updaterStatus: () => call<UpdateView>('updater_status'),
  updaterWindowShown: () => call<UpdateView>('updater_window_shown'),
  updaterCheck: () => call<UpdateView>('updater_check'),
  updaterDownload: () => call<UpdateView>('updater_download'),
  updaterCancel: () => call<UpdateView>('updater_cancel'),
  updaterLater: () => call<UpdateView>('updater_later'),
  updaterRestartNow: () => call<UpdateView>('updater_restart_now'),
  smokeUpdatesReport: (report) => call<string>('smoke_updates_report', { report }),
  setTerminalAppearance: (appearance) => call<void>('set_terminal_appearance', { appearance }),
  smokeTerminalThemeReport: (ansi16, marks, errorMarks, error) => call<void>('smoke_terminal_theme_report', { ansi16, marks, errorMarks, error }),
  loadState: () => call<AppStateFile>('load_state'),
  updateState: (patch) => call<void>('update_state', { patch }),
  takeLiveTerminals: (projectId) => call<string[]>('take_live_terminals', { projectId }),
  revealDataDir: () => call<void>('reveal_data_dir'),
  setNotesTabs: (active) => call<void>('set_notes_tabs', { active }),
  smokeTabsReport: (report) => call<void>('smoke_tabs_report', { report }),
  smokeSplitReport: (report) => call<void>('smoke_split_report', { report }),
  smokeEditorReport: (report) => call<void>('smoke_editor_report', { report }),
  smokeShellReport: (report) => call<void>('smoke_shell_report', { report }),
  smokeUsabilityReport: (report) => call<void>('smoke_usability_report', { report }),
  smokeRestoreFirst: (error) => call<void>('smoke_restore_first', { error }),
  smokeRestoreReport: (projectId, location, pane, file, error) => call<void>('smoke_restore_report', { projectId, location, pane, file, error }),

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
      listen('bots-changed', () => h.botsChanged()),
      listen<{ projectId: string }>('agentic-changed', (e) => h.agenticChanged(e.payload.projectId)),
      listen<{ projectId: string; pipelineId: string; runId: string }>('pipelines-changed', (e) => h.pipelinesChanged(e.payload.projectId, e.payload.pipelineId, e.payload.runId)),
      listen<OwnerChanged>('session-owner-changed', (e) => h.sessionOwnerChanged?.(e.payload)),
      listen<PausedNotice>('agent-paused', (e) => h.agentPaused?.(e.payload)),
      listen('close-tab', () => h.closeTab?.()),
      listen('open-settings', () => h.openSettings?.()),
      listen('open-about', () => h.openAbout?.()),
      listen<IndexStatus>('knowledge-index-changed', (e) => h.knowledgeIndexChanged?.(e.payload)),
      listen('triage-changed', () => h.triageChanged?.()),
      listen<PinsChanged>('pins-changed', (e) => h.pinsChanged?.(e.payload.projectId)),
      listen<CortexAction>('cortex-action', (e) => h.cortexAction?.(e.payload)),
      listen<CortexOpen>('cortex-open', (e) => h.cortexOpen?.(e.payload)),
      listen<UpdateView>('update-changed', (e) => h.updateChanged?.(e.payload)),
    ])
    return () => offs.forEach((off) => off())
  },
}
