// T11: riparti da dove eri. All'avvio lo stato salvato (`BootInfo.state`) semina gli store: tab del
// riquadro e della barra 2, terminale, Sessione e la chat da riaprire, per ogni progetto e bot. Ogni
// riferimento si verifica la prima volta che apri quel luogo; se non regge si scende al livello
// sopra, senza finestre d'errore, con al massimo una riga discreta nel riquadro.
//
// Poi ogni cambio di posto, tab, chat, file, terminale o Sessione va a Rust (`update_state`), che
// accorpa le scritture. Niente polling. Nessun processo riparte da qui: i terminali vivi alla
// chiusura li riapre (se l'interruttore è acceso) Rust decide quali, la vista li avvia.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { AppStateFile, BootInfo, PlaceState, StateLocation } from '../ipc/types'
import { BOT_PREFIX, placeId } from '../bots/model'
import { useBots } from './bots'
import { useChats } from './chats'
import { useFiles } from './files'
import { clearRestoredChats, setRestoredChat } from './restoreSeed'
import { fallbackSelection, onBoot, useApp, type Selection } from './store'
import { useWork, type Pane } from './work'

export type SidebarTab = 'chat' | 'files' | 'agents'
const SIDEBAR_TABS: SidebarTab[] = ['chat', 'files', 'agents']
const PANES: Pane[] = ['chat', 'terminal', 'files', 'agents', 'session', 'settings']

type ResumeState = {
  /** Il tab della barra 2, per luogo (id del progetto o `bot:<UUID>`). */
  sidebarTab: Record<string, SidebarTab>
  /** La riga discreta di una ricaduta («README.md non c'è più»), per luogo. */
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

/** La riga di un file che non c'è più. */
export const missingFileNotice = (path: string) => `“${path}” is no longer there`

/* ---------- Funzioni pure (testate) ---------- */

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i
/** Un luogo che Rust accetta: un progetto (UUID) o un bot (`bot:<UUID>`). */
export const isPlaceKey = (k: string) => UUID.test(k) || (k.startsWith(BOT_PREFIX) && UUID.test(k.slice(BOT_PREFIX.length)))

/** I luoghi dello stato con le chiavi della UI (`bot:<UUID>` per i bot), senza `liveTerminals`. */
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

export function locationOf(sel: Selection): StateLocation {
  return sel.kind === 'project' || sel.kind === 'bot' ? { kind: sel.kind, id: sel.id } : { kind: sel.kind }
}

/** Il tab del riquadro da cui ripartire: la Sessione solo se c'è la sua id. */
export function seedPane(p: PlaceState): Pane | null {
  const pane = PANES.find((x) => x === p.pane) ?? null
  if (pane === 'session' && !p.sessionID) return 'chat'
  return pane
}

/* ---------- Stato del modulo ---------- */

/** Lo stato letto all'avvio, per luogo: la base su cui si sovrappone ciò che cambia. */
let saved: Record<string, PlaceState> = {}
/** Luoghi già ripresi in questa apertura. */
const restored = new Set<string>()
/** Ultimo stato mandato a Rust, per luogo (JSON), e ultimo posto. */
let sent: Record<string, string> = {}
let sentLocation = ''
/** La selezione iniziale era un bot: si verifica quando arriva l'elenco. */
let botToCheck: string | null = null
let pending: Promise<void> = Promise.resolve()
let offs: (() => void)[] = []

/** Per i test: si riparte da zero. */
export function resetResume() {
  offs.forEach((f) => f())
  offs = []
  saved = {}
  restored.clear()
  sent = {}
  sentLocation = ''
  botToCheck = null
  pending = Promise.resolve()
  clearRestoredChats()
  useResume.setState({ sidebarTab: {}, notice: {} })
}

/** Aspetta che l'ultimo `update_state` sia arrivato a Rust (lo smoke, prima di uscire). */
export const flushStateSync = () => pending

const note = (place: string, text: string) => useResume.setState({ notice: { ...useResume.getState().notice, [place]: text } })

/* ---------- Semina all'avvio ---------- */

function seed(boot: BootInfo, api: IpcClient) {
  resetResume()
  saved = placesOf(boot.state)
  sent = Object.fromEntries(Object.entries(saved).map(([k, p]) => [k, JSON.stringify(p)]))
  sentLocation = boot.state?.location ? JSON.stringify(boot.state.location) : ''
  const pane: Record<string, Pane> = {}
  const terminal: Record<string, string | null> = {}
  const session: Record<string, string | null> = {}
  const tabs: Record<string, SidebarTab> = {}
  for (const [id, p] of Object.entries(saved)) {
    const pn = seedPane(p)
    if (pn) pane[id] = pn
    if (p.terminalID) terminal[id] = p.terminalID
    if (pn === 'session' && p.sessionID) session[id] = p.sessionID
    const tab = SIDEBAR_TABS.find((t) => t === p.sidebarTab)
    if (tab) tabs[id] = tab
    setRestoredChat(id, p.chatID)
  }
  const w = useWork.getState()
  useWork.setState({ pane: { ...w.pane, ...pane }, currentTerminal: { ...w.currentTerminal, ...terminal }, currentSession: { ...w.currentSession, ...session } })
  useResume.setState({ sidebarTab: tabs })
  const sel = useApp.getState().selection
  botToCheck = sel.kind === 'bot' ? sel.id : null
  startSync(api)
  restoreSelection(api)
}

onBoot(seed)

/* ---------- Ripresa di un luogo, la prima volta che lo apri ---------- */

function restoreSelection(api: IpcClient) {
  const sel = useApp.getState().selection
  if (sel.kind === 'project') void restorePlace(api, sel.id, true)
  else if (sel.kind === 'bot') void restorePlace(api, placeId(sel.id), false)
}

/** Verifica i riferimenti salvati del luogo e apre ciò che regge. Una volta per apertura. */
export async function restorePlace(api: IpcClient, place: string, project: boolean) {
  if (restored.has(place)) return
  restored.add(place)
  const p = saved[place] ?? {}
  // Gli store possono non avere ancora l'api (gli effetti di Shell girano dopo il primo disegno).
  useFiles.getState().setApi(api)
  if (!useChats.getState().api) useChats.getState().setApi(api)
  useWork.getState().setApi(api)
  const jobs: Promise<unknown>[] = []
  // File nel riquadro e accanto alla chat: si aprono solo se esistono ancora.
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
    if (map[place] !== undefined) return // nel frattempo hai scelto tu
    if (exists) files.openFile(place, path, beside)
    else {
      useFiles.setState(beside ? { side: { ...files.side, [place]: null } } : { open: { ...files.open, [place]: null } })
      note(place, missingFileNotice(path))
    }
  }
  jobs.push(openIfThere(p.file, false), openIfThere(p.sideFile, true))
  // La Sessione aperta: unita o scartata → tab Chat (la Sessione resta nell'elenco col suo stato).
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
  // «Riapri i terminali che erano vivi»: Rust dice quali (vuoto se spento), la vista li avvia.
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
}

