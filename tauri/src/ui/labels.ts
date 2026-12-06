// Glossario dell'interfaccia (T9 §3): un nome per concetto, in sentence case. Le etichette di
// navigazione (barra 1, barra 2, tab, briciole, titoli di pagina e gli `aria-label` di quelle regioni)
// vengono solo da qui. Non è un sistema i18n: sono costanti. `test/labels.test.tsx` fallisce se una
// voce di navigazione non viene da qui o se un livello ripete il padre.
//
// Scelte (vedi tauri/UI.md):
// - «Chat» in UI, mai «Conversazione» (il tipo Rust/TS resta `Conversation`; il titolo predefinito
//   su disco resta «Nuova conversazione» come lo scrive Swift, ma si mostra «Nuova chat»).
// - «Sessione» = worktree + agente di Cortex; il processo sotto una chat è la «sessione di Claude»;
//   l'avvio corrente dell'app è «questa apertura».
// - «In corso» è la voce di menu e la pagina; «In esecuzione ora» è la striscia di ciò che gira.
// - «Impostazioni» anche nel bot: il contesto basta.

import type { Pane } from '../state/work'

export const L = {
  // Barra 1
  navigation: 'Navigazione',
  attention: 'Attenzioni',
  running: 'In corso',
  runningNow: 'In esecuzione ora',
  projects: 'Progetti',
  bots: 'Bot',
  allBots: 'Tutti i bot',
  /** Solo il testo visibile sotto l'icona in barra 1: lo `aria-label` resta «Tutti i bot (N)». */
  allBotsShort: 'Tutti',
  newBot: 'Nuovo bot',
  addProject: 'Aggiungi progetto',
  settings: 'Impostazioni',

  // Tab (riquadro e barra 2), nell'ordine unico Chat · Terminale · File · Agenti
  chat: 'Chat',
  terminal: 'Terminale',
  files: 'File',
  agents: 'Agenti',
  session: 'Sessione',

  // Regioni
  projectBar: 'Barra del progetto',
  botBar: 'Barra del bot',
  projectSections: 'Sezioni del progetto',
  botSections: 'Sezioni del bot',
  projectPane: 'Riquadro del progetto',
  botPane: 'Riquadro del bot',
  path: 'Percorso',
  projectBots: 'Bot del progetto',

  // Barra 2 › Chat
  newChat: 'Nuova chat',
  recentChats: 'Chat recenti',
  archived: 'Archiviate',
  archivedChats: 'Chat archiviate',
  noChat: 'Nessuna chat, ancora',

  // Barra 2 › Agenti
  map: 'Mappa',
  marketplace: 'Marketplace',
  configuredMarketplaces: 'Marketplace configurati',
  readWithAI: "Leggi con l'AI",
  sessions: 'Sessioni',
  newSession: 'Nuova sessione',
  terminals: 'Terminali',
  openTerminals: 'Terminali aperti',
  newTerminal: 'Nuovo terminale',
  projectAgents: 'Agenti del progetto',

  // T10a: chat e terminale, pausa, cartella occupata
  paused: 'In pausa',
  pausedIdle: 'In pausa · inattivo',
  pausedLimit: 'In pausa · tetto',
  // T11: riparti da dove eri
  pausedRestart: 'In pausa · riavvio',
  reopenLiveTerminals: 'Riapri i terminali che erano vivi',
  showInFinder: 'Mostra nel Finder',
  dataFolder: 'Cartella dati',
  continueInTerminal: 'Continua nel terminale',
  returnToChat: 'Torna alla chat',
  goToTerminal: 'Vai al terminale',
  openInTerminal: 'Aperta nel terminale',
  openInNewSession: 'Apri in una nuova sessione',
  startAnyway: 'Parti comunque nella cartella del progetto',
  useNewSession: 'Usa una nuova sessione',
  readOnlyTurn: 'Questo turno in sola lettura',
  agentIdle: 'Pausa degli agenti fermi',
  maxLiveAgents: 'Agenti vivi al massimo',
  liveAgents: 'Agenti vivi',

  // T10b: colori del terminale e segni sulle righe tue
  terminalColors: 'Colori',
  colorsFromTheme: 'Dal tema',
  colorsClassic: 'Classici',
  claudeThemeColors: 'Claude usa i colori del tema',
  shellMarks: 'Segni sulle righe tue',
  onlyMine: 'Solo i miei',

  // Barra 2 › File
  quickOpen: 'Apri veloce',

  // Barra 2 del bot, sezioni in più
  now: 'Ora',
  proposals: 'Proposte in attesa',
  tasks: 'Compiti',
  log: 'Registro',
  enabledProjects: 'Progetti abilitati',
  theme: 'Tema',

  // T12: «Running» says who started what, and where (English: the rest is translated in T13a)
  groupByStarter: 'Group by who started it',
  starterYou: 'You',
  starterBots: 'Bots',
  starterPipelines: 'Pipelines',
  starterSchedules: 'Schedules',
  starterOther: 'Other',

  // Titoli di pagina senza dati
  botNotFound: 'Bot non trovato',
  noProjects: 'Nessun progetto, ancora',
  pickProject: 'Scegli un progetto',
  notStarted: 'Cortex non è partito',
} as const

