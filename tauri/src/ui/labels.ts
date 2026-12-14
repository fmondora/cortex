// UI glossary (T9 §3, English since T13a): one name per concept, in sentence case. Navigation labels
// (rail, sidebar, tabs, breadcrumbs, page titles and the `aria-label` of those regions) come only from
// here. Not an i18n framework: constants, keyed so that a second language could be added later.
// `test/labels.test.tsx` fails if a navigation item does not come from here, if a level repeats its
// parent, or if any rendered text looks Italian.
//
// Choices (see tauri/UI.md):
// - «Chat» in the UI (the Rust/TS type stays `Conversation`; the default title on disk stays
//   «Nuova conversazione» as Swift writes it, and is shown as «New chat»).
// - «Session» = worktree + Cortex agent; the process under a chat is the «Claude session»; the current
//   launch of the app is «this launch».
// - «Running» is the menu item and the page; «Running now» is the strip of what is running.
// - «Settings» in the bot too: the context is enough.

import type { ChatMode, RunningKind } from '../ipc/types'
import type { Pane } from '../state/work'
import { platform, shortcutText } from './platform'

/** The system's secret store, as the tooltips name it. */
const secretStore = () => (platform() === 'windows' ? 'Windows Credential Manager' : 'macOS Keychain')

export const L = {
  revoke: 'Revoke',
  // Rail
  navigation: 'Navigation',
  attention: 'Attention',
  running: 'Running',
  runningNow: 'Running now',
  showAll: 'Show all',
  projects: 'Areas',
  bots: 'Bots',
  allBots: 'All bots',
  /** Only the visible text under the rail icon: the `aria-label` stays «All bots (N)». */
  allBotsShort: 'All',
  newBot: 'New bot',
  addProject: 'Add area',
  settings: 'Settings',

  // Tabs (pane and sidebar), in the one order Chat · Terminal · Knowledge · Agents (T18a: the pane id
  // stays `files`, the section is «Knowledge»)
  chat: 'Chat',
  terminal: 'Terminal',
  knowledge: 'Knowledge',
  agents: 'Agents',
  session: 'Session',

  // Regions
  projectBar: 'Area bar',
  botBar: 'Bot bar',
  projectPane: 'Area pane',
  botPane: 'Bot pane',
  path: 'Path',
  projectBots: 'Area bots',

  // Sidebar › Chat
  newChat: 'New chat',
  recentChats: 'Recent chats',
  // T21a: the pane's new-tab view lists the last files opened.
  recent: 'Recent',
  archived: 'Archived',
  archivedChats: 'Archived chats',
  noChat: 'No chats yet',

  // Sidebar › Agents
  map: 'Map',
  marketplace: 'Marketplace',
  configuredMarketplaces: 'Configured marketplaces',
  readWithAI: 'Read with AI',
  sessions: 'Sessions',
  newSession: 'New session',
  terminals: 'Terminals',
  openTerminals: 'Open terminals',
  newTerminal: 'New terminal',
  projectAgents: 'Area agents',

  // T10a: chat and terminal, pause, busy folder
  paused: 'Paused',
  pausedIdle: 'Paused · idle',
  pausedLimit: 'Paused · limit',
  // T11: pick up where you left off
  pausedRestart: 'Paused · restart',
  // T29a: «Reopen» could resume neither the latest conversation nor the previous one
  resumeFailed: 'Ended · the session could not be resumed',
  reopen: 'Reopen',
  reopenLiveTerminals: 'Reopen the terminals that were live',
  showInFinder: 'Show in Finder',
  dataFolder: 'Data folder',
  continueInTerminal: 'Continue in terminal',
  returnToChat: 'Back to chat',
  goToTerminal: 'Go to terminal',
  openInTerminal: 'Open in the terminal',
  openInNewSession: 'Open in a new session',
  startAnyway: 'Start anyway in the area folder',
  useNewSession: 'Use a new session',
  readOnlyTurn: 'Read-only for this turn',
  agentIdle: 'Pause idle agents',
  maxLiveAgents: 'Live agents at most',
  liveAgents: 'Live agents',

  // T10b: terminal colors and marks on your lines
  terminalColors: 'Colors',
  colorsFromTheme: 'From the theme',
  colorsClassic: 'Classic',
  claudeThemeColors: 'Claude uses the theme colors',
  shellMarks: 'Marks on your lines',
  onlyMine: 'Only mine',

  // Sidebar › Knowledge
  quickOpen: 'Quick open',
  quickOpenResults: 'Matching files',

  // T18a: the Knowledge section's source groups
  knowledgeSources: 'Knowledge sources',
  notesAndFiles: 'Notes & files',
  mcpServers: 'MCP servers',
  botMemories: 'Bot memories',
  history: 'Session & chat history',
  notesLayout: 'Show notes as',
  notesByTitle: 'Notes',
  folders: 'Folders',
  otherFiles: 'Other files',
  testConnection: 'Test connection',
  openTheChat: 'Open the chat',
  openTheSession: 'Open the session',
  openTheBot: 'Open the bot',
  refresh: 'Refresh',

  // T18c: unified local search
  searchKnowledge: 'Search knowledge',
  searchResults: 'Search results',
  searchSources: 'Sources',
  allSources: 'All sources',
  searchArea: 'Area to search',
  stopIndexing: 'Stop',
  resumeIndexing: 'Resume',

  // T18d: Ask over the knowledge
  ask: 'Ask',
  askTheArea: 'Ask this area',
  newQuestion: 'New question',
  earlierQuestions: 'Earlier questions',
  citation: 'Citation',

  // T20b: «To triage» (notes tagged #triage) on the Attention page and in the bot's Settings
  toTriage: 'To triage',
  markHandled: 'Mark handled',
  receivesTriage: 'Receives notes to triage',
  // T20c
  replyLanguage: 'Reply language',
  replyLanguageAuto: 'Same as the last message',

  // T16a: tabs in the Notes pane
  openNotes: 'Open notes',
  newTab: 'New tab',
  closeTab: 'Close tab',
  pin: 'Pin',
  unpin: 'Unpin',
  // T23a: pinned notes in Knowledge (not pinned tabs)
  pinned: 'Pinned',
  pinToKnowledge: 'Pin to knowledge',
  unpinFromKnowledge: 'Unpin from knowledge',
  noteActions: 'Note actions',
  dismiss: 'Dismiss',
  discard: 'Discard',
  unsavedChanges: 'Unsaved changes',

  // Bot sidebar, extra sections
  now: 'Now',
  proposals: 'Pending proposals',
  tasks: 'Tasks',
  log: 'Log',
  enabledProjects: 'Enabled areas',
  theme: 'Theme',

  // T12: «Running» says who started what, and where («Bots» is `bots` above: same concept)
  groupByStarter: 'Group by who started it',
  starterYou: 'You',
  starterPipelines: 'Pipelines',
  starterSchedules: 'Schedules',
  starterOther: 'Other',

  // Common actions
  cancel: 'Cancel',
  confirm: 'Confirm',
  save: 'Save',
  rename: 'Rename',
  remove: 'Remove',
  closeNotice: 'Close the notice',
  approve: 'Approve',
  reject: 'Reject',
  retry: 'Retry',
  close: 'Close',
  open: 'Open',
  delete: 'Delete',
  readOnly: 'Read-only',
  // T25a: Settings › Updates; T35: About
  updates: 'Updates',
  checkForUpdates: 'Check for updates',
  download: 'Download',
  restartNow: 'Restart now',
  later: 'Later',
  about: 'About Cortex',
  openAbout: 'Version and updates',
  updateFoundDot: 'Update available',
  // T24a: a Claude terminal's permission mode
  restart: 'Restart',
  loading: 'Loading…',
  appearance: 'Appearance',
  data: 'Data',

  // Page titles without data
  botNotFound: 'Bot not found',
  noProjects: 'No areas yet',
  pickProject: 'Pick an area',
  notStarted: 'Cortex did not start',

  // T17: the user-facing name is «Area» (the identifiers, keys and files stay `project`)
  area: 'Area',
  allAreas: 'All areas',
  areaName: 'Area name',
  areaTheme: 'Area theme',
  areaFolder: 'Area folder',
  areaMcpServers: 'Area MCP servers',
  byArea: 'By area',
  noArea: 'No area',
  forTheArea: 'For the area',

  // T18b: MCP registry and agent MCP scope
  addMcp: 'Add MCP',
  editMcp: 'Edit MCP',
  name: 'Name',
  transport: 'Transport',
  command: 'Command',
  arguments: 'Arguments',
  variables: 'Variables',
  headers: 'Headers',
  secret: 'Secret',
  replace: 'Replace',
  addRow: 'Add a row',
  areasOfMcp: 'Areas where it appears',
  ownMcpServers: 'Own MCP servers',
  mcpCalls: 'Calls',
  mcpScopeTitle: 'MCP servers it can use',
  mcpPolicy: 'MCP servers of new agents',
  mcpForSession: 'MCP servers for this session',

  // T19a: split view and typed tabs
  splitRight: 'Split right',
  splitDown: 'Split down',
  resizePanes: 'Resize the panes',
  mcpResult: 'MCP result',
  askAnswer: 'Ask answer',
  openInTab: 'Open in a tab',

  // T19b: the note editor's font (Settings › Appearance)
  editor: 'Editor',
  editorFont: 'Editor font',
  editorFontSize: 'Editor font size',
  customFont: 'Custom…',
  customFontFamily: 'Custom font family',

  // T21c: shell usability
  search: 'Search',
  noteView: 'Note view',
  besideTheChat: 'Beside the chat',
  openBesideTheChat: 'Open beside the chat',
  resizeSidebar: 'Resize the sidebar',
  areaContents: 'Area contents',
  botContents: 'Bot contents',

  // T23b: talking to Cortex
  cortex: 'Cortex',
  cortexChat: 'Cortex chat',
  cortexMayAct: 'Cortex may act here',
  removeCortex: 'Remove Cortex',
  undo: 'Undo',
  undone: 'Undone',
  create: 'Create',
  cancelled: 'Cancelled',
  notification: 'Notification',

  // T22c: area icons
  changeIcon: 'Change icon…',
  removeIcon: 'Remove icon',
  areaIcon: 'Icon',
  iconEmoji: 'Emoji',
  iconIcons: 'Icons',
  iconImage: 'Image',
  iconKinds: 'Icon kind',
  searchIcons: 'Search icons',
  useEmoji: 'Use',
  chooseImage: 'Choose an image…',

  // T22e: the pipeline board's views, zoom and agent popover
  boardView: 'Board view',
  board: 'Pipeline board',
  states: 'States',
  zoomIn: 'Zoom in',
  zoomOut: 'Zoom out',
  zoomReset: 'Back to 100 %',
  fit: 'Fit',
  boardControls: 'Board zoom',
  proposedStates: 'System states',
  stateHistory: 'State history',
  stateStart: 'Start',
  stateDone: 'Done',
  moreDetails: 'More details',
  description: 'Description',
  platform: 'Platform',
  model: 'Model',
  permissionMode: 'Permission mode',
  tools: 'Tools',
  source: 'Source',
  inputStates: 'Input states',
  outputStates: 'Output states',
  feedsGates: 'Feeds gates',
  inThisRun: 'In this run',
  started: 'Started',
  ended: 'Ended',
  // T22f: attachments in chats
  attachFiles: 'Attach files',
  removeAttachment: 'Remove attachment',
  attachment: 'Attachment',
  attachedFiles: 'Attached files',
} as const

