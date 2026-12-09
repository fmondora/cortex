// T11: pick up where you left off. At startup the saved state (`BootInfo.state`) seeds the stores: pane
// and sidebar 2 tabs, terminal, Session and the chat to reopen, for every project and bot. T21c: the
// sidebar tab no longer drives the layout (sidebar 2 follows the pane); it is kept and written for
// older builds. Each
// reference is checked the first time you open that place; if it does not hold, fall back one level,
// with no error dialogs, at most a quiet line in the pane.
//
// T22d (I18): also the views added after T11: the Agents pane's page (pipeline, run, node; checked
// before it opens, falling back to the pipeline list), the Knowledge tree's open folders and folded
// groups, quick open's recents, Settings (open and its section) and the Cortex chat as the last place.
//
// Then every change of place, tab, chat, file, terminal or Session goes to Rust (`update_state`),
// which coalesces the writes. No polling. No process restarts from here: Rust decides which of the
// terminals alive at close to reopen (if the switch is on), the view starts them.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { AppStateFile, BootInfo, CortexChatState, PipelineViewPrefs, PlaceState, SavedAgentsPage, SettingsPaneState, StateLocation } from '../ipc/types'
import { BOT_PREFIX, placeId } from '../bots/model'
import { CORTEX_PLACE } from '../chat/cortexRoute'
import { T } from '../ui/labels'
import { useAgentic, type AgenticPage } from './agentic'
import { useBots } from './bots'
import { useChats } from './chats'
import { useKnowledge, type SourceGroup } from './knowledge'
import { pipelineKey, usePipelines } from './pipelines'
import { toSaved } from '../files/tabs'
import { toSavedLayout } from '../files/layout'
import type { SavedLayout, SavedLayoutTab } from '../ipc/types'
import { RECENTS, useFiles } from './files'
import { clearRestoredChats, setRestoredChat } from './restoreSeed'
import { fallbackSelection, onBoot, SETTINGS_FIRST, SETTINGS_SECTIONS, useApp, type Selection } from './store'
import { useWork, type Pane } from './work'

export type SidebarTab = 'chat' | 'files' | 'agents'
const SIDEBAR_TABS: SidebarTab[] = ['chat', 'files', 'agents']

/** T21c: sidebar 2 has no tabs of its own (it follows the pane), but `sidebarTab` is still read and
 *  written as before, for older builds: the value that matches the pane the user picks (the Sessions
 *  and terminals were in the old «Agents» tab). `null`: leave it as it is (a bot's Settings). */
export function sidebarTabFor(pane: Pane | undefined): SidebarTab | null {
  switch (pane) {
    case 'chat':
    case 'files':
    case 'agents':
      return pane
    case 'terminal':
    case 'session':
      return 'agents'
    default:
      return null
  }
}
const PANES: Pane[] = ['chat', 'terminal', 'files', 'agents', 'session', 'settings']

type ResumeState = {
  /** The sidebar 2 tab, per place (project id or `bot:<UUID>`). */
  sidebarTab: Record<string, SidebarTab>
  /** The quiet line of a fallback («README.md is gone»), per place. */
  notice: Record<string, string | null>
  setSidebarTab(place: string, tab: SidebarTab): void
  dismissNotice(place: string): void
}

export const useResume = create<ResumeState>()((set, get) => ({
  sidebarTab: {},
  notice: {},
  setSidebarTab(place, tab) {
    set({ sidebarTab: { ...get().sidebarTab, [place]: tab } })
  },
  dismissNotice(place) {
    set({ notice: { ...get().notice, [place]: null } })
  },
}))

/** The line for a file that is gone. */
export const missingFileNotice = (path: string) => `“${path}” is no longer there`

/* ---------- Funzioni pure (testate) ---------- */

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i
/** A place Rust accepts: a project (UUID) or a bot (`bot:<UUID>`). */
export const isPlaceKey = (k: string) => UUID.test(k) || (k.startsWith(BOT_PREFIX) && UUID.test(k.slice(BOT_PREFIX.length)))

