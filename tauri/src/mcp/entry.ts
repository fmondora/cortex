// T18b: a registry entry in the Knowledge lists and views: its tab ref, the agentic server behind a
// repo or plugin entry, and its connection state.

import type { McpEntry } from '../ipc/types'
import type { TabItem } from '../files/tabs'
import { detailKey, useAgentic } from '../state/agentic'
import { useMcp } from '../state/mcp'
import { P } from '../ui/labels'

/** The tab ref of a registry entry. A repo or plugin server keeps its T18a ref (`mcp:<file>#<name>`),
 *  so tabs saved before T18b still open; an added one uses its id. */
export const mcpRef = (e: McpEntry) => `mcp:${e.source === 'added' ? e.id : e.id.replace(/^(repo|plugin):[^:]+:/, '')}`
export const mcpItem = (e: McpEntry): TabItem => ({ kind: 'mcp', ref: mcpRef(e), title: e.name })
/** The agentic server id behind a repo or plugin entry (`''` for an added one). */
export const derivedServer = (e: McpEntry) => (e.source === 'added' ? '' : e.id.replace(/^(repo|plugin):[^:]+:/, ''))

/** «testing…», «connected», «error», «tested» (an earlier test, from the registry) or «not probed». */
export function useMcpState(place: string, e: McpEntry | undefined) {
  const probe = useAgentic((s) => (e && e.source !== 'added' ? s.probes[detailKey(place, derivedServer(e))] : undefined))
  const test = useMcp((s) => (e ? s.tests[e.id] : undefined))
  const pr = probe ?? test
  const result = pr && pr !== 'running' && !('error' in pr) ? pr : null
  const state = pr === 'running' ? 'testing…' : result ? (result.ok ? 'connected' : 'error') : pr ? 'error' : e?.testedAt ? 'tested' : P.notProbed
  return { pr, result, state }
}