export type LabelKey = keyof typeof L

/** T25a: Settings › Updates; T35 (I34): About (prose). */
export const UPDATES = {
  /** T35c (review L2): neutral, true of every inert build. */
  notConfigured: 'Updates are not enabled in this build.',
  notConfiguredHint: 'A release build with updates enabled checks GitHub Releases; this one makes no request.',
  unsigned: 'Updates from GitHub (not Apple-signed)',
  idle: 'No check yet.',
  checking: 'Checking for updates…',
  upToDate: 'Cortex is up to date.',
  recordsOnly: 'This development build verifies an update but never installs it.',
  network: 'The update check is the only network access Cortex makes, and only to the configured address.',
  /** «0.2.0 · abc1234 · 2026-12-14» */
  buildLine: (version: string, commit: string, date: string) => `${version} · ${commit} · ${date}`,
  currentVersion: (v: string) => `Current version: ${v}`,
  available: (v: string) => `Update available · ${v}`,
  downloading: (received: number, total: number | null) =>
    total && total > 0 ? `Downloading… ${Math.min(100, Math.round((received / total) * 100))}%` : `Downloading… ${(received / 1_048_576).toFixed(1)} MB`,
  ready: (v: string) => `${v} is downloaded and verified.`,
  later: (v: string) => `${v} installs when Cortex quits, or at the next launch.`,
  installing: (v: string) => `Cortex is restarting to install ${v}…`,
  recorded: 'The update verified. This build does not install it.',
  restartNote: 'Restart now closes Cortex the usual way (agents, terminals and Sessions stop; terminals come back as Paused · restart), installs the update and reopens Cortex.',
  /** T35c (review L7): the notes come from the release page; the signature does not cover them. */
  notesLabel: 'Release notes · from GitHub, not verified',
  settingsLink: 'Updates live in About: the version, the update found, its notes, Download and Restart.',
}