/** The state's places with the UI keys (`bot:<UUID>` for bots), without `liveTerminals`. */
export function placesOf(state: AppStateFile | null | undefined): Record<string, PlaceState> {
  const out: Record<string, PlaceState> = {}
  const strip = (p: PlaceState): PlaceState => {
    const { liveTerminals: _live, ...rest } = p
    return rest
  }
  for (const [id, p] of Object.entries(state?.projects ?? {})) out[id] = strip(p)
  for (const [id, p] of Object.entries(state?.bots ?? {})) out[placeId(id)] = strip(p)
  return out
}

/** T23b: the Cortex chat is not a saved location (an older build could not read it): null keeps the last one. */
export function locationOf(sel: Selection): StateLocation | null {
  if (sel.kind === 'cortex') return null
  return sel.kind === 'project' || sel.kind === 'bot' ? { kind: sel.kind, id: sel.id } : { kind: sel.kind }
}

/** The pane tab to start from: the Session only if its id is there. */
export function seedPane(p: PlaceState): Pane | null {
  const pane = PANES.find((x) => x === p.pane) ?? null
  if (pane === 'session' && !p.sessionID) return 'chat'
  return pane
}

/** T22d: the Agents page as saved; «Read with AI» is not saved (opening it starts a reading turn). */
export function savedPage(page: AgenticPage | undefined): SavedAgentsPage | null {
  if (!page) return null
  switch (page.type) {
    case 'map':
      return { type: 'map' }
    case 'agent':
      return { type: 'agent', path: page.path }
    case 'market':
      return { type: 'market', ...(page.market ? { market: page.market } : {}), ...(page.plugin ? { plugin: page.plugin } : {}) }
    case 'pipeline':
      return { type: 'pipeline', id: page.id, ...(page.run ? { run: page.run } : {}), ...(page.run && page.node ? { node: page.node } : {}) }
    default:
      return null
  }
}

/** T22d: the Cortex chat's saved shape (absent = not the last place). */
export function cortexChatOf(c: CortexChatState | null | undefined): CortexChatState {
  return { open: !!c?.open, ...(c?.chatID ? { chatID: c.chatID } : {}) }
}

/** T22d: Settings' saved shape (absent = closed, on the first section). */
export function settingsPaneOf(sp: SettingsPaneState | null | undefined): SettingsPaneState {
  const section = sp?.section && (SETTINGS_SECTIONS as readonly string[]).includes(sp.section) ? sp.section : SETTINGS_FIRST
  return { open: !!sp?.open, section }
}

/* ---------- Module state ---------- */

/** The state read at startup, per place: the base that changes are laid over. */
let saved: Record<string, PlaceState> = {}
/** Places already restored in this launch. */
const restored = new Set<string>()
/** Last state sent to Rust, per place (JSON), and last place. */
let sent: Record<string, string> = {}
let sentLocation = ''
/** T22d: the Cortex chat and Settings as last sent (JSON) and the Cortex chat read at startup. */
let sentCortex = ''
let sentSettings = ''
let savedCortex: CortexChatState = { open: false }
/** The initial selection was a bot: checked when the list arrives. */
let botToCheck: string | null = null
let pending: Promise<void> = Promise.resolve()
let offs: (() => void)[] = []

/** For the tests: start from scratch. */
export function resetResume() {
  offs.forEach((f) => f())
  offs = []
  saved = {}
  restored.clear()
  sent = {}
  sentLocation = ''
  sentCortex = ''
  sentSettings = ''
  savedCortex = { open: false }
  botToCheck = null
  pending = Promise.resolve()
  clearRestoredChats()
  useResume.setState({ sidebarTab: {}, notice: {} })
}

/** Waits until the last `update_state` has reached Rust (the smoke, before exiting). */
export const flushStateSync = () => pending

const note = (place: string, text: string) => useResume.setState({ notice: { ...useResume.getState().notice, [place]: text } })

/* ---------- Seeding at startup ---------- */

