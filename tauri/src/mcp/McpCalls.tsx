// T18b: the MCP call log for an entry or an agent: when, who, which tool, ok or error, how long.
// Never arguments or results: Rust does not store them.

import { useEffect } from 'react'
import { RefreshCw } from 'lucide-react'
import type { McpCallFilter } from '../ipc/types'
import { useApp } from '../state/store'
import { callsKey, useMcp } from '../state/mcp'
import { L, P } from '../ui/labels'

const when = (iso: string) => new Date(iso).toLocaleString('en-GB', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })

export function McpCalls({ filter, showAgent = true }: { filter: McpCallFilter; showAgent?: boolean }) {
  const api = useApp((s) => s.api)
  const key = callsKey(filter)
  const calls = useMcp((s) => s.calls[key])
  useEffect(() => {
    if (!api) return
    useMcp.getState().setApi(api)
    void useMcp.getState().loadCalls(filter)
    // `key` stands for the filter.
  }, [api, key])
  return (
    <section aria-label={L.mcpCalls} data-testid="mcp-calls" className="text-[12.5px]">
      <div className="flex items-center gap-2">
        <h3 className="flex-1 text-[12.5px] font-medium text-muted">{L.mcpCalls}</h3>
        <button type="button" aria-label={L.refresh} title={L.refresh} onClick={() => void useMcp.getState().loadCalls(filter)} className="rounded p-0.5 text-muted hover:text-fg">
          <RefreshCw className="size-3" aria-hidden />
        </button>
      </div>
      {!calls ? (
        <p className="text-muted">{L.loading}</p>
      ) : calls.length === 0 ? (
        <p className="text-muted">{P.noMcpCalls}</p>
      ) : (
        <ul className="mt-1 space-y-0.5">
          {calls.map((c, i) => (
            <li key={`${c.time}-${i}`} data-testid="mcp-call" className="flex items-center gap-2 tabular-nums">
              <span className="w-28 shrink-0 text-muted">{when(c.time)}</span>
              {showAgent && <span className="w-20 shrink-0 truncate text-muted">{c.agentKind}</span>}
              <span data-verbatim className="min-w-0 flex-1 truncate font-mono text-[12px]">
                {c.server} · {c.tool}
              </span>
              <span className={`shrink-0 ${c.ok ? 'text-muted' : 'text-[var(--del-fg)]'}`}>{c.ok ? 'ok' : 'error'}</span>
              <span className="w-14 shrink-0 text-right text-muted">{c.durationMs} ms</span>
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}