/** The chat modes' short labels: the chat footer, Settings › Chat and (T24a) the Claude terminal tab. */
export const MODE_LABEL: Record<ChatMode, string> = { readOnly: 'Read', plan: 'Plan', edit: 'Edit', full: 'Full' }

/** T33b: the chat's mode as shown, with the bot that set Full («Full · set by <bot>»). */
export const chatModeLabel = (conv: { mode: ChatMode; modeSetBy?: { name: string } }) =>
  conv.mode === 'full' && conv.modeSetBy ? `${MODE_LABEL.full} · set by ${conv.modeSetBy.name}` : MODE_LABEL[conv.mode]

/** T33: the chat list's «Full» badge. */
export const MODE_FULL_HINT = 'This chat runs in Full: the same tools as a terminal claude.'

/** T33: the modes a default (Settings › Chat) or a terminal's own menu can take: never Full. */
export const DEFAULT_MODES: ChatMode[] = ['readOnly', 'plan', 'edit']

/** T24a: the confirmation before a running Claude terminal restarts in another mode. */
export const restartInModeQuestion = (mode: ChatMode) => `Restart Claude in ${MODE_LABEL[mode]} mode? A turn in progress is interrupted.`

/** Review fix (T24a N4): on a stopped Claude terminal, picking a mode starts Claude in it. */
export const startInModeHint = 'Picking a mode starts Claude in it.'

