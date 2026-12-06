// Mappa del sistema agentico (T6): la scansione vive in Rust; qui la copia per la UI, la pagina
// aperta per luogo (mappa, dettaglio di un agente, Marketplace), le bozze degli agenti modificati a
// mano e le prove MCP chieste dall'utente. Si rilegge a ogni `agentic-changed`.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { AgentDetail, AgenticMap, CortexError, MarketplacesView, McpProbe, PluginAction } from '../ipc/types'

export type AgenticPage =
  | { type: 'map' }
  | { type: 'agent'; path: string }
  | { type: 'market'; market?: string; plugin?: string }
  /** Una pipeline (T7): la lavagna, il giro scelto (`run`) e il nodo aperto. */
  | { type: 'pipeline'; id: string; run?: string; node?: string }
  /** «Leggi con l'AI» (T7). */
  | { type: 'read' }

const MAP: AgenticPage = { type: 'map' }
const msg = (e: unknown) => (e as CortexError)?.message ?? String(e)
export const detailKey = (placeId: string, path: string) => `${placeId}|${path}`

export type AgenticState = {
  api: IpcClient | null
  maps: Record<string, AgenticMap>
  loading: Record<string, boolean>
  errors: Record<string, string | null>
  page: Record<string, AgenticPage>
  /** Ultima lettura dal disco, per `placeId|path`. */
  details: Record<string, AgentDetail>
  detailErrors: Record<string, string | null>
  /** Testo modificato e non salvato. */
  drafts: Record<string, string>
  /** L'impronta su cui si basa la bozza: se il disco cambia, banner. */
  base: Record<string, string>
  /** Il salvataggio ha trovato il file cambiato: niente scritto. */
  conflicts: Record<string, boolean>
  saving: Record<string, boolean>
  notices: Record<string, string | null>
  markets: Record<string, MarketplacesView>
  marketErrors: Record<string, string | null>
  busyPlugin: Record<string, PluginAction | null>
  probes: Record<string, McpProbe | 'running' | { error: string }>

  setApi(api: IpcClient): void
  load(placeId: string): Promise<AgenticMap | null>
  go(placeId: string, page: AgenticPage): void
  pageOf(placeId: string): AgenticPage
  loadDetail(placeId: string, path: string): Promise<void>
  setDraft(placeId: string, path: string, text: string | null): void
  /** Salva la bozza. `overwrite`: «Mantieni la mia» (sull'impronta attuale del disco, dopo conferma). */
  saveAgent(placeId: string, path: string, overwrite?: boolean): Promise<boolean>
  /** Ricarica dal disco, buttando la bozza. */
  reloadAgent(placeId: string, path: string): Promise<void>
  loadMarkets(placeId: string): Promise<void>
  pluginAction(placeId: string, pluginId: string, action: PluginAction): Promise<boolean>
  probe(placeId: string, serverId: string): Promise<void>
  onChanged(placeId: string): void
}

