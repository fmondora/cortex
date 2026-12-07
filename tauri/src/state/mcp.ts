// T18b: the MCP registry as the UI sees it. Rust owns the file (`mcp-registry.json`) and the secrets
// (Keychain); here the views per area, the connection tests the user asked for, the agents' scopes
// and the call log pages. A secret's value never comes back from Rust.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { CortexError, McpCall, McpCallFilter, McpEntry, McpEntryInput, McpPolicy, McpProbe, McpRegistryView, McpScopeView } from '../ipc/types'

const msg = (e: unknown) => (e as CortexError)?.message ?? String(e)
export const callsKey = (f: McpCallFilter) => JSON.stringify([f.entryId ?? '', f.agentKind ?? '', f.agentId ?? '', f.area ?? ''])

export type McpTest = McpProbe | 'running' | { error: string }

export type McpState = {
  api: IpcClient | null
  registries: Record<string, McpRegistryView>
  errors: Record<string, string | null>
  /** By entry id (added entries; repo stdio entries go through the agentic probe). */
  tests: Record<string, McpTest>
  scopes: Record<string, McpScopeView>
  scopeErrors: Record<string, string | null>
  calls: Record<string, McpCall[]>
  policy: McpPolicy | null
  setApi(api: IpcClient): void
  load(projectId: string): Promise<void>
  /** Saves and reloads the areas touched; throws on refusal (the sheet shows it). */
  save(input: McpEntryInput, touched: string[]): Promise<McpEntry>
  remove(entry: McpEntry): Promise<void>
  attach(entry: McpEntry, projectId: string, attached: boolean): Promise<void>
  test(projectId: string, id: string): Promise<void>
  loadScope(agentKey: string): Promise<void>
  setGrant(agentKey: string, entryId: string, enabled: boolean, readOnly: boolean): Promise<void>
  setOwn(agentKey: string, entryId: string, enabled: boolean): Promise<void>
  loadPolicy(): Promise<void>
  setPolicy(policy: McpPolicy): Promise<void>
  loadCalls(filter: McpCallFilter, limit?: number): Promise<void>
}

export const initialMcp = { api: null, registries: {}, errors: {}, tests: {}, scopes: {}, scopeErrors: {}, calls: {}, policy: null }

export const useMcp = create<McpState>((set, get) => {
  const patch = <K extends 'registries' | 'errors' | 'tests' | 'scopes' | 'scopeErrors' | 'calls'>(k: K, key: string, v: McpState[K][string]) =>
    set((s) => ({ [k]: { ...s[k], [key]: v } }) as Partial<McpState>)
  const dropTest = (id: string) =>
    set((s) => {
      const tests = { ...s.tests }
      delete tests[id]
      return { tests }
    })
  const reloadScopes = async () => {
    for (const key of Object.keys(get().scopes)) await get().loadScope(key)
  }
  return {
    ...initialMcp,
    setApi(api) {
      if (get().api !== api) set({ api })
    },
    async load(projectId) {
      const api = get().api
      if (!api) return
      try {
        const v = await api.mcpRegistry(projectId)
        patch('registries', projectId, v)
        patch('errors', projectId, null)
        if (!get().policy) set({ policy: v.policy })
      } catch (e) {
        patch('errors', projectId, msg(e))
      }
    },
    async save(input, touched) {
      const api = get().api
      if (!api) throw new Error('Not ready')
      const entry = await api.mcpSaveEntry(input)
      // Rust drops the last test when the launch changes: so does the view.
      if (!entry.testedAt) dropTest(entry.id)
      for (const p of new Set([...touched, ...entry.areas])) await get().load(p)
      await reloadScopes()
      return entry
    },
    async remove(entry) {
      const api = get().api
      if (!api) return
      await api.mcpRemoveEntry(entry.id)
      dropTest(entry.id)
      for (const p of entry.areas) await get().load(p)
      await reloadScopes()
    },
    async attach(entry, projectId, attached) {
      const api = get().api
      if (!api) return
      await api.mcpAttach(entry.id, projectId, attached)
      for (const p of new Set([projectId, ...entry.areas])) await get().load(p)
      await reloadScopes()
    },
    async test(projectId, id) {
      const api = get().api
      if (!api || get().tests[id] === 'running') return
      patch('tests', id, 'running')
      try {
        patch('tests', id, await api.mcpTest(projectId, id))
        await get().load(projectId)
      } catch (e) {
        patch('tests', id, { error: msg(e) })
      }
    },
    async loadScope(agentKey) {
      const api = get().api
      if (!api) return
      try {
        patch('scopes', agentKey, await api.mcpScope(agentKey))
        patch('scopeErrors', agentKey, null)
      } catch (e) {
        patch('scopeErrors', agentKey, msg(e))
      }
    },
    async setGrant(agentKey, entryId, enabled, readOnly) {
      const api = get().api
      if (!api) return
      try {
        patch('scopes', agentKey, await api.mcpSetGrant(agentKey, entryId, enabled, readOnly))
        patch('scopeErrors', agentKey, null)
      } catch (e) {
        patch('scopeErrors', agentKey, msg(e))
      }
    },
    async setOwn(agentKey, entryId, enabled) {
      const api = get().api
      if (!api) return
      try {
        patch('scopes', agentKey, await api.mcpSetOwn(agentKey, entryId, enabled))
        patch('scopeErrors', agentKey, null)
      } catch (e) {
        patch('scopeErrors', agentKey, msg(e))
      }
    },
    async loadPolicy() {
      const api = get().api
      if (!api) return
      try {
        set({ policy: await api.mcpPolicy() })
      } catch {
        /* the Settings section shows the defaults */
      }
    },
    async setPolicy(policy) {
      const api = get().api
      if (!api) return
      set({ policy: await api.mcpSetPolicy(policy) })
    },
    async loadCalls(filter, limit = 100) {
      const api = get().api
      if (!api) return
      try {
        patch('calls', callsKey(filter), await api.mcpCalls(filter, limit))
      } catch {
        patch('calls', callsKey(filter), [])
      }
    },
  }
})