/** Review fix (T24a S1): Rust's words when Edit in the main folder has no confirmation (`conflict`). */
export const MAIN_FOLDER_WRITE_CONFLICT = 'Writing in the main area folder needs a confirmation.'

/** T36: Rust's words when Full (or a Claude profile of yours) in the main folder has no area confirmation yet. */
export const FULL_MAIN_FOLDER_CONFLICT = 'Full in the main area folder needs a confirmation, once for this area.'

/** T36: the terminals' brain picker. */
export const BRAIN = {
  brain: 'Brain',
  profile: 'Profile',
  model: 'Model',
  defaultModel: 'Default',
  yours: 'yours',
  open: 'Open',
  switch: 'Restart with it',
  detectAgain: 'Detect again',
  loading: 'Looking for the brains…',
  state: { ready: 'Ready', needsSignIn: 'Needs sign-in', notInstalled: 'Not installed', disabled: 'Disabled by probe' },
  fix: { signIn: 'How to sign in', install: 'How to install', why: 'Why' },
  /** The header's brain button when the terminal continues a chat. */
  leavesChat: 'Another brain, a profile of yours or a model makes this terminal leave its chat (the chat keeps its conversation).',
  restartNotice: 'The terminal restarts: a turn in progress is interrupted.',
} as const

/** T12: fixed phrases and sentence fragments (not navigation, so not in sentence case). */
export const P = {
  // T22c: area icons (prose)
  typeEmoji: 'Or type one emoji',
  chooseIconImage: 'Choose an image for the area',
  iconImageFilter: 'Image (PNG, JPEG)',
  iconImageHint: 'PNG or JPEG, up to 1 MB. Cortex keeps a 128 px copy.',
  oneEmoji: 'Type a single emoji.',
  byYou: 'by you',
  projectFolder: 'area folder',
  botFolder: 'bot folder',
  missingFolder: 'missing folder',
  sessionsWaitForApproval: 'Sessions this bot starts always wait for your approval, except in “Full access”.',
  // T23a
  pinsReadOnly: 'Read-only: pinned notes cannot be changed',
  pinnedReorderHint: 'Drag to reorder, or ⌥↑ ⌥↓',
  // T16a
  pinnedTabHint: 'Pinned tab: unpin it to close it',
  tooManyTabs: 'Too many tabs with unsaved changes or pins: close one first',
  // T19a
  tooManyPanes: 'At most four panes: two across and two down',
  snapshotGone: 'This snapshot is no longer there.',
  snapshotReadOnly: 'A read-only snapshot: what was seen at that time. Refresh takes a new one.',
  askRefreshHint: 'Refresh asks the question again, as a new turn of its Ask chat.',
  // T27d: the texts with shortcuts are read through `shortcutText` (⌘ on macOS, Ctrl+ elsewhere).
  get splitShortcuts() {
    return shortcutText('⌘\\ split right · ⌥⌘\\ split down · ⌘⌥← ⌘⌥→ move between panes · drag a tab to a pane edge to split there')
  },
  get newTabPrompt() {
    return shortcutText('Pick a note on the left, or press ⌘P to find one.')
  },
  readingFiles: 'Reading the files…',
  get browseHint() {
    return shortcutText('In the tree on the left: ↑↓ to move · → opens the folder · ← closes it · Return opens the file · ⌘P quick open · ⌘T new tab')
  },
  // T18a
  readOnlyItem: 'Read-only here: edit memories in the bot’s pages and proposals, chats and Sessions in their panes.',
  noMcpServers: 'No MCP servers in this area yet.',
  // T21d: the technical detail behind the user words (tooltips).
  noMcpServersDetail: 'Add one with +, or list it in the area’s .mcp.json (or a plugin): Cortex reads those files.',
  noBotMemories: 'No bot is enabled in this area.',
  noHistory: 'No chats or Sessions yet.',
  notProbed: 'not probed',
  mcpLiveSource: 'A live source: Cortex lists it and never copies it. It starts only when you test it.',
  get tabShortcuts() {
    return shortcutText('⌘T new tab · ⌘W close · ⌘1–⌘8 go to tab · ⌘9 last tab · ⌃Tab next · ⌃⇧Tab previous · middle-click closes')
  },
  // T17: «area» in sentences
  areaKind: 'area',
  noAreas: 'No areas.',
  noChatsInArea: 'No chats in this area.',
  notGitRepo: 'The area is not a git repository.',
  notGitRepoNoSession: 'The area is not a git repository: no Session, because a Session is a git worktree.',
  notGitRepoNoSessions: 'The area is not a git repository: Sessions are not available.',
  areaFolderGone: 'The area folder is gone: sending not available.',
  chatIntro: 'A chat talks to Claude in the area folder. It starts in Read mode: it reads and searches, it does not write.',
  terminalIntro: 'The login shell in the area folder, or an interactive agent. ⇧Return adds a line without sending.',
  areaThemeHint: 'The area theme: it applies to the pane and to this bar.',
  get areaThemeNote() {
    return shortcutText('An area’s theme is chosen from its bar. ⌘B opens and closes the sidebar.')
  },
  reopenWhenAreaOpens: 'When the area opens, up to the limit. Off: they stay “paused · restart”, with Reopen.',
  botCanDoInAreas: 'What it can do in the enabled areas',
  /** T22a: under the platform table of «+ New bot» (T22b: followed by `T.localPlatforms`). */
  platformsVerified: 'A platform can be chosen once its capabilities are verified.',
  /** I25: Codex bots use OpenAI through your account, signed in once per bot. */
  codexAccount: 'Codex uses your OpenAI account: sign it in once per bot (its first run tells you the command).',
  /** T22a: a mode the platform does not support yet. */
  modeNotSupported: 'Not supported by this platform yet',
  botOutsideAreas: 'Outside the enabled areas the bot sees only titles and states. None is checked: you choose.',
  modeAskHelp: 'Reads everything in the enabled areas; every action becomes a proposal to approve.',
  modeFullAccessHelp: 'Does everything in the enabled areas, the main folder included. Never outside them.',
  noEnabledAreas: 'No enabled areas: it only looks.',
  noPluginsInArea: 'No plugins installed in the area.',
  marketWritesOnly: 'Install and Remove only write the area’s',
  readsAreasFrom: 'Cortex Tauri reads the Swift app’s areas from',
  chooseAreaFolder: 'Choose the area folder',
  confirmEditMainFolder: 'Switch to Edit: Claude will be able to write in the area’s main folder, not in a worktree.',
  areaNote: 'Area note',
  editMainFolderWarning: 'Claude will be able to write in the area’s main folder, not in a worktree.',
  fullMainFolderWarning:
    'Full gives Claude the same tools as in a terminal (Bash, your MCP servers) in the area’s main folder; your Claude Code settings decide what runs without asking. Bots in “Full access” enabled on this area can then also use Full there (they set it on its chats themselves). Confirm once for this area: you can revoke it in the area’s sidebar.',
  fullModeArea: 'Full in main folder',
  fullModeAreaHint: 'Chats of this area may run in Full in its main folder, also when a bot in “Full access” sets it. Revoke to be asked again.',
  botChatFooter: 'The bot reads in its folder and in the enabled areas; it acts only with Cortex’s tools, according to its permissions. “From now on …” proposes a rule.',
  readOnlyTurnInArea: 'a read-only Claude Code turn, in the area folder.',
  // T18b
  secretStored: 'stored as a secret',
  // T27d: the system's secret store by name (the Credential Manager on Windows).
  get secretStoredDetail() {
    return `Kept in the ${secretStore()}: Cortex never shows it again. Replace sets a new value.`
  },
  secretsGoToStore: 'Values marked secret are never written to Cortex’s files, logs or command lines. Agents get them in their environment only.',
  get secretsGoToStoreDetail() {
    return `Secrets go to the ${secretStore()}; the launch details go to mcp-registry.json in Cortex’s data folder.`
  },
  oneArgumentPerLine: 'one argument per line',
  scopeNotRecorded: 'This agent was here before MCP scopes: nothing is granted until you switch a server on.',
  scopeAllArea: 'Gets every MCP server added in Cortex for its areas, unless switched off here. Servers from the area’s files need their own switch.',
  approvedAtInstall: 'approved at install',
  noAreaMcps: 'No MCP servers in its areas yet: add one in Knowledge.',
  readOnlyGrantHint: 'Only the tools the server marks read-only (readOnlyHint) are passed.',
  noMcpCalls: 'No calls yet.',
  mcpAddedSource: 'Added in Cortex.',
  get mcpAddedDetail() {
    return `Launch details in mcp-registry.json (Cortex’s data folder); secret values in the ${secretStore()}.`
  },
  mcpSessionClaudeOnly: 'Only Claude Code gets them; other agents start without.',
  mcpPolicyOwn: 'Your bots and Sessions get every MCP server added for their areas',
  mcpPolicyMarket: 'Marketplace agents get the area’s MCP servers too',
  mcpPolicyNote: 'Applies to agents created from now on: existing agents keep what they have.',
  removeMcpQuestion: 'Remove this MCP server from every area and delete its secrets?',
  // T18c
  searchPlaceholder: 'Search notes, memories, chats and Sessions…',
  searchFieldPlaceholder: 'Search',
  searchTypeToStart: 'Type a few words: notes, files, bot memories, chats and Sessions of the area are searched. MCP servers are live sources and are not indexed.',
  get searchHint() {
    return shortcutText('↑↓ picks · Return opens at the match · ⌘Return in a new tab · Esc closes')
  },
  searchTruncated: 'Only the first 200 results: add a word to narrow the search.',
  indexWaiting: 'The search index starts in a moment.',
  indexCancelled: 'Indexing stopped: results may be incomplete.',
  // T18d
  askIntro: 'Ask about this area. The answer comes only from its notes and files, bot memories, chats and Sessions, with numbered citations: click one to open the item at the cited lines.',
  askTools: 'The agent can only search and read this area’s knowledge: no files, no commands, no web.',
  // T20b
  triageIntro: 'Notes of your areas tagged #triage. A bot that receives notes to triage gets each new one as a task, once.',
  receivesTriageHint: 'Each note tagged #triage in its enabled areas and not handled yet becomes one task for this bot, once (the open ones too, when you turn this on); when it replies to the task, the note is marked handled. The note itself is never edited.',
  replyLanguageHint: 'Adds one line to the bot’s prompt, such as “Reply in Italian.” With “Same as the last message” it answers in the language you write in.',
  // T19b
  editorFontHint: 'Notes are written in a monospaced font; headings stand out by weight and size. Changes apply at once to every open note.',
  // T21c
  resizeSidebarHint: 'Drag to resize; double-click for the default width.',
  // T21d
  folderNotFound: 'Folder not found',
  askPlaceholder: 'Ask about this area…',
  testBeforeSave: 'Tries the server with these values; nothing is saved. Save works whatever the result.',
  testingConnection: 'Testing…',
  botsRunningTail: 'running',
  // T23b
  cortexIntro: 'Ask Cortex to pin or unpin a note, open an area, a note, a pane, a pipeline or a bot, or create a note from a template. It acts only in areas where “Cortex may act here” is on, and every action can be undone.',
  cortexFooter: 'Cortex acts with the app’s own tools, one action at a time; every action can be undone.',
  cortexPlaceholder: 'Ask Cortex…',
  cortexMention: 'Starts with @cortex: Cortex answers, not the chat’s agent (whose session does not see this exchange).',
  // T22e
  boardAgentsHint: 'Click an agent for its details, a gate for its rule and decision. Green arrows are handoffs already done.',
  get boardZoomHint() {
    return shortcutText('Wheel or pinch to zoom, drag the background to move, ⌘+ ⌘− ⌘0 while the board has focus.')
  },
  statesHint: 'States the work passes through; agents and gates are the arrows between them. The highlighted state is where the selected run is now.',
  implicitStatesHint: 'This pipeline declares no states: Cortex derives one after each node.',
  stateWarningsTitle: 'The states have problems (they do not block a run):',
  noStateHistory: 'No state change yet in this run.',
  noStateRecorded: 'This run started before the pipeline declared its states: none were recorded.',
  noRunSelected: 'No run selected.',
  notInMap: 'Not found in this folder’s map.',
  defaultModel: 'the platform’s default',
  none: 'none',
  rejectedTo: 'if rejected',
  stateNow: 'now',
  stateNew: 'new',
  stateRemoved: 'removed',
  proposedStatesHint: 'The states the work passes through. A state kept from the existing pipeline keeps its id.',
  // T22f: attachments in chats (why the controls are off, limits, the transcript)
  attachAsk: 'Ask reads only the area’s knowledge',
  attachCortex: 'The Cortex chat does not take attachments',
  attachEngine: 'This engine has no verified file read',
  attachReadOnly: 'The data folder is read-only',
  dragInstead: 'Drag the file instead',
  fileGone: 'File no longer available',
  tooManyFiles: 'At most 10 files in a message.',
  tooLarge: 'Larger than 20 MB: attach a smaller file.',
  dropToAttach: 'Drop the files to attach them',
  chooseAttachments: 'Choose files to attach',
  attachHint: 'Attach files (or drop them here, or paste files or a screenshot)',
} as const