export const useAgentic = create<AgenticState>()((set, get) => {
  const seq: Record<string, number> = {}
  const patch = (k: keyof AgenticState, key: string, v: unknown) =>
    set({ [k]: { ...(get()[k] as Record<string, unknown>), [key]: v } } as Partial<AgenticState>)

  return {
    api: null,
    maps: {},
    loading: {},
    errors: {},
    page: {},
    details: {},
    detailErrors: {},
    drafts: {},
    base: {},
    conflicts: {},
    saving: {},
    notices: {},
    markets: {},
    marketErrors: {},
    busyPlugin: {},
    probes: {},

    setApi(api) {
      if (get().api !== api) set({ api })
    },

    async load(placeId) {
      const api = get().api
      if (!api) return null
      const n = (seq[placeId] = (seq[placeId] ?? 0) + 1)
      patch('loading', placeId, true)
      try {
        const map = await api.scanAgentic(placeId)
        if (n !== seq[placeId]) return map
        set({ maps: { ...get().maps, [placeId]: map }, errors: { ...get().errors, [placeId]: null } })
        return map
      } catch (e) {
        if (n === seq[placeId]) patch('errors', placeId, msg(e))
        return null
      } finally {
        if (n === seq[placeId]) patch('loading', placeId, false)
      }
    },

    go(placeId, page) {
      patch('page', placeId, page)
      if (page.type === 'agent') void get().loadDetail(placeId, page.path)
      if (page.type === 'market') void get().loadMarkets(placeId)
    },

    pageOf(placeId) {
      return get().page[placeId] ?? MAP
    },

    async loadDetail(placeId, path) {
      const api = get().api
      if (!api) return
      const key = detailKey(placeId, path)
      try {
        const d = await api.readAgent(placeId, path)
        const hasDraft = get().drafts[key] !== undefined
        set({
          details: { ...get().details, [key]: d },
          detailErrors: { ...get().detailErrors, [key]: null },
          // Senza bozza la base segue il disco; con la bozza resta quella da cui è partita.
          ...(hasDraft ? {} : { base: { ...get().base, [key]: d.hash } }),
        })
      } catch (e) {
        patch('detailErrors', key, msg(e))
      }
    },

    setDraft(placeId, path, text) {
      const key = detailKey(placeId, path)
      const drafts = { ...get().drafts }
      if (text === null) delete drafts[key]
      else drafts[key] = text
      set({ drafts })
    },

    async saveAgent(placeId, path, overwrite = false) {
      const api = get().api
      const key = detailKey(placeId, path)
      const text = get().drafts[key]
      const disk = get().details[key]
      if (!api || text === undefined || !disk) return false
      const expected = overwrite ? disk.hash : (get().base[key] ?? disk.hash)
      patch('saving', key, true)
      try {
        const out = await api.writeAgent(placeId, path, text, expected)
        if (out.status === 'conflict' || out.status === 'missing') {
          patch('conflicts', key, true)
          patch('notices', key, out.status === 'missing' ? 'Il file non c’è più su disco: niente scritto.' : null)
          // Il disco com'è adesso, per il banner (la bozza resta).
          await get().loadDetail(placeId, path)
          return false
        }
        get().setDraft(placeId, path, null)
        patch('conflicts', key, false)
        patch('notices', key, out.status === 'unchanged' ? 'Nessuna modifica da salvare.' : 'Salvato.')
        await get().loadDetail(placeId, path)
        set({ base: { ...get().base, [key]: get().details[key]?.hash ?? out.hash ?? '' } })
        return true
      } catch (e) {
        patch('notices', key, msg(e))
        return false
      } finally {
        patch('saving', key, false)
      }
    },

    async reloadAgent(placeId, path) {
      const key = detailKey(placeId, path)
      get().setDraft(placeId, path, null)
      patch('conflicts', key, false)
      patch('notices', key, null)
      await get().loadDetail(placeId, path)
      const d = get().details[key]
      if (d) set({ base: { ...get().base, [key]: d.hash } })
    },

    async loadMarkets(placeId) {
      const api = get().api
      if (!api) return
      try {
        const v = await api.listMarketplaces(placeId)
        set({ markets: { ...get().markets, [placeId]: v }, marketErrors: { ...get().marketErrors, [placeId]: null } })
      } catch (e) {
        patch('marketErrors', placeId, msg(e))
      }
    },

    async pluginAction(placeId, pluginId, action) {
      const api = get().api
      if (!api) return false
      const hash = get().markets[placeId]?.settingsHash ?? null
      patch('busyPlugin', pluginId, action)
      try {
        const r = await api.pluginAction(placeId, pluginId, action, hash)
        patch('marketErrors', placeId, r.status === 'conflict' ? r.message : null)
        patch('notices', placeId, r.status === 'done' ? r.message : null)
        await Promise.all([get().loadMarkets(placeId), get().load(placeId)])
        return r.status === 'done'
      } catch (e) {
        patch('marketErrors', placeId, msg(e))
        return false
      } finally {
        patch('busyPlugin', pluginId, null)
      }
    },

    async probe(placeId, serverId) {
      const api = get().api
      if (!api) return
      const key = detailKey(placeId, serverId)
      patch('probes', key, 'running')
      try {
        patch('probes', key, await api.probeMcp(placeId, serverId))
      } catch (e) {
        patch('probes', key, { error: msg(e) })
      }
    },

    onChanged(placeId) {
      const id = Object.keys(get().maps).find((k) => k.toUpperCase() === placeId.toUpperCase())
      if (!id) return
      void get().load(id)
      const page = get().page[id]
      if (page?.type === 'agent') void get().loadDetail(id, page.path)
      if (page?.type === 'market') void get().loadMarkets(id)
    },
  }
})