function seed(boot: BootInfo, api: IpcClient) {
  resetResume()
  saved = placesOf(boot.state)
  sent = Object.fromEntries(Object.entries(saved).map(([k, p]) => [k, JSON.stringify(p)]))
  sentLocation = boot.state?.location ? JSON.stringify(boot.state.location) : ''
  const pane: Record<string, Pane> = {}
  const terminal: Record<string, string | null> = {}
  const session: Record<string, string | null> = {}
  const tabs: Record<string, SidebarTab> = {}
  const expanded: Record<string, Set<string>> = {}
  const recents: Record<string, string[]> = {}
  const collapsed: Record<string, SourceGroup[]> = {}
  const boards: Record<string, PipelineViewPrefs> = {}
  for (const [id, p] of Object.entries(saved)) {
    const pn = seedPane(p)
    if (pn) pane[id] = pn
    if (p.terminalID) terminal[id] = p.terminalID
    if (pn === 'session' && p.sessionID) session[id] = p.sessionID
    const tab = SIDEBAR_TABS.find((t) => t === p.sidebarTab)
    if (tab) tabs[id] = tab
    setRestoredChat(id, p.chatID)
    // T22d: the tree's folders, quick open's recents and the folded groups come back as they were.
    if (p.treeExpanded) expanded[id] = new Set(p.treeExpanded)
    if (p.recents?.length) recents[id] = [...p.recents]
    if (p.collapsedGroups) collapsed[id] = [...p.collapsedGroups] as SourceGroup[]
    // T22e: each pipeline board's zoom and view.
    for (const [pid, v] of Object.entries(p.pipelineViews ?? {})) boards[pipelineKey(id, pid)] = { ...v }
  }
  const w = useWork.getState()
  useWork.setState({ pane: { ...w.pane, ...pane }, currentTerminal: { ...w.currentTerminal, ...terminal }, currentSession: { ...w.currentSession, ...session } })
  useResume.setState({ sidebarTab: tabs })
  const f = useFiles.getState()
  useFiles.setState({ expanded: { ...f.expanded, ...expanded }, recents: { ...f.recents, ...recents } })
  useKnowledge.setState({ collapsed: { ...useKnowledge.getState().collapsed, ...collapsed } })
  usePipelines.setState({ boards: { ...usePipelines.getState().boards, ...boards } })
  // T22d: the Cortex chat's conversation, and Settings as it was (a section this build does not know
  // opens the first).
  savedCortex = cortexChatOf(boot.state?.cortexChat)
  sentCortex = JSON.stringify(savedCortex)
  setRestoredChat(CORTEX_PLACE, savedCortex.chatID)
  const sp = settingsPaneOf(boot.state?.settingsPane)
  // Compared normalized: launching writes nothing (a section this build does not know stays on disk
  // until Settings changes).
  sentSettings = JSON.stringify(sp)
  useApp.setState({ settingsOpen: sp.open, settingsSection: sp.section ?? SETTINGS_FIRST })
  const sel = useApp.getState().selection
  botToCheck = sel.kind === 'bot' ? sel.id : null
  startSync(api)
  restoreSelection(api)
}

onBoot(seed)

/* ---------- Restoring a place, the first time you open it ---------- */

function restoreSelection(api: IpcClient) {
  const sel = useApp.getState().selection
  if (sel.kind === 'project') void restorePlace(api, sel.id, true)
  else if (sel.kind === 'bot') void restorePlace(api, placeId(sel.id), false)
}