/* ---------- Verso Rust: ciò che cambia ---------- */

/** Lo stato di un luogo adesso: quello salvato, con sopra ciò che gli store sanno di quel luogo
 *  (una chiave presente vale anche se `null`: «niente»). Un luogo mai aperto resta com'era. */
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
  // Un id locale (chat non ancora salvata) non si ricorda.
  if (out.chatID?.startsWith('local-')) delete out.chatID
  return out
}

function startSync(api: IpcClient) {
  let scheduled = false
  let refs: unknown[] = []
  const flush = () => {
    scheduled = false
    const places: Record<string, PlaceState> = {}
    const keys = new Set<string>([
      ...Object.keys(useWork.getState().pane),
      ...Object.keys(useWork.getState().currentTerminal),
      ...Object.keys(useWork.getState().currentSession),
      ...Object.keys(useChats.getState().current),
      ...Object.keys(useFiles.getState().open),
      ...Object.keys(useFiles.getState().side),
      ...Object.keys(useResume.getState().sidebarTab),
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
    const patch: { location?: StateLocation; places?: Record<string, PlaceState> } = {}
    if (locJson !== sentLocation) {
      patch.location = loc
      sentLocation = locJson
    }
    if (Object.keys(places).length) patch.places = places
    if (!patch.location && !patch.places) return
    pending = pending.then(() => api.updateState(patch).catch(() => undefined))
  }
  const check = () => {
    // Solo se è cambiato uno degli elenchi che contano (lo streaming di una chat non tocca questi).
    const w = useWork.getState()
    const f = useFiles.getState()
    const next = [useApp.getState().selection, w.pane, w.currentTerminal, w.currentSession, useChats.getState().current, f.open, f.side, useResume.getState().sidebarTab]
    if (next.length === refs.length && next.every((v, i) => v === refs[i])) return
    refs = next
    if (scheduled) return
    scheduled = true
    queueMicrotask(flush)
  }
  check()
  offs.push(useApp.subscribe(check), useWork.subscribe(check), useChats.subscribe(check), useFiles.subscribe(check), useResume.subscribe(check))
  // Un altro luogo aperto: la sua ripresa.
  let lastSel = useApp.getState().selection
  offs.push(
    useApp.subscribe((s) => {
      if (s.selection === lastSel) return
      lastSel = s.selection
      botToCheck = null
      restoreSelection(api)
    }),
  )
  // Il bot dell'ultima volta non c'è più: il primo progetto, poi niente.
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