const T_BOTS_LEAD = (running: number) => `Bots: ${running} of`

/** Labels composed with a piece of data (name, number). Each one has its pattern for the test. */
export const T = {
  // T22d: a restored Agents page whose pipeline, run or agent is gone (the quiet restore line)
  pipelineGone: (id: string) => `The pipeline “${id}” is no longer there`,
  // T22e
  afterNode: (name: string) => `after ${name}`,
  zoomPercent: (n: number) => `${n} %`,
  currentState: (label: string) => `Current state: ${label}`,
  stateOf: (label: string) => `State ${label}`,
  runGone: (id: string) => `The run “${id}” is no longer there`,
  agentGone: (path: string) => `“${path}” is no longer there`,
  allBotsCount: (n: number) => `${L.allBots} (${n})`,
  attentionAria: (n: number, urgent: number) => (n === 0 ? `${L.attention}: none` : `${L.attention}: ${n}${urgent ? `, ${urgent} urgent` : ''}`),
  runningAria: (n: number) => (n === 0 ? `${L.running}: nothing` : `${L.running}: ${n}`),
  // T28a (I29): the area's activity dot in bar 1 (tooltip parts, joined by « · »).
  areaRunning: (n: number, parts: string[]) => `${n} running: ${parts.join(', ')}`,
  areaWaiting: (n: number, parts: string[]) => `${n} waiting for you: ${parts.join(', ')}`,
  areaQueued: (n: number) => `${n} queued`,
  areaActivity: (area: string, summary: string) => `${area}: ${summary}`,
  areaActivityOpen: (area: string, summary: string) => `${area}: ${summary}. Open ${L.running} for ${area}`,
  runningInArea: (area: string) => `${L.running} in ${area}`,
  archivedCount: (n: number) => `${L.archived} (${n})`,
  proposalsCount: (n: number) => `${L.proposals} · ${n}`,
  agenticTitle: (name: string) => `The agentic system of ${name}`,
  folderTitle: (name: string) => `What is in the ${name} folder`,
  readWithAITitle: (name: string) => `${L.readWithAI} · ${name}`,
  filesOf: (name: string) => `Notes and files of ${name}`,
  // T23a
  unpinnedDeleted: (name: string) => `${name} was deleted and unpinned`,
  // T18a
  moreItems: (n: number) => shortcutText(`${n} more: use ⌘P to find them`),
  memoriesOf: (bot: string) => `Memories of ${bot}`,
  liveAgents: (n: number, max: number) => `${L.liveAgents}: ${n} of ${max}`,
  // T18d
  citedLines: (from: number, to: number) => (from === to ? `Cited line ${from}` : `Cited lines ${from}–${to}`),
  openCitation: (n: number, where: string) => `Open citation ${n}: ${where}`,
  // T17
  areaMenu: (name: string) => `${L.area} ${name}`,
  // T22c
  iconOf: (name: string) => `Icon of ${name}`,
  noIconMatch: (q: string) => `Nothing matches “${q}”.`,
  botOnThisArea: (bot: string) => `${bot} on this area`,
  usesInEnabledAreas: (n: number) => `What it uses in the enabled areas · ${n}`,
  tempData: (path: string) => `Cortex is using a temporary folder (${path}): areas, chats and state are lost when the Mac restarts.`,
  areaSettings: (server: string) => `area settings (${server})`,
  confirmAreaDefault: (rule: string) => `Adds ${rule} to the area defaults: it will apply to new chats, not to existing ones.`,
  confirmAreaServers: (server: string) => `Loads the area settings in this chat: MCP servers (${server}), but also the area’s hooks and permissions (and its environment variables): hooks run commands at every prompt.`,
  tryInAreaFolder: (cmd: string) => `Start “${cmd}” in the area folder to test it?`,
  // T18b
  connectToTest: (url: string) => `Connect to ${url} to test it?`,
  // T18c
  noSearchHits: (q: string) => `Nothing found for “${q}”.`,
  indexing: (done: number, total: number) => `Indexing… ${done} of ${total}`,
  indexReady: (n: number) => `${n} ${n === 1 ? 'item' : 'items'} indexed`,
  enablePluginLocal: (name: string) => `Enable “${name}” in the area (.claude/settings.json)?`,
  enablePluginRemote: (name: string, source: string) => `Enable “${name}” in the area? Claude Code will download it from ${source} on its next start.`,
  pluginsInstalledInArea: (n: number) => `${n} plugins installed in the area.`,
  runCommandsQuestion: (commands: string[], edits: boolean, writers: boolean) =>
    `Runs ${commands.length === 1 ? 'a command' : `${commands.length} commands`} in the ${edits ? 'worktree' : 'area'}: ${commands.join(' · ')}${writers ? ' (some steps can edit files: every command waits for your yes)' : ''}. Start?`,
  // T19a
  takenFrom: (when: string, source: string) => `Taken ${when} · from ${source}`,
  paneLabel: (n: number) => `Pane ${n}`,
  // T16a
  closeUnsaved: (name: string) => `“${name}” has changes that could not be saved.`,
  closeConflict: (name: string) => `“${name}” changed on disk while you were editing it. Save writes yours over it.`,
  // T20b
  handledBy: (who: string) => (who === 'you' ? 'Handled by you' : `Handled by ${who}`),
  triageCount: (n: number) => `${L.toTriage} · ${n}`,
  // T12
  byBot: (name: string) => `by bot ${name}`,
  fromChat: (title: string) => `from chat "${title}"`,
  byPipeline: (name: string) => `by pipeline ${name}`,
  bySchedule: (time: string) => `by the ${time} schedule`,
  byAgent: (name: string) => `by agent ${name}`,
  fromTerminal: (title: string) => `from terminal "${title}"`,
  byGeneric: (what: string) => `by ${what}`,
  runningFor: (elapsed: string) => `for ${elapsed}`,
  starterGroup: (label: string, n: number) => `${label} · ${n}`,
  runningSummary: (n: number, parts: string[]) => (n === 0 ? 'Nothing running' : `${n} running: ${parts.join('; ')}`),
  // T20c: one group of the summary («1 bot turn, 2 terminals started by you») and one count in it.
  runningGroup: (counts: string[], who: string) => `${counts.join(', ')} started ${who}`,
  runningCount: (n: number, kind: RunningKind) => `${n} ${RUNNING_KIND_NOUN[kind][n === 1 ? 0 : 1]}`,
  // T21c: sidebar 2's bots counter and its tooltip; the note view menu's button.
  botsRunning: (running: number, max: number) => `${T_BOTS_LEAD(running)} ${max} ${P.botsRunningTail}`,
  botsRunningLead: (running: number) => T_BOTS_LEAD(running),
  botsQueueHint: (running: number, max: number, queued: number) => `${running} of at most ${max} bots running in this area · ${queued} queued`,
  noteViewIs: (mode: string) => `${L.noteView}: ${mode}`,
  // T22b: the platforms that run on the local model (those with a default model), under the table.
  localPlatforms: (names: string[]) =>
    names.length === 0
      ? ''
      : `${names.length === 1 ? names[0] : `${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}`} ${names.length === 1 ? 'runs' : 'run'} on the local Ollama model: no account, no key.`,
} as const

