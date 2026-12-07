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

import type { Pane } from '../state/work'

export const L = {
  // Rail
  navigation: 'Navigation',
  attention: 'Attention',
  running: 'Running',
  runningNow: 'Running now',
  projects: 'Projects',
  bots: 'Bots',
  allBots: 'All bots',
  /** Only the visible text under the rail icon: the `aria-label` stays «All bots (N)». */
  allBotsShort: 'All',
  newBot: 'New bot',
  addProject: 'Add project',
  settings: 'Settings',

  // Tabs (pane and sidebar), in the one order Chat · Terminal · Files · Agents
  chat: 'Chat',
  terminal: 'Terminal',
  files: 'Files',
  agents: 'Agents',
  session: 'Session',

  // Regions
  projectBar: 'Project bar',
  botBar: 'Bot bar',
  projectSections: 'Project sections',
  botSections: 'Bot sections',
  projectPane: 'Project pane',
  botPane: 'Bot pane',
  path: 'Path',
  projectBots: 'Project bots',

  // Sidebar › Chat
  newChat: 'New chat',
  recentChats: 'Recent chats',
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
  projectAgents: 'Project agents',

  // T10a: chat and terminal, pause, busy folder
  paused: 'Paused',
  pausedIdle: 'Paused · idle',
  pausedLimit: 'Paused · limit',
  // T11: pick up where you left off
  pausedRestart: 'Paused · restart',
  reopen: 'Reopen',
  reopenLiveTerminals: 'Reopen the terminals that were live',
  showInFinder: 'Show in Finder',
  dataFolder: 'Data folder',
  continueInTerminal: 'Continue in terminal',
  returnToChat: 'Back to chat',
  goToTerminal: 'Go to terminal',
  openInTerminal: 'Open in the terminal',
  openInNewSession: 'Open in a new session',
  startAnyway: 'Start anyway in the project folder',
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

  // Sidebar › Files
  quickOpen: 'Quick open',

  // T16a: tabs in the Notes pane
  openNotes: 'Open notes',
  newTab: 'New tab',
  closeTab: 'Close tab',
  pin: 'Pin',
  unpin: 'Unpin',
  discard: 'Discard',
  unsavedChanges: 'Unsaved changes',

  // Bot sidebar, extra sections
  now: 'Now',
  proposals: 'Pending proposals',
  tasks: 'Tasks',
  log: 'Log',
  enabledProjects: 'Enabled projects',
  theme: 'Theme',

  // T12: «Running» says who started what, and where («Bots» is `bots` above: same concept)
  groupByStarter: 'Group by who started it',
  starterYou: 'You',
  starterPipelines: 'Pipelines',
  starterSchedules: 'Schedules',
  starterOther: 'Other',

  // Common actions
  cancel: 'Cancel',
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
  loading: 'Loading…',
  appearance: 'Appearance',
  data: 'Data',

  // Page titles without data
  botNotFound: 'Bot not found',
  noProjects: 'No projects yet',
  pickProject: 'Pick a project',
  notStarted: 'Cortex did not start',
} as const

export type LabelKey = keyof typeof L

/** T12: fixed phrases and sentence fragments (not navigation, so not in sentence case). */
export const P = {
  byYou: 'by you',
  projectFolder: 'project folder',
  botFolder: 'bot folder',
  missingFolder: 'missing folder',
  sessionsWaitForApproval: 'Sessions this bot starts always wait for your approval, except in “Full access”.',
  // T16a
  pinnedTabHint: 'Pinned tab: unpin it to close it',
  tooManyTabs: 'Too many tabs with unsaved changes or pins: close one first',
  newTabPrompt: 'Pick a note below, or press ⌘P to find one.',
  tabShortcuts: '⌘T new tab · ⌘W close · ⌘1–⌘8 go to tab · ⌘9 last tab · ⌃Tab next · ⌃⇧Tab previous · middle-click closes',
} as const

/** Labels composed with a piece of data (name, number). Each one has its pattern for the test. */
export const T = {
  allBotsCount: (n: number) => `${L.allBots} (${n})`,
  attentionAria: (n: number, urgent: number) => (n === 0 ? `${L.attention}: none` : `${L.attention}: ${n}${urgent ? `, ${urgent} urgent` : ''}`),
  runningAria: (n: number) => (n === 0 ? `${L.running}: nothing` : `${L.running}: ${n}`),
  archivedCount: (n: number) => `${L.archived} (${n})`,
  proposalsCount: (n: number) => `${L.proposals} · ${n}`,
  agenticTitle: (name: string) => `The agentic system of ${name}`,
  folderTitle: (name: string) => `What is in the ${name} folder`,
  readWithAITitle: (name: string) => `${L.readWithAI} · ${name}`,
  filesOf: (name: string) => `Files of ${name}`,
  liveAgents: (n: number, max: number) => `${L.liveAgents}: ${n} of ${max}`,
  // T16a
  closeUnsaved: (name: string) => `“${name}” has changes that could not be saved.`,
  closeConflict: (name: string) => `“${name}” changed on disk while you were editing it. Save writes yours over it.`,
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
  runningSummary: (n: number, parts: string[]) => (n === 0 ? 'Nothing running' : `${n} running: ${parts.join(', ')}`),
} as const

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
  /^Files of .+$/,
  /^Live agents: \d+ of \d+$/,
]

/** A chat title as shown: the default one on disk becomes «New chat». */
export const DEFAULT_CHAT_TITLE_ON_DISK = 'Nuova conversazione'
export function chatTitle(title: string | null | undefined): string {
  const t = title?.trim()
  return !t || t === DEFAULT_CHAT_TITLE_ON_DISK ? L.newChat : t
}

/** The one tab order. The bot pane skips Terminal and adds Settings at the end; the sidebar (project
 *  and bot) skips Terminal, which lives only in the pane. */
export type Tab = { value: Pane; label: string }
export const TAB_ORDER: Pane[] = ['chat', 'terminal', 'files', 'agents']
const LABEL: Record<Exclude<Pane, 'session'>, string> = { chat: L.chat, terminal: L.terminal, files: L.files, agents: L.agents, settings: L.settings }
const tabs = (values: Exclude<Pane, 'session'>[]): Tab[] => values.map((value) => ({ value, label: LABEL[value] }))

export const PROJECT_PANE_TABS: Tab[] = tabs(['chat', 'terminal', 'files', 'agents'])
export const BOT_PANE_TABS: Tab[] = tabs(['chat', 'files', 'agents', 'settings'])
export const SIDEBAR_TABS = tabs(['chat', 'files', 'agents']) as { value: 'chat' | 'files' | 'agents'; label: string }[]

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