export type LabelKey = keyof typeof L

/** T12: fixed phrases and sentence fragments (not navigation, so not in sentence case). */
export const P = {
  byYou: 'by you',
  projectFolder: 'project folder',
  botFolder: 'bot folder',
  sessionsWaitForApproval: 'Sessions this bot starts always wait for your approval, except in «Full access».',
} as const

/** Le etichette composte con un dato (nome, numero). Ognuna ha il suo modello per il test. */
export const T = {
  allBotsCount: (n: number) => `${L.allBots} (${n})`,
  attentionAria: (n: number, urgent: number) => (n === 0 ? `${L.attention}: nessuna` : `${L.attention}: ${n}${urgent ? `, ${urgent} urgent${urgent === 1 ? 'e' : 'i'}` : ''}`),
  runningAria: (n: number) => (n === 0 ? `${L.running}: niente` : `${L.running}: ${n}`),
  archivedCount: (n: number) => `${L.archived} (${n})`,
  proposalsCount: (n: number) => `${L.proposals} · ${n}`,
  agenticTitle: (name: string) => `Il sistema agentico di ${name}`,
  folderTitle: (name: string) => `Cosa c'è nella cartella di ${name}`,
  readWithAITitle: (name: string) => `${L.readWithAI} · ${name}`,
  filesOf: (name: string) => `File di ${name}`,
  liveAgents: (n: number, max: number) => `${L.liveAgents}: ${n} di ${max}`,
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

/** Le stesse etichette composte, come espressioni regolari: per riconoscerle nel DOM. */
export const TEMPLATES: RegExp[] = [
  /^Tutti i bot \(\d+\)$/,
  /^Attenzioni: (nessuna|\d+(, \d+ urgent[ei])?)$/,
  /^In corso: (niente|\d+)$/,
  /^Archiviate \(\d+\)$/,
  /^Proposte in attesa · \d+$/,
  /^Il sistema agentico di .+$/,
  /^Cosa c'è nella cartella di .+$/,
  /^Leggi con l'AI · .+$/,
  /^File di .+$/,
  /^Agenti vivi: \d+ di \d+$/,
]

/** Il titolo di una chat come si mostra: quello predefinito su disco diventa «Nuova chat». */
export const DEFAULT_CHAT_TITLE_ON_DISK = 'Nuova conversazione'
export function chatTitle(title: string | null | undefined): string {
  const t = title?.trim()
  return !t || t === DEFAULT_CHAT_TITLE_ON_DISK ? L.newChat : t
}

/** L'ordine unico dei tab. Il riquadro del bot salta Terminale e aggiunge Impostazioni in coda; la
 *  barra 2 (progetto e bot) salta Terminale, che sta solo nel riquadro. */
export type Tab = { value: Pane; label: string }
export const TAB_ORDER: Pane[] = ['chat', 'terminal', 'files', 'agents']
const LABEL: Record<Exclude<Pane, 'session'>, string> = { chat: L.chat, terminal: L.terminal, files: L.files, agents: L.agents, settings: L.settings }
const tabs = (values: Exclude<Pane, 'session'>[]): Tab[] => values.map((value) => ({ value, label: LABEL[value] }))

export const PROJECT_PANE_TABS: Tab[] = tabs(['chat', 'terminal', 'files', 'agents'])
export const BOT_PANE_TABS: Tab[] = tabs(['chat', 'files', 'agents', 'settings'])
export const SIDEBAR_TABS = tabs(['chat', 'files', 'agents']) as { value: 'chat' | 'files' | 'agents'; label: string }[]

/** Tutte le etichette fisse, per il test e per il controllo dello smoke. */
export const GLOSSARY: ReadonlySet<string> = new Set(Object.values(L))

/** Vero se `s` viene dal glossario: una costante, un'etichetta composta o un dato (nome, titolo). */
export function fromGlossary(s: string, data: Iterable<string> = []): boolean {
  const x = s.replace(/\s+/g, ' ').trim()
  if (!x) return true
  if (GLOSSARY.has(x) || TEMPLATES.some((r) => r.test(x))) return true
  for (const d of data) if (d.trim() === x) return true
  return false
}