/** T20c: what is running, singular and plural, for the Running summary. */
export const RUNNING_KIND_NOUN: Record<RunningKind, [string, string]> = {
  chatTurn: ['chat turn', 'chat turns'],
  bot: ['bot turn', 'bot turns'],
  pipeline: ['pipeline run', 'pipeline runs'],
  session: ['Session', 'Sessions'],
  terminal: ['terminal', 'terminals'],
  check: ['check', 'checks'],
}
/** The order of the kinds inside a group of the summary: the record's (which must name every kind). */
export const RUNNING_KIND_ORDER = Object.keys(RUNNING_KIND_NOUN) as RunningKind[]

/** T20c (I6): the «Reply language» choices, the codes Rust knows (`REPLY_LANGUAGES` in `bots/model.rs`). */
export const REPLY_LANGUAGES: { code: string; label: string }[] = [
  { code: 'en', label: 'English' },
  { code: 'it', label: 'Italian' },
  { code: 'fr', label: 'French' },
  { code: 'de', label: 'German' },
  { code: 'es', label: 'Spanish' },
  { code: 'pt', label: 'Portuguese' },
]

/** The same composed labels, as regular expressions: to recognize them in the DOM. */
export const TEMPLATES: RegExp[] = [
  /^All bots \(\d+\)$/,
  /^Attention: (none|\d+(, \d+ urgent)?)$/,
  /^Running: (nothing|\d+)$/,
  /^Archived \(\d+\)$/,
  /^Pending proposals · \d+$/,
  /^The agentic system of .+$/,
  /^What is in the .+ folder$/,
  /^Read with AI · .+$/,
  /^Notes and files of .+$/,
  /^Cited lines? \d+(–\d+)?$/,
  /^Open citation \d+: .+$/,
  /^\d+ more: use (⌘|Ctrl\+)P to find them$/,
  /^Memories of .+$/,
  /^Live agents: \d+ of \d+$/,
  /^To triage · \d+$/,
  /^Handled by .+$/,
  /^Bots: \d+ of \d+ running$/,
  /^Note view: .+$/,
  /^after .+$/,
  /^\d+ %$/,
  /^Current state: .+$/,
  /^State .+$/,
]