/** Checks the place's saved references and opens what holds. Once per launch. */
export async function restorePlace(api: IpcClient, place: string, project: boolean) {
  if (restored.has(place)) return
  restored.add(place)
  const p = saved[place] ?? {}
  // The stores may not have the api yet (Shell's effects run after the first paint).
  useFiles.getState().setApi(api)
  if (!useChats.getState().api) useChats.getState().setApi(api)
  useWork.getState().setApi(api)
  const jobs: Promise<unknown>[] = []
  // File in the pane and next to the chat: opened only if they still exist.
  const openIfThere = async (path: string | undefined, beside: boolean) => {
    if (!path) return
    let exists = false
    try {
      exists = (await api.fileStatus(place, path)).exists
    } catch {
      exists = false
    }
    const files = useFiles.getState()
    const map = beside ? files.side : files.open
    if (map[place] !== undefined) return // you chose meanwhile
    if (exists) files.openFile(place, path, beside)
    else {
      useFiles.setState(beside ? { side: { ...files.side, [place]: null } } : { open: { ...files.open, [place]: null } })
      note(place, missingFileNotice(path))
    }
  }
  // T16a: the tabs (order, pinned, active); those whose file is gone are dropped silently. Without
  // `tabs` (an older build wrote the state) `file` opens as a single tab. T19a: the split layout, if
  // there is one and an older build did not change the tabs since.
  const openTabs = async () => {
    const layout = p.knowledgeLayout
    if (layout && layoutMatchesTabs(layout, p.tabs)) {
      const there = await existingTabs(api, place, layout)
      useFiles.getState().restoreLayout(place, layout, (t) => there.has(tabKey(t)))
      return
    }
    const saved = p.tabs
    if (!saved || saved.items.length === 0) return openIfThere(p.file, false)
    const paths = [...new Set(saved.items.map((t) => t.path))]
    const there = new Set<string>()
    await Promise.all(
      paths.map(async (path) => {
        try {
          if ((await api.fileStatus(place, path)).exists) there.add(path)
        } catch {
          // Unreadable: as if gone.
        }
      }),
    )
    // Tabs opened meanwhile are merged, not lost (see `restoreTabs`).
    useFiles.getState().restoreTabs(place, saved, (path) => there.has(path))
  }
  jobs.push(openTabs(), openIfThere(p.sideFile, true))
  // T22d: the Agents pane's page, once its references hold.
  if (p.agentsPage) jobs.push(restoreAgentsPage(api, place, project, p.agentsPage))
  // The open Session: merged or discarded → Chat tab (the Session stays in the list with its status).
  if (project && seedPane(p) === 'session' && p.sessionID) {
    jobs.push(
      (async () => {
        await useWork.getState().loadSessions(place)
        const w = useWork.getState()
        if (w.pane[place] !== 'session' || w.currentSession[place] !== p.sessionID) return
        const v = w.sessions[place]?.sessions.find((s) => s.session.id === p.sessionID)
        if (v && v.session.status !== 'completed') w.openSession(place, v.session.id)
        else useWork.setState({ pane: { ...w.pane, [place]: 'chat' }, currentSession: { ...w.currentSession, [place]: null } })
      })(),
    )
  }
  // «Reopen terminals that were alive»: Rust says which (empty if off), the view starts them.
  if (project) {
    jobs.push(
      (async () => {
        let ids: string[] = []
        try {
          ids = await api.takeLiveTerminals(place)
        } catch {
          ids = []
        }
        if (ids.length === 0) return
        const m = await import('../terminal/TerminalPane')
        await m.reopenInBackground(place, ids)
      })(),
    )
  }
  await Promise.all(jobs)
  // T22d: reopening the tabs touched quick open's recents; they come back in the saved order (what
  // was opened meanwhile, after them).
  if (p.recents?.length) {
    const first = p.recents
    const now = useFiles.getState().recents[place] ?? []
    const back = [...first, ...now.filter((x) => !first.includes(x))].slice(0, RECENTS)
    if (JSON.stringify(back) !== JSON.stringify(now)) useFiles.setState({ recents: { ...useFiles.getState().recents, [place]: back } })
  }
}

/** T22d: the saved Agents page, checked first. A pipeline or run that is gone opens the pipeline list
 *  (the map), with the quiet line; a node that is gone, the run without it; an agent whose file is gone,
 *  the map. A bot has no pipelines: its pipeline page opens the map. Nothing here starts a process. */
async function restoreAgentsPage(api: IpcClient, place: string, project: boolean, page: SavedAgentsPage) {
  useAgentic.getState().setApi(api)
  usePipelines.getState().setApi(api)
  let next: AgenticPage = { type: 'map' }
  let line: string | null = null
  if (page.type === 'agent' && page.path) {
    try {
      await api.readAgent(place, page.path)
      next = { type: 'agent', path: page.path }
    } catch {
      line = T.agentGone(page.path)
    }
  } else if (page.type === 'market') {
    next = { type: 'market', ...(page.market ? { market: page.market } : {}), ...(page.plugin ? { plugin: page.plugin } : {}) }
  } else if (page.type === 'pipeline' && page.id && project) {
    const list = await usePipelines.getState().loadList(place)
    if (!list.some((x) => x.id === page.id)) line = T.pipelineGone(page.id)
    else if (!page.run) next = { type: 'pipeline', id: page.id }
    else {
      const [run, view] = await Promise.all([usePipelines.getState().loadRun(place, page.id, page.run), usePipelines.getState().load(place, page.id)])
      if (!run) line = T.runGone(page.run)
      else {
        const node = page.node && view?.pipeline?.nodes.some((n) => n.id === page.node) ? page.node : undefined
        next = { type: 'pipeline', id: page.id, run: page.run, ...(node ? { node } : {}) }
      }
    }
  }
  // You went somewhere in the Agents pane meanwhile: that wins.
  if (useAgentic.getState().page[place] !== undefined) return
  useAgentic.getState().go(place, next)
  if (line) note(place, line)
}

/* ---------- T19a: the layout's tabs that still exist ---------- */

const tabKey = (t: Pick<SavedLayoutTab, 'kind' | 'ref'>) => `${t.kind}\u0000${t.ref}`

/** The layout was written with these `tabs` (its first pane's notes): an older build did not touch them. */
export function layoutMatchesTabs(layout: SavedLayout, tabs: PlaceState['tabs']): boolean {
  const first = typeof layout.split === 'number' ? layout.split : leftmost(layout.split)
  const pane = layout.panes[first]
  const notes = (pane?.tabs ?? []).filter((t) => t.kind === 'note' || t.kind === 'file').map((t) => t.ref)
  const saved = (tabs?.items ?? []).map((t) => t.path)
  return notes.length === saved.length && notes.every((p, i) => p === saved[i])
}
function leftmost(n: SavedLayout['split']): number {
  return typeof n === 'number' ? n : leftmost(n.a)
}

/** The T16a `tabs` of a layout: the notes of its first pane (the active one by position among them). */
export function firstNotes(l: SavedLayout): NonNullable<PlaceState['tabs']> | null {
  const pane = l.panes[leftmost(l.split)]
  if (!pane) return null
  const items: { path: string; pinned: boolean }[] = []
  let active = 0
  pane.tabs.forEach((t, i) => {
    const note = t.kind === 'note' || t.kind === 'file'
    if (i === pane.active) active = note ? items.length : Math.max(0, items.length - 1)
    if (note) items.push({ path: t.ref, pinned: t.pinned })
  })
  return items.length ? { items, active } : null
}

/** Which tabs of the layout still hold: notes and files on disk, items in the area's lists, snapshots
 *  in their folder. A check that fails counts as «gone» (dropped silently). */
async function existingTabs(api: IpcClient, place: string, layout: SavedLayout): Promise<Set<string>> {
  const all = layout.panes.flatMap((p) => p.tabs)
  const out = new Set<string>()
  const ok = (t: SavedLayoutTab) => out.add(tabKey(t))
  const kinds = new Set(all.map((t) => t.kind))
  const sources = kinds.has('memory') || kinds.has('chat') || kinds.has('session') ? api.knowledgeSources(place).catch(() => null) : Promise.resolve(null)
  const registry = kinds.has('mcp') && !place.startsWith('bot:') ? api.mcpRegistry(place).catch(() => null) : Promise.resolve(null)
  const { mcpRef } = kinds.has('mcp') ? await import('../mcp/entry') : { mcpRef: null }
  await Promise.all(
    all.map(async (t) => {
      try {
        if (t.kind === 'note' || t.kind === 'file') {
          if ((await api.fileStatus(place, t.ref)).exists) ok(t)
        } else if (t.kind === 'memory' || t.kind === 'chat' || t.kind === 'session') {
          const s = await sources
          if (s && [...s.history, ...s.memories.flatMap((m) => m.items)].some((i) => i.ref === t.ref)) ok(t)
        } else if (t.kind === 'mcp') {
          const r = await registry
          if (r && mcpRef && r.entries.some((e) => mcpRef(e) === t.ref)) ok(t)
        } else if (t.kind === 'mcpResult' || t.kind === 'askAnswer') {
          const id = t.ref.startsWith('snapshot:') ? t.ref.slice('snapshot:'.length) : ''
          if (id && (await api.knowledgeSnapshotRead(place, id))) ok(t)
        } else if (t.kind === 'attachment') {
          // T22f: a chat attachment open read-only comes back if its copy is still there.
          const path = t.ref.startsWith('attachment:') ? t.ref.slice('attachment:'.length) : ''
          if (path && (await api.attachmentsExist([path]))[0]) ok(t)
        } else if (t.kind === 'ask') ok(t)
      } catch {
        // Unreadable: as if gone.
      }
    }),
  )
  return out
}

/* ---------- Towards Rust: what changes ---------- */

/** A place's state now: the saved one, with what the stores know about that place on top (a key
 *  that is present counts even if `null`: «nothing»). A place never opened stays as it was. */