/** A chat title as shown: the default one on disk becomes «New chat». */
export const DEFAULT_CHAT_TITLE_ON_DISK = 'Nuova conversazione'
export function chatTitle(title: string | null | undefined): string {
  const t = title?.trim()
  return !t || t === DEFAULT_CHAT_TITLE_ON_DISK ? L.newChat : t
}

/** The one tab order. The bot pane skips Terminal and adds Settings at the end. T21c: the pane's tabs are
 *  the only switcher; sidebar 2 follows the pane and has no tabs of its own. */
export type Tab = { value: Pane; label: string }
export const TAB_ORDER: Pane[] = ['chat', 'terminal', 'files', 'agents']
const LABEL: Record<Exclude<Pane, 'session'>, string> = { chat: L.chat, terminal: L.terminal, files: L.knowledge, agents: L.agents, settings: L.settings }
const tabs = (values: Exclude<Pane, 'session'>[]): Tab[] => values.map((value) => ({ value, label: LABEL[value] }))

export const PROJECT_PANE_TABS: Tab[] = tabs(['chat', 'terminal', 'files', 'agents'])
export const BOT_PANE_TABS: Tab[] = tabs(['chat', 'files', 'agents', 'settings'])

/** Every fixed label, for the test and for the smoke check. */
export const GLOSSARY: ReadonlySet<string> = new Set(Object.values(L))

/** True if `s` comes from the glossary: a constant, a composed label or a piece of data (name, title). */
export function fromGlossary(s: string, data: Iterable<string> = []): boolean {
  const x = s.replace(/\s+/g, ' ').trim()
  if (!x) return true
  if (GLOSSARY.has(x) || TEMPLATES.some((r) => r.test(x))) return true
  for (const d of data) if (d.trim() === x) return true
  return false
}