export function placeStateNow(place: string): PlaceState {
  const out: PlaceState = { ...(saved[place] ?? {}) }
  const w = useWork.getState()
  const f = useFiles.getState()
  const c = useChats.getState()
  const r = useResume.getState()
  const over = (key: keyof PlaceState, map: Record<string, string | null | undefined>) => {
    if (!(place in map)) return
    const v = map[place]
    if (v) (out as Record<string, unknown>)[key] = v
    else delete out[key]
  }
  over('pane', w.pane)
  over('sidebarTab', r.sidebarTab)
  over('chatID', c.current)
  over('terminalID', w.currentTerminal)
  over('sessionID', w.currentSession)
  over('file', f.open)
  over('sideFile', f.side)
  // T19a: the layout (every pane, typed tabs); `tabs` is its first pane's notes, for older builds.
  const layout = place in f.layouts ? toSavedLayout(f.layouts[place]) : undefined
  if (layout) out.knowledgeLayout = layout
  else if (layout === null) delete out.knowledgeLayout
  if (place in f.tabs || layout !== undefined) {
    const t = layout !== undefined ? (layout && firstNotes(layout)) : toSaved(f.tabs[place])
    if (t) {
      out.tabs = t
      // `file` stays the active tab's note (older builds restore at least that one).
      const active = t.items[t.active]?.path
      if (!out.file && active) out.file = active
    } else delete out.tabs
  }
  // T22d: the Agents page, the tree's folders, the folded groups, quick open's recents.
  const ag = useAgentic.getState().page
  if (place in ag) {
    const pg = savedPage(ag[place])
    if (pg) out.agentsPage = pg
    else delete out.agentsPage
  }
  if (place in f.expanded) out.treeExpanded = [...f.expanded[place]].sort()
  const k = useKnowledge.getState().collapsed
  if (place in k) out.collapsedGroups = [...k[place]]
  if (place in f.recents) {
    if (f.recents[place].length) out.recents = [...f.recents[place]]
    else delete out.recents
  }
  // T22e: the pipeline boards of this place (zoom in percent, the view).
  const views = boardsOf(place)
  if (views) out.pipelineViews = views
  // A local id (chat not saved yet) is not remembered.
  if (out.chatID?.startsWith('local-')) delete out.chatID
  return out
}

/** T22e: the boards of a place, by pipeline id (`undefined` if none was touched). */
function boardsOf(place: string): Record<string, PipelineViewPrefs> | undefined {
  const prefix = `${place}|`
  const out: Record<string, PipelineViewPrefs> = {}
  for (const [k, v] of Object.entries(usePipelines.getState().boards)) {
    if (!k.startsWith(prefix)) continue
    const prefs: PipelineViewPrefs = {}
    if (v.zoom !== undefined) prefs.zoom = Math.round(Math.min(400, Math.max(25, v.zoom)))
    if (v.mode) prefs.mode = v.mode
    if (prefs.zoom !== undefined || prefs.mode) out[k.slice(prefix.length)] = prefs
  }
  return Object.keys(out).length ? out : undefined
}

/** T22d: the Cortex chat now: the last place or not, and its conversation (the saved one until opened). */
export function cortexChatNow(): CortexChatState {
  const open = useApp.getState().selection.kind === 'cortex'
  const cur = useChats.getState().current
  const id = CORTEX_PLACE in cur ? cur[CORTEX_PLACE] : savedCortex.chatID
  return cortexChatOf({ open, ...(id && !id.startsWith('local-') ? { chatID: id } : {}) })
}

/** T22d: Settings now. */
export function settingsPaneNow(): SettingsPaneState {
  const a = useApp.getState()
  return { open: a.settingsOpen, section: a.settingsSection }
}

function startSync(api: IpcClient) {
  let scheduled = false
  let refs: unknown[] = []
  // T21c: a pane the user picks also sets the saved sidebar tab (only on a change: launching writes nothing).
  let panes = useWork.getState().pane
  offs.push(
    useWork.subscribe((w) => {
      if (w.pane === panes) return
      const before = panes
      panes = w.pane
      const tabs = useResume.getState().sidebarTab
      let next: Record<string, SidebarTab> | null = null
      for (const [place, pane] of Object.entries(w.pane)) {
        if (before[place] === pane) continue
        const tab = sidebarTabFor(pane)
        if (tab && tabs[place] !== tab) (next ??= { ...tabs })[place] = tab
      }
      if (next) useResume.setState({ sidebarTab: next })
    }),
  )
  const flush = () => {
    scheduled = false
    const places: Record<string, PlaceState> = {}
    const keys = new Set<string>([
      ...Object.keys(useWork.getState().pane),
      ...Object.keys(useWork.getState().currentTerminal),
      ...Object.keys(useWork.getState().currentSession),
      ...Object.keys(useChats.getState().current),
      ...Object.keys(useFiles.getState().open),
      ...Object.keys(useFiles.getState().tabs),
      ...Object.keys(useFiles.getState().layouts),
      ...Object.keys(useFiles.getState().side),
      ...Object.keys(useResume.getState().sidebarTab),
      ...Object.keys(useAgentic.getState().page),
      ...Object.keys(useFiles.getState().expanded),
      ...Object.keys(useFiles.getState().recents),
      ...Object.keys(useKnowledge.getState().collapsed),
      ...Object.keys(usePipelines.getState().boards).map((k) => k.split('|')[0]),
    ])
    for (const k of keys) {
      if (!isPlaceKey(k)) continue
      const now = placeStateNow(k)
      const json = JSON.stringify(now)
      if ((sent[k] ?? JSON.stringify({})) !== json) {
        places[k] = now
        sent[k] = json
      }
    }
    const loc = locationOf(useApp.getState().selection)
    const locJson = JSON.stringify(loc)
    const patch: { location?: StateLocation; places?: Record<string, PlaceState>; cortexChat?: CortexChatState; settingsPane?: SettingsPaneState } = {}
    if (loc && locJson !== sentLocation) {
      patch.location = loc
      sentLocation = locJson
    }
    if (Object.keys(places).length) patch.places = places
    const cortex = cortexChatNow()
    if (JSON.stringify(cortex) !== sentCortex) {
      patch.cortexChat = cortex
      sentCortex = JSON.stringify(cortex)
    }
    const settings = settingsPaneNow()
    if (JSON.stringify(settings) !== sentSettings) {
      patch.settingsPane = settings
      sentSettings = JSON.stringify(settings)
    }
    if (!patch.location && !patch.places && !patch.cortexChat && !patch.settingsPane) return
    pending = pending.then(() => api.updateState(patch).catch(() => undefined))
  }
  const check = () => {
    // Only if one of the lists that matter changed (a chat's streaming does not touch these).
    const w = useWork.getState()
    const f = useFiles.getState()
    const a = useApp.getState()
    const next = [
      a.selection,
      a.settingsOpen,
      a.settingsSection,
      w.pane,
      w.currentTerminal,
      w.currentSession,
      useChats.getState().current,
      f.open,
      f.tabs,
      f.layouts,
      f.side,
      f.expanded,
      f.recents,
      useResume.getState().sidebarTab,
      useAgentic.getState().page,
      useKnowledge.getState().collapsed,
      usePipelines.getState().boards,
    ]
    if (next.length === refs.length && next.every((v, i) => v === refs[i])) return
    refs = next
    if (scheduled) return
    scheduled = true
    queueMicrotask(flush)
  }
  check()
  offs.push(
    useApp.subscribe(check),
    useWork.subscribe(check),
    useChats.subscribe(check),
    useFiles.subscribe(check),
    useResume.subscribe(check),
    useAgentic.subscribe(check),
    useKnowledge.subscribe(check),
    usePipelines.subscribe(check),
  )
  // Another place opened: its restore.
  let lastSel = useApp.getState().selection
  offs.push(
    useApp.subscribe((s) => {
      if (s.selection === lastSel) return
      lastSel = s.selection
      botToCheck = null
      restoreSelection(api)
    }),
  )
  // Last time's bot is gone: the first project, then nothing.
  offs.push(
    useBots.subscribe((s) => {
      if (!botToCheck || !s.load) return
      const id = botToCheck
      botToCheck = null
      const sel = useApp.getState().selection
      if (sel.kind === 'bot' && sel.id === id && !s.load.bots.some((b) => b.config.id === id)) {
        useApp.getState().select(fallbackSelection(useApp.getState().boot?.projects.projects ?? []))
      }
    }),
  )
}
